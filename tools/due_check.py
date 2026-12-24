"""Checks a built site's due dates against a second, separate calculation.

This script shares no code with the generator. It reads the same table of public holidays, works out
every due date again with Python's own calendar, and compares the result with the data files and the
calendar feeds that the generator wrote. It also checks the generator's weekdays against Python's.

Usage: python tools/due_check.py SITE_FOLDER BUILT_FOLDER
"""
import csv
import datetime
import json
import pathlib
import re
import sys

import icalendar

ONE_DAY = datetime.timedelta(days=1)


def settings(path):
    found = {}
    for line in path.read_text().splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            key, _, value = line.partition(":")
            found[key.strip()] = value.strip()
    return found


def read_holidays(site, problems):
    """The settings, the rows of the table of holidays, and how each weekday with a holiday stands to a
    count: certainly out of it, counted, or possibly out of it."""
    conf = settings(site / "kernel.conf")
    with open(site / conf["holidays"], newline="") as handle:
        holidays = list(csv.DictReader(handle))

    # The Tax Office's own table of public holidays, once kernel.conf says that it has been read: the
    # first and last days that it covers. Inside them every weekday row says whether that table has
    # the day, and outside them no row says anything of it.
    words = conf.get("ato_table", "none").split()
    covered = None
    if len(words) == 4:
        covered = (datetime.date.fromisoformat(words[0]), datetime.date.fromisoformat(words[1]))
    elif words != ["none"]:
        sys.exit(f"kernel.conf: ato_table is '{conf.get('ato_table')}', which this script doesn't know")

    by_day = {}
    for row in holidays:
        day = datetime.date.fromisoformat(row["date"])
        if row["weekday"] != day.strftime("%A"):
            problems.append(f"the table of holidays: {day} is a {day.strftime('%A')}, not a {row['weekday']}")
        mark = row.get("ato_table") or ""
        # A holiday for part of a State bears on no count, and nor does one on a weekend.
        bears = row["scope"] != "part" and day.weekday() < 5
        inside = covered is not None and covered[0] <= day <= covered[1]
        if bears and inside:
            if mark not in ("listed", "unlisted"):
                problems.append(f"the table of holidays: {day} {row['jurisdiction']}: the last field should be listed or unlisted, not '{mark}'")
        elif mark:
            problems.append(f"the table of holidays: {day} {row['jurisdiction']}: the last field should be empty, not '{mark}'")
        if bears:
            by_day.setdefault(day, []).append(row)

    # How a weekday with a holiday stands to a count:
    #   certain  - out of every count: a holiday for the whole of a State and the whole of the day that has
    #              been read on its list (a drafted row is counted as read, and the generator publishes
    #              nothing from it), or a day that the Tax Office's table has;
    #   counted  - a business day: the Tax Office's table covers the day and doesn't have it, and every
    #              holiday on it is in doubt for its reach or its hours, with none merely expected;
    #   possible - everything else: out of the count on the latest reading alone.
    certain = set()
    possible = set()
    counted = set()
    for day, rows in by_day.items():
        marks = {row.get("ato_table") or "" for row in rows}
        if len(marks) != 1:
            problems.append(f"the table of holidays: the rows of {day} disagree about the Tax Office's table")
            possible.add(day)
            continue
        mark = marks.pop()
        whole_and_read = any(row["scope"] == "whole" and row["status"] != "expected" for row in rows)
        some_read = any(row["status"] != "expected" for row in rows)
        some_expected = any(row["status"] == "expected" for row in rows)
        if whole_and_read:
            # Its own list and the Tax Office's table disagree: neither is chosen.
            (possible if mark == "unlisted" else certain).add(day)
        elif mark == "listed" and some_read:
            certain.add(day)
        elif mark == "unlisted" and not some_expected:
            counted.add(day)
        else:
            possible.add(day)
    return conf, holidays, by_day, certain, possible, counted


def words_for(rows, is_open):
    """What has to be said of each holiday of a day, by its name and its place: that its own list doesn't
    have it yet, that it is for part of the day, and how the day stands if the Tax Office's table or nothing
    settles it."""
    whole_and_read = any(row["scope"] == "whole" and row["status"] != "expected" for row in rows)
    found = {}
    for row in rows:
        mark, notes = row.get("ato_table") or "", set()
        if row["status"] == "expected":
            notes = {"expected", "not settled"} if is_open else {"expected"}
        elif is_open and whole_and_read:
            notes = {"not in the Tax Office's table"}
        else:
            if row["scope"] == "part-day":
                notes.add("part of the day")
            if is_open:
                notes.add("not settled")
            elif mark == "listed" and not whole_and_read:
                notes.add("in the Tax Office's table")
        found[row["name"], row["jurisdiction"]] = notes
    return found


PLACES = ("ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA")


def words_of(text):
    """What a text says of the holidays of a day, such as `Labour Day (ACT, expected); Labour Day (NSW and
    SA)`, in the same form. A holiday without a place is one that every State and Territory has."""
    found = {}
    for name, inside in re.findall(r"([^;,()]+)(?: \(([^()]*)\))?(?:[;,] |$)", text):
        parts = re.split(r", | and ", inside)
        for place in [part for part in parts if part in PLACES] or PLACES:
            found[name, place] = {part for part in parts if part and part not in PLACES}
    return found


def only_listed(rows):
    """Whether a day that is out of a count is out only because the Tax Office's table has it: no list that was
    read has a holiday on it for the whole of a State or Territory."""
    return not any(row["scope"] == "whole" and row["status"] != "expected" for row in rows)


def holidays_of(site):
    """For page_check.py: the days that are out of a count, those that may be, those that the Tax Office's
    table makes business days, for each day's holidays the places that keep them, what has to be said of each,
    and the days that are out of a count only because that table has them."""
    _conf, _holidays, by_day, certain, possible, counted = read_holidays(site, [])
    places = {day: {row["name"]: [other["jurisdiction"] for other in rows if other["name"] == row["name"]] for row in rows} for day, rows in by_day.items()}
    by_table = {day for day in certain if only_listed(by_day[day])}
    return certain, possible, counted, places, {day: words_for(rows, day in possible) for day, rows in by_day.items()}, by_table


def days_in(note, payday):
    """The days that an event's note names, such as `Fri 25 Dec: Christmas Day`, with what it says of each.
    A day is the first of its date after the payday. A weekday that isn't the day's own finds nothing."""
    found = {}
    parts = re.split(r"\b((?:Mon|Tue|Wed|Thu|Fri|Sat|Sun) \d{1,2} (?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)): ", note)
    for words, said in zip(parts[1::2], parts[2::2]):
        near = [day for day in (payday + ONE_DAY * i for i in range(1, 60)) if f"{day.strftime('%a')} {day.day} {day.strftime('%b')}" == words]
        found[near[0] if near else words] = words_of(said.partition(".")[0].removesuffix("; "))
    return found


# What an event's note may say after its first sentences, with the holidays' names left open.
NOTE = re.compile(
    r"(?: Holidays skipped in the count: (?P<skipped>[^.]+)\.)?"
    r"(?: Not settled as (?P<open>a holiday, and counted as a business day|holidays, and counted as business days) here: (?P<days>[^.]+)\."
    r" If (?P<which>that day|any of those days) turns out not to be a business day, the count ends later, on (?P<last>[^.]+) at the latest\.)?"
)
# What the calendar of days that aren't business days says of a day: of one that is settled, of one that only the
# Tax Office's table settles, and of one that isn't.
OUT = (
    "Not a business day for super: ",
    "A public holiday for the whole of a State or Territory. A count of business days for Payday Super skips today for every employer in Australia.",
)
LISTED = (
    "Not a business day for super: ",
    "The Tax Office's table of public holidays has today. A count of business days for Payday Super skips it for every employer in Australia.",
)
OPEN = (
    "May not be a business day for super: ",
    "It isn't settled whether this holiday takes today out of a count of business days. A count that treats today as a business day ends no later than one that doesn't.",
)
# The calendar files for monthly pay, by name, and which day of a month each is for.
MONTHLY = {"monthly-15th": "15th", "monthly-last-day": "last day"}
# The last event of a calendar file.
ENDS = (
    "This calendar has no more super due dates",
    "The file has no date for the payday of {} or for any later one. Later dates are added once every State and Territory has published its public holidays for them. If you imported the file, get it again from the site; if you subscribed to it, the later dates appear by themselves.",
)


def check_note(note, payday, ends, certain, possible, wanted_words):
    """What an event's note says of its count: the settled holidays that it skips, the days that it counts
    though they aren't settled, and the last day that the count can end on."""
    first, last = ends[:2]
    opening = f"Today is the due date for super on the payday of {payday.strftime('%A')} {payday.day} {payday.strftime('%B %Y')}: 7 business days after payday. The date is the day by which the fund has to have received the money, not the day by which it has to be sent."
    if not note.startswith(opening):
        return f"its note doesn't start with '{opening}'"
    settled = {day: wanted_words[day] for day in certain if payday < day <= first and day.weekday() < 5}
    unsettled = {day: wanted_words[day] for day in possible if payday < day <= first and day.weekday() < 5}
    found = NOTE.fullmatch(note.removeprefix(opening))
    if not found:
        return f"its note goes on with words that this script doesn't know: '{note.removeprefix(opening)}'"
    if days_in(found["skipped"] or "", payday) != settled:
        return f"its note has '{found['skipped']}' for the holidays of {sorted(map(str, settled))}"
    if days_in(found["days"] or "", payday) != unsettled:
        return f"its note has '{found['days']}' for the unsettled days {sorted(map(str, unsettled))}"
    if first == last:
        return "its note has a later date, and the count has one end" if found["last"] else None
    wanted = f"{last.strftime('%A')} {last.day} {last.strftime('%B %Y')}"
    if found["last"] != wanted:
        return f"its note has {found['last']} as the last day that the count can end on, and it is {wanted}"
    one = len(unsettled) == 1
    if found["open"].startswith("a holiday") != one or (found["which"] == "that day") != one:
        return f"its note speaks of {len(unsettled)} unsettled days in the wrong number"
    return None


def main():
    site = pathlib.Path(sys.argv[1])
    built = pathlib.Path(sys.argv[2])
    problems = []
    conf, holidays, by_day, certain, possible, counted = read_holidays(site, problems)
    wanted_words = {day: words_for(rows, day in possible) for day, rows in by_day.items()}

    def check_words(where, day, text):
        if words_of(text) != wanted_words.get(day):
            problems.append(f"{where}: {day}: it says '{text}', and the table of holidays has {wanted_words.get(day)}")

    def after(start, count, skip):
        day = start
        while count:
            day += ONE_DAY
            if day.weekday() < 5 and day not in skip:
                count -= 1
        return day

    checked = 0
    first = datetime.date.fromisoformat(conf["paydays_first"])
    last = datetime.date.fromisoformat(conf["paydays_last"])
    expected = {}
    day = first
    while day <= last:
        expected[day] = (
            after(day, 7, certain),
            after(day, 7, certain | possible),
            after(day, 20, certain),
            after(day, 20, certain | possible),
        )
        day += ONE_DAY

    seen = set()
    for path in sorted((built / "data").glob("payday-super-due-dates-*.csv")):
        with open(path, newline="") as handle:
            for row in csv.DictReader(handle):
                payday = datetime.date.fromisoformat(row["payday"])
                seen.add(payday)
                got = tuple(
                    datetime.date.fromisoformat(row[name])
                    for name in (
                        "due_7_business_days",
                        "due_7_if_unsettled_days_are_holidays",
                        "due_20_business_days",
                        "due_20_if_unsettled_days_are_holidays",
                    )
                )
                if got != expected.get(payday):
                    problems.append(f"{path.name}: {payday}: the generator has {got}, this script {expected.get(payday)}")
                if row["weekday"] != payday.strftime("%A"):
                    problems.append(f"{path.name}: {payday} is a {payday.strftime('%A')}, not a {row['weekday']}")
                for column, days in (("holidays_skipped_in_7", certain), ("unsettled_days_in_7", possible)):
                    between = sorted(d for d in days if payday < d <= got[1] and d.weekday() < 5)
                    if row[column] != " ".join(d.isoformat() for d in between):
                        problems.append(f"{path.name}: {payday}: {column} is '{row[column]}', and this script has {[str(d) for d in between]}")
                checked += 1
        # The JSON file has to say the same as the CSV file.
        with open(path, newline="") as handle:
            rows = list(csv.reader(handle))
        document = json.loads(path.with_suffix(".json").read_text())
        if document["columns"] != rows[0] or document["rows"] != rows[1:]:
            problems.append(f"{path.with_suffix('.json').name} differs from {path.name}")
    if seen != set(expected):
        problems.append(f"{len(set(expected) - seen)} paydays are missing from the data files, and {len(seen - set(expected))} are extra")

    listed = {}
    with open(built / "data" / "non-business-days.csv", newline="") as handle:
        for row in csv.DictReader(handle):
            day = datetime.date.fromisoformat(row["date"])
            listed[day] = row["business_day"]
            if row["weekday"] != day.strftime("%A"):
                problems.append(f"non-business-days.csv: {day} is a {day.strftime('%A')}, not a {row['weekday']}")
            check_words("non-business-days.csv", day, row["holidays"])
    weekdays_out = {d: ("no" if d in certain else "not settled") for d in (certain | possible) if d.weekday() < 5}
    if listed != weekdays_out:
        problems.append(f"non-business-days.csv differs: {sorted(set(listed) ^ set(weekdays_out))}")
    if counted & set(listed):
        problems.append(f"non-business-days.csv has days that are counted as business days: {sorted(counted & set(listed))}")

    # The published copy of the table of holidays has to be the table itself, row for row.
    with open(built / "data" / "public-holidays.csv", newline="") as handle:
        published = list(csv.DictReader(handle))
    if published != holidays:
        problems.append("data/public-holidays.csv differs from the table of holidays that it was made from")
    # And so has the published record of sources, in the columns that it shares with the record.
    with open(built / "data" / "sources.csv", newline="") as handle:
        published = list(csv.DictReader(handle))
    with open(site / "sources.csv", newline="") as handle:
        kept = list(csv.DictReader(handle))
    if [row["key"] for row in published] != [row["key"] for row in kept] or any(row[name] != other[name] for row, other in zip(published, kept) for name in row if name in other):
        problems.append("data/sources.csv differs from the record of sources that it was made from")

    # Each weekday has a weekly calendar and one for each of its two fortnights, which start with its first two
    # dates that the tables have.
    wanted = {"non-business-days"}
    for day in (first + ONE_DAY * i for i in range(14)):
        weekday = day.strftime("%A").lower()
        wanted |= {f"weekly-{weekday}", f"fortnightly-{weekday}-from-{day}"}
    wanted |= set(MONTHLY)
    names = {path.stem for path in (built / "calendars").glob("*")}
    if names != wanted:
        problems.append(f"the calendar files should have {sorted(wanted - names)}, and shouldn't have {sorted(names - wanted)}")
    feeds = 0
    events = 0
    for path in sorted((built / "calendars").glob("*.ics")):
        feeds += 1
        raw = path.read_bytes()
        for line in raw.split(b"\r\n"):
            if len(line) > 75:
                problems.append(f"{path.name}: a line is longer than 75 bytes")
                break
        calendar = icalendar.Calendar.from_ical(raw)
        kind, _, rest = path.stem.partition("-")
        weekday, _, anchor = rest.partition("-from-")
        title = "Days that are not business days for Payday Super" if path.stem == "non-business-days" else f"Super due dates: paid {kind} on {weekday.capitalize()}s"
        if anchor:
            title += f" from {datetime.date.fromisoformat(anchor).strftime('%-d %B %Y')}"
        if path.stem in MONTHLY:
            title = f"Super due dates: paid on the {MONTHLY[path.stem]} of each month"
        if str(calendar["X-WR-CALNAME"]) != title:
            problems.append(f"{path.name}: it is called '{calendar['X-WR-CALNAME']}', and should be '{title}'")
        if path.name == "non-business-days.ics":
            days = {}
            for event in calendar.walk("VEVENT"):
                events += 1
                start = event["DTSTART"].dt
                days[start] = str(event["SUMMARY"])
                title, note = OPEN if weekdays_out.get(start) != "no" else LISTED if only_listed(by_day[start]) else OUT
                if not days[start].startswith(title) or str(event["DESCRIPTION"]) != note:
                    problems.append(f"{path.name}: {start} is described as '{days[start]}', with the note '{event['DESCRIPTION']}'")
                if event["DTEND"].dt != start + ONE_DAY:
                    problems.append(f"{path.name}: the event on {start} doesn't last one day")
            if set(days) != set(weekdays_out):
                problems.append(f"{path.name}: its days differ from the holiday table's: {sorted(set(days) ^ set(weekdays_out))}")
            for day, summary in days.items():
                check_words(path.name, day, summary.partition(": ")[2])
            continue
        paydays = []
        ends = []
        for event in calendar.walk("VEVENT"):
            events += 1
            uid = str(event["UID"])
            if uid.startswith("ends-"):
                ends.append((event["DTSTART"].dt, str(event["SUMMARY"]), str(event["DESCRIPTION"])))
                continue
            payday = datetime.date.fromisoformat(uid.split("-due-")[0].removeprefix("payday-"))
            paydays.append(payday)
            start = event["DTSTART"].dt
            if start != expected[payday][0]:
                problems.append(f"{path.name}: payday {payday}: the event is on {start}, not {expected[payday][0]}")
            if event["DTEND"].dt != start + ONE_DAY:
                problems.append(f"{path.name}: payday {payday}: the event doesn't last one day")
            summary = f"Super in the fund by today (payday {payday.strftime('%a')} {payday.day} {payday.strftime('%b %Y')})"
            if str(event["SUMMARY"]) != summary:
                problems.append(f"{path.name}: payday {payday}: the event is called '{event['SUMMARY']}', not '{summary}'")
            wrong = check_note(str(event["DESCRIPTION"]), payday, expected[payday], certain, possible, wanted_words)
            if wrong:
                problems.append(f"{path.name}: payday {payday}: {wrong}")
            if not str(event["URL"]).endswith(f"/{payday.strftime('%Y-%m')}/#payday-{payday}"):
                problems.append(f"{path.name}: payday {payday}: its link is {event['URL']}")
        name = path.stem
        if name in MONTHLY:
            # Every such day that the tables cover, and then the first that they don't.
            days = [first + ONE_DAY * i for i in range((last - first).days + 63)]
            on = [day for day in days if (day.day == 15 if name == "monthly-15th" else (day + ONE_DAY).day == 1)]
            after = [day for day in on if day > last][0]
            if paydays != [day for day in on if day <= last]:
                problems.append(f"{path.name}: its paydays aren't each {MONTHLY[name]} of a month from {first} to {last}")
            if ends != [(after, ENDS[0], ENDS[1].format(after.strftime("%A %-d %B %Y")))]:
                problems.append(f"{path.name}: it says that it ends on {ends}, and its first payday without a date is {after}")
            continue
        step = 7 if name.startswith("weekly-") else 14
        weekday = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"].index(name.split("-")[1])
        if any(p.weekday() != weekday for p in paydays):
            problems.append(f"{path.name}: a payday is on the wrong weekday")
        if any((b - a).days != step for a, b in zip(paydays, paydays[1:])):
            problems.append(f"{path.name}: the paydays are not {step} days apart")
        if paydays and (paydays[0] - first).days >= step + (7 if step == 14 else 0) or paydays and (last - paydays[-1]).days >= step:
            problems.append(f"{path.name}: the feed doesn't span the range of paydays")
        # The file says where it ends, on the first payday that it has no date for.
        after = paydays[-1] + ONE_DAY * step if paydays else None
        if not after or ends != [(after, ENDS[0], ENDS[1].format(after.strftime("%A %-d %B %Y")))]:
            problems.append(f"{path.name}: it says that it ends on {ends}, and its first payday without a date is {after}")
        if step == 14 and "-from-" in name and paydays[0].isoformat() != name.split("-from-")[1]:
            problems.append(f"{path.name}: the first payday isn't the day in the file's name")

    for problem in problems[:40]:
        print("PROBLEM:", problem)
    print(f"{checked} paydays, {len(weekdays_out)} weekday holidays, {feeds} calendar files and {events} events checked; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
