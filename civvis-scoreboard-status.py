#!/usr/bin/env python3
"""One line per T11 game on this host: lane, kind, last turn, how it ended."""
import json, re, glob, os
R = os.path.expanduser("~/civvis-civ6-runs/control")
games = {}
for d in sorted(glob.glob(R + "/civvis-t1[12]-2026*")):
    base = re.sub(r"-cont\d+$", "", os.path.basename(d))
    games.setdefault(base, []).append(d)
for base, segs in games.items():
    last = segs[-1]
    try: s = json.load(open(last + "/summary.json"))
    except Exception: s = {}
    seat = {}
    try:
        for line in open(segs[0] + "/events.jsonl"):
            if '"kind": "seat"' in line:
                seat = json.loads(line); break
    except Exception: pass
    off = [k[:4] for k, v in (seat.get("victories") or {}).items() if not v]
    o = s.get("outcome") or {}
    end = (("WON " if o.get("won") else "lost:") + str(o.get("victory_type", "")).replace("VICTORY_", "")) if o else (s.get("reason") or "playing")
    print(f"{base[11:]} {str(s.get('victory_target') or '?'):10} {seat.get('size','?')[8:]:5} off={','.join(off) or '-':14} t{s.get('last_turn') or '?':>3} segs={len(segs)} {end}")
