#!/usr/bin/env python3
"""Which rivals attack us (`rival_attacks.py`), on readings made by hand and
on a ledger of a few runs.

    python3 beta/rival_attacks_test.py
"""

from __future__ import annotations

import contextlib
import io
import json
import pathlib
import tempfile
import unittest
from unittest import mock

import civs_page
import rival_attacks


def reading(rivals: list[list], through: int = 200, **leaders: str) -> dict:
    """A run's `rival_turns`: `[turn, player, state, ours, theirs, tiles,
    attacked, declared]` each, and the leader of player 1 as `p1="GORGO"`."""
    return {"from": 1, "through": through, "leaders": {who[1:]: leader for who, leader in leaders.items()}, "rivals": rivals}


def unnamed(rows: list[list]) -> list[list]:
    """Rows without the leader, for the tests that are not about it."""
    return [row[:6] for row in rows]


def lots(told: dict, name: str) -> dict:
    return {key: lot and lot[:2] for key, lot in told["rows"][name]}


class OneGame(unittest.TestCase):
    def test_a_row_says_whether_the_rival_attacked_in_its_span(self):
        rows = rival_attacks.merged([reading([
            [20, 1, "declared_friend", 80, 200, 5, 0, 0],
            [20, 2, "unfriendly", 80, 200, None, 31, 0],
            # At war already; we declared before it attacked, and after; and we
            # declared on one that never did.
            [40, 1, "war", 90, 210, 5, 44, 0], [40, 2, "neutral", 90, 210, 6, 50, 48], [40, 3, "neutral", 90, 210, 6, 48, 50], [40, 4, "neutral", 90, 210, 6, 0, 50],
            [40, 5, "a_new_state", None, 210.6, 6, 0, 0],
            # The record ends at turn 70: only an attack is told of this span.
            [60, 1, "friendly", 90, 210, 5, 0, 0], [60, 2, "denounced", 90, 210, 5, 66, 0]], through=70)])
        state = rival_attacks.STATES.index
        self.assertEqual(unnamed(rows), [
            [20, state("declared_friend"), 80, 200, 5, 0], [20, state("unfriendly"), 80, 200, -1, 1],
            [40, state("war"), 90, 210, 5, -1], [40, state("neutral"), 90, 210, 6, -1], [40, state("neutral"), 90, 210, 6, 1], [40, state("neutral"), 90, 210, 6, -1],
            [40, -1, 0, 211, 6, 0], [60, state("friendly"), 90, 210, 5, -1], [60, state("denounced"), 90, 210, 5, 1]])

    def test_a_game_carried_on_is_one_game(self):
        """The first run says how a rival stood; the attack may be in the
        next, which plays the same turns over, and so may the span's end."""
        first = reading([[60, 1, "unfriendly", 80, 200, 5, 0, 0], [60, 2, "neutral", 80, 200, 5, 0, 0]], through=65)
        later = reading([[60, 1, "denounced", 70, 200, 5, 72, 0], [60, 2, "neutral", 80, 200, 5, 0, 0], [80, 1, "war", 80, 200, 5, 81, 0]], through=100)
        state = rival_attacks.STATES.index
        self.assertEqual(unnamed(rival_attacks.merged([first, later])), [
            [60, state("unfriendly"), 80, 200, 5, 1], [60, state("neutral"), 80, 200, 5, 0], [80, state("war"), 80, 200, 5, -1]])
        self.assertEqual(rival_attacks.merged([None, {}]), [])

    def test_a_row_ends_with_its_leader_whichever_run_said_who_it_was(self):
        first, later = reading([[20, 1, "neutral", 1, 2, 3, 0, 0], [20, 2, "neutral", 1, 2, 3, 0, 0]], p1="GORGO"), reading([[40, 2, "neutral", 1, 2, 3, 0, 0], [40, 3, "neutral", 1, 2, 3, 0, 0]], p2="KUPE")
        del first["leaders"]["1"]
        self.assertEqual([row[6] for row in rival_attacks.merged([first, later])], [None, "KUPE", "KUPE", None])
        # A run of the few hours before the reader said who they were.
        del first["leaders"]
        self.assertEqual([row[6] for row in rival_attacks.merged([first])], [None, None])


class TheShare(unittest.TestCase):
    def test_a_share_of_games_that_say_one_thing_each_is_wilsons(self):
        count, hits, rate, low, high = rival_attacks.share([(game, int(game < 20)) for game in range(100)])
        self.assertEqual((count, hits, rate), (100, 20, 20.0))
        self.assertAlmostEqual(low, 13.34, delta=0.02)
        self.assertAlmostEqual(high, 28.88, delta=0.02)

    def test_readings_of_one_game_that_go_together_tell_less(self):
        """Ten games of ten readings, two of them all hits, are ten games."""
        apart = rival_attacks.share([(game, int(game < 20)) for game in range(100)])
        together = rival_attacks.share([(game, int(game < 2)) for game in range(10) for _ in range(10)])
        self.assertEqual(together[:3], apart[:3])
        self.assertGreater(together[4] - together[3], 2.5 * (apart[4] - apart[3]))
        # And ones that lean apart tell no more than as many games would.
        even = rival_attacks.share([(game, half) for game in range(50) for half in (0, 1)])
        self.assertAlmostEqual(even[4] - even[3], 19.23, delta=0.1)

    def test_none_that_hit_still_has_a_range_and_too_few_are_not_told(self):
        self.assertEqual(rival_attacks.share([(game, 0) for game in range(100)])[2:], [0.0, 0.0, 3.7])
        self.assertIsNone(rival_attacks.share([(game, 1) for game in range(rival_attacks.FEWEST - 1)]))


class TheLots(unittest.TestCase):
    def games(self):
        state = rival_attacks.STATES.index
        row = lambda stands, ours, tiles, attacked, turn=40: [turn, state(stands), ours, 200, tiles, attacked]
        game = [row("declared_friend", 50, 5, 0), row("allied", 50, 20, 0, 60), row("unfriendly", 50, 5, 1), row("unfriendly", 49, 9, 0), row("neutral", 100, 10, 0),
                row("denounced", 400, 6, 1), row("unfriendly", 200, -1, 0), row("unfriendly", 200, 15, 0),
                # At war: a neighbour that is no friend, and nothing more.
                row("war", 200, 5, -1), row("war", 200, 12, -1), [40, -1, 200, 200, 5, 1]]
        return [{"day": f"2026-12-{day:02}", "won": day <= 6, "rows": game} for day in range(1, 31)] + [{"day": "2026-11-01", "won": True, "rows": [row("war", 1, 5, -1)]}]

    def test_each_reading_is_in_the_lots_it_belongs_to(self):
        told = rival_attacks.attacks(self.games())
        # A game that is at war with all it knows says nothing of attacks.
        self.assertEqual([told[key] for key in ("games", "from", "to", "neighbour")], [30, "2026-12-01", "2026-12-30", 9])
        self.assertEqual(lots(told, "stance"), {"friend": [60, 0], "warm": [30, 0], "cold": [120, 30], "denounced": [30, 30]})
        self.assertEqual(lots(told, "tiles"), {5: [30, 30], 9: [60, 30], 14: [30, 0], "more": [30, 0], "unseen": [30, 0]})
        # A share on the line is in the lot that begins there.
        self.assertEqual(lots(told, "army"), {0: [30, 0], 0.25: [30, 30], 0.5: None, 1: None, 2: [30, 30]})
        self.assertEqual(lots(told, "friends"), {40: [150, 30]})

    def test_the_games_won_are_told_by_the_friends_we_had(self):
        state = rival_attacks.STATES.index
        # At turn 100 a game has as many friends as its place says, up to
        # three, beside a rival at war with us; every second one was won.
        games = [{"day": "2026-12-01", "won": place % 2 == 0, "rows": [[100, state("war"), 1, 1, 5, -1], [100, state("unfriendly"), 1, 1, 5, 0], [80, state("allied"), 1, 1, 5, 0],
                                                                     *[[100, state(("allied", "declared_friend")[n % 2]), 1, 1, 5, 0] for n in range(place // 40)]]} for place in range(160)]
        told = rival_attacks.attacks(games)
        self.assertEqual(lots(told, "won100"), {0: [40, 20], 1: [40, 20], 2: [80, 40]})
        # Nobody was met at turn 60 in the record: no game is a friendless one.
        self.assertEqual(lots(told, "won60"), {0: None, 1: None, 2: None})
        # A game at war with everyone it knows counts here, though no attack
        # can be told of it.
        war = [{"day": "2026-12-02", "won": False, "rows": [[60, state("war"), 1, 1, 5, -1]]} for _ in range(30)]
        self.assertEqual(lots(rival_attacks.attacks(games + war), "won60")[0], [30, 0])
        self.assertEqual(rival_attacks.attacks(games + war)["games"], 160)

    def test_too_few_friends_or_unfriendly_rivals_are_no_chart(self):
        self.assertIsNone(rival_attacks.attacks(self.games()[:4]))
        self.assertIsNone(rival_attacks.attacks([]))


class TheLeaders(unittest.TestCase):
    ROSTER = {"LEADER_LAURIER": {"label": "Wilfrid Laurier", "civilization": "CIVILIZATION_CANADA", "civilization_name": "Canada"},
              "LEADER_TRAJAN": {"label": "Trajan", "civilization": "CIVILIZATION_ROME", "civilization_name": "Rome"},
              "LEADER_JULIUS_CAESAR": {"label": "Julius Caesar", "civilization": "CIVILIZATION_ROME", "civilization_name": "Rome"},
              "LEADER_HARALD_ALT": {"label": "Harald Hardrada (Varangian)", "civilization": "CIVILIZATION_NORWAY", "civilization_name": "Norway"},
              "LEADER_HARDRADA": {"label": "Harald Hardrada (Konge)", "civilization": "CIVILIZATION_NORWAY", "civilization_name": "Norway"}}

    def test_a_leader_goes_by_its_civ_where_that_says_who_it_is(self):
        said = lambda leader: rival_attacks.named(leader, self.ROSTER)  # noqa: E731
        self.assertEqual(said("LEADER_LAURIER"), ("Canada", "Canada, Wilfrid Laurier"))
        self.assertEqual(said("LEADER_TRAJAN"), ("Rome (Trajan)", "Rome, Trajan"))
        self.assertEqual(said("LEADER_HARDRADA"), ("Norway (Harald Hardrada)", "Norway, Harald Hardrada (Konge)"))
        self.assertEqual(said("LEADER_THE_NEW_ONE"), ("The New One", "The New One"))

    def test_a_game_counts_once_for_a_leader(self):
        state = rival_attacks.STATES.index
        row = lambda turn, stands, attacked, leader: [turn, state(stands), 1, 1, 5, attacked, leader]  # noqa: E731
        games = [{"day": "2026-12-01", "won": False, "rows": [
            # Canada: a friend in the first ten, never an attacker.
            row(20, "neutral", 0, "LEADER_LAURIER"), row(40, "declared_friend" if place < 10 else "neutral", 0, "LEADER_LAURIER"),
            # Rome: attacks twice in every second game, and at war after it.
            row(20, "unfriendly", place % 2, "LEADER_TRAJAN"), row(40, "war", -1, "LEADER_TRAJAN"), row(60, "unfriendly", place % 2, "LEADER_TRAJAN"),
            # Norway: at war whenever it is read, so nothing is told of it.
            row(20, "war", -1, "LEADER_HARDRADA"), row(20, "neutral", 1, None)]} for place in range(60)]
        # Too few games for this one, which the average still counts.
        games += [{"day": "2026-12-02", "won": True, "rows": [row(20, "allied", 0, "LEADER_JULIUS_CAESAR")]} for _ in range(40)]
        told = rival_attacks.leaders(games, self.ROSTER)
        self.assertEqual((told["fewest"], told["met"], told["all"]), (50, 3, [18.75, 31.25]))
        self.assertEqual([[row[0], row[2], row[3][0], row[4][0], row[5]] for row in told["rows"]], [["Rome (Trajan)", 60, 50.0, 0.0, [1, 1]], ["Canada", 60, 0.0, 16.67, [1, 0]]])
        self.assertAlmostEqual(told["rows"][1][3][2], 6.02, delta=0.02)
        # Too few games of every leader is said; games that name none are not.
        self.assertEqual(rival_attacks.leaders(games[:49], self.ROSTER)["rows"], [])
        self.assertIsNone(rival_attacks.leaders([{**game, "rows": [[*row[:6], None] for row in game["rows"]]} for game in games], self.ROSTER))

    def test_a_win_is_the_winner_s_and_a_game_each_rival_s(self):
        seats = ["LEADER_LAURIER", "LEADER_TRAJAN"]
        game = lambda winner, ended=1, won=False, seats=seats: {"won": won, "seats": seats, "ended": ended, "winner": winner}  # noqa: E731
        games = [game("LEADER_LAURIER")] * 24 + [game("LEADER_LAURIER", 6)] * 6 + [game("LEADER_TRAJAN", 2)] * 3 + [game(None, 3, won=True)] * 27
        # Not counted: no victory ended it, a rival won that nobody named, and
        # nobody said who sat there.
        games += [game(None, 0)] * 9 + [game(None)] * 9 + [game(None, 1, True, [])] * 9
        # Too few games to be told, which the average still counts.
        games += [game("LEADER_HARDRADA", 5, seats=["LEADER_HARDRADA"])] * 30
        told = rival_attacks.winners(games, self.ROSTER, 6)
        self.assertEqual((told["games"], told["met"], told["all"], told["fewest"]), (90, 3, 42.0, 50))
        self.assertEqual(told["kinds"], [24, 3, 0, 0, 30, 6])
        self.assertEqual([[row[0], row[2], row[3][0], row[4], row[5]] for row in told["rows"]], [
            ["Canada", 60, 50.0, [24, 0, 0, 0, 0, 6], 0], ["Rome (Trajan)", 60, 5.0, [0, 3, 0, 0, 0, 0], 1]])
        self.assertAlmostEqual(told["rows"][1][3][2], 13.7, delta=0.1)
        self.assertEqual(rival_attacks.winners(games[:40], self.ROSTER, 6)["rows"], [])
        self.assertIsNone(rival_attacks.winners([game(None, 1, True, [])], self.ROSTER, 6))
        # Ours alone: nobody else has a win to show.
        self.assertEqual(rival_attacks.winners([game(None, 3, won=True)] * 60, self.ROSTER, 6)["kinds"], [0] * 6)

    def test_who_sat_there_is_what_any_run_says(self):
        self.assertEqual(rival_attacks.seated([reading([], p1="GORGO"), None, {}, reading([], p1="KUPE", p4="KUPE")]), {"1": "GORGO", "4": "KUPE"})

    def test_every_leader_of_the_snapshot_has_a_name(self):
        source = pathlib.Path(__file__).resolve().parent.parent
        names = json.loads((source / civs_page.RIVAL_TURNS).read_text(encoding="utf-8"))["leaders"]
        roster = json.loads((source / civs_page.LEADER_NAMES).read_text(encoding="utf-8"))["leaders"]
        self.assertGreater(len(names), 50)
        self.assertEqual([name for name in names if name not in roster], [])
        short = [rival_attacks.named(name, roster)[1] for name in roster]
        self.assertEqual(len(set(short)), len(short))


class TheLedger(unittest.TestCase):
    def test_a_game_is_read_off_its_summaries_or_the_snapshot(self):
        games = [("both", ("a", "a-cont1"), True, "2026-12-20", 8), ("half", ("b", "b-cont1"), True, "2026-12-19", 8), ("old", ("c",), False, "2026-12-01", 8),
                 ("nowhere", ("d",), False, "2026-12-02", 8), ("easy", ("e",), False, "2026-12-02", 7)]
        rows = [{"tag": "a-cont1", "game": "both", "outcome": "win", "victory": "VICTORY_CULTURE"}, {"tag": "c", "game": "old", "outcome": "rival_victory", "victory": "VICTORY_SCORE"}]
        beaten = {"kind": "victory", "won": False, "team": 2}
        said = {"a": reading([[20, 1, "neutral", 1, 2, 3, 0, 0]], p1="KUPE"), "a-cont1": reading([[80, 1, "neutral", 1, 2, 3, 0, 0]]), "b": reading([[20, 1, "neutral", 1, 2, 3, 0, 0]]), "e": reading([])}
        state = rival_attacks.STATES.index
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            (root / civs_page.RIVAL_TURNS).parent.mkdir(parents=True)
            (root / civs_page.RIVAL_TURNS).write_text(json.dumps({"leaders": ["GORGO"], "games": [["half", [[40, 4, 1, 2, 3, 1, 0]]], ["old", [[60, 4, 1, 2, 3, 1, -1]], [-1, -1, 0]]]}), encoding="utf-8")
            with mock.patch.object(civs_page, "finished_games", return_value=games), \
                    mock.patch.object(civs_page.research_page, "summaries", side_effect=lambda source, tags, ask: {tag: ask({"rival_turns": said.get(tag), "outcome": beaten}) for tag in tags if tag != "d"}):
                read = civs_page.rival_games(root, rows)
                with contextlib.redirect_stderr(io.StringIO()) as told:
                    bare = civs_page.rival_games(root / "none", rows)
        self.assertEqual(read, [
            {"day": "2026-12-20", "won": True, "rows": [[20, state("neutral"), 1, 2, 3, 0, "KUPE"], [80, state("neutral"), 1, 2, 3, 0, "KUPE"]], "seats": ["KUPE"], "ended": 2, "winner": None},
            # Its second run's summary does not say: the snapshot is whole.
            {"day": "2026-12-19", "won": True, "rows": [[40, 4, 1, 2, 3, 1, "GORGO"]], "seats": [], "ended": 0, "winner": None},
            # Lost on Score to the player of the winning team.
            {"day": "2026-12-01", "won": False, "rows": [[60, 4, 1, 2, 3, 1, None]], "seats": ["GORGO"], "ended": 6, "winner": "GORGO"}])
        self.assertEqual([game["day"] for game in bare], ["2026-12-20"])
        self.assertIn("civs_page: no snapshot of rivals' attacks", told.getvalue())

    def test_the_snapshot_adds_the_games_no_summary_tells(self):
        games = [("held", ("h",), True, "2026-12-01", 8), ("new", ("n", "n-cont1"), True, "2026-12-02", 8), ("lost", ("l",), True, "2026-12-03", 8), ("told", ("t",), True, "2026-12-04", 8), ("nameless", ("m",), True, "2026-12-05", 8)]
        bare = reading([[20, 1, "neutral", 1, 2, 3, 0, 0]])
        del bare["leaders"]
        logs = {"m": reading([[20, 1, "neutral", 1, 2, 3, 0, 0]], p1="AMBIORIX"), "n": reading([[20, 1, "neutral", 1, 2, 3, 0, 0]], p1="KUPE"), "n-cont1": reading([[20, 1, "neutral", 1, 2, 3, 29, 0]], p3="PERICLES")}

        class Here:
            """Reads in this process, where the mocks are."""
            def __init__(self, *_): pass
            def __enter__(self): return self
            def __exit__(self, *_): return False
            map = staticmethod(map)

        with mock.patch.object(civs_page, "finished_games", return_value=games), mock.patch.object(civs_page.ranks, "results", return_value=[]), \
                mock.patch.object(civs_page.research_page, "summaries", side_effect=lambda source, tags, ask: {tag: ask({"rival_turns": reading([]) if tag == "t" else bare if tag == "m" else None}) for tag in tags}), \
                mock.patch("concurrent.futures.ProcessPoolExecutor", Here):
            asked = []
            data = civs_page.rival_snapshot(pathlib.Path("."), {"leaders": ["GORGO"], "games": [["held", [[20, 4, 1, 2, 3, 0, 0]], [-1, 0]]]}, lambda source, tag: asked.append(tag) or logs.get(tag))
        self.assertEqual(asked, ["l", "m", "n", "n-cont1"])
        neutral = rival_attacks.STATES.index("neutral")
        self.assertEqual(data["leaders"], ["AMBIORIX", "GORGO", "KUPE", "PERICLES"])
        self.assertEqual(data["games"], [["held", [[20, 4, 1, 2, 3, 0, 1]], [-1, 1]], ["nameless", [[20, neutral, 1, 2, 3, 0, 0]], [-1, 0]], ["new", [[20, neutral, 1, 2, 3, 1, 2]], [-1, 2, -1, 3]]])
        # What it holds is what a page then reads.
        self.assertEqual(civs_page.rival_rows(data)["held"], [[20, 4, 1, 2, 3, 0, "GORGO"]])
        self.assertEqual(civs_page.rival_seats(data), {"held": {"1": "GORGO"}, "nameless": {"1": "AMBIORIX"}, "new": {"1": "KUPE", "3": "PERICLES"}})
        self.assertEqual(json.loads(civs_page.written_marks(data)), data)

    def test_the_publish_keeps_what_the_ladder_writes(self):
        ladder = civs_page.research_page.ladder()
        self.assertIn("rival_turns", dict(ladder.SUMMARY_MARKS))
        self.assertIn("rival_turns", civs_page.research_page._SUMMARY_KEEP_KEYS)
        # The two agree on what no war can be declared between.
        self.assertEqual({"DIPLO_STATE_" + state.upper() for state in rival_attacks.FRIENDS}, ladder.RAID_FRIEND_STATES)
        self.assertEqual(ladder.RIVAL_TURNS_SPAN, 20)


if __name__ == "__main__":
    unittest.main()
