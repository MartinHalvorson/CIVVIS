#!/usr/bin/env python3
"""Probe: two builds on one machine, each game played by both at the same time."""
import hashlib, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import self_checks_before as before

OLD = "521f8432480c6a11a1db311b25d561c47d0a8aad"
other = ROOT.parent / "old-tree"
subprocess.run(["git", "fetch", "-q", "--depth=1", "origin", OLD], cwd=ROOT, check=True)
subprocess.run(["git", "worktree", "add", "-q", "--detach", str(other), OLD], cwd=ROOT, check=True)
subprocess.run(["cargo", "build", "--profile", "ci", "--locked", "--features", "developer-tools", "--bin", "civvis"], cwd=other, check=True,
               env={**os.environ, "CARGO_TARGET_DIR": str(other / "target")})
BUILDS = {"old": other / "target/ci/civvis", "new": ROOT / "target/ci/civvis"}
print("PROBE builds differ", len({hashlib.sha256(p.read_bytes()).hexdigest() for p in BUILDS.values()}) == 2, flush=True)
LARGE = [954800036, 954700019, 954590038, 954800058, 954800052, 954800026, 954800031, 954800007]
SMALL = [954800001, 954800002, 954800003, 954800004]

def one(job):
    which, seed = job
    with tempfile.TemporaryFile() as out:
        child = subprocess.Popen([str(BUILDS[which]), "simulate", *before.shape(seed), "--jobs", "1"],
                                 cwd=ROOT, stdout=out, stderr=subprocess.DEVNULL)
        _, status, used = os.wait4(child.pid, 0)
        out.seek(0)
        said = re.sub(r"\[?\d+\.\d+s\]?", "", out.read().decode())
    return status, used.ru_utime, hashlib.sha256(said.encode()).hexdigest()[:16]

def pair(job):
    kind, seed, turn = job
    order = ["old", "new"] if turn % 2 == 0 else ["new", "old"]
    with ThreadPoolExecutor(2) as both:
        got = dict(zip(order, both.map(one, [(which, seed) for which in order])))
    print("PROBE", kind, seed, turn, got["old"][0], got["new"][0], f"{got['old'][1]:.1f} {got['new'][1]:.1f}",
          "same" if got["old"][2] == got["new"][2] else "DIFFERENT", flush=True)

jobs = [("large", seed, turn) for turn in range(2) for seed in LARGE] + [("small", seed, turn) for turn in range(4) for seed in SMALL]
with ThreadPoolExecutor(2) as pool:
    list(pool.map(pair, jobs))
