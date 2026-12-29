#!/usr/bin/env python3
"""Probe: the processor time and the result of the same games, with no self-check on."""
import hashlib, os, random, re, sys, tempfile, threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import importlib.util, subprocess, json

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import self_checks_before as before

large, small = [954700019, 954590038], []
seed = 954800000
while len(large) < 14 or len(small) < 40:
    flags = dict(zip(before.shape(seed)[::2], before.shape(seed)[1::2]))
    if int(flags["--players"]) >= 10 and flags["--speed"] != "standard":
        if len(large) < 14: large.append(seed)
    elif int(flags["--players"]) <= 8 and flags["--speed"] == "online" and len(small) < 40:
        small.append(seed)
    seed += 1

def play(seed):
    with tempfile.TemporaryFile() as out:
        child = subprocess.Popen([str(ROOT / "target/ci/civvis"), "simulate", *before.shape(seed), "--jobs", "1"],
                                 cwd=ROOT, stdout=out, stderr=subprocess.DEVNULL)
        _, status, used = os.wait4(child.pid, 0)
        out.seek(0)
        said = re.sub(r"\[?\d+\.\d+s\]?", "", out.read().decode())
    print("PROBE", "large" if seed in large else "small", seed, status, f"{used.ru_utime:.1f}",
          hashlib.sha256(said.encode()).hexdigest()[:16], (re.findall(r"^(?:Winner|Draw).*", said, re.M) or ["?"])[0], flush=True)

with ThreadPoolExecutor(4) as pool:
    list(pool.map(play, large + small))
