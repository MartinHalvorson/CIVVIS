"""Read `clock_export` games (schema civvis-clock-v2) into arrays a clock can be fitted on.

One *sample* is one seat on one sampled turn of one game. For every sample the corpus keeps the
clocks the engine published that turn, and for every regime (`Regime::name` in
`src/ai/advanced/victory_portfolio/learned_clock.rs`) the samples that had readings in it and the
readings themselves, exactly as the engine computed them.
"""
import json
import math
import sys
import zlib

import numpy as np

ROADS = ["science", "culture", "religious", "diplomatic", "domination", "score"]
ROAD = {name: index for index, name in enumerate(ROADS)}
REGIME_ROAD = {
    "science_flight": "science", "science_build": "science", "culture": "culture",
    "religion": "religious", "religion_open": "religious",
    "diplomacy": "diplomatic", "diplomacy_open": "diplomatic",
    "domination": "domination",
    "science_unseen": "science",
    "science_unmet": "science",
}
# The speed every clock is fitted at; see FITTED_TURN_LIMIT in learned_clock.rs.
FITTED_TURN_LIMIT = 250.0
LOG_OFFSET = 3.0
# The table's shape, read last in every regime: the majors dealt, the game's turn limit
# against the fitted speed's (as a logarithm) and the difficulty's rung. `TABLE_READINGS` and
# `Seat::read` in learned_clock.rs.
SHAPE = ["seats", "pace", "level"]
# And after the shape, the game's setup where a player can set it otherwise and how far the
# seat is in what that asks of it: the era the game began in, how many sizes larger its map is
# than its majors are dealt, the victory types a winner needs past one, the allies on the
# seat's team, and the victory types the seat has finished short of winning.
# `SETUP_READINGS` and `setup` in learned_clock.rs. Every one is nought in a game set up as
# dealt.
SETUP = ["start_era", "map_size_step", "victories_past_one", "allies", "banked"]
LEVELS = ["settler", "chieftain", "warlord", "prince", "king", "emperor", "immortal", "deity"]
# The shape the first fit was made at and a first visit to the site opens on.
STOCK = (6, 250, "prince")


# The Domination road's readings (`domination_readings` in learned_clock.rs), for games a
# build exported before it read them: it wrote the road's parts, rounded to a tenth, and the
# readings are those parts on the clocks' scale.
DOMINATION = ["frac", "left", "cities", "score_share", "held", "remaining", "travel", "power",
              "edge", "power_share", "capture", "breach", "walls", "wars", "taken", "clock_flat",
              "alive"]
# The readings of a Science road read from no city of the seat's (`unseen_science` in
# learned_clock.rs), for games a build exported before it read them: they have no row of it.
UNSEEN = ["frac", "left", "cities_reported", "score_share", "science", "known", "science_growth",
          "done", "research_flat", "research_grown", "tree_flat", "tree_grown"]
# ... and of a rival a mirror has not met (`unmet_science`): the turn, and nothing of the rival.
UNMET = ["frac", "left"]
# `Game::standard_duration(20)` at each speed: the turns the planner allows a capital.
CAPITAL_TURNS = {"online": 14, "quick": 18, "standard": 20, "epic": 25, "marathon": 40}
MAX_CLOCK_TURNS = 10_000.0


def domination(shared, parts, speed, limit):
    """One seat's Domination readings from its exported parts; None where the engine reads
    none (no city to march from, no capital left to take)."""
    if shared[2] <= 0 or parts["remaining"] == 0:
        return None
    power, strongest = max(parts["power"], 0.0), max(parts["strongest"], 0.0)
    flat = parts["travel"] + parts["remaining"] * max(CAPITAL_TURNS[speed], 5)
    return list(shared) + [
        parts["held"] / max(parts["capitals"], 1), float(parts["remaining"]),
        math.log1p(parts["travel"]), math.log1p(power), math.log((power + 1) / (strongest + 1)),
        power / max(power + max(parts["rival_power"], 0.0), 1.0),
        float(parts["capture"]), float(parts["breach"]), float(parts["walls"]),
        float(parts["wars"]), math.log1p(max(parts["taken"], 0)),
        math.log(min(max(flat, 0.0), MAX_CLOCK_TURNS) / (limit / FITTED_TURN_LIMIT) + LOG_OFFSET),
        parts["alive"] / max(parts["majors"], 1),
    ]


HOST_ROADS = {"VICTORY_TECHNOLOGY": "science", "VICTORY_CULTURE": "culture",
              "VICTORY_RELIGIOUS": "religious", "VICTORY_DIPLOMATIC": "diplomatic",
              "VICTORY_CONQUEST": "domination", "VICTORY_SCORE": "score"}
HOST_SWITCHES = {"technology": "science", "culture": "culture", "religious": "religious",
                 "diplomatic": "diplomatic", "conquest": "domination", "score": "score"}


def hosted(game):
    """A finished game of Civilization VI, replayed turn by turn through the engine's mirror
    (`odds_export --replay`), as the same record a game the engine played itself is read
    from. Its pool is `host`: every seat but the first is one of the game's own rivals, seen
    through the figures the game publishes."""
    switches = game.get("victories") or {}
    return {
        "schema": "civvis-clock-v2", "field": "host", "seed": zlib.crc32(game["run"].encode()),
        "run": game["run"],
        "majors": list(range(game["players"])), "winners": game["winners"],
        "end_turn": game["end_turn"], "max_turns": game["max_turns"],
        "speed": game["speed"].replace("GAMESPEED_", "").lower(),
        "difficulty": game["difficulty"].replace("DIFFICULTY_", "").lower(),
        "victory": HOST_ROADS.get(game["victory"]),
        "victories": [road for key, road in HOST_SWITCHES.items() if switches.get(key, True)],
        "reading_names": game["reading_names"],
        "samples": [{"turn": sample["turn"], "seats": [seat["probe"] for seat in sample["seats"]]}
                    for sample in game["samples"]],
    }


# `setup::CIV6_MAP_SIZES`, smallest first.
MAP_SIZES = ["duel", "tiny", "small", "standard", "large", "huge", "massive", "enormous",
             "colossal", "ludicrous"]
# `GameSpeed::turn_limit`: the turn a game of each speed ends on by itself.
SPEED_LIMITS = {"online": 250, "quick": 330, "standard": 500, "epic": 750, "marathon": 1500}


def shape(seats, limit, difficulty):
    """A table's shape as the engine reads it for a clock."""
    return [float(seats), math.log(limit / FITTED_TURN_LIMIT), float(LEVELS.index(difficulty))]


class Corpus:
    def __init__(self, pulse=False):
        # Every seat's readings on every turn (`AdvancedAi::victory_clock_pulse`) are kept only
        # for the study that reads them: a Marathon game holds a megabyte of them.
        self.pulse = pulse
        self.games = []          # one dict a game
        self.names = None        # regime -> reading names
        self.sample = {k: [] for k in ("game", "seat", "turn", "end", "limit", "pace", "won", "alive")}
        self.published = []      # per sample: turns left by road, nan = no clock
        self.fitted = []         # per sample: the engine's own fitted clock, nan = none
        self.shown = []          # per sample: the clocks the exporting build would show; None
                                 # from a build that did not write them
        self.enabled = []        # per sample: road enabled in this game
        self.crowned = []        # per sample: the seat's score is the top of the table, every
                                 # living rival counted (`last_turn::tops_the_table`)
        self.done = []           # per sample: by road, the turn the seat finished it short of
                                 # winning (a game that asks more than one of its winner); -1
        self.rows = {name: {"sample": [], "x": []} for name in REGIME_ROAD}
        # What a regime is taught from besides: its readings of a seat that another regime of
        # the same road is read by (a probe's `taught`). A fit learns from these rows and
        # gives none of them a clock.
        self.taught = {name: {"sample": [], "x": []} for name in REGIME_ROAD}
        self.unread = 0          # mirrored games left out for having no reading at all

    def add_file(self, path):
        # A replay writes each game as it finishes, several at a time, so the order of its
        # lines is the order of that run. Mirrored games are read in the order of their
        # names instead: the same games make the same record however they were replayed.
        mirrored = []
        with open(path) as handle:
            for line in handle:
                line = line.strip()
                if not line:
                    continue
                try:
                    game = json.loads(line)
                except json.JSONDecodeError:
                    continue            # a game cut short by a stopped export
                if game.get("source") == "host-replay":
                    mirrored.append(game)
                else:
                    self.add_game(game)
        for game in sorted(mirrored, key=lambda game: str(game.get("run", ""))):
            self.add_game(game)

    def add_game(self, game):
        # A mirrored game is read as one set up as dealt, whatever its board: no fit reads a
        # mirror's setup, and its header does not hold one.
        mirrored = game.get("schema") == "civvis-odds-v1" and game.get("source") == "host-replay"
        if mirrored and not game.get("samples"):
            # A game of Civilization VI none of our seats sat in is recorded without its
            # boards: the mirror has nothing to replay and the standings nothing to show. It
            # is no game of the corpus, or every count of games would be padded with it.
            self.unread += 1
            return
        if mirrored:
            game = hosted(game)
        if game.get("schema") != "civvis-clock-v2":
            raise SystemExit(f"unexpected schema {game.get('schema')!r}")
        # A build from before the shape was a reading left it out: it is the same for every
        # row of a game and is in the game's own header, so it is added here.
        names = game["reading_names"]
        # A build from before the setup was a reading left that out too: the game's header
        # has all of it but the roads a seat has banked, which only a game that asks more
        # than one victory of its winner can have.
        setupless = not all(regime[-len(SETUP):] == SETUP for regime in names.values())
        if not setupless:
            names = {regime: listed[:-len(SETUP)] for regime, listed in names.items()}
        elif (game.get("required_victories") or 1) > 1:
            raise SystemExit("a game that asks more than one victory of its winner, exported "
                             "before the roads a seat had banked were read")
        shapeless = not all(regime[-len(SHAPE):] == SHAPE for regime in names.values())
        if shapeless:
            names = {regime: listed + SHAPE for regime, listed in names.items()}
        # ... and one from before the Domination road was read wrote its parts instead.
        marchless = "domination" not in names
        if marchless:
            names = dict(names, domination=DOMINATION + SHAPE)
        # ... and one from before a Science road was read without a city of the seat's on
        # the board has no row of that regime.
        if "science_unseen" not in names:
            names = dict(names, science_unseen=UNSEEN + SHAPE)
        # ... and one from before a rival not met was read at all has no row of that one.
        if "science_unmet" not in names:
            names = dict(names, science_unmet=UNMET + SHAPE)
        names = {regime: listed + SETUP for regime, listed in names.items()}
        if self.names is None:
            self.names = names
        elif self.names != names:
            raise SystemExit("games exported by different builds: the readings differ")
        index = len(self.games)
        majors = game["majors"]
        winners = set(game["winners"] or [])
        # A team wins together: the seat whose road it was is the one whose clock is scored.
        if game.get("teams") and game.get("winner") is not None:
            winners = {game["winner"]}
        end, limit = game["end_turn"], game["max_turns"]
        # The engine reads a game on its speed's own clock, whatever turn limit it was given.
        pace = SPEED_LIMITS[game["speed"]]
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
        off = [road for road in ROADS if road not in game["victories"]]
        self.games.append({
            "seed": game["seed"], "field": field, "end": end, "limit": limit,
            "victory": game["victory"], "players": len(majors), "speed": game["speed"],
            "difficulty": game["difficulty"], "map": game.get("map", "continents"),
            "pool": game["field"], "off": "-".join(off) or "none",
            "pace": pace,
            # A setup of the player's own (`clock_export --start-era`, `--map-size`): the era
            # the game began in, and how many sizes larger its map is than the size its
            # majors are dealt (fewer than none for a smaller one). A build from before the
            # options wrote neither.
            "era": game.get("start_era", 0),
            "size": (MAP_SIZES.index(game["map_size"]) - MAP_SIZES.index(game["dealt_size"])
                     if game.get("map_size") else 0),
            # The setup's other rules (`clock_export --mercy-rule`, `--required-victories`,
            # `--teams`): whether the Mercy Rule could end the game, how many victory types
            # a winner needs, and how many teams the majors were dealt into (none: 0).
            "mercy": bool(game.get("mercy_rule")),
            "need": int(game.get("required_victories") or 1),
            "teams": int(game.get("teams") or 0),
        })
        if self.pulse:
            self.games[-1]["pulse"] = np.array(game["pulse"], dtype=np.float32)
        table = shape(len(majors), pace, game["difficulty"])
        made = self.games[-1]
        # The setup as a seat reads it (`setup` in learned_clock.rs). The seats are dealt
        # round the teams in turn: a seat's allies are the other seats of its turn, as many
        # for every seat where the teams divide the table, and one more for the first teams
        # where they do not.
        teams = made["teams"]
        allies = [float(sum(other % teams == seat % teams for other in range(len(majors))) - 1)
                  if teams else 0.0 for seat in range(len(majors))]
        dealt = [float(made["era"]), float(made["size"]), float(made["need"] - 1)]
        # The turn each seat finished a road short of winning; the road the game was won by
        # is the winner's own end, not one of these.
        banked = np.full((len(majors), len(ROADS)), -1)
        for pid, roads in (game.get("banked_on") or {}).items():
            for road, turn in roads.items():
                if road in ROAD and not (int(pid) == game.get("winner") and road == game["victory"]):
                    banked[majors.index(int(pid)), ROAD[road]] = turn
        for sample in game["samples"]:
            turn = sample["turn"]
            for seat, probe in enumerate(sample["seats"]):
                setup = dealt + [allies[seat], 0.0]
                sid = len(self.sample["game"])
                self.sample["game"].append(index)
                self.sample["seat"].append(seat)
                self.sample["turn"].append(turn)
                self.sample["end"].append(end)
                self.sample["limit"].append(limit)
                self.sample["pace"].append(pace)
                self.sample["won"].append(majors[seat] in winners)
                self.sample["alive"].append(bool(probe["alive"]))
                self.enabled.append(enabled)
                # The top score of the table: the seat's own against the best of every
                # living rival's. A build from before the probe wrote the two is read by
                # the forecaster's own Score clock, which the top score has once it has
                # met every rival.
                standing = probe.get("score")
                top = (standing[0] >= max(standing[1], 1) if standing else
                       any(road == "score" and remaining is not None
                           for road, remaining, _ in probe["published"]))
                self.crowned.append(bool(probe["alive"]) and bool(top))
                self.done.append(banked[seat])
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
                if "shown" in probe:
                    clocks = np.full(len(ROADS), np.nan)
                    for road, remaining in probe["shown"]:
                        if remaining is not None:
                            clocks[ROAD[road]] = remaining
                    self.shown.append(clocks)
                else:
                    self.shown.append(None)
                def whole(values):
                    """A regime's readings with the table's shape and the setup at their end."""
                    if shapeless:
                        values = values + table
                    if setupless:
                        return values + setup
                    if mirrored:
                        return values[:-len(SETUP)] + setup
                    if values[-len(SETUP):-1] != setup[:-1]:
                        raise SystemExit(f"seed {game['seed']}: the setup the build read is not "
                                         f"its header's: {values[-len(SETUP):]} for {setup}")
                    return values

                for regime, values in probe["readings"]:
                    self.rows[regime]["sample"].append(sid)
                    self.rows[regime]["x"].append(whole(values))
                # A mirror reads a rival's Science road from the figures the game reports of
                # it until it has found a city of the rival's that could launch. The same
                # figures are read of every seat, and the regime learns from all of them. A
                # board of the engine's own games shows every seat's cities: a seat there
                # with no city to launch from is another seat, and teaches nothing.
                if mirrored:
                    for regime, values in probe.get("taught", ()):
                        self.taught[regime]["sample"].append(sid)
                        self.taught[regime]["x"].append(whole(values))
                if marchless:
                    shared = next(values[:4] for regime, values in probe["readings"]
                                  if regime.startswith("diplomacy"))
                    values = domination(shared, probe["domination"], game["speed"], pace)
                    if values is not None:
                        self.rows["domination"]["sample"].append(sid)
                        self.rows["domination"]["x"].append(values + table + setup)

    def freeze(self):
        for key, values in self.sample.items():
            self.sample[key] = np.array(values)
        self.published = np.array(self.published)
        self.fitted = np.array(self.fitted)
        self.shown = None if any(row is None for row in self.shown) else np.array(self.shown)
        self.enabled = np.array(self.enabled)
        self.crowned = np.array(self.crowned, dtype=bool)
        self.done = np.array(self.done).reshape(-1, len(ROADS))
        self.victory = np.array([ROAD.get(g["victory"], -1) for g in self.games])
        self.field = np.array([g["field"] for g in self.games])
        self.seed = np.array([g["seed"] for g in self.games])
        self.pool = np.array([g["pool"] for g in self.games])
        self.stock = np.array([(g["players"], g["pace"], g["difficulty"]) == STOCK for g in self.games])
        # How many victory types a winner needs: one, but where the setup asks more.
        self.need = np.array([g["need"] for g in self.games])
        # A game given a turn limit of its own is not one the engine publishes a fit for.
        self.own_limit = np.array([g["limit"] != g["pace"] for g in self.games])
        # Nor is one begun in a later era or on another size of map.
        self.own_setup = np.array([g["era"] != 0 or g["size"] != 0 or g["mercy"] or g["need"] > 1
                                   or g["teams"] > 0 for g in self.games])
        for kind in (self.rows, self.taught):
            for regime, rows in kind.items():
                rows["sample"] = np.array(rows["sample"], dtype=int)
                width = len(self.names[regime])
                rows["x"] = np.array(rows["x"], dtype=float).reshape(-1, width)
        return self

    # --- what a fit needs -------------------------------------------------------------------
    def stretch(self, samples):
        return self.sample["pace"][samples] / FITTED_TURN_LIMIT

    def regime(self, regime):
        """Rows of one regime a clock can learn from: the seat alive, the game still on, the road
        enabled. Returns sample ids, readings, the target, whether the target was observed (the
        seat won by this road) and each row's game. The rows the regime is only taught from
        (`taught`) are among them, after the rows it gives a clock."""
        rows = self.rows[regime]
        taught = getattr(self, "taught", {}).get(regime)
        if taught is not None and len(taught["sample"]):
            rows = {"sample": np.concatenate([rows["sample"], taught["sample"]]),
                    "x": np.concatenate([rows["x"], taught["x"]])}
        sid = rows["sample"]
        road = ROAD[REGIME_ROAD[regime]]
        s = self.sample
        # A road its seat finished short of winning ended on that turn, and was won then.
        done = self.done[sid, road]
        keep = (s["alive"][sid] & (s["turn"][sid] < s["end"][sid]) & self.enabled[sid, road]
                & ((done < 0) | (s["turn"][sid] < done)))
        sid, x, done = sid[keep], rows["x"][keep], done[keep]
        left = (np.where(done >= 0, done, s["end"][sid]) - s["turn"][sid]) / self.stretch(sid)
        y = np.log(left + LOG_OFFSET)
        obs = (s["won"][sid] & (self.victory[s["game"][sid]] == road)) | (done >= 0)
        return sid, x, y, obs, s["game"][sid]


def fold(seeds, folds, salt=0x9E3779B97F4A7C15):
    """Which of `folds` parts each game falls in, by its seed, so that a game is in the same
    part however the corpus is assembled."""
    mixed = (np.asarray(seeds, dtype=np.uint64) * np.uint64(salt)) >> np.uint64(40)
    return (mixed % np.uint64(1000)).astype(int) * folds // 1000


def held_out(seeds, share=0.3, salt=0x9E3779B97F4A7C15):
    """Games held out of a fit, chosen by seed so that the same games stay out however the
    corpus is assembled."""
    mixed = (np.asarray(seeds, dtype=np.uint64) * np.uint64(salt)) >> np.uint64(40)
    return (mixed % np.uint64(1000)).astype(float) < share * 1000


def set_aside(seeds, share=0.2):
    """The training games a censored weight is chosen on: by seed as well, and by another
    hash than the games held out."""
    return held_out(seeds, share, salt=0xC2B2AE3D27D4EB4F)


def load(paths, pulse=False):
    corpus = Corpus(pulse)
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
