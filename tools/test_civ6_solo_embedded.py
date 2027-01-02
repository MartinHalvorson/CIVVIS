"""Check the generated Single Player contexts together, without a settings database."""
import contextlib
import io
from pathlib import Path
import tempfile
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import install, rivals, solo  # noqa: E402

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
        shared = "CivvisSoloAdapter.lua"
        self.assertEqual(self.files.keys(), ordinary.keys() | {shared})
        self.assertNotIn(shared, ordinary)
        self.assertEqual(self.files[shared], solo._source(f"{install.SOLO_SEAT}.lua"))
        self.assertEqual(self.files[f"{solo.BODY}.lua"], ordinary[f"{solo.BODY}.lua"])
        marker = 'include("CivvisPlanner")'
        self.assertNotIn(marker, "".join(ordinary.values()))
        self.assertEqual("".join(self.files.values()).count(marker), 1)
        self.assertIn(marker, self.files[f"{install.SOLO_MARK}.lua"])
        for name, script in self.files.items():
            if name.endswith(".lua"):
                self.assertLessEqual(len(script.encode()), install.LUA_SIZE_KNOWN_GOOD, name)

    def test_only_the_embedded_package_imports_the_shared_seat_adapter(self):
        from xml.etree import ElementTree as ET
        name = "CivvisSoloAdapter.lua"
        for embedded in (False, True):
            payload = rivals.files({"CivvisPlanner.lua": "-- test"} if embedded else None)
            manifest = ET.fromstring(payload[rivals.MANIFEST])
            for path in ("Files/File", "InGameActions/ImportFiles/File"):
                self.assertEqual(sum(f.text == name for f in manifest.findall(path)), int(embedded))
            self.assertEqual(name in payload, embedded)
        for seat in solo.SEATS:
            script = self.files[f"{install.SOLO_AGENT.format(seat=seat)}.lua"]
            load = 'include("CivvisSoloAdapter")'
            self.assertEqual(script.count(load), 1)
            self.assertLess(script.index(f"if not CivvisSoloSeated({seat})"), script.index(load))
            self.assertLess(script.index(load), script.index(f"planner.connect({seat},"))
            self.assertNotIn(self.files[name], script)

    def test_dispatch_defaults_match_named_companion_seats(self):
        # A named worker only receives the deployment genome. The host-side
        # switches still come from the companion's live settings. Compare
        # the effective dispatch keys independently of the worker input.
        import civ6_solo as app
        import genes

        deployed = genes.deployment_genome()
        live = app.hotseat.force_tags(app.hotseat.LIVE_FORCE_FILE.read_text(encoding="utf-8"))
        shared = set(live) | set(app.hotseat.hotseat_treatments()) | deployed
        lanes = {name: [tag for tag in app.play.lane_force.read(name) if tag not in shared]
                 for name in app.play.lane_force.lane_files()}
        # Replaying the Rust worker cannot see Lua-only effects of a new lane tag.
        keys = {(lane, tag) for lane, tags in lanes.items() for tag in tags if tag in app.play.MOD_KEY_GENES}
        handled = {("science", "science-seat-races-the-congress"),
                   ("culture", "culture-and-religion-race-the-congress"),
                   ("religious", "culture-and-religion-race-the-congress")}
        self.assertFalse(keys - handled, f"unhandled Single Player lane switches: {keys - handled}")

        def forced(_binary, tags, _directory):
            add = [key for key in tags if key not in deployed]
            return {"with": add, "forced": add, "dropped": [], "note": ""}

        def shipped(_binary, requested, _run):
            return sorted(deployed.intersection(requested)), []

        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(io.StringIO()), \
             patch.object(app.hotseat, "live_treatments", return_value=(live, "test")), \
             patch.object(app.hotseat, "armed_treatments", side_effect=forced), \
             patch.object(app.hotseat, "lane_genome", return_value=lanes), \
             patch.object(app.play.lane_force, "shipped", side_effect=shipped), \
             patch.object(app, "supports_roster", return_value=True):
            root = Path(folder)
            (root / "runtime").mkdir()
            (root / "decider").touch()
            settings, armed, _ = app.seat_settings(
                app.parser().parse_args(["--person"]), "embedded", root / "db",
                root / "decider", root / "runtime", lambda _: None)
            self.assertEqual(set(armed), (set(live) | set(app.hotseat.hotseat_treatments())) - deployed)
            desktop = solo.seat_sets(app.persons_own(settings), {})
        base = solo._embedded_settings()
        self.assertTrue(base["WcJoinCompetitions"])
        self.assertTrue(desktop[1]["WcJoinCompetitions"])
        self.assertEqual(base["SoloCongressLanes"], {lane: True for lane, _ in keys})
        self.assertEqual(desktop[1]["SoloCongressLanes"], base["SoloCongressLanes"])
        solo.workshop.rows_for(desktop[1], 1)  # the app's settings transport only accepts flat tables
        transport = {"OrdersDb", "RequireHarness", "SoloDiag", "SoloEmbedded", "SoloLoadCheck"}
        for seat in solo.SEATS:
            embedded = install.solo_seat_config(base, seat, {})
            for key in (desktop[seat].keys() | embedded.keys()) - transport:
                self.assertEqual(embedded.get(key), desktop[seat].get(key), key)

    def test_build_ignores_local_deployment_overrides(self):
        with patch.dict("os.environ", {"CIVVIS_WITH": "test-only", "CIVVIS_WITHOUT": "test-only",
                                      "CIVVIS_LANE_FORCE": "0"}):
            self.assertEqual(solo.payload(embedded=True), self.files)

    def test_partial_source_copy_cannot_drop_tactics_from_the_mod(self):
        import civ6_solo as app
        import genes

        with tempfile.TemporaryDirectory() as folder:
            for owner, key in [(genes, "LEDGER_JSON"), (app.hotseat, "HOTSEAT_FORCE_FILE"),
                               (app.play, "TREE_MOD_ARMS_FILE"), (app.hotseat, "LIVE_FORCE_FILE")]:
                missing = Path(folder) / getattr(owner, key).name
                with self.subTest(file=missing.name), patch.object(owner, key, missing):
                    with self.assertRaisesRegex(ValueError, missing.name):
                        solo._embedded_settings()
            with patch.object(genes, "LEDGER_JSON", Path(folder) / "gene_ledger.json"):
                self.assertTrue(solo.payload())

    def test_package_compares_the_ledger_to_the_engine_in_both_directions(self):
        import genes

        deployed = genes.deployment_genome()
        for changed in [deployed - {min(deployed)}, deployed | {"extra-test-switch"}]:
            with patch.object(genes, "deployment_genome", return_value=changed):
                with self.assertRaisesRegex(ValueError, next(iter(deployed ^ changed))):
                    solo._embedded_settings()

    @unittest.skipIf(LuaRuntime is None, "requires Lua 5.1 via lupa")
    def test_generated_mark_and_seats(self):
        for enabled in (False, True):
            for quick in (False, True):
                with self.subTest(live_rules=enabled, quick_turns=quick):
                    self.check_generated_seats(enabled, quick)

    def check_generated_seats(self, enabled, quick):
        lua = LuaRuntime()
        lua.globals().extra = enabled
        lua.globals().quick = quick
        lua.globals().files = lua.table_from(self.files)
        base = solo._embedded_settings()
        lua.globals().replans = base["ReplanFrames"]
        lua.globals().science = base["ScienceCongressRacer"]
        lua.globals().other = base["LaneCongressRacer"]
        lua.globals().race = enabled and base["SoloCongressLanes"].get("religious", False)
        lua.execute(r"""
            local X, loaded, opened, rules = {}, 0, 0, "RULESET_EXPANSION_2"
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
                GetValue=function(key)
                    if key == "CIVVIS_LIVE_RULES" then return extra end
                    if key == "RULESET" then return rules end
                    if key == "CIVVIS_QUICK_TURNS" then return quick end
                    return "site"
                end,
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
                        env.CivvisPlanner = {version=1, new=function(id, checkpoint)
                            return {decide=function(_, input)
                                -- Two seats put this turn above the 75,000 checkpoint threshold.
                                for i=1,38000 do checkpoint() end
                                local plan = extra and "production" or "workshop:foundry"
                                assert(id == 1 and input:find('"plan":"' .. plan .. '"', 1, true))
                                return "4\t0\t3\nunit\t8\tMOVE_TO\t0\t7\nunit\t9\tMOVE_TO\t4\t0\n"
                                    .. "war\t0\tDECLARE_FORMAL_WAR\t\t\n"
                            end}
                        end}
                        return
                    end
                    local code = files[script..".lua"]
                    if code then
                        if script == "CivvisSoloAdapter" then
                            assert(not env.adapted)
                            env.adapted = true
                        end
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
            assert(a.adapted and b.adapted and not c.adapted and not stale.adapted)
            assert(a.CivvisSolo ~= b.CivvisSolo and a.CivvisControlConfig ~= b.CivvisControlConfig)
            local cfg = a.CivvisControlConfig
            assert(cfg.SoloEmbedded and cfg.SoloSeat and cfg.CivvisDecides)
            assert(cfg.OrderQueue and cfg.HotseatSeat == 1 and not cfg.RequireHarness)
            assert(not cfg.OrdersDb and not cfg.HarnessRun and not cfg.MaxTurns)
            assert(cfg.VictoryLane == "production" and b.CivvisControlConfig.VictoryLane == "religious")
            assert(cfg.LaneCongressRacer == other and cfg.ScienceCongressRacer == science)
            assert(b.CivvisCongressRacer(b.CivvisControlConfig) == (other or race))
            X.CivvisSoloOpen = {seat=1,turn=4}
            X.CivvisSoloOpen.close = "agent"
            assert(not a.CivvisSolo.channel.emit("state",{turn=4},"{}"))
            X.CivvisSoloOpen.close = nil
            assert(a.CivvisSolo.channel.emit("state",{turn=4},"{}"))
            for i=1,1000 do
                mark.CivvisEmbedded.advance(X.CivvisSoloOpen,0.01)
                if a.CivvisOrdersReady(4) then break end
            end
            assert(a.CivvisOrdersReady(4) == 3 and not b.CivvisOrdersReady(4))
            -- Player zero and the map edges must survive decoding. Empty fields stay absent.
            local rows = a.CivvisFetchOrders(4)
            local west, south, war = rows[1], rows[2], rows[3]
            assert(west.kind == "unit" and west.verb == "MOVE_TO" and west.subject == 8)
            assert(south.kind == "unit" and south.verb == "MOVE_TO" and south.subject == 9)
            assert(west.x == 0 and west.y == 7 and south.x == 4 and south.y == 0)
            assert(war.kind == "war" and war.subject == 0 and war.verb == "DECLARE_FORMAL_WAR")
            assert(war.x == nil and war.y == nil)

            -- The app can replan twice. Quick Turns may skip a costly second
            -- replan for new ground, but a strike must still open frame 2.
            local frames = a.CivvisFrames
            frames.reset()
            frames.current = 1
            a.CivvisTiles.sweep = function() return 1 end
            local unit = {GetMovesRemaining=function() return 1 end}
            local units = {Members=function() return ipairs({unit}) end}
            frames.observe({GetUnits=function() return units end}, 1, 4)
            assert(frames.costly == quick, "only Quick Turns should limit replans")
            assert(frames.why() == (not quick and "revealed" or nil), "wrong reveal decision for frame 2")
            frames.noteStrike()
            assert(frames.why() == "strike", "strike did not open frame 2")
            assert(cfg.ReplanFrames == replans and b.CivvisControlConfig.ReplanFrames == replans)
            frames.reset()

            -- Both transports share the seat defaults. If NeverWar is omitted,
            -- both can agree yet refuse every declaration between rivals.
            local function declare(agent, from, target, order)
                local cfg = agent.CivvisControlConfig
                assert(cfg.HotseatFreeForAll and cfg.HotseatSeat == from)
                assert(cfg.HotseatFellowSeats == false and cfg.HotseatSpiesSpareSeats == false)
                assert(cfg.HotseatSparesSeatFaith == false and cfg.HotseatBuysSeatFaith == false)
                local allowed, sent = false, {}
                local diplomacy = {
                    IsAtWarWith=function() return false end,
                    IsDiplomaticActionValid=function(_, action, id, check)
                        return allowed and action == "DIPLOACTION_DECLARE_FORMAL_WAR" and id == target and check
                    end,
                }
                local player = {GetDiplomacy=function() return diplomacy end}
                agent.Players = {[target]={IsMajor=function() return true end}}
                agent.PlayerOperations = {PARAM_PLAYER_ONE=1, PARAM_PLAYER_TWO=2, EXECUTE_SCRIPT=3}
                agent.UI.RequestPlayerOperation = function(id, op, args)
                    sent[#sent+1] = {id=id, op=op, args=args}
                end
                X.CivvisSoloOpen = {seat=from, turn=4, person=0}
                agent.CivvisSolo.played = true
                order = order or {kind="war", subject=target, verb="DECLARE_FORMAL_WAR"}
                local ok, why = agent.CivvisApplyOrder(player, from, order, 4)
                assert(not ok and why == "cannot_declare" and #sent == 0, why)
                allowed = true
                ok, why = agent.CivvisApplyOrder(player, from, order, 4)
                assert(ok and #sent == 1, why)
                assert(sent[1].id == from and sent[1].op == agent.PlayerOperations.EXECUTE_SCRIPT)
                local args = sent[1].args
                assert(args.OnStart == "CivvisSoloWar" and args.Target == target and args.Statement == order.verb)
            end
            declare(a, 1, 0, war)
            declare(a, 1, 2)
            declare(b, 2, 1)

            -- The same files in a scenario and in the tutorial: no planner is loaded and no seat opens,
            -- even when a save names a lineup.
            for _, other in ipairs({"RULESET_SCENARIO_NUBIA", "RULESET_TUTORIAL"}) do
                rules, loaded, opened, listeners = other, 0, 0, {}
                X.CivvisSoloPlanner, X.CivvisRivalsEngine = nil, nil
                local early = context("CivvisSoloAgent1")
                local scenario = context("CivvisSoloMark")
                X.CivvisSoloPlanner = {wants=function() return true end, connect=function() error("a seat opened") end}
                invitation()
                assert(loaded == 0 and opened == 0 and not early.CivvisSolo, other)
                assert(not scenario.CivvisEmbedded and not X.CivvisRivalsEngine, other)
            end
        """)


    @unittest.skipIf(LuaRuntime is None, "requires Lua 5.1 via lupa")
    def test_only_the_unattended_agent_confirms_quit(self):
        lua = LuaRuntime()
        with patch.object(solo.workshop, "loader", return_value=""):
            lua.globals().files = lua.table_from(solo.payload(embedded=True))
        lua.execute(r"""
            local function check(mode)
                local function quiet() end
                local hooks, confirmations = {}, 0
                local events = setmetatable({
                    UserConfirmedClose=function() confirmations=confirmations+1 end,
                }, {__index=function(_,name) return {Add=function(f) hooks[name]=f end} end})
                local X = {CivvisSoloPlanner={
                    wants=function(id) return id==1 end,
                    connect=function() return {live=function() return true end,emit=quiet,loaded=quiet} end,
                }}
                local config = {Play=true}
                if mode=="companion" then
                    config = {RequireHarness=true, HarnessRun="live", OrdersDb="test", RunTag="live-p1",
                        SoloSeat=true, Hotseat=true, HotseatSeat=1, SoloNamed=true, Play=true}
                end
                local env = {
                    CivvisControlConfig=config, Events=events, LuaEvents=events, ExposedMembers=X,
                    CivvisStatic={attach=function() return true end}, DB={Query=function() return {{age=1}} end},
                    Game={GetLocalPlayer=function() return 0 end}, ContextPtr={}, UI={}, print=quiet,
                    GameConfiguration={IsAnyMultiplayer=function() return false end,GetValue=function(key)
                        return key=="RULESET" and "RULESET_EXPANSION_2" or "siege" end},
                    PlayerConfigurations={[1]={IsParticipant=function() return true end,
                        GetCivilizationLevelTypeID=function() return 3 end}},
                    CivilizationLevelTypes={CIVILIZATION_LEVEL_FULL_CIV=3},
                }
                setmetatable(env,{__index=_G})
                function env.include(name) setfenv(assert(loadstring(files[name..".lua"],name)),env)() end
                if mode=="unattended" then
                    env.include("CivvisSoloBody")
                    hooks.UserRequestClose()
                    assert(confirmations==1)
                    return
                end
                env.include("CivvisSoloAgent1")
                if mode=="embedded" then hooks.CivvisSoloPlannerReady() end
                hooks.UserRequestClose()
                assert(confirmations==0 and not env.CivvisSeat.mine())
                X.CivvisSoloOpen={seat=1,turn=5,person=0}
                hooks.PlayerTurnActivated(1)
                assert(env.CivvisSeat.mine(), "the rival must actually be playing")
                hooks.UserRequestClose()
                assert(confirmations==0, mode.." confirmed quit during a rival turn")
                X.CivvisSoloOpen.close="agent"
                hooks.UserRequestClose()
                assert(confirmations==0, mode.." confirmed quit during handoff")
            end
            check("unattended")
            check("companion")
            check("embedded")
        """)

    @unittest.skipIf(LuaRuntime is None, "requires Lua 5.1 via lupa")
    def test_selected_agents_on_load_and_reload(self):
        # Use generated Mark and agent wrappers with a fresh or expired
        # heartbeat. Count includes without compiling a planner or running a map.
        lua = LuaRuntime()
        with patch.object(solo.workshop, "loader", return_value=""):
            lua.globals().files = lua.table_from(solo.payload(embedded=True))
        lua.execute(r"""
            local function quiet() end
            local X, listeners = {}, {}
            local invited = setmetatable({
                Add=function(f) listeners[#listeners+1]=f end,
                Remove=quiet -- exercise stale listeners after a reload
            }, {__call=function() for _,f in ipairs(listeners) do f() end end})
            local function game(mode, age, expected, planners, missing, expired, shared, extra)
                local events, slots, majors, contexts, bodies, includes = {}, {}, {}, {}, {}, 0
                local active, callbacks, announced, received = -1, {}, nil, {}
                local function loaded()
                    for i=1,#callbacks do callbacks[i]() end
                end
                for _,id in ipairs({0,1,2,4,5}) do
                    slots[id]={IsParticipant=function() return true end,
                        GetCivilizationLevelTypeID=function() return 3 end,
                        GetSlotStatus=function() return id==0 and 3 or 1 end}
                    majors[#majors+1]={GetID=function() return id end}
                end
                events = setmetatable({CivvisSoloPlannerReady=invited,
                    LoadGameViewStateDone={Add=function(f) callbacks[#callbacks+1]=f end}},
                    {__index=function()return {Add=quiet,Remove=quiet}end})
                X.CivvisRivalsAgent=function(id) return id==1 and "jack" or "holy", true end
                local function context(id)
                    local cfg={RequireHarness=true, HarnessRun="live", OrdersDb="test", RunTag="live-p"..id,
                        SoloSeat=id~=0, Hotseat=id~=0, HotseatSeat=id~=0 and id or nil, HotseatSeats={1,2,4,5},
                        SoloNamed=true, SoloRoster=true, SoloSharedDeal=(id==0 and shared)}
                    local env={
                        CivvisControlConfig=cfg, CivvisStatic={
                            attach=function() return true end, from="settings",
                            read=function(path, seat)
                                assert(path=="settings" and seat==-1 and id~=0)
                                return {{key="HarnessRun",value="live"},
                                    {key="SoloSharedDeal",kind="b",value=tostring(shared)}}
                            end,
                            scalar=function(kind,value) return kind=="b" and value=="true" end
                        },
                        DB={Query=function() return {{age=expired==id and active==0 and 60 or age}} end}, ExposedMembers=X,
                        ContextPtr={SetUpdate=quiet,SetHide=quiet,SetShutdown=function(self,f) self.stop=f end},
                        Game={GetLocalPlayer=function() return active end,GetCurrentGameTurn=function() return 68 end,
                            GetMaxGameTurns=function() return 250 end},
                        GameConfiguration={IsAnyMultiplayer=function()return mode=="mp"end,
                            GetValue=function(key)
                                if key=="CIVVIS_LINEUP" then return mode end
                                if key=="CIVVIS_LIVE_RULES" then return extra end
                            end},
                        Events=events,LuaEvents=events,UI={},PlayerConfigurations=slots,
                        PlayerManager={GetWasEverAliveMajors=function()return majors end},
                        SlotStatus={SS_TAKEN=3},CivilizationLevelTypes={CIVILIZATION_LEVEL_FULL_CIV=3},
                        Automation={Log=function(s)
                            if s:find('"kind":"loaded"',1,true) then received[#received+1]=id end
                            if s:find('"kind":"solo_game"',1,true) then announced=s end
                        end},
                        print=quiet,
                    }
                    env._G=env
                    setmetatable(env,{__index=_G})
                    env.include=function(name)
                        if name=="CivvisPlanner" then
                            includes=includes+1
                            env.CivvisPlanner={version=1,module="test",new=quiet}
                        elseif name=="CivvisSoloAdapter" then
                            setfenv(assert(loadstring(files[name..".lua"],name)),env)()
                        else
                            assert(name=="CivvisSoloBody" and not announced)
                            bodies[#bodies+1]=id
                            if id~=missing then setfenv(assert(loadstring(files[name..".lua"],name)),env)() end
                        end
                    end
                    local name=id==0 and "CivvisSoloMark" or "CivvisSoloAgent"..id
                    setfenv(assert(loadstring(files[name..".lua"],name)),env)()
                    contexts[id]=env
                end
                context(1)
                local stale=contexts[1].ContextPtr.stop
                -- The app's seat opens as it loads, so both contexts do. What the first opened is over.
                if stale then stale(); bodies={}; context(1) end
                context(0)
                for id=2,11 do context(id) end
                loaded()
                if mode=="split" then assert(#bodies==0,"wait for the local player") end
                active=0
                loaded(); loaded(); invited()
                assert(not X.CivvisSoloSplitWanted)
                if shared and age==1 and not missing and not expired and (mode=="split" or mode=="mixed") then
                    assert(X.CivvisSoloApp and X.CivvisSoloApp.others==(mode=="split" and ",2,5," or ","))
                else assert(not X.CivvisSoloApp,mode) end
                assert(includes==planners, mode)
                assert(table.concat(bodies,",")==expected,mode.." opened "..table.concat(bodies,","))
                if mode=="split" then
                    if missing or expired then
                        assert(not announced and not next(X.CivvisSoloSeats))
                    else
                        assert(X.CivvisSoloSeats[1] and X.CivvisSoloSeats[4] and not X.CivvisSoloSeats[2])
                        assert(not X.CivvisSoloSeats[0] and not X.CivvisSoloSeats[5])
                        -- Diplomacy uses the live roster, even when every rival
                        -- appears in the app's installed seat list.
                        local seat = contexts[1].CivvisSolo
                        assert(seat.person()==0 and seat.fellow(4) and contexts[4].CivvisSolo.fellow(1))
                        assert(not seat.fellow(0) and not seat.fellow(2) and not seat.fellow(5))
                        if age==1 and planners==0 then
                            assert(table.concat(received,",")==expected, "app heard the wrong bodies")
                            local name = shared and "split" or "site"
                            assert(announced:find('"seats":[1,4],"lineup":"'..name..'"',1,true))
                        else assert(not announced) end
                    end
                end
                for _,c in pairs(contexts) do if c.ContextPtr.stop then c.ContextPtr.stop() end end
                assert(not X.CivvisSoloApp)
            end
            game("split",1,"1,4",0)
            -- An older named app still takes over on its own saves and when
            -- the player switches competition tactics off. When on, the
            -- embedded code owns Mark and each seat, in either load order.
            game("split",1,"1,4",0,nil,nil,false,0)
            game("split",1,"1,4",1,nil,nil,false,1)
            game("split",1,"1,4",0,nil,nil,true,true)
            game("mixed",1,"1,2,4,5",1,nil,nil,false,true)
            game("mixed",1,"1,2,4,5",0,nil,nil,true,1)
            game("split",1,"1,4",0,4,nil,true)
            game("split",1,"1",0,nil,4,true)
            game("split",60,"1,4",1,nil,nil,true)
            game("split",1,"1,4",0,nil,nil,true)
            game("mixed",1,"1,2,4,5",0,nil,nil,true)
            game("firaxis",1,"",0,nil,nil,true)
            game("mp",1,"",0,nil,nil,true)
            game("firaxis",60,"",0)
            game("mp",60,"",0)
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
                local X, activated, bodies, ready = {}, nil, 0, nil
                local function quiet() end
                local events = setmetatable({
                    CivvisSoloPlannerReady={Add=function(f) ready=f end},
                    PlayerTurnActivated={Add=function(f)
                        -- Civ VI calls every listener, in the order they came.
                        local before=activated
                        activated=before and function(...) before(...) f(...) end or f
                    end}
                }, {__index=function() return {Add=quiet} end})
                local function context(script)
                    local config = {
                        RequireHarness=true, HarnessRun="live", OrdersDb="test", RunTag="live-p1",
                        SoloSeat=true, Hotseat=true, HotseatSeat=1, SoloRoster=true,
                        SoloCongressLanes=options.lanes or {science=true,religious=true,culture=true},
                        ScienceCongressRacer=options.shared or false, LaneCongressRacer=false,
                        SoloNamed=not options.old, VictoryLane=options.lane or "civvis"
                    }
                    local env = {
                        ExposedMembers=X, ContextPtr={SetUpdate=quiet, SetHide=quiet},
                        CivvisControlConfig=config, Events=events, LuaEvents=events, UI={}, Game={},
                        CivvisStatic={attach=function() return true end},
                        DB={Query=function() return {{age=1}} end},
                        GameConfiguration={
                            IsAnyMultiplayer=function() return false end,
                            GetValue=function(key)
                                if key=="CIVVIS_LIVE_RULES" then return options.extra end
                                if key=="RULESET" then return "RULESET_STANDARD" end
                                return mode
                            end
                        },
                        PlayerConfigurations={[1]={IsParticipant=function() return true end,
                            GetCivilizationLevelTypeID=function() return 3 end}},
                        CivilizationLevelTypes={CIVILIZATION_LEVEL_FULL_CIV=3},
                    }
                    function env.include(body)
                        if body=="CivvisSoloAdapter" then
                            setfenv(assert(loadstring(files[body..".lua"],body)),env)()
                            return
                        end
                        assert(body=="CivvisSoloBody",body)
                        bodies=bodies+1
                    end
                    setmetatable(env, {__index=_G})
                    setfenv(assert(loadstring(files[script..".lua"],script)), env)()
                    return env
                end
                local a = context("CivvisSoloAgent1")
                local m = context("CivvisSoloMark")
                if mode=="split" and files==verified then
                    assert(bodies==0)
                    X.CivvisSoloSplitWanted={[1]=true}
                    ready()
                    X.CivvisSoloSplitWanted=nil
                end
                assert(not m.CivvisEmbedded and not X.CivvisSoloPlanner and bodies==1)
                X.CivvisSoloOpen = {seat=1,turn=5,person=0}
                X.CivvisRivalsAgent = function(id) assert(id==1) return name end
                X.CivvisSoloPlans = options.saved
                activated(1)
                local cfg = a.CivvisControlConfig
                assert(cfg.VictoryLane == expected, mode.."/"..name)
                assert(cfg.ScienceCongressRacer == (options.shared or options.race == "science"), mode.."/"..name)
                assert(cfg.LaneCongressRacer == (options.race == "culture" or options.race == "religious"))
                if options.race then
                    -- A reload or a missing confirmation returns to the named defaults.
                    local rules = options.extra
                    options.extra = false
                    activated(1)
                    assert(not cfg.ScienceCongressRacer and not cfg.LaneCongressRacer)
                    options.extra = rules
                    activated(1)
                    assert(cfg.ScienceCongressRacer or cfg.LaneCongressRacer)
                    -- A later confirmation in the same context replaces the earlier specialty.
                    X.CivvisSoloPlans = {[1]="siege"}
                    activated(1)
                    assert(cfg.VictoryLane=="domination" and not cfg.ScienceCongressRacer and not cfg.LaneCongressRacer)
                end
            end
            for name, goal in pairs({
                jack="civvis",forward="civvis",foundry="production",moonshot="science",
                tourist="culture",siege="domination",holy="religious",swing="diplomatic",tally="score"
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
                check(verified,mode,"holy","science",{saved={[1]="moonshot"},extra=1,race="science"})
            end
            check(verified,"holy","holy","religious",{extra=true,race="religious"})
            check(verified,"site","tourist","culture",{extra=true,race="culture"})
            check(verified,"tourist","tourist","culture",{extra=true,lanes={religious=true}})
            check(verified,"moonshot","moonshot","science",{extra=0})
            check(verified,"moonshot","moonshot","science",{extra=true,lanes={}})
            check(verified,"moonshot","moonshot","science",{extra=false,shared=true})
            check(verified,"holy","holy","science",{extra=true,lane="science"})
            check(ordinary,"split","holy","civvis") -- app-only helper keeps its direct load
            check(verified,"holy","jack","civvis") -- excluded founder
            check(verified,"holy","holy","science",{lane="science"}) -- manual override
        """)

if __name__ == "__main__":
    unittest.main()
