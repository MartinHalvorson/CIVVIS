#!/usr/bin/env python3
"""The protected-DLC installer path must stay usable without shell access."""

from __future__ import annotations

import json
import os
import re
import sys
import shutil
import stat
import tempfile
import unittest
from pathlib import Path, PurePosixPath
from unittest.mock import Mock, call, patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

from civ6_control import install, solo  # noqa: E402

LUA = shutil.which("lua5.1")


class InstalledScriptSizeTest(unittest.TestCase):
    """Civ VI silently dropped a 1,050,464-byte agent (G86, pin 2ddcd5889)."""

    # The live settings prelude measured 2,706 bytes; allow three times that.
    PRELUDE_ALLOWANCE = 8 * 1024
    HEADROOM = 16 * 1024

    def test_every_installed_script_keeps_sixteen_kib_of_headroom(self) -> None:
        for name in install.SCRIPTS:
            source = (install.MOD_SOURCE / name).read_text()
            body = install.agent_body() if name == "CivvisControlAgent.lua" else install.installed_lua(source)
            size = len(body.encode("utf-8")) + self.PRELUDE_ALLOWANCE
            self.assertLess(size, install.LUA_SIZE_KNOWN_GOOD - self.HEADROOM,
                            f"{name} installs at ~{size} bytes")

    def test_stripping_keeps_every_code_line_in_order(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        code = [line.lstrip(" \t") for line in source.splitlines()
                if line.strip() and not line.lstrip().startswith("--")]
        self.assertEqual(install.installed_lua(source).splitlines(), code)
        self.assertLess(len(install.installed_lua(source)), len(source) * 3 // 4)

    def test_only_indentation_is_removed_from_code_lines(self) -> None:
        source = '\tif ok then\r\n  \tprint("  a\tb")  -- keep\r\n\t  -- drop\r\n  end'
        self.assertEqual(install.installed_lua(source), 'if ok then\r\nprint("  a\tb")  -- keep\r\nend')

    def test_compact_script_keeps_literals_and_token_boundaries(self) -> None:
        line = r'''local x, y = "a \" == , ; -- b", 'c \' ; ~= ' ; return x - -y, 1 .. x -- a = b'''
        want = r'''local x,y="a \" == , ; -- b",'c \' ; ~= ';return x - -y,1 .. x'''
        self.assertEqual(install.installed_lua("\t" + line + "\r\n", compact=True), want + "\r\n")
        self.assertEqual(install.installed_lua("if ( a ~= b ) and c <= - 1 then t [ {} ] = a * ( b + 2 ) / #c end", compact=True),
                         "if(a~=b)and c<=- 1 then t [{}]=a*(b+2)/#c end")
        for value in ("[=[a = b]=]", '"x\\\n  y, z"', '"x\\z\n  y, z"'):
            source = "local text = " + value
            self.assertEqual(install.installed_lua(source, compact=True), source)

    def test_compact_script_joins_short_lines_as_words_not_letters(self) -> None:
        source = ('local n = 5\nif n == 5 then -- five\n\n\treturn\n\t\tn - 1;\nend\nlocal t = { -- list\n'
                  '\t"a",\n\t"b" };\n')
        self.assertEqual(install.installed_lua(source, compact=True),
                         'local n=5 if n==5 then return n - 1;end local t={"a","b"};\n')
        # No line grows past the limit, a longer one stays by itself, and
        # nothing is added to a script that ends without a line end.
        words = "\n".join(["f(" + "x" * 50 + ")"] * 5 + ["g(" + "y" * 200 + ")"] + ["h()"] * 2)
        packed = install.installed_lua(words, compact=True)
        self.assertEqual([len(line) for line in packed.split("\n")], [106, 106, 53, 203, 6])
        self.assertEqual(packed.replace("\n", ""), words.replace("\n", ""))

    def test_compact_script_drops_only_semicolons_that_end_a_statement(self) -> None:
        for source, want in (
            ("f(); end", "f()end"), ("a[1] = b[2]; local c", "a[1]=b[2]local c"), ("f();\nreturn", "f()return"),
            # A space would have to take its place, or a name could follow in a table.
            ("x = nil; end", "x=nil;end"), ("t = { f(); g() }", "t={f();g()}"), ("f(); endless = 1", "f();endless=1"),
            # Before '(' it keeps two statements apart. In a string it is text.
            ("f(); (g or h)()", "f();(g or h)()"), ('x = "f();end"', 'x="f();end"'), ("x = 'f();end'", "x='f();end'"),
        ):
            with self.subTest(source=source):
                self.assertEqual(install.installed_lua(source, compact=True), want)
        # At the end of a line that takes no more.
        long = "x = " + "y" * 116 + ";\n"
        self.assertEqual(install.installed_lua(long + "return x", compact=True), "x=" + "y" * 116 + "\nreturn x")
        self.assertEqual(install.installed_lua(long + "z = 1", compact=True), "x=" + "y" * 116 + ";\nz=1")

    def test_single_player_body_leaves_room_for_crlf(self) -> None:
        self.assertEqual(install.agent_body(), solo.body())
        self.assertLess(len(solo.body().replace("\n", "\r\n").encode("utf-8")) + self.PRELUDE_ALLOWANCE,
                        install.LUA_SIZE_KNOWN_GOOD - self.HEADROOM)

    def test_script_on_disk_has_the_exact_bytes_checked_for_size(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "seat.lua"
            script = 'local seat = "São Paulo"\nreturn seat\n'
            install._write_script(path, script)
            self.assertEqual(path.read_bytes(), script.encode("utf-8"))

    @staticmethod
    def _without_lines(chunk: bytes) -> tuple[list[bytes], list[bytes]]:
        """What a compiled Lua 5.1 chunk holds besides line numbers: instructions, constants,
        inner functions and the reach of each local variable, and then the names of the
        local variables, in order."""
        kept, names, at = [], [], 12
        # Lua 5.1 stores string lengths as size_t. A 32-bit Lua can run on 64-bit Windows.
        size_t = chunk[8]
        assert size_t in (4, 8)

        def take(size: int) -> bytes:
            nonlocal at
            assert at + size <= len(chunk), "truncated Lua 5.1 chunk"
            at += size
            return chunk[at - size:at]

        def number() -> int:
            return int.from_bytes(take(4), "little")

        def text() -> bytes:
            return take(int.from_bytes(take(size_t), "little"))

        def function() -> None:
            text(), take(8)  # the source's name, the first and the last line
            kept.append(take(4))
            kept.append(take(4 * number()))
            for _ in range(number()):
                kind = take(1)
                kept.append(kind + (text() if kind == b"\4" else take({0: 0, 1: 1, 3: 8}[kind[0]])))
            for _ in range(number()):
                function()
            take(4 * number())  # a line for each instruction
            for _ in range(number()):
                names.append(text())
                kept.append(take(8))
            for _ in range(number()):
                names.append(text())

        function()
        assert at == len(chunk), "read a Lua 5.1 chunk wrongly"
        return kept, names

    def test_chunk_string_sizes_follow_the_lua_build(self):
        # A single RETURN, no constants or nested functions and one named local.
        instruction = b"\x1e\x00\x80\x00"
        zero, one = bytes(4), (1).to_bytes(4, "little")
        for width in (4, 8):
            with self.subTest(size_t=width):
                header = b"\x1bLua\x51\x00\x01\x04" + bytes([width, 4, 8, 0])
                prefix = bytes(width) + zero * 2 + bytes([0, 0, 2, 2])
                code = one + instruction + zero * 3
                debug = one + (2).to_bytes(width, "little") + b"x\0" + zero + one + zero
                kept, names = self._without_lines(header + prefix + code + debug)
                self.assertEqual(kept, [prefix[-4:], instruction, zero + one])
                self.assertEqual(names, [b"x\0"])

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_single_player_body_compiles_identically(self) -> None:
        import subprocess

        def compile_body(text):
            # stdout in text mode adds a carriage return before 0x0a on Windows.
            # A single added byte can corrupt every subsequent size in the chunk.
            program = '''
local code = assert(loadstring(io.read("*a"), "@CivvisSoloBody.lua"))
local out = assert(io.open("body.luac", "wb"))
assert(out:write(string.dump(code)))
assert(out:close())
'''
            with tempfile.TemporaryDirectory() as folder:
                subprocess.run([os.path.abspath(LUA), "-e", program], cwd=folder,
                               input=text.encode("utf-8"), check=True)
                return (Path(folder) / "body.luac").read_bytes()

        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text(encoding="utf-8")
        # The agent's own globals and functions are the one difference in what Lua compiles.
        for ours, place in ((install.agent_globals(source), r"(?<![.:\w])Civvis\w+"),
                            (install.agent_functions(source), r"(?<=[.:])[A-Za-z_]\w*")):
            own = {old: new for new, old in install.agent_names().items() if old in ours}
            self.assertGreater(len(own), 100)
            source = re.sub(place, lambda found: own.get(found[0], found[0]), source)
        (whole, long), (packed, short) = (self._without_lines(compile_body(text))
                                          for text in (install.installed_lua(source), solo.body()))
        self.assertGreater(len(whole), 10_000)
        self.assertTrue(packed == whole, "compacting the Single Player body changed Lua instructions")
        # Each local variable has its own name again when the short ones are looked up.
        names = {new.encode(): old.encode() for new, old in install.agent_names().items()}
        self.assertGreater(len(names), 100)
        self.assertEqual([names.get(name[:-1], name[:-1]) for name in short], [name[:-1] for name in long])
        changed = compile_body(solo.body().replace("return true", "return false", 1))
        self.assertFalse(self._without_lines(changed)[0] == whole, "the comparison sees one instruction")

    def test_a_separator_inside_a_string_does_not_start_a_lua_line(self) -> None:
        source = '\tlocal label = "first\u2028  second\f-- third"\n'
        self.assertEqual(install.installed_lua(source), source[1:])

    def test_a_trailing_comment_and_a_string_with_dashes_survive(self) -> None:
        source = 'local a = 1 -- kept\n-- dropped\n\nlocal b = "--not a comment"\n'
        self.assertEqual(install.installed_lua(source),
                         'local a = 1 -- kept\nlocal b = "--not a comment"\n')

    def test_a_file_with_a_long_bracket_is_left_whole(self) -> None:
        source = "\tlocal s = [[\n  -- inside a long string\n]]\n-- comment\n"
        self.assertEqual(install.installed_lua(source), source)

    def test_a_file_with_a_backslash_continued_string_is_left_whole(self) -> None:
        source = '\tlocal s = "first\\\n  -- part of the string"\n-- comment\n'
        self.assertEqual(install.installed_lua(source), source)

    def test_a_whitespace_escape_can_continue_a_string(self) -> None:
        source = '\tlocal s = "first\\z\n   -- still part of the string"\n'
        self.assertEqual(install.installed_lua(source), source)

    def test_the_installer_refuses_a_script_above_the_known_good_size(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            mod = Path(tmp) / "mod"
            mod.mkdir()
            big = 'local x="' + "a" * install.LUA_SIZE_KNOWN_GOOD + '"\n'
            (mod / "CivvisControlAgent.lua").write_text(big)
            with patch.object(install, "MOD_SOURCE", mod), \
                    patch.object(install, "check_syntax", return_value=None):
                with self.assertRaises(SystemExit) as raised:
                    install._write_mod(Path(tmp) / "out", {})
            self.assertIn("known to load", str(raised.exception))


class ProtectedInstallTest(unittest.TestCase):
    def test_hud_heartbeat_is_installed_configured_and_connected(self) -> None:
        import xml.etree.ElementTree as ET

        tree = ET.parse(install.MOD_SOURCE / "CivvisControl.modinfo")
        name = "CivvisControlHeartbeat.lua"
        self.assertIn(name, install.SCRIPTS)
        self.assertIn(name, [n.text for n in tree.findall("./Files/File")])
        self.assertIn(name, [n.text for n in tree.findall("./InGameActions/ImportFiles/File")])
        actions = tree.findall("./InGameActions/ReplaceUIScript/Properties")
        self.assertTrue(any(n.findtext("LuaContext") == "TopPanel"
                            and n.findtext("LuaReplace") == name
                            and int(n.findtext("LoadOrder", "0")) > 0 for n in actions))
        references = {n.get("id").lower() for n in tree.findall("./References/Mod")}
        self.assertTrue({"1b28771a-c749-434b-9053-d1380c553de9",
                         "4873eb62-8ccc-4574-b784-dda455e74e68"} <= references)
        with tempfile.TemporaryDirectory() as tmp, patch.object(install, "check_syntax", return_value=None):
            install._write_mod(Path(tmp), {"Play": True, "CivvisDecides": True})
            deployed = (Path(tmp) / name).read_text()
            self.assertTrue(deployed.startswith(install.prelude({"Play": True, "CivvisDecides": True})))
        agent = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("LuaEvents.CivvisControlPulse.Add(CivvisSeat.gate(CivvisQueue.onUiPulse))", agent)

    def test_city_export_preserves_great_works_citizens_yields_and_progress(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("local function exportState", 1)[1].split(
            "local units = {};", 1
        )[0]

        self.assertIn("citizens:IsPlotWorked(px, py)", exporter)
        self.assertIn("plot:GetWorkerCount()", exporter)
        self.assertIn("blds:GetGreatWorkInSlot", exporter)
        self.assertIn("Game.GetGreatWorkDataFromIndex", exporter)
        self.assertIn("city:GetYield(YieldTypes.SCIENCE)", exporter)
        self.assertIn(
            "local prodProgress, prodCost = productionProgress(city, queue)", exporter
        )
        self.assertIn("production_progress = prodProgress", exporter)
        self.assertIn("production_cost = prodCost", exporter)

    def test_unit_activity_export_names_every_stock_enum(self) -> None:
        """A known Civ6 activity must never cross as its numeric hash.

        The shipped UnitActivities.artdef contains more than the four states
        the exporter originally named. In particular, sentry frames were
        crossing as -793848223, which made the mirror describe a real
        defensive action as an unknown activity. Keep the complete stock enum
        list in the source-level install test so a future addition cannot
        silently restore that mismatch.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        activity = source.split("-- Activity:", 1)[1].split("-- Spy:", 1)[0]

        for label in (
            "SLEEP",
            "HOLD",
            "OPERATION",
            "AWAKE",
            "HEAL",
            "SENTRY",
            "INTERCEPT",
            "NO_ACTIVITY",
            "BUILD",
            "DIG",
            "CUT",
            "REPAIR",
            "SPREAD_RELIGION",
            "LAUNCH_INQUISITION",
            "EVANGELIZE_BELIEF",
            "EXCAVATE",
            "DESIGNATE_PARK",
            "FOUND_RELIGION",
        ):
            self.assertIn(f'"{label}"', activity)
        self.assertIn("ActivityTypes.NO_ACTIVITY", activity)
        self.assertIn("if enum ~= nil and enum == kind", activity)
        self.assertIn("return tostring(kind);", activity)

    def test_state_export_has_fog_safe_public_empire_totals_for_every_major(self) -> None:
        """A standings row needs empire totals even when its cities are unseen.

        The detail loop remains visibility-gated, while this aggregate carries
        no city or unit identity/location. Keep the distinction in the export:
        losing the aggregate makes every fogged rival look like a zero-city
        empire in the player HUD.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("local function exportState", 1)[1]
        rivals = exporter.split("-- Rivals:", 1)[1].split(
            "-- Met city-states", 1
        )[0]
        rival_record = rivals.split("rivals[#rivals + 1] = {", 1)[1]

        self.assertIn("local function publicEmpireStats(subject, suzerainCounts)", exporter)
        self.assertIn("city:GetYield(YieldTypes.FOOD)", exporter)
        self.assertIn("city:GetYield(YieldTypes.PRODUCTION)", exporter)
        self.assertIn("weapons:GetWeaponCount(definition.Index)", exporter)
        self.assertIn("local function publicSuzerainCounts()", exporter)
        self.assertIn("public_stats = publicStats,", exporter)
        self.assertIn("public_stats = otherPublicStats,", rivals)
        self.assertIn("government = try(function()", rival_record)
        self.assertIn("culture:GetCurrentGovernment()", rival_record)
        self.assertIn("Game.GetEras():HasDarkAge(otherId)", rival_record)
        self.assertIn("Game.GetEras():HasGoldenAge(otherId)", rival_record)
        self.assertIn("Game.GetEras():HasHeroicGoldenAge(otherId)", rival_record)
        self.assertLess(
            rivals.index("local otherPublicStats = publicEmpireStats(other, suzerainCounts);"),
            rivals.index("for _, city in other:GetCities():Members() do"),
        )
        self.assertIn("local seen = plotRevealed(pid, cx, cy);", rivals)

    def test_state_export_keeps_rival_spies_private_on_visible_city_tiles(self) -> None:
        """A visible tile must not disclose a rival's covert agent."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("local function exportState", 1)[1]
        rivals = exporter.split("-- Rivals:", 1)[1].split(
            "-- Met city-states", 1
        )[0]
        their_units = rivals.split("local theirUnits = {};", 1)[1].split(
            "rivals[#rivals + 1] = {", 1
        )[0]
        gate = 'if name == "UNIT_SPY" or name == "?" then return; end'

        self.assertIn("local name = unitTypeName(unit);", their_units)
        sight = "local seen, ux, uy = CivvisUnitVisible(pid, unit);"
        self.assertLess(their_units.index(gate), their_units.index(sight))
        self.assertLess(their_units.index(sight), their_units.index("if seen then"))
        self.assertLess(their_units.index("if seen then"), their_units.index("theirUnits[#theirUnits + 1]"))
        self.assertIn("x = ux, y = uy, kind = name", their_units)

    def test_state_export_keeps_completed_strategic_projects_out_of_city_queues(self) -> None:
        """A fresh mirror needs player history, not just the current queue.

        Firaxis removes a completed Manhattan Project from every city's queue,
        but keeps it in PlayerStats. The exact counter is also what the shipped
        World Rankings screen uses for completed science milestones. Pin the
        narrow strategic whitelist so repeatable district projects can never be
        mistaken for a completed science-victory stage.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("local function exportState", 1)[1]

        self.assertIn("local scienceProjects = {};", exporter)
        self.assertIn("playerStats:GetNumProjectsAdvanced(project.Index)", exporter)
        self.assertIn("science_projects = scienceProjects,", exporter)
        self.assertIn("playerStats:GetScienceVictoryPoints();", exporter)
        self.assertIn("playerStats:GetScienceVictoryPointsPerTurn();", exporter)
        self.assertIn("playerStats:GetScienceVictoryPointsTotalNeeded();", exporter)
        self.assertIn("science_victory_points = scienceVictoryPoints,", exporter)
        self.assertIn(
            "science_victory_points_per_turn = scienceVictoryPointsPerTurn,", exporter
        )
        self.assertIn(
            "science_victory_points_needed = scienceVictoryPointsNeeded,", exporter
        )
        for project in (
            "PROJECT_MANHATTAN_PROJECT",
            "PROJECT_OPERATION_IVY",
            "PROJECT_LAUNCH_EARTH_SATELLITE",
            "PROJECT_LAUNCH_MOON_LANDING",
            "PROJECT_LAUNCH_MARS_REACTOR",
            "PROJECT_LAUNCH_MARS_HABITATION",
            "PROJECT_LAUNCH_MARS_HYDROPONICS",
            "PROJECT_LAUNCH_MARS_BASE",
            "PROJECT_LAUNCH_EXOPLANET_EXPEDITION",
        ):
            self.assertIn(project, exporter)

        self.assertNotIn(
            "for row in GameInfo.Projects()",
            exporter,
            "walking every project would count repeatable district conversions as milestones",
        )

    def test_purchase_actuator_preserves_faith_formation_and_district_placement(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        self.assertIn('kind == "purchase_faith"', source)
        self.assertIn('kind == "purchase_faith" and "YIELD_FAITH" or "YIELD_GOLD"', source)
        self.assertIn("MilitaryFormationTypes.CORPS_MILITARY_FORMATION", source)
        self.assertIn("MilitaryFormationTypes.ARMY_MILITARY_FORMATION", source)
        self.assertIn(
            "formationForCost = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION",
            source,
        )
        self.assertNotIn(
            "params[CityCommandTypes.PARAM_MILITARY_FORMATION_TYPE] =\n"
            "\t\t\t\t\tMilitaryFormationTypes.STANDARD_MILITARY_FORMATION",
            source,
        )
        self.assertIn("params[CityOperationTypes.PARAM_X] = x", source)
        self.assertIn("params[CityOperationTypes.PARAM_Y] = y", source)
        self.assertIn("results[CityCommandResults.FAILURE_REASONS]", source)
        self.assertIn("reasons = reasons", source)

    def test_upgrade_refusal_uses_the_unit_panels_current_turn_probe(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        diagnostic = source.split("local function upgradeUnit(unit)", 1)[1].split(
            "return nil;", 1
        )[0]
        self.assertIn(
            'unit, CMD["UNITCOMMAND_UPGRADE"], false, true', diagnostic
        )
        self.assertNotIn(
            'unit, CMD["UNITCOMMAND_UPGRADE"], true, true', diagnostic
        )

    def test_every_unit_refusal_asks_the_engine_through_one_helper(self) -> None:
        """The `CanStartOperation` signature has been guessed wrong twice.

        Each time, the results table came back empty and every refusal the
        project recorded said `can_start=false` with no reasons — the one thing
        the event exists to report. The details that matter are the BOOLEAN
        fourth argument, `OperationResultsTypes.ALL` as the fifth (not `true`),
        and reasons under `UnitOperationResults.FAILURE_REASONS` rather than at
        the top level. Pin all three, in one helper, so a third guess cannot
        quietly reintroduce a silent refusal ledger.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        self.assertIn("local function refusalReason(unit, operation, params)", source)
        self.assertIn("results[UnitOperationResults.FAILURE_REASONS]", source)

        # ⚠ THE SIGNATURE HAS NOW BEEN GUESSED WRONG THREE TIMES. The third
        # guess put `params` in the PLOTS slot and `false` in the PARAMS slot,
        # which throws — and the first live run on that build read
        # `why: "unknown"` six times out of six. `canOperate` proves the hash
        # form takes params fourth; the shipped FOUND_CITY form takes a boolean
        # there. So both are tried and each names itself, and the broken shape
        # must never come back.
        self.assertIn("unit, operation, nil, params or {},", source)
        self.assertIn("unit, operation, nil, false, OperationResultsTypes.ALL);", source)
        # Matched against the CALL, not the comment above it, which quotes the
        # broken shape on purpose so the next reader knows what not to write.
        self.assertNotIn(
            "UnitManager.CanStartOperation(\n\t\t\t\t\tunit, operation, params, false,",
            source,
        )
        self.assertIn('{ form = "p4r", call = function()', source)
        self.assertIn('{ form = "t5r", call = function()', source)

        # A probe that cannot say which call answered is how this went wrong
        # three times, so every outcome carries its provenance and a throw is
        # reported rather than swallowed into a bare "unknown".
        self.assertIn('.. " [" .. attempt.form .. "]"', source)
        self.assertIn('"probe_threw[" .. attempt.form .. "]:"', source)
        self.assertNotIn('local why = "unknown";', source)

        # Both unit refusals go through it, and neither keeps a private copy of
        # the call — a second copy is how the signature drifts.
        self.assertIn(
            "refusalReason(unit, UnitOperationTypes.FOUND_CITY, nil)", source
        )
        self.assertIn(
            "refusalReason(unit, buildOperation,", source
        )
        self.assertIn("canOperate(unit, buildOperation, params)", source)

        # The war-assault fallback must preflight a ranged attack with the
        # target parameters. A parameterless CanStartOperation asks a
        # different question and can discard a legal city shot before the
        # request reaches the host.
        self.assertIn(
            'if operate(unit, OP["UNITOPERATION_RANGE_ATTACK"], params) then',
            source,
        )
        self.assertNotIn(
            'if canOperate(unit, OP["UNITOPERATION_RANGE_ATTACK"])', source
        )

        # Target-specific host refusals need a point-in-time explanation; the
        # aggregate orders refusal is not enough to distinguish LOS from a
        # stale or malformed request.
        self.assertIn('emit("range_attack_refused", {', source)
        self.assertIn(
            'refusalReason(unit, OP["UNITOPERATION_RANGE_ATTACK"], params)',
            source,
        )
        self.assertEqual(
            source.count("UnitManager.CanStartOperation(\n\t\t\t\t\tunit, operation"),
            2,
            "exactly the two shipped forms, both inside the one helper",
        )

        # `improve_refused` is the most numerous refusal in the ledger and named
        # only the tile; it has to carry the cause or the three failures it
        # conflates (unowned ground, stale mirror, a builder that cannot act)
        # stay indistinguishable.
        self.assertIn('want = wanted or "IMPROVE", why = why,', source)

    def test_the_emergency_wall_override_needs_an_enemy_that_is_actually_near(self) -> None:
        """The gate claimed a neighbourhood it never had.

        `cityWarThreat` walks every visible unit of every player we are at war
        with and bounds the distance by nothing, so `nearestEnemy ~= nil` was
        true whenever any enemy was visible anywhere. Measured over eight live
        runs on 2026-08-11: 160 overrides, 94% at zero damage, 70% with the
        nearest enemy five or more tiles away, taking 46 Campus and 13 Library
        builds away from CIVVIS to buy a wall.

        Damage must still override at any distance — that is real evidence — so
        pin both halves, and pin that the threshold reaches the event, because a
        gate whose threshold is not recorded cannot be audited from the ledger.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        self.assertIn("local wallRadius = cfg.EmergencyWallRadius or 3;", source)
        self.assertIn(
            "local immediateThreat = maxWallDamage ~= nil and maxWallDamage <= 0\n"
            "\t\t\tand ((damage ~= nil and damage > 0)\n"
            "\t\t\t\tor (nearestEnemy ~= nil and nearestEnemy <= wallRadius));",
            source,
        )
        self.assertNotIn(
            "or nearestEnemy ~= nil) then",
            source,
            "the unbounded enemy test must not come back",
        )
        self.assertIn("radius = wallRadius,", source)

        # A wall that cannot finish before an already-queued defender is not
        # an emergency defense.  The live Ostia loss at t61 came from replacing
        # a one-turn Archer with Walls requiring four turns; the preserve path
        # must run before the remembered build can replace that Archer.
        self.assertIn(
            'return city:GetBuildQueue():GetTurnsLeft();', source,
        )
        self.assertIn('return GameInfo.Units[current];', source)
        self.assertIn(
            'local finishingDefender = currentTurns >= 0 and currentTurns <= 1',
            source,
        )
        self.assertIn('emit("emergency_defender_preserved", {', source)
        self.assertIn('return true, "finishing_defender_preserved";', source)
        self.assertLess(
            source.index('if not cfg.CivvisDecides and immediateThreat and finishingDefender then'),
            source.index('civvisBuild[cityId] = resolved;'),
            "the finishing defender must be preserved before the next-build memo can replace it",
        )

        play = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('"EmergencyWallRadius": args.emergency_wall_radius,', play)
        self.assertIn('"--emergency-wall-radius", type=int, default=3', play)

    def test_a_refused_promotion_names_what_the_engine_offered(self) -> None:
        """The engine's answer was computed and then discarded.

        `CanStartCommand` already returns `can` and the `PROMOTIONS` list three
        lines above the refusal, and the event recorded neither — 56 refusals
        across the eight live runs of 2026-08-11, each carrying only the name
        that failed. Nothing offered means the unit cannot promote at all and
        CIVVIS should not have asked; others offered means it can, just not into
        the tree named, which is a targeting bug. Opposite fixes, one blank line.

        Names rather than indices, because a bare index in the ledger is the
        exact defect the district refusal had to be repaired for.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        self.assertIn("can_promote = okCan and can or false,", source)
        self.assertIn("offered_promotions = offeredNames,", source)
        self.assertIn("return GameInfo.UnitPromotions[index];", source)
        self.assertIn("(row ~= nil and row.UnitPromotionType) or tostring(index)", source)
        self.assertNotIn(
            'emit("promotion_refused", {\n'
            "\t\t\t\t\tturn = turn, unit = subject, promotion = promotionName,\n"
            "\t\t\t\t});",
            source,
            "the blank refusal must not come back",
        )

    def test_a_refused_placement_names_the_plots_the_engine_offered(self) -> None:
        """`offered` proves a placement is possible here and never says WHERE.

        `productionPlot` asks the engine for every plot it would accept, reads x
        and y off each, and kept only the count. So CIVVIS goes on naming the
        plot the engine refuses: run `civvis-20260811T212652Z` recorded 56
        `build_no_plot` events in 232 turns and **55 were one pair** — a single
        Commercial Hub in one city, with plots offered every time.

        #1571 bounds how often that repeats. Only the coordinates can end it.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        self.assertIn("offeredPlots[#offeredPlots + 1] = { x = px, y = py };", source)
        self.assertIn("offered_plots = offeredPlots,", source)

        # ⚠ Capped: this rides in an event on every refusal and a large city can
        # offer many plots.
        self.assertIn("if #offeredPlots < (cfg.OfferedPlotsReported or 8) then", source)

        # Both placement callers must carry the engine's authoritative candidates.
        # A wonder used to discard the third return, leaving a valid host site
        # visible only as a count and suppressing its Great Engineer path.
        self.assertIn("local where, offered, offeredPlots = productionPlot(city,", source)
        self.assertIn("where, offered, offeredPlots = productionPlot(city,", source)
        wonder = source[source.index('building = row.Type or tostring(row.Hash),') :][:1200]
        self.assertIn("offered_plots = offeredPlots,", wonder)

    def test_a_refused_build_records_the_turn_it_happened(self) -> None:
        """⚠⚠⚠ Without a turn, every filter on this event is a no-op.

        `buildParams` is a top-level function taking no turn, so `build_no_plot`
        never carried one — and two readers silently depended on it.
        `refused_no_plot_through`'s replay bound (`event.turn > limit`) read the
        missing field as 0 and excluded nothing, and #1571's staleness window
        read it as 0 too, making every refusal look ancient and blocking
        NOTHING.

        Measured on `civvis-20260811T230324Z`, the first run carrying #1571: 40
        `build_no_plot` events in 131 turns, **zero** with a turn, and one Campus
        asked for forty times — the exact loop the TTL was meant to bound.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        # Both emits — a wonder and a district come through the same event under
        # different keys, and only one of them having a turn is the same defect.
        district = source[source.index('district = row.Type or tostring(row.Hash),'):][:1400]
        self.assertIn("Game.GetCurrentGameTurn(); end, -1),", district)
        wonder = source[source.index('building = row.Type or tostring(row.Hash),'):][:600]
        self.assertIn("Game.GetCurrentGameTurn(); end, -1),", wonder)

    def test_military_emergency_popup_uses_firaxis_pass_path(self) -> None:
        modinfo = (install.MOD_SOURCE / "CivvisControl.modinfo").read_text()
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()

        self.assertIn(
            '<LuaContext>WorldCongressPopup</LuaContext>',
            modinfo,
        )
        self.assertIn('NAME == "WorldCongressPopup"', closer)
        self.assertIn('type(OnPass) == "function"', closer)
        self.assertIn("OnPass();", closer)

    def test_wonder_completion_popup_is_registered_and_uses_firaxis_close(self) -> None:
        """A completed wonder must release its exclusive popup lock unattended."""
        modinfo = (install.MOD_SOURCE / "CivvisControl.modinfo").read_text()
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()

        self.assertIn(
            '<LuaContext>WonderBuiltPopup</LuaContext>',
            modinfo,
        )
        # Anchor at the ladder rather than the clock declaration above it; the
        # stale-diplomacy guard also has an intentional `return false`.
        wonder = closer.split("local function endScreen(attempt)", 1)[1].split(
            'if NAME == "InGamePopup"', 1
        )[0]
        # WonderBuiltPopup.lua's own OnClose drains queued wonders and unlocks
        # the exclusive popup manager; Close is the defensive fallback if a
        # future game build omits that wrapper.
        self.assertIn('type(OnClose) == "function"', wonder)
        self.assertIn("OnClose();", wonder)
        self.assertIn('type(Close) == "function"', wonder)
        self.assertIn("Close();", wonder)

    def test_wonder_completion_wins_and_chains_known_ui_replacement(self) -> None:
        """A later UI mod must not replace the wonder closer or its audio."""
        modinfo = (install.MOD_SOURCE / "CivvisControl.modinfo").read_text()
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()

        self.assertIn(
            '805cc499-c534-4e0a-bdce-32fb3c53ba38',
            modinfo,
        )
        action = modinfo.split(
            '<ReplaceUIScript id="CivvisControlAutoCloseWonderBuilt">', 1
        )[1].split("</ReplaceUIScript>", 1)[0]
        self.assertIn("<LoadOrder>100000</LoadOrder>", action)
        self.assertIn(
            'WonderBuiltPopup = "Suk_WonderBuiltPopup"',
            closer,
        )

        # The known replacement includes the Firaxis script and must be loaded
        # before haveScreen() checks for OnClose/Close. Keep this assertion
        # textual because Lua's UI globals do not exist in the Python suite.
        chain_at = closer.index('WonderBuiltPopup = "Suk_WonderBuiltPopup"')
        include_at = closer.index("if CHAINED[NAME] then")
        self.assertLess(chain_at, include_at)

    def test_wonder_completion_waits_for_animation_before_minimizing(self) -> None:
        """A short generic clock must not cut off the stock wonder reveal."""
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()

        self.assertIn("local WONDER_MIN_SECONDS = 1.0;", closer)
        self.assertIn(
            "local WONDER_ANIMATION_TIMEOUT_SECONDS = 8.0;",
            closer,
        )
        self.assertIn(
            'if NAME == "WonderBuiltPopup" then\n\tSECONDS = math.max(SECONDS, WONDER_MIN_SECONDS);\nend',
            closer,
        )
        for control in ("HeaderAlpha", "HeaderSlide", "QuoteAlpha", "QuoteSlide"):
            self.assertIn(f"Controls.{control}", closer)
        self.assertIn("animation:IsStopped()", closer)
        self.assertIn('report("autoclose_wait_animation"', closer)
        self.assertIn('"animation_ready"', closer)
        self.assertIn('"animation_timeout"', closer)
        self.assertIn("if shown < WONDER_ANIMATION_TIMEOUT_SECONDS then", closer)
        self.assertIn("remaining = DIALOGUE_READY_RETRY_SECONDS;", closer)

        wait_at = closer.index("local wonderAnimationReadyAtClose = true;")
        close_at = closer.index("local upFor = shown;", wait_at)
        self.assertLess(wait_at, close_at)

    def test_between_turns_congress_uses_the_complete_firaxis_hide_path(self) -> None:
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()
        congress = closer.split('NAME == "WorldCongressBetweenTurns"', 1)[1].split(
            "return true;", 1
        )[0]

        self.assertIn('type(OnHide) == "function"', congress)
        self.assertIn("OnHide();", congress)
        self.assertNotIn("ReleaseEventLock();", congress)

    def test_unattended_leader_screen_survives_quick_deals_without_rival_seats(self) -> None:
        import xml.etree.ElementTree as ET

        for config, raised in [
            ({"Play": True, "CivvisDecides": True}, True),
            ({"Play": True, "CivvisDecides": True, "SoloSeats": [2]}, True),
            ({"Play": True, "CivvisDecides": True, "Hotseat": True, "HotseatSeats": [1]}, True),
            ({"Play": True, "CivvisDecides": True, "Hotseat": True}, False),
            ({"Play": True, "CivvisDecides": False}, False),
            ({"Play": False, "CivvisDecides": True}, False),
        ]:
            with self.subTest(config=config), tempfile.TemporaryDirectory() as folder:
                target = Path(folder)
                install._write_mod(target, config)
                manifest = ET.parse(target / "CivvisControl.modinfo")
                screens = manifest.findall("InGameActions/ReplaceUIScript/Properties")
                leader, = [row for row in screens if row.findtext("LuaContext") == "DiplomacyActionView"]
                self.assertEqual(leader.findtext("LuaReplace"), "CivvisControlAutoClose.lua")
                orders = [int(node.text) for node in leader.findall("LoadOrder")]
                self.assertEqual(orders, [install.HOTSEAT_LOAD_ORDER] if raised else [])
                if raised:
                    self.assertGreater(orders[0], 99999)
                    self.assertIn('include("diplomacyactionview_qd")',
                                  (target / "CivvisControlAutoClose.lua").read_text())

    def test_diplomacy_popups_escalate_on_the_quick_clock(self) -> None:
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()

        self.assertIn('NAME == "DiplomacyActionView"', closer)
        self.assertIn('NAME == "DiplomacyDealView"', closer)
        self.assertIn("tonumber(cfg.DialogueSeconds) or 0.25", closer)
        self.assertIn("DESKTOP_AFTER = 4", closer)
        self.assertIn('report("autoclose_desktop"', closer)

    def test_stale_diplomacy_contexts_use_a_sessionless_native_visibility_fallback(self) -> None:
        """A visible, uninitialized Firaxis context must not trap a run."""
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()
        fallback = closer.split("local function closeStaleDiplomacyContext()", 1)[1].split(
            "-- InGamePopup is the one context", 1
        )[0]

        for context in ("DiplomacyActionView", "DiplomacyDealView"):
            self.assertIn(f'NAME ~= "{context}"', fallback)
        self.assertIn("ms_ActiveSessionID ~= nil", fallback)
        self.assertIn("DiplomacyManager.FindOpenSessionID", fallback)
        self.assertIn("ContextPtr:IsHidden()", fallback)
        self.assertIn("ContextPtr:SetHide(true)", fallback)
        self.assertIn('report("autoclose_stale_hide"', fallback)

        # The helper must run before the deal refusal ladder; otherwise a
        # successful-but-no-op OnRefuseDeal pcall can return first forever.
        self.assertLess(
            closer.index("if closeStaleDiplomacyContext() then return true; end"),
            closer.index("if type(OnRefuseDeal) == \"function\""),
        )

    def test_spy_popups_clear_through_their_shipped_paths(self) -> None:
        """Spy overlays must disappear without leaving an end-turn decision behind."""
        modinfo = (install.MOD_SOURCE / "CivvisControl.modinfo").read_text()
        closer = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()

        for context in ("EspionagePopup", "EspionageEscape"):
            self.assertIn(f"<LuaContext>{context}</LuaContext>", modinfo)

        briefing = closer.split('if NAME == "EspionagePopup"', 1)[1].split(
            "return true;", 1
        )[0]
        self.assertIn('type(OnCancel) == "function"', briefing)
        self.assertIn("OnCancel();", briefing)

        escape = closer.split('if NAME == "EspionageEscape"', 1)[1].split(
            "return true;", 1
        )[0]
        self.assertIn('type(OnButton4) == "function"', escape)
        self.assertIn("OnButton4();", escape)
        self.assertIn('or type(OnButton4) == "function"', closer)

        # Treat these full-screen choices like dialogue: on a normal run they
        # close within 0.25s, while the ladder's 0.05s announcement setting
        # remains even faster.
        quick_clock = closer.split('if NAME == "DiplomacyActionView"', 1)[1].split(
            "end\nif SECONDS < 0", 1
        )[0]
        self.assertIn('NAME == "EspionagePopup"', quick_clock)
        self.assertIn('NAME == "EspionageEscape"', quick_clock)

    def test_governors_export_exact_state_and_use_stock_operation_indices(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("-- Governor Titles", 1)[1].split('emit("state"', 1)[0]
        actuator = source.split('if kind == "governor_appoint"', 1)[1].split(
            'if kind == "war"', 1
        )[0]

        self.assertIn("governors:GetGovernorList()", exporter)
        self.assertIn("governors:GetGovernorPoints()", exporter)
        self.assertIn("governors:GetGovernorPointsSpent()", exporter)
        self.assertIn("governor:GetAssignedCity()", exporter)
        self.assertIn("governor:HasPromotion(promotion.Hash)", exporter)
        self.assertIn("governor:IsEstablished()", exporter)
        self.assertIn("governor:GetNeutralizedTurns()", exporter)
        self.assertIn(
            "params[PlayerOperations.PARAM_GOVERNOR_TYPE] = governor.Index", actuator
        )
        self.assertIn(
            "params[PlayerOperations.PARAM_GOVERNOR_PROMOTION_TYPE] = promotion.Index",
            actuator,
        )
        self.assertIn("params[PlayerOperations.PARAM_PLAYER_ONE] = cityOwner", source)
        self.assertIn("GovernorAppointed = onGovernorAppointed", source)
        self.assertNotIn("params[govParam] = row.Hash", source)
        self.assertIn("params[govParam] = row.Index", source)
        self.assertIn("params[playerParam] = pid", source)

    def test_district_export_distinguishes_foundations_from_completed_districts(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("-- ★★★★★ AND WHAT IT HAS DISTRICTED", 1)[1].split(
            "-- ★★★★★ WHOSE RELIGION", 1
        )[0]

        self.assertIn("district:GetX()", exporter)
        self.assertIn("district:GetY()", exporter)
        self.assertIn("district:IsComplete()", exporter)
        self.assertIn("complete = districtComplete[", exporter)

    def test_district_pillage_uses_firaxis_city_district_api(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("cityDistricts:IsPillaged(dtype, plotIndex)", source)
        self.assertNotIn("plot:IsDistrictPillaged()", source)

    def test_production_resumes_placed_district_without_replacing_its_plot(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        builder = source.split("local function buildParams", 1)[1].split(
            "-- What each city was last told to build", 1
        )[0]

        self.assertIn("city:GetBuildQueue():HasBeenPlaced(row.Hash)", builder)
        self.assertIn("if not alreadyPlaced then", builder)
        self.assertIn("if not alreadyPlaced and where == nil then", builder)

    def test_controller_uses_real_project_and_great_person_command_ids(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertNotIn('"PROJECT_CAMPUS_RESEARCH_GRANT"', source)
        self.assertIn('"PROJECT_ENHANCE_DISTRICT_CAMPUS"', source)
        self.assertIn('"UNITCOMMAND_ACTIVATE_GREAT_PERSON"', source)
        self.assertIn("GetActivationHighlightPlots()", source)
        self.assertGreaterEqual(
            source.count("ActionRequiresMissingBuildingType"),
            2,
            "physical Great People and live offers both carry the negative building gate",
        )
        self.assertGreaterEqual(
            source.count("ActionRequiresCityGreatWorkObjectType"),
            2,
            "physical Great People and live offers both carry the exact work gate",
        )

    def test_controller_retires_a_unit_civvis_asks_it_to_delete(self) -> None:
        # The bridge retires the founded zero-charge Prophet (a ghost that
        # otherwise blocks its hex for the rest of the game) with a `DELETE`
        # verb; the mod must gate it through CanStartCommand and name a refusal.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn('if verb == "DELETE" then', source)
        delete_block = source.split('if verb == "DELETE" then', 1)[1].split('if verb == "ENTER_FORMATION" then', 1)[0]
        # Through the shipped UnitPanel's own gate (`loose`), not the strict form:
        # that form refused every DELETE ever asked (495 across three runs, zero
        # retirements) and the founded Prophet stood on its hex all game.
        self.assertIn(
            'local deleted, why = commandUnit(unit, CMD["UNITCOMMAND_DELETE"], true)',
            delete_block,
        )
        self.assertNotIn('commandUnit(unit, CMD["UNITCOMMAND_DELETE"])\n', delete_block)
        self.assertIn('emit("delete_refused"', delete_block)
        self.assertIn("why = why", delete_block)
        self.assertIn('action = "retired_by_civvis"', delete_block)
        helper = source.split("local function commandUnit(unit, hash, loose)", 1)[1].split("\nend\n", 1)[0]
        # The loose form is the one UnitPanel.lua gates its Delete button on;
        # then RequestCommand outright, exactly as OnDeleteUnit does. The strict
        # form stays the default for every other command.
        self.assertIn("UnitManager.CanStartCommand(unit, hash, true)", helper)
        self.assertIn("UnitManager.CanStartCommand(unit, hash, false, true)", helper)
        self.assertIn("UnitManager.RequestCommand(unit, hash)", helper)
        # And a refusal names its reason through the results table.
        self.assertIn("UnitCommandResults.FAILURE_REASONS", helper)
        # The Prophet branch of the Great Person routine retires through the same gate.
        self.assertIn('and commandUnit(unit, CMD["UNITCOMMAND_DELETE"], true) then', source)

    def test_civvis_envoy_orders_place_one_token_through_a_fresh_handle(self) -> None:
        # The bridge translates CIVVIS's SendEnvoy into an `envoy` order once
        # `envoys_free` is mirrored; the mod places exactly one token per order
        # through the shipped CityStates.lua accessors, reads every handle fresh
        # inside the order, and never writes the prompt-clearing flag — the
        # stale-handle write is the one defect the old lane's crash was pinned on.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn('if kind == "envoy" then', source)
        handler = source.split('if kind == "envoy" then', 1)[1].split("\n\t-- ★★★★★ CIVVIS'S OWN POLICY", 1)[0]
        self.assertIn("PlayerOperations.GIVE_INFLUENCE_TOKEN", handler)
        self.assertIn("PlayerOperations.PARAM_PLAYER_ONE", handler)
        self.assertIn("player:GetInfluence()", handler)
        self.assertIn("influence:GetTokensToGive()", handler)
        self.assertIn("influence:CanGiveInfluence()", handler)
        self.assertIn("influence:CanGiveTokensToPlayer(subject)", handler)
        self.assertIn("UI.RequestPlayerOperation(pid, giveOp, params)", handler)
        # One token per order: no loop over the held count in this arm.
        self.assertNotIn("for _ = 1,", handler)
        # The decision is CIVVIS's — this arm neither chooses a target nor clears the prompt.
        self.assertNotIn("SetGivingTokensConsidered", handler)
        self.assertNotIn("envoySpendOrder", handler)
        self.assertNotIn("cfg.EnvoyEnabled", handler)
        # Issuing-side telemetry only: no same-frame "after" count, which read equal
        # to `held` on every live placement while the tokens were landing; the
        # receiving side is the next export's envoys_free / minors[].envoys.
        self.assertIn('emit("envoy"', handler)
        self.assertIn('source = "civvis"', handler)
        self.assertNotIn("after =", handler)
        self.assertNotIn("player:GetInfluence():GetTokensToGive();", handler)
        # And a refusal names its reason.
        for reason in ("envoy_target_unmapped", "envoy_no_operation", "envoy_none_held", "envoy_cannot_give", "envoy_refused_"):
            self.assertIn(reason, handler)

    def test_civvis_levy_orders_pay_the_host_quote_through_a_fresh_handle(self) -> None:
        # LevyMilitary crosses as a `levy` order once the seat holds a
        # suzerainty; the mod gates on CanLevyMilitary and Firaxis's own cost
        # against the treasury, one LEVY_MILITARY request per order.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn('if kind == "levy" then', source)
        handler = source.split('if kind == "levy" then', 1)[1].split("\n\t-- ★★★★★ CIVVIS'S OWN POLICY", 1)[0]
        self.assertIn("PlayerOperations.LEVY_MILITARY", handler)
        self.assertIn("PlayerOperations.PARAM_PLAYER_ONE", handler)
        self.assertIn("influence:CanLevyMilitary(subject)", handler)
        self.assertIn("influence:GetLevyMilitaryCost(subject)", handler)
        self.assertIn("player:GetTreasury():GetGoldBalance()", handler)
        self.assertIn("UI.RequestPlayerOperation(pid, levyOp, params)", handler)
        self.assertNotIn("SetGivingTokensConsidered", handler)
        self.assertNotIn("cfg.EnvoyLevy", handler)
        self.assertIn('emit("levy"', handler)
        for reason in ("levy_target_unmapped", "levy_no_operation", "levy_refused_", "levy_unaffordable"):
            self.assertIn(reason, handler)

    def test_envoy_spend_records_a_next_frame_host_reconciliation(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        begin = source.split("local function beginTurn", 1)[1].split(
            "if cfg.EnvoyEnabled then", 1
        )[0]
        self.assertIn("local pending = envoyTally.pending", begin)
        self.assertIn("fresh:GetTokensToGive()", begin)
        self.assertIn('emit("envoy_reconcile"', begin)
        self.assertIn("minimum_after", begin)
        self.assertIn("envoyTally.pending = nil", begin)
        spend = source.split('emit("envoy", {', 1)[1].split("if levied ~= nil", 1)[0]
        self.assertIn("envoyTally.pending = { turn = turn", spend)

    def test_trade_route_exports_use_firaxis_own_origin_yield_sum(self) -> None:
        """Fogged destination districts must not make the mirror guess a route."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("local tradeRoutes = {};", 1)[1].split("local queue = try(function()", 1)[0]
        for api in (
            "CalculateOriginYieldsFromPotentialRoute",
            "CalculateOriginYieldsFromPath",
            "CalculateOriginYieldsFromModifiers",
        ):
            self.assertIn(api, exporter)
        # TradeSupport.lua indexes the returned one-based arrays by
        # `yieldIndex`, but `GetInternationalYieldModifier` takes its zero-based
        # YieldTypes index. Keep both sides of that contract explicit.
        self.assertIn("fromRoute[index + 1]", exporter)
        self.assertIn("GetInternationalYieldModifier(index)", exporter)
        self.assertIn("yields = routeYields", exporter)

    def test_a_stuck_screens_retries_walk_the_whole_exit_ladder_again(self) -> None:
        # Two leading games died on the 900 s watchdog under a late first-contact
        # leader scene: after twenty tries every 30 s retry called only the tail
        # rungs, because the failure count was passed as the rung number. The
        # rung cycles; the count still drives the desktop/stuck thresholds; and a
        # diplomacy view reports the mode/session/fade/popup it is stuck in.
        shim = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()
        self.assertIn("local rung = ((closes - 1) % GIVE_UP_AFTER) + 1;", shim)
        self.assertIn("pcall(function() ended = endScreen(rung); end);", shim)
        self.assertNotIn("endScreen(closes)", shim)
        # ⚠⚠⚠ THE DESKTOP ASK MUST REPEAT WHILE THE SCREEN IS STILL UP.
        # It used to latch on a boolean cleared only when the screen went away
        # — which is exactly what a screen needing help does not do. A leader
        # conversation cannot be dismissed blind (Escape does nothing on it, and
        # Escape with nothing to close opens the pause menu), so the desktop side
        # must see the screen; that capture fails transiently, and one such
        # failure ended the run because the ask never came again. Measured
        # 2026-08-29, run civvis-20260829T093602Z: one `autoclose_desktop` for
        # DiplomacyDealView at 4 attempts, "popup capture unavailable" back, and
        # the game sat on a leader screen until the watchdog killed it at t40.
        self.assertIn(
            "if closes >= DESKTOP_AFTER and closes - desktopReportedAt >= DESKTOP_AFTER then",
            shim,
        )
        self.assertIn("desktopReportedAt = closes;", shim)
        # The reset arms it again for the next appearance, and nothing else may
        # make it permanent: the declaration says "Giving up is a BACK-OFF,
        # never a stop". A context update does not tick while hidden, so the
        # fresh-show wrapper is also a reset point.
        self.assertEqual(shim.count("desktopReportedAt = -1;"), 4)
        self.assertNotIn("desktopReported =", shim.replace("desktopReportedAt =", ""))
        self.assertIn("if closes >= GIVE_UP_AFTER then", shim)
        for field in ('"rung":%d', '"mode":%d', '"session":%d', '"fading":%s', '"popup":%s'):
            self.assertIn(field, shim)
        self.assertIn("ms_currentViewMode", shim)
        self.assertIn("ms_ActiveSessionID", shim)
        self.assertIn("Controls.BlackFadeAnim:IsStopped()", shim)

    def test_a_fresh_diplomacy_show_resets_retry_accounting(self) -> None:
        """A hidden context cannot reset itself from its update callback.

        DiplomacyActionView can close asynchronously. Its update stops the
        moment it hides, so observing only ``not isUp()`` carried a previous
        screen's GIVE_UP_AFTER count into the next leader interaction and
        pushed it straight onto the 30-second retry cadence. Wrap the shipped
        lifecycle callback instead of injecting desktop input.
        """
        shim = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()
        reset = shim.split("local function resetShownAttemptState()", 1)[1].split(
            "-- The shipped scripts install `OnShow`", 1
        )[0]
        for field in (
            "showing = false;",
            "remaining = 0;",
            "shown = 0;",
            "closes = 0;",
            "reported = false;",
            "desktopReportedAt = -1;",
        ):
            self.assertIn(field, reset)

        wrapper = shim.split("local shippedOnShow = OnShow;", 1)[1].split(
            "-- ★★★★★ A DEAL SESSION", 1
        )[0]
        self.assertIn('type(shippedOnShow) == "function"', wrapper)
        self.assertIn("ContextPtr:SetShowHandler(function(...)", wrapper)
        self.assertIn("resetShownAttemptState();", wrapper)
        self.assertIn("return shippedOnShow(...);", wrapper)
        self.assertNotIn("dealHold = 0", reset)
        self.assertNotIn("dealForceClose = false", reset)

    def test_the_mod_answers_a_retire_row_with_the_shipped_action(self) -> None:
        # ⚠⚠ A killed game is UNFINISHED, not lost: Civilization VI files no
        # defeat, so `tools/civ6_ladder.py` records nothing and an attempt the
        # operator called on the score rule reads exactly like a crash.
        #
        # The retire itself is one call. The stock
        # `Base/Assets/UI/Menus/InGameTopOptionsMenu.lua` `OnReallyRetire` does
        # `UI.RequestAction(ActionTypes.ACTION_RETIRE)` and nothing else that
        # matters, so there is no pause menu to open and no confirm dialog to
        # find and click blind.
        shim = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("ActionTypes.ACTION_RETIRE", shim)
        self.assertIn("kind = 'retire'", shim)
        # Matched on the RUN alone. The ordinary fetch filters on the exact turn
        # and frame it is reading, so a request made at an unscheduled moment
        # would sit unread until a frame happened to match.
        self.assertNotIn("AND turn = %d\" ..\n\t\t\t\"AND kind = 'retire'", shim)
        # Asked once: `RequestAction` is asynchronous and the tick keeps running.
        self.assertIn("CivvisBoard.retireAsked = true;", shim)
        self.assertIn("if not CivvisBoard.retireAsked", shim)
        # Latched on an existing table rather than a new file-scope local: this
        # main chunk sits at Civ 6's 200-register ceiling.
        self.assertNotIn("local retireAsked", shim)

    def test_the_ui_context_says_it_is_alive_once_a_minute(self) -> None:
        # ⚠⚠ The dominant way a run dies now is a PARKED GAME CORE: the agent
        # reports one blocker, `GameCoreEventPublishComplete` stops firing, and
        # the agent — driven only by that event — never ticks again. In the
        # sample from run civvis-20260829T163259Z, 34 of 35 threads sat in an
        # idle wait and the one exception was a single Metal frame: the game was
        # computing nothing and waiting for input only the controller can give.
        # It ended a game holding 15 cities at 76% of the leader on turn 179.
        #
        # Whether that is recoverable turns on whether the UI thread is still
        # running, and nothing in the log could answer it — this context only
        # ever spoke when a screen was up, so its silence meant nothing either
        # way. `ContextPtr:SetUpdate` runs every frame even while the screen is
        # hidden (which is why `isUp()` is the first thing the tick checks), so
        # a heartbeat here reports for the whole UI context.
        #
        # ⚠ The agent cannot do this itself: a per-frame `SetUpdate` was tried
        # there and does not run in a script-only in-game context.
        shim = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()
        self.assertIn("ui_heartbeat", shim)
        # ⚠ COUNTED IN FRAMES, NOT SECONDS. The first version accumulated
        # `fDTime` to sixty seconds and emitted nothing across a whole game —
        # which read like an answer and was not. Each popup context is only up
        # for a second or two at a time, so a per-context clock can never reach
        # sixty however alive the thread is. Run civvis-20260829T183612Z proved
        # only that: 24 `autoclose_armed`, 81 `autoclose`, 2 desktop
        # escalations, and zero heartbeats.
        self.assertIn("local HEARTBEAT_FRAMES = 600;", shim)
        # ⚠⚠ THE EXPERIMENT IS OVER AND THE ANSWER WAS NO. Run
        # civvis-20260829T194002Z emitted TWO heartbeats across 121 turns, both
        # `"up":true`, both from the one screen actually showing. 600 frames took
        # 5.0s, so the game renders ~120fps; had `SetUpdate` run on hidden
        # contexts, each of the two dozen armed screens would have emitted one
        # every five seconds. So a hidden context does not tick, there is no
        # always-on UI tick, and an in-mod nudge for a parked Game Core has
        # nothing to hang on. Keep the finding beside the code so it is not
        # rebuilt on the same wrong premise.
        self.assertIn("A HIDDEN CONTEXT DOES NOT TICK", shim)
        self.assertIn("civvis-20260829T194002Z", shim)
        self.assertNotIn("HEARTBEAT_SECONDS", shim)
        # Seconds ride along so the two remaining possibilities separate:
        # frames climbing with seconds near zero means the tick runs while
        # hidden but `fDTime` is not meaningful there; no frames at all means
        # `SetUpdate` does not run on a hidden context.
        self.assertIn('"frames":%d,"seconds":%.1f,"up":%s', shim)
        # It must sit BEFORE the not-up early return, or it would only ever
        # report while a popup happened to be showing — exactly the blind spot.
        tick = shim.split("local function tick(fDTime)", 1)[1]
        beat = tick.index("ui_heartbeat")
        notup = tick.index("if not isUp() then")
        self.assertLess(beat, notup,
                        "the heartbeat must run whether or not the screen is up")
        # Incremented per call, so it climbs whenever the tick is reached at all.
        self.assertIn("heartbeatFrames = heartbeatFrames + 1;", shim)

    def test_the_retire_poll_reports_periodically_with_a_real_turn(self) -> None:
        # ⚠⚠ Three abandons in a row wrote the retire row and got no answer,
        # and nothing in the log could separate "the poll never ran" from "it
        # ran and saw nothing". Every explanation was unfalsifiable.
        #
        # Measured 2026-08-30, run civvis-20260830T055337Z: abandoned at t150
        # with `retire_requested: true`, the row present as
        # `150|99000|retire|below_leader_score|990` under a run tag
        # byte-identical to the decider's own rows, and no `retired` event —
        # while the mod was demonstrably alive, emitting `orders` and `turn`
        # for t150.
        shim = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn('emit("retire_poll"', shim)
        # ⚠⚠ ONCE PER GAME ANSWERED THE WRONG QUESTION. The first version
        # latched and reported `retire_poll at turn 1` and nothing more, which
        # proves only that the poll runs at game START. What matters is whether
        # it is still running when the harness writes the row, at turn 150 or
        # later — and a parked Game Core stops publishing, which is exactly what
        # would stop this poll. Periodic reporting separates "the poll stopped
        # when the game parked" from "the poll ran and did not see the row".
        self.assertIn("CivvisBoard.retirePollAt", shim)
        self.assertNotIn("retirePollSeen", shim)
        self.assertIn("pollTurn % 25 == 0", shim)
        # ⚠ `turn` is not in scope this early in the tick, so the value comes
        # from the host. It is computed BEFORE the emit now, because the period
        # test needs it too — so look in the poll arm rather than after the call.
        arm = shim.split("CivvisBoard.retirePollAt", 1)[0][-600:]
        self.assertIn("Game.GetCurrentGameTurn", arm)
        # Scoped to this arm: `{ turn = turn }` is a valid idiom elsewhere in
        # the mod, where `turn` really is in scope.
        emit_call = shim.split('emit("retire_poll"', 1)[1][:60]
        self.assertIn("pollTurn", emit_call)
        self.assertNotIn("turn = turn", emit_call)

    def test_the_congress_outcome_is_reported_once_per_session(self) -> None:
        # Seven diplomatic losses in a day and no record of what each session
        # resolved: the mod now emits `wc_outcome` from the shipped review data
        # (GetReview) once per change of content, with every voter, the
        # emergency results and every civ's DVP; read-only, nothing here votes.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        block = source.split("-- ★★★★ WHAT THE LAST WORLD CONGRESS SESSION DECIDED", 1)[1].split("-- ★★★★ AN EMPIRE WITH NO CITIES IS DEFEATED", 1)[0]
        self.assertIn("wc:GetReview(pid)", block)
        self.assertIn("review.Resolutions", block)
        self.assertIn("review.Discussions", block)
        self.assertIn("r.PlayerSelections", block)
        self.assertIn("prop.PlayerVotes", block)
        self.assertIn("v.PlayerType", block)
        self.assertIn("envoyTally.wc_review_signature", block)
        self.assertIn('emit("wc_outcome"', block)
        self.assertIn("GetDiplomaticVictoryPoints()", block)
        self.assertNotIn("RequestPlayerOperation", block)

    def test_the_congress_ballot_is_cast_from_the_popup_moment(self) -> None:
        # The blocker-time votes never registered (favor never fell, wc_outcome
        # read the core's default `option 1, votes 1` on every resolution); the
        # shim asks the agent to vote from inside the popup right before its
        # OnAccept, through a LuaEvent, and the agent answers with the same voter.
        shim = (install.MOD_SOURCE / "CivvisControlAutoClose.lua").read_text()
        # Both WorldCongressPopup rungs raise it, and the OnPass rung — the one
        # that actually runs for the session popup, since the shipped script
        # defines OnPass as well as OnAccept — raises it before it closes.
        for closer in ("OnPass", "OnAccept"):
            rung = shim.split(f'if NAME == "WorldCongressPopup" and type({closer}) == "function" then', 1)[1].split("return true;", 1)[0]
            self.assertIn("requestCongressBallot()", rung, closer)
            self.assertLess(rung.index("requestCongressBallot()"), rung.index(f"{closer}();"),
                            f"the ballot goes in before {closer}")
        guard = shim.split("local function requestCongressBallot()", 1)[1].split(
            "-- What a click", 1)[0]
        self.assertIn("Game.GetCurrentTurnSegment()", guard)
        self.assertIn('DB.MakeHash("TURNSEG_WORLDCONGRESS_1")', guard)
        self.assertIn('DB.MakeHash("TURNSEG_WORLDCONGRESS_2")', guard)
        self.assertIn("if ok and voting then", guard)
        self.assertIn("LuaEvents.CivvisCongressBallot()", guard)
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        # The popup owns submission. Stage 1 is observable but must not consume
        # the ballot before that callback; the Lua suite exercises the order.
        self.assertIn("local function castBallot(trigger)", source)
        ballot = source.split("local function castBallot(trigger)", 1)[1].split("if not envoyTally.ballot_hooked then", 1)[0]
        self.assertIn("voteWorldCongress(ballotPid, ballotTurn)", ballot)
        self.assertIn("envoyTally.ballot_turn", ballot)
        self.assertIn("favor_before = before", ballot)
        self.assertIn('LuaEvents.CivvisCongressBallot.Add(CivvisSeat.gate(function() castBallot("popup"); end));', source)
        self.assertIn('Events.WorldCongressStage1.Add(function(playerID)', source)
        stage = source.split("Events.WorldCongressStage1.Add(function(playerID)", 1)[1].split("end);", 1)[0]
        self.assertNotIn("castBallot(", stage)
        self.assertIn('why = "awaiting_popup"', stage)
        self.assertIn('emit("wc_ballot_hooked"', source)
        # The blocker path defers to the popup and falls back a cycle later.
        blocker = source.split('if name == "ENDTURN_BLOCKING_WORLD_CONGRESS_SESSION"', 1)[1].split("local parked = UNIT_BLOCKERS[name]", 1)[0]
        self.assertIn("if envoyTally.ballot_turn == turn then", blocker)
        self.assertIn("elseif seen.forfeits >= 2 then", blocker)
        self.assertIn('source = "blocker"', blocker)

    def test_the_state_export_carries_the_emergencies(self) -> None:
        # The leader's +8 in one session came from World Fair / World Games
        # resolving — competitions the seat never entered because nothing said
        # they were running. The state now carries Firaxis's own crisis table.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("local function exportState", 1)[1]
        block = exporter.split("emergencies = try(function()", 1)[1].split("end, nil),", 1)[0]
        self.assertIn("local manager = Game.GetEmergencyManager and Game.GetEmergencyManager()", block)
        self.assertIn("manager:GetEmergencyInfoTable(pid)", block)
        for field in ("crisis.EmergencyType", "crisis.TargetID", "crisis.TurnsLeft",
                      "crisis.HasBegun", "crisis.bSuccess", "crisis.MemberIDs",
                      "crisis.ScoresTables", "crisis.MemberTiers", "crisis.GoalsTable",
                      "crisis.TargetGoalsTable", "crisis.ScoreSourcesTable"):
            self.assertIn(field, block)
        for key in ("turns_left =", "members = members", "scores = scores", "ours = {",
                    "goals = goals", "score_sources = sources"):
            self.assertIn(key, block)
        self.assertNotIn("RequestPlayerOperation", block)

    def test_the_rival_export_carries_victory_progress(self) -> None:
        # Five of the twelve runs the seat was leading on 2026-08-16/17 ended
        # at t229-245 on a rival's culture, technology or diplomatic victory
        # the mirror could not see coming. Every accessor is one the shipped
        # World Rankings screen calls on OTHER players.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        block = source.split("science = try(function() return other:GetTechs()", 1)[1]
        block = block.split("public_stats = otherPublicStats", 1)[0]
        self.assertIn("science_projects = try(function()", block)
        self.assertIn("stats:GetNumProjectsAdvanced(project.Index)", block)
        for project in ("PROJECT_LAUNCH_EARTH_SATELLITE",
                        "PROJECT_LAUNCH_MOON_LANDING",
                        "PROJECT_LAUNCH_MARS_BASE",
                        "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"):
            self.assertIn(project, block)
        # Manhattan and Ivy are strategic programs, not public victory rows.
        self.assertNotIn("PROJECT_MANHATTAN_PROJECT", block)
        self.assertNotIn("PROJECT_OPERATION_IVY", block)
        # World Rankings reports the real post-launch position and acceleration
        # per rival, rather than treating repeatable laser completion counts as
        # a proxy for whether a station is active this turn.
        self.assertIn("science_victory_points = try(function()", block)
        self.assertIn("stats:GetScienceVictoryPoints();", block)
        self.assertIn("science_victory_points_per_turn = try(function()", block)
        self.assertIn("stats:GetScienceVictoryPointsPerTurn();", block)
        self.assertIn("science_victory_points_needed = try(function()", block)
        self.assertIn("stats:GetScienceVictoryPointsTotalNeeded();", block)
        self.assertIn("foreign_tourists = try(function()", block)
        self.assertIn("other:GetCulture():GetTouristsTo();", block)
        self.assertIn("domestic_tourists = try(function()", block)
        self.assertIn("other:GetCulture():GetStaycationers();", block)
        # The engine's own culture-victory clock, read as WorldRankings.lua:1678
        # does (the method may be absent: -1 then).
        self.assertIn("culture_turns_to_victory = try(function()", block)
        self.assertIn("(culture.GetTurnsUntilVictory and culture:GetTurnsUntilVictory()) or -1", block)

    def test_unit_captured_is_registered_and_names_the_captor_for_our_units_only(self) -> None:
        """A settler taken by the barbarians must be told apart from one founding a city.

        `UnitRemovedFromMap` fires for both, and `unit_lost` reads the same for
        both — 24 settlers went to the barbarians in ten runs on 2026-08-28 and
        no ledger column could tell. The game's own word is
        `Events.UnitCaptured(currentUnitOwner, unit, owningPlayer,
        capturingPlayer)` (`Base/Assets/UI/Popups/UnitCaptured.lua:8`,
        registered at `:49`, filtered on the local owner at `:11`). Assert the
        registration and the handler's shape, not a sentence claiming them.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        registrations = source.split("function Initialize()", 1)[1].split(
            "pcall(function() Events[name].Add(CivvisSeat.gate(handler)); end);", 1
        )[0]
        self.assertIn("UnitRemovedFromMap = CivvisLedger.onUnitRemoved,", registrations)
        self.assertIn("UnitCaptured = CivvisLedger.onUnitCaptured,", registrations)

        handler = source.split("CivvisLedger.onUnitCaptured = function(", 1)[1].split(
            "\nend;", 1
        )[0]
        self.assertTrue(handler.startswith(
            "currentUnitOwner, unitId, owningPlayer, capturingPlayer)"))
        # Ours only, the way the shipped popup filters (`UnitCaptured.lua:11`).
        self.assertIn("if tonumber(currentUnitOwner) ~= pid then return; end", handler)
        self.assertIn('emit("unit_captured", {', handler)
        for key in ("turn =", "unit = tonumber(unitId)",
                    "unit_kind = CivvisLedger.kinds[tostring(unitId)]",
                    "owner = tonumber(currentUnitOwner)", "captor = captor",
                    "captor_is_barbarian = barbarian"):
            self.assertIn(key, handler)
        self.assertIn("Players[captor]:IsBarbarian()", handler)
        # `unit_lost` stays: the capture event is a second witness, not a replacement.
        self.assertIn('emit("unit_lost", {', source)

    def test_great_person_activation_marks_consumed_unit_removal(self) -> None:
        """Activation consumes a host unit and must not look like a battlefield loss."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("expected_gp_activation = {}", source)

        removal = source.split("CivvisLedger.onUnitRemoved = function", 1)[1].split(
            "-- One of OUR units was TAKEN", 1
        )[0]
        self.assertIn("local activationTurn = CivvisLedger.expected_gp_activation[key];", removal)
        self.assertIn("CivvisLedger.expected_gp_activation[key] = nil;", removal)
        self.assertIn('cause = activationTurn == turn and "great_person_activation"', removal)

        # A Spy starting a journey is lifted off the map and re-created under a
        # new id at the destination: marked before the request, named on removal.
        self.assertIn("expected_spy_travel = {}", source)
        self.assertIn("local travelTurn = CivvisLedger.expected_spy_travel[key];", removal)
        self.assertIn("CivvisLedger.expected_spy_travel[key] = nil;", removal)
        self.assertIn('"spy_travel")', removal)
        travel = source.split('if verb:sub(1, 4) == "SPY_" then', 1)[1].split("return sent, verb;", 1)[0]
        self.assertIn('verb == "SPY_TRAVEL_NEW_CITY" and tostring(unit:GetID())', travel)
        self.assertLess(
            travel.index("CivvisLedger.expected_spy_travel[travelKey] = turn;"),
            travel.index("local sent = operate(unit, hash, params);"),
        )

        activation = source.split(
            'local activationKey = tostring(id);', 1
        )[1].split("gpPending[id] = nil;", 1)[0]
        self.assertIn(
            'CivvisLedger.expected_gp_activation[activationKey] = turn;',
            activation,
        )

    def test_settler_combat_hold_checks_the_hostile_units_full_capture_reach(self) -> None:
        """A combat unit's capture reach is wider than destination adjacency."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        hold = source.split(
            "CivvisBoard.holdVisibleBarbarianCombatCaptureLegs = function", 1
        )[1].split("CivvisBoard.holdVisibleBuilderCaptureLegs = function", 1)[0]

        self.assertIn("unit = unit,", hold)
        self.assertIn("local function threatReaches(threat, x, y)", hold)
        self.assertIn(
            "UnitManager.GetMoveToPathEx(threat.unit, destination)", hold
        )
        self.assertIn("GameInfo.Units[threat.unit:GetUnitType()]", hold)
        self.assertIn("definition.BaseMoves", hold)
        self.assertIn("if distance >= 0 and distance <= baseMoves then", hold)
        self.assertIn("hostile_reach = reachKind", hold)
        self.assertNotIn("distance == 1", hold)

    def test_the_seat_event_names_the_hosts_victory_table(self) -> None:
        # The TeamVictory event reports a raw integer and docs/CIV6_LADDER.md
        # rightly refuses guessed names for it. The seat event now carries the
        # host's own Victories table so every run's record is self-describing.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        block = source.split("victory_types = try(function()", 1)[1]
        block = block.split("end, nil),", 1)[0]
        self.assertIn("for row in GameInfo.Victories() do", block)
        self.assertIn("index = row.Index", block)
        self.assertIn("type = row.VictoryType", block)

    def test_the_penalty_resolutions_name_the_victory_leader(self) -> None:
        # Every player-targeted resolution except Diplomatic Victory used to
        # select THIS SEAT with option 1 — the option that BUFFS its target —
        # so the three ballots carrying a real penalty were spent on a small
        # bonus for us. 232 such ballots across 39 live games.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        block = source.split('elseif r.TargetType == "PlayerType" then', 1)[1]
        block = block.split("local params = {}", 1)[0]
        # The three the host's own Expansion2_Congress.xml gives a penalty on
        # effect 2. Deliberately an allowlist: option 2 is not the penalty on
        # every player-targeted resolution, and a blanket rule would guess.
        for res in ("WC_RES_TRADE_TREATY", "WC_RES_BORDER_CONTROL",
                    "WC_RES_MIGRATION_TREATY"):
            self.assertIn(res, block)
        self.assertIn("tonumber(t) == threat", block)
        self.assertIn("option = 2", block)
        # The old self-buff must remain the behaviour below the bar.
        self.assertIn("tonumber(t) == pid", block)
        self.assertIn("cfg.CounterResolutionBar", block)
        self.assertIn("cfg.CounterResolutions ~= false", block)

    def test_the_victory_threat_selector_is_exported_for_its_regression(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        # A bare global, like its sibling: the UI sandbox has no `_G` and the
        # chunk is near Civ 6's 200-register file-scope local ceiling.
        self.assertIn("CivvisSelectVictoryThreat = function(candidates)", source)
        self.assertNotIn("local CivvisSelectVictoryThreat", source)
        # Both lanes that actually end our games reach the selector.
        self.assertIn("GetTouristsTo()", source)
        self.assertIn("GetStaycationers()", source)

    def test_the_harness_quit_is_confirmed_by_the_agent(self) -> None:
        # The menu quit raises UserRequestClose; in game the stock handler opens
        # an "are you sure" modal that only a screenshot-read click answered
        # (civvis-20261005T123242Z: SIGTERM 28 s after the hold). The agent
        # answers it with the modal's own Yes, while it plays.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("UserRequestClose = function()", source)
        self.assertIn("if cfg.Play ~= false then pcall(function() Events.UserConfirmedClose(); end); end",
                      source)

    def test_the_spy_missions_reach_the_host(self) -> None:
        # The engine models twelve missions and the AI aims them at the denial
        # target; none could be sent, and `Game::spies` was empty besides.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        for op in ("UNITOPERATION_SPY_TRAVEL_NEW_CITY",
                   "UNITOPERATION_SPY_GREAT_WORK_HEIST",
                   "UNITOPERATION_SPY_DISRUPT_ROCKETRY",
                   "UNITOPERATION_SPY_STEAL_TECH_BOOST"):
            self.assertIn(op, source)
        block = source.split('if verb:sub(1, 4) == "SPY_" then', 1)[1]
        block = block.split("Anything else is a named operation", 1)[0]
        # Aimed at a plot, the way Firaxis' own EspionagePopup aims it.
        self.assertIn("UnitOperationTypes.PARAM_X", block)
        self.assertIn("UnitOperationTypes.PARAM_Y", block)
        self.assertIn("operate(unit, hash, params)", block)
        # A mission with no destination is named, never sent empty-handed.
        self.assertIn('"no_spy_target:"', block)

    def test_the_export_carries_spy_capacity(self) -> None:
        # Without it the mirror must block Spy production unconditionally,
        # which is why the seat has never held one.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("spy_capacity = try(function()", source)
        self.assertIn("player:GetDiplomacy():GetSpyCapacity()", source)
    def test_a_soldier_can_condemn_an_enemy_missionary(self) -> None:
        # Religious units are excluded from ordinary combat by design, so
        # Condemn Heretic is the only order that touches one. CIVVIS decided it
        # all along and the bridge dropped it.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn('"UNITCOMMAND_CONDEMN_HERETIC"', source)
        block = source.split('if verb == "CONDEMN_HERETIC" then', 1)[1]
        block = block.split("Anything else is a named operation", 1)[0]
        # A COMMAND, not an operation — the two use different request APIs.
        self.assertIn('CMD["UNITCOMMAND_CONDEMN_HERETIC"]', block)
        self.assertIn("commandUnit(unit, hash, true)", block)
        self.assertNotIn("operate(", block)
        # An unresolved hash is named, never silently skipped.
        self.assertIn('"unknown_cmd_"', block)

    def test_controller_votes_in_the_world_congress_before_forfeiting_the_session(self) -> None:
        # The session was a soft blocker the ladder dismissed: nineteen forfeits
        # in one game, no vote in 242 turns, and a rival's diplomatic victory
        # ended it. The votes go through the shipped popup's own operations.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("local function voteWorldCongress(pid, ballotTurn)", source)
        voter = source.split("local function voteWorldCongress(pid, ballotTurn)", 1)[1].split("local player, pid = localPlayer();", 1)[0]
        self.assertIn("wc:GetResolutions(pid)", voter)
        self.assertIn("wc:GetVotesandFavorCost(pid)", voter)
        self.assertIn("GetDiplomaticVictoryPoints()", voter)
        # Against the leader on the diplomatic-victory resolution, with what
        # the favor affords on BOTH cost tables the host might charge: every
        # ask that saturated the reported Online table was refused whole
        # (17/17 across four runs), so the walks live in
        # `CivvisCongressVoteBudget` and the ask takes the smaller.
        self.assertIn('if rtype == "WC_RES_DIPLOVICTORY" then', voter)
        self.assertIn("option = 2;", voter)
        # The bank is paced (`CivvisCongressBallotBank`) before it is priced.
        self.assertIn("CivvisCongressVoteBudget(\n", voter)
        self.assertIn("CivvisCongressBallotBank(favor, leaderPoints, cfg,", voter)
        self.assertIn("CivvisCongressBallotBank = function(favor, leaderPoints, config, draining)", source)
        self.assertIn("CivvisCongressVoteBudget = function(favor, costs, maxVotes)", source)
        budget = source.split("CivvisCongressVoteBudget = function(favor, costs, maxVotes)", 1)[1].split("\nend", 1)[0]
        self.assertIn("tonumber(costs[host]) <= bank", budget)
        self.assertIn("5 * (standard + 1) * standard <= bank", budget)
        # One operation carries the whole count: #2045's repeated single-vote
        # experiment came back `votes_sent 20, recorded 1` on run
        # civvis-20260819T004405Z -- the operation sets the ballot, it does
        # not accumulate -- so the repeat loop must stay gone.
        self.assertIn("PlayerOperations.WORLD_CONGRESS_RESOLUTION_VOTE", voter)
        self.assertNotIn("PlayerOperations.PARAM_WORLD_CONGRESS_VOTES] = 1", voter)
        self.assertIn("PlayerOperations.WORLD_CONGRESS_SUBMIT_TURN", voter)
        # Wired into the soft-blocker forfeit path, once per turn, before the dismissal.
        forfeit = source.split('if name == "ENDTURN_BLOCKING_WORLD_CONGRESS_SESSION"', 1)[1].split("local dropped = dismissBlocker(pid, blocker);", 1)[0]
        self.assertIn("seen.voted_turn ~= turn", forfeit)
        self.assertIn("voteWorldCongress(pid, turn)", forfeit)
        self.assertIn('emit("wc_vote"', forfeit)
        # And the state now carries the points and the favor.
        self.assertIn("dvp = CivvisK.diplomaticPoints(player)", source)
        self.assertIn("stats:GetDiplomaticVictoryPoints()", source)

    def test_the_ballot_claims_below_the_denial_floor_when_the_bank_is_large(self) -> None:
        """Keep the self-claim path below the configured denial threshold.

        Native t201 of civvis-20260927T132350Z-cont1 showed that twelve
        affordable votes do not necessarily outvote a rival's block. A claim
        must not override denial at or above the configured threshold.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        voter = source.split("local function voteWorldCongress(pid, ballotTurn)", 1)[1].split("local player, pid = localPlayer();", 1)[0]
        arm = voter.split('if rtype == "WC_RES_DIPLOVICTORY" then', 1)[1].split("elseif r.TargetType", 1)[0]
        self.assertIn("local claim = tonumber(cfg.DiploVictoryClaimVotes) or 12;", arm)
        self.assertIn("if tonumber(t) == pid then ourIdx = idx; end", arm)
        # Below the floor the large-bank claim; from it, the claim that
        # outvotes the last session's largest rival A block ("outvote").
        self.assertIn("if ourIdx ~= nil and ((budget >= claim", arm)
        self.assertIn("and (tonumber(leaderPoints) or 0) < floor)", arm)
        self.assertIn("envoyTally.wc_rival_block", arm)
        claim = arm.index("if ourIdx ~= nil and ((budget >= claim")
        tail = arm[claim:]
        self.assertIn("option = 1;", tail)
        self.assertIn("selection = ourIdx;", tail)
        self.assertIn("n = budget;", tail)
        self.assertIn('and "claim" or "outvote";', tail)
        # The guarded claim still follows budget selection and precedes commit.
        gate = arm.index("if (tonumber(leaderPoints) or 0) >= floor then")
        commit = arm.index("votes = n;")
        self.assertLess(gate, claim)
        self.assertLess(claim, commit)
        # The bank is paced and measured once, against both cost tables,
        # before any gate.
        self.assertIn("CivvisCongressBallotBank(favor, leaderPoints, cfg,", arm)
        budgetCall = arm.index("CivvisCongressBallotBank(favor, leaderPoints, cfg,")
        self.assertLess(budgetCall, gate)
        # And the mode is reported on every ballot row.
        self.assertIn("return cast, spent, nil, leader, leaderPoints, leaderScore, mode;", voter)
        self.assertGreaterEqual(source.count("mode = mode"), 2)

    def test_favor_is_banked_until_a_congress_leader_is_within_reach(self) -> None:
        """Run civvis-20260816T123936Z spent 180/220/220/264 Favor against
        leaders on 8/11/14/15 points and still lost to a diplomatic victory at
        t239: the extra votes are on a rising cost ladder, so the bank buys the
        most at the sessions a leader can win from. Below the floor only the
        free vote is cast against the leader; from the floor the bank is spent.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        voter = source.split("local function voteWorldCongress(pid, ballotTurn)", 1)[1].split("local player, pid = localPlayer();", 1)[0]
        arm = voter.split('if rtype == "WC_RES_DIPLOVICTORY" then', 1)[1].split("elseif r.TargetType", 1)[0]
        self.assertIn("local floor = cfg.DiploVictoryVoteFloor or 12;", arm)
        self.assertIn("if (tonumber(leaderPoints) or 0) >= floor then", arm)
        # The full bank spends inside the floor gate; the free vote (n = 1)
        # and the leader selection sit before it. Below the floor a
        # three-vote probe (`CongressVoteProbe`) keeps the purchase path
        # measured at every session -- three votes fit both cost tables from
        # the first congress bank on -- without draining what the floor
        # banks.
        gate = arm.index("if (tonumber(leaderPoints) or 0) >= floor then")
        spend = arm.index("n = budget;")
        free = arm.index("local n = 1;")
        # The leader selection goes through `CivvisCongressDenialTarget`, which
        # never falls back to a target on us when the leader is not offered.
        selection = arm.index("option, selection = CivvisCongressDenialTarget(targets, leader,")
        probe = arm.index('elseif cfg.CongressVoteProbe ~= false and budget > 1 then')
        self.assertLess(selection, gate)
        self.assertLess(free, gate)
        self.assertLess(gate, spend)
        self.assertLess(spend, probe)
        self.assertIn("n = (budget < 3) and budget or 3;", arm)

        self.assertIn("favor = try(function() return player.GetFavor and player:GetFavor(); end, nil)", source)
        self.assertIn("dvp = CivvisK.diplomaticPoints(other)", source)

    def test_controller_exports_the_strategic_stockpiles(self) -> None:
        # The board carried no strategic resources at all, so no resource unit
        # was ever producible on the live seat and nothing was ever obsolete.
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertIn("strategic_resources = try(function()", source)
        block = source.split("strategic_resources = try(function()", 1)[1].split("great_person_points = try(function()", 1)[0]
        self.assertIn("player:GetResources()", block)
        self.assertIn('row.ResourceClassType == "RESOURCECLASS_STRATEGIC"', block)
        self.assertIn("resources:GetResourceAmount(row.ResourceType)", block)
        # nil, not {}, when nothing is stocked (an empty table encodes as `[]`).
        self.assertIn("if not any then return nil; end", block)

    def test_controller_protects_damaged_unwalled_cities_and_retires_spent_prophets(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        self.assertIn("local function cityWarThreat", source)
        self.assertIn('GameInfo.Types["BUILDING_WALLS"]', source)
        self.assertIn('maxWallDamage <= 0', source)
        self.assertIn('emit("emergency_wall_override"', source)
        self.assertIn("GetReligionTypeCreated()", source)
        self.assertIn('CMD["UNITCOMMAND_DELETE"]', source)
        self.assertIn('action = "retired_founded_prophet"', source)
        self.assertIn("gp_retired = gpRetired", source)

    def test_controller_maps_every_civvis_project_to_its_firaxis_type(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        aliases = {
            "PROJECT_CAMPUS_RESEARCH_GRANTS": "PROJECT_ENHANCE_DISTRICT_CAMPUS",
            "PROJECT_HOLY_SITE_PRAYERS": "PROJECT_ENHANCE_DISTRICT_HOLY_SITE",
            "PROJECT_COMMERCIAL_HUB_INVESTMENT": (
                "PROJECT_ENHANCE_DISTRICT_COMMERCIAL_HUB"
            ),
            "PROJECT_HARBOR_SHIPPING": "PROJECT_ENHANCE_DISTRICT_HARBOR",
            "PROJECT_ENCAMPMENT_TRAINING": "PROJECT_ENHANCE_DISTRICT_ENCAMPMENT",
            "PROJECT_INDUSTRIAL_ZONE_LOGISTICS": (
                "PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE"
            ),
            "PROJECT_THEATER_SQUARE_FESTIVAL": "PROJECT_ENHANCE_DISTRICT_THEATER",
        }
        for civvis_type, firaxis_type in aliases.items():
            self.assertIn(f'{civvis_type} = "{firaxis_type}"', source)

        produce = source.split('if kind == "produce" then', 1)[1].split(
            'if kind == "purchase" or kind == "purchase_faith" then', 1
        )[0]
        alias_at = produce.index("CIVVIS_PROJECT_TYPES[verb]")
        resolve_at = produce.index("resolveType(GameInfo.Types, verb)")
        self.assertLess(alias_at, resolve_at)

    def test_controller_maps_government_building_names_to_firaxis_types(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        aliases = {
            "BUILDING_AUDIENCE_CHAMBER": "BUILDING_GOV_TALL",
            "BUILDING_ANCESTRAL_HALL": "BUILDING_GOV_WIDE",
            "BUILDING_WARLORDS_THRONE": "BUILDING_GOV_CONQUEST",
            "BUILDING_FOREIGN_MINISTRY": "BUILDING_GOV_CITYSTATES",
            "BUILDING_INTELLIGENCE_AGENCY": "BUILDING_GOV_SPIES",
            "BUILDING_GRAND_MASTERS_CHAPEL": "BUILDING_GOV_FAITH",
            "BUILDING_WAR_DEPARTMENT": "BUILDING_GOV_MILITARY",
            "BUILDING_NATIONAL_HISTORY_MUSEUM": "BUILDING_GOV_CULTURE",
            "BUILDING_ROYAL_SOCIETY": "BUILDING_GOV_SCIENCE",
        }
        for civvis_type, firaxis_type in aliases.items():
            self.assertIn(f'{civvis_type} = "{firaxis_type}"', source)

        produce = source.split('if kind == "produce" then', 1)[1].split(
            'if kind == "purchase" or kind == "purchase_faith" then', 1
        )[0]
        alias_at = produce.index("CIVVIS_GOVERNMENT_BUILDING_TYPES[verb]")
        resolve_at = produce.index("resolveType(GameInfo.Types, verb)")
        self.assertLess(alias_at, resolve_at)

    def test_parameterless_unit_commands_match_firaxis_unit_panel_signature(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        helper = source.split("local function commandUnit", 1)[1].split(
            "-- Spend gold", 1
        )[0]

        self.assertIn("CanStartCommand(unit, hash, false, true)", helper)
        self.assertIn("RequestCommand(unit, hash);", helper)
        self.assertNotIn("params", helper)

    def test_parameterless_unit_operations_match_firaxis_unit_panel_signature(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        helper = source.split("local function canOperate", 1)[1].split(
            "-- Same discipline as `operate`", 1
        )[0]
        operate = source.split("local function operate", 1)[1].split(
            "-- Same discipline as `operate`", 1
        )[0]

        self.assertIn(
            "CanStartOperation(unit, hash, nil, false, false)", helper
        )
        self.assertIn("next(params) == nil", helper)
        self.assertIn("RequestOperation(unit, hash);", operate)
        self.assertIn("next(params) == nil", operate)
        self.assertIn(
            "UnitManager.RequestOperation(unit, hash, params);", operate
        )

    def test_builder_repair_uses_firaxis_repair_operation(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

        self.assertIn('"UNITOPERATION_REPAIR",', source)
        self.assertIn('local hash = OP["UNITOPERATION_" .. verb];', source)

    def test_unit_formation_bridge_uses_firaxis_unit_panel_signature(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        exporter = source.split("local units = {};", 1)[1].split("-- Rivals:", 1)[0]
        handler = source.split('if verb == "ENTER_FORMATION" then', 1)[1].split(
            'if verb == "EXIT_FORMATION" then', 1
        )[0]

        self.assertIn("unit:GetFormationUnitCount()", exporter)
        self.assertIn('CMD["UNITCOMMAND_ENTER_FORMATION"]', source)
        self.assertIn('CMD["UNITCOMMAND_EXIT_FORMATION"]', source)
        self.assertIn("params[UnitCommandTypes.PARAM_UNIT_PLAYER] = x", handler)
        self.assertIn("params[UnitCommandTypes.PARAM_UNIT_ID] = y", handler)
        self.assertIn("UnitManager.CanStartCommand(unit, hash, params)", handler)
        self.assertIn("UnitManager.RequestCommand(unit, hash, params)", handler)

    def test_foreign_unit_walks_export_attacks_formation_and_embarked(self) -> None:
        """An enemy Corps read on the board as a plain unit and an enemy that
        had struck this turn as one that could still strike: `hostiles[]`,
        `rivals[].units[]` and `minors[].units[]` carried none of the three
        per-unit facts the own-unit export has. All three walks now emit them
        behind the same guards (docs/FIDELITY.md, 2026-09-01)."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        hostiles = source.split("local function addUnitsOf(bid, isFree)", 1)[1].split(
            "PlayerManager.GetAliveBarbarianIDs()", 1
        )[0]
        rivals = source.split("local theirUnits = {};", 1)[1].split(
            "rivals[#rivals + 1] = {", 1
        )[0]
        minors = source.split("for _, unit in minor:GetUnits():Members() do", 1)[1].split(
            "minors[#minors + 1] = {", 1
        )[0]
        for walk in (hostiles, rivals, minors):
            self.assertIn(
                "attacks_remaining = try(function() return unit:GetAttacksRemaining(); end, nil)",
                walk,
            )
            self.assertIn("formation = CivvisMilitaryFormation(unit)", walk)
            self.assertIn("embarked = try(function() return unit:IsEmbarked(); end, nil)", walk)

    def test_resource_export_gates_on_the_database_reveal_rules(self) -> None:
        """The database PrereqTech/PrereqCivic columns are enforced in the
        same gate as IsResourceVisible, except for Oil, which James Young shows
        without Refining."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        gate = source.split("local function visibleResourceName", 1)[1].split(
            "local function exportTiles", 1
        )[0]
        self.assertIn("IsResourceVisible(row.Hash)", gate,
                      "the engine gate stays; it hides game-mode-disabled rows")
        self.assertIn(
            'if row.PrereqTech ~= nil and row.ResourceType ~= "RESOURCE_OIL" then', gate
        )
        self.assertIn("techs:HasTech(tech.Index)", gate)
        self.assertIn("row.PrereqCivic", gate)
        self.assertIn("culture:HasCivic(civic.Index)", gate)

    def test_religion_bridge_uses_firaxis_player_operations_and_exports_its_gate(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        handler = source.split('if kind == "religion" then', 1)[1].split(
            'if kind == "research" or kind == "civic" then', 1
        )[0]

        confirmation = source.split("-- BEGIN staged religion founding", 1)[1].split(
            "-- END staged religion founding", 1
        )[0]
        self.assertIn("HasReligiousFoundingUnit()", source)
        self.assertIn("founded_religion = founded_religion", source)
        self.assertIn("founded_religions = founded_religions", source)
        self.assertIn("religion_beliefs = religion_beliefs", source)
        self.assertIn("taken_religion_beliefs = taken_religion_beliefs", source)
        self.assertIn("prophet_pending = prophet_pending", source)
        self.assertIn("PlayerOperations.FOUND_RELIGION", confirmation)
        self.assertIn("PlayerOperations.ADD_BELIEF", confirmation)
        self.assertIn("PlayerOperations.PARAM_RELIGION_TYPE", confirmation)
        self.assertIn("PlayerOperations.PARAM_BELIEF_TYPE", confirmation)
        self.assertIn("gameReligion:IsInSomeReligion(follower.Index)", handler)
        self.assertNotIn("IsBeliefInSomeReligion", handler)
        self.assertIn('GameInfo.UnitOperations["UNITOPERATION_FOUND_RELIGION"]', handler)
        self.assertIn('"UNITOPERATION_FOUND_RELIGION",', source)
        self.assertIn(
            "CanStartOperation(prophet, foundOperation.Hash, nil, false,", handler
        )
        self.assertIn("OperationResultsTypes.NO_TARGETS", handler)
        self.assertIn("RequestOperation(prophet, foundOperation.Hash);", handler)

        # The shipped UI waits for earned beliefs between activating the
        # Prophet and confirming the chosen religion. Owning a Prophet alone
        # is not that readiness gate; the Lua behavior test exercises both ticks.
        self.assertIn("GetNumBeliefsEarned()", confirmation)
        self.assertIn("CivvisReligionFounding.ready(playerReligion)", handler)
        self.assertIn("CivvisReligionFounding.confirm(player, pid, pendingReligionChoice)", handler)
        self.assertNotIn("UI.RequestPlayerOperation", handler)
        self.assertIn("choice.confirm_requested", confirmation)
        self.assertIn("choice.follower_hash, choice.founder_hash", confirmation)
        self.assertLess(
            confirmation.index("not CivvisReligionFounding.ready(religion)"),
            confirmation.index("PlayerOperations.FOUND_RELIGION, found"),
        )
        self.assertLess(
            confirmation.index("PlayerOperations.FOUND_RELIGION, found"),
            confirmation.index("PlayerOperations.ADD_BELIEF, params"),
        )
        # And the request cannot report success on its own say-so: a pcall
        # verdict is "did not throw", so the next turn has to check.
        self.assertIn("pendingReligionChoice", handler)
        self.assertIn("religion_founding_failed", source)
        self.assertIn("religion_founded", source)

    def test_civvis_dedication_orders_select_the_named_offered_commemoration(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        handler = source.split('if kind == "dedication" then', 1)[1].split(
            'if kind == "pantheon" then', 1
        )[0]

        self.assertIn("PlayerOperations.PARAM_COMMEMORATION_TYPE", handler)
        self.assertIn("PlayerOperations.COMMEMORATE", handler)
        self.assertIn("GetPlayerNumAllowedCommemorations(pid)", handler)
        self.assertIn("GetPlayerCommemorateChoices(pid)", handler)
        self.assertIn("GameInfo.CommemorationTypes[choice]", handler)
        self.assertIn("if choiceName == verb then", handler)
        self.assertIn("params[param] = selected", handler)
        self.assertIn("UI.RequestPlayerOperation(pid, operation, params)", handler)
        self.assertIn("dedication_not_offered_", handler)
        self.assertIn(
            'ENDTURN_BLOCKING_COMMEMORATION_AVAILABLE = "dedication"', source
        )
        self.assertIn(
            "ENDTURN_BLOCKING_COMMEMORATION_AVAILABLE = true", source
        )

    def test_religious_units_export_progress_and_actuate_direct_operations(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        progress = source.split("local function unitProgress", 1)[1].split(
            "-- ⚠⚠ THE pcall GOES INSIDE THE LOOP", 1
        )[0]
        handler = source.split('if kind == "unit" then', 1)[1].split(
            'return false, "unknown_kind_"', 1
        )[0]

        self.assertIn("experience:GetExperiencePoints()", progress)
        self.assertIn("experience:GetLevel()", progress)
        self.assertIn("experience:GetPromotions()", progress)
        self.assertIn("unit:GetBuildCharges()", progress)
        self.assertIn("unit:GetSpreadCharges()", progress)
        self.assertIn("unit:GetReligiousHealCharges()", progress)
        self.assertIn("unit:GetReligionType()", progress)
        for operation in (
            "UNITOPERATION_SPREAD_RELIGION",
            "UNITOPERATION_LAUNCH_INQUISITION",
            "UNITOPERATION_REMOVE_HERESY",
            "UNITOPERATION_RELIGIOUS_HEAL",
            "UNITOPERATION_CONVERT_BARBARIANS",
        ):
            self.assertIn(f'"{operation}"', source)
        self.assertIn('"^PROMOTE:(.+)$"', handler)
        self.assertIn("results[UnitCommandResults.PROMOTIONS]", handler)
        self.assertIn(
            "params[UnitCommandTypes.PARAM_PROMOTION_TYPE] = promotion.Index",
            handler,
        )
        self.assertIn("UnitManager.RequestCommand(unit, hash, params)", handler)
        self.assertIn('local hash = OP["UNITOPERATION_" .. verb];', handler)
        self.assertIn("return operate(unit, hash, {}), verb;", handler)

    def test_apostle_belief_choice_uses_native_prompt_and_verifies_the_result(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        handler = source.split('if kind == "unit" then', 1)[1].split(
            'return false, "unknown_kind_"', 1
        )[0]
        blocker = source.split("local function answerBlocker", 1)[1].split(
            "-- The hand-written answer", 1
        )[0]
        exporter = source.split("local function exportState", 1)[1].split(
            "local founded_religion = nil;", 1
        )[0]

        self.assertIn('"UNITOPERATION_EVANGELIZE_BELIEF"', source)
        self.assertIn('"^EVANGELIZE_BELIEF:(.+)$"', handler)
        self.assertIn(
            'operate(unit, OP["UNITOPERATION_EVANGELIZE_BELIEF"], {})', handler
        )
        self.assertLess(
            handler.index('operate(unit, OP["UNITOPERATION_EVANGELIZE_BELIEF"], {})'),
            handler.index("pendingReligionChoice = {"),
            "the Apostle operation must create the native prompt before its belief is sent",
        )
        self.assertIn("ENDTURN_BLOCKING_BELIEF = true", source)
        self.assertIn('ENDTURN_BLOCKING_BELIEF = "unit"', source)
        self.assertIn('name == "ENDTURN_BLOCKING_BELIEF"', blocker)
        self.assertIn("PlayerOperations.ADD_BELIEF", blocker)
        self.assertIn("pendingReligionChoice.belief_hash", blocker)
        self.assertIn("religion_enhanced", exporter)
        self.assertIn("religion_enhancement_failed", exporter)

    def test_civvis_soft_blockers_do_not_invoke_legacy_unit_ai(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        handler = source.split("local blocker = currentBlocker(pid);", 1)[1].split(
            "-- Only if the same blocker", 1
        )[0]
        civvis_branch = handler.split("if cfg.CivvisDecides then", 1)[1].split(
            "else", 1
        )[0]
        legacy_branch = handler.split("if cfg.CivvisDecides then", 1)[1].split(
            "else", 1
        )[1]

        self.assertIn('answered = "civvis_complete"', civvis_branch)
        self.assertNotIn("orderUnits(", civvis_branch)
        self.assertIn("orderUnits(player, pid, turn);", legacy_branch)

    def test_completed_civvis_pass_does_not_invoke_owned_blocker_fallbacks(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        handler = source.split("local function answerBlocker", 1)[1].split(
            "local function dismissBlocker", 1
        )[0]
        generic = handler.split(
            "-- A CIVVIS pass is a complete decision for the mirrored state it received.", 1
        )[1]
        completed = generic.index('return "civvis_complete";')
        residual = handler.index("residualAnswers[name]")

        self.assertLess(handler.index(generic) + completed, residual)
        self.assertIn("CIVVIS_OWNED_BLOCKERS[name]", generic[:completed])
        self.assertIn('awaiting.source == "civvis"', generic[:completed])
        self.assertIn("driveProduction(player, turn, true)", handler[residual:])

    def test_late_hard_research_and_civic_prompts_do_not_wait_for_a_second_tick(self) -> None:
        """A blocked Game Core may never publish the escalation sighting."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        handler = source.split("local function answerBlocker", 1)[1].split(
            "local function dismissBlocker", 1
        )[0]
        generic = handler.split(
            "-- A CIVVIS pass is a complete decision for the mirrored state it received.", 1
        )[1].split("-- While the current CIVVIS answer is still in flight", 1)[0]

        self.assertIn('name == "ENDTURN_BLOCKING_RESEARCH"', generic)
        self.assertIn('name == "ENDTURN_BLOCKING_CIVIC"', generic)
        self.assertIn(
            "return answerBlocker(player, pid, blocker, turn, true);", generic
        )

    def test_empty_civvis_order_batch_completes_without_legacy_fallback(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        settle = source.split("local function settleTurn", 1)[1].split(
            "-- Past the wait", 1
        )[0]

        self.assertIn("ready ~= nil and ready >= 0", settle)
        self.assertIn("if #rows == ready then", settle)
        self.assertNotIn("ready > 0", settle)
        self.assertNotIn("#rows > 0", settle)

    def test_live_rehost_assigns_and_reads_back_the_requested_leader(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        rehost = source.split("local function applyConfiguration()", 1)[1].split(
            "local function rehost()", 1
        )[0]
        self.assertIn("PlayerConfigurations[id]:SetLeaderTypeName(cfg.Leader)", rehost)
        self.assertIn("GetLeaderTypeName()", source.split("local function rehost()", 1)[1])

    def test_live_rehost_explicitly_clears_or_applies_every_game_mode(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        rehost = source.split("local function applyConfiguration()", 1)[1].split(
            "local function rehost()", 1
        )[0]
        self.assertIn("for _, mode in ipairs(GAME_MODES) do", rehost)
        self.assertIn("(cfg.GameModes or {})[mode]", rehost)
        self.assertIn("GameConfiguration.SetValue(mode, wanted and true or false)", rehost)

    def test_frontend_defaults_render_a_direct_exact_create_game(self) -> None:
        """The native FrontEnd database route must cover all requested axes."""
        config = {
            "Difficulty": "DIFFICULTY_EMPEROR",
            "GameSpeed": "GAMESPEED_ONLINE",
            "MapScript": "Continents.lua",
            "MapSize": "MAPSIZE_SMALL",
            "MaxTurns": 650,
            "Leader": "LEADER_TRAJAN",
            "RuleSet": "RULESET_EXPANSION_2",
        }
        template = (install.MOD_SOURCE / "CivvisControlConfig.xml").read_text()
        rendered = install._frontend_defaults_xml(template, config)

        self.assertNotIn("CIVVIS_DEFAULT_", rendered)
        self.assertIn("<DefaultValue>DIFFICULTY_EMPEROR</DefaultValue>", rendered)
        self.assertIn("<DefaultValue>GAMESPEED_ONLINE</DefaultValue>", rendered)
        self.assertIn(
            'SourceId="RULESET" SourceValue="RULESET_EXPANSION_2"\n'
            '\t\t\t TargetGroup="Game" TargetId="GAME_HANDICAP" '
            'TargetValue="DIFFICULTY_EMPEROR"\n'
            '\t\t\t Hash="1" Static="1"',
            rendered,
        )
        self.assertIn(
            'SourceId="RULESET" SourceValue="RULESET_EXPANSION_2"\n'
            '\t\t\t TargetGroup="Game" TargetId="GAME_SPEED_TYPE" '
            'TargetValue="GAMESPEED_ONLINE"\n'
            '\t\t\t Hash="1" Static="1"',
            rendered,
        )
        self.assertIn("<DefaultValue>Continents.lua</DefaultValue>", rendered)
        self.assertIn("<DefaultValue>MAPSIZE_SMALL</DefaultValue>", rendered)
        # Static, like difficulty and speed, so Create Game opens on the
        # requested map instead of the picker being driven by screenshot.
        self.assertIn(
            'SourceId="RULESET" SourceValue="RULESET_EXPANSION_2"\n'
            '\t\t\t TargetGroup="Map" TargetId="MAP_SCRIPT" '
            'TargetValue="Continents.lua"\n'
            '\t\t\t Static="1"',
            rendered,
        )
        self.assertIn(
            'SourceId="RULESET" SourceValue="RULESET_EXPANSION_2"\n'
            '\t\t\t TargetGroup="Map" TargetId="MAP_SIZE" '
            'TargetValue="MAPSIZE_SMALL"\n'
            '\t\t\t Hash="1" Static="1"',
            rendered,
        )
        self.assertIn("<DefaultValue>650</DefaultValue>", rendered)
        self.assertIn("<DefaultValue>TURNLIMIT_CUSTOM</DefaultValue>", rendered)
        self.assertIn(
            'SourceId="RULESET" SourceValue="RULESET_EXPANSION_2"\n'
            '\t\t\t TargetGroup="Game" TargetId="GAME_TURN_LIMIT" '
            'TargetValue="TURNLIMIT_CUSTOM"\n'
            '\t\t\t Hash="1" Static="1"',
            rendered,
        )
        self.assertIn(
            'SourceId="RULESET" SourceValue="RULESET_EXPANSION_2"\n'
            '\t\t\t TargetGroup="Game" TargetId="GAME_MAX_TURNS" '
            'TargetValue="650"\n'
            '\t\t\t Static="1"',
            rendered,
        )
        self.assertIn(
            'Ruleset="RULESET_EXPANSION_2" PlayerId="0" '
            'Domain="Players:Expansion2_Players" Value="LEADER_TRAJAN"',
            rendered,
        )

    def test_requested_majors_become_the_sizes_default_players(self) -> None:
        """Create Game spawns the size's DefaultPlayers (MapSize_ValueChanged), so
        three majors on a Duel map are that row's default; MaxPlayers bounds it."""
        template = (install.MOD_SOURCE / "CivvisControlConfig.xml").read_text()
        rendered = install._frontend_defaults_xml(
            template, {"MaxTurns": 250, "MapSize": "MAPSIZE_DUEL", "MajorPlayers": 3})
        self.assertIn('<MapSizes>\n\t\t<Update>\n\t\t\t<Where MapSizeType="MAPSIZE_DUEL"/>\n'
                      '\t\t\t<Set DefaultPlayers="3"/>', rendered)
        self.assertTrue(rendered.rstrip().endswith("</GameInfo>"))
        plain = install._frontend_defaults_xml(template, {"MaxTurns": 250, "MapSize": "MAPSIZE_DUEL"})
        self.assertNotIn("<MapSizes>", plain)
        for bad in (1, 5, True, "3"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                install._frontend_defaults_xml(
                    template, {"MaxTurns": 250, "MapSize": "MAPSIZE_DUEL", "MajorPlayers": bad})

    def test_frontend_defaults_leave_the_roster_unrestricted_without_a_leader(self) -> None:
        template = (install.MOD_SOURCE / "CivvisControlConfig.xml").read_text()
        rendered = install._frontend_defaults_xml(template, {"MaxTurns": 250})

        self.assertNotIn("CIVVIS_DEFAULT_", rendered)
        self.assertNotIn("RulesetSupportedValues", rendered)

    @patch.object(install.env, "on_windows", lambda: False)
    def test_a_refused_install_leaves_no_empty_mod_folder_behind(self) -> None:
        """Live 2026-12-01 (CIVVIS.app opened from Finder, App Management off):
        macOS let the folder be made and refused its first file; the empty
        folder stayed, read as an installed mod, and broke the Finder path."""
        scratch = Path(tempfile.mkdtemp(prefix="civvis-install-test-"))
        target = scratch / "DLC" / "CivvisControl"
        target.parent.mkdir()

        def refused(folder: Path, config: dict) -> None:
            folder.mkdir(parents=True, exist_ok=True)
            if folder == target:
                raise PermissionError(1, "Operation not permitted", str(folder))

        seen: list[bool] = []

        def finder(staging: Path, destination: Path) -> None:
            seen.append(destination.exists())
            destination.mkdir()  # Finder made its folder, then failed
            raise PermissionError("Finder could not install")

        try:
            with patch.object(install, "install_dir", return_value=target), \
                 patch.object(install, "_write_mod", side_effect=refused), \
                 patch.object(install, "_finder_replace", side_effect=finder), \
                 patch.object(install, "_drop_mod_index"):
                with self.assertRaises(PermissionError):
                    install.install({"RunTag": "live-test"})
            self.assertEqual(seen, [False], "Finder met the empty folder the direct write left")
            self.assertFalse(target.exists())
            self.assertFalse(install.mod_present(target))
            target.mkdir()
            self.assertFalse(install.mod_present(target), "a bare folder is not the mod")
            (target / "CivvisControl.modinfo").write_text("<Mod/>")
            self.assertTrue(install.mod_present(target))
            install._drop_empty(target)
            self.assertTrue(target.exists(), "a folder with files in it is never taken away")
        finally:
            shutil.rmtree(scratch, ignore_errors=True)

    def test_a_finder_that_never_answers_is_named_not_quoted(self) -> None:
        """Live 2026-12-11: sixty silent seconds reached the ladder as a script."""
        silent = install.subprocess.TimeoutExpired(
            cmd=["osascript", "-e", "tell application \"Finder\"\n    delete\nend tell"],
            timeout=60)
        for call in (
            lambda: install._finder_replace(Path("/tmp/staged"), Path("/game/DLC/CivvisControl")),
            lambda: install._finder_delete(Path("/game/DLC/CivvisControl")),
            lambda: install._finder_put_file(Path("/tmp/config.json"),
                                             Path("/game/DLC/CivvisControl/config.json")),
        ):
            with patch.object(install.subprocess, "run", side_effect=silent):
                with self.assertRaises(PermissionError) as raised:
                    call()
            said = str(raised.exception)
            self.assertIn("did not answer", said)
            self.assertIn("consent prompt", said)
            self.assertNotIn("tell application", said)
            self.assertNotIn("\n", said)

    @patch.object(install.env, "on_windows", lambda: False)
    def test_a_blocked_install_says_why_inside_what_the_ladder_keeps(self) -> None:
        import civ6_civvis_climb as climb
        scratch = Path(tempfile.mkdtemp(prefix="civvis-install-test-"))
        # As deep as the real one, whose 150 characters used to come first.
        target = (scratch / "Library/Application Support/Steam/steamapps/common"
                  / "Sid Meier's Civilization VI/Civ6.app/Contents/Assets/DLC/CivvisControl")
        target.parent.mkdir(parents=True)

        def refused(folder: Path, config: dict) -> None:
            if folder == target:
                raise PermissionError(1, "Operation not permitted", str(folder))
            folder.mkdir(parents=True, exist_ok=True)

        silent = install.subprocess.TimeoutExpired(cmd=["osascript", "-e", "tell\nend tell"],
                                                   timeout=60)
        try:
            with patch.object(install, "install_dir", return_value=target), \
                 patch.object(install, "_write_mod", side_effect=refused), \
                 patch.object(install.subprocess, "run", side_effect=silent), \
                 patch.object(install, "_drop_mod_index"):
                with self.assertRaises(PermissionError) as raised:
                    install.install({"RunTag": "live-test"})
            said = f"PermissionError: {raised.exception}"
            self.assertNotIn("\n", said)
            log = scratch / "play.log"
            log.write_text(said + "\n")
            kept = climb.tail_of(log)
            self.assertIn("Finder did not answer within 60 s", kept)
            self.assertIn("consent prompt", kept)
            self.assertIn(install.BUNDLE_WRITE_HELP, said)
            self.assertTrue(said.endswith(f"Target: {target}"))
        finally:
            shutil.rmtree(scratch, ignore_errors=True)

    def test_finder_takes_over_a_folder_it_had_not_noticed(self) -> None:
        with patch.object(install.subprocess, "run") as run:
            run.return_value.returncode = 0
            install._finder_replace(Path("/tmp/staged"), Path("/game/DLC/CivvisControl"))
        script = run.call_args[0][0][2]
        self.assertIn("on error number -15267", script)
        self.assertIn('set targetFolder to folder "CivvisControl" of dlcFolder', script)

    @patch.object(install.env, "on_windows", lambda: False)
    def test_permission_denied_deploys_a_staged_copy_through_finder(self) -> None:
        target = Path("/protected/DLC/CivvisControl")
        staging = Path(tempfile.mkdtemp(prefix="civvis-install-test-"))
        config = {"RunTag": "live-test"}
        try:
            with patch.object(install, "install_dir", return_value=target), \
                 patch.object(
                     install, "_write_mod", side_effect=[PermissionError("TCC"), None],
                 ) as write_mod, \
                 patch.object(install, "_finder_replace") as replace, \
                 patch.object(install, "_drop_mod_index") as drop, \
                 patch.object(install.tempfile, "mkdtemp", return_value=str(staging)), \
                 patch.object(install.shutil, "rmtree") as cleanup:
                self.assertEqual(install.install(config), target)

            self.assertEqual(write_mod.call_args_list, [call(target, config), call(staging, config)])
            replace.assert_called_once_with(staging, target)
            drop.assert_called_once_with()
            cleanup.assert_called_once_with(staging, ignore_errors=True)
        finally:
            staging.rmdir()

    def test_a_restart_in_place_keeps_the_running_games_mod_index(self) -> None:
        target = Path("/protected/DLC/CivvisControl")
        with patch.object(install, "install_dir", return_value=target), \
             patch.object(install, "_write_mod") as write_mod, \
             patch.object(install, "_drop_mod_index") as drop:
            self.assertEqual(install.install({"RunTag": "next"}, drop_index=False), target)
            write_mod.assert_called_once_with(target, {"RunTag": "next"})
            drop.assert_not_called()
            install.install({"RunTag": "next"})
            drop.assert_called_once_with()

    def test_clear_run_tag_rewrites_directly_where_it_can(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            mod_dir = Path(temporary)
            (mod_dir / "config.json").write_text(json.dumps(
                {"RunTag": "civvis-20260807T152240Z", "Difficulty": "DIFFICULTY_SETTLER"}))
            with patch.object(install, "install_dir", return_value=mod_dir), \
                 patch.object(install, "_finder_put_file") as finder:
                self.assertTrue(install.clear_run_tag())
            finder.assert_not_called()
            data = json.loads((mod_dir / "config.json").read_text())
            self.assertIsNone(data["RunTag"])
            self.assertEqual(data["Difficulty"], "DIFFICULTY_SETTLER")

    @patch.object(install.env, "on_windows", lambda: False)
    def test_clear_run_tag_lands_through_finder_when_the_bundle_is_protected(self) -> None:
        """The end of both 2026-08-07 games: read allowed, write refused."""
        with tempfile.TemporaryDirectory() as temporary:
            mod_dir = Path(temporary)
            config = mod_dir / "config.json"
            config.write_text(json.dumps({"RunTag": "civvis-live"}))
            real_write = Path.write_text

            def refuse_bundle_writes(path, text, *args, **kwargs):
                if path == config:
                    raise PermissionError("Operation not permitted")
                return real_write(path, text, *args, **kwargs)

            with patch.object(install, "install_dir", return_value=mod_dir), \
                 patch.object(Path, "write_text", refuse_bundle_writes), \
                 patch.object(install, "_finder_put_file") as finder:
                self.assertTrue(install.clear_run_tag())
            finder.assert_called_once()
            staged, destination = finder.call_args[0]
            self.assertEqual(destination, config)
            self.assertEqual(staged.name, "config.json",
                             "the duplicate keeps the source's name")

    def test_clear_run_tag_reports_nothing_to_do(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            mod_dir = Path(temporary)
            with patch.object(install, "install_dir", return_value=mod_dir):
                self.assertFalse(install.clear_run_tag(), "no config at all")
            (mod_dir / "config.json").write_text(json.dumps({"RunTag": None}))
            with patch.object(install, "install_dir", return_value=mod_dir):
                self.assertFalse(install.clear_run_tag(), "tag already clear")


class LeagueVictoriesTest(unittest.TestCase):
    def test_a_victory_switched_off_is_written_after_the_leagues_own_rows(self) -> None:
        table = {"RunTag": "l", "League": "ffa", "Hotseat": True, "HotseatSeats": [0, 1],
                 "Play": True, "CivvisDecides": True}
        for off in ([], ["VICTORY_DIPLOMATIC"]):
            with self.subTest(off=off), tempfile.TemporaryDirectory() as tmp, \
                    patch.object(install.cpl, "lobby_rows", return_value=""):
                target = Path(tmp) / "mod"
                install._write_mod(target, dict(table, VictoriesOff=off))
                front = (target / "CivvisControl.modinfo").read_text().split("</FrontEndActions>")[0]
                self.assertEqual("<LoadOrder>100000</LoadOrder></Properties>\n"
                                 "\t\t\t<File>CivvisLeagueVictories.sql" in front, bool(off))
                self.assertEqual((target / "CivvisLeagueVictories.sql").is_file(), bool(off))


class SeriesTitleTest(unittest.TestCase):
    """`tools/civ6_hotseat.py --series 6 --game 2`: Civ VI's top bar reads S6 G2 where RHAI
    writes its name (operator, 2026-12-30: "for all series game lets have the title in the
    civ 6 game rather than rhai vs instead be SN GM")."""

    TABLE = {"RunTag": "s", "Hotseat": True, "HotseatSeats": [0, 1], "Play": True,
             "CivvisDecides": True}
    #: RHAI v5.227's own rows (core/Other/RH_AI_Loc_Text.xml), loaded at no order of their own.
    RHAI = {("LOC_RH_AI_VERSION", "en_US"): "RHAI V5", ("LOC_RH_AI_VERSION", "de_DE"): "RHAI V5",
            ("LOC_RH_AI_VERSION_FULL", "en_US"): "RomanHoliday's AI Rework v5.227 Beta"}

    def install(self, **config) -> Path:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        with patch.object(install, "check_syntax", return_value=None):
            install._write_mod(Path(tmp.name), dict(self.TABLE, **config))
        return Path(tmp.name)

    def test_the_bar_reads_the_series_and_the_game(self) -> None:
        import xml.etree.ElementTree as ET

        for numbers, title in (([6, 2], "S6 G2"), ([12, 10], "S12 G10")):
            with self.subTest(title):
                mod = self.install(HotseatSeriesGame=numbers)
                manifest = ET.parse(mod / "CivvisControl.modinfo").getroot()
                action, = manifest.findall("InGameActions/UpdateText")
                name = action.findtext("File")
                self.assertIn(name, [row.text for row in manifest.findall("Files/File")],
                              "an action's file missing from <Files> is dropped without a word")
                self.assertGreater(int(action.findtext("Properties/LoadOrder")), 0, "after RHAI's own")
                shown = dict(self.RHAI)
                for row in ET.parse(mod / name).getroot().findall("LocalizedText/Replace"):
                    shown[row.get("Tag"), row.get("Language")] = row.findtext("Text")
                self.assertEqual({key: text for key, text in shown.items() if text != self.RHAI[key]},
                                 {("LOC_RH_AI_VERSION", "en_US"): title, ("LOC_RH_AI_VERSION", "de_DE"): title},
                                 "RHAI's panel still names the mod and its release")

    def test_a_table_outside_a_series_is_left_as_it_was(self) -> None:
        mod = self.install()
        self.assertNotIn("UpdateText", (mod / "CivvisControl.modinfo").read_text())
        self.assertFalse((mod / "CivvisSeriesTitle.xml").exists())


class UserModsFolderInstallTest(unittest.TestCase):
    """A person's game installs outside the app on a Mac (measured 2026-12-04:
    the documents directory's `Mods` folder is scanned); everything else, and
    every host without such a folder, installs into the install's DLC tree."""

    PERSON = {"RunTag": "p", "RequireHarness": True, "HarnessRun": "p", "HotseatSeats": [1]}
    UNATTENDED = {"RunTag": "u", "Play": True}

    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.user = self.root / "Documents" / "Mods" / install.MOD_NAME
        self.dlc = self.root / "Assets" / "DLC" / install.MOD_NAME
        (self.root / "Assets" / "DLC").mkdir(parents=True)
        self.mods = self.root / "Documents" / "Mods"
        self.drops = Mock()

        def write(target: Path, config: dict) -> None:
            target.mkdir(parents=True, exist_ok=True)
            (target / "CivvisControl.modinfo").write_text("<Mod/>")
            (target / "config.json").write_text(json.dumps(config))

        for patcher in (
                patch.object(install.env, "scanned_user_mods_dir", side_effect=lambda: self.mods),
                patch.object(install.env, "windows_fallback_mods_dir", return_value=None),
                patch.object(install.env, "assets_dir", return_value=self.root / "Assets"),
                patch.object(install, "_write_mod", side_effect=write),
                patch.object(install, "_drop_mod_index", self.drops),
                patch.object(install, "_finder_delete",
                             side_effect=AssertionError("nothing here needs Finder"))):
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_a_persons_game_goes_in_the_user_folder_and_keeps_the_index(self) -> None:
        self.assertEqual(install.install_dir(self.PERSON), self.user)
        self.assertEqual(install.install(self.PERSON), self.user)
        self.assertTrue(install.mod_present())
        self.assertFalse(self.dlc.exists(), "nothing was written inside the app")
        self.assertEqual(install.install_dir(), self.user, "asked with no config: where it is")
        self.assertEqual(install.installed_config()["RunTag"], "p")
        self.assertTrue(install.clear_run_tag())
        self.assertIsNone(json.loads((self.user / "config.json").read_text())["RunTag"])
        self.assertTrue(install.uninstall())
        self.assertFalse(self.user.exists())
        self.assertFalse(install.mod_present())
        self.assertFalse(install.uninstall(), "nothing left to remove")
        self.drops.assert_not_called()  # the player's own mod choices live in that index

    def test_an_unattended_run_still_goes_in_the_install_and_drops_the_index(self) -> None:
        self.assertEqual(install.install_dir(self.UNATTENDED), self.dlc)
        self.assertEqual(install.install(self.UNATTENDED), self.dlc)
        self.assertFalse(self.user.exists())
        self.assertEqual(install.install_dir(), self.dlc)
        self.assertEqual(self.drops.call_count, 1)
        self.assertTrue(install.uninstall())
        self.assertEqual(self.drops.call_count, 2)
        self.assertFalse(self.dlc.exists())

    def test_a_league_table_and_its_mods_go_in_the_user_folder(self) -> None:
        league = {"RunTag": "l", "League": "ffa"}
        self.assertEqual(install.install_dir(league), self.user)
        with patch.object(install.cpl, "sync", return_value=True) as mods:
            self.assertEqual(install.install(league), self.user)
        self.assertEqual({call.args for call in mods.call_args_list},
                         {(self.mods, True), (self.dlc.parent, False)})
        self.assertFalse(self.dlc.exists(), "nothing was written inside the app")
        self.drops.assert_called_once()  # a stale copy in the install's tree went
        self.assertTrue(install.uninstall())
        self.assertFalse(self.user.exists())

    def test_one_mod_id_is_never_left_in_two_scanned_folders(self) -> None:
        install.install(self.UNATTENDED)  # an older build's install, or an unattended run's
        self.drops.reset_mock()
        self.assertEqual(install.install(self.PERSON), self.user)
        self.assertFalse(self.dlc.exists(), "the install's copy was removed first")
        self.assertEqual(self.drops.call_count, 1, "for the copy taken out of the install's tree")
        self.drops.reset_mock()
        self.assertEqual(install.install(self.UNATTENDED), self.dlc)
        self.assertFalse(self.user.exists(), "and the other way round")
        # Both present at once (a crash between the two steps): uninstall takes both.
        (self.user).mkdir(parents=True)
        (self.user / "CivvisControl.modinfo").write_text("<Mod/>")
        self.assertTrue(install.uninstall())
        self.assertFalse(self.user.exists() or self.dlc.exists())

    def test_a_read_only_mark_is_taken_off_before_windows_removes_the_mod(self) -> None:
        self.assertEqual(install.install(self.PERSON), self.user)

        def windows(folder: Path, *, onexc=None, onerror=None) -> None:
            # Windows allows deleting the contents of a read-only folder.
            for path in folder.iterdir():
                path.unlink()
            folder.chmod(0o555)
            error = PermissionError(13, "Access is denied")
            if onexc:
                onexc(os.rmdir, str(folder), error)
            else:
                onerror(os.rmdir, str(folder), (type(error), error, None))

        with patch.object(install.env, "on_windows", return_value=True), \
                patch.object(install.shutil, "rmtree", side_effect=windows):
            self.assertTrue(install.uninstall())
        self.assertFalse(self.user.exists())

    def test_only_the_failed_windows_deletion_gets_a_retry(self) -> None:
        file = self.root / "part.sql"
        file.write_text("data")
        file.chmod(0o444)
        error = PermissionError(13, "Access is denied")
        with patch.object(install.env, "on_windows", return_value=True):
            with self.assertRaises(PermissionError):
                install._retry_readonly(os.scandir, self.root, error)
            with self.assertRaises(FileNotFoundError):
                install._retry_readonly(os.unlink, file, FileNotFoundError())
            self.assertFalse(file.stat().st_mode & stat.S_IWUSR)
            install._retry_readonly(os.unlink, file, error)
            self.assertFalse(file.exists())
            file.touch()
            with self.assertRaises(PermissionError):
                install._retry_readonly(os.unlink, file, error)
            self.assertTrue(file.is_file())

    def test_junctions_are_outside_the_mod_on_removal_and_replacement(self) -> None:
        self.user.mkdir(parents=True)
        foreign = self.user / "other.txt"
        foreign.write_text("leave this alone")
        with patch.object(install.env, "on_windows", return_value=True), \
                patch.object(Path, "is_junction", lambda p: p == self.user, create=True):
            with self.assertRaisesRegex(OSError, "linked"):
                install._remove(self.user)
            with self.assertRaisesRegex(OSError, "linked"):
                install._replace_dir(self.dlc, self.user)
            self.assertFalse(install.clear_readonly(self.user))
        self.assertEqual(foreign.read_text(), "leave this alone")

    def test_a_copy_that_cannot_be_removed_stops_the_install(self) -> None:
        install.install(self.UNATTENDED)
        with patch.object(install.shutil, "rmtree", side_effect=PermissionError("TCC")), \
                patch.object(install, "_finder_delete",
                             side_effect=PermissionError("Finder could not remove")):
            with self.assertRaises(PermissionError):
                install.install(self.PERSON)
        self.assertFalse(self.user.exists(), "never two copies of one mod id")

    def test_a_host_with_no_scanned_user_folder_installs_as_before(self) -> None:
        self.mods = None  # Windows; a Mac sent back to the install by CIV6_USER_MODS=
        self.assertIsNone(install.user_install_dir())
        self.assertEqual(install.install(self.PERSON), self.dlc)
        self.assertEqual(self.drops.call_count, 1)
        self.assertTrue(install.uninstall())

    def test_the_seal_asked_about_is_the_bundles_wherever_the_mod_is(self) -> None:
        app = self.root / "Civ6.app" / "Contents" / "Assets"
        (app / "DLC").mkdir(parents=True)
        done = Mock(returncode=0, stderr="", stdout="")
        with patch.object(install.env, "assets_dir", return_value=app), \
                patch.object(install.subprocess, "run", return_value=done) as run:
            install.install(self.PERSON)
            self.assertEqual(install.install_dir(), self.user)
            self.assertEqual(install.bundle_dir(), self.root / "Civ6.app")
            self.assertEqual(install.signature_report()["state"], "valid")
        self.assertEqual(run.call_args[0][0][-1], str(self.root / "Civ6.app"))

    def test_a_scratch_target_stands_alone(self) -> None:
        """A caller's own tree (a test, the self-check): the two real locations
        are not looked at, so a live game's mod is never removed from under it."""
        for place in (self.user, self.dlc):
            place.mkdir(parents=True)
            (place / "CivvisControl.modinfo").write_text("<Mod/>")
        scratch = self.root / "elsewhere" / install.MOD_NAME
        with patch.object(install, "install_dir", return_value=scratch):
            self.assertEqual(install.install(self.PERSON), scratch)
            self.assertTrue(install.uninstall())
        self.assertTrue(self.user.is_dir() and self.dlc.is_dir())


class SealAttributionTest(unittest.TestCase):
    """Issue #1342: installing the mod unsigns `Civ6.app`, and nothing said so.

    The literal `codesign -v --verbose=2` output recorded in the issue, and
    reproduced on this host on 2026-08-08. The point of parsing it is the
    attribution: our own files are expected and `--uninstall` restores the
    seal, while anyone else's are a problem teardown cannot fix.
    """

    # These paths come from macOS codesign even on a Windows test host.
    MOD = PurePosixPath(
        "/Users/x/Library/Application Support/Steam/steamapps/common/"
        "Sid Meier's Civilization VI/Civ6.app/Contents/Assets/DLC/CivvisControl"
    )
    BROKEN = (
        "/Users/x/Library/Application Support/Steam/steamapps/common/"
        "Sid Meier's Civilization VI/Civ6.app: a sealed resource is missing or invalid\n"
        "file added: /Users/x/Library/Application Support/Steam/steamapps/common/"
        "Sid Meier's Civilization VI/Civ6.app/Contents/Assets/DLC/CivvisControl/config.json\n"
        "file added: /Users/x/Library/Application Support/Steam/steamapps/common/"
        "Sid Meier's Civilization VI/Civ6.app/Contents/Assets/DLC/CivvisControl/"
        "CivvisControlSetup.lua\n"
        "file added: /Users/x/Library/Application Support/Steam/steamapps/common/"
        "Sid Meier's Civilization VI/Civ6.app/Contents/Assets/DLC/CivvisControl/"
        "CivvisControlAgent.lua\n"
    )

    def test_the_issues_own_codesign_output_is_entirely_our_doing(self) -> None:
        ours, foreign = install.seal_breakers(self.BROKEN, self.MOD)

        self.assertEqual(len(ours), 3)
        self.assertEqual(foreign, [])
        self.assertTrue(all(p.endswith((".json", ".lua")) for p in ours))

    def test_the_summary_line_is_not_read_as_an_offending_file(self) -> None:
        """`<bundle>: <sentence>` and `file added: <path>` are the same shape
        reversed, so the parser keys on which half is the path."""
        ours, foreign = install.seal_breakers(self.BROKEN, self.MOD)

        self.assertNotIn(
            "a sealed resource is missing or invalid", "".join(ours + foreign)
        )

    def test_somebody_elses_modification_is_reported_separately(self) -> None:
        """The half that `--uninstall` will NOT fix."""
        text = self.BROKEN + (
            "file modified: /Users/x/Library/Application Support/Steam/steamapps/"
            "common/Sid Meier's Civilization VI/Civ6.app/Contents/Resources/other\n"
        )

        ours, foreign = install.seal_breakers(text, self.MOD)

        self.assertEqual(len(ours), 3)
        self.assertEqual([p.rsplit("/", 1)[-1] for p in foreign], ["other"])

    def test_a_sibling_directory_sharing_our_prefix_is_not_ours(self) -> None:
        """`CivvisControlOld/` starts with the mod path as a string and is a
        different directory; claiming it would promise an --uninstall that
        never removes it."""
        text = (
            "file added: " + str(self.MOD) + "Old/leftover.lua\n"
            "file added: " + str(self.MOD) + "/config.json\n"
        )

        ours, foreign = install.seal_breakers(text, self.MOD)

        self.assertEqual([p.rsplit("/", 1)[-1] for p in ours], ["config.json"])
        self.assertEqual([p.rsplit("/", 1)[-1] for p in foreign], ["leftover.lua"])

    def test_managed_companion_and_rival_mod_folders_are_classified_as_ours(self) -> None:
        dlc = str(self.MOD.parent)
        text = (
            f"file added: {dlc}/CivvisMod_QuickDeals/QuickDeals.modinfo\n"
            f"file added: {dlc}/CivvisRival_Rhai/RHAI.modinfo\n"
            f"file added: {dlc}/ForeignMod/other.modinfo\n"
        )
        ours, foreign = install.seal_breakers(text, self.MOD)
        self.assertEqual(len(ours), 2)
        self.assertEqual([p.rsplit("/", 1)[-1] for p in foreign], ["other.modinfo"])

    def test_bundle_dir_is_the_enclosing_app_not_a_second_hardcoded_path(self) -> None:
        with patch.object(install, "install_dir", return_value=self.MOD):
            self.assertEqual(install.bundle_dir(), PurePosixPath(str(self.MOD).split("/Contents/")[0]))

    def test_an_install_outside_a_bundle_breaks_no_signature(self) -> None:
        outside = PurePosixPath("/Users/x/Library/Application Support/Sid Meier's Civ VI/Mods/CivvisControl")
        with patch.object(install, "install_dir", return_value=outside):
            self.assertIsNone(install.bundle_dir())
            self.assertEqual(install.signature_report()["state"], "no-bundle")

    def test_a_valid_bundle_reports_valid_and_names_nobody(self) -> None:
        with patch.object(install, "install_dir", return_value=self.MOD), \
             patch.object(install.subprocess, "run",
                          return_value=Mock(returncode=0, stdout="", stderr="")):
            seal = install.signature_report()

        self.assertEqual(seal["state"], "valid")
        self.assertEqual((seal["ours"], seal["foreign"]), ([], []))

    def test_a_broken_bundle_reports_the_verdict_and_attributes_the_files(self) -> None:
        with patch.object(install, "install_dir", return_value=self.MOD), \
             patch.object(install.subprocess, "run",
                          return_value=Mock(returncode=1, stdout="", stderr=self.BROKEN)):
            seal = install.signature_report()

        self.assertEqual(seal["state"], "broken")
        self.assertEqual(seal["detail"], "a sealed resource is missing or invalid")
        self.assertEqual(len(seal["ours"]), 3)

    def test_an_unrunnable_codesign_is_unknown_rather_than_valid(self) -> None:
        """Absence of a verdict must never be reported as a good one."""
        with patch.object(install, "install_dir", return_value=self.MOD), \
             patch.object(install.subprocess, "run", side_effect=OSError("no codesign")):
            self.assertEqual(install.signature_report()["state"], "unknown")


class UnitsBlockerForfeitTest(unittest.TestCase):
    """Issue #1374: a turn that wedged 900 s on `ENDTURN_BLOCKING_UNITS`.

    Run civvis-20260807T190903Z turn 39 answered the blocker `civvis_complete`
    once, recorded `attempts:1`, and then sat until an outside watchdog killed
    the attempt. Two facts make that unrecoverable without an explicit
    escalation, and both are pinned below:

    * `civvis_complete` changes the board by construction not at all, so the
      blocker cannot clear itself, and
    * the shipped `ActionPanel.lua` never requests `ACTION_ENDTURN` while one
      of three unit blockers is up -- it calls `UI.SelectNextReadyUnit()` --
      so the plain request at the bottom of `tick` is refused. Only the
      `{ REASON = "UserForced" }` form (the shipped SHIFT+ENTER path) ends it.

    Run civvis-20260831T080154Z reproduced the same shape after the parking
    repair: turn 99 answered `civvis_complete+parked:15`, then the Game Core
    stopped publishing before a second sighting could reach the forfeit. The
    first CIVVIS unit answer therefore has to dismiss and force in that pass.
    """

    def setUp(self) -> None:
        self.source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

    @property
    def escalation(self) -> str:
        return self.source.split(
            "-- ★★★ A SOFT BLOCKER THAT SURVIVES ITS ANSWER", 1
        )[1].split("-- Only if the same blocker", 1)[0]

    @property
    def parking(self) -> str:
        return self.source.split("local function parkReadyUnits", 1)[1].split(
            "\nlocal ", 1
        )[0]

    def test_a_units_blocker_surviving_its_answer_is_parked_dismissed_and_forced(self) -> None:
        self.assertIn("parkReadyUnits(player)", self.escalation)
        self.assertIn("dismissBlocker(pid, blocker)", self.escalation)
        self.assertIn('REASON = "UserForced"', self.escalation)

    def test_the_first_civvis_units_answer_forces_before_waiting_for_a_resighting(self) -> None:
        """A quiet Game Core cannot be expected to publish sighting two."""
        units = self.source.split('answered = "civvis_complete";', 1)[1].split(
            "-- ⚠⚠⚠ THE SAME CLAIM-NOT-CHECK DEFECT, ON THE POLICY SLOT.", 1
        )[0]
        parked = units.index("parkReadyUnits(player)")
        dismissed = units.index("dismissBlocker(pid, blocker)")
        forced = units.index('REASON = "UserForced"')
        self.assertLess(parked, dismissed)
        self.assertLess(dismissed, forced)
        self.assertIn("same_pass_forced = true", units)
        self.assertIn("and not same_pass_forced", self.escalation)

    def test_governor_reminder_parks_a_masked_idle_unit_in_the_same_pass(self) -> None:
        """The turn-136 governor reminder masked a galley needing orders."""
        governor = self.source.split(
            'if name == "ENDTURN_BLOCKING_GOVERNOR_OPPORTUNITY"', 1
        )[1].split("-- ⚠⚠⚠ THE SAME CLAIM-NOT-CHECK DEFECT, ON THE POLICY SLOT.", 1)[0]
        self.assertIn("GetGovernorPoints() <= governors:GetGovernorPointsSpent()", governor)
        parked = governor.index("parkReadyUnits(player)")
        dismissed = governor.index("dismissBlocker(pid, blocker)")
        forced = governor.index('REASON = "UserForced"')
        self.assertLess(parked, dismissed)
        self.assertLess(dismissed, forced)
        self.assertIn("same_pass_forced = true", governor)

    def test_forcing_is_reserved_for_the_three_blockers_the_engine_refuses(self) -> None:
        """The trio `ActionPanel.DoEndTurn` special-cases, and only those.

        Widening this table would force the turn past prompts the engine would
        have ended normally; narrowing it puts the wedge back.
        """
        table = self.source.split("local UNIT_BLOCKERS = {", 1)[1].split("};", 1)[0]
        self.assertEqual(
            sorted(
                line.split("=")[0].strip()
                for line in table.splitlines()
                if "=" in line
            ),
            [
                "ENDTURN_BLOCKING_STACKED_UNITS",
                "ENDTURN_BLOCKING_UNITS",
                "ENDTURN_BLOCKING_UNIT_NEEDS_ORDERS",
            ],
        )
        self.assertIn("UNIT_BLOCKERS[name] and parkReadyUnits(player)", self.escalation)

    def test_a_civvis_complete_answer_escalates_on_the_very_next_sighting(self) -> None:
        """Waiting longer buys no information: that answer touched nothing.

        The legacy answer does run `orderUnits`, so it keeps its `MaxSoftPasses`
        budget before being called stuck.
        """
        self.assertIn(
            'answered == "civvis_complete" and 2 or (cfg.MaxSoftPasses or 3) + 1',
            self.escalation,
        )

    def test_parking_forfeits_movement_but_never_calls_the_legacy_movement_ai(self) -> None:
        """`orderIdle`, not `orderFor`.

        The legacy pass once walked a Settler out of a safe capital into a
        barbarian capture zone after CIVVIS had deliberately left it in place;
        skip/fortify/alert/sleep forfeits only the movement that ending the
        turn forfeits anyway.
        """
        self.assertIn("orderIdle(unit)", self.parking)
        self.assertNotIn("orderFor(", self.parking)

    def test_live_settler_residual_pass_keeps_civvis_settlement_authority(self) -> None:
        """A post-answer unblock may clear readiness, never invent a city.

        The live planner can deliberately leave a settler unmentioned after
        rejecting every nearby tile on its loyalty forecast. A lingering unit
        blocker gets one residual `orderUnits` pass; that pass must idle the
        settler after either a current or stale CIVVIS answer, while a genuine
        timeout fallback retains the legacy founder. Explicit approved
        FOUND_CITY rows still go through `applyOrders`.
        """
        order_for = self.source.split("local function orderFor(player, pid, unit, turn)", 1)[
            1
        ]
        settler = order_for.split('if name == "UNIT_SETTLER" then', 1)[1].split(
            'elseif name == "UNIT_BUILDER"', 1
        )[0]
        apply_orders = self.source.split("local function applyOrders", 1)[1].split(
            "local function reportLostCities", 1
        )[0]

        self.assertIn("if cfg.CivvisDecides", settler)
        self.assertIn('awaiting.source == "civvis"', settler)
        self.assertIn('awaiting.source == "civvis_stale"', settler)
        self.assertIn("return orderIdle(unit)", settler)
        self.assertIn("return orderSettler(player, pid, unit, turn)", settler)
        self.assertLess(
            settler.index("return orderIdle(unit)"),
            settler.index("return orderSettler(player, pid, unit, turn)"),
        )
        self.assertIn('tostring(row.verb or "") == "FOUND_CITY"', apply_orders)
        self.assertIn(
            'local placed = operate(unit, OP["UNITOPERATION_FOUND_CITY"], {});',
            self.source,
        )

    def test_parking_sweeps_the_roster_after_the_ready_query_jams(self) -> None:
        """`GetFirstReadyUnit` offers an uncooperative unit forever.

        A forfeit built on that query alone parks one unit, leaves the rest
        ready, and the blocker comes straight back.
        """
        self.assertIn("GetFirstReadyUnit", self.parking)
        self.assertIn("eachUnit(player", self.parking)

    def test_the_forfeit_retry_is_bounded_and_then_names_the_wedge(self) -> None:
        self.assertIn("cfg.MaxSoftBlockerForfeits or 3", self.escalation)
        self.assertIn("seen.forfeits < cap", self.escalation)
        self.assertIn('emit("wedged"', self.escalation)

    def test_the_residual_answer_is_bounded_before_the_forfeit(self) -> None:
        """A residual ladder answer that leaves the blocker standing is tried
        twice, then the forfeit runs.

        Run `civvis-20260816T115139Z` -- the seat's best game, 804 against 715 --
        wedged at turn 178: `civvis_complete`, the ladder's `units` answer,
        `residual_unblock ... forfeits 0`, and the same blocker back, seven
        times, because the residual arm reset `attempts` and never fell through
        to the forfeit. The outside watchdog killed it after 900 s.
        """
        self.assertIn(
            '(seen.residuals or 0) < (cfg.MaxResidualAnswers or 2)',
            self.escalation,
        )
        self.assertIn("seen.residuals = (seen.residuals or 0) + 1", self.escalation)
        # The bound is checked BEFORE the ladder is asked, so an exhausted
        # residual budget yields a nil pick and the forfeit branch below runs.
        bound = self.escalation.index("(seen.residuals or 0) < (cfg.MaxResidualAnswers or 2)")
        ask = self.escalation.index("residual_pick = answerBlocker(player, pid, blocker, turn, true)")
        forfeit = self.escalation.index("(not residual_taken or UNIT_BLOCKERS[name]) and seen.forfeits < cap then")
        self.assertLess(bound, ask)
        self.assertLess(ask, forfeit)

    def test_a_units_blocker_forfeits_in_the_same_pass_as_its_residual_answer(self) -> None:
        """A quiet board never ticks again.

        Run civvis-20260816T151716Z wedged at turn 111 WITH the residual bound
        in place: two residual `units` answers, then no further game-core
        event, so the forfeit the next sighting was to bring never ran. For
        the units family the forfeit runs in the same pass; research and
        production keep the two-step.
        """
        self.assertIn("local residual_taken = false;", self.escalation)
        self.assertIn("residual_taken = true;", self.escalation)
        self.assertIn(
            "if (not residual_taken or UNIT_BLOCKERS[name]) and seen.forfeits < cap then",
            self.escalation,
        )
        self.assertIn("elseif not residual_taken and seen.forfeits == cap then", self.escalation)
        # The residual answer is issued BEFORE the forfeit in the same pass, so
        # its own requests are queued ahead of the forced end of turn.
        taken = self.escalation.index("residual_taken = true;")
        forfeit = self.escalation.index("(not residual_taken or UNIT_BLOCKERS[name]) and seen.forfeits < cap then")
        forced = self.escalation.index('REASON = "UserForced"', forfeit)
        self.assertLess(taken, forfeit)
        self.assertLess(forfeit, forced)

    def test_a_blocker_change_ticks_without_the_publish_divider(self) -> None:
        """A board sitting on a blocker publishes almost nothing.

        Routing `EndTurnBlockingChanged` through the 1-in-16 `onGameCoreTick`
        divider made every blocker transition wait for fifteen more publish
        batches that a wedged turn never produces.
        """
        self.assertIn("EndTurnBlockingChanged = onEndTurnBlockingChanged", self.source)
        self.assertNotIn("EndTurnBlockingChanged = onGameCoreTick", self.source)


class CivvisEnvoyBlockerRecoveryTest(unittest.TestCase):
    """A skipped optional envoy prompt must not wedge a CIVVIS seat.

    The owner continuation `civvis-20260902T055200Z-cont4` reached turn 146
    with the CIVVIS answer complete, then stopped after
    `ENDTURN_BLOCKING_GIVE_INFLUENCE_TOKEN` was answered `civvis_complete`.
    The prompt is not a token-spending decision here: CIVVIS can keep the token
    for a later board. It is the native "considered" flag that must be cleared,
    followed by the forced end-turn fallback because a quiet Game Core cannot be
    expected to publish a second sighting.
    """

    def setUp(self) -> None:
        self.source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

    def test_the_prompt_is_marked_with_a_fresh_influence_handle(self) -> None:
        helper = self.source.split("CivvisMarkEnvoyConsidered = function", 1)[1].split(
            "local function currentBlocker", 1
        )[0]
        self.assertIn("player:GetInfluence()", helper)
        self.assertIn('return CivvisK.consider("envoy", player)', helper)
        # The call itself waits until the game core is idle (considered_when_idle_test.lua).
        consider = self.source.split("CivvisK.CONSIDERED = {", 1)[1].split("\n};", 1)[0]
        self.assertIn("player:GetInfluence()", consider)
        self.assertIn("influence:IsGivingTokensConsidered()", consider)
        self.assertIn("influence:SetGivingTokensConsidered(true)", consider)

    def test_the_first_civvis_envoy_blocker_sighting_dismisses_and_forces(self) -> None:
        handler = self.source.split("local blocker = currentBlocker(pid);", 1)[1].split(
            "-- Only if the same blocker", 1
        )[0]
        envoy = handler.split(
            'if name == "ENDTURN_BLOCKING_GIVE_INFLUENCE_TOKEN" then', 1
        )[1].split("\n\t\t\t\t\t\tend", 1)[0]
        self.assertIn("CivvisMarkEnvoyConsidered(player)", envoy)
        self.assertIn("dismissBlocker(pid, blocker)", envoy)
        self.assertIn("same_pass_forced = true", envoy)
        self.assertIn('REASON = "UserForced"', envoy)
        self.assertLess(
            envoy.index("CivvisMarkEnvoyConsidered(player)"),
            envoy.index("dismissBlocker(pid, blocker)"),
        )

    def test_the_civvis_envoy_order_arm_still_does_not_spend_or_clear(self) -> None:
        handler = self.source.split('if kind == "envoy" then', 1)[1].split(
            "\n\t-- ★★★★★ CIVVIS'S OWN POLICY", 1
        )[0]
        self.assertNotIn("CivvisMarkEnvoyConsidered", handler)
        self.assertNotIn("SetGivingTokensConsidered", handler)
        self.assertNotIn("envoySpendOrder", handler)


class PeacetimeWarFloorsTest(unittest.TestCase):
    """On a CIVVIS seat, the ladder's war floors require an actual war.

    `warTarget` is "who we would fight" and exists from the first met major, so
    gating the battering-ram entry and the ranged floor on it alone kept a
    permanent peacetime war footing on CIVVIS runs (41 ranged orders at peace,
    zero ever alive, run civvis-20260818T212725Z). The `warFooting` gate keys
    them on `warPressure`'s at-war read instead; `cfg.PeacetimeWarFloors` is
    the recorded control arm and legacy no-decider runs keep the old build-up.
    """

    @classmethod
    def setUpClass(cls) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        cls.ladder = source.split("local function chooseProduction", 1)[1].split(
            "THE ECONOMY GOES ABOVE THE OPEN-ENDED ARMY", 1
        )[0]

    def test_the_war_footing_gate_reads_a_real_war(self) -> None:
        self.assertIn(
            "local warFooting = atWar or not cfg.CivvisDecides"
            " or cfg.PeacetimeWarFloors;",
            self.ladder,
        )

    def test_the_ram_entry_and_ranged_floor_sit_behind_the_gate(self) -> None:
        ram = self.ladder.split('{ "UNIT_BATTERING_RAM", "siege" }', 1)[0]
        self.assertIn("warTarget ~= nil and warFooting and not losingWar", ram)
        ranged = self.ladder.split('pushRangedLandUnits("ranged")', 1)[0]
        self.assertIn(
            "if warTarget ~= nil and warFooting\n"
            "\t\t\tand (counts.ranged or 0) < (cfg.RangedFloor or 3) then",
            ranged,
        )


class MeleeStrikeCarriesTheAttackModifierTest(unittest.TestCase):
    """A melee ATTACK must be a MOVE_TO *with* the ATTACK modifier.

    ⚠ WITHOUT THE MODIFIER THE ARMY SWINGS AT AIR AND NOTHING SAYS SO.
    Measured over every control run this repository's seat has recorded:
    8,828 melee ATTACK orders were issued and 89 combats came back — a 1.0%
    landing rate — while RANGE_ATTACK, which needs no modifier, landed 520 of
    841 (61.8%). On run civvis-20260821T130446Z the seat ordered 208 melee
    attacks across 104 turns and fought ZERO of them; a barbarian Slinger held
    (65,25) from t36 to t40 under an "attack" order every turn, and the empire
    lost eight Settlers to raiders it never once hit.

    Firaxis's shipped `Civ6Common.lua:RequestMoveOperation` sets
    `PARAM_MODIFIERS = ATTACK + MOVE_IGNORE_UNEXPLORED_DESTINATION` before
    requesting MOVE_TO. Without `ATTACK` the engine reads a plain move, the
    pathfinder refuses to enter an occupied plot, and the unit walks next to
    the target and stops -- while `CanStartOperation` answers TRUE, so
    `operate` reports the order as given and no refusal is ever logged.
    """

    def _agent_source(self) -> str:
        return (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

    def test_the_attack_verb_sets_param_modifiers_before_requesting_move_to(self) -> None:
        source = self._agent_source()
        block = source.split(
            'if verb == "MOVE_TO" or verb == "ATTACK" or verb == "CAPTURE" then', 1
        )[1]
        block = block.split('local moved = operate(', 1)[0]

        self.assertIn("CivvisLedger.attackModifiers()", block)
        self.assertIn("params[UnitOperationTypes.PARAM_MODIFIERS] = modifiers", block)
        # The modifier belongs to ATTACK and CAPTURE alone: a plain MOVE_TO
        # that carried it would attack whatever happened to be standing on
        # the destination. CAPTURE is the same modifier for a move onto an
        # enemy civilian (a bare MOVE_TO walks next to it and stops — 65
        # sent, 0 captures across the 273 live runs that carried #2075).
        before_guard, guard = block.split('if verb == "ATTACK" or verb == "CAPTURE" then', 1)
        self.assertNotIn("PARAM_MODIFIERS", before_guard)
        self.assertIn("PARAM_MODIFIERS", guard)
        # Only a strike is entered in the ledger: a capture produces no combat
        # to match it against.
        outside_strike, strike = guard.split('if verb == "ATTACK" then', 1)
        self.assertNotIn("CivvisLedger.strike(", outside_strike)
        self.assertIn("CivvisLedger.strike(", strike)

    def test_the_modifier_resolves_the_shipped_pair_and_survives_their_absence(self) -> None:
        source = self._agent_source()
        helper = source.split("CivvisLedger.attackModifiers = function()", 1)[1]
        helper = helper.split("CivvisLedger.strike = function", 1)[0]

        self.assertIn("UnitOperationMoveModifiers.ATTACK", helper)
        self.assertIn(
            "UnitOperationMoveModifiers.MOVE_IGNORE_UNEXPLORED_DESTINATION", helper
        )
        # An absent enum must send the historical parameter table, not throw on
        # every attack for the rest of the game.
        self.assertIn("if attack == nil then return nil; end", helper)
        self.assertIn("if ignore == nil then return attack; end", helper)

    def test_the_helper_costs_no_main_chunk_local(self) -> None:
        """See `AgentChunkLocalLimitTest`: the file has no slots to spend."""
        source = self._agent_source()
        self.assertIn("CivvisLedger.attackModifiers = function()", source)
        self.assertNotIn("\nlocal attackModifiers", source)
        self.assertNotIn("\nlocal function attackModifiers", source)


class CityDispositionVerbsAreWiredTest(unittest.TestCase):
    """`KEEP`, `RAZE` and `LIBERATE` on a captured city go through the shipped
    DESTROY command with its directive flag, and the export names the city the
    host is waiting on.

    `Action::KeepCity` / `RazeCity` / `LiberateCity` are mandatory on the board
    and were untranslated on the bridge, so the host's default (the soft
    `CONSIDER_RAZE_CITY` blocker: keep) took every city. Firaxis's
    `Base/Assets/UI/Popups/RazeCity.lua:15-55` sets
    `tParameters[UnitOperationTypes.PARAM_FLAGS]` to a `CityDestroyDirectives`
    value and requests `CityCommandTypes.DESTROY` after `CanStartCommand` with
    the same table; `:71` finds the city with `GetNextCapturedCity()` and `:86`
    the loser with `GetJustConqueredFrom()`.
    """

    def _agent_source(self) -> str:
        return (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

    def _city_block(self) -> str:
        source = self._agent_source()
        handler = source.split("local function applyOrder", 1)[1]
        block = handler.split('if kind == "city" then', 1)[1]
        return block.split("\n\tend\n", 1)[0]

    def test_each_verb_is_a_destroy_directive_gated_by_can_start_command(self) -> None:
        block = self._city_block()
        self.assertIn('KEEP = "KEEP", RAZE = "RAZE", LIBERATE = "LIBERATE_FOUNDER",', block)
        self.assertIn("CityDestroyDirectives[directiveName]", block)
        self.assertIn("params[UnitOperationTypes.PARAM_FLAGS] = directive;", block)
        self.assertIn(
            "CityManager.CanStartCommand(city, CityCommandTypes.DESTROY, params);", block
        )
        self.assertIn('return false, "cannot_" .. string.lower(verb);', block)
        self.assertIn(
            "CityManager.RequestCommand(city, CityCommandTypes.DESTROY, params);", block
        )
        self.assertIn('RESTORE = "LIBERATE_PREVIOUS_OWNER",', block)
        # The founder who also held it before the occupation is that button too.
        self.assertIn(
            "return city:GetOwnerBeforeOccupation() == city:GetOriginalOwner();", block
        )
        self.assertIn('return false, "unknown_city_verb_" .. verb; end', block)
        self.assertIn('emit("city_disposition", {', block)

    def test_the_export_names_the_city_the_host_is_waiting_on(self) -> None:
        source = self._agent_source()
        export = source.split("local function exportState", 1)[1]
        self.assertIn("player:GetCities():GetNextCapturedCity();", export)
        record = export.split("cities[#cities + 1] = {\n", 1)[1].split("\n\t\t};", 1)[0]
        self.assertIn("pendingCaptureId == try(function() return city:GetID(); end, nil))", record)
        self.assertIn("try(function() return city:GetJustConqueredFrom(); end, nil)", record)
        self.assertIn(
            "original_owner = try(function() return city:GetOriginalOwner(); end, nil),", record
        )

    def test_the_branch_costs_no_main_chunk_local(self) -> None:
        """See `AgentChunkLocalLimitTest`: the file has no slots to spend."""
        source = self._agent_source()
        for name in ("pendingCapture", "directive", "city_disposition"):
            self.assertNotIn(f"\nlocal {name}", source)
            self.assertNotIn(f"\nlocal function {name}", source)


class SwapVerbIsWiredTest(unittest.TestCase):
    """`SWAP` must resolve `UNITOPERATION_SWAP_UNITS` and request it the way the
    shipped UI does.

    `Action::Swap` was legal in the engine since `do_swap` and priced positive
    on the arena (docs/LIVE_TACTICS.md §18), and the bridge dropped every one
    as `unit_action_untranslated`. Firaxis's `Civ6Common.lua:160-161` requests
    the operation with the destination plot as PARAM_X/PARAM_Y after a
    four-argument `CanStartOperation(kUnit, SWAP_UNITS, nil, tParameters)`;
    the mod's `canOperate` is that call, so the check and the request carry
    the same parameters and a decline is a named refusal.
    """

    def _agent_source(self) -> str:
        return (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

    def test_the_operation_is_resolved_once_in_resolve_actions(self) -> None:
        source = self._agent_source()
        resolver = source.split("local function resolveActions()", 1)[1]
        resolver = resolver.split("local resolved, missing = {}, {};", 1)[0]
        self.assertIn('"UNITOPERATION_SWAP_UNITS",', resolver)

    def test_a_coastal_raid_uses_the_shipped_positional_operation(self) -> None:
        """`Base/Assets/UI/WorldInput.lua:2331-2353`."""
        source = self._agent_source()
        block = source.split("CivvisWmd.coastalRaid = function", 1)[1].split("end;", 1)[0]
        self.assertIn('OP["UNITOPERATION_COASTAL_RAID"]', block)
        self.assertIn("params[UnitOperationTypes.PARAM_X] = x;", block)
        self.assertIn("params[UnitOperationTypes.PARAM_Y] = y;", block)
        self.assertIn("refuseWarStarter", block)
        self.assertIn("if not operate(unit, hash, params) then return false", block)
        operate = source.split("local function operate(unit, hash, params)", 1)[1].split("\nend\n", 1)[0]
        self.assertLess(operate.index("if not canOperate(unit, hash, params) then return false"),
                        operate.index("UnitManager.RequestOperation(unit, hash, params)"))

    def test_a_carrier_launch_names_the_weapon_and_the_war_it_would_start(self) -> None:
        """`Base/Assets/UI/WorldInput.lua:2143` and `:2162-2168`."""
        source = self._agent_source()
        block = source.split("CivvisWmd.fromUnit = function", 1)[1]
        block = block.split("CivvisWmd.fromSilo", 1)[0]
        self.assertIn('OP["UNITOPERATION_WMD_STRIKE"]', block)
        self.assertIn("params[UnitOperationTypes.PARAM_WMD_TYPE] = device.Index;", block)
        self.assertIn("refuseWarStarter(unit, subject, weapon, x, y, turn, device.Index)", block)
        self.assertIn("IsAttackChangeWarState(actor:GetComponentID(), x, y, weapon)", source)

    def test_a_silo_launch_is_a_city_command_aimed_from_the_silo(self) -> None:
        """`Base/Assets/UI/WorldInput.lua:2264-2272`."""
        source = self._agent_source()
        block = source.split("CivvisWmd.fromSilo = function", 1)[1]
        block = block.split("local function applyOrder", 1)[0]
        for parameter in ("PARAM_X0] = sx", "PARAM_Y0] = sy", "PARAM_X1] = x", "PARAM_Y1] = y"):
            self.assertIn(f"params[CityCommandTypes.{parameter};", block)
        self.assertIn("CityManager.CanStartCommand(city, CityCommandTypes.WMD_STRIKE, params)", block)
        self.assertIn("CityManager.RequestCommand(city, CityCommandTypes.WMD_STRIKE, params)", block)

    def test_every_unit_verb_the_bridge_sends_has_a_handler(self) -> None:
        """A verb the mod has no arm for fails at the `unknown_op_` tail, live."""
        import re

        source = self._agent_source()
        bridge = Path(__file__).resolve().parents[1] / "src/bin"
        modules = [bridge / "civvis_orders.rs", *(bridge / "civvis_orders").rglob("*.rs")]
        literals = re.findall(
            r'kind: "unit",\s*subject: [^\n]*\s*verb: Some\("([A-Z_]+)"\.to_string\(\)\)',
            "".join(module.read_text(encoding="utf-8") for module in modules),
        )
        # The translation table: `bridge.act(*unit, "FOUND_CITY")`.
        calls = re.findall(
            r'\b(?:act|aim|join|unit)\(\s*\*?\w+,\s*"([A-Z_]+)"',
            (bridge / "civvis_orders/translation.rs").read_text(encoding="utf-8"),
        )
        self.assertGreater(len(literals), 1, "the scan found the bridge's literals")
        self.assertGreater(len(calls), 25, "the scan found the table's unit orders")
        unit_orders = literals + calls
        for verb in sorted(set(unit_orders)):
            handled = f'"{verb}"' in source or f'"UNITOPERATION_{verb}"' in source
            self.assertTrue(handled, f"the mod has no handler for the bridge's {verb}")

    def test_the_swap_verb_checks_then_requests_with_the_partners_plot(self) -> None:
        source = self._agent_source()
        handler = source.split("local function applyOrder", 1)[1]
        block = handler.split('if verb == "SWAP" then', 1)[1]
        block = block.split("\n\t\tend\n", 1)[0]

        self.assertIn('if x == nil or y == nil then return false, "no_dest"; end', block)
        self.assertIn('local hash = OP["UNITOPERATION_SWAP_UNITS"];', block)
        self.assertIn("params[UnitOperationTypes.PARAM_X] = x;", block)
        self.assertIn("params[UnitOperationTypes.PARAM_Y] = y;", block)
        # The gate and the request carry the same parameter table, and a
        # decline is named rather than swallowed.
        self.assertIn(
            'if not canOperate(unit, hash, params) then return false, "cannot_swap"; end',
            block,
        )
        self.assertIn("return operate(unit, hash, params), verb;", block)
        # A swap is never a war starter and never reach-capped: neither helper
        # is consulted on this branch.
        self.assertNotIn("refuseWarStarter", block)
        self.assertNotIn("capToTurn", block)

    def test_the_queue_expects_the_unit_on_the_partners_plot(self) -> None:
        source = self._agent_source()
        expect = source.split("CivvisQueue.expectFor = function(row)", 1)[1]
        expect = expect.split("end;", 1)[0]
        for verb in ("MOVE_TO", "SWAP", "REBASE", "PARADROP", "MOVE_JUMP"):
            self.assertIn(f'verb == "{verb}"', expect)

    def test_the_branch_costs_no_main_chunk_local(self) -> None:
        """See `AgentChunkLocalLimitTest`: the file has no slots to spend."""
        source = self._agent_source()
        self.assertNotIn("\nlocal swap", source)
        self.assertNotIn("\nlocal function swap", source)


class AirVerbsAreWiredTest(unittest.TestCase):
    """`AIR_ATTACK`, `REBASE` and `PATROL` resolve the shipped air operations
    and request each the way the shipped `WorldInput.lua` does.

    `Action::AirStrike` / `AirRebase` / `AirPatrol` were legal in the engine
    and the bridge dropped every one as `unit_action_untranslated`. Firaxis's
    `WorldInput.lua:2077-2078` (`UnitAirAttack`), `:2418-2419`
    (`AirUnitDeploy`) and `:2486-2487` (`AirUnitReBase`) request
    `UNITOPERATION_AIR_ATTACK` / `DEPLOY` / `REBASE` with the plot as
    PARAM_X/PARAM_Y after a four-argument `CanStartOperation(unit, OP, nil,
    tParameters)`; there is no `AIR_PATROL` row in
    `Base/Assets/Gameplay/Data/UnitOperations.xml`, so a fighter's patrol is
    the shipped Deploy. The mod's `canOperate` is that call, so the check and
    the request carry the same parameters and a decline is a named refusal.
    """

    def _agent_source(self) -> str:
        return (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

    def _air_block(self) -> str:
        source = self._agent_source()
        handler = source.split("local function applyOrder", 1)[1]
        block = handler.split(
            'if verb == "AIR_ATTACK" or verb == "REBASE" or verb == "PATROL" then', 1
        )[1]
        return block.split("\n\t\tend\n", 1)[0]

    def test_the_three_operations_are_resolved_once_in_resolve_actions(self) -> None:
        source = self._agent_source()
        resolver = source.split("local function resolveActions()", 1)[1]
        resolver = resolver.split("local resolved, missing = {}, {};", 1)[0]
        for operation in (
            "UNITOPERATION_AIR_ATTACK",
            "UNITOPERATION_REBASE",
            "UNITOPERATION_DEPLOY",
        ):
            self.assertIn(f'"{operation}"', resolver)
        # No invented row: the shipped table has no AIR_PATROL.
        self.assertNotIn("UNITOPERATION_AIR_PATROL", source)

    def test_each_verb_checks_then_requests_with_the_plot(self) -> None:
        block = self._air_block()
        self.assertIn('if x == nil or y == nil then return false, "no_dest"; end', block)
        self.assertIn('local opName = "UNITOPERATION_AIR_ATTACK";', block)
        self.assertIn('if verb == "REBASE" then opName = "UNITOPERATION_REBASE"; end', block)
        self.assertIn('if verb == "PATROL" then opName = "UNITOPERATION_DEPLOY"; end', block)
        self.assertIn('if hash == nil then return false, "unknown_op_" .. verb; end', block)
        self.assertIn("params[UnitOperationTypes.PARAM_X] = x;", block)
        self.assertIn("params[UnitOperationTypes.PARAM_Y] = y;", block)
        # The gate and the request carry the same parameter table, and a
        # decline is named `cannot_<verb>` rather than swallowed.
        self.assertIn("if not canOperate(unit, hash, params) then", block)
        self.assertIn('return false, "cannot_" .. string.lower(verb);', block)
        self.assertIn("local accepted = operate(unit, hash, params);", block)
        self.assertIn("return accepted, verb;", block)
        # An air operation is one hop; nothing here is reach-capped.
        self.assertNotIn("capToTurn", block)

    def test_only_the_strike_is_a_war_starter_and_a_ledger_strike(self) -> None:
        block = self._air_block()
        self.assertIn(
            "CivvisLedger.refuseWarStarter(unit, subject, verb, x, y, turn)", block
        )
        self.assertIn("CivvisLedger.strike(unit, subject, verb, x, y, turn);", block)
        # Both ledger calls sit under an AIR_ATTACK guard: nothing before the
        # first guard names either, so REBASE and PATROL — an aircraft moving
        # between friendly plots — start no war and record no strike.
        unguarded = block.split('if verb == "AIR_ATTACK" then', 1)[0]
        self.assertNotIn("refuseWarStarter", unguarded)
        self.assertNotIn("CivvisLedger.strike(", unguarded)
        # The strike is recorded before the request, as RANGE_ATTACK's is, so
        # the preview and the combat frame count follow the sortie.
        self.assertLess(
            block.index("CivvisLedger.strike("), block.index("local accepted = operate(unit, hash, params)")
        )
        # A sortie at a city arms a strike-frame ticket before the request,
        # as RANGE_ATTACK's shot does, so the frame waits for the bomb to
        # land; a refused request releases it at once.
        self.assertIn("strikeTicket = CivvisFrames.startStrike(pid, subject, turn, x, y);", block)
        self.assertIn("Map.GetPlot(x, y):IsCity()", block)
        self.assertLess(
            block.index("CivvisFrames.startStrike("), block.index("local accepted = operate(unit, hash, params)")
        )
        self.assertIn("if not accepted then CivvisFrames.finishStrike(strikeTicket); end", block)
        # A refused strike files the same event RANGE_ATTACK does, so the
        # decider's blocked_strikes keeps the pair off the next frame.
        self.assertIn('emit("range_attack_refused", {', block)
        self.assertIn("why = refusalReason(unit, hash, params),", block)

    def test_the_queue_treats_an_air_attack_as_a_strike_and_expects_a_rebase(self) -> None:
        source = self._agent_source()
        strike = source.split("CivvisQueue.isStrike = function(row)", 1)[1].split("end;", 1)[0]
        self.assertIn('verb == "AIR_ATTACK"', strike)
        expect = source.split("CivvisQueue.expectFor = function(row)", 1)[1].split("end;", 1)[0]
        self.assertIn('verb == "REBASE"', expect)

    def test_the_own_unit_export_carries_the_live_range(self) -> None:
        source = self._agent_source()
        own_units = source.split("units[#units + 1] = {", 1)[1].split("\n\t\t};", 1)[0]
        self.assertIn("range = try(function() return unit:GetRange(); end, nil),", own_units)

    def test_the_branch_costs_no_main_chunk_local(self) -> None:
        """See `AgentChunkLocalLimitTest`: the file has no slots to spend."""
        source = self._agent_source()
        for name in ("air", "rebase", "patrol", "opName"):
            self.assertNotIn(f"\nlocal {name}", source)
            self.assertNotIn(f"\nlocal function {name}", source)


class PreviewOrderAnswersWithoutExecutingTest(unittest.TestCase):
    """A `preview` order is priced by the host and never fought.

    The decider could read the host's price of a blow only after committing
    to it: `CivvisLedger.preview` (the shipped `UnitPanel.lua:3924`
    `CombatManager.SimulateAttackInto` call) ran only inside
    `CivvisLedger.strike`, at issue time. The `preview` kind asks the same
    question on its own and answers with a `preview` event; nothing may be
    requested on that branch, and an unanswerable ask is a named refusal.
    """

    def _branch(self) -> str:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        handler = source.split("local function applyOrder", 1)[1]
        block = handler.split('if kind == "preview" then', 1)[1]
        return block.split("\n\tend\n", 1)[0]

    def test_the_preview_kind_calls_the_ledger_preview_and_emits_it(self) -> None:
        block = self._branch()
        self.assertIn("local unit = liveUnit(pid, subject);", block)
        self.assertIn('if verb ~= "ATTACK" and verb ~= "RANGE_ATTACK" then', block)
        self.assertIn('if x == nil or y == nil then return false, "preview_no_target"; end', block)
        self.assertIn("local preview = CivvisLedger.preview(unit, verb, x, y);", block)
        self.assertIn('if preview == nil then return false, "preview_unavailable"; end', block)
        self.assertIn('emit("preview", {', block)
        for field in ("turn = turn", "frame = ", "unit = subject", "verb = verb",
                      "x = x, y = y", "preview = preview"):
            self.assertIn(field, block)
        self.assertIn('return true, "PREVIEW";', block)

    def test_the_preview_kind_requests_nothing(self) -> None:
        block = self._branch()
        for forbidden in ("operate(", "RequestOperation", "RequestCommand",
                          "CivvisLedger.strike(", "refuseWarStarter", "commandUnit("):
            self.assertNotIn(forbidden, block)

    def test_the_branch_costs_no_main_chunk_local(self) -> None:
        """See `AgentChunkLocalLimitTest`: the file has no slots to spend."""
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        self.assertNotIn("\nlocal preview", source)
        self.assertNotIn("\nlocal function preview", source)


class AgentChunkLocalLimitTest(unittest.TestCase):
    """The agent's main chunk must stay inside Lua's 200-local ceiling.

    ⚠ THIS IS A SILENT, TOTAL FAILURE, which is why it is worth a test. Lua
    allows 200 local variables per function and the mod's main chunk is one
    function, currently within single digits of the limit. Crossing it is a
    compile error, and a mod script that fails to compile writes NOTHING to any
    log -- the context loads, the script dies at parse time, and the run is
    indistinguishable from a game where CIVVIS simply never decided anything.
    `civ6_preflight.py` catches this with `luac -p`, but only on a host that
    has `luac` installed; this catches it everywhere, including CI.

    A file-scope `local` is almost always avoidable: nest the helper, hang the
    value off an existing table, or reuse a neighbouring one.
    """

    # `luac -l` reports one more register than this source proxy counts (the
    # current file is 198 locals / 199 slots). Keep the proxy below Lua's
    # 200-slot ceiling so the next file-scope local fails in CI as well.
    LIMIT = 199

    def test_main_chunk_locals_stay_under_the_limit(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        count = 0
        for line in source.splitlines():
            if not line.startswith("local "):
                continue  # indented locals belong to a nested scope
            rest = line[len("local "):]
            if rest.startswith("function "):
                count += 1
                continue
            names = rest.split("=", 1)[0]
            count += len([n for n in names.split(",") if n.strip()])
        self.assertLess(
            count,
            self.LIMIT,
            f"CivvisControlAgent.lua declares {count} main-chunk locals; Lua "
            f"allows {self.LIMIT} and the mod would fail to compile in-game "
            f"with no log line anywhere. Nest a helper instead of adding one.",
        )


class TheProductionRepairSaysWhenItFails(unittest.TestCase):
    """⚠⚠⚠ THE REPAIR HAD NEVER ONCE FIRED, AND NOTHING SAID SO.

    Answering `ENDTURN_BLOCKING_PRODUCTION` with `civvis_complete` over a city
    that has nothing queued parks the Game Core, so the handler calls
    `driveProduction(..., true)` first and appends `+produced:N`. Measured over
    the twelve runs of 2026-08-30: **87 such blockers answered, zero carrying
    `+produced:`, and 40 of them answered while a city genuinely had
    `producing_hash == 0` in that turn's exported state.**

    `set == 0` is the right answer on a complete board and the wrong one on a
    board with an empty city, and the ledger could not tell them apart — the fix
    was unfalsifiable from outside the game. `+empty:N` names the failure.
    """

    def _claim_site(self) -> str:
        """The arm that answers an owned blocker `civvis_complete`.

        ⚠ NOT sliced on `driveProduction(player, turn, true)`: the residual
        answers path calls it too, earlier in the file, so slicing on the call
        finds that one instead. `+produced:` is unique to this site.
        """
        source = (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()
        start = source.index('answered = "civvis_complete";')
        return source[start:source.index('"+empty:"', start) + 400]

    def test_a_drive_that_filled_nothing_counts_what_it_left(self) -> None:
        site = self._claim_site()
        self.assertIn("driveProduction(player, turn, true)", site)
        self.assertIn('"+produced:"', site)
        self.assertIn('"+empty:"', site)
        # The count is only taken when the drive filled nothing: a board it
        # repaired must not also be reported as empty.
        self.assertLess(site.index('"+produced:"'), site.index('"+empty:"'))

    def test_the_count_reads_the_queue_and_changes_nothing(self) -> None:
        """Read-only: it must not issue a build of its own, or it becomes a
        second production path competing with the ladder."""
        site = self._claim_site()
        tail = site[site.index('"+produced:"'):]
        self.assertIn("GetCurrentProductionTypeHash", tail)
        self.assertNotIn("RequestOperation", tail)
        self.assertNotIn("buildParams", tail)


class TheLeaderIsMeasuredAgainstTheWholeField(unittest.TestCase):
    """⚠⚠⚠ `rival_best` IS THE BEST RIVAL WE HAVE MET, NOT THE LEADER.

    The operator's abandon rule is "under 60% of the leader's score at turn 150
    or later" and reads that number, but a seat that has met two of five majors
    is compared against the best of two. Rivals MET at turn 150 across the twelve
    abandons of 2026-08-30, out of five:

        3, 2, 5, 2, 3, 4, 4, 4, 3, 2, 1, 2

    Exactly one run had met the whole field; one had met a single rival. The rule
    is therefore systematically lenient — the true leader is often unmet, our
    recorded ratio flatters us, and games play on that the rule would have
    called. The error is in the safe direction, but it is not what the rule says.

    `rival_best_all` is the same maximum over every alive major. REPORTING ONLY:
    nothing decides on it, so the gap can be measured before a rule is changed.
    """

    def _source(self) -> str:
        return (install.MOD_SOURCE / "CivvisControlAgent.lua").read_text()

    def test_the_all_majors_maximum_is_reported(self) -> None:
        source = self._source()
        self.assertIn("rival_best_all = rivalTopAll", source)
        self.assertIn("majors = majorCount", source)

    def test_the_met_only_maximum_still_gates_on_hasmet(self) -> None:
        """The decision number must not change: `rival_best` stays met-only."""
        fn = self._source().split("local function rivalBest", 1)[1].split("\nend", 1)[0]
        self.assertIn("HasMet", fn)
        # `allBest` is accumulated OUTSIDE the HasMet branch, `best` inside it.
        self.assertLess(fn.index("allBest == nil or score > allBest"),
                        fn.index("HasMet"))
        self.assertLess(fn.index("HasMet"),
                        fn.index("best == nil or score > best"))


class TheHaltHandsBackAVanillaApp(unittest.TestCase):
    """`gamelock.py --halt` removes the control mod along with stopping games.

    The mod is a per-run installation: left behind after 2026-08-31's halt it
    loaded into the operator's MANUAL Civilization VI session, opened their
    hand-started game on turn 2, and crashed it on restart. The halt is the
    'a human wants the machine' signal, so it restores the vanilla bundle;
    `civ6_play` reinstalls at the next verification run.
    """

    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.game = self.root / "install"
        self.game.mkdir()
        self.index = self.root / "user" / "Mods.sqlite"
        self.mods = self.index.parent / "Mods"
        self.mods.mkdir(parents=True)
        self.index.write_text("test index")

    def _halt(self) -> str:
        import os
        import subprocess

        # Uninstall also removes user copies and drops Mods.sqlite. Both
        # locations resolve independently of the installation's DLC folder.
        halt_marker = self.root / "halt.json"
        env = dict(
            os.environ,
            CIV6_INSTALL=str(self.game),
            CIV6_USER_DIR=str(self.index.parent),
            CIV6_USER_MODS=str(self.mods),
            CIVVIS_GAME_LOCK_DIR=str(self.root / "lock"),
            CIVVIS_OPERATOR_HALT_FILE=str(halt_marker),
        )
        done = subprocess.run(
            [sys.executable,
             str(Path(__file__).resolve().parent / "civ6_control" / "gamelock.py"),
             "--halt", "--reason", "test"],
            env=env, capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr or done.stdout)
        self.assertTrue(halt_marker.is_file(), "the halt marker must persist")
        self.assertNotIn("uninstall failed", done.stdout)
        return done.stdout

    def test_halt_uninstalls_the_installed_mod(self) -> None:
        planted = self.game / "DLC" / install.MOD_NAME
        planted.mkdir(parents=True)
        (planted / "config.json").write_text("{}\n")
        user_copy = self.mods / install.MOD_NAME
        user_copy.mkdir()
        (user_copy / "CivvisControl.modinfo").write_text("<Mod/>")

        # Simulate running the suite with a second, active profile.
        other = self.root / "other"
        mod = other / "Mods" / install.MOD_NAME / "CivvisControl.modinfo"
        mod.parent.mkdir(parents=True)
        mod.write_text("<Mod/>")
        (other / "Mods.sqlite").write_text("other index")
        with patch.dict("os.environ", CIV6_USER_DIR=str(other), CIV6_USER_MODS=str(other / "Mods")):
            output = self._halt()
        self.assertEqual((other / "Mods.sqlite").read_text(), "other index")
        self.assertEqual(mod.read_text(), "<Mod/>")
        self.assertFalse(planted.exists(), output)
        self.assertFalse(user_copy.exists(), output)
        self.assertFalse(self.index.exists(), "removing DLC must drop the test index")
        self.assertIn("vanilla", output)

    def test_halt_stands_when_there_is_nothing_to_uninstall(self) -> None:
        self._halt()
        self.assertEqual(self.index.read_text(), "test index")


class HotseatWatchInstallTest(unittest.TestCase):
    """`tools/civ6_hotseat.py --watch`: the overlay (CivvisWatch.lua/.xml) and
    its AddUserInterfaces action are in that game's install and in no other.
    What the overlay does is mod/hotseat_watch_test.lua's."""

    #: A person at seat 0 and CIVVIS at 1 and 2, as the launcher writes it.
    TABLE = {"RunTag": "hotseat-w", "Play": True, "CivvisDecides": True, "Hotseat": True,
             "HotseatSeats": [1, 2], "HotseatHumanSeats": [0], "HotseatStubSeats": [],
             "HotseatNames": {"1": "CIVVIS jack 1", "2": "CIVVIS jack 2"}}
    WATCH = {"HotseatWatch": True, "HotseatWatchPace": 1.5, "HotseatWatchBudget": 75.0,
             "HotseatWatchMinPace": 0.35, "HotseatWatchRound": True}
    FILES = ("CivvisWatch.lua", "CivvisWatch.xml")

    def install(self, config: dict) -> Path:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        with patch.object(install, "check_syntax", return_value=None):
            install._write_mod(Path(tmp.name), dict(config))
        return Path(tmp.name)

    def test_only_a_harness_run_hotseat_game_that_asked_wants_it(self) -> None:
        watched = dict(self.TABLE, **self.WATCH)
        self.assertTrue(install.hotseat_watch_wanted(watched))
        for name, config in {
            "single player": {"RunTag": "civvis-solo", "Play": True, "HotseatWatch": True},
            "a hotseat game that did not ask": self.TABLE,
            "a key that is not true": dict(watched, HotseatWatch="yes"),
            "a hotseat game with no CIVVIS seat": dict(watched, HotseatSeats=[]),
            "the person-facing install (--manual-lobby)": dict(watched, RequireHarness=True,
                                                                HarnessRun="hotseat-w"),
        }.items():
            with self.subTest(name):
                self.assertFalse(install.hotseat_watch_wanted(config))

    def test_the_watch_is_in_a_watch_install_and_no_other(self) -> None:
        import xml.etree.ElementTree as ET

        watched = dict(self.TABLE, **self.WATCH)
        for name, config in {
            "single player": {"RunTag": "civvis-solo", "Play": True, "CivvisDecides": True},
            "a plain hotseat game": self.TABLE,
            "a plain hotseat game with see-through": dict(self.TABLE, HotseatCover=True,
                                                          HotseatSeeThrough=True),
            "a key that is not true": dict(watched, HotseatWatch="yes"),
            "the person-facing install (--manual-lobby)": dict(watched, RequireHarness=True,
                                                                HarnessRun="hotseat-w"),
        }.items():
            with self.subTest(name):
                out = self.install(config)
                for file in self.FILES:
                    self.assertFalse((out / file).exists(), file)
                modinfo = out / "CivvisControl.modinfo"
                self.assertNotIn("CivvisWatch", modinfo.read_text())
        out = self.install(watched)
        tree = ET.parse(out / "CivvisControl.modinfo").getroot()
        listed = {f.text for f in tree.find("./Files")}
        for file in self.FILES:
            self.assertTrue((out / file).is_file(), file)
            self.assertIn(file, listed)
        actions = tree.findall("./InGameActions/AddUserInterfaces[@id='CivvisWatchUI']")
        self.assertEqual(len(actions), 1)
        self.assertEqual(actions[0].findtext("./Properties/Context"), "InGame")
        self.assertEqual([f.text for f in actions[0].findall("File")], ["CivvisWatch.xml"])
        # Every file an action names is listed, or the game drops the action.
        for action in tree.find("./InGameActions"):
            for named in action.findall("File"):
                self.assertIn(named.text, listed)
        # The seat agents' own contexts are still there beside it.
        contexts = {f.text for f in tree.findall("./InGameActions/AddUserInterfaces/File")}
        self.assertTrue({"CivvisControlAgentSeat1.xml", "CivvisControlAgentSeat2.xml"} <= contexts)

    def test_the_installed_overlay_reads_the_runs_settings(self) -> None:
        import xml.etree.ElementTree as ET

        watched = dict(self.TABLE, **self.WATCH)
        out = self.install(watched)
        source = (install.MOD_SOURCE / "CivvisWatch.lua").read_text()
        script = (out / "CivvisWatch.lua").read_text()
        # The config prelude first (its `local cfg = CivvisControlConfig` reads
        # it), then the script as every other installed script is.
        self.assertTrue(script.startswith(install.prelude(watched)))
        self.assertEqual(script, install.prelude(watched) + install.installed_lua(source))
        head = script.split("}\n", 1)[0]
        for line in ("HotseatWatch = true,", "HotseatWatchPace = 1.5,", "Hotseat = true,",
                     'RunTag = "hotseat-w",', f"HotseatSeats = {install.lua_value([1, 2])},"):
            self.assertIn(line, head)
        self.assertIn("local cfg = CivvisControlConfig or {};", source)
        # The layout is installed as written and is well-formed.
        xml = (out / "CivvisWatch.xml").read_text()
        self.assertEqual(xml, (install.MOD_SOURCE / "CivvisWatch.xml").read_text())
        root = ET.fromstring(xml)
        self.assertEqual(root.tag, "Context")
        # Every CIVVIS seat's agent is given the same keys (`CivvisPace`).
        for seat in (1, 2):
            head = (out / f"CivvisControlAgentSeat{seat}.lua").read_text().split("}\n", 1)[0]
            self.assertIn("HotseatWatch = true,", head)
            self.assertIn("HotseatWatchPace = 1.5,", head)


class HotseatPersonBoardInstallTest(unittest.TestCase):
    """`tools/civ6_hotseat.py --person-board`: the script that writes the
    person's own board (CivvisPersonBoard.lua/.xml) and its AddUserInterfaces
    action are in that game's install and in no other. What the script writes
    is mod/person_board_test.lua's."""

    #: A person at seat 0 and CIVVIS at 1 and 2, as the launcher writes it.
    TABLE = HotseatWatchInstallTest.TABLE
    FILES = ("CivvisPersonBoard.lua", "CivvisPersonBoard.xml")

    install = HotseatWatchInstallTest.install

    def others(self, asked: dict) -> dict:
        return {
            "single player": {"RunTag": "civvis-solo", "Play": True, "HotseatPersonBoard": True},
            "a hotseat game that did not ask": self.TABLE,
            "a key that is not true": dict(asked, HotseatPersonBoard="yes"),
            "a table with nobody at it": dict(asked, HotseatHumanSeats=[]),
            "a hotseat game with no CIVVIS seat": dict(asked, HotseatSeats=[]),
            "the person-facing install (--manual-lobby)": dict(asked, RequireHarness=True,
                                                                HarnessRun="hotseat-w"),
        }

    def test_only_a_harness_run_game_a_person_plays_that_asked_wants_it(self) -> None:
        asked = dict(self.TABLE, HotseatPersonBoard=True)
        self.assertTrue(install.hotseat_person_board_wanted(asked))
        for name, config in self.others(asked).items():
            with self.subTest(name):
                self.assertFalse(install.hotseat_person_board_wanted(config))

    def test_the_board_is_written_under_a_run_no_seat_reader_takes_for_a_seat(self) -> None:
        self.assertEqual(install.hotseat_person_tag("hotseat-w", 0), "hotseat-w-own0")
        # The same words in the game (`CivvisPersonBoard.run`).
        source = (install.MOD_SOURCE / "CivvisPersonBoard.lua").read_text()
        self.assertIn('return GAME_RUN .. "-own" .. tostring(pid);', source)
        # A CIVVIS seat's run is `<tag>-p<seat>`, and its readers find a game's
        # seats by that name (`people_elo`, `hotseat_wait`): never this one.
        tag = install.hotseat_person_tag("hotseat-w", 0)
        self.assertFalse(Path(tag).match("hotseat-w-p*"))
        self.assertNotIn(tag, {install.hotseat_seat_tag("hotseat-w", seat) for seat in range(64)})

    def test_the_script_is_in_an_install_that_asked_and_no_other(self) -> None:
        import xml.etree.ElementTree as ET

        asked = dict(self.TABLE, HotseatPersonBoard=True)
        for name, config in self.others(asked).items():
            with self.subTest(name):
                out = self.install(config)
                for file in self.FILES:
                    self.assertFalse((out / file).exists(), file)
                self.assertNotIn("CivvisPersonBoard", (out / "CivvisControl.modinfo").read_text())
        out = self.install(asked)
        tree = ET.parse(out / "CivvisControl.modinfo").getroot()
        listed = {f.text for f in tree.find("./Files")}
        for file in self.FILES:
            self.assertTrue((out / file).is_file(), file)
            self.assertIn(file, listed)
        actions = tree.findall("./InGameActions/AddUserInterfaces[@id='CivvisPersonBoardUI']")
        self.assertEqual(len(actions), 1)
        self.assertEqual(actions[0].findtext("./Properties/Context"), "InGame")
        self.assertEqual([f.text for f in actions[0].findall("File")], ["CivvisPersonBoard.xml"])
        # Every file an action names is listed, or the game drops the action.
        for action in tree.find("./InGameActions"):
            for named in action.findall("File"):
                self.assertIn(named.text, listed)
        # The seat agents' own contexts are still there beside it, and the
        # person's seat still has none: nothing plays it.
        contexts = {f.text for f in tree.findall("./InGameActions/AddUserInterfaces/File")}
        self.assertTrue({"CivvisControlAgentSeat1.xml", "CivvisControlAgentSeat2.xml"} <= contexts)
        self.assertNotIn("CivvisControlAgentSeat0.xml", contexts)
        self.assertFalse((out / "CivvisControlAgentSeat0.lua").exists())

    def test_the_installed_script_reads_the_runs_settings(self) -> None:
        import xml.etree.ElementTree as ET

        asked = dict(self.TABLE, HotseatPersonBoard=True)
        out = self.install(asked)
        source = (install.MOD_SOURCE / "CivvisPersonBoard.lua").read_text()
        script = (out / "CivvisPersonBoard.lua").read_text()
        self.assertEqual(script, install.prelude(asked) + install.installed_lua(source))
        head = script.split("}\n", 1)[0]
        for line in ("HotseatPersonBoard = true,", "Hotseat = true,", 'RunTag = "hotseat-w",',
                     f"HotseatHumanSeats = {install.lua_value([0])},"):
            self.assertIn(line, head)
        self.assertIn("local cfg = CivvisControlConfig or {};", source)
        xml = (out / "CivvisPersonBoard.xml").read_text()
        self.assertEqual(xml, (install.MOD_SOURCE / "CivvisPersonBoard.xml").read_text())
        self.assertEqual(ET.fromstring(xml).tag, "Context")

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_dev_playtesting_shares_empire_totals_but_keeps_the_persons_map(self) -> None:
        import subprocess

        asked = dict(self.TABLE, HotseatPersonBoard=True, HotseatSeatLanes={"1": "science", "2": "culture"})
        other = self.install(dict(asked, HotseatPersonName="guest"))
        self.assertNotIn("function CivvisK.mirrorStandings", (other / self.FILES[0]).read_text())
        out = self.install(dict(asked, HotseatPersonName="Dev"))
        # Run the installed context. An unmet player's Production changes
        # without a single change to the board that the person sees.
        probe = """
local p = CivvisPersonBoard
local production = 25
local city = {GetYield = function() return production end,
    GetBuildings = function() return {} end, GetPopulation = function() return 5 end}
local function collection(items) return {Members = function() return ipairs(items) end} end
Game = {GetCurrentGameTurn = function() return 12 end}
GameInfo = {Buildings = function() return ipairs({}) end}
YieldTypes = {PRODUCTION = 1, FOOD = 2}
PlayerManager = {GetAliveMajorIDs = function() return {0, 1} end,
    GetAliveMinors = function() return {} end}
Players = {}
for i = 0, 1 do
    Players[i] = {GetID = function() return i end,
        GetCities = function() return collection(i == 0 and {} or {city, city}) end,
        GetUnits = function() return collection({}) end}
end
p.plots = function() return {}, 4, 4, 0 end
local events = {}
p.emit = function(run, kind, fields)
    if run == p.run(0) then events[#events + 1] = {kind, fields} end
end
local function check(frame)
    assert(p.publish(0, "test"))
    local report, board = events[#events - 2], events[#events - 1]
    assert(report[1] == "mirror_standings" and board[1] == "state")
    assert(report[2].frame == frame and board[2].frame == frame and report[2].turn == 12)
    assert(report[2].rows[2].production == 2 * production and report[2].rows[2].cities == 2)
    assert(report[2].rows[2].hotseat_lane == "science" and not report[2].rows[1].hotseat_lane)
    assert(#board[2].rivals == 0 and board[2].rows == nil)
    assert(not p.publish(0, "unchanged"))
end
check(0)
production = 31.5
check(1)
"""
        code = (out / self.FILES[0]).read_text(encoding="utf-8") + "\n" + probe
        subprocess.run([LUA, "-"], input=code.encode("utf-8"), check=True)

    def test_the_script_holds_no_call_that_plays(self) -> None:
        # What it may call is in mod/person_board_test.lua (it is handed
        # nothing else); this names what must never be written into it.
        source = "\n".join(line for line in (install.MOD_SOURCE / "CivvisPersonBoard.lua")
                           .read_text().splitlines() if not line.lstrip().startswith("--"))
        for call in ("UnitManager", "RequestOperation", "RequestCommand", "RequestAction",
                     "RequestPolicyChanges", "SetInputHandler", "LookAtPlot", "SetInterfaceMode",
                     "EndTurn", "DB.Query", "ExposedMembers", "LuaEvents", "Network."):
            self.assertNotIn(call, source)


class CompanionModAndModinfoIntegrityTest(unittest.TestCase):
    def test_base_modinfo_has_no_duplicate_replace_ui_contexts(self) -> None:
        import xml.etree.ElementTree as ET

        tree = ET.fromstring((install.MOD_SOURCE / "CivvisControl.modinfo").read_text())
        contexts = [
            node.findtext("./Properties/LuaContext")
            for node in tree.findall("./InGameActions/ReplaceUIScript")
        ]
        self.assertEqual(len(contexts), len(set(contexts)),
                         f"duplicate ReplaceUIScript contexts: {contexts}")

    def test_hotseat_view_actions_order_above_standard_ui_mods_and_respect_workshop_sukritact(self) -> None:
        import xml.etree.ElementTree as ET

        base = (install.MOD_SOURCE / "CivvisControl.modinfo").read_text()
        with_high = install.hotseat_quick_deals_modinfo(
            install.hotseat_modinfo(base, [1, 2], cover=True, see_through=True,
                                    city_banner_high_order=True)
        )
        tree = ET.fromstring(with_high)
        refs = {node.attrib["id"] for node in tree.findall("./References/Mod")}
        self.assertIn(install.DETAILED_MAP_TACKS_MOD_ID, refs)
        self.assertIn(install.BUILDER_CHARGES_MOD_ID, refs)
        for ctx in install.HOTSEAT_VIEW_CONTEXTS:
            node = tree.find(f"./InGameActions/ReplaceUIScript[@id='CivvisHotseatView{ctx}']")
            self.assertIsNotNone(node, ctx)
            self.assertEqual(node.findtext("./Properties/LoadOrder"), str(install.HOTSEAT_LOAD_ORDER), ctx)

        with_ws_suk = install.hotseat_modinfo(base, [1, 2], cover=True, see_through=True,
                                              city_banner_high_order=False)
        tree_ws = ET.fromstring(with_ws_suk)
        cb = tree_ws.find("./InGameActions/ReplaceUIScript[@id='CivvisHotseatViewCityBannerManager']")
        self.assertIsNone(cb.find("./Properties/LoadOrder"))
        uf = tree_ws.find("./InGameActions/ReplaceUIScript[@id='CivvisHotseatViewUnitFlagManager']")
        self.assertEqual(uf.findtext("./Properties/LoadOrder"), str(install.HOTSEAT_LOAD_ORDER))


class WindowsNonAdminFallbackTest(unittest.TestCase):
    """On Windows, a non-admin user cannot write into `Program Files (x86)\\...\\DLC`
    without UAC elevation. `install()` must never invoke macOS Finder (`osascript`)
    and must fall back cleanly to the user-writable `Documents\\...\\Mods` folder."""

    PERSON = {"RunTag": "win-p", "RequireHarness": True, "HarnessRun": "win-p", "HotseatSeats": [1]}
    UNATTENDED = {"RunTag": "win-u", "Play": True}

    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.dlc = self.root / "ProgramFiles" / "DLC" / install.MOD_NAME
        self.user_mods = self.root / "Documents" / "Mods"
        self.win_user = self.user_mods / install.MOD_NAME
        self.dlc.parent.mkdir(parents=True)
        self.drops = Mock()

    def _write_fake(self, refuse: set[Path]):
        def writer(target: Path, config: dict) -> None:
            if target in refuse:
                target.mkdir(parents=True, exist_ok=True)
                raise PermissionError(13, "Access is denied", str(target))
            target.mkdir(parents=True, exist_ok=True)
            (target / "CivvisControl.modinfo").write_text("<Mod/>")
            (target / "config.json").write_text(json.dumps(config))
        return writer

    def test_windows_refused_tag_clear_preserves_the_config_without_finder(self) -> None:
        self.dlc.mkdir()
        config = self.dlc / "config.json"
        original = json.dumps({"RunTag": "win-p", "Play": True})
        config.write_text(original)
        with patch.object(install.env, "on_windows", return_value=True), \
             patch.object(install, "install_dir", return_value=self.dlc), \
             patch.object(Path, "write_text", side_effect=PermissionError("Access denied")), \
             patch.object(install, "_finder_put_file") as finder:
            with self.assertRaisesRegex(PermissionError, "Access denied"):
                install.clear_run_tag()
        finder.assert_not_called()
        self.assertEqual(config.read_text(), original)

    def test_non_admin_windows_falls_back_to_user_mods_without_finder(self) -> None:
        with patch.object(install.env, "on_windows", return_value=True), \
             patch.object(install.env, "scanned_user_mods_dir", return_value=None), \
             patch.object(install.env, "windows_fallback_mods_dir", return_value=self.user_mods), \
             patch.object(install.env, "assets_dir", return_value=self.dlc.parent.parent), \
             patch.object(install, "_write_mod", side_effect=self._write_fake({self.dlc})), \
             patch.object(install, "_drop_mod_index", self.drops), \
             patch.object(install, "_finder_replace",
                          side_effect=AssertionError("called macOS Finder on Windows")), \
             patch.object(install, "_finder_delete",
                          side_effect=AssertionError("called macOS Finder on Windows")):
            landed = install.install(self.PERSON)
            self.assertEqual(landed, self.win_user)
            self.assertFalse(self.dlc.exists(), "empty refused DLC directory cleaned up")
            self.assertTrue(install.mod_present())
            self.assertEqual(install.install_dir(), self.win_user)
            self.assertEqual(install.installed_config()["RunTag"], "win-p")
            self.assertEqual(self.drops.call_count, 1)
            self.assertTrue(install.uninstall())
            self.assertFalse(self.win_user.exists())
            self.assertEqual(self.drops.call_count, 2)

    def test_existing_locked_dlc_copy_refuses_duplicate_in_user_mods(self) -> None:
        self.dlc.mkdir(parents=True)
        (self.dlc / "CivvisControl.modinfo").write_text("<Mod/>")
        with patch.object(install.env, "on_windows", return_value=True), \
             patch.object(install.env, "scanned_user_mods_dir", return_value=None), \
             patch.object(install.env, "windows_fallback_mods_dir", return_value=self.user_mods), \
             patch.object(install.env, "assets_dir", return_value=self.dlc.parent.parent), \
             patch.object(install, "_write_mod", side_effect=self._write_fake({self.dlc})), \
             patch.object(install, "_finder_replace",
                          side_effect=AssertionError("called macOS Finder on Windows")):
            with self.assertRaises(PermissionError) as raised:
                install.install(self.PERSON)
        self.assertIn("duplicate mods", str(raised.exception))
        self.assertNotIn("Finder", str(raised.exception))
        self.assertFalse(self.win_user.exists())

    def test_windows_both_refused_raises_windows_message_never_finder(self) -> None:
        with patch.object(install.env, "on_windows", return_value=True), \
             patch.object(install.env, "scanned_user_mods_dir", return_value=None), \
             patch.object(install.env, "windows_fallback_mods_dir", return_value=self.user_mods), \
             patch.object(install.env, "assets_dir", return_value=self.dlc.parent.parent), \
             patch.object(install, "_write_mod",
                          side_effect=self._write_fake({self.dlc, self.win_user})), \
             patch.object(install, "_finder_replace",
                          side_effect=AssertionError("called macOS Finder on Windows")):
            with self.assertRaises(PermissionError) as raised:
                install.install(self.PERSON)
        msg = str(raised.exception)
        self.assertIn("Controlled Folder Access", msg)
        self.assertNotIn("Finder", msg)
        self.assertNotIn("System Settings", msg)
