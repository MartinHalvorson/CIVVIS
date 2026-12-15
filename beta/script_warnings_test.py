#!/usr/bin/env python3
"""The publish's minifier has nothing to warn of in the site's scripts.

2026-12-15: a change kept a planet minimap's ground between frames by pointing
`mx2`, the minimap's drawing context, at a canvas of its own while the ground
was painted (#7780). `mx2` was a `const`. The first minimap frame of every
planet world threw "Assignment to constant variable", the page said "CIVVIS
boot failed", and the half-hourly publish stopped at "Check the test lane
plays" (run 49506630142) and would have at every run after it: nothing merged
could reach civvis.ai until the line was mended.

No check of that pull request had run the line. The tests here that cut code
out of `app.js` hand it stand-ins, and a stand-in document makes no canvas to
keep a picture in; the lanes `publish_lanes_test.py` builds are built without
the minifier.

The minifier knew. `beta/publish.sh` strips the scripts with esbuild, and its
log for that run says, twice, `This assignment will throw because "mx2" is a
constant`: a warning, two hundred lines above the failure, in a log nobody
reads while it is green. esbuild warns of a script only what will go wrong, or
almost certainly go wrong, when the script runs: an assignment to a constant,
a second `case` or key of the same name, a comparison that can only be false.
The scripts as they stand draw none. So this asks the same esbuild, pinned
where `publish.sh` pins it, with the flags `publish.sh` gives it, and fails on
anything it says.

Twice over. Each script alone, as the publish strips them; and the scripts
the page names, joined in the order it names them, because that is the
program a browser makes of them: one scope, in which a script may assign to
another's `const` or declare a name another already has, and esbuild reading
one file cannot see either.

It needs `npx` and, the first time, the package registry. Without them a
developer's machine skips it; a runner fails it, so that the gate cannot lose
this check without saying so.
"""

from __future__ import annotations

import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
PUBLISH = ROOT / "beta" / "publish.sh"
PAGE = ROOT / "web" / "index.html"

#: The scripts a lane publishes: the viewer's, and the three beside the page.
PUBLISHED = sorted((ROOT / "web" / "assets").glob("*.js")) + [
    ROOT / "beta" / name for name in ("shim.js", "worker.js", "_worker.js")
]

#: A message as esbuild prints it without colour, and the place under it.
MESSAGE = re.compile(r"^[^\w\s] \[(WARNING|ERROR)\] (.+)$")
PLACE = re.compile(r"^ {4}(\S.*):(\d+):(\d+):$")

ON_A_RUNNER = os.environ.get("GITHUB_ACTIONS") == "true"


def pinned_minifier() -> str:
    pins = re.findall(r'^ESBUILD="(esbuild@\d+\.\d+\.\d+)"$', PUBLISH.read_text(encoding="utf-8"), re.M)
    if len(pins) != 1:
        raise AssertionError(f"beta/publish.sh pins its minifier {len(pins)} times, not once")
    return pins[0]


def page_scripts(page: pathlib.Path = PAGE) -> list[pathlib.Path]:
    """The scripts the page's own markup names, in the order it names them."""
    named = re.findall(r'<script src="/(assets/[A-Za-z0-9_.-]+\.js)"', page.read_text(encoding="utf-8"))
    return [ROOT / "web" / name for name in named]


def messages(printed: str) -> list[tuple[str, str, int]]:
    """`(what, file, line)` for each warning or error in esbuild's output."""
    found, lines = [], printed.splitlines()
    for at, line in enumerate(lines):
        message = MESSAGE.match(line)
        if not message:
            continue
        place = next((PLACE.match(below) for below in lines[at + 1:at + 4] if PLACE.match(below)), None)
        found.append((message.group(2), place.group(1) if place else "", int(place.group(2)) if place else 0))
    return found


def minifier_says(scripts: list[pathlib.Path]) -> list[tuple[str, str, int]] | None:
    """What the publish's minifier says of `scripts`, or None if it could not be run."""
    if not shutil.which("npx"):
        return None
    with tempfile.TemporaryDirectory() as out:
        try:
            run = subprocess.run(
                ["npx", "--yes", pinned_minifier(), *map(str, scripts),
                 # As beta/publish.sh strips them ...
                 "--minify-whitespace", "--charset=utf8", "--legal-comments=none", "--log-level=warning",
                 # ... and every message, plainly.
                 "--log-limit=0", "--color=false", f"--outdir={out}"],
                capture_output=True, text=True, timeout=600)
        except (OSError, subprocess.TimeoutExpired):
            return None
        said = messages(run.stderr)
        # One stripped script for each one given, wherever under `out` esbuild
        # put it (scripts of several folders keep their folders there).
        written = sum(1 for _ in pathlib.Path(out).rglob("*.js")) == len(scripts)
        if said or (run.returncode == 0 and written):
            return said
        # Neither a message nor the stripped scripts: npx could not fetch or
        # start it (no network, no registry), which is no verdict on a script.
        return None


def as_one_program(scripts: list[pathlib.Path], folder: pathlib.Path) -> tuple[pathlib.Path, list[tuple[int, pathlib.Path]]]:
    """`scripts` joined in order, and the line each one starts on in the join."""
    joined, starts, line = [], [], 1
    for script in scripts:
        text = script.read_text(encoding="utf-8")
        if not text.endswith("\n"):
            text += "\n"
        starts.append((line, script))
        joined.append(text)
        line += text.count("\n")
    program = folder / "the-page-as-one-program.js"
    program.write_text("".join(joined), encoding="utf-8")
    return program, starts


def where(line: int, starts: list[tuple[int, pathlib.Path]]) -> tuple[pathlib.Path, int]:
    """The script, and the line of it, that line `line` of the join came from."""
    first, script = max((start for start in starts if start[0] <= line), key=lambda start: start[0])
    return script, line - first + 1


def page_says(scripts: list[pathlib.Path]) -> list[tuple[str, str, int]] | None:
    """What the minifier says of `scripts` read as one program, each place its own script's."""
    with tempfile.TemporaryDirectory() as folder:
        program, starts = as_one_program(scripts, pathlib.Path(folder))
        said = minifier_says([program])
        if said is None:
            return None
        placed = []
        for what, _, line in said:
            script, own = where(line, starts) if line else (program, 0)
            placed.append((what, script.name, own))
        return placed


def told(said: list[tuple[str, str, int]]) -> str:
    return "\n".join(f"  {pathlib.Path(file).name}:{line}: {what}" for what, file, line in said)


class WhatTheMinifierSays(unittest.TestCase):
    def heard(self, said):
        """`said`, or this test skipped (failed, on a runner) when the minifier could not be run."""
        if said is None:
            reason = f"`npx {pinned_minifier()}` could not be run here (no npx, or no package registry)"
            if ON_A_RUNNER:
                self.fail(reason + ": the gate would be without this check")
            self.skipTest(reason)
        return said

    def test_it_warns_of_nothing_in_a_published_script(self):
        self.assertGreaterEqual(len(PUBLISHED), 14)
        for script in PUBLISHED:
            self.assertTrue(script.is_file(), script)
        said = self.heard(minifier_says(PUBLISHED))
        self.assertEqual(said, [], "the publish's minifier warns of a script the site would ship:\n" + told(said))

    def test_nor_in_the_page_read_as_the_one_program_its_scripts_make(self):
        scripts = page_scripts()
        # The join is of what the page really loads: the viewer's main script
        # and the ones split from it, each a file that is there.
        self.assertGreaterEqual(len(scripts), 10)
        self.assertIn(ROOT / "web" / "assets" / "app.js", scripts)
        self.assertEqual(len(set(scripts)), len(scripts))
        for script in scripts:
            self.assertTrue(script.is_file(), script)
        said = self.heard(page_says(scripts))
        self.assertEqual(said, [], "read together as the page reads them, the viewer's scripts draw a warning:\n" + told(said))


class TheCheckCanFail(unittest.TestCase):
    """The two faults of 2026-12-15's kind, in scripts made for the purpose."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)

    def script(self, name: str, text: str) -> pathlib.Path:
        path = self.folder / name
        path.write_text(text, encoding="utf-8")
        return path

    def heard(self, said):
        if said is None:
            if ON_A_RUNNER:
                self.fail("the publish's minifier could not be run on this runner")
            self.skipTest("the publish's minifier could not be run here")
        return said

    def test_an_assignment_to_a_constant_of_the_same_script_is_named_with_its_line(self):
        # The shape of #7780: the context swapped for one painting and put back.
        swapped = self.script("swapped.js", (
            'const mini = document.getElementById("mini"), mx2 = mini.getContext("2d");\n'
            "function paintKept(kept) {\n"
            "  const main = mx2;\n"
            "  mx2 = kept;\n"
            "  try { mx2.fillRect(0, 0, 1, 1); } finally { mx2 = main; }\n"
            "}\n"))
        said = self.heard(minifier_says([swapped]))
        self.assertEqual([(file and pathlib.Path(file).name, line) for _, file, line in said],
                         [("swapped.js", 4), ("swapped.js", 5)])
        for what, _, _ in said:
            self.assertIn('"mx2" is a constant', what)
            self.assertIn("[assign-to-constant]", what)
        # And the mended line draws nothing.
        mended = self.script("mended.js", swapped.read_text(encoding="utf-8").replace(
            ', mx2 = mini.getContext("2d");', ';\nlet mx2 = mini.getContext("2d");'))
        self.assertEqual(self.heard(minifier_says([mended])), [])

    def test_one_script_assigning_to_anothers_constant_is_seen_only_in_the_join(self):
        first = self.script("first.js", "// the page's first script\nconst kept = 1;\n")
        second = self.script("second.js", "function later() {\n  kept = 2;\n}\n")
        # Alone, each is a script with nothing wrong in it.
        self.assertEqual(self.heard(minifier_says([first, second])), [])
        said = self.heard(page_says([first, second]))
        self.assertEqual([(file, line) for _, file, line in said], [("second.js", 2)])
        self.assertIn("[assign-to-constant]", said[0][0])

    def test_a_name_two_scripts_both_declare_is_seen_in_the_join(self):
        # A browser refuses the whole second script: "Identifier 'shared' has
        # already been declared".
        first = self.script("first.js", "let shared = 1;\n")
        second = self.script("second.js", "function fine() {}\nconst shared = 2;\n")
        said = self.heard(page_says([first, second]))
        self.assertEqual([(file, line) for _, file, line in said], [("second.js", 2)])
        self.assertIn("already been declared", said[0][0])


class HowTheOutputIsRead(unittest.TestCase):
    """No minifier needed: esbuild's own words for 2026-12-15, as the publish logged them."""

    LOGGED = (
        '▲ [WARNING] This assignment will throw because "mx2" is a constant [assign-to-constant]\n'
        "\n"
        "    lane-test/assets/app.js:27445:6:\n"
        "      27445 │       mx2 = PLANET_MINI_BG.ctx;\n"
        "            ╵       ~~~\n"
        "\n"
        '  The symbol "mx2" was declared a constant here:\n'
        "\n"
        "    lane-test/assets/app.js:1559:45:\n"
        '      1559 │ const mini = document.getElementById("mini"), mx2 = mini.getContext("2d");\n'
        "           ╵                                              ~~~\n"
        "\n"
        "1 warning\n")

    def test_a_warning_is_read_with_the_place_it_names_first(self):
        self.assertEqual(messages(self.LOGGED), [
            ('This assignment will throw because "mx2" is a constant [assign-to-constant]',
             "lane-test/assets/app.js", 27445)])

    def test_an_error_is_read_too_and_npms_own_lines_are_not(self):
        printed = ("npm warn exec The following package was not found and will be installed: esbuild@0.24.0\n"
                   '✘ [ERROR] The symbol "shared" has already been declared\n\n    one.js:7:6:\n')
        self.assertEqual(messages(printed), [('The symbol "shared" has already been declared', "one.js", 7)])
        self.assertEqual(messages("npm error code ENOTFOUND\nnpm error network request failed\n"), [])

    def test_a_line_of_the_join_is_traced_to_its_script(self):
        a, b, c = (pathlib.Path(name) for name in ("a.js", "b.js", "c.js"))
        starts = [(1, a), (4, b), (10, c)]
        self.assertEqual(where(1, starts), (a, 1))
        self.assertEqual(where(3, starts), (a, 3))
        self.assertEqual(where(4, starts), (b, 1))
        self.assertEqual(where(9, starts), (b, 6))
        self.assertEqual(where(12, starts), (c, 3))

    def test_a_script_without_a_last_newline_does_not_run_into_the_next(self):
        with tempfile.TemporaryDirectory() as name:
            folder = pathlib.Path(name)
            (folder / "a.js").write_text("const a = 1; // no newline", encoding="utf-8")
            (folder / "b.js").write_text("const b = 2;\n", encoding="utf-8")
            program, starts = as_one_program([folder / "a.js", folder / "b.js"], folder)
            self.assertEqual(program.read_text(encoding="utf-8"), "const a = 1; // no newline\nconst b = 2;\n")
            self.assertEqual([start for start, _ in starts], [1, 2])

    def test_the_minifier_asked_is_the_one_the_publish_pins(self):
        self.assertRegex(pinned_minifier(), r"^esbuild@\d+\.\d+\.\d+$")
        self.assertIn(f'npx --yes "$ESBUILD" "$out"/assets/*.js --minify-whitespace --charset=utf8',
                      PUBLISH.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
