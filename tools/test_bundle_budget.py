#!/usr/bin/env python3
"""The bundle budget of a published lane: one number, and what happens at it.

`beta/publish.sh` fails a build whose lane weighs more than its budget, and
then nothing publishes, to civvis.ai/test or to the front page. On 2026-12-14
that held for twelve hours before anybody read the red run. These tests run
the budget's own lines of the script (between its two markers) with a weight
given, so what they check is what a publish does: over the budget it fails
and says both numbers, from 97% it passes with a warning pinned to the run,
below that it passes and says where the build sits.

The same lines hold a lane to the one limit no setting moves: Cloudflare
Pages takes no file over 25 MiB. The largest file of a lane is found by
lines of the script that are run here too, on a directory made for it.

The number is restated in three other places (the note a desktop build
carries, the simulator loop's ledger, the README of the site), and each is
held here to the script's.
"""

from __future__ import annotations

import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "tools" / "simloop"))

import civvis_desktop_apps  # noqa: E402
import record as simloop_record  # noqa: E402

SCRIPT = ROOT / "beta" / "publish.sh"
BEGIN = "# --- the bundle budget: tools/test_bundle_budget.py runs from here ---\n"
END = "# --- the bundle budget: to here ---\n"


def budget_lines() -> str:
    text = SCRIPT.read_text(encoding="utf-8")
    assert text.count(BEGIN) == 1 and text.count(END) == 1, "the markers moved"
    return text.split(BEGIN, 1)[1].split(END, 1)[0]


def default_budget() -> int:
    found = re.findall(r"^budget=\$\{BUNDLE_BUDGET_BYTES:-(\d+)\}$", budget_lines(), re.M)
    assert len(found) == 1, found
    return int(found[0])


FILE_LIMIT = 25 * 1024 * 1024       # Cloudflare Pages: the largest single file.
LARGEST_BEGIN = "# --- the largest file: tools/test_bundle_budget.py runs from here ---\n"
LARGEST_END = "# --- the largest file: to here ---\n"


def weigh(bundle_bytes: int, budget: int | None = None, largest: int | None = None,
          named: str = "civvis.wasm") -> subprocess.CompletedProcess[str]:
    """Run the script's budget lines for a lane of `bundle_bytes`, whose
    largest file is `largest` bytes (or, as before the wall was checked,
    with no largest file known)."""
    env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C"}
    if budget is not None:
        env["BUNDLE_BUDGET_BYTES"] = str(budget)
    known = "" if largest is None else f"largest_bytes={largest}\nlargest_file={named!r}\n"
    return subprocess.run(
        ["bash", "-c", f"set -euo pipefail\nbundle_bytes={bundle_bytes}\n" + known + budget_lines()
         + "echo reached-the-end\n"],
        capture_output=True, text=True, env=env, check=False,
    )


def largest_of(directory: Path) -> tuple[int, str]:
    """Run the script's own lines that find a lane's largest file."""
    text = SCRIPT.read_text(encoding="utf-8")
    assert text.count(LARGEST_BEGIN) == 1 and text.count(LARGEST_END) == 1, "the markers moved"
    lines = text.split(LARGEST_BEGIN, 1)[1].split(LARGEST_END, 1)[0]
    ran = subprocess.run(
        ["bash", "-c", 'set -euo pipefail\nout="$1"\n' + lines
         + 'printf "%s\\n%s\\n" "$largest_bytes" "$largest_file"\n', "bash", str(directory)],
        capture_output=True, text=True, env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"}, check=True,
    )
    size, name = ran.stdout.split("\n")[:2]
    return int(size), name


def digits(text: str) -> str:
    """`text` without the grouping a locale may give `printf "%'d"`."""
    return re.sub(r"(?<=\d),(?=\d{3})", "", text)


class TheBudgetIsOneNumber(unittest.TestCase):
    def test_it_is_thirty_three_mebibytes(self):
        self.assertEqual(default_budget(), 33 * 1024 * 1024)

    def test_every_place_that_states_it_states_the_same(self):
        budget = default_budget()
        self.assertEqual(civvis_desktop_apps.BUNDLE_BUDGET_BYTES, budget)
        self.assertEqual(simloop_record.BUNDLE_BUDGET_BYTES, budget)
        readme = (ROOT / "beta" / "README.md").read_text(encoding="utf-8")
        self.assertIn(f"above **{budget // 1048576} MiB assembled**", readme)
        self.assertEqual(budget % 1048576, 0)     # Or "N MiB" would not say it.

    def test_no_other_file_carries_a_number_for_it(self):
        """A copy of the number that this file does not know of is one that
        the next raise leaves behind, as `25 MiB` was in three files."""
        said = re.compile(r"(\d+) MiB (?:bundle )?budget|budget of (\d+) MiB|(\d+) MiB assembled")
        allowed = str(default_budget() // 1048576)
        for folder, patterns in (("beta", ("*.sh", "*.md", "*.py", "*.mjs", "*.js")),
                                 ("tools", ("*.py", "*.sh")),
                                 (".github", ("*.yml",))):
            for pattern in patterns:
                for path in sorted((ROOT / folder).rglob(pattern)):
                    if path == Path(__file__).resolve():
                        continue
                    text = path.read_text(encoding="utf-8", errors="replace")
                    if "budget" not in text and "assembled" not in text:
                        continue
                    for line in text.splitlines():
                        if "bundle" not in line.lower() and "assembled" not in line:
                            continue
                        for found in said.finditer(line):
                            number = next(group for group in found.groups() if group)
                            with self.subTest(path=str(path.relative_to(ROOT)), line=line.strip()[:80]):
                                # History is allowed to name the old one.
                                if "It was 25 MiB" in line or "from the 25 MiB" in line:
                                    continue
                                self.assertEqual(number, allowed)

    def test_the_notes_say_the_number_they_divide_by(self):
        source = (ROOT / "tools" / "civvis_desktop_apps.py").read_text(encoding="utf-8")
        self.assertIn("artifacts.bundle_bytes * 100 // BUNDLE_BUDGET_BYTES", source)
        self.assertIn("BUNDLE_BUDGET_BYTES // (1024 * 1024)", source)
        self.assertNotIn("25 MiB", source)
        record = (ROOT / "tools" / "simloop" / "record.py").read_text(encoding="utf-8")
        self.assertIn("budget = BUNDLE_BUDGET_BYTES", record)
        self.assertNotIn("25 MiB", record)
        self.assertNotIn("26214400", record)


class WhatAPublishDoesAtTheBudget(unittest.TestCase):
    def test_a_lane_over_it_fails_and_says_both_numbers(self):
        budget = default_budget()
        ran = weigh(budget + 1)
        self.assertEqual(ran.returncode, 1)
        self.assertNotIn("reached-the-end", ran.stdout)
        self.assertIn(f"the bundle is {budget + 1} bytes, over the {budget} byte budget",
                      digits(ran.stderr))
        self.assertNotIn("::warning", ran.stdout)

    def test_the_lane_that_stopped_the_site_now_publishes(self):
        ran = weigh(26_678_385)        # The head lane of 2026-12-14.
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("77% of the 33 MiB budget", ran.stdout)
        self.assertIn("reached-the-end", ran.stdout)
        self.assertNotIn("::warning", ran.stdout)
        # And under the budget it had, it is the failure that was seen.
        was = weigh(26_678_385, budget=26_214_400)
        self.assertEqual(was.returncode, 1)
        self.assertIn("the bundle is 26678385 bytes, over the 26214400 byte budget",
                      digits(was.stderr))

    def test_exactly_at_it_passes(self):
        budget = default_budget()
        ran = weigh(budget)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("100% of the 33 MiB budget", ran.stdout)

    def test_from_ninety_seven_percent_the_run_carries_a_warning(self):
        budget = default_budget()
        at = -(-budget * 97 // 100)            # The first byte count at 97%.
        below, reached = weigh(at - 1), weigh(at)
        self.assertEqual((below.returncode, reached.returncode), (0, 0))
        self.assertNotIn("::warning", below.stdout)
        warning = [line for line in reached.stdout.splitlines() if line.startswith("::warning ")]
        self.assertEqual(len(warning), 1, reached.stdout)
        self.assertIn("title=The bundle is nearly over its budget::", warning[0])
        self.assertIn(f"{at} of {budget} bytes (97%)", digits(warning[0]))
        self.assertIn("nothing publishes", warning[0])
        self.assertIn("BUNDLE_BUDGET_BYTES", warning[0])
        self.assertIn("reached-the-end", reached.stdout)     # A warning, not a failure.

    def test_the_warning_goes_by_the_budget_in_force(self):
        self.assertIn("::warning", weigh(980, budget=1000).stdout)
        self.assertNotIn("::warning", weigh(969, budget=1000).stdout)
        self.assertEqual(weigh(1001, budget=1000).returncode, 1)

    def test_a_budget_named_in_the_environment_is_the_one_used(self):
        ran = weigh(26_678_385, budget=64 * 1024 * 1024)
        self.assertEqual(ran.returncode, 0)
        self.assertIn("39% of the 64 MiB budget", ran.stdout)

    def test_the_lane_of_the_day_the_budget_was_moved_again(self):
        # 2026-12-15: 95% of the 27 MiB it had, a day of growth from refused.
        ran = weigh(26_981_797, largest=17_895_104)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("77% of the 33 MiB budget", ran.stdout)
        self.assertNotIn("::warning", ran.stdout)
        was = weigh(26_981_797, budget=27 * 1024 * 1024)
        self.assertEqual(was.returncode, 0)
        self.assertIn("95% of the 27 MiB budget", was.stdout)


class TheWallNoBudgetMoves(unittest.TestCase):
    """Cloudflare Pages takes no file over 25 MiB."""

    def test_a_file_over_it_fails_the_lane_and_says_which_and_why(self):
        ran = weigh(30_000_000, largest=FILE_LIMIT + 1)
        self.assertEqual(ran.returncode, 1)
        self.assertNotIn("reached-the-end", ran.stdout)
        said = digits(ran.stderr)
        self.assertIn(f"civvis.wasm is {FILE_LIMIT + 1} bytes, over the {FILE_LIMIT} bytes "
                      "that Cloudflare Pages takes in one file", said)
        self.assertIn("no budget moves that", said)
        self.assertNotIn("byte budget", said)

    def test_exactly_at_it_passes_with_the_warning(self):
        ran = weigh(30_000_000, largest=FILE_LIMIT)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("reached-the-end", ran.stdout)
        self.assertIn("(100%)", ran.stdout)

    def test_no_budget_moves_it(self):
        self.assertEqual(weigh(30_000_000, budget=10 ** 12, largest=FILE_LIMIT + 1).returncode, 1)
        self.assertEqual(weigh(30_000_000, budget=10 ** 12, largest=FILE_LIMIT).returncode, 0)

    def test_it_is_said_before_the_budget_when_a_lane_is_over_both(self):
        ran = weigh(default_budget() + 1, largest=FILE_LIMIT + 1)
        self.assertEqual(ran.returncode, 1)
        self.assertIn("Cloudflare Pages takes in one file", ran.stderr)
        self.assertNotIn("byte budget", ran.stderr)
        # And a lane over the budget alone still hears of the budget.
        over = weigh(default_budget() + 1, largest=FILE_LIMIT - 1)
        self.assertEqual(over.returncode, 1)
        self.assertIn("byte budget", over.stderr)

    def test_from_eighty_percent_the_run_carries_a_warning_that_names_the_file(self):
        at = -(-FILE_LIMIT * 80 // 100)
        below, reached = weigh(26_000_000, largest=at - 1), weigh(26_000_000, largest=at, named="test/civvis.wasm")
        self.assertEqual((below.returncode, reached.returncode), (0, 0))
        self.assertNotIn("::warning", below.stdout)
        warning = [line for line in reached.stdout.splitlines() if line.startswith("::warning ")]
        self.assertEqual(len(warning), 1, reached.stdout)
        self.assertIn("title=A file is nearing the largest Cloudflare Pages takes::test/civvis.wasm is", warning[0])
        self.assertIn(f"{at} of {FILE_LIMIT} bytes (80%)", digits(warning[0]))
        self.assertIn("nothing publishes", warning[0])
        self.assertIn("no budget of the repository's moves it", warning[0])
        self.assertIn("reached-the-end", reached.stdout)

    def test_both_warnings_can_be_on_one_run(self):
        budget = default_budget()
        ran = weigh(budget, largest=FILE_LIMIT - 1)
        self.assertEqual(ran.returncode, 0)
        self.assertEqual(len([line for line in ran.stdout.splitlines() if line.startswith("::warning ")]), 2)

    def test_a_lane_whose_largest_file_was_not_found_is_held_to_the_budget_alone(self):
        self.assertEqual(weigh(26_000_000).returncode, 0)
        self.assertEqual(weigh(26_000_000, largest=0).returncode, 0)
        self.assertNotIn("::warning", weigh(26_000_000, largest=0).stdout)

    def test_the_budget_is_reached_before_the_wall_and_only_just(self):
        """What the note beside the number says the number is for: with the
        rest of the bundle as it was on 2026-12-15, the budget refuses a lane
        when its engine is within a mebibyte of the wall, and not before."""
        everything_else = 26_981_797 - 17_895_104
        engine_at_the_budget = default_budget() - everything_else
        self.assertLess(engine_at_the_budget, FILE_LIMIT)
        self.assertGreater(engine_at_the_budget, FILE_LIMIT - 1024 * 1024)

    def test_the_largest_file_is_found_whatever_and_wherever_it_is(self):
        import tempfile
        with tempfile.TemporaryDirectory() as made:
            out = Path(made)
            self.assertEqual(largest_of(out), (0, ""))
            (out / "assets" / "engine-deltas").mkdir(parents=True)
            (out / "civvis.wasm").write_bytes(b"e" * 5000)
            self.assertEqual(largest_of(out), (5000, "civvis.wasm"))
            (out / "total").write_bytes(b"t" * 10)          # `wc` says "total" of a batch.
            (out / "index.html").write_bytes(b"p" * 400)
            self.assertEqual(largest_of(out), (5000, "civvis.wasm"))
            # The bundle leaves these two kinds out; an upload does not.
            (out / "civvis.wasm.br").write_bytes(b"c" * 6000)
            self.assertEqual(largest_of(out), (6000, "civvis.wasm.br"))
            (out / "assets" / "engine-deltas" / "one.bin.gz").write_bytes(b"d" * 7000)
            self.assertEqual(largest_of(out), (7000, "assets/engine-deltas/one.bin.gz"))
            (out / "assets" / "a picture of two.webp").write_bytes(b"w" * 8000)
            self.assertEqual(largest_of(out), (8000, "assets/a picture of two.webp"))
            (out / "total").write_bytes(b"t" * 9000)
            self.assertEqual(largest_of(out), (9000, "total"))

    def test_the_script_looks_for_the_largest_file_before_it_weighs(self):
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertLess(text.index(LARGEST_END), text.index(BEGIN))
        self.assertIn("file_limit=26214400\n", budget_lines())
        self.assertEqual(FILE_LIMIT, 26_214_400)


if __name__ == "__main__":
    unittest.main()
