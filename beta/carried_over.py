"""How much of what self-play shows is there in Civilization VI too.

Self-play and the games against the Firaxis AI both say which choices win:
an early second city, an early third, a religion, one civ or another. The
self-play figures come off a thousand times the seats, so they are the ones
that look settled. Whether they hold in the game itself is a question the
games there can answer, a choice at a time:

    log odds(a game is won) = its cohort's own level + share × edge

where `edge` is the choice's log odds in self-play, and a cohort is the
games of one week with the same victories on and the same one aimed for
(`research_page.cohort`). A
share of 0 says the choice's edge in self-play tells nothing of the game; 1
says all of it is there.

⭐ WHY (2026-12-23). Civ Analytics stands self-play's ranking of the civs
beside the one against Lv 8 Deity AI, with nothing to say how far the first
can be believed. Over 1,072 Deity games the share was 0.3 ± 0.4: the ranking
was not shown to hold at all, where an early second city's was 0.9 ± 0.6.
"""

from __future__ import annotations

import datetime
import math

#: The fewest self-play seats a span of founding turns is read off: turns are
#: joined until they hold as many.
SPAN_SEATS = 10_000
#: The widest margin a share is told with: past it the games are too few.
WIDEST = 1.5


#: Maximum `min(W, N - W) * N` for exact conditional logistic regression DP
#: per cohort; larger cohorts have negligible O(1/N) Neyman-Scott bias and
#: fall back to profile likelihood.
EXACT_CLR_BUDGET = 8_000


def _clr_cohort(rows: list, beta: float) -> tuple[float, float]:
    """Exact conditional logistic regression score and observed Fisher
    information for one cohort conditioned on its total wins `W`.

    Uses a log-domain moment DP tracking `(logZ, E[T|k], Var[T|k])` so it is
    immune to overflow and catastrophic cancellation and eliminates the
    Neyman-Scott incidental-parameter bias on small cohorts."""
    total_games = sum(games for _, games, _ in rows)
    total_wins = sum(wins for _, _, wins in rows)
    mean_edge = sum(games * edge for edge, games, _ in rows) / total_games
    obs_s = sum(wins * (edge - mean_edge) for edge, _, wins in rows)
    if total_wins <= total_games - total_wins:
        target_w = total_wins
        items = [(edge - mean_edge, games) for edge, games, _ in rows]
    else:
        # Conditioning on losses (N - W) with negated centered covariates gives
        # the identical conditional distribution of sum(y_i * (x_i - mean_x)).
        target_w = total_games - total_wins
        items = [(mean_edge - edge, games) for edge, games, _ in rows]
    logz = [-math.inf] * (target_w + 1)
    mu = [0.0] * (target_w + 1)
    var = [0.0] * (target_w + 1)
    logz[0] = 0.0
    seen = 0
    for xc, games in items:
        u = beta * xc
        for _ in range(games):
            hi = min(seen + 1, target_w)
            for k in range(hi, 0, -1):
                a = logz[k]
                b = logz[k - 1] + u
                if a == -math.inf:
                    logz[k] = b
                    mu[k] = mu[k - 1] + xc
                    var[k] = var[k - 1]
                else:
                    m = a if a > b else b
                    new_lz = m + math.log(math.exp(a - m) + math.exp(b - m))
                    q = math.exp(b - new_lz)
                    p = 1.0 - q
                    m0 = mu[k]
                    m1 = mu[k - 1] + xc
                    d = m1 - m0
                    logz[k] = new_lz
                    mu[k] = p * m0 + q * m1
                    var[k] = p * var[k] + q * var[k - 1] + p * q * d * d
            seen += 1
    return obs_s - mu[target_w], var[target_w]


def share(tallies: dict) -> tuple[float, float] | None:
    """The share and its 95% margin, or `None` when the games cannot say.

    `tallies` is each cohort's `[edge, games, wins]`. Small and medium cohorts
    are fitted by exact conditional logistic regression conditioned on each
    cohort's total wins (eliminating Neyman-Scott nuisance-parameter bias);
    very large cohorts fall back to profile likelihood where O(1/N) bias is
    negligible. Cohorts with no wins, or no losses, say nothing and are left
    out."""
    cohorts = []
    for rows in tallies.values():
        if len(rows) <= 1:
            continue
        total_games = sum(games for _, games, _ in rows)
        total_wins = sum(wins for _, _, wins in rows)
        if 0 < total_wins < total_games:
            use_exact = min(total_wins, total_games - total_wins) * total_games <= EXACT_CLR_BUDGET
            cohorts.append((rows, use_exact))
    if not cohorts:
        return None
    found = 0.0
    for _ in range(50):
        slope = weight = 0.0
        for rows, use_exact in cohorts:
            if use_exact:
                c_slope, c_weight = _clr_cohort(rows, found)
                slope += c_slope
                weight += c_weight
            else:
                level = _level(rows, found)
                middle = spread = total = 0.0
                for edge, games, wins in rows:
                    z = level + found * edge
                    rate = 1.0 / (1.0 + math.exp(-z)) if z >= 0.0 else (ez := math.exp(z)) / (1.0 + ez)
                    held = games * rate * (1.0 - rate)
                    slope += edge * (wins - games * rate)
                    total, middle, spread = total + held, middle + held * edge, spread + held * edge * edge
                if total > 1e-15:
                    weight += spread - middle * middle / total
        if weight <= 1e-9 or abs(found) > 20.0:
            return None
        step = slope / weight
        found += max(-1.0, min(1.0, step))
        if abs(step) < 1e-7:
            return found, 1.96 / math.sqrt(weight)
    return None


def _level(rows: list, found: float) -> float:
    """The log odds at which a cohort's games would win as often as they did,
    each choice's edge counted at `found`. Safeguarded Newton-Raphson."""
    won, low, high = sum(wins for _, _, wins in rows), -40.0, 40.0
    total_games = sum(games for _, games, _ in rows)
    avg_edge = sum(games * edge for edge, games, _ in rows) / total_games
    x = max(low, min(high, math.log(won / (total_games - won)) - found * avg_edge))
    for _ in range(60):
        pred = deriv = 0.0
        for edge, games, _ in rows:
            z = x + found * edge
            rate = 1.0 / (1.0 + math.exp(-z)) if z >= 0.0 else (ez := math.exp(z)) / (1.0 + ez)
            pred += games * rate
            deriv += games * rate * (1.0 - rate)
        diff = pred - won
        if abs(diff) < 1e-11:
            return x
        if diff < 0.0:
            low = x
        else:
            high = x
        cand = x - diff / deriv if deriv > 1e-15 else (low + high) * 0.5
        if low < cand < high:
            x = cand
        else:
            x = (low + high) * 0.5
        if high - low < 1e-11:
            return x
    return (low + high) * 0.5


def log_odds(wins: int, seats: int) -> float | None:
    return math.log(wins / (seats - wins)) if 0 < wins < seats else None


def edges_by_turn(tally: dict) -> dict[int, float]:
    """Each founding turn's log odds in self-play, off `{turn: [seats,
    wins]}`; `0` is never, which no turn is."""
    out, turns, seats, wins = {}, [], 0, 0
    for turn in sorted(int(key) for key in tally if int(key) > 0):
        n, won = tally[str(turn)]
        turns, seats, wins = [*turns, turn], seats + n, wins + won
        if seats >= SPAN_SEATS:
            edge = log_odds(wins, seats)
            if edge is not None:
                out.update(dict.fromkeys(turns, edge))
            turns, seats, wins = [], 0, 0
    if turns and out:  # the last few turns, with the span before them
        out.update(dict.fromkeys(turns, out[max(out)]))
    return out


def lessons(games: dict, batches: list[dict], civs: dict[str, dict], seats: list) -> list[dict]:
    """Each choice both records hold, with its games, and its share and margin
    when they are enough to say.

    `games` is `civs_page.game_rows`' record and `batches` its self-play
    tallies; `civs` is each civ's games against Lv 8 Deity AI by cohort
    (`home_rankings.civs`) and `seats` self-play's `[civ, seats, wins]`.

    Self-play's edges are read over every set of victories together. Its
    games of each set give an early third city another edge (1.4 in log odds
    by turn 40 with Diplomatic off, 0.6 with every victory allowed), but on
    2026-12-23 a real game read against its own set's edges, off 500 games
    of each, was foretold no better: over no edge at all, the log likelihood
    rose 6.2 for a third city where the edges together raise it 9.1, 2.4
    against 3.0 for a second and 0.5 against 1.2 for a religion. The hours
    keep the sets apart from that day
    (`seats_allowed`, `tools/self_play_hour.py`), to try again on more."""
    at = {field: i for i, field in enumerate(games["fields"])}
    first = datetime.date.fromisoformat(games["first"])
    rows = []
    for row in games["rows"]:
        if row[at["level"]] == games["level"]:
            day = first + datetime.timedelta(days=row[at["day"]])
            rows.append((row, (row[at["victories_on"]], day - datetime.timedelta(days=day.weekday()), row[at["victory"]] if "victory" in at else None)))
    pooled: dict[str, dict] = {"city2": {}, "city3": {}, "religion": {}}
    for batch in batches:
        for field, tally in pooled.items():
            for key, (n, won) in (batch.get(field) or {}).items():
                held = tally.setdefault(key, [0, 0])
                held[0] += n
                held[1] += won
    religion = {key: log_odds(won, n) for key, (n, won) in pooled["religion"].items()}
    second, third = edges_by_turn(pooled["city2"]), edges_by_turn(pooled["city3"])
    read = [
        ("city2", lambda row: second.get(row[at["city2"]])),
        ("city3", lambda row: third.get(row[at["city3"]])),
        ("religion", lambda row: religion.get(str(int(row[at["religion"]] > 0))) if row[at["religion"]] >= 0 else None),
    ]
    out = []
    for name, edge_of in read:
        tallies: dict = {}
        for row, among in rows:
            edge = edge_of(row)
            if edge is not None:
                held = tallies.setdefault(among, {}).setdefault(edge, [0, 0])
                held[0] += 1
                held[1] += row[at["won"]]
        out.append((name, {among: [(edge, n, won) for edge, (n, won) in held.items()] for among, held in tallies.items()}))
    edges = {civ: log_odds(won, n) for civ, n, won in seats}
    tallies = {}
    for civ, own in civs.items():
        if edges.get(civ) is not None:
            for among, (n, won) in own.items():
                tallies.setdefault(among, []).append((edges[civ], n, won))
    out.append(("civ", tallies))
    told = []
    for name, tallies in out:
        held = sum(n for rows in tallies.values() for _, n, _ in rows)
        if held:
            found = share(tallies)
            told.append({"name": name, "games": held, **({"share": round(found[0], 3), "margin": round(found[1], 3)}
                                                         if found and found[1] <= WIDEST else {})})
    return told
