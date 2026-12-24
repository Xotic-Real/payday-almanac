//! Public holidays and business days.
//!
//! The holidays are read from a table that people keep: one row for each holiday in each State or
//! Territory, with where the date was read. This module checks that table against the rules that fix most
//! holidays (a date, a count of Mondays, or Easter), so that a mistyped date stops the build, and then
//! counts business days with it.

use crate::csv;
use crate::date;
use crate::date::Date;
use crate::sources;

/// Each State and Territory's short name, as the table writes it, and its full name.
pub const JURISDICTIONS: [(&str, &str); 8] = [
    ("ACT", "Australian Capital Territory"),
    ("NSW", "New South Wales"),
    ("NT", "Northern Territory"),
    ("QLD", "Queensland"),
    ("SA", "South Australia"),
    ("TAS", "Tasmania"),
    ("VIC", "Victoria"),
    ("WA", "Western Australia"),
];

pub fn jurisdiction_name(code: &str) -> Option<&'static str> {
    let mut i = 0;
    while i < JURISDICTIONS.len() {
        if JURISDICTIONS[i].0 == code {
            return Some(JURISDICTIONS[i].1);
        }
        i += 1;
    }
    None
}

/// How much of a State or Territory, and of the day, a holiday covers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scope {
    /// The whole State or Territory, all day.
    Whole,
    /// Only some places in it.
    Part,
    /// The whole State or Territory, but only some hours of the day.
    PartDay,
    /// Whether it covers the whole State is not settled.
    Disputed,
}

/// Why the holiday is on its date.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Basis {
    /// A rule fixes it on a weekday, and this module works the date out again to check the table.
    Rule,
    /// It falls on a Saturday or a Sunday, so it never changes a count of business days. It is listed so
    /// that the table is whole.
    Weekend,
    /// It stands in for, or adds to, a holiday that fell on a weekend.
    Substitute,
    /// A government names the day each year.
    Proclaimed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    /// It was read on the official list.
    Confirmed,
    /// It is expected, but the official list didn't have it when the list was read.
    Expected,
    /// It was taken from somewhere else, and the official list hasn't been read yet. A count treats it as
    /// a holiday, and nothing that is worked out from it is published.
    Drafted,
}

/// What the Tax Office's own table of public holidays says of a row's day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Listing {
    /// That table hasn't been read, or doesn't cover the day.
    Unread,
    /// The table has the day.
    Listed,
    /// The table covers the day and doesn't have it.
    Unlisted,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Holiday {
    pub date: Date,
    pub jurisdiction: String,
    pub name: String,
    pub scope: Scope,
    pub basis: Basis,
    pub status: Status,
    /// The key of the official list in the site's record of sources.
    pub source: String,
    pub listing: Listing,
}

/// Why a day isn't settled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Doubt {
    /// The State's or Territory's list hadn't fixed the day when it was read.
    Expected,
    /// Some places may keep another day in its stead, and no table of the Tax Office that covers the
    /// day has been read.
    Reach,
    /// The holiday is for part of the day, and no table of the Tax Office that covers the day has been
    /// read.
    Hours,
    /// It is on its State's list as a holiday for the whole State and the whole day, and the Tax
    /// Office's table covers the day and doesn't have it: two sources disagree.
    Conflict,
}

/// What a Monday to Friday is to a count of business days.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Standing {
    /// No holiday bears on it: a business day.
    Plain,
    /// A public holiday for the whole of a State or Territory, on that place's own list: not a
    /// business day.
    Holiday,
    /// A holiday whose reach or hours would leave it open, which the Tax Office's table has: not a
    /// business day.
    Listed,
    /// A holiday whose reach or hours would leave it open, on a day that the Tax Office's table covers
    /// and doesn't have: a business day.
    Unlisted,
    /// Not settled: a business day on the earliest reading and not on the latest.
    Open(Doubt),
}

/// Which way to read the days that are not settled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// Only weekends and confirmed whole-State holidays are skipped. This gives the earliest date that a
    /// count can end on: no later than the date on any other reading.
    Earliest,
    /// The days that are open are skipped as well: a holiday that is only expected, one whose reach is
    /// disputed, and one for part of a day while that question is open. This gives the latest date.
    Latest,
}

/// Easter Sunday in the Gregorian calendar, by the method that Meeus, Jones and Butcher gave.
pub fn easter_sunday(year: u32) -> Date {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    Date { year, month, day }
}

/// The first day on or after `from` that is the given weekday (0 for Monday to 6 for Sunday).
pub fn on_or_after(from: Date, weekday: u32) -> Date {
    let ahead = (weekday + 7 - from.weekday_index()) % 7;
    from.plus_days(ahead)
}

/// The `n`th of a weekday in a month, counting from 1: the second Monday in June is `(year, 6, 0, 2)`.
pub fn nth_weekday(year: u32, month: u32, weekday: u32, n: u32) -> Date {
    on_or_after(Date { year, month, day: 1 }, weekday).plus_days(7 * (n - 1))
}

/// One holiday that a rule fixes: its date in a year, where it is kept, its name, and how much of the
/// day it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Ruled {
    pub date: Date,
    pub jurisdiction: &'static str,
    pub name: &'static str,
    pub scope: Scope,
}

/// The last day that the rules below are given for: the end of the last year that seven of the eight lists
/// had when they were read. New South Wales's ended with 2027, and each of its days that a rule fixes in 2028
/// is on another place's list as well. A table can't claim to cover a later day until its lists are read and
/// their rules are added here.
pub fn rules_end() -> Date {
    Date { year: 2028, month: 12, day: 31 }
}

const ALL: [&str; 8] = ["ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA"];

/// A holiday on a fixed date. In a year when the date is a Saturday or a Sunday, the States differ in what
/// they do, so no rule is given and the official lists alone decide.
fn fixed(out: &mut Vec<Ruled>, date: Date, places: &[&'static str], name: &'static str) {
    if !date.is_weekend() {
        push_for(out, date, places, name);
    }
}

fn push_for(out: &mut Vec<Ruled>, date: Date, places: &[&'static str], name: &'static str) {
    let mut i = 0;
    while i < places.len() {
        out.push(Ruled { date, jurisdiction: places[i], name, scope: Scope::Whole });
        i += 1;
    }
}

/// A holiday for the evening only, on a fixed date. As with `fixed`, a weekend is left to the lists.
fn evening(out: &mut Vec<Ruled>, date: Date, places: &[&'static str], name: &'static str) {
    if date.is_weekend() {
        return;
    }
    let mut i = 0;
    while i < places.len() {
        out.push(Ruled { date, jurisdiction: places[i], name, scope: Scope::PartDay });
        i += 1;
    }
}

/// The holidays of a year that a rule fixes on a weekday, for every State and Territory. Holidays that
/// fall on a weekend are not here, nor the days that stand in for them, nor days that a government names
/// each year: the table marks those rows as such, and they are read from the official lists alone.
///
/// The rules guard the rows that are typed into the table. They are no source: a rule is given only for
/// the years that a list was read for, and `rules_end` is the last day that the set is complete for.
pub fn ruled(year: u32) -> Vec<Ruled> {
    let mut out: Vec<Ruled> = Vec::new();
    let easter = easter_sunday(year);
    fixed(&mut out, Date { year, month: 1, day: 1 }, &ALL, "New Year's Day");
    fixed(&mut out, Date { year, month: 1, day: 26 }, &ALL, "Australia Day");
    push_for(&mut out, easter.minus_days(2), &ALL, "Good Friday");
    push_for(&mut out, easter.plus_days(1), &ALL, "Easter Monday");
    fixed(&mut out, Date { year, month: 4, day: 25 }, &ALL, "Anzac Day");
    fixed(&mut out, Date { year, month: 12, day: 25 }, &ALL, "Christmas Day");
    fixed(&mut out, Date { year, month: 12, day: 26 }, &["ACT", "NSW", "NT", "QLD", "TAS", "VIC", "WA"], "Boxing Day");
    fixed(&mut out, Date { year, month: 12, day: 26 }, &["SA"], "Proclamation Day");

    // Western Australia's Labour Day, Western Australia Day and King's Birthday move in 2028. Until then its
    // King's Birthday is on a day that is proclaimed. In a year with a State election, of which the first is
    // 2029, its Labour Day is on the third Monday, and these rules end before that.
    if year <= 2027 {
        push_for(&mut out, nth_weekday(year, 3, date::MONDAY, 1), &["WA"], "Labour Day");
        push_for(&mut out, nth_weekday(year, 6, date::MONDAY, 1), &["WA"], "Western Australia Day");
    } else {
        push_for(&mut out, nth_weekday(year, 3, date::MONDAY, 2), &["WA"], "Labour Day");
        push_for(&mut out, nth_weekday(year, 6, date::MONDAY, 2), &["WA"], "King's Birthday");
        push_for(&mut out, nth_weekday(year, 11, date::MONDAY, 2), &["WA"], "Western Australia Day");
    }
    push_for(&mut out, nth_weekday(year, 3, date::MONDAY, 2), &["VIC"], "Labour Day");
    push_for(&mut out, nth_weekday(year, 3, date::MONDAY, 2), &["TAS"], "Eight Hours Day");
    push_for(&mut out, nth_weekday(year, 3, date::MONDAY, 2), &["ACT"], "Canberra Day");
    push_for(&mut out, nth_weekday(year, 3, date::MONDAY, 2), &["SA"], "Adelaide Cup Day");
    push_for(&mut out, nth_weekday(year, 5, date::MONDAY, 1), &["QLD"], "Labour Day");
    push_for(&mut out, nth_weekday(year, 5, date::MONDAY, 1), &["NT"], "May Day");
    push_for(&mut out, on_or_after(Date { year, month: 5, day: 27 }, date::MONDAY), &["ACT"], "Reconciliation Day");
    push_for(&mut out, nth_weekday(year, 6, date::MONDAY, 2), &["ACT", "NSW", "NT", "SA", "TAS", "VIC"], "King's Birthday");
    push_for(&mut out, nth_weekday(year, 8, date::MONDAY, 1), &["NT"], "Picnic Day");
    push_for(&mut out, nth_weekday(year, 10, date::MONDAY, 1), &["ACT", "NSW", "SA"], "Labour Day");
    push_for(&mut out, nth_weekday(year, 10, date::MONDAY, 1), &["QLD"], "King's Birthday");

    // Holidays for the evening only. Whether such a day is a business day is an open question until a
    // source settles it: see `Calendar::standing`.
    evening(&mut out, Date { year, month: 12, day: 24 }, &["NT", "QLD", "SA"], "Christmas Eve");
    evening(&mut out, Date { year, month: 12, day: 31 }, &["NT", "SA"], "New Year's Eve");
    out
}

/// The table of holidays, and the days that it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Calendar {
    /// In the order of their dates, and then of their places.
    pub holidays: Vec<Holiday>,
    /// The first and last days that the table is complete for.
    pub first: Date,
    pub last: Date,
    /// The first and last days that the Tax Office's own table of public holidays covers, once it has
    /// been read. Inside them every row says whether that table has its day.
    pub table: Option<(Date, Date)>,
}

pub const HEADER: [&str; 9] = ["date", "weekday", "jurisdiction", "name", "scope", "basis", "status", "source", "ato_table"];

fn scope_of(text: &str) -> Option<Scope> {
    match text {
        "whole" => Some(Scope::Whole),
        "part" => Some(Scope::Part),
        "part-day" => Some(Scope::PartDay),
        "disputed" => Some(Scope::Disputed),
        _ => None,
    }
}

pub fn scope_word(scope: Scope) -> &'static str {
    match scope {
        Scope::Whole => "whole",
        Scope::Part => "part",
        Scope::PartDay => "part-day",
        Scope::Disputed => "disputed",
    }
}

fn basis_of(text: &str) -> Option<Basis> {
    match text {
        "rule" => Some(Basis::Rule),
        "weekend" => Some(Basis::Weekend),
        "substitute" => Some(Basis::Substitute),
        "proclaimed" => Some(Basis::Proclaimed),
        _ => None,
    }
}

pub fn basis_word(basis: Basis) -> &'static str {
    match basis {
        Basis::Rule => "rule",
        Basis::Weekend => "weekend",
        Basis::Substitute => "substitute",
        Basis::Proclaimed => "proclaimed",
    }
}

fn status_of(text: &str) -> Option<Status> {
    match text {
        "confirmed" => Some(Status::Confirmed),
        "expected" => Some(Status::Expected),
        "drafted" => Some(Status::Drafted),
        _ => None,
    }
}

fn listing_of(text: &str) -> Option<Listing> {
    match text {
        "" => Some(Listing::Unread),
        "listed" => Some(Listing::Listed),
        "unlisted" => Some(Listing::Unlisted),
        _ => None,
    }
}

pub fn listing_word(listing: Listing) -> &'static str {
    match listing {
        Listing::Unread => "",
        Listing::Listed => "listed",
        Listing::Unlisted => "unlisted",
    }
}

pub fn status_word(status: Status) -> &'static str {
    match status {
        Status::Confirmed => "confirmed",
        Status::Expected => "expected",
        Status::Drafted => "drafted",
    }
}

impl Calendar {
    /// Reads the table, which is a CSV file with the columns of `HEADER`, and checks it. `first` and
    /// `last` say which days the table claims to be complete for. No table of the Tax Office is taken as
    /// read. A site always says whether that table was, so only tests use this.
    #[cfg(test)]
    pub fn parse(text: &str, first: Date, last: Date) -> Result<Calendar, String> {
        Calendar::parse_with(text, first, last, None)
    }

    /// The same, with the days that the Tax Office's own table covers, if it has been read.
    pub fn parse_with(text: &str, first: Date, last: Date, table: Option<(Date, Date)>) -> Result<Calendar, String> {
        if let Some((from, to)) = table {
            if to.is_before(&from) {
                return Err(String::from("the last day that the Tax Office's table covers is before the first"));
            }
        }
        if last.is_before(&first) {
            return Err(String::from("the last day covered is before the first"));
        }
        if rules_end().is_before(&last) {
            return Err(format!(
                "the rules that check the table are given up to {}, and the table says it covers days up to {}; read the lists for the later days and add their rules first",
                rules_end().iso(),
                last.iso()
            ));
        }
        let rows = csv::parse(text)?;
        if rows.is_empty() {
            return Err(String::from("the table is empty"));
        }
        // The last column is for what the Tax Office's table has. A table from before that one was read
        // may lack it, and then no row says anything of it.
        let columns = rows[0].len();
        if columns != HEADER.len() && columns != HEADER.len() - 1 {
            return Err(format!("the first line should be '{}'", HEADER.join(",")));
        }
        let mut i = 0;
        while i < columns {
            if rows[0][i] != HEADER[i] {
                return Err(format!("the first line should be '{}'", HEADER.join(",")));
            }
            i += 1;
        }
        if table.is_some() && columns != HEADER.len() {
            return Err(format!("the first line should be '{}', now that the Tax Office's table is in use", HEADER.join(",")));
        }
        let mut holidays: Vec<Holiday> = Vec::new();
        let mut number = 1;
        while number < rows.len() {
            let row = &rows[number];
            let line = number + 1;
            number += 1;
            if row.len() != columns {
                return Err(format!("line {line} has {} fields, not {}", row.len(), columns));
            }
            let date = match Date::parse(&row[0]) {
                Some(date) => date,
                None => return Err(format!("line {line}: '{}' isn't a date like 2027-01-26", row[0])),
            };
            // The weekday is typed beside the date, so that a slip in either one is caught.
            if row[1] != date.weekday() {
                return Err(format!("line {line}: {} is a {}, not '{}'", date.iso(), date.weekday(), row[1]));
            }
            if jurisdiction_name(&row[2]).is_none() {
                return Err(format!("line {line}: '{}' isn't a State or Territory's short name, such as NSW", row[2]));
            }
            if row[3].trim().is_empty() || row[3].trim() != row[3] {
                return Err(format!("line {line}: the holiday needs a name, with no spaces around it"));
            }
            let scope = match scope_of(&row[4]) {
                Some(scope) => scope,
                None => return Err(format!("line {line}: the scope '{}' should be whole, part, part-day or disputed", row[4])),
            };
            let basis = match basis_of(&row[5]) {
                Some(basis) => basis,
                None => return Err(format!("line {line}: the basis '{}' should be rule, weekend, substitute or proclaimed", row[5])),
            };
            let status = match status_of(&row[6]) {
                Some(status) => status,
                None => return Err(format!("line {line}: the status '{}' should be confirmed, expected or drafted", row[6])),
            };
            if !sources::is_key(&row[7]) {
                return Err(format!("line {line}: the source '{}' should be a key of the record of sources, such as nsw-holidays", row[7]));
            }
            let mark = if columns == HEADER.len() { row[8].as_str() } else { "" };
            let listing = match listing_of(mark) {
                Some(listing) => listing,
                None => return Err(format!("line {line}: the last field, '{mark}', should be empty, listed or unlisted")),
            };
            // A row says what the Tax Office's table has for its day exactly when that table covers the
            // day and the row could bear on a count. So nobody can skip a day that the table covers.
            let bears = scope != Scope::Part && !date.is_weekend();
            let covered = match table {
                Some((from, to)) => !date.is_before(&from) && !to.is_before(&date),
                None => false,
            };
            if bears && covered && listing == Listing::Unread {
                return Err(format!("line {line}: the Tax Office's table covers {}, so the last field should say whether that table has the day: listed or unlisted", date.iso()));
            }
            if !(bears && covered) && listing != Listing::Unread {
                return Err(format!(
                    "line {line}: the last field is '{mark}', and it should be empty: it is for a weekday holiday of a whole State or Territory, on a day that the Tax Office's table covers once that table has been read"
                ));
            }
            if (basis == Basis::Weekend) != date.is_weekend() {
                return Err(format!("line {line}: the basis 'weekend' is for a holiday on a Saturday or a Sunday, and only for those; {} is a {}", date.iso(), date.weekday()));
            }
            if date.is_before(&first) || last.is_before(&date) {
                return Err(format!("line {line}: {} is outside the days that the table covers, {} to {}", date.iso(), first.iso(), last.iso()));
            }
            if let Some(previous) = holidays.last() {
                let earlier = date.is_before(&previous.date);
                let same_day = date == previous.date;
                if earlier || (same_day && row[2].as_bytes() < previous.jurisdiction.as_bytes()) {
                    return Err(format!("line {line} is out of order: sort by date, then by State or Territory"));
                }
                if same_day && row[2] == previous.jurisdiction && row[3] == previous.name {
                    return Err(format!("line {line} repeats the line before it"));
                }
            }
            // The Tax Office's table has a day or it doesn't, whichever row the day is in.
            let mut at = holidays.len();
            while at > 0 && holidays[at - 1].date == date {
                at -= 1;
                let other = &holidays[at];
                if bears && other.scope != Scope::Part && other.listing != listing {
                    return Err(format!("line {line}: the rows of {} disagree about whether the Tax Office's table has the day", date.iso()));
                }
            }
            holidays.push(Holiday {
                date,
                jurisdiction: row[2].clone(),
                name: row[3].clone(),
                scope,
                basis,
                status,
                source: row[7].clone(),
                listing,
            });
        }
        let calendar = Calendar { holidays, first, last, table };
        calendar.check_against_rules()?;
        Ok(calendar)
    }

    /// Checks the table against the rules in both directions: every day that a rule fixes is in the
    /// table as a whole-State holiday, and every row that says a rule fixes it agrees with one.
    fn check_against_rules(&self) -> Result<(), String> {
        let mut problems: Vec<String> = Vec::new();
        let mut year = self.first.year;
        while year <= self.last.year {
            let expected = ruled(year);
            for rule in &expected {
                if rule.date.is_before(&self.first) || self.last.is_before(&rule.date) {
                    continue;
                }
                let mut found = false;
                for holiday in &self.holidays {
                    if holiday.date == rule.date && holiday.jurisdiction == rule.jurisdiction && holiday.name == rule.name {
                        found = true;
                        if holiday.scope != rule.scope || holiday.basis != Basis::Rule {
                            problems.push(format!(
                                "{} in {} on {} should have the scope '{}' and the basis 'rule'",
                                rule.name,
                                rule.jurisdiction,
                                rule.date.iso(),
                                scope_word(rule.scope)
                            ));
                        }
                    }
                }
                if !found {
                    problems.push(format!("the rules put {} in {} on {}, and the table has no such row", rule.name, rule.jurisdiction, rule.date.iso()));
                }
            }
            for holiday in &self.holidays {
                if holiday.date.year != year || holiday.basis != Basis::Rule {
                    continue;
                }
                let mut found = false;
                for rule in &expected {
                    if holiday.date == rule.date && holiday.jurisdiction == rule.jurisdiction && holiday.name == rule.name {
                        found = true;
                    }
                }
                if !found {
                    problems.push(format!(
                        "the table says a rule fixes {} in {} on {}, and no rule gives that day; correct the date, or mark the row 'substitute' or 'proclaimed'",
                        holiday.name,
                        holiday.jurisdiction,
                        holiday.date.iso()
                    ));
                }
            }
            year += 1;
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("\n"))
        }
    }

    pub fn covers(&self, date: Date) -> bool {
        !date.is_before(&self.first) && !self.last.is_before(&date)
    }

    /// The holidays on a day, of every scope.
    pub fn on(&self, date: Date) -> Vec<&Holiday> {
        let mut found: Vec<&Holiday> = Vec::new();
        for holiday in &self.holidays {
            if holiday.date == date {
                found.push(holiday);
            }
        }
        found
    }

    /// The keys of the sources that the rows cite, each once, in the order that they first appear.
    pub fn source_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for holiday in &self.holidays {
            let mut known = false;
            for key in &keys {
                if key == &holiday.source {
                    known = true;
                }
            }
            if !known {
                keys.push(holiday.source.clone());
            }
        }
        keys
    }

    /// What a day is to a count, from every row of the day that could bear on one. A row that is still a
    /// draft counts as if its list had it, so that a preview can be looked at; nothing that is worked out
    /// from a draft is published.
    pub fn standing(&self, date: Date) -> Standing {
        let mut any = false;
        let mut firm = false;
        let mut read = false;
        let mut expected = false;
        let mut disputed = false;
        let mut listing = Listing::Unread;
        for holiday in &self.holidays {
            if holiday.date != date || holiday.scope == Scope::Part {
                continue;
            }
            any = true;
            listing = holiday.listing;
            if holiday.status == Status::Expected {
                expected = true;
            } else {
                read = true;
                if holiday.scope == Scope::Whole {
                    firm = true;
                }
            }
            if holiday.scope == Scope::Disputed {
                disputed = true;
            }
        }
        if !any {
            return Standing::Plain;
        }
        if firm {
            // Its own list has it for the whole State and the whole day. If the Tax Office's table covers
            // the day and leaves it out, the two disagree, and the site doesn't choose between them.
            if listing == Listing::Unlisted {
                return Standing::Open(Doubt::Conflict);
            }
            return Standing::Holiday;
        }
        // From here on every row is expected, or is in doubt for its reach or its hours.
        if listing == Listing::Listed && read {
            return Standing::Listed;
        }
        if listing == Listing::Unlisted && !expected {
            return Standing::Unlisted;
        }
        // A listing settles a doubt about reach or hours. It never makes an expected day a settled one.
        if expected {
            Standing::Open(Doubt::Expected)
        } else if disputed {
            Standing::Open(Doubt::Reach)
        } else {
            Standing::Open(Doubt::Hours)
        }
    }

    /// Whether a holiday takes a day out of a count on a reading: on every reading if the day is settled
    /// as a holiday, and on the latest reading alone if it is open.
    pub fn is_whole_holiday(&self, date: Date, reading: Reading) -> bool {
        match self.standing(date) {
            Standing::Plain => false,
            Standing::Unlisted => false,
            Standing::Holiday => true,
            Standing::Listed => true,
            Standing::Open(_) => reading == Reading::Latest,
        }
    }

    /// Whether a day is a business day: not a Saturday, not a Sunday, and not a public holiday for the
    /// whole of any State or Territory.
    pub fn is_business_day(&self, date: Date, reading: Reading) -> bool {
        !date.is_weekend() && !self.is_whole_holiday(date, reading)
    }

    /// The day that is `count` business days after `start`. The start is not counted, so one business
    /// day after a Friday is the Monday, unless that is a holiday. It fails rather than count through
    /// days that the table doesn't cover.
    pub fn business_days_after(&self, start: Date, count: u32, reading: Reading) -> Result<Date, String> {
        if !self.covers(start) {
            return Err(format!("{} is outside the days that the holiday table covers, {} to {}", start.iso(), self.first.iso(), self.last.iso()));
        }
        let mut day = start;
        let mut counted = 0;
        while counted < count {
            day = day.plus_days(1);
            if !self.covers(day) {
                return Err(format!("counting {count} business days from {} runs past {}, the last day that the holiday table covers", start.iso(), self.last.iso()));
            }
            if self.is_business_day(day, reading) {
                counted += 1;
            }
        }
        Ok(day)
    }

    /// The days from the day after `start` to `end` that are not business days on the given reading
    /// because of a holiday, with weekends left out: these explain why a count ended where it did.
    pub fn holidays_between(&self, start: Date, end: Date, reading: Reading) -> Vec<Date> {
        let mut found: Vec<Date> = Vec::new();
        let mut day = start;
        while day.is_before(&end) {
            day = day.plus_days(1);
            if !day.is_weekend() && self.is_whole_holiday(day, reading) {
                found.push(day);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn easter_and_counted_weekdays() {
        // Easter Sundays as published in almanacs.
        let known = [
            (2019, 4, 21), (2020, 4, 12), (2021, 4, 4), (2022, 4, 17), (2023, 4, 9), (2024, 3, 31), (2025, 4, 20), (2026, 4, 5), (2027, 3, 28),
            (2028, 4, 16), (2029, 4, 1), (2030, 4, 21), (2038, 4, 25), (1943, 4, 25), (2008, 3, 23), (1818, 3, 22), (2000, 4, 23),
        ];
        for (year, month, day) in known {
            assert_eq!(easter_sunday(year), Date { year, month, day }, "{year}");
            assert_eq!(easter_sunday(year).weekday(), "Sunday");
        }
        assert_eq!(nth_weekday(2027, 6, date::MONDAY, 2), d("2027-06-14"));
        assert_eq!(nth_weekday(2026, 8, date::MONDAY, 1), d("2026-08-03"));
        assert_eq!(nth_weekday(2027, 3, date::MONDAY, 1), d("2027-03-01"));
        assert_eq!(nth_weekday(2027, 11, date::TUESDAY, 1), d("2027-11-02"));
        assert_eq!(on_or_after(d("2027-05-27"), date::MONDAY), d("2027-05-31"));
        assert_eq!(on_or_after(d("2024-05-27"), date::MONDAY), d("2024-05-27"));
    }

    /// A table for one State over a few weeks, as the rules give it.
    fn sample() -> Calendar {
        let text = "date,weekday,jurisdiction,name,scope,basis,status,source\n\
2027-01-01,Friday,ACT,New Year's Day,whole,rule,confirmed,act-list\n\
2027-01-01,Friday,NSW,New Year's Day,whole,rule,confirmed,nsw-list\n\
2027-01-01,Friday,NT,New Year's Day,whole,rule,confirmed,nt-list\n\
2027-01-01,Friday,QLD,New Year's Day,whole,rule,confirmed,qld-list\n\
2027-01-01,Friday,SA,New Year's Day,whole,rule,confirmed,sa-list\n\
2027-01-01,Friday,TAS,New Year's Day,whole,rule,confirmed,tas-list\n\
2027-01-01,Friday,VIC,New Year's Day,whole,rule,confirmed,vic-list\n\
2027-01-01,Friday,WA,New Year's Day,whole,rule,confirmed,wa-list\n\
2027-01-12,Tuesday,TAS,Some Show Day,part,proclaimed,confirmed,tas-list\n\
2027-01-13,Wednesday,VIC,A Cup Day,disputed,proclaimed,confirmed,vic-list\n\
2027-01-14,Thursday,WA,A Day Not Yet Named,whole,proclaimed,expected,wa-list\n\
2027-01-26,Tuesday,ACT,Australia Day,whole,rule,confirmed,act-list\n\
2027-01-26,Tuesday,NSW,Australia Day,whole,rule,confirmed,nsw-list\n\
2027-01-26,Tuesday,NT,Australia Day,whole,rule,confirmed,nt-list\n\
2027-01-26,Tuesday,QLD,Australia Day,whole,rule,confirmed,qld-list\n\
2027-01-26,Tuesday,SA,Australia Day,whole,rule,confirmed,sa-list\n\
2027-01-26,Tuesday,TAS,Australia Day,whole,rule,confirmed,tas-list\n\
2027-01-26,Tuesday,VIC,Australia Day,whole,rule,confirmed,vic-list\n\
2027-01-26,Tuesday,WA,Australia Day,whole,rule,confirmed,wa-list\n";
        Calendar::parse(text, d("2027-01-01"), d("2027-02-28")).unwrap()
    }

    #[test]
    fn counts_business_days() {
        let calendar = sample();
        // Friday 15 January 2027: seven business days later is Wednesday 27 January, because Tuesday 26
        // January is Australia Day.
        assert_eq!(calendar.business_days_after(d("2027-01-15"), 7, Reading::Earliest), Ok(d("2027-01-27")));
        assert_eq!(calendar.holidays_between(d("2027-01-15"), d("2027-01-27"), Reading::Earliest), vec![d("2027-01-26")]);
        // No holiday in the way: Monday 1 February to Wednesday 10 February.
        assert_eq!(calendar.business_days_after(d("2027-02-01"), 7, Reading::Earliest), Ok(d("2027-02-10")));
        assert_eq!(calendar.business_days_after(d("2027-02-01"), 0, Reading::Earliest), Ok(d("2027-02-01")));
        // A count from a weekend or a holiday starts on the next day all the same.
        assert_eq!(calendar.business_days_after(d("2027-01-01"), 1, Reading::Earliest), Ok(d("2027-01-04")));
        assert_eq!(calendar.business_days_after(d("2027-01-02"), 1, Reading::Earliest), Ok(d("2027-01-04")));
        // A holiday for part of a State is a business day on either reading. A disputed day and one
        // that is only expected are business days on the earliest reading alone.
        assert!(calendar.is_business_day(d("2027-01-12"), Reading::Earliest));
        assert!(calendar.is_business_day(d("2027-01-12"), Reading::Latest));
        assert!(calendar.is_business_day(d("2027-01-13"), Reading::Earliest));
        assert!(!calendar.is_business_day(d("2027-01-13"), Reading::Latest));
        assert!(calendar.is_business_day(d("2027-01-14"), Reading::Earliest));
        assert!(!calendar.is_business_day(d("2027-01-14"), Reading::Latest));
        assert_eq!(calendar.business_days_after(d("2027-01-11"), 3, Reading::Earliest), Ok(d("2027-01-14")));
        assert_eq!(calendar.business_days_after(d("2027-01-11"), 3, Reading::Latest), Ok(d("2027-01-18")));
        assert!(!calendar.is_business_day(d("2027-01-26"), Reading::Earliest));
        assert!(!calendar.is_business_day(d("2027-01-30"), Reading::Latest));
        // It never counts through days that it has no holidays for.
        assert!(calendar.business_days_after(d("2027-02-19"), 7, Reading::Earliest).unwrap_err().contains("runs past 2027-02-28"));
        assert!(calendar.business_days_after(d("2026-12-31"), 1, Reading::Earliest).is_err());
        assert_eq!(calendar.on(d("2027-01-26")).len(), 8);
        // The latest reading is never earlier than the earliest.
        let mut day = d("2027-01-01");
        while day.is_before(&d("2027-02-10")) {
            let early = calendar.business_days_after(day, 7, Reading::Earliest).unwrap();
            let late = calendar.business_days_after(day, 7, Reading::Latest).unwrap();
            assert!(!late.is_before(&early));
            assert!(day.is_before(&early));
            assert!(calendar.is_business_day(early, Reading::Earliest));
            day = day.plus_days(1);
        }
    }

    /// The last days of 2026, with the evening holidays of 24 and 31 December. With `marks`, the Tax
    /// Office's table covers the month, and they say what it has for the evenings and for the other days.
    fn christmas(marks: Option<(&str, &str)>) -> Calendar {
        let (evening, other) = match marks {
            Some(pair) => pair,
            None => ("", ""),
        };
        let mut text = String::from("date,weekday,jurisdiction,name,scope,basis,status,source,ato_table\n");
        for place in ["NT", "QLD", "SA"] {
            text.push_str(&format!("2026-12-24,Thursday,{place},Christmas Eve,part-day,rule,confirmed,the-list,{evening}\n"));
        }
        for place in ["ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA"] {
            text.push_str(&format!("2026-12-25,Friday,{place},Christmas Day,whole,rule,confirmed,the-list,{other}\n"));
        }
        text.push_str(&format!("2026-12-28,Monday,NSW,Boxing Day holiday,whole,substitute,confirmed,the-list,{other}\n"));
        for place in ["NT", "SA"] {
            text.push_str(&format!("2026-12-31,Thursday,{place},New Year's Eve,part-day,rule,confirmed,the-list,{evening}\n"));
        }
        let table = match marks {
            Some(_) => Some((d("2026-12-01"), d("2026-12-31"))),
            None => None,
        };
        Calendar::parse_with(&text, d("2026-12-01"), d("2026-12-31"), table).unwrap()
    }

    #[test]
    fn a_holiday_for_part_of_a_day_is_open_until_a_source_settles_it() {
        let calendar = christmas(None);
        // While the question is open, the evening of 24 December takes the day out of the latest reading
        // alone: seven business days from Tuesday 15 December end on the 24th, or on the 29th.
        assert!(calendar.is_business_day(d("2026-12-24"), Reading::Earliest));
        assert!(!calendar.is_business_day(d("2026-12-24"), Reading::Latest));
        assert_eq!(calendar.business_days_after(d("2026-12-15"), 7, Reading::Earliest), Ok(d("2026-12-24")));
        assert_eq!(calendar.business_days_after(d("2026-12-15"), 7, Reading::Latest), Ok(d("2026-12-29")));
        assert_eq!(calendar.standing(d("2026-12-24")), Standing::Open(Doubt::Hours));
        assert_eq!(calendar.standing(d("2026-12-25")), Standing::Holiday);
        assert_eq!(calendar.standing(d("2026-12-23")), Standing::Plain);
        // The Tax Office's table covers the day and doesn't have it: a business day on both readings.
        let calendar = christmas(Some(("unlisted", "listed")));
        assert_eq!(calendar.standing(d("2026-12-24")), Standing::Unlisted);
        assert!(calendar.is_business_day(d("2026-12-24"), Reading::Latest));
        assert_eq!(calendar.business_days_after(d("2026-12-15"), 7, Reading::Latest), Ok(d("2026-12-24")));
        // The table has it: not a business day on either reading, for anyone.
        let calendar = christmas(Some(("listed", "listed")));
        assert_eq!(calendar.standing(d("2026-12-24")), Standing::Listed);
        assert!(!calendar.is_business_day(d("2026-12-24"), Reading::Earliest));
        assert_eq!(calendar.business_days_after(d("2026-12-15"), 7, Reading::Earliest), Ok(d("2026-12-29")));
        // A holiday on its State's own list that the table leaves out: two sources disagree, so the day
        // is open and a count past it has two dates.
        let calendar = christmas(Some(("unlisted", "unlisted")));
        assert_eq!(calendar.standing(d("2026-12-25")), Standing::Open(Doubt::Conflict));
        assert!(calendar.is_business_day(d("2026-12-25"), Reading::Earliest));
        assert!(!calendar.is_business_day(d("2026-12-25"), Reading::Latest));
        // The rules know these evenings, so a row can't call one a holiday for the whole day, or leave
        // a place out.
        let whole = "date,weekday,jurisdiction,name,scope,basis,status,source\n\
2026-12-31,Thursday,NT,New Year's Eve,whole,rule,confirmed,the-list\n\
2026-12-31,Thursday,SA,New Year's Eve,part-day,rule,confirmed,the-list\n";
        let error = Calendar::parse(whole, d("2026-12-30"), d("2026-12-31")).unwrap_err();
        assert!(error.contains("New Year's Eve in NT on 2026-12-31 should have the scope 'part-day' and the basis 'rule'"), "{error}");
        let lacking = "date,weekday,jurisdiction,name,scope,basis,status,source\n\
2026-12-31,Thursday,SA,New Year's Eve,part-day,rule,confirmed,the-list\n";
        let error = Calendar::parse(lacking, d("2026-12-30"), d("2026-12-31")).unwrap_err();
        assert!(error.contains("the rules put New Year's Eve in NT on 2026-12-31, and the table has no such row"), "{error}");
    }

    #[test]
    fn a_table_cannot_reach_past_its_rules() {
        let header = "date,weekday,jurisdiction,name,scope,basis,status,source\n";
        let mut january = String::from(header);
        for place in ["ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA"] {
            january.push_str(&format!("2028-01-26,Wednesday,{place},Australia Day,whole,rule,confirmed,the-list\n"));
        }
        assert!(Calendar::parse(&january, d("2028-01-02"), d("2028-02-29")).is_ok());
        let error = Calendar::parse(&january, d("2028-01-02"), rules_end().plus_days(1)).unwrap_err();
        assert!(error.contains("the rules that check the table are given up to 2028-12-31"), "{error}");
        // Western Australia's Labour Day of 2028 isn't the first Monday of March any more, so a table with
        // the old day is refused, and so is one without the new day.
        let march = format!("{header}2028-03-06,Monday,WA,Labour Day,whole,rule,confirmed,the-list\n");
        let error = Calendar::parse(&march, d("2028-03-01"), d("2028-03-12")).unwrap_err();
        assert!(error.contains("Labour Day") && error.contains("2028-03-06"), "{error}");
        let mut march = String::from(header);
        for (place, name) in [("ACT", "Canberra Day"), ("SA", "Adelaide Cup Day"), ("TAS", "Eight Hours Day"), ("VIC", "Labour Day")] {
            march.push_str(&format!("2028-03-13,Monday,{place},{name},whole,rule,confirmed,the-list\n"));
        }
        let error = Calendar::parse(&march, d("2028-03-01"), d("2028-03-31")).unwrap_err();
        assert!(error.contains("the rules put Labour Day in WA on 2028-03-13, and the table has no such row"), "{error}");
    }

    #[test]
    fn refuses_tables_that_disagree_with_the_rules() {
        let good = "date,weekday,jurisdiction,name,scope,basis,status,source\n\
2027-06-07,Monday,WA,Western Australia Day,whole,rule,confirmed,wa-list\n";
        assert!(Calendar::parse(good, d("2027-06-01"), d("2027-06-13")).is_ok());
        // A rule's day that is missing.
        let missing = "date,weekday,jurisdiction,name,scope,basis,status,source\n";
        assert!(Calendar::parse(missing, d("2027-06-01"), d("2027-06-13")).unwrap_err().contains("the rules put Western Australia Day in WA on 2027-06-07"));
        // A mistyped date no longer matches the weekday beside it.
        let slip = good.replace("2027-06-07", "2027-06-08");
        assert!(Calendar::parse(&slip, d("2027-06-01"), d("2027-06-13")).unwrap_err().contains("2027-06-08 is a Tuesday, not 'Monday'"));
        // A wrong date with its own weekday disagrees with the rules.
        let wrong = good.replace("2027-06-07,Monday", "2027-06-08,Tuesday");
        let why = Calendar::parse(&wrong, d("2027-06-01"), d("2027-06-13")).unwrap_err();
        assert!(why.contains("the table has no such row") && why.contains("no rule gives that day"), "{why}");
        // A row that was only drafted counts as a holiday, and says where it is to be read.
        let drafted = Calendar::parse(&good.replace("confirmed", "drafted"), d("2027-06-01"), d("2027-06-13")).unwrap();
        assert_eq!(drafted.holidays[0].status, Status::Drafted);
        assert!(drafted.is_whole_holiday(d("2027-06-07"), Reading::Earliest));
        assert_eq!(drafted.source_keys(), vec![String::from("wa-list")]);
        // The wrong scope.
        let scope = good.replace("whole", "part");
        assert!(Calendar::parse(&scope, d("2027-06-01"), d("2027-06-13")).unwrap_err().contains("should have the scope 'whole'"));
        // Rows that can't be read.
        for (bad, why) in [
            ("2027-06-31,Monday,WA,X,whole,proclaimed,confirmed,the-list", "isn't a date"),
            ("2027-06-09,Wednesday,XX,X,whole,proclaimed,confirmed,the-list", "isn't a State or Territory"),
            ("2027-06-09,Wednesday,WA,X,all,proclaimed,confirmed,the-list", "the scope"),
            ("2027-06-09,Wednesday,WA,X,whole,law,confirmed,the-list", "the basis"),
            ("2027-06-09,Wednesday,WA,X,whole,weekend,confirmed,the-list", "is for a holiday on a Saturday"),
            ("2027-06-12,Saturday,WA,X,whole,proclaimed,confirmed,the-list", "is for a holiday on a Saturday"),
            ("2027-06-09,Wednesday,WA,X,whole,proclaimed,maybe,the-list", "the status"),
            ("2027-06-09,Wednesday,WA,X,whole,proclaimed,confirmed,https://example.org/", "should be a key"),
            ("2027-06-09,Monday,WA,X,whole,proclaimed,confirmed,the-list", "2027-06-09 is a Wednesday, not 'Monday'"),
            ("2027-06-21,Monday,WA,X,whole,proclaimed,confirmed,the-list", "outside the days"),
            ("2027-06-04,Friday,WA,X,whole,proclaimed,confirmed,the-list", "out of order"),
            ("2027-06-07,Monday,WA,Western Australia Day,whole,rule,confirmed,wa-list", "repeats"),
            ("2027-06-09,Wednesday,WA,X,whole,proclaimed,confirmed", "fields"),
        ] {
            let text = format!("{good}{bad}\n");
            let result = Calendar::parse(&text, d("2027-06-01"), d("2027-06-13"));
            assert!(result.clone().unwrap_err().contains(why), "{bad}: {result:?}");
        }
        assert!(Calendar::parse("wrong,header\n", d("2027-06-01"), d("2027-06-13")).is_err());
    }

    fn has(rules: &[Ruled], date: &str, place: &str, name: &str) -> bool {
        let mut found = false;
        for rule in rules {
            if rule.date == d(date) && rule.jurisdiction == place && rule.name == name {
                found = true;
            }
        }
        found
    }

    #[test]
    fn the_rules_for_a_year() {
        let rules = ruled(2027);
        assert!(has(&rules, "2027-01-01", "NT", "New Year's Day"));
        assert!(has(&rules, "2027-01-26", "SA", "Australia Day"));
        assert!(has(&rules, "2027-03-26", "TAS", "Good Friday"));
        assert!(has(&rules, "2027-03-29", "WA", "Easter Monday"));
        assert!(has(&rules, "2027-03-01", "WA", "Labour Day"));
        assert!(has(&rules, "2027-03-08", "VIC", "Labour Day"));
        assert!(has(&rules, "2027-03-08", "ACT", "Canberra Day"));
        assert!(has(&rules, "2027-05-03", "QLD", "Labour Day"));
        assert!(has(&rules, "2027-05-31", "ACT", "Reconciliation Day"));
        assert!(has(&rules, "2027-06-14", "NSW", "King's Birthday"));
        assert!(!has(&rules, "2027-06-14", "QLD", "King's Birthday"));
        assert!(!has(&rules, "2027-06-14", "WA", "King's Birthday"));
        assert!(has(&rules, "2027-10-04", "QLD", "King's Birthday"));
        assert!(has(&rules, "2027-10-04", "SA", "Labour Day"));
        assert!(has(&rules, "2027-08-02", "NT", "Picnic Day"));
        // In 2027 Anzac Day is a Sunday, Christmas Day a Saturday and Boxing Day a Sunday: no rule is
        // given for those, because the States differ in what they do then.
        assert!(!has(&rules, "2027-04-25", "NSW", "Anzac Day"));
        assert!(!has(&rules, "2027-12-25", "NSW", "Christmas Day"));
        assert!(!has(&rules, "2027-12-26", "SA", "Proclamation Day"));
        assert_eq!(rules.len(), 4 * 8 + 20 + 5);
        assert!(has(&rules, "2027-12-24", "QLD", "Christmas Eve") && has(&rules, "2027-12-31", "SA", "New Year's Eve") && !has(&rules, "2027-12-31", "QLD", "New Year's Eve"));
        let later = ruled(2028);
        assert!(has(&later, "2028-04-25", "NSW", "Anzac Day"));
        assert!(has(&later, "2028-12-25", "WA", "Christmas Day"));
        assert!(has(&later, "2028-12-26", "SA", "Proclamation Day"));
        assert!(has(&later, "2028-12-26", "VIC", "Boxing Day"));
        assert!(!has(&later, "2028-01-01", "VIC", "New Year's Day"));
        // Three of Western Australia's days move in 2028, and both evenings are on a Sunday that year.
        assert!(!has(&later, "2028-03-06", "WA", "Labour Day") && !has(&later, "2028-06-05", "WA", "Western Australia Day"));
        assert!(has(&later, "2028-03-13", "WA", "Labour Day") && has(&later, "2028-06-12", "WA", "King's Birthday") && has(&later, "2028-11-13", "WA", "Western Australia Day"));
        assert!(has(&later, "2028-03-13", "VIC", "Labour Day"));
        assert_eq!(later.len(), 6 * 8 + 21);
        for rule in ruled(2026) {
            assert!(!rule.date.is_weekend());
        }
    }
}
