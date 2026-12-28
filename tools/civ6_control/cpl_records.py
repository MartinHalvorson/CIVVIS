"""Opening readback, practice-only trade policy and local Premier turn saves."""

from __future__ import annotations

import hashlib
import json
import re
import shutil
from pathlib import Path

# Base/Assets/UI/Options.lua uses 999999 for LOC_OPTIONS_ALL_AUTOSAVES.
SAVES = {"AutoSaveFrequency": 1, "AutoSaveKeepCount": 999999}
IMMEDIATE_GOLD = """
UPDATE DealItems SET AllowDurationTrade=0 WHERE DealItemType='DEAL_ITEM_GOLD';
"""
# Optional additional restriction in a separate practice cohort. The
# ordinary CPL setup leaves every Governor's eligibility unchanged.
DOMESTIC_AMANI = """
UPDATE Governors SET AssignCityState=0 WHERE GovernorType='GOVERNOR_THE_AMBASSADOR';
"""


def amani_policy(db, domestic):
    eligible = {name for name, in db.execute("SELECT GovernorType FROM Governors WHERE AssignCityState=1")}
    ambassador = list(db.execute(
        "SELECT AssignCityState FROM Governors WHERE GovernorType='GOVERNOR_THE_AMBASSADOR'"))
    foreign = {"GOVERNOR_IBRAHIM", "GOVERNOR_LIME_TEO_OWL_EMISSARY"}
    if not domestic:
        foreign.add("GOVERNOR_THE_AMBASSADOR")
    if eligible != foreign or [row[0] for row in ambassador] != [int(not domestic)]:
        raise ValueError("unverified governor eligibility for city-states")
    # Keep ordinary receipts compatible with archived unrestricted pairs.
    return {"amani_policy": "domestic"} if domestic else {}



def gold_policy(db, immediate):
    rows = list(db.execute("SELECT AllowDurationTrade FROM DealItems WHERE DealItemType='DEAL_ITEM_GOLD'"))
    if [row[0] for row in rows] != [int(not immediate)]:
        raise ValueError("unexpected duration policy for gold")
    return "immediate" if immediate else "monitored"


def board(request, actual):
    expected = {"ruleset": "RuleSet", "speed": "GameSpeed", "era": "StartEra",
                "map_script": "MapScript", "map_size": "MapSize"}
    errors = [f"unexpected or absent {key}" for key, name in expected.items()
              if not request.get(name) or actual.get(key) != request[name]]
    wonders = actual.get("wonders", "").split(",")
    if (not all(re.fullmatch(r"FEATURE_[A-Z0-9_]+", name) for name in wonders)
            or len(set(wonders)) != len(wonders)):
        errors.append("unverified natural wonders on the map")
    forbidden = set(request["GameValues"]["EXCLUDE_NATURAL_WONDERS"])
    for feature in sorted(forbidden.intersection(wonders)):
        errors.append(f"excluded natural wonder on the map {feature}")
    return errors


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def preserve(saves: Path, out: Path, last: int) -> dict:
    """Copy only this arm's autosaves after the private game process exits."""
    if not 0 <= last <= 251:
        raise ValueError("invalid final turn")
    directory = out / "turns"
    directory.mkdir(mode=0o700)
    entries = []
    for path in sorted(saves.glob("AutoSave_*.Civ6Save")):
        match = re.fullmatch(r"AutoSave_(\d{4})\.Civ6Save", path.name)
        if not match or path.is_symlink() or not path.is_file() or path.stat().st_size == 0:
            continue
        destination = directory / path.name
        shutil.copyfile(path, destination)
        destination.chmod(0o600)
        entries.append({"turn": int(match[1]), "file": path.name, "bytes": destination.stat().st_size,
                        "sha256": digest(destination)})
    (directory / "index.json").write_text(json.dumps(entries, indent=2) + "\n")
    # The runner may stop during the final turn. Require every completed turn.
    present = {row["turn"] for row in entries}
    return {"saved": len(entries), "first": min(present, default=None), "last": max(present, default=None),
            "missing": sorted(set(range(1, last)) - present)}


def verify(out: Path, game=None) -> list[str]:
    directory = out / "turns"
    index = directory / "index.json"
    if directory.is_symlink() or index.is_symlink():
        raise ValueError("unexpected link in turn archive")
    entries = json.loads(index.read_text())
    errors = []
    seen = set()
    for row in entries:
        turn = row["turn"]
        if (type(turn) is not int or not 0 <= turn <= 251 or turn in seen
                or row["file"] != f"AutoSave_{turn:04d}.Civ6Save"):
            raise ValueError("invalid autosave manifest")
        seen.add(turn)
        path = directory / row["file"]
        if (path.is_symlink() or not path.is_file() or path.stat().st_size != row["bytes"]
                or row["bytes"] <= 0 or digest(path) != row["sha256"]):
            errors.append(f"invalid turn save {turn}")
    if game is None:
        game = json.loads((out / "match.json").read_text())
    last = game["last_turn"]
    if type(last) is not int or not 1 < last <= 251:
        raise ValueError("no completed turns")
    if set(range(1, last)) - seen:
        errors.append("missing turn saves")
    return errors


def main():
    import argparse
    parser = argparse.ArgumentParser(description="Check the local autosave archive from a private Premier practice game.")
    parser.add_argument("game", type=Path, help="directory containing match.json and turns/")
    args = parser.parse_args()
    try:
        errors = verify(args.game)
    except (ValueError, OSError, KeyError, TypeError) as exc:
        parser.error(str(exc))
    print(json.dumps({"errors": errors}))
    return int(bool(errors))


if __name__ == "__main__":
    raise SystemExit(main())
