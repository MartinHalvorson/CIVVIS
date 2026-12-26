"""Release builds identify library searches without packaging Rust symbols."""
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_planner as release  # noqa: E402
from test_workshop_planner import blob, section  # noqa: E402


class SearchBuild(unittest.TestCase):
    def test_build_keeps_names_for_translation(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(release.shutil, "which", return_value=True), \
                patch.object(release.worker, "build", side_effect=OSError("stop before Cargo")) as build:
            with self.assertRaisesRegex(OSError, "stop before Cargo"):
                release.compile_and_test(1, Path(tmp))
            build.assert_called_once_with(Path(tmp) / "orders.wasm", 1, symbols=True)

    @unittest.skipUnless(shutil.which("node"), "needs Node to validate the module")
    def test_only_selected_searches_reach_the_receipt(self):
        # The fourth function has memcmp's signature. Text in the heap and
        # names of unrelated functions must not affect the list of bindings.
        fake = b"F[8]=D.X.memchr"
        marker = b"build_only_name"
        binary = (b"\0asm\1\0\0\0"
                  + section(1, bytes.fromhex("03 60 01 7f 01 7f 60 00 01 7f 60 03 7f 7f 7f 01 7f"))
                  + section(3, b"\x04\0\0\1\2")
                  + section(5, b"\x01\0\1")
                  + section(7, b"\x04\x05input\0\0\x06decide\0\1\x0aoutput_len\0\2\x06memory\2\0")
                  + section(10, b"\x04" + blob(b"\0A\0\x0b") * 4)
                  + section(11, b"\x01\0A\0\x0b" + blob(fake)))
        def named(name):
            names = b"\x02\0" + blob(marker) + b"\x03" + blob(name)
            return binary + section(0, blob(b"name") + section(1, names))

        self.assertEqual(release.search_helpers(release.planner.render(binary)), [])
        # bcmp only promises zero or nonzero. Keep the original function.
        self.assertEqual(release.search_helpers(release.planner.render(named(b"bcmp"))), [])
        pages = release.planner.render(named(b"memcmp"))
        self.assertEqual(release.search_helpers(pages), ["memcmp"])
        self.assertFalse(any(marker.decode() in page for page in pages.values()))
