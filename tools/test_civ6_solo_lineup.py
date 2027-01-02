"""What the Single Player app gives each worker after Choose AI."""

from __future__ import annotations

import json
import os
import re
import sqlite3
import tempfile
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_brain as brain  # noqa: E402
import civ6_solo as solo  # noqa: E402


class ChooseAI(unittest.TestCase):
    def goals(self, lineup, seats=(1, 2, 3, 4, 5), victory="civvis", **options):
        table = solo.Table(Path("/r"), "t", Path("/r/o.sqlite"), Path("/b"), [], {}, mock.Mock(), victory)
        event = {"lineup": lineup, "seats": list(seats), "turn": 1, **options}
        with mock.patch.object(solo.hotseat.Brains, "start_all") as start:
            self.assertEqual(table.seat(event, mock.Mock()), list(seats))
        if not seats:
            start.assert_not_called()
            self.assertIsNone(table.brains)
            return {}
        start.assert_called_once_with()
        return {seat: table.brains.lane(seat) for seat in seats}

    def test_score_opens_on_its_own_and_in_short_and_full_deals(self):
        full = list(solo.RACES)
        self.assertEqual(self.goals("tally", [1], open=full), {1: "score"})
        self.assertEqual(self.goals("tally", [1], open=["technology"]), {1: "civvis"})
        for mode in ("mixed", "split"):
            seats = [1, 2, 3, 4, 5] if mode == "mixed" else [1, 3, 5]
            for seed in (0, 1):
                goals = self.goals(mode, seats, open=full, seed=seed)
                self.assertEqual(list(goals.values()).count("score"), seed)
                disabled = self.goals(mode, seats, open=full[:-1], seed=seed)
                self.assertNotIn("score", disabled.values())
        self.assertCountEqual(self.goals("mixed", range(1, 7), open=full).values(), solo.RACES.values())

    def test_saved_goals_follow_the_seat_across_the_app_boundary(self):
        saved = {"1": "siege", "2": "swing", "3": "moonshot", "4": "tourist", "5": "holy"}
        for mode in ("mixed", "strong", "split"):
            event = dict(open=list(solo.RACES), no_religion=[], saved_plans=saved)
            self.assertEqual(self.goals(mode, **event), {1: "domination", 2: "diplomatic",
                             3: "science", 4: "culture", 5: "religious"})
            event.update(no_religion=[5], open=["technology", "religious"])
            result = self.goals(mode, **event)
            self.assertNotIn("diplomatic", result.values())
            self.assertNotEqual(result[5], "religious")
        self.assertEqual(self.goals("tourist", [1], saved_plans=saved), {1: "culture"})
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            db = root / "orders.sqlite"
            brain.connect(db).close()
            t = solo.Table(root, "test", db, Path("/b"), [], {}, mock.Mock())
            with mock.patch.object(solo.hotseat.Brains, "start_all"):
                t.seat(dict(lineup="mixed", seats=[1, 3], load_id="B" * 32, saved_plans=saved), mock.Mock())
            with solo.contextlib.closing(sqlite3.connect(db)) as conn:
                self.assertEqual(conn.execute("SELECT * FROM solo_plans ORDER BY seat").fetchall(),
                                 [("B" * 32, 1, "siege"), ("B" * 32, 3, "moonshot")])

    def test_strongest_matches_the_mods_seed_and_original_computer_order(self):
        # Older games did not report the races. Keep Plan.lua's original deal.
        seats = (11, 1, 9, 4, 2)
        want = {1: "science", 2: "science", 4: "culture", 9: "science", 11: "science"}
        self.assertEqual(self.goals("strong", seats, seed="3"), want)
        self.assertEqual(self.goals("strong", sorted(seats), seed="3", turn=90), want)
        self.assertEqual(self.goals("strong", seats, seed="-1")[2], "culture")
        self.assertEqual(self.goals("strong", seats, seed="nil")[1], "culture")

    def test_strongest_adds_one_founder_after_culture_with_five_engine_rivals(self):
        seats = (11, 1, 9, 4, 2)
        event = dict(open=list(solo.RACES), seed="3", no_religion=[])
        want = {1: "science", 2: "science", 4: "culture", 9: "religious", 11: "science"}
        self.assertEqual(self.goals("strong", seats, **event), want)
        # The computer that aimed for Culture has fallen. No one changes
        # direction when reloading or when a rival returns to the game.
        self.assertEqual(self.goals("strong", sorted(seats), **event, turn=91, alive_seats=[1, 2, 9, 11]), want)
        event["no_religion"] = [9]
        want.update({9: "science", 11: "religious"})
        self.assertEqual(self.goals("strong", seats, **event), want)
        event["no_religion"] = [1, 2, 9, 11]
        want[11] = "science"
        self.assertEqual(self.goals("strong", seats, **event), want)

    def test_strongest_rotation_wraps_and_respects_exclusions(self):
        for seed in range(-5, 5):
            culture = (-seed) % 5
            founder = (culture + 1) % 5
            for blocked in ([], [founder], [founder, (founder + 1) % 5]):
                want = {seat: "science" for seat in range(5)}
                want[culture] = "culture"
                want[(founder + len(blocked)) % 5] = "religious"
                self.assertEqual(self.goals("strong", [4, 0, 3, 1, 2], seed=str(seed),
                                            open=list(solo.RACES), no_religion=blocked), want)

    def test_three_strongest_rivals_cover_culture_religion_and_science(self):
        seats = (9, 1, 4)
        for seed in range(-5, 6):
            event = dict(seed=str(seed), open=list(solo.RACES), no_religion=[])
            culture, founder, science = [sorted(seats)[(i - seed) % 3] for i in range(3)]
            want = {culture: "culture", founder: "religious", science: "science"}
            self.assertEqual(self.goals("strong", seats, **event), want)
            event["no_religion"] = [founder]
            self.assertEqual(self.goals("strong", seats, **event),
                             {culture: "culture", founder: "science", science: "religious"})
            event["no_religion"] = [founder, science]
            self.assertEqual(self.goals("strong", seats, **event),
                             self.goals("strong", seats, seed=str(seed)))

    def test_three_strongest_rivals_keep_the_saved_deal_and_need_all_races(self):
        seats = (1, 3, 5)
        event = dict(open=list(solo.RACES), seed="2", no_religion=[])
        original = dict.fromkeys(seats, "science")
        saved = dict.fromkeys(map(str, seats), "moonshot")
        self.assertEqual(self.goals("strong", seats, saved_plans=saved, **event), original)
        self.assertEqual(self.goals("strong", seats, victory="culture", **event),
                         dict.fromkeys(seats, "culture"))
        for key in ("open", "no_religion"):
            self.assertEqual(self.goals("strong", seats, **{k: v for k, v in event.items() if k != key}),
                             original)
        for missing in ("religious", "diplomatic", "conquest"):
            self.assertEqual(self.goals("strong", seats, seed="2", no_religion=[],
                                        open=[v for v in solo.RACES if v != missing]), original)

    def test_seven_strongest_rivals_rotate_once_and_keep_the_old_deal_when_needed(self):
        seats = (4, 7, 3, 2, 6, 1, 5)
        event = dict(seed="2", open=list(solo.RACES), no_religion=[])
        goals = dict.fromkeys(seats, "science")
        goals.update({6: "culture", 7: "religious"})
        self.assertEqual(self.goals("strong", seats, **event), goals)
        event["no_religion"] = [7]
        goals.update({7: "science", 1: "religious"})
        self.assertEqual(self.goals("strong", seats, **event), goals)
        original = dict.fromkeys(seats, "science")
        original[4] = "culture"
        saved = {str(seat): solo.AGENT_FOR_GOAL[goal] for seat, goal in original.items()}
        self.assertEqual(self.goals("strong", seats, saved_plans=saved, turn=90, **event), original)
        for key in ("open", "no_religion"):
            self.assertEqual(self.goals("strong", seats, **{k: v for k, v in event.items() if k != key}),
                             original)
        event["no_religion"] = [seat for seat in seats if seat != 6]
        self.assertEqual(self.goals("strong", seats, **event), original)
        for missing in ("religious", "diplomatic", "conquest"):
            self.assertEqual(self.goals("strong", seats, seed="2", no_religion=[],
                                        open=[v for v in solo.RACES if v != missing]), original)

    def test_nine_strongest_rivals_rotate_one_culture_and_one_eligible_founder(self):
        seats = (4, 7, 3, 9, 2, 8, 6, 1, 5)
        for seed in range(-4, 5):
            order = [sorted(seats)[(i - seed) % 9] for i in range(9)]
            for blocked in (0, 1, 7):
                event = dict(seed=str(seed), open=list(solo.RACES), no_religion=order[1:1 + blocked])
                goals = dict.fromkeys(seats, "science")
                goals[order[0]] = "culture"
                goals[order[1 + blocked]] = "religious"
                self.assertEqual(self.goals("strong", seats, **event), goals)
        original = dict.fromkeys(seats, "science")
        original.update({4: "culture", 9: "culture"})
        event = dict(seed="2", open=list(solo.RACES), no_religion=[])
        saved = {str(seat): solo.AGENT_FOR_GOAL[goal] for seat, goal in original.items()}
        self.assertEqual(self.goals("strong", seats, saved_plans=saved, turn=90, **event), original)
        for key in ("open", "no_religion"):
            self.assertEqual(self.goals("strong", seats, **{k: v for k, v in event.items() if k != key}),
                             original)
        event["no_religion"] = [seat for seat in seats if seat != 8]
        self.assertEqual(self.goals("strong", seats, **event), original)

    def test_strongest_preserves_other_tables_and_manual_goals(self):
        full = list(solo.RACES)
        event = dict(seed="1", open=full, no_religion=[])
        for n in (2, 4, 6, 8, 10, 11, 12):
            seats = list(range(n))
            self.assertEqual(self.goals("strong", seats, **event), self.goals("strong", seats, seed="1"))
        for missing in ("religious", "diplomatic", "conquest"):
            self.assertEqual(self.goals("strong", no_religion=[], seed="1", open=[v for v in full if v != missing]),
                             self.goals("strong", seed="1"))
        self.assertEqual(self.goals("strong", seed="1", open=full), self.goals("strong", seed="1"))
        self.assertEqual(self.goals("strong", seed="1", no_religion=[]), self.goals("strong", seed="1"))
        self.assertEqual(set(self.goals("strong", victory="domination", **event).values()), {"domination"})

    def test_strongest_obeys_the_victory_switches_and_leaves_duels_alone(self):
        for race, goal in (("technology", "science"), ("culture", "culture")):
            self.assertEqual(set(self.goals("strong", open=[race]).values()), {goal})
        closed = {"open": ["religious", "diplomatic"], "seed": "7"}
        self.assertEqual(self.goals("strong", **closed), self.goals("mixed", **closed))
        self.assertEqual(self.goals("strong", [3]), {3: "civvis"})

    def test_jack_lets_each_decider_choose_its_own_target(self):
        self.assertEqual(set(self.goals("jack", seed="7").values()), {"civvis"})
        self.assertEqual(set(self.goals("jack", victory="score").values()), {"score"})
        self.assertEqual(set(self.goals("strong", victory="domination").values()), {"domination"})

    def test_competition_uses_the_same_force_lists_as_a_live_table(self):
        import civ6_embedded_orders as worker

        # Keep this independent of the current roster or any local overrides.
        # An extra roster-only rule would otherwise pass app-to-Lua parity.
        def live(table, binary, run, log, *, roster=()):
            table.treatments = ["shared", *roster]
            table.lane_treatments = {"science": ["for-science"]}

        with mock.patch.object(solo.hotseat, "live_genome", side_effect=live):
            plans = ["workshop:jack", "civvis", "science"]
            settings = worker.live_profiles(Path("/bin"), Path("/game"), plans)
        self.assertEqual(settings, {"civvis": ["shared"], "science": ["shared", "for-science"]})

    def test_the_packaged_planner_is_compared_with_the_lists_it_carries(self):
        import civ6_embedded_orders as worker

        hotseat = solo.hotseat
        listed = hotseat.force_tags(hotseat.LIVE_FORCE_FILE.read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory() as folder:
            own = Path(folder) / "force-on"
            own.write_text("a-rule-of-this-host", encoding="utf-8")
            run = Path(folder) / "run"
            run.mkdir()
            with mock.patch.object(hotseat, "LOCAL_FORCE_FILE", own), \
                    mock.patch.dict(os.environ, {"CIVVIS_WITH": "another", "CIVVIS_LANE_FORCE": "0"}), \
                    mock.patch.object(hotseat, "armed_treatments", side_effect=lambda binary, wanted, run: {
                        "with": wanted, "forced": wanted, "dropped": [], "note": ""}), \
                    mock.patch.object(hotseat.lane_force, "armed",
                                      side_effect=lambda binary, with_, without, adds, run: (adds, [])):
                settings = worker.live_profiles(Path("/bin/none"), run, ["civvis", "science"])
        self.assertEqual(settings["civvis"][:len(listed)], listed)
        self.assertFalse({"a-rule-of-this-host", "another"} & {*settings["civvis"], *settings["science"]})
        self.assertGreater(len(settings["science"]), len(settings["civvis"]))

    def test_the_deployment_openings_reach_their_workers(self):
        source = (Path(__file__).resolve().parents[1] / "src/strategies.rs").read_text(encoding="utf-8")
        chassis = re.search(r"const DEPLOYMENT_CHASSIS_GENES: .*? = &\[(.*?)\];", source, re.S)
        self.assertEqual(tuple(re.findall(r'"([^"]+)"', chassis[1])), solo.ROSTER_GENES)
        self.assertEqual(self.goals("forward"), self.goals("jack"))
        self.assertEqual(set(self.goals("foundry").values()), {"production"})
        for plan in ("civvis", "science", "production"):
            command = solo.hotseat.brain_command(Path("/game"), Path("/db"), Path("/bin"), plan,
                                                 list(solo.ROSTER_GENES))
            self.assertEqual(command[command.index("--with") + 1], "no-city-limit-2")
            self.assertEqual("--industry-first" in command, plan == "production")
            self.assertEqual("--victory" in command, plan != "production")
            flags = brain.Decider(Path("/bin"), Path("/game"), plan).command()
            self.assertEqual(flags[flags.index("--victory") + 1], "civvis" if plan == "production" else plan)
            self.assertEqual("--industry-first" in flags, plan == "production")

    def test_named_workers_keep_the_whole_planner_on_launch_restart_and_recovery(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            brain.connect(root / "db").close()
            table = solo.Table(root, "t", root / "db", root / "bin", ["live-only"],
                               {"science": ["lane-only"]}, mock.Mock(), named=True)
            for key in solo.hotseat_options.AGENT_LANES:
                with mock.patch.object(solo.hotseat.Brains, "start_all"):
                    table.seat(dict(lineup=key, seats=[1, 3], no_religion=[3]), mock.Mock())
                workers = table.brains
                other = "jack" if key == "holy" else key
                self.assertEqual(workers.workshop_agents, {1: key, 3: other})
                table_told = f"{key}:me,{other}:no-prophet"
                self.assertEqual(workers.tables, {1: table_told, 3: f"{key},{other}:no-prophet:me"})
                self.assertEqual((workers.treatments, workers.lane_treatments), ([], {}))
                with mock.patch.object(solo.subprocess, "Popen") as popen, \
                        mock.patch.object(solo.hotseat, "stop_stale_worker"):
                    popen.return_value.pid = 999
                    workers.start(1)
                    command = popen.call_args.args[0]
                    workers.procs.clear()
                self.assertEqual(command[command.index("--workshop-agent") + 1], key)
                self.assertEqual(command[command.index("--table") + 1], table_told)
                self.assertTrue({"--with", "--industry-first", "--victory"}.isdisjoint(command))
                expected = ["--workshop-agent", key]
                self.assertEqual(brain.plan_flags("workshop:" + key), expected)
                self.assertEqual(brain.Decider(root / "bin", root, "workshop:" + key).command()[-2:], expected)
                expected += ["--table", table_told]
                self.assertEqual(brain.Decider(root / "bin", root, "workshop:" + key,
                                               table=table_told).command()[-4:], expected)
                with mock.patch.object(brain.subprocess, "run", side_effect=OSError) as run:
                    brain.civvis_orders(root / "bin", root, 7, "workshop:" + key, table=table_told)
                self.assertEqual(run.call_args.args[0][-4:], expected)
                table.brains = None
            with mock.patch.object(solo.hotseat.Brains, "start_all"):
                table.seat(dict(lineup="moonshot", seats=[1], open=["culture"]), mock.Mock())
                self.assertEqual(table.brains.workshop_agents, {1: "jack"})
                table.brains = None
                table.seat(dict(lineup="", seats=[1, 3]), mock.Mock())
                self.assertEqual(table.brains.workshop_agents, {})
                self.assertEqual(table.brains.tables, {})
                self.assertEqual(table.brains.treatments, ["live-only"])
                self.assertEqual(table.brains.lane_treatments, {"science": ["lane-only"]})

    def test_version_nine_mixed_goals_launch_the_same_specialists_without_a_load_id(self):
        # The installed item's original deal, including its seat order.
        event = dict(lineup="mixed", seats=[1, 2, 3, 4, 5], seed="786143574",
                     open=["technology", "culture", "religious", "diplomatic", "conquest"], no_religion=[])
        for enabled in (False, True):
            table = solo.Table(Path("/r"), "t", Path("/db"), Path("/b"), ["live-only"],
                               {"science": ["lane-only"]}, mock.Mock(), named=enabled)
            with mock.patch.object(solo.hotseat.Brains, "start_all"):
                table.seat(event, mock.Mock())
            self.assertEqual(table.brains.victory, {1: "religious", 2: "domination", 3: "science",
                                                      4: "culture", 5: "diplomatic"})
            expected = {1: "holy", 2: "siege", 3: "moonshot", 4: "tourist", 5: "swing"}
            self.assertEqual(table.brains.workshop_agents, expected if enabled else {})
            self.assertEqual(table.brains.treatments, [] if enabled else ["live-only"])
            self.assertEqual(table.brains.lane_treatments, {} if enabled else {"science": ["lane-only"]})

    def test_dealt_workers_agree_with_the_saved_plan_even_on_sparse_tables(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            db = root / "db"
            brain.connect(db).close()
            for lineup in ("mixed", "split", "strong"):
                with self.subTest(lineup=lineup), mock.patch.object(solo.hotseat.Brains, "start_all"):
                    table = solo.Table(root, "t", db, root / "bin", [], {}, mock.Mock(), named=True)
                    table.seat(dict(lineup=lineup, seats=[1, 3, 5], load_id="B" * 32,
                                    alive_seats=[3, 5], saved_plans={"1": "swing", "2": "holy",
                                                                   "3": "siege", "5": "moonshot"}), mock.Mock())
                    self.assertEqual(table.brains.workshop_agents, {1: "swing", 3: "siege", 5: "moonshot"})
                    with solo.contextlib.closing(sqlite3.connect(db)) as conn:
                        saved = dict(conn.execute("SELECT seat, plan FROM solo_plans WHERE load_key=?", ("B" * 32,)))
                    self.assertEqual(saved, table.brains.workshop_agents)

    def test_dealt_workers_respect_disabled_goals_and_ineligible_prophet_seats(self):
        for lineup, races, expected in (
            ("strong", ["technology"], "moonshot"),
            ("strong", ["culture"], "tourist"),
            ("split", ["religious"], "jack"),
            ("mixed", ["religious"], "jack"),
            ("mixed", [], "jack"),
        ):
            with self.subTest(lineup=lineup, races=races), mock.patch.object(solo.hotseat.Brains, "start_all"):
                table = solo.Table(Path("/r"), "t", Path("/db"), Path("/b"), [], {}, mock.Mock(), named=True)
                table.seat(dict(lineup=lineup, seats=[1, 3], open=races, no_religion=[1, 3],
                                saved_plans={"1": "holy", "3": "--with"}), mock.Mock())
                self.assertEqual(table.brains.workshop_agents, {1: expected, 3: expected})

    def test_site_uses_the_workshop_deal_and_keeps_it_across_reloads(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            brain.connect(root / "db").close()
            table = solo.Table(root, "t", root / "db", root / "bin", ["live-only"],
                               {"science": ["lane-only"]}, mock.Mock(), named=True)
            event = dict(lineup="site", seats=[1, 3, 7, 8, 10], alive_seats=[3, 7, 8, 10],
                         site_agents={"3": "foundry", "7": "moonshot", "1": "holy", "10": "jack",
                                      "8": "tourist", "0": "siege"})
            with mock.patch.object(solo.hotseat.Brains, "start_all"):
                for seed in ("100", "999"):
                    table.seat(dict(event, seed=seed), mock.Mock())
                    workers = table.brains
                    self.assertEqual(workers.workshop_agents,
                                     {1: "holy", 3: "foundry", 7: "moonshot", 8: "tourist", 10: "jack"})
                    self.assertEqual(workers.victory,
                                     {1: "religious", 3: "production", 7: "science", 8: "culture", 10: "civvis"})
                    self.assertEqual((workers.treatments, workers.lane_treatments), ([], {}))
                    # An eliminated rival keeps its place, so the races stay dealt.
                    self.assertEqual(workers.tables[1], "holy:me,foundry,moonshot,tourist,jack")
                    self.assertEqual(workers.tables[10], "holy,foundry,moonshot,tourist,jack:me")
                    table.brains = None
                table.seat(dict(event, no_religion=[1], open=["culture", "religious"]), mock.Mock())
                self.assertEqual(table.brains.workshop_agents, {1: "jack", 3: "foundry", 7: "jack",
                                                               8: "tourist", 10: "jack"})

    def test_experimental_rules_keep_dealt_goals_and_validate_them_before_selecting_the_worker(self):
        with tempfile.TemporaryDirectory() as directory, mock.patch.object(solo.hotseat.Brains, "start_all"):
            root = Path(directory)
            brain.connect(root / "db").close()
            table = solo.Table(root, "t", root / "db", root / "bin", ["live-only"],
                               {"science": ["lane-only"]}, mock.Mock(), named=True)
            event = dict(lineup="site", seats=[1, 2, 3, 4], no_religion=[3],
                         site_agents={"1": "siege", "2": "moonshot", "3": "holy", "4": "foundry"})
            for flag in (True, False, "true", True):
                table.seat(dict(event, live_rules=flag), mock.Mock())
                workers = table.brains
                self.assertEqual(workers.victory,
                                 {1: "domination", 2: "science", 3: "civvis", 4: "production"})
                named = {1: "siege", 2: "moonshot", 3: "jack", 4: "foundry"}
                self.assertEqual(workers.workshop_agents, {} if flag is True else named)
                self.assertEqual(workers.treatments, ["live-only"] if flag is True else [])
                self.assertEqual(workers.lane_treatments, {"science": ["lane-only"]} if flag is True else {})
                self.assertEqual(workers.tables[3], "siege,moonshot,jack:no-prophet:me,foundry")
                table.brains = None
            table.seat(dict(lineup="siege", seats=[1, 3], live_rules=True), mock.Mock())
            self.assertEqual(table.brains.workshop_agents, {})
            self.assertEqual(table.brains.treatments, ["live-only"])

    def test_invalid_site_assignments_cannot_reach_worker_arguments(self):
        for deal in (None, 0, [], {"1": ["holy"], "3": "--with", "7": "bythebook"}):
            self.assertEqual(solo.Table.site_agents([1, 3, 7, 9], {"site_agents": deal}),
                             {1: "jack", 3: "jack", 7: "jack", 9: "jack"})

    def test_quiet_site_worker_keeps_the_real_planner_receipt(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            decider = brain.Decider(root / "bin", root, "workshop:foundry", explain=False)
            with mock.patch.object(brain.subprocess, "Popen") as launch, mock.patch("builtins.print") as log:
                launch.return_value.stdout = iter(())
                decider.start()
                try:
                    self.assertIn("strategy=workshop:foundry", log.call_args.args[0])
                    self.assertNotIn("--explain", launch.call_args.args[0])
                    self.assertEqual(Path(launch.call_args.kwargs["stderr"].name), root / "planner.log")
                    self.assertFalse((root / "why.log").exists())
                finally:
                    decider.stop()

    def test_named_planner_requires_its_own_readback(self):
        for source, expected in (("AdvancedAi::new", False), ("strategies::planner_named", True)):
            reply = json.dumps(dict(kind="genome", source=source, strategy="foundry", treatments=["no-city-limit-2"]))
            with mock.patch.object(solo.subprocess, "run", return_value=mock.Mock(returncode=0, stderr=reply)):
                self.assertEqual(solo.supports_roster(Path("/bin"), Path("/game"), [], named=True), expected)

    def test_an_old_binary_can_accept_the_flag_and_still_play_jack(self):
        for strategy, genes, expected in (("stock", ["no-city-limit-2"], False),
                                          ("foundry", [], False), ("foundry", ["no-city-limit-2"], True)):
            readback = json.dumps({"kind": "genome", "strategy": strategy, "treatments": genes})
            with mock.patch.object(solo.subprocess, "run", return_value=mock.Mock(returncode=0, stderr=readback)) as run:
                armed = solo.supports_roster(Path("/bin"), Path("/game"), list(solo.ROSTER_GENES))
            self.assertEqual(armed, expected)
            self.assertIn("--industry-first", run.call_args.args[0])
            settings = solo.solo.seat_sets({"RunTag": "test", "SoloRoster": armed}, {})
            self.assertTrue(all(seat["SoloRoster"] is expected for seat in settings.values()))

    def test_only_the_rivals_barred_from_prophets_drop_leap_of_faith(self):
        self.assertEqual(self.goals("holy", [1, 2, 5], no_religion=[2]),
                         {1: "religious", 2: "civvis", 5: "religious"})
        self.assertEqual(set(self.goals("holy", no_religion=[]).values()), {"religious"})

    def test_specialists_respect_reported_victories_and_older_games(self):
        for choice, race, goal in (("holy", "religious", "religious"), ("moonshot", "technology", "science"),
                                   ("tourist", "culture", "culture"), ("swing", "diplomatic", "diplomatic"),
                                   ("siege", "conquest", "domination")):
            self.assertEqual(set(self.goals(choice).values()), {goal})
            self.assertEqual(set(self.goals(choice, open=[race]).values()), {goal})
            self.assertEqual(set(self.goals(choice, open=[]).values()), {"civvis"})
            others = [key for key in solo.RACES if key != race]
            self.assertEqual(set(self.goals(choice, open=others).values()), {"civvis"})

    def test_default_split_and_stock_keep_their_seats(self):
        for lineup, seats in (("mixed", [1, 2, 3, 4, 5]), (None, [1, 2]), ("split", [1, 3, 5])):
            event = {"lineup": lineup, "seed": "3"}
            self.assertEqual(self.goals(lineup, seats, seed="3"), solo.share_out(seats, event))
        self.assertEqual(self.goals("firaxis", []), {})


if __name__ == "__main__":
    unittest.main()
