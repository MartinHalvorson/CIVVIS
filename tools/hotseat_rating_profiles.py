"""Find published simulator Elo fits for known Hot Seat setup shapes."""

from __future__ import annotations

import json
from pathlib import Path


def named_profiles(directory: Path):
    """Yield the published setup fits, ignoring history and unscoped Elo."""
    for path in sorted(directory.glob("strategy_elo_*.json")):
        try:
            fit = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if (isinstance(fit, dict) and fit.get("protocol") == 1
                and isinstance(fit.get("setup"), str) and fit["setup"]
                and isinstance(fit.get("ratings"), dict) and fit["ratings"]
                and isinstance(fit.get("victory_conditions"), list)):
            yield path, fit


def ratings_for_setup(directory: Path, *, players: int, map_id: str, speed: str,
                      turns: int, victories: set[str]) -> dict:
    """An exact match on the recorded dimensions, or no evidence to prefer it."""
    fits = [fit["ratings"] for _, fit in named_profiles(directory)
            if (fit.get("players"), fit.get("map"), fit.get("speed"), fit.get("turns"))
            == (players, map_id, speed, turns)
            and sorted(fit["victory_conditions"], key=str) == sorted(victories)]
    return fits[0] if len(fits) == 1 else {}
