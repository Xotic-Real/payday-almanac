---
each: pay-year
title: Monthly paydays in {{year-name $YEAR}}: when does yours fall on a weekend?
short_title: Monthly paydays in $YEAR
description: For each day of the month that a monthly payroll might pay on, the months from {{year-first $YEAR}} to {{year-last $YEAR}} in which it falls on a Saturday or a Sunday.
answer: A monthly payday on the 15th falls on a weekend in {{weekend-months $YEAR 15}}. One on the last day of the month falls on a weekend in {{weekend-months $YEAR last}}. The table has every day of the month.
applies: {{year-first $YEAR}} to {{year-last $YEAR}}
updated: auto
order: 40
---
{{monthly-paydays $YEAR}}

The dates that super is due on are in other tables: [by payday](/paydays/), for monthly pay on the 15th or the last day, and [by month](/due-dates/), for any day.

## How to read the table

Find the day of the month that you pay on. The two columns list the months in which that day is a Saturday or a Sunday. In all the other months it is a weekday.

A month that is too short to have the 29th, 30th or 31st isn't counted in those rows. If you pay on the last day of each month, use the last row.

The 1st, 8th, 15th, 22nd and 29th of a month always fall on the same weekday, so their rows match.
