#!/usr/bin/env python3
"""Where our seat falls behind: medians over this host's finished T11 games of
our value / best rival's at turns 50, 100, 150 (cities, science, culture,
techs, military, score), plus how the games ended."""
import json, re, glob, os, statistics as st, collections, sys
R = os.path.expanduser("~/civvis-civ6-runs/control")
games = collections.OrderedDict()
for d in sorted(glob.glob(R + "/civvis-t11-2026121*")):
    games.setdefault(re.sub(r"-cont\d+$", "", os.path.basename(d)), []).append(d)
def n(v):
    if isinstance(v, (list, dict)): return len(v)
    try: return float(v)
    except Exception: return None
TURNS = (50, 100, 150); KEYS = ("cities", "science", "culture", "techs", "military", "score")
ratios = {(t, k): [] for t in TURNS for k in KEYS}
ends = collections.Counter(); diff_filter = sys.argv[1] if len(sys.argv) > 1 else "DEITY"
for base, segs in games.items():
    try: s = json.load(open(segs[-1] + "/summary.json"))
    except Exception: continue
    o = s.get("outcome") or {}
    if not o or diff_filter not in str(s.get("difficulty")): continue
    ends[(s.get("victory_target"), o.get("victory_type"), o.get("turn"))] += 0
    ends[o.get("victory_type")] += 1
    seen = set()
    for seg in segs:
        for line in open(seg + "/events.jsonl"):
            if '"kind": "state"' not in line: continue
            e = json.loads(line); t = e.get("turn")
            for T in TURNS:
                if T in seen or t is None or t < T: continue
                seen.add(T)
                rv = [r for r in e.get("rivals") or [] if isinstance(r, dict)]
                for k in KEYS:
                    ours = n(e.get(k)); best = max([x for x in (n(r.get(k)) for r in rv) if x is not None] or [0])
                    if ours is not None and best: ratios[(T, k)].append(ours / best)
print("ends:", {k: v for k, v in ends.items() if not isinstance(k, tuple)})
print("turn " + " ".join(f"{k:>9}" for k in KEYS))
for T in TURNS:
    row = [st.median(ratios[(T, k)]) if ratios[(T, k)] else float('nan') for k in KEYS]
    print(f"{T:>4} " + " ".join(f"{x:9.2f}" for x in row), f"(n={len(ratios[(T,'score')])})")
