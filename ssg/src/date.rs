//! Calendar dates, which pages carry as "last updated" and feeds need in fixed forms.

/// A day in the proleptic Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Date {
    pub year: u32,
    pub month: u32,
    pub day: u32,
}

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn is_leap(year: u32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn digits(bytes: &[u8]) -> Option<u32> {
    let mut value: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] < b'0' || bytes[i] > b'9' {
            return None;
        }
        value = value * 10 + (bytes[i] - b'0') as u32;
        i += 1;
    }
    Some(value)
}

const SHORT_MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const SHORT_WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub const MONDAY: u32 = 0;
#[cfg(test)]
pub const TUESDAY: u32 = 1;
#[cfg(test)]
pub const WEDNESDAY: u32 = 2;
#[cfg(test)]
pub const THURSDAY: u32 = 3;
#[cfg(test)]
pub const FRIDAY: u32 = 4;
pub const SATURDAY: u32 = 5;
pub const SUNDAY: u32 = 6;

/// The name of a weekday from its index, 0 for Monday to 6 for Sunday.
pub fn weekday_name(index: u32) -> &'static str {
    WEEKDAYS[(index % 7) as usize]
}

/// Whether a word is a month as short dates write it, such as `Dec`.
pub fn is_short_month(word: &str) -> bool {
    for name in &SHORT_MONTHS {
        if *name == word {
            return true;
        }
    }
    false
}

/// The name of a month from its number, 1 for January to 12 for December.
pub fn month_name(month: u32) -> &'static str {
    MONTHS[((month + 11) % 12) as usize]
}

impl Date {
    /// A date from its parts, or `None` for a day that no calendar has. The program itself reads its
    /// dates as text, with `parse`.
    #[cfg(test)]
    pub fn new(year: u32, month: u32, day: u32) -> Option<Date> {
        if year < 1600 || year > 9999 || month < 1 || month > 12 || day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// The date that is `ordinal` days after 1 January 1600.
    pub fn from_ordinal(ordinal: u32) -> Date {
        let mut year = 1600 + ordinal / 366;
        // The guess is never too late, and at most a few years too early.
        loop {
            let next = Date { year: year + 1, month: 1, day: 1 };
            if next.ordinal() > ordinal {
                break;
            }
            year += 1;
        }
        let mut left = ordinal - (Date { year, month: 1, day: 1 }).ordinal();
        let mut month = 1;
        while left >= days_in_month(year, month) {
            left -= days_in_month(year, month);
            month += 1;
        }
        Date { year, month, day: left + 1 }
    }

    /// The date `days` before this one.
    pub fn minus_days(&self, days: u32) -> Date {
        Date::from_ordinal(self.ordinal() - days)
    }

    /// `Wed 27 Jan 2027`, for a table's cell.
    pub fn short(&self) -> String {
        format!("{} {} {} {}", SHORT_WEEKDAYS[self.weekday_index() as usize], self.day, SHORT_MONTHS[(self.month - 1) as usize], self.year)
    }

    /// `Wednesday 27 January 2027`, for a sentence.
    pub fn full(&self) -> String {
        format!("{} {}", self.weekday(), self.long())
    }

    /// `20270127`, as a calendar file writes a day.
    pub fn compact(&self) -> String {
        format!("{:04}{:02}{:02}", self.year, self.month, self.day)
    }

    pub fn is_weekend(&self) -> bool {
        self.weekday_index() >= SATURDAY
    }

    /// Reads `YYYY-MM-DD`, and refuses a day that no calendar has.
    pub fn parse(text: &str) -> Option<Date> {
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let year = match digits(&bytes[0..4]) {
            Some(year) => year,
            None => return None,
        };
        let month = match digits(&bytes[5..7]) {
            Some(month) => month,
            None => return None,
        };
        let day = match digits(&bytes[8..10]) {
            Some(day) => day,
            None => return None,
        };
        if year < 1600 || month < 1 || month > 12 || day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// `2026-12-23`
    pub fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// `23 December 2026`, as Australians write a date.
    pub fn long(&self) -> String {
        format!("{} {} {}", self.day, MONTHS[(self.month - 1) as usize], self.year)
    }

    /// `December 2026`
    pub fn month_and_year(&self) -> String {
        format!("{} {}", MONTHS[(self.month - 1) as usize], self.year)
    }

    /// The start of the day in UTC, as Atom wants a time: `2026-12-23T00:00:00Z`.
    pub fn rfc3339(&self) -> String {
        format!("{}T00:00:00Z", self.iso())
    }

    /// Days since 1 January 1600, which was a Saturday.
    pub fn ordinal(&self) -> u32 {
        let years = self.year - 1600;
        let mut days = years * 365 + (years + 3) / 4 - (years + 99) / 100 + (years + 399) / 400;
        let mut month = 1;
        while month < self.month {
            days += days_in_month(self.year, month);
            month += 1;
        }
        days + self.day - 1
    }

    /// The date `days` after this one.
    pub fn plus_days(&self, days: u32) -> Date {
        let mut year = self.year;
        let mut month = self.month;
        let mut day = self.day;
        let mut left = days;
        while left > 0 {
            let room = days_in_month(year, month) - day;
            if left <= room {
                day += left;
                left = 0;
            } else {
                left -= room + 1;
                day = 1;
                if month == 12 {
                    month = 1;
                    year += 1;
                } else {
                    month += 1;
                }
            }
        }
        Date { year, month, day }
    }

    /// 0 for Monday to 6 for Sunday.
    pub fn weekday_index(&self) -> u32 {
        (self.ordinal() + 5) % 7
    }

    pub fn weekday(&self) -> &'static str {
        WEEKDAYS[self.weekday_index() as usize]
    }

    pub fn is_before(&self, other: &Date) -> bool {
        self.ordinal() < other.ordinal()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinals_go_both_ways() {
        // Every day of 450 years, which covers each kind of century.
        let mut date = Date { year: 1600, month: 1, day: 1 };
        let mut ordinal = 0;
        while date.year < 2050 {
            assert_eq!(date.ordinal(), ordinal);
            assert_eq!(Date::from_ordinal(ordinal), date);
            date = date.plus_days(1);
            ordinal += 1;
        }
        let day = Date::new(2027, 1, 27).unwrap();
        assert_eq!(day.short(), "Wed 27 Jan 2027");
        assert_eq!(day.full(), "Wednesday 27 January 2027");
        assert_eq!(day.compact(), "20270127");
        assert_eq!(day.minus_days(27), Date::new(2026, 12, 31).unwrap());
        assert_eq!(day.minus_days(0), day);
        assert!(!day.is_weekend());
        assert!(Date::new(2027, 1, 30).unwrap().is_weekend());
        assert!(Date::new(2027, 1, 31).unwrap().is_weekend());
        assert_eq!(Date::new(2027, 2, 29), None);
        assert_eq!(Date::new(2028, 2, 29).unwrap().weekday(), "Tuesday");
        assert_eq!(Date::new(2027, 13, 1), None);
        assert_eq!(weekday_name(WEDNESDAY), "Wednesday");
        assert_eq!(month_name(1), "January");
        assert_eq!(month_name(12), "December");
    }

    #[test]
    fn parses_and_prints() {
        let date = Date::parse("2026-12-23").unwrap();
        assert_eq!(date, Date { year: 2026, month: 12, day: 23 });
        assert_eq!(date.iso(), "2026-12-23");
        assert_eq!(date.long(), "23 December 2026");
        assert_eq!(date.month_and_year(), "December 2026");
        assert_eq!(date.rfc3339(), "2026-12-23T00:00:00Z");
        assert_eq!(Date::parse("2027-03-01").unwrap().long(), "1 March 2027");
    }

    #[test]
    fn refuses_what_no_calendar_has() {
        let bad = ["2026-02-29", "2026-13-01", "2026-00-10", "2026-04-31", "2026-1-01", "20261223", "2026-12-2x", "", "1599-01-01", "2026/12/23"];
        let mut i = 0;
        while i < bad.len() {
            assert!(Date::parse(bad[i]).is_none(), "{}", bad[i]);
            i += 1;
        }
        assert!(Date::parse("2028-02-29").is_some());
        assert!(Date::parse("2000-02-29").is_some());
        assert!(Date::parse("2100-02-29").is_none());
    }

    #[test]
    fn weekdays() {
        assert_eq!(Date::parse("1600-01-01").unwrap().weekday(), "Saturday");
        assert_eq!(Date::parse("2000-01-01").unwrap().weekday(), "Saturday");
        assert_eq!(Date::parse("2026-12-23").unwrap().weekday(), "Wednesday");
        assert_eq!(Date::parse("2027-03-01").unwrap().weekday(), "Monday");
        assert_eq!(Date::parse("2024-02-29").unwrap().weekday(), "Thursday");
    }

    #[test]
    fn ordinals_step_by_one_across_every_boundary() {
        let mut date = Date::parse("1999-12-25").unwrap();
        let mut ordinal = date.ordinal();
        let mut i = 0;
        while i < 12_000 {
            let next = date.plus_days(1);
            assert_eq!(next.ordinal(), ordinal + 1, "{}", next.iso());
            assert!(Date::parse(&next.iso()).is_some());
            assert!(date.is_before(&next));
            date = next;
            ordinal += 1;
            i += 1;
        }
        assert_eq!(date.iso(), "2032-11-01");
        assert_eq!(Date::parse("2026-12-23").unwrap().plus_days(68).iso(), "2027-03-01");
        assert_eq!(Date::parse("2026-12-23").unwrap().plus_days(0).iso(), "2026-12-23");
    }
}
