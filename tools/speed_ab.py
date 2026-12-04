#!/usr/bin/env python3
"""WIP stand-in (PR #6563 only, restored before ship): the fires probe for
`idle-envoys-pay-the-confederation` on the CI runner. Ignores its arguments."""
import base64
import gzip
import subprocess
import sys
import time

GENE = "idle-envoys-pay-the-confederation"
T0 = time.time()


def log(*parts):
    print(f"[{time.time() - T0:7.1f}s]", *parts, flush=True)


build = subprocess.run(
    ["cargo", "build", "--profile", "ci", "--features", "developer-tools", "--bin", "gene_screen", "--locked"],
    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
)
log("LAB build exit", build.returncode, build.stdout[-1500:])
BIN = "target/ci/gene_screen"
fires = subprocess.run(
    [BIN, "--games", "6", "--jobs", "4", "--difficulty", "emperor", "--genes", GENE,
     "--start-seed", "99563040", "--out", "/tmp/fires.jsonl", "--quiet"],
    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
)
log("LAB fires exit", fires.returncode, fires.stdout[-1500:])
analysis = subprocess.run(
    [BIN, "--analyze", "/tmp/fires.jsonl", "--json", "/tmp/fires.json"],
    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
)
log("LAB fires analyze exit", analysis.returncode, analysis.stdout[-3000:])
try:
    blob = base64.b64encode(gzip.compress(open("/tmp/fires.json", "rb").read())).decode()
    for at in range(0, len(blob), 4000):
        log(f"FIRES {at // 4000:04d} {blob[at:at + 4000]}")
    log("FIRES end", len(blob))
except OSError as error:
    log("LABERR fires", repr(error))
sys.exit(0)
