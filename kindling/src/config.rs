//! Kindling's settings: flags read once at start.

use std::net::SocketAddr;
use std::path::PathBuf;

pub const USAGE: &str = "\
kindling: find grants that fit, and see each one through.

Usage: kindling [options]       serve the app on this computer
       kindling mcp [options]   serve its tools to an agent over stdin and stdout (MCP)

  --addr ADDR           where to listen (default 127.0.0.1:8585; this computer only);
                        for mcp, where the app is, for the links its tools give
  --db PATH             the database (default ~/.local/share/kindling/kindling.db)
  --offline             make no requests to Grants.gov or anywhere else
  --refresh-hours N     rerun saved searches every N hours; 0 = never (default 12)
  --status FILE         keep FILE current with what needs you, for Irie's Helpers tab
  --grants-gov URL      Grants.gov's API (default https://api.grants.gov/v1/api)
  --help                this text

--refresh-hours and --status are the app's; mcp takes the rest.
";

/// What Kindling runs as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// The web app.
    Serve,
    /// Tools for an agent, over MCP on stdin and stdout.
    Mcp,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub command: Command,
    pub addr: SocketAddr,
    pub db: PathBuf,
    pub offline: bool,
    pub refresh_hours: u64,
    pub grants_gov: String,
    /// A file the server keeps its status in, for Irie's Helpers tab.
    pub status: Option<PathBuf>,
}

impl Config {
    /// Reads the flags, with `home` standing for `~` and `data_home` for
    /// `$XDG_DATA_HOME` when it is set.
    pub fn from_args(
        args: impl IntoIterator<Item = String>,
        home: Option<PathBuf>,
        data_home: Option<PathBuf>,
    ) -> Result<Config, String> {
        let data = data_home
            .filter(|p| p.is_absolute())
            .or_else(|| home.as_ref().map(|h| h.join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        // An agent's client starts `kindling mcp` without a shell, so a
        // path given as ~/... arrives as typed.
        let path = |v: String| match (v.strip_prefix("~/"), &home) {
            (Some(rest), Some(h)) => h.join(rest),
            _ => PathBuf::from(v),
        };
        let mut args = args.into_iter().peekable();
        let command = if args.peek().is_some_and(|a| a == "mcp") {
            args.next();
            Command::Mcp
        } else {
            Command::Serve
        };
        let mut cfg = Config {
            command,
            addr: SocketAddr::from(([127, 0, 0, 1], 8585)),
            db: data.join("kindling").join("kindling.db"),
            offline: false,
            refresh_hours: 12,
            grants_gov: crate::grantsgov::DEFAULT_BASE.to_string(),
            status: None,
        };
        while let Some(a) = args.next() {
            let (flag, inline) = match a.split_once('=') {
                Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
                _ => (a.clone(), None),
            };
            let mut value = |name: &str| {
                inline
                    .clone()
                    .or_else(|| args.next())
                    .ok_or_else(|| format!("{name} needs a value.\n\n{USAGE}"))
            };
            match flag.as_str() {
                "--addr" => {
                    let v = value("--addr")?;
                    let addr: SocketAddr = v.parse().map_err(|_| {
                        format!("--addr {v:?} isn't an address like 127.0.0.1:8585.")
                    })?;
                    if !addr.ip().is_loopback() {
                        return Err(format!(
                            "--addr {v}: Kindling has no sign-in yet, so it listens only on this computer (127.0.0.1 or ::1)."
                        ));
                    }
                    cfg.addr = addr;
                }
                "--db" => cfg.db = path(value("--db")?),
                "--offline" => cfg.offline = true,
                "--refresh-hours" | "--status" if command == Command::Mcp => {
                    return Err(format!(
                        "{flag} is the app's: kindling mcp doesn't take it.\n\n{USAGE}"
                    ));
                }
                "--status" => cfg.status = Some(path(value("--status")?)),
                "--refresh-hours" => {
                    let v = value("--refresh-hours")?;
                    cfg.refresh_hours = v.parse().map_err(|_| {
                        format!("--refresh-hours {v:?} isn't a whole number of hours.")
                    })?;
                }
                "--grants-gov" => cfg.grants_gov = value("--grants-gov")?,
                "--help" | "-h" => return Err(USAGE.to_string()),
                other => return Err(format!("Unknown option {other:?}.\n\n{USAGE}")),
            }
        }
        Ok(cfg)
    }

    /// The address to give people and calendars.
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Config, String> {
        Config::from_args(
            args.iter().map(|s| s.to_string()),
            Some(PathBuf::from("/home/alice")),
            None,
        )
    }

    #[test]
    fn defaults_stay_on_this_computer() {
        let c = parse(&[]).unwrap();
        assert_eq!(c.addr.to_string(), "127.0.0.1:8585");
        assert_eq!(
            c.db,
            PathBuf::from("/home/alice/.local/share/kindling/kindling.db")
        );
        assert_eq!(c.base_url(), "http://127.0.0.1:8585");
        assert!(!c.offline);
    }

    #[test]
    fn flags() {
        let c = parse(&[
            "--addr",
            "127.0.0.1:9000",
            "--db=/tmp/k.db",
            "--offline",
            "--refresh-hours",
            "0",
        ])
        .unwrap();
        assert_eq!(c.addr.port(), 9000);
        assert_eq!(c.db, PathBuf::from("/tmp/k.db"));
        assert!(c.offline);
        assert_eq!(c.refresh_hours, 0);
        assert!(parse(&["--addr", "[::1]:9000"]).is_ok());
    }

    #[test]
    fn refuses_the_network_and_nonsense() {
        assert!(
            parse(&["--addr", "0.0.0.0:8585"])
                .unwrap_err()
                .contains("only on this computer")
        );
        assert!(parse(&["--addr", "192.168.1.4:8585"]).is_err());
        assert!(parse(&["--addr"]).is_err());
        assert!(parse(&["--refresh-hours", "soon"]).is_err());
        assert!(parse(&["--bogus"]).is_err());
        assert!(parse(&["--help"]).unwrap_err().starts_with("kindling:"));
    }

    #[test]
    fn mcp_takes_the_same_database_and_address() {
        let c = parse(&["mcp"]).unwrap();
        assert_eq!(c.command, Command::Mcp);
        assert_eq!(
            c,
            Config {
                command: Command::Mcp,
                ..parse(&[]).unwrap()
            }
        );
        let c = parse(&[
            "mcp",
            "--db",
            "~/k.db",
            "--addr",
            "127.0.0.1:9000",
            "--offline",
        ])
        .unwrap();
        assert_eq!(c.db, PathBuf::from("/home/alice/k.db"));
        assert_eq!(c.base_url(), "http://127.0.0.1:9000");
        assert!(c.offline);
        assert!(
            parse(&["mcp", "--status", "s.json"])
                .unwrap_err()
                .contains("app's")
        );
        assert!(parse(&["mcp", "--refresh-hours", "1"]).is_err());
        assert!(parse(&["--offline", "mcp"]).is_err(), "mcp comes first");
    }

    #[test]
    fn the_status_file() {
        assert_eq!(parse(&[]).unwrap().status, None);
        let c = parse(&["--status", "~/.local/state/kindling/status.json"]).unwrap();
        assert_eq!(
            c.status,
            Some(PathBuf::from(
                "/home/alice/.local/state/kindling/status.json"
            ))
        );
        assert_eq!(c.command, Command::Serve);
        assert!(parse(&["--status"]).is_err());
    }

    #[test]
    fn xdg_data_home_wins_when_absolute() {
        let c = Config::from_args(
            Vec::<String>::new(),
            Some(PathBuf::from("/home/alice")),
            Some(PathBuf::from("/data")),
        )
        .unwrap();
        assert_eq!(c.db, PathBuf::from("/data/kindling/kindling.db"));
        let rel = Config::from_args(
            Vec::<String>::new(),
            Some(PathBuf::from("/home/alice")),
            Some(PathBuf::from("rel")),
        )
        .unwrap();
        assert_eq!(
            rel.db,
            PathBuf::from("/home/alice/.local/share/kindling/kindling.db")
        );
    }
}
