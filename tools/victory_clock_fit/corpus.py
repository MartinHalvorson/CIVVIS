"""Read `clock_export` games (schema civvis-clock-v2) into arrays a clock can be fitted on.

One *sample* is one seat on one sampled turn of one game. For every sample the corpus keeps the
clocks the engine published that turn, and for every regime (`Regime::name` in
`src/ai/advanced/victory_portfolio/learned_clock.rs`) the samples that had readings in it and the
readings themselves, exactly as the engine computed them.
"""
import json
import sys

import numpy as np

ROADS = ["science", "culture", "religious", "diplomatic", "domination", "score"]
ROAD = {name: index for index, name in enumerate(ROADS)}
REGIME_ROAD = {
    "science_flight": "science", "science_build": "science", "culture": "culture",
    "religion": "religious", "religion_open": "religious",
    "diplomacy": "diplomatic", "diplomacy_open": "diplomatic",
}
# The speed every clock is fitted at; see FITTED_TURN_LIMIT in learned_clock.rs.
FITTED_TURN_LIMIT = 250.0
LOG_OFFSET = 3.0


class Corpus:
    def __init__(self):
        self.games = []          # one dict a game
        self.names = None        # regime -> reading names
        self.sample = {k: [] for k in ("game", "seat", "turn", "end", "limit", "won", "alive")}
        self.published = []      # per sample: turns left by road, nan = no clock
        self.fitted = []         # per sample: the engine's own fitted clock, nan = none
        self.enabled = []        # per sample: road enabled in this game
        self.rows = {name: {"sample": [], "x": []} for name in REGIME_ROAD}

    def add_file(self, path):
        with open(path) as handle:
            for line in handle:
                line = line.strip()
                if not line:
                    continue
                try:
                    game = json.loads(line)
                except json.JSONDecodeError:
                    continue            # a game cut short by a stopped export
                self.add_game(game)

    def add_game(self, game):
        if game.get("schema") != "civvis-clock-v2":
            raise SystemExit(f"unexpected schema {game.get('schema')!r}")
        if self.names is None:
            self.names = game["reading_names"]
        elif self.names != game["reading_names"]:
            raise SystemExit("games exported by different builds: the readings differ")
        index = len(self.games)
        majors = game["majors"]
        winners = set(game["winners"] or [])
        end, limit = game["end_turn"], game["max_turns"]
        enabled = np.array([road in game["victories"] for road in ROADS])
        # A field is who sat at the table; the stock table is six seats at Online speed, and
        # any other shape is a field of its own.
        field = game["field"]
        if len(majors) != 6:
            field += f"-{len(majors)}p"
        if game["speed"] != "online":
            field += f"-{game['speed']}"
        if game.get("map", "continents") != "continents":
            field += f"-{game['map']}"
        if game["field"] == "site" and game.get("difficulty", "prince") != "prince":
            field += f"-{game['difficulty']}"
        off = [road for road in ("science", "culture", "religious", "diplomatic")
               if road not in game["victories"]]
        if off and game["field"] == "site":
            field += "-no-" + "-".join(off)
        self.games.append({
            "seed": game["seed"], "field": field, "end": end, "limit": limit,
            "victory": game["victory"], "players": len(majors), "speed": game["speed"],
            "difficulty": game["difficulty"],
            "pulse": np.array(game["pulse"], dtype=np.float32),
        })
        for sample in game["samples"]:
            turn = sample["turn"]
            for seat, probe in enumerate(sample["seats"]):
                sid = len(self.sample["game"])
                self.sample["game"].append(index)
                self.sample["seat"].append(seat)
                self.sample["turn"].append(turn)
                self.sample["end"].append(end)
                self.sample["limit"].append(limit)
                self.sample["won"].append(majors[seat] in winners)
                self.sample["alive"].append(bool(probe["alive"]))
                self.enabled.append(enabled)
                clocks = np.full(len(ROADS), np.nan)
                for road, remaining, _ in probe["published"]:
                    if remaining is not None:
                        clocks[ROAD[road]] = remaining
                self.published.append(clocks)
                clocks = np.full(len(ROADS), np.nan)
                for road, remaining in probe["fitted"]:
                    if remaining is not None:
                        clocks[ROAD[road]] = remaining
                self.fitted.append(clocks)
                for regime, values in probe["readings"]:
                    self.rows[regime]["sample"].append(sid)
                    self.rows[regime]["x"].append(values)

    def freeze(self):
        for key, values in self.sample.items():
            self.sample[key] = np.array(values)
        self.published = np.array(self.published)
        self.fitted = np.array(self.fitted)
        self.enabled = np.array(self.enabled)
        self.victory = np.array([ROAD.get(g["victory"], -1) for g in self.games])
        self.field = np.array([g["field"] for g in self.games])
        self.seed = np.array([g["seed"] for g in self.games])
        for regime, rows in self.rows.items():
            rows["sample"] = np.array(rows["sample"], dtype=int)
            width = len(self.names[regime])
            rows["x"] = np.array(rows["x"], dtype=float).reshape(-1, width)
        return self

    # --- what a fit needs -------------------------------------------------------------------
    def stretch(self, samples):
        return self.sample["limit"][samples] / FITTED_TURN_LIMIT

    def regime(self, regime):
        """Rows of one regime a clock can learn from: the seat alive, the game still on, the road
        enabled. Returns sample ids, readings, the target, whether the target was observed (the
        seat won by this road) and each row's game."""
        rows = self.rows[regime]
        sid = rows["sample"]
        road = ROAD[REGIME_ROAD[regime]]
        s = self.sample
        keep = s["alive"][sid] & (s["turn"][sid] < s["end"][sid]) & self.enabled[sid, road]
        sid, x = sid[keep], rows["x"][keep]
        left = (s["end"][sid] - s["turn"][sid]) / self.stretch(sid)
        y = np.log(left + LOG_OFFSET)
        obs = s["won"][sid] & (self.victory[s["game"][sid]] == road)
        return sid, x, y, obs, s["game"][sid]


def held_out(seeds, share=0.3, salt=0x9E3779B97F4A7C15):
    """Games held out of a fit, chosen by seed so that the same games stay out however the
    corpus is assembled."""
    mixed = (np.asarray(seeds, dtype=np.uint64) * np.uint64(salt)) >> np.uint64(40)
    return (mixed % np.uint64(1000)).astype(float) < share * 1000


def set_aside(seeds, share=0.2):
    """The training games a censored weight is chosen on: by seed as well, and by another
    hash than the games held out."""
    return held_out(seeds, share, salt=0xC2B2AE3D27D4EB4F)


def load(paths):
    corpus = Corpus()
    for path in paths:
        corpus.add_file(path)
    return corpus.freeze()


if __name__ == "__main__":
    import pickle
    import corpus as module       # so the pickle names this module, not __main__
    corpus = module.load(sys.argv[2:])
    with open(sys.argv[1], "wb") as handle:
        pickle.dump(corpus, handle, protocol=4)
    wins = {}
    for g in corpus.games:
        wins[(g["field"], g["victory"])] = wins.get((g["field"], g["victory"]), 0) + 1
    print(len(corpus.games), "games", len(corpus.sample["game"]), "samples", sorted(wins.items()))
    for regime in REGIME_ROAD:
        sid, x, y, obs, game = corpus.regime(regime)
        print(f"  {regime:15s} rows={len(sid):7d} winners' rows={int(obs.sum()):6d} games with a winner here={len(set(game[obs]))}")
