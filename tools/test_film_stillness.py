"""The recorder says when the picture has stood still."""
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "recording"))
import film_table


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
