//! A small JSON API over the same pipeline, for scripts and agents on this
//! computer: read the pipeline and deadlines, search Grants.gov, add a
//! grant. Pages from other sites can't use it (see same_origin_only).

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{AppState, Fields, Path, now};
use crate::model::{DeadlineKind, Kind, NewDeadline, NewGrant};
use crate::money::Cents;
use crate::store::By;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api", get(index))
        .route("/api/grants", get(grants).post(create))
        .route("/api/grants/{id}", get(grant))
        .route("/api/deadlines", get(deadlines))
        .route("/api/search", get(search))
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

fn internal(e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "api request failed");
    fail(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Kindling hit a problem; its log says more.",
    )
}

async fn index() -> Json<Value> {
    Json(json!({
        "name": "Kindling",
        "endpoints": {
            "GET /api/grants": "every grant in the pipeline, with its next deadline",
            "GET /api/grants/{id}": "one grant with its deadlines, checklist and history",
            "POST /api/grants": "add a grant: {title, funder?, kind?, url?, number?, ask?, notes?, due?}",
            "GET /api/deadlines?days=N": "deadlines due within N days (default 90), late ones first",
            "GET /api/search?q=&who=&cat=&agency=&start=": "search Grants.gov as the Find page does",
            "GET /calendar.ics": "the deadlines as a calendar to subscribe to",
            "GET /export.csv": "the pipeline as CSV",
        }
    }))
}

async fn grants(State(app): State<AppState>) -> Response {
    let cards = match app.store.cards() {
        Ok(c) => c,
        Err(e) => return internal(e),
    };
    let list: Vec<Value> = cards
        .iter()
        .map(|c| {
            let g = &c.grant;
            json!({
                "id": g.id,
                "title": g.title,
                "funder": g.funder,
                "kind": g.kind,
                "stage": g.stage,
                "ask": g.ask,
                "award": g.award,
                "ceiling": g.ceiling,
                "floor": g.floor,
                "url": g.url,
                "number": g.number,
                "source": g.source,
                "source_id": g.source_id,
                "verdict": g.scorecard.verdict().label(),
                "next_deadline": c.next,
                "tasks_done": c.tasks_done,
                "tasks_total": c.tasks_total,
                "updated_at": g.updated_at,
            })
        })
        .collect();
    Json(json!({ "grants": list, "money": "amounts are whole US cents" })).into_response()
}

async fn grant(State(app): State<AppState>, Path(id): Path<i64>) -> Response {
    let g = match app.store.grant(id) {
        Ok(Some(g)) => g,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "no such grant"),
        Err(e) => return internal(e),
    };
    let (Ok(deadlines), Ok(tasks), Ok(events)) = (
        app.store.deadlines(id),
        app.store.tasks(id),
        app.store.events(id),
    ) else {
        return internal("reading a grant's parts");
    };
    Json(json!({
        "grant": g,
        "verdict": g.scorecard.verdict().label(),
        "deadlines": deadlines,
        "tasks": tasks,
        "events": events,
    }))
    .into_response()
}

async fn deadlines(State(app): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let f = Fields::parse(raw.as_deref().unwrap_or(""));
    let days: i64 = f.get("days").parse().unwrap_or(90).clamp(0, 3660);
    let today = app.today();
    let until = today
        .checked_add(jiff::Span::new().days(days))
        .unwrap_or(today);
    match app.store.upcoming(until) {
        Ok(list) => Json(json!({
            "today": today,
            "deadlines": list.iter().map(|d| json!({
                "id": d.deadline.id,
                "grant_id": d.deadline.grant_id,
                "grant": d.title,
                "stage": d.stage,
                "kind": d.deadline.kind,
                "name": d.deadline.name(),
                "due": d.deadline.due,
            })).collect::<Vec<_>>(),
        }))
        .into_response(),
        Err(e) => internal(e),
    }
}

async fn search(State(app): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let mut f = Fields::parse(raw.as_deref().unwrap_or(""));
    if !f.has("go") {
        f.0.push(("go".into(), "1".into()));
        f.0.push(("forecasts".into(), "on".into()));
    }
    let profile = match app.store.profile() {
        Ok(p) => p,
        Err(e) => return internal(e),
    };
    let q = super::find::query_from(&f, &profile);
    match app.grants_gov.search(&q).await {
        Ok(page) => Json(json!({ "query": q.body(), "result": page })).into_response(),
        Err(e) => fail(StatusCode::BAD_GATEWAY, e.to_string()),
    }
}

/// A grant typed in by hand, as POST /api/grants takes it. Agents' track
/// tool adds one the same way.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ByHand {
    pub title: String,
    #[serde(default)]
    pub funder: String,
    /// federal, state, foundation (the default), corporate or other.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub number: String,
    /// Dollars, as text: "25000", "$25,000", "25k".
    #[serde(default)]
    pub ask: String,
    #[serde(default)]
    pub notes: String,
    /// The application deadline, YYYY-MM-DD.
    #[serde(default)]
    pub due: String,
}

impl ByHand {
    /// The grant to add, or what is wrong, in a sentence.
    pub fn grant(&self) -> Result<NewGrant, String> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err("A grant needs a title.".into());
        }
        let kind = match self.kind.as_deref().map(str::trim) {
            None | Some("") => Kind::Foundation,
            Some(k) => Kind::parse(k).ok_or_else(|| {
                format!(
                    "The kind {k:?} isn't one of federal, state, foundation, corporate or other."
                )
            })?,
        };
        let url = self.url.trim().to_string();
        if !(url.is_empty() || url.starts_with("https://") || url.starts_with("http://")) {
            return Err("The url must start with https:// or http://.".into());
        }
        let ask = Cents::parse(&self.ask)?;
        let mut deadlines = Vec::new();
        let due = self.due.trim();
        if !due.is_empty() {
            match due.parse() {
                Ok(due) => deadlines.push(NewDeadline {
                    kind: DeadlineKind::Application,
                    label: String::new(),
                    due,
                }),
                Err(_) => {
                    return Err(format!(
                        "The due date {due:?} isn't a date like 2027-03-01."
                    ));
                }
            }
        }
        Ok(NewGrant {
            title: title.to_string(),
            funder: self.funder.trim().to_string(),
            kind: Some(kind),
            url,
            number: self.number.trim().to_string(),
            ask,
            notes: self.notes.clone(),
            deadlines,
            ..NewGrant::default()
        })
    }
}

async fn create(
    State(app): State<AppState>,
    body: Result<Json<ByHand>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let Ok(Json(c)) = body else {
        return fail(
            StatusCode::BAD_REQUEST,
            "send JSON with Content-Type: application/json and at least a title",
        );
    };
    let g = match c.grant() {
        Ok(g) => g,
        Err(why) => return fail(StatusCode::BAD_REQUEST, why),
    };
    match app.store.add_grant(&g, By::Person, now()) {
        Ok((id, _)) => (
            StatusCode::CREATED,
            Json(json!({ "id": id, "url": format!("{}/grants/{id}", app.base_url) })),
        )
            .into_response(),
        Err(e) => internal(e),
    }
}
