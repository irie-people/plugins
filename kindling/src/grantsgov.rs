//! Grants.gov's public API: search2 to find opportunities, fetchOpportunity
//! for one in full. Neither needs a key. Replies are read loosely, field by
//! field, so a field that comes back as a number one day and a string the
//! next, or goes missing, costs that field and nothing else.

use std::time::Duration;

use jiff::civil::Date;
use serde_json::{Value, json};

use crate::money::Cents;
use crate::text;

pub const DEFAULT_BASE: &str = "https://api.grants.gov/v1/api";

/// Grants.gov writes 01/01/2099 for an opportunity with no fixed closing
/// date: anything this far off is no date at all.
fn real_deadline(d: Date) -> Option<Date> {
    (d.year() < 2090).then_some(d)
}

/// The public page of an opportunity on Grants.gov.
pub fn page_url(id: &str) -> String {
    format!("https://www.grants.gov/search-results-detail/{id}")
}

/// A search, as the Find page asks it.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub keyword: String,
    /// Eligibility codes, such as 12 for a 501(c)(3) nonprofit.
    pub eligibilities: Vec<String>,
    /// Category of funding activity codes, such as ED.
    pub categories: Vec<String>,
    /// Agency codes, such as HHS or NSF.
    pub agencies: Vec<String>,
    /// An assistance listing number, such as 45.024. search2 reads it as
    /// `cfda`; the `aln` its documents name is ignored.
    pub aln: String,
    /// Forecasts as well as posted opportunities.
    pub forecasts: bool,
    /// One of SORTS: "" for Grants.gov's best match.
    pub sort: String,
    pub start: u32,
    pub rows: u32,
}

/// The orders search2 can sort by, with their names.
pub const SORTS: [(&str, &str); 3] = [
    ("", "Best match"),
    ("openDate|desc", "Newest first"),
    ("closeDate|asc", "Closing soonest"),
];

impl Default for Query {
    fn default() -> Query {
        Query {
            keyword: String::new(),
            eligibilities: Vec::new(),
            categories: Vec::new(),
            agencies: Vec::new(),
            aln: String::new(),
            forecasts: true,
            sort: String::new(),
            start: 0,
            rows: 25,
        }
    }
}

impl Query {
    /// The body search2 takes.
    pub fn body(&self) -> Value {
        json!({
            "rows": self.rows,
            "startRecordNum": self.start,
            "keyword": self.keyword,
            "oppNum": "",
            "eligibilities": self.eligibilities.join("|"),
            "agencies": self.agencies.join("|"),
            "oppStatuses": if self.forecasts { "forecasted|posted" } else { "posted" },
            "cfda": self.aln,
            "fundingCategories": self.categories.join("|"),
            "sortBy": self.sort,
        })
    }
}

/// One opportunity in a list of results.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Hit {
    pub id: String,
    pub number: String,
    pub title: String,
    pub agency: String,
    pub agency_code: String,
    pub open: Option<Date>,
    pub close: Option<Date>,
    /// posted or forecasted.
    pub status: String,
    /// Assistance listing numbers, such as 93.243.
    pub alns: Vec<String>,
}

impl Hit {
    /// The agency's name, or its code when the result gives no name.
    pub fn agency_or_code(&self) -> &str {
        if self.agency.is_empty() {
            &self.agency_code
        } else {
            &self.agency
        }
    }
}

/// A value to narrow a search by, with how many results have it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Facet {
    pub value: String,
    pub label: String,
    pub count: u64,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Page {
    pub total: u64,
    pub start: u64,
    pub hits: Vec<Hit>,
    pub agencies: Vec<Facet>,
    pub categories: Vec<Facet>,
    pub eligibilities: Vec<Facet>,
}

/// One opportunity in full.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Opportunity {
    pub id: String,
    pub number: String,
    pub title: String,
    pub agency: String,
    pub agency_code: String,
    pub status: String,
    pub posted: Option<Date>,
    pub close: Option<Date>,
    /// What the notice says about the closing date and time.
    pub close_note: String,
    pub ceiling: Option<Cents>,
    pub floor: Option<Cents>,
    pub total: Option<Cents>,
    pub awards: Option<u64>,
    pub cost_sharing: Option<bool>,
    /// Who may apply: code and description.
    pub eligible: Vec<(String, String)>,
    pub eligibility_note: String,
    pub categories: Vec<String>,
    pub instruments: Vec<String>,
    /// Assistance listings: number and program title.
    pub alns: Vec<(String, String)>,
    /// The description, as plain text.
    pub description: String,
    pub more_url: String,
    pub more_text: String,
    pub contact: String,
    pub contact_email: String,
    pub contact_phone: String,
    /// For a forecast: when it is expected to be posted, to close, and
    /// awards to be made.
    pub est_post: Option<Date>,
    pub est_close: Option<Date>,
    pub est_award: Option<Date>,
    /// Whether Grants.gov holds an application package for it, so it can
    /// be applied for in Grants.gov's Workspace.
    pub has_package: bool,
}

impl Opportunity {
    pub fn is_forecast(&self) -> bool {
        self.status == "forecasted"
    }
}

/// Why Grants.gov had no answer for us.
#[derive(Debug, PartialEq)]
pub enum Error {
    /// Kindling runs with --offline.
    Offline,
    /// No answer: the network, a timeout, the service down.
    Unreachable(String),
    /// It answered, but with an error.
    Refused(String),
    /// It answered with something Kindling can't read.
    Unreadable(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Offline => write!(
                f,
                "Kindling is running offline, so it can't search Grants.gov."
            ),
            Error::Unreachable(why) => write!(
                f,
                "Grants.gov didn't answer ({why}). Try again in a minute."
            ),
            Error::Refused(why) => write!(f, "Grants.gov refused the search: {why}"),
            Error::Unreadable(why) => write!(
                f,
                "Grants.gov answered with something Kindling can't read ({why})."
            ),
        }
    }
}

impl std::error::Error for Error {}

pub struct Client {
    http: Option<reqwest::Client>,
    base: String,
}

impl Client {
    pub fn new(base: &str, offline: bool) -> Client {
        if offline {
            return Client {
                http: None,
                base: base.trim_end_matches('/').to_string(),
            };
        }
        // reqwest is built without a default TLS provider; ring is ours.
        // Installing twice is harmless, so the result is ignored.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .user_agent(concat!("Kindling/", env!("CARGO_PKG_VERSION")))
            .build()
            .ok();
        Client {
            http,
            base: base.trim_end_matches('/').to_string(),
        }
    }

    async fn post(&self, op: &str, body: Value) -> Result<Value, Error> {
        let Some(http) = &self.http else {
            return Err(Error::Offline);
        };
        let resp = http
            .post(format!("{}/{op}", self.base))
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                Error::Unreachable(if e.is_timeout() {
                    "it timed out".into()
                } else {
                    "no connection".into()
                })
            })?;
        let status = resp.status();
        if status.as_u16() == 429 || status.is_server_error() {
            return Err(Error::Unreachable(format!(
                "it is busy: HTTP {}",
                status.as_u16()
            )));
        }
        let v: Value = resp
            .json()
            .await
            .map_err(|_| Error::Unreadable(format!("HTTP {} without JSON", status.as_u16())))?;
        if !status.is_success() {
            return Err(Error::Refused(
                message(&v).unwrap_or_else(|| format!("HTTP {}", status.as_u16())),
            ));
        }
        if let Some(code) = v.get("errorcode").and_then(as_i64) {
            if code != 0 {
                return Err(Error::Refused(
                    message(&v).unwrap_or_else(|| format!("error {code}")),
                ));
            }
        }
        Ok(v)
    }

    pub async fn search(&self, q: &Query) -> Result<Page, Error> {
        parse_search(&self.post("search2", q.body()).await?)
    }

    pub async fn fetch(&self, id: &str) -> Result<Opportunity, Error> {
        let n: u64 = id
            .parse()
            .map_err(|_| Error::Refused(format!("{id:?} isn't an opportunity id")))?;
        parse_opportunity(
            &self
                .post("fetchOpportunity", json!({ "opportunityId": n }))
                .await?,
        )
    }
}

fn message(v: &Value) -> Option<String> {
    let m = v
        .get("msg")
        .or_else(|| v.get("message"))
        .and_then(Value::as_str)?;
    let m = m.trim();
    (!m.is_empty()).then(|| m.to_string())
}

/// Reads a search2 reply.
pub fn parse_search(v: &Value) -> Result<Page, Error> {
    let data = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| Error::Unreadable("no data".into()))?;
    let hits = data
        .get("oppHits")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(parse_hit).collect())
        .unwrap_or_default();
    Ok(Page {
        total: data.get("hitCount").and_then(as_u64).unwrap_or(0),
        start: data.get("startRecord").and_then(as_u64).unwrap_or(0),
        hits,
        agencies: facets(data.get("agencies")),
        categories: facets(data.get("fundingCategories")),
        eligibilities: facets(data.get("eligibilities")),
    })
}

fn parse_hit(h: &Value) -> Option<Hit> {
    let id = string(h.get("id"));
    if id.is_empty() {
        return None;
    }
    let alns = h
        .get("alnist")
        .or_else(|| h.get("cfdaList"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| string(Some(x)))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Some(Hit {
        id,
        number: string(h.get("number")),
        title: text::from_html(&string(h.get("title"))),
        agency: string(h.get("agency").or_else(|| h.get("agencyName"))),
        agency_code: string(h.get("agencyCode")),
        open: h.get("openDate").and_then(date),
        close: h.get("closeDate").and_then(date).and_then(real_deadline),
        status: string(h.get("oppStatus")).to_ascii_lowercase(),
        alns,
    })
}

fn facets(v: Option<&Value>) -> Vec<Facet> {
    let Some(a) = v.and_then(Value::as_array) else {
        return Vec::new();
    };
    a.iter()
        .filter_map(|f| {
            let value = string(f.get("value"));
            (!value.is_empty()).then(|| Facet {
                label: string(f.get("label")),
                count: f.get("count").and_then(as_u64).unwrap_or(0),
                value,
            })
        })
        .collect()
}

/// Reads a fetchOpportunity reply.
pub fn parse_opportunity(v: &Value) -> Result<Opportunity, Error> {
    let d = v
        .get("data")
        .filter(|d| d.is_object())
        .ok_or_else(|| Error::Unreadable("no data".into()))?;
    let id = string(d.get("id"));
    if id.is_empty() {
        return Err(Error::Unreadable("no opportunity id".into()));
    }
    let forecast = d.get("forecast").filter(|f| f.is_object());
    let synopsis = d.get("synopsis").filter(|s| s.is_object());
    // A forecast carries its facts in "forecast", a posted one in "synopsis".
    let s = synopsis.or(forecast).cloned().unwrap_or(Value::Null);
    // "ost" says POSTED, FORECASTED, CLOSED or ARCHIVED.
    let ost = string(d.get("ost")).to_ascii_lowercase();
    let status = if !ost.is_empty() {
        ost
    } else if synopsis.is_none() && forecast.is_some() {
        "forecasted".to_string()
    } else {
        "posted".to_string()
    };
    let pairs = |v: Option<&Value>, a: &str, b: &str| -> Vec<(String, String)> {
        v.and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|x| (string(x.get(a)), string(x.get(b))))
                    .filter(|(k, v)| !k.is_empty() || !v.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let descriptions = |v: Option<&Value>| -> Vec<String> {
        pairs(v, "id", "description")
            .into_iter()
            .map(|(_, d)| d)
            .filter(|d| !d.is_empty())
            .collect()
    };
    let field = |k: &str| s.get(k).filter(|v| !v.is_null());
    let agency_details = |v: Option<&Value>| {
        v.and_then(|x| x.get("agencyDetails"))
            .and_then(|a| a.get("agencyName"))
            .cloned()
    };
    let cost_sharing = match field("costSharing") {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(x)) if x.eq_ignore_ascii_case("yes") || x == "Y" || x == "true" => {
            Some(true)
        }
        Some(Value::String(x)) if x.eq_ignore_ascii_case("no") || x == "N" || x == "false" => {
            Some(false)
        }
        _ => None,
    };
    let more_url = string(field("fundingDescLinkUrl"));
    Ok(Opportunity {
        number: string(d.get("opportunityNumber")),
        title: text::from_html(&string(d.get("opportunityTitle"))),
        agency: {
            let named = string(field("agencyName"));
            if named.is_empty() {
                string(
                    agency_details(Some(d))
                        .or_else(|| agency_details(Some(&s)))
                        .as_ref(),
                )
            } else {
                named
            }
        },
        agency_code: string(field("agencyCode").or_else(|| d.get("owningAgencyCode"))),
        status,
        posted: field("postingDate").and_then(date),
        close: field("responseDate").and_then(date).and_then(real_deadline),
        close_note: text::from_html(&string(
            field("responseDateDesc").or_else(|| field("estApplicationResponseDateDesc")),
        )),
        ceiling: field("awardCeiling").and_then(amount),
        floor: field("awardFloor").and_then(amount),
        total: field("estimatedFunding").and_then(amount),
        awards: field("numberOfAwards")
            .or_else(|| field("expectedNumberOfAwards"))
            .and_then(as_u64)
            .filter(|&n| n > 0),
        cost_sharing,
        eligible: pairs(field("applicantTypes"), "id", "description"),
        eligibility_note: text::from_html(&string(field("applicantEligibilityDesc"))),
        categories: descriptions(field("fundingActivityCategories")),
        instruments: descriptions(field("fundingInstruments")),
        alns: pairs(d.get("cfdas"), "cfdaNumber", "programTitle"),
        description: text::from_html(&string(
            field("synopsisDesc").or_else(|| field("forecastDesc")),
        )),
        more_text: text::from_html(&string(field("fundingDescLinkDesc"))),
        more_url: if more_url.starts_with("https://") || more_url.starts_with("http://") {
            more_url
        } else {
            String::new()
        },
        contact: {
            let name = text::from_html(&string(field("agencyContactName")));
            if name.is_empty() {
                text::from_html(&string(field("agencyContactDesc")))
            } else {
                name
            }
        },
        contact_email: string(field("agencyContactEmail")),
        contact_phone: string(field("agencyContactPhone")),
        est_post: forecast
            .and_then(|f| f.get("estSynopsisPostingDate"))
            .and_then(date),
        est_close: forecast
            .and_then(|f| f.get("estApplicationResponseDate"))
            .and_then(date)
            .and_then(real_deadline),
        est_award: forecast.and_then(|f| f.get("estAwardDate")).and_then(date),
        has_package: d
            .get("opportunityPkgs")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty()),
        id,
    })
}

/// A string from a string or a number; "" otherwise.
fn string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn as_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().replace(',', "").parse().ok(),
        _ => None,
    }
}

/// An amount as Grants.gov writes one: 500000, "500000", "$500,000". Zero,
/// one dollar and words such as "none" are placeholders: not given.
fn amount(v: &Value) -> Option<Cents> {
    let c = match v {
        Value::Number(n) => n
            .as_i64()
            .map(Cents::from_dollars)
            .or_else(|| n.as_f64().map(|f| Cents((f * 100.0).round() as i64))),
        Value::String(s) => Cents::parse(s).ok().flatten(),
        _ => None,
    }?;
    (c.0 > 100).then_some(c)
}

const MONTH_NAMES: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// A date in the shapes Grants.gov uses: `11/18/2025`, `2025-11-18` (and
/// `2025-11-18-00-00-00`), and `Nov 18, 2025 12:00:00 AM EST`.
fn date(v: &Value) -> Option<Date> {
    let s = v.as_str()?.trim();
    if s.is_empty() {
        return None;
    }
    let num = |x: &str| x.trim().parse::<i32>().ok();
    let make = |y: i32, m: i32, d: i32| -> Option<Date> {
        Date::new(
            i16::try_from(y).ok()?,
            i8::try_from(m).ok()?,
            i8::try_from(d).ok()?,
        )
        .ok()
    };
    if let Some((m, rest)) = s.split_once('/') {
        let (d, y) = rest.split_once('/')?;
        let y: String = y.chars().take_while(char::is_ascii_digit).collect();
        return make(num(&y)?, num(m)?, num(d)?);
    }
    let first = s.chars().next()?;
    if first.is_ascii_digit() {
        let mut parts = s.split(['-', 'T', ' ']);
        let y = num(parts.next()?)?;
        let m = num(parts.next()?)?;
        let d = num(parts.next()?)?;
        return make(y, m, d);
    }
    let mut words = s.split([' ', ',']).filter(|w| !w.is_empty());
    let month = words.next()?.to_ascii_lowercase();
    let m = MONTH_NAMES.iter().position(|n| month.starts_with(n))? as i32 + 1;
    let d = num(words.next()?)?;
    let y = num(words.next()?)?;
    make(y, m, d)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use jiff::civil::date as d;

    /// The shape of a search2 reply, made up.
    pub(crate) fn search_reply() -> Value {
        json!({
            "errorcode": 0,
            "msg": "Webservice Succeeds",
            "data": {
                "hitCount": 2,
                "startRecord": 0,
                "oppHits": [
                    {
                        "id": "100001",
                        "number": "EX-2026-001",
                        "title": "Community Arts &amp; Youth Program",
                        "agencyCode": "EX-AG",
                        "agency": "Example Agency",
                        "openDate": "10/01/2026",
                        "closeDate": "12/15/2026",
                        "oppStatus": "posted",
                        "docType": "synopsis",
                        "cfdaList": ["00.001"]
                    },
                    {
                        "id": 100002,
                        "number": "EX-2027-002",
                        "title": "Rural Libraries",
                        "agencyCode": "EX-AG",
                        "agency": "Example Agency",
                        "openDate": "",
                        "closeDate": "",
                        "oppStatus": "forecasted",
                        "alnist": []
                    },
                    { "title": "no id: skipped" }
                ],
                "eligibilities": [
                    { "label": "Nonprofits having a 501(c)(3) status with the IRS, other than institutions of higher education", "value": "12", "count": 2 }
                ],
                "fundingCategories": [ { "label": "Arts", "value": "AR", "count": 1 } ],
                "agencies": [ { "label": "Example Agency", "value": "EX-AG", "count": 2 } ]
            }
        })
    }

    pub(crate) fn opportunity_reply() -> Value {
        json!({
            "errorcode": 0,
            "data": {
                "id": 100001,
                "opportunityNumber": "EX-2026-001",
                "opportunityTitle": "Community Arts &amp; Youth Program",
                "owningAgencyCode": "EX-AG",
                "synopsis": {
                    "agencyCode": "EX-AG",
                    "agencyName": "Example Agency",
                    "agencyContactName": "Grants Office",
                    "agencyContactEmail": "grants@example.com",
                    "synopsisDesc": "<p>Funds arts programs for <b>young people</b>.</p><p>Two years.</p>",
                    "responseDate": "Dec 15, 2026 12:00:00 AM EST",
                    "responseDateDesc": "Applications are due by 11:59 p.m. Eastern Time.",
                    "postingDate": "Oct 1, 2026 12:00:00 AM EDT",
                    "costSharing": false,
                    "awardCeiling": "150000",
                    "awardFloor": "$25,000",
                    "estimatedFunding": 1500000,
                    "numberOfAwards": "12",
                    "applicantTypes": [
                        { "id": "12", "description": "Nonprofits having a 501(c)(3) status with the IRS, other than institutions of higher education" },
                        { "id": "25", "description": "Others" }
                    ],
                    "applicantEligibilityDesc": "Partnerships with schools are encouraged.",
                    "fundingInstruments": [ { "id": "G", "description": "Grant" } ],
                    "fundingActivityCategories": [ { "id": "AR", "description": "Arts" } ],
                    "fundingDescLinkUrl": "https://example.com/nofo",
                    "fundingDescLinkDesc": "Full notice"
                },
                "cfdas": [ { "cfdaNumber": "00.001", "programTitle": "Example Arts Program" } ],
                "opportunityPkgs": [ { "id": 1 } ],
                "docType": "synopsis",
                "ost": "POSTED"
            }
        })
    }

    #[test]
    fn reads_a_search() {
        let p = parse_search(&search_reply()).unwrap();
        assert_eq!(p.total, 2);
        assert_eq!(p.hits.len(), 2);
        let h = &p.hits[0];
        assert_eq!(h.id, "100001");
        assert_eq!(h.title, "Community Arts & Youth Program");
        assert_eq!(h.close, Some(d(2026, 12, 15)));
        assert_eq!(h.alns, ["00.001"]);
        assert_eq!(p.hits[1].id, "100002");
        assert_eq!(p.hits[1].close, None);
        assert_eq!(p.hits[1].status, "forecasted");
        assert_eq!(p.eligibilities[0].value, "12");
        assert_eq!(p.categories[0].count, 1);
    }

    #[test]
    fn reads_an_opportunity() {
        let o = parse_opportunity(&opportunity_reply()).unwrap();
        assert_eq!(o.id, "100001");
        assert_eq!(o.agency, "Example Agency");
        assert_eq!(o.close, Some(d(2026, 12, 15)));
        assert_eq!(o.posted, Some(d(2026, 10, 1)));
        assert_eq!(o.ceiling, Some(Cents::from_dollars(150_000)));
        assert_eq!(o.floor, Some(Cents::from_dollars(25_000)));
        assert_eq!(o.total, Some(Cents::from_dollars(1_500_000)));
        assert_eq!(o.awards, Some(12));
        assert_eq!(o.cost_sharing, Some(false));
        assert_eq!(o.eligible[0].0, "12");
        assert_eq!(
            o.description,
            "Funds arts programs for young people.\n\nTwo years."
        );
        assert_eq!(
            o.alns,
            [("00.001".to_string(), "Example Arts Program".to_string())]
        );
        assert_eq!(o.more_url, "https://example.com/nofo");
        assert!(o.has_package);
        assert!(!o.is_forecast());
    }

    #[test]
    fn a_forecast_keeps_its_estimates() {
        let v = json!({ "errorcode": 0, "data": {
            "id": "100002", "opportunityTitle": "Rural Libraries",
            "agencyDetails": { "agencyName": "Example Agency", "agencyCode": "EX-AG" },
            "forecast": {
                "agencyCode": "EX-AG",
                "forecastDesc": "Expected next spring.",
                "estSynopsisPostingDate": "May 06, 2027 12:00:00 AM EDT",
                "estApplicationResponseDate": "Apr 15, 2027 12:00:00 AM EDT",
                "agencyContactDesc": "Grants office",
                "numberOfAwards": "6",
                "awardCeiling": "none"
            },
            "docType": "forecast",
            "ost": "FORECASTED"
        }});
        let o = parse_opportunity(&v).unwrap();
        assert!(o.is_forecast());
        assert_eq!(o.agency, "Example Agency");
        assert_eq!(o.contact, "Grants office");
        assert_eq!(o.awards, Some(6));
        assert!(!o.has_package);
        assert_eq!(o.est_close, Some(d(2027, 4, 15)));
        assert_eq!(o.ceiling, None);
        assert_eq!(o.description, "Expected next spring.");
    }

    #[test]
    fn reads_dates_in_every_shape() {
        for s in [
            "11/18/2025",
            "2025-11-18",
            "2025-11-18-00-00-00",
            "Nov 18, 2025 12:00:00 AM EST",
            "November 18, 2025",
        ] {
            assert_eq!(date(&json!(s)), Some(d(2025, 11, 18)), "{s}");
        }
        for s in ["", "soon", "13/45/2025", "02/30/2026"] {
            assert_eq!(date(&json!(s)), None, "{s}");
        }
        assert_eq!(real_deadline(d(2099, 1, 1)), None);
        assert_eq!(amount(&json!("1")), None);
        assert_eq!(amount(&json!(0)), None);
    }

    #[test]
    fn a_query_becomes_the_body_search2_takes() {
        let q = Query {
            keyword: "arts".into(),
            eligibilities: vec!["12".into(), "25".into()],
            categories: vec!["AR".into()],
            forecasts: false,
            ..Query::default()
        };
        let b = q.body();
        assert_eq!(b["eligibilities"], "12|25");
        assert_eq!(b["oppStatuses"], "posted");
        assert_eq!(b["fundingCategories"], "AR");
        assert_eq!(b["rows"], 25);
    }

    #[test]
    fn junk_and_errors_are_unreadable_not_panics() {
        assert!(parse_search(&json!({})).is_err());
        assert!(parse_search(&json!({"data": []})).is_err());
        assert!(parse_opportunity(&json!({"data": {}})).is_err());
        assert_eq!(parse_search(&json!({"data": {}})).unwrap(), Page::default());
    }
}
