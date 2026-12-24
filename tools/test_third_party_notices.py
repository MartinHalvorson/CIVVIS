#!/usr/bin/env python3
"""The repository's licence and its list of other people's work stay true.

CIVVIS's own code is MIT (`LICENSE`, `Cargo.toml`); what others wrote keeps
its own licence and is listed in `THIRD_PARTY_NOTICES.md` (operator,
2026-11-27: choose a licence and reduce takedown risk). A list like that goes
stale the day a crate is added or a vendored file is swapped, and nothing
else would notice, so this holds it to what the repository actually carries:

- every crate in `Cargo.lock` is named in the notices at its locked version,
  so a new dependency or a bump is a line in the notices too;
- every file in `beta/chess/vendor/` is named there;
- Stockfish's GPL text stays beside it, and the directions to the source of
  that exact build (the Stockfish.js commit and the network) are both beside
  it and in the notices, which is what passing it on under GPL-3.0 needs;
- the README ends with the licence and trademark notice, and the home and
  download pages carry the non-affiliation line.

The README is the one file here that is edited on `main` directly, with no
pull request and so no check: 28 times between 2026-11-05 and 12-13. When
such an edit drops the notice, the fault is on `main`, and failing every
pull request that is merged with it stops the whole fleet for something none
of them did: on 2026-12-13 this test failed the required check 48 times on
about 30 branches, most of an hour twice. So a pull request is held to the
README's notice only when it changes the README or this file
(`whose_fault`); `main` is held to it on every push, and a run that lets a
pull request through says in a warning that `main` is broken.
"""

from __future__ import annotations

import contextlib
import io
import os
import pathlib
import re
import sys
import tempfile
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
NOTICES = (ROOT / "THIRD_PARTY_NOTICES.md").read_text(encoding="utf-8")
VENDOR = ROOT / "beta" / "chess" / "vendor"

STOCKFISH_COMMIT = "93c994592dcf3b4b21052ab925e9b534df9c0918"
STOCKFISH_NET = "nn-9067e33176e8.nnue"
NOT_AFFILIATED = (
    "CIVVIS is a fan project, not affiliated with or endorsed by Firaxis Games, "
    "2K or Take-Two Interactive."
)


#: What the README's last section must be headed, and must say.
README_HEADINGS = ("## Licence and trademarks", "## License and trademarks")
README_SAYS = (
    "[MIT License](LICENSE)",
    "[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)",
    NOT_AFFILIATED,
    "Sid Meier's Civilization and Civilization VI are their trademarks.",
    "You need your own copy of the game to play against it.",
)
#: What a pull request has to change for the README's notice to be its doing.
README_INPUTS = ("README.md", "tools/test_third_party_notices.py")
#: Where the policy job lists what a pull request changes, NUL-separated
#: (`collaboration-policy.yml`, "List what this pull request changes").
CHANGED_FILES = "CIVVIS_CHANGED_FILES"
#: The title of the warning a run gives when it lets a pull request through
#: a fault that is on `main`.
MAIN_IS_BROKEN = "main is broken"


def readme_notice_problem(readme: str) -> str | None:
    """What is wrong with the notice the README ends with, or None."""
    if "\n## " not in readme:
        return "has no section to end with"
    tail = readme[readme.rindex("\n## ") + 1:]
    heading = tail.splitlines()[0]
    if heading not in README_HEADINGS:
        return f"ends with `{heading}`, not with the licence and trademark notice"
    missing = [piece for piece in README_SAYS if piece not in tail]
    if missing:
        return "has a closing notice that no longer says: " + " | ".join(missing)
    return None


def pull_request_changes(*paths: str, environ=None) -> bool | None:
    """Whether the pull request under test changes one of `paths`.

    None when that is not known: no list was written (a developer's machine,
    a push to `main`) or it cannot be read. Not known is never read as "no".
    """
    environ = os.environ if environ is None else environ
    listing = environ.get(CHANGED_FILES, "")
    if not listing:
        return None
    try:
        raw = pathlib.Path(listing).read_bytes()
    except OSError:
        return None
    changed = {name for name in raw.decode("utf-8", "surrogateescape").split("\0") if name}
    return any(path in changed for path in paths)


def whose_fault(problem: str | None, changes: bool | None) -> str:
    """`nobody`, `this run` or `main`: who answers for a problem in a file
    that is edited on `main` directly.

    `main` only when it is known that the pull request under test changes
    none of the file's inputs. Everywhere else the run answers for it: on a
    push to `main`, on a developer's machine, and on a pull request that
    changes the file.
    """
    if problem is None:
        return "nobody"
    return "main" if changes is False else "this run"


def locked_crates() -> list[tuple[str, str]]:
    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    found = []
    for block in lock.split("[[package]]\n")[1:]:
        body = block.split("\n[[", 1)[0]
        # Local workspace members (civvis and crates/*) have no `source =`.
        if "\nsource = " not in body:
            continue
        name = re.search(r'^name = "([^"]+)"$', body, re.M)
        version = re.search(r'^version = "([^"]+)"$', body, re.M)
        if name and version:
            found.append((name.group(1), version.group(1)))
    return found


class Licence(unittest.TestCase):
    def test_our_own_code_is_mit(self):
        licence = (ROOT / "LICENSE").read_text(encoding="utf-8")
        self.assertTrue(licence.startswith("MIT License\n\nCopyright (c) 2026 The CIVVIS authors\n"))
        self.assertIn("Permission is hereby granted, free of charge, to any person obtaining a copy", licence)
        self.assertIn('THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND', licence)
        manifests = [ROOT / "Cargo.toml"]
        if (ROOT / "crates").is_dir():
            manifests.extend(sorted((ROOT / "crates").glob("*/Cargo.toml")))
        for manifest in manifests:
            with self.subTest(manifest=manifest.relative_to(ROOT).as_posix()):
                package = manifest.read_text(encoding="utf-8").split("\n[", 1)[0]
                self.assertIn('\nlicense = "MIT"\n', package)


class Notices(unittest.TestCase):
    def test_every_locked_crate_is_listed_at_its_version(self):
        crates = locked_crates()
        self.assertGreaterEqual(len(crates), 10, "Cargo.lock's packages were not found")
        for name, version in crates:
            with self.subTest(crate=name):
                self.assertIn(f"`{name}`", NOTICES)
                line = [text for text in NOTICES.splitlines() if f"`{name}`" in text]
                self.assertTrue(any(version in text for text in line), f"{name} {version} is not the version listed")

    def test_every_vendored_file_is_listed(self):
        for path in sorted(VENDOR.iterdir()):
            if path.name == "README.md":
                continue
            with self.subTest(file=path.name):
                self.assertIn(f"beta/chess/vendor/{path.name}", NOTICES)

    def test_stockfish_travels_with_its_licence_and_its_source(self):
        licence = (VENDOR / "stockfish.LICENSE").read_text(encoding="utf-8")
        self.assertIn("GNU GENERAL PUBLIC LICENSE", licence)
        self.assertIn("Version 3, 29 June 2007", licence)
        beside = (VENDOR / "README.md").read_text(encoding="utf-8")
        for said in (beside, NOTICES):
            self.assertIn(f"https://github.com/nmrugg/stockfish.js/tree/{STOCKFISH_COMMIT}", said)
            self.assertIn(f"https://tests.stockfishchess.org/api/nn/{STOCKFISH_NET}", said)
            self.assertIn("stockfish@18.0.8", said)
        # The build these directions name is the one the page loads.
        engine = (ROOT / "beta" / "chess" / "game.js").read_text(encoding="utf-8")
        self.assertIn("./vendor/stockfish-18-lite-single.js", engine)

    def test_the_readme_ends_with_the_licence_and_trademarks(self):
        problem = readme_notice_problem((ROOT / "README.md").read_text(encoding="utf-8"))
        fault = whose_fault(problem, pull_request_changes(*README_INPUTS))
        if fault == "main":
            # One line, where `run_tool_tests.py` and the Actions log both
            # show it: the check passes and the fault is still said.
            print(f"::warning title={MAIN_IS_BROKEN}::README.md on main {problem}. This pull "
                  "request does not change the README, so it is not held to it; main's own "
                  "run is red until a pull request that changes README.md restores the notice "
                  "(python3 tools/test_third_party_notices.py says what is missing).")
            self.skipTest("the README on main is at fault, not this pull request")
        self.assertEqual(fault, "nobody", f"README.md {problem}")

    def test_the_site_says_it_is_not_affiliated(self):
        for page in ("landing.html", "download.html"):
            with self.subTest(page=page):
                text = (ROOT / "beta" / page).read_text(encoding="utf-8")
                self.assertIn(NOT_AFFILIATED, text)
                self.assertIn("Sid Meier&#8217;s Civilization and Civilization VI are their trademarks.", text)
        download = (ROOT / "beta" / "download.html").read_text(encoding="utf-8")
        self.assertIn("MIT licence", download)
        self.assertIn("THIRD_PARTY_NOTICES.md", download)


GOOD_README = (
    "# CIVVIS\n\nWatch it play.\n\n## Play\n\nSteps.\n\n## Licence and trademarks\n\n"
    "CIVVIS's code is under the [MIT License](LICENSE); what others wrote is listed in "
    "[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).\n\n" + NOT_AFFILIATED + " "
    "Sid Meier's Civilization and Civilization VI are their trademarks. "
    "You need your own copy of the game to play against it.\n"
)


class TheReadmePinHoldsWhoeverChangedTheReadme(unittest.TestCase):
    """A fault that reached `main` in a direct edit is not every pull
    request's failure."""

    def listing(self, *names: str) -> dict:
        folder = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory()))
        path = folder / "changed-files"
        path.write_bytes("".join(name + "\0" for name in names).encode("utf-8"))
        return {CHANGED_FILES: str(path)}

    def test_a_good_notice_has_no_problem_and_each_missing_piece_is_named(self):
        self.assertIsNone(readme_notice_problem(GOOD_README))
        self.assertIsNone(readme_notice_problem(
            GOOD_README.replace("## Licence and", "## License and")))
        for piece in README_SAYS:
            with self.subTest(piece=piece):
                said = readme_notice_problem(GOOD_README.replace(piece, "…"))
                self.assertIn("no longer says", said)
                self.assertIn(piece, said)
        # Said somewhere above the notice is not said in it.
        moved = GOOD_README.replace(NOT_AFFILIATED + " ", "").replace(
            "Watch it play.", "Watch it play. " + NOT_AFFILIATED)
        self.assertIn(NOT_AFFILIATED, moved)
        self.assertIn("no longer says: " + NOT_AFFILIATED, readme_notice_problem(moved))
        # The five things it has to say, spelled here a second time on purpose:
        # shortening the list is a decision, not an edit.
        self.assertEqual(README_SAYS, (
            "[MIT License](LICENSE)",
            "[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)",
            "CIVVIS is a fan project, not affiliated with or endorsed by Firaxis Games, "
            "2K or Take-Two Interactive.",
            "Sid Meier's Civilization and Civilization VI are their trademarks.",
            "You need your own copy of the game to play against it.",
        ))
        # The edits that actually happened: the notice cut off the end, a
        # section added after it, a README with no sections left.
        cut = GOOD_README[:GOOD_README.index("## Licence")]
        self.assertIn("ends with `## Play`", readme_notice_problem(cut))
        self.assertIn("ends with `## Thanks`", readme_notice_problem(GOOD_README + "\n## Thanks\n"))
        self.assertIn("no section", readme_notice_problem("# CIVVIS\n\nOne paragraph.\n"))

    def test_what_a_pull_request_changes_is_read_from_the_jobs_list(self):
        changes = pull_request_changes
        self.assertIs(changes(*README_INPUTS, environ=self.listing("src/game.rs", "docs/a.md")), False)
        self.assertIs(changes(*README_INPUTS, environ=self.listing("src/game.rs", "README.md")), True)
        self.assertIs(changes(*README_INPUTS, environ=self.listing(README_INPUTS[1])), True)
        # A file that only looks like it: another folder's README, a longer name.
        self.assertIs(changes(*README_INPUTS, environ=self.listing(
            "docs/README.md", "README.md.orig", "beta/chess/vendor/README.md")), False)
        self.assertIs(changes(*README_INPUTS, environ=self.listing()), False)

    def test_not_knowing_is_never_read_as_no(self):
        self.assertIsNone(pull_request_changes(*README_INPUTS, environ={}))
        self.assertIsNone(pull_request_changes(*README_INPUTS, environ={CHANGED_FILES: ""}))
        self.assertIsNone(pull_request_changes(
            *README_INPUTS, environ={CHANGED_FILES: "/nonexistent/changed-files"}))

    def test_only_a_pull_request_known_to_leave_the_readme_alone_is_let_through(self):
        self.assertEqual(whose_fault(None, None), "nobody")
        self.assertEqual(whose_fault(None, False), "nobody")
        self.assertEqual(whose_fault(None, True), "nobody")
        self.assertEqual(whose_fault("ends with `## Play`", False), "main")
        self.assertEqual(whose_fault("ends with `## Play`", True), "this run",
                         "the pull request that changes the README answers for it")
        self.assertEqual(whose_fault("ends with `## Play`", None), "this run",
                         "a push to main and a developer's machine answer for it")

    def run_the_pin(self, readme: str, environ: dict):
        """The real test, on a tree whose README is `readme`."""
        folder = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory()))
        (folder / "README.md").write_text(readme, encoding="utf-8")
        case = Notices("test_the_readme_ends_with_the_licence_and_trademarks")
        said = io.StringIO()
        kept = {name: value for name, value in os.environ.items() if name != CHANGED_FILES}
        with mock.patch.object(sys.modules[__name__], "ROOT", folder), \
                mock.patch.dict(os.environ, {**kept, **environ}, clear=True), \
                contextlib.redirect_stdout(said):
            result = unittest.TestResult()
            case.run(result)
        return result, said.getvalue()

    def test_the_pin_itself_passes_skips_or_fails_by_whose_fault_it_is(self):
        cut = GOOD_README[:GOOD_README.index("## Licence")]
        elsewhere, here = self.listing("src/game.rs"), self.listing("README.md")
        for name, readme, environ, outcome in (
                ("good, anywhere", GOOD_README, {}, "passed"),
                ("good, another pull request", GOOD_README, elsewhere, "passed"),
                ("cut, a push to main", cut, {}, "failed"),
                ("cut, the pull request that cut it", cut, here, "failed"),
                ("cut, another pull request", cut, elsewhere, "skipped")):
            with self.subTest(case=name):
                result, said = self.run_the_pin(readme, environ)
                got = ("failed" if result.failures or result.errors
                       else "skipped" if result.skipped else "passed")
                self.assertEqual(got, outcome, result.failures or result.errors)
                if outcome == "skipped":
                    (line,) = said.splitlines()
                    self.assertTrue(line.startswith(f"::warning title={MAIN_IS_BROKEN}::README.md on main "))
                    self.assertIn("ends with `## Play`", line)
                else:
                    self.assertEqual(said, "", "a warning only when main is at fault")
                if outcome == "failed":
                    self.assertIn("README.md ends with `## Play`", result.failures[0][1])

    def test_the_list_is_the_one_the_policy_job_writes(self):
        workflow = (ROOT / ".github" / "workflows" / "collaboration-policy.yml").read_text(encoding="utf-8")
        self.assertIn(f'echo "{CHANGED_FILES}=$RUNNER_TEMP/changed-files" >> "$GITHUB_ENV"', workflow)
        self.assertIn("git diff --name-only -z ", workflow)
        # And only for a pull request: a push to main has no list, so main
        # answers for its own README.
        step = workflow.split("- name: List what this pull request changes", 1)[1].split("- name:", 1)[0]
        self.assertIn("if: github.event_name == 'pull_request'", step)


if __name__ == "__main__":
    unittest.main()
