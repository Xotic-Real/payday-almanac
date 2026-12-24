#!/usr/bin/env bash
# Looks at everything that a push would make public, before it leaves this machine: who each commit
# says wrote it, when and in which time zone, what its message carries, whether it is signed, and what
# the files of every commit and the committed program hold about a person or a machine.
#
# Usage: tools/push_check.sh NAME EMAIL [--trailers] [--signed] [--history] [--words FILE]
#   NAME, EMAIL   what every commit has to give as its author and its committer: the site's own name and
#                 the hosting account's own no-reply address
#   --trailers    allow a message to name a co-author or a session (the owner's choice, said in words)
#   --signed      allow a signed commit (the owner's choice too: a signature names its signer's key)
#   --history     allow more than one commit. A file that was deleted is still in the older ones.
#   --words FILE  words that may stand nowhere, one on a line, such as the owner's own name. Keep that file
#                 outside the repository.
# One of those words, or a key, is reported by its place and never repeated.
#
# It reads the commits that HEAD reaches, and every file in each of them. It changes nothing.
set -euo pipefail
usage="usage: tools/push_check.sh NAME EMAIL [--trailers] [--signed] [--history] [--words FILE]"
name=${1:?$usage}
email=${2:?$usage}
shift 2
trailers=no signed=no history=no words=
while [ $# -gt 0 ]; do
  case $1 in
    --trailers) trailers=yes ;;
    --signed) signed=yes ;;
    --history) history=yes ;;
    --words) words=$(realpath -e "${2:?$usage}"); shift ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
problems=0
problem() { echo "PROBLEM: $1"; problems=$((problems + 1)); }
# Reports each line that it is given, after the words that say what is wrong with it.
problem_lines() { while IFS= read -r line; do problem "$1: $line"; done; }

# Folders of a person's machine, addresses of a person, and keys, in any file, name or message.
folders='/home/[A-Za-z]|/root/|/tmp/|[\\/]Users[\\/]|/Volumes/|/var/folders/|[A-Za-z]:\\\\[A-Za-z]'
address='[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}'
# Placeholders and no-reply addresses, and the hashes that pin a workflow's steps, are nobody's.
nobody='@(example\.(org|com)|users\.noreply\.github\.com|anthropic\.com)$|@[0-9a-f]{7,}$|\.(png|svg|css)$'
secrets='gh[pousr]_[A-Za-z0-9]{20}|github_pat_[A-Za-z0-9_]{20}|AKIA[0-9A-Z]{16}|BEGIN [A-Z ]*PRIVATE KEY|xox[abprs]-[A-Za-z0-9-]{10}|AIza[0-9A-Za-z_-]{30}'
# A wallet's keys: one address's private key, and an account's extended keys, public ones too, since an
# xpub shows every payment that the account ever gets. The one allowed is the published example in BIP 32,
# which the tests have to see refused.
secrets="$secrets|\\b[5KL][1-9A-HJ-NP-Za-km-z]{50,51}\\b|[xyztuv]p(ub|rv)[1-9A-HJ-NP-Za-km-z]{60}"
example='xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29E'
if [ -n "$words" ]; then
  # A blank line would match everything.
  grep -v '^[[:space:]]*$' "$words" > "$work/words" || { echo "$words has no words in it" >&2; exit 2; }
fi

[ -z "$(git status --porcelain)" ] || problem "some files here aren't committed, so what is checked isn't what is in this folder"
while read -r tag; do
  problem "there is a tag, '$tag', and a tag can carry a name and an address of its own"
done < <(git tag --list)

commits=0
while read -r commit; do
  commits=$((commits + 1))
  short=${commit:0:12}
  for field in "the author:%an:$name" "the author's address:%ae:$email" "the committer:%cn:$name" "the committer's address:%ce:$email"; do
    IFS=: read -r what format wanted <<< "$field"
    found=$(git show -s --format="$format" "$commit")
    [ "$found" = "$wanted" ] || problem "$short: $what is '$found'"
  done
  # A time zone says where the committer lives. Commit with TZ=UTC in front of the command.
  for format in %ad %cd; do
    [[ $(git show -s --date=raw --format="$format" "$commit") == *" +0000" ]] || problem "$short: its time is $(git show -s --date=iso --format="$format" "$commit"), and the zone of UTC is +0000"
  done
  # The raw commit, since a signature and an odd header are in it and not in the message.
  if [ $signed = no ] && git cat-file commit "$commit" | sed '/^$/q' | grep -q '^gpgsig'; then
    problem "$short: the commit is signed"
  fi
  git show -s --format=%B "$commit" > "$work/message"
  echo "The message of $short, which anyone will be able to read:"
  while IFS= read -r line; do
    if [ -z "$line" ]; then continue; fi
    if grep -qE "$secrets" <<< "$line" || { [ -n "$words" ] && grep -qiF -f "$work/words" <<< "$line"; }; then line="(a line that has a key or one of the owner's own words)"; fi
    echo "  | $line"
  done < "$work/message"
  if [ $trailers = no ] && grep -qiE '^[a-z-]+-by:|session[_-]|https?://' "$work/message"; then
    problem "$short: the message names a co-author, a session or an address"
  fi
  problem_lines "$short: the message names a folder of a machine" < <(grep -E "$folders" "$work/message")
  problem_lines "$short: the message has someone's address" < <(grep -oE "$address" "$work/message" | grep -vE "$nobody")
  ! grep -qE "$secrets" "$work/message" || problem "$short: the message has something that looks like a key"

  # The names of its files, and what isn't a plain file.
  git ls-tree -r --full-tree "$commit" > "$work/tree"
  cut -f2- "$work/tree" > "$work/names"
  problem_lines "$short: a link or another repository, not a file" < <(grep -vE '^100(644|755) blob' "$work/tree" | cut -f2-)
  problem_lines "$short: a file that isn't for the repository" < <(grep -E '(^|/)(\.sources/|OWNER|\.env|\.netrc|\.npmrc|id_(rsa|dsa|ecdsa|ed25519)|\.DS_Store|Thumbs\.db)|\.(pem|key|p12|pfx|jks|kdbx|keystore|wallet|seed)$' "$work/names")
  problem_lines "$short: a file's name has a folder or an address in it" < <(grep -E "$folders|$address" "$work/names")

  # What is in them, as bytes, so that no file is skipped for being a program or a picture. This script
  # holds the patterns themselves. The notices of other people's work have to be kept whole.
  problem_lines "$short: a file names a folder of the machine it was made on" < <(git grep -anE "$folders" "$commit" -- . ':!tools/push_check.sh' ':!bin/ssg' | cut -c42-240 | head -20)
  problem_lines "$short: a file has what looks like someone's address" < <(git grep -anoE "$address" "$commit" -- . ':!third_party/' ':!bin/ssg' | grep -avE "$nobody" | cut -c42-240 | head -20)
  problem_lines "$short: something that looks like a key is in the file and line" < <(git grep -anoE "$secrets" "$commit" -- . ':!tools/push_check.sh' | grep -avF "$example" | cut -d: -f2,3 | head -20)
  # Anything else than one address in the address's own file may open a wallet, and a push can't be taken back.
  given="$commit:site/bitcoin-address.txt"
  if git cat-file -e "$given" 2> /dev/null && ! git show "$given" | tr -d ' \r\n\357\273\277' | grep -qxiE 'bc1[ac-hj-np-z02-9]{39,59}'; then
    problem "$short: site/bitcoin-address.txt holds something other than one address that starts with bc1. If that is a wallet's recovery words or a private key, don't push: make the commits again without it"
  fi
  if [ -n "$words" ]; then
    problem_lines "$short: one of the owner's own words is in the file and line" < <(git grep -aniF -f "$work/words" "$commit" -- . | cut -d: -f2,3 | head -20)
    problem_lines "$short: one of the owner's own words is in the name of file number" < <(grep -niF -f "$work/words" "$work/names" | cut -d: -f1)
    ! git cat-file commit "$commit" | grep -qiF -f "$work/words" || problem "$short: one of the owner's own words is in the commit's name, address or message"
  fi
done < <(git rev-list HEAD)
[ $commits -gt 0 ] || problem "there are no commits"
[ $commits -le 1 ] || [ $history = yes ] || problem "there are $commits commits, and everything in the older ones becomes public as well; say --history if that is what you want"

# The committed program: its text must not say where it was built.
if [ -f bin/ssg ]; then
  problem_lines "bin/ssg holds the text" < <(grep -aoE "[[:print:]]{0,40}($folders)[[:print:]]{0,60}" bin/ssg | sort -u | head -20)
  (sha256sum --check --quiet bin/ssg.sha256) || problem "bin/ssg doesn't have the hash in bin/ssg.sha256"
else
  problem "bin/ssg, the program that builds the published site, isn't there"
fi

echo "$commits commits, $(git ls-files | wc -l) files and the committed program checked; $problems problems"
[ $problems -eq 0 ]
