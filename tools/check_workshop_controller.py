"""Require the rendered Lua seats, app handoff and saved draws to run in CI.

The usual Python test discovery permits a developer without Lua to skip
integration cases. The release check needs proof they actually ran.
"""
from __future__ import annotations

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import _common

TOOLS = Path(__file__).resolve().parent
# Discover the suites so new cases run too. These specific cases must survive
# even a rename, an empty suite or a class-level skip.
REQUIRED = {
    "test_civ6_solo_embedded.EmbeddedController.test_generated_mark_and_seats",
    "test_civ6_solo_embedded.EmbeddedController.test_selected_agents_on_load_and_reload",
    "test_civ6_solo_embedded.EmbeddedController.test_confirmed_app_assignments_on_verified_packages",
    "test_civ6_solo_draw.DrawInteroperability.test_all_victory_masks_and_computer_counts",
    "test_civ6_solo_draw.DrawInteroperability.test_saved_active_roles_take_precedence_even_on_an_older_app",
}


def relevant(changes: set[str] | None) -> bool:
    return changes is None or any(path.startswith((
        "tools/civ6_control/", "tools/civ6_solo", "tools/test_civ6_solo",
        "tools/civ6_brain.py", "tools/civ6_hotseat.py", "tools/hotseat_options.py",
        "tools/lane_force.py", "tools/verification_policy.py",
        "tools/civ6_play.py", "tools/genes.py", "tools/check_workshop_controller.py",
        "tools/test_workshop_worker_ci.py", ".github/scripts/workshop-worker-ci.sh",
        ".github/workflows/tests.yml", "src/strategies.rs", "src/bin/civvis_orders/embedded.rs",
        "deploy/live-mod-arms.txt", "deploy/live-force-on.txt", "deploy/hotseat-force-on.txt",
        "deploy/large-table-force-off.txt", "deploy/large-table-force-on.txt",
        "deploy/lane-force-on/", "docs/gene_ledger.json",
        "src/ai/advanced/genes.rs",
    )) for path in changes)


def check(suite, output) -> bool:
    missing = REQUIRED.copy()

    class Result(unittest.TextTestResult):
        def addSuccess(self, test):
            missing.discard(test.id())
            super().addSuccess(test)

    result = unittest.TextTestRunner(stream=output, resultclass=Result, verbosity=2).run(suite)
    if missing:
        print("Required controller cases did not pass:", *sorted(missing), sep="\n", file=output)
    return result.wasSuccessful() and not (missing or result.skipped or result.expectedFailures)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--changes", help="NUL-separated PR paths, including deletions")
    parser.add_argument("--ci", action="store_true", help="install the Lua wheel in a temporary directory")
    args = parser.parse_args()
    if args.changes and not relevant(_common.pull_request_files(args.changes)):
        print("No Workshop controller changes.")
        return 0
    with tempfile.TemporaryDirectory() as folder:
        if args.ci:
            # Keep the dependency local to this check. No other suites should
            # start doing work that requires a Civilization VI installation.
            subprocess.run([sys.executable, "-m", "pip", "install", "--disable-pip-version-check",
                            "--only-binary=:all:", "--no-deps", "--target", folder, "lupa==2.9"],
                           check=True)
            sys.path.insert(0, folder)
        suite = unittest.defaultTestLoader.discover(str(TOOLS), pattern="test_civ6_solo_*.py")
        return 0 if check(suite, sys.stderr) else 1


if __name__ == "__main__":
    raise SystemExit(main())
