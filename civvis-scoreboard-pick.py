#!/usr/bin/env python3
"""Phase 2 of the scoreboard conductor (operator goal 2026-12-09): pick the
next game's cell from the live Home non-cheating scoreboard.

Prints one queue line, `lane kind DIFFICULTY_<level>` (see LEVEL): the playable cell
(the six live-seatable agents x the four columns) with the widest margin,
an empty cell (no figure on the site, no finished game here since the site
was built) counting as the widest. Games finished on this host after the
site's build time shrink a cell's margin as sqrt((n+1)/(n+1+new)), so the
picker does not keep dealing a cell the site has not caught up on.
Home is fetched at most once an hour (hotspot): ~/.civvis-home-cache.html.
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


def local_finished(since):
    games = {}
    for d in sorted(glob.glob(RUNS + "/civvis-t11-2026*")):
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
        v = seat.get("victories") or {}
        kind = ("duel" if seat.get("size") == "MAPSIZE_DUEL" else
                "c6ndr" if not v.get("religious", True) else
                "c6nd" if not v.get("diplomatic", True) else "c6")
        key = (s.get("victory_target"), kind)
        count[key] = count.get(key, 0) + 1
    return count


def main():
    d = home()
    since = min(c["to"] for c in d["columns"])
    new = local_finished(since)
    # The game that has just launched plays the last deal and has no outcome
    # yet: count it, or an empty cell is dealt twice in a row.
    try:
        last = open(os.path.expanduser("~/civvis-scoreboard-dealt.txt")).read().split("\n")
        playing = [l for l in last if "->" in l][-1].split("->", 1)[1].split()
        new[(playing[0], playing[1])] = new.get((playing[0], playing[1]), 0) + 1
    except (OSError, IndexError):
        pass
    best = None
    for r in d["rows"]:
        lane = LANE.get(r.get("id"))
        if r.get("kind") != "agent" or not lane:
            continue
        for col, kind in KIND.items():
            e = (r.get("elo") or {}).get(col)
            n = e["games"] if e else 0
            margin = max(e["margin"], 450) if e and e.get("bound") else (e["margin"] if e else 2000)
            k = new.get((lane, kind), 0)
            empty = not e and not k
            if not e and k:
                # Empty on the site only because it has not been rebuilt
                # since this host played the cell: a one-game cell's margin.
                margin, k = 480, k - 1
            eff = margin * math.sqrt((n + 1) / (n + 1 + k))
            # Every empty cell before any uncertainty work; among the empty
            # ones, the agent's own victory switched on first.
            rank = (1 if empty else 0, 0 if (lane, kind) in OWN_OFF else 1, eff)
            if best is None or rank > best[0]:
                best = (rank, lane, kind, n, k, margin, level_for(d, e, col))
    _, lane, kind, n, k, margin, level = best
    print(f"{lane} {kind} {level}")
    print(f"picked {lane} {kind} at {level}: site n={n} margin={margin} local_new={k}", file=sys.stderr)


if __name__ == "__main__":
    main()
