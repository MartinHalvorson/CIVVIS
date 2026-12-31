"""A still picture is only a reason to leave the film's screen during actual play."""
import datetime as dt
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent / "recording"))
import film_table


class FrozenScreenTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        folder = Path(temp.name)
        self.screen = folder / "screen.log"
        self.log = folder / "01.log"
        self.events = folder / "events.jsonl"
        self.screen.write_text('{"display":14}\n{"moved":"away","at":100}\n')
        self.log.write_text("recording started\npicture still 101.4 109.0\n")
        self.events.write_text(self.order(102) + self.order(108))

    @staticmethod
    def order(at, kind="watch_action", verb="MOVE_TO"):
        utc = dt.datetime.fromtimestamp(at, dt.timezone.utc).isoformat().replace("+00:00", "Z")
        return json.dumps(dict(kind=kind, verb=verb, relay_utc=utc)) + "\n"

    def frozen(self, now=110):
        return film_table.frozen_away(self.screen, self.log, self.events, now)

    def test_read_complete_lines_and_only_recent_movement(self):
        self.assertTrue(self.frozen())
        self.assertFalse(self.frozen(114))
        self.events.write_text("z" * 50000 + "\n" + self.order(102) + self.order(108) + '{"kind":')
        self.assertTrue(self.frozen())
        for other in (self.order(100), self.order(112), self.order(102), self.order(107, kind="watch_round"),
                      self.order(108, verb="FORTIFY"), self.order(107)[:-1], "bad input\n"):
            with self.subTest(other=other):
                self.events.write_text(self.order(102) + other)
                self.assertFalse(self.frozen())
        self.log.write_text("picture still 101.4 132.0\n")
        self.events.write_text(self.order(102) + self.order(108))
        self.assertFalse(self.frozen(133))

    def test_still_menu_and_moving_or_missing_picture(self):
        self.events.write_text(self.order(106, kind="watch_seat_begin") + self.order(108))
        self.assertFalse(self.frozen())
        self.events.write_text(self.order(103) + self.order(105))
        for line in ["picture moving", "recording started (first frame at 109)", "picture still 107 109", "picture still x"]:
            self.log.write_text("picture still 101.4 109.0\n" + line + "\n")
            self.assertFalse(self.frozen())
        self.log.unlink()
        self.assertFalse(self.frozen())

    def test_only_the_current_transfer_and_recorder_count(self):
        for latest in ['{"moved":"back","at":108}', '{"moved":"away","at":105}', '{"display":12}', '{"moved":"away"}']:
            self.screen.write_text('{"moved":"away","at":100}\n' + latest + "\n")
            self.assertFalse(self.frozen())
        self.screen.write_text('{"moved":"away","at":100}\n{"active":"game","at":108}\n')
        self.assertTrue(self.frozen())
        self.screen.unlink()
        self.assertFalse(self.frozen())

    def test_the_game_is_sent_home_once_and_the_helper_stays(self):
        with mock.patch.object(film_table.subprocess, "Popen") as run, mock.patch.object(film_table.time, "time", return_value=110):
            helper = run.return_value
            helper.poll.return_value = None
            screen = film_table.Screen(["stand-in"], self.screen, events=self.events)
            screen.look(self.log)
            helper.stdin.write.assert_called_once_with(b"follow\n")
            helper.terminate.assert_not_called()
            screen.look()
            helper.terminate.assert_not_called()
            screen.look(self.log)
            screen.look(self.log)
            self.assertEqual(helper.stdin.write.mock_calls, [mock.call(b"follow\n"), mock.call(b"home\n")])
            helper.terminate.assert_not_called()
            screen.close()
            helper.terminate.assert_called_once()
            helper.kill.assert_not_called()


@unittest.skipUnless(sys.platform == "darwin" and shutil.which("swift"), "requires macOS")
class PictureWatchTest(unittest.TestCase):
    def test_an_actual_luma_plane_with_padding_noise_and_gradual_change(self):
        # Run against the recorder before AppKit starts. No screen access.
        program = """
import CoreVideo
import Foundation
var pixels: CVPixelBuffer?
let format = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
let align = [kCVPixelBufferBytesPerRowAlignmentKey: 256] as CFDictionary
precondition(CVPixelBufferCreate(nil, 192, 108, format, align, &pixels) == kCVReturnSuccess)
let plane = pixels!
var probe = PictureWatch()
func paint(_ value: Int32, _ time: Double) {
    CVPixelBufferLockBaseAddress(plane, [])
    let stride = CVPixelBufferGetBytesPerRowOfPlane(plane, 0)
    for y in 0..<108 {
        let row = CVPixelBufferGetBaseAddressOfPlane(plane, 0)!.advanced(by: y * stride)
        memset(row, value, 192)
        memset(row.advanced(by: 192), Int32(time) * 20, stride - 192)
    }
    CVPixelBufferUnlockBaseAddress(plane, [])
    probe.see(plane, at: time)
}
precondition(probe.still(at: 0) == nil)
paint(60, 1)
paint(61, 3)
paint(60, 6.9)
precondition(probe.still(at: 6.9) == nil)
precondition(probe.still(at: 7) == 1)
precondition(probe.still(at: 8) == nil)
precondition(probe.still(at: 9) == 1)
paint(65, 9.5)
paint(69, 10)
precondition(probe.still(at: 11) == nil)
precondition(probe.still(at: 16) == 10)
exit(0)
"""
        run = subprocess.run(["swift", "-swift-version", "5", "-"], input=program + film_table.SOURCE.read_text(),
                             text=True, capture_output=True, timeout=90)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("picture moving", run.stdout)


if __name__ == "__main__":
    unittest.main()
