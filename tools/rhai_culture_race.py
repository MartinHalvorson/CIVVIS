#!/usr/bin/env python3
"""How near a live RHAI rival comes to a Culture victory, and how near the simulated ones do.

A rival wins on Culture when its visitors from abroad outnumber the domestic
tourists of every other player. Live RHAI v5 does win that way at Deity, and how
often the simulated rival chairs do follows the Tourism they make
(`RHAI_TOURISM` in `src/game/rival_yield_curve.rs`). This reads both sides:

    python3 tools/live_ledger.py pull                     # once, to have the games
    python3 tools/rhai_culture_race.py                    # the live race
    python3 tools/rhai_culture_race.py --rows batch.jsonl # and a simulated batch beside it

**Live.** Deity, six players, rival mod `rhai-5`, games logged from their first
turn. Every state row lists the rivals our seat has met with their visitors
(`foreign_tourists`), the visitors they need (`culture_tourists_required`) and
their Tourism a turn. A game's outcome names the victory that ended it.

**Simulated.** `gene_screen --trace` rows: the `game` row and every `rival` row
carry `foreign` and `domestic` tourists and `tourism` at turns 10 to 100 by tens
and 125, 150 and 175. A rival needs one visitor more than the most domestic
tourists among the other living seats, ours included.

⚠ A live game ends when our seat dies, and a simulated one plays on. So a
simulated Culture win counts only while our seat is alive, as a live one must.

⚠ It reads and prints. It starts no game and changes nothing.
"""

from __future__ import annotations

import argparse
import json
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_ledger  # noqa: E402
import rhai_war_fit  # noqa: E402

#: The turns the race is read at: a simulated row has a sample at each.
MARKS = (80, 100, 125, 150)
#: Culture wins are counted up to these turns, and to the end.
BY = (125, 150, 175)
#: `outcome.victory` of a Culture victory in a live summary.
CULTURE = 3


def outcomes(root: Path) -> dict[str, dict]:
    """Each live game's outcome by its tag: the one its last part logged."""
    found: dict[str, tuple[int, dict]] = {}
    for run in live_ledger.run_dirs(root):
        try:
            outcome = json.loads((run / "summary.json").read_text()).get("outcome")
        except (OSError, ValueError):
            continue
        if not isinstance(outcome, dict):
            continue
        match = live_ledger.CONT.match(run.name)
        stem, index = (match["stem"], int(match["index"])) if match else (run.name, 0)
        if stem not in found or index >= found[stem][0]:
            found[stem] = (index, outcome)
    return {stem: outcome for stem, (_, outcome) in found.items()}


def rival_culture_win(outcome: dict | None) -> int | None:
    """The turn a rival won this live game on Culture, if one did."""
    if not outcome or outcome.get("won") or outcome.get("kind") != "victory":
        return None
    if outcome.get("victory") != CULTURE and outcome.get("victory_type") != "VICTORY_CULTURE":
        return None
    turn = outcome.get("turn")
    return turn if isinstance(turn, int) else None


def live_share(frame: dict) -> float | None:
    """The share of the visitors it needs that the nearest rival in a live state row has."""
    shares = [(rival.get("foreign_tourists") or 0) / rival["culture_tourists_required"]
              for rival in frame.get("rivals") or []
              if (rival.get("culture_tourists_required") or 0) > 0]
    return max(shares) if shares else None


def live_tourism(frame: dict) -> list[float]:
    """The Tourism a turn of every rival in a live state row that has a city to show."""
    return [float(rival["tourism"]) for rival in frame.get("rivals") or []
            if (rival.get("public_stats") or {}).get("city_count") and rival.get("tourism") is not None]


def live_race(games: list[dict], ended: dict[str, dict], marks=MARKS) -> dict:
    """The live race: games, the turns rivals won on Culture, and at each mark the
    nearest rival's share of every game and the Tourism of every rival."""
    race = {"games": 0, "wins": [], "shares": {mark: [] for mark in marks},
            "tourism": {mark: [] for mark in marks}}
    for game in games:
        if not game.get("whole"):
            continue
        race["games"] += 1
        won = rival_culture_win(ended.get(game["tag"]))
        if won is not None:
            race["wins"].append(won)
        for frame in game["frames"]:
            if frame.get("turn") in race["shares"]:
                share = live_share(frame)
                if share is not None:
                    race["shares"][frame["turn"]].append(share)
                race["tourism"][frame["turn"]].extend(live_tourism(frame))
    return race


def simulated_share(seats: list[tuple[bool, dict]]) -> float | None:
    """The nearest rival's share at one turn. `seats` are (ours, trace sample) of the
    living seats: a rival needs one visitor more than the most domestic tourists
    among the others."""
    best = None
    for index, (ours, sample) in enumerate(seats):
        if ours:
            continue
        others = [other.get("domestic") or 0 for at, (_, other) in enumerate(seats) if at != index]
        if not others:
            continue
        share = (sample.get("foreign") or 0) / (max(others) + 1)
        best = share if best is None else max(best, share)
    return best


def row_race(paths: list[Path], marks=MARKS) -> dict:
    """The same reading of `gene_screen --trace` rows."""
    games: dict[tuple[str, int], dict] = {}
    for path in paths:
        with path.open() as handle:
            for line in handle:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if row.get("kind") not in ("game", "rival") or not row.get("trace"):
                    continue
                game = games.setdefault((str(path), row.get("seed")), {"ours": None, "rivals": []})
                if row["kind"] == "game":
                    game["ours"] = row
                else:
                    game["rivals"].append(row)
    race = {"games": 0, "wins": [], "shares": {mark: [] for mark in marks},
            "tourism": {mark: [] for mark in marks}}
    for game in games.values():
        ours = game["ours"]
        if ours is None:
            continue
        race["games"] += 1
        if not ours.get("win") and ours.get("victory") == "culture" and ours.get("alive"):
            race["wins"].append(ours.get("turn"))
        for mark in marks:
            seats = []
            for is_ours, row in [(True, ours)] + [(False, rival) for rival in game["rivals"]]:
                sample = next((one for one in row["trace"] if one.get("turn") == mark), None)
                if sample and sample.get("alive"):
                    seats.append((is_ours, sample))
                    if not is_ours:
                        race["tourism"][mark].append(float(sample.get("tourism") or 0))
            if not any(is_ours for is_ours, _ in seats):
                continue  # live, the game is over once our seat is dead
            share = simulated_share(seats)
            if share is not None:
                race["shares"][mark].append(share)
    return race


def quartiles(values: list[float]) -> tuple[float, float, float] | None:
    """The lower quartile, the median and the upper quartile."""
    if not values:
        return None
    ordered = sorted(values)
    at = lambda share: ordered[min(len(ordered) - 1, int(len(ordered) * share))]  # noqa: E731
    return at(0.25), statistics.median(ordered), at(0.75)


def won_by(race: dict, turn: int | None) -> float:
    """The percentage of games a rival had won on Culture by `turn`, or by the end."""
    wins = [win for win in race["wins"] if turn is None or win <= turn]
    return 100.0 * len(wins) / race["games"] if race["games"] else 0.0


def render(name: str, race: dict) -> list[str]:
    by = " / ".join(f"{won_by(race, turn):.0f}%" for turn in (*BY, None))
    lines = [f"{name}: {race['games']} games, a rival won on Culture in {len(race['wins'])}"
             f" (by turn {' / '.join(map(str, BY))} / the end: {by}; turns {sorted(race['wins'])})"]
    for mark, shares in race["shares"].items():
        cut = quartiles(shares)
        if cut is None:
            continue
        tourism = race["tourism"][mark]
        half = 100.0 * sum(1 for share in shares if share >= 0.5) / len(shares)
        lines.append(
            f"  turn {mark:3d}: {len(shares):3d} games, the nearest rival has"
            f" {100 * cut[0]:3.0f} / {100 * cut[1]:3.0f} / {100 * cut[2]:3.0f}% of the visitors it needs"
            f" (quartiles), half or more in {half:3.0f}% of games;"
            f" a rival makes {statistics.fmean(tourism) if tourism else 0.0:6.1f} Tourism a turn")
    return lines


def report(root: Path, rows: list[Path] | None = None) -> dict:
    live = live_race(rhai_war_fit.games(root), outcomes(root))
    out = {"live": live}
    print("\n".join(render("Live RHAI v5 at Deity", live)))
    if rows:
        simulated = row_race(rows)
        out["simulated"] = simulated
        print("\n".join(render("Simulated", simulated)))
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=live_ledger.CACHE_DEFAULT,
                        help="the pulled ledger (default: %(default)s)")
    parser.add_argument("--rows", type=Path, nargs="+", metavar="FILE",
                        help="gene_screen --trace rows to set beside the live race")
    parser.add_argument("--json", type=Path, help="also write the numbers here")
    args = parser.parse_args(argv)
    out = report(args.root, args.rows)
    if args.json:
        args.json.write_text(json.dumps(out, indent=1, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
