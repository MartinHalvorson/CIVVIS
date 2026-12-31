#!/usr/bin/env python3
"""Worker UTF-8 coder reuse, cached WASM memory views, and shim paused-state cache."""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

BETA = pathlib.Path(__file__).resolve().parent


def read(name: str) -> str:
    return (BETA / name).read_text(encoding="utf-8")


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


@unittest.skipUnless(shutil.which("node"), "needs node to run worker/shim code")
class WorkerAndShimAllocationsTest(unittest.TestCase):
    def test_worker_reuses_utf8_coders_and_refreshes_views_on_memory_grow(self):
        worker_src = read("worker.js")
        harness = f"""
let encoderNews = 0, decoderNews = 0, dataViewNews = 0;
const RealTE = TextEncoder, RealTD = TextDecoder, RealDV = DataView;
globalThis.TextEncoder = class extends RealTE {{ constructor(...a) {{ encoderNews++; super(...a); }} }};
globalThis.TextDecoder = class extends RealTD {{ constructor(...a) {{ decoderNews++; super(...a); }} }};
globalThis.DataView = class extends RealDV {{ constructor(...a) {{ dataViewNews++; super(...a); }} }};
const self = {{ postMessage() {{}}, location: {{ href: "https://civvis.ai/" }} }};
{worker_src}
const mem = new WebAssembly.Memory({{ initial: 1 }});
let growNext = false;
engine = {{
  memory: mem,
  civvis_alloc(len) {{
    if (growNext) {{ mem.grow(1); growNext = false; }}
    return 128;
  }},
  civvis_request(ptr, len) {{
    const req = JSON.parse(new RealTD().decode(new Uint8Array(mem.buffer, ptr, len)));
    const payload = new RealTE().encode(JSON.stringify({{ ok: true, path: req.path }}));
    const outPtr = 1024;
    new RealDV(mem.buffer).setUint32(outPtr, payload.length, true);
    new Uint8Array(mem.buffer, outPtr + 4, payload.length).set(payload);
    return outPtr;
  }},
  civvis_free() {{}},
  civvis_last_panic() {{
    const payload = new RealTE().encode("boom");
    const outPtr = 2048;
    new RealDV(mem.buffer).setUint32(outPtr, payload.length, true);
    new Uint8Array(mem.buffer, outPtr + 4, payload.length).set(payload);
    return outPtr;
  }},
}};
const r1 = JSON.parse(new RealTD().decode(request("GET", "/state", "", 1)));
const r2 = JSON.parse(new RealTD().decode(request("GET", "/state", "", 1)));
growNext = true;
const r3 = JSON.parse(new RealTD().decode(request("GET", "/status", "", 1)));
const m = JSON.parse(new RealTD().decode(metered(new RealTE().encode(JSON.stringify({{ a: 1 }})))));
const p = lastPanic();
console.log(JSON.stringify({{ encoderNews, decoderNews, dataViewNews, r1, r2, r3, mBytes: m.engine_bytes, p }}));
"""
        out = node(harness)
        self.assertEqual(out["encoderNews"], 1)
        self.assertEqual(out["decoderNews"], 1)
        # One DataView for initial buffer, one more after WebAssembly.Memory.grow detached it.
        self.assertEqual(out["dataViewNews"], 2)
        self.assertEqual(out["r1"], {"ok": True, "path": "/state"})
        self.assertEqual(out["r2"], {"ok": True, "path": "/state"})
        self.assertEqual(out["r3"], {"ok": True, "path": "/status"})
        self.assertEqual(out["mBytes"], 131072)
        self.assertEqual(out["p"], "boom")

    def test_a_crash_without_a_message_says_where_the_engine_stopped(self):
        """tools/engine_checks.mjs: an index past the end of a list says only `unreachable`."""
        worker_src = read("worker.js")
        start = worker_src.index("function stoppedAt(")
        frames = [f"    at wasm://wasm/040af8da:wasm-function[{which}]:0x{which:x}" for which in range(15626, 15633)]
        stacks = {
            "chrome": "\n".join(["RuntimeError: unreachable", *frames, "    at request (worker.js:680:26)"]),
            "safari": "<?>.wasm-function[7]@[wasm code]\nrequest@worker.js:680:26",
            "refused": "Error: the engine has stopped\n    at request (worker.js:658:22)",
            "none": None,
        }
        out = node(worker_src[start:worker_src.index("\n}\n", start) + 3]
                   + f"const stacks = {json.dumps(stacks)};\n"
                   "console.log(JSON.stringify(Object.fromEntries(Object.entries(stacks).map(([k, stack]) => [k, stoppedAt({ stack })]))));")
        self.assertEqual(out["chrome"], " at " + ", ".join(f"wasm-function[{which}]:0x{which:x}" for which in range(15626, 15631)))
        self.assertEqual(out["safari"], " at wasm-function[7]")
        self.assertEqual((out["refused"], out["none"]), ("", ""))
        self.assertIn("error: panic ? `${panic} (${reported})` : reported + stoppedAt(error),", worker_src)

    def test_shim_reuses_coders_and_caches_unchanged_paused_polls(self):
        src = read("shim.js")
        self.assertIn("const UTF8_ENCODER = new TextEncoder();", src)
        self.assertIn("const UTF8_DECODER = new TextDecoder();", src)
        self.assertNotIn("new TextDecoder()", src.replace("const UTF8_DECODER = new TextDecoder();", ""))
        self.assertNotIn("new TextEncoder()", src.replace("const UTF8_ENCODER = new TextEncoder();", ""))
        self.assertIn("let pausedAnswer = null;", src)
        self.assertIn("pausedAnswer = null;\n    for (const letGo of [...pausedWaits]) letGo();", src)

        # Verify clonePausedAnswer isolates top-level and map mutations (e.g. adoptTiles).
        start = src.index("function clonePausedAnswer(")
        end = src.index("\n  }", start) + 4
        fn_src = src[start:end]
        out = node(
            fn_src + "\n"
            "const orig = { seed: 7, turn: 10, paused: true, map: { tiles_changed: [], sight_from_tiles: true } };\n"
            "const c1 = clonePausedAnswer(orig);\n"
            "c1.visible = [[0, 0]]; c1.map.tiles = [1]; delete c1.map.sight_from_tiles;\n"
            "console.log(JSON.stringify({ origSight: orig.map.sight_from_tiles, origTiles: orig.map.tiles ?? null, c1Tiles: c1.map.tiles }));\n"
        )
        self.assertTrue(out["origSight"])
        self.assertIsNone(out["origTiles"])
        self.assertEqual(out["c1Tiles"], [1])

    def test_worker_gathered_preallocates_and_drops_patch_buffers(self):
        worker_src = read("worker.js")
        harness = f"""
const self = {{ postMessage() {{}}, location: {{ href: "https://civvis.ai/" }} }};
{worker_src}
function streamOf(chunks) {{
  let i = 0;
  return {{
    getReader() {{
      return {{
        async read() {{
          if (i >= chunks.length) return {{ done: true, value: undefined }};
          return {{ done: false, value: new Uint8Array(chunks[i++]) }};
        }}
      }};
    }}
  }};
}}
(async () => {{
  let heardCalls = 0;
  const exact = await gathered(streamOf([[1, 2, 3], [4, 5]]), () => heardCalls++, 5);
  const grown = await gathered(streamOf([[10, 20], [30, 40, 50]]), null, 2);
  const trimmed = await gathered(streamOf([[7, 8]]), null, 10);
  const unknown = await gathered(streamOf([[9], [10, 11]]), null, 0);

  // Verify fetchedWhole uses Content-Length only when Content-Encoding is absent.
  const sizesSeen = [];
  const origGathered = gathered;
  globalThis.fetch = async (url) => ({{
    ok: true,
    status: 200,
    headers: new Headers(url.includes("encoded")
      ? {{ "content-length": "4", "content-encoding": "gzip" }}
      : url.includes("huge")
      ? {{ "content-length": String(100 * 1024 * 1024) }}
      : {{ "content-length": "4" }}),
    body: streamOf([[1, 2], [3, 4]]),
  }});
  const origU8 = globalThis.Uint8Array;
  const allocs = [];
  globalThis.Uint8Array = class extends origU8 {{
    constructor(...args) {{
      if (typeof args[0] === "number") allocs.push(args[0]);
      super(...args);
    }}
  }};
  allocs.length = 0;
  const plainBytes = await fetchedWhole("plain", "https://civvis.ai/plain.wasm", {{}});
  const plainAllocs = allocs.slice();
  allocs.length = 0;
  const encBytes = await fetchedWhole("enc", "https://civvis.ai/encoded.wasm", {{}});
  const encAllocs = allocs.slice();
  allocs.length = 0;
  const hugeBytes = await fetchedWhole("huge", "https://civvis.ai/huge.wasm", {{}});
  const hugeAllocs = allocs.slice();
  globalThis.Uint8Array = origU8;

  console.log(JSON.stringify({{
    heardCalls,
    exact: Array.from(exact),
    exactOwned: exact.buffer.byteLength === 5,
    grown: Array.from(grown),
    trimmed: Array.from(trimmed),
    trimmedOwned: trimmed.buffer.byteLength === 2,
    unknown: Array.from(unknown),
    plainLen: plainBytes.length,
    plainAllocs,
    encLen: encBytes.length,
    encAllocs,
    hugeLen: hugeBytes.length,
    hugeAllocs,
  }}));
}})();
"""
        out = node(harness)
        self.assertEqual(out["heardCalls"], 2)
        self.assertEqual(out["exact"], [1, 2, 3, 4, 5])
        self.assertTrue(out["exactOwned"])
        self.assertEqual(out["grown"], [10, 20, 30, 40, 50])
        self.assertEqual(out["trimmed"], [7, 8])
        self.assertTrue(out["trimmedOwned"])
        self.assertEqual(out["unknown"], [9, 10, 11])
        self.assertEqual(out["plainLen"], 4)
        self.assertEqual(out["plainAllocs"], [4])  # single preallocation, no second copy
        self.assertEqual(out["encLen"], 4)
        self.assertEqual(out["encAllocs"], [4])  # unknown-size path waits until EOF to allocate 4
        self.assertEqual(out["hugeLen"], 4)
        self.assertEqual(out["hugeAllocs"], [4])  # rejects > 64 MiB Content-Length
        # Verify intermediate patch buffers are dropped before digest/instantiate and take uses mem.slice.
        self.assertIn("sent = null;\n  const bytes = applyEngineDelta(old, delta);\n  old = delta = null;", worker_src)
        self.assertIn("const bytes = mem.slice(ptr + 4, ptr + 4 + length);", worker_src)

    def test_shim_query_value_and_url_fast_paths(self):
        src = read("shim.js")
        q_start = src.index("  function queryValue(")
        q_end = src.index("\n  }", q_start) + 4
        q_fn = src[q_start:q_end]
        out = node(
            q_fn + "\n"
            "let regexNews = 0;\n"
            "const RealRE = RegExp;\n"
            "globalThis.RegExp = function(...a) { regexNews++; return new RealRE(...a); };\n"
            "const a = queryValue('/state?have=1:2:0:3&think=42&sight=tiles', 'have');\n"
            "const b = queryValue('/state?have=1:2:0:3&think=42&sight=tiles', 'think');\n"
            "const c = queryValue('/state?have=1:2:0:3&think=42&sight=tiles', 'sight');\n"
            "const d = queryValue('/state?xhave=9&have=&other=1', 'have');\n"
            "const e = queryValue('/state?xhave=9', 'have');\n"
            "const f = queryValue('/state', 'have');\n"
            "console.log(JSON.stringify({ regexNews, a, b, c, d, e, f }));\n"
        )
        self.assertEqual(out, {
            "regexNews": 0, "a": "1:2:0:3", "b": "42", "c": "tiles", "d": "", "e": None, "f": None,
        })
        self.assertIn('if (!target.includes("fork")) return null;', src)
        self.assertIn('if (!HOMES || !target.includes("scout")) return null;', src)
        self.assertIn("if (target.charCodeAt(0) === 47 && target.charCodeAt(1) !== 47 &&", src)


if __name__ == "__main__":
    unittest.main()
