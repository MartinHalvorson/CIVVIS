"""The win-clip keeper: which games are recorded, and what becomes of each recording.

Operator, 2026-12-11: "make sure to save lv 8 non-diplo wins to desktop".
Operator, 2026-12-12: "are you saving youtube quality win videos to desktop?"
What reaches the Desktop is the master made from the recording
(test_ops_win_clip_master.py), and the recording itself only when no master
could be made.
"""
import io
import json
import os
import signal
import stat
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stdout
from datetime import datetime
from pathlib import Path
from unittest import mock

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
sys.path.insert(0, str(TOOLS / "ops"))
import win_clips  # noqa: E402


class RuleTest(unittest.TestCase):
    def test_the_operators_rule(self):
        rule, why = win_clips.parse_rule("LEVELS=8\nSKIP_VICTORIES=diplomatic\n")
        self.assertIsNone(why)
        self.assertEqual(rule.describe(), "Lv 8 wins except Diplomatic")
        self.assertTrue(rule.keeps(8, "science"))
        self.assertFalse(rule.keeps(8, "diplomatic"))
        self.assertFalse(rule.keeps(7, "science"))
        self.assertEqual(rule.area, "row")

    def test_the_words_an_operator_uses(self):
        rule, _ = win_clips.parse_rule(
            "# kept for the channel\nlevels = 7, 8\nSkip_Victories=Diplo score  # not these\nAREA=game\n")
        self.assertEqual(rule, win_clips.Rule({7, 8}, {"diplomatic", "score"}, "game"))
        everything, _ = win_clips.parse_rule("LEVELS=all\nSKIP_VICTORIES=none\n")
        self.assertEqual(everything.describe(), "wins at every level")
        self.assertTrue(everything.keeps(1, "diplomatic"))

    def test_a_rule_that_cannot_be_followed_records_nothing(self):
        # A typo must not become "record every game" or "keep what was to be skipped".
        for text, part in (
            ("LEVELS=8\n", "SKIP_VICTORIES= is missing"),
            ("SKIP_VICTORIES=diplomatic\n", "LEVELS= is missing"),
            ("LEVELS=9\nSKIP_VICTORIES=none\n", "'9'"),
            ("LEVELS=deity\nSKIP_VICTORIES=none\n", "'deity'"),
            ("LEVELS=\nSKIP_VICTORIES=none\n", "names no level"),
            ("LEVELS=8\nSKIP_VICTORIES=diplomatik\n", "'diplomatik'"),
            ("LEVELS=8\nSKIP_VICTORIES=none\nAREA=window\n", "'window'"),
            ("LEVELS=8\nSKIP_VICTORIES=none\nrecord everything\n", "line 3"),
        ):
            rule, why = win_clips.parse_rule(text)
            self.assertIsNone(rule, text)
            self.assertIn(part, why)

    def test_the_levels_are_the_ladders(self):
        import civ6_ladder
        self.assertEqual([name for name, _ in civ6_ladder.LADDER],
                         sorted(win_clips.LEVELS, key=win_clips.LEVELS.get))
        self.assertEqual(win_clips.LEVELS["DIFFICULTY_DEITY"], 8)


class Film:
    """What `screencapture -v` is to the keeper: a child that leaves its film when interrupted."""
    pid = 4242

    def __init__(self, path, area, alive=True):
        self.path, self.area, self.returncode = path, area, None if alive else 1

    def poll(self):
        return self.returncode


NOTE = "TITLE\nCIVVIS AI: Spain (Philip II) Culture Victory on Deity (Lv 8), turn 196\n"


class Master:
    """What the master step is to the keeper: a child that leaves a master and a receipt."""

    def __init__(self, folder, ok=True, done=True):
        self.folder, self.returncode, self.ended = folder, None, False
        if done:
            self.finish(ok)

    def finish(self, ok=True):
        if ok:
            (self.folder / "master.mp4").write_bytes(b"master")
            (self.folder / "note.txt").write_text(NOTE)
            receipt = {"ok": True, "summary": "3840x2160, 60 fps, HEVC, 14:05, 4.1 GB"}
        else:
            receipt = {"ok": False, "why": "the renderer failed (exit 1)"}
        (self.folder / "receipt.json").write_text(json.dumps(receipt))
        self.returncode = 0 if ok else 1

    def poll(self):
        return self.returncode

    def terminate(self):
        self.ended, self.returncode = True, -15

    kill = terminate


class KeeperCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.runs, self.desktop = root / "runs", root / "Desktop"
        self.control = self.runs / "control"
        self.control.mkdir(parents=True)
        self.lock = root / "game.lock"
        self.lock.mkdir()
        self.rule_path = root / "rule"
        self.rule_path.write_text("LEVELS=8\nSKIP_VICTORIES=diplomatic\n")
        self.now = 1_797_050_000.0
        self.films, self.said, self.free = [], [], 500 * 1024 ** 3
        self.recorder_alive = True
        self.masters, self.master_ok, self.master_done = [], [], True
        self.pictures = [[0, 61, 864, 514], [864, 120, 864, 455]]
        self.area = (0, 33, 1728, 542)
        self.asked, self.asks = None, []        # what the harness's command line says it was asked to play
        self.keeper = self.a_keeper()

    def a_keeper(self):
        root = Path(self.tmp.name)
        return win_clips.Keeper(
            rule_path=self.rule_path, off_switch=root / "off", runs=self.runs, desktop=self.desktop,
            game_lock=self.lock, installed_keeper=root / "installed/keeper.py",
            record=self.record, stop=self.stop, area=lambda area: self.area,
            pictures=lambda area: self.pictures, master=self.master,
            asked=lambda lock: self.asks.append(lock) or self.asked,
            clock=lambda: self.now, free_bytes=lambda path: self.free, say=self.said.append)

    def master(self, folder):
        # `master_ok` is how each attempt in turn ends; past its end every attempt makes a master.
        ok = self.master_ok[len(self.masters)] if len(self.masters) < len(self.master_ok) else True
        made = Master(folder, ok, self.master_done)
        self.masters.append(made)
        return made

    def record(self, path, area):
        film = Film(path, area, self.recorder_alive)
        self.films.append(film)
        return film

    def stop(self, film):
        if film.returncode is None:
            film.returncode = 0
            film.path.write_bytes(b"film")
        return True

    # -- the world the keeper reads

    def play(self, tag, difficulty="DIFFICULTY_DEITY", civ="CIVILIZATION_SPAIN", seat=True):
        run = self.control / tag
        run.mkdir(exist_ok=True)
        if seat:
            self.event(tag, kind="seat", civ=civ, leader="LEADER_PHILIP_II", difficulty=difficulty,
                       run=tag, t=self.now, map="Continents.lua", max_turns=250)
        (self.lock / "holder.json").write_text(json.dumps({"pid": os.getpid(), "tag": tag}))

    def event(self, tag, **fields):
        with (self.control / tag / "events.jsonl").open("a") as journal:
            journal.write(json.dumps(fields) + "\n")

    def end(self, tag, victory_type=None, won=True):
        if victory_type:
            self.event(tag, kind="victory", won=won, victory_type=victory_type, turn=196,
                       local_player=0, score=1683, t=self.now, utc="2026-12-12T04:32:12.977Z", run=tag)
        (self.lock / "holder.json").unlink()

    def on_desktop(self):
        return sorted(entry.name for entry in self.desktop.iterdir()) if self.desktop.exists() else []

    def staged(self):
        staging = self.runs / "win-clips" / "staging"
        return sorted(folder.name for folder in staging.iterdir() if folder.is_dir()) if staging.exists() else []

    def shelved(self):
        shelf = self.runs / "win-clips" / "mastered"
        return sorted(folder.name for folder in shelf.iterdir()) if shelf.exists() else []

    def win(self, tag, victory="VICTORY_CULTURE"):
        self.play(tag)
        self.keeper.poll()
        self.end(tag, victory)
        self.keeper.poll()

    def day(self):
        return datetime.fromtimestamp(self.now).strftime("%Y-%m-%d")


class WhatIsKept(KeeperCase):
    def test_a_level_eight_win_is_saved_to_the_desktop(self):
        tag = "civvis-t11-20261212T042013Z"
        self.play(tag)
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)
        self.assertEqual(self.films[0].area, (0, 33, 1728, 542))
        self.assertEqual(self.on_desktop(), [])
        self.now += 900
        self.keeper.poll()                      # still playing: nothing new
        self.assertEqual(len(self.films), 1)
        self.end(tag, "VICTORY_CULTURE")
        self.keeper.poll()
        label = f"lv 8 Spain Culture {self.day()}"
        # The master and its note, and not the recording it was made from.
        self.assertEqual(self.on_desktop(), [label + ".mp4", label + ".txt"])
        self.assertEqual((self.desktop / (label + ".mp4")).read_bytes(), b"master")
        self.assertEqual((self.desktop / (label + ".txt")).read_text(), NOTE)
        self.assertEqual(len(self.masters), 1)
        self.assertEqual(self.staged(), [])
        row = json.loads((self.runs / "win-clips" / "win-clips.jsonl").read_text().splitlines()[-1])
        self.assertTrue(row["kept"] and row["master"])
        self.assertEqual(row["files"], [str(self.desktop / (label + ".mp4"))])
        self.assertTrue(any(line.startswith(f"KEPT {tag}: a Lv 8 Culture win on turn 196") for line in self.said),
                        self.said)
        self.assertTrue(any(line == f"SAVED {tag}: {label}.mp4 (3840x2160, 60 fps, HEVC, 14:05, 4.1 GB)"
                            for line in self.said), self.said)

    def test_the_master_step_is_told_what_was_filmed_and_what_was_played(self):
        tag = "civvis-t11-20261212T043000Z"
        self.play(tag)
        self.keeper.poll()
        self.now += 900
        self.end(tag, "VICTORY_CULTURE")
        self.keeper.poll()
        folder = self.runs / "win-clips" / "mastered" / tag
        self.assertEqual(self.masters[0].folder, self.runs / "win-clips" / "staging" / tag)
        side = json.loads((folder / f"01 {tag}.json").read_text())
        self.assertEqual(side, {"tag": tag, "started": self.now - 900, "stopped": self.now,
                                "area": [0, 33, 1728, 542], "pictures": self.pictures})
        job = json.loads((folder / "job.json").read_text())
        self.assertEqual(job["runs"], [tag])
        self.assertEqual(job["control"], str(self.control))
        self.assertEqual(job["label"], f"lv 8 Spain Culture {self.day()}")
        self.assertEqual(job["seat"]["leader"], "LEADER_PHILIP_II")
        self.assertEqual(job["result"]["turn"], 196)
        self.assertEqual((folder / f"01 {tag}.mov").read_bytes(), b"film")

    def test_pictures_that_come_up_late_are_found(self):
        # The mirror's window can be restored after the game has loaded.
        tag = "civvis-t11-20261212T044000Z"
        late, self.pictures = self.pictures, None
        self.play(tag)
        self.keeper.poll()
        side = self.runs / "win-clips" / "staging" / tag / f"01 {tag}.json"
        self.assertIsNone(json.loads(side.read_text())["pictures"])
        asked = []
        self.keeper.pictures = lambda area: asked.append(area) or self.pictures
        self.now += 10
        self.keeper.poll()
        self.assertEqual(asked, [], "not every three seconds")
        self.now += win_clips.MEASURE_EVERY_S
        self.keeper.poll()
        self.assertEqual(asked, [(0, 33, 1728, 542)])
        self.pictures = late
        self.now += win_clips.MEASURE_EVERY_S
        self.keeper.poll()
        self.assertEqual(json.loads(side.read_text())["pictures"], late)
        self.now += 10 * win_clips.MEASURE_EVERY_S
        self.keeper.poll()
        self.assertEqual(len(asked), 2, "found: not asked for again")

    def test_pictures_that_never_come_up_are_not_asked_for_all_game(self):
        self.pictures = None
        asked = []
        self.keeper.pictures = lambda area: asked.append(area)
        self.play("civvis-t11-20261212T045000Z")
        for _ in range(3 * win_clips.MEASURE_TRIES):
            self.keeper.poll()
            self.now += win_clips.MEASURE_EVERY_S
        self.assertEqual(len(asked), win_clips.MEASURE_TRIES)

    def test_the_recording_a_master_was_made_from_is_kept_for_a_while(self):
        tags = [f"civvis-t12-202612{day:02d}T000000Z" for day in range(1, win_clips.KEEP_MASTERED + 3)]
        for tag in tags:
            self.now += 3600
            self.win(tag)
            os.utime(self.runs / "win-clips" / "mastered" / tag, (self.now, self.now))
        self.assertEqual(self.shelved(), tags[-win_clips.KEEP_MASTERED:])
        self.assertEqual(len([name for name in self.on_desktop() if name.endswith(".mp4")]), len(tags))

    def test_every_victory_but_the_skipped_one(self):
        for n, (victory, word) in enumerate((("VICTORY_TECHNOLOGY", "Science"), ("VICTORY_CONQUEST", "Domination"),
                                             ("VICTORY_RELIGIOUS", "Religious"), ("VICTORY_SCORE", "Score"))):
            tag = f"civvis-t12-2026121{n}T000000Z"
            self.play(tag)
            self.keeper.poll()
            self.end(tag, victory)
            self.keeper.poll()
            self.assertIn(f"lv 8 Spain {word} {self.day()}.mp4", self.on_desktop())

    def test_a_diplomatic_win_is_not_kept(self):
        tag = "civvis-t11-20261212T050000Z"
        self.play(tag)
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)
        self.end(tag, "VICTORY_DIPLOMATIC")
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [])
        self.assertEqual(self.staged(), [])
        self.assertTrue(any("Diplomatic win is not one to keep" in line for line in self.said), self.said)

    def test_a_loss_is_not_kept(self):
        tag = "civvis-t11-20261212T051000Z"
        self.play(tag)
        self.keeper.poll()
        self.end(tag, "VICTORY_TECHNOLOGY", won=False)
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [])
        self.assertEqual(self.staged(), [])

    def test_a_lower_level_is_never_recorded(self):
        tag = "civvis-t11-20261212T052000Z"
        self.play(tag, "DIFFICULTY_IMMORTAL")
        for _ in range(3):
            self.keeper.poll()
        self.end(tag, "VICTORY_CULTURE")
        self.keeper.poll()
        self.assertEqual(self.films, [])
        self.assertEqual(self.on_desktop(), [])
        self.assertEqual(sum("not recorded" in line for line in self.said), 1, self.said)

    def test_a_second_win_of_the_same_kind_does_not_replace_the_first(self):
        for tag in ("civvis-t11-20261212T060000Z", "civvis-t11-20261212T063000Z"):
            self.play(tag)
            self.keeper.poll()
            self.end(tag, "VICTORY_CULTURE")
            self.keeper.poll()
        label = f"lv 8 Spain Culture {self.day()}"
        self.assertEqual(self.on_desktop(), [label + " (2).mp4", label + " (2).txt", label + ".mp4", label + ".txt"])


class WhenNothingIsRecorded(KeeperCase):
    def played_through(self, tag="civvis-t11-20261212T070000Z"):
        self.play(tag)
        self.keeper.poll()
        self.end(tag, "VICTORY_CULTURE")
        self.keeper.poll()

    def test_no_rule_no_recording(self):
        self.rule_path.unlink()
        self.played_through()
        self.assertEqual(self.films, [])
        self.assertEqual(self.on_desktop(), [])

    def test_a_rule_with_a_typo_records_nothing_and_says_so_once(self):
        self.rule_path.write_text("LEVELS=8\nSKIP_VICTORIES=diplomatik\n")
        self.played_through()
        self.assertEqual(self.films, [])
        self.assertEqual(sum("cannot be followed" in line for line in self.said), 1, self.said)

    def test_the_off_switch(self):
        (Path(self.tmp.name) / "off").touch()
        self.played_through()
        self.assertEqual(self.films, [])

    def test_the_installed_recorder_owns_its_host(self):
        installed = Path(self.tmp.name) / "installed"
        installed.mkdir()
        (installed / "keeper.py").touch()
        self.played_through()
        self.assertEqual(self.films, [])
        self.assertTrue(any("standing by" in line for line in self.said), self.said)

    def test_setup_is_not_recorded_and_the_game_is(self):
        tag = "civvis-t11-20261212T071000Z"
        self.play(tag, seat=False)
        self.keeper.poll()
        self.assertEqual(self.films, [])
        self.play(tag)                          # the game loads: its seat record arrives
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)

    def test_a_game_already_decided_is_not_recorded(self):
        tag = "civvis-t11-20261212T072000Z"
        self.play(tag)
        self.event(tag, kind="victory", won=True, victory_type="VICTORY_CULTURE", turn=196, local_player=0)
        self.keeper.poll()
        self.assertEqual(self.films, [])

    def test_a_full_disk_is_not_filled(self):
        self.free = 5 * 1024 ** 3
        self.play("civvis-t11-20261212T073000Z")
        self.keeper.poll()
        self.assertEqual(self.films, [])
        self.free = 500 * 1024 ** 3             # room again: the game still in play is recorded
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)
        self.free = 5 * 1024 ** 3               # and a recording is stopped before the disk is full
        self.keeper.poll()
        self.assertIsNone(self.keeper.recording)
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)

    def test_a_recorder_that_will_not_run_is_not_started_every_poll(self):
        self.recorder_alive = False
        self.play("civvis-t11-20261212T074000Z")
        for _ in range(5):
            self.keeper.poll()
        self.assertEqual(len(self.films), 1)
        self.assertEqual(sum("stopped by itself" in line for line in self.said), 1, self.said)

    def test_a_dead_harness_holds_no_game(self):
        self.play("civvis-t11-20261212T075000Z")
        (self.lock / "holder.json").write_text(json.dumps({"pid": 2 ** 22 + 12345, "tag": "x"}))
        self.assertIsNone(win_clips.live_game(self.lock))


class AGameThatIsReloaded(KeeperCase):
    def test_both_halves_of_a_reloaded_win_are_saved(self):
        tag = "civvis-t12-20261211T232615Z"
        self.play(tag)
        self.keeper.poll()
        self.end(tag)                           # a reload: the first run ends with no result
        self.keeper.poll()
        self.assertEqual(self.staged(), [tag])
        self.assertEqual(self.on_desktop(), [])
        self.now += 120
        self.play(tag + "-cont1")
        self.keeper.poll()
        self.assertEqual(len(self.films), 2)
        self.end(tag + "-cont1", "VICTORY_TECHNOLOGY")
        self.keeper.poll()
        label = f"lv 8 Spain Science {self.day()}"
        # One master of both runs: the master step joins them.
        self.assertEqual(self.on_desktop(), [label + ".mp4", label + ".txt"])
        self.assertEqual(len(self.masters), 1)
        folder = self.runs / "win-clips" / "mastered" / tag
        self.assertEqual(json.loads((folder / "job.json").read_text())["runs"], [tag, tag + "-cont1"])
        self.assertEqual(sorted(path.name for path in folder.glob("*.mov")), [f"01 {tag}.mov", f"02 {tag}-cont1.mov"])
        self.assertEqual(json.loads((folder / f"02 {tag}-cont1.json").read_text())["tag"], tag + "-cont1")
        self.assertEqual(self.staged(), [])

    def test_a_game_that_never_ends_is_given_up_after_the_grace(self):
        tag = "civvis-t12-20261212T000000Z"
        self.play(tag)
        self.keeper.poll()
        self.end(tag)
        self.keeper.poll()
        self.assertEqual(self.staged(), [tag])
        film = next((self.runs / "win-clips" / "staging" / tag).glob("*.mov"))
        old = time.time() - win_clips.CONTINUATION_GRACE_S - 60
        self.now = time.time()
        os.utime(film, (old, old))
        os.utime(film.parent, (old, old))
        self.keeper.poll()
        self.assertEqual(self.staged(), [])
        self.assertEqual(self.on_desktop(), [])
        self.assertTrue(any("ended with no result" in line for line in self.said), self.said)

    def test_the_next_game_does_not_wait_for_the_last(self):
        first, second = "civvis-t12-20261212T010000Z", "civvis-t12-20261212T013000Z"
        self.play(first)
        self.keeper.poll()
        self.end(first)                         # no result yet
        self.play(second)
        self.keeper.poll()
        self.assertEqual(len(self.films), 2)
        self.assertEqual(self.staged(), [first, second])
        self.end(second, "VICTORY_CULTURE")
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mp4", f"lv 8 Spain Culture {self.day()}.txt"])
        self.assertEqual(self.staged(), [first])


class AWinWithNoFilm(KeeperCase):
    def stop(self, film):
        film.returncode = 143                   # ended without writing anything
        return False

    def test_it_is_said_plainly(self):
        tag = "civvis-t11-20261212T053828Z"     # the Science win this keeper first lost
        self.play(tag)
        self.keeper.poll()
        self.end(tag, "VICTORY_TECHNOLOGY")
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [])
        self.assertTrue(any("NO FILM WAS WRITTEN, the recorder had to be ended" in line for line in self.said), self.said)
        self.assertTrue(any("it was WON, and there is no film of it" in line for line in self.said), self.said)
        row = json.loads((self.runs / "win-clips" / "win-clips.jsonl").read_text().splitlines()[-1])
        self.assertFalse(row["kept"])


class WhenTheDesktopRefuses(KeeperCase):
    def test_the_win_stays_staged_and_is_saved_when_it_can_be(self):
        self.desktop.write_text("not a folder")
        tag = "civvis-t11-20261212T080000Z"
        self.play(tag)
        self.keeper.poll()
        self.end(tag, "VICTORY_CULTURE")
        self.keeper.poll()
        self.keeper.poll()
        self.assertEqual(self.staged(), [tag])
        self.assertEqual(sum("cannot save" in line for line in self.said), 1, self.said)
        self.desktop.unlink()
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mp4", f"lv 8 Spain Culture {self.day()}.txt"])
        self.assertEqual(self.staged(), [])
        self.assertEqual(len(self.masters), 1, "the master is made once, however often the Desktop refuses")


class TheFirstTurn(KeeperCase):
    """Turn 1 begins with the seat record. A recorder started on that record
    films from turn 2, so it is started when the game's journal starts, on the
    level the harness was asked to play."""

    TAG = "civvis-t12-20261212T180000Z"

    def loading(self, asked="DIFFICULTY_DEITY", journal=True):
        self.asked = asked
        self.play(self.TAG, seat=False)
        if journal:
            self.event(self.TAG, kind="map_view", run=self.TAG, utc="2026-12-12T18:00:48.100Z")

    def seat(self, difficulty="DIFFICULTY_DEITY"):
        self.event(self.TAG, kind="seat", civ="CIVILIZATION_SPAIN", leader="LEADER_PHILIP_II", difficulty=difficulty,
                   run=self.TAG, t=self.now, map="Continents.lua", max_turns=250)

    def side(self, number=1):
        return json.loads((self.runs / "win-clips" / "staging" / self.TAG / f"{number:02d} {self.TAG}.json").read_text())

    def test_the_recorder_runs_before_the_seat_is_loaded(self):
        self.loading()
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)
        self.assertTrue(any(line.startswith(f"recording {self.TAG} (asked for at Lv 8; its seat is not loaded yet) "
                                            "area 0,33,1728,542") for line in self.said), self.said)
        self.assertIsNone(self.side()["pictures"])
        self.now += 2.5
        self.seat()
        self.keeper.poll()
        self.assertEqual(len(self.films), 1, "the same recording goes on")
        self.assertIn(f"{self.TAG} is Lv 8 Spain; it is recorded from before its first turn", self.said)
        folder = self.runs / "win-clips" / "staging" / self.TAG
        self.assertEqual(json.loads((folder / "seat.json").read_text())["leader"], "LEADER_PHILIP_II")
        # The harness puts the window in the operator's frame when the seat
        # loads: where the pictures are is asked once that is done.
        self.assertIsNone(self.side()["pictures"])
        self.now += win_clips.SETTLE_S
        self.keeper.poll()
        self.assertEqual(self.side()["pictures"], self.pictures)
        self.assertEqual(self.side()["started"], self.now - win_clips.SETTLE_S - 2.5)
        self.end(self.TAG, "VICTORY_TECHNOLOGY")
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Science {self.day()}.mp4", f"lv 8 Spain Science {self.day()}.txt"])

    def test_a_game_that_is_loading_is_watched_closely(self):
        self.loading(journal=False)
        self.keeper.poll()
        self.assertEqual(self.films, [])
        self.assertEqual(self.keeper.nap(), win_clips.FAST_POLL_S)
        self.event(self.TAG, kind="map_view", run=self.TAG)
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)
        self.assertEqual(self.keeper.nap(), win_clips.POLL_S)
        self.assertLess(win_clips.FAST_POLL_S, 0.5, "the journal starts 2.3 s before turn 1")

    def test_a_game_at_another_level_is_not_watched_closely_nor_recorded(self):
        self.loading(asked="DIFFICULTY_IMMORTAL")
        self.keeper.poll()
        self.assertEqual(self.films, [])
        self.assertEqual(self.keeper.nap(), win_clips.POLL_S)
        self.seat("DIFFICULTY_IMMORTAL")
        self.keeper.poll()
        self.assertEqual(self.films, [])
        self.assertTrue(any("is Lv 7 (DIFFICULTY_IMMORTAL); not recorded" in line for line in self.said), self.said)

    def test_a_level_that_cannot_be_read_waits_for_the_seat(self):
        self.loading(asked=None)
        self.keeper.poll()
        self.assertEqual(self.films, [])
        self.assertEqual(self.keeper.nap(), win_clips.POLL_S)
        self.seat()
        self.keeper.poll()
        self.assertEqual(len(self.films), 1)
        self.assertEqual(self.side()["pictures"], self.pictures)

    def test_the_harness_is_asked_once_a_game(self):
        self.loading(journal=False)
        for _ in range(40):
            self.keeper.poll()
        self.assertEqual(len(self.asks), 1)

    def test_a_seat_at_another_level_than_was_asked_for_is_not_kept(self):
        self.loading()
        self.keeper.poll()
        self.seat("DIFFICULTY_KING")
        self.keeper.poll()
        self.assertIsNone(self.keeper.recording)
        self.assertEqual(self.films[0].returncode, 0)
        self.assertEqual(self.staged(), [])
        self.assertTrue(any(line == f"dropped the recording of {self.TAG}: it is Lv 5 (DIFFICULTY_KING), not the "
                            "level its harness was asked to play" for line in self.said), self.said)
        self.keeper.poll()
        self.assertEqual(len(self.films), 1, "and it is not recorded again")

    def test_a_game_let_go_before_its_seat_leaves_nothing(self):
        self.loading()
        self.keeper.poll()
        self.end(self.TAG)
        self.keeper.poll()
        self.assertEqual(self.staged(), [])
        self.assertTrue(any("its harness let go of the game before its seat was loaded" in line
                            for line in self.said), self.said)

    def test_a_seat_that_never_comes(self):
        self.loading()
        self.keeper.poll()
        self.now += win_clips.SEAT_WAIT_S + 1
        self.keeper.poll()
        self.assertEqual(self.staged(), [])
        self.assertTrue(any("no seat was loaded in 5 minutes" in line for line in self.said), self.said)
        self.keeper.poll()
        self.assertEqual(len(self.films), 1, "not started again on the same guess")
        self.seat()
        self.keeper.poll()
        self.assertEqual(len(self.films), 2, "the seat record itself is still enough")

    def test_a_window_moved_when_the_seat_loads_is_recorded_again(self):
        self.loading()
        self.area = (0, 33, 1728, 600)          # where the window is during setup
        self.keeper.poll()
        self.seat()
        self.area = (0, 33, 1728, 542)          # the operator's frame
        self.keeper.poll()
        self.now += win_clips.SETTLE_S
        self.keeper.poll()
        self.assertTrue(any("the game's window was moved when its seat loaded" in line for line in self.said), self.said)
        self.keeper.poll()
        self.assertEqual([film.area for film in self.films], [(0, 33, 1728, 600), (0, 33, 1728, 542)])
        folder = self.runs / "win-clips" / "staging" / self.TAG
        self.assertEqual(sorted(path.name for path in folder.glob("*.mov")), [])  # the first is gone; the second is being filmed
        self.assertEqual(self.side()["area"], [0, 33, 1728, 542])
        self.assertEqual(self.side()["pictures"], self.pictures)

    def test_a_keeper_stopped_before_the_seat_leaves_nothing(self):
        self.loading()
        self.keeper.poll()
        self.keeper.close()
        self.assertEqual(self.staged(), [])

    def test_what_the_harness_was_asked_to_play(self):
        (self.lock / "holder.json").write_text(json.dumps({"pid": 4242, "tag": self.TAG}))
        for command, difficulty in (
                ("python -u civ6_play.py --tag x --difficulty DIFFICULTY_DEITY --map Continents.lua", "DIFFICULTY_DEITY"),
                ("python -u civ6_play.py --difficulty=DIFFICULTY_KING --players 6", "DIFFICULTY_KING"),
                ("python -u civ6_play.py --tag x --players 6", None), ("", None)):
            with self.subTest(command=command):
                with mock.patch.object(win_clips.subprocess, "run", return_value=mock.Mock(stdout=command)) as run:
                    self.assertEqual(win_clips.asked_difficulty(self.lock), difficulty)
                self.assertEqual(run.call_args[0][0], ["ps", "-o", "command=", "-p", "4242"])
        (self.lock / "holder.json").unlink()
        self.assertIsNone(win_clips.asked_difficulty(self.lock))


class TheMasterStep(KeeperCase):
    """A master takes about as long as the game did, beside the games that follow."""

    def test_nothing_is_saved_until_the_master_is_made(self):
        self.master_done = False
        tag = "civvis-t11-20261212T100000Z"
        self.win(tag)
        self.keeper.poll()
        self.assertEqual(len(self.masters), 1)
        self.assertEqual(self.on_desktop(), [])
        self.assertEqual(self.staged(), [tag])
        self.masters[0].finish()
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mp4", f"lv 8 Spain Culture {self.day()}.txt"])
        self.assertTrue(any(line.startswith(f"mastered {tag}: 3840x2160") for line in self.said), self.said)

    def test_the_next_game_is_recorded_while_a_master_is_made(self):
        self.master_done = False
        first, second = "civvis-t11-20261212T101000Z", "civvis-t11-20261212T104000Z"
        self.win(first)
        self.play(second)
        self.keeper.poll()
        self.assertEqual(len(self.films), 2)
        self.assertEqual(self.keeper.recording["tag"], second)
        self.assertEqual(self.keeper.mastering["base"], first)

    def test_one_master_at_a_time(self):
        self.master_done = False
        first, second = "civvis-t11-20261212T110000Z", "civvis-t11-20261212T113000Z"
        self.win(first)
        self.win(second)
        self.assertEqual([made.folder.name for made in self.masters], [first])
        self.masters[0].finish()
        self.keeper.poll()
        self.assertEqual([made.folder.name for made in self.masters], [first, second])
        self.masters[1].finish()
        self.keeper.poll()
        self.assertEqual(len([name for name in self.on_desktop() if name.endswith(".mp4")]), 2)

    def test_a_master_that_fails_is_made_again(self):
        self.master_ok = [False]
        tag = "civvis-t11-20261212T120000Z"
        self.win(tag)
        self.assertEqual(len(self.masters), 2)
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mp4", f"lv 8 Spain Culture {self.day()}.txt"])
        self.assertTrue(any(line == f"the master of {tag} was NOT made: the renderer failed (exit 1)"
                            for line in self.said), self.said)

    def test_a_win_no_master_can_be_made_of_is_saved_as_it_was_recorded(self):
        self.master_ok = [False] * win_clips.MASTER_ATTEMPTS
        tag = "civvis-t11-20261212T123000Z"
        self.win(tag)
        self.assertEqual(len(self.masters), win_clips.MASTER_ATTEMPTS)
        label = f"lv 8 Spain Culture {self.day()}"
        self.assertEqual(self.on_desktop(), [label + ".mov", label + ".txt"])
        self.assertEqual((self.desktop / (label + ".mov")).read_bytes(), b"film")
        note = (self.desktop / (label + ".txt")).read_text()
        self.assertIn("Spain (Philip Ii) won a Culture victory on turn 196 at level 8 (Deity).", note)
        self.assertIn("THIS IS NOT A YOUTUBE MASTER. No master could be made:\n  the renderer failed (exit 1)", note)
        self.assertIn(f"Game: {tag}", note)
        self.assertEqual(self.staged(), [])
        row = json.loads((self.runs / "win-clips" / "win-clips.jsonl").read_text().splitlines()[-1])
        self.assertTrue(row["kept"])
        self.assertFalse(row["master"])
        self.assertEqual(row["why"], "the renderer failed (exit 1)")

    def test_both_recordings_of_a_reloaded_win_no_master_can_be_made_of(self):
        self.master_ok = [False] * win_clips.MASTER_ATTEMPTS
        tag = "civvis-t12-20261212T124000Z"
        self.play(tag)
        self.keeper.poll()
        self.end(tag)
        self.keeper.poll()
        self.now += 120
        self.win(tag + "-cont1", "VICTORY_TECHNOLOGY")
        label = f"lv 8 Spain Science {self.day()}"
        self.assertEqual(self.on_desktop(), [label + " part 1 of 2.mov", label + " part 2 of 2.mov", label + ".txt"])
        self.assertIn(f"Game: {tag}, {tag}-cont1", (self.desktop / (label + ".txt")).read_text())

    def test_a_master_step_that_dies_without_a_word_counts_as_failed(self):
        self.master_done = False
        tag = "civvis-t11-20261212T130000Z"
        self.win(tag)
        self.masters[0].returncode = -9
        self.keeper.poll()
        self.assertTrue(any("stopped with no receipt (-9)" in line for line in self.said), self.said)
        self.assertEqual(len(self.masters), 2)
        self.masters[1].finish()
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mp4", f"lv 8 Spain Culture {self.day()}.txt"])

    def test_a_master_that_never_ends_is_ended(self):
        self.master_done = False
        tag = "civvis-t11-20261212T133000Z"
        self.win(tag)
        self.now += win_clips.MASTER_LIMIT_S + 60
        self.keeper.poll()
        self.assertTrue(self.masters[0].ended)
        self.assertTrue(any("ended by the keeper after 8 hours" in line for line in self.said), self.said)
        self.assertEqual(len(self.masters), 2)

    def test_stopping_the_keeper_leaves_the_master_at_its_work(self):
        self.master_done = False
        tag = "civvis-t11-20261212T140000Z"
        self.win(tag)
        self.keeper.close()
        self.assertFalse(self.masters[0].ended)

    def test_the_next_keeper_waits_for_a_master_the_last_one_started(self):
        self.master_done = False
        tag = "civvis-t11-20261212T143000Z"
        self.win(tag)
        folder = self.runs / "win-clips" / "staging" / tag
        # The earlier keeper's master step, still at work.
        working = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)", "win_clip_master.py"])
        self.addCleanup(working.wait)
        self.addCleanup(working.kill)
        (folder / "master.pid").write_text(json.dumps({"pid": working.pid}))
        keeper = self.a_keeper()
        keeper.poll()
        self.assertEqual(len(self.masters), 1, "it is not started a second time")
        self.assertEqual(keeper.mastering["base"], tag)
        self.assertTrue(any(f"waiting for the master of {tag} an earlier keeper started" in line
                            for line in self.said), self.said)
        self.masters[0].finish()
        working.kill()
        working.wait()
        keeper.poll()
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mp4", f"lv 8 Spain Culture {self.day()}.txt"])

    def test_a_master_whose_step_is_gone_is_started_again_by_the_next_keeper(self):
        self.master_done = False
        tag = "civvis-t11-20261212T150000Z"
        self.win(tag)
        keeper = self.a_keeper()                # the first keeper and its master step are gone
        keeper.poll()
        self.assertEqual(len(self.masters), 2)

    def test_a_master_that_went_missing_is_made_again(self):
        self.master_done = False
        tag = "civvis-t11-20261212T153000Z"
        self.win(tag)
        self.masters[0].finish()
        (self.runs / "win-clips" / "staging" / tag / "master.mp4").unlink()
        self.keeper.poll()
        self.keeper.poll()
        self.assertEqual(len(self.masters), 2)

    def test_a_kept_win_is_mastered_even_after_recording_is_turned_off(self):
        self.master_done = False
        tag = "civvis-t11-20261212T160000Z"
        self.win(tag)
        self.rule_path.unlink()
        self.masters[0].finish()
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mp4", f"lv 8 Spain Culture {self.day()}.txt"])


class TheMastersPrograms(KeeperCase):
    """Built when the keeper starts: a host with no compiler says so then."""

    def test_they_are_built_when_the_keeper_starts(self):
        asked = []

        def run(command, **how):
            asked.append(command)
            return mock.Mock(returncode=0, stdout="built: civvis-clip-tool-0a1b, civvis-youtube-master-2c3d\n", stderr="")
        self.keeper.prepare(run=run)
        self.assertEqual(asked, [[sys.executable, str(win_clips.MASTER), "--build",
                                  str(self.runs / "win-clips" / "bin")]])
        self.assertIn("the master's programs are ready (built: civvis-clip-tool-0a1b, civvis-youtube-master-2c3d)",
                      self.said)

    def test_a_host_that_cannot_build_them_says_what_that_means(self):
        self.keeper.prepare(run=lambda command, **how: mock.Mock(
            returncode=1, stdout="cannot build civvis-clip-tool: [Errno 2] No such file or directory: '/usr/bin/swiftc'\n",
            stderr=""))
        self.assertTrue(any(line.startswith("THE MASTER'S PROGRAMS CANNOT BE BUILT (cannot build civvis-clip-tool:")
                            and line.endswith("saved as it was recorded and not as a master")
                            for line in self.said), self.said)

    def test_a_build_that_cannot_even_be_run(self):
        def run(command, **how):
            raise OSError("no python")
        self.keeper.prepare(run=run)
        self.assertTrue(any("CANNOT BE BUILT (no python)" in line for line in self.said), self.said)

    def test_nothing_is_built_where_nothing_is_recorded(self):
        self.rule_path.unlink()
        self.keeper.prepare(run=lambda command, **how: self.fail("no rule, no build"))


class ThePicturesInTheRecording(unittest.TestCase):
    """The recording is of the screen. The master shows the game's picture and
    the mirror's page, and neither window's title bar, tabs or address bar."""

    AREA = (0, 33, 1728, 542)
    GAME = (0, 33, 864, 542)
    PAGE = (864, 120, 864, 455)

    def test_the_game_without_its_title_bar_and_the_page_without_its_browser(self):
        self.assertEqual(win_clips.choose_pictures(self.AREA, self.GAME, [self.PAGE]),
                         [[0, 61, 864, 514], [864, 120, 864, 455]])

    def test_the_page_is_the_one_beside_the_game(self):
        elsewhere, behind = (100, 700, 1200, 400), (0, 120, 864, 455)
        self.assertEqual(win_clips.choose_pictures(self.AREA, self.GAME, [elsewhere, behind, self.PAGE])[1],
                         list(self.PAGE))

    def test_with_no_page_beside_the_game_nothing_is_cut(self):
        self.assertIsNone(win_clips.choose_pictures(self.AREA, self.GAME, []))
        self.assertIsNone(win_clips.choose_pictures(self.AREA, self.GAME, [(100, 700, 1200, 400)]))
        self.assertIsNone(win_clips.choose_pictures(self.AREA, None, [self.PAGE]))
        self.assertIsNone(win_clips.choose_pictures(None, self.GAME, [self.PAGE]))

    def test_a_game_alone_in_its_recording_has_no_page(self):
        self.assertIsNone(win_clips.choose_pictures(self.GAME, self.GAME, [self.PAGE]))

    def test_what_the_browser_answers_is_read_as_rectangles(self):
        answer = mock.Mock(stdout="864 120 864 455\n\nnot a rectangle\n0 61.5 300 200\n")
        with mock.patch.object(win_clips.subprocess, "run", return_value=answer) as run:
            self.assertEqual(win_clips.browser_pages(), [(864, 120, 864, 455), (0, 62, 300, 200)])
        self.assertEqual(run.call_args[0][0][:3], ["/usr/bin/osascript", "-l", "JavaScript"])

    def test_a_measurement_that_fails_does_not_stop_the_recording(self):
        with mock.patch.object(win_clips, "browser_pages", side_effect=OSError("no osascript")), \
                mock.patch.object(win_clips, "log") as said:
            self.assertIsNone(win_clips.picture_rects(self.AREA))
        self.assertIn("the master will show the whole recording", said.call_args[0][0])
        self.assertIsNone(win_clips.picture_rects(None))


class StoppingTheKeeper(KeeperCase):
    def test_a_keeper_that_stops_ends_its_recording(self):
        self.play("civvis-t11-20261212T090000Z")
        self.keeper.poll()
        self.keeper.close()
        self.assertEqual(self.films[0].returncode, 0)
        self.assertIsNone(self.keeper.recording)

    def test_turning_recording_off_stops_it(self):
        tag = "civvis-t11-20261212T091000Z"
        self.play(tag)
        self.keeper.poll()
        self.rule_path.unlink()
        self.keeper.poll()
        self.assertIsNone(self.keeper.recording)
        self.end(tag, "VICTORY_CULTURE")
        self.keeper.poll()
        self.assertEqual(self.on_desktop(), [])
        self.assertEqual(self.staged(), [])


RECORDER = """#!/bin/sh
# Stands in for `screencapture -v`: films until interrupted, then leaves its film.
for last; do :; done
echo "$@" > "$last.args"
trap 'echo film > "$last"; exit 0' INT
trap 'exit 143' TERM
while :; do sleep 0.05; done
"""


@unittest.skipIf(sys.platform == "win32", "the recorder is macOS's screencapture")
class TheRecorderItself(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.recorder = Path(self.tmp.name) / "screencapture"
        self.recorder.write_text(RECORDER)
        self.recorder.chmod(self.recorder.stat().st_mode | stat.S_IXUSR)
        self.film = Path(self.tmp.name) / "01 game.mov"

    def started(self, area):
        with mock.patch.object(win_clips, "SCREENCAPTURE", str(self.recorder)):
            child = win_clips.start_recorder(self.film, area)
        self.addCleanup(lambda: child.poll() is None and child.kill())
        args = Path(str(self.film) + ".args")
        deadline = time.time() + 10
        while not args.exists() and time.time() < deadline:
            time.sleep(0.02)
        time.sleep(0.2)                         # the traps are set after the arguments are written
        return child, args.read_text().split()

    def test_it_films_an_area_until_interrupted(self):
        child, args = self.started((0, 33, 1728, 542))
        self.assertEqual(args[:4], ["-v", "-x", "-R", "0,33,1728,542"])
        # Given `-V`, the real recorder ignores the interrupt and its film is lost.
        self.assertNotIn("-V", args)
        self.assertFalse(self.film.exists())
        self.assertTrue(win_clips.stop_recorder(child))
        self.assertEqual(self.film.read_text(), "film\n")

    def test_the_whole_display_has_no_area(self):
        child, args = self.started(None)
        self.assertNotIn("-R", args)
        self.assertTrue(win_clips.stop_recorder(child))

    def test_a_recorder_that_ignores_the_interrupt_is_ended_and_said_to_be_unfinished(self):
        self.recorder.write_text(RECORDER.replace("trap 'echo film > \"$last\"; exit 0' INT", "trap '' INT"))
        child, _ = self.started(None)
        self.assertFalse(win_clips.stop_recorder(child, wait=0.5))
        self.assertIsNotNone(child.poll())
        self.assertFalse(self.film.exists())


    def test_a_recorder_whose_keeper_is_killed_ends_itself_and_keeps_its_film(self):
        # Kill the sleeper itself. A shell can leave sleep running with
        # the test runner's output pipe open for the rest of the 30 seconds.
        keeper = subprocess.Popen(["sleep", "30"])
        self.addCleanup(keeper.wait, timeout=5)
        self.addCleanup(lambda: keeper.poll() is None and keeper.kill())
        with mock.patch.object(win_clips, "SCREENCAPTURE", str(self.recorder)), \
                mock.patch.object(win_clips, "GUARD_NAP_S", 1):
            child = win_clips.start_recorder(self.film, None, keeper=keeper.pid)
        self.addCleanup(lambda: child.poll() is None and child.kill())
        deadline = time.time() + 10
        while not Path(str(self.film) + ".args").exists() and time.time() < deadline:
            time.sleep(0.02)
        time.sleep(0.5)
        self.assertIsNone(child.poll(), "the recorder films while its keeper lives")
        keeper.kill()
        keeper.wait()
        child.wait(timeout=15)
        self.assertEqual(self.film.read_text(), "film\n")
        child.guard.wait(timeout=10)

    def test_the_guard_is_gone_when_the_recorder_is_stopped(self):
        child, _ = self.started(None)
        self.assertIsNone(child.guard.poll())
        self.assertTrue(win_clips.stop_recorder(child))
        self.assertIsNotNone(child.guard.poll())

    def test_a_recorder_left_by_a_killed_keeper_is_ended_by_the_next(self):
        # Killed outright, a keeper cannot interrupt its recorder. The next one
        # does, and the film is settled like any other.
        runs = Path(self.tmp.name) / "runs"
        staging = runs / "win-clips" / "staging"
        self.film = staging / "civvis-t11-x" / "01 civvis-t11-x.mov"
        self.film.parent.mkdir(parents=True)
        child, _ = self.started(None)
        (staging / "recorder.pid").write_text(f"{child.pid}\n{self.film}\n")
        said = []
        keeper = win_clips.Keeper(runs=runs, rule_path=runs / "rule", off_switch=runs / "off",
                                  desktop=runs / "Desktop", game_lock=runs / "lock",
                                  installed_keeper=runs / "none.py", say=said.append)
        keeper.end_stale_recorder()
        child.wait(timeout=10)
        self.assertEqual(self.film.read_text(), "film\n")
        self.assertFalse((staging / "recorder.pid").exists())
        self.assertTrue(any("earlier keeper" in line for line in said), said)

    def test_a_pid_that_is_no_longer_the_recorder_is_left_alone(self):
        runs = Path(self.tmp.name) / "runs"
        staging = runs / "win-clips" / "staging"
        staging.mkdir(parents=True)
        (staging / "recorder.pid").write_text(f"{os.getpid()}\n{staging}/01 game.mov\n")
        keeper = win_clips.Keeper(runs=runs, rule_path=runs / "rule", off_switch=runs / "off",
                                  desktop=runs / "Desktop", game_lock=runs / "lock",
                                  installed_keeper=runs / "none.py", say=lambda line: None)
        keeper.end_stale_recorder()             # this test process is still here to assert it
        self.assertFalse((staging / "recorder.pid").exists())


class TheAreaRecorded(unittest.TestCase):
    def area(self, area, game=(0, 33, 864, 542), desktop=(1728, 1117)):
        window = mock.Mock(game_window=mock.Mock(return_value=game), desktop_size=mock.Mock(return_value=desktop))
        popups = mock.Mock(GAME_PROCESS="Civ6")
        package = mock.Mock(macos_window=window, popup_clear=popups)
        modules = {"civ6_control": package, "civ6_control.macos_window": window, "civ6_control.popup_clear": popups}
        with mock.patch.dict(sys.modules, modules), mock.patch.object(win_clips, "log"):
            return win_clips.recording_area(area)

    def test_the_row_is_the_game_and_what_is_beside_it(self):
        self.assertEqual(self.area("row"), (0, 33, 1728, 542))
        self.assertEqual(self.area("row", game=(864, 33, 864, 542)), (0, 33, 1728, 542))

    def test_the_game_alone(self):
        self.assertEqual(self.area("game"), (0, 33, 864, 542))

    def test_the_whole_display(self):
        self.assertIsNone(self.area("screen"))

    def test_a_game_with_no_window_is_still_recorded(self):
        self.assertIsNone(self.area("row", game=None))


class TheStatusLine(unittest.TestCase):
    def line(self, rule=None, keeper=False, saved=0, off=False, kept=()):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            if rule is not None:
                (root / "rule").write_text(rule)
            if off:
                (root / "off").touch()
            (root / "lock").mkdir()
            if keeper:
                (root / "lock" / "pid").write_text(str(os.getpid()))
            (root / "runs" / "win-clips").mkdir(parents=True)
            for game in kept:
                (root / "runs" / "win-clips" / "staging" / game).mkdir(parents=True)
                (root / "runs" / "win-clips" / "staging" / game / "job.json").write_text("{}")
            (root / "runs" / "win-clips" / "win-clips.jsonl").write_text(
                "".join(json.dumps({"game": str(n), "kept": True}) + "\n" for n in range(saved))
                + json.dumps({"game": "lost", "kept": False}) + "\n")
            names = dict(RULE=root / "rule", OFF_SWITCH=root / "off", LOCK=root / "lock", RUNS=root / "runs",
                         DESKTOP=root / "Desktop", INSTALLED_KEEPER=root / "installed.py")
            out = io.StringIO()
            with mock.patch.multiple(win_clips, **names), redirect_stdout(out):
                self.assertEqual(win_clips.main(["status"]), 0)
            return out.getvalue().strip()

    def test_off_says_how_to_ask(self):
        line = self.line()
        self.assertTrue(line.startswith("off"), line)
        self.assertIn("printf 'LEVELS=8\\nSKIP_VICTORIES=diplomatic\\n' >", line)

    def test_asked_for_but_nothing_is_recording(self):
        line = self.line("LEVELS=8\nSKIP_VICTORIES=diplomatic\n")
        self.assertTrue(line.startswith("NOT RUNNING"), line)
        self.assertIn("Lv 8 wins except Diplomatic", line)

    def test_keeping(self):
        line = self.line("LEVELS=8\nSKIP_VICTORIES=diplomatic\n", keeper=True, saved=2)
        self.assertIn("Lv 8 wins except Diplomatic -> ", line)
        self.assertIn("as 4K masters (waiting for a game to record; 2 saved)", line)

    def test_a_master_being_made_is_said(self):
        line = self.line("LEVELS=8\nSKIP_VICTORIES=diplomatic\n", keeper=True, saved=2,
                         kept=["civvis-t11-20261212T100000Z"])
        self.assertIn("(waiting for a game to record; making the master of civvis-t11-20261212T100000Z; 2 saved)", line)

    def test_a_rule_that_cannot_be_followed_is_off(self):
        self.assertIn("cannot be followed", self.line("LEVELS=8\n"))
        self.assertIn("is set", self.line("LEVELS=8\nSKIP_VICTORIES=none\n", off=True))


KEEPER = """import os, signal, sys, time
from pathlib import Path
marks = Path(os.environ["WIN_CLIPS_MARKS"])
with (marks / "starts").open("a") as starts:
    starts.write(" ".join(sys.argv[1:]) + "\\n")
if os.environ.get("WIN_CLIPS_EXITS_AT_ONCE"):
    raise SystemExit(0)
lock = Path(os.environ["HOME"]) / ".civvis-win-clips.lock"
lock.mkdir(exist_ok=True)
(lock / "pid").write_text(str(os.getpid()))
def finish(*_):
    # What the real keeper does with the time: interrupt its recorder.
    (marks / "finished").write_text("the film was finished")
    raise SystemExit(0)
signal.signal(signal.SIGTERM, finish)
while True:
    time.sleep(0.05)
"""


class TheLaddersTerminalHostsTheKeeper(unittest.TestCase):
    """Screen Recording and Desktop access are the Terminal's, so the keeper is
    a child of the shell that hosts the ladder, and only where it was asked for."""

    def host(self, tmp, rule=True, **knobs):
        import test_ops_wedge_watchdog as hosting
        if not (Path("/bin/zsh").exists() and Path("/usr/bin/caffeinate").exists()):
            self.skipTest("the interactive host is a macOS zsh script")
        self.hosting = hosting
        home, env = hosting._sandbox(tmp)
        (home / ".civvis-operator-intent").write_text("terminal\n")
        sleeper = "#!/bin/zsh\nwhile true; do sleep 1; done\n"
        scripts = {name: Path(tmp) / name for name in (
            "civvis-game-supervisor.sh", "fake-mirror-keeper.sh", "fake-wedge-watchdog.sh")}
        for script in scripts.values():
            script.write_text(sleeper)
        gamelock = Path(tmp) / "gamelock.py"
        gamelock.write_text("raise SystemExit(1)\n")  # no operator halt stands
        keeper = Path(tmp) / "win_clips.py"
        keeper.write_text(KEEPER)
        self.marks = Path(tmp) / "marks"
        self.marks.mkdir()
        self.rule = home / ".civvis-win-clips"
        if rule:
            self.rule.write_text("LEVELS=8\nSKIP_VICTORIES=diplomatic\n")
        env.update(
            CIVVIS_SUPERVISOR=str(scripts["civvis-game-supervisor.sh"]),
            CIVVIS_MIRROR_KEEPER=str(scripts["fake-mirror-keeper.sh"]),
            CIVVIS_WEDGE_WATCHDOG=str(scripts["fake-wedge-watchdog.sh"]),
            CIVVIS_GAMELOCK=str(gamelock), CIVVIS_GAMELOCK_PYTHON=sys.executable,
            CIVVIS_CAPTURE_FREE="1", CIVVIS_INTERACTIVE_HOST_POLL_S="0.05",
            CIVVIS_WIN_CLIPS=str(keeper), WIN_CLIPS_MARKS=str(self.marks), **knobs)
        complaints = (Path(tmp) / "host.stderr").open("w")
        self.addCleanup(complaints.close)
        host = subprocess.Popen(["/bin/zsh", str(hosting.HOST)], env=env,
                                stdout=subprocess.DEVNULL, stderr=complaints)
        self.addCleanup(hosting._stop, host)
        return host, home / "civvis-civ6-runs" / "interactive_host.log"

    def starts(self):
        return self.hosting._text(self.marks / "starts").splitlines()

    def stop(self, tmp, host):
        self.hosting._stop(host)
        self.assertEqual(self.hosting._text(Path(tmp) / "host.stderr"), "", "the host wrote to stderr")

    def test_a_host_nobody_asked_runs_no_keeper(self):
        with tempfile.TemporaryDirectory() as tmp:
            host, log = self.host(tmp, rule=False)
            self.assertTrue(self.hosting._wait_for(lambda: "started mirror keeper" in self.hosting._text(log)))
            time.sleep(1.0)                     # several host polls
            self.assertEqual(self.starts(), [])
            self.assertNotIn("win-clip", self.hosting._text(log))
            self.stop(tmp, host)

    def test_the_keeper_is_started_once_and_ended_so_it_can_finish_its_film(self):
        with tempfile.TemporaryDirectory() as tmp:
            host, log = self.host(tmp)
            self.assertTrue(self.hosting._wait_for(lambda: self.starts() == ["watch"]), self.hosting._text(log))
            time.sleep(1.0)
            self.assertEqual(self.starts(), ["watch"])
            self.assertEqual(self.hosting._text(log).count("started win-clip keeper pid"), 1)
            self.stop(tmp, host)
            # Terminated itself, with its own handler run: not killed as part
            # of a tree, which is what leaves a recorder's film unwritten.
            self.assertTrue(self.hosting._wait_for(lambda: (self.marks / "finished").exists(), 5.0))

    def test_a_rule_written_while_the_lane_runs_starts_the_keeper(self):
        with tempfile.TemporaryDirectory() as tmp:
            host, log = self.host(tmp, rule=False)
            self.assertTrue(self.hosting._wait_for(lambda: "started mirror keeper" in self.hosting._text(log)))
            self.assertEqual(self.starts(), [])
            self.rule.write_text("LEVELS=8\nSKIP_VICTORIES=diplomatic\n")
            self.assertTrue(self.hosting._wait_for(lambda: self.starts() == ["watch"]), self.hosting._text(log))
            self.stop(tmp, host)

    def test_a_keeper_that_will_not_stay_up_is_not_started_every_poll(self):
        with tempfile.TemporaryDirectory() as tmp:
            host, log = self.host(tmp, WIN_CLIPS_EXITS_AT_ONCE="1", CIVVIS_WIN_CLIPS_RETRY_S="2")
            self.assertTrue(self.hosting._wait_for(lambda: len(self.starts()) == 1))
            time.sleep(1.0)                     # twenty polls
            self.assertEqual(len(self.starts()), 1, self.hosting._text(log))
            self.assertTrue(self.hosting._wait_for(lambda: len(self.starts()) == 2, 6.0),
                            "it is tried again after the wait")
            self.stop(tmp, host)

    def test_a_keeper_already_running_is_adopted_and_left_running(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp) / "home"
            (home / ".civvis-win-clips.lock").mkdir(parents=True)
            (home / ".civvis-win-clips.lock" / "pid").write_text(str(os.getpid()))
            import test_ops_wedge_watchdog as hosting
            real = hosting._sandbox
            def sandbox(raw, **kw):
                # The sandbox makes the home; the keeper's pid file is already in it.
                env = {key: value for key, value in os.environ.items() if not key.startswith("CIVVIS_")}
                (home / "civvis-civ6-runs").mkdir(parents=True, exist_ok=True)
                (home / "civvis-civ6-mirror").mkdir(exist_ok=True)
                env["HOME"] = str(home)
                return home, env
            with mock.patch.object(hosting, "_sandbox", sandbox):
                host, log = self.host(tmp)
            self.assertTrue(self.hosting._wait_for(lambda: "adopted win-clip keeper pid" in self.hosting._text(log)),
                            self.hosting._text(log))
            time.sleep(0.5)
            self.assertEqual(self.starts(), [])
            self.assertEqual(self.hosting._text(log).count("adopted win-clip keeper pid"), 1)
            self.stop(tmp, host)                # and this test process was not signalled


if __name__ == "__main__":
    unittest.main()
