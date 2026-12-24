#!/usr/bin/env python3
"""The fingerprint of the shipped rules data, without building the engine.

★ A CHANGE TO `data/` COST A BUILD, OR A TRIP THROUGH THE GATE, TO LEARN ONE
HASH. `src/rules/tests.rs` pins `Rules::shipped().source_fingerprint()`: the
value binds every rated game to the rules it was played under, so a change
to the data has to move it on purpose. The only way to learn the new value
was to build the unit tests and read it out of the failed assertion, which is
several minutes on a workstation and twelve through the gate. Two pull
requests that both change the data then collide on that one line, and
whichever merges second needs the value again, for the two changes together.
In the day to 2026-12-13 the assertion failed two gate runs and the policy
check refused five on four branches for colliding there.

The value needs no engine. `Rules::from_values` reads the files named in
`DATA_FILES` as JSON, writes them back as one compact document with every key
in order (`serde_json::to_vec` of a sorted map), and takes FNV-1a over the
bytes. This does the same from the files:

    python3 tools/rules_fingerprint.py            # say it; exit 1 if the pin differs
    python3 tools/rules_fingerprint.py --write    # put it in the assertion

The one thing that is not obvious is how a number is written. `serde_json`
keeps an integer as an integer and writes a float as the shortest digits that
read back as the same number, as Python's `repr` does, but lays them out
differently: no exponent from 0.00001 up to sixteen digits before the point,
and `1e-7`, `1e+16` outside (`written_float`). That was checked against the
crate itself, version 1.0.151 as `Cargo.lock` has it: 203,000 numbers, strings
and documents, every one written identically. `tools/test_rules_fingerprint.py`
keeps the awkward ones.

The Rust assertion stays the authority. The gate runs this beside it
(`repository-ratchets`), so the two are compared on every run: if this is ever
red while the assertion passes with another value, this tool has stopped
computing what `Rules::from_values` computes, and it is the thing to fix.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
import sys
from typing import Any, Dict, List, Optional, Sequence, Tuple

ROOT = Path(__file__).resolve().parents[1]
RULES = "crates/civvis-rules/src/rules.rs"
PIN_FILE = "crates/civvis-rules/src/rules/tests.rs"

#: The table in `crates/civvis-rules/src/rules.rs` that names every shipped data file.
DATA_FILES = re.compile(r"pub const DATA_FILES: \[\(&str, &str\); (\d+)\] = \[(.*?)\n\];", re.DOTALL)
DATA_FILE = re.compile(r'\(\s*"([^"]+)",\s*include_str!\("(?:\.\./)+([^"]+)"\),?\s*\)')
#: The assertion in `crates/civvis-rules/src/rules/tests.rs` that holds the fingerprint.
PIN = re.compile(r'(Rules::shipped\(\)\.source_fingerprint\(\),\s*")(fnv1a64:[0-9a-f]{16})(")')

#: A float is written without an exponent when its first digit stands at a
#: power of ten in this range (`FIXED_DEC_EXP` in the `zmij` crate, which
#: `serde_json` writes floats with).
FIXED = range(-5, 16)


class Unreadable(Exception):
    """The tree is not shaped as this tool reads it."""


def whole_number(text: str) -> Any:
    """A JSON number with no fraction or exponent, as `serde_json` holds it:
    an integer when it fits in 64 bits, and a float otherwise or for `-0`."""
    value = int(text)
    if (value == 0 and text.startswith("-")) or not -(2 ** 63) <= value < 2 ** 64:
        return float(text)
    return value


def refuse(text: str) -> float:
    raise Unreadable(f"{text} is not JSON, and the engine's reader refuses it")


def written_float(value: float) -> str:
    """A float as `serde_json` writes it: the shortest digits that read back
    as the same number, which is what `repr` gives, laid out by other rules."""
    shown = repr(value)
    sign = "-" if shown.startswith("-") else ""
    mantissa, _, exponent = shown.lstrip("-").partition("e")
    whole, _, fraction = mantissa.partition(".")
    # The digits, and the power of ten the first of them stands at.
    digits = (whole + fraction).lstrip("0")
    if not digits:
        return sign + "0.0"
    power = int(exponent or 0) + len(whole) - 1 - (len(whole + fraction) - len(digits))
    if power not in FIXED:
        point = "." + digits[1:] if len(digits) > 1 else ""
        return f"{sign}{digits[0]}{point}e{'+' if power > 0 else ''}{power}"
    if power < 0:
        return f"{sign}0.{'0' * (-power - 1)}{digits}"
    # `repr` writes these the same way, fraction and all (`40.0`): its own
    # range without an exponent is this one less the 0.00001s.
    return f"{sign}{digits[: power + 1]}.{digits[power + 1 :]}"


def written(value: Any) -> str:
    """A JSON value as `serde_json::to_vec` writes it: no spaces, and every
    object's keys in order (the crate's default map is a sorted one)."""
    if value is None:
        return "null"
    if value is True:
        return "true"
    if value is False:
        return "false"
    if isinstance(value, str):
        return json.dumps(value, ensure_ascii=False)
    if isinstance(value, int):
        return str(value)
    if isinstance(value, float):
        return written_float(value)
    if isinstance(value, list):
        return "[" + ",".join(written(item) for item in value) + "]"
    if isinstance(value, dict):
        return "{" + ",".join(
            f"{json.dumps(key, ensure_ascii=False)}:{written(value[key])}" for key in sorted(value)
        ) + "}"
    raise Unreadable(f"{type(value).__name__} is not a JSON value")


def read(text: str) -> Any:
    return json.loads(text, parse_int=whole_number, parse_constant=refuse)


def fnv1a64(data: bytes) -> str:
    value = 0xCBF29CE484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"fnv1a64:{value:016x}"


def data_files(rules_source: str) -> List[Tuple[str, str]]:
    """The name and path of every shipped data file, from `DATA_FILES`."""
    table = DATA_FILES.search(rules_source)
    if not table:
        raise Unreadable(f"{RULES} no longer has the `DATA_FILES` table this reads")
    files = DATA_FILE.findall(table.group(2))
    if len(files) != int(table.group(1)):
        raise Unreadable(
            f"{RULES} declares {table.group(1)} data files and this reads {len(files)} of them"
        )
    return files


def fingerprint(root: Path) -> Tuple[str, int]:
    """The fingerprint of the rules data under `root`, and how many files."""
    try:
        files = data_files((root / RULES).read_text(encoding="utf-8"))
        values: Dict[str, Any] = {}
        for name, path in files:
            try:
                values[name] = read((root / path).read_text(encoding="utf-8"))
            except ValueError as error:
                raise Unreadable(f"{path} is not JSON: {error}") from error
    except OSError as error:
        raise Unreadable(f"cannot read {error.filename}: {error.strerror}") from error
    return fnv1a64(written(values).encode("utf-8")), len(files)


def pinned(root: Path) -> Tuple[str, str]:
    """The text of the file that holds the pin, and the pinned value."""
    try:
        text = (root / PIN_FILE).read_text(encoding="utf-8")
    except OSError as error:
        raise Unreadable(f"cannot read {PIN_FILE}: {error.strerror}") from error
    found = PIN.findall(text)
    if len(found) != 1:
        raise Unreadable(
            f"{PIN_FILE} holds {len(found)} assertions on `Rules::shipped().source_fingerprint()`; "
            "this reads exactly one"
        )
    return text, found[0][1]


def main(argv: Optional[Sequence[str]] = None, root: Path = ROOT) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    if argv not in ([], ["--write"]):
        print("usage: rules_fingerprint.py [--write]", file=sys.stderr)
        return 2
    try:
        now, count = fingerprint(root)
        text, pin = pinned(root)
    except Unreadable as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 2
    if now == pin:
        print(f"rules fingerprint: {now} ({count} data files; the pin in {PIN_FILE} agrees)")
        return 0
    if argv:
        (root / PIN_FILE).write_text(PIN.sub(lambda match: match.group(1) + now + match.group(3), text),
                                     encoding="utf-8")
        print(f"{PIN_FILE} now pins {now} (it pinned {pin})")
        print("  Say above the assertion what moved the data, as the entries there do.")
        return 0
    print(f"FAIL: the shipped rules data fingerprints as {now}, and {PIN_FILE} pins {pin}")
    print("  `python3 tools/rules_fingerprint.py --write` puts the new value in the assertion; "
          "say above it what moved the data.")
    print("  If the data was not meant to change, `git diff origin/main... -- data/` shows what did.")
    print("  If the assertion itself passes with another value, this tool no longer computes what "
          "`Rules::from_values` does.")
    return 1


if __name__ == "__main__":
    sys.exit(main())
