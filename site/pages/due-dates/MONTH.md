---
each: month
title: Payday Super due dates for paydays in {{month-name $MONTH}}
short_title: {{month-name $MONTH}}
description: The date super has to be in the fund for every payday in {{month-name $MONTH}}: 7 business days after payday, with each public holiday that the count skips.
answer: For a payday in {{month-name $MONTH}}, super has to be in the employee's fund within 7 business days. Pay on {{example-payday $MONTH}} and the fund has to have it by {{example-due $MONTH}}.{{month-later $MONTH}}
order: {{month-number $MONTH}}
updated: auto
source: sg-act
---
Find the day you pay on. The second column is the last day for the money to be in the fund, not the day to send it.

{{two-dates $MONTH}}

{{due-month $MONTH}}

{{month-summary $MONTH}}

The count starts the day after payday. It skips Saturdays, Sundays and any day that is a public holiday for the whole of a State or Territory, wherever the employer is. A payday on a weekend, or on a public holiday for the whole of a State or Territory, has the same due date as the business day before it. [How the count works](/payday-super/due-date/).

A bonus or back pay outside the usual pay run has until 7 business days after the employee's next regular payday, if they are then paid on it. If they have left, or that payday passes without a payment to them, count from the day that it is paid. [When super on a bonus, back pay or final pay is due](/payday-super/bonus-back-pay/).

## Days that these counts skip

These are the weekdays that a public holiday bears on, from the day after the month's first payday to the last date in the tables on this page. Each is out of the counts unless its line says otherwise.

{{month-holidays $MONTH}}

A holiday for only part of a State, such as a show day, is still a business day. [What counts as a business day](/payday-super/business-day/).

## A new employee's first contribution

The first contribution to a fund for an employee has 20 business days after payday, and super for their next few paydays isn't due before that day either. [When super is due for a new employee](/payday-super/new-employee/).

{{two-dates $MONTH 20}}

{{due-month-20 $MONTH}}

## Other ways to get these dates

- [Every payday of {{month-year $MONTH}} as a CSV file](/data/payday-super-due-dates-{{month-year $MONTH}}.csv), or [as JSON](/data/payday-super-due-dates-{{month-year $MONTH}}.json).
- [A table for your payday's weekday](/paydays/), or for monthly pay, with a calendar file of due dates.

{{month-nav $MONTH}}
