#!/usr/bin/env python3
"""Probe: how long the unit-test harness takes to build and how much memory, several ways on one machine."""
import json, os, re, signal, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLACE = Path(os.environ["RUNNER_TEMP"])
TARGET = PLACE / "harness"
way = sys.argv[sys.argv.index("--shapes") + 1]
WRAPPER = ROOT / "tools/rustc_threads.sh"
two = PLACE / "two_threads.sh"
two.write_text(WRAPPER.read_text().replace("-Zthreads=4", "-Zthreads=2")); two.chmod(0o755)
QUICK = "dirty_decay_ms:0,muzzy_decay_ms:0"
MALLOC = {"MALLOC_CONF": QUICK, "_RJEM_MALLOC_CONF": QUICK}
UNITS = lambda n: {"CARGO_PROFILE_CI_CODEGEN_UNITS": str(n)}
base = {**os.environ, "CARGO_TARGET_DIR": str(TARGET), "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_CI_LTO": "off",
        "RUSTFLAGS": "--cap-lints allow"}
test = ["cargo", "test", "--profile", "ci", "--locked", "--lib", "--no-fail-fast"]
if way == "1":
    base |= {"CARGO_PROFILE_CI_OPT_LEVEL": "1", "RUSTC_WORKSPACE_WRAPPER": str(WRAPPER), "CIVVIS_SHORT_PASSES": "1"}
    share = lambda n: ["python3", "tools/harness_share.py", n, "--", *test]
    WAYS = [("as it is", share("1/2"), {}), ("64 units", share("1/2"), UNITS(64)), ("memory given back", share("1/2"), MALLOC),
            ("both", share("1/2"), UNITS(64) | MALLOC), ("256 units", share("1/2"), UNITS(256)),
            ("two threads", share("1/2"), {"RUSTC_WORKSPACE_WRAPPER": str(two)}), ("a third", share("1/3"), {}),
            ("as it is again", share("1/2"), {})]
else:
    WAYS = [("as it is", test, {}), ("64 units", test, UNITS(64)), ("memory given back", test, MALLOC), ("both", test, UNITS(64) | MALLOC),
            ("256 units", test, UNITS(256))]
for name, command, more in WAYS:
    subprocess.run(["cargo", "clean", "--profile", "ci", "-p", "civvis"], cwd=ROOT, env=base, capture_output=True)
    kept = PLACE / "peak.json"
    kept.unlink(missing_ok=True)
    watch = subprocess.Popen([sys.executable, "tools/ci_peak_memory.py", "watch", str(kept)], cwd=ROOT)
    began = time.monotonic()
    done = subprocess.run(command, cwd=ROOT, env=base | more, capture_output=True, text=True)
    took = time.monotonic() - began
    watch.send_signal(signal.SIGTERM); watch.wait()
    peak = json.loads(kept.read_text())
    said = re.findall(r"built in \d+ s|ran \d+ of the \d+ tests it kept in \d+ s|Finished .* in [\dms. ]+|test result: .*", done.stdout + done.stderr)
    print("PROBE", way, name, "|", "ok" if done.returncode == 0 else "FAILED " + (done.stdout + done.stderr)[-500:].replace("\n", " "),
          f"| {took:.0f} s in all | machine {peak.get('used', 0) / 2**30:.2f} GB at {peak.get('used_at')} s | rustc {peak.get('largest', 0) / 2**30:.2f} GB |", "; ".join(said), flush=True)
