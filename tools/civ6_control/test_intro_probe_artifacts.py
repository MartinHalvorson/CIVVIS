"""Exercise native intro archival limits without taking desktop captures."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from civ6_control import intro_probe_artifacts as artifacts


def write_pair(path, retry):
    path.write_bytes(f"frame {retry}".encode())
    artifacts.button_crop(path).write_bytes(f"crop {retry}".encode())


class IntroProbeArtifactsTest(unittest.TestCase):
    def test_stalled_attempt_keeps_sampled_evidence_and_the_last_two_pairs(self):
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = artifacts.IntroProbeArtifacts(root, 2)
            for retry in range(20):
                with archive.probe(retry) as path:
                    write_pair(path, retry)
                scratch_pngs = list(root.glob(".intro-probes-*/*.png"))
                self.assertLessEqual(len(scratch_pngs), 4)
            archive.close()
            expected = {0, 1, 8, 16, 18, 19}
            self.assertEqual({p.name for p in root.iterdir()}, {
                f"leader-intro-attempt2-{i}{suffix}" for i in expected
                for suffix in (".png", "-begin-game-crop.png")
            })
            for i in expected:
                p = root / f"leader-intro-attempt2-{i}.png"
                self.assertEqual(p.read_bytes(), f"frame {i}".encode())
                self.assertEqual(artifacts.button_crop(p).read_bytes(), f"crop {i}".encode())

    def test_missing_later_capture_keeps_last_available_evidence(self):
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = artifacts.IntroProbeArtifacts(root, 1)
            for retry in range(5):
                with archive.probe(retry) as path:
                    if retry <= 3:
                        write_pair(path, retry)
            archive.close()
            for i in range(4):
                self.assertTrue((root / f"leader-intro-attempt1-{i}.png").is_file())
            self.assertFalse(any(root.glob("*-4*.png")))
            self.assertFalse(any(root.glob(".intro-probes-*")))

    def test_scratch_failure_leaves_the_existing_capture_path_available(self):
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = artifacts.IntroProbeArtifacts(root, 1)
            with patch.object(artifacts, "TemporaryDirectory", side_effect=OSError("unwritable")) as make:
                for retry in (2, 3):
                    with archive.probe(retry) as path:
                        self.assertEqual(path.parent, root)
                        write_pair(path, retry)
                make.assert_called_once()
            archive.close()
            self.assertEqual(len(list(root.glob("*.png"))), 4)

    def test_reused_run_directory_never_prunes_preexisting_captures(self):
        with TemporaryDirectory() as temporary:
            root = Path(temporary)
            kept = root / "leader-intro-attempt1-7.png"
            kept.write_bytes(b"from earlier attempt")
            archive = artifacts.IntroProbeArtifacts(root, 1)
            for i in (7, 8, 9, 10):
                with archive.probe(i) as path:
                    write_pair(path, i)
            archive.close()
            self.assertEqual(kept.read_bytes(), b"from earlier attempt")


if __name__ == "__main__":
    unittest.main()
