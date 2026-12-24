#!/usr/bin/env python3
"""A slow test is skipped only when it is known that its subject is unchanged.

`changed_paths.py` lets a test that plays a page in a browser stand down on
a pull request that changes nothing the page is made of. Held here: it says
"untouched" only on evidence, the gate hands it that evidence the right way,
and the one test that uses it names everything it runs on.

    python3 beta/changed_paths_test.py
"""

from __future__ import annotations

import os
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest

BETA = pathlib.Path(__file__).resolve().parent
REPO = BETA.parent
sys.path.insert(0, str(BETA))

import changed_paths  # noqa: E402
from changed_paths import changed, touches, untouched  # noqa: E402

WORKFLOW = (REPO / ".github/workflows/tests.yml").read_text(encoding="utf-8")
#: What `published-build` runs, and `cargo-test` on a pull request without Rust.
CHECKS = (REPO / ".github/actions/site-checks/action.yml").read_text(encoding="utf-8")
CHESS = (BETA / "wizard_chess_test.py").read_text(encoding="utf-8")


class NothingIsSkippedOnAGuess(unittest.TestCase):
    def listed(self, *paths):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        file = pathlib.Path(folder.name) / "changed-paths"
        file.write_text("".join(f"{path}\n" for path in paths), encoding="utf-8")
        return {changed_paths.ENV: str(file)}

    def test_with_nothing_said_everything_runs(self):
        for environ in ({}, {changed_paths.ENV: ""}, {changed_paths.ENV: "  "}):
            with self.subTest(environ=environ):
                self.assertIsNone(changed(environ))
                self.assertFalse(untouched("beta/chess/", environ=environ))

    def test_a_list_that_cannot_be_read_is_nothing_said(self):
        with tempfile.TemporaryDirectory() as folder:
            missing = {changed_paths.ENV: str(pathlib.Path(folder) / "gone")}
            self.assertIsNone(changed(missing))
            self.assertFalse(untouched("beta/chess/", environ=missing))
            # A directory where the file should be, and bytes that are not text.
            self.assertFalse(untouched("beta/chess/", environ={changed_paths.ENV: folder}))
            binary = pathlib.Path(folder) / "binary"
            binary.write_bytes(b"\xff\xfe\x00beta/other\n")
            self.assertFalse(untouched("beta/chess/", environ={changed_paths.ENV: str(binary)}))

    def test_a_change_elsewhere_leaves_it_untouched(self):
        environ = self.listed("src/game.rs", "docs/a.md", "beta/chessboard.html", "beta/chess.html.bak")
        self.assertEqual(changed(environ), ["src/game.rs", "docs/a.md", "beta/chessboard.html", "beta/chess.html.bak"])
        self.assertTrue(untouched("beta/chess.html", "beta/chess/", environ=environ))

    def test_a_change_to_a_file_or_under_a_folder_touches_it(self):
        for path in ("beta/chess.html", "beta/chess/game.js", "beta/chess/vendor/three.module.min.js"):
            with self.subTest(path=path):
                self.assertFalse(untouched("beta/chess.html", "beta/chess/", environ=self.listed("docs/a.md", path)))

    def test_a_folder_is_named_with_its_slash(self):
        # Without it the name is one file, and no file has a folder's name.
        self.assertFalse(touches("beta/chess/game.js", ("beta/chess",)))
        self.assertTrue(touches("beta/chess/game.js", ("beta/chess/",)))
        # And a name is never a prefix of its neighbours.
        self.assertFalse(touches("beta/chess.html.bak", ("beta/chess.html",)))
        self.assertFalse(touches("beta/chessboard/a.js", ("beta/chess/",)))

    def test_a_push_is_known_only_to_a_test_that_asks_about_pushes(self):
        pushed = {changed_paths.ON_A_PUSH: self.listed("docs/a.md")[changed_paths.ENV]}
        self.assertIsNone(changed(pushed))
        self.assertFalse(untouched("beta/chess/", environ=pushed))
        self.assertTrue(untouched("beta/chess/", on_a_push_too=True, environ=pushed))
        self.assertFalse(untouched("docs/a.md", on_a_push_too=True, environ=pushed))
        # Nothing said, on a push as anywhere, is nothing known.
        self.assertFalse(untouched("beta/chess/", on_a_push_too=True, environ={}))
        # A pull request's list is read first, whatever the other says.
        both = {**pushed, **self.listed("beta/chess/game.js")}
        self.assertFalse(untouched("beta/chess/", on_a_push_too=True, environ=both))

    def test_only_the_two_played_pages_ask_about_pushes(self):
        asking = sorted(path.name for path in BETA.glob("*.py")
                        if "on_a_push_too=True" in path.read_text(encoding="utf-8")
                        and not path.name.startswith("changed_paths"))
        self.assertEqual(asking, ["debugger_test.py", "wizard_chess_test.py"])

    def test_an_empty_list_is_a_known_answer(self):
        self.assertEqual(changed(self.listed()), [])
        self.assertTrue(untouched("beta/chess/", environ=self.listed()))

    def test_a_test_must_name_what_it_runs_on(self):
        with self.assertRaises(ValueError):
            untouched(environ=self.listed("docs/a.md"))

    def test_the_real_environment_is_read_when_none_is_given(self):
        before = os.environ.get(changed_paths.ENV)
        try:
            os.environ.update(self.listed("docs/a.md"))
            self.assertTrue(untouched("beta/chess/"))
            os.environ.update(self.listed("beta/chess/rules.js"))
            self.assertFalse(untouched("beta/chess/"))
        finally:
            if before is None:
                os.environ.pop(changed_paths.ENV, None)
            else:
                os.environ[changed_paths.ENV] = before


def step(name: str) -> str:
    """One step of the site's checks, from its name to the next step."""
    return CHECKS.split(f"    - name: {name}\n", 1)[1].split("\n    - ", 1)[0]


def script(name: str) -> str:
    body = step(name).split("      run: |\n", 1)[1]
    lines = []
    for line in body.splitlines():
        if line.strip() and not line.startswith("        "):
            break
        lines.append(line[8:])
    return "\n".join(lines)


class TheGateSaysWhatAPushChanges(unittest.TestCase):
    NAME = "Note what this push changes"

    def test_one_push_in_sixteen_has_no_list(self):
        noted = step(self.NAME)
        self.assertIn("      if: github.event_name != 'pull_request' && !endsWith(github.sha, '0')\n", noted)
        self.assertIn("GH_TOKEN: ${{ github.token }}", noted)
        self.assertEqual((WORKFLOW + CHECKS).count(f'"{changed_paths.ON_A_PUSH}='), 1)
        self.assertLess(CHECKS.index(f"- name: {self.NAME}\n"), CHECKS.index("- name: The publish pipeline's own tests\n"))

    def test_the_steps_own_commands_write_the_list(self):
        """Played in a clone one commit deep, as the job checks out."""
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)

            def git(cwd, *args):
                return subprocess.run(["git", *args], cwd=cwd, check=True, text=True, capture_output=True).stdout.strip()

            full = root / "full"
            full.mkdir()
            git(full, "init", "-b", "main")
            git(full, "config", "user.name", "Fixture")
            git(full, "config", "user.email", "fixture@example.invalid")
            commits = []
            for name in ("before.md", "first.md", "second.md"):
                (full / name).write_text("x\n")
                git(full, "add", "--all")
                git(full, "commit", "-m", name)
                commits.append(git(full, "rev-parse", "HEAD"))
            git(root, "clone", "--bare", str(full), str(root / "remote.git"))
            git(root, "clone", "--depth=1", "--no-tags", (root / "remote.git").as_uri(), str(root / "limited"))
            env_file = root / "github-env"
            # What GitHub would name as the last commit whose gate passed. It
            # can be some merges back, and all of them are on the list.
            (root / "limited/tools").mkdir()
            for green, listed in ((commits[0], ["first.md", "second.md"]), (commits[1], ["second.md"]),
                                  ("", None), ("1" * 40, None)):
                with self.subTest(green=green):
                    (root / "limited/tools/ci_last_green_main.py").write_text(f"print({green!r})\n" if green else "")
                    env_file.write_text("")
                    ran = subprocess.run(
                        ["bash", "-e", "-c", script(self.NAME)], cwd=root / "limited", text=True, capture_output=True,
                        env=dict(os.environ, RUNNER_TEMP=str(root), GITHUB_ENV=str(env_file)))
                    self.assertEqual(ran.returncode, 0, ran.stderr)
                    said = dict(line.split("=", 1) for line in env_file.read_text().splitlines())
                    self.assertEqual(changed(said, changed_paths.ON_A_PUSH), listed)
                    self.assertIsNone(changed(said))


class TheGateSaysWhatThePullRequestChanges(unittest.TestCase):
    NAME = "Note what this pull request changes"

    def test_a_push_never_gets_the_list_of_a_pull_request(self):
        """Tests that promise `main` answers on every push read this name."""
        noted = step(self.NAME)
        self.assertIn("      if: github.event_name == 'pull_request'\n", noted)
        self.assertEqual((WORKFLOW + CHECKS).count(changed_paths.ENV), 1)
        self.assertIn(f'echo "{changed_paths.ENV}=$RUNNER_TEMP/changed-paths" >> "$GITHUB_ENV"', noted)

    def test_it_is_written_before_the_tests_that_read_it(self):
        self.assertLess(CHECKS.index(f"- name: {self.NAME}\n"),
                        CHECKS.index("- name: The publish pipeline's own tests\n"))

    def test_the_comparison_is_with_the_main_it_is_merged_with(self):
        """Not the event's base, which goes stale (`tools/ci_merged_base.py`):
        against that one, other pull requests' files would be on the list."""
        noted = step(self.NAME)
        self.assertIn("BASE_SHA: ${{ inputs.base-sha }}", noted)
        self.assertIn("HEAD_SHA: ${{ inputs.head-sha }}", noted)
        for commit in ("base-sha: ${{ github.event.pull_request.base.sha }}", "head-sha: ${{ github.event.pull_request.head.sha }}"):
            self.assertEqual(len(re.findall(r"uses: \./\.github/actions/site-checks\n        with:\n(?:          .*\n)*?          " + re.escape(commit), WORKFLOW)), 2)
        said = script(self.NAME)
        self.assertIn('base="$(python3 tools/ci_merged_base.py', said)
        self.assertIn('git fetch --no-tags --depth=1 origin "$base"', said)
        # Both sides of a rename: a file moved out of a page's folder is a
        # change to that page.
        self.assertIn('git diff --no-renames --name-only "$base" HEAD > "$RUNNER_TEMP/changed-paths"', said)

    def test_the_steps_own_commands_write_the_list(self):
        """Played in a clone one commit deep, as the job checks out."""
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)

            def git(cwd, *args):
                return subprocess.run(["git", *args], cwd=cwd, check=True, text=True, capture_output=True).stdout.strip()

            full = root / "full"
            full.mkdir()
            git(full, "init", "-b", "main")
            git(full, "config", "user.name", "Fixture")
            git(full, "config", "user.email", "fixture@example.invalid")
            (full / "beta" / "chess").mkdir(parents=True)
            (full / "tools").mkdir()
            (full / "tools" / "ci_merged_base.py").write_text(
                (REPO / "tools" / "ci_merged_base.py").read_text(encoding="utf-8"), encoding="utf-8")
            (full / "beta" / "chess" / "game.js").write_text("old\n")
            (full / "docs.md").write_text("old\n")
            git(full, "add", "--all")
            git(full, "commit", "-m", "old main")
            old_main = git(full, "rev-parse", "HEAD")
            # Somebody else changes the page on main after the event's base.
            (full / "beta" / "chess" / "game.js").write_text("somebody else's\n")
            git(full, "commit", "-am", "newer main")
            new_main = git(full, "rev-parse", "HEAD")
            git(full, "checkout", "-b", "feature", old_main)
            (full / "docs.md").write_text("this pull request\n")
            git(full, "commit", "-am", "the pull request")
            head = git(full, "rev-parse", "HEAD")
            git(full, "checkout", "--detach", new_main)
            git(full, "merge", "--no-ff", head, "-m", "merge")
            merge = git(full, "rev-parse", "HEAD")
            remote = root / "remote.git"
            git(root, "clone", "--bare", str(full), str(remote))
            git(remote, "update-ref", "refs/heads/checked-out", merge)
            limited = root / "limited"
            git(root, "clone", "--depth=1", "--no-tags", "--branch", "checked-out", remote.as_uri(), str(limited))

            temp, env_file = root / "temp", root / "github-env"
            temp.mkdir()
            env_file.write_text("")
            ran = subprocess.run(
                ["bash", "-e", "-c", script(self.NAME)], cwd=limited, text=True, capture_output=True,
                env=dict(os.environ, BASE_SHA=old_main, HEAD_SHA=head, RUNNER_TEMP=str(temp), GITHUB_ENV=str(env_file)))
            self.assertEqual(ran.returncode, 0, ran.stderr)
            self.assertEqual(env_file.read_text().strip(), f"{changed_paths.ENV}={temp}/changed-paths")
            # Its own file, and not the page somebody else changed on main.
            environ = {changed_paths.ENV: str(temp / "changed-paths")}
            self.assertEqual(changed(environ), ["docs.md"])
            self.assertTrue(untouched("beta/chess/", environ=environ))

            # A lookup that fails stops the step: no list, so everything runs.
            (limited / "tools" / "ci_merged_base.py").unlink()
            env_file.write_text("")
            ran = subprocess.run(
                ["bash", "-e", "-c", script(self.NAME)], cwd=limited, text=True, capture_output=True,
                env=dict(os.environ, BASE_SHA=old_main, HEAD_SHA=head, RUNNER_TEMP=str(temp), GITHUB_ENV=str(env_file)))
            self.assertNotEqual(ran.returncode, 0)
            self.assertEqual(env_file.read_text(), "")


class ThePlayedGameNamesEverythingItRunsOn(unittest.TestCase):
    def inputs(self):
        declared = re.search(r"(?ms)^INPUTS = \((.*?)^\)", CHESS).group(1)
        return tuple(re.findall(r'"([^"]+)"', declared))

    def test_the_page_its_parts_its_test_and_what_the_test_stands_on(self):
        inputs = self.inputs()
        for path in ("beta/chess.html", "beta/chess/game.js", "beta/chess/rules.js", "beta/headless.py",
                     "beta/chess/vendor/stockfish-18-lite-single.wasm", "beta/wizard_chess_test.py",
                     "beta/changed_paths.py", ".github/workflows/tests.yml"):
            with self.subTest(path=path):
                self.assertTrue(touches(path, inputs))
        # Every named input is there: a renamed file would otherwise leave a
        # name that nothing can ever match.
        for one in inputs:
            with self.subTest(named=one):
                self.assertTrue((REPO / one).is_dir() if one.endswith("/") else (REPO / one).is_file())

    def test_every_module_of_ours_the_test_imports_is_an_input(self):
        inputs = self.inputs()
        seen, waiting = set(), ["wizard_chess_test"]
        while waiting:
            name = waiting.pop()
            file = BETA / f"{name}.py"
            if name in seen or not file.is_file():
                continue
            seen.add(name)
            self.assertTrue(touches(f"beta/{name}.py", inputs), f"beta/{name}.py is imported and is not an input")
            waiting += re.findall(r"(?m)^\s*(?:from|import) ([A-Za-z_]\w*)", file.read_text(encoding="utf-8"))
        self.assertGreaterEqual(seen, {"wizard_chess_test", "headless", "changed_paths"})

    def test_the_page_loads_nothing_from_outside_its_inputs(self):
        """What makes the skip sound: the page is its own folder and file.

        `wizard_chess_test.Page` holds the same of the scripts by name; this
        reads every address the page and its parts load from.
        """
        inputs = self.inputs()
        page = (BETA / "chess.html").read_text(encoding="utf-8")
        loaded = re.findall(r'<(?:script|img|audio|video|source|iframe)[^>]*\ssrc="([^"]*)"', page)
        loaded += re.findall(r'<link[^>]*rel="(?:stylesheet|modulepreload|preload)"[^>]*href="([^"]*)"', page)
        for part in sorted((BETA / "chess").glob("*.js")):
            text = part.read_text(encoding="utf-8")
            for found in re.findall(r'(?:from|import)\s*\(?\s*"(\.[^"]+)"', text) + re.findall(r'new URL\("([^"]+)", import\.meta\.url\)', text):
                loaded.append(f"chess/{found.removeprefix('./')}")
        self.assertIn("chess/game.js", loaded)
        for address in loaded:
            with self.subTest(address=address):
                self.assertNotRegex(address, r"^(?:[a-z]+:)?//")
                where = (BETA / address).resolve().relative_to(REPO).as_posix()
                self.assertTrue(touches(where, inputs), f"the page loads {where}, which is not an input")

    def test_only_the_played_half_stands_down(self):
        """What the page ships, that publish leaves it alone, and the rules
        are read on every change: they take a second between them, and other
        files can break the first two."""
        for always in ("Page", "Rules"):
            body = CHESS.split(f"\nclass {always}(unittest.TestCase):\n", 1)[1].split("\nclass ", 1)[0]
            self.assertNotIn("untouched", body, always)
            self.assertNotIn("UNCHANGED", body, always)
        self.assertEqual(CHESS.count("if untouched(*INPUTS, on_a_push_too=True):"), 1)
        played = CHESS.split("\nclass Played(unittest.TestCase):\n", 1)[1]
        # Before the server and the browser are started, not after, and as a
        # skip the run reports rather than a silent pass.
        set_up = played.split("def setUpClass(cls):\n", 1)[1]
        self.assertLess(set_up.index("if untouched(*INPUTS, on_a_push_too=True):"), set_up.index("socketserver.TCPServer"))
        self.assertIn("if untouched(*INPUTS, on_a_push_too=True):\n            raise unittest.SkipTest(UNCHANGED)\n", set_up)

    def test_the_file_run_as_the_gate_runs_it_skips_and_plays_by_the_list(self):
        """The script itself, with the list the gate would hand it."""
        with tempfile.TemporaryDirectory() as folder:
            listed = pathlib.Path(folder) / "changed-paths"
            listed.write_text("docs/a.md\nsrc/game.rs\n", encoding="utf-8")
            ran = subprocess.run(
                [sys.executable, str(BETA / "wizard_chess_test.py"), "-v"], text=True, capture_output=True, timeout=120,
                env=dict(os.environ, **{changed_paths.ENV: str(listed)}))
            self.assertEqual(ran.returncode, 0, ran.stderr[-2000:])
            self.assertRegex(ran.stderr, r"setUpClass \(__main__\.Played\) \.\.\. skipped 'this change touches nothing")
            # The page and the rules were still read (the rules need node).
            self.assertRegex(ran.stderr, r"Page\.test_it_is_set_aside_and_publish_leaves_it_here\) \.\.\. ok")
            self.assertRegex(ran.stderr, r"Rules\.test_the_rules_and_the_commands_hold\) \.\.\. (ok|skipped 'no node)")
            self.assertRegex(ran.stderr, r"OK \(skipped=[12]\)")


if __name__ == "__main__":
    unittest.main()
