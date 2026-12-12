"""The master of a kept win: what of the screen recording becomes the film on the Desktop.

Operator, 2026-12-12: "are you saving youtube quality win videos to desktop?"
The keeper was saving the recording itself. These hold what the master step
adds: only the two pictures, only the game, the runs of a reload as one film,
the title and scoreboard every CIVVIS master carries, and a check that what
was rendered is 4K, 60 fps, HEVC and as long as the game.
"""
import io
import json
import os
import stat
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime, timezone
from pathlib import Path
from unittest import mock

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
sys.path.insert(0, str(TOOLS / "ops"))
import win_clip_master as master  # noqa: E402
import win_clips  # noqa: E402

START = datetime(2026, 12, 12, 16, 40, 0, tzinfo=timezone.utc).timestamp()


def utc(seconds):
    """The journal's own stamp for `seconds` after the film began."""
    when = datetime.fromtimestamp(START + master.FILM_LATENCY_S + seconds, timezone.utc)
    return when.strftime("%Y-%m-%dT%H:%M:%S.") + f"{when.microsecond // 1000:03d}Z"


class WhenAnEventWasWritten(unittest.TestCase):
    def test_the_journals_stamp(self):
        self.assertAlmostEqual(master.instant({"utc": "2026-12-12T16:53:30.719Z"}),
                               datetime(2026, 12, 12, 16, 53, 30, 719000, tzinfo=timezone.utc).timestamp(), places=3)
        self.assertEqual(master.instant("2026-12-12T16:53:30Z"),
                         datetime(2026, 12, 12, 16, 53, 30, tzinfo=timezone.utc).timestamp())

    def test_seconds_when_there_is_no_stamp(self):
        self.assertEqual(master.instant({"t": 1797094409}), 1797094409.0)
        self.assertIsNone(master.instant({"utc": "yesterday"}))
        self.assertIsNone(master.instant(None))
        self.assertIsNone(master.instant({"t": True}))


class WhatTheJournalsSay(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.control = Path(self.tmp.name) / "control"

    def journal(self, run, *events):
        (self.control / run).mkdir(parents=True)
        (self.control / run / "events.jsonl").write_text("".join(json.dumps(event) + "\n" for event in events))

    def test_the_turns_the_win_and_the_end_of_its_film(self):
        self.journal("game",
                     {"kind": "seat", "utc": utc(-5)},
                     {"kind": "state", "turn": 1, "utc": utc(1)},
                     {"kind": "turn", "turn": 1, "utc": utc(1.2)},
                     {"kind": "turn_verified", "turn": 1, "utc": utc(2)},
                     {"kind": "turn", "turn": 2, "utc": utc(9)},
                     {"kind": "wc_outcome", "utc": utc(10)},
                     {"kind": "victory", "won": True, "victory_type": "VICTORY_CULTURE", "turn": 2,
                      "local_player": 0, "utc": utc(20)},
                     {"kind": "victory_movie_finished", "utc": utc(50)},
                     {"kind": "victory_presentation_complete", "utc": utc(55)},
                     {"kind": "ui_heartbeat", "utc": utc(58)})
        story = Path(self.tmp.name) / "story" / "game" / "events.jsonl"
        timeline = master.gather(self.control, ["game"], story)
        facts = timeline["game"]
        self.assertEqual([turn for turn, _ in facts["turns"]], [1, 2])
        self.assertAlmostEqual(facts["seat"], master.instant(utc(-5)), places=3)
        self.assertAlmostEqual(facts["turns"][1][1], master.instant(utc(9)), places=3)
        self.assertAlmostEqual(facts["won"], master.instant(utc(20)), places=3)
        self.assertAlmostEqual(facts["presented"], master.instant(utc(55)), places=3)
        self.assertAlmostEqual(facts["last"], master.instant(utc(58)), places=3)
        # The lines the on-screen story reads, and no others.
        self.assertEqual([json.loads(line)["kind"] for line in story.read_text().splitlines()],
                         ["state", "wc_outcome", "victory"])

    def test_a_reloaded_game_reads_as_one(self):
        self.journal("game", {"kind": "state", "turn": 1, "utc": utc(1)}, {"kind": "turn", "turn": 1, "utc": utc(1)})
        self.journal("game-cont1", {"kind": "state", "turn": 2, "utc": utc(100)})
        story = Path(self.tmp.name) / "story" / "game" / "events.jsonl"
        timeline = master.gather(self.control, ["game", "game-cont1"], story)
        self.assertEqual([json.loads(line)["turn"] for line in story.read_text().splitlines()], [1, 2])
        self.assertIsNone(timeline["game"]["won"])
        self.assertEqual(timeline["game-cont1"]["turns"], [])

    def test_a_loss_is_not_a_win_and_a_journal_that_is_gone_is_said(self):
        self.journal("game", {"kind": "victory", "won": False, "victory_type": "VICTORY_CULTURE", "turn": 2,
                              "local_player": 0, "utc": utc(20)}, "not an event")
        timeline = master.gather(self.control, ["game", "pruned"], Path(self.tmp.name) / "story.jsonl")
        self.assertIsNone(timeline["game"]["won"])
        self.assertIsNone(timeline["pruned"])


def part(tag="game", duration=900.0, started=START, **more):
    return dict({"tag": tag, "duration": duration, "started": started, "width": 3456, "height": 1084,
                 "area": [0, 33, 1728, 542], "pictures": [[0, 61, 864, 514], [864, 120, 864, 455]]}, **more)


def run_of(last=None, won=None, presented=None, turns=(), seat=None):
    at = lambda seconds: None if seconds is None else START + master.FILM_LATENCY_S + seconds  # noqa: E731
    return {"last": at(last), "won": at(won), "presented": at(presented), "seat": at(seat),
            "turns": [[turn, at(seconds)] for turn, seconds in turns]}


class WhichSecondsAreTheGame(unittest.TestCase):
    def test_the_master_ends_with_the_victory_film(self):
        # The recorder ran 48 s past the end of the film: by then Civ VI is
        # closed and the screen shows what was behind its window.
        cut = master.plan([part(duration=900.0)], {"game": run_of(last=860, won=810, presented=852)})
        self.assertEqual((cut["start"], cut["end"], cut["cuts"]), (0.0, 853.0, []))
        self.assertEqual(cut["seconds"], 853.0)
        self.assertEqual(cut["windows"][0]["trimmed"], 47.0)

    def test_the_master_begins_with_the_game(self):
        # The recorder was running 2.6 s before the seat record, which is where turn 1 begins.
        cut = master.plan([part(duration=900.0)], {"game": run_of(last=860, won=810, presented=852, seat=2.6)})
        self.assertEqual((cut["start"], cut["end"], cut["seconds"]), (1.6, 853.0, 851.4))
        self.assertEqual(cut["windows"][0]["from"], 1.6)

    def test_the_master_opens_where_its_game_was_seen(self):
        # The CIVVIS page shows the game before for a second after the seat record.
        timeline = {"game": run_of(last=860, won=810, presented=852, seat=2.6)}
        cut = master.plan([part(duration=900.0)], timeline, opening=(0, 3.85))
        self.assertEqual((cut["start"], cut["seconds"]), (3.85, 849.15))
        early = master.plan([part(duration=900.0)], timeline, opening=(0, 0.2))
        self.assertEqual(early["start"], 1.6, "never before the lead that was kept")
        other = master.plan([part(duration=900.0)], timeline, opening=(1, 3.85))
        self.assertEqual(other["start"], 1.6, "another part's opening")

    def test_a_recording_begun_after_the_seat_is_shown_from_its_start(self):
        cut = master.plan([part(duration=900.0)], {"game": run_of(last=860, seat=-1.9)})
        self.assertEqual((cut["start"], cut["windows"][0]["from"]), (0.0, 0.0))
        cut = master.plan([part(duration=900.0)], {"game": run_of(last=860, seat=0.4)})
        self.assertEqual(cut["start"], 0.0, "less than the lead before the seat: from the first frame")

    def test_each_run_of_a_reloaded_game_begins_with_its_seat(self):
        second = START + 700
        parts = [part("game", 600.0), part("game-cont1", 500.0, started=second)]
        timeline = {"game": run_of(last=540, seat=2.5),
                    "game-cont1": {"last": second + 480, "seat": second + master.FILM_LATENCY_S + 3.0, "turns": []}}
        cut = master.plan(parts, timeline)
        self.assertEqual(cut["start"], 1.5)
        self.assertEqual(cut["cuts"], [[541.0, 602.0]])
        self.assertEqual([window["master"] for window in cut["windows"]], [0.0, 539.5])

    def test_a_film_that_was_never_shown_ends_at_the_last_event(self):
        cut = master.plan([part(duration=900.0)], {"game": run_of(last=860, won=810)})
        self.assertEqual(cut["end"], 861.0)

    def test_a_recording_that_stopped_first_is_shown_to_its_end(self):
        cut = master.plan([part(duration=840.0)], {"game": run_of(last=860, won=810, presented=852)})
        self.assertEqual((cut["end"], cut["seconds"]), (840.0, 840.0))

    def test_a_reloaded_game_is_one_film_with_the_time_between_cut(self):
        second = START + 700
        parts = [part("game", 600.0), part("game-cont1", 500.0, started=second)]
        timeline = {"game": run_of(last=540),                       # it hung; the recorder ran a minute more
                    "game-cont1": {"last": second + 480, "won": second + 430, "presented": second + 470.8,
                                   "turns": []}}
        cut = master.plan(parts, timeline)
        self.assertEqual(cut["start"], 0.0)
        self.assertEqual(cut["cuts"], [[541.0, 600.0]])
        self.assertEqual(cut["end"], 600.0 + 471.6)
        self.assertEqual(cut["seconds"], 541.0 + 471.6)
        self.assertEqual([window["master"] for window in cut["windows"]], [0.0, 541.0])

    def test_a_run_with_no_game_in_its_recording_is_left_out(self):
        second = START + 700
        parts = [part("game", 600.0), part("game-cont1", 30.0, started=second), part("game-cont2", 500.0, started=START + 800)]
        timeline = {"game": run_of(last=540), "game-cont1": {"last": second - 5, "turns": []},
                    "game-cont2": {"last": START + 800 + 400.2, "turns": []}}
        cut = master.plan(parts, timeline)
        self.assertEqual([window["part"] for window in cut["windows"]], [0, 2])
        self.assertEqual(cut["cuts"], [[541.0, 630.0]])
        self.assertEqual(cut["end"], 630.0 + 401.0)

    def test_with_nothing_to_place_the_game_the_whole_recording_is_shown(self):
        for timeline, parts in (({}, [part()]), ({"game": None}, [part()]),
                                ({"game": run_of(last=860)}, [part(started=None)]),
                                ({"game": run_of(last=-500)}, [part()])):
            with self.subTest(timeline=timeline, parts=parts):
                cut = master.plan(parts, timeline)
                self.assertEqual((cut["start"], cut["end"], cut["seconds"], cut["cuts"]), (0.0, 900.0, 900.0, []))


class WhereEachTurnIsInTheMaster(unittest.TestCase):
    def test_a_turn_is_where_it_began_in_the_film(self):
        parts = [part(duration=100.0)]
        timeline = {"game": run_of(last=90, turns=[(1, 2.0), (2, 9.5), (3, 95.0)])}
        cut = master.plan(parts, timeline)
        # Turn 3 began after the game's last event was cut off: it is not in the master.
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {1: 2.0, 2: 9.5})

    def test_after_a_reload_turns_count_from_the_joined_film(self):
        second = START + 700
        parts = [part("game", 600.0), part("game-cont1", 500.0, started=second)]
        at = second + master.FILM_LATENCY_S
        timeline = {"game": run_of(last=540, turns=[(1, 1.0), (50, 400.0), (51, 520.0)]),
                    "game-cont1": {"last": second + 480, "turns": [[50, at + 3.0], [51, at + 40.0], [52, at + 90.0]]}}
        cut = master.plan(parts, timeline)
        # Turns 50 and 51 were played twice. The second playing is the one the
        # scoreboard follows, 541 s of the first run before it.
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {1: 1.0, 50: 544.0, 51: 581.0, 52: 631.0})

    def test_a_turn_is_never_before_an_earlier_one(self):
        second = START + 700
        parts = [part("game", 600.0), part("game-cont1", 500.0, started=second)]
        timeline = {"game": run_of(last=540, turns=[(60, 530.0)]),
                    "game-cont1": {"last": second + 480, "turns": [[58, second + master.FILM_LATENCY_S + 5.0]]}}
        cut = master.plan(parts, timeline)
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {58: 546.0})

    def test_turns_count_from_where_the_master_begins(self):
        parts = [part(duration=100.0)]
        timeline = {"game": run_of(last=90, seat=2.6, turns=[(1, 2.9), (2, 5.4)])}
        cut = master.plan(parts, timeline)
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {1: 1.3, 2: 3.8})

    def test_the_turn_under_way_where_the_master_opens_is_on_the_scoreboard(self):
        # Opening where the page turns to the game is a second into turn 1.
        parts = [part(duration=100.0)]
        timeline = {"game": run_of(last=90, seat=2.6, turns=[(1, 2.9), (2, 5.4)])}
        cut = master.plan(parts, timeline, opening=(0, 3.85))
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {1: 0.0, 2: 1.55})

    def test_a_film_that_begins_in_the_middle_of_a_game_shows_the_turn_it_begins_in(self):
        parts = [part(duration=100.0)]
        timeline = {"game": run_of(last=90, seat=-400, turns=[(36, -9.0), (37, -2.0), (38, 3.0)])}
        cut = master.plan(parts, timeline)
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {37: 0.0, 38: 3.0})

    def test_a_reloaded_run_shows_the_turn_it_was_reloaded_in(self):
        second = START + 700
        at = second + master.FILM_LATENCY_S
        parts = [part("game", 600.0), part("game-cont1", 500.0, started=second)]
        timeline = {"game": run_of(last=540, turns=[(50, 400.0)]),
                    "game-cont1": {"last": second + 480, "seat": at + 3.0, "turns": [[50, at + 1.0], [51, at + 40.0]]}}
        cut = master.plan(parts, timeline)
        # The second run's part opens 2 s in, a second before its seat, in turn 50.
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {50: 541.0, 51: 579.0})

    def test_a_win_in_the_change_of_turn_closes_the_scoreboard(self):
        # Netherlands, 2026-12-12: won on turn 162 with no turn event after 161.
        parts = [part(duration=500.0)]
        timeline = {"game": run_of(last=470, won=455.0, presented=466, turns=[(160, 440.0), (161, 448.0)])}
        cut = master.plan(parts, timeline)
        self.assertEqual(master.turn_offsets(cut, parts, timeline, 162), {160: 440.0, 161: 448.0, 162: 455.0})
        self.assertEqual(master.turn_offsets(cut, parts, timeline), {160: 440.0, 161: 448.0})

    def test_a_final_turn_that_has_its_own_start_keeps_it(self):
        parts = [part(duration=500.0)]
        timeline = {"game": run_of(last=470, won=455.0, turns=[(161, 448.0), (162, 452.0)])}
        self.assertEqual(master.turn_offsets(master.plan(parts, timeline), parts, timeline, 162)[162], 452.0)

    def test_a_victory_outside_the_recording_closes_nothing(self):
        parts = [part(duration=400.0)]
        timeline = {"game": run_of(last=470, won=455.0, turns=[(161, 390.0)])}
        self.assertEqual(master.turn_offsets(master.plan(parts, timeline), parts, timeline, 162), {161: 390.0})

    def test_a_film_with_no_known_start_places_no_turn(self):
        parts = [part(started=None)]
        timeline = {"game": run_of(last=90, turns=[(1, 2.0)])}
        self.assertEqual(master.turn_offsets(master.plan(parts, timeline), parts, timeline), {})


class ThePicturesShown(unittest.TestCase):
    def test_the_two_pictures_as_fractions_of_the_frame(self):
        panels, note = master.panels_of([part()])
        self.assertEqual(panels, "0.000000,0.051661,0.500000,0.948339;0.500000,0.160517,0.500000,0.839483")
        self.assertIsNone(note)

    def test_unmeasured_the_whole_recording_is_shown_and_the_note_says_so(self):
        panels, note = master.panels_of([part(pictures=None)])
        self.assertIsNone(panels)
        self.assertIn("title bars and tabs are in it", note)
        self.assertIsNone(master.panels_of([part(area=None)])[0])

    def test_a_whole_display_or_one_window_is_not_made_into_a_master(self):
        for width, height in ((3456, 2234), (1728, 1084)):
            with self.subTest(width=width):
                with self.assertRaisesRegex(master.MasterError, f"{width}x{height} with no two pictures measured"):
                    master.panels_of([part(pictures=None, width=width, height=height)])

    def test_one_run_measured_is_enough(self):
        panels, note = master.panels_of([part(), part("game-cont1", pictures=None)])
        self.assertTrue(panels.startswith("0.000000,0.051661"))
        self.assertIsNone(note)

    def test_windows_that_moved_between_runs_are_cut_as_they_last_stood(self):
        moved = [[0, 61, 864, 514], [864, 148, 864, 427]]
        panels, note = master.panels_of([part(), part("game-cont1", pictures=moved)])
        self.assertTrue(panels.endswith(";0.500000,0.212177,0.500000,0.787823"), panels)
        self.assertIn("moved between the runs", note)

    def test_pictures_outside_the_recording_are_not_used(self):
        panels, note = master.panels_of([part(pictures=[[0, 61, 864, 514], [864, 120, 964, 455]])])
        self.assertIsNone(panels)
        self.assertIn("outside the recording", note)

    def test_runs_filmed_at_different_sizes_cannot_be_one_film(self):
        with self.assertRaisesRegex(master.MasterError, "filmed at different sizes .3456x1084, 3456x2234."):
            master.panels_of([part(), part("game-cont1", height=2234)])


class WhatAMasterIs(unittest.TestCase):
    GOOD = {"width": 3840, "height": 2160, "fps": 60.0, "codec": "hvc1", "duration": 853.0}

    def test_a_master(self):
        self.assertEqual(master.check_master(self.GOOD, 853.4), [])

    def test_everything_that_is_not_one(self):
        for change, said in (({"width": 3456, "height": 1084}, "it is 3456x1084, not 3840x2160"),
                             ({"fps": 30.0}, "it is 30.0 fps, not 60"),
                             ({"codec": "avc1"}, "its codec is 'avc1', not HEVC"),
                             ({"duration": 420.0}, "time was scaled or turns are missing")):
            with self.subTest(change=change):
                problems = master.check_master(dict(self.GOOD, **change), 853.0)
                self.assertEqual(len(problems), 1, problems)
                self.assertIn(said, problems[0])
        self.assertEqual(len(master.check_master({}, 853.0)), 4)


SEAT = {"civ": "CIVILIZATION_SPAIN", "leader": "LEADER_PHILIP_II", "difficulty": "DIFFICULTY_DEITY",
        "map": "Continents.lua", "size": "MAPSIZE_SMALL", "players": 6, "max_turns": 250, "local_player": 0}
RESULT = {"kind": "victory", "won": True, "victory_type": "VICTORY_TECHNOLOGY", "turn": 221, "local_player": 0,
          "score": 1198, "t": START + 853, "utc": utc(810)}


class TheWords(unittest.TestCase):
    def test_the_title_band(self):
        words = master.texts(SEAT, RESULT, "civvis-t12-20261212T163945Z")
        day = datetime.fromtimestamp(RESULT["t"]).strftime("%Y-%m-%d")
        self.assertEqual(words["title"], "CIVVIS AI wins a Science victory")
        self.assertEqual(words["subtitle"],
                         f"Spain (Philip II) · Deity (Lv 8) · 6-player Small Continents · turn 221 · {day}")
        self.assertEqual(words["yt_title"], "CIVVIS AI: Spain (Philip II) Science Victory on Deity (Lv 8), turn 221")

    def test_domination_and_score_are_said_their_own_way(self):
        self.assertEqual(master.texts(SEAT, dict(RESULT, victory_type="VICTORY_CONQUEST"), "g")["title"],
                         "CIVVIS AI wins by Domination")
        self.assertEqual(master.texts(SEAT, dict(RESULT, victory_type="VICTORY_SCORE"), "g")["title"],
                         "CIVVIS AI wins on Score")

    def test_the_description(self):
        story = {"items": [{}], "chapters": ["0:00 Turn 1 - Spain begins", "9:14 Turn 150 - Atomic Era"],
                 "story": ["Wonders built: Oxford University (Madrid, turn 141)."]}
        text = master.texts(SEAT, RESULT, "civvis-t12-20261212T163945Z", story)["description"]
        self.assertIn("plays Spain (Philip II) in Civilization VI at Deity difficulty and wins a Science victory "
                      "on turn 221.", text)
        self.assertIn("Real time, every turn: nothing is sped up or left out.", text)
        self.assertIn("Chapters:\n0:00 Turn 1 - Spain begins\n9:14 Turn 150 - Atomic Era\n", text)
        self.assertIn("How the game went:\n- Wonders built: Oxford University (Madrid, turn 141).\n"
                      "- Turn 221: Science victory.\n", text)
        self.assertIn("The bar along the bottom tracks the turn", text)
        plain = master.texts(SEAT, RESULT, "g")["description"]
        self.assertNotIn("The bar along the bottom", plain)
        self.assertNotIn("Chapters:", plain)

    def test_a_seat_that_says_little(self):
        words = master.texts({"civ": "CIVILIZATION_SPAIN", "difficulty": "DIFFICULTY_DEITY"},
                             {"victory_type": "VICTORY_CULTURE"}, "g")
        self.assertEqual(words["subtitle"], "Spain · Deity (Lv 8) · undated")
        self.assertEqual(words["yt_title"], "CIVVIS AI: Spain Culture Victory on Deity (Lv 8)")

    def test_leaders(self):
        self.assertEqual(master.leader_label("LEADER_PHILIP_II"), "Philip II")
        self.assertEqual(master.leader_label("LEADER_SIMON_BOLIVAR"), "Simón Bolívar")
        self.assertEqual(master.leader_label("LEADER_T_ROOSEVELT_ROUGHRIDER"), "T Roosevelt Roughrider")
        self.assertEqual(master.leader_label(None), "")

    def test_the_clock(self):
        self.assertEqual((master.clock(5.8), master.clock(853), master.clock(3725)), ("0:05", "14:13", "1:02:05"))


class Studio:
    """What the two built programs are to the master step."""

    def __init__(self, films, rendered=None, code=0, turned=None):
        self.films, self.rendered, self.code, self.turned = films, rendered, code, turned
        self.joined, self.arguments, self.looked = [], None, []

    def change(self, film, rectangle, start, until):
        self.looked.append((Path(film).name, rectangle, round(start, 2), round(until, 2)))
        if isinstance(self.turned, Exception):
            raise self.turned
        return self.turned

    def info(self, film):
        if Path(film).name == "master.mp4":
            return self.rendered
        return self.films[Path(film).name]

    def join(self, out, films):
        self.joined.append([Path(film).name for film in films])
        Path(out).write_bytes(b"joined")

    def render(self, arguments, log=None):
        self.arguments = [str(value) for value in arguments]
        if self.code == 0:
            Path(self.value("--out")).write_bytes(b"master")
        return self.code

    def value(self, flag):
        return self.arguments[self.arguments.index(flag) + 1]

    def values(self, flag):
        return [self.arguments[n + 1] for n, value in enumerate(self.arguments) if value == flag]


class OneMaster(unittest.TestCase):
    BASE = "civvis-t12-20261212T163945Z"

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.control = root / "control"
        self.folder = root / "win-clips" / "staging" / self.BASE
        self.folder.mkdir(parents=True)
        self.said = []

    def film(self, number, tag, started=START, pictures=True, **side):
        (self.folder / f"{number:02d} {tag}.mov").write_bytes(b"film")
        side = dict({"tag": tag, "started": started, "area": [0, 33, 1728, 542],
                     "pictures": [[0, 61, 864, 514], [864, 120, 864, 455]] if pictures else None}, **side)
        (self.folder / f"{number:02d} {tag}.json").write_text(json.dumps(side))

    def journal(self, run, *events):
        (self.control / run).mkdir(parents=True)
        (self.control / run / "events.jsonl").write_text("".join(json.dumps(event) + "\n" for event in events))

    def job(self, runs):
        (self.folder / "job.json").write_text(json.dumps({
            "base": self.BASE, "label": "lv 8 Spain Science 2026-12-12", "seat": SEAT, "result": RESULT,
            "runs": runs, "control": str(self.control), "attempts": 1}))

    def a_win(self):
        self.film(1, self.BASE)
        self.journal(self.BASE,
                     {"kind": "state", "turn": 1, "world_era": 0, "local_player": 0, "cities": [], "utc": utc(1)},
                     {"kind": "turn", "turn": 1, "utc": utc(1.5)},
                     {"kind": "state", "turn": 2, "world_era": 0, "local_player": 0, "cities": [{}], "utc": utc(400)},
                     {"kind": "turn", "turn": 2, "utc": utc(400)},
                     {"kind": "state", "turn": 221, "world_era": 6, "local_player": 0, "cities": [{}, {}],
                      "science_victory_points": 24, "science_victory_points_needed": 25, "utc": utc(800)},
                     {"kind": "turn", "turn": 221, "utc": utc(800)},
                     dict(RESULT),
                     {"kind": "victory_presentation_complete", "utc": utc(852)},
                     {"kind": "ui_heartbeat", "utc": utc(858)})
        self.job([self.BASE])
        return Studio({f"01 {self.BASE}.mov": {"duration": 900.0, "width": 3456, "height": 1084, "fps": 55.0,
                                                "codec": "avc1"}},
                      {"duration": 853.02, "width": 3840, "height": 2160, "fps": 60.0, "codec": "hvc1"})

    def make(self, studio):
        return master.make(self.folder, tools=studio, say=self.said.append)

    def test_the_master_of_a_win(self):
        studio = self.a_win()
        receipt = self.make(studio)
        self.assertTrue(receipt["ok"])
        self.assertEqual((self.folder / "master.mp4").read_bytes(), b"master")
        self.assertFalse((self.folder / "work").exists())
        self.assertEqual(studio.joined, [])
        self.assertEqual(studio.value("--in"), str(self.folder / f"01 {self.BASE}.mov"))
        self.assertEqual(studio.value("--title"), "CIVVIS AI wins a Science victory")
        self.assertIn("Spain (Philip II) · Deity (Lv 8) · 6-player Small Continents · turn 221", studio.value("--subtitle"))
        # The game, and not the 47 s the recorder ran on after its victory film.
        self.assertEqual((studio.value("--start"), studio.value("--dur")), ("0.00", "853.00"))
        self.assertEqual(studio.values("--cut"), [])
        self.assertEqual(studio.value("--panels"),
                         "0.000000,0.051661,0.500000,0.948339;0.500000,0.160517,0.500000,0.839483")
        self.assertTrue(receipt["summary"].startswith("3840x2160, 60 fps, HEVC, 14:13, "), receipt["summary"])
        self.assertEqual(receipt["cut"]["seconds"], 853.0)
        note = (self.folder / "note.txt").read_text()
        self.assertTrue(note.startswith("TITLE\nCIVVIS AI: Spain (Philip II) Science Victory on Deity (Lv 8), turn 221\n\n"
                                        "DESCRIPTION\n"), note)
        self.assertIn("Real time, every turn.", note)
        self.assertIn(f"Made from the screen recording of {self.BASE}.", note)

    def seated(self, studio, seconds=2.6):
        journal = self.control / self.BASE / "events.jsonl"
        journal.write_text(json.dumps({"kind": "seat", "utc": utc(seconds)}) + "\n" + journal.read_text())
        return studio

    def test_the_master_opens_where_the_civvis_picture_turns_to_the_game(self):
        # The recorder ran 2.6 s before the seat record. Until 3.7 s the page shows the game before.
        studio = self.seated(self.a_win())
        studio.turned = 3.7
        studio.rendered = dict(studio.rendered, duration=849.2)
        receipt = self.make(studio)
        self.assertEqual(studio.looked, [(f"01 {self.BASE}.mov", "0.500000,0.160517,0.500000,0.839483", 1.6, 12.6)])
        self.assertEqual((studio.value("--start"), studio.value("--dur")), ("3.80", "849.20"))
        self.assertEqual(receipt["cut"]["seconds"], 849.2)
        self.assertTrue(any("turns to this game +1.1 s from its seat record" in line for line in self.said), self.said)
        self.assertTrue(any("3.8 s before it and 47.0 s after it are left off" in line for line in self.said), self.said)
        hud = [arg for arg in studio.arguments if arg.endswith("hud.json")]
        self.assertTrue(hud and receipt["story"])

    def test_a_page_not_seen_to_turn_leaves_the_opening_before_the_seat(self):
        for turned in (None, master.MasterError("cannot look for the CIVVIS picture in a film: no picture")):
            with self.subTest(turned=turned):
                studio = self.seated(self.a_win())
                studio.turned = turned
                studio.rendered = dict(studio.rendered, duration=851.4)
                self.make(studio)
                self.assertEqual((studio.value("--start"), studio.value("--dur")), ("1.60", "851.40"))
                self.assertIn("was not seen to turn to this game within 10 s", (self.folder / "note.txt").read_text())
                import shutil
                shutil.rmtree(self.control)
                (self.folder / "timeline.json").unlink()
                (self.folder / "master.mp4").unlink()

    def test_a_recording_begun_after_the_seat_is_not_searched(self):
        # Its first frame may already be this game, and a map that moves would pass for the page turning.
        studio = self.seated(self.a_win(), seconds=-1.2)
        studio.turned = 7.0
        self.make(studio)
        self.assertEqual(studio.looked, [])
        self.assertEqual(studio.value("--start"), "0.00")

    def test_unmeasured_pictures_are_not_searched(self):
        studio = self.seated(self.a_win())
        self.film(1, self.BASE, pictures=False)
        studio.turned = 3.75
        studio.rendered = dict(studio.rendered, duration=851.4)
        self.make(studio)
        self.assertEqual(studio.looked, [])
        self.assertEqual(studio.value("--start"), "1.60")

    def test_the_scoreboard_follows_the_turns_in_the_film(self):
        studio = self.a_win()
        receipt = self.make(studio)
        self.assertTrue(receipt["story"], self.said)
        # The renderer reads it while it renders; what it was given is on record in the story's own tests.
        self.assertTrue(studio.value("--hud").endswith("/work/hud.json"))
        self.assertTrue(any(line.startswith("story: 3 scoreboard turns") for line in self.said), self.said)
        self.assertIn("The bar along the bottom tracks the turn", (self.folder / "note.txt").read_text())

    def test_a_story_that_cannot_be_told_leaves_a_plain_master(self):
        studio = self.a_win()
        with mock.patch.object(master, "on_screen_story", side_effect=KeyError("rivals")):
            receipt = self.make(studio)
        self.assertTrue(receipt["ok"])
        self.assertFalse(receipt["story"])
        self.assertNotIn("--hud", studio.arguments)
        self.assertTrue(any("the on-screen story failed" in line for line in self.said), self.said)
        self.assertIn("No turn-by-turn scoreboard", (self.folder / "note.txt").read_text())

    def test_a_reloaded_win_is_one_master(self):
        second = START + 700
        self.film(1, self.BASE)
        self.film(2, self.BASE + "-cont1", started=second)
        self.journal(self.BASE, {"kind": "turn", "turn": 1, "utc": utc(1)}, {"kind": "ui_heartbeat", "utc": utc(540)})
        self.journal(self.BASE + "-cont1", dict(RESULT, utc=utc(700 + 430)),
                     {"kind": "victory_presentation_complete", "utc": utc(700 + 470)})
        self.job([self.BASE, self.BASE + "-cont1"])
        film = {"width": 3456, "height": 1084, "fps": 55.0, "codec": "avc1"}
        studio = Studio({f"01 {self.BASE}.mov": dict(film, duration=600.0),
                         f"02 {self.BASE}-cont1.mov": dict(film, duration=500.0)},
                        {"duration": 1012.0, "width": 3840, "height": 2160, "fps": 60.0, "codec": "hvc1"})
        receipt = self.make(studio)
        self.assertEqual(studio.joined, [[f"01 {self.BASE}.mov", f"02 {self.BASE}-cont1.mov"]])
        self.assertTrue(studio.value("--in").endswith("/work/joined.mov"))
        self.assertEqual((studio.value("--start"), studio.value("--dur")), ("0.00", "1071.00"))
        self.assertEqual(studio.values("--cut"), ["541.00:600.00"])
        self.assertEqual(receipt["cut"]["seconds"], 1012.0)
        self.assertFalse((self.folder / "work").exists(), "the joined copy is not kept")
        self.assertIn(f"Made from the screen recording of {self.BASE}, {self.BASE}-cont1.",
                      (self.folder / "note.txt").read_text())

    def test_unmeasured_pictures_are_said_in_the_note(self):
        studio = self.a_win()
        self.film(1, self.BASE, pictures=False)
        self.make(studio)
        self.assertNotIn("--panels", studio.arguments)
        self.assertIn("the whole recording is shown", (self.folder / "note.txt").read_text())

    def test_a_master_made_again_needs_no_journal(self):
        # The journals are deleted a day after the game. What was read from
        # them the first time is beside the recording.
        studio = self.a_win()
        self.make(studio)
        (self.folder / "master.mp4").unlink()
        import shutil
        shutil.rmtree(self.control)
        again = Studio(studio.films, studio.rendered)
        receipt = self.make(again)
        self.assertEqual((again.value("--start"), again.value("--dur")), ("0.00", "853.00"))
        self.assertTrue(receipt["story"])

    def test_a_journal_that_is_gone_is_said_in_the_note(self):
        studio = self.a_win()
        import shutil
        shutil.rmtree(self.control)
        studio.rendered = dict(studio.rendered, duration=900.0)
        self.make(studio)
        self.assertEqual(studio.value("--dur"), "900.00")
        self.assertIn(f"No journal was found for {self.BASE}", (self.folder / "note.txt").read_text())

    def test_a_renderer_that_fails_leaves_no_master(self):
        studio = self.a_win()
        studio.code = 1
        with self.assertRaisesRegex(master.MasterError, "the renderer failed .exit 1."):
            self.make(studio)
        self.assertFalse((self.folder / "master.mp4").exists())

    def test_what_is_rendered_must_be_a_master(self):
        studio = self.a_win()
        studio.rendered = {"duration": 426.5, "width": 3840, "height": 2160, "fps": 60.0, "codec": "hvc1"}
        with self.assertRaisesRegex(master.MasterError, "not a master: it is 426.5 s long and the game in the "
                                                        "recording is 853.0 s"):
            self.make(studio)
        self.assertFalse((self.folder / "master.mp4").exists())

    def test_no_recording_no_master(self):
        self.job([self.BASE])
        with self.assertRaisesRegex(master.MasterError, "no recording"):
            self.make(Studio({}))

    def test_the_keeper_always_gets_a_receipt(self):
        out = io.StringIO()
        with redirect_stdout(out), redirect_stderr(out):
            self.assertEqual(master.main([str(self.folder)]), 1)
        receipt = json.loads((self.folder / "receipt.json").read_text())
        self.assertFalse(receipt["ok"])
        self.assertIn("job.json cannot be read", receipt["why"])
        self.assertFalse((self.folder / "master.pid").exists())
        self.assertIn("NOT made:", out.getvalue())

    def test_a_fault_nobody_expected_is_a_receipt_too(self):
        self.a_win()
        out = io.StringIO()
        with mock.patch.object(master, "make", side_effect=ZeroDivisionError("division by zero")), \
                redirect_stdout(out), redirect_stderr(out):
            self.assertEqual(master.main([str(self.folder)]), 1)
        self.assertEqual(json.loads((self.folder / "receipt.json").read_text()),
                         {"ok": False, "why": "ZeroDivisionError: division by zero"})

    def test_it_says_how_it_is_run(self):
        out = io.StringIO()
        with redirect_stderr(out):
            self.assertEqual(master.main([]), 2)
        self.assertIn("win_clip_master.py <the kept win's folder>", out.getvalue())


SWIFTC = """#!/bin/sh
# Stands in for swiftc: "builds" a program that answers what its source says.
echo "$@" >> "$(dirname "$0")/builds"
for last; do :; done
source=$4
grep -q BROKEN "$source" && { echo "$source:3:1: error: cannot find 'BROKEN' in scope" >&2; exit 1; }
printf '#!/bin/sh\\necho "{\\\\"said\\\\": \\\\"%s\\\\", \\\\"args\\\\": \\\\"$*\\\\"}"\\n' "$(cat "$source")" > "$last"
chmod +x "$last"
"""


@unittest.skipIf(sys.platform == "win32", "the programs are built by a shell stand-in")
class TheProgramsAreBuiltFromTheirSource(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.swiftc = root / "swiftc"
        self.swiftc.write_text(SWIFTC)
        self.swiftc.chmod(self.swiftc.stat().st_mode | stat.S_IXUSR)
        self.source = root / "clip_tool.swift"
        self.source.write_text("first")
        self.tools = master.Tools(root / "bin", sources={"civvis-clip-tool": self.source,
                                                          "civvis-youtube-master": self.source},
                                  swiftc=str(self.swiftc))

    def builds(self):
        marks = Path(self.tmp.name) / "builds"
        return marks.read_text().splitlines() if marks.exists() else []

    def test_built_once_and_used_from_then_on(self):
        film = Path(self.tmp.name) / "a film.mov"
        self.assertEqual(self.tools.info(film), {"said": "first", "args": f"info {film}"})
        self.assertEqual(self.tools.info(film)["said"], "first")
        self.assertEqual(len(self.builds()), 1)
        self.assertTrue(self.builds()[0].startswith(f"-swift-version 5 -O {self.source} -o "))
        self.assertEqual(len(list((Path(self.tmp.name) / "bin").iterdir())), 1)

    def test_a_changed_source_is_built_again_and_the_old_program_goes(self):
        first = self.tools.path("civvis-clip-tool")
        self.source.write_text("second")
        second = self.tools.path("civvis-clip-tool")
        self.assertNotEqual(first, second)
        self.assertFalse(first.exists())
        self.assertEqual(self.tools.info("film.mov")["said"], "second")
        self.assertEqual(len(self.builds()), 2)

    def test_asking_where_a_picture_changes(self):
        with mock.patch.object(self.tools, "_answer", return_value={"at": 2.49}) as answer:
            self.assertEqual(self.tools.change("a.mov", "0.5,0.16,0.5,0.84", 0.392, 11.39), 2.49)
        self.assertEqual(answer.call_args[0][0], ["change", "a.mov", "0.5,0.16,0.5,0.84", "0.39", "11.39"])
        with mock.patch.object(self.tools, "_answer", return_value={"at": None}):
            self.assertIsNone(self.tools.change("a.mov", "0.5,0.16,0.5,0.84", 0.0, 10.0))

    def test_joining_names_the_output_first(self):
        self.assertEqual(self.tools.join("out.mov", ["a.mov", "b.mov"])["args"], "join out.mov a.mov b.mov")

    def test_a_source_that_does_not_build_is_why_there_is_no_master(self):
        self.source.write_text("BROKEN")
        with self.assertRaisesRegex(master.MasterError, "cannot build civvis-clip-tool from .*clip_tool.swift "
                                                        "\\(swiftc exit 1\\): .*cannot find 'BROKEN' in scope"):
            self.tools.info("film.mov")
        self.assertEqual(list((Path(self.tmp.name) / "bin").iterdir()), [])

    def test_no_compiler_is_why_there_is_no_master(self):
        tools = master.Tools(Path(self.tmp.name) / "bin", sources={"civvis-clip-tool": self.source},
                             swiftc=str(Path(self.tmp.name) / "no-swiftc"))
        with self.assertRaisesRegex(master.MasterError, "cannot build civvis-clip-tool: "):
            tools.info("film.mov")

    def test_a_program_that_answers_nothing(self):
        self.tools.path("civvis-clip-tool").write_text("#!/bin/sh\necho 'no film at x' >&2\nexit 1\n")
        with self.assertRaisesRegex(master.MasterError, "cannot read film.mov: no film at x"):
            self.tools.info("film.mov")

    def test_the_keeper_can_ask_for_them_to_be_built(self):
        out = io.StringIO()
        with mock.patch.object(master, "SOURCES", self.tools.sources), \
                mock.patch.object(master, "SWIFTC", str(self.swiftc)), redirect_stdout(out):
            self.assertEqual(master.main(["--build", str(Path(self.tmp.name) / "bin")]), 0)
            self.assertEqual(master.main(["--build", str(Path(self.tmp.name) / "bin")]), 0)
        self.assertRegex(out.getvalue().splitlines()[0],
                         r"^built: civvis-clip-tool-[0-9a-f]{12}, civvis-youtube-master-[0-9a-f]{12}$")
        self.assertEqual(len(self.builds()), 2, "one build each, and none the second time")

    def test_asked_to_build_what_cannot_be_built(self):
        self.source.write_text("BROKEN")
        out = io.StringIO()
        with mock.patch.object(master, "SOURCES", self.tools.sources), \
                mock.patch.object(master, "SWIFTC", str(self.swiftc)), redirect_stdout(out):
            self.assertEqual(master.main(["--build", str(Path(self.tmp.name) / "bin")]), 1)
        self.assertIn("cannot build civvis-clip-tool from", out.getvalue())

    def test_the_renderer_runs_below_the_live_game(self):
        with mock.patch.object(master.subprocess, "call", return_value=0) as call, \
                mock.patch.object(master, "TASKPOLICY", str(self.swiftc)):
            self.assertEqual(self.tools.render(["--in", "a.mov"]), 0)
        command = call.call_args[0][0]
        self.assertEqual(command[:2], [str(self.swiftc), "-b"])
        self.assertEqual(command[3:], ["--in", "a.mov"])


class TheRendererTakesWhatItIsGiven(unittest.TestCase):
    """The master step and the two Swift programs are built apart. These hold
    the words they share."""

    def test_every_option_the_master_step_passes_is_one_the_renderer_reads(self):
        source = (TOOLS / "recording" / "youtube_master.swift").read_text()
        for flag in ("--in", "--out", "--title", "--subtitle", "--start", "--dur", "--panels", "--hud"):
            self.assertIn(f'arg("{flag}")', source, flag)
        self.assertIn('a == "--cut"', source)

    def test_the_pictures_are_cut_out_and_share_one_height(self):
        source = (TOOLS / "recording" / "youtube_master.swift").read_text()
        self.assertIn("layer.setCropRectangle(crop, at: .zero)", source)
        self.assertIn("videoH = (W / (shapes[0] + shapes[1])).rounded(.down)", source)
        # Without --panels the renderer is what it was: one layer, the whole frame.
        self.assertIn("if panels.isEmpty {\n    let layer = AVMutableVideoCompositionLayerInstruction(assetTrack: track)",
                      source)

    def test_the_clip_tool_answers_what_is_asked_of_it(self):
        source = (TOOLS / "recording" / "clip_tool.swift").read_text()
        for command in ('case "info"', 'case "join"', 'case "frame"', 'case "change"'):
            self.assertIn(command, source)
        for key in ('"duration"', '"width"', '"height"', '"fps"', '"codec"'):
            self.assertIn(key, source)
        self.assertIn("AVAssetExportPresetPassthrough", source, "joining must not re-encode the game")

    def test_the_sources_the_master_step_builds_are_in_the_repository(self):
        for name, source in master.SOURCES.items():
            self.assertTrue(source.exists(), f"{name}: {source}")

    def test_the_story_module_asks_the_keeper_only_for_what_it_is_given(self):
        # on_screen_story stands in for the recording host's keeper with two names.
        import re
        source = (TOOLS / "recording" / "civvis_video_story.py").read_text()
        self.assertEqual(set(re.findall(r"\bK\.(\w+)", source)), {"CONTROL", "civ_name"})


if __name__ == "__main__":
    unittest.main()
