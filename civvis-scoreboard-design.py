#!/usr/bin/env python3
"""Optimal next games for the Home Elo scoreboard (operator goal 2026-12-13:
every cell filled, then every margin under +-100).

Reads ~/.civvis-scoreboard-games.json (civvis-scoreboard-live.py). Each column
is the site's fit (`elo_page.fit_tables`): a game of agent `a` against `k`
seats of rival `r` adds p(1-p)LN^2 of information on the contrast a - r. What
the site takes for granted of near relations (`elo_page.kin`, 2026-12-23) is in
it; with an elo_page older than that, the imaginary pair. Greedy design: the game
that lowers sum(max(0, var - target)) most per minute of play."""
import json, math, os, sys
import numpy as np
from pathlib import Path
sys.path.insert(0, str(Path.home() / "civvis-main" / "beta"))
import elo_page as E  # noqa: E402

LN, Z = E.LN, E.MARGIN_Z
TARGET = 99.0
KIND = {"on": "c6", "off": "c6nd", "religion_off": "c6ndr", "duel": "duel"}
AGENTS = ["jack", "siege", "moonshot", "tourist", "holy", "swing"]
DISABLED_AGENTS = {
    "on": frozenset(),
    "off": frozenset({"swing"}),
    "religion_off": frozenset({"swing", "holy"}),
    "duel": frozenset({"moonshot", "tourist", "holy", "swing"}),
}
MODS = ["rhai", "rhai-5", "real-strategy", "ai-plus"]  # 12-17: rhai-5 (RHAI v5.222 Beta) was never dealt by the picker
MODS_AT_PRINCE = ["rhai-fair", "rhai-5-fair"]
LEVELS = [4, 5, 6, 7, 8]
ANCHOR = ("level", 4)
KIN = getattr(E, "kin", None)


def load():
    games = json.load(open(Path.home() / ".civvis-scoreboard-games.json"))
    newest = max(g["at"] for g in games)
    import datetime as D
    cut = (D.datetime.strptime(newest, "%Y-%m-%dT%H:%M:%SZ") - D.timedelta(days=E.VERIFIED_DAYS)).strftime("%Y-%m-%dT%H:%M:%SZ")
    return [g for g in games if g["at"] > cut]


class Column:
    """One column's players, figures and information matrix."""

    def __init__(self, table, games):
        self.kind, self.k = KIND[table], 1 if table == "duel" else 5
        mine = [g for g in games if g["table"] == table and not g.get("person")]
        marked = [(*E.table_of(g), False) for g in mine]
        marked = [t for t in marked if not any(p[0] in E.PEOPLE for p, _ in t[0])]
        ratings, kept = E.fit_tables(marked, ANCHOR, alike=KIN) if KIN else E.fit_tables(marked, ANCHOR)
        self.players = ([("agent", a, 0) for a in AGENTS] + [("level", l) for l in LEVELS if l != 4]
                        + [("mod", m, l) for m in MODS for l in LEVELS]
                        + [("mod", m, 4) for m in MODS_AT_PRINCE])
        extra = [p for p in ratings if p not in self.players and p != ANCHOR]
        self.all = self.players + extra
        self.at = {p: i for i, p in enumerate(self.all)}
        self.rated = set(ratings)
        level = {l: ratings.get(("level", l), (1000 + 130 * (l - 4), 0))[0] for l in LEVELS}
        self.elo = {}
        for p in self.all:
            guess = level[p[2]] if p[0] == "mod" else 1200.0
            self.elo[p] = ratings[p][0] if p in ratings else guess
        self.elo[ANCHOR] = 1000.0
        everyone = [*self.all, ANCHOR] if KIN else self.all
        at = {p: i for i, p in enumerate(everyone)}
        n = len(everyone)
        info = np.zeros((n, n))
        if not KIN:
            for p in self.all:
                q = 1 / (1 + 10 ** ((1000 - self.elo[p]) / 400))
                info[at[p], at[p]] += 2 * q * (1 - q) * LN * LN
        for groups, *_ in kept:
            w = [c * 10 ** (self.elo[p] / 400) for p, c in groups]
            s = [x / sum(w) for x in w]
            for i, (p, _) in enumerate(groups):
                for j, (q_, _) in enumerate(groups):
                    if p in at and q_ in at:
                        info[at[p], at[q_]] += ((s[i] if i == j else 0) - s[i] * s[j]) * LN * LN
        if KIN:
            # As the site's margins: of each player's distance to Prince.
            prior = np.array([[float(KIN(p, q)) for q in everyone] for p in everyone])
            whole = np.linalg.solve(np.eye(n) + prior @ info, prior)
            self.cov = whole[:-1, :-1] - whole[:-1, -1:] - whole[-1:, :-1] + whole[-1, -1]
        else:
            self.cov = np.linalg.inv(info)
        self.cells = np.arange(len(self.players))
        blocked = DISABLED_AGENTS.get(table, frozenset())
        playable = [a for a in self.players[:6] if a[1] not in blocked]
        self.options = [(a, r) for a in playable for r in [ANCHOR, *self.players[6:]]]

    def vector(self, a, r):
        v = np.zeros(len(self.all)); v[self.at[a]] = 1
        if r != ANCHOR:
            v[self.at[r]] = -1
        p = 1 / (1 + self.k * 10 ** ((self.elo[r] - self.elo[a]) / 400))
        return v, p * (1 - p) * LN * LN

    def gain(self, a, r, lv8=False, n=1):
        v, w = self.vector(a, r)
        cv = self.cov @ v
        new = np.diag(self.cov) - (n * w / (1 + n * w * (v @ cv))) * cv ** 2
        t = (TARGET / Z) ** 2
        f = lambda d: (np.maximum(d[self.cells] - t, 0) + 0.02 * d[self.cells]).sum()  # noqa: E731
        return f(np.diag(self.cov)) - f(new)

    def play(self, a, r, n=1):
        v, w = self.vector(a, r)
        cv = self.cov @ v
        self.cov = self.cov - (n * w / (1 + n * w * (v @ cv))) * np.outer(cv, cv)

    def margins(self):
        return Z * np.sqrt(np.diag(self.cov)[self.cells])


def plan():
    games = load()
    total = 0
    for table in KIND:
        c = Column(table, games)
        start, batch, n, tally = c.margins(), 5, 0, {}
        while c.margins().max() > 100 and n < 20000:
            g, (a, r) = max(((c.gain(a, r, n=batch), (a, r)) for a, r in c.options), key=lambda x: x[0])
            c.play(a, r, batch); n += batch
            tally[(a[1], r)] = tally.get((a[1], r), 0) + batch
        total += n
        print(f"{c.kind}: {n} more games; cells over 100 now {(start > 100).sum()} of {len(start)}; "
              f"to anchor {sum(v for (a, r), v in tally.items() if r == ANCHOR)}; "
              f"by agent { {a: sum(v for (x, r), v in tally.items() if x == a) for a in AGENTS} }")
    print("total", total)


if __name__ == "__main__":
    plan()
