"""A tactical change with identical deployment names and settings must be caught."""
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_sources as policy  # noqa: E402


class Sources(unittest.TestCase):
    def test_published_tree_includes_unchanged_name_tactics_and_rule_data(self):
        with tempfile.TemporaryDirectory(prefix="source inputs ") as directory:
            root = Path(directory)
            files = {
                "src/ai/advanced/units/order.rs": "let priority = 1;\n",
                "src/strategies.rs": "deployment",
                "src/mirror/record.rs": "desktop adapter",
                "src/bin/civvis_orders.rs": "worker",
                "Cargo.lock": "dependencies",
                "Cargo.toml": "targets",
                "build.rs": "build",
                "crates/foundation/src/lib.rs": "shared",
                "crates/civvis-rules/src/premier/roster.json": "[]",
                "crates/civvis-rules/src/premier/expanded.json": "[]",
                "mods/cpl-practice/units.json": "{}",
                "data/units.json": "{}",
                "data/evolved/best.json": "{}",
                "mods/better-balanced-game/districts.json": "{}",
                "web/assets/app.js": "a();",
            }

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root).decode().strip()

            def snapshot():
                git("add", "--", *files)
                return git("write-tree")

            git("init", "-q")
            for name, value in files.items():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(value, encoding="utf-8")
            base = snapshot()
            expected = policy.revision(base, root)
            with patch.object(policy, "ROOT", root), patch.object(policy.worker, "ROOT", root):
                self.assertLessEqual(set(files), set(policy.worker.inputs()))
                self.assertEqual(policy.local(), expected)
                for name in ("src/mirror/record.rs", "src/bin/civvis_orders.rs", "web/assets/app.js"):
                    (root / name).write_text("different adapter")
                self.assertEqual(policy.local(), expected)
                self.assertEqual(policy.revision(snapshot(), root), expected)
                for path in files:
                    if not policy.shared(path):
                        continue
                    with self.subTest(path=path):
                        (root / path).write_bytes(b"changed but same switches")
                        self.assertNotEqual(policy.local(), expected)
                        self.assertEqual(policy.revision(snapshot(), root), policy.local())
                        (root / path).write_text(files[path], encoding="utf-8")
                self.assertEqual(policy.revision(base, root), expected)
                (root / "src/ai/advanced/units/order.rs").write_bytes(b"let priority = 1;\r\n")
                self.assertEqual(policy.local(), expected)

    def test_every_compiled_rules_overlay_counts_for_both_worker_and_site(self):
        source = (policy.ROOT / "crates/civvis-rules/src/rules.rs").read_text(encoding="utf-8")
        folders = set(re.findall(r'\boverlay_files!\(\s*"([^"]+)"', source))
        self.assertIn("cpl-practice", folders)
        inputs = set(policy.worker.inputs())
        for folder in folders:
            tables = list((policy.ROOT / "mods" / folder).glob("*.json"))
            self.assertTrue(tables, folder)
            for table in tables:
                name = table.relative_to(policy.ROOT).as_posix()
                self.assertIn(name, inputs)
                self.assertTrue(policy.shared(name), name)

    def test_production_decision_paths_and_tables_stay_in_scope(self):
        for path in ("Cargo.lock", "Cargo.toml", "build.rs", "src/ai.rs", "src/strategies.rs",
                     "src/ai/advanced/new_tactic.rs", "src/ai/advanced/genes.rs",
                     "src/game/actions/new_move.rs", "crates/new/Cargo.toml", "crates/new/src/rules.rs",
                     "data/strategy_elo.json", "data/evolved/best.json", "mods/modified-future-era/units.json",
                     "mods/rise-and-fall/units.json", "mods/standard-rules/units.json",
                     "mods/cpl-practice/units.json", "crates/civvis-rules/src/premier/roster.json",
                     "crates/civvis-rules/src/premier/expanded.json"):
            self.assertTrue(policy.shared(path), path)
        for path in ("data/games/run.json", "src/bin/tournament.rs", "src/mirror.rs",
                     "src/mirror/host.rs", "web/assets/view.js", "crates/a/target/test.rs",
                     "crates/a/target/build/output.json", "mods/local-experiment/units.json"):
            self.assertFalse(policy.shared(path), path)

    def test_reject_an_unstamped_revision_before_launching_git(self):
        with patch.object(policy.subprocess, "run") as run:
            for name in ("HEAD", "--help", "", "ab" * 19, "00" * 20 + "\n"):
                with self.assertRaises(ValueError):
                    policy.revision(name)
            run.assert_not_called()
        with self.assertRaisesRegex(ValueError, "roster"):
            policy.fingerprint([("src/ai.rs", b"unchanged")])


if __name__ == "__main__":
    unittest.main()
