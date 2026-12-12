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
        if not s.get("rival_mods") and level == "4":
            keys.append(("prince", s.get("victory_target"), kind))
        for key in keys:
            count[key] = count.get(key, 0) + 1
    return count


LN = math.log(10) / 400
Z = 1.96
# Operator 2026-12-12: "test the mods more (cheating and noncheating levels)
# and close down the rate of uncertainty to <100 pts for all variants of all
# mods". A mod cell's margin is its own and its anchor agent's (the agent that
# plays it) in quadrature, and the anchor's comes only from its games against
# Lv 4 Prince (the scale's zero). So two kinds of game narrow mod cells: one
# against the mod at the cell's level, and one against Firaxis Prince by the
# anchor, which narrows every mod cell of its column at once.
TARGET = 99.0
LEVELS = ["4", "5", "6", "7", "8"]
VIDEO_KINDS = ("c6nd", "c6ndr", "duel")  # Lv 8 wins there are Science/Culture/Domination/Score


def p_win(us, them, k):
    """Our one seat against k seats of a player rated `them`."""
    return 1 / (1 + k * 10 ** ((them - us) / 400))


def info(us, them, k):
    p = p_win(us, them, k)
    return p * (1 - p) * LN * LN


def cost(var, weight=1.0):
    """What a cell's variance costs: all of it above the target margin, a
    little below (narrowing goes on once every cell is under ±100)."""
    return weight * (max(0.0, var - (TARGET / Z) ** 2) + 0.05 * var)


def figure(e, guess, unseen, rated_against, k, floor=0.0):
    """(estimate, variance) of a cell: the site's, or a guess at 480 points
    for an empty one; games played here since the build narrow it."""
    est = e["elo"] if e else guess
    var = (e["margin"] / Z) ** 2 if e else (480 / Z) ** 2
    var = max(var - floor, 0.25 * var)
    if unseen:
        var = 1 / (1 / var + unseen * info(rated_against, est, k))
    return est, var


def main():
    lv8 = "--lv8" in sys.argv
    d = home()
    since = min(c["to"] for c in d["columns"])
    new = local_finished(since)
    # The game that has just launched plays the last deal and has no outcome
    # yet: count it, or an empty cell is dealt twice in a row.
    try:
        rows = open(os.path.expanduser("~/civvis-scoreboard-dealt.txt")).read().split("\n")
        f = [l for l in rows if "->" in l][-1].split("->", 1)[1].split()
        mod = f[3] if len(f) > 3 and f[3] != "(manual)" else None
        for key in [("agent", f[0], f[1])] + ([("mod", mod, DIFF_LEVEL.get(f[2]), f[1])] if mod else
                                               [("prince", f[0], f[1])] if f[2] == LEVEL["4"] else []):
            new[key] = new.get(key, 0) + 1
    except (OSError, IndexError):
        pass
    mods = sorted(m for m in os.listdir(MODS_DIR) if os.path.isdir(os.path.join(MODS_DIR, m)))
    empty, cands = [], []
    for col, kind in KIND.items():
        k = 1 if kind == "duel" else 5
        levels = {str(r.get("level")): ((r.get("elo") or {}).get(col) or {}).get("elo")
                  for r in d["rows"] if r.get("kind") == "level"}
        agents, anchor = {}, None
        for r in d["rows"]:
            lane = LANE.get(r.get("id"))
            if r.get("kind") != "agent" or not lane:
                continue
            e = (r.get("elo") or {}).get(col)
            agents[lane] = e
            if e and not e.get("bound") and (anchor is None or e["margin"] < anchor[2]):
                anchor = (lane, e["elo"], e["margin"])
            if not e and not new.get(("agent", lane, kind)) and not lv8:
                empty.append(((lane, kind) not in OWN_OFF, f"{lane} {kind} {LEVEL['6']}", "empty agent cell"))
        if anchor is None:
            continue
        lane, e_a, m_a = anchor
        var_a = (m_a / Z) ** 2
        if new.get(("prince", lane, kind)):
            var_a = 1 / (1 / var_a + new[("prince", lane, kind)] * info(e_a, 1000.0, k))
        cells = []
        for mod in mods:
            on = {str(r.get("level")): (r.get("elo") or {}).get(col)
                  for r in d["rows"] if r.get("kind") == "mod" and r.get("id") == mod}
            for level in LEVELS:
                unseen = new.get(("mod", mod, level, kind), 0)
                if not on.get(level) and not unseen and not (lv8 and (level != "8" or kind not in VIDEO_KINDS)):
                    empty.append((True, f"{lane} {kind} {LEVEL[level]} {mod}", "empty mod cell"))
                guess = levels.get(level) or 1000.0 + 120 * (int(level) - 4)
                est, own = figure(on.get(level), guess, unseen, e_a, k, floor=var_a)
                cells.append((mod, level, est, own))
        before = sum(cost(var_a + own) for *_, own in cells)
        for mod, level, est, own in cells:
            if lv8 and (level != "8" or kind not in VIDEO_KINDS):
                continue
            after = 1 / (1 / own + info(e_a, est, k))
            gain = cost(var_a + own) - cost(var_a + after)
            cands.append((gain, f"{lane} {kind} {LEVEL[level]} {mod}",
                          f"{mod} Lv {level} {kind}: ±{Z * math.sqrt(var_a + own):.0f} -> ±{Z * math.sqrt(var_a + after):.0f}"))
        if not lv8:
            var_p = 1 / (1 / var_a + info(e_a, 1000.0, k))
            gain = before - sum(cost(var_p + own) for *_, own in cells)
            cands.append((gain, f"{lane} {kind} {LEVEL['4']}",
                          f"anchor {lane} {kind} vs Prince: ±{Z * math.sqrt(var_a):.0f} -> ±{Z * math.sqrt(var_p):.0f} under {len(cells)} mod cells"))
            # The agents' own cells, at half weight (operator 12-12: mods first).
            for other, e in agents.items():
                if not e or other == lane:
                    continue
                at = level_for(d, e, col)
                var = (max(e["margin"], 450) if e.get("bound") else e["margin"]) / Z
                var = var * var
                unseen = new.get(("agent", other, kind), 0)
                them = levels.get(DIFF_LEVEL[at]) or 1000.0
                if unseen:
                    var = 1 / (1 / var + unseen * info(e["elo"], them, k))
                w = 0.25 if (other, kind) in OWN_OFF else 0.5
                after = 1 / (1 / var + info(e["elo"], them, k))
                cands.append((cost(var, w) - cost(after, w), f"{other} {kind} {at}",
                              f"agent {other} {kind}: ±{Z * math.sqrt(var):.0f} -> ±{Z * math.sqrt(after):.0f}"))
    if "--rank" in sys.argv:
        for gain, line, why in sorted(cands, reverse=True)[:15]:
            print(f"{gain:9.0f}  {line:45} {why}")
        return
    if empty:
        _, line, why = max(empty)
    else:
        gain, line, why = max(cands)
        why = f"{why} (gain {gain:.0f})"
    print(line)
    print(f"picked {line}: {why}", file=sys.stderr)


if __name__ == "__main__":
    main()
