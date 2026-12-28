"""Review private map evidence and replay the Premier League remap decisions.

See docs/CPL_REMAP.md and the Season 6 Technical remap and Remaps sections.
No function here changes a game, sends a vote or grants a league ruling.
"""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

TEAMS = (1, 2, 2, 1, 2, 1, 1, 2)
FOUR = {"rich_highlands", "lakes", "pangaea", "east_west", "rich_riverlands", "seven_seas"}
THREE = {"continents_islands", "primordial", "tilted_axis"}


def cities(selected: str) -> int:
    if selected in FOUR:
        return 4
    if selected in THREE:
        return 3
    raise ValueError("unrecognized map")


def flags(settings: dict, log: str, selected: str, last: int) -> list[str]:
    """Insufficient evidence always means review. Full maps stay in the observer."""
    needed = cities(selected) - 1
    issues = []
    shape = re.fullmatch(r"(\d+)x(\d+)/\d+", settings.get("board", ""))
    starts = {settings.get(f"start.{i}", "").replace(",", ":") for i in range(len(TEAMS))}
    starts.update(s.partition("@")[2] for s in settings.get("minors", "").split(","))
    for slot in range(len(TEAMS)):
        sites = set()
        entries = settings.get(f"expansion.{slot}", "").split(",")
        for site in entries:
            entry = re.fullmatch(r"(0|[1-9]\d*):(0|[1-9]\d*):[1-7]", site)
            if not shape or not entry or any(int(a) >= int(b) for a, b in zip(entry.groups(), shape.groups())):
                sites.clear()
                break
            sites.add(site.rpartition(":")[0])
        if len(entries) != needed or len(sites) != needed or sites.intersection(starts):
            issues.append(f"slot {slot} needs review for {needed + 1} cities by travel turn seven")
    complete = 0
    for line in log.splitlines():
        if line == "CPLREVIEW complete":
            complete += 1
        if line.startswith("CPLLOSS"):
            hit = re.fullmatch(r"CPLLOSS (10|[1-9]) ([0-7])", line)
            if not hit:
                issues.append("invalid population loss report")
            else:
                issues.append(f"check disaster in slot {hit[2]} on turn {hit[1]}")
    if last >= 11 and complete != 1:
        issues.append("missing or repeated population review through turn ten")
    return sorted(set(issues))


def replay(decisions: list[dict]) -> dict:
    """Each item describes one successive map roll for the same fixture."""
    if not isinstance(decisions, list):
        raise ValueError("expected a list of decisions")
    tokens = {1, 2}
    seen = set()
    final = None
    for entry in decisions:
        if final is not None:
            raise ValueError("decision after the final map")
        if not isinstance(entry, dict):
            raise ValueError("invalid map decision")
        name = entry.get("roll")
        if not isinstance(name, str) or not name.strip() or name in seen:
            raise ValueError("missing or repeated roll")
        seen.add(name)
        kind, turn = entry.get("kind"), entry.get("turn")
        if type(turn) is not int:
            raise ValueError("expected an integer turn")
        if kind == "technical":
            evidence = entry.get("evidence")
            if not 1 <= turn <= 10 or "votes" in entry or "confirm" in entry:
                raise ValueError("technical ruling must precede voting through turn ten")
            if not isinstance(evidence, str) or not evidence.strip():
                raise ValueError("missing technical ruling evidence")
            continue
        if kind == "keep":
            if tokens or turn != 10 or "votes" in entry or "confirm" in entry:
                raise ValueError("a vote is required while a token remains")
            final = name
            continue
        if kind != "vote" or turn != 10 or not tokens:
            raise ValueError("vote requires turn ten and an available token")
        votes = entry.get("votes")
        if not isinstance(votes, list) or len(votes) != len(TEAMS) or any(type(v) is not bool for v in votes):
            raise ValueError("expected eight yes/no votes in lobby order")
        counts = {team: sum(vote for side, vote in zip(TEAMS, votes) if side == team) for team in (1, 2)}
        if any(counts[team] and team not in tokens for team in counts):
            raise ValueError("a team without a token must vote no")
        yes = {team for team, count in counts.items() if count >= 2}
        if yes:
            if type(entry.get("confirm")) is not int or entry["confirm"] != 11:
                raise ValueError("confirm a successful vote after turn ten rolls over")
            tokens -= yes
        else:
            if "confirm" in entry:
                raise ValueError("no remap to confirm")
            final = name
    return {"unused": sorted(tokens), "final": final, "rolls": len(seen)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("decisions", type=Path)
    args = parser.parse_args()
    try:
        state = replay(json.loads(args.decisions.read_text()))
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(json.dumps(state, sort_keys=True))


if __name__ == "__main__":
    main()
