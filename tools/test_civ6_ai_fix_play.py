"""The AI fix played outside the game (`workshop.py verify OUT --play`)."""

from __future__ import annotations

import gc
import sqlite3
import sys
import tempfile
import unittest
import weakref
from importlib.util import find_spec
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_env as env  # noqa: E402
from civ6_control import rivals, workshop  # noqa: E402
from civ6_control.rivals import play, verify  # noqa: E402

SCHEMA = """
CREATE TABLE Eras (EraType TEXT PRIMARY KEY, Hidden BOOLEAN DEFAULT 0);
CREATE TABLE Things (ThingType TEXT PRIMARY KEY, EraType TEXT, Cost INTEGER, Hidden BOOLEAN DEFAULT 0,
    FOREIGN KEY (EraType) REFERENCES Eras(EraType) ON DELETE CASCADE);
"""
CRITERIA = '<ActionCriteria><Criteria id="core"><GameCoreInUse>{}</GameCoreInUse></Criteria></ActionCriteria>'


def manifest(files: str, criteria: str = "", name: str = "") -> str:
    return (f"<Mod>{criteria}<InGameActions><UpdateDatabase {name}>{files}</UpdateDatabase></InGameActions></Mod>")


class RulesOfARuleset(unittest.TestCase):
    def setUp(self) -> None:
        stage = tempfile.TemporaryDirectory()
        self.addCleanup(stage.cleanup)
        self.assets = Path(stage.name) / "assets"
        self.content = Path(stage.name) / "content"
        self.write("Base/Assets/Gameplay/Data/Schema/01.sql", SCHEMA)
        self.write("Base/Assets/Gameplay/Data/Things.xml", """<GameInfo>
            <Eras><Row EraType="OLD"/><Row EraType="NEW"/></Eras>
            <Things><Row ThingType="A" EraType="OLD" Cost="5" Hidden="true"/><Row ThingType="B" EraType="OLD" Cost="6"/>
                <Row><ThingType>C</ThingType><EraType>NEW</EraType><Cost>7</Cost></Row></Things></GameInfo>""")
        self.write("DLC/Expansion2/Expansion2.modinfo", manifest("<File>X.xml</File>"))
        self.write("DLC/Expansion2/x.XML", """<GameInfo><Unknown><Row Name="ignored"/></Unknown>
            <Things><Update><Where ThingType="B"/><Set Cost="60"/></Update><Replace ThingType="C" EraType="NEW" Cost="70"/>
            </Things><Eras><Delete EraType="NONE"/></Eras></GameInfo>""")
        self.write("DLC/Pack/Pack.modinfo", manifest(
            "<File>Pack.sql</File>", CRITERIA.format("Expansion2"), 'criteria="core"'))
        self.write("DLC/Pack/Pack.sql", "INSERT INTO Things VALUES('PACK','NEW',1,0);")
        self.write("DLC/Mode/Mode.modinfo", manifest("<File>Mode.sql</File>", """<ActionCriteria><Criteria id="on">
            <ConfigurationValueMatches><Group>Game</Group><ConfigurationId>GAMEMODE_HEROES</ConfigurationId><Value>1</Value>
            </ConfigurationValueMatches></Criteria></ActionCriteria>""", 'criteria="on"'))
        self.write("DLC/Mode/Mode.sql", "INSERT INTO Things VALUES('HERO','NEW',9,0);")
        self.write("DLC/SomeScenario/S.modinfo", manifest("<File>S.sql</File>"))
        self.write("DLC/SomeScenario/S.sql", "DELETE FROM Things;")
        self.write("Ours.modinfo", manifest("<File>Ours.sql</File>"), self.content)
        self.write("Ours.sql", "INSERT INTO Things VALUES('OURS','NEW',2,0);", self.content)

    def write(self, name: str, text: str, root: Path | None = None) -> None:
        path = (root or self.assets) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def things(self, ruleset: str, dlc: bool = True, modes: tuple = ()) -> dict:
        found = play.rules(self.assets, ruleset, self.content, dlc, modes)
        return {row["ThingType"]: row["Cost"] for row in found.db.execute("SELECT * FROM Things")}

    def test_the_sql_hash_function_does_not_keep_discarded_rules_alive(self) -> None:
        source = play.Rules()
        a, b, again = source.db.execute("SELECT Make_Hash('A'), Make_Hash('B'), Make_Hash('A')").fetchone()
        self.assertEqual((a, b, again), (1 << 32, (1 << 32) + 1, source.hash("A")))
        discarded = weakref.ref(source)
        del source
        gc.collect()
        self.assertIsNone(discarded())

    def test_each_ruleset_gets_its_own_files_in_order(self) -> None:
        self.assertEqual(self.things("RULESET_STANDARD"), {"A": 5, "B": 6, "C": 7, "OURS": 2})
        self.assertEqual(self.things("RULESET_EXPANSION_2"), {"A": 5, "B": 60, "C": 70, "PACK": 1, "OURS": 2})
        self.assertEqual(self.things("RULESET_EXPANSION_2", dlc=False), {"A": 5, "B": 60, "C": 70, "OURS": 2})

    def test_a_game_mode_brings_its_files(self) -> None:
        self.assertEqual(self.things("RULESET_STANDARD", modes=("GAMEMODE_HEROES",)),
                         {"A": 5, "B": 6, "C": 7, "HERO": 9, "OURS": 2})
        self.assertNotIn("HERO", self.things("RULESET_STANDARD", modes=("GAMEMODE_APOCALYPSE",)))

    def test_a_deleted_row_takes_what_hangs_from_it(self) -> None:
        self.write("DLC/Expansion2/x.XML", '<GameInfo><Eras><Delete EraType="OLD"/></Eras></GameInfo>')
        self.assertEqual(self.things("RULESET_EXPANSION_2"), {"C": 7, "PACK": 1, "OURS": 2})

    def test_an_older_picker_only_supplies_saves_it_could_start(self) -> None:
        old = self.content / "old"
        self.write("Base/Assets/Configuration/Data/Schema/SetupParameters.sql", """
            CREATE TABLE Parameters(ConfigurationId, Domain);
            CREATE TABLE DomainValues(Domain, Value);
        """)
        self.write("CivvisSetup.sql", """
            INSERT INTO Parameters VALUES('CIVVIS_LINEUP', 'Lineups');
            INSERT INTO DomainValues VALUES('Lineups', 'mixed'), ('Lineups', 'holy'), ('Other', 'split');
        """, old)
        with patch.object(play, "_rules") as rules:
            rules.return_value.db.execute.return_value = play.PLAIN
            current = play.games(self.assets, self.content)
            upgrade = play.games(self.assets, self.content, before=old)
        self.assertEqual([{**job, "before": None} for job in upgrade], current)
        self.assertEqual({job["lineup"] for job in upgrade if job["before"]}, {"mixed", "holy"})
        for job in upgrade:
            valid = job["table"] != "network" and job["reload"] and job["lineup"] in ("mixed", "holy")
            self.assertEqual(job["before"], old if valid else None)
        self.write("CivvisSetup.sql", "INSERT INTO DomainValues VALUES('Other', 'mixed');", old)
        with self.assertRaisesRegex(ValueError, "CIVVIS_LINEUP"):
            play.games(self.assets, self.content, before=old)

    def test_a_build_that_does_not_fit_the_rules_is_refused(self) -> None:
        for sql, reason in (("INSERT INTO Things VALUES('OURS','NEVER',2,0);", "names? something that is not there"),
                            ("INSERT INTO Nothing VALUES(1);", "Ours.sql does not load")):
            self.write("Ours.sql", sql, self.content)
            with self.assertRaisesRegex(ValueError, reason):
                self.things("RULESET_STANDARD")
        (self.content / "Ours.sql").unlink()
        with self.assertRaisesRegex(ValueError, "not in the build"):
            self.things("RULESET_STANDARD")


@unittest.skipUnless(find_spec("lupa"), "needs Lua 5.1")
class GameInfoTest(unittest.TestCase):
    def test_the_deal_check_distinguishes_a_priced_swap_from_a_bid_to_the_original_ai(self) -> None:
        from lupa.lua51 import LuaError, LuaRuntime

        fixture = Path(play.__file__).with_suffix(".lua").read_text(encoding="utf-8")
        start = fixture.index("local draft\n")
        end = fixture.index("\nend\n", fixture.index("local function sendDeal(", start)) + len("\nend\n")
        send = LuaRuntime().execute("""
local playing, now = 1, {war = {}}
local function count() end
local function chance() return 1 end
local function leftAlone(id) return id == 3 end
local treasury = {GetGoldYield = function() return 42 end, GetTotalMaintenance = function() return 10 end}
local players = {
    {goods = {silk = 2}, GetTreasury = function() return treasury end},
    {goods = {dyes = 2}}, {goods = {dyes = 2}},
}
""" + fixture[start:end] + """
return function(other, payer, amount, swap)
    draft = {from = 1, to = other, items = {
        {kind = DEAL.RESOURCES, giver = other, value = "dyes", amount = 1, duration = 30},
        {kind = DEAL.GOLD, giver = payer, amount = amount, duration = 30}}}
    if swap then draft.items[3] = {kind = DEAL.RESOURCES, giver = 1, value = "silk", amount = 1, duration = 30} end
    sendDeal(DEAL.PROPOSED, 1, other)
end
""")
        send(2, 1, 12, True)
        send(3, 1, 8, False)
        for other, payer, price in [(2, 1, 13), (3, 1, 9), (2, 2, 2), (2, 1, 0), (2, 1, 2.5)]:
            with self.subTest(other=other, payer=payer, price=price), self.assertRaisesRegex(LuaError, "Gold"):
                send(other, payer, price, False)

    def test_games_share_only_the_database_rows(self) -> None:
        from lupa.lua51 import LuaRuntime

        source = play.Rules()
        self.addCleanup(source.db.close)
        source.db.executescript(SCHEMA + """
            INSERT INTO Eras VALUES ('Ancient', 0), ('Modern', 1);
            INSERT INTO Things VALUES ('Ship', 'Modern', 120, 0);
        """)
        queries = []
        source.db.set_trace_callback(queries.append)
        for _ in range(2):
            lua = LuaRuntime()
            info = play._table(lua, source, "Things")
            lua.execute("""
                local t = ...
                local ship = t.rows[0]
                assert(ship.Index == 0 and ship.Cost == 120 and ship.Hidden == false)
                assert(ship == t.names.Ship and ship == t.hashes[ship.Hash])
                ship.Cost = 1
                t.names.Ship = nil
            """, info)
        self.assertEqual(sum("SELECT *" in q for q in queries), 1)

        # A new rules file changes the database before the next game.
        with tempfile.TemporaryDirectory() as folder:
            sql = Path(folder) / "price.sql"
            sql.write_text("UPDATE Things SET Cost = 250", encoding="utf-8")
            source.load(sql, strict=True)
        lua = LuaRuntime()
        self.assertEqual(play._table(lua, source, "Things").rows[0].Cost, 250)
        self.assertTrue(play._table(lua, source, "Eras").names.Modern.Hidden)
        self.assertIsNone(play._table(lua, source, "Absent"))


class Outcome(unittest.TestCase):
    JOB = {"ruleset": "RULESET_STANDARD", "lineup": "jack", "seats": [("L", "CIVILIZATION_ROME")], "seed": 4,
           "modes": ("GAMEMODE_HEROES",)}

    def test_build_checks_share_the_requested_worker_limit(self) -> None:
        with tempfile.TemporaryDirectory() as folder, patch.object(verify, "release", return_value={}), \
             patch.object(play, "play", return_value={}) as run, patch.object(play, "same", return_value={}) as compare, \
             patch("builtins.print"):
            workshop.main(["verify", folder, "--play", "--after", "older", "--same", "other", "--jobs", "2"])
            run.assert_called_once_with(Path(folder), before=Path("older"), workers=2)
            compare.assert_called_once_with(Path(folder), Path("other"), workers=2)
        with patch.object(play.os, "cpu_count", return_value=20):
            self.assertEqual(play._workers(None), 10)
            self.assertEqual(play._workers(1), 1)
            self.assertEqual(play._workers(3), 3)
            with self.assertRaises(ValueError):
                play._workers(0)

    def outcome(self, *results: dict, others: dict | None = None, before: Path | None = None) -> dict:
        """The games of the base ruleset give `results`; one game of each other ruleset gives `others`, or every order once."""
        jobs = [self.JOB] * len(results) + [{**self.JOB, "ruleset": name} for name in play.RULESETS if name != self.JOB["ruleset"]]
        if before:
            jobs = [{**job, "before": before} for job in jobs]
        results += (others or {"counts": {order: 1 for order in play.ORDERS}, "problems": []},) * (len(jobs) - len(results))

        class Pool:
            def __init__(self, *_): pass
            def __enter__(self): return self
            def __exit__(self, *_): return False
            def map(self, _call, jobs, chunksize=1): return zip(jobs, results)

        with patch.object(play, "ProcessPoolExecutor", Pool), \
                patch.object(play, "games", return_value=jobs):
            return play.play(Path("."), Path("."), before)

    def test_network_rehearsal_keeps_the_first_missing_or_different_event(self) -> None:
        job = {**self.JOB, "table": "network", "blind": True}
        def run(events, problems=()):
            return job, {"counts": {"network": 5}, "orders": list(events), "problems": list(problems)}

        first, second = "turn 1 rival 1 strategy 2", "turn 3 rival 2 property name number 3"
        for alternate in ([first], [first, second.replace("number", "string")]):
            with patch.object(play, "_game", side_effect=[run([first, second]), run(alternate)]) as one:
                _, result = play._rehearse(job)
                self.assertEqual(result["problems"], ["3 network peers differ at event 2"])
                self.assertTrue(one.call_args.args[0]["peer"])
                self.assertFalse(one.call_args.args[0]["blind"])
        with patch.object(play, "_game", side_effect=[run([first]), run([], ["2 no observer"])]):
            self.assertEqual(play._rehearse(job)[1]["problems"], ["2 no observer"])
        with patch.object(play, "_game", side_effect=[run([]), run([])]):
            self.assertEqual(play._rehearse(job)[1]["problems"], ["0 no network trace to compare"])
        with patch.object(play, "_game", side_effect=[run([first]), run([first])]):
            self.assertEqual(play._rehearse(job)[1]["counts"],
                             {"network": 5, "network_replays": 1, "network_events": 1})
        with patch.object(play, "_game", return_value=run([first])) as one:
            play._rehearse(dict(job, table="hotseat"))
            one.assert_called_once()

    def test_reloads_with_no_old_strategy_cannot_prove_an_upgrade(self) -> None:
        fine = {"counts": {order: 1 for order in play.ORDERS}, "problems": []}
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        before, scripts = Path(folder.name), {"CivvisRivals.lua": "-- older\n", "a.sql": "-- rows\n"}
        for name, text in scripts.items():
            (before / name).write_bytes(text.encode())
        with self.assertRaisesRegex(ValueError, "no rival read a strategy"):
            self.outcome(fine, before=before)
        old = {"counts": {**fine["counts"], "restored": 2}, "problems": []}
        report = self.outcome(old, before=before)
        self.assertEqual(report["older_build"], rivals.build_id(scripts))
        self.assertEqual(report["older_saves"], len(play.RULESETS))
        self.assertEqual(report["restored_strategies"], 2)

    def test_counts_faults_and_silence(self) -> None:
        every = {order: 1 for order in play.ORDERS}
        fine = {"counts": every, "problems": []}
        self.assertEqual(self.outcome(fine, fine)["orders"], {order: 4 for order in play.ORDERS})
        with self.assertRaisesRegex(ValueError, r"2x no such name \(first: RULESET_STANDARD GAMEMODE_HEROES, jack, .*seed 4, turn 7\)"):
            self.outcome(fine, {"counts": every, "problems": ["7 no such name"]}, {"counts": {}, "problems": ["9 no such name"]})
        # A war in some game is enough. A decision has to be made under every ruleset.
        calm = {"counts": {**every, "war": 0}, "problems": []}
        self.assertEqual(self.outcome(calm)["orders"]["war"], 2)
        with self.assertRaisesRegex(ValueError, "proves nothing: war$"):
            self.outcome(calm, others=calm)
        with self.assertRaisesRegex(ValueError, r"proves nothing: card \(RULESET_STANDARD\)$"):
            self.outcome({"counts": {**every, "card": 0}, "problems": []})

    def test_two_builds_are_the_same_only_when_both_play(self) -> None:
        def first(ours: dict, theirs: dict) -> str | None:
            played = {"ours": ours, "theirs": theirs}
            with patch.object(play, "_game", lambda job: (job, played[job["content"]])):
                return play._difference({**self.JOB, "content": "ours", "other": "theirs"})[2]

        def game(*orders: str, problems: tuple = ()) -> dict:
            return {"orders": list(orders), "problems": list(problems)}

        self.assertIsNone(first(game("a", "b"), game("a", "b")))
        self.assertEqual(first(game("a", "b"), game("a", "c")), "'b', not 'c'")
        self.assertEqual(first(game("a"), game("a", "c")), "'nothing more', not 'c'")
        stopped = game(problems=("0 the game stopped: x",))
        for ours, theirs in ((stopped, stopped), (stopped, game("a")), (game("a"), stopped)):
            self.assertEqual(first(ours, theirs), "a fault: 0 the game stopped: x")


def _installed() -> bool:
    try:
        return find_spec("lupa") is not None and (env.assets_dir() / "DLC").is_dir()
    except SystemExit:
        return False


@unittest.skipUnless(_installed(), "needs Civilization VI and lupa")
class WholeGames(unittest.TestCase):
    def setUp(self):
        # This harness runs gameplay scripts against the installed databases, outside the UI.
        compiler = patch("workshop_planner.certified", return_value=({"CivvisPlanner.lua": "-- UI"}, {}))
        compiler.start()
        self.addCleanup(compiler.stop)

    def test_tile_index_agrees_with_a_fresh_scan_after_every_move(self) -> None:
        # Check the fixture itself across spawns, moves, consumption, a reload
        # and the human and barbarian appearances. Preserve stack order.
        wrapper = """
local indexed = standing
standing = function(plot)
    local found = indexed(plot)
    local n = 0
    local function check(list)
        for _, unit in ipairs(list) do
            if unit.x == plot.x and unit.y == plot.y then
                n = n + 1
                assert(found[n] == unit, "wrong unit on the plot")
            end
        end
    end
    for id = 0, 2 do if players[id] then check(players[id].units) end end
    check(wild)
    assert(#found == n, "extra unit on the plot")
    return found
end
"""
        with tempfile.TemporaryDirectory() as stage:
            content = workshop.build_item(Path(stage) / "content")
            script = Path(play.__file__).with_name("play.lua").read_text(encoding="utf-8")
            at = script.index("local function way(unit, goal)")
            (Path(stage) / "play.lua").write_text(script[:at] + wrapper + script[at:], encoding="utf-8")
            job = {**play.games(env.assets_dir(), content)[0], "seed": 12, "reload": 41, "blind": False, "record": True}
            with patch.object(play, "__file__", str(Path(stage) / "play.py")):
                result = play._game(job)[1]
            self.assertEqual(result["problems"], [])
            self.assertTrue(result["orders"])

    def _setup_menu(self):
        """Civ VI's setup script reading the staged picker with a host and guest."""
        from lupa.lua51 import LuaRuntime

        base = env.assets_dir() / "Base/Assets"
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.row_factory = sqlite3.Row
        db.executescript((base / "Configuration/Data/Schema/SetupParameters.sql").read_text(encoding="utf-8-sig"))
        with tempfile.TemporaryDirectory() as stage:
            content = workshop.build_item(Path(stage) / "content")
            db.executescript((content / "CivvisSetup.sql").read_text(encoding="utf-8"))
        # Let Civ VI discover and refresh the real menu rows. Register just
        # the three setup queries this picker needs, with no DLC parameters.
        db.executescript("""
            INSERT INTO Queries VALUES ('Parameters', 'SELECT * FROM Parameters'),
                ('ParameterDependencies', 'SELECT * FROM ParameterDependencies'),
                ('DomainValues', 'SELECT * FROM DomainValues');
            INSERT INTO ParameterQueries(ParameterQueryId, QueryId) VALUES ('Parameters', 'Parameters');
            INSERT INTO ParameterDependencyQueries(QueryId) VALUES ('ParameterDependencies');
            INSERT INTO DomainValueQueries(QueryId) VALUES ('DomainValues');
        """)
        lua = LuaRuntime()
        g = lua.globals()
        g.query = lambda sql, *_: lua.table_from([dict(row) for row in db.execute(sql)], recursive=True)
        # The game compares a numeric start era but a string ruleset.
        numbers = {era: i for i, era in enumerate([*verify.START_ERAS, "ERA_FUTURE"], 1)}
        g.numbers = lua.table_from(numbers)
        lua.execute((base / "UI/Scripts/SetupParameters.lua").read_text(encoding="utf-8-sig"))
        front = (base / "UI/FrontEnd/GameSetupLogic.lua").read_text(encoding="utf-8-sig")
        lua.execute(front[front.index("function GetRelevantParameters("):
                          front.index("function GameParameters_UI_DefaultCreateParameterDriver")])
        lua.execute("""
            DB = {ConfigurationQuery=query, ConfigurationChanges=function() return 1 end,
                  MakeHash=function(s) return numbers[s] or -1 end}
            local function mode(value) return function() return lobby == value end end
            local function host() return not guest end
            GameStateTypes = {GAMESTATE_PREGAME=0}
            GameConfiguration = {
                GetValue=function(k) return settings[k] end, SetValue=function(k,v) settings[k]=v end,
                GetGameState=function() return 0 end, IsMatchMaking=function() return false end,
                IsAnyMultiplayer=function() return lobby ~= "single" end, IsHotseat=mode("hotseat"),
                IsLANMultiplayer=mode("lan"), IsInternetMultiplayer=mode("internet"), IsPlayByCloud=mode("cloud")}
            Network = {IsInSession=function() return connected end, IsNetSessionHost=host, IsGameHost=host,
                       GetLocalPlayerID=function() return 0 end}
            Modding = {UpdateParameter=function() end}
            -- Lua's sort can compare an entry with itself.
            Locale = {Lookup=function(s) return s end,
                      Compare=function(a, b) return a == b and 0 or a < b and -1 or 1 end}
            function refresh()
                menu:Refresh()
                menu:Refresh()  -- the default lineup can make the bonus picker appear
                return menu.Parameters
            end
            function create()
                menu=SetupParameters.new()
                menu.Parameter_GetRelevant=GetRelevantParameters
                menu:Initialize()
                return refresh()
            end
            function choose(key,value)
                local p=assert(menu.Parameters[key], key)
                assert(p.Enabled and p.Visible, key)
                for _,v in ipairs(p.Values) do
                    if v.Value==value then menu:SetParameterValue(p,v) return refresh() end
                end
                error("missing choice "..value)
            end
        """)
        return lua, numbers

    def test_picker_visibility_with_the_games_own_parameter_filters(self) -> None:
        lua, numbers = self._setup_menu()
        g = lua.globals()

        # A turn budget must never pick a different set
        # of tactics. Exercise the switches in Civ VI's
        # menu and read what the planner will actually get.
        def check_switches(quick, live, last=True):
            shown = g.refresh()
            self.assertTrue(shown.CivvisQuickTurns.Visible and shown.CivvisQuickTurns.Enabled)
            self.assertTrue(shown.CivvisLiveRules.Visible and shown.CivvisLiveRules.Enabled)
            self.assertIs(shown.CivvisQuickTurns.Value, quick)
            self.assertIs(shown.CivvisLiveRules.Value, live)
            self.assertIs(g.settings.CIVVIS_QUICK_TURNS, quick)
            self.assertIs(g.settings.CIVVIS_LIVE_RULES, live)
            self.assertTrue(shown.CivvisLastSeen.Visible and shown.CivvisLastSeen.Enabled)
            self.assertIs(shown.CivvisLastSeen.Value, last)
            self.assertIs(g.settings.CIVVIS_LAST_SEEN, last)
            self.assertTrue(shown.CivvisHideHUD.Visible and shown.CivvisHideHUD.Enabled)
            self.assertIs(shown.CivvisHideHUD.Value, False)
            self.assertIs(g.settings.CIVVIS_HIDE_HUD, False)
            self.assertTrue(shown.CivvisAnimations.Visible and shown.CivvisAnimations.Enabled)
            self.assertEqual(shown.CivvisAnimations.Value.Value, "normal")
            self.assertEqual(g.settings.CIVVIS_ANIMATIONS, "normal")
            return shown

        values = ("ai1", "ai2", "ai3", "fair4", "ai4", "ai5", "ai6", "ai7", "ai8", "lv9", "lv10")
        for lobby in ("single", "hotseat", "lan", "internet", "cloud"):
            g.lobby = lobby
            local = lobby in ("single", "hotseat")
            which = "CivvisLineup" if local else "CivvisNetworkLineup"
            for rules in play.RULESETS:
                for era in numbers:
                    g.guest, g.connected = False, False
                    g.settings = lua.table_from({"WORLD_BUILDER": False, "GAME_START_ERA": numbers[era], "RULESET": rules})
                    params = g.create()
                    self.assertEqual(g.settings.CIVVIS_LINEUP, "site" if local else "firaxis")
                    self.assertIs(g.settings.CIVVIS_SHOW_STRATEGIES, True if local else None)
                    self.assertEqual(bool(params.CivvisBonuses), local and era in verify.START_ERAS)
                    g.connected = not local
                    for choice in ("site", "mixed", "split"):
                        params = g.choose(which, choice)
                        self.assertEqual(g.settings.CIVVIS_LINEUP, choice)
                        expected = {which, "CivvisShowStrategies", "CivvisOpenBook"} if local else {which}
                        if lobby == "single":
                            expected |= {"CivvisQuickTurns", "CivvisLiveRules", "CivvisLastSeen", "CivvisHideHUD",
                                         "CivvisAnimations"}
                        if era in verify.START_ERAS:
                            expected.add("CivvisBonuses")
                        self.assertEqual(set(params), expected, (lobby, rules, era, choice))
                        if local:
                            box = params.CivvisShowStrategies
                            self.assertTrue(box.Visible and box.Enabled)
                            self.assertIs(box.Value, True)
                            g.menu.SetParameterValue(g.menu, box, False)
                            self.assertIs(g.refresh().CivvisShowStrategies.Value, False)
                            self.assertIs(g.settings.CIVVIS_SHOW_STRATEGIES, False)
                            self.assertIs(g.settings.CIVVIS_OPEN_BOOK, False)
                        if lobby == "single":
                            g.menu.SetParameterValue(g.menu, check_switches(False, True).CivvisLastSeen, False)
                            g.menu.SetParameterValue(g.menu, check_switches(False, True, False).CivvisLastSeen, True)
                            g.menu.SetParameterValue(g.menu, check_switches(False, True).CivvisQuickTurns, True)
                            g.menu.SetParameterValue(g.menu, check_switches(True, True).CivvisLiveRules, False)
                            g.menu.SetParameterValue(g.menu, check_switches(True, False).CivvisQuickTurns, False)
                            g.menu.SetParameterValue(g.menu, check_switches(False, False).CivvisLiveRules, True)
                            check_switches(False, True)
                            for value in ("fast", "skip", "normal"):
                                self.assertEqual(g.choose("CivvisAnimations", value).CivvisAnimations.Value.Value, value)
                                self.assertEqual(g.settings.CIVVIS_ANIMATIONS, value)
                        if params.CivvisBonuses:
                            self.assertEqual(g.settings.CIVVIS_BONUSES, "difficulty")
                            for value in values:
                                selected = g.choose("CivvisBonuses", value)
                                self.assertEqual(g.settings.CIVVIS_BONUSES, value)
                                self.assertEqual(selected.CivvisBonuses.Value.Value, value)
                            self.assertEqual(g.settings.GAME_START_ERA, numbers[era])
                            self.assertEqual(g.settings.RULESET, rules)
                            if not local:
                                g.guest = True
                                locked = g.refresh()
                                self.assertFalse(locked[which].Enabled or locked.CivvisBonuses.Enabled)
                                g.guest = False
                                g.refresh()
                        # Switching back must also clear the value that loads the database override.
                        self.assertEqual(set(g.choose(which, "firaxis")), {which})
                        self.assertIsNone(g.settings.CIVVIS_BONUSES)
                        self.assertIsNone(g.settings.CIVVIS_SHOW_STRATEGIES)
                        self.assertIsNone(g.settings.CIVVIS_QUICK_TURNS)
                        self.assertIsNone(g.settings.CIVVIS_LIVE_RULES)
                    g.settings.WORLD_BUILDER = True
                    self.assertFalse(list(g.refresh()))
            # The opponents of the tutorial, a scenario or another mod's ruleset are left alone.
            for rules in ("RULESET_TUTORIAL", "RULESET_SCENARIO_VIKINGS", "RULESET_OF_A_MOD"):
                g.guest, g.connected = False, False
                g.settings = lua.table_from({"WORLD_BUILDER": False, "GAME_START_ERA": numbers["ERA_ANCIENT"], "RULESET": rules})
                self.assertFalse(list(g.create()), (lobby, rules))
                self.assertIsNone(g.settings.CIVVIS_LINEUP)
                # Another choice on the same screen brings the default back, and the way back clears it.
                g.settings.RULESET = "RULESET_EXPANSION_2"
                self.assertIn(which, set(g.refresh()))
                self.assertEqual(g.settings.CIVVIS_LINEUP, "site" if local else "firaxis")
                if lobby == "single":
                    g.menu.SetParameterValue(g.menu, check_switches(False, True).CivvisLiveRules, False)
                    check_switches(False, False)
                g.settings.RULESET = rules
                self.assertFalse(list(g.refresh()))
                self.assertIsNone(g.settings.CIVVIS_LINEUP)
                self.assertIsNone(g.settings.CIVVIS_LIVE_RULES)

    def test_exact_openings_use_the_built_files_and_leave_the_default_alone(self) -> None:
        from lupa.lua51 import LuaError

        with tempfile.TemporaryDirectory() as stage:
            content = workshop.build_item(Path(stage) / "content")
            ruleset = "RULESET_EXPANSION_2"
            source = play.rules(env.assets_dir(), ruleset, content, modes=tuple(play.MODES))
            self.addCleanup(source.db.close)
            self.assertEqual(play._openings(source, content, ruleset), 8 * 3 * 9)
            lua = content / "CivvisBonuses.lua"
            text = lua.read_text(encoding="utf-8")
            lua.write_text(text.replace('HandicapFairPrince = picked == "fair4"', 'HandicapFairPrince = false'),
                           encoding="utf-8")
            with self.assertRaises(LuaError):
                play._openings(source, content, ruleset)
            lua.write_text(text, encoding="utf-8")
            sql = content / "CivvisOpening.sql"
            sql.write_text(sql.read_text(encoding="utf-8").replace("UNIT_RANGER", "UNIT_SCOUT"), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "exact opening did not load"):
                play._openings(source, content, ruleset)
            self.assertEqual(source.db.execute(
                "SELECT count(*) FROM MajorStartingUnits WHERE Era='ERA_ANCIENT' AND AiOnly=1").fetchone()[0], 3)
            self.assertIsNone(source.db.execute("SELECT 1 FROM Modifiers WHERE ModifierId GLOB 'CIVVIS_HANDICAP_*'").fetchone())

    def test_a_dead_controller_cannot_pass_on_the_saved_choice_alone(self) -> None:
        with tempfile.TemporaryDirectory() as stage:
            old, new = (workshop.build_item(Path(stage) / name) for name in ("old", "new"))
            job = {**play.games(env.assets_dir(), new)[0], "turns": 10, "reload": 4, "before": old, "blind": True}
            good = play._game(job)[1]
            self.assertEqual(good["problems"], [])
            self.assertEqual(good["counts"]["restored"], 2)
            (new / "CivvisRivals.lua").write_text("", encoding="utf-8")
            self.assertIn("4 a rival ignored its saved strategy", play._game(job)[1]["problems"])

    def test_siege_can_ask_the_interface_about_a_city_after_reload(self) -> None:
        # A version 9 save (Rise and Fall, seed 450, turn 91) was the only
        # game to reach this question. Ask it directly after a second city.
        with tempfile.TemporaryDirectory() as stage:
            old, new = (workshop.build_item(Path(stage) / name) for name in ("old", "new"))
            with (new / "CivvisRivals.lua").open("a", encoding="utf-8") as script:
                script.write("""
GameEvents.PlayerTurnStartComplete.Add(function(id)
    if id ~= 1 then return end
    local cities = Players[id]:GetCities()
    local capital, other = cities:GetCapitalCity(), cities:FindID(2)
    assert(capital:GetOwner() == id and other:GetOwner() == id)
    assert(capital.IsOriginalCapital == nil)
    assert(originalCapital(capital) and not originalCapital(other))
    assert(not ExposedMembers.CivvisRivalsOriginal(0, other:GetID()))
end)
""")
            job = {**play.games(env.assets_dir(), new)[0], "lineup": "siege", "table": "single",
                   "turns": 15, "reload": 14, "before": old, "blind": False}
            result = play._game(job)[1]
            self.assertEqual(result["problems"], [])
            self.assertEqual(result["counts"]["reload"], 1)

    def test_the_build_plays_and_a_fault_in_it_shows(self) -> None:
        with tempfile.TemporaryDirectory() as stage:
            content = workshop.build_item(Path(stage) / "content")
            # Keep the full sample on the good build. For each deliberate fault
            # replay the game that exposes it and require the specific complaint.
            # Seeds 6 and 8 price a luxury at more than eight Gold. Seed 26
            # has a refused Settler move.
            jobs = play.games(env.assets_dir(), content.resolve())
            sample = [job for i, job in enumerate(jobs) if i % 25 == 0 or job["seed"] in (6, 8, 14)]
            # Mixed seats can draw another strategy as the roster grows.
            # The Holy game has a Prophet before founding and a refused Builder move.
            holy = next(j for j in jobs if j["table"] == "hotseat" and j["lineup"] == "holy")
            if holy not in sample:
                sample.append(holy)
            with patch.object(play, "games", return_value=sample):
                self.assertGreater(play.play(content)["orders"]["build"], 1000)
            by_seed = {job["seed"]: job for job in sample}
            for seed, fault, name, right, wrong in (
                    (1, "RequestChangeGovernment wants a hash", "CivvisReport.lua",
                     "culture:RequestChangeGovernment(best.Hash)", "culture:RequestChangeGovernment(best.Index)"),
                    # Work the game's own AI has begun, and a religion that exists.
                    (1, "CivvisReport:.*'absent'", "CivvisReport.lua",
                     "if row.IsWonder or (row.OuterDefenseHitPoints or 0) > 0 then return true end",
                     "if row.IsWonder or (row.OuterDefenseHitPoints or 0) > 0 then return absent.here end"),
                    (holy["seed"], "CivvisRivals:.*'absent'", "CivvisRivals.lua",
                     'if not s.founded then return "TEMPLE" end', "if not s.founded then return absent.here end"),
                    # Two notices of a kind: the older one has to go first.
                    (1, "two notices of a kind", "CivvisReport.lua",
                     "NotificationManager.Dismiss(id, number)", "NotificationManager.Find(id, number)"),
                    # A tile for nothing.
                    (1, "moves it cannot have", "CivvisRivals.lua",
                     "local due = math.max(0, had - cost) - unit:GetMovesRemaining()", "local due = had - unit:GetMovesRemaining()"),
                    # A Builder that never leaves.
                    (1, "a Builder without charges", "CivvisRivals.lua",
                     "local used = (unit:GetProperty(workKey) or 0) + 1", "local used = 0"),
                    # A Builder, and a Settler, that forget at once which tile the game refused.
                    (holy["seed"], "tile the game refuses: UNIT_BUILDER", "CivvisRivals.lua",
                     "else now[#now+1] = job.plot end", "end"),
                    (26, "tile the game refuses: UNIT_SETTLER", "CivvisRivals.lua",
                     "if not founded then now[#now+1] = job.goal end", ""),
                    # A Settler that founds one city after the other.
                    (1, "a Settler that founded a city and goes on", "CivvisRivals.lua",
                     "if founded then UnitManager.Kill(unit) end", ""),
                    (1, "research it cannot start", "CivvisRivals.lua",
                     "techs:SetResearchingTech(order)", "techs:SetResearchingTech(order + 1)")):
                text = (content / name).read_text(encoding="utf-8")
                self.assertEqual(text.count(right), 1, (name, right))
                (content / name).write_text(text.replace(right, wrong), encoding="utf-8")
                with patch.object(play, "games", return_value=[by_seed[seed]]), self.assertRaisesRegex(
                        ValueError, fault, msg=right):
                    play.play(content)
                (content / name).write_text(text, encoding="utf-8")

    def test_a_function_that_only_gathering_storm_has_shows(self) -> None:
        # As published until version 8: a guard that wants a function the older rulesets lack ends the script without a word.
        some, right = play.games, "    if not (culture and culture.RequestPolicyChanges) then return end\n"
        with tempfile.TemporaryDirectory() as stage, \
                patch.object(play, "games", lambda *given, **more: some(*given, **more)[::25]):
            script = workshop.build_item(Path(stage) / "content") / "CivvisReport.lua"
            text = script.read_text(encoding="utf-8")
            self.assertEqual(text.count(right), 1)
            script.write_text(text.replace(right, right.replace("RequestPolicyChanges)", "CanPolicyBeSlotted)")), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, r"proves nothing: card \(RULESET_STANDARD\), card \(RULESET_EXPANSION_1\)$"):
                play.play(script.parent)

    def test_rules_that_disagree_about_a_city_show(self) -> None:
        some, right = play.games, "        if order then tell(city, order)\n"
        with tempfile.TemporaryDirectory() as stage, \
                patch.object(play, "games", lambda *given, **more: some(*given, **more)[::25]):
            script = workshop.build_item(Path(stage) / "content") / "CivvisReport.lua"
            text = script.read_text(encoding="utf-8")
            self.assertEqual(text.count(right), 1)
            # One rule for the even turns, another for the odd ones.
            script.write_text(text.replace(right, """        local row = GameInfo.Buildings[Game.GetCurrentGameTurn() % 2 == 0 and "BUILDING_GRANARY" or "BUILDING_MONUMENT"]
        if not taken[city:GetID()] and current ~= row.Hash and canMake(queue, row) then order = buildOrder(row, "BUILDING") end
""" + right), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "a city goes back to what it was just taken off: BUILDING_"):
                play.play(script.parent)

    def test_network_rehearsal_catches_a_property_that_depends_on_the_local_player(self) -> None:
        with tempfile.TemporaryDirectory() as stage:
            content = workshop.build_item(Path(stage) / "content")
            job = next(j for j in play.games(env.assets_dir(), content.resolve())
                       if j["table"] == "network" and j["lineup"] == "siege")
            _, good = play._rehearse(job)
            self.assertEqual(good["problems"], [])
            self.assertGreater(good["counts"]["network_events"], good["counts"]["network"])
            script = content / "CivvisRivals.lua"
            start = script.read_text(encoding="utf-8")
            anchor = "local localGame = isLocalGame()"
            self.assertEqual(start.count(anchor), 1)
            script.write_text(start.replace(anchor, anchor + '\nGame:SetProperty("viewer", Game.GetLocalPlayer())'),
                              encoding="utf-8")
            with patch.object(play, "games", return_value=[job]), self.assertRaisesRegex(ValueError, "network peers differ"):
                play.play(content, workers=1)

    def test_the_mod_plays_where_it_should_and_nowhere_else(self) -> None:
        with tempfile.TemporaryDirectory() as stage:
            content = workshop.build_item(Path(stage) / "content")
            jobs = play.games(env.assets_dir(), content.resolve())
            sample = jobs[::50] + [j for j in jobs if j["table"] in ("online", "network") or j["lineup"] == "firaxis"]
            faults = (
                    ("single", "firaxis",
                     'lineup ~= "firaxis" and (localGame', '(localGame', "original AI got an order.*, firaxis,"),
                    ("online", "tourist",
                     "local localGame = isLocalGame()\n", "local localGame = true\n", "original AI got a strategy"),
                    ("network", "mixed",
                     "(localGame or networkLineup())", "localGame", "CIVVIS rival got no strategy"),
                    ("hotseat", "holy",
                     "local localGame = isLocalGame()\n", "local localGame = not GameConfiguration.IsAnyMultiplayer()\n",
                     "CIVVIS rival got no strategy"),
                    # The game script has no such function. Hot Seat rivals of version 8 played without a strategy.
                    ("hotseat", "holy",
                     'return GameConfiguration.GetValue("GAME_MODE") == 208129763\n', "return GameConfiguration.IsHotseat()\n",
                     "the game stopped: .*IsHotseat"),
                    ("single", "split",
                     "    return assigned ~= nil and assigned[id] == true\n", "    return true\n", "original AI got an order.*, split,"))
            # Exercise every affected pair on the good build first. The
            # periodic sample can miss a lineup when the roster changes.
            for table, lineup, *_ in faults:
                if not any(j["table"] == table and j["lineup"] == lineup for j in sample):
                    sample.append(next(j for j in jobs if j["table"] == table and j["lineup"] == lineup))
            with patch.object(play, "games", return_value=sample):
                self.assertGreater(play.play(content)["orders"]["quiet"], 1000)
            for table, lineup, right, wrong, fault in faults:
                kept = {name: (content / name).read_text(encoding="utf-8") for name in ("CivvisRivals.lua", "CivvisReport.lua")}
                for name, text in kept.items():
                    self.assertEqual(text.count(right), 1, (name, right))
                    (content / name).write_text(text.replace(right, wrong), encoding="utf-8")
                case = next(j for j in sample if j["table"] == table and j["lineup"] == lineup)
                with patch.object(play, "games", return_value=[case]), self.assertRaisesRegex(ValueError, fault):
                    play.play(content)
                for name, text in kept.items():
                    (content / name).write_text(text, encoding="utf-8")

    def test_the_first_turns_of_the_build_count_beside_older_saves(self) -> None:
        some = play.games
        with tempfile.TemporaryDirectory() as stage, \
                patch.object(play, "games", lambda *given, **more: some(*given, **more)[::25]):
            old, new = (workshop.build_item(Path(stage) / name) for name in ("old", "new"))
            script = new / "CivvisRivals.lua"
            text = script.read_text(encoding="utf-8")
            start = "local function directResearch(player, choice, enabled, mode)\n"
            self.assertEqual(text.count(start), 1)
            script.write_text(text.replace(start, start + 'assert(Game.GetCurrentGameTurn() > 1, "the first turn")\n'),
                              encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "the first turn"):
                play.play(new, before=old)

    def test_another_order_shows_and_other_files_are_named(self) -> None:
        with tempfile.TemporaryDirectory() as stage:
            old, new = (workshop.build_item(Path(stage) / name) for name in ("old", "new"))
            data = new / "CivvisPriorities.sql"
            data.write_text(data.read_text(encoding="utf-8") + "-- more\n", encoding="utf-8")
            sample = play.games(env.assets_dir(), new.resolve())[::25]
            with patch.object(play, "games", return_value=sample):
                found = play.same(new, old)
            self.assertGreater(found["orders"], 10000)
            self.assertEqual(found["not_compared"], ["CivvisPriorities.sql"])
            script = new / "CivvisReport.lua"
            text = script.read_text(encoding="utf-8")
            for right, wrong, shown in (
                    # As many orders as before, one with another card or on another tile.
                    ("return a.worth > b.worth end\n        return a.row.Index", "return a.worth < b.worth end\n        return a.row.Index", " card "),
                    ("height == highest and worth > most", "height == highest and worth < most", "DISTRICT_.* at ")):
                self.assertEqual(text.count(right), 1, right)
                script.write_text(text.replace(right, wrong), encoding="utf-8")
                # The first sampled game issues both the card and district orders.
                with patch.object(play, "games", return_value=sample[:1]), self.assertRaisesRegex(
                        ValueError, f"are not the same.*{shown}"):
                    play.same(new, old)

    def test_a_function_the_interface_leaves_behind_shows(self) -> None:
        with tempfile.TemporaryDirectory() as stage:
            item = workshop.build_item(Path(stage) / "item")
            job = next(job for job in play.games(env.assets_dir(), item.resolve())
                       if job["reload"] and not job["blind"] and job["table"] == "single")
            self.assertEqual(play._game(job)[1]["problems"], [])
            script = item / "CivvisReport.lua"
            text = script.read_text(encoding="utf-8")
            self.assertEqual(text.count('"Crew", "Settle"'), 1)
            script.write_text(text.replace('"Crew", "Settle"', '"Settle"'), encoding="utf-8")
            self.assertEqual([problem.partition(" ")[2] for problem in play._game(job)[1]["problems"]],
                             ["the interface left CivvisRivalsCrew behind"])

    def test_a_save_that_loses_its_strategy_shows(self) -> None:
        with tempfile.TemporaryDirectory() as stage:
            old, new = (workshop.build_item(Path(stage) / name) for name in ("old", "new"))
            sample = play.games(env.assets_dir(), new.resolve(), before=old.resolve())[1::20]
            with patch.object(play, "games", return_value=sample):
                self.assertGreater(play.play(new, before=old)["orders"]["reload"], 10)
            script = new / "CivvisRivals.lua"
            text = script.read_text(encoding="utf-8")
            self.assertEqual(text.count('"CivvisRivalsMemory1"'), 1)
            script.write_text(text.replace('"CivvisRivalsMemory1"', '"CivvisRivalsMemory2"'), encoding="utf-8")
            restored = next(j for j in sample if j["before"])
            with patch.object(play, "games", return_value=[restored]), self.assertRaisesRegex(
                    ValueError, "changed the opening|ignored its saved strategy"):
                play.play(new, before=old)


if __name__ == "__main__":
    unittest.main()
