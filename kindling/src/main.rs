use std::sync::Arc;

use kindling::config::{Command, Config};
use kindling::store::Store;
use kindling::web::{self, App};
use kindling::{funders, grantsgov, mcp, refresh, status};
use tracing_subscriber::EnvFilter;

type Error = Box<dyn std::error::Error + Send + Sync>;

fn main() {
    let cfg = match Config::from_args(
        std::env::args().skip(1),
        std::env::var_os("HOME").map(Into::into),
        std::env::var_os("XDG_DATA_HOME").map(Into::into),
    ) {
        Ok(c) => c,
        Err(msg) => {
            if msg.starts_with("kindling:") {
                print!("{msg}");
                return;
            }
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };
    let logs = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("kindling=info,warn")),
        )
        .with_target(false);
    let done: Result<(), Error> = match cfg.command {
        Command::Mcp => {
            // stdout carries the protocol and nothing else.
            logs.with_writer(std::io::stderr).init();
            mcp::run(&cfg).map_err(Into::into)
        }
        Command::Serve => {
            logs.init();
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(Error::from)
                .and_then(|rt| rt.block_on(serve(cfg)))
        }
    };
    if let Err(e) = done {
        eprintln!("kindling: {e}");
        std::process::exit(1);
    }
}

async fn serve(cfg: Config) -> Result<(), Error> {
    let store = match Store::open(&cfg.db) {
        Ok(s) => s,
        Err(e) => {
            // Irie's Helpers tab says why, while Irie restarts the helper.
            if let Some(path) = &cfg.status {
                let why = format!("Kindling can't open its database: {e}");
                let _ = status::write(path, &status::error(&why));
            }
            return Err(e.into());
        }
    };
    let tz = jiff::tz::TimeZone::system();
    let app = Arc::new(App {
        store,
        grants_gov: grantsgov::Client::new(&cfg.grants_gov, cfg.offline),
        offline: cfg.offline,
        base_url: cfg.base_url(),
        tz,
        funders: funders::load(),
    });

    let listener = tokio::net::TcpListener::bind(cfg.addr).await.map_err(|e| {
        format!(
            "can't listen on {}: {e}. Is Kindling already running there?",
            cfg.addr
        )
    })?;
    refresh::spawn(app.clone(), cfg.refresh_hours);
    if let Some(path) = &cfg.status {
        status::spawn(app.clone(), path.clone());
    }
    tracing::info!(
        "Kindling is at {} (database {})",
        cfg.base_url(),
        cfg.db.display()
    );
    axum::serve(listener, web::router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
