"""Where a Science race's turns go: the reading of `tools/science_race.py`, on
small made-up event logs."""
import gzip
import io
import json
import shutil
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import science_race  # noqa: E402

EARTH, MOON, MARS, EXO = (project for project, _tech in science_race.LAUNCHES)
SEAT = {"kind": "seat", "local_player": 0, "civ": "CIVILIZATION_KOREA",
        "leader": "LEADER_SEONDEOK", "run": "made-up"}

#: A tree small enough to read: Rocketry needs Chemistry and Radio, the launch
#: technologies follow in a line, Castles is on no road.
TREE = [
    {"t": "TECH_WRITING", "requires": []},
    {"t": "TECH_CHEMISTRY", "requires": ["TECH_WRITING"]},
    {"t": "TECH_RADIO", "requires": ["TECH_WRITING"]},
    {"t": "TECH_ROCKETRY", "requires": ["TECH_CHEMISTRY", "TECH_RADIO"]},
    {"t": "TECH_SATELLITES", "requires": ["TECH_ROCKETRY"]},
    {"t": "TECH_NANOTECHNOLOGY", "requires": ["TECH_SATELLITES"]},
    {"t": "TECH_SMART_MATERIALS", "requires": ["TECH_NANOTECHNOLOGY"]},
    {"t": "TECH_OFFWORLD_MISSION", "requires": ["TECH_SMART_MATERIALS"]},
    {"t": "TECH_CASTLES", "requires": []},
    {"t": "TECH_STEALTH_TECHNOLOGY", "requires": ["TECH_ROCKETRY"]},
]
COSTS = {"TECH_WRITING": 20, "TECH_CHEMISTRY": 100, "TECH_RADIO": 100, "TECH_ROCKETRY": 200,
         "TECH_SATELLITES": 200, "TECH_NANOTECHNOLOGY": 300, "TECH_SMART_MATERIALS": 400,
         "TECH_OFFWORLD_MISSION": 500, "TECH_CASTLES": 50, "TECH_STEALTH_TECHNOLOGY": 300}


def city(cid=1, *, name="Seoul", pop=5, housing=9, production=10.0, science=5.0,
         districts=(), started=(), buildings=(), producing=None, sources="",
         specialists=(), unhappy=False, wonders=(), buildable=()):
    rows = [{"type": d, "complete": True, "pillaged": False} for d in districts]
    rows += [{"type": d, "complete": False, "pillaged": False} for d in started]
    return {"id": cid, "name": name, "pop": pop, "housing": housing,
            "production": production, "yields": {"science": science},
            "districts": rows, "buildings": list(buildings), "producing": producing,
            "yield_sources": {"science": sources, "production": "+7 from Worked Tiles"},
            "specialists": list(specialists),
            "happiness_yield_mult": -10 if unhappy else 0,
            "wonders": list(wonders), "buildable": list(buildable)}


def rival(player, *, techs=(), projects=(), svp=0, rate=0, science=50.0):
    return {"player": player, "civ": f"CIVILIZATION_RIVAL{player}",
            "tech_names": list(techs), "techs": len(techs), "science": science,
            "science_projects": list(projects), "science_victory_points": svp,
            "science_victory_points_per_turn": rate,
            "public_stats": {"city_count": 9, "population": 80, "production": 300}}


def board(turn, *, techs=(), science=10.0, cities=None, rivals=(), projects=(), svp=0,
          rate=0, research="TECH_WRITING", boosted=(), policies=(), available=(),
          governors=(), frame=0):
    return {"kind": "state", "turn": turn, "frame": frame, "techs": list(techs),
            "science": science, "culture": 3.0, "gold": 100, "gold_per_turn": 5,
            "cities": [city()] if cities is None else cities, "units": [],
            "rivals": list(rivals), "science_projects": list(projects),
            "science_victory_points": svp, "science_victory_points_needed": 25,
            "science_victory_points_per_turn": rate, "research": research,
            "boosted_techs": list(boosted), "research_tree": TREE,
            "research_quotes": [{"t": t, "c": c, "p": 0} for t, c in COSTS.items()
                                if t not in techs],
            "policies": list(policies), "available_policies": list(available),
            "governors": list(governors), "minors": [], "trade_routes": [],
            "trade_capacity": 1, "government": "GOVERNMENT_CHIEFDOM", "civics": []}


def lost_to(player, turn):
    return {"kind": "victory", "turn": turn, "won": False, "team": player,
            "victory_type": "VICTORY_TECHNOLOGY"}


def read(events, run="made-up"):
    return science_race.reading(science_race.read_events(events), run)


class Sources(unittest.TestCase):
    def test_the_game_text_becomes_labels(self):
        text = ("+1 from Outgoing Trade Routes\n+10 from Districts\n +10 from Campus\n"
                "+4.5 from Population\n+8 from Buildings\n +4 from University\n"
                " +2 from Library\n +2 from Palace\n-10(-2.3) from Amenities")
        got = science_race.science_sources(text)
        self.assertEqual(got["Population"], 4.5)
        self.assertEqual(got["Buildings"], 8.0)
        self.assertEqual(got["Buildings/Library"], 2.0)
        self.assertEqual(got["Districts/Campus"], 10.0)
        # A percentage line's effect is the bracket, not the percentage.
        self.assertEqual(got["Amenities"], -2.3)
        top = sum(v for k, v in got.items() if "/" not in k)
        self.assertAlmostEqual(top, 21.2)

    def test_a_label_drops_its_per_city_detail(self):
        got = science_race.science_sources(
            "+6.4 from Hwarang ( Governor with 6 Promotions)\n"
            "+2.3 from Hwarang ( Governor with 3 Promotions)")
        self.assertEqual(got, {"Hwarang": 8.7})

    def test_nothing_to_read_is_nothing(self):
        self.assertEqual(science_race.science_sources(None), {})
        self.assertEqual(science_race.science_sources("no figures here"), {})


class Categories(unittest.TestCase):
    def test_what_production_is_spent_on(self):
        cases = {
            None: "idle", "UNIT_SETTLER": "settler", "UNIT_BUILDER": "builder",
            "UNIT_WARRIOR": "military", "UNIT_SPY": "civilian",
            "DISTRICT_CAMPUS": "campus", "DISTRICT_SEOWON": "campus",
            "BUILDING_LIBRARY": "campus", "BUILDING_WALLS": "walls",
            "DISTRICT_SPACEPORT": "space", EXO: "space", "PROJECT_TERRESTRIAL_LASER": "space",
            "PROJECT_ENHANCE_DISTRICT_CAMPUS": "project", "BUILDING_MONUMENT": "center",
            "BUILDING_STATUE_LIBERTY": "wonder", "DISTRICT_THEATER": "other_district",
            "DISTRICT_INDUSTRIAL_ZONE": "industry", "BUILDING_BANK": "commerce",
        }
        for item, want in cases.items():
            self.assertEqual(science_race.category(item), want, item)


class Stretches(unittest.TestCase):
    """Our seat reaches Rocketry at t10 and launches at t40; the rival that
    wins had Rocketry at t6, launched at t30 and landed at t36."""

    def game(self):
        ours = ["TECH_WRITING"]
        events = [SEAT]
        for turn in range(1, 45):
            if turn == 10:
                ours = ours + ["TECH_CHEMISTRY", "TECH_RADIO", "TECH_ROCKETRY"]
            their = ["TECH_WRITING"] + (["TECH_ROCKETRY"] if turn >= 6 else [])
            their_projects = [EARTH, MOON, MARS, EXO] if turn >= 30 else []
            their_svp = max(0, (turn - 30) * 4) if turn >= 30 else 0
            mine = [EARTH, MOON, MARS, EXO] if turn >= 40 else []
            events.append(board(
                turn, techs=ours, rivals=[rival(3, techs=their, projects=their_projects,
                                                svp=their_svp, rate=4 if turn >= 30 else 0)]
                if turn >= 3 else [],
                projects=mine, svp=max(0, turn - 40), rate=1 if turn >= 40 else 0))
            if turn == 36:
                events.append(lost_to(3, 36))
                break
        return events

    def test_the_three_stretches_and_what_was_lost(self):
        # The game ends at t36, before our t40 launch: our launches and flight
        # are unknown, never guessed.
        r = read(self.game())
        self.assertEqual(r["ours"]["rocketry"], 10)
        self.assertIsNone(r["ours"]["launches"])
        self.assertIsNone(r["ours"]["flight"])
        self.assertEqual(r["rival"]["civ"], "CIVILIZATION_RIVAL3")
        self.assertEqual(r["rival"]["research"], 6)
        self.assertEqual(r["rival"]["launches"], 24)
        self.assertEqual(r["rival"]["flight"], 6)
        self.assertEqual(r["rival"]["landing"], 36)
        self.assertEqual(r["turns_lost"], {"research": 4, "launches": None,
                                           "flight": None, "landing": None})
        self.assertEqual(r["rival"]["flight_detail"]["speed_max"], 4)

    def test_a_technology_the_rival_had_when_first_met_is_an_upper_bound(self):
        events = [SEAT, board(1), board(2),
                  board(3, rivals=[rival(3, techs=["TECH_ROCKETRY"])]),
                  board(4, rivals=[rival(3, techs=["TECH_ROCKETRY", "TECH_SATELLITES"])]),
                  lost_to(3, 4)]
        r = read(events)
        self.assertEqual(r["rival"]["met"], 3)
        self.assertTrue(r["rival"]["rocketry_at_first_sight"])
        self.assertTrue(r["rival"]["techs"]["TECH_ROCKETRY"]["at_first_sight"])
        self.assertFalse(r["rival"]["techs"]["TECH_SATELLITES"]["at_first_sight"])

    def test_our_flight_is_projected_at_the_last_speed_seen(self):
        events = [SEAT]
        for turn in range(1, 16):
            launched = turn >= 5
            events.append(board(turn, projects=[EARTH, MOON, MARS, EXO] if launched else [],
                                svp=max(0, turn - 5), rate=1 if launched else 0,
                                rivals=[rival(3)]))
        events.append({"kind": "victory", "turn": 15, "won": False, "team": 3,
                       "victory_type": "VICTORY_CULTURE"})
        r = read(events)
        # 10 light years flown by t15 at 1 a turn: 15 more turns for the other 15.
        self.assertEqual(r["ours"]["expedition_launched"], 5)
        self.assertEqual(r["ours"]["landing"], 30)
        self.assertTrue(r["ours"]["landing_projected"])
        self.assertEqual(r["ours"]["flight"], 25)
        # A Culture winner is the winner, but there is no Science rival to split against.
        self.assertEqual(r["winner"]["player"], 3)
        self.assertIsNone(r["rival"])
        self.assertIsNone(r["turns_lost"])

    def test_a_science_win_lands_on_the_victory_turn(self):
        events = [SEAT]
        for turn in range(1, 9):
            events.append(board(turn, projects=[EARTH, MOON, MARS, EXO] if turn >= 2 else [],
                                svp=(turn - 2) * 4 if turn >= 2 else 0, rate=4))
        events.append({"kind": "victory", "turn": 8, "won": True, "team": 0,
                       "victory_type": "VICTORY_TECHNOLOGY"})
        r = read(events)
        self.assertTrue(r["won"])
        self.assertEqual(r["ours"]["landing"], 8)
        self.assertFalse(r["ours"]["landing_projected"])
        self.assertEqual(r["space"]["flight"]["speed_max"], 4)

    def test_a_stale_frame_never_rewrites_the_chronology(self):
        # A frame of turn 2 arrives after turn 3 has opened: it is not read.
        events = [SEAT, board(1), board(3, techs=["TECH_WRITING"]),
                  board(2, techs=["TECH_WRITING", "TECH_ROCKETRY"]), board(4, techs=["TECH_WRITING"])]
        r = read(events)
        self.assertIsNone(r["ours"]["rocketry"])
        self.assertEqual(r["last_turn"], 4)
        self.assertEqual([row[0] for row in r["series"]], [1, 3, 4])

    def test_no_board_no_reading(self):
        self.assertIsNone(read([SEAT, {"kind": "turn", "turn": 1}]))


class Research(unittest.TestCase):
    def test_boosts_the_road_and_what_was_off_it(self):
        events = [
            SEAT,
            board(1, science=10.0),
            # The boost lands and the technology finishes between two opening
            # boards: only a later frame of turn 2 ever lists it as boosted.
            board(2, science=10.0),
            board(2, science=10.0, boosted=["TECH_CHEMISTRY"], frame=1),
            board(3, science=20.0, techs=["TECH_WRITING", "TECH_CHEMISTRY"]),
            board(4, science=20.0, techs=["TECH_WRITING", "TECH_CHEMISTRY", "TECH_CASTLES"]),
            board(5, science=20.0, techs=["TECH_WRITING", "TECH_CHEMISTRY", "TECH_CASTLES",
                                          "TECH_RADIO"]),
            board(6, science=25.0, techs=["TECH_WRITING", "TECH_CHEMISTRY", "TECH_CASTLES",
                                          "TECH_RADIO", "TECH_ROCKETRY"]),
            # Off the road too, but after Rocketry: it cost the Rocketry date nothing.
            board(7, science=25.0, techs=["TECH_WRITING", "TECH_CHEMISTRY", "TECH_CASTLES",
                                          "TECH_RADIO", "TECH_ROCKETRY",
                                          "TECH_STEALTH_TECHNOLOGY"]),
        ]
        res = read(events)["research"]
        self.assertEqual(res["techs"], 6)
        self.assertEqual(res["boosted"], 1)
        self.assertNotIn("TECH_CHEMISTRY", res["not_boosted"])
        self.assertEqual(res["road_to_rocketry"], 4)
        self.assertEqual(res["road_not_boosted"], ["TECH_RADIO", "TECH_ROCKETRY", "TECH_WRITING"])
        self.assertEqual(res["off_road_before_rocketry"], ["TECH_CASTLES"])
        self.assertEqual(res["off_road_cost"], 50.0)
        # Castles took 50 science; the three turns before Rocketry made 20 each,
        # so skipping it would have brought Rocketry forward by 3 turns.
        self.assertEqual(res["off_road_turns"], 3)
        # Missed road boosts: 40% of 20 + 100 + 200 = 128 science, which is more
        # than all the science of the five turns before Rocketry (80).
        self.assertEqual(res["road_boosts_missed_turns"], 5)
        self.assertEqual(res["key"]["TECH_ROCKETRY"], 6)

    def test_a_technology_with_no_boost_is_not_a_missed_boost(self):
        tree = [{"t": "TECH_POTTERY", "requires": []},
                {"t": "TECH_WRITING", "requires": ["TECH_POTTERY"]},
                {"t": "TECH_ROCKETRY", "requires": ["TECH_WRITING"]}]
        events = [SEAT]
        for turn, techs in ((1, []), (2, ["TECH_POTTERY"]),
                            (3, ["TECH_POTTERY", "TECH_WRITING", "TECH_ROCKETRY"])):
            frame = board(turn, techs=techs)
            frame["research_tree"] = tree
            events.append(frame)
        res = read(events)["research"]
        self.assertEqual(res["road_to_rocketry"], 3)
        self.assertEqual(res["road_not_boosted"], ["TECH_ROCKETRY", "TECH_WRITING"])
        self.assertEqual(res["not_boosted"], ["TECH_ROCKETRY", "TECH_WRITING"])

    def test_an_empty_opening_board_with_an_order_is_not_an_idle_turn(self):
        events = [
            SEAT, board(1, research=None),
            {"kind": "order_verified", "order_kind": "research", "turn": 1,
             "verb": "TECH_WRITING"},
            board(2, research=None), board(2, research="TECH_WRITING", frame=1),
            board(3, research=None),  # nothing all turn, no order: idle
            board(4), board(5),
        ]
        self.assertEqual(read(events)["research"]["idle_turns"], 1)

    def test_research_off_the_launch_road_after_rocketry(self):
        # Castles is off the launch road as well, but came before Rocketry: it
        # belongs to the research stretch, not to this one.
        base = ["TECH_WRITING", "TECH_CASTLES", "TECH_CHEMISTRY", "TECH_RADIO", "TECH_ROCKETRY"]
        events = [SEAT, board(1, techs=["TECH_WRITING", "TECH_CASTLES"], science=100.0),
                  board(2, techs=base, science=100.0),
                  board(3, techs=base + ["TECH_STEALTH_TECHNOLOGY"], science=100.0),
                  board(4, techs=base + ["TECH_STEALTH_TECHNOLOGY", "TECH_SATELLITES"],
                        science=100.0),
                  board(5, techs=base + ["TECH_STEALTH_TECHNOLOGY", "TECH_SATELLITES",
                                         "TECH_NANOTECHNOLOGY", "TECH_SMART_MATERIALS"],
                        science=100.0)]
        res = read(events)["research"]
        self.assertEqual(res["off_launch_road_after_rocketry"], ["TECH_STEALTH_TECHNOLOGY"])
        self.assertEqual(res["off_launch_road_cost"], 300.0)
        self.assertEqual(res["off_launch_road_turns"], 3)
        self.assertTrue(res["smart_materials_reached"])

    def test_what_more_science_would_have_been_worth(self):
        techs = ["TECH_WRITING", "TECH_CHEMISTRY", "TECH_RADIO", "TECH_ROCKETRY"]
        events = [SEAT] + [board(turn, science=10.0) for turn in range(1, 61)]
        events.append(board(61, techs=techs, science=10.0))
        worth = read(events)["research"]["worth_at_rocketry"]
        self.assertEqual(worth["science_before"], 600.0)
        # 11 a turn covers the 600 during turn 55: known at t56, five turns early.
        self.assertEqual(worth["plus_10_percent_all_game"], 5)
        # 490 by t49, then 20 a turn: 610 during turn 55, the same five turns.
        self.assertEqual(worth["plus_10_a_turn_from_t50"], 5)
        self.assertEqual(worth["plus_10_a_turn_from_t100"], 0)
        self.assertIsNone(read(events)["research"]["worth_at_smart_materials"])


class Cities(unittest.TestCase):
    def test_marks_campus_turns_lags_and_the_ledger(self):
        campus = "DISTRICT_CAMPUS"
        text = "+4 from Districts\n +4 from Campus\n+2.5 from Population"
        events = [SEAT]
        for turn in range(1, 52):
            first = city(1, pop=6, housing=7, production=10.0, science=6.5, sources=text,
                         districts=[campus] if turn >= 20 else [],
                         buildings=(["BUILDING_LIBRARY"] if turn >= 30 else [])
                         + (["BUILDING_GOV_SPIES"] if turn >= 35 else []),
                         producing="DISTRICT_CAMPUS" if turn < 20 else "UNIT_SETTLER",
                         specialists=[campus, "DISTRICT_THEATER"],
                         wonders=[{"type": "BUILDING_PETRA", "x": 1, "y": 2}] if turn >= 40 else [])
            cities = [first]
            if turn >= 25:
                cities.append(city(2, name="Busan", pop=2, housing=5, production=4.0,
                                   science=1.0, unhappy=True, producing=None))
            events.append(board(turn, cities=cities, science=7.5,
                                rivals=[rival(3, science=60.0)]))
            if turn == 50:
                # The second city's order lands after the opening board.
                events.append(board(turn, cities=[first, city(2, producing="BUILDING_WALLS")],
                                    frame=1))
        events.append(lost_to(3, 51))
        r = read(events)
        self.assertEqual(r["founded"], [1, 25])
        self.assertEqual(r["plaza_buildings"], {"BUILDING_GOV_SPIES": 35})
        self.assertEqual(r["marks"]["50"]["winner"]["science"], 60.0)
        self.assertEqual(r["campus_turns"], [20])
        self.assertEqual(r["library_turns"], [30])
        self.assertEqual(r["city_lags"]["founded_to_campus"]["median"], 19)
        self.assertEqual(r["city_lags"]["campus_to_library"]["median"], 10)
        self.assertEqual(r["city_lags"]["cities_without_campus"], 1)
        self.assertEqual(r["wonders"], {"BUILDING_PETRA": 40})
        mark = r["marks"]["50"]
        self.assertEqual((mark["cities"], mark["population"], mark["campuses"],
                          mark["libraries"]), (2, 8, 1, 1))
        self.assertEqual(mark["housing_capped"], 1)   # 6 of 7; 2 of 5 is not
        self.assertEqual(mark["unhappy"], 1)
        self.assertEqual(mark["campus_specialists"], 1)
        self.assertEqual(mark["science_sources"]["Districts"], 4.0)
        self.assertEqual(mark["science_sources"]["Districts/Campus"], 4.0)
        self.assertEqual(mark["rival_best"]["science"], 60.0)
        self.assertEqual(mark["science_outside_cities"], 0.0)
        # Ledger t1-50: city 1 makes 10 a turn, 19 turns on the Campus and 31 on
        # Settlers; city 2 makes 4 a turn for 26 turns, idle but for Walls at t50.
        self.assertEqual(r["production"]["t1-50"],
                         {"campus": 190.0, "idle": 100.0, "settler": 310.0, "walls": 4.0})
        self.assertEqual(r["production"]["t51-100"], {"idle": 4.0, "settler": 10.0})


class Launches(unittest.TestCase):
    def game(self):
        pad = "DISTRICT_SPACEPORT"
        chain = [("TECH_ROCKETRY", 2), ("TECH_SATELLITES", 4), ("TECH_NANOTECHNOLOGY", 14),
                 ("TECH_SMART_MATERIALS", 15), ("TECH_OFFWORLD_MISSION", 24)]
        done = {EARTH: 9, MOON: 12, MARS: 17, EXO: 20}
        events = [SEAT]
        for turn in range(1, 27):
            techs = ["TECH_WRITING", "TECH_CHEMISTRY", "TECH_RADIO"] + [
                t for t, at in chain if turn >= at]
            producing = None
            if 3 <= turn < 6:
                producing = pad
            elif 6 <= turn < 9:
                producing = EARTH
            elif 9 <= turn < 12:
                producing = MOON
            elif 14 <= turn < 17:
                producing = MARS
            elif 17 <= turn < 20:
                producing = EXO
            elif turn >= 24:
                producing = "PROJECT_TERRESTRIAL_LASER"
            laser = [{"t": "PROJECT_TERRESTRIAL_LASER", "c": 300}] if turn >= 24 else []
            cities = [city(1, production=80.0, producing=producing,
                           districts=[pad] if turn >= 6 else [],
                           started=[pad] if 3 <= turn < 6 else [], buildable=laser),
                      city(2, name="Busan", production=50.0,
                           producing="PROJECT_ORBITAL_LASER" if turn >= 25 else None,
                           districts=[pad] if turn >= 22 else [])]
            launched = turn >= 20
            events.append(board(
                turn, techs=techs, cities=cities,
                projects=[p for p, at in done.items() if turn >= at],
                svp=max(0, turn - 20), rate=(2 if turn >= 26 else 1) if launched else 0))
        return events

    def test_each_launch_its_gate_and_the_lasers(self):
        space = read(self.game())["space"]
        self.assertEqual((space["spaceport_started"], space["spaceport"]), (3, 6))
        self.assertEqual(space["rocketry_to_spaceport"], 4)
        self.assertEqual((space["spaceports"], space["second_spaceport"]), (2, 22))
        earth, moon, mars, exo = space["launches"]
        self.assertEqual((earth["ready"], earth["last_gate"], earth["started"],
                          earth["finished"], earth["turns_after_ready"]),
                         (6, "spaceport", 6, 9, 3))
        self.assertEqual((moon["ready"], moon["last_gate"]), (9, "previous_launch"))
        self.assertEqual((mars["ready"], mars["last_gate"], mars["wait_to_start"]),
                         (14, "technology", 0))
        self.assertEqual((exo["ready"], exo["last_gate"], exo["finished"]),
                         (17, "previous_launch", 20))
        self.assertEqual(earth["city"], "Seoul")
        self.assertEqual(earth["city_production"], 80.0)
        self.assertEqual(space["pads_at_launch"], 1)
        self.assertFalse(space["laser_tech_by_launch"])
        self.assertEqual((space["laser_tech"], space["laser_offered"], space["laser_cost"]),
                         (24, 24, 300))
        self.assertEqual(space["launch_to_laser_offer"], 4)
        # t24, t25, t26 in Seoul and t25, t26 in Busan.
        self.assertEqual((space["laser_first_worked"], space["laser_city_turns"]), (24, 5))
        flight = space["flight"]
        # 6 light years by t26 at 2 a turn now: 19 left, 10 more turns.
        self.assertEqual((flight["launched"], flight["speed_max"], flight["landing"]),
                         (20, 2, 36))

    def test_the_batch_counts_what_each_median_stands_on(self):
        launched = read(self.game(), "launched")
        never = read([SEAT, board(1), board(2)], "never")
        b = science_race.batch([launched, never])
        self.assertEqual(b["games"], 2)
        self.assertEqual(b["stretches"]["research"]["ours"],
                         {"n": 1, "median": 2, "low": 2, "high": 2})
        self.assertEqual(b["stretches"]["launches"]["ours"]["median"], 18)
        self.assertIsNone(b["stretches"]["research"]["rival"])
        self.assertEqual(b["space"]["games_launched"], 1)
        self.assertEqual(b["space"]["games_with_laser_work"], 1)
        self.assertEqual(b["space"]["games_laser_tech_by_launch"], 0)
        self.assertEqual(b["launch_turns_after_ready"][EARTH]["median"], 3)
        self.assertEqual(b["research"]["games_with_rocketry"], 1)
        # Seoul makes 80 a turn (18 turns on the pad, the launches and a laser),
        # Busan 50 (2 turns on a laser); the other game is 20 of idle production.
        self.assertEqual(b["production_share"]["t1-50"]["space"], round(1540 / 3400, 3))
        text = science_race.batch_text(b)
        self.assertIn("2 games, 0 Science wins", text)
        self.assertIn("research   2 (n=1, 2..2)", text)


class Cards(unittest.TestCase):
    def test_rationalism_needs_an_active_building_in_the_qualifying_city(self):
        card = "POLICY_RATIONALISM"
        library = "BUILDING_LIBRARY"
        campus = dict(districts=["DISTRICT_CAMPUS"], buildings=[library])
        small = city(**campus, sources="+4 from Population\n+3 from Districts\n +3 from Campus")
        tall = city(**campus, pop=15)
        pillaged = city(**campus, pop=15)
        pillaged["districts"][0]["pillaged"] = True
        r = read([SEAT, board(1, available=[card]),
                  board(2, policies=[card], cities=[small, city(2, pop=15)]),
                  board(2, policies=[card], cities=[tall], frame=1),
                  board(3, policies=[card], cities=[tall]),
                  board(4, policies=[card], cities=[pillaged]),
                  board(5, policies=[card], cities=[dict(tall, pillaged_buildings=[library])]),
                  board(6, policies=[card], cities=[city(**campus)]),
                  board(7, policies=[card], cities=[]),
                  board(8, policies=[card], cities=[city(**campus), dict(tall, id=2)])])
        self.assertEqual(r["rationalism_turns"], {"eligible": 2, "no_recipient": 3, "unknown": 2})
        self.assertEqual(sum(r["rationalism_turns"].values()), r["policies"][card]["turns_held"])
        self.assertIn("3 with none apparent", science_race.timeline(r))

    def test_rationalism_unwinds_the_held_adjacency_card_and_pools_turns(self):
        def turn(t, district, building, label, adjacency, extra=()):
            sources = f"+4 from Population\n+{adjacency} from Districts\n +{adjacency} from {label}"
            c = city(districts=[district], buildings=[building], sources=sources)
            return board(t, policies=["POLICY_RATIONALISM", *extra], cities=[c])

        seowon = ("DISTRICT_SEOWON", "BUILDING_LIBRARY", "Seowon")
        maya = ("DISTRICT_OBSERVATORY", "BUILDING_UNIVERSITY", "Observatory")
        a = read([SEAT, turn(1, *seowon, 4),
                  turn(2, *seowon, 6, ["POLICY_NATURAL_PHILOSOPHY"]),
                  turn(3, *maya, 8, ["POLICY_FIVE_YEAR_PLAN"])])
        b = read([SEAT, turn(1, *maya, 4, ["POLICY_FIVE_YEAR_PLAN"]),
                  dict(turn(2, *seowon, 4, ["POLICY_NATURAL_PHILOSOPHY"]), policy_slots=3)])
        self.assertEqual(a["rationalism_turns"], {"eligible": 2, "no_recipient": 1, "unknown": 0})
        totals = science_race.batch([a, b])
        self.assertEqual(totals["rationalism_turns"],
                         {"eligible": 2, "no_recipient": 2, "unknown": 1})
        self.assertIn("Rationalism held for 5 observed turns", science_race.batch_text(totals))

    def test_turns_a_card_was_held_of_the_turns_it_could_be(self):
        card = "POLICY_RATIONALISM"
        pingala = {"type": "GOVERNOR_THE_EDUCATOR", "city": 1, "established": True,
                   "promotions": ["GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"]}
        events = [SEAT, board(1), board(2, available=[card]),
                  board(3, available=[card], policies=[card], governors=[pingala]),
                  board(4, available=[card], governors=[pingala]),
                  {"kind": "order_verified", "order_kind": "purchase", "turn": 4,
                   "verb": "BUILDING_LIBRARY", "subject": 1},
                  {"kind": "order_verified", "order_kind": "purchase_faith", "turn": 4,
                   "verb": "UNIT_ROCK_BAND", "subject": 1},
                  {"kind": "gp", "turn": 4, "class": "GREAT_PERSON_CLASS_ENGINEER",
                   "individual": "GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV", "action": "moving"},
                  {"kind": "improved", "turn": 4, "im": "IMPROVEMENT_MINE"}]
        r = read(events)
        self.assertEqual(r["policies"][card], {"available": 2, "first_held": 3,
                                               "turns_held": 1, "turns_available": 3})
        self.assertNotIn("POLICY_NATURAL_PHILOSOPHY", r["policies"])
        self.assertEqual(r["pingala"]["appointed"], 3)
        self.assertEqual(r["pingala"]["titles"], {"researcher": 3, "space_initiative": None})
        self.assertEqual(r["purchases"], {"faith:civilian": 1, "gold:campus": 1})
        self.assertEqual(r["great_people"], {"GREAT_PERSON_CLASS_ENGINEER":
                                             ["GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV"]})
        self.assertEqual(r["improved"]["t1-50"], 1)
        self.assertEqual(r["governments"], [(1, "GOVERNMENT_CHIEFDOM")])


class Runs(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="science-race-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)

    def write(self, name, events, *, gz, lane="science"):
        run = self.root / name
        run.mkdir()
        text = "".join(json.dumps(e) + "\n" for e in events)
        if gz:
            with gzip.open(run / "events.jsonl.gz", "wt") as handle:
                handle.write(text)
        else:
            (run / "events.jsonl").write_text(text + '{"kind": "state", "turn": 9')  # torn line
        (run / "summary.json").write_text(json.dumps({"victory_target": lane}))
        return run

    def test_a_run_directory_plain_or_gzipped_and_the_command_line(self):
        events = [SEAT, board(1), board(2, techs=["TECH_WRITING", "TECH_ROCKETRY"])]
        plain = self.write("plain", events, gz=False)
        packed = self.write("packed", events, gz=True)
        self.write("other-lane", events, gz=True, lane="religious")
        (self.root / "no-log").mkdir()
        self.assertEqual(science_race.run_reading(plain)["run"], "plain")
        self.assertEqual(science_race.run_reading(packed)["ours"]["rocketry"], 2)
        self.assertEqual(science_race.run_reading(packed / "events.jsonl.gz")["run"], "packed")
        self.assertIsNone(science_race.run_reading(self.root / "no-log"))

        out = io.StringIO()
        with redirect_stdout(out):
            science_race.main(["--root", str(self.root), "--lane", "science", "--json"])
        data = json.loads(out.getvalue())
        self.assertEqual([g["run"] for g in data["games"]], ["packed", "plain"])
        self.assertEqual(data["batch"]["games"], 2)

        out = io.StringIO()
        with redirect_stdout(out):
            science_race.main([str(plain)])
        self.assertIn("to Rocketry", out.getvalue())
        self.assertIn("rocketry t2", out.getvalue())

        out = io.StringIO()
        with redirect_stdout(out):
            science_race.main(["--root", str(self.root)])
        self.assertIn("3 games", out.getvalue())


if __name__ == "__main__":
    unittest.main()
