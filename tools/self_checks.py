#!/usr/bin/env python3
"""Probe: a build that needs more memory than it may have, without and with the swap the gate now adds."""
import os, re, subprocess, sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import ci_peak_memory as memory
TARGET = Path(os.environ["RUNNER_TEMP"]) / "harness"
sh = lambda *a: subprocess.run(a, cwd=ROOT, capture_output=True, text=True)
SET = {"CARGO_TARGET_DIR": str(TARGET), "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_CI_LTO": "off", "RUSTFLAGS": "--cap-lints allow",
       "CARGO_PROFILE_CI_OPT_LEVEL": "1", "RUSTC_WORKSPACE_WRAPPER": str(ROOT / "tools/rustc_threads.sh"), "CIVVIS_SHORT_PASSES": "1",
       "PATH": os.environ["PATH"], "HOME": os.environ["HOME"]}
print("PROBE before", sh("swapon", "--show", "--bytes", "--noheadings").stdout.replace("\n", "; "), sh("df", "-h", "/mnt", "/").stdout.replace("\n", "; "), flush=True)
def build(name, limit, swap):
    sh("cargo", "clean", "--profile", "ci", "-p", "civvis", "--target-dir", str(TARGET))
    began = time.monotonic()
    done = subprocess.run(["sudo", "systemd-run", "--scope", "-q", "-p", f"MemoryMax={limit}", "-p", f"MemorySwapMax={swap}",
                           f"--uid={os.getuid()}", f"--gid={os.getgid()}", "env", *[f"{k}={v}" for k, v in SET.items()],
                           "python3", "tools/harness_share.py", "1/2", "--", "cargo", "test", "--profile", "ci", "--locked", "--lib", "--no-fail-fast"],
                          cwd=ROOT, capture_output=True, text=True)
    text = re.sub(r"\x1b\[[0-9;]*m", "", done.stdout + done.stderr)
    said = re.findall(r"built in \d+ s|ran \d+ of the \d+ tests it kept in \d+ s|signal: \d+, \w+|test result: \w+", text)
    print("PROBE", name, "| exit", done.returncode, f"| {time.monotonic() - began:.0f} s |", "; ".join(said) or text[-300:].replace("\n", " "), flush=True)
build("all it asks for", "infinity", "infinity")
build("8 GB, no swap", "8G", "0")
began = time.monotonic()
print("PROBE add_swap", memory.add_swap(), f"{time.monotonic() - began:.1f} s", sh("swapon", "--show", "--bytes", "--noheadings").stdout.replace("\n", "; "), flush=True)
build("8 GB and swap", "8G", "infinity")
build("6 GB and swap", "6G", "infinity")
