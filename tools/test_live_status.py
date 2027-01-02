#!/usr/bin/env python3
"""`live_status.py` counts the live ledger the way the site does, on a fixture.

Hermetic: every test reads a ledger written here, never the `ledger` branch.
The one claim this tool exists to make true is that the number an agent reads
from it is the number the Tournaments page shows, so the counting rule is held
to `beta/home_rankings.tournament_series` itself rather than restated.
"""

from __future__ import annotations

import contextlib
import datetime as dt
import gzip
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "beta"))

import live_status  # noqa: E402

DEITY = "DIFFICULTY_DEITY"
PRINCE = "DIFFICULTY_PRINCE"


def run(tag, outcome, *, utc, difficulty=DEITY, victory="", turns=180, score=500, rival=1000,
        civ="CIVILIZATION_ROME", players=6, map_="Continents.lua", seconds=None, game=None,
        target="religious"):
    row = {"tag": tag, "game": game or tag, "outcome": outcome, "utc": utc, "difficulty": difficulty,
           "victory": victory, "turns": turns, "score": score, "rival_best": rival, "civ": civ,
           "players": players, "map": map_, "target": target, "reason": "stopped"}
    if seconds is not None:
        row["seconds"] = seconds
    return row


#: Eleven launches, eight games on the benchmark setup:
#: - t8 A: an unfinished first run, then a `-cont1` that WON: one game, a win.
#: - t8 B: a rival Science victory at t186.
#: - t8 C: we were eliminated at t90.
#: - t8 D: conceded by the harness (abandoned): a loss.
#: - t8 E: every run unfinished: not a game.
#: - t8 F: a rival Culture victory at t170, on the next day.
#: - t7 G: a Prince win (Religious).
#: - t7 H: two CIVVIS civs at one table: outside the setup.
#: - t7 I: 4P Pangaea: outside the setup.
#: - old J: a Deity loss ten days earlier: outside the default window.
ROWS = [
    run("civvis-t8-20261126T000000Z", "unfinished", utc="2026-11-26T00:10:00Z", seconds=600),
    run("civvis-t8-20261126T000000Z-cont1", "win", utc="2026-11-26T01:00:00Z", victory="VICTORY_RELIGIOUS",
        turns=170, score=600, rival=1000, seconds=3000, game="civvis-t8-20261126T000000Z-cont1"),
    run("civvis-t8-20261126T010000Z", "rival_victory", utc="2026-11-26T02:00:00Z", victory="VICTORY_TECHNOLOGY",
        turns=186, score=400, rival=1000, seconds=3600),
    run("civvis-t8-20261126T020000Z", "defeat", utc="2026-11-26T03:00:00Z", turns=90, score=100, rival=1000,
        seconds=1800),
    run("civvis-t8-20261126T030000Z", "abandoned", utc="2026-11-26T04:00:00Z", turns=150, score=300, rival=1000),
    run("civvis-t8-20261126T040000Z", "unfinished", utc="2026-11-26T04:05:00Z"),
    run("civvis-t8-20261127T000000Z", "rival_victory", utc="2026-11-27T01:00:00Z", victory="VICTORY_CULTURE",
        turns=170, score=200, rival=1000),
    run("civvis-t7-20261126T050000Z", "win", utc="2026-11-26T06:00:00Z", difficulty=PRINCE,
        victory="VICTORY_RELIGIOUS", turns=160),
    run("civvis-t7-20261126T060000Z", "win", utc="2026-11-26T07:00:00Z", civ="CIVILIZATION_ROME+CIVILIZATION_KOREA"),
    run("civvis-t7-20261126T070000Z", "win", utc="2026-11-26T08:00:00Z", players=4, map_="Pangaea.lua"),
    run("civvis-20261116T000000Z", "rival_victory", utc="2026-11-16T03:00:00Z", victory="VICTORY_TECHNOLOGY"),
]


class LedgerFetchTests(unittest.TestCase):
    """The default read fetches the ledger branch, never its run logs."""

    def test_a_filtered_refresh_reads_its_own_ref_without_another_fetch(self):
        import civvis_collab

        args = live_status.argparse.Namespace(ledger=None, ref=None, repo=Path("."), fetch_timeout=7)
        with unittest.mock.patch.object(civvis_collab, "fetch_ledger_without_logs", return_value=True) as fetch, \
                unittest.mock.patch.object(live_status, "resolve", return_value="a" * 40) as resolve, \
                unittest.mock.patch.object(live_status, "show", return_value=b"{}\n"), \
                unittest.mock.patch.object(live_status, "_git", side_effect=AssertionError("second fetch")):
            _, source = live_status.load(args)
        fetch.assert_called_once_with(args.repo, timeout=7)
        resolve.assert_called_once_with(args.repo, "refs/remotes/origin/ledger")
        self.assertEqual(source["ref"], "a" * 40)

    def test_failed_filtered_fetch_uses_raw_results_without_downloading_logs(self):
        import civvis_collab

        args = live_status.argparse.Namespace(ledger=None, ref=None, repo=Path("."), fetch_timeout=7)
        with unittest.mock.patch.object(civvis_collab, "fetch_ledger_without_logs", return_value=False), \
                unittest.mock.patch.object(live_status, "_git", side_effect=AssertionError("unfiltered fetch")), \
                unittest.mock.patch.object(live_status.urllib.request, "urlopen") as raw:
            raw.return_value.__enter__.return_value.read.return_value = b"{}\n"
            _, source = live_status.load(args)
        self.assertEqual(source["source"], live_status.RAW_URL)


class CountingIsTheSites(unittest.TestCase):
    def test_a_continuation_is_the_same_game_and_its_best_run_counts(self):
        counted = {game["key"]: game["row"]["outcome"] for game in live_status.games(ROWS)}
        self.assertEqual(counted["civvis-t8-20261126T000000Z"], "win")
        self.assertNotIn("civvis-t8-20261126T000000Z-cont1", counted)

    def test_a_launch_that_never_finished_is_not_a_game(self):
        keys = {game["key"] for game in live_status.games(ROWS)}
        self.assertNotIn("civvis-t8-20261126T040000Z", keys)

    def test_the_outcome_order_is_home_rankings(self):
        import home_rankings
        self.assertEqual(live_status.OUTCOMES, home_rankings.OUTCOMES)
        self.assertEqual(live_status.RUNGS, home_rankings.CIV6_RUNGS)
        for key, name in live_status.VICTORIES.items():
            self.assertEqual(home_rankings.VICTORIES[key], name)

    def test_win_and_loss_counts_equal_the_tournament_series(self):
        """The tool and the Tournaments page count one tournament the same."""
        import home_rankings
        spec = {"name": "t8", "start": "civvis-t8-", "end": "civvis-t9-", "series_size": 100,
                "match": {"difficulty": DEITY, "players": 6, "map": "Continents.lua"}}
        series = home_rankings.tournament_series(ROWS, [spec])
        state = live_status.status(ROWS, since=None, tags=["civvis-t8-"], genes_section=None)
        deity = next(rec for rec in state["levels"] if rec["level"] == 8)
        self.assertEqual((deity["wins"], deity["games"]),
                         (series[0]["wins"], series[0]["wins"] + series[0]["losses"]))
        self.assertEqual((deity["wins"], deity["games"]), (1, 5))


class Window(unittest.TestCase):
    def test_the_default_window_is_the_ledgers_last_seven_days(self):
        state = live_status.status(ROWS, genes_section=None)
        self.assertEqual(state["window"]["since"], "2026-11-21")
        self.assertNotIn("civvis-", state["focus"]["by_family"])

    def test_since_all_counts_every_game(self):
        state = live_status.status(ROWS, since=None, genes_section=None)
        self.assertEqual(state["focus"]["record"]["games"], 6)

    def test_only_the_benchmark_setup_counts_unless_asked(self):
        state = live_status.status(ROWS, since="2026-11-26", genes_section=None)
        self.assertEqual(state["counting"]["outside_setup"], 2)
        self.assertEqual(state["counting"]["launches_never_finished"], 1)
        wide = live_status.status(ROWS, since="2026-11-26", any_setup=True, genes_section=None)
        self.assertEqual(sum(rec["games"] for rec in wide["levels"]),
                         sum(rec["games"] for rec in state["levels"]) + 2)


class TheDeityDetail(unittest.TestCase):
    def setUp(self):
        self.focus = live_status.status(ROWS, since="2026-11-26", genes_section=None)["focus"]

    def test_record_par_and_interval(self):
        record = self.focus["record"]
        self.assertEqual((record["wins"], record["games"]), (1, 5))
        self.assertAlmostEqual(record["par"], 1 / 6, places=4)
        low, high = record["interval"]
        self.assertLess(low, 0.2)
        self.assertGreater(high, 0.2)
        self.assertEqual(record["verdict"], "par within interval")

    def test_losses_by_cause(self):
        self.assertEqual(dict(map(tuple, self.focus["losses"])),
                         {"rival Science": 1, "rival Culture": 1, "eliminated": 1, "conceded": 1})

    def test_by_day_uses_the_day_the_game_ended(self):
        self.assertEqual([(day["day"], day["wins"], day["games"]) for day in self.focus["by_day"]],
                         [("2026-11-26", 1, 4), ("2026-11-27", 0, 1)])

    def test_turns_and_score_ratios(self):
        self.assertEqual(self.focus["turns"]["rival Science wins"]["p50"], 186)
        self.assertEqual(self.focus["turns"]["our eliminations"]["p50"], 90)
        self.assertEqual(self.focus["turns"]["our Religious wins"]["n"], 1)
        self.assertAlmostEqual(self.focus["score_ratio"]["wins"]["p50"], 0.6)
        self.assertAlmostEqual(self.focus["score_ratio"]["losses"]["p50"], 0.25)

    def test_diplomatic_split_when_the_settings_are_read(self):
        settings = {"civvis-t8-20261126T000000Z": False, "civvis-t8-20261126T010000Z": False,
                    "civvis-t8-20261126T020000Z": True}
        focus = live_status.status(ROWS, since="2026-11-26", victory_settings=settings,
                                   genes_section=None)["focus"]
        self.assertEqual((focus["diplomatic"]["off"]["wins"], focus["diplomatic"]["off"]["games"]), (1, 2))
        self.assertEqual(focus["diplomatic"]["on"]["games"], 1)
        self.assertEqual(focus["diplomatic"]["unknown"], 2)


#: Nine Deity games in three lanes and one with no lane on its row, and a
#: Prince game the Deity detail must leave out:
#: - science: Greece won at the World Congress and lost one to a rival's
#:   Science victory; Rome was eliminated.
#: - religious: Russia won on Religion; Mali was eliminated once and lost
#:   twice to a rival's Science victory.
#: - culture: Rome lost one. One civilization, so the lane is not split.
LANE_ROWS = [
    run("civvis-t7-20261126T000000Z", "win", utc="2026-11-26T01:00:00Z", victory="VICTORY_DIPLOMATIC",
        target="science", civ="CIVILIZATION_GREECE"),
    run("civvis-t7-20261126T010000Z", "rival_victory", utc="2026-11-26T02:00:00Z", victory="VICTORY_TECHNOLOGY",
        target="science", civ="CIVILIZATION_GREECE"),
    run("civvis-t7-20261126T020000Z", "defeat", utc="2026-11-26T03:00:00Z", target="science",
        civ="CIVILIZATION_ROME"),
    run("civvis-t8-20261126T030000Z", "win", utc="2026-11-26T04:00:00Z", victory="VICTORY_RELIGIOUS",
        civ="CIVILIZATION_RUSSIA"),
    run("civvis-t8-20261126T040000Z", "defeat", utc="2026-11-26T05:00:00Z", civ="CIVILIZATION_MALI"),
    run("civvis-t8-20261126T050000Z", "rival_victory", utc="2026-11-26T06:00:00Z", victory="VICTORY_TECHNOLOGY",
        civ="CIVILIZATION_MALI"),
    run("civvis-t8-20261126T060000Z", "rival_victory", utc="2026-11-26T07:00:00Z", victory="VICTORY_TECHNOLOGY",
        civ="CIVILIZATION_MALI"),
    run("civvis-t7-20261126T070000Z", "rival_victory", utc="2026-11-26T08:00:00Z", victory="VICTORY_TECHNOLOGY",
        target="culture"),
    run("civvis-t7-20261126T080000Z", "rival_victory", utc="2026-11-26T09:00:00Z", victory="VICTORY_CULTURE",
        target=None, civ="CIVILIZATION_GRAN_COLOMBIA"),
    run("civvis-t7-20261126T090000Z", "win", utc="2026-11-26T10:00:00Z", difficulty=PRINCE,
        victory="VICTORY_TECHNOLOGY", target="science", civ="CIVILIZATION_KOREA"),
]


class Lanes(unittest.TestCase):
    """The level's record by the lane the seat was assigned and, inside a
    lane, by the civilization that played it."""

    def setUp(self):
        self.focus = live_status.status(LANE_ROWS, since=None, genes_section=None)["focus"]
        self.lanes = {lane["lane"]: lane for lane in self.focus["by_lane"]}

    def test_lanes_are_listed_by_games_and_add_up_to_the_level(self):
        self.assertEqual([lane["lane"] for lane in self.focus["by_lane"]],
                         ["religious", "science", "culture", "unassigned"])
        self.assertEqual(sum(lane["games"] for lane in self.focus["by_lane"]), self.focus["record"]["games"])
        self.assertEqual(sum(lane["wins"] for lane in self.focus["by_lane"]), self.focus["record"]["wins"])
        self.assertEqual(self.focus["record"]["games"], 9, "the Prince game is another level's")

    def test_a_lane_is_the_assignment_not_the_victory_that_ended_the_game(self):
        science = self.lanes["science"]
        self.assertEqual((science["wins"], science["games"], science["eliminated"]), (1, 3, 1))
        self.assertEqual(science["wins_by_victory"], [["Diplomatic", 1]])
        religious = self.lanes["religious"]
        self.assertEqual((religious["wins"], religious["games"], religious["eliminated"]), (1, 4, 1))
        self.assertEqual(religious["wins_by_victory"], [["Religious", 1]])
        self.assertEqual(self.lanes["culture"]["wins_by_victory"], [])

    def test_civilizations_inside_a_lane(self):
        religious = [(civ["civ"], civ["wins"], civ["games"], civ["eliminated"])
                     for civ in self.lanes["religious"]["by_civ"]]
        self.assertEqual(religious, [("Mali", 0, 3, 1), ("Russia", 1, 1, 0)])
        science = [(civ["civ"], civ["wins"], civ["games"], civ["eliminated"])
                   for civ in self.lanes["science"]["by_civ"]]
        self.assertEqual(science, [("Greece", 1, 2, 0), ("Rome", 0, 1, 1)])
        self.assertEqual(self.lanes["religious"]["by_civ"][0]["interval"][0], 0.0)
        self.assertEqual(self.lanes["unassigned"]["by_civ"][0]["civ"], "Gran Colombia")
        self.assertEqual(live_status.civ_name({}), "unknown")

    def test_each_lane_is_split_by_the_diplomatic_setting_when_it_is_read(self):
        self.assertNotIn("diplomatic", self.lanes["science"])
        settings = {"civvis-t7-20261126T000000Z": True, "civvis-t7-20261126T010000Z": False,
                    "civvis-t7-20261126T020000Z": False, "civvis-t8-20261126T030000Z": False,
                    "civvis-t8-20261126T040000Z": None}
        focus = live_status.status(LANE_ROWS, since=None, victory_settings=settings,
                                   genes_section=None)["focus"]
        lanes = {lane["lane"]: lane["diplomatic"] for lane in focus["by_lane"]}
        self.assertEqual((lanes["science"]["on"]["wins"], lanes["science"]["on"]["games"]), (1, 1))
        self.assertEqual((lanes["science"]["off"]["wins"], lanes["science"]["off"]["games"]), (0, 2))
        self.assertEqual((lanes["religious"]["off"]["wins"], lanes["religious"]["off"]["games"]), (1, 1))
        self.assertEqual(lanes["religious"]["on"]["games"], 0)

    def test_both_renderers_print_the_lanes_and_split_only_a_lane_of_several_civilizations(self):
        state = live_status.status(LANE_ROWS, since=None, genes_section=None)
        state["source"] = "test"
        text = live_status.text(state)
        self.assertIn("by lane the seat was assigned", text)
        self.assertRegex(text, r"science\s+1/3\s+33%.*eliminated 1\s+\(Diplomatic 1\)")
        self.assertRegex(text, r"religious / Mali\s+0/3\s+0%.*eliminated 1")
        self.assertNotIn("culture / Rome", text)
        markdown = live_status.markdown(state)
        self.assertIn("| religious | 1 / 4 | 25% |", markdown)
        self.assertIn("| religious | Mali | 0 / 3 | 0% |", markdown)
        self.assertNotIn("| culture | Rome |", markdown)


class Helpers(unittest.TestCase):
    def test_percentiles_interpolate(self):
        self.assertEqual(live_status.percentiles([1, 2, 3, 4, 5])["p50"], 3)
        self.assertEqual(live_status.percentiles([10, 20])["p25"], 12.5)
        self.assertIsNone(live_status.percentiles([]))

    def test_wilson_matches_the_tournaments_page(self):
        import tournaments_page
        for wins, games in ((0, 10), (46, 245), (10, 10)):
            low, high = live_status.wilson(wins, games)
            self.assertEqual([round(100 * low), round(100 * high)], tournaments_page.wilson(wins, games))

    def test_seat_victories_reads_only_the_seat_event(self):
        lines = [{"kind": "loaded"}, {"kind": "seat", "victories": {"diplomatic": False, "technology": True}}]
        blob = gzip.compress("\n".join(json.dumps(line) for line in lines).encode() + b"\n")
        self.assertEqual(live_status.seat_victories(blob), {"diplomatic": False, "technology": True})
        self.assertIsNone(live_status.seat_victories(gzip.compress(b'{"kind": "turn"}\n')))

    def test_last_seat_without_a_newline_needs_a_complete_gzip_member(self):
        blob = gzip.compress(b'{"kind":"seat","victories":{"religious":false}}')
        self.assertEqual(live_status.seat_victories(blob), {"religious": False})
        self.assertIsNone(live_status.seat_victories(blob[:-1]))


class Throughput(unittest.TestCase):
    def test_idle_share_is_the_gap_between_timed_launches(self):
        rows = [
            run("civvis-20261126T000000Z", "win", utc="2026-11-26T01:00:00Z", seconds=3600),
            run("civvis-20261126T020000Z", "rival_victory", utc="2026-11-26T03:00:00Z", seconds=3600),
            run("civvis-20261126T030000Z", "unfinished", utc="2026-11-26T03:30:00Z", seconds=1800),
        ]
        out = live_status.throughput(rows, None, None)
        # Busy 00-01, 02-03:30 of a 00:00-03:30 span: idle 1 h of 3.5 h.
        self.assertAlmostEqual(out["idle_share"], 1 / 3.5, places=3)
        self.assertEqual(out["finished_per_day"], [["2026-11-26", 2]])


REGISTRY = """
pub const GENES: &[Gene] = &[
    Gene { tag: "alpha", field: "alpha", kind: Kind::OptIn, enable: AdvancedAi::enable_alpha, disable: AdvancedAi::disable_alpha },
    Gene { tag: "beta", field: "beta", kind: Kind::OptIn, enable: AdvancedAi::enable_beta, disable: AdvancedAi::disable_beta },
    Gene { tag: "gamma", field: "gamma", kind: Kind::OptIn, enable: AdvancedAi::enable_gamma, disable: AdvancedAi::disable_gamma },
    Gene { tag: "delta", field: "delta", kind: Kind::Repair(Axis::Economy), enable: AdvancedAi::enable_delta, disable: AdvancedAi::disable_delta },
    Gene { tag: "host", field: "host", kind: Kind::HostOnly, enable: AdvancedAi::enable_host, disable: AdvancedAi::disable_host },
];
"""


class GeneBacklog(unittest.TestCase):
    def backlog(self, force="beta,delta,alpha\n", played=None):
        ledger = {"rules": {"deployment_genome": ["alpha"]}}
        return live_status.gene_backlog(REGISTRY, ledger, force, played)

    def test_counts(self):
        out = self.backlog()
        self.assertEqual(out["registry_rows"], 5)
        self.assertEqual(out["kinds"], {"OptIn": 3, "Repair": 1, "HostOnly": 1})
        self.assertEqual(out["default_on"], 1)
        self.assertEqual(out["force_file"]["tags"], 3)
        self.assertEqual(out["force_file"]["opt_ins_it_adds"], 1)
        self.assertEqual(out["force_file"]["already_default_on"], 1)
        self.assertEqual(out["force_file"]["held_live_rows_it_restores"], 1)
        # gamma is neither on by default nor forced.
        self.assertEqual(out["opt_in_not_armed"], 1)
        # alpha (ledger), host (host-only), but not delta (a repair the ledger holds off).
        self.assertEqual(out["live_seat_default"], 2)

    def test_what_a_game_played_wins_over_the_file(self):
        out = self.backlog(played={"tag": "civvis-x", "utc": "", "forced": ["gamma", "delta"]})
        self.assertEqual(out["played"]["vs_force_file"], {"only_in_game": ["gamma"], "only_in_file": ["alpha", "beta"]})
        self.assertEqual(out["opt_in_not_armed"], 1)  # beta is not armed once the game says so

    def test_a_lane_file_is_counted_beside_the_force_file(self):
        ledger = {"rules": {"deployment_genome": ["alpha"]}}
        out = live_status.gene_backlog(REGISTRY, ledger, "beta\n", None,
                                       {"science": "# a note\nbeta\ngamma  # why\nalpha\nnope\n"})
        self.assertEqual(out["lane_force"], {"science": {"tags": 4, "in_force_file": 1,
                                                         "already_default_on": 1, "unknown": ["nope"]}})
        self.assertNotIn("lane_force", self.backlog(), "no lane files, no key")
        self.assertEqual(out["force_file"], self.backlog("beta\n")["force_file"], "the force file's counts stand")

    def test_the_gene_section_prints_the_lane_file_and_what_a_game_took_from_it(self):
        with tempfile.TemporaryDirectory() as root:
            path, runs = Path(root) / "results.jsonl", Path(root) / "runs"
            rows = [run("civvis-t8-20261128T000000Z", "rival_victory", utc="2026-11-28T03:00:00Z",
                        victory="VICTORY_TECHNOLOGY", target="science")]
            path.write_text("".join(json.dumps(row) + "\n" for row in rows))
            (runs / rows[0]["tag"]).mkdir(parents=True)
            (runs / rows[0]["tag"] / "summary.json").write_text(json.dumps({
                "forced": ["beta"], "lane_forced": ["gamma", "research-tier-premium"],
                "victory_target": "science", "genome_treatments": {"forced": ["beta", "gamma"]}}))
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer):
                live_status.main(["--ledger", str(path), "--since", "all", "--runs", str(runs)])
        said = buffer.getvalue()
        import lane_force  # noqa: PLC0415 - the lane files' reader, beside this test

        import silent_genes  # noqa: PLC0415 - what the section's warning is made of

        for parent, children in silent_genes.silent(silent_genes.armed_tags(live_status.REPO)).items():
            self.assertIn(f"armed and can never act, because {parent} is off: {', '.join(children)} ", said)
        listed = len(lane_force.read("science"))
        self.assertIn(f"  deploy/lane-force-on/science.txt: {listed} tags for a seat assigned the science lane, "
                      "on top of the force-on list; ", said)
        self.assertIn("1 tags forced at launch + 2 from deploy/lane-force-on/science.txt (2 of them not already on)",
                      said)

    def test_played_genome_skips_summaries_without_the_lists(self):
        with tempfile.TemporaryDirectory() as root:
            runs = Path(root)
            for tag, body in (("civvis-new", {"partial": True}), ("civvis-old", {"forced": ["beta"]})):
                (runs / tag).mkdir()
                (runs / tag / "summary.json").write_text(json.dumps(body))
            rows = [run("civvis-new", "win", utc="2026-11-26T02:00:00Z"),
                    run("civvis-old", "win", utc="2026-11-26T01:00:00Z")]
            played = live_status.played_genome(runs, None, runs, rows)
        self.assertEqual((played["tag"], played["forced"]), ("civvis-old", ["beta"]))


class FromALedgerTree(unittest.TestCase):
    """The ref path `beta/publish.sh` uses: results, run summaries and seat
    events all read out of one commit, as the ledger branch lays them out."""

    def test_victory_settings_use_cached_counted_seats_only_within_the_requested_window(self):
        from unittest.mock import patch

        with tempfile.TemporaryDirectory() as root:
            ledger = Path(root) / "results.jsonl"
            ledger.write_text("".join(json.dumps(row) + "\n" for row in ROWS))
            folder = Path(root) / "runs"
            # Two of four selected games have seat readbacks. The first
            # game's winning seat was observed on a resume.
            for row, value in ((ROWS[1], False), (ROWS[2], True)):
                directory = folder / row["tag"]
                directory.mkdir(parents=True)
                (directory / "summary.json").write_text(json.dumps({
                    "victories_off": [] if not value else ["diplomatic"],
                    "seat": {"victories": {"diplomatic": value}}}))
                (directory / "events.jsonl.gz").write_bytes(b"unneeded")
            output = io.StringIO()
            with patch.object(live_status, "seat_event", side_effect=AssertionError("read log")), \
                    patch.object(live_status, "diplomatic_settings", wraps=live_status.diplomatic_settings) as read, \
                    contextlib.redirect_stdout(output):
                live_status.main(["--ledger", str(ledger), "--runs", str(folder), "--raw-summaries", "0",
                                  "--no-genes", "--json", "--tag", "civvis-t8-20261126T0"])
            focus = json.loads(output.getvalue())["focus"]
            # Nobody has to ask for the split: the level's one number hides it.
            self.assertEqual(focus["diplomatic"]["off"]["wins"], 1)
            self.assertEqual(focus["diplomatic"]["on"]["games"], 1)
            self.assertEqual(focus["diplomatic"]["unknown"], 2)
            self.assertEqual([key for call in read.call_args_list for key in call.args[3]],
                             [ROWS[3]["tag"], ROWS[4]["tag"]])

    def test_the_diplomatic_split_stands_under_the_headline_unless_left_out(self):
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            directory = folder / ROWS[1]["tag"]
            directory.mkdir()
            (directory / "summary.json").write_text(json.dumps({"seat": {"victories": {"diplomatic": False}}}))
            ledger = folder / "results.jsonl"
            ledger.write_text("".join(json.dumps(row) + "\n" for row in ROWS))
            args = ["--ledger", str(ledger), "--runs", str(folder), "--raw-summaries", "0", "--no-genes",
                    "--since", "all"]
            printed = {}
            for extra in ((), ("--no-victory-settings",)):
                output = io.StringIO()
                with contextlib.redirect_stdout(output):
                    self.assertEqual(live_status.main([*args, *extra]), 0)
                printed[extra] = output.getvalue().splitlines()
        lines = printed[()]
        headline = next(i for i, line in enumerate(lines) if line.startswith("Lv 8 Deity: "))
        self.assertTrue(lines[headline + 1].startswith("  Diplomatic victory off: 1/1 = "), lines[headline + 1])
        self.assertFalse([line for line in printed[("--no-victory-settings",)] if "Diplomatic victory off:" in line])

    def test_only_a_recorded_empty_mod_list_confirms_the_stock_field(self):
        for value in (None, {}, "", 0, False, [False], [" "], ["ai-mod", None]):
            self.assertIsNone(live_status.opponent_kind({"rival_mods": value}))
        self.assertIsNone(live_status.opponent_kind({}))
        self.assertEqual(live_status.opponent_kind({"rival_mods": []}), "stock")
        self.assertEqual(live_status.opponent_kind({"rival_mods": ["ai-mod"]}), "modded")

    def test_opponent_and_switch_are_read_together_and_reconcile_to_the_site(self):
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            selected = ROWS[:5]
            for row, mods, switch in ((ROWS[1], [], False), (ROWS[2], ["mod"], False),
                                      (ROWS[3], [], None), (ROWS[4], None, True)):
                path = folder / row["tag"]
                path.mkdir()
                seat = {"kind": "seat", "victories": {"diplomatic": switch}}
                if mods is not None:
                    seat["rival_mods"] = mods
                if row is ROWS[2]:
                    blob = json.dumps({"kind": "turn", "rival_mods": []}) + "\n" + json.dumps(seat) + "\n"
                    (path / "events.jsonl.gz").write_bytes(gzip.compress(blob.encode()))
                else:
                    # The requested mods at the top level are never evidence.
                    (path / "summary.json").write_text(json.dumps({"rival_mods": [], "seat": seat}))
            ledger = folder / "results.jsonl"
            ledger.write_text("".join(json.dumps(r) + "\n" for r in selected))
            args = ["--ledger", str(ledger), "--runs", str(folder), "--raw-summaries", "0", "--no-genes",
                    "--victory-settings", "--json"]
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                self.assertEqual(live_status.main(args), 0)
            state = json.loads(output.getvalue())
            focus = state["focus"]
            cells = {(r["opponents"], r["diplomatic"]): r for r in focus["by_opponent"]}
            self.assertEqual(sum(r["games"] for r in cells.values()), focus["record"]["games"])
            self.assertEqual(sum(r["wins"] for r in cells.values()), focus["record"]["wins"])
            self.assertEqual(cells["stock", "off"]["wins"], 1)
            self.assertEqual(cells["modded", "off"]["rival_science"], 1)
            self.assertEqual(cells["stock", "unknown"]["eliminated"], 1)
            self.assertEqual(cells["unknown", "on"]["games"], 1)
            self.assertIn("stock    Diplomatic off", live_status.text(state))
            self.assertIn("| modded | off | 0 / 1 |", live_status.markdown(state))

    def test_the_report_names_the_ai_each_game_was_played_against(self):
        """By level and by registry name, from the seat's readback; a game
        whose opponent was not read is counted as such, never as stock."""
        from civ6_control import rival_mods
        rhai = rival_mods.REGISTRY["rhai-5"].mod_id
        seats = {ROWS[1]["tag"]: [], ROWS[2]["tag"]: [rhai.upper()], ROWS[3]["tag"]: ["some-other-id"]}
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            for tag, mods in seats.items():
                (folder / tag).mkdir()
                # The mods the launcher asked for are never evidence of what was played.
                (folder / tag / "summary.json").write_text(json.dumps(
                    {"rival_mods": ["real-strategy"], "seat": {"kind": "seat", "rival_mods": mods}}))
            read = lambda at: live_status.game_summaries(folder, None, folder, at)  # noqa: E731
            state = live_status.status(ROWS, since=None, genes_section=None, read_opponents=read)
            state["source"] = "test"
        rows = {row["opponent"]: row for row in state["opponents"]["rows"]}
        self.assertEqual(set(rows), {"stock", "rhai-5", "some-other-id", "not read"})
        self.assertEqual(list(rows)[-1], "not read")
        self.assertEqual(sum(row["games"] for row in rows.values()), state["counting"]["games"])
        self.assertEqual(sum(row["wins"] for row in rows.values()), sum(lv["wins"] for lv in state["levels"]))
        self.assertIn("Record by the AI the seat played", live_status.text(state))
        self.assertIn("| rival AI |", live_status.markdown(state))
        # Without a reader the section is absent, not empty.
        self.assertNotIn("opponents", live_status.status(ROWS, since=None, genes_section=None))

    def test_a_silent_host_opens_the_report_with_its_reason(self):
        rows = [{"utc": "2026-12-17T01:42:09Z"}, {"utc": "2026-12-16T23:00:00Z"}, {}]
        at = lambda day, hour: dt.datetime(2026, 12, day, hour, tzinfo=dt.timezone.utc)  # noqa: E731
        self.assertIsNone(live_status.quiet_line(rows, at(17, 4)))
        self.assertIsNone(live_status.quiet_line([], at(17, 4)))
        said = live_status.quiet_line(rows, at(19, 13), "its screen is locked; unlock it")
        self.assertEqual(said, "⛔ NO LIVE GAME HAS ENDED FOR 59.3 h (the last at 2026-12-17T01:42Z): "
                               "its screen is locked; unlock it")

    def test_a_silent_ladder_names_the_test_game_that_was_filed_since(self):
        """2026-12-24: seven quiet hours read as a stopped computer. It was
        playing Single Player test games, which add no row to the results."""
        rows = [{"utc": "2026-12-24T03:17:11Z", "tag": "civvis-20261224T030320Z"}]
        at = lambda hour, minute=0: dt.datetime(2026, 12, 24, hour, minute, tzinfo=dt.timezone.utc)  # noqa: E731
        quiet = "⛔ NO LIVE GAME HAS ENDED FOR 6.7 h (the last at 2026-12-24T03:17Z)"
        said = lambda *filed: live_status.quiet_line(rows, at(10), None, filed or None)  # noqa: E731
        self.assertEqual(said(at(8, 45), "solo-20261224T083032Z"),
                         f"{quiet}; solo-20261224T083032Z was filed 2026-12-24T08:45Z and is not counted here, "
                         "so a computer may be busy with test games")
        # An older entry, the last counted game itself, or no entry says nothing more.
        self.assertEqual(said(at(3), "solo-20261224T025000Z"), quiet)
        self.assertEqual(said(at(3, 20), "civvis-20261224T030320Z"), quiet)
        self.assertEqual(said(), quiet)

    def test_the_newest_filed_run_is_read_from_the_ledger_commit(self):
        with tempfile.TemporaryDirectory() as folder:
            repo = Path(folder)
            git = lambda *args: subprocess.run(  # noqa: E731
                ["git", "-C", folder, "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args],
                check=True, capture_output=True, env={**os.environ, "GIT_COMMITTER_DATE": "2026-12-24T08:45:21Z"})
            git("init", "-q")
            git("commit", "-q", "--allow-empty", "-m", "ledger: solo-20261224T083032Z")
            self.assertEqual(live_status.newest_filed(repo, "HEAD"),
                             (dt.datetime(2026, 12, 24, 8, 45, 21, tzinfo=dt.timezone.utc), "solo-20261224T083032Z"))
            git("commit", "-q", "--allow-empty", "-m", "Compact the ledger")
            self.assertIsNone(live_status.newest_filed(repo, "HEAD"))
            self.assertIsNone(live_status.newest_filed(repo, "no-such-ref"))
            self.assertIsNone(live_status.newest_filed(repo, None))

    def test_an_idle_live_screen_is_the_first_thing_said(self):
        """The screen compared nothing for a day and only a supervisor's log
        said so. Said before the win rates, with the reason the game recorded."""
        def state(*summaries):
            tags = [f"civvis-20261201T0{n}0000Z" for n in range(len(summaries))]
            made = [dict(ROWS[1], tag=tag, game=tag, utc=f"2026-12-01T0{n}:30:00Z") for n, tag in enumerate(tags)]
            by_key = {row["tag"]: summary for row, summary in zip(made, summaries)}
            found = live_status.status(made, since=None, genes_section=None,
                                       read_opponents=lambda at: {"by_key": by_key})
            found["source"] = "test"
            return found
        reason = "it is on this host's force list"
        found = state({"screen_gene": "a-rule", "screen_arm": "on"},
                      {"screen_arms": {"a-rule": "off", "b-rule": "on"}, "screen_gene": "a-rule", "screen_arm": "off"},
                      {"screen_idle": {"c-rule": reason}}, {})
        self.assertEqual(found["live_screen"], {
            "games": 4, "undealt": 2, "idle": {"c-rule": reason},
            "rules": {"a-rule": {"on": 1, "off": 1}, "b-rule": {"on": 1, "off": 0}}})
        said = live_status.text(found)
        self.assertLess(said.index("LIVE SCREEN SLOT IDLE: 2 of the newest 4 games"), said.index("Win rate by level"))
        self.assertIn(f"LIVE SCREEN SLOT IDLE: c-rule is dealt to no game: {reason}", said)
        self.assertNotIn("IDLE", live_status.text(state({"screen_gene": "a-rule", "screen_arm": "on"})))
        self.assertNotIn("live_screen", live_status.status(ROWS, since=None, genes_section=None))

    def test_games_that_did_not_play_main_are_called_out(self):
        """2026-12-23: for a day the only computer playing ran private builds,
        and a merged fix was taken as tested. Said before the win rates."""
        on = dt.datetime(2026, 12, 1, tzinfo=dt.timezone.utc)
        commits = {"a" * 40: on, "b" * 40: on - dt.timedelta(hours=live_status.STALE_BUILD_HOURS + 1)}

        def state(*builds, known=commits):
            tags = [f"civvis-20261201T0{n}0000Z" for n in range(len(builds))]
            made = [dict(ROWS[1], tag=tag, game=tag, utc=f"2026-12-01T0{n}:30:00Z") for n, tag in enumerate(tags)]
            by_key = {tag: {"decider_revisions": [build] if build else None} for tag, build in zip(tags, builds)}
            found = live_status.status(made, since=None, genes_section=None, commits=known,
                                       read_opponents=lambda at: {"by_key": by_key})
            found["source"] = "test"
            return found
        found = state("a" * 40, "b" * 40, "c" * 40, "c" * 40, None)
        self.assertEqual(found["live_builds"], {
            "games": 4, "not_on_main": 2, "private": {"cccccccccc": 2}, "stale": 1})
        said = live_status.text(found)
        self.assertLess(said.index("LIVE GAMES NOT PLAYED BY MAIN: 2 of the newest 4 games"),
                        said.index("Win rate by level"))
        self.assertIn("cccccccccc x2", said)
        self.assertIn("LIVE GAMES PLAYED BY AN OLD BUILD: 1 of the newest 4 games", said)
        self.assertNotIn("LIVE GAMES", live_status.text(state("a" * 40)))
        # A clone without `main` cannot tell, and says nothing.
        self.assertIsNone(state("c" * 40, known={})["live_builds"])
        self.assertNotIn("LIVE GAMES", live_status.text(state("c" * 40, known={})))

    def test_a_run_of_games_against_one_ai_is_called_out(self):
        """2026-12-20: the win rate by day fell at every level because the
        opponent had changed. Said only when an older game had another one."""
        def game(n, mods):
            row = dict(ROWS[1], tag=f"g{n:03}", utc=f"2026-12-{1 + n // 24:02}T{n % 24:02}:00:00Z")
            return {"key": row["tag"], "row": row, "runs": [row]}, {"seat": {"rival_mods": mods}}
        need = live_status.ONE_OPPONENT_RUN
        for older, newest, noted in ((1, need, True), (1, need - 1, False), (0, need, False)):
            made = [game(n, []) for n in range(older)] + [game(n, ["m"]) for n in range(older, older + newest)]
            found = live_status.opponents([g for g, _ in made], {g["key"]: summary for g, summary in made})
            self.assertEqual((found["latest"], found["latest_run"]), ("m", newest))
            self.assertEqual(live_status.one_opponent_note(found) is not None, noted)
        # The newest game's opponent was not read: nothing can be said of the run.
        found = live_status.opponents([g for g, _ in made], {})
        self.assertIsNone(live_status.one_opponent_note(found))

    def test_the_focus_level_is_split_by_the_ai_across_the_table(self):
        """2026-12-24: 12/52 at Deity with 23 eliminations was 3/37 against
        `rhai-5`, which made every elimination, and 9/15 against the rest."""
        def state(*played):
            made, by_key = [], {}
            for n, (mods, outcome) in enumerate(played):
                row = dict(ROWS[1], tag=f"g{n}", game=f"g{n}", utc=f"2026-12-01T0{n}:30:00Z",
                           difficulty="DIFFICULTY_DEITY", outcome=outcome)
                row.pop("victory", None)
                if outcome == "rival_victory":
                    row["victory"] = "VICTORY_TECHNOLOGY"
                made.append(row)
                by_key[row["tag"]] = {"seat": {"rival_mods": mods}}
            found = live_status.status(made, since=None, genes_section=None, any_setup=True,
                                       read_opponents=lambda at: {"by_key": by_key})
            found["source"] = "test"
            return found
        mixed = state((["rhai-5"], "defeat"), (["rhai-5"], "defeat"), (["rhai-5"], "rival_victory"),
                      ([], "win"), ([], "win"))
        rows = live_status.level_by_opponent(mixed["opponents"], 8)
        self.assertEqual([(row["opponent"], row["wins"], row["games"], row["losses"]) for row in rows],
                         [("rhai-5", 0, 3, [["eliminated", 2], ["rival Science", 1]]), ("stock", 2, 2, [])])
        self.assertEqual(sum(row["games"] for row in rows), mixed["focus"]["record"]["games"])
        for said in (live_status.text(mixed), live_status.markdown(mixed)):
            self.assertIn("eliminated 2, rival Science 1", said)
            self.assertIn("no losses", said)
        # One opponent only: the level's own line already says it.
        alone = state((["rhai-5"], "defeat"), (["rhai-5"], "win"))
        self.assertEqual(live_status.level_by_opponent(alone["opponents"], 8), [])
        self.assertNotIn("across the table", live_status.text(alone) + live_status.markdown(alone))
        self.assertEqual(live_status.level_by_opponent(None, 8), [])

    def test_summaries_a_filtered_clone_lacks_are_fetched_in_one_request(self):
        import subprocess
        with tempfile.TemporaryDirectory() as root:
            host, clone = Path(root) / "host", Path(root) / "clone"
            host.mkdir()
            git = ["git", "-C", str(host), "-c", "user.name=t", "-c", "user.email=noreply@anthropic.com"]
            subprocess.run(git[:3] + ["init", "-q"], check=True)
            for key in ("uploadpack.allowFilter", "uploadpack.allowAnySHA1InWant"):
                subprocess.run(git[:3] + ["config", key, "true"], check=True)
            write_runs(host / "runs", summary_files())
            subprocess.run(git + ["add", "-A"], check=True)
            subprocess.run(git + ["commit", "-q", "-m", "ledger"], check=True)
            subprocess.run(["git", "clone", "-q", "--no-checkout", "--filter=blob:none", host.as_uri(), str(clone)],
                           check=True)
            at = [game for game in live_status.games(SUMMARY_ROWS) if live_status.level(game["row"]["difficulty"]) == 8]
            # No ledger remote: nothing to ask, and nothing read.
            self.assertEqual(live_status.game_summaries(clone, "HEAD", None, at, limit=3)["source"]["read"], 0)
            subprocess.run(["git", "-C", str(clone), "config", "remote.origin-ledger.url", host.as_uri()], check=True)
            paths = [f"runs/{game['runs'][-1]['tag']}/summary.json" for game in at]
            self.assertGreater(live_status.top_up(clone, "HEAD", paths), 0)
            self.assertEqual(live_status.top_up(clone, "HEAD", paths), 0)
            self.assertEqual(live_status.game_summaries(clone, "HEAD", None, at, limit=3)["source"]["read"], 3)

    def test_stock_races_separate_the_full_victory_rules_without_changing_the_diplomatic_split(self):
        enabled = dict(conquest=True, culture=True, diplomatic=True, religious=True,
                       score=True, technology=True)
        off = dict(enabled, diplomatic=False)
        both = dict(off, religious=False)
        cases = [
            (off, [], "win", "science", 1000),
            (both, [], "rival_victory", "science", 1000),
            (both, [], "defeat", "culture", 0),
            (enabled, [], "win", "science", 2000),
            (dict(off, religious=0), [], "defeat", "science", 1000),
            ({"diplomatic": False}, [], "defeat", "science", 1000),
            (both, ["rival mod"], "win", "science", 1000),
            (both, None, "win", "science", 1000),
        ]
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            rows = []
            for i, (settings, mods, outcome, target, rival) in enumerate(cases):
                tag = f"rules-{i}"
                rows.append(run(tag, outcome, utc="2026-11-26T03:00:00Z", target=target,
                                rival=rival, victory="VICTORY_TECHNOLOGY"))
                seat = {"kind": "seat", "rival_mods": mods, "victories": settings}
                path = folder / tag
                path.mkdir()
                if i == 1:
                    (path / "events.jsonl.gz").write_bytes(gzip.compress(json.dumps(seat).encode()))
                else:
                    (path / "summary.json").write_text(json.dumps({"seat": seat}))
            ledger = folder / "results.jsonl"
            ledger.write_text("".join(json.dumps(r) + "\n" for r in rows))
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                live_status.main(["--ledger", str(ledger), "--runs", str(folder), "--raw-summaries", "0",
                                  "--victory-settings", "--json", "--no-genes"])
            state = json.loads(output.getvalue())
        focus = state["focus"]
        self.assertEqual(focus["diplomatic"]["off"]["games"], 7)
        groups = focus["stock_races"]
        self.assertEqual(sum(r["games"] for r in groups), 6)
        self.assertEqual([r["disabled"] for r in groups],
                         [[], ["diplomatic"], ["diplomatic", "religious"], None])
        self.assertEqual([r["wins"] for r in groups], [1, 1, 0, 0])
        self.assertEqual(groups[-1]["games"], 2)
        both_off = groups[2]
        self.assertEqual(both_off["rival_science"], 1)
        self.assertEqual(both_off["eliminated"], 1)
        self.assertEqual(both_off["score_ratio"]["p50"], 0.5)
        self.assertEqual(both_off["score_ratio"]["n"], 1)
        self.assertEqual([row["lane"] for row in both_off["by_lane"]], ["culture", "science"])
        self.assertIn("off [diplomatic, religious]  0/2", live_status.text(state))
        self.assertIn("| diplomatic, religious | 0 / 2 |", live_status.markdown(state))

    def test_a_game_against_our_own_mod_names_the_build(self):
        from civ6_control import rival_mods
        for mod_id, name in ((rival_mods.OWN_MOD_ID, rival_mods.OWN_NAME),
                             (rival_mods.TRIAL_MOD_ID, rival_mods.TRIAL_NAME)):
            seat = {"rival_mods": [mod_id]}
            self.assertEqual(live_status.opponent_name({"seat": seat}), name)

    def test_opponent_is_the_counted_segments_own_readback(self):
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            (folder / "first").mkdir()
            (folder / "first" / "summary.json").write_text(json.dumps({
                "seat": {"rival_mods": ["mod"], "victories": {"diplomatic": False}}}))
            rows = [run("first", "win", utc="2026-11-26T03:00:00Z"),
                    run("first-cont1", "defeat", utc="2026-11-26T04:00:00Z")]
            later = {"first": {"seat": {"rival_mods": [], "victories": {"diplomatic": True}}}}
            read = live_status.game_settings
            observed = read(folder, None, folder, live_status.games(rows), later, include_opponents=True)
            self.assertEqual(observed.opponents, {"first": "modded"})
            rows[0]["outcome"] = "unfinished"
            resumed = read(folder, None, folder, live_status.games(rows), {}, include_opponents=True)
            self.assertEqual(resumed.diplomatic, {"first": False})
            self.assertEqual(resumed.opponents, {})
            self.assertEqual(resumed.disabled, {})

    def test_unknown_switch_is_never_off_and_a_later_loss_cannot_change_a_win(self):
        with tempfile.TemporaryDirectory() as root:
            folder = Path(root)
            for key, value in (("first", False), ("string", "false"), ("number", 0),
                               ("missing", None), ("fallback", None)):
                (folder / key).mkdir()
                (folder / key / "summary.json").write_text(json.dumps(
                    {"seat": {"victories": {"diplomatic": value}}}))
                (folder / key / "events.jsonl.gz").write_bytes(gzip.compress(json.dumps({
                    "kind": "seat", "victories": {"diplomatic": True} if key == "fallback" else {}
                }).encode() + b"\n"))
            self.assertEqual(live_status.diplomatic_settings(
                folder, None, folder, ["string", "number", "missing", "fallback"]), {"fallback": True})
            rows = [run("first", "win", utc="2026-11-26T03:00:00Z"),
                    run("first-cont1", "defeat", utc="2026-11-26T04:00:00Z")]
            cached = {"first": {"seat": {"victories": {"diplomatic": True}}}}
            self.assertEqual(live_status.game_settings(folder, None, folder, live_status.games(rows), cached),
                             {"first": False})
            rows[0]["outcome"] = "unfinished"
            self.assertEqual(live_status.game_settings(folder, None, folder, live_status.games(rows), {}),
                             {"first": False})

    def test_results_settings_and_the_played_list_come_from_the_ref(self):
        import subprocess
        with tempfile.TemporaryDirectory() as root:
            repo = Path(root)
            git = ["git", "-C", root, "-c", "user.name=t", "-c", "user.email=noreply@anthropic.com"]
            subprocess.run(git[:3] + ["init", "-q"], check=True)
            (repo / "results.jsonl").write_text("".join(json.dumps(row) + "\n" for row in ROWS))
            for key, diplomatic in (("civvis-t8-20261126T010000Z", False), ("civvis-t8-20261126T020000Z", True)):
                (repo / "runs" / key).mkdir(parents=True)
                events = [{"kind": "loaded"}, {"kind": "seat", "victories": {"diplomatic": diplomatic}}]
                (repo / "runs" / key / "events.jsonl.gz").write_bytes(
                    gzip.compress("".join(json.dumps(e) + "\n" for e in events).encode()))
            (repo / "runs" / "civvis-t8-20261126T030000Z").mkdir()
            (repo / "runs" / "civvis-t8-20261126T030000Z" / "summary.json").write_text(
                json.dumps({"seat": {"victories": {"diplomatic": False}}}))
            (repo / "runs" / "civvis-t8-20261127T000000Z").mkdir(parents=True)
            (repo / "runs" / "civvis-t8-20261127T000000Z" / "summary.json").write_text(
                json.dumps({"forced": ["beta", "gamma"], "genome_treatments": {"forced": ["gamma"],
                                                                                "treatments": ["a", "b"]}}))
            subprocess.run(git + ["add", "-A"], check=True)
            subprocess.run(git + ["commit", "-q", "-m", "ledger"], check=True)
            args = live_status.argparse.Namespace(ledger=None, ref="HEAD", repo=root, fetch_timeout=5)
            rows, origin = live_status.load(args)
            self.assertEqual(len(rows), len(ROWS))
            keys = [game["key"] for game in live_status.games(rows) if live_status.level(game["row"]["difficulty"]) == 8]
            settings = live_status.diplomatic_settings(repo, origin["ref"], None, keys)
            self.assertEqual(settings, {"civvis-t8-20261126T010000Z": False, "civvis-t8-20261126T020000Z": True,
                                        "civvis-t8-20261126T030000Z": False})
            played = live_status.played_genome(repo, origin["ref"], None, rows)
            self.assertEqual((played["tag"], played["forced"], played["decider_treatments"]),
                             ("civvis-t8-20261127T000000Z", ["beta", "gamma"], 2))

    def test_summaries_come_off_the_tree_for_the_newest_n_games_only(self):
        """Every game's summary is on the tree; only the newest `limit` the
        local runs directory lacks are asked for, by one cat-file batch."""
        import subprocess
        with tempfile.TemporaryDirectory() as root:
            repo = Path(root) / "ledger"
            repo.mkdir()
            git = ["git", "-C", str(repo), "-c", "user.name=t", "-c", "user.email=noreply@anthropic.com"]
            subprocess.run(git[:3] + ["init", "-q"], check=True)
            write_runs(repo / "runs", summary_files())
            subprocess.run(git + ["add", "-A"], check=True)
            subprocess.run(git + ["commit", "-q", "-m", "ledger"], check=True)
            at = [game for game in live_status.games(SUMMARY_ROWS) if live_status.level(game["row"]["difficulty"]) == 8]
            got = live_status.game_summaries(repo, "HEAD", None, at, limit=3)
            # The three newest by the day their last segment ended: H, G, F.
            self.assertEqual(sorted(got["by_key"]), ["civvis-t8-20261126T050000Z", "civvis-t8-20261126T060000Z",
                                                     "civvis-t8-20261126T070000Z"])
            self.assertEqual((got["source"]["from_ledger_tree"], got["source"]["ledger_tree_asked"],
                              got["source"]["ledger_tree_limit"]), (3, 3, 3))
            # The newest game held locally: read there, and the tree asked for the next three.
            local = write_runs(Path(root) / "runs", {"civvis-t8-20261126T070000Z": summary_files()[
                "civvis-t8-20261126T070000Z"]})
            got = live_status.game_summaries(repo, "HEAD", local, at, limit=3)
            self.assertEqual((got["source"]["from_runs"], got["source"]["from_ledger_tree"]), (1, 3))
            self.assertIn("civvis-t8-20261126T040000Z", got["by_key"])
            # A continuation's summary comes off the tree from its -cont1 too.
            got = live_status.game_summaries(repo, "HEAD", None, at, limit=100)
            self.assertEqual(got["by_key"]["civvis-t8-20261126T000000Z"]["clock_margin"]["lanes"]["religious"]
                             ["margin"], -40)
            state = live_status.status(SUMMARY_ROWS, since=None, genes_section=None,
                                       read_summaries=lambda games: live_status.game_summaries(
                                           repo, "HEAD", None, games, limit=3))
            state["source"] = "test"
            self.assertIn("3 from the ledger tree, which was asked for the newest 3 games not found locally "
                          "(at most 3: --summaries N)", live_status.text(state))


def clock(lane, *, margin, turns_short, progress, won=False):
    """A made-up summary carrying `clock_margin` in `clock_margin.py`'s shape."""
    other = "science" if lane != "science" else "religious"
    return {"victory_target": lane, "clock_margin": {
        "turn": 180, "won": won, "rival_clock": {"turns": 0.0 if not won else 30.0},
        "lanes": {lane: {"margin": margin, "turns_short": turns_short, "progress": progress},
                  other: {"margin": 999, "turns_short": 999, "progress": 0.99}}}}


def reach_board(turn, *, met, seen, public, following, own=4):
    """One reach reading, made by the producer itself (`civ6_ladder._reach_reading`)
    from a made-up board: `met` rivals, `seen` cities seen of the first,
    `public` its public count (None: unreadable), `following` of our `own`
    cities holding our religion (None: no religion founded)."""
    import civ6_ladder
    religion = "RELIGION_HOLY" if following is not None else None
    rivals = [{"cities": [{"id": i} for i in range(seen)] if n == 0 else [],
               "public_stats": {"city_count": (-1 if public is None else public) if n == 0 else 0}}
              for n in range(met)]
    cities = [{"religion": religion if following is not None and i < following else None} for i in range(own)]
    return civ6_ladder._reach_reading({"turn": turn, "rivals": rivals, "cities": cities,
                                       "founded_religion": religion})


def reach(**board):
    return {"at": {"100": reach_board(100, **board), "125": reach_board(125, **board)},
            "last": reach_board(180, **board)}


#: Eight Deity games in three lanes and a Prince game, each with the summary
#: (keyed by run tag) its run wrote:
#: - religious A: an unfinished root whose partial summary reads +99, then a
#:   `-cont1` that reached the end: the game reads the -cont1's -40.
#: - religious B (won), C (all own cities left the religion at t100), E (no
#:   religion founded, a rival's public count unreadable), and D, whose old
#:   summary carries neither field.
#: - science F (no turn estimate) and G (won).
#: - culture H: an older summary lacks the visitor counts.
SUMMARY_ROWS = [
    run("civvis-t8-20261126T000000Z", "unfinished", utc="2026-11-26T00:30:00Z"),
    run("civvis-t8-20261126T000000Z-cont1", "rival_victory", utc="2026-11-26T02:00:00Z",
        victory="VICTORY_TECHNOLOGY", game="civvis-t8-20261126T000000Z"),
    run("civvis-t8-20261126T010000Z", "win", utc="2026-11-26T03:00:00Z", victory="VICTORY_RELIGIOUS"),
    run("civvis-t8-20261126T020000Z", "rival_victory", utc="2026-11-26T04:00:00Z", victory="VICTORY_TECHNOLOGY"),
    run("civvis-t8-20261126T030000Z", "rival_victory", utc="2026-11-26T05:00:00Z", victory="VICTORY_TECHNOLOGY"),
    run("civvis-t8-20261126T040000Z", "defeat", utc="2026-11-26T06:00:00Z", turns=120),
    run("civvis-t8-20261126T050000Z", "rival_victory", utc="2026-11-26T07:00:00Z", victory="VICTORY_TECHNOLOGY",
        target="science"),
    run("civvis-t8-20261126T060000Z", "win", utc="2026-11-26T08:00:00Z", victory="VICTORY_DIPLOMATIC",
        target="science"),
    run("civvis-t8-20261126T070000Z", "rival_victory", utc="2026-11-26T09:00:00Z", victory="VICTORY_CULTURE",
        target="culture"),
    run("civvis-t7-20261126T080000Z", "win", utc="2026-11-26T10:00:00Z", difficulty=PRINCE,
        victory="VICTORY_RELIGIOUS"),
]


def summary_files():
    return {
        "civvis-t8-20261126T000000Z": clock("religious", margin=99, turns_short=1, progress=0.99),
        "civvis-t8-20261126T000000Z-cont1": {
            **clock("religious", margin=-40, turns_short=40, progress=0.4),
            "reach_marks": reach(met=3, seen=10, public=40, following=1)},
        "civvis-t8-20261126T010000Z": {
            **clock("religious", margin=30, turns_short=0, progress=1.0, won=True),
            "reach_marks": reach(met=5, seen=41, public=45, following=4)},
        "civvis-t8-20261126T020000Z": {
            **clock("religious", margin=-100, turns_short=100, progress=0.3),
            "reach_marks": reach(met=3, seen=7, public=23, following=0)},
        "civvis-t8-20261126T030000Z": {"victory_target": "religious", "forced": []},
        "civvis-t8-20261126T040000Z": {
            **clock("religious", margin=None, turns_short=None, progress=0.1),
            "reach_marks": reach(met=2, seen=4, public=None, following=None)},
        "civvis-t8-20261126T050000Z": clock("science", margin=None, turns_short=None, progress=0.2),
        "civvis-t8-20261126T060000Z": clock("science", margin=18, turns_short=0, progress=1.0, won=True),
        "civvis-t8-20261126T070000Z": {"victory_target": "culture", "clock_margin": {
            "lanes": {"religious": {"margin": 5, "turns_short": 1, "progress": 0.5}}}},
        "civvis-t7-20261126T080000Z": clock("religious", margin=500, turns_short=0, progress=1.0, won=True),
    }


def write_runs(root: Path, files: dict) -> Path:
    for tag, body in files.items():
        (root / tag).mkdir(parents=True, exist_ok=True)
        (root / tag / "summary.json").write_text(json.dumps(body))
    return root


class SummaryReadings(unittest.TestCase):
    """The clock margin and reach, read from each game's run summary."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.runs = write_runs(Path(self.tmp.name), summary_files())
        self.state = self.status()
        self.focus = self.state["focus"]
        self.clock = {lane["lane"]: lane for lane in self.focus["clock_margin"]["by_lane"]}

    def status(self, files=None, rows=SUMMARY_ROWS):
        runs = self.runs if files is None else write_runs(Path(tempfile.mkdtemp(dir=self.tmp.name)), files)
        state = live_status.status(rows, since=None, genes_section=None,
                                   read_summaries=lambda at: live_status.game_summaries(runs, None, runs, at))
        state["source"] = "test"
        return state

    def test_what_was_read_is_said(self):
        self.assertEqual(self.focus["summaries"]["games"], 8, "the Prince game is another level's")
        self.assertEqual((self.focus["summaries"]["read"], self.focus["summaries"]["from_runs"]), (8, 8))
        self.assertEqual(self.focus["summaries"]["segment"], "last")
        self.assertIsNone(self.focus["summaries"]["ledger_tree_limit"])

    def test_clock_margin_by_lane(self):
        religious = self.clock["religious"]
        self.assertEqual((religious["games"], religious["summaries"], religious["with_clock_margin"],
                          religious["carrying"]), (5, 5, 4, 4))
        self.assertEqual(religious["margin"], {"n": 3, "p25": -70.0, "p50": -40.0, "p75": -5.0})
        self.assertEqual(religious["turns_short"]["p50"], 40)
        self.assertEqual(religious["progress"], {"n": 4, "p25": 0.25, "p50": 0.35, "p75": 0.55})
        science = self.clock["science"]
        self.assertEqual((science["carrying"], science["margin"]["n"], science["margin"]["p50"]), (2, 1, 18))
        self.assertEqual(self.focus["clock_margin"]["sign"], live_status.MARGIN_SIGN)
        self.assertIn("positive, we were ahead", live_status.MARGIN_SIGN)

    def test_a_continuation_reads_its_last_segment(self):
        margins = self.clock["religious"]["margin"]
        self.assertNotIn(99, [margins["p25"], margins["p50"], margins["p75"]])
        game = next(game for game in live_status.games(SUMMARY_ROWS) if game["key"] == "civvis-t8-20261126T000000Z")
        self.assertEqual(live_status.last_segment(game)["tag"], "civvis-t8-20261126T000000Z-cont1")
        # The partial root alone (its -cont1's summary missing): the root is not the game's end.
        files = summary_files()
        del files["civvis-t8-20261126T000000Z-cont1"]
        lone = {lane["lane"]: lane for lane in self.status(files)["focus"]["clock_margin"]["by_lane"]}
        self.assertEqual(lone["religious"]["summaries"], 4)
        self.assertEqual(lone["religious"]["margin"]["n"], 2)

    def test_the_last_segment_is_the_run_that_reached_the_end(self):
        def game(*runs):
            return {"runs": [{"tag": tag, "outcome": outcome, "utc": utc} for tag, outcome, utc in runs]}

        # The ledger's shape: unfinished launches, then the one that finished.
        chain = game(("g", "unfinished", "2026-11-26T01:00:00Z"), ("g-cont1", "unfinished", "2026-11-26T02:00:00Z"),
                     ("g-cont2", "rival_victory", "2026-11-26T03:00:00Z"))
        self.assertEqual(live_status.last_segment(chain)["tag"], "g-cont2")
        # A resume after a run that finished: the later one is the game's end.
        resumed = game(("g-cont1", "rival_victory", "2026-11-26T03:00:00Z"), ("g", "abandoned", "2026-11-26T01:00:00Z"))
        self.assertEqual(live_status.last_segment(resumed)["tag"], "g-cont1")
        # An unfinished launch after the finish did not reach the end.
        after = game(("g", "unfinished", "2026-11-26T01:00:00Z"), ("g-cont1", "win", "2026-11-26T02:00:00Z"),
                     ("g-cont2", "unfinished", "2026-11-26T03:00:00Z"))
        self.assertEqual(live_status.last_segment(after)["tag"], "g-cont1")
        # Rows without an end time are ordered by their `-contN`.
        undated = game(("g", "abandoned", ""), ("g-cont2", "rival_victory", ""), ("g-cont1", "defeat", ""))
        self.assertEqual(live_status.last_segment(undated)["tag"], "g-cont2")
        self.assertEqual(live_status.segment("civvis-t8-20261126T000000Z-cont12"), 12)

    def test_a_summary_lacking_the_field_is_read_and_not_counted(self):
        files = summary_files()
        files["civvis-t8-20261126T060000Z"] = {"victory_target": "science", "partial": True}
        science = {lane["lane"]: lane for lane in self.status(files)["focus"]["clock_margin"]["by_lane"]}["science"]
        self.assertEqual((science["summaries"], science["with_clock_margin"], science["carrying"]), (2, 1, 1))
        self.assertIsNone(science["margin"])

    def test_older_summary_without_a_culture_reading(self):
        culture = self.clock["culture"]
        self.assertEqual((culture["with_clock_margin"], culture["carrying"]), (1, 0))
        self.assertRegex(live_status.text(self.state), r"culture\s+0/1\s+its summaries carry no reading")

    def test_the_culture_lane_counts_visitor_progress_without_a_forecast(self):
        files = summary_files()
        files["civvis-t8-20261126T070000Z"] = clock("culture", margin=None, turns_short=None, progress=0.4)
        state = self.status(files)
        lane = next(v for v in state["focus"]["clock_margin"]["by_lane"] if v["lane"] == "culture")
        self.assertEqual((lane["carrying"], lane["progress"]["p50"]), (1, 0.4))
        self.assertIsNone(lane["turns_short"])
        self.assertRegex(live_status.text(state), r"culture\s+1/1\s+.*0\.40")

    def test_reach(self):
        reach = self.focus["reach"]
        self.assertEqual(reach["carrying"], 4)
        self.assertEqual([lane["lane"] for lane in reach["by_lane"]], ["religious"])
        religious = reach["by_lane"][0]
        self.assertEqual(religious["rivals_met_t100"]["p50"], 3)
        self.assertEqual(religious["rival_cities_seen_share_t125"]["n"], 3)
        self.assertAlmostEqual(religious["rival_cities_seen_share_t125"]["p50"], 7 / 23, places=3)
        self.assertEqual(religious["t125_without_public_total"], 1)
        self.assertEqual((religious["own_cities_left_religion_t100"], religious["founded_t100"]), (1, 3))

    def test_no_reach_yet_says_so_and_prints_no_zeros(self):
        files = {tag: {k: v for k, v in body.items() if k != "reach_marks"} for tag, body in summary_files().items()}
        state = self.status(files)
        self.assertEqual(state["focus"]["reach"]["carrying"], 0)
        text = live_status.text(state)
        self.assertIn("    no summary carries reach_marks yet", text)
        self.assertNotIn("rivals met at t100", text)
        self.assertIn("Reach (`reach_marks`): no summary carries reach_marks yet.", live_status.markdown(state))

    def test_both_renderers(self):
        text = live_status.text(self.state)
        self.assertIn("from each game's last run summary (the run that reached the end; 8 of 8", text)
        self.assertIn(live_status.MARGIN_SIGN, text)
        self.assertRegex(text, r"religious\s+4/5\s+-40 \(-70\.\.-5\)\s+3\s+40 \(20\.\.70\)\s+3\s+0\.35 \(0\.25\.\.0\.55\)")
        self.assertRegex(text, r"religious\s+4 games carry it; rivals met at t100: median 3 \(3\.\.4\), n=4; "
                               r"rival cities seen at t125: median 30% \(28%\.\.61%\) of the public total, n=3 "
                               r"\(1 without a total\); .* in 1 of 3 founded-religion games")
        markdown = live_status.markdown(self.state)
        self.assertIn("| religious | 4 / 5 | -40 (-70..-5) | 3 | 40 (20..70) | 3 | 0.35 (0.25..0.55) |", markdown)
        self.assertIn("| culture | 0 / 1 | - | 0 | - | 0 | - |", markdown)
        self.assertIn("| religious | 4 | 3 (3..4) | 30% (28%..61%) (3; 1) | 1 of 3 |", markdown)

    def test_without_summaries_one_line_and_the_rest_unchanged(self):
        bare = live_status.status(SUMMARY_ROWS, since=None, genes_section=None)
        bare["source"] = "test"
        for key in ("summaries", "clock_margin", "reach"):
            self.assertNotIn(key, bare["focus"])
        for render in (live_status.text, live_status.markdown):
            lines = [line for line in render(bare).splitlines() if "clock margin" in line.lower()]
            self.assertEqual(len(lines), 1, render)
            self.assertIn("not read (they come from run summaries: --runs DIR", lines[0])
        # A source that holds none of the games says where it looked, in one line.
        empty = Path(tempfile.mkdtemp(dir=self.tmp.name))
        state = live_status.status(SUMMARY_ROWS, since=None, genes_section=None,
                                   read_summaries=lambda at: live_status.game_summaries(empty, None, empty, at))
        self.assertEqual(state["focus"]["summaries"]["read"], 0)
        self.assertNotIn("clock_margin", state["focus"])
        lines = [line for line in live_status.text(state).splitlines() if "clock margin" in line]
        self.assertEqual(len(lines), 1)
        self.assertIn(f"no run summary of the 8 games was found (0 from {empty}", lines[0])

    def test_existing_keys_are_untouched(self):
        bare = live_status.status(SUMMARY_ROWS, since=None, genes_section=None)
        bare["source"] = "test"
        self.assertEqual(set(self.state) - {"focus"}, set(bare) - {"focus"})
        self.assertEqual(set(self.focus) - set(bare["focus"]), {"summaries", "clock_margin", "clock_losses", "reach"})
        for key, value in bare["focus"].items():
            self.assertEqual(self.focus[key], value, key)
        for key in set(bare) - {"focus"}:
            self.assertEqual(self.state[key], bare[key], key)

    def test_main_reads_runs(self):
        path = Path(self.tmp.name) / "results.jsonl"
        path.write_text("".join(json.dumps(row) + "\n" for row in SUMMARY_ROWS))
        for extra, present in (([], False), (["--runs", str(self.runs)], True)):
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer):
                live_status.main(["--ledger", str(path), "--since", "all", "--no-genes", "--json", *extra])
            self.assertEqual("clock_margin" in json.loads(buffer.getvalue())["focus"], present, extra)


def margin_summary(target, *, won, eliminated=False, lanes):
    """A summary carrying `clock_margin`; `lanes` maps lane to (turns short, progress)."""
    rival = 0.0 if not won else 20.0
    return {"victory_target": target, "clock_margin": {
        "won": won, "eliminated": eliminated, "turn": 180, "rival_clock": {"turns": rival},
        "lanes": {lane: {"turns_short": short, "progress": progress,
                         "margin": None if short is None else rival - short}
                  for lane, (short, progress) in lanes.items()}}}


class ClockLosses(unittest.TestCase):
    """The losses' clock margin, our best lane per game, fetched off the raw address."""

    ROWS = [run(f"civvis-t8-20261126T0{i}0000Z", outcome, utc=f"2026-11-26T0{i}:30:00Z")
            for i, outcome in enumerate(["rival_victory", "rival_victory", "defeat", "win", "rival_victory",
                                         "rival_victory"])]
    FILES = {
        # Best lane: religious, 8 short (the science lane is 40).
        "civvis-t8-20261126T000000Z": margin_summary("science", won=False,
                                                     lanes={"religious": (8, 0.9), "science": (40, 0.2)}),
        "civvis-t8-20261126T010000Z": margin_summary("religious", won=False, lanes={"religious": (15, 0.7)}),
        # Eliminated: no lane estimable, the most progress names the best lane.
        "civvis-t8-20261126T020000Z": margin_summary("religious", won=False, eliminated=True,
                                                     lanes={"religious": (None, 0.1), "diplomatic": (None, 0.3)}),
        "civvis-t8-20261126T030000Z": margin_summary("religious", won=True, lanes={"religious": (0, 1.0)}),
        "civvis-t8-20261126T040000Z": margin_summary("religious", won=False, lanes={"religious": (50, 0.2)}),
        # Written before the reading: no margin recorded, never guessed.
        "civvis-t8-20261126T050000Z": {"victory_target": "religious"},
    }

    def status(self, fetch, raw_limit=24):
        asked = []

        def counted(tag):
            asked.append(tag)
            return fetch(tag)

        state = live_status.status(self.ROWS, since=None, genes_section=None, read_summaries=lambda at: (
            live_status.game_summaries(Path("."), None, None, at, raw_limit=raw_limit, fetch=counted)))
        state["source"] = "test"
        return state, asked

    def fetch(self, tag):
        body = self.FILES.get(tag)
        return None if body is None else json.dumps(body).encode()

    def test_best_lane(self):
        best = live_status.best_lane(self.FILES["civvis-t8-20261126T000000Z"])
        self.assertEqual((best["lane"], best["turns_short"], best["margin"], best["won"]), ("religious", 8, -8, False))
        self.assertEqual(live_status.best_lane(self.FILES["civvis-t8-20261126T020000Z"])["lane"], "diplomatic")
        self.assertIsNone(live_status.best_lane(self.FILES["civvis-t8-20261126T050000Z"]))

    def test_archived_disabled_victory_cannot_be_reported_as_the_best_lane(self):
        summary = {"seat": {"victories": {"diplomatic": False}},
                   "clock_margin": {"won": False, "lanes": {
                       "diplomatic": {"turns_short": 1}, "science": {"turns_short": 40}}}}
        slim = live_status._slim(json.dumps(summary).encode())
        self.assertEqual(live_status.best_lane(slim)["lane"], "science")
        summary["seat"]["victories"]["technology"] = False
        slim = live_status._slim(json.dumps(summary).encode())
        self.assertIsNone(live_status.best_lane(slim))

    def test_the_losses(self):
        state, asked = self.status(self.fetch)
        self.assertEqual(len(asked), 6)
        c = state["focus"]["clock_losses"]
        self.assertEqual((c["summaries"], c["carrying"], c["no_margin_recorded"], c["wins"], c["losses"]),
                         (6, 5, 1, 1, 4))
        self.assertEqual(c["loss_margin"], {"n": 3, "median": -15, "mean": -24.33})
        self.assertEqual((c["losses_within_10"], c["losses_within_20"], c["losses_eliminated"]), (1, 2, 1))
        self.assertEqual(state["focus"]["summaries"]["from_raw"], 6)
        out = live_status.text(state)
        self.assertIn("5 of 6 games' summaries read carry clock_margin (1 no margin recorded)", out)
        self.assertIn("losses within 10 turns 1 of 4 (25%), within 20 turns 2 of 4 (50%); eliminated 1 of 4 (25%)", out)
        self.assertIn("at most 24: --raw-summaries N", out)
        self.assertIn("clock margin of the losses", live_status.markdown(state))
        self.assertEqual(json.loads(json.dumps(state))["focus"]["clock_losses"]["losses"], 4)

    def test_newest_n_only(self):
        state, asked = self.status(self.fetch, raw_limit=2)
        self.assertEqual(sorted(asked), ["civvis-t8-20261126T040000Z", "civvis-t8-20261126T050000Z"])
        self.assertEqual(state["focus"]["summaries"]["raw_limit"], 2)

    def test_network_down_degrades_to_not_read(self):
        def down(tag):
            raise OSError("network is unreachable")

        state, _ = self.status(down)
        self.assertNotIn("clock_losses", state["focus"])
        self.assertIn("clock margin and reach not read", live_status.text(state))
        self.assertIn("Clock margin and reach not read", live_status.markdown(state))

    def test_a_ledger_tree_is_not_fetched_from_the_raw_address(self):
        state = live_status.status(self.ROWS, since=None, genes_section=None, read_summaries=lambda at: (
            live_status.game_summaries(Path("."), None, None, at, raw_limit=0, fetch=self.fail)))
        self.assertIsNone(state["focus"]["summaries"]["raw_limit"])

    def fail(self, tag):
        raise AssertionError("fetched")


class Outputs(unittest.TestCase):
    def test_every_output_renders_from_a_file(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "results.jsonl"
            path.write_text("".join(json.dumps(row) + "\n" for row in ROWS) + "not json\n")
            for flag, check in (("--json", lambda out: json.loads(out)["focus"]["record"]["games"] == 6),
                                ("--markdown", lambda out: "| Lv 8 Deity |" in out),
                                (None, lambda out: "Lv 8 Deity: 1/6" in out)):
                buffer = io.StringIO()
                with contextlib.redirect_stdout(buffer):
                    live_status.main(["--ledger", str(path), "--since", "all", "--no-genes"]
                                     + ([flag] if flag else []))
                self.assertTrue(check(buffer.getvalue()), (flag, buffer.getvalue()[:400]))

    def test_the_real_registry_reads(self):
        """The backlog's scrape of the real registry finds rows, so an empty
        answer cannot pass for a backlog that was cleared."""
        out = live_status.gene_backlog(live_status.GENES_RS.read_text(encoding="utf-8"),
                                       json.loads(live_status.GENE_LEDGER.read_text(encoding="utf-8")),
                                       live_status.FORCE_FILE.read_text(encoding="utf-8"))
        self.assertGreater(out["registry_rows"], 100)
        self.assertGreater(out["default_on"], 0)
        self.assertEqual(out["force_file"]["unknown"], [])
        out = live_status.gene_backlog(live_status.GENES_RS.read_text(encoding="utf-8"),
                                       json.loads(live_status.GENE_LEDGER.read_text(encoding="utf-8")),
                                       live_status.FORCE_FILE.read_text(encoding="utf-8"), None,
                                       {"science": live_status.LANE_FORCE_DIR.joinpath("science.txt")
                                        .read_text(encoding="utf-8")})
        self.assertGreater(out["lane_force"]["science"]["tags"], 0)
        self.assertEqual(out["lane_force"]["science"]["unknown"], [])


class InlineLiveScreenHealth(unittest.TestCase):
    """Hermetic tests for inline `live_screen` health surfaced inside `live_status.py`."""

    @staticmethod
    def _sample_scoreboard(generated_utc: str) -> dict:
        return {
            "generated_utc": generated_utc,
            "columns": [{"key": "continents6", "games": 100, "rated": 100, "days": 30, "to": generated_utc}],
            "baseline": 4,
            "days": 30,
            "rows": [
                {"kind": "agent", "id": "jack", "name": "JackOfAllTrades", "cheat": 0, "elo": {"continents6": None}},
            ],
        }

    def test_idle_slot_and_stale_scoreboard_and_hold_render_inline_above_win_rates(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot"
            local_force = root / "local-force"
            repo_force = root / "repo-force"
            sb_file = root / "scoreboard.json"
            hold_file = root / "hold.json"

            # One active rule + one forced (idle) rule -> 1/4 active, 3 open, 1 block.
            slot_file.write_text("border-cities-wall-against-the-stronger,shooters-man-the-capital\n", encoding="utf-8")
            repo_force.write_text("shooters-man-the-capital\n", encoding="utf-8")

            now = 1_790_000_000.0
            stale_iso = dt.datetime.fromtimestamp(now - 72 * 3600, dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
            sb_file.write_text(json.dumps(self._sample_scoreboard(stale_iso)), encoding="utf-8")
            os.utime(sb_file, (now - 72 * 3600, now - 72 * 3600))
            hold_file.write_text(
                json.dumps({"owner": "hotseat-batch", "expires_epoch": now + 1800}),
                encoding="utf-8",
            )

            health = live_status.collect_live_screen_health(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                scoreboard_path=sb_file,
                hold_path=hold_file,
                environ={},
                max_scoreboard_age_s=86400,
                now=now,
            )
            self.assertIsNotNone(health)
            self.assertEqual(health["occupancy"], "1/4")
            self.assertEqual(health["open_slots"], 3)
            self.assertEqual(health["queued_orthogonal_count"], 3)
            self.assertEqual(health["scoreboard"]["status"], "stale")
            self.assertIn("hotseat-batch", health["cooldown_or_hold"])

            made = [dict(ROWS[1], tag="civvis-20261201T000000Z", game="civvis-20261201T000000Z",
                         utc="2026-12-01T00:30:00Z")]
            state = live_status.status(
                made,
                since=None,
                genes_section=None,
                read_opponents=lambda at: {"by_key": {"civvis-20261201T000000Z": {}}},
                live_screen_health=health,
            )
            state["source"] = "test"
            rendered = live_status.text(state)
            self.assertLess(rendered.index("live screen health:"), rendered.index("Win rate by level"))
            self.assertIn("LIVE SCREEN SLOT IDLE", rendered)
            self.assertIn("1/4 slots (3 open)", rendered)
            self.assertIn("3 queued orthogonal", rendered)
            self.assertIn("ready:", rendered)
            self.assertIn("scoreboard STALE (3.0d > 24.0h)", rendered)
            self.assertIn("block/cooldown:", rendered)
            self.assertIn("shooters-man-the-capital", rendered)
            self.assertIn("hotseat-batch", rendered)

    def test_full_four_of_four_slots_and_fresh_scoreboard_render_healthy_without_idle(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot"
            local_force = root / "local-force"
            repo_force = root / "repo-force"
            sb_file = root / "scoreboard.json"
            hold_file = root / "missing-hold.json"

            first_four = list(live_status.live_screen.menu())[:4]
            slot_file.write_text(",".join(first_four) + "\n", encoding="utf-8")
            repo_force.write_text("", encoding="utf-8")

            now = 1_790_000_000.0
            fresh_iso = dt.datetime.fromtimestamp(now - 1800, dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
            sb_file.write_text(json.dumps(self._sample_scoreboard(fresh_iso)), encoding="utf-8")
            os.utime(sb_file, (now - 1800, now - 1800))

            health = live_status.collect_live_screen_health(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                scoreboard_path=sb_file,
                hold_path=hold_file,
                environ={},
                max_scoreboard_age_s=86400,
                now=now,
            )
            self.assertIsNotNone(health)
            self.assertEqual(health["status"], "healthy")
            self.assertEqual(health["occupancy"], "4/4")
            self.assertEqual(health["open_slots"], 0)
            self.assertGreaterEqual(len(health["next_wave_candidates"]), 4)
            self.assertEqual(health["scoreboard"]["status"], "fresh")
            self.assertEqual(health["blocks"], [])

            state = live_status.status(ROWS, since=None, genes_section=None, live_screen_health=health)
            state["source"] = "test"
            rendered = live_status.text(state)
            self.assertIn("live screen health: HEALTHY 4/4 slots (0 open)", rendered)
            self.assertIn("4 queued orthogonal next-wave", rendered)
            self.assertIn("scoreboard fresh (30m old)", rendered)
            self.assertNotIn("block/cooldown:", rendered)
            self.assertNotIn("LIVE SCREEN SLOT IDLE", rendered)

    def test_missing_or_corrupt_files_degrade_gracefully_and_preserve_cli_contracts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            missing_slot = root / "no-slot"
            missing_sb = root / "no-sb.json"
            corrupt_sb = root / "corrupt-sb.json"
            corrupt_sb.write_text("{not valid json", encoding="utf-8")
            local_force = root / "no-local-force"
            repo_force = root / "empty-force"
            repo_force.write_text("", encoding="utf-8")

            h_missing = live_status.collect_live_screen_health(
                slot_path=missing_slot,
                local_force_path=local_force,
                repo_force_path=repo_force,
                scoreboard_path=missing_sb,
                hold_path=root / "no-hold.json",
                environ={},
            )
            self.assertIsNotNone(h_missing)
            self.assertEqual(h_missing["status"], "idle")
            self.assertEqual(h_missing["occupancy"], "0/4")
            self.assertEqual(h_missing["queued_orthogonal_count"], 4)
            self.assertEqual(h_missing["scoreboard"]["status"], "missing")

            h_corrupt = live_status.collect_live_screen_health(
                slot_path=missing_slot,
                local_force_path=local_force,
                repo_force_path=repo_force,
                scoreboard_path=corrupt_sb,
                hold_path=root / "no-hold.json",
                environ={},
            )
            self.assertIsNotNone(h_corrupt)
            self.assertEqual(h_corrupt["scoreboard"]["status"], "unreadable")
            self.assertTrue(any("unreadable" in b for b in h_corrupt["blocks"]))

            # CLI --json includes live_screen_health by default and omits it with --no-screen-health.
            ledger = root / "results.jsonl"
            ledger.write_text("".join(json.dumps(row) + "\n" for row in ROWS), encoding="utf-8")
            with unittest.mock.patch.object(live_status, "collect_live_screen_health", return_value=h_missing):
                buf_on = io.StringIO()
                with contextlib.redirect_stdout(buf_on):
                    self.assertEqual(live_status.main(["--ledger", str(ledger), "--since", "all", "--no-genes", "--json"]), 0)
                self.assertIn("live_screen_health", json.loads(buf_on.getvalue()))

                buf_off = io.StringIO()
                with contextlib.redirect_stdout(buf_off):
                    self.assertEqual(
                        live_status.main(["--ledger", str(ledger), "--since", "all", "--no-genes", "--no-screen-health", "--json"]),
                        0,
                    )
                self.assertNotIn("live_screen_health", json.loads(buf_off.getvalue()))

    def test_repo_slot_fallback_and_remote_ledger_ref_visibility_in_main(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            fake_repo = root / "repo"
            (fake_repo / "deploy").mkdir(parents=True)
            first_four = list(live_status.live_screen.menu())[:4]
            (fake_repo / "deploy" / "live-screen-rules.txt").write_text(
                live_status.live_screen.MENU.read_text(encoding="utf-8"),
                encoding="utf-8",
            )
            (fake_repo / "deploy" / "live-force-on.txt").write_text("", encoding="utf-8")
            (fake_repo / "deploy" / "live-screen-slot.txt").write_text(
                ",".join(first_four) + "\n",
                encoding="utf-8",
            )
            missing_local_slot = root / "no-home-slot"
            missing_local_force = root / "no-home-force"
            missing_sb = root / "no-sb.json"
            missing_hold = root / "no-hold.json"

            # 1. Non-host Mac (no local .civvis-live-screen-gene, slot_path=None):
            #    falls back to repo/deploy/live-screen-slot.txt and reports HEALTHY 4/4!
            with unittest.mock.patch.object(live_status.live_screen, "SLOT", missing_local_slot):
                h_default = live_status.collect_live_screen_health(
                    repo=fake_repo,
                    local_force_path=missing_local_force,
                    scoreboard_path=missing_sb,
                    hold_path=missing_hold,
                    environ={},
                )
            self.assertIsNotNone(h_default)
            self.assertEqual(h_default["status"], "healthy")
            self.assertEqual(h_default["occupancy"], "4/4")
            self.assertEqual(h_default["open_slots"], 0)
            self.assertEqual(h_default["dealt"], first_four)
            self.assertEqual(h_default["blocks"], [])

            # 2. Explicit repo_slot_path works even when an explicit missing slot_path is supplied.
            custom_repo_slot = root / "custom-repo-slot.txt"
            custom_repo_slot.write_text(",".join(first_four[:2]) + "\n", encoding="utf-8")
            h_explicit = live_status.collect_live_screen_health(
                repo=fake_repo,
                slot_path=missing_local_slot,
                repo_slot_path=custom_repo_slot,
                local_force_path=missing_local_force,
                scoreboard_path=missing_sb,
                hold_path=missing_hold,
                environ={},
            )
            self.assertIsNotNone(h_explicit)
            self.assertEqual(h_explicit["occupancy"], "2/4")
            self.assertEqual(h_explicit["dealt"], first_four[:2])

            # 3. Deferred callable in status() runs AFTER read_opponents() so summary blobs are topped up first.
            call_order: list[str] = []

            def fake_opponents(at):
                call_order.append("opponents")
                return {"by_key": {}}

            def deferred_health():
                call_order.append("health")
                return h_default

            st = live_status.status(
                ROWS,
                since=None,
                genes_section=None,
                read_opponents=fake_opponents,
                live_screen_health=deferred_health,
            )
            self.assertEqual(call_order, ["opponents", "health"])
            self.assertEqual(st["live_screen_health"], h_default)

            # 4. live_status.main(["--ref", ...]) passes ref=origin["ref"] into collect_live_screen_health
            #    so remote ledger games are evaluated for idle-streak and host-idle gaps.
            def git(*args: str) -> None:
                subprocess.run(
                    ["git", "-C", str(fake_repo), "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args],
                    check=True,
                    capture_output=True,
                )

            git("init", "-q")
            rows_jsonl: list[str] = []
            for idx in range(5):
                tag = f"civvis-20261224T0{idx}0000Z"
                row = dict(ROWS[1], tag=tag, game=tag, utc=f"2026-12-24T0{idx}:30:00Z")
                rows_jsonl.append(json.dumps(row))
                run_dir = fake_repo / "runs" / tag
                run_dir.mkdir(parents=True, exist_ok=True)
                # 5 consecutive undealt games on the remote ledger ref -> idle_streak == 5 -> status == "idle"!
                (run_dir / "summary.json").write_text(
                    json.dumps({
                        "tag": tag,
                        "started_utc": f"2026-12-24T0{idx}:00:00Z",
                        "finished_utc": f"2026-12-24T0{idx}:20:00Z",
                    }),
                    encoding="utf-8",
                )
            (fake_repo / "results.jsonl").write_text("\n".join(rows_jsonl) + "\n", encoding="utf-8")
            git("add", "results.jsonl", "runs")
            git("commit", "-q", "-m", "ledger: civvis-20261224T040000Z")
            git("branch", "ledger")

            buf_ref = io.StringIO()
            with (
                unittest.mock.patch.multiple(
                    live_status.live_screen,
                    SLOT=missing_local_slot,
                    LOCAL_FORCE=missing_local_force,
                    DEFAULT_HOLD_FILE=missing_hold,
                ),
                unittest.mock.patch.dict("os.environ", {"CIVVIS_SCOREBOARD_LIVE_FILE": str(missing_sb)}, clear=False),
                contextlib.redirect_stdout(buf_ref),
            ):
                rc_ref = live_status.main([
                    "--ref", "ledger",
                    "--repo", str(fake_repo),
                    "--since", "all",
                    "--no-genes",
                    "--no-victory-settings",
                    "--summaries", "0",
                    "--json",
                ])
            self.assertEqual(rc_ref, 0)
            payload_ref = json.loads(buf_ref.getvalue())
            health_ref = payload_ref["live_screen_health"]
            self.assertEqual(health_ref["occupancy"], "4/4")
            self.assertEqual(health_ref["status"], "idle", "5 undealt remote ledger games must flip health to idle")
            self.assertEqual(health_ref["idle_gaps"]["measured_games"], 5)


if __name__ == "__main__":
    unittest.main()
