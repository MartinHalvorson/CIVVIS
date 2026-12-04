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
plan = json.load(open(os.path.join(os.path.dirname(__file__), "study_plan.json")))
bins = ["--bin", "strategy_elo"] + (["--bin", "gene_screen"] if plan.get("fires") else [])
built = sh(["cargo", "build", "--profile", "ci", "--features", "developer-tools",
            *bins, "--locked"])
if built.returncode:
    sys.exit(built.returncode)
print(f"built in {time.time() - t0:.0f}s", flush=True)
deadline = time.time() + plan.get("minutes", 22) * 60


def emit(label, path):
    blob = base64.b64encode(gzip.compress(open(path, "rb").read(), 9)).decode()
    print(f"-----BEGIN {label}-----")
    for at in range(0, len(blob), 120):
        print(f"{label}:" + blob[at:at + 120])
    print(f"-----END {label}-----", flush=True)


# Fires probes first: each gene's single-gene screen, stamped with the pull
# request's head commit when the merge the runner built adds nothing to the
# build inputs beyond it.
if plan.get("fires"):
    env = dict(os.environ)
    head = ""
    try:
        head = json.load(open(os.environ["GITHUB_EVENT_PATH"]))["pull_request"]["head"]["sha"]
        sh(["git", "fetch", "--depth", "1", "origin", head])
        same = sh(["git", "diff", "--quiet", head, "HEAD", "--", "src", "Cargo.toml",
                   "Cargo.lock", "build.rs", "data"]).returncode == 0
    except Exception as error:  # noqa: BLE001
        print("no head commit:", error, flush=True)
        same = False
    print(f"head {head} build inputs equal the merge: {same}", flush=True)
    if same:
        env["CIVVIS_COMMIT"] = head
    for probe in plan["fires"]:
        tag, seed = probe["tag"], str(probe["seed"])
        t1 = time.time()
        rows, out = f"/tmp/fires-{tag}.jsonl", f"/tmp/fires-{tag}.json"
        try:
            sh(["./target/ci/gene_screen", "--games", str(probe.get("games", 6)), "--jobs", "4",
                "--genes", tag, "--start-seed", seed, "--out", rows],
               env=env, timeout=plan.get("fires_minutes", 7) * 60, stdout=subprocess.DEVNULL)
            sh(["./target/ci/gene_screen", "--analyze", rows, "--json", out],
               env=env, timeout=120, stdout=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            print(f"fires {tag}: timed out", flush=True)
        print(f"fires {tag}: {time.time() - t1:.0f}s", flush=True)
        if os.path.exists(out):
            emit(f"FIRES[{tag}]", out)
arms = plan["arms"]
# Step by step across the arms, so a run cut short still holds paired tables.
for at in range(max(len(arm["steps"]) for arm in arms)):
    for arm in arms:
        if at >= len(arm["steps"]):
            continue
        step = arm["steps"][at]
        env = dict(os.environ, ELO_DIAG="1", ELO_WITH=arm.get("with", ""),
                   ELO_NEED=arm.get("need", plan.get("need", "")))
        env.update(arm.get("env", {}))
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
    emit(f"DIAG[{arm['name']}]", log)
