"""Check the generated Single Player contexts together, without a settings database."""
import contextlib
import io
from pathlib import Path
import tempfile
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

    def test_dispatch_defaults_match_named_companion_seats(self):
        # A named worker only receives the deployment genome. The host-side
        # switches still come from the companion's live settings. Compare
        # the effective dispatch keys independently of the worker input.
        import civ6_solo as app
        import genes

        deployed = genes.deployment_genome()
        live = app.hotseat.force_tags(app.hotseat.LIVE_FORCE_FILE.read_text(encoding="utf-8"))

        def forced(_binary, tags, _directory):
            add = [key for key in tags if key not in deployed]
            return {"with": add, "forced": add, "dropped": [], "note": ""}

        def shipped(_binary, requested, _run):
            return sorted(deployed.intersection(requested)), []

        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(io.StringIO()), \
             patch.object(app.hotseat, "live_treatments", return_value=(live, "test")), \
             patch.object(app.hotseat, "armed_treatments", side_effect=forced), \
             patch.object(app.hotseat, "lane_genome", return_value={}), \
             patch.object(app.play.lane_force, "shipped", side_effect=shipped), \
             patch.object(app, "supports_roster", return_value=True):
            root = Path(folder)
            (root / "runtime").mkdir()
            (root / "decider").touch()
            settings, _, _ = app.seat_settings(
                app.parser().parse_args(["--person"]), "embedded", root / "db",
                root / "decider", root / "runtime", lambda _: None)
            desktop = solo.seat_sets(app.persons_own(settings), {})
        base = solo._embedded_settings()
        transport = {"OrdersDb", "RequireHarness", "SoloDiag", "SoloEmbedded", "SoloLoadCheck"}
        for seat in solo.SEATS:
            embedded = install.solo_seat_config(base, seat, {})
            for key in (desktop[seat].keys() | embedded.keys()) - transport:
                self.assertEqual(embedded.get(key), desktop[seat].get(key), key)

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


    @unittest.skipIf(LuaRuntime is None, "requires Lua 5.1 via lupa")
    def test_confirmed_app_assignments_on_verified_packages(self):
        # Supply the settings and a fresh heartbeat directly. Load the
        # generated UI contexts just as in a supported Single Player game.
        lua = LuaRuntime()
        with patch.object(solo.workshop, "loader", return_value=""):
            lua.globals().ordinary = lua.table_from(solo.payload())
            lua.globals().verified = lua.table_from(solo.payload(embedded=True))
        lua.execute(r"""
            local function check(files, mode, name, expected, options)
                options = options or {}
                local X, activated, bodies = {}, nil, 0
                local function quiet() end
                local events = setmetatable({
                    PlayerTurnActivated={Add=function(f) activated=f end}
                }, {__index=function() return {Add=quiet} end})
                local function context(script)
                    local config = {
                        RequireHarness=true, HarnessRun="live", OrdersDb="test", RunTag="live-p1",
                        SoloSeat=true, Hotseat=true, HotseatSeat=1, SoloRoster=true,
                        SoloNamed=not options.old, VictoryLane=options.lane or "civvis"
                    }
                    local env = {
                        ExposedMembers=X, ContextPtr={SetUpdate=quiet, SetHide=quiet},
                        CivvisControlConfig=config, Events=events, LuaEvents=events, UI={}, Game={},
                        CivvisStatic={attach=function() return true end},
                        DB={Query=function() return {{age=1}} end},
                        GameConfiguration={
                            IsAnyMultiplayer=function() return false end,
                            GetValue=function() return mode end
                        },
                        PlayerConfigurations={[1]={IsParticipant=function() return true end,
                            GetCivilizationLevelTypeID=function() return 3 end}},
                        CivilizationLevelTypes={CIVILIZATION_LEVEL_FULL_CIV=3},
                        include=function(body)
                            assert(body=="CivvisSoloBody",body)
                            bodies=bodies+1
                        end
                    }
                    setmetatable(env, {__index=_G})
                    setfenv(assert(loadstring(files[script..".lua"],script)), env)()
                    return env
                end
                local a = context("CivvisSoloAgent1")
                local m = context("CivvisSoloMark")
                assert(not m.CivvisEmbedded and not X.CivvisSoloPlanner and bodies==1)
                X.CivvisSoloOpen = {seat=1,turn=5,person=0}
                X.CivvisRivalsAgent = function(id) assert(id==1) return name end
                X.CivvisSoloPlans = options.saved
                activated(1)
                assert(a.CivvisControlConfig.VictoryLane == expected, mode.."/"..name)
            end
            for name, goal in pairs({
                jack="civvis",forward="civvis",foundry="production",moonshot="science",
                tourist="culture",siege="domination",holy="religious",swing="diplomatic"
            }) do
                check(verified,name,name,goal)
                check(verified,"site",name,goal)
                check(ordinary,name,name,"civvis")
            end
            for _, mode in ipairs({"mixed","split","strong"}) do
                check(verified,mode,"holy","civvis") -- no app confirmation
                check(verified,mode,"holy","science",{saved={[1]="moonshot"}})
                check(verified,mode,"holy","civvis",{saved={[2]="moonshot"}})
                check(verified,mode,"holy","civvis",{saved={[1]="moonshot"},old=true})
            end
            check(verified,"holy","jack","civvis") -- excluded founder
            check(verified,"holy","holy","science",{lane="science"}) -- manual override
        """)

if __name__ == "__main__":
    unittest.main()
