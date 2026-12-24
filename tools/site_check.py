"""Checks a built site from the outside, the way a browser, a crawler and a careful reader would.

It shares no code with the generator. It parses every page with a strict HTML5 parser, follows every
link and fragment, and checks the promises that the site makes: no scripts, no requests to other hosts,
a Markdown copy that says what the page says, word for word and figure for figure, a head that tells a
program what the page tells a reader, links to known sites alone, real dates, and files small enough for
tools to read whole. Each page has to name its own address as the original, each data
file's JSON copy has to have the CSV file's rows, and the rule's number of days has to be right wherever
a file says it.

It also holds the site to its own rules about words:
  - no file names an address of the site that the build didn't write, so nothing leads to a page that
    is held back;
  - the site never calls itself verified, guaranteed, official, certified, secure or authoritative
    (a quotation and the title of a source may use those words);
  - the language that the generator is written in, and its maker, are named in one paragraph of the
    About page, which says that the site isn't affiliated with them, and nowhere else;
  - while the source of the rule hasn't been read, no file speaks of business days at all, apart
    from the title of a source, and none says how long the rule allows.

With --published, for the build that readers are to see, it also refuses anything that would hide the site:
a page that tells search engines to stay away, a robots.txt that does, or a sitemap that lacks a page.

Usage: python tools/site_check.py BUILT_FOLDER BASE_URL [--published]
"""
import collections
import csv
import datetime
import json
import pathlib
import posixpath
import re
import sys
import xml.etree.ElementTree as ElementTree
from urllib.parse import urljoin, urlsplit

import html5lib
from bs4 import BeautifulSoup

LIMIT = 50_000
CLAIMS = re.compile(r"\b(verified|guaranteed|guarantees|official|officially|certified|secure|secured|securely|authoritative)\b", re.IGNORECASE)
# Words that judge a payment. The site gives the date that a count ends on, and never says that paying by
# it is enough.
VERDICTS = re.compile(r"\b(safe|safely|on time|compliant|complies)\b", re.IGNORECASE)
# A promise about someone else's servers: the host keeps its own logs.
TRACKING = re.compile(r"\b(no tracking|tracking-free|tracker-free|doesn't track|don't track|never tracks?)\b", re.IGNORECASE)
# At the start of a word, since a Bitcoin address can have the letters of the last one in it.
NAMES = re.compile(r"\b(?:anthropic|claude|rattle|antt)", re.IGNORECASE)
# The files that may name the generator's language: the About page, its Markdown copy, and the file
# that holds every page's Markdown copy.
NAMED_IN = ("about/index.html", "about/index.md", "llms-full.txt")
TEXT_FILES = (".html", ".md", ".txt", ".xml", ".json", ".csv", ".ics", ".css", ".svg", "_headers")
# A site of plain files has no other kind.
KINDS = TEXT_FILES + (".nojekyll", "CNAME")
# The source of the rule itself, by its key in the record of sources.
RULE_SOURCE = "sg-act"
# How long the rule allows, wherever it is said: 7 business days, or 20.
NUMBER = "one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|twentieth|thirtieth"
PERIOD = re.compile(rf"\b(\d+|{NUMBER})(?:st|nd|rd|th)?[\s-]+business[\s-]+days?\b", re.IGNORECASE)
# A holiday moves a count's end on by one of them.
PERIODS = ("7", "20", "seven", "twenty", "seventh", "twentieth", "one")
# What a page says of itself at its foot.
FOOT = (
    "General information about dates, not tax, legal or financial advice.",
    "Not affiliated with the Australian Taxation Office or any government.",
)
# The licence of the tables, by its exact address: a letter more makes it another licence.
LICENCE = "https://creativecommons.org/licenses/by/4.0/"
# The sites that a page may link to, beside those of the record of sources: the licence's, and the repository's.
OUTSIDE = ("creativecommons.org", "github.com")
# Where the words of the menu and of the foot lead.
MENU = {
    "By month": "/due-dates/",
    "By payday": "/paydays/",
    "The rule": "/payday-super/",
    "Pay cycles": "/pay-cycles/",
    "Sources": "/sources/",
    "About": "/about/",
    "How the dates are worked out": "/about/",
    "Changes": "/changes/",
    "Privacy": "/privacy/",
    "Terms": "/terms/",
    "Support the almanac": "/support/",
}
# What the pages are made with. An attribute or a class that isn't here is a slip in the program, since nothing
# styles it and no reader's program knows it.
ATTRIBUTES = set(
    "aria-current aria-label aria-labelledby charset class content d datetime fill height href http-equiv id lang "
    "name property rel role scope shape-rendering tabindex title type viewbox width xmlns".split()
)
CLASSES = set(
    "address anchor answer brand crumbs downloads long meta nb num notice page-index page-list qr related "
    "site-footer site-header skip sources table-wrap tip tips wrap".split()
)
# HTML lets a page leave some of these open, and these pages close each of them.
CLOSED = "html head body header nav main article section footer h1 h2 h3 p ul ol li blockquote table thead tbody tr th td a".split()
# What each page lets a browser load: the site's own style sheet and pictures, and nothing else.
POLICY = "default-src 'none'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'"
# What the file of headers asks for, of a host that reads one. GitHub Pages doesn't.
ANYONE = {"Access-Control-Allow-Origin": "*"}
HEADERS = {
    "/*": {
        "Content-Security-Policy": f"{POLICY}; frame-ancestors 'none'",
        "Referrer-Policy": "no-referrer",
        "X-Content-Type-Options": "nosniff",
        "X-Frame-Options": "DENY",
        "Cross-Origin-Opener-Policy": "same-origin",
        "Permissions-Policy": "accelerometer=(), browsing-topics=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()",
    },
    "/*.md": {"Content-Type": "text/markdown; charset=utf-8", "X-Robots-Tag": "noindex"} | ANYONE,
    "/llms.txt": ANYONE,
    "/llms-full.txt": ANYONE,
    "/data/*": ANYONE,
    "/feed.xml": {"Content-Type": "application/atom+xml; charset=utf-8"},
}
# The whole of robots.txt: every program is let in, and the site may be searched, quoted in an answer and learnt from.
ROBOTS = "User-agent: *\nContent-Signal: search=yes, ai-input=yes, ai-train=yes\nAllow: /\n\nSitemap: {}/sitemap.xml\n"
# What llms.txt says of the site's files, between its lists.
GUIDE = (
    "Every page has a Markdown twin: add `index.md` to its address. All of them are in one file at {}/llms-full.txt. Each page says when it was last updated, and what it rests on.",
    "Each table is a CSV file. The same address ending in `.json` has it as JSON.",
    "A calendar app can subscribe to each of these addresses.",
)
# Where the last links of a page lead, beside its own Markdown copy, the licence and the repository.
FILES = {"llms.txt": "/llms.txt", "Updates feed": "/feed.xml", "Sitemap": "/sitemap.xml"}
# The sections whose every page the front page leads to.
COMPLETE = ("due-dates/", "paydays/", "payday-super/")
# How many pages the feed has, at the most.
ENTRIES = 30
# The site's own pages, which answer no question of a reader's. Each other page is an article, or a list of them.
OWN = ("about", "changes", "privacy", "sources", "support", "terms")
# The language that each page says it is in, for a browser and for a program that shows a card of it.
LANGUAGE = ("en-AU", "en_AU")
# The site's picture, with a place for the first letter of its name.
PICTURE = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#0a6b4d"/>'
    '<text x="32" y="45" font-family="system-ui,sans-serif" font-size="38" font-weight="700" text-anchor="middle" fill="#fff">{}</text></svg>\n'
)
# All that the style sheet may hide: the mark of a heading's own link until it is pointed at, and what a page
# on paper has no use for.
HIDDEN = [[".anchor"], [".site-header nav", ".skip", ".anchor", ".crumbs", ".site-footer ul", ".tips", ".related"]]


def repository(base):
    """The repository that GitHub serves a site from, which the site's address names, or None for another host."""
    found = re.fullmatch(r"https://([a-z0-9-]+)\.github\.io(?:/([a-z0-9._-]+))?", base)
    return f"https://github.com/{found[1]}/{found[2] or found[1] + '.github.io'}" if found else None


def links_of(text):
    """The words of a Markdown copy's links and where each leads, and how often each pair stands in it."""
    text = re.sub(r"\n(?:Updated|Web page)[^\n]*\n\nIndex of every page[^\n]*\n", "\n", text, count=1)
    found = re.findall(r"\[((?:\\.|[^\]\\])*)\]\(([^)\s]*)\)", text)
    return collections.Counter((re.sub(r"\\(.)", r"\1", shown), address) for shown, address in found)


def tokens(text):
    """The words and figures of a text, and how often each stands in it."""
    return collections.Counter(re.findall(r"[^\W_]+", text))


def twin_tokens(text):
    """The same for a Markdown copy, without what only the copy has: its marks, the addresses of its links,
    and the lines on where the page and the index are."""
    text = re.sub(r"\n(?:Updated|Web page)[^\n]*\n\nIndex of every page[^\n]*\n", "\n", text, count=1)
    text = re.sub(r"!?\[((?:\\.|[^\]\\])*)\]\([^)]*\)", r"\1", text)
    return tokens(re.sub(r"(?m)^\d+\. ", "", text).replace("\\", ""))


def packed(twin):
    """The first two lines of a Markdown page that stand together and aren't rows of one table or items of one
    list. Without an empty line between them, a reader's program takes the second for a part of the first."""
    lines = re.sub(r"(?ms)^```.*?^```$", "", twin).splitlines()
    for one, other in zip(lines, lines[1:]):
        if one.strip() and other.strip() and not any(re.match(mark, one) and re.match(mark, other) for mark in (r"\|", r"\s*- ", r"\s*\d+\. ")):
            return [one, other]
    return None


def misnumbered(twin):
    """The first item of a numbered list in a Markdown page that doesn't have the next number, from 1."""
    before = 0
    for line in re.sub(r"(?ms)^```.*?^```$", "", twin).splitlines():
        number = re.match(r"(\d+)\. ", line)
        if number and int(number[1]) != before + 1:
            return line
        before = int(number[1]) if number else 0
    return None


def shapes(article, twin):
    """How many headings, items and rows of each kind an article has, and its Markdown copy."""
    twin = re.sub(r"(?ms)^```.*?^```$", "", twin)
    kinds = {
        "headings of level 1": ("h1", r"# "),
        "headings of level 2": ("h2", r"## "),
        "headings of level 3": ("h3", r"### "),
        "numbered items": ("ol > li", r"\s*\d+\. "),
        "items with a dot": ("ul > li", r"\s*- "),
        "quoted lines": ("p.answer, blockquote p", r"> "),
        "rows of tables": ("tbody tr", r"\|(?! *:?-+:? *\|)"),
    }
    page = {kind: len(article.select(selector)) for kind, (selector, _) in kinds.items()}
    copy = {kind: len(re.findall("(?m)^" + mark, twin)) for kind, (_, mark) in kinds.items()}
    # A table's first row, which names its columns, has the same mark as the others in Markdown.
    page["rows of tables"] += len(article.select("thead tr"))
    return page, copy


def check_table(name, table, labels, problems):
    """A table has a name of its own, and each of its rows starts with a cell that names the row."""
    label = table.parent.get("aria-label", "")
    if not label or label in labels:
        problems.append(f"{name}: a table is called '{label}', which is empty or another table's name")
    labels.add(label)
    # A column is set to the right where every cell of it is a number, and nowhere else.
    rows = [[cell.get_text().strip() for cell in row.find_all(["td", "th"])] for row in table.select("tbody tr")]
    numbers = [all(re.fullmatch(r"[\d,.$% ]+", cell) for cell in column) for column in zip(*rows)]
    marked = ["num" in cell.get("class", []) for cell in table.select("thead th")]
    if numbers != marked:
        problems.append(f"{name}: the columns of the table '{label}' that are numbers are {numbers}, and {marked} are set as numbers")
    if any(["num" in cell.get("class", []) for cell in row.find_all(["td", "th"])] != marked for row in table.select("tbody tr")):
        problems.append(f"{name}: a row of the table '{label}' isn't set like the names of its columns")
    for row in table.select("tbody tr"):
        cells = row.find_all(["td", "th"])
        if cells[0].name != "th" or cells[0].get("scope") != "row" or any(cell.name == "th" for cell in cells[1:]):
            problems.append(f"{name}: a row of the table '{label}' doesn't start with the cell that names it")
            break
        # In a narrow table a phone would break a short date over two lines, so each stands in a span that doesn't break.
        loose = " ".join(words for cell in cells[1:] for words in cell.find_all(string=True) if len(cells) <= 3 and not words.find_parent(class_="nb"))
        if re.search(r"\b[A-Z][a-z]{2} \d{1,2} [A-Z][a-z]{2} \d{4}\b", loose):
            problems.append(f"{name}: a date of the table '{label}' can break over two lines: {loose}")
            break


def lists_others(name, pages):
    """Whether a page is the front page or a section's own page, which list the pages under them."""
    return any(other != name and other.startswith(name.removesuffix("index.html")) for other in pages)


def day_of_change(twin):
    """The day that a page's Markdown copy says it was updated, as year-month-day."""
    said = re.search(r"(?m)^Updated (\d{1,2} [A-Z][a-z]+ \d{4})", twin)
    return datetime.datetime.strptime(said[1], "%d %B %Y").date().isoformat() if said else None


def check_head(name, soup, twin, base, home, motto, listing, problems):
    """What a page tells a program of itself, in its head and in its structured data, is what it tells a reader.
    Each part of the head is worked out here from what the page shows, so nothing in it is left out or added."""
    here = f"{base}/{name.removesuffix('index.html')}"
    heading = soup.find("h1").get_text().strip()
    title, about = soup.find("title").get_text(), soup.find("meta", attrs={"name": "description"})["content"]
    updated = day_of_change(twin)
    article = not listing and name.split("/")[0] not in OWN
    # The front page's title starts with the site's name instead, for a list of results that shows it alone.
    if title != f"{heading} | {home}" and not (name == "index.html" and title.startswith(f"{home}: ")):
        problems.append(f"{name}: its title is '{title}', and its heading is '{heading}'")
    maker = {"@type": "Organization", "name": home, "url": f"{base}/"}
    if name == "index.html":
        page = {"@type": "WebSite", "@id": f"{base}/#website", "name": home, "description": motto, "url": here, "inLanguage": LANGUAGE[0], "publisher": maker}
    else:
        page = {"@type": "Article" if article else "WebPage", "@id": f"{here}#page", "headline" if article else "name": heading, "description": about}
        page |= {"url": here, "mainEntityOfPage": here, "inLanguage": LANGUAGE[0], "isAccessibleForFree": True, "publisher": maker, "dateModified": updated}
        page |= {"author": maker} if article else {}
        cited = [{"@type": "CreativeWork", "name": link.get_text(), "url": link["href"]} for link in soup.select("section.sources ol a")]
        page |= {"citation": cited} if cited else {}
    steps = [(step.get_text().strip(), step.find("a")["href"] if step.find("a") else here) for step in soup.select("nav.crumbs li")]
    path = {"@type": "BreadcrumbList", "itemListElement": [{"@type": "ListItem", "position": number, "name": words, "item": address} for number, (words, address) in enumerate(steps, 1)]}
    head = soup.find("head")
    told = {
        "tags": (
            [(tag.get("name") or tag.get("property") or tag.get("http-equiv") or "charset", tag.get("content") or tag.get("charset")) for tag in head.find_all("meta")],
            [("charset", "utf-8"), ("Content-Security-Policy", POLICY), ("referrer", "no-referrer"), ("viewport", "width=device-width, initial-scale=1")]
            + [("description", about), ("color-scheme", "light dark"), ("og:type", "article" if article else "website"), ("og:title", heading)]
            + [("og:description", about), ("og:url", here), ("og:site_name", home), ("og:locale", LANGUAGE[1]), ("twitter:card", "summary")]
            + [("article:modified_time", updated)] * article,
        ),
        "links": (
            [(" ".join(tag["rel"]), tag.get("type"), tag.get("title"), urljoin(here, tag["href"])) for tag in head.find_all("link")],
            [("canonical", None, None, here), ("stylesheet", None, None, f"{base}/assets/site.css"), ("icon", "image/svg+xml", None, f"{base}/favicon.svg")]
            + [("alternate", "text/markdown", "This page as Markdown", f"{here}index.md"), ("describedby", None, "Index of this site for language models", f"{base}/llms.txt")]
            + [("alternate", "application/atom+xml", f"{home} updates", f"{base}/feed.xml")],
        ),
        "language": ([soup.find("html").get("lang")], [LANGUAGE[0]]),
        "structured data": (
            [part for block in soup.find_all("script", attrs={"type": "application/ld+json"}) for part in [["@context", json.loads(block.string)["@context"]]] + json.loads(block.string)["@graph"]],
            [["@context", "https://schema.org"], page] + [path] * bool(steps),
        ),
    }
    for what, (says, wanted) in told.items():
        extra, missing = ([str(part)[:300] for part in one if part not in other] for one, other in ((says, wanted), (wanted, says)))
        if extra or missing or len(says) != len(wanted):
            problems.append(f"{name}: the {what} of its head: it has {extra}, and should have {missing}")


def check_frame(name, soup, raw, base, home, listed, problems):
    """What stands around a page's own words: the site's name, which leads home, the menu with the reader's
    place in it, and no tag, attribute or class that the other pages wouldn't have."""
    brand = soup.select_one(".site-header a.brand")
    if not brand or brand["href"] != base + "/" or brand.get_text() != home:
        problems.append(f"{name}: its header should start with the site's name, '{home}', as a link to the front page")
    here = base + "/" + name.removesuffix("index.html")
    for link in soup.select(".site-header nav a"):
        mark = "page" if link["href"] == here else "true" if here.startswith(link["href"]) else None
        if link.get("aria-current") != mark:
            problems.append(f"{name}: the menu's '{link.get_text()}' should be marked as {mark}, and it is {link.get('aria-current')}")
    foot = [(link.get_text(), link["href"]) for link in soup.select(".site-footer ul a")]
    wanted = [(words, base + address) for words, address in FILES.items() if listed or words != "llms.txt"]
    wanted = [("This page as Markdown", here + "index.md")] * listed + wanted
    others = [link for link in foot if link not in wanted]
    own = repository(base)
    known = all(address == LICENCE or words == "Source code" and own in (None, address) for words, address in others)
    if [link for link in foot if link in wanted] != wanted or not known or len(others) > 2 or own and ("Source code", own) not in others:
        problems.append(f"{name}: its foot leads to {foot}, and should lead to {wanted}, the licence and the repository {own or ''}")
    for tag in soup.find_all(True):
        odd = [key for key in tag.attrs if key.lower() not in ATTRIBUTES] + [f"class {value}" for value in tag.get("class", []) if value not in CLASSES]
        if odd:
            problems.append(f"{name}: <{tag.name}> has {odd}, which this script doesn't know")
    for tag in CLOSED:
        opened, closed = len(re.findall(rf"<{tag}[ >]", raw)), raw.count(f"</{tag}>")
        if opened != closed:
            problems.append(f"{name}: it opens <{tag}> {opened} times and closes it {closed} times")


def check_feed(root, base, parsed, home, changed, problems):
    """The feed is worked out again from the pages: the site's name and addresses, and for each page in it that
    page's heading, address, day of change and first words, the newest first."""
    space = "{http://www.w3.org/2005/Atom}"
    parts = lambda node: [(part.tag.removeprefix(space), part.attrib, (part.text or "").strip()) for part in node.iter() if part is not node]
    feed = ElementTree.parse(root / "feed.xml").getroot()
    days, listed = [], []
    for entry in feed.findall(space + "entry"):
        address = entry.findtext(space + "id", "")
        name = address.removeprefix(base + "/") + "index.html"
        if name not in changed:
            problems.append(f"feed.xml: it has {address}, which isn't a page of the site")
            continue
        days.append(changed[name])
        listed.append(name)
        page = parsed[name]
        first = [words.get_text() for words in page.select("p.answer")] + [page.find("meta", attrs={"name": "description"})["content"]]
        wanted = [("title", {}, page.find("h1").get_text().strip()), ("link", {"rel": "alternate", "type": "text/html", "href": address}, ""), ("id", {}, address)]
        wanted += [("updated", {}, f"{days[-1]}T00:00:00Z"), ("summary", {}, " ".join(first))]
        if parts(entry) != wanted:
            problems.append(f"feed.xml: the entry for {address} should have {[part for part in wanted if part not in parts(entry)]}")
        feed.remove(entry)
    # The pages that list others are left out, and the rest go by day, and then by address.
    newest = sorted((name for name in changed if not lists_others(name, changed)), key=lambda name: name.removesuffix("index.html"))
    newest = sorted(newest, key=lambda name: changed[name], reverse=True)[:ENTRIES]
    if not days or listed != newest:
        problems.append(f"feed.xml: it should have the {len(newest)} pages that changed last, the newest first, and it has {listed}")
        return
    wanted = [("title", {}, home), ("subtitle", {}, parsed["index.html"].find("title").get_text().partition(": ")[2])]
    wanted += [("link", {"rel": "self", "type": "application/atom+xml", "href": f"{base}/feed.xml"}, ""), ("link", {"rel": "alternate", "type": "text/html", "href": f"{base}/"}, "")]
    wanted += [("id", {}, f"{base}/"), ("updated", {}, f"{days[0]}T00:00:00Z"), ("author", {}, ""), ("name", {}, home)]
    if parts(feed) != wanted:
        problems.append(f"feed.xml: it should have {[part for part in wanted if part not in parts(feed)]}")


def check_calendar(name, text, base, home, problems):
    """What a calendar file says around its days, which due_check.py works out: whose it is, what it is, and in
    each event the same lines, an identity that never changes, and nothing that marks the reader as busy."""
    lines = text.replace("\r\n ", "").split("\r\n")
    first = lines.index("BEGIN:VEVENT")
    kind, _, rest = name.removeprefix("calendars/").removesuffix(".ics").partition("-")
    weekday, _, start = rest.partition("-from-")
    day = lambda text: datetime.date.fromisoformat(text).strftime("%-d %B %Y")
    if name == "calendars/non-business-days.ics":
        about = "Each Monday to Friday from .* to .* that is a public holiday for the whole of a State or Territory, or may be one."
        identity = r"not-a-business-day-(\d{4}-\d{2}-\d{2})"
    else:
        about = f"The day by which super has to be in each employee's fund, for a payday every {'second ' * bool(start)}{weekday.capitalize()}{f' counting from {day(start)}' if start else ''}."
        if kind == "monthly":
            about = f"The day by which super has to be in each employee's fund, for a payday on the {rest.replace('-', ' ')} of each month."
        identity = r"payday-(\d{4}-\d{2}-\d{2})-due-7|ends-(\d{4}-\d{2}-\d{2})"
    wanted = ["BEGIN:VCALENDAR", "VERSION:2.0", f"PRODID:-//{home}//EN", "CALSCALE:GREGORIAN", "METHOD:PUBLISH"]
    if lines[:5] != wanted or first != 7 or not lines[5].startswith("X-WR-CALNAME:") or not re.fullmatch(f"X-WR-CALDESC:{about} From {re.escape(base)}\\.", lines[6].replace("\\", "")) or lines[-2:] != ["END:VCALENDAR", ""]:
        problems.append(f"{name}: it starts with {lines[:first]}, and should have {wanted}, its name and '{about} From {base}.'")
    events = "\n".join(lines[first:-2]).split("\nEND:VEVENT")
    keys = ["BEGIN", "UID", "DTSTAMP", "DTSTART;VALUE=DATE", "DTEND;VALUE=DATE", "SUMMARY", "DESCRIPTION", "TRANSP"]
    seen = set()
    for event in events[:-1]:
        parts = [line.partition(":")[::2] for line in event.strip("\n").split("\n")]
        found = dict(parts)
        with_link = keys[:-1] + ["URL"] + keys[-1:]
        if [key for key, _ in parts] != (keys if name == "calendars/non-business-days.ics" else with_link):
            problems.append(f"{name}: an event has the lines {[key for key, _ in parts]}")
            continue
        if not re.fullmatch(f"(?:{identity})@{re.escape(urlsplit(base).netloc)}", found["UID"]) or found["UID"] in seen:
            problems.append(f"{name}: an event is called {found['UID']}")
        if not re.fullmatch(r"\d{8}T000000Z", found["DTSTAMP"]) or found["TRANSP"] != "TRANSPARENT" or not found.get("URL", base + "/").startswith(f"{base}/"):
            problems.append(f"{name}: {found['UID']}: its lines are {parts}")
        seen.add(found["UID"])


def check_headers(text, problems):
    """The file of headers, in the form that Cloudflare Pages and Netlify read."""
    found, path = {}, None
    for line in text.splitlines():
        if line.startswith("/"):
            path = found.setdefault(line, {})
        elif line.strip():
            name, _, value = line.strip().partition(": ")
            path[name] = value
    if found != HEADERS:
        problems.append(f"_headers: it asks for {found}, and should ask for {HEADERS}")


def check_styles(name, text, problems):
    if re.search(r"@import|url\s*\(", text):
        problems.append(f"{name}: asks for another file")
    hidden = re.findall(r"([^{}]*)\{[^{}]*(?:display\s*:\s*none|visibility\s*:\s*hidden|opacity\s*:\s*0(?![.\d]))", text)
    if [[part.strip() for part in rule.split(",")] for rule in hidden] != HIDDEN or text.count("display: none") != 1 or "@media print" not in text[:text.find("display: none")]:
        problems.append(f"{name}: hides {hidden}, and may only hide {HIDDEN}, the second of them on paper")


def check_published(root, base, pages, parsed, changed, problems):
    """Nothing hides the site from a reader who searches for it."""
    for name in pages:
        if name != "404.html" and parsed[name].find("meta", attrs={"name": "robots"}):
            problems.append(f"{name}: tells search engines to stay away")
    robots = (root / "robots.txt").read_text() if (root / "robots.txt").is_file() else ""
    if robots != ROBOTS.format(base):
        problems.append(f"robots.txt: it should let every program in, allow search and name the sitemap, in these words: {ROBOTS.format(base)!r}")
    space = "{http://www.sitemaps.org/schemas/sitemap/0.9}"
    if {part.tag for part in ElementTree.parse(root / "sitemap.xml").iter()} != {space + tag for tag in ("urlset", "url", "loc", "lastmod")}:
        problems.append("sitemap.xml: a search engine wouldn't know it as a sitemap")
    sitemap = set(re.findall(r"<url><loc>([^<]*)</loc><lastmod>([^<]*)</lastmod></url>", (root / "sitemap.xml").read_text())) if (root / "sitemap.xml").is_file() else set()
    wanted = {(f"{base}/{name.removesuffix('index.html')}", changed.get(name)) for name in pages if name.endswith("index.html")}
    if sitemap != wanted:
        problems.append(f"sitemap.xml: it differs from the site's pages and their days of change by {sorted(map(str, sitemap ^ wanted))[:5]}")


def check_index(root, base, pages, parsed, home, problems):
    """The two files for language models have every page: its title beside its own address in one, and all
    that it says in the other. The first of them has each file of data and each calendar too."""
    index, everything = (root / "llms.txt").read_text(), (root / "llms-full.txt").read_text()
    if not index.startswith(f"# {home}\n\n> ") or any(f"\n\n{words.format(base)}\n\n" not in index for words in GUIDE):
        problems.append(f"llms.txt: it should start with the site's name, and say {[words.format(base) for words in GUIDE]}")
    for path in sorted((root / "data").glob("*.json")):
        document = json.loads(path.read_text())
        if f"\n- [{document['title']}]({base}/data/{path.stem}.csv): {document['description']}\n" not in index:
            problems.append(f"llms.txt: it doesn't have data/{path.stem}.csv with its title and what it is")
    for path in sorted((root / "calendars").glob("*.ics")):
        # A long line of a calendar file goes on in the next one, after a space.
        title = re.search(r"(?m)^X-WR-CALNAME:(.*?)\r$", path.read_bytes().decode().replace("\r\n ", ""))
        if not title or f"\n- [{title[1]}]({base}/calendars/{path.name})\n" not in index:
            problems.append(f"llms.txt: it doesn't have calendars/{path.name} with its name")
    for name in pages:
        twin = root / (name.removesuffix("index.html") + "index.md")
        if not name.endswith("index.html") or not twin.is_file():
            continue
        text = twin.read_text()
        address = f"{base}/{name.removesuffix('index.html')}index.md"
        line = re.search(r"(?m)^- \[([^\n]*)\]\(" + re.escape(address) + r"\)", index)
        if not lists_others(name, pages) and (not line or not text.startswith(f"# {line[1]}\n")):
            problems.append(f"llms.txt: it doesn't have {address} beside the title of that page")
        # An address to pay to stands on its own page and nowhere else, so that page isn't in the one file.
        if (text.strip() in everything) != (name != "support/index.html"):
            problems.append(f"llms-full.txt: it has the page on paying, or lacks all or part of {name.removesuffix('index.html') or 'the front page'}")


def main():
    published = "--published" in sys.argv
    root, base = [argument for argument in sys.argv[1:] if argument != "--published"]
    root = pathlib.Path(root)
    base = base.rstrip("/")
    problems = []
    files = {str(path.relative_to(root)) for path in root.rglob("*") if path.is_file()}

    def target_exists(path):
        path = path.lstrip("/")
        if path == "" or path.endswith("/"):
            path += "index.html"
        return path in files

    known = set(OUTSIDE)
    if "data/sources.csv" in files:
        with open(root / "data/sources.csv", newline="") as record:
            known |= {urlsplit(row[column]).netloc for row in csv.DictReader(record) for column in ("address", "document") if row[column]}

    pages = sorted(name for name in files if name.endswith(".html"))
    ids = {}
    parsed = {}
    for name in pages:
        raw = (root / name).read_bytes()
        try:
            html5lib.HTMLParser(strict=True).parse(raw.decode("utf-8"))
        except Exception as error:  # the strict parser raises on the first error
            problems.append(f"{name}: not valid HTML: {error}")
        soup = BeautifulSoup(raw, "html5lib")
        parsed[name] = soup
        found = [tag["id"] for tag in soup.find_all(id=True)]
        if len(found) != len(set(found)):
            problems.append(f"{name}: an id is used twice")
        ids[name] = set(found)

    # A mistake is reported where the site is served from. The repository of another account is a stranger's.
    own = repository(base)
    for name in ("about/index.html", "changes/index.html"):
        asks = [link["href"] for link in parsed[name].find_all("a", href=True) if link.get_text() == "open an issue"] if name in parsed else []
        if own and asks != [f"{own}/issues"]:
            problems.append(f"{name}: a mistake is to be reported at {asks}, and the site's repository is {own}")
    # The front page's title starts with the site's name.
    home = parsed["index.html"].find("title").get_text().partition(":")[0]
    # And the index for language models has a sentence on the site under its name.
    motto = (root / "llms.txt").read_text().partition("\n\n> ")[2].partition("\n")[0] if "llms.txt" in files else None
    twins = {name: root / name.replace("index.html", "index.md") for name in pages if name.endswith("index.html")}
    changed = {name: day_of_change(twin.read_text()) for name, twin in twins.items() if twin.is_file()}
    for name in pages:
        soup = parsed[name]
        here = "/" + name.removesuffix("index.html")
        # A block of structured data is not a program: nothing runs it.
        if any(tag.get("type") != "application/ld+json" for tag in soup.find_all("script")):
            problems.append(f"{name}: has a script")
        if soup.find(style=True) or soup.find("style"):
            problems.append(f"{name}: has an inline style, which the content security policy would block")
        for tag in soup.find_all(["img", "link", "iframe", "object", "embed", "video", "audio", "source"]):
            address = tag.get("src") or tag.get("href") or ""
            rel = " ".join(tag.get("rel", []))
            if tag.name == "link" and rel in ("canonical", "alternate", "describedby"):
                continue
            if address.startswith(base + "/"):
                # The page for a wrong address is shown at any depth, so it names the site's own files in full.
                continue
            if re.match(r"^[a-z][a-z0-9+.-]*:", address) or address.startswith("//"):
                problems.append(f"{name}: loads {address} from another place")
        # A link that climbs above the front page works only while the site has an address to itself.
        for tag in soup.find_all(href=True) + soup.find_all(src=True):
            address = tag.get("href") or tag.get("src")
            if address.partition("#")[0].count("../") > name.count("/"):
                problems.append(f"{name}: {address} leads above the site's front page")
        if re.search(r"\*\*|`|\]\(", soup.get_text()):
            problems.append(f"{name}: a mark of its Markdown source is left in its text")
        policy = soup.find("meta", attrs={"http-equiv": "Content-Security-Policy"})
        if not policy or policy.get("content") != POLICY:
            problems.append(f"{name}: its content security policy should be {POLICY}")
        if len(soup.find_all("h1")) != 1:
            problems.append(f"{name}: should have exactly one h1")
        title = soup.find("title")
        if not title or not title.get_text().strip():
            problems.append(f"{name}: has no title")
        labels = set()
        for table in soup.find_all("table"):
            check_table(name, table, labels, problems)
        foot = " ".join(soup.find("footer").get_text(" ").split())
        for sentence in FOOT:
            if sentence not in foot:
                problems.append(f"{name}: its foot doesn't say '{sentence}'")
        description = soup.find("meta", attrs={"name": "description"})
        robots = soup.find("meta", attrs={"name": "robots"})
        originals = [link.get("href") for link in soup.find_all("link", rel="canonical")]
        if originals != ([] if robots else [base + here]):
            problems.append(f"{name}: it names {originals} as the original, and it is served at {base}{here}")
        if not robots and (not description or not 50 <= len(description.get("content", "")) <= 200):
            problems.append(f"{name}: its description should be 50 to 200 characters")
        for block in soup.find_all("script", attrs={"type": "application/ld+json"}):
            json.loads(block.string)
        for link in soup.find_all("a", href=True):
            href = link["href"]
            if href.startswith("bitcoin:") and name == "support/index.html":
                continue
            if re.match(r"[a-z][a-z0-9+.-]*:|//", href) and not (href + "/").startswith(base + "/"):
                # Another site, by its exact name: one letter off is somebody else's.
                if not href.startswith("https://") or urlsplit(href).netloc not in known or "creativecommons" in href and href != LICENCE:
                    problems.append(f"{name}: links to {href}, and that isn't a site that it may link to")
                elif own and urlsplit(href).netloc == "github.com" and href not in (own, f"{own}/issues"):
                    problems.append(f"{name}: links to {href}, and the site's own repository is {own}")
                continue
            path, _, fragment = href.partition("#")
            if path.startswith(base):
                resolved = path[len(base):] or "/"
            elif not path:
                resolved = here
            else:
                resolved = posixpath.normpath(posixpath.join(here, path))
                if path.endswith("/") or path.endswith("..") or path in (".", "./"):
                    resolved = resolved.rstrip("/") + "/"
            if not target_exists(resolved):
                problems.append(f"{name}: the link {href} leads to {resolved}, which isn't in the site")
                continue
            if fragment:
                target = resolved.lstrip("/")
                target = target + "index.html" if target == "" or target.endswith("/") else target
                if target.endswith(".html") and fragment not in ids.get(target, set()):
                    problems.append(f"{name}: the link {href} points at a part that isn't there")
            link["href"] = base + resolved + (f"#{fragment}" if fragment else "")

        for link in soup.select(".site-header nav a, footer a"):
            shown = link.get_text().strip()
            if link["href"].startswith(base) and shown in MENU and link["href"] != base + MENU[shown]:
                problems.append(f"{name}: '{shown}' leads to {link['href']}, and should lead to {MENU[shown]}")

        if name.endswith("index.html") and lists_others(name, pages):
            # A section's page leads to every page under it, and the front page to every page of the sections in COMPLETE.
            below = {other for other in pages if other != name and other.startswith(name.removesuffix("index.html")) and (name != "index.html" or other.startswith(COMPLETE))}
            left_out = below - {link["href"].partition("#")[0].removeprefix(base + "/") + "index.html" for link in soup.select("a[href]")}
            if left_out:
                problems.append(f"{name}: its lists leave out {sorted(left_out)[:5]}")

        check_frame(name, soup, (root / name).read_text(), base, home, not robots or not published and name != "404.html", problems)

        # The Markdown copy has to say what the page's article says.
        twin = root / (name.removesuffix("index.html") + "index.md")
        if not robots and name.endswith("index.html"):
            if not twin.is_file():
                problems.append(f"{name}: has no Markdown copy")
                continue
            text = twin.read_text()
            listing = lists_others(name, pages)
            check_head(name, soup, text, base, home, motto, listing, problems)
            if len(text) > LIMIT:
                problems.append(f"{twin.relative_to(root)}: {len(text)} characters is over {LIMIT}")
            article = soup.find("article")
            told = " · ".join([part.get_text() for part in article.select("p.meta span")] + [f"Web page: <{base}{here}>"])
            lines = text.splitlines()
            if listing:
                # A page that lists others has its own day of change in the copy alone.
                lines = [re.sub(r"^Updated \d{1,2} [A-Z][a-z]+ \d{4} · ", "", line) for line in lines]
            if told not in lines:
                problems.append(f"{name}: its Markdown copy doesn't have the line that the page has under its first words: {told}")
            for extra in article.find_all(class_=["anchor", "meta", "qr"]):
                extra.decompose()
            leads = collections.Counter((" ".join(link.get_text().split()), link["href"]) for link in article.find_all("a", href=True))
            if leads != links_of(text):
                problems.append(f"{name}: the page and its Markdown copy lead to other places: {sorted((leads - links_of(text)).elements())[:4]} and {sorted((links_of(text) - leads).elements())[:4]}")
            together = packed(text)
            if together:
                problems.append(f"{name}: its Markdown copy lacks an empty line between {together}")
            if misnumbered(text):
                problems.append(f"{name}: its Markdown copy has a list with a wrong number: {misnumbered(text)}")
            page, copy = shapes(article, text)
            if page != copy:
                problems.append(f"{name}: the page has {page}, and its Markdown copy {copy}")
            shown, copied = tokens(article.get_text(" ")), twin_tokens(text)
            if shown != copied:
                problems.append(f"{name}: the page and its Markdown copy differ: the page alone has {sorted((shown - copied).elements())[:8]}, and the copy alone has {sorted((copied - shown).elements())[:8]}")

    # What the site says of itself, outside quotations and the titles of its sources.
    for name in pages:
        soup = BeautifulSoup((root / name).read_bytes(), "html5lib")
        for quoted in soup.find_all(["blockquote", "script"]) + soup.find_all(class_="sources"):
            quoted.decompose()
        said = soup.get_text(" ")
        description = soup.find("meta", attrs={"name": "description"})
        if description:
            said += " " + description.get("content", "")
        for word in sorted({found.lower() for found in CLAIMS.findall(said)}):
            problems.append(f"{name}: says '{word}', which the site doesn't claim to be; say what was checked and how")
        for word in sorted({found.lower() for found in VERDICTS.findall(said)}):
            problems.append(f"{name}: says '{word}', which judges a payment; give the date and what it is the date of")
        for word in sorted({found.lower() for found in TRACKING.findall(said)}):
            problems.append(f"{name}: says '{word}', which the site can't promise for its host; say that it sets no cookies and runs no analytics")

    # Every address of the site that any file names has to be a file that was built.
    address = re.compile(re.escape(base) + r"(/[^\s\"'<>()\[\]]*)?")
    for name in sorted(files):
        if not name.endswith(TEXT_FILES):
            continue
        text = (root / name).read_text(errors="replace")
        if NAMES.search(text) and name not in NAMED_IN:
            problems.append(f"{name}: names the generator's language or its maker, which only the About page does")
        for path in sorted({found or "/" for found in address.findall(text)}):
            path = path.split("#")[0].split("?")[0].rstrip(".,;:")
            if path and not target_exists(path):
                problems.append(f"{name}: names {base}{path}, which isn't in the site")
        for number in sorted({found.lower() for found in PERIOD.findall(text.replace("\r\n ", ""))}):
            if number not in PERIODS:
                problems.append(f"{name}: speaks of {number} business days, and the rule has 7 and 20")
        if name.endswith(".css"):
            check_styles(name, text, problems)
        if name.endswith(".ics"):
            check_calendar(name, (root / name).read_bytes().decode(), base, home, problems)
        if name == "_headers":
            check_headers(text, problems)
    for name in sorted(files):
        # A second picture could be the code of another payment address, which nobody can read by eye.
        if not name.endswith(KINDS) or (name.endswith(".svg") and name != "favicon.svg"):
            problems.append(f"{name}: a file of a kind that the site doesn't have")
        if name.endswith(".csv"):
            with open(root / name, newline="") as table:
                rows = list(csv.reader(table))
            copy = root / (name.removesuffix(".csv") + ".json")
            document = json.loads(copy.read_text()) if copy.is_file() else {}
            if [document.get("columns")] + document.get("rows", []) != rows:
                problems.append(f"{name}: its JSON copy doesn't have the same columns and rows")
    # A rule that hasn't been read at its source isn't stated anywhere, however the page is worded. A
    # preview, which is never published, shows everything and is left alone.
    preview = "robots.txt" in files and re.search(r"(?m)^Disallow: /\s*$", (root / "robots.txt").read_text())
    unread = set()
    titles = []
    if "data/sources.csv" in files:
        with open(root / "data/sources.csv", newline="") as record:
            rows = list(csv.DictReader(record))
        unread = {row["key"] for row in rows if not row["read"]}
        if RULE_SOURCE not in {row["key"] for row in rows}:
            problems.append(f"data/sources.csv: it has no source with the key {RULE_SOURCE}, which this script waits for before it lets a page state the rule")
        # Longest first, so that a key which is the start of another doesn't leave the rest of it behind.
        titles = sorted([row["title"] for row in rows] + [row["key"] for row in rows], key=len, reverse=True)
    if RULE_SOURCE in unread and not preview:
        # A source's title is its publisher's wording, and naming a source or its key states nothing.
        # Everything else is the site's own wording, which can state a rule without any figure in it.
        rule = re.compile(r"(?i)\bbusiness[\s-]+days?\b|\bwithin\s+(7|seven)\b|\bholiday\s+for\s+the\s+whole\b")
        for name in sorted(files):
            if not name.endswith(TEXT_FILES):
                continue
            text = (root / name).read_text(errors="replace")
            for title in titles:
                text = text.replace(title, " ")
            for found in rule.finditer(text):
                # An address may hold the words, as the address of a source or of a page that waits does.
                start = found.start()
                while start > 0 and not text[start - 1].isspace() and text[start - 1] not in "\"'<>":
                    start -= 1
                end = found.end()
                while end < len(text) and not text[end].isspace() and text[end] not in "\"'<>":
                    end += 1
                if "/" not in text[start:end]:
                    problems.append(f"{name}: says '{found.group(0)}' while the source of the rule hasn't been read")
                    break
    if "about/index.md" in files:
        named = [part for part in (root / "about/index.md").read_text().split("\n\n") if NAMES.search(part)]
        if len(named) > 1:
            problems.append("about/index.md: the generator's language is named in more than one paragraph")
        if len(named) == 1 and "not affiliated with or endorsed by Anthropic" not in named[0]:
            problems.append("about/index.md: the paragraph that names the generator's language doesn't say that the site isn't affiliated with or endorsed by its maker")

    for name in ("llms.txt", "llms-full.txt", "robots.txt", "sitemap.xml", "feed.xml", ".nojekyll", "assets/site.css", "favicon.svg"):
        if name not in files:
            problems.append(f"{name} is missing")
    if "llms.txt" in files and len((root / "llms.txt").read_text()) > LIMIT:
        problems.append("llms.txt is too long for tools to read whole")
    if "llms.txt" in files:
        for address in re.findall(r"\]\((https?://[^)\s]+)\)", (root / "llms.txt").read_text()):
            if address.startswith(base) and not target_exists(address[len(base):]):
                problems.append(f"llms.txt links to {address}, which isn't in the site")
    if "sitemap.xml" in files:
        tree = ElementTree.parse(root / "sitemap.xml")
        space = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9"}
        listed = [node.text for node in tree.findall(".//s:loc", space)]
        for address in listed:
            if not address.startswith(base) or not target_exists(address[len(base):]):
                problems.append(f"sitemap.xml lists {address}, which isn't in the site")
        for stamp in tree.findall(".//s:lastmod", space):
            if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", stamp.text):
                problems.append(f"sitemap.xml has the date {stamp.text}")
    if "feed.xml" in files:
        check_feed(root, base, parsed, home, changed, problems)
    if "llms.txt" in files and "llms-full.txt" in files:
        check_index(root, base, pages, parsed, home, problems)
    if "favicon.svg" in files and (root / "favicon.svg").read_text() != PICTURE.format(home[0].upper()):
        problems.append(f"favicon.svg: it should be {PICTURE.format(home[0].upper())!r}")
    if published:
        check_published(root, base, pages, parsed, changed, problems)
    for name in files:
        if name.endswith(".json"):
            json.loads((root / name).read_text())
        if name.endswith(".svg"):
            ElementTree.parse(root / name)

    for problem in problems[:50]:
        print("PROBLEM:", problem)
    print(f"{len(pages)} pages and {len(files)} files checked; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
