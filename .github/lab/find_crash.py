"""find_crash.py BINARY SEED GAMES: play the games compare_games.py draws and print each that does not end, with its stack."""
import os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, os.path.join(os.getcwd(), "tools"))
import compare_games as C
binary, seed, count = str(Path(sys.argv[1]).resolve()), int(sys.argv[2]), int(sys.argv[3])
def play(options):
    with tempfile.TemporaryDirectory() as folder:
        done = subprocess.run([binary, *options], cwd=folder, capture_output=True, text=True, env={**os.environ, "RUST_BACKTRACE": "1"})
    return options, done.returncode, done.stderr
bad = 0
with ThreadPoolExecutor(4) as pool:
    for options, code, err in pool.map(play, C.drawn_games(count, seed)):
        if code:
            bad += 1
            print("CRASH", code, " ".join(options), "\n", err[-9000:], flush=True)
print("done", bad, "crashed")
