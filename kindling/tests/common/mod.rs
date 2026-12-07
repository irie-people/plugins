//! What the integration tests share: a stand-in for Grants.gov.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::routing;
use axum::{Json, Router};
use serde_json::{Value, json};

fn hit(id: u64, title: &str) -> Value {
    json!({
        "id": id.to_string(),
        "number": format!("EX-26-{id}"),
        "title": title,
        "agencyCode": "EX-AG",
        "agency": "Example Agency",
        "openDate": "10/01/2026",
        "closeDate": "12/15/2030",
        "oppStatus": "posted",
        "alnist": ["00.001"]
    })
}

/// A stand-in for Grants.gov: `hits` says how many results search2 gives.
pub async fn fake_grants_gov(hits: Arc<AtomicUsize>) -> String {
    let search = {
        let hits = hits.clone();
        move |Json(body): Json<Value>| {
            let hits = hits.clone();
            async move {
                let n = hits.load(Ordering::SeqCst);
                let list: Vec<Value> = (0..n as u64)
                    .map(|i| hit(100001 + i, &format!("Community Arts Grant {}", i + 1)))
                    .collect();
                Json(json!({
                    "errorcode": 0,
                    "msg": "Webservice Succeeds",
                    "data": {
                        "searchParams": body,
                        "hitCount": n,
                        "startRecord": 0,
                        "oppHits": list,
                        "eligibilities": [],
                        "fundingCategories": [],
                        "agencies": []
                    }
                }))
            }
        }
    };
    let fetch = |Json(body): Json<Value>| async move {
        let id = body["opportunityId"].as_u64().unwrap_or(0);
        Json(json!({
            "errorcode": 0,
            "data": {
                "id": id,
                "opportunityNumber": format!("EX-26-{id}"),
                "opportunityTitle": "Community Arts Grant 1",
                "synopsis": {
                    "agencyName": "Example Agency",
                    "agencyContactName": "Grants Office",
                    "agencyContactEmail": "grants@example.com",
                    "synopsisDesc": "<p>Funds <script>alert(1)</script>arts programs for young people.</p>",
                    "responseDate": "Dec 15, 2030 12:00:00 AM EST",
                    "postingDate": "Oct 1, 2026 12:00:00 AM EDT",
                    "costSharing": true,
                    "awardCeiling": "150000",
                    "awardFloor": "25000",
                    "expectedNumberOfAwards": "12",
                    "applicantTypes": [ { "id": "12", "description": "Nonprofits having a 501(c)(3) status with the IRS, other than institutions of higher education" } ]
                },
                "cfdas": [ { "cfdaNumber": "00.001", "programTitle": "Example Arts Program" } ]
            }
        }))
    };
    let app = Router::new()
        .route("/search2", routing::post(search))
        .route("/fetchOpportunity", routing::post(fetch));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}
