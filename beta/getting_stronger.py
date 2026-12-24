"""Whether CIVVIS is getting stronger: the share of Lv 8 Deity games it would
win, week by week, were every week's games alike.

⭐ WHY (2026-12-24). The site had the win rates of the last days and self-play's
Elo, and nothing said whether the agent that plays Civilization VI improves. A
week's own win rate does not: levels, AI mods and the victory aimed for are
dealt anew each week, and of the 315 six-player games since December 14, 20 were
against Firaxis's own Deity AI. Like for like there were two answers. With every
victory allowed CIVVIS went from 2 wins in a hundred in early November to about
45, most of them Diplomatic. With the Diplomatic victory off it had not clearly
moved in five weeks.

Each set of victories allowed is fitted by itself. A game's odds of a win are
the week's times the level's times the AI mod's times those of the victory
aimed for, so a week is scored on every game it played, whatever it was dealt.
What the levels, mods and aims are worth is left to the games to say, from a
wide prior (`STEP` and the rest, the spreads `elo_page.KIN` rates players by),
and so is each week, on its own: no week is drawn towards the one before it.
The figure for a week is then the share it would win of one same list of games,
the set's own mix of aims against Firaxis's AI at `LEVEL`.

⭐ THE ECONOMY (2026-12-24). A win says little about how: CIVVIS won more
from November 18, when it learnt to play for the World Congress, and what its
empire amounts to at turn 100 had not clearly grown since November 9. So each
of `ECONOMY` is scored the same way (`averaged`), over all three sets together.
It moves with every change to the opening and is read off every game, won or
lost, where a week has a handful of wins.

It takes a gain to be worth the same odds at every level and against every mod.
On 480 made-up seasons of the games really played, a week's 95% range held the
truth 95 to 97 times in a hundred where that was so, whether CIVVIS stood still,
climbed or jumped, and 92 where each level also went its own way each week.
"""

from __future__ import annotations

import datetime
import math

#: The sets of victories allowed, in the page's order (`research_page.rate_table`).
SETS = ("on", "off", "religion_off")
LEVEL = 8
#: The week CIVVIS began to play at `LEVEL`: 425 games, after 3 in all before.
SINCE = "2026-11-02"
#: The fewest games a week is read by; one under it counts with the week before.
#: Of 20 games the range ran from 24 to 84%.
FEWEST = 30
Z = 1.96
#: How far things are thought to stand apart before a game is read, as natural
#: log odds (400 Elo is 2.3): a week from the middle one, a level from the next
#: and from its place on that ladder, a mod, a mod at one level, an aim.
WEEK, STEP, OFF_STEP, MOD, MOD_LEVEL, AIM = 3.5, 2.9, 0.6, 2.9, 0.6, 1.2
#: What our empire amounted to at turn 100, as `civs_page.progress` names it.
ECONOMY = ("cities100", "science_ours100", "production100")
#: How far apart a figure's weeks and kinds of game are thought to stand before
#: one is read, in the figure's own spread from game to game.
APART = 1.0


def monday(day: str) -> str:
    """The Monday of a day's week, both as the ledger writes them (`2026-12-24`)."""
    at = datetime.date.fromisoformat(day)
    return (at - datetime.timedelta(days=at.weekday())).isoformat()


def weeks_of(days: list[str]) -> dict[str, tuple[str, str]]:
    """The weeks each Monday's games are read in, the first and the last of
    them: its own, or for a week of under `FEWEST` games the one before it too,
    or the one after for the first."""
    counts: dict[str, int] = {}
    for week in map(monday, days):
        counts[week] = counts.get(week, 0) + 1
    kept: list[list] = []
    for week in sorted(counts):
        if kept and (counts[week] < FEWEST or sum(counts[w] for w in kept[-1]) < FEWEST):
            kept[-1].append(week)
        else:
            kept.append([week])
    return {week: (group[0], group[-1]) for group in kept for week in group}


def solve(square: list[list[float]], sides: list[list[float]]) -> list[list[float]]:
    """`square` divided into each of `sides`, by Cholesky's halves: it is
    symmetric and positive, a prior's and the games' curvature."""
    size = len(square)
    low = [[0.0] * size for _ in range(size)]
    for i in range(size):
        for j in range(i + 1):
            left = square[i][j] - sum(a * b for a, b in zip(low[i][:j], low[j][:j]))
            low[i][j] = math.sqrt(left) if i == j else left / low[j][j]
    out = []
    for side in sides:
        half: list[float] = []
        for i in range(size):
            half.append((side[i] - sum(a * b for a, b in zip(low[i], half))) / low[i][i])
        full = [0.0] * size
        for i in reversed(range(size)):
            full[i] = (half[i] - sum(low[k][i] * full[k] for k in range(i + 1, size))) / low[i][i]
        out.append(full)
    return out


def chance(odds: float) -> float:
    return 1 / (1 + math.exp(-max(-35.0, min(35.0, odds))))


def fitted(games: list[dict]) -> list[list] | None:
    """One set's weeks, oldest first, each `[from, to, percent, low, high,
    games, won]`: the Monday it begins and that of the last week read with it,
    the share it would win of the same list of games, its 95% range, and the
    games it is read from, at every level and against every mod, with the wins
    among them. `None` without two weeks to compare."""
    into = weeks_of([game["day"] for game in games])
    if len(set(into.values())) < 2:
        return None
    named: dict[tuple, int] = {}
    spreads: list[float] = []

    def at(name: tuple, wide: float) -> int:
        if name not in named:
            named[name] = len(spreads)
            spreads.append(wide)
        return named[name]

    def parts(week: tuple, level: int, mod: str, aim: str) -> tuple:
        """What a game's odds are the sum of: places and how much of each."""
        out = [(at(("all",), 2 * WEEK), 1.0), (at(("week", week), WEEK), 1.0), (at(("step",), STEP), float(LEVEL - level)),
               (at(("level", level), OFF_STEP), 1.0), (at(("aim", aim), AIM), 1.0)]
        if mod:
            out += [(at(("mod", mod), MOD), 1.0), (at(("mod", mod, level), MOD_LEVEL), 1.0)]
        return tuple(out)

    # Games alike in all of it are one row, its games and its wins.
    rows: dict[tuple, list[int]] = {}
    aims: dict[str, int] = {}
    for game in games:
        row = rows.setdefault(parts(into[monday(game["day"])], game["level"], game["mod"], game["aim"]), [0, 0])
        row[0] += 1
        row[1] += bool(game["won"])
        aims[game["aim"]] = aims.get(game["aim"], 0) + 1
    size = len(spreads)
    worth = [0.0] * size
    curve: list[list[float]] = []
    for _ in range(60):
        slope = [-w / s ** 2 for w, s in zip(worth, spreads)]
        curve = [[1 / spreads[i] ** 2 if i == j else 0.0 for j in range(size)] for i in range(size)]
        for terms, (n, won) in rows.items():
            p = chance(sum(worth[i] * much for i, much in terms))
            for i, much in terms:
                slope[i] += (won - n * p) * much
                for j, more in terms:
                    curve[i][j] += n * p * (1 - p) * much * more
        [move] = solve(curve, [slope])
        # A step is held short: from nought a level a hundred games won would
        # leap past its mark.
        furthest = max(map(abs, move))
        worth = [w + m * min(1.0, 2.0 / furthest) if furthest else w for w, m in zip(worth, move)]
        if furthest < 1e-9:
            break
    out = []
    for week in sorted(set(into.values())):
        share, lean = 0.0, [0.0] * size
        for aim, n in aims.items():
            terms = parts(week, LEVEL, "", aim)
            p = chance(sum(worth[i] * much for i, much in terms))
            share += p * n / len(games)
            for i, much in terms:
                lean[i] += p * (1 - p) * much * n / len(games)
        # The range is worked out in log odds, where it stays inside 0 and 100.
        [through] = solve(curve, [lean])
        give = Z * math.sqrt(sum(a * b for a, b in zip(lean, through))) / (share * (1 - share))
        middle = math.log(share / (1 - share))
        its = [game for game in games if into[monday(game["day"])] == week]
        out.append([*week, *(round(100 * chance(middle + side), 1) for side in (0.0, -give, give)),
                    len(its), sum(bool(game["won"]) for game in its)])
    return out


def averaged(games: list[dict], field: str) -> list[list] | None:
    """The weeks of one figure of `ECONOMY`, oldest first, each `[from, to,
    average, low, high, games]`: what that week's CIVVIS would average over one
    same list of games, all those that reached the turn as they were dealt but
    at `LEVEL` against Firaxis's AI, and its 95% range. The week, the level,
    the mod, the aim, the victories allowed and the civ we played each add to a
    game's figure or take from it. `None` without two weeks to compare."""
    games = [game for game in games if game.get(field) is not None]
    into = weeks_of([game["day"] for game in games])
    if len(set(into.values())) < 2:
        return None
    middle = sum(game[field] for game in games) / len(games)
    spread = math.sqrt(sum((game[field] - middle) ** 2 for game in games) / len(games)) or 1.0
    named: dict[tuple, int] = {}

    def parts(week: tuple, level: int, mod: str, *dealt: str) -> list[int]:
        """The places of what a game's figure is the sum of."""
        names = [("all",), ("week", week), ("level", level), *enumerate(dealt)] + ([("mod", mod), ("mod", mod, level)] if mod else [])
        return [named.setdefault(name, len(named)) for name in names]

    dealt = lambda game: (game["aim"], game["set"], game["civ"])  # noqa: E731
    read = [(parts(into[monday(game["day"])], game["level"], game["mod"], *dealt(game)), (game[field] - middle) / spread) for game in games]
    kinds: dict[tuple, int] = {}
    for game in games:
        kinds[dealt(game)] = kinds.get(dealt(game), 0) + 1
    weeks = sorted(set(into.values()))
    leans = []
    for week in weeks:
        lean: dict[int, float] = {}
        for kind, n in kinds.items():
            for i in parts(week, LEVEL, "", *kind):
                lean[i] = lean.get(i, 0.0) + n / len(games)
        leans.append(lean)
    size = len(named)
    noise, worth, curve = 1.0, [0.0] * size, []
    for _ in range(4):
        curve = [[1 / APART ** 2 if i == j else 0.0 for j in range(size)] for i in range(size)]
        side = [0.0] * size
        for places, figure in read:
            for i in places:
                side[i] += figure / noise
                for j in places:
                    curve[i][j] += 1 / noise
        [worth] = solve(curve, [side])
        # Never none: games all alike would divide by it.
        noise = max(0.01, sum((figure - sum(worth[i] for i in places)) ** 2 for places, figure in read) / max(1, len(read) - size))
    out = []
    for week, lean in zip(weeks, leans):
        side = [lean.get(i, 0.0) for i in range(size)]
        [through] = solve(curve, [side])
        figure = middle + spread * sum(a * b for a, b in zip(side, worth))
        give = Z * spread * math.sqrt(sum(a * b for a, b in zip(side, through)))
        out.append([*week, *(round(figure + much, 1) for much in (0.0, -give, give)), sum(into[monday(game["day"])] == week for game in games)])
    return out


def stronger(games: list[dict]) -> dict | None:
    """For the page: `level`, the `games` read, the weeks (`fitted`) of each
    set of victories allowed under `sets`, empty while none has two to compare,
    and `won`, CIVVIS's wins with every victory allowed and those of them that
    were Diplomatic; and under `economy` the weeks (`averaged`) of each of
    `ECONOMY` that has two. A game is its `day`, `set`, `level`, `mod` ("" for
    Firaxis's own AI), `aim`, the `civ` we played, whether CIVVIS `won`,
    whether a `diplomatic` victory ended it, and its figures of `ECONOMY`,
    `None` where it has none. `None` with no game."""
    games = [game for game in games if game["day"] >= SINCE]
    sets = {name: weeks for name in SETS if (weeks := fitted([game for game in games if game["set"] == name]))}
    won = [game for game in games if game["set"] == "on" and game["won"]]
    economy = {field: weeks for field in ECONOMY if (weeks := averaged(games, field))}
    return {"level": LEVEL, "games": len(games), "sets": sets, "won": [len(won), sum(bool(game["diplomatic"]) for game in won)],
            "economy": economy} if games else None
