"""The public holidays that two laws fix, worked out rule by rule.

The table's rows for the Northern Territory and Tasmania rest on their Acts, which give rules and no
dates. Each rule stands here in the Act's own words beside the days that it fixes. `read_source.py rows`
looks for those words in the kept copy of the Act, and then compares the days with the table.
"""
import datetime
import shutil
import subprocess

DAY = datetime.timedelta(1)
MONDAY, TUESDAY, SATURDAY, SUNDAY = 0, 1, 5, 6


def easter_sunday(year):
    """The Gregorian rule, as it is given in many almanacs."""
    a, b, c = year % 19, year // 100, year % 100
    d, e, f = b // 4, b % 4, (b + 8) // 25
    g = (b - f + 1) // 3
    h = (19 * a + b - d - g + 15) % 30
    i, k = c // 4, c % 4
    l = (32 + 2 * e + 2 * i - h - k) % 7
    m = (a + 11 * h + 22 * l) // 451
    n = h + l - 7 * m + 114
    return datetime.date(year, n // 31, n % 31 + 1)


def after(day, weekday):
    """The first such weekday after the day."""
    day += DAY
    while day.weekday() != weekday:
        day += DAY
    return day


def nth_monday(year, month, n):
    return after(datetime.date(year, month, 1) - DAY, MONDAY) + 7 * (n - 1) * DAY


def also(day, moves):
    """The day itself, and another one if it falls on one of the given weekdays."""
    return [day] + ([after(day, moves[day.weekday()])] if day.weekday() in moves else [])


def instead(day, moves):
    """The day itself, or another one if it falls on one of the given weekdays."""
    return [after(day, moves[day.weekday()])] if day.weekday() in moves else [day]


WEEKEND = {SATURDAY: MONDAY, SUNDAY: MONDAY}


def northern_territory(year):
    """Public Holidays Act 1981, Schedule 2."""
    easter = easter_sunday(year)
    boxing = datetime.date(year, 12, 26)
    return [
        ("1 January (New Year's Day) and, if that day falls on a Saturday or Sunday, the following Monday", also(datetime.date(year, 1, 1), WEEKEND)),
        ("26 January (Australia Day) or, if that day falls on a Saturday or a Sunday, the following Monday", instead(datetime.date(year, 1, 26), WEEKEND)),
        ("Good Friday", [easter - 2 * DAY]),
        ("The Saturday following Good Friday", [easter - DAY]),
        ("The Sunday following Good Friday", [easter]),
        ("The Monday following Good Friday", [easter + DAY]),
        ("25 April (Anzac Day) or, if that day falls on a Sunday, the following Monday", instead(datetime.date(year, 4, 25), {SUNDAY: MONDAY})),
        ("The first Monday in May (May Day)", [nth_monday(year, 5, 1)]),
        ("The second Monday in June", [nth_monday(year, 6, 2)]),
        ("The first Monday in August (Picnic Day)", [nth_monday(year, 8, 1)]),
        ("24 December (Christmas Eve) from 7.00 pm to midnight", [datetime.date(year, 12, 24)]),
        ("25 December (Christmas Day) and, if that day falls on a Saturday or Sunday, the following Monday", also(datetime.date(year, 12, 25), WEEKEND)),
        ("26 December (Boxing Day) and: (a) if that day falls on a Saturday - the following Monday; or (b) if that day falls on a Sunday or Monday - the following Tuesday", also(boxing, {SATURDAY: MONDAY, SUNDAY: TUESDAY, MONDAY: TUESDAY})),
        ("31 December (New Year's Eve) from 7.00 pm to midnight", [datetime.date(year, 12, 31)]),
    ]


def tasmania(year):
    """Statutory Holidays Act 2000, section 4: the holidays of the whole State."""
    easter = easter_sunday(year)
    christmas = datetime.date(year, 12, 25)
    return [
        ("New Year's Day (1 January), unless that day falls on a Saturday or Sunday, in which case the Monday following New Year's Day", instead(datetime.date(year, 1, 1), WEEKEND)),
        ("Australia Day (26 January), unless that day falls on a Saturday or Sunday, in which case the following Monday", instead(datetime.date(year, 1, 26), WEEKEND)),
        ("the second Monday in March, known as Eight Hours Day or Labour Day", [nth_monday(year, 3, 2)]),
        ("Good Friday;", [easter - 2 * DAY]),
        # Put in by Act No. 18 of 2026, from 9 October 2026.
        ("Easter Sunday;", [easter] if year >= 2027 else []),
        ("Easter Monday;", [easter + DAY]),
        ("Anzac Day (25 April);", [datetime.date(year, 4, 25)]),
        ("the second Monday in June, for the anniversary of the birthday of the Sovereign", [nth_monday(year, 6, 2)]),
        ("Christmas Day (25 December);", [christmas]),
        ("if Christmas Day falls on a Saturday, the Monday following Christmas Day", [after(christmas, MONDAY)] if christmas.weekday() == SATURDAY else []),
        ("if Christmas Day falls on a Sunday, the Tuesday following Christmas Day", [after(christmas, TUESDAY)] if christmas.weekday() == SUNDAY else []),
        ("Boxing Day (26 December), unless that day falls on a Saturday or Sunday, in which case -(i) the Monday following Boxing Day, if that day falls on a Saturday; or(ii) the Tuesday following Boxing Day, if that day falls on a Sunday", instead(datetime.date(year, 12, 26), {SATURDAY: MONDAY, SUNDAY: TUESDAY})),
    ]


LAWS = {"nt-holidays": northern_territory, "tas-holidays": tasmania}


def days(key, first, last):
    """Each day of a span that the law fixes, with the words that fix it."""
    found = {}
    for year in range(first.year, last.year + 1):
        for words, fixed in LAWS[key](year):
            for day in fixed:
                if first <= day <= last:
                    found.setdefault(day, words)
    return found


def text_of_pdf(path):
    """The words of a PDF, if the machine has the program that reads them; otherwise nothing."""
    if not shutil.which("pdftotext"):
        return None
    return subprocess.run(["pdftotext", "-layout", str(path), "-"], check=True, capture_output=True, text=True).stdout
