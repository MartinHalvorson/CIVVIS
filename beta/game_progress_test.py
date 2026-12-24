#!/usr/bin/env python3
"""How a game's progress is read off its runs' summaries (`game_progress.py`),
a part of the summaries at a time, on summaries made by hand. A whole game read
off a ledger is in `civs_page_test.py`.

    python3 beta/game_progress_test.py
"""

from __future__ import annotations

import pathlib
import unittest

import game_progress
import research_page
from game_progress import Told


def of(figures: dict, *names: str) -> list:
    return [figures[name] for name in names]


class WhatARunSays(unittest.TestCase):
    def test_a_summary_is_asked_under_its_own_names(self):
        said = game_progress.told({"victory_target": "culture", "raid_marks": {"soft": 1}, "other": 3})
        self.assertEqual(said, Told(victory_target="culture", raid_marks={"soft": 1}))

    def test_an_opening_read_another_way_is_not_taken(self):
        now = research_page.ladder().BUILD_ORDER_READING
        order = [["UNIT_SCOUT", 4], ["UNIT_SETTLER", 12, "dropped"]]
        self.assertEqual(game_progress.told({"build_order": order, "build_order_reading": now}).build_order,
                         ["UNIT_SCOUT", "UNIT_SETTLER:dropped"])
        self.assertIsNone(game_progress.told({"build_order": order, "build_order_reading": now - 1}).build_order)
        self.assertIsNone(game_progress.told({"build_order": order}).build_order)

    def test_a_count_is_a_number_from_nothing_up(self):
        self.assertEqual([game_progress.count(value) for value in (0, 7, 6.6, -2, None, True, "7", [])],
                         [0, 7, 7, -1, -1, -1, -1, -1])


class AGame(unittest.TestCase):
    def test_a_games_runs_are_read_in_order_and_a_game_without_a_summary_is_left_out(self):
        read = {"a": Told(victory_target="science"), "a-cont1": Told(victory_target="culture", rival_mods=["m"]),
                "b": Told()}
        out = game_progress.figures(pathlib.Path("."), [("a", ["a", "a-cont1"], True, "2026-12-01"), ("b", ["b"]), ("c", ["c"])], read)
        self.assertEqual(sorted(out), ["a", "b"])
        self.assertEqual((out["a"]["victory"], out["a"]["rival_mods"]), (1, ["m"]))

    def test_a_game_no_summary_says_anything_of_is_unread_in_every_figure(self):
        out = game_progress.figures(pathlib.Path("."), [("b", ["b"])], {"b": Told()})["b"]
        self.assertEqual({field: value for field, value in out.items() if value != -1},
                         {"victory": 0, "space_lost": 0, "space_won": 0, "screen": ""})

    def test_the_research_of_a_reload_counts_only_when_every_run_before_it_is_read(self):
        late = Told(tech_marks={"100": {"techs": 49}}, economy_marks={"100": {"cities": 7}})
        game = [("a", ["a", "a-cont1", "a-cont2"])]
        read = lambda **runs: game_progress.figures(pathlib.Path("."), game, {tag.replace("_", "-"): run for tag, run in runs.items()})["a"]
        self.assertEqual(of(read(a=Told(), a_cont1=late), "techs100", "cities100"), [49, 7])
        self.assertEqual(of(read(a_cont1=late), "techs100", "cities100"), [-1, 7])
        self.assertEqual(of(read(a=Told(), a_cont2=late), "techs100", "cities100"), [-1, 7])


class ThePartsOfASummary(unittest.TestCase):
    def test_the_first_known_victory_a_run_names_is_the_aim(self):
        aim = lambda *targets: game_progress.aim([Told(victory_target=target) for target in targets])["victory"]
        self.assertEqual([aim(None, "space", "religious", "science"), aim("science"), aim("space"), aim()], [4, 1, 0, 0])

    def test_the_first_run_that_reached_a_mark_says_how_we_stood(self):
        first = {"50": {"cities": 4, "rival_cities": 5, "faith": 19.6, "military": 87.4, "rival_military": 227}}
        second = {"50": {"cities": 9}, "150": {"dvp": 14, "rival_dvp": 10, "favor": 6.6},
                  "100": {"cities": 7, "science": 51.4, "rival_science": 183.0, "campuses": 5, "population": 40, "districts": 11,
                          "production": 81.6, "housing_capped": 3, "amenity_short": 7, "faith": 131.4,
                          "military": 476, "rival_military": 896}}
        self.assertEqual(game_progress.economy([Told(), Told(economy_marks=first), Told(economy_marks=second)]), {
            "cities50": 4, "rival_cities50": 5, "faith50": 20, "army50": 38,
            "cities100": 7, "science100": 28, "science_ours100": 51, "campuses100": 71, "population100": 40, "districts100": 11,
            "production100": 82, "capped100": 43, "short100": 100, "faith100": 131, "army100": 53,
            "dvp150": 14, "rival_dvp150": 10, "favor150": 7})

    def test_a_share_of_nothing_is_unread(self):
        boards = {"100": {"cities": 0, "campuses": 0, "science": 5.0, "rival_science": 0, "military": 50, "rival_military": 0}}
        self.assertEqual(of(game_progress.economy([Told(economy_marks=boards)]), "science100", "campuses100", "army100", "science_ours100"),
                         [-1, -1, -1, 5])
        # None of ours is a share like any other, and so is a share of one.
        boards = {"100": {"cities": 1, "campuses": 0, "amenity_short": 1, "science": 0, "rival_science": 80}}
        self.assertEqual(of(game_progress.economy([Told(economy_marks=boards)]), "science100", "campuses100", "short100"), [0, 0, 100])

    def test_our_technologies_are_off_the_first_run_that_counts_ours(self):
        runs = [Told(tech_marks={"100": {"techs": None, "rival_techs": 60}}, boosts={"at_t100": {}}),
                Told(tech_marks={"100": {"techs": 27, "rival_techs": 41}}, boosts={"at_t100": {"techs_boosted": 9, "civics_inspired": 5}}),
                Told(tech_marks={"100": {"techs": 30, "rival_techs": 40}, "150": {"techs": 44, "rival_techs": 63}},
                     boosts={"at_t100": {"techs_boosted": 12, "civics_inspired": 7}})]
        self.assertEqual(game_progress.research(runs), {"techs100": 27, "rival_techs100": 41, "techs150": 44, "rival_techs150": 63,
                                                        "boosted100": 9, "inspired100": 5})

    def test_a_settler_counts_when_the_next_step_finished_is_a_soldier_or_walls(self):
        settlers = game_progress.settlers_for_army
        self.assertEqual(settlers(None), -1)
        self.assertEqual(settlers([]), -1)
        # A Settler finished, or dropped for a Builder or a Monument: none.
        self.assertEqual(settlers(["UNIT_SCOUT", "UNIT_SETTLER", "UNIT_SETTLER:dropped", "UNIT_BUILDER",
                                   "UNIT_SETTLER:dropped", "BUILDING_MONUMENT"]), 0)
        # Dropped for Walls, for a unique soldier past another drop, and a
        # last drop with nothing finished after it.
        self.assertEqual(settlers(["UNIT_SETTLER:dropped", "BUILDING_WALLS", "UNIT_SETTLER:dropped", "UNIT_SCOUT:dropped",
                                   "UNIT_MAYAN_HULCHE", "UNIT_SETTLER:dropped"]), 2)
        # What was finished before the drop, or dropped after it, is not what
        # the Settler was dropped for.
        self.assertEqual(settlers(["UNIT_WARRIOR", "UNIT_SETTLER:dropped", "BUILDING_MONUMENT"]), 0)
        self.assertEqual(settlers(["UNIT_SETTLER:dropped", "UNIT_SLINGER:dropped", "BUILDING_MONUMENT"]), 0)
        self.assertEqual(game_progress.opening([Told(), Told(build_order=["UNIT_SETTLER:dropped", "UNIT_SLINGER"]),
                                                Told(build_order=["UNIT_SCOUT"])]), {"settler_army": 1})

    def test_what_our_production_went_to_is_summed_and_needs_forty_five_turns(self):
        def spent(*runs):
            return list(game_progress.spending([Told(production_spent={"51": run}) for run in runs]).values())

        self.assertEqual(list(game_progress.spending([])), ["spent_district", "spent_building", "spent_settler", "spent_builder", "spent_military"])
        first = {"turns": 20, "district": 10, "building": 20, "army": 30, "other": 5}
        self.assertEqual(spent(first, {"turns": 25, "army": 25, "walls": 10, "settler": None}), [10, 20, 0, 0, 65])
        self.assertEqual(spent(first, {"turns": 24, "army": 40}), [-1] * 5)
        self.assertEqual(spent({"turns": 50}), [-1] * 5)

    def test_what_we_had_found_is_a_marks_first_reading(self):
        runs = [Told(reach_marks={"at": {"50": {"rivals_met": 2, "rival_cities_seen": 3}}}),
                Told(reach_marks={"at": {"50": {"rivals_met": 5}, "100": {"rivals_met": 4, "rival_cities_seen": 12, "rival_cities_public": None}}})]
        self.assertEqual(game_progress.scouting(runs), {"met50": 2, "seen100": 12, "public100": -1})
        self.assertEqual(game_progress.scouting([Told(reach_marks={"at": {"100": {"rival_cities_public": 30}}})])["public100"], 30)

    def test_the_raids_of_the_runs_add_up(self):
        runs = [Told(), Told(raid_marks={"declared": 1, "pillages": 2, "edge_turns": 10, "soft": 3}),
                Told(raid_marks={"declared": None, "pillages": 3, "edge_turns": 5, "soft": 1})]
        self.assertEqual(game_progress.raids(runs), {"raid_wars": 1, "raid_pillages": 5, "edge_turns": 15, "soft_seen": 4})

    def test_the_cities_that_follow_us_are_off_the_first_run_that_counts_them(self):
        runs = [Told(religion_marks={"at": {"100": {"converted": 2}}}), Told(religion_marks={"at": {"100": {"cities_following": 9}}}),
                Told(religion_marks={"at": {"100": {"cities_following": 3}, "150": {"cities_following": 0}}})]
        self.assertEqual(game_progress.religion(runs), {"follow100": 9, "follow150": 0})

    def test_a_wonder_s_turns_are_the_earliest_any_run_read(self):
        runs = [Told(), Told(diplo_wonder_marks={"statue_of_liberty": {"offered": 131, "started": None, "built": 0}}),
                Told(diplo_wonder_marks={"statue_of_liberty": {"offered": 150, "started": 140, "built": 166},
                                         "mahabodhi_temple": {"offered": 64}})]
        self.assertEqual(game_progress.wonders(runs), {"statue_offered": 131, "statue_started": 140, "statue_built": 166,
                                                       "mahabodhi_offered": 64, "mahabodhi_built": 0})

    def test_how_near_a_victory_was_is_the_last_reading(self):
        lanes = lambda short, progress: Told(clock_margin={"lanes": {"diplomatic": {"points_short": short}, "religious": {"progress": progress}}})
        self.assertEqual(game_progress.victory_margins([lanes(5.0, 0.333), lanes(2.0, 0.614), lanes(None, None), Told()]),
                         {"dvp_short": 2, "rel_progress": 61})
        self.assertEqual(game_progress.victory_margins([lanes(5, 0.3), lanes(0, 0.0)]), {"dvp_short": 0, "rel_progress": 0})

    def test_the_space_race_is_the_earliest_turn_and_the_furthest_stage(self):
        launch = lambda port, done, last, **more: Told(launch_marks={"spaceport_turn": port, "launches_completed": done, "last_launch_turn": last, **more})
        names = ("spaceport", "launches", "exoplanet", "offworld", "flight", "rival_flight")
        read = lambda *runs: of(game_progress.space_race(list(runs)), *names)
        self.assertEqual(read(launch(None, 0, None)), [0, 0, 0, -1, -1, -1])
        self.assertEqual(read(launch(None, 4, 1)), [0, 4, 1, -1, -1, -1])
        # Launched on 188; the reload opened after it and saw it on its first board.
        self.assertEqual(read(launch(160, 4, 188), launch(192, 4, 192)), [160, 4, 188, -1, -1, -1])
        # A reload that read less does not take from what a run before it saw.
        self.assertEqual(read(launch(171, 2, 190, flight_speed=3, rival_flight_speed=6), launch(None, 1, None, flight_speed=1, rival_flight_speed=2)),
                         [171, 2, 0, -1, 3, 6])
        # The last launch is the Exoplanet's only once all four are done.
        self.assertEqual(read(launch(171, 3, 190)), [171, 3, 0, -1, -1, -1])
        # Only a run that read the flight says there was none.
        self.assertEqual(read(launch(171, 2, 190), launch(171, 2, 190, offworld_turn=None, flight_speed=None, rival_flight_speed=6)),
                         [171, 2, 0, 0, 0, 6])

    def test_the_last_victory_says_who_won_the_space_race(self):
        ended = lambda won, kind="VICTORY_TECHNOLOGY", turn=196: Told(outcome={"kind": "victory", "victory_type": kind, "won": won, "turn": turn})
        read = lambda *runs: of(game_progress.space_race(list(runs)), "space_lost", "space_won")
        self.assertEqual(read(ended(False)), [196, 0])
        self.assertEqual(read(ended(True)), [0, 196])
        self.assertEqual(read(ended(False), ended(True, turn=203), Told(outcome={"kind": "stopped", "turn": 210})), [0, 203])
        self.assertEqual(read(ended(False), ended(False, "VICTORY_CULTURE")), [0, 0])
        self.assertEqual(read(ended(False, turn=None)), [0, 0])

    def test_the_run_that_saw_the_most_space_people_leads(self):
        people = lambda offered, ours, share: Told(space_person_marks={"offered": offered, "ours": ours, "share": share})
        self.assertEqual(game_progress.space_people([people(1, 0, 10), people(3, 1, 42), people(3, 2, 50), Told()]),
                         {"space_offered": 3, "space_ours": 1, "space_share": 42})
        self.assertEqual(game_progress.space_people([people(0, None, None)]), {"space_offered": 0, "space_ours": 0, "space_share": -1})
        self.assertEqual(game_progress.space_people([people(None, 2, 9)]), {"space_offered": -1, "space_ours": -1, "space_share": -1})

    def test_the_first_run_that_names_a_screen_leads(self):
        dealt = lambda gene, arm: Told(screen_gene=gene, screen_arm=arm)
        self.assertEqual(game_progress.screen([dealt("", "on"), dealt("one", None), dealt("two", "off"), dealt("three", "on")]),
                         {"screen": "two", "arm": 0})
        self.assertEqual(game_progress.screen([dealt("one", "on")]), {"screen": "one", "arm": 1})

    def test_every_mod_of_a_game_is_named_once(self):
        self.assertEqual(game_progress.mods([Told(rival_mods=["b", "a"]), Told(), Told(rival_mods=["a"])]), {"rival_mods": ["a", "b"]})
        self.assertEqual(game_progress.mods([Told(rival_mods=[]), Told()]), {})


if __name__ == "__main__":
    unittest.main()
