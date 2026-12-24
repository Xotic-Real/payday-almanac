---
each: pay-year
title: How many paydays are in {{year-name $YEAR}}?
short_title: Paydays in $YEAR
description: The number of weekly and fortnightly paydays from {{year-first $YEAR}} to {{year-last $YEAR}} for each weekday, and which pay cycles have 53 weekly or 27 fortnightly paydays.
answer: In $YEAR a weekly cycle has 53 paydays if you pay on {{long-weekdays $YEAR}}, and 52 on any other day. A fortnightly cycle has 27 paydays only if it has a payday on {{long-fortnights $YEAR}}. All the other fortnightly cycles have 26.
applies: {{year-first $YEAR}} to {{year-last $YEAR}}
updated: auto
order: 1
related: /pay-cycles/53-weekly-paydays/
related: /pay-cycles/27-fortnightly-paydays/
related: /paydays/
---
{{year-shape $YEAR}}

## Weekly pay

{{weekly-counts $YEAR}}

## Fortnightly pay

Find your cycle by its first payday on or after {{year-first $YEAR}}. It is one of these fourteen days.

{{fortnightly-counts $YEAR}}

## Why it matters

An extra payday in the year means one more pay run in that year. What that means for anyone's pay is a matter for the award, agreement or contract, and this page says nothing about it.

These counts are of the days that a cycle lands on. If you pay early when a payday falls on a public holiday, and that moves the first or the last payday into another year, the count changes by one.
