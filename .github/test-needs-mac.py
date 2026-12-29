#!/usr/bin/env python3
# Checks needs-mac.sh in made-up repositories, its list against what the Mac reads,
# and the workflow around it.
import itertools
import json
import os
import re
import shlex
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / ".github/needs-mac.sh"
# Files of the made-up repositories: listed ones, one that isn't, and more that aren't.
LISTED = "docs/a.md"
ALSO_LISTED = ["docs/b/c.txt", "docs/d.png", "release-notes/9.txt"]
MAC = "src/main.rs"
MATTER = ["README.md", "LICENSE-MIT", "src/interview/skill.md", "docs/x.rs", "docs/x.sh", "docs/Cargo.toml", "Cargo.toml", "Cargo.lock", "build.rs", ".github/a.md", "scripts/a.sh", "support/a.txt", "tests/a.txt", "new.md"]
# In parts, as the Mac tests look through this file too.
WORDS = ["open" "iv", "open" "rec", "io.github.sean" "0407."]
# Files of this project: a listed one, and some that never may be.
REAL_LISTED = "docs/screenshot.png"
NEVER = ["README.md", "LICENSE-MIT", "LICENSE-APACHE", "src/interview/skill.md", "src/notice/made_up/terms.en.txt", "assets/fonts/OFL.txt", "tests/resume/cv.txt"]
# Where the Mac's code is, one file of it, and its package.
MAC_FILES, NOT_MAC = ("",), (".github/",)
CODE_AT, PACKAGE = "src/app/ui.rs", "."
# Names that are something else, and who uses the project's folder, how often.
FINE = []
FOLDER = {"build.rs": 1, "src/interview/service.rs": 1, "src/moving/gate.rs": 1, "src/moving/tests.rs": 2, "src/notice/tests.rs": 4}
MAC_JOBS = {"mac", "service"}

# Each line of ANSWER is for one time it is asked, the last for all after that.
GH = """#!/usr/bin/env bash
said() { echo "$*" >> "$HOME/calls"; }
rest=() filter=
while [ $# != 0 ]; do
  if [ "$1" = --jq ]; then filter=$2; shift; else rest+=("$1"); fi
  shift
done
# Exactly what is asked, in any order.
asks() {
  [ -n "$filter" ] && [ "$(printf '%s\\n' "${rest[@]}" | sort)" = "$(printf '%s\\n' api --method GET "$@" -f per_page=100 | sort)" ] && return
  said "refused: ${rest[*]}"
  exit 1
}
# An answer from its file. One with `fails` in front comes with an error.
give() {
  text=$(cat "$HOME/$1" 2> /dev/null || echo "$2")
  printf %s "${text#fails}" | jq -rc "$filter" && [[ $text != fails* ]]
  exit
}
case " ${rest[*]} " in
  *"/runs "*)
    sha=$(printf '%s\\n' "${rest[@]}" | sed -n 's/^head_sha=//p')
    asks repos/o/r/actions/workflows/test.yml/runs -f "head_sha=$sha" -f event=push -f status=success
    said "runs $sha"
    give "runs-$sha" '{"total_count":0,"workflow_runs":[]}' ;;
  *"/jobs "*)
    id=$(printf '%s\\n' "${rest[@]}" | sed -nE 's|.*/runs/([0-9]+)/jobs$|\\1|p')
    asks "repos/o/r/actions/runs/$id/jobs" -f filter=latest
    said "jobs $id"
    give "jobs-$id" 'fails{"message":"Not Found"}' ;;
esac
said asked
n=$(grep -c asked "$HOME/calls")
mapfile -t all <<< "${ANSWER:-}"
ANSWER=${all[n > ${#all[@]} ? ${#all[@]} - 1 : n - 1]}
asks repos/o/r/pulls -f state=open -f "head=o:$BRANCH"
[ "${ANSWER:-}" != fails ] || { echo '{"message":"no"}'; exit 1; }
[ "${ANSWER:-}" != cut ] || { printf '2\\no/r %s main\\n' "$BRANCH"; exit; }
printf %s "$ANSWER" | jq -rc "$filter"
"""


def pulls(*bases, head="work", repo="o/r"):
    return json.dumps([{"head": {"ref": head, "repo": {"full_name": repo}}, "base": {"ref": b}} for b in bases])


def a_run(sha, **more):
    return {"id": 4711, "head_sha": sha, "event": "push", "status": "completed", "conclusion": "success", "path": ".github/workflows/test.yml", "head_repository": {"full_name": "o/r"}} | more


def a_job(name, conclusion="success", status="completed"):
    return {"name": name, "status": status, "conclusion": conclusion}


def listing(what, them, more=0):
    return {"total_count": len(them) + more, what: them}


class Decides(unittest.TestCase):
    """The script, in a repository of its own, with another `gh`."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        top = Path(self.tmp.name)
        (top / "bin").mkdir()
        (top / "bin/gh").write_text(GH)
        (top / "bin/gh").chmod(0o755)
        # Nobody really waits.
        (top / "bin/sleep").write_text('#!/bin/sh\necho "slept $*" >> "$HOME/calls"\n')
        (top / "bin/sleep").chmod(0o755)
        self.top, self.dir = top, top / "repo"
        self.env = {"PATH": f"{top}/bin:{os.environ['PATH']}", "HOME": str(top), "GIT_CONFIG_NOSYSTEM": "1",
                    "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.com", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.com"}
        self.dir.mkdir()
        self.count = 0
        self.git("init", "-q", "-b", "work")
        for f in (LISTED, MAC, "Cargo.toml"):
            self.write(f, f"{f} at first\n" * 20)
        self.commit()
        self.target("main")

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.dir, env=self.env, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, path, text="new\n"):
        p = self.dir / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(text if isinstance(text, bytes) else text.encode())

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "x")

    def change(self, *paths):
        for p in paths:
            self.count += 1
            self.write(p, f"changed {self.count}\n")
        self.commit()

    def target(self, name, at="HEAD"):
        self.git("update-ref", f"refs/remotes/origin/{name}", at)

    def answer(self, script=SCRIPT, **more):
        out = self.top / "out"
        out.write_text("")
        (self.top / "calls").write_text("")
        env = {**self.env, "GITHUB_OUTPUT": str(out), "GITHUB_EVENT_NAME": "push", "GITHUB_REF": "refs/heads/work", "GITHUB_REPOSITORY": "o/r",
               "GITHUB_RUN_ATTEMPT": "1", "GITHUB_SHA": self.git("rev-parse", "HEAD"), "DEFAULT_BRANCH": "main", "ANSWER": "[]", "BRANCH": "work", **more}
        r = subprocess.run([str(script)], cwd=self.dir, env={k: v for k, v in env.items() if v is not None}, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.said = r.stdout + r.stderr
        self.calls = (self.top / "calls").read_text().splitlines()
        self.assertFalse([c for c in self.calls if c.startswith("refused")])
        self.assertIn(out.read_text(), ("mac=true\n", "mac=false\n"), self.said)
        return out.read_text() == "mac=true\n"

    def runs(self, **more):
        self.assertTrue(self.answer(**more), self.said)

    def skips(self, **more):
        self.assertFalse(self.answer(**more), self.said)

    def test_only_listed_files(self):
        self.change(LISTED, *ALSO_LISTED)
        self.skips()
        self.assertRegex(self.said, rf"main.*{self.git('rev-parse', 'HEAD~1')}\.\.{self.git('rev-parse', 'HEAD')}")

    def test_a_mac_file(self):
        self.change(LISTED, MAC)
        self.runs()

    def test_each_file_that_matters(self):
        start = self.git("rev-parse", "HEAD")
        for f in MATTER:
            with self.subTest(f):
                self.git("reset", "-q", "--hard", start)
                self.change(LISTED, f)
                self.runs()

    def test_some_need_it_whatever_the_list_says(self):
        wide = self.top / "wide.sh"
        wide.write_text(SCRIPT.read_text().replace("\nWORDS=", "\nUNRELATED=('*')\nWORDS=", 1))
        wide.chmod(0o755)
        self.change("x/y.rs")
        self.skips(script=wide)
        start = self.git("rev-parse", "HEAD")
        for f in ("Cargo.toml", "a/Cargo.toml", "Cargo.lock", "a/Cargo.lock", "build.rs", "a/build.rs", "a/b.sh", "b.sh", ".github/a/b.md"):
            with self.subTest(f):
                self.git("reset", "-q", "--hard", start)
                self.change(f)
                self.runs(script=wide)

    def test_a_mac_change_and_then_a_document(self):
        self.change(MAC)
        self.runs()
        self.change(LISTED)
        self.runs()

    def test_the_target_of_the_pull_request_counts(self):
        self.change(MAC)
        self.target("next")
        self.change(LISTED)
        self.runs()
        self.skips(ANSWER=pulls("next"))
        # Every pull request has to agree.
        self.runs(ANSWER=pulls("next", "main"))
        self.runs(ANSWER=pulls("main", "next"))

    def test_a_pull_request_that_comes_later(self):
        self.change(MAC)
        self.target("next")
        self.change(LISTED)
        again = ["slept 10", "asked"]
        self.skips(ANSWER="[]\n[]\n" + pulls("next"))
        self.assertEqual(self.calls, ["asked"] + again * 2)
        # At once: nothing to wait for.
        self.skips(ANSWER=pulls("next"))
        self.assertEqual(self.calls, ["asked"])
        # Never: the default branch, after a minute.
        self.runs()
        self.assertEqual(self.calls, ["asked"] + again * 6)
        self.target("main", "origin/next")
        self.skips()
        self.assertEqual(self.calls, ["asked"] + again * 6)
        for bad in ("fails", "cut", "{}"):
            self.runs(ANSWER=f"[]\n{bad}\n[]")
            self.assertEqual(self.calls, ["asked"] + again, bad)

    def test_nothing_against_the_default_branch_but_against_the_target(self):
        """Why it waits even then."""
        old = self.git("rev-parse", "HEAD")
        self.change(MAC)
        self.target("next")
        # It undoes what the target has.
        self.git("checkout", "-q", "origin/main", "--", MAC)
        self.change(LISTED)
        self.skips()
        self.runs(ANSWER="[]\n" + pulls("next"))
        # It brings what the default branch has and the target doesn't.
        self.target("next", old)
        self.git("checkout", "-q", "--detach", old)
        self.change(MAC)
        self.target("main")
        self.change(LISTED)
        self.skips()
        self.runs(ANSWER="[]\n" + pulls("next"))

    def test_no_waiting_where_it_cant_matter(self):
        self.change(LISTED)
        self.runs(GITHUB_REF="refs/heads/main", BRANCH="main")
        self.assertEqual(self.calls, [])
        self.runs(GITHUB_RUN_ATTEMPT="2")
        self.assertEqual(self.calls, [])

    def test_the_target_went_on(self):
        self.change(LISTED)
        here = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "--detach", "origin/main")
        self.change(MAC)
        self.target("main")
        self.git("checkout", "-q", "--detach", here)
        self.skips()
        self.git("merge", "-q", "-m", "x", "origin/main")
        self.skips()

    def test_the_default_branch_and_other_events(self):
        self.change(LISTED)
        self.runs(GITHUB_REF="refs/heads/main", BRANCH="main")
        self.runs(GITHUB_REF="refs/tags/v1", BRANCH="refs/tags/v1")
        self.runs(GITHUB_EVENT_NAME="workflow_dispatch")

    def test_run_again(self):
        self.change(LISTED)
        self.runs(GITHUB_RUN_ATTEMPT="2")
        self.runs(GITHUB_RUN_ATTEMPT="")

    def test_odd_answers(self):
        self.change(LISTED)
        self.skips(ANSWER=pulls("main"))
        for a in ("fails", "cut", "", "null", "{}", '{"message":"no"}', "[", "[{}]", pulls("gone"), pulls("main", head="other"),
                  pulls("main", repo="other/r"), pulls("main", ""), pulls(*["main"] * 100)):
            with self.subTest(a[:60]):
                self.runs(ANSWER=a)
        self.runs(DEFAULT_BRANCH="")
        self.runs(DEFAULT_BRANCH="gone")
        self.runs(GITHUB_SHA="0" * 40)

    def test_an_early_end(self):
        self.change(LISTED)
        self.runs(GITHUB_REPOSITORY=None)

    def test_no_change(self):
        self.runs()

    def test_odd_histories(self):
        self.change(LISTED)
        here = self.git("rev-parse", "HEAD")
        # Each merged the other: two points where they parted.
        self.git("checkout", "-q", "--detach", "origin/main")
        self.change(ALSO_LISTED[0])
        other = self.git("rev-parse", "HEAD")
        self.git("merge", "-q", "-m", "x", here)
        self.target("main")
        self.git("checkout", "-q", "--detach", here)
        self.git("merge", "-q", "-m", "x", other)
        self.change(LISTED)
        self.runs()
        self.git("checkout", "-q", "--orphan", "alone")
        self.change(LISTED)
        self.runs()

    def test_a_cut_history(self):
        self.change(LISTED)
        self.skips()
        (self.dir / ".git/shallow").write_text(self.git("rev-parse", "HEAD~1") + "\n")
        self.runs()

    def test_file_names(self):
        folder, kind = LISTED.rsplit("/", 1)[0], Path(LISTED).suffix
        self.change(*(f"{folder}/{n}{kind}" for n in ("two words", " a ", "two\nlines", "文件é", "-n", 'q"uo\'te', "$(touch pwned)`touch pwned`", "a\\b", "*", "\tt")))
        self.skips()
        self.assertFalse(list(self.dir.glob("**/pwned*")))
        start = self.git("rev-parse", "HEAD")
        for f in (f"src x\n{LISTED}", f"檔案/{LISTED}", f" {LISTED}"):
            with self.subTest(f):
                self.git("reset", "-q", "--hard", start)
                self.change(f)
                self.runs()

    def test_deleted_and_renamed(self):
        start = self.git("rev-parse", "HEAD")
        self.git("rm", "-q", LISTED)
        self.commit()
        self.skips()
        self.git("reset", "-q", "--hard", start)
        self.git("rm", "-q", MAC)
        self.commit()
        self.runs()
        self.git("reset", "-q", "--hard", start)
        (self.dir / ALSO_LISTED[0]).parent.mkdir(parents=True, exist_ok=True)
        self.git("mv", LISTED, ALSO_LISTED[0])
        self.commit()
        self.skips()
        for a, b in ((MAC, LISTED), (LISTED, MAC)):
            self.git("reset", "-q", "--hard", start)
            self.git("mv", "-f", a, b)
            self.commit()
            self.runs()

    def test_links(self):
        (self.dir / LISTED).unlink()
        (self.dir / LISTED).symlink_to("/etc/hosts")
        self.commit()
        self.runs()
        self.target("main")
        (self.dir / LISTED).unlink()
        self.change(LISTED)
        self.runs()

    @unittest.skipUnless(WORDS, "no words here")
    def test_words_the_tests_look_for(self):
        start = self.git("rev-parse", "HEAD")
        for w in WORDS:
            for content in (f"a\nsee x{w}y\n", f"a\n{w.upper()}".encode() + b"\xff\n"):
                with self.subTest(w):
                    self.git("reset", "-q", "--hard", start)
                    self.target("main")
                    self.write(LISTED, content)
                    self.commit()
                    self.runs()
                    # Taken away again: it was there before.
                    self.target("main")
                    self.change(LISTED)
                    self.runs()

    def test_branch_names(self):
        self.change(LISTED)
        for name in ("a/b", "x$(touch${IFS}pwned)", "a;b'c\"d", "分支", "-n"):
            with self.subTest(name):
                self.skips(GITHUB_REF=f"refs/heads/{name}", BRANCH=name, ANSWER=pulls("main", head=name))
                self.target(name)
                self.runs(ANSWER=pulls(name))
        self.assertFalse(list(self.dir.glob("**/pwned*")))

    def test_a_pull_request_of_a_fork(self):
        self.change(MAC)
        self.target("next")
        self.change(LISTED)
        theirs = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "--detach", "origin/next")
        self.git("merge", "-q", "--no-ff", "-m", "x", theirs)
        fork = {"GITHUB_EVENT_NAME": "pull_request", "GITHUB_REF": "refs/pull/1/merge", "ANSWER": "fails"}
        self.skips(GITHUB_BASE_REF="next", **fork)
        self.runs(GITHUB_BASE_REF="main", **fork)
        self.runs(GITHUB_BASE_REF="", **fork)

    def tell(self, name, answer):
        (self.top / name).write_text(answer if isinstance(answer, str) else json.dumps(answer))

    def merge(self, *parents):
        """HEAD gets these parents, and the content of the tested one."""
        self.git("checkout", "-q", "--detach", self.git("commit-tree", f"{self.tested}^{{tree}}", "-m", "x", *(a for p in parents for a in ("-p", p))))

    def merged(self):
        """A merge that needs no Mac only because its second parent had one. What it brings is a Mac change for main, and documents for next."""
        self.old = self.git("rev-parse", "HEAD")
        self.change(MAC)
        self.target("next")
        self.change(LISTED)
        self.tested = self.git("rev-parse", "HEAD")
        self.good = [a_job("decide"), *map(a_job, sorted(MAC_JOBS)), a_job("more", "skipped"), a_job("all")]
        self.tell(f"runs-{self.tested}", listing("workflow_runs", [a_run(self.tested)]))
        self.tell("jobs-4711", listing("jobs", self.good))
        self.merge(self.old, self.tested)
        self.asked = [f"runs {self.tested}", "jobs 4711"]
        self.relies()

    def relies(self, on=None):
        """No Mac, and nobody is asked about pull requests."""
        self.skips()
        self.assertEqual(self.calls, self.asked)
        self.assertIn((on or self.tested)[:7], self.said)
        self.assertIn("4711", self.said)

    def as_before(self, *asked):
        """The usual comparison decides, whichever way."""
        for base, needed in (("main", True), ("next", False)):
            self.assertEqual(self.answer(ANSWER=pulls(base)), needed, self.said)
            self.assertEqual(self.calls, [*asked, "asked"])

    def test_a_merge_with_the_content_of_a_tested_parent(self):
        self.merged()
        self.merge(self.tested, self.old)
        self.relies()
        self.merge(self.old, self.git("rev-parse", "origin/next"), self.tested)
        self.relies()
        # Two with the content, and a run of only one.
        twin = self.git("commit-tree", f"{self.tested}^{{tree}}", "-m", "twin", "-p", self.old)
        self.tell(f"runs-{twin}", listing("workflow_runs", [a_run(twin)]))
        (self.top / f"runs-{self.tested}").unlink()
        for parents in ((self.tested, twin), (twin, self.tested)):
            self.merge(*parents)
            self.skips()
            self.assertIn(twin[:7], self.said)
            self.assertEqual([c for c in self.calls if c != f"runs {self.tested}"], [f"runs {twin}", "jobs 4711"])

    def test_a_merge_that_changes_something(self):
        self.merged()
        here = self.git("rev-parse", "HEAD")
        self.write(LISTED, (self.dir / LISTED).read_text() + " ")
        self.git("commit", "-q", "-a", "--amend", "-m", "x")
        self.as_before()
        self.git("checkout", "-q", "--detach", here)
        self.git("update-index", "--chmod=+x", LISTED)
        self.git("commit", "-q", "--amend", "-m", "x")
        self.as_before()

    def test_the_same_content_without_a_merge(self):
        self.merged()
        self.commit()
        self.as_before()
        self.git("checkout", "-q", "--detach", self.tested)
        self.commit()
        self.as_before()

    def test_which_runs_count(self):
        self.merged()
        for bad in ({"conclusion": "failure"}, {"conclusion": "cancelled"}, {"conclusion": None}, {"status": "in_progress"}, {"status": "in_progress", "conclusion": None},
                    {"event": "pull_request"}, {"path": ".github/workflows/other.yml"}, {"path": None}, {"head_repository": {"full_name": "other/r"}}, {"head_repository": None},
                    {"head_sha": self.old}, {"head_sha": self.git("rev-parse", "HEAD")}, {"head_sha": None}, {"id": None}, {"id": "a b"}):
            with self.subTest(bad):
                self.tell(f"runs-{self.tested}", listing("workflow_runs", [a_run(self.tested, **bad)]))
                self.as_before(self.asked[0])
        self.tell(f"runs-{self.tested}", listing("workflow_runs", []))
        self.as_before(self.asked[0])

    def test_which_jobs_count(self):
        self.merged()
        for j in sorted(MAC_JOBS):
            rest = [g for g in self.good if g["name"] != j]
            for bad in ([], [a_job(j, "skipped")], [a_job(j, "cancelled")], [a_job(j, "failure")], [a_job(j, None, "in_progress")], [a_job(j, status="in_progress")],
                        [a_job(j), a_job(j)], [a_job(j), a_job(j, "skipped")], [a_job(j, "failure"), a_job(j)], [a_job(f"{j} 2")], [a_job(f"not {j}")], [a_job(j.upper())]):
                with self.subTest(j, bad=bad):
                    self.tell("jobs-4711", listing("jobs", rest + bad))
                    self.as_before(*self.asked)
        # The list was cut short, or is odd.
        for more in (1, 100, -1):
            with self.subTest(more):
                self.tell("jobs-4711", listing("jobs", self.good, more))
                self.as_before(*self.asked)

    def test_any_good_run_will_do(self):
        self.merged()
        self.tell("jobs-1", listing("jobs", [g | {"conclusion": "skipped"} if g["name"] in MAC_JOBS else g for g in self.good]))
        for others in ([a_run(self.tested, id=1)], [a_run(self.tested, id=2, conclusion="failure")], [a_run(self.tested, id=1), a_run(self.tested, id=2, event="pull_request")]):
            for runs in (others + [a_run(self.tested)], [a_run(self.tested)] + others):
                with self.subTest([r["id"] for r in runs]):
                    self.tell(f"runs-{self.tested}", listing("workflow_runs", runs))
                    self.skips()
                    self.assertNotIn("asked", self.calls)
                    self.assertNotIn("jobs 2", self.calls)
                    self.assertIn("4711", self.said)
        # Each Mac job passed, but no run has them all.
        ids = range(10, 10 + len(MAC_JOBS))
        for i, j in zip(ids, sorted(MAC_JOBS)):
            self.tell(f"jobs-{i}", listing("jobs", [g | {"conclusion": "skipped"} if g["name"] == j else g for g in self.good]))
        self.tell(f"runs-{self.tested}", listing("workflow_runs", [a_run(self.tested, id=i) for i in ids]))
        self.runs(ANSWER=pulls("main"))
        self.skips(ANSWER=pulls("next"))
        self.assertEqual(sorted(self.calls), sorted(["asked", self.asked[0], *(f"jobs {i}" for i in ids)]))

    def test_no_or_an_odd_answer_about_runs(self):
        self.merged()
        for name, what, asked in ((f"runs-{self.tested}", "workflow_runs", self.asked[:1]), ("jobs-4711", "jobs", self.asked)):
            good = (self.top / name).read_text()
            # Even a good answer is none if `gh` failed.
            for a in ("fails", 'fails{"message":"no"}', "fails" + good, "", "null", "[]", "{}", '"x"', '{"message":"no"}', "[", good[:-3], "<html>",
                      {"total_count": 1, what: None}, {"total_count": 1, what: "x"}, {"total_count": 1, what: [None]}, {"total_count": 1, what: ["x"]}, {"total_count": 1, what: [{}]}):
                with self.subTest(what, a=str(a)[:60]):
                    self.tell(name, a)
                    self.as_before(*asked)
            self.tell(name, good)
            self.relies()
        for count in (None, {}):
            self.tell("jobs-4711", listing("jobs", self.good) | {"total_count": count})
            self.as_before(*self.asked)

    def test_what_comes_before_any_question(self):
        self.merged()
        for always in ({"GITHUB_REF": "refs/heads/main", "BRANCH": "main"}, {"DEFAULT_BRANCH": "work"}, {"GITHUB_RUN_ATTEMPT": "2"}, {"GITHUB_REF": "refs/tags/v1"}, {"GITHUB_SHA": self.tested},
                       {"GITHUB_EVENT_NAME": "workflow_dispatch"}, {"GITHUB_EVENT_NAME": "pull_request", "GITHUB_BASE_REF": "main"}):
            with self.subTest(always):
                self.runs(**always)
                self.assertEqual(self.calls, [])
        (self.dir / ".git/shallow").write_text(self.old + "\n")
        self.runs()
        self.assertEqual(self.calls, [])


def code(text):
    """Without comments of `//`; one that may be inside a text stays."""
    out = []
    for line in text.splitlines():
        for m in re.finditer(r"(?:^|(?<=\s))//", line):
            if re.sub(r"\\.|'\"'", "", line[:m.start()]).count('"') % 2 == 0:
                line = line[:m.start()]
                break
        out.append(line)
    return "\n".join(out)


class Listed(unittest.TestCase):
    """What the list may have."""

    def setUp(self):
        self.files = [f for f in subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split("\0") if f]
        # The patterns as they are in the script, matched as it does.
        ask = 'source <(sed "/^set -uo/,\\$d" "$1"); while IFS= read -r -d "" f; do for p in "${UNRELATED[@]}"; do [[ $f != $p ]] || { printf "%s\\0" "$f"; break; }; done; done'
        r = subprocess.run(["bash", "-c", ask, "-", str(SCRIPT)], input="".join(f + "\0" for f in self.files), check=True, capture_output=True, text=True)
        self.listed = {f for f in r.stdout.split("\0") if f}

    def test_the_list(self):
        self.assertIn(REAL_LISTED, self.listed)
        self.assertFalse(self.listed & set(NEVER), "the Mac reads them")

    def reads(self, files, listed, text):
        """The places in what the Mac reads that name one of `listed`: from their folder or their package's, or by its name alone.
        Not what a program puts together from parts, see test_who_goes_through_folders."""
        packages = {str(Path(f).parent) for f in files if Path(f).name == "Cargo.toml"}
        folders = {str(p) for f in listed for p in Path(f).parents if str(p) != "."}
        names = {}
        for f in listed:
            names.setdefault(Path(f).name, set()).add(Path(f).parent.name)
        found = []
        for f in files:
            if f in listed or not f.startswith(MAC_FILES) or f.startswith(NOT_MAC) or Path(f).suffix not in (".rs", ".swift", ".toml", ".json", ".sh", ".py", ".plist", ".yml", ".html", ".js"):
                continue
            now = "\n".join(l for l in text(f).splitlines() if not re.match(r"\s*(//|#(?!\[)|<!--)", l))
            if f.endswith((".rs", ".swift", ".js")):
                now = code(now)
            near = [str(Path(f).parent)] + [p for p in packages if p == "." or f.startswith(p + "/")]
            quoted = set(re.findall(r'"([^"\n]+)"', now))
            parts = {p for q in quoted for p in q.split("/")} | ({".."} if re.search(r"\.(parent|ancestors|pop)\(\)", now) else set())
            for word in quoted | set(re.findall(r"[^\s\"'`=:,;(){}<>|&]+", now)):
                word = word.removeprefix("$PWD/")
                if word.startswith("/") or word == "." or len(word) > 300:
                    continue
                for at in near:
                    to = os.path.normpath(os.path.join(at, word))
                    if to in listed or to in folders and word in quoted:
                        found.append(f"{f}: {word}")
                # A name alone counts where the code also has its folder's name, or goes up.
                if word in quoted and word in names and (names[word] | {".."}) & parts:
                    found.append(f"{f}: {word}")
        return sorted(set(found))

    def test_nothing_on_the_mac_reads_them(self):
        text = lambda f: (ROOT / f).read_text(errors="replace")
        found = [x for x in self.reads(self.files, self.listed, text) if x not in FINE]
        self.assertEqual(found, [], "each is FILE: NAME. If FILE reads the listed file of that NAME, take that off UNRELATED in needs-mac.sh; if it is something else, add the line to FINE")

    def test_the_search_finds_them(self):
        at = CODE_AT.rsplit("/", 1)[0]
        up = os.path.relpath(REAL_LISTED, at)
        package = os.path.relpath(REAL_LISTED, PACKAGE)
        folder, name = package.rsplit("/", 1) if "/" in package else (".", package)
        for says in (f'include_str!("{up}")', f'Path::new(env!("CARGO_MANIFEST_DIR")).join("{package}")', f'read(root.join("{Path(REAL_LISTED).parent.name}").join("{name}"))', f'read(here.parent().join("{name}"))', f'fs::read_dir(root.join("{folder}/"))' if folder != "." else f'include_bytes!("{up}")'):
            with self.subTest(says):
                files = [CODE_AT, REAL_LISTED, f"{PACKAGE}/Cargo.toml".removeprefix("./")]
                self.assertTrue(self.reads(files, {REAL_LISTED}, lambda f: says if f == CODE_AT else ""))
                for quiet in (f"// {says}", f"    let a = 1; // {says}"):
                    self.assertFalse(self.reads(files, {REAL_LISTED}, lambda f: quiet if f == CODE_AT else ""))
        self.assertFalse(self.reads(files, {REAL_LISTED}, lambda f: f'dir.join("{name}")' if f == CODE_AT else ""))

    def test_what_a_comment_is(self):
        for text, left in (("a() // b", "a() "), ("// b", ""), ('x("https://a") // b', 'x("https://a") '), ('x(" // b")', 'x(" // b")'), ('x("\\" // b")', 'x("\\" // b")'), ("x('\"') // b", "x('\"') ")):
            self.assertEqual(code(text), left)

    def test_who_goes_through_folders(self):
        """Those that use the project's folder without a fixed name behind it could read anything."""
        found = {}
        for f in self.files:
            if f.startswith(MAC_FILES) and f.endswith(".rs"):
                n = len(re.findall(r'env!\("CARGO_MANIFEST_DIR"\)\)?(?!\)?\s*\.join\(")', code((ROOT / f).read_text())))
                if n:
                    found[f] = n
        self.assertEqual(found, FOLDER, "a file uses CARGO_MANIFEST_DIR more or less often than before. Look there: if it may read a file listed in needs-mac.sh, take that off UNRELATED; then put the new count into FOLDER")

    def test_what_the_tests_look_for_in_every_file(self):
        """repo() in src/moving/tests.rs reads them all. Another use of it, or another word, needs a look at WORDS."""
        tests = (ROOT / "src/moving/tests.rs").read_text()
        uses = sum(len(re.findall(r"\brepo\(\)", code((ROOT / f).read_text()))) for f in self.files if f.endswith(".rs"))
        why = "look at what the tests with repo() look for in documents: WORDS in needs-mac.sh and here has to have it; then change this check"
        self.assertEqual(uses, 6, why)
        self.assertIn('low.contains("%s") || low.contains("%s")\n' % tuple(WORDS[:2]), tests, why)
        self.assertIn('text.split("%s").skip(1)' % WORDS[2], tests, why)


class Workflow(unittest.TestCase):
    """Without a parser of YAML, which a runner needn't have: by the way it is written."""

    def setUp(self):
        self.text = (ROOT / ".github/workflows/test.yml").read_text()
        parts = re.split(r"(?m)^  ([\w-]+):.*\n", self.text.split("\njobs:\n")[1])
        self.jobs = dict(zip(parts[1::2], parts[2::2]))

    def test_when_each_job_runs(self):
        """`all` without always() is skipped when a job before it fails, and GitHub takes skipped for passed."""
        event = "github.event_name == 'push' || github.event.pull_request.head.repo.full_name != github.repository"
        for j, t in self.jobs.items():
            want = "needs.decide.outputs.mac == 'true'" if j in MAC_JOBS else f"always() && ({event})" if j == "all" else event
            self.assertEqual(re.findall(r"(?m)^    if: (.*)$", t), [want], f"the job `{j}` in test.yml needs exactly this `if`; change both only if the rule itself changes")
        self.assertEqual(self.jobs["all"].count("if:"), 1, "no step of `all` may be left out: take the `if` off the step")
        for line in ("      mac: ${{ steps.mac.outputs.mac }}\n", "      - id: mac\n", "        run: .github/needs-mac.sh\n"):
            self.assertIn(line, self.jobs["decide"], "the answer of needs-mac.sh has to get out of `decide`")

    def test_who_waits_for_the_answer(self):
        macs = {j for j, t in self.jobs.items() if "runs-on: macos" in t}
        self.assertEqual(macs, MAC_JOBS, "a job on a Mac came or went: change MAC_JOBS, and `needs` and the `case` of `all`")
        for j, t in self.jobs.items():
            if j in macs:
                self.assertIn("    needs: decide\n    if: needs.decide.outputs.mac == 'true'\n", t)
            elif j != "all":
                self.assertNotIn("needs", t.replace("needs-mac", ""), j)
        self.assertNotIn("continue-on-error", self.text)

    def test_all_passes_only_if_all_did(self):
        job = self.jobs["all"]
        others = [j for j in self.jobs if j != "all"]
        self.assertEqual(re.search(r"needs: \[(.*)\]", job)[1].split(", "), others, "`all` has to wait for every other job, in their order: change its `needs`")
        env = dict(re.findall(r"(?m)^          (\w+): \$\{\{ needs\.([\w.-]+) \}\}$", job))
        run = re.sub("(?m)^          ", "", job.split("run: |\n")[1])
        rest = [j for j in others if j != "decide"]
        results = ("success", "failure", "cancelled", "skipped")
        passed = []
        for mac in ("true", "false", ""):
            for each in itertools.product(results, repeat=len(others)):
                now = {f"{j}.result": r for j, r in zip(others, each)} | {"decide.outputs.mac": mac}
                r = subprocess.run(["bash", "-e", "-c", run], env={"PATH": os.environ["PATH"], **{k: now[v] for k, v in env.items()}}, capture_output=True)
                if r.returncode == 0:
                    passed.append(now)
        good = {f"{j}.result": "success" for j in others}
        self.assertEqual(passed, [good | {"decide.outputs.mac": "true"}, good | {"decide.outputs.mac": "false"} | {f"{j}.result": "skipped" for j in rest if j in MAC_JOBS}], "look at `env` and `case` of `all`: these are the only two ways to pass")

    def test_main_ends_no_run(self):
        self.assertIn("\n  group: test-${{ github.ref == 'refs/heads/main' && github.run_id || github.ref }}\n  cancel-in-progress: true\n", self.text)

    def test_the_names_of_the_mac_jobs(self):
        """GitHub gives a job's `name`, or adds the matrix, where there is one."""
        macs = re.findall(r"(?ms)^MACS=\((.*?)\)", SCRIPT.read_text())
        self.assertEqual([sorted(shlex.split(m)) for m in macs], [sorted(MAC_JOBS)], "MACS in needs-mac.sh has to have the Mac jobs of test.yml")
        for j in MAC_JOBS:
            self.assertNotRegex(self.jobs[j], r"(?m)^    (name|strategy):", "needs-mac.sh looks for the job by its key in test.yml: no `name` or matrix")

    def test_what_the_jobs_may(self):
        plain = re.sub(r"(?m)[ \t]*#.*$", "", self.text)
        found = [(len(i), sorted(l.strip() for l in b.splitlines() if l.strip())) for i, b in re.findall(r"(?m)^( *)permissions:\n((?:\1  .*\n|\n)+)", plain)]
        self.assertEqual(found, [(0, ["contents: read"]), (4, ["actions: read", "contents: read", "pull-requests: read"])], "only `decide` reads pull requests and runs; nothing gets more")
        self.assertEqual(plain.count("permissions"), 2, "only `decide` reads pull requests and runs; nothing gets more")
        self.assertIn("\n    permissions:\n", self.jobs["decide"], "only `decide` reads pull requests and runs; nothing gets more")


if __name__ == "__main__":
    unittest.main()
