"""What nobody sees costs nothing: endless motion is the compositor's, a covered page is out of sight, and an unseen world's clocks rest."""
import json
import re
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STRANGE = (ROOT / "web/assets/app_debugger.js").read_text(encoding="utf-8")
STYLED = [ROOT / "web/index.html", *sorted((ROOT / "web/assets").glob("*.js"))]
# What the compositor moves by itself. Anything else has the page styled,
# painted and laid in layers again for every picture, for as long as it runs.
COMPOSITED = {"opacity", "transform", "translate", "scale", "rotate"}
# Seen only while a page or a branch is being made.
PASSING = {"dbg-at-work", "worldTransitionDots"}


def keyframes(text):
    """Each @keyframes of a style sheet by name, and the properties it changes."""
    found = {}
    for start in re.finditer(r"@keyframes\s+([\w-]+)\s*\{", text):
        depth, at = 1, start.end()
        while depth:
            depth += {"{": 1, "}": -1}.get(text[at], 0)
            at += 1
        steps = re.findall(r"\{([^{}]*)\}", text[start.end():at - 1])
        found[start[1]] = {line.split(":")[0].strip() for step in steps for line in step.split(";") if ":" in line}
    return found


class Rest(unittest.TestCase):
    def test_endless_motion_is_left_to_the_compositor(self):
        seen = 0
        for page in STYLED:
            text = page.read_text(encoding="utf-8")
            moves = keyframes(text)
            for rule in re.findall(r"animation:\s*([^;]*\binfinite\b[^;]*);", text):
                name = next(word for word in rule.split() if word in moves)
                seen += 1
                with self.subTest(page=page.name, animation=name):
                    self.assertTrue(name in PASSING or moves[name] <= COMPOSITED, f"{name} changes {sorted(moves[name])}")
        self.assertGreater(seen, 6)

    def test_a_page_under_a_split_is_out_of_sight_once_the_split_is_shown(self):
        self.assertIn("html.dbg-covered :is(#maparea, #side, #moments, #buildmark) { visibility: hidden; }", STRANGE)
        # Not while the halves load: the window shows the page until they are there.
        self.assertIn('toggle("dbg-covered", debugSplit !== null && debugSplit.shown === true);', STRANGE)
        self.assertIn("html.strange #debugbar .dbg-travel { display: none; }", STRANGE)

    @unittest.skipUnless(shutil.which("node"), "needs node")
    def test_an_unseen_worlds_clocks_rest_and_nothing_else_waits(self):
        at = STRANGE.index("    const frame = window.requestAnimationFrame;\n")
        clocks = STRANGE[at:STRANGE.index("\n    };\n", at) + 8]
        done = subprocess.run([shutil.which("node"), "--input-type=module", "-e", """
            const asked = [], rested = [], window = {requestAnimationFrame: work => asked.push(work.name)};
            const STRANGE_UNSEEN_TICK_MS = 250, setTimeout = (work, ms) => { rested.push(ms); work(); };
            let unseen = false; const headless = () => unseen;
            let animTick = function animTick() {};
            """ + clocks + """
            const ask = () => { asked.length = rested.length = 0;
              for (const work of [animTick, function specFrame() {}, function shown() {}]) window.requestAnimationFrame(work);
              return [[...asked], [...rested]]; };
            const seen = ask(); unseen = true;
            console.log(JSON.stringify([seen, ask()]));"""], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr)
        seen, unseen = json.loads(done.stdout)
        self.assertEqual(seen, [["animTick", "specFrame", "shown"], []])
        self.assertEqual(unseen, [["animTick", "specFrame", "shown"], [250, 250]])


if __name__ == "__main__":
    unittest.main()
