#!/usr/bin/env python3
"""Regression coverage for the narrow non-Rust pull-request lane."""

from __future__ import annotations

import posixpath
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_scope


class CiScopeTests(unittest.TestCase):
    def test_docs_tools_and_top_level_markdown_use_the_fast_lane(self):
        self.assertFalse(ci_scope.requires_rust_gate([
            "docs/FIDELITY.md",
            "docs/eval_manifest.json",
            "tools/civ6_play.py",
            "tools/civ6_control/mod/CivvisControlAgent.lua",
            "GENE_HEURISTIC_RANKING.md",
        ]))

    def test_runtime_and_workflow_inputs_keep_the_full_rust_suite(self):
        for path in (
            "src/ai/advanced.rs",
            "data/units.json",
            "Cargo.toml",
            "Cargo.lock",
            "build.rs",
            ".github/workflows/tests.yml",
            "beta/shim.js",
            "beta/_worker.js",
            "beta//shim.js",
            "beta/./shim.js",
            "web/index.html",
            "new-unclassified-file.txt",
        ):
            with self.subTest(path=path):
                self.assertTrue(ci_scope.requires_rust_gate([path]))

    def test_the_published_site_uses_the_fast_lane(self):
        """A page, what fills it and its test, with the document beside it."""
        self.assertFalse(ci_scope.requires_rust_gate([
            "beta/elo.html", "beta/elo_page.py", "beta/elo_page_test.py", "beta/publish.sh",
            "beta/assets/civvis-sim.webp", "docs/ELO.md", "tools/path_steps.py"]))
        # Anything else in the same pull request decides for itself.
        self.assertTrue(ci_scope.requires_rust_gate(["beta/elo.html", "data/strategy_elo.json"]))
        self.assertTrue(ci_scope.requires_rust_gate(["beta/elo.html", "beta/shim.js"]))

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

    def test_an_experiments_own_workflow_does_not_start_the_rust_suite(self):
        self.assertFalse(ci_scope.requires_rust_gate([".github/workflows/exp-one-rust-job.yml"]))
        self.assertFalse(ci_scope.requires_rust_gate([
            ".github/workflows/exp-inner-loop.yml", "docs/VERSION_CONTROL.md", "tools/ci_gate.py"]))

    def test_nothing_else_under_github_is_excused_by_a_name(self):
        """One file name is excused. Whatever else the pull request changes
        decides for itself, and a name that only looks like it is not it."""
        self.assertTrue(ci_scope.requires_rust_gate([
            ".github/workflows/exp-inner-loop.yml", "src/ai/advanced.rs"]))
        self.assertTrue(ci_scope.requires_rust_gate([
            ".github/workflows/exp-inner-loop.yml", ".github/workflows/tests.yml"]))
        for path in (
            ".github/workflows/tests.yml",
            ".github/workflows/experiment.yml",
            ".github/workflows/exp-.yml",
            ".github/workflows/exp-a.yaml",
            ".github/workflows/exp-a.yml.rs",
            ".github/workflows/exp-a/tests.yml",
            ".github/workflows/exp-../tests.yml",
            ".github/workflows/exp-A.yml",
            ".github/workflows/exp-a.b.yml",
            ".github/workflows/exp-..yml",
            ".github/workflows/exp-a-.yml",
            ".github/workflows/exp--a.yml",
            ".github/workflows/exp-a b.yml",
            ".github/workflows/exp-a.yml\n.github/workflows/tests.yml",
            ".github/actions/exp-a.yml",
            ".github/actions/rust-gate-scope/exp-a.yml",
            ".github/exp-a.yml",
            "x/.github/workflows/exp-a.yml",
            "src/.github/workflows/exp-a.yml",
            "exp-a.yml",
        ):
            with self.subTest(path=path):
                self.assertTrue(ci_scope.requires_rust_gate([path]))

    def test_an_experiments_workflow_is_never_in_the_tree(self):
        """Why excusing one is safe: it cannot merge. `collaboration-policy`
        is required and runs this file, so a pull request that adds an
        experiment's workflow is red there until it is closed, which is what
        an experiment is for. A workflow meant to stay takes another name
        and the whole Rust suite."""
        root = Path(__file__).resolve().parent.parent
        held = sorted(path.name for path in (root / ".github" / "workflows").iterdir()
                      if path.name.startswith("exp-"))
        self.assertEqual(held, [], "an experiment's workflow is closed with its pull "
                         "request, not merged: docs/VERSION_CONTROL.md, 'An experiment on a runner'")
        guide = (root / "docs" / "VERSION_CONTROL.md").read_text(encoding="utf-8")
        self.assertIn("### An experiment on a runner", guide)
        self.assertIn("`.github/workflows/exp-<name>.yml`", guide)

    def test_empty_and_malformed_paths_fail_closed(self):
        self.assertTrue(ci_scope.requires_rust_gate([]))
        for path in ("", "/src/lib.rs", "../src/lib.rs", "tools/../src/lib.rs"):
            with self.subTest(path=path):
                self.assertTrue(ci_scope.requires_rust_gate([path]))

    def test_nul_delimited_git_paths_round_trip(self):
        self.assertEqual(
            ci_scope.read_paths(b"docs/a.md\0tools/name with spaces.py\0", nul_delimited=True),
            ["docs/a.md", "tools/name with spaces.py"],
        )

    def test_workflow_reports_both_sides_of_a_rename(self):
        """Moving a Rust file into docs must retain the deleted Rust path."""
        root = Path(__file__).resolve().parent.parent
        action = (
            root / ".github/actions/rust-gate-scope/action.yml"
        ).read_text(encoding="utf-8")
        # Against the `main` the pull request is merged with, which
        # `tools/ci_merged_base.py` names (`tools/test_ci_merged_base.py`).
        self.assertIn(
            'git diff --no-renames --name-only -z "$base..HEAD"', action
        )
        # Both jobs that ask the question ask it through that one action.
        workflow = (root / ".github/workflows/tests.yml").read_text(encoding="utf-8")
        self.assertEqual(
            workflow.count("uses: ./.github/actions/rust-gate-scope"), 2
        )
        self.assertNotIn("tools/ci_scope.py --paths0", workflow)
        self.assertTrue(
            ci_scope.requires_rust_gate(["src/lib.rs", "README.md"]),
        )


if __name__ == "__main__":
    unittest.main()
