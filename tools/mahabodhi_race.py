#!/usr/bin/env python3
"""When a live RHAI rival finishes the Mahabodhi Temple, and when the simulated rivals do.

The wonder is two of the twenty Diplomatic points, and our seat has to race for
them. This reads the live ledger for how the race goes, and prints a simulated
batch beside it:

    python3 tools/live_ledger.py pull                  # once, to have the games
    python3 tools/mahabodhi_race.py                    # the live offers and their curve
    python3 tools/mahabodhi_race.py --rows batch.jsonl # and the simulated rivals beside it

**Live.** A log cannot see a rival's city build. It does see our own: the wonder
is on a city's build list (`buildable`) from the turn the game offers it to us,
and leaves every list on the turn somebody finishes it. So a game counts once
the wonder was offered to our seat, and ends one of three ways: we built it, the
offer was withdrawn while the city that had it was still ours (a rival finished
it), or the log ended with the offer open. Our own builds and open offers are
games still running, not rivals that never finished (Kaplan-Meier).

Games: Deity, six players, a rival mod `rhai-5` or the `rhai` of early December,
40 turns or more. Both RHAI versions are read because offers are rare: our seat
needs a religion, a Temple and Woods beside its Holy Site.

**Simulated.** `gene_screen` rows say who built the wonder and when
(`mahabodhi_temple`, `mahabodhi_built_turn`), read from the real board. The same
curve is drawn from them: a rival's build is a finish, ours and the end of the
game are not. It is printed for every game and for the games in which our seat
founded a religion, which is what a live offer needs.

⚠ Ask the real board. A seat's own view hides a wonder in a city it has not
seen, so `wonder_built` from inside a rule calls a far rival's wonder unbuilt.
"The simulated rivals leave the Mahabodhi alone until turn 130" was read that
way on 2026-12-26 and was wrong: they build it at the live pace.

⚠ It reads and prints. It starts no game and changes nothing.

⚠ Fourteen live offers is a small sample: the live curve is good to about
fifteen points.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_ledger  # noqa: E402
import rhai_war_fit  # noqa: E402

WONDER = "BUILDING_MAHABODHI_TEMPLE"
MODS = ("rhai-5", "rhai")
MARKS = (80, 90, 100, 110, 120, 130, 150)
#: Past this many standard errors the two curves differ by more than chance.
LIMIT = 2.0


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


def simulated(paths: list[Path]) -> list[dict]:
    """Our seat's row of every game in `paths`, as an offer-like record: `end` is who
    built the wonder ("ours", "rival" or "open" when nobody had by the end), `turn`
    the turn of that, `founded` whether our seat founded a religion."""
    games = []
    for path in paths:
        with path.open() as lines:
            for line in lines:
                if not line.strip():
                    continue
                row = json.loads(line)
                if row.get("kind") != "game":
                    continue
                who = row.get("mahabodhi_temple")
                end = "ours" if who == "ours" else "rival" if who else "open"
                turn = row.get("mahabodhi_built_turn") if who else None
                games.append({"seed": row.get("seed"), "end": end,
                              "turn": turn if turn is not None else row.get("turn", 0),
                              "founded": bool(row.get("founded_religion")),
                              "has_fields": "mahabodhi_temple" in row or "mahabodhi_built_turn" in row})
    return games


def sooner(first: list[dict], second: list[dict]) -> float:
    """How much sooner rivals finish in `first` than in `second`, in standard errors
    (the log-rank test): above zero they are sooner in `first`. Zero when neither has
    a finish."""
    rows = [(row["turn"], row["end"] == "rival", 0) for row in first]
    rows += [(row["turn"], row["end"] == "rival", 1) for row in second]
    left = [len(first), len(second)]
    seen = expected = spread = 0.0
    for turn in sorted({turn for turn, _, _ in rows}):
        here = [row for row in rows if row[0] == turn]
        finished = sum(1 for _, rival, _ in here if rival)
        total = left[0] + left[1]
        if finished and total > 1:
            seen += sum(1 for _, rival, group in here if rival and group == 0)
            expected += finished * left[0] / total
            spread += (finished * left[0] * left[1] * (total - finished)
                       / (total * total * (total - 1)))
        for _, _, group in here:
            left[group] -= 1
    return (seen - expected) / spread ** 0.5 if spread else 0.0


def won(offers: list[dict]) -> tuple[int, int]:
    """Races our seat won, and races that were decided."""
    ours = sum(row["end"] == "ours" for row in offers)
    return ours, ours + sum(row["end"] == "rival" for row in offers)


def report(root: Path, rows: list[Path] | None = None) -> dict:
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
    result = {"games": len(played), "offers": offers, "curve": live}
    columns = [("live", live)]
    if rows:
        batch = simulated(rows)
        if not batch:
            raise SystemExit(f"no game row in {', '.join(map(str, rows))}")
        if not any(row["has_fields"] for row in batch):
            raise SystemExit("these rows do not say who built the Mahabodhi Temple: play them on a "
                             "gene_screen that writes `mahabodhi_temple` and `mahabodhi_built_turn`")
        founded = [row for row in batch if row["founded"]]
        print(f"\n{len(batch)} simulated games; our seat founded a religion in {len(founded)}")
        for label, part in (("every game", batch), ("our seat founded", founded)):
            mine = sorted(row["turn"] for row in part if row["end"] == "ours")
            theirs = sum(row["end"] == "rival" for row in part)
            median = f", median turn {mine[len(mine) // 2]}" if mine else ""
            print(f"  {label}: we built it in {len(mine)}{median}; a rival in {theirs}; "
                  f"nobody in {len(part) - len(mine) - theirs}")
        columns.append(("simulated", curve(batch)))
        result["simulated"] = columns[-1][1]
        if founded:
            columns.append(("simulated, our seat founded", curve(founded)))
            result["simulated_founded"] = columns[-1][1]
            live_won, sim_won = won(offers), won(founded)
            print(f"  races our seat won: live {live_won[0]} of {live_won[1]}, simulated "
                  f"{sim_won[0]} of {sim_won[1]} where it founded")
    print("\nA rival has finished it by turn T:")
    print("  turn  " + "  ".join(f"{name:>9}" if index < 2 else name
                                 for index, (name, _) in enumerate(columns)))
    for mark in MARKS:
        print(f"  {mark:4d}  " + "  ".join(f"{column[mark]:8.0f}%" for _, column in columns))
    if rows:
        print()
        for name, part in (("in every simulated game", batch), ("where our seat founded", founded)):
            if not part:
                continue
            gap = sooner(part, offers)
            result.setdefault("sooner", {})[name] = gap
            if abs(gap) <= LIMIT:
                print(f"Rivals {name}: no sooner or later than live by more than chance "
                      f"({gap:+.1f} standard errors).")
            else:
                print(f"Rivals {name}: {'SOONER' if gap > 0 else 'LATER'} than live "
                      f"({gap:+.1f} standard errors). See docs/CHEAT_SCALE.md before trusting a "
                      "result that turns on this wonder.")
    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=live_ledger.CACHE_DEFAULT,
                        help="a pulled ledger cache or a folder of runs (default: the cache)")
    parser.add_argument("--rows", type=Path, nargs="+", metavar="FILE",
                        help="gene_screen rows to print beside the live curve")
    parser.add_argument("--json", type=Path, help="also write the numbers here")
    args = parser.parse_args(argv)
    result = report(args.root, args.rows)
    if args.json:
        args.json.write_text(json.dumps(result, indent=1) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
