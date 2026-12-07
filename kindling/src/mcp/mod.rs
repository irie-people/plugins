//! `kindling mcp`: Kindling's tools for agents, over the Model Context
//! Protocol on stdin and stdout. Irie hands one to every agent session, so
//! it stays small and cheap while idle: one thread blocked reading stdin and
//! one doing the work, the database opened by the first call that needs it,
//! and Grants.gov's client made by the first search.
//!
//! The protocol is JSON-RPC 2.0, one message a line, as MCP's revision
//! 2025-11-25 sets out its stdio transport and lifecycle (docs/SOURCES.md).
//! Only protocol messages go to stdout; logs go to stderr.

mod tools;

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use jiff::civil::Date;
use serde_json::{Map, Value, json};

use crate::config::Config;
use crate::funders::{self, Funder};
use crate::grantsgov;
use crate::store::Store;

/// The revisions of MCP Kindling speaks, newest first. A client asking for
/// another gets the newest.
pub const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// What an agent is told when it connects.
pub const INSTRUCTIONS: &str = "Kindling tracks this organization's grants on this computer: \
the pipeline, each grant's stage, deadlines, checklists, go/no-go scorecard, notes and history, \
and searches of Grants.gov. Amounts in the pipeline are US dollars. Never submit an application, \
and never write a whole application for a person: funders draw lines on AI (NLnet bars \
generative AI from proposals, and the Prototype Fund excludes vibe-coded work). Every change an \
agent makes is recorded in the grant's history.";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;

static NO_PARAMS: Value = Value::Null;

/// One agent's connection to Kindling.
pub struct Server {
    db: PathBuf,
    store: OnceLock<Store>,
    base_url: String,
    grants_gov_base: String,
    offline: bool,
    grants_gov: OnceLock<grantsgov::Client>,
    funders: OnceLock<Vec<Funder>>,
    tz: jiff::tz::TimeZone,
}

impl Server {
    /// A server for `cfg`'s database, its links pointing at `cfg`'s
    /// address, with dates in `tz`. Nothing is opened yet.
    pub fn new(cfg: &Config, tz: jiff::tz::TimeZone) -> Server {
        Server {
            db: cfg.db.clone(),
            store: OnceLock::new(),
            base_url: cfg.base_url(),
            grants_gov_base: cfg.grants_gov.clone(),
            offline: cfg.offline,
            grants_gov: OnceLock::new(),
            funders: OnceLock::new(),
            tz,
        }
    }

    /// The same, with a database already open, for tests.
    pub fn with_store(self, store: Store) -> Server {
        let _ = self.store.set(store);
        self
    }

    /// Whether a call has opened the database yet.
    pub fn store_is_open(&self) -> bool {
        self.store.get().is_some()
    }

    fn store(&self) -> Result<&Store, String> {
        if let Some(s) = self.store.get() {
            return Ok(s);
        }
        let opened = Store::open(&self.db).map_err(|e| {
            format!(
                "Kindling can't open its database at {}: {e}.",
                self.db.display()
            )
        })?;
        let _ = self.store.set(opened);
        self.store
            .get()
            .ok_or_else(|| "Kindling can't open its database.".to_string())
    }

    fn grants_gov(&self) -> &grantsgov::Client {
        self.grants_gov
            .get_or_init(|| grantsgov::Client::new(&self.grants_gov_base, self.offline))
    }

    fn funders(&self) -> &[Funder] {
        self.funders.get_or_init(funders::load)
    }

    fn today(&self) -> Date {
        jiff::Timestamp::now().to_zoned(self.tz.clone()).date()
    }

    /// A grant's page in Kindling.
    fn page(&self, id: i64) -> String {
        format!("{}/grants/{id}", self.base_url)
    }

    /// Answers one line of input: a message, or a batch of them. None when
    /// nothing is owed: a notification, a reply, a blank line.
    pub async fn handle_line(&self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let reply = match serde_json::from_str::<Value>(line) {
            Err(_) => Some(error(
                None,
                PARSE_ERROR,
                "Parse error: each message must be one line of JSON.",
            )),
            Ok(Value::Array(batch)) if batch.is_empty() => Some(error(
                None,
                INVALID_REQUEST,
                "Invalid request: an empty batch.",
            )),
            // Revision 2025-03-26 has batches: each gets its answer.
            Ok(Value::Array(batch)) => {
                let mut replies = Vec::new();
                for m in batch {
                    replies.extend(self.handle(m).await);
                }
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(m) => self.handle(m).await,
        };
        reply.map(|r| r.to_string())
    }

    /// Answers one message, or None when it is owed no answer.
    pub async fn handle(&self, msg: Value) -> Option<Value> {
        let Value::Object(m) = msg else {
            return Some(error(
                None,
                INVALID_REQUEST,
                "Invalid request: a message must be a JSON object.",
            ));
        };
        let id = m
            .get("id")
            .filter(|i| i.is_string() || i.is_i64() || i.is_u64())
            .cloned();
        let Some(method) = m.get("method").and_then(Value::as_str) else {
            // A reply to a request of ours: this server sends none.
            if m.contains_key("result") || m.contains_key("error") {
                return None;
            }
            return Some(error(id, INVALID_REQUEST, "Invalid request: no method."));
        };
        // A notification, with no id, is never answered, whatever it says.
        if !m.contains_key("id") {
            return None;
        }
        let Some(id) = id else {
            return Some(error(
                None,
                INVALID_REQUEST,
                "Invalid request: an id must be a string or a whole number.",
            ));
        };
        if m.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(error(
                Some(id),
                INVALID_REQUEST,
                "Invalid request: jsonrpc must be \"2.0\".",
            ));
        }
        let params = m.get("params").unwrap_or(&NO_PARAMS);
        let result = match method {
            "initialize" => Ok(initialize(params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools::list() })),
            "tools/call" => self.call(params).await,
            _ => Err((METHOD_NOT_FOUND, format!("Method not found: {method}"))),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, message)) => error(Some(id), code, &message),
        })
    }

    /// A tool call. A tool that fails answers with isError and a sentence
    /// the agent can act on; only a call that can't reach a tool is a
    /// protocol error.
    async fn call(&self, params: &Value) -> Result<Value, (i64, String)> {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err((
                INVALID_PARAMS,
                "Invalid params: tools/call needs the tool's name.".into(),
            ));
        };
        let args = match params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(a)) => a.clone(),
            Some(_) => {
                return Err((
                    INVALID_PARAMS,
                    "Invalid params: a tool's arguments must be an object.".into(),
                ));
            }
        };
        let Some(outcome) = tools::call(self, name, args).await else {
            return Err((INVALID_PARAMS, format!("Unknown tool: {name}")));
        };
        Ok(match outcome {
            Ok(v) => json!({
                "content": [{ "type": "text", "text": v.to_string() }],
                "structuredContent": v,
            }),
            Err(why) => json!({
                "content": [{ "type": "text", "text": why }],
                "isError": true,
            }),
        })
    }
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "kindling", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

/// An error reply; `id` is left out when the request's couldn't be read.
fn error(id: Option<Value>, code: i64, message: &str) -> Value {
    let mut e = json!({ "jsonrpc": "2.0", "error": { "code": code, "message": message } });
    if let Some(id) = id {
        e["id"] = id;
    }
    e
}

/// Serves MCP on stdin and stdout until stdin closes: what `kindling mcp`
/// runs. Calls are answered as they finish, several at once.
pub fn run(cfg: &Config) -> std::io::Result<()> {
    let server = Arc::new(Server::new(cfg, jiff::tz::TimeZone::system()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (lines, mut incoming) = tokio::sync::mpsc::channel::<String>(16);
    // A blocking read can't be cancelled, so stdin has a thread of its own,
    // which ends with stdin.
    std::thread::Builder::new()
        .name("stdin".into())
        .spawn(move || read_lines(lines))?;
    rt.block_on(async move {
        let mut calls = tokio::task::JoinSet::new();
        while let Some(line) = incoming.recv().await {
            let server = server.clone();
            calls.spawn(async move {
                let id = request_id(&line);
                let answer = tokio::spawn(async move { server.handle_line(&line).await }).await;
                match answer {
                    Ok(Some(reply)) => send(&reply),
                    Ok(None) => {}
                    // A bug answers its call, rather than leave the agent waiting.
                    Err(e) => {
                        tracing::error!(error = %e, "a call failed");
                        if let Some(id) = id {
                            let msg = "Internal error: Kindling hit a problem; its log says more.";
                            send(&error(Some(id), INTERNAL_ERROR, msg).to_string());
                        }
                    }
                }
            });
            while calls.try_join_next().is_some() {}
        }
        // stdin closed: finish the calls under way, then stop.
        while calls.join_next().await.is_some() {}
    });
    Ok(())
}

fn read_lines(lines: tokio::sync::mpsc::Sender<String>) {
    let mut stdin = std::io::stdin().lock();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match stdin.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf).into_owned();
                if lines.blocking_send(line).is_err() {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => {
                tracing::warn!(error = %e, "can't read stdin");
                break;
            }
        }
    }
}

/// A request's id, read ahead of handling it.
fn request_id(line: &str) -> Option<Value> {
    serde_json::from_str::<Value>(line)
        .ok()?
        .get("id")
        .filter(|i| i.is_string() || i.is_i64() || i.is_u64())
        .cloned()
}

/// One message to the client, on a line of its own.
fn send(line: &str) {
    let mut out = std::io::stdout().lock();
    let sent = out
        .write_all(line.as_bytes())
        .and_then(|()| out.write_all(b"\n"))
        .and_then(|()| out.flush());
    if let Err(e) = sent {
        // The client has gone; nothing can tell it.
        tracing::debug!(error = %e, "can't write stdout");
    }
}
