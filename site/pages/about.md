---
title: How these dates are worked out, and what was checked
short_title: About
description: How each table is computed, what the build checks before a page is published, what it doesn't check, who wrote the site, and what the site doesn't do.
updated: auto
related: /sources/
related: /changes/
related: /payday-super/due-date/
related: /payday-super/non-business-days/
---
## What the site is

A set of tables of dates for people who run a payroll in Australia. One program makes every page. The site isn't affiliated with the Australian Taxation Office or any government. It gives general information about dates. It doesn't give tax, legal or financial advice, and it doesn't know your circumstances.

One person runs the site and prefers not to be named. An AI assistant wrote the programs and the pages, and read the sources.

## How a table is worked out

There are two kinds of table.

1. **Pay-cycle tables** come from the calendar alone: how many of each weekday a year or a month has, and so how many paydays a weekly or fortnightly cycle has in it.
2. **Due-date tables** are worked out from [the rule in the Act](/payday-super/due-date/) and from [a table of the public holidays](/payday-super/non-business-days/) of every State and Territory. Both come from government sources. A page that rests on a source which hasn't been read is held back.

The program writes every page, data file and calendar file in one run, so the pages can't disagree with the files.

## Three words that the site uses with care

**Tested** always comes with what was tested and how far.

- The calendar arithmetic is tested for every day of 450 years, from 1600 to 2049: the day number of each date and the date of each day number agree.
- Every due date on these pages, in the data files and in the calendar files is worked out again by a second program, and so is every pay-cycle table. The same AI assistant wrote it, but in another language and with that language's own calendar. If the two differ anywhere, nothing is published. This catches a slip in the code. It can't catch a rule that both programs got wrong in the same way.
- The dates in the Tax Office's own example for [a payment outside the usual pay run](/payday-super/bonus-back-pay/) come out the same here.
- Every quotation of three words or more is looked for in the copy of its source, word for word, when the source is read.
- Every page is read by a strict parser, and every link on the site is followed.

**Read from a source** means that a named page of a government site was fetched on a stated day and what it says was copied into the site's tables. The AI assistant did the reading, and no person has checked every row. [The record of sources](/sources/) gives each source, the day it was read and a hash of what was read.

A holiday that is added after these tables were made can only move a date later. A holiday that is moved or revoked after its list was read could leave a date here one day after the right one, until the list is read again. That is why each page says by which day its sources are to be read again.

**Updated** on a page is the day that its words or figures last changed. The program sets the day when it finds a change, so it can't be moved by hand. [Corrections and changes](/changes/) lists the pages by that day.

The site uses no stronger word than these for itself, and it promises no date. [The terms](/terms/) say what that means for a reader.

## What the program refuses

It refuses a table of holidays that breaks its own rules: one that is out of order, has a weekday that doesn't match its date, has a day outside the range it claims to cover, or lacks a holiday that the fixed rules put there, such as Easter Monday. It refuses a payment address with a wrong checksum. It refuses a link to a page that doesn't exist.

## How the site is built

The program is written in the Rust dialect of Rattle, a research-preview language from Anthropic. This site is not affiliated with or endorsed by Anthropic. The language's authors say that it has known holes, hasn't had a security audit and isn't for production use. So the program runs only when the site is built, on the site's own files, and what it writes is published only if the same source, compiled by the Rust compiler, writes the same files, byte for byte. The language is not a reason to trust a date: the checks listed above are.

## No cookies, scripts or analytics

The pages have no scripts, no cookies, no analytics and no advertising, and they load nothing from any other site. The site is a folder of plain files. The company that hosts the files keeps its own server logs, and [the privacy page](/privacy/) says what it can see.

## Mistakes

If a date here is wrong, [the table of holidays](/payday-super/non-business-days/) is the first place to look. It is published in full, with the source of each row, so that anyone can check it.

{{report}}
