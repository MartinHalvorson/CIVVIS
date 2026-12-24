#!/usr/bin/env python3
"""A gene that is on under a switch that is off is named, and no other is."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

import silent_genes

BOARD = """//! The board.
impl Ai {
    fn plan(&mut self) {
        if self.board {
            self.write_rows();
            return;
        }
        self.group();
    }
    fn write_rows(&mut self) {
        let keep = self.rally;
        self.score(keep);
    }
    fn score(&self, keep: bool) -> bool {
        keep && self.guard
    }
    fn group(&self) -> bool {
        self.muster
    }
}
"""


def genes(*tags: str, kind: str = "OptIn") -> str:
    return "".join(f'Gene {{ tag: "{tag}", field: "{tag}", kind: Kind::{kind}, enable: Ai::enable_{tag}, '
                   f"disable: Ai::disable_{tag} }},\n" for tag in tags)


class Silent(unittest.TestCase):
    def silent(self, armed, source=BOARD, rows=None, flags=None):
        """What `silent` finds in a tree of one module."""
        tags = ("board", "rally", "guard", "muster")
        files = {
            silent_genes.codemap.GENES: rows or genes(*tags),
            silent_genes.FLAGS_FILE: flags or "".join(f"{tag} => enable_{tag}, disable_{tag};\n" for tag in tags),
            "src/ai/advanced/board.rs": source,
        }
        with tempfile.TemporaryDirectory() as root:
            for name, text in files.items():
                path = Path(root) / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
            return silent_genes.silent(set(armed), Path(root))

    def test_a_gene_behind_an_off_switch_is_named_through_every_call(self):
        self.assertEqual(self.silent(["rally", "guard", "muster"]), {"board": ["guard", "rally"]})

    def test_nothing_is_silent_once_the_switch_is_on(self):
        self.assertEqual(self.silent(["board", "rally", "guard", "muster"]), {})

    def test_a_gene_nobody_arms_is_not_reported(self):
        self.assertEqual(self.silent(["muster"]), {})

    def test_a_second_way_in_keeps_a_gene_alive(self):
        source = BOARD.replace("        self.muster\n", "        self.score(self.muster)\n")
        self.assertEqual(self.silent(["rally", "guard"], source), {"board": ["rally"]})

    def test_what_follows_an_early_return_is_gated(self):
        source = "//! B.\nimpl Ai {\n    fn plan(&self) -> bool {\n        if !self.board || self.over() {\n" \
                 "            return false;\n        }\n        self.rally\n    }\n}\n"
        self.assertEqual(self.silent(["rally"], source), {"board": ["rally"]})

    def test_a_return_in_a_closure_gates_only_the_closure(self):
        source = "//! B.\nimpl Ai {\n    fn plan(&self) -> bool {\n        let pick = || {\n" \
                 "            if !self.board {\n                return None;\n            }\n" \
                 "            Some(self.guard)\n        };\n        pick().unwrap_or(self.rally)\n    }\n}\n"
        self.assertEqual(self.silent(["rally", "guard"], source), {"board": ["guard"]})

    def test_a_condition_with_another_way_in_gates_nothing(self):
        source = BOARD.replace("if self.board {", "if self.board || self.war {")
        self.assertEqual(self.silent(["rally", "guard"], source), {})

    def test_comments_and_tests_are_not_reads_and_a_variable_is_not_a_call(self):
        source = BOARD.replace("        self.muster\n", "        // self.rally is read by the board\n"
                                                        "        let score = 1;\n        score.min(2) > 0\n")
        source += "#[cfg(test)]\nmod tests {\n    fn it(ai: Ai) -> bool { ai.rally }\n}\n"
        self.assertEqual(self.silent(["rally", "guard"], source), {"board": ["guard", "rally"]})

    def test_the_field_a_switch_sets_wins_over_the_registrys_label(self):
        flags = "board => enable_board, disable_board;\nbase.rally_on => enable_rally, disable_rally;\n"
        self.assertEqual(self.silent(["rally"], BOARD.replace("self.rally", "self.base.rally_on"), flags=flags),
                         {"board": ["rally"]})

    def test_a_switch_that_is_not_an_opt_in_is_never_off(self):
        rows = genes("board", kind="Repair") + genes("rally", "guard", "muster")
        self.assertEqual(self.silent(["rally", "guard"], rows=rows), {})


class Armed(unittest.TestCase):
    def test_the_live_seat_adds_its_lists_to_the_defaults(self):
        files = {silent_genes.codemap.LEDGER: json.dumps({"rules": {"deployment_genome": ["a-default"]}}),
                 silent_genes.codemap.LIVE_GENES: "anvil,two-words\n",
                 silent_genes.codemap.LANE_GENES + "/science.txt": "# why\nlane-only  # a note\n"}
        with tempfile.TemporaryDirectory() as root:
            for name, text in files.items():
                (Path(root) / name).parent.mkdir(parents=True, exist_ok=True)
                (Path(root) / name).write_text(text, encoding="utf-8")
            self.assertEqual(silent_genes.armed_tags(Path(root), default_only=True), {"a-default"})
            self.assertEqual(silent_genes.armed_tags(Path(root)), {"a-default", "anvil", "two-words", "lane-only"})


class TheRealTree(unittest.TestCase):
    def test_a_known_child_is_silent_without_its_parent_and_not_with_it(self):
        """`anvil-spares-the-one-blow` only rewrites the posts `anvil` draws."""
        child = "anvil-spares-the-one-blow"
        played = silent_genes.armed_tags(silent_genes.codemap.REPO, default_only=True) | {child}
        self.assertIn(child, silent_genes.silent(played - {"anvil"}).get("anvil", []))
        silent = silent_genes.silent(played | {"anvil"})
        self.assertNotIn(child, [tag for tags in silent.values() for tag in tags])


if __name__ == "__main__":
    unittest.main()
