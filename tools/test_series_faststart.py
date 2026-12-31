"""Only the staged MP4 from the series mixer may be moved in place."""
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent / "recording"))
import series_faststart as fast  # noqa: E402
import series_video as video  # noqa: E402


def box(tag, body, wide=False):
    if wide:
        return struct.pack(">I4sQ", 1, tag, len(body) + 16) + body
    return struct.pack(">I4s", len(body) + 8, tag) + body


def index(offsets, wide=False, *, copies=1, extra=b"", count=None):
    tag, fmt = (b"co64", ">Q") if wide else (b"stco", ">I")
    table = struct.pack(">II", 0, len(offsets) if count is None else count)
    table += b"".join(struct.pack(fmt, n) for n in offsets)
    stbl = box(b"stbl", box(b"free", b"stco in an unrelated box") + box(tag, table) + extra)
    track = box(b"trak", box(b"mdia", box(b"minf", stbl)))
    return box(b"moov", track * copies)


HEAD = box(b"ftyp", b"isom" * 5)
PAYLOAD = bytes(range(256)) * 8


class SingleCopy(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.work = Path(folder.name)
        self.partial = self.work / "video.mp4"

    def test_preserves_all_media_and_only_moves_offsets(self):
        for wide in (False, True):
            body = box(b"mdat", PAYLOAD, wide)
            base = len(HEAD) + (16 if wide else 8)
            old = [base, base + 13, base + 119, base + len(PAYLOAD) - 1]
            before = index(old, wide)
            after = index([n + len(before) for n in old], wide)
            for block in [71, len(before), 513, len(body) + 1]:
                with self.subTest(block=block, wide=wide), patch.object(fast, "BLOCK", block):
                    self.partial.write_bytes(HEAD + body + before)
                    fast.finish(self.work)
                    self.assertEqual(self.partial.read_bytes(), HEAD + after + body)
                    self.assertEqual(list(self.work.iterdir()), [self.partial])
                    fast.finish(self.work)
                    self.assertEqual(self.partial.read_bytes(), HEAD + after + body)

    def test_64_bit_offsets_stay_exact_beyond_four_gib(self):
        start = 2**32 - 10
        old = index([start, start + 100, start + 1280], wide=True)
        shifted = [n + len(old) for n in (start, start + 100, start + 1280)]
        self.assertEqual(fast.shifted_index(old, start, start + 1400), index(shifted, wide=True))
        with self.assertRaisesRegex(ValueError, "overflowing"):
            fast.shifted_index(index([start]), start, start + 1400)

    def test_rejects_invalid_tables_and_unknown_layouts_before_moving_any_bytes(self):
        data = HEAD + box(b"mdat", PAYLOAD)
        start = len(HEAD) + 8
        for suffix in [
            index([start - 2]), index([len(data)]), index([]), index([start, start]),
            index([start], count=2), index([start], copies=2), index([start], copies=0),
            index([start], extra=box(b"saio", b"")), index([start], extra=box(b"co64", b"")),
            index([start])[:-1], box(b"free", b"bad") + index([start]),
        ]:
            self.partial.write_bytes(data + suffix)
            with self.assertRaises(ValueError):
                fast.finish(self.work)
            self.assertEqual(self.partial.read_bytes(), data + suffix)

    def test_refuses_a_link_to_an_existing_movie(self):
        movie = self.work / "original.mp4"
        content = HEAD + box(b"mdat", PAYLOAD) + index([len(HEAD) + 8])
        movie.write_bytes(content)
        self.partial.symlink_to(movie)
        with self.assertRaises(OSError):
            fast.finish(self.work)
        self.partial.unlink()
        self.partial.hardlink_to(movie)
        with self.assertRaisesRegex(ValueError, "private"):
            fast.finish(self.work)
        self.assertEqual(movie.read_bytes(), content)

    def test_verification_detects_damaged_media(self):
        self.partial.write_bytes(HEAD + box(b"mdat", PAYLOAD) + index([len(HEAD) + 8]))
        sync = fast.os.fsync

        def corrupt(fd):
            sync(fd)
            fast.os.pwrite(fd, b"changed", self.partial.stat().st_size - 8)

        with patch.object(fast.os, "fsync", corrupt), self.assertRaisesRegex(ValueError, "integrity"):
            fast.finish(self.work)

    def test_failed_index_check_stays_in_scratch(self):
        self.partial.write_bytes(HEAD + box(b"mdat", PAYLOAD) + index([0]))
        target = self.work / "published" / "full.mp4"
        with patch.object(video, "mixer", return_value="mix"), patch.object(video.subprocess, "run") as run:
            run.return_value.returncode = 0
            run.return_value.stdout = '{"seconds":33}'
            with self.assertRaises(ValueError):
                video.mix(self.work, [{"from": 0, "to": 33}], target, video.MBPS, one_copy=True)
        self.assertTrue(json.loads((self.work / "plan.json").read_text())["oneCopy"])
        self.assertFalse(target.exists())
        self.assertTrue(self.partial.exists())


if __name__ == "__main__":
    unittest.main()
