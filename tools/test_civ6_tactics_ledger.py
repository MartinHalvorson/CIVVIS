#!/usr/bin/env python3
"""The tactical ledger reads what the mod recorded and says what it did not."""

from __future__ import annotations

import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_tactics_ledger as ledger  # noqa: E402


def _write_run(root: Path, events: list[dict], orders: list[tuple]) -> Path:
    run = root / "civvis-test"
    run.mkdir()
    with (run / "events.jsonl").open("w") as handle:
        for event in events:
            handle.write(json.dumps(event) + "\n")
    con = sqlite3.connect(run / "orders.sqlite")
    con.execute(
        "CREATE TABLE orders (run TEXT, turn INTEGER, seq INTEGER, kind TEXT, "
        "subject INTEGER, verb TEXT, x INTEGER, y INTEGER)"
    )
    con.executemany(
        "INSERT INTO orders VALUES ('civvis-test', ?, ?, 'unit', ?, ?, ?, ?)", orders
    )
    con.commit()
    con.close()
    return run


def _unit(uid: int, kind: str, x: int, y: int, **extra) -> dict:
    unit = {"id": uid, "kind": kind, "x": x, "y": y, "hp": 100, "moves": 2,
            "combat": 20 if kind != "UNIT_SETTLER" else 0, "ranged": 0}
    unit.update(extra)
    return unit


class GeometryTest(unittest.TestCase):
    def test_hex_distance_on_the_offset_grid(self) -> None:
        self.assertEqual(ledger.hex_distance((0, 0), (0, 0)), 0)
        self.assertEqual(ledger.hex_distance((0, 0), (1, 0)), 1)
        self.assertEqual(ledger.hex_distance((0, 0), (3, 0)), 3)
        # Odd-r offset (odd rows shifted right, the host's layout): the even
        # row's north-east neighbour is (0,1) and (1,1) is two hexes away.
        self.assertEqual(ledger.hex_distance((0, 0), (0, 1)), 1)
        self.assertEqual(ledger.hex_distance((0, 0), (1, 1)), 2)
        self.assertEqual(ledger.hex_distance((1, 1), (1, 2)), 1)
        self.assertEqual(ledger.hex_distance((1, 1), (2, 2)), 1)


class HostilePlotTest(unittest.TestCase):
    def test_at_war_city_state_units_and_cities_are_hostile(self) -> None:
        state = {
            "hostiles": [],
            "rivals": [],
            "minors": [
                {"at_war": True,
                 "units": [_unit(7, "UNIT_CROSSBOWMAN", 12, 25),
                           _unit(8, "UNIT_BUILDER", 11, 22, combat=0)],
                 "cities": [{"x": 11, "y": 27}]},
                {"at_war": False,
                 "units": [_unit(9, "UNIT_WARRIOR", 3, 3)],
                 "cities": [{"x": 4, "y": 4}]},
            ],
        }

        self.assertCountEqual(
            ledger._hostile_plots(state), [(12, 25), (11, 27)])


class ArrivalTest(unittest.TestCase):
    def test_moves_are_judged_against_the_next_frame(self) -> None:
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 5, "gold": 100, "units": [
                _unit(1, "UNIT_WARRIOR", 2, 2), _unit(2, "UNIT_SCOUT", 5, 5, moves=0),
                _unit(3, "UNIT_ARCHER", 8, 8), _unit(4, "UNIT_WARRIOR", 1, 1)]},
            {"kind": "state", "turn": 6, "gold": 100, "units": [
                _unit(1, "UNIT_WARRIOR", 3, 2),   # arrived
                _unit(2, "UNIT_SCOUT", 5, 5),     # did not move, no moves at export
                _unit(3, "UNIT_ARCHER", 8, 8)]},  # did not move WITH moves; unit 4 gone
        ]
        orders = [
            (5, 1, 1, "MOVE_TO", 3, 2),
            (5, 2, 2, "MOVE_TO", 6, 5),
            (5, 3, 3, "MOVE_TO", 9, 8),
            (5, 4, 3, "RANGE_ATTACK", 10, 8),   # a follow-up, not a move
            (5, 5, 4, "MOVE_TO", 2, 1),
            (5, 6, 1, "MOVE_TO", 4, 2),         # second move for unit 1: not judged
        ]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, orders)
            report = ledger.ledger(run)
        arrival = report["arrival"]
        self.assertEqual(arrival["outcomes"]["arrived"], 1)
        self.assertEqual(arrival["outcomes"]["did_not_move"], 2)
        self.assertEqual(arrival["outcomes"]["gone"], 1)
        self.assertEqual(arrival["did_not_move_with_moves_at_export"], 1)
        self.assertEqual(arrival["did_not_move_without_moves_at_export"], 1)
        self.assertEqual(arrival["moves_judged"], 4)
        self.assertEqual(report["orders"]["unit_turns_with_more_than_one_order"], 2)
        # No queue field in the orders event, no combat events: say so.
        self.assertIsNone(report["orders"]["queue"])
        self.assertIsNone(report["combat"])
        text = ledger.render(report)
        self.assertIn("mod predates", text)


class QueueAndCombatTest(unittest.TestCase):
    def test_queue_strikes_and_combat_events_are_summed(self) -> None:
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 9, "gold": 50, "units": [_unit(1, "UNIT_ARCHER", 2, 2, ranged=25)],
             "hostiles": [{"x": 4, "y": 2, "type": "UNIT_WARRIOR", "combat": 20}]},
            {"kind": "orders", "turn": 9, "queued": 2, "applied": 3},
            {"kind": "orders_queue", "turn": 9, "applied": 2, "refused": 0, "refusals": {},
             "strikes_planned": 1, "strikes_landed": 1, "waited": 3},
            {"kind": "combat", "turn": 9,
             "attacker": {"player": 0, "id": 1, "kind": "UNIT_ARCHER", "type": "unit"},
             "defender": {"player": 63, "id": 900, "kind": "UNIT_WARRIOR", "type": "unit"},
             "damage_to_defender": 34, "damage_to_attacker": 0, "defender_killed": False,
             "attacker_killed": False, "preview": {"damage_to_defender": 30, "damage_to_attacker": 0}},
            {"kind": "combat", "turn": 9,
             "attacker": {"player": 63, "id": 901, "kind": "UNIT_WARRIOR", "type": "unit"},
             "defender": {"player": 0, "id": 1, "kind": "UNIT_ARCHER", "type": "unit"},
             "damage_to_defender": 100, "damage_to_attacker": 12, "defender_killed": True,
             "attacker_killed": False},
            {"kind": "state", "turn": 10, "gold": 50, "units": [],
             "hostiles": [{"x": 4, "y": 2, "type": "UNIT_WARRIOR", "combat": 20}]},
        ]
        orders = [(9, 1, 1, "MOVE_TO", 3, 2), (9, 2, 1, "RANGE_ATTACK", 4, 2)]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, orders)
            report = ledger.ledger(run)
        queue = report["orders"]["queue"]
        self.assertEqual(queue["queued_followups"], 2)
        self.assertEqual(queue["strikes_planned"], 1)
        self.assertEqual(queue["strikes_landed"], 1)
        combat = report["combat"]
        self.assertEqual(combat["combats"], 2)
        self.assertEqual(combat["our_attacks"], 1)
        self.assertEqual(combat["attacks_received"], 1)
        self.assertEqual(combat["kills"], 0)
        self.assertEqual(combat["losses"], 1)
        self.assertEqual(combat["damage_dealt"], 34 + 12)
        self.assertEqual(combat["damage_taken"], 100)
        self.assertEqual(combat["losses_by_kind"], {"UNIT_ARCHER": 1})
        self.assertEqual(combat["host_preview"]["strikes_previewed"], 1)
        self.assertAlmostEqual(combat["host_preview"]["mean_actual_minus_predicted"], 4.0)
        # The archer left the board beside a hostile.
        self.assertEqual(report["roster"]["context_at_last_sight"], {"hostile_within_2": 1})
        text = ledger.render(report)
        self.assertIn("landed same turn 1", text)
        self.assertIn("kills 0, losses 1", text)

    def test_lethal_preview_is_capped_at_the_defenders_remaining_hp(self) -> None:
        events = [{
            "kind": "combat", "turn": 34,
            "attacker": {"player": 0, "id": 1, "kind": "UNIT_ARCHER", "type": "unit"},
            "defender": {"player": 63, "id": 900, "kind": "UNIT_BARBARIAN_HORSEMAN",
                         "type": "unit", "hp": 26},
            "damage_to_defender": 26, "damage_to_attacker": 0,
            "defender_killed": True, "attacker_killed": False,
            "preview": {"damage_to_defender": 64, "damage_to_attacker": 0},
        }]

        combat = ledger.combat_section(events, 0)

        self.assertIsNotNone(combat)
        preview = combat["host_preview"]
        self.assertEqual(preview["strikes_previewed"], 1)
        self.assertEqual(preview["mean_actual_minus_predicted"], 0.0)
        self.assertEqual(preview["within_20pct_of_30"], 1)


class SalvageableLossTest(unittest.TestCase):
    def test_a_unit_last_seen_wounded_is_a_loss_the_seat_saw_coming(self) -> None:
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 3, "gold": 40, "units": [
                _unit(1, "UNIT_WARRIOR", 5, 5), _unit(2, "UNIT_ARCHER", 6, 5),
                _unit(3, "UNIT_SPEARMAN", 7, 5)], "hostiles": []},
            {"kind": "state", "turn": 4, "gold": 40, "units": [
                _unit(3, "UNIT_SPEARMAN", 7, 5)], "hostiles": []},
        ]
        # Unit 1 was at 24 hp when last seen, unit 2 at full health.
        events[1]["units"][0]["hp"] = 24
        events[1]["units"][1]["hp"] = 100
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, [])
            report = ledger.ledger(run)
        roster = report["roster"]
        self.assertEqual(roster["military_units_gone"], 2)
        self.assertEqual(roster["lost_when_salvageable"], 1)
        self.assertEqual(roster["salvageable_share"], 0.5)
        self.assertIn("had a turn's warning of", ledger.render(report))

    def test_a_run_that_lost_nothing_says_nothing_rather_than_zero(self) -> None:
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 3, "gold": 0, "units": [_unit(1, "UNIT_WARRIOR", 5, 5)],
             "hostiles": []},
            {"kind": "state", "turn": 4, "gold": 0, "units": [_unit(1, "UNIT_WARRIOR", 5, 5)],
             "hostiles": []},
        ]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, [])
            report = ledger.ledger(run)
        self.assertEqual(report["roster"]["military_units_gone"], 0)
        self.assertIsNone(report["roster"]["salvageable_share"])


class FormationRemovalTest(unittest.TestCase):
    def report(self, *, verb="FORM_CORPS", before=0, after=1, owner=0,
               next_turn=4, survivor=True, donor_gone=True, order_turn=3):
        first = [_unit(1, "UNIT_ARCHER", 5, 5, formation=before),
                 _unit(2, "UNIT_ARCHER", 6, 5, hp=20, formation=0),
                 _unit(3, "UNIT_WARRIOR", 8, 5, hp=20)]
        nxt = [_unit(1, "UNIT_ARCHER", 5, 5, formation=after)] if survivor else []
        if not donor_gone:
            nxt.append(first[1])
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 3, "units": first},
            {"kind": "state", "turn": next_turn, "units": nxt},
        ]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, [(order_turn, 0, 1, verb, owner, 2)])
            return ledger.ledger(run)

    def test_observed_corps_and_army_exclude_wounded_donor_from_loss_share(self):
        for verb, before, after in [("FORM_CORPS", 0, 1), ("FORM_ARMY", 0, 2),
                                    ("FORM_ARMY", 1, 2)]:
            with self.subTest(verb=verb, before=before):
                report = self.report(verb=verb, before=before, after=after)
                roster = report["roster"]
                self.assertEqual(roster["military_units_gone"], 2)
                self.assertEqual(roster["confirmed_formation_removals"], 1)
                self.assertEqual(roster["unattributed_removals"], 1)
                self.assertEqual(roster["lost_when_salvageable"], 1)
                self.assertEqual(roster["salvageable_share"], 1.0)
                self.assertIn("confirmed_formation 1", ledger.render(report))

    def test_unverified_formation_never_hides_a_disappearance(self):
        for kwargs in [dict(after=0), dict(after=None), dict(before=None),
                       dict(before=1), dict(owner=1), dict(next_turn=5),
                       dict(survivor=False), dict(order_turn=2),
                       dict(verb="ENTER_FORMATION"), dict(donor_gone=False)]:
            with self.subTest(**kwargs):
                roster = self.report(**kwargs)["roster"]
                self.assertEqual(roster["confirmed_formation_removals"], 0)
                self.assertEqual(roster["unattributed_removals"],
                                 roster["military_units_gone"])


class UpgradeRemovalTest(unittest.TestCase):
    """Civ VI gives an upgraded unit a new id: the old id leaving the board is
    an upgrade, not a loss, when the run ordered it and a successor appeared."""

    def roster(self, *, orders=((3, 0, 1, "UPGRADE", None, None),), successor=None,
               next_turn=4, extra_old=()):
        first = [_unit(1, "UNIT_WARRIOR", 5, 5, hp=20), *extra_old]
        nxt = [] if successor is None else [successor]
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 3, "gold": 40, "units": first, "hostiles": []},
            {"kind": "state", "turn": next_turn, "gold": 40, "units": nxt, "hostiles": []},
        ]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, list(orders))
            report = ledger.ledger(run)
        return report

    def test_an_ordered_upgrade_with_its_successor_beside_it_is_not_a_loss(self):
        for x in (5, 7, 9):  # same tile, two hexes, the four-hex reach
            with self.subTest(x=x):
                report = self.roster(successor=_unit(9, "UNIT_SWORDSMAN", x, 5))
                roster = report["roster"]
                self.assertEqual(roster["military_units_gone"], 1)
                self.assertEqual(roster["confirmed_upgrade_removals"], 1)
                self.assertEqual(roster["unattributed_removals"], 0)
                self.assertEqual(roster["lost_when_salvageable"], 0)
                self.assertEqual(roster["context_at_last_sight"], {"confirmed_upgrade": 1})
                self.assertIn("confirmed_upgrade 1", ledger.render(report))

    def test_an_unproven_upgrade_still_counts_as_a_disappearance(self):
        cases = {
            "no order": dict(orders=()),
            "no successor": dict(successor=None),
            "successor out of reach": dict(successor=_unit(9, "UNIT_SWORDSMAN", 10, 5)),
            "same kind is a new recruit": dict(successor=_unit(9, "UNIT_WARRIOR", 5, 5)),
            "civilian successor": dict(successor=_unit(9, "UNIT_SETTLER", 5, 5)),
            "turn gap": dict(successor=_unit(9, "UNIT_SWORDSMAN", 5, 5), next_turn=5),
            "other unit ordered": dict(orders=((3, 0, 2, "UPGRADE", None, None),),
                                       successor=_unit(9, "UNIT_SWORDSMAN", 5, 5)),
        }
        for name, kwargs in cases.items():
            with self.subTest(name):
                roster = self.roster(**kwargs)["roster"]
                self.assertEqual(roster["confirmed_upgrade_removals"], 0)
                self.assertEqual(roster["unattributed_removals"],
                                 roster["military_units_gone"])

    def test_one_successor_explains_one_upgrade(self):
        report = self.roster(
            orders=((3, 0, 1, "UPGRADE", None, None), (3, 1, 2, "UPGRADE", None, None)),
            extra_old=(_unit(2, "UNIT_ARCHER", 6, 5),),
            successor=_unit(9, "UNIT_SWORDSMAN", 5, 5),
        )
        roster = report["roster"]
        self.assertEqual(roster["military_units_gone"], 2)
        self.assertEqual(roster["confirmed_upgrade_removals"], 1)
        self.assertEqual(roster["unattributed_removals"], 1)


class EvacuationTest(unittest.TestCase):
    """The death shape measured on the 08-30..09-01 ledger: the victim began
    its death turn wounded, had been ordered to leave, and never moved."""

    def _events(self) -> list[dict]:
        return [
            {"kind": "seat", "local_player": 0},
            # Turn 9, first frame: the warrior is already under the withdrawal
            # line; the second frame is the board after its (unexecuted) order.
            {"kind": "state", "turn": 9, "frame": 0, "gold": 5,
             "units": [_unit(1, "UNIT_WARRIOR", 2, 2, hp=40), _unit(2, "UNIT_ARCHER", 6, 6, hp=100)],
             "hostiles": []},
            {"kind": "state", "turn": 9, "frame": 1, "gold": 5,
             "units": [_unit(1, "UNIT_WARRIOR", 2, 2, hp=40), _unit(2, "UNIT_ARCHER", 6, 6, hp=100)],
             "hostiles": []},
            {"kind": "order_failed", "turn": 9, "order_kind": "unit", "subject": 1,
             "verb": "MOVE_TO", "reason": "did_not_move", "checked_on": 10},
            {"kind": "move_noop", "turn": 9, "unit": 1, "from": [2, 2], "want": [3, 2], "why": "zoc"},
            {"kind": "move_fallback", "turn": 9, "unit": 1, "from": [2, 2], "want": [3, 2],
             "sent": [1, 2], "why": "zoc"},
            {"kind": "move_noop", "turn": 9, "unit": 1, "from": [2, 2], "want": [1, 2],
             "why": "unknown", "after_fallback": True},
            # The archer was ordered too, and the host walked it.
            {"kind": "order_verified", "turn": 9, "order_kind": "unit", "subject": 2, "verb": "MOVE_TO"},
            {"kind": "host_move", "turn": 9, "unit": 2, "from_x": 6, "from_y": 6, "x": 7, "y": 6},
            {"kind": "state", "turn": 10, "frame": 0, "gold": 5,
             "units": [_unit(1, "UNIT_WARRIOR", 2, 2, hp=40), _unit(2, "UNIT_ARCHER", 7, 6, hp=100)],
             "hostiles": []},
            {"kind": "combat", "turn": 10,
             "attacker": {"player": 63, "id": 901, "kind": "UNIT_HORSEMAN", "type": "unit"},
             "defender": {"player": 0, "id": 1, "kind": "UNIT_WARRIOR", "type": "unit"},
             "damage_to_defender": 40, "damage_to_attacker": 10, "defender_killed": True,
             "attacker_killed": False},
            {"kind": "combat", "turn": 10,
             "attacker": {"player": 63, "id": 902, "kind": "UNIT_HORSEMAN", "type": "unit"},
             "defender": {"player": 0, "id": 2, "kind": "UNIT_ARCHER", "type": "unit"},
             "damage_to_defender": 100, "damage_to_attacker": 0, "defender_killed": True,
             "attacker_killed": False},
            # A city strike on a district is not a unit death.
            {"kind": "combat", "turn": 10,
             "attacker": {"player": 0, "id": 65536, "type": "district", "gone": True},
             "defender": {"player": 63, "id": 903, "kind": "UNIT_HORSEMAN", "type": "unit"},
             "damage_to_defender": 20, "defender_killed": False, "attacker_killed": True},
        ]

    def test_the_wounded_victim_with_the_unexecuted_move_is_counted_once(self) -> None:
        section = ledger.evacuation_section(self._events(), 0)
        self.assertEqual(section["deaths"], 2)
        self.assertEqual(section["deaths_wounded_at_turn_start"], 1, "the warrior began turn 10 at 40 hp")
        self.assertEqual(
            section["deaths_after_unexecuted_move"], 1,
            "the warrior's turn-9 MOVE_TO never became a host move; the archer's did",
        )
        self.assertEqual(section["move_noop"], 2)
        self.assertEqual(section["move_noop_reasons"], {"zoc": 1, "unknown": 1})
        self.assertEqual(section["move_fallback"], 1)
        self.assertEqual(section["move_fallback_reasons"], {"zoc": 1})

    def test_later_retreat_supersedes_previous_turn_without_movement(self) -> None:
        events = self._events()
        death = next(i for i, e in enumerate(events) if e.get("kind") == "combat")
        events.insert(death, {"kind": "host_move", "turn": 10, "unit": 1,
                              "from_x": 2, "from_y": 2, "x": 3, "y": 2})
        self.assertEqual(ledger.evacuation_section(events, 0)["deaths_after_unexecuted_move"], 0)

    def test_exported_progress_counts_without_a_host_move_event(self) -> None:
        events = self._events()
        death = next(i for i, e in enumerate(events) if e.get("kind") == "combat")
        events.insert(death, {"kind": "state", "turn": 10, "frame": 1,
                              "units": [_unit(1, "UNIT_WARRIOR", 3, 2, hp=40)]})
        self.assertEqual(ledger.evacuation_section(events, 0)["deaths_after_unexecuted_move"], 0)

    def test_progress_before_the_order_turn_does_not_clear_the_failure(self) -> None:
        events = self._events()
        events.insert(1, {"kind": "state", "turn": 8, "frame": 0,
                          "units": [_unit(1, "UNIT_WARRIOR", 1, 2, hp=40)]})
        self.assertEqual(ledger.evacuation_section(events, 0)["deaths_after_unexecuted_move"], 1)

    def test_movement_after_death_cannot_explain_the_retreat(self) -> None:
        events = self._events()
        events.append({"kind": "host_move", "turn": 10, "unit": 1,
                       "from_x": 2, "from_y": 2, "x": 3, "y": 2})
        self.assertEqual(ledger.evacuation_section(events, 0)["deaths_after_unexecuted_move"], 1)

    def test_a_mod_with_no_combat_events_says_nothing(self) -> None:
        self.assertIsNone(ledger.evacuation_section([{"kind": "seat", "local_player": 0}], 0))

    def test_the_report_carries_the_section_and_the_text_names_it(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), self._events(), [(9, 1, 1, "MOVE_TO", 3, 2)])
            report = ledger.ledger(run)
            text = ledger.render(report) if hasattr(ledger, "render") else ""
        self.assertEqual(report["evacuation"]["deaths_after_unexecuted_move"], 1)
        if text:
            self.assertIn("no subsequent observed movement before death", text)


class CityOccupationTest(unittest.TestCase):
    def test_roster_proves_istanbul_capture_without_an_occupation_callback(self):
        # Native run 20260921T114215Z: the Ottoman capital entered our roster
        # at turn 106, but CityOccupationChanged never emitted a callback.
        home = {"id": 1, "name": "Bogotá", "original_owner": 0, "x": 23, "y": 25}
        target = {"id": 65536, "name": "Istanbul", "original_owner": 1, "x": 46, "y": 12}
        captured = {**target, "id": 393223}
        before = {"kind": "state", "turn": 105, "cities": [home],
                  "rivals": [{"player": 1, "cities": [target]}]}
        after = {"kind": "state", "turn": 106, "cities": [home, captured]}
        callback = {"kind": "city_occupation", "turn": 106, "player": 0,
                    "city": 393223, "name": "LOC_CITY_NAME_ISTANBUL",
                    "original_owner": 1, "ours_now": True}
        for events in ([before, after, after],
                       [before, callback, after, callback],
                       [before, after, callback, callback]):
            with self.subTest(events=events):
                self.assertEqual(ledger.city_occupations(events, 0), (1, 0))

    def test_resume_baseline_rename_loss_and_recapture(self):
        city = {"id": 8, "name": "Istanbul", "original_owner": 1, "x": 46, "y": 12}
        renamed = {**city, "id": 9, "name": "Renamed capital"}
        events = [
            {"kind": "state", "turn": 110, "cities": [city]},
            {"kind": "state", "turn": 111, "cities": [renamed]},
        ]
        self.assertEqual(ledger.city_occupations(events, 0), (0, 0))
        events.extend([
            {"kind": "state", "turn": 112, "cities": []},
            {"kind": "state", "turn": 113, "cities": [{**renamed, "id": 10}]},
            {"kind": "state", "turn": 113, "cities": [{**renamed, "id": 10}]},
        ])
        self.assertEqual(ledger.city_occupations(events, 0), (1, 1))

    def test_callback_only_transfer_is_not_hidden_by_another_roster_transfer(self):
        city = {"id": 8, "name": "Istanbul", "original_owner": 1, "x": 46, "y": 12}
        events = [
            {"kind": "state", "turn": 1, "cities": []},
            {"kind": "city_occupation", "turn": 2, "player": 0,
             "city": 7, "name": "Antium", "original_owner": 2, "ours_now": True},
            {"kind": "city_occupation", "turn": 2, "player": 2,
             "city": 70, "name": "Antium", "original_owner": 2, "ours_now": False},
            {"kind": "state", "turn": 3, "cities": [city]},
        ]
        self.assertEqual(ledger.city_occupations(events, 0), (2, 1))

    def test_foundings_and_partial_states_do_not_invent_transfers(self):
        home = {"id": 1, "name": "Bogotá", "original_owner": 0, "x": 23, "y": 25}
        target = {"id": 2, "name": "Unknown founder", "x": 46, "y": 12}
        events = [
            {"kind": "state", "turn": 1, "cities": [],
             "rivals": [{"player": 1, "cities": [target]}]},
            {"kind": "state", "turn": 2, "cities": [home]},
            {"kind": "state", "turn": 2},
            {"kind": "state", "turn": 2, "cities": [{}]},
            {"kind": "state", "turn": 3, "cities": [home, {**target, "id": 3}]},
        ]
        self.assertEqual(ledger.city_occupations(events, 0), (1, 0))

    def test_complete_roster_can_prove_loss_after_a_callback_only_acquisition(self):
        events = [
            {"kind": "state", "turn": 1, "cities": []},
            {"kind": "city_occupation", "turn": 2, "player": 0,
             "city": 7, "name": "Antium", "original_owner": 2, "ours_now": True},
            {"kind": "state", "turn": 3, "cities": []},
        ]
        self.assertEqual(ledger.city_occupations(events, 0), (1, 1))

    def test_refounding_on_a_lost_city_site_is_not_a_recapture(self):
        old = {"id": 1, "name": "Bogotá", "original_owner": 0, "x": 23, "y": 25}
        new = {**old, "id": 2, "name": "Barinas"}
        events = [
            {"kind": "state", "turn": 1, "cities": [old]},
            {"kind": "state", "turn": 2, "cities": []},
            {"kind": "found", "turn": 3, "x": 23, "y": 25},
            {"kind": "city_occupation", "turn": 3, "player": 0,
             "city": 2, "name": "Barinas", "original_owner": 0, "ours_now": True},
            {"kind": "state", "turn": 3, "cities": [new]},
        ]
        self.assertEqual(ledger.city_occupations(events, 0), (0, 1))

    def test_same_name_cities_do_not_merge_when_owner_ids_resolve_their_locations(self):
        first = {"id": 7, "name": "Renamed", "original_owner": 2, "x": 4, "y": 6}
        second = {**first, "id": 8, "x": 10}
        callback = {"kind": "city_occupation", "turn": 2, "player": 0,
                    "city": 7, "name": "Renamed", "original_owner": 2, "ours_now": True}
        events = [
            {"kind": "state", "turn": 1, "cities": []},
            callback,
            {"kind": "state", "turn": 2, "cities": [first, second]},
            {**callback, "city": 8},
        ]
        self.assertEqual(ledger.city_occupations(events, 0), (2, 0))

    def test_unconfirmed_founding_does_not_mask_a_later_recapture(self):
        city = {"id": 1, "name": "Bogotá", "original_owner": 0, "x": 23, "y": 25}
        events = [
            {"kind": "state", "turn": 1, "cities": [city]},
            {"kind": "state", "turn": 2, "cities": []},
            {"kind": "found", "turn": 3, "x": 23, "y": 25},
            {"kind": "state", "turn": 3, "cities": []},
            {"kind": "state", "turn": 6, "cities": [{**city, "id": 9}]},
        ]
        self.assertEqual(ledger.city_occupations(events, 0), (1, 1))

    def test_repeated_callbacks_and_recapture_track_ownership(self):
        lost = {"kind": "city_occupation", "turn": 10, "player": 1,
                "city": 90, "name": "Rome", "original_owner": 0, "ours_now": False}
        retaken = {**lost, "turn": 12, "player": 0, "city": 91, "ours_now": True}
        self.assertEqual(ledger.city_occupations([
            lost, {**lost, "turn": 11}, retaken, retaken,
            {**lost, "turn": 15, "city": 92}], 0), (1, 2))

    def test_roster_loss_overrides_duplicate_occupation_callbacks(self):
        events = [{"kind": "city_lost", "turn": 10, "city": 1}] * 2
        events += [{"kind": "city_occupation", "turn": turn, "player": 1,
                    "city": turn, "original_owner": 0, "ours_now": False}
                   for turn in (9, 11)]
        self.assertEqual(ledger.city_occupations(events, 0), (0, 1))

    def test_lethal_city_and_repeated_unit_callbacks_are_not_extra_deaths(self):
        unit = {"kind": "combat", "attacker": {"player": 0, "id": 1, "type": "unit"},
                "defender": {"player": 1, "id": 2, "type": "unit"},
                "defender_killed": True}
        city = {**unit, "defender": {"player": 1, "id": 3, "type": "city"}}
        report = ledger.combat_section([unit, unit, city, city], 0)
        self.assertEqual(report["kills"], 1)
        self.assertEqual(report["losses"], 0)

    def test_a_captured_city_is_counted_and_a_lost_one_is_not_a_capture(self) -> None:
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 5, "gold": 0, "units": [], "hostiles": []},
            {"kind": "combat", "turn": 5,
             "attacker": {"player": 0, "id": 1, "kind": "UNIT_WARRIOR", "type": "unit"},
             "defender": {"player": 2, "id": 900, "kind": "CITY", "type": "city"},
             "damage_to_defender": 20, "damage_to_attacker": 5,
             "defender_killed": False, "attacker_killed": False},
            # Taken from a rival.
            {"kind": "city_occupation", "turn": 5, "player": 0, "city": 77,
             "name": "Kumasi", "original_owner": 2, "ours_now": True},
            # Our own, retaken by us: not a capture.
            {"kind": "city_occupation", "turn": 6, "player": 0, "city": 78,
             "name": "Rome", "original_owner": 0, "ours_now": True},
            # And one of ours lost.
            {"kind": "city_occupation", "turn": 7, "player": 2, "city": 79,
             "name": "Ostia", "original_owner": 0, "ours_now": False},
            {"kind": "state", "turn": 8, "gold": 0, "units": [], "hostiles": []},
        ]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, [])
            report = ledger.ledger(run)
        combat = report["combat"]
        self.assertEqual(combat["cities_taken"], 1)
        self.assertEqual(combat["cities_lost"], 1)
        self.assertIn("cities taken 1, lost 1", ledger.render(report))

    def test_a_run_with_no_seat_event_claims_no_captures(self) -> None:
        events = [
            {"kind": "city_occupation", "turn": 5, "player": 0, "city": 77,
             "original_owner": 2, "ours_now": True},
        ]
        self.assertEqual(ledger.city_occupations(events, None), (0, 0))


class HoverTest(unittest.TestCase):
    def test_a_unit_that_neither_moves_nor_strikes_near_a_hostile_hovers(self) -> None:
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 3, "gold": 5, "units": [
                _unit(1, "UNIT_WARRIOR", 0, 0), _unit(2, "UNIT_WARRIOR", 0, 3), _unit(3, "UNIT_SETTLER", 0, 3)],
             "hostiles": [{"x": 3, "y": 0, "type": "UNIT_WARRIOR", "combat": 20}]},
            {"kind": "state", "turn": 4, "gold": 5, "units": [
                _unit(1, "UNIT_WARRIOR", 0, 0), _unit(2, "UNIT_WARRIOR", 1, 3), _unit(3, "UNIT_SETTLER", 0, 3)],
             "hostiles": []},
        ]
        with tempfile.TemporaryDirectory() as tmp:
            run = _write_run(Path(tmp), events, [])
            report = ledger.ledger(run)
        hover = report["hover"]
        self.assertEqual(hover["military_unit_turns"], 2)
        self.assertEqual(hover["unit_turns_2_to_4_from_a_hostile"], 2)
        self.assertEqual(hover["hovering_unit_turns"], 1)


class HallOfFameTest(unittest.TestCase):
    def test_the_local_players_points_are_read(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            hof = Path(tmp) / "HallofFame.sqlite"
            con = sqlite3.connect(hof)
            con.execute("CREATE TABLE GamePlayers (GameId INTEGER, PlayerObjectId INTEGER, IsLocal INTEGER)")
            con.execute("CREATE TABLE ObjectDataPointValues (ObjectId INTEGER, DataPoint TEXT, ValueNumeric REAL)")
            con.executemany("INSERT INTO GamePlayers VALUES (?, ?, ?)", [(1, 10, 1), (1, 11, 0), (2, 20, 1)])
            con.executemany("INSERT INTO ObjectDataPointValues VALUES (?, ?, ?)", [
                (10, "UnitsLost", 8), (10, "UnitsKilled", 3), (11, "UnitsKilled", 40),
                (20, "UnitsLost", 2), (20, "UnitsKilled", 5), (20, "CitiesConquered", 1),
            ])
            con.commit()
            con.close()
            section = ledger.hall_of_fame_section(hof)
        self.assertEqual(section["games"], 2)
        self.assertEqual(section["totals"]["UnitsLost"], 10)
        self.assertEqual(section["totals"]["UnitsKilled"], 8)
        self.assertEqual(section["latest"]["CitiesConquered"], 1)
        self.assertAlmostEqual(section["kills_per_loss_all_games"], 0.8)
        self.assertIsNone(ledger.hall_of_fame_section(Path("/nonexistent/HallofFame.sqlite")))


if __name__ == "__main__":
    unittest.main()


class TheBoardIsReadAtTheStartOfTheTurn(unittest.TestCase):
    """⚠⚠⚠ `_states` KEPT THE LAST FRAME OF EACH TURN, NOT THE FIRST.

    137 of 150 turns in an ordinary run carry more than one `state` event — the
    mid-turn replan and combat frames each export another. Every caller uses the
    entry as the board an order was decided FROM, so the last frame is the board
    AFTER that order already moved the unit.

    `self_tile` counts a MOVE_TO whose destination equals the unit's position,
    so judged against the last frame it counts every order that ARRIVED. On run
    `civvis-20260830T121826Z`, 698 first-moves with both frames known: 574
    self_tile (82%) against the last frame, ZERO against the first. And because
    `self_tile` is skipped before the arrival verdict, the reported "arrived
    16.8%" was computed after discarding 82% of the orders that had arrived —
    correcting it moved the same run to 701 judged and **arrived 68.9%**.
    """

    def test_the_first_frame_of_a_turn_wins(self):
        events = [
            {"kind": "state", "turn": 4, "units": [{"id": 7, "x": 1, "y": 1}]},
            {"kind": "state", "turn": 4, "units": [{"id": 7, "x": 2, "y": 1}]},
            {"kind": "state", "turn": 5, "units": [{"id": 7, "x": 2, "y": 1}]},
        ]
        states = ledger._states(events)
        self.assertEqual(states[4]["units"][0]["x"], 1,
                         "the board an order was decided from, not the one it produced")
        self.assertEqual(states[5]["units"][0]["x"], 2)

    def test_a_move_that_arrived_is_not_counted_as_a_self_tile_order(self):
        """The whole defect in one case: unit 7 is ordered from (1,1) to (2,1),
        gets there, and a later frame in the same turn reports it at (2,1)."""
        events = [
            {"kind": "state", "turn": 4, "units": [{"id": 7, "x": 1, "y": 1, "kind": "warrior"}]},
            {"kind": "state", "turn": 4, "units": [{"id": 7, "x": 2, "y": 1, "kind": "warrior"}]},
            {"kind": "state", "turn": 5, "units": [{"id": 7, "x": 2, "y": 1, "kind": "warrior"}]},
        ]
        states = ledger._states(events)
        before = states[4]["units"][0]
        self.assertNotEqual((before["x"], before["y"]), (2, 1),
                            "judged against the first frame it is a real move")


class TheQueueIsReportedAgainstItsOwnStream(unittest.TestCase):
    """⚠⚠⚠ TWO STREAMS PRINTED AS A RATIO READ AS AN 82% LOSS THAT DOES NOT EXIST.

    `queued_followups` sums the `queued` field of `orders` events; `applied` and
    `refused` come from the far rarer `orders_queue` drain events. On run
    `civvis-20260830T121826Z` that was 410 `orders` events totalling 865 against
    82 drains totalling 148 applied — printed side by side as "865 follow-ups
    queued, 148 applied". Within the drain stream the same run is queued 159,
    applied 148, refused 11: **93% applied**. The follow-up queue was working.
    """

    EVENTS = [
        {"kind": "orders", "queued": 5},
        {"kind": "orders", "queued": 4},
        {"kind": "orders_queue", "queued": 3, "applied": 3, "refused": 0},
        {"kind": "orders_queue", "queued": 2, "applied": 1, "refused": 1},
    ]

    def test_the_drain_carries_its_own_denominator(self):
        queue = ledger.orders_section(self.EVENTS, [])["queue"]
        self.assertEqual(queue["drained"], 5, "3 + 2 from the drain events")
        self.assertEqual(queue["applied"], 4)
        self.assertEqual(queue["refused"], 1)

    def test_the_decider_side_total_is_kept_but_separate(self):
        """Still reported — it is real — just never as this one's denominator."""
        queue = ledger.orders_section(self.EVENTS, [])["queue"]
        self.assertEqual(queue["queued_followups"], 9, "5 + 4 from the orders events")
        self.assertNotEqual(queue["queued_followups"], queue["drained"])


class HoldingGroundIsNotHovering(unittest.TestCase):
    """⚠ A FORTIFIED UNIT THAT NEITHER MOVED NOR STRUCK IS DOING ITS JOB.

    "Hovering" counts a military unit 2–4 tiles from a hostile that did not move
    and did not attack — which is also the exact description of a defender under
    orders, and run `civvis-20260830T121826Z` carries 333 FORTIFY orders. Of its
    105 hovering unit-turns only 17 were fortified; the other 88 are unfortified
    units standing near an enemy doing nothing, and that is the number worth
    acting on.
    """

    def _events(self, fortified):
        near = {"id": 1, "x": 5, "y": 5, "kind": "warrior", "class": "military",
                "combat": 20, "fortified": fortified}
        hostile = {"id": 99, "x": 8, "y": 5, "kind": "warrior", "class": "military",
                   "combat": 20, "owner": 1}
        return [
            {"kind": "state", "turn": 1, "units": [near], "rivals": [],
             "hostiles": [hostile]},
            {"kind": "state", "turn": 2, "units": [near], "rivals": [],
             "hostiles": [hostile]},
        ]

    def _events_hp(self, hp):
        near = {"id": 1, "x": 5, "y": 5, "kind": "warrior", "class": "military",
                "combat": 20, "fortified": False, "hp": hp}
        hostile = {"id": 99, "x": 8, "y": 5, "kind": "warrior", "class": "military",
                   "combat": 20, "owner": 1}
        return [
            {"kind": "state", "turn": 1, "units": [near], "rivals": [],
             "hostiles": [hostile]},
            {"kind": "state", "turn": 2, "units": [near], "rivals": [],
             "hostiles": [hostile]},
        ]

    def test_the_split_accounts_for_every_hovering_unit_turn(self):
        for fortified in (True, False):
            section = ledger.hover_section(self._events(fortified), [])
            total = section["hovering_unit_turns"]
            self.assertEqual(
                section["hovering_fortified"] + section["hovering_healing"]
                + section["hovering_unexplained"], total,
                "the three parts must account for every hovering unit-turn")
            if total:
                self.assertEqual(section["hovering_fortified"], 1 if fortified else 0)

    def test_a_wounded_unit_resting_is_healing_not_loitering(self):
        """⚠⚠ Civ 6 heals a unit that neither moves nor attacks, so "did nothing
        beside an enemy" also describes a wounded unit doing the right thing. On
        run civvis-20260830T121826Z these are 37 of 105 hovering unit-turns —
        more than the fortified ones — and #2816 reported all 88 non-fortified as
        "idle", overstating the defect by better than 2x."""
        hurt = ledger.hover_section(self._events_hp(58), [])
        whole = ledger.hover_section(self._events_hp(100), [])
        if hurt["hovering_unit_turns"]:
            self.assertEqual(hurt["hovering_healing"], 1)
            self.assertEqual(hurt["hovering_unexplained"], 0)
            self.assertEqual(whole["hovering_healing"], 0)
            self.assertEqual(whole["hovering_unexplained"], 1)
