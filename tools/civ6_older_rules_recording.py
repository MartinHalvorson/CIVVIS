#!/usr/bin/env python3
"""Rewrite a recorded Gathering Storm game as an older rule set would report it.

The release check of the built-in planner replays every recording in
``tests/fixtures/differential/`` in all three runtimes (``tools/workshop_planner.py``).
Until a game under Rise and Fall and one under Standard Rules have been recorded, two
of those are made from ``live_mirror_war_events.jsonl``::

    python3 tools/civ6_older_rules_recording.py RULESET_STANDARD IN.jsonl OUT.jsonl

What the rule set has no name for is left out, and so is what its library cannot
answer. Strategic resources are sources and not a stock, and a city that could send
the Exoplanet Expedition is offered the three parts of the older mission to Mars. The
map, the people and all other numbers stay those of the recorded game.

It needs an installed Civilization VI with both expansions.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_env  # noqa: E402
from civ6_control.rivals import play  # noqa: E402

NEWEST = "RULESET_EXPANSION_2"
#: What only Gathering Storm reports of a player, a city and a rival.
SINCE_GATHERING_STORM = {
    "state": """climate competitions congress congress_dvp congress_turns_left
        diplomatic_victory_points emergencies favor favor_per_turn favor_sources power
        resolutions strategic_resource_income""".split(),
    "cities": ["power"],
    "rivals": """favor grievance_change_per_turn grievances_against_us
        our_grievances_against_them""".split(),
}
#: What Rise and Fall reports too.
SINCE_RISE_AND_FALL = {
    "state": """dark_age dedication_choices dedications era_countdown era_score
        era_score_baseline golden_age golden_age_threshold governor_points
        governor_points_spent governors heroic_golden_age historic_moments
        normal_age_threshold""".split(),
    "cities": ["falls_to", "loyalty", "loyalty_per_turn"],
    "rivals": ["dark_age", "era_score", "golden_age", "heroic_golden_age"],
}
UNREPORTED = {
    "RULESET_EXPANSION_1": (SINCE_GATHERING_STORM,),
    "RULESET_STANDARD": (SINCE_GATHERING_STORM, SINCE_RISE_AND_FALL),
}
#: City-states that came later, and one of the same kind that has always been there.
STAND_INS = {"BOLOGNA": "GENEVA", "NGAZARGAMU": "KABUL"}
MARS = [f"PROJECT_LAUNCH_MARS_{part}" for part in ("REACTOR", "HABITATION", "HYDROPONICS")]
#: A row about something the rule set does not have goes as a whole.
SUBJECT = ("t", "type", "kind", "unit", "district", "building")


def names_of(assets: Path, ruleset: str) -> set[str]:
    return {name for (name,) in play.rules(assets, ruleset, None).db.execute("select Type from Types")}


def without(value: Any, missing: set[str]) -> Any:
    """``value`` with nothing in it that names one of ``missing``."""
    def names_one(value: Any) -> bool:
        return isinstance(value, str) and value in missing

    if isinstance(value, dict):
        return {key: without(one, missing) for key, one in value.items()
                if key not in missing and not names_one(one)}
    if isinstance(value, list):
        return [without(one, missing) for one in value
                if not names_one(one)
                and not (isinstance(one, dict) and any(names_one(one.get(key)) for key in SUBJECT))]
    return value


def reported(event: dict, ruleset: str, missing: set[str]) -> dict:
    """One line of the log under ``ruleset``."""
    if event["kind"] == "seat":
        return {**event, "ruleset": ruleset}
    if event["kind"] != "state":
        return {**without(event, missing), "kind": event["kind"]}
    for city in event.get("cities") or []:
        menu = city.get("buildable") or []
        menu += [dict(row, t=part) for row in menu if row.get("t") == "PROJECT_LAUNCH_MARS_BASE"
                 for part in MARS]
    event = without(event, missing)
    for fields in UNREPORTED[ruleset]:
        for part, names in fields.items():
            for row in [event] if part == "state" else event.get(part) or []:
                for name in names:
                    row.pop(name, None)
    if ruleset == "RULESET_STANDARD":
        event["world_era"] = -1
    stock = event.get("strategic_resources") or {}
    event["strategic_resources"] = {name: min(held, 1 + held // 20) for name, held in stock.items()}
    return event


def convert(log: str, ruleset: str, missing: set[str]) -> str:
    for later, always in STAND_INS.items():
        log = log.replace(f'"CIVILIZATION_{later}"', f'"CIVILIZATION_{always}"')
    players = set(re.findall(r'"((?:CIVILIZATION|LEADER)_[A-Z0-9_]+)"', log))
    if absent := sorted(players & missing):
        raise ValueError(f"the recorded game has players {ruleset} does not have: {', '.join(absent)}")
    rows = [reported(json.loads(line), ruleset, missing) for line in log.splitlines()]
    return "".join(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n" for row in rows)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("ruleset", choices=sorted(UNREPORTED))
    parser.add_argument("recording", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--assets", type=Path, help="the game's Assets folder; found when left out")
    args = parser.parse_args()
    assets = civ6_env.assets_dir(args.assets)
    missing = names_of(assets, NEWEST) - names_of(assets, args.ruleset)
    log = args.recording.read_text(encoding="utf-8")
    args.out.write_text(convert(log, args.ruleset, missing), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
