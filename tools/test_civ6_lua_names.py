#!/usr/bin/env python3
"""Short names for the agent's local variables and own globals (civ6_control/lua_names.py)."""

from __future__ import annotations

import ast
import contextlib
import io
import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

import workshop_dispatch as dispatch  # noqa: E402
from civ6_control import install, lua_names  # noqa: E402
from civ6_control.lua_names import short_names  # noqa: E402

LUA = shutil.which("lua5.1")
# These tests run the finished package, with the names that it has.
PACKAGED = {"solo_seat_test.lua", "policy_deck_repair_test.lua", "solo_clans_test.lua",
            "test_civ6_solo_embedded.py", "test_workshop_strategy_coverage.py"}


def words(code: str) -> set[str]:
    return set(re.findall(r"\w+", code))


def functions(code: str) -> set[str]:
    """What the code takes from the agent's tables, or from a local variable that stands for
    one: `local frames = agent.CivvisFrames frames.noteStrike()`."""
    tables = "|".join(["Civvis\\w+", *re.findall(r"\blocal (\w+) *= *(?:\w+\.)*Civvis\w+\s", code)])
    return set(re.findall(rf"\b(?:{tables})\s*[.:]\s*(\w+)", code))


def told(names: frozenset[str], written) -> dict[str, set[str]]:
    """Which of the agent's names a tool, or a test of the finished package, names itself.

    `written` finds the names in Lua. Of a Python file only the strings count, and no
    docstring: what it can write into a script, not what it says of one."""
    found: dict[str, set[str]] = {}
    for path in [*install.MOD_SOURCE.parent.rglob("*.lua"), *install.MOD_SOURCE.parent.rglob("*.py"),
                 *TOOLS.glob("*.py")]:
        test = path.name.startswith("test_") or path.name.endswith("_test.lua")
        if test and path.name not in PACKAGED or path.name == "CivvisControlAgent.lua":
            continue
        code = path.read_text(encoding="utf-8")
        if names.isdisjoint(words(code)):
            continue
        if path.suffix == ".py":
            tree = ast.parse(code)
            notes = {id(node.value) for node in ast.walk(tree) if isinstance(node, ast.Expr)}
            code = "\n".join(node.value for node in ast.walk(tree) if isinstance(node, ast.Constant)
                            and isinstance(node.value, str) and id(node) not in notes)
        else:
            code = "\n".join(line.split("--")[0] for line in code.splitlines())
        for name in names & written(code):
            found.setdefault(name, set()).add(path.name)
    return found


class ShortNamesTest(unittest.TestCase):
    def check(self, source: str, want: str, *keep: str, most: int = 3) -> None:
        self.assertEqual(short_names(source, most, keep)[0], want)

    def test_every_place_that_names_a_local_changes_together(self) -> None:
        self.check("local value = 1; value = value + 1 return value", "local val = 1; val = val + 1 return val")
        self.check("local first, second = 1, 2 first, second = second, first",
                   "local fir, sec = 1, 2 fir, sec = sec, fir")
        self.check("local function count(number, ...) if number > 0 then return count(number - 1, ...) end end",
                   "local function cou(num, ...) if num > 0 then return cou(num - 1, ...) end end")
        self.check("for index = 1, 9 do use(index) end for key, value in pairs(t) do use(key, value) end",
                   "for ind = 1, 9 do use(ind) end for key, val in pairs(t) do use(key, val) end")
        self.check("local table1 = {} function table1.make(size) return -size, not size, #size end table1.make(1)",
                   "local tab = {} function tab.make(siz) return -siz, not siz, #siz end tab.make(1)")
        self.check("while true do local inner = f() if inner then break elseif not inner then g(inner) else h(inner) end end",
                   "while true do local inn = f() if inn then break elseif not inn then g(inn) else h(inn) end end")
        self.check("local value = 1 f{value} f'value' f\"value\" f[value](value):value(value)",
                   "local val = 1 f{val} f'value' f\"value\" f[val](val):value(val)")

    def test_fields_keys_methods_and_text_stay(self) -> None:
        self.check('local value value = {value = 1, ["value"] = 2; value} value.value = value["value"] value:value(value)',
                   'local val val = {value = 1, ["value"] = 2; val} val.value = val["value"] val:value(val)')
        self.check("local value value = {[value] = function(value) return {value = value == value} end}",
                   "local val val = {[val] = function(val) return {value = val == val} end}")
        self.check("local size -- the size\nreturn size .. 'size' -- size", "local siz -- the size\nreturn siz .. 'size' -- size")
        self.check("function thing:method(value) return self.value + value end",
                   "function thing:method(val) return self.value + val end")
        self.check("local value, other = 1, 2 return value + other", "local value, oth = 1, 2 return value + oth", "value")

    def test_a_name_that_is_also_a_global_stays_everywhere(self) -> None:
        # `print` on the right is Civ VI's, and the last one too.
        self.check("local print = print print(1)", "local print = print print(1)")
        self.check("do local other = 1 use(other) end use(other)", "do local other = 1 use(other) end use(other)")
        self.check("local other = function() return other() end", "local other = function() return other() end")
        self.check("for other = other, 3 do end", "for other = other, 3 do end")
        self.check("local other = {other}", "local other = {other}")
        self.check("if x then local other = 1 end other = 2", "if x then local other = 1 end other = 2")
        # Its own body can call a local function, and `until` sees the block's locals.
        self.check("local function other() return other() end", "local function oth() return oth() end")
        self.check("repeat local other = f() until other", "repeat local oth = f() until oth")

    def test_no_two_names_become_one(self) -> None:
        source = "local abc, abcd, abcde, unitName, unitNumber, endless = 1 return abc, endless, abcd"
        # `abc` is taken, and `end` is a word of Lua.
        self.assertEqual(short_names(source, 3),
                         ("local abc, ab2, ab3, uni, unN, en2 = 1 return abc, en2, ab2",
                          {"ab2": "abcd", "ab3": "abcde", "uni": "unitName", "unN": "unitNumber", "en2": "endless"}))

    def test_a_global_of_its_own_gets_a_short_name_wherever_it_is_a_global(self) -> None:
        source = ("CivvisTrade = {} function CivvisTrade.CivvisTrade(a) return CivvisTrade[a].CivvisTrade end "
                  "CivvisTrades, _T2 = { CivvisTrade = Game }, 'CivvisTrade' "
                  "do local CivvisTrade, _Tr = 1 end CivvisTile, CivvisX = 2, _Ti")
        self.assertEqual(short_names(source, 3, {"CivvisTile"}, {"CivvisTrade", "CivvisTrades", "CivvisTile", "CivvisX"}),
                         ("_T3 = {} function _T3.CivvisTrade(a) return _T3[a].CivvisTrade end "
                          "_T4, _T2 = { CivvisTrade = Game }, 'CivvisTrade' "
                          "do local _T3, _Tr = 1 end CivvisTile, _X = 2, _Ti",
                          {"_T3": "CivvisTrade", "_T4": "CivvisTrades", "_X": "CivvisX"}))

    def test_a_field_of_its_own_gets_a_short_name_wherever_a_table_has_it(self) -> None:
        source = ("T.reader = function(me) return me.reader, reader, 'reader' end function T.sub:render() end "
                  "T.re, T._re = { reader = 1, reached = 2, [reader] = reader }, T:reader():render().reached")
        self.assertEqual(short_names(source, 3, own_fields={"reader", "render", "sub", "missing"}),
                         ("T._r2 = function(me) return me._r2, reader, 'reader' end function T.sub:_r3() end "
                          "T.re, T._re = { _r2 = 1, reached = 2, [reader] = reader }, T:_r2():_r3().reached",
                          {"_r2": "reader", "_r3": "render"}))
        # A global and a field that share a name are two things.
        self.assertEqual(short_names("CivvisTrade = {} CivvisTrade.CivvisTrade = CivvisTrade", 3, (), {"CivvisTrade"}, {"CivvisTrade"}),
                         ("_Tr = {} _Tr._T2 = _Tr", {"_Tr": "CivvisTrade", "_T2": "CivvisTrade"}))
        self.assertEqual(short_names("T.reader = 1", 3, {"reader"}, (), {"reader"}), ("T.reader = 1", {}))

    def test_fields_are_listed_with_the_table_they_are_taken_from(self) -> None:
        self.assertEqual(lua_names.fields("a.b = c:d().e -- x.y\nf = { g = 'h.i', [j] = k; l = m.n.o } p[1].q = r == s"),
                         {("b", "a"), ("d", "c"), ("e", ")"), ("g", ""), ("l", ""), ("n", "m"), ("o", "n"), ("q", "]")})

    def test_many_names_with_one_prefix_still_start_with_a_letter(self) -> None:
        # The controller already has dozens of s-prefixed names competing
        # for the same numeric suffixes. A variable cannot be called 100.
        source = "\n".join(f"do local selectedValue{i} = 1 end" for i in range(160))
        code, names = short_names(source, 3)
        self.assertEqual(len(names), 160)
        for name in names:
            self.assertRegex(name, r"^[A-Za-z_]\w{2}$")
        self.assertEqual(short_names(code, 3), (code, {}))

    def test_what_cannot_be_read_is_named(self) -> None:
        for broken, problem in (("local = 1", "line 1: a name expected, found '='"),
                                ("f(\n1", "line 2: '\\)' expected, found ''"),
                                ("x = {1 2}", "',' or '}' expected"),
                                ("for x of y do end", "'=' or 'in' expected"),
                                ("if x then", "found ''"),
                                ("end", "a name expected, found 'end'")):
            with self.subTest(broken), self.assertRaisesRegex(SyntaxError, problem):
                short_names(broken, 3)


class AgentNamesTest(unittest.TestCase):
    def test_the_agent_has_no_long_local_name_left(self) -> None:
        names = install.agent_names()
        self.assertGreater(len(names), 1000)
        self.assertLessEqual(max(map(len, names)), install.AGENT_NAME_LETTERS)
        again = short_names(install.agent_body(), install.AGENT_NAME_LETTERS, install.AGENT_NAMES_KEPT)
        self.assertEqual(again, (install.agent_body(), {}))

    def test_the_trial_tools_find_their_place_in_the_shipped_agent(self) -> None:
        self.assertEqual(install.agent_body().count(dispatch.ANCHOR), 1)
        # What the trace takes from around it must go by the same name there.
        around = lua_names._Reader(dispatch.TRACE).globals
        self.assertIn("awaiting", around)
        self.assertFalse(around & set(install.agent_names().values()))

    def test_a_global_that_something_else_names_keeps_its_name(self) -> None:
        source = install._agent_source()
        renamed = install.agent_globals(source) - install.AGENT_NAMES_KEPT
        self.assertIn("CivvisLedger", renamed)
        self.assertNotIn("CivvisTrade", renamed, "CivvisHotseatCover.lua reads it")
        self.assertEqual(told(renamed, words), {}, "add these to AGENT_NAMES_KEPT in tools/civ6_control/install.py")

    def test_only_functions_that_nothing_else_can_mean_get_a_short_name(self) -> None:
        source = ("CivvisOwn = {}; CivvisOwn.onlyHere = function() end; CivvisOwn.inText = function() end; "
                  "function CivvisOwn.aKey() end function CivvisOwn:method() end CivvisOwn.byOther = function() end; "
                  "CivvisOwn.aNumber = 1; local own = CivvisOwn; "
                  "own.onlyHere(own:method(), 'inText', { aKey = 1 }, unit:byOther()) CivvisOwn.sub.deeper = function() end; "
                  "CivvisOwn.drain = function() end;")
        self.assertIn("drain", install._named_around(""), "CivvisSoloSeat.lua calls it")
        self.assertEqual(install.agent_functions(source), {"onlyHere", "method"})

    def test_a_function_that_something_else_names_keeps_its_name(self) -> None:
        source = install._agent_source()
        renamed = install.agent_functions(source) & set(install.agent_names().values())
        self.assertGreater(len(renamed), 400)
        # No script of the mod has a field that a short name could be taken for.
        self.assertFalse(install._named_around(source) & set(install.agent_names()) & {
            short for short, name in install.agent_names().items() if name in renamed})
        self.assertEqual(told(renamed, functions), {},
                         "add these to AGENT_NAMES_KEPT in tools/civ6_control/install.py")

    def test_a_short_name_can_be_looked_up(self) -> None:
        short, name = next(iter(install.agent_names().items()))
        shown = io.StringIO()
        with contextlib.redirect_stdout(shown):
            self.assertEqual(lua_names.main([short, "pid"]), 0)
        self.assertEqual(shown.getvalue(), f"{short} = {name}\npid = pid\n")

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_every_script_of_the_mod_can_be_read(self) -> None:
        """The grammar here and Lua's agree on scripts nobody wrote for this test."""
        scripts = {path.name: path.read_text(encoding="utf-8") for path in sorted(install.MOD_SOURCE.glob("*.lua"))}
        # Like the packing, this does not read strings in long brackets.
        scripts = {name: code for name, code in scripts.items() if not install._LONG_BRACKET.search(code)}
        self.assertGreater(len(scripts), 20)
        for name, source in scripts.items():
            with self.subTest(name):
                code, _ = short_names(source, 4)
                subprocess.run([LUA, "-e", 'assert(loadstring(io.read("*a")))'],
                               input=code.encode("utf-8"), check=True, capture_output=True)


if __name__ == "__main__":
    unittest.main()
