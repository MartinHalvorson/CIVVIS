#!/usr/bin/env python3
"""WIP STUDY STAND-IN, restored before this pull request is ready.

Builds `strategy_elo` with the per-table diagnostic and prints the tables it
plays, arm by arm (`tools/study_plan.json`), so the Elo table losses can be
read off the runner's log.
"""
import base64
import gzip
import json
import os
import subprocess
import sys
import time


def sh(cmd, **kw):
    print("+", " ".join(cmd)[:300], flush=True)
    return subprocess.run(cmd, **kw)


t0 = time.time()
built = sh(["cargo", "build", "--profile", "ci", "--features", "developer-tools",
            "--bin", "strategy_elo", "--locked"])
if built.returncode:
    sys.exit(built.returncode)
print(f"built in {time.time() - t0:.0f}s", flush=True)
plan = json.load(open(os.path.join(os.path.dirname(__file__), "study_plan.json")))
deadline = time.time() + plan.get("minutes", 22) * 60
arms = plan["arms"]
# Step by step across the arms, so a run cut short still holds paired tables.
for at in range(max(len(arm["steps"]) for arm in arms)):
    for arm in arms:
        if at >= len(arm["steps"]):
            continue
        step = arm["steps"][at]
        env = dict(os.environ, ELO_DIAG="1", ELO_WITH=arm.get("with", ""),
                   ELO_NEED=arm.get("need", plan.get("need", "")))
        log, out = f"/tmp/{arm['name']}.jsonl", f"/tmp/{arm['name']}.json"
        left = deadline - time.time()
        if left < 30:
            break
        t1 = time.time()
        try:
            sh(["./target/ci/strategy_elo", "--log", log, "--out", out, "--jobs", "4", *step],
               env=env, timeout=left, stdout=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            print("timed out", flush=True)
        lines = sum(1 for _ in open(log)) if os.path.exists(log) else 0
        print(f"arm {arm['name']} step {step}: {time.time() - t1:.0f}s, log holds {lines} tables",
              flush=True)
for arm in arms:
    log = f"/tmp/{arm['name']}.jsonl"
    if not os.path.exists(log):
        continue
    blob = base64.b64encode(gzip.compress(open(log, "rb").read(), 9)).decode()
    print(f"-----BEGIN DIAG {arm['name']}-----")
    for at in range(0, len(blob), 120):
        print(f"DIAG[{arm['name']}]:" + blob[at:at + 120])
    print(f"-----END DIAG {arm['name']}-----", flush=True)
