"""play_engines.py DIR ROSTER:SEED:TOPOLOGY ..: the same games on every engine in DIR, base first.
A turn is the same work in every play, so its quickest play is its time: what a shared machine adds is left out."""
import json, pathlib, subprocess, sys

ROUNDS = 4
root = pathlib.Path(sys.argv[1])
names = sorted((d.name for d in root.iterdir()), key=lambda n: (n != "base", n))
bad = 0
for game in sys.argv[2:]:
    roster, seed, topology = game.split(":")
    seen = {}
    for turn in range(ROUNDS):
        for name in names[turn % len(names):] + names[:turn % len(names)]:
            wasm = next((root / name).rglob("civvis.wasm"))
            play = ["node", "--wasm-sync-tier-up", ".github/lab/play.mjs", str(wasm), seed, roster, "3", "251", topology]
            ran = subprocess.run(play, capture_output=True, text=True)
            if ran.returncode:
                sys.exit(f"{name} {game}: {ran.stderr[-2000:]}")
            seen.setdefault(name, []).append(json.loads(ran.stdout))
    base = seen["base"]

    def quickest(plays, which, lo, hi):
        rows = [[ms for turn, ms in games[g] if lo <= turn < hi] for games in (p["perTurn"] for p in plays) for g in which]
        assert len({len(r) for r in rows}) == 1
        return sum(map(min, zip(*rows)))
    for name in names:
        plays = seen[name]
        same = all((p["frames"], p["save"]) == (base[0]["frames"], base[0]["save"]) for p in plays)
        bad += not same
        said = []
        for label, which, lo, hi in (("late", (1, 2), 110, 999), ("middle", (1, 2), 50, 110), ("early", (1, 2), 0, 50),
                                     ("first game late", (0,), 110, 999), ("first game early", (0,), 0, 50)):
            a, b = quickest(plays, which, lo, hi), quickest(base, which, lo, hi)
            said.append(f"{label} {a:.0f}ms {100 * (a / b - 1):+.2f}%")
        print(f"{game} t{plays[0]['turn']} {plays[0]['victory']} {name}: {'same' if same else 'DIFFERENT GAME'} " + " | ".join(said), flush=True)
sys.exit(bool(bad))
