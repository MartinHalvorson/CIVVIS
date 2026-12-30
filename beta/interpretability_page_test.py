#!/usr/bin/env python3
"""The Civ AI Interpretability page: one turn, the plan through a game, and every gene by what it is worth."""

from __future__ import annotations

import contextlib
import io
import json
import math
import pathlib
import re
import shutil
import statistics
import tempfile
import time
import unittest

import interpretability_page
import pages_draw_test
from headless import Chrome, chrome_installed

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "interpretability.html").read_text(encoding="utf-8")
MARKUP, SCRIPT = PAGE.split('<script type="application/json" id="interpretability-data">', 1)
LANDING = (BETA / "landing.html").read_text(encoding="utf-8")
RESEARCH = (BETA / "research.html").read_text(encoding="utf-8")
PERFORMANCE = (BETA / "performance.html").read_text(encoding="utf-8")
TOURNAMENTS = (BETA / "tournaments.html").read_text(encoding="utf-8")
VIEWER = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

HEADER = {
    "kind": "header",
    "speed": "online",
    "turns": 250,
    "players": 6,
    "map": "continents",
    "all_seats": True,
    "build": {"commit": "39c314e77f0000da86f136cb2221973742f9a197"},
}


def point(turn: int, posture: str) -> dict:
    return {"turn": turn, "posture": posture}


def seat(seed: int, number: int, target: str, trace: list[dict], end: int = 200, win: bool = False, victory: str = "science",
         alive: bool = True, marks: dict | None = None, off: list[str] | None = None) -> dict:
    """A seat's row as the gene screen writes it, with what this page reads."""
    return {
        **({"victories_off": off} if off else {}),
        "kind": "game", "seed": seed, "seat": number, "player_target": target, "turn": end, "win": win, "victory": victory, "alive": alive,
        "victory_portfolio": {"trace": trace},
        "trajectory": [{"turn": turn, "alive": True, **values} for turn, values in (marks or {}).items()],
    }


def batch(root: pathlib.Path, name: str, rows: list[dict], header: dict = HEADER, finished: bool = True) -> pathlib.Path:
    directory = root / name
    directory.mkdir(exist_ok=True)
    (directory / "rows-continuous.jsonl").write_text("".join(json.dumps(line) + "\n" for line in [header, *rows]), encoding="utf-8")
    if finished:
        (directory / "analysis.json").write_text("{}", encoding="utf-8")
    return directory


def made_plans() -> dict:
    """The plans of a batch that never was, for the tests that open the page:
    they ask what the page says of a record, and the committed one is
    refreshed by every published batch, whatever its games did."""
    spans, parts, marks = interpretability_page.TURNS // interpretability_page.SPAN, interpretability_page.THROUGH, len(interpretability_page.MARKS)
    # Seats, wins, by which victory, the posture it opens on and the one it
    # turns to, the share on the first at each end of the game, and its
    # Culture a turn at turn 200.
    kinds = {
        "civvis": (905, 216, {"science": 164, "culture": 27, "diplomatic": 25}, "expansion", "science", (0.9, 0.2), 188),
        "science": (897, 174, {"science": 173, "score": 1}, "expansion", "science", (0.95, 0.1), 103),
        "culture": (890, 120, {"science": 1, "culture": 119}, "expansion", "culture", (0.9, 0.1), 274),
        "religious": (899, 90, {"science": 18, "religious": 70, "score": 2}, "religion", "expansion", (0.8, 0.3), 131),
        "diplomatic": (3872, 1324, {"science": 13, "culture": 2, "diplomatic": 1308, "score": 1}, "expansion", "diplomacy", (0.9, 0.2), 163),
        "domination": (885, 89, {"science": 84, "culture": 1, "score": 4}, "expansion", "conquest", (0.9, 0.3), 121),
        "score": (916, 46, {"science": 36, "culture": 3, "score": 7}, "expansion", "recovery", (0.9, 0.6), 170),
    }

    def made(kinds: dict) -> dict:
        targets = {}
        for aim, (seats, wins, won_by, first, then, (opens, ends), culture) in kinds.items():
            def split(playing: list[int]) -> dict:
                on = [round(count * (opens + (ends - opens) * i / (len(playing) - 1))) for i, count in enumerate(playing)]
                return {name: on if name == first else [a - b for a, b in zip(playing, on)] if name == then else [0] * len(playing)
                        for name in interpretability_page.POSTURES}
            playing = [seats if i < spans * 0.6 else round(seats * (spans - i) / (spans * 0.4)) for i in range(spans)]
            through = [seats] * (parts - 5) + [seats - 1] * 5
            targets[aim] = {
                "seats": seats, "wins": wins, "won_by": {**dict.fromkeys(interpretability_page.VICTORIES, 0), **won_by},
                "playing": playing, "posture": split(playing), "through": {"playing": through, "posture": split(through)},
                "turns": interpretability_page.SPAN * sum(playing),
                "marks": {"cities": [3 + i + (aim == "civvis") for i in range(marks)], "science": [20 * i + 5 for i in range(marks)],
                          "culture": [culture * (i + 1) // 8 for i in range(marks)], "military": [(120 if aim == "score" else 80) * i + 50 for i in range(marks)]},
                # Most seats play past turn 200, but the Culture ones; one in
                # ten past turn 225.
                "at_marks": [seats] * (marks - 3) + [round(seats * (0.4 if aim == "culture" else 0.55)), seats // 10, 20],
            }
        targets["diplomatic"]["marks"]["science"] = [30 * i + 5 for i in range(marks)]
        counted = {key: added([kind[key] for kind in targets.values()]) for key in targets["civvis"] if key != "marks"}
        return {"all": {**counted, "marks": targets["civvis"]["marks"]}, **targets}

    def added(values: list) -> object:
        if isinstance(values[0], dict):
            return {key: added([value.get(key, 0) for value in values]) for key in dict.fromkeys(key for value in values for key in value)}
        return [sum(column) for column in zip(*values)] if isinstance(values[0], list) else sum(values)

    def ends(kinds: dict) -> dict:
        return {name: sum(kind["won_by"].get(name, 0) for kind in kinds.values()) for name in interpretability_page.VICTORIES}

    # Two sets of victories: every one, as the seats above won, and the
    # Diplomatic off, where its own seats win by Science and win less.
    targets = made(kinds)
    every = {aim: {key: kind[key] for key in ("seats", "wins", "won_by")} for aim, kind in targets.items() if aim != "all"}
    off = {aim: {"seats": 1000, "wins": wins, "won_by": won_by} for aim, wins, won_by in (
        ("civvis", 170, {"science": 170}), ("science", 260, {"science": 260}), ("culture", 200, {"culture": 180, "science": 20}),
        ("religious", 90, {"religious": 80, "science": 10}), ("diplomatic", 167, {"science": 167}), ("domination", 163, {"science": 163}),
        ("score", 100, {"science": 90, "score": 10}))}
    # A month before, every victory on: Culture won more, Diplomatic less, the
    # rest as now, and most of the games ended in Science.
    held = {aim: {"seats": 900, "wins": {"culture": 207, "diplomatic": 230}.get(aim, round(900 * kind[1] / kind[0]))} for aim, kind in kinds.items()}
    # There they turn to Science, and the Culture seats make half the Culture.
    turned = made({aim: (1000, off[aim]["wins"], off[aim]["won_by"], first, "science" if then == "diplomacy" else then, share, culture // (2 if aim == "culture" else 1))
                   for aim, (_, _, _, first, then, share, culture) in kinds.items()})
    counted = targets["all"]
    return {
        "taken": "2026-12-02", "batch": "20261201T000000Z-aaaa", "began": "2026-12-01", "commit": "0123abc",
        "games": counted["seats"] // 6, "seats": counted["seats"], "span": interpretability_page.SPAN, "through": parts,
        "marks": interpretability_page.MARKS, "postures": interpretability_page.POSTURES, "victories": interpretability_page.VICTORIES,
        "measures": interpretability_page.MEASURES, "targets": targets,
        "sets": {"none": {"games": counted["seats"] // 6, "targets": targets}, "diplomatic": {"games": 1166, "targets": turned}},
        "rules": {"none": {"ends": ends(every), "targets": every}, "diplomatic": {"ends": ends(off), "targets": off}},
        "before": {"batch": "20261101T000000Z-bbbb", "began": "2026-11-01", "commit": "4567def", "games": 1000,
                   "rules": {"none": {"ends": {"science": 600, "culture": 200, "diplomatic": 200}, "targets": held}}},
    }


def said_day(iso: str) -> str:
    """"2026-11-05" as the page writes it: Nov 5."""
    _, month, day = iso.split("-")
    return f"{'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split()[int(month) - 1]} {int(day)}"


class OneTurn(unittest.TestCase):
    def test_a_step_is_sorted_by_what_its_name_says_it_does(self):
        for name, kind in (
            ("assess", "plan"),
            ("maintain_air_surge", "plan"),
            ("record_culture_curves", "plan"),
            ("advanced_research", "govern"),
            ("strategic_policies", "govern"),
            ("advanced_diplomacy", "govern"),
            ("emergency_city_defense_purchase", "spend"),
            ("buy_culture_shrine", "spend"),
            ("upgrade_units_preserving_air_wing", "spend"),
            ("advanced_gold_spending", "spend"),
            ("claim_capital_campus", "production"),
            ("reserve_government_plaza", "production"),
            ("advanced_production", "production"),
            ("advanced_units", "units"),
            ("close_unit_orders", "units"),
        ):
            self.assertEqual(interpretability_page.kind(name), kind, name)
        self.assertEqual({label for label, _ in interpretability_page.KINDS} | {"plan"}, set(interpretability_page.KIND_ORDER))

    def test_the_turn_is_read_off_this_tree_and_every_kind_has_steps(self):
        # The page's sentence is that the agent plans before it spends, fills
        # the queues after that and moves its units last: the steps of this
        # tree's own turn must still say so, or the sentence is to be reread.
        turn = interpretability_page.turn(ROOT)
        self.assertIsNotNone(turn)
        self.assertEqual(turn["kinds"], ["plan", "govern", "spend", "production", "units"])
        kinds = [step[2] for step in turn["steps"]]
        self.assertGreater(len(kinds), 100)
        for kind in turn["kinds"]:
            self.assertIn(kind, kinds)
        names = [step[0] for step in turn["steps"]]
        self.assertEqual(len(names), len(set(names)))
        for step in turn["steps"]:
            self.assertRegex(step[1], r"^[\w./-]+\.rs$")
        middle = lambda kind: sorted(i for i, k in enumerate(kinds) if k == kind)[kinds.count(kind) // 2]
        self.assertLess(middle("plan"), middle("spend"))
        self.assertLess(middle("spend"), middle("production"))
        self.assertLess(middle("production"), middle("units"))
        # The page names this step as the one that moves every unit.
        self.assertIn("advanced_units", names)
        self.assertIn("<code>advanced_units</code>", PAGE)
        self.assertGreater(turn["code"]["lines"], 50_000)
        self.assertGreater(turn["code"]["files"], 50)

    def test_a_tree_without_the_source_has_no_turn_and_says_so(self):
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()) as said:
            self.assertIsNone(interpretability_page.turn(pathlib.Path(tmp)))
        self.assertIn("no turn order", said.getvalue())


RANKING = """## A Ranking

| Rank | Gene | Description | Best version \\| Total versions | Default | P(>0) | Last | Prior | Third | Total (on) | Total (off) | Diff | Compute | Time |
|---:|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `settler-never-idles` | A Settler always has somewhere to go: exhaustion asks wider questions instead of holding. | 1 \\| 1 | **on** | 90.9% | +42 | +61 | -16 | 17.10% (n=15,656) | 15.36% (n=5,176) | 1.74% | -1.67% ±0.89% | -1.82% ±1.08% |
| 2 | `muster-walks-the-road` | Opt-in gene `muster-walks-the-road`; see `Self::muster_walks_the_road`. | 1 \\| 1 | off | 51.6% | +1 | -7 | +10 | 16.71% (n=5,200) | 16.66% (n=15,632) | 0.05% | -0.70% ±1.16% | -0.71% ±1.41% |
| 3 | `campus-before-the-army-3` | `campus-before-the-army-3`: version 2, on through the University and the Research Lab. | 2 \\| 3 | off | 0.0% | -38 | -27 | -18 | v2 17.64% (n=1,763) · v1 15.03% (n=1,730) | v2 16.58% (n=19,069) · v1 16.81% (n=19,102) | -3.53% | -1.78% ±1.33% | -1.85% ±1.67% |
| 4 | `culture-keeps-pingala-home` | `culture-keeps-pingala-home`: see `advanced/culture_pingala_first.rs`. | 1 \\| 1 | off | 2.0% | -1 | -2 | -3 | 15.00% (n=5,000) | 17.00% (n=15,832) | -2.00% | +0.00% ±1.00% | +0.00% ±1.00% |
"""


class TheGenePool(unittest.TestCase):
    def ranked(self, text: str = RANKING, words: str | None = None) -> dict | None:
        with tempfile.TemporaryDirectory() as tmp:
            (pathlib.Path(tmp) / "GENE_HEURISTIC_RANKING.md").write_text(text, encoding="utf-8")
            if words is not None:
                (pathlib.Path(tmp) / "beta").mkdir()
                (pathlib.Path(tmp) / interpretability_page.WORDS).write_text(words, encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                return interpretability_page.genes(pathlib.Path(tmp))

    def test_a_row_is_the_gene_its_default_its_difference_and_how_sure(self):
        genes = self.ranked()
        self.assertEqual(
            genes["rows"],
            [
                ["settler-never-idles", 1, 1.74, 90.9, "A Settler always has somewhere to go: exhaustion asks wider questions instead of holding.", 0.585, -1],
                # A description that says only where the code is, is left out.
                ["muster-walks-the-road", 0, 0.05, 51.6, "", 0.597, -1],
                # A description that opens on the gene's own name loses it.
                ["campus-before-the-army-3", 0, -3.53, 0.0, "Version 2, on through the University and the Research Lab.", 0.901, -1],
                ["culture-keeps-pingala-home", 0, -2.0, 2.0, "", 0.587, -1],
            ],
        )
        self.assertEqual(genes["subjects"], [])
        self.assertEqual(genes["on"], 1)
        # The most seats any one gene was priced on: on and off together.
        self.assertEqual(genes["seats"], 20_832)

    def test_the_error_is_of_the_seats_and_of_the_version_the_row_is_of(self):
        # Two shares of seats: sqrt(p(1-p)/n) for each arm, added in squares.
        plain = interpretability_page.standard_error("17.10% (n=15,656)", "15.36% (n=5,176)", 1.74)
        self.assertAlmostEqual(plain, 100 * math.sqrt(0.171 * 0.829 / 15656 + 0.1536 * 0.8464 / 5176), places=3)
        # The row's -3.53 is version 1's sum with another; the nearest arm is read.
        both = ("v2 17.64% (n=1,763) · v1 15.03% (n=1,730)", "v2 16.58% (n=19,069) · v1 16.81% (n=19,102)")
        self.assertEqual(interpretability_page.standard_error(*both, -1.78), interpretability_page.standard_error("15.03% (n=1,730)", "16.81% (n=19,102)", -1.78))
        self.assertEqual(interpretability_page.standard_error(*both, 1.06), interpretability_page.standard_error("17.64% (n=1,763)", "16.58% (n=19,069)", 1.06))
        self.assertIsNone(interpretability_page.standard_error("–", "–", 0.0))

    def test_the_bar_is_set_by_how_many_rules_are_looked_at(self):
        # One rule alone: 1.96 standard errors. Four: one in eighty each, both ways.
        self.assertEqual(self.ranked()["bar"], round(statistics.NormalDist().inv_cdf(1 - 0.05 / 4 / 2), 2))
        genes = interpretability_page.genes(ROOT)
        self.assertGreater(genes["bar"], 3.0)
        # Every rule of this tree has an error, and it is the one its own
        # probability was read with, where that is not rounded off and the
        # batches agreed: the middle rule's are within a tenth.
        self.assertTrue(all(row[5] and row[5] > 0 for row in genes["rows"]))
        normal = statistics.NormalDist()
        ratios = [normal.inv_cdf(row[3] / 100) * row[5] / row[2] for row in genes["rows"] if 0.5 < row[3] < 99.5 and abs(row[2]) > 0.05]
        self.assertGreater(len(ratios), 100)
        self.assertAlmostEqual(statistics.median(ratios), 1.0, delta=0.1)

    def test_a_description_that_is_the_name_is_no_description(self):
        self.assertEqual(interpretability_page.described("diplo-seat-wonder-claim", "`diplo-seat-wonder-claim`."), "")

    def test_what_is_for_the_reader_of_the_code_is_left_out(self):
        # Until 2026-12-22 the third most valuable rule of all, and 436 more,
        # had no words on the page, and 126 had the name of a file.
        for line, said in (
            ("Opt-in gene `x`: a futile siege leaves the board; see `advanced/futile_siege.rs`.", "A futile siege leaves the board."),
            ("Opt-in gene `x` (hotseat): a stack steps apart; see `advanced/stacked.rs`.", "A stack steps apart."),
            ("One Industrial Zone where its Factory reaches the most cities; see `BasicAi::industrial_hub`.", "One Industrial Zone where its Factory reaches the most cities."),
            ("Opt-in gene `x`; the behaviour lives on `BasicAi::x`, see `ai/deck_queue.rs`.", ""),
            ("Opt-in gene `x`; see `Self::first_threat` and `Self::need_for`.", ""),
            ("Version 2 of `y`; see `BasicAi::x`.", ""),
            ("Enable `x` for measurement.", ""),
            ("A live-only ballot change; it is in `CivvisControlAgent.lua`.", ""),
            # Words that only look like the code's are kept.
            ("Each rival we cannot see enough of has a spreader looking for it.", "Each rival we cannot see enough of has a spreader looking for it."),
            ("Two rules at once; see the first of them", "Two rules at once; see the first of them."),
        ):
            self.assertEqual(interpretability_page.described("x", line), said, line)

    def test_a_rule_s_own_sentence_stands_over_the_ranking_s_line(self):
        words = json.dumps({"words": {"muster-walks-the-road": "An army gathers along the road.", "settler-never-idles": "A Settler keeps walking.", "gone": "No such rule."}})
        said = {row[0]: row[4] for row in self.ranked(words=words)["rows"]}
        self.assertEqual(said["muster-walks-the-road"], "An army gathers along the road.")
        self.assertEqual(said["settler-never-idles"], "A Settler keeps walking.")
        self.assertEqual(said["campus-before-the-army-3"], "Version 2, on through the University and the Research Lab.")
        self.assertNotIn("gone", said)
        # A file that is not one costs the sentences, never the rules.
        for broken in ("", "[]", '{"words": 3}', "{}"):
            self.assertEqual(len(self.ranked(words=broken)["rows"]), 4, broken)

    def test_the_sentences_of_this_tree_are_for_a_reader_of_the_page(self):
        words = interpretability_page.words(ROOT)
        self.assertGreater(len(words), 100)
        self.assertEqual(list(words), sorted(words))
        for tag, text in words.items():
            self.assertRegex(text, r"^[A-Z][^`]+\.$", tag)
            self.assertLessEqual(len(text), 130, tag)
            self.assertNotRegex(text, r"::|\.rs\b|_|\bgenes?\b|Opt-in", tag)
            self.assertNotIn(tag, text)

    def test_a_rule_is_counted_under_its_subject_or_under_none(self):
        words = json.dumps({"subjects": {"Settling": ["settler-never-idles", "gone"], "War": ["muster-walks-the-road"]}, "words": {}})
        genes = self.ranked(words=words)
        self.assertEqual(genes["subjects"], ["Settling", "War"])
        self.assertEqual({row[0]: row[6] for row in genes["rows"]},
                         {"settler-never-idles": 0, "muster-walks-the-road": 1, "campus-before-the-army-3": -1, "culture-keeps-pingala-home": -1})
        # A file with no subjects in it costs their chart, never the rules.
        for broken in ("", "[]", '{"subjects": 3}', '{"words": {}}'):
            self.assertEqual([row[6] for row in self.ranked(words=broken)["rows"]], [-1] * 4, broken)

    def test_this_tree_puts_a_rule_under_one_subject(self):
        subjects = interpretability_page.subjects(ROOT)
        self.assertGreater(len(subjects), 8)
        tags = [tag for held in subjects.values() for tag in held]
        self.assertEqual(len(tags), len(set(tags)))
        for name, held in subjects.items():
            self.assertEqual(held, sorted(held), name)
        # The two sides of the chart's own sentence.
        for name in ("Builders and land", "Settling", "What cities build", "Research, policies and Gold", "War and army", "Taking cities"):
            self.assertIn(name, subjects)
            self.assertIn(f'"{name}"', PAGE)

    def test_a_long_description_is_cut_at_a_word(self):
        said = interpretability_page.described("x", "word " * 80)
        self.assertLessEqual(len(said), interpretability_page.DESCRIPTION_LIMIT + 1)
        self.assertTrue(said.endswith("word…"))

    @staticmethod
    def priced(folder: pathlib.Path, day: str, sets: dict | None, indent: int | None = None) -> None:
        """A batch's report with what each rule was worth in each set."""
        table = None if sets is None else {off: {"games": games, "genes": [
            {"tag": tag, "win_delta_pp": worth, "win_se_pp": error} for tag, (worth, error) in genes.items()]} for off, (games, genes) in sets.items()}
        (folder / f"{day}-standard-continuous-600-total-seats-{day.replace('-', '')}T010000Z-ab12.json").write_text(
            json.dumps({"genes": [{"tag": "a"}], "genes_by_mask": table, "kind": "gene_screen_analysis"}, indent=indent), encoding="utf-8")

    def test_a_rule_is_priced_apart_for_the_diplomatic_victory_over_a_week_of_batches(self):
        with tempfile.TemporaryDirectory() as scratch:
            source = pathlib.Path(scratch)
            folder = source / interpretability_page.REPORTS
            folder.mkdir(parents=True)
            self.assertIsNone(interpretability_page.apart(source))
            # Laid out as the reports were until 2026-12-17, and as they are since.
            self.priced(folder, "2026-12-20", {"none": (100, {"a": (1.0, 1.0), "gone": (1.0, 1.0)}), "diplomatic": (100, {"a": (4.0, 1.0)}),
                                               "diplomatic+religious": (90, {"a": (6.0, 1.0)})}, indent=2)
            self.priced(folder, "2026-12-14", {"none": (100, {"a": (4.0, 0.5)}), "diplomatic": (100, {"a": (5.0, None)}), "religious": (100, {"a": (99.0, 0.1)})})
            # A batch of one set, and one more than a week before the newest.
            self.priced(folder, "2026-12-19", None)
            self.priced(folder, "2026-12-13", {"none": (100, {"a": (50.0, 0.1)}), "diplomatic": (100, {"a": (50.0, 0.1)})})
            found = interpretability_page.apart(source)
        self.assertEqual((found["from"], found["to"], found["masks"], found["games"]),
                         ("2026-12-14", "2026-12-20", ["none", "diplomatic", "diplomatic+religious"], [200, 200, 90]))
        # Each mask is pooled across batches by DerSimonian-Laird random effects
        # (`agreed`), widening SE when batches disagree beyond sampling error,
        # while diplomatic (Religion on) and diplomatic+religious (Religion off)
        # stay separate so religious rules are not averaged across regimes.
        none_worth, none_se = interpretability_page.agreed([(1.0, 1.0), (4.0, 0.5)])
        self.assertEqual(found["rules"], {"a": [round(none_worth, 3), round(none_se, 3), 4.0, 1.0, 6.0, 1.0]})
        # `depending` flags a rule when any pair of masks stands clear of chance,
        # including diplomatic (Religion on) vs diplomatic+religious (Religion off).
        kept, priced = interpretability_page.depending(
            [["rel-only", 0, -0.5, 10.0, "", 0.2, 0], ["flat", 0, 0.0, 50.0, "", 0.2, 0]],
            {"rel-only": [0.0, 0.2, -2.5, 0.2, 0.0, 0.2], "flat": [0.1, 0.2, 0.0, 0.2, -0.1, 0.2]},
            3.66,
        )
        self.assertEqual(priced, 2)
        self.assertEqual(len(kept[0]), 8)
        self.assertEqual(len(kept[1]), 7)

    @staticmethod
    def batch_report(folder: pathlib.Path, started: str, games: int, genes: dict, contract: str = "one") -> None:
        """A batch's report with what each rule was worth over all its games."""
        day = f"{started[:4]}-{started[4:6]}-{started[6:8]}"
        (folder / f"{day}-standard-continuous-{6 * games}-total-seats-{started}-ab12.json").write_text(json.dumps({
            "games": games, "profile": {"player_contract": contract}, "continuous_batch_timing": {"started_at": f"{day}T01:00:00Z", "completed_at": f"{day}T03:00:00Z"},
            "genes": [{"tag": tag, "win_delta_pp": worth, "win_se_pp": error, "n_on": 4 * games, "n_off": 2 * games} for tag, (worth, error) in genes.items()]}), encoding="utf-8")

    def test_readings_that_agree_are_weighed_by_their_errors_and_ones_that_do_not_say_so(self):
        worth, error = interpretability_page.agreed([(1.0, 0.2), (1.1, 0.1)])
        self.assertAlmostEqual(worth, (1.0 / 0.04 + 1.1 / 0.01) / (1 / 0.04 + 1 / 0.01))
        self.assertAlmostEqual(error, (1 / 0.04 + 1 / 0.01) ** -0.5)
        self.assertEqual(interpretability_page.agreed([(0.7, 0.3)]), (0.7, 0.3))
        # Two batches 2 points apart, each known to 0.1: the mean is known to 1.
        worth, error = interpretability_page.agreed([(0.0, 0.1), (2.0, 0.1)])
        self.assertAlmostEqual(worth, 1.0)
        self.assertAlmostEqual(error, 1.0, delta=0.01)

    def test_a_rule_is_worth_what_the_games_that_decide_the_genome_say(self):
        """The newest 200,000 games, as `tools/evidence_floor.py` reads them.
        Until 2026-12-23 the page read the last three batches off the table,
        and 806 of 829 rules were too near nought to tell."""
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()):
            source = pathlib.Path(tmp)
            (source / "GENE_HEURISTIC_RANKING.md").write_text(RANKING, encoding="utf-8")
            folder = source / interpretability_page.REPORTS
            folder.mkdir(parents=True)
            self.assertIsNone(interpretability_page.weighed(source))
            table = interpretability_page.genes(source)
            self.assertNotIn("games", table)
            for day, worth in ((20, 2.0), (21, 1.0), (22, 1.0), (23, 1.0)):
                self.batch_report(folder, f"202612{day}T010000Z", 70_000, {"settler-never-idles": (worth, 0.3), "campus-before-the-army-3": (-1.0, 0.3), "new": (1.0, None)})
            # A batch played to another contract is no part of it.
            self.batch_report(folder, "20261222T120000Z", 70_000, {"settler-never-idles": (90.0, 0.1)}, contract="two")
            found = interpretability_page.weighed(source)
            self.assertEqual({key: found[key] for key in ("games", "from", "to", "seats")}, {"games": 210_000, "from": "2026-12-21", "to": "2026-12-23", "seats": 1_260_000})
            self.assertEqual(found["rules"], {"settler-never-idles": [1.0, 0.173], "campus-before-the-army-3": [-1.0, 0.173]})
            genes = interpretability_page.genes(source)
            self.assertEqual((genes["games"], genes["seats"], genes["bar"], genes["on"]), (210_000, 1_260_000, table["bar"], table["on"]))
            rows, was = ({row[0]: row for row in one["rows"]} for one in (genes, table))
            self.assertEqual(rows["settler-never-idles"], ["settler-never-idles", 1, 1.0, 100.0, was["settler-never-idles"][4], 0.173, -1])
            self.assertEqual(rows["campus-before-the-army-3"][2:4], [-1.0, 0.0])
            # A rule the reports do not price keeps the table's figure and error.
            for tag in ("muster-walks-the-road", "culture-keeps-pingala-home"):
                self.assertEqual(rows[tag], was[tag])
            # A report that cannot be read costs the window, never the rules.
            next(folder.glob("*20261223*")).write_text("{", encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()) as said:
                self.assertEqual(interpretability_page.genes(source), table)
            self.assertIn("the ranking's own", said.getvalue())

    def test_a_rule_compared_over_three_pairs_of_sets_has_three_looks_to_clear(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = pathlib.Path(tmp)
            (source / "GENE_HEURISTIC_RANKING.md").write_text(RANKING, encoding="utf-8")
            folder = source / interpretability_page.REPORTS
            folder.mkdir(parents=True)
            one, three = (interpretability_page.clear_of_chance(4 * pairs) for pairs in (1, 3))
            self.assertLess(one, three)
            # Apart by more than one look a rule would ask, less than three.
            between = round((one + three) / 2 * 2 ** 0.5, 3)
            sets = {"none": (100, {"settler-never-idles": (between, 1.0), "muster-walks-the-road": (9.0, 1.0)}),
                    "diplomatic": (100, {"settler-never-idles": (0.0, 1.0), "muster-walks-the-road": (0.0, 1.0)})}
            for more, bar, kept in (({}, one, ["settler-never-idles", "muster-walks-the-road"]),
                                    ({"diplomatic+religious": (100, {"settler-never-idles": (0.0, 1.0), "muster-walks-the-road": (0.0, 1.0)})}, three, ["muster-walks-the-road"])):
                self.priced(folder, "2026-12-20", {**sets, **more})
                with contextlib.redirect_stderr(io.StringIO()):
                    genes = interpretability_page.interpretability(source)["genes"]
                self.assertEqual((genes["apart"]["bar"], [row[0] for row in genes["rows"] if len(row) > 7]), (bar, kept))
                # Every rule priced under each set is sent once: in its row, or
                # at the row's place in `each`, so the page can rank them all.
                sent = {row[0]: row[7] if len(row) > 7 else held for row, held in zip(genes["rows"], genes["apart"]["each"])}
                self.assertEqual(len(genes["apart"]["each"]), len(genes["rows"]))
                self.assertEqual({tag for tag, held in sent.items() if held}, {"settler-never-idles", "muster-walks-the-road"})
                self.assertEqual(sent["settler-never-idles"][:4], [between, 1.0, 0.0, 1.0])
                self.assertTrue(all(held is None for row, held in zip(genes["rows"], genes["apart"]["each"]) if len(row) > 7))

    def test_no_ranking_is_no_genes(self):
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()) as said:
            self.assertIsNone(interpretability_page.genes(pathlib.Path(tmp)))
        self.assertIn("no gene ranking", said.getvalue())
        self.assertIsNone(self.ranked("# nothing ranked\n"))

    def test_this_trees_ranking_is_read_whole(self):
        # The table is generated by `tools/genes.py write`; were its columns
        # to move, the page would lose its genes without a word.
        genes = interpretability_page.genes(ROOT)
        ranked = len(re.findall(r"^\| \d+ \|", (ROOT / "GENE_HEURISTIC_RANKING.md").read_text(encoding="utf-8"), re.M))
        self.assertGreater(ranked, 100)
        self.assertEqual(len(genes["rows"]), ranked)
        self.assertTrue(0 < genes["on"] < ranked)
        self.assertGreater(genes["seats"], 1000)
        self.assertGreater(sum(1 for row in genes["rows"] if row[4]), ranked // 4)


class ThePlans(unittest.TestCase):
    def snapshot(self, rows: list[dict], **more) -> dict:
        with tempfile.TemporaryDirectory() as tmp:
            batch(pathlib.Path(tmp), "20261121T184151Z-b41a", rows, **more)
            return interpretability_page.snapshot(pathlib.Path(tmp))

    def test_a_seat_holds_a_posture_until_it_writes_the_next(self):
        rows = [
            seat(1, 0, "science", [point(1, "expansion"), point(101, "science")], end=110, win=True),
            seat(1, 1, "culture", [point(1, "expansion"), point(11, "recovery")], end=110),
        ]
        taken = self.snapshot(rows)
        self.assertEqual((taken["games"], taken["seats"], taken["commit"], taken["began"]), (1, 2, "39c314e", "2026-11-21"))
        science, culture, everyone = (taken["targets"][name] for name in ("science", "culture", "all"))
        # Turns 1 to 100 on Expansion, 101 to 110 on Science: five turns a column.
        self.assertEqual(science["posture"]["expansion"][:21], [5] * 20 + [0])
        self.assertEqual(science["posture"]["science"][19:23], [0, 5, 5, 0])
        self.assertEqual(science["playing"][:23], [5] * 22 + [0])
        self.assertEqual(culture["posture"]["recovery"][:4], [0, 0, 5, 5])
        self.assertEqual(everyone["playing"][:23], [10] * 22 + [0])
        self.assertEqual(science["turns"], 110)
        self.assertEqual((science["wins"], science["won_by"]["science"], culture["wins"]), (1, 1, 0))
        self.assertEqual(everyone["won_by"], {"science": 1, "culture": 0, "religious": 0, "diplomatic": 0, "domination": 0, "score": 0})

    def test_a_seat_that_did_not_live_is_counted_to_its_last_point(self):
        rows = [seat(1, 0, "score", [point(1, "expansion"), point(18, "recovery"), point(30, "recovery")], end=200, alive=False)]
        score = self.snapshot(rows)["targets"]["score"]
        self.assertEqual(score["turns"], 30)
        self.assertEqual(sum(score["playing"]), 30)
        self.assertEqual(sum(score["posture"]["recovery"]), 13)

    def test_by_how_far_through_the_game_every_seat_counts_once_in_each_part(self):
        # Operator 2026-11-27: "produce another the plan through a game chart
        # where the x axis is % through the game". A game of 100 turns has two
        # turns in each of the fifty parts, one of 110 has two or three, and a
        # seat is one in every part it plays through however many turns that is.
        self.assertEqual(interpretability_page.game_parts(100), (2,) * 50)
        self.assertEqual(sum(interpretability_page.game_parts(110)), 110)
        self.assertEqual(set(interpretability_page.game_parts(110)), {2, 3})
        self.assertEqual(interpretability_page.game_parts(250), (5,) * 50)
        rows = [
            # Half its game on Expansion, half on Science.
            seat(1, 0, "science", [point(1, "expansion"), point(51, "science")], end=100),
            # A game twice as long: three quarters on Expansion, then Conquest.
            seat(2, 0, "domination", [point(1, "expansion"), point(151, "conquest")], end=200),
        ]
        taken = self.snapshot(rows)
        self.assertEqual(taken["through"], interpretability_page.THROUGH)
        science, domination, everyone = (taken["targets"][name]["through"] for name in ("science", "domination", "all"))
        self.assertEqual(science["playing"], [1.0] * 50)
        self.assertEqual(science["posture"]["expansion"], [1.0] * 25 + [0.0] * 25)
        self.assertEqual(science["posture"]["science"], [0.0] * 25 + [1.0] * 25)
        # Turns 149 to 152 are the 38th part: two on Expansion, two on Conquest.
        self.assertEqual(domination["posture"]["expansion"][36:39], [1.0, 0.5, 0.0])
        self.assertEqual(domination["posture"]["conquest"][36:39], [0.0, 0.5, 1.0])
        # The long game weighs no more than the short one: one seat each.
        self.assertEqual(everyone["playing"], [2.0] * 50)
        self.assertEqual(everyone["posture"]["expansion"][:25], [2.0] * 25)

    def test_a_seat_that_did_not_live_counts_by_how_far_through_its_game_it_got(self):
        # Out at its last point on turn 101 of a game that went on to turn 200:
        # half of the game, the last part it played a quarter of.
        rows = [seat(1, 0, "score", [point(1, "expansion"), point(101, "recovery")], end=200, alive=False)]
        through = self.snapshot(rows)["targets"]["score"]["through"]
        self.assertEqual(through["playing"][:25], [1.0] * 25)
        self.assertEqual(through["playing"][25:27], [0.25, 0.0])
        self.assertEqual(through["posture"]["recovery"][25], 0.25)

    def test_the_marks_are_the_middle_seat_of_those_still_playing(self):
        rows = [
            seat(1, n, "culture", [point(1, "expansion")], marks={25: {"cities": cities, "science": 5.0, "culture": 4.0, "military": 50.0}})
            for n, cities in enumerate((2, 3, 9))
        ]
        culture = self.snapshot(rows)["targets"]["culture"]
        self.assertEqual(culture["marks"]["cities"][0], 3.0)
        self.assertEqual(culture["at_marks"][:2], [3, 0])
        self.assertIsNone(culture["marks"]["cities"][1])

    def test_the_newest_finished_batch_of_the_standard_table_is_the_one_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            one = [seat(1, 0, "science", [point(1, "expansion")])]
            batch(root, "20261120T000000Z-aaaa", one)
            batch(root, "20261121T000000Z-bbbb", one * 1 + [seat(2, 0, "culture", [point(1, "culture")])])
            # Newer still, but another table, and one still being played.
            batch(root, "20261122T000000Z-cccc", one, header={**HEADER, "turns": 500})
            batch(root, "20261123T000000Z-dddd", one, finished=False)
            taken = interpretability_page.snapshot(root)
            self.assertEqual((taken["batch"], taken["seats"]), ("20261121T000000Z-bbbb", 2))
            written = interpretability_page.written(taken)
            self.assertEqual(json.loads(written), taken)
            # A line a kind of seat, so a refresh's diff is the kinds.
            self.assertEqual(len(re.findall(r'^  "\w+": \{.*\},?$', written, re.M)), len(taken["targets"]))
        with tempfile.TemporaryDirectory() as tmp, self.assertRaises(SystemExit):
            interpretability_page.snapshot(pathlib.Path(tmp))

    def test_a_plan_is_counted_apart_for_the_victories_its_game_allowed(self):
        # A Diplomatic seat plays for its victory where there is one and for
        # Science where there is none: together they were half and half.
        plan = lambda then: [point(1, "expansion"), point(101, then)]
        rows = [seat(1, 0, "diplomatic", plan("diplomacy"), end=110, win=True, victory="diplomatic"), seat(1, 1, "science", plan("science"), end=110),
                seat(2, 0, "diplomatic", plan("science"), end=110, win=True, off=["diplomatic"]),
                seat(3, 0, "religious", plan("science"), end=110, win=True, off=["diplomatic", "religious"])]
        taken = self.snapshot(rows)
        self.assertEqual({off: (held["games"], held["targets"]["all"]["seats"]) for off, held in taken["sets"].items()},
                         {"none": (1, 2), "diplomatic": (1, 1), "diplomatic+religious": (1, 1)})
        late = lambda held: {name: row[21] for name, row in held["targets"]["diplomatic"]["posture"].items() if row[21]}
        self.assertEqual([late(taken["sets"]["none"]), late(taken["sets"]["diplomatic"]), late(taken)],
                         [{"diplomacy": 5}, {"science": 5}, {"science": 5, "diplomacy": 5}])
        written = interpretability_page.written(taken)
        self.assertEqual(json.loads(written), taken)
        self.assertEqual(len(re.findall(r'^   "\w+": \{.*\},?$', written, re.M)), 3 * len(taken["targets"]))
        # One set is the batch itself, and is not counted twice.
        self.assertNotIn("sets", self.snapshot(rows[:2]))
        # The page reads each set, and the whole's wins alone; or the whole,
        # when the batch's report does not tell the same sets apart.
        ends = lambda *sets: {"profile": {"victory_mask": "cycle"}, "endings": {"by_mask_target": {off: {
            aim: {"seats": 1, "wins": 0, "won_by": {}} for aim in interpretability_page.TARGETS} for off in sets}}}
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            for path in (interpretability_page.PLANS, interpretability_page.REPORTS / "x"):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
            (root / interpretability_page.PLANS).write_text(written, encoding="utf-8")
            report = root / interpretability_page.REPORTS / f"2026-11-21-{taken['batch']}.json"
            for told, apart in ((ends(*taken["sets"]), True), (ends("none"), False), (None, False)):
                report.unlink(missing_ok=True) if told is None else report.write_text(json.dumps(told), encoding="utf-8")
                plans = interpretability_page.plans(root)
                self.assertEqual(("sets" in plans, "playing" in plans["targets"]["all"]), (apart, not apart))
                self.assertEqual(plans["targets"]["all"]["wins"], 3)

    def test_the_committed_snapshot_is_one_this_script_reads(self):
        with contextlib.redirect_stderr(io.StringIO()) as said:
            plans = interpretability_page.plans(ROOT)
        self.assertEqual(said.getvalue(), "")
        self.assertNotIn("about", plans)
        everyone = plans["targets"]["all"]
        self.assertEqual(everyone["seats"], sum(counted["seats"] for name, counted in plans["targets"].items() if name != "all"))
        self.assertEqual(everyone["wins"], plans["games"])
        # Apart for each set of victories the batch was dealt, or as one.
        sets = plans.get("sets") or {"every set": {"games": plans["games"], "targets": plans["targets"]}}
        self.assertEqual(sum(held["games"] for held in sets.values()), plans["games"])
        self.assertEqual("playing" in everyone, "sets" not in plans)
        kinds = [(f"{off}: {name}", counted) for off, held in sets.items() for name, counted in held["targets"].items()]
        self.assertEqual(sum(counted["seats"] for name, counted in kinds if name.endswith(": all")), everyone["seats"])
        for name, counted in kinds:
            self.assertEqual(len(counted["playing"]), interpretability_page.TURNS // interpretability_page.SPAN)
            self.assertEqual(set(counted["posture"]), set(interpretability_page.POSTURES), name)
            self.assertEqual(sum(counted["won_by"].values()), counted["wins"], name)
            for column, playing in enumerate(counted["playing"]):
                self.assertEqual(sum(counted["posture"][p][column] for p in interpretability_page.POSTURES), playing, name)
        # By how far through the game: fifty parts, each counting every seat
        # that played through it once, the postures making up the whole.
        for name, counted in kinds:
            through = counted["through"]
            self.assertEqual(len(through["playing"]), interpretability_page.THROUGH, name)
            self.assertEqual(set(through["posture"]), set(interpretability_page.POSTURES), name)
            # Every seat, but for the one in thousands knocked out before its
            # first city stood: it counts for the turns it lived. A plan in one
            # set of victories has some 2,500 seats, so chance alone gives a
            # few of the 24 such groups three or four of them: until 2026-12-27
            # one in a thousand was the most, and 4 of 16 batches were refused.
            self.assertLessEqual(counted["seats"] - through["playing"][0], 6 + counted["seats"] / 1000, name)
            self.assertTrue(all(0 < playing <= counted["seats"] for playing in through["playing"]), name)
            for part, playing in enumerate(through["playing"]):
                self.assertAlmostEqual(sum(through["posture"][p][part] for p in interpretability_page.POSTURES), playing, delta=0.5)
        # Its report tells the same seats apart by the victories allowed.
        for name in [name for name in interpretability_page.TARGETS if name in plans["targets"]]:
            for key in ("seats", "wins"):
                self.assertEqual(sum(held["targets"][name][key] for held in plans["rules"].values()), plans["targets"][name][key], (name, key))
        self.assertNotIn("targets", plans["before"])
        # The page works its sentence out of the seats picked: written by
        # hand it stood over the Religious seats too, who open on Religion.
        self.assertNotIn("Most seats open on Expansion", PAGE)
        self.assertIn("answer(axis.say, phases(counts, axis));", SCRIPT)
        first = next(iter(sets.values())) if "none" not in sets else sets["none"]
        faith, everyone = first["targets"]["religious"], first["targets"]["all"]
        self.assertGreater(faith["posture"]["religion"][0], faith["posture"]["expansion"][0])
        # The page's sentence about the chart, said of the snapshot it draws.
        share = lambda column: everyone["posture"]["expansion"][column] / everyone["playing"][column]
        self.assertGreater(share(0), 0.5)
        self.assertLess(share(29), share(19))
        # The page said until 2026-11-24 that a Culture seat gives up science
        # for culture. The sentence went with most of the page's words
        # (operator: "there is too much text on pages, particualrly home/ and
        # charts/"); the small charts still show it, of this snapshot.
        culture, science = first["targets"]["culture"]["marks"], first["targets"]["science"]["marks"]
        self.assertGreater(culture["culture"][5], science["culture"][5])
        self.assertLess(culture["science"][5], science["science"][5])
        self.assertNotIn("gives up science for culture", PAGE)

    def test_a_refresh_keeps_what_the_batch_before_it_won(self):
        with tempfile.TemporaryDirectory() as tmp:
            root, out = pathlib.Path(tmp) / "batches", pathlib.Path(tmp) / "plans.json"
            root.mkdir()

            def take() -> dict:
                with contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(interpretability_page.main(["", "--self-play", str(root), str(out)]), 0)
                return json.loads(out.read_text(encoding="utf-8"))

            batch(root, "20261120T000000Z-aaaa", [seat(1, 0, "science", [point(1, "expansion")])])
            self.assertNotIn("history", take())
            batch(root, "20261121T000000Z-bbbb", [seat(1, 0, "culture", [point(1, "culture")]), seat(2, 0, "culture", [point(1, "culture")])])
            # Taken twice from one batch it is still the batch before that is kept.
            for _ in range(2):
                taken = take()
                self.assertEqual((taken["batch"], [past["batch"] for past in taken["history"]]), ("20261121T000000Z-bbbb", ["20261120T000000Z-aaaa"]))
                self.assertEqual([taken["history"][0]["targets"][name]["seats"] for name in ("all", "science", "culture")], [1, 1, 0])
                self.assertEqual(out.read_text(encoding="utf-8"), interpretability_page.written(taken))
            # An older batch that lands second changes nothing.
            held = out.read_text(encoding="utf-8")
            shutil.rmtree(root / "20261121T000000Z-bbbb")
            self.assertEqual(take(), json.loads(held))
            # A batch a day: one is remembered a week or more after the last,
            # and the page compares with the newest a week or more old.
            for day in range(22, 31):
                batch(root, f"202611{day}T000000Z-cccc", [seat(day, 0, "science", [point(1, "expansion")])])
                taken = take()
            self.assertEqual([past["began"] for past in taken["history"]], ["2026-11-20", "2026-11-27"])
            self.assertEqual(interpretability_page.compared(taken["history"], "2026-11-30")["began"], "2026-11-20")
            self.assertEqual(interpretability_page.compared(taken["history"], "2026-12-04")["began"], "2026-11-27")
            self.assertEqual(interpretability_page.compared(taken["history"], "2026-11-21")["began"], "2026-11-20")
            self.assertIsNone(interpretability_page.compared([], "2026-11-21"))

    def test_a_batch_s_wins_are_kept_apart_by_the_victories_its_games_allowed(self):
        targets = {name: {"seats": 6, "wins": 1, "won_by": {"science": 1}, "playing": []} for name in interpretability_page.TARGETS}
        kinds = lambda name: {aim: {"seats": 3, "wins": 1, "win": 1 / 3, "won_by": {name: 1}} for aim in interpretability_page.TARGETS}
        dealt = {"profile": {"victory_mask": "cycle:none,diplomatic"},
                 "endings": {"by_mask_target": {"none": kinds("diplomatic"), "diplomatic": kinds("science")}}}
        whole = {"profile": {"victory_mask": ""}, "endings": {"by_kind": {"science": {"games": 7, "share": 1}}}}
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / interpretability_page.REPORTS).mkdir(parents=True)
            for batch_, report in (("20261222T000000Z-aaaa", dealt), ("20261211T000000Z-bbbb", whole), ("20260824T000000Z-cccc", {"profile": {}})):
                (root / interpretability_page.REPORTS / f"2026-12-23-standard-6-total-seats-{batch_}.json").write_text(json.dumps(report), encoding="utf-8")
            sets = interpretability_page.allowed(root, "20261222T000000Z-aaaa", targets)
            each = len(interpretability_page.TARGETS)
            self.assertEqual({name: held["ends"] for name, held in sets.items()}, {
                "none": {**dict.fromkeys(interpretability_page.VICTORIES, 0), "diplomatic": each},
                "diplomatic": {**dict.fromkeys(interpretability_page.VICTORIES, 0), "science": each}})
            self.assertEqual(sets["diplomatic"]["targets"]["score"], {"seats": 3, "wins": 1, "won_by": {"science": 1}})
            # Every victory on: the snapshot's own seats are that one set's.
            one = interpretability_page.allowed(root, "20261211T000000Z-bbbb", targets)
            self.assertEqual((list(one), one["none"]["ends"]["science"]), (["none"], 7))
            self.assertEqual(one["none"]["targets"]["culture"], {"seats": 6, "wins": 1, "won_by": {"science": 1}})
            # A report that does not say, and none at all.
            for batch_ in ("20260824T000000Z-cccc", "20261225T000000Z-dddd"):
                self.assertIsNone(interpretability_page.allowed(root, batch_, targets))

    def test_a_snapshot_taken_with_another_span_is_not_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "data" / "interpretability").mkdir(parents=True)
            taken = json.loads((ROOT / interpretability_page.PLANS).read_text(encoding="utf-8"))
            for wrong in ({"span": 10}, {"through": 20}, {"through": None}):
                (root / interpretability_page.PLANS).write_text(json.dumps({**taken, **wrong}), encoding="utf-8")
                with contextlib.redirect_stderr(io.StringIO()) as said:
                    self.assertIsNone(interpretability_page.plans(root), wrong)
                self.assertIn("rebuild it", said.getvalue())


class ThePage(unittest.TestCase):
    def test_the_record_is_written_into_the_slot_and_cannot_close_it(self):
        self.assertIn('<script type="application/json" id="interpretability-data">null</script>', PAGE)
        filled = interpretability_page.fill(PAGE, {"genes": {"rows": [["x", 1, 0.5, 60.0, "</script><b>"]]}})
        slot = interpretability_page.SLOT.search(filled)[2]
        self.assertNotIn("<", slot)
        self.assertEqual(json.loads(slot)["genes"]["rows"][0][4], "</script><b>")
        self.assertIsNone(interpretability_page.fill("<p>no slot</p>", {}))
        # A copy with no figures says so, and the record stays hidden.
        self.assertIn('<p class="res-empty" id="int-empty">This copy of the page has no figures.', PAGE)
        self.assertIn('<div class="res-record" id="int-record" hidden>', PAGE)

    def test_this_trees_record_has_its_three_parts(self):
        with contextlib.redirect_stderr(io.StringIO()):
            record = interpretability_page.interpretability(ROOT)
        self.assertEqual(sorted(key for key, value in record.items() if value), ["genes", "plans", "turn"])
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()):
            self.assertIsNone(interpretability_page.interpretability(pathlib.Path(tmp)))

    def test_the_plan_is_drawn_by_turn_and_by_how_far_through_the_game(self):
        # The second chart stands under the first pair, hidden until the
        # snapshot is seen to have counted it, and is drawn by the one
        # function that draws the first, by its own axis.
        self.assertIn('<div class="res-kind" id="int-through" hidden>', MARKUP)
        self.assertIn('<h3 class="res-kind-title">What the turn is for, by how far through the game</h3>', MARKUP)
        self.assertLess(MARKUP.index('id="int-posture-plot"'), MARKUP.index('id="int-through-plot"'))
        self.assertIn('const drawPostures = () => { drawPosture("turn"); if (throughShown) drawPosture("through"); };', SCRIPT)
        self.assertIn('title: (group) => "How far through its game · a column is " + +(STEP * group).toFixed(1) + "%"', SCRIPT)
        self.assertNotIn("drawPosture();", SCRIPT)

    def test_the_script_draws_from_data_never_markup(self):
        self.assertNotIn("innerHTML", SCRIPT)
        self.assertNotIn("insertAdjacentHTML", SCRIPT)
        self.assertNotIn("document.write", SCRIPT)

    def test_every_name_the_snapshot_can_hold_has_its_colour_and_its_words(self):
        for posture in interpretability_page.POSTURES:
            self.assertIn(f"--p-{posture}: #", PAGE)
            self.assertRegex(SCRIPT, rf'\b{posture}: \["')
        for victory in interpretability_page.VICTORIES + ["civvis"]:
            self.assertIn(f"--v-{victory}: #", PAGE)
        for kind in interpretability_page.KIND_ORDER:
            self.assertIn(f"--k-{kind}: #", PAGE)
            self.assertIn(f".k-{kind} {{ background: var(--k-{kind}); }}", PAGE)
            self.assertRegex(SCRIPT, rf'\b{kind}: \["')
        for target in interpretability_page.TARGETS:
            self.assertRegex(SCRIPT, rf'\b{target}: "')
        for measure in interpretability_page.MEASURES:
            self.assertRegex(SCRIPT, rf'\b{measure}: "')


class TheCongressTrial(unittest.TestCase):
    def test_only_the_deals_both_logs_finished_are_counted(self):
        def log(path: pathlib.Path, games: dict) -> pathlib.Path:
            rows = [{"kind": "header", "genes": []}, *({"seed": deal, "seat": seat, "victory": won} for deal, (won, seats) in games.items() for seat in range(seats))]
            path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
            return path
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()):
            root = pathlib.Path(tmp)
            moving = log(root / "on.jsonl", {7: ("diplomatic", 6), 8: ("diplomatic", 6), 9: ("culture", 6), 10: ("science", 6), 11: ("science", 4)})
            still = log(root / "off.jsonl", {7: ("science", 6), 8: ("diplomatic", 6), 9: ("culture", 6), 11: ("diplomatic", 6)})
            out = root / interpretability_page.VOTES
            out.parent.mkdir(parents=True)
            self.assertEqual(interpretability_page.main(["", "--votes", str(moving), str(still), "abc1234", str(out)]), 0)
            held = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual((held["games"], held["first_seed"], held["commit"]), (3, 7, "abc1234"))
            self.assertEqual({way: {name: n for name, n in held[way].items() if n} for way in ("moving", "still")},
                             {"moving": {"diplomatic": 2, "culture": 1}, "still": {"science": 1, "diplomatic": 1, "culture": 1}})
            told = {"since": "2026-12-15", "moving": [2, 3], "still": [1, 3]}
            by = lambda diplomatic: {"science": 100 - diplomatic, "diplomatic": diplomatic}
            says = lambda *played, at=root: interpretability_page.votes(at, list(played))
            self.assertEqual(says(("2026-12-10", by(30)), ("2026-12-15", by(90))), told)
            # A batch from before the votes moved is not explained by it.
            self.assertIsNone(says(("2026-12-14", by(90))))
            self.assertIsNone(says())
            self.assertIsNone(says(("2026-12-20", by(90)), at=root / "none"))
            # From the day they stopped the endings say which build a batch is
            # of: here nearer two in three, or one in three.
            self.assertEqual(says(("2026-12-23", by(20)), ("2026-12-24", by(90)), ("2026-12-25", by(60))), told)
            self.assertEqual(says(("2026-12-24", by(90)), ("2026-12-25", by(35)), ("2026-12-26", by(30))), {**told, "until": "2026-12-25"})
            self.assertEqual(says(("2026-12-20", {}), ("2026-12-24", by(35))), {**told, "until": "2026-12-24"})
            # Long after, no day drawn moved them, and there is no step.
            self.assertIsNone(says(("2026-12-25", by(35)), ("2027-01-02", by(30))))

    def test_this_trees_trial_is_whole(self):
        held = json.loads((ROOT / interpretability_page.VOTES).read_text(encoding="utf-8"))
        self.assertEqual((held["since"], held["until"]), (interpretability_page.VOTES_SINCE, interpretability_page.VOTES_UNTIL))
        self.assertGreaterEqual(held["games"], 100)
        for way in ("moving", "still"):
            self.assertEqual((list(held[way]), sum(held[way].values())), (interpretability_page.VICTORIES, held["games"]), way)


class Drawn(unittest.TestCase):
    """The page in a browser, on made plans and a made pool of rules:
    two hundred that read what chance would give, two that help, one that
    hurts."""

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-interpretability-"))
        cls.chrome = None
        with contextlib.redirect_stderr(io.StringIO()):
            record = interpretability_page.interpretability(ROOT)
        cls.plans = record["plans"] = made_plans()
        normal = statistics.NormalDist(0, 0.2)
        # The rules that do nothing are the wars; one in ten is not sorted yet.
        idle = [[f"idle-{i}", i % 2, round(normal.inv_cdf((i + 0.5) / 200), 2), 50.0, "", 0.2, -1 if i % 20 in (0, 19) else 1] for i in range(200)]
        rows = [["helps-most", 1, 3.0, 100.0, "It helps.", 0.2, 0], ["helps-too", 1, 1.2, 100.0, "", 0.2, 0], ["hurts", 0, -0.9, 0.0, "", 0.2, 0], *idle]
        # Three worth something else where Diplomatic is allowed, one of them
        # on either side of nought; the one that hurts is the same in both.
        rows, priced = interpretability_page.depending(rows, {"helps-most": [5.0, 0.2, 2.0, 0.1], "helps-too": [-1.0, 0.2, 2.5, 0.1], "hurts": [-0.9, 0.2, -0.8, 0.1],
                                                              "idle-0": [0.0, 0.2, 1.5, 0.1], "idle-1": [0.8, 0.2, 0.0, 0.1], "retired": [9.0, 0.1, 0.0, 0.1]}, 3.66)
        record["genes"] = {"apart": {"from": "2026-12-17", "to": "2026-12-23", "games": [1000, 2000], "priced": priced}, "seats": 180000, "on": sum(row[1] for row in rows), "bar": 3.66, "subjects": ["Settling", "War and army", "Religion"], "rows": rows}
        cls.record = record
        page = cls.stage / "index.html"
        page.write_text(interpretability_page.fill(PAGE, record), encoding="utf-8")
        cls.address = page.as_uri()
        if not chrome_installed():
            return
        cls.chrome = Chrome("interpretability", "--disable-gpu", "--window-size=1440,1200")
        cls.dev = cls.chrome.dev
        cls.dev.call("Page.enable")
        cls.dev.call("Runtime.enable")

    @classmethod
    def tearDownClass(cls):
        if cls.chrome:
            cls.chrome.close()
        shutil.rmtree(cls.stage, ignore_errors=True)

    def opened(self, width: int, page: str | None = None) -> None:
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride",
                      {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        # An address of its own, so that the page before it is never read.
        address = f"{page or self.address}?{time.time()}"
        self.dev.call("Page.navigate", {"url": address})
        ready = "document.readyState === 'complete' && location.href === %s && !!document.querySelector('#int-genes-plot svg')" % json.dumps(address)
        deadline = time.time() + 20
        while time.time() < deadline:
            try:
                if self.dev.evaluate(ready):
                    return
            except Exception:  # noqa: BLE001 - the page may be between two documents
                pass
            time.sleep(0.1)
        self.fail(f"the page never drew its rules ({self.dev.console[-5:]})")

    def read(self, expression: str):
        return self.dev.evaluate(expression)

    def test_the_rules_are_drawn_after_the_page_s_first_picture(self):
        # 1,400 of the page's 2,900 elements, 2,250 px down: the page waited
        # for them, and with a timer in place of the picture it still did.
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        watch = self.dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": """window.look = () => ["#int-turn *", "#int-genes-plot svg", "#int-genes-best tbody tr", "#int-genes-worst tbody tr", "#int-subjects > *", "#int-apart > *"]
            .map((all) => document.querySelectorAll(all).length);
          addEventListener("DOMContentLoaded", () => requestAnimationFrame(() => setTimeout(() => { window.first = look(); })));"""})
        self.addCleanup(self.dev.call, "Page.removeScriptToEvaluateOnNewDocument", {"identifier": watch["identifier"]})

        def seen(at: str) -> tuple:
            self.dev.call("Page.navigate", {"url": "about:blank"})
            pages_draw_test.opened(self.dev, self.address + at, 1440)
            until = time.time() + 10
            while time.time() < until and not self.dev.evaluate("!!window.first"):
                time.sleep(0.02)
            return self.dev.evaluate("window.first"), self.dev.evaluate("look()")

        first, after = seen("")
        self.assertGreater(min(after), 0, after)
        self.assertEqual(first, [after[0], 0, 0, 0, 0, 0])
        # A link into the page lands where its part will stay.
        self.assertEqual(seen("#int-apart-box"), (after, after))

    def test_the_rules_clear_of_chance_are_counted_named_and_stand_in_the_plot(self):
        for width in (1440, 390):
            self.opened(width)
            self.assertEqual(self.read("document.getElementById('int-genes-say').textContent"),
                             "2 rules clearly add wins and 1 clearly costs them. The other 200 are too near zero to tell, one by one, "
                             "from rules that do nothing. Half of the rules are known to ±0.39 points or better.")
            drawn = json.loads(self.read("""JSON.stringify((() => {
                const root = document.querySelector("#int-genes-plot svg"), box = root.getBoundingClientRect();
                const of = (node) => { const r = node.getBoundingClientRect(); return [r.left - box.left, r.top - box.top, r.right - box.left, r.bottom - box.top]; };
                return { wide: box.width, base: box.height - 40, dots: [...root.querySelectorAll('circle:not([fill="none"])')].map(of),
                         names: [...root.querySelectorAll(".int-mark-name")].map((n) => [n.textContent, ...of(n)]), hill: of(root.querySelector(".int-hill")) };
            })())"""))
            self.assertEqual(len(drawn["dots"]), 203, width)
            for left, top, right, bottom in [*drawn["dots"], drawn["hill"]]:
                self.assertTrue(-1 <= left and right <= drawn["wide"] + 1 and top >= 0 and bottom <= drawn["base"] + 2, (width, left, top, right, bottom))
            names = {name: box for name, *box in drawn["names"]}
            self.assertEqual(set(names), {"helps-most", "helps-too", "hurts"}, width)
            boxes = list(names.values())
            for i, one in enumerate(boxes):
                self.assertTrue(0 <= one[0] and one[2] <= drawn["wide"], (width, one))
                for other in boxes[i + 1:]:
                    self.assertFalse(one[0] < other[2] and other[0] < one[2] and one[1] < other[3] and other[1] < one[3], (width, one, other))
            # Rules that do nothing pile up to the hill drawn for them.
            pile = min(top for left, top, right, bottom in drawn["dots"])
            self.assertAlmostEqual(drawn["base"] - pile, drawn["base"] - drawn["hill"][1], delta=0.25 * drawn["base"])

    def test_rules_known_well_stay_in_the_plot_and_say_what_they_were_read_off(self):
        """Known to 0.15 points and not 0.40, 700 rules that do nothing pile
        2.5 times as high: on a phone the hill ran up through the filters."""
        normal = statistics.NormalDist(0, 0.075)
        idle = [[f"idle-{i}", i % 2, round(normal.inv_cdf((i + 0.5) / 700), 3), 50.0, "", 0.075, 0] for i in range(700)]
        # One rule its batches disagree about.
        rows = [["best", 1, 5.6, 100.0, "", 0.1, 0], ["unsettled", 1, 0.4, 80.0, "", 0.5, 0], *idle, ["worse", 0, -0.7, 0.0, "", 0.075, 0], ["worst", 0, -0.9, 0.0, "", 0.075, 0]]
        for on, ends in ((0, " (both are switched off)."), (1, " (all but one of those 2 are switched off).")):
            made = [[*row[:1], on if row[0] == "worst" else row[1], *row[2:]] for row in rows]
            page = self.stage / f"well-{on}.html"
            page.write_text(interpretability_page.fill(PAGE, {**self.record, "genes": {"seats": 1_230_234, "games": 205_039, "on": 352 + on, "bar": 4.0, "subjects": ["Settling"],
                                                                                       "rows": sorted(made, key=lambda row: -row[2])}}), encoding="utf-8")
            for width in (1440, 390, 320):
                self.opened(width, page.as_uri())
                seen = json.loads(self.read("""JSON.stringify((() => {
                    const root = document.querySelector("#int-genes-plot svg"), box = root.getBoundingClientRect(), hill = root.querySelector(".int-hill").getBoundingClientRect();
                    return { say: document.querySelector("#int-genes-say b").textContent, games: document.getElementById("int-genes-games").textContent,
                             hill: [hill.top - box.top, hill.width / box.width], top: Math.min(...[...root.querySelectorAll('circle:not([fill="none"])')].map((c) => c.getBoundingClientRect().top - box.top)) }; })())"""))
                self.assertEqual(seen["say"], "1 rule clearly adds wins and 2 clearly cost them" + ends, width)
                self.assertEqual(seen["games"], "The newest 205,039 games, which decide which rules are on.", width)
                self.assertGreaterEqual(seen["hill"][0], 0, width)
                self.assertGreaterEqual(seen["top"], 0, width)
                # And the hill is no line drawn out from its foot.
                self.assertLess(seen["hill"][1], 0.2, width)

    def test_the_strongest_rules_keep_their_names_where_names_are_long(self):
        # The names and worths of 2026-12-23. The first runs back over the
        # second's dot: the second-best rule of the page had no name on it.
        rows = [["lane-delegates-production-2", 1, 5.9], ["builders-work-through-raiders", 1, 4.77], ["production-first", 1, 3.92],
                ["diplo-seat-wonder-claim", 1, 3.8], ["settler-never-idles", 1, 2.4], ["stalled-conquest-takes-science", 1, 2.05],
                ["adaptive-early-victory", 1, 1.77], ["gold-buys-the-production-tile", 1, 1.65], ["diplo-seat-statue-is-the-finisher", 0, -1.07]]
        rows = [[name, on, worth, 100.0 if worth > 0 else 0.0, "", 0.2, 0] for name, on, worth in rows]
        idle = [row for row in self.record["genes"]["rows"] if row[0].startswith("idle-")]
        made = sorted([*rows, *(row[:7] for row in idle)], key=lambda row: -row[2])
        page = self.stage / "long.html"
        page.write_text(interpretability_page.fill(PAGE, {**self.record, "genes": {**{key: value for key, value in self.record["genes"].items() if key != "apart"}, "rows": made}}), encoding="utf-8")
        ranked = [row[0] for row in rows]
        for width, least in ((1440, 9), (820, 9), (390, 5), (360, 4)):
            self.opened(width, page.as_uri())
            drawn = json.loads(self.read("""JSON.stringify((() => {
                const root = document.querySelector("#int-genes-plot svg"), box = root.getBoundingClientRect();
                const of = (node) => { const r = node.getBoundingClientRect(); return [r.left - box.left, r.top - box.top, r.right - box.left, r.bottom - box.top]; };
                return { wide: box.width, dots: [...root.querySelectorAll('circle:not([fill="none"])')].map(of), staffs: [...root.querySelectorAll(".int-flag")].map(of),
                         names: [...root.querySelectorAll(".int-mark-name")].map((n) => [n.textContent, ...of(n)]) };
            })())"""))
            names = {name: box for name, *box in drawn["names"]}
            self.assertGreaterEqual(len(names), least, (width, sorted(names)))
            self.assertEqual(len(drawn["staffs"]), len(names), width)
            for name in (ranked[0], ranked[1], ranked[-1]):
                self.assertIn(name, names, width)
            for name, box in names.items():
                self.assertTrue(0 <= box[0] and box[2] <= drawn["wide"] and box[1] >= 0, (width, name, box))
                under = [*drawn["dots"], *drawn["staffs"], *(other for key, other in names.items() if key != name)]
                self.assertEqual([other for other in under if box[0] < other[2] - 1 and other[0] + 1 < box[2] and box[1] + 2 < other[3] and other[1] < box[3] - 2], [], (width, name, box))

    def test_rules_nobody_has_sorted_are_never_the_first_kind(self):
        """2026-12-24: "Other", two rules about one wonder, stood over every
        subject on "What kind of rule wins games"."""
        rows = [[*row[:2], 2.0, *row[3:]] if row[6] < 0 else row for row in self.record["genes"]["rows"]]
        page = self.stage / "unsorted.html"
        page.write_text(interpretability_page.fill(PAGE, {**self.record, "genes": {**self.record["genes"], "rows": rows}}), encoding="utf-8")
        self.opened(1440, page.as_uri())
        self.assertEqual(json.loads(self.read("JSON.stringify([...document.querySelectorAll('.int-subject')].map((row) => [row.querySelector('.int-subject-name').textContent, row.querySelector('b').textContent.slice(0, 5)]))")),
                         [["Settling3 rules", "+1.10"], ["War and army180 rules", "0.00\u00b1"], ["Other20 rules", "+2.00"]])
        # Told in words: no test's letter, no "regime".
        self.assertNotRegex(PAGE, r"P\((helps|hurts)\)|Regime")

    def test_a_subject_is_the_average_of_its_rules_on_its_range(self):
        for width in (1440, 390):
            self.opened(width)
            # Settling: (3 + 1.2 - 0.9) / 3 = +1.10; between-rule spread across
            # [3.0, 1.2, -0.9] widens the empirical SE to 1.127 (±2.21), so 3
            # heterogeneous rules are honestly unclear. War: 180 rules about 0.
            self.assertEqual(self.read("document.getElementById('int-subjects-say').textContent"),
                             "A rule about growing the empire is worth +1.10 ±2.21 win-rate points on average; one about war or taking cities, 0.00 ±0.03.")
            rows = json.loads(self.read("""JSON.stringify([...document.querySelectorAll(".int-subject")].map((row) => {
                const wide = row.querySelector(".int-subject-track").getBoundingClientRect();
                const of = (name) => { const r = row.querySelector(name).getBoundingClientRect(); return [r.left - wide.left, r.right - wide.left]; };
                const dot = of(".int-subject-dot");
                return { name: row.querySelector(".int-subject-name").textContent, figure: row.querySelector("b").textContent, unclear: row.classList.contains("is-unclear"),
                         wide: wide.width, zero: of(".int-subject-zero")[0], range: of(".int-subject-range"), dot: (dot[0] + dot[1]) / 2, out: row.scrollWidth > row.clientWidth + 1 };
            }))"""))
            self.assertEqual([(row["name"], row["figure"], row["unclear"], row["out"]) for row in rows],
                             [("Settling3 rules", "+1.10±2.21", True, False), ("War and army180 rules", "0.00±0.03", True, False), ("Other20 rules", "0.00±0.10", True, False)], width)
            per = (rows[0]["dot"] - rows[0]["zero"]) / 1.1
            self.assertGreater(per, 20, width)
            for row, worth, margin in ((rows[0], 1.1, 2.209), (rows[1], 0.0, 0.029)):
                self.assertAlmostEqual(row["dot"], row["zero"] + worth * per, delta=1.5)
                self.assertAlmostEqual(row["range"][1] - row["range"][0], 2 * margin * per, delta=1.5)
                self.assertTrue(-1 <= row["range"][0] and row["range"][1] <= row["wide"] + 1, (width, row))

    def test_the_rules_that_depend_on_the_diplomatic_victory_are_told_and_drawn(self):
        for width in (1440, 360):
            self.opened(width)
            said, rows = json.loads(self.read("""JSON.stringify([document.getElementById("int-apart-say").textContent, [...document.querySelectorAll(".int-apart")].map((row) => {
                const wide = row.querySelector(".int-subject-track").getBoundingClientRect();
                const mid = (node) => { const r = node.getBoundingClientRect(); return (r.left + r.right) / 2 - wide.left; };
                const [off, allowed] = row.querySelectorAll(".int-subject-dot");
                return [row.querySelector("code").textContent, row.querySelector(".int-apart-figures").textContent, mid(row.querySelector(".int-subject-zero")), mid(allowed), mid(off), row.scrollWidth > row.clientWidth + 1];
            })])"""))
            self.assertEqual(said, "What 3 of 5 rules are worth depends on whether a Diplomatic victory is allowed. 1 helps in one kind of game and costs wins in the other.")
            # The widest apart first.
            self.assertEqual([(name, figures, out) for name, figures, *_, out in rows],
                             [("helps-too", "\u22121.00 / +2.50", False), ("helps-most", "+5.00 / +2.00", False), ("idle-0", "0.00 / +1.50", False)], width)
            per = (rows[1][3] - rows[1][2]) / 5
            self.assertGreater(per, 15, width)
            for (_, _, zero, allowed, off, _), (a, b) in zip(rows, ((-1, 2.5), (5, 2), (0, 1.5))):
                self.assertAlmostEqual(allowed, zero + a * per, delta=1.5)
                self.assertAlmostEqual(off, zero + b * per, delta=1.5)
        self.assertTrue(self.read("document.getElementById('int-apart-more').hidden"))

    def test_three_mask_apart_keyboard_tooltip_and_filter_reuse(self):
        rows = [
            ["helps-most", 1, 3.0, 100.0, "It helps.", 0.2, 0],
            ["rel-rule", 1, 0.5, 80.0, "Religious only.", 0.2, 2],
            *self.record["genes"]["rows"][3:40],
        ]
        rows = [row[:7] for row in rows]
        rows, priced = interpretability_page.depending(
            rows,
            {
                "helps-most": [5.0, 0.2, 1.5, 0.2, 2.5, 0.2],
                "rel-rule": [0.0, 0.2, -2.2, 0.2, 0.0, 0.2],
            },
            3.66,
        )
        rec = {
            **self.record,
            "genes": {
                **self.record["genes"],
                "apart": {
                    "from": "2026-12-17",
                    "to": "2026-12-23",
                    "masks": ["none", "diplomatic", "diplomatic+religious"],
                    "games": [1000, 1000, 1000],
                    "priced": priced,
                },
                "rows": rows,
            },
        }
        page = self.stage / "three-mask.html"
        page.write_text(interpretability_page.fill(PAGE, rec), encoding="utf-8")
        for width in (1440, 360):
            self.opened(width, page.as_uri())
            info = json.loads(self.read("""JSON.stringify({
                title: document.getElementById("int-apart-title").textContent,
                keys: document.querySelectorAll("#int-apart-key li").length,
                rows: [...document.querySelectorAll(".int-apart")].map((row) => ({
                    code: row.querySelector("code").textContent,
                    dots: row.querySelectorAll(".int-subject-dot").length,
                    out: row.scrollWidth > row.clientWidth + 1,
                })),
            })"""))
            self.assertEqual(info["title"], "The rules that depend on which victories are on")
            self.assertEqual(info["keys"], 3)
            self.assertEqual([(r["code"], r["dots"], r["out"]) for r in info["rows"]],
                             [("helps-most", 3, False), ("rel-rule", 3, False)], width)
        # Clicking On/Off reuses the existing SVG instead of rebuilding every dot,
        # and keyboard navigation places the tooltip at finite pixel coordinates.
        check = json.loads(self.read("""JSON.stringify((() => {
            const svgBefore = document.querySelector("#int-genes-plot svg");
            document.querySelector('#int-genes-tools button[data-status="on"]').click();
            const svgAfter = document.querySelector("#int-genes-plot svg");
            svgAfter.focus();
            svgAfter.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
            const tip = document.getElementById("int-tip");
            return {
                sameSvg: svgBefore === svgAfter,
                tipHidden: tip.hidden,
                left: tip.style.left,
                top: tip.style.top,
            };
        })())"""))
        self.assertTrue(check["sameSvg"])
        self.assertFalse(check["tipHidden"])
        self.assertRegex(check["left"], r"^\d+(\.\d+)?px$")
        self.assertRegex(check["top"], r"^\d+(\.\d+)?px$")

    def test_the_rules_are_ranked_by_the_games_of_the_victories_picked(self):
        # Operator 2026-12-24, asked how the rules should be ranked: "Let the
        # reader pick". Averaged over the sets, the first rule cost wins with
        # every victory allowed.
        named = [["turns", 1, 3.0, 100.0, "It turns.", 0.1, 0], ["steady", 1, 1.0, 100.0, "", 0.1, 0], ["quiet", 0, 0.0, 50.0, "", 0.1, 1], ["unpriced", 0, 0.3, 99.9, "", 0.1, 1]]
        held = {"turns": [-0.8, 0.1, 6.0, 0.1, 4.0, 0.1], "steady": [1.0, 0.1, 1.0, 0.1, 1.0, 0.1], "quiet": [0.1, 0.1, 0.0, 0.1, -0.1, 0.1]}
        rows, priced = interpretability_page.depending(named, held, 4.0)
        self.assertEqual([row[0] for row in rows if len(row) > 7], ["turns"])
        split = {"from": "2026-12-17", "to": "2026-12-23", "masks": ["none", "diplomatic", "diplomatic+religious"], "games": [1000, 2000, 3000],
                 "priced": priced, "bar": 4.0, "each": [None if len(row) > 7 else held.get(row[0]) for row in rows]}
        page = self.stage / "sets.html"
        page.write_text(interpretability_page.fill(PAGE, {**self.record, "genes": {**self.record["genes"], "games": 5000, "bar": 4.0, "apart": split, "rows": rows}}), encoding="utf-8")
        look = """JSON.stringify([document.getElementById("int-genes-games").textContent, document.querySelector("#int-genes-say b").textContent,
            [...document.querySelectorAll("#int-genes-best tbody tr")].map((r) => [r.querySelector("code").textContent, r.cells[1].textContent, r.cells[2].textContent]),
            document.querySelectorAll("#int-genes-plot svg").length, [...document.querySelectorAll("#int-genes-control button")].map((b) => b.getAttribute("aria-pressed")).indexOf("true"),
            document.querySelectorAll(".int-apart").length, document.documentElement.scrollWidth - document.documentElement.clientWidth])"""
        pick = "document.querySelectorAll('#int-genes-control button')[%d].click()"
        for width in (1440, 390):
            self.opened(width, page.as_uri())
            self.assertEqual(json.loads(self.read("JSON.stringify([...document.querySelectorAll('#int-genes-control button')].map((b) => b.textContent))")),
                             ["All games", "Every victory", "Diplomatic off", "Diplomatic and Religious off"])
            opened = json.loads(self.read(look))
            self.assertEqual(opened[:2], ["The newest 5,000 games, which decide which rules are on.", "2 rules clearly add wins and 0 clearly cost them."])
            self.assertEqual([name for name, *_ in opened[2]], ["turns", "steady", "unpriced", "quiet"])
            self.assertEqual(opened[3:], [1, 0, 1, 0])
            # A rule no batch priced under the sets is in none of them.
            self.read(pick % 1)
            games, said, best, *rest = json.loads(self.read(look))
            self.assertEqual(games, "The 1,000 games with every victory allowed, Dec 17 to Dec 23.")
            self.assertEqual(said, "1 rule clearly adds wins and 1 clearly costs them.")
            self.assertEqual(best, [["steady", "+1.00\u00b10.20", ">99.9%"], ["quiet", "+0.10\u00b10.20", "84.1%"], ["turns", "\u22120.80\u00b10.20", "<0.1%"]])
            self.assertEqual(rest, [1, 1, 1, 0], width)
            self.read(pick % 2)
            self.assertEqual(json.loads(self.read(look))[2][0], ["turns", "+6.00\u00b10.20", ">99.9%"])
            # The one that helps under one set and costs under another says so,
            # wherever it is listed, and only that one.
            self.assertEqual(json.loads(self.read("JSON.stringify([...new Set([...document.querySelectorAll('.int-turned')].map((n) => n.closest('tr').querySelector('code').textContent + ': ' + n.textContent))])")),
                             ["turns: Changes sign: \u22120.80 with every victory \u00b7 +6.00 Diplomatic off \u00b7 +4.00 both off"])
            self.read(pick % 0)
            self.assertEqual(json.loads(self.read(look)), opened)
        # A record that does not say which sets its games were dealt offers no pick.
        self.opened(1440)
        self.assertTrue(self.read("document.getElementById('int-genes-control').hidden"))

    def test_picking_a_subject_leaves_its_rules(self):
        self.opened(1440)
        look = """JSON.stringify([document.getElementById("int-genes-matches").hidden, [...document.querySelectorAll("#int-genes-filtered tbody code")].map((c) => c.textContent),
            [...document.querySelectorAll("#int-genes-plot svg circle")].filter((c) => c.getAttribute("fill-opacity") === "0.95").length,
            [...document.querySelectorAll(".int-subject")].map((b) => b.getAttribute("aria-pressed"))])"""
        self.read("document.querySelector('.int-subject').click()")
        self.assertEqual(json.loads(self.read(look)), [False, ["helps-most", "helps-too", "hurts"], 3, ["true", "false", "false"]])
        # Picked again, it is let go.
        self.read("document.querySelector('.int-subject').click()")
        hidden, _, lit, pressed = json.loads(self.read(look))
        self.assertEqual((hidden, lit, pressed), (True, 203, ["false", "false", "false"]))
        # Clicking the "Other" bucket filters down to the 20 uncategorized rules.
        self.read("document.querySelectorAll('.int-subject')[2].click()")
        other_hidden, _, other_lit, other_pressed = json.loads(self.read(look))
        self.assertEqual((other_hidden, other_lit, other_pressed), (False, 20, ["false", "false", "true"]))

    def test_the_tables_give_the_margin_and_say_what_is_clear(self):
        self.opened(1440)
        said = json.loads(self.read("""JSON.stringify(["best", "worst"].map((id) => [document.getElementById("int-genes-" + id + "-say").textContent,
            ...[...document.querySelector("#int-genes-" + id + " tbody tr").cells].map((cell) => cell.textContent)]))"""))
        self.assertEqual(said, [["2 of 8 are clear of chance.", "helps-mostIt helps.", "+3.00±0.39", ">99.9%", "on"],
                                ["1 of 8 is clear of chance.", "hurts", "−0.90±0.39", ">99.9%", "off"]])

    def test_the_plans_sentence_is_of_the_seats_picked(self):
        self.opened(1440)
        said = "document.getElementById('int-posture-say').textContent + '|' + document.getElementById('int-through-say').textContent"
        for target, by_turn, through in (
                ("civvis", "Expansion to turn 140, then Science.", "Expansion to 56% through, then Science."),
                ("religious", "Religion to turn 150, then Expansion.", "Religion to 60% through, then Expansion."),
                ("score", "Expansion throughout.", "Expansion throughout.")):
            self.read(f"""document.querySelector('#int-target button[data-target="{target}"]').click()""")
            self.assertEqual(self.read(said).split("|"), [f"Most of these players are on {told}" for told in (by_turn, through)], target)
        tips = json.loads(self.read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#int-target button')].map(b => [b.dataset.target, b.title])))"))
        for key, name in (("civvis", "JackOfAllTrades"), ("science", "MoonshotFactory"), ("culture", "CultureShock"),
                          ("diplomatic", "SwingVote"), ("religious", "LeapOfFaith"), ("domination", "SiegeTheDay")):
            if key in tips:
                self.assertIn(name, tips[key])
        self.assertIn('href="../../battle-civvis-ai-in-civ-6/#strategies"', PAGE)

    def test_the_phases_of_a_plan_are_told_in_order(self):
        # Religious seats open on Religion, turn to Expansion and come back:
        # the page said that most stay on Religion.
        self.opened(1440)
        source = SCRIPT[SCRIPT.index("      const phases = (counts, axis) => {"):SCRIPT.index("      const drawPosture = (kind")]
        axis = "{ from: (i) => i * 5 + 1, to: (i) => i * 5, when: (at) => 'turn ' + at, between: (a, b) => 'turn ' + a + ' to ' + b, end: (at) => 'By turn ' + at }"
        told = lambda **postures: self.read(
            "(() => { const POSTURES = ['expansion', 'science', 'religion'], POSTURE = { expansion: ['Expansion'], science: ['Science'], religion: ['Religion'] };"
            " const pct = (share) => Math.round(100 * share) + '%';" + source
            + f" return phases({{ playing: Array({len(next(iter(postures.values())))}).fill(100), posture: {json.dumps(postures)} }}, {axis}); }})()")
        most = "Most of these players are on "
        for postures, says in (
                ({"religion": [90, 80, 10, 10, 10, 80], "expansion": [10, 20, 90, 90, 90, 20]}, "Religion to turn 10, then Expansion to turn 25, then Religion."),
                # A gap in which no posture has half is no part of either.
                ({"expansion": [90, 90, 45, 30, 10, 10], "science": [0, 0, 35, 40, 80, 80], "religion": [10, 10, 20, 30, 10, 10]}, "Expansion to turn 10 and on Science from turn 21."),
                # A dip under half between two runs of one posture is none, if
                # two in five stay on it.
                ({"expansion": [90, 90, 45, 44, 60, 60], "science": [10, 10, 30, 30, 40, 40]}, "Expansion throughout."),
                ({"expansion": [90, 90, 30, 30, 60, 60], "science": [10, 10, 35, 35, 40, 40]}, "Expansion to turn 10 and again from turn 21."),
                # One column out of line is no phase.
                ({"expansion": [90, 90, 40, 90, 90, 90], "science": [10, 10, 60, 10, 10, 10]}, "Expansion throughout."),
                ({"expansion": [90, 90, 90, 40, 30, 30], "science": [0, 0, 0, 30, 45, 45], "religion": [10, 10, 10, 30, 25, 25]},
                 "Expansion to turn 15. By turn 30 no posture has half: Science leads, with 45%."),
                # A share that rounds to a half is not told as "50%" where none has it.
                ({"expansion": [90, 90, 90, 40, 30, 25], "science": [0, 0, 0, 30, 45, 49.6], "religion": [10, 10, 10, 30, 25, 25]},
                 "Expansion to turn 15. By turn 30 no posture has half: Science leads, with just under half.")):
            self.assertEqual(told(**postures), most + says)

    def test_the_whole_plan_follows_the_victories_allowed(self):
        # With the Diplomatic victory off its seats play for Science, and the
        # charts counted them with those that can win by it.
        self.opened(1440)
        said = lambda: [self.read(f"document.getElementById('int-{name}').textContent") for name in ("counted", "posture-say", "smalls-say")]
        self.assertTrue(self.read("document.getElementById('int-rules-control').compareDocumentPosition(document.getElementById('int-posture-plot')) & 4"))
        self.read("document.querySelector('#int-target [data-target=\"diplomatic\"]').click()")
        every = said()
        self.assertTrue(every[0].startswith("3,872 players told to aim for the Diplomatic victory · 34.2% won"), every)
        self.assertIn("then Diplomacy.", every[1])
        self.read("document.querySelector('#int-rules [data-rule=\"diplomatic\"]').click()")
        off = said()
        self.assertTrue(off[0].startswith("1,000 players told to aim for the Diplomatic victory, which these games do not allow · 16.7% won (167)"), off)
        self.assertIn("then Science.", off[1])
        self.assertNotEqual(every[2], off[2])
        self.read("document.querySelector('#int-target [data-target=\"all\"]').click()")
        self.assertTrue(said()[0].startswith("7,000 players in 1,166 Prince self-play games"), said())
        self.assertIn("Each chart counts one set at a time.", self.read("document.getElementById('int-plans-note').textContent"))

    def test_a_batch_whose_plans_are_not_apart_says_so_where_the_pick_stands(self):
        # The pick is of the wins alone, and stands over them.
        self.opened(1440)
        page = self.stage / "whole.html"
        page.write_text(interpretability_page.fill(PAGE, {**self.record, "plans": {key: value for key, value in self.plans.items() if key != "sets"}}), encoding="utf-8")
        self.addCleanup(setattr, self, "address", self.address)
        self.address = page.as_uri()
        self.opened(1440)
        self.assertEqual(self.read("document.querySelector('.int-aims').previousElementSibling.previousElementSibling.firstElementChild.id"), "int-rules-control")
        before = self.read("document.getElementById('int-posture-say').textContent")
        self.read("document.querySelector('#int-rules [data-rule=\"diplomatic\"]').click()")
        self.assertEqual(self.read("document.getElementById('int-posture-say').textContent"), before)
        self.assertEqual(self.read("document.querySelectorAll('#int-posture-plot svg').length"), 1)
        self.assertIn("The other charts count them together.", self.read("document.getElementById('int-plans-note').textContent"))

    def test_the_plan_s_charts_say_their_answers(self):
        # Each said what it counts, and left what it shows to the reader.
        self.opened(1440)
        said = lambda name: self.read(f"document.getElementById('{name}').textContent")
        targets = self.plans["targets"]
        rate = {aim: counted["wins"] / counted["seats"] for aim, counted in targets.items() if aim != "all"}
        words = {aim: "its own choice" if aim == "civvis" else aim.capitalize() for aim in rate}
        ranges = {}
        for aim, share in rate.items():
            n, z = targets[aim]["seats"], 1.96
            middle, half = share + z * z / (2 * n), z * (share * (1 - share) / n + z * z / (4 * n * n)) ** 0.5
            ranges[aim] = ((middle - half) / (1 + z * z / n), (middle + half) / (1 + z * z / n))
        order = sorted(rate, key=rate.get, reverse=True)
        listed = lambda held: ", ".join(held[:-1]) + " and " + held[-1]
        above = [words[aim] for aim in order if ranges[aim][0] > 1 / 6]
        below = [words[aim] for aim in order if ranges[aim][1] < 1 / 6]
        aims = said("int-aims-say")
        ends, held = (batch["rules"]["none"]["ends"] for batch in (self.plans, self.plans["before"]))
        top = max(ends, key=ends.get)
        self.assertEqual(top, "diplomatic")
        self.assertTrue(aims.startswith(
            f"{100 * ends[top] / sum(ends.values()):.0f}% of these games end in a Diplomatic victory, up from "
            f"{100 * held[top] / sum(held.values()):.0f}% in the games begun {said_day(self.plans['before']['began'])}. "
            f"Aims that win more than an even share, one in six: {listed(above)}. Aims that win less: {listed(below)}. "), aims)
        # The measure the kinds differ most in, at the last mark half the
        # seats of each still play: it read turn 225, where 8 in 100 did.
        marks = max(i for i in range(len(self.plans["marks"])) if all(2 * targets[aim]["at_marks"][i] >= targets[aim]["seats"] for aim in rate))
        spread = {}
        for measure in self.plans["measures"]:
            held = sorted(targets[aim]["marks"][measure][marks] for aim in rate)
            spread[measure] = (held[-1] / held[0], held[0], held[-1])
        most, least = max(spread, key=spread.get), min(spread, key=spread.get)
        empire = said("int-smalls-say")
        self.assertTrue(empire.startswith(f"At turn {self.plans['marks'][marks]} they differ most in {most.capitalize()} a turn: {spread[most][2]:.0f} for "), empire)
        self.assertIn(f"{spread[most][1]:.0f} for those aiming for ", empire)
        self.assertTrue(empire.endswith(f"They differ least in {least}, {spread[least][1]:.0f} to {spread[least][2]:.0f}."), empire)

    def test_an_empire_s_line_is_dashed_where_fewer_than_half_its_seats_still_play(self):
        # A line ran on through turn 225 as if every seat were in it: the
        # middle Science seat lost Culture from turn 200, because the games
        # it was the middle of had ended.
        self.opened(1440)
        marks = self.plans["marks"]
        drawn = json.loads(self.read("""JSON.stringify([...document.querySelectorAll("#int-smalls svg")].map((chart) =>
            [...chart.querySelectorAll("path[data-aim]")].map((line) => [line.dataset.aim, line.hasAttribute("stroke-dasharray"),
                line.getAttribute("d").split("L").length])))"""))
        self.assertEqual(len(drawn), len(self.plans["measures"]))
        seats = self.plans["targets"]
        kept = [i for i in range(len(marks)) if seats["all"]["at_marks"][i] >= 0.05 * seats["all"]["seats"]]
        dashes = {aim: [2 * seats[aim]["at_marks"][i] < seats[aim]["seats"] for i in kept].count(True) for aim in seats if aim != "all"}
        self.assertEqual((dashes.pop("culture"), set(dashes.values())), (2, {1}))
        for chart in drawn:
            self.assertEqual({aim for aim, _, _ in chart}, set(seats) - {"all"})
            for aim in {aim for aim, _, _ in chart}:
                shown = [i for i in kept if seats[aim]["at_marks"][i] >= 30]
                whole = sum(2 * seats[aim]["at_marks"][i] >= seats[aim]["seats"] for i in shown)
                expected = [(False, whole)] * (whole > 1) + [(True, len(shown) - whole + 1)] * (whole < len(shown))
                self.assertEqual([(dashed, points) for name, dashed, points in chart if name == aim], expected, aim)

    def test_the_same_as_a_table_fits_the_window(self):
        # On a phone 503 px of its eleven columns were off the edge.
        for width in (360, 390, 800, 1079, 1080, 1440):
            self.opened(width)
            hidden, narrow, seats = json.loads(self.read("""JSON.stringify((() => {
                const table = document.getElementById("int-aims-table"), box = table.closest(".res-scroll");
                table.closest("details").open = true;
                const seen = (cell) => cell.offsetWidth > 0;
                return [box.scrollWidth - box.clientWidth, getComputedStyle(table.querySelector("tbody tr")).display === "grid",
                    [...table.querySelectorAll("tbody tr")].map((row) => [...row.cells].filter(seen).map((cell) => [cell.dataset.label || "", cell.textContent]))];
            })())"""))
            self.assertLessEqual(hidden, 0, width)
            self.assertEqual(narrow, width < 1080, width)
            aims = ("civvis", "science", "culture", "diplomatic", "religious", "domination", "score")
            for row, counted in zip(seats, [self.plans["targets"][aim] for aim in aims]):
                figures = dict(row[1:])
                self.assertEqual(figures["Players"], f"{counted['seats']:,}", width)
                self.assertEqual(figures["Won"], f"{counted['wins']:,}", width)
                won = {f"{by.capitalize()} wins": f"{n:,}" for by, n in counted["won_by"].items() if n}
                self.assertEqual({label: n for label, n in figures.items() if label.endswith(" wins") and n != "0"}, won, width)
                # A phone leaves out the victories nobody won by.
                self.assertEqual(any(n == "0" for n in figures.values()), width >= 1080 and len(won) < 6, width)

    def test_a_bar_is_as_long_as_its_win_rate_and_has_its_range(self):
        self.opened(1440)
        rows = json.loads(self.read("""JSON.stringify([...document.querySelectorAll(".int-aim")].map((row) => {
            const track = row.querySelector(".int-aim-track").getBoundingClientRect(), parts = [...row.querySelectorAll("i")].map((i) => i.getBoundingClientRect());
            const range = row.querySelector(".int-aim-range").getBoundingClientRect(), even = row.querySelector(".int-aim-even").getBoundingClientRect();
            return [parts[parts.length - 1].right - track.left, range.left - track.left, range.right - track.left, even.left - track.left];
        }))"""))
        aims = [counted for target, counted in self.plans["targets"].items() if target != "all"]
        self.assertEqual(len(rows), len(aims))
        for (bar, least, most, even), counted in zip(rows, [self.plans["targets"][t] for t in ("civvis", "science", "culture", "diplomatic", "religious", "domination", "score")]):
            per = even * 6  # the track's length of a whole
            # A victory of a seat or two is drawn a little wider than it is.
            self.assertAlmostEqual(bar / per, counted["wins"] / counted["seats"], delta=0.006)
            self.assertTrue(least < bar < most)


    def test_a_ring_marks_the_batch_before_and_the_sentence_says_what_moved(self):
        self.opened(1440)
        before, now = self.plans["before"], self.plans["targets"]
        was = before["rules"]["none"]["targets"]
        names = {"civvis": "its own choice", **{aim: aim.capitalize() for aim in interpretability_page.TARGETS if aim != "civvis"}}
        aims = ("civvis", "science", "culture", "diplomatic", "religious", "domination", "score")
        rings = json.loads(self.read("""JSON.stringify([...document.querySelectorAll(".int-aim-track")].map((track) => {
            const from = track.getBoundingClientRect(), mid = (n) => { const box = track.querySelector(n).getBoundingClientRect(); return box.left + box.width / 2 - from.left; };
            return [mid(".int-aim-was"), track.querySelector(".int-aim-even").getBoundingClientRect().left - from.left]; }))"""))
        moved = []
        for aim, (ring, even) in zip(aims, rings):
            then, held = was[aim], now[aim]
            self.assertAlmostEqual(ring / (even * 6), then["wins"] / then["seats"], delta=0.003, msg=aim)
            pooled = (then["wins"] + held["wins"]) / (then["seats"] + held["seats"])
            z = (held["wins"] / held["seats"] - then["wins"] / then["seats"]) / (pooled * (1 - pooled) * (1 / then["seats"] + 1 / held["seats"])) ** 0.5
            if abs(z) > 2.69:
                moved.append((abs(z), names[aim], "rose" if z > 0 else "fell"))
        said = self.read("document.getElementById('int-aims-say').textContent")
        since = said[said.index("Since then, by aim: "):]
        self.assertEqual(re.findall(r"(its own choice|[A-Z][a-z]+) (rose|fell) from", since), [(name, way) for _, name, way in sorted(moved, reverse=True)])
        self.assertIn("The games begun " + said_day(before["began"]), self.read("document.getElementById('int-aims-key').textContent"))

    def test_a_kind_of_seat_the_batch_before_did_not_have_stands_alone(self):
        # ProdMaxxer's seats came to the tables on 2026-12-24. The batch before
        # had none, the page stopped at the first of them, and no batch could
        # be published after it.
        page = self.stage / "newcomer.html"
        plans = json.loads(json.dumps(self.plans))
        was = plans["before"]["rules"]["none"]["targets"]
        for gone in (lambda: was.pop("culture"), lambda: was["science"].update(seats=0, wins=0)):
            gone()
        page.write_text(interpretability_page.fill(PAGE, {**self.record, "plans": plans}), encoding="utf-8")
        self.opened(1440, page.as_uri())
        rows = json.loads(self.read("""JSON.stringify([...document.querySelectorAll("#int-aims .int-aim")].map((row) => {
            row.dispatchEvent(new PointerEvent("pointermove"));
            const tip = document.getElementById("int-tip").textContent;
            return [row.querySelector(".int-aim-name").textContent, !!row.querySelector(".int-aim-was"), tip.includes("In the games begun Nov 1 it was ")]; }))"""))
        self.assertEqual(len(rows), 7)
        for name, ringed, told in rows:
            with self.subTest(name):
                self.assertEqual((ringed, told), (name not in ("Science", "Culture"),) * 2)
        said = self.read("document.getElementById('int-aims-say').textContent")
        moved = said[said.index("by aim: "):]
        self.assertIn("Diplomatic", moved)
        self.assertNotIn("Culture", moved)

    def test_the_page_says_what_made_nine_games_in_ten_end_by_diplomacy(self):
        # The page told the jump, from 31% to 90%, and not its cause: every
        # seat's World Congress votes began to move onto the winning side.
        page = self.stage / "votes.html"
        told = {"since": "2026-12-15", "moving": [140, 160], "still": [51, 160]}
        for began, opens, moves in (("2026-12-11", "One change did it: since Dec 15 every player", False), ("2026-12-16", "Since Dec 15 every player", True)):
            plans = {**self.plans, "began": "2026-12-23", "votes": told, "before": {**self.plans["before"], "began": began}}
            page.write_text(interpretability_page.fill(PAGE, {**self.record, "plans": plans}), encoding="utf-8")
            self.opened(1440, page.as_uri())
            said = self.read("document.getElementById('int-aims-say').textContent")
            self.assertIn(f" in the games begun {said_day(began)}. {opens} moves its World Congress votes to the winning side, as CIVVIS does in Civilization VI. "
                          "Played without it, 32% of the same games do. Aims that win more than an even share", said)
            # What each kind of seat gained or lost since is that change's
            # doing too, unless the batch before is from after it.
            self.assertEqual("by aim: " in said, moves, said)
            # Where the Diplomatic victory is off there is nothing to explain.
            self.read("document.querySelector('#int-rules [data-rule=\"diplomatic\"]').click()")
            self.assertNotIn("World Congress", self.read("document.getElementById('int-aims-say').textContent"))

    def test_the_page_says_what_made_diplomacy_win_fewer_again(self):
        # From 2026-12-24 the votes stay put, and Science leads: the cause must
        # not be told as if the votes still moved, nor what each seat won since
        # as if the seats had changed.
        page = self.stage / "still.html"
        told = {"since": "2026-12-15", "until": "2026-12-25", "moving": [140, 160], "still": [51, 160]}
        ends = lambda diplomatic: {name: {"diplomatic": diplomatic, "science": 3000 - diplomatic}.get(name, 0) for name in self.plans["rules"]["none"]["ends"]}
        dealt = lambda rules, diplomatic: {**rules, "none": {**rules["none"], "ends": ends(diplomatic)}}
        for was, cause in ((2700, "One change did it: self-play\u2019s World Congress votes stay where they are cast again. While every player moved them to the winning side, from Dec 15, "
                                  "88% of the same games ended in a Diplomatic victory. "), (1000, "")):
            before = self.plans["before"]
            plans = {**self.plans, "began": "2026-12-25", "votes": told, "rules": dealt(self.plans["rules"], 990),
                     "before": {**before, "began": "2026-12-18", "rules": dealt(before["rules"], was)}}
            page.write_text(interpretability_page.fill(PAGE, {**self.record, "plans": plans}), encoding="utf-8")
            self.opened(1440, page.as_uri())
            said = self.read("document.getElementById('int-aims-say').textContent")
            self.assertTrue(said.startswith("67% of these games end in a Science victory" + (", up from 10% in the games begun Dec 18. " if cause else ". ") + cause), said)
            self.assertEqual("World Congress" in said, bool(cause), said)
            self.assertEqual("by aim: " in said, not cause, said)

    def test_the_page_says_why_seats_with_no_victory_to_play_for_win_by_culture(self):
        # The bar of a Diplomatic seat turned to Culture, unexplained.
        page = self.stage / "culture.html"
        say = "document.getElementById('int-aims-say').textContent"
        off = "document.querySelector('#int-rules [data-rule=\"diplomatic\"]').click()"
        for culture, told in ((3, True), (0, False)):
            plans = json.loads(json.dumps({**self.plans, "culture_since": "2026-12-23"}))
            for aim in ("civvis", "diplomatic"):
                kind = plans["rules"]["diplomatic"]["targets"][aim]
                kind["won_by"] = {"science": kind["wins"] - kind["wins"] * culture // 4, "culture": kind["wins"] * culture // 4}
            page.write_text(interpretability_page.fill(PAGE, {**self.record, "plans": plans}), encoding="utf-8")
            self.opened(1440, page.as_uri())
            self.assertNotIn("tries for Culture first", self.read(say))
            self.read(off)
            self.assertEqual("Since Dec 23 a player with no victory of its own to aim for tries for Culture first, not Science, and 75% of its wins are by Culture. " in self.read(say), told, self.read(say))

    def test_each_set_of_victories_is_drawn_and_compared_by_itself(self):
        # Over all the sets a Diplomatic seat fell from 33.8% to 19.1% when
        # two games in three were first dealt without its victory.
        self.opened(1440)
        read = lambda: json.loads(self.read("""JSON.stringify({
            sets: [...document.querySelectorAll("#int-rules button")].map((b) => [b.textContent, b.getAttribute("aria-pressed")]),
            say: document.getElementById("int-aims-say").textContent,
            rows: [...document.querySelectorAll(".int-aim-figure")].map((row) => row.textContent),
            table: document.querySelector("#int-aims-table tbody tr").textContent, body: document.querySelectorAll("#int-aims-table tbody tr").length,
            rings: document.querySelectorAll(".int-aim-was").length,
            key: [...document.querySelectorAll("#int-aims-key li")].filter((li) => li.offsetWidth).map((li) => li.textContent).pop() })"""))
        every = read()
        self.assertEqual(every["sets"], [["Every victory", "true"], ["Diplomatic off", "false"]])
        self.assertEqual((every["rings"], every["key"]), (7, "The games begun Nov 1"))
        self.read("document.querySelector('#int-rules [data-rule=\"diplomatic\"]').click()")
        off = read()
        self.assertEqual([pressed for _, pressed in off["sets"]], ["false", "true"])
        self.assertEqual(off["rows"][:2], ["17.0% · 170 of 1,000", "26.0% · 260 of 1,000"])
        self.assertTrue(off["table"].startswith("Its own choice1,00017017.0%"), off["table"])
        # The batch before dealt no such games: nothing is set against it.
        self.assertEqual((off["rings"], off["body"], off["key"]), (0, 7, "95% range"))
        self.assertEqual(off["say"], "77% of these games end in a Science victory. Aims that win more than an even share, one in six: Science and Culture. "
                                     "Aims that win less: Score and Religious.")


class TheSiteList(unittest.TestCase):
    def test_the_page_is_under_charts_ringed(self):
        # Operator 2026-11-22: "Add a new chart to the bottom of Charts/
        # called AI Interpretablity"; 2026-11-24: "move ai interpretablity to
        # the top of the charts/", so Charts/ opened it, until later that day
        # ("we want a new ai insights") AI Insights was put over it. On
        # 2026-12-04 AI Insights left the list, its one chart gone to
        # Unreviewed Gen AI Charts ("move ai inishgt chart into unreviewed gen
        # ai charts. scra the title and notes"), and Charts/ opens this page
        # again, from this page too. Since 2026-12-10 the page stands under ELO
        # Rankings (operator: "lets move civ ai interpreability under elo
        # rankings in the list"), and Charts/ opened Civ Analytics, the first
        # then. Since 2026-12-20 it is the sixth, under Civ Analytics, in a
        # list Tournaments is a page of, and Charts/ opens General
        # (operator: "lets move tournaments under charts/. please
        # reorder: general, elo rankings, tournaments, win analytics, civ
        # analytics, civvis ai interpretability, civvis performance, project
        # chronology, less refined gen ai charts").
        nav = PAGE[PAGE.index('<nav class="site-nav"'):PAGE.index("</nav>")]
        self.assertEqual(
            re.findall(r'<a class="([^"]+)" href="([^"]+)"[^>]*>([^<]+)</a>', nav),
            [
                # The order asked on 2026-12-25 (operator: "first lets have battle
                # civvis... then civvis, then ai debugger, then home, then
                # other").
                ("site-link", "../../battle-civvis-ai-in-civ-6/", 'Battle CIVVIS AI in Civ 6 ⚔️'),
                ("site-link", "../../", "CIVVIS"),
                ("site-link", "../../debugger", "AI Debugger"),
                ("site-link", "../../home/", "Home"),
                ("site-link", "../general/", "Other"),
                ("site-link sub-link", "../general/", "General"),
                ("site-link sub-link", "../elo-rankings/", "ELO Rankings"),
                ("site-link sub-link", "../tournaments/", "Tournaments"),
                ("site-link sub-link", "../win-analytics/", "Win Analytics"),
                ("site-link sub-link", "../civ-analytics/", "Civ Analytics"),
                ("site-link sub-link", "./", "Civ AI Interpretability"),
                ("site-link sub-link", "../civvis-performance/", "CIVVIS Performance"),
                ("site-link sub-link", "../project-chronology/", "Project Chronology"),
                ("site-link sub-link", "../unreviewed-gen-ai-charts/", "Unreviewed Gen AI Charts"),
                # The three games end the folder (operator, 2026-12-25: "lets
                # move thought exercises to the bottom of other"), in the
                # order of 2026-11-28.
                ("site-link sub-link", "../../edge-of-tomorrow", "CIVVIS: Edge of Tomorrow"),
                ("site-link sub-link", "../../doctor-strange", "Doctor Strange's CIVVIS"),
                ("site-link sub-link", "../../moneyball", "CIVVIS: Moneyball"),
            ],
        )
        self.assertEqual(nav.count('aria-current="page"'), 1)
        self.assertIn('<a class="site-link sub-link" href="./" aria-current="page">Civ AI Interpretability</a>', nav)
        self.assertIn("  .site-folder:hover > .site-menu,\n  .site-folder:focus-within > .site-menu,\n  .site-folder.is-open > .site-menu { display: grid; }\n", PAGE)
        self.assertIn("<title>Civ AI Interpretability · CIVVIS.ai</title>", PAGE)
        # Every link of the page stays in its lane.
        self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', PAGE), [])

    def test_the_header_is_the_one_every_page_carries(self):
        header = lambda page: re.sub(r"<!--.*?-->", "", page[page.index('<nav class="utility-nav"'):page.index("</header>")], flags=re.S)
        self.assertEqual(header(PAGE), header(PERFORMANCE))

    def test_charts_drops_it_down_on_every_page(self):
        # The first of Charts/'s pages in the list it drops down, on every
        # page (operator 2026-11-24: "charts/ can drop down folder style and
        # the user can pick the right chart", then "move ai interpretablity to
        # the top of the charts/"; second under AI Insights from later that
        # day to 2026-12-04); the viewer has the same folder since 2026-12-25.
        # From 2026-12-10 it was the fourth, under ELO Rankings; since
        # 2026-12-20 it is the sixth, under Civ Analytics. Tournaments is a
        # page of Charts/ since then, so it lists the others beside it.
        listed = ('Civ Analytics</a>\n'
                  '          <a class="site-link sub-link" href="../civ-ai-interpretability/" title="How a CIVVIS AI agent decides: one turn '
                  'step by step, its plan through a game, and what each rule is worth in wins.">Civ AI Interpretability</a>\n')
        for page in (RESEARCH, PERFORMANCE, TOURNAMENTS):
            self.assertIn(listed, page)
        self.assertIn(listed.replace('href="../', 'href="../charts/'), LANDING)
        self.assertRegex(VIEWER, r'<a class="home-link" href="/charts/civ-ai-interpretability" target="_top"[^>]*>Civ AI Interpretability</a>')

    def test_publishing_builds_the_page_into_a_lane_whose_revision_has_it(self):
        # The lane's own page, filled by the lane's own script: a lane is one
        # revision's site, so a revision from before this page is published
        # without it (operator 2026-11-22: "1 test set of everything and 1
        # real prod set of everything"). It was given head's copy until then,
        # and this page answered on the front page the day it was written,
        # with nobody having promoted it.
        for line in (
            'interpretability_page="$source_tree/beta/interpretability.html"',
            'if [ -f "$interpretability_page" ]; then',
            # At the address the page states itself (operator 2026-11-23:
            # "clean up the URL please. standardized."), which is its name
            # in the site list, under Charts/; `interpretability` is where a
            # revision from before pages said so had it.
            'interpretability_at="$(address "$interpretability_page" interpretability)"',
            'mkdir -p "$out/$interpretability_at"',
            'cp "$interpretability_page" "$out/$interpretability_at/index.html"',
            'fill interpretability_page.py "$out/$interpretability_at/index.html"',
            'pages+=("$interpretability_at")',
        ):
            self.assertIn(line, PUBLISH)
        self.assertNotIn('"$repo_root/beta/interpretability', PUBLISH)
        self.assertIn('<link rel="canonical" href="https://civvis.ai/charts/civ-ai-interpretability/">', PAGE)
        verify = (BETA / "verify.py").read_text(encoding="utf-8")
        self.assertIn("""    "charts/civ-ai-interpretability": b'id="interpretability-data"',\n""", verify)
        # Two moves: out of the top of the site on 2026-11-23, and to the
        # name Civ AI Interpretability on 2026-11-24.
        self.assertIn("""    "interpretability": "charts/ai-interpretability",\n""", verify)
        self.assertIn("""    "charts/ai-interpretability": "charts/civ-ai-interpretability",\n""", verify)

    def test_acronyms_and_dynamic_control_tooltips_are_defined(self):
        self.assertIn("ten-player CPL (Civilization Players League) free-for-alls", PAGE)
        self.assertIn("const RULE_TIPS = {", PAGE)
        self.assertIn("const STATUS_TIPS = {", PAGE)
        self.assertIn('gSort.title = "Choose how to order matching rules";', PAGE)
        self.assertIn('gMoreBtn.title = "Expand or collapse the full list of matching rules";', PAGE)
        self.assertIn('th.title = "Games won by " + VICTORY[v] + " Victory when starting with this strategy";', PAGE)
        self.assertIn('row.title = subjectSummary + " \\u2014 click to filter the rules below";', PAGE)
        self.assertIn('b.title = set.at < 0 ? "Show rule effects averaged across every tested game setup"', PAGE)
        desc = re.search(r'<meta name="description" content="([^"]+)">', PAGE).group(1)
        self.assertLessEqual(len(desc), 155)
        for col in ("Aiming for", "Win rate", "95% range", "Rule", "Win-rate points", "Sure it helps", "Sure it hurts", "On now"):
            self.assertRegex(PAGE, rf'<th scope="col" title="[^"]+">{re.escape(col)}</th>')


if __name__ == "__main__":
    unittest.main()
