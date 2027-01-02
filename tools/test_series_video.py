"""The parts of tools/recording/series_video.py that decide what a series video shows."""
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent / "recording"))
import series_video as video  # noqa: E402
from strategy_roster import AGENT_HANDLES  # noqa: E402

LEADERS = [("LEADER_SHAKA", "CIVILIZATION_ZULU"), ("LEADER_LUDWIG", "CIVILIZATION_GERMANY"), ("LEADER_TRAJAN", "CIVILIZATION_ROME")]


def table(folder: Path, **result) -> video.Table:
    """Three players: CIVVIS in seats 0 and 2, RHAI in seat 1."""
    run = folder / "game"
    run.mkdir(exist_ok=True)
    (run / "table.json").write_text(json.dumps({
        "civvis_slots": [0, 2], "players": 3, "agents": ["holy", "siege"], "names": {"0": "CIVVIS LeapOfFaith", "2": "CIVVIS SiegeTheDay"},
        "max_turns": 250, "speed": "GAMESPEED_ONLINE", "map_size": "MAPSIZE_LARGE", "map": "Pangaea.lua"}))
    (run / "summary.json").write_text(json.dumps({
        "difficulty": "DIFFICULTY_PRINCE", "rival_difficulty": "DIFFICULTY_EMPEROR", "victories_off": ["VICTORY_DIPLOMATIC"],
        "rival_mods_active": ["rhai-5-227"], "started": "2026-12-30T12:00:00Z", "max_turns": 250, "result": result or None}))
    return video.Table([run], None)


def city(name, x, owner, **more):
    return {"name": name, "x": x, "y": 1, "pop": 3, "original_owner": owner, "original_capital": False, **more}


def state(turn, cities, rivals=(), **more):
    return {"kind": "state", "turn": turn, "cities": cities, "rivals": list(rivals), **more}


def rival(player, cities=(), **more):
    leader, civ = LEADERS[player]
    return {"player": player, "leader": leader, "civ": civ, "cities": list(cities), **more}


def journal(folder, *rows):
    folder.mkdir(exist_ok=True)
    with (folder / "events.jsonl").open("w") as file:
        for second, kind, turn in rows:
            event = {"kind": kind, "turn": turn, "relay_utc": f"1970-01-01T00:00:{second:02}Z"}
            print(json.dumps(event, separators=(",", ":")), file=file)


class Cut(unittest.TestCase):
    def test_highlight_space_uses_selected_time_at_double_rate_including_cards(self):
        spans = [(11, 121), (22000, 22500)]
        cards = [{"kind": kind} for kind in ("before", "settings", "lineup", "after")]
        # 610 seconds of play, 36 in the opening and record, two recaps of 12.
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for single, copies in ((True, 1.2), (False, 2)):
                work = folder / "video"
                work.mkdir(exist_ok=True)
                prior = work / "plan.json"
                prior.write_text("previous cut")
                need = 3_000_000_000 + copies * 670 * 16_000_000 / 8
                with patch.object(video.shutil, "disk_usage", return_value=SimpleNamespace(free=need - 1)):
                    with self.assertRaisesRegex(SystemExit, "GB free"):
                        video.prepare_video(work, spans, one_copy=single, highlights=True, cards=cards, recaps=2)
                    self.assertEqual(prior.read_text(), "previous cut")
                with patch.object(video.shutil, "disk_usage", return_value=SimpleNamespace(free=need)):
                    with self.assertRaisesRegex(SystemExit, "GB free"):
                        video.prepare_video(work, [(0, 22500)], one_copy=single)
                    self.assertTrue(prior.exists())
                    video.prepare_video(work, spans, one_copy=single, highlights=True, cards=cards, recaps=2)
                    self.assertEqual(list(work.iterdir()), [])

    def test_highlights_only_replay_the_map_changes_up_to_each_selected_picture(self):
        store = video.Highlights()
        town = {"x": 5, "y": 2, "owner": "Rome"}
        seat = {"name": "Inca", "techs": 7}
        store.add({"turn": 1, "width": 84, "plots": [town]}, Path("0"))
        store.add({"turn": 2, "plots": [], "rows": [seat]}, Path("1"))
        seat["techs"] = 10
        town["owner"] = "Inca"
        store.add({"turn": 3, "plots": [town, {"x": 7, "y": 5}]}, Path("2"))
        store.add({"turn": 4, "plots": [], "rows": [seat], "orders": ["move"]}, Path("3"))
        store.add({"turn": 5, "plots": [{"x": 8, "y": 2}]}, Path("4"))
        # One picture can span a cut and an order can add a third field.
        play = [{"panels": [[0, "1"]]}, {"panels": [[2, "1"], [3, "3", True]]}]
        with patch.object(video, "Page") as page:
            store.paint(play)
        rendered = [call.args for call in page.return_value.draw.call_args_list]
        self.assertEqual([str(p) for _, p in rendered], ["1", "3"])
        first, last = [s for s, _ in rendered]
        self.assertEqual(first["plots"], [{"x": 5, "y": 2, "owner": "Rome"}])
        self.assertEqual(first["rows"][0]["techs"], 7)
        self.assertEqual(last["rows"][0]["techs"], 10)
        self.assertEqual(last["plots"], [town, {"x": 7, "y": 5}])
        self.assertEqual(last["orders"], ["move"])
        self.assertEqual(first["width"], 84)
        page.return_value.close.assert_called_once()

    def test_a_missing_highlight_picture_stops_before_encoding(self):
        with patch.object(video, "Page") as page, self.assertRaisesRegex(ValueError, "panel"):
            video.Highlights().paint([{"panels": [[0, "missing"]]}])
        page.return_value.close.assert_called_once()

    def test_a_long_wait_is_cut_down_and_a_short_one_stays(self):
        self.assertEqual(video.lively([0, 3, 6, 100, 104], keep=4), [(0, 8), (98, 104)])

    def test_a_late_move_or_battle_stays_on_screen(self):
        with tempfile.TemporaryDirectory() as folder:
            game = table(Path(folder))
            run = Path(folder) / "game"
            journal(run, (1, "watch_seat_begin", 1), (2, "watch_action", 1), (45, "watch_seat_begin", 2))
            journal(run / "game-p0", (1, "state", 1), (6, "host_move", 1), (9, "combat", 1), (15, "pulse_tick", 1))
            journal(run / "game-p2", (24, "gp", 1), (28, "order_refused", 1), (34, "state", 1))
            events, spans = video.read(game, ["game"], [run])
            self.assertEqual(spans, [(1, 11), (22, 30), (43, 45)])
            self.assertEqual([(at, seat, e["kind"]) for at, seat, e in events], [(1, 0, "state"), (34, 2, "state")])

    def test_the_cover_between_two_players_is_cut_to_a_beat(self):
        with tempfile.TemporaryDirectory() as folder:
            game = table(Path(folder))
            run = Path(folder) / "game"
            journal(run, (1, "watch_seat_begin", 1), (4, "watch_seat_turn", 1), (6, "watch_seat_begin", 1), (8, "watch_action", 1),
                    (9, "watch_seat_turn", 1), (29, "watch_seat_begin", 2), (31, "watch_seat_turn", 2))
            _, spans = video.read(game, ["game"], [run])
            self.assertEqual([(round(a, 2), round(b, 2)) for a, b in spans], [(1, 4.4), (5.8, 9.4), (28.8, 31)])
            # A victory comes after the last turn: its movie is no cover.
            self.assertEqual(video.handovers(run, 20), [(4.4, 5.8)])
        self.assertEqual(video.without([(0, 5), (7, 9)], [(4, 8)]), [(0, 4), (8, 9)])

    def test_never_cut_a_spectator_order_between_seats(self):
        with tempfile.TemporaryDirectory() as folder:
            game = table(Path(folder))
            run = Path(folder) / "game"
            journal(run, (1, "watch_seat_begin", 1), (4, "watch_seat_turn", 1), (5, "watch_action", 1),
                    (7, "watch_seat_begin", 2), (9, "watch_seat_turn", 2))
            with patch.object(video, "mixer", side_effect=AssertionError):
                _, spans, pending = video.timeline(game, ["game"], [run])
                spans, _ = video.trim_handovers(spans, pending, {"game": [(0, 10, Path("01.mp4"))]}, {}, {})
            self.assertEqual(spans, [(1, 9)])

    def test_cut_battle_results_only_when_the_source_shows_the_waiting_screen(self):
        with tempfile.TemporaryDirectory() as folder:
            game = table(Path(folder))
            run = Path(folder) / "game"
            journal(run, (1, "watch_seat_begin", 1), (4, "watch_seat_turn", 1), (7, "watch_seat_begin", 2),
                    (9, "watch_seat_turn", 2), (13, "watch_seat_begin", 3), (15, "watch_seat_turn", 3))
            journal(run / "game-p0", (5, "host_move", 1), (10, "combat", 2), (11, "unit_lost", 2))
            journal(run / "game-p2", (10, "combat", 2))
            with patch.object(video, "mixer", return_value="mix"), patch.object(
                    subprocess, "check_output", return_value=b"[true, true, false]") as read:
                _, spans, pending = video.timeline(game, ["game"], [run])
                spans, waiting = video.trim_handovers(spans, pending, {"game": [(1, 16, Path("source.mp4"))]}, {}, {})
            self.assertEqual(waiting, {"game": [{"start": 4.4, "end": 6.8, "times": [5]}]})
            self.assertEqual(read.call_count, 1)
            self.assertEqual(read.call_args.args[0], ["mix", "--waiting", "source.mp4"])
            self.assertEqual(json.loads(read.call_args.kwargs["input"]), [4, 9, 10])
            self.assertEqual(spans, [(1, 4.4), (6.8, 15)])
            self.assertEqual(video.read(game, ["game"], [run])[1], [(1, 15)])

    def test_keep_time_to_read_the_last_order_and_the_following_notice(self):
        # Game 11: the Scout and Warrior at the end of turn 15 were
        # readable on the original clock, but another cut hid the last second.
        gaps = [(508.8, 510.4), (512, 512.5), (516.2, 516.4)]
        pending = {"game": (gaps, [], [])}
        actions = {507.02: ["Scout"], 507.67: ["Scout", "Warrior"], 510.23: None}
        notices = {510.23: ["notice"], 514.23: None}
        spans, _ = video.trim_handovers([(505, 520)], pending, {}, actions, notices)
        self.assertEqual(spans, [(505, 516.2), (516.4, 520)])

    def test_unreadable_or_ambiguous_frames_keep_the_wait(self):
        gaps = [(3, 5), (7, 9), (10, 12)]
        films = [(0, 5, Path("a")), (4, 6, Path("b"))]
        with patch.object(video, "mixer", side_effect=AssertionError):
            self.assertEqual(video.quiet_handovers(gaps, [], [4, 8], films), {(10, 12): []})
        with patch.object(video, "mixer", return_value="mix"):
            for result in [b"[]", b"[1]", b"invalid"]:
                with patch.object(subprocess, "check_output", return_value=result):
                    self.assertEqual(list(video.quiet_handovers(gaps, [], [3, 9], films)), gaps[1:])
            with patch.object(subprocess, "check_output", side_effect=subprocess.TimeoutExpired("mix", 60)):
                self.assertEqual(list(video.quiet_handovers(gaps, [], [3], films)), gaps[1:])

    def test_the_plan_distinguishes_an_effect_under_a_cover_from_a_missing_picture(self):
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder)
            waiting = {"game": [{"start": 4.4, "end": 6.8, "times": [5]}]}
            mixed = SimpleNamespace(returncode=0, stdout='{"seconds": 3.4}')
            with patch.object(video, "mixer", return_value="mix"), patch.object(
                    subprocess, "run", return_value=mixed), patch.object(shutil, "move"):
                video.mix(work, [{"from": 1, "to": 4.4}], work / "out.mp4", video.MBPS, waiting=waiting)
            plan = json.loads((work / "plan.json").read_text())
            self.assertEqual(plan["waiting"], waiting)

    def test_a_resume_replaces_the_old_copy_of_a_turn(self):
        with tempfile.TemporaryDirectory() as folder:
            game = table(Path(folder))
            run, resume = Path(folder) / "game", Path(folder) / "resume"
            journal(run, (1, "watch_seat_begin", 1), (4, "watch_action", 1), (18, "watch_seat_begin", 2))
            journal(run / "game-p2", (8, "host_move", 1), (18, "combat", 2), (20, "host_move", 2))
            journal(resume, (30, "watch_seat_begin", 2), (45, "watch_seat_turn", 2))
            journal(resume / "resume-p2", (34, "combat", 2), (38, "unit_lost", 2))
            _, spans = video.read(game, ["game", "resume"], [run, resume])
            self.assertEqual(spans, [(1, 10), (30, 40), (43, 45)])

    def test_the_last_effect_stops_at_the_handoff_even_if_a_seat_logs_later(self):
        with tempfile.TemporaryDirectory() as folder:
            game = table(Path(folder))
            run, resume = Path(folder) / "game", Path(folder) / "resume"
            journal(run, (1, "watch_seat_begin", 1), (5, "watch_action", 1), (11, "watch_seat_begin", 2))
            journal(run / "game-p0", (10, "city_occupation", 1), (12, "state", 2))
            journal(resume, (20, "watch_seat_begin", 2), (29, "defeat", 2), (45, "watch_seat_turn", 2))
            journal(resume / "resume-p0", (32, "defeat", 2))   # the seat reports it a few seconds later
            events, spans = video.read(game, ["game", "resume"], [run, resume])
            self.assertEqual(spans, [(1, 11), (20, 22), (27, 34), (43, 45)])
            self.assertEqual([(at, e["kind"]) for at, _, e in events], [(29, "defeat")])

    def test_the_ending_lasts_until_the_harness_closes_the_game(self):
        with tempfile.TemporaryDirectory() as folder:
            log, won = Path(folder) / "hotseat.log", 1798602865.0    # 25 seconds past a minute
            self.assertEqual(video.ending(log, won), video.ENDING)
            log.write_text("[21:54:37] report\n[21:54:45] closing Civ VI\n[21:55:01] done\n")
            self.assertEqual(video.ending(log, won), 20)
            log.write_text("[05:59:45] closing Civ VI\n")            # not this victory's
            self.assertEqual(video.ending(log, won), video.ENDING)

    def test_a_resumed_run_takes_over_at_the_turn_it_plays_again(self):
        begins = [(10.0, 1), (20.0, 2), (30.0, 3), (40.0, 3)]
        self.assertEqual(video.taken_over(begins, 3), 30.0)
        self.assertEqual(video.taken_over(begins, 9), float("inf"))

    def test_a_piece_starts_with_the_panel_already_on_show(self):
        panels = [{"wall": 100.0, "picture": "a"}, {"wall": 110.0, "picture": "b"}, {"wall": 130.0, "picture": "c"}]
        made = video.pieces([(115.0, 135.0)], [(90.0, 200.0, Path("01.mp4"))], panels)
        self.assertEqual([(p["from"], p["to"]) for p in made], [(25.0, 45.0)])
        self.assertEqual(made[0]["panels"], [[20.0, "b"], [40.0, "c"]])

    def test_only_orders_already_seen_in_a_camera_gap_are_shown(self):
        actions = [(n, {"pid": 0, "turn": 12, "text": str(n)}) for n in range(1, 30)]
        changes = video.camera_changes([(4, 11), (12, 20), (31, 60)], actions)
        self.assertEqual([e["text"] for e in changes[4]], ["4"])
        self.assertEqual([e["text"] for e in changes[12]], ["7", "8", "9", "10", "11", "12"])
        self.assertEqual(changes[19][-1]["text"], "19")
        self.assertIsNone(changes[20])
        self.assertEqual(set(changes), set(range(4, 21)))

    def test_a_hold_can_end_before_the_last_seat_sends_its_opening_board(self):
        # In Series 5 Game 12 the picture came back 0.6 s before the last board.
        moves = [(105, {"pid": 2, "turn": 1, "text": "Japan"}), (110, {"pid": 4, "turn": 1, "text": "Inca"})]
        changes = video.camera_changes([(101, 112)], moves)
        cues = {t: {"orders": changes[t], "notices": None, "mind": {"seat": 2 if t < 109 else 4}} for t in changes}
        board = {"turn": 1, "rows": list(range(10))}
        early = dict(video.opening_panels(91, 112.6, board, cues))
        self.assertEqual(list(early), [91, 101, 105, 110, 112])
        self.assertTrue(all(panel["rows"] == board["rows"] for panel in early.values()))
        self.assertIsNone(early[91]["orders"])
        self.assertEqual(early[101]["orders"], [])
        self.assertEqual([e["pid"] for e in early[105]["orders"]], [2])
        self.assertEqual([e["pid"] for e in early[110]["orders"]], [2, 4])
        self.assertEqual(early[110]["mind"], {"seat": 4})
        self.assertIsNone(early[112]["orders"])

    def test_the_first_panel_carries_only_the_caption_current_at_the_cut(self):
        notes = [{"pid": 4, "turn": 1, "text": "Scout moves"}]
        cues = {7: {"mind": {"seat": 4}}, 8: {"notices": notes}, 11: {"notices": None}, 12: {"mind": {"seat": 5}}}
        panels = dict(video.opening_panels(9, 12, {"turn": 1}, cues))
        self.assertEqual(list(panels), [9, 11])
        self.assertEqual(panels[9]["notices"], notes)
        self.assertIsNone(panels[11]["notices"])
        self.assertFalse(list(video.opening_panels(12, 12, {}, cues)))
        self.assertFalse(list(video.opening_panels(13, 12, {}, cues)))

    def test_a_quiet_picture_without_orders_needs_no_caption(self):
        move = {"pid": 1, "turn": 1, "text": "Builder moves 1 tile"}
        self.assertEqual(video.camera_changes([(1, 11)], [(11, move)]), {})
        changes = video.camera_changes([(1, 11), (50, 60)], [(6, move), (55, move)])
        self.assertEqual(changes[1], [])
        self.assertEqual(changes[50], [])
        self.assertEqual(len(changes[55]), 1)
        self.assertIsNone(changes[60])

    def test_frozen_film_with_continuous_timestamps_uses_orders_but_not_an_earlier_seek(self):
        # Game 11 received 1,970 pictures of Ottawa while 152 orders were issued.
        moves = [{"turn": 2, "pid": p, "text": f"Order {p}", "relay_utc": f"1970-01-01T00:02:{second:02d}Z"}
                 for p, second in enumerate((0, 14, 26, 39))]

        def scan(args, **kwargs):
            if args[1] == "--gaps":
                return b"[[10,11]]"
            self.assertEqual(args, ["mix", "--frozen", Path("01.mp4"), "30.0"])
            self.assertEqual(json.loads(kwargs["input"]), [4.0, 16.0, 29.0])
            return b"[[2,25]]"

        films = {"run": [(130., 180., Path("01.mp4"))]}
        with patch.object(video, "mixer", return_value="mix"), patch.object(video, "rows", return_value=moves), \
                patch.object(subprocess, "check_output", side_effect=scan):
            gaps, frozen, orders, brief = video.camera([Path("run")], films, [(131., 160.)])
        self.assertEqual(gaps, [(140., 141.)])
        self.assertEqual(frozen, [(132., 155.)])
        self.assertEqual([e["pid"] for e in orders[146.]], [1, 2])
        self.assertIsNone(orders[155.])
        self.assertNotIn(159., orders)
        self.assertEqual(brief, {})
        cut, = video.pieces([(145., 158.)], films["run"], [{"wall": 130., "picture": "first"}], gaps)
        self.assertNotIn("seek", cut)

    def test_brief_camera_holds_only_put_the_affected_orders_in_the_news(self):
        actions = [(n, {"pid": 0, "turn": 12, "text": str(n)}) for n in range(1, 30)]
        seen = video.brief_holds([(2, 3), (5, 6), (10, 15), (18, 19)], actions)
        self.assertEqual(list(seen), [2, 5, 9, 18, 22])
        self.assertEqual([e["text"] for e in seen[5]], ["2", "5"])
        self.assertIsNone(seen[9])
        self.assertEqual([e["text"] for e in seen[18]], ["18"])
        self.assertEqual(video.brief_holds([(2.1, 3)], actions), {})

    def test_last_orders_stay_readable_after_picture_returns(self):
        # Series 5 Game 11, turn 54. The scout got a single movie frame.
        actions = [(t, {"turn": 54, "pid": 0, "text": unit, "from": start, "to": end})
                   for t, unit, start, end in [
                       (35, "Earlier", [1, 0], [2, 1]),
                       (36.303, "Warrior", [21, 25], [22, 24]),
                       (36.999, "Scout", [49, 22], [46, 21]),
                       (37.006, "Live", [4, 1], [5, 2])]]
        log = video.camera_changes([(25, 32), (32.5, 37.006)], actions)
        seen = video.brief_holds([], actions, log)
        self.assertEqual(list(seen), [37.006, 41.006])
        self.assertEqual(seen[37.006], [e for _, e in actions[1:3]])
        self.assertIsNone(seen[41.006])
        self.assertEqual(log[36.999], [e for _, e in actions[:3]])
        self.assertIsNone(log[37.006])

    def test_overlapping_still_and_brief_gap_show_each_order_once(self):
        actions = [(t, {"text": name}) for t, name in [
            (8, "Two seconds"), (9, "Left"), (9, "Right"), (11, "Later"), (27, "Next hold")]]
        log = video.camera_changes([(0, 10), (20, 28)], actions)
        seen = video.brief_holds([(8.5, 9.5), (11, 12)], actions, log)
        self.assertEqual(list(seen), [10, 11, 15, 28, 32])
        self.assertEqual([e["text"] for e in seen[11]], ["Left", "Right", "Later"])
        self.assertEqual([e["text"] for e in seen[28]], ["Next hold"])

    def test_first_full_size_board_gets_the_last_move_of_a_freeze(self):
        move = {"turn": 1, "pid": 4, "text": "Warrior", "relay_utc": "1970-01-01T00:00:15.999Z"}
        with patch.object(video, "mixer", return_value="mix"), patch.object(video, "rows", return_value=[move]), \
                patch.object(subprocess, "check_output", side_effect=[b"[]", b"[[0,6]]"]):
            gaps, held, log, news = video.camera([Path("run")], {"run": [(10., 30., Path("01.mp4"))]}, [(10., 30.)])
        self.assertEqual(gaps, [])
        self.assertEqual(held, [(10, 16)])
        self.assertIsNone(log[16])
        self.assertEqual(news, {16: log[15.999], 20: None})
        self.assertEqual(news[16][0]["text"], "Warrior")

    def test_short_hold_keeps_two_french_scouts_separate(self):
        moves = [(1, [61, 29], [61, 28]), (3, [62, 23], [63, 24])]
        actions = [(t, {"pid": 6, "turn": 76, "text": "Scout moves 1 tile", "from": start, "to": end})
                   for t, start, end in moves]
        seen = video.brief_holds([(0, 4.2)], actions)
        self.assertEqual(seen[1], [actions[0][1]])
        self.assertEqual(seen[3], [e for t, e in actions])
        self.assertIsNone(seen[7])

    def test_cut_inside_a_camera_gap_uses_the_last_picture_and_then_returns_to_full_size(self):
        panels = [{"wall": 106., "picture": "journal", "orders": True}, {"wall": 165., "picture": "board"}]
        made = video.pieces([(140., 145.), (160., 170.), (180., 190.)], [(100., 200., Path("film.mp4"))], panels, [(105., 165.)])
        self.assertAlmostEqual(made[0]["seek"], 5 - 1 / video.FPS)
        self.assertEqual(made[0]["panels"], [[6., "journal", True]])
        self.assertEqual(made[1]["panels"], [[6., "journal", True], [65., "board"]])
        self.assertNotIn("seek", made[2])
        self.assertEqual(made[2]["panels"], [[65., "board"]])

    def test_a_span_over_two_films_is_two_pieces_and_what_was_not_filmed_is_left_out(self):
        films = [(0.0, 50.0, Path("01.mp4")), (60.0, 100.0, Path("02.mp4"))]
        made = video.pieces([(40.0, 70.0)], films, [{"wall": 0.0, "picture": "a"}])
        self.assertEqual([(p["film"], p["from"], p["to"]) for p in made], [("01.mp4", 40.0, 50.0), ("02.mp4", 0.0, 10.0)])

    def test_a_moment_that_was_cut_is_where_the_video_goes_on(self):
        made = [{"wall": 0.0, "from": 5.0, "to": 15.0}, {"wall": 100.0, "from": 105.0, "to": 125.0}]
        self.assertEqual([video.video_time(made, at) for at in (4.0, 50.0, 101.0)], [4.0, 10.0, 11.0])


class FieldReports(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.board = video.Board(table(Path(tmp.name)))
        self.board.who = dict(enumerate(LEADERS))
        self.board.table.won = {"turn": 9}
        self.run = Path(tmp.name) / "game"
        self.header = "Game Turn, Player, Land Units, corps, Armies, Naval Units, Production\n"

    def write(self, run, turns):
        logs = run / "game-logs"
        logs.mkdir(exist_ok=True)
        stats = logs / "Player_Stats.csv"
        stats.write_text(self.header + "".join(
            f"{t}, {civ}, {i + 1}, 2, 1, 4, {10 * t + i}\n"
            for t in turns for i, (_, civ) in enumerate(LEADERS)))
        return stats

    def test_diplomacy_requires_the_same_draw_and_a_complete_single_game(self):
        log = self.write(self.run, [1, 9]).with_name("DiplomacySummary.csv")
        header = "Game Turn, Initiator, Recipient, Action, Details\n"
        start, war, end = "1, 63, 0, At War, Surprise\n", "5, 1, 0, At War, Formal\n", "9, 2, 0, Met, \n"
        history = header + start + war + "6, 0, 1, Peace, \n6, 1, 0, At War, Surprise\n" + end
        log.write_text(history)
        self.assertEqual(video.war_log(self.board, [self.run]), {5: {(0, 1): [True]}, 6: {(0, 1): [False, True]}})
        self.assertIsNone(video.war_log(self.board, [self.run, self.run]))
        for rows in [start + war, war + end, start + war + war + end, start + war + start + end, start + war + "9, 1, 0",
                     start + "x, 1, 0, Peace, \n" + end, start + "3, 1, 0, Peace, \n" + end]:
            log.write_text(header + rows)
            self.assertIsNone(video.war_log(self.board, [self.run]))
        log.write_text(history)
        self.board.who[1] = LEADERS[2]
        self.assertIsNone(video.war_log(self.board, [self.run]))
        self.board.who[1] = LEADERS[1]
        self.board.table.won = None
        self.assertIsNone(video.war_log(self.board, [self.run]))

    def test_both_sides_use_the_same_completed_round_and_no_copies_of_corps(self):
        self.write(self.run, [1, 2, 3])
        reports = video.field_reports(self.board, [self.run])
        self.assertEqual(reports[2]["field"], {0: (20, 5), 1: (21, 6), 2: (22, 7)})
        self.assertFalse(self.board.row(1)["met"])
        self.assertIsNone(self.board.row(1)["prod"])
        self.board.table.won = None
        self.assertEqual(video.field_reports(self.board, [self.run]), {})

    def test_missing_bad_or_ambiguous_data_never_borrows_another_seats_numbers(self):
        self.assertEqual(video.field_reports(self.board, [self.run]), {})
        stats = self.write(self.run, [1, 2, 3])
        valid = stats.read_text()
        line = valid.splitlines()[4]
        for bad in ("", line.replace(", 20", ", -1"), line.replace(", 20", ", "), line + "\n" + line):
            stats.write_text(valid.replace(line + "\n", (bad + "\n") if bad else ""))
            reports = video.field_reports(self.board, [self.run])
            self.assertNotIn(0, reports[2]["field"])
            self.assertEqual(reports[3]["field"][0], (30, 5))
        stats.write_text(valid.replace("Naval Units", "Other Units"))
        self.assertEqual(video.field_reports(self.board, [self.run]), {})
        stats.write_text(valid)
        self.board.who[2] = self.board.who[1]
        self.assertEqual(video.field_reports(self.board, [self.run]), {})

    def test_saved_game_uses_only_the_played_turns_of_each_recording(self):
        self.write(self.run, [1, 2, 3, 4, 5])
        later = self.run.parent / "later"
        later.mkdir()
        event = '{"kind":"watch_seat_begin","turn":3,"relay_utc":"2026-12-31T10:00:00Z"}'
        (later / "events.jsonl").write_text(event + "\n")
        stats = self.write(later, [2, 3, 4])
        stats.write_text(stats.read_text().replace(", 20\n", ", 77\n").replace(", 30\n", ", 99\n"))
        reports = video.field_reports(self.board, [self.run, later])
        self.assertEqual(reports[2]["field"][0], (20, 5))
        self.assertEqual(reports[3]["field"][0], (99, 5))
        self.assertNotIn(5, reports)
        (later / "events.jsonl").write_text("")
        self.assertFalse(video.field_reports(self.board, [self.run, later]))

    def test_city_shares_include_unseen_city_states_and_free_cities_but_never_a_partial_round(self):
        stats = self.write(self.run, [])
        header = "Game Turn, Player, Num Cities\n"
        whole = "".join(f"2, {civ}, {i + 1}\n" for i, (_, civ) in enumerate(LEADERS))
        whole += "2, CIVILIZATION_KANDY, 1\n2, CIVILIZATION_FREE_CITIES, 2\n"

        def check(body):
            stats.write_text(header + body)
            return video.field_reports(self.board, [self.run]).get(2, {}).get("cityTotal")

        self.assertEqual(check(whole), 9)
        self.assertFalse(self.board.row(1)["met"])
        for problem in (whole.split("2, CIVILIZATION_FREE")[0], whole.replace("KANDY, 1", "KANDY, -1"),
                        whole.replace("KANDY, 1", "KANDY, ?"), whole.replace("ROME", "POLAND"),
                        whole + whole, whole.replace("2, CIVILIZATION_GERMANY, 2\n", "")):
            self.assertIsNone(check(problem), problem)
        self.board.who[2] = self.board.who[1]
        self.assertEqual(check(whole.replace("ROME", "GERMANY")), 9)
        self.board.table.won = None
        self.assertIsNone(check(whole.replace("ROME", "GERMANY")))

    def test_a_resumed_round_never_reuses_the_first_attempts_city_count(self):
        stats = self.write(self.run, [])
        prefix = "".join(f"2, {civ}, 4\n" for _, civ in LEADERS)
        stats.write_text("Game Turn, Player, Num Cities\n" + prefix + "2, CIVILIZATION_FREE_CITIES, 0\n")
        self.assertEqual(video.field_reports(self.board, [self.run]), {2: {"cityTotal": 12}})
        later = self.run.parent / "later"
        later.mkdir()
        (later / "events.jsonl").write_text('{"kind":"watch_seat_begin","turn":2}\n')
        self.assertEqual(video.field_reports(self.board, [self.run, later]), {})

    def test_only_a_reported_elimination_can_explain_a_missing_major_seat(self):
        stats = self.write(self.run, [])
        body = "".join(f"{turn}, {civ}, 1\n" for turn in (2, 3)
                       for civ in ("CIVILIZATION_ZULU", "CIVILIZATION_ROME", "CIVILIZATION_FREE_CITIES"))
        stats.write_text("Game Turn, Player, Num Cities\n" + body)
        events = [(0., -1, {"kind": "defeat", "player": 1, "turn": 3})]
        self.assertEqual(video.field_reports(self.board, [self.run], events), {3: {"cityTotal": 3}})
        # A second host log can reveal a missing city-state row in the first.
        other = stats.with_name("Player_Stats_2.csv")
        other.write_text(stats.read_text().replace("3, CIVILIZATION_FREE", "3, CIVILIZATION_KANDY, 1\n3, CIVILIZATION_FREE"))
        self.assertEqual(video.field_reports(self.board, [self.run], events), {})


class Names(unittest.TestCase):
    def test_unmet_opponent_on_the_setup_card_from_the_checked_native_draw(self):
        with tempfile.TemporaryDirectory() as tmp:
            logs = Path(tmp)
            board = video.Board(table(logs))
            for p in (0, 2):
                board.who[p] = LEADERS[p]
            file = logs / "StartingPlayers.json"
            draw = [(p, *pair) for p, pair in enumerate(LEADERS)]
            file.write_text(json.dumps(draw))
            video.game_roster(board, logs)
            self.assertNotIn(1, board.who, "the turn-one statistics must agree too")
            stats = logs / "Player_Stats.csv"
            correct = "Game Turn, Player\n" + "".join(f"1, {civ}\n" for _, civ in LEADERS)
            stats.write_text(correct.replace("GERMANY", "POLAND"))
            with self.assertRaisesRegex(ValueError, "statistics"):
                video.game_roster(board, logs)
            stats.write_text(correct)
            for bad in (draw[:-1], draw + [(1, *LEADERS[0])], [(0, *LEADERS[1]), *draw[1:]]):
                file.write_text(json.dumps(bad))
                with self.assertRaises(ValueError):
                    video.game_roster(board, logs)
            self.assertNotIn(1, board.who)
            file.write_text(json.dumps(draw))
            video.game_roster(board, logs)
            self.assertEqual(board.who, dict(enumerate(LEADERS)))
            self.assertEqual(board.civ(1), "Germany")
            self.assertEqual(board.leader(1), "Ludwig II")
            board.who[1] = ("LEADER_BARBAROSSA", "CIVILIZATION_GERMANY")
            with self.assertRaisesRegex(ValueError, "observed player"):
                video.game_roster(board, logs)
            self.assertEqual(board.who[1][0], "LEADER_BARBAROSSA")

    def test_description_reports_the_first_goal_even_when_the_player_switches(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            table(root)
            folder = root / "game" / "game-p0"
            folder.mkdir()
            path = folder / "decisions.jsonl"

            def packet(turn, primary, tag="game-p0"):
                return json.dumps({"run": tag, "decision": {"turn": turn, "victory_portfolio": {
                    "assigned_target": "religious", "primary": primary}}}) + "\n"

            def notes():
                game = video.Table([root / "game"], None)
                board = video.Board(game)
                for p, (leader, civ) in enumerate(LEADERS):
                    board.introduce({"kind": "seat", "local_player": p, "leader": leader, "civ": civ})
                args = SimpleNamespace(score=(4, 5), game=10)
                return video.describe(game.title(5, 10), args, game, board, [], args.score)

            self.assertIn("previous turn’s world total, including city-states and Free Cities", notes())

            path.write_text(packet(1, "science") + packet(100, "culture"))
            text = notes()
            self.assertIn("LeapOfFaith 20261230, initially pursuing a Science victory  ·  Zulu", text)
            self.assertNotIn("Culture victory", text)
            self.assertEqual(text.count("initially pursuing"), 1)
            for missing in ("", "{", "null", packet(2, "science"), packet(1, "science", "game-p2"),
                            packet(1, "other"), packet(1, None)):
                path.write_text(missing)
                text = notes()
                self.assertNotIn("initially pursuing", text)
                self.assertNotIn("religion plan", text)

    def test_lobby_must_confirm_all_seats_and_difficulties_when_recorded(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            game = table(root)
            log = root / "game" / "hotseat.log"
            rows = [["0", "host", "PRINCE", "nil"], ["1", "ai", "EMPEROR", "nil"], ["2", "host", "PRINCE", "nil"]]
            log.write_text(f"[setup] Staging room readback {rows}")
            game.check_lobby(log)
            for bad in (rows[:-1], rows[:2] + rows[:1], rows[:2] + [["2", "host", "EMPEROR", "nil"]]):
                log.write_text(f"[setup] Staging room readback {bad}")
                with self.assertRaisesRegex(ValueError, "staging room"):
                    table(root)

    def test_the_title_is_the_operators(self):
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(table(Path(folder)).title(5, 7),
                             "[Series 5, Game 7] CIVVIS (Lv 4 Prince no-cheat) vs RHAI v5.227 (Lv 6 Emperor Cheats) | No Diplo")

    def test_each_player_has_its_level_and_maker(self):
        with tempfile.TemporaryDirectory() as folder:
            players = table(Path(folder)).players
        self.assertEqual(players[0], "Lv 4 (Prince) CIVVIS LeapOfFaith 20261230")
        self.assertEqual(players[1], "Lv 6 (Emperor) RHAI v5.227 Beta")

    def test_the_winner_is_read_from_the_result(self):
        with tempfile.TemporaryDirectory() as folder:
            won = table(Path(folder), winner_seat=1, turn=140, victory_type="VICTORY_TECHNOLOGY", at="2026-12-30T15:00:00.000Z").won
        self.assertEqual((won["who"], won["turn"], won["how"]), (1, 140, "Science"))


class News(unittest.TestCase):
    def setUp(self):
        with tempfile.TemporaryDirectory() as folder:
            self.board = video.Board(table(Path(folder)))
        for player, (leader, civ) in enumerate(LEADERS):
            self.board.introduce({"kind": "seat", "local_player": player, "leader": leader, "civ": civ})

    def said(self):
        return [line["text"] for line in self.board.news]

    def test_a_defeated_seat_leaves_the_map_but_can_still_lose_a_named_city(self):
        # Series 5 Game 12 kept drawing eleven Japanese units and a city after turn 166.
        town = city("Kawa", 5, 0)
        self.board.take(0, state(166, [town], [rival(1, units=[dict(id=8, x=1, y=2)])],
                                 units=[dict(id=7, x=4, y=3)]))
        self.board.take(2, state(166, [], units=[dict(id=10, x=2, y=3)]))
        before = self.board.shot()
        self.assertEqual(sorted(u["o"] for u in before["units"]), [0, 1, 2])
        self.assertIn(0, before["colors"])
        self.board.take(0, {"kind": "defeat", "player": 0, "turn": 166})
        after = self.board.shot()
        self.assertEqual([u["o"] for u in after["units"]], [2])
        self.assertEqual(after["cities"], [])
        self.assertNotIn(0, after["colors"])  # The page caches earlier terrain.
        self.assertEqual(len(after["rows"]), 3)
        self.assertTrue(after["rows"][-1]["gone"])
        self.assertEqual(after["rows"][-1]["colors"], before["colors"][0])
        self.board.take(2, state(167, [], [rival(1, [town], units=[dict(id=8, x=4, y=5)])]))
        fresh = self.board.shot()
        self.assertEqual([(c["name"], c["o"]) for c in fresh["cities"]], [("Kawa", 1)])
        self.assertEqual(fresh["units"], [dict(x=4, y=5, o=1)])
        self.assertEqual(self.said(), ["Zulu is eliminated", "Germany takes Kawa from Zulu"])

    def test_defeated_rivals_leave_the_map_even_if_an_observer_remembers_them(self):
        rival_report = rival(1, [city("Bonn", 7, 1)], units=[dict(id=3, x=5, y=1)])
        self.board.take(0, state(5, [], [rival_report]))
        self.board.take(2, {"kind": "defeat", "turn": 5, "player": 1})
        self.board.take(2, state(6, [], [rival_report]))
        shot = self.board.shot()
        self.assertNotIn(1, shot["colors"])
        self.assertEqual(shot["units"], [])
        self.assertEqual(shot["cities"], [])

    def test_first_sighting_of_a_small_rival_city_is_not_a_founding_date(self):
        # In Series 5 Game 11 a city first seen on turn 123 had production on turn 96.
        self.board.take(0, state(122, [], [rival(1)]))
        town = city("Bonn", 6, 1, pop=1)
        self.board.take(0, state(123, [], [rival(1, [town])]))
        self.board.take(2, state(123, [], [rival(1, [town])]))
        self.assertEqual(self.said(), ["Bonn spotted (Germany)"])
        line, = self.board.news
        self.assertEqual((line["turn"], line["kind"], line["who"]), (123, "city", (1,)))

    def test_a_new_settlement_on_the_owners_board_still_has_a_founding(self):
        self.board.take(0, state(12, []))
        first = city("Kawa", 4, 0, pop=1)
        self.board.take(0, state(12, [first]))
        self.board.take(0, state(13, [first, city("Bonn", 5, 1, pop=1)]))
        self.assertEqual(self.said(), ["Zulu founds Kawa", "Bonn spotted (Zulu)"])

    def test_no_founding_is_inferred_across_a_gap_or_on_a_saved_opening(self):
        first = city("Kawa", 4, 0, pop=2)
        self.board.take(0, state(43, [first]))
        self.board.take(0, state(49, [first, city("Nongoma", 5, 0, pop=1)]))
        self.assertEqual(self.said(), ["Kawa spotted (Zulu)", "Nongoma spotted (Zulu)"])

    def test_a_settlement_can_start_with_two_population(self):
        # Ratumacos in Game 9 had two people when the Settler founded it.
        self.board.take(0, state(49, []))
        self.board.take(0, state(50, [city("Ratumacos", 4, 0, pop=2)]))
        self.assertEqual(self.said(), ["Zulu founds Ratumacos"])

    def test_gathering_storm_uses_the_whole_tree_even_when_the_future_stayed_hidden(self):
        # Series 5 Game 11 ended with just 70 technologies and 57 civics revealed.
        seat = dict(kind="seat", local_player=0, ruleset="RULESET_EXPANSION_2", modes=[],
                    rival_mods=["7c2356d0-dec0-476d-9e7b-02d697dde6b2"])
        trees = tuple(len(json.loads((video.ROOT / "data" / (key + ".json")).read_text())) for key in ("techs", "civics"))
        for change, standard in [({}, True), ({"rival_mods": []}, True), ({"ruleset": "RULESET_STANDARD"}, False),
                                 ({"modes": ["GAMEMODE_RANDOM"]}, False), ({"rival_mods": ["unknown"]}, False),
                                 ({"modes": None}, False)]:
            with self.subTest(change=change), tempfile.TemporaryDirectory() as folder:
                board = video.Board(table(Path(folder)))
                board.introduce(seat)
                board.introduce({**seat, **change})
                board.introduce(seat)
                board.introduce(state(1, [], research_tree=[{}] * 70, civic_tree=[{}] * 57))
                panel = board.shot()
                self.assertEqual((panel["techTotal"], panel["civicTotal"]), trees if standard else (70, 57))
                self.assertEqual(panel["fullTrees"], standard)
                board.introduce(state(2, [], research_tree=[{}] * 81))
                panel = board.shot()
                self.assertFalse(panel["fullTrees"])
                self.assertEqual(panel["techTotal"], 81)

    def test_tracker_uses_the_host_scale_and_world_rankings(self):
        self.board.introduce(state(1, [], research_tree=[{}] * 77, civic_tree=[{}] * 57))
        self.board.introduce(state(2, [], research_tree=[{}] * 69))
        self.board.take(0, state(139, [], [rival(1, public_stats={"city_count": 10}, culture_turns_to_victory=11)],
                                 science_projects=sorted(video.LAUNCHES), science_victory_points=12,
                                 science_victory_points_needed=25, science_victory_points_per_turn=7,
                                 cities_following_religion=18, religions=[{"founder": 0, "type": "RELIGION_ISLAM"}],
                                 public_stats={"city_count": 12, "religious_conversion": [2, 3],
                                               "production": 904, "unit_count": 33}))
        self.assertIsNone(self.board.shot()["cityTotal"])
        self.board.take(2, state(139, [], public_stats={"city_count": 8}, science_victory_points=-1))
        shot = self.board.shot()
        self.assertEqual((shot["techTotal"], shot["civicTotal"]), (77, 57))
        self.assertIsNone(shot["cityTotal"])  # All three majors are known, but not every city-state.
        self.assertFalse(shot["diplomatic"])
        a, b, c = (self.board.row(i) for i in range(3))
        self.assertEqual((a["launched"], a["launches"], a["distance"], a["goal"], a["speed"]), (True, 4, 12, 25, 7))
        self.assertEqual((a["faiths"], a["converted"], a["religionTarget"]), (18, 2, 3))
        self.assertEqual((a["prod"], a["units"], b["cultureTurns"]), (904, 33, 11))
        self.assertIsNone(b["units"])
        self.assertIsNone(c["distance"])
        self.assertIsNone(c["launches"])

    def test_space_race_names_only_a_confirmed_sequence(self):
        projects = ["PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_BASE"]
        for turn, observed, count, label in [
            (100, [], 0, None),
            (101, [projects[1]], 1, None),
            (102, [projects[0]] * 2 + ["PROJECT_CAMPUS_RESEARCH_GRANTS"], 1, "Satellite"),
            (103, projects[1::-1], 2, "Moon"),
            (104, projects, 3, "Mars"),
        ]:
            self.board.take(0, state(turn, [], science_projects=observed))
            r = self.board.row(0)
            self.assertEqual((r["launches"], r["spaceMilestone"]), (count, label))

    def test_a_city_that_changes_hands_is_told_once(self):
        self.board.take(0, state(30, [city("Kawa", 5, 0)]))
        self.board.take(0, state(31, [], [rival(1, [city("Kawa", 5, 0)])]))
        self.board.take(2, state(31, [], [rival(1, [city("Kawa", 5, 0)])]))
        self.assertEqual(self.said(), ["Germany takes Kawa from Zulu"])

    def test_a_city_lost_out_of_sight_is_a_loss_and_not_told_again(self):
        self.board.take(0, state(30, [city("Kawa", 5, 0)]))
        self.board.take(0, state(31, []))
        self.board.take(2, state(32, [], [rival(1, [city("Kawa", 5, 0)])]))
        self.assertEqual(self.said(), ["Zulu loses Kawa"])

    def test_finished_log_waits_for_contact_or_a_completed_turn(self):
        self.board.treaties = {5: {(0, 1): [True]}, 6: {(0, 1): [False, True]}}
        self.board.take(0, state(5, [], [rival(1, at_war=False)]))
        self.assertEqual(self.said(), [])
        self.board.take(0, state(5, [], [rival(1, at_war=True)]))
        self.assertEqual(self.said(), ["War: Zulu and Germany"])
        self.board.take(2, state(6, [], [rival(1, at_war_with=[])]))
        self.assertEqual(self.board.wars, {(0, 1)})
        self.assertEqual(len(self.said()), 1)
        self.board.take(0, state(7, [], [rival(1, at_war=True)]))
        self.assertEqual([(r["turn"], r["kind"]) for r in self.board.news], [(5, "war"), (6, "peace"), (6, "war")])
        self.assertEqual(self.board.wars, {(0, 1)})

    def test_fresh_reports_can_see_both_changes_and_a_third_party(self):
        self.board.treaties = {2: {(1, 2): [True, False], (0, 2): [True]}}
        self.board.take(0, state(2, [], [rival(1, at_war_with=[2]), rival(2, at_war=False)]))
        self.assertEqual(self.board.wars, {(1, 2)})
        self.board.take(2, state(2, [], [rival(1, at_war=False)]))
        self.assertEqual(self.board.wars, set())
        self.board.settle_wars(2)
        self.assertEqual(self.board.wars, {(0, 2)})
        self.board.take(-1, {"kind": "defeat", "player": 2})
        self.assertEqual(self.board.wars, set())
        self.assertEqual([r["kind"] for r in self.board.news], ["war", "peace", "war", "war"])

    def test_war_and_peace(self):
        self.board.take(0, state(10, [], [rival(1)]))
        self.board.take(0, state(11, [], [rival(1, at_war=True)]))
        self.board.take(0, state(25, [], [rival(1)]))
        self.assertEqual(self.said(), ["War: Zulu and Germany", "Peace: Zulu and Germany"])

    def test_two_ottomans_keep_their_letters_when_score_or_survival_changes(self):
        # Series 5 Game 4 drew both Suleimans. Introduce the higher seat first.
        board = video.Board(self.board.table)
        other = rival(1, leader="LEADER_SULEIMAN_ALT", civ="CIVILIZATION_OTTOMAN", score=80)
        board.introduce(state(1, [], [other]))
        board.introduce({"kind": "seat", "local_player": 0, "leader": "LEADER_SULEIMAN", "civ": "CIVILIZATION_OTTOMAN"})
        board.take(0, state(1, [], [other], score=60))
        self.assertEqual([r["name"] for r in board.shot()["rows"]], ["Ottomans B", "Ottomans A", "?"])
        board.take(0, state(2, [], [dict(other, at_war=True)], score=90))
        panel = board.shot()
        self.assertEqual([r["name"] for r in panel["rows"]], ["Ottomans A", "Ottomans B", "?"])
        self.assertEqual(panel["wars"], [["Ottomans A", "Ottomans B"]])
        self.assertEqual(panel["news"][0]["text"], "War: Ottomans A and Ottomans B")
        board.take(-1, {"kind": "defeat", "player": 0})
        self.assertEqual(board.civ(1), "Ottomans B")

    def test_no_letter_for_unknown_players_or_city_states(self):
        board = video.Board(self.board.table)
        board.minors[3] = board.minors[4] = {"civ": "CIVILIZATION_GENEVA"}
        self.assertEqual([board.civ(p) for p in range(5)], ["?", "?", "?", "Geneva", "Geneva"])

    def test_a_player_no_seat_has_met_has_a_name_and_no_numbers(self):
        self.board.take(0, state(1, [], score=5))
        unmet = next(row for row in self.board.shot()["rows"] if row["id"] == 1)
        self.assertEqual((unmet["name"], unmet["met"], unmet["score"], unmet["capitals"]), ("Germany", False, None, None))

    def test_a_religion_belongs_to_its_founder(self):
        self.board.take(0, state(40, [], [rival(1, religion="RELIGION_BUDDHISM")], religions=[{"founder": 0, "type": "RELIGION_BUDDHISM"}]))
        self.assertEqual(self.said(), ["Zulu founds Buddhism"])
        self.assertIsNone(self.board.row(1)["faiths"])


    def test_one_attack_on_several_players_is_one_line(self):
        self.board.take(0, state(10, [], [rival(1), rival(2)]))
        self.board.take(0, state(11, [], [rival(1, at_war=True), rival(2, at_war=True)]))
        self.assertEqual(self.said(), ["War: Zulu and Germany, Rome"])
        self.assertEqual(video.tally(self.board.news, 0, 11)["war"], 2)

    def test_a_launch_and_a_conversion_are_told_once(self):
        towns = [city("Berlin", 4, 1, religion="RELIGION_BUDDHISM"), city("Bonn", 6, 1, religion="RELIGION_BUDDHISM")]
        for turn in (90, 91):
            self.board.take(0, state(turn, [], [rival(1, towns, science_projects=["PROJECT_LAUNCH_EARTH_SATELLITE"], public_stats={"city_count": 3})],
                                     religions=[{"founder": 0, "type": "RELIGION_BUDDHISM"}]))
        self.assertEqual(self.said(), ["Zulu founds Buddhism", "Germany launches its first satellite", "Germany turns to Buddhism, the religion of Zulu"])

    def test_launch_story_uses_the_actual_project_even_when_earlier_reports_are_missing(self):
        self.board.launch(1, ["PROJECT_LAUNCH_MARS_BASE"])
        self.assertEqual(self.board.news[-1]["stage"], 3)

    def test_half_the_cities_are_no_conversion(self):
        self.board.take(0, state(90, [], [rival(1, [city("Berlin", 4, 1, religion="RELIGION_BUDDHISM")], public_stats={"city_count": 2})],
                                 religions=[{"founder": 0, "type": "RELIGION_BUDDHISM"}]))
        self.assertEqual(self.said(), ["Zulu founds Buddhism"])


class Wonders(unittest.TestCase):
    def setUp(self):
        News.setUp(self)

    said = News.said

    def test_a_wonder_without_a_sure_name_has_its_number(self):
        self.board.names = {(1, 2): "Petra"}
        for turn, total in ((40, 0), (50, 1), (60, 2)):
            self.board.take(0, state(turn, [], [rival(1, public_stats={"wonder_count": total})]))
        self.assertEqual(self.said(), ["Germany completes its 1st wonder", "Germany completes Petra"])

    def test_a_wonder_in_a_taken_city_was_not_built_by_its_new_owner(self):
        self.board.take(0, state(40, [city("Kawa", 7, 0)], [rival(1, public_stats={"wonder_count": 0})]))
        self.board.take(0, state(41, [], [rival(1, [city("Kawa", 7, 0)], public_stats={"wonder_count": 1})]))
        self.assertEqual(self.said(), ["Germany takes Kawa from Zulu"])

    def test_the_games_own_log_names_every_finished_wonder(self):
        with tempfile.TemporaryDirectory() as folder:
            logs = Path(folder)
            (logs / "City_BuildQueue.csv").write_text(
                "Game Turn, City, Production Added, Current Item, Current Production, Production Needed, Overflow\n"
                "60, LOC_CITY_NAME_HA_NOI, 30.0, BUILDING_PETRA, 170.0, 200, 0.0\n"
                "61, LOC_CITY_NAME_HA_NOI, 30.0, BUILDING_PETRA, 200.0, 200, 0.0\n"
                "61, LOC_CITY_NAME_BERLIN, 30.0, BUILDING_LIBRARY, 90.0, 90, 0.0\n"
                "70, LOC_CITY_NAME_BONN, 9.0, BUILDING_TEMPLE_ARTEMIS, 180.0, 180, 0.0\n71, LOC_CITY")
            (logs / "AI_CityBuild.csv").write_text("Game Turn, Player, City, Food Adv.\n1, 0, LOC_CITY_NAME_HA_NOI, 1\n5, 1, LOC_CITY_NAME_BONN, 1\n")
            built = video.finished(logs, {"BUILDING_PETRA", "BUILDING_TEMPLE_ARTEMIS"})
        self.assertEqual(built, [(61, "hanoi", 0, "Petra"), (70, "bonn", 1, "the Temple of Artemis")])
        self.board.built = built
        self.board.take(0, state(60, []))
        self.assertEqual(self.said(), [])
        self.board.take(2, state(70, [city("Hà Nội", 8, 0)]))                              # who holds the city by the board, or else by the log
        self.assertEqual(self.said(), ["Rome completes Petra", "Germany completes the Temple of Artemis"])

    def test_a_name_is_inferred_only_when_one_answer_fits(self):
        def look(turn, wonders, *totals):
            return (0.0, 0, state(turn, [dict(city("Kawa", 1, 0), buildable=[{"t": w} for w in wonders])],
                                  [rival(p, public_stats={"wonder_count": n}) for p, n in enumerate(totals, 1)], public_stats={"wonder_count": 0}))
        tiles = (0.0, 0, {"kind": "tiles", "turn": 40, "plots": [{"o": 1, "wo": "BUILDING_PETRA"}, {"o": 1, "wo": "BUILDING_ORACLE"}, {"o": 2, "wo": "BUILDING_ORACLE"}]})
        events = [tiles, look(41, ["BUILDING_PETRA", "BUILDING_ORACLE"], 0, 0), look(50, ["BUILDING_ORACLE"], 0, 0), look(51, [], 0, 1)]
        self.assertEqual(video.inferred(events, 3, video.wonder_keys(events)), {(2, 1): "the Oracle"})
        both = [tiles, look(41, ["BUILDING_PETRA", "BUILDING_ORACLE"], 0, 0), look(42, [], 1, 0)]
        self.assertEqual(video.inferred(both, 3, video.wonder_keys(both)), {})


class Reasons(unittest.TestCase):
    """The strip under the map, from lines that games of Series 5 wrote."""

    def minds(self, *lines, goal="religious"):
        with tempfile.TemporaryDirectory() as folder:
            seat = Path(folder) / "game" / "game-p0"
            seat.mkdir(parents=True)
            (seat / "why.log").write_text('{"civ":null}\n' + "\n".join("[why] " + line for line in lines))
            (seat / "decisions.jsonl").write_text(json.dumps({"decision": {"turn": 1, "victory_portfolio": {"primary": goal}}}) + "\n{")
            return video.Minds(["game"], [Path(folder) / "game"], [0])

    def test_the_plan_and_the_research_hold_until_the_next_ones(self):
        minds = self.minds(
            "t1 Strategy/Strategy Grand strategy: expansion | the first half is reserved for expansion and defense — 3 cities of 10 wanted, power 24 against the strongest rival's 0; best lane science at 100% progress",
            "t1 Research/Decision Researching horseback riding | the most valuable step toward rocketry, which science needs",
            "t3 Diplomacy/Decision Offering peace to Poland | outmatched: 791 power against their 2006")
        self.assertEqual(minds.on(0, 3, "Zulu", "LeapOfFaith"), {
            "seat": 0, "civ": "Zulu", "handle": "LeapOfFaith", "goal": "Religion", "lines": [
                ["PLAN", "Settle new land and stay safe, 3 of 10 cities so far"],
                ["TALKS", "Asks Poland for peace: army strength 791 against 2,006"],
                ["TECH", "Horseback Riding, a step to Rocketry"]]})

    def test_a_switch_needs_confirmed_goals_on_both_turns_for_this_player(self):
        with tempfile.TemporaryDirectory() as tmp:
            run = Path(tmp) / "game"
            seat = run / "game-p0"
            seat.mkdir(parents=True)

            def decision(t, goal, owner=seat.name):
                return json.dumps({"run": owner, "decision": {"turn": t, "victory_portfolio": {"primary": goal}}})

            (seat / "decisions.jsonl").write_text("\n".join([
                decision(74, "domination"), decision(75, "domination"), decision(75, "science"),
                decision(75, "religious", "game-p1"), decision(76, "unknown"), decision(77, "culture")]))
            minds = video.Minds(["game"], [run], [0])

            def strip(t):
                return minds.on(0, t, "Mongolia", "SiegeTheDay")

            self.assertIsNone(strip(73)["goal"])
            self.assertEqual(strip(75), {"seat": 0, "civ": "Mongolia", "handle": "SiegeTheDay",
                                         "goal": "Science", "previousGoal": "Domination", "lines": []})
            self.assertEqual(strip(76)["goal"], "Science")
            self.assertEqual(strip(77)["goal"], "Culture")
            for turn in (74, 76, 77):
                self.assertNotIn("previousGoal", strip(turn))

            # The second run takes over turn 75 without a report from this player.
            resumed = Path(tmp) / "again"
            (resumed / "again-p0").mkdir(parents=True)
            (resumed / "events.jsonl").write_text('{"kind":"watch_seat_begin","turn":75,"relay_utc":"2026-12-31T00:00:00Z"}')
            (resumed / "again-p0" / "decisions.jsonl").write_text(decision(76, "religious", "again-p0"))
            minds = video.Minds(["game", "again"], [run, resumed], [0])
            self.assertEqual(strip(75)["goal"], "Domination")
            self.assertEqual(strip(76)["goal"], "Religion")
            self.assertNotIn("previousGoal", strip(76))

    def test_the_weightiest_matter_of_the_turn_comes_first(self):
        minds = self.minds(
            "t9 Strategy/Strategy Campaign aimed at Aztec | already at war; first objective Chalco",
            "t9 Military/Decision Assault forecast for Chalco: 45% by turn +12, 1.0 units lost, short of: nothing | P% by turn +1..+12: 0/45  [civ6 (49,55) = axial (22,55)]",
            "t9 Military/Detail the crossbowman walks 3 tiles | not for the viewer",
            "t9 Faith/Decision missionary 62 spends a charge on Calcutta where it stands | charge-spent-at-the-gate: we still owe this city",
            "t9 Faith/Decision apostle 63 spends a charge on Agra where it stands | charge-spent-at-the-gate: we still owe this city",
            "t9 Research/Decision Researching currency | worth 29 to the religion plan, ahead of archery at 25")
        self.assertEqual(minds.lines(0, 9), [["WAR", "45% chance to take Chalco within 12 turns, by its own forecast"],
                                             ["FAITH", "Preaches in Calcutta, Agra"], ["TECH", "Currency"]])

    def test_a_player_without_a_log_has_no_reasons(self):
        self.assertEqual(self.minds().on(0, 5, "Zulu", "LeapOfFaith")["lines"], [])


class Recaps(unittest.TestCase):
    def test_culture_finish_uses_observed_tourists_and_the_target_at_the_time(self):
        story = video.Story({0: "RHAI"})
        for t, tourists, needed in [(60, 5, 10), (90, 15, None), (107, 33, 129), (108, 34, 140),
                                     (123, 105, 210), (129, 194, 238), (132, 243, 235), (133, 250, 235)]:
            r = dict.fromkeys(video.Story.KEYS)
            r.update(id=0, name="Greece", met=t > 60, gone=False, colors=[], tourists=tourists, needed=needed)
            story.note({"turn": t, "rows": [r]})
        self.assertFalse(story.recap(125, 100, [])["events"])
        card = story.recap(132, 0, [], result={"who": 0, "how": "Culture", "turn": 132})
        self.assertEqual([(e["turn"], e["text"]) for e in card["events"]], [
            (107, "Greece draws 33/129 tourists"), (123, "Greece draws 105/210 tourists"),
            (129, "Greece draws 194/238 tourists"), (132, "Greece wins a Culture victory")])

    def test_jump_in_tourism_uses_one_observation_without_intermediate_counts(self):
        story = video.Story({0: "RHAI"})
        for t, tourists in [(100, 5), (110, 82), (115, 94), (120, 103)]:
            r = dict.fromkeys(video.Story.KEYS)
            r.update(id=0, name="Mapuche", met=True, gone=False, colors=[], tourists=tourists, needed=100)
            story.note({"turn": t, "rows": [r]})
        card = story.recap(120, 0, [], result={"who": 0, "how": "Culture", "turn": 120})
        self.assertEqual([e["turn"] for e in card["events"]], [110, 120])

    def test_religious_finish_follows_the_founder_and_the_faith_spreading(self):
        # Series 5 Game 10. The founder comes second in a conversion report.
        news = [{"turn": 34, "kind": "faith", "who": (4,), "text": "Zulu founds Buddhism"}]
        news += [{"turn": t, "kind": "faith", "who": (p, 4), "text": "Buddhism spreads"}
                 for t, p in [(63, 2), (81, 7), (100, 8), (104, 1), (108, 9), (115, 5), (135, 3), (139, 0)]]
        news += [{"turn": 88, "kind": "wonder", "who": (4,), "text": "Zulu completes Kotoku-in"},
                 {"turn": 100, "kind": "faith", "who": (4, 7), "text": "Zulu follows another faith"},
                 {"turn": 144, "kind": "launch", "who": (0,), "text": "Mongolia reaches Mars"}]
        news.sort(key=lambda n: n["turn"])
        recap = video.told(news, 0, 151, result={"who": 4, "how": "Religious"})
        kept = sorted(recap, key=lambda e: -e["weight"])[:4]
        self.assertTrue(all(e["kind"] == "faith" and e["who"][-1] == 4 for e in kept))
        self.assertEqual((min(e["turn"] for e in kept), max(e["turn"] for e in kept)), (34, 139))
        self.assertTrue(all("weight" not in e for e in news))

    def test_wrap_up_does_not_lose_the_winning_launches_to_other_events(self):
        news = [{"turn": i, "kind": "take", "who": (0, 1), "text": "City captured"} for i in range(20, 40)]
        news += [{"turn": t, "kind": "launch", "who": (0,), "text": "Launch", "stage": i}
                 for i, t in enumerate((111, 114, 125, 131), 1)]
        news.append({"turn": 133, "kind": "launch", "who": (1,), "text": "Another launch"})
        kept = video.told(news, 0, 141, most=4, result={"who": 0, "how": "Science"})
        self.assertEqual([n["turn"] for n in kept], [111, 114, 125, 131])

    def test_domination_distinguishes_a_capture_from_a_loss(self):
        news = [{"turn": 100, "kind": "take", "who": (0, 1), "text": "Rome takes Paris from France"},
                {"turn": 103, "kind": "take", "who": (0,), "text": "Rome loses Lyon"},
                {"turn": 110, "kind": "take", "who": (1, 0), "text": "France takes Rouen from Rome"},
                {"turn": 111, "kind": "wonder", "who": (), "text": "Petra is completed"}]
        selected = video.told(news, 0, 120, most=1, result={"who": 0, "how": "Domination"})
        self.assertEqual(selected[0]["text"], "Rome takes Paris from France")

    def test_regular_recap_covers_the_period_without_using_the_later_result(self):
        news = [{"turn": t, "kind": "launch", "who": (1,), "text": "Satellite", "stage": 1} for t in range(126, 136)]
        news += [{"turn": 138, "kind": "take", "who": (2, 3), "text": "City captured"},
                 {"turn": 144, "kind": "launch", "who": (0,), "text": "Mars", "stage": 3},
                 {"turn": 149, "kind": "war", "who": (3,), "text": "Player eliminated"},
                 {"turn": 151, "kind": "launch", "who": (0,), "text": "Expedition", "stage": 4}]
        shortlist = video.told(news, 125, 150)
        kept = sorted(shortlist, key=lambda e: -e["weight"])[:4]
        self.assertEqual([e["turn"] for e in video.told(news, 125, 150, most=4)], [126, 138, 144, 149])
        self.assertEqual({e["turn"] for e in kept}, {126, 138, 144, 149})
        self.assertTrue(all(125 < e["turn"] <= 150 for e in shortlist))

    def test_confirmed_finish_replaces_a_stale_race_without_changing_earlier_rankings(self):
        story = video.Story({0: "CIVVIS", 1: "RHAI"})

        def result(victory, current, other=None):
            rows = [dict.fromkeys(video.Story.KEYS) | {"id": p, "name": name, "met": True, "gone": False, "colors": []} | values
                    for p, (name, values) in enumerate([("Zulu", current), ("Rome", other or {})])]
            story.note({"turn": 151, "rows": rows})
            win = {"who": 0, "how": victory, "turn": 151}
            news = [{"turn": i, "kind": "war", "text": "Opponent eliminated", "who": (0,)} for i in range(1, 10)]
            card = story.recap(151, 0, news, result=win)
            self.assertGreater(card["events"][-1]["weight"], max(e["weight"] for e in card["events"][:-1]))
            self.assertEqual(card["events"][-1]["text"], f"Zulu wins a {victory} victory")
            race = "RELIGION" if victory == "Religious" else victory.upper()
            entry, = [r for r in card["races"] if r["race"] == race]
            self.assertEqual((entry["side"], entry["name"]), ("CIVVIS", "Zulu"))
            return entry["text"]

        # Game 10's last rankings still said 8/10 when Shaka won.
        faith = {"converted": 8, "religionTarget": 10, "faiths": 99}
        self.assertEqual(result("Religious", faith), "99 cities  WON")
        self.assertEqual(story.recap(151, 125, [])["races"][0]["text"], "99 cities  8/10 civs")
        self.assertEqual(result("Religious", {**faith, "converted": 10}), "99 cities  10/10 civs")
        self.assertEqual(result("Science", {"techs": 68}, {"distance": 15, "goal": 25}), "68 techs  WON")
        self.assertEqual(result("Science", {"distance": 31, "goal": 25, "speed": 15}), "31/25 ly  +15 ly/t")
        self.assertEqual(result("Culture", {"tourists": 70, "needed": 110, "civics": 45}), "45 civics  WON")
        self.assertEqual(result("Domination", {"capitals": 1, "city": 12}, {"mil": 5000}), "12 cities  WON")
        self.assertEqual(result("Diplomatic", {}), "WON")
        self.assertEqual(result("Score", {}), "WON")

    def test_the_last_turn_can_have_a_recurring_recap_and_a_result(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(video, "Page") as page:
            def draw(card, path):
                path.write_text("result" if card.get("over") else "so far")

            page.return_value.draw.side_effect = draw
            cards = video.draw_recaps(Path(tmp), [(9.5, {"turn": 150}), (float("inf"), {"turn": 150, "over": True})])
            self.assertEqual([(at, Path(row["still"]).read_text()) for at, row in cards], [(9.5, "so far"), (float("inf"), "result")])

    def test_world_city_counts_only_come_from_the_previous_full_round(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(video, "Page") as page:
            recaps = [(5, {"turn": 25}), (10, {"turn": 50}), (float("inf"), {"turn": 135, "over": True})]
            reports = {24: {"cityTotal": 49}, 25: {"cityTotal": 52}, 49: {"field": {1: (25, 6)}},
                       50: {"cityTotal": 92}, 134: {"cityTotal": 153}, 135: {"cityTotal": 56}}
            video.draw_recaps(Path(tmp), recaps, reports)
            self.assertEqual([call.args[0]["cityTotal"] for call in page.return_value.draw.call_args_list], [49, None, 153])

    @unittest.skipUnless(shutil.which("node"), "needs Node to read the recap headings")
    def test_first_sightings_do_not_claim_to_count_every_settlement(self):
        script = Path(video.__file__).with_name("series_cards.html").read_text().split("<script>")[1].split("</script>")[0]
        run = subprocess.run(["node", "-"], input="const document = {querySelector: () => ({getContext: () => ({})})};\n" + script + """
const assert = require('node:assert/strict');
const count = {city: 85, take: 18, wonder: 39, war: 37};
const final = recapSummary({turn: 135, over: true, cityTotal: 153, count});
assert.equal(final[0], 'TURN 135  ·  153 cities worldwide on turn 134');
assert.ok(final[1].includes('18 cities changed hands'));
assert.ok(!final.join(' ').includes('85'));
assert.deepEqual(recapSummary({turn: 50, since: 25, count: {city: 10, war: 1}}), ['Reports since turn 25  ·  1 war began']);
assert.deepEqual(recapSummary({turn: 25, since: 0, count: {city: 3}}), []);
assert.deepEqual(recapSummary({turn: 25, since: 0, count: {}, cityTotal: 1}), ['1 city worldwide on turn 24']);
""", text=True, capture_output=True, timeout=15)
        self.assertEqual(run.returncode, 0, run.stderr)

    @unittest.skipUnless(shutil.which("node"), "needs Node to check the ranking columns")
    def test_recap_status_leaves_room_for_the_player_and_rank_change(self):
        script = Path(video.__file__).with_name("series_cards.html").read_text().split("<script>")[1].split("</script>")[0]
        run = subprocess.run(["node", "-"], input="""
const document = {querySelector: () => ({getContext: () => ({
  beginPath(){}, arc(){}, stroke(){}, fill(){}, roundRect(){}, fillRect(){}
})})};
""" + script + """
const assert = require('node:assert/strict');
trend = () => {};
for (const over of [true, false]) {
  const ranking = [{gone:true}, {met:false}, {met:true,score:1234,moved:2}].map(
    row => ({...row, name:'Japan', side:'CIVVIS', colors:['white','red']}));
  const rows = [];
  text = (x,y,label,size,color,weight,align,width=1700) => {
    if (label === 'Japan') rows.push({y, cells:[]});
    if (rows.length && rows.at(-1).y === y)
      rows.at(-1).cells.push([label, align === 'right' ? x-width : x, align === 'right' ? x : x+width]);
  };
  recap({turn:173, over, count:{}, ranking, races:[], events:[]});
  assert.equal(rows.length,3);
  for (const [index,{cells}] of rows.entries()) {
    assert.deepEqual(cells.slice(0,3).map(c=>c[0]), ['Japan','CIVVIS',['eliminated','not met',1234][index]]);
    for (let i=1; i<cells.length; i++) assert.ok(cells[i][1] - cells[i-1][2] >= 8, JSON.stringify(cells));
  }
  assert.equal(rows[2].cells.length,over?3:4);
}
""", text=True, capture_output=True, timeout=15)
        self.assertEqual(run.returncode, 0, run.stderr)

    def test_progress_and_ties_follow_the_tracker_in_recaps(self):
        story = video.Story({0: "CIVVIS", 1: "RHAI"})

        def leader(a, b, lane="SCIENCE"):
            rows = [dict.fromkeys(video.Story.KEYS) | {"id": p, "name": f"P{p}", "gone": False, "met": True, "colors": []} | values
                    for p, values in enumerate((a, b))]
            story.note({"turn": 125, "rows": rows})
            return next((r["name"], r["text"]) for r in story.races(125) if r["race"] == lane)

        self.assertEqual(leader({"techs": 55, "launches": 2}, {"techs": 62, "launches": 2}), ("P1", "2 of 4 launches"))
        self.assertEqual(leader({"launches": 2, "spaceMilestone": "Moon"}, {"techs": 70}), ("P0", "Moon  2/4"))
        self.assertEqual(leader({"launched": True}, {"launches": 3}), ("P0", "Expedition launched"))
        self.assertEqual(leader({"distance": 10, "speed": 2}, {}), ("P0", "10 ly  +2 ly/t"))
        trip = {"distance": 2, "goal": 25, "speed": 0}
        self.assertEqual(leader(trip, {}), ("P0", "2/25 ly  0 ly/t  Stalled"))
        moving = {"launched": True, "distance": 0, "goal": 25, "speed": 1}
        self.assertEqual(leader(trip, moving), ("P1", "0/25 ly  +1 ly/t"))
        self.assertEqual(leader(trip | {"distance": 25}, moving)[0], "P0")
        self.assertEqual(leader(trip, moving | {"speed": None})[0], "P0")
        self.assertEqual(leader(trip, {"launches": 3, "techs": 77})[0], "P0")
        self.assertEqual(leader(trip | {"speed": 1}, moving | {"speed": 5})[0], "P0")
        for update in ({"speed": None}, {"distance": 0, "launched": True}, {"distance": 25},
                       {"goal": None}, {"speed": 1}):
            self.assertNotIn("Stalled", leader(trip | update, {})[1])
        fast = {"launches": 4, "distance": 12, "goal": 25, "speed": 7}
        self.assertEqual(leader({"launches": 4, "distance": 6, "goal": 25}, fast), ("P1", "12/25 ly  +7 ly/t"))
        self.assertEqual(leader({"techs": 70}, {"distance": 8, "goal": 25}), ("P1", "8/25 ly"))
        self.assertEqual(leader({"launches": 4, "met": False}, {"techs": 43}), ("P1", "43 technologies"))
        self.assertEqual(leader({"civics": 12}, {"civics": 14}, "CULTURE"), ("P1", "14 civics"))
        self.assertEqual(leader({"tourists": 50, "needed": 100}, {"tourists": 40, "needed": 55, "cultureTurns": 6.1}, "CULTURE"),
                         ("P1", "40/55 tourists  ~7t"))
        self.assertEqual(story.races(125, final=True)[0]["text"], "40/55 tourists")
        self.assertEqual(leader({"converted": 4, "faiths": 36, "religionTarget": 10}, {"converted": 4, "faiths": 45, "religionTarget": 10}, "RELIGION"),
                         ("P1", "45 cities  4/10 civs"))
        self.assertEqual(leader({"capitals": 2, "city": 5}, {"capitals": 2, "city": 8}, "DOMINATION"), ("P1", "2 of 2 capitals"))

    def test_trends_stop_at_the_turn_and_the_ranking_shows_who_moved(self):
        story = video.Story({0: "CIVVIS", 1: "RHAI"})
        for turn, scores in ((1, (5, 0)), (25, (50, 80)), (50, (120, 100)), (51, (130, 101))):
            story.note({"turn": turn, "rows": [dict.fromkeys(video.Story.KEYS, 1) | {"id": p, "name": f"P{p}", "gone": False, "met": True, "colors": ["#000000", "#ffffff"], "score": s}
                                              for p, s in enumerate(scores)]})
        news = [{"turn": 30, "kind": "city", "text": "P0 founds Kawa", "who": (0,)}, {"turn": 31, "kind": "take", "text": "P0 takes Bonn", "who": (0, 1)},
                {"turn": 51, "kind": "wonder", "text": "P1 completes Petra", "who": (1,)}]
        card = story.recap(50, 25, news)
        self.assertEqual(card["trends"]["score"][0], [[1, 5], [25, 50], [50, 120]])
        self.assertEqual([(r["name"], r["score"], r["moved"]) for r in card["ranking"]], [("P0", 120, 1), ("P1", 100, -1)])
        self.assertEqual(([e["text"] for e in card["events"]], card["count"]), (["P0 takes Bonn"], {"city": 1, "take": 1, "wonder": 0, "war": 0}))

    def test_a_card_goes_in_where_its_turn_starts_and_the_film_goes_on_after_it(self):
        panels = [{"wall": 100.0, "picture": "a"}, {"wall": 130.0, "picture": "b"}]
        spans = video.halved([(100.0, 150.0)], [130.0])
        self.assertEqual(spans, [(100.0, 130.0), (130.0, 150.0)])
        made = video.with_cards(video.pieces(spans, [(90.0, 200.0, Path("01.mp4"))], panels), [(130.0, {"still": "recap.jpg", "from": 0, "to": 12, "panels": []})])
        self.assertEqual([p.get("still") or (p["from"], p["to"], p["panels"][0][1]) for p in made], [(10.0, 40.0, "a"), "recap.jpg", (40.0, 60.0, "b")])
        self.assertEqual(video.video_time(made, 130.0), 42.0)

    def test_the_highlights_take_battles_from_every_part_and_the_whole_finish(self):
        begins = [(100.0 * i, i % 2, 5 * i + 1) for i in range(12)]
        actions = [(at + 40, seat, "ATTACK") for at, seat, _ in begins[:10]] + [(at + 70, seat, "MOVE_TO") for at, seat, _ in begins]
        news = [{"turn": 11, "kind": "take", "text": "", "who": (0, 1), "at": 250.0}]
        clips = video.highlights(begins, actions, news, [(0.0, 1200.0)])
        self.assertEqual((clips[0], clips[-1]), ((0.0, 22.0), (1125.0, 1200.0)))
        self.assertTrue(any(a < 247 and 250 < b for a, b in clips))                         # the city that fell, with what led to it
        self.assertTrue(all(a < b <= c for (a, b), (c, _) in zip(clips, clips[1:])))
        self.assertEqual({int(a // 500) for a, _ in clips}, {0, 1, 2})

    def test_highlights_prefer_filmed_action_to_an_interrupted_turn(self):
        begins = [(100, 0, 11), (170, 1, 11), (220, 0, 12)]
        moves = [(111, 0, "ATTACK"), (112, 0, "ATTACK"), (153, 0, "FOUND_CITY"), (184, 1, "ATTACK")]
        gaps = [(100, 130), (175, 192), (1150, 1190)]
        clips = video.highlights(begins, moves, [], [(0, 1200)], gaps)
        self.assertEqual(clips[0], (0, 22))
        self.assertTrue(any(a < 153 < b for a, b in clips))
        self.assertFalse(any(a < y and b > x for a, b in clips for x, y in gaps[:2]))
        self.assertEqual(clips[-1], (1125, 1200))

    def test_both_titles_fit_youtube(self):
        with tempfile.TemporaryDirectory() as folder:
            game = table(Path(folder))
        self.assertEqual(game.title(5, 9, short=True), "[Highlights] Series 5, Game 9: CIVVIS (Lv 4 no-cheat) vs RHAI v5.227 (Lv 6 Cheats) | No Diplo")
        self.assertLessEqual(max(len(game.title(5, 100)), len(game.title(5, 100, short=True))), 100)

    def test_each_cut_protects_its_movie_and_notes_and_can_be_built_separately(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            game = table(root, members=[2], turn=150, at="2026-12-31T00:00:00Z", victory_type="VICTORY_SCIENCE")
            args = SimpleNamespace(only=None, series=5, game=9, minutes=None)
            full, short = video.editions(game, args, root)
            self.assertEqual([full[0], short[0]], [False, True])
            short[2].with_suffix(".txt").write_text("Keep these notes")
            with self.assertRaisesRegex(SystemExit, "there already"):
                video.editions(game, args, root)
            args.only = "full"
            self.assertEqual(video.editions(game, args, root), [full])
            short[2].with_suffix(".txt").unlink()
            full[2].touch()
            args.only = "highlights"
            self.assertEqual(video.editions(game, args, root), [short])
            short[2].touch()
            with self.assertRaisesRegex(SystemExit, "there already"):
                video.editions(game, args, root)
            args.minutes = 1
            with self.assertRaisesRegex(SystemExit, "finished game"):
                video.editions(game, args, root)


class SeriesCards(unittest.TestCase):
    ledger = """### Series 4
| 1 | old | 0 | other series | CIVVIS SiegeTheDay, Science, turn 162 |
### Series 5
| 1 | a | 1 | seat list | RHAI v5.227, Korea, Science, turn 165 (no film) |
| 2 | b | 2 | seat list | CIVVIS HolyRoller, Religious, turn 132 |
| 3 | c | 3 | seat list | CIVVIS SiegeTheDay, Culture, turn 152 |
### Series 6
| 1 | d | 4 | other series | CIVVIS LeapOfFaith, Religious, turn 100 |
"""

    def cards(self, seat=2, preview=False):
        with tempfile.TemporaryDirectory() as tmp:
            game = table(Path(tmp), members=[seat], turn=152, at="2026-12-31T00:00:00Z", victory_type="VICTORY_CULTURE")
            board = video.Board(game)
            for p, (leader, civ) in enumerate(LEADERS):
                board.introduce({"kind": "seat", "local_player": p, "leader": leader, "civ": civ})
            previous = video.series_history(self.ledger, 5, 3, (1, 1))
            return video.card_data(board, 5, 3, (1, 1), previous, preview=preview)

    def test_record_is_per_series_includes_unfilmed_games_and_stops_before_the_draw(self):
        before, settings, lineup, after = self.cards()
        self.assertEqual([c["kind"] for c in (before, settings, lineup, after)], ["before", "settings", "lineup", "after"])
        self.assertNotIn("result", before)
        self.assertNotIn("result", lineup)
        self.assertEqual(before["score"], (1, 1))
        self.assertEqual(before["record"]["order"], ["RHAI", "CIVVIS"])
        self.assertEqual(before["record"]["agents"], {"holy": 1})
        self.assertEqual(after["record"]["agents"], {"holy": 1, "siege": 1})
        self.assertEqual(after["record"]["CIVVIS"], {"Religious": 1, "Culture": 1})
        self.assertEqual(after["score"], (2, 1))
        self.assertIn("Rome", after["result"])
        self.assertEqual([row["seat"] for row in lineup["roster"]], [0, 1, 2])
        self.assertEqual([row["civ"] for row in lineup["roster"]], ["Zulu", "Germany", "Rome"])
        self.assertEqual([row["side"] for row in lineup["roster"]], ["CIVVIS", "RHAI", "CIVVIS"])

    def test_a_strategy_that_sits_out_goes_by_the_name_of_its_day(self):
        """Series 5 Game 15 named CultureShock TouristTrap, its handle from before the renaming."""
        for played, holy in (({0: "MoonshotFactory", 2: "SiegeTheDay"}, "LeapOfFaith"),
                             ({0: "MoonshotMaven", 2: "SiegeTheDay"}, "HolyRoller")):
            with tempfile.TemporaryDirectory() as tmp:
                game = table(Path(tmp))
                game.agents, game.handles = {0: "moonshot", 2: "siege"}, played
                board = video.Board(game)
                for p, (leader, civ) in enumerate(LEADERS):
                    board.introduce({"kind": "seat", "local_player": p, "leader": leader, "civ": civ})
                before = video.card_data(board, 5, 3, (1, 1), video.series_history(self.ledger, 5, 3, (1, 1)), preview=True)[0]
            self.assertEqual(before["agents"], {"moonshot": played[0], "siege": "SiegeTheDay", "holy": holy})

    def test_rival_win_and_preview(self):
        after = self.cards(1)[-1]
        self.assertEqual(after["score"], (1, 2))
        self.assertEqual(after["record"]["RHAI"], {"Science": 1, "Culture": 1})
        self.assertEqual(after["record"]["agents"], {"holy": 1})
        self.assertEqual([c["kind"] for c in self.cards(preview=True)], ["before", "settings", "lineup"])

    def test_history_cannot_invent_a_breakdown_or_silently_contradict_the_score(self):
        self.assertEqual(video.series_history("", 12, 1, (0, 0)), [])
        self.assertIsNone(video.series_history("", 12, 2, (0, 1)))
        self.assertIsNone(video.series_history(self.ledger.replace("| 2 | b", "| 9 | b"), 5, 3, (1, 1)))
        with self.assertRaisesRegex(ValueError, "score"):
            video.series_history(self.ledger, 5, 3, (2, 0))

    def test_every_strategy_of_the_rotation_is_counted_under_its_name(self):
        self.assertEqual({key: names[-1] for key, names in video.STRATEGIES.items()}, AGENT_HANDLES)
        for key, name in AGENT_HANDLES.items():
            ledger = f"### Series 5\n| 1 | a | 1 | seats | CIVVIS {name}, Science, turn 150 |\n"
            self.assertEqual(video.series_history(ledger, 5, 2, (1, 0)), [("CIVVIS", key, "Science")])

    def test_card_durations_are_part_of_the_chapter_clock(self):
        opening, closing = video.card_pieces(Path("/cards"), self.cards())
        self.assertEqual([p["to"] for p in opening], [6, 8, 12])
        self.assertEqual([p["to"] for p in closing], [10])
        self.assertTrue(all("wall" not in p and not p["panels"] for p in opening + closing))
        body = [{"wall": 1000, "from": 14, "to": 74}]
        self.assertEqual(video.video_time(opening + body + closing, 1000), 26)
        self.assertEqual(video.video_time(opening + body + closing, 1057), 83)
        self.assertFalse(video.card_pieces(Path("/cards"), self.cards(preview=True))[1])


@unittest.skipUnless(shutil.which("node"), "needs Node to exercise the series map and tracker")
class MapLabels(unittest.TestCase):
    def check_map(self, check):
        script = (video.HERE / "series_board.html").read_text().split("<script>", 1)[1].split("</script>", 1)[0]
        run = subprocess.run(["node", "-"], input=script + """
const assert = require('node:assert/strict');
const g = {canvas: {width: 1280, height: 732}, measureText: text => ({width: text.length * 17})};
const civ = (id, name) => ({id, name, met: true, gone: false});
const labels = (rows, cities) => civLabels(civSites({rows, cities}), (x, y) => [x, y], g, g.canvas.height);
""" + check, text=True, capture_output=True, timeout=15)
        self.assertEqual(run.returncode, 0, run.stderr)

    def test_disabled_victory_still_allows_diplomacy(self):
        self.check_map("""
assert.equal(victoryRule({diplomatic: false}), 'Diplomatic victory off');
assert.equal(victoryRule({diplomatic: true}), 'Diplomatic victory on');
""")

    def test_notices_distinguish_the_tiles_and_omit_unknown_destinations(self):
        self.check_map("""
const move = {pid: 6, turn: 76, text: 'Scout moves 1 tile'};
const list = news({rows: [civ(6, 'France')], notices: [
  {...move, from: [61, 29], to: [61, 28]}, {...move, from: [62, 23], to: [63, 24]}
]});
assert.equal(list.split('France · Scout moves 1 tile').length, 3);
assert.ok(list.includes('62, 23 → 63, 24'));
assert.ok(list.indexOf('61, 29 → 61, 28') > list.indexOf('62, 23 → 63, 24'));
assert.equal(orderTiles({from: [4, 0], to: [-1, -1]}), '4, 0');
assert.equal(orderTiles({from: [4, 0], to: [4, 0]}), '4, 0');
assert.equal(orderTiles({from: [-1, -1], to: [4, 0]}), '');
assert.equal(orderTiles({from: [2, '<'], to: [4, 0]}), '');
assert.equal(orderTiles({}), '');
""")

    def test_change_of_goal_keeps_the_new_plan_in_the_tracker_color(self):
        self.check_map("""
assert.equal(planLabel({}), '');
assert.equal(planLabel({goal: 'Science'}), '<em>PLAYS FOR<i>Science</i></em>');
assert.equal(planLabel({previousGoal: 'Domination', goal: 'Science'}), '<em>Domination →<i>Science</i></em>');
assert.equal(GOALS.Domination, '#ff8880');
""")

    def test_tracker_keeps_separate_progress_and_reports_only_observed_numbers(self):
        self.check_map("""
const row = {...civ(0, 'Mali'), colors: ['#eeddaa'], techs: 76, launches: 4, launched: true,
  distance: 12, goal: 25, speed: 7, civics: 45, tourists: 152, needed: 274, cultureTurns: 11,
  city: 16, faiths: 28, converted: 2, religionTarget: 3, capitals: 1, score: 1169, mil: 2001, dvp: 9};
const s = {rows: [row, {...row, id: 1, name: 'Unknown', met: false}, {...row, id: 2, name: 'Gone', gone: true}],
  cityTotal: 80, techTotal: 77, civicTotal: 57, turn: 139, max: 250};
const late = tracker(s);
const full = tracker({...s, civicTotal: 61, fullTrees: true});
for (const title of ['TECHS /77 · SPACE RACE', 'CIVICS /61 · TOURISTS']) {
  assert.ok(full.includes(title), title);
  assert.ok(!late.includes(title));
}
assert.ok(!late.includes('CIVICS /57'));
for (const value of ['12/25 ly', '+7 ly/t', 'width:48%', '152/274', '~11t', '35%', '2/3', '20%', '1/3', 'MILITARY'])
  assert.ok(late.includes(value), value);
for (const value of ['Unknown', 'Gone', 'NaN', 'DIPLOMACY']) assert.ok(!late.includes(value));
assert.ok(late.includes('≈35%</small>') && late.includes('≈20%</small>'));
const stale = tracker({...s, cityTotal: 24});
assert.ok(!stale.includes('117%</small>') && !stale.includes('≈100%</small>'));
assert.ok(stale.includes('>28</small>') && stale.includes('2/3'));
const early = tracker({...s, rows: [{...row, launched: false, launches: 2, distance: 0}], diplomatic: true, cityTotal: null});
assert.equal((early.match(/class="on"/g) || []).length, 2);
assert.ok(early.includes('2/4') && early.includes('9/20') && !early.includes('0/25 ly') && !early.includes('MILITARY'));
assert.ok(!early.includes('35%</small>'));
const race = values => tracker({...s, rows: [{...row, ...values}]}).split('CULTURE')[0];
const moon = race({launched: false, launches: 2, spaceMilestone: 'Moon', distance: 0});
assert.ok(moon.includes('Moon 2/4') && moon.includes('>76</small>') && !moon.includes('ly/t'));
assert.ok(race({goal: null}).includes('12 ly') && !race({goal: null}).includes('~'));
const missing = race({distance: null, speed: null});
assert.ok(missing.includes('Expedition') && !missing.includes(' ly'));
assert.ok(!race({distance: null, launches: null, launched: false}).includes('/4'));
const end = tracker({...s, victory: 'Science', over: 'Won', rows: [{...row, won: true}]});
assert.equal(end.match(/>WON</g).length, 1);
assert.ok(!end.includes('12/25 ly') && !end.includes('~11t'));
assert.ok(news({...s, notices: [{pid: 0, turn: 12, text: 'Move <east>'}]}).includes('Mali · Move &#60;east&#62;'));
assert.ok(news({...s, notices: [{pid: 0, turn: 12, text: 'Scout'}]}).includes('RECORDED ORDERS · CAMERA HOLD'));
""")

    def test_four_leaders_per_race_and_only_a_live_flight_has_an_arrival_estimate(self):
        self.check_map("""
const rows = Array.from({length: 5}, (_, i) => ({
  ...civ(i, 'Player ' + i), colors: ['#2266aa'], score: 520 - i, mil: 2048 - i,
  launches: 4, launched: true, techs: 76, distance: 12 - i, goal: 25, speed: 7,
  civics: 48, tourists: 130 - i, needed: 190, converted: 5 - i, religionTarget: 10,
  faiths: 42 - i, capitals: 5 - i, city: 15 - i, dvp: 14 - i
}));
const s = {rows: rows.slice().reverse(), max: 250, turn: 138, techTotal: 77, civicTotal: 57, cityTotal: 80};
for (const diplomatic of [false, true]) {
  const html = tracker({...s, diplomatic});
  assert.equal((html.match(/class="r"/g) || []).length, 24);
  for (let i = 0; i < 4; ++i) assert.equal(html.split('Player ' + i).length - 1, 6);
  assert.ok(!html.includes('Player 4'));
  assert.ok(html.includes('12/25 ly') && html.includes('+7 ly/t') && html.includes('~2t'));
}
const single = (data, over = null) => tracker({...s, rows: [{...rows[0], ...data}], over});
// Game 12 turn 168. Three stopped ships previously pushed Australia off screen.
const ships = rows.map((r,i) => ({...r, distance:[6,2,1,1,0][i], speed:[0,0,0,2,1][i]}));
const ranking = (data) => tracker({...s, rows:data}).split('CULTURE')[0].match(/Player [0-9]/g);
assert.deepEqual(ranking(ships), ['Player 3','Player 4','Player 0','Player 1']);
assert.deepEqual(ranking([{...ships[0], distance:25}, ...ships.slice(1)]),
                 ['Player 0','Player 3','Player 4','Player 1']);
assert.deepEqual(ranking([...ships.slice(0,4), {...ships[4],speed:null}]),
                 ['Player 3','Player 0','Player 1','Player 2']);
assert.ok(single({distance: 0, speed: 1}).includes('~25t'));
const paused = single({distance: 2, speed: 0});
for (const word of ['2/25 ly', '0 ly/t', 'Stalled', 'width:8%']) assert.ok(paused.includes(word), word);
for (const data of [{speed: null}, {distance: 0}, {goal: null}, {distance: null}, {distance: 25},
                    {distance: 31}, {speed: 2}]) {
  assert.ok(!single({speed: 0, ...data}).includes('Stalled'));
}
assert.ok(single({distance: 2, speed: 2}).includes('~12t'));
for (const change of [{speed: 0}, {speed: null}, {goal: null}, {distance: null},
                       {distance: 25}, {distance: 31}, {launched: false, distance: 0, launches: 3}]) {
  assert.ok(!single(change).includes('~'));
}
assert.ok(!single({}, 'Won').includes('~'));
""")

    def test_winner_keeps_the_finishing_figures_only_if_the_board_already_shows_them(self):
        self.check_map("""
const win = (victory, data) => {
  const row = {...civ(7, 'Mali'), colors: ['#eeddaa'], won: true, ...data};
  const other = {...civ(1, 'Gaul'), colors: ['#229966'], techs: 77, science: 1110, score: 800};
  const result = tracker({victory, rows: [other, row], over: 'Won', cityTotal: 80,
    turn: 141, max: 250, techTotal: 77, civicTotal: 57, diplomatic: true});
  assert.equal(result.match(/>WON</g).length, 1);
  for (const absent of ['NaN', 'Infinity', 'undefined', '~11t']) assert.ok(!result.includes(absent));
  return result;
};
const last = win('Science', {techs: 76, launched: true, distance: 31, goal: 25, speed: 15});
for (const value of ['31/25 ly', '+15 ly/t', '>76</small>', 'width:100%']) assert.ok(last.includes(value), value);
assert.ok(last.indexOf('Mali') < last.indexOf('Gaul'));
assert.ok(win('Culture', {tourists: 151, needed: 151, cultureTurns: 11}).includes('151/151'));
assert.ok(win('Religious', {faiths: 56, converted: 2, religionTarget: 2}).includes('2/2'));
const partial = win('Religious', {faiths: 88, converted: 2, religionTarget: 2});
assert.ok(partial.includes('>88</small>') && !partial.includes('110%</small>'));
assert.ok(win('Domination', {capitals: 2, city: 24}).includes('2/2'));
assert.ok(win('Diplomatic', {dvp: 21}).includes('21/20'));
assert.ok(win('Score', {score: 1156}).includes('1156'));
assert.ok(!win('Science', {launched: true, distance: 8, goal: 0, speed: 2}).includes('8/0'));
assert.ok(!win('Culture', {tourists: 145, needed: 146}).includes('145/146'));
assert.ok(!win('Religious', {faiths: 56, converted: 1, religionTarget: 2}).includes('>1/2<'));
assert.ok(win('Religious', {faiths: 99, converted: 8, religionTarget: 10}).includes('99 cities</small><strong>WON'));
assert.ok(win('Science', {techs: 69, distance: 8, goal: 25}).includes('69 techs</small><strong>WON'));
assert.ok(win('Culture', {civics: 42, tourists: 68, needed: 105}).includes('42 civics</small><strong>WON'));
assert.ok(win('Domination', {city: 22, capitals: 1}).includes('22 cities</small><strong>WON'));
assert.ok(!win('Domination', {capitals: 1, city: 24}).includes('>1/2<'));
assert.ok(!win('Diplomatic', {dvp: 19}).includes('19/20'));
assert.ok(!win('Score', {score: 799}).includes('799'));
assert.ok(win('Science', {}).includes('Mali</em><strong>WON</strong>'));
""")

    def test_turn_box_names_the_match_before_play_through_the_result(self):
        self.check_map("""
const fields = {};
const document = {getElementById: id => fields[id] ??= {style: {}}};
for (const [series, game] of [[1, 17], [5, 9], [5, 10], [12, 103]]) {
  for (const over of [false, true]) {
    drawTurn({series, title: `Game ${game}`, turn: over ? 137 : 1, max: 250,
              score: [3, over ? 6 : 5], era: 'Modern Era', over});
    assert.equal(fields.name.textContent, `Series ${series} Game ${game}`);
    assert.equal(fields.era.textContent, 'Modern Era');
    assert.equal(fields.turn.innerHTML, over ? 'TURN <b>137</b>FINAL' : 'TURN <b>1</b>/ 250');
    assert.equal(fields.tally.innerHTML, `CIVVIS 3<u>–</u><b>${over ? 6 : 5} RHAI</b>`);
  }
}
""")

    def test_the_comparison_never_mixes_total_units_with_land_and_naval_counts(self):
        self.check_map("""
const rows = [{...civ(1, 'Japan'), units: null}, {...civ(0, 'Mali'), units: 40, prod: 701}];
for (const r of rows) r.colors = ['#224466', '#ffffff'];
const s = {rows, turn: 60};
const sample = {0: [600, 12], 1: [350, 19]};
const current = standings(s);
assert(current.includes('UNITS') && !current.includes('L+S'));
assert.equal(standings({...s, field: {0: [600, 12]}}), current);
const complete = standings({...s, field: sample});
for (const text of ['T59', 'L+S', '600', '350', '>19<', '>12<']) assert(complete.includes(text), text);
assert(!complete.includes('701') && !complete.includes('>40<') && !complete.includes('UNITS</span><span>MIL'));
assert.equal(standings(s), current);
""")

    def test_only_surviving_civilizations_can_lead_a_column(self):
        self.check_map("""
const rows = [{...civ(0, 'Mali'), techs: 40, mil: 150}, {...civ(1, 'Japan'), gone: true, techs: 41, mil: 150}];
for (const r of rows) r.colors = ['#224466', '#ffffff'];
const [active, gone] = standings({turn: 167, rows}).split('row p gone');
assert(active.includes('class="best">40<') && active.includes('class="best">150<'));
assert(gone.includes('eliminated') && !gone.includes('class="best"'));
""")

    def test_civs_follow_known_homes_and_exit_on_defeat(self):
        self.check_map("""
const a = civ(0, 'Zulu'), b = civ(1, 'Germany');
const town = {o: 0, x: 110, y: 120}, capital = {o: 0, cap: true, x: 260, y: 320};
const sites = cities => labels([a, b], cities).map(l => [l.row.name, l.x, l.y]).sort();
assert.deepEqual(sites([town, capital]), [['Zulu', 260, 320]]);
capital.o = 1;
assert.deepEqual(sites([town, capital]), [['Germany', 260, 320], ['Zulu', 110, 120]]);
plots.set('260,320', {o: 0, x: 260, y: 320});  // old border under the captured city
assert.deepEqual(sites([capital]), [['Germany', 260, 320]]);
plots.set('40,100', {o: 0, x: 40, y: 100});
assert.deepEqual(sites([capital]), [['Germany', 260, 320], ['Zulu', 40, 100]]);
a.gone = true; b.met = false;
assert.deepEqual(sites([town, capital]), []);
""")

    def test_unlocated_names_move_from_the_map_key_to_a_real_pin(self):
        self.check_map("""
const japan = civ(5, 'Japan'), brazil = {...civ(2, 'Brazil'), met: false}, peru = civ(8, 'Inca');
const rows = [japan, brazil, peru, {...civ(1, 'Zulu'), gone: true}, civ(6, '?')];
const cities = [{x: 340, y: 200, o: peru.id, cap: true}];
const key = () => mapKey(civSites({rows, cities}), g);
const names = () => key().items.map(i => i.row.name);
assert.deepEqual(names(), ['Brazil', 'Japan']);
assert.deepEqual(labels(rows, cities).map(l => l.row.name), ['Inca']);
const early = key();
rows.reverse();
assert.deepEqual(key(), early);
plots.set('77,135', {x: 77, y: 135, o: japan.id});
assert.deepEqual(names(), ['Brazil']);
assert.deepEqual(labels(rows, cities).map(l => l.row.name).sort(), ['Inca', 'Japan']);
brazil.gone = true;
assert.equal(key().height, 0);
assert.deepEqual(names(), []);
""")

    def test_the_map_key_keeps_long_names_clear_of_pins_and_captions(self):
        self.check_map("""
const rows = ['Gran Colombia', 'Ottoman Empire', 'Netherlands', 'Macedonia',
              'Phoenicia', 'Kongo', 'Scythia', 'Byzantium', 'Mongolia', 'China A'].map((name, id) => civ(id, name));
const cities = [{x: 1110, y: 540, o: 9}];
const sites = civSites({rows, cities}), key = mapKey(sites, g);
assert.equal(key.items.length, rows.length - 1);
assert(key.items.at(-1).y > key.items[0].y);
for (const {row, x, y} of key.items) {
  assert(x >= 0 && x + g.measureText(row.name).width < g.canvas.width);
  assert(y > 0 && y < key.height);
}
const h = g.canvas.height - key.height;
const [pin] = civLabels(sites, (x, y) => [x, y], g, h);
assert(pin.box[1] + pin.box[3] < h);
""")

    def test_a_map_connector_can_be_traced_to_its_own_civ(self):
        self.check_map("""
// Series 5 Game 11, turn 43. Brazil's nearest free box put France across the line to Brazil.
const homes = [
  ['America', 705, 261, 151], ['Canada', 603, 85, 140], ['Scythia', 718, 474, 135],
  ['Poland', 929, 344, 131], ['Khmer', 616, 250, 127], ['France', 589, 438, 126],
  ['Persia', 344, 391, 117], ['Brazil', 500, 356, 111]
];
g.measureText = name => ({width: homes.find(([c]) => c === name)[3] - 26});
const pins = labels(homes.map(([name], i) => civ(i, name)), homes.map(([, x, y], o) => ({x, y, o})));
assert.equal(pins.length, homes.length);
for (const pin of pins) {
  const {x, y, box: [l, t, w, h]} = pin;
  const X = Math.min(l + w - 10, Math.max(l + 10, x)), Y = t > y ? t : t + h;
  for (let i = 0; i <= 32; ++i) {
    const dot = [x + (X - x) * i / 32, y + (Y - y) * i / 32, 0, 0];
    for (const q of pins) if (q !== pin)
      assert(!overlaps(dot, q.box, 7), pin.row.name + ' passes behind ' + q.row.name);
  }
}
""")

    def test_labels_fit_the_edges_and_stay_put_as_ranks_change(self):
        self.check_map("""
const rows = ['Gran Colombia', 'Inca', 'Ottomans', 'Ottomans', 'Māori', 'Japan'].map((name, i) => civ(i, name));
const cities = [[25, 20], [110, 80], [600, 370], [650, 382], [1210, 670], [1250, 710]]
  .map(([x, y], o) => ({x, y, o, cap: true}));
const pins = labels(rows, cities);
assert.equal(pins.length, rows.length);
assert.deepEqual(labels(rows.reverse(), cities), pins);
for (const pin of pins) {
  const [x, y, w, h] = pin.box;
  assert(x >= 0 && y >= 0 && x + w <= g.canvas.width && y + h <= g.canvas.height);
  assert(!pins.some(p => p !== pin && overlaps(p.box, pin.box)));
  assert(!pins.some(p => overlaps([p.x, p.y, 0, 0], pin.box)));
}
assert.equal(labelInk('#ffce00'), '#000');
assert.equal(labelInk('#012a6c'), '#fff');
""")


if __name__ == "__main__":
    unittest.main()
