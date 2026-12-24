#!/usr/bin/env bash
# Builds the site with two compilers and checks the result from the outside. Nothing is published
# unless every step passes.
#
# Usage: tools/check_all.sh [BASE_URL] [OUT]
#   BASE_URL  the address that the site will be served at (default: base_url in site/site.conf). Every page
#             names it as the address of the original.
#   OUT       where to leave the built site (default: _site)
# Set WORK to a folder to keep the second build in. Everything else that this writes is thrown away.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
base=${1:-$(sed -n 's/^base_url: *//p' "$root/site/site.conf" | tr -d '\r')}
out=${2:-"$root/_site"}
scratch=$(mktemp -d)
trap 'rm -r "$scratch"' EXIT
work=${WORK:-"$scratch/work"}
mkdir -p "$work"

echo "1. The build that is published: the generator as the Rattle compiler compiled it."
grep -q avx2 /proc/cpuinfo || { echo "this machine has no AVX2, which that program needs" >&2; exit 1; }
(cd "$root" && sha256sum --check --quiet bin/ssg.sha256)
# A file that came through a web page's upload may not be marked as a program, so a copy that is gets run.
install -m 755 "$root/bin/ssg" "$work/ssg"
"$work/ssg" build "$root/site" "$out" --base-url "$base" --canonical-base "$base"

echo "2. The same source compiled by rustc, with its overflow and bounds checks on, after its tests."
(cd "$root/ssg" && cargo test --quiet && cargo build --quiet)
"$root/ssg/target/debug/ssg" build "$root/site" "$work/second" --base-url "$base" --canonical-base "$base"
diff -r "$out" "$work/second"
echo "   the two builds are the same, byte for byte"

echo "3. Every pay-cycle table worked out again by a separate program, no date typed by hand, no holiday or"
echo "   quotation that has changed since it was compared with its source, and the holidays of a second list."
python3 "$root/tools/cycle_check.py" "$out"
python3 "$root/tools/prose_check.py" "$root/site"
python3 "$root/tools/read_source.py" agreed
python3 "$root/tools/holidays_draft.py" --compare "$root/site/data/public-holidays.csv"

echo "4. Every due date on the pages and in the files worked out again by a separate program."
# The published build has the due dates only once every source behind them has been read. Until then
# the same check runs on a preview, which is thrown away, so that the held pages can't rot unnoticed.
if [ -f "$out/data/public-holidays.csv" ]; then
  python3 "$root/tools/due_check.py" "$root/site" "$out"
  python3 "$root/tools/page_check.py" "$root/site" "$out"
else
  "$work/ssg" build "$root/site" "$work/preview" --base-url "$base" --canonical-base "$base" --preview
  python3 "$root/tools/due_check.py" "$root/site" "$work/preview"
  python3 "$root/tools/page_check.py" "$root/site" "$work/preview"
  python3 "$root/tools/site_check.py" "$work/preview" "$base"
  echo "   the due dates are held back, and were checked in a preview"
fi

echo "5. Every page parsed strictly, every link followed, the promises about scripts checked, and nothing that"
echo "   hides the site from a search."
python3 "$root/tools/site_check.py" "$out" "$base" --published

echo "6. The way to pay: the one address that the site is given and no other, or none at all."
python3 "$root/tools/support_check.py" "$out" "$root/site"
if [ ! -e "$out/support" ]; then
  # So that a mistake on the support page shows now, and not on the day that somebody adds an address: a copy
  # of the site is given the example address of BIP 173, checked and thrown away.
  trial="$scratch/trial"
  mkdir "$trial"
  cp -r "$root/site" "$trial/site"
  echo bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4 > "$trial/site/bitcoin-address.txt"
  "$work/ssg" build "$trial/site" "$trial/built" --base-url "$base" --canonical-base "$base"
  if [ -f "$trial/built/data/public-holidays.csv" ]; then
    python3 "$root/tools/page_check.py" "$trial/site" "$trial/built"
  fi
  python3 "$root/tools/site_check.py" "$trial/built" "$base" --published
  python3 "$root/tools/support_check.py" "$trial/built" "$trial/site"
  echo "   that was a trial: the site that is published has no way to pay yet"
fi
