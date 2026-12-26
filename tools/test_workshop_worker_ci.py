"""The real planner replay runs on release, including failures in staged output."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
CHECK = Path(".github/scripts/workshop-worker-ci.sh")
FLOWS = ROOT / ".github/workflows"


class WorkshopCertification(unittest.TestCase):
    def test_replay_triggers_are_scoped_and_publication_requires_success(self):
        site = (FLOWS / "wasm-qualify.yml").read_text()
        paths = site.partition("  pull_request:")[2].partition("  workflow_dispatch:")[0]
        for path in ("src/strategies.rs", "src/bin/civvis_orders/embedded.rs", str(CHECK),
                     "tools/civ6_control/planner/**", "tools/workshop_planner.py"):
            self.assertIn("      - " + path + "\n", paths)
        self.assertNotIn("src/**", paths)
        self.assertIn("if: github.event_name == 'pull_request' || inputs.source_ref == ''", site)
        self.assertIn('if [[ "$QUAL_SOURCE_SHA" != "$(git rev-parse HEAD)" ]]', site)
        self.assertIn(f'bash {CHECK} "$site"', site)
        bundle = (FLOWS / "hotseat-bundle.yml").read_text()
        replay, publish = bundle.partition("\n  workshop-planner:")[2].split("\n  hotseat-release:", 1)
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.release != 'none'", replay)
        self.assertIn(f"bash {CHECK} --build-browser", replay)
        self.assertNotIn("contents: write", replay)
        self.assertIn("needs: [hotseat-bundle, workshop-planner]", publish)

    def exercise(self, site, fail=""):
        # Run the actual CI script under a temporary checkout. Only the tools
        # invoked by the script are stand-ins. No caller's cache can satisfy it.
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            script = root / CHECK
            script.parent.mkdir(parents=True)
            shutil.copyfile(ROOT / CHECK, script)
            for name in ("python3", "node", "cargo"):
                tool = root / name
                tool.write_text("""#!/bin/sh
echo "${0##*/} $*" >> calls
if [ -n "$FAIL" ]; then
    case "$*" in *"$FAIL"*) exit 9 ;; esac
fi
echo '{}'
""")
                tool.chmod(0o755)
            env = dict(os.environ, PATH=temp + os.pathsep + os.environ["PATH"], FAIL=fail, WORKSHOP_JOBS="2")
            result = subprocess.run(["bash", script, site], cwd=root, env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 9 if fail else 0, result.stderr)
            self.assertEqual(sorted(p.name for p in (root / "workshop-reports").glob("*.json")),
                             [] if fail else ["parity.json", "planner.json"])
            return (root / "calls").read_text()

    @unittest.skipUnless(shutil.which("bash"), "requires the Linux runner shell")
    def test_matching_site_is_reused_and_the_app_build_gets_a_fresh_one(self):
        site = self.exercise("qualification/civvis.wasm")
        self.assertTrue(site.startswith("python3 -u tools/workshop_planner.py --jobs 2 --refresh\n"))
        self.assertLess(site.index("workshop.py build "), site.index("workshop.py verify "))
        self.assertIn("workshop_parity.mjs qualification/civvis.wasm target/release/civvis_orders ", site)
        self.assertNotIn("cargo rustc", site)
        app = self.exercise("--build-browser")
        self.assertIn("cargo rustc --lib --target wasm32-unknown-unknown", app)
        self.assertIn("workshop_parity.mjs target/wasm32-unknown-unknown/release/civvis.wasm ", app)

    @unittest.skipUnless(shutil.which("bash"), "requires the Linux runner shell")
    def test_failed_replay_staging_or_browser_check_cannot_produce_a_receipt(self):
        for failing in ("workshop_planner.py", "workshop.py build", "workshop.py verify",
                        "rustc --lib", "workshop_parity.mjs"):
            with self.subTest(failing=failing):
                calls = self.exercise("--build-browser", failing)
                self.assertIn(failing, calls.splitlines()[-1])
