---
each: weekday, year
title: Payday Super due dates when payday is a {{weekday-name $WEEKDAY}}, $YEAR
short_title: {{weekday-name $WEEKDAY}} paydays, $YEAR
description: Every {{weekday-name $WEEKDAY}} payday from {{year-first $YEAR}} to {{year-last $YEAR}}, weekly and fortnightly, with the date super has to be in the fund and a calendar file to subscribe to.
answer: Pay every {{weekday-name $WEEKDAY}} in $YEAR and there are {{cycle-count $WEEKDAY 0 $YEAR}} paydays. The first is {{cycle-first $WEEKDAY 0 $YEAR}}, and its super has to be in the fund by {{cycle-first-due $WEEKDAY 0 $YEAR}}.
order: {{weekday-number $WEEKDAY}}
updated: auto
source: sg-act
---
The second column is the last day for the money to be in the employee's fund, [7 business days after payday](/payday-super/due-date/). The third has the public holidays that the count skips, and [this list](/payday-super/non-business-days/) has their names.

On this page: [weekly pay](/paydays/$WEEKDAY-$YEAR/#paid-every-$WEEKDAY) · [fortnightly pay, first cycle](/paydays/$WEEKDAY-$YEAR/#paid-every-second-$WEEKDAY-first-cycle) · [fortnightly pay, second cycle](/paydays/$WEEKDAY-$YEAR/#paid-every-second-$WEEKDAY-second-cycle) · [calendar files](/paydays/$WEEKDAY-$YEAR/#calendar-files-for-$WEEKDAY-paydays).

{{year-nav $YEAR /paydays/$WEEKDAY-}}

{{two-dates}}

## Paid every {{weekday-name $WEEKDAY}}

{{cycle-count $WEEKDAY 0 $YEAR}} paydays in $YEAR.

{{cycle-months $WEEKDAY 0 $YEAR /paydays/}}

{{due-cycle $WEEKDAY 0 $YEAR}}

## Paid every second {{weekday-name $WEEKDAY}}, first cycle

The cycle that has {{cycle-anchor $WEEKDAY 1}} as a payday: {{cycle-count $WEEKDAY 1 $YEAR}} paydays in $YEAR.

{{due-cycle $WEEKDAY 1 $YEAR}}

## Paid every second {{weekday-name $WEEKDAY}}, second cycle

The cycle that has {{cycle-anchor $WEEKDAY 2}} as a payday: {{cycle-count $WEEKDAY 2 $YEAR}} paydays in $YEAR.

{{due-cycle $WEEKDAY 2 $YEAR}}

## Calendar files for {{weekday-name $WEEKDAY}} paydays

Each due date is an all-day event. The files have every payday from {{paydays-first}} to {{paydays-last}}, and an event that says where they end.

{{cycle-calendars $WEEKDAY}}

To subscribe, copy the link's address into your calendar app's option to add a calendar from a web address. Opening the file instead makes a copy, which won't get later corrections.

## Paydays with another date

- A payday that moves, such as one brought forward before a public holiday, has its own due date. Look up the day you actually pay in [the tables by month](/due-dates/).
- The first contribution for a new employee has 20 business days. [The tables by month](/due-dates/) have that date too.
