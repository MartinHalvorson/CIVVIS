"""Short names for the local variables of a Lua 5.1 script, and for globals and functions that are its own.

Civ VI drops a script of about 1 MiB without a word, and the agent is close to that
(`LUA_SIZE_KNOWN_GOOD` in install.py). A program does not care what its local variables are
called. A person who reads an error message does, so a long name keeps its beginning, and

    python3 tools/civ6_control/lua_names.py [SHORT...]

says what it stands for. A global or a field gets a short name only if the caller says that
nobody else knows it, and that one starts with `_`. The script is read by Lua's grammar,
because only that tells a local from a global with the same name.
"""

from __future__ import annotations

import collections
import itertools
import re
import string
import sys
from pathlib import Path
from typing import Iterable

_TOKEN = re.compile(r'''\s+|--[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|[A-Za-z_]\w*'''
                    r'''|0[xX][0-9A-Fa-f]+|(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?|\.\.\.?|[=~<>]=|.''')
_KEYWORDS = frozenset("and break do else elseif end false for function if in local nil not or "
                      "repeat return then true until while".split())
_UNARY = ("not", "-", "#")
_BINARY = frozenset("+ - * / ^ % .. < <= > >= == ~= and or".split())


class _Reader:
    """Walks a script once. `locals` gets every place a local variable is named, in
    order, `shared` the same for the globals, `fields` for the fields and the keys of
    tables, and `globals` every name of a global."""

    def __init__(self, code: str) -> None:
        self.code, self.at = code, 0
        self.tokens = [(m.start(), m.group()) for m in _TOKEN.finditer(code)
                       if not m.group().isspace() and not m.group().startswith("--")]
        self.tokens.append((len(code), ""))  # nothing in a script is an empty token
        self.scopes: list[set[str]] = []
        self.locals: list[tuple[int, str]] = []
        self.shared: list[tuple[int, str]] = []
        self.fields: list[tuple[int, str]] = []
        self.globals: set[str] = set()
        self.block("")

    @property
    def next(self) -> str:
        return self.tokens[self.at][1]

    def fail(self, wanted: str) -> SyntaxError:
        start, found = self.tokens[self.at]
        return SyntaxError(f"line {self.code.count(chr(10), 0, start) + 1}: {wanted} expected, found {found!r}")

    def take(self, wanted: str = "") -> str:
        found = self.next
        if wanted and found != wanted or not found:
            raise self.fail(repr(wanted) if wanted else "more")
        self.at += 1
        return found

    def skip(self, *wanted: str) -> bool:
        """Take the next token if it is one of these."""
        found = self.next in wanted
        self.at += found
        return found

    def name(self) -> tuple[int, str]:
        place = self.tokens[self.at]
        if not re.match(r"[A-Za-z_]", place[1]) or place[1] in _KEYWORDS:
            raise self.fail("a name")
        self.at += 1
        return place

    def new(self) -> str:
        """A name at the place that makes it a local variable. It counts once it is in a scope."""
        self.locals.append(self.name())
        return self.locals[-1][1]

    def variable(self) -> None:
        place = self.name()
        if any(place[1] in scope for scope in self.scopes):
            self.locals.append(place)
        else:
            self.shared.append(place)
            self.globals.add(place[1])

    def block(self, *ends: str, names: Iterable[str] = ()) -> None:
        self.scopes.append(set(names))
        while self.next not in ends:
            self.statement(ends)
        self.scopes.pop()

    def statement(self, ends: tuple[str, ...]) -> None:
        if self.skip(";", "break"):
            return
        if self.skip("return"):
            if self.next not in (*ends, ";"):
                self.expressions()
        elif self.skip("if"):
            self.expression()
            self.take("then")
            self.block("elseif", "else", "end")
            while self.skip("elseif"):
                self.expression()
                self.take("then")
                self.block("elseif", "else", "end")
            if self.skip("else"):
                self.block("end")
            self.take("end")
        elif self.skip("while"):
            self.expression()
            self.take("do")
            self.block("end")
            self.take("end")
        elif self.skip("do"):
            self.block("end")
            self.take("end")
        elif self.skip("for"):
            names = [self.new()]
            while self.skip(","):
                names.append(self.new())
            if not self.skip("=", "in"):
                raise self.fail("'=' or 'in'")
            self.expressions()
            self.take("do")
            self.block("end", names=names)
            self.take("end")
        elif self.skip("repeat"):
            # The condition still sees the locals of the block.
            self.scopes.append(set())
            while self.next != "until":
                self.statement(("until",))
            self.take("until")
            self.expression()
            self.scopes.pop()
        elif self.skip("function"):
            self.variable()
            while self.skip(".", ":"):
                self.fields.append(self.name())
            self.function()
        elif self.skip("local"):
            if self.skip("function"):
                self.scopes[-1].add(self.new())  # its own body can call it
                self.function()
            else:
                names = [self.new()]
                while self.skip(","):
                    names.append(self.new())
                if self.skip("="):
                    self.expressions()
                self.scopes[-1].update(names)
        else:  # a call or an assignment
            self.operand()
            while self.skip(","):
                self.operand()
            if self.skip("="):
                self.expressions()

    def function(self) -> None:
        self.take("(")
        names: list[str] = []
        while not self.skip(")"):
            if not self.skip("..."):
                names.append(self.new())
            if self.next != ")":
                self.take(",")
        self.block("end", names=names)
        self.take("end")

    def expressions(self) -> None:
        self.expression()
        while self.skip(","):
            self.expression()

    def expression(self) -> None:
        while True:  # what binds tighter makes no difference to a name
            while self.skip(*_UNARY):
                pass
            token = self.next
            if token in ("nil", "true", "false", "...") or re.match(r'''["'\d]|\.\d''', token):
                self.at += 1
            elif token == "{":
                self.table()
            elif self.skip("function"):
                self.function()
            else:
                self.operand()
            if self.next not in _BINARY:
                return
            self.at += 1

    def table(self) -> None:
        self.take("{")
        while not self.skip("}"):
            if self.skip("["):
                self.expression()
                self.take("]")
                self.take("=")
            elif self.tokens[self.at + 1][1] == "=":
                self.fields.append(self.name())  # a key, not a variable
                self.take("=")
            self.expression()
            if self.next != "}" and not self.skip(",", ";"):
                raise self.fail("',' or '}'")

    def operand(self) -> None:
        """A variable or something in brackets, with its fields, indexes and calls."""
        if self.skip("("):
            self.expression()
            self.take(")")
        else:
            self.variable()
        while True:
            if self.skip(".", ":"):
                self.fields.append(self.name())
            elif self.skip("["):
                self.expression()
                self.take("]")
            elif self.skip("("):
                if self.next != ")":
                    self.expressions()
                self.take(")")
            elif self.next == "{":
                self.table()
            elif self.next[:1] in ('"', "'") and self.next:
                self.at += 1
            else:
                return


def strings(code: str) -> list[str]:
    """Every string in the script, as it is written."""
    return [text for text in _TOKEN.findall(code) if text[:1] in ('"', "'")]


def fields(code: str) -> set[tuple[str, str]]:
    """Every field the script names, with the word before its dot or colon. Nothing stands
    there for a key of a table, nor for what only looks like one (`a, b = 1, 2`)."""
    words = [text for text in _TOKEN.findall(code) if not text.isspace() and not text.startswith("--")]
    found = set()
    for before, mark, name, after in zip(["", "", *words], ["", *words], words, [*words[1:], ""]):
        if re.match(r"[A-Za-z_]", name) and (mark in (".", ":") or mark in ("{", ",", ";") and after == "="):
            found.add((name, before if mark in (".", ":") else ""))
    return found


def _shorter(name: str, most: int) -> Iterable[str]:
    yield name[:most]
    first, *others = re.findall(r"[A-Z]?[a-z]+|[A-Z]+|[\d_]+", name)
    ends = "".join(word[0] for word in others)[:most - 1]
    if ends:
        yield first[:most - len(ends)] + ends
    for number in range(2, 1_000_000):
        suffix = str(number)
        if len(suffix) >= most:
            break
        yield name[:most - len(suffix)] + suffix

    # Once a suffix would consume every letter, 100 is a numeral. Try
    # letters with the original initial first, then other valid identifiers.
    initials = string.ascii_letters + "_"
    for initial in name[0] + initials.replace(name[0], ""):
        for tail in itertools.product(initials + string.digits, repeat=most - 1):
            yield initial + "".join(tail)


def short_names(code: str, most: int, keep: Iterable[str] = (), own: Iterable[str] = (),
                own_fields: Iterable[str] = ()) -> tuple[str, dict[str, str]]:
    """The script with no local name above `most` letters, and what each new name stands for.

    The whole script has one short name for a long one, and no two share theirs, so
    nothing can be mistaken for something else, whatever hides what where. A name in
    `keep` stays, and so does one that is a global's somewhere. A method's `self` is
    declared nowhere, so it counts as a global's.

    A global in `own` gets `_` and at most `most - 1` letters of what follows `Civvis`.
    Civ VI has no global like that, and a local variable never takes a name in use.
    A field in `own_fields` gets one of the same kind, wherever a table has it.
    """
    script = _Reader(code)
    uses = collections.Counter(name for _, name in script.locals)
    stays = {name for name in uses if len(name) <= most} | script.globals | set(keep)
    taken, new = stays | _KEYWORDS | {name for _, name in script.fields}, {}
    for name, _ in sorted(uses.items(), key=lambda use: (-use[1], use[0])):
        if name not in stays:
            new[name] = next(short for short in _shorter(name, most) if short not in taken)
            taken.add(new[name])
    changes = [(start, name, new[name]) for start, name in script.locals if name in new]
    names = {short: name for name, short in new.items()}
    for places, others, ours in ((script.shared, script.locals, own), (script.fields, [], own_fields)):
        wanted, new = set(ours) - set(keep), {}
        uses = collections.Counter(name for _, name in places if name in wanted and len(name) > most)
        for name, _ in sorted(uses.items(), key=lambda use: (-use[1], use[0])):
            short = _shorter(name.removeprefix("Civvis") or name, most - 1)
            new[name] = next("_" + rest for rest in short if "_" + rest not in taken)
            taken.add(new[name])
        # A local variable that shares a global's name keeps sharing it.
        changes += [(start, name, new[name]) for start, name in places + others if name in new]
        names.update({short: name for name, short in new.items()})
    parts, end = [], 0
    for start, name, short in sorted(changes):
        parts += [code[end:start], short]
        end = start + len(name)
    return "".join(parts) + code[end:], names


def main(asked: list[str]) -> int:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    from civ6_control import install
    names = install.agent_names()
    for short in asked or sorted(names):
        print(f"{short} = {names.get(short, short)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
