"""What `fit.py` fits and how well it does, on games the fit never saw."""
from __future__ import annotations

import numpy as np

from fit import (FLOORS, FOLDS, KNOTS, PER_LOGIT, PHASES, PLACE_GAIN, RAMP, WIN_GAIN, Corpus,
                 ahead, change, closing, fit_pairs, fit_play, fit_shares, fit_unsure, hat, place, play_rows,
                 shares, sigmoid, spread, table_strength)

#: Rows of a game the pairs are fitted on: neighbours in time say the same thing.
PAIR_ROWS = 7


def before(corpus: Corpus, strength: dict[int, list[float]]) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Each seat's worth before the game, its chance of winning and of beating each other."""
    size = corpus.dealt.sum(1)
    of = np.array([strength[count] for count in size])
    worth = (corpus.elo * of[:, [0]] + corpus.bonus * of[:, [1]]) / PER_LOGIT
    chance = np.where(corpus.dealt, shares(worth, corpus.dealt)[1], 0)
    return worth, chance, np.where(corpus.dealt[:, None, :], sigmoid(
        (worth[:, :, None] - worth[:, None, :]) * of[:, [2], None]), np.nan)


def pairs(corpus: Corpus, wide: np.ndarray, final: np.ndarray, rows: np.ndarray):
    """The living pairs of the chosen rows, and who of each finished ahead."""
    alive, seats = corpus.board["alive"], corpus.most
    first, second, won, weight = [], [], [], []
    for one in range(seats):
        for other in range(one):
            chosen = rows & alive[:, one] & alive[:, other]
            first.append(wide[chosen, one])
            second.append(wide[chosen, other])
            won.append(final[corpus.game[chosen], one, other])
            weight.append(corpus.weight[chosen] / np.maximum(corpus.dealt.sum(1)[corpus.game[chosen]] - 1, 1))
    return tuple(np.concatenate(part) for part in (first, second, won, weight))


def place_scale(corpus: Corpus, worth: np.ndarray, final: np.ndarray, chosen: np.ndarray) -> float:
    """How much of the strength shows in who finishes ahead of whom."""
    gap, won = [], []
    for one in range(corpus.most):
        for other in range(one):
            both = chosen & corpus.dealt[:, one] & corpus.dealt[:, other]
            gap.append((worth[:, one] - worth[:, other])[both])
            won.append(final[both, one, other])
    gap, won = np.concatenate(gap)[:, None], np.concatenate(won)
    return round(float(fit_pairs(gap, np.zeros_like(gap), won, np.ones(len(won)), 1e-6)[0]), 3)


def fit_all(corpus: Corpus, train: np.ndarray, unrated: set[str]) -> dict:
    """Everything the model holds, from the games in `train`."""
    sizes = sorted(set(corpus.dealt.sum(1).tolist()))
    size = corpus.dealt.sum(1)
    pooled, bonus = table_strength(corpus, train)
    strength = {}
    for count in sizes:
        mine = train & (size == count)
        value = table_strength(corpus, mine, bonus)[0] if mine.sum() >= 150 else pooled
        strength[count] = [value, bonus, 1.0]
    rows = train[corpus.game]
    worth, _, _ = before(corpus, strength)
    wide = spread(worth[corpus.game], corpus.board)
    win = fit_shares(wide[rows], corpus.board["alive"][rows], corpus.winner[corpus.game][rows],
                     corpus.weight[rows])
    end = closing(corpus, win)
    final = ahead(end)
    for count in sizes:
        mine = train & (size == count)
        strength[count][2] = place_scale(corpus, worth, final, mine if mine.sum() >= 150 else train)
    thin = rows & (np.arange(len(rows)) % max(1, round(len(rows) / len(train) / PAIR_ROWS)) == 0)
    order = fit_pairs(*pairs(corpus, wide, final, thin))
    known = np.array([[seat not in unrated for seat in game["seats"]] + [False] * (corpus.most - game["players"])
                      for game in corpus.games])
    target = np.where(known, corpus.elo + corpus.bonus, np.nan)[corpus.game]
    seen = play_rows(corpus.board, target, rows, corpus.weight)
    play = fit_play(*seen[:3])
    return {"strength": strength, "win": win, "order": order, "play": play,
            "unsure": fit_unsure(*seen, play)}


def forecast(corpus: Corpus, model: dict) -> dict:
    """The model's reading of every row, and of every game's end."""
    worth, chance0, versus0 = before(corpus, model["strength"])
    stands0 = place(versus0)
    wide, alive = spread(worth[corpus.game], corpus.board), corpus.board["alive"]
    fitted = np.where(alive, shares(wide @ model["win"], alive)[1], 0)
    ramp = np.clip((corpus.board["turn"] - 1) / RAMP, 0, 1)[:, None]
    chance = (1 - ramp) * chance0[corpus.game] + ramp * fitted
    value = np.where(alive, wide @ model["order"], -1e6)
    value = np.where(corpus.dealt[corpus.game], value, np.nan)
    versus = sigmoid(value[:, :, None] - value[:, None, :])
    versus = (1 - ramp[..., None]) * versus0[corpus.game] + ramp[..., None] * versus
    stands = place(versus)
    end = closing(corpus, model["win"])
    won = np.zeros(end.shape)
    won[np.arange(len(end)), corpus.winner] = 1
    delta, win, loss = change(chance, stands, chance0[corpus.game], stands0[corpus.game])
    final = change(won, place(ahead(end)), chance0, stands0)[0]
    # `play` is a level and a slope for each input at each knot.
    inputs = np.concatenate([np.ones((*alive.shape, 1)), corpus.board["inputs"]], -1)
    table = hat(corpus.board["turn"]) @ model["play"].reshape(len(KNOTS), -1)
    plays = 1000 + np.einsum("ijk,ik->ij", inputs, table)
    return {"chance0": chance0, "stands0": stands0, "fitted": fitted, "chance": chance, "stands": stands,
            "delta": delta, "win": win, "loss": loss, "final": final, "plays": plays,
            "pairs": versus, "ahead": ahead(end)}


def held_out(corpus: Corpus, unrated: set[str]) -> dict:
    whole: dict[str, np.ndarray] = {}
    for fold in range(FOLDS):
        told = forecast(corpus, fit_all(corpus, corpus.fold != fold, unrated))
        for name, values in told.items():
            mine = corpus.fold == fold
            mine = mine if len(values) == len(mine) else mine[corpus.game]
            whole.setdefault(name, np.full(values.shape, np.nan))[mine] = values[mine]
    return whole


def r2(told: np.ndarray, true: np.ndarray) -> float:
    return 1 - ((told - true) ** 2).mean() / max(true.var(), 1e-9)


def table_of(corpus: Corpus, told: dict, chosen: np.ndarray, unrated: set[str]) -> dict:
    """The figures of the games in `chosen`."""
    games, rows = np.flatnonzero(chosen), chosen[corpus.game]
    each = np.arange(len(corpus.game))
    winner = corpus.winner[corpus.game]
    turn, alive = corpus.board["turn"], corpus.board["alive"]
    out: dict = {"games": len(games), "forecast": [], "pairs": [], "follows": [], "plays": []}
    log = lambda chance: -np.log(np.clip(chance, 1e-4, 1))
    known = np.array([[seat not in unrated for seat in game["seats"]] + [False] * (corpus.most - game["players"])
                      for game in corpus.games])[corpus.game]
    for low, high in PHASES:
        mine = rows & (turn >= low) & (turn < high)
        if mine.sum() < 30:
            continue
        fitted, now = told["fitted"][each, winner][mine], corpus.now[each, winner][mine]
        first = lambda table: (np.where(alive, table, -1).argmax(1) == winner)[mine].mean()
        out["forecast"].append([low, high, log(now).mean(), log(fitted).mean(), first(corpus.now),
                                first(told["fitted"])])
        finals = told["ahead"][corpus.game][mine]
        good = ~np.isnan(finals) & ~np.eye(corpus.most, dtype=bool)
        chance = np.clip(told["pairs"][mine][good], 1e-4, 1 - 1e-4)
        out["pairs"].append([low, high, -(finals[good] * np.log(chance)
                                          + (1 - finals[good]) * np.log(1 - chance)).mean()])
        seen = alive[mine]
        x, y = told["delta"][mine][seen], told["final"][corpus.game][mine][seen]
        slope = np.cov(x, y)[0, 1] / max(x.var(), 1e-9)
        out["follows"].append([low, high, slope, r2(x, y), (y - x).std(), np.abs(x).mean()])
        seen = alive[mine] & known[mine]
        elo = (corpus.elo + corpus.bonus)[corpus.game][mine][seen]
        out["plays"].append([low, high, r2(told["plays"][mine][seen], elo),
                             (told["plays"][mine][seen] - elo).std(), (told["plays"][mine][seen] - elo).mean()])
    dealt = corpus.dealt[games]
    won = np.zeros(dealt.shape, bool)
    won[np.arange(len(games)), corpus.winner[games]] = True
    final, elo = told["final"][games], corpus.elo[games]
    reading = np.where(dealt, elo + final, np.nan)
    out["end"] = {
        "winner above own": (final[won] > 0).mean(), "loser at or below own": (final[dealt & ~won] <= 0).mean(),
        "winner gains": final[won].mean(), "loser loses": final[dealt & ~won].mean(),
        "winner reads highest": (np.nanargmax(reading, 1) == corpus.winner[games]).mean(),
        "spread": final[dealt].std(), "range": np.percentile(final[dealt], [0, 1, 50, 99, 100]).tolist(),
        "mean": final[dealt].mean()}
    steps = []
    order = np.lexsort((turn, corpus.game))
    order = order[rows[order]]
    same = corpus.game[order][1:] == corpus.game[order][:-1]
    both = alive[order][1:] & alive[order][:-1] & same[:, None]
    gap = (turn[order][1:] - turn[order][:-1])[:, None]
    steps = np.abs(np.diff(told["delta"][order], axis=0))[both]
    out["steps"] = {"turns": float(np.median(gap[same])), "median": np.median(steps),
                    "p90": np.percentile(steps, 90), "p99": np.percentile(steps, 99), "most": steps.max()}
    return out


def show(name: str, figures: dict) -> None:
    print(f"\n== {name}: {figures['games']} games")
    print("  turns     NOW  fitted | first: NOW fitted | pairs | follows: slope   R2   sd  |mean| | plays: R2   sd  bias")
    for one, two, three, four in zip(figures["forecast"], figures["pairs"], figures["follows"], figures["plays"]):
        print(f"  {one[0]:3}-{one[1]:3} {one[2]:6.3f} {one[3]:6.3f} |       {one[4]:4.2f}  {one[5]:4.2f} | {two[2]:.3f} |"
              f"         {three[2]:5.2f} {three[3]:5.2f} {three[4]:4.0f}  {three[5]:4.0f}  |     {four[2]:5.2f} {four[3]:4.0f} {four[4]:5.0f}")
    end, steps = figures["end"], figures["steps"]
    print("  end: " + ", ".join(f"{key} {value:.2f}" if key.startswith(("winner a", "loser at", "winner r")) else
                                f"{key} {[round(x) for x in value] if isinstance(value, list) else round(float(value), 1)}"
                                for key, value in end.items()))
    print(f"  a step of {steps['turns']:.0f} turns: median {steps['median']:.1f}, p90 {steps['p90']:.0f}, "
          f"p99 {steps['p99']:.0f}, most {steps['most']:.0f}")


def measure(games: list[dict], published: dict, unrated: tuple[str, ...] = ("house",)) -> tuple[dict, dict]:
    ratings = {name: row["elo"] for name, row in published["ratings"].items()}
    house = [name for name in unrated if name not in ratings]
    ratings |= {name: 1000.0 for name in house}
    corpus = Corpus(games, ratings)
    for name in house:
        rate(corpus, name)
    told = held_out(corpus, set(unrated))
    sets = np.array([game["set"] for game in games])
    record = {}
    for name in [*sorted(set(sets)), "all"]:
        chosen = sets == name if name != "all" else np.ones(len(sets), bool)
        record[name] = table_of(corpus, told, chosen, set(unrated))
        show(name, record[name])
    whole = fit_all(corpus, np.ones(len(games), bool), set(unrated))
    short = lambda values, digits=4: [round(float(value), digits) for value in values]
    model = {
        "games": len(games), "floors": FLOORS, "win_gain": WIN_GAIN, "place_gain": PLACE_GAIN, "ramp": RAMP,
        "strength": {str(count): values for count, values in whole["strength"].items()},
        "win": short(whole["win"]), "order": short(whole["order"]), "knots": KNOTS,
        "play": [short(row, 2) for row in whole["play"].reshape(len(KNOTS), -1)],
        "unsure": short(whole["unsure"], 1),
        "unrated": {name: round(float(corpus.elo[np.array([[s == name for s in g["seats"]] + [False] * (
            corpus.most - g["players"]) for g in games])][0]), 1) for name in house
            if any(name in g["seats"] for g in games)}}
    names = ["elo", *FLOORS, "clock", "far"]
    print("\n" + " ".join(f"{word:>10}" for word in ["", *names]))
    for label, values in (("win", whole["win"]), ("order", whole["order"])):
        for half, part in zip(("open", "end"), values.reshape(2, -1)):
            print(f"{label + ' ' + half:>10} " + " ".join(f"{value:10.2f}" for value in part))
    print("strength", model["strength"], "unrated", model["unrated"])
    return model, record


def rate(corpus: Corpus, name: str) -> None:
    """Give a name nothing has rated the rating under which its results were likeliest."""
    at = np.array([[seat == name for seat in game["seats"]] + [False] * (corpus.most - game["players"])
                   for game in corpus.games])
    chosen = at.any(1)
    if not chosen.any():
        return
    known = ~chosen
    slope = table_strength(corpus, known)[0] if known.sum() > 150 else 2.0
    best = None
    for elo in range(0, 2600, 10):
        worth = np.where(at, elo, corpus.elo)[chosen] * slope / PER_LOGIT
        loss = -shares(worth, corpus.dealt[chosen])[0][np.arange(chosen.sum()), corpus.winner[chosen]].sum()
        if best is None or loss < best[0]:
            best = (loss, elo)
    corpus.elo[at] = best[1]


def check(games: list[dict], model: dict) -> int:
    """Whether `game_elo.rs` reads these games as this file does, by the shipped model."""
    corpus = Corpus(games, {seat: elo for game in games for seat, elo in zip(game["seats"], game["ratings"])})
    held = {"strength": {int(count): values for count, values in model["strength"].items()},
            "win": np.array(model["win"]), "order": np.array(model["order"]), "play": np.array(model["play"])}
    told = forecast(corpus, held)
    worst, compared, at = 0.0, 0, 0
    for index, game in enumerate(games):
        for sample in [*game["samples"], game["last"]]:
            ending = sample is game["last"]
            if not ending and not 1 < sample["turn"] < game["end_turn"]:
                continue
            delta = told["final"][index] if ending else told["delta"][at]
            at += not ending
            for place_, seat in enumerate(sample["seats"]):
                if seat.get("game_elo") is not None:
                    gap = abs(seat["game_elo"] - corpus.elo[index, place_] - delta[place_])
                    compared += 1
                    if gap > worst:
                        worst = gap
                        print(f"seed {game['seed']} turn {sample['turn']} seat {place_}: {gap:.3f} apart")
    print(f"{compared} readings compared, {worst:.3f} Elo apart at most")
    return int(compared == 0 or worst > 0.1)
