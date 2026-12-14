#!/usr/bin/env python3
"""The bundle budget of a published lane: one number, and what happens at it.

`beta/publish.sh` fails a build whose lane weighs more than its budget, and
then nothing publishes, to civvis.ai/test or to the front page. On 2026-12-14
that held for twelve hours before anybody read the red run. These tests run
the budget's own lines of the script (between its two markers) with a weight
given, so what they check is what a publish does: over the budget it fails
and says both numbers, from 97% it passes with a warning pinned to the run,
below that it passes and says where the build sits.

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


def weigh(bundle_bytes: int, budget: int | None = None) -> subprocess.CompletedProcess[str]:
    """Run the script's budget lines for a lane of `bundle_bytes`."""
    env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C"}
    if budget is not None:
        env["BUNDLE_BUDGET_BYTES"] = str(budget)
    return subprocess.run(
        ["bash", "-c", f"set -euo pipefail\nbundle_bytes={bundle_bytes}\n" + budget_lines()
         + "echo reached-the-end\n"],
        capture_output=True, text=True, env=env, check=False,
    )


def digits(text: str) -> str:
    """`text` without the grouping a locale may give `printf "%'d"`."""
    return re.sub(r"(?<=\d),(?=\d{3})", "", text)


class TheBudgetIsOneNumber(unittest.TestCase):
    def test_it_is_twenty_seven_mebibytes(self):
        self.assertEqual(default_budget(), 27 * 1024 * 1024)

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
        self.assertIn("94% of the 27 MiB budget", ran.stdout)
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
        self.assertIn("100% of the 27 MiB budget", ran.stdout)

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


if __name__ == "__main__":
    unittest.main()
