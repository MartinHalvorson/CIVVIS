#!/usr/bin/env python3
"""The gate builds the library's unit tests in shares, and loses none.

`tools/harness_share.py` rewrites the sources for the length of one build so
that a job compiles every `n`th test and not the others. What can go wrong
with that is silent: a test in no share is a test nobody runs, and a tree
left rewritten is a commit that switches tests off. So this file holds:

* the arithmetic, on small texts and on the tree itself: every test is kept
  by one share and only one;
* the tree to the form the arithmetic counts on (a `#[test]` alone on its
  line) and to holding no line the rewrite writes;
* a run, with a stand-in for cargo that says what it saw: the build sees the
  share, the run sees the tree as committed with the times it had, and the
  sources come back whatever the build did;
* the count after the run;
* the workflow: the jobs between them give every share once, of the same
  command, built with the same settings;
* the other way of choosing tests, by the files somebody names on their own
  machine: what a path means, where such a run builds and with what
  settings, and that a change made to a file while the build ran is kept.
"""

from __future__ import annotations

import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import harness_share as share  # noqa: E402

TOOL = ROOT / "tools" / "harness_share.py"
WORKFLOW = ROOT / ".github" / "workflows" / "tests.yml"

SEVEN = (
    b"fn helper() {}\n"
    b"#[test]\n"
    b"fn one() {}\n"
    b"mod tests {\n"
    b"    #[test]\n"
    b"    fn two() {}\n"
    b"    #[test]\r\n"
    b"    fn three() {}\r\n"
    b"\t#[test]\n"
    b"\tfn four() {}\n"
    b"    #[test]\n"
    b"    #[ignore]\n"
    b"    fn five() {}\n"
    b"    #[test]\n"
    b"    fn six() {}\n"
    b"    #[test]\n"
    b"    fn seven() {}\n"
    b"}\n"
)


def tests_of(data: bytes) -> list[int]:
    return [at for at, line in enumerate(data.split(b"\n")) if share.is_test(line)]


class TheSplit(unittest.TestCase):
    """One text, cut into shares."""

    def test_every_test_is_kept_by_one_share_and_only_one(self):
        places = tests_of(SEVEN)
        self.assertEqual(len(places), 7)
        for of in (1, 2, 3, 4, 7, 9):
            keepers = {place: [] for place in places}
            for which in range(1, of + 1):
                data, seen, kept = share.split(SEVEN, 0, which, of)
                self.assertEqual(seen, 7)
                self.assertEqual(kept, len(tests_of(data)))
                for place in tests_of(data):
                    keepers[place].append(which)
            self.assertEqual([len(who) for who in keepers.values()], [1] * 7, of)

    def test_a_test_that_is_not_kept_is_switched_off_where_it_stood(self):
        data, _, _ = share.split(SEVEN, 0, 1, 2)
        before, after = SEVEN.split(b"\n"), data.split(b"\n")
        self.assertEqual(len(before), len(after))
        changed = [(old, new) for old, new in zip(before, after) if old != new]
        self.assertEqual(changed, [
            (b"    #[test]", b"    #[cfg(any())]"),
            (b"\t#[test]", b"\t#[cfg(any())]"),
            (b"    #[test]", b"    #[cfg(any())]"),
        ])

    def test_a_line_ending_of_the_other_kind_is_kept(self):
        data, _, _ = share.split(SEVEN, 0, 2, 3)
        self.assertIn(b"    #[cfg(any())]\r\n    fn three() {}\r\n", data)

    def test_neighbours_go_to_different_shares(self):
        for of in (2, 3):
            kept = [tests_of(share.split(SEVEN, 0, which, of)[0]) for which in range(1, of + 1)]
            order = sorted((place, which) for which, places in enumerate(kept) for place in places)
            owners = [which for _, which in order]
            self.assertTrue(all(a != b for a, b in zip(owners, owners[1:])), owners)

    def test_the_count_carries_on_from_the_files_before(self):
        first = tests_of(share.split(SEVEN, 0, 1, 2)[0])
        shifted = tests_of(share.split(SEVEN, 1, 1, 2)[0])
        self.assertEqual(sorted(first + shifted), tests_of(SEVEN))
        self.assertEqual(share.split(SEVEN, 2, 1, 2)[0], share.split(SEVEN, 0, 1, 2)[0])

    def test_a_line_that_only_mentions_a_test_is_left_alone(self):
        text = (b"// #[test]\n"
                b"let text = \"#[test]\";\n"
                b"#[test] fn inline() {}\n"
                b"#[tests]\n"
                b"#[cfg(test)]\n")
        for which in (1, 2):
            data, seen, kept = share.split(text, 0, which, 2)
            self.assertEqual((data, seen, kept), (text, 0, 0))

    def test_one_share_of_one_is_the_file_itself(self):
        self.assertEqual(share.split(SEVEN, 0, 1, 1), (SEVEN, 7, 7))

    def test_a_share_is_written_as_one_number_over_another(self):
        self.assertEqual(share.parse_share("2/3"), (2, 3))
        self.assertEqual(share.parse_share("10/12"), (10, 12))
        for wrong in ("0/3", "4/3", "3", "1/0", "a/b", "1/3 ", "-1/3", "1/3/5", ""):
            with self.assertRaises(share.Refused, msg=wrong):
                share.parse_share(wrong)


class TheTree(unittest.TestCase):
    """The repository's own sources, as the split meets them."""

    @classmethod
    def setUpClass(cls):
        cls.files = {path: path.read_bytes() for path in share.library_sources(ROOT)}

    def test_the_library_has_tests_and_the_binaries_tests_are_not_counted(self):
        self.assertGreater(sum(len(tests_of(data)) for data in self.files.values()), 5000)
        self.assertFalse([path for path in self.files
                          if path.relative_to(ROOT).parts[:2] == ("src", "bin")])
        self.assertIn(ROOT / "src" / "lib.rs", self.files)
        # `src/main.rs` is the `civvis` binary, and has tests of its own.
        self.assertTrue((ROOT / "src" / "main.rs").is_file())
        self.assertNotIn(ROOT / "src" / "main.rs", self.files)

    def test_the_files_are_counted_in_one_order_whatever_order_the_disk_gives(self):
        # Two jobs on two runners number the tests separately, and a test is
        # in one share only if they number them alike.
        found = share.library_sources(ROOT)
        self.assertEqual(found, sorted(found))
        listing = Path.rglob

        def backwards(self, pattern):
            return reversed(sorted(listing(self, pattern)))

        with mock.patch.object(Path, "rglob", backwards):
            self.assertEqual(share.library_sources(ROOT), found)

    def test_every_test_of_the_library_stands_alone_on_its_line(self):
        # The split counts lines that are `#[test]` and nothing more. A test
        # written any other way would be in every share: built and run by
        # every job, and counted by none.
        strays = []
        for path, data in self.files.items():
            if share.TEST not in data:
                continue
            for number, line in enumerate(data.split(b"\n"), 1):
                code = line.split(b"//", 1)[0]
                if share.TEST in code and not share.is_test(line):
                    strays.append(f"{path.relative_to(ROOT)}:{number}")
        self.assertFalse(
            strays,
            "put `#[test]` on a line of its own (tools/harness_share.py): " + ", ".join(strays[:10]),
        )

    def test_no_file_is_committed_the_way_a_share_builds_it(self):
        # `#[cfg(any())]` is what the split writes over a test that is not
        # its share's. In a commit it is a test switched off for everybody.
        held = []
        for top in ("src", "tests"):
            for path in sorted((ROOT / top).rglob("*.rs")):
                data = path.read_bytes()
                if share.NOT_THIS_SHARE not in data:
                    continue
                held += [f"{path.relative_to(ROOT)}:{number}"
                         for number, line in enumerate(data.split(b"\n"), 1)
                         if share.NOT_THIS_SHARE in line]
        self.assertFalse(
            held,
            "a run of tools/harness_share.py was ended before it put the sources back, "
            "or the line is new: `python3 tools/harness_share.py --undo` undoes the first, "
            "and the second has to be spelled another way (`#[cfg(false)]`): "
            + ", ".join(held[:10]),
        )

    def test_two_three_and_four_shares_each_hold_every_test_once(self):
        with_tests = [(path, data) for path, data in self.files.items() if share.TEST in data]
        for of in (2, 3, 4):
            totals = [0] * of
            before = 0
            for path, data in with_tests:
                places = tests_of(data)
                keepers = dict.fromkeys(places, 0)
                for which in range(1, of + 1):
                    rewritten, seen, kept = share.split(data, before, which, of)
                    self.assertEqual(seen, len(places), path)
                    lines = rewritten.split(b"\n")
                    still = [place for place in places if share.is_test(lines[place])]
                    self.assertEqual(len(still), kept, path)
                    self.assertTrue(all(lines[place].strip() == share.NOT_THIS_SHARE
                                        for place in places if place not in still), path)
                    for place in still:
                        keepers[place] += 1
                    totals[which - 1] += kept
                self.assertEqual(set(keepers.values()) - {1}, set(), f"{path} in {of}")
                before += len(places)
            self.assertEqual(sum(totals), before)
            self.assertLessEqual(max(totals) - min(totals), 1, totals)


STAND_IN = r'''#!/usr/bin/env python3
"""A stand-in for cargo: says what the sources are as it runs."""
import os, pathlib, sys, time
tests = off = 0
for path in sorted(pathlib.Path("src").rglob("*.rs")):
    for line in path.read_bytes().split(b"\n"):
        tests += line.strip() == b"#[test]"
        off += line.strip() == b"#[cfg(any())]"
building = "--no-run" in sys.argv
given = {name: os.environ.get(name) for name in
         ("CARGO_TARGET_DIR", "RUSTFLAGS", "CARGO_PROFILE_CI_LTO")}
with open("seen.txt", "a") as seen:
    seen.write(f"{'build' if building else 'run'} tests={tests} off={off} "
               f"times={sorted(p.stat().st_mtime_ns for p in pathlib.Path('src').rglob('*.rs'))} "
               f"given={given} "
               f"args={' '.join(sys.argv[1:])}\n")
if building:
    edit = os.environ.get("STAND_IN_EDIT")
    if edit:
        with open(edit, "ab") as changed:
            changed.write(b"// a line somebody added while the build ran\n")
    gone = os.environ.get("STAND_IN_DELETE")
    if gone:
        os.unlink(gone)
    time.sleep(float(os.environ.get("STAND_IN_SLEEP", "0")))
    sys.exit(int(os.environ.get("STAND_IN_BUILD", "0")))
print("running the tests")
report = os.environ.get("STAND_IN_REPORT", "")
if report != "nothing":
    ran = int(report) if report else tests
    print(f"test result: ok. {ran - 1} passed; 0 failed; 1 ignored; 0 measured; "
          f"0 filtered out; finished in 0.01s", flush=True)
sys.exit(int(os.environ.get("STAND_IN_RUN", "0")))
'''

OLD = 1_600_000_000_000_000_000


#: What the tool reads from its surroundings. A test says which of them it
#: runs with: the suite itself runs on a gate runner and on people's machines.
SURROUNDINGS = ("GITHUB_ACTIONS", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "RUSTFLAGS",
                "CARGO_PROFILE_CI_LTO", "CARGO_HOME")


class InATreeOfItsOwn(unittest.TestCase):
    """The tool in a small tree of its own, with a stand-in for cargo."""

    SOURCES = {
        "src/lib.rs": b"mod ai;\n#[test]\nfn top() {}\n",
        "src/ai/mod.rs": SEVEN,
        "src/ai/plain.rs": b"pub fn nothing_to_test() {}\n",
        "src/bin/tool.rs": b"#[test]\nfn the_binarys_own() {}\n",
    }

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="harness-share-")).resolve()
        self.addCleanup(shutil.rmtree, self.tmp, True)
        (self.tmp / "tools").mkdir()
        shutil.copy(TOOL, self.tmp / "tools" / "harness_share.py")
        self.sources = dict(self.SOURCES)
        for at, (name, data) in enumerate(sorted(self.sources.items())):
            path = self.tmp / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            os.utime(path, ns=(OLD + at, OLD + at))
        self.stand_in = self.tmp / "cargo-stand-in"
        self.stand_in.write_text(STAND_IN)
        self.stand_in.chmod(0o755)

    def surroundings(self, **env: str) -> dict:
        plain = {name: value for name, value in os.environ.items() if name not in SURROUNDINGS}
        return {**plain, **env}

    def tool(self, *arguments: str, **env: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, "-B", str(self.tmp / "tools" / "harness_share.py"), *arguments],
            cwd=self.tmp, capture_output=True, text=True, timeout=60,
            env=self.surroundings(**env),
        )

    def seen(self) -> list[str]:
        path = self.tmp / "seen.txt"
        return path.read_text().splitlines() if path.exists() else []

    def assert_as_it_was(self, but: tuple = ()):
        for at, (name, data) in enumerate(sorted(self.sources.items())):
            if name in but:
                continue
            path = self.tmp / name
            self.assertEqual(path.read_bytes(), data, name)
            self.assertEqual(path.stat().st_mtime_ns, OLD + at, name)


class ARun(InATreeOfItsOwn):
    """A share, built and run."""

    def run_share(self, which: str = "1/2", **env: str) -> subprocess.CompletedProcess:
        return self.tool(which, "--", str(self.stand_in), "test", "--lib", **env)

    def test_the_build_sees_the_share_and_the_run_sees_the_tree_as_committed(self):
        done = self.run_share("1/2")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        build, run = self.seen()
        # Eight library tests and the binary's one, which no share touches.
        self.assertTrue(build.startswith("build tests=5 off=4 "), build)
        self.assertTrue(build.endswith(" args=test --lib --no-run"), build)
        self.assertTrue(run.startswith("run tests=9 off=0 "), run)
        self.assertTrue(run.endswith(" args=test --lib"), run)

    def test_the_other_share_builds_the_other_tests(self):
        self.assertEqual(self.run_share("2/2").returncode, 0)
        self.assertTrue(self.seen()[0].startswith("build tests=5 off=4 "))
        said = self.run_share("2/2").stdout
        self.assertIn("share 2 of 2: 4 of the library's 8 tests are in this build", said)
        first = self.run_share("1/2").stdout
        self.assertIn("share 1 of 2: 4 of the library's 8 tests are in this build", first)

    def test_the_files_get_back_their_bytes_and_the_times_they_had(self):
        self.assertEqual(self.run_share("1/3").returncode, 0)
        self.assert_as_it_was()
        build, run = self.seen()
        times = [OLD + at for at in range(len(self.sources))]
        # What cargo goes by: at the run, every file is as old as it was.
        self.assertIn(f"times={times}", run)
        self.assertNotIn(f"times={times}", build)

    def test_what_the_command_prints_is_passed_on_and_its_status_is_the_tools(self):
        done = self.run_share("1/2", STAND_IN_REPORT="4", STAND_IN_RUN="101")
        self.assertEqual(done.returncode, 101)
        self.assertIn("running the tests\n", done.stdout)
        self.assertIn("test result: ok. 3 passed; 0 failed; 1 ignored", done.stdout)
        self.assertIn("share 1 of 2: ran 4 of the 4 tests it kept", done.stdout)
        self.assertNotIn("::error::", done.stdout)
        self.assertNotIn("::warning::", done.stdout)

    def test_a_build_that_fails_ends_there_with_its_status_and_the_sources_back(self):
        done = self.run_share("1/2", STAND_IN_BUILD="101")
        self.assertEqual(done.returncode, 101)
        self.assertEqual(len(self.seen()), 1)
        self.assertIn("::error::share 1 of 2 of the unit tests did not build", done.stdout)
        self.assert_as_it_was()

    def test_a_command_that_does_not_exist_leaves_the_tree_as_it_was(self):
        done = self.tool("1/2", "--", str(self.tmp / "no-such-command"), "test")
        self.assertEqual(done.returncode, 2)
        self.assertIn("there is no", done.stderr)
        self.assert_as_it_was()

    def test_a_binary_that_ran_too_few_fails_though_it_passed(self):
        done = self.run_share("1/2", STAND_IN_REPORT="3")
        self.assertEqual(done.returncode, 1)
        self.assertIn("::error::share 1 of 2 kept 4 tests and its binary ran 3", done.stdout)

    def test_the_few_a_feature_hides_are_allowed_for(self):
        self.assertEqual(share.LEAST_RUN, 0.95)
        sources = b"".join(b"#[test]\nfn t() {}\n" for _ in range(200))
        (self.tmp / "src" / "ai" / "many.rs").write_bytes(sources)
        self.assertEqual(self.run_share("1/1", STAND_IN_REPORT="198").returncode, 0)
        self.assertEqual(self.run_share("1/1", STAND_IN_REPORT="197").returncode, 1)

    def test_one_that_ran_more_is_a_warning_and_the_verdict_stands(self):
        done = self.run_share("1/2", STAND_IN_REPORT="8")
        self.assertEqual(done.returncode, 0)
        self.assertIn("::warning::share 1 of 2 kept 4 tests and its binary ran 8", done.stdout)
        failed = self.run_share("1/2", STAND_IN_REPORT="8", STAND_IN_RUN="101")
        self.assertEqual(failed.returncode, 101)

    def test_a_pass_that_reports_no_tests_fails(self):
        done = self.run_share("1/2", STAND_IN_REPORT="nothing")
        self.assertEqual(done.returncode, 1)
        self.assertIn("reported", done.stdout)
        self.assertIn("::error::", done.stdout)
        failed = self.run_share("1/2", STAND_IN_REPORT="nothing", STAND_IN_RUN="7")
        self.assertEqual(failed.returncode, 7)

    def test_a_tree_that_is_already_a_share_is_refused_untouched(self):
        path = self.tmp / "src" / "ai" / "mod.rs"
        left = share.split(SEVEN, 0, 1, 2)[0]
        path.write_bytes(left)
        done = self.run_share("2/2")
        self.assertEqual(done.returncode, 2)
        self.assertIn("src/ai/mod.rs:5 already holds `#[cfg(any())]`", done.stderr)
        self.assertEqual(self.seen(), [])
        self.assertEqual(path.read_bytes(), left)
        self.assertEqual((self.tmp / "src" / "lib.rs").read_bytes(), self.sources["src/lib.rs"])

    def test_what_is_not_a_share_or_not_a_command_is_refused(self):
        for arguments in (("3/2", "--", str(self.stand_in)), ("1/2", str(self.stand_in)),
                          ("1/2", "-x", str(self.stand_in), "test"),
                          ("1/2", "--"), ("1/2",), ()):
            done = self.tool(*arguments)
            self.assertEqual(done.returncode, 2, arguments)
            self.assertEqual(self.seen(), [], arguments)
        self.assert_as_it_was()

    def test_ended_in_the_middle_of_its_build_it_puts_the_sources_back_first(self):
        for number in (signal.SIGTERM, signal.SIGINT):
            (self.tmp / "seen.txt").unlink(missing_ok=True)
            process = subprocess.Popen(
                [sys.executable, "-B", str(self.tmp / "tools" / "harness_share.py"),
                 "1/2", "--", str(self.stand_in), "test"],
                cwd=self.tmp, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                env=self.surroundings(STAND_IN_SLEEP="30"),
            )
            try:
                deadline = time.monotonic() + 20
                while not self.seen() and time.monotonic() < deadline:
                    time.sleep(0.05)
                self.assertTrue(self.seen(), "the build never began")
                self.assertNotEqual((self.tmp / "src" / "ai" / "mod.rs").read_bytes(), SEVEN)
                process.send_signal(number)
                process.communicate(timeout=20)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.communicate()
            self.assertEqual(process.returncode, 128 + number)
            self.assertEqual(len(self.seen()), 1)
            self.assert_as_it_was()


class TheTestsOfTheFilesYouName(InATreeOfItsOwn):
    """`--only`: on somebody's own machine, the tests of what they work on."""

    SOURCES = {
        "src/lib.rs": b"mod ai;\n#[test]\nfn top() {}\n",
        "src/main.rs": b"#[test]\nfn the_programs_own() {}\n",
        "src/bin/tool.rs": b"#[test]\nfn the_binarys_own() {}\n",
        "src/ai/mod.rs": SEVEN,
        "src/ai/plain.rs": b"pub fn nothing_to_test() {}\n",
        "src/game.rs": b"mod city;\n#[test]\nfn game() {}\n",
        "src/game/city.rs": b"#[test]\nfn a() {}\n#[test]\nfn b() {}\n",
        "src/game/city/tests.rs": b"#[test]\nfn c() {}\n#[test]\nfn d() {}\n#[test]\nfn e() {}\n",
        "src/game/rules.rs": b"#[test]\nfn rule() {}\n",
    }
    # Fifteen tests in the library, and one each in the two binaries, which
    # no choice of tests touches.
    LIBRARY, ALL = 15, 17

    def only(self, *paths: str, command: tuple = None, **env: str) -> subprocess.CompletedProcess:
        command = (str(self.stand_in), "test", "--lib") if command is None else command
        return self.tool("--only", *paths, *(("--", *command) if command else ()), **env)

    def kept(self, *paths: str) -> int:
        (self.tmp / "seen.txt").unlink(missing_ok=True)
        done = self.only(*paths)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        build, run = self.seen()
        self.assertTrue(run.startswith(f"run tests={self.ALL} off=0 "), run)
        tests, off = (int(number) for number in re.match(r"build tests=(\d+) off=(\d+) ", build).groups())
        self.assertEqual(tests + off, self.ALL)
        self.assertIn(f"{tests - 2} of the library's {self.LIBRARY} tests are in this build", done.stdout)
        self.assert_as_it_was()
        return tests - 2

    def test_a_file_is_that_file(self):
        self.assertEqual(self.kept("src/game/city/tests.rs"), 3)
        self.assertEqual(self.kept("src/game/city.rs"), 2)
        self.assertEqual(self.kept("src/game.rs"), 1)
        self.assertEqual(self.kept("src/ai/mod.rs"), 7)

    def test_a_directory_is_every_file_under_it(self):
        self.assertEqual(self.kept("src/game"), 6)
        self.assertEqual(self.kept("src/game/city"), 3)
        self.assertEqual(self.kept("src/game/"), 6)

    def test_several_paths_are_all_of_them_once(self):
        self.assertEqual(self.kept("src/game/city.rs", "src/game/city"), 5)
        self.assertEqual(self.kept("src/game", "src/game/city/tests.rs", "src/lib.rs"), 7)

    def test_a_path_may_be_given_whole(self):
        self.assertEqual(self.kept(str(self.tmp / "src" / "game" / "rules.rs")), 1)

    def test_what_names_no_test_of_the_library_is_refused_and_nothing_is_touched(self):
        for path, reason in (
                ("src/bin/tool.rs", "belongs to one of the binaries"),
                ("src/bin", "belongs to one of the binaries"),
                ("src/main.rs", "belongs to one of the binaries"),
                ("tools", "is not under src/"),
                ("src/game/nothing.rs", "there is no src/game/nothing.rs"),
                ("src/ai/plain.rs", "no test of the library is in src/ai/plain.rs"),
                ("src", "every test of the library is in those paths"),
        ):
            done = self.only(path)
            self.assertEqual(done.returncode, 2, path)
            self.assertIn(reason, done.stderr, path)
            self.assertEqual(self.seen(), [], path)
        self.assert_as_it_was()

    def test_a_refused_path_among_good_ones_refuses_the_run(self):
        done = self.only("src/game", "src/bin/tool.rs")
        self.assertEqual(done.returncode, 2)
        self.assertEqual(self.seen(), [])

    def test_only_without_a_path_or_with_an_empty_command_is_not_a_request(self):
        for arguments in (("--only",), ("--only", "--", str(self.stand_in)), ("--only", "src/game", "--"),
                          ("--undo", "src/game"), ("--only", "src/game", "--undo")):
            done = self.tool(*arguments)
            self.assertEqual(done.returncode, 2, arguments)
            self.assertIn("usage: harness_share.py --only PATH", done.stderr, arguments)
            self.assertEqual(self.seen(), [], arguments)
        self.assert_as_it_was()

    def cargo_named(self, directory: Path) -> Path:
        directory.mkdir(parents=True)
        shutil.copy(self.stand_in, directory / "cargo")
        return directory

    def test_given_no_command_it_runs_the_gates(self):
        path = self.cargo_named(self.tmp / "on-the-path")
        done = self.only("src/game/rules.rs", command=(), PATH=f"{path}{os.pathsep}{os.environ['PATH']}")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        build, run = self.seen()
        self.assertTrue(build.endswith(" args=test --profile ci --locked --lib --no-fail-fast --no-run"), build)
        self.assertTrue(run.endswith(" args=test --profile ci --locked --lib --no-fail-fast"), run)
        self.assertEqual(share.THE_GATES_COMMAND,
                         tuple(TheGate.COMMAND.split()))

    def test_cargo_is_found_where_rustup_puts_it_when_the_path_does_not_have_it(self):
        home = self.tmp / "cargo-home"
        self.cargo_named(home / "bin")
        bare = os.pathsep.join(part for part in ("/usr/bin", "/bin", str(Path(sys.executable).parent)))
        if shutil.which("cargo", path=bare):
            self.skipTest("this machine has a cargo among its system programs")
        done = self.only("src/game/rules.rs", command=(), PATH=bare, CARGO_HOME=str(home))
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(len(self.seen()), 2)
        nowhere = self.only("src/game/rules.rs", command=(), PATH=bare, CARGO_HOME=str(self.tmp / "none"))
        self.assertEqual(nowhere.returncode, 2)
        self.assertIn("there is no 'cargo' to run", nowhere.stderr)
        self.assert_as_it_was()

    def test_a_command_of_ones_own_keeps_what_it_hands_the_test_binary(self):
        done = self.only("src/game", command=(str(self.stand_in), "test", "--lib", "--", "--nocapture", "city"))
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        build, run = self.seen()
        # `--no-run` is cargo's: after the `--` the test binary would get it,
        # and cargo would build and run.
        self.assertTrue(build.endswith(" args=test --lib --no-run -- --nocapture city"), build)
        self.assertTrue(run.endswith(" args=test --lib -- --nocapture city"), run)

    def given(self, line: str) -> dict:
        return eval(re.search(r" given=(\{.*?\}) args=", line).group(1))  # the stand-in's own dict

    def test_on_ones_own_machine_it_builds_where_nothing_else_does(self):
        own = str(self.tmp / "target" / "harness-share")
        for arguments, env in (
                (("--only", "src/game", "--", str(self.stand_in), "test"), {}),
                (("--only", "src/game", "--", str(self.stand_in), "test"),
                 {"CARGO_TARGET_DIR": "/somewhere/else", "CARGO_BUILD_TARGET_DIR": "/and/another"}),
                (("1/2", "--", str(self.stand_in), "test"), {"CARGO_TARGET_DIR": "/somewhere/else"}),
                (("1/2", "--", str(self.stand_in), "test"), {"GITHUB_ACTIONS": "false"}),
        ):
            (self.tmp / "seen.txt").unlink(missing_ok=True)
            done = self.tool(*arguments, **env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertIn("building into target/harness-share, which nothing else uses", done.stdout)
            for line in self.seen():
                self.assertEqual(self.given(line)["CARGO_TARGET_DIR"], own, arguments)

    def test_on_a_gate_runner_the_build_stays_where_the_job_looks_for_it(self):
        for arguments in (("1/2", "--", str(self.stand_in), "test"),
                          ("--only", "src/game", "--", str(self.stand_in), "test")):
            for env, wanted in (({}, None), ({"CARGO_TARGET_DIR": "/the/jobs/own"}, "/the/jobs/own")):
                (self.tmp / "seen.txt").unlink(missing_ok=True)
                done = self.tool(*arguments, GITHUB_ACTIONS="true", **env)
                self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
                self.assertNotIn("building into", done.stdout)
                for line in self.seen():
                    self.assertEqual(self.given(line), {"CARGO_TARGET_DIR": wanted, "RUSTFLAGS": None,
                                                        "CARGO_PROFILE_CI_LTO": None})

    def test_it_builds_as_the_gate_does_where_nothing_says_otherwise(self):
        self.assertEqual(self.only("src/game").returncode, 0)
        for line in self.seen():
            given = self.given(line)
            self.assertEqual((given["RUSTFLAGS"], given["CARGO_PROFILE_CI_LTO"]), ("--cap-lints allow", "off"))
        (self.tmp / "seen.txt").unlink()
        self.assertEqual(self.only("src/game", RUSTFLAGS="-C target-cpu=native",
                                   CARGO_PROFILE_CI_LTO="thin").returncode, 0)
        for line in self.seen():
            given = self.given(line)
            self.assertEqual((given["RUSTFLAGS"], given["CARGO_PROFILE_CI_LTO"]),
                             ("-C target-cpu=native --cap-lints allow", "thin"))
        (self.tmp / "seen.txt").unlink()
        self.assertEqual(self.only("src/game", RUSTFLAGS="--cap-lints warn").returncode, 0)
        self.assertEqual(self.given(self.seen()[0])["RUSTFLAGS"], "--cap-lints warn")

    def test_a_share_built_on_ones_own_machine_gets_no_settings_it_did_not_ask_for(self):
        self.assertEqual(self.tool("1/2", "--", str(self.stand_in), "test").returncode, 0)
        for line in self.seen():
            given = self.given(line)
            self.assertEqual((given["RUSTFLAGS"], given["CARGO_PROFILE_CI_LTO"]), (None, None))

    def test_how_many_ran_is_said_and_nothing_is_made_of_it(self):
        # A filter of one's own runs a few of what was built.
        done = self.only("src/game", STAND_IN_REPORT="1")
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("only src/game: ran 1 of the 6 tests it kept", done.stdout)
        self.assertNotIn("::", done.stdout)
        self.assertEqual(self.only("src/game", STAND_IN_REPORT="nothing").returncode, 0)
        self.assertEqual(self.only("src/game", STAND_IN_RUN="101").returncode, 101)
        failed = self.only("src/game", STAND_IN_BUILD="101")
        self.assertEqual(failed.returncode, 101)
        self.assertIn("only src/game: the build failed (exit 101)", failed.stdout)
        self.assertNotIn("::error::", failed.stdout)

    def test_a_file_changed_while_the_build_ran_keeps_the_change(self):
        added = b"// a line somebody added while the build ran\n"
        for name in ("src/game/rules.rs", "src/game/city/tests.rs"):
            (self.tmp / "seen.txt").unlink(missing_ok=True)
            done = self.only("src/game/city.rs", STAND_IN_EDIT=name)
            self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
            self.assertIn(f"1 files changed while the build ran ({name})", done.stdout)
            self.assertIn("it is not run", done.stdout)
            # The build is of a tree that is no longer there: nothing is run.
            self.assertEqual(len(self.seen()), 1)
            self.assertEqual((self.tmp / name).read_bytes(), self.sources[name] + added)
            self.assert_as_it_was(but=(name,))
            (self.tmp / name).write_bytes(self.sources[name])
            os.utime(self.tmp / name, ns=(OLD + sorted(self.sources).index(name),) * 2)

    def test_a_file_of_the_build_that_was_changed_keeps_the_change_too(self):
        # `src/game/city.rs` is not rewritten (its tests are the ones kept),
        # so the tool has nothing of its own to undo in it and leaves it be.
        done = self.only("src/game/city.rs", STAND_IN_EDIT="src/game/city.rs")
        self.assertEqual((self.tmp / "src/game/city.rs").read_bytes(),
                         self.sources["src/game/city.rs"] + b"// a line somebody added while the build ran\n")
        self.assert_as_it_was(but=("src/game/city.rs",))
        self.assertEqual(done.returncode, 0)

    def test_a_file_deleted_while_the_build_ran_stays_deleted(self):
        done = self.only("src/game/city.rs", STAND_IN_DELETE="src/game/rules.rs")
        self.assertEqual(done.returncode, 1)
        self.assertFalse((self.tmp / "src/game/rules.rs").exists())
        self.assert_as_it_was(but=("src/game/rules.rs",))

    def killed_in_the_middle_of_a_build(self):
        process = subprocess.Popen(
            [sys.executable, "-B", str(self.tmp / "tools" / "harness_share.py"),
             "--only", "src/game/city.rs", "--", str(self.stand_in), "test"],
            cwd=self.tmp, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            env=self.surroundings(STAND_IN_SLEEP="2"),
        )
        deadline = time.monotonic() + 20
        while not self.seen() and time.monotonic() < deadline:
            time.sleep(0.05)
        process.kill()
        process.wait()
        time.sleep(2.2)  # the stand-in, which nobody waits for now, ends by itself

    def test_killed_outright_it_leaves_a_tree_that_undo_mends_and_nothing_else_will_build(self):
        self.killed_in_the_middle_of_a_build()
        left = (self.tmp / "src/ai/mod.rs").read_bytes()
        self.assertEqual(left.count(share.NOT_THIS_SHARE), 7)
        (self.tmp / "seen.txt").unlink()
        # Somebody's own change, made before they notice.
        mine = b"// mine\n"
        (self.tmp / "src/ai/mod.rs").write_bytes(left + mine)
        again = self.only("src/game")
        self.assertEqual(again.returncode, 2)
        self.assertIn("--undo", again.stderr)
        self.assertEqual(self.seen(), [])
        mended = self.tool("--undo")
        self.assertEqual(mended.returncode, 0)
        self.assertIn("13 tests switched back on in 5 files; nothing else was touched", mended.stdout)
        self.assertEqual((self.tmp / "src/ai/mod.rs").read_bytes(), SEVEN + mine)
        for name, data in self.sources.items():
            if name != "src/ai/mod.rs":
                self.assertEqual((self.tmp / name).read_bytes(), data, name)
        self.assertEqual(self.only("src/game").returncode, 0)

    def test_undo_on_a_tree_that_needs_none_says_so_and_changes_nothing(self):
        done = self.tool("--undo")
        self.assertEqual(done.returncode, 0)
        self.assertIn("no test is switched off", done.stdout)
        self.assert_as_it_was()

    def test_switching_on_is_the_exact_undoing_of_switching_off(self):
        for of in (2, 3):
            for which in range(1, of + 1):
                off, _, kept = share.split(SEVEN, 0, which, of)
                self.assertEqual(share.switch_on(off), (SEVEN, 7 - kept))
        self.assertEqual(share.switch_on(SEVEN), (SEVEN, 0))


class WhereItIsSaid(unittest.TestCase):
    """The gate uses shares and never a choice by path, and the guide tells
    people the command."""

    def test_no_workflow_builds_only_some_files_tests(self):
        # An experiment's workflow (`exp-<name>.yml`, which is never merged)
        # may measure whatever it likes.
        for path in sorted((ROOT / ".github").rglob("*.yml")):
            if path.name.startswith("exp-"):
                continue
            self.assertNotIn("harness_share.py --only", without_comments(path.read_text()), path.name)
            self.assertNotIn("harness_share.py --undo", without_comments(path.read_text()), path.name)

    def test_the_guide_and_the_agents_file_give_the_command(self):
        guide = (ROOT / "docs" / "VERSION_CONTROL.md").read_text()
        self.assertIn("python3 tools/harness_share.py --only ", guide)
        self.assertIn("python3 tools/harness_share.py --undo", guide)
        self.assertIn("tools/harness_share.py --only", (ROOT / "AGENTS.md").read_text())

    def test_what_the_tool_says_of_itself_is_how_it_is_called(self):
        text = TOOL.read_text()
        for line in ("    python3 tools/harness_share.py --only src/game/city/tests.rs\n",
                     "    python3 tools/harness_share.py --undo\n",
                     "    python3 tools/harness_share.py 2/3 -- cargo test --profile ci --locked --lib --no-fail-fast\n"):
            self.assertIn(line, text)
        self.assertIn(str(share.OWN_TARGET), text.split('"""', 2)[1])
        for path in ("src/game/city/tests.rs", "src/ai/advanced/tests/settling_tests.rs", "src/mapgen",
                     "src/game/city", "src/rules/tests.rs", "src/server/tests.rs",
                     "src/game/victory_conditions.rs"):
            self.assertTrue((ROOT / path).exists(), f"the tool's examples name {path}")


def job_texts() -> dict[str, str]:
    """Each job of the gate's workflow, by name, as written."""
    jobs = WORKFLOW.read_text().split("\njobs:\n", 1)[1]
    names = re.findall(r"^  ([a-z][a-z0-9-]*):\n", jobs, flags=re.M)
    parts = re.split(r"^  [a-z][a-z0-9-]*:\n", jobs, flags=re.M)[1:]
    return dict(zip(names, parts))


def without_comments(text: str) -> str:
    return "\n".join(line for line in text.split("\n") if not line.lstrip().startswith("#"))


class TheGate(unittest.TestCase):
    """The workflow gives every share to one job, and the same build to each."""

    COMMAND = "cargo test --profile ci --locked --lib --no-fail-fast"

    @classmethod
    def setUpClass(cls):
        cls.jobs = {name: without_comments(text) for name, text in job_texts().items()}
        cls.shares = {}
        for name, text in cls.jobs.items():
            for which, of, command in re.findall(
                    r"python3 tools/harness_share\.py (\d+)/(\d+) -- (.+)", text):
                cls.shares.setdefault(name, []).append((int(which), int(of), command))

    def test_the_jobs_between_them_run_every_share_once(self):
        self.assertTrue(self.shares, "no job builds a share")
        self.assertTrue(all(len(found) == 1 for found in self.shares.values()), self.shares)
        of = {found[0][1] for found in self.shares.values()}
        self.assertEqual(len(of), 1, f"the jobs do not agree on how many shares there are: {self.shares}")
        (of,) = of
        self.assertEqual(sorted(found[0][0] for found in self.shares.values()),
                         list(range(1, of + 1)))
        self.assertGreaterEqual(of, 2)

    def test_every_share_is_of_the_gates_one_command(self):
        self.assertEqual({found[0][2] for found in self.shares.values()}, {self.COMMAND})

    def test_the_required_check_runs_the_first_and_the_others_are_named_for_theirs(self):
        # In words: other tests of the workflow find where a job ends by a
        # name made of letters and hyphens.
        ordinal = {2: "second", 3: "third", 4: "fourth"}
        self.assertEqual(self.shares["cargo-test"][0][0], 1)
        for name, found in self.shares.items():
            if name != "cargo-test":
                self.assertEqual(name, f"rust-unit-tests-{ordinal[found[0][0]]}")

    def test_no_step_runs_the_whole_harness_where_a_pull_request_waits(self):
        for name, text in self.jobs.items():
            for line in text.split("\n"):
                if "cargo test" in line and "--lib" in line and "harness_share.py" not in line:
                    self.fail(f"{name} builds the library's whole harness: {line.strip()}")

    def test_every_share_is_built_with_the_same_settings(self):
        wanted = ("      CARGO_INCREMENTAL: 0\n",
                  '      CARGO_PROFILE_CI_LTO: "off"\n',
                  "      RUSTFLAGS: --cap-lints allow\n")
        for name in self.shares:
            env = self.jobs[name].split("    env:\n", 1)[1].split("    steps:\n", 1)[0]
            for line in wanted:
                self.assertIn(line, env, name)
            self.assertEqual(len(env.strip().split("\n")), len(wanted), f"{name}: {env}")

    def test_the_jobs_that_only_run_a_share_are_the_same_but_for_its_number(self):
        others = {name: self.jobs[name] for name in self.shares if name != "cargo-test"}
        self.assertTrue(others)
        plain = {re.sub(r"\b\d+/(\d+) -- ", r"K/\1 -- ", text.rstrip()) for text in others.values()}
        self.assertEqual(len(plain), 1, "the share jobs differ in more than their share")

    def test_each_is_a_rust_job_the_required_check_reads(self):
        gate = self.jobs["cargo-test"]
        for name in self.shares:
            if name == "cargo-test":
                continue
            self.assertIn(f"--rust-lane {name} ", gate)
            text = self.jobs[name]
            self.assertIn("    needs: scope\n", text)
            # When the job runs is what the other compile jobs say, to the
            # letter, and when it runs its share is built: no step of it
            # that the verdict rests on has a condition of its own.
            self.assertIn(
                "    if: ${{ !cancelled() && (github.event_name != 'pull_request' "
                "|| needs.scope.outputs.rust_gate == 'true') }}\n", text)
            self.assertEqual(text.count("    if: ${{"), 1)
            (step,) = [step for step in text.split("\n      - ")
                       if "python3 tools/harness_share.py " in step]
            self.assertNotIn("if:", step)
            self.assertNotIn("continue-on-error", text)
            self.assertNotIn("|| true", text)

    def test_each_measures_its_build_and_samples_its_tests_one_to_a_process(self):
        for name in self.shares:
            text = self.jobs[name]
            order = [text.index(step) for step in (
                "tools/ci_peak_memory.py watch ",
                "python3 tools/harness_share.py ",
                "tools/ci_peak_memory.py report ",
                "cargo nextest run --cargo-profile ci --locked --lib --no-fail-fast",
            )]
            self.assertEqual(order, sorted(order), name)
            self.assertIn("uses: taiki-e/install-action@nextest\n"
                          "        if: github.event_name != 'pull_request' && endsWith(github.sha, '0')",
                          text, name)


if __name__ == "__main__":
    unittest.main()
