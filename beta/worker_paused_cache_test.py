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


if __name__ == "__main__":
    unittest.main()
