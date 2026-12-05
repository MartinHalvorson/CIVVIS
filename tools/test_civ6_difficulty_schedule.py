"""Native-result and restart tests for the verification difficulty scheduler."""

import collections
import json
import random
import tempfile
import unittest
from pathlib import Path

from civ6_difficulty_schedule import DifficultyBlocks, block_weights


PREFIX = "civvis-t9-"
MIX = [("DIFFICULTY_PRINCE", 1), ("DIFFICULTY_KING", 1),
       ("DIFFICULTY_EMPEROR", 1), ("DIFFICULTY_IMMORTAL", 1), ("DIFFICULTY_DEITY", 4)]
SEAT = {"map": "Pangaea.lua", "size": "MAPSIZE_DUEL", "players": 2,
        "speed": "GAMESPEED_ONLINE", "ruleset": "RULESET_EXPANSION_2", "max_turns": 250,
        "victories": {"conquest": True, "score": True, "culture": False,
                      "diplomatic": False, "religious": False, "technology": False}}
BASELINE = "LEADER_SIMON_BOLIVAR"
ROTATION = ("LEADER_SHAKA", "LEADER_GENGHIS_KHAN", "LEADER_MONTEZUMA", "LEADER_TOMYRIS")


def tag(number):
    return f"{PREFIX}20261201T00{number:04d}Z"


def native(run, difficulty):
    return {"seat": {**SEAT, "victories": dict(SEAT["victories"]), "difficulty": difficulty,
                     "run": run, "kind": "seat", "ctx": "agent", "leader": BASELINE,
                     "map_seed": -1234, "game_seed": -1235, "modes": []},
            "outcome": {"kind": "victory", "ctx": "agent", "run": run,
                        "victory_type": "VICTORY_SCORE", "won": False, "turns_played": 250}}


class DifficultyBlocksTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.runs = Path(self.temp.name)
        self.rng = random.Random(631)

    def schedule(self, prefix=PREFIX, seat=SEAT, mix=MIX, deity_leaders=(), block_leaders=()):
        return DifficultyBlocks(self.runs, prefix, block_weights(mix), seat, rng=self.rng,
                                deity_leaders=deity_leaders, block_leaders=block_leaders)

    def summary(self, run, result):
        path = self.runs / run
        path.mkdir(exist_ok=True)
        (path / "summary.json").write_text(json.dumps(result))

    def continuation(self, root, segment):
        (self.runs / segment / "recovery-chain.json").write_text(json.dumps({
            "schema": 1, "source": "civ6_civvis_climb", "root": root, "current": segment,
            "segments": [root, segment],
            "reloads": [{"tag": segment, "from_turn": 100, "save": "AutoSave.Civ6Save"}],
        }))

    def test_every_eight_qualified_games_have_the_exact_weighted_mix(self):
        blocks = collections.defaultdict(list)
        for n in range(16):
            with self.schedule() as scheduler:
                pick = scheduler.reserve(tag(n))
                blocks[pick["block"]].append(pick["difficulty"])
                self.assertEqual(pick["slot"], (n % 8) + 1)
                self.assertEqual(pick["slots"], 8)
                self.assertTrue(scheduler.settle(tag(n), tag(n), native(tag(n), pick["difficulty"])))
        self.assertEqual(set(blocks), {1, 2})
        for levels in blocks.values():
            self.assertEqual(collections.Counter(levels), dict(MIX))
        self.assertNotEqual(blocks[1], blocks[2])

    def test_each_four_deity_slots_name_all_four_leaders_without_changing_other_slots(self):
        levels, leaders = [], []
        seat = {**SEAT, "leader": BASELINE}
        for n in range(16):
            with self.schedule(seat=seat, deity_leaders=ROTATION) as scheduler:
                pick = scheduler.reserve(tag(n))
                levels.append(pick["difficulty"])
                result = native(tag(n), pick["difficulty"])
                if pick["difficulty"] == "DIFFICULTY_DEITY":
                    leaders.append(pick["leader"])
                else:
                    self.assertNotIn("leader", pick)
                result["seat"]["leader"] = pick.get("leader", BASELINE)
                self.assertTrue(scheduler.settle(tag(n), tag(n), result))
        self.assertEqual(leaders, list(ROTATION * 2))
        self.assertEqual(collections.Counter(levels[:8]), dict(MIX))
        self.assertEqual(collections.Counter(levels[8:]), dict(MIX))

    def test_shared_roster_covers_each_difficulty_without_changing_the_mix(self):
        roster = (*ROTATION, BASELINE, "LEADER_AMBIORIX", "LEADER_ALEXANDER", "LEADER_SULEIMAN")
        levels = collections.defaultdict(list)
        blocks = collections.defaultdict(list)
        for n in range(8 * len(roster)):
            with self.schedule(seat={**SEAT, "leader": BASELINE}, block_leaders=roster) as scheduler:
                pick = scheduler.reserve(tag(n))
                level, leader = pick["difficulty"], pick["leader"]
                blocks[pick["block"]].append(level)
                levels[level].append(leader)
                outcome = native(tag(n), level)
                outcome["seat"]["leader"] = leader
                self.assertTrue(scheduler.settle(tag(n), tag(n), outcome))
        for played in blocks.values():
            self.assertEqual(collections.Counter(played), dict(MIX))
        for level, played in levels.items():
            repeats = dict(MIX)[level]
            self.assertEqual(collections.Counter(played), {leader: repeats for leader in roster})
            self.assertEqual(len(set(played[:len(roster)])), len(roster))
        self.assertEqual(len({played[0] for played in levels.values()}), len(levels))

    def test_an_existing_deity_roster_only_overrides_the_shared_roster_on_deity(self):
        seat = {**SEAT, "leader": BASELINE}
        shared = ("LEADER_AMBIORIX", "LEADER_ALEXANDER")
        for n in range(8):
            with self.schedule(seat=seat, deity_leaders=ROTATION, block_leaders=shared) as scheduler:
                pick = scheduler.reserve(tag(n))
                level, leader = pick["difficulty"], pick["leader"]
                self.assertIn(leader, ROTATION if level == "DIFFICULTY_DEITY" else shared)
                outcome = native(tag(n), level)
                outcome["seat"]["leader"] = leader
                self.assertTrue(scheduler.settle(tag(n), tag(n), outcome))

    def test_non_deity_retry_keeps_leader_and_cursor_through_roster_changes(self):
        seat = {**SEAT, "leader": BASELINE}
        mix = [("DIFFICULTY_KING", 1)]
        with self.schedule(seat=seat, mix=mix, block_leaders=ROTATION) as scheduled:
            first = scheduled.reserve(tag(0))
            path = scheduled.path
            outcome = native(tag(0), first["difficulty"])
            outcome["seat"]["leader"] = BASELINE
            self.summary(tag(0), outcome)
            self.assertFalse(scheduled.settle(tag(0), tag(0), outcome))
        with self.schedule(seat=seat, mix=mix, block_leaders=("LEADER_ALEXANDER", "LEADER_AMBIORIX")) as scheduled:
            self.assertEqual(path, scheduled.path)
            self.assertEqual(first, scheduled.reserve(tag(1)))
            outcome = native(tag(1), first["difficulty"])
            outcome["seat"]["leader"] = first["leader"]
            self.assertTrue(scheduled.settle(tag(1), tag(1), outcome))
            self.assertEqual(scheduled.reserve(tag(2))["leader"], "LEADER_AMBIORIX")

    def test_arming_leaders_recovers_the_legacy_pending_run_and_keeps_its_block(self):
        seat = {**SEAT, "leader": BASELINE}
        with self.schedule(seat=seat) as stock:
            pick = stock.reserve(tag(0))
            old_state = stock.path
        old_result = native(tag(0), pick["difficulty"])
        old_result["seat"]["leader"] = BASELINE
        self.summary(tag(0), old_result)
        with self.schedule(seat=seat, deity_leaders=ROTATION) as rotated:
            self.assertEqual(rotated.path, old_state)
            self.assertEqual(rotated.reserve(tag(1))["slot"], 2)
            self.assertEqual(rotated.state["last_verified"], tag(0))

    def test_deity_retry_pins_the_leader_even_after_the_policy_changes(self):
        seat = {**SEAT, "leader": BASELINE}
        mix = [("DIFFICULTY_DEITY", 1)]
        with self.schedule(seat=seat, mix=mix, deity_leaders=ROTATION) as rotated:
            initial = rotated.reserve(tag(1))
            self.assertEqual(initial["leader"], ROTATION[0])
            wrong = native(tag(1), initial["difficulty"])
            wrong["seat"]["leader"] = BASELINE
            self.summary(tag(1), wrong)
            self.assertFalse(rotated.settle(tag(1), tag(1), wrong))
        with self.schedule(seat=seat, mix=mix, deity_leaders=ROTATION[1:]) as rotated:
            retried = rotated.reserve(tag(2))
            self.assertEqual(initial, retried)
            result = native(tag(2), retried["difficulty"])
            result["seat"]["leader"] = ROTATION[0]
            self.assertTrue(rotated.settle(tag(2), tag(2), result))
            self.assertNotIn("pending_leader", rotated.state)
            self.assertEqual(rotated.reserve(tag(3))["leader"], ROTATION[2])

    def test_an_unfinished_or_bad_seat_retries_the_same_slot_after_restart(self):
        for i, problem in enumerate(("unfinished", "wrong-difficulty", "bad-map", "bad-speed",
                                     "three-players", "toggle", "integer-toggle", "bad-ctx",
                                     "disabled-victory", "rival-eliminated", "crossed-tag"), 1):
            with self.schedule() as scheduler:
                pick = scheduler.reserve(tag(i))
                if i == 1:
                    first = pick
                self.assertEqual(pick, first)
                result = native(tag(i), pick["difficulty"])
                if problem == "unfinished":
                    result.pop("outcome")
                elif problem == "wrong-difficulty":
                    result["seat"]["difficulty"] = "DIFFICULTY_SETTLER"
                elif problem == "bad-map":
                    result["seat"]["map"] = "Continents.lua"
                elif problem == "bad-speed":
                    result["seat"]["speed"] = "GAMESPEED_STANDARD"
                elif problem == "three-players":
                    result["seat"]["players"] = 3
                elif problem == "toggle":
                    result["seat"]["victories"]["religious"] = True
                elif problem == "integer-toggle":
                    result["seat"]["victories"]["conquest"] = 1
                elif problem == "bad-ctx":
                    result["outcome"]["ctx"] = "screen"
                elif problem == "disabled-victory":
                    result["outcome"]["victory_type"] = "VICTORY_RELIGIOUS"
                elif problem == "rival-eliminated":
                    result["outcome"].update(kind="defeat", ours=False, turn=19)
                elif problem == "crossed-tag":
                    result["outcome"]["run"] = tag(99)
                self.summary(tag(i), result)
                self.assertFalse(scheduler.settle(tag(i), tag(i), result), problem)
        with self.schedule() as scheduler:
            self.assertEqual(scheduler.reserve(tag(30)), first)

    def test_restart_reconciles_a_terminal_summary_once(self):
        with self.schedule() as scheduler:
            pick = scheduler.reserve(tag(1))
        result = native(tag(1), pick["difficulty"])
        self.summary(tag(1), result)
        with self.schedule() as scheduler:
            self.assertEqual(scheduler.reserve(tag(2))["slot"], 2)
            self.assertFalse(scheduler.settle(tag(1), tag(1), result))
        with self.schedule() as scheduler:
            self.assertEqual(scheduler.reserve(tag(3))["slot"], 2)

    def test_recovered_continuation_needs_explicit_ancestry(self):
        with self.schedule() as scheduler:
            first = scheduler.reserve(tag(1))
            orphan = tag(1) + "-cont1"
            result = native(orphan, first["difficulty"])
            self.summary(orphan, result)
            self.assertFalse(scheduler.settle(tag(1), orphan, result))
        with self.schedule() as scheduler:
            second = scheduler.reserve(tag(2))
            self.assertEqual(second, first)
            segment = tag(2) + "-cont1"
            result = native(segment, second["difficulty"])
            result["outcome"].update(kind="defeat", ours=True, turn=150)
            self.summary(segment, result)
            self.continuation(tag(2), segment)
            self.summary(tag(2), {"seat": native(tag(2), second["difficulty"])["seat"], "partial": True})
        with self.schedule() as scheduler:
            self.assertEqual(scheduler.reserve(tag(3))["slot"], 2)
            self.assertEqual(scheduler.state["last_verified"], segment)

    def test_t9_duel_reload_without_opening_retries_same_leader_after_restart(self):
        root, segment = tag(1), tag(1) + "-cont1"
        with self.schedule(block_leaders=ROTATION) as scheduler:
            pick = scheduler.reserve(root)
            result = native(segment, pick["difficulty"])
            result["seat"]["leader"] = pick["leader"]
            self.summary(segment, result)
            self.continuation(root, segment)
            self.assertFalse(scheduler.settle(root, segment, result))
            self.assertIsNone(scheduler.state["last_verified"])
        with self.schedule(block_leaders=ROTATION) as scheduler:
            self.assertEqual(scheduler.reserve(tag(2)), pick)
            self.assertEqual(scheduler.state["pending_leader"], pick["leader"])

    def test_t9_duel_reload_requires_matching_native_board(self):
        root, segment = tag(1), tag(1) + "-cont1"
        with self.schedule() as scheduler:
            pick = scheduler.reserve(root)
            result = native(segment, pick["difficulty"])
            opening = native(root, pick["difficulty"])["seat"]
            self.summary(segment, result)
            self.continuation(root, segment)
            for wrong in ({"players": 3}, {"players": 2.0}, {"run": segment}, {"ctx": "screen"},
                          {"map_seed": 75}, {"game_seed": None}, {"leader": ROTATION[0]},
                          {"modes": ["GAMEMODE_HEROES"]}, {"max_turns": 500}):
                with self.subTest(wrong=wrong):
                    self.summary(root, {"seat": {**opening, **wrong}, "partial": True})
                    self.assertFalse(scheduler.settle(root, segment, result))
                    self.assertEqual(scheduler.state["cursor"], 0)
            self.summary(root, {"seat": opening, "partial": True})
            for wrong in ({"modes": None}, {"game_seed": -20}, {"map_seed": -1234.0}):
                with self.subTest(wrong=wrong):
                    bad_result = {**result, "seat": {**result["seat"], **wrong}}
                    self.assertFalse(scheduler.settle(root, segment, bad_result))
            self.assertTrue(scheduler.settle(root, segment, result))
            self.assertFalse(scheduler.settle(root, segment, result))

    def test_non_t9_continuation_keeps_the_existing_credit_contract(self):
        prefix = "civvis-t10-"
        root = tag(1).replace(PREFIX, prefix)
        segment = root + "-cont1"
        with self.schedule(prefix=prefix) as scheduler:
            pick = scheduler.reserve(root)
            result = native(segment, pick["difficulty"])
            self.summary(segment, result)
            self.continuation(root, segment)
            self.assertTrue(scheduler.settle(root, segment, result))

    def test_profiles_are_isolated_and_a_second_climb_cannot_claim_the_same_host(self):
        with self.schedule() as owned:
            first = owned.reserve(tag(1))
            self.assertNotEqual(self.schedule(seat={**SEAT, "players": 6}).path, owned.path)
            self.assertNotEqual(self.schedule(prefix="civvis-t10-").path, owned.path)
            self.assertEqual(self.schedule(mix=list(reversed(MIX))).path, owned.path)
            self.assertTrue(owned.settle(tag(1), tag(1), native(tag(1), first["difficulty"])))
            with self.assertRaises(BlockingIOError):
                with self.schedule():
                    self.fail("a competing climb obtained the owner lock")
        with self.schedule() as scheduler:
            self.assertEqual(scheduler.reserve(tag(2))["slot"], 2)

    def test_a_corrupt_cursor_is_not_silently_reset(self):
        with self.schedule() as scheduler:
            scheduler.reserve(tag(1))
            scheduler.path.write_text('{"block": 1, "cursor": 99}')
        with self.assertRaisesRegex(ValueError, "invalid difficulty block cursor"):
            with self.schedule():
                self.fail("a corrupt cursor was accepted")

    def test_weight_parser_reduces_ratios_and_rejects_inexact_blocks(self):
        self.assertEqual(dict(block_weights([("a", 70), ("b", 30), ("c", 0)])),
                         {"a": 7, "b": 3})
        self.assertEqual(dict(block_weights([("a", 1), ("a", 1), ("b", 2)])), {"a": 1, "b": 1})
        for mix in ([('a', 0)], [('a', .5)], [('a', -3)], [('a', float('inf'))],
                    [('a', float('nan'))], [('a', 256), ('b', 1)]):
            with self.subTest(mix=mix), self.assertRaises(ValueError):
                block_weights(mix)


if __name__ == "__main__":
    unittest.main()
