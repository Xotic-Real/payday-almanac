#!/usr/bin/env python3
"""Works out again every due date that a reader sees on a page, and compares.

`due_check.py` does this for the data files and the calendar files. This script does it for the pages
themselves: each table, each date that a page's source asks for with a placeholder, and the example in the
first lines of each month's and each weekday's page. It reads a page from its Markdown twin in the built folder,
and then looks that the HTML page has the same tables, and a name for each payday's row in the table of
its month. It shares no code with the generator.

A page outside /pay-cycles/ can have no table that this script doesn't know, so that a new one can't be
published unchecked. (`cycle_check.py` does the same for /pay-cycles/.)

It also holds each page to every word of the source that it was made from, each month's and each weekday's
page to being about its own month or weekday, each page's list of sources to the record of them, and each page
to the sentences in `page_words.py`: what the site says of the rule, and the limits that it owns up to.

Usage: python tools/page_check.py SITE_FOLDER BUILT_FOLDER
"""
import csv
import datetime
import html
import html.parser
import json
import pathlib
import re
import sys

import page_words
from cycle_check import EPOCH, ONE_DAY, WEEKDAYS, cycle_in, financial_year, full, long_date, short, tables, words
from due_check import holidays_of, settings, words_of

DUE = ["Payday", "Super in the fund by", "Holidays skipped"]
TWENTY = ["Payday", "20 business days after payday"]
COUNT = ["Day", "How it counts"]
FIRST = ["Payday", "Last day for its super", "Why"]
HOLIDAYS = ["date", "weekday", "jurisdiction", "name", "scope", "status", "source"]
WEEKDAY = ["Payday", "Last of 7 business days", "Last of 20 business days"]
SKIPPED = ["Weekday", "Public holiday", "A business day for Payday Super?"]
SHORT_DAY = r"(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun) \d{1,2} (?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) \d{4}"
FULL_DAY = rf"(?:{'|'.join(WEEKDAYS)}) \d{{1,2}} [A-Z][a-z]+ \d{{4}}"


def day_of(text, form="%a %d %b %Y"):
    """A day as it is printed. The weekday has to be the day's own."""
    try:
        day = datetime.datetime.strptime(text, form).date()
    except ValueError:
        return None
    return day if day.strftime("%a") == text[:3] else None


class Rule:
    """The rule, from the table of holidays alone."""

    def __init__(self, site):
        self.certain, self.possible, self.counted, self.places, self.words, self.by_table = holidays_of(site)
        # Every day that the pages name, with those that are business days though a State has a holiday.
        self.named_days = sorted(self.certain | self.possible | self.counted)
        conf = settings(site / "kernel.conf")
        self.first, self.last, self.start, self.end = (datetime.date.fromisoformat(conf[key]) for key in ("paydays_first", "paydays_last", "holidays_first", "holidays_last"))
        self.table_read = conf.get("ato_table", "none") != "none"
        # The table itself, which one page shows in full.
        with open(site / conf["holidays"], newline="") as handle:
            self.header, *self.rows = csv.reader(handle)

    def after(self, start, count, latest=False):
        skip = self.certain | self.possible if latest else self.certain
        day = start
        while count:
            day += ONE_DAY
            if day.weekday() < 5 and day not in skip:
                count -= 1
        return day

    def both(self, start, count):
        return self.after(start, count), self.after(start, count, latest=True)

    def settled(self, start, count):
        first, last = self.both(start, count)
        return first if first == last else None

    def named(self, day):
        """The holidays of a day, each with the places that keep it unless every one of them does."""
        if len(self.places[day]) == 1 and all(len(places) == 8 for places in self.places[day].values()):
            return list(self.places[day])
        return [f"{name} ({words(places)})" for name, places in self.places[day].items()]


def check_ends(rule, rows, count, say):
    """The second column of a table: the date or dates that `count` business days after payday end on."""
    paydays = []
    for payday, cell in ((day_of(row[0]), row[1]) for row in rows):
        paydays.append(payday)
        if payday is None:
            say(f"a row beside '{cell}' doesn't start with a day")
            continue
        first, last = rule.both(payday, count)
        wanted = short(first) if first == last else f"{short(first)} (maybe {short(last)})"
        if cell != wanted:
            say(f"payday {payday}, {count} business days: the page has '{cell}', this script '{wanted}'")
    return paydays


def check_due(rule, rows, say):
    paydays = check_ends(rule, rows, 7, say)
    for payday, row in zip(paydays, rows):
        if payday is None:
            continue
        end = rule.after(payday, 7, latest=True)
        between = [day for day in sorted(rule.certain | rule.possible) if payday < day <= end]
        wanted = ", ".join(f"{day.day} {day.strftime('%b')}{'' if day in rule.certain else '?'}" for day in between)
        if row[2] != wanted:
            say(f"payday {payday}: the page says that the count skips '{row[2]}', this script '{wanted}'")
    return paydays


def check_list(rule, days, text, say):
    """The list under a month's table, which has the names of the days that its counts pass: each of them once
    and in order, with each holiday's name and places, and with a word on those that a list doesn't have yet or
    that aren't settled."""
    end = rule.after(days[-1], 20, latest=True)
    wanted = [day for day in rule.named_days if days[0] < day <= end and day.weekday() < 5]
    printed = [(day_of(day, "%A %d %B %Y"), said) for day, said in re.findall(r"^- \*\*([A-Z][a-z]+ \d+ [A-Z][a-z]+ \d{4})\*\*: (.+)$", text, re.M)]
    if [day for day, _ in printed] != wanted:
        say(f"the list of days that its counts skip has {[str(day) for day, _ in printed]}, and this script {[str(day) for day in wanted]}")
        return
    for day, said in printed:
        if day in rule.counted:
            # A day that looks like a holiday and is counted: the reader is told why.
            start, end = "counted as a business day. ", " isn't in the Tax Office's table of public holidays, which covers this day."
            if not said.startswith(start) or not said.endswith(end):
                say(f"the list says of {day} '{said}', which should start with '{start}' and end with '{end}'")
            said = said.removeprefix(start).removesuffix(end)
        if words_of(said) != rule.words[day]:
            say(f"the list says of {day} '{said}', and the table of holidays has {rule.words[day]}")
    explained = "\nWhere a State or Territory is marked \"expected\", its own list doesn't have the day as it stands here." in text
    if explained != any("expected" in notes for day in wanted for notes in rule.words[day].values()):
        say("it explains what \"expected\" means and doesn't use it, or uses it and doesn't explain it")


def check_sources(text, record, lists, say):
    """The list of sources under a page: each by its name, its address and the day that it was read, as the
    record has them, and the first day by which one of them is to be read again."""
    section = text.partition("\n## Sources\n")[2].partition("\n## ")[0]
    if not section or not any(row["read"] for row in record):
        return
    cited = [row for row in record if row["key"] in lists] if "The public holidays come from " in section else []
    for item in re.findall(r"^\d+\. (.+)$", section, re.M):
        rows = [row for row in record if row["read"] and item == f"[{row['title']} ({row['publisher']})]({row['address']}), read {long_date(datetime.date.fromisoformat(row['read']))}"]
        if len(rows) != 1:
            say(f"the source '{item}' isn't in the record as it stands here")
        cited += rows
    if cited:
        read, again = (long_date(datetime.date.fromisoformat(min(row[key] for row in cited))) for key in ("read", "again"))
        if f"To be read again by {again}: after that day, treat what this page says as unconfirmed." not in section:
            say(f"it should say that its sources are to be read again by {again}")
        if f" · Checked against its sources on {read} · " not in text:
            say(f"it should say that it was checked against its sources on {read}")


def check_record(text, record, say):
    """The page that shows the whole record, a line for each source."""
    for row in record:
        wanted = f"- {row['publisher']}: [{row['title']}]({row['address']})."
        if row["read"]:
            wanted += f" Read on {long_date(datetime.date.fromisoformat(row['read']))}"
            wanted += f", in [this copy of the text]({row['document']})" if row["document"] else ""
            wanted += f". The SHA-256 of what was read starts `{row['sha256'][:16]}`. To be read again by {long_date(datetime.date.fromisoformat(row['again']))}. Used for {row['covers']}."
        else:
            wanted += f" **Not read yet.** Expected to cover: {row['covers']}."
        if wanted + "\n" not in text:
            say(f"it doesn't have the line '{wanted}'")


def spans(days):
    """Days of one month as words, with those in a row as one span: 1 to 7 March and 17 to 28 March."""
    groups = []
    for day in days:
        if groups and day == groups[-1][-1] + ONE_DAY:
            groups[-1].append(day)
        else:
            groups.append([day])
    return words([("" if len(group) == 1 else f"{group[0].day} to ") + f"{group[-1].day} {group[-1].strftime('%B')}" for group in groups])


def check_summary(rule, days, text, say):
    """What a month's page says of its public holidays, word for word: at the end of its first lines, and in
    the paragraph under its table. They say which paydays get a later date from which settled holidays, and
    which get a second date from which days that aren't settled."""
    later, double, behind, unsettled = [], [], set(), set()
    for payday in days:
        first, last = rule.both(payday, 7)
        plain, left = payday, 7
        while left:
            plain += ONE_DAY
            left -= plain.weekday() < 5
        if first > plain:
            later.append(payday)
        if first < last:
            double.append(payday)
        behind |= {day for day in rule.certain if payday < day < first and day.weekday() < 5}
        unsettled |= {day for day in rule.possible if payday < day <= last and day.weekday() < 5}
    behind = sorted(behind)
    number = lambda paydays: "one" if len(paydays) == 1 else str(len(paydays))
    top, parts = "", []
    if later:
        one = len(behind) == 1
        top = f" {'A public holiday makes' if one else 'Public holidays make'} the date later for the payday{'' if len(later) == 1 else 's'} of {spans(later)}."
        named = []
        for day, following in zip(behind, behind[1:] + [None]):
            # The year is said once for the days that share it, after the last of them.
            year = "" if following and following.year == day.year else f" {day.year}"
            holidays = rule.named(day)
            name = " (" + re.sub(r" \((.+)\)$", r", \1", holidays[0]) + ")" if len(holidays) == 1 else ""
            named.append(f"{day.strftime('%A')} {day.day} {day.strftime('%B')}{year}{name}")
        parts.append(f"The public holiday{'' if one else 's'} on {words(named)} make{'s' if one else ''} the date later for {number(later)} of these {len(days)} paydays: {spans(later)}.")
    if double:
        one = len(double) == 1
        top += f" The payday{'' if one else 's'} of {spans(double)} {'has' if one else 'have'} a second date in brackets, and the first is the one to go by."
        whole = f"the {len(days)}" if later else f"these {len(days)} paydays"
        names = ["; ".join(rule.named(day)) for day in sorted(unsettled)]
        either = " or ".join([", ".join(names[:-1]), names[-1]] if len(names) > 1 else names)
        parts.append(f"For {number(double)} of {whole}, {spans(double)}, the table has a second date in brackets, because the count passes a day that isn't settled as a holiday: {either}.")
    if not later:
        parts.append("No public holiday changes the date for the others." if double else f"No public holiday changes the date for any of these {len(days)} paydays.")
    lines = text.splitlines()
    if lines.count(" ".join(parts)) != 1:
        say(f"no line under the table is '{' '.join(parts)}'")
    ends = re.findall(r"^> For a payday in .+ and the fund has to have it by [A-Z][a-z]+ \d{1,2} [A-Z][a-z]+ \d{4}\.(.*)$", text, re.M)
    if ends != [top]:
        say(f"its first lines end with {ends}, and this script has '{top}'")


def check_double(found, text, wanted_always, say):
    """A page with a row that has two dates says which to go by and what they mean, once, above the first table
    that has one. In a table that marks the days that aren't settled, it says what the mark is."""
    opening = "Where a row has a second date in brackets, the first is the one to go by. The count passes a day that isn't settled as a holiday"
    lines = [line for line in text.splitlines() if line.startswith(opening)]
    double = [table for table in found if table[0] in (DUE, TWENTY) and any(" (maybe " in row[1] for row in table[1:])]
    if not double:
        if lines and not wanted_always:
            say("it explains two dates, and no row has two")
        return
    wanted = opening + (", marked with a question mark in the last column." if double[0][0] == DUE else ". The list above says which days those are.")
    wanted += " If the fund has the money by the first date, it doesn't matter how that day is settled. The second date is right only if every such day in the count turns out not to be a business day, so don't rely on it. What these days are."
    if [as_read(line) for line in lines] != [wanted]:
        say(f"it has a row with two dates, and explains it with {lines}, not with '{wanted}'")
        return
    before = tables(text[:text.index(lines[0])])
    if len(before) != found.index(double[0]):
        say(f"what two dates mean is said after {len(before)} tables, and the first with such a row is number {found.index(double[0]) + 1}")


def as_read(text):
    """A page's words without the addresses of its links and the marks of its layout."""
    return re.sub(r"\[((?:\\.|[^\]\\])*)\]\([^)]*\)", r"\1", text).replace("**", "").replace("\\", "")


# Pages that have no Markdown copy: the one for a wrong address, the front page of a site whose rule hasn't been
# read, and the one on paying, which waits for an address to pay to.
UNPUBLISHED = ("404", "index.held", "support")
# What stands in the name of a page that is made for each month, year or weekday.
EACH = {"MONTH": r"\d{4}-\d{2}", "YEAR": r"\d{4}(?:-\d{2})?", "WEEKDAY": "|".join(day.lower() for day in WEEKDAYS)}


def check_kept(site, built, record, problems):
    """Every word of a page's source is on the pages made from it, in the same order: its title, its answer and
    each line under them. What the program writes in place of a placeholder is left to the other checks."""
    # Until every source has been read, some pages wait, and the front page may be the one that says so.
    waiting = any(not row["read"] for row in record if row["key"] != "ato-holiday-table")
    for path in sorted((site / "pages").rglob("*.md")):
        name = re.sub(r"(?:^|/)index$", "", str(path.relative_to(site / "pages").with_suffix("")))
        if not name and waiting:
            continue
        pattern = re.compile(re.sub("|".join(EACH), lambda found: f"(?:{EACH[found.group(0)]})", re.escape(name)))
        settings, _, body = path.read_text().partition("\n---\n")
        settings = dict(line.split(": ", 1) for line in settings.splitlines() if ": " in line)
        lines = [settings["title"], settings.get("answer", "")] + body.splitlines()
        pieces = [piece.strip() for line in lines for piece in re.split(r"\{\{.*?\}\}|\$[A-Z]+", re.sub(r"^(?:#+|>|-|\d+\.) ", "", as_read(line)))]
        made = [page for page in built.rglob("index.md") if pattern.fullmatch(re.sub(r"^\.$", "", str(page.parent.relative_to(built))))]
        for page in made:
            text, place = as_read(page.read_text()), 0
            cited = "\n## Sources\n" in text
            if cited != ("source" in settings) or ("Checked against its sources on " in text) != cited:
                problems.append(f"{page.parent.relative_to(built)}: it {'names' if cited else 'lacks'} sources and the day that they were checked, and {path.relative_to(site)} doesn't agree")
            for piece in pieces:
                found = text.find(piece, place)
                if found < 0:
                    problems.append(f"{page.parent.relative_to(built)}: it doesn't have '{piece}', or not where {path.relative_to(site)} has it")
                    break
                place = found + len(piece)
        if not made and name not in UNPUBLISHED and not waiting and "\nunchecked:" not in path.read_text():
            problems.append(f"{path.relative_to(site)}: no page was made from it")


def check_sections(site, built, problems):
    """The site's sections have the titles that site.conf gives them, in the index for language models and in the
    path at the top of each page under them. A section's own page ends that path with its short title."""
    index = (built / "llms.txt").read_text()
    titles = {}
    for line in (site / "site.conf").read_text().splitlines():
        if line.startswith("section: "):
            folder, title, about = (part.strip() for part in line.removeprefix("section: ").split("|"))
            titles[folder] = title
            if (built / folder).is_dir() and f"\n## {title}\n\n{about}\n" not in index:
                problems.append(f"llms.txt: it doesn't have the section '{title}' with '{about}'")
    for page in sorted(built.glob("*/**/index.html")):
        folder = page.relative_to(built).parts[0]
        path = re.search(r'(?s)<nav class="crumbs".*?</nav>', page.read_text())
        steps = [html.unescape(re.sub(r"<[^>]*>", "", step)) for step in re.findall(r"(?s)<li.*?</li>", path.group(0))] if path else []
        if steps[:1] != ["Home"] or len(steps) != len(page.relative_to(built).parts) or len(steps) > 2 and steps[1] != titles.get(folder):
            problems.append(f"{page.parent.relative_to(built)}: the path at its top is {steps}")


def check_words(name, text, rule, say):
    said = as_read(text)
    for sentence in page_words.for_page(name, rule, "\n## Sources\n" in text):
        if sentence not in said:
            say(f"it doesn't say '{sentence}', which tools/page_words.py has for it")
    for page, sentence, true in page_words.for_now(rule):
        if page == name and (sentence in said) != true:
            say(f"it {'should say' if true else 'still says'} '{sentence}', and the table of holidays says {'so' if true else 'otherwise'}; change the page, and tools/page_words.py with it")
    if name == "payday-super/non-business-days" and page_words.unexplained(rule):
        say(f"it doesn't say why these are marked expected: {page_words.unexplained(rule)}; say so there, and in EXPECTED in tools/page_words.py")
    links = re.findall(r"\[((?:\\.|[^\]\\])*)\]\(([^)]*)\)", text)
    for shown, address in links:
        wanted = page_words.LINKS.get(shown)
        kind = {"CSV": ".csv", "as a CSV file": ".csv", "JSON": ".json", "as JSON": ".json"}.get(shown)
        if kind and not address.endswith(kind):
            say(f"'{shown}' leads to {address}")
        if wanted and not re.fullmatch(r"https?://[^/]+(?:/[^/#]+)?" + re.escape(wanted), address):
            say(f"'{shown}' leads to {address}, and should lead to {wanted}")
    # The lists of months and of weekdays, a line for each year.
    for year, line in re.findall(r"^- \*\*(\d{4}(?:-\d\d)?):\*\* (.+)$", text, re.M):
        for shown, address in re.findall(r"\[([A-Z][a-z]+)\]\((\S+)\)", line):
            wanted = f"/paydays/{shown.lower()}-{year}/" if shown in WEEKDAYS + ["Monthly"] else f"/due-dates/{datetime.datetime.strptime(f'{shown} {year}', '%B %Y').strftime('%Y-%m')}/"
            if not address.endswith(wanted):
                say(f"'{shown}' of {year} leads to {address}, and should lead to {wanted}")
    if name.startswith("due-dates/"):
        for shown in list(page_words.LINKS)[:5]:
            if shown not in dict(links):
                say(f"it has no link with the words '{shown}'")


def check_numbers(name, text, site, say):
    """A list is numbered where the page that it was made from numbers it, and the list of a page's sources is."""
    source = [path for path in (site / "pages" / f"{name}.md", site / "pages" / name / "index.md") if path.is_file()]
    found, wanted = (len(re.findall(r"(?m)^\d+\. ", words)) for words in (text.partition("\n## Sources\n")[0], source[0].read_text() if source else ""))
    if found != wanted:
        say(f"it has {found} numbered items, and the page that it was made from has {wanted}")


def check_data(path, rule, say):
    """What a file of data says of itself, for a reader who has only the file."""
    name, year = path.stem, path.stem[-7:]
    if name not in page_words.DATA:
        name = name.removesuffix(year)
    if name not in page_words.DATA:
        say("tools/page_words.py has no words for a file of this name")
        return
    first, last = financial_year(year) if name != path.stem else (rule.first, rule.last)
    first, last = max(first, rule.first), min(last, rule.last)
    title, description = (words.format(start=rule.start, end=rule.end, first=first, last=last, year=year) for words in page_words.DATA[name])
    document = json.loads(path.read_text())
    if document["name"] != path.stem or document["title"] != title or document["description"] != description:
        say(f"it should call itself '{title}' and say '{description}'")


def check_month_page(first, months, text, say):
    """A month's page is about its own month, offers the files of its own year and links to its neighbours."""
    named = first.strftime("%B %Y")
    start = first.year if first.month > 6 else first.year - 1
    year = f"{start}-{(start + 1) % 100:02d}"
    wanted = [
        f"# Payday Super due dates for paydays in {named}\n",
        f"> For a payday in {named}, super has to be in the employee's fund within 7 business days. Pay on ",
        f"- [Every payday of {year} as a CSV file](",
    ]
    for sentence in wanted:
        if sentence not in text:
            say(f"it doesn't have '{sentence.strip()}'")
    files = re.findall(r"/data/([a-z0-9-]+)\.(csv|json)\)", text)
    if files != [(f"payday-super-due-dates-{year}", kind) for kind in ("csv", "json")]:
        say(f"it offers the files {files}, and its paydays are in {year}")
    place = months.index(first)
    beside = [(word, months[place + step]) for word, step in (("Earlier", -1), ("Later", 1)) if 0 <= place + step < len(months)]
    wanted = " · ".join(f"{word}: [{month.strftime('%B %Y')}](/due-dates/{month.strftime('%Y-%m')}/)" for word, month in beside)
    if wanted not in re.sub(r"\(https://[^/)]+(?:/[^/)]+)?/due-dates/", "(/due-dates/", text):
        say(f"its last line of links should be '{wanted}'")


def every_payday(name):
    """The paydays of a weekday's page: each of that weekday in its financial year."""
    weekday, _, year = name.removeprefix("paydays/").partition("-")
    first, last = financial_year(year)
    return [day for day in (first + ONE_DAY * i for i in range((last - first).days + 1)) if day.strftime("%A").lower() == weekday]


def check_years(name, rule, text, say):
    """A page for one financial year leads to the same page for the year before and the year after, if the tables
    have it, and says which paydays are there."""
    start, year = name[:-7], name[-7:]
    first, last = financial_year(year)
    wanted = []
    for words_before, day in (("up to", first - ONE_DAY), ("from", last + ONE_DAY)):
        begins = day.year if day.month > 6 else day.year - 1
        other = f"{begins}-{(begins + 1) % 100:02d}"
        span = financial_year(other)
        if rule.first <= span[0] and span[1] <= rule.last:
            wanted.append(f"Paydays {words_before} {long_date(day)} are on [the page for {other}](/{start}{other}/).")
    lines = re.findall(r"^Paydays (?:up to|from) .+$", re.sub(r"\(https?://[^/)]+(?:/[^/)]+)?/paydays/", "(/paydays/", text), re.M)
    if lines != [" ".join(wanted)]:
        say(f"it leads to the other years with {lines}, and should with '{' '.join(wanted)}'")


def check_monthly_page(name, found, text, say):
    """The page for monthly pay has the 15th of each month of its year, then the last day of each, and the
    calendar file for each."""
    first, last = financial_year(name.removeprefix("paydays/monthly-"))
    days = [first + ONE_DAY * i for i in range((last - first).days + 1)]
    wanted = [[day for day in days if day.day == 15], [day for day in days if (day + ONE_DAY).day == 1]]
    printed = [[day_of(row[0]) for row in table[1:]] for table in found if table[0] == DUE]
    if printed != wanted or [len(paydays) for paydays in wanted] != [12, 12]:
        say(f"its tables should have the 15th and then the last day of each of the 12 months, and they have {[len(paydays) for paydays in printed]} paydays")
    places = [text.find(f"\n## {heading}\n") for heading in ("Paid on the 15th", "Paid on the last day of the month", "Paydays with another date")]
    if -1 in places or places != sorted(places) or [text[a:b].count("\n| Payday |") for a, b in zip(places, places[1:])] != [1, 1]:
        say("each of its two tables should stand under the heading that says which day it is for")
    if re.findall(r"Pay on (.+?) and the fund has to have it by ", text.partition("\n\n")[2].partition("\n\n")[0]) != [full(paydays[0]) for paydays in wanted]:
        say(f"its first lines should have {full(wanted[0][0])} and {full(wanted[1][0])} as the examples")


def check_payday_page(name, found, text, say):
    """A weekday's page has the paydays of its own weekday: every one, then each of the two cycles, with how
    many there are and the calendar file for each. A line of links leads to the first payday of each month."""
    weekday, _, year = name.removeprefix("paydays/").partition("-")
    index = [day.lower() for day in WEEKDAYS].index(weekday)
    first, last = financial_year(year)
    every = every_payday(name)
    months = [day for before, day in zip([None] + every, every) if not before or before.month != day.month]
    jumps = "Go to " + " · ".join(f"[{day.strftime('%B')}](/{name}/#payday-{day.isoformat()})" for day in months) + "."
    if re.findall(r"^Go to .+$", re.sub(r"\(https?://[^/)]+(?:/[^/)]+)?/paydays/", "(/paydays/", text), re.M) != [jumps]:
        say(f"its line of links to each month should be '{jumps}'")
    cycles = [cycle_in(index, phase, first, last) for phase in (1, 2)]
    printed = [[day_of(row[0]) for row in table[1:]] for table in found if table[0] == DUE]
    if printed != [every] + cycles:
        say(f"its tables should have the {len(every)} paydays of the year, then the {len(cycles[0])} and the {len(cycles[1])} of its two cycles")
    if f"> Pay every {WEEKDAYS[index]} in {year} and there are {len(every)} paydays. The first is {full(every[0])}, and" not in text or f"\n{len(every)} paydays in {year}.\n" not in text:
        say(f"it should say that there are {len(every)} paydays, and that the first is {full(every[0])}")
    anchors = [cycle_in(index, phase, EPOCH, EPOCH + ONE_DAY * 13)[0] for phase in (1, 2)]
    headings = re.findall(r"^The cycle that has (.+) as a payday: (\d+) paydays in (\S+)\.$", text, re.M)
    if headings != [(full(anchor), str(len(cycle)), year) for anchor, cycle in zip(anchors, cycles)]:
        say(f"it names its two cycles as {headings}")
    files = re.findall(r"^- \[([^\]]+)\]\(\S+/calendars/([a-z0-9-]+)\.ics\)$", text, re.M)
    wanted = [(f"Paid every {WEEKDAYS[index]}", f"weekly-{weekday}")]
    wanted += [(f"Paid every second {WEEKDAYS[index]}, counting from {long_date(anchor)}", f"fortnightly-{weekday}-from-{anchor.isoformat()}") for anchor in anchors]
    if files != wanted:
        say(f"it links to the calendar files {files}")


class Reader(html.parser.HTMLParser):
    """The tables of an HTML page: each row's cells and its name."""

    def __init__(self, text):
        super().__init__()
        self.tables, self.names, self.inside = [], [], False
        self.feed(text)

    def handle_starttag(self, tag, attributes):
        if tag == "table":
            self.tables.append([])
            self.names.append([])
        elif tag == "tr":
            self.tables[-1].append([])
            self.names[-1].append(dict(attributes).get("id"))
        elif tag in ("td", "th"):
            self.tables[-1][-1].append("")
            self.inside = True

    def handle_endtag(self, tag):
        if tag in ("td", "th"):
            self.inside = False

    def handle_data(self, data):
        if self.inside:
            self.tables[-1][-1][-1] += data


def check_html(path, twins, days, say):
    """The HTML page has its twin's tables, cell for cell, and each payday of a month's page or of a weekday's
    has a row of its own name in one of them."""
    page = Reader(path.with_suffix(".html").read_text())
    bare = lambda cell: re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", cell).replace("\\", "").replace("`", "").replace("*", "").strip()
    if [[[cell.strip() for cell in row] for row in table] for table in page.tables] != [[[bare(cell) for cell in row] for row in table] for table in twins]:
        say("the tables of the HTML page and of its Markdown twin differ")
    named = [(name, row[0]) for names, table in zip(page.names, page.tables) for name, row in zip(names, table) if name]
    if named != [(f"payday-{day.isoformat()}", short(day)) for day in days]:
        say(f"{len(named)} rows have names of their own, and {len(days)} should, each by its payday")


def check_count(rule, rows, say):
    payday = day_of(rows[0][0])
    if payday is None or not rows[0][1].startswith("Payday"):
        say(f"the count starts with {rows[0]}, not with a payday")
        return
    counted = 0
    day = payday
    for row in rows[1:]:
        day += ONE_DAY
        if day_of(row[0]) != day:
            say(f"after payday {payday} the page has '{row[0]}' where {day} should be")
            return
        if day.weekday() > 4:
            wanted = f"Not counted: {day.strftime('%A')}"
        elif day in rule.certain:
            wanted = "Not counted: "
            if words_of(row[1].partition(": ")[2]) != rule.words[day]:
                say(f"{day}: '{row[1]}' isn't what the table of holidays has: {rule.words[day]}")
        elif day in rule.possible:
            say(f"{day} isn't settled, so a count past it has two answers")
            continue
        else:
            counted += 1
            wanted = f"Business day {counted}"
        if not re.match(re.escape(wanted) + (r"" if wanted.endswith(": ") else r"(?:$|: the super)"), row[1]):
            say(f"{day}: the page says '{row[1]}', this script '{wanted}'")
    if counted not in (7, 20) or rule.settled(payday, counted) != day or not rows[-1][1].endswith("the super has to be in the fund by this day"):
        say(f"the count from {payday} ends with {rows[-1]} after {counted} business days")


def check_first(rule, rows, say):
    """The first contribution has 20 business days. A later payday whose own 7 end before an earlier payday's
    last day has that day too."""
    paydays = [day_of(row[0]) for row in rows]
    gaps = {(b - a).days for a, b in zip(paydays, paydays[1:])}
    if None in paydays or gaps not in ({7}, {14}):
        say(f"the paydays {paydays} aren't a week or a fortnight apart")
        return
    ends = []
    for number, (payday, row) in enumerate(zip(paydays, rows)):
        own = rule.settled(payday, 7)
        end = rule.settled(payday, 20) if number == 0 else own
        if own is None or end is None:
            say(f"payday {payday} has two answers")
            return
        shares = bool(ends) and own < max(ends)
        ends.append(max(ends + [end]))
        why = "20 business days" if number == 0 else "Same day as the first payday" if shares else "7 business days"
        if row[1:] != [short(ends[-1]), why]:
            say(f"payday {payday}: the page has {row[1:]}, this script {[short(ends[-1]), why]}")


def check_weekday(rows, say):
    """The counts with no holiday in them, by walking the days of a week that stands for every week."""
    if [row[0] for row in rows] != WEEKDAYS:
        say(f"the rows are {[row[0] for row in rows]}")
        return
    monday = datetime.date(2024, 1, 1)
    for index, row in enumerate(rows):
        for cell, count in ((row[1], 7), (row[2], 20)):
            payday = monday + ONE_DAY * index
            day, left = payday, count
            while left:
                day += ONE_DAY
                left -= day.weekday() < 5
            wanted = f"{day.strftime('%A')}, {(day - payday).days} days after payday"
            if cell != wanted:
                say(f"{row[0]}, {count} business days: the page has '{cell}', this script '{wanted}'")


def main():
    site, built = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    rule = Rule(site)
    problems = []
    counts = {"tables": 0, "rows": 0, "placeholders": 0, "examples": 0}
    listed = {}
    months = [datetime.date(year, month, 1) for year in range(rule.first.year, rule.last.year + 1) for month in range(1, 13)]
    months = [month for month in months if rule.first.replace(day=1) <= month <= rule.last]
    with open(site / "sources.csv", newline="") as handle:
        record = list(csv.DictReader(handle))
    lists = {row[rule.header.index("source")] for row in rule.rows}
    built_months = sorted(path.parent.name for path in built.glob("due-dates/*/index.md"))
    if built_months != [month.strftime("%Y-%m") for month in months]:
        problems.append(f"the pages by month are {built_months}")
    for path in sorted(built.rglob("index.md")):
        name = str(path.parent.relative_to(built))
        text = path.read_text()
        say = lambda what, name=name: problems.append(f"{name}: {what}")
        check_numbers(name, text, site, say)
        if name.startswith("pay-cycles"):
            continue
        month = re.fullmatch(r"due-dates/(\d{4})-(\d{2})", name)
        days = []
        check_words(name, text, rule, say)
        check_sources(text, record, lists, say)
        if name == "sources":
            check_record(text, record, say)
        if month:
            first = datetime.date(int(month.group(1)), int(month.group(2)), 1)
            days = [day for day in (first + ONE_DAY * i for i in range(31)) if day.month == first.month]
            check_summary(rule, days, text, say)
            check_list(rule, days, text, say)
            check_month_page(first, months, text, say)
        found = tables(text)
        if name.startswith("paydays/"):
            check_years(name, rule, text, say)
        if name.startswith("paydays/monthly-"):
            check_monthly_page(name, found, text, say)
        elif name.startswith("paydays/"):
            check_payday_page(name, found, text, say)
            days = every_payday(name)
        check_html(path, found, days, say)
        check_double(found, text, name.startswith("paydays/"), say)
        if month and [table[0] for table in found] != [DUE, TWENTY]:
            say(f"a month's page has two tables, the usual dates before the later ones, not {[table[0] for table in found]}")
        for table in found:
            header, rows = table[0], table[1:]
            counts["tables"] += 1
            counts["rows"] += len(rows)
            if header in (DUE, TWENTY):
                paydays = check_due(rule, rows, say) if header == DUE else check_ends(rule, rows, 20, say)
                if month and paydays != days:
                    say("the table doesn't have each day of its month once")
            elif header == COUNT:
                check_count(rule, rows, say)
            elif header == FIRST:
                check_first(rule, rows, say)
            elif header == WEEKDAY:
                check_weekday(rows, say)
            elif header == SKIPPED:
                for row in rows:
                    day = day_of(row[0])
                    listed.setdefault(name, []).append(day)
                    if day in rule.counted:
                        answer = "Yes: the Tax Office's table covers the day and doesn't have it"
                    elif day in rule.by_table:
                        answer = "No: the Tax Office's table has the day"
                    else:
                        answer = "No" if day in rule.certain else "Not settled"
                    if row[2] != answer or words_of(row[1]) != rule.words.get(day):
                        say(f"{row} isn't what the table of holidays says of the day")
            elif header == HOLIDAYS:
                places = [rule.header.index(column) for column in HOLIDAYS]
                if rows != [[row[place] for place in places] for row in rule.rows]:
                    say("the table of every holiday isn't the site's own")
            else:
                say(f"this script doesn't know a table with the columns {header}, so it can't be published")
        # The example in a page's first lines, and any other sentence of the same shape.
        examples = re.findall(rf"[Pp]ay on ({FULL_DAY}) and the fund has to have it by ({FULL_DAY})", text)
        examples += re.findall(rf"The first is ({FULL_DAY}), and its super has to be in the fund by ({FULL_DAY})", text)
        counts["examples"] += len(examples)
        for payday, end in examples:
            if day_of(end, "%A %d %B %Y") is None or rule.settled(day_of(payday, "%A %d %B %Y"), 7) != day_of(end, "%A %d %B %Y"):
                say(f"'{payday}' and '{end}' aren't a payday and its due date")
        if re.fullmatch(r"(due-dates/\d{4}-\d{2}|paydays/[a-z]+-\d{4}-\d{2}|\.)", name) and "by 7 business days" not in text and not examples and "Super in the fund by" in text:
            say("its first lines give no example that this script could check")
    check_kept(site, built, record, problems)
    check_sections(site, built, problems)
    for path in sorted((built / "data").glob("*.json")):
        check_data(path, rule, lambda why: problems.append(f"data/{path.name}: {why}"))
    # The list of days that counts skip: each page that has it has all of them, once and in order.
    for name, days in listed.items():
        if days != rule.named_days:
            problems.append(f"{name}: its days differ from the table of holidays: {sorted(set(days) ^ set(rule.named_days), key=str)}")
    # Each date that a page's source asks for. The source names the payday, and the page has the date.
    for source in sorted((site / "pages").rglob("*.md")):
        relative = source.relative_to(site / "pages").with_suffix("")
        folder = built / (relative.parent if relative.name == "index" else relative)
        twin = folder / "index.md"
        if not twin.is_file():
            continue
        text = twin.read_text()
        # A due date stands in the same sentence as its payday, or else the two could be a different pair. The
        # page with the Tax Office's example has them in sentences of their own, which page_words.py has.
        for sentence in re.split(r"(?<=[.:])\s+|\n", source.read_text()):
            paydays = set(re.findall(r"\{\{day (\S+)\}\}", sentence))
            for due in re.findall(r"\{\{due(?:20)? (\S+)\}\}", sentence):
                if due not in paydays and str(relative) != "payday-super/bonus-back-pay":
                    problems.append(f"{relative}: '{sentence}' has the due date of {due} and not that payday")
        # The tables that a page's source asks for from one payday have the days that it names, all of them.
        shown = [(table[0], [day_of(row[0]) for row in table[1:]]) for table in tables(text)]
        for first, every, count in re.findall(r"\{\{first-paydays (\S+) (\d+) (\d+)\}\}", source.read_text()):
            days = [datetime.date.fromisoformat(first) + ONE_DAY * int(every) * i for i in range(int(count))]
            counts["placeholders"] += 1
            if (FIRST, days) not in shown:
                problems.append(f"{relative}: it has no table of the {count} paydays from {first}, {every} days apart")
        for payday, count in re.findall(r"\{\{count-days (\S+) (\d+)\}\}", source.read_text()):
            day = datetime.date.fromisoformat(payday)
            last = rule.settled(day, int(count))
            counts["placeholders"] += 1
            if last is None or (COUNT, [day + ONE_DAY * i for i in range((last - day).days + 1)]) not in shown:
                problems.append(f"{relative}: it has no table that counts {count} business days from {payday}")
        for kind, payday in re.findall(r"\{\{(due20|due|day) (\d{4}-\d{2}-\d{2})\}\}", source.read_text()):
            day = datetime.date.fromisoformat(payday)
            wanted = day if kind == "day" else rule.settled(day, 7 if kind == "due" else 20)
            counts["placeholders"] += 1
            if wanted is None or full(wanted) not in text:
                problems.append(f"{relative}: {{{{{kind} {payday}}}}} should be {wanted and full(wanted)}, and the page doesn't have it")
    for problem in problems[:40]:
        print("PROBLEM:", problem)
    print(", ".join(f"{count} {what}" for what, count in counts.items()) + f" checked on the pages; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
