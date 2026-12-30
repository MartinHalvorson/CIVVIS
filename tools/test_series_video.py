"""The parts of tools/recording/series_video.py that decide what a series video shows."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "recording"))
import series_video as video  # noqa: E402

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


class Cut(unittest.TestCase):
    def test_a_long_wait_is_cut_down_and_a_short_one_stays(self):
        self.assertEqual(video.lively([0, 3, 6, 100, 104], keep=4), [(0, 8), (98, 104)])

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

    def test_a_span_over_two_films_is_two_pieces_and_what_was_not_filmed_is_left_out(self):
        films = [(0.0, 50.0, Path("01.mp4")), (60.0, 100.0, Path("02.mp4"))]
        made = video.pieces([(40.0, 70.0)], films, [{"wall": 0.0, "picture": "a"}])
        self.assertEqual([(p["film"], p["from"], p["to"]) for p in made], [("01.mp4", 40.0, 50.0), ("02.mp4", 0.0, 10.0)])

    def test_a_moment_that_was_cut_is_where_the_video_goes_on(self):
        made = [{"wall": 0.0, "from": 5.0, "to": 15.0}, {"wall": 100.0, "from": 105.0, "to": 125.0}]
        self.assertEqual([video.video_time(made, at) for at in (4.0, 50.0, 101.0)], [4.0, 10.0, 11.0])


class Names(unittest.TestCase):
    def test_the_title_is_the_operators(self):
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(table(Path(folder)).title(5, 7),
                             "[Series 5, Game 7] CIVVIS (Lv 4 Prince no-cheat) vs RHAI v5.227 (Lv 6 Emperor Cheats) | No Diplo")

    def test_each_player_has_its_level_and_maker(self):
        with tempfile.TemporaryDirectory() as folder:
            players = table(Path(folder)).players
        self.assertTrue(players[0].startswith("Lv 4 (Prince) CIVVIS LeapOfFaith 2026"), players[0])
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

    def test_war_and_peace(self):
        self.board.take(0, state(10, [], [rival(1)]))
        self.board.take(0, state(11, [], [rival(1, at_war=True)]))
        self.board.take(0, state(25, [], [rival(1)]))
        self.assertEqual(self.said(), ["War: Zulu and Germany", "Peace: Zulu and Germany"])

    def test_a_player_no_seat_has_met_has_a_name_and_no_numbers(self):
        self.board.take(0, state(1, [], score=5))
        unmet = next(row for row in self.board.shot()["rows"] if row["id"] == 1)
        self.assertEqual((unmet["name"], unmet["met"], unmet["score"], unmet["capitals"]), ("Germany", False, None, None))

    def test_a_religion_belongs_to_its_founder(self):
        self.board.take(0, state(40, [], [rival(1, religion="RELIGION_BUDDHISM")], religions=[{"founder": 0, "type": "RELIGION_BUDDHISM"}]))
        self.assertEqual(self.said(), ["Zulu founds Buddhism"])
        self.assertIsNone(self.board.row(1)["faiths"])


if __name__ == "__main__":
    unittest.main()
