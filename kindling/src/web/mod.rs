//! Kindling's web app: server-rendered pages, a little JSON, and a calendar
//! feed, on this computer only.

use std::sync::Arc;

use askama::Template;
use axum::Router;
use axum::body::Body;
use axum::extract::{FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use jiff::civil::Date;

use crate::funders::Funder;
use crate::grantsgov;
use crate::store::{self, Store};

pub mod api;
pub mod assets;
pub mod find;
pub mod pages;

pub struct App {
    pub store: Store,
    pub grants_gov: grantsgov::Client,
    /// No requests leave this computer: searches say so instead.
    pub offline: bool,
    /// Where this app answers, for links in the calendar feed.
    pub base_url: String,
    pub tz: jiff::tz::TimeZone,
    pub funders: Vec<Funder>,
}

pub type AppState = Arc<App>;

impl App {
    pub fn today(&self) -> Date {
        jiff::Timestamp::now().to_zoned(self.tz.clone()).date()
    }
}

pub fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

pub(crate) const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `Dec 15, 2026`.
pub fn fmt_date(d: Date) -> String {
    format!(
        "{} {}, {}",
        MONTHS[d.month() as usize - 1],
        d.day(),
        d.year()
    )
}

/// `Dec 15`, or with the year when it isn't this one.
pub fn fmt_short(d: Date, today: Date) -> String {
    if d.year() == today.year() {
        format!("{} {}", MONTHS[d.month() as usize - 1], d.day())
    } else {
        fmt_date(d)
    }
}

/// A moment as the date and time it was here: `Nov 15, 2026, 3:05 PM`.
pub fn fmt_moment(ts: i64, tz: &jiff::tz::TimeZone) -> String {
    let Ok(t) = jiff::Timestamp::from_second(ts) else {
        return String::new();
    };
    let z = t.to_zoned(tz.clone());
    let (h, ampm) = match z.hour() {
        0 => (12, "AM"),
        h @ 1..=11 => (h, "AM"),
        12 => (12, "PM"),
        h => (h - 12, "PM"),
    };
    format!("{}, {h}:{:02} {ampm}", fmt_date(z.date()), z.minute())
}

/// Days from `today` to `due`: negative once it has passed.
pub fn days_left(due: Date, today: Date) -> i64 {
    today
        .until(due)
        .map(|s| i64::from(s.get_days()))
        .unwrap_or(0)
}

/// How far off a date is, in words, and its tone: `late` once past,
/// `soon` within a week, else `later`.
pub fn countdown(due: Date, today: Date) -> (String, &'static str) {
    let days = days_left(due, today);
    let words = match days {
        d if d < -1 => format!("{} days ago", -d),
        -1 => "yesterday".into(),
        0 => "today".into(),
        1 => "tomorrow".into(),
        d if d < 14 => format!("in {d} days"),
        d if d < 60 => format!("in {} weeks", d / 7),
        d => format!("in {} months", d / 30),
    };
    let tone = if days < 0 {
        "late"
    } else if days <= 7 {
        "soon"
    } else {
        "later"
    };
    (words, tone)
}

/// Percent-encodes a value for a query string.
pub fn qs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The fields of a form body or query string, in order, repeats kept:
/// checkboxes send one key many times, which axum's Form can't read.
#[derive(Clone, Debug, Default)]
pub struct Fields(pub Vec<(String, String)>);

impl Fields {
    pub fn parse(s: &str) -> Fields {
        Fields(
            s.split('&')
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let (k, v) = p.split_once('=').unwrap_or((p, ""));
                    (unescape(k), unescape(v))
                })
                .collect(),
        )
    }

    /// The first value of `key`, trimmed, or "".
    pub fn get(&self, key: &str) -> &str {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .unwrap_or("")
    }

    /// Every non-empty value of `key`.
    pub fn all(&self, key: &str) -> Vec<String> {
        self.0
            .iter()
            .filter(|(k, v)| k == key && !v.trim().is_empty())
            .map(|(_, v)| v.trim().to_string())
            .collect()
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Back into a query string.
    pub fn encode(&self) -> String {
        self.0
            .iter()
            .map(|(k, v)| format!("{}={}", qs(k), qs(v)))
            .collect::<Vec<_>>()
            .join("&")
    }
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// What can go wrong answering a request.
#[derive(Debug)]
pub enum WebError {
    NotFound,
    /// The request itself was wrong: a field, a date, an amount.
    Bad(String),
    Store(store::Error),
    Render(askama::Error),
}

impl From<store::Error> for WebError {
    fn from(e: store::Error) -> WebError {
        WebError::Store(e)
    }
}

impl From<askama::Error> for WebError {
    fn from(e: askama::Error) -> WebError {
        WebError::Render(e)
    }
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebError::NotFound => write!(f, "That page isn't here."),
            WebError::Bad(m) => write!(f, "{m}"),
            WebError::Store(e) => write!(f, "{e}"),
            WebError::Render(e) => write!(f, "page: {e}"),
        }
    }
}

impl std::error::Error for WebError {}

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorPage {
    nav: Nav,
    heading: String,
    detail: String,
}

pub fn error_page(status: StatusCode, heading: &str, detail: &str) -> Response {
    let page = ErrorPage {
        nav: Nav::new("Something went wrong", ""),
        heading: heading.to_string(),
        detail: detail.to_string(),
    };
    match page.render() {
        Ok(body) => (status, Html(body)).into_response(),
        Err(_) => (status, heading.to_string()).into_response(),
    }
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        match self {
            WebError::NotFound => error_page(
                StatusCode::NOT_FOUND,
                "That page isn't here.",
                "It may have been deleted. The pipeline has everything that is.",
            ),
            WebError::Bad(m) => error_page(StatusCode::BAD_REQUEST, &m, "Go back and try again."),
            other => {
                tracing::error!(error = %other, "request failed");
                error_page(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Kindling hit a problem it couldn't handle.",
                    "Nothing you typed was lost if the page before is still open. The terminal running Kindling says more.",
                )
            }
        }
    }
}

pub type WebResult<T = Response> = Result<T, WebError>;

/// axum's `Path`, with the not-found page when a segment doesn't parse.
pub struct Path<T>(pub T);

impl<T, S> FromRequestParts<S> for Path<T>
where
    T: serde::de::DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = WebError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match axum::extract::Path::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Path(value)) => Ok(Path(value)),
            Err(_) => Err(WebError::NotFound),
        }
    }
}

/// What every page's frame needs.
#[derive(Clone, Debug, Default)]
pub struct Nav {
    pub title: String,
    /// Which tab is lit: home, find, pipeline, guide, profile.
    pub active: &'static str,
    pub msg: String,
    pub err: String,
}

impl Nav {
    pub fn new(title: &str, active: &'static str) -> Nav {
        Nav {
            title: title.to_string(),
            active,
            ..Nav::default()
        }
    }

    /// Takes the notice a redirect carried: `?msg=` or `?err=`.
    pub fn notice(mut self, q: &Fields) -> Nav {
        self.msg = q.get("msg").to_string();
        self.err = q.get("err").to_string();
        self
    }
}

pub fn html<T: Template>(t: &T) -> WebResult {
    Ok(Html(t.render()?).into_response())
}

pub fn redirect(path: &str) -> Response {
    Redirect::to(path).into_response()
}

/// Back to `path`, saying `msg` there.
pub fn redirect_msg(path: &str, msg: &str) -> Response {
    let sep = if path.contains('?') { '&' } else { '?' };
    Redirect::to(&format!("{path}{sep}msg={}", qs(msg))).into_response()
}

pub fn redirect_err(path: &str, err: &str) -> Response {
    let sep = if path.contains('?') { '&' } else { '?' };
    Redirect::to(&format!("{path}{sep}err={}", qs(err))).into_response()
}

/// A plain response of another type: CSV, a calendar.
pub fn typed(content_type: &'static str, body: String) -> Response {
    let mut r = Response::new(Body::from(body));
    r.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    r
}

/// Only names for this computer reach the app. A web page elsewhere that
/// points its own name at 127.0.0.1 (DNS rebinding) gets nothing back.
async fn this_computer_only(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !is_loopback_host(host) {
        return (
            StatusCode::MISDIRECTED_REQUEST,
            "Kindling answers only at 127.0.0.1 or localhost.",
        )
            .into_response();
    }
    next.run(req).await
}

pub fn is_loopback_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
    };
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

/// Requests that change something must come from Kindling's own pages. A
/// tool on this computer, such as curl or an agent, sends neither header
/// and passes; a page on another site can't.
async fn same_origin_only(req: Request, next: Next) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        let h = req.headers();
        let fetch_site = h.get("sec-fetch-site").and_then(|v| v.to_str().ok());
        let cross = match fetch_site {
            Some("same-origin") | Some("none") => false,
            Some(_) => true,
            None => match (
                h.get(header::ORIGIN).and_then(|v| v.to_str().ok()),
                h.get(header::HOST).and_then(|v| v.to_str().ok()),
            ) {
                (Some(o), Some(host)) => !o.trim_end_matches('/').ends_with(&format!("://{host}")),
                _ => false,
            },
        };
        if cross {
            return (
                StatusCode::FORBIDDEN,
                "Refused: that came from another site.",
            )
                .into_response();
        }
    }
    next.run(req).await
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert(
        "content-security-policy",
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; \
             connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        ),
    );
    resp
}

async fn healthz() -> &'static str {
    "ok"
}

pub fn router(app: AppState) -> Router {
    Router::new()
        .route("/healthz", axum::routing::get(healthz))
        .merge(pages::routes())
        .merge(find::routes())
        .merge(api::routes())
        .merge(assets::routes())
        .fallback(|| async { WebError::NotFound.into_response() })
        .method_not_allowed_fallback(|| async {
            error_page(
                StatusCode::METHOD_NOT_ALLOWED,
                "That link works only from a button in Kindling.",
                "Open the page again and use its button.",
            )
        })
        .layer(middleware::from_fn(same_origin_only))
        .layer(middleware::from_fn(this_computer_only))
        .layer(middleware::from_fn(security_headers))
        .with_state(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn fields_keep_repeats_and_decode() {
        let f = Fields::parse("q=youth+arts&cat=AR&cat=ED&note=50%25+match&empty=&x");
        assert_eq!(f.get("q"), "youth arts");
        assert_eq!(f.all("cat"), ["AR", "ED"]);
        assert_eq!(f.get("note"), "50% match");
        assert_eq!(f.get("missing"), "");
        assert!(f.has("empty") && f.has("x"));
        assert!(f.all("empty").is_empty());
        assert_eq!(Fields::parse(&f.encode()).0, f.0);
        assert_eq!(Fields::parse("a=%E2%9C%93&b=%zz&c=%4").get("a"), "✓");
        assert_eq!(Fields::parse("b=%zz").get("b"), "%zz");
        assert_eq!(Fields::parse("c=%4").get("c"), "%4");
    }

    #[test]
    fn countdowns() {
        let t = date(2026, 11, 15);
        assert_eq!(countdown(t, t), ("today".into(), "soon"));
        assert_eq!(
            countdown(date(2026, 11, 16), t),
            ("tomorrow".into(), "soon")
        );
        assert_eq!(
            countdown(date(2026, 11, 22), t),
            ("in 7 days".into(), "soon")
        );
        assert_eq!(
            countdown(date(2026, 11, 25), t),
            ("in 10 days".into(), "later")
        );
        assert_eq!(
            countdown(date(2026, 12, 15), t),
            ("in 4 weeks".into(), "later")
        );
        assert_eq!(
            countdown(date(2027, 3, 15), t),
            ("in 4 months".into(), "later")
        );
        assert_eq!(
            countdown(date(2026, 11, 14), t),
            ("yesterday".into(), "late")
        );
        assert_eq!(
            countdown(date(2026, 11, 10), t),
            ("5 days ago".into(), "late")
        );
    }

    #[test]
    fn dates_read_the_us_way() {
        let t = date(2026, 11, 15);
        assert_eq!(fmt_date(date(2026, 12, 5)), "Dec 5, 2026");
        assert_eq!(fmt_short(date(2026, 12, 5), t), "Dec 5");
        assert_eq!(fmt_short(date(2027, 1, 5), t), "Jan 5, 2027");
    }

    #[test]
    fn only_this_computers_names() {
        for h in [
            "127.0.0.1:8585",
            "localhost:8585",
            "[::1]:8585",
            "localhost",
            "127.0.0.1",
        ] {
            assert!(is_loopback_host(h), "{h}");
        }
        for h in [
            "evil.example.com",
            "evil.example.com:8585",
            "127.0.0.1.example.com:8585",
            "192.168.1.5:8585",
            "",
        ] {
            assert!(!is_loopback_host(h), "{h}");
        }
    }
}
