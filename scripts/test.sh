#!/usr/bin/env bash
# All tests, each once, with the arguments for `cargo test` (--release --locked).
# Those in waiting-tests.txt run eight at a time, each as a program of its own: they
# share neither a signal handler nor the folder for temporary files, and all of them
# together need the processor for seconds only. All others, also new ones, run one
# after the other: they encode video in real time or measure how late something is.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo test "$@" -- --list > "$work/list"
sed -n 's/: test$//p' "$work/list" | LC_ALL=C sort > "$work/all"
grep -v '^#' "$here/waiting-tests.txt" > "$work/waiting"
LC_ALL=C sort "$work/waiting" > "$work/sorted"
missing=$(LC_ALL=C comm -13 "$work/all" "$work/sorted")
[ -z "$missing" ] || { echo "In waiting-tests.txt, but no test (or twice): $missing"; exit 1; }
LC_ALL=C comm -23 "$work/all" "$work/sorted" > "$work/others"
[ -s "$work/others" ] || { echo "Without a name all tests would run."; exit 1; }

failed=0
# One that waits. What it says comes in one piece once it is over.
one() {
  local out="$work/out.$1" name=$2 ok=0
  shift 2
  mkdir "$out.tmp"
  TMPDIR="$out.tmp/" cargo test "$@" -- --exact "$name" > "$out" 2>&1 || ok=$?
  # A program that is gone without a word didn't pass.
  if [ "$ok" = 0 ] && grep -q '^test result: ok\. 1 passed; 0 failed; 0 ignored;' "$out"; then
    echo "test $name ... ok"
    echo "$name" >> "$out.ran"
  else
    echo "test $name ... FAILED"
    cat "$out"
    return 1
  fi
}
export -f one
export work
echo "== $(($(wc -l < "$work/waiting"))) tests that wait, 8 at once"
n=0
while IFS= read -r name; do n=$((n + 1)); echo "$n $name"; done < "$work/waiting" > "$work/numbered"
# shellcheck disable=SC2016 # for the shell that xargs starts
xargs -P 8 -L 1 bash -c 'args=("${@:1:$#-2}"); one "${@: -2}" ${args[@]+"${args[@]}"}' one "$@" < "$work/numbered" || failed=1

names=()
while IFS= read -r name; do names+=("$name"); done < "$work/others"
echo "== ${#names[@]} others, one after the other"
cargo test "$@" -- --exact --test-threads=1 "${names[@]}" 2>&1 | tee "$work/others.out" || failed=1

# Every test was there, once.
waited=$({ cat "$work"/out.*.ran 2>/dev/null || true; } | LC_ALL=C sort -u | wc -l)
rest=$(sed -nE 's/^test result: .* ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) ignored;.*/\1 \2 \3/p' "$work/others.out" | awk '{n += $1 + $2 + $3} END {print n + 0}')
all=$(wc -l < "$work/all")
[ $((waited + rest)) -eq $((all)) ] || { echo "$((waited + rest)) tests of $((all)) ran to their end."; failed=1; }
[ "$failed" = 0 ] || { echo "FAILED"; exit 1; }
echo "All $((all)) tests passed or are ignored: $((waited)) waited at once, $rest one after the other."
