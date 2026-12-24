"""How the AI mods play, against Civilization VI's own AI.

The rival seats of a game can play a modder's AI in place of Firaxis's
(`tools/civ6_control/rival_mods.py`), and the ELO Leaderboard rates the four
best. This says what each, and our own CIVVIS AI fix, does differently: six measures of the game CIVVIS
then has, each the mod's games less those against Firaxis's own AI.

⭐ WHY (2026-12-24). The games against mods were rated and drawn nowhere else,
and a rating does not say why a mod is hard. Beside Firaxis's own AI in like
games, a rival playing RHAI v5.222 Beta had three more cities by turn 50 and
two and a half times the army by turn 100, and CIVVIS was eliminated in 46% of
games, not 9%.
"""

from __future__ import annotations

import math
import statistics

import getting_stronger

#: The measures, in the page's order: the shares of games, in percent, that
#: CIVVIS won, was eliminated from and was invaded in by turn 100; the most
#: cities a rival held at turn 50; and at turn 100 the strongest rival's
#: military strength and the most technologies a rival had. Rivals are those
#: CIVVIS had met.
MEASURES = ("won", "eliminated", "invaded", "cities", "army", "techs")

#: CIVVIS AI fix, our own mod on the Steam Workshop, stands beside the rated
#: ones, and its published builds and the trial builds of a checkout as one
#: (`rival_mods.OWN_NAME`, `TRIAL_NAME`).
OWN, OWN_NAME = "civvis-ai-fix", "CIVVIS AI fix"
OWN_BUILDS = (OWN, "civvis-ai-fix-trial")

#: Its games against Civilization VI's own AI on the same map, oldest
#: first. Each row counts games at one difficulty and the ones an opponent
#: playing the mod won. A win by the human slot on autoplay counts for
#: neither side. No ledger holds these games
#: (`tools/civ6_ai_fix_bench.py` plays them). The comparisons are recorded
#: in `docs/CIV6_WORKSHOP.md`. Add a build here when its series is written there.
SIDE_BY_SIDE = {"to": "2026-12-24", "builds": [
    {"build": "Version 4", "difficulty": "Deity", "games": 20, "won": 10},
    {"build": "Development build", "difficulty": "Deity", "games": 20, "won": 16},
    {"build": "Version 6", "difficulty": "Deity", "games": 6, "won": 6},
    {"build": "Version 7", "difficulty": "Deity", "games": 6, "won": 6},
    {"build": "Version 8", "difficulty": "Deity", "games": 6, "won": 3},
    {"build": "Version 8", "difficulty": "Prince", "games": 6, "won": 3},
]}

#: The fewest games on either side of a measure for a gap to be told, and
#: against a mod for its worth in levels.
FEWEST, FEWEST_LEVELS = 10, 30
#: How far a thing is expected to move the log odds of a win, before a game is
#: read: next to unbounded for a level and a mod, which are what is asked.
FREE, SET, AIM = 10.0, 3.0, 1.5


def gap(games: list[dict], mod: str, measure: str) -> list | None:
    """A mod's games less the plain ones on a measure: the gap and its 95%
    margin, the games on either side, and the two means the gap is between.
    Set against one another only within a `kind` (the level, the victories
    allowed and the one aimed for), the kinds weighed by what they can tell.
    `None` under `FEWEST` games on a side."""
    kinds: dict[tuple, tuple[list[float], list[float]]] = {}
    for game in games:
        if game["mod"] in ("", mod) and game[measure] is not None:
            kinds.setdefault(game["kind"], ([], []))[game["mod"] == mod].append(float(game[measure]))
    pairs = [(plain, modded) for plain, modded in kinds.values() if plain and modded]
    counts = [sum(len(pair[side]) for pair in pairs) for side in (0, 1)]
    if min(counts, default=0) < FEWEST:
        return None
    weights = [len(plain) * len(modded) / (len(plain) + len(modded)) for plain, modded in pairs]
    total_w = sum(weights)
    means = [sum(weight * statistics.fmean(pair[side]) for weight, pair in zip(weights, pairs)) / total_w for side in (0, 1)]
    free = sum(counts) - 2 * len(pairs)
    if free < FEWEST:
        return None
    # Side-specific pooled within-stratum variance (fallback for singleton strata)
    # and heteroscedastic Welch-style stratified variance so a small high-variance
    # modded sample is never artificially tightened by a huge low-variance plain sample.
    side_var = []
    for s in (0, 1):
        ss = sum(sum((v - statistics.fmean(pair[s])) ** 2 for v in pair[s]) for pair in pairs if len(pair[s]) > 1)
        df = sum(len(pair[s]) - 1 for pair in pairs if len(pair[s]) > 1)
        side_var.append(ss / df if df > 0 else 0.0)
    var_sum = 0.0
    for weight, (plain, modded) in zip(weights, pairs):
        v0 = (sum((v - statistics.fmean(plain)) ** 2 for v in plain) / (len(plain) - 1)) if len(plain) > 1 else side_var[0]
        v1 = (sum((v - statistics.fmean(modded)) ** 2 for v in modded) / (len(modded) - 1)) if len(modded) > 1 else side_var[1]
        var_sum += weight * weight * (v0 / len(plain) + v1 / len(modded))
    margin = 1.96 * math.sqrt(var_sum) / total_w
    return [round(figure, 2) for figure in (means[1] - means[0], margin)] + [counts[1], counts[0]] + [round(means[1], 2), round(means[0], 2)]


def levels(games: list[dict]) -> dict[str, list[float]]:
    """How many difficulty levels each mod is worth: `[levels, margin]`, above
    nought where it is harder to beat than Firaxis's own AI at the same level,
    with its 95% margin. A mod of under `FEWEST_LEVELS` games is left out.

    ⭐ WHY (2026-12-24). "Harder by 30 points" does not say how hard. The log
    odds that CIVVIS wins are the sum of a level, a mod, the victories allowed
    and the one aimed for; a level costs the same against each mod (letting it
    differ explained nothing more over 777 games), so a mod's worth over a
    level's is a number of levels."""
    counts: dict[str, int] = {}
    for game in games:
        counts[game["mod"]] = counts.get(game["mod"], 0) + 1
    games = [game for game in games if counts[game["mod"]] >= FEWEST_LEVELS]
    mods = sorted({game["mod"] for game in games} - {""})
    if not mods or "" not in counts or len({game["kind"][0] for game in games}) < 2:
        return {}
    spreads = {("all",): FREE, ("level",): FREE, **{("mod", mod): FREE for mod in mods}}
    rows: dict[tuple, list[int]] = {}
    for game in games:
        level, allowed, aim = game["kind"]
        spreads.update({("set", allowed): SET, ("aim", aim): AIM})
        row = rows.setdefault((level, allowed, aim, game["mod"]), [0, 0])
        row[0] += 1
        row[1] += bool(game["won"])
    at = {name: place for place, name in enumerate(spreads)}
    tight = [1 / spread ** 2 for spread in spreads.values()]
    parts = [([(at[("all",)], 1.0), (at[("level",)], float(level - 6)), (at[("set", allowed)], 1.0), (at[("aim", aim)], 1.0),
               *([(at[("mod", mod)], 1.0)] if mod else [])], n, won) for (level, allowed, aim, mod), (n, won) in rows.items()]
    worth = [0.0] * len(tight)
    curve: list[list[float]] = []
    for _ in range(60):
        slope = [-w * t for w, t in zip(worth, tight)]
        curve = [[t if i == j else 0.0 for j in range(len(tight))] for i, t in enumerate(tight)]
        for terms, n, won in parts:
            p = getting_stronger.chance(sum(worth[i] * much for i, much in terms))
            for i, much in terms:
                slope[i] += (won - n * p) * much
                for j, more in terms:
                    curve[i][j] += n * p * (1 - p) * much * more
        [move] = getting_stronger.solve(curve, [slope])
        # A step is held short: a level every game of which was won would
        # leap past its mark.
        furthest = max(map(abs, move))
        worth = [w + m * min(1.0, 2.0 / furthest) if furthest else w for w, m in zip(worth, move)]
        if furthest < 1e-9:
            break
    step = worth[at[("level",)]]
    if step >= 0:
        return {}
    out = {}
    for mod in mods:
        above = worth[at[("mod", mod)]] / step
        lean = [0.0] * len(tight)
        lean[at[("mod", mod)]], lean[at[("level",)]] = 1 / step, -above / step
        [through] = getting_stronger.solve(curve, [lean])
        out[mod] = [round(above, 2), round(getting_stronger.Z * math.sqrt(sum(a * b for a, b in zip(lean, through))), 2)]
    return out


def compare(games: list[dict], names: dict[str, str]) -> dict | None:
    """For the page: the day the first game against a mod of `names` began,
    from which on Firaxis's own AI is counted too, and each mod with its games,
    its worth in `levels` and its `gap` on every one of `MEASURES`, hardest
    first and those of too few games last. `games` hold the `mod` ("" for Firaxis's own AI), the
    `day`, the `kind` and the measures, `None` where a game does not say."""
    held = {mod: sum(game["mod"] == mod for game in games) for mod in names}
    told = [mod for mod, count in held.items() if count]
    if not told:
        return None
    since = min(game["day"] for game in games if game["mod"] in told)
    games = [game for game in games if game["day"] >= since]
    worth = levels([game for game in games if game["mod"] in ("", *told)])
    mods = [{"name": names[mod], "games": held[mod], "levels": worth.get(mod), "gaps": [gap(games, mod, measure) for measure in MEASURES]} for mod in told]
    return {"since": since, "to": max(game["day"] for game in games if game["mod"] in told), "measures": list(MEASURES),
            "plain": sum(not game["mod"] for game in games), "mods": sorted(mods, key=lambda mod: mod["gaps"][0][0] if mod["gaps"][0] else math.inf)}
