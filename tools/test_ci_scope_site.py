#!/usr/bin/env python3
"""The published site in the fast lane of `tools/ci_scope.py`: what of
`beta/` skips the Rust suite, what of it does not, and why that is safe."""

from __future__ import annotations

import posixpath
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_scope  # noqa: E402


class TheSiteInTheFastLane(unittest.TestCase):
    def test_the_published_site_uses_the_fast_lane(self):
        """A page, what fills it and its test, with the document beside it."""
        self.assertFalse(ci_scope.requires_rust_gate([
            "beta/elo.html", "beta/elo_page.py", "beta/elo_page_test.py", "beta/publish.sh",
            "beta/assets/civvis-sim.webp", "docs/ELO.md", "tools/path_steps.py"]))
        # Anything else in the same pull request decides for itself.
        self.assertTrue(ci_scope.requires_rust_gate(["beta/elo.html", "data/strategy_elo.json"]))
        for read_by_rust in ("beta/shim.js", "beta/_worker.js", "beta//shim.js", "beta/./shim.js"):
            with self.subTest(path=read_by_rust):
                self.assertTrue(ci_scope.requires_rust_gate(["beta/elo.html", read_by_rust]))

    def test_the_files_of_the_site_that_rust_reads_are_the_ones_listed(self):
        """Every string of every Rust source that is a file of `beta/`, from
        the source's own folder (`include_str!`) or from the root. One that
        is not listed could be changed with no test that reads it run."""
        root = Path(__file__).resolve().parent.parent
        sources = [root / "build.rs"] + [
            source for folder in ("src", "tests", "benches", "examples")
            for source in sorted((root / folder).rglob("*.rs"))]
        found: dict[str, set[str]] = {}
        for source in sources:
            if not source.is_file():
                continue
            text, here = source.read_bytes(), source.parent.relative_to(root).as_posix()
            if b"beta" not in text:
                continue
            for quoted in set(re.findall(rb'"([^"\\\n]*beta[^"\\\n]*)"', text)):
                name = quoted.decode("utf-8", "replace")
                for spelled in {name.lstrip("/"), posixpath.normpath(posixpath.join(here, name))}:
                    if spelled.rstrip("/") == "beta":
                        self.fail(f"{source.relative_to(root)} names the whole of beta/: say which file, so it can be listed")
                    if spelled.startswith("beta/") and len(spelled) < 200 and (root / spelled).exists():
                        found.setdefault(spelled, set()).add(source.relative_to(root).as_posix())
        self.assertGreater(len(sources), 1000)
        self.assertEqual(
            sorted(found), sorted(ci_scope.SITE_FILES_RUST_READS),
            "what a page says is held by beta/site_pages_test.py; a file Rust must read "
            f"is listed in SITE_FILES_RUST_READS in tools/ci_scope.py ({found})")

    def test_the_sites_tests_run_whatever_lane_a_pull_request_takes(self):
        """What makes the lane safe for a page: the job that tests the pages
        does not ask this script anything."""
        root = Path(__file__).resolve().parent.parent
        workflow = (root / ".github/workflows/tests.yml").read_text(encoding="utf-8")
        job = workflow.split("\n  published-build:\n", 1)[1].split("\n  control-mod:\n", 1)[0]
        self.assertIn("run: python3 beta/run_tests.py\n", job)
        self.assertNotIn("rust_gate", "\n".join(line.partition("#")[0] for line in job.splitlines()))


if __name__ == "__main__":
    unittest.main()
