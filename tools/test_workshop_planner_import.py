"""Only the site qualification of this commit can supply its packaged planner."""
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_planner as planner  # noqa: E402
from test_workshop_battles import sample_actions, sample_orders  # noqa: E402

HEAD, MODULE, SHARED = "a" * 40, "b" * 64, "c" * 64


class QualifiedPages(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.cache = Path(tmp.name) / "workshop-planner.zip"
        self.cache.write_bytes(b"previous build")
        self.run = dict(event="workflow_dispatch", path=".github/workflows/wasm-qualify.yml",
                        head_branch="main", head_sha=HEAD, status="completed", conclusion="success",
                        run_attempt=2, head_repository={"id": 1}, repository={"id": 1})
        self.pages = {"CivvisPlanner.lua": f'local image={{module="{MODULE}"}}\n'
                      f'include("CivvisPlanner0000")\nCivvisPlanner.shared="{SHARED}"\n',
                      "CivvisPlanner0000.lua": "-- page one\n"}
        sql = (planner.rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8")
        labels = dict(re.findall(r"\(\s*'CivvisLineups',\s*'(\w+)',\s*'([^']+)'", sql))
        roster = {name: labels[name] for name in planner.solo.planner_lanes()}
        replay = {}
        for recording in planner.EVENTS:
            frames = [h for h, _ in planner.worker.frames(recording, 0)]
            replay[recording.name] = {
                "workshop:" + name: dict(frames=len(frames), replans=sum(h["frame"] > 0 for h in frames),
                                         orders=3, by_kind=dict(unit=1, produce=1, order_verified=1),
                                         orders_sha256=sample_orders("workshop:" + name), genome_sha256="b" * 64,
                                         battle_actions=sample_actions(recording.name))
                for name in roster}
        live = {event: {lane: dict(next(iter(rows.values())), orders_sha256=sample_orders(lane))
                        for lane in set(planner.solo.planner_lanes().values())}
                for event, rows in replay.items()}
        self.receipt = dict(source="inputs", shared_sha256=SHARED, sha256=planner.checksums(self.pages),
                            roster=roster, replay=replay, live_replay=live)
        self.tested = dict(self.receipt, planner_size=planner.footprint(self.pages), lua_cpu_us={"elapsed": 42})
        self.parity = dict(site_commit=HEAD, shared_source_match=True, shared_sha256=SHARED,
                           agents=[dict(name=name) for name in roster], planner_sha256=MODULE)
        for obj, name, value in [(planner, "CACHE", self.cache), (planner, "source_id", lambda: "inputs"),
                                 (planner._common, "repository_slug", lambda root: "example/repo"),
                                 (planner.workshop_sources, "local", lambda: SHARED),
                                 (subprocess, "check_output", self.inspect)]:
            swap = patch.object(obj, name, value)
            swap.start()
            self.addCleanup(swap.stop)

    def test_decisions_must_distinguish_plans_across_the_recordings(self):
        # Every build can agree even when two seats use the same strategy.
        # The deployment settings can also be identical for different plans.
        names = ["workshop:" + name for name in self.receipt["roster"]]
        for key, left, right in [
            ("replay", "workshop:jack", "workshop:foundry"),
            ("live_replay", "domination", "science"),
        ]:
            with self.subTest(key=key):
                rows = list(self.receipt[key].values())
                original = rows[-1][right]["orders_sha256"]
                for row in rows:
                    row[right]["orders_sha256"] = row[left]["orders_sha256"]
                with self.assertRaisesRegex(ValueError, "identical orders"):
                    planner.validate_replay(self.receipt, names)
                # Just one recording distinguishes the plans.
                rows[-1][right]["orders_sha256"] = original
                planner.validate_replay(self.receipt, names)

    def test_ranked_deal_may_only_skip_a_matching_alias(self):
        names = ["workshop:" + name for name in self.receipt["roster"]]
        planner.validate_replay(self.receipt, names, require_live=False)
        opening = self.receipt["replay"][planner.EVENTS[0].name]
        opening["workshop:forward"]["orders_sha256"] = "f" * 64
        with self.assertRaisesRegex(ValueError, "ForwardSettle"):
            planner.validate_replay(self.receipt, names, require_live=False)

    def test_a_recording_past_the_size_where_lua_doubles_is_named(self):
        opening, assault = planner.EVENTS[0].name, planner.worker.ASSAULT
        def said(first, later, battle=0):
            rows = [{opening: {"jack": dict(memory_bytes=size)}, assault: {"jack": dict(memory_bytes=battle)}}
                    for size in (first, later)]
            return planner.crowded(rows)
        # It is that size before one more page, and the assault is known to be larger.
        self.assertIsNone(said(planner.ROOM, planner.ROOM, battle=3 * planner.ROOM))
        for sizes in ((planner.ROOM + 65536, 0), (0, planner.ROOM + 65536)):
            self.assertRegex(said(*sizes), rf"^::warning title=.*fallback Lua array.*: {re.escape(opening)} 16\.1 MiB$")

    def inspect(self, args, **kwargs):
        if args == ["git", "rev-parse", "HEAD"]:
            return HEAD + "\n"
        self.assertEqual(args, ["gh", "api", "repos/example/repo/actions/runs/17"])
        return json.dumps(self.run)

    def download(self, args, **kwargs):
        self.assertTrue(kwargs["check"])
        self.assertEqual(args[:6], ["gh", "run", "download", "17", "--repo", "example/repo"])
        self.assertEqual(args[-2:], ["--name", "civvis-workshop-pages-2"])
        root = Path(args[args.index("--dir") + 1])
        reports = root / "workshop-reports"
        reports.mkdir()
        (reports / "planner.json").write_text(json.dumps(self.tested))
        (reports / "parity.json").write_text(json.dumps(self.parity))
        (root / "target").mkdir()
        with zipfile.ZipFile(root / "target/workshop-planner.zip", "w") as archive:
            archive.writestr("receipt.json", json.dumps(self.receipt))
            for name, body in self.pages.items():
                archive.writestr(name, body)

    def test_install_and_reuse_without_a_local_compiler(self):
        with patch.object(subprocess, "run", side_effect=self.download), \
                patch.object(planner, "compile_and_test", side_effect=AssertionError("unexpected build")):
            installed = planner.from_run(17)
            self.assertEqual(installed, (self.pages, self.receipt))
            self.assertEqual(planner.certified(), installed)
            self.assertNotIn("lua_cpu_us", installed[1])

    def test_windows_elapsed_samples_stay_out_of_the_cache(self):
        self.tested["lua_wall_us"] = self.tested.pop("lua_cpu_us")
        with patch.object(subprocess, "run", side_effect=self.download):
            installed = planner.from_run(17)
        self.assertEqual(installed, (self.pages, self.receipt))
        self.assertNotIn("lua_wall_us", installed[1])

    def test_reject_matching_reports_that_no_longer_exercise_the_assault(self):
        for record in (self.receipt, self.tested):
            record["replay"][planner.worker.ASSAULT]["workshop:siege"]["battle_actions"] = ["bombardment"]
        with patch.object(subprocess, "run", side_effect=self.download), self.assertRaisesRegex(ValueError, "melee assault"):
            planner.from_run(17)
        self.assertEqual(self.cache.read_bytes(), b"previous build")

    def test_reject_the_wrong_run_before_download(self):
        with patch.object(subprocess, "run") as download:
            for bad in (dict(event="pull_request"), dict(path="another.yml"), dict(head_branch="other"),
                        dict(head_sha="0" * 40), dict(status="in_progress"), dict(conclusion="failure"),
                        dict(head_repository={"id": 2})):
                with self.subTest(bad=bad), patch.dict(self.run, bad), self.assertRaises(ValueError):
                    planner.from_run(17)
            download.assert_not_called()
            self.assertEqual(self.cache.read_bytes(), b"previous build")

    def test_a_failed_download_or_mismatch_preserves_the_previous_build(self):
        with patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(1, "gh")):
            with self.assertRaises(subprocess.CalledProcessError):
                planner.from_run(17)
            self.assertEqual(self.cache.read_bytes(), b"previous build")
        first = next(iter(next(iter(self.receipt["replay"].values())).values()))
        for table, key, value in [
            (self.pages, "CivvisPlanner0000.lua", "changed"),
            (self.pages, "other.lua", "unexpected"),
            (self.receipt, "source", "old"), (first, "frames", 0),
            (self.receipt, "live_replay", {}), (self.tested, "live_replay", {}),
            (self.tested, "sha256", {}), (self.tested, "planner_size", {}),
            (self.parity, "shared_source_match", False), (self.parity, "site_commit", "another"),
            (self.parity, "shared_sha256", "stale"), (self.parity, "planner_sha256", "another"),
            (self.parity, "agents", []),
        ]:
            with self.subTest(key=key), patch.dict(table, {key: value}), \
                    patch.object(subprocess, "run", side_effect=self.download):
                with self.assertRaises(ValueError):
                    planner.from_run(17)
                self.assertEqual(self.cache.read_bytes(), b"previous build")

    def test_ci_retains_only_the_requested_successful_main_build(self):
        text = (planner.ROOT / ".github/workflows/wasm-qualify.yml").read_text()
        step = text.split("- name: Keep the pages tested alongside this site", 1)[1]
        for condition in ("success()", "github.event_name == 'workflow_dispatch'",
                          "github.ref == 'refs/heads/main'", "inputs.keep_workshop_pages", "inputs.source_ref == ''"):
            self.assertIn(condition, step)
        self.assertIn("name: civvis-workshop-pages-${{ github.run_attempt }}", step)
        self.assertEqual(step.split("path: |", 1)[1].split("compression-level:", 1)[0].split(),
                         ["target/workshop-planner.zip", "workshop-reports/planner.json", "workshop-reports/parity.json"])
