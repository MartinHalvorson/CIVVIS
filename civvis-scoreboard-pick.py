#!/usr/bin/env python3
"""Phase 2 of the scoreboard conductor (operator goal 2026-12-09): pick the
next game's cell from the live Home non-cheating scoreboard.

Prints one queue line, `lane kind DIFFICULTY_<level> [rival-mod]` (see LEVEL): the playable cell
(the six live-seatable agents x the four columns) with the widest margin,
an empty cell (no figure on the site, no finished game here since the site
was built) counting as the widest. Games finished on this host after the
site's build time shrink a cell's margin as sqrt((n+1)/(n+1+new)), so the
picker does not keep dealing a cell the site has not caught up on.
Home is fetched at most once an hour (hotspot): ~/.civvis-home-cache.html.

Operator 2026-12-11 (relayed by session civvis-4e): "work to fill in all
possible values, then reducing the margin of err across the board". So the
rival-mod rows (kind "mod": RHAI, Real Strategy, AI+ at Lv 4-8) are cells too,
for every mod fetched into ~/civvis-civ6-rival-mods/<id>: dealt at the row's
level, rivals on that mod (CIVVIS_SEAT_RIVAL_MODS), seated by the agent rated
most tightly in that column (the anchor). Empty cells of both kinds first.
"""
import glob, json, math, os, re, subprocess, sys, time

CACHE = os.path.expanduser("~/.civvis-home-cache.html")
RUNS = os.path.expanduser("~/civvis-civ6-runs/control")
LANE = {"jack": "civvis", "siege": "domination", "moonshot": "science",
        "tourist": "culture", "holy": "religious", "swing": "diplomatic"}
KIND = {"continents6": "c6", "continents6_no_diplo": "c6nd",
        "continents6_no_diplo_religion": "c6ndr", "pangaea2_domination": "duel"}
# A lane whose own victory is off in a column is still a cell to fill (empty
# cells come first), but after every empty cell the agent can win its own way.
OWN_OFF = {("diplomatic", "c6nd"), ("diplomatic", "c6ndr"), ("diplomatic", "duel"),
           ("religious", "c6ndr"), ("religious", "duel"), ("science", "duel"),
           ("culture", "duel")}
# The Firaxis level each game is dealt at (operator goal: play each game to
# drop the uncertainty). 21 Lv 8 losses moved TouristTrap's 6P cell only from
# ±480 to ±424 (12-11): an all-loss cell is an upper bound and more losses
# hardly narrow it. A game says most against a level rated near the cell, so
# deal the level whose rating in that column is nearest the cell's estimate
# (a bounded one included: its figure sits at the bound), and Lv 6 for a cell
# with no figure. Lv 8 wins are still recorded whenever Lv 8 is dealt.
LEVEL = {"4": "DIFFICULTY_PRINCE", "5": "DIFFICULTY_KING", "6": "DIFFICULTY_EMPEROR",
         "7": "DIFFICULTY_IMMORTAL", "8": "DIFFICULTY_DEITY"}


def level_for(d, cell, col):
    if not cell:
        return LEVEL["6"]
    rated = [(abs(((r.get("elo") or {}).get(col) or {}).get("elo", 1e9) - cell["elo"]), str(r["level"]))
             for r in d["rows"] if r.get("kind") == "level" and str(r.get("level")) in LEVEL]
    return LEVEL[min(rated)[1]] if rated else LEVEL["6"]


def home():
    if not os.path.exists(CACHE) or time.time() - os.path.getmtime(CACHE) > 3600:
        subprocess.run(["curl", "-sL", "--compressed", "--max-time", "60",
                        "https://www.civvis.ai/home", "-o", CACHE + ".new"], check=False)
        if os.path.getsize(CACHE + ".new") if os.path.exists(CACHE + ".new") else 0:
            os.replace(CACHE + ".new", CACHE)
    t = open(CACHE, encoding="utf-8", errors="ignore").read()
    d, _ = json.JSONDecoder().raw_decode(t[t.find('{"columns":[{"key":"continents6"'):])
    return d


DIFF_LEVEL = {v: k for k, v in LEVEL.items()}
MODS_DIR = os.path.expanduser("~/civvis-civ6-rival-mods")


def kind_of(seat):
    v = seat.get("victories") or {}
    return ("duel" if seat.get("size") == "MAPSIZE_DUEL" else
            "c6ndr" if not v.get("religious", True) else
            "c6nd" if not v.get("diplomatic", True) else "c6")


def local_finished(since):
    """Games finished here since the site's build: ("agent", lane, kind) for
    every game, plus ("mod", id, level, kind) for a game against a rival mod."""
    games = {}
    for d in sorted(glob.glob(RUNS + "/civvis-t1[12]-2026*")):
        games.setdefault(re.sub(r"-cont\d+$", "", os.path.basename(d)), []).append(d)
    count = {}
    for segs in games.values():
        try:
            s = json.load(open(segs[-1] + "/summary.json"))
        except Exception:
            continue
        if not s.get("outcome") or (s.get("finished_utc") or "") <= since:
            continue
        seat = {}
        for line in open(segs[0] + "/events.jsonl"):
            if '"kind": "seat"' in line:
                seat = json.loads(line); break
        kind = kind_of(seat)
        keys = [("agent", s.get("victory_target"), kind)]
        level = DIFF_LEVEL.get(s.get("difficulty"))
        for mod in s.get("rival_mods") or []:
            keys.append(("mod", mod if isinstance(mod, str) else mod.get("name"), level, kind))
        for key in keys:
            count[key] = count.get(key, 0) + 1
    return count


def cell_rank(e, k, own_off=False):
    """(rank, n, margin) of one cell: empty first, then the widest margin,
    shrunk by the games finished here that the site has not seen yet."""
    n = e["games"] if e else 0
    margin = max(e["margin"], 450) if e and e.get("bound") else (e["margin"] if e else 2000)
    empty = not e and not k
    if not e and k:
        # Empty on the site only because it has not been rebuilt since this
        # host played the cell: a one-game cell's margin.
        margin, k = 480, k - 1
    eff = margin * math.sqrt((n + 1) / (n + 1 + k))
    return (1 if empty else 0, 0 if own_off else 1, eff), n, margin


def main():
    d = home()
    since = min(c["to"] for c in d["columns"])
    new = local_finished(since)
    # The game that has just launched plays the last deal and has no outcome
    # yet: count it, or an empty cell is dealt twice in a row.
    try:
        rows = open(os.path.expanduser("~/civvis-scoreboard-dealt.txt")).read().split("\n")
        f = [l for l in rows if "->" in l][-1].split("->", 1)[1].split()
        for key in [("agent", f[0], f[1])] + ([("mod", f[3], DIFF_LEVEL.get(f[2]), f[1])]
                                               if len(f) > 3 and f[3] != "(manual)" else []):
            new[key] = new.get(key, 0) + 1
    except (OSError, IndexError):
        pass
    best = None
    anchor = {}
    for r in d["rows"]:
        lane = LANE.get(r.get("id"))
        if r.get("kind") != "agent" or not lane:
            continue
        for col, kind in KIND.items():
            e = (r.get("elo") or {}).get(col)
            if e and not e.get("bound") and (col not in anchor or e["margin"] < anchor[col][1]):
                anchor[col] = (lane, e["margin"])
            rank, n, margin = cell_rank(e, new.get(("agent", lane, kind), 0),
                                        (lane, kind) in OWN_OFF)
            cand = (rank, f"{lane} {kind} {level_for(d, e, col)}", n, margin)
            if best is None or cand[0] > best[0]:
                best = cand
    for r in d["rows"]:
        mod, level = r.get("id"), str(r.get("level"))
        if r.get("kind") != "mod" or level not in LEVEL or not os.path.isdir(os.path.join(MODS_DIR, mod)):
            continue
        for col, kind in KIND.items():
            if col not in anchor:
                continue
            e = (r.get("elo") or {}).get(col)
            rank, n, margin = cell_rank(e, new.get(("mod", mod, level, kind), 0))
            cand = (rank, f"{anchor[col][0]} {kind} {LEVEL[level]} {mod}", n, margin)
            if cand[0] > best[0]:
                best = cand
    rank, line, n, margin = best
    print(line)
    print(f"picked {line}: site n={n} margin={margin} rank={rank[0]},{rank[1]},{rank[2]:.0f}", file=sys.stderr)


if __name__ == "__main__":
    main()
