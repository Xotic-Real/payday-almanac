#!/usr/bin/env python3
"""Looks for facts that were typed by hand into a page where the program should have written them.

A date in a page's source is either written by the generator, from a placeholder such as
{{year-first 2026-27}}, or typed by a person. A typed date can be wrong, and nothing would notice. So
this script reads every page's source, takes out the placeholders and the code, and refuses:

  - a date with a year in it, however it is written, such as 15 July 2026, Wed 15 Jul 2026, July 15th, 2026,
    July 2026, 15/7/2026 or 2026-07-15;
  - a day with its weekday, such as Friday 5 March, which is a day of one year though it names none;
  - an HTML tag or a picture, which the generator shows as text, since the pages have neither;
  - a word that will be untrue later, such as today or next year;
  - should and must, which tell the reader what to do. The site gives dates and leaves the doing to
    the reader. A quotation, on a line that starts with >, may use them;
  - safe, on time, late and compliant, which judge a payment. The site says which date a count ends on,
    and never that paying by it is enough. A quotation may use these too, and so may the one question that
    readers ask in these words: what happens if super is paid late.

A day and a month with no year, such as 1 July, is allowed: that is how a rule is stated.

Usage: python tools/prose_check.py SITE_FOLDER
"""
import pathlib
import re
import sys

MONTHS = "January|February|March|April|May|June|July|August|September|October|November|December"
MONTH = rf"(?:{MONTHS}|Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)\b\.?"
WEEKDAY = r"\b(?:Mon|Tue|Tues|Wed|Wednes|Thu|Thur|Thurs|Fri|Sat|Satur|Sun)(?:day)?\b,?"
DAY = r"\b\d{1,2}(?:st|nd|rd|th)?\b"
# A year, and not the first half of a financial year like 2026-27.
YEAR = r"\d{4}\b(?![-\u2013]\d\d\b)"
DATES = [
    (re.compile(rf"(?:{WEEKDAY} )?{DAY}(?: of)? {MONTH},? {YEAR}"), "a date typed by hand"),
    (re.compile(rf"(?:{WEEKDAY} )?\b{MONTH} {DAY},? {YEAR}"), "a date typed by hand"),
    (re.compile(rf"{WEEKDAY} (?:the )?{DAY}(?: of)? {MONTH}"), "a date typed by hand"),
    (re.compile(rf"{WEEKDAY} {MONTH} {DAY}"), "a date typed by hand"),
    (re.compile(rf"\b{MONTH},? {YEAR}"), "a month and year typed by hand"),
    (re.compile(r"\b\d{4}-\d{2}-\d{2}\b"), "a date typed by hand"),
    (re.compile(r"\b\d{1,2}/\d{1,2}/(?:\d{4}|\d{2})\b"), "a date typed by hand"),
]
STALE = re.compile(
    r"\b(today|tomorrow|yesterday|this (?:week|month|year)|next (?:week|month|year)|last (?:week|month|year)"
    r"|currently|recently|upcoming|at the moment|right now|so far)\b",
    re.IGNORECASE,
)
ORDERS = re.compile(r"\b(should|must)\b", re.IGNORECASE)
VERDICTS = re.compile(r"\b(safe|safely|on time|in time|late|lateness|compliant|compliance|complies|comply)\b", re.IGNORECASE)
# The question that has a page of its own.
ASKED = re.compile(r"\b(?:if|when) super is paid late\b", re.IGNORECASE)
# A promise about someone else's servers. The site says what it sets and runs, and that its host keeps logs.
TRACKING = re.compile(r"\b(no tracking|tracking-free|tracker-free|doesn't track|don't track|never tracks?)\b", re.IGNORECASE)
# The start of an HTML tag, or a picture.
MARKUP = re.compile(r"<[A-Za-z/!]|!\[")
# The rule's own words. A page that uses them names the source that it waits for.
RULE = re.compile(r"\bbusiness[ -]days?\b", re.IGNORECASE)
# The lines of a page's settings that a person doesn't read as prose.
SETTINGS = ("updated:", "checked:", "each:", "source:", "related:", "order:", "kind:", "noindex:", "draft:", "unchecked:", "when:")


def problems_of(name, text):
    problems = []
    fenced = False
    # Only the settings at the top of a page name its sources.
    sourced = any(line.startswith("source:") for line in text.split("\n---", 1)[0].splitlines())
    for number, line in enumerate(text.splitlines(), start=1):
        if line.startswith("```"):
            fenced = not fenced
            continue
        if fenced or line.startswith(SETTINGS):
            continue
        prose = re.sub(r"\{\{[^}]*\}\}", " ", line)
        prose = re.sub(r"`[^`]*`", " ", prose)
        if MARKUP.search(prose):
            problems.append(f"{name}:{number}: a page is words, lists and tables, and an HTML tag or a picture would be shown as text")
        # The target of a link is an address, not prose.
        prose = re.sub(r"\]\([^)]*\)", "]", prose)
        seen = set()
        for pattern, what in DATES:
            for found in pattern.finditer(prose):
                # A full date also holds a month and year; one report for it is enough.
                if any(found.start() >= start and found.end() <= end for start, end in seen):
                    continue
                seen.add((found.start(), found.end()))
                problems.append(f"{name}:{number}: {what}: {found.group(0)!r}; use a placeholder, so that the program writes it")
        for found in STALE.findall(prose):
            problems.append(f"{name}:{number}: {found!r} will be untrue later; give the date or leave it out")
        for found in TRACKING.findall(prose):
            problems.append(f"{name}:{number}: {found!r} promises more than a site on someone else's servers can; say that it sets no cookies and runs no analytics")
        if not sourced and RULE.search(prose):
            problems.append(f"{name}:{number}: the page speaks of business days and names no source; add a 'source:' line, so that it waits until that source is read")
        if not line.startswith(">"):
            for found in ORDERS.findall(prose):
                problems.append(f"{name}:{number}: {found!r} tells the reader what to do; say what the rule or the source says")
            for found in VERDICTS.findall(ASKED.sub(" ", prose)):
                problems.append(f"{name}:{number}: {found!r} judges a payment; give the date and what it is the date of")
    return problems


def self_test():
    """The check has to catch what it says it catches, or a pass would mean nothing."""
    caught = problems_of("test", "Due on 15 July 2026.\nFrom July 2026 on.\nSee 2026-07-15.\nIt is due tomorrow.\nYou must pay.\nThe earlier date is safe.\nPaid on time.\nA late payment.\nNo tracking here.\nA count of business days.\n")
    kept = problems_of("test", "---\ntitle: A page\nsource: a-key\n---\nFrom {{rule-start}} on.\nThe year starts on 1 July.\n`15 July 2026`\n[x](/due-dates/2026-07/)\nupdated: 2026-12-23\n> Employers must pay on time.\nThe latest date and the later one.\nWhat happens if super is paid late?\nunchecked: the 2026-07-06 example\nA business day is named by its source.\n")
    if len(caught) != 10 or kept:
        sys.exit(f"this script is broken: it caught {caught} and refused {kept}")
    for date in ("Fri 5 Mar 2027", "Friday 5th March, 2027", "March 5, 2027", "Friday 5 March", "Friday, March 5th", "Mar 2027", "5/3/2027"):
        if len(problems_of("test", f"Due by {date}.\n")) != 1:
            sys.exit(f"this script is broken: it doesn't catch {date!r} once")
    for words in ('<script src="https://example.com/a.js"></script>', "![](/a.png)", "<b>Bold</b>"):
        if len(problems_of("test", f"{words}\n")) != 1:
            sys.exit(f"this script is broken: it doesn't catch {words!r} once")
    for words in ("From 7 pm on 24 December", "Every Friday in March has one", "In May 20 paydays fall", "Section 18C(2)", "Monday, 11 days after payday", "The year to 30 June, 2026-27 for example"):
        if problems_of("test", f"{words}.\n"):
            sys.exit(f"this script is broken: it refuses {words!r}")


def main():
    self_test()
    pages = pathlib.Path(sys.argv[1]) / "pages"
    problems = []
    count = 0
    for path in sorted(pages.rglob("*.md")):
        count += 1
        problems.extend(problems_of(str(path.relative_to(pages)), path.read_text()))
    for problem in problems[:60]:
        print("PROBLEM:", problem)
    print(f"{count} page sources read; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
