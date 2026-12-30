"""Private probe: the two new tests without the fix and with it."""
import subprocess
TESTS = ["src/game/player_view/kept_rates_tests.rs", "src/game/player_view/own_city_bridge/tests.rs"]
def run(name):
    done = subprocess.run(["python3", "tools/harness_share.py", "--only", *TESTS, "--", "cargo", "test", "--profile", "ci", "--locked", "--lib", "--no-fail-fast"], capture_output=True, text=True)
    lines = (done.stdout + done.stderr).splitlines()
    print(f"== {name}: exit {done.returncode}")
    for i, line in enumerate(lines):
        if line.startswith(("test ", "error", "warning: unused")) or "panicked" in line or "test result" in line:
            print("\n".join(l[:300] for l in lines[i:i + (4 if "panicked" in line or line.startswith("error") else 1)]), flush=True)
subprocess.run(["git", "apply", "-R", "tools/rink_fix.patch"], check=True)
run("without the fix")
subprocess.run(["git", "apply", "tools/rink_fix.patch"], check=True)
run("with the fix")
