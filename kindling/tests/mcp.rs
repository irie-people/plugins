//! `kindling mcp` in-process: the protocol's messages, each tool against a
//! scratch store, and search and tracking against a fake Grants.gov.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use jiff::tz::TimeZone;
use kindling::config::Config;
use kindling::mcp::{Server, VERSIONS};
use kindling::store::Store;
use serde_json::{Value, json};

fn config(args: &[&str]) -> Config {
    let all = std::iter::once("mcp").chain(args.iter().copied());
    Config::from_args(all.map(String::from), None, None).unwrap()
}

/// A server on a store in memory, its Grants.gov at `grants_gov`.
fn server(grants_gov: &str, offline: bool) -> Server {
    let mut args = vec!["--grants-gov", grants_gov];
    if offline {
        args.push("--offline");
    }
    Server::new(&config(&args), TimeZone::UTC).with_store(Store::memory().unwrap())
}

/// A folder of this test's own, empty.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Sends a line and reads the one-line answer.
async fn ask_line(s: &Server, line: &str) -> Value {
    let reply = s.handle_line(line).await.expect("an answer");
    assert!(!reply.contains('\n'), "one line: {reply}");
    serde_json::from_str(&reply).unwrap()
}

async fn ask(s: &Server, msg: Value) -> Value {
    ask_line(s, &msg.to_string()).await
}

async fn call(s: &Server, tool: &str, arguments: Value) -> Value {
    let r = ask(
        s,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": arguments }
        }),
    )
    .await;
    assert!(r.get("error").is_none(), "{tool}: {r}");
    r["result"].clone()
}

/// A tool's answer, which must be a success: its object, the same as text
/// and as structured content.
async fn ok(s: &Server, tool: &str, arguments: Value) -> Value {
    let r = call(s, tool, arguments).await;
    assert_ne!(r["isError"], true, "{tool}: {r}");
    assert_eq!(r["content"][0]["type"], "text");
    let text: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, r["structuredContent"], "{tool}");
    text
}

/// A tool's failure, as the sentence it gives.
async fn fails(s: &Server, tool: &str, arguments: Value) -> String {
    let r = call(s, tool, arguments).await;
    assert_eq!(r["isError"], true, "{tool}: {r}");
    assert!(r.get("structuredContent").is_none());
    r["content"][0]["text"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn initialize_agrees_a_version_and_opens_nothing() {
    let dir = scratch("init");
    let db = dir.join("kindling.db");
    let s = Server::new(
        &config(&["--db", db.to_str().unwrap(), "--offline"]),
        TimeZone::UTC,
    );
    let init = |version: &str| {
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": version,
                "capabilities": {},
                "clientInfo": { "name": "example-client", "version": "1.0" }
            }
        })
    };
    for v in VERSIONS {
        let r = ask(&s, init(v)).await;
        assert_eq!(r["jsonrpc"], "2.0");
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], v);
    }
    assert_eq!(
        VERSIONS,
        ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
    );
    let r = ask(&s, init("2099-01-01")).await;
    assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
    let r = ask(
        &s,
        json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize" }),
    )
    .await;
    assert_eq!(r["id"], "a");
    let result = &r["result"];
    assert_eq!(result["protocolVersion"], "2025-11-25");
    assert_eq!(result["capabilities"], json!({ "tools": {} }));
    assert_eq!(
        result["serverInfo"],
        json!({ "name": "kindling", "version": env!("CARGO_PKG_VERSION") })
    );
    let said = result["instructions"].as_str().unwrap();
    for words in [
        "on this computer",
        "US dollars",
        "Never submit an application",
        "never write a whole application",
        "NLnet bars generative AI",
        "Prototype Fund excludes vibe-coded work",
        "recorded in the grant's history",
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }
    assert_eq!(
        s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .await,
        None
    );
    assert!(!s.store_is_open() && !db.exists(), "nothing opened yet");
    ok(&s, "funders", json!({})).await;
    assert!(!s.store_is_open(), "the funders list needs no database");
    ok(&s, "pipeline", json!({})).await;
    assert!(s.store_is_open() && db.exists(), "opened by the first call");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn tools_list_describes_every_tool() {
    let s = server("http://127.0.0.1:9", true);
    let r = ask(
        &s,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )
    .await;
    let tools = r["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "pipeline",
            "grant",
            "deadlines",
            "search",
            "opportunity",
            "funders",
            "profile",
            "track",
            "set_stage",
            "add_note",
            "check_task",
            "add_deadline"
        ]
    );
    for t in tools {
        let name = t["name"].as_str().unwrap();
        assert!(t["description"].as_str().unwrap().len() > 60, "{name}");
        let schema = &t["inputSchema"];
        assert_eq!(schema["type"], "object", "{name}");
        assert_eq!(schema["additionalProperties"], false, "{name}");
        let props = schema["properties"].as_object().unwrap();
        for (p, v) in props {
            assert!(
                v["description"].as_str().is_some_and(|d| d.len() > 10),
                "{name}.{p}"
            );
            assert!(v["type"].is_string(), "{name}.{p}");
        }
        for req in schema["required"].as_array().into_iter().flatten() {
            assert!(props.contains_key(req.as_str().unwrap()), "{name}: {req}");
        }
        let read_only = t["annotations"]["readOnlyHint"] == true;
        let changes = [
            "track",
            "set_stage",
            "add_note",
            "check_task",
            "add_deadline",
        ];
        assert_eq!(read_only, !changes.contains(&name), "{name}");
        // Each answers its own name, if only to refuse an argument it
        // doesn't take: as a tool's failure, not a protocol error.
        assert!(
            fails(&s, name, json!({ "bogus": 1 }))
                .await
                .contains("unknown field `bogus`")
        );
    }
}

#[tokio::test]
async fn notifications_replies_and_blank_lines_get_no_answer() {
    let s = server("http://127.0.0.1:9", true);
    for line in [
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#,
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"pipeline"}}"#,
        r#"{"jsonrpc":"2.0","method":"no/such/thing"}"#,
        r#"{"jsonrpc":"2.0","id":5,"result":{}}"#,
        r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#,
        "",
        "   ",
    ] {
        assert_eq!(s.handle_line(line).await, None, "{line}");
    }
}

#[tokio::test]
async fn bad_json_unknown_methods_and_malformed_requests() {
    let s = server("http://127.0.0.1:9", true);
    let r = ask_line(&s, "{not json").await;
    assert_eq!(r["error"]["code"], -32700);
    assert!(
        r.get("id").is_none(),
        "an id that can't be read is left out"
    );

    let r = ask(
        &s,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "resources/list" }),
    )
    .await;
    assert_eq!(r["error"]["code"], -32601);
    assert_eq!(r["id"], 7);

    let r = ask(&s, json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" })).await;
    assert_eq!(r, json!({ "jsonrpc": "2.0", "id": "p", "result": {} }));

    let r = ask(
        &s,
        json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": "delete_everything" } }),
    )
    .await;
    assert_eq!(r["error"]["code"], -32602, "an unknown tool");
    let r = ask(
        &s,
        json!({ "jsonrpc": "2.0", "id": 10, "method": "tools/call", "params": { "name": "grant", "arguments": [1] } }),
    )
    .await;
    assert_eq!(
        r["error"]["code"], -32602,
        "arguments that aren't an object"
    );

    let r = ask(
        &s,
        json!({ "jsonrpc": "2.0", "id": null, "method": "ping" }),
    )
    .await;
    assert_eq!(r["error"]["code"], -32600);
    let r = ask(&s, json!({ "id": 11, "method": "ping" })).await;
    assert_eq!(
        (r["error"]["code"].clone(), r["id"].clone()),
        (json!(-32600), json!(11))
    );
    let r = ask(&s, json!([1, 2])).await;
    assert_eq!(r[0]["error"]["code"], -32600);
    assert_eq!(ask_line(&s, "[]").await["error"]["code"], -32600);

    let both = ask_line(
        &s,
        r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":2,"method":"ping"}]"#,
    )
    .await;
    assert_eq!(
        both.as_array().unwrap().len(),
        2,
        "a batch answers its requests"
    );
}

#[tokio::test]
async fn tools_follow_a_grant_and_say_an_agent_did_it() {
    let s = server("http://127.0.0.1:9", true);
    assert_eq!(ok(&s, "pipeline", json!({})).await["count"], 0);

    let t = ok(
        &s,
        "track",
        json!({
            "title": "Library fund", "funder": "Example Foundation", "ask": "25k",
            "due": "2030-03-01", "url": "https://example.com/fund", "notes": "From the newsletter."
        }),
    )
    .await;
    assert_eq!(t["added"], true);
    let id = t["id"].as_i64().unwrap();
    assert_eq!(t["page"], format!("http://127.0.0.1:8585/grants/{id}"));

    let p = ok(&s, "pipeline", json!({})).await;
    let g = &p["grants"][0];
    assert_eq!(g["title"], "Library fund");
    assert_eq!(g["kind"], "foundation");
    assert_eq!(g["stage"], "prospect");
    assert_eq!(g["ask"], "$25,000");
    assert_eq!(g["award"], Value::Null);
    assert_eq!(g["verdict"], Value::Null);
    assert_eq!(g["next_deadline"]["due"], "2030-03-01");
    assert!(g["next_deadline"]["days_left"].as_i64().unwrap() > 0);
    assert_eq!(g["checklist"], "0/2");
    assert_eq!(g["page"], t["page"]);

    let moved = ok(&s, "set_stage", json!({ "id": id, "stage": "write" })).await;
    assert_eq!(
        (moved["moved"].clone(), moved["stage_name"].clone()),
        (json!(true), json!("Writing"))
    );
    let still = ok(&s, "set_stage", json!({ "id": id, "stage": "write" })).await;
    assert_eq!(still["moved"], false);
    ok(
        &s,
        "add_note",
        json!({ "id": id, "text": "The program officer says letters of support help." }),
    )
    .await;
    let d = ok(
        &s,
        "add_deadline",
        json!({ "id": id, "kind": "report", "label": "Year 1 report", "due": "2031-01-15" }),
    )
    .await;
    assert_eq!(d["name"], "Year 1 report");
    assert_eq!(d["grant_id"], id);
    let late = ok(
        &s,
        "add_deadline",
        json!({ "id": id, "kind": "loi", "due": "2020-01-02" }),
    )
    .await;
    assert_eq!(late["name"], "Letter of inquiry due");
    assert!(late["days_left"].as_i64().unwrap() < 0);

    let full = ok(&s, "grant", json!({ "id": id })).await;
    assert_eq!(full["stage"], "write");
    assert_eq!(full["next_stage"], "submitted");
    assert_eq!(full["url"], "https://example.com/fund");
    assert_eq!(
        full["notes"],
        "From the newsletter.\n\nThe program officer says letters of support help."
    );
    assert_eq!(full["deadlines"].as_array().unwrap().len(), 3);
    assert_eq!(full["scorecard"]["answers"].as_array().unwrap().len(), 8);
    let now = full["checklist"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["current"] == true)
        .unwrap()
        .clone();
    assert_eq!(now["stage"], "write");
    let task = &now["tasks"][0];
    let ticked = ok(
        &s,
        "check_task",
        json!({ "task_id": task["id"], "done": true }),
    )
    .await;
    assert_eq!(ticked["changed"], true);
    let again = ok(
        &s,
        "check_task",
        json!({ "task_id": task["id"], "done": true }),
    )
    .await;
    assert_eq!(again["changed"], false, "no change, no history");

    let full = ok(&s, "grant", json!({ "id": id })).await;
    let history: Vec<&str> = full["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["what"].as_str().unwrap())
        .collect();
    let tick = format!("An agent ticked “{}”", task["text"].as_str().unwrap());
    assert_eq!(
        history,
        [
            tick.as_str(),
            "An agent added a date: Letter of inquiry due, Jan 2, 2020",
            "An agent added a date: Year 1 report, Jan 15, 2031",
            "An agent added a note: “The program officer says letters of support help.”",
            "An agent moved it from Prospect to Writing",
            "An agent added it",
        ]
    );

    let soon = ok(&s, "deadlines", json!({})).await;
    assert_eq!(soon["days"], 30);
    let late = &soon["deadlines"][0];
    assert_eq!(soon["count"], 1, "only the late one is within 30 days");
    assert_eq!(late["grant"], "Library fund");
    assert_eq!(late["stage"], "write");
    assert!(late["days_left"].as_i64().unwrap() < -2000);
    let all = ok(&s, "deadlines", json!({ "days": 3660 })).await;
    let dues: Vec<&str> = all["deadlines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["due"].as_str().unwrap())
        .collect();
    assert_eq!(
        dues,
        ["2020-01-02", "2030-03-01", "2031-01-15"],
        "late ones first"
    );

    let p = ok(&s, "profile", json!({})).await;
    assert_eq!(p["org_type"], "nonprofit_501c3");
    assert_eq!(p["documents"].as_array().unwrap().len(), 11);
    assert_eq!(p["page"], "http://127.0.0.1:8585/profile");

    let all = ok(&s, "funders", json!({})).await;
    let n = all["count"].as_u64().unwrap();
    assert!(n >= 10);
    for f in all["funders"].as_array().unwrap() {
        let checked = f["checked"].as_str().unwrap();
        assert!(checked.parse::<jiff::civil::Date>().is_ok(), "{f}");
    }
    let some = ok(&s, "funders", json!({ "q": "NLnet" })).await;
    let m = some["count"].as_u64().unwrap();
    assert!(m >= 1 && m < n, "{m} of {n}");
    for f in some["funders"].as_array().unwrap() {
        assert!(f.to_string().to_lowercase().contains("nlnet"));
    }
}

#[tokio::test]
async fn tools_refuse_in_sentences() {
    let s = server("http://127.0.0.1:9", true);
    let t = ok(&s, "track", json!({ "title": "Local fund" })).await;
    let id = t["id"].as_i64().unwrap();
    for (tool, args, says) in [
        ("grant", json!({ "id": 999 }), "There's no grant 999"),
        ("grant", json!({}), "missing field `id`"),
        ("grant", json!({ "id": "one" }), "invalid type"),
        (
            "set_stage",
            json!({ "id": id, "stage": "writing" }),
            "There's no stage",
        ),
        (
            "set_stage",
            json!({ "id": 999, "stage": "write" }),
            "There's no grant",
        ),
        ("add_note", json!({ "id": id, "text": "  " }), "empty"),
        (
            "add_note",
            json!({ "id": id, "text": "x".repeat(5_001) }),
            "too long",
        ),
        (
            "add_note",
            json!({ "id": 999, "text": "Hello." }),
            "There's no grant",
        ),
        (
            "check_task",
            json!({ "task_id": 99_999, "done": true }),
            "There's no task",
        ),
        (
            "check_task",
            json!({ "task_id": 1 }),
            "missing field `done`",
        ),
        (
            "add_deadline",
            json!({ "id": id, "kind": "application", "due": "soon" }),
            "isn't a date",
        ),
        (
            "add_deadline",
            json!({ "id": id, "kind": "party", "due": "2030-01-01" }),
            "There's no kind",
        ),
        ("deadlines", json!({ "days": 4000 }), "0 to 3660"),
        ("deadlines", json!({ "days": -1 }), "0 to 3660"),
        ("track", json!({}), "A grant needs a title."),
        (
            "track",
            json!({ "title": "x", "url": "javascript:alert(1)" }),
            "https://",
        ),
        (
            "track",
            json!({ "title": "x", "ask": "lots" }),
            "isn't an amount",
        ),
        (
            "track",
            json!({ "title": "x", "kind": "lottery" }),
            "isn't one of",
        ),
        (
            "track",
            json!({ "title": "x", "due": "2030-02-30" }),
            "isn't a date",
        ),
        (
            "track",
            json!({ "opportunity": "100001", "kind": "state" }),
            "kind and url",
        ),
        ("track", json!({ "opportunity": "abc" }), "digits"),
        ("opportunity", json!({ "id": "abc" }), "digits"),
        (
            "search",
            json!({ "category": "AR, XX" }),
            "\"XX\" isn't a Grants.gov category",
        ),
        (
            "search",
            json!({ "eligibility": "martians" }),
            "no organization type",
        ),
        ("pipeline", json!({ "x": 1 }), "unknown field `x`"),
    ] {
        let why = fails(&s, tool, args).await;
        assert!(why.contains(says), "{tool}: {why}");
        assert!(why.ends_with('.'), "a sentence: {why}");
    }
    assert_eq!(
        ok(&s, "pipeline", json!({})).await["count"],
        1,
        "nothing half-made"
    );
}

#[tokio::test]
async fn search_opportunity_and_track_through_grants_gov() {
    let base = common::fake_grants_gov(Arc::new(AtomicUsize::new(2))).await;
    let s = server(&base, false);
    let found = ok(&s, "search", json!({ "q": "arts", "category": "AR" })).await;
    assert_eq!(found["total"], 2);
    assert_eq!(found["next_start"], Value::Null);
    assert_eq!(
        found["searched"],
        json!({ "q": "arts", "eligibility": "nonprofit_501c3", "categories": ["AR"], "agencies": [], "forecasts": true })
    );
    let hit = &found["hits"][0];
    assert_eq!(hit["id"], "100001");
    assert_eq!(hit["number"], "EX-26-100001");
    assert_eq!(hit["title"], "Community Arts Grant 1");
    assert_eq!(hit["agency"], "Example Agency");
    assert_eq!(hit["open"], "2026-10-01");
    assert_eq!(hit["close"], "2030-12-15");
    assert_eq!(hit["status"], "posted");
    assert_eq!(hit["grant_id"], Value::Null);

    let o = ok(&s, "opportunity", json!({ "id": "100001" })).await;
    assert_eq!(o["title"], "Community Arts Grant 1");
    assert_eq!(o["ceiling"], "$150,000");
    assert_eq!(o["close"], "2030-12-15");
    assert_eq!(o["cost_sharing"], true);
    assert_eq!(o["may_you_apply"]["answer"], "yes");
    assert!(
        o["may_you_apply"]["why"]
            .as_str()
            .unwrap()
            .contains("may apply")
    );
    assert!(
        o["description"]
            .as_str()
            .unwrap()
            .contains("Funds arts programs for young people.")
    );
    assert!(!o.to_string().contains('<'), "plain text only: {o}");
    assert_eq!(
        o["listing"],
        "https://www.grants.gov/search-results-detail/100001"
    );
    assert_eq!(o["grant_id"], Value::Null);

    let t = ok(
        &s,
        "track",
        json!({ "opportunity": "100001", "ask": "$40,000", "notes": "Found by an agent." }),
    )
    .await;
    assert_eq!(t["added"], true);
    let id = t["id"].as_i64().unwrap();
    let g = ok(&s, "grant", json!({ "id": id })).await;
    assert_eq!(g["kind"], "federal");
    assert_eq!(g["source"], "grants.gov");
    assert_eq!(g["source_id"], "100001");
    assert_eq!(g["ceiling"], "$150,000");
    assert_eq!(g["ask"], "$40,000");
    assert_eq!(g["deadlines"][0]["name"], "Application due");
    assert_eq!(g["deadlines"][0]["due"], "2030-12-15");
    let notes = g["notes"].as_str().unwrap();
    assert!(
        notes.contains("Cost sharing or matching is required."),
        "{notes}"
    );
    assert!(notes.ends_with("\n\nFound by an agent."), "{notes}");
    assert_eq!(
        g["history"][0]["what"],
        "An agent tracked it from grants.gov"
    );

    let again = ok(&s, "track", json!({ "opportunity": 100001 })).await;
    assert_eq!(
        (again["added"].clone(), again["id"].clone()),
        (json!(false), json!(id))
    );
    assert!(again["message"].as_str().unwrap().contains("already"));
    let found = ok(&s, "search", json!({ "q": "arts" })).await;
    assert_eq!(found["hits"][0]["grant_id"], id);
    assert_eq!(found["hits"][1]["grant_id"], Value::Null);
    let o = ok(&s, "opportunity", json!({ "id": 100001 })).await;
    assert_eq!(o["grant_id"], id);
}

#[tokio::test]
async fn offline_says_so_and_tracks_from_what_search_showed() {
    let s = server("http://127.0.0.1:9", true);
    assert!(fails(&s, "search", json!({})).await.contains("offline"));
    assert!(
        fails(&s, "opportunity", json!({ "id": "100001" }))
            .await
            .contains("offline")
    );
    let why = fails(&s, "track", json!({ "opportunity": "100001" })).await;
    assert!(why.contains("give its title"), "{why}");
    let t = ok(
        &s,
        "track",
        json!({ "opportunity": "100001", "title": "Community Arts Grant 1", "funder": "Example Agency", "number": "EX-26-100001", "due": "2030-12-15" }),
    )
    .await;
    assert_eq!(t["added"], true);
    assert!(
        t["message"]
            .as_str()
            .unwrap()
            .contains("without Grants.gov's full listing")
    );
    let g = ok(&s, "grant", json!({ "id": t["id"] })).await;
    assert_eq!(g["title"], "Community Arts Grant 1");
    assert_eq!(g["funder"], "Example Agency");
    assert_eq!(g["source_id"], "100001");
    assert_eq!(g["deadlines"][0]["due"], "2030-12-15");
}
