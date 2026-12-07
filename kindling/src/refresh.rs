//! Saved searches, run again now and then, so what is new shows on the
//! dashboard without anyone searching for it.

use std::time::Duration;

use crate::store::SavedSearch;
use crate::web::{self, App, AppState, Fields};

/// Results a saved search looks through for new opportunities. Grants.gov
/// answers up to a thousand rows a page; a hundred keeps each run light.
const ROWS: u32 = 100;

/// Runs one saved search and records what it found. Returns how many
/// opportunities were new.
pub async fn run_one(app: &App, s: &SavedSearch) -> Result<usize, String> {
    let profile = app.store.profile().map_err(|e| e.to_string())?;
    let mut q = web::find::query_from(&Fields::parse(&s.query), &profile);
    q.start = 0;
    q.rows = ROWS;
    // Newest first, so what was just posted is within the rows looked at.
    q.sort = "openDate|desc".into();
    match app.grants_gov.search(&q).await {
        Ok(page) => {
            let ids: Vec<String> = page.hits.into_iter().map(|h| h.id).collect();
            app.store
                .record_run(s.id, &ids, web::now())
                .map_err(|e| e.to_string())
        }
        Err(e) => {
            let why = e.to_string();
            let _ = app.store.record_problem(s.id, &why, web::now());
            Err(why)
        }
    }
}

/// Runs every saved search once, one after another.
pub async fn run_all(app: &App) -> usize {
    let Ok(searches) = app.store.searches() else {
        return 0;
    };
    let mut new = 0;
    for s in searches {
        match run_one(app, &s).await {
            Ok(n) => new += n,
            Err(why) => tracing::warn!(search = %s.name, %why, "saved search failed"),
        }
        // Gentle on Grants.gov: one search at a time, with a pause.
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    new
}

/// Runs the saved searches a minute after start, then every `hours`.
pub fn spawn(app: AppState, hours: u64) {
    if hours == 0 || app.offline {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        loop {
            let n = run_all(&app).await;
            if n > 0 {
                tracing::info!(new = n, "saved searches found new opportunities");
            }
            tokio::time::sleep(Duration::from_secs(hours * 3600)).await;
        }
    });
}
