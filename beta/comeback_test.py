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
    } else if (message.path === "/action") {
      // An order, or the end of a turn, which says that a save is due.
      const ends = JSON.parse(message.body).action.type === "end_turn";
      if (ends) window.table.turn += 1; else window.table.orders = (window.table.orders || 0) + 1;
      answer = { ...window.table, ...(ends ? { autosave_due: window.table.turn } : {}) };
    } else if (message.path === "/travel") {
      window.table.orders = (window.table.orders || 0) + 1;
      answer = { ...window.table, error: "the way is blocked" };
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
        cls.chrome = headless.Chrome("comeback", "--disable-gpu")
        cls.dev = cls.chrome.dev

    def setUp(self):
        # A port of its own is an origin of its own: no saves of another test.
        self.server = socketserver.ThreadingTCPServer(("127.0.0.1", 0), functools.partial(shim_test.Quiet, directory=str(self.stage)))
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addClassCleanup(self.server.server_close)
        self.addClassCleanup(self.server.shutdown)

    @classmethod
    def tearDownClass(cls):
        cls.chrome.close()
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
        self.assertEqual(self.saves(), {"autosave": ("Portugal", 8), "later-turn": ("Portugal", 21)})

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
        self.assertEqual(self.saves(), {"autosave": ("Portugal", 10), "later-turn": ("Portugal", 21)})

        # The new game played on without an answer: the card goes, both are kept.
        self.visit(3, "Mongolia")
        self.until(self.CARD)
        self.ask("/debug", op="play", turns=4)
        self.assertEqual(self.dev.evaluate(self.CARD), "")
        self.saved("autosave", "Mongolia", 5)
        self.assertEqual(self.saves(), {"autosave": ("Mongolia", 5), "earlier-game": ("Portugal", 10), "later-turn": ("Portugal", 21)})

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

    def order(self, kind: str = "move"):
        return self.ask("/action", action={"type": kind})

    def orders_saved(self) -> int:
        """How many orders the game that a reload would give back has had."""
        return self.dev.evaluate("""new Promise((done) => {
          const opening = indexedDB.open("civvis-saves");
          opening.onsuccess = () => {
            const db = opening.result, body = [...db.objectStoreNames].find((name) => /bod/i.test(name));
            const read = db.transaction(body).objectStore(body).get("autosave");
            read.onsuccess = () => { db.close(); done(read.result ? JSON.parse(new TextDecoder().decode(read.result)).game.orders || 0 : -1); };
          };
        })""")

    def test_the_orders_of_a_turn_under_way(self):
        # A new game looked at, and one order given in it: the last game's save
        # is still the one a reload offers.
        self.visit(11, "Inca")
        self.ask("/debug", op="play", turns=4)
        self.saved("autosave", "Inca", 5)
        self.visit(12, "Nubia")
        self.order()
        time.sleep(2)
        self.assertEqual(self.saves()["autosave"], ("Inca", 5))

        # The turn's own save, then what was ordered in it once orders stop.
        self.order("end_turn")
        self.saved("autosave", "Nubia", 2)
        self.assertEqual(self.orders_saved(), 1)
        self.order()
        self.order()
        self.assertEqual(self.orders_saved(), 1, "not while they come")
        time.sleep(2.2)
        self.assertEqual(self.orders_saved(), 3)

        # A page put away saves at once.
        self.order()
        self.dev.evaluate("Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' }); document.dispatchEvent(new Event('visibilitychange')); 1")
        time.sleep(0.5)
        self.assertEqual(self.orders_saved(), 4)
        self.dev.evaluate("delete document.visibilityState; 1")

        # An order in a turn gone back to leaves the save at the furthest.
        self.ask("/debug", op="play", turns=6)
        self.saved("autosave", "Nubia", 8)
        self.ask("/debug", op="jump", turn=3)
        self.order()
        time.sleep(2)
        self.assertEqual(self.saves()["autosave"], ("Nubia", 8))

        self.visit(13, "Khmer")
        self.until(self.CARD)
        self.press("Continue that game")
        self.until("window.table.seed === 12 && window.table.turn === 8 && window.table.orders === 4")

    def test_an_earlier_save_gone_on_with(self):
        self.visit(21, "Gaul")
        self.ask("/debug", op="play", turns=49)
        self.saved("autosave", "Gaul", 50)
        self.ask("/save", name="fifty")
        self.ask("/debug", op="play", turns=30)
        self.saved("autosave", "Gaul", 80)
        # One order in the turn that was loaded, and turn 80 is still there.
        self.ask("/load", name="fifty")
        self.order()
        self.saved("autosave", "Gaul", 50)
        self.assertEqual(self.saves()["later-turn"], ("Gaul", 80))
        # Played on and gone back once more: the furthest turn is the one kept.
        self.ask("/debug", op="play", turns=5)
        self.saved("autosave", "Gaul", 55)
        self.ask("/load", name="fifty")
        self.order()
        self.saved("autosave", "Gaul", 50)
        self.assertEqual(self.saves()["later-turn"], ("Gaul", 80))

    def test_a_walk_that_was_stopped(self):
        self.visit(31, "Cree")
        self.ask("/debug", op="play", turns=4)
        self.saved("autosave", "Cree", 5)
        self.assertEqual(self.ask("/travel", orders=[])["error"], "the way is blocked")
        time.sleep(2)
        self.assertEqual(self.orders_saved(), 1)

    def test_a_game_that_cannot_be_saved(self):
        self.visit(41, "Zulu")
        self.dev.evaluate("IDBObjectStore.prototype.put = () => { throw new Error('full'); }; 1")
        card = "document.getElementById('civvis-unsaved')"
        self.ask("/debug", op="play", turns=4)
        self.assertIn("This game is not being saved", self.until(f"({card} || {{}}).innerText || ''"))
        self.dev.evaluate(f"{card}.querySelector('button').click(); 1")
        self.ask("/debug", op="play", turns=1)
        time.sleep(2)
        self.assertFalse(self.dev.evaluate(f"!!{card}"), "said once")


if __name__ == "__main__":
    unittest.main()
