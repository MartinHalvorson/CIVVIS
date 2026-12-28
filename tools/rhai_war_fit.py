#!/usr/bin/env python3
"""When live RHAI opens a war on our seat, and whether the simulated chairs still agree.

The rival chairs of `--rival-mod rhai-5-live` roll `rhai_logit`
(`src/rival_war_pace.rs`) each turn to open a war on the measured seat. Its terms
were fitted on the live ledger. This reads the ledger again, prints the tables
the fit stands on and fits the same terms, so the next refit is one command and
not a day of scripts:

    python3 tools/live_ledger.py pull        # once, to have the games
    python3 tools/rhai_war_fit.py            # tables, the fit, and the chairs' terms beside it
    python3 tools/rhai_war_fit.py --json fit.json

A row is one turn on which a major rival that our seat had met was at peace
with it; `war` says whether that rival was at war with it on the next recorded
turn. Only what the log holds is counted, which is why the chairs read the same
things: the nearest city of the rival's that the seat HAS SEEN (the bridge lists
a rival city once its plot is revealed), the rival's soldiers IN THE SEAT'S
SIGHT within four tiles of its cities, whether another major is at war with it,
and the turn.

Games: Deity, six players, the rival mod `rhai-5`, 40 turns or more. A
`<tag>-contN` continuation is joined to its game. The ledger also holds games
against the RHAI of early December (`rhai`), which opened wars half as often:
they are another rival and are left out.

A rival cannot declare on every one of those turns, and the chairs do not roll
on them either: a declared friend or ally (no war in 933 turns), and a rival
inside the peace treaty of its last war on us, which the game holds for ten
turns (no war came sooner than `TREATY_TURNS` turns after the peace). The fit
leaves both out.

⚠ It reads and prints. It starts no game and changes nothing.

⚠ Rival-turns of one game are not independent draws, so every error is clustered
by game. The simulated side of the comparison is `gene_screen`'s own census
(`rival_friend_census`, `rival_war_turns`, `war_starts` in its rows); read those
with `tools/deity_gene_screen.py`'s field check.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_ledger  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
#: Map widths of the shipped sizes: the grid wraps east to west.
WIDTH = {"MAPSIZE_DUEL": 44, "MAPSIZE_TINY": 60, "MAPSIZE_SMALL": 74,
         "MAPSIZE_STANDARD": 84, "MAPSIZE_LARGE": 96, "MAPSIZE_HUGE": 106}
#: `SOLDIER_TILES` and `SOLDIER_CAP` in `src/rival_war_pace.rs`.
SOLDIER_TILES, SOLDIER_CAP = 4, 4
FRIENDS = ("DIPLO_STATE_DECLARED_FRIEND", "DIPLO_STATE_ALLIED")
#: The rival mod the chairs of `--rival-mod rhai-5-live` play.
MOD = "rhai-5"
#: Turns from the first frame at peace again in which no rival declared anew.
TREATY_TURNS = 8
#: The raw-turn bands of `BOND_BANDS` in `src/rival_war_pace.rs`, which the
#: simulated census (`rival_friend_census`) uses too.
BANDS = ((1, 30), (31, 60), (61, 90), (91, 120), (121, 150), (151, 10 ** 6))
#: The fitted terms, in the order printed, and the constant each one is in
#: `src/rival_war_pace.rs`.
TERMS = (("bias", "RHAI_BIAS"), ("near", "RHAI_NEAR"), ("unseen", "RHAI_UNSEEN"),
         ("soldiers", "RHAI_SOLDIERS"), ("also", "RHAI_ALSO"), ("middle", "RHAI_MIDDLE"))


def hexdist(a: tuple[int, int], b: tuple[int, int], width: int) -> int:
    """Tiles between two plots of the game's grid: odd rows sit half a tile east, x wraps."""
    (x1, y1), (x2, y2) = a, b
    q1 = x1 - (y1 - (y1 & 1)) // 2
    best = 10 ** 6
    for shift in (-width, 0, width):
        q2 = (x2 + shift) - (y2 - (y2 & 1)) // 2
        dq, dr = q1 - q2, y1 - y2
        best = min(best, max(abs(dq), abs(dr), abs(dq + dr)))
    return best


def wanted(summary: dict) -> bool:
    """A finished-enough six-player Deity game against RHAI."""
    if not isinstance(summary, dict) or summary.get("difficulty") != "DIFFICULTY_DEITY":
        return False
    if "diagnostic" in summary:
        return False
    if MOD not in (summary.get("rival_mods") or []):
        return False
    return (summary.get("seat") or {}).get("players") == 6


def games(root: Path) -> list[dict]:
    """Each wanted game: its tag, map width, the last `state` frame of every turn, and
    whether the log has it from its start (a continuation alone does not)."""
    segments: dict[str, list[tuple[int, Path, dict]]] = defaultdict(list)
    for run in live_ledger.run_dirs(root):
        try:
            summary = json.loads((run / "summary.json").read_text())
        except (OSError, ValueError):
            continue
        if not wanted(summary) or live_ledger.events_path(run) is None:
            continue
        match = live_ledger.CONT.match(run.name)
        stem, index = (match["stem"], int(match["index"])) if match else (run.name, 0)
        segments[stem].append((index, run, summary))
    out = []
    for stem in sorted(segments):
        frames: dict[int, dict] = {}
        size = None
        for _, run, summary in sorted(segments[stem], key=lambda part: part[0]):
            size = size or (summary.get("seat") or {}).get("size") or summary.get("map_size")
            with live_ledger.open_events(live_ledger.events_path(run)) as handle:
                for line in handle:
                    if '"state"' not in line:
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    turn = event.get("turn")
                    if event.get("kind") == "state" and isinstance(turn, int) \
                            and isinstance(event.get("rivals"), list):
                        frames[turn] = event
        if frames and max(frames) >= 40:
            out.append({"tag": stem, "width": WIDTH.get(size, 74), "whole": min(frames) <= 5,
                        "frames": [frames[turn] for turn in sorted(frames)]})
    return out


def rival_turns(game: dict) -> tuple[list[dict], dict]:
    """The game's rows (see the module) and its marks: first war, contacts, near pairs."""
    width = game["width"]
    ours_first: dict = {}
    theirs_first: dict = {}
    met: dict[int, int] = {}
    near: dict[int, tuple[int, str]] = {}
    first_war = None
    per_rival: dict[int, list[dict]] = defaultdict(list)
    for event in game["frames"]:
        turn = event["turn"]
        ours = {}
        for city in event.get("cities") or []:
            if isinstance(city, dict) and "x" in city:
                ours[city.get("id")] = (city["x"], city["y"])
                ours_first.setdefault(city.get("id"), turn)
        at_war = {rival.get("player") for rival in event["rivals"] if rival.get("at_war")}
        if at_war and first_war is None:
            first_war = turn
        for rival in event["rivals"]:
            player = rival.get("player")
            met.setdefault(player, turn)
            best = None
            for city in rival.get("cities") or []:
                if not isinstance(city, dict) or "x" not in city:
                    continue
                key = (player, city.get("id"))
                theirs_first.setdefault(key, turn)
                for ours_id, pos in ours.items():
                    tiles = hexdist(pos, (city["x"], city["y"]), width)
                    if best is None or tiles < best[0]:
                        best = (tiles, ours_id, key)
            if best and best[0] <= 7 and player not in near:
                a, b = ours_first[best[1]], theirs_first[best[2]]
                near[player] = (turn, "ours" if a > b else "theirs" if b > a else "same turn")
            soldiers = sum(
                1 for unit in rival.get("units") or []
                if isinstance(unit, dict) and (unit.get("combat") or unit.get("ranged"))
                and not unit.get("embarked")
                and any(hexdist(pos, (unit["x"], unit["y"]), width) <= SOLDIER_TILES
                        for pos in ours.values()))
            per_rival[player].append({
                "game": game["tag"], "turn": turn, "rival": player,
                "at_war": bool(rival.get("at_war")), "tiles": best[0] if best else None,
                "soldiers": soldiers, "also": bool(at_war - {player}),
                "friend": rival.get("diplomatic_state") in FRIENDS,
                "state": rival.get("diplomatic_state"),
                "power": math.log(max(rival.get("military") or 0, 1)
                                  / max(event.get("military") or 0, 1)),
            })
    rows = []
    for series in per_rival.values():
        peace = None
        for now, after in zip(series, series[1:]):
            if now["at_war"] and not after["at_war"]:
                peace = after["turn"]
            # A gap in the log is not a next turn.
            if now["at_war"] or after["turn"] - now["turn"] > 3:
                continue
            treaty = peace is not None and now["turn"] - peace < TREATY_TURNS
            rows.append({**now, "war": after["at_war"], "treaty": treaty})
    marks = {"tag": game["tag"], "last": game["frames"][-1]["turn"], "first_war": first_war,
             "met": met, "near": near, "whole": game.get("whole", True),
             "wars_100": sum(1 for row in rows if row["war"] and row["turn"] < 100)}
    return rows, marks


def features(row: dict) -> list[float]:
    """One row as the chairs' model reads it, in the order of [`TERMS`]."""
    tiles = row["tiles"]
    return [
        1.0,
        1.0 if tiles is not None and tiles <= 15 else 0.0,
        1.0 if tiles is None else 0.0,
        min(row["soldiers"], SOLDIER_CAP) / SOLDIER_CAP,
        1.0 if row["also"] else 0.0,
        1.0 if 76 <= row["turn"] <= 150 else 0.0,
    ]


def _solve(matrix: list[list[float]], vector: list[float]) -> list[float]:
    size = len(matrix)
    work = [row[:] + [vector[i]] for i, row in enumerate(matrix)]
    for i in range(size):
        pivot = max(range(i, size), key=lambda r: abs(work[r][i]))
        work[i], work[pivot] = work[pivot], work[i]
        lead = work[i][i]
        work[i] = [value / lead for value in work[i]]
        for r in range(size):
            if r != i and work[r][i]:
                factor = work[r][i]
                work[r] = [a - factor * b for a, b in zip(work[r], work[i])]
    return [work[i][size] for i in range(size)]


def logistic(xs: list[list[float]], ys: list[int], groups: list) -> tuple[list[float], list[float]]:
    """Coefficients and their standard errors clustered by `groups` (Newton steps)."""
    width = len(xs[0])
    beta = [0.0] * width
    hessian = []
    for _ in range(80):
        gradient = [0.0] * width
        hessian = [[1e-9 if i == j else 0.0 for j in range(width)] for i in range(width)]
        for x, y in zip(xs, ys):
            p = 1 / (1 + math.exp(-max(-30.0, min(30.0, sum(b * v for b, v in zip(beta, x))))))
            weight = p * (1 - p)
            for i in range(width):
                if x[i]:
                    gradient[i] += (y - p) * x[i]
                    for j in range(width):
                        if x[j]:
                            hessian[i][j] += weight * x[i] * x[j]
        step = _solve(hessian, gradient)
        beta = [b + s for b, s in zip(beta, step)]
        if max(abs(s) for s in step) < 1e-10:
            break
    inverse_columns = [_solve(hessian, [1.0 if i == j else 0.0 for i in range(width)])
                       for j in range(width)]
    inverse = [[inverse_columns[j][i] for j in range(width)] for i in range(width)]
    scores: dict = defaultdict(lambda: [0.0] * width)
    for x, y, group in zip(xs, ys, groups):
        p = 1 / (1 + math.exp(-max(-30.0, min(30.0, sum(b * v for b, v in zip(beta, x))))))
        for i in range(width):
            scores[group][i] += (y - p) * x[i]
    meat = [[sum(score[i] * score[j] for score in scores.values()) for j in range(width)]
            for i in range(width)]
    errors = []
    for i in range(width):
        left = [sum(inverse[i][a] * meat[a][b] for a in range(width)) for b in range(width)]
        errors.append(math.sqrt(max(0.0, sum(left[b] * inverse[b][i] for b in range(width)))))
    return beta, errors


def free(row: dict) -> bool:
    """Whether the rival of this row could declare: no friend, and no treaty in force."""
    return not row["friend"] and not row.get("treaty")


def fit(rows: list[dict]) -> dict:
    """The chairs' terms fitted on the rows of rivals that could declare: name -> (value, error)."""
    kept = [row for row in rows if free(row)]
    beta, errors = logistic([features(row) for row in kept], [int(row["war"]) for row in kept],
                            [row["game"] for row in kept])
    return {name: (b, e) for (name, _), b, e in zip(TERMS, beta, errors)}


def chair_terms(source: Path | None = None) -> dict:
    """The constants the simulated chairs roll with, read from the engine's source:
    the six terms, and `seen`, the soldiers of a chair that count as one of a live rival's."""
    text = (source or REPO / "src" / "rival_war_pace.rs").read_text()
    out = {}
    for name, constant in TERMS + (("seen", "RHAI_SOLDIERS_SEEN"),):
        match = re.search(rf"^(?:pub )?const {constant}: f64 = (-?\d+(?:\.\d+)?);", text, re.M)
        if match is None:
            raise SystemExit(f"src/rival_war_pace.rs no longer has `const {constant}: f64`: "
                             "this tool and the chairs have parted")
        out[name] = float(match[1])
    return out


def rate(rows: list[dict]) -> str:
    wars = sum(row["war"] for row in rows)
    return f"{wars:4d} / {len(rows):5d} = {100 * wars / len(rows):.2f}" if rows else "   0 /     0"


def report(root: Path) -> dict:
    played = games(root)
    rows, marks = [], []
    for game in played:
        game_rows, game_marks = rival_turns(game)
        rows += game_rows
        marks.append(game_marks)
    if not rows:
        raise SystemExit(f"no six-player Deity game against RHAI under {root}: "
                         "run `python3 tools/live_ledger.py pull` first")
    print(f"{len(played)} live six-player Deity games against RHAI: {len(rows)} rival-turns met "
          f"and at peace, {sum(row['war'] for row in rows)} wars opened on our seat\n")
    print("A war on our seat by turn T (games logged from their start that got there):")
    first = {}
    for turn in (30, 45, 60, 75, 100, 150):
        there = [m for m in marks if m["whole"]
                 and (m["last"] >= turn or (m["first_war"] or 10 ** 6) <= turn)]
        hit = sum(1 for m in there if (m["first_war"] or 10 ** 6) <= turn)
        first[turn] = 100 * hit / len(there)
        print(f"  T{turn:3d}: {hit:3d} of {len(there):3d} = {first[turn]:5.1f}%")
    print("\nRivals met by turn T, a game:")
    for turn in (30, 45, 60, 100):
        there = [m for m in marks if m["whole"] and m["last"] >= turn]
        if there:
            mean = sum(sum(1 for t in m["met"].values() if t <= turn) for m in there) / len(there)
            print(f"  T{turn:3d}: {mean:.2f}")
    there = [m for m in marks if m["whole"] and m["last"] >= 100]
    by_100 = sum(m["wars_100"] for m in there) / len(there) if there else None
    if there:
        print(f"\nWars opened on our seat by turn 100, a game: {by_100:.2f}")
    print("\nWars per 100 rival-turns, by raw turn (the bands of the simulated census):")
    bands = []
    for low, high in BANDS:
        part = [row for row in rows if low <= row["turn"] <= high]
        bands.append(100 * sum(row["war"] for row in part) / len(part) if part else None)
        print(f"  turns {low:3d}-{'end' if high > 999 else high:>3}: {rate(part)}")
    print("\nBy the nearest city of the rival's that we have seen, in tiles from one of ours:")
    for label, test in (("5 and under", lambda t: t is not None and t <= 5),
                        ("6 to 7", lambda t: t is not None and 6 <= t <= 7),
                        ("8 to 10", lambda t: t is not None and 8 <= t <= 10),
                        ("11 to 15", lambda t: t is not None and 11 <= t <= 15),
                        ("over 15", lambda t: t is not None and t > 15),
                        ("none seen", lambda t: t is None)):
        print(f"  {label:11s}: {rate([row for row in rows if test(row['tiles'])])}")
    print("\nBy its soldiers in our sight within four tiles of our cities:")
    for count in range(SOLDIER_CAP + 1):
        part = [row for row in rows if min(row["soldiers"], SOLDIER_CAP) == count]
        print(f"  {count}{'+' if count == SOLDIER_CAP else ' '}: {rate(part)}")
    print("\nBy what it is to us:")
    states = sorted({row["state"] for row in rows}, key=str)
    for state in states:
        print(f"  {str(state).replace('DIPLO_STATE_', '').lower():16s}: "
              f"{rate([row for row in rows if row['state'] == state])}")
    print("\nA rival that could not declare:")
    print(f"  a declared friend or ally : {rate([row for row in rows if row['friend']])}")
    print(f"  inside a peace treaty     : "
          f"{rate([row for row in rows if row['treaty'] and not row['friend']])}")
    able = [row for row in rows if free(row)]
    print(f"  the rest, which the fit reads: {rate(able)}")
    print("\nIts soldiers in our sight near our cities, a rival-turn in which it could declare "
          "(uncapped):")
    soldiers = []
    for low, high in ((1, 30), (31, 60), (61, 100), (101, 150)):
        part = [row for row in able if low <= row["turn"] <= high]
        soldiers.append(sum(row["soldiers"] for row in part) / len(part) if part else None)
        if part:
            print(f"  turns {low:3d}-{high:3d}: {soldiers[-1]:.2f}")
    chairs = chair_terms()
    print(f"  The chairs count {chairs['seen']:g} of theirs as one (`RHAI_SOLDIERS_SEEN`): they keep "
          "that many more in our sight.")
    makers = defaultdict(int)
    for m in marks:
        for _, who in m["near"].values():
            makers[who] += 1
    print("\nThe first pair of cities within 7 tiles, by whose city came later "
          "(a rival's counts from the turn we first see it):")
    print("  " + ", ".join(f"{who} {count}" for who, count in sorted(makers.items())))
    fitted = fit(rows)
    print("\nThe chairs' terms (`rhai_logit`), log-odds a turn in which the rival could declare:")
    print("  term        live fit   (error)   the chairs   apart by")
    worst = 0.0
    for name, _ in TERMS:
        value, error = fitted[name]
        apart = abs(value - chairs[name]) / error if error else 0.0
        worst = max(worst, apart)
        print(f"  {name:9s}   {value:+6.2f}    ({error:.2f})     {chairs[name]:+6.2f}     "
              f"{apart:.1f} errors")
    print("\n" + ("The chairs roll what the ledger shows." if worst <= 2.0 else
                  "A term is more than two errors from the ledger: refit `rhai_logit` and say so "
                  "in docs/CHEAT_SCALE.md."))
    return {"games": len(played), "rival_turns": len(rows),
            "wars": sum(row["war"] for row in rows), "first_war_pct": first,
            "wars_by_100": by_100,
            "wars_per_100_by_band": bands, "soldiers_near_by_band": soldiers,
            "fit": {name: {"value": value, "error": error} for name, (value, error) in fitted.items()},
            "chairs": chairs}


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
