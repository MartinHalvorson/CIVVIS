#!/usr/bin/env python3
"""The Tournaments page's self-play section: its record is read off the
reports under docs/gene_screens, and it fits its slot.

Three kinds of check. The first build a few reports in a temporary tree and
read them. The second read the repository's own reports and documents, so a
sentence the page says of them (a milestone's day, the rung an unrecorded
batch played at, the order the early screens were played in) is held to the
file that says it. The last class opens the page in a browser, filled with
the repository's record, and reads the section as it is drawn. Set
`CIVVIS_TEST_CHROME` to run it with a particular browser binary.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import pathlib
import re
import shutil
import statistics
import sys
import tempfile
import time
import unittest

import self_play_page
from headless import Chrome, chrome_installed

sys.path.append(str(pathlib.Path(__file__).resolve().parent.parent / "tools"))
import evidence_floor  # noqa: E402

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "tournaments.html").read_text(encoding="utf-8")
RESEARCH = (BETA / "research.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")
SCREEN_DOC = (ROOT / "docs" / "GENE_SCREEN.md").read_text(encoding="utf-8")
LEAGUE_DOC = (ROOT / "docs" / "closed" / "LEAGUE.md").read_text(encoding="utf-8")
LEDGER = json.loads((ROOT / "docs" / "gene_ledger.json").read_text(encoding="utf-8"))


#: The repository's reports are over a gigabyte of JSON and are asked for
#: eight times here. The publish keeps what it read of them for its next page
#: (`CIVVIS_FILL_CACHE`, by each file's size and time), and so does this:
#: 5 s of processor in place of 13.
KEPT = tempfile.TemporaryDirectory(prefix="civvis-self-play-reports-")


def setUpModule() -> None:
    os.environ["CIVVIS_FILL_CACHE"] = KEPT.name


def tearDownModule() -> None:
    os.environ.pop("CIVVIS_FILL_CACHE", None)
    KEPT.cleanup()


def screen(tags: list[str], prior: list[float], *, families=(), games=100, design="independent", **more) -> dict:
    """A report of the standard shape that drew `tags`, each at `prior`."""
    profile = {"players": 6, "map": "continents", "turns": 250, "design": design, "genes": tags, "screened": tags,
               "prior": prior, "families": [list(family) for family in families], "p_on": 0.25, "p_default_on": 0.75}
    profile.update(more.pop("profile", {}))
    return {"kind": "gene_screen_analysis", "shape": "standard", "games": games, "seats": 6 * games, "profile": profile, **more}


def pool(on: set[str], size: int = 24) -> tuple[list[str], list[float]]:
    """A pool of `size` genes, `g00`..., the ones in `on` on by default."""
    tags = [f"g{i:02d}" for i in range(size)]
    return tags, [0.75 if tag in on else 0.25 for tag in tags]


class Genome(unittest.TestCase):
    def test_a_gene_is_on_by_default_when_it_is_drawn_on_more_than_half_the_time(self):
        profile = screen(["on", "off", "coin", "pinned"], [0.75, 0.25, 0.5, 1.0])["profile"]
        self.assertEqual(self_play_page.default_genome(profile), {"on", "pinned"})

    def test_a_family_shares_its_chance_and_ships_the_version_with_the_most(self):
        tags = ["a", "a-2", "b", "b-2", "b-3", "c", "c-2"]
        prior = [0.3, 0.45, 0.15, 0.15, 0.45, 0.15, 0.1]
        profile = screen(tags, prior, families=[("a", "a-2"), ("b", "b-2", "b-3"), ("c", "c-2")])["profile"]
        # a: 0.75 between two versions, the second the top one. b: 0.75
        # among three. c: 0.25, off, though its top version has the larger part.
        self.assertEqual(self_play_page.default_genome(profile), {"a-2", "b-3"})

    def test_a_paired_design_or_a_draw_that_does_not_fit_its_genes_says_nothing(self):
        self.assertIsNone(self_play_page.default_genome(screen(["a"], [0.9], design="prior")["profile"]))
        self.assertIsNone(self_play_page.default_genome(screen(["a"], [0.9], design="foldover")["profile"]))
        self.assertIsNone(self_play_page.default_genome(screen(["a", "b"], [0.75])["profile"]))
        self.assertIsNone(self_play_page.default_genome({"design": "independent", "genes": ["a"]}))

    def test_a_change_is_a_gene_on_a_gene_off_or_a_version_for_a_version(self):
        moved = self_play_page.changes({"a", "b", "c-2", "d"}, {"a", "c-3", "e", "f-2"})
        self.assertEqual(moved, {"turned_on": ["e", "f-2"], "turned_off": ["b", "d"], "upgraded": [["c-2", "c-3"]]})
        # A base for its second version, and back, are versions too.
        self.assertEqual(self_play_page.changes({"x"}, {"x-2"})["upgraded"], [["x", "x-2"]])
        self.assertEqual(self_play_page.changes({"x"}, {"x"}), {"turned_on": [], "turned_off": [], "upgraded": []})


class Line(unittest.TestCase):
    def test_a_name_in_words(self):
        for name, said in (
            ("2026-12-06-standard-continuous-12042-total-seats-20261204T233309Z-96c6.json", "Continuous batch"),
            ("2026-08-23-standard-gene-screen-41628-total-seats.json", "Standard test"),
            ("2026-08-22-standard-10k-6p-allseats-23622-pairs.json", "Standard test"),
            ("2026-08-20-p4-native-6p-allseats-13446-pairs.json", "Early test"),
            ("2026-08-22-v3-lane-space-race-600-turns-6p-allseats.json", "Lane space race 600 turns"),
            ("2026-08-22-p10-native-6p-allseats-17574-pairs-ended-early.json", "Early test, stopped early"),
            ("2026-08-25-emperor-600-games-3600-seats.json", "Emperor test"),
            ("requisitions-noharm.json", "Requisitions"),
        ):
            self.assertEqual(self_play_page.title(name), said)

    def test_when_it_began_is_its_timing_then_its_batch_id_then_nothing(self):
        timed = {"continuous_batch_timing": {"started_at": "2026-12-04T23:33:09Z"}}
        self.assertEqual(self_play_page.began("2026-12-06-x-20260101T000000Z-aaaa.json", timed), "2026-12-04 23:33")
        self.assertEqual(self_play_page.began("2026-08-25-standard-continuous-30000-total-seats-20260825T022230Z-d349.json", {}), "2026-08-25 02:22")
        self.assertIsNone(self_play_page.began("2026-08-24-standard-continuous-5988-total-seats.json", {}))
        self.assertIsNone(self_play_page.began("2026-09-08-standard-continuous-2460-total-seats-20260908-unified-current-build.json", {}))

    def test_a_line_is_read_off_its_own_report(self):
        tags, prior = pool({"g00"})
        report = screen(tags, prior, games=2007, continuous_batch_timing={"started_at": "2026-12-04T23:33:09Z", "elapsed_seconds": 93563},
                        endings={"by_kind": {"science": {"games": 897}, "score": {"games": 66}, "culture": {"games": 377},
                                             "diplomatic": {"games": 515}, "religious": {"games": 152}, "domination": {"games": 0}}})
        row = self_play_page.tournament("2026-12-06-standard-continuous-12042-total-seats-20261204T233309Z-96c6.json", report)
        self.assertEqual((row["date"], row["started"], row["hours"]), ("2026-12-06", "2026-12-04 23:33", 26.0))
        self.assertEqual((row["design"], row["scope"], row["games"], row["seats"], row["genes"]), ("random", "screen", 2007, 12042, 24))
        self.assertEqual((row["players"], row["map"], row["turns"], row["level"]), (6, "Continents", 250, "Prince"))
        # The victories in the site's order, a victory that ended no game left out.
        self.assertEqual([kind for kind, _ in row["endings"]], ["science", "culture", "diplomatic", "religious", "score"])
        self.assertAlmostEqual(sum(share for _, share in row["endings"]), 1, places=3)

    def test_a_report_is_read_without_its_tables_however_it_is_laid_out(self):
        """Its tables are nearly all of it, and no page here uses them. With
        the layout of 2026-12-17 they were read, and kept in the cache every
        page of a publish reads: 307 MB."""
        rows = [{"tag": f"g{i}", "by": {"win": [i, None]}} for i in range(3)]
        report = {"batch": {"partial": False}, "families": [{"base": "a", "cells": [{"seats": 1}]}], "games": 10, "genes": rows,
                  "genes_by_mask": {"none": {"games": 4, "genes": rows}}, "kind": "gene_screen_analysis", "profile": {"genes": ["g0"], "families": [["a", "a-2"]]}}
        # A line a member, and a line a row of the two lists.
        flat = "{\n" + ",\n".join(
            f'"{key}":' + ("[\n" + ",\n".join(json.dumps(row, separators=(",", ":")) for row in value) + "\n]" if key in ("genes", "families")
                          else json.dumps(value, separators=(",", ":"))) for key, value in report.items()) + "\n}\n"
        self.assertEqual(json.loads(flat), report)
        expected = {**report, "families": [], "genes": [], "genes_by_mask": {}}
        layouts = {"indented": json.dumps(report, indent=2), "flat": flat, "one line": json.dumps(report),
                   "last": json.dumps({**{k: v for k, v in report.items() if k != "genes_by_mask"}, "genes_by_mask": report["genes_by_mask"]}, indent=2)}
        with tempfile.TemporaryDirectory() as scratch:
            path = pathlib.Path(scratch) / "report.json"
            for name, text in layouts.items():
                path.write_text(text, encoding="utf-8")
                self.assertEqual(self_play_page._read_report_metadata(path), expected, name)
                if name != "one line":
                    self.assertNotIn(b"tag", self_play_page._without_tables(text.encode()), name)
            # An empty table, one that is `null` and one that is not there: what
            # stands between them and the next table's end is still read.
            for none in ({"genes_by_mask": None}, {"genes_by_mask": {}}, {}):
                bare = {"kind": "gene_screen_analysis", "families": [], "games": 1667, "genes": rows, **none, "profile": {"genes": ["g0"]}, "seats": 10000}
                for text in (json.dumps(bare, indent=2), "{\n" + ",\n".join(
                        f'"{key}":' + ("[\n" + ",\n".join(map(json.dumps, value)) + "\n]" if key == "genes" else json.dumps(value)) for key, value in bare.items()) + "\n}\n"):
                    path.write_text(text, encoding="utf-8")
                    self.assertEqual(self_play_page._read_report_metadata(path), {**bare, "genes": []})

    def test_an_early_report_counts_its_games_from_its_seats(self):
        report = {"kind": "gene_screen_analysis", "complete_pairs": 3300,
                  "profile": {"players": 4, "map": "pangaea", "turns": 250, "genes": ["a"] * 64, "screened": ["a"] * 64}}
        row = self_play_page.tournament("2026-08-19-p2-war-4p-allseats-3300-pairs.json", report)
        self.assertEqual((row["seats"], row["games"], row["design"], row["scope"], row["level"]), (6600, 1650, "paired", "screen", "Prince"))
        self.assertEqual((row["started"], row["hours"], row["endings"], row["genome"]), (None, None, [], None))

    def test_who_won_is_read_on_the_games_that_allowed_every_victory(self):
        """A batch since 2026-12-12 deals three sets of victories in turn:
        over all of them this one's games are 20% Diplomatic, and 90% where
        that is allowed, which is what an older batch's figure means."""
        dealt = {"none": {"science": {"won_by": {"diplomatic": 60, "science": 10}}, "civvis": {"won_by": {"diplomatic": 30}}},
                 "diplomatic": {"science": {"won_by": {"science": 350}}}}
        kinds = {"science": {"games": 360}, "diplomatic": {"games": 90}}
        self.assertEqual(self_play_page.endings({"endings": {"by_kind": kinds, "by_mask_target": dealt}}), [["science", 0.1], ["diplomatic", 0.9]])
        self.assertEqual(self_play_page.endings({"endings": {"by_kind": kinds}}), [["science", 0.8], ["diplomatic", 0.2]])
        # No game of it allowed every victory: nothing to set beside the rest.
        self.assertEqual(self_play_page.endings({"endings": {"by_kind": kinds, "by_mask_target": {"diplomatic": dealt["diplomatic"]}}}), [])

    def test_a_tournament_that_draws_a_few_genes_is_a_probe_and_records_its_rung(self):
        tags, prior = pool(set())
        report = screen(tags, prior, profile={"screened": ["g00", "g01"], "difficulty": "emperor"})
        row = self_play_page.tournament("2026-08-26-build-order-genes-177-games-seeds-97M.json", report)
        self.assertEqual((row["scope"], row["genes"], row["level"]), ("probe", 2, "Emperor"))
        self.assertLess(9, self_play_page.SCREEN_AT_LEAST)
        self.assertLessEqual(self_play_page.SCREEN_AT_LEAST, 64)


class Lanes(unittest.TestCase):
    """Who wins, by the lane a seat was dealt (`endings.by_target`, 2026-12-11)."""

    CENSUS = {"science": {"seats": 200, "wins": 40, "won_by": {"diplomatic": 30, "science": 10, "culture": 0}}, "civvis": {"seats": 100, "wins": 22},
              "culture": {"seats": 50, "wins": 7}, "nonsense": {"seats": 5, "wins": 5},
              "score": {"seats": 0, "wins": 0}}

    def test_the_lanes_are_read_in_order_and_an_empty_or_unknown_lane_left_out(self):
        self.assertEqual(self_play_page.lanes(self.CENSUS),
                         [["science", 200, 0.2, [["science", 10], ["diplomatic", 30]]], ["culture", 50, 0.14, []], ["civvis", 100, 0.22, []]])
        self.assertEqual(self_play_page.lanes(None), [])

    def test_a_report_carries_its_lanes_and_each_masks_and_the_record_the_newest(self):
        tags, prior = pool({"g00"})
        old = screen(tags, prior, games=10)
        new = screen(tags, prior, games=20, endings={
            "by_kind": {"science": {"games": 20}}, "by_target": self.CENSUS,
            "by_mask_target": {"none": {"science": {"seats": 100, "wins": 30}},
                               "diplomatic": {"science": {"seats": 100, "wins": 10}}}})
        row = self_play_page.tournament("2026-12-12-standard-continuous-120-total-seats.json", new)
        self.assertEqual(row["lanes"][0][:3], ["science", 200, 0.2])
        self.assertEqual(row["lane_masks"], {"diplomatic": [["science", 100, 0.1, []]], "none": [["science", 100, 0.3, []]]})
        self.assertEqual(self_play_page.tournament("2026-12-10-x.json", old)["lanes"], [])
        record = self_play_page.record([("2026-12-10-standard-continuous-60-total-seats.json", old),
                                        ("2026-12-12-standard-continuous-120-total-seats.json", new)], LEDGER)
        self.assertEqual(record["lanes"]["file"], "2026-12-12-standard-continuous-120-total-seats.json")
        self.assertEqual(record["lanes"]["games"], 20)
        self.assertEqual(record["lanes"]["masks"]["none"], [["science", 100, 0.3, []]])
        self.assertIsNone(self_play_page.record([("2026-12-10-standard-continuous-60-total-seats.json", old)], LEDGER)["lanes"])

    def test_the_lanes_are_counted_over_the_newest_batches_of_one_kind(self):
        """One batch is 1.4 points either way, and the marks came and went
        with it (2026-12-24)."""
        tags, prior = pool({"g00"})

        def batch(day: int, wins: int, **profile):
            cell = {"science": {"seats": 100, "wins": wins, "won_by": {"science": wins}}}
            return (f"2026-12-{day:02d}-standard-continuous-60-total-seats.json",
                    screen(tags, prior, games=10, profile=profile,
                           endings={"by_target": cell, "by_mask_target": {"none": cell}}))

        most = self_play_page.LANE_BATCHES
        found = [batch(day, day) for day in range(1, most + 3)]
        # Another map is another kind of game, and is not added in.
        found.append(batch(most + 2, 99, map="pangaea"))
        found.append(batch(most + 3, most + 3))
        lanes = self_play_page.record(found, LEDGER)["lanes"]
        days = range(4, most + 4)
        self.assertEqual((lanes["batches"], lanes["games"], lanes["file"][:10]), (most, 10 * most, f"2026-12-{most + 3:02d}"))
        self.assertEqual(lanes["masks"]["none"], [["science", 100 * most, round(sum(days) / (100 * most), 4), [["science", sum(days)]]]])
        self.assertEqual(lanes["all"], lanes["masks"]["none"])

    def test_a_batch_whose_games_ended_another_way_is_not_added_in(self):
        """The first batch with the World Congress votes left where they are
        cast (2026-12-24): seats aiming for Diplomatic won 32% of its games
        and 21% of the six batches it was added up with."""
        tags, prior = pool({"g00"})

        def batch(day: int, diplomatic: int, religious: int, games: int = 2000):
            cells = {"diplomatic": {"seats": games, "wins": diplomatic, "won_by": {"diplomatic": diplomatic}},
                     "religious": {"seats": games, "wins": religious, "won_by": {"religious": religious}},
                     "science": {"seats": games, "wins": games - diplomatic - religious, "won_by": {"science": games - diplomatic - religious}}}
            return (f"2026-12-{day:02d}-standard-continuous-60-total-seats.json",
                    screen(tags, prior, games=games, endings={"by_target": cells, "by_mask_target": {"none": cells}}))

        def counted(*found) -> tuple:
            lanes = self_play_page.record(list(found), LEDGER)["lanes"]
            return lanes["batches"], {row[0]: row[2] for row in lanes["masks"]["none"]}["diplomatic"]

        before = [batch(day, 1800, 100) for day in (20, 21, 22)]
        self.assertEqual(counted(*before), (3, 0.9))
        self.assertEqual(counted(*before, batch(23, 700, 300)), (1, 0.35))
        # Nine points apart, and a batch from before the change past one since.
        self.assertEqual(counted(*before, batch(23, 700, 300), batch(24, 880, 300)), (2, 0.395))
        self.assertEqual(counted(batch(19, 700, 300), *before, batch(23, 700, 300)), (1, 0.35))
        # Too few games to say are added in.
        self.assertEqual(counted(*before, batch(23, 180, 90, games=500))[0], 4)


class Record(unittest.TestCase):
    def found(self) -> list[tuple[str, dict]]:
        """Three screens, named so their file names sort against the order
        they were played in, with a probe and an Emperor batch between."""
        first = screen(*pool({"g00", "g01"}), games=10)
        second = screen(*pool({"g00", "g02", "g03"}), games=20, continuous_batch_timing={"started_at": "2026-08-25T19:59:23Z", "elapsed_seconds": 7200})
        third = screen(*pool({"g02", "g03"}, size=30), games=30)
        probe = screen(*pool({"g09"}), games=5, profile={"screened": ["g05"]})
        emperor = screen(*pool({"g10", "g11"}), games=7, profile={"difficulty": "emperor"})
        return [
            ("2026-08-24-standard-continuous-60-total-seats.json", first),
            ("2026-08-26-standard-continuous-120-total-seats-20260825T195923Z-d83b.json", second),
            ("2026-08-26-standard-continuous-180-total-seats-20260826T080535Z-3a87.json", third),
            ("2026-08-26-a-probe-30-games.json", probe),
            ("2026-08-25-emperor-7-games-42-seats.json", emperor),
        ]

    def test_the_genome_is_followed_along_the_standard_screens_in_the_order_played(self):
        ledger = {"rules": {"deployment_genome": ["g02", "g03", "g04"]}}
        record = self_play_page.record(self.found(), ledger)
        rows = record["tournaments"]
        self.assertEqual([row["games"] for row in rows], [10, 7, 20, 5, 30])
        chain = [row for row in rows if row["genome"]]
        self.assertEqual([row["games"] for row in chain], [10, 20, 30])
        self.assertEqual(chain[0]["genome"], {"on": 2})   # nothing before it to be compared with
        self.assertEqual(chain[1]["genome"], {"on": 3, "turned_on": ["g02", "g03"], "turned_off": ["g01"], "upgraded": []})
        self.assertEqual(chain[2]["genome"], {"on": 2, "turned_on": [], "turned_off": ["g00"], "upgraded": []})
        # A probe and a batch at another rung are listed and are not links of the chain.
        self.assertEqual([(row["scope"], row["level"]) for row in rows if not row["genome"]], [("screen", "Emperor"), ("probe", "Prince")])
        self.assertEqual(record["now"], {"on": 3, "turned_on": ["g04"], "turned_off": [], "upgraded": []})
        self.assertEqual(record["totals"], {"tournaments": 5, "screens": 4, "games": 72, "seats": 432,
                                            "first": "2026-08-24", "last": "2026-08-26", "genes": 30})

    def test_screens_of_one_day_that_say_no_more_are_ordered_by_their_pool(self):
        found = [(f"2026-08-24-standard-continuous-{seats}-total-seats.json", screen(*pool(set(), size=size), games=seats // 6))
                 for seats, size in ((38160, 21), (21030, 22), (4266, 23), (5988, 24))]
        record = self_play_page.record(sorted(found), {})
        self.assertEqual([row["seats"] for row in record["tournaments"]], [38160, 21030, 4266, 5988])

    def test_a_file_with_no_day_is_listed_last(self):
        found = self.found() + [("requisitions-noharm.json", screen(*pool(set()), games=3, profile={"screened": ["g00"]}))]
        rows = self_play_page.record(found, {})["tournaments"]
        self.assertEqual((rows[-1]["file"], rows[-1]["date"]), ("requisitions-noharm.json", None))

    def test_no_report_is_no_record_and_no_ledger_is_no_now(self):
        self.assertIsNone(self_play_page.record([], {}))
        self.assertIsNone(self_play_page.record(self.found(), {})["now"])

    def test_the_tree_is_read_and_what_cannot_be_is_left_out(self):
        with tempfile.TemporaryDirectory() as tree:
            source = pathlib.Path(tree)
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                self.assertIsNone(self_play_page.self_play(source))
            reports = source / "docs" / "gene_screens"
            (reports / "fires").mkdir(parents=True)
            for name, report in self.found():
                (reports / name).write_text(json.dumps(report), encoding="utf-8")
            (reports / "2026-08-27-torn.json").write_text("{", encoding="utf-8")
            (reports / "2026-08-27-a-list.json").write_text("[]", encoding="utf-8")
            (reports / "2026-08-27-another-kind.json").write_text(json.dumps({"kind": "fire", "profile": {}}), encoding="utf-8")
            (reports / "fires" / "2026-08-27-under-a-folder.json").write_text(json.dumps(self.found()[0][1]), encoding="utf-8")
            (source / "docs" / "gene_ledger.json").write_text(json.dumps({"rules": {"deployment_genome": ["g02"]}}), encoding="utf-8")
            with contextlib.redirect_stderr(said):
                record = self_play_page.self_play(source)
            self.assertEqual(record["totals"]["tournaments"], 5)
            self.assertEqual(record["now"]["on"], 1)
            self.assertIn("2026-08-27-torn.json could not be read", said.getvalue())


class Slot(unittest.TestCase):
    def record(self) -> dict:
        return self_play_page.record(Record().found(), {"rules": {"deployment_genome": ["g02"]}})

    def test_the_page_has_the_slot_once_and_only_the_slot_changes(self):
        self.assertEqual(PAGE.count('<script type="application/json" id="self-play-data">null</script>'), 1)
        record = self.record()
        record["tournaments"][0]["title"] = "</script><b>"
        filled = self_play_page.fill(PAGE, record)
        self.assertEqual(filled.count("</script>"), PAGE.count("</script>"))
        self.assertEqual(self_play_page.SLOT.sub("", filled), self_play_page.SLOT.sub("", PAGE))
        self.assertEqual(json.loads(self_play_page.SLOT.search(filled)[2]), record)
        self.assertIsNone(self_play_page.fill("<p>no slot</p>", record))

    def test_the_script_writes_into_a_page_and_leaves_one_with_no_slot(self):
        with tempfile.TemporaryDirectory() as tree:
            page, bare = pathlib.Path(tree) / "index.html", pathlib.Path(tree) / "bare.html"
            page.write_text(PAGE, encoding="utf-8")
            bare.write_text("<p>no slot</p>", encoding="utf-8")
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                self.assertEqual(self_play_page.main(["self_play_page.py", str(ROOT), str(page)]), 0)
                self.assertEqual(self_play_page.main(["self_play_page.py", str(ROOT), str(bare)]), 0)
                self.assertEqual(self_play_page.main(["self_play_page.py"]), 2)
            written = json.loads(self_play_page.SLOT.search(page.read_text(encoding="utf-8"))[2])
            self.assertEqual(written, self_play_page.for_page(self_play_page.self_play(ROOT), PAGE))
            self.assertEqual(bare.read_text(encoding="utf-8"), "<p>no slot</p>")
            self.assertIn("self-play tournaments", said.getvalue())
            self.assertIn("has no self-play slot", said.getvalue())

    def test_publish_fills_it_on_the_tournaments_page(self):
        self.assertEqual(PUBLISH.count('fill self_play_page.py "$out/$tournaments_at/index.html"'), 1)

    def test_the_section_is_its_own_under_the_record_and_hidden_until_it_is_filled(self):
        section = '<section class="tour-section self-play" id="self-play" hidden aria-labelledby="self-play-title">'
        self.assertEqual(PAGE.count(section), 1)
        # After the record, which is hidden without a run ledger, and inside
        # the page's main: a build with no ledger still shows the section.
        record = PAGE.index('<div class="tour-record" id="tour-record" hidden>')
        self.assertLess(record, PAGE.index(section))
        self.assertLess(PAGE.index(section), PAGE.index("</main>"))
        inside = PAGE[record:PAGE.index(section)]
        self.assertEqual(inside.count("<div"), inside.count("</div>"))
        self.assertIn('<h2 class="rank-title" id="self-play-title">Self-play tournaments</h2>', PAGE)
        # Its script is in the page, which is not shown before it has run.
        self.assertLess(PAGE.index('id="self-play-data"'), PAGE.index("</body>"))
        script = PAGE[PAGE.index('id="self-play-data"'):PAGE.index("</body>")]
        self.assertIn("if (!all.length) return;", script)
        self.assertIn("box.hidden = false;", script)
        for unsafe in ("innerHTML", "insertAdjacentHTML", "document.write"):
            self.assertNotIn(unsafe, PAGE)

    def test_the_intro_names_both_kinds_of_tournament(self):
        intro = re.search(r'<p class="intro">(.*?)</p>', PAGE, re.S)[1]
        self.assertIn("<cite>Civilization VI</cite> against the built-in AI or mods", intro)
        self.assertIn("CIVVIS strategies against each other in the simulator", intro)

    def test_a_victory_has_the_colour_charts_gives_it(self):
        for kind in self_play_page.VICTORIES:
            colour = re.search(rf"--v-{kind}: (#[0-9a-f]{{6}});", RESEARCH)[1]
            self.assertIn(f"--v-{kind}: {colour};", PAGE, kind)
            self.assertIn(f".sp-ends .is-{kind} {{ background: var(--v-{kind}); }}", PAGE)
        self.assertIn('const VICTORIES = ["science", "culture", "diplomatic", "religious", "domination", "score"];', PAGE)
        self.assertEqual(list(self_play_page.VICTORIES), ["science", "culture", "diplomatic", "religious", "domination", "score"])


class Repository(unittest.TestCase):
    """The repository's own reports, and the documents the page's sentences
    are taken from."""

    @classmethod
    def setUpClass(cls):
        cls.found = self_play_page.reports(ROOT)
        cls.record = self_play_page.self_play(ROOT)
        cls.rows = cls.record["tournaments"]

    def test_the_reports_are_found_not_listed(self):
        # Counted off the text, a member of the report itself in either of
        # the layouts they have had, and not by what the page reads them with.
        kind = (b'\n  "kind": "gene_screen_analysis"', b'\n"kind":"gene_screen_analysis"')
        analyses = sum(any(line in raw for line in kind) for raw in (path.read_bytes() for path in (ROOT / "docs" / "gene_screens").glob("*.json")))
        self.assertGreaterEqual(analyses, 109)   # the day this was written
        self.assertEqual(len(self.rows), analyses)
        self.assertEqual(self.record["totals"]["tournaments"], analyses)
        self.assertEqual(self.record["totals"]["games"], sum(row["games"] for row in self.rows))
        self.assertGreaterEqual(self.record["totals"]["games"], 192630)
        for row in self.rows:
            self.assertGreater(row["games"], 0, row["file"])
            self.assertGreater(row["seats"], 0, row["file"])
            self.assertIn(row["level"], ("Prince", "King", "Emperor"), row["file"])

    def test_every_change_adds_up_along_the_chain_to_the_genome_that_ships(self):
        chain = [row["genome"] for row in self.rows if row["genome"]]
        self.assertGreaterEqual(len(chain), 60)
        for before, after in zip(chain, chain[1:] + [self.record["now"]]):
            self.assertEqual(after["on"], before["on"] + len(after["turned_on"]) - len(after["turned_off"]))
        self.assertEqual(self.record["now"]["on"], len(LEDGER["rules"]["deployment_genome"]))
        self.assertEqual(self.record["now"]["on"], LEDGER["counts"]["default_on"])

    def test_the_newest_screens_genome_is_the_one_the_ledger_shipped_before(self):
        # The draw is read rightly if the genome the newest reporting batch
        # was played on is one the ledger itself once selected: every gene
        # of it that the ledger does not ship today was on before today's.
        # A gene the code no longer has was cut, not turned off: #8236 cut 85
        # of those in use at once, so only the registered ones are counted.
        newest = next(report for name, report in reversed(sorted(self.found)) if name == [row for row in self.rows if row["genome"]][-1]["file"])
        played = self_play_page.default_genome(newest["profile"])
        shipped = set(LEDGER["rules"]["deployment_genome"])
        registry = (ROOT / "src" / "ai" / "advanced" / "genes.rs").read_text(encoding="utf-8")
        registered = played & set(re.findall(r'Gene \{ tag: "([^"]+)"', registry))
        self.assertGreater(len(registered), 100)
        self.assertGreater(len(registered & shipped), 0.9 * len(registered))
        self.assertEqual(self.record["totals"]["genes"], len(newest["profile"]["genes"]))

    def test_a_family_is_a_base_and_its_numbered_versions(self):
        # `changes` pairs a version that left with one that arrived by the
        # name before its number, so every family must be named that way.
        families = 0
        for name, report in self.found:
            for family in report["profile"].get("families") or []:
                families += 1
                for version in family[1:]:
                    self.assertRegex(version, "^" + re.escape(family[0]) + r"-\d+$", name)
        self.assertGreater(families, 1000)

    def test_the_early_screens_stand_in_the_order_they_were_played(self):
        # The screens of 2026-08-23 to 2026-08-25 whose reports carry no
        # time, in the order their builds were committed (`profile.build`,
        # read from the history on 2026-12-10).
        early = [row["file"] for row in self.rows if row["genome"] and not row["started"] and row["date"] <= "2026-08-25"]
        self.assertEqual(early, [
            "2026-08-23-standard-gene-screen-10000-total-seats.json",
            "2026-08-23-standard-gene-screen-41628-total-seats.json",
            "2026-08-24-standard-continuous-38160-total-seats.json",
            "2026-08-24-standard-continuous-21030-total-seats.json",
            "2026-08-24-standard-continuous-4266-total-seats.json",
            "2026-08-24-standard-continuous-5988-total-seats.json",
            "2026-08-25-standard-continuous-4476-total-seats.json",
        ])
        began = [row["started"] for row in self.rows if row["genome"] and row["started"]]
        self.assertEqual(began, sorted(began))

    def test_a_batch_that_records_no_rung_played_at_prince(self):
        self.assertIn("records `prince` or nothing", " ".join(SCREEN_DOC.split()))
        for source in LEDGER["sources"] + LEDGER["reporting_batches"]:
            self.assertIn(source["profile"].get("difficulty"), (None, "prince"), source["path"])

    def test_a_milestone_is_dated_by_the_first_report_that_shows_it_or_by_its_document(self):
        marks = {mark["title"]: mark for mark in self.record["milestones"]}
        # The gene tournament has dealt two kinds of game since #12569, and the
        # milestone comes with the first such batch that is published: a date
        # written here would hold up the very report that brings it.
        mixes = {name for name, report in self.found if report["profile"].get("table_mix")}
        mixed = [row["date"] for row in self.rows if row["file"] in mixes and row["date"]]
        self.assertEqual({title: mark["date"] for title, mark in marks.items()}, {
            "Paired games": "2026-08-19",
            "One kind of game": "2026-08-22",
            "Random rules": "2026-08-23",
            "The league ends": "2026-08-23",
            "Mostly the defaults": "2026-08-24",
            "Continuous batches": "2026-08-25",
            "The batch rule": "2026-08-25",
            "A margin to change": "2026-09-09",
            "Three sets of victories": "2026-12-12",
            "The big cut": "2026-12-17",
            "The evidence rule": "2026-12-22",
            **({"Two kinds of game": min(mixed)} if mixed else {}),
        })
        self.assertEqual([mark["date"] for mark in self.record["milestones"]], sorted(mark["date"] for mark in self.record["milestones"]))
        # The five no report can date, each held to its document's sentence.
        said = " ".join(SCREEN_DOC.split())
        self.assertIn(f"Since {self_play_page.BATCH_RULE} every default is decided by the batch rule", said)
        self.assertIn(f"A reselection has hysteresis (operator, {self_play_page.HYSTERESIS})", said)
        self.assertIn(f"was removed on {self_play_page.LEAGUE_RETIRED}", " ".join(LEAGUE_DOC.split()))
        self.assertIn(f"**The big cut ({self_play_page.THE_CUT}).** Over that day and the next the pool went from 1,258 genes to 828.", said)
        self.assertIn(f"**One floor decides** ({self_play_page.EVIDENCE_RULE}).", said)
        # What the league's genome was is its last champion's own file.
        champion = json.loads((ROOT / self_play_page.CHAMPION).read_text(encoding="utf-8"))
        self.assertEqual(marks["The league ends"]["note"],
                         f"Until now whole agents were rated and the best were bred, up to generation {champion['gen']}. From here each rule is tested by itself.")
        self.assertEqual(self_play_page.bred({}), "")
        self.assertEqual(self_play_page.bred({"weights": {}, "gen": 3}), "")
        # The ones a report dates agree with the document's own history.
        self.assertIn("The screen ran as a **foldover** from 2026-08-19 to 2026-08-23", said)
        self.assertIn("ONE SCREEN (operator, 2026-08-22)", said)
        # A note's figures are the ledger's.
        rules, shape = LEDGER["rules"], LEDGER["screen"]
        self.assertEqual(marks["The batch rule"]["note"], f"The last {rules['batch_rule_window']} batches decide which rules are on by default.")
        self.assertIn(f"adds over {rules['retained_selection_min_average']} wins per 10,000 players", marks["A margin to change"]["note"])
        self.assertIn(f"costs over {-rules['retained_selection_off_below']}.", marks["A margin to change"]["note"])
        # The cut is what the reports either side of it drew from, and the
        # evidence rule's games and margin are the rule's own.
        self.assertRegex(marks["The big cut"]["note"], r"^The rules being tested go from 1,258 to 828\. ")
        self.assertEqual((self_play_page.EVIDENCE_GAMES, 2.0), (evidence_floor.WINDOW_GAMES, evidence_floor.Z_BAR))
        self.assertIn("The last 3 batches now only propose a change. It is made when the newest 200,000 games", marks["The evidence rule"]["note"])
        self.assertIn(self_play_page.VICTORY_SETS, said)
        self.assertEqual(marks["One kind of game"]["note"],
                         f"{shape['players']} players on Continents {shape['width']}×{shape['height']}, {shape['turns']} turns at Online speed, every victory allowed.")
        self.assertEqual(marks["Mostly the defaults"]["note"], "A rule on by default is on for 75% of the players, any other for 25%.")


SECTION = """(() => {
  const box = document.getElementById("self-play");
  const tournaments = box.querySelector("[data-tournaments]");
  const text = (node) => (node ? node.textContent : null);
  const root = document.documentElement;
  return {
    hidden: box.hidden,
    tiles: [...box.querySelectorAll(".sp-tiles > div")].map((div) => [text(div.querySelector("dt")), text(div.querySelector("dd"))]),
    lines: box.querySelectorAll(".sp-plot svg .sp-line").length,
    bars: box.querySelectorAll(".sp-plot svg rect.sp-bar").length,
    values: [...box.querySelectorAll(".sp-plot svg .sp-value")].map(text),
    marks: [...box.querySelectorAll(".sp-marks li b")].map(text),
    rows: tournaments.querySelectorAll("tbody tr:not(.sp-more)").length,
    first: [...tournaments.querySelector("tbody tr").children].map(text),
    second: [...tournaments.querySelector("tbody tr:not(.sp-more):not(.is-now)").children].map(text),
    shows: [...box.querySelectorAll("[data-show]")].map((button) => [text(button), button.getAttribute("aria-pressed")]),
    open: tournaments.querySelectorAll("tr.sp-more:not([hidden])").length,
    tip: box.querySelector("[data-tip]").hidden ? null : text(box.querySelector("[data-tip]")),
    page: [root.scrollWidth, root.clientWidth],
    table: [tournaments.offsetWidth, tournaments.parentElement.clientWidth],
    empty: !document.getElementById("tour-empty").hidden,
  }; })()"""


class Drawn(unittest.TestCase):
    """The section, drawn in a browser from the page filled with the
    repository's own record and no tournament record over it."""

    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-self-play-"))
        cls.chrome = None
        cls.record = self_play_page.self_play(ROOT)
        page = cls.stage / "index.html"
        page.write_text(self_play_page.fill(PAGE, cls.record), encoding="utf-8")
        cls.address = page.as_uri()
        if not chrome_installed():
            return
        cls.chrome = Chrome("self-play", "--disable-gpu", "--window-size=1500,1200")
        cls.dev = cls.chrome.dev
        cls.dev.call("Page.enable")
        cls.dev.call("Runtime.enable")
        # What the list holds as the page is first shown, and what a reader
        # who does something there and then is given.
        cls.dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": """addEventListener("DOMContentLoaded", () => {
          const box = document.getElementById("self-play"), list = box && box.querySelector("[data-tournaments]");
          if (!list) return;
          window.listed = () => [...list.querySelectorAll("tbody tr:not(.sp-more)")];
          window.atFirst = listed().map((tr) => tr.cells[1].textContent + tr.cells[0].textContent);
          window.atFirstShows = [...box.querySelectorAll("[data-show]")].map((button) => button.textContent);
          if (window.sooner) window.gotSooner = window.sooner(box, list);
        })"""})

    @classmethod
    def tearDownClass(cls):
        if cls.chrome:
            cls.chrome.close()
        shutil.rmtree(cls.stage, ignore_errors=True)

    def section(self, width: int) -> dict:
        """The page opened in a window `width` wide: its self-play section."""
        if not self.chrome:
            self.skipTest("no Chrome on this machine to open the page in")
        self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 1200, "deviceScaleFactor": 1, "mobile": False})
        drawn = ("document.readyState === 'complete' && location.href === %s && !!document.querySelector('.sp-plot svg')"
                 " && listed().length > %d" % (json.dumps(self.address), self.record["totals"]["screens"]))
        for attempt in range(1, 5):
            self.dev.call("Page.navigate", {"url": self.address})
            deadline = time.time() + 15
            while time.time() < deadline:
                try:
                    if self.dev.evaluate(drawn):
                        return self.dev.evaluate(SECTION)
                except Exception:  # noqa: BLE001 - the page may be between two documents
                    pass
                time.sleep(0.1)
            print(f"attempt {attempt}: the page had not drawn its section after 15s; opening it again.")
        self.fail(f"the page never drew its self-play section ({self.dev.console[-5:]})")

    def test_the_section_is_drawn_from_the_record_with_no_tournament_record_over_it(self):
        seen = self.section(1440)
        totals, now = self.record["totals"], self.record["now"]
        self.assertFalse(seen["hidden"])
        self.assertTrue(seen["empty"])   # no run ledger here, and the section is shown all the same
        self.assertEqual(seen["tiles"], [
            ["Tournaments", f"{totals['tournaments']:,}"], ["Games", f"{totals['games']:,}"], ["AI players", f"{totals['seats']:,}"],
            ["Rules being tested", f"{totals['genes']:,}"], ["On by default", f"{now['on']:,}"]])
        self.assertEqual(seen["lines"], 2)
        self.assertGreater(seen["bars"], 60)
        self.assertEqual(seen["values"], [f"{totals['genes']:,} being tested", f"{now['on']:,} on by default"])
        # The newest four changes of the format are open and numbered on the
        # chart, over their own days; the others are under a fold.
        titles = [mark["title"] for mark in self.record["milestones"]]
        self.assertEqual(seen["marks"], titles[-4:] + titles[:-4])
        # Screens alone to begin with, the genome that ships now over them.
        self.assertEqual(seen["rows"], totals["screens"] + 1)
        changed = sum(any(row["genome"].get(key) for key in ("turned_on", "turned_off", "upgraded"))
                      for row in self.record["tournaments"] if row["genome"])
        self.assertEqual(seen["shows"], [[f"All rules tested {totals['screens']}", "true"], [f"Changed the defaults {changed}", "false"],
                                         [f"All {totals['tournaments']}", "false"]])
        self.assertEqual(seen["first"][1], "On by default now")
        self.assertEqual(seen["first"][4], f"{now['on']:,}")
        newest = [row for row in self.record["tournaments"] if row["date"] and row["scope"] == "screen"][-1]
        self.assertEqual(seen["second"][:5], [newest["started"], newest["title"], f"{newest['games']:,}", f"{newest['genes']:,}", f"{newest['genome']['on']:,}"])
        self.assertEqual((seen["open"], seen["tip"]), (0, None))
        self.assertEqual(seen["page"][0], seen["page"][1])

    def test_the_newest_changes_of_the_format_are_numbered_on_the_chart_and_the_others_folded(self):
        # Until 2026-12-23 the list ended on 2026-09-09: a pool that fell by
        # a third in a day, and the rule that decides every default, were
        # said nowhere.
        for width in (1440, 390, 305):
            self.section(width)
            seen = self.dev.evaluate("""(() => { const box = document.getElementById("self-play"), svg = box.querySelector(".sp-plot svg");
              const early = box.querySelector("[data-early]"), numbers = [...svg.querySelectorAll(".sp-mark-n")];
              return {open: [...box.querySelectorAll("[data-marks] li")].map((li) => [li.querySelector(".sp-n").textContent, li.querySelector("b").textContent]),
                early: [early.open, early.querySelectorAll("li").length, early.querySelectorAll(".sp-n").length],
                numbers: numbers.map((n) => n.textContent), places: numbers.map((n) => n.getBoundingClientRect()).map((r) => [r.left, r.right])}; })()""")
            titles = [mark["title"] for mark in self.record["milestones"]]
            self.assertEqual(seen["open"], [[str(i + 1), name] for i, name in enumerate(titles[-4:])], width)
            self.assertEqual(seen["early"], [False, len(titles) - 4, 0], width)
            self.assertEqual(seen["numbers"], ["1", "2", "3", "4"], width)
            for before, after in zip(seen["places"], seen["places"][1:]):
                self.assertLess(before[1], after[0], width)

    def test_each_line_s_last_figure_stands_level_with_its_end(self):
        # "828 in the pool" stood over the line's peak of 1,290, as if it
        # were the peak's. Wide, a figure has its words; narrow, the key
        # over the chart has them. Never past the chart's edge.
        totals, now = self.record["totals"], self.record["now"]
        for width, words in ((1440, (" being tested", " on by default")), (390, ("", ""))):
            self.section(width)
            seen = self.dev.evaluate("""(() => {
              const svg = document.querySelector("#self-play .sp-plot svg");
              const edge = svg.getBoundingClientRect().right;
              const labels = [...svg.querySelectorAll(".sp-value")].map((label) => {
                const box = label.getBoundingClientRect();
                return {text: label.textContent, y: (box.top + box.bottom) / 2, left: box.left, right: box.right}; });
              const ends = ["pool", "on"].map((key) => {
                const line = svg.querySelector(".sp-line.is-" + key), at = line.getPointAtLength(line.getTotalLength());
                const point = at.matrixTransform(line.getScreenCTM());
                return {x: point.x, y: point.y}; });
              return {edge, labels, ends}; })()""")
            self.assertEqual([label["text"] for label in seen["labels"]],
                             [f"{totals['genes']:,}{words[0]}", f"{now['on']:,}{words[1]}"], width)
            for label, end in zip(seen["labels"], seen["ends"]):
                self.assertAlmostEqual(label["y"], end["y"], delta=4, msg=f"{width}: {label}, {end}")
                self.assertGreater(label["left"], end["x"], width)
                self.assertLessEqual(label["right"], seen["edge"] + 0.5, width)

    def lane_columns(self) -> list[list]:
        """The rows under each column of the lane table: a set of victories
        each, every victory first, or every game when there was one set."""
        lanes = self.record["lanes"]
        return [lanes["masks"][key] for key in sorted(lanes["masks"], key=lambda key: (key != "none", len(key)))] or [lanes["all"]]

    def test_the_lanes_wins_are_shown_by_the_victory_they_came_by(self):
        if not self.record["lanes"]:
            self.skipTest("the newest reports count no lanes")
        # A way under a hundredth of the wins is told under the pointer alone.
        ways = [{lane: [n for _, n in came if n >= 0.01 * sum(m for _, m in came)] for lane, _, _, came in rows} for rows in self.lane_columns()]
        for width in (1440, 1024, 360):
            self.section(width)
            bars, box, said = self.dev.evaluate("""(() => { const box = document.querySelector("#self-play [data-lanes]");
              const say = box.querySelector("[data-lanes-say]"), scroll = box.querySelector(".sp-scroll");
              return [[...box.querySelectorAll("tbody tr")].map((tr) => [...tr.cells].slice(1).map((td) => [...td.querySelectorAll(".sp-ends span")].map((part) => Number(part.style.flexGrow)))),
                [scroll.scrollWidth, scroll.clientWidth], say.hidden ? "" : say.textContent]; })()""")
            self.assertEqual(bars, [[column.get(lane, []) for column in ways] for lane, *_ in self.record["lanes"]["all"]])
            # Every column is on a phone's screen.
            self.assertLessEqual(box[0], box[1], width)
        # The second sentence is the share of the wins of seats told to aim for
        # one victory that came by another, the one that ends most games.
        found = re.search(r"With every victory allowed, (\d+)% of the wins by players aiming for another victory are (\w+)\.( Why\?)?$", said)
        if found:
            share, top, why = found.groups()
            came = [(kind, n) for lane, _, _, by in self.lane_columns()[0] if lane not in ("civvis", top.lower()) for kind, n in by]
            self.assertAlmostEqual(int(share), 100 * sum(n for kind, n in came if kind == top.lower()) / sum(n for _, n in came), delta=0.51)
            # Win Analytics says why, at the chart of the same step.
            self.assertEqual(bool(why), top == "Diplomatic")
            if why:
                self.assertEqual(self.dev.evaluate("document.querySelector('#self-play [data-lanes-say] a').getAttribute('href')"), "../win-analytics/#res-rules-kind")
        self.assertIn('id="res-rules-kind"', (BETA / "research.html").read_text(encoding="utf-8"))

    def test_a_lanes_bar_is_as_long_as_its_win_rate(self):
        """Every bar was 72px until 2026-12-23, and its length said nothing."""
        lanes = self.record["lanes"]
        if not lanes:
            self.skipTest("the newest reports count no lanes")
        columns = [{lane: win for lane, _, win, _ in rows} for rows in self.lane_columns()]
        for width in (1440, 800, 360):
            self.section(width)
            shown, key = self.dev.evaluate("""(() => { const box = document.querySelector("#self-play [data-lanes]");
              return [[...box.querySelectorAll("tbody tr")].map((tr) => [...tr.cells].slice(1).map((td) => {
                const track = td.querySelector(".sp-lane-track"), bar = td.querySelector(".sp-ends");
                return track && [track.clientWidth, bar ? bar.getBoundingClientRect().width : 0, parseFloat(getComputedStyle(track, "::after").left)]; })),
                [...box.querySelectorAll("[data-lanes-key] > span")].map((item) => item.textContent)]; })()""")
            scales = set()
            for (lane, *_), cells in zip(lanes["all"], shown):
                for rates, cell in zip(columns, cells):
                    if lane not in rates:
                        self.assertIsNone(cell)
                        continue
                    track, bar, even = cell
                    # The line stands where a bar of 16.7% would end.
                    self.assertAlmostEqual(bar / even, rates[lane] / (1 / 6), delta=0.03, msg=(width, lane))
                    self.assertLessEqual(bar, track + 0.5)
                    scales.add(round(track))
            self.assertLessEqual(max(scales) - min(scales), 1, width)
            drawn = {kind for rows in self.lane_columns() for *_, came in rows for kind, n in came if n >= 0.01 * sum(m for _, m in came)}
            self.assertEqual(key, [kind.capitalize() for kind in self_play_page.VICTORIES if kind in drawn] + ["Even share, 16.7%"])

    def test_the_lanes_open_on_who_wins_whatever_is_allowed(self):
        """The aims above an even share in every column, and those below it,
        beyond luck, of the columns where the victory is allowed when that is
        two or more: Religious fell short in both of its own and went unnamed."""
        if not self.record["lanes"]:
            self.skipTest("the newest reports count no lanes")
        self.section(1440)
        said, rows = self.dev.evaluate("""(() => { const box = document.querySelector("#self-play [data-lanes]"), best = box.querySelector("[data-lanes-say] b");
          return [best ? best.textContent : "", [...box.querySelectorAll("tbody tr")].map((tr) => [tr.cells[0].textContent, [...tr.cells].slice(1).map((td) =>
            td.querySelector("small") ? "off" : td.classList.contains("is-up") ? "up" : td.classList.contains("is-down") ? "down" : "")])]; })()""")
        least = min(2, len(rows[0][1]))
        above, below = ([name for name, marks in rows if name != "Its own choice" and len(on := [mark for mark in marks if mark != "off"]) >= least and set(on) == {way}]
                        for way in ("up", "down"))
        lead, _, rest = said.partition("; ")
        self.assertEqual([name for name, _ in rows if name in (lead if above else "")], above)
        self.assertEqual([name for name, _ in rows if name in (rest if above else lead)], below)
        masks = sorted(self.record["lanes"]["masks"], key=lambda key: (key != "none", len(key)))
        for name, marks in rows:
            self.assertEqual([mark == "off" for mark in marks], [name.lower() in mask.split("+") for mask in masks] or [False], name)

    def test_the_aim_that_wins_most_is_named_where_it_stands_clear(self):
        """Diplomatic won 32% to the next one's 21% and the answer did not say so."""
        if not self.record["lanes"] or "none" not in self.record["lanes"]["masks"]:
            self.skipTest("the newest reports count no lanes")
        rows = sorted((row for row in self.lane_columns()[0] if row[0] != "civvis"), key=lambda row: -row[2])
        cells = sum(lane not in mask.split("+") for mask, held in self.record["lanes"]["masks"].items() for lane, *_ in held)
        noise = sum(win * (1 - win) / seats for _, seats, win, _ in rows[:2]) ** 0.5
        clear = (rows[0][2] - rows[1][2]) / (statistics.NormalDist().inv_cdf(1 - 0.025 / cells) * noise)
        if 0.95 < clear < 1.05:
            self.skipTest("too near the line to say which side it is on")
        self.section(1440)
        said = self.dev.evaluate("document.querySelector('#self-play [data-lanes-say]').textContent")
        told = f"With every victory allowed, aiming for {rows[0][0].capitalize()} wins most, {int(100 * rows[0][2] + 0.5)}%."
        (self.assertIn if clear > 1 else self.assertNotIn)(told, said)

    def test_the_separate_lane_table_shows_each_win_rate_by_victory_mask(self):
        self.section(1440)
        lanes = self.record["lanes"]
        shown = self.dev.evaluate("""(() => {
          const box = document.querySelector("#self-play [data-lanes]");
          return box.hidden ? null : [...box.querySelectorAll("tbody tr")].map(
            row => [...row.cells].map(cell => (cell.querySelector("b") || cell).textContent));
        })()""")
        if not lanes:
            self.assertIsNone(shown)
            return
        columns = [{key: win for key, _, win, _ in rows} for rows in self.lane_columns()]
        self.assertEqual(len(shown), len(lanes["all"]))
        for (lane, *_), (name, *cells) in zip(lanes["all"], shown):
            self.assertEqual(name, "Its own choice" if lane == "civvis" else lane.capitalize())
            self.assertEqual(len(cells), len(columns))
            for cell, rates in zip(cells, columns):
                if lane not in rates:
                    self.assertEqual(cell, "")
                else:
                    self.assertRegex(cell, r"^\d+\.\d%$")
                    self.assertAlmostEqual(float(cell[:-1]), 100 * rates[lane], delta=0.050001)

    def test_every_tournament_is_listed_and_a_change_opens_on_its_genes(self):
        self.section(1440)
        opened = self.dev.evaluate("""(() => {
          const box = document.getElementById("self-play");
          box.querySelector('[data-show="all"]').click();
          const tournaments = box.querySelector("[data-tournaments]");
          const now = tournaments.querySelector("tr.is-now");
          const button = now.querySelector(".sp-move");
          const seen = { rows: tournaments.querySelectorAll("tbody tr:not(.sp-more)").length,
            built: tournaments.querySelectorAll(".sp-gene").length,
            probes: tournaments.querySelectorAll("tr.is-probe").length, moves: now.children[5].textContent };
          if (button) {
            button.click();
            const more = document.getElementById(button.getAttribute("aria-controls"));
            Object.assign(seen, { expanded: button.getAttribute("aria-expanded"),
              hidden: more.hidden, under: more.previousElementSibling.classList.contains("is-now"),
              genes: [...more.querySelectorAll("dt")].map((dt) => dt.textContent),
              on: [...more.querySelectorAll(".sp-gene.is-on")].map((gene) => gene.textContent),
              off: [...more.querySelectorAll(".sp-gene.is-off")].map((gene) => gene.textContent) });
          }
          seen.table = [tournaments.offsetWidth, tournaments.parentElement.clientWidth];
          return seen; })()""")
        now = self.record["now"]
        self.assertEqual(opened["rows"], self.record["totals"]["tournaments"] + 1)
        self.assertEqual(opened["probes"], self.record["totals"]["tournaments"] - self.record["totals"]["screens"])
        # No row's genes are built before it is opened: every closed row's
        # were a third of the page's elements.
        self.assertEqual(opened["built"], 0)
        # The genes take the table's width and do not widen it.
        self.assertEqual(opened["table"][0], opened["table"][1])
        # A change opens on exactly the groups it has, in the page's order. The
        # record is the repository's own, so this reads whatever the newest
        # publication did: the 1,854-game batch of 2026-12-11 (#6948) turned no
        # gene on or off and moved four versions, so it has no "Turned on (0)".
        groups = [(label, tags) for label, tags in (
            ("Turned on", now["turned_on"]), ("Turned off", now["turned_off"]),
            ("New versions", now["upgraded"])) if tags]
        if not groups:
            self.assertEqual(opened["moves"], "none")
            self.assertNotIn("genes", opened)
            return
        self.assertEqual((opened["expanded"], opened["hidden"], opened["under"]), ("true", False, True))
        self.assertEqual(opened["genes"], [f"{label} ({len(tags)})" for label, tags in groups])
        self.assertEqual(opened["on"], now["turned_on"])
        self.assertEqual(opened["off"], now["turned_off"])

    def test_the_page_opens_on_the_first_rows_and_has_the_rest_when_it_is_idle(self):
        # All the rows were half of the page's elements, in a box that shows
        # some twenty of them: 170 ms of a 4 GB laptop's 400 to show the page.
        seen = self.section(1440)
        first, shows = self.dev.evaluate("[atFirst, atFirstShows]")
        every = self.dev.evaluate("listed().map((tr) => tr.cells[1].textContent + tr.cells[0].textContent)")
        self.assertEqual(len(first), 41)  # the genome that ships now, and forty
        self.assertEqual(len(every), self.record["totals"]["screens"] + 1)
        self.assertEqual(every[:41], first)
        self.assertEqual(shows, [show for show, _ in seen["shows"]])  # the counts are of all of them from the start
        # The box is full with the first of them, on a phone too.
        for width in (1440, 390):
            self.section(width)
            self.assertTrue(self.dev.evaluate("(() => { const box = document.querySelector('#self-play .sp-scroll').getBoundingClientRect();"
                                              " return listed()[40].getBoundingClientRect().bottom > box.bottom; })()"), width)

    def test_a_reader_who_asks_sooner_has_every_row_there_and_then(self):
        totals = self.record["totals"]
        newest = [row for row in self.record["tournaments"] if row["date"] and row["scope"] == "screen"]
        for asked, act, rows in (
            ("another list", 'box.querySelector(\'[data-show="all"]\').click()', totals["tournaments"] + 1),
            ("the same list", 'box.querySelector(\'[data-show="screen"]\').click()', totals["screens"] + 1),
            ("a search", 'const at = box.querySelector("[data-sp-search]"); at.value = %s; at.dispatchEvent(new Event("input"))' % json.dumps(newest[0]["title"]), totals["screens"] + 1),
            ("the box scrolled", 'list.parentNode.dispatchEvent(new Event("scroll"))', totals["screens"] + 1),
        ):
            with self.subTest(asked):
                script = self.chrome and self.dev.call("Page.addScriptToEvaluateOnNewDocument", {"source":
                    "window.sooner = (box, list) => { const open = list.querySelector('.sp-move'); open.click(); %s;"
                    " return [listed().length, new Set(listed()).size, listed().filter((tr) => !tr.hidden).length, open.getAttribute('aria-expanded')]; }" % act})
                try:
                    self.section(1440)
                finally:
                    if script:
                        self.dev.call("Page.removeScriptToEvaluateOnNewDocument", {"identifier": script["identifier"]})
                all_of_them, apart, shown, expanded = self.dev.evaluate("gotSooner")
                self.assertEqual((all_of_them, apart), (rows, rows))
                if asked == "a search":
                    self.assertIn(shown, range(1, 41))  # the oldest screen, which was not among the first
                else:
                    self.assertEqual((shown, expanded), (rows, "true"))  # and a change that was open stays open

    def test_the_chart_says_what_stands_under_the_pointer_or_the_arrow_keys(self):
        self.section(1440)
        said = self.dev.evaluate("""(() => {
          const box = document.getElementById("self-play");
          const plot = box.querySelector("[data-plot]");
          plot.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
          const last = box.querySelector("[data-tip]").textContent;
          plot.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
          const before = box.querySelector("[data-tip]").textContent;
          const svg = plot.querySelector("svg"), frame = svg.getBoundingClientRect();
          svg.dispatchEvent(new PointerEvent("pointermove", { clientX: frame.left + 41, clientY: frame.top + 40, bubbles: true }));
          const first = box.querySelector("[data-tip]").textContent;
          svg.dispatchEvent(new PointerEvent("pointerleave", {}));
          return { last, before, first, gone: box.querySelector("[data-tip]").hidden }; })()""")
        chain = [row for row in self.record["tournaments"] if row["genome"]]
        self.assertTrue(said["last"].startswith("On by default now"), said["last"])
        self.assertIn(f"On by default {self.record['now']['on']}", said["last"])
        self.assertTrue(said["before"].startswith(chain[-1]["started"]), said["before"])
        self.assertIn(f"Games {chain[-1]['games']:,}", said["before"])
        self.assertTrue(said["first"].startswith(chain[0]["date"]), said["first"])
        self.assertTrue(said["gone"])

    def test_the_list_says_when_a_tournament_began_newest_first(self):
        """The rows stand in the order they began. Until 2026-12-23 each said
        the day its report was published: 94 of 206 said another day than
        they were played on, and the days ran back and forth down the list."""
        self.section(1440)
        said = self.dev.evaluate("[...document.querySelectorAll('#self-play [data-tournaments] .sp-day')].map((td) => td.textContent)")
        self.assertGreater(len(said), 100)
        self.assertEqual([len(day) for day in said if len(day) not in (10, 16)], [])
        self.assertEqual(said, sorted(said, reverse=True))
        began = self.record["lanes"]["started"]
        count, since = self.record["lanes"]["batches"], self.record["lanes"]["since"]
        until = began[11:] if since[:10] == began[:10] else began
        first = f"The newest {count} batches, {since} to {until}, " if count > 1 else f"Batch of {began}, "
        self.assertTrue(self.dev.evaluate("document.querySelector('#self-play [data-lanes-sub]').textContent").startswith(first))

    def test_no_window_hides_a_figure_of_a_tournament(self):
        # Until 2026-12-22 a phone's table was scrolled sideways for who won
        # and what changed, 779 px of it, and a small window's too.
        for width in (360, 480, 768, 1100, 1319, 1320, 1440):
            with self.subTest(width=width):
                seen = self.section(width)
                self.assertEqual(seen["page"][0], seen["page"][1])
                self.assertEqual(seen["lines"], 2)
                self.assertEqual(self.dev.evaluate(
                    "[...document.querySelectorAll('#self-play .sp-scroll')].map((box) => box.scrollWidth - box.clientWidth).join()"), "0,0")

    def test_a_phone_reads_a_tournament_from_its_name_to_what_it_changed(self):
        self.section(390)
        seen = self.dev.evaluate("""(() => {
          const row = [...document.querySelectorAll("#self-play [data-tournaments] tbody tr:not(.is-now):not(.sp-more)")]
            .find((tr) => tr.querySelector(".sp-move"));
          const at = (cls) => { const box = row.querySelector(cls).getBoundingClientRect(); return [Math.round(box.top), Math.round(box.width)]; };
          return { wide: row.clientWidth, name: at("th"), day: at(".sp-day"), won: at(".sp-won-cell"), games: at(".sp-games"), moves: at(".sp-moves"),
            same: [...document.querySelectorAll("#self-play .sp-moves.is-same")].filter((td) => td.offsetHeight).length }; })()""")
        self.assertLess(abs(seen["name"][0] - seen["day"][0]), 6)
        self.assertTrue(seen["name"][0] < seen["won"][0] < seen["games"][0] < seen["moves"][0], seen)
        self.assertGreater(seen["won"][1], 0.9 * seen["wide"])
        self.assertEqual(seen["same"], 0)

    def test_who_won_is_said_in_figures_beside_its_bar(self):
        self.section(1440)
        newest = [row for row in self.record["tournaments"] if row["date"] and row["scope"] == "screen"][-1]
        most, share = max(newest["endings"], key=lambda ending: ending[1])
        self.assertEqual(self.dev.evaluate("document.querySelector('#self-play [data-tournaments] tbody tr:not(.is-now) .sp-won small').textContent"),
                         f"{most.capitalize()} {int(100 * share + 0.5)}%")

    def test_the_tournaments_that_changed_the_genome_are_listed_alone(self):
        self.section(1440)
        seen = self.dev.evaluate("""(() => { const box = document.getElementById("self-play");
          box.querySelector('[data-show="moved"]').click();
          const rows = [...box.querySelectorAll("[data-tournaments] tbody tr:not(.sp-more):not(.is-now)")];
          return [rows.length, rows.filter((tr) => tr.querySelector(".sp-move")).length, box.querySelector('[data-show="moved"]').textContent]; })()""")
        self.assertEqual(seen[0], seen[1])
        self.assertEqual(seen[2], f"Changed the defaults {seen[0]}")

    def test_a_lane_is_marked_when_an_even_share_is_outside_its_margin(self):
        lanes = self.record["lanes"]
        if not lanes:
            self.skipTest("the newest reports count no lanes")
        self.section(1440)
        shown = self.dev.evaluate("[...document.querySelectorAll('#self-play [data-lanes] tbody tr')].map((tr) => [...tr.cells].slice(1)"
                                  ".map((td) => td.classList.contains('is-up') ? 1 : td.classList.contains('is-down') ? -1 : 0))")

        # Of all the cells judged at once one in twenty tables has a mark by
        # luck, not one cell in twenty.
        cells = sum(lane not in mask.split("+") for mask, held in lanes["masks"].items() for lane, *_ in held) or len(lanes["all"])
        z = statistics.NormalDist().inv_cdf(1 - 0.025 / cells)

        def mark(seats: int, win: float) -> int:
            middle, half = win + z * z / (2 * seats), z * (win * (1 - win) / seats + z * z / (4 * seats * seats)) ** 0.5
            low, high = (middle - half) / (1 + z * z / seats), (middle + half) / (1 + z * z / seats)
            return 1 if low > 1 / 6 else -1 if high < 1 / 6 else 0

        columns = [{lane: (seats, win) for lane, seats, win, _ in rows} for rows in self.lane_columns()]
        self.assertEqual(shown, [[mark(*column[lane]) if lane in column else 0 for column in columns] for lane, *_ in lanes["all"]])


if __name__ == "__main__":
    unittest.main()
