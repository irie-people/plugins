//! Kindling's own list of funders that no search API covers: funds for open
//! source and public-interest technology, and other programs worth knowing.
//! It lives in data/funders.json, each entry with the date it was checked,
//! since programs open, close and change.

use serde::{Deserialize, Serialize};

use crate::model::Kind;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Funder {
    /// Stays the same for the same program, so tracking it twice is caught.
    pub key: String,
    pub name: String,
    pub url: String,
    /// What it funds, in a sentence.
    pub focus: String,
    /// Who can apply.
    pub who: String,
    pub amounts: String,
    /// How it takes applications: rounds, rolling, invitation.
    pub cadence: String,
    /// open, rolling, paused, closed or invitation.
    pub status: String,
    /// When this entry was last checked against the funder's own pages.
    pub checked: String,
    /// foundation, corporate, government or other.
    pub kind: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// The next deadline, when there is a fixed one: YYYY-MM-DD.
    #[serde(default)]
    pub deadline: Option<String>,
    #[serde(default)]
    pub notes: String,
}

impl Funder {
    pub fn pipeline_kind(&self) -> Kind {
        // A government on this list is another country's, or a fund
        // outside Grants.gov: its process is a funder's own, not 2 CFR 200.
        match self.kind.as_str() {
            "corporate" => Kind::Corporate,
            "foundation" => Kind::Foundation,
            _ => Kind::Other,
        }
    }

    /// Whether it takes applications now, or at a set time.
    pub fn is_open(&self) -> bool {
        matches!(self.status.as_str(), "open" | "rolling")
    }

    /// Its fixed deadline, if it has one still to come.
    pub fn next_deadline(&self, today: jiff::civil::Date) -> Option<jiff::civil::Date> {
        self.deadline
            .as_deref()
            .and_then(|d| d.parse().ok())
            .filter(|d| *d >= today)
    }

    pub fn status_label(&self) -> &'static str {
        match self.status.as_str() {
            "open" => "Open",
            "rolling" => "Rolling",
            "paused" => "Paused",
            "closed" => "Closed",
            "invitation" => "By invitation",
            _ => "Check",
        }
    }
}

/// Open ones first, then the rest, each by name, as the list is shown.
pub fn open_first(list: &mut [&Funder]) {
    list.sort_by_key(|x| (!x.is_open(), x.name.to_lowercase()));
}

const LIST: &str = include_str!("../data/funders.json");

/// The list, as built in. A broken entry is a bug caught by the tests.
pub fn load() -> Vec<Funder> {
    serde_json::from_str(LIST).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads_and_each_entry_is_whole() {
        let list: Vec<Funder> = serde_json::from_str(LIST).expect("data/funders.json reads");
        assert!(list.len() >= 10, "only {} funders", list.len());
        let mut keys = std::collections::HashSet::new();
        for f in &list {
            assert!(keys.insert(f.key.clone()), "{} twice", f.key);
            assert!(f.url.starts_with("https://"), "{}: {}", f.key, f.url);
            assert!(
                !f.name.is_empty() && !f.focus.is_empty() && !f.who.is_empty(),
                "{}",
                f.key
            );
            assert!(
                ["open", "rolling", "paused", "closed", "invitation"].contains(&f.status.as_str()),
                "{}: {}",
                f.key,
                f.status
            );
            assert!(
                f.checked.parse::<jiff::civil::Date>().is_ok(),
                "{}: {}",
                f.key,
                f.checked
            );
            if let Some(d) = &f.deadline {
                assert!(d.parse::<jiff::civil::Date>().is_ok(), "{}: {d}", f.key);
            }
            assert!(
                ["foundation", "corporate", "government", "other"].contains(&f.kind.as_str()),
                "{}: {}",
                f.key,
                f.kind
            );
        }
    }
}
