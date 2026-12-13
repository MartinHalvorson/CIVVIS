#!/usr/bin/env python3
"""The live Barbarian reading counts what it says it counts, and the engine carries its table."""

from __future__ import annotations

import gzip
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_barbarian_field as field  # noqa: E402
import civ6_edge_ledger as edge  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
BOOK = edge.UnitBook.load()
TECHS = json.loads(field.TECHS.read_text())


def _state(turn: int, ours: list[str], rivals: list[list[str]], hostiles: list[dict]) -> dict:
    return {
        "kind": "state", "turn": turn, "techs": ours, "hostiles": hostiles,
        "rivals": [{"tech_names": names} for names in rivals],
    }


def _barbarian(unit_id: int, kind: str) -> dict:
    return {"id": unit_id, "player": edge.BARBARIAN_PLAYER, "type": kind}


def _blow(turn: int, target: str, killed: bool = False) -> dict:
    return {
        "kind": "combat", "turn": turn, "against_us": True, "defender_killed": killed,
        "attacker": {"player": edge.BARBARIAN_PLAYER, "kind": "UNIT_WARRIOR", "type": "unit"},
        "defender": {"player": 0, "kind": "UNIT_WARRIOR", "type": target},
    }


def _write(run: Path, events: list[dict], *, packed: bool = False) -> Path:
    run.mkdir(parents=True)
    text = "".join(json.dumps(event) + "\n" for event in events)
    if packed:
        with gzip.open(run / "events.jsonl.gz", "wt") as handle:
            handle.write(text)
    else:
        (run / "events.jsonl").write_text(text)
    return run


class BarbarianField(unittest.TestCase):
    def test_tech_names_cross_with_the_article(self) -> None:
        self.assertEqual(field.tech_key("TECH_THE_WHEEL"), "wheel")
        self.assertEqual(field.tech_key("TECH_IRON_WORKING"), "iron_working")
        self.assertIsNone(field.tech_key("CIVIC_CODE_OF_LAWS"))
        self.assertIn("wheel", TECHS)

    def test_a_sighting_counts_the_majors_who_know_its_technology(self) -> None:
        iron = ["TECH_MINING", "TECH_BRONZE_WORKING", "TECH_IRON_WORKING"]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write(Path(tmp) / "run", [
                {"kind": "seat", "speed": "GAMESPEED_ONLINE"},
                # Three of six majors know Iron Working; we do not.
                _state(40, ["TECH_MINING"], [iron, iron, iron, ["TECH_MINING"], []],
                       [_barbarian(7, "UNIT_SWORDSMAN"), _barbarian(8, "UNIT_WARRIOR"),
                        _barbarian(9, "UNIT_BUILDER")]),
                # The same Swordsman again: one sighting, not two.
                _state(41, ["TECH_MINING"], [iron, iron, iron, ["TECH_MINING"], []],
                       [_barbarian(7, "UNIT_SWORDSMAN")]),
            ])
            read = field.read_run(run, BOOK, TECHS)
        units = [row["unit"] for row in read["sightings"]]
        self.assertEqual(units, ["swordsman", "warrior"], "a captured Builder is not a military unit")
        swordsman = read["sightings"][0]
        self.assertEqual((swordsman["tech"], swordsman["knowers"], swordsman["majors_read"]),
                         ("iron_working", 3, 6))
        rule = field.rule_check([read], players=6)
        self.assertEqual(rule["sightings"], 1, "the Warrior has no prerequisite and is not in the rule's count")
        self.assertEqual((rule["half_of_majors_needs"], rule["half_of_majors"]), (3, 1))
        # Three technologies lead; the first one in research order is not Iron Working.
        self.assertEqual(rule["half_of_leader_count"], 0)

    def test_rows_that_miss_a_major_stay_out_of_the_rule(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run = _write(Path(tmp) / "run", [
                _state(30, [], [["TECH_ARCHERY"]], [_barbarian(1, "UNIT_ARCHER")]),
            ])
            read = field.read_run(run, BOOK, TECHS)
        self.assertEqual(len(read["sightings"]), 1)
        self.assertEqual(field.rule_check([read], players=6)["sightings"], 0)

    def test_the_clock_reads_the_first_turn_half_the_rival_rows_know(self) -> None:
        events = [{"kind": "seat", "speed": "GAMESPEED_ONLINE"}]
        for turn in range(1, 31):
            knowing = 4 if turn < 20 else 5 if turn < 25 else 9
            rivals = [["TECH_POTTERY", "TECH_MINING"]] * knowing + [["TECH_POTTERY"]] * (10 - knowing)
            events.append(_state(turn, [], rivals, []))
        with tempfile.TemporaryDirectory() as tmp:
            read = field.read_run(_write(Path(tmp) / "run", events, packed=True), BOOK, TECHS)
        clock = field.field_clock([read], TECHS)
        self.assertEqual(clock["clock"]["pottery"], 1)
        self.assertEqual(clock["clock"]["mining"], 20, "five of ten rows is half")
        self.assertIsNone(clock["clock"]["iron_working"])
        self.assertEqual(clock["median_techs"][25], 2)
        self.assertEqual(field.table(clock["clock"]), {"mining": 20, "pottery": 1})
        # Past the horizon nothing is read: Mining was not half-known by turn 19.
        self.assertIsNone(field.field_clock([read], TECHS, horizon=19)["clock"]["mining"])

    def test_a_technology_waits_for_what_it_requires(self) -> None:
        self.assertEqual(TECHS["bronze_working"]["requires"], ["mining"])
        events = []
        for turn in range(1, 13):
            # Bronze Working on every row from the start; Mining only from turn 9.
            names = ["TECH_BRONZE_WORKING"] + (["TECH_MINING"] if turn >= 9 else [])
            events.append(_state(turn, [], [names] * 10, []))
        with tempfile.TemporaryDirectory() as tmp:
            read = field.read_run(_write(Path(tmp) / "run", events), BOOK, TECHS)
        clock = field.field_clock([read], TECHS)["clock"]
        self.assertEqual((clock["mining"], clock["bronze_working"]), (9, 9))
        # Iron Working is on no row, so nothing built on it is read either.
        self.assertIsNone(clock["iron_working"])

    def test_a_turn_needs_its_samples(self) -> None:
        events = [_state(turn, [], [["TECH_POTTERY"]] * (field.FIELD_MIN_SAMPLES - 1), []) for turn in (5, 6)]
        events.append(_state(7, [], [["TECH_POTTERY"]] * field.FIELD_MIN_SAMPLES, []))
        with tempfile.TemporaryDirectory() as tmp:
            read = field.read_run(_write(Path(tmp) / "run", events), BOOK, TECHS)
        self.assertEqual(field.field_clock([read], TECHS)["clock"]["pottery"], 7)

    def test_a_slower_speed_is_read_on_the_online_clock(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run = _write(Path(tmp) / "run", [
                {"kind": "seat", "speed": "GAMESPEED_STANDARD"},
                _state(60, [], [], [_barbarian(3, "UNIT_ARCHER")]),
                _blow(60, "unit", killed=True), _blow(120, "city"),
            ])
            read = field.read_run(run, BOOK, TECHS)
        self.assertEqual(read["sightings"][0]["online"], 30)
        table = field.pressure([read])
        by_bucket = {(row["from"], row["to"]): row for row in table}
        self.assertEqual((by_bucket[(25, 50)]["blows"], by_bucket[(25, 50)]["killed"], by_bucket[(25, 50)]["seen"]),
                         (1, 1, 1))
        self.assertEqual(by_bucket[(50, 75)]["city_hits"], 1)

    def test_the_engine_carries_a_table_this_tool_prints(self) -> None:
        """`data/difficulties.json`'s Deity clock names only technologies, in turns the
        tool could have printed, and no other rung carries one unmeasured."""
        ladder = json.loads((ROOT / "data" / "difficulties.json").read_text())
        clock = ladder["deity"]["barb_field_techs"]
        self.assertGreater(len(clock), 40)
        for name, turn in clock.items():
            self.assertIn(name, TECHS)
            self.assertIsInstance(turn, int)
            self.assertTrue(1 <= turn <= 250, (name, turn))
        for rung, spec in ladder.items():
            if rung != "deity":
                self.assertNotIn("barb_field_techs", spec, rung)
        # A technology never comes before one it requires.
        for name, turn in clock.items():
            for needed in TECHS[name].get("requires", []):
                self.assertIn(needed, clock, (name, needed))
                self.assertLessEqual(clock[needed], turn, (name, needed))


if __name__ == "__main__":
    unittest.main()
