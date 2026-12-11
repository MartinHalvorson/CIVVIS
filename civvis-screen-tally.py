#!/usr/bin/env python3
"""Local tally of the live screen: this host's finished games since the screen
began (default: when ~/.civvis-live-screen-gene last changed; argv[1] = a
stamp like 20261211T041600Z overrides), by arm (re-derived from the tag)."""
import json, glob, os, re, sys, statistics as st
sys.path.insert(0, os.path.expanduser("~/CIVVIS/tools"))
import civ6_civvis_climb as c
GENE = open(os.path.expanduser("~/.civvis-live-screen-gene")).read().strip()
R = os.path.expanduser("~/civvis-civ6-runs/control")
# Default: games launched after the screen file last changed (a new gene).
import time
SINCE = sys.argv[1] if len(sys.argv) > 1 else time.strftime(
    "%Y%m%dT%H%M%SZ", time.gmtime(os.path.getmtime(os.path.expanduser("~/.civvis-live-screen-gene"))))
games = {}
for d in sorted(glob.glob(R + "/civvis-t1[12]-2026121*")):
    games.setdefault(re.sub(r"-cont\d+$", "", os.path.basename(d)), []).append(d)
arms = {"on": [], "off": []}
for stem, segs in games.items():
    if stem.split("-", 2)[2] < SINCE:
        continue
    try:
        s = json.load(open(segs[-1] + "/summary.json"))
    except Exception:
        continue
    o = s.get("outcome") or {}
    if not o:
        continue
    if s.get("screen_gene") and s.get("screen_gene") != GENE:
        continue
    arm = s.get("screen_arm") or c.screen_arm(stem, GENE, s.get("difficulty") or "", s.get("victory_target") or "")
    ratio = (o.get("score") or 0) / max(1, s.get("rival_best") or 1)
    arms[arm].append((bool(o.get("won")), ratio, o.get("turn"), bool(s.get("rival_mods"))))
# Both arms are dealt at random, so mod games (rival AI mods) are a fair A/B;
# the vanilla line is the subset #6959 keeps in the Elo win rates.
for arm, rows in list(arms.items()):
    arms[arm + " (vanilla)"] = [r for r in rows if not r[3]]
for arm, rows in arms.items():
    if rows:
        print(f"{GENE} {arm}: n={len(rows)} won={sum(r[0] for r in rows)} "
              f"score/leader median={st.median(r[1] for r in rows):.2f} end turn median={st.median(r[2] or 0 for r in rows)}")
    else:
        print(f"{GENE} {arm}: n=0")
