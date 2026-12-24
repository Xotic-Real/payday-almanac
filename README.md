# Payday Almanac

**The site: https://xotic-real.github.io/payday-almanac/**

If you pay on this day, when does super have to be in the employee's fund? This is the source of a small
reference site that answers that for Australian payrolls, for every payday from July 2026 to June 2028, with
the public holidays that each count skips. Every page is a plain file with no scripts, cookies or analytics,
and every table can also be downloaded as CSV, JSON or a calendar file.

This repository holds the site's pages and data (`site/`), the program that builds them (`ssg/`),
that program as it was compiled for publishing (`bin/`), and the separate programs that check the
result (`tools/`).

Not affiliated with the Australian Taxation Office or any government. General information about
dates, not tax, legal or financial advice.

## How a date gets onto the site

1. **A source is read and recorded.** `site/sources.csv` lists each outside source with the day it
   was read and the SHA-256 of what was read. A page names the sources that it rests on. The
   generator leaves out any page whose sources haven't been read, and any page that still carries
   a note of wording to compare with its source. Nobody types a "checked" date onto a page.
2. **The generator works the date out.** `site/data/public-holidays.csv` has one row for each
   holiday of each State and Territory, with its scope, how its date is fixed, and whether the row
   has been found on the official list. The generator checks the table against the rules that fix
   most holidays, and refuses to count past the end of the table.
3. **A second program works it out again.** `tools/due_check.py`, `tools/page_check.py` and
   `tools/cycle_check.py` share no code with the generator. They recompute every date in every
   table, page, data file and calendar file, and any difference stops the build.
4. **What was compared stays as it was.** `tools/compared.json` has a hash of each list's rows and of
   every quotation, written when they were compared with the kept copy of their source. The key
   statements of the rule, and the limits that the site owns up to, stand a second time in
   `tools/page_words.py`. A row, a quotation or one of those sentences that changes on its own stops
   the build, and so does a holiday that the `holidays` package on PyPI, a list kept by other people,
   has on another day.
5. **The built site is checked from the outside.** `tools/site_check.py` parses every page
   strictly, follows every link, and holds the site to its promises: no scripts, nothing loaded
   from another host, no claim that the site hasn't earned, and a Markdown copy of each page with
   the same words and figures.
6. **Two compilers have to agree.** The site that is published is written by `bin/ssg`. The same
   source is compiled again by the Rust compiler, and the two programs have to write the same
   files, byte for byte, or nothing is published.

## The language, and what it does and doesn't show

The generator is written in the Rust dialect of [Rattle](https://github.com/anthropics/rattle), a
research-preview language from Anthropic, and `bin/ssg` is compiled by the Rattle compiler. This
project is not affiliated with or endorsed by Anthropic.

Rattle's authors describe it as a research preview that is not maintained, has not had a security
audit, has known holes and is not for production use. So the program runs only when the site is
built, on this repository's own files, and nothing is published unless the Rust-compiled program
writes the same files.

Rattle can check proofs about a program. **This program has none**: nothing here has been proved.
What the site calls "tested" is listed, with its range, on the site's About page. The language is
not a reason to trust a date. The checks above are.

## Building and checking

The checking tools need Python 3.13 and the pinned packages in `tools/requirements.txt`. The second
build needs a Rust toolchain. `bin/ssg` runs on x86-64 Linux with AVX2.

```sh
python -m pip install --require-hashes --no-deps -r tools/requirements.txt
tools/check_all.sh
```

`tools/check_all.sh` builds the site into `_site` with `bin/ssg`, builds it again with `cargo`, compares
the two, and runs every checker. It builds for the address in `site/site.conf`, or for one given after it.

`site/pages.lock` records what each page said when it was last accepted, and a build refuses a page or a
setting that has changed since. It doesn't cover the payment address, `404.md`, a page's `short_title` or
`order`, the files in `static/`, or the lists that the program makes by itself. To accept a change, first
look at what it does to every page and file, those included, then build with today's date, which prints the
pages that it accepts and dates them:

```sh
tools/what_changed.sh
bin/ssg build site _site --accept YYYY-MM-DD
```

To look at the pages that are still held back, build a preview, which marks
every page as a draft and tells search engines to stay away:

```sh
(cd ssg && cargo build --release)
ssg/target/release/ssg build site ../preview --preview
```

To rebuild `bin/ssg` you need the Rattle compiler, which builds itself from source over some hours. After
that a build of the generator takes seconds:

```sh
tools/rattle_build.sh ../rattle/rattle/build/rattle ../rattle/rattle ../work
tools/rattle_build.sh ../rattle/rattle/build/rattle ../rattle/rattle ../work --test
```

## The way to pay

The site can show one Bitcoin address, which starts with `bc1`, or no way to pay at all. To add one, make the
file `site/bitcoin-address.txt` with the address in it and nothing else, in groups of four or in one piece.
Nothing else has to change, and the file isn't one of those that come with the site, so a new copy of them
never takes it away.

The build then has a support page with the address as text, as a link for a wallet and as a QR code, and a
line that leads to it at the foot of every page. An address whose checksum is wrong stops the build.
`tools/support_check.py` reads the QR code back, and searches every file of the site for any other address. No
check can tell whose address it is: compare the one on the page with the one on the wallet's own screen, every
character of it.

Anyone can read the file and its history, so never put a wallet's recovery words, a private key or an extended
public key (`xpub`, `zpub`) in it. The build refuses what looks like one, and by then it is in the history.

## Reading a source

```sh
python tools/read_source.py fetch nsw-holidays         # keeps a copy in .sources/, which isn't committed
python tools/read_source.py rows nsw-holidays          # looks for each confirmed row in that copy, and prints what it leaves to you
python tools/read_source.py rows nsw-holidays --seen   # the same, once every printed line has been looked at
python tools/read_source.py quotes                     # finds each page's quotations in the copies
python tools/read_source.py record nsw-holidays SHA256 --again 2027-03-31
```

`GATE.md` has the whole order of work.

A row of the holiday table is `drafted` until its date and name have been found on the official
list that it names, `confirmed` once they have, and `expected` when the list shows the day as still
to be fixed. A page is published only when no row that it counts past is a draft.

## Publishing

A push to `main` runs `tools/check_all.sh` and publishes the result to GitHub Pages if every check
passes. In a private repository the same run checks everything and publishes nothing. GitHub gives the
address that the site is served at, and the pages lead to the repository that the address names, so a copy
under another account needs no setting changed. After publishing, the workflow tells the search engines that
take part in IndexNow which pages have changed, or every page on the first push and when somebody starts it by hand.

The files can be put there without git too. GitHub's upload page takes up to 100 files at a time, and leaves
out every name that starts with a dot without saying so. So drag everything else onto it, and make the two
files in `.github/workflows/` with "Create new file". Each change made on GitHub's own pages is public with the
time zone of the browser that made it.

The repository has no secret and the workflow uses none. Before a push, `tools/push_check.sh`
looks through every commit, message and file for names, addresses, folders and keys that aren't meant to
be public. A second workflow reads the sources each week, and fails when one of them has changed or when
it could read none of them. GitHub switches such scheduled workflows off after 60 days without a commit,
and they can be switched on again from the Actions page.

## Licences

The generator and the tools are under the Apache License 2.0 (`LICENSE`). The tables that the site
publishes are under Creative Commons Attribution 4.0. What the site quotes or lists from government
sources is under their own terms, which `NOTICE` names. `bin/ssg` contains Rattle's standard library,
whose licence and notices, with those of the projects that it adapts, are in `third_party/rattle/`.
