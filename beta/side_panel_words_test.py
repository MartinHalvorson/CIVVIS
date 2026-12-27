#!/usr/bin/env python3
"""The Government panel and the War Log say what is so, in words a visitor knows.

Until 2026-12-26 the Government panel asked `state.me` for a player number it
does not carry, so everybody read "you take no part" and "your score 0"; and
the War Log listed every peace a city-state made and broke, on ten lines. The
page's own functions run in Node here.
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
PAGE = (ROOT / "web" / "index.html").read_text(encoding="utf-8")


def cut(source: str, start: str, end: str = "\n}\n") -> str:
    at = source.index(start)
    return source[at:source.index(end, at) + len(end)]


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class SidePanelWords(unittest.TestCase):
    def run_page(self, script: str):
        page = "\n".join((
            "let SPEC = false;",
            'const titleCase = word => String(word).replaceAll("_", " ").replace(/\\b\\w/g, c => c.toUpperCase());',
            'const state = {turn: 200, players: [{civ: "Rome"}, {civ: "Zulu"}, {civ: "Maya"}]};',
            cut(APP, "const COMPETITION_NAMES", "\n};\n"), cut(APP, "const REQUEST_NAMES", "\n};\n"),
            cut(APP, "function escapeAttr("), cut(APP, "function compactStat("),
            cut(APP, "function warPartyIntervals("), cut(APP, "function warParticipationNote("),
            cut(SETUP, "function seatOwn(", "// The markup of one entry of the AI strategy log"),
            'const words = html => html.replace(/<[^>]+>/g, "|").replace(/[|]+/g, "|");',
            f"console.log(JSON.stringify((() => {{ {script} }})()));"))
        done = subprocess.run(["node", "-e", page], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        return json.loads(done.stdout)

    def test_a_competition_says_how_this_civilization_stands(self):
        got = self.run_page("""
          const games = {kind: "climate_accords", ends: 209, scores: {0: 12, 1: 3400}};
          const aid = {kind: "aid_request", ends: 201, target: 2, members: [0], scores: {0: 40}};
          const all = seat => [games, aid].map(each => words(competitionRow(each, seat)));
          const player = all(0), outsider = all(1), asker = all(2);
          SPEC = true;
          return {player, outsider, asker, watched: all(1)};
        """)
        self.assertIn("your score 12 · Zulu leads with 3.4k · 9 turns left", got["player"][0])
        self.assertIn("your score 40 · 1 turn left", got["player"][1])
        self.assertIn("your score 3.4k · 9 turns left", got["outsider"][0])
        self.assertIn("you take no part · Rome leads with 40", got["outsider"][1])
        self.assertIn("your request", got["asker"][1])
        self.assertIn("Zulu's score 3.4k · 9 turns left", got["watched"][0])
        self.assertIn("Zulu takes no part", got["watched"][1])

    def test_an_emergency_counts_a_members_score(self):
        got = self.run_page("""
          const war = {kind: "military", target: 1, started: 190, ends: 220, members: [0], contributions: {0: 4}};
          state.cities = [{id: 7, name: "Ostia"}];
          const faith = {...war, kind: "religious", city: 7, religion: "islam", turns_held: 3};
          return [emergencyRow(war, 0), emergencyRow(war, 2), emergencyRow({...war, city: 7}, 1), emergencyRow(faith, 0)].map(words);
        """)
        self.assertIn("Military Emergency", got[0])
        self.assertIn("Zulu · 20 turns left · your score 4", got[0])
        self.assertIn("5 for each attack on its cities", got[0])
        self.assertIn("any score above 0 earns 100 Favor", got[0])
        self.assertNotIn("score", got[1].lower())
        self.assertIn("Its members win if Zulu loses Ostia in time. If they do not, you earn 200 Favor.", got[2])
        # The engine asks for one turn more than half.
        self.assertIn("3 of 16 turns done", got[3])
        self.assertIn("once Ostia has spent 16 turns in all without Islam as its religion", got[3])

    def test_a_belligerents_comings_and_goings_stay_short(self):
        got = self.run_page("""
          const stints = (...turns) => ({intervals: turns.map(([entered, exited]) => ({entered, exited}))});
          const war = {started: 140, ended: null}, note = party => [false, true].map(whole => warParticipationNote(party, war, whole));
          return {whole: note(stints([140, null])), once: note(stints([150, 175], [187, 191])),
                  broken: note(stints([140, 175], [175, 178], [178, 185])),
                  often: note(stints([140, 175], [187, 191], [196, 197], [204, 205])),
                  back: note(stints([140, 175], [187, 191], [196, null]))};
        """)
        self.assertEqual(got["whole"], ["", ""])
        self.assertEqual(got["once"][0], "entered Turn 150 · made peace 175 · re-entered 187 · made peace 191")
        self.assertEqual(got["broken"][0], "made peace Turn 185")
        self.assertEqual(got["often"][0], "made peace Turn 175 · re-entered 3 times · last made peace 205")
        self.assertEqual(got["often"][1].count("re-entered"), 3)
        self.assertEqual(got["back"][0], "made peace Turn 175 · re-entered 2 times · back since 196")

    def test_a_narrow_war_log_names_each_number(self):
        self.assertIn("@container war-log (max-width: 300px)", PAGE)
        self.assertIn('data-measure="${headings[column]}"', cut(APP, "function warBelligerentRows("))


class WhatThePageAsksOfItsOwnEmpire(unittest.TestCase):
    def test_the_engine_sends_every_field_the_page_reads(self):
        """A field nobody sends reads as nothing: Ibrahim was missing from the Ottomans' governors."""
        source = (ROOT / "src" / "obs" / "own_empire.rs").read_text(encoding="utf-8")
        source = re.sub(r"//.*", "", source[source.index("    json!({") + len("    json!({"):])
        # Its own keys only: "id" is a key of the things listed inside it.
        depth, sent = 1, set()
        for token in re.finditer(r'"(\w+)"\s*:(?!:)|"(?:[^"\\]|\\.)*"|[({\[]|[)}\]]', source):
            if token[1]:
                sent |= {token[1]} if depth == 1 else set()
            elif token[0][0] != '"':
                depth += 1 if token[0] in "({[" else -1
            if not depth:
                break
        self.assertIn("governor_roster", sent)
        read = set()
        for script in sorted((ROOT / "web" / "assets").glob("*.js")):
            for body in re.findall(r"^function \w+\(.*?^\}$", script.read_text(encoding="utf-8"), re.S | re.M):
                names = re.findall(r"(?:const|let) (\w+) = state\.me(?: \|\| \{\})?[;,]", body)
                for name in [*map(re.escape, names), r"state\.me"]:
                    read |= {(script.name, field) for field in re.findall(rf"(?<![\w.]){name}\??\.(\w+)", body)}
        self.assertGreater(len(read), 40)
        self.assertEqual({each for each in read if each[1] not in sent}, set())


if __name__ == "__main__":
    unittest.main()
