#!/usr/bin/env python3
"""The AI strategy panel says its notes in words a visitor knows.

The engine writes a note where the decision is made: the rule's tag in front,
ids for names, its own debug print of an order. Until 2026-12-26 the page
printed that as it came ("man_at_arms 2 stands down; it is going nowhere",
"Voting B:2 on world leader", "target Some(Culture)"). `noteParts`
(web/assets/app_setup.js) puts it in words; the page's own functions run in
Node here, over the ids of data/.
"""

import json
import pathlib
import re
import shutil
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
APP = (ROOT / "web" / "assets" / "app.js").read_text(encoding="utf-8")
SETUP = (ROOT / "web" / "assets" / "app_setup.js").read_text(encoding="utf-8")
MOMENTS = (ROOT / "web" / "assets" / "app_moments.js").read_text(encoding="utf-8")
KINDS = ("units", "buildings", "districts", "techs", "civics", "policies", "improvements", "resources", "wonders",
         "projects", "governments", "governors", "great_people")
# What `src/shown_names.rs` sends for the ids whose own words are not the name.
NAMES = {"at_crew": "AT Crew", "man_at_arms": "Man-At-Arms", "modern_at": "Modern AT", "walls": "Ancient Walls",
         "gov_classical_republic": "Republican Legacy", "drama_poetry": "Drama and Poetry"}
CONGRESS = {"world_leader": ["{} gains 2 Diplomatic Victory points.", "{} loses 2 Diplomatic Victory points."],
            "global_energy_treaty": ["Nobody may build a {}.", "A {} costs half the Production."]}


def cut(source: str, start: str, end: str) -> str:
    at = source.index(start)
    return source[at:source.index(end, at) + len(end)]


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheNotesInWords(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        rules = {kind: {key: {} for key in json.loads((ROOT / "data" / f"{kind}.json").read_text(encoding="utf-8"))}
                 for kind in KINDS if (ROOT / "data" / f"{kind}.json").exists()}
        cls.missing = [kind for kind in KINDS if kind not in rules]
        cls.page = "\n".join((
            f"const RULES = {json.dumps({**rules, 'names': NAMES, 'congress_words': CONGRESS})};",
            'const state = {players: [{civ: "Korea"}, {civ: "Cree"}, {civ: "Spain"}]};',
            cut(APP, "const COMPETITION_NAMES", "\n};\n"),
            cut(APP, "function titleCase(n)", "\n"),
            cut(APP, "function studyName(", "\n}\n"),
            cut(APP, "function geneTitle(", "\n}\n"),
            cut(MOMENTS, "const congressTarget", ";\n"),
            cut(MOMENTS, "function congressWords(", "\n}\n"),
            cut(SETUP, "let noteNames = null;", "// The markup of one entry of the AI strategy log"),
        ))

    def said(self, notes):
        script = self.page + f"\nconsole.log(JSON.stringify({json.dumps(notes)}.map(n => noteParts(n))));"
        done = subprocess.run(["node", "-"], input=script, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        return [(part["rule"] + " | " if part["rule"] else "") + part["words"] for part in json.loads(done.stdout)]

    def test_the_ids_come_from_the_rules_the_game_plays_by(self):
        self.assertEqual(self.missing, [])

    def test_a_note_is_said_in_words(self):
        pairs = {
            "man_at_arms 2 stands down; it is going nowhere": "Man-At-Arms #2 stops here: it was getting nowhere",
            "archer 283 stops re-asking a move the host keeps refusing": "Archer #283 stops asking for a move the game keeps refusing",
            "Lost at_crew 8: last ordered by `battle_planner`": "Lost AT Crew #8. Its last order was for its battle plan",
            "Lost warrior 8: last ordered by `unordered`": "Lost Warrior #8",
            "Battle plan: 2 blow(s) finish the barbarian_horse_archer at (20, 8)": "Battle plan: 2 blows finish the Barbarian Horse Archer at (20, 8)",
            "Battle plan: 1 blow(s) finish the warrior at (78, 8)": "Battle plan: 1 blow finishes the Warrior at (78, 8)",
            "100 hp, danger 64.13308540827872 where it stood, -0 where it stands": "100 hp, danger 64.1 where it stood, 0 where it stands",
            "Hamburg starts walls": "Hamburg starts Ancient Walls",
            "Madrid starts a industrial zone district at (25, 10)": "Madrid starts an Industrial Zone district at (25, 10)",
            "Building a mine at (80, 6)": "Building a Mine at (80, 6)",
            "Building a fishing boats at (75, 3)": "Building Fishing Boats at (75, 3)",
            "Researching steam power": "Researching Steam Power",
            "Adopting the drama poetry civic": "Studying the Drama and Poetry civic",
            "Slotted rationalism over gov classical republic": "Slotted Rationalism in place of Republican Legacy",
            "sell of amber priced at the counterparty's ceiling": "Selling Amber for the most the buyer would pay",
            "buy of writing priced at the counterparty's ceiling": "Buying a Great Work (Writing) on the best terms the seller would take",
            "Grand strategy: culture": "Grand strategy: Culture",
            "a industrial city-state worth 97 to the expansion plan": "An industrial city-state worth 97 to the expansion plan",
        }
        self.assertEqual(self.said(list(pairs)), list(pairs.values()))

    def test_a_ballot_says_what_was_voted_for(self):
        self.assertEqual(self.said([
            "Voting B:2 on world leader",
            "Voting B:oil power plant on global energy treaty (3 votes)",
            "Voting A:support on competition:EMERGENCY WORLDS FAIR (1 vote)",
            "Voting B:oppose on emergency:800",
            "Budgeting 32 votes for A:1 on world leader",
        ]), [
            "Voting on World Leader: Spain loses 2 Diplomatic Victory points.",
            "Voting on Global Energy Treaty (3 votes): An Oil Power Plant costs half the Production.",
            "Voting for the World's Fair (1 vote)",
            "Voting against the emergency",
            "Voting on World Leader (32 votes): Cree gains 2 Diplomatic Victory points.",
        ])

    def test_the_rule_is_named_as_the_gene_program_names_it(self):
        self.assertEqual(self.said([
            "score-seat-keeps-friends: Cree: already a friend",
            "decisive-window: no package",
            'pingala-earns-the-launch entry: target Some(Culture); posture Culture; governors ["liang", "pingala"]',
            'frame-steps-past-a-refusal: first Move { unit: 250, to: (24, 32) }; 19 unit(s) of ours on the board',
            'frame-steps-past-a-refusal: first Trade { player: 1, offer: DealItems { gold: 0.0, resources: {} }, request: DealItems { gold: 25.0 } }; 1 unit(s) of ours on the board',
        ]), [
            "Score Player Keeps Friends | Cree: already a friend",
            "Decisive Window | No package",
            "Pingala Earns The Launch | Target Culture; posture Culture; governors Liang, Pingala",
            "Frame Steps Past A Refusal | First Move (unit #250, to (24, 32)); 19 units of ours on the board",
            "Frame Steps Past A Refusal | First a deal with Cree; 1 unit of ours on the board",
        ])

    def test_an_assigned_victory_claims_no_progress(self):
        # 100 says there only that the victory was chosen for the agent: every
        # game read "best lane culture at 100% progress" from its first turn.
        lead = "8 cities of 10 wanted, power 297 against the strongest rival's 577; best lane "
        self.assertEqual(self.said(["following the assigned victory lane \u2014 " + lead + "culture at 100% progress",
                                    "its best available victory lane \u2014 " + lead + "science at 41% progress"]), [
            "Following the victory it was told to aim for \u2014 8 cities of 10 wanted, military strength 297 against the strongest rival's 577",
            "Its best chance of a victory \u2014 8 cities of 10 wanted, military strength 297 against the strongest rival's 577; "
            "nearest victory: Science, 41% of the way",
        ])

    def test_a_corps_and_an_army_carry_the_unit_s_own_name(self):
        script = self.page + '\nconsole.log(JSON.stringify(["at_crew army", "modern_at corps", "man_at_arms", "galley fleet"].map(titleCase)));'
        done = subprocess.run(["node", "-"], input=script, text=True, capture_output=True)
        self.assertEqual(json.loads(done.stdout), ["AT Crew Army", "Modern AT Corps", "Man-At-Arms", "Galley Fleet"])

    def test_the_panel_prints_the_words(self):
        row = cut(APP, "function reasonItemHtml(", "\n}\n")
        self.assertIn("noteParts(thought.headline)", row)
        self.assertIn("noteParts(thought.detail)", row)
        self.assertIsNone(re.search(r"reasonEscape\(thought\.(headline|detail)\)", row))


if __name__ == "__main__":
    unittest.main()
