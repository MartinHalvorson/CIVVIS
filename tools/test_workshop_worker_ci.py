"""The real planner replay runs on release, including failures in staged output."""
from pathlib import Path
import inspect
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import _common  # noqa: E402
import civvis_collab as collab  # noqa: E402
CHECK = ".github/scripts/workshop-worker-ci.sh"
CONTROLLER = "tools/check_workshop_controller.py"
FLOWS = ROOT / ".github/workflows"


def planner_splits(root, only):
    """Rust files that can run different code in the Lua planner and the native worker."""
    candidates = only
    if candidates is None:
        candidates = (file.relative_to(root).as_posix() for pattern in ("src/**/*.rs", "crates/*/src/**/*.rs")
                      for file in root.glob(pattern))
    switch = re.compile(rb'\bcfg(?:_attr|!)?\s*\([^\]]*?\b(?:target_arch\s*=\s*"wasm32"|feature\s*=\s*"embedded-orders")')
    for name in candidates:
        if not name.endswith(".rs") or not name.startswith(("src/", "crates/")):
            continue
        # Leave the browser UI and other executables on their own checks.
        if name.startswith("src/server/") or (
            name.startswith("src/bin/") and not name.startswith(("src/bin/civvis_orders/", "src/bin/civvis_orders.rs"))
        ):
            continue
        file = root / name
        if file.is_file() and switch.search(file.read_bytes()):
            yield name


class WorkshopCertification(unittest.TestCase):
    def test_assembled_controller_is_required_on_release_and_relevant_pull_requests(self):
        script = (ROOT / CHECK).read_text()
        command = f"python3 {CONTROLLER} --ci"
        self.assertIn(f"\n{command}\n", script)
        job = (FLOWS / "tests.yml").read_text().partition("\n  repository-ratchets:")[2]
        job = re.split(r"\n  [\w-]+:", job, maxsplit=1)[0]
        self.assertIn(f'run: {command} --changes "$RUNNER_TEMP/controller-files"', job)
        self.assertIn('git diff --name-only -z --no-renames "$base" HEAD > "$RUNNER_TEMP/controller-files"', job)

    def test_controller_scope_covers_the_rendered_seats_and_skips_unrelated_work(self):
        import check_workshop_controller as controller

        for path in ("tools/civ6_control/mod/CivvisControlAgent.lua", "tools/civ6_control/solo.py",
                     "tools/civ6_control/rivals/Plan.lua", "tools/civ6_solo.py",
                     "tools/test_civ6_solo_draw.py", "tools/test_civ6_solo_embedded.py",
                     "src/strategies.rs", "deploy/live-mod-arms.txt", CONTROLLER):
            with self.subTest(path=path):
                self.assertTrue(controller.relevant({path}))
        self.assertTrue(controller.relevant(None))  # missing comparison
        self.assertFalse(controller.relevant({"src/game/map.rs", "README.md"}))

    def test_lane_loaders_and_battle_geometry_invalidate_cached_replays_and_trigger_qualification(self):
        import check_workshop_controller as controller
        import civ6_hotseat as hotseat
        from civ6_tactics_ledger import hex_distance
        import workshop_planner as planner

        flow = (FLOWS / "wasm-qualify.yml").read_text()
        paths = flow.partition("  pull_request:")[2].partition("  workflow_dispatch:")[0].splitlines()
        # Exercise the cache key without writing to the checkout or reading all
        # the game data. Change just one dependency at a time.
        edits = {}
        with patch.object(Path, "read_bytes", lambda file: edits.get(file, b"unchanged")):
            baseline = planner.source_id()
            for read in (hotseat.lane_force.read, hotseat.play.read_policy_value, hex_distance):
                file = Path(inspect.getsourcefile(read)).resolve()
                name = file.relative_to(ROOT).as_posix()
                with self.subTest(path=name), patch.dict(edits, {file: b"changed"}):
                    self.assertNotEqual(planner.source_id(), baseline)
                    self.assertIn("      - " + name, paths)
                    if read is not hex_distance:
                        self.assertTrue(controller.relevant({name}))

    def test_missing_lua_wheel_fails_the_gate_only_where_required(self):
        import check_workshop_controller as controller

        with tempfile.TemporaryDirectory() as tmp:
            paths = Path(tmp) / "controller-files"
            with patch.object(sys, "argv", [CONTROLLER, "--ci", "--changes", str(paths)]), \
                    patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(1, "pip")) as install:
                paths.write_bytes(b"README.md\0")
                self.assertEqual(controller.main(), 0)
                install.assert_not_called()
                paths.write_bytes(b"tools/civ6_control/mod/CivvisSoloEmbedded.lua\0")
                with self.assertRaises(subprocess.CalledProcessError):
                    controller.main()
                self.assertTrue(install.call_args.kwargs["check"])

    def test_skipped_or_missing_controller_case_cannot_pass_on_the_rest(self):
        import check_workshop_controller as controller

        key = "test_civ6_solo_embedded.EmbeddedController.test_generated_mark_and_seats"
        self.assertIn(key, controller.REQUIRED)

        class Case(unittest.TestCase):
            def __init__(self, name, skip):
                super().__init__()
                self.name, self.skip = name, skip

            def id(self):
                return self.name

            def runTest(self):
                if self.skip:
                    self.skipTest("Lua unavailable")

        for omitted, skipped, good in [(None, None, True), (key, None, False), (None, key, False)]:
            suite = unittest.TestSuite(Case(name, name == skipped) for name in controller.REQUIRED
                                       if name != omitted)
            output = io.StringIO()
            self.assertEqual(controller.check(suite, output), good)
            if not good:
                self.assertIn(key, output.getvalue())

    def test_treatment_lists_trigger_replay_including_a_new_lane(self):
        import civ6_hotseat as app

        flow = (FLOWS / "wasm-qualify.yml").read_text()
        paths = flow.partition("  pull_request:")[2].partition("  workflow_dispatch:")[0]
        patterns = re.findall(r"^      - (deploy/\S+)$", paths, re.M)
        lanes = app.lane_force.lane_files(app.LANE_FORCE_DIR)
        self.assertTrue(lanes)
        # Jack and Forward share civvis. A new file is picked up by the app
        # immediately, even if the embedded worker still uses its empty fallback.
        for file in (app.LIVE_FORCE_FILE, app.HOTSEAT_FORCE_FILE, *lanes.values(),
                     app.LANE_FORCE_DIR / "civvis.txt", app.LANE_FORCE_DIR / "future.txt"):
            path = file.relative_to(ROOT)
            with self.subTest(path=path):
                self.assertTrue(any(path.match(p) for p in patterns), f"missing replay for {path}")
        for other in ("deploy/README.md", "deploy/lane-force-on/README.md"):
            self.assertFalse(any(Path(other).match(p) for p in patterns), other)

    def test_deployed_lanes_have_their_own_embedded_treatments(self):
        import civ6_hotseat as app
        from civ6_control import solo

        source = (ROOT / "src/bin/civvis_orders/embedded.rs").read_text()
        files = app.lane_force.lane_files(app.LANE_FORCE_DIR)
        lanes = set(solo.planner_lanes().values()) & files.keys()
        self.assertTrue(lanes)
        for lane in sorted(lanes):
            path = re.escape(files[lane].relative_to(ROOT).as_posix())
            with self.subTest(lane=lane):
                self.assertRegex(source, rf'"{re.escape(lane)}"\s*=>\s*include_str!\(\s*"[^"]*/{path}"')

    def test_target_specific_paths_trigger_a_full_replay(self):
        site = (FLOWS / "wasm-qualify.yml").read_text()
        section = site.partition("  pull_request:")[2].partition("  workflow_dispatch:")[0]
        patterns = re.findall(r"^      - ((?:src|crates)/\S+)$", section, re.M)
        for name in planner_splits(ROOT, _common.pull_request_files()):
            with self.subTest(path=name):
                # The workflow uses exact names, single-component globs and directory trees.
                self.assertTrue(any(
                    name.startswith(p[:-2]) if p.endswith("/**") else Path("/" + name).match("/" + p)
                    for p in patterns
                ), f"Add {name} to wasm-qualify.yml so the Workshop and native outputs are compared")

    def test_the_three_busiest_files_hold_no_planner_branch(self):
        # Every pull request that touches a listed file waits 14 to 21 minutes for a full
        # replay, and a file with such a branch must be listed (the test above). Put the
        # branch in a small file of its own, as src/game/vision_key.rs does.
        busiest = {"src/game.rs", "src/ai.rs", "src/ai/advanced.rs"}
        self.assertEqual(list(planner_splits(ROOT, busiest)), [])
        for name in busiest:
            self.assertTrue((ROOT / name).is_file(), name)

    def test_new_planner_branches_are_visible_even_in_an_ordinary_strategy_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            sources = {
                "src/ai.rs": '#[cfg(target_arch="wasm32")]',
                "crates/rules/src/lib.rs": '#[cfg(any(test, feature =\n "embedded-orders"))]',
                "src/bin/civvis_orders/new.rs": '#[cfg(not(target_arch = "wasm32"))]',
                "src/bin/other.rs": '#[cfg(target_arch = "wasm32")]',
                "src/game.rs": '#[cfg(test)]  // feature = "embedded-orders"',
                "src/server/panes.rs": '#[cfg(target_arch = "wasm32")]',
            }
            for name, source in sources.items():
                file = root / name
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(source)
            self.assertCountEqual(planner_splits(root, None), (
                "src/ai.rs", "crates/rules/src/lib.rs", "src/bin/civvis_orders/new.rs",
            ))
            self.assertEqual(list(planner_splits(root, {"src/ai.rs", "src/gone.rs"})), ["src/ai.rs"])
            self.assertEqual(list(planner_splits(root, set())), [])

    def test_replay_triggers_are_scoped_and_publication_requires_success(self):
        site = (FLOWS / "wasm-qualify.yml").read_text()
        paths = site.partition("  pull_request:")[2].partition("  workflow_dispatch:")[0]
        for path in ("src/strategies.rs", "src/bin/civvis_orders/embedded.rs", CHECK,
                     "tools/test_civ6_embedded_orders.py", "tools/workshop_archive.py", "tools/test_workshop_archive.py",
                     "tools/civ6_control/planner/**", "tools/workshop_planner.py",
                     "tools/workshop_sources.py", "tools/test_workshop_sources.py", "tools/test_workshop_battles.py"):
            self.assertIn("      - " + path + "\n", paths)
        self.assertNotIn("src/**", paths)
        self.assertIn("test_workshop_*.py", (ROOT / CHECK).read_text())
        self.assertIn("QUAL_WORKSHOP: ${{ github.event_name == 'pull_request' || inputs.source_ref == '' }}", site)
        self.assertIn('if [[ "$QUAL_WORKSHOP" == false ]]; then\n            exec "${build[@]}"', site)
        self.assertIn('if [[ "$QUAL_SOURCE_SHA" != "$(git rev-parse HEAD)" ]]', site)
        self.assertIn(f'bash {CHECK} "$site" "${{build[@]}}"', site)
        bundle = (FLOWS / "hotseat-bundle.yml").read_text()
        replay, publish = bundle.partition("\n  workshop-planner:")[2].split("\n  hotseat-release:", 1)
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.release != 'none'", replay)
        self.assertIn(f"bash {CHECK} --build-browser", replay)
        self.assertNotIn("contents: write", replay)
        comparison = replay.partition("\n  archive-parity:")[2]
        self.assertIn("needs: [hotseat-bundle, workshop-planner]", comparison)
        self.assertIn("needs.workshop-planner.result == 'success'", comparison)
        self.assertIn("needs: archive-parity", publish)

    def test_an_unrelated_pr_does_not_wait_for_a_replay(self):
        def row(name, conclusion="SUCCESS"):
            return {"name": name, "status": "COMPLETED", "conclusion": conclusion}

        ordinary = [row(name) for name in collab.REQUIRED_CHECKS]
        ordinary.append(row("workshop-planner", "SKIPPED"))
        self.assertEqual(collab.required_check_state(ordinary), ("success", []))
        self.assertEqual(collab.required_check_state(ordinary + [row("wasm-qualify")]), ("success", []))
        self.assertEqual(collab.required_check_state(ordinary + [row("wasm-qualify", "FAILURE")]),
                         ("failed", ["wasm-qualify"]))
        packaging = ordinary + [row("hotseat-bundle (macos-arm64)")]
        self.assertEqual(collab.required_check_state(packaging), ("pending", ["archive-parity"]))
        for verdict in ("FAILURE", "SKIPPED"):
            self.assertEqual(collab.required_check_state(packaging + [row("archive-parity", verdict)]),
                             ("failed", ["archive-parity"]))
        self.assertEqual(collab.required_check_state(packaging + [row("archive-parity")]), ("success", []))

    def test_a_draft_is_built_when_it_is_ready_and_ship_waits_for_it(self):
        site = (FLOWS / "wasm-qualify.yml").read_text()
        trigger = site.partition("  pull_request:")[2].partition("    paths:")[0]
        # Without the transition no draft would ever be built.
        self.assertEqual(trigger.strip(), "types: [opened, synchronize, reopened, ready_for_review]")
        draft = "github.event.pull_request.draft"
        experiment = "startsWith(github.event.pull_request.title, 'Experiment')"
        shown = (f"{draft} && !{experiment} && 'wasm-qualify waits until the pull request is ready' "
                 "|| 'wasm-qualify'")
        job = site.partition("\n  wasm-qualify:\n")[2].partition("\n    steps:")[0]
        self.assertIn(f"    name: ${{{{ {shown} }}}}\n", job)
        self.assertEqual(re.findall(r"(?m)^    if: (.*)$", job), [f"${{{{ !{draft} || {experiment} }}}}"])

        def row(name, conclusion="SUCCESS", status="COMPLETED", at="02:00"):
            return {"name": name, "status": status, "conclusion": conclusion, "startedAt": f"2026-12-27T{at}:00Z"}

        # GitHub shows a skipped job by its name's expression, unevaluated.
        # That is no pass and no failure: the check is owed.
        head = [row(name) for name in collab.REQUIRED_CHECKS] + [row(shown, "SKIPPED")]
        for rows, verdict in (
            ([], ("pending", ["wasm-qualify"])),
            ([row("wasm-qualify", "", "QUEUED", "02:05")], ("pending", ["wasm-qualify"])),
            ([row("wasm-qualify", "FAILURE", at="02:05")], ("failed", ["wasm-qualify"])),
            ([row("wasm-qualify", at="02:05")], ("success", [])),
        ):
            with self.subTest(rows=rows):
                self.assertEqual(collab.required_check_state(head + rows), verdict)
        # `paired-cost` waits under the same words and is no reason for this one.
        other = [row(name) for name in collab.REQUIRED_CHECKS] + [row(shown.replace("wasm-qualify", "paired-cost"), "SKIPPED")]
        self.assertEqual(collab.required_check_state(other), ("success", []))

    def exercise(self, site, fail="", publish=False, jobs="2", cores=4):
        # Run the actual CI script under a temporary checkout. Only the tools
        # invoked by the script are stand-ins. No caller's cache can satisfy it.
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            script = root / CHECK
            script.parent.mkdir(parents=True)
            shutil.copyfile(ROOT / CHECK, script)
            git = root / "git"
            git.write_text('#!/bin/sh\n[ "$*" = "rev-parse HEAD" ] || exit 10\necho ' + 'a' * 40 + '\n')
            git.chmod(0o755)
            for name in ("python3", "node", "cargo", "publisher"):
                tool = root / name
                tool.write_text("""#!/bin/sh
if [ "${0##*/}" = cargo ]; then echo "compiled $CIVVIS_COMMIT" >> calls; fi
case "$*" in
    *test_civ6_embedded_orders.py*)
        [ -n "$CIVVIS_EMBEDDED_WASM" ] || exit 6
        echo "worker $CIVVIS_WORKSHOP_CARGO_DIR $CIVVIS_NATIVE_ORDERS" >> calls ;;
esac
echo "${0##*/} $*" >> calls
if [ "$OVERLAP" = yes ]; then
    rendezvous() {
        touch "$1"
        for attempt in 1 2 3 4 5 6 7 8 9 10; do
            if [ -f "$2" ]; then return; fi
            sleep 0.1
        done
        exit 7
    }
    case "$*" in
        *workshop_planner.py*)
            [ "$CIVVIS_WORKSHOP_CARGO_DIR" = target/workshop-ci ] || exit 6
            rendezvous replay publishing ;;
        *--symbols-out*)
            [ "$2" = "output folder" ] || exit 8
            [ "$CARGO_TARGET_DIR" = restored-site-target ] || exit 6
            rendezvous publishing replay
            echo finished >> calls ;;
    esac
fi
if [ -n "$FAIL" ]; then
    case "$*" in *"$FAIL"*) exit 9 ;; esac
fi
echo '{}'
""")
                tool.chmod(0o755)
            probe = root / "nproc"
            probe.write_text("#!/bin/sh\n" + (f"echo {cores}\n" if cores else "exit 1\n"))
            probe.chmod(0o755)
            # Git Bash prepends its own git and nproc to an inherited PATH.
            # Put the stand-ins first after Bash has initialized its paths.
            startup = root / "startup"
            startup.write_text('export PATH="$PWD:$PATH"\n', newline="\n")
            env = dict(os.environ, BASH_ENV=startup.as_posix(), FAIL=fail, WORKSHOP_JOBS=jobs,
                       CARGO_TARGET_DIR="restored-site-target",
                       OVERLAP="yes" if publish else "no")
            build = ["publisher", "--symbols-out", "output folder"] if publish else []
            result = subprocess.run(["bash", script, site, *build], cwd=root, env=env, capture_output=True,
                                    text=True, timeout=15)
            self.assertEqual(result.returncode, 9 if fail else 0, result.stderr)
            self.assertEqual(sorted(p.name for p in (root / "workshop-reports").glob("*.json")),
                             [] if fail else ["parity.json", "planner.json"])
            return (root / "calls").read_text()

    @unittest.skipUnless(shutil.which("bash"), "requires the Linux runner shell")
    def test_failed_source_check_starts_neither_build(self):
        for failure in ("run_tool_tests.py --strict", CONTROLLER):
            with self.subTest(check=failure):
                calls = self.exercise("qualification/civvis.wasm", fail=failure, publish=True)
                self.assertNotIn("publisher", calls)
                self.assertNotIn("workshop_planner.py", calls)
                self.assertNotIn("workshop_parity.mjs", calls)
                self.assertIn(failure, calls.splitlines()[-1])

    @unittest.skipUnless(shutil.which("bash"), "requires the Linux runner shell")
    def test_replay_uses_the_available_cores_up_to_four_unless_given_a_budget(self):
        for cores, jobs, expected in ((1, "", 1), (4, "", 4), (32, "", 4), (0, "", 2), (4, "1", 1)):
            with self.subTest(cores=cores, jobs=jobs):
                calls = self.exercise("qualification/civvis.wasm", cores=cores, jobs=jobs, publish=True)
                self.assertIn(f"run_tool_tests.py --strict --jobs {expected} --batch-size 10 test_workshop_*.py", calls)
                self.assertIn(f"workshop_planner.py --jobs {expected} --refresh", calls)

    @unittest.skipUnless(shutil.which("bash"), "requires the Linux runner shell")
    def test_jobs_overlap_and_both_must_finish_before_comparison(self):
        for site in ("qualification/civvis.wasm", "--build-browser"):
            for failure in ("", "--symbols-out", "workshop_planner.py"):
                with self.subTest(site=site, failure=failure):
                    calls = self.exercise(site, fail=failure, publish=True)
                    self.assertIn("finished", calls)
                    if failure:
                        self.assertNotIn("workshop_parity.mjs", calls)
                    else:
                        check = calls.index("workshop_parity.mjs")
                        self.assertIn("worker target/workshop-ci target/workshop-ci/release/civvis_orders", calls[:check])
                        self.assertIn(" target/workshop-ci/release/civvis_orders ", calls[check:])
                        self.assertLess(calls.index("finished"), check)
                        self.assertLess(calls.index("workshop.py verify "), check)
                        if site == "--build-browser":
                            self.assertLess(calls.index("finished"), calls.index("cargo rustc"))

    @unittest.skipUnless(shutil.which("bash"), "requires the Linux runner shell")
    def test_matching_site_is_reused_and_the_app_build_gets_a_fresh_one(self):
        site = self.exercise("qualification/civvis.wasm")
        self.assertIn("python3 -u tools/workshop_planner.py --jobs 2 --refresh\n", site)
        self.assertLess(site.index("workshop.py build "), site.index("workshop.py verify "))
        self.assertIn("workshop_parity.mjs qualification/civvis.wasm target/release/civvis_orders ", site)
        self.assertNotIn("cargo rustc", site)
        app = self.exercise("--build-browser")
        self.assertIn("cargo rustc --lib --target wasm32-unknown-unknown", app)
        self.assertIn("workshop_parity.mjs target/wasm32-unknown-unknown/release/civvis.wasm ", app)
        self.assertIn("compiled " + "a" * 40 + "\n", app)
        for calls in (site, app):
            real = "test_civ6_embedded_orders.py -v RealWorker"
            self.assertEqual(calls.count(real), 1)
            self.assertIn("worker target target/release/civvis_orders", calls)
            self.assertLess(calls.index("workshop_planner.py"), calls.index(real))
            self.assertLess(calls.index(real), calls.index("workshop.py build "))
            for check in ("run_tool_tests.py --strict", CONTROLLER):
                self.assertEqual(calls.count(check), 1)
                self.assertLess(calls.index(check), calls.index("workshop_planner.py"))
            check = "workshop_archive.py check-source " + "a" * 40 + " "
            self.assertLess(calls.index("workshop_parity.mjs"), calls.index(check))
            self.assertTrue(calls.split(check)[1].strip().endswith("/parity.json"))

    @unittest.skipUnless(shutil.which("bash"), "requires the Linux runner shell")
    def test_failed_replay_staging_or_browser_check_cannot_produce_a_receipt(self):
        for failing in (CONTROLLER, "workshop_planner.py", "test_civ6_embedded_orders.py",
                        "workshop.py build", "workshop.py verify",
                        "rustc --lib", "workshop_parity.mjs", "workshop_archive.py check-source"):
            with self.subTest(failing=failing):
                calls = self.exercise("--build-browser", failing)
                self.assertIn(failing, calls.splitlines()[-1])
