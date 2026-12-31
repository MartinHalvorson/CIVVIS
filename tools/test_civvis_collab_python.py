#!/usr/bin/env python3
"""A background service never starts with a Python from a temporary folder."""
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civvis_collab as collab  # noqa: E402


@unittest.skipIf(os.name == "nt", "a link needs a privilege on Windows")
class ServicePythonTest(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        # This test's own folder stands under the real temporary one, so each
        # test says which part of it counts as temporary.
        self.passing, self.lasting = self.root / "passing", self.root / "lasting"
        for made in (self.passing, self.lasting):
            made.mkdir()
        (self.lasting / "python3.12").write_text("")

    def python(self, started_by: Path) -> str:
        real = os.path.realpath

        def realpath(name, **kwargs):
            # Of the usual temporary folders only `passing` is one here.
            if str(name) in ("/tmp", "/var/tmp", "/var/folders"):
                return real(self.passing)
            return real(name, **kwargs)

        with patch.object(collab.sys, "executable", str(started_by)), \
                patch.object(collab.tempfile, "gettempdir", lambda: str(self.passing)), \
                patch.object(collab.os.path, "realpath", realpath):
            return collab.service_python()

    def test_a_link_in_a_temporary_folder_is_followed_out_of_it(self) -> None:
        link = self.passing / "python3"
        link.symlink_to(self.lasting / "python3.12")
        self.assertEqual(self.python(link), str(self.lasting / "python3.12"))

    def test_a_chain_of_links_stops_at_the_first_lasting_name(self) -> None:
        kept = self.lasting / "python3"
        kept.symlink_to(self.lasting / "python3.12")
        environment = self.passing / "env"
        environment.mkdir()
        (environment / "python3").symlink_to(kept)
        (environment / "python").symlink_to("python3")
        self.assertEqual(self.python(environment / "python"), str(kept))

    def test_a_lasting_link_is_kept_as_it_is(self) -> None:
        kept = self.lasting / "python3"
        kept.symlink_to(self.lasting / "python3.12")
        self.assertEqual(self.python(kept), str(kept))

    def test_without_a_way_out_the_name_stays(self) -> None:
        program = self.passing / "python3"
        program.write_text("")
        self.assertEqual(self.python(program), str(program))

    def test_the_services_are_written_with_it(self) -> None:
        with patch.object(collab, "service_python", lambda: "/lasting/python3"):
            plist = collab.macos_memguard_plist(Path("/guard.py")).decode()
        self.assertIn("<string>/lasting/python3</string>", plist)


if __name__ == "__main__":
    unittest.main()
