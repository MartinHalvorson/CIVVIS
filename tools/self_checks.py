#!/usr/bin/env python3
"""Probe: the debugger's tests under the rules a waiting publication would make the default."""
import re, subprocess, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
BRANCH = "agent/mbp-m5-pro-64/continuous-batch/publish-continuous-batch-20261229T093348Z-c417"
TEST = "src/server/debugger_tests.rs"
mine = (ROOT / TEST).read_bytes()
def run(*a): return subprocess.run(a, cwd=ROOT, capture_output=True, text=True)
for name in ("theirs", "mine"):
    if name == "theirs":
        run("git", "fetch", "-q", "--depth=1", "origin", BRANCH)
        got = run("git", "checkout", "FETCH_HEAD", "--", "src", "crates", "data", "docs/gene_ledger.json", "Cargo.toml", "Cargo.lock")
        print("PROBE", run("git", "rev-parse", "FETCH_HEAD").stdout.strip(), got.stderr[-200:], flush=True)
    else:
        (ROOT / TEST).write_bytes(mine)
    done = run("python3", "tools/harness_share.py", "--only", TEST, "--", "cargo", "test", "--profile", "ci", "--locked", "--lib", "--no-fail-fast", "debugger")
    text = re.sub(r"\x1b\[[0-9;]*m", "", done.stdout + done.stderr)
    print("PROBE", name, "exit", done.returncode, flush=True)
    for line in text.splitlines():
        if re.search(r"black_swan|FAILED|test result|was struck|too few games|panicked|^error", line): print("PROBE  ", line[:300], flush=True)
