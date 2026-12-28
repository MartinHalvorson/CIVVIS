#!/usr/bin/env python3
"""Unit tests for tools/hotseat_testing_ledger.py."""

from __future__ import annotations

import base64
import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import hotseat_testing_ledger as ledger  # noqa: E402


def unattended_summary(**overrides) -> dict:
    base = {
        "tag": "hotseat-20261214T010000Z",
        "started": "2026-12-14T01:00:00Z",
        "utc": "2026-12-14T02:15:00Z",
        "players": 6,
        "civvis_seats": [0, 1],
        "seat_agents": {"0": "jack", "1": "holy"},
        "difficulty": "DIFFICULTY_DEITY",
        "map": "Continents.lua",
        "map_size": "MAPSIZE_SMALL",
        "speed": "GAMESPEED_ONLINE",
        "victories_off": ["VICTORY_DIPLOMATIC"],
        "rival_mods": [],
        "revision": "abc1234",
        "turn": 175,
        "result": {
            "kind": "victory",
            "ours": True,
            "winner_seat": 1,
            "victory_type": "VICTORY_RELIGIOUS",
            "turn": 175,
            "at": "2026-12-14T02:14:30Z",
        },
    }
    base.update(overrides)
    return base


MAJORS = [{"player": n, "team": n, "civ": f"CIVILIZATION_{n}", "leader": f"LEADER_{n}", "score": 100 + n}
          for n in range(6)]


def firaxis_self_play_summary(reading: dict | None = None, **overrides) -> dict:
    """A `civ6_play.py --firaxis-self-play` run's `summary.json`: the lane's
    own top-level keys and the `firaxis_self_play` block
    (`civ6_play.firaxis_self_play_summary`; `tools/test_civ6_firaxis_self_play.py`
    holds this file's line against the harness's own block)."""
    block = {
        "autoplay_started": True,
        "autoplay_engine_confirmed": True,
        "outcome": "victory",
        "victory_type": "VICTORY_TECHNOLOGY",
        "winner_team": 3,
        "winner": [{"player": 3, "civ": "CIVILIZATION_3", "leader": "LEADER_3", "score": 103}],
        "first_turn": 1,
        "first_turn_utc": "2026-11-24T17:49:40.250Z",
        "outcome_utc": "2026-11-24T17:54:15.500Z",
        "final_turn": 171,
        "play_seconds": 275.2,
        "run_seconds": 331.9,
        "majors": MAJORS,
    }
    block.update(reading or {})
    base = {
        "tag": "firaxis-selfplay-20261124T174852Z",
        "started_utc": "2026-11-24T17:48:52Z",
        "finished_utc": "2026-11-24T17:54:24Z",
        "difficulty": "DIFFICULTY_DEITY",
        "map_size": "MAPSIZE_SMALL",
        "speed": "GAMESPEED_ONLINE",
        "victories_off": [],
        "rival_mods": [],
        "outcome": None,
        "firaxis_self_play": block,
    }
    base.update(overrides)
    return base


class FiraxisSelfPlayRowTest(unittest.TestCase):
    """Operator, 2026-12-20: "Firaxis self-play should represent the previous
    potential speed/ability of self-play games within firaxis. say like 6
    firaxis ais competing in a hotseat game or whatever". A finished one is a
    line of the record, so the website can count it."""

    def test_a_won_game_is_a_table_with_no_seat_of_ours(self) -> None:
        row = ledger.firaxis_self_play_row(firaxis_self_play_summary())
        self.assertEqual(row, {
            "tag": "firaxis-selfplay-20261124T174852Z",
            "at": "2026-11-24T17:48:52Z",
            # To the second, the one shape the pages read.
            "ended": "2026-11-24T17:54:15Z",
            "players": 6,
            "civvis_seats": 0,
            "firaxis_seats": 6,
            "agents": [],
            "winner": "firaxis",
            "winner_civ": "CIVILIZATION_3",
            "result_kind": "victory",
            "victory": "VICTORY_TECHNOLOGY",
            "turn": 171,
            "map": None,
            "map_size": "MAPSIZE_SMALL",
            "speed": "GAMESPEED_ONLINE",
            "difficulty": "DIFFICULTY_DEITY",
            "victories_off": [],
            "diplomatic": True,
            "revision": None,
            # The whole run and the play alone: the speed timeline's two times.
            "seconds": 331.9,
            "play_seconds": 275.2,
        })

    def test_the_autoplay_running_out_of_turns_is_a_game_on_time(self) -> None:
        row = ledger.firaxis_self_play_row(firaxis_self_play_summary(
            {"outcome": "autoplay_end", "victory_type": None, "winner_team": None, "winner": None,
             "outcome_utc": None, "final_turn": 250}))
        self.assertEqual((row["result_kind"], row["winner"], row["victory"], row["turn"]), ("time", "time", "time", 250))
        self.assertNotIn("winner_civ", row)
        # With no stamp on the ending, the run's own end.
        self.assertEqual(row["ended"], "2026-11-24T17:54:24Z")

    def test_a_team_that_won_is_named_whole(self) -> None:
        row = ledger.firaxis_self_play_row(firaxis_self_play_summary(
            {"winner": [{"civ": "CIVILIZATION_1"}, {"civ": "CIVILIZATION_4"}, {"leader": "no civ"}, "not a seat"]}))
        self.assertEqual(row["winner_civ"], ["CIVILIZATION_1", "CIVILIZATION_4"])

    def test_the_seats_are_the_majors_the_game_named(self) -> None:
        row = ledger.firaxis_self_play_row(firaxis_self_play_summary({"majors": MAJORS[:2] + ["not a seat"]}))
        self.assertEqual((row["players"], row["firaxis_seats"], row["civvis_seats"]), (2, 2, 0))

    def test_what_the_run_was_set_up_with_is_kept(self) -> None:
        row = ledger.firaxis_self_play_row(firaxis_self_play_summary(
            map="Continents.lua", revision="abc1234", victories_off=["VICTORY_DIPLOMATIC"], rival_mods=["rhai-5"]))
        self.assertEqual((row["map"], row["revision"], row["victories_off"], row["diplomatic"], row["rival_mods"]),
                         ("Continents.lua", "abc1234", ["VICTORY_DIPLOMATIC"], False, ["rhai-5"]))
        self.assertNotIn("rival_mods", ledger.firaxis_self_play_row(firaxis_self_play_summary()))

    def test_a_run_that_is_not_a_finished_game_of_it_is_refused(self) -> None:
        for reading, overrides, why in (
            ({"outcome": None}, {}, "no ending"),
            ({"outcome": "stopped"}, {}, "no ending"),
            ({"autoplay_started": False}, {}, "never took our seat"),
            ({"autoplay_started": None}, {}, "never took our seat"),
            ({"majors": None}, {}, "fewer than two major seats"),
            ({"majors": MAJORS[:1]}, {}, "fewer than two major seats"),
            ({}, {"tag": ""}, "no tag"),
        ):
            with self.subTest(reading=reading, overrides=overrides):
                with self.assertRaises(ledger.NotRecorded) as refused:
                    ledger.firaxis_self_play_row(firaxis_self_play_summary(reading, **overrides))
                self.assertIn(why, str(refused.exception))
        for not_one in ({}, {"firaxis_self_play": None}, {"firaxis_self_play": "yes"}, None, unattended_summary()):
            with self.subTest(summary=not_one):
                self.assertFalse(ledger.is_firaxis_self_play(not_one))
                with self.assertRaises(ledger.NotRecorded):
                    ledger.firaxis_self_play_row(not_one)

    def test_a_stamp_is_kept_to_the_second_or_not_at_all(self) -> None:
        self.assertEqual(ledger.whole_second("2026-11-24T17:54:15.500Z"), "2026-11-24T17:54:15Z")
        self.assertEqual(ledger.whole_second("2026-11-24T17:54:15Z"), "2026-11-24T17:54:15Z")
        for unread in (None, "", "2026-11-24", "2026-11-24T17:54:15", "2026-13-40T17:54:15Z", "yesterdayZ", 12):
            self.assertIsNone(ledger.whole_second(unread), unread)

    def test_the_command_records_either_harness_s_run(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "firaxis-selfplay-20261124T174852Z"
            run_dir.mkdir()
            (run_dir / "summary.json").write_text(json.dumps(firaxis_self_play_summary()))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = ledger.main(["record", str(run_dir), "--dry-run"])
            self.assertEqual(code, 0)
            self.assertEqual(json.loads(out.getvalue()), ledger.firaxis_self_play_row(firaxis_self_play_summary()))
            # Published through the one door, and said as what it is.
            sent: list[dict] = []
            out = io.StringIO()
            with patch.object(ledger, "publish", side_effect=lambda row, **_: sent.append(row) or "published"), \
                    contextlib.redirect_stdout(out):
                code = ledger.main(["record", str(run_dir)])
            self.assertEqual(code, 0)
            self.assertEqual(sent, [ledger.firaxis_self_play_row(firaxis_self_play_summary())])
            self.assertIn("published", out.getvalue())
            self.assertIn("6 Firaxis (Firaxis self-play)", out.getvalue())
            self.assertIn("winner=firaxis (technology, turn 171)", out.getvalue())
            # One that never finished is refused, as a table's is.
            (run_dir / "summary.json").write_text(json.dumps(firaxis_self_play_summary({"outcome": None})))
            err = io.StringIO()
            with patch.object(ledger, "publish") as publish, contextlib.redirect_stderr(err):
                code = ledger.main(["record", str(run_dir)])
            self.assertEqual(code, 2)
            publish.assert_not_called()
            self.assertIn("not recorded", err.getvalue())

    def test_the_line_goes_on_the_record_beside_the_tables(self) -> None:
        table = ledger.game_row(unattended_summary())
        stored = {"file": [ledger.rows_text({table["tag"]: table}), "sha-1"]}

        def fake_api(repo, *args, body=None):
            if "-X" in args:
                sent = json.loads(body)
                stored["file"] = [base64.b64decode(sent["content"]).decode(), "sha-2"]
                return 0, b"{}", ""
            return 0, json.dumps({"content": base64.b64encode(stored["file"][0].encode()).decode(),
                                  "sha": stored["file"][1]}).encode(), ""

        row = ledger.firaxis_self_play_row(firaxis_self_play_summary())
        self.assertEqual(ledger.publish(row, api=fake_api, repo=Path("/tmp")), "published")
        self.assertEqual(ledger.publish(row, api=fake_api, repo=Path("/tmp")), "already")
        rows = ledger.parse_rows(stored["file"][0])
        self.assertEqual(sorted(rows), ["firaxis-selfplay-20261124T174852Z", "hotseat-20261214T010000Z"])
        self.assertEqual(rows["firaxis-selfplay-20261124T174852Z"], row)
        self.assertEqual(rows["hotseat-20261214T010000Z"], table)


class GameRowTest(unittest.TestCase):
    def test_finished_unattended_civvis_victory(self) -> None:
        row = ledger.game_row(unattended_summary(rival_mods=["romanholiday"]))
        self.assertEqual(row["tag"], "hotseat-20261214T010000Z")
        self.assertEqual(row["at"], "2026-12-14T01:00:00Z")
        self.assertEqual(row["ended"], "2026-12-14T02:14:30Z")
        self.assertEqual(row["players"], 6)
        self.assertEqual(row["civvis_seats"], 2)
        self.assertEqual(row["firaxis_seats"], 4)
        self.assertEqual(row["agents"], ["jack", "holy"])
        self.assertEqual(row["winner"], "holy")
        self.assertEqual(row["result_kind"], "victory")
        self.assertEqual(row["victory"], "VICTORY_RELIGIOUS")
        self.assertEqual(row["turn"], 175)
        self.assertEqual(row["diplomatic"], False)
        self.assertEqual(row["rival_mods"], ["romanholiday"])

    def test_ffa_keeps_the_host_team_order_and_the_active_rival(self) -> None:
        order = [5, 1, 4, 7, 0, 2]
        read = {"free_for_all": True, "teams": order}
        summary = unattended_summary(free_for_all=True, seats={"0": read, "1": read},
                                     rival_mods=["rhai-5"], rival_mods_active=["rhai-5"])
        row = ledger.game_row(summary)
        self.assertIs(row["free_for_all"], True)
        self.assertEqual(row["free_for_all_teams"], order)
        self.assertEqual(row["rival_mods_active"], ["rhai-5"])
        self.assertEqual((row["winner"], row["victory"]), ("holy", "VICTORY_RELIGIOUS"))

    def test_never_infer_the_field_from_a_tag_or_requested_settings(self) -> None:
        old = ledger.game_row(unattended_summary(tag="rhai5-ffa-old", rival_mods=["rhai-5"]))
        self.assertNotIn("free_for_all", old)
        self.assertNotIn("rival_mods_active", old)
        stock = ledger.game_row(unattended_summary(free_for_all=False, rival_mods_active=[]))
        self.assertIs(stock["free_for_all"], False)
        self.assertEqual(stock["rival_mods_active"], [])
        self.assertNotIn("free_for_all_teams", stock)
        for invalid in (None, "rhai-5", [None], [""]):
            self.assertNotIn("rival_mods_active", ledger.game_row(unattended_summary(rival_mods_active=invalid)))

    def test_an_incomplete_or_conflicting_reading_cannot_confirm_a_ffa(self) -> None:
        read = {"free_for_all": True, "teams": list(range(6))}
        invalid = [
            [0, 1, 2], [0, 1, 2, 3, 4, 4], [1, 0, 2, 3, 4, 5],
            [-1, 1, 2, 3, 4, 5], [False, 1, 2, 3, 4, 5], [0, 1, 2, 3, 4, "5"],
        ]
        for bad in [None, {}, dict(read, free_for_all=False)] + [dict(read, teams=t) for t in invalid]:
            with self.subTest(bad=bad):
                row = ledger.game_row(unattended_summary(free_for_all=True, seats={"0": read, "1": bad}))
                self.assertNotIn("free_for_all", row)
                self.assertNotIn("free_for_all_teams", row)

    def test_the_controller_seats_and_team_vector_must_fit_the_table(self) -> None:
        read = {"free_for_all": True, "teams": list(range(6))}
        game = unattended_summary(free_for_all=True, seats={0: read, 1: read, 6: read, -1: read})
        for seats in ([0, 6], [0, -1], [0, 0]):
            with self.subTest(seats=seats):
                self.assertIsNone(ledger.confirmed_ffa_teams([game], seats, 6))
        for wrong in ([0, 1, 2, 3, 4, 5, 0], tuple(range(6))):
            malformed = dict(read, teams=wrong)
            game["seats"] = {"0": malformed, "1": malformed}
            self.assertNotIn("free_for_all", ledger.game_row(game))

    def test_a_resume_can_supply_an_eliminated_seats_reading_but_must_agree(self) -> None:
        read = {"free_for_all": True, "teams": list(range(6))}
        last = unattended_summary(free_for_all=True, seats={"1": read}, rival_mods_active=["rhai-5"])
        first = dict(last, seats={"0": read, "1": read}, result=None)
        self.assertNotIn("free_for_all", ledger.game_row(last))
        resumed = ledger.game_row(last, earlier=[first])
        self.assertEqual(resumed["free_for_all_teams"], read["teams"])
        self.assertEqual(resumed["rival_mods_active"], ["rhai-5"])
        mismatch = dict(first, seats={"0": dict(read, teams=[5, 4, 3, 2, 1, 0])}, rival_mods_active=[])
        row = ledger.game_row(last, earlier=[mismatch])
        self.assertNotIn("free_for_all", row)
        self.assertNotIn("rival_mods_active", row)
        full = dict(last, seats=first["seats"])
        for previous in (dict(first, seats={}), dict(first, free_for_all=False), dict(first, players=5)):
            self.assertNotIn("free_for_all", ledger.game_row(full, earlier=[previous]))

    def test_finished_unattended_firaxis_win_and_defeat_and_time(self) -> None:
        firaxis_win = ledger.game_row(unattended_summary(
            result={"kind": "victory", "ours": False, "victory_type": "VICTORY_TECHNOLOGY", "turn": 210}
        ))
        self.assertEqual(firaxis_win["winner"], "firaxis")
        self.assertEqual(firaxis_win["victory"], "VICTORY_TECHNOLOGY")

        defeat = ledger.game_row(unattended_summary(
            result={"kind": "defeat", "turn": 90}
        ))
        self.assertEqual(defeat["winner"], "firaxis")
        self.assertEqual(defeat["victory"], "elimination")

        time_end = ledger.game_row(unattended_summary(
            civvis_seats=[0, 1], players=2,
            result={"kind": "time", "turn": 250},
        ))
        self.assertEqual(time_end["firaxis_seats"], 0)
        self.assertEqual(time_end["winner"], "time")
        self.assertEqual(time_end["victory"], "time")

    def test_records_aligned_agent_and_firaxis_cheat_levels(self) -> None:
        boosted = ledger.game_row(unattended_summary(
            civvis_seats=[0, 2],
            seat_agents={"0": "jack", "2": "holy"},
            seat_cheat_levels={"2": 2},
            result={"kind": "victory", "ours": True, "winner_seat": 2,
                    "victory_type": "VICTORY_RELIGIOUS", "turn": 160, "at": "2026-12-14T02:00:00Z"},
        ))
        self.assertEqual(boosted["seat_cheat_levels"], {"2": 2})
        self.assertEqual(boosted["agent_cheat_levels"], [0, 2])
        self.assertEqual(boosted["winner_cheat_level"], 2)

        # Winning CIVVIS seat with default cheat 0 records 0; Firaxis win or missing winner_seat omits it.
        unboosted_winner = ledger.game_row(unattended_summary(
            civvis_seats=[0, 2],
            seat_agents={"0": "jack", "2": "holy"},
            seat_cheat_levels={"2": 2},
            result={"kind": "victory", "ours": True, "winner_seat": 0,
                    "victory_type": "VICTORY_RELIGIOUS", "turn": 160, "at": "2026-12-14T02:00:00Z"},
        ))
        self.assertEqual(unboosted_winner["winner_cheat_level"], 0)
        ai_won = ledger.game_row(unattended_summary(
            civvis_seats=[0, 2],
            seat_agents={"0": "jack", "2": "holy"},
            seat_cheat_levels={"2": 2},
            result={"kind": "victory", "ours": False, "winner_seat": 3,
                    "victory_type": "VICTORY_TECHNOLOGY", "turn": 160, "at": "2026-12-14T02:00:00Z"},
        ))
        self.assertNotIn("winner_cheat_level", ai_won)
        no_seat = ledger.game_row(unattended_summary(
            civvis_seats=[0, 2],
            seat_agents={"0": "jack", "2": "holy"},
            seat_cheat_levels={"2": 2},
            result={"kind": "victory", "ours": True,
                    "victory_type": "VICTORY_RELIGIOUS", "turn": 160, "at": "2026-12-14T02:00:00Z"},
        ))
        self.assertNotIn("winner_cheat_level", no_seat)

        lv9 = ledger.game_row(unattended_summary(
            players=6,
            civvis_seats=[0, 1, 2],
            seat_agents={"0": "jack", "1": "holy", "2": "siege"},
            difficulty="DIFFICULTY_PRINCE",
            rival_difficulty="DIFFICULTY_DEITY",
            firaxis_cheat_levels={"3": 5, "4": 6},
            result={"kind": "victory", "ours": False, "winner_seat": 4,
                    "victory_type": "VICTORY_TECHNOLOGY", "turn": 140, "at": "2026-12-14T02:00:00Z"},
        ))
        self.assertEqual(lv9["firaxis_cheat_levels"], {"3": 5, "4": 6})
        self.assertEqual(lv9["firaxis_levels"], [9, 10, 8])
        self.assertEqual(lv9["winner_firaxis_level"], 10)

        # Single Firaxis seat (duel) records `firaxis_levels`, omits `winner_firaxis_level` when CIVVIS wins,
        # and pure self-play (0 Firaxis seats) or unknown difficulty omits `firaxis_levels`.
        duel_ai = ledger.game_row(unattended_summary(
            players=2,
            civvis_seats=[0],
            seat_agents={"0": "siege"},
            difficulty="DIFFICULTY_PRINCE",
            rival_difficulty="DIFFICULTY_DEITY",
            firaxis_cheat_levels={"1": 5},
            result={"kind": "victory", "ours": True, "winner_seat": 0,
                    "victory_type": "VICTORY_CONQUEST", "turn": 90, "at": "2026-12-14T02:00:00Z"},
        ))
        self.assertEqual(duel_ai["firaxis_levels"], [9])
        self.assertNotIn("winner_firaxis_level", duel_ai)
        self_play_only = ledger.game_row(unattended_summary(
            players=2, civvis_seats=[0, 1], seat_agents={"0": "jack", "1": "holy"},
            firaxis_cheat_levels={"2": 5},
        ))
        self.assertNotIn("firaxis_levels", self_play_only)
        unknown_diff = ledger.game_row(unattended_summary(
            difficulty="DIFFICULTY_UNKNOWN", firaxis_cheat_levels={"3": 5},
        ))
        self.assertNotIn("firaxis_levels", unknown_diff)

    def test_rejects_person_centaur_unfinished_and_faulted_runs(self) -> None:
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(person="dev", person_seat=0))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(person_seat=0))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(), earlier=[{"tag": "first", "person": "dev", "person_seat": 0}])
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(result=None))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(setup_fault="VICTORY_DIPLOMATIC still on"))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(civvis_seats=[]))


class SavedRivalsTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.saves = self.root / "Hotseat"
        self.saves.mkdir()
        self.run = self.root / "table-T1"
        self.run.mkdir()
        self.row = {"rival_mods_active": ["rhai-5"]}
        self.header = b"CIV6\x01\0" + b"4d2c8b16-7e05-49af-a3c1-6b90d5f2e841\0"
        self.rhai = ledger.rival_mods.REGISTRY["rhai-5"].mod_id.upper().encode() + b"\0"
        self.extra = ledger.rival_mods.OWN_MOD_ID.encode() + b"\0"

    def test_run_row_checks_only_its_own_numbered_saves(self) -> None:
        read = {"free_for_all": True, "teams": list(range(6))}
        summary = unattended_summary(tag=self.run.name, seats={"0": read, "1": read}, free_for_all=True,
                                     rival_mods=["rhai-5"], rival_mods_active=["rhai-5"])
        (self.run / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
        for name in ("other-T010", "table-T1-Tbackup", "table-T1-other-T020"):
            (self.saves / (name + ".Civ6Save")).write_bytes(self.header + self.extra)
        (self.saves / "table-T1-T010.Civ6Save").write_bytes(self.header + self.rhai)
        with patch.object(ledger.civ6_env, "saves_dir", return_value=self.root):
            result = ledger.run_row(self.run)
        self.assertEqual(result["rival_saves_checked"], 1)
        self.assertEqual(result["rival_mods_in_saves"], ["rhai-5"])
        self.assertIs(result["rival_mods_match_saves"], True)

    def test_a_second_ai_in_an_earlier_save_overrules_a_clean_finish(self) -> None:
        (self.saves / "old-T010.Civ6Save").write_bytes(self.header + self.rhai + self.extra)
        (self.saves / "old-T020.Civ6Save").write_bytes(self.header + self.rhai)
        runs = [self.run, self.root / "old"]
        ledger.add_saved_rivals(self.row, runs, self.saves)
        self.assertEqual(self.row["rival_mods_active"], ["rhai-5"])
        self.assertEqual(self.row["rival_mods_in_saves"], ["civvis-ai-fix", "rhai-5"])
        self.assertEqual(self.row["rival_saves_checked"], 2)
        self.assertIs(self.row["rival_mods_match_saves"], False)

    def test_keep_reading_after_an_unusable_file_but_do_not_certify_partial_evidence(self) -> None:
        first = self.saves / "table-T1-T010.Civ6Save"
        good = self.saves / "table-T1-T020.Civ6Save"
        good.write_bytes(self.header + self.rhai)
        unrelated = self.saves / "other-T001.Civ6Save"
        open_file = Path.open

        for error in ("link", "unreadable", "truncated"):
            def reader(path, *args, **kwargs):
                if path == first and error == "unreadable":
                    raise OSError("could not read the first save")
                return open_file(path, *args, **kwargs)

            first.write_bytes(b"CIV6" if error == "truncated" else self.header + self.extra)
            row = dict(self.row)
            with self.subTest(error=error), patch.object(Path, "open", reader), \
                    patch.object(Path, "is_symlink", lambda path: path == first and error == "link"), \
                    patch.object(Path, "glob", return_value=[unrelated, first, good]):
                ledger.add_saved_rivals(row, [self.run], self.saves)
                self.assertNotIn("rival_mods_match_saves", row)
                self.assertEqual(row["rival_mods_in_saves"], ["rhai-5"])
                self.assertEqual(row["rival_saves_checked"], 1)

    def test_inspect_the_header_without_loading_whole_saves(self) -> None:
        path = self.saves / "table-T1-T010.Civ6Save"
        path.touch()
        with patch.object(Path, "open") as opened:
            stream = opened.return_value.__enter__.return_value
            stream.read.return_value = self.header + self.rhai
            ledger.add_saved_rivals(self.row, [self.run], self.saves)
            self.assertEqual(stream.read.call_count, 1)
            size, = stream.read.call_args.args
            self.assertGreater(size, 0)
            self.assertLessEqual(size, 64 * 1024)
            self.assertIs(self.row["rival_mods_match_saves"], True)

    def test_missing_unreadable_or_partial_evidence_does_not_confirm_a_field(self) -> None:
        ledger.add_saved_rivals(self.row, [self.run], self.saves)
        self.assertNotIn("rival_mods_in_saves", self.row)
        (self.saves / "table-T1-T010.Civ6Save").write_bytes(self.header + self.rhai)
        row = {}
        ledger.add_saved_rivals(row, [self.run], self.saves)
        self.assertNotIn("rival_mods_match_saves", row)
        ledger.add_saved_rivals(self.row, [self.run, self.root / "old"], self.saves)
        self.assertNotIn("rival_mods_match_saves", self.row)
        for bad in (b"CIV6" + self.rhai, b"bad" + self.header + self.rhai):
            (self.saves / "table-T1-T020.Civ6Save").write_bytes(bad)
            row = dict(self.row)
            ledger.add_saved_rivals(row, [self.run], self.saves)
            self.assertNotIn("rival_mods_match_saves", row)
            self.assertEqual(row["rival_saves_checked"], 1)


class PublishAndCliTest(unittest.TestCase):
    def test_publish_creates_dedups_and_retries_race(self) -> None:
        stored: dict[str, tuple[str, str]] = {}
        puts = []

        def fake_api(repo, *args, body=None):
            if "-X" in args and "PUT" in args:
                payload = json.loads(body.decode("utf-8"))
                puts.append(payload)
                if len(puts) == 1:
                    # Simulate one compare-and-swap conflict on the first write.
                    return 1, b"", "HTTP 409 conflict"
                text = base64.b64decode(payload["content"]).decode("utf-8")
                stored["file"] = (text, f"sha-{len(puts)}")
                return 0, b"{}", ""
            if "file" not in stored:
                return 1, b"", "HTTP 404 Not Found"
            text, sha = stored["file"]
            out = json.dumps({"sha": sha, "content": base64.b64encode(text.encode()).decode()}).encode()
            return 0, out, ""

        row1 = ledger.game_row(unattended_summary())
        self.assertEqual(ledger.publish(row1, api=fake_api, repo=Path("/tmp")), "published")
        self.assertEqual(len(puts), 2)
        self.assertEqual(ledger.publish(row1, api=fake_api, repo=Path("/tmp")), "already")
        # Same start timestamp under a resumed run tag is deduplicated.
        row_resumed = ledger.game_row(unattended_summary(tag="hotseat-20261214T010000Z-resume"))
        self.assertEqual(ledger.publish(row_resumed, api=fake_api, repo=Path("/tmp")),
                         "already, as hotseat-20261214T010000Z")
        # A distinct game is appended.
        row2 = ledger.game_row(unattended_summary(
            tag="hotseat-20261214T050000Z",
            started="2026-12-14T05:00:00Z",
            utc="2026-12-14T06:00:00Z",
        ))
        self.assertEqual(ledger.publish(row2, api=fake_api, repo=Path("/tmp")), "published")
        rows = ledger.parse_rows(stored["file"][0])
        self.assertEqual(sorted(rows), ["hotseat-20261214T010000Z", "hotseat-20261214T050000Z"])

    def test_cli_record_dry_run_and_centaur_chain_rejection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            run_dir = root / "hotseat-auto-1"
            run_dir.mkdir()
            (run_dir / "summary.json").write_text(json.dumps(unattended_summary(tag="hotseat-auto-1")))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = ledger.main(["record", str(run_dir), "--dry-run"])
            self.assertEqual(code, 0)
            parsed = json.loads(out.getvalue())
            self.assertEqual(parsed["tag"], "hotseat-auto-1")

            # Now simulate an unattended run resumed from a person's run.
            first = root / "dev-run-1"
            first.mkdir()
            (first / "summary.json").write_text(json.dumps({"tag": "dev-run-1", "person": "dev", "person_seat": 0}))
            resumed = root / "centaur-run-2"
            resumed.mkdir()
            (resumed / "table.json").write_text(json.dumps({"resumed_from": "dev-run-1"}))
            (resumed / "summary.json").write_text(json.dumps(unattended_summary(tag="centaur-run-2")))
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                code = ledger.main(["record", str(resumed), "--dry-run"])
            self.assertEqual(code, 2)
            self.assertIn("centaur", err.getvalue())

    def test_cli_list_prints_readable_lines(self) -> None:
        row = ledger.game_row(unattended_summary())
        text = ledger.rows_text({row["tag"]: row})
        out = io.StringIO()
        with patch.object(ledger, "branch_record", return_value=(text, "sha-1")), \
                contextlib.redirect_stdout(out):
            code = ledger.main(["list"])
        self.assertEqual(code, 0)
        self.assertIn("2 CIVVIS + 4 Firaxis", out.getvalue())
        self.assertIn("hotseat-20261214T010000Z", out.getvalue())


if __name__ == "__main__":
    unittest.main()
