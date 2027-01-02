"""Exercise the download comparison without building an app or touching a release."""
from __future__ import annotations

from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hotseat_release_gate as gate  # noqa: E402
import workshop_archive as archive  # noqa: E402
from test_workshop_battles import sample_actions  # noqa: E402

REVISION = "a" * 40
FLOW = gate.pack.REPO / gate.WORKFLOW_REL_PATH
WORKER = """
from pathlib import Path
import json, sys
named = '--workshop-agent'
plan = sys.argv[sys.argv.index(named) + 1] if named in sys.argv else sys.argv[-1]
events = Path(sys.argv[sys.argv.index('--mirror') + 1]) / 'events.jsonl'
print(json.dumps(dict(kind='genome', source='strategies::planner_named', strategy=plan,
    victory='civvis', forced=[], treatments=['no-city-limit-2'], production_on=['other'])), file=sys.stderr)
for request in sys.stdin:
    board = json.loads(events.read_bytes().splitlines()[-1])
    turn, frame = int(request), board.get('frame', 0)
    stale = frame and Path(__file__).with_suffix('.stale').exists()
    rows = [dict(kind='unit', subject=0, verb='MOVE_TO', x=7 if stale else 3, y=4),
            dict(kind='produce', subject=1, verb='UNIT_BUILDER')]
    decision = dict(schema=1, turn=turn, frame=frame, native_actions=[])
    print(json.dumps(dict(turn=turn, decision=decision, orders=rows)), flush=True)
"""


class ArchiveParity(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # The contents are immutable bytes. Each corruption case gets a fresh directory.
        files = {file.relative_to(gate.pack.REPO).as_posix(): file.read_bytes().replace(b"\r\n", b"\n")
                 for file in [*gate.pack.deploy_files(), *gate.pack.lane_files()]}
        controller = [*gate.pack.mod_files(), gate.pack.WORKSHOP_LOADER, gate.pack.RIVALS_WORKSHOP,
                      *(gate.pack.RIVALS_WORKSHOP.with_name(name) for name in gate.pack.RIVALS_BONUSES)]
        files.update({file.relative_to(gate.pack.TOOLS).as_posix(): file.read_bytes().replace(b"\r\n", b"\n")
                      for file in controller})
        cls.mac_files = files
        cls.windows_files = {name: body.replace(b"\n", b"\r\n") for name, body in files.items()}

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.folder = self.root / "archives"
        self.folder.mkdir()
        self.enterContext(redirect_stdout(io.StringIO()))
        self.reference = dict(revision=REVISION, worker="linux", agents={"jack": {"settings": 2}},
                              experimental={"civvis": {"genome": "x"}})

    def required_archives(self):
        for asset in gate.REQUIRED_ARCHIVE_ASSETS:
            self.bundle(asset, self.reference)

    def bundle(self, asset, report, *, change=None, alias="../Resources/deploy",
               controller_alias="../Resources/civ6_control", stale_manifest=None):
        path = self.folder / asset
        worker, manifest = archive.members(asset)
        binary = asset.encode()
        sha = archive.digest(binary)
        files = (self.mac_files if asset == gate.MACOS_ASSET else self.windows_files).copy()
        if change:
            change(files)
        lists = {"deploy": {}, "lanes": {}, "mod": {}}
        with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=1) as target:
            target.writestr(worker, binary)
            if asset == gate.MACOS_ASSET:
                for folder, dest in (("deploy", alias), ("civ6_control", controller_alias)):
                    if dest:
                        link = zipfile.ZipInfo(f"CIVVIS.app/Contents/Frameworks/{folder}")
                        link.external_attr = 0o120755 << 16
                        target.writestr(link, dest)
            for name, body in files.items():
                target.writestr(manifest.removesuffix("bundle.json") + name, body)
                if name.startswith("deploy/"):
                    group = "lanes" if name.startswith("deploy/lane-force-on/") else "deploy"
                elif name.startswith("civ6_control/mod/"):
                    group = "mod"
                else:
                    continue
                lists[group][Path(name).name] = archive.digest(body)
            if stale_manifest:
                group, name = stale_manifest
                lists[group][name] = "0" * 64
            target.writestr(manifest, json.dumps(dict(platform=path.stem.removeprefix("civvis-hotseat-"),
                revision=REVISION, civvis_orders=dict(packaged_sha256=sha), **lists)))
        receipt = dict(report, worker=sha, archive=archive.sha256_file(path))
        path.with_suffix(".json").write_text(json.dumps(receipt))
        return path

    def test_one_replay_tells_the_table_and_it_is_not_the_opening(self):
        """There JackOfAllTrades opens on Religion, and only that sets it apart from ProdMaxxer."""
        from workshop_planner import EVENTS
        worker = archive.worker
        told = {plan: {events.name: worker.replay_table(events, plan) for events in EVENTS}
                for plan in ("workshop:jack", "workshop:forward", "workshop:foundry", "jack")}
        for name in ("jack", "forward"):
            table = f"tourist,{name}:me,holy"
            self.assertEqual({k: v for k, v in told["workshop:" + name].items() if v}, {worker.TOLD: table})
        self.assertNotEqual(worker.TOLD, worker.FIXTURE.name)
        self.assertEqual({*told["workshop:foundry"].values(), *told["jack"].values()}, {None})

    def test_downloads_must_supply_the_replayed_profiles_to_the_frozen_app(self):
        self.required_archives()
        # Keep the same worker and receipts. Even a fresh manifest and ZIP
        # checksum do not prove the frozen app loads the checkout's inputs.
        lane = "deploy/lane-force-on/domination.txt"
        for asset in gate.KNOWN_ARCHIVE_ASSETS:
            for label, change in (
                    ("missing lane", lambda files: files.pop(lane)),
                    ("extra lane", lambda files: files.update({"deploy/lane-force-on/other.txt": b"tag\n"})),
                    ("reordered tactics", lambda files: files.update(
                        {lane: b"".join(reversed(files[lane].splitlines(keepends=True)))})),
                    ("duplicate lane", lambda files: files.update({lane.replace("domination", "Domination"): files[lane]})),
                    ("missing switches", lambda files: files.pop("deploy/live-mod-arms.txt")),
                    ("extra settings", lambda files: files.update({"deploy/other.txt": b"tag\n"})),
                    ("stale seat overrides", lambda files: files.update({"deploy/hotseat-force-on.txt": b""})),
                    ("stale live list", lambda files: files.update({"deploy/live-force-on.txt": b""}))):
                with self.subTest(asset=asset, change=label):
                    self.bundle(asset, self.reference, change=change)
                    with self.assertRaisesRegex(ValueError, "deploy"):
                        archive.compare(self.folder, REVISION, self.reference)
            self.bundle(asset, self.reference, stale_manifest=("lanes", "domination.txt"))
            with self.assertRaisesRegex(ValueError, "manifest"):
                archive.compare(self.folder, REVISION, self.reference)
            self.bundle(asset, self.reference)
            self.assertTrue(archive.compare(self.folder, REVISION, self.reference))
        for link in (None, "../Resources/old"):
            self.bundle(gate.MACOS_ASSET, self.reference, alias=link)
            with self.assertRaisesRegex(ValueError, "deploy"):
                archive.compare(self.folder, REVISION, self.reference)

    def test_archive_must_install_the_controller_for_the_replayed_worker(self):
        self.required_archives()
        seat = "civ6_control/mod/CivvisSoloSeat.lua"
        loader = "civ6_control/workshop_loader.lua"
        for asset in gate.KNOWN_ARCHIVE_ASSETS:
            # Reissue the receipt and the bundle's own manifest for each bad build.
            for label, change in (
                    ("stale seat", lambda files: files.update(
                        {seat: files[seat].replace(b"SoloCongressLanes", b"SoloCongressOff__")})),
                    ("missing agent", lambda files: files.pop("civ6_control/mod/CivvisControlAgent.lua")),
                    ("extra script", lambda files: files.update({seat + ".old": files[seat]})),
                    ("case alias", lambda files: files.update({seat.lower(): files[seat]})),
                    ("stale loader", lambda files: files.update({loader: b"-- no settings\n"}))):
                with self.subTest(asset=asset, change=label):
                    self.bundle(asset, self.reference, change=change)
                    with self.assertRaisesRegex(ValueError, "civ6_control"):
                        archive.compare(self.folder, REVISION, self.reference)
            self.bundle(asset, self.reference, stale_manifest=("mod", "CivvisSoloSeat.lua"))
            with self.assertRaisesRegex(ValueError, "manifest"):
                archive.compare(self.folder, REVISION, self.reference)
            self.bundle(asset, self.reference)
            self.assertTrue(archive.compare(self.folder, REVISION, self.reference))
        for link in (None, "../Resources/old"):
            self.bundle(gate.MACOS_ASSET, self.reference, controller_alias=link)
            with self.assertRaisesRegex(ValueError, "civ6_control"):
                archive.compare(self.folder, REVISION, self.reference)

    def test_comparison_checks_out_the_deployment_files(self):
        job = FLOW.read_text().split("\n  archive-parity:", 1)[1].split("\n  hotseat-release:", 1)[0]
        checkout = job.split("sparse-checkout: |", 1)[1].split("- uses:", 1)[0]
        self.assertIn("/deploy/", checkout)
        self.assertIn("/tools/", checkout)

    def test_reference_checks_genome_and_replans_even_when_settings_and_counts_match(self):
        binary = self.root / "worker.py"
        binary.write_text(WORKER)
        command = archive.civ6_brain.Decider.command
        targets = {"jack": "civvis"}
        with (patch.object(archive.civ6_brain.Decider, "command", lambda d: [sys.executable, *command(d)]),
              patch.object(archive.app, "_workshop_targets", return_value=targets),
              patch.object(archive.solo, "planner_lanes", return_value=targets),
              patch.object(archive.worker, "live_profiles", return_value={"civvis": ["no-city-limit-2"]}),
              patch.dict(os.environ, GITHUB_SHA=REVISION)):
            reference = archive.capture(binary)
            row = reference["agents"]["jack"]
            parity = dict(site_commit=REVISION, shared_source_match=True,
                          shared_sha256="shared", orders_sha256=reference["worker"],
                          agents=[dict(name="jack", settings=2, sha256=row["sha256"])])
            def scores(record, name):
                return {key: {name: dict(stats, genome_sha256=record["genome"], orders_sha256=stats["sha256"],
                                         battle_actions=sample_actions(key))}
                        for key, stats in record["replay"].items()}

            certificate = dict(shared_sha256="shared", roster=targets, replay=scores(row, "workshop:jack"))
            with self.assertRaisesRegex(ValueError, "live_replay"):
                archive.certify(reference, parity, certificate)
            live = reference["experimental"]["civvis"]
            certificate["live_replay"] = scores(live, "civvis")
            archive.certify(reference, parity, certificate)
            # The same picker, orders and counts used to pass with no evidence
            # about which sources went into the comparison browser.
            for change in (dict(site_commit=None, shared_source_match=None), dict(site_commit="b" * 40),
                           dict(shared_source_match=False), dict(shared_source_match=1)):
                with self.subTest(change=change), self.assertRaisesRegex(ValueError, "browser source"):
                    archive.certify(reference, dict(parity, **change), certificate)
            for field in ("site_commit", "shared_source_match"):
                with self.subTest(missing=field), self.assertRaisesRegex(ValueError, "browser source"):
                    archive.certify(reference, {k: v for k, v in parity.items() if k != field}, certificate)
            with self.assertRaisesRegex(ValueError, "browser source"):
                archive.certify(dict(reference, revision="unknown"), dict(parity, site_commit="unknown"), certificate)
            with self.assertRaisesRegex(ValueError, "experimental"):
                archive.certify(dict(reference, experimental={}), parity, certificate)
            for record in (row, live):
                # Counts, settings total, and the SQLite smoke check all still agree.
                event = next(iter(record["replay"].values()))
                with patch.dict(event, sha256="0" * 64), self.assertRaisesRegex(ValueError, "decisions differ"):
                    archive.certify(reference, parity, certificate)
                with patch.dict(record, genome="1" * 64), self.assertRaisesRegex(ValueError, "settings"):
                    archive.certify(reference, parity, certificate)
            for changed in (dict(parity, orders_sha256="other"), dict(parity, agents=[]),
                            dict(parity, agents=[dict(parity["agents"][0], sha256="other")])):
                with self.assertRaises(ValueError):
                    archive.certify(reference, changed, certificate)
            smoke = self.root / "selfcheck.log"
            smoke.write_text(row["selfcheck"].replace("2 settings", "1 settings"))
            with self.assertRaisesRegex(ValueError, "frozen app"):
                archive.capture(binary, smoke)
            smoke.write_text(row["selfcheck"] + "\r\n")
            binary.with_suffix(".stale").touch()
            changed = archive.capture(binary, smoke)
            with self.assertRaisesRegex(ValueError, "decisions differ for workshop:jack"):
                archive.certify(changed, parity, certificate)
            only_live = dict(reference, experimental=changed["experimental"])
            with self.assertRaisesRegex(ValueError, "decisions differ for civvis"):
                archive.certify(only_live, parity, certificate)
            binary.write_text(WORKER.replace("kind='unit'", "kind='turn_verified'"))
            with self.assertRaisesRegex(ValueError, "omitted actions"):
                archive.capture(binary)
        stale = changed["agents"]["jack"]
        self.assertEqual(stale["genome"], row["genome"])
        self.assertEqual(stale["selfcheck"], row["selfcheck"])
        for event, stats in row["replay"].items():
            self.assertEqual(stale["replay"][event]["orders"], stats["orders"])
            self.assertNotEqual(stale["replay"][event]["sha256"], stats["sha256"])
        # Even unanimous platform builds must match the certified reference.
        for asset in gate.KNOWN_ARCHIVE_ASSETS:
            self.bundle(asset, changed)
        self.assertEqual(archive.compare(self.folder, REVISION, None), "")
        with self.assertRaisesRegex(ValueError, "decisions.*jack"):
            archive.compare(self.folder, REVISION, reference)

    def test_all_downloads_including_optional_must_have_the_right_worker_and_receipt(self):
        self.required_archives()
        with patch.object(archive, "controller_inputs", wraps=archive.controller_inputs) as read:
            approved = archive.compare(self.folder, REVISION, self.reference)
            self.assertTrue(approved)
            read.assert_called_once_with()
            path = self.bundle(gate.WINDOWS_ARM64_ASSET, self.reference)
            self.assertNotEqual(archive.compare(self.folder, REVISION, self.reference), approved)
            self.assertEqual(read.call_count, 2)
        with self.assertRaisesRegex(ValueError, "stale reference"):
            archive.compare(self.folder, REVISION, dict(self.reference, revision="old"))
        receipt = path.with_suffix(".json")
        report = archive.read(receipt)
        for field, value in (("revision", "old"), ("worker", "replacement"), ("archive", "other"),
                             ("agents", {}), ("agents", {"jack": {"settings": 1}}),
                             ("experimental", {}), ("experimental", {"civvis": {"genome": "other"}})):
            with self.subTest(field=field), self.assertRaises(ValueError):
                receipt.write_text(json.dumps(dict(report, **{field: value})))
                archive.compare(self.folder, REVISION, self.reference)
        receipt.unlink()
        with self.assertRaises(FileNotFoundError):
            archive.compare(self.folder, REVISION, self.reference)
        (self.folder / gate.MACOS_ASSET).unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            archive.compare(self.folder, REVISION, self.reference)

    @unittest.skipUnless(all(shutil.which(tool) for tool in ("bash", "jq", "sha256sum")), "Linux release tools")
    def test_publish_preflight_exercises_existing_assets_and_approved_checksum_before_any_write(self):
        self.required_archives()
        workflow = FLOW.read_text()
        release = workflow.split("- name: Put the archives on the release", 1)[1]
        script = textwrap.dedent(release.split("run: |\n", 1)[1]).split("\n{\n", 1)[0]
        self.assertNotIn("gh release", script)
        # Run only the real preflight with an in-process gh stand-in.
        script = 'gh() { test "$1" = api || exit 9; printf "%s\\n" "$PAYLOAD"; return "$STATUS"; }\n' + script
        approved = archive.compare(self.folder, REVISION, self.reference)

        def preflight(previous, *, status=0, verified=None, mode="publish"):
            env = dict(PATH=os.environ["PATH"], TAG="hotseat", GH_REPO="test/project", STATUS=str(status),
                       VERIFIED=approved if verified is None else verified, PAYLOAD=json.dumps(previous))
            command = script.replace("$" + "{{ inputs.release }}", mode)
            return subprocess.run(["bash", "-c", command], cwd=self.root, capture_output=True, text=True, env=env)

        old = dict(tag_name="hotseat", draft=False, assets=[dict(name=gate.WINDOWS_ARM64_ASSET)])
        self.assertEqual(preflight([]).returncode, 0)
        self.assertEqual(preflight([dict(old, assets=[])]).returncode, 0)
        self.assertNotEqual(preflight([], verified="").returncode, 0)
        self.assertNotEqual(preflight([], status=1).returncode, 0)
        self.assertNotEqual(preflight([dict(old, assets=None)]).returncode, 0)
        for draft in (True, False):
            result = preflight([dict(old, draft=draft)])
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("would be stale", result.stdout)
        self.bundle(gate.WINDOWS_ARM64_ASSET, self.reference)
        self.assertNotEqual(preflight([old]).returncode, 0)
        approved = archive.compare(self.folder, REVISION, self.reference)
        self.assertEqual(preflight([old]).returncode, 0)
        self.assertNotEqual(preflight([old], mode="draft").returncode, 0)


if __name__ == "__main__":
    unittest.main()
