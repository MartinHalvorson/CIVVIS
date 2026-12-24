#!/usr/bin/env python3
"""The reserved self-play hour: one file that holds the machine for a benchmark.

`self_play_hour.py --reserved` writes the file, the game supervisor and
`civ6_civvis_climb.py` start no game while it stands, and
`continuous_batch_scheduler.py` raises its CPU ceiling. All of them read it
here, so a hold means the same to each. It names its holder's PID and an expiry,
and every reader ignores a hold that is malformed, expired or owned by a dead
process, so a crashed benchmark never stalls live verification.
"""

from __future__ import annotations

import json
import math
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import _common  # noqa: E402
from civ6_env import pid_alive  # noqa: E402

HOLD_SCHEMA = "civvis_self_play_reserved/v1"
HOLD_FILE_ENV = "CIVVIS_SELF_PLAY_RESERVED_FILE"


def hold_path(override: str | Path | None = None) -> Path:
    """Path to the atomic between-game reserved-hour hold file."""
    if override is not None and str(override).strip():
        return Path(override).expanduser()
    configured = os.environ.get(HOLD_FILE_ENV, "").strip()
    if configured:
        return Path(configured).expanduser()
    return Path.home() / ".civvis-self-play-reserved.json"


def read_hold(path: Path | None = None) -> dict | None:
    """Read the raw hold payload, or `None` when absent, unreadable, or malformed."""
    target = hold_path(path)
    try:
        data = json.loads(target.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(data, dict) or data.get("schema") not in (None, HOLD_SCHEMA):
        return None
    pid = data.get("pid")
    expires = data.get("expires_epoch")
    if (isinstance(pid, bool) or not isinstance(pid, int) or pid <= 0
            or isinstance(expires, bool) or not isinstance(expires, (int, float))
            or not math.isfinite(expires)):
        return None
    return data


def active_hold(path: Path | None = None, *, now: float | None = None, alive=pid_alive) -> dict | None:
    """Return the active reserved-hour hold iff its holder is alive and unexpired.

    Fails open (returns `None`) when absent, unreadable, expired, or owned by a
    dead PID so a crashed benchmark run can never wedge the verification lane.
    """
    data = read_hold(path)
    if data is None:
        return None
    moment = time.time() if now is None else now
    if moment >= float(data["expires_epoch"]):
        return None
    if not alive(int(data["pid"])):
        return None
    return data


def describe_hold(hold: dict, *, now: float | None = None) -> str:
    moment = time.time() if now is None else now
    expires = float(hold["expires_epoch"])
    left_min = max(0, int(round((expires - moment) / 60.0)))
    until = str(hold.get("expires_utc") or _common.utc_stamp(expires))
    reason = str(hold.get("reason") or "reserved self-play benchmark hour")
    return f"{reason} by pid {hold['pid']} until {until} ({left_min}m left)"


def acquire_hold(
    path: Path | None = None, *, ttl_seconds: float, host: str = "", state_dir: Path | None = None,
    minutes: float = 60.0, pid: int | None = None, now: float | None = None, alive=pid_alive,
    reason: str = "reserved self-play benchmark hour",
) -> dict:
    """Atomically claim the between-game reserved-hour hold with a TTL fail-safe."""
    if not (math.isfinite(ttl_seconds) and ttl_seconds > 0):
        raise ValueError("ttl_seconds must be a positive finite number")
    target = hold_path(path)
    owner = os.getpid() if pid is None else pid
    moment = time.time() if now is None else now
    existing = active_hold(target, now=moment, alive=alive)
    if existing is not None and int(existing["pid"]) != owner:
        raise RuntimeError(f"reserved self-play hold already active ({describe_hold(existing, now=moment)})")
    expires = moment + float(ttl_seconds)
    payload = {
        "schema": HOLD_SCHEMA,
        "pid": owner,
        "host": host,
        "state_dir": str(state_dir) if state_dir is not None else "",
        "minutes": round(float(minutes), 1),
        "started_epoch": moment,
        "started_utc": _common.utc_stamp(moment),
        "expires_epoch": expires,
        "expires_utc": _common.utc_stamp(expires),
        "reason": reason,
    }
    _common.write_json_atomic(target, payload)
    return payload


def refresh_hold(
    path: Path | None = None, *, ttl_seconds: float, pid: int | None = None, now: float | None = None,
) -> dict | None:
    """Extend our own hold's TTL while a reserved hour is actively running."""
    if not (math.isfinite(ttl_seconds) and ttl_seconds > 0):
        return None
    target = hold_path(path)
    owner = os.getpid() if pid is None else pid
    held = read_hold(target)
    if held is None or int(held["pid"]) != owner:
        return None
    moment = time.time() if now is None else now
    expires = moment + float(ttl_seconds)
    updated = {**held, "expires_epoch": expires, "expires_utc": _common.utc_stamp(expires)}
    _common.write_json_atomic(target, updated)
    return updated


def release_hold(path: Path | None = None, *, pid: int | None = None) -> bool:
    """Release the hold only if it still belongs to `pid` (never clobber another holder)."""
    target = hold_path(path)
    owner = os.getpid() if pid is None else pid
    held = read_hold(target)
    if held is None or int(held["pid"]) != owner:
        return False
    try:
        target.unlink()
    except FileNotFoundError:
        return False
    return True
