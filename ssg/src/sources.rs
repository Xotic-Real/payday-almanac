//! The record of what the site's facts were read from: a line for each source, with the day that it was
//! read and a hash of the bytes that were read.
//!
//! A page that cites a source with no day and no hash isn't published. So "read at its source" is an act
//! that was recorded, and not a date that someone typed on a page.

use crate::csv;
use crate::date::Date;
use crate::escape;

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// The short name that pages and tables cite it by.
    pub key: String,
    pub publisher: String,
    pub title: String,
    /// The page that a reader is sent to.
    pub address: String,
    /// The file whose bytes were read, when the page at `address` only frames it; otherwise empty.
    pub document: String,
    /// The day that it was read and compared with what the site says, if it has been.
    pub read: Option<Date>,
    /// The day by which it is to be read again. A source that was read always has one.
    pub again: Option<Date>,
    /// The SHA-256 of the bytes that were read, as 64 hexadecimal digits, or nothing.
    pub sha256: String,
    /// What was compared with it.
    pub covers: String,
}

impl Source {
    /// The title with the publisher after it, as a list of sources shows it.
    pub fn label(&self) -> String {
        format!("{} ({})", self.title, self.publisher)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub sources: Vec<Source>,
}

pub const HEADER: [&str; 9] = ["key", "publisher", "title", "address", "document", "read", "again", "sha256", "covers"];

/// Whether the text is a key: lower-case letters, digits and single dashes.
pub fn is_key(text: &str) -> bool {
    !text.is_empty() && escape::slug(text) == text
}

fn is_hash(text: &str) -> bool {
    if text.len() != 64 {
        return false;
    }
    for c in text.chars() {
        if !(c.is_ascii_digit() || (c >= 'a' && c <= 'f')) {
            return false;
        }
    }
    true
}

fn is_address(text: &str) -> bool {
    text.starts_with("https://") && escape::is_safe_url(text) && !text.contains(' ')
}

/// A day in a field of the record, or nothing if the field is empty.
fn day_of(text: &str, line: usize) -> Result<Option<Date>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    match Date::parse(text) {
        Some(day) => Ok(Some(day)),
        None => Err(format!("line {line}: '{text}' isn't a date like 2027-01-26")),
    }
}

impl Manifest {
    /// A record with no sources, for a site that keeps none.
    pub fn empty() -> Manifest {
        Manifest { sources: Vec::new() }
    }

    /// Reads the record, which is a CSV file with the columns of `HEADER`.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let rows = csv::parse(text)?;
        if rows.is_empty() || rows[0].len() != HEADER.len() {
            return Err(format!("the first line should be '{}'", HEADER.join(",")));
        }
        let mut i = 0;
        while i < HEADER.len() {
            if rows[0][i] != HEADER[i] {
                return Err(format!("the first line should be '{}'", HEADER.join(",")));
            }
            i += 1;
        }
        let mut sources: Vec<Source> = Vec::new();
        let mut number = 1;
        while number < rows.len() {
            let row = &rows[number];
            let line = number + 1;
            number += 1;
            if row.len() != HEADER.len() {
                return Err(format!("line {line} has {} fields, not {}", row.len(), HEADER.len()));
            }
            if !is_key(&row[0]) {
                return Err(format!("line {line}: the key '{}' should be lower-case letters, digits and dashes", row[0]));
            }
            for source in &sources {
                if source.key == row[0] {
                    return Err(format!("line {line}: the key '{}' is used twice", row[0]));
                }
            }
            let mut column = 1;
            while column <= 2 {
                if row[column].trim().is_empty() || row[column].trim() != row[column] {
                    return Err(format!("line {line}: the {} is missing, or has spaces around it", HEADER[column]));
                }
                column += 1;
            }
            if !is_address(&row[3]) {
                return Err(format!("line {line}: the address should be an https address"));
            }
            if !row[4].is_empty() && (!is_address(&row[4]) || row[4] == row[3]) {
                return Err(format!("line {line}: the document should be an https address other than the page's own, or nothing"));
            }
            let read = day_of(&row[5], line)?;
            let again = day_of(&row[6], line)?;
            if !row[7].is_empty() && !is_hash(&row[7]) {
                return Err(format!("line {line}: the hash should be 64 hexadecimal digits in lower case"));
            }
            // A day with no hash is a date that someone typed, and a hash with no day says nothing of when.
            if read.is_some() != !row[7].is_empty() {
                return Err(format!("line {line}: a source that was read has both a day and a hash, and one that wasn't has neither"));
            }
            // What was read once goes stale. So a reading always says when the next one is due.
            let in_order = match (&read, &again) {
                (Some(day), Some(next)) => day.is_before(next),
                (None, None) => true,
                _ => false,
            };
            if !in_order {
                return Err(format!("line {line}: a source that was read says by which later day it is to be read again, and one that wasn't says nothing"));
            }
            sources.push(Source {
                key: row[0].clone(),
                publisher: row[1].clone(),
                title: row[2].clone(),
                address: row[3].clone(),
                document: row[4].clone(),
                read,
                again,
                sha256: row[7].clone(),
                covers: row[8].clone(),
            });
        }
        Ok(Manifest { sources })
    }

    pub fn get(&self, key: &str) -> Option<&Source> {
        for source in &self.sources {
            if source.key == key {
                return Some(source);
            }
        }
        None
    }

    /// Whether the source has been read. A key that the record lacks counts as unread.
    pub fn is_read(&self, key: &str) -> bool {
        match self.get(key) {
            Some(source) => source.read.is_some(),
            None => false,
        }
    }

    /// The first of the days by which these sources are to be read again, or nothing if one of them is
    /// unread or there are none.
    pub fn again_by(&self, keys: &[String]) -> Option<Date> {
        let mut first: Option<Date> = None;
        for key in keys {
            let day = match self.get(key) {
                Some(source) => match source.again {
                    Some(day) => day,
                    None => return None,
                },
                None => return None,
            };
            let sooner = match &first {
                Some(known) => day.is_before(known),
                None => true,
            };
            if sooner {
                first = Some(day);
            }
        }
        first
    }

    /// The earliest day that any of these sources was read on, or nothing if one of them is unread or
    /// there are none. Each of them was read on that day or later.
    pub fn read_by(&self, keys: &[String]) -> Option<Date> {
        let mut earliest: Option<Date> = None;
        for key in keys {
            let day = match self.get(key) {
                Some(source) => match source.read {
                    Some(day) => day,
                    None => return None,
                },
                None => return None,
            };
            earliest = match earliest {
                Some(known) => {
                    if day.is_before(&known) {
                        Some(day)
                    } else {
                        Some(known)
                    }
                }
                None => Some(day),
            };
        }
        earliest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn record() -> String {
        format!(
            "key,publisher,title,address,document,read,again,sha256,covers\n\
tax-office,Tax Office,Payment deadlines,https://example.org/deadlines,https://example.org/deadlines.txt,2026-12-23,2027-06-30,{HASH},The rule\n\
state-list,A State,\"Public holidays, 2027\",https://example.org/holidays,,2026-12-20,2027-03-31,{HASH},\n\
unread,A Territory,Public holidays,https://example.org/more,,,,,\n"
        )
    }

    #[test]
    fn reads_a_record() {
        let manifest = Manifest::parse(&record()).unwrap();
        assert_eq!(manifest.sources.len(), 3);
        assert_eq!(manifest.get("state-list").unwrap().label(), "Public holidays, 2027 (A State)");
        assert_eq!(manifest.get("tax-office").unwrap().read, Date::parse("2026-12-23"));
        assert_eq!(manifest.get("tax-office").unwrap().again, Date::parse("2027-06-30"));
        assert_eq!(manifest.get("tax-office").unwrap().document, "https://example.org/deadlines.txt");
        assert_eq!(manifest.get("unread").unwrap().again, None);
        assert!(manifest.is_read("tax-office"));
        assert!(!manifest.is_read("unread"));
        assert!(!manifest.is_read("missing"));
        assert!(manifest.get("missing").is_none());
        assert_eq!(Manifest::empty().sources.len(), 0);
    }

    #[test]
    fn the_day_that_every_source_was_read_by() {
        let manifest = Manifest::parse(&record()).unwrap();
        let both = vec![String::from("tax-office"), String::from("state-list")];
        assert_eq!(manifest.read_by(&both), Date::parse("2026-12-20"));
        assert_eq!(manifest.read_by(&both[..1]), Date::parse("2026-12-23"));
        let with_unread = vec![String::from("tax-office"), String::from("unread")];
        assert_eq!(manifest.read_by(&with_unread), None);
        assert_eq!(manifest.read_by(&[String::from("missing")]), None);
        assert_eq!(manifest.read_by(&[]), None);
    }

    #[test]
    fn refuses_mistakes() {
        let head = "key,publisher,title,address,document,read,again,sha256,covers\n";
        let cases: [(String, &str); 17] = [
            (String::from("key,publisher,title,address,document,read,again,sha256\n"), "the first line should be"),
            (String::from("name,publisher,title,address,document,read,again,sha256,covers\n"), "the first line should be"),
            (format!("{head}a,P,T,https://example.org/\n"), "has 4 fields"),
            (format!("{head}Tax Office,P,T,https://example.org/,,,,,\n"), "the key 'Tax Office'"),
            (format!("{head}a,P,T,https://example.org/,,,,,\na,P,T,https://example.org/2,,,,,\n"), "used twice"),
            (format!("{head}a,,T,https://example.org/,,,,,\n"), "the publisher is missing"),
            (format!("{head}a,P,T,http://example.org/,,,,,\n"), "the address should be an https address"),
            (format!("{head}a,P,T,https://example.org/,http://example.org/a.txt,,,,\n"), "the document should be an https address"),
            (format!("{head}a,P,T,https://example.org/,https://example.org/,,,,\n"), "other than the page's own"),
            (format!("{head}a,P,T,https://example.org/,,23 December,2027-03-31,{HASH},\n"), "isn't a date"),
            (format!("{head}a,P,T,https://example.org/,,2026-12-23,soon,{HASH},\n"), "'soon' isn't a date"),
            (format!("{head}a,P,T,https://example.org/,,2026-12-23,2027-03-31,ABC,\n"), "64 hexadecimal digits"),
            (format!("{head}a,P,T,https://example.org/,,2026-12-23,2027-03-31,,\n"), "both a day and a hash"),
            (format!("{head}a,P,T,https://example.org/,,2026-12-23,,{HASH},\n"), "by which later day"),
            (format!("{head}a,P,T,https://example.org/,,2026-12-23,2026-12-23,{HASH},\n"), "by which later day"),
            (format!("{head}a,P,T,https://example.org/,,2026-12-23,2026-12-01,{HASH},\n"), "by which later day"),
            (format!("{head}a,P,T,https://example.org/,,,2027-03-31,,\n"), "by which later day"),
        ];
        for (text, expected) in &cases {
            let why = Manifest::parse(text).unwrap_err();
            assert!(why.contains(expected), "{why}");
        }
        let hash_only = format!("{head}a,P,T,https://example.org/,,,,{HASH},\n");
        assert!(Manifest::parse(&hash_only).unwrap_err().contains("both a day and a hash"));
    }
}
