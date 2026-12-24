#!/usr/bin/env python3
"""Regression coverage for the narrow non-Rust pull-request lane."""

from __future__ import annotations

import subprocess
import sys
import tempfile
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
            "new-unclassified-file.txt",
        ):
            with self.subTest(path=path):
                self.assertTrue(ci_scope.requires_rust_gate([path]))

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
        """Why excusing one is safe: it cannot merge. `cargo-test` is
        required and passes only when `repository-ratchets` does, which runs
        this file, so a pull request that adds an experiment's workflow is red
        there until it is closed, which is what an experiment is for. A workflow meant to stay takes another name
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

    def test_a_file_a_line_of_rust_names_is_not_let_off_on_a_push(self):
        """`--named-in-rust`, which the scope action passes on a push only."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            self.assertEqual(ci_scope.named_in_rust(["docs/a.md"], root), ["docs/a.md"],
                             "a tree with no Rust in it cannot be judged")
            for name, text in (
                ("build.rs", 'let a = "docs/built.md";\n'),
                ("src/deep/one.rs", 'include_str!("../../docs/in.md")\n    /// docs/doc-comment.md\n// docs/comment.md\n'),
                ("crates/x/src/lib.rs", 'open("tools/crate.json")\n'),
                ("tests/it.rs", 'read("tools/test.lua")\n'),
                ("tools/not_rust.py", 'open("docs/python.md")\n'),
            ):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text, encoding="utf-8")
            named = ["docs/built.md", "docs/in.md", "tools/crate.json", "tools/test.lua"]
            free = ["docs/doc-comment.md", "docs/comment.md", "docs/python.md", "docs/other.md"]
            self.assertEqual(ci_scope.named_in_rust([*free, *named], root), named)

            def answer(paths, *more):
                said = subprocess.run(
                    [sys.executable, ci_scope.__file__, "--paths0", *more], capture_output=True, check=True,
                    input="".join(path + "\0" for path in paths).encode())
                return said.stdout.decode(), said.stderr.decode()

            for path in named:
                with self.subTest(path=path):
                    self.assertEqual(answer([*free, path]), ("rust_gate=false\n", ""))
                    self.assertEqual(answer([*free, path], "--named-in-rust", folder),
                                     ("rust_gate=true\n", f"{path}: a Rust source names it\n"))
            self.assertEqual(answer(free, "--named-in-rust", folder), ("rust_gate=false\n", ""))
            self.assertEqual(answer(["src/new.rs"], "--named-in-rust", folder), ("rust_gate=true\n", ""))

    def test_the_files_known_to_be_read_are_found_in_this_tree(self):
        root = Path(__file__).resolve().parent.parent
        read = ["docs/gene_ledger.json", "tools/civ6_control/mod/CivvisControlAgent.lua"]
        self.assertEqual(ci_scope.named_in_rust([*read, "docs/no-such-file.md"], root), read)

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
        # The five jobs that ask the question ask it through that one action.
        workflow = (root / ".github/workflows/tests.yml").read_text(encoding="utf-8")
        self.assertEqual(
            workflow.count("uses: ./.github/actions/rust-gate-scope"), 5
        )
        self.assertNotIn("tools/ci_scope.py --paths0", workflow)
        self.assertTrue(
            ci_scope.requires_rust_gate(["src/lib.rs", "README.md"]),
        )


if __name__ == "__main__":
    unittest.main()
