//! The server's status for Irie's Helpers tab: a small JSON file, kept
//! current while Kindling runs, saying what needs the owner soon. Irie reads
//! `state`, `line` and up to 20 `items`, drops states it doesn't know and
//! cuts long text; Kindling keeps within its limits anyway.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use jiff::civil::{Date, Weekday};
use serde::Serialize;

use crate::store::{Due, SavedSearch, Store};
use crate::text;
use crate::web::{AppState, MONTHS, days_left};

/// What Irie's Helpers tab shows of Kindling.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    /// ok, needs_you, or error.
    pub state: &'static str,
    pub line: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    pub title: String,
    pub detail: String,
    /// waiting or needs_you.
    pub state: &'static str,
}

const MAX_LINE: usize = 200;
const MAX_TITLE: usize = 120;
const MAX_DETAIL: usize = 300;
const MAX_ITEMS: usize = 20;
/// The items look this many days ahead.
pub const AHEAD: i64 = 30;
/// The line counts the deadlines this many days ahead.
const LINE_AHEAD: i64 = 14;
/// A deadline late or this close needs the owner.
const SOON: i64 = 3;

/// How often the file is checked against the database, so a change made
/// anywhere, by the app's pages or an agent's `kindling mcp`, shows within
/// a minute of it.
const CHECK: Duration = Duration::from_secs(60);
/// How often the file is written even when nothing changed, so a reader can
/// tell it is alive.
const REWRITE: Duration = Duration::from_secs(600);

/// The status from the open deadlines (the store's `upcoming`) and the
/// saved searches, on `today` in the local time zone.
pub fn compute(dues: &[Due], searches: &[SavedSearch], today: Date) -> Status {
    let mut dues: Vec<(&Due, i64)> = dues
        .iter()
        .filter(|d| !d.deadline.done && d.stage.is_open())
        .map(|d| (d, days_left(d.deadline.due, today)))
        .filter(|(_, n)| *n <= AHEAD)
        .collect();
    // Late ones first: the most overdue, then the soonest.
    dues.sort_by_key(|(d, _)| (d.deadline.due, d.deadline.id));
    let late = dues.iter().filter(|(_, n)| *n < 0).count();
    let soon = dues
        .iter()
        .filter(|(_, n)| (0..=LINE_AHEAD).contains(n))
        .count();
    let line = match dues.first() {
        None => format!("No deadlines in the next {AHEAD} days"),
        Some((first, n)) => {
            let counts = match (late, soon) {
                (0, 0) => format!("Nothing due in the next {LINE_AHEAD} days"),
                (0, s) => format!("{} in the next {LINE_AHEAD} days", deadlines(s)),
                (l, 0) => format!("{} late", deadlines(l)),
                (l, s) => format!(
                    "{} late and {s} in the next {LINE_AHEAD} days",
                    deadlines(l)
                ),
            };
            let which = if *n < 0 { "overdue" } else { "next" };
            // Long words give way to the grant's title, and both to the date.
            let name = fit(&first.deadline.name(), 60);
            let date = day(first.deadline.due, today);
            let fixed = format!("{counts}; {which}: {name} for , {date}");
            let room = MAX_LINE.saturating_sub(fixed.chars().count()).max(12);
            format!(
                "{counts}; {which}: {name} for {}, {date}",
                fit(&first.title, room)
            )
        }
    };
    let mut items: Vec<Item> = dues
        .iter()
        .map(|(d, n)| {
            let when = format!(" {}, {}", day(d.deadline.due, today), how_far(*n));
            let room = MAX_DETAIL.saturating_sub(when.chars().count());
            Item {
                title: fit(&d.title, MAX_TITLE),
                detail: format!("{}{when}", fit(&d.deadline.name(), room)),
                state: if *n <= SOON { "needs_you" } else { "waiting" },
            }
        })
        .collect();
    items.extend(searches.iter().filter(|s| s.new > 0).map(|s| Item {
        title: fit(&format!("Saved search: {}", s.name), MAX_TITLE),
        detail: format!("{} new since you last looked", s.new),
        state: "waiting",
    }));
    items.truncate(MAX_ITEMS);
    Status {
        state: if dues.iter().any(|(_, n)| *n <= SOON) {
            "needs_you"
        } else {
            "ok"
        },
        line: fit(&line, MAX_LINE),
        items,
    }
}

/// The status when Kindling can't say: the reason, in the line.
pub fn error(why: &str) -> Status {
    Status {
        state: "error",
        line: fit(why, MAX_LINE),
        items: Vec::new(),
    }
}

/// The status from the database as it is now.
pub fn read(store: &Store, today: Date) -> Status {
    let until = today
        .checked_add(jiff::Span::new().days(AHEAD))
        .unwrap_or(today);
    let both = || -> crate::store::Result<_> { Ok((store.upcoming(until)?, store.searches()?)) };
    match both() {
        Ok((dues, searches)) => compute(&dues, &searches, today),
        Err(e) => error(&format!("Kindling can't read its database: {e}")),
    }
}

/// Writes the status to `path` all at once: a reader sees the old file or
/// the new one, never half of one. Makes the folder if need be.
pub fn write(path: &Path, s: &Status) -> std::io::Result<()> {
    let mut json = serde_json::to_vec(s)?;
    json.push(b'\n');
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the status file needs a file name",
        )
    })?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));
    std::fs::write(&tmp, &json)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Keeps `path` current while the server runs: written at start, within a
/// minute of any change, and every ten minutes, so days left stay true.
pub fn spawn(app: AppState, path: PathBuf) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(CHECK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last: Option<(Status, Instant)> = None;
        let mut failing = false;
        loop {
            tick.tick().await;
            let now = read(&app.store, app.today());
            let due = last
                .as_ref()
                .is_none_or(|(was, at)| *was != now || at.elapsed() >= REWRITE);
            if !due {
                continue;
            }
            match write(&path, &now) {
                Ok(()) => {
                    last = Some((now, Instant::now()));
                    failing = false;
                }
                Err(e) if !failing => {
                    failing = true;
                    tracing::warn!(path = %path.display(), error = %e, "can't write the status file");
                }
                Err(_) => {}
            }
        }
    });
}

fn deadlines(n: usize) -> String {
    if n == 1 {
        "1 deadline".into()
    } else {
        format!("{n} deadlines")
    }
}

/// `Fri 4 Dec`, with the year when it isn't this one's.
fn day(d: Date, today: Date) -> String {
    let wd = match d.weekday() {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    };
    let month = MONTHS[d.month() as usize - 1];
    if d.year() == today.year() {
        format!("{wd} {} {month}", d.day())
    } else {
        format!("{wd} {} {month} {}", d.day(), d.year())
    }
}

/// `in 13 days`, `tomorrow`, `today`, `2 days late`.
fn how_far(days: i64) -> String {
    match days {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "1 day late".into(),
        d if d < 0 => format!("{} days late", -d),
        d => format!("in {d} days"),
    }
}

/// `s` in at most `max` characters, cut at a word.
fn fit(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        text::clip(s, max.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Deadline, DeadlineKind, Stage};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 11, 21);

    fn due(id: i64, title: &str, kind: DeadlineKind, label: &str, on: Date) -> Due {
        Due {
            deadline: Deadline {
                id,
                grant_id: id,
                kind,
                label: label.into(),
                due: on,
                done: false,
            },
            title: title.into(),
            stage: Stage::Write,
        }
    }

    fn search(name: &str, new: i64) -> SavedSearch {
        SavedSearch {
            id: 1,
            name: name.into(),
            query: "go=1".into(),
            created_at: 0,
            run_at: Some(1),
            looked_at: 0,
            problem: String::new(),
            new,
        }
    }

    #[test]
    fn nothing_due() {
        let s = compute(&[], &[], TODAY);
        assert_eq!(
            s,
            Status {
                state: "ok",
                line: "No deadlines in the next 30 days".into(),
                items: vec![],
            }
        );
        let far = due(1, "Later", DeadlineKind::Application, "", date(2027, 1, 30));
        assert_eq!(compute(&[far], &[], TODAY).items, vec![], "beyond 30 days");
    }

    #[test]
    fn deadlines_ahead_wait() {
        let dues = [
            due(
                1,
                "Riverbend arts",
                DeadlineKind::Loi,
                "",
                date(2026, 12, 4),
            ),
            due(
                2,
                "Library fund",
                DeadlineKind::Report,
                "Year 1 report",
                date(2026, 12, 18),
            ),
        ];
        let s = compute(&dues, &[], TODAY);
        assert_eq!(s.state, "ok");
        assert_eq!(
            s.line,
            "1 deadline in the next 14 days; next: Letter of inquiry due for Riverbend arts, Fri 4 Dec"
        );
        assert_eq!(
            s.items,
            vec![
                Item {
                    title: "Riverbend arts".into(),
                    detail: "Letter of inquiry due Fri 4 Dec, in 13 days".into(),
                    state: "waiting",
                },
                Item {
                    title: "Library fund".into(),
                    detail: "Year 1 report Fri 18 Dec, in 27 days".into(),
                    state: "waiting",
                },
            ]
        );
        let later = compute(&dues[1..], &[], TODAY);
        assert_eq!(
            later.line,
            "Nothing due in the next 14 days; next: Year 1 report for Library fund, Fri 18 Dec"
        );
    }

    #[test]
    fn late_or_close_needs_you() {
        let dues = [
            due(
                1,
                "Old one",
                DeadlineKind::Application,
                "",
                date(2026, 11, 19),
            ),
            due(2, "Today's", DeadlineKind::Application, "", TODAY),
            due(3, "Soon", DeadlineKind::Decision, "", date(2026, 11, 24)),
            due(
                4,
                "Next year",
                DeadlineKind::Application,
                "",
                date(2027, 1, 4),
            ),
        ];
        let s = compute(&dues, &[], date(2026, 12, 6));
        assert_eq!(s.state, "needs_you", "late");
        let s = compute(&dues, &[], TODAY);
        assert_eq!(s.state, "needs_you");
        assert_eq!(
            s.line,
            "1 deadline late and 2 in the next 14 days; overdue: Application due for Old one, Thu 19 Nov"
        );
        let details: Vec<(&str, &str)> = s
            .items
            .iter()
            .map(|i| (i.detail.as_str(), i.state))
            .collect();
        assert_eq!(
            details,
            [
                ("Application due Thu 19 Nov, 2 days late", "needs_you"),
                ("Application due Sat 21 Nov, today", "needs_you"),
                ("Decision expected Tue 24 Nov, in 3 days", "needs_you"),
            ],
            "the one past 30 days is left out"
        );
        let s = compute(&dues[3..], &[], date(2027, 1, 3));
        assert_eq!(s.items[0].detail, "Application due Mon 4 Jan, tomorrow");
        let s = compute(&dues[3..], &[], date(2026, 12, 20));
        assert!(s.line.ends_with("Mon 4 Jan 2027"), "{}", s.line);
    }

    #[test]
    fn saved_searches_with_news_come_after() {
        let dues = [due(
            1,
            "A",
            DeadlineKind::Application,
            "",
            date(2026, 12, 1),
        )];
        let s = compute(
            &dues,
            &[search("arts education", 4), search("quiet", 0)],
            TODAY,
        );
        assert_eq!(s.items.len(), 2);
        assert_eq!(
            s.items[1],
            Item {
                title: "Saved search: arts education".into(),
                detail: "4 new since you last looked".into(),
                state: "waiting",
            }
        );
    }

    #[test]
    fn it_keeps_to_irie_s_limits() {
        let long = "word ".repeat(100);
        let dues: Vec<Due> = (0..30)
            .map(|i| due(i, &long, DeadlineKind::Other, &long, date(2026, 12, 1)))
            .collect();
        let s = compute(&dues, &[search(&long, 1)], TODAY);
        assert_eq!(s.items.len(), 20);
        assert!(s.line.chars().count() <= 200, "{}", s.line);
        assert!(
            s.line.ends_with(", Tue 1 Dec"),
            "the date survives: {}",
            s.line
        );
        for i in &s.items {
            assert!(i.title.chars().count() <= 120);
            assert!(i.detail.chars().count() <= 300);
        }
        let json: serde_json::Value = serde_json::to_value(&s).unwrap();
        let keys = |v: &serde_json::Value| {
            let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        assert_eq!(
            keys(&json),
            ["items", "line", "state"],
            "no session or open"
        );
        assert_eq!(keys(&json["items"][0]), ["detail", "state", "title"]);
    }

    #[test]
    fn done_deadlines_and_closed_grants_dont_count() {
        let mut done = due(1, "Done", DeadlineKind::Application, "", TODAY);
        done.deadline.done = true;
        let mut closed = due(2, "Closed", DeadlineKind::Application, "", TODAY);
        closed.stage = Stage::Declined;
        assert_eq!(compute(&[done, closed], &[], TODAY).state, "ok");
    }

    #[test]
    fn from_the_store_and_its_errors() {
        let store = Store::memory().unwrap();
        assert_eq!(read(&store, TODAY).state, "ok");
        let e = error("Kindling can't read its database: it broke");
        assert_eq!(e.state, "error");
        assert!(e.items.is_empty());
    }

    #[test]
    fn written_whole_into_a_new_folder() {
        let dir = std::env::temp_dir().join(format!(
            "kindling-status-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        let path = dir.join("state").join("status.json");
        let s = compute(&[], &[], TODAY);
        write(&path, &s).unwrap();
        let back: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(back["state"], "ok");
        write(&path, &error("broken")).unwrap();
        let back: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(back["line"], "broken");
        let left: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["status.json"], "no temp file left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
