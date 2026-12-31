#!/usr/bin/env python3
"""Tests for `fix_gov` / `fix_anarchy` / `fix_governor` trial readback parsing and
stock and active ruleset checks for `tools/civ6_control/rivals/Governors.lua`.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_ai_fix_bench as bench  # noqa: E402
import civ6_env  # noqa: E402
import civ6_fidelity  # noqa: E402
from civ6_control import rivals  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None

GOVERNOR_TEST = HERE / "civ6_control/mod/workshop_governors_test.lua"


def _major(seat: int, fix: bool, **values) -> dict:
    row = {"player": seat, "team": seat, "civ": f"CIVILIZATION_{seat}", "score": 100, "cities": 5,
           "science": 50.0, **values}
    return {**row, "fix": "moonshot|moonshot|0|0"} if fix else row


def _game_rows(seats=(1, 2, 3), turns=60, winner=1, build="abc123abc123",
               edit=lambda turn, majors: majors) -> list[dict]:
    out = [{"kind": "autoplay", "started": True, "ai_fix_seats": ",".join(map(str, seats)),
            "ai_fix_build": build, "ai_fix_lineup": "mixed"}]
    for turn in range(1, turns + 1):
        majors = [_major(seat, seat in seats, score=150 if seat in seats else 100) for seat in range(6)]
        out.append({"kind": "turn", "self_play": True, "turn": turn, "majors": edit(turn, majors)})
    out.append({"kind": "victory", "team": winner, "victory_type": "VICTORY_TECHNOLOGY", "turn": turns})
    return out


class GovReadbackParser(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def _read(self, rows: list[dict], *, tag: str = "trial-1", lua_log: str | None = None) -> dict:
        folder = self.root / tag
        folder.mkdir()
        events = folder / "events.jsonl"
        events.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
        if lua_log is not None:
            (folder / "Lua.log").write_text(lua_log, encoding="utf-8")
        game = bench.read_game(events)
        assert game is not None
        return game

    def test_tier_0_to_4_progression_and_zero_anarchy_verification(self) -> None:
        ladder = [
            (1, "GOVERNMENT_CHIEFDOM"),
            (15, "GOVERNMENT_CLASSICAL_REPUBLIC"),
            (30, "GOVERNMENT_MERCHANT_REPUBLIC"),
            (45, "GOVERNMENT_COMMUNISM"),
            (55, "GOVERNMENT_SYNTHETIC_TECHNOCRACY"),
        ]
        gov_actions = {
            10: "10:appoint:GOVERNOR_THE_EDUCATOR",
            11: "11:assign:GOVERNOR_THE_EDUCATOR:1:65536",
            20: "20:promote:GOVERNOR_THE_EDUCATOR:GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER",
            25: "25:promote:GOVERNOR_THE_EDUCATOR:GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR",
        }

        def gov_at(turn: int, seat: int) -> str:
            if seat in (1, 2, 3):
                current = "GOVERNMENT_CHIEFDOM"
                for since, name in ladder:
                    if turn >= since:
                        current = name
                return current
            return "GOVERNMENT_OLIGARCHY" if turn >= 20 else "GOVERNMENT_CHIEFDOM"

        def edit(turn: int, majors: list[dict]) -> list[dict]:
            out = []
            for m in majors:
                seat = m["player"]
                if seat == 0:
                    out.append(m)
                    continue
                extra = {"fix_gov": gov_at(turn, seat), "fix_anarchy": False}
                if seat == 1:
                    last_act = None
                    for t, tok in sorted(gov_actions.items()):
                        if turn >= t:
                            last_act = tok
                    if last_act:
                        extra["fix_governor"] = last_act
                out.append({**m, **extra})
            return out

        lua_log = "\n".join([
            "[12.1] fix_gov seat=1 from=GOVERNMENT_CHIEFDOM to=GOVERNMENT_CLASSICAL_REPUBLIC target_tier=1",
            "[24.2] fix_gov seat=1 from=GOVERNMENT_CLASSICAL_REPUBLIC to=GOVERNMENT_MERCHANT_REPUBLIC target_tier=2",
            "[36.3] fix_gov seat=1 from=GOVERNMENT_MERCHANT_REPUBLIC to=GOVERNMENT_COMMUNISM target_tier=3",
            "[48.4] fix_gov seat=1 from=GOVERNMENT_COMMUNISM to=GOVERNMENT_SYNTHETIC_TECHNOCRACY target_tier=4",
            "[40.0] fix_anarchy seat=1 guard=1 blocked=GOVERNMENT_DEMOCRACY anarchy_turns=3",
            "[41.0] fix_anarchy_guard seat=2 blocked=GOVERNMENT_FASCISM",
            "[50.0] fix_governor seat=2 action=appoint governor=GOVERNOR_THE_RESOURCE_MANAGER",
        ])

        game = self._read(_game_rows(edit=edit), lua_log=lua_log)
        rb = game["gov_readback"]
        self.assertTrue(rb["has_telemetry"])

        s1 = rb["seats"][1]
        self.assertEqual(s1["side"], "mod")
        self.assertEqual(s1["gov_upgrades"], 4)
        self.assertEqual(s1["gov_swaps"], 4)
        self.assertEqual(s1["max_gov_tier"], 4)
        self.assertEqual(s1["target_tier"], 4)
        self.assertEqual(s1["tier_progression"], ["0->1", "1->2", "2->3", "3->4"])
        self.assertEqual(s1["anarchy_events"], 0)
        self.assertEqual(s1["anarchy_turns"], 0)
        self.assertTrue(s1["anarchy_zero"])
        self.assertEqual(s1["fix_gov_actions"], 4)
        self.assertEqual(s1["fix_anarchy_guards"], 1)
        # Property deduplication: 4 unique turn-stamped governor actions across 60 turns.
        self.assertEqual(s1["fix_governor"], {"total": 4, "appoint": 1, "promote": 2, "assign": 1})

        s2 = rb["seats"][2]
        self.assertEqual(s2["fix_anarchy_guards"], 1)
        self.assertEqual(s2["fix_governor"], {"total": 1, "appoint": 1, "promote": 0, "assign": 0})

        # Mod aggregate: 3 seats x 4 upgrades = 12, max tier 4, 0 anarchy verified.
        self.assertEqual(rb["mod"]["gov_upgrades"], 12)
        self.assertEqual(rb["mod"]["max_gov_tier"], 4)
        self.assertEqual(rb["mod"]["anarchy_events"], 0)
        self.assertTrue(rb["mod"]["anarchy_zero"])
        self.assertEqual(rb["mod"]["fix_gov_actions"], 4)
        self.assertEqual(rb["mod"]["fix_anarchy_guards"], 2)
        self.assertEqual(rb["mod"]["fix_governor"], {"total": 5, "appoint": 2, "promote": 2, "assign": 1})

        # Stock aggregate: 2 seats x 1 upgrade (0->1) = 2, max tier 1.
        self.assertEqual(rb["other"]["gov_upgrades"], 2)
        self.assertEqual(rb["other"]["max_gov_tier"], 1)
        self.assertTrue(rb["other"]["anarchy_zero"])

        # Report JSON and human-readable summary surface all structured metrics.
        rep = bench.report([game])
        block = rep["builds"]["abc123abc123 mixed"]
        self.assertEqual(block["gov_readback"]["games_with_telemetry"], 1)
        self.assertEqual(block["gov_readback"]["mod"]["gov_upgrades"], 12)
        self.assertEqual(block["gov_readback"]["mod"]["max_gov_tier"], 4)
        self.assertTrue(block["gov_readback"]["mod"]["anarchy_zero"])
        self.assertEqual(block["gov_readback"]["mod"]["fix_governor"]["total"], 5)
        # JSON round-trip check.
        self.assertEqual(json.loads(json.dumps(rep))["builds"]["abc123abc123 mixed"]["gov_readback"]["mod"]["max_gov_tier"], 4)

        summary = bench.show(rep)
        self.assertIn("gov/anarchy/governor readback (1 games):", summary)
        self.assertIn("upgrades=12", summary)
        self.assertIn("max_tier=T4", summary)
        self.assertIn("anarchy_events=0 (verified)", summary)
        self.assertIn("fix_gov_actions=4", summary)
        self.assertIn("fix_anarchy_guards=2", summary)
        self.assertIn("fix_governor=5 (appoint=2 promote=2 assign=1)", summary)

    def test_anarchy_episodes_and_no_gov_turns_are_detected(self) -> None:
        def edit(turn: int, majors: list[dict]) -> list[dict]:
            out = []
            for m in majors:
                if m["player"] == 4:
                    if turn in (20, 21, 22):
                        out.append({**m, "fix_gov": "-", "fix_anarchy": True})
                    elif turn == 40:
                        out.append({**m, "fix_gov": "-", "fix_anarchy": True})
                    else:
                        gov = "GOVERNMENT_MONARCHY" if turn >= 23 else "GOVERNMENT_OLIGARCHY"
                        out.append({**m, "fix_gov": gov, "fix_anarchy": False})
                elif m["player"] == 1:
                    out.append({**m, "fix_gov": "GOVERNMENT_CLASSICAL_REPUBLIC" if turn >= 15 else "GOVERNMENT_CHIEFDOM",
                                "fix_anarchy": False})
                else:
                    out.append(m)
            return out

        game = self._read(_game_rows(edit=edit), tag="anarchy-check")
        rb = game["gov_readback"]
        self.assertTrue(rb["mod"]["anarchy_zero"])
        self.assertEqual(rb["mod"]["anarchy_events"], 0)
        self.assertFalse(rb["other"]["anarchy_zero"])
        self.assertEqual(rb["other"]["anarchy_events"], 2)
        self.assertEqual(rb["other"]["anarchy_turns"], 4)
        self.assertEqual(rb["seats"][4]["gov_upgrades"], 1)
        self.assertEqual(rb["seats"][4]["tier_progression"], ["1->2"])
        summary = bench.show(bench.report([game]))
        self.assertIn("anarchy_events=2 (4t)", summary)

    def test_lua_log_only_and_malformed_lines(self) -> None:
        lua_log = "\n".join([
            "unrelated noise line",
            "fix_gov no seat here",
            "fix_gov seat=3 from=GOVERNMENT_CHIEFDOM to=GOVERNMENT_OLIGARCHY 0->1 target_tier=1",
            "fix_gov seat=3 from=GOVERNMENT_OLIGARCHY to=GOVERNMENT_MONARCHY 1->2 target_tier=2",
            "fix_gov seat=3 from=GOVERNMENT_MONARCHY to=GOVERNMENT_FASCISM 2->3 target_tier=3",
            "fix_gov seat=3 from=GOVERNMENT_FASCISM to=GOVERNMENT_CORPORATE_LIBERTARIANISM 3->4 target_tier=4",
            "fix_anarchy seat=3 anarchy=false turns=0",
            "fix_anarchy seat=3 guard=true blocked=GOVERNMENT_DEMOCRACY",
            "fix_governor seat=3 action=appoint governor=GOVERNOR_THE_DEFENDER",
            "fix_governor seat=3 action=promote governor=GOVERNOR_THE_DEFENDER promotion=GOVERNOR_PROMOTION_GARRISON_COMMANDER",
            "fix_governor seat=3 action=assign governor=GOVERNOR_THE_DEFENDER city=65536",
            "fix_anarchy seat=5 anarchy=true turns=3",
        ])
        game = self._read(_game_rows(), tag="lua-only", lua_log=lua_log)
        rb = game["gov_readback"]
        self.assertTrue(rb["has_telemetry"])
        s3 = rb["seats"][3]
        self.assertEqual(s3["gov_upgrades"], 4)
        self.assertEqual(s3["max_gov_tier"], 4)
        self.assertEqual(s3["target_tier"], 4)
        self.assertEqual(s3["tier_progression"], ["0->1", "1->2", "2->3", "3->4"])
        self.assertTrue(s3["anarchy_zero"])
        self.assertEqual(s3["fix_gov_actions"], 4)
        self.assertEqual(s3["fix_anarchy_guards"], 1)
        self.assertEqual(s3["fix_governor"], {"total": 3, "appoint": 1, "promote": 1, "assign": 1})
        self.assertEqual(rb["seats"][5]["anarchy_events"], 1)
        self.assertEqual(rb["seats"][5]["anarchy_turns"], 3)
        self.assertFalse(rb["seats"][5]["anarchy_zero"])

    def test_missing_and_legacy_logs_degrade_cleanly(self) -> None:
        game = self._read(_game_rows(), tag="legacy-1")
        rb = game["gov_readback"]
        self.assertFalse(rb["has_telemetry"])
        self.assertEqual(rb["seats"], {})
        self.assertIsNone(rb["mod"]["max_gov_tier"])
        self.assertIsNone(rb["mod"]["anarchy_zero"])
        self.assertEqual(rb["mod"]["gov_upgrades"], 0)
        self.assertEqual(rb["total"]["fix_governor"], {"total": 0, "appoint": 0, "promote": 0, "assign": 0})
        rep = bench.report([game])
        self.assertEqual(rep["builds"]["abc123abc123 mixed"]["gov_readback"]["games_with_telemetry"], 0)
        self.assertNotIn("gov/anarchy/governor readback", bench.show(rep))
        # Direct call with nonexistent Lua.log path does not fail.
        self.assertEqual(bench.parse_gov_lua_log(self.root / "does-not-exist.log"), {})


class GovernorsSqliteAndLuaVerification(unittest.TestCase):
    def test_stock_plans_follow_the_gathering_storm_promotion_tree(self) -> None:
        source = (rivals.SOURCE / "Governors.lua").read_text(encoding="utf-8")
        # Zero-cheat static check on executable code (comments may document why it is avoided).
        code_only = re.sub(r"--[^\n]*", "", source)
        self.assertNotIn("ChangeGovernorPoints", code_only)

        gov_ids = set(re.findall(r'"(GOVERNOR_(?!PROMOTION_)[A-Z0-9_]+)"', source))
        promo_ids = set(re.findall(r'"(GOVERNOR_PROMOTION_[A-Z0-9_]+)"', source))
        self.assertTrue(gov_ids, "expected GOVERNOR_* identifiers in Governors.lua")
        self.assertTrue(promo_ids, "expected GOVERNOR_PROMOTION_* identifiers in Governors.lua")

        # The last played game can have a different tree. BBG, for instance,
        # removes Laying On of Hands and gives Connoisseur to the Cardinal.
        try:
            assets = civ6_env.assets_dir()
        except SystemExit:
            self.skipTest("Civilization VI is not installed")
        xml = assets / "DLC/Expansion2/Data/Expansion1_Governors.xml"
        if not xml.is_file():
            self.skipTest("Gathering Storm is not installed")
        tree = ET.parse(xml)
        known_govs = {row.attrib["GovernorType"] for row in tree.findall("Governors/Row")}
        promotions = tree.findall("GovernorPromotions/Row")
        known_promos = {row.attrib["GovernorPromotionType"] for row in promotions}
        base_promos = {row.attrib["GovernorPromotionType"] for row in promotions
                       if row.get("BaseAbility") in ("true", "1")}
        promo_sets: dict[str, set[str]] = {}
        for row in tree.findall("GovernorPromotionSets/Row"):
            promo_sets.setdefault(row.attrib["GovernorType"], set()).add(row.attrib["GovernorPromotion"])
        prereqs: dict[str, set[str]] = {}
        for row in tree.findall("GovernorPromotionPrereqs/Row"):
            prereqs.setdefault(row.attrib["GovernorPromotionType"], set()).add(row.attrib["PrereqGovernorPromotion"])
        self.assertTrue(prereqs)

        self.assertEqual(gov_ids - known_govs, set(), f"unknown GovernorType(s): {gov_ids - known_govs}")
        self.assertEqual(promo_ids - known_promos, set(), f"unknown GovernorPromotionType(s): {promo_ids - known_promos}")

        # Verify every lane plan in Governors.lua has valid (gov, promo) set membership
        # and every promotion's prereq is reachable in-order from the governor's base ability!
        plans_match = re.search(r"local governorPlans = \{(.*?)\n\}\n", source, re.S)
        self.assertIsNotNone(plans_match)
        lanes = re.findall(r"^\s{4}(\w+)\s*=\s*\{(.*?)^\s{4}\},", plans_match.group(1), re.M | re.S)
        self.assertEqual({name for name, _ in lanes}, {"moonshot", "tourist", "siege", "holy", "swing", "score"})
        for lane_name, body in lanes:
            appointed: dict[str, set[str]] = {}
            steps = re.findall(r'\{gov\s*=\s*"([^"]+)"(?:,\s*promo\s*=\s*"([^"]+)")?\}', body)
            self.assertTrue(steps, f"empty plan for {lane_name}")
            for gov, promo in steps:
                self.assertIn(gov, known_govs, lane_name)
                if not promo:
                    appointed[gov] = {p for p in promo_sets[gov] if p in base_promos}
                else:
                    self.assertIn(gov, appointed, f"{lane_name}: promotes {gov} before appointing")
                    self.assertIn(promo, promo_sets[gov], f"{lane_name}: {promo} does not belong to {gov}")
                    needed = prereqs.get(promo, set())
                    if needed:
                        self.assertTrue(
                            needed & appointed[gov],
                            f"{lane_name}: {gov} -> {promo} prereq {needed} not yet unlocked in {appointed[gov]}",
                        )
                    appointed[gov].add(promo)

    @unittest.skipUnless(LuaRuntime, "needs Lua 5.1 through lupa")
    def test_active_governor_tree_allows_legal_choices(self) -> None:
        cache = civ6_fidelity.find_cache_database()
        if cache is None:
            self.skipTest("no gameplay cache")
        with sqlite3.connect(cache.resolve().as_uri() + "?mode=ro", uri=True) as db:
            db.row_factory = sqlite3.Row
            if (not db.execute("SELECT 1 FROM sqlite_master WHERE name='Governors'").fetchone()
                    or not db.execute("SELECT 1 FROM Governors LIMIT 1").fetchone()):
                self.skipTest("the last game had no governors")
            # Supply the same rows the Lua code queries. The fixture assigns
            # indices separately from hashes, as the host does.
            def indexed(table: str, key: str) -> list[dict]:
                rows = db.execute(f"SELECT g.*, t.Hash FROM {table} g "
                                  f"JOIN Types t ON t.Type=g.{key} ORDER BY g.rowid")
                return [dict(row, Index=i) for i, row in enumerate(rows)]

            rules = {
                "governors": indexed("Governors", "GovernorType"),
                "promotions": indexed("GovernorPromotions", "GovernorPromotionType"),
                "sets": [dict(row) for row in db.execute("SELECT * FROM GovernorPromotionSets")],
                "prereqs": [dict(row) for row in db.execute("SELECT * FROM GovernorPromotionPrereqs")],
            }
        for rows in rules.values():
            self.assertTrue(rows)
        rt = LuaRuntime()
        rt.globals().built = rivals.files()
        rt.globals().arg = rt.table_from({0: GOVERNOR_TEST.as_posix()})
        check = rt.execute(GOVERNOR_TEST.read_text(encoding="utf-8"))
        self.assertEqual(check(rt.table_from(rules, recursive=True)), 6)

    def test_workshop_governors_lua_suite_passes(self) -> None:
        lua_test = GOVERNOR_TEST
        self.assertTrue(lua_test.is_file())
        lua51 = shutil.which("lua5.1") or (str(Path.home() / ".local/bin/lua5.1") if (Path.home() / ".local/bin/lua5.1").is_file() else None)
        if lua51:
            proc = subprocess.run([lua51, str(lua_test)], cwd=HERE.parent, capture_output=True, text=True)
            self.assertEqual(proc.returncode, 0, f"lua5.1 failed:\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}")
            self.assertIn("ok: legal zero-cheat Governor steering", proc.stdout)
        elif LuaRuntime is not None:
            rt = LuaRuntime()
            rt.globals().built = rivals.files()
            rt.execute(lua_test.read_text(encoding="utf-8"))
        else:
            self.skipTest("neither lua5.1 nor lupa is installed")


if __name__ == "__main__":
    unittest.main()
