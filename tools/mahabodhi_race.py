#!/usr/bin/env python3
"""When a live RHAI rival finishes the Mahabodhi Temple, and what the simulated chairs are set to.

The wonder is two of the twenty Diplomatic points. `gene_screen --rival-mahabodhi
PCT:FROM-TO` gives it to a rival chair in PCT% of games on a turn drawn from
FROM to TO, because the chairs' own builds come far later than a live rival's
(`src/rival_war_pace/rival_mahabodhi.rs`). This reads the live ledger for the
turns that setting stands on:

    python3 tools/live_ledger.py pull     # once, to have the games
    python3 tools/mahabodhi_race.py       # the offers, the curve, and the setting beside it

A live log cannot see a rival's city build. It does see our own: the wonder is
on a city's build list (`buildable`) from the turn the game offers it to us, and
leaves every list on the turn somebody finishes it. So a game counts once the
wonder was offered to our seat, and ends one of three ways: we built it, the
offer was withdrawn while the city that had it was still ours (a rival finished
it), or the log ended with the offer open. Our own builds and open offers are
games still running, not rivals that never finished (Kaplan-Meier).

Games: Deity, six players, a rival mod `rhai-5` or the `rhai` of early December,
40 turns or more. Both RHAI versions are read because offers are rare: our seat
needs a religion, a Temple and Woods beside its Holy Site.

⚠ It reads and prints. It starts no game and changes nothing.

⚠ Fourteen offers is a small sample: the curve is good to about fifteen points.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_ledger  # noqa: E402
import rhai_war_fit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
WONDER = "BUILDING_MAHABODHI_TEMPLE"
MODS = ("rhai-5", "rhai")
MARKS = (80, 90, 100, 110, 120, 130, 150)


def wanted(summary: dict) -> bool:
    """A six-player Deity game against either RHAI."""
    if not isinstance(summary, dict) or summary.get("difficulty") != "DIFFICULTY_DEITY":
        return False
    if "diagnostic" in summary or not set(summary.get("rival_mods") or []) & set(MODS):
        return False
    return (summary.get("seat") or {}).get("players") == 6


def games(root: Path) -> list[dict]:
    """The wanted games, read as `rhai_war_fit` reads its own."""
    before = rhai_war_fit.wanted
    rhai_war_fit.wanted = wanted
    try:
        return rhai_war_fit.games(root)
    finally:
        rhai_war_fit.wanted = before


#: An offer that left the lists this close to the end of the log is still open:
#: a list can miss a frame, and the offer comes back.
SETTLED_TURNS = 3


def offer(game: dict) -> dict | None:
    """How the wonder's offer to our seat went, or `None` when it never was offered.

    `end` is "ours", "rival" or "open"; `turn` the turn of that end. A rival's
    finish is the first turn after the LAST one on which a city of ours listed
    the wonder, with that city still ours: the offer can leave the lists for a
    turn and come back, and it leaves with a city that falls."""
    offered = gone = None
    had: set = set()
    for frame in game["frames"]:
        cities = {city.get("id"): city for city in frame.get("cities") or []
                  if isinstance(city, dict)}
        built = any(isinstance(wonder, dict) and wonder.get("type") == WONDER
                    for city in cities.values() for wonder in city.get("wonders") or [])
        listed = {cid for cid, city in cities.items()
                  if any(isinstance(item, dict) and item.get("t") == WONDER
                         for item in city.get("buildable") or [])}
        if built:
            if offered is None:
                offered = frame["turn"]
            return {"tag": game["tag"], "offered": offered, "end": "ours", "turn": frame["turn"]}
        if listed:
            if offered is None:
                offered = frame["turn"]
            had, gone = listed, None
        elif offered is not None and gone is None:
            if had & set(cities):
                gone = frame["turn"]
            else:
                # The city went, and the offer with it: no rival's finish.
                had = set()
    if offered is None:
        return None
    last = game["frames"][-1]["turn"]
    if gone is not None and last - gone >= SETTLED_TURNS:
        return {"tag": game["tag"], "offered": offered, "end": "rival", "turn": gone}
    return {"tag": game["tag"], "offered": offered, "end": "open", "turn": last}


def curve(offers: list[dict], marks=MARKS) -> dict[int, float]:
    """The share of games in which a rival has finished it by each turn (Kaplan-Meier):
    our own builds and open offers leave the count without being a finish."""
    events = sorted((row["turn"], row["end"] == "rival") for row in offers)
    out = {}
    alive, index, left = 1.0, 0, len(events)
    for mark in marks:
        while index < len(events) and events[index][0] <= mark:
            if events[index][1]:
                alive *= 1 - 1 / left
            left -= 1
            index += 1
        out[mark] = 100 * (1 - alive)
    return out


def setting(source: Path | None = None) -> tuple[int, int, int] | None:
    """`--rival-mahabodhi PCT:FROM-TO` as the Deity profiles pass it, or `None`."""
    text = (source or REPO / "tools" / "deity_gene_screen.py").read_text()
    match = re.search(r'"--rival-mahabodhi",\s*"(\d+):(\d+)-(\d+)"', text)
    return (int(match[1]), int(match[2]), int(match[3])) if match else None


def set_curve(share: int, first: int, last: int, marks=MARKS) -> dict[int, float]:
    """The share of games in which the setting has given a chair the wonder by each turn."""
    span = last - first + 1
    return {mark: share * min(max(mark - first + 1, 0), span) / span for mark in marks}


def report(root: Path) -> dict:
    played = games(root)
    offers = [row for row in map(offer, played) if row is not None]
    if not offers:
        raise SystemExit(f"no six-player Deity game against RHAI under {root} offered the wonder: "
                         "run `python3 tools/live_ledger.py pull` first")
    ours = sorted(row["turn"] for row in offers if row["end"] == "ours")
    rival = sorted(row["turn"] for row in offers if row["end"] == "rival")
    still = sorted(row["turn"] for row in offers if row["end"] == "open")
    print(f"{len(played)} live six-player Deity games against RHAI; the Mahabodhi Temple was offered "
          f"to our seat in {len(offers)}")
    print(f"  first offered on turn (median): {sorted(row['offered'] for row in offers)[len(offers) // 2]}")
    print(f"  we built it in {len(ours)}: turns {ours}")
    print(f"  a rival finished it first in {len(rival)}: turns {rival}")
    print(f"  still open when the log ended in {len(still)}: turns {still}")
    live = curve(offers)
    chosen = setting()
    drawn = set_curve(*chosen) if chosen else None
    print("\nA rival has finished it by turn T:")
    print("  turn   live    " + (f"--rival-mahabodhi {chosen[0]}:{chosen[1]}-{chosen[2]}" if chosen
                                else "(no setting in tools/deity_gene_screen.py)"))
    for mark in MARKS:
        print(f"  {mark:4d}   {live[mark]:3.0f}%" + (f"    {drawn[mark]:3.0f}%" if drawn else ""))
    if drawn:
        worst = max(abs(live[mark] - drawn[mark]) for mark in MARKS if mark <= 130)
        print("\n" + ("The setting is within twenty points of the live curve to turn 130."
                      if worst <= 20 else
                      f"The setting is {worst:.0f} points off the live curve: refit it and say so "
                      "in docs/CHEAT_SCALE.md."))
    return {"games": len(played), "offers": offers, "curve": live, "setting": chosen,
            "set_curve": drawn}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=live_ledger.CACHE_DEFAULT,
                        help="a pulled ledger cache or a folder of runs (default: the cache)")
    parser.add_argument("--json", type=Path, help="also write the numbers here")
    args = parser.parse_args(argv)
    result = report(args.root)
    if args.json:
        args.json.write_text(json.dumps(result, indent=1) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
