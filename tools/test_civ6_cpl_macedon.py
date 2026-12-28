"""Check the BBG conquest reward against the resolved database and the installed script."""

import json
import os
from pathlib import Path
import re
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as bbg  # noqa: E402
from civ6_control import cpl  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


class HellenisticFusion(unittest.TestCase):
    def test_the_overlay_describes_the_window_without_spawning_a_resource(self):
        civs = json.loads((bbg.OUT / "civs.json").read_text())
        self.assertIn("20% more Production for ten turns", civs["Macedon"]["note"])
        for folder in [bbg.OUT, bbg.OUT.parent / "cpl-practice"]:
            resources = folder / "resources.json"
            if resources.exists():
                self.assertNotIn("bbg_dummy_resource_macedon", resources.read_text().lower())

    @unittest.skipUnless(DATABASE, "requires a private Premier database")
    def test_the_resolved_modifier_targets_every_city_of_macedon(self):
        path = Path(DATABASE)
        tables = bbg.fidelity.load_cache_database(path).tables
        self.assertTrue(bbg.macedon_matches(tables, path))
        # An orphaned modifier no longer grants anything.
        trait = "TRAIT_CIVILIZATION_HELLENISTIC_FUSION"
        del tables["TraitModifiers"][trait, trait + "_PRODUCTION_MODIFIER"]
        self.assertFalse(bbg.macedon_matches(tables, path))

    @unittest.skipUnless(DATABASE, "requires the pinned BBG installation")
    def test_installed_event_handlers_refresh_expire_and_resume_the_bonus(self):
        from lupa.lua51 import LuaRuntime

        root = cpl.cache() / "BetterBalancedGame"
        next(release for release in cpl.RELEASES if release.repository == root.name).verify(root)
        text = (root / "scripts/bbg_script.lua").read_text(encoding="utf-8-sig")
        for event in ("LoadGameViewStateDone.Add(InitializeMacedonTraitTurnTracker)",
                      "CityConquered.Add(OnMacedonConqueredCity)",
                      "OnGameTurnStarted.Add(MacedonUpdateRemainingTurns)"):
            self.assertIn(event, re.sub(r"--[^\n]*", "", text))
        start = text.index("local MacedonTraitTurnTracker")
        stop = text.index("function Initialize()", start)
        # Run only the installed event handlers. Civ VI accepts type
        # annotations which stock Lua 5.1 does not.
        snippet = text[start:stop].replace("turn:number", "turn")
        lua = LuaRuntime(register_eval=False, register_builtins=False)
        lua.execute("""
            now = 0
            Game = {GetCurrentGameTurn=function() return now end}
            GameInfo = {Resources={BBG_DUMMY_RESOURCE_MACEDON={Index=27}}}
            PlayerManager = {GetAliveMajorIDs=function() return {0,1} end}
            PlayerConfigurations = {
                [0]={GetCivilizationTypeName=function() return 'CIVILIZATION_MACEDON' end},
                [1]={GetCivilizationTypeName=function() return 'CIVILIZATION_ROME' end}
            }
            Players = {}
            for id=0,1 do
                Players[id] = {
                    balance=0,
                    GetProperty=function(self, key) return self[key] end,
                    SetProperty=function(self, key, val) self[key]=val end,
                    GetResources=function(self) return self end,
                    GetResourceAmount=function(self, res) assert(res==27) return self.balance end,
                    ChangeResourceAmount=function(self, res, delta)
                        assert(res==27)
                        self.balance=self.balance+delta
                    end
                }
            end
        """)
        lua.execute(snippet)
        host = lua.globals()
        host.InitializeMacedonTraitTurnTracker()
        for turn in (30, 37):
            host.now = turn
            host.OnMacedonConqueredCity(1, 0, 13, 4, 4)
            host.OnMacedonConqueredCity(0, 1, 14, 5, 5)
            self.assertEqual(host.Players[1].balance, 0)
            self.assertGreater(host.Players[0].balance, 0)
            self.assertEqual(host.Players[0].TraitExpirationTurn, turn + 9)
        lua.execute(snippet)
        host.InitializeMacedonTraitTurnTracker()
        host.MacedonUpdateRemainingTurns(46)
        self.assertGreater(host.Players[0].balance, 0)
        host.MacedonUpdateRemainingTurns(47)
        self.assertEqual(host.Players[0].balance, 0)
