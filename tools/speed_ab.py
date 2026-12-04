#!/usr/bin/env python3
"""WIP STUDY STAND-IN, restored before this pull request is ready.

Builds `strategy_elo` with the per-table diagnostic and prints the tables it
plays, so the Elo table losses can be read off the runner's log.
"""
import base64
import gzip
import os
import subprocess
import sys
import time


def sh(cmd, **kw):
    print("+", " ".join(cmd), flush=True)
    return subprocess.run(cmd, **kw)


t0 = time.time()
built = sh(["cargo", "build", "--profile", "ci", "--features", "developer-tools",
            "--bin", "strategy_elo", "--locked"])
if built.returncode:
    sys.exit(built.returncode)
print(f"built in {time.time() - t0:.0f}s", flush=True)
env = dict(os.environ, ELO_DIAG="1")
log, out = "/tmp/diag.jsonl", "/tmp/diag.json"
deadline = time.time() + 20 * 60
plans = [
    ["--games", "60", "--rung-games", "0"],
    ["--games", "60", "--rung-games", "72", "--rungs", "deity"],
    ["--games", "60", "--rung-games", "36", "--rungs", "immortal"],
    ["--games", "60", "--rung-games", "24", "--rungs", "emperor"],
]
for plan in plans:
    left = deadline - time.time()
    if left < 30:
        break
    t1 = time.time()
    try:
        sh(["./target/ci/strategy_elo", "--log", log, "--out", out, "--jobs", "4", *plan],
           env=env, timeout=left, stdout=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:
        print("timed out", flush=True)
    lines = sum(1 for _ in open(log)) if os.path.exists(log) else 0
    print(f"plan {plan}: {time.time() - t1:.0f}s, log holds {lines} tables", flush=True)
blob = base64.b64encode(gzip.compress(open(log, "rb").read(), 9)).decode()
print("-----BEGIN DIAG-----")
for at in range(0, len(blob), 120):
    print("DIAG:" + blob[at:at + 120])
print("-----END DIAG-----", flush=True)
