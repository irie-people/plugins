//! The home page, the pipeline, each grant's page, the profile, the guide,
//! and the calendar and CSV that carry the pipeline elsewhere.

use askama::Template;
use axum::Router;
use axum::extract::{RawQuery, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use jiff::civil::Date;

use super::{
    AppState, Fields, Nav, Path, WebError, WebResult, countdown, fmt_date, fmt_moment, fmt_short,
    html, now, redirect, redirect_err, redirect_msg, typed,
};
use crate::ics;
use crate::lifecycle::{self, DOCUMENTS};
use crate::model::{
    CATEGORIES, DeadlineKind, Grant, Kind, NewDeadline, NewGrant, OrgType, Profile, STATES, Stage,
};
use crate::money::Cents;
use crate::scorecard::{ANSWERS, CRITERIA, Scorecard};
use crate::store::{By, Card, Due};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/pipeline", get(pipeline))
        .route("/grants/new", get(new_grant))
        .route("/grants", post(create_grant))
        .route("/grants/{id}", get(grant_page))
        .route("/grants/{id}/edit", post(edit_grant))
        .route("/grants/{id}/stage", post(move_stage))
        .route("/grants/{id}/score", post(score))
        .route("/grants/{id}/notes", post(save_notes))
        .route("/grants/{id}/deadlines", post(add_deadline))
        .route("/grants/{id}/tasks", post(add_task))
        .route("/grants/{id}/delete", post(delete_grant))
        .route("/deadlines/{id}/toggle", post(toggle_deadline))
        .route("/deadlines/{id}/delete", post(delete_deadline))
        .route("/tasks/{id}/toggle", post(toggle_task))
        .route("/profile", get(profile).post(save_profile))
        .route("/guide", get(guide))
        .route("/calendar.ics", get(calendar))
        .route("/export.csv", get(export_csv))
}

/// A choice in a select.
pub struct Opt {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

/// A checkbox.
pub struct Check {
    pub value: String,
    pub label: String,
    pub checked: bool,
}

pub struct DueView {
    pub id: i64,
    pub grant_id: i64,
    pub date: String,
    pub when: String,
    pub tone: &'static str,
    pub name: String,
    pub title: String,
}

fn due_view(d: &Due, today: Date) -> DueView {
    let (when, tone) = countdown(d.deadline.due, today);
    DueView {
        id: d.deadline.id,
        grant_id: d.deadline.grant_id,
        date: fmt_short(d.deadline.due, today),
        when,
        tone,
        name: d.deadline.name(),
        title: d.title.clone(),
    }
}

// The home page.

pub struct StageCount {
    pub key: &'static str,
    pub title: &'static str,
    pub count: usize,
}

pub struct SearchView {
    pub id: i64,
    pub name: String,
    pub new: i64,
    pub run: String,
    pub problem: String,
}

#[derive(Template)]
#[template(path = "home.html")]
struct Home {
    nav: Nav,
    org: String,
    setup_needed: bool,
    dues: Vec<DueView>,
    stages: Vec<StageCount>,
    open_count: usize,
    asking: String,
    awarded: String,
    searches: Vec<SearchView>,
    sam_note: String,
    sam_tone: &'static str,
    docs_ready: usize,
    docs_total: usize,
    calendar_url: String,
    offline: bool,
}

/// What the SAM.gov registration's date means today, and its tone.
pub fn sam_note(p: &Profile, today: Date) -> (String, &'static str) {
    match p.sam_expires {
        None if p.uei.is_empty() => (
            "No SAM.gov registration noted. Federal grants need one, with its UEI; it is free and takes weeks the first time.".into(),
            "plain",
        ),
        None => (
            "Add when the SAM.gov registration runs out, so Kindling can warn you before it lapses.".into(),
            "plain",
        ),
        Some(d) => {
            let (when, tone) = countdown(d, today);
            let days = today.until(d).map(|s| s.get_days()).unwrap_or(0);
            if days < 0 {
                (format!("The SAM.gov registration ran out {when} ({}). Renew it before applying for federal money.", fmt_date(d)), "late")
            } else if days <= 60 {
                (format!("The SAM.gov registration runs out {when} ({}). Renew it now: it can take weeks.", fmt_date(d)), "soon")
            } else {
                (format!("The SAM.gov registration is active until {}.", fmt_date(d)), tone)
            }
        }
    }
}

async fn home(State(app): State<AppState>, RawQuery(q): RawQuery) -> WebResult {
    let q = Fields::parse(q.as_deref().unwrap_or(""));
    let today = app.today();
    let profile = app.store.profile()?;
    let horizon = today
        .checked_add(jiff::Span::new().days(45))
        .unwrap_or(today);
    let dues = app
        .store
        .upcoming(horizon)?
        .iter()
        .map(|d| due_view(d, today))
        .collect();
    let cards = app.store.cards()?;
    let stages = Stage::OPEN
        .iter()
        .map(|s| StageCount {
            key: s.key(),
            title: s.title(),
            count: cards.iter().filter(|c| c.grant.stage == *s).count(),
        })
        .collect();
    let open: Vec<&Card> = cards.iter().filter(|c| c.grant.stage.is_open()).collect();
    let asking: i64 = open
        .iter()
        .filter(|c| c.grant.stage != Stage::Awarded)
        .filter_map(|c| c.grant.ask)
        .map(|c| c.0)
        .sum();
    let awarded: i64 = cards
        .iter()
        .filter(|c| matches!(c.grant.stage, Stage::Awarded | Stage::Closed))
        .filter_map(|c| c.grant.award)
        .map(|c| c.0)
        .sum();
    let searches = app
        .store
        .searches()?
        .into_iter()
        .map(|s| SearchView {
            id: s.id,
            name: s.name,
            new: s.new,
            run: s
                .run_at
                .map(|t| format!("Checked {}", fmt_moment(t, &app.tz)))
                .unwrap_or_else(|| "Not checked yet".into()),
            problem: s.problem,
        })
        .collect();
    let (sam_note, sam_tone) = sam_note(&profile, today);
    let docs_ready = DOCUMENTS
        .iter()
        .filter(|(k, _)| profile.documents.iter().any(|d| d == k))
        .count();
    let calendar_url = format!(
        "webcal://{}/calendar.ics",
        app.base_url.trim_start_matches("http://")
    );
    html(&Home {
        nav: Nav::new("Home", "home").notice(&q),
        org: profile.name.clone(),
        setup_needed: profile.name.is_empty() || profile.keywords.trim().is_empty(),
        dues,
        stages,
        open_count: open.len(),
        asking: if asking > 0 {
            Cents(asking).to_string()
        } else {
            String::new()
        },
        awarded: if awarded > 0 {
            Cents(awarded).to_string()
        } else {
            String::new()
        },
        searches,
        sam_note,
        sam_tone,
        docs_ready,
        docs_total: DOCUMENTS.len(),
        calendar_url,
        offline: app.offline,
    })
}

// The pipeline.

pub struct CardView {
    pub id: i64,
    pub title: String,
    pub funder: String,
    pub kind: &'static str,
    pub amount: String,
    pub next_date: String,
    pub next_when: String,
    pub next_tone: &'static str,
    pub next_name: String,
    pub verdict: String,
    pub verdict_tone: &'static str,
    pub progress: String,
}

fn card_view(c: &Card, today: Date) -> CardView {
    let g = &c.grant;
    let amount = match (g.award, g.ask, g.ceiling) {
        (Some(a), _, _) if matches!(g.stage, Stage::Awarded | Stage::Closed) => {
            format!("{} awarded", a.short())
        }
        (_, Some(a), _) => format!("{} ask", a.short()),
        (_, None, Some(c)) => format!("up to {}", c.short()),
        _ => String::new(),
    };
    let (next_date, next_when, next_tone, next_name) = match &c.next {
        Some(d) => {
            let (w, t) = countdown(d.due, today);
            (fmt_short(d.due, today), w, t, d.name())
        }
        None => (String::new(), String::new(), "plain", String::new()),
    };
    let v = g.scorecard.verdict();
    CardView {
        id: g.id,
        title: g.title.clone(),
        funder: g.funder.clone(),
        kind: g.kind.title(),
        amount,
        next_date,
        next_when,
        next_tone,
        next_name,
        verdict: v.label(),
        verdict_tone: v.tone(),
        progress: if c.tasks_total > 0 {
            format!("{}/{}", c.tasks_done, c.tasks_total)
        } else {
            String::new()
        },
    }
}

pub struct Column {
    pub key: &'static str,
    pub title: &'static str,
    pub cards: Vec<CardView>,
}

#[derive(Template)]
#[template(path = "pipeline.html")]
struct PipelinePage {
    nav: Nav,
    columns: Vec<Column>,
    archive: Vec<Column>,
    empty: bool,
}

/// The pipeline's order: soonest deadline first; grants with no date
/// after, the most recently changed first.
pub fn soonest_first(cards: &mut [Card]) {
    cards.sort_by(|a, b| match (&a.next, &b.next) {
        (Some(x), Some(y)) => x.due.cmp(&y.due),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b.grant.updated_at.cmp(&a.grant.updated_at),
    });
}

async fn pipeline(State(app): State<AppState>, RawQuery(q): RawQuery) -> WebResult {
    let q = Fields::parse(q.as_deref().unwrap_or(""));
    let today = app.today();
    let mut cards = app.store.cards()?;
    soonest_first(&mut cards);
    let column = |s: Stage| Column {
        key: s.key(),
        title: s.title(),
        cards: cards
            .iter()
            .filter(|c| c.grant.stage == s)
            .map(|c| card_view(c, today))
            .collect(),
    };
    let columns: Vec<Column> = Stage::OPEN.into_iter().map(column).collect();
    let archive: Vec<Column> = [Stage::Closed, Stage::Declined, Stage::Passed]
        .into_iter()
        .map(column)
        .filter(|c| !c.cards.is_empty())
        .collect();
    html(&PipelinePage {
        nav: Nav::new("Pipeline", "pipeline").notice(&q),
        empty: cards.is_empty(),
        columns,
        archive,
    })
}

// Adding a grant by hand.

#[derive(Template)]
#[template(path = "new.html")]
struct NewPage {
    nav: Nav,
    kinds: Vec<Opt>,
}

fn kind_opts(selected: Kind) -> Vec<Opt> {
    Kind::ALL
        .iter()
        .map(|k| Opt {
            value: k.key().into(),
            label: k.title().into(),
            selected: *k == selected,
        })
        .collect()
}

async fn new_grant(RawQuery(q): RawQuery) -> WebResult {
    let q = Fields::parse(q.as_deref().unwrap_or(""));
    html(&NewPage {
        nav: Nav::new("Add a grant", "pipeline").notice(&q),
        kinds: kind_opts(Kind::Foundation),
    })
}

fn parse_date(s: &str, what: &str) -> Result<Option<Date>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.parse::<Date>()
        .map(Some)
        .map_err(|_| format!("The {what} “{s}” isn't a date. Pick one from the calendar."))
}

fn parse_amount(s: &str) -> Result<Option<Cents>, String> {
    Cents::parse(s)
}

/// Only web addresses become links.
fn clean_url(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() || s.starts_with("https://") || s.starts_with("http://") {
        Ok(s.to_string())
    } else {
        Err(format!(
            "“{s}” isn't a web address. Start it with https://."
        ))
    }
}

async fn create_grant(State(app): State<AppState>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let back = "/grants/new";
    let title = f.get("title");
    if title.is_empty() {
        return Ok(redirect_err(back, "Give the grant a name."));
    }
    let made = (|| -> Result<NewGrant, String> {
        let mut deadlines = Vec::new();
        if let Some(due) = parse_date(f.get("due"), "deadline")? {
            deadlines.push(NewDeadline {
                kind: if f.get("due_kind") == "loi" {
                    DeadlineKind::Loi
                } else {
                    DeadlineKind::Application
                },
                label: String::new(),
                due,
            });
        }
        Ok(NewGrant {
            title: title.to_string(),
            funder: f.get("funder").to_string(),
            kind: Kind::parse(f.get("kind")).or(Some(Kind::Foundation)),
            url: clean_url(f.get("url"))?,
            number: f.get("number").to_string(),
            ask: parse_amount(f.get("ask"))?,
            notes: f.get("notes").to_string(),
            deadlines,
            ..NewGrant::default()
        })
    })();
    match made {
        Ok(g) => {
            let (id, _) = app.store.add_grant(&g, By::Person, now())?;
            Ok(redirect_msg(
                &format!("/grants/{id}"),
                "Added to your pipeline.",
            ))
        }
        Err(why) => Ok(redirect_err(back, &why)),
    }
}

// A grant's page.

pub struct Step {
    pub key: &'static str,
    pub title: &'static str,
    pub current: bool,
    pub past: bool,
}

pub struct TaskView {
    pub id: i64,
    pub text: String,
    pub done: bool,
}

pub struct TaskGroup {
    pub title: &'static str,
    pub done: usize,
    pub tasks: Vec<TaskView>,
}

pub struct DeadlineView {
    pub id: i64,
    pub name: String,
    pub date: String,
    pub when: String,
    pub tone: &'static str,
    pub done: bool,
}

pub struct AnswerView {
    pub id: String,
    pub value: u8,
    pub label: &'static str,
    pub checked: bool,
}

pub struct CriterionView {
    pub key: &'static str,
    pub question: &'static str,
    pub help: &'static str,
    pub answers: Vec<AnswerView>,
}

pub struct EventView {
    pub at: String,
    pub what: String,
}

#[derive(Template)]
#[template(path = "grant.html")]
struct GrantPage {
    nav: Nav,
    g: Grant,
    kind: &'static str,
    stage: &'static str,
    steps: Vec<Step>,
    stages: Vec<Opt>,
    next_key: &'static str,
    next_title: &'static str,
    guide_what: &'static str,
    guide_tips: Vec<&'static str>,
    tasks_now: Vec<TaskView>,
    tasks_now_done: usize,
    other_tasks: Vec<TaskGroup>,
    deadlines: Vec<DeadlineView>,
    deadline_kinds: Vec<Opt>,
    criteria: Vec<CriterionView>,
    verdict: String,
    verdict_tone: &'static str,
    advice: &'static str,
    kinds: Vec<Opt>,
    ask: String,
    award: String,
    ceiling: String,
    floor: String,
    range: String,
    period_start: String,
    period_end: String,
    events: Vec<EventView>,
    source_label: String,
}

fn amount_field(c: Option<Cents>) -> String {
    c.map(|c| c.to_string()).unwrap_or_default()
}

async fn grant_page(
    State(app): State<AppState>,
    Path(id): Path<i64>,
    RawQuery(q): RawQuery,
) -> WebResult {
    let q = Fields::parse(q.as_deref().unwrap_or(""));
    let g = app.store.grant(id)?.ok_or(WebError::NotFound)?;
    let today = app.today();
    let tasks = app.store.tasks(id)?;
    let view = |t: &crate::model::Task| TaskView {
        id: t.id,
        text: t.text.clone(),
        done: t.done,
    };
    let tasks_now: Vec<TaskView> = tasks
        .iter()
        .filter(|t| t.stage == g.stage)
        .map(view)
        .collect();
    let tasks_now_done = tasks_now.iter().filter(|t| t.done).count();
    let other_tasks = Stage::ALL
        .iter()
        .filter(|s| **s != g.stage)
        .filter_map(|s| {
            let ts: Vec<TaskView> = tasks.iter().filter(|t| t.stage == *s).map(view).collect();
            (!ts.is_empty()).then(|| TaskGroup {
                title: s.title(),
                done: ts.iter().filter(|t| t.done).count(),
                tasks: ts,
            })
        })
        .collect();
    let current = Stage::OPEN.iter().position(|s| *s == g.stage);
    let steps = Stage::OPEN
        .iter()
        .enumerate()
        .map(|(i, s)| Step {
            key: s.key(),
            title: s.title(),
            current: *s == g.stage,
            past: current.is_some_and(|c| i < c) || !g.stage.is_open(),
        })
        .collect();
    let stages = Stage::ALL
        .iter()
        .map(|s| Opt {
            value: s.key().into(),
            label: s.title().into(),
            selected: *s == g.stage,
        })
        .collect();
    let next = g.stage.next();
    let deadlines = app
        .store
        .deadlines(id)?
        .into_iter()
        .map(|d| {
            let (when, tone) = countdown(d.due, today);
            DeadlineView {
                id: d.id,
                name: d.name(),
                date: fmt_date(d.due),
                when,
                tone: if d.done { "plain" } else { tone },
                done: d.done,
            }
        })
        .collect();
    let deadline_kinds = DeadlineKind::ALL
        .iter()
        .map(|k| Opt {
            value: k.key().into(),
            label: k.title().into(),
            selected: false,
        })
        .collect();
    let criteria = CRITERIA
        .iter()
        .map(|c| CriterionView {
            key: c.key,
            question: c.question,
            help: c.help,
            answers: ANSWERS
                .iter()
                .map(|(v, label)| AnswerView {
                    id: format!("{}-{v}", c.key),
                    value: *v,
                    label,
                    checked: g.scorecard.answer(c.key) == Some(*v),
                })
                .collect(),
        })
        .collect();
    let verdict = g.scorecard.verdict();
    let events = app
        .store
        .events(id)?
        .into_iter()
        .map(|e| EventView {
            at: fmt_moment(e.at, &app.tz),
            what: e.what,
        })
        .collect();
    let range = match (g.floor, g.ceiling) {
        (Some(f), Some(c)) => format!("{} to {}", f.short(), c.short()),
        (None, Some(c)) => format!("up to {}", c.short()),
        (Some(f), None) => format!("from {}", f.short()),
        (None, None) => String::new(),
    };
    let guide = lifecycle::guide(g.stage);
    let source_label = match g.source.as_str() {
        "grants.gov" => "Grants.gov listing".to_string(),
        "funders" => "Funder's page".to_string(),
        _ => "Funder's page".to_string(),
    };
    html(&GrantPage {
        nav: Nav::new(&g.title, "pipeline").notice(&q),
        kind: g.kind.title(),
        stage: g.stage.title(),
        steps,
        stages,
        next_key: next.map(Stage::key).unwrap_or(""),
        next_title: next.map(Stage::title).unwrap_or(""),
        guide_what: guide.what,
        guide_tips: guide.tips.to_vec(),
        tasks_now,
        tasks_now_done,
        other_tasks,
        deadlines,
        deadline_kinds,
        criteria,
        verdict: verdict.label(),
        verdict_tone: verdict.tone(),
        advice: verdict.advice(),
        kinds: kind_opts(g.kind),
        ask: amount_field(g.ask),
        award: amount_field(g.award),
        ceiling: amount_field(g.ceiling),
        floor: amount_field(g.floor),
        range,
        period_start: g.period_start.map(|d| d.to_string()).unwrap_or_default(),
        period_end: g.period_end.map(|d| d.to_string()).unwrap_or_default(),
        events,
        source_label,
        g,
    })
}

fn grant_or_404(app: &AppState, id: i64) -> WebResult<Grant> {
    app.store.grant(id)?.ok_or(WebError::NotFound)
}

async fn edit_grant(State(app): State<AppState>, Path(id): Path<i64>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let mut g = grant_or_404(&app, id)?;
    let back = format!("/grants/{id}");
    let changed = (|| -> Result<(), String> {
        if f.has("title") {
            let t = f.get("title");
            if t.is_empty() {
                return Err("A grant needs a name.".into());
            }
            g.title = t.to_string();
        }
        if f.has("funder") {
            g.funder = f.get("funder").to_string();
        }
        if let Some(k) = Kind::parse(f.get("kind")) {
            g.kind = k;
        }
        if f.has("number") {
            g.number = f.get("number").to_string();
        }
        if f.has("url") {
            g.url = clean_url(f.get("url"))?;
        }
        if f.has("ask") {
            g.ask = parse_amount(f.get("ask"))?;
        }
        if f.has("award") {
            g.award = parse_amount(f.get("award"))?;
        }
        if f.has("ceiling") {
            g.ceiling = parse_amount(f.get("ceiling"))?;
        }
        if f.has("floor") {
            g.floor = parse_amount(f.get("floor"))?;
        }
        if f.has("period_start") {
            g.period_start = parse_date(f.get("period_start"), "start date")?;
        }
        if f.has("period_end") {
            g.period_end = parse_date(f.get("period_end"), "end date")?;
        }
        if let (Some(s), Some(e)) = (g.period_start, g.period_end) {
            if e < s {
                return Err("The award period ends before it starts.".into());
            }
        }
        Ok(())
    })();
    if let Err(why) = changed {
        return Ok(redirect_err(&back, &why));
    }
    app.store.update_grant(&g, now())?;
    // A federal award's final reports are due within 120 days of its end
    // (2 CFR 200.344): put closeout on the calendar once the end is known.
    if g.kind == Kind::Federal && f.has("period_end") {
        if let Some(end) = g.period_end {
            let due = end.checked_add(jiff::Span::new().days(120)).unwrap_or(end);
            let have = app
                .store
                .deadlines(id)?
                .iter()
                .any(|d| d.kind == DeadlineKind::Report && d.label.starts_with("Closeout"));
            if !have {
                app.store.add_deadline(
                    id,
                    &NewDeadline {
                        kind: DeadlineKind::Report,
                        label: "Closeout: final reports due".into(),
                        due,
                    },
                    now(),
                )?;
                return Ok(redirect_msg(
                    &back,
                    &format!(
                        "Saved. Closeout reports are due {}, 120 days after the end.",
                        fmt_date(due)
                    ),
                ));
            }
        }
    }
    Ok(redirect_msg(&back, "Saved."))
}

async fn move_stage(State(app): State<AppState>, Path(id): Path<i64>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let g = grant_or_404(&app, id)?;
    let Some(stage) = Stage::parse(f.get("stage")) else {
        return Ok(redirect_err(&format!("/grants/{id}"), "Pick a stage."));
    };
    app.store.set_stage(id, stage, By::Person, now())?;
    let msg = if stage == g.stage {
        "It's already there.".to_string()
    } else {
        format!("Moved to {}.", stage.title())
    };
    Ok(redirect_msg(&format!("/grants/{id}"), &msg))
}

async fn score(State(app): State<AppState>, Path(id): Path<i64>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    grant_or_404(&app, id)?;
    let answers: Vec<(&str, u8)> = CRITERIA
        .iter()
        .filter_map(|c| f.get(c.key).parse::<u8>().ok().map(|v| (c.key, v)))
        .collect();
    let s = Scorecard::from_answers(answers);
    app.store.set_scorecard(id, &s, now())?;
    let v = s.verdict();
    let label = v.label();
    let msg = if label.is_empty() {
        "Saved.".to_string()
    } else {
        format!("Scored: {label}.")
    };
    Ok(redirect_msg(&format!("/grants/{id}#score"), &msg))
}

async fn save_notes(State(app): State<AppState>, Path(id): Path<i64>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let mut g = grant_or_404(&app, id)?;
    g.notes =
        f.0.iter()
            .find(|(k, _)| k == "notes")
            .map(|(_, v)| v.replace("\r\n", "\n"))
            .unwrap_or_default();
    app.store.update_grant(&g, now())?;
    Ok(redirect_msg(&format!("/grants/{id}#notes"), "Notes saved."))
}

async fn add_deadline(State(app): State<AppState>, Path(id): Path<i64>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    grant_or_404(&app, id)?;
    let back = format!("/grants/{id}#dates");
    let due = match parse_date(f.get("due"), "date") {
        Ok(Some(d)) => d,
        Ok(None) => return Ok(redirect_err(&back, "Pick the date.")),
        Err(why) => return Ok(redirect_err(&back, &why)),
    };
    let kind = DeadlineKind::parse(f.get("kind")).unwrap_or(DeadlineKind::Other);
    app.store.add_deadline(
        id,
        &NewDeadline {
            kind,
            label: f.get("label").to_string(),
            due,
        },
        now(),
    )?;
    Ok(redirect_msg(&back, &format!("Added {}.", fmt_date(due))))
}

async fn toggle_deadline(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    let (grant, _) = app.store.toggle_deadline(id)?.ok_or(WebError::NotFound)?;
    Ok(redirect(&format!("/grants/{grant}#dates")))
}

async fn delete_deadline(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    let d = app.store.deadline(id)?.ok_or(WebError::NotFound)?;
    app.store.delete_deadline(id)?;
    Ok(redirect_msg(
        &format!("/grants/{}#dates", d.grant_id),
        "Date removed.",
    ))
}

async fn toggle_task(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    let (grant, _) = app.store.toggle_task(id)?.ok_or(WebError::NotFound)?;
    Ok(redirect(&format!("/grants/{grant}#tasks")))
}

async fn add_task(State(app): State<AppState>, Path(id): Path<i64>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let g = grant_or_404(&app, id)?;
    let text = f.get("text");
    if text.is_empty() {
        return Ok(redirect(&format!("/grants/{id}#tasks")));
    }
    let stage = Stage::parse(f.get("stage")).unwrap_or(g.stage);
    app.store.add_task(id, stage, text)?;
    Ok(redirect(&format!("/grants/{id}#tasks")))
}

async fn delete_grant(State(app): State<AppState>, Path(id): Path<i64>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let g = grant_or_404(&app, id)?;
    if f.get("confirm") != "yes" {
        return Ok(redirect_err(
            &format!("/grants/{id}#delete"),
            "Tick the box to confirm, then delete.",
        ));
    }
    app.store.delete_grant(id)?;
    Ok(redirect_msg(
        "/pipeline",
        &format!("Deleted “{}”.", g.title),
    ))
}

// The profile.

#[derive(Template)]
#[template(path = "profile.html")]
struct ProfilePage {
    nav: Nav,
    p: Profile,
    budget: String,
    sam_expires: String,
    sam_note: String,
    sam_tone: &'static str,
    org_types: Vec<Opt>,
    states: Vec<Opt>,
    categories: Vec<Check>,
    documents: Vec<Check>,
}

async fn profile(State(app): State<AppState>, RawQuery(q): RawQuery) -> WebResult {
    let q = Fields::parse(q.as_deref().unwrap_or(""));
    let p = app.store.profile()?;
    let (sam_note, sam_tone) = sam_note(&p, app.today());
    let org_types = OrgType::ALL
        .iter()
        .filter(|t| **t != OrgType::Any)
        .map(|t| Opt {
            value: t.key().into(),
            label: t.title().into(),
            selected: *t == p.org_type,
        })
        .collect();
    let mut states = vec![Opt {
        value: String::new(),
        label: "Choose…".into(),
        selected: p.state.is_empty(),
    }];
    states.extend(STATES.iter().map(|(code, name)| Opt {
        value: (*code).into(),
        label: (*name).into(),
        selected: p.state == *code,
    }));
    let categories = CATEGORIES
        .iter()
        .map(|(code, name)| Check {
            value: (*code).into(),
            label: (*name).into(),
            checked: p.categories.iter().any(|c| c == code),
        })
        .collect();
    let documents = DOCUMENTS
        .iter()
        .map(|(key, label)| Check {
            value: (*key).into(),
            label: (*label).into(),
            checked: p.documents.iter().any(|d| d == key),
        })
        .collect();
    html(&ProfilePage {
        nav: Nav::new("Profile", "profile").notice(&q),
        budget: amount_field(p.budget),
        sam_expires: p.sam_expires.map(|d| d.to_string()).unwrap_or_default(),
        sam_note,
        sam_tone,
        org_types,
        states,
        categories,
        documents,
        p,
    })
}

async fn save_profile(State(app): State<AppState>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let mut p = app.store.profile()?;
    let made = (|| -> Result<(), String> {
        p.name = f.get("name").to_string();
        p.mission = f.get("mission").to_string();
        p.org_type = OrgType::parse(f.get("org_type")).unwrap_or(p.org_type);
        let st = f.get("state");
        p.state = if STATES.iter().any(|(c, _)| *c == st) {
            st.to_string()
        } else {
            String::new()
        };
        p.budget = parse_amount(f.get("budget"))?;
        p.keywords = f.get("keywords").replace("\r\n", "\n");
        p.categories = f
            .all("category")
            .into_iter()
            .filter(|c| CATEGORIES.iter().any(|(code, _)| code == c))
            .collect();
        p.ein = f.get("ein").to_string();
        p.uei = f.get("uei").to_ascii_uppercase();
        p.sam_expires = parse_date(f.get("sam_expires"), "SAM.gov expiry date")?;
        p.fiscal_sponsor = f.get("fiscal_sponsor").to_string();
        p.documents = f
            .all("document")
            .into_iter()
            .filter(|d| DOCUMENTS.iter().any(|(k, _)| k == d))
            .collect();
        Ok(())
    })();
    if let Err(why) = made {
        return Ok(redirect_err("/profile", &why));
    }
    app.store.save_profile(&p, now())?;
    Ok(redirect_msg(
        "/profile",
        "Profile saved. Find uses it to search.",
    ))
}

// The guide.

pub struct GuideStage {
    pub key: &'static str,
    pub title: &'static str,
    pub what: &'static str,
    pub tips: Vec<&'static str>,
    pub public_tasks: Vec<&'static str>,
    pub private_tasks: Vec<&'static str>,
}

#[derive(Template)]
#[template(path = "guide.html")]
struct GuidePage {
    nav: Nav,
    stages: Vec<GuideStage>,
}

async fn guide() -> WebResult {
    let public = lifecycle::tasks_for(Kind::Federal);
    let private = lifecycle::tasks_for(Kind::Foundation);
    let stages = lifecycle::GUIDES
        .iter()
        .map(|g| GuideStage {
            key: g.stage.key(),
            title: g.stage.title(),
            what: g.what,
            tips: g.tips.to_vec(),
            public_tasks: public
                .iter()
                .filter(|(s, _)| *s == g.stage)
                .map(|(_, t)| *t)
                .collect(),
            private_tasks: private
                .iter()
                .filter(|(s, _)| *s == g.stage)
                .map(|(_, t)| *t)
                .collect(),
        })
        .collect();
    html(&GuidePage {
        nav: Nav::new("Guide", "guide"),
        stages,
    })
}

// The calendar and the CSV.

async fn calendar(State(app): State<AppState>) -> WebResult {
    let dues = app.store.open_deadlines()?;
    let entries: Vec<ics::Entry> = dues
        .iter()
        .map(|d| ics::Entry {
            uid: format!("deadline-{}@kindling", d.deadline.id),
            date: d.deadline.due,
            summary: format!("{}: {}", d.deadline.name(), d.title),
            description: format!(
                "{} in Kindling: {}/grants/{}",
                d.stage.title(),
                app.base_url,
                d.deadline.grant_id
            ),
            url: format!("{}/grants/{}", app.base_url, d.deadline.grant_id),
        })
        .collect();
    let stamp = jiff::Timestamp::now()
        .strftime("%Y%m%dT%H%M%SZ")
        .to_string();
    Ok(typed(
        "text/calendar; charset=utf-8",
        ics::calendar("Grant deadlines (Kindling)", &stamp, &entries),
    ))
}

/// One CSV field: quoted when it must be, and kept from reading as a
/// formula in a spreadsheet.
fn csv_field(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

async fn export_csv(State(app): State<AppState>) -> WebResult<Response> {
    let cards = app.store.cards()?;
    let mut out = String::from(
        "id,title,funder,kind,stage,ask,award,ceiling,next_deadline,next_deadline_date,url,number\r\n",
    );
    for c in &cards {
        let g = &c.grant;
        let money = |m: Option<Cents>| {
            m.map(|c| format!("{}.{:02}", c.0 / 100, c.0 % 100))
                .unwrap_or_default()
        };
        let row = [
            g.id.to_string(),
            g.title.clone(),
            g.funder.clone(),
            g.kind.key().to_string(),
            g.stage.key().to_string(),
            money(g.ask),
            money(g.award),
            money(g.ceiling),
            c.next.as_ref().map(|d| d.name()).unwrap_or_default(),
            c.next
                .as_ref()
                .map(|d| d.due.to_string())
                .unwrap_or_default(),
            g.url.clone(),
            g.number.clone(),
        ];
        out.push_str(
            &row.iter()
                .map(|f| csv_field(f))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push_str("\r\n");
    }
    let mut r = typed("text/csv; charset=utf-8", out);
    r.headers_mut().insert(
        axum::http::header::CONTENT_DISPOSITION,
        axum::http::HeaderValue::from_static("attachment; filename=\"kindling-pipeline.csv\""),
    );
    Ok(r.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_fields_are_quoted_and_defused() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a, b"), "\"a, b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("=HYPERLINK(1)"), "'=HYPERLINK(1)");
        assert_eq!(csv_field("-5"), "'-5");
    }

    #[test]
    fn sam_dates_warn_ahead() {
        let today = jiff::civil::date(2026, 11, 15);
        let mut p = Profile::default();
        assert_eq!(sam_note(&p, today).1, "plain");
        p.sam_expires = Some(jiff::civil::date(2026, 12, 1));
        assert_eq!(sam_note(&p, today).1, "soon");
        p.sam_expires = Some(jiff::civil::date(2026, 11, 1));
        assert_eq!(sam_note(&p, today).1, "late");
        p.sam_expires = Some(jiff::civil::date(2027, 6, 1));
        assert!(sam_note(&p, today).0.contains("active until Jun 1, 2027"));
    }
}
