#!/usr/bin/env python3
"""The fitted victory clocks: the record of the fit, the table the engine reads, and the fit itself.

The first half needs no numpy and so runs wherever the tools tests run. It holds the checked-in
table to the checked-in record and the record to what the write-up says of it. The second half
fits clocks to made-up games whose answer is known, and is skipped where numpy is missing.
"""
import itertools
import json
import math
import os
import re
import sys
import unittest
import zlib

TOOLS = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(TOOLS)
sys.path.insert(0, os.path.join(TOOLS, "victory_clock_fit"))

import emit  # noqa: E402

try:
    import numpy as np
except ImportError:  # the fit itself needs numpy; the record's checks do not
    np = None

RECORD = os.path.join(TOOLS, "victory_clock_fit", "clock_model.json")
ACCELERATION = os.path.join(TOOLS, "victory_clock_fit", "acceleration.json")
FRESH = os.path.join(TOOLS, "victory_clock_fit", "fresh.json")
TABLE = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "clock_model.rs")
READINGS = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "learned_clock.rs")
ENGINE_TESTS = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "learned_clock", "tests.rs")
# A turn limit, its speed's own, and the tenths of that it is short by, rounded up: the
# pairs the engine's test and the fit's are both held to.
SHORT_LIMITS = [(249, 250, 1), (225, 250, 1), (224, 250, 2), (200, 250, 2), (190, 250, 3),
                (175, 250, 3), (174, 250, 4), (150, 250, 4), (400, 500, 2), (1350, 1500, 1)]
SPEED_LIMITS = {"online": 250, "quick": 330, "standard": 500, "epic": 750, "marathon": 1500}
# The things of a player's own in a setup, as the record names them and as the engine's
# `Setting` does.
SETUP_KINDS = {"start_era": "StartEra", "map_size_smaller": "MapSmaller", "map_size_larger": "MapLarger",
               "longer_turn_limit": "LongerTurnLimit", "shorter_turn_limit": "ShorterTurnLimit",
               "required_victories": "VictoriesNeeded", "teams": "Teams"}
# The kinds carried or not, whatever value they were played at; every other is carried as far
# as each value on the way read closer (a turn limit short of the speed's own by the tenths
# it is short).
WHOLE_KINDS = ("longer_turn_limit", "teams")
# How far the record carries the fit of the engine's own games to a setup of the player's own.
SETTINGS_TOGETHER = 3
SETUPS_CARRIED = {"map_size_smaller": 1, "map_size_larger": 2, "start_era": 1,
                  "longer_turn_limit": True, "shorter_turn_limit": 3,
                  "required_victories": 1, "teams": True}
# ... and by the fit that reads the setup, each game of them read by a fit made without it.
SET_UP_CARRIED = {"map_size_smaller": 1, "map_size_larger": 2, "start_era": 8,
                  "longer_turn_limit": True, "shorter_turn_limit": 3,
                  "required_victories": 2, "teams": True}
MERCY_RULE_CARRIED = True


def record():
    with open(RECORD) as handle:
        return json.load(handle)


def turns(model, readings, offset):
    """`Model::turns` in learned_clock.rs, in plain Python."""
    inputs = []
    for slot, reading in enumerate(model["index"]):
        value = readings[reading] if math.isfinite(readings[reading]) else 0.0
        value = min(max(value, model["low"][slot]), model["high"][slot])
        inputs.append((value - model["mean"][slot]) / model["scale"][slot])
    answer = model["bias"] + sum(w * x for w, x in zip(model["linear"], inputs))
    for row, weight in zip(model["hidden"], model["out"]):
        answer += weight * math.tanh(row[-1] + sum(w * x for w, x in zip(row, inputs)))
    return max(math.exp(min(max(answer, -8.0), 12.0)) - offset, 0.0)


def game_of(run):
    """The least a replayed game of Civilization VI carries."""
    return {"schema": "civvis-odds-v1", "source": "host-replay", "run": run, "players": 2,
            "winners": [0], "end_turn": 90, "max_turns": 250, "speed": "GAMESPEED_ONLINE",
            "difficulty": "DIFFICULTY_DEITY", "victory": "VICTORY_CONQUEST",
            "reading_names": {}, "samples": []}


def reach(kind, closer):
    """How far a kind of setup is carried from which of its values read closer (`fit.reach`,
    written out again so the record is held to the rule where numpy is missing)."""
    if kind in WHOLE_KINDS:
        return bool(closer) and all(closer.values())
    far = 1 if kind == "required_victories" else 0
    while closer.get(far + 1):
        far += 1
    return far


def alone(carried, kind, value):
    """Whether one thing of the player's own is carried by itself, set as far as `value`
    (`fit.alone`, written out again)."""
    far = carried.get(kind, 0)
    return bool(far) if kind in WHOLE_KINDS else value <= far


def corpus_road(name):
    """A road's place in the corpus's order of them."""
    return emit.ROADS.index(name)


def roads_of(models):
    """The roads a fit has a clock for, as the record names its regimes."""
    named = {"science": "science", "culture": "culture", "religion": "religious",
             "diplomacy": "diplomatic", "domination": "domination"}
    return {named[regime.split("_")[0]] for regime in models}


def reads_closer(held, fewest):
    """Whether a group of games read closer by the fit that reads the setup than by the
    forecaster (`fit.closer`, written out again): enough games, no further on any measure and
    closer on one. The measures are the two headline means and, where seats finished roads
    short of winning, those roads' own clocks."""
    before, after = held["before"], held["after"]
    pairs = [(before["winner_mean"], after["winner_mean"]),
             (before["phases"]["all"]["mean"], after["phases"]["all"]["mean"])]
    if "banked" in before:
        pairs.append((before["banked"]["mean"], after["banked"]["mean"]))
    return (held["games"] >= fewest and all(a <= b for b, a in pairs)
            and any(a < b for b, a in pairs))


def both_means(measured):
    return measured["winner_mean"] + measured["phases"]["all"]["mean"]


def together_reach(carried, closer):
    """How many things of the player's own at once the fit is carried to (`fit.together_reach`
    and `fit.together_asked`, written out again): two when every pair of carried kinds that
    one game can have read closer, three when every three did as well."""
    apart = ({"map_size_smaller", "map_size_larger"}, {"longer_turn_limit", "shorter_turn_limit"})
    kinds = [kind for kind in ("map_size_smaller", "map_size_larger", "start_era",
                               "longer_turn_limit") if carried.get(kind)]
    at_once, asked = 1, {}
    for count in (2, 3):
        asked[str(count)] = [list(combo) for combo in itertools.combinations(kinds, count)
                             if not any(pair <= set(combo) for pair in apart)]
    for count in (2, 3):
        if not asked[str(count)] or not all(closer.get(" with ".join(combo)) for combo in asked[str(count)]):
            break
        at_once = count
    return at_once, asked


def squeezed(text):
    """Rust source with the layout rustfmt chooses taken out: no blank space, and no comma
    before a closing bracket."""
    return re.sub(r",([\]})])", r"\1", re.sub(r"\s+", "", text))


class RecordTest(unittest.TestCase):
    def test_the_table_is_the_record_written_out(self):
        with open(TABLE) as handle:
            table = handle.read()
        self.assertEqual(squeezed(table), squeezed(emit.rust(record())))

    def test_the_regimes_are_the_engines_in_its_order(self):
        with open(READINGS) as handle:
            source = handle.read()
        names = re.findall(r'Self::\w+ => "(\w+)",', source.split("const fn name(self)")[1].split("}")[0])
        self.assertEqual(names, emit.REGIMES)
        self.assertEqual(record()["regimes"], emit.REGIMES)

    def test_every_recorded_row_gives_the_recorded_answer(self):
        rec = record()
        self.assertGreaterEqual(len(rec["checks"]), 20)
        for check in rec["checks"]:
            model = rec["models"][check["regime"]]
            got = turns(model, check["readings"], rec["log_offset"])
            self.assertAlmostEqual(got, check["turns"], delta=1e-9 * (1 + check["turns"]), msg=check["regime"])

    def test_every_road_the_games_were_won_by_has_a_fitted_clock(self):
        rec = record()
        models = rec["models"]
        self.assertEqual(sorted(set(models) - set(emit.REGIMES)), [])
        for regime in emit.REGIMES:
            if regime == "domination" and regime not in models:
                continue        # too few games won by it: the forecaster keeps that road
            if regime in ("science_unseen", "science_unmet"):
                # Read where a board shows none of a seat's cities that could launch, or
                # nothing of the seat at all: a mirror's regimes. A board of the engine's
                # own games shows every seat's.
                self.assertNotIn(regime, models)
                continue
            self.assertIn(regime, sorted(models))
            model = models[regime]
            width = len(model["index"])
            for key in ("low", "high", "mean", "scale", "linear"):
                self.assertEqual(len(model[key]), width, (regime, key))
            self.assertEqual(len(model["hidden"]), len(model["out"]), regime)
            self.assertTrue(all(len(row) == width + 1 for row in model["hidden"]), regime)
            self.assertTrue(all(scale > 0 for scale in model["scale"]), regime)
            # Every regime is told the table's shape and then the game's setup, last.
            names, setup = rec["reading_names"][regime], rec["setup_readings"]
            self.assertEqual(names[-len(setup):], setup, regime)
            self.assertEqual(names[-len(setup) - 3:-len(setup)], rec["shape"], regime)

    def test_the_fitted_clocks_beat_the_forecasters_at_the_stock_table(self):
        """What the write-up says of the table a first visit opens on, read off the record
        it cites. Every game is scored by clocks fitted on the four parts it is not in."""
        rec = record()
        self.assertEqual(rec["folds"], 5)
        held = rec["held_out"]["stock"]
        before, after = held["before"], held["after"]
        self.assertGreaterEqual(held["games"], 2000)
        # The winner's own clock: about a third of the miss, and there to be read.
        self.assertLess(after["winner_mean"], 0.4 * before["winner_mean"])
        self.assertLess(after["winner_unpriced"], 0.02)
        self.assertGreater(before["winner_unpriced"], 0.4)
        for road in ("science", "culture", "religious", "diplomatic"):
            self.assertLess(after["roads"][road]["mean"], 0.55 * before["roads"][road]["mean"], road)
        # The soonest clock on the table against the turn the game really ended.
        table_before, table_after = before["phases"]["all"], after["phases"]["all"]
        self.assertLess(table_after["mean"], 0.65 * table_before["mean"])
        self.assertGreater(table_after["right"], 2.0 * table_before["right"])
        self.assertLess(abs(table_after["bias"]), 4.0)
        self.assertGreater(table_before["bias"], 10.0)
        for phase, scores in after["phases"].items():      # at every stage of a game
            if scores["n"] >= 50:
                self.assertLess(scores["mean"], before["phases"][phase]["mean"], phase)
        # Both gains are outside what another draw of games would give.
        for key in ("winner_mean", "soonest_mean"):
            self.assertGreater(held["interval"][key]["gain"][0], 5.0, key)
            self.assertLess(held["interval"][key]["after"][1], held["interval"][key]["before"][0], key)
        # The price: a seat that did not win has a clock on every road now, and some of
        # those had run out when the game ended.
        for road in ("science", "culture", "religious", "diplomatic"):
            late = after["losers"][road]
            self.assertLess(late["early"], 0.13, road)
            self.assertTrue(5.0 <= late["by"] <= 14.0, road)

    def test_the_fitted_clocks_are_the_closer_at_the_other_tables_too(self):
        """Every game played at another size, speed or difficulty, taken together."""
        held = record()["held_out"]["other_tables"]
        before, after = held["before"], held["after"]
        self.assertGreaterEqual(held["games"], 1000)
        self.assertLess(after["winner_mean"], 0.65 * before["winner_mean"])
        self.assertLess(after["winner_unpriced"], 0.02)
        self.assertLess(after["phases"]["all"]["mean"], 0.5 * before["phases"]["all"]["mean"])
        self.assertLess(abs(after["phases"]["all"]["bias"]), 4.0)
        self.assertGreater(after["phases"]["all"]["right"], 1.5 * before["phases"]["all"]["right"])
        for key in ("winner_mean", "soonest_mean"):
            self.assertGreater(held["interval"][key]["gain"][0], 8.0, key)

    def test_every_table_published_to_reads_closer_taken_together(self):
        held = record()["held_out"]["published"]
        before, after = held["before"], held["after"]
        self.assertGreaterEqual(held["games"], 3300)
        self.assertLess(after["winner_mean"], 0.45 * before["winner_mean"])
        self.assertLess(after["phases"]["all"]["mean"], 0.6 * before["phases"]["all"]["mean"])
        for key in ("winner_mean", "soonest_mean"):
            self.assertGreater(held["interval"][key]["gain"][0], 10.0, key)

    def test_the_fit_carries_to_values_it_never_saw_together(self):
        """For each two of the three axes: every pair of values but the stock table's own,
        its games scored by clocks fitted on games none of which had the two together."""
        rec = record()
        apart = rec["held_out"]["pairs_apart"]
        self.assertEqual(sorted(apart), ["seats with difficulty", "seats with speed", "speed with difficulty"])
        for kind, held in apart.items():
            before, after = held["before"], held["after"]
            self.assertGreaterEqual(held["games"], 800, kind)
            self.assertGreaterEqual(held["pairs"], 30, kind)
            self.assertLess(after["winner_mean"], 0.7 * before["winner_mean"], kind)
            self.assertLess(after["phases"]["all"]["mean"], 0.5 * before["phases"]["all"]["mean"], kind)
            self.assertLess(after["winner_unpriced"], 0.02, kind)
            for key in ("winner_mean", "soonest_mean"):
                self.assertGreater(held["interval"][key]["gain"][0], 7.0, (kind, key))
            # Two values first seen together cost the winner's clock a few turns against the
            # same tables scored with the pair fitted on, and no more.
            together = rec["held_out"]["other_tables"]["after"]["winner_mean"]
            self.assertLess(after["winner_mean"], together + 3.0, kind)
        self.assertEqual(rec["tables"]["together_needed"], [])

    def rule_holds(self, part, levels, name, more=()):
        """The rule a fit's list of tables is made by, worked again from its part of the
        record: a size, a speed or a difficulty is carried on enough games that the fitted
        clocks read closer, on the winner's clock and on the table's soonest; a shape is
        published to when its three are carried and every two of them were played together."""
        rule, axes = part["tables"], part["held_out"]["by_axis"]
        self.assertGreaterEqual(rule["fewest_games"], 40)
        self.assertGreaterEqual(rule["fewest_together"], 8)

        def carried(axis):
            return [value for value, scores in axes[axis].items()
                    if scores["games"] >= rule["fewest_games"]
                    and scores["after"]["winner"] < scores["before"]["winner"]
                    and scores["after"]["soonest"] < scores["before"]["soonest"]]

        self.assertEqual(sorted(str(seats) for seats in rule["seats"]), sorted(carried("seats")))
        self.assertEqual(sorted(rule["speeds"]), sorted(carried("speed")))
        self.assertEqual(sorted(rule["difficulties"]), sorted(carried("difficulty")))
        for speed in rule["speeds"]:
            self.assertEqual(rule["turn_limits"][speed], SPEED_LIMITS[speed])
        # Each two of a shape's values were played together, unless games of that kind of
        # pair, scored by clocks fitted on games that never had the two together, were still
        # the closer beyond chance.
        kinds = ["seats with speed", "seats with difficulty", "speed with difficulty"]
        apart = part["held_out"].get("pairs_apart", {})
        needed = [kind for kind in kinds
                  if not (kind in apart and apart[kind]["games"] >= rule["fewest_games"]
                          and apart[kind]["interval"]["winner_mean"]["gain"][0] > 0
                          and apart[kind]["interval"]["soonest_mean"]["gain"][0] > 0)]
        self.assertEqual(rule["together_needed"], needed)
        shapes = []
        for seats in rule["seats"]:
            for speed in rule["speeds"]:
                for level in rule["difficulties"]:
                    pairs = dict(zip(kinds, (f"seats {seats}, {speed}", f"seats {seats}, {level}",
                                             f"{speed}, {level}")))
                    if all(rule["together"].get(pairs[kind], 0) >= rule["fewest_together"] for kind in needed):
                        shapes.append([seats, SPEED_LIMITS[speed], levels.index(level)])
        self.assertEqual(rule["published"], shapes)
        self.assertEqual(rule["published"], sorted(rule["published"]))
        with open(TABLE) as handle:
            table = squeezed(handle.read())
        # The engine's list: these, and any table published to by another rule (`more`).
        every = sorted(rule["published"] + list(more))
        listed = "".join(f"({a},{b},{c})," for a, b, c in every)
        self.assertIn(f"{name}:[(usize,u32,usize);{len(every)}]=[{listed[:-1]}];", table)
        # A road keeps its fitted clock only if enough games were won by it at a size the
        # fit is carried to, and its clocks did not read the games further out than the
        # forecaster's: the seats that won by it, or the table's soonest clock.
        left = part.get("roads_left", {})
        for road, held in left.items():
            winner, soonest = held["winner"], held["soonest"]
            self.assertTrue((None not in winner and winner[1] > winner[0]) or soonest[1] > soonest[0], road)
            for regime in held["regimes"]:
                self.assertEqual(roads_of([regime]), {road})
        for regime in emit.REGIMES:
            won = part["won_at_size"][regime] >= part["fewest_winning_games"]
            kept = won and not (roads_of([regime]) & set(left))
            self.assertEqual(regime in part["models"], kept, regime)
        self.assertGreaterEqual(part["fewest_winning_games"], 20)

    def test_a_shape_is_published_to_only_where_its_games_were_the_closer(self):
        rec = record()
        self.rule_holds(rec, rec["levels"], "TABLES")
        rule = rec["tables"]
        self.assertIn([6, 250, rec["levels"].index("prince")], rule["published"])
        # Every size the setup offers, every speed and every difficulty: no two of them have
        # to have been played together, so every shape of them.
        self.assertEqual(rule["seats"], list(range(2, 13)))
        self.assertEqual(rule["speeds"], ["online", "quick", "standard", "epic", "marathon"])
        self.assertEqual(rule["difficulties"], rec["levels"])
        self.assertEqual(len(rule["published"]), 11 * 5 * 8)
        # Settler read no closer for the seat that wins on its first 71 games and kept the
        # forecaster; on 115 it reads closer by both measures, and is carried like the rest.
        settler = rec["held_out"]["by_axis"]["difficulty"]["settler"]
        self.assertGreaterEqual(settler["games"], 115)
        self.assertLess(settler["after"]["winner"], settler["before"]["winner"])
        self.assertLess(settler["after"]["soonest"], 0.65 * settler["before"]["soonest"])

    def test_mirrored_games_have_a_fit_of_their_own_by_the_same_rule(self):
        """Recorded games of Civilization VI, replayed through the mirror: fitted on their
        own, scored five parts apart, and published where they read closer."""
        rec = record()
        mirror = rec["mirror"]
        self.rule_holds(mirror, rec["levels"], "MIRROR_TABLES", mirror["small_tables"]["published"])
        self.assertEqual(len(mirror["tables"]["together_needed"]), 3)     # nothing waived
        # The fit of the engine's own games reads the same boards no closer than the
        # forecaster for the seat that wins, and further for the table: a mirror is not read
        # by it.
        played = mirror["held_out"]["played_fit"]
        self.assertEqual(played["games"], mirror["corpus"]["pools"]["host"])
        self.assertLess(played["interval"]["winner_mean"]["gain"][0], 0.0)
        self.assertLess(played["interval"]["soonest_mean"]["gain"][1], -5.0)
        self.assertEqual(mirror["corpus"]["own_turn_limit"], 21)
        # Games the game played on autoplay replay to no reading and are counted apart: the
        # table the fit is published at has the games with a board to read, well past forty.
        self.assertGreaterEqual(mirror["corpus"]["without_readings"], 147)
        self.assertGreaterEqual(mirror["tables"]["together"]["seats 6, deity"], 89)
        self.assertEqual(mirror["held_out"]["published"]["games"], mirror["tables"]["together"]["seats 6, deity"])
        self.assertEqual(mirror["tables"]["published"], [[6, 250, rec["levels"].index("deity")]])
        self.assertEqual(mirror["corpus"]["pools"], {"host": sum(mirror["corpus"]["seats"].values())})
        self.assertGreaterEqual(mirror["corpus"]["pools"]["host"], 130)
        # A straight line for every regime, and only the roads enough games were won by.
        self.assertEqual(sorted(mirror["models"]),
                         ["diplomacy", "diplomacy_open", "science_build", "science_flight",
                          "science_unmet", "science_unseen"])
        # Twenty games won by Religion make its regimes eligible, fourteen of them the
        # mirror's own seat's at Prince: fitted, they read a Religious winner four times
        # further out than the forecaster, and the road is left to it. So are the duels'
        # conquests, which put the table's soonest clock further out.
        self.assertEqual(sorted(mirror["roads_left"]), ["domination", "religious"])
        self.assertGreaterEqual(mirror["won_at_size"]["religion"], mirror["fewest_winning_games"])
        self.assertGreater(mirror["roads_left"]["religious"]["winner"][1],
                           3 * mirror["roads_left"]["religious"]["winner"][0])
        self.assertTrue(all(not model["hidden"] for model in mirror["models"].values()))
        for check in mirror["checks"]:
            model = mirror["models"][check["regime"]]
            got = turns(model, check["readings"], rec["log_offset"])
            self.assertAlmostEqual(got, check["turns"], delta=1e-9 * (1 + check["turns"]))
        self.assertGreaterEqual(len(mirror["checks"]), 12)
        held = mirror["held_out"]["published"]
        before, after = held["before"], held["after"]
        self.assertGreaterEqual(held["games"], 70)
        self.assertLess(after["winner_mean"], 0.5 * before["winner_mean"])
        self.assertLessEqual(after["winner_unpriced"], before["winner_unpriced"])
        for road in ("science", "diplomatic"):
            self.assertLess(after["roads"][road]["mean"], 0.6 * before["roads"][road]["mean"], road)
        self.assertLess(after["roads"]["diplomatic"]["unpriced"], 0.02)
        self.assertLess(after["phases"]["all"]["mean"], 0.8 * before["phases"]["all"]["mean"])
        self.assertGreater(after["phases"]["all"]["right"], before["phases"]["all"]["right"])
        for key in ("winner_mean", "soonest_mean"):
            self.assertGreater(held["interval"][key]["gain"][0], 2.0, key)
        # A rival the seat has met and not found is read from its reported figures
        # (`science_unseen`), and one it has not met from the turn and the table
        # (`science_unmet`): the seat that goes on to win by Science has a clock on every
        # reading, where the forecaster had one on under half.
        self.assertGreater(before["roads"]["science"]["unpriced"], 0.5)
        self.assertEqual(after["roads"]["science"]["unpriced"], 0.0)
        # Duels and the lower difficulties were recorded too, read no closer, and keep the
        # forecaster's clocks.
        axes = mirror["held_out"]["by_axis"]
        self.assertGreaterEqual(axes["seats"]["2"]["games"], 40)
        self.assertNotIn(2, mirror["tables"]["seats"])
        self.assertEqual(mirror["tables"]["difficulties"], ["deity"])

    def test_a_rival_met_and_not_found_is_read_from_its_reported_figures(self):
        """A mirror is told a met rival's science, technologies and launches, and until it
        finds one of the rival's cities that could launch, the Science road had no clock
        for that rival at all. `science_unseen` reads the road from the reported figures.
        It fills a road in, so there is no clock of the forecaster's to hold it against:
        it is kept when, on clocks made without each game's part, the table's soonest clock
        is the closer for it by the whole 95% interval at the tables the mirror's fit is
        published at, and the clocks it gives the seats that went on to win by Science are
        no further out than the forecaster's are where it has one."""
        rec = record()
        mirror = rec["mirror"]
        held = mirror["filling"]["science_unseen"]
        low, high = held["interval"]["soonest_mean"]["gain"]
        winners = held["winners"]
        kept = (held["games"] >= mirror["tables"]["fewest_games"] and low > 0
                and winners["rows"] > 0 and winners["mean"] <= winners["forecaster"])
        self.assertEqual(held["kept"], kept)
        self.assertEqual("science_unseen" in mirror["models"], kept)
        self.assertTrue(kept)
        self.assertEqual(held["games"], mirror["held_out"]["published"]["games"])
        # What it adds: a clock for the seat that wins on a twelfth more of its readings,
        # under half as far out as the forecaster's Science clocks, and the table's soonest
        # clock two thirds of a turn closer. It is judged before the regime that reads a
        # rival not met, and without that one's clocks on either side.
        without, with_it = held["without"], held["with"]
        self.assertEqual(with_it, mirror["filling"]["science_unmet"]["without"])
        self.assertLess(with_it["winner_unpriced"], without["winner_unpriced"] - 0.07)
        self.assertGreaterEqual(winners["rows"], 250)
        self.assertGreaterEqual(winners["games"], 40)
        self.assertLess(winners["mean"], 0.5 * winners["forecaster"])
        self.assertLess(abs(winners["bias"]), 1.0)
        self.assertLess(with_it["phases"]["all"]["mean"], without["phases"]["all"]["mean"] - 0.6)
        self.assertGreater(low, 0.3)
        self.assertGreater(high, 1.2)
        self.assertLessEqual(with_it["winner_mean"], without["winner_mean"])
        for phase in ("t0-50", "t50-100", "t100-150", "t150-200"):
            self.assertLess(with_it["phases"][phase]["mean"], without["phases"][phase]["mean"], phase)
        # The seats it reads that did not win: one in seven of its clocks, and of the
        # road's others, had run out when the game ended.
        self.assertLess(with_it["losers"]["science"]["early"], 0.15)
        self.assertLess(with_it["losers"]["science"]["early"] - without["losers"]["science"]["early"], 0.011)
        # The fit learns from every mirrored seat with science to read, and reads the
        # regime's own readings: none of the setup, none of the cities on the board.
        model = mirror["models"]["science_unseen"]
        self.assertGreaterEqual(model["winners"], 1100)
        self.assertGreaterEqual(model["rows"], 14000)
        self.assertEqual(model["hidden"], [])
        self.assertEqual(model["readings"],
                         ["frac", "left", "cities_reported", "score_share", "science", "known",
                          "science_growth", "done", "research_flat", "research_grown", "tree_flat",
                          "tree_grown", "level"])
        # The fits of the engine's own games have no model of it.
        self.assertNotIn("science_unseen", rec["models"])
        self.assertNotIn("science_unseen", rec["set_up"]["models"])
        self.assertEqual(rec["won_at_size"]["science_unseen"], 0)

    def test_a_rival_not_met_is_read_from_the_turn_and_the_table(self):
        """A mirror knows nothing of a rival it has not met: no science, no technology, no
        city. At the table of Firaxis's rivals the mirror's fit is published at, that seat is
        the one that goes on to win on three in ten of the winner's readings, and it had no
        clock at all. `science_unmet` reads its Science road from the turn and the table:
        when a rival nothing was known of went on to launch from here. It fills a road in
        and is kept by the same rule as the regime that reads a rival met and not found,
        judged after it and with its clocks in place."""
        rec = record()
        mirror = rec["mirror"]
        self.assertEqual(sorted(mirror["filling"]), ["science_unmet", "science_unseen"])
        held = mirror["filling"]["science_unmet"]
        low, high = held["interval"]["soonest_mean"]["gain"]
        winners = held["winners"]
        kept = (held["games"] >= mirror["tables"]["fewest_games"] and low > 0
                and winners["rows"] > 0 and winners["mean"] <= winners["forecaster"])
        self.assertEqual(held["kept"], kept)
        self.assertEqual("science_unmet" in mirror["models"], kept)
        self.assertTrue(kept)
        published = mirror["held_out"]["published"]
        self.assertEqual(held["games"], published["games"])
        self.assertGreaterEqual(held["games"], 90)
        # Held against the fit with the other regime's clocks in place: what it ends at is
        # what the mirror's fit is published as.
        without, with_it = held["without"], held["with"]
        self.assertEqual(without, mirror["filling"]["science_unseen"]["with"])
        self.assertEqual(with_it["winner_mean"], published["after"]["winner_mean"])
        self.assertEqual(with_it["phases"], published["after"]["phases"])
        # The seat that wins has a clock on all but one reading in fourteen (Culture and
        # Religion, which the mirror leaves to the forecaster), where it had none on a
        # third; and the clocks given are half as far out as the forecaster's Science
        # clocks are where it has one, and no later or sooner than the end at the median.
        self.assertGreater(without["winner_unpriced"], 0.35)
        self.assertLess(with_it["winner_unpriced"], 0.08)
        self.assertEqual(with_it["roads"]["science"]["unpriced"], 0.0)
        self.assertGreaterEqual(held["rows"], 6700)
        self.assertGreaterEqual(winners["rows"], 870)
        self.assertGreaterEqual(winners["games"], 56)
        self.assertLess(winners["mean"], 0.55 * winners["forecaster"])
        self.assertLess(abs(winners["bias"]), 1.0)
        # When it is the winner it reads: three in four of a Science winner's readings in
        # the first fifty turns, over half in the next fifty, a quarter in the fifty after,
        # none from turn 150.
        phases = winners["phases"]
        self.assertEqual(sum(given for given, _ in phases.values()), winners["rows"])
        self.assertEqual(sum(won for _, won in phases.values()), with_it["roads"]["science"]["n"])
        self.assertGreater(phases["t0-50"][0], 0.75 * phases["t0-50"][1])
        self.assertGreater(phases["t50-100"][0], 0.55 * phases["t50-100"][1])
        self.assertLess(phases["t100-150"][0], 0.26 * phases["t100-150"][1])
        self.assertEqual((phases["t150-200"][0], phases["t200-end"][0]), (0, 0))
        # The table's soonest clock, which every reading has: six tenths of a turn closer
        # over the game and two turns closer in the first fifty turns, when the rival
        # that will win is most often still to be met; no part of the game further.
        self.assertLess(with_it["phases"]["all"]["mean"], without["phases"]["all"]["mean"] - 0.6)
        self.assertGreater(low, 0.2)
        self.assertGreater(high, 1.0)
        self.assertLess(with_it["phases"]["t0-50"]["mean"], without["phases"]["t0-50"]["mean"] - 1.9)
        for phase in ("t0-50", "t50-100", "t100-150", "t150-200", "t200-end"):
            self.assertLessEqual(with_it["phases"][phase]["mean"], without["phases"][phase]["mean"], phase)
            self.assertGreaterEqual(with_it["phases"][phase]["right"], without["phases"][phase]["right"], phase)
        # The mean over the winner's readings that have a clock counts three in ten more
        # of them, the early ones, and is a fifth of a turn up for it: a reading with no
        # clock is not in the mean it was missing from.
        self.assertLess(with_it["winner_mean"] - without["winner_mean"], 0.2)
        self.assertLess(held["interval"]["winner_mean"]["gain"][0], 0)
        self.assertGreater(held["interval"]["winner_mean"]["gain"][1], 0)
        # What it costs: every rival not met carries the same clock, and where the game
        # outlasts it they have all run out. A fifth of the Science clocks of seats that
        # did not win had, by eight turns; a seventh without the regime.
        self.assertLess(with_it["losers"]["science"]["early"], 0.22)
        self.assertGreater(with_it["losers"]["science"]["early"], without["losers"]["science"]["early"])
        self.assertLess(with_it["losers"]["science"]["by"], 8.5)
        # The fit: a straight line on the turn and the difficulty, made on the rows of
        # rivals not met alone. Nothing else is read, and nothing of the setup.
        model = mirror["models"]["science_unmet"]
        self.assertEqual(model["hidden"], [])
        self.assertEqual(model["readings"], ["frac", "left", "level"])
        self.assertGreaterEqual(model["rows"], 9400)
        self.assertGreaterEqual(model["winners"], 940)
        self.assertEqual(mirror["censored_weight"]["science_unmet"],
                         mirror["censored_weight"]["science_build"])
        self.assertEqual(sum(check["regime"] == "science_unmet" for check in mirror["checks"]), 6)
        # The fits of the engine's own games have no model of it: every seat is in view.
        self.assertNotIn("science_unmet", rec["models"])
        self.assertNotIn("science_unmet", rec["set_up"]["models"])
        self.assertEqual(rec["won_at_size"]["science_unmet"], 0)
        self.assertEqual(rec["regimes"][-2:], ["science_unseen", "science_unmet"])

    def test_a_mirrored_table_borrows_the_played_fit_only_where_it_read_closer(self):
        """A mirrored table the mirror's own fit is not published at is read by the fit of the
        engine's own games where that fit is published, enough mirrored games were recorded
        and the whole interval of what the borrowed clocks took off is above zero: Prince at
        six seats, where the rivals get no bonus and finish as the engine's own agents do."""
        rec = record()
        mirror, levels = rec["mirror"], rec["levels"]
        lent = mirror["borrowed"]
        self.assertGreaterEqual(lent["fewest_games"], 15)
        closer, lined = [], []
        fewest_won = lent["fewest_won_for_a_line"]
        self.assertGreaterEqual(fewest_won, 5)

        def beyond_chance(held):
            return min(held["interval"][clock]["gain"][0] for clock in ("winner_mean", "soonest_mean")) > 0

        for key, held in lent["held_out"].items():
            shape = [int(part) for part in key.split(",")]
            self.assertIn(shape, rec["tables"]["published"])
            self.assertNotIn(shape, mirror["tables"]["published"])
            self.assertGreaterEqual(held["games"], lent["fewest_games"])
            # Through the table's own lines, each game read by lines made without it: lent
            # so where that is closer than the forecaster beyond chance and no further than
            # the table as lent on either clock.
            read = lent["through_lines"].get(key)
            through = (read is not None and beyond_chance(read)
                       and read["after"]["winner_mean"] <= held["after"]["winner_mean"]
                       and read["after"]["phases"]["all"]["mean"] <= held["after"]["phases"]["all"]["mean"])
            if through:
                lined.append(key)
                self.assertEqual(read["games"], held["games"])
                # A line for each road enough of the table's games were won on, and no other.
                self.assertEqual(sorted(lent["lines"][key]),
                                 sorted(road for road, won in lent["won"][key].items()
                                        if won >= fewest_won and road in roads_of(rec["models"])))
                for bias, slope in lent["lines"][key].values():
                    self.assertGreater(slope, 0.5)
                    self.assertLess(slope, 1.5)
                    self.assertLess(abs(bias), 2.0)
            if through or beyond_chance(held):
                closer.append(shape)
        self.assertEqual(lent["tables"], sorted(closer))
        self.assertEqual(sorted(lent["lines"]), sorted(lined))
        with open(TABLE) as handle:
            table = squeezed(handle.read())
        listed = "".join(f"({a},{b},{c})," for a, b, c in lent["tables"])
        self.assertIn(f"MIRROR_BORROWED_TABLES:[(usize,u32,usize);{len(lent['tables'])}]=[{listed[:-1]}];", table)
        prince = [6, 250, levels.index("prince")]
        self.assertEqual(lent["tables"], [prince])
        held = lent["held_out"]["6,250,%d" % levels.index("prince")]
        before, after = held["before"], held["after"]
        self.assertGreaterEqual(held["games"], 21)
        # Prince is lent through lines on the two roads its games were won on: the game's
        # rivals at Prince let a religion spread and a vote pass at another pace than the
        # engine's own agents do. Each game read through lines made without it is closer
        # than the table as lent on both clocks.
        key = "6,250,%d" % levels.index("prince")
        self.assertEqual(sorted(lent["lines"][key]), ["diplomatic", "religious"])
        read = lent["through_lines"][key]
        self.assertLess(read["after"]["winner_mean"], after["winner_mean"] - 1.0)
        self.assertLess(read["after"]["phases"]["all"]["mean"], after["phases"]["all"]["mean"] - 1.5)
        self.assertLess(read["after"]["winner_unpriced"], 0.02)
        self.assertLess(read["same_readings"]["all"]["after"], 0.6 * read["same_readings"]["all"]["before"])
        with open(TABLE) as handle:
            written = squeezed(handle.read())
        for road, (bias, slope) in lent["lines"][key].items():
            self.assertIn(f'("{road}",{emit.literal(bias)},{emit.literal(slope)})', written)
        # The forecaster has no clock for most of the winner's readings there; the borrowed
        # table has one for every reading, and it is the closer where both speak.
        self.assertGreater(before["winner_unpriced"], 0.4)
        self.assertLess(after["winner_unpriced"], 0.02)
        self.assertLess(after["winner_mean"], before["winner_mean"])
        self.assertLess(after["phases"]["all"]["mean"], 0.75 * before["phases"]["all"]["mean"])
        self.assertGreater(after["phases"]["all"]["right"], before["phases"]["all"]["right"] + 0.2)
        same = held["same_readings"]["all"]
        self.assertLess(same["after"], 0.6 * same["before"])
        # The mirror's own fit, five parts apart, has no clock for Religion, the road most
        # of these games were won on: no clock for the seat that wins in four readings of
        # ten, and the end of the game further out than the lent table through its lines.
        # It is not carried to Prince.
        own = mirror["held_out"]["by_axis"]["difficulty"]["prince"]
        self.assertGreater(own["after"]["unpriced"], 0.4)
        self.assertGreater(own["after"]["soonest"], read["after"]["phases"]["all"]["mean"] + 2.0)
        self.assertNotIn("prince", mirror["tables"]["difficulties"])

    def test_a_mirrored_games_own_turn_limit_is_read_as_far_as_the_played_fit_reads_one(self):
        """A mirrored game with a turn limit of its own is read by the mirror's fit where the
        limit is one the fit of the engine's own games reads alone, once the mirrored games
        recorded with such limits at the tables the mirror's fit is published at (which no
        fit was made on) read the table's soonest clock closer by the whole interval and the
        winner's own no further out. The record carries the limits lent, every limit
        recorded with what it read as, and the verdict."""
        rec = record()
        own = rec["mirror"]["own_limit"]
        kinds = ("longer_turn_limit", "shorter_turn_limit")
        lent = [one for one in rec["setups"]["readers"]["played"] if one[0] in kinds]
        self.assertEqual(own["lent"], lent)
        self.assertLessEqual(sum(entry["games"] for entry in own["limits"].values()), own["games"])
        for name, entry in own["limits"].items():
            kind, _, value = name.partition(" ")
            self.assertIn(kind, kinds)
            self.assertEqual(entry["lent"], [kind, int(value) if value else 1] in lent, name)
        read = own["read"]
        # The games that bear a limit out are the ones the fit would read: at its tables.
        self.assertEqual((read["games"] if read else 0) + own["elsewhere"],
                         sum(entry["games"] for entry in own["limits"].values() if entry["lent"]))
        self.assertEqual(own["elsewhere"], 0)
        before, after = (read[arm]["winner"] for arm in ("before", "after")) if read else (None, None)
        carried = bool(read and read["interval"]["soonest_mean"]["gain"][0] > 0
                       and not (before is not None and after is not None and after > before))
        self.assertEqual(own["carried"], carried)
        self.assertEqual(own["reads"], lent if carried else [])
        # This record's: the games recorded with such a limit bear the reach out.
        self.assertTrue(own["carried"])
        self.assertLess(read["after"]["soonest"], read["before"]["soonest"])

    def test_every_mirrored_table_is_read_by_the_mirrors_fit_game_by_game(self):
        """What keeps a mirrored table on the forecaster is measured: every table, by the
        mirror's own fit on games it was not made on, with the games that read closer and
        further on each clock. The table the fit is published at by the rule of forty games
        reads closer beyond chance on both clocks and in most of its games; no table left to
        the forecaster does; a small table published to is one its own games carry
        (`mirror_small`)."""
        rec = record()
        mirror, levels = rec["mirror"], rec["levels"]
        tables = mirror["by_table"]
        self.assertEqual(sum(entry["games"] for entry in tables.values()),
                         sum(mirror["corpus"]["seats"].values()) + mirror["corpus"]["own_turn_limit"])
        published = {(shape[0], levels[shape[2]]) for shape in mirror["tables"]["published"]}
        self.assertTrue(published)
        small = {(shape[0], levels[shape[2]]) for shape in mirror["small_tables"]["published"]}
        self.assertFalse(published & small)

        def beyond_chance(entry):
            gains = [entry["interval"][clock]["gain"][0] for clock in ("winner_mean", "soonest_mean")]
            return all(gain is not None and gain > 0 for gain in gains)

        for name, entry in tables.items():
            told = entry["games_closer"]
            for clock in ("winner", "soonest"):
                self.assertLessEqual(told[clock]["closer"] + told[clock]["further"], entry["games"], name)
            if "another turn limit" in name:
                continue
            seats, level = name.split(" seats, ")
            if (int(seats), level) in published:
                self.assertEqual(entry["as_dealt_read_by"], "the mirror's fit")
                self.assertTrue(beyond_chance(entry), name)
                for clock in ("winner", "soonest"):
                    self.assertGreater(told[clock]["closer"], 2 * told[clock]["further"], name)
            elif (int(seats), level) in small:
                self.assertEqual(entry["as_dealt_read_by"], "the mirror's fit")
                self.assertTrue(mirror["small_tables"]["tables"][name]["kept"], name)
            elif entry["as_dealt_read_by"] == "the forecaster":
                self.assertFalse(beyond_chance(entry), name)

    def test_a_small_mirrored_table_is_published_to_when_its_own_games_clear_chance(self):
        """`fit.mirror_small`: a mirrored table with fewer than forty games on record is
        published to when every game the mirror's fit would read there (as dealt, or with a
        turn limit the fit of the engine's own games reads alone) reads closer by the rule a
        fit of conquests is kept by, on ten games at least: the two headline means together
        closer by the whole 95% interval, neither further out by the whole interval. A table
        already published to, or lent the fit of the engine's own games, is not judged."""
        rec = record()
        mirror, levels = rec["mirror"], rec["levels"]
        small, own = mirror["small_tables"], mirror["own_limit"]
        self.assertEqual(small["fewest_games"], 10)
        self.assertLess(small["fewest_games"], mirror["tables"]["fewest_games"])
        taken = mirror["tables"]["published"] + mirror["borrowed"]["tables"]
        published = []
        for name, entry in small["tables"].items():
            shape = entry["shape"]
            self.assertNotIn(shape, taken, name)
            self.assertEqual(name, f"{shape[0]} seats, {levels[shape[2]]}")
            read = entry["read"]
            self.assertEqual(read["games"], sum(entry.get(key, {}).get("games", 0)
                                                for key in ("as_dealt", "with_a_limit")), name)
            gain = read["interval"]
            kept = (read["games"] >= small["fewest_games"] and gain["together"]["gain"][0] > 0
                    and not self.further(read, "winner") and not self.further(read, "soonest"))
            self.assertEqual(entry["kept"], kept, name)
            if kept:
                published.append(shape)
        self.assertEqual(small["published"], published)
        # The games with a limit of their own count where the limit is one the fit reads,
        # and the limits are borne out by the games at the tables published to.
        self.assertEqual(small["limits"], own["lent"])
        self.assertTrue(own["carried"])
        # What it found: Immortal is published to; Emperor and the duels keep the forecaster.
        self.assertEqual(small["published"], [[6, 250, levels.index("immortal")]])
        immortal = small["tables"]["6 seats, immortal"]["read"]
        self.assertGreaterEqual(immortal["games"], 14)
        self.assertGreater(immortal["games_closer"]["soonest"]["closer"],
                           2 * immortal["games_closer"]["soonest"]["further"])
        self.assertGreaterEqual(immortal["games_closer"]["winner"]["closer"],
                                immortal["games_closer"]["winner"]["further"])
        self.assertFalse(small["tables"]["6 seats, emperor"]["kept"])
        for name, entry in small["tables"].items():
            if name.startswith("2 seats"):
                self.assertFalse(entry["kept"], name)

    def test_a_setup_of_the_players_own_is_read_by_the_fit_as_far_as_its_games_read_closer(self):
        """Another size of map, a later era, a turn limit of the player's own: games the
        engine played so, which the fit never saw, scored by the shipped clocks. A value is
        closer on enough games that read closer on both measures; a kind is carried as far
        as every value on the way was closer, and the engine's switch for it is the record's."""
        rec = record()
        own = rec["setups"]
        self.assertEqual(own["fewest_games"], rec["tables"]["fewest_games"])
        self.assertEqual(sorted(own["carried"]), sorted(SETUP_KINDS))
        for kind in SETUP_KINDS:
            closer = {}
            for name, held in own["held_out"].items():
                if name.rsplit(" ", 1)[0] != kind:
                    continue
                before, after = held["before"], held["after"]
                closer[int(name.rsplit(" ", 1)[1])] = (
                    held["games"] >= own["fewest_games"] and after["winner_mean"] < before["winner_mean"]
                    and after["phases"]["all"]["mean"] < before["phases"]["all"]["mean"])
                self.assertEqual(held["closer"], closer[int(name.rsplit(" ", 1)[1])], name)
            self.assertEqual(own["carried"][kind], reach(kind, closer), kind)
        # What was played and what it showed.
        self.assertEqual(own["carried"], SETUPS_CARRIED)
        for name in ("map_size_smaller 1", "map_size_larger 1", "map_size_larger 2",
                     "longer_turn_limit 400", "start_era 1"):
            held = own["held_out"][name]
            self.assertGreaterEqual(held["games"], 70, name)
            # Played at the stock table and at another: the fit carries to both.
            self.assertGreaterEqual(len(held["tables"]), 2, name)
            self.assertIn("6 seats, prince", held["tables"], name)
            self.assertLess(held["after"]["winner_mean"], 0.75 * held["before"]["winner_mean"], name)
            self.assertGreater(held["interval"]["winner_mean"]["gain"][0], 0.0, name)
            self.assertLess(held["after"]["winner_unpriced"], 0.02, name)
        for name in ("map_size_smaller 1", "longer_turn_limit 400", "start_era 1"):
            self.assertGreater(own["held_out"][name]["interval"]["soonest_mean"]["gain"][0], 4.0, name)
        # A game begun in the Medieval Era is read no closer for the seat that wins, so the
        # Renaissance, which is, is not reached: an era is carried only by way of every
        # era before it.
        medieval, renaissance = own["held_out"]["start_era 2"], own["held_out"]["start_era 3"]
        self.assertGreater(medieval["after"]["winner_mean"], medieval["before"]["winner_mean"])
        self.assertFalse(medieval["closer"])
        self.assertTrue(renaissance["closer"])
        # A turn limit short of the speed's own, by the tenths it is short. One, two or three
        # tenths short, most games still end before the limit and the fit reads them closer
        # on both measures, the seat that wins by eight turns and more.
        for tenths in (1, 2, 3):
            short = own["held_out"][f"shorter_turn_limit {tenths}"]
            self.assertGreaterEqual(short["games"], 65, tenths)
            self.assertTrue(short["closer"], tenths)
            self.assertLess(short["endings"].get("score", 0), 0.25 * short["games"], tenths)
            self.assertGreater(short["interval"]["winner_mean"]["gain"][0], 5.0, tenths)
            self.assertGreater(short["interval"]["soonest_mean"]["gain"][0], 2.0, tenths)
        for tenths in (1, 2):
            self.assertGreaterEqual(len(own["held_out"][f"shorter_turn_limit {tenths}"]["tables"]), 2, tenths)
        # Four tenths short, a game ends on that limit, by Score: the forecaster's clock for
        # it is the limit itself, and no fitted clock is the closer.
        short = own["held_out"]["shorter_turn_limit 4"]
        self.assertGreaterEqual(short["games"], 100)
        self.assertGreaterEqual(short["endings"]["score"], 0.85 * short["games"])
        self.assertLess(short["before"]["phases"]["all"]["mean"], 2.0)
        self.assertFalse(short["closer"])
        # Teams, two of three seats and three of two: read closer on both measures, so
        # carried. For the seat that wins it is by little where the teams are two, played at
        # six tables: the fit with allies among its readings is the one that reads teams
        # (`test_a_setup_is_read_by_the_fit_that_reads_it_closest`).
        for name in ("teams 2", "teams 3"):
            held = own["held_out"][name]
            self.assertGreaterEqual(held["games"], 60, name)
            self.assertLess(held["after"]["winner_mean"], held["before"]["winner_mean"], name)
            self.assertGreater(held["interval"]["soonest_mean"]["gain"][0], 5.0, name)
        self.assertGreater(own["held_out"]["teams 3"]["interval"]["winner_mean"]["gain"][0], 5.0)
        # Two victory types needed: the game goes on past the first road finished, which no
        # fitted game did, and the fitted clocks read it further out on both measures. Three
        # needed is not reached, and those games end on the turn limit.
        two = own["held_out"]["required_victories 2"]
        self.assertGreaterEqual(two["games"], 60)
        self.assertGreater(two["after"]["winner_mean"], two["before"]["winner_mean"] + 5)
        self.assertLess(two["interval"]["soonest_mean"]["gain"][1], 0)
        self.assertFalse(two["closer"])
        self.assertFalse(own["held_out"]["required_victories 3"]["closer"])

    def test_a_setup_is_read_by_the_fit_that_reads_it_closest(self):
        """The fit that reads the setup is made on the games of the engine's own fit and
        every game of a setup of the player's own together, and each of those games is read
        by a fit made without it. A setting is carried as far as its games then read closer
        than by the forecaster; several at once, as many as games played so did; and one
        thing set alone stays with the fit of the engine's own games where that reads it
        no further. The engine's lists are the record's."""
        rec = record()
        made, own = rec["set_up"], rec["setups"]
        readers = own["readers"]
        fewest = made["fewest_games"]
        self.assertEqual(fewest, own["fewest_games"])
        self.assertEqual(made["readings"], rec["setup_readings"])
        # Only this fit reads the setup: the other two were shown no game with one.
        for part in (rec, rec["mirror"]):
            for regime, model in part["models"].items():
                self.assertFalse(set(model["readings"]) & set(rec["setup_readings"]), regime)
        self.assertTrue(any(set(model["readings"]) & set(rec["setup_readings"])
                            for model in made["models"].values()))
        self.assertEqual(sorted(made["models"]), sorted(rec["models"]))
        # One thing set, at the stock table.
        reads = {kind: {} for kind in SETUP_KINDS}
        for name, held in made["held_out"].items():
            kind, value = name.rsplit(" ", 1)
            self.assertEqual(held["closer"], reads_closer(held, fewest), name)
            reads[kind][int(value)] = held["closer"]
        for kind in SETUP_KINDS:
            self.assertEqual(made["carried"][kind], reach(kind, reads[kind]), kind)
        # Several at once: as many as every count up to it read closer.
        at_once = 1
        for count in sorted(made["together"]["held_out"], key=int):
            held = made["together"]["held_out"][count]
            self.assertEqual(held["closer"], reads_closer(held, fewest), count)
            if not (held["closer"] and int(count) == at_once + 1):
                break
            at_once = int(count)
        self.assertEqual(made["together"]["carried"], at_once)
        self.assertEqual(readers["together"], at_once)
        # Who reads one thing set alone.
        by_played, by_this = [], []
        for kind in SETUP_KINDS:
            values = sorted(reads[kind])
            whole = kind in WHOLE_KINDS
            for listed, played in ([(1, values)] if whole else [(value, [value]) for value in values]):
                if not played:
                    continue
                this = all(alone(made["carried"], kind, value) for value in played)
                held = [made["held_out"][f"{kind} {value}"] for value in played]
                if all(alone(own["carried"], kind, value) for value in played) and all(
                        not this or both_means(one["played"]) <= both_means(one["after"]) for one in held):
                    by_played.append([kind, listed])
                if this:
                    by_this.append([kind, listed])
        self.assertEqual(sorted(readers["played"]), sorted(by_played))
        self.assertEqual(sorted(readers["set_up"]), sorted(by_this))
        # At another table: only once games played there with setups of their own read closer.
        other = made["other_tables"]
        self.assertEqual(other["closer"], bool(other["games"]) and reads_closer(other, fewest))
        self.assertEqual(readers["every_table"], other["closer"])
        # What was played and what it showed. Every era a game can begin in, where the fit of
        # the engine's own games is carried to the Classical alone: from the Medieval Era on
        # that fit reads the seat that wins further than the forecaster does, and this one
        # closer on every era, on forty games or more each.
        self.assertEqual(made["carried"], SET_UP_CARRIED)
        self.assertGreaterEqual(made["games_of_own_setups"], 1800)
        for era in range(2, 9):
            held = made["held_out"][f"start_era {era}"]
            self.assertGreaterEqual(held["games"], 40, era)
            self.assertGreater(held["interval"]["winner_mean"]["gain"][0], 3.0, era)
            self.assertGreater(held["interval"]["soonest_mean"]["gain"][0], 5.5, era)
            self.assertLess(held["after"]["winner_mean"], held["played"]["winner_mean"] - 5, era)
        # Teams, which the other fit carried, are read closer still by this one, with allies
        # among its readings: it reads them.
        for name in ("teams 2", "teams 3"):
            held = made["held_out"][name]
            self.assertLess(both_means(held["after"]), both_means(held["played"]), name)
        self.assertIn(["teams", 1], readers["set_up"])
        self.assertNotIn(["teams", 1], readers["played"])
        # A turn limit up to three tenths short of the speed's own is carried by both fits,
        # and read by the fit of the engine's own games when nothing else is set: it reads
        # those games no further than this one, which was made on such games. Four tenths
        # short keeps the forecaster.
        for tenths in (1, 2, 3):
            self.assertIn(["shorter_turn_limit", tenths], readers["played"])
            self.assertIn(["shorter_turn_limit", tenths], readers["set_up"])
            held = made["held_out"][f"shorter_turn_limit {tenths}"]
            self.assertGreaterEqual(held["games"], 45, tenths)
            self.assertTrue(held["closer"], tenths)
            self.assertLessEqual(both_means(held["played"]), both_means(held["after"]), tenths)
        self.assertNotIn(["shorter_turn_limit", 4], readers["played"] + readers["set_up"])
        self.assertFalse(made["held_out"]["shorter_turn_limit 4"]["closer"])
        # Every count of things of the player's own at once, up to all five kinds there are
        # to set: read closer on every road, each count on forty games or more.
        self.assertEqual(readers["together"], 5)
        for count in ("2", "3"):
            held = made["together"]["held_out"][count]
            self.assertGreaterEqual(held["games"], 100, count)
            self.assertGreater(held["interval"]["winner_mean"]["gain"][0], 4.0, count)
            self.assertGreater(held["interval"]["soonest_mean"]["gain"][0], 6.0, count)
        # Four and five at once: the end of the game some twenty turns closer, the seat that
        # wins and the roads finished short of winning no further. (The fit as first made,
        # on no game of several at once at another table, read the seat that wins no closer
        # with four and those roads further out, and was shown only where the forecaster has
        # a clock; made again with such games it reads closer outright.)
        for count in ("4", "5"):
            held = made["together"]["held_out"][count]
            self.assertGreaterEqual(held["games"], 45, count)
            self.assertTrue(held["closer"], count)
            self.assertGreater(held["interval"]["soonest_mean"]["gain"][0], 15.0, count)
            self.assertLess(held["after"]["winner_mean"], held["before"]["winner_mean"] - 3, count)
            self.assertLess(held["after"]["banked"]["mean"], held["before"]["banked"]["mean"], count)
            # The forecaster has no clock for the winner in a fifth and more of those
            # readings and the fit has one in nearly all; on the readings both have one for,
            # the fit is the closer by more.
            self.assertGreater(held["before"]["winner_unpriced"], 0.15, count)
            self.assertLess(held["after"]["winner_unpriced"], 0.05, count)
            same = held["same_readings"]["all"]
            self.assertLess(same["after"], same["before"] - 6, count)
        # Past the count carried outright the fit is tried where the forecaster has a clock
        # of its own, a road it has none for keeping none: as many at once as every count on
        # the way reads closer so. With every count carried outright there is none to try.
        more = made["together"]["where_priced"]
        so_many = made["together"]["carried"]
        for count in sorted(more["held_out"], key=int):
            held = more["held_out"][count]
            self.assertGreater(int(count), made["together"]["carried"])
            self.assertEqual(held["closer"], reads_closer(held, fewest), count)
            if not (held["closer"] and int(count) == so_many + 1):
                break
            so_many = int(count)
        self.assertEqual(more["carried"], so_many)
        self.assertEqual(readers["together_where_priced"], so_many)
        self.assertEqual((so_many, more["held_out"]), (5, {}))
        self.assertTrue(readers["every_table"])
        self.assertGreaterEqual(other["games"], 250)
        self.assertGreaterEqual(len(other["tables"]), 20)
        self.assertGreater(other["interval"]["winner_mean"]["gain"][0], 2.0)
        self.assertGreater(other["interval"]["soonest_mean"]["gain"][0], 7.0)
        # Several at once at another table: as many at once as every count up to it reads
        # closer there, on every road and then on the roads the forecaster has a clock for,
        # and never more than at the stock table.
        there = other["at_once"]
        self.assertGreaterEqual(len(there["tables"]), 30)
        outright, unbroken = 1, readers["every_table"]
        for count in sorted(there["held_out"], key=int):
            held = there["held_out"][count]
            self.assertEqual(held["closer"], reads_closer(held, fewest), count)
            unbroken = unbroken and held["closer"] and int(count) == outright + 1 and int(count) <= at_once
            if unbroken:
                outright = int(count)
        self.assertEqual(there["carried"], outright)
        priced = outright
        for count in sorted(there["where_priced"]["held_out"], key=int):
            held = there["where_priced"]["held_out"][count]
            self.assertGreater(int(count), outright)
            self.assertEqual(held["closer"], reads_closer(held, fewest), count)
            if not (held["closer"] and int(count) == priced + 1 and int(count) <= so_many):
                break
            priced = int(count)
        self.assertEqual(there["where_priced"]["carried"], priced)
        self.assertEqual((readers["together_elsewhere"], readers["together_elsewhere_where_priced"]),
                         (outright, priced))
        # What was played and what it showed: ninety games a count at forty-odd tables, every
        # count closer on every road, the end of the game by twenty turns and more.
        self.assertEqual((outright, priced), (5, 5))
        self.assertGreaterEqual(len(there["tables"]), 40)
        for count in ("2", "3", "4", "5"):
            held = there["held_out"][count]
            self.assertGreaterEqual(held["games"], 90, count)
            self.assertGreater(held["interval"]["soonest_mean"]["gain"][0], 20.0, count)
            self.assertLess(held["after"]["winner_mean"], held["before"]["winner_mean"] - 3.5, count)
            self.assertLess(held["after"]["banked"]["mean"], held["before"]["banked"]["mean"] - 4, count)
        # The engine's lists.
        with open(TABLE) as handle:
            table = squeezed(handle.read())
        for name, listed in (("PLAYED_READS", readers["played"]), ("SET_UP_READS", readers["set_up"])):
            written = "".join(f"(Setting::{SETUP_KINDS[kind]},{value})," for kind, value in listed)
            self.assertIn(f"pub(super)static{name}:[(Setting,usize);{len(listed)}]=[{written.rstrip(',')}];", table)
        self.assertIn(f"pub(super)staticSET_UP_TOGETHER:usize={at_once};", table)
        self.assertIn(f"pub(super)staticSET_UP_TOGETHER_WHERE_PRICED:usize={so_many};", table)
        self.assertIn(f"pub(super)staticSET_UP_TOGETHER_ELSEWHERE:usize={outright};", table)
        self.assertIn(f"pub(super)staticSET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED:usize={priced};", table)
        self.assertIn(f"pub(super)staticOWN_SETUPS_AT_EVERY_TABLE:bool={str(readers['every_table']).lower()};", table)

    def test_two_victories_needed_are_read_with_a_wait_behind_the_seats_soonest_road(self):
        """A game that asks two victories of its winner plays on past the first road a seat
        finishes. The fit reads each road on its own and calls the later ones early, so every
        road behind a seat's soonest waits: the wait, of the ones tried, that brings the
        soonest clock closest to the end of the games that ask two, and each of those games
        is read with the wait chosen without its part. The engine's wait is the record's."""
        rec = record()
        made, readers = rec["set_up"], rec["setups"]["readers"]
        wait = made["wait_behind"]
        waits = wait["waits"]
        self.assertEqual(waits, list(range(0, 45, 5)))
        self.assertEqual(sorted(wait["end"], key=int), [str(turns) for turns in waits])
        best = min(waits, key=lambda turns: (round(wait["end"][str(turns)], 6), turns))
        self.assertEqual(wait["turns"], best)
        self.assertEqual(len(wait["parts"]), 5)
        self.assertLessEqual(set(wait["parts"]), set(waits))
        with open(TABLE) as handle:
            self.assertIn(f"pub(super)staticWAIT_BEHIND:f64={float(best)!r};", squeezed(handle.read()))
        # What was played and what it showed. Without the wait the fit called the end of
        # those games some twenty turns early; every part of the games chose the same wait
        # or the one next to it (twenty turns and twenty-five are within a tenth of a turn).
        self.assertGreaterEqual(wait["games"], 600)
        self.assertEqual(best, 25)
        self.assertLess(abs(wait["end"]["20"] - wait["end"]["25"]), 0.1)
        self.assertLessEqual({abs(turns - best) for turns in wait["parts"]}, {0, 5})
        self.assertGreater(wait["end"]["0"], wait["end"][str(best)] + 6)
        # Two needed, at the stock table: closer for the seat that wins and for the roads
        # finished on the way, and no further for the end of the game (the wait is the one
        # that suits every game that asks two, at any table and with anything else set; at
        # the stock table alone a longer one read the end a turn and a half closer), so
        # carried, and read by this fit alone (the fit of the engine's own games, which has
        # no wait, reads them further).
        two = made["held_out"]["required_victories 2"]
        self.assertGreaterEqual(two["games"], 120)
        self.assertTrue(two["closer"])
        self.assertLess(two["after"]["winner_mean"], two["before"]["winner_mean"] - 4)
        self.assertGreater(two["interval"]["winner_mean"]["gain"][0], 3.0)
        self.assertLessEqual(two["after"]["phases"]["all"]["mean"], two["before"]["phases"]["all"]["mean"])
        self.assertLess(two["after"]["banked"]["mean"], two["before"]["banked"]["mean"] - 2)
        self.assertGreater(both_means(two["played"]), both_means(two["after"]) + 20)
        self.assertEqual(made["carried"]["required_victories"], 2)
        self.assertIn(["required_victories", 2], readers["set_up"])
        self.assertFalse([one for one in readers["played"] if one[0] == "required_victories"])
        # Three and more: every such game ended on the turn limit, by Score. The forecaster,
        # with no clock sooner, is a turn off the end; nothing reads closer than that.
        for need in (3, 4, 5):
            held = made["held_out"][f"required_victories {need}"]
            self.assertEqual(held["endings"], {"score": held["games"]}, need)
            self.assertLess(held["before"]["phases"]["all"]["mean"], 1.5, need)
            self.assertFalse(held["closer"], need)

    def test_a_game_under_the_mercy_rule_is_read_as_its_stock_twin_cut_short(self):
        """The Mercy Rule ends a game early and no agent reads it, so a game under it is the
        same game without it up to the turn the rule ends it. Games played both ways on the
        same seeds bear that out reading for reading, and the twin says when each road
        really finished: the fit speaks under the rule when every pair's readings are the
        same and those readings read closer by it."""
        rec = record()
        mercy = rec["setups"]["mercy_rule"]
        before, after = mercy["before"], mercy["after"]
        closer = (mercy["games"] >= rec["setups"]["fewest_games"]
                  and after["winner_mean"] < before["winner_mean"]
                  and after["phases"]["all"]["mean"] < before["phases"]["all"]["mean"])
        self.assertEqual(mercy["closer"], closer)
        self.assertEqual(mercy["carried"], closer and mercy["same"] == mercy["games"])
        with open(TABLE) as handle:
            self.assertIn(f"pub(super)staticMERCY_RULE:bool={str(mercy['carried']).lower()};",
                          squeezed(handle.read()))
        # What was played and what it showed.
        self.assertEqual(mercy["carried"], MERCY_RULE_CARRIED)
        self.assertGreaterEqual(mercy["games"], 60)
        self.assertEqual(mercy["same"], mercy["games"])
        self.assertGreaterEqual(mercy["ended_by_the_rule"], 0.5 * mercy["games"])
        self.assertGreater(mercy["turns_cut"], 5)
        self.assertLess(after["winner_mean"], 0.7 * before["winner_mean"])
        # The premise: nothing an agent runs reads the rule.
        agents = os.path.join(REPO, "src", "ai")
        for folder, _, files in os.walk(agents):
            for name in files:
                if not name.endswith(".rs"):
                    continue
                path = os.path.join(folder, name)
                if os.sep + "learned_clock" in path:
                    continue    # the gate and its tests, which read it to publish and never to play
                with open(path) as handle:
                    text = handle.read()
                for word in ("mercy_rule", "mercy_leader", "MERCY_VICTORY"):
                    self.assertNotIn(word, text, f"{name} reads the Mercy Rule")

    def test_values_the_fit_has_no_game_of_read_closer_unseen(self):
        """A longer turn limit and teams are carried at any value, and the fit was made on
        limits 1.6 times the speed's own and on teams that divide the table. Games with a
        limit up to four times the speed's own and with teams of unequal size, kept out of
        the fit and read by it as the gate names it: every group is enough games and reads
        closer, by the rule written out again."""
        rec = record()
        fewest, unseen = rec["setups"]["fewest_games"], rec["set_up"].get("unseen_values") or {}
        self.assertTrue(unseen, "the record was made without `--values-unseen`: read those games again")
        played = [tuple(one) for one in rec["setups"]["readers"]["played"]]
        self.assertGreaterEqual(len(unseen), 9)
        self.assertGreaterEqual(sum(held["games"] for held in unseen.values()), 400)
        for name, held in unseen.items():
            self.assertGreaterEqual(held["games"], fewest, name)
            self.assertEqual(held["closer"], reads_closer(held, fewest), name)
            self.assertTrue(held["closer"], name)
            # One thing the fit of the engine's own games reads is read by it; anything
            # else by the fit that reads the setup (`reader` in learned_clock.rs).
            lone = " with " not in name and " at " not in name and (name.rsplit(" ", 1)[0], 1) in played
            self.assertEqual(held["read_by"], "played" if lone else "set_up", name)
            self.assertGreater(held["interval"]["winner_mean"]["gain"][0], 0.0, name)
        for name in ("longer_turn_limit 600", "longer_turn_limit 1000", "teams 4", "teams 5",
                     "teams 3 at 4 seats, online, prince", "teams 3 at 8 seats, online, prince"):
            self.assertIn(name, unseen)
            self.assertGreater(unseen[name]["interval"]["soonest_mean"]["gain"][0], 5.0, name)
        self.assertEqual({unseen[name]["read_by"] for name in ("longer_turn_limit 600", "longer_turn_limit 1000")},
                         {"played"})

    def test_a_turn_limit_cut_short_counts_by_the_tenths_it_is_short(self):
        """The engine and the fit count a shorter turn limit the same way: the engine's test
        of `tenths_short` holds the pairs the fit's does."""
        with open(ENGINE_TESTS) as handle:
            source = handle.read()
        listed = source[source.index("// A turn limit short of the speed's own, in the tenths it is short by."):]
        listed = listed[:listed.index("] {")]
        pairs = [tuple(map(int, found)) for found in re.findall(r"\((\d+), (\d+), (\d+)\)", listed)]
        self.assertEqual(pairs, SHORT_LIMITS)
        for limit, own, tenths in pairs:
            self.assertEqual(-(-(own - limit) * 10 // own), tenths, (limit, own))

    def test_no_clock_runs_past_the_last_turn_and_the_top_score_has_the_score_clock(self):
        """What the standings do with a game's last turn (`last_turn::hold`), on every game
        of the record, by the forecaster's clocks and by the fits': held, no reading that
        had a clock is further from the end and none loses its clock; the table's soonest
        clock, which the scorer has always read no later than the limit, is where it was.
        And on the games the limit ended, the seat it crowned has the Score clock on most
        of its readings where it had it on a third."""
        whole = record()
        for part in ("set_up", "mirror"):
            groups = whole[part]["last_turn"]
            self.assertEqual(groups["every game"]["games"],
                             groups["ended on the limit"]["games"] + groups["ended before it"]["games"])
            for name, group in groups.items():
                self.assertLessEqual(group["on_the_limit"], group["games"], name)
                self.assertEqual(sorted(group["by"]), ["fit", "forecaster"], name)
                for reader, read in group["by"].items():
                    where = (part, name, reader)
                    before, after, both = read["before"], read["after"], read["same_readings"]
                    if both:
                        self.assertLessEqual(both["after"], both["before"] + 1e-9, where)
                    self.assertLessEqual(after["unpriced"], before["unpriced"] + 1e-9, where)
                    self.assertAlmostEqual(after["soonest"], before["soonest"], places=9, msg=where)
                    crowned = (before["score_winner"], after["score_winner"])
                    self.assertEqual(crowned[0]["readings"], crowned[1]["readings"], where)
                    self.assertLessEqual(crowned[1]["unpriced"], crowned[0]["unpriced"] + 1e-9, where)
                    self.assertTrue(0.0 <= read["past_the_last_turn"] <= 1.0, where)
            ended = groups["ended on the limit"]
            self.assertEqual(ended["on_the_limit"], ended["games"])
            self.assertEqual(groups["ended before it"]["on_the_limit"], 0)
        # The engine's own games the limit ended: the seat it crowned had no Score clock on
        # two readings in three, and has none on fewer than half.
        ended = whole["set_up"]["last_turn"]["ended on the limit"]
        self.assertGreaterEqual(ended["games"], 300)
        for read in ended["by"].values():
            self.assertGreater(read["before"]["score_winner"]["unpriced"], 0.6)
            self.assertLess(read["after"]["score_winner"]["unpriced"], 0.45)
            self.assertLess(read["after"]["winner"], read["before"]["winner"])
        # A turn limit three tenths short, the last the fit is carried to: most of its clocks
        # are read past the last turn, and held there the winner's is turns closer on the
        # readings that had one.
        short = whole["set_up"]["last_turn"]["shorter_turn_limit 3"]["by"]["fit"]
        self.assertGreater(short["past_the_last_turn"], 0.5)
        self.assertLess(short["same_readings"]["after"], short["same_readings"]["before"] - 2.0)
        # As dealt nothing ends on the limit, and the hold costs a clock nothing.
        dealt = whole["set_up"]["last_turn"]["as dealt"]
        self.assertEqual(dealt["on_the_limit"], 0)
        for read in dealt["by"].values():
            self.assertLessEqual(read["after"]["winner"], read["before"]["winner"])
        # Mirrored games given a turn limit of their own, which the forecaster reads: the
        # rival the limit crowned had no Score clock on any turn.
        own = whole["mirror"]["last_turn"]["6 seats, deity, a turn limit of its own"]
        self.assertGreater(own["on_the_limit"], own["games"] // 2)
        read = own["by"]["forecaster"]
        self.assertEqual(read["before"]["score_winner"]["unpriced"], 1.0)
        self.assertLess(read["after"]["score_winner"]["unpriced"], 0.7)
        with open(os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio.rs")) as handle:
            self.assertIn("last_turn::hold(g, pid, &mut clocks);", handle.read())

    def test_a_road_read_just_inside_the_limit_is_not_held_to_it(self):
        """The rule the standings do not have: a road read as finishing inside the limit,
        within a share of the turns left to it, read as the limit as well. By the fit, at
        every share tried the seat that wins is read further out and the two headline means
        together are no closer, as dealt and with a turn limit cut short: the games that
        end on their limit gain on the soonest clock, by no more than it was out there, and
        the ones that end before it lose more."""
        groups = record()["set_up"]["last_turn"]
        dealt, short = groups["as dealt"], groups["a shorter turn limit, whatever else is set"]
        on_it, before_it = groups["... ended on it"], groups["... ended before it"]
        self.assertEqual(short["games"], on_it["games"] + before_it["games"])
        self.assertEqual(on_it["on_the_limit"], on_it["games"])
        self.assertEqual(before_it["on_the_limit"], 0)
        self.assertGreaterEqual(on_it["games"], 100)
        self.assertGreaterEqual(before_it["games"], 300)
        for name, group in (("as dealt", dealt), ("shorter", short), ("before it", before_it)):
            read = group["by"]["fit"]
            held = read["after"]
            self.assertEqual(sorted(read["near_the_limit"]), ["0.05", "0.1", "0.2"], name)
            for share, near in read["near_the_limit"].items():
                where = (name, share)
                self.assertGreater(near["winner"], held["winner"], where)
                self.assertGreater(near["winner"] + near["soonest"],
                                   held["winner"] + held["soonest"], where)
        read = on_it["by"]["fit"]
        self.assertLess(read["after"]["soonest"], 2.0)
        for share, near in read["near_the_limit"].items():
            self.assertLessEqual(near["soonest"], read["after"]["soonest"] + 1e-9, share)
        # A fifth of the turns left: the seat that wins a game with a shorter limit is read
        # turns further out, more than the soonest clock was out in the games it ended.
        self.assertGreater(short["by"]["fit"]["near_the_limit"]["0.2"]["winner"]
                           - short["by"]["fit"]["after"]["winner"], read["after"]["soonest"])

    def test_the_domination_road_has_a_fitted_clock_where_only_conquest_can_win(self):
        """The fits of conquests (`fit.conquest`): the Domination road of the engine's own
        games that only conquest can win, at a table of two and at a table of three, each
        size fitted apart. Enough of them ended by conquest; read by a fit made without each
        game's part, where the forecaster has a conquest clock, the seat that wins and the
        table's soonest clock are both closer by the whole 95% interval, on the games the
        weight was not chosen on; given to every seat it reads, the soonest clock is further
        out than given so. Each is carried to the speeds and difficulties whose games read
        closer, and to no kind of game it was not made for: with another road open or at
        another size of table the games played read no closer by it. Where another road is
        open the forecaster's own conquest clock is worth nothing either way: the table
        reads the same without it."""
        for key, size in (("conquest", 2), ("conquest_of_three", 3)):
            with self.subTest(fit=key):
                self.a_fit_of_conquests(key, size)

    def test_the_recorded_duels_read_no_closer_by_the_fit_of_conquests(self):
        """The recorded duels of Civilization VI are read by the fit of the engine's duels
        (`fit.conquest_lent`) and held to the rule the fit itself is kept by: the two
        headline means together closer by the whole 95% interval, neither further out by
        the whole interval. They are not, so a mirror keeps the forecaster on the road, and
        the gate lends a mirrored game no fit of conquests."""
        rec = record()
        lent = rec["conquest"]["mirrored"]
        self.assertGreaterEqual(lent["games"], 40)
        self.assertGreaterEqual(lent["won"], 20)
        together = lent["interval"]["together"]["gain"]
        self.assertEqual(lent["closer"], together[0] > 0 and not self.further(lent, "winner")
                         and not self.further(lent, "soonest"))
        self.assertFalse(lent["closer"])
        # What it shows: the seat that wins closer, the table's soonest clock no closer.
        self.assertLess(lent["after"]["winner"], lent["before"]["winner"])
        self.assertLessEqual(lent["interval"]["soonest_mean"]["gain"][0], 0.0)
        with open(READINGS) as handle:
            source = handle.read()
        self.assertIn("(only_conquest(g) && !is_mirror(g) &&", source)

    def test_what_a_seat_that_did_not_conquer_counts_for_is_chosen_on_conquests(self):
        """The censored weight of a fit of conquests is chosen as every other road's was, on
        games set aside and by the same loss, among the weights at which the games as dealt
        and the games with a setup of the player's own both read closer than the forecaster
        on both headline means by a standard error at least (where no weight does that for
        both, the games as dealt alone): the largest that is no further out than the weight
        of least loss by more than one standard error of the difference.
        The games set aside are scored at the fitted speed alone, Online, where a turn is
        the turn the model counts in: over every speed the few slow games, each many times
        the turns, would choose the weight for the many. The fit is then judged on the games
        as dealt it was not chosen on, at every speed."""
        rec = record()
        chosen = {}
        for key in ("conquest", "conquest_of_three"):
            made = rec[key]
            chose = made["weight"]
            self.assertEqual(chose["grid"], [0.01, 0.02, 0.05, 0.1, 0.2, 0.5], key)
            self.assertEqual(list(chose["tried"]), [str(one) for one in chose["grid"]], key)
            for one, tried in chose["tried"].items():
                for name, group in tried["groups"].items():
                    closer = all(group["taken_off"][clock]["mean"] >= group["taken_off"][clock]["error"]
                                 for clock in ("winner", "soonest"))
                    self.assertEqual(group["closer"], closer, (key, one, name))
                self.assertIn("as dealt", tried["groups"], (key, one))
                self.assertEqual(tried["closer"],
                                 all(group["closer"] for group in tried["groups"].values()), (key, one))
            allowed = [one for one in chose["grid"] if chose["tried"][str(one)]["closer"]]
            by = "every group"
            if not allowed:
                # No weight reads every group closer: the games as dealt, which the fit is
                # published for whatever else it is carried to, choose it. A value of a
                # setup is carried or not by its own games.
                allowed = [one for one in chose["grid"] if chose["tried"][str(one)]["groups"]["as dealt"]["closer"]]
                by = "as dealt"
            self.assertTrue(allowed, key)
            self.assertEqual(chose["in_the_running"], {"by": by, "weights": allowed}, key)
            least = min(allowed, key=lambda one: chose["tried"][str(one)]["loss"])
            self.assertEqual(chose["least_loss"], least, key)
            # The largest weight no further out than the weight of least loss by more than
            # one standard error of the difference.
            tied = []
            for one in allowed:
                if one > least:
                    against = chose["tried"][str(one)]["against_the_least_loss"]
                    self.assertGreater(against["error"], 0.0, (key, one))
                    if against["closer"] >= -against["error"]:
                        tied.append(one)
            self.assertEqual(chose["chosen"], max(tied + [least]), key)
            self.assertEqual(made["censored_weight"], chose["chosen"], key)
            # A fifth of the games set aside to choose on, and the fit judged on the rest.
            kind = made["kinds"][made["kind"]]
            judged = chose["judged"]
            self.assertEqual(judged["speed"], "online", key)
            self.assertLessEqual(judged["games"], chose["games"], key)
            self.assertLessEqual(judged["as_dealt"], chose["as_dealt"], key)
            self.assertGreaterEqual(judged["as_dealt"], 100, key)
            for one, tried in chose["tried"].items():
                self.assertEqual(tried["groups"]["as dealt"]["games"], judged["as_dealt"], (key, one))
                self.assertEqual(sum(group["games"] for group in tried["groups"].values()), judged["games"], (key, one))
            # Most games are at the fitted speed: the choice is made on most of those set aside.
            self.assertGreaterEqual(judged["games"], 0.6 * chose["games"], key)
            self.assertAlmostEqual(chose["as_dealt"] / kind["games"], 0.2, delta=0.05, msg=key)
            self.assertEqual(made["held_out"]["games"], kind["games"] - chose["as_dealt"], key)
            self.assertEqual(made["every_game"]["games"], kind["games"], key)
            chosen[key] = chose["chosen"]
        self.assertGreaterEqual(chosen["conquest_of_three"], chosen["conquest"])

    @staticmethod
    def further(scores, clock):
        """Whether a fit puts a headline mean further out by the whole 95% interval."""
        high = scores["interval"][clock + "_mean"]["gain"][1]
        return high is not None and high < 0

    def reads_closer(self, scores):
        """The rule one value of something is carried by in a fit of conquests: enough games,
        the two headline means together closer, neither further out by the whole 95%
        interval. No seat that won had a conquest clock where every game ran to its limit:
        the winner's own clock is then no number, and nothing is taken off it."""
        taken_off = 0.0
        for clock in ("winner", "soonest"):
            was, now = scores["before"][clock], scores["after"][clock]
            if was is not None and now is not None:
                taken_off += was - now
        return (scores["games"] >= 40 and taken_off > 0
                and not self.further(scores, "winner") and not self.further(scores, "soonest"))

    def a_fit_of_conquests(self, key, size):
        rec = record()
        made = rec[key]
        this = f"seats {size}, only conquest"
        self.assertEqual(made["kind"], this)
        self.assertEqual(made["fewest_winning_games"], 20)
        self.assertEqual(made["fewest_games"], 40)
        fitted = {name: kind for name, kind in made["kinds"].items() if kind["fitted"]}
        self.assertEqual(list(fitted), ["seats 2, only conquest", "seats 3, only conquest"])
        for name, kind in made["kinds"].items():
            self.assertEqual(kind["fitted"], kind["only_conquest"] and kind["won"] >= 20, name)
            self.assertEqual(kind["carried"], name == this, name)
        mine = fitted[this]
        self.assertGreaterEqual(mine["games"], 600)
        self.assertGreaterEqual(mine["won"], 100)
        # With another road open the roster's agents all but never conquer, at any size.
        open_games = [kind for kind in made["kinds"].values() if not kind["only_conquest"]]
        self.assertGreaterEqual(sum(kind["games"] for kind in open_games), 3000)
        self.assertLessEqual(sum(kind["won"] for kind in open_games), 3)
        # Held out: the two headline means together closer by the whole interval, neither
        # further out by the whole interval, and kept. The seat that wins is closer by the
        # whole interval at the fitted speed, where most of the games are; over every
        # speed in one mean of turns the few slow games widen the interval, and at a table
        # of two it clears zero there as well.
        held = made["held_out"]
        self.assertEqual((made["every_game"]["games"], made["every_game"]["won"]), (mine["games"], mine["won"]))
        gain = held["interval"]
        self.assertGreater(gain["together"]["gain"][0], 0.0)
        self.assertFalse(self.further(held, "winner"))
        self.assertFalse(self.further(held, "soonest"))
        fitted_speed = made["by_axis"]["speed"]["online"]
        self.assertGreater(fitted_speed["games"], mine["games"] // 2)
        for clock in ("winner_mean", "soonest_mean"):
            self.assertGreater(fitted_speed["interval"][clock]["gain"][0], 0.0, (key, clock))
        if size == 2:
            self.assertGreater(gain["winner_mean"]["gain"][0], 0.0)
        self.assertTrue(made["kept"])
        for scores in (held, made["every_game"]):
            self.assertLess(scores["after"]["winner"], scores["before"]["winner"])
            self.assertLess(scores["after"]["winner"] + scores["after"]["soonest"],
                            scores["before"]["winner"] + scores["before"]["soonest"])
        # The seat that goes on to conquer has a conquest clock on the same readings either
        # way, and it is closer by the fit's.
        self.assertEqual(held["after"]["conqueror"]["readings"], held["before"]["conqueror"]["readings"])
        self.assertAlmostEqual(held["after"]["conqueror"]["unpriced"], held["before"]["conqueror"]["unpriced"])
        self.assertLess(held["after"]["conqueror"]["mean"], held["before"]["conqueror"]["mean"])
        # Given wherever it reads, every reading of the conqueror has a clock, and the two
        # headline means together are further out than given where the forecaster has one:
        # over every game, and at the fitted speed on each mean.
        self.assertLess(held["everywhere"]["conqueror"]["unpriced"], 0.05)
        for scores in (held, made["every_game"], fitted_speed):
            self.assertGreater(scores["everywhere"]["winner"] + scores["everywhere"]["soonest"],
                               scores["after"]["winner"] + scores["after"]["soonest"])
        for clock in ("winner", "soonest"):
            self.assertGreater(fitted_speed["everywhere"][clock], fitted_speed["after"][clock], (key, clock))
        # Carried along each axis by its own games.
        rule = made["tables"]
        self.assertEqual(rule["seats"], [size])
        for axis, kept in (("speed", rule["speeds"]), ("difficulty", rule["difficulties"])):
            for value, scores in made["by_axis"][axis].items():
                closer = self.reads_closer(scores)
                self.assertEqual(scores["carried"], closer, (axis, value))
                self.assertEqual(value in kept, closer, (axis, value))
        self.assertGreaterEqual(len(rule["speeds"]), 3 if size == 2 else 1)
        self.assertGreaterEqual(len(rule["difficulties"]), 6)
        limits = rec["tables"]["turn_limits"]
        self.assertEqual(rule["published"], sorted(
            [size, limits[speed], rec["levels"].index(level)]
            for speed in rule["speeds"] for level in rule["difficulties"]))
        for shape in rule["published"]:
            self.assertIn(shape, rec["tables"]["published"])
        # The kinds it was not made for, read by it: none closer on both means, but the
        # other size only conquest can win, which its own fit reads closer than this one.
        other = f"seats {5 - size}, only conquest"
        for name, kind in made["kinds"].items():
            scores = made["by_kind"].get(name)
            if scores is None or kind["carried"] or name == other:
                continue
            self.assertFalse(scores["after"]["soonest"] < scores["before"]["soonest"]
                             and scores["after"]["winner"] < scores["before"]["winner"], name)
        lent = made["by_kind"][other]["after"]
        own_fit = rec["conquest" if size == 3 else "conquest_of_three"]["every_game"]["after"]
        self.assertEqual(made["by_kind"][other]["games"], rec["conquest" if size == 3 else "conquest_of_three"]["every_game"]["games"])
        self.assertLess(own_fit["winner"] + own_fit["soonest"], lent["winner"] + lent["soonest"])
        # A game of the size with one thing of the player's own set, which the fit is made
        # on too: each read without its fifth, a value played is closer or not by its own
        # games, and the fit speaks for a setting as far as every value on the way was closer.
        own = made["own_setup"]
        played = {}
        for name, scores in own["held_out"].items():
            kind, value = name.rsplit(" ", 1)
            closer = self.reads_closer(scores)
            self.assertEqual(scores["closer"], closer, name)
            played.setdefault(kind, {})[int(value)] = closer
        every = ["map_size_larger", "mercy_rule", "shorter_turn_limit", "start_era"]
        if size == 2:
            self.assertEqual(sorted(played), every)
        self.assertLessEqual(set(played), set(every))
        self.assertEqual(sorted(own["carried"]), sorted(played))
        for kind, closer in played.items():
            far = 0
            while closer.get(far + 1):
                far += 1
            self.assertEqual(own["carried"][kind], far, kind)
            self.assertGreaterEqual(len(closer), 3 if size == 2 and kind != "mercy_rule" else 1, kind)
        self.assertEqual(own["mercy_rule"], own["carried"].get("mercy_rule") == 1)
        self.assertEqual(own["reads"], [[kind, value] for kind in ("map_size_larger", "start_era", "shorter_turn_limit")
                                        for value in range(1, own["carried"].get(kind, 0) + 1)])
        # Several things set at once, each no further than the fit is carried to it: the
        # pairs say which kinds the fit speaks for beside one another, and it speaks for as
        # many of those at once as every combination of that many among them, and of
        # fewer, was closer by the same rule.

        is_closer = self.reads_closer

        # Beside something else each value is read by the same rule on the games that set
        # it so, and a thing is carried beside others as far as every value on the way was
        # closer: no further than it is alone, where those games begin.
        beside = own["beside"]
        played = {}
        for name, scores in beside["held_out"].items():
            kind, value = name.rsplit(" ", 1)
            self.assertLessEqual(int(value), own["carried"][kind], name)
            self.assertEqual(scores["closer"], is_closer(scores), name)
            played.setdefault(kind, {})[int(value)] = scores["closer"]
        # Only a thing the fit is carried to alone is judged beside others. Duels were
        # played with every one of the four beside the rest, at every value carried alone;
        # games of three with the things the fit of three is carried to alone.
        alone = {kind for kind, far in own["carried"].items() if far}
        self.assertLessEqual(set(played), alone)
        if size == 2:
            self.assertEqual(set(played), set(own["carried"]))
        else:
            self.assertGreaterEqual(len(played), 2)
        for kind, closer in played.items():
            # From the first value on, and at a table of two every value carried alone.
            self.assertEqual(sorted(closer), list(range(1, len(closer) + 1)), kind)
            self.assertLessEqual(len(closer), own["carried"][kind], kind)
            if size == 2:
                self.assertEqual(len(closer), own["carried"][kind], kind)
            far = 0
            while closer.get(far + 1):
                far += 1
            self.assertEqual(beside["carried"][kind], far, kind)
        together = own["together"]
        # The kinds spoken for beside one another: kinds whose every pair read closer, and
        # of such sets the one whose pairs hold the most games. A pair that did not read
        # closer keeps its two kinds apart and takes no other pair with it.
        pairs = together.get("2", {}).get("combinations", {})
        kinds, most = [], 0
        every = sorted({kind for name in pairs for kind in name.split(" with ")})
        for width in range(2, len(every) + 1):
            for some in itertools.combinations(every, width):
                names = [" with ".join(pair) for pair in itertools.combinations(some, 2)]
                if all(pairs.get(name, {}).get("closer") for name in names):
                    games = sum(pairs[name]["games"] for name in names)
                    if games > most:
                        kinds, most = list(some), games
        self.assertEqual(beside["kinds"], kinds)
        self.assertLessEqual(set(kinds), {kind for kind, far in beside["carried"].items() if far})
        if size == 2:
            # Every pair of the four read closer at a table of two.
            self.assertEqual(kinds, sorted(own["carried"]))
        # What it reads beside others is the engine's only where it speaks for more than
        # one thing at once, and only of those kinds.
        several = own["at_once"] > 1
        self.assertEqual(beside["mercy_rule"],
                         several and "mercy_rule" in kinds and bool(beside["carried"].get("mercy_rule")))
        self.assertEqual(beside["reads"],
                         [[kind, value] for kind in ("map_size_larger", "start_era", "shorter_turn_limit")
                          if kind in kinds for value in range(1, beside["carried"].get(kind, 0) + 1)]
                         if several else [])
        if size == 2:
            self.assertEqual({count: len(told["combinations"]) for count, told in together.items()},
                             {"2": 6, "3": 4, "4": 1})
        self.assertLessEqual(set(together), {"2", "3", "4"})
        for count, told in together.items():
            for name, scores in told["combinations"].items():
                self.assertEqual(len(name.split(" with ")), int(count), name)
                self.assertEqual(scores["closer"], is_closer(scores), name)
            among = [scores["closer"] for name, scores in told["combinations"].items()
                     if set(name.split(" with ")) <= set(kinds)]
            self.assertEqual(told["closer"], bool(among) and all(among), count)
        at_once = 1
        while together.get(str(at_once + 1), {}).get("closer"):
            at_once += 1
        self.assertEqual(own["at_once"], at_once if own["reads"] or own["mercy_rule"] else 0)
        # With another road open the forecaster's conquest clock is on few readings and the
        # table reads the same with none at all: nothing is to be had from the road there.
        elsewhere = made["another_road_open"]
        self.assertEqual(elsewhere["games"], sum(kind["games"] for kind in open_games))
        self.assertEqual(elsewhere["won"], sum(kind["won"] for kind in open_games))
        self.assertLess(elsewhere["priced"], 0.02)
        self.assertAlmostEqual(elsewhere["without"]["winner"], elsewhere["before"]["winner"], delta=0.01)
        self.assertAlmostEqual(elsewhere["without"]["soonest"], elsewhere["before"]["soonest"], delta=0.05)
        low, high = elsewhere["interval"]["soonest_mean"]["gain"]
        self.assertLess(low, 0.0)
        self.assertLess(high, 0.1)
        # One model, the Domination regime's, and rows to hold the engine's arithmetic to.
        self.assertEqual(list(made["models"]), ["domination"])
        self.assertGreaterEqual(len(made["checks"]), 3)
        for check in made["checks"]:
            got = turns(made["models"][check["regime"]], check["readings"], rec["log_offset"])
            self.assertAlmostEqual(got, check["turns"], delta=1e-9 * (1 + check["turns"]))
        self.assertNotIn("domination", rec["models"])
        self.assertNotIn("domination", rec["set_up"]["models"])
        self.assertNotIn("domination", rec["mirror"]["models"])
        with open(READINGS) as handle:
            source = handle.read()
        self.assertIn("Self::Conquest => &CONQUEST_TABLES,", source)
        self.assertIn("Self::ConquestOfThree => &CONQUEST_OF_THREE_TABLES,", source)
        self.assertIn("Self::Conquest => Some(&CONQUEST_REACH),", source)
        self.assertIn("Self::ConquestOfThree => Some(&CONQUEST_OF_THREE_REACH),", source)
        self.assertIn("(reach.reads_beside, reach.under_mercy_beside)", source)
        self.assertIn("(reach.reads, reach.under_mercy)", source)
        self.assertIn("(set <= reach.together", source)
        self.assertIn("&& own.iter().all(|thing| reads.contains(thing))", source)
        self.assertIn("&& (!mercy || under_mercy))", source)
        self.assertIn("forecast.target == VictoryTarget::Domination", source)

    def test_two_things_that_read_no_closer_together_are_kept_apart(self):
        """Each of two things of the player's own can be carried alone and the two together
        read no closer than the forecaster: a turn limit cut short and a second victory type
        to win make a game that ends on its limit, where the forecaster's clock already is.
        Every pair played together in enough games is held to the two headline means
        (neither further, one closer), the pair furthest from it set apart first and the
        rest judged again without its games; the gate reads no game with both."""
        rec = record()
        made, readers = rec["set_up"], rec["setups"]["readers"]
        fewest = made["fewest_games"]

        def closer(read):
            pairs = [(read["before"][key], read["after"][key]) for key in ("winner", "soonest")]
            return (read["games"] >= fewest and all(a <= b for b, a in pairs)
                    and any(a < b for b, a in pairs))

        apart = made["together"]["apart"]
        self.assertEqual(readers["apart"], [name.split(" with ") for name in apart])
        for name, read in apart.items():
            self.assertGreaterEqual(read["games"], fewest, name)
            self.assertFalse(closer(read), name)
            self.assertFalse(read["closer"], name)
        # Every other pair played together in enough games reads closer, the games of the
        # pairs kept apart left out.
        judged = 0
        for name, read in made["together"]["kinds"].items():
            self.assertNotIn(name, apart)
            self.assertEqual(read["closer"], closer(read), name)
            if read["games"] >= fewest:
                self.assertTrue(read["closer"], name)
                judged += 1
        self.assertGreaterEqual(judged, 14)
        # What was played and what it showed.
        self.assertEqual(list(apart), ["shorter_turn_limit with required_victories"])
        both = apart["shorter_turn_limit with required_victories"]
        self.assertGreaterEqual(both["ended_on_the_limit"], 0.8 * both["games"])
        self.assertGreater(both["after"]["winner"], both["before"]["winner"])
        self.assertLess(both["before"]["soonest"], 8)
        # A shorter limit with a larger map, a later start or teams reads closer by five
        # turns and more on both clocks, on sixty games or more each.
        for name in ("map_size_larger with shorter_turn_limit", "start_era with shorter_turn_limit",
                     "shorter_turn_limit with teams"):
            read = made["together"]["kinds"][name]
            self.assertGreaterEqual(read["games"], 60, name)
            self.assertLess(read["after"]["winner"], read["before"]["winner"] - 5, name)
            self.assertLess(read["after"]["soonest"], read["before"]["soonest"] - 5, name)
        # The engine's list is the record's.
        with open(TABLE) as handle:
            table = squeezed(handle.read())
        listed = "".join(f"(Setting::{SETUP_KINDS[one]},Setting::{SETUP_KINDS[other]}),"
                         for one, other in readers["apart"])
        self.assertIn(f"pub(super)staticSET_UP_APART:[(Setting,Setting);{len(readers['apart'])}]="
                      f"[{listed.rstrip(',')}];", table)

    def test_settings_of_the_players_own_are_read_together_as_far_as_such_games_read_closer(self):
        """Two or three things of the player's own in one game, each carried alone: games the
        engine played so, never fitted on, scored by the shipped clocks. The fit speaks for
        two at once when every pair of carried kinds one game can have read closer on enough
        games, for three when every three did too, and the engine's switch is the record's."""
        rec = record()
        own, several = rec["setups"], rec["setups"]["together"]
        closer = {}
        for name, held in several["held_out"].items():
            before, after = held["before"], held["after"]
            closer[name] = (held["games"] >= own["fewest_games"]
                            and after["winner_mean"] < before["winner_mean"]
                            and after["phases"]["all"]["mean"] < before["phases"]["all"]["mean"])
            self.assertEqual(held["closer"], closer[name], name)
            # Every game counted had each of its settings within what is carried alone.
            for value in held["values"]:
                for part in value.split(" with "):
                    kind, far = part.rsplit(" ", 1)
                    carried = own["carried"][kind]
                    self.assertTrue(carried if kind in WHOLE_KINDS else int(far) <= carried, value)
        at_once, asked = together_reach(own["carried"], closer)
        self.assertEqual(several["asked"], asked)
        self.assertEqual(several["carried"], at_once)
        # What was played and what it showed.
        self.assertEqual(at_once, SETTINGS_TOGETHER)
        self.assertEqual(len(asked["2"]), 5)
        self.assertEqual(len(asked["3"]), 2)
        for combo in asked["2"] + asked["3"][:SETTINGS_TOGETHER - 1]:
            held = several["held_out"][" with ".join(combo)]
            self.assertGreaterEqual(held["games"], 40, combo)
            self.assertLess(held["after"]["winner_mean"], 0.8 * held["before"]["winner_mean"], combo)
            self.assertLess(held["after"]["winner_unpriced"], 0.02, combo)

    def test_the_fit_holds_on_another_map_and_with_victories_switched_off(self):
        """Which is why neither is something the engine asks about before it publishes."""
        axes = record()["held_out"]["by_axis"]
        for axis in ("map", "victories_off"):
            self.assertGreater(len(axes[axis]), 2, axis)
            for value, scores in axes[axis].items():
                if scores["games"] < 100:
                    continue        # a handful of games is not a figure
                before, after = scores["before"], scores["after"]
                self.assertLess(after["winner"], 0.75 * before["winner"], (axis, value))
                self.assertLess(after["soonest"], 0.85 * before["soonest"], (axis, value))

    def test_another_pool_of_agents_is_read_by_the_site_tables_habits(self):
        """The screen's seats are random draws of genes, not the roster. Their winner's clock
        is still closer than the forecaster's, and the table's soonest clock runs early: the
        fit expects a seat to finish the way a roster agent would."""
        scores = record()["held_out"]["pools"]["screen"]
        before, after = scores["before"], scores["after"]
        self.assertGreaterEqual(scores["games"], 500)
        self.assertLess(after["winner_mean"], before["winner_mean"])
        self.assertGreater(after["phases"]["all"]["mean"], before["phases"]["all"]["mean"])
        self.assertLess(after["phases"]["all"]["bias"], -10.0)

    def test_the_table_is_small(self):
        with open(TABLE) as handle:
            numbers = re.findall(r"-?\d+\.\d+(?:e-?\d+)?", handle.read())
        # Three fits: the engine's own games, the mirrored ones, and the one that reads the setup.
        self.assertLess(8 * len(numbers), 32_000)

    def test_the_table_held_on_games_played_on_a_later_engine(self):
        """`score.py --write` on games played after the fit, by the build that carries its
        table: what the table took off the held-out games it took off these, a turn or two
        short."""
        with open(FRESH) as handle:
            played = json.load(handle)
        fresh = played["site"]
        held = record()["held_out"]["stock"]
        self.assertGreaterEqual(fresh["games"], 200)
        self.assertGreaterEqual(fresh["seeds"][0], 20261224900000)     # past every seed fitted on
        before, after = fresh["before"], fresh["after"]
        self.assertLess(after["winner_mean"], 0.5 * before["winner_mean"])
        self.assertLess(after["winner_unpriced"], 0.02)
        for road in ("science", "culture", "religious", "diplomatic"):
            self.assertLess(after["roads"][road]["mean"], 0.65 * before["roads"][road]["mean"], road)
        soonest, was = after["phases"]["all"], before["phases"]["all"]
        self.assertLess(soonest["mean"], 0.75 * was["mean"])
        self.assertLess(abs(soonest["bias"]), 7.0)
        self.assertGreater(was["bias"], 10.0)
        self.assertGreater(soonest["right"], 2.3 * was["right"])
        self.assertGreater(fresh["interval"]["winner_mean"]["gain"][0], 10.0)
        self.assertGreater(fresh["interval"]["soonest_mean"]["gain"][0], 2.5)
        # The roster and the engine move every day, and the table shows its age: further
        # out than on the held-out games, by less than a turn and a half and less than three.
        drift = after["winner_mean"] - held["after"]["winner_mean"]
        self.assertTrue(0.3 < drift < 1.5, drift)
        drift = soonest["mean"] - held["after"]["phases"]["all"]["mean"]
        self.assertTrue(1.0 < drift < 3.0, drift)

    def test_the_other_tables_held_on_games_played_on_a_later_engine(self):
        """A draw of the shapes published to, played after the fit: closer by the fitted
        clocks at every speed."""
        with open(FRESH) as handle:
            played = json.load(handle)
        other = played["other_tables"]
        self.assertGreaterEqual(other["games"], 160)
        self.assertGreaterEqual(other["seeds"][0], 20261224950000)
        before, after = other["before"], other["after"]
        self.assertLess(after["winner_mean"], 0.75 * before["winner_mean"])
        self.assertLess(after["phases"]["all"]["mean"], 0.5 * before["phases"]["all"]["mean"])
        self.assertLess(after["winner_unpriced"], 0.02)
        self.assertLess(abs(after["phases"]["all"]["bias"]), 6.0)
        self.assertGreater(after["phases"]["all"]["right"], 1.5 * before["phases"]["all"]["right"])
        self.assertGreater(other["interval"]["winner_mean"]["gain"][0], 3.0)
        self.assertGreater(other["interval"]["soonest_mean"]["gain"][0], 30.0)
        games = 0
        for speed in SPEED_LIMITS:
            at_speed = played[f"other_tables_{speed}"]
            games += at_speed["games"]
            self.assertGreaterEqual(at_speed["games"], 24, speed)
            self.assertLess(at_speed["after"]["winner_mean"], at_speed["before"]["winner_mean"], speed)
            self.assertLess(at_speed["after"]["phases"]["all"]["mean"],
                            at_speed["before"]["phases"]["all"]["mean"], speed)
        self.assertEqual(games, other["games"])
        # On the readings the forecaster speaks on too (it is scored on those alone), the
        # fitted clock is less than half as far out at every speed, and for the Religious
        # road, where the forecaster speaks least, no further out at any.
        for speed in SPEED_LIMITS:
            same = played[f"other_tables_{speed}"]["same_readings"]
            self.assertLess(same["all"]["after"], 0.5 * same["all"]["before"], speed)
            self.assertLess(same["religious"]["after"], same["religious"]["before"], speed)
            self.assertLess(same["religious"]["both"], 0.5 * same["religious"]["n"], speed)
        same = played["site"]["same_readings"]
        self.assertLess(same["all"]["after"], 0.35 * same["all"]["before"])
        marathon = played["other_tables_marathon"]
        self.assertGreater(marathon["interval"]["winner_mean"]["gain"][0], 5.0)
        self.assertGreater(marathon["interval"]["soonest_mean"]["gain"][0], 80.0)
        self.assertLess(abs(marathon["after"]["phases"]["all"]["bias"]), 12.0)
        # Only a group with games enough to say something has an entry of its own.
        self.assertEqual(sorted(played), sorted(
            ["site", "other_tables", "other_tables_already", "tables_added"]
            + [f"other_tables_{speed}" for speed in SPEED_LIMITS]
            + [f"difficulty_{level}" for level in ("settler", "warlord", "prince", "emperor", "immortal")]))
        for name, scores in played.items():
            if not name.startswith("other_tables"):
                self.assertGreaterEqual(scores["games"], 20, name)

    def test_the_refit_is_read_against_the_table_before_on_the_same_boards(self):
        """`score.py --before`: the games played after the refit, read by the table it
        replaced as well (that table's arithmetic at the shapes it was published to, the
        forecaster elsewhere)."""
        with open(FRESH) as handle:
            played = json.load(handle)
        gain = lambda name, key: played[name]["replaced"]["interval"][key]["gain"]
        # The other tables both were published at: closer for the seat that wins, by more
        # than chance and less than two turns; the soonest clock is not told apart.
        both = played["other_tables_already"]
        self.assertGreaterEqual(both["games"], 130)
        self.assertGreater(gain("other_tables_already", "winner_mean")[0], 0.0)
        self.assertLess(gain("other_tables_already", "winner_mean")[1], 2.0)
        low, high = gain("other_tables_already", "soonest_mean")
        self.assertTrue(low < 0.0 < high, (low, high))
        # The stock table: a tenth or two of a turn further for the seat that wins, and the
        # soonest clock where it was.
        low, high = gain("site", "winner_mean")
        self.assertTrue(-0.3 < low and high < 0.0, (low, high))
        low, high = gain("site", "soonest_mean")
        self.assertTrue(-0.1 < low and high < 0.2, (low, high))
        # The tables added are Settler's, where the table before left the forecaster.
        added, settler = played["tables_added"], played["difficulty_settler"]
        self.assertEqual(added["games"], settler["games"])
        self.assertEqual(added["after"], settler["after"])
        self.assertGreaterEqual(added["games"], 28)
        self.assertEqual(added["replaced"]["scores"], added["before"])
        before, after = added["before"], added["after"]
        self.assertGreater(added["interval"]["soonest_mean"]["gain"][0], 10.0)
        self.assertLess(after["phases"]["all"]["mean"], 0.6 * before["phases"]["all"]["mean"])
        self.assertGreater(after["phases"]["all"]["right"], 2.0 * before["phases"]["all"]["right"])
        self.assertGreater(before["winner_unpriced"], 0.5)
        self.assertLess(after["winner_unpriced"], 0.02)
        # The winner's own clock is not told apart on 28 games as the two are scored (the
        # forecaster on the readings it has a clock for); on the readings both have one
        # for, the fitted clock is about half as far out.
        low, high = added["interval"]["winner_mean"]["gain"]
        self.assertTrue(low < 0.0 < high, (low, high))
        same = added["same_readings"]["all"]
        self.assertLess(same["after"], 0.55 * same["before"])
        self.assertLess(same["both"], 0.5 * same["n"])

    def test_a_seats_own_acceleration_adds_nothing_to_its_clock(self):
        """The acceleration study's record, as the write-up reads it."""
        with open(ACCELERATION) as handle:
            study = json.load(handle)
        self.assertEqual(study["fields"], ["site"])
        self.assertGreaterEqual(study["held_out_games"], 500)
        grew = study["persistence"]
        # Economies accelerate, and faster than the 1.5 power the forecaster expects.
        self.assertTrue(2.0 <= grew["science"]["past"] <= grew["science"]["future"] <= 2.5)
        # A seat ahead of the table does not stay ahead, except in tourism.
        for name in ("science", "production", "culture"):
            self.assertLess(abs(grew[name]["correlation"]), 0.15, name)
            self.assertLess(abs(grew[name]["lifetime_correlation"]), 0.15, name)
        self.assertGreater(grew["tourism"]["correlation"], 0.3)
        # And telling the clocks about it moves none of them by a quarter of a turn.
        shipped = study["clocks"]["shipped"]
        for other in ("no_lifetime", "recent"):
            clocks = study["clocks"][other]
            self.assertLess(abs(clocks["winner_mean"] - shipped["winner_mean"]), 0.25, other)
            self.assertLess(abs(clocks["soonest_mean"] - shipped["soonest_mean"]), 0.25, other)
            for road, miss in clocks["roads"].items():
                self.assertLess(abs(miss - shipped["roads"][road]), 0.25, (other, road))

    def test_the_record_is_strict_json(self):
        """The engine's tests read the record too, and their parser takes no bare NaN."""
        def refuse(name):
            raise AssertionError(f"the record holds a bare {name}")
        with open(RECORD) as handle:
            json.load(handle, parse_constant=refuse)
        self.assertEqual(emit.plain({"mean": float("nan"), "rows": [1.5, float("inf")]}),
                         {"mean": None, "rows": [1.5, None]})

    def test_a_written_number_is_never_a_named_constant(self):
        self.assertNotEqual(emit.rounded(math.log(2)), float(f"{math.log(2):.6g}"))
        self.assertEqual(emit.rounded(1.23456789), 1.23457)
        self.assertEqual(emit.literal(emit.rounded(-0.0)), "0.0")
        self.assertEqual(emit.literal(1e-05), "1.0e-5")
        self.assertEqual(emit.literal(12.0), "12.0")


@unittest.skipIf(np is None, "the fit needs numpy")
class FitTest(unittest.TestCase):
    def games(self, seed, rows=6000):
        """Made-up rows whose real clock is known: log(turns + 3) = 4 + 0.5 a - 0.3 b + noise,
        most of them cut short by a game that ended first."""
        rng = np.random.default_rng(seed)
        x = rng.normal(size=(rows, 3))
        truth = 4.0 + 0.5 * x[:, 0] - 0.3 * x[:, 1]
        y = truth + 0.1 * rng.logistic(size=rows)
        cut = truth + rng.normal(0.0, 0.3, size=rows)
        obs = y <= cut
        return x, np.where(obs, y, cut), obs, truth

    def test_a_censored_fit_finds_the_clock_the_rows_were_made_from(self):
        import fitting
        x, y, obs, truth = self.games(3)
        self.assertLess(obs.mean(), 0.6)
        model = fitting.fit_regime(x, y, obs, censored_weight=1.0, hidden=0)
        miss = np.abs(fitting.log_turns(model, x) - truth)
        self.assertLess(float(np.median(miss)), 0.03)
        self.assertAlmostEqual(model["sigma"], 0.1, delta=0.03)
        # Winners alone are the rows that finished early: a clock fitted to them runs short.
        short = fitting.fit_regime(x, y, obs, censored_weight=0.0, hidden=0)
        self.assertLess(float(np.mean(fitting.log_turns(short, x) - truth)), -0.02)

    def test_the_network_reads_a_bend_a_straight_line_cannot(self):
        import fitting
        rng = np.random.default_rng(5)
        x = rng.normal(size=(8000, 2))
        truth = 4.0 + 0.6 * np.abs(x[:, 0])
        y = truth + 0.05 * rng.logistic(size=len(x))
        obs = np.ones(len(x), dtype=bool)
        line = fitting.fit_regime(x, y, obs, censored_weight=1.0, hidden=0)
        net = fitting.fit_regime(x, y, obs, censored_weight=1.0, hidden=8, epochs=60)
        line_miss = float(np.mean(np.abs(fitting.log_turns(line, x) - truth)))
        net_miss = float(np.mean(np.abs(fitting.log_turns(net, x) - truth)))
        self.assertLess(net_miss, 0.5 * line_miss)

    def test_the_written_model_answers_as_the_fit_did(self):
        import fitting
        x, y, obs, _ = self.games(7, rows=3000)
        model = emit.tidy(fitting.fit_regime(x, y, obs, censored_weight=0.1, hidden=4, epochs=20))
        for row, answer in zip(x[:25], fitting.turns(model, x[:25])):
            self.assertAlmostEqual(turns(model, list(row), 3.0), float(answer), delta=1e-9 * (1 + answer))

    def test_the_likeliest_of_several_starts_is_kept(self):
        import fitting
        x, y, obs, _ = self.games(5, rows=3000)
        bent = y + np.where(obs, 0.4 * np.tanh(2.0 * x[:, 2]), 0.0)
        model = fitting.fit_regime(x, bent, obs, censored_weight=1.0, hidden=4, epochs=20, seeds=(1, 2, 3))
        self.assertEqual(sorted(model["likelihood"]), ["1", "2", "3"])
        self.assertEqual(model["likelihood"][str(model["seed"])], max(model["likelihood"].values()))
        one = fitting.fit_regime(x, bent, obs, censored_weight=1.0, hidden=4, epochs=20, seed=model["seed"])
        self.assertEqual(one["hidden"], model["hidden"])

    def test_a_value_is_carried_on_enough_games_that_read_closer(self):
        import fit
        closer = {"games": fit.FEWEST_GAMES, "before": {"winner": 30.0, "soonest": 20.0},
                  "after": {"winner": 12.0, "soonest": 11.0}}
        self.assertTrue(fit.carried(closer))
        self.assertFalse(fit.carried(dict(closer, games=fit.FEWEST_GAMES - 1)))
        # Closer for the seat that wins and further for the table is not carried.
        self.assertFalse(fit.carried(dict(closer, after={"winner": 12.0, "soonest": 21.0})))
        self.assertFalse(fit.carried(dict(closer, after={"winner": 31.0, "soonest": 11.0})))

    def test_a_shape_is_published_to_when_every_two_of_its_values_were_played_together(self):
        import corpus
        import fit
        rule = {"seats": [4, 6], "speeds": ["online", "standard"], "difficulties": ["prince", "deity"],
                "fewest_together": 8, "together_needed": list(fit.KINDS),
                "together": {"seats 6, online": 900, "seats 6, prince": 900, "online, prince": 900,
                             "seats 4, online": 100, "seats 4, prince": 100,
                             "seats 6, standard": 60, "standard, prince": 60,
                             "seats 6, deity": 100, "online, deity": 100,
                             "seats 4, standard": 7}}
        limits = {"online": 250, "standard": 500}
        self.assertEqual(fit.published_shapes(rule, limits, corpus.LEVELS),
                         [[4, 250, 3], [6, 250, 3], [6, 250, 7], [6, 500, 3]])
        self.assertEqual(fit.pairs(6, "online", "prince"),
                         ("seats 6, online", "seats 6, prince", "online, prince"))
        # A kind of pair shown not to need it is not asked for: four seats at Standard were
        # played together seven times, and a size with a speed no longer has to be.
        waived = dict(rule, together_needed=[kind for kind in fit.KINDS if kind != "seats with speed"])
        self.assertEqual(fit.published_shapes(waived, limits, corpus.LEVELS),
                         [[4, 250, 3], [4, 500, 3], [6, 250, 3], [6, 250, 7], [6, 500, 3]])
        # With none asked for, every shape of the carried values.
        self.assertEqual(len(fit.published_shapes(dict(rule, together_needed=[]), limits, corpus.LEVELS)), 8)

    def test_a_kind_of_pair_is_waived_only_on_games_that_read_closer_beyond_chance(self):
        import fit

        def scores(games, winner, soonest):
            return {"games": games, "interval": {"winner_mean": {"gain": [winner, winner + 5]},
                                                 "soonest_mean": {"gain": [soonest, soonest + 5]}}}

        self.assertTrue(fit.closer_apart(scores(fit.FEWEST_GAMES, 0.5, 0.5)))
        self.assertFalse(fit.closer_apart(scores(fit.FEWEST_GAMES - 1, 0.5, 0.5)))
        self.assertFalse(fit.closer_apart(scores(400, -0.1, 3.0)))
        self.assertFalse(fit.closer_apart(scores(400, 3.0, -0.1)))

    def test_a_pair_of_values_is_set_apart_whole_and_the_stock_tables_never(self):
        import fit

        class Games:
            games = ([{"players": 6, "speed": "online", "difficulty": "prince"}] * 30
                     + [{"players": 4, "speed": "online", "difficulty": "prince"}] * 9
                     + [{"players": 4, "speed": "standard", "difficulty": "deity"}] * 6
                     + [{"players": 8, "speed": "quick", "difficulty": "deity"}] * 5
                     + [{"players": 8, "speed": "epic", "difficulty": "king"}] * 4
                     + [{"players": 2, "speed": "epic", "difficulty": "king"}] * 3
                     + [{"players": 3, "speed": "online", "difficulty": "king"}] * 2)

        mine = np.ones(len(Games.games), dtype=bool)
        mine[-1] = False
        for kind in fit.KINDS:
            part = fit.pair_parts(Games, mine, kind)
            first, second = (fit.OF_GAME[axis] for axis in kind.split(" with "))
            keys = [(game[first], game[second]) for game in Games.games]
            for key in set(keys):
                parts = {int(k) for k, other, fitted in zip(part, keys, mine) if other == key and fitted}
                self.assertEqual(len(parts), 1, (kind, key))
            self.assertTrue((part[:30] == -1).all(), kind)        # the stock table's own pair
            self.assertEqual(part[-1], -1)                        # not one of the fitted games
            self.assertTrue(set(part[part >= 0]) <= set(range(fit.FOLDS)))
        # Four seats at Prince is not the stock pair of a size with a difficulty; Online at
        # Prince is the stock pair of a speed with a difficulty.
        self.assertTrue((fit.pair_parts(Games, mine, "seats with difficulty")[30:39] >= 0).all())
        self.assertTrue((fit.pair_parts(Games, mine, "speed with difficulty")[30:39] == -1).all())

    def test_a_tables_shape_reads_as_the_engine_reads_it(self):
        import corpus
        self.assertEqual(corpus.shape(*corpus.STOCK), [6.0, 0.0, 3.0])
        seats, pace, level = corpus.shape(4, 500, "deity")
        self.assertEqual((seats, level), (4.0, 7.0))
        self.assertAlmostEqual(pace, math.log(2.0))
        self.assertEqual(corpus.LEVELS, record()["levels"])
        self.assertEqual(corpus.SHAPE, record()["shape"])

    def test_a_game_falls_in_the_same_part_however_the_games_are_gathered(self):
        import corpus
        seeds = np.arange(20261223000000, 20261223005000)
        part = corpus.fold(seeds, 5)
        self.assertEqual(sorted(set(part)), [0, 1, 2, 3, 4])
        self.assertTrue(all(abs((part == k).mean() - 0.2) < 0.03 for k in range(5)))
        self.assertTrue((corpus.fold(seeds[::-1], 5)[::-1] == part).all())

    def test_an_earlier_exports_parts_give_the_domination_readings(self):
        """`domination_readings` in learned_clock.rs, from the parts a build wrote before it
        read them itself."""
        import corpus
        parts = {"held": 1, "capitals": 6, "majors": 6, "alive": 5, "remaining": 5, "travel": 40.0,
                 "power": 99.0, "strongest": 199.0, "rival_power": 301.0, "capture": True,
                 "breach": False, "walls": True, "wars": 2, "taken": 3}
        shared = [0.4, 5.0, 1.6, 0.3]
        read = corpus.domination(shared, parts, "online", 250)
        self.assertEqual(len(read), len(corpus.DOMINATION))
        named = dict(zip(corpus.DOMINATION, read))
        self.assertEqual([named[key] for key in ("frac", "left", "cities", "score_share")], shared)
        self.assertAlmostEqual(named["held"], 1 / 6)
        self.assertEqual((named["remaining"], named["capture"], named["breach"], named["walls"],
                          named["wars"]), (5.0, 1.0, 0.0, 1.0, 2.0))
        self.assertAlmostEqual(named["edge"], math.log(100 / 200))
        self.assertAlmostEqual(named["power_share"], 99 / 400)
        self.assertAlmostEqual(named["taken"], math.log(4))
        self.assertAlmostEqual(named["alive"], 5 / 6)
        # The planner's own count: the march and fourteen Online turns a capital.
        self.assertAlmostEqual(named["clock_flat"], math.log(40 + 5 * 14 + 3))
        self.assertAlmostEqual(corpus.domination(shared, parts, "standard", 500)[15],
                               math.log((40 + 5 * 20) / 2 + 3))
        # No city to march from, or no capital left to take: no road to read.
        self.assertIsNone(corpus.domination([0.4, 5.0, 0.0, 0.3], parts, "online", 250))
        self.assertIsNone(corpus.domination(shared, dict(parts, remaining=0), "online", 250))

    def test_a_replayed_game_of_civilization_reads_as_a_played_one(self):
        import corpus
        game = corpus.hosted({
            "schema": "civvis-odds-v1", "source": "host-replay", "run": "run-1", "players": 6,
            "winners": [2], "end_turn": 171, "max_turns": 250, "speed": "GAMESPEED_ONLINE",
            "difficulty": "DIFFICULTY_DEITY", "victory": "VICTORY_TECHNOLOGY",
            "victories": {"technology": True, "culture": True, "religious": False,
                          "diplomatic": False, "conquest": True, "score": True},
            "reading_names": {"culture": ["frac"]},
            "samples": [{"turn": 5, "seats": [{"probe": {"seat": 0}}, {"probe": {"seat": 1}}]}],
        })
        self.assertEqual((game["schema"], game["field"]), ("civvis-clock-v2", "host"))
        self.assertEqual((game["speed"], game["difficulty"], game["victory"]),
                         ("online", "deity", "science"))
        self.assertEqual(game["victories"], ["science", "culture", "domination", "score"])
        self.assertEqual(game["majors"], [0, 1, 2, 3, 4, 5])
        self.assertEqual(game["samples"], [{"turn": 5, "seats": [{"seat": 0}, {"seat": 1}]}])
        self.assertEqual(game["seed"], corpus.hosted(dict(game_of("run-1")))["seed"])

    def test_a_mirrored_game_recorded_without_its_boards_is_no_game_of_the_corpus(self):
        """A game of Civilization VI none of our seats sat in replays to no reading at all:
        counted as a game it would pad every count of games the fit is judged on."""
        import corpus
        games = corpus.Corpus()
        games.add_game(game_of("run-1"))
        self.assertEqual((len(games.games), games.unread), (0, 1))

    def test_a_regime_learns_from_seats_another_regime_reads(self):
        """A mirror reads a rival's Science road from its reported figures until it has found
        a city of the rival's that could launch (`science_unseen`). The same figures are
        exported of a seat whose launch city is on the board (a probe's `taught`): the regime
        is fitted on both and gives a clock to the first alone. In a game of the engine's own
        every seat's cities are on the board, and its `taught` rows teach nothing."""
        import corpus
        import fit
        names = {regime: ["frac", "seats", "pace", "level"] + corpus.SETUP for regime in emit.REGIMES}
        tail = [6.0, 0.0, 7.0] + [0.0] * len(corpus.SETUP)

        def probe(readings, taught=()):
            return {"probe": {"alive": True, "published": [["science", None, "research"]],
                              "fitted": [["science", None]], "readings": readings,
                              "taught": list(taught)}}

        seen = probe([["science_build", [0.2] + tail]], [["science_unseen", [0.2] + tail]])
        unseen = probe([["science_unseen", [0.3] + tail]])
        unmet = probe([["science_unmet", [0.6] + tail]])
        mirrored = {"schema": "civvis-odds-v1", "source": "host-replay", "run": "run-9",
                    "players": 3, "winners": [1], "end_turn": 60, "max_turns": 250,
                    "speed": "GAMESPEED_ONLINE", "difficulty": "DIFFICULTY_DEITY",
                    "victory": "VICTORY_TECHNOLOGY", "victories": {}, "reading_names": names,
                    "samples": [{"turn": turn, "seats": [seen, unseen, unmet]} for turn in (5, 10)]}
        games = corpus.Corpus()
        games.add_game(mirrored)
        own = self.played(250)
        own["reading_names"] = names
        for sample in own["samples"]:
            sample["seats"] = [dict(seat, readings=[["science_flight", [0.5] + tail]],
                                    taught=[["science_unseen", [0.4] + tail]])
                               for seat in sample["seats"]]
        games.add_game(own)
        games.freeze()
        self.assertEqual(corpus.REGIME_ROAD["science_unseen"], "science")
        self.assertIn("science_unseen", fit.ROAD_REGIMES["science"])
        # A clock for the seat with no city on the board, on both turns...
        given = games.rows["science_unseen"]
        self.assertEqual(list(games.sample["seat"][given["sample"]]), [1, 1])
        self.assertEqual(list(given["x"][:, 0]), [0.3, 0.3])
        # ... and the fit's rows are those and the seat's that is seen, the mirror's alone.
        sid, x, _, obs, game = games.regime("science_unseen")
        self.assertEqual(sorted(games.sample["seat"][sid]), [0, 0, 1, 1])
        self.assertEqual(sorted(x[:, 0]), [0.2, 0.2, 0.3, 0.3])
        self.assertEqual(set(game), {0})
        self.assertEqual(list(obs), [True, True, False, False])
        self.assertEqual(len(games.regime("science_build")[0]), 2)
        models = {"science_unseen": {"index": [0], "low": [0.0], "high": [1.0], "mean": [0.0],
                                     "scale": [1.0], "linear": [0.0], "hidden": [], "out": [],
                                     "bias": math.log(23.0)}}
        shown = fit.clocks(games, models)
        road = corpus.ROAD["science"]
        self.assertEqual([round(float(v), 6) for v in shown[given["sample"], road]], [20.0, 20.0])
        self.assertEqual(int(np.isfinite(shown[:, road]).sum()), 2,
                         "no clock from the regime for a seat another regime reads")
        # A rival the mirror has not met is read by a regime of its own, on the same road:
        # its rows are that seat's alone, and its clock is given to no seat another reads.
        self.assertEqual(corpus.REGIME_ROAD["science_unmet"], "science")
        self.assertEqual(fit.ROAD_REGIMES["science"][-2:], ["science_unseen", "science_unmet"])
        self.assertEqual(fit.FILLING, ("science_unseen", "science_unmet"))
        blind = games.rows["science_unmet"]
        self.assertEqual(list(games.sample["seat"][blind["sample"]]), [2, 2])
        self.assertEqual(list(blind["x"][:, 0]), [0.6, 0.6])
        self.assertEqual(sorted(games.sample["seat"][games.regime("science_unmet")[0]]), [2, 2])
        both = dict(models, science_unmet=dict(models["science_unseen"], bias=math.log(43.0)))
        shown = fit.clocks(games, both)
        self.assertEqual([round(float(v), 6) for v in shown[blind["sample"], road]], [40.0, 40.0])
        self.assertEqual([round(float(v), 6) for v in shown[given["sample"], road]], [20.0, 20.0])
        self.assertEqual(int(np.isfinite(shown[:, road]).sum()), 4)
        # Each is judged with the ones before it in place and the ones after it left out
        # of both sides: what the first leaves is what the second is held against.
        part = {"tables": {"published": [[3, 250, corpus.LEVELS.index("deity")]]}}
        first = fit.filling(games, part, shown, "science_unseen", lambda line: None,
                            left_out=("science_unmet",))
        second = fit.filling(games, part, shown, "science_unmet", lambda line: None)

        def soonest(measured):
            return measured["phases"]["all"]["mean"]

        self.assertEqual((first["rows"], second["rows"]), (2, 2))
        self.assertEqual((first["without"]["winner_unpriced"], first["with"]["winner_unpriced"]), (1.0, 0.0))
        self.assertEqual(soonest(first["with"]), 32.5, "the winner's clock of 20 turns, 55 and 50 from the end")
        self.assertEqual(soonest(first["without"]), 190.0, "no clock on the table but the turn limit")
        self.assertEqual((soonest(second["without"]), soonest(second["with"])), (32.5, 32.5))
        # Held against the later regime's clocks instead, the first would answer for a
        # clock it never replaced: the rival not met's, 40 turns out and the closer here.
        alone = fit.filling(games, part, shown, "science_unseen", lambda line: None)
        self.assertEqual((soonest(alone["without"]), soonest(alone["with"])), (12.5, 32.5))
        self.assertEqual(int(np.isfinite(shown[:, road]).sum()), 4, "the clocks handed in are left as they were")
        # A game exported before the regime was read has its names and no row of it.
        before = self.played(250)
        del before["reading_names"]["science_unseen"]
        del before["reading_names"]["science_unmet"]
        older = corpus.Corpus()
        older.add_game(before)
        older.freeze()
        self.assertEqual(older.names["science_unseen"],
                         corpus.UNSEEN + corpus.SHAPE + corpus.SETUP)
        self.assertEqual(len(older.rows["science_unseen"]["sample"]), 0)
        with open(READINGS) as handle:
            source = handle.read()
        listed = source.split("Self::ScienceUnseen => &[")[1].split("]")[0]
        self.assertEqual(re.findall(r'"(\w+)"', listed), older.names["science_unseen"])
        # ... and so has one exported before a rival not met was read.
        self.assertEqual(older.names["science_unmet"], corpus.UNMET + corpus.SHAPE + corpus.SETUP)
        self.assertEqual(len(older.rows["science_unmet"]["sample"]), 0)
        listed = source.split("Self::ScienceUnmet => &[")[1].split("]")[0]
        self.assertEqual(re.findall(r'"(\w+)"', listed), older.names["science_unmet"])

    def played(self, limit, shown=None):
        """A two-seat game of one reading: the least the corpus reads."""
        probe = {"alive": True, "published": [["science", 40.0, "research"]],
                 "fitted": [["science", 30.0]], "readings": [["science_flight", [0.5, 6.0, 0.0, 3.0]]]}
        if shown is not None:
            probe["shown"] = shown
        return {"schema": "civvis-clock-v2", "field": "site", "seed": limit, "majors": [0, 1],
                "winners": [0], "end_turn": 60, "max_turns": limit, "speed": "online",
                "difficulty": "prince", "victory": "science", "victories": ["science", "culture"],
                "reading_names": {regime: ["frac", "seats", "pace", "level"] for regime in emit.REGIMES},
                "samples": [{"turn": 5, "seats": [probe, probe]}]}

    def test_mirrored_games_are_read_in_the_order_of_their_names(self):
        """A replay writes each game as it finishes, several at a time, so the order of its
        lines is the order of that run. The fit draws its games by their place, and the same
        games must make the same record however they were replayed: mirrored games are
        read in the order of their names. Games of the engine's own keep their file's."""
        import corpus
        import tempfile
        names = {regime: ["frac", "seats", "pace", "level"] + corpus.SETUP for regime in emit.REGIMES}
        probe = {"probe": {"alive": True, "published": [["science", None, "research"]],
                           "fitted": [["science", None]],
                           "readings": [["science_flight", [0.5, 3.0, 0.0, 7.0] + [0.0] * len(corpus.SETUP)]]}}

        def mirrored(run):
            return {"schema": "civvis-odds-v1", "source": "host-replay", "run": run, "players": 3,
                    "winners": [1], "end_turn": 60, "max_turns": 250, "speed": "GAMESPEED_ONLINE",
                    "difficulty": "DIFFICULTY_DEITY", "victory": "VICTORY_TECHNOLOGY", "victories": {},
                    "reading_names": names, "samples": [{"turn": 5, "seats": [probe, probe, probe]}]}

        def read(games):
            with tempfile.NamedTemporaryFile("w", suffix=".jsonl") as handle:
                for game in games:
                    handle.write(json.dumps(game) + "\n")
                handle.flush()
                return [game["seed"] for game in corpus.load([handle.name]).games]

        runs = ["run-b", "run-a", "run-c"]
        seeds = [zlib.crc32(run.encode()) for run in sorted(runs)]
        self.assertEqual(read([mirrored(run) for run in runs]), seeds)
        self.assertEqual(read([mirrored(run) for run in reversed(runs)]), seeds)
        own = []
        for seed in (9, 3, 5):
            game = self.played(250)
            game["seed"] = seed
            own.append(game)
        self.assertEqual(read(own), [9, 3, 5])

    def test_an_interval_over_few_games_is_drawn_often_enough_to_read_its_ends(self):
        """An interval's ends are estimates too. Drawn 2,000 times, the low end of what a fit
        took off twenty-two games moved by most of a turn with the seed of the draw alone, and
        a table is lent on the sign of that end. A group of few games is drawn more often,
        so that the end is read to a few hundredths; one of thousands is drawn as before."""
        import corpus
        import score
        self.assertEqual(score.draws_for(2000), score.FEWEST_DRAWS)
        self.assertEqual(score.draws_for(40_000), score.FEWEST_DRAWS)
        self.assertGreaterEqual(score.draws_for(22), 180_000)
        self.assertGreaterEqual(score.draws_for(90), 44_000)
        games = corpus.Corpus()
        spread = np.random.default_rng(3).normal(0.0, 12.0, 22)
        for index, off in enumerate(spread):
            game = self.played(250)
            game["seed"] = index
            for sample in game["samples"]:
                sample["seats"] = [dict(seat, published=[["science", 85.0 + float(off), "research"]])
                                   for seat in sample["seats"]]
            games.add_game(game)
        games.freeze()
        every = np.ones(len(games.sample["game"]), bool)
        # The fit's clock is the end to the turn; the forecaster's is off by the spread.
        fitted = np.full_like(games.published, np.nan)
        fitted[:, corpus.ROAD["science"]] = 55.0

        def low(draws, seed):
            return score.intervals(games, games.published, fitted, every, draws, seed)["winner_mean"]["gain"][0]

        few = [low(2000, seed) for seed in range(7, 19)]
        often = [low(None, seed) for seed in range(7, 19)]
        self.assertGreater(max(few) - min(few), 4 * (max(often) - min(often)))
        self.assertGreater(max(few) - min(few), 0.3)
        self.assertLess(max(often) - min(often), 0.1)
        # The draws are one stream: the first 2,000 of the many are the 2,000 of before.
        self.assertEqual(low(2000, 7), score.intervals(games, games.published, fitted, every, 2000)["winner_mean"]["gain"][0])

    def test_a_game_with_a_turn_limit_of_its_own_is_set_apart(self):
        """The engine reads a game on its speed's clock whatever limit it was given, and
        publishes no fit for one whose limit is its own: so does the corpus."""
        import corpus
        games = corpus.Corpus()
        for limit in (250, 120):
            games.add_game(self.played(limit))
        games.freeze()
        self.assertEqual(list(games.own_limit), [False, True])
        self.assertEqual(list(games.sample["pace"]), [250] * 4)
        self.assertEqual(list(games.sample["limit"]), [250, 250, 120, 120])
        self.assertEqual(list(games.stretch(np.arange(4))), [1.0] * 4)
        self.assertEqual(corpus.SPEED_LIMITS, SPEED_LIMITS)

    def test_a_game_of_a_setup_of_its_own_is_set_apart(self):
        """A game begun in a later era, or on another size of map than its majors are dealt,
        is marked and the fit is made on neither; how far it is from the recorded setup is
        what its games are scored by."""
        import corpus
        import fit
        games = corpus.Corpus()
        for setup in ({}, {"start_era": 0, "map_size": "small", "dealt_size": "small"},
                      {"start_era": 2, "map_size": "small", "dealt_size": "small"},
                      {"start_era": 0, "map_size": "tiny", "dealt_size": "small"},
                      {"start_era": 0, "map_size": "large", "dealt_size": "small"},
                      {"start_era": 1, "map_size": "standard", "dealt_size": "small"}):
            games.add_game(dict(self.played(250), **setup))
        games.add_game(self.played(400))
        games.add_game(self.played(150))
        games.freeze()
        self.assertEqual(list(games.own_setup), [False, False, True, True, True, True, False, False])
        self.assertEqual([game["era"] for game in games.games], [0, 0, 2, 0, 0, 1, 0, 0])
        self.assertEqual([game["size"] for game in games.games], [0, 0, 0, -1, 2, 1, 0, 0])
        self.assertEqual([fit.setup_of(game) for game in games.games],
                         [None, None, ("start_era", 2), ("map_size_smaller", 1), ("map_size_larger", 2),
                          None, ("longer_turn_limit", 400), ("shorter_turn_limit", 4)])
        self.assertEqual(corpus.MAP_SIZES[:4], ["duel", "tiny", "small", "standard"])
        # A turn limit short of the speed's own counts by the tenths of it it is short,
        # rounded up, at any speed (`learned_clock::tenths_short`, which a test of the
        # engine's holds to the same pairs).
        for limit, own, tenths in SHORT_LIMITS:
            self.assertEqual(fit.tenths_short(limit, own), tenths, (limit, own))
        # Carried as far as every value on the way read closer; a longer turn limit, when
        # every limit played did.
        for kind, closer, far in (("start_era", {1: True, 2: True, 3: False, 4: True}, 2),
                                  ("start_era", {2: True}, 0), ("map_size_larger", {}, 0),
                                  ("map_size_smaller", {1: True}, 1),
                                  ("longer_turn_limit", {400: True}, True),
                                  ("longer_turn_limit", {400: True, 600: False}, False),
                                  ("shorter_turn_limit", {}, 0),
                                  ("shorter_turn_limit", {1: True, 2: True, 3: True, 4: False}, 3),
                                  ("shorter_turn_limit", {1: False, 2: True}, 0)):
            self.assertEqual(fit.reach(kind, closer), far, (kind, closer))
            self.assertEqual(reach(kind, closer), far, (kind, closer))
        self.assertEqual(sorted(fit.SETUPS), sorted(SETUPS_CARRIED))

    def test_the_clocks_a_build_shows_are_read_where_it_wrote_them(self):
        import corpus
        import score
        shows = corpus.Corpus()
        shows.add_game(self.played(250, shown=[["science", 40.0], ["culture", None]]))
        shows.freeze()
        science, culture = corpus.ROAD["science"], corpus.ROAD["culture"]
        # A build that says what it shows is taken at its word: here the forecaster's clock,
        # as at a table its fit is not published to.
        self.assertEqual(list(score.engine(shows)[:, science]), [40.0, 40.0])
        self.assertTrue(np.isnan(score.engine(shows)[:, culture]).all())
        silent = corpus.Corpus()
        silent.add_game(self.played(250))
        silent.freeze()
        self.assertIsNone(silent.shown)
        self.assertEqual(list(score.engine(silent)[:, science]), [30.0, 30.0])

    def test_a_clock_is_held_to_the_last_turn_and_the_score_clock_is_the_top_scores(self):
        """What the standings do with the game's last turn (`last_turn::hold`), on the same
        figures: a road read past the turn limit is held to it and one read inside it is
        left alone; the Score clock reads the limit for the top score of the table, every
        living rival counted, and for nobody else; and a game with no limit keeps every
        clock as read. A game its limit ended is dated on the limit, not on the wrap past
        it the export counts to."""
        import corpus
        import score

        def seat(science, own, best, alive=True, score_clock=None):
            return {"alive": alive, "score": [own, best],
                    "published": [["science", science, "research"], ["score", score_clock, "score_standing"]],
                    "fitted": [["science", None]],
                    "readings": [["science_flight", [0.5, 6.0, 0.0, 3.0]]]}

        def game(limit, end, victory, winner, seats):
            return {"schema": "civvis-clock-v2", "field": "site", "seed": limit * 1000 + end,
                    "majors": list(range(len(seats))), "winners": [winner], "end_turn": end,
                    "max_turns": limit, "speed": "online", "difficulty": "prince",
                    "victory": victory, "victories": ["science", "score"],
                    "reading_names": {regime: ["frac", "seats", "pace", "level"] for regime in emit.REGIMES},
                    "samples": [{"turn": 100, "seats": seats}]}

        games = corpus.Corpus()
        # The limit ended this one: seat 1 has the top score and has not met everybody (the
        # forecaster gave it no Score clock), seat 0 is read 80 turns out with 60 to play,
        # seat 2 is level with the top and seat 3, higher than all of them, has fallen.
        games.add_game(game(160, 161, "score", 1, [
            seat(80.0, 300, 400), seat(40.0, 400, 400), seat(None, 400, 400),
            seat(20.0, 900, 400, alive=False)]))
        # No limit at all: nothing is held and nobody is crowned by one.
        games.add_game(game(100_000, 140, "science", 0, [
            seat(500.0, 300, 200, score_clock=7.0), seat(40.0, 200, 300)]))
        # Score is not one of this game's victories.
        off = game(160, 161, "science", 0, [seat(80.0, 300, 200), seat(40.0, 200, 300)])
        off["victories"] = ["science"]
        games.add_game(off)
        games.freeze()
        science, crown = corpus.ROAD["science"], corpus.ROAD["score"]
        self.assertEqual(list(games.crowned), [False, True, True, False, True, False, True, False])
        shown = score.held(games, games.published)
        self.assertEqual(list(shown[:4, science][[0, 1, 3]]), [60.0, 40.0, 20.0])
        self.assertTrue(np.isnan(shown[2, science]))
        self.assertTrue(np.isnan(shown[0, crown]) and np.isnan(shown[3, crown]))
        self.assertEqual(list(shown[1:3, crown]), [60.0, 60.0])
        self.assertEqual(list(shown[4:6, science]), [500.0, 40.0])
        self.assertEqual(shown[4, crown], 7.0)
        self.assertEqual(list(shown[6:, science]), [60.0, 40.0])
        self.assertTrue(np.isnan(shown[6:, crown]).all())
        # Held again, nothing moves.
        again = score.held(games, shown)
        self.assertTrue(np.array_equal(again, shown, equal_nan=True))
        self.assertEqual(score.past_the_last_turn(games, games.published), 2 / 6)
        self.assertEqual(score.past_the_last_turn(games, shown), 0.0)
        # The rule the standings do not have, for the study that says why: a road read
        # inside the limit, within a share of the turns left to it, read as the limit too.
        # Seat 1 is read 40 turns out with 60 to play: two thirds of the way.
        self.assertTrue(np.array_equal(score.held(games, games.published, 0.0), shown, equal_nan=True))
        self.assertEqual(score.held(games, games.published, 0.3)[1, science], 40.0)
        nearer = score.held(games, games.published, 0.4)
        self.assertEqual(list(nearer[:4, science][[0, 1, 3]]), [60.0, 60.0, 20.0])
        self.assertEqual(list(nearer[4:6, science]), [500.0, 40.0])
        self.assertTrue(np.array_equal(nearer[:, crown], shown[:, crown], equal_nan=True))
        # Dated as the standings date it, the limit's own game ended on turn 160 and its
        # winner's Score clock named the turn; by the export's count it was a turn short.
        on_time = score.dated(games)
        self.assertEqual(list(on_time.sample["end"]), [160] * 4 + [140] * 2 + [160] * 2)
        self.assertEqual(list(games.sample["end"]), [161] * 4 + [140] * 2 + [161] * 2)
        rows = games.sample["game"] == 0
        self.assertEqual(score.measure(on_time, shown, rows)["roads"]["score"]["mean"], 0.0)
        self.assertEqual(score.measure(games, shown, rows)["roads"]["score"]["mean"], 1.0)
        self.assertEqual(score.measure(on_time, games.published, rows)["roads"]["score"]["unpriced"], 1.0)
        # An export from before the probe wrote the scores: the forecaster's own Score clock
        # says who had the top one.
        older = corpus.Corpus()
        blind = game(160, 161, "score", 0, [seat(80.0, 0, 0, score_clock=60.0), seat(40.0, 0, 0)])
        for probe in blind["samples"][0]["seats"]:
            del probe["score"]
        older.add_game(blind)
        older.freeze()
        self.assertEqual(list(older.crowned), [True, False])

    def test_the_domination_road_is_fitted_only_for_games_conquest_alone_can_win(self):
        """The fit of conquests is made for the games only conquest can win (Score on the
        turn limit aside), of a size enough of them ended by conquest at. A game with
        another road open is never one of them, however it ended; and where too few games
        ended by conquest nothing is fitted and the road stays the forecaster's."""
        import corpus
        import fit

        def game(seed, victories, victory, seats=2):
            probe = {"alive": True, "published": [["domination", 40.0, "strength"]],
                     "fitted": [["domination", None]],
                     "readings": [["domination", [0.5, float(seats), 0.0, 3.0]]]}
            made = self.played(250)
            made.update(seed=seed, victories=victories, victory=victory, majors=list(range(seats)),
                        samples=[{"turn": 5, "seats": [probe] * seats}])
            return made

        games = corpus.Corpus()
        for seed in range(6):
            games.add_game(game(seed, ["domination"], "domination"))
        games.add_game(game(6, ["domination", "score"], "score"))
        games.add_game(game(7, ["science", "domination"], "domination"))
        games.add_game(game(8, ["domination"], None, seats=3))
        games.freeze()
        self.assertEqual([fit.only_conquest(one) for one in games.games], [True] * 7 + [False, True])
        kinds, games_of, mine = fit.conquest_kinds(games)
        self.assertEqual(kinds, {
            "seats 2, only conquest": {"seats": 2, "only_conquest": True, "games": 7, "won": 6,
                                       "fitted": False, "carried": False},
            "seats 2, another road open": {"seats": 2, "only_conquest": False, "games": 1, "won": 1,
                                           "fitted": False, "carried": False},
            "seats 3, only conquest": {"seats": 3, "only_conquest": True, "games": 1, "won": 0,
                                       "fitted": False, "carried": False},
        })
        self.assertFalse(mine.any())
        self.assertEqual(list(games_of["seats 2, another road open"]), [False] * 7 + [True, False])
        # With no kind fitted there is no fit of conquests: no model, no table.
        made = fit.conquest(games, {"censored_weight": dict(fit.WEIGHTS)}, lambda line: None)
        self.assertEqual((made["kept"], made["models"], made["checks"], made["tables"]["published"]),
                         (False, {}, [], []))
        self.assertEqual((made["games"], made["won"]), (9, 7))
        self.assertEqual(fit.NO_CONQUEST["tables"]["published"], [])
        # Six conquests are enough of them once six are asked for: the duels only conquest
        # can win are the fit's, the one with another road open and the table of three never.
        fewest = fit.FEWEST_WINNING_GAMES
        fit.FEWEST_WINNING_GAMES = 6
        try:
            kinds, _, mine = fit.conquest_kinds(games)
        finally:
            fit.FEWEST_WINNING_GAMES = fewest
        self.assertEqual([name for name, kind in kinds.items() if kind["fitted"]], ["seats 2, only conquest"])
        self.assertEqual(list(mine), [True] * 7 + [False, False])
        fit.FEWEST_WINNING_GAMES = 1
        try:
            kinds, _, mine = fit.conquest_kinds(games)
        finally:
            fit.FEWEST_WINNING_GAMES = fewest
        self.assertFalse(kinds["seats 2, another road open"]["fitted"])

    def test_a_mean_with_nothing_to_average_is_no_further_out(self):
        """A setting is carried when the soonest clock is closer and the winner's own no
        further out. Where every game ran to its turn limit no seat won by conquest, the
        winner's own clock has nothing to average, and nothing is further out."""
        import fit
        nothing = float("nan")
        self.assertTrue(fit.no_further(3.0, 3.0))
        self.assertTrue(fit.no_further(2.5, 3.0))
        self.assertFalse(fit.no_further(3.5, 3.0))
        self.assertTrue(fit.no_further(nothing, nothing))
        # How far a setting is carried: as far as every value on the way read closer.
        self.assertEqual(fit.reach("start_era", {1: True, 2: True, 3: False, 4: True}), 2)
        self.assertEqual(fit.reach("mercy_rule", {1: True}), 1)
        self.assertEqual(fit.reach("mercy_rule", {1: False}), 0)

    def test_the_fits_of_a_study_are_the_same_made_one_at_a_time_or_together(self):
        import fit
        made = []
        for jobs in (1, 3):
            said = []
            fit._STUDY.clear()
            original, fit.fit_models = fit.fit_models, lambda *a, **k: (k["log"]("fitted"), a[1].sum())[1]
            try:
                parts, shipped = fit.fit_parts(None, np.ones(10, dtype=bool), np.arange(10) % fit.FOLDS,
                                               None, None, None, jobs, said.append)
                self.assertEqual(fit.fit_parts(None, np.ones(10, dtype=bool), np.arange(10) % fit.FOLDS,
                                               None, None, None, jobs, said.append, whole=False),
                                 (parts, None))
            finally:
                fit.fit_models = original
            made.append((parts, shipped, said))
        self.assertEqual(made[0], made[1])
        self.assertEqual((made[0][0], made[0][1]), ([8] * fit.FOLDS, 10))
        self.assertEqual(len(made[0][2]), 2 * (fit.FOLDS + 1) + 2 * fit.FOLDS)

    def test_a_batch_of_the_draw_is_the_same_shape_every_time(self):
        """The tables the fit was shown are a draw by batch number: playing a batch again, on
        the engine that played it, plays the same games."""
        import play_tables
        first = {"players": 6, "speed": "standard", "difficulty": "deity", "map": "continents",
                 "victories": ""}
        self.assertEqual(play_tables.drawn(0), first)
        self.assertEqual(play_tables.command("bin", first, play_tables.FIRST_SEED, 4),
                         ["bin", "--field", "site", "--games", "4", "--jobs", "4", "--players", "6",
                          "--speed", "standard", "--difficulty", "deity", "--map", "continents",
                          "--every", "10", "--start-seed", "20261223000000"])
        off = dict(first, victories="science,culture,domination,score")
        self.assertEqual(play_tables.command("bin", off, 7, 3)[-2:], ["--victories", off["victories"]])
        shapes = [play_tables.drawn(batch) for batch in range(400)]
        # Every size, speed and difficulty comes up, the stock table's own no more than others.
        self.assertEqual({shape["players"] for shape in shapes}, set(range(2, 13)))
        self.assertEqual({shape["speed"] for shape in shapes}, set(SPEED_LIMITS))
        self.assertEqual({shape["difficulty"] for shape in shapes}, set(record()["levels"]))
        self.assertEqual(set(play_tables.EVERY), set(SPEED_LIMITS))

    def test_a_finished_game_of_civilization_is_kept_whole_and_once(self):
        """A lane's run folders are cleared within days. A run that ended in a victory is
        kept with its events; one that was resumed is kept once, under its last part's name,
        with every part's events in order; a run with no victory is not a game."""
        import gzip
        import tempfile
        import host_runs
        with tempfile.TemporaryDirectory() as scratch:
            runs, kept = os.path.join(scratch, "runs"), os.path.join(scratch, "kept")
            won = {"configured": True, "outcome": {"kind": "victory", "turn": 150}}

            def run(name, summary, events):
                folder = os.path.join(runs, "control", name)
                os.makedirs(folder)
                with open(os.path.join(folder, "summary.json"), "w") as handle:
                    json.dump(summary, handle)
                with open(os.path.join(folder, "events.jsonl"), "w") as handle:
                    handle.write(events)

            run("civvis-a", won, '{"turn": 1}\n')
            run("civvis-b", {"configured": True, "outcome": None}, '{"turn": 1}\n{"turn": 2}\n')
            run("civvis-b-cont1", {"configured": True, "outcome": None}, '{"turn": 3}\n')
            run("civvis-b-cont2", won, '{"turn": 4}\n')
            run("civvis-c", {"configured": True, "outcome": {"kind": "stopped"}}, '{"turn": 1}\n')
            os.makedirs(kept)
            said = []
            added = host_runs.keep(runs, kept, ["control", "no-such-lane"], said.append)
            self.assertEqual(added, ["civvis-civ6-runs__control__civvis-a",
                                     "civvis-civ6-runs__control__civvis-b-cont2"])
            self.assertEqual(sorted(os.listdir(kept)), added)
            whole = os.path.join(kept, added[1])
            with gzip.open(os.path.join(whole, "events.jsonl.gz"), "rt") as handle:
                turns = [json.loads(line)["turn"] for line in handle if line.strip()]
            self.assertEqual(turns, [1, 2, 3, 4])
            with open(os.path.join(whole, "parts.txt")) as handle:
                self.assertEqual(handle.read().split(),
                                 [os.path.join("control", name, "events.jsonl")
                                  for name in ("civvis-b", "civvis-b-cont1", "civvis-b-cont2")])
            with open(os.path.join(whole, "summary.json")) as handle:
                self.assertEqual(json.load(handle), won)
            # Kept once: a second pass adds nothing.
            self.assertEqual(host_runs.keep(runs, kept, ["control"], said.append), [])
            # A replay takes up where it stopped: a game with a line, or one that failed,
            # is not played again.
            out = os.path.join(scratch, "host.jsonl")
            self.assertEqual(host_runs.pending(kept, out), added)
            with open(out, "w") as handle:
                handle.write(json.dumps({"run": added[0]}) + "\n")
            self.assertEqual(host_runs.pending(kept, out), added[1:])
            with open(out + ".failed", "w") as handle:
                handle.write(added[1] + "\n")
            self.assertEqual(host_runs.pending(kept, out), [])
            self.assertEqual(host_runs.parts_of(os.path.join(runs, "control"), "civvis-a"),
                             [os.path.join(runs, "control", "civvis-a", "events.jsonl")])

    def test_a_table_is_found_in_an_engine_by_its_own_constants(self):
        """Which table a deployed engine shows is read off its bytes: a model's bias is in
        the engine's data as a 64-bit float, and the constants two tables share say nothing
        of either."""
        import struct
        import deployed
        first = "    Model {\n        bias: 2.5,\n    },\n    Model {\n        bias: 0.0,\n    },\n" \
                "    Model {\n        bias: -4.125,\n    },\n"
        second = first.replace("-4.125", "4.75")
        self.assertEqual(deployed.biases(first), [2.5, -4.125])
        constants = deployed.own({"first": first, "second": second})
        self.assertEqual(constants, {"first": [-4.125], "second": [4.75]})
        engine = b"\x00asm" + struct.pack("<d", 2.5) + b"code" + struct.pack("<d", 4.75)
        self.assertEqual(deployed.held(engine, constants["first"]), 0)
        self.assertEqual(deployed.held(engine, constants["second"]), 1)
        # The checked-in table has a bias for every fitted model of every fit.
        with open(TABLE) as handle:
            shipped = deployed.biases(handle.read())
        rec = record()
        self.assertEqual(len(shipped), len(rec["models"]) + len(rec["mirror"]["models"])
                         + len(rec["set_up"]["models"]) + len(rec["conquest"]["models"])
                         + len(rec["conquest_of_three"]["models"]))

    def test_a_seat_more_than_one_road_short_waits_behind_its_soonest_road(self):
        """`fit.behind`: of the roads the fit gives a seat a clock on, each behind the soonest
        waits for every road ahead that the seat has to finish first, at the game's speed;
        a road it has finished, a road of the forecaster's and a seat one road short are
        left as they are."""
        import types
        import fit
        nan = float("nan")
        clocks = np.array([[30.0, 10.0, 20.0, nan, 5.0]] * 3)
        own = np.array([[True, True, True, True, False]] * 3)       # the last road is the forecaster's
        games = types.SimpleNamespace(
            need=np.array([2, 1]),
            sample={"game": np.array([0, 0, 1]), "turn": np.array([100, 120, 100])},
            # The second road was finished on turn 110, between the first game's two readings.
            done=np.array([[-1, 110, -1, -1, -1], [-1, 110, -1, -1, -1], [-1, -1, -1, -1, -1]]),
            stretch=lambda rows: np.full(len(rows), 2.0))
        np.testing.assert_array_equal(fit.behind(games, clocks, own, 25),
                                      [[80.0, 10.0, 70.0, nan, 5.0],      # two short: 25 turns, twice over at this speed
                                       [30.0, 10.0, 20.0, nan, 5.0],      # one short
                                       [30.0, 10.0, 20.0, nan, 5.0]])     # a game of one victory
        self.assertIs(fit.behind(games, clocks, own, 0), clocks)
        # Three needed: the second road waits once and the third twice; with one finished,
        # the two the seat has left are a soonest and one behind it.
        games.need = np.array([3, 1])
        np.testing.assert_array_equal(fit.behind(games, clocks, own, 25),
                                      [[130.0, 10.0, 70.0, nan, 5.0],
                                       [80.0, 10.0, 20.0, nan, 5.0],
                                       [30.0, 10.0, 20.0, nan, 5.0]])

    def test_a_lent_tables_line_is_made_on_its_own_games_and_moves_only_its_road(self):
        """`fit.lines_of`, `fit.through` and `fit.lined`: a road enough of a table's games were
        won on gets a line from them, made as a clock is (the winner observed, every other
        seat censored); a road too few were won on gets none; and a clock is read through its
        road's line at the fitted speed, the other roads left as they are."""
        import types
        import corpus
        import fit
        self.assertEqual(corpus.ROADS, emit.ROADS)
        nan = float("nan")
        game, seat_won, turn, end, lent = [], [], [], [], []
        # Six games won by Science on turn 120; in each the winner's lent clock says half
        # the turns the road really took, and the other seat's says the game outlasts it.
        for index in range(6):
            for at in range(10, 120, 10):
                for won in (True, False):
                    game.append(index)
                    seat_won.append(won)
                    turn.append(at)
                    end.append(120)
                    left = 120 - at
                    lent.append([left / 2 if won else left + 40.0, 30.0, nan, nan, nan, nan])
        lent = np.array(lent)
        host = types.SimpleNamespace(
            sample={"game": np.array(game), "won": np.array(seat_won), "turn": np.array(turn),
                    "end": np.array(end), "alive": np.ones(len(game), bool)},
            victory=np.array([corpus_road("science")] * 6),
            stretch=lambda rows: np.full(len(rows), 2.0))
        weight = {"science_flight": 0.02, "culture": 0.05}
        every = np.ones(6, bool)
        lines = fit.lines_of(host, lent, every, weight)
        self.assertEqual(list(lines), ["science"])      # no game was won by Culture
        fewer = every.copy()
        fewer[:2] = False
        self.assertEqual(fit.lines_of(host, lent, fewer, weight), {})   # four games are too few
        bias, slope = lines["science"]
        moved = fit.lined(host, lent, lines)
        winners = host.sample["won"]
        left = (host.sample["end"] - host.sample["turn"]).astype(float)
        self.assertLess(np.abs(moved[winners, 0] - left[winners]).mean(),
                        0.2 * np.abs(lent[winners, 0] - left[winners]).mean())
        np.testing.assert_array_equal(moved[:, 1:], lent[:, 1:])
        # One clock by hand: at the fitted speed, which is half this game's.
        want = (math.exp(bias + slope * math.log(20.0 / 2.0 + 3.0)) - 3.0) * 2.0
        row = np.array([[20.0, 30.0, nan, nan, nan, nan]])
        one = types.SimpleNamespace(stretch=lambda rows: np.full(len(rows), 2.0))
        self.assertAlmostEqual(fit.lined(one, row, lines)[0, 0], want, places=9)
        self.assertAlmostEqual(float(fit.through(np.array([10.0]), (bias, slope))[0]) * 2.0, want, places=9)
        # A line that would read a clock as run out reads it as no turns, not fewer.
        self.assertEqual(float(fit.through(np.array([0.0]), (-5.0, 1.0))[0]), 0.0)
        # Only the rows asked for are read through the line.
        some = np.zeros(len(lent), bool)
        some[:4] = True
        part = fit.lined(host, lent, lines, some)
        np.testing.assert_array_equal(part[4:], lent[4:])
        self.assertFalse(np.array_equal(part[:4, 0], lent[:4, 0]))

    def test_a_game_of_unequal_teams_is_read_with_each_seats_own_allies(self):
        """The seats are dealt round the teams in turn, so three teams at four majors are a
        pair and two seats alone. The build reads each seat's own allies, and the loader
        holds the build to that seat by seat: it took every team to be as large, and refused
        the games of any table its teams do not divide."""
        import corpus

        def game(teams, allies):
            seats = [{"alive": True, "published": [["science", 40.0, "research"]], "fitted": [],
                      "readings": [["science_flight", [0.5, 4.0, 0.0, 3.0, 0.0, 0.0, 0.0, mine, 0.0]]]}
                     for mine in allies]
            return dict(self.played(250), majors=[0, 1, 2, 3], teams=teams,
                        reading_names={regime: ["frac", "seats", "pace", "level"] + corpus.SETUP
                                       for regime in emit.REGIMES},
                        samples=[{"turn": 5, "seats": seats}])

        games = corpus.Corpus()
        games.add_game(game(3, [1.0, 0.0, 0.0, 1.0]))
        at = corpus.SETUP.index("allies") - len(corpus.SETUP)
        self.assertEqual([row[at] for row in games.rows["science_flight"]["x"]], [1.0, 0.0, 0.0, 1.0])
        # Every seat with the allies of a team of four thirds: what the loader expected.
        with self.assertRaises(SystemExit):
            corpus.Corpus().add_game(game(3, [0.0, 0.0, 0.0, 0.0]))
        # Teams that divide the table are as large, as before; and no teams, no allies.
        corpus.Corpus().add_game(game(2, [1.0, 1.0, 1.0, 1.0]))
        corpus.Corpus().add_game(game(0, [0.0, 0.0, 0.0, 0.0]))
        with self.assertRaises(SystemExit):
            corpus.Corpus().add_game(game(2, [1.0, 0.0, 0.0, 1.0]))

    def test_the_end_of_a_game_that_asks_more_than_one_victory_is_a_seats_last_road(self):
        """`score.measure`: a seat wins on the last road it needs, so where two are needed the
        clock for the end of the game is each seat's second soonest until it has finished
        one road and its soonest after, the finished road apart; and a road finished short
        of winning is scored on its own, against the turn it was finished."""
        import corpus
        import score

        def probe(banked, **left):
            return {"alive": True, "published": [[road, turns, "research"] for road, turns in left.items()],
                    "fitted": [], "readings": [["science_flight", [0.5, 2.0, 0.0, 3.0, 0.0, 0.0, 1.0, 0.0, banked]]]}

        # The first seat finishes Culture on turn 30 and wins by Science on turn 60; the
        # second finishes Culture on turn 40. Every clock here is right.
        game = dict(self.played(250), required_victories=2, winner=0, banked_on={"0": {"culture": 30}, "1": {"culture": 40}},
                    victories=["science", "culture", "diplomatic"],
                    reading_names={regime: ["frac", "seats", "pace", "level"] + corpus.SETUP for regime in emit.REGIMES},
                    samples=[
                        {"turn": 5, "seats": [probe(0.0, science=55.0, culture=25.0, diplomatic=200.0),
                                              probe(0.0, science=100.0, culture=35.0, diplomatic=150.0)]},
                        {"turn": 35, "seats": [probe(1.0, science=25.0, diplomatic=200.0),
                                               probe(0.0, science=70.0, culture=5.0, diplomatic=150.0)]},
                        {"turn": 50, "seats": [probe(1.0, science=10.0, diplomatic=200.0),
                                               probe(1.0, science=60.0, diplomatic=100.0)]}])
        games = corpus.Corpus()
        games.add_game(game)
        games.freeze()
        self.assertEqual(list(games.need), [2])
        every = np.ones(len(games.sample["turn"]), bool)
        right = score.measure(games, games.published, every)
        self.assertEqual(right["phases"]["all"]["n"], 3)
        self.assertAlmostEqual(right["phases"]["all"]["mean"], 0.0)
        self.assertAlmostEqual(right["winner_mean"], 0.0)
        self.assertEqual(right["banked"]["n"], 3)
        self.assertAlmostEqual(right["banked"]["mean"], 0.0)
        # Read by each seat's soonest clock instead, the first reading would end the game
        # with the first seat's Culture, thirty turns early.
        early = games.published.copy()
        early[0, corpus.ROAD["science"]] = 25.0
        self.assertAlmostEqual(score.measure(games, early, every)["phases"]["all"]["mean"], 30.0 / 3)
        # A finished road's clock a turn out is a turn's miss on that road and none on the end.
        late = games.published.copy()
        late[0, corpus.ROAD["culture"]] = 31.0
        off = score.measure(games, late, every)
        self.assertAlmostEqual(off["banked"]["mean"], 6.0 / 3)
        self.assertAlmostEqual(off["phases"]["all"]["mean"], 0.0)

    def test_two_sets_of_clocks_are_compared_on_the_readings_both_speak_on(self):
        import corpus
        import score
        games = corpus.Corpus()
        games.add_game(self.played(250, shown=[["science", 50.0]]))
        games.freeze()
        science = corpus.ROAD["science"]
        # Seat 0 won at turn 60 and is read at turn 5: 55 turns left. The forecaster says
        # 40 and the build 50; seat 1 did not win and is no part of it.
        same = score.same_readings(games, games.published, games.shown)
        self.assertEqual(same["science"], {"n": 1, "both": 1, "before": 15.0, "after": 5.0})
        self.assertEqual(same["all"], same["science"])
        silent = games.published.copy()
        silent[:, science] = np.nan
        self.assertEqual(score.same_readings(games, silent, games.shown), {})

    def test_a_table_is_compared_with_the_one_before_on_the_same_boards(self):
        import corpus
        import score
        games = corpus.Corpus()
        prince, settler = self.played(250), dict(self.played(251), difficulty="settler", max_turns=250)
        games.add_game(prince)
        games.add_game(settler)
        games.freeze()
        # The table before: one model, which says 20 turns whatever it reads, published at
        # two majors, Online, Prince and nowhere else.
        flat = {"index": [0], "low": [0.0], "high": [1.0], "mean": [0.0], "scale": [1.0],
                "bias": math.log(23.0), "linear": [0.0], "hidden": [], "out": []}
        before = {"levels": corpus.LEVELS, "models": {"science_flight": flat},
                  "tables": {"published": [[2, 250, corpus.LEVELS.index("prince")]]}}
        clocks, at = score.by_record(games, before)
        science = corpus.ROAD["science"]
        self.assertEqual(list(at), [True, False])
        # Its own clock at its table, the forecaster's (40) at Settler.
        self.assertEqual([round(float(clock), 6) for clock in clocks[:, science]], [20.0, 20.0, 40.0, 40.0])
        # A game with a turn limit of its own was at no table's shape.
        own = corpus.Corpus()
        own.add_game(self.played(120))
        own.freeze()
        clocks, at = score.by_record(own, before)
        self.assertEqual(list(at), [False])
        self.assertEqual(list(clocks[:, science]), [40.0, 40.0])

    def test_the_games_a_weight_is_chosen_on_are_not_the_games_held_out(self):
        import corpus
        seeds = np.arange(20261222100000, 20261222104000)
        held, aside = corpus.held_out(seeds), corpus.set_aside(seeds)
        self.assertAlmostEqual(aside.mean(), 0.2, delta=0.03)
        # Independent of the hold-out: about a fifth of either side of it.
        self.assertAlmostEqual(aside[held].mean(), aside[~held].mean(), delta=0.05)
        self.assertTrue((corpus.set_aside(seeds[::-1])[::-1] == aside).all())

    def test_held_out_games_are_chosen_by_seed(self):
        import corpus
        seeds = np.arange(20261222100000, 20261222101000)
        held = corpus.held_out(seeds)
        self.assertTrue(0.25 < held.mean() < 0.35)
        self.assertTrue((corpus.held_out(seeds[::-1])[::-1] == held).all())


if __name__ == "__main__":
    unittest.main()
