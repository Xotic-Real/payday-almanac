---
each: pay-year
title: How many weekdays are in {{year-name $YEAR}}?
short_title: Weekdays in $YEAR
description: The number of days and of weekdays, Monday to Friday, in each month from {{year-first $YEAR}} to {{year-last $YEAR}}, before public holidays are taken out.
answer: There are {{weekday-total $YEAR}} weekdays, Monday to Friday, from {{year-first $YEAR}} to {{year-last $YEAR}}. Public holidays aren't taken out of that count, because they differ from State to State.
applies: {{year-first $YEAR}} to {{year-last $YEAR}}
updated: auto
order: 30
related: /payday-super/non-business-days/
---
{{weekdays-by-month $YEAR}}

## What the count is for

A count of weekdays is the starting point for a daily rate, a roster or a budget. To get working days, take out the public holidays that fall on a weekday where you are. They aren't taken out here, because each State and Territory has its own.
