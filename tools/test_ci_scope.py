#!/usr/bin/env python3
"""Regression coverage for the narrow non-Rust pull-request lane."""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_scope
import test_ci_checkouts

REPO = Path(__file__).resolve().parent.parent

#: What is between two double quotes on one line of Rust.
QUOTED = re.compile(rb'"([^"\\\n]+)"')


def rust_sources(root: Path) -> list[Path]:
    """Every Rust file cargo can build something from: the library and the
    binaries, the integration tests, and the build script."""
    found = [root / "build.rs"] if (root / "build.rs").is_file() else []
    for folder in ci_scope.RUST_FOLDERS:
        found += sorted((root / folder).rglob("*.rs"))
    return found


def tracked_files(root: Path) -> frozenset[str]:
    """Every file git tracks, on disk or not. A sparse checkout leaves
    `docs/eval` out, and there the disk alone says Rust stopped reading it."""
    listed = subprocess.run(["git", "-C", str(root), "ls-files", "-z"], capture_output=True, check=False)
    return frozenset(name for name in listed.stdout.decode("utf-8", "replace").split("\0") if name)


def read_by_rust(root: Path, tracked: frozenset[str] = frozenset()) -> dict[str, list[str]]:
    """The files the fast lane would pass for their folder that a Rust source
    names, each with the sources that name it.

    A source names a file when a string in it is that file's path: from the
    directory the source is in, which is how `include_str!` and
    `include_bytes!` name one, or from the root (with or without a leading
    `/`), which is how a test that opens a file names it. A path put
    together piece by piece (`root.join("tools").join(name)`) is not seen.
    A file counts when it is on disk or in `tracked`."""
    found: dict[str, list[str]] = {}
    for source in rust_sources(root):
        here = source.parent.relative_to(root).as_posix()
        name = source.relative_to(root).as_posix()
        for quoted in sorted(set(QUOTED.findall(source.read_bytes()))):
            text = quoted.decode("utf-8", "replace")
            if len(text) > 300 or "\0" in text:
                continue
            for spelled in {text.lstrip("/"), os.path.normpath(os.path.join(here, text)).replace(os.sep, "/")}:
                try:
                    there = ci_scope.fast_by_its_folder(spelled) and (
                        spelled in tracked or (root / spelled).is_file())
                except (OSError, ValueError):
                    there = False
                if there and name not in found.setdefault(spelled, []):
                    found[spelled].append(name)
    return found


class CiScopeTests(unittest.TestCase):
    def test_docs_tools_and_top_level_markdown_use_the_fast_lane(self):
        self.assertFalse(ci_scope.requires_rust_gate([
            "docs/FIDELITY.md",
            "docs/eval_manifest.json",
            "tools/civ6_play.py",
            "tools/civ6_control/mod/CivvisControlAgent_test.lua",
            "ROADMAP.md",
        ]))

    def test_a_file_rust_reads_runs_the_rust_suite_whatever_folder_it_is_in(self):
        """The engine is built with `tools/civ6_control/vocab.json` and
        `docs/gene_ledger.json`, and a test of `civvis_orders` reads the
        control mod's Lua. A change to one of those alone took the fast
        lane: nothing built the engine with it before it merged."""
        for path in ("tools/civ6_control/vocab.json", "docs/gene_ledger.json", "GENE_HEURISTIC_RANKING.md",
                     "tools/civ6_control/mod/CivvisControlAgent.lua", "docs/SIM_DEBUGGER.md"):
            with self.subTest(path=path):
                self.assertTrue(ci_scope.fast_by_its_folder(path))
                self.assertTrue(ci_scope.requires_rust_gate([path]))
                self.assertTrue(ci_scope.requires_rust_gate(["docs/FIDELITY.md", path, "tools/civ6_play.py"]))
        # However it is spelled; and its neighbours are as fast as they were.
        self.assertTrue(ci_scope.requires_rust_gate(["docs//gene_ledger.json"]))
        self.assertTrue(ci_scope.requires_rust_gate(["docs/./gene_ledger.json"]))
        self.assertTrue(ci_scope.requires_rust_gate(["tools\\civ6_control\\vocab.json"]))
        self.assertFalse(ci_scope.requires_rust_gate(["docs/gene_ledger.md", "tools/civ6_control/vocab.py"]))
        for path in ci_scope.READ_BY_RUST:
            with self.subTest(path=path):
                self.assertTrue(ci_scope.fast_by_its_folder(path), "it needed no line: its folder is not fast")
                self.assertFalse(ci_scope.is_fast_path(path))

    def test_the_list_of_what_rust_reads_is_what_rust_reads(self):
        """`READ_BY_RUST` against the tree: every Rust source, read for the
        fast-lane files it names."""
        found = read_by_rust(REPO, tracked_files(REPO))
        # Printed by name and never opened, so nothing Rust does depends on it.
        for path in test_ci_checkouts.CITED:
            found.pop(path, None)
        new = sorted(set(found) - ci_scope.READ_BY_RUST)
        gone = sorted(ci_scope.READ_BY_RUST - set(found))
        said = []
        if new:
            said.append("A Rust source reads a file that a pull request could change without the Rust suite running. "
                        "Add to READ_BY_RUST in tools/ci_scope.py:\n"
                        + "\n".join(f'    "{path}",   # read by {", ".join(found[path])}' for path in new))
        if gone:
            said.append("No Rust source reads these any more (or they are gone). Take them out of READ_BY_RUST in "
                        "tools/ci_scope.py:\n" + "\n".join(f'    "{path}",' for path in gone))
        self.assertFalse(said, "\n" + "\n".join(said))
        self.assertEqual(list(ci_scope.READ_BY_RUST and sorted(ci_scope.READ_BY_RUST)), sorted(found))

    def test_what_reads_a_file_is_found_however_it_is_named(self):
        with tempfile.TemporaryDirectory() as where:
            root = Path(where)
            for name, data in {
                "docs/a.md": "", "docs/b.json": "", "docs/c.md": "", "docs/d.md": "", "docs/unread.md": "",
                "tools/e.lua": "", "tools/sub/f.json": "", "TOP.md": "", "web/app.js": "", "data/units.json": "",
                ".github/workflows/release.yml": "",
                "tests/asset.rs": 'const Y: &str = include_str!("../.github/workflows/release.yml");\n',
                "build.rs": 'fn main() { println!("cargo:rerun-if-changed=docs/d.md"); let _ = "docs/d.md"; }\n',
                "src/lib.rs": 'const A: &str = include_str!("../docs/a.md");\nconst T: &str = include_str!("../TOP.md");\n'
                              'const W: &str = include_str!("../web/app.js");\n',
                "src/deep/inner/tests.rs": 'const B: &[u8] = include_bytes!(\n    "../../../docs/b.json"\n);\n'
                                           '// docs/unread.md in a comment, and in a longer string: "see docs/unread.md"\n',
                "src/bin/tool.rs": 'fn f() { std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/e.lua")); }\n',
                "tests/integration/one.rs": 'fn g() { std::fs::read("tools/sub/f.json"); let _ = ("docs", "tools/sub", "f.json"); }\n',
                "docs/example.rs": 'const C: &str = include_str!("c.md");\n',
                "src/names_what_is_not_there.rs": 'const N: &str = "docs/never_written.md"; const U: &str = "data/units.json";\n',
            }.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(data, encoding="utf-8")
            self.assertEqual(read_by_rust(root), {
                ".github/workflows/release.yml": ["tests/asset.rs"],
                "TOP.md": ["src/lib.rs"], "docs/a.md": ["src/lib.rs"], "docs/b.json": ["src/deep/inner/tests.rs"],
                "docs/d.md": ["build.rs"], "tools/e.lua": ["src/bin/tool.rs"],
                "tools/sub/f.json": ["tests/integration/one.rs"]})
            # A comment that quotes a path whole is taken for a string, which errs toward the Rust suite.
            (root / "src/comment.rs").write_text('// see "docs/unread.md"\n', encoding="utf-8")
            self.assertEqual(read_by_rust(root)["docs/unread.md"], ["src/comment.rs"])
            # A file a sparse checkout left out is still read.
            (root / "docs/a.md").unlink()
            self.assertNotIn("docs/a.md", read_by_rust(root))
            self.assertEqual(read_by_rust(root, frozenset({"docs/a.md"}))["docs/a.md"], ["src/lib.rs"])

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

    def test_only_the_named_release_and_queue_workflows_take_the_fast_lane(self):
        folder = REPO / ".github/workflows"
        fast = {
            "hotseat-bundle.yml", "release.yml", "release-auto-daily.yml",
            "to-test-auto-30.yml", "to-prod-auto-6h.yml", "to-prod-manual-only.yml",
            "pr-triage-timer.yml",
        }
        # Exercise the whole directory, including the merge gate itself.
        actual = {p.name for p in folder.iterdir() if ci_scope.is_fast_path(p.relative_to(REPO).as_posix())}
        self.assertEqual(actual, fast)
        for name in fast:
            path = ".github/workflows/" + name
            with self.subTest(path=path):
                self.assertFalse(ci_scope.requires_rust_gate([path, "tools/test_ci_checkouts.py"]))
                for other in ("src/lib.rs", "Cargo.lock", "tools/civ6_control/vocab.json",
                              ".github/actions/rust-gate-scope/action.yml", ".github/workflows/tests.yml",
                              path + ".bak", path + "\n" + path, path.replace("/", "\\"),
                              path.replace("/workflows/", "/workflows/other/../")):
                    self.assertTrue(ci_scope.requires_rust_gate([path, other]), other)

    def test_an_experiments_own_workflow_does_not_start_the_rust_suite(self):
        self.assertFalse(ci_scope.requires_rust_gate([".github/workflows/exp-one-rust-job.yml"]))
        self.assertFalse(ci_scope.requires_rust_gate([
            ".github/workflows/exp-inner-loop.yml", "docs/VERSION_CONTROL.md", "tools/ci_gate.py"]))

    def test_nothing_else_under_github_is_excused_by_a_name(self):
        """An experiment has one filename pattern. Check near misses and mixed diffs."""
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
        for path in ("", "/src/lib.rs", "../src/lib.rs", "tools/../src/lib.rs", "docs/..", "tools/sub/..",
                     "docs/a.md\0src/lib.rs"):
            with self.subTest(path=path):
                self.assertTrue(ci_scope.requires_rust_gate([path]))

    def test_the_command_says_what_the_gate_reads(self):
        """One line, `rust_gate=true` or `rust_gate=false`: the gate's `scope`
        job appends it to its outputs as it is."""
        def said(data: bytes, *arguments: str):
            done = subprocess.run([sys.executable, "-B", str(REPO / "tools" / "ci_scope.py"), *arguments],
                                  input=data, capture_output=True, check=False)
            return done.returncode, done.stdout.decode(), done.stderr.decode()

        self.assertEqual(said(b"docs/a.md\0tools/b.py\0", "--paths0"), (0, "rust_gate=false\n", ""))
        self.assertEqual(said(b"docs/a.md\0src/lib.rs\0", "--paths0"), (0, "rust_gate=true\n", ""))
        self.assertEqual(said(b"docs/a.md\0docs/gene_ledger.json\0", "--paths0"), (0, "rust_gate=true\n", ""))
        self.assertEqual(said(b"docs/a.md\ntools/b.py\n"), (0, "rust_gate=false\n", ""))
        self.assertEqual(said(b"docs/a.md\nsrc/lib.rs\n"), (0, "rust_gate=true\n", ""))
        # Nothing listed is not a change to documentation.
        self.assertEqual(said(b"", "--paths0"), (0, "rust_gate=true\n", ""))
        # A name with a line break in it is one name; and a NUL-delimited
        # list read as lines is one path that is not a path, not a fast one.
        self.assertEqual(said(b"docs/a\nb.md\0", "--paths0"), (0, "rust_gate=false\n", ""))
        self.assertEqual(said(b"docs/a.md\0src/lib.rs\0"), (0, "rust_gate=true\n", ""))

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
                ("tests/it.rs", 'read("tools/test.lua")\nread(".github/workflows/release.yml")\n'),
                ("tools/not_rust.py", 'open("docs/python.md")\n'),
            ):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text, encoding="utf-8")
            named = ["docs/built.md", "docs/in.md", "tools/crate.json", "tools/test.lua",
                     ".github/workflows/release.yml"]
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
