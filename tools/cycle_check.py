#!/usr/bin/env python3
"""Works out the pay-cycle tables again and compares them with the built pages.

It shares no code with the generator. It reads each pay-cycle page as a reader's tool would, from the
page's Markdown twin in the built folder, and recomputes every cell with Python's own calendar.

Usage: python tools/cycle_check.py BUILT_FOLDER
"""
import calendar
import datetime
import pathlib
import re
import sys

ONE_DAY = datetime.timedelta(days=1)
WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
# The day that the two fortnightly cycles of each weekday are counted from.
EPOCH = datetime.date(2026, 7, 1)


# The columns of each page's tables, with the year of the page left open.
COLUMNS = {
    "weekdays": [["Month", "Days", "Weekdays, Monday to Friday"]],
    "monthly-paydays": [["Monthly payday", "Months when it is a Saturday", "Months when it is a Sunday"]],
    "pay-days": [["Payday", "First payday of the year", "Paydays in the year"], ["First payday of the year", "Paydays in the year"]],
    "53-weekly-paydays": [["Financial year", "Days in the year", "53 weekly paydays if you pay on a"]],
    "27-fortnightly-paydays": [["Financial year", "Days in the year", "27 fortnightly paydays if one of your paydays is"]],
    "five-payday-months": [["Payday", "Months with five paydays", "Which months of {}"]],
    "three-pay-months": [["Your first payday of {}", "Months of {} with three paydays"]],
}


def tables(text):
    """Every pipe table of a Markdown page, as lists of rows of cells. The first row is the header."""
    found = []
    current = None
    for line in text.splitlines():
        if line.startswith("|"):
            cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
            if current is None:
                current = []
                found.append(current)
            if not all(re.fullmatch(r":?-+:?", cell) for cell in cells):
                current.append(cells)
        else:
            current = None
    return found


def financial_year(label):
    start = int(label[:4])
    return datetime.date(start, 7, 1), datetime.date(start + 1, 6, 30)


def year_span(label):
    """A financial year like 2026-27, or a calendar year like 2027, as its first and last days."""
    if "-" in label:
        return financial_year(label)
    return datetime.date(int(label), 1, 1), datetime.date(int(label), 12, 31)


def months_of(first, last):
    """The months of a span, each as its first and last days."""
    out = []
    day = first
    while day <= last:
        end = datetime.date(day.year, day.month, calendar.monthrange(day.year, day.month)[1])
        out.append((day, end))
        day = end + ONE_DAY
    return out


def words(names):
    if len(names) < 2:
        return "".join(names)
    return ", ".join(names[:-1]) + " and " + names[-1]


def days(first, last):
    day = first
    while day <= last:
        yield day
        day += ONE_DAY


def short(day):
    return f"{day.strftime('%a')} {day.day} {day.strftime('%b %Y')}"


def full(day):
    return f"{day.strftime('%A')} {day.day} {day.strftime('%B %Y')}"


def fortnightly(weekday, phase):
    """The paydays of a fortnightly cycle, without end: phase 1 starts in the first week from the epoch."""
    day = EPOCH
    while day.weekday() != weekday:
        day += ONE_DAY
    day += datetime.timedelta(days=7 * (phase - 1))
    while True:
        yield day
        day += datetime.timedelta(days=14)


def cycle_in(weekday, phase, first, last):
    out = []
    for day in fortnightly(weekday, phase):
        if day > last:
            return out
        if day >= first:
            out.append(day)


def long_date(day):
    return f"{day.day} {day.strftime('%B %Y')}"


def check_weekdays_page(label, text, problems):
    first, last = year_span(label)
    rows = tables(text)[0][1:]
    expected = []
    total = [0, 0]
    for start, end in months_of(first, last):
        length = (end - start).days + 1
        weekdays = sum(1 for day in days(start, end) if day.weekday() < 5)
        expected.append([f"{calendar.month_name[start.month]} {start.year}", str(length), str(weekdays)])
        total[0] += length
        total[1] += weekdays
    expected.append(["The whole year", str(total[0]), str(total[1])])
    if rows != expected:
        problems.append(f"weekdays-{label}: the generator has {rows}, this script {expected}")
    if total[0] != (last - first).days + 1:
        problems.append(f"weekdays-{label}: the months don't add up to the year")
    sentence = f"There are {total[1]} weekdays, Monday to Friday, from {long_date(first)} to {long_date(last)}."
    if sentence not in text:
        problems.append(f"weekdays-{label}: the answer should say: {sentence}")
    return len(rows)


def check_monthly_page(label, text, problems):
    first, last = year_span(label)
    months = months_of(first, last)
    with_years = first.month != 1

    def name(start):
        return f"{calendar.month_name[start.month]} {start.year}" if with_years else calendar.month_name[start.month]

    def on(number, wanted):
        out = []
        for start, end in months:
            if number == 0:
                day = end
            elif number <= end.day:
                day = start.replace(day=number)
            else:
                continue
            if day.weekday() in wanted:
                out.append(name(start))
        return out

    def said(number):
        if number == 0:
            return "Last day"
        ending = "th" if 11 <= number % 100 <= 13 else {1: "st", 2: "nd", 3: "rd"}.get(number % 10, "th")
        return f"{number}{ending}"

    rows = tables(text)[0][1:]
    expected = []
    for number in list(range(1, 32)) + [0]:
        expected.append([said(number), ", ".join(on(number, [5])) or "none", ", ".join(on(number, [6])) or "none"])
    if rows != expected:
        for got, wanted in zip(rows, expected):
            if got != wanted:
                problems.append(f"monthly-paydays-{label}: the generator has {got}, this script {wanted}")
        if len(rows) != len(expected):
            problems.append(f"monthly-paydays-{label}: the table has {len(rows)} rows, not {len(expected)}")
    sentence = (
        f"A monthly payday on the 15th falls on a weekend in {words(on(15, [5, 6]))}. "
        f"One on the last day of the month falls on a weekend in {words(on(0, [5, 6]))}."
    )
    if sentence not in text:
        problems.append(f"monthly-paydays-{label}: the answer should say: {sentence}")
    return len(rows)


def check_year_page(label, text, problems):
    first, last = year_span(label)
    found = tables(text)
    if len(found) != 2:
        problems.append(f"{label}: the page has {len(found)} tables, not one for weekly and one for fortnightly pay")
        return 0
    weekly_rows, fortnightly_rows = found[0][1:], found[1][1:]
    expected = []
    for index in range(7):
        paydays = [day for day in days(first, last) if day.weekday() == index]
        expected.append([WEEKDAYS[index], long_date(paydays[0]), str(len(paydays))])
    if weekly_rows != expected:
        problems.append(f"{label}: weekly pay: the generator has {weekly_rows}, this script {expected}")
    # A fortnightly cycle's first payday of the year is one of the year's first fourteen days.
    expected = []
    for offset in range(14):
        start = first + ONE_DAY * offset
        paydays = [day for day in days(start, last) if (day - start).days % 14 == 0]
        expected.append([full(start), str(len(paydays))])
    if fortnightly_rows != expected:
        problems.append(f"{label}: fortnightly pay: the generator has {fortnightly_rows}, this script {expected}")
    extra = [day for day in days(first, last)][364:]
    names = " or ".join(f"a {day.strftime('%A')}" for day in [first + ONE_DAY * i for i in range(len(extra))])
    if f"53 paydays if you pay on {names}," not in text:
        problems.append(f"{label}: the answer should say that the long weekday is {names}")
    named = [day.strftime("%A") for day in extra]
    shape = f"The year runs from {long_date(first)} to {long_date(last)}. "
    if len(named) == 1:
        shape += f"That is 365 days, or 52 weeks and one day. The extra day is a {named[0]}, so {named[0]} is the only weekday that comes 53 times."
    else:
        shape += f"It has a 29 February in it, so that is 366 days, or 52 weeks and two days. The extra days are a {named[0]} and a {named[1]}, so those two weekdays come 53 times."
    if len(named) != (2 if calendar.isleap(last.year) else 1) or shape not in text.splitlines():
        problems.append(f"{label}: the page should say: {shape}")
    return len(weekly_rows) + len(fortnightly_rows)


def long_years(text, weekly, problems, name):
    rows = tables(text)[0][1:]
    for row in rows:
        first, last = financial_year(row[0])
        length = (last - first).days + 1
        extra = [first + ONE_DAY * i for i in range(length - 364)]
        if weekly:
            # Count every weekday of the year the slow way, and keep those that come 53 times.
            counts = [0] * 7
            for day in days(first, last):
                counts[day.weekday()] += 1
            long = [WEEKDAYS[i] for i in range(7) if counts[i] == 53]
            ordered = [day.strftime("%A") for day in extra]
            if sorted(long) != sorted(ordered):
                problems.append(f"{name}: {row[0]}: the weekdays that come 53 times are {long}")
            expected = [row[0], str(length), " and ".join(ordered)]
        else:
            # Try each of the fourteen first paydays, and keep those that give 27 paydays.
            starts = []
            for offset in range(14):
                start = first + ONE_DAY * offset
                count = len(range(0, (last - start).days + 1, 14))
                if count == 27:
                    starts.append(start)
                elif count != 26:
                    problems.append(f"{name}: {row[0]}: a cycle from {start} has {count} paydays")
            expected = [row[0], str(length), " or ".join(full(day) for day in starts)]
        if row != expected:
            problems.append(f"{name}: the generator has {row}, this script {expected}")
    labels = [row[0] for row in rows]
    for a, b in zip(labels, labels[1:]):
        if int(b[:4]) != int(a[:4]) + 1:
            problems.append(f"{name}: {b} doesn't follow {a}")
    span = re.search(r"(?m)^Updated .*Applies to: Financial years from 1 July to 30 June, (\d{4}-\d{2}) to (\d{4}-\d{2}) ", text)
    if not span or [labels[0], labels[-1]] != list(span.groups()):
        problems.append(f"{name}: its years run from {labels[0]} to {labels[-1]}, and the page says that it covers {span.groups() if span else 'no years'}")
    # What the first lines say of a year is what the table says of it.
    said = re.findall(r"(\d{4}-\d{2}) (?:that|it) is ((?:an? [A-Z][a-z]+day(?: or )?)+)", text) if weekly else re.findall(r"(\d{4}-\d{2}) that means a payday on ([^.]+)\.", text)
    for label, day in said:
        row = next((row for row in rows if row[0] == label), None)
        if not row or day != (" or ".join(f"a {weekday}" for weekday in row[2].split(" and ")) if weekly else row[2]):
            problems.append(f"{name}: it says {day} of {label}, and its table has {row}")
    if not said:
        problems.append(f"{name}: its first lines give no year as an example")
    return len(rows)


def month_span(text):
    """The calendar year that a page of months is about, from its title."""
    return int(re.search(r"^# .*\b(20\d\d)\b", text, re.M).group(1))


def five_months(text, problems, name):
    year = month_span(text)
    rows = tables(text)[0][1:]
    for index, row in enumerate(rows):
        months = []
        for month in range(1, 13):
            count = sum(1 for day in range(1, calendar.monthrange(year, month)[1] + 1) if datetime.date(year, month, day).weekday() == index)
            if count == 5:
                months.append(calendar.month_name[month])
            elif count != 4:
                problems.append(f"{name}: {calendar.month_name[month]} has {count} {WEEKDAYS[index]}s")
        expected = [WEEKDAYS[index], str(len(months)), ", ".join(months)]
        if row != expected:
            problems.append(f"{name}: the generator has {row}, this script {expected}")
    if len(rows) != 7:
        problems.append(f"{name}: the table has {len(rows)} rows")
    return len(rows)


def three_months(text, problems, name):
    year = month_span(text)
    first, last = datetime.date(year, 1, 1), datetime.date(year, 12, 31)
    rows = tables(text)[0][1:]
    expected_rows = []
    for index in range(7):
        pair = []
        for phase in (1, 2):
            paydays = cycle_in(index, phase, first, last)
            months = [calendar.month_name[month] for month in range(1, 13) if sum(1 for day in paydays if day.month == month) == 3]
            for month in range(1, 13):
                count = sum(1 for day in paydays if day.month == month)
                if count not in (2, 3):
                    problems.append(f"{name}: a cycle has {count} paydays in {calendar.month_name[month]}")
            if paydays[0].weekday() != index or paydays[0] > first + ONE_DAY * 13:
                problems.append(f"{name}: {paydays[0]} isn't the first payday of the year for a cycle")
            pair.append((paydays[0], [full(paydays[0]), ", ".join(months)]))
        pair.sort()
        expected_rows.extend(row for _, row in pair)
    if rows != expected_rows:
        for got, expected in zip(rows, expected_rows):
            if got != expected:
                problems.append(f"{name}: the generator has {got}, this script {expected}")
        if len(rows) != len(expected_rows):
            problems.append(f"{name}: the table has {len(rows)} rows, not {len(expected_rows)}")
    # The page's first lines give the months of two cycles in words.
    answers = {row[0]: words(row[1].split(", ")) for row in expected_rows}
    said = re.findall(r"is ([A-Z][a-z]+ \d+ [A-Z][a-z]+ \d{4}), (?:the months with three|they) are ([A-Za-z, ]+)\.", text)
    if len(said) < 2:
        problems.append(f"{name}: its first lines give {len(said)} cycles as examples, not two")
    for day, months in said:
        if answers.get(day) != months:
            problems.append(f"{name}: it says that the cycle from {day} has three paydays in {months}, and this script has {answers.get(day)}")
    return len(rows)


def main():
    built = pathlib.Path(sys.argv[1])
    problems = []
    cells = 0
    pages = 0
    folder = built / "pay-cycles"
    for path in sorted(folder.glob("*/index.md")):
        name = path.parent.name
        text = path.read_text()
        if not tables(text):
            problems.append(f"{name}: the page has no table")
            continue
        pages += 1
        kind = name if name in COLUMNS else re.sub(r"-\d{4}(?:-\d{2})?$", "", name)
        about = name.removeprefix(kind).lstrip("-")
        columns = [[title.format(about) for title in table] for table in COLUMNS.get(kind, [])]
        if [table[0] for table in tables(text)] != columns:
            problems.append(f"{name}: its tables have the columns {[table[0] for table in tables(text)]}, and should have {columns}")
        year = re.fullmatch(r"(pay-days|weekdays|monthly-paydays)-(\d{4}(?:-\d{2})?)", name)
        if year and year.group(1) == "pay-days":
            cells += check_year_page(year.group(2), text, problems)
        elif year and year.group(1) == "weekdays":
            cells += check_weekdays_page(year.group(2), text, problems)
        elif year:
            cells += check_monthly_page(year.group(2), text, problems)
        elif name == "53-weekly-paydays":
            cells += long_years(text, True, problems, name)
        elif name == "27-fortnightly-paydays":
            cells += long_years(text, False, problems, name)
        elif name.startswith("five-payday-months-"):
            cells += five_months(text, problems, name)
        elif name.startswith("three-pay-months-"):
            cells += three_months(text, problems, name)
        else:
            problems.append(f"{name}: this script doesn't know how to check the page, so it can't be published")
    if pages == 0:
        problems.append("no pay-cycle page was found")
    for problem in problems[:40]:
        print("PROBLEM:", problem)
    print(f"{pages} pay-cycle pages and {cells} rows checked; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
