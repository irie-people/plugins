//! The tools `kindling mcp` offers: what each takes, as JSON Schema, and
//! what it does, through the same store and code as Kindling's pages. Each
//! answers with one JSON object, or a sentence saying what went wrong. No
//! tool deletes anything or changes the profile, and every change goes into
//! its grant's history as an agent's.

use jiff::civil::Date;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::Server;
use crate::funders::{self, Funder};
use crate::grantsgov;
use crate::lifecycle::DOCUMENTS;
use crate::model::{CATEGORIES, DeadlineKind, Kind, NewDeadline, OrgType, Stage, Task};
use crate::money::Cents;
use crate::scorecard::{ANSWERS, CRITERIA, Scorecard};
use crate::store::{self, By};
use crate::text;
use crate::web::api::ByHand;
use crate::web::find::{self, Shown};
use crate::web::{Fields, days_left, fmt_date, fmt_moment, now, pages};

type Outcome = Result<Value, String>;

/// The longest note an agent may add: room for a fact worth keeping, not a
/// draft of an application.
const NOTE: usize = 5_000;
/// The longest title, funder, number or label.
const SHORT: usize = 300;

/// What a tool does to the world, for clients that ask.
enum Effect {
    Reads,
    /// Reads, and asks Grants.gov.
    ReadsGrantsGov,
    Changes {
        idempotent: bool,
        grants_gov: bool,
    },
}

fn tool(
    name: &str,
    title: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    effect: Effect,
) -> Value {
    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    let annotations = match effect {
        Effect::Reads => json!({ "readOnlyHint": true, "openWorldHint": false }),
        Effect::ReadsGrantsGov => json!({ "readOnlyHint": true, "openWorldHint": true }),
        Effect::Changes {
            idempotent,
            grants_gov,
        } => json!({
            "readOnlyHint": false,
            "destructiveHint": false,
            "idempotentHint": idempotent,
            "openWorldHint": grants_gov,
        }),
    };
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": schema,
        "annotations": annotations,
    })
}

fn grant_id() -> Value {
    json!({ "type": "integer", "description": "The grant's id, from pipeline or deadlines." })
}

fn date_field(what: &str) -> Value {
    json!({ "type": "string", "format": "date", "description": format!("{what}, YYYY-MM-DD.") })
}

/// Every tool, as tools/list gives them.
pub fn list() -> Vec<Value> {
    let stages: Vec<&str> = Stage::ALL.iter().map(|s| s.key()).collect();
    let kinds: Vec<&str> = Kind::ALL.iter().map(|k| k.key()).collect();
    let date_kinds: Vec<&str> = DeadlineKind::ALL.iter().map(|k| k.key()).collect();
    let org_types: Vec<&str> = OrgType::ALL.iter().map(|t| t.key()).collect();
    vec![
        tool(
            "pipeline",
            "Pipeline",
            "Every grant in the pipeline, soonest deadline first: id, title, funder, kind, stage, ask and award (US dollars, as text), go/no-go verdict, next open deadline with days left, checklist progress in its current stage (done/total), and its page in Kindling.",
            json!({}),
            &[],
            Effect::Reads,
        ),
        tool(
            "grant",
            "One grant",
            "One grant in full: its fields, deadlines (with ids), each stage's checklist (task ids, done or not), the go/no-go scorecard and verdict, notes and history.",
            json!({ "id": grant_id() }),
            &["id"],
            Effect::Reads,
        ),
        tool(
            "deadlines",
            "Deadlines",
            "Open deadlines of open grants due within the next 30 days, or as many as asked, late ones first. Each has its id, grant id and title, stage, name, due date (YYYY-MM-DD) and days left, negative when late.",
            json!({ "days": {
                "type": "integer", "minimum": 0, "maximum": 3660, "default": 30,
                "description": "How many days ahead to look, 0 to 3660. Default 30."
            }}),
            &[],
            Effect::Reads,
        ),
        tool(
            "search",
            "Search Grants.gov",
            "Search Grants.gov's federal opportunities as Kindling's Find page does, the organization's profile filling in what isn't given; 25 results a page. Each hit has its Grants.gov id, number, title, agency, open and close dates (YYYY-MM-DD), status (posted or forecasted), and grant_id when it's in the pipeline already.",
            json!({
                "q": { "type": "string", "description": "Words to search for. Empty finds all that fit the filters." },
                "category": { "type": "string", "description": "Grants.gov funding category codes, separated by commas, such as AR (Arts), ED (Education) or ST (Science and technology). Leave it out for the profile's categories; empty for every category." },
                "agency": { "type": "string", "description": "Agency codes, separated by commas, such as NSF or HHS. Leave it out for every agency." },
                "eligibility": { "type": "string", "enum": org_types, "description": "Who is applying, which decides the eligibility codes searched. Leave it out for the profile's organization type; any searches without that filter." },
                "forecasts": { "type": "boolean", "default": true, "description": "Include forecasts of opportunities not posted yet. Default true." },
                "start": { "type": "integer", "minimum": 0, "default": 0, "description": "The result to start from: next_start of the page before." }
            }),
            &[],
            Effect::ReadsGrantsGov,
        ),
        tool(
            "opportunity",
            "Grants.gov opportunity",
            "One Grants.gov opportunity in full, as plain text: dates, amounts, who may apply and whether the organization's profile may, the description, contacts, and grant_id when it's in the pipeline already.",
            json!({ "id": {
                "type": "string", "pattern": "^[0-9]+$",
                "description": "Its Grants.gov opportunity id, from search, such as 356164."
            }}),
            &["id"],
            Effect::ReadsGrantsGov,
        ),
        tool(
            "funders",
            "Funders list",
            "Kindling's curated list of funders no search covers, mostly for open source and public-interest technology: what each funds, who may apply, amounts in its own currency, how it takes applications, status, next fixed deadline, and the date the entry was checked. Confirm on the funder's page before relying on it.",
            json!({ "q": {
                "type": "string",
                "description": "Words that must all appear in an entry: its name, focus, who may apply, notes or tags. Leave it out for the whole list."
            }}),
            &[],
            Effect::Reads,
        ),
        tool(
            "profile",
            "Profile",
            "The organization's profile, read only: name, mission, organization type, state, budget, search keywords and categories, EIN, UEI, SAM.gov registration, fiscal sponsor, and which documents funders ask for are ready. The owner edits it at its page.",
            json!({}),
            &[],
            Effect::Reads,
        ),
        tool(
            "track",
            "Track a grant",
            "Add a grant to the pipeline as a prospect, with its kind's checklist; returns its id and page. With opportunity, it tracks that Grants.gov opportunity as the Find page's Track does, deadline included; one tracked already comes back with added false. If Grants.gov doesn't answer, it is kept from title, funder, number and due when title is given, or the call fails so you can try again. Without opportunity, it adds one by hand from title and the rest, with no check for duplicates: look at pipeline first.",
            json!({
                "opportunity": { "type": "string", "pattern": "^[0-9]+$", "description": "A Grants.gov opportunity id, from search." },
                "title": { "type": "string", "description": "The grant's name. Needed without opportunity." },
                "funder": { "type": "string", "description": "Who gives the money." },
                "kind": { "type": "string", "enum": kinds, "description": "Who gives it, which picks the checklist. Default foundation. Not with opportunity, which is federal." },
                "url": { "type": "string", "description": "The funder's page for it: http:// or https:// only. Not with opportunity, whose page is its listing." },
                "number": { "type": "string", "description": "The funder's number for it, such as a funding opportunity number." },
                "ask": { "type": "string", "description": "How much to ask for, in US dollars, as text: 25000, $25,000 or 25k." },
                "due": date_field("The application deadline"),
                "notes": { "type": "string", "description": "Notes to keep with it, up to 5,000 characters." }
            }),
            &[],
            Effect::Changes {
                idempotent: false,
                grants_gov: true,
            },
        ),
        tool(
            "set_stage",
            "Move to a stage",
            "Move a grant to a stage of its life, as the stage menu on its page does; any stage may follow any other. The usual path: prospect, qualify (go/no-go), loi (letter of inquiry, when the funder asks for one), write, submitted, awarded, closed (closed out); or declined, or passed (chose not to apply).",
            json!({
                "id": grant_id(),
                "stage": { "type": "string", "enum": stages, "description": "The stage to move it to." }
            }),
            &["id", "stage"],
            Effect::Changes {
                idempotent: true,
                grants_gov: false,
            },
        ),
        tool(
            "add_note",
            "Add a note",
            "Add a paragraph to the end of a grant's notes: a fact worth keeping, such as a program officer's answer or a changed rule, not a draft of the application.",
            json!({
                "id": grant_id(),
                "text": { "type": "string", "description": "The note, in plain text, up to 5,000 characters." }
            }),
            &["id", "text"],
            Effect::Changes {
                idempotent: false,
                grants_gov: false,
            },
        ),
        tool(
            "check_task",
            "Tick a task",
            "Tick a task on a grant's checklist as done, or untick it. Task ids come from grant.",
            json!({
                "task_id": { "type": "integer", "description": "The task's id, from grant's checklist." },
                "done": { "type": "boolean", "description": "true to tick it, false to untick it." }
            }),
            &["task_id", "done"],
            Effect::Changes {
                idempotent: true,
                grants_gov: false,
            },
        ),
        tool(
            "add_deadline",
            "Add a deadline",
            "Add a date to a grant; it shows on Kindling's home page and in its calendar feed.",
            json!({
                "id": grant_id(),
                "kind": { "type": "string", "enum": date_kinds, "description": "What the date is: loi (letter of inquiry due), application (application due), decision (decision expected), report (report due) or other." },
                "label": { "type": "string", "description": "A few words of its own, such as Year 1 progress report. Leave it out to go by its kind." },
                "due": date_field("The date")
            }),
            &["id", "kind", "due"],
            Effect::Changes {
                idempotent: false,
                grants_gov: false,
            },
        ),
    ]
}

/// Runs the tool called `name`, or None when there is no such tool.
pub async fn call(s: &Server, name: &str, a: Map<String, Value>) -> Option<Outcome> {
    Some(match name {
        "pipeline" => pipeline(s, a),
        "grant" => grant(s, a),
        "deadlines" => deadlines(s, a),
        "search" => search(s, a).await,
        "opportunity" => opportunity(s, a).await,
        "funders" => funders(s, a),
        "profile" => profile(s, a),
        "track" => track(s, a).await,
        "set_stage" => set_stage(s, a),
        "add_note" => add_note(s, a),
        "check_task" => check_task(s, a),
        "add_deadline" => add_deadline(s, a),
        _ => return None,
    })
}

/// The arguments as `T`, or what is wrong with them.
fn args<T: DeserializeOwned>(tool: &str, a: Map<String, Value>) -> Result<T, String> {
    serde_json::from_value(Value::Object(a))
        .map_err(|e| format!("{tool} can't take those arguments: {e}."))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantArgs {
    id: i64,
}

fn db(e: store::Error) -> String {
    format!("Kindling couldn't use its data: {e}.")
}

fn no_grant(id: i64) -> String {
    format!("There's no grant {id}: pipeline lists them.")
}

fn dollars(c: Option<Cents>) -> Value {
    c.map_or(Value::Null, |c| Value::String(c.to_string()))
}

fn day(d: Option<Date>) -> Value {
    d.map_or(Value::Null, |d| Value::String(d.to_string()))
}

fn verdict(sc: &Scorecard) -> Value {
    let label = sc.verdict().label();
    if label.is_empty() {
        Value::Null
    } else {
        Value::String(label)
    }
}

/// The text, trimmed, if it is no longer than `max` characters.
fn within(what: &str, s: &str, max: usize) -> Result<String, String> {
    let s = s.trim();
    if s.chars().count() > max {
        return Err(format!(
            "The {what} is too long: keep it to {max} characters."
        ));
    }
    Ok(s.replace("\r\n", "\n"))
}

/// A history line's quote of what an agent wrote.
fn quote(s: &str) -> String {
    text::clip(&s.split_whitespace().collect::<Vec<_>>().join(" "), 80)
}

/// A Grants.gov opportunity id, given as digits or a number.
fn opportunity_id(v: &Value) -> Result<String, String> {
    let id = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) if n.is_u64() => n.to_string(),
        _ => String::new(),
    };
    if id.is_empty() || id.len() > 18 || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(
            "An opportunity is its Grants.gov id: digits, such as 356164, from search.".into(),
        );
    }
    Ok(id)
}

fn pipeline(s: &Server, a: Map<String, Value>) -> Outcome {
    let NoArgs {} = args("pipeline", a)?;
    let store = s.store()?;
    let today = s.today();
    let mut cards = store.cards().map_err(db)?;
    pages::soonest_first(&mut cards);
    let grants: Vec<Value> = cards
        .iter()
        .map(|c| {
            let g = &c.grant;
            json!({
                "id": g.id,
                "title": g.title,
                "funder": g.funder,
                "kind": g.kind.key(),
                "stage": g.stage.key(),
                "stage_name": g.stage.title(),
                "ask": dollars(g.ask),
                "award": dollars(g.award),
                "verdict": verdict(&g.scorecard),
                "next_deadline": c.next.as_ref().map(|d| json!({
                    "id": d.id,
                    "name": d.name(),
                    "due": d.due.to_string(),
                    "days_left": days_left(d.due, today),
                })),
                "checklist": format!("{}/{}", c.tasks_done, c.tasks_total),
                "page": s.page(g.id),
            })
        })
        .collect();
    Ok(json!({ "today": today.to_string(), "count": grants.len(), "grants": grants }))
}

fn grant(s: &Server, a: Map<String, Value>) -> Outcome {
    let GrantArgs { id } = args("grant", a)?;
    let store = s.store()?;
    let g = store.grant(id).map_err(db)?.ok_or_else(|| no_grant(id))?;
    let today = s.today();
    let deadlines: Vec<Value> = store
        .deadlines(id)
        .map_err(db)?
        .iter()
        .map(|d| {
            json!({
                "id": d.id,
                "kind": d.kind.key(),
                "name": d.name(),
                "due": d.due.to_string(),
                "days_left": days_left(d.due, today),
                "done": d.done,
            })
        })
        .collect();
    let tasks = store.tasks(id).map_err(db)?;
    let checklist: Vec<Value> = Stage::ALL
        .iter()
        .filter_map(|stage| {
            let ts: Vec<&Task> = tasks.iter().filter(|t| t.stage == *stage).collect();
            (!ts.is_empty()).then(|| {
                json!({
                    "stage": stage.key(),
                    "stage_name": stage.title(),
                    "current": *stage == g.stage,
                    "done": ts.iter().filter(|t| t.done).count(),
                    "total": ts.len(),
                    "tasks": ts.iter().map(|t| json!({ "id": t.id, "text": t.text, "done": t.done })).collect::<Vec<_>>(),
                })
            })
        })
        .collect();
    let answers: Vec<Value> = CRITERIA
        .iter()
        .map(|c| {
            let answer = g
                .scorecard
                .answer(c.key)
                .and_then(|v| ANSWERS.iter().find(|(x, _)| *x == v))
                .map(|(_, label)| *label);
            json!({ "key": c.key, "question": c.question, "answer": answer })
        })
        .collect();
    let history: Vec<Value> = store
        .events(id)
        .map_err(db)?
        .iter()
        .map(|e| json!({ "at": fmt_moment(e.at, &s.tz), "what": e.what }))
        .collect();
    Ok(json!({
        "id": g.id,
        "title": g.title,
        "funder": g.funder,
        "kind": g.kind.key(),
        "stage": g.stage.key(),
        "stage_name": g.stage.title(),
        "next_stage": g.stage.next().map(Stage::key),
        "source": g.source,
        "source_id": g.source_id,
        "number": g.number,
        "url": g.url,
        "page": s.page(g.id),
        "ask": dollars(g.ask),
        "award": dollars(g.award),
        "ceiling": dollars(g.ceiling),
        "floor": dollars(g.floor),
        "period_start": day(g.period_start),
        "period_end": day(g.period_end),
        "deadlines": deadlines,
        "checklist": checklist,
        "scorecard": {
            "answers": answers,
            "verdict": verdict(&g.scorecard),
            "advice": g.scorecard.verdict().advice(),
        },
        "notes": g.notes,
        "history": history,
        "created": fmt_moment(g.created_at, &s.tz),
        "updated": fmt_moment(g.updated_at, &s.tz),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DaysArgs {
    #[serde(default = "thirty")]
    days: i64,
}

fn thirty() -> i64 {
    30
}

fn deadlines(s: &Server, a: Map<String, Value>) -> Outcome {
    let DaysArgs { days } = args("deadlines", a)?;
    if !(0..=3660).contains(&days) {
        return Err(format!("days is {days}: it must be from 0 to 3660."));
    }
    let store = s.store()?;
    let today = s.today();
    let until = today
        .checked_add(jiff::Span::new().days(days))
        .unwrap_or(today);
    let list: Vec<Value> = store
        .upcoming(until)
        .map_err(db)?
        .iter()
        .map(|d| {
            json!({
                "id": d.deadline.id,
                "grant_id": d.deadline.grant_id,
                "grant": d.title,
                "stage": d.stage.key(),
                "name": d.deadline.name(),
                "kind": d.deadline.kind.key(),
                "due": d.deadline.due.to_string(),
                "days_left": days_left(d.deadline.due, today),
            })
        })
        .collect();
    Ok(json!({
        "today": today.to_string(),
        "days": days,
        "count": list.len(),
        "deadlines": list,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    #[serde(default)]
    q: String,
    category: Option<String>,
    #[serde(default)]
    agency: String,
    eligibility: Option<String>,
    forecasts: Option<bool>,
    #[serde(default)]
    start: u32,
}

async fn search(s: &Server, a: Map<String, Value>) -> Outcome {
    let a: SearchArgs = args("search", a)?;
    let store = s.store()?;
    let profile = store.profile().map_err(db)?;
    let who = match a.eligibility.as_deref().map(str::trim) {
        None | Some("") => profile.org_type,
        Some(w) => OrgType::parse(w).ok_or_else(|| {
            format!(
                "There's no organization type {w:?}: use one of {}.",
                OrgType::ALL.map(OrgType::key).join(", ")
            )
        })?,
    };
    let categories: Vec<String> = match &a.category {
        None => profile.categories.clone(),
        Some(c) => c
            .split([',', ' '])
            .map(|x| x.trim().to_ascii_uppercase())
            .filter(|x| !x.is_empty())
            .collect(),
    };
    if let Some(bad) = categories
        .iter()
        .find(|c| !CATEGORIES.iter().any(|(code, _)| code == c))
    {
        return Err(format!(
            "{bad:?} isn't a Grants.gov category: use one of {}.",
            CATEGORIES.map(|(code, _)| code).join(", ")
        ));
    }
    // The Find page's fields, as if its form were sent.
    let mut f = Fields(vec![
        ("go".into(), "1".into()),
        ("q".into(), a.q.trim().to_string()),
        ("who".into(), who.key().into()),
        ("agency".into(), a.agency),
        ("start".into(), a.start.to_string()),
    ]);
    if a.forecasts.unwrap_or(true) {
        f.0.push(("forecasts".into(), "on".into()));
    }
    f.0.extend(categories.into_iter().map(|c| ("cat".to_string(), c)));
    let q = find::query_from(&f, &profile);
    let page = s.grants_gov().search(&q).await.map_err(|e| e.to_string())?;
    let tracked = store.tracked_ids("grants.gov").map_err(db)?;
    let hits: Vec<Value> = page
        .hits
        .iter()
        .map(|h| {
            json!({
                "id": h.id,
                "number": h.number,
                "title": h.title,
                "agency": h.agency_or_code(),
                "open": day(h.open),
                "close": day(h.close),
                "status": h.status,
                "grant_id": tracked.get(&h.id),
            })
        })
        .collect();
    let seen = u64::from(q.start) + hits.len() as u64;
    Ok(json!({
        "total": page.total,
        "start": q.start,
        "next_start": (seen < page.total && !hits.is_empty()).then_some(seen),
        "searched": {
            "q": q.keyword,
            "eligibility": who.key(),
            "categories": q.categories,
            "agencies": q.agencies,
            "forecasts": q.forecasts,
        },
        "hits": hits,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpportunityArgs {
    id: Value,
}

async fn opportunity(s: &Server, a: Map<String, Value>) -> Outcome {
    let a: OpportunityArgs = args("opportunity", a)?;
    let id = opportunity_id(&a.id)?;
    let store = s.store()?;
    let profile = store.profile().map_err(db)?;
    let o = s.grants_gov().fetch(&id).await.map_err(|e| {
        format!(
            "{e} The listing is also on Grants.gov: {}",
            grantsgov::page_url(&id)
        )
    })?;
    let (says, tone) = find::fit(&o, &profile);
    let answer = match tone {
        "go" => "yes",
        "maybe" => "maybe",
        "nogo" => "no",
        _ => "check",
    };
    let tracked = store.grant_from("grants.gov", &o.id).map_err(db)?;
    // The description and notes are plain text already; these too.
    let plain = text::from_html;
    Ok(json!({
        "id": o.id,
        "number": o.number,
        "title": o.title,
        "agency": plain(&o.agency),
        "agency_code": o.agency_code,
        "status": o.status,
        "listing": grantsgov::page_url(&o.id),
        "posted": day(o.posted),
        "close": day(o.close),
        "close_note": o.close_note,
        "forecast": o.is_forecast().then(|| json!({
            "posting": day(o.est_post),
            "close": day(o.est_close),
            "award": day(o.est_award),
        })),
        "ceiling": dollars(o.ceiling),
        "floor": dollars(o.floor),
        "total": dollars(o.total),
        "awards": o.awards,
        "cost_sharing": o.cost_sharing,
        "may_you_apply": { "answer": answer, "why": says },
        "who_may_apply": o.eligible.iter().map(|(code, who)| json!({ "code": code, "who": plain(who) })).collect::<Vec<_>>(),
        "eligibility_note": o.eligibility_note,
        "categories": o.categories.iter().map(|c| plain(c)).collect::<Vec<_>>(),
        "instruments": o.instruments.iter().map(|i| plain(i)).collect::<Vec<_>>(),
        "assistance_listings": o.alns.iter().map(|(n, t)| json!({ "number": n, "program": plain(t) })).collect::<Vec<_>>(),
        "description": o.description,
        "more": (!o.more_url.is_empty()).then(|| json!({ "url": o.more_url, "text": o.more_text })),
        "contact": { "name": o.contact, "email": o.contact_email, "phone": o.contact_phone },
        "application_package": o.has_package,
        "grant_id": tracked,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FundersArgs {
    #[serde(default)]
    q: String,
}

fn funders(s: &Server, a: Map<String, Value>) -> Outcome {
    let FundersArgs { q } = args("funders", a)?;
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    let today = s.today();
    let mut list: Vec<&Funder> = s
        .funders()
        .iter()
        .filter(|f| {
            let text = [
                f.key.as_str(),
                &f.name,
                &f.focus,
                &f.who,
                &f.amounts,
                &f.cadence,
                &f.notes,
                &f.kind,
                &f.status,
                &f.tags.join(" "),
            ]
            .join(" ")
            .to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .collect();
    funders::open_first(&mut list);
    let list: Vec<Value> = list
        .iter()
        .map(|f| {
            json!({
                "key": f.key,
                "name": f.name,
                "url": f.url,
                "focus": f.focus,
                "who": f.who,
                "amounts": f.amounts,
                "cadence": f.cadence,
                "status": f.status,
                "status_name": f.status_label(),
                "deadline": day(f.next_deadline(today)),
                "checked": f.checked,
                "kind": f.kind,
                "tags": f.tags,
                "notes": f.notes,
            })
        })
        .collect();
    Ok(json!({ "count": list.len(), "funders": list }))
}

fn profile(s: &Server, a: Map<String, Value>) -> Outcome {
    let NoArgs {} = args("profile", a)?;
    let store = s.store()?;
    let p = store.profile().map_err(db)?;
    let (sam, _) = pages::sam_note(&p, s.today());
    let categories: Vec<Value> = p
        .categories
        .iter()
        .map(|c| {
            let name = CATEGORIES.iter().find(|(k, _)| k == c).map(|(_, n)| *n);
            json!({ "code": c, "name": name })
        })
        .collect();
    let documents: Vec<Value> = DOCUMENTS
        .iter()
        .map(|(k, label)| {
            json!({ "key": k, "document": label, "ready": p.documents.iter().any(|d| d == k) })
        })
        .collect();
    Ok(json!({
        "name": p.name,
        "mission": p.mission,
        "org_type": p.org_type.key(),
        "org_type_name": p.org_type.title(),
        "state": p.state,
        "budget": dollars(p.budget),
        "keywords": p.keyword_list(),
        "categories": categories,
        "ein": p.ein,
        "uei": p.uei,
        "sam_expires": day(p.sam_expires),
        "sam": sam,
        "fiscal_sponsor": p.fiscal_sponsor,
        "documents": documents,
        "page": format!("{}/profile", s.base_url),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackArgs {
    opportunity: Option<Value>,
    title: Option<String>,
    funder: Option<String>,
    kind: Option<String>,
    url: Option<String>,
    number: Option<String>,
    ask: Option<Value>,
    due: Option<String>,
    notes: Option<String>,
}

async fn track(s: &Server, a: Map<String, Value>) -> Outcome {
    let t: TrackArgs = args("track", a)?;
    let field = |what: &str, v: &Option<String>, max: usize| -> Result<String, String> {
        within(what, v.as_deref().unwrap_or(""), max)
    };
    let title = field("title", &t.title, SHORT)?;
    let funder = field("funder", &t.funder, SHORT)?;
    let number = field("number", &t.number, SHORT)?;
    let notes = field("notes", &t.notes, NOTE)?;
    let due = field("due date", &t.due, SHORT)?;
    let ask = match &t.ask {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(_) => return Err("ask is dollars as text, such as 25000 or $25,000.".into()),
    };
    let store = s.store()?;
    let opportunity = t.opportunity.as_ref().filter(|v| !v.is_null());
    let (g, partial) = match opportunity {
        Some(o) => {
            let opp = opportunity_id(o)?;
            if t.kind.is_some() || t.url.is_some() {
                return Err("kind and url are for a grant added by hand: a Grants.gov opportunity is federal, and its page is its listing.".into());
            }
            if let Some(gid) = store.grant_from("grants.gov", &opp).map_err(db)? {
                return Ok(json!({
                    "id": gid,
                    "page": s.page(gid),
                    "added": false,
                    "message": format!("Opportunity {opp} is in the pipeline already, as grant {gid}."),
                }));
            }
            let close =
                if due.is_empty() {
                    None
                } else {
                    Some(due.parse::<Date>().map_err(|_| {
                        format!("The due date {due:?} isn't a date like 2027-03-01.")
                    })?)
                };
            let shown = (!title.is_empty()).then(|| Shown {
                title: title.clone(),
                agency: funder.clone(),
                number: number.clone(),
                close,
            });
            let (mut g, partial) = find::opportunity_grant(s.grants_gov(), &opp, shown.as_ref())
                .await
                .map_err(|e| {
                    format!("{e} To track it anyway, give its title, and its funder, number and due date as search showed them.")
                })?;
            g.ask = Cents::parse(&ask)?;
            if !notes.is_empty() {
                g.notes = if g.notes.is_empty() {
                    notes
                } else {
                    format!("{}\n\n{notes}", g.notes)
                };
            }
            (g, partial)
        }
        None => {
            let by_hand = ByHand {
                title,
                funder,
                kind: t.kind,
                url: field("url", &t.url, 2_000)?,
                number,
                ask,
                notes,
                due,
            };
            (by_hand.grant()?, None)
        }
    };
    let (id, added) = store.add_grant(&g, By::Agent, now()).map_err(db)?;
    let message = match (added, partial) {
        (false, _) => format!("It is in the pipeline already, as grant {id}."),
        (true, Some(e)) => format!(
            "Tracked as grant {id} from what was given, without Grants.gov's full listing ({e}): check the listing for amounts and eligibility."
        ),
        (true, None) => format!(
            "Tracked as grant {id}, a prospect with its {} checklist.",
            g.kind.unwrap_or(Kind::Other).title().to_lowercase()
        ),
    };
    Ok(json!({ "id": id, "page": s.page(id), "added": added, "message": message }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StageArgs {
    id: i64,
    stage: String,
}

fn set_stage(s: &Server, a: Map<String, Value>) -> Outcome {
    let StageArgs { id, stage } = args("set_stage", a)?;
    let stage = Stage::parse(stage.trim()).ok_or_else(|| {
        format!(
            "There's no stage {stage:?}: use one of {}.",
            Stage::ALL.map(Stage::key).join(", ")
        )
    })?;
    let store = s.store()?;
    let g = store.grant(id).map_err(db)?.ok_or_else(|| no_grant(id))?;
    let moved = g.stage != stage;
    if moved {
        store.set_stage(id, stage, By::Agent, now()).map_err(db)?;
    }
    Ok(json!({
        "id": id,
        "stage": stage.key(),
        "stage_name": stage.title(),
        "moved": moved,
        "page": s.page(id),
        "message": if moved {
            format!("Moved from {} to {}.", g.stage.title(), stage.title())
        } else {
            format!("It's at {} already.", stage.title())
        },
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteArgs {
    id: i64,
    text: String,
}

fn add_note(s: &Server, a: Map<String, Value>) -> Outcome {
    let NoteArgs { id, text } = args("add_note", a)?;
    let text = within("note", &text, NOTE)?;
    if text.is_empty() {
        return Err("The note is empty.".into());
    }
    let store = s.store()?;
    let now = now();
    if !store.append_notes(id, &text, now).map_err(db)? {
        return Err(no_grant(id));
    }
    store
        .log(
            id,
            &format!("An agent added a note: “{}”", quote(&text)),
            now,
        )
        .map_err(db)?;
    Ok(json!({ "id": id, "page": s.page(id), "message": "Added to its notes." }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskArgs {
    task_id: i64,
    done: bool,
}

fn check_task(s: &Server, a: Map<String, Value>) -> Outcome {
    let TaskArgs { task_id, done } = args("check_task", a)?;
    let store = s.store()?;
    let t = store.task(task_id).map_err(db)?.ok_or_else(|| {
        format!("There's no task {task_id}: grant lists a grant's tasks with their ids.")
    })?;
    let changed = t.done != done;
    if changed {
        store.set_task_done(task_id, done).map_err(db)?;
        let did = if done { "ticked" } else { "unticked" };
        store
            .log(
                t.grant_id,
                &format!("An agent {did} “{}”", quote(&t.text)),
                now(),
            )
            .map_err(db)?;
    }
    Ok(json!({
        "task_id": task_id,
        "grant_id": t.grant_id,
        "text": t.text,
        "done": done,
        "changed": changed,
        "page": s.page(t.grant_id),
        "message": match (changed, done) {
            (true, true) => "Ticked.",
            (true, false) => "Unticked.",
            (false, true) => "It was ticked already.",
            (false, false) => "It wasn't ticked.",
        },
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeadlineArgs {
    id: i64,
    kind: String,
    #[serde(default)]
    label: String,
    due: String,
}

fn add_deadline(s: &Server, a: Map<String, Value>) -> Outcome {
    let DeadlineArgs {
        id,
        kind,
        label,
        due,
    } = args("add_deadline", a)?;
    let kind = DeadlineKind::parse(kind.trim()).ok_or_else(|| {
        format!(
            "There's no kind of date {kind:?}: use one of {}.",
            DeadlineKind::ALL.map(DeadlineKind::key).join(", ")
        )
    })?;
    let label = within("label", &label, SHORT)?;
    let due: Date = due
        .trim()
        .parse()
        .map_err(|_| format!("The due date {due:?} isn't a date like 2027-03-01."))?;
    let store = s.store()?;
    store.grant(id).map_err(db)?.ok_or_else(|| no_grant(id))?;
    let now = now();
    let d = NewDeadline { kind, label, due };
    let deadline = store.add_deadline(id, &d, now).map_err(db)?;
    let name = if d.label.is_empty() {
        kind.title().to_string()
    } else {
        d.label.clone()
    };
    store
        .log(
            id,
            &format!("An agent added a date: {name}, {}", fmt_date(due)),
            now,
        )
        .map_err(db)?;
    Ok(json!({
        "id": deadline,
        "grant_id": id,
        "kind": kind.key(),
        "name": name,
        "due": due.to_string(),
        "days_left": days_left(due, s.today()),
        "page": s.page(id),
        "message": format!("Added {name}, {}.", fmt_date(due)),
    }))
}
