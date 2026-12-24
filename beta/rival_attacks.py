"""Which rivals attack us at Deity, and how often a neighbour is a friend.

Every twenty turns from turn 20 to 100 a run's summary says what each rival
CIVVIS had met was to it, and whether it attacked CIVVIS on its own land in
the twenty turns after (`civ6_ladder.rival_turns`). This counts the attacks by
how the rival stood with us, how near it was and how our army compared, the
games won by how many friends we had, and leader by leader the games it
attacked us in, the games it became a friend and the games it won.

⭐ WHY (2026-12-24). A Deity game invaded by turn 75 is won a quarter as often
as one never invaded, and the page only said that a bigger army had not come
with fewer invasions. Over 1,958 Deity games a declared friend attacked in
0.3% of 4,007 readings, an unfriendly rival in 10% and one that had denounced
us in 26%. Friends attacked in 0.2% and the rest in 9.4% at the same turn and
distance, and in 0.2% and 7.3% (a gap of 7.1, give or take 0.9) of the
readings of one game on one turn: the game gives a declared friend no war to
declare on us (`DiplomaticStateActions`). At turn 40, 8% of the neighbours were
friends. And friends went with wins: 8.3% of the games with none at turn 60
were won, 12.1% with one and 19.5% with two or more. Among games of one week,
victories allowed and victory aimed for, with as many cities at turn 50, a
friend at turn 60 went with 5.4 points more (give or take 3.4) and two or more
with 14.3 (8.0); with the army, the neighbours and the rivals met alike, 4.0
(2.9). At turn 40 there was no telling (0.8, 3.4).
"""

from __future__ import annotations

import math
import statistics

#: The states of `civ6_ladder.rival_turns`, as a row of the snapshot numbers
#: them from 0.
STATES = ("allied", "declared_friend", "friendly", "neutral", "unfriendly", "denounced", "war")
FRIENDS = frozenset({"allied", "declared_friend"})
#: The lots a rival is counted in by how it stood with us, a lot its states.
STANCES = (("friend", FRIENDS), ("warm", frozenset({"friendly", "neutral"})),
           ("cold", frozenset({"unfriendly"})), ("denounced", frozenset({"denounced"})))
#: Where the lots by distance end, in tiles between the nearest two cities,
#: and which of them are a neighbour.
TILES, NEIGHBOUR = (5, 9, 14), 9
#: Where the lots by our army as a share of the rival's begin.
ARMY = (0, 0.25, 0.5, 1, 2)
#: The turns the games won are counted at by the friends we had, and the most
#: friends told apart (the last lot is that many or more).
WON, MOST = (60, 100), 2
#: The fewest readings for a lot to be told, and games for a leader.
FEWEST, FEWEST_GAMES = 30, 50
Z = 1.96


def merged(readings: list[dict | None]) -> list[list]:
    """A game's rows off its runs' `rival_turns`, oldest run first: the turn,
    the state's place in `STATES` (-1 unknown), our military strength, the
    rival's, the tiles between (-1 with no city of its seen), and 1 where it
    attacked us in the span, 0 where it did not, -1 where that says nothing:
    at war already, we declared first, or the game's record ends in the span;
    and its leader, `None` from a run that did not say."""
    read = [reading for reading in readings if isinstance(reading, dict) and reading.get("rivals")]
    through = max((reading.get("through") or 0 for reading in read), default=0)
    held: dict[tuple[int, int], list] = {}
    leaders: dict[str, str] = {}
    for reading in read:
        leaders = {**(reading.get("leaders") or {}), **leaders}
        for row in reading["rivals"]:
            first = held.setdefault((row[0], row[1]), list(row))
            for place in (6, 7):  # the earliest attack, and declaration, any run saw
                first[place] = min((turn for turn in (first[place], row[place]) if turn), default=0)
    out = []
    for (turn, player), (_, _, state, ours, theirs, tiles, attacked, declared) in sorted(held.items()):
        if state == "war" or (declared and (not attacked or declared <= attacked)):
            told = -1
        else:
            told = 1 if attacked else 0 if through >= turn + 20 else -1
        out.append([turn, STATES.index(state) if state in STATES else -1, round(ours or 0), round(theirs or 0),
                    -1 if tiles is None else tiles, told, leaders.get(str(player))])
    return out


def seated(readings: list[dict | None]) -> dict[str, str]:
    """The leader of each player a game's runs had met by the end, by the
    player's number."""
    return {who: leader for reading in reversed(readings) for who, leader in ((reading or {}).get("leaders") or {}).items()}


def share(lot: list[tuple[object, int]], fewest: int = FEWEST, z: float = Z) -> list | None:
    """How many of a lot, how many of them hit, and the share in percent with
    its 95% range. `lot` is `(game, hit)` pairs: readings of one game go
    together, so the range is Wilson's for as many readings as the spread
    from game to game says they are worth. `None` under `fewest`; `z` is how
    many standard errors out the range goes."""
    count, hits = len(lot), sum(hit for _, hit in lot)
    if count < fewest:
        return None
    rate = hits / count
    games: dict[object, float] = {}
    for game, hit in lot:
        games[game] = games.get(game, 0.0) + hit - rate
    apart, together = rate * (1 - rate) / count, sum(value * value for value in games.values()) / count ** 2
    worth = count * min(1.0, apart / together) if together else count
    middle, spread = rate + z * z / (2 * worth), z * math.sqrt(rate * (1 - rate) / worth + z * z / (4 * worth * worth))
    low, high = ((middle + side * spread) / (1 + z * z / worth) for side in (-1, 1))
    return [count, hits, *(round(100 * figure, 2) for figure in (rate, max(0.0, low), min(1.0, high)))]


def attacks(games: list[dict]) -> dict | None:
    """For the page: how many `games`, `from` and `to` which day, and `rows`,
    lots of `[name, *share]`, `None` for a share of too few: `stance`, by how
    a rival stood with us; `tiles`, by the distance of those that were no
    friends (the last lot those whose cities we had not seen); `army`, by our
    army against that of the neighbours that were no friends; `friends`, turn by
    turn the share of neighbours that were; and `won60` and `won100`, the games
    won by how many friends we had at that turn, of those that had met a rival.
    `games` hold the `day`, whether it was `won` and the `rows` that `merged`
    reads."""
    told = [(place, game) for place, game in enumerate(games) if any(row[5] >= 0 for row in game["rows"])]
    lots: dict[str, dict] = {"stance": {name: [] for name, _ in STANCES}, "tiles": {name: [] for name in (*TILES, "more", "unseen")},
                             "army": {start: [] for start in ARMY}, "friends": {}, **{f"won{turn}": {friends: [] for friends in range(MOST + 1)} for turn in WON}}
    for place, game in enumerate(games):
        for turn in WON:
            met = [row[1] for row in game["rows"] if row[0] == turn]
            if met:
                friends = sum(state >= 0 and STATES[state] in FRIENDS for state in met)
                lots[f"won{turn}"][min(friends, MOST)].append((place, int(game["won"])))
    for place, game in told:
        for turn, state, ours, theirs, tiles, attacked, *_ in game["rows"]:
            stance = STATES[state] if state >= 0 else None
            if stance is None:
                continue
            friend, near = stance in FRIENDS, 0 <= tiles <= NEIGHBOUR
            if near:
                lots["friends"].setdefault(turn, []).append((place, int(friend)))
            if attacked < 0:
                continue
            lots["stance"][next(name for name, states in STANCES if stance in states)].append((place, attacked))
            if friend:
                continue
            lots["tiles"]["unseen" if tiles < 0 else next((end for end in TILES if tiles <= end), "more")].append((place, attacked))
            if near and theirs > 0:
                lots["army"][max(start for start in ARMY if ours >= start * theirs)].append((place, attacked))
    rows = {name: [[key, share(lot)] for key, lot in (sorted(held.items()) if name == "friends" else held.items())] for name, held in lots.items()}
    if any(share is None for _, share in rows["stance"][:1] + rows["stance"][2:3]):
        return None
    days = sorted(game["day"] for _, game in told if game["day"])
    return {"games": len(told), "from": days[0] if days else None, "to": days[-1] if days else None, "neighbour": NEIGHBOUR, "rows": rows}


def named(leader: str, roster: dict) -> tuple[str, str]:
    """A leader for the page: its civ, with the leader where the civ has more
    than one, and both in full. `roster` is `civ6_leader_picker_labels.json`'s
    `leaders`; one that it does not hold goes by its own type."""
    held = roster.get(leader)
    if not held:
        plain = leader.removeprefix("LEADER_").replace("_", " ").title()
        return plain, plain
    civ, label = held["civilization_name"], held["label"]
    alone = sum(other["civilization"] == held["civilization"] for other in roster.values()) == 1
    return civ if alone else f"{civ} ({label.split(' (')[0]})", f"{civ}, {label}"


def leaders(games: list[dict], roster: dict) -> dict | None:
    """For the page, each leader met in `FEWEST_GAMES` games or more: `rows` of
    its two names (`named`), the games, then `[percent, low, high]` of the
    games it attacked us in within twenty turns of any reading, and of those
    it was a friend at one, the most attacks first; and for each of the two
    whether it is clear of `all`, every leader's percents together, with all
    those told of compared at once. A game counts for a leader where one of
    its readings says whether it attacked. No `rows` where no leader was met so
    often, and `None` where no game says who its rivals were.

    ⭐ WHY (2026-12-24). The chart of which rivals attack said how a rival
    stood and how near it was, and not who it was. Over 1,973 Deity games
    Canada attacked us in none of 128 and Hungary in 36% of 111; Indonesia
    became a friend in 67% and Rome's Trajan in 12%. It is the leader and not the luck
    of a few games: the 43 leaders met 25 times or more on each side of
    November 20 attacked about as often on both (r 0.62), and befriended us
    about as often (0.73)."""
    lots: dict[str, tuple[list, list]] = {}
    for place, game in enumerate(games):
        met: dict[str, list] = {}
        for row in game["rows"]:
            if len(row) > 6 and row[6]:
                met.setdefault(row[6], []).append(row)
        for leader, rows in met.items():
            if any(row[5] >= 0 for row in rows):
                attacked, friend = lots.setdefault(leader, ([], []))
                attacked.append((place, int(any(row[5] == 1 for row in rows))))
                friend.append((place, int(any(row[1] >= 0 and STATES[row[1]] in FRIENDS for row in rows))))
    told = {leader: both for leader, both in lots.items() if len(both[0]) >= FEWEST_GAMES}
    if not lots:
        return None
    every = [[pair for both in lots.values() for pair in both[side]] for side in (0, 1)]
    all_ = [round(100 * sum(hit for _, hit in lot) / len(lot), 2) for lot in every]
    bar = statistics.NormalDist().inv_cdf(1 - 0.025 / (2 * max(1, len(told))))
    rows = []
    for leader, both in told.items():
        wide = [share(lot, z=bar) for lot in both]
        rows.append([*named(leader, roster), len(both[0]), *(share(lot)[2:] for lot in both),
                     [int(not low <= middle <= high) for (_, _, _, low, high), middle in zip(wide, all_)]])
    rows.sort(key=lambda row: (-row[3][0], row[0]))
    return {"all": all_, "fewest": FEWEST_GAMES, "met": len(lots), "rows": rows}


def winners(games: list[dict], roster: dict, endings: int) -> dict | None:
    """For the page, each leader that sat in `FEWEST_GAMES` games or more:
    `rows` of its two names (`named`), the games, `[percent, low, high]` of
    them it won, how many of those by each of the `endings` victories in
    their order, and whether it is clear of `all`, every leader's percent
    together, with all those told of compared at once; the most won first.
    `games` is how many ended in a victory, ours or a rival's, and `kinds` how
    many of them the rivals won by each. A game CIVVIS was eliminated from
    went on without a record of who won it, and counts for nobody. `None`
    where no game says who its rivals were.

    ⭐ WHY (2026-12-24). Rivals won 1,313 of the 1,505 Deity games that ended
    in a victory, and nothing said which. Kongo's Nzinga Mbande won 48% of
    69, Babylon 36% of 132 and Kupe of the Māori 1.9% of 158, where one rival
    in five or six wins by even odds. It is the leader: the 60 met 25 times or
    more on each side of November 21 won about as often on both (r 0.69)."""
    lots: dict[str, list] = {}
    how: dict[str, list[int]] = {}
    count = 0
    for place, game in enumerate(games):
        if not game["ended"] or not game["seats"] or not (game["won"] or game["winner"]):
            continue
        count += 1
        for leader in game["seats"]:
            lots.setdefault(leader, []).append((place, int(leader == game["winner"])))
        if game["winner"]:
            how.setdefault(game["winner"], [0] * endings)[game["ended"] - 1] += 1
    if not lots:
        return None
    told = {leader: lot for leader, lot in lots.items() if len(lot) >= FEWEST_GAMES}
    all_ = 100 * sum(hit for lot in lots.values() for _, hit in lot) / sum(map(len, lots.values()))
    bar = statistics.NormalDist().inv_cdf(1 - 0.025 / max(1, len(told)))
    rows = []
    for leader, lot in told.items():
        _, _, _, low, high = share(lot, z=bar)
        rows.append([*named(leader, roster), len(lot), share(lot)[2:], how.get(leader, [0] * endings), int(not low <= all_ <= high)])
    rows.sort(key=lambda row: (-row[3][0], row[0]))
    return {"all": round(all_, 2), "fewest": FEWEST_GAMES, "met": len(lots), "games": count,
            "kinds": [sum(column) for column in zip(*how.values())] or [0] * endings, "rows": rows}
