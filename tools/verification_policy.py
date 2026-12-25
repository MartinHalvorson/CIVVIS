"""The host's verification policy: a plain KEY=VALUE file read as data.

`~/.civvis-verification-policy` (or the file `CIVVIS_VERIFICATION_POLICY`
names) says how this computer plays its live games. The shell launchers read
the same file; `read_policy_value` reads it exactly as they do.
"""

from __future__ import annotations

import os
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path


def verification_policy_path() -> Path:
    """The host's verification policy, as the supervisor and launcher read it."""
    override = os.environ.get("CIVVIS_VERIFICATION_POLICY")
    return Path(override) if override else Path.home() / ".civvis-verification-policy"


def read_policy_value(key: str, path: Path | None = None) -> str | None:
    """`key`'s value in the plain KEY=VALUE policy file, or None.

    Parsed as data, exactly like `read_difficulty_policy` in
    tools/ops/civvis-game-supervisor.sh: everything after `#` is a comment,
    whitespace is dropped, the last assignment wins, and the file is never
    sourced. A missing or unreadable file reads as unset.
    """
    path = verification_policy_path() if path is None else path
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    value = None
    for raw in text.splitlines():
        line = "".join(raw.split("#", 1)[0].split())
        if "=" not in line:
            continue
        name, _, found = line.partition("=")
        if name == key:
            value = found
    return value


def parse_share(value: str) -> float:
    """A share written as `0.25` or as `1/3`."""
    top, slash, bottom = value.partition("/")
    return float(top) / float(bottom) if slash else float(value)


@dataclass(frozen=True)
class PolicyNumber:
    """A number the policy file may set, with what an unset or a wrong one reads as."""

    key: str
    convert: Callable[[str], float]
    accepts: Callable[[float], bool]
    #: What the log says of a value that is not accepted, after the value itself.
    wrong: str
    default: float = 0

    def parse(self, value: str | None) -> float:
        if value is None or value == "":
            return self.default
        try:
            number = self.convert(value)
        except (ValueError, ZeroDivisionError):
            number = None
        if number is not None and self.accepts(number):
            return number
        print(f"[policy] ignoring {self.key}={value!r}: {self.wrong}", flush=True)
        return self.default

    def read(self, path: Path | None = None) -> float:
        """The policy file's number."""
        return self.parse(read_policy_value(self.key, path))

    def resolve(self, flag: object, path: Path | None = None) -> float:
        """The command line's number, or the policy file's when no flag was given."""
        return self.read(path) if flag is None else self.parse(str(flag))
