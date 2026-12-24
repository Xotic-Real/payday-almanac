#!/usr/bin/env python3
"""Keeps the record of sources, site/sources.csv.

A page of the site that rests on an outside source is published only once that source has a day and a
hash in the record. This script is the only thing that writes them, in two steps, so that recording a
reading is a deliberate act:

  python tools/read_source.py fetch KEY [--file SAVED_PAGE]
      Gets the source (or takes a page that you saved from a browser) and keeps it in .sources/, which
      isn't committed. Where the record names a document, it is the document that is kept, and the page
      that frames it is kept beside it. Prints the SHA-256. Now read it and compare it with the site.

  python tools/read_source.py record KEY SHA256 --again YYYY-MM-DD [--date YYYY-MM-DD]
      Writes the day, the hash and the day of the next reading into the record, once you have compared
      the source. It refuses a hash that isn't the hash of the copy in .sources/.

  python tools/read_source.py rows KEY [--weak]
      Looks in the kept copy of a list of holidays for every row of the holiday table that is marked
      confirmed and names that list. A row passes when its date and its name both stand in the copy,
      near each other, with the date in a form that fixes the year (a weekday or a year with it).
      With --weak a day and a month alone will do, for a list that prints nothing more; then a
      reader has to look at each such row. It is the copy that is searched, never a summary of it.
      Then it goes the other way: it names each date in the copy that the table lacks, with the words
      before it, for a reader to say why the table doesn't need it. For a law, which gives rules and no
      dates, it looks for each rule's words in the copy and compares the days that the rules fix.
      What it can't judge, such as whether a holiday is for the whole of a State, it prints for a
      reader. With --seen, once a reader has looked at every such line, it writes the hash of the rows
      into tools/compared.json. For the Tax Office's own table it compares the last field of each row.

  python tools/read_source.py quotes
      Looks for every quotation on the site's pages in the kept copies of the sources that its page
      names: each line that starts with >, and each run of three words or more inside "double quotes".
      When all of them are found, it writes their hashes into tools/compared.json.

  python tools/read_source.py agreed
      Needs no copy and no network, so it runs each time the site is built. It holds the site to what the
      commands above wrote: a row or a quotation that has changed since it was compared is refused, and
      so is a line of the record that doesn't match its reading.

  python tools/read_source.py check
      Gets every source that has been read and says which of them now reads differently, and which are
      due to be read again. It compares the words of each page, since the bytes of a page often change
      when its words don't.

Nothing here decides whether the site agrees with a source. A person or an assistant does that.
"""
import argparse
import csv
import datetime
import hashlib
import http.client
import io
import json
import pathlib
import re
import sys
import urllib.request
import warnings

import holiday_laws

ROOT = pathlib.Path(__file__).resolve().parent.parent
RECORD = ROOT / "site" / "sources.csv"
# The hash of the words at each address that was read, which `check` compares. The generator doesn't
# read this file.
WORDS = ROOT / "tools" / "source_words.json"
# What was compared with the kept copies: the rows of each list, and the quotations of each page, as hashes.
COMPARED = ROOT / "tools" / "compared.json"
# The longest that a reading may stand before the next one is due.
LONGEST = datetime.timedelta(days=200)
KEPT = ROOT / ".sources"
PAGES = ROOT / "site" / "pages"
SETTINGS = ROOT / "site" / "kernel.conf"
HOLIDAYS = ROOT / "site" / "data" / "public-holidays.csv"
# How far apart, in characters of the page's words, a row's date and its name may stand.
NEAR = 400
HEADER = ["key", "publisher", "title", "address", "document", "read", "again", "sha256", "covers"]
# A plain name. It says nothing about who is asking.
AGENT = "Mozilla/5.0 (compatible; source-check)"
LIMIT = 20_000_000


def read_record():
    with open(RECORD, newline="") as handle:
        reader = csv.DictReader(handle)
        rows = list(reader)
    if reader.fieldnames != HEADER:
        sys.exit(f"{RECORD}: the first line should be {','.join(HEADER)}")
    return rows


def write_record(rows):
    out = io.StringIO()
    writer = csv.DictWriter(out, HEADER, lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    RECORD.write_text(out.getvalue())


def row_of(rows, key):
    for row in rows:
        if row["key"] == key:
            return row
    sys.exit(f"the record has no source with the key '{key}'; it has: {', '.join(row['key'] for row in rows)}")


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def read_compared():
    if COMPARED.is_file():
        return json.loads(COMPARED.read_text())
    return {"quotations": {"copies": {}, "pages": {}}, "rows": {}}


def write_compared(compared):
    COMPARED.write_text(json.dumps(compared, indent=2, sort_keys=True) + "\n")


def holiday_table():
    with open(HOLIDAYS, newline="") as handle:
        return list(csv.DictReader(handle))


def rows_digest(table):
    """A list's rows, as the table has them. The last field is the Tax Office's word on a day, not the list's."""
    return digest("\n".join("\t".join(value for name, value in row.items() if name != "ato_table") for row in table))


def ato_marks():
    """The key of the Tax Office's table, the days that it covers and each weekday row inside them, once
    kernel.conf says that the table has been read."""
    words = next(line.partition(":")[2].split() for line in SETTINGS.read_text().splitlines() if line.startswith("ato_table:"))
    if len(words) != 4:
        return None
    first, last = datetime.date.fromisoformat(words[0]), datetime.date.fromisoformat(words[1])
    inside = []
    for row in holiday_table():
        day = datetime.date.fromisoformat(row["date"])
        if first <= day <= last and day.weekday() < 5 and row["scope"] != "part":
            inside.append(row)
    return words[2], first, last, inside


def marks_digest(inside):
    return digest("\n".join(f"{row['date']}\t{row['jurisdiction']}\t{row['ato_table']}" for row in inside))


def kept_copy(key):
    kept = KEPT / f"{key}.bin"
    if not kept.is_file():
        sys.exit(f"there is no copy of this source in .sources/; run: python tools/read_source.py fetch {key}")
    return kept.read_bytes()


def get(address):
    if not address.startswith("https://"):
        raise ValueError("the address isn't an https address")
    request = urllib.request.Request(address, headers={"User-Agent": AGENT, "Accept": "text/html,*/*;q=0.8"})
    with urllib.request.urlopen(request, timeout=60) as response:
        if not response.url.startswith("https://"):
            raise ValueError(f"it led to {response.url}, which isn't an https address")
        if response.url != address:
            print(f"note: {address} led to {response.url}")
        data = response.read(LIMIT + 1)
    if len(data) > LIMIT:
        raise ValueError("the page is larger than 20 MB")
    return data


def words_of(data):
    """The words that a reader sees on a page, with the spaces between them made alike."""
    text = data.decode("utf-8", errors="replace")
    if "<" in text[:2000]:
        import bs4

        # The laws are XHTML, which this parser reads as well as any page.
        warnings.filterwarnings("ignore", category=bs4.XMLParsedAsHTMLWarning)
        soup = bs4.BeautifulSoup(text, "html5lib")
        for tag in soup(["script", "style", "noscript", "template", "svg"]):
            tag.decompose()
        text = soup.get_text(" ")
    text = re.sub(r"\s+", " ", text).strip()
    # The moment that a page was made, which some print on every copy, isn't part of what it says.
    return re.sub(r"\b[A-Z][a-z]{2} \d{1,2}, \d{4} \d{1,2}:\d{2} [ap]m\b", "", text)


def words_hash(data):
    # The words of a PDF aren't plain in its bytes, so one is compared byte for byte.
    text = data if data.startswith(b"%PDF-") else words_of(data).encode()
    return hashlib.sha256(text).hexdigest()


def fetch(arguments):
    row = row_of(read_record(), arguments.key)
    wanted = row["document"] or row["address"]
    KEPT.mkdir(exist_ok=True)
    framing = KEPT / f"{arguments.key}.page.bin"
    if arguments.file:
        data = pathlib.Path(arguments.file).read_bytes()
        framing.unlink(missing_ok=True)
        print(f"took {arguments.file} as a copy of {wanted}")
    else:
        try:
            data = get(wanted)
            if row["document"]:
                framing.write_bytes(get(row["address"]))
        except (OSError, ValueError, http.client.HTTPException) as why:
            sys.exit(f"{wanted} couldn't be read: {why}\nSave the page from a browser and give it with --file.")
        print(f"read {wanted}")
    (KEPT / f"{arguments.key}.bin").write_bytes(data)
    print(f"kept {len(data)} bytes as .sources/{arguments.key}.bin")
    print(f"sha256 {hashlib.sha256(data).hexdigest()}")
    print(f"it has {len(words_of(data).split())} words; compare it with the site before you record it")


def record(arguments):
    rows = read_record()
    row = row_of(rows, arguments.key)
    data = kept_copy(arguments.key)
    if hashlib.sha256(data).hexdigest() != arguments.sha256:
        sys.exit("that isn't the hash of the copy in .sources/, so nothing was recorded")
    day = arguments.date or datetime.datetime.now(datetime.timezone.utc).date().isoformat()
    if datetime.date.fromisoformat(arguments.again) <= datetime.date.fromisoformat(day):
        sys.exit("the day of the next reading has to be after the day of this one, so nothing was recorded")
    has_rows = arguments.key == "ato-holiday-table" or any(holiday["source"] == arguments.key for holiday in holiday_table())
    if has_rows and read_compared()["rows"].get(arguments.key, {}).get("copy") != arguments.sha256:
        sys.exit(f"the rows of this list haven't been compared with that copy, so nothing was recorded; run: python tools/read_source.py rows {arguments.key}")
    row["read"], row["again"], row["sha256"] = day, arguments.again, arguments.sha256
    write_record(rows)
    # What `check` compares: the words at each address of the source, as they are today.
    words = json.loads(WORDS.read_text()) if WORDS.is_file() else {}
    words[arguments.key] = {row["document"] or row["address"]: words_hash(data)}
    framing = KEPT / f"{arguments.key}.page.bin"
    if row["document"] and framing.is_file():
        words[arguments.key][row["address"]] = words_hash(framing.read_bytes())
    WORDS.write_text(json.dumps(words, indent=2, sort_keys=True) + "\n")
    print(f"recorded that {row['title']} ({row['publisher']}) was read on {day}, and is to be read again by {arguments.again}")
    print("mark each row of the table that rests on it as confirmed or expected, and build the site")


def check(_arguments):
    today = datetime.datetime.now(datetime.timezone.utc).date().isoformat()
    words = json.loads(WORDS.read_text()) if WORDS.is_file() else {}
    changed, due, unread, failed, same = [], [], 0, [], 0
    for row in read_record():
        if not row["read"]:
            unread += 1
            continue
        name = f"{row['key']}: {row['title']} ({row['publisher']})"
        if row["again"] <= today:
            due.append(f"{name} was to be read again by {row['again']}")
        for address, known in sorted(words.get(row["key"], {}).items()):
            try:
                data = get(address)
            except (OSError, ValueError, http.client.HTTPException) as why:
                failed.append(f"{address}: {why}")
                continue
            if words_hash(data) == known:
                same += 1
            else:
                changed.append(f"{name} reads differently from {row['read']}, when it was read: {address}")
    for line in failed:
        print("COULDN'T READ:", line)
    for line in due:
        print("DUE:", line)
    for line in changed:
        print("CHANGED:", line)
    print(f"{same} addresses read the same, {len(changed)} changed, {len(failed)} couldn't be read; {len(due)} sources are due to be read again, {unread} haven't been read yet")
    # A page that couldn't be fetched says nothing either way. A change or a reading that is due fails
    # the check, which is how its weekly run tells the site's owner. So does a run that read nothing at
    # all, which has checked nothing.
    return 1 if changed or due or (failed and not same) else 0


def plain(text):
    """Text as it is compared: one kind of quote, dash and space, and no capitals."""
    for old, new in (("\u2019", "'"), ("\u2018", "'"), ("\u00a0", " "), ("\u2013", "-"), ("\u2014", "-")):
        text = text.replace(old, new)
    return re.sub(r"\s+", " ", text).lower()


def date_forms(day):
    """The ways a list may print a day: those that fix the year, and those that don't."""
    weekday, month, short = day.strftime("%A"), day.strftime("%B"), day.strftime("%b")
    number = str(day.day)
    strong = [
        f"{weekday} {number} {month}", f"{weekday}, {number} {month}", f"{weekday} {month} {number}", f"{weekday}, {month} {number}",
        f"{weekday[:3]} {number} {short}", f"{weekday[:3]}, {number} {short}", f"{weekday} {number} {short}",
        f"{number} {month} {day.year}", f"{number} {short} {day.year}", f"{month} {number}, {day.year}", f"{day.year} {short} {day.day:02d}",
        f"{day.day:02d}/{day.month:02d}/{day.year}", f"{day.day}/{day.month}/{day.year}", f"{day.day}/{day.month:02d}/{day.year}", day.isoformat(), day.strftime("%Y%m%d"),
    ]
    weak = [f"{number} {month}", f"{number} {short}", f"{month} {number}"]
    return [plain(form) for form in strong], [plain(form) for form in weak]


def places(text, wanted):
    """Where a phrase stands in a text as whole words."""
    return [found.start() for found in re.finditer(r"(?<![0-9a-z])" + re.escape(wanted) + r"(?![0-9a-z])", text)]


DAYS = [datetime.date(2024, 1, day).strftime("%A").lower() for day in range(1, 8)]
MONTHS = [datetime.date(2024, month, 1).strftime("%B").lower() for month in range(1, 13)]


def dates_in(text, first, last):
    """Each date of a span that a text prints with its weekday or its year, and where it stands."""
    weekday, month = "|".join(DAYS), "|".join(MONTHS)
    found = {}

    def add(year, month_number, number, name, place):
        for candidate in [int(year)] if year else range(first.year, last.year + 1):
            try:
                day = datetime.date(candidate, month_number, int(number))
            except ValueError:
                continue
            if first <= day <= last and (not name or DAYS[day.weekday()] == name):
                found.setdefault(day, place)

    for hit in re.finditer(rf"({weekday}),? (\d{{1,2}})(?:st|nd|rd|th)? ({month}),?(?: (\d{{4}}))?", text):
        add(hit[4], MONTHS.index(hit[3]) + 1, hit[2], hit[1], hit.start())
    for hit in re.finditer(rf"({weekday}),? ({month}) (\d{{1,2}}),?(?: (\d{{4}}))?", text):
        add(hit[4], MONTHS.index(hit[2]) + 1, hit[3], hit[1], hit.start())
    for hit in re.finditer(rf"(?<![0-9a-z])(\d{{1,2}}) ({month}) (\d{{4}})", text):
        add(hit[3], MONTHS.index(hit[2]) + 1, hit[1], None, hit.start())
    for hit in re.finditer(rf"(?<![0-9])(20\d\d) ({'|'.join(name[:3] for name in MONTHS)}) (\d\d)(?![0-9])", text):
        add(hit[1], [name[:3] for name in MONTHS].index(hit[2]) + 1, hit[3], None, hit.start())
    for hit in re.finditer(r"(?<![0-9])(20\d\d)-?(\d\d)-?(\d\d)(?![0-9])", text):
        add(hit[1], int(hit[2]), hit[3], None, hit.start()) if 1 <= int(hit[2]) <= 12 else None
    for hit in re.finditer(r"(?<![0-9])(\d{1,2})/(\d{1,2})/(20\d\d)(?![0-9])", text):
        add(hit[3], int(hit[2]), hit[1], None, hit.start()) if 1 <= int(hit[2]) <= 12 else None
    return found


# The lines of a data file that are about public holidays, where it has other days as well.
ABOUT_HOLIDAYS = {"vic-holidays": "PUBLIC_HOLIDAY"}
# What a list may call a day that the table names in its own way.
OTHER_NAMES = {"easter saturday": ["the day after good friday", "saturday before easter sunday"]}


def names_of(row):
    """The names that a list may give a row. A list often gives the extra weekday the holiday's own name,
    or calls it an additional day."""
    name = plain(row["name"])
    names = [name] + OTHER_NAMES.get(name, [])
    if row["basis"] == "substitute":
        names += [name.removesuffix(" holiday"), "additional day", "additional public holiday"]
    return names


def nearest(first, second):
    return min((abs(a - b) for a in first for b in second), default=None)


def law_rows(key, table, first, last):
    """A law's part of `rows`: its rules' words in the copy, and the days that they fix in the table."""
    data = kept_copy(key)
    if data.startswith(b"%PDF-"):
        text = holiday_laws.text_of_pdf(KEPT / f"{key}.bin")
    else:
        text = words_of(data)
    failed = 0
    if text is None:
        print("LOOK AT: this machine has no pdftotext, so a reader has to compare the rules in tools/holiday_laws.py with the PDF")
    else:
        # Spaces and line ends fall anywhere in such a text, so the words are compared without them.
        text = plain(text).replace(" ", "")
        for words, _days in holiday_laws.LAWS[key](first.year):
            if plain(words).replace(" ", "") not in text:
                failed += 1
                print(f"NOT FOUND: the copy doesn't have the rule '{words}'")
    fixed = holiday_laws.days(key, first, last)
    have = {datetime.date.fromisoformat(row["date"]): row["name"] for row in table}
    for day in sorted(set(fixed) | set(have)):
        if day not in have:
            failed += 1
            print(f"NOT IN THE TABLE: {day.isoformat()} ({day.strftime('%A')}), which the law fixes: {fixed[day]}")
        elif day not in fixed:
            failed += 1
            print(f"NOT IN THE LAW: {day.isoformat()} ({day.strftime('%A')}) {have[day]}")
    print(f"the law fixes {len(fixed)} days and the table has {len(have)}; {failed} problems")
    return failed


def write_down(arguments, table, hashed, left_out):
    """Records that a list's rows agree with the kept copy, once a reader has seen what the script can't judge."""
    for row in table:
        if row["scope"] != "whole" or row["status"] != "confirmed":
            print(f"FOR A READER: {row['date']} {row['jurisdiction']} {row['name']} is {row['scope']} and {row['status']}")
    compared = read_compared()
    entry = {"copy": hashlib.sha256(kept_copy(arguments.key)).hexdigest(), "left_out": left_out, "rows": hashed}
    if compared["rows"].get(arguments.key) == entry:
        print("nothing here has changed since it was last compared")
        return 0
    if not arguments.seen:
        print("this differs from what was last compared: look at every line above, and run it again with --seen to write it down")
        return 1
    compared["rows"][arguments.key] = entry
    write_compared(compared)
    print("written into tools/compared.json")
    return 0


def ato_rows(arguments):
    """The Tax Office's own table: each weekday row that it covers says in its last field whether it has the day."""
    marks = ato_marks()
    if marks is None or marks[0] != arguments.key:
        sys.exit("ato_table in site/kernel.conf doesn't say yet which days this table covers")
    _key, first, last, inside = marks
    printed = dates_in(plain(words_of(kept_copy(arguments.key))), first, last)
    failed = 0
    for row in inside:
        wanted = "listed" if datetime.date.fromisoformat(row["date"]) in printed else "unlisted"
        if row["ato_table"] != wanted:
            failed += 1
            print(f"WRONG MARK: {row['date']} {row['jurisdiction']} {row['name']} says '{row['ato_table']}', and the copy makes it {wanted}")
    have = {row["date"] for row in inside}
    left_out = [day.isoformat() for day in sorted(printed) if day.weekday() < 5 and day.isoformat() not in have]
    for day in left_out:
        print(f"NOT IN THE TABLE: {day}")
    print(f"{len(inside)} rows compared with the Tax Office's table; {failed} problems")
    return 1 if failed else write_down(arguments, [], marks_digest(inside), left_out)


def rows(arguments):
    row_of(read_record(), arguments.key)
    data = kept_copy(arguments.key)
    if arguments.key == "ato-holiday-table":
        return ato_rows(arguments)
    if arguments.key in ABOUT_HOLIDAYS:
        data = b"\n".join(line for line in data.splitlines() if ABOUT_HOLIDAYS[arguments.key].encode() in line)
    # The words that a reader sees, and then the bytes as they came, for a page that a script fills in.
    texts = [plain(words_of(data)), plain(data.decode("utf-8", errors="replace"))]
    everything = holiday_table()
    table = [row for row in everything if row["source"] == arguments.key]
    first = datetime.date.fromisoformat(min(row["date"] for row in everything))
    last = datetime.date.fromisoformat(max(row["date"] for row in everything))
    if arguments.key in holiday_laws.LAWS:
        # The table ends with a month, and a law fixes days up to that end.
        return 1 if law_rows(arguments.key, table, first.replace(day=1), last) else write_down(arguments, table, rows_digest(table), [])
    printed = dates_in(texts[0], first, last)
    failed = looked = passed = 0
    others = {}
    for row in table:
        if row["status"] != "confirmed":
            others[row["status"]] = others.get(row["status"], 0) + 1
            continue
        strong, weak = date_forms(datetime.date.fromisoformat(row["date"]))
        verdict = None
        for text in texts:
            named = [place for name in names_of(row) for place in places(text, name)]
            for forms, kind in ((strong, "strong"), (weak, "weak")):
                dated = [place for form in forms for place in places(text, form)]
                gap = nearest(dated, named)
                if gap is not None and gap <= NEAR:
                    verdict = kind
                    break
            if verdict:
                break
        label = f"{row['date']} {row['jurisdiction']} {row['name']}"
        if verdict == "strong":
            passed += 1
        elif verdict == "weak" and arguments.weak:
            looked += 1
            print(f"LOOK AT: {label}: the copy has the day and month near the name, with no weekday or year")
        else:
            failed += 1
            why = "only a day and month stand near the name; run again with --weak and look at it" if verdict == "weak" else "the copy doesn't have its date and its name near each other"
            print(f"NOT FOUND: {label}: {why}")
    have = {row["date"] for row in table}
    for day, place in sorted(printed.items()):
        if day.isoformat() not in have:
            print(f"NOT IN THE TABLE: {day.isoformat()} ({day.strftime('%A')}): ...{texts[0][max(0, place - 70):place + 30]}...")
    waiting = ", ".join(f"{count} {status}" for status, count in sorted(others.items())) or "none"
    print(f"{passed} confirmed rows found in the copy, {looked} to look at, {failed} not found; rows that aren't confirmed: {waiting}")
    if failed:
        return 1
    return write_down(arguments, table, rows_digest(table), [day.isoformat() for day in sorted(printed) if day.isoformat() not in have])


def letters(text):
    """What is compared of a quotation: its letters and figures."""
    return re.sub(r"[^a-z0-9]", "", plain(text))


def quotations():
    """Each page that names a source, with the keys of its sources and everything that it quotes. A page of
    the site's own words may quote itself or a form of words, so only a page with a source is taken to
    quote one."""
    for path in sorted(PAGES.rglob("*.md")):
        settings, _, body = path.read_text().partition("\n---\n")
        keys = [line.partition(":")[2].strip() for line in settings.splitlines() if line.startswith("source:")]
        found = [line[1:].strip() for line in body.splitlines() if line.startswith(">")]
        prose = "\n".join([line for line in settings.splitlines() if line.startswith(("answer:", "description:"))] + [line for line in body.splitlines() if not line.startswith(">")])
        found += [quote for quote in re.findall(r'"([^"\n]+)"', prose) if len(quote.split()) > 2]
        if keys:
            yield str(path.relative_to(PAGES)), keys, found


def quotes(_arguments):
    copies = {}
    hashes = {}
    pages = {}
    failed = passed = 0
    for name, keys, found in quotations():
        for key in keys:
            if key not in copies:
                data = kept_copy(key)
                hashes[key] = hashlib.sha256(data).hexdigest()
                copies[key] = letters(holiday_laws.text_of_pdf(KEPT / f"{key}.bin") or "" if data.startswith(b"%PDF-") else words_of(data))
        for quote in found:
            # What the program writes into a quotation, and what is left out of one, divide it into parts.
            parts = [letters(part) for part in re.split(r"\{\{[^}]*\}\}|\u2026|\.\.\.", quote)]
            holders = [key for key in keys if all(part in copies[key] for part in parts if part)]
            if holders:
                passed += 1
                pages.setdefault(name, []).append(digest(letters(quote)))
            else:
                failed += 1
                print(f"NOT FOUND: {name}: \"{quote}\" isn't in any source that the page names")
    print(f"{passed} quotations found in the kept copies, {failed} not found")
    compared = read_compared()
    entry = {"copies": hashes, "pages": {name: sorted(set(found)) for name, found in pages.items()}}
    if not failed and compared["quotations"] != entry:
        compared["quotations"] = entry
        write_compared(compared)
        print("written into tools/compared.json")
    return 1 if failed else 0


def agreed(_arguments):
    today = datetime.datetime.now(datetime.timezone.utc).date()
    compared = read_compared()
    words = json.loads(WORDS.read_text()) if WORDS.is_file() else {}
    table = holiday_table()
    problems = []
    record = {row["key"]: row for row in read_record()}
    for key, row in record.items():
        if not row["read"]:
            if key in words:
                problems.append(f"{key}: the record doesn't say that it was read, and tools/source_words.json has its words")
            continue
        read, again = datetime.date.fromisoformat(row["read"]), datetime.date.fromisoformat(row["again"])
        if read > today:
            problems.append(f"{key}: the record says that it was read on {read}, which hasn't come yet")
        if not read < again <= read + LONGEST:
            problems.append(f"{key}: it was read on {read} and is to be read again by {again}, which is more than {LONGEST.days} days later or no later at all")
        if set(words.get(key, {})) != {address for address in (row["address"], row["document"]) if address}:
            problems.append(f"{key}: its addresses in the record aren't the ones that tools/source_words.json has the words of")
        copies = [entry[key]["copy"] for entry in (compared["rows"],) if key in entry] + [entry[key] for entry in (compared["quotations"]["copies"],) if key in entry]
        if not copies or any(copy != row["sha256"] for copy in copies):
            problems.append(f"{key}: the record has the hash of a copy that nothing was compared with; run rows or quotes with that copy")
    lists = {}
    for row in table:
        lists.setdefault(row["source"], []).append(row)
    for key, rows_of_list in lists.items():
        if record.get(key, {}).get("read") and compared["rows"].get(key, {}).get("rows") != rows_digest(rows_of_list):
            problems.append(f"{key}: its rows in the table of holidays have changed since they were compared with the list; run: python tools/read_source.py rows {key}")
        if key not in record:
            problems.append(f"the table of holidays names the list '{key}', which the record doesn't have")
    marks = ato_marks()
    if marks and compared["rows"].get(marks[0], {}).get("rows") != marks_digest(marks[3]):
        problems.append(f"{marks[0]}: the last field of some row of the table of holidays has changed since it was compared; run: python tools/read_source.py rows {marks[0]}")
    checked = 0
    for name, keys, found in quotations():
        if any(not record.get(key, {}).get("read") for key in keys):
            # The generator holds this page back.
            continue
        for quote in found:
            checked += 1
            if digest(letters(quote)) not in compared["quotations"]["pages"].get(name, []):
                problems.append(f"{name}: \"{quote}\" hasn't been found in a source; run: python tools/read_source.py quotes")
    for problem in problems:
        print("PROBLEM:", problem)
    print(f"{len(table)} rows of the table of holidays and {checked} quotations held against their readings; {len(problems)} problems")
    return 1 if problems else 0


def main():
    parser = argparse.ArgumentParser(description="Keeps the record of sources.")
    commands = parser.add_subparsers(dest="command", required=True)
    fetching = commands.add_parser("fetch")
    fetching.add_argument("key")
    fetching.add_argument("--file")
    fetching.set_defaults(run=fetch)
    recording = commands.add_parser("record")
    recording.add_argument("key")
    recording.add_argument("sha256")
    recording.add_argument("--again", required=True)
    recording.add_argument("--date")
    recording.set_defaults(run=record)
    finding = commands.add_parser("rows")
    finding.add_argument("key")
    finding.add_argument("--weak", action="store_true")
    finding.add_argument("--seen", action="store_true")
    finding.set_defaults(run=rows)
    quoting = commands.add_parser("quotes")
    quoting.set_defaults(run=quotes)
    agreeing = commands.add_parser("agreed")
    agreeing.set_defaults(run=agreed)
    checking = commands.add_parser("check")
    checking.set_defaults(run=check)
    arguments = parser.parse_args()
    return arguments.run(arguments) or 0


if __name__ == "__main__":
    sys.exit(main())
