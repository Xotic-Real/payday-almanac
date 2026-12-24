#!/usr/bin/env python3
"""Tells the search engines that take part in IndexNow which pages have just changed.

It runs after the site is deployed. It reads the site's sitemap, keeps the pages whose date is within a
few days of today, and sends their addresses to api.indexnow.org with the site's key. The key isn't a
secret: the site publishes it at /KEY.txt, which is how a search engine knows the request is the site's.

Usage: python tools/indexnow.py SITE [--days N] [--dry-run]
  SITE  the address that the site is served at, or a folder that holds a build of it

Nothing is sent when the site has no key (indexnow: in site/site.conf), when it asks not to be indexed,
or when no page has changed lately. A failure here never undoes a deployment: it is reported, and no more.
"""
import argparse
import datetime
import json
import pathlib
import re
import sys
import time
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
ENDPOINT = "https://api.indexnow.org/indexnow"
AGENT = "Mozilla/5.0 (compatible; site-notify)"


def reader(site):
    """A function that gives the text of one of the site's files, or None if it isn't there."""
    if site.startswith("https://"):
        base = site.rstrip("/")

        def read(name):
            # A new deployment can take a little while to be served.
            for attempt in range(6):
                try:
                    request = urllib.request.Request(f"{base}/{name}", headers={"User-Agent": AGENT})
                    with urllib.request.urlopen(request, timeout=30) as response:
                        return response.read(5_000_000).decode("utf-8", errors="replace")
                except (urllib.error.URLError, TimeoutError):
                    time.sleep(10)
            return None

        return read
    folder = pathlib.Path(site)

    def read(name):
        path = folder / name
        return path.read_text() if path.is_file() else None

    return read


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("site")
    parser.add_argument("--days", type=int, default=2)
    parser.add_argument("--today", help="the day to count from, for testing")
    parser.add_argument("--dry-run", action="store_true")
    arguments = parser.parse_args()

    key = None
    for line in (ROOT / "site" / "site.conf").read_text().splitlines():
        if line.startswith("indexnow:"):
            key = line.split(":", 1)[1].strip()
    if not key:
        print("the site has no IndexNow key, so nothing was sent")
        return 0
    read = reader(arguments.site)
    robots = read("robots.txt")
    sitemap = read("sitemap.xml")
    if robots is None or sitemap is None:
        print("the site's robots.txt or sitemap.xml couldn't be read, so nothing was sent")
        return 0
    if (read(f"{key}.txt") or "").strip() != key:
        print("the site doesn't publish the key, so nothing was sent")
        return 0
    if re.search(r"^Disallow: /$", robots, re.M):
        print("the site asks not to be indexed, so nothing was sent")
        return 0

    today = datetime.date.fromisoformat(arguments.today) if arguments.today else datetime.datetime.now(datetime.timezone.utc).date()
    pages = re.findall(r"<url><loc>([^<]+)</loc><lastmod>(\d{4}-\d{2}-\d{2})</lastmod></url>", sitemap)
    recent = [address for address, day in pages if 0 <= (today - datetime.date.fromisoformat(day)).days <= arguments.days]
    if not recent:
        print(f"none of the {len(pages)} pages changed in the last {arguments.days} days, so nothing was sent")
        return 0
    listed = re.search(r"^Sitemap: (https://\S+)/sitemap\.xml$", robots, re.M)
    host = re.match(r"https://([^/]+)", recent[0])
    if not listed or not host or not all(address.startswith(listed.group(1) + "/") for address in recent):
        print("the sitemap's addresses aren't under the address that robots.txt gives, so nothing was sent")
        return 0
    body = {"host": host.group(1), "key": key, "keyLocation": f"{listed.group(1)}/{key}.txt", "urlList": recent}
    if arguments.dry_run:
        print(json.dumps(body, indent=2))
        return 0
    request = urllib.request.Request(ENDPOINT, data=json.dumps(body).encode(), headers={"Content-Type": "application/json; charset=utf-8", "User-Agent": AGENT})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            print(f"sent {len(recent)} addresses; the answer was {response.status}")
    except urllib.error.HTTPError as why:
        print(f"sent {len(recent)} addresses; the answer was {why.code}")
    except (urllib.error.URLError, TimeoutError) as why:
        print(f"the addresses couldn't be sent: {why}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
