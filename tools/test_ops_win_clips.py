"""The win-clip keeper: which games are recorded, and what becomes of each recording.

Operator, 2026-12-11: "make sure to save lv 8 non-diplo wins to desktop".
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
        self.keeper = win_clips.Keeper(
            rule_path=self.rule_path, off_switch=root / "off", runs=self.runs, desktop=self.desktop,
            game_lock=self.lock, installed_keeper=root / "installed/keeper.py",
            record=self.record, stop=self.stop, area=lambda area: (0, 33, 1728, 542),
            clock=lambda: self.now, free_bytes=lambda path: self.free, say=self.said.append)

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
        self.assertEqual(self.on_desktop(), [label + ".mov", label + ".txt"])
        self.assertEqual((self.desktop / (label + ".mov")).read_bytes(), b"film")
        note = (self.desktop / (label + ".txt")).read_text()
        self.assertIn("Spain (Philip Ii) won a Culture victory on turn 196 at level 8 (Deity).", note)
        self.assertIn(tag, note)
        self.assertEqual(self.staged(), [])
        row = json.loads((self.runs / "win-clips" / "win-clips.jsonl").read_text().splitlines()[-1])
        self.assertTrue(row["kept"])
        self.assertEqual(row["files"], [str(self.desktop / (label + ".mov"))])

    def test_every_victory_but_the_skipped_one(self):
        for n, (victory, word) in enumerate((("VICTORY_TECHNOLOGY", "Science"), ("VICTORY_CONQUEST", "Domination"),
                                             ("VICTORY_RELIGIOUS", "Religious"), ("VICTORY_SCORE", "Score"))):
            tag = f"civvis-t12-2026121{n}T000000Z"
            self.play(tag)
            self.keeper.poll()
            self.end(tag, victory)
            self.keeper.poll()
            self.assertIn(f"lv 8 Spain {word} {self.day()}.mov", self.on_desktop())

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
        self.assertEqual(self.on_desktop(), [label + " (2).mov", label + " (2).txt", label + ".mov", label + ".txt"])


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
        self.assertEqual(self.on_desktop(), [label + " part 1 of 2.mov", label + " part 2 of 2.mov", label + ".txt"])
        note = (self.desktop / (label + ".txt")).read_text()
        self.assertIn(f"Game: {tag}, {tag}-cont1", note)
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
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mov", f"lv 8 Spain Culture {self.day()}.txt"])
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
        self.assertEqual(self.on_desktop(), [f"lv 8 Spain Culture {self.day()}.mov", f"lv 8 Spain Culture {self.day()}.txt"])
        self.assertEqual(self.staged(), [])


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
        keeper = subprocess.Popen(["/bin/sh", "-c", "sleep 30"])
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
    def line(self, rule=None, keeper=False, saved=0, off=False):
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
        self.assertIn("waiting for a game to record; 2 saved", line)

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
