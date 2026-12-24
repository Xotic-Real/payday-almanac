"""Drafts the table of public holidays from the `holidays` package on PyPI.

The draft is only a starting point. Each row says `drafted`, and the generator publishes nothing that
is worked out from a drafted row: every row has to be read against the official list that its last
column names, and marked `confirmed` or `expected`. Afterwards the package is a second list, kept by other
people, to hold the table against: `--compare` shows where the two differ. A difference is a reason to read
the official list again, and proves nothing by itself. If the official list turns out to be right and the
package wrong, the day goes into KNOWN below with the reason.

`check_all.sh` compares with the release that requirements.txt pins, so a day that changes in the table stops
the build. The weekly workflow compares with the newest release, to hear of days that changed elsewhere.

Usage: python tools/holidays_draft.py FIRST LAST            (prints a draft as CSV)
       python tools/holidays_draft.py --compare TABLE.csv   (lists the differences)
"""
import csv
import datetime
import sys

import holidays

# Each State's or Territory's key in the record of sources, site/sources.csv.
PLACES = ["ACT", "NSW", "NT", "QLD", "SA", "TAS", "VIC", "WA"]

FIXED = {"New Year's Day": (1, 1), "Australia Day": (1, 26), "Anzac Day": (4, 25), "Christmas Day": (12, 25), "Boxing Day": (12, 26), "Proclamation Day": (12, 26)}

# The days on which the package is known to be wrong, and why.
MOVED = "Western Australia's own list has this change from 2028, and release 0.111 of the package doesn't"
KNOWN = {
    ("2028-03-06", "WA"): MOVED,
    ("2028-03-13", "WA"): MOVED,
    ("2028-04-15", "WA"): MOVED,
    ("2028-06-05", "WA"): MOVED,
    ("2028-06-12", "WA"): MOVED,
}

PROCLAIMED = {("VIC", "Friday before the AFL Grand Final"), ("VIC", "Melbourne Cup Day"), ("WA", "King's Birthday")}


def package_rows(first, last):
    rows = []
    for place in PLACES:
        calendar = holidays.Australia(subdiv=place, years=range(first.year, last.year + 1))
        for day, names in sorted(calendar.items()):
            if day < first or day > last:
                continue
            for name in names.split("; "):
                name = name.replace("ANZAC", "Anzac")
                observed = name.endswith(" (observed)")
                if observed:
                    name = name[: -len(" (observed)")]
                if name in FIXED and FIXED[name] != (day.month, day.day):
                    # The package gives some days that stand in for a holiday the holiday's own name.
                    observed = True
                if observed:
                    name += " holiday"
                if day.weekday() >= 5:
                    basis = "weekend"
                elif observed:
                    basis = "substitute"
                elif (place, name) in PROCLAIMED:
                    basis = "proclaimed"
                else:
                    basis = "rule"
                scope = "disputed" if name == "Melbourne Cup Day" else "whole"
                rows.append([day.isoformat(), day.strftime("%A"), place, name, scope, basis, "drafted", f"{place.lower()}-holidays"])
    rows.sort(key=lambda row: (row[0], row[2], row[3]))
    return rows


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--compare":
        with open(sys.argv[2], newline="") as handle:
            table = list(csv.DictReader(handle))
        days = [datetime.date.fromisoformat(row["date"]) for row in table]
        ours = {(row["date"], row["jurisdiction"]) for row in table if row["scope"] in ("whole", "disputed")}
        theirs = {(row[0], row[2]) for row in package_rows(min(days).replace(day=1), max(days))}
        theirs = {key for key in theirs if min(days).isoformat() <= key[0] <= max(days).isoformat()}
        differ = sorted(ours ^ theirs)
        for key in differ:
            print("only in the table:  " if key in ours else "only in the package:", *key, f"(known: {KNOWN[key]})" if key in KNOWN else "")
        unknown = [key for key in differ if key not in KNOWN]
        print(f"{len(ours & theirs)} holidays agree with the second list, {len(unknown)} differ (holidays {holidays.__version__})")
        if unknown:
            print("read the official list again for each of these days; if it is right, write the day and the reason into KNOWN in tools/holidays_draft.py")
        return 1 if unknown else 0
    first = datetime.date.fromisoformat(sys.argv[1])
    last = datetime.date.fromisoformat(sys.argv[2])
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["date", "weekday", "jurisdiction", "name", "scope", "basis", "status", "source", "ato_table"])
    # The last field is filled in when the Tax Office's own table is read, never from the package.
    writer.writerows(row + [""] for row in package_rows(first, last))
    return 0


if __name__ == "__main__":
    sys.exit(main())
