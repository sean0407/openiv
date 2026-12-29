#!/usr/bin/env bash
# Does this change need the Macs? Writes mac=true or mac=false to $GITHUB_OUTPUT.
# Only a change of nothing but the files listed here doesn't; when in doubt it does.
# Nor does a merge that is just what was tested before it.
# It is about everything between this branch and where it goes, not the last push.
# A pull request opened after the push, or given another base, isn't decided
# again: use "Re-run all jobs" before merging.
# .github/test-needs-mac.py checks this script and the list.

# Nothing of the Mac build may read these, and its tests only for WORDS. Not
# README.md, LICENSE-* or skill.md: the tests or the app read them.
UNRELATED=('docs/*.md' 'docs/*.txt' 'docs/*.png' 'docs/*.jpg' 'release-notes/*.txt')
# src/moving/tests.rs looks for these in every text file. With one of them, now
# or before, the Mac runs. Written so that it isn't found here.
WORDS='open(iv|rec)|io\.github\.sean0407'

# All jobs of test.yml that run on a Mac.
MACS=(mac service)

set -uo pipefail
export LC_ALL=C

work=$(mktemp -d) || exit 1
answer=
# However this ends, there is an answer; without a reason not to, the Macs run.
finish() {
  [ -n "$answer" ] || { answer=true; echo "The Macs run: this script ended early."; }
  echo "mac=$answer" >> "$GITHUB_OUTPUT" || exit 1
  rm -rf "$work"
  exit 0
}
trap finish EXIT
runs() {
  answer=true
  printf 'The Macs run: %s' "$1"
  [ $# = 1 ] || printf ' (%q)' "$2"
  echo
  exit
}

# Links and submodules lead elsewhere. Zeros: not there before, or after.
regular() {
  case $1 in 100644 | 100755 | 000000) return 0 ;; esac
  return 1
}

# Whatever the list says.
always() {
  case $1 in
    .github/* | *.sh | Cargo.toml | */Cargo.toml | Cargo.lock | */Cargo.lock | build.rs | */build.rs) return 0 ;;
  esac
  return 1
}

listed() {
  local pattern
  for pattern in "${UNRELATED[@]}"; do
    # shellcheck disable=SC2053 # a pattern; its * takes a / too
    [[ $1 == $pattern ]] && return 0
  done
  return 1
}

# Neither the old nor the new content has one of the words.
clean() {
  [ -n "$WORDS" ] || return 0
  [[ $1 =~ ^0+$ ]] && return 0
  git cat-file blob "$1" > "$work/blob" || return 1
  grep -aqiE -- "$WORDS" "$work/blob"
  [ $? = 1 ]
}

# Everything since the branches parted. No renames: both names count.
compare() {
  local base=$1 common meta path was is old new rest some=
  git rev-parse --verify --quiet "refs/remotes/origin/$base^{commit}" > /dev/null || runs "no such branch" "$base"
  common=$(git merge-base --all "refs/remotes/origin/$base" HEAD) || runs "nothing in common" "$base"
  [[ $common =~ ^[0-9a-f]+$ ]] || runs "not one point in common" "$base"
  printf 'Compared with %q: %s..%s\n' "$base" "$common" "$GITHUB_SHA"
  git diff-tree -r -z --raw --full-index --no-renames "$common" HEAD > "$work/changes" || runs "no list of changes"
  while IFS= read -r -d '' meta; do
    IFS= read -r -d '' path || runs "an odd list of changes"
    read -r was is old new rest <<< "${meta#:}"
    { [ -n "$path" ] && [ -n "$rest" ]; } || runs "an odd list of changes"
    always "$path" && runs "this always needs it" "$path"
    listed "$path" || runs "this may matter to it" "$path"
    { regular "$was" && regular "$is"; } || runs "no plain file" "$path"
    { clean "$old" && clean "$new"; } || runs "it has words that the tests look for" "$path"
    some=1
  done < "$work/changes"
  [ -n "$some" ] || runs "no changes" "$base"
}

# The open pull requests of this branch, into `count` and `pulls`.
ask() {
  # The number first, so that an answer cut short is noticed.
  gh api --method GET "repos/$GITHUB_REPOSITORY/pulls" -f state=open -f "head=${GITHUB_REPOSITORY%%/*}:$branch" -f per_page=100 \
    --jq 'if type == "array" then length, (.[] | "\(.head.repo.full_name) \(.head.ref) \(.base.ref)") else error("no list") end' \
    > "$work/pulls" || runs "no answer about pull requests"
  { IFS= read -r count && mapfile -t pulls; } < "$work/pulls" || runs "an odd answer about pull requests"
  { [[ $count =~ ^[0-9]{1,2}$ ]] && [ "$count" = "${#pulls[@]}" ]; } || runs "an odd answer about pull requests"
}

# A merge of nothing but what the Macs already passed needn't have it again. That
# takes a run in which each Mac job itself passed: without an answer, or with an
# odd one, it is decided as usual.
tested() {
  local tree parent parents id ids passed
  read -r -a parents <<< "$(git rev-list --parents -n 1 HEAD)"
  [ "${#parents[@]}" -ge 3 ] || return 1
  tree=$(git rev-parse --verify --quiet 'HEAD^{tree}') || return 1
  for parent in "${parents[@]:1}"; do
    [ "$(git rev-parse --verify --quiet "$parent^{tree}")" = "$tree" ] || continue
    ids=$(P=$parent gh api --method GET "repos/$GITHUB_REPOSITORY/actions/workflows/test.yml/runs" \
      -f "head_sha=$parent" -f event=push -f status=success -f per_page=100 \
      --jq '.workflow_runs[] | select(.head_sha == env.P and .event == "push" and .status == "completed" and .conclusion == "success"
        and .path == ".github/workflows/test.yml" and .head_repository.full_name == env.GITHUB_REPOSITORY) | .id') || continue
    for id in $ids; do
      [[ $id =~ ^[0-9]+$ ]] || continue
      # shellcheck disable=SC2016 # $all and $name are of jq
      passed=$(M="${MACS[*]}" gh api --method GET "repos/$GITHUB_REPOSITORY/actions/runs/$id/jobs" -f filter=latest -f per_page=100 \
        --jq '.jobs as $all | .total_count == ($all | length) and (env.M | split(" ") | length > 0 and all(.[]; . as $name
          | [$all[] | select(.name == $name) | "\(.status) \(.conclusion)"] == ["completed success"]))') || continue
      [ "$passed" = true ] || continue
      printf 'No Macs needed: the same content as %s, which passed there in run %s\n' "$parent" "$id"
      return 0
    done
  done
  return 1
}

[ "${GITHUB_RUN_ATTEMPT:-}" = 1 ] || runs "run again by hand"
[ -n "${DEFAULT_BRANCH:-}" ] || runs "no default branch given"
[ "$(git rev-parse --is-shallow-repository)" = false ] || runs "not the whole history"
[ "$(git rev-parse HEAD)" = "${GITHUB_SHA:-}" ] || runs "another commit"

bases=()
case ${GITHUB_EVENT_NAME:-} in
  pull_request)
    [ -n "${GITHUB_BASE_REF:-}" ] || runs "no base given"
    bases=("$GITHUB_BASE_REF")
    ;;
  push)
    [[ ${GITHUB_REF:-} == refs/heads/?* ]] || runs "not a branch"
    branch=${GITHUB_REF#refs/heads/}
    [ "$branch" != "$DEFAULT_BRANCH" ] || runs "the default branch always does"
    if tested; then answer=false; exit; fi
    # The pull request often comes some seconds after the push: ask for a minute.
    # Not even a branch that has nothing for the Mac against the default one goes
    # without: it may go to another, and undo or bring Mac changes there.
    for ((left = 6; ; left--)); do
      ask
      if [ "$count" != 0 ] || [ "$left" = 0 ]; then break; fi
      echo "No pull request yet: asking again in 10 seconds"
      sleep 10
    done
    for pull in "${pulls[@]}"; do
      read -r repo head base rest <<< "$pull"
      { [ "$repo" = "$GITHUB_REPOSITORY" ] && [ "$head" = "$branch" ] && [ -n "$base" ] && [ -z "$rest" ]; } || runs "an odd pull request"
      bases+=("$base")
    done
    [ "$count" != 0 ] || bases=("$DEFAULT_BRANCH")
    ;;
  *) runs "neither a push nor a pull request" ;;
esac

for base in "${bases[@]}"; do compare "$base"; done
answer=false
printf 'No Macs needed: only unrelated files\n'
