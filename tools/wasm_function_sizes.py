#!/usr/bin/env python3
"""The largest functions of a WebAssembly module, by the size of their bodies.

A browser optimises a hot function whole: V8's optimising compiler needed
some 0.65 MB of memory for each KB of a function's body and time that grows
faster than the body does (a 331 KB function took 213 MB and 13 s of a core;
docs/VIEWER_SMOOTHNESS.md, "The engine's biggest function"). So the largest
bodies, not the module's total, are what a slow computer pays for while a
world is starting to play.

    python3 tools/wasm_function_sizes.py civvis.wasm [--map functions.map] [--top 12]
    python3 tools/wasm_function_sizes.py civvis.wasm --map functions.map --max-kb 160

`--map` is Binaryen's `--symbolmap` output (`index:name`, as
`beta/publish.sh --symbols-out` keeps it), for names. `--max-kb` exits 3 when
any body is larger, naming it (1 and 2 stay Python's and argparse's own): `beta/publish.sh` runs that over every engine it
builds. `--json` prints the summary as one JSON object.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path


def _leb(data: bytes, at: int) -> tuple[int, int]:
    result = shift = 0
    while True:
        if at >= len(data):
            raise ValueError("a LEB128 number runs past the end of the module")
        byte = data[at]
        at += 1
        result |= (byte & 0x7F) << shift
        shift += 7
        if not byte & 0x80:
            return result, at


def _skip_limits(data: bytes, at: int) -> int:
    flags, at = _leb(data, at)
    _, at = _leb(data, at)
    if flags & 1:
        _, at = _leb(data, at)
    return at


def function_sizes(data: bytes) -> list[tuple[int, int]]:
    """(function index, body bytes) for every defined function, in index order."""
    if data[:4] != b"\0asm" or data[4:8] != b"\x01\0\0\0":
        raise ValueError("not a WebAssembly 1.0 module")
    at = 8
    imported = 0
    sizes: list[tuple[int, int]] = []
    while at < len(data):
        section = data[at]
        size, body = _leb(data, at + 1)
        end = body + size
        if end > len(data):
            raise ValueError("a section runs past the end of the module")
        if section == 2:  # imports: functions among them take the first indices
            count, p = _leb(data, body)
            for _ in range(count):
                for _name in range(2):
                    length, p = _leb(data, p)
                    p += length
                kind = data[p]
                p += 1
                if kind == 0:
                    _, p = _leb(data, p)
                    imported += 1
                elif kind == 1:
                    p = _skip_limits(data, p + 1)
                elif kind == 2:
                    p = _skip_limits(data, p)
                elif kind == 3:
                    p += 2
                elif kind == 4:
                    p += 1
                    _, p = _leb(data, p)
                else:
                    raise ValueError(f"unknown import kind {kind}")
        elif section == 10:  # code
            count, p = _leb(data, body)
            for i in range(count):
                length, q = _leb(data, p)
                sizes.append((imported + i, length))
                p = q + length
        at = end
    return sizes


def read_map(path: Path) -> dict[int, str]:
    names: dict[int, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        index, separator, name = line.partition(":")
        if separator and index.isdecimal():
            names[int(index)] = name
    return names


_LEGACY = re.compile(r"^_ZN((?:\d+[^\d].*?)+)E$")


_V0_DISAMBIGUATOR = re.compile(r"([CMXY])s[0-9a-zA-Z]*_")
_V0_BACKREF = re.compile(r"B[0-9a-zA-Z]*_")
_V0_IDENT = re.compile(r"(\d+)_?")


def _readable_v0(name: str) -> str:
    """The identifiers of a v0-mangled symbol (`_RNv...`) in order, joined by `::`.

    Not a full demangler: disambiguators and back-references are dropped and
    generic arguments read as further path segments. Enough to name a function.
    """
    text = _V0_BACKREF.sub("", _V0_DISAMBIGUATOR.sub(r"\1", name[2:]))
    parts, at = [], 0
    while at < len(text):
        found = _V0_IDENT.match(text, at)
        if not found or (at and text[at - 1].isdigit()):
            at += 1
            continue
        length, start = int(found.group(1)), found.end()
        ident = text[start:start + length]
        if length and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", ident):
            parts.append(ident)
            at = start + length
        else:
            at = found.end()
    return "::".join(parts) or name


def readable(name: str) -> str:
    """A mangled Rust symbol as its path, without the hash: `civvis::ai::x`."""
    if name.startswith("_R"):
        return _readable_v0(name)
    found = _LEGACY.match(name)
    if not found:
        return name
    rest, parts = found.group(1), []
    while rest:
        digits = re.match(r"\d+", rest)
        if not digits:
            return name
        length = int(digits.group(0))
        start = len(digits.group(0))
        parts.append(rest[start:start + length])
        rest = rest[start + length:]
    if parts and re.fullmatch(r"h[0-9a-f]{16}", parts[-1]):
        parts.pop()
    text = "::".join(parts)
    for code, char in (("$LT$", "<"), ("$GT$", ">"), ("$RF$", "&"), ("$C$", ","), ("$u20$", " "),
                       ("$u7b$", "{"), ("$u7d$", "}"), ("$u27$", "'"), ("$BP$", "*"), ("..", "::")):
        text = text.replace(code, char)
    return text


def summary(data: bytes, names: dict[int, str], top: int) -> dict:
    sizes = function_sizes(data)
    ranked = sorted(sizes, key=lambda item: -item[1])
    return {
        "module_bytes": len(data),
        "functions": len(sizes),
        "code_bytes": sum(size for _, size in sizes),
        "over_32kb": sum(1 for _, size in sizes if size > 32 * 1024),
        "over_64kb": sum(1 for _, size in sizes if size > 64 * 1024),
        "largest": [
            {"index": index, "bytes": size, "name": readable(names.get(index, f"#{index}"))}
            for index, size in ranked[:top]
        ],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("module", type=Path)
    parser.add_argument("--map", type=Path, default=None, help="Binaryen --symbolmap output, for names")
    parser.add_argument("--top", type=int, default=12)
    parser.add_argument("--max-kb", type=float, default=None, help="exit 3 when a body is larger")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    names = read_map(args.map) if args.map else {}
    result = summary(args.module.read_bytes(), names, args.top)
    if args.json:
        print(json.dumps(result))
    else:
        print(f"{result['functions']} functions, {result['code_bytes']} bytes of code in a "
              f"{result['module_bytes']}-byte module; {result['over_64kb']} over 64 KB, "
              f"{result['over_32kb']} over 32 KB")
        for row in result["largest"]:
            print(f"  {row['bytes'] / 1024:8.1f} KB  #{row['index']}  {row['name'][:160]}")
    if args.max_kb is not None:
        over = [row for row in summary(args.module.read_bytes(), names, 10**9)["largest"]
                if row["bytes"] > args.max_kb * 1024]
        if over:
            for row in over:
                print(f"too large: #{row['index']} {row['name'][:160]} is {row['bytes'] / 1024:.1f} KB "
                      f"(the most is {args.max_kb:g} KB)", file=sys.stderr)
            return 3
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
