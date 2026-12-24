//! When super has to be in an employee's fund for each payday, under Payday Super.
//!
//! The rule is in the Superannuation Guarantee (Administration) Act 1992. A contribution counts for a
//! payday if the fund receives it by the end of the seventh business day after payday, or by the end of
//! the twentieth for the first one to a fund after an employee starts (sections 6 and 18C). A business day
//! is any day that isn't a Saturday, a Sunday, or a public holiday for the whole of any one State or
//! Territory, wherever the employer is.
//!
//! Everything here is counting. The holidays come from the table that `calendar` reads and checks.

use crate::calendar;
use crate::calendar::Calendar;
use crate::calendar::Doubt;
use crate::calendar::Reading;
use crate::calendar::Scope;
use crate::calendar::Standing;
use crate::calendar::Status;
use crate::data::Cell;
use crate::data::Dataset;
use crate::date;
use crate::date::Date;
use crate::ical;
use crate::markdown;
use crate::markdown::Block;

/// Business days after payday by which the fund must have the money.
pub const STANDARD: u32 = 7;
/// The same for a new employee, or the first payment to a fund.
pub const EXTENDED: u32 = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    pub payday: Date,
    /// The due date if every day that isn't settled is a business day. Meeting this date meets the rule
    /// whichever way those days are read.
    pub earliest: Date,
    /// The due date if every disputed or expected holiday turns out not to be a business day.
    pub latest: Date,
    /// The weekdays after payday, up to the latest due date, that a holiday takes out of the count.
    pub skipped: Vec<Date>,
}

impl Due {
    pub fn is_settled(&self) -> bool {
        self.earliest == self.latest
    }
}

pub fn due(calendar: &Calendar, payday: Date, count: u32) -> Result<Due, String> {
    let earliest = calendar.business_days_after(payday, count, Reading::Earliest)?;
    let latest = calendar.business_days_after(payday, count, Reading::Latest)?;
    let skipped = calendar.holidays_between(payday, latest, Reading::Latest);
    Ok(Due { payday, earliest, latest, skipped })
}

/// Where a count ends when no public holiday falls inside it: the weekday that it ends on, and how many
/// days after payday that is. It needs no table of holidays.
pub fn plain_count(weekday: u32, count: u32) -> (u32, u32) {
    let mut day = weekday;
    let mut later = 0;
    let mut counted = 0;
    while counted < count {
        later += 1;
        day = if day == date::SUNDAY { date::MONDAY } else { day + 1 };
        if day < date::SATURDAY {
            counted += 1;
        }
    }
    (day, later)
}

/// A row for each weekday that payday can be: where the counts of 7 and of 20 business days end when no
/// public holiday falls inside them.
pub fn by_weekday() -> Block {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut weekday = date::MONDAY;
    while weekday <= date::SUNDAY {
        let mut row = vec![String::from(date::weekday_name(weekday))];
        for count in [STANDARD, EXTENDED] {
            let (day, later) = plain_count(weekday, count);
            row.push(format!("{}, {later} days after payday", date::weekday_name(day)));
        }
        rows.push(row);
        weekday += 1;
    }
    markdown::table(vec![String::from("Payday"), String::from("Last of 7 business days"), String::from("Last of 20 business days")], rows)
}

/// The last day for the fund to receive the super for each of a new employee's first paydays, with the end
/// of each payday's own 7 business days. The first contribution to the fund has 20 business days. While a
/// later payday's own 7 end before the last day of an earlier one, it has that later day too: that is
/// item 4 of the table in section 18C(2) of the Act.
pub fn first_paydays(calendar: &Calendar, paydays: &Vec<Date>) -> Result<Vec<(Date, Date)>, String> {
    let mut out: Vec<(Date, Date)> = Vec::new();
    for payday in paydays {
        let own = due(calendar, *payday, STANDARD)?;
        let end = if out.is_empty() { due(calendar, *payday, EXTENDED)? } else { own.clone() };
        if !own.is_settled() || !end.is_settled() {
            return Err(format!("a due date for {} isn't settled, so the first paydays can't be shown as one table", payday.iso()));
        }
        let last = match out.last() {
            Some((_, before)) if end.earliest.is_before(before) => *before,
            _ => end.earliest,
        };
        out.push((own.earliest, last));
    }
    Ok(out)
}

/// The same as a table, for an employee paid every so many days.
pub fn first_paydays_table(calendar: &Calendar, first: Date, every: u32, count: u32) -> Result<Block, String> {
    let mut paydays: Vec<Date> = Vec::new();
    let mut i = 0;
    while i < count {
        paydays.push(first.plus_days(every * i));
        i += 1;
    }
    let found = first_paydays(calendar, &paydays)?;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut i = 0;
    while i < paydays.len() {
        let (own, last) = found[i];
        let why = if i == 0 {
            "20 business days"
        } else if own.is_before(&last) {
            "Same day as the first payday"
        } else {
            "7 business days"
        };
        rows.push(vec![paydays[i].short(), last.short(), String::from(why)]);
        i += 1;
    }
    Ok(markdown::table(vec![String::from("Payday"), String::from("Last day for its super"), String::from("Why")], rows))
}

/// The count for one payday, a row for each day from the day after payday to the due date, with whether
/// the day is counted and why not. It is how a reader can check a due date by hand.
pub fn working(calendar: &Calendar, payday: Date, count: u32) -> Result<Block, String> {
    let found = due(calendar, payday, count)?;
    if !found.is_settled() {
        return Err(format!(
            "the due date for {} isn't settled ({} or {}), so its count can't be shown as one table",
            payday.iso(),
            found.earliest.iso(),
            found.latest.iso()
        ));
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    rows.push(vec![payday.short(), String::from("Payday: the count starts on the next day")]);
    let mut counted = 0;
    let mut day = payday;
    while counted < count {
        day = day.plus_days(1);
        if day.is_weekend() {
            rows.push(vec![day.short(), format!("Not counted: {}", day.weekday())]);
        } else if calendar.is_whole_holiday(day, Reading::Earliest) {
            rows.push(vec![day.short(), format!("Not counted: {}", holiday_names(calendar, day))]);
        } else {
            counted += 1;
            if counted == count {
                rows.push(vec![day.short(), format!("Business day {counted}: the super has to be in the fund by this day")]);
            } else {
                rows.push(vec![day.short(), format!("Business day {counted}")]);
            }
        }
    }
    Ok(markdown::table(vec![String::from("Day"), String::from("How it counts")], rows))
}

fn join_words(items: &[String]) -> String {
    join_with(items, " and ")
}

fn join_with(items: &[String], last: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < items.len() {
        if i > 0 {
            if i + 1 == items.len() {
                out.push_str(last);
            } else {
                out.push_str(", ");
            }
        }
        out.push_str(&items[i]);
        i += 1;
    }
    out
}

/// The holidays on a day that can take it out of the count, in words: `Australia Day` when every State
/// and Territory keeps the day, or `Labour Day (ACT, NSW and SA); King's Birthday (QLD)`. A holiday that
/// isn't settled says so.
pub fn holiday_names(calendar: &Calendar, day: Date) -> String {
    names_on(calendar, day, true)
}

/// The same, with or without the word on how each holiday stands.
fn names_on(calendar: &Calendar, day: Date, noted: bool) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut places: Vec<Vec<String>> = Vec::new();
    let mut notes: Vec<&'static str> = Vec::new();
    let mut all_places: Vec<String> = Vec::new();
    let standing = calendar.standing(day);
    for holiday in calendar.on(day) {
        // A holiday for part of a State never changes a count.
        if holiday.scope == Scope::Part {
            continue;
        }
        let note = if noted { holiday_note(standing, holiday.scope, holiday.status) } else { "" };
        let mut found = names.len();
        let mut i = 0;
        while i < names.len() {
            if names[i] == holiday.name && notes[i] == note {
                found = i;
            }
            i += 1;
        }
        if found == names.len() {
            names.push(holiday.name.clone());
            places.push(Vec::new());
            notes.push(note);
        }
        places[found].push(holiday.jurisdiction.clone());
        let mut known = false;
        for place in &all_places {
            if place == &holiday.jurisdiction {
                known = true;
            }
        }
        if !known {
            all_places.push(holiday.jurisdiction.clone());
        }
    }
    if names.is_empty() {
        return String::new();
    }
    let everywhere = all_places.len() == calendar::JURISDICTIONS.len();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < names.len() {
        if everywhere && names.len() == 1 {
            parts.push(format!("{}{}", names[i], notes[i]));
        } else {
            parts.push(format!("{} ({}{})", names[i], join_words(&places[i]), notes[i]));
        }
        i += 1;
    }
    parts.join("; ")
}

/// What is said beside a holiday's name about its hours, and about how its day stands.
fn holiday_note(standing: Standing, scope: Scope, status: Status) -> &'static str {
    let part_day = scope == Scope::PartDay;
    if status == Status::Expected {
        // Another State's list may settle the day all the same.
        return match standing {
            Standing::Open(_) => ", expected, not settled",
            _ => ", expected",
        };
    }
    match standing {
        Standing::Open(Doubt::Conflict) => ", not in the Tax Office's table",
        Standing::Open(_) => {
            if part_day {
                ", part of the day, not settled"
            } else {
                ", not settled"
            }
        }
        Standing::Listed => {
            if part_day {
                ", part of the day, in the Tax Office's table"
            } else {
                ", in the Tax Office's table"
            }
        }
        _ => {
            // A settled holiday, or a day that counts as a business day all the same.
            if part_day { ", part of the day" } else { "" }
        }
    }
}

/// `Wed 20 Jan: A Picnic (NT), A Race (SA and WA); Tue 26 Jan: Australia Day`
fn skipped_words(calendar: &Calendar, skipped: &[Date]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for day in skipped {
        let short = day.short();
        // The year is plain from the row that this sits in.
        let without_year = match short.rfind(' ') {
            Some(at) => &short[..at],
            None => short.as_str(),
        };
        // Days are set apart by semicolons here, so the holidays of one day are set apart by commas.
        parts.push(format!("{}: {}", without_year, holiday_names(calendar, *day).replace("; ", ", ")));
    }
    parts.join("; ")
}

fn is_open(calendar: &Calendar, day: Date) -> bool {
    match calendar.standing(day) {
        Standing::Open(_) => true,
        _ => false,
    }
}

/// `20 Jan, 26 Jan`: the holidays that a count passes, for a table's cell. A day that isn't settled has a
/// question mark. Their names are in the list of the month's holidays, and here they would be in the way.
fn skipped_days(calendar: &Calendar, skipped: &[Date]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for day in skipped {
        // Every one is a weekday, and the year is plain from the row: `Wed 20 Jan 2027` has more than is needed.
        let short = day.short();
        let words: Vec<&str> = short.split(' ').collect();
        parts.push(format!("{} {}{}", words[1], words[2], if is_open(calendar, *day) { "?" } else { "" }));
    }
    parts.join(", ")
}

/// A due date for a table's cell. When it isn't settled, the later date stands in brackets after the earlier
/// one, so that a row which is read alone still gives the date to go by. What the later one depends on is said
/// above the table, and marked in the column beside.
fn due_words(due: &Due) -> String {
    if due.is_settled() {
        return due.earliest.short();
    }
    format!("{} (maybe {})", due.earliest.short(), due.latest.short())
}

/// The first and last days of a financial year, which runs from 1 July to 30 June. `2026-27` is the year
/// that starts on 1 July 2026.
pub fn financial_year(text: &str) -> Option<(Date, Date)> {
    let bytes = text.as_bytes();
    if bytes.len() != 7 || bytes[4] != b'-' {
        return None;
    }
    let start = match text[0..4].parse::<u32>() {
        Ok(year) => year,
        Err(_) => return None,
    };
    let end = match text[5..7].parse::<u32>() {
        Ok(year) => year,
        Err(_) => return None,
    };
    if start < 1600 || start > 9000 || (start + 1) % 100 != end {
        return None;
    }
    Some((Date { year: start, month: 7, day: 1 }, Date { year: start + 1, month: 6, day: 30 }))
}

/// A year as its first and last days: a financial year written like `2026-27`, or a calendar year
/// written like `2027`.
pub fn year_span(text: &str) -> Option<(Date, Date)> {
    if let Some(days) = financial_year(text) {
        return Some(days);
    }
    if text.len() != 4 {
        return None;
    }
    let year = match text.parse::<u32>() {
        Ok(year) => year,
        Err(_) => return None,
    };
    if year < 1600 || year > 9000 {
        return None;
    }
    Some((Date { year, month: 1, day: 1 }, Date { year, month: 12, day: 31 }))
}

/// The name of the financial year that a day is in: `2026-27`.
pub fn financial_year_of(day: Date) -> String {
    let start = if day.month >= 7 { day.year } else { day.year - 1 };
    format!("{}-{:02}", start, (start + 1) % 100)
}

/// `2027-01` as the first and last days of that month.
pub fn month(text: &str) -> Option<(Date, Date)> {
    let first = match Date::parse(&format!("{text}-01")) {
        Some(first) => first,
        None => return None,
    };
    if text.len() != 7 {
        return None;
    }
    Some((first, Date { year: first.year, month: first.month, day: date::days_in_month(first.year, first.month) }))
}

/// The range of paydays that the tables are made for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub first: Date,
    pub last: Date,
}

impl Range {
    pub fn has(&self, day: Date) -> bool {
        !day.is_before(&self.first) && !self.last.is_before(&day)
    }
}

/// What a payday's row is called in the table of its month, so that a link can end with it.
pub fn row_name(payday: Date) -> String {
    format!("payday-{}", payday.iso())
}

/// The table for the paydays given, a row for each. With `named`, a link can lead to each row: only one
/// table on a page can have that for the same payday.
pub fn table_of(calendar: &Calendar, days: &[Date], named: bool) -> Result<Block, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for day in days {
        let standard = due(calendar, *day, STANDARD)?;
        rows.push(vec![day.short(), due_words(&standard), skipped_days(calendar, &standard.skipped)]);
        if named {
            ids.push(row_name(*day));
        }
    }
    let header = vec![String::from("Payday"), String::from("Super in the fund by"), String::from("Holidays skipped")];
    Ok(Block::Table { header, rows, ids })
}

/// The same paydays with the date 20 business days after each. It is a table of its own, so that nobody
/// takes the later date for the usual one.
pub fn extended_table_of(calendar: &Calendar, days: &[Date]) -> Result<Block, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for day in days {
        rows.push(vec![day.short(), due_words(&due(calendar, *day, EXTENDED)?)]);
    }
    Ok(markdown::table(vec![String::from("Payday"), String::from("20 business days after payday")], rows))
}

/// A holiday's name for a sentence, when its day has one name wherever it is kept: `Good Friday` when every
/// State and Territory keeps it, `Picnic Day, NT` when some do, and nothing when they call it different things.
fn one_name(calendar: &Calendar, day: Date) -> String {
    let names = names_on(calendar, day, false);
    if names.contains("; ") {
        return String::new();
    }
    names.replace(" (", ", ").replace(')', "")
}

/// Holidays in words, each day with its name where it has one, and the year said once when they share it:
/// `Monday 8 March and Friday 26 March 2027 (Good Friday)`.
fn list_holidays(calendar: &Calendar, days: &[Date]) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < days.len() {
        let full = days[i].full();
        let last_of_year = i + 1 == days.len() || days[i + 1].year != days[i].year;
        let mut word = match full.rfind(' ') {
            Some(at) if !last_of_year => String::from(&full[..at]),
            _ => full,
        };
        let name = one_name(calendar, days[i]);
        if !name.is_empty() {
            word.push_str(&format!(" ({name})"));
        }
        words.push(word);
        i += 1;
    }
    join_words(&words)
}

/// Days in order as runs, since most of them follow one another: `1 to 7 March and 17 to 28 March`.
fn runs(days: &[Date]) -> String {
    let name = |day: Date| format!("{} {}", day.day, date::month_name(day.month));
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < days.len() {
        let first = days[i];
        let mut last = first;
        while i + 1 < days.len() && days[i + 1] == last.plus_days(1) {
            i += 1;
            last = days[i];
        }
        parts.push(if first == last {
            name(first)
        } else if first.month == last.month && first.year == last.year {
            format!("{} to {}", first.day, name(last))
        } else {
            format!("{} to {}", name(first), name(last))
        });
        i += 1;
    }
    join_words(&parts)
}

/// What the public holidays do to a run of paydays.
struct Effect {
    /// The paydays whose date is later than Mondays to Fridays alone would make it.
    later: Vec<Date>,
    /// The settled holidays that make it so.
    behind: Vec<Date>,
    /// The paydays that have two dates.
    double: Vec<Date>,
    /// The names of the days that aren't settled, which give them two.
    open: Vec<String>,
}

fn effect(calendar: &Calendar, days: &[Date]) -> Result<Effect, String> {
    let mut found = Effect { later: Vec::new(), behind: Vec::new(), double: Vec::new(), open: Vec::new() };
    for day in days {
        let standard = due(calendar, *day, STANDARD)?;
        let (_, plain) = plain_count(day.weekday_index(), STANDARD);
        if day.plus_days(plain).is_before(&standard.earliest) {
            found.later.push(*day);
        }
        if !standard.is_settled() {
            found.double.push(*day);
        }
        for skipped in &standard.skipped {
            if is_open(calendar, *skipped) {
                let names = names_on(calendar, *skipped, false);
                if !found.open.contains(&names) {
                    found.open.push(names);
                }
            } else if skipped.is_before(&standard.earliest) && !found.behind.contains(skipped) {
                found.behind.push(*skipped);
            }
        }
    }
    Ok(found)
}

/// What the public holidays do to the paydays given, in a sentence or two: how many of the dates are
/// later than Mondays to Fridays alone would make them, because of which days, and how many are double.
pub fn summary(calendar: &Calendar, days: &[Date]) -> Result<String, String> {
    let found = effect(calendar, days)?;
    if found.later.is_empty() && found.double.is_empty() {
        return Ok(format!("No public holiday changes the date for any of these {} paydays.", days.len()));
    }
    let count = |number: usize| if number == 1 { String::from("one") } else { format!("{number}") };
    let mut text = String::new();
    if !found.later.is_empty() {
        let (holidays, make) = if found.behind.len() == 1 { ("holiday", "makes") } else { ("holidays", "make") };
        text.push_str(&format!(
            "The public {holidays} on {} {make} the date later for {} of these {} paydays: {}.",
            list_holidays(calendar, &found.behind),
            count(found.later.len()),
            days.len(),
            runs(&found.later)
        ));
    }
    if !found.double.is_empty() {
        let whole = if found.later.is_empty() { format!("these {} paydays", days.len()) } else { format!("the {}", days.len()) };
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&format!(
            "For {} of {whole}, {}, the table has a second date in brackets, because the count passes a day that isn't settled as a holiday: {}.",
            count(found.double.len()),
            runs(&found.double),
            join_with(&found.open, " or ")
        ));
        if found.later.is_empty() {
            text.push_str(" No public holiday changes the date for the others.");
        }
    }
    Ok(text)
}

/// Sentences for a page's first lines, which are often read alone: which of the paydays given have a later
/// date because of a holiday, and which have a second date. There are none when no payday has either.
pub fn later_sentence(calendar: &Calendar, days: &[Date]) -> Result<String, String> {
    let found = effect(calendar, days)?;
    let mut text = String::new();
    if !found.later.is_empty() {
        let paydays = if found.later.len() == 1 { "payday" } else { "paydays" };
        let holidays = if found.behind.len() == 1 { "A public holiday makes" } else { "Public holidays make" };
        text.push_str(&format!(" {holidays} the date later for the {paydays} of {}.", runs(&found.later)));
    }
    if !found.double.is_empty() {
        let (paydays, have) = if found.double.len() == 1 { ("payday", "has") } else { ("paydays", "have") };
        text.push_str(&format!(" The {paydays} of {} {have} a second date in brackets, and the first is the one to go by.", runs(&found.double)));
    }
    Ok(text)
}

/// What a reader needs beside a table in which a row can have two dates. It says first which of them to go by.
pub fn two_dates(marked: bool) -> String {
    let which = if marked { ", marked with a question mark in the last column." } else { ". The list above says which days those are." };
    format!("Where a row has a second date in brackets, the first is the one to go by. The count passes a day that isn't settled as a holiday{which} If the fund has the money by the first date, it doesn't matter how that day is settled. The second date is right only if every such day in the count turns out not to be a business day, so don't rely on it. [What these days are](/payday-super/business-day/#days-that-aren-t-settled).")
}

/// Whether any of the paydays given has two dates in the count given.
pub fn any_double(calendar: &Calendar, days: &[Date], count: u32) -> Result<bool, String> {
    for day in days {
        if !due(calendar, *day, count)?.is_settled() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The days from `first` to `last` that the tables have a row for.
pub fn paydays_of(range: Range, first: Date, last: Date) -> Result<Vec<Date>, String> {
    let mut days: Vec<Date> = Vec::new();
    let mut day = first;
    loop {
        if range.has(day) {
            days.push(day);
        }
        if day == last {
            break;
        }
        day = day.plus_days(1);
    }
    if days.is_empty() {
        return Err(format!("no payday from {} to {} is in the range that the tables cover, {} to {}", first.iso(), last.iso(), range.first.iso(), range.last.iso()));
    }
    Ok(days)
}

/// The days that a count passes, up to and including `end`: the settled holidays, which it skips, and the
/// days that aren't settled.
fn split(calendar: &Calendar, passed: &[Date], end: Date) -> (Vec<Date>, Vec<Date>) {
    let mut settled: Vec<Date> = Vec::new();
    let mut open: Vec<Date> = Vec::new();
    for day in passed {
        if end.is_before(day) {
            continue;
        }
        if is_open(calendar, *day) {
            open.push(*day);
        } else {
            settled.push(*day);
        }
    }
    (settled, open)
}

fn iso_list(days: &[Date]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for day in days {
        parts.push(day.iso());
    }
    parts.join(" ")
}

/// Every payday of a financial year, within the range, as a table to download.
pub fn dataset(calendar: &Calendar, range: Range, year: &str) -> Result<Dataset, String> {
    let (first, last) = match financial_year(year) {
        Some(days) => days,
        None => return Err(format!("'{year}' isn't a financial year like 2026-27")),
    };
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut day = first;
    loop {
        if range.has(day) {
            let standard = due(calendar, day, STANDARD)?;
            let extended = due(calendar, day, EXTENDED)?;
            let (settled, open) = split(calendar, &standard.skipped, standard.latest);
            rows.push(vec![
                Cell::Text(day.iso()),
                Cell::Text(String::from(day.weekday())),
                Cell::Text(standard.earliest.iso()),
                Cell::Text(standard.latest.iso()),
                Cell::Text(extended.earliest.iso()),
                Cell::Text(extended.latest.iso()),
                Cell::Text(iso_list(&settled)),
                Cell::Text(iso_list(&open)),
            ]);
        }
        if day == last {
            break;
        }
        day = day.plus_days(1);
    }
    if rows.is_empty() {
        return Err(format!("no payday of {year} is in the range that the tables cover"));
    }
    let mut header: Vec<String> = Vec::new();
    for name in [
        "payday",
        "weekday",
        "due_7_business_days",
        "due_7_if_unsettled_days_are_holidays",
        "due_20_business_days",
        "due_20_if_unsettled_days_are_holidays",
        "holidays_skipped_in_7",
        "unsettled_days_in_7",
    ] {
        header.push(String::from(name));
    }
    Ok(Dataset {
        name: format!("payday-super-due-dates-{year}"),
        title: format!("Payday Super due dates for every payday of {year}"),
        description: format!(
            "For each payday from {} to {}: the day by which the employee's fund must have the super, counted as 7 business days after payday, and as 20 for a new employee or a new fund. The two columns whose names speak of unsettled days have the date if none of the days that aren't settled is a business day. The last two columns have the settled holidays and the unsettled days from payday to the later date of the usual count. Dates are year-month-day.",
            rows[0][0].raw(),
            rows[rows.len() - 1][0].raw()
        ),
        header,
        rows,
    })
}

/// Every weekday of a span that a holiday bears on, whichever way: the holidays' names, and how the day
/// stands to a count.
pub fn holiday_days(calendar: &Calendar, first: Date, last: Date) -> Vec<(Date, String, Standing)> {
    let mut found: Vec<(Date, String, Standing)> = Vec::new();
    let mut day = first;
    loop {
        if calendar.covers(day) && !day.is_weekend() {
            let standing = calendar.standing(day);
            if standing != Standing::Plain {
                found.push((day, holiday_names(calendar, day), standing));
            }
        }
        if day == last {
            break;
        }
        day = day.plus_days(1);
    }
    found
}

/// The weekdays of a span that aren't business days because of a holiday, with the holidays' names.
pub fn non_business_days(calendar: &Calendar, first: Date, last: Date) -> Vec<(Date, String, bool)> {
    let mut found: Vec<(Date, String, bool)> = Vec::new();
    let mut day = first;
    loop {
        if calendar.covers(day) && !day.is_weekend() && calendar.is_whole_holiday(day, Reading::Latest) {
            found.push((day, holiday_names(calendar, day), calendar.is_whole_holiday(day, Reading::Earliest)));
        }
        if day == last {
            break;
        }
        day = day.plus_days(1);
    }
    found
}

/// How many times a weekday falls in a span of days, both ends included.
pub fn weekday_count(first: Date, last: Date, weekday: u32) -> u32 {
    if last.is_before(&first) {
        return 0;
    }
    let start = calendar::on_or_after(first, weekday);
    if last.is_before(&start) {
        return 0;
    }
    (last.ordinal() - start.ordinal()) / 7 + 1
}

/// The paydays of a cycle within a span: every `step` days from `anchor`, which may be before the span.
pub fn cycle(anchor: Date, step: u32, first: Date, last: Date) -> Vec<Date> {
    let mut days: Vec<Date> = Vec::new();
    if step == 0 || last.is_before(&first) {
        return days;
    }
    let mut day = anchor;
    if anchor.is_before(&first) {
        let gap = first.ordinal() - anchor.ordinal();
        day = anchor.plus_days((gap + step - 1) / step * step);
    }
    while !last.is_before(&day) {
        days.push(day);
        day = day.plus_days(step);
    }
    days
}

/// The paydays of monthly pay from `first` to `last`: the same day of each month, or the last day of each when
/// `day` is 0. Every month has a 28th, and no later day is in every month.
pub fn monthly(day: u32, first: Date, last: Date) -> Vec<Date> {
    let mut days: Vec<Date> = Vec::new();
    let mut year = first.year;
    let mut month = first.month;
    loop {
        let on = Date { year, month, day: if day == 0 { date::days_in_month(year, month) } else { day } };
        if last.is_before(&on) {
            break;
        }
        if !on.is_before(&first) {
            days.push(on);
        }
        month += 1;
        if month == 13 {
            month = 1;
            year += 1;
        }
    }
    days
}

/// A calendar file of due dates for the paydays given: one all-day event on each due date.
///
/// `next` is the cycle's first payday that the tables don't reach. An event on it says so, because a
/// calendar that stops without a word looks like one with nothing due.
pub fn feed(calendar: &Calendar, product: &str, host: &str, name: &str, description: &str, stamp: Date, paydays: &[Date], next: Date, page_base: &str) -> Result<String, String> {
    let mut events: Vec<ical::Event> = Vec::new();
    for payday in paydays {
        let standard = due(calendar, *payday, STANDARD)?;
        let mut text = format!(
            "Today is the due date for super on the payday of {}: 7 business days after payday. The date is the day by which the fund has to have received the money, not the day by which it has to be sent.",
            payday.full()
        );
        // The event is on the earlier date, so its note has what that count passes, and takes the days that
        // aren't settled as that count does.
        let (settled, open) = split(calendar, &standard.skipped, standard.earliest);
        if !settled.is_empty() {
            text.push_str(&format!(" Holidays skipped in the count: {}.", skipped_words(calendar, &settled)));
        }
        if !standard.is_settled() {
            let (counted, unless) = if open.len() == 1 {
                ("Not settled as a holiday, and counted as a business day here", "If that day turns out not to be a business day")
            } else {
                ("Not settled as holidays, and counted as business days here", "If any of those days turns out not to be a business day")
            };
            text.push_str(&format!(" {counted}: {}. {unless}, the count ends later, on {} at the latest.", skipped_words(calendar, &open), standard.latest.full()));
        }
        events.push(ical::Event {
            uid: format!("payday-{}-due-{}@{}", payday.iso(), STANDARD, host),
            date: standard.earliest,
            // The words that matter come first, because a calendar cuts a long title short.
            summary: format!("Super in the fund by today (payday {})", payday.short()),
            description: text,
            url: format!("{page_base}{:04}-{:02}/#{}", payday.year, payday.month, row_name(*payday)),
        });
    }
    events.push(ical::Event {
        uid: format!("ends-{}@{}", next.iso(), host),
        date: next,
        summary: String::from("This calendar has no more super due dates"),
        description: format!(
            "The file has no date for the payday of {} or for any later one. Later dates are added once every State and Territory has published its public holidays for them. If you imported the file, get it again from the site; if you subscribed to it, the later dates appear by themselves.",
            next.full()
        ),
        url: String::from(page_base),
    });
    Ok(ical::calendar(product, name, description, stamp, &events))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    /// January and early February 2027, with one day of each kind that isn't settled.
    fn sample() -> Calendar {
        let mut text = String::from("date,weekday,jurisdiction,name,scope,basis,status,source\n");
        for place in ["ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA"] {
            text.push_str(&format!("2027-01-01,Friday,{place},New Year's Day,whole,rule,confirmed,the-list\n"));
        }
        text.push_str("2027-01-12,Tuesday,TAS,Some Show Day,part,proclaimed,confirmed,the-list\n");
        text.push_str("2027-01-13,Wednesday,VIC,A Cup Day,disputed,proclaimed,confirmed,the-list\n");
        text.push_str("2027-01-20,Wednesday,NT,A Picnic,whole,proclaimed,confirmed,the-list\n");
        text.push_str("2027-01-20,Wednesday,SA,A Race,whole,proclaimed,confirmed,the-list\n");
        text.push_str("2027-01-20,Wednesday,WA,A Race,whole,proclaimed,confirmed,the-list\n");
        for place in ["ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA"] {
            text.push_str(&format!("2027-01-26,Tuesday,{place},Australia Day,whole,rule,confirmed,the-list\n"));
        }
        Calendar::parse(&text, d("2027-01-01"), d("2027-02-28")).unwrap()
    }

    /// The last days of 2026 and the first month of 2027. With `marks`, the Tax Office's table covers
    /// December, and they say what it has for the two evenings and for the other days.
    fn evenings(marks: Option<(&str, &str)>) -> Calendar {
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
        for (day, name) in [("2027-01-01,Friday", "New Year's Day"), ("2027-01-26,Tuesday", "Australia Day")] {
            for place in ["ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA"] {
                text.push_str(&format!("{day},{place},{name},whole,rule,confirmed,the-list,\n"));
            }
        }
        let table = match marks {
            Some(_) => Some((d("2026-12-01"), d("2026-12-31"))),
            None => None,
        };
        Calendar::parse_with(&text, d("2026-12-01"), d("2027-01-31"), table).unwrap()
    }

    #[test]
    fn a_count_past_an_evening_holiday_has_two_dates() {
        let calendar = evenings(None);
        // Tuesday 15 December: the seventh business day is Thursday the 24th, unless its evening holiday
        // takes the whole day out, and then it is Tuesday the 29th.
        let tuesday = due(&calendar, d("2026-12-15"), STANDARD).unwrap();
        assert_eq!((tuesday.earliest, tuesday.latest), (d("2026-12-24"), d("2026-12-29")));
        assert_eq!(due_words(&tuesday), "Thu 24 Dec 2026 (maybe Tue 29 Dec 2026)");
        assert_eq!(skipped_days(&calendar, &tuesday.skipped), "24 Dec?, 25 Dec, 28 Dec");
        assert_eq!(holiday_names(&calendar, d("2026-12-24")), "Christmas Eve (NT, QLD and SA, part of the day, not settled)");
        let days = non_business_days(&calendar, d("2026-12-21"), d("2026-12-31"));
        assert_eq!(days.len(), 4);
        assert_eq!(days[0], (d("2026-12-24"), String::from("Christmas Eve (NT, QLD and SA, part of the day, not settled)"), false));
        assert_eq!(days[1].2, true);
        assert_eq!(days[3], (d("2026-12-31"), String::from("New Year's Eve (NT and SA, part of the day, not settled)"), false));
        // The Tax Office's table covers the month and doesn't have the evenings: each is a business day,
        // the count has one date, and the day is listed apart, as one that is counted.
        let calendar = evenings(Some(("unlisted", "listed")));
        let settled = due(&calendar, d("2026-12-15"), STANDARD).unwrap();
        assert!(settled.is_settled());
        assert_eq!(due_words(&settled), "Thu 24 Dec 2026");
        assert_eq!(skipped_days(&calendar, &settled.skipped), "");
        assert_eq!(holiday_names(&calendar, d("2026-12-24")), "Christmas Eve (NT, QLD and SA, part of the day)");
        assert_eq!(non_business_days(&calendar, d("2026-12-21"), d("2026-12-31")).len(), 2);
        let days = holiday_days(&calendar, d("2026-12-21"), d("2026-12-31"));
        assert_eq!(days.len(), 4);
        assert_eq!(days[0], (d("2026-12-24"), String::from("Christmas Eve (NT, QLD and SA, part of the day)"), Standing::Unlisted));
        assert_eq!(days[1].2, Standing::Holiday);
        assert_eq!(days[3], (d("2026-12-31"), String::from("New Year's Eve (NT and SA, part of the day)"), Standing::Unlisted));
        // The table has the evening of the 24th: the day is out of every count, and says why.
        let calendar = evenings(Some(("listed", "listed")));
        let listed = due(&calendar, d("2026-12-15"), STANDARD).unwrap();
        assert!(listed.is_settled());
        assert_eq!(due_words(&listed), "Tue 29 Dec 2026");
        assert_eq!(skipped_days(&calendar, &listed.skipped), "24 Dec, 25 Dec, 28 Dec");
        assert_eq!(holiday_names(&calendar, d("2026-12-24")), "Christmas Eve (NT, QLD and SA, part of the day, in the Tax Office's table)");
        assert_eq!(holiday_days(&calendar, d("2026-12-21"), d("2026-12-31"))[0].2, Standing::Listed);
        // The table leaves out a day that every list has: the two disagree, and the count has two dates.
        let calendar = evenings(Some(("unlisted", "unlisted")));
        let torn = due(&calendar, d("2026-12-16"), STANDARD).unwrap();
        assert_eq!((torn.earliest, torn.latest), (d("2026-12-25"), d("2026-12-29")));
        assert_eq!(due_words(&torn), "Fri 25 Dec 2026 (maybe Tue 29 Dec 2026)");
        assert_eq!(skipped_days(&calendar, &torn.skipped), "25 Dec?, 28 Dec?");
        assert_eq!(holiday_names(&calendar, d("2026-12-25")), "Christmas Day, not in the Tax Office's table");
    }

    #[test]
    fn years_of_both_kinds() {
        let day = |text: &str| Date::parse(text).unwrap();
        assert_eq!(year_span("2026-27"), Some((day("2026-07-01"), day("2027-06-30"))));
        assert_eq!(year_span("2027"), Some((day("2027-01-01"), day("2027-12-31"))));
        assert_eq!(year_span("1999-00"), Some((day("1999-07-01"), day("2000-06-30"))));
        for text in ["", "27", "20270", "2026-28", "2026/27", "abcd", "1599", "9001", " 2027", "+027"] {
            assert_eq!(year_span(text), None, "{text}");
        }
    }

    #[test]
    fn due_dates() {
        let calendar = sample();
        let friday = due(&calendar, d("2027-01-15"), STANDARD).unwrap();
        // Mon 18, Tue 19, [Wed 20 holiday], Thu 21, Fri 22, Mon 25, [Tue 26 holiday], Wed 27, Thu 28.
        assert_eq!(friday.earliest, d("2027-01-28"));
        assert!(friday.is_settled());
        assert_eq!(friday.skipped, vec![d("2027-01-20"), d("2027-01-26")]);
        assert_eq!(holiday_names(&calendar, d("2027-01-26")), "Australia Day");
        assert_eq!(holiday_names(&calendar, d("2027-01-20")), "A Picnic (NT); A Race (SA and WA)");
        assert_eq!(holiday_names(&calendar, d("2027-01-13")), "A Cup Day (VIC, not settled)");
        assert_eq!(holiday_names(&calendar, d("2027-01-12")), "");
        assert_eq!(skipped_words(&calendar, &friday.skipped), "Wed 20 Jan: A Picnic (NT), A Race (SA and WA); Tue 26 Jan: Australia Day");
        assert_eq!(skipped_days(&calendar, &friday.skipped), "20 Jan, 26 Jan");
        assert_eq!(due_words(&friday), "Thu 28 Jan 2027");
        // A count that crosses the disputed day has two answers, and the earlier one is first.
        let monday = due(&calendar, d("2027-01-04"), STANDARD).unwrap();
        assert_eq!((monday.earliest, monday.latest), (d("2027-01-13"), d("2027-01-14")));
        assert_eq!(due_words(&monday), "Wed 13 Jan 2027 (maybe Thu 14 Jan 2027)");
        let extended = due(&calendar, d("2027-01-04"), EXTENDED).unwrap();
        // 20 business days from Mon 4 Jan with the 20th and 26th out: Wed 3 Feb, or Thu 4 Feb.
        assert_eq!((extended.earliest, extended.latest), (d("2027-02-03"), d("2027-02-04")));
    }

    #[test]
    fn counts_with_no_holiday_by_weekday() {
        let seven: Vec<(u32, u32)> = (0..7).map(|weekday| plain_count(weekday, STANDARD)).collect();
        let twenty: Vec<(u32, u32)> = (0..7).map(|weekday| plain_count(weekday, EXTENDED)).collect();
        assert_eq!(seven, vec![(2, 9), (3, 9), (4, 9), (0, 11), (1, 11), (1, 10), (1, 9)]);
        assert_eq!(twenty, vec![(0, 28), (1, 28), (2, 28), (3, 28), (4, 28), (4, 27), (4, 26)]);
        match by_weekday() {
            Block::Table { header, rows, ids: _ } => {
                assert_eq!(header.len(), 3);
                assert_eq!(rows.len(), 7);
                assert_eq!(rows[3], vec![String::from("Thursday"), String::from("Monday, 11 days after payday"), String::from("Thursday, 28 days after payday")]);
            }
            _ => panic!("not a table"),
        }
        // They are what the calendar gives in a year with no holidays in it.
        let calendar = sample();
        for offset in 0..7 {
            // The first seven days of February 2027, which has no holiday before March.
            let payday = d("2027-02-01").plus_days(offset);
            let found = due(&calendar, payday, STANDARD).unwrap();
            assert_eq!(found.earliest, payday.plus_days(plain_count(payday.weekday_index(), STANDARD).1));
        }
        let found = due(&calendar, d("2027-01-29"), EXTENDED).unwrap();
        assert_eq!(found.earliest, d("2027-01-29").plus_days(plain_count(date::FRIDAY, EXTENDED).1));
    }

    #[test]
    fn a_new_employees_first_paydays() {
        // With weekly pay and no holidays the second and third paydays share the first one's last day, and
        // the fourth has its own, whichever weekday payday is. With fortnightly pay the second shares it
        // and the third doesn't.
        for weekday in 0..7 {
            let first = plain_count(weekday, EXTENDED).1;
            let own = plain_count(weekday, STANDARD).1;
            assert!(7 + own < first && 14 + own < first && 21 + own > first && 28 + own > first);
        }
        let calendar = sample();
        // 20 business days from Monday 11 January cross the holidays on the 20th and the 26th, but the 13th
        // isn't settled.
        assert!(first_paydays_table(&calendar, d("2027-01-11"), 7, 3).unwrap_err().contains("isn't settled"));
        match first_paydays_table(&calendar, d("2027-01-14"), 7, 4).unwrap() {
            Block::Table { header: _, rows, ids: _ } => {
                assert_eq!(rows.len(), 4);
                assert_eq!(rows[0], vec![String::from("Thu 14 Jan 2027"), String::from("Mon 15 Feb 2027"), String::from("20 business days")]);
                assert_eq!(rows[1], vec![String::from("Thu 21 Jan 2027"), String::from("Mon 15 Feb 2027"), String::from("Same day as the first payday")]);
                assert_eq!(rows[2][1], "Mon 15 Feb 2027");
                assert_eq!(rows[3], vec![String::from("Thu 4 Feb 2027"), String::from("Mon 15 Feb 2027"), String::from("7 business days")]);
            }
            _ => panic!("not a table"),
        }
    }

    #[test]
    fn the_count_can_be_shown_day_by_day() {
        let calendar = sample();
        // Friday 15 January 2027: the count passes two weekends, the sample's holiday on the 20th and
        // Australia Day.
        match working(&calendar, Date::new(2027, 1, 15).unwrap(), STANDARD).unwrap() {
            Block::Table { header, rows, ids: _ } => {
                assert_eq!(header.len(), 2);
                assert_eq!(rows.len(), 14);
                assert_eq!(rows[0], vec![String::from("Fri 15 Jan 2027"), String::from("Payday: the count starts on the next day")]);
                assert_eq!(rows[1][1], "Not counted: Saturday");
                assert_eq!(rows[3], vec![String::from("Mon 18 Jan 2027"), String::from("Business day 1")]);
                assert_eq!(rows[5], vec![String::from("Wed 20 Jan 2027"), String::from("Not counted: A Picnic (NT); A Race (SA and WA)")]);
                assert_eq!(rows[11], vec![String::from("Tue 26 Jan 2027"), String::from("Not counted: Australia Day")]);
                assert_eq!(rows[13], vec![String::from("Thu 28 Jan 2027"), String::from("Business day 7: the super has to be in the fund by this day")]);
            }
            _ => panic!("not a table"),
        }
        // A count that passes a day that isn't settled has two answers, so it isn't shown as one table.
        assert!(working(&calendar, Date::new(2027, 1, 8).unwrap(), STANDARD).unwrap_err().contains("isn't settled"));
    }

    #[test]
    fn tables_and_data() {
        let calendar = sample();
        let range = Range { first: d("2027-01-04"), last: d("2027-01-29") };
        let (first, last) = month("2027-01").unwrap();
        assert_eq!((first, last), (d("2027-01-01"), d("2027-01-31")));
        assert_eq!(month("2027-13"), None);
        assert_eq!(month("2027-1"), None);
        let days = paydays_of(range, first, last).unwrap();
        match table_of(&calendar, &days, true).unwrap() {
            Block::Table { header, rows, ids } => {
                assert_eq!(header.len(), 3);
                assert_eq!((rows.len(), ids.len()), (26, 26));
                assert_eq!(rows[0][0], "Mon 4 Jan 2027");
                assert_eq!(rows[11], vec![String::from("Fri 15 Jan 2027"), String::from("Thu 28 Jan 2027"), String::from("20 Jan, 26 Jan")]);
                assert_eq!(ids[11], "payday-2027-01-15");
            }
            _ => panic!("not a table"),
        }
        match table_of(&calendar, &days, false).unwrap() {
            Block::Table { header: _, rows, ids } => assert_eq!((rows.len(), ids.len()), (26, 0)),
            _ => panic!("not a table"),
        }
        match extended_table_of(&calendar, &days).unwrap() {
            Block::Table { header, rows, ids } => {
                assert_eq!((header.len(), rows.len(), ids.len()), (2, 26, 0));
                assert_eq!(rows[11], vec![String::from("Fri 15 Jan 2027"), String::from("Tue 16 Feb 2027")]);
            }
            _ => panic!("not a table"),
        }
        assert!(paydays_of(range, d("2027-03-01"), d("2027-03-31")).is_err());
        // The 4th to the 12th pass the Cup Day, which isn't settled. The 11th to the 25th pass the 20th or
        // the 26th or both: a count from the 9th or the 10th, a weekend, ends on the 19th. The last four
        // pass neither.
        // The 20th has a name in the Territory and another in two States, so it has none in the sentence.
        assert_eq!(
            summary(&calendar, &days).unwrap(),
            "The public holidays on Wednesday 20 January and Tuesday 26 January 2027 (Australia Day) make the date later for 15 of these 26 paydays: 11 to 25 January. For 9 of the 26, 4 to 12 January, the table has a second date in brackets, because the count passes a day that isn't settled as a holiday: A Cup Day (VIC)."
        );
        assert_eq!(
            later_sentence(&calendar, &days).unwrap(),
            " Public holidays make the date later for the paydays of 11 to 25 January. The paydays of 4 to 12 January have a second date in brackets, and the first is the one to go by."
        );
        assert_eq!(later_sentence(&calendar, &days[..1]).unwrap(), " The payday of 4 January has a second date in brackets, and the first is the one to go by.");
        assert_eq!(summary(&calendar, &days[22..]).unwrap(), "No public holiday changes the date for any of these 4 paydays.");
        assert_eq!(later_sentence(&calendar, &days[22..]).unwrap(), "");
        assert_eq!(
            summary(&calendar, &days[..7]).unwrap(),
            "For 7 of these 7 paydays, 4 to 10 January, the table has a second date in brackets, because the count passes a day that isn't settled as a holiday: A Cup Day (VIC). No public holiday changes the date for the others."
        );
        assert_eq!(summary(&calendar, &days[18..22]).unwrap(), "The public holiday on Tuesday 26 January 2027 (Australia Day) makes the date later for 4 of these 4 paydays: 22 to 25 January.");
        assert_eq!(summary(&calendar, &days[21..]).unwrap(), "The public holiday on Tuesday 26 January 2027 (Australia Day) makes the date later for one of these 5 paydays: 25 January.");
        assert_eq!(later_sentence(&calendar, &days[21..]).unwrap(), " A public holiday makes the date later for the payday of 25 January.");
        assert!(any_double(&calendar, &days[..7], STANDARD).unwrap() && !any_double(&calendar, &days[22..], STANDARD).unwrap());
        // The 1st is every State's, so its name stands alone. The Cup Day is one State's, and says which.
        assert_eq!(list_holidays(&calendar, &[d("2027-01-01"), d("2027-01-13"), d("2027-01-20")]), "Friday 1 January (New Year's Day), Wednesday 13 January (A Cup Day, VIC) and Wednesday 20 January 2027");
        assert_eq!(list_holidays(&calendar, &[d("2026-12-28"), d("2027-01-01")]), "Monday 28 December 2026 and Friday 1 January 2027 (New Year's Day)");
        assert_eq!(runs(&[d("2027-01-31"), d("2027-02-01"), d("2027-02-03"), d("2027-02-05"), d("2027-02-06")]), "31 January to 1 February, 3 February and 5 to 6 February");
        assert_eq!(runs(&[]), "");
        assert_eq!(financial_year("2026-27"), Some((d("2026-07-01"), d("2027-06-30"))));
        assert_eq!(financial_year("1999-00"), Some((d("1999-07-01"), d("2000-06-30"))));
        assert_eq!(financial_year("2026-28"), None);
        assert_eq!(financial_year("2026/27"), None);
        assert_eq!(financial_year_of(d("2027-06-30")), "2026-27");
        assert_eq!(financial_year_of(d("2027-07-01")), "2027-28");
        assert_eq!(financial_year_of(d("2099-12-31")), "2099-00");
        let set = dataset(&calendar, range, "2026-27").unwrap();
        assert_eq!(set.name, "payday-super-due-dates-2026-27");
        assert_eq!(set.rows.len(), 26);
        assert!(set.is_rectangular());
        assert!(set.csv().contains("2027-01-15,Friday,2027-01-28,2027-01-28,2027-02-16,2027-02-16,2027-01-20 2027-01-26,\r\n"));
        // A day that isn't settled is in a column of its own, and not among the holidays that are skipped.
        assert!(set.csv().contains("2027-01-12,Tuesday,2027-01-22,2027-01-25,2027-02-11,2027-02-12,2027-01-20,2027-01-13\r\n"), "{}", set.csv());
        assert!(set.description.contains("from 2027-01-04 to 2027-01-29"));
        // A payday whose count would run past the holiday table is refused, not guessed.
        let too_far = Range { first: d("2027-01-04"), last: d("2027-02-10") };
        assert!(dataset(&calendar, too_far, "2026-27").unwrap_err().contains("runs past 2027-02-28"));
        assert!(dataset(&calendar, range, "2027-28").is_err());
        let days = non_business_days(&calendar, d("2027-01-01"), d("2027-01-31"));
        assert_eq!(days.len(), 4);
        assert_eq!(days[1], (d("2027-01-13"), String::from("A Cup Day (VIC, not settled)"), false));
        assert_eq!(days[3], (d("2027-01-26"), String::from("Australia Day"), true));
    }

    #[test]
    fn monthly_paydays() {
        let on = |day: u32| monthly(day, d("2027-07-01"), d("2028-06-30"));
        assert_eq!((on(15).len(), on(15)[0], on(15)[11]), (12, d("2027-07-15"), d("2028-06-15")));
        // The last day of a month is the 28th to the 31st, and 2028 has a 29 February.
        assert_eq!((on(0).len(), on(0)[0], on(0)[4], on(0)[7], on(0)[11]), (12, d("2027-07-31"), d("2027-11-30"), d("2028-02-29"), d("2028-06-30")));
        // Only the days inside the span, whichever day of a month it starts and ends on.
        assert_eq!(monthly(15, d("2027-01-16"), d("2027-03-15")), vec![d("2027-02-15"), d("2027-03-15")]);
        assert_eq!(monthly(0, d("2027-01-31"), d("2027-02-27")), vec![d("2027-01-31")]);
        assert!(monthly(1, d("2027-01-02"), d("2027-01-31")).is_empty());
    }

    #[test]
    fn weekdays_and_cycles() {
        // The financial year 2026-27 starts and ends on a Wednesday, so it has 53 of them.
        let (first, last) = financial_year("2026-27").unwrap();
        assert_eq!(first.weekday(), "Wednesday");
        assert_eq!(last.weekday(), "Wednesday");
        let mut total = 0;
        let mut weekday = 0;
        while weekday < 7 {
            let count = weekday_count(first, last, weekday);
            assert_eq!(count, if weekday == date::WEDNESDAY { 53 } else { 52 });
            total += count;
            weekday += 1;
        }
        assert_eq!(total, 365);
        // 2027-28 has a 29 February, so two weekdays fall 53 times.
        let (first, last) = financial_year("2027-28").unwrap();
        assert_eq!(weekday_count(first, last, date::THURSDAY), 53);
        assert_eq!(weekday_count(first, last, date::FRIDAY), 53);
        assert_eq!(weekday_count(first, last, date::SATURDAY), 52);
        assert_eq!(weekday_count(d("2027-01-04"), d("2027-01-03"), 0), 0);
        assert_eq!(weekday_count(d("2027-01-05"), d("2027-01-10"), date::MONDAY), 0);
        assert_eq!(weekday_count(d("2027-01-04"), d("2027-01-04"), date::MONDAY), 1);
        // A count by stepping agrees for each weekday of several years.
        let mut year = 2024;
        while year < 2032 {
            let (first, last) = financial_year(&financial_year_of(Date { year, month: 7, day: 1 })).unwrap();
            let mut weekday = 0;
            while weekday < 7 {
                let mut counted = 0;
                let mut day = first;
                loop {
                    if day.weekday_index() == weekday {
                        counted += 1;
                    }
                    if day == last {
                        break;
                    }
                    day = day.plus_days(1);
                }
                assert_eq!(weekday_count(first, last, weekday), counted);
                weekday += 1;
            }
            year += 1;
        }
        // Fortnightly from Wednesday 1 July 2026 is 27 paydays in the year; from 8 July it is 26.
        let (first, last) = financial_year("2026-27").unwrap();
        assert_eq!(cycle(d("2026-07-01"), 14, first, last).len(), 27);
        assert_eq!(cycle(d("2026-07-08"), 14, first, last).len(), 26);
        assert_eq!(cycle(d("2026-07-01"), 7, first, last).len(), 53);
        // An anchor before the span keeps its rhythm.
        assert_eq!(cycle(d("2026-06-24"), 14, first, last)[0], d("2026-07-08"));
        assert_eq!(cycle(d("2026-06-17"), 14, first, last)[0], d("2026-07-01"));
        assert_eq!(cycle(d("2026-07-01"), 14, first, last)[26], d("2027-06-30"));
        assert!(cycle(d("2027-07-01"), 14, first, last).is_empty());
        assert!(cycle(d("2026-07-01"), 0, first, last).is_empty());
    }

    #[test]
    fn a_feed_of_due_dates() {
        let calendar = sample();
        let paydays = cycle(d("2027-01-08"), 7, d("2027-01-04"), d("2027-01-22"));
        assert_eq!(paydays, vec![d("2027-01-08"), d("2027-01-15"), d("2027-01-22")]);
        let file = feed(&calendar, "Example", "example.org", "Super due dates: weekly, Fridays", "For paydays every Friday.", d("2026-12-23"), &paydays, d("2027-01-29"), "https://example.org/due/").unwrap();
        assert_eq!(file.matches("BEGIN:VEVENT").count(), 4);
        assert!(file.contains("UID:payday-2027-01-15-due-7@example.org\r\n"));
        assert!(file.contains("DTSTART;VALUE=DATE:20270128\r\n"));
        assert!(file.contains("SUMMARY:Super in the fund by today (payday Fri 15 Jan 2027)\r\n"));
        assert!(file.contains("URL:https://example.org/due/2027-01/#payday-2027-01-15\r\n"));
        assert!(file.contains("UID:ends-2027-01-29@example.org\r\n") && file.contains("DTSTART;VALUE=DATE:20270129\r\n"));
        // A long line is folded: each break is followed by one space that isn't part of the text.
        let file = file.replace("\r\n ", "");
        // From the 8th the count to the 19th takes the Cup Day as a business day. The holiday on the 20th
        // is past that date, so the note doesn't say that this count skips it.
        assert!(
            file.contains("Not settled as a holiday\\, and counted as a business day here: Wed 13 Jan: A Cup Day (VIC\\, not settled). If that day turns out not to be a business day\\, the count ends later\\, on Thursday 21 January 2027 at the latest."),
            "{file}"
        );
        assert_eq!(file.matches("Holidays skipped in the count: ").count(), 2);
        assert!(file.contains("Holidays skipped in the count: Wed 20 Jan: A Picnic (NT)\\, A Race (SA and WA)\\; Tue 26 Jan: Australia Day."));
    }

    #[test]
    fn a_note_tells_two_unsettled_days_apart() {
        let calendar = evenings(None);
        let note = |payday: &str| {
            let file = feed(&calendar, "Example", "example.org", "A name", "A description.", d("2026-12-23"), &[d(payday)], d("2027-01-04"), "https://example.org/due/").unwrap();
            // A long line is folded, and a comma or a semicolon in it has a backslash before it.
            file.replace("\r\n ", "").replace('\\', "")
        };
        // The count from the 14th ends on the 23rd, before any of these days.
        let monday = note("2026-12-14");
        assert!(!monday.contains("settled") && !monday.contains("Holidays skipped"), "{monday}");
        // From the 15th it ends on the evening holiday itself, before Christmas Day.
        let tuesday = note("2026-12-15");
        assert!(!tuesday.contains("Holidays skipped"));
        assert!(tuesday.contains("Not settled as a holiday, and counted as a business day here: Thu 24 Dec: Christmas Eve (NT, QLD and SA, part of the day, not settled). If that day turns out not to be a business day, the count ends later, on Tuesday 29 December 2026 at the latest."), "{tuesday}");
        // From the 17th it ends on the 30th. The second evening is past that, so only the first is named,
        // though the later date takes both out.
        let thursday = note("2026-12-17");
        assert!(thursday.contains("DTSTART;VALUE=DATE:20261230"));
        assert!(thursday.contains("Holidays skipped in the count: Fri 25 Dec: Christmas Day; Mon 28 Dec: Boxing Day holiday (NSW). Not settled as a holiday, and"), "{thursday}");
        assert!(thursday.contains("on Monday 4 January 2027 at the latest.") && !thursday.contains("31 Dec"));
        // From the 23rd it passes both.
        let wednesday = note("2026-12-23");
        assert!(wednesday.contains("DTSTART;VALUE=DATE:20270106"));
        assert!(wednesday.contains("Mon 28 Dec: Boxing Day holiday (NSW); Fri 1 Jan: New Year's Day. Not settled as holidays, and counted as business days here: Thu 24 Dec: Christmas Eve (NT, QLD and SA, part of the day, not settled); Thu 31 Dec: New Year's Eve (NT and SA, part of the day, not settled). If any of those days turns out not to be a business day, the count ends later, on Friday 8 January 2027 at the latest."), "{wednesday}");
    }
}
