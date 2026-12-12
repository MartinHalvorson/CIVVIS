"""The supervisor's next-head prebuild (`# >>> next-head prebuild` block).

While a game plays, a background loop builds any newer origin/main tip in a
sibling worktree and stamps it with the revision and both binaries' SHA-256.
At the boundary the supervisor adopts that build for the exact head it checked
out, or falls through to its ordinary build. These tests run the production
blocks under zsh against a throwaway Git origin and a stub `cargo` that writes
binaries naming the revision it compiled.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

SUPERVISOR = Path(__file__).resolve().parent / "ops" / "civvis-game-supervisor.sh"


def _between(start: str, end: str) -> str:
    source = SUPERVISOR.read_text(encoding="utf-8")
    first = source.index(start)
    return source[first:source.index(end, first)]


def _prebuild_block() -> str:
    return (_between("# >>> mirror refresh waits\n", "# <<< mirror refresh waits\n")
            + _between("# >>> next-head prebuild\n", "# <<< next-head prebuild\n"))


STUB_CARGO = textwrap.dedent("""\
    #!/bin/sh
    # Stand-in for `cargo build --release --bin civvis_orders --bin civvis`.
    echo "$*" >> "$CARGO_CALLS"
    pwd >> "$CARGO_CALLS.cwd"
    rev=$(git rev-parse HEAD)
    # A merge that lands while this build runs (once): see the re-poll test.
    if [ -n "${CARGO_HOOK:-}" ] && [ ! -e "$CARGO_CALLS.hooked" ]; then
      touch "$CARGO_CALLS.hooked"; sh -c "$CARGO_HOOK"
    fi
    mkdir -p target/release
    printf 'orders %s\\n' "$rev" > target/release/civvis_orders
    printf 'mirror %s\\n' "$rev" > target/release/civvis
    exit "${CARGO_EXIT:-0}"
    """)


def _git(cwd: Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(cwd), *args], capture_output=True, text=True,
                          check=True).stdout.strip()


@unittest.skipUnless(shutil.which("zsh") and shutil.which("shasum"),
                     "requires the production zsh shell and shasum")
class NextHeadPrebuildTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.origin = self.root / "origin.git"
        self.repo = self.root / "repo"
        self.tree = self.root / "prebuild"
        self.logs = self.root / "logs"
        self.logs.mkdir()
        bin_dir = self.root / "bin"
        bin_dir.mkdir()
        cargo = bin_dir / "cargo"
        cargo.write_text(STUB_CARGO, encoding="utf-8")
        cargo.chmod(0o755)
        self.calls = self.root / "cargo-calls"
        self.env = {**os.environ,
                    "PATH": f"{bin_dir}:{os.environ['PATH']}",
                    "CARGO_CALLS": str(self.calls),
                    "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t",
                    "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}
        subprocess.run(["git", "init", "--quiet", "--bare", "-b", "main", str(self.origin)],
                       check=True, env=self.env)
        subprocess.run(["git", "clone", "--quiet", str(self.origin), str(self.repo)],
                       check=True, env=self.env, capture_output=True)
        (self.repo / ".gitignore").write_text("target/\n", encoding="utf-8")
        self.first = self._commit("first")

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _commit(self, text: str) -> str:
        (self.repo / "file.txt").write_text(text, encoding="utf-8")
        subprocess.run(["git", "-C", str(self.repo), "add", "-A"], check=True, env=self.env)
        subprocess.run(["git", "-C", str(self.repo), "commit", "--quiet", "-m", text],
                       check=True, env=self.env)
        subprocess.run(["git", "-C", str(self.repo), "push", "--quiet", "origin", "HEAD:main"],
                       check=True, env=self.env, capture_output=True)
        return _git(self.repo, "rev-parse", "HEAD")

    def _zsh(self, body: str) -> subprocess.CompletedProcess[str]:
        script = "\n".join([
            "set -u",
            f"LOGS={self.logs}",
            f"REPO={self.repo}",
            f"SUP={self.logs}/supervisor.log",
            'say() { print -r -- "say: $*" }',
            f"CIVVIS_PREBUILD_TREE={self.tree}",
            # The stub builds in milliseconds; at the production nice 10 a
            # loaded host (load ~90 on 2026-11-05) starved it past the waits.
            "CIVVIS_PREBUILD_NICE=0",
            _prebuild_block(),
            body,
        ])
        return subprocess.run(["zsh", "-c", script], capture_output=True, text=True,
                              env=self.env, cwd=self.root)

    def _cargo_calls(self) -> list[str]:
        if not self.calls.exists():
            return []
        return self.calls.read_text(encoding="utf-8").splitlines()

    def _make_tree(self) -> None:
        subprocess.run(["git", "-C", str(self.repo), "worktree", "add", "--quiet", "--detach",
                        str(self.tree), self.first], check=True, env=self.env)

    # -- stamps ---------------------------------------------------------------

    def test_a_stamp_vouches_only_for_its_revision_and_bytes(self) -> None:
        release = self.root / "release"
        release.mkdir()
        (release / "civvis_orders").write_text("a", encoding="utf-8")
        (release / "civvis").write_text("b", encoding="utf-8")
        done = self._zsh(textwrap.dedent(f"""\
            write_build_stamp {release} {'1' * 40} || exit 9
            build_stamp_matches {release} {'1' * 40} && print same
            build_stamp_matches {release} {'2' * 40} || print other-revision
            print -n changed > {release}/civvis_orders
            build_stamp_matches {release} {'1' * 40} || print other-bytes
            rm {release}/civvis
            build_stamp_matches {release} {'1' * 40} || print missing
            """))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.split(), ["same", "other-revision", "other-bytes", "missing"])

    # -- the background pass ------------------------------------------------------

    def test_a_newer_tip_is_built_and_stamped_without_moving_origin_main(self) -> None:
        self._make_tree()
        tracking = _git(self.repo, "rev-parse", "refs/remotes/origin/main")
        newer = self._commit("second")
        # The repo's own tracking ref was moved by the push above; put it back
        # to where a supervisor that has not fetched yet would see it.
        _git(self.repo, "update-ref", "refs/remotes/origin/main", tracking)
        done = self._zsh(f"prebuild_once {self.first} && print built")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("built", done.stdout)
        self.assertEqual(_git(self.tree, "rev-parse", "HEAD"), newer)
        stamp = (self.tree / "target/release/.civvis-built-revision").read_text().split()
        self.assertEqual(stamp[0], newer)
        self.assertEqual((self.tree / "target/release/civvis_orders").read_text(),
                         f"orders {newer}\n")
        self.assertEqual(_git(self.repo, "rev-parse", "refs/remotes/origin/main"), tracking,
                         "the prebuild must not move the shared origin/main ref")
        self.assertFalse((self.tree / "target/.civvis-prebuilding").exists())
        self.assertEqual(self._cargo_calls(),
                         ["build --release --bin civvis_orders --bin civvis"])

    def test_timed_out_exact_build_finishes_in_the_same_cargo_cache(self) -> None:
        self._make_tree()
        newer = self._commit("second")
        done = self._zsh(textwrap.dedent(f"""\
            PREBUILD_WAIT_S=0.4
            PREBUILD_PROGRESS_GRACE_S=0
            export CARGO_HOOK='echo compiled-library > target/example-artifact; exec sleep 5'
            prebuild_start {self.first}
            for i in {{1..100}}; do
              [[ -f "$PREBUILD_TREE/target/example-artifact" ]] && break
              sleep 0.05
            done
            [[ -f "$PREBUILD_TREE/target/example-artifact" ]] || exit 31
            adopt_prebuilt {newer} "$REPO/target/release" && exit 32
            [[ "$PREBUILD_INTERRUPTED_REVISION" == {newer} ]] || exit 33
            finish_interrupted_prebuild {newer} "$REPO/target/release" || exit 34
            build_stamp_matches "$REPO/target/release" {newer} || exit 35
            finish_interrupted_prebuild {newer} "$REPO/target/release" && exit 36
            exit 0
            """))
        self.assertEqual(done.returncode, 0, done.stderr + done.stdout)
        self.assertEqual((self.calls.with_suffix('.cwd')).read_text().splitlines(),
                         [str(self.tree), str(self.tree)])
        self.assertEqual((self.tree / 'target' / 'example-artifact').read_text().strip(),
                         'compiled-library')
        self.assertIn('in its existing cache', done.stdout)

    def test_foreground_recovery_refuses_an_unowned_running_wrong_or_dirty_tree(self) -> None:
        self._make_tree()
        newer = self._commit("second")
        done = self._zsh(textwrap.dedent(f"""\
            finish_interrupted_prebuild {self.first} "$REPO/target/release" && exit 41
            PREBUILD_INTERRUPTED_REVISION={self.first}
            PREBUILD_PID=$$
            finish_interrupted_prebuild {self.first} "$REPO/target/release" && exit 45
            PREBUILD_PID=""
            PREBUILD_INTERRUPTED_REVISION={newer}
            finish_interrupted_prebuild {newer} "$REPO/target/release" && exit 42
            PREBUILD_INTERRUPTED_REVISION={self.first}
            print dirty >> "$PREBUILD_TREE/file.txt"
            finish_interrupted_prebuild {self.first} "$REPO/target/release" && exit 43
            [[ ! -e "$REPO/target/release/civvis_orders" ]] || exit 44
            exit 0
            """))
        self.assertEqual(done.returncode, 0, done.stderr + done.stdout)
        self.assertEqual(self._cargo_calls(), [])

    def test_the_revision_in_play_and_an_already_built_tip_are_not_rebuilt(self) -> None:
        self._make_tree()
        done = self._zsh(f"prebuild_once {self.first} && print skipped")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self._cargo_calls(), [])
        self._commit("second")
        done = self._zsh(f"prebuild_once {self.first}; prebuild_once {self.first}")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(len(self._cargo_calls()), 1, "a stamped tip builds once")

    def test_a_failed_build_leaves_no_stamp(self) -> None:
        self._make_tree()
        self._commit("second")
        self.env["CARGO_EXIT"] = "101"
        done = self._zsh(f"prebuild_once {self.first} || print failed")
        self.assertIn("failed", done.stdout)
        self.assertFalse((self.tree / "target/release/.civvis-built-revision").exists())
        self.assertIn("FAILED", (self.logs / "prebuild.log").read_text())

    def test_a_dirty_prebuild_tree_is_left_alone(self) -> None:
        self._make_tree()
        self._commit("second")
        (self.tree / "file.txt").write_text("someone's edit", encoding="utf-8")
        done = self._zsh(f"prebuild_once {self.first} || print refused")
        self.assertIn("refused", done.stdout)
        self.assertEqual(self._cargo_calls(), [])
        self.assertEqual((self.tree / "file.txt").read_text(), "someone's edit")

    def test_the_loop_creates_its_worktree_and_stops_on_term(self) -> None:
        newer = self._commit("second")
        done = self._zsh(textwrap.dedent(f"""\
            CIVVIS_PREBUILD_POLL_S=30
            PREBUILD_POLL_S=30
            prebuild_start {self.first}
            for _ in {{1..300}}; do
              [[ -f {self.tree}/target/release/.civvis-built-revision ]] && break
              sleep 0.1
            done
            loop=$PREBUILD_PID
            prebuild_stop
            kill -0 $loop 2>/dev/null && print alive || print stopped
            """))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.split(), ["stopped"])
        self.assertEqual(_git(self.tree, "rev-parse", "HEAD"), newer)
        self.assertEqual(
            (self.tree / "target/release/.civvis-built-revision").read_text().split()[0], newer)

    def test_a_merge_during_a_build_is_built_without_waiting_out_a_poll(self) -> None:
        self._commit("second")
        hook = self.root / "merge.sh"
        hook.write_text(textwrap.dedent(f"""\
            cd {self.repo} && echo third > file.txt && git add -A \\
              && git commit -q -m third && git push -q origin HEAD:main
            """), encoding="utf-8")
        self.env["CARGO_HOOK"] = f"sh {hook}"
        done = self._zsh(textwrap.dedent(f"""\
            PREBUILD_POLL_S=30
            prebuild_start {self.first}
            for _ in {{1..300}}; do
              [[ $(cut -d' ' -f1 {self.tree}/target/release/.civvis-built-revision 2>/dev/null) == \\
                 $(git -C {self.repo} rev-parse HEAD) ]] && break
              sleep 0.1
            done
            prebuild_stop
            """))
        self.assertEqual(done.returncode, 0, done.stderr)
        third = _git(self.repo, "rev-parse", "HEAD")
        stamp = (self.tree / "target/release/.civvis-built-revision").read_text().split()[0]
        self.assertEqual(stamp, third, "the merge that landed mid-build was built at once")
        self.assertEqual(len(self._cargo_calls()), 2)

    # -- adoption at the boundary -----------------------------------------------

    def test_a_stamped_prebuild_of_the_head_is_adopted_byte_for_byte(self) -> None:
        self._make_tree()
        newer = self._commit("second")
        dest = self.repo / "target/release"
        dest.mkdir(parents=True)
        (dest / "civvis_orders").write_text("old", encoding="utf-8")
        done = self._zsh(f"prebuild_once {self.first}; adopt_prebuilt {newer} {dest} && print adopted")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("adopted", done.stdout)
        for name in ("civvis_orders", "civvis", ".civvis-built-revision"):
            self.assertEqual((dest / name).read_bytes(),
                             (self.tree / "target/release" / name).read_bytes(), name)
        self.assertEqual(list(dest.glob(".*.tmp")), [])

    def test_a_prebuild_of_another_revision_is_not_adopted(self) -> None:
        self._make_tree()
        self._commit("second")
        dest = self.repo / "target/release"
        dest.mkdir(parents=True)
        (dest / "civvis_orders").write_text("old", encoding="utf-8")
        done = self._zsh(f"prebuild_once {self.first}; adopt_prebuilt {'9' * 40} {dest} || print declined")
        self.assertIn("declined", done.stdout)
        self.assertEqual((dest / "civvis_orders").read_text(), "old")
        self.assertFalse((dest / ".civvis-built-revision").exists())

    def test_cpu_sample_counts_only_the_prebuild_tree_on_mac_and_linux(self) -> None:
        done = self._zsh(textwrap.dedent("""\
            PREBUILD_PID=70
            ps() {
              print -r -- '70 1 00:01.000'
              print -r -- '71 70 00:00:04'
              print -r -- '72 71 02:03.500'
              print -r -- '73 72 1-00:00:01'
              print -r -- '80 1 01:11:10'
              print -r -- '81 80 15:28.500'
            }
            prebuild_cpu_seconds
            PREBUILD_PID=999999
            prebuild_cpu_seconds || print missing
            """))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.splitlines(), ["86529.500", "missing"])

    def _wait_on_progress(self, sample: str, *, finish_during_grace: bool) -> list[str]:
        if not self.tree.exists():
            self._make_tree()
        newer = self._commit(f"prebuild {sample}")
        src = self.tree / "target/release"
        src.mkdir(parents=True)
        dest = self.repo / "target/release"
        dest.mkdir(parents=True)
        (dest / "civvis_orders").write_text("previous", encoding="utf-8")
        tick = self.root / "ticks"
        tick.write_text("0", encoding="utf-8")
        sample_body = {
            "busy": f'print "$(( 30 * $(<{tick}) )).000"',
            "stalled": "print 0.000",
            "unreadable": "return 1",
        }[sample]
        done = self._zsh(textwrap.dedent(f"""\
            PREBUILD_WAIT_S=1
            PREBUILD_PROGRESS_SAMPLE_S=1
            PREBUILD_PROGRESS_GRACE_S=2
            prebuild_building() {{
              [[ $(<{tick}) -lt 3 || {int(finish_during_grace)} -eq 0 ]] && print {newer}
            }}
            prebuild_cpu_seconds() {{ {sample_body}; }}
            prebuild_stop() {{ print stopped; }}
            sleep() {{
              local -i count=$(<{tick})
              count=$(( count + 1 ))
              print $count > {tick}
              if (( count == 3 && {int(finish_during_grace)} )); then
                print -r -- orders > {src}/civvis_orders
                print -r -- mirror > {src}/civvis
                write_build_stamp {src} {newer}
              fi
              command sleep 0.55
            }}
            adopt_prebuilt {newer} {dest} && print adopted || print rebuilt
            """))
        self.assertEqual(done.returncode, 0, done.stderr)
        if "adopted" in done.stdout.splitlines():
            self.assertEqual((dest / "civvis_orders").read_text(), "orders\n")
            self.assertEqual((dest / ".civvis-built-revision").read_text().split()[0], newer)
        else:
            self.assertEqual((dest / "civvis_orders").read_text(), "previous")
            self.assertFalse((dest / ".civvis-built-revision").exists())
        return done.stdout.splitlines()

    def test_busy_exact_prebuild_gets_one_window_and_avoids_a_fresh_build(self) -> None:
        out = self._wait_on_progress("busy", finish_during_grace=True)
        self.assertEqual(sum("handoff window" in line for line in out), 1, out)
        self.assertEqual(out[-1], "adopted", out)

    def test_idle_or_unreadable_compiler_is_not_given_more_time(self) -> None:
        for sample in ("stalled", "unreadable"):
            with self.subTest(sample=sample):
                # Each scenario gets a fresh fixture; the mock holds neither
                # a real Cargo process nor a ready output stamp.
                out = self._wait_on_progress(sample, finish_during_grace=False)
                self.assertFalse(any("handoff window" in line for line in out), out)
                self.assertEqual(out[-1], "rebuilt", out)
                shutil.rmtree(self.repo / "target")
                shutil.rmtree(self.tree / "target")

    def test_even_a_busy_compiler_cannot_extend_the_window_twice(self) -> None:
        out = self._wait_on_progress("busy", finish_during_grace=False)
        self.assertEqual(sum("handoff window" in line for line in out), 1, out)
        self.assertEqual(out[-1], "rebuilt", out)

    def test_an_explicit_operator_wait_limit_stays_absolute(self) -> None:
        self.env["CIVVIS_PREBUILD_WAIT_S"] = "14"
        out = self._zsh('print -r -- "$PREBUILD_WAIT_S $PREBUILD_PROGRESS_GRACE_S"')
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertEqual(out.stdout.splitlines(), ["14 0"])

    # -- while another harness holds the seat -----------------------------------

    def _waiting(self, *, pin: str | None, stamp: str | None, live_loop: bool) -> list[str]:
        block = _between("# >>> prebuild while waiting\n", "# <<< prebuild while waiting\n")
        call = Path(tempfile.mkdtemp(dir=self.root))
        head = call / "head"
        (head / "target/release").mkdir(parents=True)
        if stamp is not None:
            (head / "target/release/.civvis-built-revision").write_text(stamp + " aa bb\n")
        pinfile = call / "pin"
        if pin is not None:
            pinfile.write_text(pin + "\n")
        script = "\n".join([
            "set -u",
            f"PINFILE={pinfile}", f"HEAD_REPO={head}", "BUILD_STAMP_NAME=.civvis-built-revision",
            # a live loop is this very shell; a dead one is a pid that cannot exist
            f"PREBUILD_PID={'$$' if live_loop else '999999'}",
            'prebuild_start() { print -r -- "start $1 repo=$REPO" }',
            block,
            "prebuild_while_waiting",
        ])
        done = subprocess.run(["zsh", "-c", script], capture_output=True, text=True, check=True)
        return done.stdout.splitlines()

    def test_a_held_seat_keeps_the_next_head_compiling_from_what_is_built(self) -> None:
        out = self._waiting(pin="head", stamp="a" * 40, live_loop=False)
        self.assertEqual(len(out), 1)
        self.assertTrue(out[0].startswith(f"start {'a' * 40} repo=") and out[0].endswith("/head"),
                        out)

    def test_an_absent_pin_file_means_head(self) -> None:
        self.assertEqual(len(self._waiting(pin=None, stamp="b" * 40, live_loop=False)), 1)

    def test_a_running_loop_is_never_restarted_per_poll(self) -> None:
        self.assertEqual(self._waiting(pin="head", stamp="a" * 40, live_loop=True), [])

    def test_a_pinned_tree_or_an_unstamped_head_starts_nothing(self) -> None:
        self.assertEqual(self._waiting(pin="/some/tree", stamp="a" * 40, live_loop=False), [])
        self.assertEqual(self._waiting(pin="head", stamp=None, live_loop=False), [])
        self.assertEqual(self._waiting(pin="head", stamp="not-a-sha", live_loop=False), [])

    def test_both_seat_waits_keep_the_build_going(self) -> None:
        source = SUPERVISOR.read_text(encoding="utf-8")
        for line in ('leaving it alone and retrying in 60s"\n        prebuild_while_waiting\n        sleep 60',
                     'leaving it alone and retrying in 60s"\n    prebuild_while_waiting\n    sleep 60'):
            self.assertIn(line, source)

    # -- the boundary build ------------------------------------------------------

    def _head_build(self, pin: str, stamp: bool, adopt: bool, cargo_ok: bool = True,
                    resume: bool = False, stop_during: bool = False) -> list[str]:
        block = _between("  # >>> head build\n", "  # <<< head build\n")
        script = "\n".join([
            "set -u",
            "exec 3>&1",
            f"PIN={pin}", f"HEAD_REVISION={'a' * 40}", f"HEAD_SHA={'a' * 7}", "REPO=/r", "SUP=/dev/null",
            f"SUPERVISOR_LOCK={self.root}",
            'say() { print -r -- "say $*" }',
            "sleep() { print \"sleep $1\" }",
            _between("# >>> stop request\n", "# <<< stop request\n"),
            f"build_stamp_matches() {{ {'return 0' if stamp else 'return 1'} }}",
            f"adopt_prebuilt() {{ print adopt; {'return 0' if adopt else 'return 1'} }}",
            f"finish_interrupted_prebuild() {{ {'print resume; return 0' if resume else 'return 1'} }}",
            "write_build_stamp() { print stamp-written; return 0 }",
            "prebuild_stop() { print prebuild-stopped }",
            'note_build_seconds() { print "timed" }',
            # What the supervisor says of itself while the build runs, and a
            # stop taken as cargo returns: what the trap does at that moment.
            'marked() { [[ -f $BOUNDARY_BUILD_FILE && "$(<$BOUNDARY_BUILD_FILE)" == "$$" ]] }',
            "cargo() { print -u3 cargo; if marked; then : > $SUPERVISOR_LOCK/marked-during-cargo; fi; "
            f"{'stop_requested; ' if stop_during else ''}"
            f"{'return 0' if cargo_ok else 'return 1'} }}",
            "for _ in 1; do",
            block,
            'print "args ${CLIMB_BUILD_ARGS[*]:-none}"',
            "done",
            "if marked; then print still-marked; fi",
        ])
        done = subprocess.run(["zsh", "-c", script], capture_output=True, text=True, check=True)
        self.assertFalse((self.root / "boundary-build").exists(),
                         "the marker never outlives the boundary build")
        return done.stdout.splitlines()

    def test_head_binaries_already_vouched_for_skip_cargo(self) -> None:
        self.assertEqual(self._head_build("head", stamp=True, adopt=False),
                         ["args --no-build"])

    def test_an_adopted_prebuild_skips_the_boundary_build(self) -> None:
        out = self._head_build("head", stamp=False, adopt=True)
        self.assertNotIn("cargo", out)
        self.assertEqual(out[-1], "args --no-build")

    def test_finishing_the_prebuild_skips_cargo_in_the_fresh_tree(self) -> None:
        out = self._head_build("head", stamp=False, adopt=False, resume=True)
        self.assertEqual(out[:2], ["adopt", "resume"])
        self.assertNotIn("cargo", out)
        self.assertEqual(out[-1], "args --no-build")

    def test_without_a_prebuild_the_head_is_built_and_stamped(self) -> None:
        self.assertEqual(self._head_build("head", stamp=False, adopt=False),
                         ["adopt", "prebuild-stopped", "cargo", "timed", "stamp-written",
                          "args --no-build"])

    def test_a_pinned_tree_builds_as_before_and_the_climb_still_builds(self) -> None:
        self.assertEqual(self._head_build("/some/tree", stamp=True, adopt=True),
                         ["prebuild-stopped", "cargo", "timed", "args none"])

    def test_a_failed_build_waits_and_retries_the_cycle(self) -> None:
        out = self._head_build("head", stamp=False, adopt=False, cargo_ok=False)
        self.assertIn("sleep 120", out)
        self.assertNotIn("stamp-written", out)
        self.assertNotIn("timed", out, "a failed build is not a measurement")

    # -- the supervisor says when it is building --------------------------------

    def test_the_boundary_build_is_marked_for_exactly_as_long_as_it_runs(self) -> None:
        out = self._head_build("head", stamp=False, adopt=False)
        self.assertTrue((self.root / "marked-during-cargo").exists(),
                        "the marker names this supervisor while cargo runs")
        self.assertNotIn("still-marked", out)

    def test_a_failed_build_takes_its_marker_down_before_the_retry_wait(self) -> None:
        out = self._head_build("head", stamp=False, adopt=False, cargo_ok=False)
        self.assertIn("sleep 120", out)
        self.assertNotIn("still-marked", out)

    def test_a_head_that_needs_no_build_is_never_marked(self) -> None:
        for stamp, adopt in ((True, False), (False, True)):
            self._head_build("head", stamp=stamp, adopt=adopt)
            self.assertFalse((self.root / "marked-during-cargo").exists())

    def test_finishing_the_prebuild_is_marked_too(self) -> None:
        source = SUPERVISOR.read_text(encoding="utf-8")
        block = source[source.index("  # >>> head build\n"):source.index("  # <<< head build\n")]
        self.assertLess(block.index("boundary_build_begins"),
                        block.index("finish_interrupted_prebuild"))
        self.assertLess(block.index("finish_interrupted_prebuild"),
                        block.index('boundary_build_ends "the $HEAD_SHA prebuild is finished and adopted"'))

    def test_the_marker_lives_in_the_lock_so_it_cannot_outlast_the_supervisor(self) -> None:
        source = SUPERVISOR.read_text(encoding="utf-8")
        self.assertIn("BOUNDARY_BUILD_FILE=$SUPERVISOR_LOCK/boundary-build", source)
        self.assertIn('rm -rf -- "$SUPERVISOR_LOCK"', source)
        watchdog = (SUPERVISOR.parent / "ladder_watchdog.py").read_text(encoding="utf-8")
        self.assertIn('BOUNDARY_BUILD_MARKER = "boundary-build"', watchdog)

    # -- a stop request during the boundary build ------------------------------

    def test_a_stop_during_the_build_is_honoured_once_the_build_is_stamped(self) -> None:
        out = self._head_build("head", stamp=False, adopt=False, stop_during=True)
        self.assertEqual(out[:5], ["adopt", "prebuild-stopped", "cargo", "timed", "stamp-written"])
        self.assertEqual(len(out), 6, out)
        self.assertEqual(out[5], "say a stop was requested during the boundary build; the aaaaaaa "
                                 "build is finished and stamped, exiting before the launch")

    def test_a_stop_during_a_build_that_fails_exits_without_the_retry_wait(self) -> None:
        out = self._head_build("head", stamp=False, adopt=False, cargo_ok=False, stop_during=True)
        self.assertEqual(out[:3], ["adopt", "prebuild-stopped", "cargo"])
        self.assertEqual(out[3:], ["say a stop was requested during the boundary build; the aaaaaaa "
                                   "build failed, exiting before the launch"])

    def test_a_stop_at_any_other_moment_exits_at_once(self) -> None:
        block = _between("# >>> stop request\n", "# <<< stop request\n")
        done = subprocess.run(["zsh", "-c", f"set -u\nSUPERVISOR_LOCK={self.root}\n" + block + textwrap.dedent("""\
            HEAD_BUILD_RUNNING=1
            stop_requested
            print "building: stop=$STOP_AFTER_HEAD_BUILD"
            HEAD_BUILD_RUNNING=0
            stop_requested
            print not-reached
            """)], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.splitlines(), ["building: stop=1"])

    def test_a_real_term_while_cargo_runs_still_stamps_the_build(self) -> None:
        cargo = self.root / "bin" / "cargo"
        cargo.write_text("#!/bin/sh\necho compiling\nsleep 2\nexit 0\n", encoding="utf-8")
        script = "\n".join([
            "set -u",
            f"SUPERVISOR_LOCK={self.root}",
            _between("# >>> stop request\n", "# <<< stop request\n"),
            f"PIN=head HEAD_REVISION={'a' * 40} HEAD_SHA={'a' * 7} REPO=/r SUP=/dev/stdout",
            'say() { print -r -- "say $*" }',
            "build_stamp_matches() { return 1 }",
            "adopt_prebuilt() { return 1 }",
            "finish_interrupted_prebuild() { return 1 }",
            "write_build_stamp() { print stamp-written; return 0 }",
            "prebuild_stop() { : }",
            "note_build_seconds() { : }",
            "for _ in 1; do",
            _between("  # >>> head build\n", "  # <<< head build\n"),
            "print launched",
            "done",
        ])
        shell = subprocess.Popen(["zsh", "-c", script], stdout=subprocess.PIPE, text=True,
                                 env=self.env)
        try:
            self.assertEqual(shell.stdout.readline().strip(), "compiling")
            shell.terminate()                       # SIGTERM, as the watchdog sends
            out, _ = shell.communicate(timeout=30)
        finally:
            if shell.poll() is None:
                shell.kill()
        self.assertEqual(shell.returncode, 0)
        lines = out.splitlines()
        self.assertEqual(lines[0], "stamp-written")
        self.assertIn("exiting before the launch", lines[1])
        self.assertNotIn("launched", lines)

    def test_a_prebuild_in_flight_is_waited_on_no_longer_than_a_boundary_build(self) -> None:
        source = SUPERVISOR.read_text(encoding="utf-8")
        self.assertIn("PREBUILD_WAIT_S=${CIVVIS_PREBUILD_WAIT_S:-90}", source)

    def test_the_loop_is_wired_into_the_cycle(self) -> None:
        source = SUPERVISOR.read_text(encoding="utf-8")
        climb = source.index("python3 -u tools/civ6_civvis_climb.py")
        self.assertLess(source.index('prebuild_start "$HEAD_REVISION"'), climb)
        self.assertIn('"${CLIMB_BUILD_ARGS[@]}"', source[climb:climb + 2000])
        self.assertIn("prebuild_stop", source[source.index("trap "):source.index("trap ") + 200])
        self.assertEqual(source.count("cargo build --release --bin civvis_orders --bin civvis"), 3,
                         "prebuild, same-tree retry and fallback run the same command")

    # -- a slow host replays the head it has built ----------------------------

    SLOW = "HEAD_CHASE_LIMIT_S=300; note_build_seconds 6533"

    def _build_in_repo(self, revision: str) -> Path:
        """What a boundary build of `revision` leaves in the runtime tree."""
        release = self.repo / "target/release"
        release.mkdir(parents=True, exist_ok=True)
        (release / "civvis_orders").write_text(f"orders {revision}\n", encoding="utf-8")
        (release / "civvis").write_text(f"mirror {revision}\n", encoding="utf-8")
        done = self._zsh(f"write_build_stamp {release} {revision}")
        self.assertEqual(done.returncode, 0, done.stderr)
        return release

    def _replay(self, head: str, setup: str = SLOW) -> str:
        done = self._zsh(f"{setup}\nbuilt_head_to_replay {head} {self.repo}/target/release "
                         "|| print declined")
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def test_only_a_build_that_compiled_something_measures_the_host(self) -> None:
        done = self._zsh(textwrap.dedent("""\
            HEAD_CHASE_LIMIT_S=300
            host_builds_slowly || print unmeasured
            note_build_seconds 3
            [[ -e $BUILD_SECONDS_FILE ]] || print no-op-ignored
            note_build_seconds 6533
            host_builds_slowly && print slow
            note_build_seconds 8
            host_builds_slowly && print still-slow
            note_build_seconds 299
            host_builds_slowly || print quick
            note_build_seconds 300
            host_builds_slowly && print at-the-limit
            HEAD_CHASE_LIMIT_S=0
            host_builds_slowly || print limit-off
            """))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.split(),
                         ["unmeasured", "no-op-ignored", "slow", "still-slow", "quick",
                          "at-the-limit", "limit-off"])
        self.assertEqual((self.logs / "last-head-build-seconds").read_text().strip(), "300")

    def test_a_slow_host_replays_the_head_its_tree_holds(self) -> None:
        release = self._build_in_repo(self.first)
        newer = self._commit("second")
        self.assertEqual(self._replay(newer), self.first)
        self.assertEqual((release / "civvis").read_text(), f"mirror {self.first}\n")
        self.assertEqual(self._cargo_calls(), [], "nothing is built at the boundary")

    def test_a_host_that_builds_quickly_never_replays(self) -> None:
        self._build_in_repo(self.first)
        newer = self._commit("second")
        self.assertEqual(self._replay(newer, "HEAD_CHASE_LIMIT_S=300"), "declined")
        self.assertEqual(self._replay(newer, "HEAD_CHASE_LIMIT_S=300; note_build_seconds 87"),
                         "declined")
        self.assertEqual(self._replay(newer, self.SLOW + "; BUILT_HEAD_REPLAY_S=0"), "declined")

    def test_a_built_exact_head_is_left_to_the_ordinary_path(self) -> None:
        self._build_in_repo(self.first)
        self.assertEqual(self._replay(self.first), "declined")
        # ... and so is one the prebuild has finished and stamped.
        self._make_tree()
        newer = self._commit("second")
        done = self._zsh(f"prebuild_once {self.first}")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self._replay(newer), "declined")

    def test_a_build_past_the_replay_window_is_not_replayed(self) -> None:
        release = self._build_in_repo(self.first)
        newer = self._commit("second")
        stamp = release / ".civvis-built-revision"
        old = stamp.stat().st_mtime - 21601
        os.utime(stamp, (old, old))
        self.assertEqual(self._replay(newer), "declined")
        os.utime(stamp, (old + 120, old + 120))
        self.assertEqual(self._replay(newer), self.first)

    def test_only_a_vouched_revision_main_once_was_is_replayed(self) -> None:
        release = self._build_in_repo("9" * 40)
        newer = self._commit("second")
        self.assertEqual(self._replay(newer), "declined", "a revision main never was")
        self._build_in_repo(self.first)
        (release / "civvis").write_text("rebuilt by hand\n", encoding="utf-8")
        self.assertEqual(self._replay(newer), "declined", "bytes the stamp does not vouch for")

    def test_a_finished_prebuild_is_kept_and_replayed_while_the_next_one_compiles(self) -> None:
        release = self._build_in_repo(self.first)
        self._make_tree()
        second = self._commit("second")
        done = self._zsh(f"prebuild_once {self.first}")
        self.assertEqual(done.returncode, 0, done.stderr)
        kept = self.tree / "target/built"
        self.assertEqual((kept / "civvis").read_text(), f"mirror {second}\n")
        third = self._commit("third")
        # The loop has started on `third`: target/release is unstamped for
        # the hours that build takes.
        (self.tree / "target/release/.civvis-built-revision").unlink()
        self.assertEqual(self._replay(third), second)
        self.assertEqual((release / "civvis_orders").read_text(), f"orders {second}\n")
        self.assertEqual((release / "civvis").read_text(), f"mirror {second}\n")
        self.assertEqual((release / ".civvis-built-revision").read_bytes(),
                         (kept / ".civvis-built-revision").read_bytes())
        self.assertEqual(list(release.glob(".*.tmp")), [])
        # The next boundary plays what the tree now holds, with no second copy.
        self.assertEqual(self._replay(third), second)

    def test_the_replay_window_counts_from_the_build_not_from_the_copy(self) -> None:
        release = self._build_in_repo(self.first)
        self._make_tree()
        second = self._commit("second")
        done = self._zsh(f"prebuild_once {self.first}")
        self.assertEqual(done.returncode, 0, done.stderr)
        third = self._commit("third")
        kept = self.tree / "target/built/.civvis-built-revision"
        made = kept.stat().st_mtime - 21000
        os.utime(kept, (made, made))
        self.assertEqual(self._replay(third), second)
        self.assertEqual(int((release / ".civvis-built-revision").stat().st_mtime), int(made))
        # 601 s later the installed pair is past the window it was built in.
        stamp = release / ".civvis-built-revision"
        os.utime(stamp, (made - 601, made - 601))
        os.utime(kept, (made - 601, made - 601))
        self.assertEqual(self._replay(third), "declined")

    def test_a_kept_prebuild_behind_the_trees_own_build_is_not_installed(self) -> None:
        self._make_tree()
        done = self._zsh(f"prebuild_once {'0' * 40}")     # keeps `first`
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue((self.tree / "target/built/.civvis-built-revision").exists())
        second = self._commit("second")
        release = self._build_in_repo(second)
        third = self._commit("third")
        self.assertEqual(self._replay(third), second)
        self.assertEqual((release / "civvis").read_text(), f"mirror {second}\n")

    def test_a_slow_hosts_prebuild_runs_at_the_supervisors_priority(self) -> None:
        nice = self.root / "bin" / "nice"
        nice.write_text('#!/bin/sh\necho "$2" >> "$CARGO_CALLS.nice"\nshift 2\nexec "$@"\n',
                        encoding="utf-8")
        nice.chmod(0o755)
        self._make_tree()
        self._commit("second")
        done = self._zsh(f"PREBUILD_NICE=7; PREBUILD_SLOW_NICE=2; HEAD_CHASE_LIMIT_S=300\n"
                         f"prebuild_once {self.first}")
        self.assertEqual(done.returncode, 0, done.stderr)
        self._commit("third")
        done = self._zsh(f"PREBUILD_NICE=7; PREBUILD_SLOW_NICE=2; {self.SLOW}\n"
                         f"prebuild_once {self.first}")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(Path(str(self.calls) + ".nice").read_text().split(), ["7", "2"])

    def _boundary_replay(self, *, pin: str = "head", built: str | None = "b" * 40,
                         checkout_ok: bool = True) -> list[str]:
        block = _between("  # >>> built head replay\n", "  # <<< built head replay\n")
        seconds = self.logs / "last-head-build-seconds"
        seconds.write_text("6533\n", encoding="utf-8")
        script = "\n".join([
            "set -u",
            f"PIN={pin}", "REPO=/r", "SUP=/dev/null", "HEAD_CHASE_LIMIT_S=300",
            f"BUILD_SECONDS_FILE={seconds}",
            f"AT={'a' * 40}",
            'say() { print -r -- "say $*" }',
            "built_head_to_replay() {",
            '  print -u2 "asked $1 $2"',
            f"  {'print -r -- ' + built if built else 'return 1'}",
            "}",
            "git() {",
            '  case "$*" in',
            '    *rev-parse*) print -r -- "$AT" ;;',
            f"    *checkout*{'b' * 40}) {'AT=' + 'b' * 40 if checkout_ok else 'return 1'} ;;",
            '    *checkout*) AT=${@[-1]} ;;',
            "  esac",
            "}",
            block,
            'print -r -- "playing=${PLAYING_BUILT_HEAD:-none} at=$AT"',
        ])
        done = subprocess.run(["zsh", "-c", script], capture_output=True, text=True, check=True)
        return done.stderr.splitlines() + done.stdout.splitlines()

    def test_the_boundary_moves_the_tree_to_the_head_it_replays(self) -> None:
        out = self._boundary_replay()
        self.assertEqual(out[0], f"asked {'a' * 40} /r/target/release")
        self.assertEqual(out[-1], f"playing={'b' * 40} at={'b' * 40}")
        said = [line for line in out if line.startswith("say ")]
        self.assertEqual(len(said), 1)
        for part in ("origin/main is aaaaaaa", "took 6533s", "under 300s", "playing bbbbbbb"):
            self.assertIn(part, said[0])

    def test_a_boundary_with_nothing_to_replay_keeps_the_exact_head(self) -> None:
        self.assertEqual(self._boundary_replay(built=None),
                         [f"asked {'a' * 40} /r/target/release", f"playing=none at={'a' * 40}"])

    def test_a_tree_that_cannot_move_to_the_built_head_stays_exact(self) -> None:
        out = self._boundary_replay(checkout_ok=False)
        self.assertEqual(out[-1], f"playing=none at={'a' * 40}")
        self.assertEqual([line for line in out if line.startswith("say ")], [])

    def test_a_pinned_tree_never_replays(self) -> None:
        self.assertEqual(self._boundary_replay(pin="/some/tree"),
                         [f"playing=none at={'a' * 40}"])

    def _beside_the_game(self, *, pin: str = "head", replaying: bool, live_loop: bool) -> list[str]:
        block = _between("  # >>> prebuild beside the game\n", "  # <<< prebuild beside the game\n")
        script = "\n".join([
            "set -u",
            f"PIN={pin}", f"HEAD_REVISION={'a' * 40}",
            f"PLAYING_BUILT_HEAD={'a' * 40 if replaying else ''}",
            f"PREBUILD_PID={'$$' if live_loop else '999999'}",
            'prebuild_start() { print -r -- "start $1" }',
            block,
        ])
        done = subprocess.run(["zsh", "-c", script], capture_output=True, text=True, check=True)
        return done.stdout.splitlines()

    def test_a_replayed_head_keeps_the_build_in_flight(self) -> None:
        self.assertEqual(self._beside_the_game(replaying=True, live_loop=True), [])

    def test_a_replayed_head_with_no_loop_alive_starts_one(self) -> None:
        self.assertEqual(self._beside_the_game(replaying=True, live_loop=False),
                         [f"start {'a' * 40}"])

    def test_an_exact_head_restarts_the_loop_as_before(self) -> None:
        self.assertEqual(self._beside_the_game(replaying=False, live_loop=True),
                         [f"start {'a' * 40}"])
        self.assertEqual(self._beside_the_game(pin="/some/tree", replaying=False, live_loop=True),
                         [])

    def test_the_replay_is_wired_into_the_cycle(self) -> None:
        source = SUPERVISOR.read_text(encoding="utf-8")
        checkout = source.index("git checkout --quiet --detach origin/main")
        replay = source.index("  # >>> built head replay\n")
        arm = source.index("if ! resolve_forced_arm; then")
        self.assertLess(checkout, replay)
        self.assertLess(replay, arm, "the tree moves before the force files are read")
        self.assertIn('"$HEAD_SHA" != "$ORIGIN_MAIN_SHA" && "$HEAD_SHA" != "$PLAYING_BUILT_HEAD"',
                      source)
        self.assertIn('[[ "$PIN" == "head" && -z "${PLAYING_BUILT_HEAD:-}" ]]',
                      _between("  # >>> head recheck\n", "  # <<< head recheck\n"))
        self.assertIn("BUILT_HEAD_REPLAY_S=${CIVVIS_BUILT_HEAD_REPLAY_S:-21600}", source)
        self.assertIn("HEAD_FETCH_GRACE_S=${CIVVIS_HEAD_FETCH_GRACE_S:-21600}", source)


if __name__ == "__main__":
    unittest.main()
