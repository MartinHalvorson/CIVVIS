"""The native seat label identifies the rendered controller, not its config."""
import hashlib
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

from civ6_control import install

AGENT = "CivvisControlAgent.lua"
STAMP = re.compile(r'^\s*AgentBodySha256 = "([a-f0-9]{64})",$', re.MULTILINE)


class AgentIdentityTest(unittest.TestCase):
    def _verify(self, path: Path, expected_body: str) -> str:
        deployed = path.read_text(encoding="utf-8")
        self.assertTrue(deployed.endswith(expected_body))
        prefix = deployed[:-len(expected_body)]
        fingerprints = STAMP.findall(prefix)
        self.assertEqual(fingerprints, [hashlib.sha256(expected_body.encode("utf-8")).hexdigest()])
        return fingerprints[0]

    def test_native_configs_share_body_identity_not_prelude(self):
        body = install.agent_body()
        with tempfile.TemporaryDirectory() as tmp:
            first, second = (Path(tmp) / name for name in ("original", "another-run"))
            a = {"RunTag": "native-original", "Play": True, "CivvisDecides": True}
            b = {"RunTag": "native-another-run", "Play": True, "CivvisDecides": True,
                 "AgentBodySha256": "0" * 64}
            with patch.object(install, "check_syntax", return_value=None):
                install._write_mod(first, a)
                install._write_mod(second, b)
            self.assertNotEqual((first / AGENT).read_bytes(), (second / AGENT).read_bytes())
            self.assertEqual(self._verify(first / AGENT, body), self._verify(second / AGENT, body))
            self.assertEqual(b["AgentBodySha256"], "0" * 64, "the renderer must not mutate caller settings")
            heartbeat = first / "CivvisControlHeartbeat.lua"
            self.assertNotIn("AgentBodySha256", heartbeat.read_text(encoding="utf-8"))

    def test_multiple_seat_copies_report_the_same_body(self):
        body = install.agent_body()
        with tempfile.TemporaryDirectory() as tmp, patch.object(install, "check_syntax", return_value=None):
            target = Path(tmp) / "mod"
            install._write_mod(target, {"RunTag": "hotseat-proof", "Hotseat": True,
                                        "HotseatSeats": [1, 2], "RequireHarness": True,
                                        "HarnessRun": "host-test"})
            copies = [target / (install.HOTSEAT_AGENT.format(seat=seat) + ".lua") for seat in (1, 2)]
            self.assertNotEqual(copies[0].read_bytes(), copies[1].read_bytes())
            self.assertEqual(self._verify(copies[0], body), self._verify(copies[1], body))

    def test_digest_tracks_the_rendered_body(self):
        versions = ("-- First comment\nlocal sample = 1\n", "-- Another comment\nlocal sample = 1\n",
                    "-- Same comment\nlocal sample = 2\n")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "source"
            src.mkdir()
            observed = []
            with patch.object(install, "MOD_SOURCE", src), patch.object(install, "check_syntax", return_value=None):
                # This one local has no collision. Its shortened prefix, like
                # the literal, is part of the bytes covered by the stamp.
                name = "sample"[:install.AGENT_NAME_LETTERS]
                for idx, (source, value) in enumerate(zip(versions, (1, 1, 2), strict=True)):
                    (src / AGENT).write_text(source, encoding="utf-8")
                    target = root / str(idx)
                    install._write_mod(target, {})
                    observed.append(self._verify(target / AGENT, f"local {name}={value}\n"))
            self.assertEqual(observed[0], observed[1])
            self.assertNotEqual(observed[1], observed[2])


if __name__ == "__main__":
    unittest.main()
