#!/usr/bin/env python3
"""The code map finds real things, and every shipping module describes itself.

A search tool that quietly stops matching would answer "nothing here" to the
agent relying on it, so each scrape has a floor on the real tree as well as a
test on a planted file.
"""

from __future__ import annotations

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

import codemap


def repo(files: dict[str, str]) -> tempfile.TemporaryDirectory:
    holder = tempfile.TemporaryDirectory()
    for name, text in files.items():
        path = Path(holder.name) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return holder


class Undocumented(unittest.TestCase):
    def missing(self, files):
        with repo(files) as root:
            return codemap.undocumented(Path(root))

    def test_a_module_with_no_header_is_named(self):
        self.assertEqual(self.missing({"src/a.rs": "fn x() {}\n"}), ["src/a.rs"])

    def test_a_header_is_enough(self):
        self.assertEqual(self.missing({"src/a.rs": "//! What a does.\n\nfn x() {}\n"}), [])

    def test_a_test_module_needs_none(self):
        files = {
            "src/lib.rs": "//! Root.\n#[cfg(test)]\nmod a;\n",
            "src/a.rs": "fn t() {}\n",
            "src/b/tests.rs": "fn t() {}\n",
            "src/b/thing_tests.rs": "fn t() {}\n",
        }
        self.assertEqual(self.missing(files), [])

    def test_a_test_module_behind_a_path_attribute_needs_none(self):
        files = {
            "src/lib.rs": '//! Root.\n#[cfg(test)]\n#[path = "x/a.rs"]\nmod a;\n',
            "src/x/a.rs": "fn t() {}\n",
        }
        self.assertEqual(self.missing(files), [])

    def test_a_workspace_crate_module_needs_a_header_too(self):
        files = {
            "src/lib.rs": "//! Root.\n",
            "crates/civvis-foundation/src/lib.rs": "//! Foundation.\npub mod a;\n",
            "crates/civvis-foundation/src/a.rs": "pub fn x() {}\n",
        }
        self.assertEqual(self.missing(files), ["crates/civvis-foundation/src/a.rs"])

    def test_an_included_file_cannot_carry_one(self):
        files = {
            "src/lib.rs": '//! Root.\ninclude!("plans.rs");\n',
            "src/plans.rs": "// plain comment\nconst X: u8 = 1;\n",
        }
        self.assertEqual(self.missing(files), [])


class Search(unittest.TestCase):
    ENTRIES = [
        codemap.Entry("src/a/settler.rs", 10, "Where a city goes.", [("step", 3)]),
        codemap.Entry("src/a/other.rs", 10, "Nothing relevant.", [("settler_step", 7)]),
        codemap.Entry("docs/SETTLING.md", 10, "Settling: notes."),
    ]

    def paths(self, *words):
        return [row[1].path for row in codemap.search(list(words), self.ENTRIES)]

    def test_a_file_name_outranks_a_function_name(self):
        self.assertEqual(self.paths("settler")[0], "src/a/settler.rs")

    def test_every_word_must_match(self):
        self.assertEqual(self.paths("settler", "nothing"), ["src/a/other.rs"])

    def test_no_match_is_empty(self):
        self.assertEqual(self.paths("zzz"), [])


class Summaries(unittest.TestCase):
    def test_rust_takes_the_first_sentence_of_the_header(self):
        text = "//! Does one thing. And more.\n//!\n//! Detail.\n\nfn x() {}\n"
        self.assertEqual(codemap._rust_summary(text), "Does one thing.")

    def test_rust_header_after_a_comment(self):
        self.assertEqual(codemap._rust_summary("// note\n//! Real.\n"), "Real.")

    def test_python_takes_the_docstring(self):
        self.assertEqual(codemap._python_summary('#!/x\n"""Does it.\n\nMore.\n"""\n'), "Does it.")

    def test_a_line_number_is_the_name_not_a_blank_before_it(self):
        self.assertEqual(codemap._functions(codemap._RUST_FN, "\n\nfn a() {}\n"), [("a", 3)])


class TheRealTree(unittest.TestCase):
    def test_every_shipping_module_says_what_it_is_for(self):
        self.assertEqual(codemap.undocumented(), [])

    def test_the_module_scrape_still_sees_the_crate(self):
        modules = codemap.shipping_rust()
        self.assertGreater(len(modules), 400)
        self.assertIn("crates/civvis-foundation/src/sphere.rs", modules)

    def test_test_only_modules_are_not_counted(self):
        self.assertNotIn("src/game/victory_conditions.rs", codemap.shipping_rust())

    def test_the_gene_scrape_still_sees_the_registry(self):
        rows = codemap.gene_rows()
        self.assertGreater(len(rows), 500)
        self.assertIn("anvil", rows)

    def test_a_gene_says_which_lane_arms_it(self):
        with tempfile.TemporaryDirectory() as root:
            repo = Path(root)
            lanes = repo / codemap.LANE_GENES
            lanes.mkdir(parents=True)
            (lanes / "science.txt").write_text("# note\nresearch-tier-premium  # why\nanvil\n")
            (lanes / "culture.txt").write_text("anvil\n")
            self.assertEqual(codemap.lanes_arming("anvil", repo), ["culture", "science"])
            self.assertEqual(codemap.lanes_arming("research-tier-premium", repo), ["science"])
            self.assertEqual(codemap.lanes_arming("note", repo), [], "a note is not a tag")
            self.assertEqual(codemap.lanes_arming("anvil", repo / "elsewhere"), [])
        # The tree's own files: the first tag the science list arms, and a gene no lane file lists.
        import lane_force  # noqa: PLC0415 - the lane files' reader, beside this test

        armed = lane_force.read("science")[0]
        listed = {tag for lane in lane_force.lane_files() for tag in lane_force.read(lane)}
        unarmed = next(tag for tag in codemap.gene_rows() if tag not in listed)
        for tag, said in ((armed, "science (deploy/lane-force-on/science.txt)"), (unarmed, "no")):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                codemap.print_gene(tag)
            self.assertIn(f"armed for a lane (deploy/lane-force-on/): {said}\n", out.getvalue())

    def test_a_gene_says_what_it_was_worth_in_self_play(self):
        with tempfile.TemporaryDirectory() as root:
            repo = Path(root)
            self.assertIn("no batch report in this checkout", codemap.self_play("anvil", repo))
            reports = repo / codemap.REPORTS
            reports.mkdir(parents=True)

            def batch(started, helps, profile):
                rows = [{"tag": tag, "win_delta_pp": effect, "win_se_pp": 0.2}
                        for tag, effect in (("anvil", helps), ("bellows", 0.1), ("clinker", -helps))]
                (reports / f"2026-01-01-standard-continuous-60000-total-seats-{started}-0a1b.json").write_text(
                    json.dumps({"games": 10_000, "profile": profile, "genes": rows}))

            batch("20260101T000000Z", 90.0, {"player_contract": "an older field"})
            batch("20260101T010000Z", 0.5, {"player_contract": "now"})
            batch("20260101T020000Z", 1.5, {"player_contract": "now"})
            self.assertEqual(codemap.self_play("anvil", repo),
                             "helps: +1.00 points of a seat's win rate with it on (z +7.1), newest 20,000 games")
            self.assertTrue(codemap.self_play("clinker", repo).startswith("hurts: -1.00 points"))
            self.assertTrue(codemap.self_play("bellows", repo).startswith("no effect shown: +0.10 points"))
            self.assertEqual(codemap.self_play("tongs", repo), "not dealt in the newest 20,000 games")

    def test_a_gene_says_what_it_was_worth_at_deity(self):
        with tempfile.TemporaryDirectory() as root:
            repo, study = Path(root), "studies/one.json"
            self.assertIn("not known here", codemap.at_deity("anvil", study, repo))
            path = repo / study
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps({"games": 6560, "played": "2026-12-26", "rules": {
                "anvil": [5.9, 1.5, 5.0], "bellows": [-5.0, 1.5, -3.1], "clinker": [-7.0, 1.5, -4.6]}}))
            self.assertEqual(codemap.at_deity("anvil", study, repo),
                             "helps: +5.9 ± 1.5 points of win rate with it on (z +5.0, 4 needed), "
                             "6,560 simulated games of 2026-12-26")
            self.assertTrue(codemap.at_deity("bellows", study, repo).startswith("no effect shown: -5.0"))
            self.assertTrue(codemap.at_deity("clinker", study, repo).startswith("hurts: -7.0"))
            self.assertTrue(codemap.at_deity("tongs", study, repo).startswith("not measured"))

    def test_the_deity_studies_name_rules_this_build_has(self):
        known = set(codemap.gene_rows(codemap.REPO))
        for path in codemap.DEITY.values():
            study = json.loads((codemap.REPO / path).read_text(encoding="utf-8"))
            self.assertGreater(len(known & set(study["rules"])), 400)
            self.assertTrue(all(len(row) == 3 and row[1] > 0 for row in study["rules"].values()))

    def test_a_turn_has_its_known_steps_in_order(self):
        steps = codemap.turn_order()
        names = [step.name for step in steps]
        self.assertGreater(len(names), 150)
        self.assertLess(names.index("assess"), names.index("advanced_research"))
        self.assertLess(names.index("advanced_production"), names.index("advanced_units"))
        # A phase is a heading, not a step, and one phase may call another.
        phase = {step.name: step.phase for step in steps}
        self.assertEqual(phase["advanced_production"], "run_the_governors")
        self.assertEqual(phase["advanced_units"], "move_the_units")
        self.assertEqual(set(phase.values()) & set(names), set())
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            codemap.print_turn()
        self.assertIn("\nmove_the_units\n", out.getvalue())

    def test_a_search_finds_the_turn_loop(self):
        ranked = codemap.search(["take_turn_inner"], codemap.index())
        self.assertIn(codemap.TURN_FILE, [row[1].path for row in ranked])


if __name__ == "__main__":
    unittest.main()
