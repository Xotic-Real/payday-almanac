---
title: Sources: what this site was read from, and when
short_title: Sources
description: Each source behind the tables on this site, with a link to it, the day it was read, a hash of what was read and the day by which it is to be read again.
answer: A page that rests on an outside source is published only after that source has been read and the reading recorded here. A page that rests only on the calendar needs no source.
updated: auto
---
## How a source is recorded

When a source is read, the day and the SHA-256 hash of the bytes that were read go into one table. The program that builds this site reads that table. Each page names the sources that it rests on, and if one of them has no day and no hash, the program leaves the page out. Nobody types a "checked" date onto a page.

Reading a source means that the dates and rules on the pages were compared with it on that day. It doesn't mean that the source hasn't changed since. The day of a reading is the day in Coordinated Universal Time, which for part of each day is the day before the one in Australia.

The hash lets the site's maker tell whether a later copy differs from the one that was read. It proves nothing to a reader, who can't see that copy: the link to the source is there so that anyone can compare a date with the source itself.

## The sources

{{sources}}

Download the record: [CSV](/data/sources.csv), [JSON](/data/sources.json).

Text of the Acts, the determination and its explanatory statement is sourced from the Federal Register of Legislation at {{read-day sg-act}}, under the [Creative Commons Attribution 4.0 licence](https://creativecommons.org/licenses/by/4.0/). For the latest information on Australian Government law please go to [www.legislation.gov.au](https://www.legislation.gov.au).

The names and dates of the public holidays of Queensland and Victoria are from the lists of the State of Queensland and the State Government of Victoria, both under the same licence, and are rearranged here into one table with those of the other States and Territories. The other lists were read for facts only, and keep their own terms.

## Pages that are waiting

{{waiting}}
