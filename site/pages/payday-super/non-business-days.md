---
title: Public holidays that aren't business days for Payday Super, 2026 to 2028
short_title: Weekdays that aren't business days
description: Each weekday from {{holidays-first}} to {{holidays-last}} that isn't a business day for Payday Super, because a whole State or Territory has a public holiday, and the few that aren't settled.
answer: A Payday Super count skips each weekday marked "No" here, for every employer in Australia, because it is a public holiday for the whole of at least one State or Territory. The days marked "Not settled", such as Melbourne Cup Day and Christmas Eve, may or may not be skipped.
order: 5
updated: auto
applies: Payday Super counts from {{holidays-first}} to {{holidays-last}}
source: sg-act
source: act-holidays
source: nsw-holidays
source: nt-holidays
source: qld-holidays
source: sa-holidays
source: tas-holidays
source: vic-holidays
source: wa-holidays
related: /payday-super/business-day/
related: /payday-super/due-date/
---
## 2026, from July

{{non-business-days 2026}}

## 2027

{{non-business-days 2027}}

## 2028, to the end of August

{{non-business-days 2028}}

Western Australia moves three of its holidays in 2028. Its Labour Day goes to the second Monday in March, its King's Birthday to the second Monday in June, and Western Australia Day from June to November. So {{day 2028-03-06}} and {{day 2028-06-05}}, which would have been holidays there under the old rules, are business days. A calendar or a payroll program that hasn't caught up may still skip them, and give a date after the right one.

A day marked "Not settled" is one that the Act and the lists don't settle: some places in the State keep the holiday on another day, or it covers the evening only, or the State hasn't listed it yet. The tables of due dates have a second date in brackets wherever a count passes one, and the first is the one to go by. [What these days are](/payday-super/business-day/#days-that-aren-t-settled).

The same days are in [a calendar file](/calendars/non-business-days.ics) to lay over your own calendar, and in files of data: [CSV](/data/non-business-days.csv), [JSON](/data/non-business-days.json).

## Every holiday, with its source

The lists above are worked out from this table of the public holidays of every State and Territory. Its `source` column says which of the lists under Sources each one was read from. It also has the holidays that fall on weekends, which don't change a count.

A row marked "expected" isn't on its State's list as it stands here:

- New South Wales's list ends with 2027, so its nine rows for 2028 are expected.
- The Australian Capital Territory's file disagrees with itself about two days. It has Labour Day 2026 on a Tuesday while saying that it is "Always on a Monday", and Australia Day 2028 on the 27th while saying that it is "Always celebrated on 26 January". This table has the Monday and the 26th. The file also has no extra holiday for Boxing Day in 2026, which was a Saturday.
- Victoria's list doesn't have the Friday before the 2027 AFL Grand Final yet.

Only the last of these bears on a due date. On each of the other days another State's list has a holiday too.

{{data public-holidays date weekday jurisdiction name scope status source}}

The files also say what puts each holiday on its date, and have a column for the Tax Office's own table of holidays, which is empty because that table hasn't been read.
