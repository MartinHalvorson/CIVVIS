#!/usr/bin/env python3
"""The people's record: a hotseat game's line, and how it reaches the ledger
branch.

    python3 tools/test_people_elo.py
"""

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

sys.path.insert(0, str(Path(__file__).resolve().parent))
import people_elo  # noqa: E402


def summary(**more) -> dict:
    """A duel's summary as `civ6_hotseat.table_record` writes it."""
    base = {
        "tag": "duel-dev-1", "utc": "2026-11-27T09:00:00Z", "started": "2026-11-27T06:30:00Z",
        "person": "dev", "person_seat": 0, "leader": "LEADER_GILGAMESH", "revision": "945f056d",
        "players": 2, "map": "Pangaea.lua", "map_size": "MAPSIZE_DUEL", "speed": "GAMESPEED_ONLINE",
        "difficulty": "DIFFICULTY_PRINCE", "civvis_seats": [1], "seat_agents": {"1": "holy"},
        "victories_off": [], "turn": 143,
        "result": {"kind": "victory", "team": 1, "victory": 4, "victory_type": "VICTORY_RELIGIOUS",
                   "turn": 143, "ours": True, "winner_seat": 1},
    }
    base.update(more)
    return base


class Branch:
    """GitHub's contents API for one file, as `people_elo.gh_api` is called."""

    def __init__(self, text: str | None = None, lose_races: int = 0, big: bool = False):
        self.text, self.commits, self.lose_races, self.big = text, [], lose_races, big
        self.calls: list[tuple] = []

    def sha(self) -> str:
        return f"sha-{len(self.commits)}"

    def __call__(self, repo, *args, body=None):
        self.calls.append(args)
        if "PUT" in args:
            sent = json.loads(body)
            if self.lose_races:
                # Another writer got there first: the file is no longer the one read.
                self.lose_races -= 1
                self.commits.append("someone else")
                return 1, b"", "gh: people.jsonl does not match (HTTP 409)"
            if sent.get("sha") != (self.sha() if self.text is not None else None):
                return 1, b"", "gh: sha does not match (HTTP 409)"
            self.text = base64.b64decode(sent["content"]).decode()
            self.commits.append(sent["message"])
            assert sent["branch"] == "ledger"
            return 0, b"{}", ""
        if self.text is None:
            return 1, b"", "gh: Not Found (HTTP 404)"
        if "Accept: application/vnd.github.raw+json" in args:
            return 0, self.text.encode(), ""
        content = "" if self.big else base64.b64encode(self.text.encode()).decode()
        return 0, json.dumps({"sha": self.sha(), "size": len(self.text), "content": content}).encode(), ""


class Row(unittest.TestCase):
    def test_a_game_the_agent_won_is_that_agents(self):
        row = people_elo.game_row(summary())
        self.assertEqual(row, {
            "tag": "duel-dev-1", "at": "2026-11-27T06:30:00Z", "ended": "2026-11-27T09:00:00Z",
            "person": "dev", "leader": "LEADER_GILGAMESH", "agents": ["holy"], "winner": "holy",
            "victory": "VICTORY_RELIGIOUS", "turn": 143, "players": 2, "map": "Pangaea.lua",
            "map_size": "MAPSIZE_DUEL", "speed": "GAMESPEED_ONLINE", "difficulty": "DIFFICULTY_PRINCE",
            "diplomatic": True, "revision": "945f056d"})

    def test_a_victory_that_is_not_a_civvis_seats_is_the_persons(self):
        # Every other seat at a person's table is ours.
        won = summary(result={"kind": "victory", "team": 0, "victory": 0,
                              "victory_type": "VICTORY_TECHNOLOGY", "turn": 201, "ours": False,
                              "winner_seat": None})
        row = people_elo.game_row(won)
        self.assertEqual((row["winner"], row["victory"], row["turn"]),
                         (people_elo.PERSON, "VICTORY_TECHNOLOGY", 201))
        # Every CIVVIS seat eliminated: theirs too.
        row = people_elo.game_row(summary(result={"kind": "defeat", "turn": 90, "ours": False}))
        self.assertEqual((row["winner"], row["victory"], row["turn"]),
                         (people_elo.PERSON, "VICTORY_CONQUEST", 90))

    def test_the_person_eliminated_while_civvis_plays_on_is_their_loss(self):
        # `civ6_hotseat.Monitor.on_defeat`'s result for the person's seat.
        table = summary(players=6, civvis_seats=[1, 2, 3, 4, 5],
                        seat_agents={"1": "holy", "2": "tourist", "3": "moonshot", "4": "siege", "5": "jack"})
        gone = {"kind": "eliminated", "player": 0, "turn": 88, "ours": True, "winner_seat": 3, "by": 3,
                "defeat_type": "DEFEAT_DEFAULT", "at": "2026-11-28T07:13:20Z"}
        row = people_elo.game_row({**table, "result": gone})
        self.assertEqual((row["winner"], row["victory"], row["turn"], row["ended"]),
                         ("moonshot", people_elo.ELIMINATION, 88, "2026-11-28T07:13:20Z"))
        self.assertIn("dev lost to moonshot  (elimination, turn 88", people_elo.said(row))
        # Nobody named (no city event), or a taker that is not a CIVVIS seat:
        # to the table; at a duel, to its one agent.
        for unnamed in ({**gone, "ours": False, "winner_seat": None, "by": None},
                        {**gone, "ours": False, "winner_seat": None, "by": 9}):
            self.assertEqual(people_elo.game_row({**table, "result": unnamed})["winner"], people_elo.CIVVIS)
            self.assertEqual(people_elo.game_row(summary(result=unnamed))["winner"], "holy")
        # Not the person's win, as `defeat` (every CIVVIS seat gone) is.
        self.assertNotEqual(people_elo.game_row({**table, "result": gone})["winner"], people_elo.PERSON)

    def test_a_game_nobody_won_or_won_by_a_stranger_is_not_guessed(self):
        timed = summary(result={"kind": "time", "turn": 250, "ours": False, "at": "2026-11-28T09:00:00Z"})
        with self.assertRaisesRegex(people_elo.NotRecorded, "nobody won it"):
            people_elo.game_row(timed)
        # The table's record named the winning players, and they are neither
        # the person nor a CIVVIS seat (a Firaxis AI at a table set up by hand).
        stranger = summary(result={"kind": "victory", "team": 7, "victory": 5, "victory_type": "VICTORY_TECHNOLOGY",
                                   "turn": 201, "ours": False, "winner_seat": None, "members": [7],
                                   "person": False})
        with self.assertRaisesRegex(people_elo.NotRecorded, r"team 7 won \(players \[7\]\).*--winner"):
            people_elo.game_row(stranger)
        # Said by someone: recorded as said.
        self.assertEqual(people_elo.game_row(stranger, winner="civvis")["winner"], "holy")
        # The person's own, named by the table.
        mine = summary(result={**stranger["result"], "team": 0, "members": [0], "person": True})
        self.assertEqual(people_elo.game_row(mine)["winner"], people_elo.PERSON)

    def test_the_agent_that_won_is_named_at_a_table_of_several(self):
        table = summary(players=4, civvis_seats=[1, 2, 3], seat_agents={"1": "holy", "3": "tourist"},
                        result={"kind": "victory", "team": 3, "victory": 2, "turn": 180,
                                "ours": True, "winner_seat": 3})
        row = people_elo.game_row(table)
        # A seat `--agents` did not name plays the flagship; an old summary
        # with no name for the victory keeps the host's index.
        self.assertEqual((row["agents"], row["winner"], row["victory"]),
                         (["holy", "jack", "tourist"], "tourist", 2))
        # Given up at a table of several: the person lost, to no one agent.
        resigned = people_elo.game_row({**table, "result": None}, winner="civvis", victory="resignation")
        self.assertEqual((resigned["winner"], resigned["victory"]), ("civvis", "resignation"))
        self.assertIn("dev lost to holy, jack, tourist  (resignation", people_elo.said(resigned))

    def test_a_game_the_game_did_not_end_needs_someone_to_say_who_won(self):
        open_game = summary(result=None)
        with self.assertRaisesRegex(people_elo.NotRecorded, "--winner"):
            people_elo.game_row(open_game)
        conceded = people_elo.game_row(open_game, winner="civvis")
        self.assertEqual((conceded["winner"], conceded["victory"], conceded["turn"]),
                         ("holy", people_elo.CONCESSION, 143))
        self.assertEqual(people_elo.game_row(open_game, winner="person")["winner"], people_elo.PERSON)
        with self.assertRaisesRegex(people_elo.NotRecorded, "not at the table"):
            people_elo.game_row(open_game, winner="tourist")

    def test_a_game_with_no_person_or_no_civvis_seat_is_not_a_persons_game(self):
        with self.assertRaisesRegex(people_elo.NotRecorded, "no person"):
            people_elo.game_row(summary(person=None))
        self.assertEqual(people_elo.game_row(summary(person=None), name="dev")["person"], "dev")
        with self.assertRaisesRegex(people_elo.NotRecorded, "no CIVVIS seat"):
            people_elo.game_row(summary(civvis_seats=[]))

    def test_a_table_nobody_was_at_is_refused_even_under_a_name(self):
        # `selfplay-duel-20261127T0654Z`'s summary: CIVVIS on both seats.
        unattended = summary(person=None, civvis_seats=[0, 1], seat_agents={"0": "jack", "1": "holy"})
        del unattended["person_seat"]
        for name in (None, "dev"):
            with self.assertRaisesRegex(people_elo.NotRecorded, "unattended table"):
                people_elo.game_row(unattended, name=name)

    def test_a_game_ended_when_the_game_said_so(self):
        # The same line whenever the summary was written: at the ending, and
        # again when the person closed Civ VI an hour later.
        at = {"kind": "victory", "team": 1, "victory": 4, "victory_type": "VICTORY_RELIGIOUS",
              "turn": 143, "ours": True, "winner_seat": 1, "at": "2026-11-27T08:55:00Z"}
        first = people_elo.game_row(summary(result=at, utc="2026-11-27T08:55:03Z"))
        later = people_elo.game_row(summary(result=at, utc="2026-11-27T10:00:00Z"))
        self.assertEqual(first, later)
        self.assertEqual(first["ended"], "2026-11-27T08:55:00Z")
        self.assertEqual(people_elo.game_row(summary())["ended"], "2026-11-27T09:00:00Z")

    #: The `genome` a person's run summary carries (`civ6_hotseat.live_genome`,
    #: #6008), as the live checks of 2026-11-28 armed it (genome.json of
    #: live-6p-20261128T0446Zd: 285 listed, 210 forced, none dropped); three of
    #: its 210 forced names here.
    LIVE = {"genome": "live", "source": "deploy/live-force-on.txt", "listed": 285,
            "forced": ["age-closer-2", "age-closer-spends-the-reserve", "air-fire-counts-on-the-city"],
            "dropped": [], "note": ""}

    def test_a_rated_game_says_what_it_was_played_against(self):
        row = people_elo.game_row(summary(genome=self.LIVE))
        self.assertEqual(row["genome"], {"genome": "live", "source": "deploy/live-force-on.txt", "listed": 285,
                                         "forced": 3, "forced_digest": "c57e1c225a34", "dropped": 0})
        # The digest names the set, not the order it was listed in.
        shuffled = {**self.LIVE, "forced": list(reversed(self.LIVE["forced"]))}
        self.assertEqual(people_elo.game_row(summary(genome=shuffled))["genome"], row["genome"])
        other = {**self.LIVE, "forced": self.LIVE["forced"][:2]}
        self.assertNotEqual(people_elo.game_row(summary(genome=other))["genome"]["forced_digest"], "c57e1c225a34")
        # The stock genome, and a list the decider refused part of.
        stock = {"genome": "stock", "source": "--genome stock", "listed": 0, "forced": [], "dropped": [],
                 "note": ""}
        self.assertEqual(people_elo.game_row(summary(genome=stock))["genome"],
                         {"genome": "stock", "source": "--genome stock", "listed": 0, "forced": 0,
                          "forced_digest": "e3b0c44298fc", "dropped": 0})
        refused = {**self.LIVE, "dropped": ["no-such-gene"], "note": "the decider refused the list (x)"}
        self.assertEqual({k: people_elo.game_row(summary(genome=refused))["genome"][k] for k in ("dropped", "note")},
                         {"dropped": 1, "note": "the decider refused the list (x)"})
        # A run that did not say (before #6008, or a summary with no genome)
        # makes the line it always made: no `genome` key at all.
        for said in (None, {}, "live"):
            self.assertNotIn("genome", people_elo.game_row(summary(genome=said)))

    def test_the_page_reads_a_line_with_a_genome_as_one_without(self):
        sys.path.insert(0, str(people_elo.REPO / "beta"))
        import elo_page  # noqa: PLC0415 - the site's own reader

        old = people_elo.game_row(summary())
        new = people_elo.game_row(summary(tag="duel-dev-2", genome=self.LIVE))
        games = elo_page.people_games(people_elo.REPO, people_elo.rows_text({old["tag"]: old, new["tag"]: new}))
        self.assertEqual(len(games), 2)
        self.assertEqual([{k: v for k, v in game.items() if k != "tag"} for game in games][0],
                         [{k: v for k, v in game.items() if k != "tag"} for game in games][1])
        self.assertEqual([game["tag"] for game in games], ["duel-dev-1", "duel-dev-2"])

    def test_the_diplomatic_switch_is_the_tables_own(self):
        self.assertIs(people_elo.game_row(summary(victories_off=["VICTORY_DIPLOMATIC"]))["diplomatic"], False)
        self.assertIsNone(people_elo.game_row(summary(victories_off=None))["diplomatic"])


class Ledger(unittest.TestCase):
    REPO = Path("/nowhere")

    def test_the_first_game_starts_the_record_and_the_same_game_twice_changes_nothing(self):
        branch = Branch()
        row = people_elo.game_row(summary())
        self.assertEqual(people_elo.publish(row, repo=self.REPO, api=branch), "published")
        self.assertEqual(people_elo.parse_rows(branch.text), {"duel-dev-1": row})
        self.assertEqual(branch.commits, ["ledger: people (dev, duel-dev-1)"])
        self.assertEqual(people_elo.publish(row, repo=self.REPO, api=branch), "already")
        self.assertEqual(len(branch.commits), 1)
        # Read and written at the record's own path on the ledger branch.
        self.assertEqual(branch.calls[0], ("repos/{owner}/{repo}/contents/people.jsonl?ref=ledger",))

    def test_a_second_game_is_added_oldest_first_and_a_corrected_one_replaces_its_line(self):
        branch = Branch()
        later = people_elo.game_row(summary(tag="duel-dev-2", started="2026-11-28T01:00:00Z"))
        first = people_elo.game_row(summary())
        people_elo.publish(later, repo=self.REPO, api=branch)
        people_elo.publish(first, repo=self.REPO, api=branch)
        self.assertEqual([json.loads(line)["tag"] for line in branch.text.splitlines()],
                         ["duel-dev-1", "duel-dev-2"])
        fixed = people_elo.game_row(summary(), winner="person")
        self.assertEqual(people_elo.publish(fixed, repo=self.REPO, api=branch), "published")
        rows = people_elo.parse_rows(branch.text)
        self.assertEqual((len(rows), rows["duel-dev-1"]["winner"]), (2, "person"))

    def test_a_resumed_game_is_one_game_and_its_first_ending_stands(self):
        # hotseat-20261128T031456Z resumed in a later run: a new tag, the first
        # run's start (`civ6_hotseat.py --resume` keeps `started`).
        branch = Branch()
        first = people_elo.game_row(summary(tag="hotseat-20261128T031456Z", started="2026-11-28T03:14:56Z"))
        self.assertEqual(people_elo.publish(first, repo=self.REPO, api=branch), "published")
        # A save from before that ending, played to another one.
        again = people_elo.game_row(summary(tag="hotseat-20261129T200000Z", started="2026-11-28T03:14:56Z"),
                                    winner="person")
        self.assertEqual(people_elo.publish(again, repo=self.REPO, api=branch),
                         "already, as hotseat-20261128T031456Z")
        self.assertEqual(len(branch.commits), 1, "nothing is written")
        self.assertEqual(people_elo.parse_rows(branch.text), {first["tag"]: first})
        # The same run recorded again still corrects its own line.
        fixed = people_elo.game_row(summary(tag="hotseat-20261128T031456Z", started="2026-11-28T03:14:56Z"),
                                    winner="person")
        self.assertEqual(people_elo.publish(fixed, repo=self.REPO, api=branch), "published")
        # Another game (begun at another moment), or another person's, is its own line.
        for other in (summary(tag="hotseat-20261130T010000Z", started="2026-11-30T01:00:00Z"),
                      summary(tag="hotseat-20261130T020000Z", started="2026-11-28T03:14:56Z", person="ada")):
            self.assertEqual(people_elo.publish(people_elo.game_row(other), repo=self.REPO, api=branch),
                             "published")
        # A line that does not say when its game began is matched by tag only.
        undated = people_elo.game_row(summary(tag="hotseat-x", started=None, utc=None, result=None),
                                      winner="person")
        self.assertIsNone(people_elo.same_game({"t": {"person": "dev", "at": None}}, undated))

    def test_a_write_that_lost_a_race_is_read_again_and_redone_and_gives_up_out_loud(self):
        row = people_elo.game_row(summary())
        branch = Branch("", lose_races=1)
        self.assertEqual(people_elo.publish(row, repo=self.REPO, api=branch), "published")
        self.assertEqual(branch.commits, ["someone else", "ledger: people (dev, duel-dev-1)"])
        with self.assertRaisesRegex(RuntimeError, "not written after 3 attempts.*409"):
            people_elo.publish(row, repo=self.REPO, api=Branch("", lose_races=9))

    def test_a_record_past_the_listings_size_is_read_raw(self):
        row = people_elo.game_row(summary())
        text = people_elo.rows_text({row["tag"]: row})
        self.assertEqual(people_elo.branch_record(self.REPO, api=Branch(text, big=True)), (text, "sha-0"))
        self.assertEqual(people_elo.branch_record(self.REPO, api=Branch()), ("", None))
        with self.assertRaisesRegex(RuntimeError, "could not be read"):
            people_elo.branch_record(self.REPO, api=lambda repo, *a, body=None: (1, b"", "HTTP 502"))


class Unfinished(unittest.TestCase):
    """A game the person left unfinished, read by its standing, and the same
    game an agent took over from their seat and played out (operator
    2026-12-08: "dev elo should be based on the partial games we have that
    are fully commanded by the human dev. dev+civvis is that total game
    effort of the dev starting out and having an ai play out the rest of the
    game for me")."""

    @staticmethod
    def table(**more) -> dict:
        """Dev at seat 0, HolyRoller and JackOfAllTrades at 1 and 2, a Deity
        and a Prince Firaxis AI at 3 and 4, on Pangaea: unfinished."""
        return summary(**{"tag": "p5-dev", "players": 5, "map": "Pangaea.lua", "map_size": "MAPSIZE_SMALL",
                          "difficulty": "DIFFICULTY_DEITY", "firaxis_difficulty": ["DIFFICULTY_DEITY", "DIFFICULTY_PRINCE"],
                          "civvis_seats": [1, 2], "seat_agents": {"1": "holy", "2": "jack"}, "result": None, "turn": 48,
                          **more})

    @staticmethod
    def seats(run: Path, events: dict[int, list[dict]], resumed_from: str | None = None) -> None:
        run.mkdir(parents=True)
        (run / "table.json").write_text(json.dumps({"resumed_from": resumed_from}), encoding="utf-8")
        for seat, said in events.items():
            folder = run / f"{run.name}-p{seat}"
            folder.mkdir()
            (folder / "events.jsonl").write_text(
                "".join(json.dumps({"kind": "state", **event}) + "\n" for event in said) + "not json\n", encoding="utf-8")

    @staticmethod
    def rivals(**scores) -> list[dict]:
        return [{"player": int(k[1:]), "score": v} for k, v in scores.items()]

    def test_the_standing_is_every_player_the_seats_had_met_in_order_of_score(self):
        with tempfile.TemporaryDirectory() as folder:
            runs = Path(folder)
            # The game began in one run; the person played on from its save in another.
            self.seats(runs / "p5-dev-first", {1: [{"turn": 20, "score": 40, "rivals": self.rivals(p0=50, p3=90)}]})
            self.seats(runs / "p5-dev", {
                1: [{"turn": 47, "score": 92, "rivals": self.rivals(p0=186, p2=97, p3=260)},
                    {"turn": 60, "score": 999, "rivals": self.rivals(p0=1, p3=1)}],   # after the person stopped
                2: [{"turn": 46, "score": 95, "rivals": self.rivals(p0=180, p1=90, p4=76)}]}, resumed_from="p5-dev-first")
            row = people_elo.standing_row(self.table(), runs / "p5-dev", name="dev")
        self.assertEqual([(e["seat"], e["who"], e.get("difficulty"), e["score"], e["turn"]) for e in row["standing"]], [
            (3, "firaxis", "DIFFICULTY_DEITY", 260, 47), (0, "person", None, 186, 47), (2, "jack", None, 97, 47),
            (1, "holy", None, 92, 47), (4, "firaxis", "DIFFICULTY_PRINCE", 76, 46)])
        self.assertEqual((row["victory"], row["winner"], row["winner_difficulty"], row["turn"], row["firaxis"], row["unseen"]),
                         ("standing", "firaxis", "DIFFICULTY_DEITY", 48, 2, []))
        self.assertEqual(row["firaxis_levels"], ["DIFFICULTY_DEITY", "DIFFICULTY_PRINCE"])
        self.assertIn("dev stood 2 of 5 on turn 48 against holy, jack, 2 Firaxis AI at Deity, Prince", people_elo.said(row))

    def test_a_standing_needs_the_person_and_a_firaxis_ai_seen_and_no_ending(self):
        with tempfile.TemporaryDirectory() as folder:
            runs = Path(folder)
            self.seats(runs / "p5-dev", {1: [{"turn": 24, "score": 37, "rivals": self.rivals(p0=40, p2=24)}]})
            with self.assertRaisesRegex(people_elo.NotRecorded, "had met a Firaxis AI"):
                people_elo.standing_row(self.table(), runs / "p5-dev")
            for wrong, wanted in ((dict(result={"kind": "victory", "ours": True, "winner_seat": 1, "turn": 48}), "declared an ending"),
                                  (dict(person_seat=None), "nobody sat at this table"),
                                  (dict(players=3), "no Firaxis AI sat")):
                with self.assertRaisesRegex(people_elo.NotRecorded, wanted):
                    people_elo.standing_row(self.table(**wrong), runs / "p5-dev")
            with self.assertRaisesRegex(people_elo.NotRecorded, "saw the person's score"):
                people_elo.standing_row(self.table(), runs / "nowhere")

    def test_an_agent_that_took_the_persons_seat_over_closes_the_game_out_for_them(self):
        began = self.table(started="2026-12-05T19:54:53Z")
        taken = summary(tag="p5-dev-jack", person=None, person_seat=None, players=5, map="Pangaea.lua",
                        difficulty="DIFFICULTY_DEITY", firaxis_difficulty=None, civvis_seats=[0, 1, 2],
                        seat_agents={"0": "jack", "1": "holy", "2": "jack"}, started="2026-12-06T07:47:00Z",
                        result={"kind": "victory", "ours": True, "winner_seat": 0, "turn": 211,
                                "victory_type": "VICTORY_TECHNOLOGY"})
        row = people_elo.taken_row(taken, [began])
        self.assertEqual({k: row[k] for k in ("tag", "at", "person", "closer", "agents", "winner", "victory", "turn", "firaxis",
                                              "firaxis_levels", "taken_over")},
                         {"tag": "p5-dev-jack", "at": "2026-12-06T07:47:00Z", "person": "dev", "closer": "jack",
                          "agents": ["holy", "jack"], "winner": "person", "victory": "VICTORY_TECHNOLOGY", "turn": 211,
                          "firaxis": 2, "firaxis_levels": ["DIFFICULTY_DEITY", "DIFFICULTY_PRINCE"],
                          "taken_over": {"tag": "p5-dev", "turn": 48}})
        self.assertEqual(people_elo.taken_row(taken, [began], handover=50)["taken_over"], {"tag": "p5-dev", "turn": 50})
        with self.assertRaisesRegex(people_elo.NotRecorded, "--handover-turn"):
            people_elo.taken_row(taken, [{**began, "turn": None}])
        # Another seat of ours won: that agent's game, not the centaur's.
        other = people_elo.taken_row({**taken, "result": {**taken["result"], "winner_seat": 1}}, [began])
        self.assertEqual(other["winner"], "holy")
        # The Prince seat's victory, said by the game's own ending.
        lost = people_elo.taken_row({**taken, "result": {"kind": "victory", "ours": False, "members": [4], "turn": 230,
                                                         "victory_type": "VICTORY_CULTURE"}}, [began])
        self.assertEqual((lost["winner"], lost["winner_difficulty"]), ("firaxis", "DIFFICULTY_PRINCE"))
        for earlier, more, wanted in (([], {}, "resumed no person's game"),
                                      ([began], {"civvis_seats": [1, 2], "seat_agents": {"1": "holy", "2": "jack"}},
                                       "nobody took the game over"),
                                      ([began], {"result": {"kind": "victory", "ours": False, "turn": 230}}, "does not say which"),
                                      ([began], {"result": None}, "declared no ending")):
            with self.assertRaisesRegex(people_elo.NotRecorded, wanted):
                people_elo.taken_row({**taken, **more}, earlier)

    def test_the_persons_part_and_the_centaurs_game_are_two_lines_and_a_standing_gives_way(self):
        part = {"tag": "p5-dev", "at": "2026-12-05T19:54:53Z", "person": "dev", "victory": "standing", "turn": 24,
                "winner": "firaxis"}
        later = {**part, "tag": "p5-dev-resume", "turn": 48}
        centaur = {"tag": "p5-dev-jack", "at": part["at"], "person": "dev", "closer": "jack", "winner": "person",
                   "victory": "VICTORY_TECHNOLOGY", "turn": 211, "taken_over": {"tag": "p5-dev", "turn": 48}}
        branch = Branch()
        self.assertEqual(people_elo.publish(part, repo=Path("."), api=branch), "published")
        self.assertEqual(people_elo.publish(centaur, repo=Path("."), api=branch), "published")
        # The person played on from the save: the later standing replaces the earlier.
        self.assertEqual(people_elo.publish(later, repo=Path("."), api=branch), "published")
        self.assertEqual(sorted(people_elo.parse_rows(branch.text)), ["p5-dev-jack", "p5-dev-resume"])
        # An earlier turn, or the same standing again, changes nothing.
        self.assertEqual(people_elo.publish(part, repo=Path("."), api=branch), "already, as p5-dev-resume")
        self.assertEqual(people_elo.publish(later, repo=Path("."), api=branch), "already")
        # An ending is never replaced by a standing.
        self.assertEqual(people_elo.publish({**centaur, "tag": "x", "victory": "standing", "turn": 300}, repo=Path("."), api=branch),
                         "already, as p5-dev-jack")

    def test_record_reads_a_resumed_unattended_table_as_the_takeover(self):
        with tempfile.TemporaryDirectory() as folder:
            runs = Path(folder)
            self.seats(runs / "p5-dev", {1: [{"turn": 47, "score": 92, "rivals": self.rivals(p0=186, p3=260)}]})
            (runs / "p5-dev" / "summary.json").write_text(json.dumps(self.table(started="2026-12-05T19:54:53Z")), encoding="utf-8")
            self.seats(runs / "p5-dev-jack", {}, resumed_from="p5-dev")
            (runs / "p5-dev-jack" / "summary.json").write_text(json.dumps(summary(
                tag="p5-dev-jack", person=None, person_seat=None, players=5, civvis_seats=[0, 1, 2],
                seat_agents={"0": "jack", "1": "holy", "2": "jack"}, difficulty="DIFFICULTY_DEITY",
                result={"kind": "victory", "ours": True, "winner_seat": 0, "turn": 211})), encoding="utf-8")
            printed = []
            for argv in (["record", str(runs / "p5-dev"), "--standing", "--dry-run"],
                         ["record", str(runs / "p5-dev-jack"), "--dry-run"]):
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    self.assertEqual(people_elo.main(argv), 0)
                printed.append(json.loads(out.getvalue()))
        self.assertEqual([(r["tag"], r.get("closer"), r["winner"]) for r in printed],
                         [("p5-dev", None, "firaxis"), ("p5-dev-jack", "jack", "person")])


class Command(unittest.TestCase):
    def test_a_dry_run_prints_the_line_and_an_unfinished_game_says_why(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            (run_dir / "summary.json").write_text(json.dumps(summary()))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(people_elo.main(["record", str(run_dir), "--dry-run"]), 0)
            self.assertEqual(json.loads(out.getvalue())["winner"], "holy")
            (run_dir / "summary.json").write_text(json.dumps(summary(result=None)))
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                self.assertEqual(people_elo.main(["record", str(run_dir), "--dry-run"]), 2)
            self.assertIn("--winner person or --winner civvis", err.getvalue())

    def test_a_game_kept_under_another_tag_says_so(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            (run_dir / "summary.json").write_text(json.dumps(summary(tag="resumed")))
            out = io.StringIO()
            with patch.object(people_elo, "publish", return_value="already, as duel-dev-1"), \
                    patch.object(people_elo, "branch_record", return_value=("", None)), \
                    contextlib.redirect_stdout(out):
                self.assertEqual(people_elo.main(["record", str(run_dir)]), 0)
            self.assertIn("people_elo: already, as duel-dev-1 (the game's first ending stands): ", out.getvalue())

    def test_a_game_reads_as_a_sentence_and_the_rating_is_the_pages_own_fit(self):
        won = people_elo.game_row(summary(result={"kind": "defeat", "turn": 90, "ours": False}))
        self.assertEqual(people_elo.said(won),
                         "2026-11-27T06:30:00Z  dev beat holy  (conquest, turn 90, 2 players, "
                         "Duel Pangaea)  [duel-dev-1]")
        self.assertIn("dev lost to holy  (religious, turn 143", people_elo.said(people_elo.game_row(summary())))
        text = people_elo.rows_text({won["tag"]: won})
        # One game won against the strongest agent: at least a little above it.
        rated = people_elo.ratings_text(people_elo.REPO, text)
        self.assertRegex(rated, r"^dev: Elo at least \d{4} ±\d+ \(1 of 1 won, Diplo on\)$")
        self.assertIn("nobody is rated against the agents alone yet", people_elo.ratings_text(people_elo.REPO, ""))


class Official(unittest.TestCase):
    """The games Home's scoreboard rates a person from (operator 2026-12-08:
    "only can count official games played against firaxis ai (single player
    or hotseat setups). should have dev elo in the ranking as well. dev is
    from my play. should have dev+<ai strategy> as an option too for the
    overall gameplay of me starting games and having ai close out the game.
    something like Dev+HolyRoller")."""

    @staticmethod
    def table(**more) -> dict:
        """A six-player hot seat table: dev, two agents and three Firaxis AI."""
        return summary(tag="hotseat-dev-6", players=6, map="Continents.lua", map_size="MAPSIZE_SMALL",
                       difficulty="DIFFICULTY_DEITY", civvis_seats=[1, 2], seat_agents={"1": "holy", "2": "siege"},
                       seat_cheat_levels={"1": 0, "2": 2}, victories_off=["VICTORY_DIPLOMATIC"], **more)

    @staticmethod
    def closed(**more) -> dict:
        """A single player run's summary, as `civ6_play.py` writes it."""
        base = {"tag": "civvis-closeout-1", "started_utc": "2026-12-08T01:00:00Z", "finished_utc": "2026-12-08T02:10:00Z",
                "difficulty": "DIFFICULTY_DEITY", "victory_target": "religious", "last_turn": 201,
                "victories_off": ["VICTORY_DIPLOMATIC"], "rival_mods": [],
                "seat": {"players": 6, "map": "Continents.lua", "size": "MAPSIZE_SMALL", "speed": "GAMESPEED_ONLINE",
                         "leader": "LEADER_SALADIN"},
                "outcome": {"kind": "victory", "won": True, "victory_type": "VICTORY_RELIGIOUS", "turn": 201}}
        base.update(more)
        return base

    def test_a_hot_seat_table_with_firaxis_seats_says_what_the_scoreboard_reads(self):
        row = people_elo.game_row(self.table(result={"kind": "victory", "ours": True, "winner_seat": 2, "turn": 180,
                                                     "victory_type": "VICTORY_CONQUEST"}))
        self.assertEqual((row["firaxis"], row["agents"], row["agent_cheat_level"], row["victories_off"], row["winner"]),
                         (3, ["holy", "siege"], [0, 2], ["VICTORY_DIPLOMATIC"], "siege"))
        self.assertNotIn("rival_mods", row)
        # The winner named, and neither the person nor one of ours: a Firaxis AI seat.
        lost = people_elo.game_row(self.table(rival_mods=["rhai"], result={
            "kind": "victory", "ours": False, "person": False, "team": 4, "members": [4], "turn": 200,
            "victory_type": "VICTORY_TECHNOLOGY"}))
        self.assertEqual((lost["winner"], lost["victory"], lost["rival_mods"]), ("firaxis", "VICTORY_TECHNOLOGY", ["rhai"]))
        won = people_elo.game_row(self.table(result={"kind": "victory", "ours": False, "person": True, "turn": 200}))
        self.assertEqual(won["winner"], "person")
        # A table of agents alone is the line it always was: none of those fields.
        duel = people_elo.game_row(summary())
        for field in ("firaxis", "victories_off", "agent_cheat_level", "rival_mods"):
            self.assertNotIn(field, duel)

    def test_a_table_with_firaxis_seats_is_not_guessed_at(self):
        for result, wanted in (({"kind": "victory", "ours": False, "turn": 200}, "does not say whether the person won"),
                               ({"kind": "defeat", "turn": 120}, "goes on between the person and the Firaxis AI"),
                               ({"kind": "eliminated", "ours": False, "turn": 90}, "goes on with Firaxis AI seats")):
            with self.assertRaisesRegex(people_elo.NotRecorded, wanted):
                people_elo.game_row(self.table(result=result))
        said = people_elo.game_row(self.table(result=None), winner="firaxis")
        self.assertEqual((said["winner"], said["victory"]), ("firaxis", "concession"))
        # `firaxis` is nobody at a table with no Firaxis AI seat.
        with self.assertRaisesRegex(people_elo.NotRecorded, "--winner firaxis"):
            people_elo.game_row(summary(result=None), winner="firaxis")

    def test_a_single_player_run_is_the_game_civvis_closed_out_for_the_person(self):
        row = people_elo.closed_row(self.closed(), name="dev", handover=60)
        self.assertEqual({key: row[key] for key in ("tag", "at", "person", "closer", "winner", "firaxis", "players", "map",
                                                    "map_size", "speed", "difficulty", "victories_off", "agents", "turn")},
                         {"tag": "civvis-closeout-1", "at": "2026-12-08T01:00:00Z", "person": "dev", "closer": "holy",
                          "winner": "person", "firaxis": 5, "players": 6, "map": "Continents.lua", "map_size": "MAPSIZE_SMALL",
                          "speed": "GAMESPEED_ONLINE", "difficulty": "DIFFICULTY_DEITY", "victories_off": ["VICTORY_DIPLOMATIC"],
                          "agents": [], "turn": 201})
        # A centaur game (operator 2026-12-09): the turn the run took the game over at.
        self.assertEqual(row["taken_over"], {"turn": 60})
        with self.assertRaisesRegex(people_elo.NotRecorded, "--handover-turn"):
            people_elo.closed_row(self.closed(), name="dev")
        for wrong in (-1, True, "54"):
            with self.assertRaisesRegex(people_elo.NotRecorded, "a turn of the game"):
                people_elo.closed_row(self.closed(), name="dev", handover=wrong)
        # A rival's victory, or our seat eliminated, is the Firaxis AI's game.
        for outcome in ({"kind": "victory", "won": False, "victory_type": "VICTORY_TECHNOLOGY", "turn": 190}, {"kind": "defeat", "turn": 88}):
            self.assertEqual(people_elo.closed_row(self.closed(outcome=outcome), name="dev", handover=60)["winner"], "firaxis")
        # The lane names the closer; no lane is the flagship's; one can be said.
        self.assertEqual(people_elo.closed_row(self.closed(victory_target="science"), name="dev", handover=60)["closer"], "moonshot")
        self.assertEqual(people_elo.closed_row(self.closed(victory_target=None), name="dev", handover=60)["closer"], "jack")
        self.assertEqual(people_elo.closed_row(self.closed(), name="dev", closer="tourist", handover=60)["closer"], "tourist")
        # The switches from the seat's own word where the run lists none off.
        seat = {**self.closed()["seat"], "victories": {"diplomatic": False, "religious": False, "score": True}}
        self.assertEqual(people_elo.closed_row(self.closed(victories_off=None, seat=seat), name="dev", handover=60)["victories_off"],
                         ["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"])
        for wrong, wanted in ((dict(name=None), "names no person"), (dict(name="dev", winner="holy"), "`person`'s or `firaxis`'s")):
            with self.assertRaisesRegex(people_elo.NotRecorded, wanted):
                people_elo.closed_row(self.closed(), handover=60, **wrong)
        with self.assertRaisesRegex(people_elo.NotRecorded, "declared no ending"):
            people_elo.closed_row(self.closed(outcome={}), name="dev", handover=60)
        with self.assertRaisesRegex(people_elo.NotRecorded, "no seat record"):
            people_elo.closed_row(self.closed(seat={}), name="dev", handover=60)

    def test_a_game_played_alone_is_entered_by_hand_at_one_of_the_benchmark_s_tables(self):
        row = people_elo.added_row(name="dev", difficulty="deity", kind="no-diplo-religion", won=True, at="2026-12-08T01:00:00Z")
        self.assertEqual((row["tag"], row["winner"], row["players"], row["firaxis"], row["map"], row["difficulty"], row["victories_off"],
                          row["source"]),
                         ("person-dev-20261208T010000Z", "person", 6, 5, "Continents.lua", "DIFFICULTY_DEITY",
                          ["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"], "by hand"))
        self.assertNotIn("closer", row)
        duel = people_elo.added_row(name="dev", difficulty="prince", kind="duel", won=False, closer="siege", mods=["rhai"],
                                    at="2026-12-08T03:00:00Z", handover=54)
        self.assertEqual((duel["winner"], duel["players"], duel["firaxis"], duel["map"], duel["map_size"], duel["closer"], duel["rival_mods"]),
                         ("firaxis", 2, 1, "Pangaea.lua", "MAPSIZE_DUEL", "siege", ["rhai"]))
        self.assertEqual(duel["taken_over"], {"turn": 54})
        self.assertNotIn("taken_over", row)
        for wrong, wanted in ((dict(kind="archipelago"), "--kind"), (dict(difficulty="settler"), "below Prince"),
                              (dict(closer="stock"), "--closer"), (dict(at=None), "the moment it began"),
                              (dict(closer="holy"), "--handover-turn N"), (dict(handover=54), "name the agent that took over")):
            with self.assertRaisesRegex(people_elo.NotRecorded, wanted):
                people_elo.added_row(**{"name": "dev", "difficulty": "deity", "kind": "all", "won": True,
                                        "at": "2026-12-08T01:00:00Z", **wrong})

    def test_the_site_reads_each_of_them_as_a_table_against_the_firaxis_ai(self):
        sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "beta"))
        import elo_page  # noqa: PLC0415 - the site's own reading of the record
        rows = [people_elo.added_row(name="dev", difficulty="deity", kind="all", won=True, at="2026-12-08T01:00:00Z"),
                people_elo.closed_row(self.closed(started_utc="2026-12-08T02:00:00Z"), name="dev", handover=60),
                people_elo.game_row(self.table(started="2026-12-08T04:00:00Z", result={
                    "kind": "victory", "ours": True, "winner_seat": 2, "turn": 180})),
                people_elo.added_row(name="dev", difficulty="king", kind="duel", won=False, at="2026-12-08T05:00:00Z")]
        games = elo_page.official_games(Path("."), people_elo.rows_text({row["tag"]: row for row in rows}))
        dev = ("person", "dev")
        self.assertEqual([(g["table"], g["seats"], g["winner"]) for g in games], [
            ("on", [(dev, 1), (("level", 8), 5)], dev),
            ("off", [(("centaur", "dev", 60, "holy"), 1), (("level", 8), 5)], ("centaur", "dev", 60, "holy")),
            ("off", [(dev, 1), (("agent", "holy", 0), 1), (("agent", "siege", 2), 1), (("level", 8), 3)], ("agent", "siege", 2)),
            ("duel", [(dev, 1), (("level", 5), 1)], ("level", 5))])

    def test_add_and_record_print_the_line_they_would_put_on_the_record(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = people_elo.main(["add", "--name", "dev", "--difficulty", "deity", "--kind", "no-diplo", "--won", "--closer", "holy",
                                    "--handover-turn", "54", "--at", "2026-12-08T01:00:00Z", "--dry-run"])
        row = json.loads(out.getvalue())
        self.assertEqual((code, row["closer"], row["winner"], row["firaxis"], row["taken_over"]), (0, "holy", "person", 5, {"turn": 54}))
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "summary.json").write_text(json.dumps(self.closed()), encoding="utf-8")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = people_elo.main(["record", folder, "--name", "dev", "--handover-turn", "60", "--dry-run"])
            self.assertEqual((code, json.loads(out.getvalue())["closer"]), (0, "holy"))
            # Without the handover turn a centaur game is not recorded, and says why.
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                self.assertEqual(people_elo.main(["record", folder, "--name", "dev", "--dry-run"]), 2)
            self.assertIn("--handover-turn", err.getvalue())
        # Printed as the page names the centaur: the turn counted at Online speed.
        self.assertIn("dev-54-holy won against 5 Firaxis AI at Deity", people_elo.said(row))
        self.assertIn("dev-54-holy won", people_elo.said({**row, "speed": "GAMESPEED_STANDARD", "taken_over": {"turn": 108}}))


if __name__ == "__main__":
    unittest.main()
