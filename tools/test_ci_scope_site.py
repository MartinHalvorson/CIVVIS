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
        # The records only the charts are drawn from, and the rules beside them.
        self.assertFalse(ci_scope.requires_rust_gate([
            "beta/tournaments.html", "data/tournaments.json", "data/chronology.json",
            "data/performance/path_steps.json", "data/research/policy_tech.json",
            "data/interpretability/self_play_plans.json"]))
        for rules in ("data/units.json", "data/research.json", "data/performance", "data/research/../units.json",
                      "data/research/build.rs", "data/tournaments.json/x.rs", "data/new.json"):
            with self.subTest(path=rules):
                self.assertTrue(ci_scope.requires_rust_gate(["beta/elo.html", rules]))
        for read_by_rust in ("beta/shim.js", "beta/_worker.js", "beta//shim.js", "beta/./shim.js"):
            with self.subTest(path=read_by_rust):
                self.assertTrue(ci_scope.requires_rust_gate(["beta/elo.html", read_by_rust]))

    def test_the_files_of_the_site_that_rust_reads_are_the_ones_listed(self):
        """Every string of every Rust source that is a file of `beta/`, from
        the source's own folder (`include_str!`) or from the root. One that
        is not listed could be changed with no test that reads it run."""
        root = Path(__file__).resolve().parent.parent
        sources = [root / "build.rs"] + [
            source for folder in ("src", "crates", "tests", "benches", "examples")
            if (root / folder).is_dir()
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

    def test_no_rust_source_names_a_record_of_the_charts(self):
        """By its path, by its file's name, or by the bare name `build.rs`
        and the engine's loaders put `data/` and `.json` round."""
        root = Path(__file__).resolve().parent.parent
        records = sorted(ci_scope.SITE_DATA_FILES) + [
            path.relative_to(root).as_posix() for folder in ci_scope.SITE_DATA for path in sorted((root / folder).rglob("*"))
            if path.is_file()]
        self.assertGreater(len(records), 10)
        for record in records:
            self.assertTrue((root / record).is_file(), record)
            self.assertTrue(ci_scope.is_fast_path(record), record)
        told = {name for record in records for name in (Path(record).name, record[len("data/"):-len(".json")])}
        told |= {folder.rstrip("/") for folder in ci_scope.SITE_DATA}
        named = re.compile(rb'"[^"\\\n]*(?:' + b"|".join(re.escape(name.encode()) for name in sorted(told) if "/" in name or "." in name) + rb')[^"\\\n]*"')
        embedded: set[bytes] = set()
        for source in [
            root / "build.rs",
            *sorted((root / "src").rglob("*.rs")),
            *(sorted((root / "crates").rglob("*.rs")) if (root / "crates").is_dir() else []),
            *sorted((root / "tests").rglob("*.rs")),
        ]:
            text = source.read_bytes()
            self.assertIsNone(named.search(text), source.relative_to(root))
            if source.name == "build.rs":
                embedded |= set(re.findall(rb'^    "([a-z_]+)",$', text, re.M))
        self.assertGreater(len(embedded), 25)
        self.assertFalse(embedded & {name.encode() for name in told})

    def test_the_sites_tests_run_whatever_lane_a_pull_request_takes(self):
        """What makes the lane safe for a page: whatever this script answers,
        one job tests the pages. `published-build` does where Rust is needed
        and on every push, `cargo-test` where it is not
        (`tools/test_ci_gate.py` holds the two conditions to each other), and
        nothing in the checks themselves asks."""
        root = Path(__file__).resolve().parent.parent
        workflow = (root / ".github/workflows/tests.yml").read_text(encoding="utf-8")
        job = workflow.split("\n  published-build:\n", 1)[1].split("\n  control-mod:\n", 1)[0]
        self.assertIn("uses: ./.github/actions/site-checks\n", job)
        checks = (root / ".github/actions/site-checks/action.yml").read_text(encoding="utf-8")
        [tests] = [step for step in checks.split("\n    - ") if "run: python3 beta/run_tests.py " in step]
        said = "\n".join(line.partition("#")[0] for line in tests.splitlines())
        self.assertNotIn("rust_gate", said)
        self.assertNotIn(" if:", said)
        self.assertNotIn("rust_gate", checks)
        self.assertNotIn("continue-on-error", job + checks)


if __name__ == "__main__":
    unittest.main()
