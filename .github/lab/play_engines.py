"""play_engines.py DIR ROSTER:SEED:TOPOLOGY ..: the same games on every engine in DIR, base first."""
import json, pathlib, subprocess, sys

root = pathlib.Path(sys.argv[1])
names = sorted((d.name for d in root.iterdir()), key=lambda n: (n != "base", n))
bad = 0
for game in sys.argv[2:]:
    roster, seed, topology = game.split(":")
    seen = {}
    for turn in (names, names[::-1]):  # there and back, so a drifting machine favours none
        for name in turn:
            wasm = next((root / name).rglob("civvis.wasm"))
            play = ["node", "--wasm-sync-tier-up", ".github/lab/play.mjs", str(wasm), seed, roster, "2", "251", topology]
            ran = subprocess.run(play, capture_output=True, text=True)
            if ran.returncode:
                sys.exit(f"{name} {game}: {ran.stderr[-2000:]}")
            seen.setdefault(name, []).append(json.loads(ran.stdout))
    base = seen["base"]
    for name in names:
        plays = seen[name]
        same = all((p["frames"], p["save"]) == (base[0]["frames"], base[0]["save"]) for p in plays)
        bad += not same
        late, was = (sum(p["late"] for p in x) for x in (plays, base))
        early, before = (sum(p["early"] for p in x) for x in (plays, base))
        print(f"{game} t{plays[0]['turn']} {plays[0]['victory']} {name}: {'same' if same else 'DIFFERENT GAME'}"
              f" late {late / 2:.0f}ms {100 * (late / was - 1) if was else 0:+.2f}% early {100 * (early / before - 1):+.2f}%", flush=True)
sys.exit(bool(bad))
