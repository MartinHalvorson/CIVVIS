"""A replay packet must run from its own files and keep the native binding."""
import hashlib
import json
from pathlib import Path
import shutil
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import civ6_portable_terminal_replay as portable


def digest(data):
    return hashlib.sha256(data).hexdigest()


def write(path, value):
    path.write_text(json.dumps(value) + "\n", encoding="utf-8")


class PortableTerminalReplayTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.qualification = self.root / "qualified"
        self.qualification.mkdir()
        self.packet = self.root / "packet"
        self.out = self.root / "replay"
        original_dir = self.root / "original-run"
        original_dir.mkdir()
        self.original = original_dir / "binary"
        self.original.write_bytes(b"original executable")
        self.original.chmod(0o755)
        self.source = str(original_dir / "input")
        self.context = {"binary_sha256": digest(b"original executable"),
                        "processes": [{"argv": [str(self.original), "--serve"], "cwd": str(original_dir)}]}
        self.records = [{"input_capture": {"directory": self.source}} for _ in range(2)]
        write(self.qualification / "observed-context.json", self.context)
        native = self.qualification / "native-decisions.jsonl"
        native.write_text("".join(json.dumps(r) + "\n" for r in self.records), encoding="utf-8")
        label = self.qualification / "source-capture-0"
        label.mkdir()
        (label / "bytes.bin").write_bytes(b"sealed capture")
        (label / "snapshots.jsonl").write_bytes(b"sealed index\n")
        self.history = SimpleNamespace(tag="civvis-t9-20261203T181627Z", ledger="a" * 40, revision="b" * 40,
                                       binary_sha256=self.context["binary_sha256"], archive_sha256="c" * 64,
                                       result={"won": True, "turn": 251}, last_turn=250,
                                       acknowledged=((1, 0), (250, 0)))
        self.terminal = Mock()
        self.terminal.load_history.return_value = self.history
        self.terminal.select_terminal_records.return_value = (self.records, False)
        mock = patch.object(portable, "terminal_tools", return_value=self.terminal)
        mock.start()
        self.addCleanup(mock.stop)
        self.proof = {"passed": True, "controls": [{"passed": True, "requests": [1, 2]}] * 2,
                      "terminal": {"tag": self.history.tag, "ledger": self.history.ledger,
                                   "archive_sha256": self.history.archive_sha256, "revision": self.history.revision,
                                   "result": self.history.result, "last_ack": [250, 0], "acknowledged_requests": 2},
                      "native_decisions_sha256": portable.file_sha(native),
                      "sealed_captures": [{"source": self.source, "sealed_directory": str(label),
                                           "archive_bytes": len(b"sealed capture"),
                                           "archive_sha256": digest(b"sealed capture"),
                                           "index_sha256": digest(b"sealed index\n")}]}
        write(self.qualification / "qualification.json", self.proof)

    def export(self):
        return portable.export_packet(self.root, self.qualification, self.packet)

    def test_export_and_relocate_without_original_run_or_qualification(self):
        manifest = self.export()
        self.assertEqual(manifest["binary_sha256"], self.history.binary_sha256)
        self.assertEqual(set(p.name for p in self.packet.iterdir()),
                         {"packet.json", "civvis_orders", "observed-context.json", "native-decisions.jsonl",
                          "source-capture-0"})
        relocated = self.root / "relocated"
        self.packet.rename(relocated)
        shutil.rmtree(self.original.parent)
        shutil.rmtree(self.qualification)
        with patch.object(portable.replay, "run_control", return_value={"passed": True}) as control:
            report = portable.replay_packet(self.root, relocated, self.out)
        self.assertTrue(report["passed"])
        self.assertEqual(control.call_count, 2)
        for call in control.call_args_list:
            context, decisions, sources = call.args[:3]
            self.assertEqual(context["processes"], [{"argv": [str(relocated / "civvis_orders"), "--serve"],
                                                    "cwd": str(self.out / "isolated-working-directory")}])
            self.assertEqual(sources, {self.source: relocated / "source-capture-0"})
            self.assertEqual(decisions, self.records)
        for call in self.terminal.select_terminal_records.call_args_list:
            self.assertEqual(call.args[-1], self.context)
        self.assertEqual(report, portable.document(self.out / "portability.json"))

    def test_fewer_than_two_complete_controls_never_export(self):
        self.proof["controls"] = [{"passed": True, "requests": [1, 2]}, {"passed": True, "requests": [1]}]
        write(self.qualification / "qualification.json", self.proof)
        with self.assertRaisesRegex(ValueError, "two completed"):
            self.export()
        self.assertFalse(self.packet.exists())

    def test_damaged_source_leaves_no_partial_packet(self):
        (self.qualification / "source-capture-0" / "bytes.bin").write_bytes(b"broken source")
        with self.assertRaisesRegex(ValueError, "sealed input bytes"):
            self.export()
        self.assertFalse(self.packet.exists())
        self.assertFalse(list(self.root.glob(".native-replay-packet-*")))

    def test_damaged_binary_or_index_never_starts_a_replay(self):
        self.export()
        for name, error in (("civvis_orders", "ledger-published executable"),
                            ("source-capture-0/snapshots.jsonl", "sealed input bytes"),
                            ("native-decisions.jsonl", "receipt bytes")):
            with self.subTest(name=name):
                data = (self.packet / name).read_bytes()
                (self.packet / name).write_bytes(b"different")
                try:
                    with patch.object(portable.replay, "run_control") as control:
                        with self.assertRaisesRegex(ValueError, error):
                            portable.replay_packet(self.root, self.packet, self.out)
                    control.assert_not_called()
                    self.assertFalse(self.out.exists())
                finally:
                    (self.packet / name).write_bytes(data)

    def test_relative_member_and_exact_source_are_enforced(self):
        manifest = self.export()
        for label, source, error in (("../original-run", self.source, "relative sealed"),
                                     ("source-capture-0", "/different", "exact native requests")):
            with self.subTest(label=label, source=source):
                changed = {**manifest, "sealed_captures": [
                    {**manifest["sealed_captures"][0], "label": label, "source": source}]}
                write(self.packet / "packet.json", changed)
                with self.assertRaisesRegex(ValueError, error):
                    portable.replay_packet(self.root, self.packet, self.out)
                self.assertFalse(self.out.exists())

    def test_even_matching_symlinked_program_is_not_a_portable_member(self):
        self.export()
        (self.packet / "civvis_orders").unlink()
        (self.packet / "civvis_orders").symlink_to(self.original)
        with self.assertRaisesRegex(ValueError, "not a local file"):
            portable.replay_packet(self.root, self.packet, self.out)
        self.assertFalse(self.out.exists())

    def test_receipt_cannot_change_the_published_result(self):
        manifest = self.export()
        manifest["terminal"]["result"] = {"won": 1, "turn": 251}
        write(self.packet / "packet.json", manifest)
        with self.assertRaisesRegex(ValueError, "terminal evidence differs"):
            portable.replay_packet(self.root, self.packet, self.out)
        self.assertFalse(self.out.exists())

    def test_control_failure_is_logged_as_a_failure(self):
        self.export()
        with patch.object(portable.replay, "run_control", side_effect=[{"passed": True}, {"passed": False}]):
            report = portable.replay_packet(self.root, self.packet, self.out)
        self.assertFalse(report["passed"])
        self.assertEqual(report, portable.document(self.out / "portability.json"))


if __name__ == "__main__":
    unittest.main()
