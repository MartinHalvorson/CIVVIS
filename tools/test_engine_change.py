#!/usr/bin/env python3
"""What `paired-cost` measures, and when two pushes make the same change."""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ci_scope  # noqa: E402
import engine_change  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

#: `mod name;` with the attributes and comments that stand on the lines above it.
MODULE = re.compile(r"((?:^[ \t]*(?:#\[[^\n]*\]|//[^\n]*)?[ \t]*\n)*)"
                    r"^[ \t]*(?:#\[[^\n]*\][ \t]*)*(?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+(\w+)[ \t]*;", re.MULTILINE)
FOR_TESTS = re.compile(r"#\[cfg\((?:test|all\(test\b[^\]]*)\)\]")
INCLUDED = re.compile(r'\binclude!\(\s*"([^"]+)"')


def program_sources(root: Path) -> set[str]:
    """Every source the `civvis` program is compiled from: what `src/main.rs`,
    `src/lib.rs` and the other crates' libraries reach by `mod` and `include!`
    without passing a `#[cfg(test)]`."""
    waiting = ["src/main.rs", "src/lib.rs", *(str(path.relative_to(root)) for path in root.glob("crates/*/src/lib.rs"))]
    reached: set[str] = set()
    while waiting:
        source = waiting.pop()
        if source in reached or not (root / source).is_file():
            continue
        reached.add(source)
        folder, name = os.path.split(source)
        children = folder if name in ("mod.rs", "lib.rs", "main.rs") else source[:-len(".rs")]
        text = (root / source).read_text(encoding="utf-8")
        for found in MODULE.finditer(text):
            above = text[found.start():found.end()]
            if FOR_TESTS.search(above):
                continue
            named = re.search(r'#\[path\s*=\s*"([^"]+)"\]', above)
            waiting += ([os.path.normpath(os.path.join(folder, named[1]))] if named
                        else [f"{children}/{found[2]}.rs", f"{children}/{found[2]}/mod.rs"])
        waiting += [os.path.normpath(os.path.join(folder, path)) for path in INCLUDED.findall(text)]
    return reached


class WhatIsMeasured(unittest.TestCase):
    def test_what_can_move_the_program_and_what_cannot(self):
        """⚠ Promoting this check put nine open pull requests behind it at
        once, so a rule that stopped covering `src/` would be felt by the
        whole fleet."""
        measured = ["src/ai/advanced.rs", "src/main.rs", "crates/civvis-foundation/src/hex.rs", "data/units.json",
                    "data/new.json", "Cargo.toml", "Cargo.lock", "build.rs", "tools/speed_ab.py",
                    "tools/engine_change.py", "tools/ci_merged_base.py", ".github/workflows/speed.yml",
                    ".github/actions/paired-cost-scope/action.yml", "src/mapgen/shipped/tests/golden.json",
                    "src/game/contests.rs", "src/ai/latests.rs", "src/ai/attest.rs"]
        not_measured = ["docs/GENE_SCREEN.md", "docs/speed_ledger.json", "README.md", "tools/genes.py",
                        "tools/test_speed_ab.py", "web/src/app.js", "", "src/bin/civvis_orders.rs",
                        "src/bin/gene_screen/report.rs", "src/ai/advanced/tests.rs", "src/ai/advanced/tests/settling_tests.rs",
                        "src/game/city_tests.rs", "src/tests.rs", "tests/protocol_parity.rs", "docs/data/research/new.json",
                        "crates/civvis-foundation/tests/hex.rs", "data/tournaments.json", "data/research/new.json"]
        for path in measured + not_measured:
            with self.subTest(path=path):
                self.assertEqual(engine_change.is_measured(path), path in measured)

    def test_the_site_s_own_records_and_no_other_data_are_left_out(self):
        tracked = subprocess.run(["git", "ls-files", "data"], cwd=REPO, check=True, capture_output=True, text=True).stdout.split()
        self.assertGreater(len(tracked), 50)
        for path in tracked:
            with self.subTest(path=path):
                self.assertEqual(engine_change.is_measured(path), not ci_scope.is_fast_path(path))

    def test_no_source_of_the_program_is_left_out(self):
        """The rule goes by a file's name. This goes by the tree's own `mod`
        lines: the program may be built from no file the rule calls a test's
        or another program's."""
        sources = program_sources(REPO)
        self.assertGreater(len(sources), 500)
        self.assertEqual([path for path in sorted(sources) if not engine_change.is_measured(path)], [],
                         "the `civvis` program is built from these, and their names say it is not: rename them, "
                         "or put `#[cfg(test)]` on the `mod` line that takes them in")

    def test_the_reading_of_the_tree_sees_each_way_in(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for path, text in {
                "src/main.rs": "", "src/lib.rs": 'pub mod game;\n#[cfg(test)]\nmod tests;\ninclude!("plans.rs");\n',
                "src/game.rs": '#[cfg(test)]\n#[path = "game/a_tests.rs"]\nmod a;\n#[path = "game/b_tests.rs"]\nmod b;\n'
                               "// a note\npub(crate) mod c;\n#[cfg(test)] mod d;\n#[cfg(feature = \"x\")]\nmod e;\n",
                "src/tests.rs": "mod deeper;\n", "src/tests/deeper.rs": "", "src/plans.rs": "", "src/game/a_tests.rs": "",
                "src/game/b_tests.rs": "", "src/game/c/mod.rs": "mod f;\n", "src/game/c/f.rs": "", "src/game/d.rs": "",
                "src/game/e.rs": "",
            }.items():
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text(text, encoding="utf-8")
            self.assertEqual(sorted(program_sources(root)), [
                "src/game.rs", "src/game/b_tests.rs", "src/game/c/f.rs", "src/game/c/mod.rs", "src/game/e.rs",
                "src/lib.rs", "src/main.rs", "src/plans.rs"])


class WhichChangeItIs(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.git("init", "-q", "-b", "main")
        self.main = {"src/a.rs": "".join(f"line {number}\n" for number in range(40)), "src/a/tests.rs": "t\n",
                     "src/bin/other.rs": "o\n", "docs/x.md": "x\n", "data/units.json": "{}\n", "tools/speed_ab.py": "1\n"}
        self.base = self.commit(self.main)

    def git(self, *arguments):
        return subprocess.run(["git", "-C", str(self.root), "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                               *arguments], check=True, capture_output=True, text=True).stdout.strip()

    def commit(self, files):
        for path, text in files.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text, encoding="utf-8")
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "c")
        return self.git("rev-parse", "HEAD")

    def name(self, change, main=None):
        """The name of `change` on top of `main`, as the merge commit has it;
        None when there is nothing to measure."""
        self.git("checkout", "-q", "--detach", self.base)
        base = self.commit(main or {})
        self.commit(change)
        paths = [path for path in engine_change.changed(base, self.root) if engine_change.is_measured(path)]
        return engine_change.name_of(base, paths, self.root) if paths else None

    def edited(self, *edits):
        text = self.main["src/a.rs"]
        for old, new in edits:
            self.assertIn(old, text)
            text = text.replace(old, new)
        return text

    def test_a_push_that_leaves_the_engine_change_alone_keeps_its_name(self):
        change = {"src/a.rs": self.edited(("line 20\n", "line twenty\n"))}
        name = self.name(change)
        self.assertRegex(name, r"^[0-9a-f]{64}$")
        beside = {"src/a/tests.rs": "more\n", "src/bin/other.rs": "more\n", "docs/x.md": "more\n"}
        self.assertEqual(self.name({**change, **beside}), name)
        # `main` moves: another file, and lines far above in the same one.
        moved = self.edited(("line 1\n", "line 1\nand one more\nand another\n"))
        self.assertEqual(self.name({"src/a.rs": moved.replace("line 20\n", "line twenty\n")},
                                   main={"src/a.rs": moved, "data/units.json": "{1}\n"}), name)

    def test_any_other_change_has_another_name(self):
        change = {"src/a.rs": self.edited(("line 20\n", "line twenty\n"))}
        near = self.edited(("line 18\n", "line eighteen\n"))
        names = [self.name(change), self.name({"src/a.rs": self.edited(("line 20\n", "line  twenty\n"))}),
                 self.name({"src/a.rs": self.edited(("line 21\n", "line twenty\n"))}),
                 self.name({**change, "data/units.json": "{2}\n"}), self.name({**change, "src/new.rs": ""}),
                 self.name({"src/a.rs": near.replace("line 20\n", "line twenty\n")}, main={"src/a.rs": near}),
                 self.name(change, main={"tools/speed_ab.py": "2\n"})]
        self.assertNotIn(None, names)
        self.assertEqual(len(set(names)), len(names))

    def test_nothing_to_measure_has_no_name(self):
        self.assertIsNone(self.name({}))
        self.assertIsNone(self.name({"src/a/tests.rs": "more\n", "src/bin/other.rs": "more\n", "docs/x.md": "more\n"}))

    def test_a_file_moved_out_of_the_engine_is_measured(self):
        self.git("checkout", "-q", "--detach", self.base)
        self.git("mv", "src/a.rs", "docs/a.rs")
        self.git("commit", "-q", "-m", "moved")
        self.assertIn("src/a.rs", engine_change.changed(self.base, self.root))

    def test_what_the_step_reads(self):
        done = subprocess.run([sys.executable, str(REPO / "tools/engine_change.py"), "HEAD"], cwd=REPO,
                              capture_output=True, text=True, check=True)
        self.assertEqual(done.stdout, "measure=false\nchange=\n")
        self.assertEqual(engine_change.main([]), 2)


if __name__ == "__main__":
    unittest.main()
