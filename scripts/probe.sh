#!/usr/bin/env bash
# For one measurement only, not to stay: how soon a cancelled scan ends.
set -uo pipefail
T=app::interview::tests::a_scan_can_be_cancelled_and_ends_with_the_window
cargo test --release --locked -- --list > /tmp/list
sed -n 's/: test$//p' /tmp/list | LC_ALL=C sort > /tmp/all
grep -v '^#' scripts/waiting-tests.txt | LC_ALL=C sort > /tmp/w
LC_ALL=C comm -23 /tmp/all /tmp/w > /tmp/others
# Up to and with the one that matters, in the order they run in.
sed "/^$T\$/q" /tmp/others > /tmp/first
sed "/^$T\$/q" /tmp/all > /tmp/first-all
report() { echo "== $1"; cat /tmp/probe.txt; rm -f /tmp/probe.txt; }
names() { NAMES=(); while IFS= read -r n; do NAMES+=("$n"); done < "$1"; }
for i in 1 2 3; do cargo test --release --locked -- --exact $T > /dev/null 2>&1; report "alone $i"; done
names /tmp/first
echo "${#NAMES[@]} names"
cargo test --release --locked -- --exact --test-threads=1 "${NAMES[@]}" 2>&1 | tee /tmp/out | grep 'test result'; report "after the others, as in test.sh"
cargo test --release --locked -- --exact --test-threads=1 "${NAMES[@]}" > /tmp/out 2>&1; report "the same without a pipe"
# As it was before: no names, stopped once the one has run.
cargo test --release --locked -- --test-threads=1 > /tmp/out 2>&1 &
job=$!
for _ in $(seq 150); do grep -q END /tmp/probe.txt 2>/dev/null && break; sleep 1; done
report "no names, as before"
kill $job; wait $job 2>/dev/null
exit 0
