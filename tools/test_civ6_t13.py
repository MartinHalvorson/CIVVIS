#!/usr/bin/env python3
"""T13's conductor (`civ6_t13.py`): the deal, the table's command, its record."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_hotseat as hotseat  # noqa: E402
import civ6_ladder as ladder  # noqa: E402
import civ6_t13 as t13  # noqa: E402
from civ6_control import rival_mods  # noqa: E402

TRIAL = "civvis-t13-20261207T120000Z"


def table(**overrides) -> dict:
    """A finished table's summary as `civ6_hotseat.table_record` writes one."""
    record = {
        "tag": TRIAL, "utc": "2026-12-07T13:40:00Z", "reason": "game over",
        "result": {"kind": "victory", "team": 1, "victory": 3, "turn": 201, "ours": True,
                   "winner_seat": 1, "members": [1], "victory_type": "VICTORY_CULTURE"},
        "seats": {"0": {"civ": "CIVILIZATION_GAUL", "leader": "LEADER_AMBIORIX", "team": 0,
                        "victory_types": [{"index": 3, "type": "VICTORY_CULTURE"}]},
                  "1": {"civ": "CIVILIZATION_KOREA", "leader": "LEADER_SEONDEOK", "team": 1}},
        "eliminated": [], "turn": 201, "difficulty": "DIFFICULTY_PRINCE", "players": 6,
        "map": "Continents.lua", "map_size": "MAPSIZE_SMALL", "speed": "GAMESPEED_ONLINE",
        "max_turns": 250, "civvis_seats": [0, 1], "seat_agents": {"0": "holy", "1": "tourist"},
        "victories_off": ["VICTORY_DIPLOMATIC"], "victories": {"diplomatic": False, "religious": True},
        "rival_mods": ["real-strategy"], "rival_mods_active": ["real-strategy"],
        "setup_fault": None, "started": "2026-12-07T12:00:05Z",
    }
    record.update(overrides)
    return record


REAL = t13.Deal(t13.TESTS[1], ("VICTORY_DIPLOMATIC",), "tourist")


class DealTest(unittest.TestCase):
    def test_the_cycle_holds_every_deal_once(self) -> None:
        deals = t13.cycle()
        self.assertEqual({t13.FIRST, *t13.SECONDS}, set(hotseat.AGENT_LANES))
        self.assertFalse(any(d.second == "swing" and d.victories_off for d in deals))
        keys = Counter((d.test.name, d.victories_off, d.second) for d in deals)
        # VICTORY_MIX names Diplomatic off twice: half the games.
        self.assertEqual(set(keys.values()) | {1}, {1, 2})
        self.assertEqual(sum(keys.values()), 203)

    def test_the_mix_skips_swing_vote_when_diplomacy_is_off(self) -> None:
        mix = Counter(d.victories_off for d in t13.cycle())
        self.assertEqual(mix[()], 56)
        self.assertEqual(mix[("VICTORY_DIPLOMATIC",)], 98)
        self.assertEqual(mix[("VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS")], 49)

    def test_the_test_rotates_every_game_and_each_test_meets_every_second(self) -> None:
        deals = t13.cycle()
        self.assertEqual([d.test.name for d in deals[:7]],
                         ["stock", "real-strategy", "rhai", "ai-plus", "rhai-5", "rhai-fair", "rhai-5-fair"])
        self.assertEqual(len({d.second for d in deals[:4]}), 4, "the #2 rotates game by game")
        pairs = Counter((d.test.name, d.second) for d in deals)
        for test in t13.TESTS:
            for second in t13.SECONDS:
                self.assertEqual(pairs[test.name, second], 1 if second == "swing" else 4)

    def test_every_test_gives_the_ai_no_bonus_but_the_marked_one(self) -> None:
        # Operator: "No strategy should be utlizing cheating". On 2026-12-10,
        # told that RHAI V5 buys Settlers at a discount, the operator chose
        # "Run both": V5 beside V3, its name saying so.
        for test in t13.TESTS:
            for name in test.mods:
                self.assertEqual(rival_mods.REGISTRY[name].kind, "ai", name)
        self.assertNotIn("dootoon-ai-2024", [m for t in t13.TESTS for m in t.mods])
        self.assertNotIn("ai-booster", [m for t in t13.TESTS for m in t.mods])
        self.assertEqual(t13.DISCOUNTED, ("rhai-5",))
        for test in t13.TESTS:
            with self.subTest(test.name):
                self.assertEqual("Settler discount" in test.label, test.name in t13.DISCOUNTED)

    def test_rhai_is_tested_at_v3_and_at_its_newest_v5(self) -> None:
        # Operator 2026-12-10: "please make sure the most recent versions of
        # each mod are the ones being tested. rhai i know has one from the last
        # few weeks".
        mods = {m for t in t13.TESTS for m in t.mods}
        self.assertTrue({"rhai", "rhai-5"} <= mods)
        # Operator 2026-12-24: "yes non cheating RHAI should be on the table".
        self.assertTrue({"rhai-fair", "rhai-5-fair"} <= mods)
        self.assertEqual(rival_mods.REGISTRY["rhai-5"].workshop_id, 3840533557)

    def test_the_agents_are_the_harness_agents(self) -> None:
        for agent in (t13.FIRST, *t13.SECONDS):
            self.assertIn(agent, hotseat.AGENT_LANES)
        self.assertEqual(t13.HANDLES, hotseat.AGENT_HANDLES)

    def test_the_fewest_finished_deal_is_next_and_an_unfinished_one_again(self) -> None:
        first = t13.next_deal([])
        self.assertEqual((first.test.name, first.round, first.agents[0]), ("stock", 0, "holy"))
        done = {"t13": {"test": "stock", "victories_off": [], "second": first.second, "counted": True}}
        self.assertEqual(t13.next_deal([done]).test.name, "real-strategy")
        unfinished = {"t13": {**done["t13"], "counted": False}}
        self.assertEqual(t13.next_deal([unfinished]).test.name, "stock")

    def test_the_second_round_seats_the_second_agent_first(self) -> None:
        records = [{"t13": {"test": d.test.name, "victories_off": list(d.victories_off),
                            "second": d.second, "counted": True}} for d in t13.cycle()]
        again = t13.next_deal(records)
        self.assertEqual(again.round, 1)
        self.assertEqual(again.agents, (again.second, "holy"))


class CommandTest(unittest.TestCase):
    def test_the_table_is_six_players_at_prince_on_continents(self) -> None:
        cmd = t13.command(REAL, TRIAL, python="python3")
        self.assertEqual(cmd[1], str(t13.HERE / "civ6_hotseat.py"))
        flags = dict(zip(cmd[2::2], cmd[3::2]))
        self.assertEqual(flags["--players"], "6")
        self.assertEqual(flags["--civvis-seats"], "2")
        self.assertEqual(flags["--map"], "Continents.lua")
        self.assertEqual(flags["--map-size"], "MAPSIZE_SMALL")
        self.assertEqual(flags["--difficulty"], "DIFFICULTY_PRINCE")
        self.assertIn("--agents", cmd)
        self.assertEqual(cmd[cmd.index("--agents") + 1], "holy,tourist")
        self.assertEqual(cmd[cmd.index("--rival-mods") + 1], "real-strategy")
        self.assertEqual(cmd[cmd.index("--victories-off") + 1], "VICTORY_DIPLOMATIC")
        self.assertNotIn("--agent-cheat-level", cmd)

    def test_a_stock_table_names_no_mod_and_every_victory(self) -> None:
        cmd = t13.command(t13.Deal(t13.TESTS[0], (), "siege"), TRIAL)
        self.assertNotIn("--rival-mods", cmd)
        self.assertNotIn("--victories-off", cmd)

    def test_the_harness_accepts_the_command(self) -> None:
        # The harness's own parser and checks, up to the launch.
        cmd = t13.command(REAL, TRIAL)
        seen = {}
        original = hotseat.run

        def run(args):
            seen.update(vars(args))
            return 0
        hotseat.run = run
        try:
            import unittest.mock as mock
            with mock.patch.object(hotseat.rival_mods, "problem", lambda name: None), \
                    mock.patch.object(hotseat, "read_current", lambda: None):
                self.assertEqual(hotseat.main(cmd[2:]), 0)
        finally:
            hotseat.run = original
        self.assertEqual(seen["rival_mods"], ["real-strategy"])
        self.assertEqual(seen["victories_off"], ["VICTORY_DIPLOMATIC"])
        self.assertEqual((seen["players"], seen["civvis_seats"]), (6, 2))
        self.assertIsNone(seen["leader"], "random leaders")
        self.assertIsNone(seen["agent_cheat_level"])


class RecordTest(unittest.TestCase):
    def test_a_civvis_win_is_the_agents_and_ours_on_the_ledger(self) -> None:
        summary = t13.ledger_summary(table(), REAL)
        self.assertEqual(summary["by_player"]["winner"], "CultureShock")
        self.assertEqual(summary["by_player"]["winner_kind"], "civvis")
        self.assertEqual([p["name"] for p in summary["by_player"]["players"]],
                         ["LeapOfFaith", "CultureShock", "Real Strategy v2.3.1"])
        self.assertEqual(summary["by_player"]["players"][-1]["seats"], 4)
        row = ladder.result_row(ladder.result_entry(summary))
        self.assertEqual(row["outcome"], "win")
        self.assertEqual(row["civ"], "CIVILIZATION_GAUL+CIVILIZATION_KOREA")
        self.assertEqual(row["victory"], "VICTORY_CULTURE")
        self.assertEqual((row["players"], row["map"], row["difficulty"]),
                         (6, "Continents.lua", "DIFFICULTY_PRINCE"))
        self.assertEqual(row["turns"], 201)
        self.assertTrue(summary["t13"]["counted"])

    def test_every_mod_opponent_is_named_with_its_pinned_version(self) -> None:
        # Operator 2026-12-08: "lets make sure to label rhai and any other mods
        # with the correct version we are testing".
        self.assertEqual({test.name: test.label for test in t13.TESTS},
                         {"stock": "Firaxis AI", "real-strategy": "Real Strategy v2.3.1",
                          "rhai": "RHAI v3.2.8", "ai-plus": "AI+ (2019-03-15)",
                          "rhai-5": "RHAI v5.222 Beta (Settler discount)",
                          "rhai-fair": "RHAI v3.2.8 Fair", "rhai-5-fair": "RHAI v5.222 Fair"})

    def test_a_firaxis_ai_win_is_the_tests(self) -> None:
        result = {"kind": "victory", "team": 4, "victory": 0, "turn": 230, "ours": False,
                  "winner_seat": None, "members": [4], "victory_type": "VICTORY_TECHNOLOGY"}
        summary = t13.ledger_summary(table(result=result), REAL)
        self.assertEqual(summary["by_player"]["winner"], "Real Strategy v2.3.1")
        self.assertEqual(ladder.result_row(ladder.result_entry(summary))["outcome"], "rival_victory")

    def test_both_civvis_seats_out_is_the_tests_game(self) -> None:
        summary = t13.ledger_summary(table(result={"kind": "defeat", "turn": 150, "ours": False}), REAL)
        self.assertEqual((summary["by_player"]["winner"], summary["by_player"]["how"]),
                         ("Real Strategy v2.3.1", "CIVVIS eliminated"))
        self.assertEqual(ladder.result_row(ladder.result_entry(summary))["outcome"], "defeat")

    def test_a_table_with_no_result_or_the_wrong_opponent_counts_nowhere(self) -> None:
        for broken in (table(result=None, reason="Civ VI closed"),
                       table(setup_fault="rival AI mods none != requested ['real-strategy']")):
            summary = t13.ledger_summary(broken, REAL)
            self.assertFalse(summary["t13"]["counted"])
            self.assertIsNone(summary["by_player"])
            self.assertEqual(ladder.result_row(ladder.result_entry(summary))["outcome"], "unfinished")

    def test_the_victory_switches_are_where_the_site_reads_them(self) -> None:
        # beta/research_page.py `victories`: the game's own switches, `seat.victories`.
        summary = t13.ledger_summary(table(), REAL)
        self.assertEqual(summary["seat"]["victories"], {"diplomatic": False, "religious": True})
        self.assertEqual(summary["victories_off"], ["VICTORY_DIPLOMATIC"])

    def test_tally_combines_renamed_agents_old_and_new_wins(self) -> None:
        def won(name):
            return {"by_player": {"players": [{"kind": "civvis", "name": name}], "winner": name}}

        for old, current in (("HolyRoller", "LeapOfFaith"), ("TouristTrap", "CultureShock"),
                             ("MoonshotMaven", "MoonshotFactory")):
            self.assertEqual(t13.tally([won(old), won(current)]),
                             [{"name": current, "kind": "civvis", "games": 2, "seats": 2, "wins": 2}])

    def test_the_tally_counts_seats_and_wins(self) -> None:
        stock = t13.Deal(t13.TESTS[0], (), "siege")
        lost = {"kind": "victory", "team": 3, "victory": 0, "turn": 220, "ours": False,
                "winner_seat": None, "victory_type": "VICTORY_TECHNOLOGY"}
        rows = t13.tally([t13.ledger_summary(table(), REAL),
                          t13.ledger_summary(table(result=lost, seat_agents={"0": "holy", "1": "siege"}), stock)])
        by = {row["name"]: row for row in rows}
        self.assertEqual((by["LeapOfFaith"]["games"], by["LeapOfFaith"]["seats"], by["LeapOfFaith"]["wins"]), (2, 2, 0))
        self.assertEqual((by["CultureShock"]["wins"], by["Firaxis AI"]["wins"], by["Firaxis AI"]["seats"]), (1, 1, 4))
        self.assertEqual(rows[0]["wins"], 1)

    def test_the_record_round_trips_its_deal(self) -> None:
        summary = t13.ledger_summary(table(), REAL)
        self.assertEqual(t13.deal_of(summary), REAL)


class PlayTest(unittest.TestCase):
    def test_a_table_is_played_recorded_published_and_the_next_dealt(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root, hot = Path(tmp) / "t13", Path(tmp) / "hotseat"
            commands, published = [], []

            def runner(cmd):
                commands.append(cmd)
                tag = cmd[cmd.index("--tag") + 1]
                agents = cmd[cmd.index("--agents") + 1].split(",")
                (hot / tag).mkdir(parents=True)
                (hot / tag / "summary.json").write_text(json.dumps(
                    table(tag=tag, seat_agents={"0": agents[0], "1": agents[1]})))
                return 0

            code = t13.play(2, root=root, runner=runner, sleep=lambda s: None,
                            publisher=lambda tag, root: published.append(tag) or "published",
                            hotseat_runs=hot, ready=lambda deal: None)
            self.assertEqual(code, 0)
            self.assertEqual(len(commands), 2)
            self.assertEqual(len(published), 2)
            tests = [t13.deal_of(r).test.name for r in t13.records(root)]
            self.assertEqual(sorted(tests), ["real-strategy", "stock"])

    def test_a_busy_game_waits_and_a_refusal_stops(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            answers, waits = [t13.BUSY, t13.REFUSED], []
            code = t13.play(None, root=Path(tmp), runner=lambda cmd: answers.pop(0),
                            sleep=waits.append, publisher=lambda tag, root: "published",
                            hotseat_runs=Path(tmp), ready=lambda deal: None)
            self.assertEqual(code, t13.REFUSED)
            self.assertEqual(waits, [t13.RETRY_S])

    def test_a_missing_mod_is_fetched_before_its_table(self) -> None:
        held, fetched = set(), []
        problem = lambda name: None if name in held else f"{name} is not fetched"
        def fetcher(name):
            fetched.append(name)
            held.add(name)
        deal = t13.Deal(next(t for t in t13.TESTS if t.name == "rhai-5"), (), "siege")
        self.assertIsNone(t13.fetch_missing(deal, problem, fetcher))
        self.assertEqual(fetched, ["rhai-5"])
        self.assertIsNone(t13.fetch_missing(deal, problem, fetcher))
        self.assertEqual(fetched, ["rhai-5"], "a fetched mod is not fetched again")
        self.assertIsNone(t13.fetch_missing(t13.Deal(t13.TESTS[0], (), "siege"), problem,
                                            lambda name: self.fail("stock has no mod")))

    def test_a_mod_steam_will_not_hand_over_is_asked_for_again_then_stops_play(self) -> None:
        def fetcher(name):
            raise RuntimeError("a Civilization VI game is running")
        deal = t13.Deal(t13.TESTS[1], (), "siege")
        self.assertIn("game is running", t13.fetch_missing(deal, lambda name: "missing", fetcher))
        with tempfile.TemporaryDirectory() as tmp:
            waits = []
            code = t13.play(None, root=Path(tmp), runner=lambda cmd: self.fail("played"),
                            sleep=waits.append, ready=lambda deal: "not fetched")
            self.assertEqual(code, t13.REFUSED)
            self.assertEqual(waits, [t13.RETRY_S] * (t13.FETCH_TRIES - 1))

    def test_the_stop_file_ends_play(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / t13.STOP_FILE).write_text("")
            self.assertEqual(t13.play(None, root=Path(tmp), runner=lambda cmd: self.fail("played")), 0)

    def test_publish_writes_ledger_publish_log_on_success_and_failure(self) -> None:
        from unittest import mock

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            summary = t13.ledger_summary(table(), REAL)
            t13.write_record(summary, root)
            log = root / TRIAL / ladder.LEDGER_PUBLISH_LOG
            with mock.patch.object(ladder, "publish_run", side_effect=RuntimeError("offline")):
                with self.assertRaises(RuntimeError):
                    t13.publish(TRIAL, root)
            self.assertTrue(log.is_file())
            self.assertIn("publish failed: RuntimeError('offline')", log.read_text(encoding="utf-8"))
            with mock.patch.object(ladder, "publish_run", return_value="published"):
                self.assertEqual(t13.publish(TRIAL, root), "published")
            self.assertIn("published", log.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
