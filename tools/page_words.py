"""The sentences that have to stand on the site's pages, word for word.

The other checks work out tables, dates and counts. These are the statements that no program can work out:
what the site says of the rule, and the limits that it owns up to. Each is written here a second time, so
that a slip in one, or an edit that changes what the site says, stops the build until this file is changed
as well. A sentence with a date or a State in it has them from the table of holidays.

`page_check.py` compares them with the words of each page, without the addresses of its links.
"""
import datetime

from cycle_check import full, long_date, words

NAMES = {
    "ACT": "the ACT",
    "NSW": "New South Wales",
    "NT": "the Northern Territory",
    "QLD": "Queensland",
    "SA": "South Australia",
    "TAS": "Tasmania",
    "VIC": "Victoria",
    "WA": "Western Australia",
}
TERRITORIES = ("ACT", "NT")
NUMBERS = ["no", "one", "two", "three", "four", "five", "six"]
ACT = "Superannuation Guarantee (Administration) Act 1992, as in force from 1 July 2026 (Federal Register of Legislation)"
TABLE = "The public holidays come from this site's table of them, which gives the source of each."
UNREAD = "An AI assistant read the sources for this site, and no person has checked every row."
BONUS = "has until 7 business days after the employee's next regular payday"

ALWAYS = {
    "about": [
        "The site isn't affiliated with the Australian Taxation Office or any government.",
        "It gives general information about dates. It doesn't give tax, legal or financial advice, and it doesn't know your circumstances.",
        "One person runs the site and prefers not to be named. An AI assistant wrote the programs and the pages, and read the sources.",
        "tested for every day of 450 years, from 1600 to 2049:",
        "It can't catch a rule that both programs got wrong in the same way.",
        "The AI assistant did the reading, and no person has checked every row.",
        "This site is not affiliated with or endorsed by Anthropic.",
        "The language is not a reason to trust a date",
        "The company that hosts the files keeps its own server logs",
    ],
    "privacy": [
        "This site sets no cookies, runs no scripts, has no analytics or advertising, and loads nothing from any other site.",
        "its servers receive each request, with the address it came from and the name of the browser.",
        "This site's maker has no access to those logs.",
    ],
    "terms": [
        "It is not tax, legal or financial advice, it doesn't take your circumstances into account, and it is not a substitute for the Australian Taxation Office's own guidance or for a registered tax or BAS agent.",
        "they may be wrong or out of date, for example if a public holiday is declared after a table was made.",
        "the site is provided as is, with no warranty",
        "This site isn't affiliated with or endorsed by the Australian Taxation Office or any government.",
    ],
}

ONCE_READ = {
    ".": [
        "Under Payday Super, super has to be in the employee's fund within 7 business days after payday.",
        "The count of 7 business days starts the day after payday, and it skips Saturdays, Sundays and any day that is a public holiday for the whole of any State or Territory, wherever the employer is.",
        "The first contribution has 20 business days.",
        "Payday Super started on 1 July 2026. Before that, super was worked out for each quarter. Since then every payday has its own due date, and it is the day for the money to arrive in the fund, not the day to send it.",
        "What happens if super is paid late? The employer has to pay the super guarantee charge.",
        "A public holiday for the whole of any State or Territory isn't one, even if you are open.",
    ],
    "payday-super": ["Super has to be in the employee's fund within 7 business days after payday."],
    "payday-super/due-date": [
        "# When is super due after payday? Within 7 business days",
        " · Applies to: wages and other qualifying earnings paid from 1 July 2026 · ",
        "The rule covers every payday from 1 July 2026",
        "Super has to be received by the employee's fund by the end of the seventh business day after payday. The count starts the day after payday and skips Saturdays, Sundays and any public holiday for the whole of a State or Territory.",
        "Start with the day after payday. Payday itself isn't counted.",
        "Count each Monday to Friday, unless it is a public holiday for the whole of any State or Territory. It doesn't matter which State the employer, the employee or the fund is in.",
        "The seventh day you count is the last day for the fund to receive the money.",
        "not the day that it is sent.",
        "Yes, by up to 12 months.",
        "The first contribution to a fund for an employee, after they start, come back or change funds, has 20 business days.",
        "A bonus, back pay or some other payments outside the usual pay run have until 7 business days after the employee's next regular payday.",
        "If its own 7 business days end first, it has until the end of that longer period.",
        "That is 7 business days, not 7 days. The last day is at least 9 days after payday, because every count passes a weekend, and later when it passes a public holiday.",
        "Super doesn't have to be paid on the same day as wages, but it can be.",
        "When payday is a Saturday, a Sunday or a public holiday for the whole of a State or Territory, the last day is the same as for the business day before it, since either way the count starts on the next business day.",
        "Paying the day before one of those can bring the last day forward by a business day.",
        "This site gives no date to send by.",
        "Where a second date follows in brackets, super that arrives after the first may still be inside the period, and super that arrives after the second isn't.",
    ],
    "payday-super/late": [
        "# What happens if super is paid late under Payday Super?",
        " · Applies to: paydays from 1 July 2026 · ",
        "If the fund doesn't have all the super for a payday by its due date, the employer has to pay the super guarantee charge for that payday. The charge grows each day that something is missing. Missing super that the fund receives before the Tax Office works out the charge makes it smaller. A payment that the fund sends back doesn't count, and sending it again gets no extra time.",
        "That period ends 7 business days after payday, or on a later day in four cases.",
        "Contributions are applied in the order in which the fund receives them, and what has been applied to an earlier payday isn't there for a later one (sections 18C and 18D).",
        "This is the super for that payday that the fund hasn't received by the day before the Tax Office makes its assessment.",
        "This is an amount for each day on which something is still missing, at the general interest charge rate. It is worked out on everything that was missing at the end of the due date, even if part of it has arrived since, and on the earlier days' amounts, so it compounds (section 19A).",
        "This is 60% of the first two together (section 19B). Regulations can reduce it.",
        "if the employer didn't follow the rules on an employee's choice of fund.",
        "It has to be in the approved form, and lodged before the day on which the assessment is made.",
        "The charge is payable on that day (section 36). From then on, super that the fund receives doesn't make the charge for that payday smaller.",
        "brings a penalty of 25% of it, or 50% if the employer had such a penalty in the 24 months before (section 59C).",
        "None of the longer periods in section 18C(2) is for a payment that a fund sends back, so the fund has to have the new payment by the last day that the first one had.",
        "If the employee's super moves to a different fund instead, the first contribution to that fund has 20 business days after payday.",
        "the missing super, the notional earnings and any choice loading. It usually goes to a super fund (sections 64A and 65). The uplift isn't part of it.",
    ],
    "payday-super/new-employee": [
        "# When is super due for a new employee? 20 business days for the first contribution",
        " · Applies to: paydays from 1 July 2026 · ",
        "The first contribution to a fund after an employee starts has to be received by the end of the 20th business day after payday. Super for a later payday is due on that same day if its own 7 business days end sooner. Otherwise its own 7 business days apply. The same goes for an employee who comes back, or whose super moves to a different fund.",
        "which ends on the 20th business day after payday.",
        "This site doesn't decide which one applies to a payment.",
    ],
    "payday-super/bonus-back-pay": [
        " · Applies to: payments from 1 July 2026 that super is payable on · ",
        f"Super on a bonus or back pay that is paid outside the usual pay run {BONUS}. If it is paid on a regular payday, or no regular payday follows, as with a final pay, it has 7 business days from the day it is paid.",
        f"In other words, it {BONUS}. That is so even if the super for that payday has longer, for example after a change of fund.",
        "After someone's final pay there is no later regular payday for them, so the longer period can't apply.",
        "the next regular payday then passes without a payment to them, the advance has 7 business days.",
        "The super on each payment has 7 business days.",
    ],
    "payday-super/business-day": [
        " · Applies to: Payday Super due dates for paydays from 1 July 2026 · ",
        "A business day is any day except a Saturday, a Sunday, or a public holiday for the whole of any Australian State or Territory. A holiday in one State takes the day out of the count for every employer in Australia.",
        "A public holiday for only part of a State or Territory leaves the day in the count.",
        "Another State's holiday never makes a due date earlier",
        "Saturday and Sunday are never business days.",
        "The first is the date if the day is a business day. The second is the date if no such day in the count is one.",
        "Wherever there is a second date, the first is the one to go by. If the fund has the money by the first date, it doesn't matter how the day is settled. The second date may turn out to be after the right one, so don't rely on it. That holds for each of these days",
    ],
    "payday-super/non-business-days": [
        'A Payday Super count skips each weekday marked "No" here, for every employer in Australia, because it is a public holiday for the whole of at least one State or Territory.',
        'The days marked "Not settled", such as Melbourne Cup Day and Christmas Eve, may or may not be skipped.',
        "have a second date in brackets wherever a count passes one, and the first is the one to go by.",
    ],
}

# Where these words lead, wherever they are a link. The first five stand on every month's page.
LINKS = {
    "How the count works": "/payday-super/due-date/",
    "When super on a bonus, back pay or final pay is due": "/payday-super/bonus-back-pay/",
    "What counts as a business day": "/payday-super/business-day/",
    "When super is due for a new employee": "/payday-super/new-employee/",
    "A table for your payday's weekday": "/paydays/",
    "What these days are": "/payday-super/business-day/#days-that-aren-t-settled",
    "The table of holidays": "/payday-super/non-business-days/",
    "this site's table of them": "/payday-super/non-business-days/",
    "this list": "/payday-super/non-business-days/",
    "Weekdays that aren't business days": "/payday-super/non-business-days/",
    "7 business days after payday": "/payday-super/due-date/",
    "When super is due after payday": "/payday-super/due-date/",
    "the tables by month": "/due-dates/",
    "The tables by month": "/due-dates/",
    "The record of sources": "/sources/",
    "the About page": "/about/",
    "The privacy page": "/privacy/",
    "What happens if super is paid late?": "/payday-super/late/",
    "What if the fund sends the payment back?": "/payday-super/late/#if-the-fund-rejects-the-payment-or-sends-it-back",
    "What to do if it didn't arrive": "/payday-super/late/#if-it-is-your-super",
    "the first contribution to that fund": "/payday-super/new-employee/",
    "When to send it": "/payday-super/due-date/#when-to-send-it",
    "four cases": "/payday-super/due-date/#when-the-period-is-longer-than-7-business-days",
    "Paid on the 15th of each month": "/calendars/monthly-15th.ics",
    "Paid on the last day of each month": "/calendars/monthly-last-day.ics",
}

# Why rows of the table of holidays are marked "expected", in the words of the page that shows the table, and
# the rows that each sentence is about. When a State's list has caught up, its row is confirmed, and then its
# sentence goes from the page and its entry from here.
EXPECTED = {
    "New South Wales's list ends with 2027, so its nine rows for 2028 are expected.": {(f"2028-{day}", "NSW") for day in ("01-01", "01-03", "01-26", "04-14", "04-15", "04-16", "04-17", "04-25", "06-12")},
    'It has Labour Day 2026 on a Tuesday while saying that it is "Always on a Monday"': {("2026-10-05", "ACT")},
    'Australia Day 2028 on the 27th while saying that it is "Always celebrated on 26 January"': {("2028-01-26", "ACT")},
    "The file also has no extra holiday for Boxing Day in 2026, which was a Saturday.": {("2026-12-28", "ACT")},
    "Victoria's list doesn't have the Friday before the 2027 AFL Grand Final yet.": {("2027-09-24", "VIC")},
}

# What each file of data says of itself.
DATA = {
    "non-business-days": (
        "Weekdays that are not business days for Payday Super",
        "Each Monday to Friday from {start} to {end} that is a public holiday for the whole of at least one State or Territory, and so is not a business day for any employer. The last column says 'no' for those, and 'not settled' for the few days that may or may not be one.",
    ),
    "public-holidays": (
        "Public holidays of every State and Territory",
        "Each public holiday from {start} to {end}, with whether it covers the whole State or Territory, why it is on its date, and the key of the government list that it was read from.",
    ),
    "sources": (
        "Sources",
        "Each source that the site's facts were read from, with the file that was read if it isn't the page itself, the day that it was read, the day by which it is to be read again, and the SHA-256 of the bytes that were read. A source with no day hasn't been read.",
    ),
    "payday-super-due-dates-": (
        "Payday Super due dates for every payday of {year}",
        "For each payday from {first} to {last}: the day by which the employee's fund must have the super, counted as 7 business days after payday, and as 20 for a new employee or a new fund. The two columns whose names speak of unsettled days have the date if none of the days that aren't settled is a business day. The last two columns have the settled holidays and the unsettled days from payday to the later date of the usual count. Dates are year-month-day.",
    ),
}

MONTH = [
    "The second column is the last day for the money to be in the fund, not the day to send it.",
    "The count starts the day after payday. It skips Saturdays, Sundays and any day that is a public holiday for the whole of a State or Territory, wherever the employer is.",
    f"A bonus or back pay outside the usual pay run {BONUS}, if they are then paid on it.",
    "The first contribution to a fund for an employee has 20 business days after payday",
    "A payday on a weekend, or on a public holiday for the whole of a State or Territory, has the same due date as the business day before it.",
]

WEEKDAY = [
    "The second column is the last day for the money to be in the employee's fund, 7 business days after payday.",
    "The first contribution for a new employee has 20 business days.",
]


MONTHLY = [
    "Monthly pay has the same rule as any other: super has to be in the fund within 7 business days after payday.",
    "When the payday is a Saturday, a Sunday or a public holiday for the whole of a State or Territory, paying on the business day before it doesn't change the last day for the super. Before a local holiday, or a day with a question mark in these tables, it can.",
]


def from_table(rule):
    """The sentences with a date or a list of States in them."""
    day = datetime.date
    due = lambda payday: full(rule.settled(payday, 7))
    keepers = lambda when: {place for places in rule.places[when].values() for place in places}
    # Anzac Day of 2027 is a Sunday, and some places have the Monday.
    without = words(sorted(NAMES[place] for place in NAMES if place not in keepers(day(2027, 4, 26))))
    second = keepers(day(2027, 3, 8))
    states = NUMBERS[len([place for place in second if place not in TERRITORIES])]
    territories = "".join(f" and {NAMES[place]}" for place in TERRITORIES if place in second)
    first, middle, following = day(2026, 7, 2), day(2026, 7, 7), day(2026, 7, 16)
    range_of_paydays = f"from {long_date(rule.first)} to {long_date(rule.last)}"
    return {
        ".": [f"The list, State by State, to {rule.end.strftime('%B %Y')}."],
        "due-dates": [f"The tables cover paydays {range_of_paydays}."],
        "payday-super/non-business-days": [
            f"Payday Super counts from {long_date(rule.start)} to {long_date(rule.end)}",
            f"## {rule.start.strftime('%Y, from %B')}",
            f"## {rule.end.strftime('%Y, to the end of %B')}",
        ],
        # Each weekday's page.
        "paydays/": [f"The files have every payday {range_of_paydays}, and an event that says where they end."],
        "payday-super/business-day": [
            f"Anzac Day in 2027 is a {day(2027, 4, 25).strftime('%A')}. {without} have no extra holiday for it, and the other States and Territories have the Monday, so {full(day(2027, 4, 26))} isn't a business day anywhere.",
        ],
        "payday-super/due-date": [
            f"the second is a holiday in {states} States{territories}, so neither is a business day for any employer in Australia.",
        ],
        # The Tax Office's example, from the explanatory statement: the days that Sam is paid.
        "payday-super/bonus-back-pay": [
            f"on {full(first)} and then on {full(following)}. Between the two, on {full(middle)}, Sam is paid an allowance. Its super has until {due(following)}, which is 7 business days after the next regular payday. The statement gives the same date.",
            f"Without the longer period, the super on that allowance would have been due by {due(middle)}.",
            f"In the same example Sam is paid a bonus with the wages of {full(first)}. The bonus doesn't get the longer period",
            f"Its super has until {due(first)}.",
        ],
    }


def for_now(rule):
    """What is true only until a list or the Tax Office's table is read again: the page that says it, the words,
    and whether they are true of the table of holidays as it stands."""
    table = [dict(zip(rule.header, row)) for row in rule.rows]
    expected = {(row["date"], row["jurisdiction"]) for row in table if row["status"] == "expected"}
    confirmed = {row["date"] for row in table if row["status"] == "confirmed" and row["scope"] == "whole"}
    alone = {row for row in expected if row[0] not in confirmed}
    # Western Australia's Labour Day and Western Australia Day, where its old rules would have had them.
    march, june = datetime.date(2028, 3, 6), datetime.date(2028, 6, 5)
    page = "payday-super/non-business-days"
    found = [(page, sentence, rows <= expected) for sentence, rows in EXPECTED.items()]
    return found + [
        (page, f"So {full(march)} and {full(june)}, which would have been holidays there under the old rules, are business days.", not {march, june} & set(rule.places)),
        (page, "Only the last of these bears on a due date. On each of the other days another State's list has a holiday too.", alone == list(EXPECTED.values())[-1]),
        (page, "a column for the Tax Office's own table of holidays, which is empty because that table hasn't been read.", not rule.table_read),
        ("payday-super/business-day", "Victoria's list had the Friday before the AFL Grand Final for 2026 when it was read, and not yet for 2027.", ("2027-09-24", "VIC") in expected and "2026-09-25" in confirmed),
    ]


def unexplained(rule):
    """The rows that are marked "expected" for no reason that the page gives."""
    place, day, status = (rule.header.index(column) for column in ("jurisdiction", "date", "status"))
    return sorted({(row[day], row[place]) for row in rule.rows if row[status] == "expected"} - set().union(*EXPECTED.values()))


def for_page(name, rule, sourced):
    """What a page has to say. `sourced` is whether it lists the sources that it rests on."""
    found = ALWAYS.get(name, []) + ONCE_READ.get(name, []) + from_table(rule).get(name, [])
    if name.startswith("due-dates/"):
        found = found + MONTH
    if name.startswith("paydays/"):
        found = found + WEEKDAY + from_table(rule)["paydays/"]
    if name.startswith("paydays/monthly-"):
        found = found + MONTHLY
    if sourced:
        found = found + [UNREAD]
    if name.startswith(("due-dates", "paydays", "payday-super")) or name == ".":
        # A page of due dates rests on the Act, whatever else it names, and on the table of holidays.
        found = found + [ACT] + ([] if name in ("payday-super", "payday-super/late", "payday-super/non-business-days") else [TABLE])
    return found
