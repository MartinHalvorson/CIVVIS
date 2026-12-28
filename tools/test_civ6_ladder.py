#!/usr/bin/env python3
"""The ladder records itself: live ledger, idempotence, backfill, staleness."""

from __future__ import annotations

import io
import json
import os
import shutil
import sys
import threading
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime, timezone
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import call, patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_ladder  # noqa: E402


def summary(tag: str, *, won: bool = False, configured: bool = True,
            difficulty: str = "DIFFICULTY_SETTLER",
            finished: str = "2026-08-16T12:00:00Z", **extra) -> dict:
    body = {
        "tag": tag,
        "finished_utc": finished,
        "difficulty": difficulty,
        "configured": configured,
        "last_turn": 100,
        "last_score": 200,
        "map_size": "MAPSIZE_TINY",
        "speed": "GAMESPEED_ONLINE",
        "reason": "stopped",
        "outcome": {"kind": "victory", "won": won, "victory": 3}
                   if won else None,
    }
    body.update(extra)
    return body


def write_run(runs: Path, body: dict) -> Path:
    run_dir = runs / body["tag"]
    run_dir.mkdir(parents=True)
    path = run_dir / "summary.json"
    path.write_text(json.dumps(body))
    return path


class LedgerCase(unittest.TestCase):
    """Shared temp-dir harness: runs dir, live ledger, patched snapshot."""

    def setUp(self):
        self._tmp = TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        root = Path(self._tmp.name)
        self.runs = root / "control"
        self.runs.mkdir()
        self.ledger = civ6_ladder.live_ledger_for(self.runs)
        self.snapshot = root / "civ6_ladder.json"
        self.markdown = root / "CIV6_LADDER.md"
        # Point the module's committed-snapshot default at a temp path so a
        # test can never seed from — or write over — the real docs record.
        self._data, civ6_ladder.DATA = civ6_ladder.DATA, self.snapshot
        self._ledger_md, civ6_ladder.LEDGER = civ6_ladder.LEDGER, self.markdown
        self.addCleanup(lambda: setattr(civ6_ladder, "DATA", self._data))
        self.addCleanup(lambda: setattr(civ6_ladder, "LEDGER", self._ledger_md))

    def state(self) -> dict:
        return json.loads(self.ledger.read_text())


def recovered_events(runs, root_tag, current_tag):
    from civ6_conquest import write_recovery_chain
    home = {"x": 0, "y": 0, "original_owner": 0, "original_capital": True}
    captured = {"x": 4, "y": 0, "original_owner": 3, "original_capital": False}
    profile = {"local_player": 0, "civ": "CIVILIZATION_GRAN_COLOMBIA",
               "leader": "LEADER_SIMON_BOLIVAR", "difficulty": "DIFFICULTY_KING",
               "players": 4, "city_states": 6, "map": "Pangaea.lua", "size": "MAPSIZE_TINY",
               "speed": "GAMESPEED_ONLINE", "ruleset": "RULESET_EXPANSION_2",
               "max_turns": 250, "modes": [], "victories": {"conquest": True, "score": True}}
    for tag, turns in ((root_tag, range(1, 4)), (current_tag, range(2, 5))):
        directory = runs / tag
        directory.mkdir(exist_ok=True)
        rows = [dict(profile, kind="seat", run=tag)]
        rows += [{"kind": "state", "run": tag, "turn": turn, "rivals": [{"player": 3}],
                  "cities": [home, captured] if turn >= 2 else [home]} for turn in turns]
        (directory / "events.jsonl").write_text("\n".join(json.dumps(row) for row in rows) + "\n")
    write_recovery_chain(runs, root_tag, [{"tag": current_tag, "from_turn": 3,
                                        "save": "AutoSave_0200.Civ6Save"}])


class SavedBoardDiagnostics(LedgerCase):
    def test_saved_board_win_does_not_claim_a_rung_or_enter_attempts(self):
        body = summary("saved-win", won=True, diagnostic={"label": "late ballot"})
        path = write_run(self.runs, body)
        self.assertFalse(civ6_ladder.record_summary(path, self.ledger))
        self.assertFalse(self.ledger.exists())
        state = {"attempts": [], "wins": {}}
        self.assertFalse(civ6_ladder.apply(state, body))
        self.assertEqual(state, {"attempts": [], "wins": {}})

    def test_prelaunch_marker_excludes_unlabeled_partial_and_backfilled_summaries(self):
        fresh = write_run(self.runs, summary("fresh"))
        civ6_ladder.record_summary(fresh, self.ledger)
        for tag, marker in (("saved-root", '{"label":"native denial","root_tag":"saved-root"}'),
                            ("saved-root-cont1", '{"label":"native denial","root_tag":"saved-root"}'),
                            ("broken-marker", "{"), ("empty-marker", "{}")):
            path = write_run(self.runs, summary(tag, won=True, partial=True))
            (path.parent / "native-diagnostic.json").write_text(marker)
            self.assertFalse(civ6_ladder.record_summary(path, self.ledger))
            enriched = civ6_ladder.with_diagnostic(json.loads(path.read_text()), path)
            self.assertIn("diagnostic", enriched)
        civ6_ladder.sync(self.runs, self.ledger, quiet=True, snapshot=self.snapshot)
        self.assertEqual([row["tag"] for row in self.state()["attempts"]], ["fresh"])

    def test_normal_recovery_remains_eligible(self):
        path = write_run(self.runs, summary("normal-cont1", won=True))
        self.assertTrue(civ6_ladder.record_summary(path, self.ledger))
        self.assertEqual(self.state()["attempts"][0]["tag"], "normal-cont1")


class RecordsItself(LedgerCase):
    def test_recovery_scopes_are_recorded_by_live_and_backfill_paths(self):
        for tag, live in (("recovery-live", True), ("recovery-backfill", False)):
            path = write_run(self.runs, summary(tag))
            recovered_events(self.runs, tag + "-root", tag)
            if live:
                civ6_ladder.record_summary(path, self.ledger)
            else:
                civ6_ladder.sync(self.runs, self.ledger, quiet=True, snapshot=self.snapshot)
            row = next(row for row in self.state()["attempts"] if row["tag"] == tag)
            self.assertEqual(row["conquest"]["scope"], "run_segment")
            self.assertTrue(row["conquest"]["first_major_city_held"]["present_at_first_frame"])
            self.assertEqual(row["game_conquest"]["scope"], "recovered_game_path")
            self.assertEqual(row["game_conquest"]["first_major_city_held"],
                             {"observed_turn": 2, "present_at_first_frame": False})
            self.assertEqual(row["game_conquest"]["foreign_major_cities_held_final"], 1)
            self.assertEqual(row["recovery_chain"]["current"], tag)

    def test_existing_segment_result_does_not_bypass_recovery_accounting(self):
        path = write_run(self.runs, summary("recovery", conquest={"scope": "run_segment"}))
        recovered_events(self.runs, "original", "recovery")
        got = civ6_ladder.with_conquest(json.loads(path.read_text()), path)
        self.assertEqual(got["conquest"], {"scope": "run_segment"})
        self.assertTrue(got["game_conquest"]["available"])

    def test_missing_recovery_history_preserves_the_segment_result(self):
        path = write_run(self.runs, summary("recovery"))
        recovered_events(self.runs, "original", "recovery")
        (self.runs / "original" / "events.jsonl").unlink()
        civ6_ladder.record_summary(path, self.ledger)
        row = self.state()["attempts"][0]
        self.assertEqual(row["conquest"]["foreign_major_cities_held_final"], 1)
        self.assertFalse(row["game_conquest"]["available"])

    def test_native_conquest_is_recorded_by_both_live_and_backfill_paths(self):
        for tag, live in (("native-live", True), ("native-backfill", False)):
            path = write_run(self.runs, summary(tag))
            rows = [{"kind": "seat", "local_player": 0},
                    {"kind": "state", "turn": 100,
                     "rivals": [{"player": 2}], "minors": [{"player": 8}],
                     "cities": [{"x": 4, "y": 5, "original_owner": 2, "original_capital": True},
                                {"x": 6, "y": 5, "original_owner": 8, "original_capital": True}]}]
            (path.parent / "events.jsonl").write_text("\n".join(json.dumps(row) for row in rows))
            if live:
                civ6_ladder.record_summary(path, self.ledger)
            else:
                civ6_ladder.sync(self.runs, self.ledger, quiet=True, snapshot=self.snapshot)
            row = next(row for row in self.state()["attempts"] if row["tag"] == tag)
            self.assertEqual(row["conquest"]["foreign_major_original_capitals_held_final"], 1)
            self.assertEqual(row["conquest"]["foreign_minor_cities_held_final"], 1)

    def test_existing_conquest_evidence_survives_without_raw_events(self):
        evidence = {"scope": "run_segment", "foreign_major_original_capitals_held_final": 2}
        path = write_run(self.runs, summary("native-preserved", conquest=evidence))
        civ6_ladder.record_summary(path, self.ledger)
        self.assertEqual(self.state()["attempts"][0]["conquest"], evidence)

    def test_the_deal_lane_is_summed_onto_the_ledger(self):
        events = self.runs / "civvis-20260824T230000Z" / "events.jsonl"
        events.parent.mkdir(parents=True, exist_ok=True)
        lines = [
            {"kind": "turn", "ctx": "agent", "turn": 5},
            {"kind": "deal_session", "phase": "opening", "target": 3},
            {"kind": "deal_session", "phase": "asked", "target": 3},
            {"kind": "deal_session", "phase": "answered", "target": 3},
            {"kind": "deal_closed", "target": 3, "gold": 90},
            {"kind": "deal_session", "phase": "closed", "target": 3},
            {"kind": "deal_session", "phase": "opening", "target": 4},
            {"kind": "deal_session", "phase": "unanswered", "target": 4},
            {"kind": "deal_expired", "target": 4},
            {"kind": "deal_session", "phase": "opening", "target": 5},
            {"kind": "deal_session", "phase": "answered", "target": 5},
            {"kind": "deal_declined", "target": 5, "worth": 20},
            {"kind": "peace_response", "target": 6, "accepted": True},
            {"kind": "peace_response", "target": 7, "accepted": False},
            {"kind": "deal_sessions_stood_down", "unanswered": 3},
        ]
        with events.open("w") as handle:
            for line in lines:
                handle.write(json.dumps(line) + "\n")
            handle.write('{"kind": "deal_closed", "tru')  # a torn tail line
        self.assertEqual(civ6_ladder.deal_totals(events), {
            "sessions_opened": 3, "sessions_answered": 2,
            "sessions_unanswered": 1, "stood_down": True,
            "closed": 1, "declined": 1, "expired": 1,
            "peace_accepted": 1, "peace_refused": 1,
        })
        # A run that wrote no deal event reads as silence, not zeros.
        quiet = self.runs / "civvis-20260824T230100Z" / "events.jsonl"
        quiet.parent.mkdir(parents=True, exist_ok=True)
        quiet.write_text('{"kind": "turn", "ctx": "agent", "turn": 5}\n')
        self.assertIsNone(civ6_ladder.deal_totals(quiet))
        self.assertIsNone(civ6_ladder.deal_totals(self.runs / "missing" / "events.jsonl"))

    def test_the_ledger_lives_beside_the_runs_it_records(self):
        path = write_run(self.runs, summary("civvis-1"))
        self.assertTrue(civ6_ladder.record_summary(path))
        self.assertEqual(self.ledger, self.runs / "ladder.json")
        self.assertEqual([a["tag"] for a in self.state()["attempts"]],
                         ["civvis-1"])

    def test_recording_the_same_tag_twice_counts_once(self):
        path = write_run(self.runs, summary("civvis-1"))
        self.assertTrue(civ6_ladder.record_summary(path))
        self.assertFalse(civ6_ladder.record_summary(path))
        self.assertEqual(len(self.state()["attempts"]), 1)

    def test_a_configured_victory_claims_the_rung_and_the_first_win_stands(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("first-win", won=True,
                               finished="2026-08-16T12:00:00Z")))
        civ6_ladder.record_summary(write_run(
            self.runs, summary("second-win", won=True,
                               finished="2026-08-17T12:00:00Z")))
        win = self.state()["wins"]["DIFFICULTY_SETTLER"]
        self.assertEqual(win["tag"], "first-win")

    def test_an_unconfigured_victory_claims_nothing(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("menu-defaults", won=True, configured=False)))
        self.assertEqual(self.state()["wins"], {})
        self.assertTrue(self.state()["attempts"][0]["won"])

    def test_a_fresh_ledger_seeds_from_the_committed_snapshot(self):
        self.snapshot.write_text(json.dumps({
            "attempts": [{"tag": "historic", "utc": "2026-07-30T00:00:00Z",
                          "difficulty": "DIFFICULTY_SETTLER",
                          "configured": True, "won": False}],
            "wins": {}}))
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        self.assertEqual([a["tag"] for a in self.state()["attempts"]],
                         ["historic", "civvis-1"])

    def test_sync_backfills_every_unrecorded_summary_oldest_first(self):
        write_run(self.runs, summary("late", finished="2026-08-16T12:00:00Z"))
        write_run(self.runs, summary("early", finished="2026-08-14T12:00:00Z"))
        recorded_path = write_run(
            self.runs, summary("already", finished="2026-08-15T12:00:00Z"))
        civ6_ladder.record_summary(recorded_path)
        with redirect_stdout(io.StringIO()):
            civ6_ladder.sync(self.runs, self.ledger)
        self.assertEqual([a["tag"] for a in self.state()["attempts"]],
                         ["already", "early", "late"])

    def test_publish_writes_the_snapshot_and_the_markdown(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertEqual(json.loads(self.snapshot.read_text()), self.state())
        self.assertIn("civvis-1", self.markdown.read_text())

    def check(self, stale_hours=None, now=None) -> int:
        with redirect_stdout(io.StringIO()) as out:
            code = civ6_ladder.check(self.runs, self.ledger, stale_hours,
                                     self.snapshot, now=now)
        self.last_report = out.getvalue()
        return code

    def test_check_fails_on_an_unrecorded_summary(self):
        write_run(self.runs, summary("unrecorded"))
        self.assertEqual(self.check(), 1)
        self.assertIn("sync", self.last_report)

    def test_check_fails_when_the_snapshot_trails_the_ledger(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-2")))
        self.assertEqual(self.check(), 1)
        self.assertIn("publish", self.last_report)

    def test_check_fails_when_no_run_has_finished_recently(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("old", finished="2026-08-15T00:00:00Z")))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        late = datetime(2026, 8, 16, tzinfo=timezone.utc)
        self.assertEqual(self.check(stale_hours=12, now=late), 1)
        self.assertIn("supervisor", self.last_report)
        self.assertEqual(self.check(stale_hours=36, now=late), 0)

    def test_check_passes_when_everything_is_current(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertEqual(self.check(), 0)



class LiveArmAttributionTests(unittest.TestCase):
    """A row must say WHICH ARM played it, or two pinned batches cannot be
    compared after the fact — the precondition for pricing anything live."""

    def test_both_halves_of_the_arm_ride_the_entry(self) -> None:
        entry = civ6_ladder.entry_from({
            "tag": "civvis-x", "last_turn": 250,
            "withheld": ["peacetime-deterrence"],
            "mod_arms": {"PeaceDeterrence": False},
        })
        self.assertEqual(entry["withheld"], ["peacetime-deterrence"])
        self.assertEqual(entry["mod_arms"], {"PeaceDeterrence": False})

    def test_an_older_row_is_unknown_not_a_full_bundle(self) -> None:
        # None means "nobody could record it", which is a different claim from
        # [] ("the full shipped bundle played"). Reading the first as the
        # second would silently pool control rows with treatment rows.
        entry = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        self.assertIsNone(entry["withheld"])
        self.assertIsNone(entry["mod_arms"])
        full = civ6_ladder.entry_from({"tag": "new", "last_turn": 250, "withheld": []})
        self.assertEqual(full["withheld"], [])
class AnAbandonedRowIsALossTheLadderChoseNotToPlayOut(unittest.TestCase):
    """An early-stop policy is a loss the ladder chose not to play out.

    The verdict must retain which rule stopped the game (today's leader-score
    line, or one of the retired rules on an older row), or the ledger reads a
    deliberately stopped game as a wedge.
    """

    def test_the_verdict_rides_the_entry_and_the_outcome_column_names_it(self) -> None:
        verdict = {"rule": "below_leader_score", "turn": 124, "score": 300,
                   "rival_best": 500, "score_ratio": 0.6,
                   "score_ratio_ceiling": 0.70, "min_turn": 150,
                   "consecutive_turns": 5}
        entry = civ6_ladder.entry_from({
            "tag": "civvis-ab", "difficulty": "DIFFICULTY_CHIEFTAIN",
            "configured": True, "last_turn": 124, "last_score": 300,
            "reason": "abandoned", "abandoned": verdict,
        })
        self.assertEqual(entry["abandoned"], verdict)
        self.assertEqual(entry["reason"], "abandoned")
        self.assertFalse(entry["won"])
        self.assertFalse(entry["defeat"])
        state = {"attempts": [entry], "wins": {}}
        text = civ6_ladder.markdown_for(state)
        self.assertIn("| abandoned |", text)
        self.assertIn("`abandoned` means the harness stopped under a recorded early-stop", text)
        self.assertIn("science and culture leaders", text)

    def test_a_below_leader_score_verdict_is_kept_verbatim(self) -> None:
        verdict = {"rule": "below_leader_score", "turn": 104,
                   "score": 69, "rival_best": 100, "score_ratio": 0.69,
                   "score_ratio_ceiling": 0.70, "min_turn": 150,
                   "consecutive_turns": 5}
        entry = civ6_ladder.entry_from({
            "tag": "civvis-restart", "configured": True, "last_turn": 104,
            "last_score": 69, "reason": "abandoned", "abandoned": verdict,
        })
        self.assertEqual(entry["abandoned"], verdict)

    def test_an_ordinary_row_carries_no_verdict(self) -> None:
        entry = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        self.assertIsNone(entry["abandoned"])


class OpeningTempoTests(unittest.TestCase):
    """The ladder's strongest measured correlate, watched instead of
    reconstructed: cities at t60 (r=+0.69 with final lead) and the second
    city's founding turn (r=-0.49)."""

    def test_the_tempo_columns_ride_the_entry(self) -> None:
        entry = civ6_ladder.entry_from({
            "tag": "civvis-x", "difficulty": "DIFFICULTY_SETTLER",
            "configured": True, "last_turn": 250, "last_score": 900,
            "city_two_turn": 21, "cities_at_60": 6,
        })
        self.assertEqual(entry["city_two_turn"], 21)
        self.assertEqual(entry["cities_at_60"], 6)

    def test_a_summary_without_the_columns_records_none(self) -> None:
        entry = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        self.assertIsNone(entry["city_two_turn"])
        self.assertIsNone(entry["cities_at_60"])

    def test_a_slow_opening_is_alarmed_on_the_median_not_one_run(self) -> None:
        # Nine fast runs and one very late founding: ordinary map variance,
        # and the alarm must stay silent.
        attempts = [{"city_two_turn": t} for t in [20, 22, 19, 25, 21, 20, 23, 24, 22, 66]]
        self.assertIsNone(civ6_ladder.opening_tempo_problem(attempts, 30))
        # A window whose MIDDLE has slipped is the empire, not the map.
        slow = [{"city_two_turn": t} for t in [41, 44, 39, 54, 57, 45, 48, 40, 52, 43]]
        problem = civ6_ladder.opening_tempo_problem(slow, 30)
        self.assertIsNotNone(problem)
        self.assertIn("opening tempo regressed", problem)

    def test_too_few_rows_says_nothing_rather_than_passing(self) -> None:
        # A ledger recorded before the column existed must not read as healthy
        # OR as broken; there is simply nothing to say.
        thin = [{"city_two_turn": 50}, {"city_two_turn": 60}]
        self.assertIsNone(civ6_ladder.opening_tempo_problem(thin, 30))
        self.assertIsNone(civ6_ladder.opening_tempo_problem([{"turns": 250}] * 40, 30))


class TheRowCarriesTheResearchGap(unittest.TestCase):
    """`tech_marks` reads our tech count and the best rival's at t100 and
    t150 from the first state frame of each mark, and the four flat columns
    ride the ledger row. The research gap is the finding every deep-game
    review repeated (12–33 techs behind); this is it, per game."""

    @staticmethod
    def _events(path: Path, records: list[dict]) -> Path:
        path.write_text("".join(json.dumps(r) + "\n" for r in records),
                        encoding="utf-8")
        return path

    def test_the_reader_takes_the_first_frame_and_the_best_readable_rival(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # t99 is before the mark and must not be read for it.
                {"kind": "state", "turn": 99, "frame": 0,
                 "techs": ["TECH_MINING", "TECH_POTTERY"],
                 "rivals": [{"techs": 4}, {"techs": -1}]},
                # The first frame of t100: three techs, best readable rival 7
                # (a -1 loop count with the World Rankings counter beside it).
                {"kind": "state", "turn": 100, "frame": 0,
                 "techs": ["TECH_MINING", "TECH_POTTERY", "TECH_ARCHERY"],
                 "rivals": [{"techs": 5}, {"techs": -1, "techs_researched": 7}]},
                # A later frame of the SAME turn carries our own moves and a
                # rival that read higher; it must not overwrite the mark.
                {"kind": "state", "turn": 100, "frame": 1,
                 "techs": ["TECH_MINING", "TECH_POTTERY", "TECH_ARCHERY",
                           "TECH_BRONZE_WORKING"],
                 "rivals": [{"techs": 9}]},
                # Every rival unreadable at t150: our count stays, theirs is None.
                {"kind": "state", "turn": 150, "frame": 0,
                 "techs": [f"TECH_{i}" for i in range(31)],
                 "rivals": [{"techs": -1}, {"techs": -1}]},
            ])
            marks = civ6_ladder.tech_marks(events)
        self.assertEqual(marks, {100: {"techs": 3, "rival_techs": 7},
                                 150: {"techs": 31, "rival_techs": None}})

    def test_a_missing_mark_turn_reads_the_next_frame_after_it(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 98, "techs": ["a"], "rivals": []},
                {"kind": "state", "turn": 101, "techs": ["a", "b"],
                 "rivals": [{"techs": ["x", "y", "z"]}]},
            ])
            marks = civ6_ladder.tech_marks(events)
        # A list-shaped rival export counts by length; t150 was never reached.
        self.assertEqual(marks, {100: {"techs": 2, "rival_techs": 3}})

    def test_no_state_frame_is_silence_not_zero(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "turn", "turn": 120, "score": 10},
            ])
            self.assertIsNone(civ6_ladder.tech_marks(events))

    def test_the_four_columns_ride_the_entry(self):
        entry = civ6_ladder.entry_from({
            "tag": "civvis-x", "difficulty": "DIFFICULTY_EMPEROR",
            "configured": True, "last_turn": 200, "last_score": 500,
            "tech_marks": {100: {"techs": 12, "rival_techs": 18},
                           150: {"techs": 31, "rival_techs": 47}},
        })
        self.assertEqual(entry["techs_at_100"], 12)
        self.assertEqual(entry["rival_techs_at_100"], 18)
        self.assertEqual(entry["techs_at_150"], 31)
        self.assertEqual(entry["rival_techs_at_150"], 47)
        # A summary read back from JSON carries string keys; same answer.
        entry = civ6_ladder.entry_from({
            "tag": "civvis-x",
            "tech_marks": {"100": {"techs": 12, "rival_techs": 18}},
        })
        self.assertEqual(entry["techs_at_100"], 12)
        self.assertIsNone(entry["techs_at_150"])
        self.assertIsNone(entry["rival_techs_at_150"])

    def test_a_summary_without_marks_records_none(self):
        entry = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        for key in ("techs_at_100", "rival_techs_at_100",
                    "techs_at_150", "rival_techs_at_150"):
            self.assertIsNone(entry[key], key)

    def test_the_row_and_the_summary_both_carry_it(self):
        ladder = (Path(__file__).resolve().parent / "civ6_ladder.py").read_text(
            encoding="utf-8")
        self.assertIn("**tech_mark_columns(summary)", ladder)
        self.assertIn('columns[f"techs_at_{mark}"]', ladder)
        # Finished and stopped runs alike join these: a killed run is most of
        # the record and must measure its research too.
        self.assertIs(dict(civ6_ladder.GAME_MARKS)["tech_marks"], civ6_ladder.tech_marks)

    def test_the_table_shows_ours_against_the_rival(self):
        self.assertEqual(
            civ6_ladder.tech_cell({"techs_at_150": 31, "rival_techs_at_150": 47}),
            "31/47")
        self.assertEqual(civ6_ladder.tech_cell({"techs_at_150": 31}), "31/—")
        self.assertEqual(civ6_ladder.tech_cell({"techs_at_150": 0,
                                                "rival_techs_at_150": 0}), "0/0")
        self.assertEqual(civ6_ladder.tech_cell({}), "—")
        markdown = civ6_ladder.markdown_for({"wins": {}, "attempts": [{
            "tag": "civvis-x", "difficulty": "DIFFICULTY_EMPEROR",
            "configured": True, "won": False, "turns": 180, "score": 400,
            "utc": "2026-09-08T10:00:00Z", "reason": "killed",
            "techs_at_150": 31, "rival_techs_at_150": 47}]})
        self.assertIn("| techs@150 (ours/rival) |", markdown)
        self.assertIn("| 180 | 400 | 31/47 | — | 2026-09-08T10:00:00Z |", markdown)


class TheHarnessAttritionIsOnThePage(unittest.TestCase):
    """How games ended, per day, visible on the page and byte-stable so the
    snapshot test does not go stale overnight.

    ⚠ The "61% of September's Emperor games ended `killed` or
    `operator_retired`" headline this class was written for was an artifact of
    counting attempt ROWS: 74% of the `killed` rows were park restarts of games
    that went on to end some other way. See
    `TheAttritionTableCountsGamesNotSegments`."""

    @staticmethod
    def _attempt(utc: str, reason: str | None, won: bool = False) -> dict:
        return {"tag": f"civvis-{utc}", "utc": utc, "reason": reason,
                "won": won, "configured": True}

    def test_it_counts_reasons_per_utc_day_over_the_newest_fourteen_days(self):
        attempts = [
            self._attempt("2026-08-20T01:00:00Z", "killed"),      # outside
            self._attempt("2026-08-26T01:00:00Z", "abandoned"),   # day 1 of 14
            self._attempt("2026-09-07T23:59:59Z", "killed"),
            self._attempt("2026-09-07T05:00:00Z", "operator_retired"),
            self._attempt("2026-09-08T00:00:01Z", "stopped", won=True),
            self._attempt("2026-09-08T03:00:00Z", "game exited"),
            self._attempt("2026-09-08T04:00:00Z", "timeout"),
            self._attempt("2026-09-08T05:00:00Z", "stalled: no event for 240s"),
            self._attempt("2026-09-08T06:00:00Z", None),
            {"tag": "no-stamp", "reason": "killed"},
        ]
        census = civ6_ladder.attrition_census(attempts)
        self.assertEqual([day for day, _ in census],
                         ["2026-08-26", "2026-09-07", "2026-09-08"])
        rows = dict(census)
        self.assertEqual(rows["2026-08-26"]["abandoned"], 1)
        self.assertEqual(rows["2026-09-07"]["killed"], 1)
        self.assertEqual(rows["2026-09-07"]["operator_retired"], 1)
        self.assertEqual(rows["2026-09-08"]["stopped"], 1)
        self.assertEqual(rows["2026-09-08"]["won"], 1)
        self.assertEqual(rows["2026-09-08"]["game exited"], 1)
        self.assertEqual(rows["2026-09-08"]["timeout"], 1)
        # A stall and a missing reason are both `other`, never dropped.
        self.assertEqual(rows["2026-09-08"]["other"], 2)

    def test_an_empty_record_has_no_table(self):
        self.assertEqual(civ6_ladder.attrition_census([]), [])
        self.assertNotIn("How the harness ended games",
                         civ6_ladder.markdown_for({"wins": {}, "attempts": []}))

    def test_the_table_is_rendered_after_how_these_games_ended(self):
        attempts = [
            self._attempt("2026-09-07T05:00:00Z", "killed"),
            self._attempt("2026-09-08T05:00:00Z", "operator_retired"),
            self._attempt("2026-09-08T06:00:00Z", "stopped"),
        ]
        markdown = civ6_ladder.markdown_for({"wins": {}, "attempts": attempts})
        self.assertIn("## How the harness ended games, per day (last 14 days)",
                      markdown)
        # `games` and `restarts` replaced `total`: one row here is one GAME,
        # and a parked game's restarts are counted beside its ending rather
        # than inside it. See `TheAttritionTableCountsGamesNotSegments`.
        self.assertIn("| day | killed | operator_retired | abandoned | stopped "
                      "| game exited | timeout | other | games | restarts | won |",
                      markdown)
        self.assertIn("| 2026-09-07 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |",
                      markdown)
        self.assertIn("| 2026-09-08 | 0 | 1 | 0 | 1 | 0 | 0 | 0 | 2 | 0 | 0 |",
                      markdown)
        self.assertLess(markdown.index("How the harness ended games"),
                        markdown.index("## Every attempt"))


class HowTheArmyFought(LedgerCase):
    """The ladder says how the fighting went, not only whether orders applied."""

    def _events(self, lines):
        events = self.runs / "events.jsonl"
        events.write_text("\n".join(json.dumps(line) for line in lines))
        return events

    def test_combat_totals_sums_the_runs_own_combat_and_occupation_events(self):
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "combat", "turn": 5,
             "attacker": {"player": 0, "id": 1, "kind": "UNIT_WARRIOR", "type": "unit"},
             "defender": {"player": 2, "id": 900, "kind": "UNIT_SCOUT", "type": "unit"},
             "damage_to_defender": 100, "damage_to_attacker": 8,
             "defender_killed": True, "attacker_killed": False},
            {"kind": "combat", "turn": 6,
             "attacker": {"player": 2, "id": 901, "kind": "UNIT_ARCHER", "type": "unit"},
             "defender": {"player": 0, "id": 1, "kind": "UNIT_WARRIOR", "type": "unit"},
             "damage_to_defender": 100, "damage_to_attacker": 0,
             "defender_killed": True, "attacker_killed": False},
            {"kind": "city_occupation", "turn": 7, "player": 0, "city": 77,
             "original_owner": 2, "ours_now": True},
            {"kind": "unit_lost", "turn": 6, "unit": 1, "kind_at_last_sight": "UNIT_WARRIOR"},
        ])
        totals = civ6_ladder.combat_totals(events)
        self.assertEqual(totals["kills"], 1)
        self.assertEqual(totals["losses"], 1)
        self.assertEqual(totals["kills_per_loss"], 1.0)
        self.assertEqual(totals["damage_dealt"], 100)
        self.assertEqual(totals["damage_taken"], 108)
        self.assertEqual(totals["cities_taken"], 1)
        self.assertEqual(totals["cities_lost"], 0)

    def test_the_row_says_whether_the_evacuation_happened(self):
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 6, "frame": 0, "units": [
                {"id": 1, "kind": "UNIT_WARRIOR", "x": 2, "y": 2, "hp": 30, "combat": 20, "ranged": 0,
                 "promotions": [], "moves": 2}]},
            {"kind": "order_failed", "turn": 5, "order_kind": "unit", "subject": 1,
             "verb": "MOVE_TO", "reason": "did_not_move", "checked_on": 6},
            {"kind": "move_noop", "turn": 5, "unit": 1, "from": [2, 2], "want": [3, 2], "why": "no_path"},
            {"kind": "combat", "turn": 6,
             "attacker": {"player": 63, "id": 901, "kind": "UNIT_ARCHER", "type": "unit"},
             "defender": {"player": 0, "id": 1, "kind": "UNIT_WARRIOR", "type": "unit"},
             "damage_to_defender": 30, "damage_to_attacker": 0,
             "defender_killed": True, "attacker_killed": False},
        ])
        totals = civ6_ladder.combat_totals(events)
        self.assertEqual(totals["losses"], 1)
        self.assertEqual(totals["deaths_wounded_at_turn_start"], 1)
        self.assertEqual(totals["deaths_after_unexecuted_move"], 1)
        self.assertEqual(totals["move_noop"], 1)
        self.assertEqual(totals["move_fallback"], 0)

    def test_ladder_counts_the_capital_when_occupation_repeats_another_city(self):
        # Native 20260926T190901Z acquired Swenett at 183 and Ra-Kedet at
        # 185, but both occupation callbacks named Swenett. The full tactical
        # report counted both; the ladder discarded the confirming rosters.
        home = {"id": 1, "name": "Bogotá", "original_owner": 0, "x": 2, "y": 2}
        town = {"id": 720906, "name": "Swenett", "original_owner": 1, "x": 38, "y": 8}
        capital = {"id": 786443, "name": "Râ-Kedet", "original_owner": 1,
                   "x": 34, "y": 8, "original_capital": True}
        callback = {"kind": "city_occupation", "player": 0, "city": 720906,
                    "name": "LOC_CITY_NAME_SWENETT", "original_owner": 1,
                    "ours_now": True}
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "combat", "attacker": {"player": 0}, "defender": {"player": 1}},
            {"kind": "state", "turn": 182, "cities": [home]},
            {**callback, "turn": 183},
            {"kind": "state", "turn": 183, "cities": [home, town]},
            {**callback, "turn": 185},
            {"kind": "state", "turn": 185, "cities": [home, town, capital]},
            {"kind": "state", "turn": 188, "cities": [home, town, capital]},
        ])
        totals = civ6_ladder.combat_totals(events)
        self.assertEqual((totals["cities_taken"], totals["cities_lost"]), (2, 0))

    def test_ladder_preserves_rival_identity_resume_baselines_and_partial_rosters(self):
        held = {"id": 1, "name": "Already held", "original_owner": 1, "x": 2, "y": 2}
        target = {"id": 2, "name": "Unknown founder", "x": 8, "y": 8}
        captured = {**target, "id": 3, "name": "Renamed"}
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "combat", "attacker": {"player": 0}, "defender": {"player": 1}},
            {"kind": "state", "turn": 50, "cities": [held],
             "rivals": [{"player": 1, "cities": [target]}]},
            {"kind": "state", "turn": 51},
            {"kind": "state", "turn": 51, "cities": [None]},
            {"kind": "state", "turn": 52, "cities": [held, captured]},
            {"kind": "state", "turn": 53, "cities": [held, captured]},
        ])
        totals = civ6_ladder.combat_totals(events)
        self.assertEqual((totals["cities_taken"], totals["cities_lost"]), (1, 0))

    def test_ladder_does_not_count_refounding_a_lost_site_as_a_recapture(self):
        old = {"id": 1, "name": "Bogotá", "original_owner": 0, "x": 2, "y": 2}
        new = {**old, "id": 2, "name": "Barinas"}
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "combat", "attacker": {"player": 0}, "defender": {"player": 1}},
            {"kind": "state", "turn": 1, "cities": [old]},
            {"kind": "state", "turn": 2, "cities": []},
            {"kind": "found", "turn": 3, "x": 2, "y": 2},
            {"kind": "state", "turn": 3, "cities": [new]},
        ])
        totals = civ6_ladder.combat_totals(events)
        self.assertEqual((totals["cities_taken"], totals["cities_lost"]), (0, 1))

    def test_slim_states_retain_treasury_and_threat_context_and_city_removals(self):
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 1, "gold": 0, "units": [
                {"id": 1, "kind": "UNIT_WARRIOR", "x": 0, "y": 0, "hp": 100,
                 "combat": 20, "ranged": 0}]},
            {"kind": "state", "turn": 2, "gold": 10, "units": [
                {"id": 2, "kind": "UNIT_WARRIOR", "x": 0, "y": 0, "hp": 90,
                 "combat": 20, "ranged": 0}],
             "hostiles": [{"x": 1, "y": 0, "type": "UNIT_WARRIOR", "combat": 20}]},
            {"kind": "state", "turn": 3, "units": []},
            {"kind": "city_lost", "turn": 3, "city": 7},
            {"kind": "combat", "attacker": {"player": 0}, "defender": {"player": 1}},
        ])
        totals = civ6_ladder.combat_totals(events)
        self.assertEqual(totals["cities_lost"], 1)
        self.assertEqual(totals["military_removal_context"],
                         {"full_hp_treasury_empty": 1, "hostile_within_2": 1})

    def test_the_row_names_each_lost_city_and_how_it_fell(self):
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "combat", "attacker": {"player": 0}, "defender": {"player": 1}},
            # Live Deity civvis-t7-20261204T042251Z: Rouen stormed at t98,
            # La Rochelle flipped at t116 with no damage on it.
            {"kind": "city_lost", "turn": 98, "city": 131073, "name": "Rouen",
             "pop_when_held": 10, "damage_when_held": 40, "wall_damage_when_held": 51,
             "loyalty_when_held": 100, "loyalty_rate_when_held": 26, "at_war_when_held": True},
            {"kind": "city_lost", "turn": 116, "city": 262147, "name": "La Rochelle",
             "pop_when_held": 7, "damage_when_held": 0, "wall_damage_when_held": 0,
             "loyalty_when_held": 7.0625, "loyalty_rate_when_held": -14, "at_war_when_held": True},
            # Hit and out of Loyalty in the same turn: either could have taken it.
            {"kind": "city_lost", "turn": 120, "city": 3, "name": "Lyon",
             "pop_when_held": 4, "damage_when_held": 60, "wall_damage_when_held": 0,
             "loyalty_when_held": 5, "loyalty_rate_when_held": -9, "at_war_when_held": True},
            # A mod that recorded neither signal.
            {"kind": "city_lost", "turn": 130, "city": 4},
        ])
        losses = civ6_ladder.combat_totals(events)["city_losses"]
        self.assertEqual([loss["cause"] for loss in losses],
                         ["stormed", "loyalty", "contested", "unknown"])
        self.assertEqual(losses[0], {
            "turn": 98, "name": "Rouen", "pop": 10, "cause": "stormed", "damage": 40,
            "wall_damage": 51, "loyalty": 100, "loyalty_rate": 26, "at_war": True})
        self.assertEqual(losses[3], {
            "turn": 130, "name": None, "pop": None, "cause": "unknown", "damage": None,
            "wall_damage": None, "loyalty": None, "loyalty_rate": None, "at_war": None})

    def test_a_run_that_lost_no_city_carries_an_empty_list(self):
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "combat", "attacker": {"player": 0}, "defender": {"player": 1}},
        ])
        self.assertEqual(civ6_ladder.combat_totals(events)["city_losses"], [])

    def test_the_runs_orders_attribute_upgrades_and_corps_donors(self):
        import sqlite3
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 1, "gold": 10, "units": [
                {"id": 1, "kind": "UNIT_WARRIOR", "x": 0, "y": 0, "hp": 100,
                 "combat": 20, "ranged": 0},
                {"id": 3, "kind": "UNIT_ARCHER", "x": 4, "y": 4, "hp": 100,
                 "combat": 15, "ranged": 25, "formation": 0},
                {"id": 4, "kind": "UNIT_ARCHER", "x": 5, "y": 4, "hp": 100,
                 "combat": 15, "ranged": 25, "formation": 0}]},
            {"kind": "state", "turn": 2, "gold": 10, "units": [
                {"id": 2, "kind": "UNIT_SWORDSMAN", "x": 0, "y": 0, "hp": 100,
                 "combat": 35, "ranged": 0},
                {"id": 3, "kind": "UNIT_ARCHER", "x": 4, "y": 4, "hp": 100,
                 "combat": 15, "ranged": 25, "formation": 1}]},
            {"kind": "combat", "attacker": {"player": 0}, "defender": {"player": 1}},
        ])
        con = sqlite3.connect(events.parent / "orders.sqlite")
        con.execute("CREATE TABLE orders (run TEXT, turn INTEGER, seq INTEGER, kind TEXT, "
                    "subject INTEGER, verb TEXT, x INTEGER, y INTEGER)")
        con.executemany("INSERT INTO orders VALUES ('r', ?, ?, 'unit', ?, ?, ?, ?)", [
            (1, 0, 1, "UPGRADE", None, None), (1, 1, 3, "FORM_CORPS", 0, 4)])
        con.commit()
        con.close()
        totals = civ6_ladder.combat_totals(events)
        self.assertEqual(totals["military_units_gone"], 2)
        self.assertEqual(totals["military_units_unattributed"], 0)
        self.assertEqual(totals["military_removal_context"],
                         {"confirmed_upgrade": 1, "confirmed_formation": 1})

    def test_a_mod_that_never_wrote_a_combat_event_reads_as_silence(self):
        events = self._events([
            {"kind": "turn", "ctx": "agent", "turn": 1,
             "orders_seen": 4, "orders_applied": 4},
        ])
        self.assertIsNone(
            civ6_ladder.combat_totals(events),
            "no combat event is unknown, which is not the claim that nothing fought",
        )

    def test_boost_totals_count_the_tree_researched_with_a_boost_in_hand(self):
        # A boost is reported only while outstanding: Archery is boosted on
        # turn 3, researched by turn 100 and gone from the list — the union
        # over frames is what keeps it counted.
        events = self._events([
            {"kind": "seat", "local_player": 0},
            {"kind": "state", "turn": 3, "frame": 0,
             "techs": ["TECH_MINING"], "civics": ["CIVIC_CODE_OF_LAWS"],
             "boosted_techs": ["TECH_ARCHERY"], "boosted_civics": ["CIVIC_CRAFTSMANSHIP"]},
            {"kind": "state", "turn": 100, "frame": 0,
             "techs": ["TECH_MINING", "TECH_ARCHERY", "TECH_POTTERY"],
             "civics": ["CIVIC_CODE_OF_LAWS", "CIVIC_CRAFTSMANSHIP"],
             "boosted_techs": ["TECH_MASONRY"], "boosted_civics": []},
            {"kind": "state", "turn": 100, "frame": 1,
             "techs": ["TECH_MINING", "TECH_ARCHERY", "TECH_POTTERY", "TECH_MASONRY"],
             "civics": ["CIVIC_CODE_OF_LAWS", "CIVIC_CRAFTSMANSHIP"],
             "boosted_techs": [], "boosted_civics": []},
            {"kind": "state", "turn": 151, "frame": 0,
             "techs": ["TECH_MINING", "TECH_ARCHERY", "TECH_POTTERY", "TECH_MASONRY",
                       "TECH_WRITING"],
             "civics": ["CIVIC_CODE_OF_LAWS", "CIVIC_CRAFTSMANSHIP", "CIVIC_FOREIGN_TRADE"],
             "boosted_techs": [], "boosted_civics": []},
        ])
        totals = civ6_ladder.boost_totals(events)
        self.assertEqual(totals["techs_researched"], 5)
        self.assertEqual(totals["techs_boosted"], 2, "Archery and Masonry were boosted")
        self.assertEqual(totals["civics_adopted"], 3)
        self.assertEqual(totals["civics_inspired"], 1)
        self.assertEqual(totals["techs_boosted_share"], 0.4)
        self.assertEqual(totals["civics_inspired_share"], round(1 / 3, 4))
        # The turn-100 mark is the FIRST frame of turn 100: Masonry is
        # boosted but not yet researched there.
        self.assertEqual(totals["at_t100"]["techs_researched"], 3)
        self.assertEqual(totals["at_t100"]["techs_boosted"], 1)
        self.assertEqual(totals["at_t100"]["civics_inspired"], 1)
        # No frame on turn 150 itself, so the one after it stands for it.
        self.assertEqual(totals["at_t150"]["techs_researched"], 5)
        self.assertEqual(totals["at_t150"]["techs_boosted"], 2)

    def test_boost_totals_are_silence_without_a_state_frame(self):
        events = self._events([
            {"kind": "turn", "ctx": "agent", "turn": 1,
             "orders_seen": 4, "orders_applied": 4},
            {"kind": "state", "turn": 2, "frame": 0, "score": 10},
        ])
        self.assertIsNone(
            civ6_ladder.boost_totals(events),
            "no techs list is unknown, which is not the claim that nothing was researched",
        )

    def test_boost_totals_read_a_short_run_with_no_marks(self):
        events = self._events([
            {"kind": "state", "turn": 20, "frame": 0, "techs": ["TECH_MINING"],
             "civics": [], "boosted_techs": ["TECH_MINING"], "boosted_civics": []},
        ])
        totals = civ6_ladder.boost_totals(events)
        self.assertEqual(totals["techs_boosted"], 1)
        self.assertIsNone(totals["civics_inspired_share"])
        self.assertIsNone(totals["at_t100"])
        self.assertIsNone(totals["at_t150"])

    def test_the_row_carries_the_combat_block_and_the_arm_it_seated(self):
        fought = dict(summary("live-combat"))
        fought["combat"] = {"kills": 7, "losses": 4, "kills_per_loss": 1.75,
                            "damage_dealt": 900, "damage_taken": 700,
                            "cities_taken": 1, "cities_lost": 0,
                            "military_units_gone": 4}
        fought["forced"] = ["fire-plan"]
        entry = civ6_ladder.entry_from(fought)
        self.assertEqual(entry["combat"]["kills_per_loss"], 1.75)
        self.assertEqual(entry["combat"]["cities_taken"], 1)
        self.assertEqual(entry["forced"], ["fire-plan"])
        # A row from before either field is unknown, not zero.
        plain = civ6_ladder.entry_from(summary("live-plain"))
        self.assertIsNone(plain["combat"])
        self.assertIsNone(plain["forced"])


class BridgeHealth(LedgerCase):
    """applied_pct rides the ledger; check floors it."""

    def test_orders_totals_sums_agent_turns_and_survives_a_torn_tail(self):
        events = self.runs / "events.jsonl"
        lines = [
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 1,
                        "orders_seen": 4, "orders_applied": 4}),
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 2,
                        "orders_seen": 6, "orders_applied": 3}),
            # A different context and a non-turn row must not count.
            json.dumps({"kind": "turn", "ctx": "ui", "turn": 2,
                        "orders_seen": 9, "orders_applied": 9}),
            json.dumps({"kind": "victory", "orders_seen": 9}),
            '{"kind": "turn", "ctx": "agent", "orders_se',  # torn tail
        ]
        events.write_text("\n".join(lines))
        self.assertEqual(civ6_ladder.orders_totals(events), (10, 7))

    def test_applied_counts_verified_orders_and_reported_keeps_the_return_codes(self):
        # Three turns: t1 verified 3 of 4 reported ok; t2 verified 1 of 3; t3
        # is the last turn and never gets a verdict, so it keeps its reported
        # count. A legacy `turn` row (no `orders_reported`) reads its
        # `orders_applied` as the reported count.
        events = self.runs / "events.jsonl"
        lines = [
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 1,
                        "orders_seen": 5, "orders_applied": 4, "orders_reported": 4}),
            json.dumps({"kind": "turn_verified", "ctx": "agent", "turn": 1,
                        "checked_on": 2, "orders_issued": 5, "orders_applied": 3,
                        "orders_failed": 2, "orders_unverifiable": 0,
                        "orders_seen": 5, "orders_reported": 4}),
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 2,
                        "orders_seen": 3, "orders_applied": 3}),
            json.dumps({"kind": "turn_verified", "ctx": "agent", "turn": 2,
                        "checked_on": 3, "orders_applied": 1}),
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 3,
                        "orders_seen": 2, "orders_applied": 2, "orders_reported": 2}),
            # Verdict events are the ledger's; a UI-context copy must not count.
            json.dumps({"kind": "turn_verified", "ctx": "ui", "turn": 3,
                        "orders_applied": 9}),
        ]
        events.write_text("\n".join(lines) + "\n")
        self.assertEqual(civ6_ladder.orders_ledger(events), {
            "orders_seen": 10, "orders_reported_seen": 10, "orders_reported": 9,
            "orders_applied": 6, "orders_verified_turns": 2,
            "orders_verified_issued_turns": 1, "orders_unverified_turns": 1})
        self.assertEqual(civ6_ladder.orders_totals(events), (10, 6))

    def test_verified_orders_use_the_full_issued_count_not_the_first_poll(self):
        events = self.runs / "events.jsonl"
        events.write_text("\n".join(map(json.dumps, [
            {"kind": "turn", "ctx": "agent", "turn": 140,
             "orders_seen": 35, "orders_reported": 20},
            {"kind": "turn", "ctx": "agent", "turn": 150,
             "orders_seen": 31, "orders_reported": 23},
            {"kind": "turn_verified", "ctx": "agent", "turn": 140,
             "checked_on": 141, "orders_issued": 49, "orders_applied": 32},
            # Receiving the same settled verdict twice does not add orders.
            {"kind": "turn_verified", "ctx": "agent", "turn": 140,
             "checked_on": 141, "orders_issued": 49, "orders_applied": 32},
            {"kind": "turn_verified", "ctx": "agent", "turn": 150,
             "checked_on": 151, "orders_issued": 46, "orders_applied": 40},
            {"kind": "turn", "ctx": "agent", "turn": 151,
             "orders_seen": 6, "orders_reported": 5},
        ])) + "\n")
        ledger = civ6_ladder.orders_ledger(events)
        self.assertEqual(civ6_ladder.orders_totals(events), (101, 77))
        self.assertEqual(ledger["orders_reported_seen"], 72)
        self.assertEqual(civ6_ladder.reported_pct(ledger), 66.7)
        self.assertEqual(civ6_ladder.applied_pct(ledger), 76.2)
        self.assertEqual(ledger["orders_verified_turns"], 2)
        self.assertEqual(ledger["orders_unverified_turns"], 1)

        old = {"orders_seen": 72, "orders_applied": 77, "orders_reported": 48}
        repaired = civ6_ladder.with_bridge_health(old, events.with_name("summary.json"))
        self.assertEqual(repaired, ledger)
        self.assertEqual(old["orders_seen"], 72)
        self.assertIsNone(civ6_ladder.applied_pct(old))

    def test_verdicts_need_either_their_own_totals_or_a_matching_legacy_turn(self):
        events = self.runs / "events.jsonl"
        events.write_text("\n".join(map(json.dumps, [
            {"kind": "turn_verified", "ctx": "agent", "turn": 1,
             "orders_issued": 8, "orders_applied": 7},
            {"kind": "turn_verified", "ctx": "agent", "turn": 2,
             "orders_applied": 9},  # no known denominator
            {"kind": "turn", "ctx": "agent", "turn": 3,
             "orders_seen": 4, "orders_reported": 2},
            {"kind": "turn_verified", "ctx": "agent", "turn": 3,
             "orders_issued": 2, "orders_applied": 3},  # invalid tally
        ])) + "\n")
        ledger = civ6_ladder.orders_ledger(events)
        self.assertEqual(civ6_ladder.orders_totals(events), (12, 9))
        self.assertEqual(ledger["orders_reported_seen"], 4)
        self.assertEqual(ledger["orders_verified_turns"], 1)
        self.assertEqual(ledger["orders_unverified_turns"], 1)

    def test_a_gzipped_run_repairs_legacy_totals_without_rewriting_them(self):
        import gzip

        path = write_run(self.runs, summary(
            "compressed-replan", orders_seen=3, orders_applied=5, orders_reported=3))
        with gzip.open(path.parent / "events.jsonl.gz", "wt") as event_file:
            for row in [
                {"kind": "turn", "ctx": "agent", "turn": 1,
                 "orders_seen": 3, "orders_reported": 3},
                {"kind": "turn_verified", "ctx": "agent", "turn": 1,
                 "orders_issued": 6, "orders_applied": 5},
            ]:
                event_file.write(json.dumps(row) + "\n")
        original = path.read_text()
        repaired = civ6_ladder.with_bridge_health(json.loads(original), path)
        self.assertEqual(civ6_ladder.applied_pct(repaired), 83.3)
        self.assertEqual(civ6_ladder.reported_pct(repaired), 100.0)
        self.assertEqual(path.read_text(), original)
        self.assertIs(civ6_ladder.with_bridge_health(repaired, path), repaired)

    def test_the_summary_carries_both_counts_and_both_rates(self):
        events_lines = [
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 1,
                        "orders_seen": 10, "orders_applied": 10, "orders_reported": 10}),
            json.dumps({"kind": "turn_verified", "ctx": "agent", "turn": 1,
                        "orders_applied": 6}),
        ]
        # A summary the harness wrote with totals but before `orders_reported`
        # existed gets the reported count filled in; the totals stay its own.
        path = write_run(self.runs, summary("verified", orders_seen=10, orders_applied=6))
        (path.parent / "events.jsonl").write_text("\n".join(events_lines) + "\n")
        civ6_ladder.record_summary(path)
        attempt = self.state()["attempts"][0]
        self.assertEqual(attempt["applied_pct"], 60.0)
        self.assertEqual(attempt["reported_pct"], 100.0)
        enriched = civ6_ladder.with_bridge_health(json.loads(path.read_text()), path)
        self.assertEqual(enriched["orders_applied"], 6)
        self.assertEqual(enriched["orders_reported"], 10)
        self.assertEqual(enriched["orders_unverified_turns"], 0)
        # A summary with no totals at all is filled from the events, verified
        # count and reported count both.
        bare = write_run(self.runs, summary("bare"))
        (bare.parent / "events.jsonl").write_text("\n".join(events_lines) + "\n")
        filled = civ6_ladder.with_bridge_health(json.loads(bare.read_text()), bare)
        self.assertEqual((filled["orders_seen"], filled["orders_applied"],
                          filled["orders_reported"]), (10, 6, 10))
        # A summary that already carries everything is returned as it is.
        full = {"orders_seen": 1, "orders_applied": 1, "orders_reported": 1}
        self.assertIs(civ6_ladder.with_bridge_health(full, bare), full)

    def test_the_rate_is_recorded_on_the_attempt(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("measured", orders_seen=200, orders_applied=194)))
        self.assertEqual(self.state()["attempts"][0]["applied_pct"], 97.0)

    def test_a_run_without_totals_records_no_rate_and_fails_nothing(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("unmeasured")))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertIsNone(self.state()["attempts"][0]["applied_pct"])
        self.assertEqual(
            civ6_ladder.check(self.runs, self.ledger, None, self.snapshot,
                              min_applied=95.0), 0)

    def test_check_floors_the_newest_measured_run(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("healthy", orders_seen=100, orders_applied=97,
                               finished="2026-08-15T00:00:00Z")))
        civ6_ladder.record_summary(write_run(
            self.runs, summary("regressed", orders_seen=100, orders_applied=80,
                               finished="2026-08-16T00:00:00Z")))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        with redirect_stdout(io.StringIO()) as out:
            code = civ6_ladder.check(self.runs, self.ledger, None,
                                     self.snapshot, min_applied=95.0)
        self.assertEqual(code, 1)
        self.assertIn("refusal ledger", out.getvalue())
        # And an unmeasured run arriving later must not mask the reading:
        # the floor reads the newest run that measured itself.
        civ6_ladder.record_summary(write_run(
            self.runs, summary("died-early", finished="2026-08-17T00:00:00Z")))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        with redirect_stdout(io.StringIO()):
            code = civ6_ladder.check(self.runs, self.ledger, None,
                                     self.snapshot, min_applied=95.0)
        self.assertEqual(code, 1)


class ScoreLead(LedgerCase):
    """The gap to the best rival rides the ledger; outcome.score cannot."""

    def test_final_standing_reads_the_last_turn_that_saw_both(self):
        events = self.runs / "events.jsonl"
        events.write_text("\n".join([
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 1,
                        "score": 10, "rival_best": 12}),
            json.dumps({"kind": "turn", "ctx": "agent", "turn": 250,
                        "score": 731, "rival_best": 1200}),
            # The victory event's score is the LOCAL seat's, never a rival's.
            json.dumps({"kind": "victory", "score": 715, "team": 5}),
        ]))
        self.assertEqual(civ6_ladder.final_standing(events), (731, 1200))

    def test_the_lead_is_recorded_on_the_attempt(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("gap", rival_best=1200, last_score=731)))
        entry = self.state()["attempts"][0]
        self.assertEqual(entry["rival_best"], 1200)
        self.assertEqual(entry["lead"], -469)

    def test_an_unmeasured_run_records_no_lead(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("old")))
        entry = self.state()["attempts"][0]
        self.assertIsNone(entry["rival_best"])
        self.assertIsNone(entry["lead"])


class ConcurrentWriters(LedgerCase):
    """Two games finishing at once must not erase one another's attempt.

    Recording is a whole-file read-modify-write and this host plays games in
    parallel, so the window is real: on 2026-08-17 the runs directory held 41
    summaries the live ledger had never seen, including the first Settler win.
    """

    def record_together(self, tags: list[str], *, delay: float = 0.05) -> None:
        """Record every tag from its own thread, forcing them to interleave.

        The sleep goes between the load and the save so the race is certain
        rather than lucky: without the lock every writer reads the same empty
        ledger and the last one to finish wins.
        """
        paths = [write_run(self.runs, summary(tag)) for tag in tags]
        real_apply = civ6_ladder.apply

        def slow_apply(state, body):
            changed = real_apply(state, body)
            time.sleep(delay)
            return changed

        civ6_ladder.apply = slow_apply
        self.addCleanup(setattr, civ6_ladder, "apply", real_apply)
        threads = [threading.Thread(target=civ6_ladder.record_summary,
                                    args=(path,)) for path in paths]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join(timeout=60)

    def test_no_attempt_is_lost_when_four_runs_finish_at_once(self):
        tags = [f"civvis-{index}" for index in range(4)]
        self.record_together(tags)
        self.assertEqual(sorted(a["tag"] for a in self.state()["attempts"]),
                         sorted(tags))

    def test_the_ledger_is_replaced_atomically_and_leaves_no_scratch(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        leftovers = [p.name for p in self.runs.iterdir()
                     if p.name.endswith(".tmp") or p.name.endswith(".lock")]
        self.assertEqual(leftovers, [])
        # Readable as JSON means the replace was whole-file, not a truncate.
        self.assertEqual(len(self.state()["attempts"]), 1)

    def test_streamed_rows_leave_the_previous_ledger_intact_after_a_write_failure(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        previous = self.ledger.read_bytes()
        first = {"tag": "replacement", "detail": "a" * (2 * 1024 * 1024)}
        last = {"tag": "write fails here"}
        real_dumps = json.dumps

        def fail_after_first_row(item, *args, **kwargs):
            if item is last:
                [scratch] = self.runs.glob(f".{self.ledger.name}.*.tmp")
                self.assertGreater(scratch.stat().st_size, 1024 * 1024)
                self.assertEqual(self.ledger.read_bytes(), previous)
                raise OSError("simulated full disk after the first row")
            return real_dumps(item, *args, **kwargs)

        with patch.object(civ6_ladder.json, "dumps", side_effect=fail_after_first_row):
            with self.assertRaisesRegex(OSError, "simulated full disk"):
                civ6_ladder.save({"attempts": [first, last], "wins": {}}, self.ledger)
        self.assertEqual(self.ledger.read_bytes(), previous)
        self.assertEqual(list(self.runs.glob(f".{self.ledger.name}.*.tmp")), [])

    def test_the_ledger_text_is_the_same_document_one_attempt_a_line(self):
        for tag in ("civvis-1", "civvis-2", "civvis-3"):
            civ6_ladder.record_summary(write_run(self.runs, summary(tag)))
        text = self.ledger.read_text()
        state = json.loads(text)
        # Layout only: the indented form the ledger used to be written in
        # reads back as the very same document.
        self.assertEqual(json.loads(json.dumps(state, indent=2, sort_keys=True)), state)
        self.assertEqual(civ6_ladder.ledger_text(state), text)
        self.assertEqual(civ6_ladder.load(self.ledger), state)
        lines = text.splitlines()
        self.assertEqual(lines[0], '{"attempts": [')
        rows = [line for line in lines if line.startswith('{"') and '"tag"' in line]
        self.assertEqual(len(rows), 3)
        for row, tag in zip(rows, ("civvis-1", "civvis-2", "civvis-3")):
            self.assertEqual(json.loads(row.rstrip(","))["tag"], tag)
        # Everything that is not an attempt still follows, on the last line.
        self.assertTrue(lines[-1].startswith("], "), lines[-1][:40])
        for key in state:
            if key != "attempts":
                self.assertIn(f'"{key}": ', lines[-1])
        self.assertTrue(text.endswith("}\n"))

    def test_the_ledger_text_survives_every_shape_a_state_can_take(self):
        awkward = {"tag": 'a "quoted" tag\nwith a newline, a comma and a ] bracket',
                   "nested": {"attempts": [1, 2], "x": None}, "pi": 3.5, "ok": True}
        for state in (
            {"attempts": [], "wins": {}},
            {"attempts": []},
            {"attempts": [awkward], "wins": {"DIFFICULTY_DEITY": 2}, "victory_types": ["a"]},
            {"attempts": [awkward, {}, {"tag": "x"}]},
            {"wins": {}},                       # no attempts key at all
            {"attempts": None, "wins": {}},     # nor a list
            {"attempts": [{"tag": "é\u2028"}], "Aardvark": 1, "zebra": [1, {"b": 2}]},
        ):
            with self.subTest(state=str(state)[:60]):
                text = civ6_ladder.ledger_text(state)
                self.assertEqual(json.loads(text), state)
                self.assertTrue(text.endswith("\n"))
                self.assertEqual(text.count("\n"),
                                 1 + (len(state["attempts"]) + 1
                                      if isinstance(state.get("attempts"), list)
                                      and state["attempts"] else 0))

    def test_an_indented_ledger_from_before_is_read_and_rewritten(self):
        """The seat's existing ledger is the indented form; the first game
        after this change loads it, adds its row and writes the new layout."""
        old = {"attempts": [], "wins": {}}
        civ6_ladder.apply(old, json.loads(write_run(self.runs, summary("civvis-0")).read_text()))
        self.ledger.write_text(json.dumps(old, indent=2, sort_keys=True) + "\n")
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        state = self.state()
        self.assertEqual([a["tag"] for a in state["attempts"]], ["civvis-0", "civvis-1"])
        self.assertEqual(self.ledger.read_text(), civ6_ladder.ledger_text(state))

    def test_a_lock_left_by_a_dead_writer_is_broken_not_waited_on(self):
        lock = self.ledger.parent / (self.ledger.name + ".lock")
        lock.write_text("99999\n")
        old = time.time() - 600
        os.utime(lock, (old, old))
        # stale_after is 120s by default, so a ten-minute-old lock is a corpse.
        civ6_ladder.record_summary(write_run(self.runs, summary("civvis-1")))
        self.assertEqual(len(self.state()["attempts"]), 1)
        self.assertFalse(lock.exists())

    def test_a_live_lock_is_reported_rather_than_silently_ignored(self):
        lock = self.ledger.parent / (self.ledger.name + ".lock")
        lock.write_text("1\n")
        self.addCleanup(lambda: lock.unlink(missing_ok=True))
        with self.assertRaises(civ6_ladder.LedgerBusy) as caught:
            with civ6_ladder.ledger_lock(self.ledger, timeout=0.05):
                pass
        # The message must name the remedy: the summary is still on disk.
        self.assertIn("sync", str(caught.exception))


class TheEarliestWinIsTheMilestone(LedgerCase):
    """A rung is claimed at the time it was first climbed, not first filed."""

    def test_a_win_recorded_late_moves_the_milestone_back(self):
        # The order this host actually produced: the 23:23Z win recorded
        # itself, the 06:49Z win was dropped, and `sync` rescued it later.
        civ6_ladder.record_summary(write_run(self.runs, summary(
            "second-win", won=True, finished="2026-08-16T23:23:58Z")))
        self.assertEqual(
            self.state()["wins"]["DIFFICULTY_SETTLER"]["tag"], "second-win")
        write_run(self.runs, summary(
            "first-win", won=True, finished="2026-08-16T06:49:58Z"))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.sync(self.runs, self.ledger)
        win = self.state()["wins"]["DIFFICULTY_SETTLER"]
        self.assertEqual(win["tag"], "first-win")
        self.assertEqual(win["utc"], "2026-08-16T06:49:58Z")

    def test_a_later_win_never_moves_the_milestone_forward(self):
        civ6_ladder.record_summary(write_run(self.runs, summary(
            "first-win", won=True, finished="2026-08-16T06:49:58Z")))
        civ6_ladder.record_summary(write_run(self.runs, summary(
            "second-win", won=True, finished="2026-08-16T23:23:58Z")))
        self.assertEqual(
            self.state()["wins"]["DIFFICULTY_SETTLER"]["tag"], "first-win")

    def test_sync_recovers_a_win_the_live_record_dropped(self):
        write_run(self.runs, summary("dropped-win", won=True,
                                     finished="2026-08-16T06:49:58Z"))
        with redirect_stdout(io.StringIO()):
            civ6_ladder.sync(self.runs, self.ledger)
        self.assertIn("DIFFICULTY_SETTLER", self.state()["wins"])


class TheTableSaysWhatHappened(LedgerCase):
    """Absent and zero are different answers, and Score Victory is zero."""

    def test_a_score_victory_is_named_not_rendered_as_unknown(self):
        civ6_ladder.record_summary(write_run(self.runs, summary(
            "score-win", won=True,
            outcome={"kind": "victory", "won": True, "victory": 0})))
        # The rung table only; the attempt log below it repeats the tag.
        row = [line for line in
               civ6_ladder.markdown_for(self.state()).splitlines()
               if line.startswith("| 1 | Settler |")]
        self.assertEqual(len(row), 1, "the rung row should be rendered once")
        self.assertNotIn("?", row[0])
        self.assertIn("| 0 |", row[0])

    def test_cell_tells_absent_and_zero_apart(self):
        self.assertEqual(civ6_ladder.cell(0), "0")
        self.assertEqual(civ6_ladder.cell(None), "—")
        self.assertEqual(civ6_ladder.cell(""), "—")
        self.assertEqual(civ6_ladder.cell(250), "250")

    def test_an_attempt_with_no_score_renders_a_dash_not_none(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("thin", last_turn=None, last_score=None)))
        table = civ6_ladder.markdown_for(self.state())
        self.assertNotIn("None", table)


VICTORY_TABLE = [
    {"index": 0, "type": "VICTORY_SCORE"},
    {"index": 3, "type": "VICTORY_CULTURE"},
    {"index": 5, "type": "VICTORY_TECHNOLOGY"},
]


class TheVictoryHasAName(LedgerCase):
    """The index the event reported, glossed by the host's own victory table.

    The milestones are stated per victory type, so a row reading `5` cannot
    substantiate a Science claim or refute a Culture one.
    """

    def test_the_name_comes_from_the_host_table_in_the_same_record(self):
        entry = civ6_ladder.entry_from(summary(
            "named", won=True,
            outcome={"kind": "victory", "won": True, "victory": 5},
            seat={"victory_types": VICTORY_TABLE}))
        self.assertEqual(entry["victory"], 5)
        self.assertEqual(entry["victory_type"], "VICTORY_TECHNOLOGY")

    def test_a_run_without_the_export_keeps_the_index_and_names_nothing(self):
        """⚠ The whole point of the raw index is that a missing table produces a
        blank, never an invented literal."""
        entry = civ6_ladder.entry_from(summary(
            "unnamed", won=True,
            outcome={"kind": "victory", "won": True, "victory": 5}))
        self.assertEqual(entry["victory"], 5)
        self.assertIsNone(entry["victory_type"])

    def test_an_index_absent_from_the_table_is_not_guessed(self):
        entry = civ6_ladder.entry_from(summary(
            "gap", won=True,
            outcome={"kind": "victory", "won": True, "victory": 4},
            seat={"victory_types": VICTORY_TABLE}))
        self.assertIsNone(entry["victory_type"])

    def test_a_run_that_never_ended_has_no_victory_at_all(self):
        entry = civ6_ladder.entry_from(summary("stopped"))
        self.assertIsNone(entry["victory"])
        self.assertIsNone(entry["victory_type"])

    def test_the_rung_row_carries_the_name_beside_the_index(self):
        civ6_ladder.record_summary(write_run(self.runs, summary(
            "science-win", won=True,
            outcome={"kind": "victory", "won": True, "victory": 5},
            seat={"victory_types": VICTORY_TABLE})))
        row = next(line for line in
                   civ6_ladder.markdown_for(self.state()).splitlines()
                   if line.startswith("| 1 | Settler |"))
        self.assertIn("| 5 | VICTORY_TECHNOLOGY |", row)


class RedrawingIsNotPublishing(LedgerCase):
    """⚠ `publish` imports this machine's runs; `render` cannot.

    A contributor changing how a row is drawn reaches for the command that
    rewrites the file, and `publish` was the only one — so redrawing the table
    also landed whatever attempts the local ledger happened to hold. On this
    laptop that was eighteen rows of fortnight-old experiments, dated before the
    newest row already in the snapshot.
    """

    def _snapshot(self, attempts):
        path = Path(self._tmp.name) / "snapshot.json"
        path.write_text(json.dumps({"attempts": attempts, "wins": {}}))
        return path

    def test_render_reads_the_snapshot_and_writes_only_the_markdown(self):
        snapshot = self._snapshot([{"tag": "a", "won": False, "configured": True,
                                    "difficulty": "DIFFICULTY_SETTLER",
                                    "turns": 250, "score": 100, "utc": "x"}])
        before = snapshot.read_text()
        markdown = Path(self._tmp.name) / "out.md"
        civ6_ladder.render(snapshot, markdown)
        self.assertEqual(snapshot.read_text(), before)
        self.assertIn("`a`", markdown.read_text())

    def test_render_ignores_the_live_ledger_entirely(self):
        """The signature has no ledger in it — the guarantee is structural."""
        civ6_ladder.record_summary(write_run(self.runs, summary("local-only")))
        snapshot = self._snapshot([])
        markdown = Path(self._tmp.name) / "out.md"
        civ6_ladder.render(snapshot, markdown)
        self.assertNotIn("local-only", markdown.read_text())
        self.assertEqual(json.loads(snapshot.read_text())["attempts"], [])

    def test_publish_still_lands_the_live_ledger(self):
        """The import path is unchanged; only the accident is removed."""
        civ6_ladder.record_summary(write_run(self.runs, summary("landed")))
        snapshot = Path(self._tmp.name) / "snapshot.json"
        markdown = Path(self._tmp.name) / "out.md"
        civ6_ladder.publish(self.ledger, snapshot, markdown)
        tags = [a["tag"] for a in json.loads(snapshot.read_text())["attempts"]]
        self.assertIn("landed", tags)


class TheBoardRecordsEveryVictoryNotJustTheRung(LedgerCase):
    """★★★★★ `wins` has ONE SLOT PER DIFFICULTY and the Settler slot is full.

    The objective list is five victory types at one difficulty. The rung claim
    keeps the earliest win at a difficulty — right for a rung, and unable to
    represent "Settler, but by Science this time": a later win at a claimed rung
    loses the comparison and survives only as an ordinary attempt row.
    """

    def _state(self, *attempts, victory_types=None):
        state = {"attempts": list(attempts), "wins": {}}
        if victory_types is not None:
            state["victory_types"] = victory_types
        return state

    @staticmethod
    def _win(index, utc, difficulty="DIFFICULTY_SETTLER", name=None,
             configured=True):
        return {"victory": index, "victory_type": name, "utc": utc, "won": True,
                "configured": configured, "difficulty": difficulty}

    def test_a_second_victory_type_at_a_claimed_rung_is_recorded(self):
        """The exact case the rung table drops."""
        board = civ6_ladder.victory_board(self._state(
            self._win(0, "2026-08-16T06:49:58Z", name="VICTORY_SCORE"),
            self._win(5, "2026-08-20T00:00:00Z", name="VICTORY_TECHNOLOGY"),
        ))
        rows = {index: beaten for index, _, beaten in board}
        self.assertEqual(rows[0]["DIFFICULTY_SETTLER"], "2026-08-16T06:49:58Z")
        self.assertEqual(rows[5]["DIFFICULTY_SETTLER"], "2026-08-20T00:00:00Z")

    def test_the_rung_table_really_does_drop_it(self):
        """Not an assumption about the other code — a check on it, so this
        test fails loudly if `wins` ever gains its own per-type key."""
        state = {"attempts": [], "wins": {}}
        for tag, utc, victory in (("score-first", "2026-08-16T06:49:58Z", 0),
                                  ("science-later", "2026-08-20T00:00:00Z", 5)):
            civ6_ladder.apply(state, summary(
                tag, won=True, finished=utc,
                outcome={"kind": "victory", "won": True, "victory": victory}))
        self.assertEqual(len(state["wins"]), 1)
        self.assertEqual(state["wins"]["DIFFICULTY_SETTLER"]["victory"], 0)
        # ...while the board carries both.
        self.assertEqual(
            sorted(index for index, _, _ in civ6_ladder.victory_board(state)),
            [0, 5])

    def test_earliest_wins_per_type_the_same_way_the_rung_does(self):
        board = civ6_ladder.victory_board(self._state(
            self._win(5, "2026-08-20T00:00:00Z"),
            self._win(5, "2026-08-18T00:00:00Z"),
        ))
        self.assertEqual(board[0][2]["DIFFICULTY_SETTLER"], "2026-08-18T00:00:00Z")

    def test_each_difficulty_is_its_own_column(self):
        board = civ6_ladder.victory_board(self._state(
            self._win(5, "2026-08-20T00:00:00Z"),
            self._win(5, "2026-08-25T00:00:00Z", difficulty="DIFFICULTY_CHIEFTAIN"),
        ))
        self.assertEqual(board[0][2], {
            "DIFFICULTY_SETTLER": "2026-08-20T00:00:00Z",
            "DIFFICULTY_CHIEFTAIN": "2026-08-25T00:00:00Z"})

    def test_a_win_in_a_game_that_drifted_off_its_settings_claims_nothing(self):
        self.assertEqual(civ6_ladder.victory_board(self._state(
            self._win(5, "2026-08-20T00:00:00Z", configured=False))), [])

    def test_a_difficulty_that_is_not_a_rung_claims_nothing(self):
        self.assertEqual(civ6_ladder.victory_board(self._state(
            self._win(5, "2026-08-20T00:00:00Z", difficulty="DIFFICULTY_SANDBOX"))),
            [])

    def test_every_victory_the_host_offers_gets_a_row_even_unbeaten(self):
        """A checklist, not a list of things that happened."""
        board = civ6_ladder.victory_board(self._state(
            self._win(0, "2026-08-16T06:49:58Z"),
            victory_types=[{"index": 0, "type": "VICTORY_SCORE"},
                           {"index": 5, "type": "VICTORY_TECHNOLOGY"},
                           {"index": 3, "type": "VICTORY_CULTURE"}]))
        self.assertEqual([(index, name) for index, name, _ in board],
                         [(0, "VICTORY_SCORE"), (5, "VICTORY_TECHNOLOGY"),
                          (3, "VICTORY_CULTURE")])
        self.assertEqual(board[1][2], {})

    def test_a_win_the_host_table_does_not_carry_is_still_on_the_board(self):
        """The win is the evidence; the table is only the gloss."""
        board = civ6_ladder.victory_board(self._state(
            self._win(6, "2026-08-20T00:00:00Z"),
            victory_types=[{"index": 0, "type": "VICTORY_SCORE"}]))
        self.assertEqual([index for index, _, _ in board], [0, 6])

    def test_nothing_won_and_no_host_table_renders_no_board_at_all(self):
        self.assertEqual(civ6_ladder.victory_board(self._state()), [])

    def test_the_host_table_is_kept_from_the_first_run_that_exports_it(self):
        state = {"attempts": [], "wins": {}}
        table = [{"index": 0, "type": "VICTORY_SCORE"}]
        civ6_ladder.apply(state, summary("first", seat={"victory_types": table}))
        self.assertEqual(state["victory_types"], table)
        # It is a property of the game, not the run: a later run does not
        # overwrite it, so one bad export cannot rewrite the board's rows.
        civ6_ladder.apply(state, summary(
            "second", seat={"victory_types": [{"index": 9, "type": "VICTORY_ODD"}]}))
        self.assertEqual(state["victory_types"], table)


class EveryRowSaysWhichLaneItPlayed(LedgerCase):
    """★★★★★ 307 rows and no column for the objective.

    The summary recorded every setting of the GAME — difficulty, size, speed,
    modes, turn cap — and not the one setting that says what the AGENT was
    trying to do. That was survivable while the launchers offered one workable
    lane. #1871 made all six of `VictoryTarget`'s variants selectable, so rows
    from here on can differ in objective, and a ledger that cannot separate them
    cannot answer the only question anyone asks of it.
    """

    def test_the_asked_for_lane_reaches_the_ledger_row(self):
        entry = civ6_ladder.entry_from(summary("aimed", victory_target="religious"))
        self.assertEqual(entry["victory_target"], "religious")

    def test_a_row_from_before_the_column_existed_reads_absent_not_wrong(self):
        self.assertIsNone(civ6_ladder.entry_from(summary("older"))["victory_target"])

    def test_what_was_asked_for_and_what_was_won_are_different_columns(self):
        """`civvis` is the absence of a pinned target, not a seventh victory
        condition, so it must never be confused with the outcome."""
        entry = civ6_ladder.entry_from(summary(
            "chose", won=True, victory_target="civvis",
            outcome={"kind": "victory", "won": True, "victory": 4},
            seat={"victory_types": [{"index": 4, "type": "VICTORY_RELIGIOUS"}]}))
        self.assertEqual(entry["victory_target"], "civvis")
        self.assertEqual(entry["victory"], 4)
        self.assertEqual(entry["victory_type"], "VICTORY_RELIGIOUS")

    def test_the_attempt_table_shows_the_lane(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("shown", victory_target="diplomatic")))
        table = civ6_ladder.markdown_for(self.state())
        self.assertIn("| playing for |", table)
        row = next(line for line in table.splitlines() if "`shown`" in line)
        self.assertIn("| diplomatic |", row)

    def test_a_row_without_a_lane_renders_a_dash_not_none(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("older")))
        self.assertNotIn("None", civ6_ladder.markdown_for(self.state()))


class ARowSaysWhichGameItWasPlayedIn(LedgerCase):
    """★★★★★ A ladder is a comparison, and a comparison needs the rows to be
    the same game.

    `civ6_play.py` checks the ruleset and the optional modes from inside the
    running game and refuses a run that does not match. None of it reached the
    record: 307 rows carried neither field, so "these are all Settler games" was
    an assertion with nothing under it. A mode PERSISTS — GAMEMODE_HEROES ran on
    a live game with twelve hero units while every log said plain Gathering
    Storm — and the ruleset is the same axis one level up.
    """

    def test_the_row_records_what_the_game_reported(self):
        entry = civ6_ladder.entry_from(summary(
            "checked", ruleset="RULESET_EXPANSION_2", modes=[]))
        self.assertEqual(entry["ruleset"], "RULESET_EXPANSION_2")
        self.assertEqual(entry["modes"], [])

    def test_a_row_from_before_the_readback_is_absent_not_agreed(self):
        entry = civ6_ladder.entry_from(summary("older"))
        self.assertIsNone(entry["ruleset"])
        self.assertIsNone(entry["modes"])

    def test_the_note_counts_unverified_rows_separately(self):
        note = " ".join(civ6_ladder.same_game_note([
            {"ruleset": "RULESET_EXPANSION_2"}, {"ruleset": None}, {"ruleset": None},
        ]))
        self.assertIn("RULESET_EXPANSION_2", note)
        self.assertIn("2 row(s) carry no ruleset readback", note)

    def test_an_unreadable_readback_is_unverified_not_a_ruleset_recorded(self):
        """★★★★★ `?` IS THE MOD'S ANSWER FOR A LOOKUP THAT FAILED, and because
        it is a truthy string it was printed as a ruleset this record had
        observed. The published prose read "Rulesets recorded: ?,
        RULESET_EXPANSION_2" over three rows whose ruleset nobody knows —
        `civvis-20260818T032030Z`, `040903Z` and `045332Z`, all three played to
        223/250/250 turns.
        """
        note = " ".join(civ6_ladder.same_game_note([
            {"ruleset": "RULESET_EXPANSION_2"},
            {"ruleset": civ6_ladder.UNREADABLE},
            {"ruleset": None},
        ]))
        self.assertIn("Rulesets recorded: RULESET_EXPANSION_2.", note)
        self.assertNotIn("?,", note)
        self.assertIn("2 row(s) carry no ruleset readback", note)

    def test_the_note_says_unverified_is_not_a_mismatch(self):
        """The prose is the only thing a reader has. It must not let an
        unverified row be read as a game played under the wrong rules."""
        note = " ".join(civ6_ladder.same_game_note([{"ruleset": None}]))
        self.assertIn("Unverified is not a mismatch", note)

    def test_rows_misfiled_before_the_distinction_existed_are_owned(self):
        """⚠ ROWS ARE NEVER REWRITTEN, so the three games filed as
        `wrong_ruleset` on an unreadable readback still read that way in the
        table. Without this line the note above contradicts them."""
        note = " ".join(civ6_ladder.same_game_note([
            {"ruleset": civ6_ladder.UNREADABLE, "reason": "wrong_ruleset"},
            {"ruleset": civ6_ladder.UNREADABLE, "reason": "wrong_ruleset"},
            {"ruleset": "RULESET_EXPANSION_2", "reason": "stopped"},
        ]))
        self.assertIn("2 of those row(s) were nevertheless recorded as", note)

    def test_a_genuinely_wrong_ruleset_row_is_not_called_misfiled(self):
        """The game reported a ruleset and it differed. That refusal was
        correct and must not be excused by this line."""
        note = " ".join(civ6_ladder.same_game_note([
            {"ruleset": "RULESET_STANDARD", "reason": "wrong_ruleset"},
        ]))
        self.assertNotIn("nevertheless recorded", note)

    def test_a_mode_that_was_on_is_called_out(self):
        note = " ".join(civ6_ladder.same_game_note([
            {"ruleset": "RULESET_EXPANSION_2", "modes": ["GAMEMODE_HEROES"]},
        ]))
        self.assertIn("GAMEMODE_HEROES", note)
        self.assertIn("not measuring the same game", note)

    def test_a_clean_record_says_so_without_a_warning(self):
        note = " ".join(civ6_ladder.same_game_note([
            {"ruleset": "RULESET_EXPANSION_2", "modes": []},
        ]))
        self.assertNotIn("⚠", note)
        self.assertNotIn("no ruleset readback", note)


class RivalVictoriesAreCompletedGames(LedgerCase):
    def test_rival_victory_survives_recording_and_renders_as_an_outcome(self):
        for index in (0, 5):
            with self.subTest(index=index):
                tag = f"rival-victory-{index}"
                civ6_ladder.record_summary(write_run(self.runs, summary(
                    tag, outcome={"kind": "victory", "won": False,
                                  "victory": index, "team": 4})))
                state = self.state()
                entry = next(a for a in state["attempts"] if a["tag"] == tag)
                self.assertEqual(entry["reason"], "stopped")
                self.assertFalse(entry["won"])
                self.assertFalse(entry["defeat"])
                row = next(line for line in civ6_ladder.markdown_for(state).splitlines()
                           if f"`{tag}`" in line)
                self.assertIn("| rival victory |", row)
                self.assertNotIn("| stopped |", row)

    def test_historical_victory_rows_need_no_raw_run_or_backfill(self):
        state = {"attempts": [dict(civ6_ladder.entry_from(summary("historic")),
                                   victory=5, won=False)], "wins": {}}
        self.assertIn("| rival victory |", civ6_ladder.markdown_for(state))

    def test_no_terminal_evidence_still_reports_the_stop_reason(self):
        civ6_ladder.record_summary(write_run(self.runs, summary("no-outcome")))
        row = next(line for line in civ6_ladder.markdown_for(self.state()).splitlines()
                   if "`no-outcome`" in line)
        self.assertIn("| stopped |", row)
        self.assertNotIn("rival victory", row)


class ADefeatIsNotAStall(LedgerCase):
    """★★★★★ OUR OWN DEFEAT WAS INDISTINGUISHABLE FROM THE HARNESS HANGING.

    `civ6_play.py` keeps the terminal event for a defeat exactly as it does for
    a victory, and the mod synthesises one when no cities remain. `entry_from`
    projected only `won`, `victory` and `victory_type`, and a defeat carries
    none of them, so an elimination landed as `{"reason": "stopped",
    "victory": null, "won": false}` — byte-identical to a run that wedged.
    Measured on `civvis-20260815T160346Z` (t233), `195951Z` (t102) and
    `210845Z` (t226), each carrying `{"kind": "defeat", "ours": true}` in
    `events.jsonl` and each filed as `stopped`.
    """

    @staticmethod
    def _defeat(tag, *, ours=True, turn=233, **extra):
        return summary(tag, last_turn=turn, reason="stopped",
                       outcome={"kind": "defeat", "ours": ours, "player": 0,
                                "turn": turn},
                       **extra)

    def test_our_elimination_reaches_the_row(self):
        entry = civ6_ladder.entry_from(self._defeat("civvis-20260815T160346Z"))
        self.assertTrue(entry["defeat"])
        self.assertFalse(entry["won"], "losing is not winning")

    def test_a_stall_and_a_defeat_are_not_the_same_row(self):
        """The whole defect: two different endings, one indistinguishable row."""
        stalled = civ6_ladder.entry_from(
            summary("hung", reason="stalled: no event for 240s"))
        lost = civ6_ladder.entry_from(self._defeat("lost"))
        self.assertNotEqual(
            (stalled["won"], stalled["defeat"]), (lost["won"], lost["defeat"]))
        self.assertFalse(stalled["defeat"])

    def test_a_rivals_elimination_is_not_ours(self):
        """⚠ Civilization VI emits a `defeat` when ANY player is eliminated,
        including a city-state; 39 of the 111 run event streams still on
        this machine carry at least one.
        `civ6_play.finished()` already refuses to stop on those — a run was cut
        sixteen turns short of a score victory because player 7 died — and the
        recording side needs the same distinction."""
        entry = civ6_ladder.entry_from(self._defeat("rival-died", ours=False))
        self.assertFalse(entry["defeat"])

    def test_a_victory_is_not_recorded_as_a_defeat(self):
        entry = civ6_ladder.entry_from(summary("won-it", won=True))
        self.assertTrue(entry["won"])
        self.assertFalse(entry["defeat"])

    def test_a_row_from_before_the_column_existed_reads_false_not_none(self):
        self.assertFalse(civ6_ladder.entry_from(summary("older"))["defeat"])

    def test_the_attempt_table_says_defeat_where_it_said_stopped(self):
        civ6_ladder.record_summary(write_run(
            self.runs, self._defeat("civvis-20260815T195951Z", turn=102)))
        row = next(line for line in civ6_ladder.markdown_for(
            self.state()).splitlines() if "civvis-20260815T195951Z" in line)
        self.assertIn("| defeat |", row)
        self.assertNotIn("| stopped |", row)

    def test_a_stalled_row_still_reports_how_it_stalled(self):
        civ6_ladder.record_summary(write_run(self.runs, summary(
            "wedged", reason="stalled: no event for 240s")))
        row = next(line for line in civ6_ladder.markdown_for(
            self.state()).splitlines() if "`wedged`" in line)
        self.assertIn("stalled: no event for 240s", row)
        self.assertNotIn("defeat", row)

    def test_the_ending_census_counts_eliminations_apart_from_the_stalls(self):
        for tag in ("civvis-a", "civvis-b"):
            civ6_ladder.record_summary(write_run(self.runs, self._defeat(tag)))
        civ6_ladder.record_summary(write_run(self.runs, summary("won-it", won=True)))
        table = civ6_ladder.markdown_for(self.state())
        self.assertIn("2 more ended in our own elimination", table)

    def test_an_empty_record_renders_nothing(self):
        self.assertEqual(civ6_ladder.same_game_note([]), [])


class TheCensusSaysWhichLanesComplete(unittest.TestCase):
    """Which victory conditions have ended a game here — the record's only
    empirical evidence about lane reachability inside the turn budget."""

    @staticmethod
    def _attempts(*pairs):
        return [{"victory": index, "victory_type": name}
                for index, name in pairs]

    def test_it_counts_every_terminal_event_ours_and_theirs(self):
        census = civ6_ladder.victory_census(self._attempts(
            (0, None), (0, None), (6, None), (0, None)))
        self.assertEqual(census, [(0, None, 3), (6, None, 1)])

    def test_runs_that_never_ended_are_not_counted_as_a_lane(self):
        census = civ6_ladder.victory_census(
            [{"victory": None}, {"reason": "stopped"}, {"victory": 3}])
        self.assertEqual(census, [(3, None, 1)])

    def test_a_name_seen_once_labels_every_row_with_that_index(self):
        """One run with the export names the index for the whole history."""
        census = civ6_ladder.victory_census(self._attempts(
            (3, None), (3, "VICTORY_CULTURE"), (3, None)))
        self.assertEqual(census, [(3, "VICTORY_CULTURE", 3)])

    def test_ties_break_on_the_index_so_the_table_is_deterministic(self):
        census = civ6_ladder.victory_census(self._attempts((6, None), (2, None)))
        self.assertEqual([row[0] for row in census], [2, 6])

    def test_score_victory_is_index_zero_and_survives_the_falsy_trap(self):
        census = civ6_ladder.victory_census(self._attempts((0, "VICTORY_SCORE")))
        self.assertEqual(census, [(0, "VICTORY_SCORE", 1)])


class ThePublishedPairAgrees(unittest.TestCase):
    """The committed markdown must be derivable from the committed snapshot.

    ⚠ THE TWO COMMITTED FILES ARE ONE RECORD IN TWO FORMATS AND NOTHING JOINED
    THEM. `docs/CIV6_LADDER.md` says "do not edit it by hand" and no gate could
    tell whether somebody had. This is the join: regenerate the markdown from
    the snapshot beside it and require them to match, so a hand edit, a partial
    publish, or a snapshot landed without its markdown fails the suite that
    already runs on every pull request.
    """

    def test_the_markdown_matches_its_snapshot(self):
        if not civ6_ladder.DATA.is_file():
            self.skipTest("no published snapshot yet")
        state = json.loads(civ6_ladder.DATA.read_text())
        self.assertEqual(
            civ6_ladder.LEDGER.read_text(),
            civ6_ladder.markdown_for(state),
            "docs/CIV6_LADDER.md is out of step with docs/civ6_ladder.json; "
            "run `python3 tools/civ6_ladder.py publish` and land both files")


class TheRecordBelongsToTheFleetNotToOneMachine(LedgerCase):
    """★★★★★ 76 GAMES WERE PLAYED, RECORDED, AND COULD NEVER REACH THE RECORD.

    `load` seeds a machine with no live ledger from the committed snapshot and
    then never consults it again, and `publish` wrote that machine's ledger
    over the shared document. Once a second Civilization VI seat existed, the
    two records forked from the 255 attempts of #1767 and every publish after
    that was one seat's copy. On 2026-08-23 the snapshot held 349 attempts and
    `mbp-m5-max-128` held 331: 255 shared, 94 only published, **76 only on
    this machine — including nine Settler victories** — and `check` reported
    "snapshot in step", because it compared the two lengths and 331 is not
    more than 349.
    """

    def _rows(self, tags):
        return [{"tag": tag, "utc": f"2026-08-1{i}T00:00:00Z",
                 "difficulty": "DIFFICULTY_SETTLER", "configured": True,
                 "won": False, "turns": 250, "score": 100}
                for i, tag in enumerate(tags)]

    def _snapshot(self, tags):
        self.snapshot.write_text(
            json.dumps({"attempts": self._rows(tags), "wins": {}}))

    def _live(self, tags):
        """Write the live ledger directly: a seat that forked from the record
        has rows the snapshot never had, and lacks rows the snapshot gained."""
        self.ledger.write_text(
            json.dumps({"attempts": self._rows(tags), "wins": {}}))

    def check(self, **kwargs) -> int:
        with redirect_stdout(io.StringIO()) as out:
            code = civ6_ladder.check(self.runs, self.ledger, None,
                                     self.snapshot, **kwargs)
        self.last_report = out.getvalue()
        return code

    def test_publish_keeps_every_row_another_seat_landed(self):
        self._snapshot(["remote-1", "remote-2"])
        self._live(["local-1"])
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertEqual(
            [a["tag"] for a in json.loads(self.snapshot.read_text())["attempts"]],
            ["remote-1", "remote-2", "local-1"])

    def test_publishing_twice_lands_nothing_the_second_time(self):
        self._snapshot(["remote-1"])
        self._live(["local-1"])
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertEqual(
            [a["tag"] for a in json.loads(self.snapshot.read_text())["attempts"]],
            ["remote-1", "local-1"])

    def test_a_longer_snapshot_is_not_evidence_the_ledger_was_published(self):
        """The 2026-08-23 shape exactly: more rows published than recorded
        here, and two of the recorded ones in no published record at all."""
        self._snapshot(["shared", "remote-1", "remote-2", "remote-3"])
        self._live(["shared", "local-1", "local-2"])
        state = json.loads(self.ledger.read_text())
        published = json.loads(self.snapshot.read_text())
        self.assertLess(len(state["attempts"]), len(published["attempts"]),
                        "the fixture must reproduce the count that hid it")
        self.assertEqual(self.check(), 1)
        self.assertIn("2 attempt(s) recorded here are in no published "
                      "snapshot", self.last_report)
        self.assertIn("publish", self.last_report)

    def test_the_other_seats_rows_are_a_note_and_not_a_failure(self):
        self._snapshot(["remote-1"])
        self._live(["local-1"])
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertEqual(self.check(), 0)
        self.assertIn("recorded by another seat", self.last_report)
        self.assertNotIn("LADDER:", self.last_report)

    def test_a_win_that_arrives_only_in_the_merge_claims_its_rung(self):
        base = {"attempts": [], "wins": {}}
        incoming = {"attempts": [{
            "tag": "other-seat-win", "utc": "2026-08-18T18:46:46Z",
            "difficulty": "DIFFICULTY_CHIEFTAIN", "configured": True,
            "won": True}], "wins": {}}
        merged, added = civ6_ladder.merge_state(base, incoming)
        self.assertEqual([a["tag"] for a in added], ["other-seat-win"])
        self.assertEqual(merged["wins"]["DIFFICULTY_CHIEFTAIN"]["tag"],
                         "other-seat-win")

    def test_the_earliest_win_still_stands_across_a_merge(self):
        """The milestone is when the rung was FIRST climbed, and a merge is
        exactly the late arrival that rule exists for."""
        late = {"tag": "late", "utc": "2026-08-18T00:00:00Z",
                "difficulty": "DIFFICULTY_SETTLER", "configured": True,
                "won": True}
        early = {"tag": "early", "utc": "2026-08-16T00:00:00Z",
                 "difficulty": "DIFFICULTY_SETTLER", "configured": True,
                 "won": True}
        merged, _ = civ6_ladder.merge_state(
            {"attempts": [late], "wins": {"DIFFICULTY_SETTLER": late}},
            {"attempts": [early], "wins": {}})
        self.assertEqual(merged["wins"]["DIFFICULTY_SETTLER"]["tag"], "early")
        back, _ = civ6_ladder.merge_state(
            {"attempts": [early], "wins": {"DIFFICULTY_SETTLER": early}},
            {"attempts": [late], "wins": {}})
        self.assertEqual(back["wins"]["DIFFICULTY_SETTLER"]["tag"], "early")

    def test_an_unconfigured_win_claims_nothing_through_a_merge_either(self):
        merged, _ = civ6_ladder.merge_state({"attempts": [], "wins": {}}, {
            "attempts": [{"tag": "menu-defaults", "utc": "2026-08-18T00:00:00Z",
                          "difficulty": "DIFFICULTY_SETTLER",
                          "configured": False, "won": True}], "wins": {}})
        self.assertEqual(merged["wins"], {})

    def _sync(self, quiet=True) -> str:
        with redirect_stdout(io.StringIO()) as out:
            civ6_ladder.sync(self.runs, self.ledger, quiet=quiet)
        return out.getvalue()

    def test_the_backfill_names_a_backlog_no_snapshot_has(self):
        """The one hook guaranteed to run between games says it out loud.

        `heal_the_ladder` calls `sync` before every attempt. Nothing calls
        `check`, so until this line existed an unpublished backlog was visible
        only to somebody who typed a command — and for 76 attempts nobody did.
        """
        self._snapshot(["shared"])
        self._live(["shared"])
        write_run(self.runs, summary("brand-new"))
        report = self._sync()
        self.assertIn("LADDER: 1 recorded attempt(s) are in no published "
                      "snapshot", report)
        self.assertIn("brand-new", report)

    def test_it_speaks_even_when_the_backfill_recorded_nothing(self):
        """The backlog is not created by this run; being quiet about it while
        nothing new arrives is exactly how it grew to 76."""
        self._snapshot(["shared"])
        self._live(["shared", "local-1"])
        report = self._sync()
        self.assertIn("local-1", report)

    def test_a_published_ledger_says_nothing(self):
        self._snapshot(["shared", "local-1"])
        self._live(["shared", "local-1"])
        self.assertNotIn("LADDER:", self._sync())

    def test_a_clone_with_no_snapshot_at_all_claims_nothing(self):
        """Absence of a committed record is not evidence of a backlog."""
        self._live(["local-1"])
        self.assertFalse(self.snapshot.exists())
        self.assertNotIn("LADDER:", self._sync())
        self.assertIsNone(
            civ6_ladder.unpublished_tags({"attempts": [{"tag": "x"}]}))

    def test_the_attempt_table_is_the_newest_forty_by_the_clock(self):
        """Two seats interleave, and `sync` appends old games at the end, so
        the last forty rows of the file are not the last forty games."""
        rows = [{"tag": f"remote-{i}", "utc": f"2026-08-2{i}T00:00:00Z",
                 "difficulty": "DIFFICULTY_SETTLER", "configured": True,
                 "won": False, "turns": 250, "score": 1}
                for i in range(3)]
        backfilled = [{"tag": "old-backfill", "utc": "2026-07-01T00:00:00Z",
                       "difficulty": "DIFFICULTY_SETTLER", "configured": True,
                       "won": False, "turns": 250, "score": 1}]
        table = civ6_ladder.markdown_for(
            {"attempts": rows + backfilled, "wins": {}})
        body = table.split("| run | difficulty |", 1)[1]
        self.assertLess(body.index("`old-backfill`"), body.index("`remote-0`"),
                        "a row recorded late must not sort as the newest game")


class TheCommittedRecordIsInternallyConsistent(unittest.TestCase):
    """A guard on the real `docs/civ6_ladder.json`, run by CI on every PR.

    The two ways this record can be corrupted are a hand edit and a bad merge,
    and both show up here: a tag recorded twice (a merge that appended instead
    of unioning) or a `wins` slot that is not the earliest configured win in
    `attempts` (a merge that kept one seat's milestone over an earlier one, or
    a row rewritten by hand). `ThePublishedPairAgrees` proves the markdown is
    derived from this file; this proves the file itself hangs together.
    """

    def setUp(self):
        if not civ6_ladder.DATA.is_file():
            self.skipTest("no published snapshot yet")
        self.state = json.loads(civ6_ladder.DATA.read_text())

    def test_no_attempt_is_recorded_twice(self):
        tags = [a.get("tag") for a in self.state["attempts"] if a.get("tag")]
        duplicated = sorted({t for t in tags if tags.count(t) > 1})
        self.assertEqual(duplicated, [],
                         "the published record holds the same run twice")

    def test_every_rung_names_the_earliest_configured_win_it_holds(self):
        earliest: dict = {}
        for attempt in self.state["attempts"]:
            difficulty = attempt.get("difficulty")
            if not (attempt.get("won") and attempt.get("configured")
                    and difficulty in civ6_ladder.NAMES):
                continue
            held = earliest.get(difficulty)
            if held is None or (attempt.get("utc") or "\uffff") < (
                    held.get("utc") or "\uffff"):
                earliest[difficulty] = attempt
        self.assertEqual(
            {k: v.get("tag") for k, v in self.state["wins"].items()},
            {k: v.get("tag") for k, v in earliest.items()},
            "a rung in `wins` is not the earliest configured win the record "
            "holds at that difficulty; run `civ6_ladder.py publish`")


class LatestCodeGuarantee(LedgerCase):
    """The run's revision history reaches the ledger; the watcher's silence
    fails check."""

    def test_decider_revisions_read_start_and_handoffs_deduplicated(self):
        updates = self.runs / "runtime_updates.jsonl"
        rows = [
            {"kind": "runtime_update", "status": "start", "to_revision": "aaa"},
            {"kind": "runtime_update", "status": "handoff",
             "from_revision": "aaa", "to_revision": "bbb"},
            # The handoff re-execs the brain, whose fresh start repeats bbb.
            {"kind": "runtime_update", "status": "start", "to_revision": "bbb"},
            {"kind": "runtime_update", "status": "failed_reexec",
             "to_revision": "ccc"},  # not a code change; the bridge stayed old
            {"kind": "runtime_update", "status": "handoff",
             "from_revision": "bbb", "to_revision": "ddd"},
        ]
        updates.write_text("\n".join(json.dumps(r) for r in rows))
        self.assertEqual(civ6_ladder.decider_revisions(updates),
                         ["aaa", "bbb", "ddd"])
        self.assertIsNone(civ6_ladder.decider_revisions(self.runs / "absent"))

    def test_decider_binaries_keep_actual_revision_and_digest(self):
        updates = self.runs / "runtime_updates.jsonl"
        rows = [
            {"kind": "runtime_update", "status": "start",
             "to_revision": "aaa", "source": "binary-checkout",
             "binary_revision": "aaa", "binary_source": "binary-checkout",
             "binary_sha256": "digest-a"},
            {"kind": "runtime_update", "status": "handoff",
             "to_revision": "bbb", "source": "origin/main",
             "binary_revision": "bbb", "binary_source": "published-path",
             "binary_sha256": "digest-b"},
            # The handoff's fresh brain writes this duplicate start row. Its
            # source label differs, but it is still the same executable image.
            {"kind": "runtime_update", "status": "start",
             "to_revision": "bbb", "source": "runtime-argument",
             "binary_revision": "bbb", "binary_source": "published-path",
             "binary_sha256": "digest-b"},
        ]
        updates.write_text("\n".join(json.dumps(r) for r in rows))
        self.assertEqual(
            civ6_ladder.decider_binaries(updates),
            [
                {"revision": "aaa", "source": "binary-checkout",
                 "binary_revision": "aaa", "binary_source": "binary-checkout",
                 "binary_sha256": "digest-a"},
                {"revision": "bbb", "source": "origin/main",
                 "binary_revision": "bbb", "binary_source": "published-path",
                 "binary_sha256": "digest-b"},
            ],
        )
        self.assertIsNone(civ6_ladder.decider_binaries(self.runs / "absent"))

    def test_decider_genome_reads_the_deciders_own_first_record(self):
        why = self.runs / "why.log"
        why.write_text(
            "[genome] no strategy 'WildCard9' in /x/data/league\n"
            '{"civ":null,"kind":"genome","lane":null,"parallel_settlers":true,'
            '"per_civ":null,"revision":null,"source":"AdvancedAi::new",'
            '"strategy":"stock","strength_bound":null,"treatments":["a","b"]}\n'
            "[why] t1 Strategy/Strategy Grand strategy: expansion | ...\n")
        self.assertEqual(
            civ6_ladder.decider_genome(why),
            {"strategy": "stock", "source": "AdvancedAi::new", "lane": None,
             "civ": None, "strength_bound": None,
             # The played lists ride along; this old record carries only one.
             "treatments": ["a", "b"], "production_on": None,
             "ledger_withheld": None, "forced": None})
        # An empty list is a measured all-off production arm. An old record
        # without that list leaves the production flags unknown.
        for rows in ([], ["strategic-wonders"]):
            why.write_text(json.dumps({"kind": "genome", "production_on": rows}) + "\n")
            self.assertEqual(civ6_ladder.decider_genome(why)["production_on"], rows)
        resolved = self.runs / "why2.log"
        resolved.write_text(
            '{"civ":"Rome","kind":"genome","lane":null,"source":"data/league",'
            '"strategy":"g56-48","strength_bound":0.51}\n')
        self.assertEqual(civ6_ladder.decider_genome(resolved)["strategy"], "g56-48")
        self.assertIsNone(civ6_ladder.decider_genome(self.runs / "absent.log"))
        # A why.log without the record (an older decider) is not "stock".
        (self.runs / "why3.log").write_text("[why] t1 nothing\n")
        self.assertIsNone(civ6_ladder.decider_genome(self.runs / "why3.log"))

    def test_the_genome_played_and_the_name_asked_for_are_recorded_on_the_attempt(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("genomed",
                               genome={"strategy": "stock", "source": "AdvancedAi::new"},
                               strategy_requested="WildCard9")))
        row = self.state()["attempts"][0]
        self.assertEqual(row["genome"]["strategy"], "stock")
        self.assertEqual(row["strategy_requested"], "WildCard9")

    def test_the_revision_history_is_recorded_on_the_attempt(self):
        civ6_ladder.record_summary(write_run(
            self.runs, summary("tracked", decider_revisions=["aaa", "bbb"])))
        self.assertEqual(self.state()["attempts"][0]["revisions"],
                         ["aaa", "bbb"])

    def test_binary_provenance_is_recorded_on_the_attempt(self):
        binaries = [{"revision": "aaa", "binary_sha256": "digest-a"}]
        civ6_ladder.record_summary(write_run(
            self.runs, summary("binary-tracked", decider_binaries=binaries)))
        self.assertEqual(self.state()["attempts"][0]["decider_binaries"],
                         binaries)

    def heartbeat_problem(self, payload, minutes=10,
                          now=datetime(2026, 8, 17, 12, 0,
                                       tzinfo=timezone.utc)):
        beat = self.runs / "cache" / "heartbeat.json"
        beat.parent.mkdir(parents=True, exist_ok=True)
        if payload is not None:
            beat.write_text(json.dumps(payload))
        return civ6_ladder.runtime_heartbeat_problem(beat, minutes, now=now)

    def test_a_machine_without_the_runtime_cache_is_nobodys_problem(self):
        absent = self.runs / "never-existed" / "heartbeat.json"
        self.assertIsNone(
            civ6_ladder.runtime_heartbeat_problem(absent, 10))

    def test_a_cache_with_no_heartbeat_fails(self):
        problem = self.heartbeat_problem(None)
        self.assertIn("no heartbeat", problem)

    def test_a_fresh_clean_heartbeat_passes_and_a_stale_one_fails(self):
        fresh = {"utc": "2026-08-17T11:55:00Z", "last_error": ""}
        self.assertIsNone(self.heartbeat_problem(fresh))
        stale = {"utc": "2026-08-17T09:00:00Z", "last_error": ""}
        self.assertIn("old", self.heartbeat_problem(stale))

    def test_a_reported_refresh_error_fails_even_when_fresh(self):
        beat = {"utc": "2026-08-17T11:59:00Z",
                "last_error": "cargo build failed (101): expected `;`"}
        self.assertIn("cargo build failed", self.heartbeat_problem(beat))

    def test_a_disabled_refresh_stamp_never_ages_into_an_alarm(self):
        """The live loop runs `--github-refresh-seconds 0` and stamps the
        heartbeat as deliberately silent; before the stamp the check alarmed
        on the last enabled run's frozen file forever (from 2026-08-19), and
        an alarm that always fires catches nothing."""
        beat = {"utc": "2026-08-19T00:00:00Z", "refresh": "disabled",
                "last_error": ""}
        self.assertIsNone(self.heartbeat_problem(beat))

    def test_a_disabled_stamp_still_surfaces_a_recorded_error(self):
        beat = {"utc": "2026-08-19T00:00:00Z", "refresh": "disabled",
                "last_error": "cargo build failed (101): expected `;`"}
        self.assertIn("cargo build failed", self.heartbeat_problem(beat))


class TheHealthFloorStaysFalsifiable(LedgerCase):
    """A gap in measurement is not a gap in attempts.

    `--min-applied` reads only attempts that carry a rate, so an instrument
    that goes dark makes it silently unfalsifiable — while `--stale-hours`
    stays quiet, because attempts are still arriving. Measured on the live
    ledger 2026-08-18: attempts 266 to 306 — forty-one consecutive games, all
    played to the 250-turn clock, **including both Settler wins** — recorded no
    rate at all, and `check` was green the whole way. The bridge health of the
    project's only two external results is unknown as a result.
    """

    def _attempts(self, rates: list) -> None:
        for index, rate in enumerate(rates):
            kwargs = {}
            if rate is not None:
                kwargs = {"orders_seen": 1000,
                          "orders_applied": int(round(rate * 10))}
            civ6_ladder.record_summary(write_run(
                self.runs, summary(f"run-{index:03d}", **kwargs)))

    def test_a_single_unmeasured_run_is_still_not_a_problem(self):
        """The original reasoning holds for one: a run that died before its
        first turn has no rate and is the staleness check's business."""
        self._attempts([97.0, None])
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertEqual(
            civ6_ladder.check(self.runs, self.ledger, None, self.snapshot,
                              min_applied=95.0), 0)

    def test_a_run_of_unmeasured_attempts_is_reported(self):
        self._attempts([97.0] + [None] * 6)
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        out = io.StringIO()
        with redirect_stdout(out):
            code = civ6_ladder.check(self.runs, self.ledger, None, self.snapshot,
                                     min_applied=95.0)
        self.assertEqual(code, 1)
        self.assertIn("unmeasured on the last 6 attempt(s)", out.getvalue())

    def test_the_limit_is_configurable(self):
        self._attempts([97.0] + [None] * 6)
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(
                civ6_ladder.check(self.runs, self.ledger, None, self.snapshot,
                                  min_applied=95.0, unmeasured_limit=99), 0)

    def test_the_instrument_coming_back_clears_it(self):
        self._attempts([97.0] + [None] * 6 + [96.0])
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(
                civ6_ladder.check(self.runs, self.ledger, None, self.snapshot,
                                  min_applied=95.0), 0)

    def test_it_is_silent_without_the_floor_it_protects(self):
        """This exists to keep `--min-applied` honest. Asking for no floor is
        asking for no bridge-health opinion at all."""
        self._attempts([None] * 20)
        with redirect_stdout(io.StringIO()):
            civ6_ladder.publish(self.ledger, self.snapshot, self.markdown)
        self.assertEqual(
            civ6_ladder.check(self.runs, self.ledger, None, self.snapshot), 0)

    def test_old_rows_from_before_the_rate_existed_are_not_counted_forever(self):
        """Counted from the END, not totalled: the ledger legitimately holds
        hundreds of rows from before the rate was recorded at all."""
        self.assertEqual(civ6_ladder.trailing_unmeasured(
            [{"applied_pct": None}] * 300 + [{"applied_pct": 97.0}]), 0)
        self.assertEqual(civ6_ladder.trailing_unmeasured(
            [{"applied_pct": 97.0}] + [{"applied_pct": None}] * 3), 3)

    def test_a_killed_run_is_evidence_of_neither(self):
        """⚠⚠ Runs stopped by a signal carry no rate because they never reached
        the point where it is written. Parked cores are the dominant way a run
        ends, so counting them would raise "the instrument has gone dark" on a
        healthy instrument — and breaking on them would hide a real outage."""
        # A spell of killed runs after a healthy one raises nothing.
        self.assertEqual(civ6_ladder.trailing_unmeasured(
            [{"applied_pct": 97.0}] + [{"partial": True}] * 6), 0)
        # And they do not mask a genuine outage behind them.
        self.assertEqual(civ6_ladder.trailing_unmeasured(
            [{"applied_pct": 97.0}] + [{"applied_pct": None}] * 2
            + [{"partial": True}] * 4), 2)


class NativeAirSupplyIsRecorded(LedgerCase):
    def air_run(self, tag):
        path = write_run(self.runs, summary(tag))
        (path.parent / "events.jsonl").write_text(json.dumps({
            "kind": "state", "turn": 144, "units": [{"kind": "UNIT_JET_BOMBER"}],
            "cities": [], "strategic_resource_income": {"RESOURCE_ALUMINUM": 2}}) + "\n")
        return path

    def test_completed_game_automatically_keeps_supply_without_rewriting_summary(self):
        path = self.air_run("air-live")
        before = path.read_bytes()
        civ6_ladder.record_summary(path)
        air = self.state()["attempts"][0]["air_supply"]
        self.assertEqual(air["peak_bombers_observed"], 1)
        self.assertEqual(air["milestones"]["aluminum_positive_income"]["observed_turn"], 144)
        self.assertEqual(path.read_bytes(), before)

    def test_backfill_keeps_the_same_segment_scope(self):
        self.air_run("air-backfill")
        with redirect_stdout(io.StringIO()):
            civ6_ladder.sync(self.runs, self.ledger)
        self.assertEqual(self.state()["attempts"][0]["air_supply"]["scope"], "run_segment")

    def test_retained_measurement_survives_pruned_raw_evidence(self):
        expected = {"scope": "run_segment", "peak_bombers_observed": 3}
        path = write_run(self.runs, summary("air-archive", air_supply=expected))
        civ6_ladder.record_summary(path)
        self.assertEqual(self.state()["attempts"][0]["air_supply"], expected)


class TheBackfillRecoversBridgeHealth(LedgerCase):
    """The self-healing path could not heal the one number it was built for.

    `civ6_play.py` sums `events.jsonl` into the summary when a run ends, and
    `sync` exists precisely because that write is best-effort and may not
    happen. But `sync` recorded whatever the summary contained, so a run whose
    bookkeeping failed lost its bridge health permanently — while its own
    events file sat beside it on disk. Rows 266 to 306 of the live ledger, the
    same 41 summaries `heal_the_ladder` was written to rescue, carry no rate at
    all, and both Settler wins are among them.
    """

    def _run_missing_totals(self, tag: str, seen: int, applied: int):
        """A summary written without totals, beside events that hold them."""
        path = write_run(self.runs, summary(tag))
        (path.parent / "events.jsonl").write_text("\n".join(
            json.dumps({"kind": "turn", "ctx": "agent", "turn": turn,
                        "orders_seen": seen, "orders_applied": applied})
            for turn in (1,)))
        return path

    def test_sync_reads_the_events_the_summary_forgot(self):
        self._run_missing_totals("backfilled", 200, 194)
        with redirect_stdout(io.StringIO()):
            civ6_ladder.sync(self.runs, self.ledger)
        self.assertEqual(self.state()["attempts"][0]["applied_pct"], 97.0)

    def test_the_automatic_path_recovers_it_too(self):
        path = self._run_missing_totals("live-but-unwritten", 100, 88)
        civ6_ladder.record_summary(path)
        self.assertEqual(self.state()["attempts"][0]["applied_pct"], 88.0)

    def test_a_summary_that_already_measured_itself_is_not_second_guessed(self):
        """The summary is the run's own reading; this only fills an absence."""
        path = write_run(self.runs, summary(
            "measured", orders_seen=200, orders_applied=194))
        (path.parent / "events.jsonl").write_text(json.dumps(
            {"kind": "turn", "ctx": "agent", "turn": 1,
             "orders_seen": 10, "orders_applied": 1}))
        civ6_ladder.record_summary(path)
        self.assertEqual(self.state()["attempts"][0]["applied_pct"], 97.0)

    def test_no_events_file_still_records_the_attempt(self):
        """Recording is best-effort by design: a finished game must never be
        lost to a bookkeeping error, and that outranks the number."""
        civ6_ladder.record_summary(write_run(self.runs, summary("no-events")))
        self.assertIsNone(self.state()["attempts"][0]["applied_pct"])
        self.assertEqual(len(self.state()["attempts"]), 1)

    def test_an_unreadable_events_file_is_not_fatal(self):
        path = write_run(self.runs, summary("torn"))
        (path.parent / "events.jsonl").write_text('{"kind": "turn", "ctx": "ag')
        civ6_ladder.record_summary(path)
        self.assertIsNone(self.state()["attempts"][0]["applied_pct"])
        self.assertEqual(len(self.state()["attempts"]), 1)


# ---------------------------------------------------------------------------
# The ledger branch: append-only, idempotent, and never touching the
# management worktree's index or working tree.

import subprocess  # noqa: E402

#: A CI runner has no git identity; supplied through the environment so the
#: suite never writes to any repository's config.
PROBE = {
    "GIT_AUTHOR_NAME": "ledger probe",
    "GIT_AUTHOR_EMAIL": "probe@civvis.invalid",
    "GIT_COMMITTER_NAME": "ledger probe",
    "GIT_COMMITTER_EMAIL": "probe@civvis.invalid",
}


def _git(repo: Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True,
                          text=True, check=True,
                          env={**os.environ, **PROBE}).stdout.strip()


class PublishRunTests(unittest.TestCase):
    def setUp(self):
        self.tmp = TemporaryDirectory()
        root = Path(self.tmp.name)
        self.origin = root / "origin.git"
        subprocess.run(["git", "init", "-q", "--bare", str(self.origin)], check=True)
        self.work = root / "work"
        subprocess.run(["git", "init", "-q", str(self.work)], check=True)
        _git(self.work, "remote", "add", "origin", str(self.origin))
        # A management worktree has a checked-out tree and a clean index; both
        # must be exactly as they were after a publish.
        (self.work / "tracked.txt").write_text("tracked\n")
        _git(self.work, "add", "--", "tracked.txt")
        _git(self.work, "commit", "-q", "-m", "seed")
        self.runs = root / "runs"
        for tag, finished in (("civvis-1", "2026-08-20T10:00:00Z"),
                              ("civvis-2", "2026-08-21T10:00:00Z")):
            run = self.runs / tag
            run.mkdir(parents=True)
            (run / "summary.json").write_text(json.dumps(
                summary(tag, finished=finished)))
            (run / "events.jsonl").write_text(
                json.dumps({"kind": "turn", "turn": 1}) + "\n")

    def tearDown(self):
        self.tmp.cleanup()

    def publish(self, tag: str) -> str:
        return civ6_ladder.publish_run(tag, self.runs, repo=self.work, env=PROBE)

    def ledger_files(self) -> list[str]:
        return _git(self.origin, "ls-tree", "-r", "--name-only",
                    "refs/heads/ledger").splitlines()

    def t9_continuation(self, n=1, *, opening_fields=None):
        from civ6_conquest import write_recovery_chain
        from live_t9_status import PROFILE

        root = f"civvis-t9-20261203T0000{n:02}Z"
        segment = root + "-cont1"

        def seat(tag):
            return {**PROFILE, "kind": "seat", "ctx": "agent", "run": tag,
                    "leader": "LEADER_LAUTARO", "map_seed": -12, "game_seed": -13,
                    "victory_types": [{"index": 2, "type": "VICTORY_CONQUEST"}]}

        opening = {**seat(root), **(opening_fields or {})}
        root_path = write_run(self.runs, summary(root, reason="stalled", last_turn=97,
                                                  difficulty=PROFILE["difficulty"],
                                                  seat=opening, outcome=None))
        (root_path.parent / "events.jsonl").write_text(json.dumps(opening) + "\n")
        write_run(self.runs, summary(segment, difficulty=PROFILE["difficulty"],
                                     last_turn=237, seat=seat(segment), outcome={
                                         "kind": "victory", "ctx": "agent", "run": segment,
                                         "turn": 237, "turns_played": 140, "won": False,
                                         "victory": 2, "victory_type": "VICTORY_CONQUEST"}))
        write_recovery_chain(self.runs, root, [{"tag": segment, "from_turn": 97, "save": "AutoSave.Civ6Save"}])
        return root, segment

    def test_continuation_without_prior_opening_publish_bundles_the_native_proof(self):
        import live_t9_status

        root, segment = self.t9_continuation()
        self.assertEqual(self.publish(segment), "published")
        self.assertEqual(_git(self.origin, "rev-list", "--count", "refs/heads/ledger"), "1")
        self.assertIn(f"runs/{root}/events.jsonl.gz", self.ledger_files())
        self.assertIn(f"runs/{root}/summary.json", self.ledger_files())
        rows = {row["tag"]: row for row in self.results()}
        self.assertEqual(rows[segment]["players"], 2)
        self.assertNotIn(rows[root]["outcome"], live_t9_status.TERMINAL)
        audited = live_t9_status.audit(list(rows.values()), {"ref": "refs/heads/ledger"}, self.origin)
        self.assertEqual([r["tag"] for r in audited["verified"]], [segment])
        self.assertEqual(self.publish(root), "already")
        self.assertEqual(self.publish(segment), "already")

    def test_never_bundles_an_unattested_or_mismatched_opening(self):
        cases = {"seed": {"game_seed": -14}, "third major": {"players": 3},
                 "without chain": {}, "malformed chain": {}, "without root": {}}
        for n, (problem, fields) in enumerate(cases.items(), 1):
            with self.subTest(problem=problem):
                root, segment = self.t9_continuation(n, opening_fields=fields)
                chain = self.runs / segment / "recovery-chain.json"
                if problem == "without chain":
                    chain.unlink()
                elif problem == "malformed chain":
                    chain.write_text("[]")
                elif problem == "without root":
                    (self.runs / root / "summary.json").unlink()
                self.assertEqual(self.publish(segment), "published")
                self.assertNotIn(f"runs/{root}/summary.json", self.ledger_files())
                self.assertIn(f"runs/{segment}/summary.json", self.ledger_files())

    def test_unreadable_opening_archive_does_not_drop_the_terminal_segment(self):
        root, segment = self.t9_continuation()
        archive = civ6_ladder._archive_entries

        def fail_opening(path, data):
            if path.name == root:
                raise OSError("native opening read failed")
            return archive(path, data)

        errors = io.StringIO()
        with patch.object(civ6_ladder, "_archive_entries", side_effect=fail_opening), redirect_stderr(errors):
            self.assertEqual(self.publish(segment), "published")
        self.assertIn("native opening read failed", errors.getvalue())
        self.assertNotIn(f"runs/{root}/summary.json", self.ledger_files())
        self.assertIn(f"runs/{segment}/summary.json", self.ledger_files())

    def test_moved_tip_uses_the_opening_already_published_by_another_seat(self):
        root, segment = self.t9_continuation()
        self.assertEqual(self.publish(root), "published")
        named = f"refs/heads/ledger:runs/{root}/summary.json"
        original = _git(self.origin, "show", named)
        path = self.runs / root / "summary.json"
        path.write_text(json.dumps({**json.loads(path.read_text()), "reason": "different local archive"}))
        real_tip = civ6_ladder.ledger_tip
        fresh = real_tip(self.work, env=PROBE)
        with patch.object(civ6_ladder, "ledger_tip", side_effect=[None, fresh]) as tips:
            self.assertEqual(self.publish(segment), "published")
        self.assertEqual(tips.call_count, 2)
        self.assertEqual(_git(self.origin, "show", named), original)
        self.assertEqual(_git(self.origin, "rev-list", "--count", "refs/heads/ledger"), "2")

    def test_published_recovery_result_retains_ancestry_without_rewriting_local_summary(self):
        recovered_events(self.runs, "original", "civvis-1")
        path = self.runs / "civvis-1" / "summary.json"
        before = path.read_bytes()
        self.assertEqual(self.publish("civvis-1"), "published")
        remote = json.loads(_git(self.origin, "show", "refs/heads/ledger:runs/civvis-1/summary.json"))
        self.assertTrue(remote["game_conquest"]["available"])
        self.assertEqual(remote["game_conquest"]["foreign_major_cities_held_final"], 1)
        self.assertEqual(remote["recovery_chain"]["segments"], ["original", "civvis-1"])
        self.assertEqual(path.read_bytes(), before)
        # A pulled/pruned archive can preserve the already measured scopes.
        archived = civ6_ladder.with_conquest(remote, self.runs / "pruned" / "summary.json")
        self.assertEqual(archived["game_conquest"], remote["game_conquest"])

    def test_published_supply_is_kept_without_rewriting_raw_summary(self):
        run = self.runs / "civvis-1"
        (run / "events.jsonl").write_text(json.dumps({
            "kind": "state", "turn": 150, "units": [{"kind": "UNIT_JET_BOMBER"}], "cities": []}) + "\n")
        before = (run / "summary.json").read_bytes()
        self.assertEqual(self.publish("civvis-1"), "published")
        remote = json.loads(_git(self.origin, "show", "refs/heads/ledger:runs/civvis-1/summary.json"))
        self.assertEqual(remote["air_supply"]["peak_bombers_observed"], 1)
        self.assertEqual((run / "summary.json").read_bytes(), before)
        self.assertEqual(civ6_ladder.with_air_supply(remote, self.runs / "pruned" / "summary.json")["air_supply"],
                         remote["air_supply"])

    def test_append_only_and_idempotent(self):
        self.assertEqual(self.publish("civvis-1"), "published")
        first = _git(self.origin, "rev-parse", "refs/heads/ledger")
        self.assertEqual(self.ledger_files(),
                         ["results.jsonl",
                          "runs/civvis-1/events.jsonl.gz", "runs/civvis-1/summary.json"])
        # Orphan: the ledger's root shares nothing with the code history.
        self.assertEqual(_git(self.origin, "rev-list", "--count", first), "1")

        self.assertEqual(self.publish("civvis-1"), "already")
        self.assertEqual(_git(self.origin, "rev-parse", "refs/heads/ledger"), first)

        self.assertEqual(self.publish("civvis-2"), "published")
        second = _git(self.origin, "rev-parse", "refs/heads/ledger")
        self.assertEqual(_git(self.origin, "rev-parse", f"{second}^"), first)
        self.assertEqual(_git(self.origin, "rev-list", "--count", second), "2")
        self.assertEqual(len(self.ledger_files()), 5)
        # The payload is what the run wrote, gzipped.
        import gzip
        raw = subprocess.run(
            ["git", "-C", str(self.origin), "show",
             f"{second}:runs/civvis-2/events.jsonl.gz"],
            capture_output=True, check=True).stdout
        self.assertEqual(json.loads(gzip.decompress(raw))["turn"], 1)

    def test_management_worktree_is_untouched(self):
        before = _git(self.work, "status", "--porcelain")
        head = _git(self.work, "rev-parse", "HEAD")
        self.publish("civvis-1")
        self.assertEqual(_git(self.work, "status", "--porcelain"), before)
        self.assertEqual(_git(self.work, "rev-parse", "HEAD"), head)
        self.assertFalse((self.work / "runs").exists())
        self.assertEqual(_git(self.work, "ls-files"), "tracked.txt")
        self.assertFalse(list(self.runs.glob("*/.ledger-index-*")))

    def test_a_tip_that_moved_is_appended_to_not_forced(self):
        # Another seat publishes between this seat's fetch and push; the push
        # is refused as a non-fast-forward and the commit is rebuilt on the
        # new tip, so nothing that was on the branch is ever lost.
        self.publish("civvis-1")
        other = Path(self.tmp.name) / "other"
        subprocess.run(["git", "init", "-q", str(other)], check=True)
        _git(other, "remote", "add", "origin", str(self.origin))
        stale_tip = civ6_ladder.ledger_tip(self.work, env=PROBE)
        self.assertEqual(civ6_ladder.publish_run(
            "civvis-2", self.runs, repo=other, env=PROBE), "published")
        # Pin the local tracking ref to the stale tip and publish a third run
        # through a `ledger_tip` that answers stale first, fresh second.
        calls = []
        real = civ6_ladder.ledger_tip

        def stale_once(repo, remote="origin", branch="ledger", env=None):
            calls.append(1)
            return stale_tip if len(calls) == 1 else real(repo, remote, branch, env=env)
        run = self.runs / "civvis-3"
        run.mkdir()
        (run / "summary.json").write_text(json.dumps(summary("civvis-3")))
        (run / "events.jsonl").write_text(json.dumps({"kind": "turn"}) + "\n")
        civ6_ladder.ledger_tip = stale_once
        try:
            self.assertEqual(self.publish("civvis-3"), "published")
        finally:
            civ6_ladder.ledger_tip = real
        self.assertEqual(len(calls), 2)
        self.assertEqual(_git(self.origin, "rev-list", "--count", "refs/heads/ledger"), "3")
        self.assertEqual(len(self.ledger_files()), 7)
        # The run rebuilt on the moved tip kept the other seat's result line.
        self.assertEqual(sorted(row["tag"] for row in self.results()),
                         ["civvis-1", "civvis-2", "civvis-3"])

    def test_a_run_without_events_publishes_its_summary(self):
        (self.runs / "civvis-1" / "events.jsonl").unlink()
        self.assertEqual(self.publish("civvis-1"), "published")
        self.assertEqual(self.ledger_files(),
                         ["results.jsonl", "runs/civvis-1/summary.json"])

    # The results file: one line per recorded run, kept by the publish itself.

    def results(self) -> list[dict]:
        text = _git(self.origin, "show", "refs/heads/ledger:results.jsonl")
        return [json.loads(line) for line in text.splitlines()]

    def add_run(self, tag: str, **fields) -> None:
        write_run(self.runs, summary(tag, **fields))

    def test_a_published_run_adds_its_line_to_the_results_file(self):
        self.add_run("civvis-3", won=True, difficulty="DIFFICULTY_DEITY",
                     finished="2026-08-22T10:00:00Z", victory_target="culture",
                     rival_best=150, game_id="civvis-3",
                     seat={"civ": "CIVILIZATION_GREECE", "leader": "LEADER_PERICLES",
                           "players": 6, "map": "Continents.lua",
                           "victory_types": [{"index": 3, "type": "VICTORY_CULTURE"}]})
        self.publish("civvis-1")
        self.assertEqual([row["tag"] for row in self.results()], ["civvis-1"])
        self.publish("civvis-3")
        self.publish("civvis-2")
        # Oldest first whatever order they were published in, and each line
        # arrived in the commit that published its run.
        rows = self.results()
        self.assertEqual([row["tag"] for row in rows], ["civvis-1", "civvis-2", "civvis-3"])
        self.assertEqual(_git(self.origin, "rev-list", "--count", "refs/heads/ledger"), "3")
        self.assertEqual(rows[2], {
            "tag": "civvis-3", "game": "civvis-3", "utc": "2026-08-22T10:00:00Z",
            "civ": "CIVILIZATION_GREECE", "leader": "LEADER_PERICLES",
            "difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua",
            "target": "culture", "outcome": "win", "reason": "stopped",
            "victory": "VICTORY_CULTURE", "turns": 100, "score": 200, "rival_best": 150})
        self.assertEqual((rows[0]["outcome"], rows[0]["civ"]), ("unfinished", None))

    def test_publish_keeps_a_resumed_three_major_t9_out_of_the_duel_cohort(self):
        root = "civvis-t9-20261203T214704Z"
        child = root + "-cont1"
        seat = {"leader": "LEADER_MATTHIAS_CORVINUS", "map": "Pangaea.lua"}
        self.add_run(child, won=True, difficulty="DIFFICULTY_DEITY", seat={**seat, "players": 2})
        self.assertEqual(self.publish(child), "published")
        self.assertIsNone(self.results()[0]["players"])
        self.add_run(root, difficulty="DIFFICULTY_DEITY", seat={**seat, "players": 3})
        self.assertEqual(self.publish(root), "published")
        resumed = next(row for row in self.results() if row["tag"] == child)
        self.assertEqual((resumed["game"], resumed["players"], resumed["alive_players"]), (root, 3, 2))
        raw = json.loads(_git(self.origin, "show", f"refs/heads/ledger:runs/{child}/summary.json"))
        self.assertEqual(raw["seat"]["players"], 2)

    def test_backfill_repairs_a_continuation_already_published_as_a_two_major_game(self):
        root = "civvis-t9-20261203T214704Z"
        child = root + "-cont1"
        seat = {"leader": "LEADER_MATTHIAS_CORVINUS", "map": "Pangaea.lua"}
        self.add_run(root, difficulty="DIFFICULTY_DEITY", seat={**seat, "players": 3})
        self.add_run(child, won=True, difficulty="DIFFICULTY_DEITY", seat={**seat, "players": 2})
        with patch.object(civ6_ladder, "preserve_t9_player_counts", lambda rows: None):
            self.publish(root)
            self.publish(child)
        self.assertEqual(next(row for row in self.results() if row["tag"] == child)["players"], 2)
        empty = self.runs / "empty_ledger.json"
        empty.write_text('{"attempts": []}', encoding="utf-8")
        self.assertEqual(civ6_ladder.publish_results(empty, repo=self.work, env=PROBE), "published")
        resumed = next(row for row in self.results() if row["tag"] == child)
        self.assertEqual((resumed["players"], resumed["alive_players"]), (3, 2))
        self.assertEqual(civ6_ladder.publish_results(empty, repo=self.work, env=PROBE), "already")

    def test_a_run_published_without_a_line_gets_it_at_the_next_publish(self):
        # A seat on an older checkout publishes the run and writes no line.
        self.add_run("civvis-3", won=True, finished="2026-08-22T10:00:00Z",
                     seat={"civ": "CIVILIZATION_ROME"})
        self.publish("civvis-1")
        tip = _git(self.origin, "rev-parse", "refs/heads/ledger")
        with TemporaryDirectory() as scratch:
            older = civ6_ladder._ledger_commit(
                self.work, tip,
                [("runs/civvis-3/summary.json", (self.runs / "civvis-3" / "summary.json").read_bytes())],
                "ledger: civvis-3", Path(scratch), PROBE)
        _git(self.work, "push", "-q", "origin", f"{older}:refs/heads/ledger")
        self.assertEqual([row["tag"] for row in self.results()], ["civvis-1"])
        self.assertEqual(self.publish("civvis-3"), "already")
        # The next run to finish brings the file back in step with the branch.
        self.publish("civvis-2")
        rows = {row["tag"]: row for row in self.results()}
        self.assertEqual(sorted(rows), ["civvis-1", "civvis-2", "civvis-3"])
        self.assertEqual((rows["civvis-3"]["outcome"], rows["civvis-3"]["civ"]),
                         ("win", "CIVILIZATION_ROME"))

    def test_a_diagnostic_run_is_published_without_a_result_line(self):
        # `apply` keeps a saved-board experiment off the ledger; its ending is
        # not a game of the record here either.
        (self.runs / "civvis-1" / "native-diagnostic.json").write_text(
            json.dumps({"label": "save170"}))
        self.assertEqual(self.publish("civvis-1"), "published")
        self.assertEqual(self.ledger_files(),
                         ["runs/civvis-1/events.jsonl.gz", "runs/civvis-1/summary.json"])
        self.publish("civvis-2")
        self.assertEqual([row["tag"] for row in self.results()], ["civvis-2"])

    def test_an_unreadable_results_file_never_costs_a_run_its_publish(self):
        self.publish("civvis-1")
        tip = _git(self.origin, "rev-parse", "refs/heads/ledger")
        with TemporaryDirectory() as scratch:
            broken = civ6_ladder._ledger_commit(
                self.work, tip, [("results.jsonl", b"not a row\n")], "break",
                Path(scratch), PROBE)
        _git(self.work, "push", "-q", "origin", f"{broken}:refs/heads/ledger")
        errors = io.StringIO()
        with redirect_stderr(errors):
            self.assertEqual(self.publish("civvis-2"), "published")
        self.assertIn("runs/civvis-2/summary.json", self.ledger_files())
        # Said, and left exactly as it was found rather than rewritten from
        # the half that parsed.
        self.assertIn("results line for civvis-2 not written", errors.getvalue())
        self.assertIn("publish-results", errors.getvalue())
        self.assertEqual(_git(self.origin, "show", "refs/heads/ledger:results.jsonl"),
                         "not a row")

    def test_publish_results_is_the_union_of_every_record(self):
        # Three records, none complete: a run only this machine's ledger
        # holds, a run only the branch holds (another seat's), and one in
        # both whose ledger entry predates the seat its summary carries.
        self.add_run("civvis-3", won=True, finished="2026-08-22T10:00:00Z",
                     seat={"civ": "CIVILIZATION_ROME", "leader": "LEADER_TRAJAN"})
        self.publish("civvis-3")
        self.publish("civvis-2")
        ledger = self.runs / "ladder.json"
        seatless = civ6_ladder.entry_from(summary(
            "civvis-3", won=True, finished="2026-08-22T10:00:00Z"))
        local_only = civ6_ladder.entry_from(summary(
            "civvis-0", finished="2026-08-19T10:00:00Z", reason="abandoned",
            seat={"civ": "CIVILIZATION_KOREA"}))
        ledger.write_text(json.dumps({"attempts": [seatless, local_only], "wins": {}}))
        # Start from a branch with no results file, as the first backfill does.
        tip = _git(self.origin, "rev-parse", "refs/heads/ledger")
        index_env = {**os.environ, **PROBE, "GIT_INDEX_FILE": str(self.runs / "idx")}
        subprocess.run(["git", "-C", str(self.work), "read-tree", tip], check=True, env=index_env)
        subprocess.run(["git", "-C", str(self.work), "rm", "-q", "--cached", "results.jsonl"],
                       check=True, env=index_env)
        tree = subprocess.run(["git", "-C", str(self.work), "write-tree"], check=True,
                              env=index_env, capture_output=True, text=True).stdout.strip()
        bare = _git(self.work, "commit-tree", tree, "-p", tip, "-m", "before the file")
        _git(self.work, "push", "-q", "origin", f"{bare}:refs/heads/ledger")
        self.assertNotIn("results.jsonl", self.ledger_files())

        def rebuild() -> str:
            return civ6_ladder.publish_results(ledger, repo=self.work, env=PROBE)
        self.assertEqual(rebuild(), "published")
        rows = {row["tag"]: row for row in self.results()}
        self.assertEqual(sorted(rows), ["civvis-0", "civvis-2", "civvis-3"])
        self.assertEqual((rows["civvis-0"]["outcome"], rows["civvis-0"]["civ"]),
                         ("abandoned", "CIVILIZATION_KOREA"))
        self.assertEqual((rows["civvis-3"]["outcome"], rows["civvis-3"]["civ"]),
                         ("win", "CIVILIZATION_ROME"))
        # A fast-forward like any other publish, and nothing else moved.
        after = _git(self.origin, "rev-parse", "refs/heads/ledger")
        self.assertEqual(_git(self.origin, "rev-parse", f"{after}^"), bare)
        self.assertEqual(_git(self.origin, "diff", "--name-only", bare, after), "results.jsonl")
        self.assertEqual(rebuild(), "already")
        self.assertEqual(_git(self.origin, "rev-parse", "refs/heads/ledger"), after)
        # A line the branch holds and no other record does is kept.
        ledger.write_text(json.dumps({"attempts": [], "wins": {}}))
        self.assertEqual(rebuild(), "already")
        self.assertIn("civvis-0", _git(self.origin, "show", "refs/heads/ledger:results.jsonl"))

    def test_publish_results_cli(self):
        self.publish("civvis-1")
        # The live ledger sits beside the runs; without one the command would
        # seed itself from the repository's committed snapshot.
        (self.runs / "ladder.json").write_text(json.dumps({"attempts": [], "wins": {}}))
        real_repo, real_env = civ6_ladder.REPO, dict(os.environ)
        civ6_ladder.REPO = self.work
        os.environ.update(PROBE)
        buffer = io.StringIO()
        try:
            with redirect_stdout(buffer):
                code = civ6_ladder.main(["--runs", str(self.runs), "publish-results"])
        finally:
            civ6_ladder.REPO = real_repo
            os.environ.clear()
            os.environ.update(real_env)
        self.assertEqual((code, buffer.getvalue().split()), (0, ["already"]))

    def test_cli(self):
        real_repo, real_env = civ6_ladder.REPO, dict(os.environ)
        civ6_ladder.REPO = self.work
        os.environ.update(PROBE)
        buffer = io.StringIO()
        try:
            with redirect_stdout(buffer):
                code = civ6_ladder.main(["--runs", str(self.runs),
                                         "publish-run", "civvis-1"])
                code2 = civ6_ladder.main(["--runs", str(self.runs),
                                          "publish-run", "civvis-1"])
        finally:
            civ6_ladder.REPO = real_repo
            os.environ.clear()
            os.environ.update(real_env)
        self.assertEqual((code, code2), (0, 0))
        self.assertEqual(buffer.getvalue().split(), ["published", "already"])


class CatchUpPublishTests(unittest.TestCase):
    """A publish also writes the earlier runs a failed publish left behind."""

    # The same origin, clone and two runs, without rerunning those tests.
    setUp = PublishRunTests.setUp
    tearDown = PublishRunTests.tearDown
    publish = PublishRunTests.publish
    ledger_files = PublishRunTests.ledger_files

    def failed(self, tag: str) -> None:
        (self.runs / tag / civ6_ladder.LEDGER_PUBLISH_LOG).write_text(
            "RuntimeError: another ledger fetch is in flight\n")

    def pending(self, **kwargs):
        return civ6_ladder.publish_pending(self.runs, repo=self.work, env=PROBE, **kwargs)

    def log(self, tag: str) -> str:
        return (self.runs / tag / civ6_ladder.LEDGER_PUBLISH_LOG).read_text()

    def test_the_runs_a_failed_publish_left_behind_are_written_oldest_first(self):
        self.failed("civvis-2")
        self.failed("civvis-1")
        self.assertEqual(self.pending(), [("civvis-1", "published"), ("civvis-2", "published")])
        files = self.ledger_files()
        for tag in ("civvis-1", "civvis-2"):
            self.assertIn(f"runs/{tag}/summary.json", files)
            self.assertIn(f"runs/{tag}/events.jsonl.gz", files)
            self.assertIn("published (caught up by a later publish)", self.log(tag))
        rows = _git(self.origin, "show", "refs/heads/ledger:results.jsonl")
        self.assertIn('"civvis-1"', rows)
        self.assertIn('"civvis-2"', rows)
        # Nothing left: a second pass publishes nothing.
        self.assertEqual(self.pending(), [])

    def test_a_run_no_publish_was_started_for_stays_here(self):
        self.failed("civvis-1")
        self.assertEqual(self.pending(), [("civvis-1", "published")])
        self.assertNotIn("runs/civvis-2/summary.json", self.ledger_files())
        self.assertFalse((self.runs / "civvis-2" / civ6_ladder.LEDGER_PUBLISH_LOG).exists())

    def test_a_run_already_on_the_branch_is_not_pending(self):
        self.assertEqual(self.publish("civvis-1"), "published")
        self.failed("civvis-1")
        self.failed("civvis-2")
        tip = _git(self.work, "rev-parse", "refs/remotes/origin/ledger")
        self.assertEqual(civ6_ladder.pending_runs(self.runs, self.work, tip, env=PROBE),
                         ["civvis-2"])
        self.assertEqual(civ6_ladder.pending_runs(self.runs, self.work, None, env=PROBE),
                         ["civvis-1", "civvis-2"])

    def test_the_catch_up_is_bounded(self):
        self.failed("civvis-1")
        self.failed("civvis-2")
        self.assertEqual(self.pending(limit=1), [("civvis-1", "published")])
        self.assertNotIn("runs/civvis-2/summary.json", self.ledger_files())
        self.assertEqual(self.pending(limit=0), [])

    def test_the_first_failure_stops_the_rest(self):
        self.failed("civvis-1")
        self.failed("civvis-2")
        calls = []

        def refused(tag, *args, **kwargs):
            calls.append(tag)
            raise RuntimeError("another ledger fetch is in flight")

        with patch.object(civ6_ladder, "publish_run", refused):
            done = self.pending()
        self.assertEqual(calls, ["civvis-1"])
        self.assertEqual(done, [("civvis-1", "failed: another ledger fetch is in flight")])
        self.assertIn("catch-up publish failed", self.log("civvis-1"))
        self.assertNotIn("catch-up", self.log("civvis-2"))

    def test_publish_run_catches_up_after_its_own_run(self):
        calls = []

        def own(tag, runs, **kwargs):
            calls.append(("run", tag))
            return "published"

        def catch_up(runs, **kwargs):
            calls.append(("pending", kwargs["limit"]))
            return [("civvis-1", "published")]

        out = io.StringIO()
        with patch.object(civ6_ladder, "publish_run", own), \
                patch.object(civ6_ladder, "publish_pending", catch_up), \
                redirect_stdout(out):
            self.assertEqual(civ6_ladder.main(
                ["--runs", str(self.runs), "publish-run", "civvis-2"]), 0)
            self.assertEqual(civ6_ladder.main(
                ["--runs", str(self.runs), "publish-run", "civvis-2", "--catch-up", "0"]), 0)
        self.assertEqual(calls, [("run", "civvis-2"),
                                 ("pending", civ6_ladder.LEDGER_CATCH_UP_LIMIT),
                                 ("run", "civvis-2")])
        self.assertIn("caught up civvis-1: published", out.getvalue())

    def test_a_failed_own_publish_does_not_catch_up(self):
        calls = []

        def own(tag, runs, **kwargs):
            raise RuntimeError("no network")

        with patch.object(civ6_ladder, "publish_run", own), \
                patch.object(civ6_ladder, "publish_pending",
                             lambda *a, **k: calls.append(k) or []):
            with self.assertRaises(RuntimeError):
                civ6_ladder.main(["--runs", str(self.runs), "publish-run", "civvis-2"])
        self.assertEqual(calls, [])

    def test_publish_pending_says_whether_the_backlog_drained(self):
        out = io.StringIO()
        with patch.object(civ6_ladder, "publish_pending",
                          lambda *a, **k: [("civvis-1", "published")]), redirect_stdout(out):
            self.assertEqual(civ6_ladder.main(["--runs", str(self.runs), "publish-pending"]), 0)
        with patch.object(civ6_ladder, "publish_pending",
                          lambda *a, **k: [("civvis-1", "failed: no network")]), redirect_stdout(out):
            self.assertEqual(civ6_ladder.main(["--runs", str(self.runs), "publish-pending"]), 1)
        self.assertIn("civvis-1: published", out.getvalue())

    def test_publish_pending_skips_network_when_nothing_is_pending(self):
        # Neither run has a publish log yet: zero network calls.
        with patch.object(civ6_ladder, "ledger_tip",
                          side_effect=AssertionError("must not hit network")):
            self.assertEqual(self.pending(), [])
        # Publish both runs so they exist in local refs/remotes/origin/ledger.
        self.failed("civvis-1")
        self.failed("civvis-2")
        self.assertEqual(self.pending(),
                         [("civvis-1", "published"), ("civvis-2", "published")])
        # Everything logged is now in the local tracking ref: zero network calls.
        with patch.object(civ6_ladder, "ledger_tip",
                          side_effect=AssertionError("must not hit network")):
            self.assertEqual(self.pending(), [])
            self.assertEqual(
                civ6_ladder.local_pending_runs(self.runs, repo=self.work, env=PROBE),
                [],
            )

    def test_publish_all_pending_drains_control_and_t13_and_skips_hotseat(self):
        base = self.runs.parent
        # Move runs under a common base with control/, t13/, and hotseat/.
        control = base / "lanes" / "control"
        t13 = base / "lanes" / "t13"
        hotseat = base / "lanes" / "hotseat"
        for lane in (control, t13, hotseat):
            lane.mkdir(parents=True)
        shutil.copytree(self.runs / "civvis-1", control / "civvis-1")
        shutil.copytree(self.runs / "civvis-2", t13 / "civvis-t13-2")
        shutil.copytree(self.runs / "civvis-2", hotseat / "civvis-hot-1")
        (control / "civvis-1" / civ6_ladder.LEDGER_PUBLISH_LOG).write_text("failed\n")
        (t13 / "civvis-t13-2" / civ6_ladder.LEDGER_PUBLISH_LOG).write_text("failed\n")
        # Hotseat has no publish log so it is ignored.
        self.assertEqual(civ6_ladder.pending_run_dirs(base / "lanes"), [control, t13])
        self.assertEqual(
            civ6_ladder.publish_all_pending(base / "lanes", repo=self.work, env=PROBE),
            [("civvis-1", "published"), ("civvis-t13-2", "published")],
        )
        files = self.ledger_files()
        self.assertIn("runs/civvis-1/summary.json", files)
        self.assertIn("runs/civvis-t13-2/summary.json", files)
        self.assertNotIn("runs/civvis-hot-1/summary.json", files)
        # CLI `pending --all-lanes` reports nothing once drained.
        real_repo = civ6_ladder.REPO
        out = io.StringIO()
        civ6_ladder.REPO = self.work
        try:
            with redirect_stdout(out):
                code = civ6_ladder.main(["pending", "--all-lanes",
                                         "--runs-base", str(base / "lanes")])
        finally:
            civ6_ladder.REPO = real_repo
        self.assertEqual(code, 0)
        self.assertEqual(out.getvalue().strip(), "")


class BoundedLedgerFetchTests(unittest.TestCase):
    """A stalled ledger fetch ends: its whole process group is killed."""

    def test_lock_uses_a_query_only_probe_on_windows(self):
        import civ6_env
        with TemporaryDirectory() as tmp:
            with patch.object(civ6_ladder, "_git_dir_path", return_value=Path(tmp)):
                lock = civ6_ladder._ledger_fetch_lock(Path(tmp), None)
            lock.path.mkdir()
            (lock.path / "pid").write_text("4760\n")
            with patch.object(civ6_env, "on_windows", return_value=True), \
                    patch.object(civ6_env, "_windows_pid_alive", side_effect=[True, False]) as probe, \
                    patch.object(os, "kill", side_effect=AssertionError("unsafe Windows signal")):
                with self.assertRaisesRegex(RuntimeError, "in flight"):
                    with lock:
                        self.fail("took a live lock")
                with lock:
                    self.assertEqual(int((lock.path / "pid").read_text()), os.getpid())
                self.assertEqual(probe.call_args_list, [call(4760), call(4760)])
            self.assertFalse(lock.path.exists())

    def test_a_timeout_kills_the_grandchild_too(self):
        import civ6_env
        # A second Python process stands in for git-remote-https on all hosts.
        with TemporaryDirectory() as tmp:
            pidfile = Path(tmp) / "grandchild.pid"
            script = ("import pathlib, subprocess, sys; "
                      "p = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)']); "
                      "pathlib.Path(sys.argv[1]).write_text(str(p.pid)); p.wait()")
            started = time.monotonic()
            with self.assertRaisesRegex(RuntimeError, "process group was killed"):
                civ6_ladder._run_bounded([sys.executable, "-c", script, str(pidfile)],
                                         env=dict(os.environ), stdin=None,
                                         timeout=3 if os.name == "nt" else 0.5)
            self.assertLess(time.monotonic() - started, 10)
            grandchild = int(pidfile.read_text())
            for _ in range(40):
                if not civ6_env.pid_alive(grandchild):
                    break
                time.sleep(0.05)
            else:
                self.fail(f"the backgrounded child {grandchild} outlived the timeout")

    def test_without_a_timeout_git_runs_as_before(self):
        with TemporaryDirectory() as tmp:
            subprocess.run(["git", "init", "-q", tmp], check=True)
            self.assertEqual(civ6_ladder._git(Path(tmp), "rev-parse", "--is-inside-work-tree"),
                             "true")
            with self.assertRaisesRegex(RuntimeError, "failed"):
                civ6_ladder._git(Path(tmp), "rev-parse", "--verify", "no-such-ref")
            self.assertEqual(civ6_ladder._git(Path(tmp), "hash-object", "--stdin",
                                              stdin=b"x\n"),
                             "587be6b4c3f93f93c489c0111bba5596147a26cb")

    def test_the_ledger_fetch_is_bounded_and_aborts_a_stalled_transfer(self):
        seen = []
        real = civ6_ladder._run_bounded

        def recording(argv, **kwargs):
            seen.append((argv, kwargs["timeout"]))
            return real(argv, **kwargs)

        with TemporaryDirectory() as tmp:
            origin, work = Path(tmp) / "origin.git", Path(tmp) / "work"
            subprocess.run(["git", "init", "-q", "--bare", str(origin)], check=True)
            subprocess.run(["git", "init", "-q", str(work)], check=True)
            _git(work, "remote", "add", "origin", str(origin))
            _git(work, "commit", "-q", "--allow-empty", "-m", "seed")
            _git(work, "push", "-q", "origin", "HEAD:refs/heads/ledger")
            # The push wrote the tracking ref; a host's clone that has never
            # fetched the branch has none.
            _git(work, "update-ref", "-d", "refs/remotes/origin/ledger")
            with patch.object(civ6_ladder, "_run_bounded", recording):
                tip = civ6_ladder.ledger_tip(work, env=PROBE)
                again = civ6_ladder.ledger_tip(work, env=PROBE)
            # Neither call left its lock behind.
            self.assertFalse((work / ".git" / civ6_ladder.LEDGER_FETCH_LOCK).exists())
        self.assertEqual(len(tip), 40)
        self.assertEqual(again, tip)
        network = [(argv, timeout) for argv, timeout in seen
                   if "fetch" in argv or "ls-remote" in argv]
        self.assertEqual(len(network), 4, seen)
        for argv, timeout in network:
            self.assertIn("http.lowSpeedLimit=1000", argv)
            self.assertIn("http.lowSpeedTime=60", argv)
        # The listing is always the short bound. The clone held no ledger ref,
        # so its first fetch is the whole branch and gets the long one; the
        # second only adds what is new.
        self.assertEqual([timeout for argv, timeout in network if "ls-remote" in argv],
                         [civ6_ladder.LEDGER_FETCH_TIMEOUT_S] * 2)
        self.assertEqual([timeout for argv, timeout in network if "fetch" in argv],
                         [civ6_ladder.LEDGER_FIRST_FETCH_TIMEOUT_S,
                          civ6_ladder.LEDGER_FETCH_TIMEOUT_S])
        self.assertGreater(civ6_ladder.LEDGER_FIRST_FETCH_TIMEOUT_S,
                           civ6_ladder.LEDGER_FETCH_TIMEOUT_S)
        local = [timeout for argv, timeout in seen if argv not in [a for a, _ in network]]
        self.assertTrue(all(timeout is None for timeout in local), seen)

    def _ledger_pair(self, tmp: str) -> tuple[Path, Path]:
        origin, work = Path(tmp) / "origin.git", Path(tmp) / "work"
        subprocess.run(["git", "init", "-q", "--bare", str(origin)], check=True)
        subprocess.run(["git", "init", "-q", str(work)], check=True)
        _git(work, "remote", "add", "origin", str(origin))
        _git(work, "commit", "-q", "--allow-empty", "-m", "seed")
        _git(work, "push", "-q", "origin", "HEAD:refs/heads/ledger")
        return origin, work

    def test_a_fetch_in_flight_holds_the_next_one_off_and_a_dead_one_does_not(self):
        with TemporaryDirectory() as tmp:
            _, work = self._ledger_pair(tmp)
            lock = work / ".git" / civ6_ladder.LEDGER_FETCH_LOCK
            sleeper = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
            try:
                lock.mkdir()
                (lock / "pid").write_text(f"{sleeper.pid}\n")
                fetched = []
                real = civ6_ladder._run_bounded

                def recording(argv, **kwargs):
                    if "fetch" in argv:
                        fetched.append(argv)
                    return real(argv, **kwargs)

                with patch.object(civ6_ladder, "_run_bounded", recording):
                    with self.assertRaisesRegex(RuntimeError, "in flight"):
                        civ6_ladder.ledger_tip(work, env=PROBE)
                self.assertEqual(fetched, [])
                # The live holder's lock is not ours to remove.
                self.assertEqual((lock / "pid").read_text().strip(), str(sleeper.pid))
            finally:
                sleeper.kill()
                sleeper.wait()
            # Its holder is gone now: the next publish takes the lock over.
            self.assertEqual(len(civ6_ladder.ledger_tip(work, env=PROBE)), 40)
            self.assertFalse(lock.exists())

    def test_a_failed_fetch_removes_the_closed_temporary_packs_it_left(self):
        with TemporaryDirectory() as tmp:
            _, work = self._ledger_pair(tmp)
            pack = work / ".git" / "objects" / "pack"
            pack.mkdir(parents=True, exist_ok=True)
            (pack / "tmp_pack_before").write_bytes(b"older")
            real = civ6_ladder._run_bounded

            def killed(argv, **kwargs):
                if "fetch" in argv:
                    (pack / "tmp_pack_killed").write_bytes(b"partial")
                    (pack / "tmp_idx_killed").write_bytes(b"partial")
                    (pack / "tmp_pack_elsewhere").write_bytes(b"another transfer")
                    raise RuntimeError("fetch did not finish in 600s; its process group was killed")
                return real(argv, **kwargs)

            still_open = lambda path: path.name == "tmp_pack_elsewhere"
            with patch.object(civ6_ladder, "_run_bounded", killed), \
                    patch.object(civ6_ladder, "_file_is_open", still_open):
                with self.assertRaisesRegex(RuntimeError, "process group was killed"):
                    civ6_ladder.ledger_tip(work, env=PROBE)
            left = sorted(entry.name for entry in pack.iterdir())
            # What was there before and what another transfer holds open stay;
            # what the killed fetch wrote is gone, and so is its lock.
            self.assertEqual(left, ["tmp_pack_before", "tmp_pack_elsewhere"])
            self.assertFalse((work / ".git" / civ6_ladder.LEDGER_FETCH_LOCK).exists())

    def test_an_unknown_open_state_keeps_the_file(self):
        with TemporaryDirectory() as tmp:
            pack = Path(tmp)
            (pack / "tmp_pack_x").write_bytes(b"x")
            with patch.object(civ6_ladder, "_file_is_open", lambda path: True):
                self.assertEqual(civ6_ladder._remove_abandoned_tmp_packs(pack, set()), [])
            self.assertTrue((pack / "tmp_pack_x").exists())
            # Where lsof exists, a file nothing holds open reads as closed, and
            # one this process holds open reads as open.
            import shutil
            if shutil.which("lsof") or os.path.exists("/usr/sbin/lsof"):
                self.assertFalse(civ6_ladder._file_is_open(pack / "tmp_pack_x"))
                with open(pack / "tmp_pack_x", "rb"):
                    self.assertTrue(civ6_ladder._file_is_open(pack / "tmp_pack_x"))


class BloblessFirstFetchTests(unittest.TestCase):
    """A clone with no ledger copy fetches the branch without its blobs, and
    still publishes; later fetches from the remote stay whole."""

    def setUp(self):
        self.tmp = TemporaryDirectory()
        root = Path(self.tmp.name)
        self.origin = root / "origin.git"
        subprocess.run(["git", "init", "-q", "--bare", str(self.origin)], check=True)
        # GitHub serves filtered fetches and fetches of a single object; a
        # local bare repository does only when told to.
        _git(self.origin, "config", "uploadpack.allowFilter", "true")
        _git(self.origin, "config", "uploadpack.allowAnySHA1InWant", "true")
        self.runs = root / "runs"
        for tag, finished in (("civvis-1", "2026-08-20T10:00:00Z"),
                              ("civvis-2", "2026-08-21T10:00:00Z")):
            run = self.runs / tag
            run.mkdir(parents=True)
            (run / "summary.json").write_text(json.dumps(summary(tag, finished=finished)))
            (run / "events.jsonl").write_text(
                json.dumps({"kind": "turn", "turn": 1, "pad": tag * 4000}) + "\n")
        # Another seat, with a whole clone, has already published civvis-1.
        seat = root / "seat"
        self.clone(seat)
        civ6_ladder.publish_run("civvis-1", self.runs, repo=seat, env=PROBE)
        # This host: the same repository, never fetched the ledger.
        self.work = root / "work"
        self.clone(self.work)

    def tearDown(self):
        self.tmp.cleanup()

    def clone(self, path: Path) -> None:
        subprocess.run(["git", "init", "-q", str(path)], check=True)
        _git(path, "remote", "add", "origin", str(self.origin))
        (path / "tracked.txt").write_text("tracked\n")
        _git(path, "add", "--", "tracked.txt")
        _git(path, "commit", "-q", "-m", "seed")

    def config_keys(self, prefix: str) -> set[str]:
        listing = _git(self.work, "config", "--list", "--local")
        return {line.split("=", 1)[0] for line in listing.splitlines()
                if line.startswith(prefix)}

    def missing(self, repo: Path, rev: str) -> set[str]:
        """Objects reachable from `rev` that the clone does not hold, read
        without fetching any of them."""
        listing = _git(repo, "rev-list", "--objects", "--missing=print", rev)
        return {line[1:].split()[0] for line in listing.splitlines() if line.startswith("?")}

    def test_a_first_fetch_takes_no_blobs_and_the_run_still_publishes(self):
        self.assertEqual(civ6_ladder.publish_run("civvis-2", self.runs, repo=self.work, env=PROBE),
                         "published")
        tip = _git(self.origin, "rev-parse", "refs/heads/ledger")
        on_branch = _git(self.origin, "ls-tree", "-r", "--name-only",
                         "refs/heads/ledger").splitlines()
        self.assertIn("runs/civvis-1/summary.json", on_branch)
        self.assertIn("runs/civvis-2/summary.json", on_branch)
        rows = [json.loads(line)["tag"] for line in _git(
            self.origin, "show", f"refs/heads/ledger:{civ6_ladder.RESULTS_PATH}").splitlines()]
        self.assertEqual(sorted(rows), ["civvis-1", "civvis-2"])
        # The other seat's run log never came down to this host.
        theirs = [line.split()[2] for line in _git(
            self.origin, "ls-tree", "-r", "refs/heads/ledger", "runs/civvis-1").splitlines()
            if line.endswith("events.jsonl.gz")]
        self.assertTrue(theirs)
        # The ledger's own remote lends what is missing; `origin` is left as
        # it was, so nothing else fetched from it is filtered.
        ledger_remote = "origin" + civ6_ladder.LEDGER_PROMISOR_SUFFIX
        self.assertEqual(_git(self.work, "config", "--get", f"remote.{ledger_remote}.promisor"),
                         "true")
        self.assertEqual(_git(self.work, "config", "--get", f"remote.{ledger_remote}.url"),
                         str(self.origin))
        self.assertEqual(_git(self.work, "config", "--get",
                              f"remote.{ledger_remote}.skipFetchAll"), "true")
        self.assertEqual(self.config_keys("remote.origin."),
                         {"remote.origin.url", "remote.origin.fetch"})
        # Publishing fetched none of what it did not read: the other seat's
        # run log is still missing after the commit and the push.
        self.assertTrue(set(theirs) <= self.missing(self.work, tip))
        # A missing ledger blob is still read on demand.
        self.assertEqual(json.loads(_git(self.work, "show", f"{tip}:runs/civvis-1/summary.json"))
                         ["tag"], "civvis-1")

    def test_a_later_fetch_of_another_branch_stays_whole(self):
        tip = civ6_ladder.ledger_tip(self.work, env=PROBE)
        # An on-demand read of a missing ledger blob: git writes the filter
        # back onto whichever remote it fetched that blob from.
        _git(self.work, "show", f"{tip}:runs/civvis-1/summary.json")
        self.assertNotIn("remote.origin.partialclonefilter", self.config_keys("remote.origin."))
        self.assertNotIn("remote.origin.promisor", self.config_keys("remote.origin."))
        other = Path(self.tmp.name) / "other"
        self.clone(other)
        (other / "fresh.txt").write_text("a new file on main\n")
        _git(other, "add", "--", "fresh.txt")
        _git(other, "commit", "-q", "-m", "fresh")
        _git(other, "push", "-q", "origin", "HEAD:refs/heads/main")
        _git(self.work, "fetch", "-q", "origin", "+refs/heads/main:refs/remotes/origin/main")
        self.assertEqual(self.missing(self.work, "refs/remotes/origin/main"), set())

    def test_every_later_ledger_fetch_goes_through_the_ledger_remote(self):
        seen = []
        real = civ6_ladder._run_bounded

        def recording(argv, **kwargs):
            seen.append(argv)
            return real(argv, **kwargs)

        with patch.object(civ6_ladder, "_run_bounded", recording):
            first = civ6_ladder.ledger_tip(self.work, env=PROBE)
            # Another seat publishes; this clone's next fetch picks it up.
            seat = Path(self.tmp.name) / "seat"
            civ6_ladder.publish_run("civvis-2", self.runs, repo=seat, env=PROBE)
            second = civ6_ladder.ledger_tip(self.work, env=PROBE)
        self.assertNotEqual(first, second)
        self.assertEqual(second, _git(self.origin, "rev-parse", "refs/heads/ledger"))
        fetches = [argv for argv in seen if "fetch" in argv and "-C" in argv
                   and argv[argv.index("-C") + 1] == str(self.work)]
        self.assertEqual(len(fetches), 2, seen)
        ledger_remote = "origin" + civ6_ladder.LEDGER_PROMISOR_SUFFIX
        self.assertIn(civ6_ladder.LEDGER_FIRST_FETCH_FILTER, fetches[0])
        for argv in fetches:
            self.assertIn(ledger_remote, argv)
            self.assertNotIn("origin", argv[argv.index("fetch"):])
        # The listing still asks `origin`.
        listings = [argv for argv in seen if "ls-remote" in argv]
        self.assertTrue(listings and all("origin" in argv for argv in listings))

    def test_a_whole_ledger_gets_the_ledger_remote_on_its_next_fetch(self):
        _git(self.work, "fetch", "-q", "origin", "+refs/heads/ledger:refs/remotes/origin/ledger")
        self.assertEqual(self.missing(self.work, "refs/remotes/origin/ledger"), set())
        seen = []
        real = civ6_ladder._run_bounded

        def recording(argv, **kwargs):
            seen.append(argv)
            return real(argv, **kwargs)

        with patch.object(civ6_ladder, "_run_bounded", recording):
            civ6_ladder.ledger_tip(self.work, env=PROBE)
        fetch = [argv for argv in seen if "fetch" in argv][0]
        ledger_remote = "origin" + civ6_ladder.LEDGER_PROMISOR_SUFFIX
        self.assertEqual(fetch[fetch.index("fetch") + 3], ledger_remote)
        self.assertIn(civ6_ladder.LEDGER_FIRST_FETCH_FILTER, fetch)
        self.assertEqual(_git(self.work, "config", "--get", f"remote.{ledger_remote}.skipFetchAll"), "true")
        # `origin` is left as it was, and what the clone held is still held.
        self.assertEqual(self.config_keys("remote.origin."), {"remote.origin.url", "remote.origin.fetch"})
        self.assertEqual(self.missing(self.work, "refs/remotes/origin/ledger"), set())

    def test_a_whole_ledger_follows_a_branch_whose_logs_were_rewritten(self):
        # This clone holds the ledger whole, as every clone did before the
        # first fetch learned to leave the logs behind.
        _git(self.work, "fetch", "-q", "origin", "+refs/heads/ledger:refs/remotes/origin/ledger")
        before = _git(self.work, "rev-parse", "refs/remotes/origin/ledger")
        # The branch is replaced by one with the same files, the log written
        # again (the rewrite that takes a name out of it), on a history of
        # its own: nothing the clone holds is an ancestor of the new tip.
        seat = Path(self.tmp.name) / "seat"
        old_log = _git(self.origin, "ls-tree", "-r", "refs/heads/ledger",
                       "runs/civvis-1/events.jsonl.gz").split()[2]
        scratch = Path(self.tmp.name) / "rewritten"
        scratch.mkdir()
        (scratch / "log").write_bytes(b"the same run, its log written again\n" * 2000)
        new_log = _git(seat, "hash-object", "-w", str(scratch / "log"))
        listing = _git(seat, "ls-tree", "-r", "refs/remotes/origin/ledger")
        self.assertIn(old_log, listing)
        index = {**os.environ, **PROBE, "GIT_INDEX_FILE": str(scratch / "index")}

        def plumbing(*args: str, stdin: bytes = b"") -> str:
            return subprocess.run(["git", "-C", str(seat), *args], check=True, env=index, input=stdin,
                                  capture_output=True).stdout.decode().strip()

        plumbing("update-index", "--add", "--index-info", stdin=listing.replace(old_log, new_log).encode() + b"\n")
        replaced = plumbing("commit-tree", plumbing("write-tree"), "-m", "ledger: the same runs, logs rewritten")
        _git(seat, "push", "-q", "--force", "origin", f"{replaced}:refs/heads/ledger")

        tip = civ6_ladder.ledger_tip(self.work, env=PROBE)
        self.assertEqual(tip, replaced)
        self.assertNotEqual(subprocess.run(["git", "-C", str(self.work), "merge-base", before, tip],
                                           capture_output=True).returncode, 0)
        # The rewritten log did not come down: only the listing did.
        self.assertEqual(self.missing(self.work, tip), {new_log})
        # And this clone still publishes, onto the new history.
        self.assertEqual(civ6_ladder.publish_run("civvis-2", self.runs, repo=self.work, env=PROBE), "published")
        landed = _git(self.origin, "rev-parse", "refs/heads/ledger")
        self.assertEqual(_git(self.origin, "rev-parse", f"{landed}^"), replaced)
        on_branch = _git(self.origin, "ls-tree", "-r", "--name-only", "refs/heads/ledger").splitlines()
        self.assertIn("runs/civvis-1/events.jsonl.gz", on_branch)
        self.assertIn("runs/civvis-2/events.jsonl.gz", on_branch)
        self.assertEqual(self.config_keys("remote.origin."), {"remote.origin.url", "remote.origin.fetch"})


class ResultRowTests(unittest.TestCase):
    """A result line says how the game ended in the ledger's own words."""

    def outcome(self, **fields) -> str:
        return civ6_ladder.result_row(civ6_ladder.entry_from(summary("civvis-1", **fields)))["outcome"]

    def test_the_outcome_is_the_ending_the_ladder_prints(self):
        self.assertEqual(self.outcome(won=True), "win")
        self.assertEqual(self.outcome(outcome={"kind": "defeat", "ours": True}), "defeat")
        # A city-state's elimination is somebody else's defeat.
        self.assertEqual(self.outcome(outcome={"kind": "defeat", "ours": False}), "unfinished")
        self.assertEqual(self.outcome(outcome={"kind": "victory", "won": False, "victory": 5}),
                         "rival_victory")
        self.assertEqual(self.outcome(reason="abandoned"), "abandoned")
        for reason in ("killed", "operator_retired", "stalled: no event for 240s",
                       "game exited", "timeout", "stopped"):
            self.assertEqual(self.outcome(reason=reason), "unfinished")
        self.assertEqual(set(civ6_ladder.OUTCOMES),
                         {"win", "defeat", "rival_victory", "abandoned", "unfinished"})

    def test_a_reloaded_game_is_one_game(self):
        row = civ6_ladder.result_row(civ6_ladder.entry_from(summary("civvis-9-cont2")))
        self.assertEqual((row["tag"], row["game"]), ("civvis-9-cont2", "civvis-9"))
        named = civ6_ladder.result_row(civ6_ladder.entry_from(
            summary("civvis-9-cont-timeout1", game_id="civvis-9")))
        self.assertEqual(named["game"], "civvis-9")

    def test_a_t9_continuation_uses_the_original_major_count_for_benchmarks(self):
        root = "civvis-t9-20261203T214704Z"
        child = root + "-cont1"
        setup = {"leader": "LEADER_MATTHIAS_CORVINUS", "map": "Pangaea.lua", "difficulty": "DIFFICULTY_DEITY"}
        initial = {"tag": root, "game": root, "players": 3, **setup}
        cont = {"tag": child, "game": root, "players": 2, **setup}
        rows = {child: cont}
        civ6_ladder.preserve_t9_player_counts(rows)
        self.assertIsNone(rows[child]["players"])
        self.assertEqual(rows[child]["alive_players"], 2)
        rows[root] = initial
        civ6_ladder.preserve_t9_player_counts(rows)
        self.assertEqual(rows[child]["players"], 3)
        self.assertEqual(rows[child]["alive_players"], 2)
        encoded = civ6_ladder.results_text(rows)
        rows = civ6_ladder.parse_results(encoded)
        civ6_ladder.preserve_t9_player_counts(rows)
        self.assertEqual(civ6_ladder.results_text(rows), encoded)
        for drift in ({"leader": "LEADER_GILGAMESH"}, {"players": "2"}, {"players": 2.0},
                      {"game": child}, {"map": "Continents.lua"}):
            with self.subTest(drift=drift):
                rows = {root: {**initial, **drift}, child: cont}
                civ6_ladder.preserve_t9_player_counts(rows)
                self.assertIsNone(rows[child]["players"])
        for players in (2, 4):
            rows = {root: {**initial, "players": players}, child: cont}
            civ6_ladder.preserve_t9_player_counts(rows)
            self.assertEqual(rows[child]["players"], players)

    def test_the_short_projection_reads_a_summary_as_the_ledger_does(self):
        # `result_entry` exists so one odd measurement column cannot cost a
        # run its line; it must not become a second opinion on who won.
        cases = [
            summary("a", won=True, difficulty="DIFFICULTY_DEITY", victory_target="science",
                    rival_best=900, game_id="a",
                    seat={"civ": "CIVILIZATION_KOREA", "leader": "LEADER_SEONDEOK",
                          "players": 6, "map": "Continents.lua",
                          "victory_types": [{"index": 3, "type": "VICTORY_CULTURE"}]}),
            summary("b-cont1", outcome={"kind": "defeat", "ours": True}),
            summary("c", outcome={"kind": "victory", "won": False, "victory": 5}),
            summary("d", reason="abandoned", abandoned={"rule": "early_city_lost"}),
            summary("e", reason="killed", partial=True),
        ]
        for case in cases:
            self.assertEqual(civ6_ladder.result_row(civ6_ladder.result_entry(case)),
                             civ6_ladder.result_row(civ6_ladder.entry_from(case)), case["tag"])

    def test_a_timed_run_says_how_long_it_took_and_an_untimed_one_says_nothing(self):
        # The benchmark: the harness's own clock, on the run's line. A run
        # from before the clock keeps the line it had, key for key.
        timed = summary("civvis-1", won=True, started_utc="2026-11-24T15:00:35Z",
                        timing={"seconds": 756.4, "setup_seconds": 48.2,
                                "play_seconds": 680.1, "end_seconds": 28.1, "load": 0.9})
        for project in (civ6_ladder.entry_from, civ6_ladder.result_entry):
            row = civ6_ladder.result_row(project(timed))
            self.assertEqual((row["seconds"], row["setup_seconds"], row["play_seconds"], row["load"]),
                             (756.4, 48.2, 680.1, 0.9), project.__name__)
            self.assertNotIn("end_seconds", row)
            plain = civ6_ladder.result_row(project(summary("civvis-1", won=True)))
            self.assertEqual(set(row) - set(plain), set(civ6_ladder.RUN_SECONDS))
            self.assertFalse(set(plain) & set(civ6_ladder.RUN_SECONDS))
        # A run stopped during setup has the whole alone; a reading that is
        # not a time is not carried.
        self.assertEqual(civ6_ladder.run_seconds({"seconds": 12.0}), {"seconds": 12.0})
        for odd in (None, "756", [756], {"seconds": None}, {"seconds": True},
                    {"seconds": "756"}, {"seconds": -1}):
            self.assertEqual(civ6_ladder.run_seconds(odd), {}, odd)
        # And it survives the file.
        rows = {}
        civ6_ladder.merge_result(rows, civ6_ladder.result_row(civ6_ladder.result_entry(timed)))
        self.assertEqual(civ6_ladder.parse_results(civ6_ladder.results_text(rows))["civvis-1"]["seconds"], 756.4)

    def test_the_file_round_trips_and_a_broken_line_is_refused(self):
        rows = {}
        for tag, stamp in (("b", "2026-08-20T00:00:00Z"), ("a", "2026-08-21T00:00:00Z")):
            civ6_ladder.merge_result(rows, civ6_ladder.result_row(
                civ6_ladder.entry_from(summary(tag, finished=stamp))))
        text = civ6_ladder.results_text(rows)
        self.assertEqual([json.loads(line)["tag"] for line in text.splitlines()], ["b", "a"])
        self.assertEqual(civ6_ladder.parse_results(text), rows)
        with self.assertRaises(ValueError):
            civ6_ladder.parse_results(text + "half a li")

    def test_a_second_reading_fills_and_never_erases(self):
        rows = {}
        civ6_ladder.merge_result(rows, {"tag": "a", "civ": None, "outcome": "unfinished", "score": 7})
        civ6_ladder.merge_result(rows, {"tag": "a", "civ": "CIVILIZATION_ROME", "outcome": "win",
                                        "score": None})
        self.assertEqual(rows["a"], {"tag": "a", "civ": "CIVILIZATION_ROME", "outcome": "win",
                                     "score": 7})
        civ6_ladder.merge_result(rows, {"civ": "CIVILIZATION_KOREA"})
        self.assertEqual(list(rows), ["a"])


class TheRowSaysWhoDroveTheSeat(unittest.TestCase):
    """The row preserves historic host movement and verifies current ownership.

    Current mods explicitly hold every unit CIVVIS leaves unmentioned, so a
    current event carries `explored: 0`. Older run records still carry their
    host-selected movement so their summaries remain honest.

    ⚠⚠ The numerator must be `seen_by.unit`, not `by.unit`, which increments only on
    the APPLIED path — so the share silently answered `applied_pct`'s question
    and moved with actuation quality. `seen_by.unit` is the authored count
    (applied plus refused). On that run the two read 0.6522 and 0.5623.
    """

    @staticmethod
    def _events(path: Path, records: list[dict]) -> Path:
        path.write_text("".join(json.dumps(r) + "\n" for r in records),
                        encoding="utf-8")
        return path

    def test_the_share_is_civvis_orders_over_every_disposition(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "orders", "seen_by": {"unit": 3, "produce": 1},
                 "by": {"unit": 3}, "explored": 1, "explore_guarded": 0},
                {"kind": "orders", "seen_by": {"unit": 1}, "by": {"unit": 1},
                 "explored": 3, "explore_guarded": 2},
            ])
            got = civ6_ladder.seat_autonomy(events)
            self.assertEqual(got, {
                "unit_orders": 4, "unit_orders_applied": 4,
                "engine_explored": 4, "explore_guarded": 2,
                "civvis_unit_share": 0.5,
            })

    def test_a_refused_order_is_still_an_order_civvis_authored(self):
        """⚠ The whole bug: `by` is applied, `seen_by` is applied + refused.

        A share built on `by` falls whenever the host refuses an order, which
        makes it a second, noisier reading of `applied_pct` instead of a
        statement about who decided.
        """
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # CIVVIS authored 4 unit orders; the host applied 1.
                {"kind": "orders", "seen_by": {"unit": 4}, "by": {"unit": 1},
                 "explored": 4},
            ])
            got = civ6_ladder.seat_autonomy(events)
            self.assertEqual(got["unit_orders"], 4)
            self.assertEqual(got["unit_orders_applied"], 1)
            self.assertEqual(got["civvis_unit_share"], 0.5)

    def test_production_and_research_are_not_unit_dispositions(self):
        """A turn of `by: {produce_next: 1}` and nine idle units is 0 %."""
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "orders", "seen_by": {"produce_next": 1},
                 "by": {"produce_next": 1}, "explored": 7},
            ])
            got = civ6_ladder.seat_autonomy(events)
            self.assertEqual(got["unit_orders"], 0)
            self.assertEqual(got["engine_explored"], 7)
            self.assertEqual(got["civvis_unit_share"], 0.0)

    def test_a_seat_civvis_drove_entirely_reads_one(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "orders", "seen_by": {"unit": 5}, "explored": 0},
            ])
            self.assertEqual(
                civ6_ladder.seat_autonomy(events)["civvis_unit_share"], 1.0)

    def test_a_turn_where_nothing_moved_is_not_a_hundred_percent(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "orders", "seen_by": {"research": 1}, "explored": 0},
            ])
            self.assertIsNone(
                civ6_ladder.seat_autonomy(events)["civvis_unit_share"])

    def test_a_run_with_no_orders_event_says_nothing_rather_than_zero(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "turn", "turn": 4},
            ])
            self.assertIsNone(civ6_ladder.seat_autonomy(events))
            self.assertIsNone(
                civ6_ladder.seat_autonomy(Path(tmp) / "absent.jsonl"))

    def test_a_truncated_tail_line_does_not_lose_the_run(self):
        """A game can die mid-write; the rest of the file still counts."""
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_text(
                json.dumps({"kind": "orders", "seen_by": {"unit": 2},
                            "explored": 2}) + "\n{\"kind\": \"ord",
                encoding="utf-8")
            self.assertEqual(
                civ6_ladder.seat_autonomy(path)["civvis_unit_share"], 0.5)

    def test_the_row_and_the_summary_both_carry_it(self):
        ladder = (Path(__file__).resolve().parent / "civ6_ladder.py").read_text(
            encoding="utf-8")
        self.assertIn('"seat_autonomy": summary.get("seat_autonomy")', ladder)
        self.assertIn('"civvis_unit_share"', ladder)
        with patch.object(civ6_ladder, "seat_autonomy", return_value={"civvis_unit_share": 1.0}):
            self.assertEqual(civ6_ladder.run_facts(Path("no-such-run"))["seat_autonomy"],
                             {"civvis_unit_share": 1.0})


class AStoppedRunIsMarkedOnTheLedgerRow(unittest.TestCase):
    """⚠ THE FLAG HAS TO REACH THE ROW TO BE USABLE.

    `civ6_play.partial_summary` marks a run stopped by a signal so a consumer can
    tell it from one whose game finished. The ledger row dropped the field, so on
    the ledger the only trace was `reason`, a free string. Live: three `-cont`
    rows from the 08-30 resumes landed with `partial: None`.
    """

    def test_the_partial_flag_survives_onto_the_row(self):
        row = civ6_ladder.entry_from({
            "tag": "civvis-x", "reason": "killed", "partial": True,
            "last_turn": 44,
        })
        self.assertIs(row["partial"], True)

    def test_a_finished_run_carries_no_flag(self):
        row = civ6_ladder.entry_from({
            "tag": "civvis-y", "reason": "abandoned", "last_turn": 150,
        })
        self.assertIsNone(row["partial"])


class TheRowCarriesTheCultureClock(unittest.TestCase):
    """`culture_marks` reads the culture victory's own two counters at t100 and
    t150, and scores every contender against the bar it does not itself set.

    The Emperor record's rival victories are majority culture and they land
    ~30 turns before the science ones, so this is usually the clock that runs
    out first. Every number was already crossing the bridge and no ladder
    column carried any of it."""

    @staticmethod
    def _events(path: Path, records: list[dict]) -> Path:
        path.write_text("".join(json.dumps(r) + "\n" for r in records),
                        encoding="utf-8")
        return path

    def test_each_rival_is_scored_against_a_bar_it_does_not_set(self):
        """The engine's rule, and the one a global maximum would get wrong.

        Rival B draws FEWER tourists than rival A (50 against 90) yet stands
        closer to the victory, because its own 80 staycationers do not shield
        it: B must clear only our 40, while A must clear B's 80. A single
        board-wide bar would rank A ahead and read B at 62.5%.
        """
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # Before the mark: must not be read for it.
                {"kind": "state", "turn": 99, "frame": 0,
                 "foreign_tourists": 1, "domestic_tourists": 1,
                 "rivals": [{"foreign_tourists": 999,
                             "domestic_tourists": 1}]},
                {"kind": "state", "turn": 100, "frame": 0,
                 "foreign_tourists": 30, "domestic_tourists": 40,
                 "rivals": [{"foreign_tourists": 90, "domestic_tourists": 10},
                            {"foreign_tourists": 50, "domestic_tourists": 80}]},
                # A later frame of the SAME turn must not overwrite the mark.
                {"kind": "state", "turn": 100, "frame": 1,
                 "foreign_tourists": 31, "domestic_tourists": 41,
                 "rivals": [{"foreign_tourists": 91,
                             "domestic_tourists": 11}]},
            ])
            marks = civ6_ladder.culture_marks(events)
        self.assertEqual(marks[100], {
            "tourists": 30,
            "domestic": 40,
            "rival_tourists": 90,
            # B: 100 * 50 / 40 = 125.0, ahead of A's 100 * 90 / 80 = 112.5.
            "rival_percent": 125.0,
            # Ours against the best rival bar: 100 * 30 / 80.
            "percent": 37.5,
        })
        # t150 was never reached, so it is absent rather than zeroed.
        self.assertNotIn(150, marks)

    def test_an_unaskable_host_reads_as_unknown_not_as_zero(self):
        """`-1` is the mod's `try` fallback and NaN is an older export.

        A culture bar of zero says nobody can win, which is the opposite of
        nobody asked; both have to read as None.
        """
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 100, "frame": 0,
                 "foreign_tourists": -1, "domestic_tourists": -1,
                 "rivals": [{"foreign_tourists": -1, "domestic_tourists": -1},
                            {"foreign_tourists": 12}]},
            ])
            marks = civ6_ladder.culture_marks(events)
        self.assertEqual(marks[100], {
            "tourists": None,
            "domestic": None,
            "rival_tourists": 12,
            # The one readable rival has no readable bar anywhere on the board.
            "rival_percent": None,
            "percent": None,
        })

    def test_no_staycationers_anywhere_is_a_race_not_yet_started(self):
        """The mod's own fallback: `(against > 0) and (100 * t / against) or 0`."""
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 100, "frame": 0,
                 "foreign_tourists": 0, "domestic_tourists": 0,
                 "rivals": [{"foreign_tourists": 5, "domestic_tourists": 0}]},
            ])
            marks = civ6_ladder.culture_marks(events)
        self.assertEqual(marks[100]["rival_percent"], 0.0)
        self.assertEqual(marks[100]["percent"], 0.0)

    def test_a_mark_turn_with_no_frame_reads_the_next_one(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 101, "foreign_tourists": 10,
                 "domestic_tourists": 20,
                 "rivals": [{"foreign_tourists": 40,
                             "domestic_tourists": 5}]},
            ])
            marks = civ6_ladder.culture_marks(events)
        self.assertEqual(marks[100]["rival_percent"], 200.0)

    def test_a_mod_that_never_exported_tourism_is_silence(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 120, "techs": ["a"], "rivals": []},
                {"kind": "turn", "turn": 121, "score": 10},
            ])
            self.assertIsNone(civ6_ladder.culture_marks(events))

    def test_the_four_columns_ride_the_entry(self):
        entry = civ6_ladder.entry_from({
            "tag": "civvis-c", "difficulty": "DIFFICULTY_EMPEROR",
            "configured": True, "last_turn": 208, "last_score": 400,
            "culture_marks": {
                100: {"rival_percent": 41.5, "domestic": 12},
                150: {"rival_percent": 88.0, "domestic": 30},
            },
        })
        self.assertEqual(entry["rival_culture_at_100"], 41.5)
        self.assertEqual(entry["domestic_tourists_at_100"], 12)
        self.assertEqual(entry["rival_culture_at_150"], 88.0)
        self.assertEqual(entry["domestic_tourists_at_150"], 30)
        # Read back from JSON the marks are keyed by string; same answer.
        entry = civ6_ladder.entry_from({
            "tag": "civvis-c",
            "culture_marks": {"150": {"rival_percent": 88.0,
                                      "domestic": 30}},
        })
        self.assertEqual(entry["rival_culture_at_150"], 88.0)
        self.assertIsNone(entry["rival_culture_at_100"])
        self.assertIsNone(entry["domestic_tourists_at_100"])

    def test_a_summary_without_marks_records_none(self):
        entry = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        for key in ("rival_culture_at_100", "domestic_tourists_at_100",
                    "rival_culture_at_150", "domestic_tourists_at_150"):
            self.assertIsNone(entry[key], key)

    def test_every_path_that_writes_a_summary_carries_it(self):
        """Including the shutdown hook: `killed` ends most Emperor games, so a
        column written only by the finished path would miss the majority of
        the record."""
        ladder = (Path(__file__).resolve().parent / "civ6_ladder.py").read_text(
            encoding="utf-8")
        self.assertIn("**culture_mark_columns(summary)", ladder)
        self.assertIn('columns[f"rival_culture_at_{mark}"]', ladder)
        self.assertIs(dict(civ6_ladder.GAME_MARKS)["culture_marks"], civ6_ladder.culture_marks)

    def test_the_marks_share_a_frame_with_the_tech_marks(self):
        """One board, three readings: `boost_totals`, `tech_marks` and this
        read the same first frame of each mark's turn, so a row's research
        gap and culture gap describe the same turn."""
        self.assertEqual(civ6_ladder.BOOST_MARK_TURNS, (100, 150))
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 100, "frame": 0,
                 "techs": ["TECH_MINING"],
                 "foreign_tourists": 8, "domestic_tourists": 4,
                 "rivals": [{"techs": 9, "foreign_tourists": 20,
                             "domestic_tourists": 2}]},
            ])
            self.assertEqual(
                set(civ6_ladder.tech_marks(events)),
                set(civ6_ladder.culture_marks(events)))

    def test_a_segment_resumed_past_a_mark_does_not_read_it(self):
        """A game resumed at t111 plays through t150 and not t100. Its first
        board stood for both until 2026-12-24."""
        def board(turn: int) -> dict:
            return {"kind": "state", "turn": turn, "frame": 0, "techs": [f"TECH_{i}" for i in range(turn // 4)],
                    "civics": [], "boosted_techs": [], "boosted_civics": [], "foreign_tourists": 8, "domestic_tourists": 4,
                    "rivals": [{"techs": 60, "foreign_tourists": 20, "domestic_tourists": 2}]}
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [board(turn) for turn in range(111, 156)])
            self.assertEqual(list(civ6_ladder.tech_marks(events)), [150])
            self.assertEqual(list(civ6_ladder.culture_marks(events)), [150])
            boosts = civ6_ladder.boost_totals(events)
            self.assertEqual((boosts["at_t100"], boosts["at_t150"]["techs_researched"]), (None, 37))
            events = self._events(Path(tmp) / "late.jsonl", [board(187), board(188)])
            self.assertEqual((civ6_ladder.tech_marks(events), civ6_ladder.culture_marks(events)), ({}, {}))


class TheRowCarriesTheSpaceRace(unittest.TestCase):
    """`launch_marks` reads the space race to the run's LAST board: the first
    finished Spaceport, the launches completed of four, and the turn the
    latest one first showed.

    Emperor games that reach t200 lay a Spaceport and complete one to three
    launches before a rival wins at t213–228, and the row could not tell that
    seat from one that never left the ground. `science_projects` and every
    city's district list already cross the bridge; nothing new is exported."""

    @staticmethod
    def _events(path: Path, records: list[dict]) -> Path:
        path.write_text("".join(json.dumps(r) + "\n" for r in records),
                        encoding="utf-8")
        return path

    @staticmethod
    def _state(turn: int, projects: list, spaceport=None, frame: int = 0):
        districts = []
        if spaceport is not None:
            districts.append({"type": "DISTRICT_SPACEPORT",
                              "complete": spaceport})
        return {"kind": "state", "turn": turn, "frame": frame,
                "science_projects": projects,
                "cities": [{"name": "Rome", "districts": [
                    {"type": "DISTRICT_CAMPUS", "complete": True},
                    *districts]}]}

    def test_the_last_board_decides_and_first_sightings_date_it(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # A Spaceport under construction is a plot type, not a launch
                # pad: it must not date the district.
                self._state(198, [], spaceport=False),
                self._state(201, [], spaceport=True),
                self._state(209, ["PROJECT_LAUNCH_EARTH_SATELLITE"],
                            spaceport=True),
                # A mid-turn combat frame repeats the board; the turn is what
                # is dated, so it changes nothing.
                self._state(209, ["PROJECT_LAUNCH_EARTH_SATELLITE"],
                            spaceport=True, frame=1),
                self._state(219, ["PROJECT_LAUNCH_EARTH_SATELLITE",
                                  "PROJECT_LAUNCH_MOON_LANDING"],
                            spaceport=True),
                self._state(226, ["PROJECT_LAUNCH_EARTH_SATELLITE",
                                  "PROJECT_LAUNCH_MOON_LANDING"],
                            spaceport=True),
            ])
            marks = civ6_ladder.launch_marks(events)
        self.assertEqual(marks, {"spaceport_turn": 201,
                                 "launches_completed": 2,
                                 "last_launch_turn": 219,
                                 "offworld_turn": None,
                                 "flight_speed": None,
                                 "rival_flight_speed": None})

    def test_a_spaceport_and_no_launch_is_zero_with_a_turn(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                self._state(150, []),
                self._state(204, ["PROJECT_MANHATTAN_PROJECT"],
                            spaceport=True),
            ])
            marks = civ6_ladder.launch_marks(events)
        # Manhattan is a nuclear milestone in the same list, not a launch.
        self.assertEqual(marks, {"spaceport_turn": 204,
                                 "launches_completed": 0,
                                 "last_launch_turn": None,
                                 "offworld_turn": None,
                                 "flight_speed": None,
                                 "rival_flight_speed": None})

    def test_the_base_game_mars_parts_count_once_and_only_whole(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                self._state(220, ["PROJECT_LAUNCH_EARTH_SATELLITE",
                                  "PROJECT_LAUNCH_MOON_LANDING",
                                  "PROJECT_LAUNCH_MARS_REACTOR",
                                  "PROJECT_LAUNCH_MARS_HABITATION"],
                            spaceport=True),
            ])
            self.assertEqual(
                civ6_ladder.launch_marks(events)["launches_completed"], 2)
            events = self._events(Path(tmp) / "events.jsonl", [
                self._state(230, ["PROJECT_LAUNCH_EARTH_SATELLITE",
                                  "PROJECT_LAUNCH_MOON_LANDING",
                                  "PROJECT_LAUNCH_MARS_REACTOR",
                                  "PROJECT_LAUNCH_MARS_HABITATION",
                                  "PROJECT_LAUNCH_MARS_HYDROPONICS"],
                            spaceport=True),
            ])
            self.assertEqual(
                civ6_ladder.launch_marks(events)["launches_completed"], 3)
            # Gathering Storm's single base is the same stage.
            events = self._events(Path(tmp) / "events.jsonl", [
                self._state(230, ["PROJECT_LAUNCH_EARTH_SATELLITE",
                                  "PROJECT_LAUNCH_MOON_LANDING",
                                  "PROJECT_LAUNCH_MARS_BASE",
                                  "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"],
                            spaceport=True),
            ])
            marks = civ6_ladder.launch_marks(events)
        self.assertEqual(marks["launches_completed"], 4)
        self.assertEqual(marks["last_launch_turn"], 230)

    def test_the_flight_reads_offworld_mission_and_the_fastest_speeds(self):
        launched = ["PROJECT_LAUNCH_EARTH_SATELLITE",
                    "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_BASE",
                    "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"]

        def board(turn, ours, rivals, techs=("TECH_SMART_MATERIALS",)):
            state = self._state(turn, launched, spaceport=True)
            state["techs"] = list(techs)
            state["science_victory_points_per_turn"] = ours
            state["rivals"] = [{"science_victory_points_per_turn": v}
                               for v in rivals]
            return state

        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # Before the flight: 0 is no speed, -1 an older export.
                board(180, 0, [0, -1]),
                board(181, 1, [1, 0]),
                # Offworld Mission dates from the first board that knows it;
                # a laser station takes ours to 3, a rival's peaks at 7.
                board(190, 1, [7, 4], techs=("TECH_SMART_MATERIALS",
                                             "TECH_OFFWORLD_MISSION")),
                board(193, 3, [5, 4], techs=("TECH_SMART_MATERIALS",
                                             "TECH_OFFWORLD_MISSION")),
                # The last board can fall back; the fastest is kept.
                board(195, 2, [6, "x"], techs=("TECH_SMART_MATERIALS",
                                               "TECH_OFFWORLD_MISSION")),
            ])
            marks = civ6_ladder.launch_marks(events)
        self.assertEqual(marks["offworld_turn"], 190)
        self.assertEqual(marks["flight_speed"], 3)
        self.assertEqual(marks["rival_flight_speed"], 7)

    def test_a_flight_never_sped_up_reads_one_and_no_offworld_turn(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {**self._state(202, ["PROJECT_LAUNCH_EXOPLANET_EXPEDITION"],
                               spaceport=True),
                 "techs": ["TECH_SMART_MATERIALS"],
                 "science_victory_points_per_turn": 1, "rivals": []},
            ])
            marks = civ6_ladder.launch_marks(events)
        self.assertEqual((marks["offworld_turn"], marks["flight_speed"],
                          marks["rival_flight_speed"]), (None, 1, None))

    def test_an_older_district_export_without_complete_is_taken_at_its_word(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 190, "science_projects": [],
                 "cities": [{"districts": [{"type": "DISTRICT_SPACEPORT"}]}]},
            ])
            marks = civ6_ladder.launch_marks(events)
        self.assertEqual(marks["spaceport_turn"], 190)

    def test_a_mod_that_never_exported_projects_is_silence(self):
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                {"kind": "state", "turn": 220, "techs": ["a"], "rivals": [],
                 "cities": [{"districts": [{"type": "DISTRICT_SPACEPORT",
                                            "complete": True}]}]},
                {"kind": "turn", "turn": 221, "score": 10},
            ])
            self.assertIsNone(civ6_ladder.launch_marks(events))

    def test_the_three_columns_ride_the_entry(self):
        entry = civ6_ladder.entry_from({
            "tag": "civvis-s", "difficulty": "DIFFICULTY_EMPEROR",
            "configured": True, "last_turn": 226, "last_score": 470,
            "launch_marks": {"spaceport_turn": 201, "launches_completed": 2,
                             "last_launch_turn": 219},
        })
        self.assertEqual(entry["spaceport_turn"], 201)
        self.assertEqual(entry["launches_completed"], 2)
        self.assertEqual(entry["last_launch_turn"], 219)
        self.assertEqual(civ6_ladder.launch_cell(entry),
                         "2/4 port t201 last t219")
        entry = civ6_ladder.entry_from({
            "tag": "civvis-s",
            "launch_marks": {"spaceport_turn": None, "launches_completed": 0,
                             "last_launch_turn": None},
        })
        self.assertEqual(entry["launches_completed"], 0)
        self.assertEqual(civ6_ladder.launch_cell(entry), "0/4")

    def test_a_summary_without_marks_records_none(self):
        entry = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        for key in ("spaceport_turn", "launches_completed",
                    "last_launch_turn"):
            self.assertIsNone(entry[key], key)
        self.assertEqual(civ6_ladder.launch_cell(entry), "—")

    def test_the_markdown_carries_the_column(self):
        state = {"wins": {}, "attempts": [civ6_ladder.entry_from({
            "tag": "civvis-s", "difficulty": "DIFFICULTY_EMPEROR",
            "configured": True, "last_turn": 226, "last_score": 470,
            "utc": "2026-09-03T11:02:11Z",
            "launch_marks": {"spaceport_turn": 201, "launches_completed": 2,
                             "last_launch_turn": 219},
        })]}
        markdown = civ6_ladder.markdown_for(state)
        self.assertIn("| techs@150 (ours/rival) | launches | ended |", markdown)
        self.assertIn("| 226 | 470 | — | 2/4 port t201 last t219 |", markdown)
        self.assertIn("`launches` is the space race", markdown)

    def test_every_path_that_writes_a_summary_carries_it(self):
        """Including the shutdown hook: `killed` and `operator_retired` end
        most Emperor games, and the space race is only visible in the ones
        that ran deep enough to be worth ending that way."""
        ladder = (Path(__file__).resolve().parent / "civ6_ladder.py").read_text(
            encoding="utf-8")
        self.assertIn("**launch_mark_columns(summary)", ladder)
        self.assertIs(dict(civ6_ladder.GAME_MARKS)["launch_marks"], civ6_ladder.launch_marks)


class TheRowCarriesTheSpacePeople(unittest.TestCase):
    """`space_person_marks` reads, to the run's last board, which of the
    space race's Great People the game offered, our points for the class
    when each came on offer, and whether we took them: our points fell at
    least half the cost below what the turn's income would have left them,
    or our Faith or Gold fell by most of the patronage quote. A Pass costs a
    fifth and keeps the rest, so it is not a recruitment."""

    ENGINEER = "GREAT_PERSON_CLASS_ENGINEER"
    SCIENTIST = "GREAT_PERSON_CLASS_SCIENTIST"
    VON_BRAUN = "GREAT_PERSON_INDIVIDUAL_WERNHER_VON_BRAUN"
    KOROLEV = "GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV"
    KWOLEK = "GREAT_PERSON_INDIVIDUAL_STEPHANIE_KWOLEK"
    TANGE = "GREAT_PERSON_INDIVIDUAL_KENZO_TANGE"

    @staticmethod
    def _events(path: Path, records: list[dict]) -> Path:
        path.write_text("".join(json.dumps(r) + "\n" for r in records),
                        encoding="utf-8")
        return path

    @classmethod
    def _state(cls, turn: int, engineer: str | None, points: dict, *,
               scientist: str | None = None, rate: float = 10, cost: int = 600,
               faith: float = 0, faith_rate: float = 0, quote: dict | None = None,
               frame: int = 0):
        offers = {}
        if engineer:
            offers[cls.ENGINEER] = {"individual": engineer, **(quote or {})}
        if scientist:
            offers[cls.SCIENTIST] = {"individual": scientist}
        return {"kind": "state", "turn": turn, "frame": frame,
                "great_person_offers": offers,
                "great_person_points": points,
                "great_person_points_per_turn": {cls.ENGINEER: rate, cls.SCIENTIST: rate},
                "great_person_costs": {cls.ENGINEER: cost, cls.SCIENTIST: cost},
                "faith": faith, "faith_per_turn": faith_rate, "gold": 0, "gold_per_turn": 0}

    def test_recruited_taken_by_a_rival_and_passed(self):
        e, s = self.ENGINEER, self.SCIENTIST
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # Tange holds the Engineer offer while our bank fills.
                self._state(190, self.TANGE, {e: 560, s: 100}, scientist=self.TANGE),
                # von Braun comes on offer with 590 of 600 banked (98%), and
                # Kwolek with 110 (18%).
                self._state(191, self.VON_BRAUN, {e: 590, s: 110}, scientist=self.KWOLEK),
                # A mid-turn frame repeats the board; only the opening counts.
                self._state(191, self.VON_BRAUN, {e: 0, s: 0}, scientist=self.KWOLEK, frame=1),
                # We take von Braun: 590 + 10 would have been 600, we hold 0.
                # A rival takes Kwolek: our points rose by the turn's income.
                self._state(192, self.KOROLEV, {e: 0, s: 120}, scientist=self.TANGE),
                # Korolev came on offer with nothing banked; our points kept
                # their income while a rival took him.
                self._state(193, self.KOROLEV, {e: 10, s: 130}),
                self._state(194, self.TANGE, {e: 20, s: 140}),
            ])
            marks = civ6_ladder.space_person_marks(events)
        people = marks["people"]
        self.assertEqual(people[self.VON_BRAUN], {"class": e, "offered": 191, "share": 98,
                                                  "gone": 192, "ours": True})
        self.assertEqual(people[self.KWOLEK], {"class": s, "offered": 191, "share": 18,
                                               "gone": 192, "ours": False})
        self.assertEqual(people[self.KOROLEV]["share"], 0)
        self.assertEqual(people[self.KOROLEV]["gone"], 194)
        self.assertFalse(people[self.KOROLEV]["ours"])
        # Tange is no space person; the median of 98, 18 and 0 is 18.
        self.assertEqual((marks["offered"], marks["ours"], marks["share"]), (3, 1, 18))

    def test_a_pass_is_not_a_recruitment(self):
        e = self.ENGINEER
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # von Braun comes on offer with 610 of 600 banked; we Pass:
                # 610 + 10 - 120 (a fifth of the cost) = 500, and a rival
                # takes the discounted person.
                self._state(200, self.VON_BRAUN, {e: 610}),
                self._state(201, self.TANGE, {e: 500}),
            ])
            marks = civ6_ladder.space_person_marks(events)
        self.assertEqual(marks["people"][self.VON_BRAUN],
                         {"class": e, "offered": 200, "share": 102, "gone": 201, "ours": False})

    def test_a_class_the_table_leaves_out_holds_no_points(self):
        e, s = self.ENGINEER, self.SCIENTIST
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                # The export leaves out a class at 0: Korolev is offered
                # with nothing banked, not with an unread bank.
                self._state(163, self.KOROLEV, {s: 584}),
                self._state(170, self.KOROLEV, {e: 70, s: 600}),
            ])
            marks = civ6_ladder.space_person_marks(events)
        self.assertEqual(marks["people"][self.KOROLEV],
                         {"class": e, "offered": 163, "share": 0, "gone": None, "ours": False})
        # Still on offer at the end: offered, not taken.
        self.assertEqual((marks["offered"], marks["ours"], marks["share"]), (1, 0, 0))

    def test_patronage_reads_off_the_faith_it_spent(self):
        e = self.ENGINEER
        quote = {"can_patron_faith": True, "patron_faith": 860, "patron_gold": 1265}
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                self._state(180, self.VON_BRAUN, {e: 300}, faith=1042, faith_rate=16, quote=quote),
                # Our points kept their income; 1042 + 16 - 900 = 158 Faith
                # spent is past four fifths of the 860 quote.
                self._state(181, self.TANGE, {e: 310}, faith=158, faith_rate=16),
            ])
            marks = civ6_ladder.space_person_marks(events)
        self.assertTrue(marks["people"][self.VON_BRAUN]["ours"])
        self.assertEqual(marks["people"][self.VON_BRAUN]["share"], 50)

    def test_no_space_person_offered_and_an_export_without_the_offers(self):
        e = self.ENGINEER
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [
                self._state(120, self.TANGE, {e: 100}),
            ])
            self.assertEqual(civ6_ladder.space_person_marks(events),
                             {"offered": 0, "ours": 0, "share": None, "people": {}})
            older = self._events(Path(tmp) / "older.jsonl", [
                {"kind": "state", "turn": 120, "great_person_points": {e: 100}},
            ])
            self.assertIsNone(civ6_ladder.space_person_marks(older))


class TheProgressMarksGradeAGameWithoutAWin(unittest.TestCase):
    """At a 1% win rate wins cannot tell a good change from a bad one, so every
    row carries the economy, the religious race and what we have conquered.
    All of it already crosses the bridge on every `state` board."""

    @staticmethod
    def _events(path: Path, records: list[dict]) -> Path:
        path.write_text("".join(json.dumps(r) + "\n" for r in records),
                        encoding="utf-8")
        return path

    @staticmethod
    def _board(turn: int, frame: int = 0, **extra) -> dict:
        board = {
            "kind": "state", "turn": turn, "frame": frame,
            "science": 40.26, "trade_capacity": 2,
            "trade_routes": [{"trader": 1}],
            "public_stats": {"population": 30, "production": 61.04},
            "faith_per_turn": 12.04,
            "military": 87,
            "dvp": 6, "favor_per_turn": 7.04,
            "cities_following_religion": 4,
            "cities": [{"name": "Rome", "original_owner": 0}],
            "rivals": [],
        }
        board.update(extra)
        return board

    def _read(self, read, records: list[dict]):
        with TemporaryDirectory() as tmp:
            return read(self._events(Path(tmp) / "events.jsonl", records))

    def test_each_mark_reads_its_first_frame_and_the_best_of_each_rival_field(self):
        rivals = [
            {"science": 90.04, "military": 227, "dvp": 9, "public_stats": {
                "city_count": 5, "population": 20, "production": 300.0}},
            # Most cities, least science: the bests come from different rivals.
            {"science": 12.0, "military": 666, "dvp": 4, "public_stats": {
                "city_count": 9, "population": 50, "production": 80.0},
             # What we have SEEN of it, which must not be read as its size.
             "cities": [{"name": "Only one we saw"}]},
        ]
        marks = self._read(civ6_ladder.economy_marks, [
            self._board(50, rivals=rivals),
            self._board(50, frame=1, science=999.0, rivals=rivals),
        ])
        self.assertEqual(set(marks), {"50"})
        self.assertEqual(marks["50"], {
            "cities": 1, "population": 30, "science": 40.3, "production": 61.0, "faith": 12.0,
            "districts": 0, "campuses": 0, "trade_routes": 1, "trade_capacity": 2,
            "housing_capped": None, "amenity_short": None, "granaries": None, "aqueducts": 0,
            "rival_cities": 9, "rival_population": 50,
            "rival_science": 90.0, "rival_production": 300.0,
            "military": 87, "rival_military": 666,
            "dvp": 6, "rival_dvp": 9, "favor": 7.0,
        })

    def test_the_growth_counts_read_our_cities_the_way_the_host_slows_them(self):
        """Housing-capped is the host's own growth multiplier under 1 (0.5 one
        under the ceiling, 0.25 at it, 0 well over); Amenity-short is fewer
        Amenities than needed; an Aqueduct is a finished Aqueduct or Bath."""
        cities = [
            {"housing_growth_mult": 1, "amenities": 2, "amenities_needed": 2,
             "buildings": ["BUILDING_GRANARY"],
             "districts": [{"type": "DISTRICT_AQUEDUCT", "complete": True}]},
            {"housing_growth_mult": 0.5, "amenities": 1, "amenities_needed": 2,
             "buildings": ["BUILDING_GRANARY"],
             "districts": [{"type": "DISTRICT_BATH", "complete": True}]},
            {"housing_growth_mult": 0.25, "amenities": 0, "amenities_needed": 1,
             "buildings": [], "districts": [{"type": "DISTRICT_AQUEDUCT", "complete": False}]},
            {"housing_growth_mult": 0, "amenities": 3, "amenities_needed": 2, "buildings": ["BUILDING_MONUMENT"]},
            # A city the export could not read is not counted either way.
            {"housing_growth_mult": True, "amenities": None, "amenities_needed": 2},
        ]
        mark = self._read(civ6_ladder.economy_marks, [self._board(100, cities=cities)])["100"]
        self.assertEqual(
            {key: mark[key] for key in ("cities", "housing_capped", "amenity_short", "granaries", "aqueducts")},
            {"cities": 5, "housing_capped": 3, "amenity_short": 2, "granaries": 2, "aqueducts": 2})

    def test_only_finished_specialty_districts_count(self):
        cities = [{"districts": [
            {"type": "DISTRICT_CITY_CENTER", "complete": True},
            {"type": "DISTRICT_WONDER", "complete": True},
            {"type": "DISTRICT_CAMPUS", "complete": True},
            {"type": "DISTRICT_SEOWON", "complete": True},
            {"type": "DISTRICT_HOLY_SITE", "complete": True},
            {"type": "DISTRICT_CAMPUS", "complete": False},
        ]}]
        mark = self._read(civ6_ladder.economy_marks,
                          [self._board(75, cities=cities)])["75"]
        self.assertEqual((mark["districts"], mark["campuses"]), (3, 2))

    def test_a_continuation_opening_past_a_mark_does_not_report_it(self):
        """A `-contN` segment's first board at t137 is not the empire at t50."""
        marks = self._read(civ6_ladder.economy_marks, [
            self._board(137), self._board(150)])
        self.assertEqual(set(marks), {"150"})

    def test_a_frame_missing_on_the_mark_reads_the_next_one(self):
        self.assertEqual(set(self._read(civ6_ladder.economy_marks, [
            self._board(49), self._board(52)])), {"50"})
        self.assertEqual(set(self._read(civ6_ladder.economy_marks, [
            self._board(49), self._board(53)])), set())

    def test_an_unreadable_figure_is_unknown_and_never_negative(self):
        mark = self._read(civ6_ladder.economy_marks, [self._board(
            50, science=-1, trade_capacity=-1, faith_per_turn=-1, military=-1,
            dvp=-1, favor_per_turn=-1,
            public_stats={"population": -1, "production": -1},
            trade_routes=None,
            rivals=[{"science": -1, "military": -1, "dvp": -1, "public_stats": {"city_count": -1}}])])["50"]
        for field in ("population", "science", "production", "faith", "trade_routes",
                      "trade_capacity", "rival_cities", "rival_science",
                      "rival_population", "rival_production", "military", "rival_military",
                      "dvp", "rival_dvp", "favor"):
            self.assertIsNone(mark[field], field)

    def test_silence_without_the_export(self):
        bare = {"kind": "state", "turn": 50}
        self.assertIsNone(self._read(civ6_ladder.economy_marks, [bare]))
        self.assertIsNone(self._read(civ6_ladder.religion_marks, [bare]))
        self.assertIsNone(self._read(civ6_ladder.conquest_marks, [bare]))

    def test_the_religious_race_counts_majorities_and_dates_the_founding(self):
        ours = "RELIGION_BUDDHISM"
        rivals = [{"player": 1, "religion": ours},
                  {"player": 2, "religion": "RELIGION_ISLAM"},
                  {"player": 3}]
        def verified(turn, verb="SPREAD_RELIGION"):
            return {"kind": "order_verified", "turn": turn, "verb": verb}
        marks = self._read(civ6_ladder.religion_marks, [
            self._board(1),
            self._board(18, founded_religion=ours),
            verified(50), verified(51), verified(100), verified(101), verified(151),
            verified(60, verb="MOVE_TO"),
            {"kind": "order_failed", "turn": 60, "verb": "SPREAD_RELIGION"},
            self._board(100, founded_religion=ours, rivals=rivals,
                        cities_following_religion=7),
            self._board(160, founded_religion=ours, rivals=rivals[:2],
                        cities_following_religion=9),
        ])
        self.assertEqual(marks["religion"], ours)
        self.assertEqual(marks["founded_turn"], 18)
        self.assertEqual(marks["spreads"],
                         {"1-50": 1, "51-100": 2, "101-150": 1, "151+": 1})
        self.assertEqual(marks["at"], {"100": {
            "turn": 100, "rivals": 3, "converted": 1, "cities_following": 7}})
        self.assertEqual(marks["last"], {
            "turn": 160, "rivals": 2, "converted": 1, "cities_following": 9})

    def test_no_religion_converts_nobody(self):
        marks = self._read(civ6_ladder.religion_marks, [
            self._board(100, rivals=[{"player": 1}])])
        self.assertIsNone(marks["religion"])
        self.assertEqual(marks["at"]["100"]["converted"], 0)

    def test_a_continuation_cannot_date_a_founding_it_opened_after(self):
        marks = self._read(civ6_ladder.religion_marks, [
            self._board(112, founded_religion="RELIGION_BUDDHISM")])
        self.assertEqual(marks["religion"], "RELIGION_BUDDHISM")
        self.assertIsNone(marks["founded_turn"])

    def test_reach_counts_what_the_seat_has_seen_against_what_rivals_hold(self):
        ours = "RELIGION_BUDDHISM"
        rivals = [
            {"player": 1, "public_stats": {"city_count": 6},
             # What we have SEEN of it; a torn entry is not a city.
             "cities": [{"name": "Thebes"}, {"name": "Memphis"}, "torn"]},
            {"player": 2, "public_stats": {"city_count": 9}, "cities": []},
            {"player": 3, "public_stats": {"city_count": 4}},
        ]
        units = [{"kind": "UNIT_APOSTLE", "spread_charges": 3},
                 {"kind": "UNIT_MISSIONARY", "spread_charges": 1},
                 {"kind": "UNIT_GURU", "spread_charges": 0},
                 {"kind": "UNIT_WARRIOR"}]
        cities = [{"name": "Rome", "religion": ours},
                  {"name": "Ostia", "religion": "RELIGION_ISLAM"},
                  {"name": "Cumae"}]
        converted = [dict(city, religion="RELIGION_ISLAM") for city in cities]
        marks = self._read(civ6_ladder.reach_marks, [
            self._board(50, rivals=rivals[:1], cities=cities[:1]),
            self._board(100, founded_religion=ours, rivals=rivals, cities=cities,
                        units=units, faith=283.6),
            # The mark is its first board: a later frame of the window is not it.
            self._board(101, founded_religion=ours, rivals=rivals, cities=cities,
                        units=[], faith=1),
            self._board(160, founded_religion=ours, rivals=rivals, cities=converted,
                        units=[], faith=8881),
        ])
        self.assertEqual(set(marks["at"]), {"50", "100"})
        self.assertEqual(marks["at"]["50"], {
            "turn": 50, "rivals_met": 1, "rival_cities_seen": 2,
            "rival_cities_public": 6, "own_cities": 1,
            # No religion founded yet: not "none of our cities follow it".
            "own_cities_following": None, "faith": None,
            "spreaders": 0, "spread_charges": 0})
        self.assertEqual(marks["at"]["100"], {
            "turn": 100, "rivals_met": 3, "rival_cities_seen": 2,
            "rival_cities_public": 19, "own_cities": 3,
            "own_cities_following": 1, "faith": 283,
            "spreaders": 2, "spread_charges": 4})
        # Every city of ours has left the faith, and the bank is all that grew.
        self.assertEqual(marks["last"], {
            "turn": 160, "rivals_met": 3, "rival_cities_seen": 2,
            "rival_cities_public": 19, "own_cities": 3,
            "own_cities_following": 0, "faith": 8881,
            "spreaders": 0, "spread_charges": 0})

    def test_reach_takes_no_total_from_a_partial_count(self):
        rivals = [{"player": 1, "public_stats": {"city_count": 6},
                   "cities": [{"name": "Thebes"}]},
                  {"player": 2, "public_stats": {"city_count": -1}}]
        mark = self._read(civ6_ladder.reach_marks, [
            self._board(100, rivals=rivals)])["at"]["100"]
        self.assertEqual(mark["rivals_met"], 2)
        self.assertEqual(mark["rival_cities_seen"], 1)
        self.assertIsNone(mark["rival_cities_public"])
        alone = self._read(civ6_ladder.reach_marks, [self._board(100)])["at"]["100"]
        self.assertEqual((alone["rivals_met"], alone["rival_cities_seen"],
                          alone["rival_cities_public"]), (0, 0, 0))

    def test_reach_is_silent_without_the_export_and_rides_the_summary(self):
        self.assertIsNone(self._read(civ6_ladder.reach_marks, [
            {"kind": "state", "turn": 50}]))
        self.assertIn(("reach_marks", civ6_ladder.reach_marks),
                      civ6_ladder.SUMMARY_MARKS)
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [self._board(100)])
            self.assertEqual(
                civ6_ladder.progress_marks(events)["reach_marks"]["last"]["turn"], 100)

    @staticmethod
    def _neighbour(player=1, military=40, state="DIPLO_STATE_UNFRIENDLY", at_war=False,
                   cities=((14, 10),), units=()):
        return {"player": player, "military": military, "diplomatic_state": state,
                "at_war": at_war, "cities": [{"x": x, "y": y} for x, y in cities],
                "units": [dict(unit) for unit in units]}

    def _raid_board(self, turn, rivals, military=90, frame=0, units=None):
        soldiers = [{"kind": "UNIT_WARRIOR", "combat": 20, "x": 10, "y": 10}]
        return self._board(turn, frame=frame, military=military, rivals=rivals,
                           cities=[{"name": "Rome", "x": 8, "y": 10}],
                           units=soldiers if units is None else units)

    def test_raids_count_our_declarations_pillages_and_war_turns(self):
        def order(turn, kind, verb):
            return {"kind": "order_verified", "turn": turn, "order_kind": kind, "verb": verb}

        war = self._neighbour(at_war=True)
        reading = civ6_ladder.raid_reading([
            self._raid_board(30, [self._neighbour(military=200)]),
            order(40, "war", "DECLARE"),
            # Friendship and peace are not wars, and a move is not a pillage.
            order(40, "friendship", "DECLARE_FRIEND"), order(41, "peace", "MAKE_PEACE"),
            order(41, "unit", "MOVE_TO"),
            self._raid_board(41, [war]), self._raid_board(41, [war], frame=1),
            order(42, "unit", "PILLAGE"), order(43, "unit", "PILLAGE"),
            self._raid_board(42, [war]),
            order(90, "war", "DECLARE_GOLDEN_AGE_WAR"),
            self._raid_board(91, [self._neighbour(military=200)]),
        ])
        self.assertEqual(reading, {
            "first": 30, "last": 91, "declared": 2, "first_declared": 40,
            "pillages": 2, "war_turns": 2, "edge_turns": 0, "soft": 0})

    def test_an_edge_turn_is_a_near_neighbour_at_peace_that_is_no_friend(self):
        def turns(*rivals, military=90):
            return civ6_ladder.raid_reading(
                [self._raid_board(50, list(rivals), military=military)])["edge_turns"]

        # 90 against 60 is 1.5 times, six tiles between the cities.
        self.assertEqual(turns(self._neighbour(military=60)), 1)
        self.assertEqual(turns(self._neighbour(military=61)), 0)
        # A power the host could not read is not an edge.
        self.assertEqual(turns(self._neighbour(military=-1)), 0)
        for friend in sorted(civ6_ladder.RAID_FRIEND_STATES):
            self.assertEqual(turns(self._neighbour(military=10, state=friend)), 0)
        # Its only city we have seen is 13 tiles off; and one we have not seen.
        self.assertEqual(turns(self._neighbour(military=10, cities=((21, 10),))), 0)
        self.assertEqual(turns(self._neighbour(military=10, cities=((20, 10),))), 1)
        self.assertEqual(turns(self._neighbour(military=10, cities=())), 0)
        # A turn at war with any major is a war turn, not an edge turn.
        fought = civ6_ladder.raid_reading([self._raid_board(50, [
            self._neighbour(military=10), self._neighbour(player=2, at_war=True)])])
        self.assertEqual((fought["edge_turns"], fought["war_turns"]), (0, 1))
        # Two weak neighbours on one turn are one edge turn.
        self.assertEqual(turns(self._neighbour(military=10), self._neighbour(player=2, military=10)), 1)

    def test_soft_civilians_stand_unescorted_in_reach_at_peace_and_count_once(self):
        def settler(uid, x, y, kind="UNIT_SETTLER"):
            return {"id": uid, "kind": kind, "combat": 0, "x": x, "y": y}

        guard = {"id": 90, "kind": "UNIT_WARRIOR", "combat": 20, "x": 12, "y": 12}

        def soft(theirs, turn=60, at_war=False, **board):
            rival = self._neighbour(military=200, at_war=at_war, units=theirs)
            return civ6_ladder.raid_reading([self._raid_board(turn, [rival], **board)])["soft"]

        self.assertEqual(soft([settler(1, 12, 10)]), 1)
        self.assertEqual(soft([settler(1, 12, 10, kind="UNIT_BUILDER")]), 1)
        self.assertEqual(soft([settler(1, 13, 10)]), 0, "three tiles is out of reach")
        self.assertEqual(soft([settler(1, 12, 11), guard]), 0, "a soldier beside it escorts it")
        self.assertEqual(soft([settler(1, 14, 10)]), 0)
        self.assertEqual(soft([settler(1, 12, 10, kind="UNIT_TRADER")]), 0)
        self.assertEqual(soft([settler(1, 12, 10)], at_war=True), 0)
        self.assertEqual(soft([settler(1, 12, 10)], turn=101), 0)
        # Only a soldier of ours reaches it: a Builder does not, nor one afloat.
        self.assertEqual(soft([settler(1, 12, 10)], units=[
            {"kind": "UNIT_BUILDER", "combat": 0, "x": 11, "y": 10},
            {"kind": "UNIT_WARRIOR", "combat": 20, "embarked": True, "x": 11, "y": 10}]), 0)
        # In its own city it is not in the open.
        in_city = self._neighbour(military=200, cities=((12, 10),), units=[settler(1, 12, 10)])
        self.assertEqual(civ6_ladder.raid_reading([self._raid_board(60, [in_city])])["soft"], 0)
        # One Settler seen on three turns, and a second one, are two.
        walked = [self._raid_board(turn, [self._neighbour(military=200, units=units)])
                  for turn, units in ((60, [settler(1, 12, 10)]), (61, [settler(1, 11, 10)]),
                                      (62, [settler(1, 11, 11), settler(2, 12, 10)]))]
        self.assertEqual(civ6_ladder.raid_reading(walked)["soft"], 2)

    def test_tiles_apart_reads_the_hosts_offset_rows(self):
        apart = civ6_ladder._tiles_apart
        self.assertEqual(apart({"x": 10, "y": 10}, {"x": 12, "y": 10}), 2)
        # An even row's upper neighbours are x-1 and x; an odd row's x and x+1.
        self.assertEqual(apart({"x": 10, "y": 10}, {"x": 9, "y": 11}), 1)
        self.assertEqual(apart({"x": 10, "y": 10}, {"x": 11, "y": 11}), 2)
        self.assertEqual(apart({"x": 10, "y": 11}, {"x": 11, "y": 12}), 1)
        self.assertEqual(apart({"x": 10, "y": 11}, {"x": 9, "y": 12}), 2)
        self.assertIsNone(apart({"x": 10}, {"x": 9, "y": 12}))

    def test_raids_are_silent_without_the_export_and_ride_the_summary(self):
        self.assertIsNone(civ6_ladder.raid_reading([
            {"kind": "state", "turn": 50},
            {"kind": "order_verified", "turn": 50, "order_kind": "unit", "verb": "PILLAGE"}]))
        self.assertIn(("raid_marks", civ6_ladder.raid_marks), civ6_ladder.SUMMARY_MARKS)
        with TemporaryDirectory() as tmp:
            events = self._events(Path(tmp) / "events.jsonl", [self._board(100)])
            self.assertEqual(civ6_ladder.progress_marks(events)["raid_marks"], {
                "first": 100, "last": 100, "declared": 0, "first_declared": None,
                "pillages": 0, "war_turns": 0, "edge_turns": 0, "soft": 0})

    def test_production_goes_to_what_a_city_had_in_hand_at_the_end_of_the_turn(self):
        def city(number, producing, made, **extra):
            return {"id": number, "producing": producing, "yields": {"production": made}, **extra}

        spent = self._read(civ6_ladder.production_spent, [
            self._board(50, cities=[city(1, "UNIT_SETTLER", 10.4)]),
            # Its Settler is done: what the turn's later board shows it was
            # given is where the turn's Production goes.
            self._board(51, cities=[city(1, None, 10), city(2, "DISTRICT_CAMPUS", 5)]),
            self._board(51, frame=1, cities=[city(1, "UNIT_ARCHER", 11), city(2, "DISTRICT_CAMPUS", 5)]),
            # And where no later board shows it, the next turn's does.
            self._board(52, cities=[city(1, "", 12), city(2, "BUILDING_WALLS", 5)]),
            self._board(53, cities=[city(1, "BUILDING_LIBRARY", 12), city(2, "UNIT_TRADER", 5)]),
            # A board from a mod with no yields a city has its Production.
            self._board(100, cities=[{"id": 1, "producing": "UNIT_BUILDER", "production": 20}, city(2, "PROJECT_X", -1)]),
            # Past the span: turn 101 only names what turn 100 left open.
            self._board(101, cities=[city(1, "UNIT_TANK", 90)]),
        ])
        none = dict.fromkeys(civ6_ladder.PRODUCTION_KINDS, 0)
        self.assertEqual(spent, {
            "1": {"turns": 1, **none, "settler": 10},
            "51": {"turns": 4, **none, "army": 10, "district": 5, "building": 24, "walls": 5, "builder": 20, "other": 5}})
        kind = civ6_ladder._production_kind
        self.assertEqual([kind(item) for item in ("DISTRICT_AQUEDUCT", "BUILDING_PYRAMIDS", "BUILDING_CASTLE", "UNIT_SCOUT", "UNIT_KNIGHT", None)],
                         ["district", "building", "walls", "other", "army", "other"])
        self.assertIsNone(civ6_ladder.production_reading([self._board(60)]))
        self.assertIn(("production_spent", civ6_ladder.production_spent), civ6_ladder.SUMMARY_MARKS)

    def test_diplo_wonders_date_the_offer_the_start_and_the_build(self):
        statue, mahabodhi = "BUILDING_STATUE_LIBERTY", "BUILDING_MAHABODHI_TEMPLE"

        def city(name, offers=(), producing=None, wonders=()):
            return {"name": name, "producing": producing,
                    "buildable": [{"t": "BUILDING_MONUMENT"}, *({"t": w} for w in offers)],
                    "wonders": [{"type": w, "x": 1, "y": 2} for w in wonders]}

        marks = self._read(civ6_ladder.diplo_wonder_marks, [
            # A board from a mod that predates `buildable` is not read.
            self._board(110, cities=[{"name": "Rome", "wonders": []}]),
            self._board(120, cities=[city("Rome"), city("Ostia", offers=[mahabodhi])],
                        dvp=6, rivals=[{"player": 1, "dvp": 4}, {"player": 2, "dvp": -1}]),
            self._board(130, cities=[city("Rome", offers=[statue]), city("Ostia")]),
            # A board that lists none of it is a gap, not the end, when the
            # wonder comes back.
            self._board(131, cities=[city("Rome"), city("Ostia")]),
            self._board(140, cities=[city("Rome", producing=statue), city("Ostia")]),
            self._board(152, cities=[city("Rome", wonders=[statue]), city("Ostia")],
                        dvp=22, rivals=[{"player": 1, "dvp": 13}]),
        ])
        self.assertEqual((marks["first"], marks["last"]), (120, 152))
        self.assertEqual((marks["dvp"], marks["rival_dvp"]), (22, 13))
        self.assertEqual(marks["statue_of_liberty"],
                         {"offered": 130, "started": 140, "built": 152, "withdrawn": None})
        # Offered once, then gone from every city: a rival built it.
        self.assertEqual(marks["mahabodhi_temple"],
                         {"offered": 120, "started": None, "built": None, "withdrawn": 130})
        self.assertEqual(marks["potala_palace"],
                         {"offered": None, "started": None, "built": None, "withdrawn": None})

    def test_diplo_wonders_are_silent_without_the_export_and_ride_the_summary(self):
        self.assertIsNone(self._read(civ6_ladder.diplo_wonder_marks, [self._board(100)]))
        self.assertIn(("diplo_wonder_marks", civ6_ladder.diplo_wonder_marks),
                      civ6_ladder.SUMMARY_MARKS)

    def test_conquest_counts_only_a_major_s_capital_as_a_capital(self):
        cities = [
            {"name": "Rome", "original_owner": 0, "original_capital": True},
            {"name": "Babylon", "original_owner": 1, "original_capital": True},
            {"name": "Rapiqum", "original_owner": 1, "original_capital": False},
            {"name": "Hunza", "original_owner": 10, "original_capital": True},
        ]
        marks = self._read(civ6_ladder.conquest_marks, [
            {"kind": "seat", "local_player": 0},
            self._board(100, cities=cities[:1], rivals=[{"player": 1}]),
            self._board(150, cities=cities, rivals=[{"player": 1}],
                        minors=[{"player": 10}]),
        ])
        self.assertEqual(marks["at"]["100"],
                         {"turn": 100, "capitals": 0, "cities": 0})
        self.assertEqual(marks["at"]["150"],
                         {"turn": 150, "capitals": 1, "cities": 3})
        self.assertEqual(marks["last"], marks["at"]["150"])

    def test_conquest_needs_to_know_who_we_are(self):
        self.assertIsNone(self._read(civ6_ladder.conquest_marks, [self._board(100)]))

    def test_a_reading_that_fails_costs_only_itself(self):
        """Every summary path calls this, and a surprise must not lose the row."""
        def broken(_path):
            raise KeyError("surprise")
        with patch.object(civ6_ladder, "PROGRESS_MARKS", (
                ("economy_marks", civ6_ladder.economy_marks),
                ("religion_marks", broken))), \
                patch.object(civ6_ladder, "SUMMARY_MARKS", (("clock_margin", broken),)):
            marks = self._read(civ6_ladder.progress_marks, [self._board(50)])
        self.assertEqual(set(marks), {"economy_marks"})

    def test_the_row_carries_them_and_an_old_summary_reads_none(self):
        entry = civ6_ladder.entry_from({
            "tag": "civvis-s", "economy_marks": {"50": {"cities": 3}},
            "religion_marks": {"religion": "RELIGION_X"},
            "conquest_marks": {"at": {}},
        })
        self.assertEqual(entry["economy_marks"], {"50": {"cities": 3}})
        self.assertEqual(entry["religion_marks"], {"religion": "RELIGION_X"})
        self.assertEqual(entry["conquest_marks"], {"at": {}})
        old = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        for field, _ in civ6_ladder.PROGRESS_MARKS:
            self.assertIsNone(old[field], field)

    def test_every_path_that_writes_a_summary_carries_them(self):
        """Including the shutdown hook, which ends most Emperor games."""
        log = Path("no-such-run/events.jsonl")
        with patch.object(civ6_ladder, "progress_marks", return_value={"economy_marks": 1}) as read:
            self.assertEqual(civ6_ladder.game_marks(log), {"economy_marks": 1})
            self.assertEqual(civ6_ladder.run_facts(log.parent), {"economy_marks": 1})
        self.assertEqual(read.call_args_list, [call(log), call(log)])


# ⚠⚠ AT THE END, AND IT HAS TO STAY THERE. This guard used to sit two thirds
# of the way up the file. Run under `unittest discover` -- which is what CI
# does -- the module is imported, the guard never fires, and every class is
# collected; run DIRECTLY as `python3 tools/test_civ6_ladder.py` it called
# `unittest.main()` before the remaining classes had been defined, exited on
# their behalf, and reported `Ran 21 tests ... OK` for a file that holds 170.
# A local validation of the research-gap and culture-clock rows was therefore
# a green that had tested neither.
if __name__ == "__main__":
    unittest.main()


class TheSummaryCarriesTheOpeningBuilds(unittest.TestCase):
    """Operator 2026-11-23: "add a tree for the early build order win rates
    for deity games. meaning, when scout was built first, what percentage of
    those games won?" The site reads each game's opening off its summary.
    And 2026-11-24: "capital cant make a settler first - needs 2 pop",
    "holy site cant be first either as we dont have the tech": a step is
    what the capital finished, or what it dropped unfinished, marked."""

    CAPITAL = 65536
    #: What the capital can build, with each item's cost.
    COSTS = {"UNIT_SCOUT": 15, "UNIT_BUILDER": 25, "UNIT_SETTLER": 40,
             "UNIT_SLINGER": 17, "UNIT_ARCHER": 30, "BUILDING_WALLS": 40,
             "PROJECT_ENHANCE_DISTRICT_HOLY_SITE": 16}
    HASHES = {name: 1000 + at for at, name in enumerate(COSTS)}
    DROPPED = civ6_ladder.BUILD_DROPPED

    def _frame(self, turn, making=None, progress=0, turns=3, units=(),
               buildings=("BUILDING_PALACE",), started=None, frame=0):
        """One board: the capital at (10, 10) producing `making`, `units` as
        (id, kind) on the capital or (id, kind, x, y), and `started` the
        progress an item it is not producing was left with."""
        left = dict(started or {})
        if making:
            left[making] = progress
        city = {
            "id": self.CAPITAL, "capital": True, "x": 10, "y": 10,
            "producing_hash": self.HASHES[making] if making else 0,
            "production_cost": self.COSTS[making] if making else -1,
            "production_progress": progress if making else -1,
            "production_turns": turns if making else -1,
            "buildings": list(buildings), "districts": [], "wonders": [],
            "buildable": [{"t": name, "c": cost, "pr": left.get(name, 0)}
                          for name, cost in self.COSTS.items()
                          if name not in buildings],
        }
        return {"kind": "state", "turn": turn, "frame": frame, "cities": [city],
                "units": [{"id": unit[0], "kind": unit[1],
                           "x": unit[2] if len(unit) > 2 else 10,
                           "y": unit[3] if len(unit) > 2 else 10}
                          for unit in units]}

    WARRIOR = (1, "UNIT_WARRIOR")

    def test_a_build_is_what_the_capital_finished_not_what_it_was_told(self):
        scout, slinger = (2, "UNIT_SCOUT"), (3, "UNIT_SLINGER")
        builds = civ6_ladder.opening_builds([
            {"kind": "state", "turn": 1, "cities": [], "units": [
                {"id": 0, "kind": "UNIT_SETTLER", "x": 10, "y": 10}]},
            self._frame(1, units=[self.WARRIOR], frame=1),
            self._frame(2, "UNIT_SCOUT", 4, units=[self.WARRIOR]),
            self._frame(3, "UNIT_SCOUT", 11, turns=1, units=[self.WARRIOR]),
            # The Scout stands on the capital and the city is idle.
            self._frame(4, units=[self.WARRIOR, scout]),
            self._frame(4, "UNIT_BUILDER", 0, units=[self.WARRIOR, scout], frame=1),
            self._frame(6, "UNIT_BUILDER", 17, turns=2, units=[self.WARRIOR, scout]),
            # The seat changed its mind after the turn's last frame: the
            # Builder, 17 into it, was dropped for a Slinger, which then
            # gained production. The Builder was ordered and never built.
            self._frame(7, "UNIT_SLINGER", 7, units=[self.WARRIOR, scout],
                        started={"UNIT_BUILDER": 17}),
            self._frame(8, "UNIT_SLINGER", 14, turns=1, units=[self.WARRIOR, scout],
                        started={"UNIT_BUILDER": 17}),
            self._frame(9, units=[self.WARRIOR, scout, slinger],
                        started={"UNIT_BUILDER": 17}),
            self._frame(9, "BUILDING_WALLS", 0, units=[self.WARRIOR, scout, slinger],
                        frame=1, started={"UNIT_BUILDER": 17}),
            self._frame(12, "BUILDING_WALLS", 36, turns=1,
                        units=[self.WARRIOR, scout, slinger]),
            self._frame(13, units=[self.WARRIOR, scout, slinger],
                        buildings=("BUILDING_PALACE", "BUILDING_WALLS")),
        ])
        self.assertEqual(builds, [
            ["UNIT_SCOUT", 4], ["UNIT_BUILDER", 7, self.DROPPED],
            ["UNIT_SLINGER", 9], ["BUILDING_WALLS", 13]])

    def test_the_build_is_the_item_in_production_among_what_arrived(self):
        """A pantheon's free Builder lands on the capital the turn a Settler
        finishes there, an upgraded Slinger is a new Archer in the city, and
        a great person arrives at it (civvis-20261121T064317Z,
        civvis-20261031T005343Z)."""
        builds = civ6_ladder.opening_builds([
            self._frame(1, "UNIT_SETTLER", 0, units=[self.WARRIOR]),
            self._frame(2, "UNIT_SETTLER", 37, turns=1, units=[self.WARRIOR]),
            self._frame(3, units=[self.WARRIOR, (5, "UNIT_BUILDER"), (6, "UNIT_SETTLER")]),
            self._frame(3, "UNIT_SLINGER", 0, frame=1,
                        units=[self.WARRIOR, (5, "UNIT_BUILDER"), (6, "UNIT_SETTLER")]),
            self._frame(4, "UNIT_SLINGER", 14, turns=1,
                        units=[self.WARRIOR, (5, "UNIT_BUILDER"), (6, "UNIT_SETTLER")]),
            # The Slinger came out beside the city; the Archer on the centre
            # is the garrison, upgraded.
            self._frame(5, units=[(7, "UNIT_ARCHER"), (5, "UNIT_BUILDER"),
                                  (6, "UNIT_SETTLER"), (8, "UNIT_SLINGER", 11, 10)]),
            self._frame(5, "UNIT_SCOUT", 0, frame=1, units=[
                (7, "UNIT_ARCHER"), (5, "UNIT_BUILDER"), (6, "UNIT_SETTLER"),
                (8, "UNIT_SLINGER", 11, 10)]),
            self._frame(6, "UNIT_SCOUT", 7, units=[
                (7, "UNIT_ARCHER"), (5, "UNIT_BUILDER"), (6, "UNIT_SETTLER"),
                (8, "UNIT_SLINGER", 11, 10)]),
            # A change of item and a general arriving: the Scout was dropped
            # for a Builder, and nothing was built.
            self._frame(7, "UNIT_BUILDER", 7, started={"UNIT_SCOUT": 7}, units=[
                (7, "UNIT_ARCHER"), (5, "UNIT_BUILDER"), (6, "UNIT_SETTLER"),
                (8, "UNIT_SLINGER", 11, 10), (9, "UNIT_GREAT_GENERAL")]),
        ])
        self.assertEqual(builds, [["UNIT_SETTLER", 3], ["UNIT_SLINGER", 5],
                                  ["UNIT_SCOUT", 7, self.DROPPED]])

    def test_a_dropped_opener_is_a_step_of_its_own(self):
        """The two the operator caught: a Settler first (civvis-20261104T230237Z:
        a Scout at 6 of 15 dropped at pop 2 for a Settler, which finished
        first) and a Holy Site first (civvis-20261120T125019Z). The order
        opens with what the capital took up on turn 1, dropped."""
        settler = (4, "UNIT_SETTLER")
        builds = civ6_ladder.opening_builds([
            self._frame(1, units=[self.WARRIOR]),
            self._frame(2, "UNIT_SCOUT", 3, units=[self.WARRIOR]),
            self._frame(4, "UNIT_SCOUT", 6, units=[self.WARRIOR]),
            self._frame(4, "UNIT_SETTLER", 0, frame=1, units=[self.WARRIOR],
                        started={"UNIT_SCOUT": 6}),
            self._frame(5, "UNIT_SETTLER", 3, units=[self.WARRIOR],
                        started={"UNIT_SCOUT": 6}),
            self._frame(12, "UNIT_SETTLER", 39, turns=1, units=[self.WARRIOR],
                        started={"UNIT_SCOUT": 6}),
            self._frame(13, units=[self.WARRIOR, settler], started={"UNIT_SCOUT": 6}),
        ])
        self.assertEqual(builds, [["UNIT_SCOUT", 4, self.DROPPED],
                                  ["UNIT_SETTLER", 13]])

    def test_back_to_an_item_before_another_gains_is_no_drop(self):
        """A change of mind within one turn: nothing else was produced."""
        scout = (4, "UNIT_SCOUT")
        builds = civ6_ladder.opening_builds([
            self._frame(1, units=[self.WARRIOR]),
            self._frame(4, "UNIT_SCOUT", 6, units=[self.WARRIOR]),
            self._frame(4, "UNIT_SLINGER", 0, frame=1, units=[self.WARRIOR],
                        started={"UNIT_SCOUT": 6}),
            self._frame(4, "UNIT_SCOUT", 6, frame=2, units=[self.WARRIOR]),
            self._frame(5, "UNIT_SCOUT", 10, turns=1, units=[self.WARRIOR]),
            self._frame(6, units=[self.WARRIOR, scout]),
        ])
        self.assertEqual(builds, [["UNIT_SCOUT", 6]])

    def test_a_finish_after_the_turns_first_board_is_a_build(self):
        """The turn's processing can land after the turn's first board, which
        still shows the turn before: civvis-20261107T234517Z's Slinger, 15 of
        17 on board 0 of turn 8, standing on board 1."""
        slinger = (4, "UNIT_SLINGER")
        builds = civ6_ladder.opening_builds([
            self._frame(1, units=[self.WARRIOR]),
            self._frame(7, "UNIT_SLINGER", 11, turns=2, units=[self.WARRIOR]),
            self._frame(8, "UNIT_SLINGER", 15, turns=1, units=[self.WARRIOR]),
            self._frame(8, units=[self.WARRIOR, slinger], frame=1),
            self._frame(8, "UNIT_SETTLER", 0, units=[self.WARRIOR, slinger], frame=2),
            self._frame(9, "UNIT_SETTLER", 4, units=[self.WARRIOR, slinger]),
        ])
        self.assertEqual(builds, [["UNIT_SLINGER", 8]])

    def test_a_build_on_a_turns_second_board_is_read(self):
        """Operator 2026-11-23, of Settler-first openings: "i dont think the
        should be possible so please investigate". A turn's first board is
        often the last turn's production over again; the item comes out on
        the turn's second board (civvis-20261120T031624Z: a Scout at 10 of 15
        on turn 3 and on turn 4's first board, idle beside a new Scout on
        turn 4's second). Read across turns alone, the game opened with the
        Settler after it."""
        scout = (2, "UNIT_SCOUT")
        frames = [
            self._frame(1, units=[self.WARRIOR], frame=1),
            self._frame(2, "UNIT_SCOUT", 5, units=[self.WARRIOR]),
            self._frame(3, "UNIT_SCOUT", 10, turns=1, units=[self.WARRIOR]),
            self._frame(4, "UNIT_SCOUT", 10, turns=1, units=[self.WARRIOR]),
            self._frame(4, units=[self.WARRIOR, scout], frame=1),
            self._frame(4, "UNIT_SETTLER", 0, units=[self.WARRIOR, scout], frame=2),
            self._frame(9, "UNIT_SETTLER", 37, turns=1, units=[self.WARRIOR, scout]),
            self._frame(10, units=[self.WARRIOR, scout, (3, "UNIT_SETTLER")]),
        ]
        self.assertEqual(civ6_ladder.opening_builds(frames), [["UNIT_SCOUT", 4], ["UNIT_SETTLER", 10]])

    def test_between_two_boards_of_a_turn_what_arrives_with_the_progress_kept_is_not_a_build(self):
        """Between two boards of one turn a chop can finish an item, but a
        unit that arrives while the capital keeps its progress was not built
        there, a turn from done or not: the free Settler of the Religious
        Settlements pantheon on the capital as its own stood at 18 of 40
        (civvis-20261120T125019Z), and at 38 of 40 a turn from done
        (civvis-20261119T021649Z). The seat moved to Walls: the Settler was
        dropped."""
        frames = [
            self._frame(1, units=[self.WARRIOR], frame=1),
            self._frame(7, "UNIT_SETTLER", 14, turns=7, units=[self.WARRIOR]),
            self._frame(8, "UNIT_SETTLER", 18, turns=6, units=[self.WARRIOR]),
            self._frame(8, "BUILDING_WALLS", 0, frame=1, started={"UNIT_SETTLER": 18},
                        units=[self.WARRIOR, (4, "UNIT_SETTLER")]),
            self._frame(9, "BUILDING_WALLS", 6, started={"UNIT_SETTLER": 18},
                        units=[self.WARRIOR, (4, "UNIT_SETTLER")]),
        ]
        self.assertEqual(civ6_ladder.opening_builds(frames), [["UNIT_SETTLER", 8, self.DROPPED]])
        # A turn from done, the progress kept all the same: not built.
        frames[2] = self._frame(8, "UNIT_SETTLER", 38, turns=1, units=[self.WARRIOR])
        for later in (3, 4):
            frames[later] = self._frame(frames[later]["turn"], "BUILDING_WALLS", 6 * (later - 3),
                                        frame=frames[later]["frame"], started={"UNIT_SETTLER": 38},
                                        units=[self.WARRIOR, (4, "UNIT_SETTLER")])
        self.assertEqual(civ6_ladder.opening_builds(frames), [["UNIT_SETTLER", 8, self.DROPPED]])
        # The progress gone with it: it came out between the two boards.
        for later in (3, 4):
            frames[later] = self._frame(frames[later]["turn"], "BUILDING_WALLS", 6 * (later - 3),
                                        frame=frames[later]["frame"],
                                        units=[self.WARRIOR, (4, "UNIT_SETTLER")])
        self.assertEqual(civ6_ladder.opening_builds(frames), [["UNIT_SETTLER", 8]])

    def test_a_chop_finishes_an_item_mid_turn(self):
        """A Builder's harvest finishes the item at once, its board having
        given it two turns more (civvis-20261104T213449Z turn 16): the
        progress toward it goes, the next item gets what is left over."""
        settler = (4, "UNIT_SETTLER")
        builds = civ6_ladder.opening_builds([
            self._frame(1, units=[self.WARRIOR]),
            self._frame(16, "UNIT_SETTLER", 33, turns=2, units=[self.WARRIOR]),
            self._frame(16, "UNIT_SLINGER", 4, frame=1, units=[self.WARRIOR, settler]),
            self._frame(17, "UNIT_SLINGER", 9, units=[self.WARRIOR, settler]),
        ])
        self.assertEqual(builds, [["UNIT_SETTLER", 16]])

    def test_a_pantheons_free_unit_is_not_a_build(self):
        """Religious Settlements hands over a Settler while the capital's own
        stands at 38 of 40; the seat drops it, and the list of buildables
        keeps the 38 (civvis-20261119T021649Z)."""
        free = (5, "UNIT_SETTLER")
        builds = civ6_ladder.opening_builds([
            self._frame(1, units=[self.WARRIOR]),
            self._frame(3, "UNIT_SETTLER", 6, units=[self.WARRIOR]),
            self._frame(8, "UNIT_SETTLER", 38, turns=1, units=[self.WARRIOR]),
            self._frame(8, "UNIT_SLINGER", 0, frame=1, units=[self.WARRIOR, free],
                        started={"UNIT_SETTLER": 38}),
            self._frame(9, "UNIT_SLINGER", 8, units=[self.WARRIOR, (5, "UNIT_SETTLER", 8, 10)],
                        started={"UNIT_SETTLER": 38}),
        ])
        self.assertEqual(builds, [["UNIT_SETTLER", 8, self.DROPPED]])

    def test_a_project_is_a_step(self):
        """A project leaves nothing standing: its progress going is its finish."""
        builds = civ6_ladder.opening_builds([
            self._frame(1, units=[self.WARRIOR]),
            self._frame(9, "PROJECT_ENHANCE_DISTRICT_HOLY_SITE", 5, units=[self.WARRIOR]),
            self._frame(10, "PROJECT_ENHANCE_DISTRICT_HOLY_SITE", 13, turns=1, units=[self.WARRIOR]),
            self._frame(11, units=[self.WARRIOR]),
            self._frame(11, "UNIT_SLINGER", 0, frame=1, units=[self.WARRIOR]),
        ])
        self.assertEqual(builds, [["PROJECT_ENHANCE_DISTRICT_HOLY_SITE", 11]])

    def test_a_purchase_is_not_a_build(self):
        """Walls bought mid-turn stand as if built; the `order_verified` line
        of the purchase follows the next turn's first board, so the step is
        settled once that turn's orders are verified."""
        walled = ("BUILDING_PALACE", "BUILDING_WALLS")
        frames = [
            self._frame(1, "BUILDING_WALLS", 0, units=[self.WARRIOR]),
            self._frame(2, "BUILDING_WALLS", 12, units=[self.WARRIOR]),
            self._frame(2, units=[self.WARRIOR], buildings=walled, frame=1),
            self._frame(3, "UNIT_SCOUT", 5, units=[self.WARRIOR], buildings=walled),
        ]
        bought = {"kind": "order_verified", "order_kind": "purchase",
                  "subject": self.CAPITAL, "turn": 2, "verb": "BUILDING_WALLS"}
        verified = {"kind": "turn_verified", "turn": 2}
        after = self._frame(4, "UNIT_SCOUT", 10, units=[self.WARRIOR], buildings=walled)
        self.assertEqual(civ6_ladder.opening_builds([*frames, bought, verified, after]), [])
        # The same boards with no purchase on record: a chop finished them.
        self.assertEqual(civ6_ladder.opening_builds([*frames, verified, after]),
                         [["BUILDING_WALLS", 2]])

    def test_a_unit_that_arrives_while_the_capital_keeps_its_progress_is_not_its_build(self):
        """Bought after the turn's last frame, or handed over, a Builder
        stands on the capital while its own Builder keeps its 7: dropped
        for a Settler, not built."""
        bought = {"kind": "order_verified", "order_kind": "purchase",
                  "subject": self.CAPITAL, "turn": 2, "verb": "UNIT_BUILDER"}
        frames = [
            self._frame(1, "UNIT_BUILDER", 0, units=[self.WARRIOR]),
            self._frame(2, "UNIT_BUILDER", 7, turns=3, units=[self.WARRIOR]),
            self._frame(3, "UNIT_SETTLER", 7, started={"UNIT_BUILDER": 7},
                        units=[self.WARRIOR, (4, "UNIT_BUILDER")]),
        ]
        after = self._frame(4, "UNIT_SETTLER", 14, started={"UNIT_BUILDER": 7},
                            units=[self.WARRIOR, (4, "UNIT_BUILDER")])
        for events in ([*frames, bought, after], [*frames, after]):
            self.assertEqual(civ6_ladder.opening_builds(events),
                             [["UNIT_BUILDER", 3, self.DROPPED]])

    def test_a_unit_far_from_the_capital_or_seen_before_is_not_its_build(self):
        scout = (2, "UNIT_SCOUT", 30, 30)
        builds = civ6_ladder.opening_builds([
            self._frame(1, "UNIT_SCOUT", 0, units=[self.WARRIOR, scout]),
            self._frame(2, "UNIT_SCOUT", 11, turns=1, units=[self.WARRIOR, scout]),
            # The item was dropped for another; the Scouts on the board are
            # the one we had and one a village gave, far away.
            self._frame(3, "UNIT_SLINGER", 5, started={"UNIT_SCOUT": 11},
                        units=[self.WARRIOR, scout, (3, "UNIT_SCOUT", 40, 12)]),
        ])
        self.assertEqual(builds, [["UNIT_SCOUT", 3, self.DROPPED]])

    def test_the_board_names_what_it_is_producing(self):
        """A board carries the item by name (`producing`) as well as by hash;
        the name stands where two items of one cost and progress fit."""
        city = {"producing_hash": 5, "producing": "UNIT_SLINGER", "production_cost": 30, "production_progress": 0,
                "buildable": [{"t": "UNIT_ARCHER", "c": 30, "pr": 0}, {"t": "UNIT_SLINGER", "c": 30, "pr": 0}]}
        self.assertEqual(civ6_ladder._producing(city), "UNIT_SLINGER")
        del city["producing"]
        self.assertIsNone(civ6_ladder._producing(city))
        city["buildable"].pop(0)
        self.assertEqual(civ6_ladder._producing(city), "UNIT_SLINGER")
        self.assertIsNone(civ6_ladder._producing({**city, "producing_hash": 0, "producing": "UNIT_SLINGER"}))

    def test_a_log_that_opens_mid_game_has_no_opening(self):
        """A game reloaded from a save: its opening is in an earlier run."""
        self.assertIsNone(civ6_ladder.opening_builds([
            self._frame(140, "UNIT_SCOUT", 11, turns=1, units=[self.WARRIOR]),
            self._frame(141, units=[self.WARRIOR, (2, "UNIT_SCOUT")]),
        ]))
        self.assertEqual(civ6_ladder.opening_builds([]), [])

    def test_the_reading_stops_at_the_limit_and_with_the_capital(self):
        frames, units = [], [self.WARRIOR]
        for at in range(6):
            frames.append(self._frame(2 * at + 1, "UNIT_SCOUT", 11, turns=1, units=list(units)))
            units.append((10 + at, "UNIT_SCOUT"))
            frames.append(self._frame(2 * at + 2, units=list(units)))
        self.assertEqual(civ6_ladder.opening_builds(frames, limit=3),
                         [["UNIT_SCOUT", 2], ["UNIT_SCOUT", 4], ["UNIT_SCOUT", 6]])
        lost = [frames[0], frames[1],
                {"kind": "state", "turn": 3, "cities": [], "units": []},
                *frames[2:]]
        self.assertEqual(civ6_ladder.opening_builds(lost), [["UNIT_SCOUT", 2]])

    def test_every_summary_carries_it_and_the_ladder_row_does_not(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_text("".join(json.dumps(record) + "\n" for record in [
                self._frame(1, "UNIT_SCOUT", 11, turns=1, units=[self.WARRIOR]),
                self._frame(2, units=[self.WARRIOR, (2, "UNIT_SCOUT")]),
            ]), encoding="utf-8")
            self.assertEqual(civ6_ladder.build_order(path), [["UNIT_SCOUT", 2]])
            marks = civ6_ladder.progress_marks(path)
        self.assertEqual(marks["build_order"], [["UNIT_SCOUT", 2]])
        # How it was read, so a reading another way is read again.
        self.assertEqual(marks["build_order_reading"], civ6_ladder.BUILD_ORDER_READING)
        self.assertIn(("build_order", civ6_ladder.build_order), civ6_ladder.SUMMARY_MARKS)
        self.assertNotIn("build_order", dict(civ6_ladder.PROGRESS_MARKS))
        for field in ("build_order", "build_order_reading"):
            self.assertNotIn(field, civ6_ladder.entry_from(
                {"tag": "civvis-s", "build_order": [["UNIT_SCOUT", 2]],
                 "build_order_reading": civ6_ladder.BUILD_ORDER_READING}))


class TheSummaryCarriesTheCitiesAndTheFaith(unittest.TestCase):
    """Operator 2026-11-23: "a 2nd city down vs win rate graph ... and 3rd
    city down turn win rate"; "a win rate for each pantheon belief and a win
    rate for each religion first belief". Civ Analytics reads them off each
    run's summary."""

    def test_the_cities_founded_the_pantheon_and_the_religion(self):
        events = [
            {"kind": "seat", "local_player": 0},
            {"kind": "found", "turn": 1, "x": 7, "y": 24},
            {"kind": "order_failed", "order_kind": "pantheon", "turn": 17, "verb": "BELIEF_RELIGIOUS_SETTLEMENTS"},
            {"kind": "order_verified", "order_kind": "pantheon", "turn": 18, "verb": "BELIEF_DIVINE_SPARK"},
            {"kind": "found", "turn": 12, "x": 7, "y": 20},
            # A rival's founding is not ours.
            {"kind": "religion_founded", "player": 5, "turn": 19, "religion": "RELIGION_SHINTO",
             "founder": "BELIEF_PILGRIMAGE", "follower": "BELIEF_CHORAL_MUSIC"},
            {"kind": "religion_founded", "player": 0, "turn": 20, "religion": "RELIGION_BUDDHISM",
             "founder": "BELIEF_TITHE", "follower": "BELIEF_WORK_ETHIC", "requested_turn": 19},
            {"kind": "order_verified", "order_kind": "religion", "turn": 20, "verb": "BELIEF_WORK_ETHIC,BELIEF_TITHE"},
            # The same city told twice is one city.
            {"kind": "found", "turn": 12, "x": 7, "y": 20},
            {"kind": "found", "turn": 65, "x": 6, "y": 28},
        ]
        self.assertEqual(civ6_ladder.founding_reading(events), {
            "cities": [1, 12, 65],
            "pantheon": "BELIEF_DIVINE_SPARK",
            "religion": {"turn": 20, "religion": "RELIGION_BUDDHISM", "founder": "BELIEF_TITHE", "follower": "BELIEF_WORK_ETHIC"},
        })

    def test_a_log_from_before_the_founding_line_reads_the_order(self):
        """The verified `religion` order names the follower belief, then the
        founder."""
        events = [{"kind": "found", "turn": 1, "x": 1, "y": 1},
                  {"kind": "order_verified", "order_kind": "religion", "turn": 58, "verb": "BELIEF_WORK_ETHIC,BELIEF_TITHE"}]
        self.assertEqual(civ6_ladder.founding_reading(events)["religion"],
                         {"turn": 58, "religion": None, "founder": "BELIEF_TITHE", "follower": "BELIEF_WORK_ETHIC"})
        no_faith = civ6_ladder.founding_reading([{"kind": "found", "turn": 1, "x": 1, "y": 1}])
        self.assertEqual(no_faith, {"cities": [1], "pantheon": None, "religion": None})
        self.assertIsNone(civ6_ladder.founding_reading([{"kind": "state", "turn": 1}]))

    def test_every_summary_carries_it_and_the_ladder_row_does_not(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_text("".join(json.dumps(record) + "\n" for record in [
                {"kind": "found", "turn": 1, "x": 3, "y": 3},
                {"kind": "found", "turn": 14, "x": 3, "y": 7},
            ]), encoding="utf-8")
            marks = civ6_ladder.progress_marks(path)
        self.assertEqual(marks["founding_marks"], {"cities": [1, 14], "pantheon": None, "religion": None})
        self.assertIn(("founding_marks", civ6_ladder.founding_marks), civ6_ladder.SUMMARY_MARKS)
        self.assertNotIn("founding_marks", dict(civ6_ladder.PROGRESS_MARKS))
        self.assertNotIn("founding_marks", civ6_ladder.entry_from({"tag": "civvis-s", "founding_marks": {"cities": [1]}}))


class TheSummaryCarriesThePolicyCardsAndTechs(unittest.TestCase):
    """Operator 2026-12-03: "add a graph to civ analytics on policy cards
    (maybe bucketed to every 5-10 turns) by win rate descending"; "add a
    ranking of the techs in the tree most accelerate too". The site reads
    the cards slotted turn by turn and the turn each tech was ours off the
    run's summary; this is how they are read off the boards."""

    @staticmethod
    def _board(turn, techs, policies=None, frame=0, offered=None):
        board = {"kind": "state", "turn": turn, "frame": frame, "techs": techs,
                 # A rival's techs are not ours.
                 "rivals": [{"techs": ["TECH_SAILING"]}]}
        if offered is not None:
            board["available_policies"] = offered
        if policies is not None:
            board["policies"] = policies
        return board

    def test_a_card_in_play_is_a_run_of_turns_and_a_tech_its_first_board(self):
        events = [
            {"kind": "seat", "local_player": 0},
            self._board(1, []),
            self._board(5, ["TECH_MINING"], []),
            self._board(9, ["TECH_MINING"], []),
            # Slotted on turn 9, in the turn's later board.
            self._board(9, ["TECH_MINING"], ["POLICY_GOD_KING", "POLICY_DISCIPLINE"], frame=1),
            {"kind": "policy_deck_readback", "turn": 10, "actual": ["POLICY_GOD_KING"]},
            self._board(10, ["TECH_MINING", "TECH_POTTERY"], ["POLICY_GOD_KING", "POLICY_DISCIPLINE"]),
            # No board for turns 11 and 12: the cards' runs do not break.
            self._board(13, ["TECH_MINING", "TECH_POTTERY"], ["POLICY_URBAN_PLANNING", "POLICY_DISCIPLINE"]),
            # A reload plays turn 13 over: nothing is counted twice.
            self._board(13, ["TECH_MINING", "TECH_POTTERY"], ["POLICY_URBAN_PLANNING", "POLICY_DISCIPLINE"]),
            self._board(14, ["TECH_MINING", "TECH_POTTERY", "TECH_ARCHERY"], ["POLICY_GOD_KING"]),
            "not a board",
            {"kind": "state", "turn": "15", "techs": ["TECH_WRITING"]},
        ]
        self.assertEqual(civ6_ladder.policy_tech_reading(events), {
            "first": 1,
            "last": 14,
            "techs": {"TECH_MINING": 5, "TECH_POTTERY": 10, "TECH_ARCHERY": 14},
            "policies": {
                "POLICY_DISCIPLINE": [[9, 13]],
                # Out on turn 13 and back on 14: two runs.
                "POLICY_GOD_KING": [[9, 10], [14, 14]],
                "POLICY_URBAN_PLANNING": [[13, 13]],
            },
            "offers": None,
        })

    def test_a_card_on_offer_is_a_run_of_turns_too(self):
        reading = civ6_ladder.policy_tech_reading([
            self._board(1, [], [], offered=[]),
            self._board(9, [], ["POLICY_SURVEY"], offered=["POLICY_SURVEY", "POLICY_AGOGE"]),
            self._board(12, [], ["POLICY_SURVEY"], offered=["POLICY_SURVEY", "POLICY_AGOGE"]),
            # Its upgrade came: Agoge is on offer no more.
            self._board(13, [], ["POLICY_SURVEY"], offered=["POLICY_SURVEY"]),
        ])
        self.assertEqual(reading["policies"], {"POLICY_SURVEY": [[9, 13]]})
        self.assertEqual(reading["offers"], {"POLICY_AGOGE": [[9, 12]], "POLICY_SURVEY": [[9, 13]]})

    def test_boards_without_the_slots_read_no_cards_and_no_boards_nothing(self):
        reading = civ6_ladder.policy_tech_reading([self._board(3, ["TECH_POTTERY"])])
        self.assertEqual(reading, {"first": 3, "last": 3, "techs": {"TECH_POTTERY": 3}, "policies": None, "offers": None})
        self.assertIsNone(civ6_ladder.policy_tech_reading([{"kind": "found", "turn": 1}, {"kind": "state", "turn": 2}]))

    def test_every_summary_carries_it_and_the_ladder_row_does_not(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_text("".join(json.dumps(record) + "\n" for record in [
                self._board(1, [], []),
                self._board(2, ["TECH_MINING"], ["POLICY_DISCIPLINE"], offered=["POLICY_DISCIPLINE"]),
            ]), encoding="utf-8")
            marks = civ6_ladder.progress_marks(path)
        self.assertEqual(marks["policy_tech_marks"], {
            "first": 1, "last": 2, "techs": {"TECH_MINING": 2}, "policies": {"POLICY_DISCIPLINE": [[2, 2]]},
            "offers": {"POLICY_DISCIPLINE": [[2, 2]]}})
        self.assertIn(("policy_tech_marks", civ6_ladder.policy_tech_marks), civ6_ladder.SUMMARY_MARKS)
        self.assertNotIn("policy_tech_marks", dict(civ6_ladder.PROGRESS_MARKS))
        self.assertNotIn("policy_tech_marks", civ6_ladder.entry_from({"tag": "civvis-s", "policy_tech_marks": {"first": 1}}))


class TheSummaryCarriesTheFirstInvasion(unittest.TestCase):
    """Operator 2026-11-24: "make a chart of the win odds by the turn that a
    civ is first invaded by another civ". The site reads the turn off the
    run's summary; this is what an invasion is."""

    US, CHINA, CITY_STATE, BARBARIANS = 0, 1, 10, 63

    def _seat(self):
        return {"kind": "seat", "local_player": self.US}

    def _land(self, turn, plots, delta=False):
        """A `tiles` event: `plots` as (x, y, owner)."""
        return {"kind": "tiles", "turn": turn, **({"delta": True} if delta else {}),
                "plots": [{"x": x, "y": y, "o": o, "t": "TERRAIN_GRASS"} for x, y, o in plots]}

    def _board(self, turn, rivals=(1,)):
        return {"kind": "state", "turn": turn, "cities": [], "units": [],
                "rivals": [{"player": p, "civ": "CIVILIZATION_CHINA"} for p in rivals],
                "minors": [{"player": self.CITY_STATE}]}

    def _attack(self, turn, by, at, kind="unit", came_from=(0, 0), against_us=True):
        return {"kind": "combat", "turn": turn, "against_us": against_us,
                "attacker": {"player": by, "type": "unit", "kind": "UNIT_WARRIOR",
                             "x": came_from[0], "y": came_from[1]},
                "defender": {"player": self.US, "type": kind, "x": at[0], "y": at[1]}}

    #: Our land is (5, 5) and (6, 5); (9, 9) is nobody's; (2, 2) is China's.
    LAND = [(5, 5, 0), (6, 5, 0), (9, 9, -1), (2, 2, 1)]

    def _read(self, *events):
        return civ6_ladder.invasion_reading([self._seat(), self._land(1, self.LAND), *events])

    def test_a_major_attacking_us_on_our_land_is_the_invasion(self):
        reading = self._read(
            self._board(1), self._board(30),
            self._attack(31, self.CHINA, (5, 5), came_from=(4, 5)),
            self._attack(33, self.CHINA, (6, 5)),
            self._board(40))
        self.assertEqual(reading, {"turn": 31, "by": "CIVILIZATION_CHINA", "from": 1, "through": 40})

    def test_barbarians_city_states_and_our_own_attacks_are_not(self):
        reading = self._read(
            self._board(1),
            self._attack(12, self.BARBARIANS, (5, 5), kind="district"),
            self._attack(14, self.CITY_STATE, (5, 5), kind="city"),
            self._attack(16, self.CHINA, (5, 5), against_us=False),
            self._board(90))
        self.assertEqual(reading, {"turn": None, "by": None, "from": 1, "through": 90})

    def test_theological_duels_on_our_land_do_not_start_the_invasion_clock(self):
        # In the T9 England match an Apostle hit our Missionary on t84
        # before England's own Knights started fighting us on t87.
        faith = self._attack(84, self.CHINA, (5, 5))
        faith["attacker"]["kind"] = "UNIT_APOSTLE"
        faith["defender"]["kind"] = "UNIT_MISSIONARY"
        self.assertIsNone(self._read(self._board(1), faith, self._board(85))["turn"])
        knight = self._attack(87, self.CHINA, (5, 5))
        knight["attacker"]["kind"] = "UNIT_KNIGHT"
        self.assertEqual(self._read(self._board(1), faith, knight, self._board(90))["turn"], 87)

    def test_military_attacks_on_religious_units_and_warrior_monks_still_count(self):
        knight = self._attack(84, self.CHINA, (5, 5))
        knight["attacker"]["kind"] = "UNIT_KNIGHT"
        knight["defender"]["kind"] = "UNIT_MISSIONARY"
        self.assertEqual(self._read(self._board(1), knight, self._board(85))["turn"], 84)
        monk = self._attack(89, self.CHINA, (5, 5), kind="district")
        monk["attacker"]["kind"] = "UNIT_WARRIOR_MONK"
        self.assertEqual(self._read(self._board(1), monk, self._board(90))["turn"], 89)

    def _met(self, turn, *rivals, **more):
        """A board with our cities at (5, 5) and (6, 5) and each rival as
        `(player, state, its army, where its cities are)`."""
        return {"kind": "state", "turn": turn, "military": 100, "cities": [{"x": 5, "y": 5}, {"x": 6, "y": 5}], "rivals": [
            {"player": player, "leader": f"LEADER_{player}", "diplomatic_state": "DIPLO_STATE_" + state, "at_war": state == "WAR", "military": army, "cities": [{"x": x, "y": y} for x, y in cities]}
            for player, state, army, cities in rivals], **more}

    def test_each_rival_is_read_every_twenty_turns_with_the_attack_that_followed(self):
        war = lambda turn, who, verb="DECLARE_SURPRISE_WAR", kind="war": {"kind": "order_verified", "turn": turn, "order_kind": kind, "verb": verb, "subject": who}  # noqa: E731
        reading = civ6_ladder.rival_turns_reading([
            self._seat(), self._land(1, self.LAND), {"kind": "tiles_done", "turn": 1, "width": 40},
            self._board(1), self._met(19, (self.CHINA, "NEUTRAL", 1, [])),
            # The turn's first board is the reading. The map is 40 tiles round,
            # so a city at 38 is seven from ours at 5, not 32.
            self._met(20, (self.CHINA, "UNFRIENDLY", 250.4, [(38, 5), (20, 5)]), (2, "DECLARED_FRIEND", 90, [])), self._met(20, (self.CHINA, "FRIENDLY", 1, [])),
            # Off our land, then on it, and on it again: the first that counts.
            self._attack(25, self.CHINA, (9, 9)), self._attack(29, self.CHINA, (5, 5)), self._attack(33, self.CHINA, (5, 5)),
            self._attack(34, self.BARBARIANS, (5, 5)), war(30, 2), war(31, self.CHINA, "DECLARE_FRIEND", "friendship"),
            # On the last turn of a span it is that span's.
            self._attack(40, 2, (5, 5)), self._met(40, (self.CHINA, "WAR", 260, [(38, 5)]), (2, "DENOUNCED", 95, [(8, 5)])), self._attack(41, 2, (6, 5)),
            # Met too late for a reading, and still at the table.
            self._met(130, (4, "NEUTRAL", 10, [])), self._attack(131, self.CHINA, (5, 5))])
        self.assertEqual(reading, {"from": 1, "through": 130, "leaders": {str(self.CHINA): f"LEADER_{self.CHINA}", "2": "LEADER_2", "4": "LEADER_4"}, "rivals": [
            [20, self.CHINA, "unfriendly", 100, 250, 7, 29, 0], [20, 2, "declared_friend", 100, 90, None, 40, 30],
            [40, self.CHINA, "war", 100, 260, 7, 0, 0], [40, 2, "denounced", 100, 95, 2, 41, 0]]})
        self.assertIsNone(civ6_ladder.rival_turns_reading([self._board(20)]))
        self.assertIsNone(civ6_ladder.rival_turns_reading([self._seat(), {"kind": "state", "turn": 20}]))

    def test_what_the_rivals_were_rides_the_summary(self):
        with TemporaryDirectory() as tmp:
            log = Path(tmp) / "events.jsonl"
            log.write_text("".join(json.dumps(event) + "\n" for event in (self._seat(), self._met(20, (self.CHINA, "NEUTRAL", 50, [])))))
            self.assertEqual(civ6_ladder.progress_marks(log)["rival_turns"], {
                "from": 20, "through": 20, "leaders": {str(self.CHINA): f"LEADER_{self.CHINA}"}, "rivals": [[20, self.CHINA, "neutral", 100, 50, None, 0, 0]]})

    def test_a_fight_past_our_borders_is_not_until_it_crosses_them(self):
        reading = self._read(
            self._board(1),
            # Our scout on nobody's land, then on China's.
            self._attack(20, self.CHINA, (9, 9), came_from=(9, 10)),
            self._attack(22, self.CHINA, (2, 2), came_from=(2, 3)),
            # Their archer on our land shoots our unit just outside it.
            self._attack(27, self.CHINA, (9, 9), came_from=(6, 5)),
            self._board(60))
        self.assertEqual(reading["turn"], 27)

    def test_a_city_or_district_attacked_is_invaded_and_land_follows_the_deltas(self):
        self.assertEqual(self._read(
            self._board(1), self._attack(44, self.CHINA, (9, 9), kind="city"), self._board(50))["turn"], 44)
        # (9, 9) became ours on turn 30, and (5, 5) China's.
        reading = self._read(
            self._board(1),
            self._land(30, [(9, 9, 0), (5, 5, 1)], delta=True),
            self._attack(35, self.CHINA, (5, 5), came_from=(5, 6)),
            self._attack(36, self.CHINA, (9, 9), came_from=(9, 10)),
            self._board(50))
        self.assertEqual(reading["turn"], 36)

    def test_the_first_of_two_invaders_and_a_rival_met_after_it_attacked(self):
        """Majors are every rival the run saw, so an attack in the turn we
        meet them, before the board lists them, still counts."""
        reading = self._read(
            self._board(1, rivals=()),
            self._attack(18, 3, (5, 5)),
            self._attack(25, self.CHINA, (5, 5)),
            self._board(20, rivals=(3,)), self._board(26, rivals=(1, 3)))
        self.assertEqual((reading["turn"], reading["through"]), (18, 26))

    def test_a_log_without_our_seat_or_a_board_has_no_reading(self):
        self.assertIsNone(civ6_ladder.invasion_reading([self._board(1), self._attack(5, self.CHINA, (5, 5))]))
        self.assertIsNone(civ6_ladder.invasion_reading([self._seat(), self._attack(5, self.CHINA, (5, 5))]))

    def test_every_summary_carries_it_and_the_ladder_row_does_not(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_text("".join(json.dumps(record) + "\n" for record in [
                self._seat(), self._land(1, self.LAND), self._board(1),
                self._attack(31, self.CHINA, (5, 5)), self._board(31),
            ]), encoding="utf-8")
            marks = civ6_ladder.progress_marks(path)
        self.assertEqual(marks["first_invasion"], {"turn": 31, "by": "CIVILIZATION_CHINA", "from": 1, "through": 31})
        self.assertIn(("first_invasion", civ6_ladder.first_invasion), civ6_ladder.SUMMARY_MARKS)
        self.assertNotIn("first_invasion", civ6_ladder.entry_from(
            {"tag": "civvis-s", "first_invasion": {"turn": 31}}))


class TheAttritionTableCountsGamesNotSegments(unittest.TestCase):
    """A parked game reloaded from its autosave writes a ledger row per
    segment, and the table counted rows.

    The parked segment ends `killed`, then `<tag>-cont1` plays on and ends
    however the game really ended, so every restart landed in the `killed`
    column. Measured on the committed ledger: 119 `killed` rows against 31
    `killed` games, 74% of them restarts, which made the harness look like the
    largest single ending of the record when per game it is the smallest of the
    five.
    """

    @staticmethod
    def _attempt(tag: str, utc: str, reason: str, **extra) -> dict:
        return {"tag": tag, "utc": utc, "reason": reason, **extra}

    def test_a_resumed_game_is_counted_once_under_its_final_ending(self):
        attempts = [
            self._attempt("civvis-A", "2026-09-08T01:00:00Z", "killed"),
            self._attempt("civvis-A-cont1", "2026-09-08T02:00:00Z", "killed"),
            self._attempt("civvis-A-cont2", "2026-09-08T03:00:00Z", "stopped"),
        ]
        census = civ6_ladder.attrition_census(attempts)
        self.assertEqual(len(census), 1, "one game, one day")
        (day, counts), = census
        self.assertEqual(day, "2026-09-08")
        self.assertEqual(counts["stopped"], 1, "the game ended stopped")
        self.assertEqual(counts["killed"], 0,
                         "the two parked segments are restarts, not endings")
        self.assertEqual(counts["restarts"], 2, "and they stay visible")

    def test_a_game_killed_for_good_still_counts_as_killed(self):
        """The fix must not hide a real kill: a game whose LAST segment was
        killed is a killed game."""
        census = civ6_ladder.attrition_census([
            self._attempt("civvis-B", "2026-09-08T01:00:00Z", "killed"),
            self._attempt("civvis-B-cont1", "2026-09-08T02:00:00Z", "killed"),
        ])
        (_, counts), = census
        self.assertEqual(counts["killed"], 1)
        self.assertEqual(counts["restarts"], 1)

    def test_ten_segments_sort_by_number_not_by_text(self):
        """`-cont10` is the tenth segment, not the second: sorting the tags as
        strings would put it before `-cont2` and read the wrong ending."""
        attempts = [self._attempt("civvis-C", "2026-09-08T00:00:00Z", "killed")]
        attempts += [self._attempt(f"civvis-C-cont{n}", f"2026-09-08T0{n%10}:00:00Z",
                                   "killed") for n in range(1, 10)]
        attempts.append(self._attempt("civvis-C-cont10", "2026-09-08T12:00:00Z",
                                      "abandoned"))
        (_, counts), = civ6_ladder.attrition_census(attempts)
        self.assertEqual(counts["abandoned"], 1, "the tenth segment ended it")
        self.assertEqual(counts["killed"], 0)
        self.assertEqual(counts["restarts"], 10)

    def test_a_win_belongs_to_the_game_not_to_a_segment(self):
        census = civ6_ladder.attrition_census([
            self._attempt("civvis-D", "2026-09-08T01:00:00Z", "killed"),
            self._attempt("civvis-D-cont1", "2026-09-08T04:00:00Z", "stopped",
                          won=True),
        ])
        (_, counts), = census
        self.assertEqual(counts["won"], 1)
        self.assertEqual(counts["stopped"], 1)

    def test_a_game_is_dated_by_the_segment_that_ended_it(self):
        """A game that started before midnight and ended after it belongs to
        the day it ENDED, so a day's endings and its restarts agree."""
        census = civ6_ladder.attrition_census([
            self._attempt("civvis-E", "2026-09-07T23:30:00Z", "killed"),
            self._attempt("civvis-E-cont1", "2026-09-08T00:30:00Z", "stopped"),
        ])
        self.assertEqual([day for day, _ in census], ["2026-09-08"])

    def test_unresumed_games_are_untouched(self):
        """The ordinary case, and the one the old counting got right."""
        census = civ6_ladder.attrition_census([
            self._attempt("civvis-F", "2026-09-08T01:00:00Z", "killed"),
            self._attempt("civvis-G", "2026-09-08T02:00:00Z", "abandoned"),
            self._attempt("civvis-H", "2026-09-08T03:00:00Z", "stopped"),
        ])
        (_, counts), = census
        self.assertEqual((counts["killed"], counts["abandoned"], counts["stopped"]),
                         (1, 1, 1))
        self.assertEqual(counts["restarts"], 0)

    def test_the_grouping_agrees_with_the_climbs_own_stem(self):
        """⚠ TWO SPELLINGS OF ONE RULE. `civ6_civvis_climb.screen_stem` strips
        the same suffix so a live screen's arm belongs to the game; if the two
        ever disagree, a game would be split here and pooled there."""
        import civ6_civvis_climb as climb
        for tag in ("civvis-20260909T001600Z",
                    "civvis-20260909T001600Z-cont1",
                    "civvis-20260909T001600Z-cont12",
                    "civvis-cont-not-a-suffix",
                    "civvis-cont1-cont2"):
            self.assertEqual(civ6_ladder.game_tag(tag), climb.screen_stem(tag), tag)

    def test_the_committed_ledger_reads_the_measured_numbers(self):
        """The claim in the docstring, against the record it was measured on."""
        if not civ6_ladder.DATA.is_file():
            self.skipTest("no published snapshot yet")
        attempts = json.loads(civ6_ladder.DATA.read_text())["attempts"]
        games = civ6_ladder.games_from_attempts(attempts)
        self.assertLess(len(games), len(attempts),
                        "the committed ledger holds resumed games")
        killed_rows = sum(1 for a in attempts if a.get("reason") == "killed")
        killed_games = sum(1 for rows in games
                           if rows[-1].get("reason") == "killed")
        self.assertGreater(killed_rows, killed_games * 2,
                           "most `killed` rows are restarts, not killed games")


class TheCultureClockSeesOnlyTheRivalsWeHaveMet(unittest.TestCase):
    """⚠⚠ `culture_marks` measures a PARTIAL FIELD, in the lenient direction.

    The control mod seats `rivals` from `PlayerManager.GetAliveMajorIDs()`
    filtered by `diplomacy:HasMet(otherId)`
    (`CivvisControlAgent.lua:7097-7099`), so an unmet major is absent from the
    frame and invisible to this reading. The same limitation the abandon rule
    was found to have: median 3 of 5 rivals met at t150. There is no fix inside
    the reader, so the caveat has to be written down where a reader will find
    it, and pinned so it cannot be deleted as prose.
    """

    def test_the_reader_says_it_reads_only_met_rivals(self):
        source = (Path(__file__).resolve().parent / "civ6_ladder.py").read_text(
            encoding="utf-8")
        doc = civ6_ladder.culture_marks.__doc__ or ""
        self.assertIn("PARTIAL FIELD", doc)
        self.assertIn("HasMet", doc, "name the accessor that does the filtering")
        self.assertIn("met", doc, "point at the column that sizes the field")
        # The citation is the repository's rule for a claim about the live game.
        self.assertIn("CivvisControlAgent.lua:7097-7099", source)

    def test_an_unmet_leader_is_absent_rather_than_zero(self):
        """The shape of the leniency: the frame simply has fewer seats, so the
        reading is of the field it saw and never of a leader it did not."""
        with TemporaryDirectory() as tmp:
            events = Path(tmp) / "events.jsonl"
            # Two rivals met; a third, stronger one has not been met and so is
            # not in `rivals` at all.
            events.write_text(json.dumps({
                "kind": "state", "turn": 150, "frame": 0,
                "foreign_tourists": 10, "domestic_tourists": 20,
                "rivals": [{"foreign_tourists": 30, "domestic_tourists": 5},
                           {"foreign_tourists": 25, "domestic_tourists": 8}],
            }) + "\n", encoding="utf-8")
            seen = civ6_ladder.culture_marks(events)[150]
        # Rival one clears max(ours 20, other rival 8) = 20 → 150%.
        self.assertEqual(seen["rival_percent"], 150.0)
        self.assertEqual(seen["rival_tourists"], 30)
        # And the row's own `met` column is what tells a reader the field was
        # small; the mark itself cannot know.
        entry = civ6_ladder.entry_from({"tag": "civvis-m", "met": 2,
                                        "culture_marks": {150: seen}})
        self.assertEqual(entry["met"], 2)
        self.assertEqual(entry["rival_culture_at_150"], 150.0)


class TheRowSaysHowBigTheFieldWas(unittest.TestCase):
    """`met` is on the row, so every rival number beside it is auditable.

    The climb has written `met` on the summary since the beginning and no
    column carried it, so the size of the field a row's `rival_best`,
    `rival_techs_at_*` and `rival_culture_at_*` could see was recoverable only
    from events.jsonl.
    """

    def test_the_column_rides_the_entry(self):
        entry = civ6_ladder.entry_from({
            "tag": "civvis-f", "last_turn": 150, "met": 3, "rival_best": 210,
        })
        self.assertEqual(entry["met"], 3)

    def test_a_summary_that_never_said_records_none(self):
        entry = civ6_ladder.entry_from({"tag": "old", "last_turn": 250})
        self.assertIsNone(entry["met"])

    def test_the_climb_writes_what_this_column_reads(self):
        """Two files, one field: the climb's summary key and this column have to
        be the same name or the column is silently always None."""
        climb = (Path(__file__).resolve().parent / "civ6_civvis_climb.py").read_text(
            encoding="utf-8")
        ladder = (Path(__file__).resolve().parent / "civ6_ladder.py").read_text(
            encoding="utf-8")
        self.assertIn('"met": (last_turn or {}).get("met")', climb)
        self.assertIn('"met": summary.get("met")', ladder)


class OneParseServesEveryScan(unittest.TestCase):
    """`events_of` parses a run's log once and every scan reads that parse."""

    def setUp(self) -> None:
        civ6_ladder._EVENTS_PARSED = None
        self.tmp = TemporaryDirectory()
        self.path = Path(self.tmp.name) / "events.jsonl"
        lines = [
            {"kind": "turn", "ctx": "agent", "turn": 3, "score": 40, "rival_best": 55},
            {"kind": "deal_session", "phase": "opening", "target": 1},
            {"kind": "deal_session", "phase": "asked", "target": 1},
        ]
        self.path.write_text("\n".join(json.dumps(e) for e in lines)
                             + "\n\nnot json\n", encoding="utf-8")

    def tearDown(self) -> None:
        civ6_ladder._EVENTS_PARSED = None
        self.tmp.cleanup()

    def test_values_are_what_each_loop_parsed(self) -> None:
        with self.path.open("a", encoding="utf-8") as handle:
            handle.write("7\n")
        values = civ6_ladder.events_of(self.path)
        # Blank and non-JSON lines are skipped; a JSON non-object is kept,
        # as each scan's own `json.loads(line)` kept it.
        self.assertEqual(len(values), 4)
        self.assertEqual(values[3], 7)
        self.assertEqual(values[0]["score"], 40)

    def test_several_scans_decode_the_file_once(self) -> None:
        real = json.loads
        calls = {"n": 0}

        def counting(text, *args, **kwargs):
            calls["n"] += 1
            return real(text, *args, **kwargs)

        from unittest import mock
        with mock.patch.object(civ6_ladder.json, "loads", counting):
            standing = civ6_ladder.final_standing(self.path)
            deals = civ6_ladder.deal_totals(self.path)
            civ6_ladder.seat_autonomy(self.path)
        self.assertEqual(standing, (40, 55))
        self.assertEqual(deals["sessions_opened"], 1)
        self.assertEqual(calls["n"], 5, "one decode per line, shared by all three scans")

    def test_an_appended_log_is_read_again(self) -> None:
        self.assertEqual(civ6_ladder.final_standing(self.path), (40, 55))
        with self.path.open("a", encoding="utf-8") as handle:
            handle.write(json.dumps({"kind": "turn", "ctx": "agent", "turn": 4,
                                     "score": 60, "rival_best": 58}) + "\n")
        self.assertEqual(civ6_ladder.final_standing(self.path), (60, 58))

    def test_an_atomic_same_size_replacement_invalidates_observation_rows(self) -> None:
        self.assertEqual(civ6_ladder.final_standing(self.path), (40, 55))
        self.assertIsNotNone(civ6_ladder._cached_observation_rows(self.path))
        old = self.path.stat()
        replacement = self.path.with_suffix(".new")
        replacement.write_bytes(self.path.read_bytes().replace(b'"score": 40', b'"score": 60'))
        os.utime(replacement, ns=(old.st_atime_ns, old.st_mtime_ns))
        replacement.replace(self.path)
        self.assertEqual((self.path.stat().st_size, self.path.stat().st_mtime_ns), (old.st_size, old.st_mtime_ns))
        self.assertIsNone(civ6_ladder._cached_observation_rows(self.path))
        self.assertEqual(civ6_ladder.final_standing(self.path), (60, 55))

    def test_warm_finalization_matches_cold_without_rereading_for_observations(self) -> None:
        import civ6_air_supply
        import civ6_conquest
        import civ6_race_audit

        run = Path(self.tmp.name)
        native = [
            {"kind": "seat", "ctx": "agent", "local_player": 0},
            {"kind": "state", "turn": 5, "gold": 20, "gold_per_turn": 3,
             "techs": ["TECH_WRITING"], "cities": [], "units": [], "rivals": []},
            7,
        ]
        self.path.write_text("\n".join(json.dumps(row) for row in native) + "\n{\n", encoding="utf-8")
        summary_path = run / "summary.json"
        summary_path.write_text(json.dumps(summary("recorded", orders_reported_seen=0, orders_reported=0)))
        cold, warm = run / "cold.json", run / "warm.json"
        for ledger in (cold, warm):
            ledger.write_text('{"attempts":[],"wins":{}}')
        self.assertIsNone(civ6_ladder._cached_observation_rows(self.path))
        self.assertTrue(civ6_ladder.record_summary(summary_path, ledger=cold))
        self.assertEqual(civ6_ladder.events_of(self.path), native)
        fail = AssertionError("already parsed native events were reopened")
        with patch.object(civ6_conquest, "events", side_effect=fail), \
                patch.object(civ6_air_supply, "events", side_effect=fail), \
                patch.object(civ6_race_audit, "events", side_effect=fail):
            self.assertTrue(civ6_ladder.record_summary(summary_path, ledger=warm))
        self.assertEqual(warm.read_bytes(), cold.read_bytes())

    def test_a_gzipped_log_is_read_the_same_way(self) -> None:
        import gzip
        packed = Path(self.tmp.name) / "events.jsonl.gz"
        with gzip.open(packed, "wt", encoding="utf-8") as handle:
            handle.write(self.path.read_text(encoding="utf-8"))
        self.assertEqual(civ6_ladder.final_standing(packed), (40, 55))

    def test_a_torn_byte_does_not_abort_the_other_questions(self) -> None:
        with self.path.open("ab") as handle:
            handle.write(b'{"kind": "turn", "ctx": "agent", "score": 1, "rival_best": 2, "x": "\xff"}\n')
        self.assertEqual(civ6_ladder.final_standing(self.path), (1, 2))
        self.assertIsNone(civ6_ladder._cached_observation_rows(self.path))


class TheLedgerIsGivenNoHomeDirectory(unittest.TestCase):
    """The ledger branch is public: a record's paths lose whose directory they sat in."""

    def test_every_home_directory_is_written_as_a_tilde(self):
        for given, written in (
            (b'{"path": "/Users' b'/ada/civvis-civ6-runs/control/t/orders.sqlite"}',
             b'{"path": "~/civvis-civ6-runs/control/t/orders.sqlite"}'),
            (b'/home' b'/ada/runs/t', b'~/runs/t'),
            (b'"C:\\\\Users' b'\\\\ada\\\\Documents\\\\My Games"', b'"~\\\\Documents\\\\My Games"'),
            (b'"home": "/Users' b'/ada"', b'"home": "~"'),
        ):
            self.assertEqual(civ6_ladder.impersonal(given), written)

    def test_what_is_nobodys_and_what_is_not_a_directory_is_left(self):
        for kept in (b'/Users/Shared/CIVVIS/civvis-config.sqlite', b'C:/Users/Public/CIVVIS',
                     b'https://civvis.ai/home/assets/app.js', b'"turn": 12, "kind": "tiles"'):
            self.assertEqual(civ6_ladder.impersonal(kept), kept)

    def test_a_published_run_carries_no_home_directory(self):
        import gzip
        with TemporaryDirectory() as tmp:
            run = Path(tmp) / "civvis-20261211T000000Z"
            run.mkdir()
            where = "/Users" "/ada/civvis-civ6-runs/control/civvis-20261211T000000Z"
            (run / "events.jsonl").write_text(
                json.dumps({"kind": "orders_channel", "attached": True, "path": where + "/orders.sqlite"}) + "\n")
            summary = {"tag": run.name, "diagnostic": {"input_manifest": where + "/native-diagnostic-input/manifest.json"}}
            entries = dict(civ6_ladder._archive_entries(run, summary))
            summary_path, events_path = civ6_ladder.ledger_run_paths(run.name)
            self.assertNotIn(b"ada", entries[summary_path])
            self.assertIn(b'"~/civvis-civ6-runs/control/', entries[summary_path])
            events = gzip.decompress(entries[events_path])
            self.assertNotIn(b"ada", events)
            self.assertEqual(json.loads(events)["path"],
                             "~/civvis-civ6-runs/control/civvis-20261211T000000Z/orders.sqlite")
