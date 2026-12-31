"""A row of the board as words: the form written for Lua puts down what the rules say.

`src/mirror/json_tape.rs` has the rules and the compiled form. The examples in
tests/fixtures/json_tape.json are checked there and here, so the two forms
cannot drift apart.

    python3 tools/test_workshop_planner_tape.py              # what CI runs
    python3 tools/test_workshop_planner_tape.py --examples   # writes the examples anew
"""
from __future__ import annotations

import json
from pathlib import Path
import random
import re
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import I32  # noqa: E402
from test_workshop_planner_text import SETUP, SOURCE  # noqa: E402

EXAMPLES = Path(__file__).resolve().parents[1] / "tests/fixtures/json_tape.json"
DEPTH = 100
NUMBER = re.compile(rb"-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?")
PLAIN = re.compile(rb'"[^"\\\x00-\x1f]*"')
ESCAPED = re.compile(rb'"(?:[^"\\\x00-\x1f]|\\["\\/bfnrt]|\\u[0-9A-Fa-f]{4})*"')
BLANK = re.compile(rb"[ \t\r\n]*")


class NoTape(Exception):
    """The text is none of the objects a tape takes."""


def tape(text: bytes, known: list[str] = []) -> list[int]:
    """The words of `text` by a plain reading of the rules, or none, where the
    `known` names have their numbers from earlier rows."""
    names = [name.encode() for name in known]
    new: list[int] = []
    words = [0]

    def must(match: re.Match[bytes] | None) -> re.Match[bytes]:
        if not match:
            raise NoTape
        return match

    def behind_blanks(at: int) -> int:
        return must(BLANK.match(text, at)).end()

    def key(at: int) -> int:
        found = must(PLAIN.match(text, at))
        name = found[0][1:-1]
        if name not in names:
            names.append(name)
            new.extend((at + 1, len(name)))
        words.append(names.index(name) * 8 + 4)
        return behind_blanks(must(re.compile(rb":").match(text, behind_blanks(found.end()))).end())

    def bracket(at: int, depth: int) -> int:
        if depth == DEPTH:
            raise NoTape
        opened, first = text[at:at + 1], len(words)
        closing = {b"{": b"}", b"[": b"]"}[opened]
        words.append(0)
        at = behind_blanks(at + 1)
        while text[at:at + 1] != closing:
            if opened == b"{":
                at = key(at)
            at = behind_blanks(value(at, depth + 1))
            if text[at:at + 1] == b",":
                at = behind_blanks(at + 1)
                if text[at:at + 1] == closing:
                    raise NoTape
            elif text[at:at + 1] != closing:
                raise NoTape
        words.append(0)
        words[first] = (len(words) - first) * 8 + (5 if opened == b"{" else 6)
        return at + 1

    def value(at: int, depth: int) -> int:
        if text[at:at + 1] in (b"{", b"["):
            return bracket(at, depth)
        for word, token in ((b"true", 24), (b"false", 16), (b"null", 8)):
            if text.startswith(word, at):
                words.append(token)
                return at + len(word)
        if text[at:at + 1] == b'"':
            plain = PLAIN.match(text, at)
            if not plain:
                end = must(ESCAPED.match(text, at)).end()
                words.extend((7, at, end - at))
                return end
            begin, size = at + 1, plain.end() - at - 2
            near = begin < 1 << 20 and size < 1 << 9
            words.extend([(begin << 9 | size) * 8 + 3] if near else (15, begin, size))
            return plain.end()
        number = must(NUMBER.match(text, at))
        minus, digits = number[0].startswith(b"-"), number[0].lstrip(b"-")
        if re.fullmatch(rb"[0-9]{1,8}", digits) and not (minus and digits == b"0"):
            words.append(int(digits) * 8 + (2 if minus else 1))
        elif re.fullmatch(rb"[0-9]+\.[0-9]+", digits) and len(digits) <= 10:
            places = len(digits.split(b".")[1])
            words.extend(((2 + 2 * places + minus) * 8 + 7, int(digits.replace(b".", b""))))
        else:
            words.extend((7, at, number.end() - at))
        return number.end()

    try:
        at = behind_blanks(0)
        if text[at:at + 1] != b"{" or behind_blanks(bracket(at, 0)) != len(text):
            return []
    except NoTape:
        return []
    words[0] = len(new) // 2
    return words + new


def examples() -> list[tuple[str, list[str]]]:
    """Texts, each with the names known before it."""
    deep = "[" * (DEPTH - 1) + "]" * (DEPTH - 1)
    first = [
        '{}', ' {\t}\r\n', '{"a":{}}', '{"a":[]}', '{"a" : [ ] , "b":{ } }', '{"a":[[],[{}],{"a":[]}]}',
        '{"turn":80,"kind":"state","gold":-12,"none":0}', '{"a":99999999,"b":100000000,"c":-99999999,"d":-100000000}',
        '{"a":536870912,"b":4294967296,"c":-1743686858,"d":18446744073709551615,"e":18446744073709551616}',
        '{"a":0,"b":-0,"c":0.0,"d":-0.0,"e":0.5,"f":-0.5}', '{"a":12.3456,"b":-0.00012,"c":1234567.89,"d":12345678.9}',
        '{"a":0.12345678,"b":0.123456789,"c":123456789.0,"d":1.0,"e":-1.50}', '{"a":1e3,"b":1E+3,"c":-1.5e-7,"d":0e0,"e":2.5E10}',
        '{"a":true,"b":false,"c":null,"d":[true,false,null,1,"x"]}', '{"a":"","b":"é","c":"日本","":"no name"}',
        '{"a":"\x7f","b":"it\'s [1,2] {x}, true: 5"}', '{"a":"one\\ntwo","b":"\\"","c":"\\\\","d":"\\u00e9\\ud83d\\ude00","e":"\\/\\b\\f\\r\\t"}',
        '{"a":"\\ud800"}', '{"x":1,"y":2,"list":[{"x":3,"y":4},{"y":5,"x":6,"z":7}],"y":8}', '{"a b":1,"é":2,"a-b":3,"a_b":4,"a.b":5}',
        '{"a":"' + "x" * 511 + '","b":"' + "y" * 512 + '","c":"' + "z" * 700 + '"}', '{"a":' + deep + '}',
        # No tape: another value, an error in the text, or something it leaves to the text's own reader.
        '', ' ', '5', '"a"', '[1]', 'null', '{', '{"a"', '{"a":', '{"a":1', '{"a":1,', '{"a":1,}', '{,"a":1}', '{"a":1 "b":2}',
        '{"a":1}}', '{"a":1} x', '{"a":1},', '{"a":[1,]}', '{"a":[,1]}', '{"a":[1 2]}', '{"a":[1}', '{"a":{]}', '{"a":(1)}', "{'a':1}",
        '{"a":01}', '{"a":-}', '{"a":1.}', '{"a":.5}', '{"a":+1}', '{"a":1e}', '{"a":1e+}', '{"a":-01.5}', '{"a":00.5}', '{"a":1-2}',
        '{"a":tru}', '{"a":truex}', '{"a":True}', '{"a":nul}', '{"a":NaN}', '{"a":falsefalse}', '{a:1}', '{"a\\n":1}', '{"a\\u0062":1}',
        '{"a":"x', '{"a":"x\\"}', '{"a":"\\x"}', '{"a":"\\u12g4"}', '{"a":"\\u12"}', '{"a":"line\nbreak"}', '{"a":"\x01"}', '{"a\x1f":1}',
        '{"a":1}\x00', '{"a":\x001}', '{"a":\x0b1}', '\ufeff{"a":1}', '{"a":[' + deep + ']}', '{"a" "b"}', '{"a"::1}', '{1:2}', '{"a":1;"b":2}',
    ]
    return [(text, []) for text in first] + [
        ('{"x":1,"y":2}', ["x", "y"]), ('{"x":1,"y":2}', ["y", "z", "x"]), ('{"new":1,"y":2,"newer":3,"new":4}', ["x", "y"]),
        ('{"":1,"é":2,"a b":3,"a":4}', ["é", "", "a b"]), ('{"":1}', [""]), ('{}', ["x"]), ('{"x":1', ["x"]),
    ]


NAMES = ["x", "y", "type", "turn", "yields", "RESOURCE_IRON", "a b", "é", "id"]


def random_text(r: random.Random) -> bytes:
    blank = r.choice([[""], [""], ["", " "], ["", " ", "\n", "\t ", "\r\n"]])

    def space() -> str:
        return r.choice(blank)

    def number() -> str:
        return r.choice([str(r.randrange(200)), str(r.randrange(-300, 300)), str(r.randrange(10 ** r.randrange(1, 22))),
                         f"{r.uniform(-90, 900):.{r.randrange(1, 9)}f}", f"{r.uniform(0, 1e-3):.6g}", f"{r.uniform(0, 1e9):.6g}"])

    def text() -> str:
        inside = "".join(r.choice(["a", "Z", "_", " ", "ß", "€", "\x7f", "{", "]", ",", ":", "0", "TECH_"]) for _ in range(r.randrange(12)))
        if r.random() < 0.2:
            inside += r.choice(["\\n", "\\\"", "\\\\", "\\u00Af", "\\/", "x" * 600]) + "b" * r.randrange(3)
        return f'"{inside}"'

    def value(depth: int) -> str:
        kind = r.random()
        if depth > 5 or kind < 0.45:
            return number()
        if kind < 0.6:
            return text()
        if kind < 0.7:
            return r.choice(["true", "false", "null"])
        one = space() + ("," if r.random() < 0.999 else "") + space()
        if kind < 0.85:
            return "[" + space() + one.join(value(depth + 1) for _ in range(r.randrange(6))) + space() + "]"
        return fields(depth, one)

    def fields(depth: int, one: str) -> str:
        rows = (f'"{r.choice(NAMES)}"{space()}:{space()}{value(depth + 1)}' for _ in range(r.randrange(7)))
        return "{" + space() + one.join(rows) + space() + "}"

    made = (space() + fields(0, ",") + space()).encode()
    if r.random() < 0.4:
        # Damaged: something changed, lost, doubled, or the end cut off.
        at, more = r.randrange(len(made)), r.randrange(1, 4)
        made = r.choice([made[:at] + bytes([r.choice(b'{}[],:"\\-.0e5 \n\x00\x1f\xff')]) + made[at + 1:],
                         made[:at] + made[at + more:], made[:at + more] + made[at:], made[:at]])
    return made


def quoted(text: bytes) -> str:
    return '"' + "".join(chr(c) if 32 <= c < 127 and c not in b'"\\' else f"\\{c:03d}" for c in text) + '"'


CHECK = r"""
local m=M.new()
local draw=math.random
math.randomseed(3)
local function lay(text,want,names)
    local at=4096+draw(0,3)
    local list=at+#text+8+draw(0,3)
    -- What stands around the text and the names must not count.
    M.write(m,at-2,'"}'..text..'}]"1')
    M.write(m,list-2,'"x'..names..'"y"')
    -- Enough room, too little, and just as much as is asked for at the most.
    for _,room in ipairs{#want+4+draw(0,9),draw(0,#want+3),#want+4} do
        local tape=math.floor((list+#names+16)/4)+draw(0,3)
        for i=tape-1,tape+room+3 do m[i]=77 end
        local got=X.json_tape(m,at,#text,tape*4,room,#names>0 and list or 1,#names)
        if got~=0 or room>=#want+4 then
            if got~=#want then error(("%q: %d words, not %d"):format(text,got,#want)) end
            for i=1,got do
                if m[tape+i-1]~=want[i] then
                    error(("%q: word %d is %d, not %d"):format(text,i,m[tape+i-1],want[i]))
                end
            end
        end
        assert(m[tape-1]==77,"wrote before the tape")
        for i=tape+room,tape+room+3 do assert(m[i]==77,"wrote behind the tape") end
    end
end
"""

LONG = r"""
-- A long row hands its time back on the way.
local row='{"units":['..('{"x":12,"y":-3,"name":"UNIT_WARRIOR"},'):rep(2000).."0]}"
steps=0
M.write(m,4096,row)
assert(X.json_tape(m,4096,#row,131072,#row/4,1,0)>16000 and steps>=#row/4/8+2000*4*2)
-- Appending new field names onto the same dictionary in memory reuses the
-- prefix without poisoning later rows after a rejected row or unterminated tail.
local dictAt, tapeAt = 8192, 65536
M.write(m,dictAt,'turn"kind"')
local bad='{"fresh":tru}'
M.write(m,4096,bad)
assert(X.json_tape(m,4096,#bad,tapeAt,64,dictAt,10)==0)
local ok1='{"turn":1,"fresh":2}'
M.write(m,4096,ok1)
assert(X.json_tape(m,4096,#ok1,tapeAt,64,dictAt,10)>0 and m[tapeAt/4]==1)
M.write(m,dictAt,'turn"kind"fresh"')
local ok2='{"turn":1,"fresh":2,"later":3}'
M.write(m,4096,ok2)
assert(X.json_tape(m,4096,#ok2,tapeAt,64,dictAt,16)>0 and m[tapeAt/4]==1)
-- Unterminated trailing bytes in `names` must not split the next appended name.
M.write(m,dictAt,'turn"ab')
assert(X.json_tape(m,4096,#ok2,tapeAt,64,dictAt,7)>0)
M.write(m,dictAt,'turn"abc"')
local ok3='{"abc":9}'
M.write(m,4096,ok3)
assert(X.json_tape(m,4096,#ok3,tapeAt,64,dictAt,9)>0 and m[tapeAt/4]==0 and m[tapeAt/4+2]==1*8+4)
-- Aligned dictionary word-witness caching detects in-place single-byte edits
-- at the same pointer and length, and handles multi-step append growth.
M.write(m,dictAt,'turn"abc"gold"')
local ok4='{"gold":5,"abc":1}'
M.write(m,4096,ok4)
assert(X.json_tape(m,4096,#ok4,tapeAt,64,dictAt,14)>0 and m[tapeAt/4]==0 and m[tapeAt/4+2]==2*8+4)
assert(X.json_tape(m,4096,#ok4,tapeAt,64,dictAt,14)>0 and m[tapeAt/4]==0 and m[tapeAt/4+2]==2*8+4)
M.write(m,dictAt,'turn"abc"gole"')
assert(X.json_tape(m,4096,#ok4,tapeAt,64,dictAt,14)>0 and m[tapeAt/4]==1 and m[tapeAt/4+2]==3*8+4)
"""


class Tape(unittest.TestCase):
    def test_the_examples_are_what_the_rules_say(self):
        rows = json.loads(EXAMPLES.read_text(encoding="utf-8"))
        self.assertEqual([(row["text"], row["names"]) for row in rows], examples(), "write them anew with --examples")
        for row in rows:
            self.assertEqual(row["words"], tape(row["text"].encode(), row["names"]), row["text"][:200])
        self.assertGreater(sum(1 for row in rows if row["words"]), 20)
        self.assertGreater(sum(1 for row in rows if not row["words"]), 50)

    def test_the_rules_take_what_python_takes(self):
        r, taken, refused = random.Random(5), 0, 0
        for _ in range(4000):
            text = random_text(r)
            try:
                line = text.decode()
            except UnicodeDecodeError:
                continue  # The engine has made sure of its text long before.
            try:
                right = isinstance(json.loads(line), dict)
            except ValueError:
                right = False
            self.assertEqual(bool(tape(text)), right, text)
            taken, refused = taken + right, refused + (not right)
        self.assertGreater(taken, 2000)
        self.assertGreater(refused, 500)

    def test_the_translator_knows_it_by_its_rust_name(self):
        module = bench.Builder(b"")
        name = b"_RNvNtNtCshmsjJ8Yu0Qy_6civvis6mirror9json_tape3lay"
        known = {}
        for rust, arguments, result in ((name, 6, I32), (name, 4, I32), (name + b"_object", 6, I32), (name, 6, 0)):
            i = module.add((I32,) * arguments, result, [], b"\x41\0" if result else b"")
            module.names[i] = rust
            if (rust, arguments, result) == (name, 6, I32):
                known[i] = "json_tape"
        binary = bench.finish(module)
        self.assertEqual(planner.natives(planner.Module.read(binary)), known)
        # Only a module that has the function brings its form for Lua along.
        for names, wanted in ((module.names, True), ({}, False)):
            module.names = names
            loader = planner._render_validated(bench.finish(module))["CivvisPlanner.lua"]
            self.assertEqual("function X.json_tape(m," in loader, wanted)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_the_form_for_lua_puts_down_the_same_words(self):
        r = random.Random(11)
        texts = [(text.encode(), known) for text, known in examples()]
        texts += [(random_text(r), r.sample(NAMES, r.randrange(len(NAMES) + 1))) for _ in range(3000)]
        self.assertGreater(sum(1 for text, known in texts if tape(text, known)), 1500)
        rows = "".join(f"lay({quoted(text)},{{{','.join(map(str, tape(text, known)))}}},"
                       f"{quoted(''.join(name + chr(34) for name in known).encode())})\n" for text, known in texts)
        # One function of Lua holds only so many constants.
        parts = rows.splitlines(keepends=True)
        chunks = "".join("part=function()\n" + "".join(parts[i:i + 50]) + "end\npart()\n"
                         for i in range(0, len(parts), 50))
        program = SETUP + "".join((SOURCE / name).read_text(encoding="utf-8")
                                  for name in ("Memory.lua", "Tape.lua")) + CHECK + "local part\n" + chunks + LONG
        run = subprocess.run([bench.LUA, "-"], input=program.encode(), capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr.decode(errors="replace")[:2000])


if __name__ == "__main__":
    if sys.argv[1:] == ["--examples"]:
        lines = [json.dumps({"text": text, "names": known, "words": tape(text.encode(), known)}, separators=(",", ":"))
                 for text, known in examples()]
        EXAMPLES.write_text("[\n" + ",\n".join(lines) + "\n]\n", encoding="utf-8")
        print(f"{len(lines)} examples in {EXAMPLES}")
    else:
        unittest.main()
