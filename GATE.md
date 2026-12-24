# Reading the sources

Every page of the site that rests on an outside source is held back until that source has been read and
recorded in `site/sources.csv`. This file is the order of work for that reading, the first time and each
time it is done again. Nothing in it is a statement of the law: the sources are.

A reading is done by an AI assistant or by a person. Either way the site says who did it, in `source_note`
in `site/site.conf`, and "no person has checked every row" stays there until a person has.

## Before you start

- The sources are on government sites. Either the machine can reach them, or someone saves each page from
  a browser and hands the files over (`fetch KEY --file SAVED_PAGE`). The Tax Office's site and the ACT's
  legislation register refuse programs. That refusal is respected: a person saves the page.
- `python -m venv .venv && .venv/bin/pip install --require-hashes --no-deps -r tools/requirements.txt`
- The Northern Territory's Act is a PDF file, and reading it needs `pdftotext`.
- `tools/check_all.sh` passes before anything is changed.
- Files that came in a zip are the ones that are published. Compare the days in `_site/sitemap.xml`, which
  the line above has just built, with those in the published site's `sitemap.xml`. An older set would take
  back what a later reading changed, and no check would notice.

## The order

1. `sg-act`: the Superannuation Guarantee (Administration) Act 1992. The definitions in section 6, and
   sections 17A, 18A and 18C, are the rule that every due date rests on. `payday-super-act` has the day
   that the rule starts.
2. `out-of-cycle` and `out-of-cycle-es`: the determination on payments outside the usual pay run, and its
   explanatory statement, which has the Tax Office's own dated example.
3. The eight lists of holidays: `act-holidays`, `nsw-holidays`, `nt-holidays`, `qld-holidays`,
   `sa-holidays`, `tas-holidays`, `vic-holidays`, `wa-holidays`.
4. `ato-holiday-table`: the Tax Office's own table of public holidays, if someone can save it. It would
   settle the days that the other sources leave open.

## One source

```
python tools/read_source.py fetch KEY
```

This keeps a copy in `.sources/`, which is never committed, and prints its SHA-256. Where the record gives
a `document` beside the address, the copy is of that: the file that the page itself shows or links to. Now
read the copy, not a summary of it and not a search result, against every page whose `source:` line names
KEY:

- A page states only what the source states. What a page puts in quotation marks is the source's own
  words, with the section that they are in.
- An `unchecked:` line at the top of a page names one thing that is still to be compared. A page with such
  a line is held back. When the page agrees with the source, delete the line.
- If the source says something else than the page, the page changes. If you can't tell, the line stays.

Then look for every quotation in the copies, and record the reading:

```
python tools/read_source.py quotes
python tools/read_source.py record KEY SHA256 --again YYYY-MM-DD
```

`record` refuses a hash that isn't the hash of the kept copy. `--again` is the day by which the source is to
be read again, and the site prints it.

## A list of holidays

Between `fetch` and `record`, go through every row of `site/data/public-holidays.csv` whose `source` is
that list, and through the list itself for days that the table lacks.

| What the list shows | The row |
|---|---|
| The day, for that year | `status` is `confirmed` |
| The holiday, but not yet that year | `status` is `expected` |
| A day that breaks the list's own rule | `status` is `expected`, on the day that the rule gives |
| A day that the table lacks | add the row; `basis` says why it is on its date |
| Nothing like the row | delete the row |

`scope` is `whole` for a holiday of the whole State or Territory and the whole day, `part` for one of
only part of the State or Territory, `part-day` for one of only some hours of the day, and `disputed`
where some places in the State keep the holiday on another day. Then:

```
python tools/read_source.py rows KEY
python tools/read_source.py rows KEY --seen
```

Every confirmed row has to be found in the kept copy, its date near its name. A row that is `NOT FOUND`
isn't confirmed. The first command prints what it leaves to you: each day of the list that the table lacks,
each row that isn't both confirmed and `whole`, and with `--weak` each row whose day stands near its name
with no weekday or year. It can also be wrong about a row that it finds, since a date can stand near a name
that isn't its own, so it doesn't replace going through the rows. The second command, given once you have
looked, writes the hash of the rows into `tools/compared.json`. From then on a row that changes without
being compared again stops the build, and `record` refuses a list whose rows haven't been compared with the
copy that it records. Two of the lists are laws that give rules and not dates: the Northern Territory's Act
and Tasmania's. For those, `tools/holiday_laws.py` works out each year's days from the Act's words, and
`rows` looks for the words in the copy and compares the days with the table.

A second list, kept by other people, is compared with the table on every build. A day that a State has declared
since that list was made is in the table alone, and stops the build until the day and the reason are in
`KNOWN` in `tools/holidays_draft.py`.

## The Tax Office's table

Until it has been read, `site/kernel.conf` says `ato_table: none`, and every day whose reach or hours are
in doubt stays open: a count past it is shown with two dates.

Once it has been read, with the Act:

```
ato_table: FIRST LAST ato-holiday-table sg-act
```

FIRST and LAST are the first and last days that the table itself covers. Inside them, every Monday to
Friday row of the holiday table whose scope isn't `part` says in its last field what the Tax Office's
table has for that day: `listed` or `unlisted`. Outside them the field stays empty. The generator and
`tools/due_check.py` both refuse a table that breaks this. `python tools/read_source.py rows
ato-holiday-table` compares that field with the kept copy, day by day, and takes `--seen` like the others.

A day that a State's own list has for the whole State and the whole day, and that the Tax Office's table
leaves out, stays open: the site doesn't choose between two sources. A listing never turns an `expected`
row into a settled one.

Then change what the pages say of that table: the last line of `non-business-days.md`, which says that it
hasn't been read, and in `business-day.md` the part on days that aren't settled, which says why each is open.

## Words that a reading can make untrue

Some sentences are true only of the lists as they were read: why a row is `expected`, and that the Tax
Office's table hasn't been read. `tools/page_words.py` has each of them beside the rows that it is about, and
the build stops when the two no longer agree. Change the page first, and then that file.

## Where the tables end

`holidays_last` in `site/kernel.conf` is the last day that the holiday table covers. `paydays_last` is the
last payday whose longest count still ends inside it, and the generator refuses a later one.

The table may run past the end of one State's list only while every weekday holiday in the stretch is
confirmed by another State's list. The rows of the list that stopped are `expected` there. New South
Wales's list ends with 2027, and each weekday holiday that it would have from January to August 2028 is
confirmed by others, so the table runs to 31 August 2028. If a weekday rests on expected rows alone, the
counts past it have two dates, or the table ends before it.

The generator also has rules of its own for the day of each holiday (`ruled` in `ssg/src/calendar.rs`), which
hold the table to them, and it refuses a table that goes on after they end. They end with 2028. To go
further, read the lists for the later days, add their rules there, and compile `bin/ssg` again as README.md
says. That needs the Rattle compiler, which takes hours to build, so allow for it.

## Changing the program

The scripts in `tools/` have their own copy of what the generator writes by itself: the notes in the calendar
files, `robots.txt`, the first lines of `llms.txt`, the columns of each table and what each file of data says of
itself. To change one of those, change it in `ssg/src/` and in the script that then stops, each by hand. When
a script stops a build that nobody meant to change, find out which of the two is right before touching either.

## Afterwards

```
tools/what_changed.sh
bin/ssg build site _site --accept YYYY-MM-DD
tools/check_all.sh
```

The first shows every line that the reading changed on the site, and at the end each published due date that
moved: look at each. The second accepts them, dated with the day that you give. The third builds the site
with both compilers, works every date out again with separate programs, and reads every page and calendar
file back. Then look at the pages before anything is published.

An owner who uploads the files by hand gets a folder of them without the names that start with a dot, which
GitHub's upload page leaves out ("Publishing" in README.md). Give them three more things: the text of a workflow
that changed, to paste over the old one; the names of the files that went away, since an upload deletes nothing;
and a zip of every file as it is now, dot names too, but without `.git/`, `.sources/`, `_site/` and
`ssg/target/`. The next reading starts from that zip. `site/bitcoin-address.txt` is the owner's own file and may
not be among the files that you have: leave it out, and say that it stays.

## Reading again

The sources change. Each is read again by the day that the site prints as "To be read again by", and
sooner if `python tools/read_source.py check` says that one now reads differently. The weekly workflow
runs the same command.

- by 31 March 2027
- by 30 June 2027
- by 16 August 2027
- by 30 November 2027

A date that has been published isn't changed silently. If a reading moves one, `/changes/` says which date
moved, from what to what, and why, under its own heading at the top. Take the dates from the end of
`tools/what_changed.sh`, which says whether each is the 7-day or the 20-day one, and write them as
`{{day YYYY-MM-DD}}`, `{{due YYYY-MM-DD}}` and `{{due20 YYYY-MM-DD}}`, like every other date on the site.
