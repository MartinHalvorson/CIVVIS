"""Check the generated Single Player contexts together, without a settings database."""
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import install, solo  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None


class EmbeddedController(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.files = solo.payload(embedded=True)

    def test_package_opts_in_once(self):
        ordinary = solo.payload()
        self.assertEqual(self.files.keys(), ordinary.keys())
        self.assertEqual(self.files[f"{solo.BODY}.lua"], ordinary[f"{solo.BODY}.lua"])
        marker = 'include("CivvisPlanner")'
        self.assertNotIn(marker, "".join(ordinary.values()))
        self.assertEqual("".join(self.files.values()).count(marker), 1)
        self.assertIn(marker, self.files[f"{install.SOLO_MARK}.lua"])
        for name, script in self.files.items():
            if name.endswith(".lua"):
                self.assertLessEqual(len(script.encode()), install.LUA_SIZE_KNOWN_GOOD, name)

    def test_build_ignores_local_deployment_overrides(self):
        with patch.dict("os.environ", {"CIVVIS_WITH": "test-only", "CIVVIS_WITHOUT": "test-only"}):
            self.assertEqual(solo.payload(embedded=True), self.files)

    @unittest.skipIf(LuaRuntime is None, "requires Lua 5.1 via lupa")
    def test_generated_mark_and_seats(self):
        lua = LuaRuntime()
        lua.globals().files = lua.table_from(self.files)
        lua.execute(r"""
            local X, loaded, opened = {}, 0, 0
            local quiet = function() end
            local event = {Add=quiet, Remove=quiet}
            local listeners = {}
            local invitation = setmetatable({
                Add=function(f) table.insert(listeners,f) end,
                Remove=function(f) quiet() end, -- simulate an old listener during reload
            }, {__call=function() for _,f in ipairs(listeners) do f() end end})
            local events = setmetatable({CivvisSoloPlannerReady=invitation}, {__index=function() return event end})
            local game = {
                IsAnyMultiplayer=function() return false end,
                GetValue=function() return "site" end,
            }
            local function seat(id)
                return {IsParticipant=function() return id <= 2 end,
                    GetCivilizationLevelTypeID=function() return 3 end}
            end
            local function context(name)
                local env = {
                    ExposedMembers=X, ContextPtr={SetUpdate=quiet, SetHide=quiet, SetShutdown=function(self,f) self.shutdown=f end},
                    Events=events, LuaEvents=events, GameEvents=events,
                    GameConfiguration=game, Game={}, UI={}, Automation={Log=quiet},
                    PlayerConfigurations={[1]=seat(1), [2]=seat(2), [3]=seat(3)},
                    CivilizationLevelTypes={CIVILIZATION_LEVEL_FULL_CIV=3},
                    print=quiet
                }
                env._G = env
                setmetatable(env, {__index=_G})
                function env.include(script)
                    if script == "CivvisPlanner" then
                        loaded = loaded + 1
                        env.CivvisPlanner = {version=1, new=function(id)
                            return {decide=function(_, input)
                                assert(id == 1 and input:match("workshop:foundry"))
                                return "4\t0\t1\nunit\t8\tMOVE_TO\t4\t7\n"
                            end}
                        end}
                        return
                    end
                    local code = files[script..".lua"]
                    if code then
                        if script == "CivvisSoloBody" then opened = opened + 1 end
                        setfenv(assert(loadstring(code, script)), env)()
                    end
                end
                env.include(name)
                return env
            end
            X.CivvisSoloPlanner = {wants=function() error("stale") end}
            local stale = context("CivvisSoloAgent1")
            stale.ContextPtr.shutdown()
            local a = context("CivvisSoloAgent1")
            local mark = context("CivvisSoloMark")
            assert(mark.CivvisEmbedded and mark.CivvisSoloLive())
            local b, c = context("CivvisSoloAgent2"), context("CivvisSoloAgent3")
            assert(loaded == 1 and opened == 0)
            X.CivvisRivalsAgent = function(id) return id == 1 and "foundry" or "holy" end
            assert(mark.CivvisEmbedded.start({1,2}))
            invitation()
            assert(opened == 2 and not c.CivvisSolo and not stale.CivvisSolo)
            local cfg = a.CivvisControlConfig
            assert(cfg.SoloEmbedded and cfg.SoloSeat and cfg.CivvisDecides and cfg.ReplanFrames > 0)
            assert(cfg.OrderQueue and cfg.HotseatSeat == 1 and not cfg.RequireHarness)
            assert(not cfg.OrdersDb and not cfg.HarnessRun and not cfg.MaxTurns)
            assert(cfg.VictoryLane == "production" and b.CivvisControlConfig.VictoryLane == "religious")
            X.CivvisSoloOpen = {seat=1,turn=4}
            a.CivvisSolo.channel.emit("state",{turn=4},"{}")
            mark.CivvisEmbedded.advance(X.CivvisSoloOpen,0.01)
            assert(a.CivvisOrdersReady(4) == 1 and not b.CivvisOrdersReady(4))
            local row = a.CivvisFetchOrders(4)[1]
            assert(row.kind == "unit" and row.verb == "MOVE_TO" and row.subject == 8)
        """)


if __name__ == "__main__":
    unittest.main()
