#!/usr/bin/env python3
"""The engine's thread as a published page starts it, in a real browser.

`beta/cache_bust.py` puts `beta/thread_first.js` into the head of a published
viewer: the page's first lines start the engine's thread and, on a first
visit, have it ask for the engine's first part, before the shim is in that
has the thread's text and says what it is to do. Here a page made by the
same code stands in for the viewer, with a shim of a few lines that sends
`beta/worker.js` as it ships half a second later, and the engine is the
toy one of `forks_test.py`.

  * a first visit: the engine is asked for before the shim has run, once,
    and the world is answered from that download;
  * broken off on its way: asked for again, as any download of the engine;
  * the shim wants another file: what was asked for is given up;
  * a browser that holds an engine, a page with a game or a mode in its
    address, one of the simulator's other pages: nothing is asked for ahead;
  * a page in a page: no thread is started for it.

Set `CIVVIS_TEST_CHROME` to run this with a particular browser binary.
"""

from __future__ import annotations

import http.server
import json
import pathlib
import socketserver
import threading
import time

from cache_bust import start_thread_first
from forks_test import toy_engine
from headless import Chrome, free_port

HERE = pathlib.Path(__file__).resolve().parent
WORKER = (HERE / "worker.js").read_text(encoding="utf-8")
ENGINE = toy_engine()
PART = "assets/engine-halves/0123456789abcdef.bin?v=01"
#: What the shim does once it has run: takes the page's thread, or none.
SHIM = """
const ENGINE_HALVES = {"first": %s}, WORKER_SOURCE = "";
window.told = [];
window.answer = null;
window.go = (wanted, text) => {
  const thread = window.civvisThread;
  thread.onmessage = ({ data }) => { if (data.loading) told.push(data.loading); else window.answer = { ok: data.ok, error: data.error || null }; };
  thread.postMessage({ text, script: "none" });
  thread.postMessage({ id: 1, method: "GET", path: "/runtime", body: "", wasmUrl: new URL(wanted, location.href).href, seed: 1 });
  return true;
};
""" % json.dumps(PART)
PAGE = start_thread_first('<!doctype html><html><head><meta charset="utf-8">\n<script src="shim.js"></script></head><body></body></html>', SHIM)
assert PAGE.index("data-thread-first") < PAGE.index('src="shim.js"') and f'const FIRST_PART = "{PART}";' in PAGE, PAGE

asked: list[dict] = []
broken = threading.Event()


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args) -> None:
        pass

    def send(self, kind: str, body: bytes, whole: int | None = None) -> None:
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(whole or len(body)))
        self.end_headers()
        self.wfile.write(body)
        self.wfile.flush()

    def do_GET(self) -> None:
        path = self.path.partition("?")[0]
        if path.endswith("/shim.js"):
            self.send("text/javascript", SHIM.encode())
        elif path.endswith("/") or path == "/frame":
            self.send("text/html; charset=utf-8", b'<!doctype html><iframe src="/?inside=1"></iframe>' if path == "/frame" else PAGE.encode())
        elif path.endswith((".bin", ".wasm")):
            asked.append({"path": self.path, "at": time.time()})
            if broken.is_set():
                broken.clear()
                self.send("application/octet-stream", ENGINE[:16], len(ENGINE))
                self.close_connection = True
                self.connection.shutdown(2)
            else:
                self.send("application/wasm", ENGINE)
        else:
            self.send_error(404)


class Server(socketserver.ThreadingMixIn, socketserver.TCPServer):
    daemon_threads = True
    allow_reuse_address = True


def main() -> int:
    port = free_port()
    server = Server(("127.0.0.1", port), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    at = f"http://127.0.0.1:{port}"
    chrome = Chrome("thread-first", "--disable-gpu", url=f"{at}/shim.js")
    try:
        dev = chrome.dev
        for domain in ("Runtime", "Page", "Network"):
            dev.call(f"{domain}.enable")
        dev.call("Network.setCacheDisabled", {"cacheDisabled": True})

        def until(expression: str, what: str):
            deadline = time.time() + 15
            while time.time() < deadline:
                try:
                    got = dev.evaluate(expression)
                    if got:
                        return got
                except Exception:  # the page is between two documents
                    pass
                time.sleep(0.03)
            raise AssertionError(f"{what} never happened")

        def visit(address: str, ready: str = "typeof window.go === 'function'") -> None:
            dev.call("Page.navigate", {"url": at + address})
            until(f"location.href === {json.dumps(at + address)} && {ready}", f"the page at {address}")
            time.sleep(0.5)

        def play(wanted: str) -> dict:
            dev.evaluate(f"window.go({json.dumps(wanted)}, {json.dumps(WORKER)})")
            until("window.answer", f"an answer from {wanted}")
            return dev.evaluate("window.answer")

        # A first visit: asked for before the shim has said a word, and once.
        for address in ("/", "/?from=somewhere", "/test/"):
            asked.clear()
            visit(address)
            part = address.partition("?")[0] + PART
            assert [one["path"] for one in asked] == [part], (address, asked)
            assert play(PART)["ok"] and len(asked) == 1, (address, asked, dev.evaluate("window.told"))
            told = dev.evaluate("window.told")
            assert told[-1] == {"attempt": 0, "done": True, "held": True}, told
            print(f"ok   {address}: asked for ahead of the shim, once, and played on")

        # Broken off on its way.
        asked.clear()
        broken.set()
        visit("/?cut=1")
        assert play(PART)["ok"] and len(asked) == 2, asked
        assert [one.get("retrying") for one in dev.evaluate("window.told") if "retrying" in one] == [1000], dev.evaluate("window.told")
        print("ok   broken off on its way: asked for again")

        # The shim wants another file.
        asked.clear()
        visit("/?other=1")
        assert play("civvis.wasm")["ok"] and [one["path"] for one in asked] == ["/" + PART, "/civvis.wasm"], asked
        print("ok   another file is wanted: that one is played on")

        # Nothing ahead, and the thread is there all the same.
        for address in ("/?game=3", "/?mode=play", "/debugger/"):
            asked.clear()
            visit(address)
            assert not asked and play("civvis.wasm")["ok"] and len(asked) == 1, (address, asked)
            print(f"ok   {address}: nothing is asked for ahead")
        for key in ("civvis-engine-seen", "civvis-engine-parts"):
            dev.evaluate(f"localStorage.setItem({json.dumps(key)}, 'an engine')")
            asked.clear()
            visit(f"/?held={key}")
            assert not asked and play("civvis.wasm")["ok"], (key, asked)
            dev.evaluate("localStorage.clear()")
            print(f"ok   a browser with {key}: nothing is asked for ahead")

        # Half of a split has no engine of its own.
        asked.clear()
        visit("/frame", "frames.length === 1 && typeof frames[0].go === 'function'")
        assert dev.evaluate("frames[0].civvisThread === undefined") and not asked, asked
        print("ok   a page in a page starts no thread")
        assert not dev.console, dev.console
        print("the engine's thread starts with the page's first lines, and a first visit's engine is asked for from there.")
    finally:
        chrome.close()
        server.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
