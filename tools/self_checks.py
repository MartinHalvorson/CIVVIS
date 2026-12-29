#!/usr/bin/env python3
"""Probe: which rule keeps a lone Warrior at home."""
import os, re, subprocess
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
FILE = "src/ai/advanced/opening_escort_stays_with_the_settler/tests.rs"
done = subprocess.run(["python3", "tools/harness_share.py", "--only", FILE, "--", "cargo", "test", "--profile", "ci", "--locked", "--lib", "probe_which", "--", "--nocapture"],
                      cwd=ROOT, capture_output=True, text=True, env={**os.environ, "CARGO_INCREMENTAL": "0"})
text = re.sub(r"\x1b\[[0-9;]*m", "", done.stdout + done.stderr)
print("\n".join(l for l in text.splitlines() if "PROBE" in l or re.search(r"^error|test result|built in", l)), flush=True)
