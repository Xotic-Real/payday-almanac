#!/bin/bash
# Builds the generator with the Rattle compiler, and with --test builds and runs its tests too. It calls
# the compiler once for each step, with no build system.
#
# Usage: tools/rattle_build.sh COMPILER RATTLE_SOURCES WORK_FOLDER [--test]
#
#   COMPILER        the `rattle` command, or the `bootstrap` command that the language's bootstrap makes
#                   on its way
#   RATTLE_SOURCES  the folder `rattle/` of the language's repository, for its standard library and the
#                   programs that call a crate's tests
#   WORK_FOLDER     where everything is written; the program is WORK_FOLDER/ssg
#
# Every source file is named by a path from the folder that the compiler runs in, so no folder of this
# machine is written into the program: a panic's message names `src/build.rs`, not a home folder.
set -eu
compiler=$(realpath -e "$1")
vendor=$(realpath -e "$2")
mkdir -p "$3"
work=$(realpath -e "$3")
mode=${4:-}
crate=$(realpath -e "$(dirname "$0")/../ssg")
library="core os access heap global alloc std"
names=core,os,access,heap,global,alloc,std

# step FOLDER STEP SUFFIX NAME ROOT [OPTION]..: one step of the compiler, run in FOLDER. Its output gets
# its name only once the step has ended well, so a step that was stopped half way leaves nothing behind
# that a later run would take for finished.
step() {
  local folder=$1 step=$2 suffix=$3 name=$4 root=$5
  local options=("${@:6}")
  [ "$step" != object ] || options+=(--baseline)
  (cd "$folder" && "$compiler" "$step" --library-crates "$names" --crate-name "$name" --output "$work/$name.$suffix.part" "${options[@]}" "$root")
  mv --no-target-directory "$work/$name.$suffix.part" "$work/$name.$suffix"
}

# What each crate of the standard library is built on, as the language's own build files give it.
needs() {
  case $1 in
    core) echo "" ;;
    os) echo "core" ;;
    access) echo "core os" ;;
    heap) echo "core access os" ;;
    global) echo "core" ;;
    alloc) echo "core global" ;;
    std) echo "core access alloc global heap os" ;;
    *) echo "core std" ;;
  esac
}

# given NAME: the options that hand a crate the interfaces of those that it is built on.
given() {
  local other
  for other in $(needs "$1"); do
    printf '%s\n' --interface "$work/$other.interface" --codegen-interface "$work/$other.codegen-interface"
  done
}

# The standard library, once for a compiler.
for name in $library; do
  mapfile -t below < <(given "$name")
  for kind in interface codegen-interface object; do
    [ -s "$work/$name.$kind" ] || step "$vendor" $kind $kind "$name" "library/$name/src/lib.rt" "${below[@]}"
  done
done
mapfile -t below < <(given ssg)

objects=()
for name in $library; do objects+=("$work/$name.object"); done

if [ "$mode" != --test ]; then
  step "$crate" object object ssg src/main.rs "${below[@]}"
  (cd "$crate" && "$compiler" link --unproved --library-crates "$names" --crate-name ssg --output "$work/ssg.link" "${objects[@]}" "$work/ssg.object")
  mv --no-target-directory "$work/ssg.link" "$work/ssg"
  chmod +x "$work/ssg"
  echo "built $work/ssg"
  exit 0
fi

# The tests: the crate again with its tests kept, and the two programs that call one test each.
(cd "$crate" && "$compiler" test-list --library-crates "$names" --crate-name ssg --output "$work/ssg.tests" "${below[@]}" src/main.rs)
for kind in interface codegen-interface object; do
  step "$crate" $kind tests-$kind ssg src/main.rs --tests "${below[@]}"
done
tested=(--interface "$work/ssg.tests-interface" --codegen-interface "$work/ssg.tests-codegen-interface")
for harness in plain with_io; do
  (cd "$vendor" && "$compiler" object --baseline --library-crates "$names" --crate-name harness --output "$work/harness-$harness.object" "${below[@]}" "${tested[@]}" "bazel/harness/$harness.rt")
  (cd "$vendor" && "$compiler" link --unproved --library-crates "$names" --crate-name harness --output "$work/tests-$harness" "${objects[@]}" "$work/ssg.tests-object" "$work/harness-$harness.object")
  chmod +x "$work/tests-$harness"
done
(cd "$crate" && bash "$vendor/bazel/run_tests.sh" "$work/tests-plain" "$work/tests-with_io" "$work/ssg.tests" 120)
