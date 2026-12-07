//! The server: Excalidraw's page, the drawings it opens and saves, and word
//! to each open page when its drawing changes on disk, as when an agent adds
//! to it.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::files::{self, NONE, Roots, WriteError};

mod assets {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

/// The header the page sends with each request of its own: a page of
/// another site can't send it without asking first, and this server never
/// says yes.
const MARK: &str = "x-excalidraw-local";

/// What the page may load and run: its own files only, and pictures and
/// fonts it makes itself.
const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' data: blob:; worker-src 'self' blob:; \
frame-src https:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub struct Options {
    pub addr: SocketAddr,
    /// Where new drawings go.
    pub folder: PathBuf,
    /// The status file Irie's Helpers tab reads, if any.
    pub status: Option<PathBuf>,
    pub roots: Roots,
    pub state: PathBuf,
}

struct App {
    o: Options,
    /// The Host headers this server answers to.
    hosts: Vec<String>,
    /// The drawings open in pages, each with its version on disk.
    watches: Mutex<HashMap<PathBuf, Watch>>,
    /// One write at a time, so two pages saving at once take turns.
    writing: tokio::sync::Mutex<()>,
}

struct Watch {
    version: String,
    stamp: Option<(SystemTime, u64)>,
    tx: broadcast::Sender<String>,
    pages: usize,
}

pub async fn run(o: Options) -> Result<(), String> {
    if !o.addr.ip().is_loopback() {
        return Err(format!(
            "{} isn't this Mac's loopback address: the server reads and writes your files, so it listens on 127.0.0.1 only.",
            o.addr
        ));
    }
    let port = o.addr.port();
    let hosts = vec![
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];
    let status = o.status.clone();
    let listener = match tokio::net::TcpListener::bind(o.addr).await {
        Ok(l) => l,
        Err(e) => {
            let why = format!("Can't listen at {}: {e}.", o.addr);
            if let Some(s) = &status {
                write_status_file(s, "error", &why, Vec::new());
            }
            return Err(why);
        }
    };
    let app = Arc::new(App {
        o,
        hosts,
        watches: Mutex::new(HashMap::new()),
        writing: tokio::sync::Mutex::new(()),
    });
    app.write_status();
    tokio::spawn(poll(app.clone()));

    let api = Router::new()
        .route("/api/file", get(get_file).put(put_file))
        .route("/api/events", get(events))
        .route("/api/list", get(list))
        .route("/api/new", post(new_drawing))
        .route("/api/library", get(get_library).put(put_library))
        .layer(DefaultBodyLimit::max(files::MAX_BYTES as usize + 1024));
    let router = Router::new()
        .merge(api)
        .fallback(asset)
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app.clone());

    eprintln!("excalidraw-local: serving http://{}/", app.o.addr);
    let serve = axum::serve(listener, router);
    tokio::select! {
        r = serve => r.map_err(|e| format!("The server stopped: {e}."))?,
        _ = stop() => {}
    }
    if let Some(s) = &app.o.status {
        write_status_file(s, "ok", "Stopped.", Vec::new());
    }
    Ok(())
}

async fn stop() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = async { match term.as_mut() { Some(t) => { t.recv().await; } None => std::future::pending::<()>().await } } => {}
    }
}

/// Answers only at the loopback address, and asks of each API request that
/// it come from this server's own page.
async fn guard(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if !app.hosts.iter().any(|h| h.eq_ignore_ascii_case(host)) {
        return plain(
            StatusCode::MISDIRECTED_REQUEST,
            "This server answers only at its own loopback address.",
        );
    }
    let path = req.uri().path();
    if path.starts_with("/api/") {
        let site = req
            .headers()
            .get("sec-fetch-site")
            .and_then(|h| h.to_str().ok());
        if let Some(s) = site
            && s != "same-origin"
            && s != "none"
        {
            return plain(
                StatusCode::FORBIDDEN,
                "Only this server's own page may ask it.",
            );
        }
        // EventSource can send no headers of its own; what it reads is
        // only versions, and another site's page can't read them.
        if path != "/api/events" && req.headers().get(MARK).map(|v| v.as_bytes()) != Some(b"1") {
            return plain(
                StatusCode::FORBIDDEN,
                "Ask as the page does, with its X-Excalidraw-Local header.",
            );
        }
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    res
}

fn plain(code: StatusCode, msg: impl Into<String>) -> Response {
    let mut r = (code, msg.into()).into_response();
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// The web app's own files; the page itself for /.
async fn asset(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match assets::ASSETS.binary_search_by(|(p, _)| (*p).cmp(path)) {
        Ok(i) => {
            let (p, bytes) = assets::ASSETS[i];
            let mut r = (StatusCode::OK, bytes).into_response();
            let h = r.headers_mut();
            h.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(content_type(p)),
            );
            let forever = p.starts_with("assets/") || p.starts_with("fonts/");
            h.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static(if forever {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-cache"
                }),
            );
            if p == "index.html" {
                h.insert(
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static(CSP),
                );
            }
            r
        }
        Err(_) if path == "index.html" => plain(
            StatusCode::SERVICE_UNAVAILABLE,
            "The page isn't built into this program: run ./build.sh in its folder, then start it again.",
        ),
        Err(_) => plain(StatusCode::NOT_FOUND, "Nothing here."),
    }
}

fn content_type(p: &str) -> &'static str {
    match p.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
}

/// A path for a header: UTF-8, its bytes outside plain ASCII escaped.
fn header_path(p: &Path) -> HeaderValue {
    let mut out = String::new();
    for b in p.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~ ".contains(&b) {
            out.push(if b == b' ' { '+' } else { b as char });
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    HeaderValue::from_str(&out).unwrap_or_else(|_| HeaderValue::from_static(""))
}

async fn get_file(State(app): State<Arc<App>>, Query(q): Query<PathQuery>) -> Response {
    let a = app.clone();
    let r = tokio::task::spawn_blocking(move || {
        let p =
            a.o.roots
                .drawing(&q.path, true)
                .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        if !p.exists() {
            return Err((
                StatusCode::NOT_FOUND,
                format!("There is no drawing at {}.", a.o.roots.tilde(&p)),
            ));
        }
        let (bytes, v) = files::read(&p).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        files::note_opened(&a.o.state, &p);
        Ok((p, bytes, v))
    })
    .await;
    match r {
        Ok(Ok((p, bytes, v))) => {
            let mut res = (StatusCode::OK, bytes).into_response();
            let h = res.headers_mut();
            h.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            h.insert(
                "x-version",
                HeaderValue::from_str(&v).unwrap_or_else(|_| HeaderValue::from_static("")),
            );
            h.insert("x-path", header_path(&p));
            res
        }
        Ok(Err((code, e))) => plain(code, e),
        Err(_) => plain(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Reading the drawing failed.",
        ),
    }
}

/// Saves a drawing, in place of the version the page says it had: a page
/// that missed a change gets 409 and the version on disk, takes the change
/// in, and saves again.
async fn put_file(
    State(app): State<Arc<App>>,
    Query(q): Query<PathQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let base = headers
        .get("x-base-version")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if base.is_empty() {
        return plain(
            StatusCode::BAD_REQUEST,
            "Say which version this replaces, in X-Base-Version (none for a new file).",
        );
    }
    let _turn = app.writing.lock().await;
    let a = app.clone();
    let r = tokio::task::spawn_blocking(move || {
        if !is_drawing(&body) {
            return Err((StatusCode::BAD_REQUEST, "That isn't a drawing: a drawing is JSON with \"type\": \"excalidraw\" and a list of elements.".to_string()));
        }
        let p = a.o.roots.drawing(&q.path, true).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        match files::write(&p, &body, &base, &a.o.state) {
            Ok(v) => Ok((p, Ok(v))),
            Err(WriteError::Conflict(v)) => Ok((p, Err(v))),
            Err(WriteError::Failed(e)) => Err((StatusCode::INTERNAL_SERVER_ERROR, e)),
        }
    })
    .await;
    match r {
        Ok(Ok((p, Ok(v)))) => {
            app.saved(&p, &v);
            let mut res = plain(StatusCode::OK, "Saved.");
            res.headers_mut().insert(
                "x-version",
                HeaderValue::from_str(&v).unwrap_or_else(|_| HeaderValue::from_static("")),
            );
            res
        }
        Ok(Ok((_, Err(v)))) => {
            let mut res = plain(
                StatusCode::CONFLICT,
                "The drawing changed on disk since this page read it.",
            );
            res.headers_mut().insert(
                "x-version",
                HeaderValue::from_str(&v).unwrap_or_else(|_| HeaderValue::from_static("")),
            );
            res
        }
        Ok(Err((code, e))) => plain(code, e),
        Err(_) => plain(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Saving the drawing failed.",
        ),
    }
}

/// Whether bytes are a drawing's JSON: an object of type excalidraw with a
/// list of elements.
pub fn is_drawing(bytes: &[u8]) -> bool {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(v) => {
            v.get("type").and_then(|t| t.as_str()) == Some("excalidraw")
                && v.get("elements").is_some_and(|e| e.is_array())
        }
        Err(_) => false,
    }
}

/// Word of each version the drawing takes on disk, the one it has first.
async fn events(State(app): State<Arc<App>>, Query(q): Query<PathQuery>) -> Response {
    let a = app.clone();
    let found = tokio::task::spawn_blocking(move || {
        let p = a.o.roots.drawing(&q.path, true)?;
        let v = files::current_version(&p)?;
        Ok::<_, String>((p, v))
    })
    .await;
    let (p, v) = match found {
        Ok(Ok(x)) => x,
        Ok(Err(e)) => return plain(StatusCode::BAD_REQUEST, e),
        Err(_) => {
            return plain(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Looking at the drawing failed.",
            );
        }
    };
    let (first, rx, page) = app.subscribe(&p, v);
    let stream = futures_util::stream::unfold(
        (Some(first), rx, page),
        |(first, mut rx, page)| async move {
            if let Some(v) = first {
                return Some((
                    Ok::<_, Infallible>(Event::default().event("version").data(v)),
                    (None, rx, page),
                ));
            }
            loop {
                match rx.recv().await {
                    Ok(v) => {
                        return Some((
                            Ok(Event::default().event("version").data(v)),
                            (None, rx, page),
                        ));
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return None,
                }
            }
        },
    );
    let mut res = Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// A page with a drawing open: while it lasts, the drawing is watched.
struct Page {
    app: Arc<App>,
    path: PathBuf,
}

impl Drop for Page {
    fn drop(&mut self) {
        {
            let mut w = self.app.watches.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(x) = w.get_mut(&self.path) {
                x.pages = x.pages.saturating_sub(1);
                if x.pages == 0 {
                    w.remove(&self.path);
                }
            }
        }
        self.app.write_status();
    }
}

impl App {
    fn subscribe(
        self: &Arc<Self>,
        p: &Path,
        version: String,
    ) -> (String, broadcast::Receiver<String>, Page) {
        let (first, rx) = {
            let mut w = self.watches.lock().unwrap_or_else(|e| e.into_inner());
            let x = w.entry(p.to_path_buf()).or_insert_with(|| Watch {
                version,
                stamp: stat(p),
                tx: broadcast::channel(16).0,
                pages: 0,
            });
            x.pages += 1;
            (x.version.clone(), x.tx.subscribe())
        };
        self.write_status();
        (
            first,
            rx,
            Page {
                app: self.clone(),
                path: p.to_path_buf(),
            },
        )
    }

    /// A page saved the drawing: every page showing it hears of the new
    /// version, and the one that saved it knows it already.
    fn saved(&self, p: &Path, v: &str) {
        let mut w = self.watches.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(x) = w.get_mut(p) {
            x.stamp = stat(p);
            if x.version != v {
                x.version = v.to_string();
                let _ = x.tx.send(v.to_string());
            }
        }
    }

    /// The drawing changed on disk, as an agent or another app wrote it.
    fn changed(&self, p: &Path, stamp: Option<(SystemTime, u64)>, v: String) {
        let mut w = self.watches.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(x) = w.get_mut(p) {
            x.stamp = stamp;
            if x.version != v {
                x.version = v.clone();
                let _ = x.tx.send(v);
            }
        }
    }

    /// Tells Irie's Helpers tab where the server is and which drawings are
    /// open.
    fn write_status(&self) {
        let Some(path) = &self.o.status else { return };
        let open: Vec<PathBuf> = {
            let w = self.watches.lock().unwrap_or_else(|e| e.into_inner());
            let mut v: Vec<PathBuf> = w
                .iter()
                .filter(|(_, x)| x.pages > 0)
                .map(|(p, _)| p.clone())
                .collect();
            v.sort();
            v
        };
        let mut items: Vec<serde_json::Value> = open
            .iter()
            .map(|p| {
                serde_json::json!({
                    "title": files::title(p),
                    "detail": format!("{} · open", self.o.roots.tilde(p.parent().unwrap_or(p))),
                })
            })
            .collect();
        for p in files::recent(&self.o.state) {
            if items.len() >= 20 {
                break;
            }
            if open.contains(&p) {
                continue;
            }
            items.push(serde_json::json!({
                "title": files::title(&p),
                "detail": self.o.roots.tilde(p.parent().unwrap_or(&p)),
            }));
        }
        let line = match open.len() {
            0 => format!("At http://{}/ · no drawing open", self.o.addr),
            1 => format!(
                "At http://{}/ · {} open",
                self.o.addr,
                files::title(&open[0])
            ),
            n => format!("At http://{}/ · {n} drawings open", self.o.addr),
        };
        write_status_file(path, "ok", &line, items);
    }
}

fn write_status_file(path: &Path, state: &str, line: &str, items: Vec<serde_json::Value>) {
    let body = serde_json::json!({ "state": state, "line": line, "items": items });
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(&body) {
        let _ = files::put(path, text.as_bytes());
    }
}

fn stat(p: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Looks at each open drawing twice a second, and tells its pages when it
/// changed on disk.
async fn poll(app: Arc<App>) {
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let watched: Vec<(PathBuf, Option<(SystemTime, u64)>)> = {
            let w = app.watches.lock().unwrap_or_else(|e| e.into_inner());
            w.iter().map(|(p, x)| (p.clone(), x.stamp)).collect()
        };
        if watched.is_empty() {
            continue;
        }
        let a = app.clone();
        let _ = tokio::task::spawn_blocking(move || {
            for (p, old) in watched {
                let now = stat(&p);
                if now == old {
                    continue;
                }
                let v = match now {
                    None => NONE.to_string(),
                    Some(_) => match files::read(&p) {
                        Ok((_, v)) => v,
                        Err(_) => continue,
                    },
                };
                a.changed(&p, now, v);
            }
        })
        .await;
    }
}

#[derive(Serialize)]
struct Item {
    path: String,
    name: String,
    place: String,
    modified: u64,
}

#[derive(Serialize)]
struct Listing {
    folder: String,
    recent: Vec<Item>,
    files: Vec<Item>,
}

async fn list(State(app): State<Arc<App>>) -> Response {
    let a = app.clone();
    let r = tokio::task::spawn_blocking(move || {
        let item = |p: &Path, t: SystemTime| Item {
            path: p.to_string_lossy().into_owned(),
            name: files::title(p),
            place: a.o.roots.tilde(p.parent().unwrap_or(p)),
            modified: files::epoch(t),
        };
        let recent = files::recent(&a.o.state)
            .into_iter()
            .filter_map(|p| {
                let t = std::fs::metadata(&p).ok()?.modified().ok()?;
                Some(item(&p, t))
            })
            .collect();
        let files = files::in_folder(&a.o.folder, 300)
            .iter()
            .map(|(p, t)| item(p, *t))
            .collect();
        Listing {
            folder: a.o.roots.tilde(&a.o.folder),
            recent,
            files,
        }
    })
    .await;
    match r {
        Ok(l) => {
            let mut res = Json(l).into_response();
            res.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            res
        }
        Err(_) => plain(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Listing the drawings failed.",
        ),
    }
}

#[derive(Deserialize)]
struct NewArgs {
    name: String,
}

/// A new, empty drawing in the folder, by the name the person gave it.
async fn new_drawing(State(app): State<Arc<App>>, Json(args): Json<NewArgs>) -> Response {
    let name = args
        .name
        .trim()
        .trim_end_matches(".excalidraw")
        .trim()
        .to_string();
    if name.is_empty() || name.chars().count() > 120 {
        return plain(
            StatusCode::BAD_REQUEST,
            "Give the drawing a name of 1 to 120 characters.",
        );
    }
    if name.starts_with('.')
        || name.contains('/')
        || name.contains(':')
        || name.chars().any(char::is_control)
    {
        return plain(
            StatusCode::BAD_REQUEST,
            "A drawing's name can't start with a dot or hold / or :.",
        );
    }
    let _turn = app.writing.lock().await;
    let a = app.clone();
    let r = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&a.o.folder)
            .map_err(|e| format!("Can't make {}: {e}.", a.o.roots.tilde(&a.o.folder)))?;
        let p = a.o.roots.drawing(
            &a.o.folder
                .join(format!("{name}.excalidraw"))
                .to_string_lossy(),
            true,
        )?;
        if p.exists() {
            return Err(format!(
                "There is a drawing called {name} in {} already.",
                a.o.roots.tilde(&a.o.folder)
            ));
        }
        match files::write(&p, files::empty_scene().as_bytes(), NONE, &a.o.state) {
            Ok(_) => Ok(p),
            Err(WriteError::Conflict(_)) => {
                Err(format!("There is a drawing called {name} already."))
            }
            Err(WriteError::Failed(e)) => Err(e),
        }
    })
    .await;
    match r {
        Ok(Ok(p)) => Json(serde_json::json!({ "path": p.to_string_lossy() })).into_response(),
        Ok(Err(e)) => plain(StatusCode::BAD_REQUEST, e),
        Err(_) => plain(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Making the drawing failed.",
        ),
    }
}

fn library_path(app: &App) -> PathBuf {
    app.o.state.join("library.excalidrawlib")
}

/// The library of shapes kept for every drawing.
async fn get_library(State(app): State<Arc<App>>) -> Response {
    let text = std::fs::read_to_string(library_path(&app)).unwrap_or_else(|_| {
        r#"{"type":"excalidrawlib","version":2,"libraryItems":[]}"#.to_string()
    });
    let mut res = (StatusCode::OK, text).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

async fn put_library(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let ok = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .is_some_and(|v| v.get("libraryItems").is_some_and(|i| i.is_array()));
    if !ok {
        return plain(
            StatusCode::BAD_REQUEST,
            "That isn't a library: it needs a list of libraryItems.",
        );
    }
    let _turn = app.writing.lock().await;
    let p = library_path(&app);
    let r = tokio::task::spawn_blocking(move || {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        files::put(&p, &body)
    })
    .await;
    match r {
        Ok(Ok(())) => plain(StatusCode::OK, "Saved."),
        Ok(Err(e)) => plain(StatusCode::INTERNAL_SERVER_ERROR, e),
        Err(_) => plain(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Saving the library failed.",
        ),
    }
}
