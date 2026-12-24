//! Where the site's own figures come from. The generator asks here for four things: a value to put in a
//! sentence, blocks to put in a page, the tables that visitors download, and other files to offer.
//!
//! This is the only module that knows what the site is about. Everything else would build any site.
//!
//! What it computes from is in the site's folder: `kernel.conf` names the table of public holidays and
//! says which days the table is complete for and which paydays to make tables for. Each row of the table
//! cites an official list by its key in the site's record of sources. Until every one of those lists has
//! been read, nothing that is worked out from the table is published.

use crate::calendar;
use crate::calendar::Calendar;
use crate::calendar::Reading;
use crate::calendar::Standing;
use crate::config;
use crate::data::Cell;
use crate::data::Dataset;
use crate::date;
use crate::date::Date;
use crate::files;
use crate::ical;
use crate::markdown;
use crate::markdown::Block;
use crate::payday;
use crate::site::Site;
use crate::sources::Manifest;

/// A file that the site offers beside its pages and tables.
#[derive(Debug, Clone, PartialEq)]
pub struct Extra {
    /// Where it is, from the site's root, with no slash before it.
    pub path: String,
    pub title: String,
    pub text: String,
}

pub struct Kernel {
    calendar: Option<Calendar>,
    range: Option<payday::Range>,
    /// The day by which every list that the holiday table cites was read, or nothing while one of them
    /// hasn't been.
    read: Option<Date>,
    /// The path of the pages that hold each month's table, such as `/due-dates/`.
    due_pages: String,
    /// The page that shows the whole table of holidays, or nothing.
    holidays_page: String,
    /// The financial years that have a page of pay-cycle counts. These need no holidays.
    pay_years: Vec<String>,
    /// The keys of the Tax Office's table of public holidays and of the definition that it rests on,
    /// when the table is used to settle a day; otherwise none.
    table_sources: Vec<String>,
}

const KEYS: [&str; 9] = ["holidays", "holidays_first", "holidays_last", "holidays_page", "ato_table", "paydays_first", "paydays_last", "due_pages", "pay_years"];

/// The values and blocks that are worked out from the table of holidays, or that lead to something that
/// is. A page that uses one isn't published until every list that the table cites has been read.
const FROM_HOLIDAYS: [&str; 29] = [
    "due", "due-latest", "due-earliest", "due20", "example-payday", "example-due", "cycle-first-due", "gap", "holidays-checked",
    "holidays-checked-iso", "due-month", "non-business-days", "month-holidays", "month-nav", "due-cycle", "count-days", "cycle-calendars",
    "first-paydays", "due-month-20", "month-summary", "month-links", "weekday-links", "month-later", "two-dates",
    "due-monthly", "monthly-first-due", "monthly-calendars", "year-files", "year-nav",
];

/// The monthly paydays that have a calendar file: its name, the day of the month or 0 for the last, and the
/// day in words.
const MONTHLY: [(&str, u32, &str); 2] = [("15th", 15, "the 15th of each month"), ("last-day", 0, "the last day of each month")];

const WEEKDAY_SLUGS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn day_setting(entries: &[config::Entry], key: &str) -> Result<Date, String> {
    let text = config::required(entries, key)?;
    match Date::parse(&text) {
        Some(day) => Ok(day),
        None => Err(format!("{key}: '{text}' isn't a date like 2026-07-01")),
    }
}

fn weekday_from(text: &str) -> Option<u32> {
    let mut i = 0;
    while i < WEEKDAY_SLUGS.len() {
        if WEEKDAY_SLUGS[i] == text {
            return Some(i as u32);
        }
        i += 1;
    }
    None
}

/// The day that Payday Super starts. A fortnightly cycle is named by its first payday on or after it, so
/// that the name stays the same as the tables move on to later years.
fn epoch() -> Date {
    Date { year: 2026, month: 7, day: 1 }
}

/// The first payday on or after the start for a weekday's cycles: `phase` 1 is the fortnight that starts
/// in the first week, and 2 the one that starts in the second.
fn anchor(weekday: u32, phase: u32) -> Date {
    calendar::on_or_after(epoch(), weekday).plus_days(7 * (phase - 1))
}

fn phase_from(text: &str) -> Option<u32> {
    if text == "1" {
        Some(1)
    } else if text == "2" {
        Some(2)
    } else {
        None
    }
}

/// The day of a monthly payday: a day that every month has, or `last`, which stands as 0.
fn monthly_day(text: &str) -> Result<u32, String> {
    if text == "last" {
        return Ok(0);
    }
    match text.parse::<u32>() {
        Ok(day) if day >= 1 && day <= 28 => Ok(day),
        _ => Err(format!("'{text}' should be a day that every month has, from 1 to 28, or 'last'")),
    }
}

/// How many days from Monday to Friday a span has. Public holidays aren't taken out.
fn working_weekdays(first: Date, last: Date) -> u32 {
    let mut count = 0;
    let mut weekday = 0;
    while weekday < 5 {
        count += payday::weekday_count(first, last, weekday);
        weekday += 1;
    }
    count
}

/// A day of the month as it is said: `1st`, `2nd`, `3rd`, `4th`, `11th`, `21st`.
fn ordinal(day: u32) -> String {
    let ending = if day % 100 >= 11 && day % 100 <= 13 {
        "th"
    } else if day % 10 == 1 {
        "st"
    } else if day % 10 == 2 {
        "nd"
    } else if day % 10 == 3 {
        "rd"
    } else {
        "th"
    };
    format!("{day}{ending}")
}

/// A list of names with commas between them, or a word for none.
fn none_or(names: &[String]) -> String {
    if names.is_empty() { String::from("none") } else { names.join(", ") }
}

/// The calendar year that a run of months makes up, if they are January to December of one year.
fn one_year(months: &[(Date, Date)]) -> Option<u32> {
    if months.len() == 12 && months[0].0.month == 1 && months[11].0.year == months[0].0.year {
        Some(months[0].0.year)
    } else {
        None
    }
}

/// A month's name, with its year unless the table is about that one year.
fn month_label(first: Date, year: Option<u32>) -> String {
    match year {
        Some(_) => String::from(date::month_name(first.month)),
        None => first.month_and_year(),
    }
}

/// A list as words: `A`, `A and B`, or `A, B and C`.
fn words(names: &[String]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < names.len() {
        if i > 0 {
            out.push_str(if i + 1 == names.len() { " and " } else { ", " });
        }
        out.push_str(&names[i]);
        i += 1;
    }
    out
}

fn strings(items: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        out.push(String::from(*item));
    }
    out
}

impl Kernel {
    /// A kernel with no figures, for a site that needs none.
    pub fn empty() -> Kernel {
        Kernel { calendar: None, range: None, read: None, due_pages: String::new(), holidays_page: String::new(), pay_years: Vec::new(), table_sources: Vec::new() }
    }

    /// Reads the settings and the table of holidays that they name. `read` fetches a file of the site
    /// by its path from the site's folder.
    pub fn parse(settings: &str, holidays: &str) -> Result<Kernel, String> {
        let entries = config::parse(settings, 1)?;
        config::only(&entries, &KEYS)?;
        let first = day_setting(&entries, "holidays_first")?;
        let last = day_setting(&entries, "holidays_last")?;
        // The Tax Office's own table of public holidays settles a day only once it has been read, with
        // the source of the definition that it rests on, and only for the days that it covers.
        let mut table: Option<(Date, Date)> = None;
        let mut table_sources: Vec<String> = Vec::new();
        if let Some(text) = config::get(&entries, "ato_table")? {
            let words: Vec<&str> = text.split_whitespace().collect();
            let mut good = words.len() == 1 && words[0] == "none";
            if words.len() == 4 && crate::sources::is_key(words[2]) && crate::sources::is_key(words[3]) {
                if let Some(from) = Date::parse(words[0]) {
                    if let Some(to) = Date::parse(words[1]) {
                        table = Some((from, to));
                        table_sources.push(String::from(words[2]));
                        table_sources.push(String::from(words[3]));
                        good = true;
                    }
                }
            }
            if !good {
                return Err(String::from(
                    "ato_table should be 'none', or the first and last days that the Tax Office's table of public holidays covers and then two keys of the record of sources, the table's and that of the definition that it rests on, such as '2026-07-01 2027-06-30 ato-holiday-table sg-act'",
                ));
            }
        }
        let calendar = match Calendar::parse_with(holidays, first, last, table) {
            Ok(calendar) => calendar,
            Err(why) => return Err(format!("the table of holidays: {why}")),
        };
        let range = payday::Range { first: day_setting(&entries, "paydays_first")?, last: day_setting(&entries, "paydays_last")? };
        if range.last.is_before(&range.first) {
            return Err(String::from("paydays_last is before paydays_first"));
        }
        // Every payday's count has to end inside the table of holidays, or a table would show a guess.
        payday::due(&calendar, range.first, payday::EXTENDED)?;
        payday::due(&calendar, range.last, payday::EXTENDED)?;
        let due_pages = config::required(&entries, "due_pages")?;
        if !due_pages.starts_with('/') || !due_pages.ends_with('/') {
            return Err(String::from("due_pages should be a path that starts and ends with a slash, such as /due-dates/"));
        }
        let pay_years = match config::get(&entries, "pay_years")? {
            Some(text) => config::list(&text),
            None => Vec::new(),
        };
        for year in &pay_years {
            if payday::year_span(year).is_none() {
                return Err(format!("pay_years: '{year}' isn't a financial year like 2026-27 or a calendar year like 2027"));
            }
        }
        let holidays_page = match config::get(&entries, "holidays_page")? {
            Some(path) => path,
            None => String::new(),
        };
        if !holidays_page.is_empty() && (!holidays_page.starts_with('/') || !holidays_page.ends_with('/')) {
            return Err(String::from("holidays_page should be a path that starts and ends with a slash, such as /holidays/"));
        }
        Ok(Kernel { calendar: Some(calendar), range: Some(range), read: None, due_pages, holidays_page, pay_years, table_sources })
    }

    /// Reads `kernel.conf` from the site's folder, if it has one.
    pub fn load(site_dir: &str) -> Result<Kernel, String> {
        let settings = match files::read_optional(&files::join(site_dir, "kernel.conf"))? {
            Some(settings) => settings,
            None => return Ok(Kernel::empty()),
        };
        let entries = match config::parse(&settings, 1) {
            Ok(entries) => entries,
            Err(why) => return Err(format!("kernel.conf: {why}")),
        };
        let path = match config::required(&entries, "holidays") {
            Ok(path) => path,
            Err(why) => return Err(format!("kernel.conf: {why}")),
        };
        if !files::is_plain(&path) {
            return Err(format!("kernel.conf: holidays: '{path}' should be a plain path inside the site's folder"));
        }
        let holidays = files::read(&files::join(site_dir, &path))?;
        match Kernel::parse(&settings, &holidays) {
            Ok(kernel) => Ok(kernel),
            Err(why) => Err(format!("kernel.conf: {why}")),
        }
    }

    /// Whether a value or a block of that name is worked out from the table of holidays.
    pub fn needs_holidays(name: &str) -> bool {
        for known in &FROM_HOLIDAYS {
            if *known == name {
                return true;
            }
        }
        false
    }

    /// Whether a table for download is worked out from the table of holidays.
    pub fn table_needs_holidays(name: &str) -> bool {
        name == "public-holidays" || name == "non-business-days" || name.starts_with("payday-super-due-dates-")
    }

    /// The page that shows the whole table of holidays, or nothing if the site has none.
    pub fn holidays_page(&self) -> &str {
        &self.holidays_page
    }

    /// The keys of the sources that the table of holidays cites.
    pub fn holiday_sources(&self) -> Vec<String> {
        match &self.calendar {
            Some(calendar) => calendar.source_keys(),
            None => Vec::new(),
        }
    }

    /// Checks the table of holidays against the record of sources, and takes from the record the day by
    /// which every list was read. A row has to cite a source that the record has, and it is marked as
    /// drafted exactly while that source hasn't been read: so the table itself says which of its rows
    /// nobody has compared with an official list.
    pub fn read_sources(&mut self, manifest: &Manifest) -> Vec<String> {
        let mut problems: Vec<String> = Vec::new();
        let keys = self.holiday_sources();
        if let Some(calendar) = &self.calendar {
            for key in &keys {
                let source = match manifest.get(key) {
                    Some(source) => source,
                    None => {
                        problems.push(format!("the table of holidays cites '{key}', which the record of sources lacks"));
                        continue;
                    }
                };
                let mut drafted = 0;
                let mut others = 0;
                for holiday in &calendar.holidays {
                    if &holiday.source == key {
                        if holiday.status == calendar::Status::Drafted {
                            drafted += 1;
                        } else {
                            others += 1;
                        }
                    }
                }
                match source.read {
                    Some(day) => {
                        if drafted > 0 {
                            problems.push(format!(
                                "the table of holidays: {drafted} rows that cite '{key}' are still marked as drafted, though it was read on {}; mark each as confirmed or expected",
                                day.iso()
                            ));
                        }
                    }
                    None => {
                        if others > 0 {
                            problems.push(format!(
                                "the table of holidays: {others} rows that cite '{key}' are marked as confirmed or expected, but it hasn't been read; mark them as drafted"
                            ));
                        }
                    }
                }
            }
        }
        // What settles a day is a source like any other: it has to have been read.
        let mut keys = keys;
        for key in &self.table_sources {
            match manifest.get(key) {
                Some(source) => {
                    if source.read.is_none() {
                        problems.push(format!("kernel.conf: ato_table names '{key}', which hasn't been read; say 'ato_table: none' until it has"));
                    }
                }
                None => problems.push(format!("kernel.conf: ato_table names '{key}', which the record of sources lacks")),
            }
            let mut known = false;
            for other in &keys {
                if other == key {
                    known = true;
                }
            }
            if !known {
                keys.push(key.clone());
            }
        }
        self.read = if problems.is_empty() { manifest.read_by(&keys) } else { None };
        problems
    }

    /// Whether every list that the table of holidays cites has been read. A site with no table has
    /// nothing to wait for.
    pub fn holidays_are_read(&self) -> bool {
        self.calendar.is_none() || self.read.is_some()
    }

    fn parts(&self) -> Result<(&Calendar, payday::Range, Date), String> {
        match (&self.calendar, self.range) {
            // The day is the stamp of the files that are made from the table. Until the lists have been
            // read it is the first payday, and such a file isn't published.
            (Some(calendar), Some(range)) => Ok((
                calendar,
                range,
                match self.read {
                    Some(day) => day,
                    None => range.first,
                },
            )),
            _ => Err(String::from("this needs kernel.conf and its table of holidays, and the site has none")),
        }
    }

    fn payday_argument(&self, arguments: &[String]) -> Result<(&Calendar, Date), String> {
        let (calendar, range, _) = self.parts()?;
        if arguments.len() != 1 {
            return Err(String::from("it takes one payday, written like 2027-01-15"));
        }
        let day = match Date::parse(&arguments[0]) {
            Some(day) => day,
            None => return Err(format!("'{}' isn't a date like 2027-01-15", arguments[0])),
        };
        if !range.has(day) {
            return Err(format!("{} is outside the paydays that the tables cover, {} to {}", day.iso(), range.first.iso(), range.last.iso()));
        }
        Ok((calendar, day))
    }

    fn due_value(&self, arguments: &[String], count: u32, latest: bool) -> Result<String, String> {
        let (calendar, day) = self.payday_argument(arguments)?;
        let due = payday::due(calendar, day, count)?;
        if latest {
            return Ok(due.latest.full());
        }
        if !due.is_settled() {
            return Err(format!(
                "the due date for {} isn't settled ({} or {}), so a sentence can't give one date; use the month's table, or due-earliest and due-latest",
                day.iso(),
                due.earliest.iso(),
                due.latest.iso()
            ));
        }
        Ok(due.earliest.full())
    }

    /// The text for `{{name arguments}}` inside a sentence, or `None` if the name isn't a value's.
    pub fn value(&self, name: &str, arguments: &[String]) -> Option<Result<String, String>> {
        if cfg!(test) && name == "double" {
            return Some(match arguments.first().and_then(|text| text.parse::<i64>().ok()) {
                Some(number) => Ok(crate::data::whole(number * 2)),
                None => Err(String::from("'double' takes a whole number")),
            });
        }
        match name {
            // The day by which super has to be in the fund, as `Wednesday 27 January 2027`.
            "due" => Some(self.due_value(arguments, payday::STANDARD, false)),
            "due-latest" => Some(self.due_value(arguments, payday::STANDARD, true)),
            "due20" => Some(self.due_value(arguments, payday::EXTENDED, false)),
            "due-earliest" => Some(match self.payday_argument(arguments) {
                Ok((calendar, day)) => match payday::due(calendar, day, payday::STANDARD) {
                    Ok(due) => Ok(due.earliest.full()),
                    Err(why) => Err(why),
                },
                Err(why) => Err(why),
            }),
            // A date in full, with its weekday worked out: `Friday 15 January 2027`.
            "day" => Some(match arguments.first().and_then(|text| Date::parse(text)) {
                Some(day) if arguments.len() == 1 => Ok(day.full()),
                _ => Err(String::from("it takes one date, written like 2027-01-15")),
            }),
            // How many times a weekday falls in a financial year: `{{weekday-count 2026-27 wednesday}}`.
            "weekday-count" => Some(self.weekday_count(arguments)),
            "holidays-checked" => Some(match self.parts() {
                Ok(_) => Ok(match self.read {
                    Some(day) => day.long(),
                    None => String::from("a day yet to come"),
                }),
                Err(why) => Err(why),
            }),
            "paydays-first" => Some(match self.parts() {
                Ok((_, range, _)) => Ok(range.first.long()),
                Err(why) => Err(why),
            }),
            "paydays-last" => Some(match self.parts() {
                Ok((_, range, _)) => Ok(range.last.long()),
                Err(why) => Err(why),
            }),
            // `January 2027` for `2027-01`.
            "month-name" => Some(match self.month_argument(arguments) {
                Ok((first, _)) => Ok(format!("{} {}", date::month_name(first.month), first.year)),
                Err(why) => Err(why),
            }),
            // A number that puts months and weekdays in order in a list of pages: `202701`, and 1 for Monday.
            "month-number" => Some(match self.month_argument(arguments) {
                Ok((first, _)) => Ok(format!("{}", first.year * 100 + first.month)),
                Err(why) => Err(why),
            }),
            "weekday-number" => Some(match arguments.first().and_then(|text| weekday_from(text)) {
                Some(weekday) => Ok(format!("{}", weekday + 1)),
                None => Err(String::from("it takes a weekday in small letters, like thursday")),
            }),
            // The financial year that a month is in, like `2026-27`.
            "month-year" => Some(match self.month_argument(arguments) {
                Ok((first, _)) => Ok(payday::financial_year_of(first)),
                Err(why) => Err(why),
            }),
            // A payday near the middle of a month, and when its super is due, for a page's first sentence.
            "example-payday" => Some(match self.example(arguments) {
                Ok((payday, _)) => Ok(payday.full()),
                Err(why) => Err(why),
            }),
            "example-due" => Some(match self.example(arguments) {
                Ok((_, due)) => Ok(due.full()),
                Err(why) => Err(why),
            }),
            // A sentence on which of a month's paydays the public holidays give a later date, with the space
            // before it, or nothing: `{{month-later 2027-01}}`.
            "month-later" => Some(match self.month_days(arguments) {
                Ok((calendar, days)) => payday::later_sentence(calendar, &days),
                Err(why) => Err(why),
            }),
            // `Thursday` for `thursday`.
            "weekday-name" => Some(match arguments.first().and_then(|text| weekday_from(text)) {
                Some(weekday) => Ok(String::from(date::weekday_name(weekday))),
                None => Err(String::from("it takes a weekday in small letters, like thursday")),
            }),
            // The first payday of a fortnightly cycle: `{{cycle-anchor thursday 2}}`.
            "cycle-anchor" => Some(match self.cycle_argument(arguments) {
                Ok((weekday, phase)) => Ok(anchor(weekday, phase).full()),
                Err(why) => Err(why),
            }),
            // How many paydays a cycle has in a financial year: `{{cycle-count thursday 2 2026-27}}`, or
            // with 0 for the weekly cycle.
            "cycle-count" => Some(match self.cycle_days(arguments) {
                Ok((_, days)) => Ok(format!("{}", days.len())),
                Err(why) => Err(why),
            }),
            // The first payday of a cycle in a financial year, and when its super is due.
            "cycle-first" => Some(match self.cycle_days(arguments) {
                Ok((_, days)) => match days.first() {
                    Some(day) => Ok(day.full()),
                    None => Err(String::from("the cycle has no payday in that year")),
                },
                Err(why) => Err(why),
            }),
            "cycle-first-due" => Some(match self.cycle_days(arguments) {
                Ok((calendar, days)) => match days.first() {
                    Some(day) => match payday::due(calendar, *day, payday::STANDARD) {
                        Ok(due) => Ok(due.latest.full()),
                        Err(why) => Err(why),
                    },
                    None => Err(String::from("the cycle has no payday in that year")),
                },
                Err(why) => Err(why),
            }),
            // The first payday of monthly pay in a financial year, and when its super is due:
            // `{{monthly-first 2026-27 15}}`, or `last` for the last day of each month.
            "monthly-first" => Some(match self.monthly_days(arguments) {
                Ok((_, days)) => Ok(days[0].full()),
                Err(why) => Err(why),
            }),
            "monthly-first-due" => Some(match self.monthly_days(arguments) {
                Ok((calendar, days)) => match payday::due(calendar, days[0], payday::STANDARD) {
                    Ok(due) if due.is_settled() => Ok(due.earliest.full()),
                    Ok(_) => Err(format!("the due date for {} isn't settled, so a sentence can't give one date", days[0].iso())),
                    Err(why) => Err(why),
                },
                Err(why) => Err(why),
            }),
            // The day that the table of holidays was last read against its sources, as `2026-12-23`.
            "holidays-checked-iso" => Some(match self.parts() {
                Ok(_) => Ok(match self.read {
                    Some(day) => day.iso(),
                    None => String::from("not-yet"),
                }),
                Err(why) => Err(why),
            }),
            // The weekdays that come 53 times in a financial year, as `a Wednesday` or `a Thursday or a
            // Friday`, and the days that a fortnightly cycle has to pay on to have 27 paydays in it.
            "long-weekdays" => Some(match self.extra_days(arguments) {
                Ok(days) => {
                    let mut names: Vec<String> = Vec::new();
                    for day in &days {
                        names.push(format!("a {}", day.weekday()));
                    }
                    Ok(names.join(" or "))
                }
                Err(why) => Err(why),
            }),
            "long-fortnights" => Some(match self.extra_days(arguments) {
                Ok(days) => {
                    let mut names: Vec<String> = Vec::new();
                    for day in &days {
                        names.push(day.full());
                    }
                    Ok(names.join(" or "))
                }
                Err(why) => Err(why),
            }),
            // The fewest and the most calendar days from a payday to its due date, over every payday that
            // the tables cover, and a payday that has the most: `{{gap fewest}}`, `{{gap most}}`,
            // `{{gap longest-payday}}`.
            "gap" => Some(self.gap(arguments)),
            // The months in which a weekday comes five times, as words: `{{five-months 2027-01 2027-12 friday}}`.
            "five-months" => Some(self.five_months(arguments)),
            // The months in which a fortnightly cycle has three paydays, as words, for the cycle whose first
            // payday in those months is the day given: `{{three-months 2027-01 2027-12 2027-01-05}}`.
            "three-months" => Some(self.three_months(arguments)),
            // The first and last days of a financial year, as `1 July 2026` and `30 June 2027`.
            "year-first" => Some(match self.year_argument(arguments) {
                Ok((first, _)) => Ok(first.long()),
                Err(why) => Err(why),
            }),
            "year-last" => Some(match self.year_argument(arguments) {
                Ok((_, last)) => Ok(last.long()),
                Err(why) => Err(why),
            }),
            // The first and last days of the table of holidays.
            "holidays-first" => Some(match self.parts() {
                Ok((calendar, _, _)) => Ok(calendar.first.long()),
                Err(why) => Err(why),
            }),
            "holidays-last" => Some(match self.parts() {
                Ok((calendar, _, _)) => Ok(calendar.last.long()),
                Err(why) => Err(why),
            }),
            "holidays-last-month" => Some(match self.parts() {
                Ok((calendar, _, _)) => Ok(calendar.last.month_and_year()),
                Err(why) => Err(why),
            }),
            // The day that Payday Super starts, so that no page has to type it.
            "rule-start" => Some(Ok(epoch().long())),
            "rule-start-month" => Some(Ok(epoch().month_and_year())),
            // A year as a reader would say it: `the 2026-27 financial year`, or `2027` for a calendar year.
            "year-name" => Some(match self.year_argument(arguments) {
                Ok((first, _)) => Ok(if first.month == 7 { format!("the {} financial year", arguments[0]) } else { arguments[0].clone() }),
                Err(why) => Err(why),
            }),
            // How many days from Monday to Friday a year has: `{{weekday-total 2026-27}}`.
            "weekday-total" => Some(match self.year_argument(arguments) {
                Ok((first, last)) => Ok(format!("{}", working_weekdays(first, last))),
                Err(why) => Err(why),
            }),
            // The months in which a day of the month falls on a weekend, as words: `{{weekend-months 2027 15}}`,
            // or `last` for the last day of each month.
            "weekend-months" => Some(self.weekend_months(arguments)),
            _ => None,
        }
    }

    fn month_argument(&self, arguments: &[String]) -> Result<(Date, Date), String> {
        if arguments.len() != 1 {
            return Err(String::from("it takes one month, written like 2027-01"));
        }
        match payday::month(&arguments[0]) {
            Some(days) => Ok(days),
            None => Err(format!("'{}' isn't a month like 2027-01", arguments[0])),
        }
    }

    /// A payday to show as a month's example, with its due date: the first day from the 15th on that is a
    /// business day whichever way an unsettled holiday goes, and whose due date is settled too and isn't
    /// itself a day with a holiday of any kind for a whole State or Territory. In a month that has no such
    /// day from the 15th on, as when every later count passes Christmas, the search goes on from the 1st.
    fn example(&self, arguments: &[String]) -> Result<(Date, Date), String> {
        let (calendar, range, _) = self.parts()?;
        let (first, last) = self.month_argument(arguments)?;
        let mut day = Date { year: first.year, month: first.month, day: 15 };
        let mut tried = 0;
        while tried < last.day {
            if range.has(day) && calendar.is_business_day(day, Reading::Earliest) && calendar.is_business_day(day, Reading::Latest) {
                let due = payday::due(calendar, day, payday::STANDARD)?;
                let mut plain = true;
                for holiday in calendar.on(due.earliest) {
                    if holiday.scope != calendar::Scope::Part {
                        plain = false;
                    }
                }
                if due.is_settled() && plain {
                    return Ok((day, due.earliest));
                }
            }
            tried += 1;
            day = if day == last { first } else { day.plus_days(1) };
        }
        Err(format!("no payday of {} has a settled due date to show as an example", arguments[0]))
    }

    /// A weekday and which of its fortnightly cycles: 1 or 2, or 0 where the weekly cycle may be meant.
    fn cycle_argument(&self, arguments: &[String]) -> Result<(u32, u32), String> {
        if arguments.len() < 2 {
            return Err(String::from("it takes a weekday and a cycle, like thursday 2"));
        }
        let weekday = match weekday_from(&arguments[0]) {
            Some(weekday) => weekday,
            None => return Err(format!("'{}' isn't a weekday in small letters, like thursday", arguments[0])),
        };
        match phase_from(&arguments[1]) {
            Some(phase) => Ok((weekday, phase)),
            None => Err(format!("'{}' should be 1, for the fortnight that starts in the first week of July 2026, or 2", arguments[1])),
        }
    }

    /// The paydays of a cycle in a financial year: `thursday 0 2026-27` is every Thursday, and 1 and 2 are
    /// the two fortnightly cycles.
    fn cycle_days(&self, arguments: &[String]) -> Result<(&Calendar, Vec<Date>), String> {
        let (calendar, range, _) = self.parts()?;
        if arguments.len() != 3 {
            return Err(String::from("it takes a weekday, a cycle and a financial year, like thursday 2 2026-27"));
        }
        let weekday = match weekday_from(&arguments[0]) {
            Some(weekday) => weekday,
            None => return Err(format!("'{}' isn't a weekday in small letters, like thursday", arguments[0])),
        };
        let (first, last) = match payday::financial_year(&arguments[2]) {
            Some(days) => days,
            None => return Err(format!("'{}' isn't a financial year like 2026-27", arguments[2])),
        };
        if !range.has(first) || !range.has(last) {
            return Err(format!("the tables don't cover every payday of {}", arguments[2]));
        }
        let days = if arguments[1] == "0" {
            payday::cycle(anchor(weekday, 1), 7, first, last)
        } else {
            match phase_from(&arguments[1]) {
                Some(phase) => payday::cycle(anchor(weekday, phase), 14, first, last),
                None => return Err(format!("'{}' should be 0 for weekly, or 1 or 2 for one of the fortnightly cycles", arguments[1])),
            }
        };
        Ok((calendar, days))
    }

    /// The paydays of monthly pay in a financial year: `2026-27 15` is the 15th of each month, and
    /// `2026-27 last` the last day of each.
    fn monthly_days(&self, arguments: &[String]) -> Result<(&Calendar, Vec<Date>), String> {
        let (calendar, range, _) = self.parts()?;
        if arguments.len() != 2 {
            return Err(String::from("it takes a financial year and a day of the month, like 2026-27 15, or 2026-27 last"));
        }
        let (first, last) = match payday::financial_year(&arguments[0]) {
            Some(days) => days,
            None => return Err(format!("'{}' isn't a financial year like 2026-27", arguments[0])),
        };
        if !range.has(first) || !range.has(last) {
            return Err(format!("the tables don't cover every payday of {}", arguments[0]));
        }
        Ok((calendar, payday::monthly(monthly_day(&arguments[1])?, first, last)))
    }

    fn gap(&self, arguments: &[String]) -> Result<String, String> {
        let (calendar, range, _) = self.parts()?;
        if arguments.len() != 1 {
            return Err(String::from("it takes fewest, most or longest-payday"));
        }
        let mut fewest: u32 = 0;
        let mut most: u32 = 0;
        let mut longest = range.first;
        let mut day = range.first;
        loop {
            // The later date is the one that the rule allows, when a holiday isn't settled.
            let due = payday::due(calendar, day, payday::STANDARD)?;
            let days = due.latest.ordinal() - day.ordinal();
            if day == range.first || days < fewest {
                fewest = days;
            }
            if days > most {
                most = days;
                longest = day;
            }
            if day == range.last {
                break;
            }
            day = day.plus_days(1);
        }
        match arguments[0].as_str() {
            "fewest" => Ok(format!("{fewest}")),
            "most" => Ok(format!("{most}")),
            "longest-payday" => Ok(longest.full()),
            _ => Err(format!("'{}' should be fewest, most or longest-payday", arguments[0])),
        }
    }

    /// The first days of a financial year beyond its 52 whole weeks: one day, or two when the year has a
    /// 29 February in it. A weekly payday on one of their weekdays comes 53 times, and a fortnightly cycle
    /// that pays on one of these days has 27 paydays in the year.
    /// The one year that a value or a block is asked about, as its first and last days.
    fn year_argument(&self, arguments: &[String]) -> Result<(Date, Date), String> {
        if arguments.is_empty() {
            return Err(String::from("it takes a financial year like 2026-27 or a calendar year like 2027"));
        }
        match payday::year_span(&arguments[0]) {
            Some(days) => Ok(days),
            None => Err(format!("'{}' isn't a financial year like 2026-27 or a calendar year like 2027", arguments[0])),
        }
    }

    /// The months of a year, each as its first and last days.
    fn months_of_year(&self, arguments: &[String]) -> Result<Vec<(Date, Date)>, String> {
        let (first, last) = self.year_argument(arguments)?;
        let mut months: Vec<(Date, Date)> = Vec::new();
        let mut start = first;
        while !last.is_before(&start) {
            let end = Date { year: start.year, month: start.month, day: date::days_in_month(start.year, start.month) };
            months.push((start, end));
            start = end.plus_days(1);
        }
        Ok(months)
    }

    fn extra_days(&self, arguments: &[String]) -> Result<Vec<Date>, String> {
        if arguments.len() != 1 {
            return Err(String::from("it takes one year, written like 2026-27 or 2027"));
        }
        let (first, last) = self.year_argument(arguments)?;
        let length = last.ordinal() - first.ordinal() + 1;
        let mut days: Vec<Date> = Vec::new();
        let mut extra = 0;
        while extra + 364 < length {
            days.push(first.plus_days(extra));
            extra += 1;
        }
        Ok(days)
    }

    fn year_shape(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        let days = self.extra_days(arguments)?;
        let (first, last) = self.year_argument(arguments)?;
        let length = last.ordinal() - first.ordinal() + 1;
        let text = if days.len() == 1 {
            format!(
                "The year runs from {} to {}. That is {length} days, or 52 weeks and one day. The extra day is a {}, so {} is the only weekday that comes 53 times.",
                first.long(),
                last.long(),
                days[0].weekday(),
                days[0].weekday()
            )
        } else {
            format!(
                "The year runs from {} to {}. It has a 29 February in it, so that is {length} days, or 52 weeks and two days. The extra days are a {} and a {}, so those two weekdays come 53 times.",
                first.long(),
                last.long(),
                days[0].weekday(),
                days[1].weekday()
            )
        };
        Ok(vec![Block::Paragraph(text)])
    }

    /// A row for each financial year from one to another: the weekdays that come 53 times in it, or the
    /// days that a fortnightly cycle has to pay on to have 27 paydays in it.
    fn long_years(&self, arguments: &[String], weekly: bool) -> Result<Vec<Block>, String> {
        if arguments.len() != 2 {
            return Err(String::from("it takes the first and the last financial year, written like 2026-27 2039-40"));
        }
        let (start, _) = match payday::financial_year(&arguments[0]) {
            Some(days) => days,
            None => return Err(format!("'{}' isn't a financial year like 2026-27", arguments[0])),
        };
        let (end, _) = match payday::financial_year(&arguments[1]) {
            Some(days) => days,
            None => return Err(format!("'{}' isn't a financial year like 2026-27", arguments[1])),
        };
        if end.is_before(&start) || end.year - start.year > 60 {
            return Err(String::from("the last year should be the first or a later one, at most 60 years on"));
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut year = start.year;
        while year <= end.year {
            let label = payday::financial_year_of(Date { year, month: 7, day: 1 });
            let extra = self.extra_days(&[label.clone()])?;
            let mut names: Vec<String> = Vec::new();
            for day in &extra {
                names.push(if weekly { String::from(day.weekday()) } else { day.full() });
            }
            let days = format!("{}", 364 + extra.len());
            rows.push(vec![label, days, names.join(if weekly { " and " } else { " or " })]);
            year += 1;
        }
        let last = if weekly { "53 weekly paydays if you pay on a" } else { "27 fortnightly paydays if one of your paydays is" };
        Ok(vec![markdown::table(strings(&["Financial year", "Days in the year", last]), rows)])
    }

    /// The months from one to another, each as its first and last days: `2027-01 2027-12`.
    fn months_argument(&self, arguments: &[String]) -> Result<Vec<(Date, Date)>, String> {
        if arguments.len() != 2 {
            return Err(String::from("it takes the first and the last month, written like 2027-01 2027-12"));
        }
        let first = match payday::month(&arguments[0]) {
            Some(month) => month,
            None => return Err(format!("'{}' isn't a month like 2027-01", arguments[0])),
        };
        let last = match payday::month(&arguments[1]) {
            Some(month) => month,
            None => return Err(format!("'{}' isn't a month like 2027-01", arguments[1])),
        };
        if last.0.is_before(&first.0) {
            return Err(String::from("the last month is before the first"));
        }
        let mut months: Vec<(Date, Date)> = Vec::new();
        let mut current = first;
        loop {
            months.push(current);
            if current.0 == last.0 {
                break;
            }
            if months.len() == 120 {
                return Err(String::from("that is more than ten years of months"));
            }
            let next = current.1.plus_days(1);
            current = (next, Date { year: next.year, month: next.month, day: date::days_in_month(next.year, next.month) });
        }
        Ok(months)
    }

    fn weekdays_by_month(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.len() != 1 {
            return Err(String::from("it takes one year, written like 2026-27 or 2027"));
        }
        let months = self.months_of_year(arguments)?;
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut all = 0;
        let mut working = 0;
        for (first, last) in &months {
            let days = last.ordinal() - first.ordinal() + 1;
            let weekdays = working_weekdays(*first, *last);
            rows.push(vec![first.month_and_year(), format!("{days}"), format!("{weekdays}")]);
            all += days;
            working += weekdays;
        }
        rows.push(vec![String::from("The whole year"), format!("{all}"), format!("{working}")]);
        Ok(vec![markdown::table(strings(&["Month", "Days", "Weekdays, Monday to Friday"]), rows)])
    }

    /// The months of a year in which a day of the month falls on one weekday. `day` 0 is the last day
    /// of each month. A month that is too short to have the day isn't counted.
    fn months_on(&self, months: &[(Date, Date)], day: u32, weekday: u32, with_years: bool) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (first, last) in months {
            let on = if day == 0 { *last } else { first.plus_days(day - 1) };
            if !last.is_before(&on) && on.weekday_index() == weekday {
                names.push(if with_years { first.month_and_year() } else { String::from(date::month_name(first.month)) });
            }
        }
        names
    }

    fn monthly_paydays(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.len() != 1 {
            return Err(String::from("it takes one year, written like 2026-27 or 2027"));
        }
        let months = self.months_of_year(arguments)?;
        // The months of a financial year are in two calendar years, so they keep their years.
        let with_years = months[0].0.month != 1;
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut day = 1;
        while day <= 32 {
            let (label, number) = if day == 32 { (String::from("Last day"), 0) } else { (ordinal(day), day) };
            let saturdays = self.months_on(&months, number, 5, with_years);
            let sundays = self.months_on(&months, number, 6, with_years);
            rows.push(vec![label, none_or(&saturdays), none_or(&sundays)]);
            day += 1;
        }
        Ok(vec![markdown::table(strings(&["Monthly payday", "Months when it is a Saturday", "Months when it is a Sunday"]), rows)])
    }

    fn weekend_months(&self, arguments: &[String]) -> Result<String, String> {
        if arguments.len() != 2 {
            return Err(String::from("it takes a year and a day of the month, like 2027 15, or 2027 last"));
        }
        let months = self.months_of_year(&arguments[..1])?;
        let day = if arguments[1] == "last" {
            0
        } else {
            match arguments[1].parse::<u32>() {
                Ok(day) if day >= 1 && day <= 31 => day,
                _ => return Err(format!("'{}' isn't a day of the month from 1 to 31, or 'last'", arguments[1])),
            }
        };
        let with_years = months[0].0.month != 1;
        let mut names: Vec<String> = Vec::new();
        for (first, last) in &months {
            let on = if day == 0 { *last } else { first.plus_days(day - 1) };
            if !last.is_before(&on) && on.weekday_index() >= 5 {
                names.push(if with_years { first.month_and_year() } else { String::from(date::month_name(first.month)) });
            }
        }
        if names.is_empty() {
            return Err(String::from("that day falls on no weekend in the year"));
        }
        Ok(words(&names))
    }

    fn five_months(&self, arguments: &[String]) -> Result<String, String> {
        if arguments.len() != 3 {
            return Err(String::from("it takes the first month, the last month and a weekday, like 2027-01 2027-12 friday"));
        }
        let months = self.months_argument(&arguments[..2])?;
        let weekday = match weekday_from(&arguments[2]) {
            Some(weekday) => weekday,
            None => return Err(format!("'{}' isn't a weekday like friday", arguments[2])),
        };
        // Within one calendar year the months need no year after them.
        let same_year = months[0].0.year == months[months.len() - 1].0.year;
        let mut names: Vec<String> = Vec::new();
        for (first, last) in &months {
            if payday::weekday_count(*first, *last, weekday) == 5 {
                names.push(if same_year { String::from(date::month_name(first.month)) } else { first.month_and_year() });
            }
        }
        if names.is_empty() {
            return Err(String::from("no month has five of that weekday"));
        }
        Ok(words(&names))
    }

    fn five_payday_months(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        let months = self.months_argument(arguments)?;
        let year = one_year(&months);
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut weekday = 0;
        while weekday < 7 {
            let mut names: Vec<String> = Vec::new();
            for (first, last) in &months {
                if payday::weekday_count(*first, *last, weekday) == 5 {
                    names.push(month_label(*first, year));
                }
            }
            rows.push(vec![String::from(date::weekday_name(weekday)), format!("{}", names.len()), names.join(", ")]);
            weekday += 1;
        }
        let which = match year {
            Some(year) => format!("Which months of {year}"),
            None => String::from("Which months"),
        };
        Ok(vec![markdown::table(vec![String::from("Payday"), String::from("Months with five paydays"), which], rows)])
    }

    /// The months in which the paydays given fall three times.
    fn months_with_three(&self, months: &[(Date, Date)], paydays: &[Date]) -> Vec<String> {
        let year = one_year(months);
        let mut names: Vec<String> = Vec::new();
        for (first, last) in months {
            let mut count = 0;
            for day in paydays {
                if !day.is_before(first) && !last.is_before(day) {
                    count += 1;
                }
            }
            if count == 3 {
                names.push(month_label(*first, year));
            }
        }
        names
    }

    fn three_months(&self, arguments: &[String]) -> Result<String, String> {
        if arguments.len() != 3 {
            return Err(String::from("it takes the first month, the last month and a payday, like 2027-01 2027-12 2027-01-05"));
        }
        let months = self.months_argument(&arguments[..2])?;
        let start = months[0].0;
        let payday = match Date::parse(&arguments[2]) {
            Some(day) if !day.is_before(&start) && day.is_before(&start.plus_days(14)) => day,
            _ => return Err(format!("'{}' should be one of the first fourteen days of {}", arguments[2], start.month_and_year())),
        };
        let names = self.months_with_three(&months, &payday::cycle(payday, 14, start, months[months.len() - 1].1));
        if names.is_empty() {
            return Err(String::from("no month has three paydays of that cycle"));
        }
        Ok(words(&names))
    }

    fn three_pay_months(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        let months = self.months_argument(arguments)?;
        let start = months[0].0;
        let end = months[months.len() - 1].1;
        if start.is_before(&epoch()) {
            return Err(format!("the months should start in {} or later", epoch().month_and_year()));
        }
        let year = one_year(&months);
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut weekday = 0;
        while weekday < 7 {
            // A fortnightly cycle keeps its days for ever, so the same two cycles serve every year. Each
            // is named here by its first payday of the months asked for, and the earlier one comes first.
            let one = payday::cycle(anchor(weekday, 1), 14, start, end);
            let two = payday::cycle(anchor(weekday, 2), 14, start, end);
            let one_is_first = match (one.first(), two.first()) {
                (Some(a), Some(b)) => a.is_before(b),
                _ => true,
            };
            let mut phase = 1;
            while phase <= 2 {
                let paydays = if (phase == 1) == one_is_first { &one } else { &two };
                let names = self.months_with_three(&months, paydays);
                let named = match paydays.first() {
                    Some(day) => day.full(),
                    None => String::from("none in these months"),
                };
                rows.push(vec![named, names.join(", ")]);
                phase += 1;
            }
            weekday += 1;
        }
        let header = match year {
            Some(year) => vec![format!("Your first payday of {year}"), format!("Months of {year} with three paydays")],
            None => vec![format!("Your first payday from {}", start.long()), String::from("Months with three paydays")],
        };
        Ok(vec![markdown::table(header, rows)])
    }

    /// The pages of a family: the word that stands for each page in a template, and the values it takes.
    pub fn family(&self, name: &str) -> Option<Result<(String, Vec<String>), String>> {
        if cfg!(test) && name == "sample" {
            return Some(Ok((String::from("SAMPLE"), strings(&["3", "40"]))));
        }
        if name == "weekday" {
            return Some(Ok((String::from("WEEKDAY"), strings(&WEEKDAY_SLUGS))));
        }
        // The financial years that the settings ask for pay-cycle counts of.
        if name == "pay-year" {
            return Some(Ok((String::from("YEAR"), self.pay_years.clone())));
        }
        if name != "month" && name != "year" {
            return None;
        }
        let range = match self.parts() {
            Ok((_, range, _)) => range,
            Err(why) => return Some(Err(why)),
        };
        let mut values: Vec<String> = Vec::new();
        if name == "month" {
            // Each month that the tables cover from its first day to its last.
            let mut year = range.first.year;
            let mut month = range.first.month;
            while year < range.last.year || (year == range.last.year && month <= range.last.month) {
                let first = Date { year, month, day: 1 };
                let last = Date { year, month, day: date::days_in_month(year, month) };
                if range.has(first) && range.has(last) {
                    values.push(format!("{year:04}-{month:02}"));
                }
                month += 1;
                if month == 13 {
                    month = 1;
                    year += 1;
                }
            }
            return Some(Ok((String::from("MONTH"), values)));
        }
        // Each financial year that the tables cover from 1 July to 30 June.
        let mut label = payday::financial_year_of(range.first);
        loop {
            let (first, last) = match payday::financial_year(&label) {
                Some(days) => days,
                None => break,
            };
            if range.has(first) && range.has(last) {
                values.push(label.clone());
            }
            if !last.is_before(&range.last) {
                break;
            }
            label = payday::financial_year_of(last.plus_days(1));
        }
        Some(Ok((String::from("YEAR"), values)))
    }

    fn weekday_count(&self, arguments: &[String]) -> Result<String, String> {
        if arguments.len() != 2 {
            return Err(String::from("it takes a year and a weekday, like 2026-27 wednesday"));
        }
        let (first, last) = self.year_argument(arguments)?;
        match weekday_from(&arguments[1]) {
            Some(weekday) => Ok(format!("{}", payday::weekday_count(first, last, weekday))),
            None => Err(format!("'{}' isn't a weekday in small letters, like wednesday", arguments[1])),
        }
    }

    /// The blocks for a paragraph that is only `{{name arguments}}`, or `None` if the name isn't a block's.
    pub fn blocks(&self, name: &str, arguments: &[String]) -> Option<Result<Vec<Block>, String>> {
        match name {
            // A row for each payday of a month: `{{due-month 2027-01}}`.
            "due-month" => Some(match self.month_days(arguments) {
                Ok((calendar, days)) => match payday::table_of(calendar, &days, true) {
                    Ok(table) => Ok(vec![table]),
                    Err(why) => Err(why),
                },
                Err(why) => Err(why),
            }),
            // The same paydays with the date 20 business days after each: `{{due-month-20 2027-01}}`.
            "due-month-20" => Some(match self.month_days(arguments) {
                Ok((calendar, days)) => match payday::extended_table_of(calendar, &days) {
                    Ok(table) => Ok(vec![table]),
                    Err(why) => Err(why),
                },
                Err(why) => Err(why),
            }),
            // What the public holidays do to a month's dates: `{{month-summary 2027-01}}`.
            "month-summary" => Some(match self.month_days(arguments) {
                Ok((calendar, days)) => match payday::summary(calendar, &days) {
                    Ok(text) => Ok(vec![Block::Paragraph(text)]),
                    Err(why) => Err(why),
                },
                Err(why) => Err(why),
            }),
            // What a row with two dates means, above the first of a month's tables that has such a row.
            // `{{two-dates 2027-01}}` goes above the usual dates and `{{two-dates 2027-01 20}}` above the
            // later ones, and each says nothing where it isn't needed. With no month it always says it.
            "two-dates" => Some(self.two_dates(arguments)),
            // The weekdays of a year that aren't business days, as far as the table of holidays goes:
            // `{{non-business-days 2027}}`, or a financial year.
            "non-business-days" => Some(self.non_business_days(arguments)),
            // How many paydays each weekly cycle has in a financial year: `{{weekly-counts 2026-27}}`.
            "weekly-counts" => Some(self.pay_counts(arguments, true)),
            // The same for each fortnightly cycle, by its first payday of the year.
            "fortnightly-counts" => Some(self.pay_counts(arguments, false)),
            // The weekdays that the counts for a month's paydays skip: `{{month-holidays 2027-01}}`.
            "month-holidays" => Some(self.month_holidays(arguments)),
            // Links to the months before and after: `{{month-nav 2027-01}}`.
            "month-nav" => Some(self.month_nav(arguments)),
            // The same for a financial year whose page is one of a family: `{{year-nav 2026-27 /paydays/monthly-}}`.
            "year-nav" => Some(self.year_nav(arguments)),
            // Every month that has a table, as links, a line for each year.
            "month-links" => Some(self.month_links(arguments)),
            // The same for the pages of each weekday and of monthly pay: `{{weekday-links /paydays/}}` says where
            // they are.
            "weekday-links" => Some(self.weekday_links(arguments)),
            // A row for each payday of a cycle in a financial year: `{{due-cycle thursday 0 2026-27}}` for
            // every Thursday, and 1 or 2 in place of 0 for one of the fortnightly cycles. Only the rows of the
            // weekly table have names, since each fortnightly payday is in that table too.
            "due-cycle" => Some(match self.cycle_days(arguments) {
                Ok((calendar, days)) => match payday::table_of(calendar, &days, arguments[1] == "0") {
                    Ok(table) => Ok(vec![table]),
                    Err(why) => Err(why),
                },
                Err(why) => Err(why),
            }),
            // Links to the first payday of each month in the weekly table, which is on the weekday's page in the
            // folder given: `{{cycle-months thursday 0 2026-27 /paydays/}}`.
            "cycle-months" => Some(self.cycle_months(arguments)),
            // A row for each monthly payday of a financial year: `{{due-monthly 2026-27 15}}`, or `last`.
            "due-monthly" => Some(match self.monthly_days(arguments) {
                Ok((calendar, days)) => match payday::table_of(calendar, &days, false) {
                    Ok(table) => Ok(vec![table]),
                    Err(why) => Err(why),
                },
                Err(why) => Err(why),
            }),
            // Links to the calendar files for monthly pay. It takes no arguments.
            "monthly-calendars" => Some(self.monthly_calendars(arguments)),
            // The files that have every payday of each financial year, a line for each year.
            "year-files" => Some(self.year_files(arguments)),
            // A paragraph on how long a financial year is and which weekdays come 53 times in it.
            "year-shape" => Some(self.year_shape(arguments)),
            // The count for one payday, day by day: `{{count-days 2026-07-09 20}}`.
            "count-days" => Some(self.count_days(arguments)),
            // Where both counts end for each weekday when no holiday falls in them. It takes no arguments.
            "count-by-weekday" => Some(if arguments.is_empty() {
                Ok(vec![payday::by_weekday()])
            } else {
                Err(String::from("it takes no arguments"))
            }),
            // A new employee's first paydays: the first one, how many days apart they are, and how many to
            // show, as in `{{first-paydays 2026-07-09 7 4}}`.
            "first-paydays" => Some(self.first_paydays(arguments)),
            // Links to the calendar files for a weekday's cycles: `{{cycle-calendars thursday}}`.
            "cycle-calendars" => Some(self.cycle_calendars(arguments)),
            // The weekdays that come 53 times in each financial year: `{{weekly-53-years 2026-27 2039-40}}`.
            "weekly-53-years" => Some(self.long_years(arguments, true)),
            // The days that a fortnightly cycle has to pay on to have 27 paydays in each financial year.
            "fortnightly-27-years" => Some(self.long_years(arguments, false)),
            // For each weekday, the months in which it comes five times: `{{five-payday-months 2027-01 2027-12}}`.
            "five-payday-months" => Some(self.five_payday_months(arguments)),
            // For each fortnightly cycle, the months with three of its paydays.
            "three-pay-months" => Some(self.three_pay_months(arguments)),
            // The days and the weekdays of each month of a year: `{{weekdays-by-month 2026-27}}`.
            "weekdays-by-month" => Some(self.weekdays_by_month(arguments)),
            // For each day of the month, the months of a year in which it falls on a Saturday or a Sunday.
            "monthly-paydays" => Some(self.monthly_paydays(arguments)),
            _ => None,
        }
    }

    fn two_dates(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.is_empty() {
            return Ok(vec![Block::Paragraph(payday::two_dates(true))]);
        }
        let later = arguments.len() == 2 && arguments[1] == "20";
        if arguments.len() != 1 && !later {
            return Err(String::from("it takes a month, and 20 for the table of later dates, like 2027-01 20"));
        }
        let (calendar, days) = self.month_days(&arguments[..1])?;
        let usual = payday::any_double(calendar, &days, payday::STANDARD)?;
        let needed = if later { !usual && payday::any_double(calendar, &days, payday::EXTENDED)? } else { usual };
        // The table of later dates has no column for the days that aren't settled, so nothing marks them there.
        Ok(if needed { vec![Block::Paragraph(payday::two_dates(!later))] } else { Vec::new() })
    }

    fn month_holidays(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        let (calendar, range, _) = self.parts()?;
        let (first, last) = self.month_argument(arguments)?;
        if !range.has(first) || !range.has(last) {
            return Err(format!("the tables don't cover every payday of {}", arguments[0]));
        }
        // A count starts on the day after payday, and the longer of the page's two counts ends last.
        let first = first.plus_days(1);
        let end = payday::due(calendar, last, payday::EXTENDED)?.latest;
        let mut items: Vec<String> = Vec::new();
        let mut expected = false;
        for (day, names, standing) in payday::holiday_days(calendar, first, end) {
            expected = expected || names.contains(", expected");
            if standing == Standing::Unlisted {
                // A day that looks like a holiday and is counted: the reader is told why.
                items.push(format!(
                    "**{}**: counted as a business day. {names} isn't in the Tax Office's table of public holidays, which covers this day.",
                    day.full()
                ));
            } else {
                items.push(format!("**{}**: {names}", day.full()));
            }
        }
        if items.is_empty() {
            return Ok(vec![Block::Paragraph(format!(
                "There are none: every Monday to Friday from {} to {} is a business day.",
                first.long(),
                end.long()
            ))]);
        }
        let mut out = vec![Block::List { ordered: false, items }];
        if expected {
            out.push(Block::Paragraph(format!(
                "Where a State or Territory is marked \"expected\", its own list doesn't have the day as it stands here. {}",
                if self.holidays_page.is_empty() { String::from("The table of holidays has each day's source.") } else { format!("[The table of holidays]({}) says why.", self.holidays_page) }
            )));
        }
        Ok(out)
    }

    fn month_nav(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        let (first, last) = self.month_argument(arguments)?;
        let months = match self.family("month") {
            Some(Ok((_, months))) => months,
            Some(Err(why)) => return Err(why),
            None => Vec::new(),
        };
        let before = first.minus_days(1);
        let after = last.plus_days(1);
        let mut parts: Vec<String> = Vec::new();
        for (label, day) in [("Earlier", before), ("Later", after)] {
            let slug = format!("{:04}-{:02}", day.year, day.month);
            let mut known = false;
            for month in &months {
                if month == &slug {
                    known = true;
                }
            }
            if known {
                parts.push(format!("{label}: [{} {}]({}{slug}/)", date::month_name(day.month), day.year, self.due_pages));
            }
        }
        if parts.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![Block::Paragraph(parts.join(" · "))])
    }

    fn year_nav(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.len() != 2 || !arguments[1].starts_with('/') {
            return Err(String::from("it takes a financial year and what stands before it in the page's address, like 2026-27 /paydays/monthly-"));
        }
        let (first, last) = match payday::financial_year(&arguments[0]) {
            Some(days) => days,
            None => return Err(format!("'{}' isn't a financial year like 2026-27", arguments[0])),
        };
        let years = match self.family("year") {
            Some(Ok((_, years))) => years,
            Some(Err(why)) => return Err(why),
            None => Vec::new(),
        };
        let mut parts: Vec<String> = Vec::new();
        for (words, day) in [("up to", first.minus_days(1)), ("from", last.plus_days(1))] {
            let other = payday::financial_year_of(day);
            let mut known = false;
            for year in &years {
                if year == &other {
                    known = true;
                }
            }
            if known {
                parts.push(format!("Paydays {words} {} are on [the page for {other}]({}{other}/).", day.long(), arguments[1]));
            }
        }
        if parts.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![Block::Paragraph(parts.join(" "))])
    }

    fn month_links(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if !arguments.is_empty() {
            return Err(String::from("it takes nothing"));
        }
        let months = match self.family("month") {
            Some(Ok((_, months))) => months,
            Some(Err(why)) => return Err(why),
            None => Vec::new(),
        };
        let mut items: Vec<String> = Vec::new();
        let mut links: Vec<String> = Vec::new();
        let mut i = 0;
        while i < months.len() {
            let year = &months[i][..4];
            if let Some((first, _)) = payday::month(&months[i]) {
                links.push(format!("[{}]({}{}/)", date::month_name(first.month), self.due_pages, months[i]));
            }
            if i + 1 == months.len() || &months[i + 1][..4] != year {
                items.push(format!("**{year}:** {}", links.join(" · ")));
                links.clear();
            }
            i += 1;
        }
        Ok(vec![Block::List { ordered: false, items }])
    }

    fn weekday_links(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.len() != 1 || !arguments[0].starts_with('/') || !arguments[0].ends_with('/') {
            return Err(String::from("it takes the folder that the weekdays' pages are in, like /paydays/"));
        }
        let years = match self.family("year") {
            Some(Ok((_, years))) => years,
            Some(Err(why)) => return Err(why),
            None => Vec::new(),
        };
        let mut items: Vec<String> = Vec::new();
        for year in &years {
            let mut links: Vec<String> = Vec::new();
            for weekday in 0..7 {
                links.push(format!("[{}]({}{}-{year}/)", date::weekday_name(weekday), arguments[0], WEEKDAY_SLUGS[weekday as usize]));
            }
            links.push(format!("[Monthly]({}monthly-{year}/)", arguments[0]));
            items.push(format!("**{year}:** {}", links.join(" · ")));
        }
        Ok(vec![Block::List { ordered: false, items }])
    }

    fn count_days(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.len() != 2 {
            return Err(String::from("it takes a payday and how many business days to count, like 2026-07-09 20"));
        }
        let (calendar, day) = self.payday_argument(&arguments[..1])?;
        let count = if arguments[1] == "7" {
            payday::STANDARD
        } else if arguments[1] == "20" {
            payday::EXTENDED
        } else {
            return Err(format!("'{}' should be 7 or 20, the two counts that the rule uses", arguments[1]));
        };
        Ok(vec![payday::working(calendar, day, count)?])
    }

    fn first_paydays(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.len() != 3 {
            return Err(String::from("it takes the first payday, the days between paydays and how many paydays, like 2026-07-09 7 4"));
        }
        let (calendar, first) = self.payday_argument(&arguments[..1])?;
        let every = match arguments[1].as_str() {
            "7" => 7,
            "14" => 14,
            _ => return Err(format!("'{}' should be 7 or 14 days between paydays", arguments[1])),
        };
        let count = match arguments[2].parse::<u32>() {
            Ok(count) if count >= 2 && count <= 6 => count,
            _ => return Err(format!("'{}' should be from 2 to 6 paydays", arguments[2])),
        };
        Ok(vec![payday::first_paydays_table(calendar, first, every, count)?])
    }

    fn cycle_calendars(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        self.parts()?;
        let weekday = match arguments.first().and_then(|text| weekday_from(text)) {
            Some(weekday) => weekday,
            None => return Err(String::from("it takes a weekday in small letters, like thursday")),
        };
        if arguments.len() != 1 {
            return Err(String::from("it takes one weekday"));
        }
        let name = date::weekday_name(weekday);
        let slug = WEEKDAY_SLUGS[weekday as usize];
        let mut items: Vec<String> = Vec::new();
        items.push(format!("[Paid every {name}](/calendars/weekly-{slug}.ics)"));
        let mut phase = 1;
        while phase <= 2 {
            let first = anchor(weekday, phase);
            items.push(format!("[Paid every second {name}, counting from {}](/calendars/fortnightly-{slug}-from-{}.ics)", first.long(), first.iso()));
            phase += 1;
        }
        Ok(vec![Block::List { ordered: false, items }])
    }

    fn cycle_months(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if arguments.len() != 4 || arguments[1] != "0" || !arguments[3].starts_with('/') || !arguments[3].ends_with('/') {
            return Err(String::from("it takes a weekday, 0 for its weekly cycle, a financial year and the folder of its page, like thursday 0 2026-27 /paydays/"));
        }
        let (_, days) = self.cycle_days(&arguments[..3])?;
        let page = format!("{}{}-{}/", arguments[3], arguments[0], arguments[2]);
        let mut links: Vec<String> = Vec::new();
        let mut i = 0;
        while i < days.len() {
            if i == 0 || days[i].month != days[i - 1].month {
                links.push(format!("[{}]({page}#{})", date::month_name(days[i].month), payday::row_name(days[i])));
            }
            i += 1;
        }
        Ok(vec![Block::Paragraph(format!("Go to {}.", links.join(" · ")))])
    }

    fn monthly_calendars(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        self.parts()?;
        if !arguments.is_empty() {
            return Err(String::from("it takes nothing"));
        }
        let mut items: Vec<String> = Vec::new();
        for (slug, _, words) in MONTHLY {
            items.push(format!("[Paid on {words}](/calendars/monthly-{slug}.ics)"));
        }
        Ok(vec![Block::List { ordered: false, items }])
    }

    fn year_files(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        if !arguments.is_empty() {
            return Err(String::from("it takes nothing"));
        }
        let years = match self.family("year") {
            Some(Ok((_, years))) => years,
            Some(Err(why)) => return Err(why),
            None => Vec::new(),
        };
        let mut items: Vec<String> = Vec::new();
        for year in &years {
            let file = format!("/data/payday-super-due-dates-{year}");
            items.push(format!("Every payday of {year}: [CSV]({file}.csv), [JSON]({file}.json)"));
        }
        Ok(vec![Block::List { ordered: false, items }])
    }

    fn month_days(&self, arguments: &[String]) -> Result<(&Calendar, Vec<Date>), String> {
        let (calendar, range, _) = self.parts()?;
        if arguments.len() != 1 {
            return Err(String::from("it takes one month, written like 2027-01"));
        }
        let (first, last) = match payday::month(&arguments[0]) {
            Some(days) => days,
            None => return Err(format!("'{}' isn't a month like 2027-01", arguments[0])),
        };
        Ok((calendar, payday::paydays_of(range, first, last)?))
    }

    fn non_business_days(&self, arguments: &[String]) -> Result<Vec<Block>, String> {
        let (calendar, _, _) = self.parts()?;
        if arguments.len() != 1 {
            return Err(String::from("it takes one year, written like 2026-27 or 2027"));
        }
        let (mut first, mut last) = self.year_argument(arguments)?;
        // The part of the year that the table of holidays covers. The page says where the table ends.
        if first.is_before(&calendar.first) {
            first = calendar.first;
        }
        if calendar.last.is_before(&last) {
            last = calendar.last;
        }
        if last.is_before(&first) {
            return Err(format!("the table of holidays covers no day of {}", arguments[0]));
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        for (day, names, standing) in payday::holiday_days(calendar, first, last) {
            let answer = match standing {
                Standing::Holiday => "No",
                Standing::Listed => "No: the Tax Office's table has the day",
                Standing::Unlisted => "Yes: the Tax Office's table covers the day and doesn't have it",
                _ => "Not settled",
            };
            rows.push(vec![day.short(), names, String::from(answer)]);
        }
        Ok(vec![markdown::table(strings(&["Weekday", "Public holiday", "A business day for Payday Super?"]), rows)])
    }

    /// The paydays of each cycle in a financial year. A weekly cycle is found by its weekday, and a
    /// fortnightly one by its first payday of the year, which is one of the year's first fourteen days.
    fn pay_counts(&self, arguments: &[String], weekly: bool) -> Result<Vec<Block>, String> {
        if arguments.len() != 1 {
            return Err(String::from("it takes one year, written like 2026-27 or 2027"));
        }
        let (first, last) = self.year_argument(arguments)?;
        let mut rows: Vec<Vec<String>> = Vec::new();
        if weekly {
            let mut weekday = 0;
            while weekday < 7 {
                let start = calendar::on_or_after(first, weekday);
                rows.push(vec![String::from(date::weekday_name(weekday)), start.long(), format!("{}", payday::weekday_count(first, last, weekday))]);
                weekday += 1;
            }
            return Ok(vec![markdown::table(strings(&["Payday", "First payday of the year", "Paydays in the year"]), rows)]);
        }
        let mut offset = 0;
        while offset < 14 {
            let start = first.plus_days(offset);
            rows.push(vec![start.full(), format!("{}", payday::cycle(start, 14, first, last).len())]);
            offset += 1;
        }
        Ok(vec![markdown::table(strings(&["First payday of the year", "Paydays in the year"]), rows)])
    }

    /// Every table of the site.
    pub fn datasets(&self) -> Result<Vec<Dataset>, String> {
        let mut all: Vec<Dataset> = Vec::new();
        if cfg!(test) && self.calendar.is_none() {
            all.push(Dataset {
                name: String::from("sample"),
                title: String::from("A sample table"),
                description: String::from("Two rows, for the generator's own tests."),
                header: strings(&["Size", "Amount"]),
                rows: vec![
                    vec![Cell::Decimal { value: 135, places: 1 }, Cell::Text(String::from("$5,022"))],
                    vec![Cell::Decimal { value: 100, places: 1 }, Cell::Text(String::from("$3,720"))],
                ],
            });
        }
        let (calendar, range, _) = match self.parts() {
            Ok(parts) => parts,
            Err(_) => return Ok(all),
        };
        // One table of due dates for each financial year that has paydays in the range.
        let mut year = payday::financial_year_of(range.first);
        loop {
            all.push(payday::dataset(calendar, range, &year)?);
            let (_, last) = match payday::financial_year(&year) {
                Some(days) => days,
                None => break,
            };
            if !last.is_before(&range.last) {
                break;
            }
            year = payday::financial_year_of(last.plus_days(1));
        }
        // The holidays as they were read, so that anyone can check them.
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        for holiday in &calendar.holidays {
            rows.push(vec![
                Cell::Text(holiday.date.iso()),
                Cell::Text(String::from(holiday.date.weekday())),
                Cell::Text(holiday.jurisdiction.clone()),
                Cell::Text(holiday.name.clone()),
                Cell::Text(String::from(calendar::scope_word(holiday.scope))),
                Cell::Text(String::from(calendar::basis_word(holiday.basis))),
                Cell::Text(String::from(calendar::status_word(holiday.status))),
                Cell::Text(holiday.source.clone()),
                Cell::Text(String::from(calendar::listing_word(holiday.listing))),
            ]);
        }
        all.push(Dataset {
            name: String::from("public-holidays"),
            title: String::from("Public holidays of every State and Territory"),
            description: format!(
                "Each public holiday from {} to {}, with whether it covers the whole State or Territory, why it is on its date, and the key of the government list that it was read from.",
                calendar.first.iso(),
                calendar.last.iso()
            ),
            header: strings(&["date", "weekday", "jurisdiction", "name", "scope", "basis", "status", "source", "ato_table"]),
            rows,
        });
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        for (day, names, settled) in payday::non_business_days(calendar, calendar.first, calendar.last) {
            rows.push(vec![Cell::Text(day.iso()), Cell::Text(String::from(day.weekday())), Cell::Text(names), Cell::Text(String::from(if settled { "no" } else { "not settled" }))]);
        }
        all.push(Dataset {
            name: String::from("non-business-days"),
            title: String::from("Weekdays that are not business days for Payday Super"),
            description: format!(
                "Each Monday to Friday from {} to {} that is a public holiday for the whole of at least one State or Territory, and so is not a business day for any employer. The last column says 'no' for those, and 'not settled' for the few days that may or may not be one.",
                calendar.first.iso(),
                calendar.last.iso()
            ),
            header: strings(&["date", "weekday", "holidays", "business_day"]),
            rows,
        });
        Ok(all)
    }

    /// Other files that the site offers, each with its path from the site's root and what it is called: a
    /// calendar file of due dates for each weekly and fortnightly cycle and for each kind of monthly pay, and
    /// one of the days that no count has.
    pub fn files(&self, site: &Site) -> Result<Vec<Extra>, String> {
        let mut out: Vec<Extra> = Vec::new();
        let (calendar, range, checked) = match self.parts() {
            Ok(parts) => parts,
            Err(_) => return Ok(out),
        };
        let host = match site.canonical_base.split_once("://") {
            Some((_, rest)) => match rest.split_once('/') {
                Some((host, _)) => String::from(host),
                None => String::from(rest),
            },
            None => site.canonical_base.clone(),
        };
        let pages = format!("{}{}", site.canonical_base, self.due_pages);
        let mut weekday = 0;
        while weekday < 7 {
            let name = date::weekday_name(weekday);
            let slug = WEEKDAY_SLUGS[weekday as usize];
            let start = anchor(weekday, 1);
            let weekly = payday::cycle(start, 7, range.first, range.last);
            let title = format!("Super due dates: paid weekly on {name}s");
            out.push(Extra {
                path: format!("calendars/weekly-{slug}.ics"),
                title: title.clone(),
                text: payday::feed(
                    calendar,
                    &site.name,
                    &host,
                    &title,
                    &format!("The day by which super has to be in each employee's fund, for a payday every {name}. From {}.", site.canonical_base),
                    checked,
                    &weekly,
                    weekly[weekly.len() - 1].plus_days(7),
                    &pages,
                )?,
            });
            let mut phase = 1;
            while phase <= 2 {
                let anchor = anchor(weekday, phase);
                let paydays = payday::cycle(anchor, 14, range.first, range.last);
                if !paydays.is_empty() {
                    let title = format!("Super due dates: paid fortnightly on {name}s from {}", anchor.long());
                    out.push(Extra {
                        path: format!("calendars/fortnightly-{slug}-from-{}.ics", anchor.iso()),
                        title: title.clone(),
                        text: payday::feed(
                            calendar,
                            &site.name,
                            &host,
                            &title,
                            &format!("The day by which super has to be in each employee's fund, for a payday every second {name} counting from {}. From {}.", anchor.long(), site.canonical_base),
                            checked,
                            &paydays,
                            paydays[paydays.len() - 1].plus_days(14),
                            &pages,
                        )?,
                    });
                }
                phase += 1;
            }
            weekday += 1;
        }
        for (slug, day, words) in MONTHLY {
            let paydays = payday::monthly(day, range.first, range.last);
            // The first payday that the tables don't reach is at most two months on.
            let after = payday::monthly(day, range.last.plus_days(1), range.last.plus_days(62));
            let title = format!("Super due dates: paid on {words}");
            out.push(Extra {
                path: format!("calendars/monthly-{slug}.ics"),
                title: title.clone(),
                text: payday::feed(
                    calendar,
                    &site.name,
                    &host,
                    &title,
                    &format!("The day by which super has to be in each employee's fund, for a payday on {words}. From {}.", site.canonical_base),
                    checked,
                    &paydays,
                    after[0],
                    &pages,
                )?,
            });
        }
        // The weekdays that no count includes, as a calendar to lay over one's own.
        let mut events: Vec<ical::Event> = Vec::new();
        for (day, names, standing) in payday::holiday_days(calendar, calendar.first, calendar.last) {
            // A day that is counted has no event: the calendar is of the days that aren't.
            if standing == Standing::Unlisted {
                continue;
            }
            let (summary, description) = match standing {
                Standing::Holiday => (
                    format!("Not a business day for super: {names}"),
                    String::from("A public holiday for the whole of a State or Territory. A count of business days for Payday Super skips today for every employer in Australia."),
                ),
                Standing::Listed => (
                    format!("Not a business day for super: {names}"),
                    String::from("The Tax Office's table of public holidays has today. A count of business days for Payday Super skips it for every employer in Australia."),
                ),
                _ => (
                    format!("May not be a business day for super: {names}"),
                    String::from("It isn't settled whether this holiday takes today out of a count of business days. A count that treats today as a business day ends no later than one that doesn't."),
                ),
            };
            events.push(ical::Event { uid: format!("not-a-business-day-{}@{host}", day.iso()), date: day, summary, description, url: String::new() });
        }
        let title = "Days that are not business days for Payday Super";
        out.push(Extra {
            path: String::from("calendars/non-business-days.ics"),
            title: String::from(title),
            text: ical::calendar(
                &site.name,
                title,
                &format!(
                    "Each Monday to Friday from {} to {} that is a public holiday for the whole of a State or Territory, or may be one. From {}.",
                    calendar.first.long(),
                    calendar.last.long(),
                    site.canonical_base
                ),
                checked,
                &events,
            ),
        });
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: &str = "holidays: data/public-holidays.csv\nholidays_first: 2026-07-01\nholidays_last: 2028-01-31\n\
paydays_first: 2026-07-01\npaydays_last: 2027-11-30\ndue_pages: /due-dates/\npay_years: 2026-27, 2027-28\n";

    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    /// A record in which every list was read on one day, or none was.
    fn record(read: Option<&str>) -> Manifest {
        let mut text = String::from("key,publisher,title,address,document,read,again,sha256,covers\n");
        for place in ["act", "nsw", "nt", "qld", "sa", "tas", "vic", "wa"] {
            match read {
                Some(day) => text.push_str(&format!("{place}-holidays,A Government,Public holidays,https://example.org/{place},,{day},2027-03-31,{HASH},\n")),
                None => text.push_str(&format!("{place}-holidays,A Government,Public holidays,https://example.org/{place},,,,,\n")),
            }
        }
        Manifest::parse(&text).unwrap()
    }

    fn kernel() -> Kernel {
        let mut kernel = Kernel::parse(SETTINGS, include_str!("fixtures/holidays.csv")).unwrap();
        assert!(kernel.read_sources(&record(Some("2026-12-23"))).is_empty());
        kernel
    }

    /// The fixture, with what the Tax Office's table has for the weekday holidays of December 2026: one
    /// word for the two evenings and one for the other days.
    fn december(evening: &str, other: &str) -> String {
        let mut text = String::new();
        for line in include_str!("fixtures/holidays.csv").lines() {
            let mark = if line.starts_with("2026-12-24,") || line.starts_with("2026-12-31,") {
                evening
            } else if line.starts_with("2026-12-25,") || line.starts_with("2026-12-28,") {
                other
            } else {
                ""
            };
            // Every line of the fixture ends with its empty last field.
            text.push_str(line);
            text.push_str(mark);
            text.push('\n');
        }
        text
    }

    #[test]
    fn the_tax_offices_table_settles_a_day() {
        let table = include_str!("fixtures/holidays.csv");
        // With no such table read, a count past the evening of 24 December has two dates.
        let open = kernel();
        assert!(open.value("due", &strings(&["2026-12-15"])).unwrap().unwrap_err().contains("isn't settled (2026-12-24 or 2026-12-29)"));
        let mut said = Kernel::parse(&format!("{SETTINGS}ato_table: none\n"), table).unwrap();
        assert!(said.read_sources(&record(Some("2026-12-23"))).is_empty());
        assert_eq!(said.value("due-latest", &strings(&["2026-12-15"])).unwrap().unwrap(), "Tuesday 29 December 2026");
        // The example of a month is a payday with one due date. In December 2026 every count from the
        // 15th on passes one of the two evenings, so the example is from the start of the month.
        assert_eq!(open.value("example-payday", &strings(&["2026-12"])).unwrap().unwrap(), "Tuesday 1 December 2026");
        assert_eq!(open.value("example-due", &strings(&["2026-12"])).unwrap().unwrap(), "Thursday 10 December 2026");
        // A table that has been read, and that covers the month without the evenings, settles each as a
        // business day. Then the count has one date.
        let text = format!("{SETTINGS}ato_table: 2026-12-01 2026-12-31 nsw-holidays act-holidays\n");
        let marked = december("unlisted", "listed");
        let mut settled = Kernel::parse(&text, &marked).unwrap();
        assert!(settled.read_sources(&record(Some("2026-12-23"))).is_empty());
        assert_eq!(settled.value("due", &strings(&["2026-12-15"])).unwrap().unwrap(), "Thursday 24 December 2026");
        // Then December's example is from the 15th on again, but not the 15th itself, whose due date is
        // the day of the evening holiday.
        assert_eq!(settled.value("example-payday", &strings(&["2026-12"])).unwrap().unwrap(), "Wednesday 16 December 2026");
        assert_eq!(settled.value("example-due", &strings(&["2026-12"])).unwrap().unwrap(), "Tuesday 29 December 2026");
        // A table that has the evening of the 24th takes the day out of every count.
        let mut listed = Kernel::parse(&text, &december("listed", "listed")).unwrap();
        assert!(listed.read_sources(&record(Some("2026-12-23"))).is_empty());
        assert_eq!(listed.value("due", &strings(&["2026-12-15"])).unwrap().unwrap(), "Tuesday 29 December 2026");
        // Inside the days that the table covers, every row has to say what the table has, and outside
        // them none may.
        match Kernel::parse(&text, table) {
            Ok(_) => panic!("a row with no word of the table was accepted"),
            Err(why) => assert!(why.contains("so the last field should say whether that table has the day"), "{why}"),
        }
        match Kernel::parse(&format!("{SETTINGS}ato_table: none\n"), &marked) {
            Ok(_) => panic!("a row that speaks of a table that isn't read was accepted"),
            Err(why) => assert!(why.contains("and it should be empty"), "{why}"),
        }
        // A table that hasn't been read settles nothing, and nor does one that the record lacks.
        let mut unread = Kernel::parse(&text, &marked).unwrap();
        let problems = unread.read_sources(&record(None));
        let mut told = false;
        for problem in &problems {
            if problem.contains("ato_table names 'nsw-holidays', which hasn't been read") {
                told = true;
            }
        }
        assert!(told, "{problems:?}");
        assert!(!unread.holidays_are_read());
        let mut unknown = Kernel::parse(&format!("{SETTINGS}ato_table: 2026-12-01 2026-12-31 some-table act-holidays\n"), &marked).unwrap();
        let problems = unknown.read_sources(&record(Some("2026-12-23")));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("ato_table names 'some-table', which the record of sources lacks"), "{}", problems[0]);
        for bad in ["open", "2026-12-01 2026-12-31", "2026-12-01 2026-12-31 one-key", "2026-12-01 soon nsw-holidays act-holidays", "2026-12-01 2026-12-31 NSW Holidays"] {
            match Kernel::parse(&format!("{SETTINGS}ato_table: {bad}\n"), table) {
                Ok(_) => panic!("'{bad}' was accepted"),
                Err(why) => assert!(why.contains("ato_table should be 'none', or the first and last days"), "{bad}: {why}"),
            }
        }
        match Kernel::parse(&format!("{SETTINGS}ato_table: 2026-12-31 2026-12-01 nsw-holidays act-holidays\n"), &marked) {
            Ok(_) => panic!("a table that ends before it starts was accepted"),
            Err(why) => assert!(why.contains("the last day that the Tax Office's table covers is before the first"), "{why}"),
        }
    }

    #[test]
    fn the_table_follows_the_record_of_sources() {
        let table = include_str!("fixtures/holidays.csv");
        // Rows that say they were confirmed, with lists that nobody has read.
        let mut unread = Kernel::parse(SETTINGS, table).unwrap();
        assert!(!unread.holidays_are_read());
        let problems = unread.read_sources(&record(None));
        assert_eq!(problems.len(), 8);
        assert!(problems[0].contains("rows that cite 'nt-holidays' are marked as confirmed or expected, but it hasn't been read"), "{}", problems[0]);
        assert!(!unread.holidays_are_read());
        // The same rows as drafts are what the table should say until then.
        let drafted_table = table.replace(",confirmed,", ",drafted,");
        let mut drafted = Kernel::parse(SETTINGS, &drafted_table).unwrap();
        assert!(drafted.read_sources(&record(None)).is_empty());
        assert!(!drafted.holidays_are_read());
        assert_eq!(drafted.value("holidays-checked", &[]).unwrap().unwrap(), "a day yet to come");
        // A draft still gives dates, for a preview.
        assert_eq!(drafted.value("due", &strings(&["2026-07-06"])).unwrap().unwrap(), "Wednesday 15 July 2026");
        // Once the lists are read, a row can't stay a draft.
        let problems = drafted.read_sources(&record(Some("2026-12-23")));
        assert_eq!(problems.len(), 8);
        assert!(problems[0].contains("are still marked as drafted, though it was read on 2026-12-23"), "{}", problems[0]);
        // A list that the record lacks.
        let mut lacking = Kernel::parse(SETTINGS, table).unwrap();
        assert!(lacking.read_sources(&Manifest::empty())[0].contains("which the record of sources lacks"));
        // With every list read, the tables can be published.
        let read = kernel();
        assert!(read.holidays_are_read());
        assert_eq!(read.holiday_sources().len(), 8);
        assert!(Kernel::empty().holidays_are_read());
        assert!(Kernel::needs_holidays("due-month") && Kernel::needs_holidays("gap") && !Kernel::needs_holidays("weekly-counts"));
        assert!(Kernel::table_needs_holidays("payday-super-due-dates-2026-27") && !Kernel::table_needs_holidays("pay-days-2026-27"));
    }

    fn value(name: &str, arguments: &[&str]) -> Result<String, String> {
        kernel().value(name, &strings(arguments)).unwrap()
    }

    #[test]
    fn values_for_sentences() {
        assert_eq!(value("due", &["2027-01-15"]).unwrap(), "Wednesday 27 January 2027");
        assert_eq!(value("due20", &["2027-01-15"]).unwrap(), "Monday 15 February 2027");
        assert_eq!(value("month-name", &["2027-01"]).unwrap(), "January 2027");
        assert_eq!(value("month-number", &["2027-01"]).unwrap(), "202701");
        assert_eq!(value("weekday-number", &["monday"]).unwrap(), "1");
        assert_eq!(value("month-year", &["2027-01"]).unwrap(), "2026-27");
        assert_eq!(value("month-year", &["2027-07"]).unwrap(), "2027-28");
        // The 15th of August 2026 is a Saturday, so the example is the Monday after it.
        assert_eq!(value("example-payday", &["2026-08"]).unwrap(), "Monday 17 August 2026");
        assert_eq!(value("example-due", &["2026-08"]).unwrap(), "Wednesday 26 August 2026");
        assert_eq!(value("example-payday", &["2027-01"]).unwrap(), "Friday 15 January 2027");
        assert_eq!(value("example-due", &["2027-01"]).unwrap(), "Wednesday 27 January 2027");
        // Which paydays of a month a holiday gives a later date, or nothing at all.
        assert_eq!(
            value("month-later", &["2026-12"]).unwrap(),
            " Public holidays make the date later for the paydays of 16 to 31 December. The paydays of 15 to 30 December have a second date in brackets, and the first is the one to go by."
        );
        assert_eq!(value("month-later", &["2027-02"]).unwrap(), " Public holidays make the date later for the paydays of 18 to 28 February.");
        assert_eq!(value("weekday-name", &["thursday"]).unwrap(), "Thursday");
        assert_eq!(value("cycle-anchor", &["thursday", "1"]).unwrap(), "Thursday 2 July 2026");
        assert_eq!(value("cycle-anchor", &["thursday", "2"]).unwrap(), "Thursday 9 July 2026");
        assert_eq!(value("cycle-anchor", &["wednesday", "1"]).unwrap(), "Wednesday 1 July 2026");
        // The year has 53 Wednesdays, so one fortnightly cycle has 27 paydays in it.
        assert_eq!(value("cycle-count", &["wednesday", "0", "2026-27"]).unwrap(), "53");
        assert_eq!(value("cycle-count", &["wednesday", "1", "2026-27"]).unwrap(), "27");
        assert_eq!(value("cycle-count", &["wednesday", "2", "2026-27"]).unwrap(), "26");
        assert_eq!(value("cycle-count", &["thursday", "0", "2026-27"]).unwrap(), "52");
        assert_eq!(value("cycle-first", &["thursday", "2", "2026-27"]).unwrap(), "Thursday 9 July 2026");
        assert_eq!(value("cycle-first-due", &["thursday", "2", "2026-27"]).unwrap(), "Monday 20 July 2026");
        assert_eq!(value("holidays-checked-iso", &[]).unwrap(), "2026-12-23");
        // Seven business days always pass a weekend, so the due date is never under 9 days away.
        assert_eq!(value("gap", &["fewest"]).unwrap(), "9");
        // The longest wait is over Christmas, on the reading that takes the evening holidays of 24 and 31
        // December out of the count: from Thursday 17 December 2026 to Monday 4 January 2027.
        assert_eq!(value("gap", &["most"]).unwrap(), "18");
        assert_eq!(value("gap", &["longest-payday"]).unwrap(), "Thursday 17 December 2026");
        assert!(value("gap", &["middle"]).is_err());
        // More of the Tax Office's examples: a payday on Thursday 10 December 2026 is due on Monday 21
        // December 2026.
        assert_eq!(value("due", &["2026-12-10"]).unwrap(), "Monday 21 December 2026");
        assert_eq!(value("long-weekdays", &["2026-27"]).unwrap(), "a Wednesday");
        assert_eq!(value("long-weekdays", &["2027-28"]).unwrap(), "a Thursday or a Friday");
        assert_eq!(value("long-fortnights", &["2026-27"]).unwrap(), "Wednesday 1 July 2026");
        assert_eq!(value("long-fortnights", &["2027-28"]).unwrap(), "Thursday 1 July 2027 or Friday 2 July 2027");
        assert_eq!(value("year-first", &["2026-27"]).unwrap(), "1 July 2026");
        assert_eq!(value("year-last", &["2026-27"]).unwrap(), "30 June 2027");
        assert!(value("cycle-count", &["thursday", "3", "2026-27"]).is_err());
        assert!(value("cycle-count", &["thursday", "0", "2027-28"]).unwrap_err().contains("don't cover every payday"));
        assert!(value("month-name", &["2027-13"]).is_err());
        assert!(value("weekday-name", &["Thursday"]).is_err());
        assert!(kernel().value("pages", &[]).is_none());
    }

    #[test]
    fn families_of_pages() {
        let kernel = kernel();
        let (token, months) = kernel.family("month").unwrap().unwrap();
        assert_eq!(token, "MONTH");
        assert_eq!(months.len(), 17);
        assert_eq!(months[0], "2026-07");
        assert_eq!(months[16], "2027-11");
        let (token, years) = kernel.family("year").unwrap().unwrap();
        assert_eq!(token, "YEAR");
        assert_eq!(years, strings(&["2026-27"]));
        assert_eq!(kernel.family("weekday").unwrap().unwrap().1.len(), 7);
        assert_eq!(kernel.family("pay-year").unwrap().unwrap(), (String::from("YEAR"), strings(&["2026-27", "2027-28"])));
        assert!(Kernel::parse(&SETTINGS.replace("2027-28", "2027-29"), include_str!("fixtures/holidays.csv")).is_err());
        assert!(kernel.family("fortnight").is_none());
        assert!(Kernel::empty().family("month").unwrap().is_err());
    }

    #[test]
    fn blocks_for_pages() {
        let kernel = kernel();
        let month = kernel.blocks("due-month", &strings(&["2027-01"])).unwrap().unwrap();
        match &month[0] {
            Block::Table { header: _, rows, ids: _ } => {
                assert_eq!(rows.len(), 31);
                assert_eq!(rows[14][0], "Fri 15 Jan 2027");
                assert_eq!(rows[14][1], "Wed 27 Jan 2027");
            }
            _ => panic!("not a table"),
        }
        let holidays = kernel.blocks("month-holidays", &strings(&["2027-01"])).unwrap().unwrap();
        match &holidays[0] {
            // No count for a payday of January skips the 1st, since each starts on the day after payday.
            Block::List { ordered: _, items } => assert_eq!(items, &strings(&["**Tuesday 26 January 2027**: Australia Day"])),
            _ => panic!("not a list"),
        }
        // The counts of 20 business days from the last paydays of March 2027 pass a Monday late in April.
        match &kernel.blocks("month-holidays", &strings(&["2027-03"])).unwrap().unwrap()[0] {
            Block::List { ordered: _, items } => {
                assert!(items[0].starts_with("**Monday 8 March 2027**"), "{}", items[0]);
                assert!(items[items.len() - 1].starts_with("**Monday 26 April 2027**"), "{}", items[items.len() - 1]);
            }
            _ => panic!("not a list"),
        }
        // What two dates in a row mean is said only for a month that has such a row.
        assert_eq!(kernel.blocks("two-dates", &strings(&["2026-12"])).unwrap().unwrap(), vec![Block::Paragraph(payday::two_dates(true))]);
        assert!(kernel.blocks("two-dates", &strings(&["2027-02"])).unwrap().unwrap().is_empty());
        assert!(kernel.blocks("two-dates", &strings(&["2027-02", "20"])).unwrap().unwrap().is_empty());
        // It is said once: above the usual dates if a row there has two, or else above the later ones.
        assert!(kernel.blocks("two-dates", &strings(&["2026-12", "20"])).unwrap().unwrap().is_empty());
        assert!(kernel.blocks("two-dates", &strings(&["2027-08"])).unwrap().unwrap().is_empty());
        assert_eq!(kernel.blocks("two-dates", &strings(&["2027-08", "20"])).unwrap().unwrap(), vec![Block::Paragraph(payday::two_dates(false))]);
        assert!(kernel.blocks("two-dates", &strings(&["2026-12", "7"])).unwrap().is_err());
        assert_eq!(kernel.blocks("two-dates", &[]).unwrap().unwrap().len(), 1);
        assert!(kernel.blocks("two-dates", &strings(&["2027"])).unwrap().is_err());
        // The counts for the last paydays of July 2027 run into August, past a holiday there.
        let july = kernel.blocks("month-holidays", &strings(&["2027-07"])).unwrap().unwrap();
        assert_eq!(july[0], Block::List { ordered: false, items: strings(&["**Monday 2 August 2027**: Picnic Day (NT)"]) });
        let nav = kernel.blocks("month-nav", &strings(&["2027-01"])).unwrap().unwrap();
        assert_eq!(nav[0], Block::Paragraph(String::from("Earlier: [December 2026](/due-dates/2026-12/) · Later: [February 2027](/due-dates/2027-02/)")));
        let first = kernel.blocks("month-nav", &strings(&["2026-07"])).unwrap().unwrap();
        assert_eq!(first[0], Block::Paragraph(String::from("Later: [August 2026](/due-dates/2026-08/)")));
        let last = kernel.blocks("month-nav", &strings(&["2027-11"])).unwrap().unwrap();
        assert_eq!(last[0], Block::Paragraph(String::from("Earlier: [October 2027](/due-dates/2027-10/)")));

        // The years beside a year that have pages, each in a sentence. The settings of this test have one year.
        assert!(kernel.blocks("year-nav", &strings(&["2026-27", "/paydays/monthly-"])).unwrap().unwrap().is_empty());
        assert_eq!(
            kernel.blocks("year-nav", &strings(&["2027-28", "/paydays/monthly-"])).unwrap().unwrap(),
            vec![Block::Paragraph(String::from("Paydays up to 30 June 2027 are on [the page for 2026-27](/paydays/monthly-2026-27/)."))]
        );
        assert_eq!(
            kernel.blocks("year-nav", &strings(&["2025-26", "/paydays/monthly-"])).unwrap().unwrap(),
            vec![Block::Paragraph(String::from("Paydays from 1 July 2026 are on [the page for 2026-27](/paydays/monthly-2026-27/)."))]
        );
        assert!(kernel.blocks("year-nav", &strings(&["2027", "/paydays/monthly-"])).unwrap().is_err());
        assert!(kernel.blocks("year-nav", &strings(&["2026-27"])).unwrap().is_err());

        // The months and the weekdays that have a page, as links.
        match &kernel.blocks("month-links", &[]).unwrap().unwrap()[0] {
            Block::List { ordered: _, items } => {
                assert_eq!(items.len(), 2);
                assert!(items[0].starts_with("**2026:** [July](/due-dates/2026-07/) · [August](/due-dates/2026-08/)"), "{}", items[0]);
                assert!(items[1].starts_with("**2027:** [January](/due-dates/2027-01/) ") && items[1].ends_with(" · [November](/due-dates/2027-11/)"), "{}", items[1]);
            }
            _ => panic!("not a list"),
        }
        match &kernel.blocks("weekday-links", &strings(&["/paydays/"])).unwrap().unwrap()[0] {
            Block::List { ordered: _, items } => {
                assert_eq!(items.len(), 1);
                assert!(items[0].starts_with("**2026-27:** [Monday](/paydays/monday-2026-27/) · ") && items[0].ends_with(" · [Sunday](/paydays/sunday-2026-27/) · [Monthly](/paydays/monthly-2026-27/)"), "{}", items[0]);
            }
            _ => panic!("not a list"),
        }
        assert!(kernel.blocks("month-links", &strings(&["2027"])).unwrap().is_err());
        assert!(kernel.blocks("weekday-links", &strings(&["paydays"])).unwrap().is_err());
        let weekly = kernel.blocks("due-cycle", &strings(&["thursday", "0", "2026-27"])).unwrap().unwrap();
        match &weekly[0] {
            Block::Table { header, rows, ids: _ } => {
                assert_eq!(header.len(), 3);
                assert_eq!(rows.len(), 52);
                assert_eq!(rows[0][0], "Thu 2 Jul 2026");
                assert_eq!(rows[0][1], "Mon 13 Jul 2026");
                assert_eq!(rows[51][0], "Thu 24 Jun 2027");
            }
            _ => panic!("not a table"),
        }
        let second = kernel.blocks("due-cycle", &strings(&["thursday", "2", "2026-27"])).unwrap().unwrap();
        match &second[0] {
            Block::Table { header: _, rows, ids: _ } => {
                assert_eq!(rows.len(), 26);
                assert_eq!(rows[0][0], "Thu 9 Jul 2026");
            }
            _ => panic!("not a table"),
        }
        // Each row of the weekly table has a name, and a line of links leads to the first of each month.
        match (&weekly[0], &second[0]) {
            (Block::Table { header: _, rows: _, ids }, Block::Table { header: _, rows: _, ids: none }) => {
                assert_eq!((ids.len(), none.len()), (52, 0));
                assert_eq!(ids[5], "payday-2026-08-06");
            }
            _ => panic!("not tables"),
        }
        match &kernel.blocks("cycle-months", &strings(&["thursday", "0", "2026-27", "/paydays/"])).unwrap().unwrap()[0] {
            Block::Paragraph(text) => {
                assert!(text.starts_with("Go to [July](/paydays/thursday-2026-27/#payday-2026-07-02) · [August](/paydays/thursday-2026-27/#payday-2026-08-06) · "), "{text}");
                assert!(text.ends_with(" · [June](/paydays/thursday-2026-27/#payday-2027-06-03)."), "{text}");
            }
            _ => panic!("not a paragraph"),
        }
        assert!(kernel.blocks("cycle-months", &strings(&["thursday", "1", "2026-27", "/paydays/"])).unwrap().is_err());
        assert!(kernel.blocks("cycle-months", &strings(&["thursday", "0", "2026-27"])).unwrap().is_err());
        // Monthly pay, on a day that every month has or on the last day of each.
        match &kernel.blocks("due-monthly", &strings(&["2026-27", "15"])).unwrap().unwrap()[0] {
            Block::Table { header, rows, ids } => {
                assert_eq!((header.len(), rows.len(), ids.len()), (3, 12, 0));
                assert_eq!((rows[0][0].as_str(), rows[0][1].as_str()), ("Wed 15 Jul 2026", "Fri 24 Jul 2026"));
                assert_eq!((rows[5][0].as_str(), rows[5][1].as_str()), ("Tue 15 Dec 2026", "Thu 24 Dec 2026 (maybe Tue 29 Dec 2026)"));
            }
            _ => panic!("not a table"),
        }
        match &kernel.blocks("due-monthly", &strings(&["2026-27", "last"])).unwrap().unwrap()[0] {
            Block::Table { header: _, rows, ids: _ } => {
                assert_eq!((rows[0][0].as_str(), rows[0][1].as_str()), ("Fri 31 Jul 2026", "Wed 12 Aug 2026"));
                assert_eq!((rows[7][0].as_str(), rows[11][0].as_str()), ("Sun 28 Feb 2027", "Wed 30 Jun 2027"));
            }
            _ => panic!("not a table"),
        }
        for wrong in [["2026-27", "31"], ["2026-27", "0"], ["2026-27", "end"], ["2027", "15"], ["2031-32", "15"]] {
            assert!(kernel.blocks("due-monthly", &strings(&wrong)).unwrap().is_err(), "{wrong:?}");
        }
        assert_eq!(value("monthly-first", &["2026-27", "last"]).unwrap(), "Friday 31 July 2026");
        assert_eq!(value("monthly-first-due", &["2026-27", "last"]).unwrap(), "Wednesday 12 August 2026");
        match &kernel.blocks("monthly-calendars", &[]).unwrap().unwrap()[0] {
            Block::List { ordered: _, items } => assert_eq!(
                items,
                &strings(&["[Paid on the 15th of each month](/calendars/monthly-15th.ics)", "[Paid on the last day of each month](/calendars/monthly-last-day.ics)"])
            ),
            _ => panic!("not a list"),
        }
        match &kernel.blocks("year-files", &[]).unwrap().unwrap()[0] {
            Block::List { ordered: _, items } => {
                assert_eq!(items, &strings(&["Every payday of 2026-27: [CSV](/data/payday-super-due-dates-2026-27.csv), [JSON](/data/payday-super-due-dates-2026-27.json)"]));
            }
            _ => panic!("not a list"),
        }
        let calendars = kernel.blocks("cycle-calendars", &strings(&["thursday"])).unwrap().unwrap();
        match &calendars[0] {
            Block::List { ordered: _, items } => {
                assert_eq!(items[0], "[Paid every Thursday](/calendars/weekly-thursday.ics)");
                assert_eq!(items[2], "[Paid every second Thursday, counting from 9 July 2026](/calendars/fortnightly-thursday-from-2026-07-09.ics)");
            }
            _ => panic!("not a list"),
        }
        // The Tax Office's own example: a new employee first paid on Thursday 9 July 2026 has a first
        // contribution due on Friday 7 August 2026, a day later than it would be because Picnic Day in the
        // Northern Territory isn't a business day for anyone.
        let example = kernel.blocks("count-days", &strings(&["2026-07-09", "20"])).unwrap().unwrap();
        match &example[0] {
            Block::Table { header: _, rows, ids: _ } => {
                assert_eq!(rows.len(), 30);
                assert_eq!(rows[25], strings(&["Mon 3 Aug 2026", "Not counted: Picnic Day (NT)"]));
                assert_eq!(rows[29], strings(&["Fri 7 Aug 2026", "Business day 20: the super has to be in the fund by this day"]));
            }
            _ => panic!("not a table"),
        }
        // And its example for the usual count: paid on Monday 6 July 2026, due on Wednesday 15 July 2026.
        assert_eq!(value("due", &["2026-07-06"]).unwrap(), "Wednesday 15 July 2026");
        assert_eq!(value("due20", &["2026-07-09"]).unwrap(), "Friday 7 August 2026");
        // The example in the explanatory statement of the determination on payments outside the usual pay
        // run: paid on Thursdays 2 and 16 July 2026, with an allowance on Tuesday 7 July that has until
        // Monday 27 July, the last day for the payday of 16 July. Without the determination it would have
        // had until 16 July.
        assert_eq!(value("due", &["2026-07-02"]).unwrap(), "Monday 13 July 2026");
        assert_eq!(value("due", &["2026-07-07"]).unwrap(), "Thursday 16 July 2026");
        assert_eq!(value("due", &["2026-07-16"]).unwrap(), "Monday 27 July 2026");
        // A count that ends in the week before Christmas passes no holiday.
        assert_eq!(value("due", &["2026-12-10"]).unwrap(), "Monday 21 December 2026");
        assert!(kernel.blocks("count-days", &strings(&["2026-07-09", "10"])).unwrap().is_err());
        // A new employee's first paydays: the count to the first one's last day passes Picnic Day.
        match &kernel.blocks("first-paydays", &strings(&["2026-07-09", "7", "4"])).unwrap().unwrap()[0] {
            Block::Table { header: _, rows, ids: _ } => {
                let last: Vec<&str> = rows.iter().map(|row| row[1].as_str()).collect();
                assert_eq!(last, vec!["Fri 7 Aug 2026", "Fri 7 Aug 2026", "Fri 7 Aug 2026", "Tue 11 Aug 2026"]);
            }
            _ => panic!("not a table"),
        }
        for wrong in [["2026-07-09", "30", "4"], ["2026-07-09", "7", "1"], ["2026-07-09", "7", "7"], ["2026-06-09", "7", "4"]] {
            assert!(kernel.blocks("first-paydays", &strings(&wrong)).unwrap().is_err());
        }
        // The weekdays of a year that aren't business days, as far as the table goes.
        for (year, count, first_day, last_day) in [("2026", 9, "Mon 3 Aug 2026", "Thu 31 Dec 2026"), ("2027", 20, "Fri 1 Jan 2027", "Fri 31 Dec 2027"), ("2028", 2, "Mon 3 Jan 2028", "Wed 26 Jan 2028")] {
            match &kernel.blocks("non-business-days", &strings(&[year])).unwrap().unwrap()[0] {
                Block::Table { header: _, rows, ids: _ } => {
                    let found: Vec<&str> = rows.iter().map(|row| row[0].as_str()).collect();
                    assert_eq!((found.len(), found[0], found[found.len() - 1]), (count, first_day, last_day), "{year}: {found:?}");
                }
                _ => panic!("not a table"),
            }
        }
        assert!(kernel.blocks("non-business-days", &strings(&["2029"])).unwrap().is_err());
        assert!(kernel.blocks("non-business-days", &strings(&["2026-8"])).unwrap().is_err());
        assert!(kernel.blocks("count-by-weekday", &strings(&["monday"])).unwrap().is_err());
        assert_eq!(kernel.blocks("count-by-weekday", &[]).unwrap().unwrap().len(), 1);
        let shape = kernel.blocks("year-shape", &strings(&["2027-28"])).unwrap().unwrap();
        assert_eq!(
            shape[0],
            Block::Paragraph(String::from(
                "The year runs from 1 July 2027 to 30 June 2028. It has a 29 February in it, so that is 366 days, or 52 weeks and two days. The extra days are a Thursday and a Friday, so those two weekdays come 53 times."
            ))
        );
        assert!(kernel.blocks("due-cycle", &strings(&["thursday", "0"])).unwrap().is_err());
        assert!(kernel.blocks("nothing", &[]).is_none());
    }

    fn rows_of(blocks: Vec<Block>) -> Vec<Vec<String>> {
        match &blocks[0] {
            Block::Table { header: _, rows, ids: _ } => rows.clone(),
            _ => panic!("not a table"),
        }
    }

    #[test]
    fn pay_cycle_tables_need_no_holidays() {
        let kernel = kernel();
        // The weekdays that come 53 times, as a separate program worked them out.
        let rows = rows_of(kernel.blocks("weekly-53-years", &strings(&["2026-27", "2031-32"])).unwrap().unwrap());
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0], strings(&["2026-27", "365", "Wednesday"]));
        assert_eq!(rows[1], strings(&["2027-28", "366", "Thursday and Friday"]));
        assert_eq!(rows[2], strings(&["2028-29", "365", "Saturday"]));
        assert_eq!(rows[5], strings(&["2031-32", "366", "Tuesday and Wednesday"]));
        let rows = rows_of(kernel.blocks("fortnightly-27-years", &strings(&["2026-27", "2027-28"])).unwrap().unwrap());
        assert_eq!(rows[0], strings(&["2026-27", "365", "Wednesday 1 July 2026"]));
        assert_eq!(rows[1], strings(&["2027-28", "366", "Thursday 1 July 2027 or Friday 2 July 2027"]));
        assert!(kernel.blocks("weekly-53-years", &strings(&["2027-28", "2026-27"])).unwrap().is_err());
        assert!(kernel.blocks("weekly-53-years", &strings(&["2026-27"])).unwrap().is_err());

        // Calendar years work the same way as financial years.
        assert_eq!(value("rule-start", &[]).unwrap(), "1 July 2026");
        assert_eq!(value("holidays-first", &[]).unwrap(), "1 July 2026");
        assert!(value("holidays-last", &[]).unwrap().ends_with(&value("holidays-last-month", &[]).unwrap()));
        assert_eq!(value("rule-start-month", &[]).unwrap(), "July 2026");
        assert_eq!(value("year-name", &["2026-27"]).unwrap(), "the 2026-27 financial year");
        assert_eq!(value("year-name", &["2027"]).unwrap(), "2027");
        assert_eq!(value("year-first", &["2027"]).unwrap(), "1 January 2027");
        assert_eq!(value("year-last", &["2028"]).unwrap(), "31 December 2028");
        assert_eq!(value("long-weekdays", &["2027"]).unwrap(), "a Friday");
        assert_eq!(value("long-weekdays", &["2028"]).unwrap(), "a Saturday or a Sunday");
        assert_eq!(value("long-fortnights", &["2027"]).unwrap(), "Friday 1 January 2027");
        assert_eq!(value("weekday-count", &["2027", "friday"]).unwrap(), "53");
        assert_eq!(value("weekday-count", &["2027", "thursday"]).unwrap(), "52");
        assert!(value("year-name", &["27"]).is_err() && value("year-name", &["2026-28"]).is_err() && value("year-name", &[]).is_err());
        let rows = rows_of(kernel.blocks("fortnightly-counts", &strings(&["2027"])).unwrap().unwrap());
        assert_eq!(rows[0], strings(&["Friday 1 January 2027", "27"]));
        assert_eq!(rows[1], strings(&["Saturday 2 January 2027", "26"]));
        let rows = rows_of(kernel.blocks("weekly-counts", &strings(&["2028"])).unwrap().unwrap());
        assert_eq!(rows[5], strings(&["Saturday", "1 January 2028", "53"]));
        assert_eq!(rows[0], strings(&["Monday", "3 January 2028", "52"]));

        // Weekdays, as a separate program counted them.
        assert_eq!(value("weekday-total", &["2026-27"]).unwrap(), "261");
        assert_eq!(value("weekday-total", &["2027-28"]).unwrap(), "262");
        assert_eq!(value("weekday-total", &["2028"]).unwrap(), "260");
        let rows = rows_of(kernel.blocks("weekdays-by-month", &strings(&["2026-27"])).unwrap().unwrap());
        assert_eq!(rows.len(), 13);
        assert_eq!(rows[0], strings(&["July 2026", "31", "23"]));
        assert_eq!(rows[1], strings(&["August 2026", "31", "21"]));
        assert_eq!(rows[11], strings(&["June 2027", "30", "22"]));
        assert_eq!(rows[12], strings(&["The whole year", "365", "261"]));
        let rows = rows_of(kernel.blocks("weekdays-by-month", &strings(&["2028"])).unwrap().unwrap());
        assert_eq!(rows[1], strings(&["February 2028", "29", "21"]));
        assert_eq!(rows[12], strings(&["The whole year", "366", "260"]));

        // The months in which a monthly payday falls on a weekend.
        assert_eq!(value("weekend-months", &["2027", "15"]).unwrap(), "May and August");
        assert_eq!(value("weekend-months", &["2027", "1"]).unwrap(), "May and August");
        assert_eq!(value("weekend-months", &["2027", "last"]).unwrap(), "January, February, July and October");
        assert_eq!(value("weekend-months", &["2026-27", "15"]).unwrap(), "August 2026, November 2026 and May 2027");
        assert_eq!(value("weekend-months", &["2026-27", "last"]).unwrap(), "October 2026, January 2027 and February 2027");
        assert!(value("weekend-months", &["2027", "32"]).is_err() && value("weekend-months", &["2027", "0"]).is_err() && value("weekend-months", &["2027"]).is_err());
        let rows = rows_of(kernel.blocks("monthly-paydays", &strings(&["2027"])).unwrap().unwrap());
        assert_eq!(rows.len(), 32);
        assert_eq!(rows[0], strings(&["1st", "May", "August"]));
        assert_eq!(rows[14], strings(&["15th", "May", "August"]));
        assert_eq!(rows[1], strings(&["2nd", "January, October", "May"]));
        assert_eq!(rows[21][0], "22nd");
        assert_eq!(rows[22][0], "23rd");
        assert_eq!(rows[10][0], "11th");
        // Only seven months have a 31st.
        assert_eq!(rows[30], strings(&["31st", "July", "January, October"]));
        assert_eq!(rows[31], strings(&["Last day", "July", "January, February, October"]));
        let rows = rows_of(kernel.blocks("monthly-paydays", &strings(&["2026-27"])).unwrap().unwrap());
        assert_eq!(rows[14], strings(&["15th", "August 2026, May 2027", "November 2026"]));

        // A row for each cycle of a financial year.
        let rows = rows_of(kernel.blocks("weekly-counts", &strings(&["2026-27"])).unwrap().unwrap());
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0], strings(&["Monday", "6 July 2026", "52"]));
        assert_eq!(rows[2], strings(&["Wednesday", "1 July 2026", "53"]));
        assert_eq!(rows[6], strings(&["Sunday", "5 July 2026", "52"]));
        let rows = rows_of(kernel.blocks("fortnightly-counts", &strings(&["2026-27"])).unwrap().unwrap());
        assert_eq!(rows.len(), 14);
        assert_eq!(rows[0], strings(&["Wednesday 1 July 2026", "27"]));
        assert_eq!(rows[1], strings(&["Thursday 2 July 2026", "26"]));
        assert_eq!(rows[13], strings(&["Tuesday 14 July 2026", "26"]));
        let rows = rows_of(kernel.blocks("weekly-counts", &strings(&["2027-28"])).unwrap().unwrap());
        assert_eq!(rows[3], strings(&["Thursday", "1 July 2027", "53"]));
        assert_eq!(rows[4], strings(&["Friday", "2 July 2027", "53"]));
        assert_eq!(rows[5], strings(&["Saturday", "3 July 2027", "52"]));
        let rows = rows_of(kernel.blocks("fortnightly-counts", &strings(&["2027-28"])).unwrap().unwrap());
        assert_eq!(rows[0], strings(&["Thursday 1 July 2027", "27"]));
        assert_eq!(rows[1], strings(&["Friday 2 July 2027", "27"]));
        assert_eq!(rows[2], strings(&["Saturday 3 July 2027", "26"]));
        assert!(kernel.blocks("weekly-counts", &strings(&["27"])).unwrap().is_err());
        assert!(kernel.blocks("fortnightly-counts", &strings(&[])).unwrap().is_err());

        let rows = rows_of(kernel.blocks("five-payday-months", &strings(&["2027-01", "2027-12"])).unwrap().unwrap());
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0], strings(&["Monday", "4", "March, May, August, November"]));
        assert_eq!(rows[4], strings(&["Friday", "5", "January, April, July, October, December"]));
        assert_eq!(rows[6], strings(&["Sunday", "4", "January, May, August, October"]));
        // Months that aren't one calendar year keep their years.
        let rows = rows_of(kernel.blocks("five-payday-months", &strings(&["2026-12", "2027-03"])).unwrap().unwrap());
        assert_eq!(rows[0], strings(&["Monday", "1", "March 2027"]));
        assert_eq!(rows[1], strings(&["Tuesday", "2", "December 2026, March 2027"]));

        assert_eq!(value("five-months", &["2027-01", "2027-12", "friday"]).unwrap(), "January, April, July, October and December");
        assert_eq!(value("five-months", &["2026-12", "2027-03", "monday"]).unwrap(), "March 2027");
        assert_eq!(value("five-months", &["2027-01", "2027-06", "tuesday"]).unwrap(), "March and June");
        assert!(value("five-months", &["2027-02", "2027-02", "monday"]).is_err());
        assert!(value("five-months", &["2027-01", "2027-12", "payday"]).is_err());

        let rows = rows_of(kernel.blocks("three-pay-months", &strings(&["2027-01", "2027-12"])).unwrap().unwrap());
        assert_eq!(rows.len(), 14);
        assert_eq!(rows[0], strings(&["Monday 4 January 2027", "March, August"]));
        assert_eq!(rows[1], strings(&["Monday 11 January 2027", "May, November"]));
        // The cycle that started in the second week of July 2026 is the earlier one in January 2027.
        assert_eq!(rows[4], strings(&["Wednesday 6 January 2027", "March, September"]));
        assert_eq!(rows[5], strings(&["Wednesday 13 January 2027", "June, December"]));
        assert_eq!(rows[8], strings(&["Friday 1 January 2027", "January, July, December"]));
        assert_eq!(rows[9], strings(&["Friday 8 January 2027", "April, October"]));
        // The same months in words, for the cycle whose first payday is given.
        assert_eq!(value("three-months", &["2027-01", "2027-12", "2027-01-06"]).unwrap(), "March and September");
        assert_eq!(value("three-months", &["2027-01", "2027-12", "2027-01-01"]).unwrap(), "January, July and December");
        assert!(value("three-months", &["2027-01", "2027-12", "2027-01-15"]).is_err() && value("three-months", &["2027-01", "2027-12", "2026-12-31"]).is_err());
        assert!(value("three-months", &["2027-02", "2027-02", "2027-02-01"]).is_err() && value("three-months", &["2027-01", "2027-12"]).is_err());
        let rows = rows_of(kernel.blocks("three-pay-months", &strings(&["2026-12", "2027-03"])).unwrap().unwrap());
        assert_eq!(rows[0], strings(&["Monday 7 December 2026", "March 2027"]));
        assert!(kernel.blocks("three-pay-months", &strings(&["2026-01", "2026-12"])).unwrap().unwrap_err().contains("July 2026 or later"));
        assert!(kernel.blocks("five-payday-months", &strings(&["2027-12", "2027-01"])).unwrap().is_err());
        assert!(kernel.blocks("five-payday-months", &strings(&["2027-13", "2027-14"])).unwrap().is_err());
    }

    #[test]
    fn calendar_files_keep_their_names() {
        let site = Site::parse("name: Test\ntagline: A test.\ndescription: A site for the tests.\nbase_url: https://example.org\n").unwrap();
        let files = kernel().files(&site).unwrap();
        assert_eq!(files.len(), 24);
        assert_eq!((files[21].path.as_str(), files[22].path.as_str()), ("calendars/monthly-15th.ics", "calendars/monthly-last-day.ics"));
        assert_eq!(files[22].title, "Super due dates: paid on the last day of each month");
        assert!(files[21].text.contains("UID:payday-2026-12-15-due-7@example.org\r\n") && !files[21].text.contains("payday-2026-12-31"));
        assert_eq!(files[23].path, "calendars/non-business-days.ics");
        assert!(files[23].text.contains("SUMMARY:Not a business day for super: Picnic Day (NT)\r\n"));
        // A long line is folded, so only its start is looked for.
        assert!(files[23].text.contains("SUMMARY:May not be a business day for super: Melbourne Cup Day (VIC\\, not s\r\n"));
        assert_eq!(files[0].path, "calendars/weekly-monday.ics");
        assert_eq!(files[0].title, "Super due dates: paid weekly on Mondays");
        assert_eq!(files[1].path, "calendars/fortnightly-monday-from-2026-07-06.ics");
        assert_eq!(files[2].path, "calendars/fortnightly-monday-from-2026-07-13.ics");
        assert_eq!(files[7].path, "calendars/fortnightly-wednesday-from-2026-07-01.ics");
    }
}
