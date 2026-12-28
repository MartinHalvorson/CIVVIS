"""Keep archive identity, replay evidence and the posted release independently testable."""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import workshop_delivery as delivery


class PublicCompanion(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.reports = self.root / "workshop-reports"
        self.reports.mkdir()
        self.archives = self.root / "archives"
        self.archives.mkdir()
        self.pages = {"CivvisPlanner.lua": "a" * 64, "CivvisPlanner0000.lua": "b" * 64}
        self.files = dict(self.pages, **{"CivvisSetup.sql": "c" * 64, "CivvisRivals.lua": "d" * 64})
        self.revision = "a" * 40
        for filename, data in [("reference", {"revision": self.revision}),
                               ("planner", {"sha256": self.pages}),
                               ("parity", {"setup_sha256": "c" * 64, "rivals_sha256": "d" * 64})]:
            (self.reports / f"{filename}.json").write_text(json.dumps(data))
        self.certify = self.enterContext(patch.object(delivery.archive, "certify"))
        self.compare = self.enterContext(patch.object(delivery.archive, "compare"))
        self.gate = delivery.gate
        self.assets = {}
        for i, name in enumerate(sorted(self.gate.KNOWN_ARCHIVE_ASSETS)):
            path = self.archives / name
            path.touch()
            digest = str(i) * 64
            path.with_suffix(".json").write_text(json.dumps({"archive": digest}))
            self.assets[name] = digest
        body = "".join(f"{v}  {k}\n" for k, v in self.assets.items())
        self.compare.return_value = delivery.archive.digest(body.encode())
        self.assets[self.gate.CHECKSUM_ASSET] = self.compare.return_value
        self.public = {"tagName": self.gate.DEFAULT_TAG, "isDraft": False, "assets": [
            dict(name=k, digest=f"sha256:{v}", state="uploaded") for k, v in reversed(list(self.assets.items()))]}
        self.query = self.enterContext(patch.object(delivery.subprocess, "run"))
        self.enterContext(patch.object(delivery, "repository_slug", return_value="test/example"))

    def check(self, public=True, release=None):
        self.query.return_value.stdout = json.dumps(self.public if release is None else release)
        return delivery.check(self.root, self.files, public=public)

    def test_local_gate_is_offline_and_public_check_uses_asset_digests(self):
        self.assertTrue(self.check(public=False)["matched"])
        self.query.assert_not_called()
        self.certify.assert_called_once()
        self.compare.assert_called_once_with(self.archives, self.revision, {"revision": self.revision})
        self.assertTrue(self.check()["matched"])
        self.assertEqual(self.query.call_args.args[0][:3], ["gh", "release", "view"])
        self.assertTrue(self.query.call_args.kwargs["check"])
        self.public["assets"][0]["digest"] = "sha256:" + "e" * 64
        report = self.check()
        self.assertTrue(report["verified"])
        self.assertFalse(report["matched"])
        self.assertEqual(report["changed"], [self.gate.CHECKSUM_ASSET])

    def test_stale_arm_build_and_changed_worker_are_reported_independently(self):
        posted = self.public["assets"]
        missing = posted.pop(1)["name"]
        changed = posted[1]["name"]
        posted[1]["digest"] = "sha256:" + "e" * 64
        posted.append(dict(posted[0], name="obsolete.zip"))
        report = self.check()
        self.assertFalse(report["matched"])
        self.assertEqual(report["missing"], [missing])
        self.assertEqual(report["changed"], [changed])
        self.assertEqual(report["extra"], ["obsolete.zip"])

    def test_unavailable_or_unfinished_public_release_is_never_a_match(self):
        posted = self.public["assets"]
        for changes in [dict(isDraft=True), dict(tagName="other"), dict(assets=posted + [posted[0]]),
                        *(dict(assets=posted[1:] + [dict(posted[0], **bad)])
                          for bad in [dict(state="new"), dict(digest=None), dict(digest="sha256:abc")])]:
            with self.subTest(changes=list(changes)):
                result = self.check(release=dict(self.public, **changes))
                self.assertTrue(result["verified"])
                self.assertIsNone(result["matched"])
                self.assertIn("error", result)
        self.query.side_effect = subprocess.TimeoutExpired("gh", 1)
        result = self.check()
        self.assertTrue(result["verified"])
        self.assertIsNone(result["matched"])

    def test_checker_binds_all_planner_pages_setup_and_rivals_before_network(self):
        for name in [*self.files, "CivvisPlanner0099.lua"]:
            with self.subTest(name=name), patch.dict(self.files, {name: "9" * 64}):
                self.assertFalse(self.check()["verified"])
        self.certify.assert_not_called()
        self.query.assert_not_called()
        self.compare.return_value = "9" * 64
        self.assertFalse(self.check()["verified"])
        self.certify.side_effect = ValueError("wrong orders")
        self.assertIn("wrong orders", self.check()["error"])
        self.query.assert_not_called()
