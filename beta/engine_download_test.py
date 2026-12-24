#!/usr/bin/env python3
"""The engine's download, broken on purpose, in a real browser.

A first visit draws a baked opening before the engine has arrived
(`beta/shim.js`, "baked"). The engine was asked for once: a download that
failed kept its failure for every request after it, and one that stopped was
waited on for ever, so the opening stood on screen with its clock running and
nothing moving (operator 2026-11-27: "civvis,.ai doesnt always appear to start
a game", "sometimes has map and clock starts but nothing moving").

`beta/worker.js` is loaded as it ships, with its stall limit cut to 1.5 s so
this runs in seconds, over the toy engine of `forks_test.py`. A server breaks
the first download of the engine in each way it was seen to break:

  * cut off part way: asked for again, and the engine answers;
  * stopped part way, the connection held open: given up after the stall
    limit, asked for again, and the engine answers;
  * a server error: asked for again, and the engine answers;
  * not there at all (404): not asked for again, and the request fails;
  * all there and not an engine: not asked for again, and the request fails;
  * whole: one download, no second.

A try after the first goes to the network itself (`cache: "reload"`, sent
as `Cache-Control: no-cache`), and the page hears how the download goes:
bytes as they come, each try given up and why, and the end. What a second
try brings back is in the browser's cache afterwards: it was kept out
(`no-store`) until 2026-12-05, so the visit after a download that had to be
retried downloaded the whole engine again.

And the engine made from the one the browser holds (`worker.js`, "an
engine, patched"; `beta/engine_delta.mjs` writes the difference, so these
need node):

  * the old engine in the cache and the difference served: the engine
    answers, and the whole engine is never asked for;
  * the old engine not in the cache, the difference not there, or the two
    making something that is not this build's engine: the whole engine is
    downloaded, once, and the engine answers.

The compiler is handed the response the network gave, with the bytes counted
on a second reading of it: a browser keeps a module's compiled code only for
a response of its own, and from 2026-11-27 to 2026-12-05 the counting stood
between the two, so every visit compiled the whole engine again.

Set `CIVVIS_TEST_CHROME` to run this with a particular browser binary.
"""

from __future__ import annotations

import gzip
import hashlib
import http.server
import json
import os
import pathlib
import shutil
import socketserver
import subprocess
import tempfile
import threading
import time
import urllib.parse
import urllib.request

from forks_test import toy_engine
from verify import Devtools, find_chrome, free_port, fresh_profile, tether

HERE = pathlib.Path(__file__).resolve().parent
WORKER = (HERE / "worker.js").read_text(encoding="utf-8")
STALL_LINE = "const STALL_MS = 15000;"
assert STALL_LINE in WORKER, "worker.js no longer names its stall limit as this test expects"
FAST_WORKER = WORKER.replace(STALL_LINE, "const STALL_MS = 1500;")
# The response itself, not a `new Response` around its bytes: see above.
assert "WebAssembly.instantiateStreaming(response, {})" in WORKER and "new Response(" not in WORKER, \
    "worker.js must hand the compiler the network's own response, or the browser cannot keep the compiled engine"
ENGINE = toy_engine()
ENGINE_VERSION = hashlib.sha256(ENGINE).hexdigest()
# The engine a browser holds from an earlier build: this one with a stretch
# gone, a stretch of its own, and bytes changed here and there. It is only
# ever read as bytes.
OLD_ENGINE = bytearray(ENGINE[:24] + b"an older build's own bytes" + ENGINE[24:60] + ENGINE[72:] + b"\x00old tail")
for at in range(70, len(OLD_ENGINE) - 16, 9):
    OLD_ENGINE[at] = (OLD_ENGINE[at] + 3) & 255
OLD_ENGINE = bytes(OLD_ENGINE)
OLD_VERSION = hashlib.sha256(OLD_ENGINE).hexdigest()


def difference() -> bytes | None:
    """What turns the old engine into this one, as the site would serve it."""
    node = shutil.which("node")
    if not node:
        return None
    with tempfile.TemporaryDirectory(prefix="civvis-engine-delta-") as scratch:
        scratch = pathlib.Path(scratch)
        (scratch / "old").write_bytes(OLD_ENGINE)
        (scratch / "new").write_bytes(ENGINE)
        script = (
            'import fs from "node:fs";'
            f'import {{ make }} from {json.dumps((HERE / "engine_delta.mjs").as_uri())};'
            'const [old, neu, out] = process.argv.slice(1);'
            'fs.writeFileSync(out, make(new Uint8Array(fs.readFileSync(old)), new Uint8Array(fs.readFileSync(neu))));'
        )
        subprocess.run([node, "--input-type=module", "-e", script,
                        str(scratch / "old"), str(scratch / "new"), str(scratch / "delta")], check=True)
        return gzip.compress((scratch / "delta").read_bytes())


DELTA = difference()

PAGE = """<!doctype html><meta charset="utf-8"><script>
window.runs = {};
window.engines = {};
const at = (address) => new URL(address, location.href).href;
// `from`: the engine the browser holds and the difference from it, as the
// shim says them; `version`: what the engine's address says its bytes are.
window.run = (name, from, version) => {
  const told = [];
  const result = window.runs[name] = { told, answer: null, began: performance.now() };
  const worker = window.engines[name] = new Worker("worker.js");
  worker.onmessage = (event) => {
    if (event.data.loading) { told.push(event.data.loading); return; }
    result.answer = { ok: event.data.ok, error: event.data.error || null, ms: Math.round(performance.now() - result.began) };
  };
  if (from) worker.postMessage({ engineFrom: { held: at(from.held), delta: at(from.delta) } });
  worker.postMessage({ id: 1, method: "GET", path: "/runtime", body: "", wasmUrl: at("civvis.wasm?case=" + name + (version ? "&v=" + version : "")), seed: 1 });
  return true;
};
// Whether the browser's cache has a file, without asking the network for it.
window.cached = {};
window.inCache = (name, address) => {
  fetch(at(address), { cache: "only-if-cached", mode: "same-origin" })
    .then((response) => response.arrayBuffer().then(() => { window.cached[name] = response.ok; }))
    .catch(() => { window.cached[name] = false; });
  return true;
};
window.held = null;
window.hold = (address) => {
  fetch(at(address)).then((response) => response.arrayBuffer()).then(() => { window.held = true; });
  return true;
};
</script>"""

asked: dict[str, list[dict]] = {}
lock = threading.Lock()


class Breaker(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args) -> None:
        pass

    def send(self, code: int, kind: str, body: bytes, keep: bool = False) -> None:
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        if keep:
            # As the site serves a file whose address is made from its bytes.
            self.send_header("Cache-Control", "public, max-age=31536000, immutable")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:
        path, _, query = self.path.partition("?")
        if path == "/":
            self.send(200, "text/html; charset=utf-8", PAGE.encode())
            return
        if path == "/worker.js":
            self.send(200, "text/javascript", FAST_WORKER.encode())
            return
        if path == "/old.wasm":
            self.send(200, "application/wasm", OLD_ENGINE, keep=True)
            return
        if path == "/delta.bin.gz" and DELTA is not None:
            with lock:
                asked.setdefault("the difference", []).append({"at": time.time()})
            self.send(200, "application/gzip", DELTA, keep=True)
            return
        if path != "/civvis.wasm":
            self.send(404, "text/plain", b"no")
            return
        case = urllib.parse.parse_qs(query).get("case", [""])[0]
        with lock:
            tries = asked.setdefault(case, [])
            tries.append({"cache": self.headers.get("Cache-Control"), "at": time.time()})
            first = len(tries) == 1
        if case == "gone":
            self.send(404, "text/plain", b"gone")
            return
        if first and case == "busy":
            self.send(503, "text/plain", b"busy")
            return
        if case == "broken":
            self.send(200, "application/wasm", b"not an engine " * 64)
            return
        if first and case in ("cut", "stopped"):
            self.send_response(200)
            self.send_header("Content-Type", "application/wasm")
            self.send_header("Content-Length", str(len(ENGINE)))
            self.end_headers()
            self.wfile.write(ENGINE[:16])
            self.wfile.flush()
            if case == "stopped":
                time.sleep(6)
            self.close_connection = True
            self.connection.shutdown(2)
            return
        self.send(200, "application/wasm", ENGINE, keep=True)


class Server(socketserver.ThreadingMixIn, socketserver.TCPServer):
    daemon_threads = True
    allow_reuse_address = True


def main() -> int:
    port = free_port()
    server = Server(("127.0.0.1", port), Breaker)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    profile = fresh_profile("civvis-engine-download-")
    debug_port = free_port()
    chrome = subprocess.Popen(
        [os.environ.get("CIVVIS_TEST_CHROME") or find_chrome(), "--headless=new",
         f"--remote-debugging-port={debug_port}", f"--user-data-dir={profile}", "--no-first-run",
         "--disable-gpu", f"http://127.0.0.1:{port}/"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    tether(chrome)
    try:
        target = None
        deadline = time.time() + 60
        while time.time() < deadline and target is None:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{debug_port}/json", timeout=2) as answer:
                    pages = [page for page in json.load(answer) if page.get("type") == "page"]
                target = next((page for page in pages if page.get("webSocketDebuggerUrl")
                               and page.get("url", "").startswith(f"http://127.0.0.1:{port}/")), None)
            except OSError:
                pass
            if target is None:
                time.sleep(0.2)
        assert target, "Chrome never offered the test page"
        dev = Devtools(target["webSocketDebuggerUrl"])
        dev.call("Runtime.enable")
        deadline = time.time() + 20
        while not dev.evaluate("typeof window.run === 'function'"):
            assert time.time() < deadline, "the test page never loaded"
            time.sleep(0.1)
        cases = ["whole", "cut", "stopped", "busy", "gone", "broken"]
        for name in cases:
            dev.evaluate(f"window.run({json.dumps(name)})")
        deadline = time.time() + 40
        while time.time() < deadline:
            runs = dev.evaluate("JSON.stringify(window.runs)")
            runs = json.loads(runs)
            if all(runs.get(name, {}).get("answer") for name in cases if name not in ("gone", "broken")) \
                    and time.time() > min(t["at"] for t in asked.get("gone", [{"at": time.time()}])) + 4:
                break
            time.sleep(0.2)
        runs = json.loads(dev.evaluate("JSON.stringify(window.runs)"))
        tries = {name: asked.get(name, []) for name in cases}
        report = {name: {"answer": runs[name]["answer"], "tries": len(tries[name]),
                         "told": runs[name]["told"]} for name in cases}

        # Whole: one download, which the page hears of byte by byte and then
        # as done, and the engine answers.
        whole = report["whole"]
        assert whole["answer"] and whole["answer"]["ok"], report
        assert whole["tries"] == 1, report
        assert any(t.get("bytes") for t in whole["told"]), report
        assert whole["told"][-1] == {"attempt": 0, "done": True, "held": True}, report

        # Broken on the way, in three ways: asked for again, and answered.
        for name, why in (("cut", None), ("stopped", "the engine's download stopped"), ("busy", "could not load CIVVIS (503)")):
            got = report[name]
            assert got["answer"] and got["answer"]["ok"], (name, report)
            assert got["tries"] == 2, (name, report)
            retried = [t for t in got["told"] if "retrying" in t]
            assert len(retried) == 1 and retried[0]["attempt"] == 0 and retried[0]["retrying"] == 1000, (name, report)
            if why:
                assert retried[0]["why"] == why, (name, report)
            assert got["told"][-1] == {"attempt": 1, "done": True, "held": True}, (name, report)
            # The second try did not take the first's copy from the cache.
            assert tries[name][1]["cache"] == "no-cache", (name, tries[name])
            assert tries[name][0]["cache"] is None, (name, tries[name])
        # A stopped download is given up at the stall limit, not before and
        # not much after: its second try comes at the limit and the pause.
        gap = tries["stopped"][1]["at"] - tries["stopped"][0]["at"]
        assert 2.3 <= gap <= 5.5, ("stopped", gap)

        # Not there: no second try, and the request fails with its reason.
        gone = report["gone"]
        assert gone["tries"] == 1, report
        assert gone["answer"] and not gone["answer"]["ok"], report
        assert gone["answer"]["error"] == "could not load CIVVIS (404)", report
        assert gone["told"] == [{"attempt": 0, "failed": "could not load CIVVIS (404)"}], report

        # All of it arrived and it is not an engine: asking again would bring
        # the same bytes, so it is not asked for again.
        broken = report["broken"]
        assert broken["tries"] == 1, report
        assert broken["answer"] and not broken["answer"]["ok"], report
        assert "failed" in broken["told"][-1] and not any("retrying" in t for t in broken["told"]), report
        assert not dev.console, dev.console

        # What a second try brought back is in the cache for the next visit.
        def wait_for(expression: str, what: str, seconds: float = 20):
            deadline = time.time() + seconds
            while time.time() < deadline:
                value = json.loads(dev.evaluate(f"JSON.stringify({expression})"))
                if value is not None:
                    return value
                time.sleep(0.1)
            raise AssertionError(f"{what} never happened")

        for name in ("whole", "cut", "busy"):
            dev.evaluate(f"window.inCache({json.dumps(name)}, {json.dumps('civvis.wasm?case=' + name)})")
            kept = wait_for(f"window.cached[{json.dumps(name)}] ?? null", f"the cache's answer for {name}")
            assert kept is True, (name, "the engine it downloaded is not in the browser's cache")

        for name in cases:
            print(f"{name:<8} tries {report[name]['tries']}  answered {report[name]['answer']}")
        print("engine download: a cut, stopped or refused download is asked for again; a missing or broken one is not")

        if DELTA is None:
            print("engine download: node is not installed, so the patched engine was not tried")
            return 0
        # The engine made from the one the browser holds. That one is put in
        # the cache first, as an earlier visit's download left it.
        dev.evaluate(f"window.hold({json.dumps('old.wasm?v=' + OLD_VERSION)})")
        wait_for("window.held", "the old engine's download")
        held = {"held": "old.wasm?v=" + OLD_VERSION, "delta": "delta.bin.gz?v=1"}
        patched_cases = {
            "patched": (held, ENGINE_VERSION),
            "unheld": ({**held, "held": "old.wasm?v=" + "0" * 64}, ENGINE_VERSION),
            "nodelta": ({**held, "delta": "missing.bin.gz?v=1"}, ENGINE_VERSION),
            "mismatch": (held, "f" * 64),
        }
        for name, (source, version) in patched_cases.items():
            dev.evaluate(f"window.run({json.dumps(name)}, {json.dumps(source)}, {json.dumps(version)})")
        for name in patched_cases:
            wait_for(f"window.runs[{json.dumps(name)}].answer", f"an answer for {name}")
        runs = json.loads(dev.evaluate("JSON.stringify(window.runs)"))

        # Made from the two: the engine answers, the page hears that it was
        # patched, and the whole engine was never asked for.
        patched = runs["patched"]
        assert patched["answer"]["ok"], patched
        assert patched["told"] == [{"attempt": 0, "patching": True},
                                   {"attempt": 0, "done": True, "patched": True}], patched
        assert "patched" not in asked, asked["patched"]
        assert len(asked["the difference"]) >= 1, asked

        # Told that the whole engine has arrived, the patched one hands its
        # compiled code to it for the next visit: from the browser's cache or
        # not at all, so an engine that is not there after all is not asked for.
        address = f"civvis.wasm?case=patched&v={ENGINE_VERSION}"
        held_now = f"window.engines.patched.postMessage({{ engineHeld: at({json.dumps(address)}) }}), true"
        dev.evaluate(held_now)
        time.sleep(1)
        told = json.loads(dev.evaluate("JSON.stringify(window.runs.patched.told)"))
        assert len(told) == 2 and "patched" not in asked, (told, asked.get("patched"))
        dev.evaluate(f"window.held = null, window.hold({json.dumps(address)})")
        wait_for("window.held", "the whole engine's download")
        dev.evaluate(held_now)
        wait_for("window.runs.patched.told[2] ?? null", "the compiled code's keeping")
        told = json.loads(dev.evaluate("JSON.stringify(window.runs.patched.told)"))
        assert told[2] == {"codeKept": True} and len(asked["patched"]) == 1, (told, asked["patched"])

        # Not made: the whole engine, once, and the page hears why.
        for name, why in (("unheld", "the engine held: "), ("nodelta", "the engine's difference: 404"),
                          ("mismatch", "the patched engine is not this build's")):
            got = runs[name]
            assert got["answer"]["ok"], (name, got)
            assert len(asked[name]) == 1, (name, asked[name])
            assert got["told"][0] == {"attempt": 0, "patching": True}, (name, got)
            assert got["told"][1]["unpatched"].startswith(why), (name, got)
            assert got["told"][-1] == {"attempt": 0, "done": True, "held": True}, (name, got)
        assert not dev.console, dev.console
        for name in patched_cases:
            print(f"{name:<8} whole-engine downloads {len(asked.get(name, []))}  answered {runs[name]['answer']}")
        print("engine download: an engine is made from the one the browser holds, or downloaded whole if it cannot be")
        return 0
    finally:
        chrome.terminate()
        try:
            chrome.wait(timeout=10)
        except subprocess.TimeoutExpired:
            chrome.kill()
        server.shutdown()
        shutil.rmtree(profile, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
