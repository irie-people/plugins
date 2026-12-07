//! Money as whole cents in an `i64`, never a float.

use std::fmt;

/// An amount of money in whole US cents.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(transparent)]
pub struct Cents(pub i64);

impl Cents {
    pub fn from_dollars(d: i64) -> Cents {
        Cents(d.saturating_mul(100))
    }

    /// Reads an amount as people type it: `250000`, `$250,000`, `1,250.50`,
    /// `250k`, `1.5m`. An empty field is `None`.
    pub fn parse(s: &str) -> Result<Option<Cents>, String> {
        let typed = s.trim();
        let t: String = typed
            .chars()
            .filter(|c| !matches!(c, '$' | ',' | ' ' | '_'))
            .collect::<String>()
            .to_ascii_lowercase();
        if t.is_empty() {
            return Ok(None);
        }
        let bad = || format!("“{typed}” isn't an amount. Write it like 25000, $25,000 or 25k.");
        let (num, mult) = if let Some(n) = t.strip_suffix('k') {
            (n, 1_000i64)
        } else if let Some(n) = t.strip_suffix('m') {
            (n, 1_000_000)
        } else {
            (t.as_str(), 1)
        };
        let (whole, frac) = num.split_once('.').unwrap_or((num, ""));
        if (whole.is_empty() && frac.is_empty())
            || !whole.chars().all(|c| c.is_ascii_digit())
            || !frac.chars().all(|c| c.is_ascii_digit())
            || frac.len() > 9
        {
            return Err(bad());
        }
        let too_big = || format!("“{typed}” is too large an amount.");
        let w: i64 = if whole.is_empty() {
            0
        } else {
            whole.parse().map_err(|_| too_big())?
        };
        let mut cents = w
            .checked_mul(mult)
            .and_then(|v| v.checked_mul(100))
            .ok_or_else(too_big)?;
        if !frac.is_empty() {
            let f: i64 = frac.parse().map_err(|_| bad())?;
            let scale = 10i64.pow(frac.len() as u32);
            let part = f.checked_mul(mult * 100).ok_or_else(too_big)?;
            cents = cents
                .checked_add((part + scale / 2) / scale)
                .ok_or_else(too_big)?;
        }
        Ok(Some(Cents(cents)))
    }

    /// A short form for cards: `$950`, `$250K`, `$1.5M`.
    pub fn short(self) -> String {
        let d = self.0 / 100;
        let sign = if d < 0 { "-" } else { "" };
        let a = d.unsigned_abs();
        if a >= 1_000_000_000 {
            format!("{sign}${}B", tenths(a, 1_000_000_000))
        } else if a >= 1_000_000 {
            format!("{sign}${}M", tenths(a, 1_000_000))
        } else if a >= 10_000 {
            format!("{sign}${}K", a / 1_000)
        } else {
            format!("{sign}${}", group(a))
        }
    }
}

/// `n / unit` to one decimal place, without a trailing `.0`, rounded down
/// so a short form never claims more than the amount.
fn tenths(n: u64, unit: u64) -> String {
    let t = n * 10 / unit;
    if t % 10 == 0 {
        format!("{}", t / 10)
    } else {
        format!("{}.{}", t / 10, t % 10)
    }
}

/// `1234567` as `1,234,567`.
fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl fmt::Display for Cents {
    /// `$250,000`, or `$1,250.50` when there are cents.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let a = self.0.unsigned_abs();
        let (d, c) = (a / 100, a % 100);
        if c == 0 {
            write!(f, "{sign}${}", group(d))
        } else {
            write!(f, "{sign}${}.{c:02}", group(d))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_people_type() {
        assert_eq!(Cents::parse("").unwrap(), None);
        assert_eq!(Cents::parse("  ").unwrap(), None);
        assert_eq!(Cents::parse("250000").unwrap(), Some(Cents(25_000_000)));
        assert_eq!(Cents::parse("$250,000").unwrap(), Some(Cents(25_000_000)));
        assert_eq!(Cents::parse("1,250.50").unwrap(), Some(Cents(125_050)));
        assert_eq!(Cents::parse("1250.5").unwrap(), Some(Cents(125_050)));
        assert_eq!(Cents::parse("250k").unwrap(), Some(Cents(25_000_000)));
        assert_eq!(Cents::parse("1.5M").unwrap(), Some(Cents(150_000_000)));
        assert_eq!(Cents::parse(".99").unwrap(), Some(Cents(99)));
        assert_eq!(Cents::parse("0.005").unwrap(), Some(Cents(1)));
    }

    #[test]
    fn refuses_what_is_not_an_amount() {
        assert!(Cents::parse("about ten").is_err());
        assert!(Cents::parse("1.2.3").is_err());
        assert!(Cents::parse("-5").is_err());
        assert!(Cents::parse(".").is_err());
        assert!(Cents::parse("99999999999999999999").is_err());
    }

    #[test]
    fn writes_amounts() {
        assert_eq!(Cents(25_000_000).to_string(), "$250,000");
        assert_eq!(Cents(125_050).to_string(), "$1,250.50");
        assert_eq!(Cents(5).to_string(), "$0.05");
        assert_eq!(Cents(0).to_string(), "$0");
        assert_eq!(Cents(25_000_000).short(), "$250K");
        assert_eq!(Cents(150_000_000).short(), "$1.5M");
        assert_eq!(Cents(199_999_900).short(), "$1.9M");
        assert_eq!(Cents(200_000_000).short(), "$2M");
        assert_eq!(Cents(95_000).short(), "$950");
        assert_eq!(Cents(500_000).short(), "$5,000");
    }
}
