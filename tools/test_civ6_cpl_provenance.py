"""Behavioral tests for the fleet runner identity and draft-specific art receipt."""

from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_provenance as probe  # noqa: E402


class Runner(unittest.TestCase):
    def test_paths_and_data_matter_but_machine_and_creation_order_do_not(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(probe, "sources") as files:
            ids = []
            for name in ("machine-one", "machine-two"):
                root = Path(temp) / name
                (root / "nested").mkdir(parents=True)
                a, b = root / "host.lua", root / "nested/host.lua"
                a.write_text("alpha")
                b.write_text("beta")
                files.return_value = [b, a] if ids else [a, b]
                ids.append(probe.fingerprint(root))
                a.write_text("changed")
                self.assertNotEqual(probe.fingerprint(root), ids[-1])
            self.assertEqual(ids[0], ids[1])

    def test_real_runner_covers_observer_controller_and_staging(self):
        files = {p.name for p in probe.sources(probe.ROOT)}
        self.assertTrue({"cpl_provenance.py", "civ6_lab.py", "civ6_cpl_series.py", "civ6_cpl_match.py",
                         "CivvisControlAgent.lua", "cpl_board.lua", "cpl_match.lua", "install.py",
                         "rival_mods.py", "cpl_rhai.py", "roster.json"}.issubset(files))
        self.assertFalse(any(key.endswith("_test.lua") for key in files))
        self.assertRegex(probe.fingerprint(), "^[a-f0-9]{64}$")

    def test_only_a_valid_registration_is_comparable_between_drafts(self):
        lock = dict(runner_profile=probe.PROFILE, scripts="f" * 64)
        cases = []
        for leader, count in ((probe.cpl_art.OWL, 19), ("LEADER_HOJO", 20)):
            data = dict(runner=lock["scripts"], draft=dict(seats=[leader]), host="Mac",
                        skipped_expansion_art_actions=dict(FrontEndActions=16, InGameActions=count))
            raw = dict(runner=lock["scripts"])
            probe.check(data, raw, lock)
            cases.append(probe.conditions(data))
            self.assertNotEqual(probe.conditions(data), probe.conditions(dict(data, host="other")))
            data["skipped_expansion_art_actions"]["InGameActions"] = 39 - count
            with self.assertRaisesRegex(ValueError, "registration"):
                probe.check(data, raw, lock)
            with self.assertRaisesRegex(ValueError, "runner"):
                probe.check(data, raw, {})
        self.assertEqual(*cases)
