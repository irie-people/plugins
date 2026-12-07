//! The deadlines as an iCalendar feed (RFC 5545), for Calendar to subscribe
//! to: each date an all-day event, with reminders a week and a day before.

use jiff::civil::Date;

/// One date on the calendar.
pub struct Entry {
    /// Stays the same for the same deadline, so a calendar updates it
    /// rather than adding another.
    pub uid: String,
    pub date: Date,
    pub summary: String,
    pub description: String,
    pub url: String,
}

/// The calendar, with CRLF line ends and long lines folded. `stamp` is
/// when it was made, in UTC, as `20261115T120000Z`.
pub fn calendar(name: &str, stamp: &str, entries: &[Entry]) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&fold(&s));
        out.push_str("\r\n");
    };
    line("BEGIN:VCALENDAR".into());
    line("VERSION:2.0".into());
    line("PRODID:-//Kindling//Grant deadlines//EN".into());
    line("CALSCALE:GREGORIAN".into());
    line("METHOD:PUBLISH".into());
    line(format!("X-WR-CALNAME:{}", escape(name)));
    line("REFRESH-INTERVAL;VALUE=DURATION:PT1H".into());
    line("X-PUBLISHED-TTL:PT1H".into());
    for e in entries {
        let next = e.date.tomorrow().unwrap_or(e.date);
        line("BEGIN:VEVENT".into());
        line(format!("UID:{}", escape(&e.uid)));
        line(format!("DTSTAMP:{stamp}"));
        line(format!("DTSTART;VALUE=DATE:{}", e.date.strftime("%Y%m%d")));
        line(format!("DTEND;VALUE=DATE:{}", next.strftime("%Y%m%d")));
        line(format!("SUMMARY:{}", escape(&e.summary)));
        if !e.description.is_empty() {
            line(format!("DESCRIPTION:{}", escape(&e.description)));
        }
        if !e.url.is_empty() {
            line(format!("URL:{}", e.url));
        }
        line("TRANSP:TRANSPARENT".into());
        for (trigger, when) in [("-P7D", "in a week"), ("-P1D", "tomorrow")] {
            line("BEGIN:VALARM".into());
            line("ACTION:DISPLAY".into());
            line(format!("TRIGGER:{trigger}"));
            line(format!("DESCRIPTION:{} {when}", escape(&e.summary)));
            line("END:VALARM".into());
        }
        line("END:VEVENT".into());
    }
    line("END:VCALENDAR".into());
    out
}

/// Escapes a text value: backslash, semicolon, comma and newline.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// Folds a line longer than 75 octets: CRLF and a space before each
/// continuation, never inside a character.
fn fold(s: &str) -> String {
    if s.len() <= 75 {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + s.len() / 70 * 3);
    let mut used = 0;
    let mut limit = 75;
    for c in s.chars() {
        let n = c.len_utf8();
        if used + n > limit {
            out.push_str("\r\n ");
            used = 0;
            limit = 74;
        }
        out.push(c);
        used += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_becomes_an_all_day_event_with_reminders() {
        let cal = calendar(
            "Kindling deadlines",
            "20261115T120000Z",
            &[Entry {
                uid: "deadline-7@kindling".into(),
                date: jiff::civil::date(2026, 12, 31),
                summary: "Application due: Arts, Culture; Youth".into(),
                description: "Line one\nLine two".into(),
                url: "http://127.0.0.1:8585/grants/3".into(),
            }],
        );
        assert!(cal.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
        assert!(cal.contains("DTSTART;VALUE=DATE:20261231\r\n"));
        assert!(cal.contains("DTEND;VALUE=DATE:20270101\r\n"));
        assert!(cal.contains("SUMMARY:Application due: Arts\\, Culture\\; Youth\r\n"));
        assert!(cal.contains("DESCRIPTION:Line one\\nLine two\r\n"));
        assert!(cal.contains("TRIGGER:-P7D\r\n"));
        assert!(cal.ends_with("END:VCALENDAR\r\n"));
        assert!(!cal.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn long_lines_fold_at_75_octets() {
        let long = format!("SUMMARY:{}", "é".repeat(60));
        let folded = fold(&long);
        for (i, part) in folded.split("\r\n").enumerate() {
            assert!(part.len() <= 75, "line {i} is {} octets", part.len());
            if i > 0 {
                assert!(part.starts_with(' '));
            }
        }
        assert_eq!(folded.replace("\r\n ", ""), long);
    }
}
