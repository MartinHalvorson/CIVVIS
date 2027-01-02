#!/usr/bin/env python3
"""Play the rivals' turn ahead on a fork, in a real browser, against a toy engine.

`beta/shim.js` and `beta/worker.js` are loaded as they ship, over the toy of
`beta/forks_test.py`: an engine that counts what it was asked, here with a game
somebody plays in it. The count says which engine answered. A fork made at
count `n` ends the turn as `n + 1` whatever its engine was asked meanwhile.

What is checked:

  * a turn the page said was ready is answered by the fork that played it, and
    that fork is the page's engine from there on, with the old one let go;
  * reading the world leaves the fork standing, and an order drops it;
  * a turn ended with any other request is the engine's to play;
  * an order during the copy saves making a worker nobody needs;
  * an end while the copy loads drops the worker before it can play;
  * ended before the fork was made, it is the engine's as well;
  * what is asked while the fork answers is answered after the turn;
  * a fork that stops takes nothing with it: the engine plays on;
  * a page that goes on giving orders has a few forks a turn and no more;
  * an engine that is still arriving is asked again, however often it says no;
  * a step of the AI Debugger is played ahead the same way (`/debug`);
  * the memory a fork is made from is given back as soon as it has been read;
  * on a computer of 4 GB it is done while the engine and its fork fit in the
    384 MB the page gives an engine there, and not past that;
  * a computer with two cores does it as well, for the engine and the page take
    one each, but not while the map is dragged;
  * `?turnahead=0`, a computer of 2 GB, one with a single core and a phone make
    none.

That a fork of the real engine plays the same turn, to the same saved game, is
measured against a published build (docs/VIEWER_SMOOTHNESS.md).

Set `CIVVIS_TEST_CHROME` to run this with a particular browser binary.
"""

from __future__ import annotations

import concurrent.futures
import functools
import pathlib
import shutil
import socketserver
import tempfile
import threading
import time

from forks_test import STOPS_ON, Quiet, toy_engine
from headless import Chrome, Devtools, free_port

# A game somebody plays: `spectate` is what says so.
PLAYED = b'{"n":0,"seed":7,"turn":5,"spectate":false,"winner":null,"l":0}'

# The computer is told to the shim, so the checks say the same on any runner.
PAGE = """<!doctype html><html><head><meta charset="utf-8"><title>turn ahead</title></head>
<body><script>
const asked = new URL(location.href).searchParams;
const says = (name, value) => Object.defineProperty(navigator, name, {value, configurable: true});
says("hardwareConcurrency", Number(asked.get("cores") || 8));
says("deviceMemory", Number(asked.get("memory") || 8));
if (asked.has("phone")) says("userAgent", "Mozilla/5.0 (Linux; Android 16) Mobile");
window.engines = {made: 0, gone: 0, gaveBack: []};
const Real = window.Worker;
window.Worker = class extends Real {
  constructor(...args) { super(...args); engines.made++; }
  // What a thread says it gave back (`GIVES_BACK`), and with `?holds=BYTES`
  // the memory every engine says it has.
  get onmessage() { return super.onmessage; }
  set onmessage(hear) {
    super.onmessage = (event) => {
      if (event.data.gaveBack) return void engines.gaveBack.push(event.data.gaveBack);
      if (asked.has("holds") && event.data.meter) event.data.meter.bytes = Number(asked.get("holds"));
      hear(event);
    };
  }
  terminate() { engines.gone++; super.terminate(); }
  // An engine whose second part is still on its way makes no fork yet (`worker.js`).
  postMessage(message, ...rest) {
    if (message.fork !== "leave" || !(window.notYet > 0)) return super.postMessage(message, ...rest);
    notYet--;
    setTimeout(() => this.onmessage({target: this, data: {id: message.id, ok: true, answer: null}}));
  }
};
</script><script src="shim.js"></script></body></html>"""

# Behind the worker as it ships: a buffer given back says how large it was.
GIVES_BACK = """
{
  const given = ArrayBuffer.prototype.transfer;
  ArrayBuffer.prototype.transfer = function (length) {
    if (length === 0) self.postMessage({gaveBack: this.byteLength});
    return given.call(this, length);
  };
}
"""

HELPERS = """
window.END = JSON.stringify({action: {type: "end_turn"}, tiles_held: 1});
window.MOVE = JSON.stringify({action: {type: "move_to", unit: 1, to: [1, 1]}, tiles_held: 1});
window.said = (path, body) => fetch(path, body === undefined
    ? undefined : {method: "POST", body}).then((answer) => answer.json());
window.until = async (what) => {
  for (const by = performance.now() + 10000; !what(); await new Promise((go) => setTimeout(go, 5)))
    if (performance.now() > by) throw new Error("waited 10 s for " + what);
};
window.rest = (ms) => new Promise((go) => setTimeout(go, ms));
// The turn is ready, and a fork has played it.
window.ready = async (body = END) => {
  const played = __civvisBeta.turnAheadPlayed;
  civvisTurnReady(body);
  await until(() => __civvisBeta.turnAheadPlayed > played);
};
// Every fork that was not wanted has been let go.
window.alone = () => until(() => told().alive === 1);
window.told = () => ({hits: __civvisBeta.turnAheadHits, misses: __civvisBeta.turnAheadMisses,
  alive: engines.made - engines.gone, made: engines.made});
true
"""


def opened(port: int, query: str = "") -> tuple[Chrome, Devtools]:
    chrome = Chrome("turn-ahead", "--disable-gpu", url=f"http://127.0.0.1:{port}/{query}")
    dev = chrome.dev
    dev.call("Runtime.enable")
    deadline = time.time() + 30
    while not dev.evaluate("!!(window.__civvisBeta && window.__civvisBeta.ready)"):
        if time.time() > deadline:
            chrome.close()
            raise AssertionError("the toy engine never answered")
        time.sleep(0.1)
    dev.evaluate(HELPERS)
    return chrome, dev


def check_the_turn(dev: Devtools) -> None:
    run = lambda body: dev.evaluate(f"(async () => {{ {body} }})()")  # noqa: E731
    count = 'const n = async () => (await said("/status")).n;'
    on = lambda count, by: (count + by) % 10  # noqa: E731

    got = run(count + """
      const here = await n();
      await ready();
      // Reads, answered by the engine while the fork holds the turn.
      const reads = [await n(), (await said("/route", "{}")).n];
      const turn = (await said("/action", END)).n;
      const after = await n();
      await alone();
      return {here, reads, turn, after, ...told()};""")
    here = got["here"]
    assert got["reads"] == [on(here, 1), on(here, 2)], got
    assert got["turn"] == on(here, 1), ("the fork did not answer", got)
    assert got["after"] == on(here, 2), ("the fork is not the page's engine", got)
    assert (got["hits"], got["misses"], got["alive"]) == (1, 0, 1), got
    print("a turn that was ready is answered by its fork, which is the engine from there on.")

    got = run(count + """
      const here = await n();
      await ready();
      const before = told();
      const moved = (await said("/action", MOVE)).n;
      const turn = (await said("/action", END)).n;
      return {here, moved, turn, before, after: told()};""")
    assert (got["moved"], got["turn"]) == (on(got["here"], 1), on(got["here"], 2)), got
    assert got["before"]["alive"] == 2 and got["after"]["alive"] == 1, got
    assert got["after"]["hits"] == got["before"]["hits"], got
    assert got["after"]["misses"] == got["before"]["misses"] + 1, got
    print("an order after it drops the fork, and the engine plays the turn.")

    got = run(count + """
      const here = await n(), before = told();
      await ready();
      const other = JSON.stringify({action: {type: "end_turn"}, tiles_held: 2});
      const turn = (await said("/action", other)).n;
      await alone();
      return {here, turn, before, after: told()};""")
    assert got["turn"] == on(got["here"], 1) and got["after"]["hits"] == got["before"]["hits"], got
    assert got["after"]["alive"] == 1, got
    print("a turn ended with another request is the engine's.")

    got = run(count + """
      const here = await n(), before = told();
      civvisTurnReady(END);
      const turn = (await said("/action", END)).n;
      await rest(250);
      await alone();
      return {here, turn, after: await n(), before, now: told()};""")
    assert (got["turn"], got["after"]) == (on(got["here"], 1), on(got["here"], 2)), got
    assert got["now"]["hits"] == got["before"]["hits"] and got["now"]["alive"] == 1, got
    print("a turn ended before its fork was made is the engine's.")

    got = run(count + """
      const here = await n();
      await ready();
      const [turn, during, order] = await Promise.all([
        said("/action", END), said("/status"), said("/action", MOVE)]);
      return {here, all: [turn.n, during.n, order.n], ...told()};""")
    assert got["all"] == [on(got["here"], by) for by in (1, 2, 3)], got
    assert got["hits"] == 2, got
    print("what is asked while the fork answers comes after the turn, on the same engine.")


def check_an_order_during_copy(dev: Devtools) -> None:
    # Post a real move behind "leave", in the same task, before the worker can reply.
    got = dev.evaluate("""(async () => {
      await said("/status");
      const post = Worker.prototype.postMessage;
      let moved;
      Worker.prototype.postMessage = function(message, ...rest) {
        post.call(this, message, ...rest);
        if (message.fork === "leave") moved = said("/action", MOVE);
      };
      const before = told();
      civvisTurnReady(END);
      await until(() => moved);
      const n = (await moved).n;
      return {before, n, after: (await said("/status")).n, ...told()};
    })()""")
    assert got["after"] == (got["n"] + 1) % 10 and got["misses"] == 1, got
    assert got["made"] == got["before"]["made"] and got["alive"] == 1, got
    print("an order during the copy left no worker to start.")


def check_an_end_during_adoption(dev: Devtools) -> None:
    # Hold the reply from the new worker. Giving up this copy must not wait
    # for adoption to finish. An extra read distinguishes the two engines.
    got = dev.evaluate("""(async () => {
      const here = (await said("/status")).n;
      const post = Worker.prototype.postMessage;
      let copied = false;
      Worker.prototype.postMessage = function(message, ...rest) {
        if (message.fork === "adopt") this.onmessage = (event) => {
          if (event.data.id === message.id) copied = true;
        };
        post.call(this, message, ...rest);
      };
      const before = told();
      civvisTurnReady(END);
      await until(() => copied);
      Worker.prototype.postMessage = post;
      await said("/status");
      const turn = (await said("/action", END)).n;
      const cancelled = told();
      await ready();
      const next = (await said("/action", END)).n;
      await until(() => told().alive === cancelled.alive);
      return {here, turn, next, before, cancelled, ...told()};
    })()""")
    assert got["turn"] == (got["here"] + 2) % 10 and got["next"] == (got["turn"] + 1) % 10, got
    assert got["cancelled"]["made"] == got["before"]["made"] + 1 and got["cancelled"]["alive"] == 1, got
    assert (got["hits"], got["misses"], got["alive"]) == (1, 1, 1), got
    print("ending a turn while its copy loaded let it go and the next fork played.")


def check_a_fork_that_stops(dev: Devtools) -> None:
    got = dev.evaluate(f"""(async () => {{
      const here = (await said("/status")).n;
      const made = engines.made;
      civvisTurnReady("x".repeat({STOPS_ON}));
      await until(() => engines.made > made);
      await alone();
      return {{here, after: (await said("/action", END)).n, card: !!document.getElementById("civvis-stopped"), ...told()}};
    }})()""")
    assert got["after"] == (got["here"] + 1) % 10 and not got["card"] and got["hits"] == 0, got
    print("a fork that stops takes nothing with it.")


def check_a_few_a_turn(dev: Devtools) -> None:
    got = dev.evaluate("""(async () => {
      const made = engines.made;
      // The page has heard of its world, and each fork is made before the order.
      await said("/status");
      for (let order = 0; order < 4; order++) { await ready(); await said("/action", MOVE); }
      for (let order = 0; order < 3; order++) { civvisTurnReady(END); await rest(150); await said("/action", MOVE); }
      await alone();
      return {forks: engines.made - made, ...told()};
    })()""")
    assert got["forks"] == 4, got
    print("a page that goes on giving orders has a few forks a turn and no more.")


def check_a_step(dev: Devtools) -> None:
    got = dev.evaluate("""(async () => {
      const step = JSON.stringify({op: "step", strategy: "jack"}), start = told().hits;
      const here = (await said("/status")).n, played = __civvisBeta.turnAheadPlayed;
      civvisTurnReady(step, "/debug");
      while (__civvisBeta.turnAheadPlayed === played) await rest(10);
      const one = (await said("/debug", step)).n, hit = told().hits - start;
      civvisTurnReady(step, "/debug");
      while (__civvisBeta.turnAheadPlayed === played + 1) await rest(10);
      const other = (await said("/action", step)).n;
      return {here, one, hit, other, after: told().hits - start};
    })()""")
    assert got["one"] == (got["here"] + 1) % 10 and got["hit"] == 1, got
    assert got["other"] == (got["here"] + 2) % 10 and got["after"] == 1, got
    print("a step of the AI Debugger is played ahead too, and is the answer to that request alone.")


def check_not_yet(dev: Devtools) -> None:
    got = dev.evaluate("""(async () => {
      const here = (await said("/status")).n, made = engines.made;
      window.notYet = 5;
      while (notYet) { civvisTurnReady(END); await rest(100); }
      const during = engines.made - made;
      await ready();
      return {here, during, turn: (await said("/action", END)).n, ...told()};
    })()""")
    assert got["during"] == 0 and got["hits"] == 1 and got["turn"] == (got["here"] + 1) % 10, got
    print("while part of the engine is on its way there is no fork, and after that there is.")


def check_memory_given_back(dev: Devtools) -> None:
    got = dev.evaluate("""(async () => {
      await said("/status");
      await ready();
      const one = engines.gaveBack.length;
      await said("/action", END);
      await ready();
      return {one, sizes: engines.gaveBack};
    })()""")
    # One for each fork, and the second as large as the engine had grown to.
    assert got["one"] == 1 and len(got["sizes"]) == 2, got
    assert got["sizes"][1] > got["sizes"][0] > 0 and got["sizes"][1] % 65536 == 0, got
    print("the memory a fork was made from is given back once it has been read.")


def check_a_hand_on_the_map(dev: Devtools, waits: bool) -> None:
    """With two cores a map that is dragged comes first; with more the turn is played all the same."""
    got = dev.evaluate("""(async () => {
      let hand = true;
      await said("/status");
      civvisTurnReady(END, "/action", () => hand);
      await rest(500);
      const dragged = __civvisBeta.turnAheadPlayed;
      hand = false;
      await until(() => __civvisBeta.turnAheadPlayed === 1);
      await said("/action", END);
      return {dragged, hits: told().hits};
    })()""")
    assert got == {"dragged": 0 if waits else 1, "hits": 1}, got
    print("a turn waits for the hand to leave the map." if waits else "with cores to spare a turn is played under a drag.")


def check_none(dev: Devtools, why: str) -> None:
    got = dev.evaluate("""(async () => {
      civvisTurnReady(END);
      await rest(400);
      const before = (await said("/status")).n;
      return {before, turn: (await said("/action", END)).n, ...told()};
    })()""")
    assert got["made"] == 1 and got["turn"] == (got["before"] + 1) % 10, (why, got)
    print(f"{why}: no fork is made.")


def main() -> int:
    here = pathlib.Path(__file__).resolve().parent
    stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-turn-ahead-"))
    for script in ("shim.js", "worker.js"):
        shutil.copy(here / script, stage / script)
    with (stage / "worker.js").open("a", encoding="utf-8") as shipped:
        shipped.write(GIVES_BACK)
    (stage / "civvis.wasm").write_bytes(toy_engine(PLAYED))
    (stage / "build.json").write_text('{"commit":"test"}', encoding="utf-8")
    (stage / "index.html").write_text(PAGE, encoding="utf-8")
    port = free_port()
    server = socketserver.ThreadingTCPServer(("127.0.0.1", port), functools.partial(Quiet, directory=str(stage)))
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    pages = [
        ("", check_the_turn),
        ("", check_an_order_during_copy),
        ("", check_an_end_during_adoption),
        ("", check_a_fork_that_stops),
        ("", check_a_few_a_turn),
        ("", check_not_yet),
        ("", check_a_step),
        ("?turnahead=0", lambda dev: check_none(dev, "`?turnahead=0`")),
        ("", check_memory_given_back),
        (f"?memory=4&holds={192 << 20}", check_the_turn),
        (f"?memory=4&holds={(192 << 20) + 65536}",
         lambda dev: check_none(dev, "a computer of 4 GB, its engine past half its room")),
        (f"?memory=8&holds={900 << 20}", check_the_turn),
        ("?cores=2", check_the_turn),
        ("?cores=2", lambda dev: check_a_hand_on_the_map(dev, True)),
        ("?cores=4", lambda dev: check_a_hand_on_the_map(dev, False)),
        ("?cores=1", lambda dev: check_none(dev, "a computer with one core")),
        ("?memory=2", lambda dev: check_none(dev, "a computer of 2 GB")),
        ("?phone", lambda dev: check_none(dev, "a phone")),
    ]

    def one(page: tuple) -> None:
        query, check = page
        chrome, dev = opened(port, query)
        try:
            check(dev)
        finally:
            chrome.close()

    try:
        # A browser each, three at a time.
        with concurrent.futures.ThreadPoolExecutor(3) as at_once:
            list(at_once.map(one, pages))
        print("the rivals' turn is played ahead on a fork, and only then taken.")
        return 0
    finally:
        server.shutdown()
        server.server_close()
        shutil.rmtree(stage, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
