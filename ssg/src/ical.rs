//! Calendar files (iCalendar, RFC 5545) that a calendar app can subscribe to or import.
//!
//! Every event is an all-day event. Nothing here reads a clock: the time stamp that the format requires
//! is the day that the site's data was last checked, so the same input gives the same file.

use crate::date::Date;

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// A name for the event that never changes and that no other event has.
    pub uid: String,
    pub date: Date,
    pub summary: String,
    pub description: String,
    /// A page about the event, or empty.
    pub url: String,
}

/// Text as a calendar file's value: a backslash goes before each backslash, semicolon and comma, and a
/// new line is written as `\n`.
pub fn text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            _ => {
                if (c as u32) >= 32 || c == '\t' {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// Adds a line, and breaks it wherever it would be longer than 75 bytes: each further piece starts with
/// one space, as the format asks, and no character is cut in two.
fn push_line(out: &mut String, line: &str) {
    let mut used = 0;
    for c in line.chars() {
        let size = c.len_utf8();
        if used + size > 75 {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += size;
    }
    out.push_str("\r\n");
}

/// A whole calendar file. `product` names what made it, and `stamp` is the day its events were last
/// checked.
pub fn calendar(product: &str, name: &str, description: &str, stamp: Date, events: &[Event]) -> String {
    let mut out = String::new();
    push_line(&mut out, "BEGIN:VCALENDAR");
    push_line(&mut out, "VERSION:2.0");
    push_line(&mut out, &format!("PRODID:-//{}//EN", text(product)));
    push_line(&mut out, "CALSCALE:GREGORIAN");
    push_line(&mut out, "METHOD:PUBLISH");
    push_line(&mut out, &format!("X-WR-CALNAME:{}", text(name)));
    push_line(&mut out, &format!("X-WR-CALDESC:{}", text(description)));
    for event in events {
        push_line(&mut out, "BEGIN:VEVENT");
        push_line(&mut out, &format!("UID:{}", text(&event.uid)));
        push_line(&mut out, &format!("DTSTAMP:{}T000000Z", stamp.compact()));
        push_line(&mut out, &format!("DTSTART;VALUE=DATE:{}", event.date.compact()));
        push_line(&mut out, &format!("DTEND;VALUE=DATE:{}", event.date.plus_days(1).compact()));
        push_line(&mut out, &format!("SUMMARY:{}", text(&event.summary)));
        if !event.description.is_empty() {
            push_line(&mut out, &format!("DESCRIPTION:{}", text(&event.description)));
        }
        if !event.url.is_empty() {
            push_line(&mut out, &format!("URL:{}", event.url));
        }
        push_line(&mut out, "TRANSP:TRANSPARENT");
        push_line(&mut out, "END:VEVENT");
    }
    push_line(&mut out, "END:VCALENDAR");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_calendar() {
        let events = vec![Event {
            uid: String::from("due-2027-01-15@example.org"),
            date: Date::new(2027, 1, 27).unwrap(),
            summary: String::from("Super due: payday Fri 15 Jan"),
            description: String::from("Seven business days; Tuesday 26 January is a holiday, so one day is skipped.\nSee the page."),
            url: String::from("https://example.org/due/2027-01/"),
        }];
        let file = calendar("Example", "Super due dates", "Weekly, paid on Fridays", Date::new(2026, 12, 23).unwrap(), &events);
        assert_eq!(
            file,
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//EN\r\nCALSCALE:GREGORIAN\r\nMETHOD:PUBLISH\r\nX-WR-CALNAME:Super due dates\r\n\
X-WR-CALDESC:Weekly\\, paid on Fridays\r\nBEGIN:VEVENT\r\nUID:due-2027-01-15@example.org\r\nDTSTAMP:20261223T000000Z\r\n\
DTSTART;VALUE=DATE:20270127\r\nDTEND;VALUE=DATE:20270128\r\nSUMMARY:Super due: payday Fri 15 Jan\r\n\
DESCRIPTION:Seven business days\\; Tuesday 26 January is a holiday\\, so one \r\n day is skipped.\\nSee the page.\r\n\
URL:https://example.org/due/2027-01/\r\nTRANSP:TRANSPARENT\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        for line in file.split("\r\n") {
            assert!(line.len() <= 75, "{line}");
        }
    }

    #[test]
    fn folds_without_cutting_a_character() {
        let mut out = String::new();
        let long = "é".repeat(80);
        push_line(&mut out, &format!("SUMMARY:{long}"));
        let mut joined = String::new();
        for (index, line) in out.trim_end().split("\r\n").enumerate() {
            assert!(line.len() <= 75, "{}", line.len());
            if index == 0 {
                joined.push_str(line);
            } else {
                assert!(line.starts_with(' '));
                joined.push_str(&line[1..]);
            }
        }
        assert_eq!(joined, format!("SUMMARY:{long}"));
        assert_eq!(text("a\\b;c,d\ne\r"), "a\\\\b\\;c\\,d\\ne");
        // The last day of a year ends on the first of the next.
        let event = Event { uid: String::from("x"), date: Date::new(2026, 12, 31).unwrap(), summary: String::from("s"), description: String::new(), url: String::new() };
        let file = calendar("p", "n", "d", Date::new(2026, 12, 23).unwrap(), &[event]);
        assert!(file.contains("DTSTART;VALUE=DATE:20261231\r\nDTEND;VALUE=DATE:20270101\r\nSUMMARY:s\r\nTRANSP"));
    }
}
