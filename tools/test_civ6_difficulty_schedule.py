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


def tag(number):
    return f"{PREFIX}20261201T00{number:04d}Z"


def native(run, difficulty):
    return {"seat": {**SEAT, "victories": dict(SEAT["victories"]), "difficulty": difficulty,
                     "run": run, "kind": "seat", "ctx": "agent"},
            "outcome": {"kind": "victory", "ctx": "agent", "run": run,
                        "victory_type": "VICTORY_SCORE", "won": False, "turns_played": 250}}


class DifficultyBlocksTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.runs = Path(self.temp.name)
        self.rng = random.Random(631)

    def schedule(self, prefix=PREFIX, seat=SEAT, mix=MIX):
        return DifficultyBlocks(self.runs, prefix, block_weights(mix), seat, rng=self.rng)

    def summary(self, run, result):
        path = self.runs / run
        path.mkdir(exist_ok=True)
        (path / "summary.json").write_text(json.dumps(result))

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
            (self.runs / segment / "recovery-chain.json").write_text(json.dumps({
                "schema": 1, "source": "civ6_civvis_climb", "root": tag(2), "current": segment,
                "segments": [tag(2), segment],
                "reloads": [{"tag": segment, "from_turn": 100, "save": "AutoSave.Civ6Save"}],
            }))
        with self.schedule() as scheduler:
            self.assertEqual(scheduler.reserve(tag(3))["slot"], 2)
            self.assertEqual(scheduler.state["last_verified"], segment)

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
