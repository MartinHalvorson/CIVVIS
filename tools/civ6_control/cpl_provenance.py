"""Bind an offline Premier fixture to the runner and its first-turn observer."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import re

from . import cpl_art

PROFILE = "premier-runner-1"
ROOT = Path(__file__).resolve().parents[2]


def sources(root: Path) -> list[Path]:
    tools = root / "tools"
    control = tools / "civ6_control"
    files = [tools / name for name in ("civ6_cpl_match.py", "civ6_cpl_series.py", "civ6_lab.py")]
    files.append(root / "crates/civvis-rules/src/premier/roster.json")
    files.extend(control / name for name in ("install.py", "rival_fair.py", "rival_mods.py"))
    files.extend(p for p in control.glob("cpl*") if p.suffix in {".lua", ".py"} and not p.name.endswith("_test.lua"))
    files.extend(p for p in (control / "mod").glob("*") if p.suffix in {".lua", ".xml", ".modinfo", ".sql"}
                 and not p.name.endswith("_test.lua"))
    return files


def fingerprint(root: Path = ROOT) -> str:
    """Content and relative names, independent of the machine and checkout."""
    rows = {p.relative_to(root).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sources(root)}
    return hashlib.sha256(json.dumps(rows, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def check(source: dict, observed: dict, lock: dict) -> None:
    runner = source.get("runner")
    if not any(k in data for k, data in (("runner", source), ("runner", observed), ("runner_profile", lock))):
        return  # Pre-registration plans retain their historical evidence.
    if (lock.get("runner_profile") != PROFILE or not isinstance(runner, str)
            or not re.fullmatch("[a-f0-9]{64}", runner) or lock.get("scripts") != runner
            or observed.get("runner") != runner):
        raise ValueError("Premier runner differs from pinned plan or first-turn observer")
    expected = dict(FrontEndActions=16, InGameActions=19 if cpl_art.OWL in source["draft"]["seats"] else 20)
    if source.get("skipped_expansion_art_actions") != expected:
        raise ValueError("unexpected Expanded registration for this draft")


def conditions(source: dict) -> dict:
    """Keep the profile constant when exactly the expected Owl registry was loaded."""
    fields = {key: value for key, value in source.items() if key != "draft"}
    if "runner" in fields:
        # check() has verified the two exact draft-specific counts in both arms.
        fields["skipped_expansion_art_actions"] = "draft-specific-owl-1"
    return fields
