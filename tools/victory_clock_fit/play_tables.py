#!/usr/bin/env python3
"""Play the site's pool at tables of many shapes, for the fit to read every table by.

    play_tables.py draw BIN OUTDIR FIRST LAST GAMES
    play_tables.py shape BIN OUT SEED GAMES SEATS SPEED DIFFICULTY [MAP [VICTORIES]]

BIN is a build's `clock_export` (`--features developer-tools`). `draw` plays batches FIRST to
LAST-1 of a random draw of shapes, GAMES of each at once, one file a batch. A batch's shape is
drawn from the batch's own number and its seeds follow from it, so a run can be stopped
anywhere, taken up again, or split between two runs, and stays a fair sample of the draw.
`shape` plays one named shape, for a size, a speed or a difficulty the draw left short.
"""
import os
import random
import subprocess
import sys

# How often each value is drawn. Six seats, Online and Prince are the stock table, which has
# its thousands of games already.
SEATS = {2: 8, 3: 6, 4: 12, 5: 6, 6: 6, 7: 5, 8: 12, 9: 3, 10: 6, 11: 2, 12: 5}
SPEEDS = {"online": 30, "quick": 20, "standard": 25, "epic": 15, "marathon": 10}
LEVELS = {"settler": 6, "chieftain": 6, "warlord": 10, "prince": 22, "king": 14, "emperor": 14,
          "immortal": 12, "deity": 16}
MAPS = {"continents": 50, "pangaea": 18, "islands": 12, "small_continents": 8, "fjords": 4,
        "inland_sea": 4, "lakes": 4}
VICTORIES = {"": 80, "science,culture,religious,domination,score": 10,
             "science,culture,domination,score": 10}
# The turns between two readings of a game: about fifty readings at every speed.
EVERY = {"online": 5, "quick": 7, "standard": 10, "epic": 15, "marathon": 30}
FIRST_SEED = 20261223000000


def drawn(batch):
    """The shape of one batch of the draw."""
    rng = random.Random(7_000_003 * batch + 11)

    def draw(table):
        return rng.choices(list(table), weights=list(table.values()))[0]

    return {"players": draw(SEATS), "speed": draw(SPEEDS), "difficulty": draw(LEVELS),
            "map": draw(MAPS), "victories": draw(VICTORIES)}


def command(binary, shape, seed, games):
    out = [binary, "--field", "site", "--games", str(games), "--jobs", str(games),
           "--players", str(shape["players"]), "--speed", shape["speed"],
           "--difficulty", shape["difficulty"], "--map", shape["map"],
           "--every", str(EVERY[shape["speed"]]), "--start-seed", str(seed)]
    if shape["victories"]:
        out += ["--victories", shape["victories"]]
    return out


def play(binary, shape, seed, games, out):
    """One batch into `out`, which is there only once the whole batch is."""
    if os.path.exists(out):
        return
    with open(out + ".part", "w") as handle:
        code = subprocess.run(command(binary, shape, seed, games), stdout=handle).returncode
    if code:
        raise SystemExit(f"{out}: clock_export left with {code}")
    os.rename(out + ".part", out)


def main():
    if len(sys.argv) < 7 or sys.argv[1] not in ("draw", "shape"):
        raise SystemExit(__doc__)
    binary = sys.argv[2]
    if sys.argv[1] == "draw":
        outdir, first, last, games = sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), int(sys.argv[6])
        os.makedirs(outdir, exist_ok=True)
        for batch in range(first, last):
            play(binary, drawn(batch), FIRST_SEED + 100 * batch, games,
                 os.path.join(outdir, f"b{batch:04d}.jsonl"))
        return
    out, seed, games, seats, speed, level = sys.argv[3:9]
    shape = {"players": int(seats), "speed": speed, "difficulty": level,
             "map": sys.argv[9] if len(sys.argv) > 9 else "continents",
             "victories": sys.argv[10] if len(sys.argv) > 10 else ""}
    play(binary, shape, int(seed), int(games), out)


if __name__ == "__main__":
    main()
