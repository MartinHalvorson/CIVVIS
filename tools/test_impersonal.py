#!/usr/bin/env python3
"""`tools/impersonal.py`: what it writes passes the check, and the evidence
still says what it said (no byte moved, every recorded digest follows, every
self-hashed record verifies)."""

from __future__ import annotations

import contextlib
import gzip
import hashlib
import io
import json
import lzma
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import impersonal  # noqa: E402
import test_no_personal_information as rules  # noqa: E402

GIVEN, FAMILY, FLEET = rules.GIVEN, rules.FAMILY, rules.FLEET
HOME = "/Users" "/" + FLEET + "-mbp-m5-max-128"


def signed(record: dict) -> dict:
    canonical = json.dumps(record, sort_keys=True, separators=(",", ":")).encode()
    return dict(record, sha256=hashlib.sha256(canonical).hexdigest())


def verifies(record: dict) -> bool:
    unsigned = {key: value for key, value in record.items() if key != "sha256"}
    return signed(unsigned)["sha256"] == record["sha256"]


def tar_of(members, uname: str = "") -> bytes:
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w") as archive:
        for name, body in members:
            info = tarfile.TarInfo(name)
            info.size, info.uname = len(body), uname
            archive.addfile(info, io.BytesIO(body))
    return out.getvalue()


def members_of(name: str, packed: bytes) -> dict:
    with tarfile.open(fileobj=io.BytesIO(impersonal.unpack(name, packed))) as archive:
        return {member.name: archive.extractfile(member).read() for member in archive.getmembers()}


class TheRewrite(unittest.TestCase):
    def test_every_stand_in_is_as_long_as_what_it_replaces_and_passes_the_check(self):
        for text, want in (
            (HOME + "/civvis-civ6-runs/x", "/Users/machine-mbp-m5-max-128/civvis-civ6-runs/x"),
            ("/Users" "/" + GIVEN + "/CIVVIS", "/Users/civvis/CIVVIS"),
            ("/Users" "/ada/run and /Users" "/lovelace-air/run", "/Users/xxx/run and /Users/machine00000/run"),
            ("C:\\Users" "\\" + GIVEN + "\\Documents", "C:\\Users\\civvis\\Documents"),
            ("C:\\\\Users" "\\\\adalovelace\\\\x", "C:\\\\Users\\\\machine0000\\\\x"),
            (GIVEN + "s-m4-air", "machine-m4-air"),
            (GIVEN.capitalize() + "'s M4 Air", "The op's M4 Air"),
            (GIVEN.capitalize() + "s-MacBook-Pro.local", "Machine-MacBook-Pro.local"),
            (GIVEN.capitalize() + " asked for it", "The op asked for it"),
            (GIVEN.capitalize() + " " + FAMILY.capitalize(), "The CIVVIS owner"),
            ("by @" + GIVEN.capitalize() + FAMILY.capitalize() + " in", "by @Civvis-operator in"),
            ("https://github.com/" + GIVEN.capitalize() + FAMILY.capitalize() + "/CIVVIS/pull/7",
             "https://github.com/OWNER----------/CIVVIS/pull/7"),
            ("git@github.com:" "ada/CIVVIS.git", "git@github.com:ooo/CIVVIS.git"),
            ("ada.lovelace@" "gmail.com wrote", "noreplyxxxxx@x.invalid wrote"),
            ("someone@" "live.com", "noreply@xxx.test"),
            (FLEET + "-9985", "machine-9985"),
            ("com." + FLEET + ".civvis-keepplaying", "com.machine.civvis-keepplaying"),
        ):
            got = impersonal.rewritten(text.encode()).decode()
            self.assertEqual(got, want)
            self.assertEqual(len(got), len(text))
            settled = got.encode()
            self.assertIs(impersonal.rewritten(settled), settled)
            self.assertEqual(list(rules.findings(got.encode())), [], got)

    def test_what_is_not_personal_is_the_same_object(self):
        for text in (
            GIVEN.capitalize() + " Luther", "LEADER_JOSE_DE_SAN_" + GIVEN.upper(), "Jose de San " + GIVEN.capitalize(),
            "285244636+" + FLEET + "-1@users.noreply.github.com", "/Users/civvis/CIVVIS", "/Users/Shared/x",
            "/Users/runner/work", "https://civvis.ai/github/pull/7", "https://github.com/someone/CIVVIS",
            "https://example.com/users/ada", "noreply@anthropic.com", "a turn of the game",
        ):
            data = text.encode()
            self.assertIs(impersonal.rewritten(data), data, text)

    def test_a_megabyte_of_name_characters_before_a_mailbox_is_read_once(self):
        data = b"." * (1 << 20) + ("ada@" "gmail.com").encode() + b"." * 64
        out = impersonal.rewritten(data)
        self.assertEqual(len(out), len(data))
        self.assertEqual(list(rules.findings(out)), [])


class TheSweep(unittest.TestCase):
    def evidence(self) -> dict:
        capture = ('{"kind":"orders_channel","path":"' + HOME + '/r/orders.sqlite"}\n').encode() + b'{"kind":"turn"}\n' * 40
        decision = signed({"binary": HOME + "/bin/civvis_orders", "turn": 1})
        decisions = (json.dumps(decision, sort_keys=True) + "\n").encode()
        index = b'{"append_bytes":%d,"id":0,"offset":0,"parent":null,"total_bytes":%d}\n' % (len(capture), len(capture))
        inner = {"capture_sha256": impersonal.sha(capture), "decisions_sha256": impersonal.sha(decisions),
                 "record": decision["sha256"]}
        stream = tar_of([("run/bytes.bin", capture), ("run/snapshots.jsonl", index), ("run/decisions.jsonl", decisions),
                         ("run/manifest.json", json.dumps(inner).encode())], uname=FLEET)
        archive = lzma.compress(stream)
        events = gzip.compress(("cwd " + HOME + "\n").encode() * 20)
        loose = (json.dumps(signed({"host": FLEET + "-mbp-m5-max-128", "archive": impersonal.sha(archive)}),
                            sort_keys=True) + "\n").encode()
        manifest = json.dumps({"archive": impersonal.sha(archive), "stream": impersonal.sha(stream),
                               "events": impersonal.sha(events), "loose": impersonal.sha(loose),
                               "capture": impersonal.sha(capture)}, indent=1).encode()
        return {"study.native.tar.xz": archive, "study.events.jsonl.gz": events, "study.loose.jsonl": loose,
                "study.json": manifest, "study.md": b"The manifest is " + impersonal.sha(manifest).encode() + b".\n"}

    def test_the_evidence_still_says_what_it_said(self):
        before = self.evidence()
        after, moved = impersonal.sweep(before)
        for name, data in after.items():
            found = (rules.findings(data) if impersonal.kind_of(name) == "plain"
                     else rules.archive_findings(name, io.BytesIO(data)))
            self.assertEqual(list(found), [], name)
        inside = members_of("study.native.tar.xz", after["study.native.tar.xz"])
        was = members_of("study.native.tar.xz", before["study.native.tar.xz"])
        # No byte moved: the capture is as long as it was and its index still describes it.
        self.assertEqual(len(inside["run/bytes.bin"]), len(was["run/bytes.bin"]))
        self.assertEqual(inside["run/snapshots.jsonl"], was["run/snapshots.jsonl"])
        # The record is signed again, and the manifest beside it cites the new members and the new record.
        decision = json.loads(inside["run/decisions.jsonl"])
        self.assertTrue(verifies(decision))
        self.assertNotEqual(decision["sha256"], json.loads(was["run/decisions.jsonl"])["sha256"])
        inner = json.loads(inside["run/manifest.json"])
        self.assertEqual(inner, {"capture_sha256": impersonal.sha(inside["run/bytes.bin"]),
                                 "decisions_sha256": impersonal.sha(inside["run/decisions.jsonl"]),
                                 "record": decision["sha256"]})
        # Outside the archive: its packed digest, its stream's, a member's, the gzip's, the loose record's.
        manifest = json.loads(after["study.json"])
        archive = after["study.native.tar.xz"]
        loose = json.loads(after["study.loose.jsonl"])
        self.assertTrue(verifies(loose))
        self.assertEqual(loose["archive"], impersonal.sha(archive))
        self.assertEqual(manifest, {
            "archive": impersonal.sha(archive), "stream": impersonal.sha(impersonal.unpack("a.tar.xz", archive)),
            "events": impersonal.sha(after["study.events.jsonl.gz"]), "loose": impersonal.sha(after["study.loose.jsonl"]),
            "capture": impersonal.sha(inside["run/bytes.bin"]),
        })
        self.assertIn(impersonal.sha(after["study.json"]).encode(), after["study.md"])
        self.assertIn(impersonal.sha(before["study.native.tar.xz"]), moved)
        # And it is done: a second sweep finds nothing.
        again, moved_again = impersonal.sweep(after)
        self.assertEqual(moved_again, {})
        for name in after:
            self.assertIs(again[name], after[name], name)

    def test_what_needs_nothing_is_handed_back_untouched(self):
        clean = {"notes.md": b"nothing here\n", "log.txt.gz": gzip.compress(b"/Users/civvis/run\n"),
                 "run.tar.xz": lzma.compress(tar_of([("log.txt", b"turn 1\n")]))}
        after, moved = impersonal.sweep(clean)
        self.assertEqual(moved, {})
        for name in clean:
            self.assertIs(after[name], clean[name], name)

    def test_the_command_rewrites_in_place_and_check_only_says_so(self):
        with tempfile.TemporaryDirectory() as scratch:
            for name, data in self.evidence().items():
                (Path(scratch) / name).write_bytes(data)
            kept = {path.name: path.read_bytes() for path in Path(scratch).iterdir()}
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(impersonal.main(["--check", scratch]), 1)
            self.assertEqual({path.name: path.read_bytes() for path in Path(scratch).iterdir()}, kept)
            with contextlib.redirect_stdout(io.StringIO()) as said:
                self.assertEqual(impersonal.main([scratch]), 0)
            self.assertIn("5 file(s) read, 5 rewritten", said.getvalue())
            self.assertEqual(sorted(path.name for path in Path(scratch).iterdir()), sorted(kept))
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(impersonal.main(["--check", scratch]), 0)


if __name__ == "__main__":
    unittest.main()
