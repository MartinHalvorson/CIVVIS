#!/usr/bin/env python3
"""TEMPORARY (PR #6481 work in progress, removed before ready): Doctor Strange
under Send it on a built lane, in a real browser, the page's script before
(A, the merge base's) and after (B, this branch's) in turns, on one engine.

Run by beta/verify.py on GitHub's runner after its own check, because the
host this was written on was held over its load gate for hours.
"""
from __future__ import annotations

import json
import os
import pathlib
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import verify  # noqa: E402

BASE = os.environ.get("STRANGE_SMOKE_BASE", "2c2a7a8907f0f6aeb6baddf3234043e585dc9e92")
ROUNDS = int(os.environ.get("STRANGE_SMOKE_ROUNDS", "3"))
CAP = float(os.environ.get("STRANGE_SMOKE_SECONDS", "120"))
# Canvases drawn as a browser with a graphics card draws them, off the page's
# thread (SwiftShader stands in for the card): with --disable-gpu the page's
# own thread rasterised every map, which no browser on a Mac does.
GPU = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--enable-gpu-rasterization", "--ignore-gpu-blocklist"]

HOOK = r"""(() => {
  window.__smoke = {docs: {}, walks: {}, errors: [], ops: {}, prof: {}, geo: {}, ro: {}, host: {}};
  // How often, and for how long, each world's page and the host page run
  // what a turn shown makes them run (inclusive: render holds draw).
  const time = (w, names, into) => {
    for (const name of names) {
      const real = w[name];
      if (typeof real !== "function" || real.__smokeTimed) continue;
      const timed = function () {
        const t0 = performance.now();
        try { return real.apply(this, arguments); }
        finally { const e = into[name] || (into[name] = [0, 0]); e[0]++; e[1] += performance.now() - t0; }
      };
      timed.__smokeTimed = true;
      w[name] = timed;
    }
  };
  time(window, ["strangeDraw", "drawDebugSplit", "strangeLayout", "strangePaneHuds", "strangeStep", "strangeShow",
    "strangeAsk", "strangeFlip", "strangeWriteRows", "strangePaint"], __smoke.host);
  const hook = () => {
    if (!debugSplit) return;
    for (const letter of Object.keys(debugSplit.panes)) {
      const w = debugSplit.panes[letter].frame && debugSplit.panes[letter].frame.contentWindow;
      if (!w || w.__smokeHooked || !w.document || w.document.readyState === "loading") continue;
      w.__smokeHooked = true;
      if (typeof w.strangePaneDoc === "function") {
        const real = w.strangePaneDoc;
        w.strangePaneDoc = function (body) {
          const got = real.apply(this, arguments);
          if (body && body.op === "jump") { const box = got ? __smoke.docs : __smoke.walks; box[letter] = (box[letter] || 0) + 1; }
          return got;
        };
      }
      if (typeof w.fetchJSON === "function") {
        const fetchReal = w.fetchJSON;
        w.fetchJSON = function (path, options) {
          try {
            if (path === "/debug" && options && typeof options.body === "string") {
              const body = JSON.parse(options.body), run = typeof strange !== "undefined" && strange.run ? "run" : "still";
              const key = `${run}:${body.op}${body.lean ? "-lean" : ""}${body.docs ? "-docs" : ""}`;
              const mine = __smoke.ops[letter] || (__smoke.ops[letter] = {});
              mine[key] = (mine[key] || 0) + 1;
            }
          } catch (_) {}
          return fetchReal.apply(this, arguments);
        };
      }
      const prof = __smoke.prof[letter] || (__smoke.prof[letter] = {});
      time(w, ["render", "draw", "drawMini", "resize", "refreshSidebarGeometry", "reframeCurrentMapFocus",
        "drawPlayerHud", "syncResponsivePanelGeometry", "settleHudWidgets", "fitVictoryTracker", "syncPlayerLockPins",
        "drawDebugBar", "debugPaneNumbers", "strangePaneFlip", "strangePaneShown", "drawSide"], prof);
      if (typeof w.scheduleSidebarGeometry === "function") {
        const real = w.scheduleSidebarGeometry;
        w.scheduleSidebarGeometry = function () {
          if (!w.sidebarGeometryFrame) {
            const at = (new Error().stack || "").split("\n").slice(2, 5).map(x => x.trim().replace(/https?:\/\/[^/]+/g, "").replace(/\?[^:]*/, "")).join(" < ");
            __smoke.geo[at] = (__smoke.geo[at] || 0) + 1;
          }
          return real.apply(this, arguments);
        };
      }
      const deck = w.document.getElementById("side");
      if (deck && w.ResizeObserver) new w.ResizeObserver(() => { __smoke.ro[letter] = (__smoke.ro[letter] || 0) + 1; }).observe(deck);
      w.addEventListener("resize", () => { __smoke.ro[letter + ":window"] = (__smoke.ro[letter + ":window"] || 0) + 1; });
      w.addEventListener("error", e => __smoke.errors.push([letter, String(e.message).slice(0, 200)]));
      const ce = w.console.error.bind(w.console);
      w.console.error = (...a) => { __smoke.errors.push([letter, a.map(String).join(" ").slice(0, 200)]); ce(...a); };
    }
  };
  hook(); setInterval(hook, 200);
  return true;
})()"""

SAMPLE = r"""(() => {
  if (typeof strange === "undefined" || !debugSplit) return null;
  const open = strangeOpen();
  return {shown: strangeShowing(), run: !!strange.run, send: !!strange.send, worlds: open.length,
    headless: open.filter(l => debugSplit.panes[l].headless === true).length,
    ended: open.filter(l => debugSplit.panes[l].over).length, turns: open.map(l => debugSplit.panes[l].turn ?? 0)};
})()"""

FINAL = r"""(async () => {
  const wait = async (cond, ms) => { const t0 = performance.now(); while (!cond() && performance.now() - t0 < ms) await new Promise(r => setTimeout(r, 50)); return cond(); };
  if (strange.run) document.querySelector('#strange-hud [data-strange="play"]').click();
  const idle = await wait(() => strange.run === null && strangeIdle(), 30000);
  const panes = strangeOpen().map(l => { const p = debugSplit.panes[l], w = p.frame.contentWindow;
    return [l, p.turn, p.engine ?? null, !!p.over, w.eval("[state.turn, typeof strangeEngineTurn === 'undefined' ? null : strangeEngineTurn, typeof debugAheadDocs === 'undefined' ? null : debugAheadDocs.size]")]; });
  return {idle, shown: strangeShowing(), panes, smoke: __smoke};
})()"""


class Lane(verify.Handler):
    """The lane's files, and its root page for a simulator's address."""

    def translate_path(self, path):
        bare = path.split("?", 1)[0].split("#", 1)[0]
        name = bare.strip("/")
        if name in ("doctor-strange", "doctor-strange-debugger", "debugger"):
            path = "/index.html"
        return super().translate_path(path)


def serve(root: pathlib.Path, port: int):
    import functools
    import socketserver

    socketserver.ThreadingTCPServer.allow_reuse_address = True
    socketserver.ThreadingTCPServer.daemon_threads = True
    httpd = socketserver.ThreadingTCPServer(("127.0.0.1", port), functools.partial(Lane, directory=str(root)))
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


def one(chrome_path: str, root: pathlib.Path, query: str, label: str) -> dict:
    port, debug_port = verify.free_port(), verify.free_port()
    httpd = serve(root, port)
    profile = verify.fresh_profile(f"strange-smoke-{label}-")
    chrome = subprocess.Popen(
        [chrome_path, "--headless=new", f"--remote-debugging-port={debug_port}", f"--user-data-dir={profile}",
         "--no-first-run", "--no-default-browser-check", *GPU, "--window-size=1600,1000", "--hide-scrollbars",
         "--disable-renderer-backgrounding", "--disable-background-timer-throttling",
         "--disable-backgrounding-occluded-windows", "about:blank"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    verify.tether(chrome)
    out = {"label": label, "marks": {}, "error": None}
    try:
        target = None
        deadline = time.time() + 30
        while time.time() < deadline and target is None:
            try:
                listing = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{debug_port}/json/list", timeout=2).read())
                target = next((t for t in listing if t.get("type") == "page" and t.get("webSocketDebuggerUrl")), None)
            except Exception:
                time.sleep(0.25)
        dev = verify.Devtools(target["webSocketDebuggerUrl"])
        dev.call("Runtime.enable")
        dev.call("Page.enable")
        dev.call("Page.startScreencast", {"format": "jpeg", "quality": 10, "maxWidth": 320, "maxHeight": 200})
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/doctor-strange{query}"})
        deadline = time.time() + 90
        while time.time() < deadline:
            try:
                if dev.evaluate("typeof strange !== 'undefined' && !!debugSplit && strangeOpen().length > 0"):
                    break
            except Exception:
                pass
            time.sleep(0.25)
        dev.evaluate(HOOK)
        dev.call("Performance.enable")
        metrics = lambda: {m["name"]: m["value"] for m in (dev.call("Performance.getMetrics") or {}).get("metrics", [])}
        m0 = metrics()
        start, first, last = time.time(), None, None
        while time.time() - start < CAP + 60:
            time.sleep(0.5)
            s = dev.evaluate(SAMPLE)
            if not s:
                continue
            now = time.time() - start
            if s["run"] and first is None:
                first = now
            for mark in (25, 50, 100, 150, 200):
                if mark not in out["marks"] and (s["shown"] or 0) >= mark and first is not None:
                    out["marks"][mark] = round(now - first, 2)
            last = s
            if first is not None and now - first >= CAP:
                break
            if s["worlds"] > 1 and not s["run"] and not s["send"] and s["ended"] == s["worlds"]:
                break
        out["end"] = round(time.time() - start - (first or 0), 2)
        m1, wall = metrics(), time.time() - start
        out["main"] = {k: round(m1.get(k, 0) - m0.get(k, 0), 2) for k in
                       ("TaskDuration", "ScriptDuration", "LayoutDuration", "RecalcStyleDuration", "LayoutCount", "RecalcStyleCount")}
        out["main"]["wall"] = round(wall, 2)
        out["last"] = last
        out["final"] = dev.evaluate(FINAL)
        out["console"] = [line[:200] for line in dev.console][:20]
    except Exception as error:  # noqa: BLE001
        out["error"] = repr(error)[:500]
    finally:
        chrome.terminate()
        try:
            chrome.wait(timeout=10)
        except subprocess.TimeoutExpired:
            chrome.kill()
        httpd.shutdown()
        shutil.rmtree(profile, ignore_errors=True)
    return out


def main() -> int:
    dist = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "qualification").resolve()
    chrome_path = verify.find_chrome()
    if not pathlib.Path(chrome_path).exists():
        print("strange smoke: no Chrome", file=sys.stderr)
        return 0
    work = pathlib.Path(tempfile.mkdtemp(prefix="strange-smoke-"))
    lanes = {"A": work / "A", "B": work / "B"}
    # Each side's script from its source, as publish.sh makes it: the
    # root-absolute asset addresses made relative, then whitespace minified
    # (both or neither, so the two parse alike).
    minify = shutil.which("npx") is not None
    for side, rev in (("A", BASE), ("B", "HEAD")):
        shutil.copytree(dist, lanes[side])
        text = subprocess.run(["git", "show", f"{rev}:web/assets/app_debugger.js"], capture_output=True, check=True).stdout
        text = text.replace(b'"/assets/', b'"assets/')
        target = lanes[side] / "assets" / "app_debugger.js"
        target.write_bytes(text)
        if minify:
            made = work / f"min-{side}"
            ran = subprocess.run(["npx", "--yes", "esbuild@0.24.0", str(target), "--minify-whitespace", "--charset=utf8",
                                  "--legal-comments=none", "--log-level=warning", f"--outdir={made}"], capture_output=True)
            if ran.returncode == 0 and (made / "app_debugger.js").exists():
                shutil.copy(made / "app_debugger.js", target)
            else:
                minify = False
                print(f"strange smoke: esbuild failed ({ran.stderr[:200]!r}); scripts unminified", flush=True)
    if not minify:
        for side, rev in (("A", BASE), ("B", "HEAD")):
            text = subprocess.run(["git", "show", f"{rev}:web/assets/app_debugger.js"], capture_output=True, check=True).stdout
            (lanes[side] / "assets" / "app_debugger.js").write_bytes(text.replace(b'"/assets/', b'"assets/'))
    print(f"==> scripts: A {(lanes['A'] / 'assets' / 'app_debugger.js').stat().st_size} bytes, "
          f"B {(lanes['B'] / 'assets' / 'app_debugger.js').stat().st_size} bytes, minified {minify}", flush=True)
    print(f"==> strange smoke: {os.cpu_count()} cores; A = {BASE[:9]}'s page script, B = this branch's", flush=True)
    problems = []
    for asked in os.environ.get("STRANGE_SMOKE_QUERIES", "?game=7&memory=8|4,?game=7&memory=12|3").split(","):
        query, _, times = asked.partition("|")
        rows = {"A": [], "B": []}
        ends = {"A": [], "B": []}
        for i in range(int(times or ROUNDS)):
            for side in ("A", "B"):
                got = one(chrome_path, lanes[side], query, f"{side}{i}")
                rows[side].append(got)
                ends[side].append([pane[1] for pane in (got.get("final") or {}).get("panes") or []])
                final = got.get("final") or {}
                print(f"--- {query} {side} round {i}: marks {got['marks']} end {got.get('end')} worlds "
                      f"{(got.get('last') or {}).get('worlds')} headless {(got.get('last') or {}).get('headless')} "
                      f"idle {final.get('idle')} shown {final.get('shown')} error {got['error']}", flush=True)
                print(f"    panes {json.dumps(final.get('panes'))}", flush=True)
                smoke = dict(final.get("smoke") or {})
                smoke["errors"] = [e for e in smoke.get("errors") or [] if "ResizeObserver loop" not in e[1]][:5]
                shown = final.get("shown") or 1
                prof = smoke.pop("prof", {}) or {}
                host = smoke.pop("host", {}) or {}
                geo = smoke.pop("geo", {}) or {}
                ro = smoke.pop("ro", {}) or {}
                print(f"    smoke {json.dumps(smoke)[:1500]}", flush=True)
                print(f"    main {json.dumps(got.get('main'))} per turn shown: "
                      + json.dumps({k: round(v / shown, 4) for k, v in (got.get('main') or {}).items()}), flush=True)
                total = {}
                for counts in prof.values():
                    for name, (n, ms) in counts.items():
                        e = total.setdefault(name, [0, 0.0]); e[0] += n; e[1] += ms
                print("    panes per turn shown (calls, ms): " + json.dumps(
                    {k: [round(n / shown, 2), round(ms / shown, 2)] for k, (n, ms) in sorted(total.items(), key=lambda kv: -kv[1][1])}), flush=True)
                print("    host per turn shown (calls, ms): " + json.dumps(
                    {k: [round(n / shown, 2), round(ms / shown, 2)] for k, (n, ms) in sorted(host.items(), key=lambda kv: -kv[1][1])}), flush=True)
                print(f"    sidebar observer {json.dumps(ro)} geometry asked by {json.dumps(sorted(geo.items(), key=lambda kv: -kv[1])[:6])}", flush=True)
                if got["console"]:
                    print(f"    console {got['console'][:5]}", flush=True)
                if side == "B":
                    if got["error"] or not final.get("idle"):
                        problems.append(f"{query} B{i}: not idle / {got['error']}")
                    for letter, turn, engine, over, (own, engine_turn, _) in final.get("panes") or []:
                        if (turn != final.get("shown") and not over) or own != turn or (engine is not None and engine != turn):
                            problems.append(f"{query} B{i}: world {letter} at {turn}, its page {own}, its engine {engine}/{engine_turn}, shown {final.get('shown')}")
                    smoke = final.get("smoke") or {}
                    if not smoke.get("docs"):
                        problems.append(f"{query} B{i}: no turn shown from a document")
                    errors = [e for e in smoke.get("errors") or [] if "ResizeObserver loop" not in e[1]]
                    if errors:
                        problems.append(f"{query} B{i}: page errors {errors[:3]}")
        print(f"=== {query} where each world stood: A {ends['A']} | B {ends['B']}", flush=True)
        # One game, one engine: a world whose game ended does so on the same
        # turn on both sides (a world still playing when a run was cut short
        # stands wherever it had come to).
        over = lambda got: {pane[0]: pane[1] for pane in (got.get("final") or {}).get("panes") or [] if pane[3]}
        if rows["A"]:
            ref = over(rows["A"][0])
            for i, got in enumerate(rows["B"]):
                apart = {k: (ref[k], v) for k, v in over(got).items() if k in ref and ref[k] != v}
                if apart:
                    problems.append(f"{query} B{i}: games ended elsewhere than A's (A, B): {apart}")
        for mark in ("25", "50", "100", "150", "200"):
            line = []
            for side in ("A", "B"):
                vals = [r["marks"].get(int(mark)) for r in rows[side] if r["marks"].get(int(mark)) is not None]
                line.append(f"{side} {vals} median {statistics.median(vals) if vals else None}")
            print(f"=== {query} to turn {mark}: " + " | ".join(line), flush=True)
    shutil.rmtree(work, ignore_errors=True)
    for problem in problems:
        print(f"STRANGE SMOKE PROBLEM: {problem}", flush=True)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
