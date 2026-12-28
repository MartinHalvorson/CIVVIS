#!/usr/bin/env python3
"""The genes no simulated game reads: how they are found, and that the list is them."""

from __future__ import annotations

import json
import re
import unittest

import genes
import live_only_genes as live

REGISTRY = """pub const GENES: &[Gene] = &[
    Gene { tag: "a-gene", field: "a_gene", kind: Kind::OptIn, enable: AdvancedAi::enable_a_gene, disable: AdvancedAi::disable_a_gene },
];
"""
TOGGLES = "        a_gene => enable_a_gene, disable_a_gene;\n"
#: Where a flag is declared, given its first value and named in passing: none is a read.
STRUCT = """
/// `a_gene`: see `AdvancedAi::a_gene_enabled`.
mod a_gene;
pub struct AdvancedAi {
    a_gene: bool,
}
impl AdvancedAi {
    pub fn new() -> Self {
        Self { a_gene: false }
    }
    fn plan(&self) { log("a_gene_enabled()"); } // self.a_gene
}
"""
HELPER = """
impl AdvancedAi {
    pub fn a_gene_enabled(&self) -> bool {
        self.a_gene
    }
}
#[cfg(test)]
mod tests {
    fn it_reads() { ai().a_gene_enabled(); }
}
"""
LIVE = {"src/bin/civvis_orders/asks.rs": "fn ask(ai: &AdvancedAi) {\n    if ai.a_gene_enabled() {}\n}\n"}


def found(files: dict[str, str], toggles: str = TOGGLES) -> bool:
    """Whether the gene is found to be one no simulated game reads."""
    return "a-gene" in live.live_only(live.Source(
        {live.REGISTRY: REGISTRY, live.TOGGLES: toggles, "src/ai/advanced.rs": STRUCT, **files}))


class HowItIsRead(unittest.TestCase):
    def test_a_flag_read_by_the_live_program_alone_is_live_only(self):
        self.assertTrue(found({"src/ai/advanced/a_gene.rs": HELPER, **LIVE}))
        self.assertTrue(found({"src/ai/advanced/a_gene.rs": HELPER}), "nothing calls the helper")
        self.assertTrue(found({}), "only the game's own agent plays it (`mod_gene_on`)")

    def test_a_flag_a_simulated_game_reads_is_not(self):
        turn = "impl AdvancedAi {\n    pub fn take_turn(&self) {\n        if self.%s {}\n    }\n}\n"
        game = {"src/ai/advanced/a_gene.rs": HELPER, **LIVE,
                "src/game.rs": "fn play() {\n    ai.take_turn();\n    play();\n}\n",
                "src/bin/gene_screen.rs": "fn main() {\n    play();\n}\n"}
        self.assertTrue(found({**game, "src/ai/advanced/turn.rs": turn % "other"}))
        self.assertFalse(found({**game, "src/ai/advanced/turn.rs": turn % "a_gene_enabled()"}), "through three calls")
        for reader in ("src/bin/gene_screen.rs", "src/bin/civvis_orders_replay.rs", "crates/web/src/lib.rs"):
            with self.subTest(reader=reader):
                self.assertFalse(found({**game, reader: turn % "a_gene_enabled()"}))
        browser = "#[wasm_bindgen]\n" + "pub fn shown() {\n    ai.a_gene_enabled();\n}\n"
        self.assertFalse(found({**game, "src/wasm.rs": browser}), "the browser calls it")

    def test_a_file_for_bench_seats_that_play_as_live_ones_is_no_reader(self):
        reader = "fn vote(ai: &AdvancedAi) {\n    if ai.a_gene {}\n}\nstatic ON: bool = AI.a_gene;\n"
        for path in live.PLAYS_AS_LIVE:
            self.assertTrue(found({path: reader}))
            text = (live.ROOT / path).read_text(encoding="utf-8")
            self.assertIn("if !self.keeps_its_assignment", text, f"{path} must turn every other seat away")
        self.assertFalse(found({"src/ai/advanced/diplomacy.rs": reader}))

    def test_what_the_reading_cannot_follow_counts_as_read(self):
        self.assertFalse(found({"src/ai/advanced/a.rs": "static ON: bool = AI.a_gene;\n"}), "outside a function")
        for body in ("self.a_gene = true;\n        self.enable_b();", "self.set(Flag::A);"):
            with self.subTest(body=body):
                self.assertFalse(found({}, "    pub fn enable_a_gene(&mut self) {\n        %s\n    }\n" % body))

    def test_an_enable_that_sets_two_flags_needs_both_unread(self):
        both = "    pub fn enable_a_gene(&mut self) {\n        self.a_gene = true;\n        self.base.b_flag = true;\n    }\n"
        self.assertTrue(found({}, both))
        self.assertFalse(found({"src/ai.rs": "static ON: bool = AI.b_flag;\n"}, both))


class TheList(unittest.TestCase):
    def test_the_list_is_what_the_source_says(self):
        today, listed = live.live_only(live.read_sources()), live.listed()
        self.assertEqual(sorted(today - listed), [], "no simulated game reads these, so a batch would switch them by "
                         "chance: add them to tools/live_only_genes.json")
        self.assertEqual(sorted(listed - today), [], "a simulated game reads these now (or they are gone), so batches "
                         "can judge them: take them out of tools/live_only_genes.json")

    def test_a_rival_inside_civ_vi_gets_only_what_self_play_cannot_judge(self):
        """`RIVAL_GENES`: what a strategy of the website also plays with in the mod. A gene that
        simulated games act on would make it another player than the one they rank."""
        agent = (live.ROOT / "src/bin/civvis_orders/agent.rs").read_text(encoding="utf-8")
        body = agent.split("const RIVAL_GENES: [&str;", 1)[1].split("];", 1)[0]
        tags = re.findall(r'^    "([a-z0-9-]+)",$', body, re.M)
        self.assertEqual(len(tags), int(body.split("]", 1)[0]))
        self.assertEqual(tags, sorted(set(tags)))
        # Its rule for the Settler lens is played in self-play as well. The one it is named
        # for needs a person at the table (`Game::observed_person_rivals`).
        partly = {"person-units-threaten-civilians"}
        self.assertEqual(set(tags) - live.listed(), partly)

    def test_the_list_is_sorted_and_each_is_a_gene_a_batch_would_judge(self):
        tags = json.loads(live.LIST.read_text(encoding="utf-8"))["genes"]
        self.assertEqual(tags, sorted(set(tags)))
        self.assertEqual(set(tags) - set(genes.screenable_tags()), set())


if __name__ == "__main__":
    unittest.main()
