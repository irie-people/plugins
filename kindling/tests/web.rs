//! The web app end to end: every page, the guards, and a grant's life from
//! a search to closeout, against a fake Grants.gov on a local port.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::fake_grants_gov;
use http_body_util::BodyExt;
use kindling::store::Store;
use kindling::web::{self, App};
use kindling::{funders, grantsgov, refresh};
use serde_json::{Value, json};
use tower::ServiceExt;

const HOST: &str = "127.0.0.1:8585";

fn app(base: &str, offline: bool) -> Arc<App> {
    Arc::new(App {
        store: Store::memory().unwrap(),
        grants_gov: grantsgov::Client::new(base, offline),
        offline,
        base_url: format!("http://{HOST}"),
        tz: jiff::tz::TimeZone::UTC,
        funders: funders::load(),
    })
}

struct Reply {
    status: StatusCode,
    location: String,
    body: String,
}

async fn send(app: &Arc<App>, req: Request<Body>) -> Reply {
    let resp = web::router(app.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let location = resp
        .headers()
        .get(header::LOCATION)
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        location,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

async fn get(app: &Arc<App>, uri: &str) -> Reply {
    send(
        app,
        Request::get(uri)
            .header(header::HOST, HOST)
            .body(Body::empty())
            .unwrap(),
    )
    .await
}

/// A form sent from one of Kindling's own pages.
async fn post(app: &Arc<App>, uri: &str, form: &str) -> Reply {
    send(
        app,
        Request::post(uri)
            .header(header::HOST, HOST)
            .header("sec-fetch-site", "same-origin")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(form.to_string()))
            .unwrap(),
    )
    .await
}

#[tokio::test]
async fn every_page_answers() {
    let a = app("http://127.0.0.1:9", true);
    for uri in [
        "/",
        "/find",
        "/find/funders",
        "/find/elsewhere",
        "/pipeline",
        "/profile",
        "/guide",
        "/grants/new",
        "/api",
        "/api/grants",
        "/api/deadlines",
        "/calendar.ics",
        "/export.csv",
        "/static/app.css",
        "/static/app.js",
        "/icon.svg",
        "/healthz",
    ] {
        let r = get(&a, uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {}", r.body);
    }
    assert_eq!(get(&a, "/grants/99").await.status, StatusCode::NOT_FOUND);
    assert_eq!(get(&a, "/grants/abc").await.status, StatusCode::NOT_FOUND);
    assert_eq!(get(&a, "/nowhere").await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        get(&a, "/find/track").await.status,
        StatusCode::METHOD_NOT_ALLOWED
    );
}

#[tokio::test]
async fn other_names_and_other_sites_are_refused() {
    let a = app("http://127.0.0.1:9", true);
    let rebinding = Request::get("/")
        .header(header::HOST, "evil.example.com:8585")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        send(&a, rebinding).await.status,
        StatusCode::MISDIRECTED_REQUEST
    );

    let cross_site = Request::post("/profile")
        .header(header::HOST, HOST)
        .header("sec-fetch-site", "cross-site")
        .body(Body::from("name=Mallory"))
        .unwrap();
    assert_eq!(send(&a, cross_site).await.status, StatusCode::FORBIDDEN);

    let other_origin = Request::post("/profile")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, "http://evil.example.com")
        .body(Body::from("name=Mallory"))
        .unwrap();
    assert_eq!(send(&a, other_origin).await.status, StatusCode::FORBIDDEN);
    assert_eq!(a.store.profile().unwrap().name, "");

    // A tool on this computer, such as curl, sends neither header.
    let tool = Request::post("/profile")
        .header(header::HOST, HOST)
        .body(Body::from("name=Riverbend+Youth+Arts"))
        .unwrap();
    assert_eq!(send(&a, tool).await.status, StatusCode::SEE_OTHER);
    assert_eq!(a.store.profile().unwrap().name, "Riverbend Youth Arts");

    let page = get(&a, "/").await;
    assert!(page.body.contains("Riverbend Youth Arts"));
}

#[tokio::test]
async fn the_profile_keeps_checkboxes_and_refuses_bad_values() {
    let a = app("http://127.0.0.1:9", true);
    let r = post(
        &a,
        "/profile",
        "name=Riverbend&org_type=fiscally_sponsored&state=OR&budget=%24480%2C000&keywords=arts+education%0D%0Arural+youth&category=AR&category=ED&category=BOGUS&document=w9&document=board&sam_expires=2027-03-01",
    )
    .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let p = a.store.profile().unwrap();
    assert_eq!(p.categories, ["AR", "ED"]);
    assert_eq!(p.documents, ["w9", "board"]);
    assert_eq!(p.keyword_list(), ["arts education", "rural youth"]);
    assert_eq!(p.budget.unwrap().to_string(), "$480,000");

    let bad = post(&a, "/profile", "name=Riverbend&budget=lots").await;
    assert!(bad.location.contains("err="), "{}", bad.location);
    assert_eq!(
        a.store.profile().unwrap().budget.unwrap().to_string(),
        "$480,000"
    );

    let find = get(&a, "/find").await;
    assert!(
        find.body.contains("arts education"),
        "the profile's keywords are quick searches"
    );
}

#[tokio::test]
async fn from_a_search_to_closeout() {
    let hits = Arc::new(AtomicUsize::new(2));
    let base = fake_grants_gov(hits.clone()).await;
    let a = app(&base, false);

    let found = get(&a, "/find?go=1&q=arts&who=nonprofit_501c3").await;
    assert_eq!(found.status, StatusCode::OK);
    assert!(
        found.body.contains("Community Arts Grant 1"),
        "{}",
        found.body
    );
    assert!(found.body.contains("1–2 of 2"));

    let detail = get(&a, "/find/opportunity/100001").await;
    assert_eq!(detail.status, StatusCode::OK);
    assert!(
        detail
            .body
            .contains("Funds arts programs for young people.")
    );
    assert!(
        !detail.body.contains("<script>alert"),
        "a listing's HTML never runs"
    );
    assert!(detail.body.contains("$150,000"));
    assert!(detail.body.contains("may apply"));

    let tracked = post(&a, "/find/track", "id=100001").await;
    assert_eq!(tracked.status, StatusCode::SEE_OTHER);
    assert!(
        tracked.location.starts_with("/grants/1?"),
        "{}",
        tracked.location
    );
    let again = post(&a, "/find/track", "id=100001").await;
    assert!(
        again.location.starts_with("/grants/1?"),
        "tracking twice opens the same grant"
    );
    assert_eq!(a.store.grants().unwrap().len(), 1);

    let page = get(&a, "/grants/1").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Community Arts Grant 1"));
    assert!(page.body.contains("Application due"));
    assert!(page.body.contains("Cost sharing or matching is required."));

    assert_eq!(
        post(&a, "/grants/1/stage", "stage=qualify").await.status,
        StatusCode::SEE_OTHER
    );
    let all_yes = "eligible=2&mission=2&program=2&time=2&capacity=2&worth=1&odds=2&relationship=1";
    post(&a, "/grants/1/score", all_yes).await;
    let g = a.store.grant(1).unwrap().unwrap();
    assert_eq!(g.scorecard.verdict().label(), "Go · 88%");

    let task = a
        .store
        .tasks(1)
        .unwrap()
        .into_iter()
        .find(|t| t.stage == kindling::model::Stage::Qualify)
        .unwrap();
    post(&a, &format!("/tasks/{}/toggle", task.id), "").await;
    assert!(
        a.store
            .tasks(1)
            .unwrap()
            .iter()
            .any(|t| t.id == task.id && t.done)
    );

    let added = post(&a, "/grants/1/deadlines", "kind=loi&due=2030-11-01&label=").await;
    assert!(added.location.contains("msg="), "{}", added.location);
    let bad_date = post(&a, "/grants/1/deadlines", "kind=loi&due=soon").await;
    assert!(bad_date.location.contains("err="));

    post(&a, "/grants/1/stage", "stage=awarded").await;
    post(
        &a,
        "/grants/1/edit",
        "award=%24120%2C000&period_start=2031-01-01&period_end=2031-12-31",
    )
    .await;
    let closeout = a
        .store
        .deadlines(1)
        .unwrap()
        .into_iter()
        .find(|d| d.label.starts_with("Closeout"))
        .expect("a closeout date");
    assert_eq!(
        closeout.due,
        jiff::civil::date(2032, 4, 29),
        "120 days after Dec 31"
    );

    let cal = get(&a, "/calendar.ics").await;
    assert!(
        cal.body
            .contains("SUMMARY:Closeout: final reports due: Community Arts Grant 1"),
        "{}",
        cal.body
    );
    assert!(cal.body.contains("DTSTART;VALUE=DATE:20320429"));

    let csv = get(&a, "/export.csv").await;
    assert!(
        csv.body
            .contains("Community Arts Grant 1,Example Agency,federal,awarded"),
        "{}",
        csv.body
    );

    let api: Value = serde_json::from_str(&get(&a, "/api/grants").await.body).unwrap();
    assert_eq!(api["grants"][0]["stage"], "awarded");
    assert_eq!(api["grants"][0]["award"], 12_000_000);

    let home = get(&a, "/").await;
    assert!(
        home.body.contains("Won so far: <strong>$120,000</strong>"),
        "{}",
        home.body
    );

    post(&a, "/grants/1/stage", "stage=closed").await;
    let refused = post(&a, "/grants/1/delete", "").await;
    assert!(refused.location.contains("err="));
    post(&a, "/grants/1/delete", "confirm=yes").await;
    assert!(a.store.grants().unwrap().is_empty());
}

#[tokio::test]
async fn a_saved_search_marks_what_is_new() {
    let hits = Arc::new(AtomicUsize::new(2));
    let base = fake_grants_gov(hits.clone()).await;
    let a = app(&base, false);
    let id = a.store.add_search("Arts", "go=1&q=arts", 1).unwrap();
    let s = a.store.search(id).unwrap().unwrap();
    assert_eq!(
        refresh::run_one(&a, &s).await.unwrap(),
        0,
        "the first run sets the baseline"
    );
    hits.store(3, Ordering::SeqCst);
    assert_eq!(refresh::run_one(&a, &s).await.unwrap(), 1);

    let home = get(&a, "/").await;
    assert!(home.body.contains("1 new"), "{}", home.body);
    let open = get(&a, &format!("/searches/{id}")).await;
    assert_eq!(open.status, StatusCode::SEE_OTHER);
    let results = get(&a, &open.location).await;
    assert!(results.body.contains("hit fresh"), "the new one is marked");
    let home = get(&a, "/").await;
    assert!(!home.body.contains("1 new"), "looking clears it");
}

#[tokio::test]
async fn offline_and_unreachable_say_so() {
    let a = app("http://127.0.0.1:9", true);
    let r = get(&a, "/find?go=1&q=arts").await;
    assert!(r.body.contains("running offline"), "{}", r.body);

    // Port 9 (discard) has nothing listening on a normal machine.
    let b = app("http://127.0.0.1:9", false);
    let r = get(&b, "/find?go=1&q=arts").await;
    assert!(r.body.contains("Grants.gov didn"), "{}", r.body);
    let d = get(&b, "/find/opportunity/100001").await;
    assert_eq!(d.status, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn the_api_adds_a_grant() {
    let a = app("http://127.0.0.1:9", true);
    let req = Request::post("/api/grants")
        .header(header::HOST, HOST)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "title": "Library fund", "funder": "Example Foundation", "ask": "25k", "due": "2030-03-01" }).to_string(),
        ))
        .unwrap();
    let r = send(&a, req).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    let one: Value = serde_json::from_str(&get(&a, "/api/grants/1").await.body).unwrap();
    assert_eq!(one["grant"]["ask"], 2_500_000);
    assert_eq!(one["grant"]["kind"], "foundation");
    assert_eq!(one["deadlines"][0]["due"], "2030-03-01");

    let bad = Request::post("/api/grants")
        .header(header::HOST, HOST)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "title": "x", "url": "javascript:alert(1)" }).to_string(),
        ))
        .unwrap();
    assert_eq!(send(&a, bad).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn funders_on_the_list_can_be_tracked() {
    let a = app("http://127.0.0.1:9", true);
    let Some(first) = a.funders.first().cloned() else {
        return;
    };
    let r = post(&a, "/find/funders/track", &format!("key={}", first.key)).await;
    assert!(r.location.starts_with("/grants/1"), "{}", r.location);
    let page = get(&a, "/find/funders").await;
    assert!(page.body.contains("In pipeline"));
    let none = post(&a, "/find/funders/track", "key=not-a-funder").await;
    assert!(none.location.contains("err="));
}
