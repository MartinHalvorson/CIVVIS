"""Exercise the Premier reference check without a network or a shared document."""
import contextlib
import hashlib
import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_qualify as qualifier  # noqa: E402
import civ6_cpl_reference as reference  # noqa: E402


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


class Rulebook(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.source = Path(temporary.name) / "rules.txt"
        self.raw = "Summary\nCafé\nChoices\nRed green\nScoring\nTen points".encode()
        self.source.write_bytes(self.raw)
        sections = {"Summary": digest("Summary Café".encode()),
                    "Choices": digest(b"Choices Red green"),
                    "Scoring": digest(b"Scoring Ten points")}
        replacement = patch.dict(reference.SECTIONS, sections, clear=True)
        replacement.start()
        self.addCleanup(replacement.stop)

    def test_offline_receipt_is_bound_to_the_original_bytes(self):
        alternate = "\ufeff Summary\r\n  Cafe\u0301\n\nChoices\nRed\tgreen\nScoring\nTen\npoints\n".encode()
        with patch.object(reference, "urlopen", side_effect=AssertionError("unexpected network")):
            self.assertEqual(reference.check(None), {"checked": False})
            result = reference.check(str(self.source))
            self.source.write_bytes(alternate)
            same = reference.check(str(self.source))
        self.assertTrue(result["checked"])
        self.assertEqual(result["sections"], 3)
        self.assertEqual(result["source"], "file")
        self.assertEqual(result["export_sha256"], digest(self.raw))
        self.assertEqual(same["export_sha256"], digest(alternate))

    def test_changed_sections_are_identified_in_order(self):
        self.source.write_bytes(self.raw.replace(b"Red", b"Blue") + b"!")
        with self.assertRaisesRegex(ValueError, "changed in Choices, Scoring"):
            reference.check(str(self.source))

    def test_reordered_missing_duplicate_foreign_headings_and_bad_inputs_fail(self):
        for raw in (b"", b" \t", b"x" * (reference.LIMIT + 1), b"\xff", b"New\n" + self.raw,
                    self.raw.replace(b"Scoring", b"Scores"), self.raw + b"\nScoring",
                    b"Summary\nScoring\nChoices"):
            with self.subTest(size=len(raw)), self.assertRaises(ValueError):
                reference.summarize(raw)

    def test_online_uses_only_the_official_public_text_export(self):
        with patch.object(reference, "urlopen", return_value=io.BytesIO(self.raw)) as fetch:
            result = reference.check("current")
        fetch.assert_called_once_with(reference.DOCUMENT + "export?format=txt", timeout=25)
        self.assertEqual(result["source"], "current")
        self.assertEqual(result["export_sha256"], digest(self.raw))
        with patch.object(reference, "urlopen", side_effect=TimeoutError("unreachable")):
            with self.assertRaisesRegex(OSError, "unreachable"):
                reference.check("current")

    def test_qualifier_checks_the_reference_before_running_games_or_tests(self):
        args = ["qualify", "--database", str(self.source), "--cli", str(self.source),
                "--opening", str(self.source.parent), "--rulebook", str(self.source)]
        with patch.object(sys, "argv", args), patch.object(qualifier, "qualify", return_value={}) as run:
            self.assertTrue(qualifier.main()["rulebook"]["checked"])
            self.source.write_bytes(self.raw + b" changed")
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                qualifier.main()
            run.assert_called_once()
        with patch.object(sys, "argv", args[:-2]), patch.object(qualifier, "qualify", return_value={}):
            self.assertEqual(qualifier.main()["rulebook"], {"checked": False})


if __name__ == "__main__":
    unittest.main()
