#!/usr/bin/env python3
"""The scoreboard conductor's picker (operator goal 2026-12-13: "pick games to
fill out all cells in our elo table, then pick games to reduce our highest
uncertainties ... until all uncertainties are below +-100").

Prints one queue line, `lane kind DIFFICULTY_<level> [rival-mod]`. The board is
rebuilt from the ledger (~/civvis-scoreboard-live.py, games minutes old, every
host's) and the game chosen on the site's own joint fit
(~/civvis-scoreboard-design.py): first an empty cell, then the game that takes
most off the cells above +-100 per minute of play. `--lv8` keeps to Lv 8 mod
cells of the columns whose wins are filmed, while that costs under half the
best gain. `--rank` prints the top 15. Anything failing hands over to the
earlier picker, which reads Home (~/civvis-scoreboard-pick-home.py)."""
import os, subprocess, sys
HOME = os.path.expanduser("~")
VENV = HOME + "/civvis-scoreboard-venv/bin/python"


def fallback(why):
    print(f"picker: {why}; using the Home picker", file=sys.stderr)
    os.execv("/usr/bin/env", ["env", "python3", HOME + "/civvis-scoreboard-pick-home.py", *sys.argv[1:]])


if __name__ == "__main__" and not os.environ.get("CIVVIS_PICK_INNER"):
    try:
        live = subprocess.run(["python3", HOME + "/civvis-scoreboard-live.py"], timeout=240,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, check=False)
        if live.returncode == 3:  # the live read lags the ledger (12-15): don't pick from it
            fallback(live.stderr.strip()[-200:])
        r = subprocess.run([VENV, __file__, *sys.argv[1:]], env={**os.environ, "CIVVIS_PICK_INNER": "1"},
                           capture_output=True, text=True, timeout=120)
    except Exception as exc:  # noqa: BLE001
        fallback(exc)
    if r.returncode or not r.stdout.strip():
        fallback(r.stderr.strip()[-200:] or "no line")
    sys.stderr.write(r.stderr); sys.stdout.write(r.stdout)
    sys.exit(0)

import importlib.util  # noqa: E402
spec = importlib.util.spec_from_file_location("design", HOME + "/civvis-scoreboard-design.py")
D = importlib.util.module_from_spec(spec); spec.loader.exec_module(D)
LANE = {"jack": "civvis", "siege": "domination", "moonshot": "science", "tourist": "culture",
        "holy": "religious", "swing": "diplomatic"}
AGENT = {v: k for k, v in LANE.items()}
DIFF = {4: "DIFFICULTY_PRINCE", 5: "DIFFICULTY_KING", 6: "DIFFICULTY_EMPEROR", 7: "DIFFICULTY_IMMORTAL", 8: "DIFFICULTY_DEITY"}
LEVEL = {v: k for k, v in DIFF.items()}
# Mean minutes of a game with its launch, by table and agent: 1,004 ledger games
# 12-03..12-13, each agent's mean shrunk to its table's by 15 games.
MINUTES = {"c6": {"jack": 13.3, "siege": 14.5, "moonshot": 12.9, "tourist": 11.9, "holy": 13.3, "swing": 14.1},
           "duel": {"jack": 10.4, "siege": 8.9, "moonshot": 8.9, "tourist": 9.5, "holy": 9.4, "swing": 8.9}}
MINUTES["c6nd"] = MINUTES["c6ndr"] = MINUTES["c6"]
VIDEO = ("c6nd", "c6ndr", "duel")


def line(c, a, r):
    mod = f" {r[1]}" if r[0] == "mod" else ""
    return f"{LANE[a[1]]} {c.kind} {DIFF[r[2] if r[0] == 'mod' else r[1]]}{mod}"


def pending(columns, games):
    """The last deals whose game the ledger does not hold. A dealt line is
    `TAG -> line`, written when TAG launched: the run after TAG plays it."""
    import glob, re
    stamp = lambda t: re.search(r"2026\d{4}T\d{6}Z|20\d{6}T\d{6}Z", t).group(0)  # noqa: E731
    roots = sorted({stamp(os.path.basename(d)) for d in glob.glob(HOME + "/civvis-civ6-runs/control/civvis-t1[12]-20*")
                    if not re.search(r"-cont\d+$", d)})
    known = {re.sub(r"[-:]", "", g["at"]) for g in games}
    try:
        lines = [l for l in open(HOME + "/civvis-scoreboard-dealt.txt").read().split("\n") if "->" in l][-3:]
    except OSError:
        return
    for text in lines:
        try:
            tag, deal = text.split("->", 1)
            f = deal.split()
            later = [x for x in roots if x > stamp(tag)]
            if later and later[0] in known:
                continue
            mod = f[3] if len(f) > 3 and f[3] in (*D.MODS, *D.MODS_AT_PRINCE) else None
            r = ("mod", mod, LEVEL[f[2]]) if mod else ("level", LEVEL[f[2]])
            yield columns[f[1]], ("agent", AGENT[f[0]], 0), r
        except (AttributeError, KeyError, IndexError):
            continue


def main():
    lv8, rank = "--lv8" in sys.argv, "--rank" in sys.argv
    games = D.load()
    columns = {D.KIND[t]: D.Column(t, games) for t in D.KIND}
    # Games dealt here that the ledger does not hold yet (the one being
    # played, and the one just finished: the conductor deals before it
    # publishes) are counted as played, or a cell is dealt twice in a row.
    for c, a, r in pending(columns, games):
        c.play(a, r); c.rated |= {a, r}
    cands = []
    for c in columns.values():
        for a, r in c.options:
            g = c.gain(a, r) / MINUTES[c.kind][a[1]]
            holes = [p for p in (a, r) if p not in c.rated and p != D.ANCHOR]
            video = r[0] == "mod" and r[2] == 8 and c.kind in VIDEO
            cands.append((len(holes), g, video, line(c, a, r), holes, c, a, r))
    cands.sort(key=lambda x: (-x[0], -x[1]))
    top = cands[0]
    if lv8 and not top[0]:
        best8 = max((x for x in cands if x[2]), key=lambda x: x[1], default=None)
        if best8 and best8[1] >= 0.5 * top[1]:
            top = best8
    if rank:
        for x in cands[:15]:
            print(f"{x[1]:9.1f}  holes {x[0]}  {x[3]}")
        worst = sorted(((m, k, p) for k, c in columns.items() for p, m in zip(c.players, c.margins())), key=lambda x: -x[0])
        over = sum(1 for m, *_ in worst if m >= 100)
        holes = sum(1 for k, c in columns.items() for p in c.players if p not in c.rated)
        print(f"cells {len(worst)}, empty {holes}, at or over 100: {over}; widest " +
              ", ".join(f"{k} {'-'.join(map(str, p[1:]))} ±{m:.0f}" for m, k, p in worst[:6]))
        return
    c, a, r = top[5:8]
    before = c.margins()
    print(top[3])
    c.play(a, r)
    after = c.margins()
    who = r if r != D.ANCHOR else a
    i = c.players.index(who)
    print(f"picked {top[3]}: " + (f"fills {top[4]}" if top[0] else f"gain {top[1]:.0f}/min") +
          f"; {'-'.join(map(str, who[1:]))} {c.kind} ±{before[i]:.0f} -> ±{after[i]:.0f}", file=sys.stderr)


main()
