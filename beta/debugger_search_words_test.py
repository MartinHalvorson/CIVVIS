"""What the downloaded program says where only the website can play ahead.

It serves the AI Debugger and Moneyball with one engine, and both play futures on copies of it. A player who
pressed Search read "The engine could not begin this search: /autosearch returned HTTP 404"."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

PAGE = (Path(__file__).resolve().parent.parent / "web/assets/app_debugger.js").read_text(encoding="utf-8")
APP = (Path(__file__).resolve().parent.parent / "web/assets/app.js").read_text(encoding="utf-8")


def said(what, why):
    at = PAGE.index("function debugCopiesRefused(")
    function = PAGE[at:PAGE.index("\n}\n", at) + 3]
    script = f"{function}console.log(JSON.stringify(debugCopiesRefused({json.dumps(what)}, {json.dumps(why)})))"
    done = subprocess.run(["node", "-"], input=script, capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "needs Node")
class WhereItRuns(unittest.TestCase):
    def test_a_program_without_the_address_names_the_website_and_no_error_code(self):
        for what, path in (("Autosearch", "/autosearch"), ("Autosearch", "/forks"), ("Moneyball", "/forks")):
            words = said(what, f"{path} returned HTTP 404")
            self.assertTrue(words.startswith(f"{what} plays many futures at once"), words)
            self.assertIn("the downloaded program cannot make them. It runs on civvis.ai", words)
            self.assertNotRegex(words, "HTTP|404|/")

    def test_any_other_reason_is_still_given(self):
        self.assertIn("(the tab has no room left)", said("Moneyball", "the tab has no room left"))


class EveryPlaceAsks(unittest.TestCase):
    def test_the_climb_the_copies_and_moneyball(self):
        self.assertEqual(PAGE.count("debugCopiesRefused(\"Autosearch\""), 2)
        self.assertEqual(PAGE.count("debugCopiesRefused(\"Moneyball\""), 1)

    def test_the_error_it_reads_is_the_one_a_request_throws(self):
        self.assertIn("throw new Error(`${url} returned HTTP ${response.status}`)", APP)


if __name__ == "__main__":
    unittest.main()
