//! Finding grants: Grants.gov's federal opportunities, Kindling's list of
//! funders for open source and public-interest technology, and where else
//! to look.

use std::collections::{HashMap, HashSet};

use askama::Template;
use axum::Router;
use axum::extract::{RawQuery, State};
use axum::routing::{get, post};

use super::pages::{Check, Opt};
use super::{
    AppState, Fields, Nav, Path, WebError, WebResult, countdown, fmt_date, fmt_short, html, now,
    qs, redirect, redirect_err, redirect_msg,
};
use crate::grantsgov::{self, Opportunity, Query};
use crate::model::{CATEGORIES, DeadlineKind, Kind, NewDeadline, NewGrant, OrgType, Profile};
use crate::refresh;
use crate::store::By;
use crate::text;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/find", get(find))
        .route("/find/opportunity/{id}", get(opportunity))
        .route("/find/track", post(track))
        .route("/find/funders", get(funders))
        .route("/find/funders/track", post(track_funder))
        .route("/find/elsewhere", get(elsewhere))
        .route("/searches", post(save_search))
        .route("/searches/{id}", get(open_search))
        .route("/searches/{id}/run", post(run_search))
        .route("/searches/{id}/delete", post(delete_search))
}

const ROWS: u32 = 25;

/// A Grants.gov search from the Find page's fields. Before the form is
/// sent (no `go`), the profile fills in who is applying and the
/// categories.
pub fn query_from(f: &Fields, profile: &Profile) -> Query {
    let sent = f.has("go");
    let who = OrgType::parse(f.get("who")).unwrap_or(profile.org_type);
    let categories = if sent {
        f.all("cat")
    } else {
        profile.categories.clone()
    };
    Query {
        keyword: f.get("q").to_string(),
        eligibilities: who
            .eligibility_codes()
            .iter()
            .map(|c| c.to_string())
            .collect(),
        categories: categories
            .into_iter()
            .filter(|c| CATEGORIES.iter().any(|(code, _)| code == c))
            .collect(),
        agencies: f
            .get("agency")
            .split([',', ' '])
            .map(|a| a.trim().to_ascii_uppercase())
            .filter(|a| !a.is_empty())
            .collect(),
        aln: {
            let a = f.get("aln");
            if a.len() <= 10 && a.chars().all(|c| c.is_ascii_digit() || c == '.') {
                a.to_string()
            } else {
                String::new()
            }
        },
        forecasts: !sent || f.has("forecasts"),
        sort: grantsgov::SORTS
            .iter()
            .find(|(k, _)| *k == f.get("sort"))
            .map(|(k, _)| k.to_string())
            .unwrap_or_default(),
        start: f.get("start").parse().unwrap_or(0),
        rows: ROWS,
    }
}

pub struct HitView {
    pub id: String,
    pub title: String,
    pub agency: String,
    pub number: String,
    pub forecast: bool,
    /// A forecast posted over a year ago and never followed by a notice:
    /// Grants.gov keeps many such, and they rarely come to anything.
    pub stale: bool,
    pub close: String,
    /// The closing date as YYYY-MM-DD, for tracking without the listing.
    pub close_iso: String,
    pub when: String,
    pub tone: &'static str,
    pub new: bool,
    pub tracked: i64,
    pub alns: String,
}

pub struct Chip {
    pub label: String,
    pub href: String,
}

#[derive(Template)]
#[template(path = "find.html")]
struct FindPage {
    nav: Nav,
    offline: bool,
    searched: bool,
    keyword: String,
    who: Vec<Opt>,
    categories: Vec<Check>,
    categories_chosen: usize,
    agency: String,
    aln: String,
    forecasts: bool,
    sorts: Vec<Opt>,
    chips: Vec<Chip>,
    error: String,
    total: u64,
    shown: String,
    hits: Vec<HitView>,
    prev_href: String,
    next_href: String,
    save_query: String,
    save_name: String,
    saved_id: i64,
    saved_name: String,
    profile_empty: bool,
}

/// The fields a search keeps when saved or paged: everything but the page
/// and the saved search it came from.
fn search_fields(f: &Fields) -> Fields {
    Fields(
        f.0.iter()
            .filter(|(k, _)| !matches!(k.as_str(), "start" | "saved" | "msg" | "err"))
            .cloned()
            .collect(),
    )
}

async fn find(State(app): State<AppState>, RawQuery(raw): RawQuery) -> WebResult {
    let f = Fields::parse(raw.as_deref().unwrap_or(""));
    let profile = app.store.profile()?;
    let q = query_from(&f, &profile);
    let today = app.today();
    let who_key = OrgType::parse(f.get("who")).unwrap_or(profile.org_type);
    let who = OrgType::ALL
        .iter()
        .map(|t| Opt {
            value: t.key().into(),
            label: t.title().into(),
            selected: *t == who_key,
        })
        .collect();
    let categories: Vec<Check> = CATEGORIES
        .iter()
        .map(|(code, name)| Check {
            value: (*code).into(),
            label: (*name).into(),
            checked: q.categories.iter().any(|c| c == code),
        })
        .collect();
    let chips = profile
        .keyword_list()
        .into_iter()
        .map(|k| Chip {
            href: format!(
                "/find?go=1&q={}&who={}{}",
                qs(&k),
                who_key.key(),
                cats(&q.categories)
            ),
            label: k,
        })
        .collect();
    let searched = f.has("go");
    let saved_id: i64 = f.get("saved").parse().unwrap_or(0);
    let saved = if saved_id > 0 {
        app.store.search(saved_id)?
    } else {
        None
    };
    let fresh: HashSet<String> = match &saved {
        Some(s) => app.store.new_since_look(s.id)?,
        None => HashSet::new(),
    };
    let mut page = FindPage {
        nav: Nav::new("Find grants", "find").notice(&f),
        offline: app.offline,
        searched,
        keyword: q.keyword.clone(),
        who,
        categories_chosen: q.categories.len(),
        categories,
        agency: q.agencies.join(", "),
        aln: q.aln.clone(),
        forecasts: q.forecasts,
        sorts: grantsgov::SORTS
            .iter()
            .map(|(k, label)| Opt {
                value: (*k).into(),
                label: (*label).into(),
                selected: q.sort == *k,
            })
            .collect(),
        chips,
        error: String::new(),
        total: 0,
        shown: String::new(),
        hits: Vec::new(),
        prev_href: String::new(),
        next_href: String::new(),
        save_query: search_fields(&f).encode(),
        save_name: if q.keyword.is_empty() {
            "My search".into()
        } else {
            q.keyword.clone()
        },
        saved_id: saved.as_ref().map(|s| s.id).unwrap_or(0),
        saved_name: saved.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
        profile_empty: profile.name.is_empty(),
    };
    if searched {
        match app.grants_gov.search(&q).await {
            Ok(result) => {
                let tracked = app.store.tracked_ids("grants.gov")?;
                page.total = result.total;
                let first = u64::from(q.start) + 1;
                let last = u64::from(q.start) + result.hits.len() as u64;
                page.shown = if result.hits.is_empty() {
                    String::new()
                } else {
                    format!("{first}–{last} of {}", result.total)
                };
                page.hits = result
                    .hits
                    .iter()
                    .map(|h| hit_view(h, &tracked, &fresh, today))
                    .collect();
                let base = search_fields(&f).encode();
                let saved_part = if page.saved_id > 0 {
                    format!("&saved={}", page.saved_id)
                } else {
                    String::new()
                };
                if q.start > 0 {
                    page.prev_href = format!(
                        "/find?{base}&start={}{saved_part}",
                        q.start.saturating_sub(ROWS)
                    );
                }
                if last < result.total {
                    page.next_href = format!("/find?{base}&start={}{saved_part}", q.start + ROWS);
                }
                if let Some(s) = &saved {
                    app.store.mark_looked(s.id, now())?;
                }
            }
            Err(e) => page.error = e.to_string(),
        }
    }
    html(&page)
}

fn cats(categories: &[String]) -> String {
    categories
        .iter()
        .map(|c| format!("&cat={}", qs(c)))
        .collect()
}

fn hit_view(
    h: &grantsgov::Hit,
    tracked: &HashMap<String, i64>,
    fresh: &HashSet<String>,
    today: jiff::civil::Date,
) -> HitView {
    let (close, when, tone) = match h.close {
        Some(d) => {
            let (w, t) = countdown(d, today);
            (fmt_short(d, today), w, t)
        }
        None => (String::new(), String::new(), "plain"),
    };
    HitView {
        id: h.id.clone(),
        title: h.title.clone(),
        agency: h.agency_or_code().to_string(),
        number: h.number.clone(),
        forecast: h.status == "forecasted",
        stale: h.status == "forecasted"
            && h.open
                .is_some_and(|o| today.since(o).map(|s| s.get_days() > 365).unwrap_or(false)),
        close,
        close_iso: h.close.map(|d| d.to_string()).unwrap_or_default(),
        when,
        tone,
        new: fresh.contains(&h.id),
        tracked: tracked.get(&h.id).copied().unwrap_or(0),
        alns: h.alns.join(", "),
    }
}

// One opportunity.

#[derive(Template)]
#[template(path = "opportunity.html")]
struct OpportunityPage {
    nav: Nav,
    o: Opportunity,
    tracked: i64,
    close: String,
    close_when: String,
    close_tone: &'static str,
    posted: String,
    ceiling: String,
    floor: String,
    total: String,
    awards: String,
    cost_sharing: String,
    eligible: Vec<Check>,
    fit: String,
    fit_tone: &'static str,
    paragraphs: Vec<String>,
    eligibility: Vec<String>,
    alns: Vec<String>,
    page_url: String,
    est_post: String,
    est_award: String,
}

/// Whether the profile's organization type is among those that may apply,
/// in a sentence, and its tone: go, maybe, nogo, or plain when the listing
/// doesn't say.
pub fn fit(o: &Opportunity, profile: &Profile) -> (String, &'static str) {
    let codes = profile.org_type.eligibility_codes();
    if codes.is_empty() || o.eligible.is_empty() {
        return (
            "Read the eligibility section to see who may apply.".into(),
            "plain",
        );
    }
    let own = codes[0];
    if o.eligible.iter().any(|(c, _)| c == own || c == "99") {
        (
            format!(
                "Your profile's type, {}, may apply.",
                profile.org_type.title().to_lowercase()
            ),
            "go",
        )
    } else if o.eligible.iter().any(|(c, _)| c == "25") {
        (
            "Open to “others” the notice names: read its eligibility text to be sure you qualify."
                .into(),
            "maybe",
        )
    } else {
        (
            format!(
                "Your profile's type, {}, isn't listed among those that may apply.",
                profile.org_type.title().to_lowercase()
            ),
            "nogo",
        )
    }
}

async fn opportunity(
    State(app): State<AppState>,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
) -> WebResult {
    let f = Fields::parse(raw.as_deref().unwrap_or(""));
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(WebError::NotFound);
    }
    let o = match app.grants_gov.fetch(&id).await {
        Ok(o) => o,
        Err(e) => {
            return Ok(super::error_page(
                axum::http::StatusCode::BAD_GATEWAY,
                &e.to_string(),
                &format!(
                    "The listing is also on Grants.gov: {}",
                    grantsgov::page_url(&id)
                ),
            ));
        }
    };
    let today = app.today();
    let profile = app.store.profile()?;
    let (close, close_when, close_tone) = match o.close.or(o.est_close) {
        Some(d) => {
            let (w, t) = countdown(d, today);
            (fmt_date(d), w, t)
        }
        None => (String::new(), String::new(), "plain"),
    };
    let own = profile
        .org_type
        .eligibility_codes()
        .first()
        .copied()
        .unwrap_or("");
    let eligible = o
        .eligible
        .iter()
        .map(|(code, label)| Check {
            value: code.clone(),
            label: label.clone(),
            checked: code == own,
        })
        .collect();
    let (fit, fit_tone) = fit(&o, &profile);
    let money = |c: Option<crate::money::Cents>| c.map(|c| c.to_string()).unwrap_or_default();
    let date = |d: Option<jiff::civil::Date>| d.map(fmt_date).unwrap_or_default();
    html(&OpportunityPage {
        nav: Nav::new(&o.title, "find").notice(&f),
        tracked: app.store.grant_from("grants.gov", &o.id)?.unwrap_or(0),
        close,
        close_when,
        close_tone,
        posted: date(o.posted),
        ceiling: money(o.ceiling),
        floor: money(o.floor),
        total: money(o.total),
        awards: o.awards.map(|n| n.to_string()).unwrap_or_default(),
        cost_sharing: match o.cost_sharing {
            Some(true) => "Required".into(),
            Some(false) => "Not required".into(),
            None => String::new(),
        },
        eligible,
        fit,
        fit_tone,
        paragraphs: text::paragraphs(&o.description),
        eligibility: text::paragraphs(&o.eligibility_note),
        alns: o
            .alns
            .iter()
            .map(|(n, t)| {
                if t.is_empty() {
                    n.clone()
                } else {
                    format!("{n} · {t}")
                }
            })
            .collect(),
        page_url: grantsgov::page_url(&o.id),
        est_post: date(o.est_post),
        est_award: date(o.est_award),
        o,
    })
}

/// What the pipeline keeps of an opportunity.
pub fn new_grant(o: &Opportunity) -> NewGrant {
    let mut notes = Vec::new();
    if !o.number.is_empty() {
        notes.push(format!("Grants.gov opportunity {}.", o.number));
    }
    for (n, t) in &o.alns {
        notes.push(if t.is_empty() {
            format!("Assistance listing {n}.")
        } else {
            format!("Assistance listing {n}: {t}.")
        });
    }
    if !o.eligible.is_empty() {
        let who: Vec<&str> = o.eligible.iter().map(|(_, d)| d.as_str()).collect();
        notes.push(format!("Who may apply: {}.", who.join("; ")));
    }
    match o.cost_sharing {
        Some(true) => notes.push("Cost sharing or matching is required.".into()),
        Some(false) => notes.push("No cost sharing required.".into()),
        None => {}
    }
    if !o.close_note.is_empty() {
        notes.push(format!("Closing: {}", o.close_note));
    }
    let contact: Vec<&str> = [
        o.contact.as_str(),
        o.contact_email.as_str(),
        o.contact_phone.as_str(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    if !contact.is_empty() {
        notes.push(format!("Contact: {}.", contact.join(", ")));
    }
    let mut deadlines = Vec::new();
    if let Some(d) = o.close {
        deadlines.push(NewDeadline {
            kind: DeadlineKind::Application,
            label: String::new(),
            due: d,
        });
    } else if let Some(d) = o.est_close {
        deadlines.push(NewDeadline {
            kind: DeadlineKind::Application,
            label: "Application due (estimated, from the forecast)".into(),
            due: d,
        });
    }
    NewGrant {
        title: o.title.clone(),
        funder: o.agency.clone(),
        kind: Some(Kind::Federal),
        source: "grants.gov".into(),
        source_id: o.id.clone(),
        number: o.number.clone(),
        url: grantsgov::page_url(&o.id),
        ask: None,
        ceiling: o.ceiling,
        floor: o.floor,
        notes: notes.join("\n"),
        deadlines,
    }
}

/// What a list of search results showed of an opportunity: enough to
/// track it when Grants.gov doesn't answer for the full listing.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub title: String,
    pub agency: String,
    pub number: String,
    pub close: Option<jiff::civil::Date>,
}

/// The grant Track puts in the pipeline for Grants.gov opportunity `id`:
/// the listing in full, deadlines included. When Grants.gov doesn't answer,
/// what the results showed is kept instead, so nothing is lost and the rest
/// can be filled in later, and why comes with it; without `shown`, the
/// error comes back.
pub async fn opportunity_grant(
    grants_gov: &grantsgov::Client,
    id: &str,
    shown: Option<&Shown>,
) -> Result<(NewGrant, Option<grantsgov::Error>), grantsgov::Error> {
    let e = match grants_gov.fetch(id).await {
        Ok(o) => return Ok((new_grant(&o), None)),
        Err(e) => e,
    };
    let Some(shown) = shown else {
        return Err(e);
    };
    tracing::warn!(%id, error = %e, "tracked without the full listing");
    let g = NewGrant {
        title: if shown.title.is_empty() {
            format!("Opportunity {id}")
        } else {
            shown.title.clone()
        },
        funder: shown.agency.clone(),
        kind: Some(Kind::Federal),
        source: "grants.gov".into(),
        source_id: id.to_string(),
        number: shown.number.clone(),
        url: grantsgov::page_url(id),
        notes: "Tracked from search results while Grants.gov's full listing didn't load: check the listing for amounts and eligibility.".into(),
        deadlines: shown
            .close
            .map(|d| {
                vec![NewDeadline {
                    kind: DeadlineKind::Application,
                    label: String::new(),
                    due: d,
                }]
            })
            .unwrap_or_default(),
        ..NewGrant::default()
    };
    Ok((g, Some(e)))
}

async fn track(State(app): State<AppState>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let id = f.get("id");
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Ok(redirect_err(
            "/find",
            "That opportunity has no id to track.",
        ));
    }
    if let Some(gid) = app.store.grant_from("grants.gov", id)? {
        return Ok(redirect_msg(
            &format!("/grants/{gid}"),
            "Already in your pipeline.",
        ));
    }
    let shown = Shown {
        title: f.get("title").to_string(),
        agency: f.get("agency").to_string(),
        number: f.get("number").to_string(),
        close: f.get("close").parse().ok(),
    };
    let g = match opportunity_grant(&app.grants_gov, id, Some(&shown)).await {
        Ok((g, _)) => g,
        Err(e) => return Ok(redirect_err("/find", &e.to_string())),
    };
    let (gid, _) = app.store.add_grant(&g, By::Person, now())?;
    Ok(redirect_msg(
        &format!("/grants/{gid}"),
        "Tracked. It starts as a prospect: score it when you've read the notice.",
    ))
}

// Saved searches.

async fn save_search(State(app): State<AppState>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let query = f.get("query");
    let fields = search_fields(&Fields::parse(query));
    if !fields.has("go") {
        return Ok(redirect_err("/find", "Search first, then save the search."));
    }
    let name = if f.get("name").is_empty() {
        "My search"
    } else {
        f.get("name")
    };
    let id = app.store.add_search(name, &fields.encode(), now())?;
    // Its first run marks what is there now, so later runs know what is new.
    if let Some(s) = app.store.search(id)? {
        let app = app.clone();
        tokio::spawn(async move {
            let _ = refresh::run_one(&app, &s).await;
        });
    }
    Ok(redirect_msg(
        &format!("/find?{}&saved={id}", fields.encode()),
        "Saved. Kindling checks it twice a day and shows what's new on Home.",
    ))
}

async fn open_search(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    let s = app.store.search(id)?.ok_or(WebError::NotFound)?;
    Ok(redirect(&format!("/find?{}&saved={id}", s.query)))
}

async fn run_search(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    let s = app.store.search(id)?.ok_or(WebError::NotFound)?;
    match refresh::run_one(&app, &s).await {
        Ok(0) => Ok(redirect_msg("/", &format!("“{}”: nothing new.", s.name))),
        Ok(n) => Ok(redirect_msg("/", &format!("“{}”: {n} new.", s.name))),
        Err(why) => Ok(redirect_err("/", &why)),
    }
}

async fn delete_search(State(app): State<AppState>, Path(id): Path<i64>) -> WebResult {
    app.store.delete_search(id)?;
    Ok(redirect_msg("/", "Search deleted."))
}

// Kindling's list of funders.

pub struct FunderView {
    pub key: String,
    pub name: String,
    pub url: String,
    pub focus: String,
    pub who: String,
    pub amounts: String,
    pub cadence: String,
    pub status: &'static str,
    pub open: bool,
    pub checked: String,
    pub deadline: String,
    pub notes: String,
    pub tags: Vec<String>,
    pub tracked: i64,
}

#[derive(Template)]
#[template(path = "funders.html")]
struct FundersPage {
    nav: Nav,
    tags: Vec<Chip>,
    tag: String,
    funders: Vec<FunderView>,
}

async fn funders(State(app): State<AppState>, RawQuery(raw): RawQuery) -> WebResult {
    let f = Fields::parse(raw.as_deref().unwrap_or(""));
    let tag = f.get("tag").to_string();
    let tracked = app.store.tracked_ids("funders")?;
    let today = app.today();
    let mut tags: Vec<String> = app.funders.iter().flat_map(|x| x.tags.clone()).collect();
    tags.sort();
    tags.dedup();
    let mut list: Vec<&crate::funders::Funder> = app
        .funders
        .iter()
        .filter(|x| tag.is_empty() || x.tags.contains(&tag))
        .collect();
    crate::funders::open_first(&mut list);
    let funders = list
        .into_iter()
        .map(|x| FunderView {
            key: x.key.clone(),
            name: x.name.clone(),
            url: x.url.clone(),
            focus: x.focus.clone(),
            who: x.who.clone(),
            amounts: x.amounts.clone(),
            cadence: x.cadence.clone(),
            status: x.status_label(),
            open: x.is_open(),
            checked: x
                .checked
                .parse()
                .map(fmt_date)
                .unwrap_or_else(|_| x.checked.clone()),
            deadline: x
                .next_deadline(today)
                .map(|d| {
                    let (w, _) = countdown(d, today);
                    format!("{} ({w})", fmt_date(d))
                })
                .unwrap_or_default(),
            notes: x.notes.clone(),
            tags: x.tags.clone(),
            tracked: tracked.get(&x.key).copied().unwrap_or(0),
        })
        .collect();
    html(&FundersPage {
        nav: Nav::new("Funders for open source and tech", "find").notice(&f),
        tags: tags
            .into_iter()
            .map(|t| Chip {
                href: format!("/find/funders?tag={}", qs(&t)),
                label: t,
            })
            .collect(),
        tag,
        funders,
    })
}

async fn track_funder(State(app): State<AppState>, body: String) -> WebResult {
    let f = Fields::parse(&body);
    let key = f.get("key");
    let Some(x) = app.funders.iter().find(|x| x.key == key) else {
        return Ok(redirect_err(
            "/find/funders",
            "That funder isn't on the list.",
        ));
    };
    let today = app.today();
    let deadlines = x
        .next_deadline(today)
        .map(|due| {
            vec![NewDeadline {
                kind: DeadlineKind::Application,
                label: String::new(),
                due,
            }]
        })
        .unwrap_or_default();
    let mut notes = vec![
        format!("Funds: {}", x.focus),
        format!("Who can apply: {}", x.who),
    ];
    if !x.amounts.is_empty() {
        notes.push(format!("Amounts: {}", x.amounts));
    }
    if !x.cadence.is_empty() {
        notes.push(format!("How it takes applications: {}", x.cadence));
    }
    if !x.notes.is_empty() {
        notes.push(x.notes.clone());
    }
    notes.push(format!(
        "From Kindling's list, checked {}: confirm on the funder's page.",
        x.checked
    ));
    let g = NewGrant {
        title: x.name.clone(),
        funder: x.name.clone(),
        kind: Some(x.pipeline_kind()),
        source: "funders".into(),
        source_id: x.key.clone(),
        url: x.url.clone(),
        notes: notes.join("\n"),
        deadlines,
        ..NewGrant::default()
    };
    let (id, added) = app.store.add_grant(&g, By::Person, now())?;
    let msg = if added {
        "Tracked. Read its guidelines, then score it."
    } else {
        "Already in your pipeline."
    };
    Ok(redirect_msg(&format!("/grants/{id}"), msg))
}

#[derive(Template)]
#[template(path = "elsewhere.html")]
struct ElsewherePage {
    nav: Nav,
    state: String,
}

async fn elsewhere(State(app): State<AppState>) -> WebResult {
    let p = app.store.profile()?;
    html(&ElsewherePage {
        nav: Nav::new("Where else to look", "find"),
        state: p.state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_fills_an_unsent_form_and_the_form_wins_once_sent() {
        let p = Profile {
            org_type: OrgType::NonprofitOther,
            categories: vec!["AR".into(), "ED".into()],
            ..Profile::default()
        };
        let q = query_from(&Fields::parse(""), &p);
        assert_eq!(q.eligibilities, ["13", "25", "99"]);
        assert_eq!(q.categories, ["AR", "ED"]);
        assert!(q.forecasts);
        let q = query_from(
            &Fields::parse("go=1&q=library&who=individual&agency=nsf,+NEA"),
            &p,
        );
        assert_eq!(q.keyword, "library");
        assert_eq!(q.eligibilities, ["21", "25", "99"]);
        assert!(q.categories.is_empty());
        assert_eq!(q.agencies, ["NSF", "NEA"]);
        assert!(!q.forecasts);
        let q = query_from(
            &Fields::parse("go=1&cat=AR&cat=BOGUS&forecasts=on&start=25&aln=45.024"),
            &p,
        );
        assert_eq!(q.categories, ["AR"]);
        assert_eq!(q.aln, "45.024");
        assert_eq!(q.body()["cfda"], "45.024");
        let bad = query_from(&Fields::parse("go=1&aln=45.024%22%7D"), &p);
        assert_eq!(bad.aln, "", "only digits and dots");
        assert!(q.forecasts);
        assert_eq!(q.start, 25);
    }

    #[test]
    fn an_opportunity_becomes_a_grant_with_its_deadline_and_notes() {
        let o = grantsgov::parse_opportunity(&grantsgov::tests::opportunity_reply()).unwrap();
        let g = new_grant(&o);
        assert_eq!(g.kind, Some(Kind::Federal));
        assert_eq!(g.source_id, "100001");
        assert_eq!(g.url, "https://www.grants.gov/search-results-detail/100001");
        assert_eq!(g.deadlines.len(), 1);
        assert_eq!(g.deadlines[0].due, jiff::civil::date(2026, 12, 15));
        assert!(
            g.notes
                .contains("Assistance listing 00.001: Example Arts Program.")
        );
        assert!(g.notes.contains("No cost sharing required."));
    }

    #[test]
    fn fit_reads_the_eligible_types() {
        let mut o = grantsgov::parse_opportunity(&grantsgov::tests::opportunity_reply()).unwrap();
        let p = Profile::default();
        assert_eq!(fit(&o, &p).1, "go");
        o.eligible = vec![("25".into(), "Others".into())];
        assert_eq!(fit(&o, &p).1, "maybe");
        o.eligible = vec![("00".into(), "State governments".into())];
        assert_eq!(fit(&o, &p).1, "nogo");
    }
}
