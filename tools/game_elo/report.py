"""What `fit.py` fits and how well it does, on games the fit never saw."""
from __future__ import annotations

import numpy as np

from fit import (FLOORS, FOLDS, INPUTS, KNOTS, LATE, LATE_FROM, NEWCOMER, PER_LOGIT, PHASES, PLACE_GAIN, PULL,
                 RAMP, SIZES, WIN_GAIN, Corpus, Kind, ahead, change, closing, fit_pairs, fit_play, fit_shares,
                 fit_unsure, hat, place, play_inputs, play_rows, priced, shares, sigmoid, spread, worth_of)

#: Rows of a game the pairs are fitted on: neighbours in time say the same thing.
PAIR_ROWS = 7
#: What a kind of table may have beside its size: `Kind`'s bonus, faithless and house.
RULES = [(True, False, False), (False, False, True), (False, True, False), (True, True, False), (False, True, True)]
#: What a point of rating, and of bonus, is thought to be worth before any game is read.
GUESS = (2.0, 2.0)
#: How far a person's tables may take it from the plain ones (`worth_of`'s `give`). A rated agent
#: won 15 of the first 950 with six seats. Left to those it came to nearly twice as much, which
#: made winners of the unrated players who may be stronger than any agent, on Deity too.
HOUSE_GIVE = 0.2


def each_game(corpus: Corpus, model: dict, what: str) -> np.ndarray:
    """What the model holds for each game's kind of table."""
    return np.array([model["tables"][kind][what] for kind in corpus.kinds])


def worths(corpus: Corpus, of: np.ndarray, elo: np.ndarray, games: np.ndarray, hidden: int | None = None) -> np.ndarray:
    """What each seat's strength and its bonus are worth, for rows of `games` with these ratings."""
    return np.stack([corpus.strengths(elo, games, hidden) * of[games][:, [0]], corpus.bonus[games] * of[games][:, [1]]], -1) / PER_LOGIT


def before(corpus: Corpus, of: np.ndarray, worth: np.ndarray, games: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Each seat's chance of winning and of beating each other as they sit down."""
    dealt, worth = corpus.dealt[games], worth.sum(-1)
    chance = np.where(dealt, shares(worth, dealt)[1], 0)
    versus = sigmoid((worth[:, :, None] - worth[:, None, :]) * of[games][:, [2], None])
    return chance, np.where(dealt[:, None, :], versus, np.nan)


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


def place_scale(corpus: Corpus, worth: np.ndarray, final: np.ndarray, chosen: np.ndarray, near: float) -> float:
    """How much of the strength shows in who finishes ahead of whom."""
    gap, won, worth = [], [], worth.sum(-1)
    for one in range(corpus.most):
        for other in range(one):
            both = chosen & corpus.dealt[:, one] & corpus.dealt[:, other]
            gap.append((worth[:, one] - worth[:, other])[both])
            won.append(final[both, one, other])
    gap, won = np.concatenate(gap)[:, None], np.concatenate(won)
    return float(fit_pairs(gap, np.zeros_like(gap), won, np.ones(len(won)), PULL, np.array([near]))[0])


def fit_all(corpus: Corpus, train: np.ndarray, unrated: set[str]) -> dict:
    """Everything the model holds, from the games in `train`."""
    kinds, alive = corpus.kinds, corpus.board["alive"]
    here = {kind: train & np.array([other == kind for other in kinds]) for kind in sorted(set(kinds))}
    here = {kind: games for kind, games in here.items() if games.any()}
    # What a rating is worth: at the plain tables of each size, then where bonuses or the
    # want of a faith change it, as the size that has those games says.
    plain = [kind for kind in here if kind == Kind(kind.size)]
    # Where recent form is read a point is one of form. Elsewhere it is one of the published
    # rating, and `published` has what that is worth at the same tables, to start from.
    together = np.logical_or.reduce([here[kind] for kind in plain])
    pooled = worth_of(corpus, together, GUESS)
    of_rating = worth_of(corpus, together, GUESS, form=False)
    strength = {kind: worth_of(corpus, here[kind], pooled) for kind in plain}
    published = {kind: worth_of(corpus, here[kind], of_rating, form=False) for kind in plain}
    for kind in here:
        if kind not in strength and not measured(kind):
            strength[kind] = worth_of(corpus, here[kind], strength.get(Kind(kind.size), pooled))
            published[kind] = worth_of(corpus, here[kind], published.get(Kind(kind.size), of_rating), form=False)
    for kind in here:
        if kind not in strength:
            near = published.get(Kind(kind.size), of_rating)
            strength[kind] = worth_of(corpus, here[kind], near, *[HOUSE_GIVE] * kind.house)
    of = np.array([[*strength.get(kind, pooled), 1.0] for kind in kinds])
    every, rows = np.arange(len(train)), train[corpus.game]
    worth = worths(corpus, of, corpus.elo, every)
    wide = spread(worth[corpus.game], corpus.board)
    winner = corpus.winner[corpus.game]
    # One fit to all the games, and from there each kind of table by its own.
    whole = fit_shares(wide[rows], alive[rows], winner[rows], corpus.weight[rows])
    win = {kind: fit_shares(wide[mine], alive[mine], winner[mine], corpus.weight[mine], PULL, whole)
           for kind, mine in ((kind, games[corpus.game]) for kind, games in here.items())}
    final = ahead(closing(corpus, np.array([win.get(kind, whole) for kind in kinds])))
    thin = rows & (np.arange(len(rows)) % max(1, round(len(rows) / len(train) / PAIR_ROWS)) == 0)
    first = fit_pairs(*pairs(corpus, wide, final, thin))
    usual = place_scale(corpus, worth, final, train, 0.5)
    known = {}
    for kind, games in here.items():
        order = fit_pairs(*pairs(corpus, wide, final, thin & games[corpus.game]), PULL, first)
        scale = place_scale(corpus, worth, final, games, usual)
        known[kind] = {"strength": np.array([*strength[kind], scale]), "win": win[kind], "order": order}
    rated = np.array([[seat not in unrated for seat in game["seats"]] + [False] * (corpus.most - game["players"])
                      for game in corpus.games])
    seen = play_rows(corpus, np.where(rated, corpus.elo, np.nan)[corpus.game], rows)
    play = fit_play(*seen[:3], len(SIZES))
    published = {kind: np.array([*worth, known[kind]["strength"][2]]) for kind, worth in published.items()}
    tables = every_kind(known, {"strength": np.array([*pooled, usual]), "win": whole, "order": first}, published)
    return {"tables": tables, "play": play, "unsure": fit_unsure(*seen, play)}


def measured(kind: Kind) -> bool:
    """Whether the forecast goes by published ratings here, for want of recent form."""
    return kind.bonus or kind.house


def every_kind(known: dict, usual: dict, published: dict) -> dict:
    """The kinds no game was played at: the nearest plain table, changed as the tables of
    another size were by the same rule."""
    tables = dict(known)
    for size in SIZES:
        tables.setdefault(Kind(size), known.get(Kind(6), usual))
    for size in SIZES:
        for rule in (Kind(size, *rule) for rule in RULES):
            if rule in tables:
                continue
            table, six = tables[Kind(size)], tables[Kind(6)]["strength"]
            if measured(rule):
                six = published.get(Kind(6), six)
                table = {**table, "strength": published.get(Kind(size), six)}
            for one in (Kind(6, bonus=True), Kind(6, house=True), Kind(6, faithless=True)):
                if one in known and any(mine and its for mine, its in zip(one[1:], rule[1:])):
                    of = tables[Kind(6)]
                    worth = published.get(one, known[one]["strength"]) if measured(rule) else known[one]["strength"]
                    table = {"strength": table["strength"] * worth / six,
                             "win": np.maximum(table["win"] + known[one]["win"] - of["win"], 0),
                             "order": np.maximum(table["order"] + known[one]["order"] - of["order"], 0)}
            tables[rule] = table
    return tables


def outlook(corpus: Corpus, model: dict, elo: np.ndarray, rows: np.ndarray, hidden: int | None = None) -> tuple:
    """The model at these rows, with these ratings: the chance of winning and the share of
    rivals finished ahead of, first as they sat down and then as they are now."""
    games, alive = corpus.game[rows], corpus.board["alive"][rows]
    board = {name: values[rows] for name, values in corpus.board.items()}
    of = each_game(corpus, model, "strength")
    worth = worths(corpus, of, elo, games, hidden)
    chance0, versus0 = before(corpus, of, worth, games)
    wide = spread(worth, board)
    fitted = np.where(alive, shares(priced(wide, each_game(corpus, model, "win")[games]), alive)[1], 0)
    ramp = np.clip((board["turn"] - 1) / RAMP, 0, 1)[:, None]
    value = priced(wide, each_game(corpus, model, "order")[games])
    value = np.where(corpus.dealt[games], np.where(alive, value, -1e6), np.nan)
    versus = sigmoid(value[:, :, None] - value[:, None, :])
    versus = (1 - ramp[..., None]) * versus0 + ramp[..., None] * versus
    return chance0, place(versus0), chance0 + ramp * (fitted - chance0), place(versus), versus


def plays(corpus: Corpus, model: dict) -> np.ndarray:
    """What each seat's board alone is worth at each row."""
    table = hat(corpus.board["turn"]) @ model["play"].reshape(len(KNOTS), -1)
    return 1000 + np.einsum("ijk,ik->ij", play_inputs(corpus, corpus.board, corpus.game), table)


def forecast(corpus: Corpus, model: dict) -> dict:
    """The model's reading of every row, and of every game's end."""
    rows, elo = np.arange(len(corpus.game)), corpus.elo[corpus.game]
    chance0, stands0, chance, stands, versus = outlook(corpus, model, elo, rows)
    last = ahead(closing(corpus, each_game(corpus, model, "win")))
    won = np.zeros(corpus.dealt.shape)
    won[np.arange(len(won)), corpus.winner] = 1
    first = np.unique(corpus.game, return_index=True)[1]
    delta, win, loss = change(chance, stands, chance0, stands0)
    final = np.full(won.shape, np.nan)
    final[corpus.game[first]] = change(won[corpus.game[first]], place(last)[corpus.game[first]],
                                       chance0[first], stands0[first])[0]
    return {"chance": chance, "stands": stands, "delta": delta, "final": final,
            "plays": plays(corpus, model), "pairs": versus, "ahead": last}


def hidden(corpus: Corpus, model: dict, seat: int, rows: np.ndarray) -> dict:
    """The reading of `seat` as if nothing had rated whoever plays it."""
    games = corpus.game[rows]
    others = corpus.dealt[games].copy()
    others[:, seat] = False
    table = (corpus.elo[games] * others).sum(1) / np.maximum(others.sum(1), 1)
    error = hat(corpus.board["turn"][rows]) @ model["unsure"]
    trust = NEWCOMER**2 / (NEWCOMER**2 + error**2)
    own = trust * plays(corpus, model)[rows, seat] + (1 - trust) * table
    middle, sums = None, None
    for off, part in ((0.0, 1.0), (-1.0, 1 / 6), (1.0, 1 / 6)):
        elo = corpus.elo[games].copy()
        elo[:, seat] = own + off * np.sqrt(3 * trust) * error
        told = outlook(corpus, model, elo, rows, seat)[:4]
        view = [values[:, seat] for values in told] + [told[2][np.arange(len(rows)), corpus.winner[games]]]
        middle = middle or view
        sums = view if sums is None else [total + part * (one - base) for total, one, base in zip(sums, view, middle)]
    chance0, stands0, chance, stands, winner = (np.clip(values, 0, 1) for values in sums)
    delta, win, loss = change(chance, stands, chance0, stands0)
    won = (corpus.winner[games] == seat).astype(float)
    last = place(ahead(closing(corpus, each_game(corpus, model, "win"))))[games, seat]
    return {"own": own, "delta": delta, "chance": chance, "winner": winner,
            "final": change(won, last, chance0, stands0)[0]}


def held_out(corpus: Corpus, unrated: set[str]) -> dict:
    whole: dict[str, np.ndarray] = {}
    for fold in range(FOLDS):
        model = fit_all(corpus, corpus.fold != fold, unrated)
        told = forecast(corpus, model)
        # One seat of each table takes a turn at being nobody.
        every = np.arange(len(corpus.game))
        for name in ("own", "delta", "chance", "winner", "final"):
            told["hidden " + name] = np.full(len(every), np.nan)
        for seat in range(corpus.most):
            rows = every[(corpus.seated == seat) & (corpus.fold[corpus.game] == fold)]
            if len(rows):
                for name, values in hidden(corpus, model, seat, rows).items():
                    told["hidden " + name][rows] = values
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
    out: dict = {"games": len(games), "forecast": [], "pairs": [], "follows": [], "plays": [], "hidden": []}
    log = lambda chance: -np.log(np.clip(chance, 1e-4, 1))
    known = np.array([[seat not in unrated for seat in game["seats"]] + [False] * (corpus.most - game["players"])
                      for game in corpus.games])[corpus.game]
    for low, high in PHASES:
        mine = rows & (turn >= low) & (turn < high)
        if mine.sum() < 30:
            continue
        fitted, now = told["chance"][each, winner][mine], corpus.now[each, winner][mine]
        first = lambda table: (np.where(alive, table, -1).argmax(1) == winner)[mine].mean()
        out["forecast"].append([low, high, log(now).mean(), log(fitted).mean(), first(corpus.now),
                                first(told["chance"])])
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
        elo = corpus.elo[corpus.game][mine][seen]
        out["plays"].append([low, high, r2(told["plays"][mine][seen], elo),
                             (told["plays"][mine][seen] - elo).std(), (told["plays"][mine][seen] - elo).mean()])
        nobody = mine & alive[each, corpus.seated] & known[each, corpus.seated]
        chance = np.clip(told["hidden chance"][nobody], 1e-4, 1 - 1e-4)
        won = winner[nobody] == corpus.seated[nobody]
        own, moved = told["hidden own"][nobody], told["hidden delta"][nobody]
        out["hidden"].append([
            low, high, -np.where(won, np.log(chance), np.log(1 - chance)).mean(), chance.mean(), won.mean(),
            np.sqrt(((own - corpus.elo[corpus.game[nobody], corpus.seated[nobody]]) ** 2).mean()),
            (own + moved)[won].mean(), (own + moved)[~won].mean(),
            -np.log(np.clip(told["hidden winner"][nobody], 1e-4, 1)).mean()])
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
    print("  nobody's rating known: log loss, mean chance, won | off by | winners read, losers read | whole table's log loss")
    for low, high, loss, chance, won, off, best, rest, table in figures["hidden"]:
        print(f"  {low:3}-{high:3} {loss:6.3f} {chance:5.3f} {won:5.3f} | {off:4.0f} | {best:5.0f} {rest:5.0f} | {table:.3f}")
    end, steps = figures["end"], figures["steps"]
    print("  end: " + ", ".join(f"{key} {value:.2f}" if key.startswith(("winner a", "loser at", "winner r")) else
                                f"{key} {[round(x) for x in value] if isinstance(value, list) else round(float(value), 1)}"
                                for key, value in end.items()))
    print(f"  a step of {steps['turns']:.0f} turns: median {steps['median']:.1f}, p90 {steps['p90']:.0f}, "
          f"p99 {steps['p99']:.0f}, most {steps['most']:.0f}")


def measure(games: list[dict], published: dict, forms: dict, unrated: tuple[str, ...] = ("house",)) -> tuple[dict, dict]:
    ratings = {name: row["elo"] for name, row in published["ratings"].items()}
    house = [name for name in unrated if name not in ratings]
    ratings |= {name: 1000.0 for name in house}
    corpus = Corpus(games, ratings, forms)
    unrated_form = {name: rate(corpus, name) for name in house}
    told = held_out(corpus, set(unrated))
    sets = np.array([game["set"] for game in games])
    record = {}
    for name in [*sorted(set(sets)), "all"]:
        chosen = sets == name if name != "all" else np.ones(len(sets), bool)
        record[name] = table_of(corpus, told, chosen, set(unrated))
        show(name, record[name])
    whole = fit_all(corpus, np.ones(len(games), bool), set(unrated))
    short = lambda values, digits=3: [round(float(value), digits) for value in values]
    model = {
        "games": len(games), "floors": FLOORS, "win_gain": WIN_GAIN, "place_gain": PLACE_GAIN, "ramp": RAMP,
        "late": LATE, "late_from": LATE_FROM,
        "newcomer": NEWCOMER,
        "tables": {str(kind): {name: short(values) for name, values in whole["tables"][kind].items()}
                   for kind in sorted(whole["tables"])},
        "knots": KNOTS, "play": [short(row, 2) for row in whole["play"].reshape(len(KNOTS), -1)],
        "unsure": short(whole["unsure"], 1),
        "unrated": {name: round(float(corpus.elo[np.array([[s == name for s in g["seats"]] + [False] * (
            corpus.most - g["players"]) for g in games])][0]), 1) for name in house
            if any(name in g["seats"] for g in games)},
        "unrated_form": unrated_form}
    print("\n" + f"{'':>18}" + " ".join(f"{word[:8]:>8}" for word in INPUTS))
    for kind in sorted(set(corpus.kinds)):
        table = whole["tables"][kind]
        print(f"{kind}: {sum(other == kind for other in corpus.kinds)} games, strength {short(table['strength'], 2)}")
        for name in ("win", "order"):
            for half, part in zip(("open", "end"), table[name].reshape(2, -1)):
                print(f"{name + ' ' + half:>18}" + " ".join(f"{value:8.2f}" for value in part))
    print("unrated", model["unrated"], unrated_form)
    return model, record


def rate(corpus: Corpus, name: str) -> dict[str, float]:
    """Give a name nothing has rated the rating under which its results were likeliest, and
    a form in the same way at each size of table where the forecast goes by form."""
    at = np.array([[seat == name for seat in game["seats"]] + [False] * (corpus.most - game["players"])
                   for game in corpus.games])
    chosen, size = at.any(1), np.array([kind.size for kind in corpus.kinds])
    plain, every = np.array([not measured(kind) for kind in corpus.kinds]), np.arange(len(at))

    def likeliest(tables: np.ndarray, strengths, form: bool) -> float:
        # A point is worth something else at each size of table.
        slope = np.full(len(size), GUESS[0])
        for one in SIZES:
            others = ~chosen & (size == one) & (plain | (not form))
            if others.any():
                slope[size == one] = worth_of(corpus, others, GUESS, form=form)[0]
        each = np.arange(tables.sum())
        return float(max(range(0, 2600, 10), key=lambda told: shares(
            strengths(told)[tables] * slope[tables, None] / PER_LOGIT, corpus.dealt[tables])[0][
                each, corpus.winner[tables]].sum()))

    if chosen.any():
        corpus.elo[at] = likeliest(chosen, lambda told: np.where(at, told, corpus.elo), False)
    known = {}
    for one in SIZES:
        tables = chosen & plain & (size == one)
        if tables.any():
            form = likeliest(tables, lambda told: np.where(at, told, corpus.strengths(corpus.elo, every)), True)
            corpus.form[at & tables[:, None]] = known[str(one)] = form
    return known


def check(games: list[dict], model: dict, forms: dict) -> int:
    """Whether `game_elo.rs` reads these games as this file does, by the shipped model."""
    corpus = Corpus(games, {seat: elo for game in games for seat, elo in zip(game["seats"], game["ratings"])}, forms,
                    model["unrated_form"])
    tables = {str(kind): kind for kind in (Kind(size, *rule) for size in SIZES for rule in [(), *RULES])}
    held = {"tables": {tables[name]: {what: np.array(values) for what, values in table.items()}
                       for name, table in model["tables"].items()},
            "play": np.array(model["play"]), "unsure": np.array(model["unsure"])}
    told = forecast(corpus, held)
    every = np.arange(len(corpus.game))
    alone = [hidden(corpus, held, seat, every) for seat in range(corpus.most)]
    worst, compared, at = 0.0, 0, 0
    for index, game in enumerate(games):
        for sample in [*game["samples"], game["last"]]:
            ending = sample is game["last"]
            if not ending and not 1 < sample["turn"] < game["end_turn"]:
                continue
            delta = told["final"][index] if ending else told["delta"][at]
            for place_, seat in enumerate(sample["seats"]):
                pairs_ = [(seat.get("game_elo"), corpus.elo[index, place_] + delta[place_])]
                # With one of the house's own seats hidden a person's table is another kind.
                known = not (corpus.kinds[index].house and game["seats"][place_] == "house")
                if not ending and seat["alive"] and known:
                    pairs_.append((seat.get("game_elo_unrated"), alone[place_]["own"][at] + alone[place_]["delta"][at]))
                for engine, here in pairs_:
                    if engine is None:
                        continue
                    compared += 1
                    if abs(engine - here) > worst:
                        worst = abs(engine - here)
                        print(f"seed {game['seed']} turn {sample['turn']} seat {place_}: {worst:.3f} apart")
            at += not ending
    print(f"{compared} readings compared, {worst:.3f} Elo apart at most")
    return int(compared == 0 or worst > 0.1)
