"""Private probe: plays the stopped game with its output shown."""
import os, subprocess, sys
sys.path.insert(0, os.path.dirname(__file__))
import self_checks_before as before
names = before.switches()
seed = 20261230183
plays = ["target/ci/audit", "--games", "1", *before.checker(seed)]
print("plays", plays, "names", names, flush=True)
done = subprocess.run(plays, env=before.with_checks(os.environ, names), capture_output=True, text=True, timeout=3000)
lines = (done.stdout + "\n" + done.stderr).splitlines()
for line in lines:
    if line.startswith("PROBE"):
        print(line[:9000])
print("exit", done.returncode, "lines", len(lines)); print("\n".join(l[:400] for l in lines[-12:]))
