#!/usr/bin/env python3
"""A reload gives a played game back.

    python3 beta/comeback_test.py

The engine is in the page, so a reload ends the game. In the AI Debugger a game
taken to turn 138 had no save at all, since the engine names a save due for the
turns the player ends and not for those a Civ AI plays, and the page came back
on turn 1 of another world with no word of it; the first turn ended there took
the place of the only save there was (2026-12-27). `beta/shim.js` runs here in
Chrome on the engine's stand-in of `shim_test.py`, whose game is one played.
"""

from __future__ import annotations

import functools
import pathlib
import shutil
import socketserver
import sys
import tempfile
import threading
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import headless  # noqa: E402
import shim_test  # noqa: E402

LOAD = '    } else if (message.path === "/load") {\n'
STATE = '    } else if (message.path.startsWith("/state") && watched(message.path)) {\n'
# A game of the player's own, of the seed and civilization the address names
# (the page asks for its first world with `/new`): `/debug` plays or goes back.
GAME = """    } else if (message.path === "/save") {
      answer = { game: { ...window.table } };
    } else if (message.path === "/load") {
      window.table = JSON.parse(message.body).game.game;
      answer = { ...window.table, error: null };
    } else if (["/state", "/debug", "/new"].includes(message.path.split("?")[0])) {
      const asked = JSON.parse(message.body || "{}");
      if (asked.op === "play") window.table.turn += asked.turns;
      if (asked.op === "jump") window.table.turn = asked.turn;
      if (asked.wins) window.table.winner = 0;
      answer = { ...window.table };
"""


def page() -> str:
    text = shim_test.HARNESS
    for mark in (LOAD, STATE):
        assert text.count(mark) == 1, mark
    text = text.replace(STATE, GAME + STATE)
    return text.replace('<script src="shim.js">', """<script>
      const visit = new URL(location.href).searchParams;
      window.table = { seed: Number(visit.get("seed")), turn: 1, winner: null, spectate: visit.has("watched"), players: [{ civ: visit.get("civ") }] };
      window.loadSave = (name) => fetch("/load", { method: "POST", body: JSON.stringify({ name }) });
    </script><script src="shim.js">""")


@unittest.skipUnless(headless.chrome_installed(), "needs Chrome")
class AReloadGivesTheGameBack(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-comeback-"))
        shutil.copy(HERE / "shim.js", cls.stage / "shim.js")
        (cls.stage / "debugger").mkdir()
        (cls.stage / "index.html").write_text(page(), encoding="utf-8")
        (cls.stage / "build.json").write_text(shim_test.BUILD_MANIFEST, encoding="utf-8")
        socketserver.ThreadingTCPServer.daemon_threads = True
        cls.server = socketserver.ThreadingTCPServer(("127.0.0.1", 0), functools.partial(shim_test.Quiet, directory=str(cls.stage)))
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()
        cls.chrome = headless.Chrome("comeback", "--disable-gpu")
        cls.dev = cls.chrome.dev

    @classmethod
    def tearDownClass(cls):
        cls.chrome.close()
        cls.server.shutdown()
        cls.server.server_close()
        shutil.rmtree(cls.stage, ignore_errors=True)

    def visit(self, seed: int, civ: str, more: str = "") -> None:
        url = f"http://127.0.0.1:{self.server.server_address[1]}/?mode=play&seed={seed}&civ={civ}{more}"
        self.dev.call("Page.navigate", {"url": url})
        self.until(f"location.search.includes('seed={seed}&') && !!window.__civvisBeta")
        self.ask("/state")

    def ask(self, path: str, **body):
        sent = f", {{method: 'POST', body: {headless.json.dumps(headless.json.dumps(body))}}}" if body else ""
        return self.dev.evaluate(f"fetch('{path}'{sent}).then((r) => r.json())")

    def until(self, expression: str, seconds: float = 20):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            seen = self.dev.evaluate(expression)
            if seen:
                return seen
            time.sleep(0.05)
        self.fail(f"never came: {expression}")

    def saves(self) -> dict:
        return {save["name"]: (save["civ"], save["turn"]) for save in self.ask("/saves")["saves"]}

    def saved(self, name: str, civ: str, turn: int) -> None:
        self.until(f"fetch('/saves').then((r) => r.json()).then((all) => all.saves.some((s) => s.name === '{name}' && s.civ === '{civ}' && s.turn === {turn}))")

    CARD = "(document.getElementById('civvis-comeback') || {}).innerText || ''"

    def press(self, words: str) -> None:
        self.assertTrue(self.dev.evaluate(
            f"(() => {{ const one = [...document.querySelectorAll('#civvis-comeback button')].find((b) => b.textContent === '{words}'); if (one) one.click(); return !!one; }})()"))

    def test_from_one_visit_to_the_next(self):
        self.visit(1, "Portugal")
        time.sleep(1.5)
        self.assertEqual(self.dev.evaluate(self.CARD), "", "nothing was played before")
        self.ask("/debug", op="play", turns=20)
        self.saved("autosave", "Portugal", 21)
        # A look back at a turn already played leaves the save at the furthest.
        self.ask("/debug", op="jump", turn=5)
        time.sleep(2)
        self.assertEqual(self.saves(), {"autosave": ("Portugal", 21)})
        # Another line of play from there is where the player now is.
        self.ask("/debug", op="play", turns=3)
        self.saved("autosave", "Portugal", 8)

        self.visit(2, "Aztec")
        card = self.until(self.CARD)
        self.assertIn("Your last game is still here", card)
        self.assertIn("Portugal, turn 8, saved just now.", card)
        self.press("Continue that game")
        self.until("window.table.seed === 1 && window.table.turn === 8")
        self.assertEqual(self.dev.evaluate(self.CARD), "")
        # It is the same game still, and takes its own save's place.
        self.ask("/debug", op="play", turns=2)
        self.saved("autosave", "Portugal", 10)
        self.assertEqual(list(self.saves()), ["autosave"])

        # The new game played on without an answer: the card goes, both are kept.
        self.visit(3, "Mongolia")
        self.until(self.CARD)
        self.ask("/debug", op="play", turns=4)
        self.assertEqual(self.dev.evaluate(self.CARD), "")
        self.saved("autosave", "Mongolia", 5)
        self.assertEqual(self.saves(), {"autosave": ("Mongolia", 5), "earlier-game": ("Portugal", 10)})

        # A game that is over is not offered, and a watched one neither saved
        # nor interrupted.
        self.ask("/debug", op="play", turns=1, wins=True)
        self.saved("autosave", "Mongolia", 6)
        self.visit(4, "Korea")
        time.sleep(1.8)
        self.assertEqual(self.dev.evaluate(self.CARD), "")
        self.ask("/debug", op="play", turns=6)
        self.saved("autosave", "Korea", 7)
        self.visit(5, "Rome", "&watched=1")
        self.ask("/autoplay", turns=9)
        time.sleep(1.8)
        self.assertEqual(self.dev.evaluate(self.CARD), "")
        self.assertEqual(self.saves()["autosave"], ("Korea", 7))


if __name__ == "__main__":
    unittest.main()
