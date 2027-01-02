#!/usr/bin/env python3
"""Exercise the browser-side WASM clock against a deterministic worker."""

from __future__ import annotations

import functools
import gzip
import http.server
import json
import pathlib
import re
import shutil
import socketserver
import tempfile
import threading
import time

from headless import Chrome, free_port, page_at


HARNESS = """<!doctype html><html><head><meta charset="utf-8">
<script>
window.fakeNow = 0;
Object.defineProperty(performance, "now", { value: () => window.fakeNow });
// The line is the harness's as well. Chrome says what kind of line a page is
// on from what the machine's own connection has lately been doing, and the
// shim fetches no whole engine ahead on one that says 2G or 3G
// (`keepWholeEngine`): a test of that fetch is then a test of the host's
// line that day.
Object.defineProperty(navigator, "connection", {
  value: { effectiveType: new URL(location.href).searchParams.get("line") || "4g", saveData: false },
  configurable: true,
});
// `?safari=1`: a browser that says it is Apple's, and knows no `prefetch`.
if (new URL(location.href).searchParams.has("safari")) {
  Object.defineProperty(navigator, "vendor", { value: "Apple Computer, Inc.", configurable: true });
  const supports = DOMTokenList.prototype.supports;
  DOMTokenList.prototype.supports = function (token) { return token !== "prefetch" && supports.call(this, token); };
}
window.workerCalls = [];
window.workerBodies = [];
// Every file the page asks the network for, with the priority it names, and
// every request put to an engine's thread, in the order they were made.
window.askedInOrder = [];
// `?hold=END` keeps a file whose name ends so from arriving until the test
// calls `releaseFiles()`, as a slow line would, and `?lose=END` fails the
// request for it.
window.heldFiles = [];
window.releaseFiles = () => window.heldFiles.splice(0).forEach((send) => send());
const harnessFetch = window.fetch.bind(window);
window.fetch = (input, init) => {
  const name = String(input instanceof Request ? input.url : input).split("?")[0].split("/").pop();
  window.askedInOrder.push(`file ${name}${init && init.priority ? " " + init.priority : ""}`);
  const named = (how) => {
    const end = new URL(location.href).searchParams.get(how);
    return !!end && name.endsWith(end);
  };
  // The site's own report form, where the test has it answer.
  if (name === "report" && window.reportAnswer) {
    window.reported = JSON.parse(init.body);
    return Promise.resolve(new Response(JSON.stringify(window.reportAnswer)));
  }
  if (named("lose")) return Promise.reject(new TypeError(`${name} was lost`));
  if (named("hold")) return new Promise((send) => window.heldFiles.push(() => send(harnessFetch(input, init))));
  return harnessFetch(input, init);
};
window.betweenGameCountdownMs = 10000;
// A watched world, played the way the module plays one: a request naming the
// frame on the table plays the next, and any other is answered as it stands.
// It opens at Blitz, as the module does.
window.world = { seed: 11, turn: 1, sequence: 0, cursor: 0, paused: false, pace: 500 };
const watched = (path) => /[?&]viewer=watch/.test(path) || /[?&]have=11:/.test(path);
// `?slow=1` holds every `/runtime` reply until the test calls
// `releaseRuntime()`, so the loading notice stays up for as long as the test
// needs to attach and read it. A fixed delay here raced Chrome's startup: the
// notice came and went before DevTools attached on a busy CI runner.
window.holdRuntime = new URL(location.href).searchParams.has("slow");
// `?cold=1` holds every reply, as an engine still downloading would.
window.holdAll = new URL(location.href).searchParams.has("cold");
window.workerSeeds = [];
window.heldRuntime = [];
window.releaseRuntime = () => {
  window.holdRuntime = false;
  window.holdAll = false;
  window.heldRuntime.splice(0).forEach((deliver) => deliver());
};
// What the engine's thread is told of the engine this browser holds, and
// what it says of its own download when it first answers: all of it arrived
// by its address, or (`?patched`) it was made from the engine held.
window.engineFromTold = [];
window.engineHeldTold = [];
window.engineHalvesTold = [];
// The engine's files the page reads for that thread, and each as it is handed over.
window.engineFilesTold = [];
window.engineFilesHanded = [];
// And of an engine kept with a world on it (`kept` in worker.js).
window.engineKeptTold = [];
window.engineSays = new URL(location.href).searchParams.has("patched")
  ? { attempt: 0, done: true, patched: true } : { attempt: 0, done: true, held: true };
// What an engine still arriving says of its download: the test reports how
// many of its bytes are in, and each thread hears it as its own.
window.workers = [];
window.codeAsked = [];
// `?reads=MS`: how long this browser takes to read what it keeps.
if (new URL(location.href).searchParams.has("reads")) {
  const match = Cache.prototype.match, ms = Number(new URL(location.href).searchParams.get("reads"));
  Cache.prototype.match = function (...what) { return new Promise((done) => setTimeout(done, ms)).then(() => match.apply(this, what)); };
}
window.codeAfter = Number(new URL(location.href).searchParams.get("behind"));
// `?soon=1`: what the page does eight seconds on (the next visit's world), it
// does at once.
if (new URL(location.href).searchParams.has("soon")) {
  const later = window.setTimeout;
  window.setTimeout = (run, ms, ...more) => later(run, ms === 8000 ? 10 : ms, ...more);
}
window.engineTells = (loading) => window.workers.forEach((worker) =>
  worker.onmessage && worker.onmessage({ target: worker, data: { loading: { attempt: 0, ...loading } } }));
window.engineLoads = (bytes) => window.engineTells({ bytes });
window.Worker = class {
  constructor() { this.onmessage = null; this.onerror = null; window.workers.push(this); }
  terminate() { this.gone = true; }
  postMessage(message) {
    if (message.engineFrom) { engineFromTold.push(message.engineFrom); return; }
    if (message.engineHeld) { engineHeldTold.push(message.engineHeld); return; }
    if (message.engineFiles) { engineFilesTold.push(message.engineFiles); return; }
    if (message.engineFile) { engineFilesHanded.push([message.engineFile, message.bytes && new TextDecoder().decode(message.bytes)]); return; }
    if (message.kept) { engineKeptTold.push([message.kept, message.cache]); return; }
    if (message.engineHalves) {
      // What the thread says when a world may play on the first part.
      if (!message.engineHalves.held) window.engineSays = { attempt: 0, done: true };
      engineHalvesTold.push(message.engineHalves);
      return;
    }
    // An engine's code, for another: none while the rest of it is on its way
    // (`codeAfter`: how many times it is asked for before it is all there).
    if (message.fork === "leave" && message.code) {
      codeAsked.push(message.idle);
      const answer = window.codeAfter-- > 0 ? null : { module: "the engine's code" };
      setTimeout(() => this.onmessage({ target: this, data: { id: message.id, ok: true, answer } }), 0);
      return;
    }
    // And that other one, which is asked for a world of its own.
    if (message.fork === "fresh" && message.module) this.made = { module: message.module, asked: [] };
    // It keeps its memory as it is then (`?full=1`: there is no room).
    else if (message.fork === "keep") {
      this.made.asked.push(["keep", message.as]);
      const full = new URL(location.href).searchParams.has("full");
      (full ? Promise.reject(new Error("no room")) : caches.open(message.cache).then((kept) => kept.put(message.as, new Response(`its memory at ${this.made.asked.length}`))))
        .then(() => ({ ok: true, answer: null }), (error) => ({ ok: false, error: error.message }))
        .then((said) => this.onmessage({ target: this, data: { id: message.id, ...said } }));
      return;
    }
    else if (this.made) {
      this.made.asked.push([message.method, message.path, message.body, message.seed]);
      const said = message.path === "/rules" ? { rules_of: message.seed }
        : { seed: message.seed, turn: 1, frame_sequence: 0, spectate: true, ahead: true, map: { tiles: [{}, {}, {}] } };
      const answer = new TextEncoder().encode(JSON.stringify(said));
      setTimeout(() => this.onmessage({ target: this, data: { id: message.id, ok: true, answer } }), 0);
      return;
    }
    // An error in the engine (`stopOn`: the path it happens on, once) ends it:
    // nothing is answered after it until the page asks for it afresh.
    if (message.fork === "fresh") {
      this.stopped = false;
      workerCalls.push("fresh");
      setTimeout(() => this.onmessage({ target: this, data: { id: message.id, ok: true, answer: null } }), 0);
      return;
    }
    if (window.stopOn && message.path.startsWith(window.stopOn)) { window.stopOn = null; this.stopped = true; }
    if (this.stopped) {
      workerCalls.push(`${message.path} refused`);
      setTimeout(() => this.onmessage({ target: this, data: { id: message.id, ok: false,
        error: "panicked at src/game.rs:1:\\nno entry", stopped: true } }), 0);
      return;
    }
    askedInOrder.push(`engine ${message.path}`);
    workerCalls.push(message.path);
    workerBodies.push([message.path, message.body]);
    workerSeeds.push(message.seed);
    let answer;
    if (message.path === "/runtime") {
      answer = { commit: new URL(location.href).searchParams.get("build") || "test" };
    } else if (message.path.startsWith("/state") && message.path.includes("&baked=")) {
      answer = null;
    } else if (message.path.startsWith("/state") && watched(message.path)) {
      const w = window.world;
      const have = (/[?&]have=([^&]*)/.exec(message.path) || [])[1];
      const stepped = have === `${w.seed}:${w.turn}:0:${w.sequence}` && !w.paused;
      if (stepped) { w.turn++; w.sequence++; w.cursor += 5; }
      answer = {
        seed: w.seed, turn: w.turn, frame_sequence: w.sequence, spectate: true,
        paused: w.paused, pace: w.pace, winner: null, finished: false,
        frame_budget_ms: 0, stepped, asked: message.path,
        ...(/[?&]think=/.test(message.path) ? { ai_reasoning: { cursor: w.cursor, thoughts: [] } } : {}),
      };
    } else if (message.path.startsWith("/reasoning")) {
      const w = window.world;
      answer = { seed: w.seed, view_player: null, ai_reasoning: { cursor: w.cursor, thoughts: [] } };
    } else if (message.path.startsWith("/state") && message.path.includes("seat=1")) {
      answer = { seed: 9, turn: 42, winner: null, spectate: false, difficulty: "king",
        players: [{ civ: "Rome" }] };
    } else if (message.path.startsWith("/state") && message.path.includes("have=priced")) {
      answer = { seed: 7, turn: 3, winner: null, frame_budget_ms: 700 };
    } else if (message.path.startsWith("/state")) {
      answer = {
        seed: 7, turn: 227, winner: 0, server_commit: "test",
        between_game_countdown_ms: window.betweenGameCountdownMs,
      };
    } else if (message.path === "/pace") {
      const asked = JSON.parse(message.body || "{}");
      const requested = asked.between_game_countdown_ms;
      if ([0, 3000, 5000, 10000].includes(requested))
        window.betweenGameCountdownMs = requested;
      if (typeof asked.paused === "boolean") window.world.paused = asked.paused;
      if (typeof asked.ms === "number") window.world.pace = asked.ms;
      answer = { between_game_countdown_ms: window.betweenGameCountdownMs };
    } else if (message.path === "/status") {
      answer = { seed: 7, finished: window.statusFinished !== false };
    } else if (message.path === "/play-on") {
      answer = window.noMoreTurns ? { seed: 7, turn: 227, winner: 0, error: "no result to play on past" }
        : { seed: 7, turn: 227, winner: null, error: null, between_game_countdown_ms: window.betweenGameCountdownMs };
    } else if (message.path === "/next-game") {
      answer = { seed: 8, turn: 1, winner: null };
    } else if (message.path === "/save") {
      // Bigger than localStorage's whole quota, which is the point: a long
      // game must still fit. The envelope is the shape the engine answers.
      answer = { format: "civvis", game: { turn: 42, padding: "x".repeat(6 * 1024 * 1024) } };
    } else if (message.path === "/load") {
      answer = { turn: JSON.parse(message.body).game.game.turn, error: null };
    } else {
      answer = {};
    }
    const bytes = new TextEncoder().encode(JSON.stringify(answer));
    const deliver = () => setTimeout(() => {
      if (message.path === "/runtime") this.onmessage({ target: this, data: { loading: window.engineSays } });
      this.onmessage({ data: { id: message.id, ok: true, answer: bytes } });
    }, 0);
    if ((message.path === "/runtime" && window.holdRuntime) || window.holdAll) window.heldRuntime.push(deliver);
    else deliver();
  }
};
</script>
<script src="shim.js"></script>
<script>
// `?site=1` is the public site, whose viewer opens at Lightning. The real page
// sets this from its hostname, in a script after the shim's, and here it has to
// be after it too: until 2026-12-31 it was before, and what the shim read too
// soon passed here and failed on the site.
window.CIVVIS_PUBLISHED_SITE = new URL(location.href).searchParams.has("site");
</script></head><body></body></html>"""


def check_opening_settings_match_the_viewer(here: pathlib.Path) -> None:
    """The shim sends the viewer's opening pace and hold ahead of its first read.

    They are the viewer's rules, restated in a second file, and a restatement
    drifts. If it did, nothing would break outright — the viewer would post
    its own choice on its first frame, as it always used to — so the cost
    would come back silently: two whole-state answers drawn on the first
    frame, and a first frame read ahead at the wrong pace. Hold the two files
    to the same keys and values here instead.
    """
    shim = (here / "shim.js").read_text(encoding="utf-8")
    viewer = (here.parent / "web" / "assets" / "app.js").read_text(encoding="utf-8")
    page = (here.parent / "web" / "index.html").read_text(encoding="utf-8")

    def constant(source: str, name: str) -> str:
        found = re.search(rf"const {name} = ([^;]+);", source)
        assert found, f"{name} is not declared"
        return found.group(1).strip()

    def numbers(text: str) -> set[int]:
        return {int(value) for value in re.findall(r"\d+", text)}

    def offered(select_id: str) -> set[int]:
        block = re.search(rf'<select id="{select_id}".*?</select>', page, re.S)
        assert block, f"#{select_id} is not on the page"
        return {int(value) for value in re.findall(r'<option value="(\d+)"', block.group(0))}

    assert constant(shim, "WATCH_PACE_KEY") == constant(viewer, "PACE_KEY"), "pace key"
    assert constant(shim, "FINALE_KEY") == constant(viewer, "BETWEEN_GAME_COUNTDOWN_KEY"), "hold key"
    standings = (here.parent / "web" / "assets" / "app_standings.js").read_text(encoding="utf-8")
    assert constant(shim, "ALWAYS_PLAY_ON_KEY") == constant(standings, "ALWAYS_PLAY_ON_KEY"), "always-on key"
    assert constant(shim, "PUBLISHED_SITE_PACE_MS") == constant(viewer, "PUBLISHED_SITE_PACE_MS")
    assert numbers(constant(shim, "WATCH_PACES_MS")) == offered("specspeed"), "offered paces"
    # A pace kept from before the list changed is read the same way by both.
    retired = "const picked = kept === 4000 ? 5000 : kept;"
    assert retired in shim and retired in viewer, "the two read a retired pace differently"
    assert 4000 not in offered("specspeed") and 5000 in offered("specspeed"), "the retired pace and its heir"
    assert numbers(constant(shim, "FINALE_OPTIONS_MS")) == offered("between-game-countdown")
    # The hold a full game opens on when nothing was picked by hand.
    assert "const ms = tactics ? 3_000 : 5_000;" in viewer, "the viewer's default hold moved"
    assert constant(shim, "DEFAULT_FINALE_MS") == "5000", "the shim's default hold"


def check_read_ahead(dev) -> None:
    """One frame is asked for early, the page's own next request, and never two."""
    calls = lambda: dev.evaluate("window.workerCalls")
    steps = lambda: [path for path in calls() if "have=11:" in path]
    report = lambda: dev.evaluate(
        "({hits: __civvisBeta.aheadHits, misses: __civvisBeta.aheadMisses})"
    )
    read = lambda target: dev.evaluate(f"fetch({target!r}).then(r => r.json())")
    post = lambda path, body: dev.evaluate(
        f"fetch({path!r}, {{method:'POST', body:JSON.stringify({body})}}).then(r => r.json())"
    )

    def settle(count: int) -> list[str]:
        """Wait for the engine requests that are coming, then prove no more do."""
        deadline = time.time() + 5
        while time.time() < deadline and len(steps()) < count:
            time.sleep(0.02)
        time.sleep(0.25)
        seen = steps()
        assert len(seen) == count, f"expected {count} frame requests, saw {seen}"
        return seen

    # At Blitz a frame is one seat's move, held for its share of the turn:
    # the engine is done long before the page may have it. Nothing is asked
    # for early, on the opening read or on any after it.
    dev.evaluate("window.world.pace = 500, true")
    opening = read("/state?painted=&viewer=watch&think=0")
    assert opening["turn"] == 1 and opening["pace"] == 500, opening
    settle(0)
    seat = read("/state?painted=1&viewer=watch&have=11:1:0:0&think=0")
    assert seat["turn"] == 2 and seat["stepped"] is True, seat
    settle(1)
    dev.evaluate("Object.assign(window.world, {turn: 1, sequence: 0, cursor: 0}), true")
    dev.evaluate("window.workerCalls.length = 0, true")

    # At Lightning the opening read is followed at once by the request for the
    # frame after it — the page's own next request, before the page makes it.
    # The reasoning panel is folded on nearly every visit, so the page will name
    # no thought, whatever the opening read named.
    dev.evaluate("window.world.pace = 0, true")
    opening = read("/state?painted=&viewer=watch&think=0")
    assert opening["turn"] == 1, opening
    assert settle(1) == ["/state?have=11:1:0:0"], steps()

    # The page asks, in the words the viewer uses, and is handed that frame.
    # The engine was not asked twice for it, and exactly one more is asked for.
    second = read("/state?painted=1&world=11&finished=0&frame=0&viewer=watch&have=11:1:0:0")
    assert second["turn"] == 2 and second["stepped"] is True and "ai_reasoning" not in second, second
    assert second["asked"] == "/state?have=11:1:0:0", second
    assert report() == {"hits": 1, "misses": 0}, report()
    assert settle(2)[1] == "/state?have=11:2:0:1", steps()

    # A read that names no frame — the globe's geometry, the reasoning a panel
    # asks for as it opens — and the heartbeat that restates the pause the page
    # already has leave it standing.
    read("/state?planet=1&viewer=watch")
    read("/reasoning?think=0")
    post("/spectator-status", "{paused:false}")
    third = read("/state?painted=2&viewer=watch&have=11:2:0:1")
    assert third["turn"] == 3 and third["asked"] == "/state?have=11:2:0:1", third
    assert report() == {"hits": 2, "misses": 0}, report()
    settle(3)

    # The panel is open now, and the page names the last thought it holds. That
    # is a miss once, for the frame was asked for without, and then the guess.
    asks = "/state?painted=3&viewer=watch&have=11:3:0:2&think=10"
    opened = read(asks)
    assert opened["asked"] == asks and opened["ai_reasoning"]["cursor"] == 15, opened
    assert opened["turn"] == 4 and opened["stepped"] is False, opened
    assert report() == {"hits": 2, "misses": 1}, report()
    assert settle(5)[-1] == "/state?have=11:4:0:3&think=15", steps()
    fifth = read("/state?painted=4&viewer=watch&have=11:4:0:3&think=15")
    assert fifth["turn"] == 5 and fifth["asked"] == "/state?have=11:4:0:3&think=15", fifth
    assert report() == {"hits": 3, "misses": 1}, report()
    settle(6)

    # A pause changes what a state says, so the frame asked for before it is
    # not shown after it. The page's request goes to the engine as written and
    # is answered with the world as it stands: held, and already one frame on.
    post("/pace", "{paused:true}")
    asks = "/state?painted=5&viewer=watch&have=11:5:0:4&think=20"
    held = read(asks)
    assert held["asked"] == asks and held["paused"] is True, held
    assert held["turn"] == 6 and held["stepped"] is False, held
    assert report() == {"hits": 3, "misses": 2}, report()
    # Nothing is read ahead while the world is held.
    settle(7)

    # And the page's request for the turn after a held one is itself held, as
    # a socket server holds it: for a second, or until the engine is asked for
    # something that could change the answer, whichever is first. It was
    # answered every 150 ms and the page drew the same turn again each time.
    # (The stage's `performance.now` is a stand-in, so the wall clock times
    # it; `have=held` names no frame, so the counts above and below stand.)
    waiting = "/state?painted=5&viewer=watch&have=held&think=20"
    waited = dev.evaluate(
        "(async () => { const from = Date.now();"
        f" await fetch({waiting!r}).then(r => r.json()); return Date.now() - from; }})()"
    )
    assert waited >= 900, waited
    # A heartbeat that restates the pause is not kept (`keepsReadAhead`), and
    # lets the held request go, as the resume does and by the same line. Told
    # by the order the engine is asked in, not by the clock: 400 ms on, the
    # engine has not been asked for the held turn (at 150 ms it had been), and
    # it is asked for it after the heartbeat that let it go.
    let_go = dev.evaluate(
        "(async () => { const before = window.workerCalls.length;"
        f" const held = fetch({waiting!r}).then(r => r.json());"
        " await new Promise(done => setTimeout(done, 400));"
        " const early = window.workerCalls.slice(before);"
        " await fetch('/spectator-status', {method:'POST', body:JSON.stringify({paused:true})});"
        " const answer = await held;"
        " return {early, asked: window.workerCalls.slice(before), paused: answer.paused}; })()"
    )
    assert let_go["early"] == [] and let_go["paused"] is True, let_go
    assert let_go["asked"] == ["/spectator-status", waiting], let_go
    settle(7)

    # A pause acknowledged without a copy of the world leaves the
    # picture to the usual turn loop. Only the second read is idle.
    post("/pace", "{paused:true, state:false}")
    holds = dev.evaluate(
        "(async () => { const timer = window.setTimeout; let held = 0;"
        " window.setTimeout = (fn, ms, ...args) => {"
        "   if (ms === 1000) { held++; ms = 0; } return timer(fn, ms, ...args); };"
        f" try {{ const read = () => fetch({waiting!r}).then(r => r.json());"
        " const first = await read(), waits = held; await read();"
        " return [first.paused, waits, held]; } finally { window.setTimeout = timer; } })()"
    )
    assert holds == [True, 0, 1], holds

    # Resumed, the page asks for the next frame and the read-ahead resumes.
    post("/pace", "{paused:false}")
    resumed = read("/state?painted=6&viewer=watch&have=11:6:0:5&think=25")
    assert resumed["turn"] == 7 and resumed["stepped"] is True, resumed
    assert settle(9)[-1] == "/state?have=11:7:0:6&think=30", steps()

    # A page that has not taken in the reasoning it was handed — the viewer
    # does that only when it repaints its side panel — names an older thought.
    # That is a miss once, and from then on the thought it names is the guess.
    # The world is already one frame past the page: the state the page holds
    # ended on the thought before this one, and the page names the one before
    # that.
    w = dev.evaluate("window.world")
    stale = w["cursor"] - 10
    asks = f"/state?painted=7&viewer=watch&have=11:7:0:6&think={stale}"
    lagging = read(asks)
    assert lagging["asked"] == asks and lagging["turn"] == 8, lagging
    assert report() == {"hits": 3, "misses": 3}, report()
    assert settle(11)[-1] == f"/state?have=11:8:0:7&think={stale}", steps()
    repeated = read(f"/state?painted=8&viewer=watch&have=11:8:0:7&think={stale}")
    assert repeated["turn"] == 9 and repeated["stepped"] is True, repeated
    assert report() == {"hits": 4, "misses": 3}, report()
    assert settle(12)[-1] == f"/state?have=11:9:0:8&think={stale}", steps()

    # A page that asks for something else is answered by the engine, not by
    # the guess: each time the request goes through as written. Three such in
    # a row and this visit stops guessing.
    for miss in range(3):
        before = len(steps())
        w = dev.evaluate("window.world")
        asks = (
            f"/state?painted=0&viewer=watch&have=11:{w['turn'] - 1}:0:{w['sequence'] - 1}"
            f"&think={w['cursor'] - 5 + 1}"
        )
        answer = read(asks)
        assert answer["asked"] == asks and answer["stepped"] is False, answer
        # The forwarded request, and — until the third miss — a fresh guess.
        settle(before + (2 if miss < 2 else 1))
    assert report() == {"hits": 4, "misses": 6}, report()
    w = dev.evaluate("window.world")
    asks = f"/state?painted=0&viewer=watch&have=11:{w['turn']}:0:{w['sequence']}&think={w['cursor']}"
    before = len(steps())
    played = read(asks)
    assert played["asked"] == asks and played["stepped"] is True, played
    settle(before + 1)

    # A page that changes its pace may ask differently from then on, so the
    # guessing starts again.
    post("/pace", "{ms:0}")
    w = dev.evaluate("window.world")
    asks = f"/state?painted=0&viewer=watch&have=11:{w['turn']}:0:{w['sequence']}&think={w['cursor']}"
    before = len(steps())
    again = read(asks)
    assert again["asked"] == asks and again["stepped"] is True, again
    settle(before + 2)

    # What the page is handed is the answer itself, read the way the viewer
    # reads it, and still text for anything that asks for text.
    shape = dev.evaluate(
        """fetch('/runtime').then(async (response) => ({
          ok: response.ok, status: response.status,
          json: (await response.json()).commit,
          text: JSON.parse(await response.clone().text()).commit,
        }))"""
    )
    assert shape == {"ok": True, "status": 200, "json": "test", "text": "test"}, shape

    # A request is with the engine when `fetch` returns, not a microtask
    # later: what the caller does next in the same task (the debugger draws
    # the turn it has) is not ahead of it.
    told = dev.evaluate(
        """(() => {
          const before = window.workerCalls.length;
          fetch('/runtime');
          return window.workerCalls.slice(before);
        })()"""
    )
    assert told == ["/runtime"], told


def opening_settings(dev) -> list[dict]:
    """Every `/pace` body the engine has been sent, in order."""
    return [
        json.loads(body)
        for path, body in dev.evaluate("window.workerBodies")
        if path == "/pace"
    ]


def wait_for_harness(dev, url_part: str) -> None:
    """Wait until the page at `url_part` has a shim that reports ready.

    A reload keeps the first page's `?slow=1`, so its `/runtime` reply is held
    again; let it go, or the reloaded shim never reports ready at all.
    """
    deadline = time.time() + 15
    while time.time() < deadline:
        try:
            if dev.evaluate(
                f"location.href.includes({url_part!r}) && !!window.__civvisBeta && "
                "(window.releaseRuntime(), window.__civvisBeta.ready)"
            ):
                return
        except Exception:
            # The execution context is replaced while the page navigates.
            pass
        time.sleep(0.1)
    raise AssertionError(f"the page at {url_part} never reported ready")


BAKED_SEED = 424242


#: What a visit leaves in the browser for the visit after it.
KEPT_BY_A_VISIT = ("civvis-watch-pace", "civvis-between-game-countdown", "civvis-engine-seen", "civvis-engine-parts", "civvis-next-world")
#: A page of this server that runs no shim (`main` writes it).
NOTHING = "nothing.html"


def forget_the_visits_before(dev, port: int) -> None:
    """Leave the page that is up, then clear what a visit keeps
    (`KEPT_BY_A_VISIT`): in that order, so that the next page opened is a
    first visit.

    Cleared the other way round, on the page that is up, the keys can be
    written again before that page is gone. The stand-in engine answers on a
    timer, and what it says of its download with its first answer
    (`engineSays`: held) is what makes the shim note the engine as held
    (`civvis-engine-seen`). A check that ends by letting held answers go
    (`releaseRuntime()`) leaves that timer running, and the check after it
    cleared the note and then opened its page: two DevTools calls, raced by
    a timer. Lost, the next page found the engine held, drew no baked world
    and asked for none, and `check_a_world_stands_still_until_its_engine_
    plays_it` failed on `order.index(...)`: "x not in list". It did so on
    2026-12-15, twice in one job, in a pull request that had touched none of
    this, and passed when the job was run again. (With the answer made 40 ms
    late and half a second put between the clear and the leaving, it fails
    with that error; with the page left first, the same lateness passes.)

    A page that is gone writes nothing. `NOTHING` is this server's, so the
    keys are the same ones, and it runs no shim."""
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/{NOTHING}"})
    deadline = time.time() + 15
    while time.time() < deadline:
        try:
            if dev.evaluate(f"location.pathname === '/{NOTHING}' && document.readyState === 'complete'"):
                break
        except Exception:
            pass
        time.sleep(0.05)
    else:
        raise AssertionError("the page before was never left")
    dev.evaluate(f"{json.dumps(list(KEPT_BY_A_VISIT))}.forEach((key) => localStorage.removeItem(key)), true")


def check_a_page_that_is_left_writes_nothing(dev, port: int) -> None:
    """What `forget_the_visits_before` is for, held to it: whatever the
    page that is up writes, as late as a page can write, is not there for
    the visit after it."""
    seen = "localStorage.getItem('civvis-engine-seen')"
    left = "written as the page went"

    def open_a_page_that_writes_as_it_goes(visit: str) -> None:
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/?site=1&cold=1&visit={visit}"})
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if dev.evaluate(f"location.href.includes('visit={visit}') && !!window.__civvisBeta"):
                    break
            except Exception:
                pass
            time.sleep(0.05)
        else:
            raise AssertionError(f"the {visit} visit never started")
        # The last moment a page has: later than any timer of its own.
        dev.evaluate(
            f"addEventListener('pagehide', () => localStorage.setItem('civvis-engine-seen', {json.dumps(left)})), true")

    # A page does write as it goes, and what it wrote is there afterwards:
    # clearing before the page is left clears nothing of this.
    forget_the_visits_before(dev, port)
    open_a_page_that_writes_as_it_goes("goes")
    dev.evaluate(f"localStorage.removeItem('civvis-engine-seen'), true")
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/{NOTHING}?after=goes"})
    deadline = time.time() + 15
    while time.time() < deadline and dev.evaluate("location.search") != "?after=goes":
        time.sleep(0.05)
    assert dev.evaluate(seen) == left, dev.evaluate(seen)

    # Left first and cleared after, it is gone.
    forget_the_visits_before(dev, port)
    assert dev.evaluate(seen) is None, dev.evaluate(seen)
    open_a_page_that_writes_as_it_goes("forgotten")
    forget_the_visits_before(dev, port)
    assert dev.evaluate(seen) is None, f"the page before left {dev.evaluate(seen)!r} for the visit after it"


# The least globe there is, a cell a corner of the icosahedron, as a baked
# file says it: which corners its cells share (`gridSeams`, bake_openings.mjs).
LEAST_GLOBE = {"frequency": 1, "scale": 10000, "seams": [
    [0, 0, 0, 0, 0], [0, 0, 6, 8, 0], [0, 0, 0, 0, 0], [0, 19, 16, 6, 8], [21, 17, 19, 0, 0], [10, 7, 4, 17, 13],
    [9, 11, 32, 0, 0], [10, 7, 4, 33, 13], [9, 11, 40, 0, 0], [10, 7, 4, 44, 13], [9, 11, 53, 44, 46],
    [10, 7, 4, 47, 13]]}


def stage_a_baked_opening(stage: pathlib.Path) -> None:
    """A copy of the harness whose shim carries a bank of one baked opening,
    as `bake_openings.mjs` leaves a published lane."""
    shim = (stage / "shim.js").read_text(encoding="utf-8")
    placeholder = "const OPENING_BANK = null;"
    assert shim.count(placeholder) == 1, "shim.js lost the bank placeholder bake_openings.mjs fills"
    bank = {"settings": {"ms": 0, "between_game_countdown_ms": 5000}, "engine_pace": 0,
            "seeds": {str(BAKED_SEED): "0123456789abcdef"}}
    (stage / "shim-baked.js").write_text(
        shim.replace(placeholder, f"const OPENING_BANK = {json.dumps(bank)};"), encoding="utf-8")
    openings = stage / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    opening = {"state": {"seed": BAKED_SEED, "turn": 1, "frame_sequence": 0, "spectate": True,
                         "baked": "opening", "map": {"tiles": [{}, {}], "planet": LEAST_GLOBE}},
               "state_bytes": 123, "rules": {"baked": "rules"}}
    (openings / f"{BAKED_SEED}.json.gz").write_bytes(gzip.compress(json.dumps(opening).encode()))
    (stage / "baked.html").write_text(
        HARNESS.replace('<script src="shim.js">', '<script src="shim-baked.js">'), encoding="utf-8")


def engine_note(dev) -> dict | None:
    """The note over a world drawn ahead of its engine, or `None` when there
    is none: how far its middle is from the window's, its words and their
    size, how much of its bar is filled, and everything it says."""
    return dev.evaluate("""(() => {
      const note = document.getElementById('civvis-engine-note');
      if (!note) return null;
      const box = note.getBoundingClientRect();
      const words = note.querySelector('.civvis-engine-words');
      return {
        off: [box.left + box.width / 2 - innerWidth / 2, box.top + box.height / 2 - innerHeight / 2],
        words: words.textContent,
        size: parseFloat(getComputedStyle(words).fontSize),
        filled: note.querySelector('.civvis-engine-bar').firstChild.style.width,
        text: note.textContent,
      };
    })()""")


def check_a_first_visit_draws_a_baked_opening(dev, port: int) -> None:
    """While the engine is still on its way, a first visit's opening reads are
    answered from the baked bank on the bank's seed. The engine need only
    remember the tiles of that world. Once the browser holds the engine,
    the next visit gets its opening from the engine itself."""
    forget_the_visits_before(dev, port)
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/baked.html?site=1&cold=1&visit=baked"})
    deadline = time.time() + 15
    while time.time() < deadline:
        try:
            if dev.evaluate("location.href.includes('visit=baked') && !!window.__civvisBeta"):
                break
        except Exception:
            pass
        time.sleep(0.1)
    opening = dev.evaluate("fetch('/state?painted=&viewer=x&think=0&paths=1&planet=1').then(r => r.json())")
    assert opening.get("baked") == "opening", opening
    # Its globe is whole again: twelve cells of five corners, twenty corners,
    # and nothing of how the file says them.
    globe = opening["map"]["planet"]
    assert sorted(globe) == ["cells", "corners", "frequency", "scale"], globe
    assert globe["cells"][0] == [-1, 2, 0, 1, 2, 3, 4] and globe["cells"][-1] == [4, 1, 19, 18, 13, 10, 9], globe
    assert len(globe["cells"]) == 12 and len(globe["corners"]) == 60, globe
    assert globe["corners"][:6] == [9822, 0, -1876, 6071, 0, -7947], globe
    assert dev.evaluate("fetch('/rules').then(r => r.json())") == {"baked": "rules"}
    # The page is told that the world's file was on its way, and when it is
    # in: what it would ask for at the file's own priority waits for this
    # (`FIRST_FRAME_SHEETS` in web/assets/app.js).
    assert dev.evaluate("window.CIVVIS_WORLD_FILE.then((told) => told === undefined ? 'in' : 'told')") == "in"
    calls = dev.evaluate("window.workerCalls")
    assert calls == ["/runtime", "/pace", f"/state?painted=&viewer=x&think=0&planet=1&baked={BAKED_SEED}:1:0:0"], calls
    seeds = set(dev.evaluate("window.workerSeeds"))
    assert seeds == {BAKED_SEED}, seeds
    assert dev.evaluate("window.__civvisBeta.opening && window.__civvisBeta.opening.baked") is True
    assert not dev.evaluate("window.__civvisBeta.ready")
    # The world on screen is a picture until the engine answers, and the page
    # is told so: its stopwatch holds at zero (web/assets/app_clock.js).
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is True
    # And it holds still until then: the page is told the engine is loading
    # (web/assets/app.js, `engineLoading`).
    assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is True
    # What the world is waiting for is said at the centre of the screen, in
    # large type, over a bar of how much of the engine has arrived (operator
    # 2026-12-06: "lets have 'loading the game engine' more visible. center
    # of screen when that needs to happen").
    deadline = time.time() + 5
    while time.time() < deadline and not engine_note(dev):
        time.sleep(0.1)
    note = engine_note(dev)
    assert note and note["words"] == "Loading the game engine" and note["filled"] == "0%", note
    assert max(abs(off) for off in note["off"]) <= 1 and note["size"] >= 20 and note["text"] == note["words"], note
    # This build's manifest does not say how large its engine is, so the note
    # counts what has arrived and its bar stays empty (the still world's check
    # holds the other case, a share of a known size).
    dev.evaluate("window.engineLoads(3670016), true")
    note = engine_note(dev)
    assert note["words"] == "Loading the game engine · 3.5 MB" and note["filled"] == "0%", note
    dev.evaluate(
        "window.engineReadySeen = [], addEventListener('civvis-engine-ready', "
        "() => engineReadySeen.push(window.CIVVIS_ENGINE_AWAITED)), true")
    dev.evaluate("window.releaseRuntime(), true")
    deadline = time.time() + 10
    while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
        time.sleep(0.1)
    # Told once that it has answered, with the flag already down.
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is False
    assert dev.evaluate("window.engineReadySeen") == [False], dev.evaluate("window.engineReadySeen")
    # The engine has loaded: the note is gone with it, and the world may turn.
    assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is False
    assert engine_note(dev) is None, engine_note(dev)
    # Count the full map the page actually drew from the opening file.
    # The engine answered with just four bytes (null).
    report = dev.evaluate("window.__civvisBeta")
    assert "checked" not in report["opening"], report["opening"]
    assert (report["fullMapFrames"], report["fullMapTiles"], report["fullMapBytes"]) == (1, 2, 123), report
    assert dev.evaluate("window.workerCalls") == calls, dev.evaluate("window.workerCalls")
    seen = dev.evaluate("localStorage.getItem('civvis-engine-seen')") or ""
    assert seen.endswith("civvis.wasm"), seen
    # The next visit has the engine: a world of its own, from the engine.
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/baked.html?site=1&cold=1&visit=again"})
    deadline = time.time() + 15
    while time.time() < deadline:
        try:
            if dev.evaluate("location.href.includes('visit=again') && !!window.__civvisBeta"):
                break
        except Exception:
            pass
        time.sleep(0.1)
    dev.evaluate("fetch('/rules'), true")
    time.sleep(0.3)
    assert not dev.evaluate("!!window.__civvisBeta.opening")
    assert BAKED_SEED not in dev.evaluate("window.workerSeeds")
    # No picture is drawn ahead of this engine, so nothing is awaited, and
    # no world is held still.
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED === undefined")
    assert dev.evaluate("window.CIVVIS_ENGINE_LOADING === undefined")
    # And no file is on its way that the page should hold anything for.
    assert dev.evaluate("window.CIVVIS_WORLD_FILE === undefined")
    dev.evaluate("window.releaseRuntime(), true")


def check_a_visit_back_draws_the_world_made_ahead(dev, port: int) -> None:
    """A visit has the opening of a new world made by a second engine and keeps
    it; the next one draws that at once and asks its engine to make the same.
    It is drawn once, by the engine and on the settings it was made with, and
    a visit that finds none opens as it did."""
    note = "JSON.parse(localStorage.getItem('civvis-next-world'))"
    opening = "fetch('/state?painted=&viewer=x&think=0&planet=1').then(r => r.json())"

    def visit(name: str, more: str = "", page: str = "baked") -> None:
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/{page}.html?site=1&visit={name}{more}"})
        until(f"location.href.includes('visit={name}') && !!window.__civvisBeta", name)

    def until(what: str, name: str) -> None:
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if dev.evaluate(what):
                    return
            except Exception:
                pass
            time.sleep(0.05)
        raise AssertionError(f"{name}: never {what}")

    def made(name: str, more: str = "") -> int:
        """A visit that leaves a world for the next, and that world's seed."""
        visit(name, "&soon=1" + more)
        dev.evaluate("fetch('/rules'), true")
        until("!!window.__civvisBeta.nextWorld", name)
        report = dev.evaluate("window.__civvisBeta.nextWorld")
        assert report.get("seed") == dev.evaluate(note)["seed"] and report["kept"] is dev.evaluate(note)["kept"] is ("&safari" in more and "&full" not in more), (name, report)
        return report["seed"]

    def memory(seed: int) -> str:
        return f"http://127.0.0.1:{port}/next-world/{seed}.memory"

    # A first visit: the engine is whole at the third time of asking.
    forget_the_visits_before(dev, port)
    seed = made("ahead", "&behind=2")
    assert dev.evaluate("window.codeAsked") == [True] * 3, dev.evaluate("window.codeAsked")
    makers = dev.evaluate("window.workers.filter((one) => one.made).map((one) => ({...one.made, gone: one.gone === true}))")
    settings = {"ms": 0, "between_game_countdown_ms": 5000}
    assert len(makers) == 1 and makers[0]["module"] == "the engine's code" and makers[0]["gone"], makers
    assert [(method, path, json.loads(body or "null"), of) for method, path, body, of in makers[0]["asked"]] == [
        ("POST", "/pace", {**settings, "state": False}, seed),
        ("GET", "/state?painted=&viewer=ahead&think=0&planet=1", None, seed), ("GET", "/rules", None, seed)], makers
    assert seed != BAKED_SEED and set(dev.evaluate("window.workerSeeds")) == {BAKED_SEED}, dev.evaluate("window.workerSeeds")

    # The next visit's engine is still starting, and its world is there.
    visit("drawn", "&cold=1")
    assert dev.evaluate(note) is None, "a world is drawn once"
    drawn = dev.evaluate(opening)
    assert drawn["ahead"] is True and drawn["seed"] == seed, drawn
    assert dev.evaluate("fetch('/rules').then(r => r.json())") == {"rules_of": seed}
    assert dev.evaluate("window.CIVVIS_WORLD_FILE.then(() => 'in')") == "in"
    assert dev.evaluate("window.engineKeptTold") == [], "this browser has the engine's compiled code"
    calls = dev.evaluate("window.workerCalls")
    assert calls == ["/runtime", "/pace", f"/state?painted=&viewer=x&think=0&planet=1&baked={seed}:1:0:0"], calls
    assert set(dev.evaluate("window.workerSeeds")) == {seed}, dev.evaluate("window.workerSeeds")
    assert dev.evaluate("[window.CIVVIS_ENGINE_AWAITED, window.CIVVIS_ENGINE_LOADING]") == [True, True]
    dev.evaluate("window.releaseRuntime(), true")
    until("window.__civvisBeta.ready", "drawn")
    # The answer of the engine is how long that world is, not its file.
    report = dev.evaluate("window.__civvisBeta")
    assert report["fullMapTiles"] == 3 and report["fullMapBytes"] == len(json.dumps(
        {key: drawn[key] for key in ("seed", "turn", "frame_sequence", "spectate", "ahead", "map")}, separators=(",", ":"))), report

    def from_the_engine(name: str, more: str = "") -> None:
        """A visit that draws nothing ahead of its engine."""
        visit(name, "&cold=1" + more)
        dev.evaluate("fetch('/rules'), true")
        time.sleep(0.2)
        assert dev.evaluate("window.engineKeptTold") == [], name
        assert dev.evaluate("[window.CIVVIS_WORLD_FILE, window.CIVVIS_ENGINE_AWAITED, window.__civvisBeta.opening].every((one) => one == null)"), name

    # Nor is there one for the visit after, which was not given the time.
    from_the_engine("after")

    # Made for another engine, or at another pace, it is not this visit's.
    seed = made("again")
    for name, edit in (("otherengine", "{...note, engine: note.engine + '?v=1'}"), ("othersettings", "{...note, settings: '{}'}"),
                       ("noseed", "{...note, seed: 'x'}"), ("nothing", "7")):
        kept = json.dumps(dev.evaluate(note))
        dev.evaluate(f"(() => {{ const note = {kept}; localStorage.setItem('civvis-next-world', JSON.stringify({edit})); return true; }})()")
        from_the_engine(name)
        dev.evaluate(f"localStorage.setItem('civvis-next-world', {json.dumps(kept)}), true")
    # Nor when the visitor has chosen another pace since.
    dev.evaluate("localStorage.setItem('civvis-watch-pace', '1000'), true")
    from_the_engine("otherpace")
    dev.evaluate("localStorage.removeItem('civvis-watch-pace'), true")
    assert dev.evaluate(note)["seed"] == seed
    # A link that names its world leaves it for a visit that names none.
    from_the_engine("named", "&game=31")
    assert dev.evaluate(note)["seed"] == seed
    # The file is of another world, or gone: the engine answers in its place.
    for name, change in (("anotherworld", "async (kept) => { const file = (await kept.keys()).find((one) => one.url.includes('.json')), text = await (await kept.match(file)).text(); "
                          "await kept.put(file, new Response(text.replace('\"seed\":', '\"seed\":1'))); }"),
                         ("gone", "async (kept) => { for (const file of await kept.keys()) await kept.delete(file); }")):
        dev.evaluate(f"caches.open('civvis-next-world').then({change}).then(() => true)")
        kept = json.dumps(dev.evaluate(note))
        visit(name, "&cold=1")
        dev.evaluate(f"window.drawn = {opening}, true")
        time.sleep(0.3)
        dev.evaluate("window.releaseRuntime(), true")
        assert dev.evaluate("window.drawn")["seed"] == 7 and dev.evaluate("window.__civvisBeta.opening == null"), name
        dev.evaluate(f"localStorage.setItem('civvis-next-world', {json.dumps(kept)}), true")

    # The engine may answer first: the file is waited for, though not for ever.
    # A world that has been changed, or played on, is the engine's to say.
    seed = made("onceagain")
    kept = json.dumps(dev.evaluate(note))
    for name, more, before, drawn in (("slowtoread", "&reads=400", "", seed), ("neverread", "&reads=2500", "", 7),
                                      ("changed", "", "await fetch('/new', {method: 'POST', body: '{}'});", 7),
                                      ("playedon", "", f"await fetch('/state?have={seed}:1:0:0');", 7),
                                      ("onlyread", "", "await fetch('/live-pause'); await fetch('/spectator-status', {method: 'POST', body: '{\"paused\":false}'});", seed)):
        dev.evaluate(f"localStorage.setItem('civvis-next-world', {json.dumps(kept)}), true")
        visit(name, more)
        dev.evaluate("fetch('/machine-metrics'), true")
        until("window.__civvisBeta.ready", name)
        time.sleep(0.05 if more else 0.3)
        assert dev.evaluate(f"(async () => {{ {before} return {opening}; }})()")["seed"] == drawn, name

    # One world is kept, and none is made while there is one, nor on a page
    # that opens on a world of its own.
    files = "caches.open('civvis-next-world').then((kept) => kept.keys()).then((all) => all.map((one) => one.url).sort())"
    dev.evaluate("localStorage.removeItem('civvis-next-world'), true")
    made("one")
    dev.evaluate("localStorage.removeItem('civvis-next-world'), true")
    seed = made("two", "&game=5")
    assert dev.evaluate(files) == [memory(seed).replace(".memory", ".json")], dev.evaluate(files)

    # Safari keeps no compiled code. There the memory of the engine that made the
    # world is kept too, with the world on it and before it writes that down. The
    # next visit's page reads it for its engine, which goes on from there.
    dev.evaluate("localStorage.removeItem('civvis-next-world'), true")
    seed = made("safarikeeps", "&safari=1")
    asked = dev.evaluate("window.workers.find((one) => one.made).made.asked")
    assert [one[:2] for one in asked] == [["POST", "/pace"], ["keep", memory(seed)], ["GET", "/state?painted=&viewer=ahead&think=0&planet=1"], ["GET", "/rules"]], asked
    assert dev.evaluate(files) == [memory(seed).replace(".memory", ".json"), memory(seed)], dev.evaluate(files)
    handed = "window.engineFilesHanded.find(([file]) => file.includes('.memory'))"
    visit("safariwakes", "&cold=1&safari=1")
    until(f"!!{handed}", "safariwakes")
    assert dev.evaluate(f"[window.engineFilesTold.at(-1), {handed}, window.engineKeptTold]") == [
        [memory(seed)], [memory(seed), "its memory at 2"], [[memory(seed), "civvis-next-world"]]], dev.evaluate("window.engineFilesHanded")
    assert dev.evaluate(opening)["seed"] == seed
    # Where there is no room for it the world is kept alone, and nobody waits for it.
    seed = made("noroom", "&safari=1&full=1")
    assert dev.evaluate(files) == [memory(seed).replace(".memory", ".json")], dev.evaluate(files)
    visit("withoutit", "&cold=1&safari=1")
    assert dev.evaluate(opening)["seed"] == seed
    assert dev.evaluate(f"[window.engineKeptTold, {handed} === undefined]") == [[], True]
    made("three", "&game=5")
    for name, more, page in (("four", "&game=5", "baked"), ("ofitsown", "&mode=play", "mode")):
        if page == "mode":
            dev.evaluate("localStorage.removeItem('civvis-next-world'), true")
        visit(name, "&soon=1" + more, page)
        dev.evaluate("fetch('/rules'), true")
        until("window.__civvisBeta.ready", name)
        time.sleep(0.3)
        assert dev.evaluate("[window.codeAsked.length, window.workers.length]") == [0, 1], name
    forget_the_visits_before(dev, port)
    dev.evaluate("caches.delete('civvis-next-world').then(() => true)")
    print("a visit back draws the world the visit before had made for it, once; its engine makes the same one.")


#: The world a simulator page of its own opens on, baked: the AI Debugger's,
#: and the one request that page posts when its link names nothing else.
MODE_SEED = 454545
MODE_REQUEST = '{"spectate":false,"map_topology":"flat","force":true}'


def unread(request: str) -> str:
    """The request as the shim posts it: the answer's state is left unmade."""
    return request[:-1] + ',"state":false}'


def stage_a_modes_baked_world(stage: pathlib.Path) -> None:
    """A copy of the harness whose shim's bank holds the AI Debugger's world,
    as `bake_openings.mjs` leaves it: named by the request that makes it."""
    shim = (stage / "shim.js").read_text(encoding="utf-8")
    bank = {"settings": {"ms": 0, "between_game_countdown_ms": 5000}, "engine_pace": 0, "seeds": {},
            "modes": {"play": {"preset": MODE_REQUEST, "at": "0a1b2c3d4e5f-",
                               "seeds": {str(MODE_SEED): "0123456789abcdef"}}}}
    (stage / "shim-mode.js").write_text(
        shim.replace("const OPENING_BANK = null;", f"const OPENING_BANK = {json.dumps(bank)};"), encoding="utf-8")
    openings = stage / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    opening = {"state": {"seed": MODE_SEED, "turn": 1, "spectate": False, "baked": "mode"},
               "rules": {"baked": "rules"}}
    (openings / f"0a1b2c3d4e5f-{MODE_SEED}.json.gz").write_bytes(gzip.compress(json.dumps(opening).encode()))
    (stage / "mode.html").write_text(
        HARNESS.replace('<script src="shim.js">', '<script src="shim-mode.js">'), encoding="utf-8")


def check_a_mode_page_draws_its_baked_world(dev, port: int) -> None:
    """A simulator page with a world of its own draws that world from the
    bank while the engine is on its way. The engine hears the request that
    makes the world first and the page's reads after it, without the page
    waiting for the one to be answered; a link that names its own settings
    has a world no build baked, and waits for the engine as before."""
    def visit(query: str, marker: str) -> None:
        forget_the_visits_before(dev, port)
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/mode.html?site=1&cold=1&{query}&visit={marker}"})
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if dev.evaluate(f"location.href.includes('visit={marker}') && !!window.__civvisBeta"):
                    return
            except Exception:
                pass
            time.sleep(0.1)
        raise AssertionError(f"the {marker} visit never started")

    read = ("Promise.race([fetch('/state?painted=&viewer=x&think=0&planet=1').then(r => r.json()), "
            "new Promise((resolve) => setTimeout(() => resolve(null), 400))])")

    visit("mode=play&opening=check", "mode")
    opening = dev.evaluate(read)
    assert opening and opening.get("baked") == "mode", opening
    assert dev.evaluate("fetch('/rules').then(r => r.json())") == {"baked": "rules"}
    # Nothing has answered yet, and the engine has been asked for all it is
    # needed for, the world first.
    assert not dev.evaluate("window.__civvisBeta.ready")
    bodies = dev.evaluate("window.workerBodies")
    assert bodies[0] == ["/new", unread(MODE_REQUEST)], bodies[:3]
    asked = [path for path, _ in bodies]
    assert asked[1] == "/pace" and "/state?painted=&viewer=x&think=0&planet=1" in asked, asked
    assert "/rules" not in asked, asked
    assert set(dev.evaluate("window.workerSeeds")) == {MODE_SEED}
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is True
    dev.evaluate("window.releaseRuntime(), true")
    deadline = time.time() + 10
    while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
        time.sleep(0.1)
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is False
    # The engine's own answer is held against the world that was drawn. This
    # stand-in made another world (seed 7), and the page's report says so.
    report = dev.evaluate("window.__civvisBeta.opening")
    assert report["baked"] is True and report["checked"] is True and report["differed"] is True, report

    # `players=3` is a world of the link's own: the bank has none for it, and
    # nothing is read or sent on until the engine has made it.
    visit("mode=play&players=3", "named")
    assert dev.evaluate(read) is None
    assert dev.evaluate("window.workerCalls") == ["/new"], dev.evaluate("window.workerCalls")
    assert not dev.evaluate("!!window.__civvisBeta.opening")
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED === undefined")
    dev.evaluate("window.releaseRuntime(), true")

    # A page the bank has no world for waits too.
    visit("mode=tomorrow", "unbaked")
    assert dev.evaluate(read) is None
    assert dev.evaluate("window.workerCalls") == ["/new"], dev.evaluate("window.workerCalls")
    dev.evaluate("window.releaseRuntime(), true")


#: A watched world drawn ahead of its engine (`still.html`): the bank's seed,
#: and what the harness engine plays.
STILL_SEED = 434343
#: The one request CIVVIS: Three Fronts posts when its link names nothing
#: else, and the name its world's file goes by in a bank.
EYES_REQUEST = (
    '{"spectate":true,"num_players":4,"map_script":"pangaea","map_topology":"planet","rival_strategy":"siege",'
    '"victory_conditions":{"science":false,"culture":false,"religious":false,"diplomatic":false,'
    '"domination":true,"score":true},"force":true}')
EYES_AT = "0e1f2a3b4c5d-"


def engine_frame(turn: int) -> dict:
    """The harness engine's answer for the frame that follows turn `turn` of
    the baked world, asked for as the read-ahead asks (`readAhead`, shim.js)."""
    have = f"{STILL_SEED}:{turn}:0:{turn - 1}"
    return {
        "seed": STILL_SEED, "turn": turn + 1, "frame_sequence": turn, "spectate": True,
        "paused": False, "pace": 0, "winner": None, "finished": False,
        "frame_budget_ms": 0, "stepped": True, "asked": f"/state?have={have}",
    }


#: The seeds of a bank so large that one of them is not drawn twice by chance.
DRAWN = range(5000, 7000)


def stage_a_watched_world_ahead_of_its_engine(stage: pathlib.Path) -> None:
    """Copies of the harness as a lane leaves a first visit: a bank of one
    baked world that is a watched one at the site's pace, and an engine that
    plays that same world (`still.html`). `eyes.html` is the same for a page
    that watches its world as its first civilization sees it: its bank holds
    that page's world, baked through that civilization's eyes.

    `still-recorded.html` is a bank as a build made before 2026-12-09 left
    one, with a file of the world's first turns beside it and the bank
    naming it. This shim reads no such file: it is there to show that."""
    shim = (stage / "shim.js").read_text(encoding="utf-8")
    placeholder = "const OPENING_BANK = null;"
    assert shim.count(placeholder) == 1, "shim.js lost the bank placeholder bake_openings.mjs fills"
    openings = stage / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    state = {"seed": STILL_SEED, "turn": 1, "frame_sequence": 0, "spectate": True, "paused": False,
             "pace": 0, "winner": None, "finished": False, "frame_budget_ms": 0,
             "ai_reasoning": {"cursor": 0, "thoughts": []}}
    harness = HARNESS.replace("seed: 11,", f"seed: {STILL_SEED},").replace("have=11:", f"have={STILL_SEED}:")
    assert harness.count(str(STILL_SEED)) == 2, "the harness no longer names its world's seed where this reads it"

    def lane(name: str, bank: dict) -> None:
        (stage / f"shim-{name}.js").write_text(
            shim.replace(placeholder, f"const OPENING_BANK = {json.dumps(bank)};"), encoding="utf-8")
        (stage / f"{name}.html").write_text(
            harness.replace('<script src="shim.js">', f'<script src="shim-{name}.js">'), encoding="utf-8")

    def world(name: str, more: dict | None = None) -> None:
        opening = {"state": {**state, **(more or {})}, "rules": {"baked": "rules"}}
        (openings / name).write_bytes(gzip.compress(json.dumps(opening).encode()))

    settings = {"settings": {"ms": 0, "between_game_countdown_ms": 5000}, "engine_pace": 0}
    world(f"{STILL_SEED}.json.gz")
    lane("still", {**settings, "seeds": {str(STILL_SEED): "0123456789abcdef"}})
    lane("drawn", {**settings, "seeds": {str(seed): f"{seed:016x}" for seed in DRAWN}})
    # The bank's seed is the address of its files. The world in them, and the
    # harness engine's, is the same in both stagings.
    old = STILL_SEED + 1
    world(f"{old}.json.gz")
    frames = [{"have": f"{STILL_SEED}:{turn}:0:{turn - 1}", "think": str(5 * (turn - 1)), "frame": engine_frame(turn)}
              for turn in range(1, 5)]
    (openings / f"{old}.turns.json.gz").write_bytes(gzip.compress(json.dumps({"frames": frames}).encode()))
    lane("still-recorded", {**settings, "seeds": {str(old): "0123456789abcdef"},
                            "turns": {str(old): "fedcba9876543210"}})
    world(f"{EYES_AT}{STILL_SEED}.json.gz", {"view_player": 0})
    lane("eyes", {**settings, "seeds": {}, "modes": {"fronts": {
        "preset": EYES_REQUEST, "at": EYES_AT, "view": 0, "seeds": {str(STILL_SEED): "0123456789abcdef"}}}})


def check_a_world_stands_still_until_its_engine_plays_it(dev, port: int, build: pathlib.Path) -> None:
    """A first visit draws its world from the bank and nothing more: no turn
    reaches the page that the engine did not play (operator 2026-12-09: "we
    don't want a recording. we want the simulation to start immediately and
    be blazingly fast, but nothing from a precomputed recording"). The
    engine is asked for as the shim runs, behind nothing; the watching
    loop's request for the next frame waits for it; and the first frame the
    page is handed after its world is the engine's own."""

    def open_page(name: str, visit: str, more: str = "", world: bool = True, fetched: str = "") -> None:
        """A first visit to the staging `name`, its engine not yet in, and
        (`world`) the page handed its world from the bank. `more` is more of
        the address: what the harness is to do with a file (`hold`, `lose`).
        `fetched` is the world another page of the site has fetched for it."""
        forget_the_visits_before(dev, port)
        if fetched:
            dev.evaluate(f"localStorage.setItem('civvis-world-ahead', {json.dumps(fetched)}), true")
        dev.call("Page.navigate", {
            "url": f"http://127.0.0.1:{port}/{name}.html?site=1&cold=1&opening=check&visit={visit}{more}"})
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if dev.evaluate(f"location.href.includes('visit={visit}') && !!window.__civvisBeta"):
                    break
            except Exception:
                pass
            time.sleep(0.1)
        dev.evaluate(
            "window.engineReadySeen = [], addEventListener('civvis-engine-ready', "
            "() => engineReadySeen.push(window.CIVVIS_ENGINE_AWAITED)), true")
        if not world:
            return
        opening = dev.evaluate("fetch('/state?painted=&viewer=watch&think=0&planet=1').then(r => r.json())")
        assert opening.get("turn") == 1 and opening.get("seed") == STILL_SEED, opening

    def ask_frame(turn: int) -> None:
        """The watching loop's request for the frame after `turn`, as the
        viewer writes it. Made once: a page asks for a frame and waits."""
        dev.evaluate(
            f"window.frameAsked = fetch('/state?painted={turn}&world={STILL_SEED}&finished=0&frame={turn - 1}"
            f"&viewer=watch&have={STILL_SEED}:{turn}:0:{turn - 1}').then(r => r.json()), true")

    def frame_within(wait_ms: int = 3000):
        """The answer to the request last made, or `None` if nothing has
        answered it in that time."""
        return dev.evaluate(
            "Promise.race([window.frameAsked, "
            f"new Promise((resolve) => setTimeout(() => resolve(null), {wait_ms}))])")

    def engines(frame, turn: int) -> bool:
        """Whether `frame` is what the harness engine plays after `turn`."""
        want = engine_frame(turn)
        return bool(frame) and all(frame.get(key) == want[key] for key in ("seed", "turn", "frame_sequence", "stepped", "asked"))

    calls = lambda: dev.evaluate("window.workerCalls")
    files = lambda: [what for what in dev.evaluate("window.askedInOrder") if what.startswith("file ")]

    # --- the engine is asked for as the shim runs. Its thread's first
    # message is what begins its download, and it is posted before the
    # world's file has arrived: here that file is held back, as a slow line
    # holds it, and the engine has been asked all the same.
    open_page("still", "at-once", more=f"&hold={STILL_SEED}.json.gz", world=False)
    assert calls()[:1] == ["/runtime"], f"the engine waits on the world's file: {calls()}"
    order = dev.evaluate("window.askedInOrder")
    assert order.index(f"file {STILL_SEED}.json.gz high") < order.index("engine /runtime"), order
    # The rules are the file's to bring, and the engine is asked for them
    # once it has answered and the file still is not in half a second later.
    dev.evaluate("window.rulesRead = fetch('/rules').then(r => r.json()), true")
    time.sleep(0.1)
    assert "/rules" not in calls(), calls()
    dev.evaluate("window.releaseRuntime(), true")
    assert dev.evaluate("window.rulesRead") == {}, "the rules waited for a file the engine had overtaken"
    assert calls().count("/rules") == 1, calls()
    dev.evaluate("window.releaseFiles(), true")

    # --- a visitor from another page of the site opens on the world that page
    # has fetched, by the address it was fetched under, and the visit after on
    # another. So does one whose world is of another build's bank.
    drew = lambda: [what.split()[1] for what in files() if ".json.gz" in what]
    address = f"http://127.0.0.1:{port}/assets/openings/{{}}.json.gz?v={{:016x}}".format
    for visit, fetched, opens in (("fetched", address(5003, 5003), True), ("not-fetched", "", False),
                                  ("of-another-build", address(5003, 5004), False)):
        open_page("drawn", visit, world=False, fetched=fetched)
        assert len(drew()) == 1 and (drew() == ["5003.json.gz"]) == opens, (visit, drew())
        assert dev.evaluate("localStorage.getItem('civvis-world-ahead')") is None, visit

    # --- a file that is only a little behind the engine is waited for: the
    # engine would be longer at writing the whole world out.
    open_page("still", "behind", more=f"&hold={STILL_SEED}.json.gz", world=False)
    dev.evaluate("window.rulesRead = fetch('/rules').then(r => r.json()), window.releaseRuntime(), setTimeout(window.releaseFiles, 100), true")
    assert dev.evaluate("window.rulesRead") == {"baked": "rules"} and "/rules" not in calls(), calls()

    # --- and a world whose own file failed leaves the engine the world to
    # make, which it was asked for before anybody knew, and the rules.
    open_page("still", "worldless", more=f"&lose={STILL_SEED}.json.gz", world=False)
    assert calls()[:1] == ["/runtime"], calls()
    dev.evaluate("fetch('/rules'), true")
    time.sleep(0.1)
    assert "/rules" in calls(), calls()
    dev.evaluate("window.releaseRuntime(), true")

    # --- the world stands still. The page knows how large the engine is
    # (the build's manifest says), so the note says how much has arrived.
    manifest = build.read_text(encoding="utf-8")
    build.write_text(BUILD_MANIFEST, encoding="utf-8")
    try:
        open_page("still", "still")
        assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is True
        assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is True
        # The watching loop's first request: the engine's to answer, and the
        # engine is not in. Nothing else answers it.
        ask_frame(1)
        assert frame_within(1200) is None, "a frame reached the page that no engine had played"
        assert not dev.evaluate("window.__civvisBeta.ready")
        assert dev.evaluate("window.__civvisBeta.turns") == 1, dev.evaluate("window.__civvisBeta.turns")
        assert dev.evaluate("window.__civvisBeta.lastTurn") == 1
        # Its stopwatch has not begun and the world has not been let turn.
        assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is True
        assert dev.evaluate("window.engineReadySeen") == []
        assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is True
        # The engine heard the request, once, behind the opening reads.
        asked = [call for call in calls() if "have=" in call]
        assert asked == [engine_frame(1)["asked"]], asked
        # One file of the bank was asked for: the world's.
        assert [what for what in files() if "/openings/" in what or ".json.gz" in what] == [
            f"file {STILL_SEED}.json.gz high"], files()
        # The note at the centre of the screen says what the world waits for
        # and how much of it has arrived, and nothing else.
        dev.evaluate("fetch('build.json').then((r) => r.json())"
                     ".then(() => new Promise((done) => setTimeout(done, 50)))")
        dev.evaluate("window.engineLoads(200000), true")
        deadline = time.time() + 5
        while time.time() < deadline and not engine_note(dev):
            time.sleep(0.1)
        note = engine_note(dev)
        assert note and note["words"] == "Loading the game engine · 2%", note
        assert abs(float(note["filled"].rstrip("%")) - 100 * 200_000 / 7_340_032) < 0.01, note
        assert note["text"] == note["words"], f"the note says more than how its engine is coming: {note}"
        # The engine arrives. The request that waited is answered by it, with
        # the frame it played, and every one after is its own.
        dev.evaluate("window.releaseRuntime(), true")
        deadline = time.time() + 10
        while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
            time.sleep(0.1)
        assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is False
        assert dev.evaluate("window.engineReadySeen") == [False]
        assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is False
        assert engine_note(dev) is None, engine_note(dev)
        first = frame_within()
        assert engines(first, 1), first
        for turn in range(2, 5):
            ask_frame(turn)
            frame = frame_within()
            assert engines(frame, turn), (turn, frame)
        # Asked each frame once: nothing is played twice to catch up.
        asked = [call for call in calls() if "have=" in call]
        assert asked[:4] == [engine_frame(turn)["asked"] for turn in range(1, 5)], asked
        assert len(asked) == len(set(asked)), asked
        # The engine made the world that was drawn, whole.
        opening = dev.evaluate("window.__civvisBeta.opening")
        assert opening["baked"] is True and opening["checked"] is True, opening
        assert dev.evaluate("'played' in window.__civvisBeta") is False
    finally:
        build.write_text(manifest, encoding="utf-8")

    # --- a bank that names a recording, as a build from before 2026-12-09
    # left one, is read for its world and nothing else: the file is not asked
    # for and no turn of it is shown.
    open_page("still-recorded", "old-bank")
    ask_frame(1)
    assert frame_within(1200) is None, "a recorded frame reached the page"
    assert not [what for what in files() if ".turns." in what], files()
    assert dev.evaluate("window.__civvisBeta.turns") == 1
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is True
    dev.evaluate("window.releaseRuntime(), true")
    first = frame_within()
    assert engines(first, 1), first

    # --- CIVVIS: Three Fronts watches its world as its first civilization
    # sees it. The world it draws from the bank is that view, the engine is
    # told whose eyes straight after the request that makes the world and
    # before any read of the page's, and it stands still the same way. A
    # page that plays, or watches from above, is told nothing of eyes
    # (`check_a_mode_page_draws_its_baked_world`: its second request is the
    # opening settings).
    forget_the_visits_before(dev, port)
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/eyes.html?site=1&cold=1&mode=fronts&visit=eyes"})
    deadline = time.time() + 15
    while time.time() < deadline:
        try:
            if dev.evaluate("location.href.includes('visit=eyes') && !!window.__civvisBeta"):
                break
        except Exception:
            pass
        time.sleep(0.1)
    opening = dev.evaluate("fetch('/state?painted=&viewer=watch&think=0&planet=1').then(r => r.json())")
    assert opening.get("seed") == STILL_SEED and opening.get("turn") == 1 and opening.get("view_player") == 0, opening
    bodies = dev.evaluate("window.workerBodies")
    assert bodies[:2] == [["/new", unread(EYES_REQUEST)], ["/view", unread('{"player":0}')]], bodies[:3]
    ask_frame(1)
    assert frame_within(1200) is None, "a frame reached the watched page that no engine had played"
    assert not dev.evaluate("window.__civvisBeta.ready")
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is True
    dev.evaluate("window.releaseRuntime(), true")
    deadline = time.time() + 10
    while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
        time.sleep(0.1)
    first = frame_within()
    assert engines(first, 1), first
    assert [path for path, _ in dev.evaluate("window.workerBodies")].count("/view") == 1
    print("a world drawn ahead of its engine stands still until the engine plays it; the engine is asked for at once.")


#: An engine of an earlier build, by the version in its address.
OLDER_ENGINE = "5e" * 32
OLDER_DELTA = f"assets/engine-deltas/{OLDER_ENGINE[:16]}.bin.gz?v=0123456789abcdef"


def stage_engine_differences(stage: pathlib.Path) -> None:
    """The baked harness again, its shim carrying a difference from one older
    engine, as `engine_delta.mjs` leaves a published lane."""
    shim = (stage / "shim-baked.js").read_text(encoding="utf-8")
    placeholder = "const ENGINE_DELTAS = null;"
    assert shim.count(placeholder) == 1, "shim.js lost the placeholder engine_delta.mjs fills"
    (stage / "shim-delta.js").write_text(
        shim.replace(placeholder, f"const ENGINE_DELTAS = {json.dumps({OLDER_ENGINE: OLDER_DELTA})};"),
        encoding="utf-8")
    (stage / "delta.html").write_text(
        HARNESS.replace('<script src="shim.js">', '<script src="shim-delta.js">'), encoding="utf-8")


def check_a_browser_holding_an_older_engine_patches_it(dev, port: int) -> None:
    """A browser that holds an engine this build has a difference from says
    so to the engine's thread before anything else, and this build's engine
    is noted as held only once the whole of it is in the cache."""
    site = f"http://127.0.0.1:{port}"

    def visit(name: str, seen: str | None, patched: bool) -> None:
        forget_the_visits_before(dev, port)
        if seen is not None:
            dev.evaluate(f"localStorage.setItem('civvis-engine-seen', {json.dumps(seen)}), true")
        dev.call("Page.navigate", {
            "url": f"{site}/delta.html?site=1&cold=1&visit={name}{'&patched=1' if patched else ''}"})
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if dev.evaluate(f"location.href.includes('visit={name}') && !!window.__civvisBeta"):
                    return
            except Exception:
                pass
            time.sleep(0.1)
        raise AssertionError(f"the {name} visit never loaded")

    # Held under the other lane's address: one browser visits both.
    held = f"{site}/test/civvis.wasm?v={OLDER_ENGINE}"
    visit("delta", held, patched=True)
    assert dev.evaluate("window.engineFromTold") == [{"held": held, "delta": f"{site}/{OLDER_DELTA}"}], \
        dev.evaluate("window.engineFromTold")
    # The world is still drawn from the bank while the engine is made.
    assert dev.evaluate("fetch('/rules').then(r => r.json())") == {"baked": "rules"}
    dev.evaluate("window.releaseRuntime(), true")
    deadline = time.time() + 10
    while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
        time.sleep(0.1)
    assert dev.evaluate("window.__civvisBeta.patched") is True
    # The whole engine is not in the cache yet, and the note does not say so.
    assert dev.evaluate("localStorage.getItem('civvis-engine-seen')") == held
    # It is fetched once the page is idle, and noted when it has arrived.
    deadline = time.time() + 10
    ahead = None
    while time.time() < deadline and not ahead:
        ahead = dev.evaluate(
            "(document.querySelector('link[rel=prefetch][as=fetch]') || {}).href || null")
        time.sleep(0.1)
    assert ahead and ahead.endswith("/civvis.wasm"), ahead
    assert dev.evaluate("window.engineHeldTold") == []
    dev.evaluate("document.querySelector('link[rel=prefetch][as=fetch]').onload(), true")
    assert dev.evaluate("localStorage.getItem('civvis-engine-seen')") == ahead
    # The engine's thread hears it then, to keep the code it compiled beside it.
    assert dev.evaluate("window.engineHeldTold") == [ahead], dev.evaluate("window.engineHeldTold")

    # Nothing is said of an engine this build has no difference from, of one
    # held somewhere else, or when nothing is held at all.
    for name, seen in (("other", f"{site}/civvis.wasm?v={'77' * 32}"),
                       ("elsewhere", f"https://elsewhere.example/civvis.wasm?v={OLDER_ENGINE}"),
                       ("notanengine", f"{site}/shim.js?v={OLDER_ENGINE}"),
                       ("first", None)):
        visit(name, seen, patched=False)
        assert dev.evaluate("window.engineFromTold") == [], (name, dev.evaluate("window.engineFromTold"))
        dev.evaluate("window.releaseRuntime(), true")
        deadline = time.time() + 10
        while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
            time.sleep(0.1)
        # An engine that arrived whole is noted at once, and nothing is fetched ahead.
        assert (dev.evaluate("localStorage.getItem('civvis-engine-seen')") or "").endswith("/civvis.wasm"), name
        assert dev.evaluate("document.querySelector('link[rel=prefetch][as=fetch]')") is None, name
    print("a browser holding an older engine says so to the engine's thread; the whole engine is noted once it is in the cache.")


#: This build's engine in parts, the first of them in stages.
PARTS = {"first": "assets/engine-halves/0123456789abcdef.bin?v=01", "second": "assets/engine-halves/fedcba9876543210.bin?v=fe",
         "third": "assets/engine-halves/00112233445566ff.bin?v=00", "fourth": "assets/engine-halves/ff66554433221100.bin?v=ff",
         "fifth": "assets/engine-halves/0f1e2d3c4b5a6978.bin?v=0f",
         "bytes": [[5_000_000, 2_500_000, 1_500_000], 1_000_000, 500_000, 500_000, 4_000_000], "turns": [1, 3, 10, 30, 50, 100], "cut": 4, "whole": 17_000_000}
#: And as the difference from the older engine, in three (`engine_delta.mjs`).
START = {"parts": [f"assets/engine-deltas/{OLDER_ENGINE[:16]}.{part}.bin.gz?v=0123456789abcdef" for part in ("first", "second", "third")],
         "bytes": [[1_500_000, 1_000_000, 500_000], 900_000, 2_000_000]}
STARTS = {"turns": [1, 3, 10, 30], "cut": 4, "versions": [f"0{at}" * 32 for at in range(1, 6)], "from": {OLDER_ENGINE: START}}
#: An engine of some days ago, which has the difference to the first part alone.
OLDEST_ENGINE = "a7" * 32
FIRSTS = {"versions": STARTS["versions"][:3], "from": {OLDEST_ENGINE[:16]: ["fedcba9876543210", [2_000_000, 1_200_000, 800_000]]}}


def stage_an_engine_in_parts(stage: pathlib.Path) -> None:
    """The harness with the baked world and the difference from an older
    engine, its shim carrying the engine in parts as well, as
    `engine_halves.mjs` leaves a published lane."""
    shim = (stage / "shim-delta.js").read_text(encoding="utf-8")
    placeholder = "const ENGINE_HALVES = null;"
    assert shim.count(placeholder) == 1, "shim.js lost the placeholder engine_halves.mjs fills"
    (stage / "shim-parts.js").write_text(
        shim.replace(placeholder, f"const ENGINE_HALVES = {json.dumps(PARTS)};"), encoding="utf-8")
    (stage / "parts.html").write_text(
        HARNESS.replace('<script src="shim.js">', '<script src="shim-parts.js">'), encoding="utf-8")
    parts, placeholder = (stage / "shim-parts.js").read_text(encoding="utf-8"), "const ENGINE_STARTS = null;"
    assert parts.count(placeholder) == 1, "shim.js lost the placeholder engine_delta.mjs fills"
    (stage / "shim-starts.js").write_text(
        parts.replace(placeholder, f"const ENGINE_STARTS = {json.dumps(STARTS)};")
        .replace("const ENGINE_FIRSTS = null;", f"const ENGINE_FIRSTS = {json.dumps(FIRSTS)};"), encoding="utf-8")
    assert parts.count("const ENGINE_FIRSTS = null;") == 1, "shim.js lost the placeholder engine_delta.mjs fills"
    (stage / "starts.html").write_text(
        HARNESS.replace('<script src="shim.js">', '<script src="shim-starts.js">'), encoding="utf-8")


def check_a_browser_holding_no_engine_takes_it_in_parts(dev, port: int) -> None:
    """A browser that holds no engine names the parts to the engine's thread,
    says how the first comes on, and plays on it with nothing said of the
    others, unless something waits for them. All in, they are what the browser
    holds: the next visit takes them from its cache, and a later build's engine
    is made from them."""
    site = f"http://127.0.0.1:{port}"
    names = ("first", "second", "third", "fourth", "fifth")
    parts = [f"{site}/{PARTS[part]}" for part in names]
    noted = dict(zip(names, parts))
    seen, kept = ("localStorage.getItem('civvis-engine-seen')", "JSON.parse(localStorage.getItem('civvis-engine-parts'))")
    told = lambda: (dev.evaluate("window.engineHalvesTold"), dev.evaluate("window.engineFromTold"))

    def visit(name: str, more: str = "", page: str = "parts") -> None:
        dev.call("Page.navigate", {"url": f"{site}/{page}.html?site=1&cold=1&visit={name}{more}"})
        until(f"location.href.includes('visit={name}') && !!window.__civvisBeta", True, f"the {name} visit has loaded")

    def until(expression: str, wanted, what: str) -> None:
        deadline = time.time() + 15
        got = None
        while time.time() < deadline:
            try:
                got = dev.evaluate(expression)
                if got == wanted:
                    return
            except Exception as error:
                got = error
            time.sleep(0.05)
        raise AssertionError(f"{what}: {got!r}, not {wanted!r}")

    note = "document.querySelector('#civvis-engine-note .civvis-engine-words')?.textContent ?? null"

    forget_the_visits_before(dev, port)
    visit("parts")
    # The front page's own world is made before all of the first part is in.
    asked = {"parts": parts, "bytes": PARTS["bytes"], "turns": PARTS["turns"], "cut": 4, "whole": PARTS["whole"], "opens": True, "held": False}
    assert told() == ([asked], []), told()
    # Its world is drawn, and the engine is what it waits for. The share that
    # is in is the first part's: the build's manifest says the whole engine's
    # size.
    dev.evaluate("fetch('/state?painted=&viewer=x&think=0&planet=1'), true")
    until(note, "Loading the game engine", "the note under the drawn world")
    dev.evaluate("window.engineTells({ bytes: 4500000, of: 9000000 }), true")
    until(note, "Loading the game engine · 50%", "the note while the first part comes")
    # It answers before the world has a turn to go on to, and that is not when
    # the note goes and the clock starts.
    dev.evaluate("window.engineSays = { attempt: 0, bytes: 6300000, of: 9000000 }, window.releaseRuntime(), true")
    until(note, "Loading the game engine · 70%", "the note while the world waits for its first turn")
    time.sleep(0.3)
    assert not dev.evaluate("window.__civvisBeta.ready") and dev.evaluate("[window.CIVVIS_ENGINE_AWAITED, window.CIVVIS_ENGINE_LOADING]") == [True, True]
    dev.evaluate("window.engineTells({ attempt: 0, done: true }), true")
    until("window.__civvisBeta.ready", True, "the engine answers on its first part")
    assert dev.evaluate("[window.CIVVIS_ENGINE_AWAITED, window.CIVVIS_ENGINE_LOADING]") == [False, False]
    assert dev.evaluate(note) is None and dev.evaluate(seen) is None and dev.evaluate(kept) is None
    # The others come on behind the playing world, and nothing is said of them.
    dev.evaluate("window.engineTells({ behind: true, bytes: 1500000, of: 6000000 }), true")
    time.sleep(1.2)
    assert dev.evaluate(note) is None, dev.evaluate(note)
    # Something the visitor did waits for it.
    dev.evaluate("window.engineTells({ behind: true, wanted: true }), true")
    until(note, "Loading the rest of the game engine · 25%", "the note while something waits for the rest")
    # The world had only to wait for the next of them, and goes on.
    dev.evaluate("window.engineTells({ behind: true, wanted: false }), true")
    assert dev.evaluate(note) is None, dev.evaluate(note)
    dev.evaluate("window.engineTells({ behind: true, wanted: true }), true")
    until(note, "Loading the rest of the game engine · 25%", "the note when something waits again")
    dev.evaluate("window.engineTells({ behind: true, bytes: 3000000, of: 6000000 }), true")
    assert dev.evaluate(note) == "Loading the rest of the game engine · 50%", dev.evaluate(note)
    dev.evaluate("window.engineTells({ behind: true, held: true }), true")
    assert dev.evaluate(note) is None, dev.evaluate(note)
    assert dev.evaluate(kept) == {"whole": f"{site}/civvis.wasm", **noted}, dev.evaluate(kept)
    assert dev.evaluate(seen) is None, dev.evaluate(seen)

    # The next visit has them in its cache, and opens on a world of its own.
    visit("partsagain")
    assert [(parts["held"], parts["opens"]) for parts in told()[0]] == [(True, False)] and told()[1] == [], told()
    assert not (dev.evaluate("window.__civvisBeta.opening") or {}).get("baked"), dev.evaluate("window.__civvisBeta.opening")
    # It runs the whole engine, joined of them, and that is fetched for the visit
    # after, when nothing else is to do: the browser keeps its compiled code there.
    ahead = "document.querySelector('link[rel=prefetch][as=fetch]')"
    assert dev.evaluate(f"{ahead} === null")
    dev.evaluate("window.engineSays = { attempt: 0, done: true, joined: true }, window.releaseRuntime(), true")
    until(f"{ahead}?.href", f"{site}/civvis.wasm", "the whole engine is fetched ahead")
    assert dev.evaluate("window.__civvisBeta.joined") is True and dev.evaluate(seen) is None, dev.evaluate(seen)
    dev.evaluate(f"{ahead}.onload(), true")
    assert dev.evaluate(seen) == f"{site}/civvis.wasm" and dev.evaluate("window.engineHeldTold") == [f"{site}/civvis.wasm"]
    visit("partswhole")
    assert told() == ([], []), told()
    dev.evaluate("localStorage.removeItem('civvis-engine-seen'), true")

    # Another page of the site fetched them, and no simulator was opened with them: that
    # visit opens as a first one does, on a world of the bank's and the first part. The
    # engine's thread puts the whole together behind it, which lies nowhere. The one after
    # opens on a world of its own.
    forget_the_visits_before(dev, port)
    fetched = json.dumps({"whole": f"{site}/civvis.wasm", **noted, "ahead": True})
    dev.evaluate(f"localStorage.setItem('civvis-engine-parts', {json.dumps(fetched)}), true")
    own = dev.evaluate("navigator.hardwareConcurrency")
    dev.call("Emulation.setHardwareConcurrencyOverride", {"hardwareConcurrency": 4})
    visit("partsahead")
    assert told() == ([{**asked, "near": True}], []), told()
    assert dev.evaluate(kept) == {"whole": f"{site}/civvis.wasm", **noted}, dev.evaluate(kept)
    dev.evaluate("fetch('/state?painted=&viewer=x&think=0&planet=1'), true")
    until("window.__civvisBeta.opening?.baked", True, "it opens on a world of the bank's")
    dev.evaluate("window.releaseRuntime(), window.engineTells({ attempt: 0, done: true }), true")
    until("window.__civvisBeta.ready", True, "the engine answers on its first part, from the cache")
    assert dev.evaluate(f"{ahead} === null")
    dev.evaluate("window.engineTells({ behind: true, held: true, joined: true }), true")
    until(f"{ahead}?.href", f"{site}/civvis.wasm", "the whole engine is fetched ahead")
    assert dev.evaluate("window.__civvisBeta.joined") is True and dev.evaluate(seen) is None, dev.evaluate(seen)
    visit("partsaheadagain")
    assert [(parts["held"], parts["opens"], "near" in parts) for parts in told()[0]] == [(True, False, False)], told()
    # Not Moneyball, which wants all of the engine first, nor a computer with no thread to
    # spare, which opens on a world of the bank's all the same.
    for name, more, cores, opens in (("partsaheadmoneyball", "&mode=moneyball", 8, False), ("partsaheadfew", "", 2, True)):
        dev.evaluate(f"localStorage.setItem('civvis-engine-parts', {json.dumps(fetched)}), true")
        dev.call("Emulation.setHardwareConcurrencyOverride", {"hardwareConcurrency": cores})
        visit(name, more)
        assert [(parts["held"], parts["opens"], "near" in parts) for parts in told()[0]] == [(True, opens, False)], (name, told())
    dev.call("Emulation.setHardwareConcurrencyOverride", {"hardwareConcurrency": own})

    # An older build's parts are the engine this build's is made from.
    forget_the_visits_before(dev, port)
    older = {"whole": f"{site}/test/civvis.wasm?v={OLDER_ENGINE}", "first": f"{site}/a.wasm", "second": f"{site}/b.wasm"}
    dev.evaluate(f"localStorage.setItem('civvis-engine-parts', {json.dumps(json.dumps(older))}), true")
    visit("partsolder")
    assert told()[1] == [{"held": [older["first"], older["second"]], "delta": f"{site}/{OLDER_DELTA}"}], told()
    # So are three, or four, or five, of a build that had as many.
    for name in ("third", "fourth", "fifth"):
        older[name] = f"{site}/{name}.wasm"
        dev.evaluate(f"localStorage.setItem('civvis-engine-parts', {json.dumps(json.dumps(older))}), true")
        visit(f"partsolder{name}")
        assert told()[1] == [{"held": [older[part] for part in names if part in older], "delta": f"{site}/{OLDER_DELTA}"}], told()
    # Should that fail, this build's are taken as on a first visit.
    assert [parts["held"] for parts in told()[0]] == [False], told()
    assert "start" not in told()[0][0], told()

    # With a difference to the first part the world plays on that, whichever
    # way the older engine is held, and the whole engine is fetched for the
    # next visit: what was made of the older one lies nowhere.
    start = {**START, "parts": [f"{site}/{part}" for part in START["parts"]], "turns": STARTS["turns"], "cut": 4, "versions": STARTS["versions"],
             "delta": f"{site}/{OLDER_DELTA}", "opens": True, "held": False}
    visit("startsparts", page="starts")
    assert told()[0][0]["start"] == {**start, "from": [older[part] for part in names]}, told()
    forget_the_visits_before(dev, port)
    dev.evaluate(f"localStorage.setItem('civvis-engine-seen', {json.dumps(older['whole'])}), true")
    visit("startswhole", page="starts")
    assert told()[0][0]["start"] == {**start, "from": older["whole"]} and told()[0][0]["parts"] == parts, told()
    dev.evaluate("window.releaseRuntime(), true")
    until("window.__civvisBeta.ready", True, "the engine answers on the first part made of the older engine")
    ahead = "document.querySelector('link[rel=prefetch][as=fetch]')"
    assert dev.evaluate(f"{ahead} === null")
    dev.evaluate("window.engineTells({ behind: true, held: true, patched: true }), true")
    until(f"{ahead}?.href", f"{site}/civvis.wasm", "the whole engine is fetched ahead")
    assert (dev.evaluate(seen), dev.evaluate(kept)) == (older["whole"], None), (dev.evaluate(seen), dev.evaluate(kept))
    dev.evaluate(f"{ahead}.onload(), true")
    assert dev.evaluate(seen) == f"{site}/civvis.wasm", dev.evaluate(seen)
    # An engine of some days ago, whichever way it is held: the difference to the
    # first part alone, and then the parts a first visit takes. All it lacks of
    # those is the first, so that one is fetched for the next visit and the
    # engine not again.
    oldest = {part: address.replace(OLDER_ENGINE, OLDEST_ENGINE) for part, address in older.items()}
    alone = {"parts": [f"{site}/assets/engine-deltas/{OLDEST_ENGINE[:16]}.first.bin.gz?v=fedcba9876543210", *parts[1:]],
             "bytes": [[2_000_000, 1_200_000, 800_000], *PARTS["bytes"][1:]], "turns": PARTS["turns"], "cut": 4, "versions": FIRSTS["versions"],
             "first": True, "opens": True, "held": False}
    for name, key, note_, held in (("firstsparts", "civvis-engine-parts", json.dumps(oldest), [oldest[part] for part in names]),
                                   ("firstswhole", "civvis-engine-seen", oldest["whole"], oldest["whole"])):
        forget_the_visits_before(dev, port)
        dev.evaluate(f"localStorage.setItem({json.dumps(key)}, {json.dumps(note_)}), true")
        visit(name, page="starts")
        assert told() == ([{**asked, "start": {**alone, "from": held}}], []), told()
    dev.evaluate("window.releaseRuntime(), true")
    until("window.__civvisBeta.ready", True, "the engine answers on the first part made of the oldest engine")
    assert dev.evaluate(f"{ahead} === null")
    dev.evaluate("window.engineTells({ behind: true, held: true, patched: true }), true")
    until(f"{ahead}?.href", parts[0], "the first part is fetched ahead")
    assert (dev.evaluate(seen), dev.evaluate(kept)) == (oldest["whole"], None), (dev.evaluate(seen), dev.evaluate(kept))
    dev.evaluate(f"{ahead}.onload(), true")
    assert dev.evaluate(kept) == {"whole": f"{site}/civvis.wasm", **noted}, dev.evaluate(kept)
    # The next visit has all of them, whatever older engine is noted beside them.
    assert dev.evaluate(seen) == oldest["whole"], dev.evaluate(seen)
    visit("firstsagain", page="starts")
    assert told() == ([{**asked, "opens": False, "held": True}], []), told()
    # Not a page the first part was not made for, nor an engine of another site's.
    for name, holds, more in (("firstsmoneyball", oldest["whole"], "&mode=moneyball"), ("firstselsewhere", oldest["whole"].replace("127.0.0.1", "localhost"), "")):
        forget_the_visits_before(dev, port)
        dev.evaluate(f"localStorage.setItem('civvis-engine-seen', {json.dumps(holds)}), true")
        visit(name, more, page="starts")
        assert not any("start" in halves for halves in told()[0]) and told()[1] == [], (name, told())
    # No older engine, or one there is no difference from; and a page the first
    # part was not made for, which makes the engine whole of the older one.
    for name, holds, more in (("startsnone", None, ""), ("startsother", "77" * 32, ""), ("startsmoneyball", OLDER_ENGINE, "&mode=moneyball")):
        forget_the_visits_before(dev, port)
        if holds:
            dev.evaluate(f"localStorage.setItem('civvis-engine-seen', {json.dumps(f'{site}/civvis.wasm?v={holds}')}), true")
        visit(name, more, page="starts")
        assert not any("start" in halves for halves in told()[0]) and len(told()[1]) == (holds == OLDER_ENGINE), (name, told())

    # This engine cut for other worlds, or in fewer, is files this browser has
    # not got.
    fewer = lambda count: {name: noted[name] for name in names[:count]}
    for name, other in (("partscut", {**noted, "first": f"{site}/a.wasm"}), ("partsintwo", fewer(2)), ("partsinthree", fewer(3))):
        forget_the_visits_before(dev, port)
        dev.evaluate(f"localStorage.setItem('civvis-engine-parts', {json.dumps(json.dumps({'whole': f'{site}/civvis.wasm', **other}))}), true")
        visit(name)
        assert [parts["held"] for parts in told()[0]] == [False] and told()[1] == [], told()
    # A part that was not to be had, and the whole engine in its place.
    dev.evaluate("window.engineTells({ behind: true, held: true, whole: true }), true")
    assert dev.evaluate(seen) == f"{site}/civvis.wasm", dev.evaluate(seen)

    # A note this cannot read is no engine held.
    forget_the_visits_before(dev, port)
    dev.evaluate("localStorage.setItem('civvis-engine-parts', '{\"whole\": 7'), true")
    visit("partsunread")
    assert [parts["held"] for parts in told()[0]] == [False] and told()[1] == [], told()

    # This build's engine whole in the cache, a visit on a world the first part
    # was not made for, or a page that copies its engine before it shows
    # anything: no parts.
    for name, more in (("partsother", "&game=other"), ("partsmoneyball", "&mode=moneyball")):
        forget_the_visits_before(dev, port)
        visit(name, more)
        assert told() == ([], []), (name, told())
    dev.evaluate(f"localStorage.setItem('civvis-engine-seen', {json.dumps(site + '/civvis.wasm')}), true")
    visit("partswhole")
    assert told() == ([], []), told()
    forget_the_visits_before(dev, port)
    print("a browser holding no engine takes it in parts, plays on the first, and holds the engine when it has them all.")


def check_in_safari_the_page_reads_the_engine_it_holds(dev, port: int, engine: pathlib.Path) -> None:
    """Safari passes what the engine's thread fetches through the page's own,
    which is busy. So there the page reads what the browser holds of the engine
    and hands it over, whichever way it is held, and says so of a file that is
    not there. It fetches the whole engine for the next visit itself, since
    Safari knows no `prefetch`. Any other browser is told nothing of this."""
    site = f"http://127.0.0.1:{port}"
    names = ("first", "second", "third", "fourth", "fifth")
    noted = {name: f"{site}/{PARTS[name]}" for name in names}
    older = {name: f"{site}/{name}-older.wasm" for name in names}
    whole, older_whole = f"{site}/civvis.wasm", f"{site}/test/civvis.wasm?v={OLDER_ENGINE}"
    seen = "localStorage.getItem('civvis-engine-seen')"

    def until(expression: str, wanted, what: str) -> None:
        deadline = time.time() + 15
        got = None
        while time.time() < deadline:
            try:
                got = dev.evaluate(expression)
                if got == wanted:
                    return
            except Exception as error:
                got = error
            time.sleep(0.05)
        raise AssertionError(f"{what}: {got!r}, not {wanted!r}")

    def visit(name: str, page: str, notes: dict, more: str = "&safari=1") -> None:
        forget_the_visits_before(dev, port)
        for key, note in notes.items():
            dev.evaluate(f"localStorage.setItem('civvis-engine-{key}', {json.dumps(note if isinstance(note, str) else json.dumps(note))}), true")
        dev.call("Page.navigate", {"url": f"{site}/{page}.html?site=1&cold=1&visit={name}{more}"})
        until(f"location.href.includes('visit={name}') && !!window.__civvisBeta", True, f"the {name} visit has loaded")

    held_in_parts = {"parts": {"whole": whole, **noted}}
    for name, page, notes, files in (
            ("saparts", "parts", held_in_parts, list(noted.values())),
            ("sawhole", "parts", {"seen": whole}, [whole]),
            ("saolder", "delta", {"seen": older_whole}, [older_whole]),
            ("sastart", "starts", {"parts": {"whole": older_whole, **older}}, list(older.values())),
            ("sanone", "parts", {}, [])):
        visit(name, page, notes)
        assert dev.evaluate("window.engineFilesTold") == ([files] if files else []), (name, dev.evaluate("window.engineFilesTold"))
        until("window.engineFilesHanded.length", len(files), f"{name}: each of them is handed over, or said to be missing")
        assert sorted(dev.evaluate("window.engineFilesHanded")) == sorted([file, None] for file in files), (name, dev.evaluate("window.engineFilesHanded"))
        visit(f"{name}other", page, notes, "")
        assert dev.evaluate("[window.engineFilesTold, window.engineFilesHanded]") == [[], []], name

    # One that is in the cache goes over as it is. (No check before this one had
    # an engine to fetch.)
    engine.write_text("the engine", encoding="utf-8")
    visit("safill", "parts", {})
    assert dev.evaluate("fetch('/civvis.wasm', { cache: 'reload' }).then(r => r.text())") == "the engine"
    dev.evaluate(f"localStorage.setItem('civvis-engine-seen', {json.dumps(whole)}), true")
    dev.call("Page.navigate", {"url": f"{site}/parts.html?site=1&cold=1&visit=sacached&safari=1"})
    until("location.href.includes('visit=sacached') && window.engineFilesHanded", [[whole, "the engine"]], "the engine in the cache is handed over")

    # An engine joined of its parts is not fetched whole: no code is kept for it.
    hint = "document.querySelector('link[rel=prefetch][as=fetch]')"
    asked = "window.askedInOrder.filter((one) => one === 'file civvis.wasm low').length"
    visit("sajoined", "parts", held_in_parts)
    dev.evaluate("window.engineSays = { attempt: 0, done: true, joined: true }, window.releaseRuntime(), true")
    until("window.__civvisBeta.joined", True, "the joined engine answers")
    time.sleep(0.5)
    assert dev.evaluate(f"[{asked}, {hint} === null, {seen}]") == [0, True, None], dev.evaluate(f"[{asked}, {hint} === null, {seen}]")
    # One made of an older engine is, and is noted once all of it has come.
    visit("sapatched", "delta", {"seen": older_whole}, "&safari=1&patched=1")
    dev.evaluate("window.releaseRuntime(), true")
    until(seen, whole, "the whole engine is noted once it is in the cache")
    assert dev.evaluate(f"[{asked}, {hint} === null, window.engineHeldTold]") == [1, True, [whole]], dev.evaluate(f"[{asked}, window.engineHeldTold]")
    # A line that loses it leaves the note as it was, for the next visit to try.
    visit("salost", "delta", {"seen": older_whole}, "&safari=1&patched=1&lose=civvis.wasm")
    dev.evaluate("window.releaseRuntime(), true")
    until(f"{asked} > 0", True, "the whole engine is asked for")
    time.sleep(0.3)
    assert dev.evaluate(f"[{seen}, window.engineHeldTold]") == [older_whole, []], dev.evaluate(seen)
    engine.unlink()

    # A browser that keeps compiled code has none yet after a first visit, whose
    # engine came in parts: that one too keeps the memory of the engine which made
    # the next visit's world, and there the engine's thread reads it.
    forget_the_visits_before(dev, port)
    dev.call("Page.navigate", {"url": f"{site}/parts.html?site=1&visit=chromekeeps&soon=1"})
    until("location.href.includes('visit=chromekeeps') && !!window.__civvisBeta", True, "the visit has loaded")
    dev.evaluate("fetch('/rules'), true")
    until("(window.__civvisBeta.nextWorld || {}).kept", True, "the engine's memory is kept")
    until("localStorage.getItem('civvis-engine-parts') !== null || (window.engineTells({ behind: true, held: true }), false)", True, "the parts are noted as held")
    memory = dev.evaluate("caches.open('civvis-next-world').then((kept) => kept.keys()).then((all) => all.map((one) => one.url).find((url) => url.includes('.memory')))")
    dev.call("Page.navigate", {"url": f"{site}/parts.html?site=1&cold=1&visit=chromewakes"})
    until("location.href.includes('visit=chromewakes') && window.engineKeptTold", [[memory, "civvis-next-world"]], "its engine is told where that is")
    assert dev.evaluate("window.engineFilesTold") == []
    forget_the_visits_before(dev, port)
    dev.evaluate("caches.delete('civvis-next-world').then(() => true)")
    print("in Safari the page reads the engine the browser holds, hands it over, and fetches the next visit's itself.")


def check_no_answer_waits_for_the_build_manifest(dev, port: int, build: pathlib.Path) -> None:
    """build.json is the one file of the page a browser may never keep, so it
    is a round trip to the network on every visit. An answer made before it
    has arrived goes to the page without the build's size and hour, and the
    first answer after it has them."""
    # The manifest of the running build again: a check before this one left a
    # successor's in its place.
    build.write_text(BUILD_MANIFEST, encoding="utf-8")
    HOLD_BUILD.clear()
    try:
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/?site=1&visit=manifest"})
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                if dev.evaluate("location.href.includes('visit=manifest') && !!window.__civvisBeta"):
                    break
            except Exception:
                pass
            time.sleep(0.1)
        early = dev.evaluate(
            "Promise.race([fetch('/state?have=226').then(r => r.json()), "
            "new Promise((done) => setTimeout(() => done('waited'), 3000))])")
        assert early != "waited", "a state waited for build.json"
        assert early["server_commit"] == "test" and "server_built_at" not in early, early
    finally:
        HOLD_BUILD.set()
    deadline = time.time() + 10
    late = {}
    while time.time() < deadline and "server_built_at" not in late:
        time.sleep(0.1)
        late = dev.evaluate("fetch('/state?have=226').then(r => r.json())")
    assert late.get("server_built_at") == "2026-11-10T04:00:00Z", late
    assert late.get("server_artifact_bytes") == 2_500_000, late
    print("no answer waits for the build manifest; the first one after it carries the build's size and hour.")


def check_a_world_goes_on_past_an_engine_that_stopped(dev, port: int) -> None:
    """An error in the engine ends it. A played game goes back to its last
    save, a watched one goes on to another world on its settings, and the page
    says which; stopped over and over, it says so and stops trying."""
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/?visit=stops"})
    wait_for_harness(dev, "visit=stops")
    card = "(document.getElementById('civvis-stopped') || {}).innerText || ''"
    ask = "const ask = (path, body) => fetch(path, body && {method: 'POST', body: JSON.stringify(body)}).then((r) => r.json());"
    dev.evaluate("window.drawn = []; window.adoptTiles = (state) => state; window.render = (state) => drawn.push(state.turn); true")

    def after(steps: str) -> dict:
        return dev.evaluate(
            "(async () => {" + ask + "const from = workerCalls.length;" + steps +
            "await new Promise((done) => setTimeout(done, 100));"
            "return {answer, calls: workerCalls.slice(from), bodies: workerBodies.slice(-6), drawn,"
            f" card: {card}}};}})()")

    # A played game, saved on turn 42: the order that met the error is answered
    # with the game as it was saved.
    dev.evaluate("(async () => {" + ask + "await ask('/state?seat=1'); return ask('/save', {name: 'autosave'}); })()")
    seen = after("stopOn = '/action'; const answer = await ask('/action', {action: {type: 'end_turn'}});")
    assert seen["calls"][:4] == ["/action refused", "fresh", "/load", "/pace"], seen["calls"]
    assert set(seen["calls"][4:]) == {"/state"} and seen["answer"]["turn"] == 227, seen
    assert "You are back at its last save, turn 42." in seen["card"], seen["card"]
    # And where the engine stopped behind the player's back, the page is
    # drawn the game it is back in.
    assert seen["drawn"] == [227], seen["drawn"]

    # The report is the site's own to file, and GitHub's form where it cannot.
    press = "[...document.querySelectorAll('#civvis-stopped button')].find((one) => one.textContent === 'Report the error').click();"
    link = "const answer = document.querySelector('#civvis-stopped a').href;"
    seen = after("await ask('/state?seat=1');" + press + "await new Promise((done) => setTimeout(done, 300));" + link)
    assert seen["answer"].startswith("https://civvis.ai/github/issues/new?title=The+engine+stopped"), seen["answer"]

    # A watched world on settings of its own: another world on them, not the
    # one that would come to the same error, and at the pace it was watched at.
    seen = after(
        "await ask('/new', {seed: 11, num_players: 4, spectate: true}); await ask('/pace', {ms: 200});"
        "await ask('/state?viewer=watch'); stopOn = '/state'; const answer = await ask('/state?have=11:1:0:0');")
    assert seen["calls"][3:7] == ["/state?have=11:1:0:0 refused", "fresh", "/new", "/pace"], seen["calls"]
    made = [json.loads(body) for path, body in seen["bodies"] if path == "/new"][-1]
    assert made["num_players"] == 4 and made["seed"] != 11 and made["spectate"] is True, made
    assert [json.loads(body)["ms"] for path, body in seen["bodies"] if path == "/pace"][-1] == 200, seen["bodies"]
    assert "This is a new one, on the same settings." in seen["card"], seen["card"]
    seen = after("window.reportAnswer = {url: 'https://civvis.ai/github/issues/1', number: 1};" + press +
                 "await new Promise((done) => setTimeout(done, 300));" + link)
    assert seen["answer"].endswith("/issues/1"), seen["answer"]
    filed = dev.evaluate("window.reported")
    assert filed["title"] == "The engine stopped: panicked at src/game.rs:1: no entry", filed
    assert "Seed 11, turn 1, watched" in filed["details"] and '"num_players":4' in filed["details"], filed
    assert filed["device"] == "" and filed["reporter"] == "anonymous", filed

    # The fourth within a minute: it is left at that, and nothing asks for ever.
    after("await ask('/state?viewer=watch'); stopOn = '/state'; const answer = await ask('/state');")
    seen = after("stopOn = '/state'; const answer = await ask('/state');")
    assert "fresh" not in seen["calls"] and "no entry" in seen["answer"]["error"], seen
    assert "Start again" in seen["card"], seen["card"]
    print("a world goes on past an engine that stopped, and the page says what happened.")


def check_a_split_pane_asks_its_hosts_engine(dev) -> None:
    """One half of a split Sim debugger starts no engine of its own.

    The half is this build again in a frame. Its shim hands every engine
    request to the page that framed it, and that page's engine is sent the
    request with the half's name on it, which is what lets one engine keep a
    session for each half. The half reads the reply as if it were its own.
    """
    seen = dev.evaluate(
        """(async () => {
          const before = window.workerCalls.length;
          const frame = document.createElement("iframe");
          frame.src = "index.html?pane#a-t1";
          document.body.appendChild(frame);
          // The harness freezes performance.now; Date is the real clock.
          const deadline = Date.now() + 10000;
          const ready = () => frame.contentWindow.__civvisBeta && frame.contentWindow.__civvisBeta.ready;
          while (Date.now() < deadline && !ready()) await new Promise((done) => setTimeout(done, 50));
          const answer = await frame.contentWindow.fetch("/state?seat=1").then((r) => r.json());
          const seen = {
            ready: !!ready(),
            own: frame.contentWindow.workerCalls.length,
            host: window.workerCalls.slice(before),
            turn: answer.turn,
            civ: answer.players && answer.players[0].civ,
          };
          frame.remove();
          return seen;
        })()"""
    )
    assert seen["ready"], seen
    assert seen["own"] == 0, seen
    assert "/runtime?pane=a-t1" in seen["host"], seen
    assert "/state?seat=1&pane=a-t1" in seen["host"], seen
    assert seen["turn"] == 42 and seen["civ"] == "Rome", seen
    # A page nobody framed is not a pane, whatever its address says, and a
    # message that is not from a frame this page holds is not passed on.
    stray = dev.evaluate(
        """(async () => {
          const before = window.workerCalls.length;
          window.postMessage({ civvis: "pane-ask", id: 1, pane: "a-t1", method: "GET",
            path: "/state?seat=1", body: "" }, location.origin);
          await new Promise((done) => setTimeout(done, 200));
          return window.workerCalls.length - before;
        })()"""
    )
    assert stray == 0, stray
    print("a split pane starts no engine and is answered by its host's, by name.")


#: What the build under test says of itself.
BUILD_MANIFEST = (
    '{"commit":"test","wasm_bytes":7340032,"download_bytes":2500000,'
    '"built_at":"2026-11-10T04:00:00Z"}\n'
)

#: Cleared to hold every answer to build.json, as a slow line would.
HOLD_BUILD = threading.Event()
HOLD_BUILD.set()
#: Cleared to hold the page's own script (`late.js`, in `LATE_PAGE`) the same way.
HOLD_PAGE = threading.Event()
HOLD_PAGE.set()
LATE_PAGE = "late.html"


class Quiet(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".js": "text/javascript",
    }

    def do_GET(self):
        if self.path.split("?")[0] == "/build.json":
            HOLD_BUILD.wait(timeout=30)
        if self.path.split("?")[0] == "/late.js":
            HOLD_PAGE.wait(timeout=30)
        super().do_GET()

    def log_message(self, fmt, *args):
        pass


def check_the_curtain_waits_for_the_page_s_own_scripts(dev, port: int) -> None:
    """On a slow line the engine can answer before the page's scripts are in.

    Until 2026-12-25 the curtain went with that answer, off a page that could
    not be used: a phone showed its menu for two and a half seconds, with
    buttons that did nothing. And until later that day it went as soon as the
    page had its world, half a second before a slow computer had drawn it."""
    curtain = """(() => { const one = document.getElementById('civvis-beta-loading');
      return one ? (one.classList.contains('gone') ? 'going' : 'up') : 'gone'; })()"""

    def until(expression: str, wanted, why: str) -> None:
        deadline = time.time() + 10
        while time.time() < deadline:
            seen = dev.evaluate(expression)
            if seen == wanted:
                return
            time.sleep(0.05)
        raise AssertionError(f"{why}: {seen!r}")

    ready = "!!(window.__civvisBeta && window.__civvisBeta.ready)"
    HOLD_PAGE.clear()
    try:
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/{LATE_PAGE}?slow=1&site=1&late=1"})
        until("location.search.includes('late=1') && !!window.heldRuntime && document.readyState", "loading", "the page is still arriving")
        until(curtain, "up", "the curtain is up")
        dev.evaluate("window.releaseRuntime(), true")
        until(ready, True, "the engine has answered")
        time.sleep(0.6)
        assert dev.evaluate(curtain) == "up", "the curtain left a page that cannot be used yet"
    finally:
        HOLD_PAGE.set()
    until("window.pageRan === true", True, "the page's script has run")
    until("document.readyState !== 'loading'", True, "the page has arrived")
    time.sleep(0.6)
    assert dev.evaluate(curtain) == "up", "the curtain left a page that has not drawn its world"
    dev.evaluate("document.documentElement.classList.add('seat-known'), true")
    until(curtain, "gone", "and the curtain goes once the world is drawn")
    # The exhibition keeps its own stage unseen until its world is in place, so
    # its menu is not kept from anyone.
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/?slow=1&site=1&late=3"})
    until("location.search.includes('late=3') && !!window.heldRuntime", True, "the engine is asked")
    until(curtain, "up", "the curtain is up")
    dev.evaluate("document.documentElement.classList.add('exhibition-boot'), window.releaseRuntime(), true")
    until(ready, True, "the engine has answered")
    time.sleep(0.2)
    assert dev.evaluate(curtain) != "up", "the exhibition's curtain waited for its world"
    # One that was never needed is not raised for them: a browser that holds
    # the engine is answered before the curtain's short grace is over.
    HOLD_PAGE.clear()
    try:
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/{LATE_PAGE}?site=1&late=2"})
        until(f"location.search.includes('late=2') && {ready}", True, "the engine answers at once")
        time.sleep(0.6)
        assert dev.evaluate(curtain) == "gone", "a curtain was raised over a page whose engine is ready"
    finally:
        HOLD_PAGE.set()
    until("window.pageRan === true", True, "the page's script has run")


def main() -> int:
    here = pathlib.Path(__file__).resolve().parent
    stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-shim-"))
    shutil.copy(here / "shim.js", stage / "shim.js")
    (stage / "index.html").write_text(HARNESS, encoding="utf-8")
    (stage / LATE_PAGE).write_text(HARNESS.replace("<body></body>", '<body><script src="late.js"></script></body>'), encoding="utf-8")
    (stage / "late.js").write_text("window.pageRan = true;\n", encoding="utf-8")
    (stage / NOTHING).write_text("<!doctype html><title>nothing</title>\n", encoding="utf-8")
    build = stage / "build.json"
    build.write_text(BUILD_MANIFEST, encoding="utf-8")

    check_opening_settings_match_the_viewer(here)
    stage_a_baked_opening(stage)
    stage_a_modes_baked_world(stage)
    stage_a_watched_world_ahead_of_its_engine(stage)
    stage_engine_differences(stage)
    stage_an_engine_in_parts(stage)

    port = free_port()
    # One thread a request: a held build.json must not hold everything else.
    socketserver.ThreadingTCPServer.daemon_threads = True
    server = socketserver.ThreadingTCPServer(
        ("127.0.0.1", port), functools.partial(Quiet, directory=str(stage))
    )
    threading.Thread(target=server.serve_forever, daemon=True).start()
    chrome = Chrome("shim", "--disable-gpu", url=f"http://127.0.0.1:{port}/?slow=1&site=1")
    try:
        dev = chrome.dev
        dev.call("Runtime.enable")
        deadline = time.time() + 10
        while time.time() < deadline and not dev.evaluate(
            "!!document.getElementById('civvis-beta-loading')"
        ):
            time.sleep(0.1)
        loading_text = dev.evaluate(
            "document.getElementById('civvis-beta-loading')?.textContent || ''"
        )
        assert "Starting a new world" in loading_text, loading_text
        assert "Runs in this browser" in loading_text, loading_text
        assert dev.evaluate("localStorage.getItem('civvis-world-spin-2')") == "1"
        assert dev.evaluate("localStorage.getItem('civvis-unit-tail-turns')") == "1"
        dev.evaluate("window.releaseRuntime(), true")
        deadline = time.time() + 10
        while time.time() < deadline and not dev.evaluate(
            "window.__civvisBeta && window.__civvisBeta.ready"
        ):
            time.sleep(0.1)
        # This page never draws a world, and the notice gives it four seconds and
        # then fades for 450ms, so wait for it to go rather than sleeping and
        # trusting a loaded runner to keep that margin.
        deadline = time.time() + 10
        while time.time() < deadline and dev.evaluate(
            "!!document.getElementById('civvis-beta-loading')"
        ):
            time.sleep(0.1)
        assert not dev.evaluate(
            "!!document.getElementById('civvis-beta-loading')"
        ), "the startup notice remained after the local game was ready"

        # Nothing is sent to the engine on the page's behalf until the page
        # asks for something. Its first request is preceded by the pace and
        # hold its viewer opens on: Lightning on the public site, five seconds
        # between games, and nothing stored to say otherwise.
        assert opening_settings(dev) == [], opening_settings(dev)
        dev.evaluate("fetch('/machine-metrics').then(r => r.json())")
        assert opening_settings(dev) == [
            {"ms": 0, "between_game_countdown_ms": 5000, "state": False}
        ], opening_settings(dev)
        calls = dev.evaluate("window.workerCalls")
        assert calls.index("/pace") < calls.index("/machine-metrics"), calls

        check_read_ahead(dev)

        # The engine prices each delivered frame in wall-clock milliseconds
        # and the shim spends that price on its own clock — even while the
        # shim's `pace` variable still holds its boot zero, which is the exact
        # state the unpaced-Blitz bug lived in: the module reported the Blitz
        # default, the page saw agreement and never pushed `/pace`, and this
        # clock waited nothing.
        begun = time.time()
        priced = dev.evaluate("fetch('/state?have=priced').then(r => r.json())")
        spent = time.time() - begun
        assert priced["turn"] == 3, priced
        assert spent >= 0.6, f"a 700ms frame budget was spent in {spent:.3f}s"

        selected = dev.evaluate(
            "fetch('/pace', {method:'POST', body:JSON.stringify({between_game_countdown_ms:3000})}).then(r => r.json())"
        )
        assert selected["between_game_countdown_ms"] == 3000, selected
        first = dev.evaluate("fetch('/state?have=226').then(r => r.json())")
        assert first["seed"] == 7 and first["restart_in"] == 3, first
        assert first["server_wasm_bytes"] == 7 * 1024 * 1024, first
        # The Build size is the page's compressed download, not the module.
        assert first["server_artifact_bytes"] == 2_500_000, first
        assert first["server_artifact_kind"] == "download", first
        # The module no longer says when it was built; the manifest does.
        assert first["server_built_at"] == "2026-11-10T04:00:00Z", first

        # Metadata fetches happen throughout a result screen. Advancing fake
        # wall time across one proves they cannot restart the finale clock.
        dev.evaluate("window.fakeNow = 2000")
        runtime = dev.evaluate("fetch('/runtime').then(r => r.json())")
        assert runtime["commit"] == "test", runtime
        assert runtime["artifact_bytes"] == 2_500_000, runtime
        assert runtime["artifact_kind"] == "download", runtime
        assert runtime["built_at"] == "2026-11-10T04:00:00Z", runtime
        dev.evaluate("window.fakeNow = 3100")
        successor = dev.evaluate("fetch('/state?have=227').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert successor["seed"] == 8 and successor["turn"] == 1, successor
        assert calls.count("/next-game") == 1, calls

        # None means no result-screen hold: the next state starts the next
        # world without waiting for the clock to advance at all.
        selected = dev.evaluate(
            "fetch('/pace', {method:'POST', body:JSON.stringify({between_game_countdown_ms:0})}).then(r => r.json())"
        )
        assert selected["between_game_countdown_ms"] == 0, selected
        immediate = dev.evaluate("fetch('/state?have=1').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert immediate["seed"] == 8 and immediate["turn"] == 1, immediate
        assert calls.count("/next-game") == 2, calls

        # A page left open looks for a newer build as a world ends, once in
        # ten minutes and not at every world's end: the front page's end every
        # 15 seconds, and each look was a run of the site's Worker.
        looks = ("performance.getEntriesByType('resource')"
                 ".filter((entry) => entry.name.includes('build.json?fresh=')).length")
        assert dev.evaluate(looks) == 0, "it looked for a newer build at the end of a world"
        for at, looked in ((599_000, 0), (601_000, 1), (616_000, 1), (1_202_000, 2)):
            dev.evaluate(f"window.fakeNow = {at}")
            dev.evaluate("fetch('/state?have=1').then(r => r.json())")
            assert dev.evaluate(looks) == looked, (at, dev.evaluate(looks))
        dev.evaluate("window.fakeNow = 3100; window.workerCalls.length = 0")
        dev.evaluate("window.workerCalls.push('/next-game', '/next-game')")

        # A result left on Pause is held however long it is left, and the
        # count starts over at its full length when the world resumes.
        post_pace = "fetch('/pace', {method:'POST', body:JSON.stringify(%s)}).then(r => r.json())"
        dev.evaluate(post_pace % "{between_game_countdown_ms:3000, paused:true}")
        dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        dev.evaluate("window.fakeNow = 60000")
        held = dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert held["seed"] == 7 and "restart_in" not in held, held
        assert calls.count("/next-game") == 2, calls
        dev.evaluate(post_pace % "{paused:false}")
        armed = dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        assert armed["restart_in"] == 3, armed

        # Last civ standing can land while the count's last check is out on the
        # network. The world it answers for is live again, so it stays.
        dev.evaluate("window.statusFinished = false; window.fakeNow = 64000")
        kept = dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert kept["seed"] == 7, kept
        assert "/status" in calls, calls
        assert calls.count("/next-game") == 2, calls
        dev.evaluate("window.statusFinished = true; window.fakeNow = 0")

        # Last civ standing left Always on: the count ends in the same world, and
        # no new one is asked for. It is off until the page says otherwise,
        # and every state says which it is.
        assert armed["always_play_on"] is False, armed
        told = dev.evaluate(post_pace % "{always_play_on:true}")
        assert told["always_play_on"] is True, told
        counting = dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        assert counting["restart_in"] == 3 and counting["always_play_on"] is True, counting
        assert "/play-on" not in dev.evaluate("window.workerCalls"), "it played on before the count ended"
        dev.evaluate("window.fakeNow = 3100")
        on = dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert on["seed"] == 7 and on["winner"] is None and "restart_in" not in on, on
        assert calls.count("/play-on") == 1 and calls.count("/next-game") == 2, calls
        asked = [body for path, body in dev.evaluate("window.workerBodies") if path == "/play-on"]
        assert asked == ['{"mode":"last_civ_standing"}'], asked
        # A result with no further turn, a draw or the last civilization, is
        # followed by the next world as ever.
        dev.evaluate("window.noMoreTurns = true; window.fakeNow = 10000")
        dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        dev.evaluate("window.fakeNow = 13100")
        ended = dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert ended["seed"] == 8, ended
        assert calls.count("/play-on") == 2 and calls.count("/next-game") == 3, calls
        # And off again, the next count starts a new world without asking.
        dev.evaluate(post_pace % "{always_play_on:false}")
        dev.evaluate("window.noMoreTurns = false; window.fakeNow = 20000")
        dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        dev.evaluate("window.fakeNow = 23100")
        dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert calls.count("/play-on") == 2 and calls.count("/next-game") == 4, calls
        dev.evaluate("window.fakeNow = 0")

        # A save from before IndexedDB moves across on first use, and the
        # listing carries what the Continue button shows without loading a
        # game. The new save is over the size localStorage could ever hold.
        saves = dev.evaluate(
            """(async () => {
              localStorage.setItem('civvis.save.legacy', JSON.stringify(
                {game: {turn: 12, difficulty: 'prince', players: [{civ: 'Mali'}]}}));
              const post = (path, body) => fetch(path, {method: 'POST', body: JSON.stringify(body)})
                .then(r => r.json());
              const moved = (await (await fetch('/saves')).json()).saves;
              await fetch('/state?seat=1');
              const written = await post('/save', {name: 'long-game'});
              const listed = (await (await fetch('/saves')).json()).saves;
              const loaded = await post('/load', {name: 'long-game'});
              const missing = await post('/load', {name: 'nothing'});
              return {moved, written, listed, loaded, missing,
                legacyLeft: localStorage.getItem('civvis.save.legacy')};
            })()"""
        )
        assert saves["legacyLeft"] is None, saves["legacyLeft"]
        moved = {save["name"]: save for save in saves["moved"]}
        assert moved["legacy"]["turn"] == 12 and moved["legacy"]["civ"] == "Mali", saves["moved"]
        assert saves["written"]["error"] is None, saves["written"]
        listed = {save["name"]: save for save in saves["listed"]}
        assert listed["long-game"]["civ"] == "Rome", saves["listed"]
        assert listed["long-game"]["turn"] == 42, saves["listed"]
        assert listed["long-game"]["bytes"] > 6 * 1024 * 1024, saves["listed"]
        assert saves["loaded"]["turn"] == 42 and saves["loaded"]["error"] is None, saves["loaded"]
        assert "no save called" in saves["missing"]["error"], saves["missing"]

        # A paired desktop refresh replaces the static bundle while the old
        # module finishes its current game. At the next finale it must load the
        # new module instead of asking the old worker to deal another world.
        # (The page last looked at 1,202,000 ms, so its next look is due.)
        build.write_text('{"commit":"fresh"}\n', encoding="utf-8")
        dev.evaluate("window.fakeNow = 2_000_000")
        dev.evaluate("fetch('/state?have=1').then(r => r.json())")
        dev.evaluate("window.fakeNow = 2_003_200")
        try:
            dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        except Exception:
            # Navigation may retire the inspected execution context before the
            # fetch promise reports back through DevTools.
            pass
        deadline = time.time() + 10
        current_url = ""
        while time.time() < deadline:
            page = page_at(chrome.ask("list"), f"http://127.0.0.1:{port}/")
            current_url = page["url"] if page else ""
            if "build=fresh" in current_url:
                break
            time.sleep(0.1)
        assert "build=fresh" in current_url, current_url

        # A pace picked on an earlier visit is the one sent, and sent once.
        wait_for_harness(dev, "build=fresh")
        dev.evaluate("localStorage.setItem('civvis-watch-pace', '1000'), true")
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/?site=1&visit=2"})
        wait_for_harness(dev, "visit=2")
        dev.evaluate("fetch('/machine-metrics').then(r => r.json())")
        dev.evaluate("fetch('/machine-metrics').then(r => r.json())")
        assert opening_settings(dev) == [
            {"ms": 1000, "between_game_countdown_ms": 5000, "state": False}
        ], opening_settings(dev)

        # Last civ standing left Always on by an earlier visit is sent with them,
        # so the first result of this one already plays on.
        dev.evaluate("localStorage.setItem('civvis-always-one-more-turn', '1'), true")
        dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/?site=1&visit=always"})
        wait_for_harness(dev, "visit=always")
        dev.evaluate("fetch('/machine-metrics').then(r => r.json())")
        assert opening_settings(dev) == [
            {"ms": 1000, "between_game_countdown_ms": 5000, "always_play_on": True, "state": False}
        ], opening_settings(dev)
        dev.evaluate("localStorage.removeItem('civvis-always-one-more-turn'), true")

        # A link that configured its own world keeps the module's pace — the
        # viewer decides that one when it sees which kind of world arrived —
        # and `?ahead=0` asks for no frame early even at Lightning.
        dev.evaluate("localStorage.removeItem('civvis-watch-pace'), true")
        dev.call(
            "Page.navigate",
            {"url": f"http://127.0.0.1:{port}/?site=1&players=2&ahead=0&visit=3"},
        )
        wait_for_harness(dev, "visit=3")
        dev.evaluate("window.world.pace = 0, true")
        opening = dev.evaluate(
            "fetch('/state?painted=&viewer=watch&think=0').then(r => r.json())"
        )
        assert opening["turn"] == 1, opening
        assert opening_settings(dev) == [{"between_game_countdown_ms": 5000, "state": False}], opening_settings(dev)
        time.sleep(0.3)
        calls = dev.evaluate("window.workerCalls")
        assert calls[0] == "/new", calls
        assert not [path for path in calls if "have=11:" in path], calls
        check_a_page_that_is_left_writes_nothing(dev, port)
        check_the_curtain_waits_for_the_page_s_own_scripts(dev, port)
        check_a_first_visit_draws_a_baked_opening(dev, port)
        check_a_visit_back_draws_the_world_made_ahead(dev, port)
        check_a_mode_page_draws_its_baked_world(dev, port)
        check_a_world_stands_still_until_its_engine_plays_it(dev, port, build)
        check_a_browser_holding_an_older_engine_patches_it(dev, port)
        check_a_browser_holding_no_engine_takes_it_in_parts(dev, port)
        check_in_safari_the_page_reads_the_engine_it_holds(dev, port, stage / "civvis.wasm")
        check_no_answer_waits_for_the_build_manifest(dev, port, build)
        check_a_split_pane_asks_its_hosts_engine(dev)
        check_a_world_goes_on_past_an_engine_that_stopped(dev, port)
        print(
            "the WASM clock reads one frame ahead and never two, sends the viewer's "
            "opening settings first, honors selected holds, opens an installed "
            "successor build, draws a first visit's baked opening and a simulator page's own, and hands "
            "the page no turn its engine did not play, "
            "on the stock page and on the page that watches through a civilization's eyes."
        )
        return 0
    finally:
        chrome.close()
        server.shutdown()
        server.server_close()
        shutil.rmtree(stage, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
