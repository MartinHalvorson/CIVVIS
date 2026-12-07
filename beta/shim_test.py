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
import subprocess
import tempfile
import threading
import time
import urllib.request

from verify import Devtools, find_chrome, free_port, fresh_profile, tether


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
  if (named("lose")) return Promise.reject(new TypeError(`${name} was lost`));
  if (named("hold")) return new Promise((send) => window.heldFiles.push(() => send(harnessFetch(input, init))));
  return harnessFetch(input, init);
};
window.betweenGameCountdownMs = 10000;
// `?site=1` is the public site, whose viewer opens at Lightning. The real
// page sets this from its hostname in the script after the shim's.
window.CIVVIS_PUBLISHED_SITE = new URL(location.href).searchParams.has("site");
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
window.engineSays = new URL(location.href).searchParams.has("patched")
  ? { attempt: 0, done: true, patched: true } : { attempt: 0, done: true, held: true };
// What an engine still arriving says of its download: the test reports how
// many of its bytes are in, and each thread hears it as its own.
window.workers = [];
window.engineLoads = (bytes) => window.workers.forEach((worker) =>
  worker.onmessage && worker.onmessage({ target: worker, data: { loading: { attempt: 0, bytes } } }));
window.Worker = class {
  constructor() { this.onmessage = null; this.onerror = null; window.workers.push(this); }
  postMessage(message) {
    if (message.engineFrom) { engineFromTold.push(message.engineFrom); return; }
    askedInOrder.push(`engine ${message.path}`);
    workerCalls.push(message.path);
    workerBodies.push([message.path, message.body]);
    workerSeeds.push(message.seed);
    let answer;
    if (message.path === "/runtime") {
      answer = { commit: new URL(location.href).searchParams.get("build") || "test" };
    } else if (message.path.startsWith("/state") && watched(message.path)) {
      const w = window.world;
      const have = (/[?&]have=([^&]*)/.exec(message.path) || [])[1];
      const stepped = have === `${w.seed}:${w.turn}:0:${w.sequence}` && !w.paused;
      if (stepped) { w.turn++; w.sequence++; w.cursor += 5; }
      answer = {
        seed: w.seed, turn: w.turn, frame_sequence: w.sequence, spectate: true,
        paused: w.paused, pace: w.pace, winner: null, finished: false,
        frame_budget_ms: 0, stepped, asked: message.path,
        ai_reasoning: { cursor: w.cursor, thoughts: [] },
      };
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
<script src="shim.js"></script></head><body></body></html>"""


#: How long Chrome is given to publish a debuggable page.
#:
#: It was 30, and `published-build` failed intermittently on a loaded hosted
#: runner with no way to tell a slow start from a dead browser. The wait costs
#: nothing when Chrome is ready in a second, which is the ordinary case, and a
#: check that fails at random is worse than a slow one: it teaches every reader
#: to ignore the colour, which is how a real failure gets through.
CHROME_READY_SECONDS = 90


def chrome_stderr_tail(path: pathlib.Path, lines: int = 12) -> str:
    """The tail of Chrome's own stderr, for a failure message.

    A browser that exited silently is a different problem from one that
    explained itself, so say which.
    """
    try:
        said = path.read_text(encoding="utf-8", errors="replace").strip()
    except OSError as why:
        return f"\nChrome's stderr could not be read: {why}"
    if not said:
        return "\nChrome wrote nothing to stderr."
    tail = "\n".join(said.splitlines()[-lines:])
    return f"\nChrome's stderr (last {lines} lines):\n{tail}"


def check_stderr_tail(stage: pathlib.Path) -> None:
    """Exercise every branch of `chrome_stderr_tail` before it is needed."""
    missing = stage / "no-such-log"
    assert "could not be read" in chrome_stderr_tail(missing), "absent log"
    empty = stage / "empty.log"
    empty.write_text("", encoding="utf-8")
    assert "wrote nothing" in chrome_stderr_tail(empty), "silent chrome"
    said = stage / "said.log"
    said.write_text("\n".join(f"line {n}" for n in range(20)), encoding="utf-8")
    tail = chrome_stderr_tail(said, lines=3)
    assert "line 19" in tail and "line 17" in tail, tail
    assert "line 16" not in tail, f"the tail is bounded: {tail}"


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
    assert constant(shim, "PUBLISHED_SITE_PACE_MS") == constant(viewer, "PUBLISHED_SITE_PACE_MS")
    assert numbers(constant(shim, "WATCH_PACES_MS")) == offered("specspeed"), "offered paces"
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
    dev.evaluate("window.world.pace = 0, true")
    opening = read("/state?painted=&viewer=watch&think=0")
    assert opening["turn"] == 1, opening
    assert settle(1) == ["/state?have=11:1:0:0&think=0"], steps()

    # The page asks, in the words the viewer uses, and is handed that frame.
    # The engine was not asked twice for it, and exactly one more is asked for.
    asks = "/state?painted=1&world=11&finished=0&frame=0&viewer=watch&have=11:1:0:0&think=0"
    second = read(asks)
    assert second["turn"] == 2 and second["stepped"] is True, second
    assert second["asked"] == "/state?have=11:1:0:0&think=0", second
    assert report() == {"hits": 1, "misses": 0}, report()
    assert settle(2)[1] == "/state?have=11:2:0:1&think=5", steps()

    # A read that names no frame — the globe's geometry — and the heartbeat
    # that restates the pause the page already has leave it standing.
    read("/state?planet=1&viewer=watch")
    post("/spectator-status", "{paused:false}")
    third = read("/state?painted=2&viewer=watch&have=11:2:0:1&think=5")
    assert third["turn"] == 3 and third["asked"] == "/state?have=11:2:0:1&think=5", third
    assert report() == {"hits": 2, "misses": 0}, report()
    settle(3)

    # A pause changes what a state says, so the frame asked for before it is
    # not shown after it. The page's request goes to the engine as written and
    # is answered with the world as it stands: held, and already one frame on.
    post("/pace", "{paused:true}")
    asks = "/state?painted=3&viewer=watch&have=11:3:0:2&think=10"
    held = read(asks)
    assert held["asked"] == asks and held["paused"] is True, held
    assert held["turn"] == 4 and held["stepped"] is False, held
    assert report() == {"hits": 2, "misses": 1}, report()
    # Nothing is read ahead while the world is held.
    settle(4)

    # And the page's request for the turn after a held one is itself held, as
    # a socket server holds it: for a second, or until the engine is asked for
    # something that could change the answer, whichever is first. It was
    # answered every 150 ms and the page drew the same turn again each time.
    # (The stage's `performance.now` is a stand-in, so the wall clock times
    # it; `have=held` names no frame, so the counts above and below stand.)
    waiting = "/state?painted=3&viewer=watch&have=held&think=10"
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
    settle(4)

    # Resumed, the page asks for the next frame and the read-ahead resumes.
    post("/pace", "{paused:false}")
    resumed = read("/state?painted=4&viewer=watch&have=11:4:0:3&think=15")
    assert resumed["turn"] == 5 and resumed["stepped"] is True, resumed
    assert settle(6)[-1] == "/state?have=11:5:0:4&think=20", steps()

    # A page that has not taken in the reasoning it was handed — the viewer
    # does that only when it repaints its side panel — names an older thought.
    # That is a miss once, and from then on the thought it names is the guess.
    # The world is already one frame past the page: the state the page holds
    # ended on the thought before this one, and the page names the one before
    # that.
    w = dev.evaluate("window.world")
    stale = w["cursor"] - 10
    asks = f"/state?painted=5&viewer=watch&have=11:5:0:4&think={stale}"
    lagging = read(asks)
    assert lagging["asked"] == asks and lagging["turn"] == 6, lagging
    assert report() == {"hits": 2, "misses": 2}, report()
    assert settle(8)[-1] == f"/state?have=11:6:0:5&think={stale}", steps()
    repeated = read(f"/state?painted=6&viewer=watch&have=11:6:0:5&think={stale}")
    assert repeated["turn"] == 7 and repeated["stepped"] is True, repeated
    assert report() == {"hits": 3, "misses": 2}, report()
    assert settle(9)[-1] == f"/state?have=11:7:0:6&think={stale}", steps()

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
    assert report() == {"hits": 3, "misses": 5}, report()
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


def stage_a_baked_opening(stage: pathlib.Path) -> None:
    """A copy of the harness whose shim carries a bank of one baked opening,
    as `bake_openings.mjs` leaves a published lane."""
    shim = (stage / "shim.js").read_text(encoding="utf-8")
    placeholder = "const OPENING_BANK = null;"
    assert shim.count(placeholder) == 1, "shim.js lost the bank placeholder bake_openings.mjs fills"
    bank = {"settings": {"ms": 0, "between_game_countdown_ms": 5000}, "engine_pace": 500,
            "seeds": {str(BAKED_SEED): "0123456789abcdef"}}
    (stage / "shim-baked.js").write_text(
        shim.replace(placeholder, f"const OPENING_BANK = {json.dumps(bank)};"), encoding="utf-8")
    openings = stage / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    opening = {"state": {"seed": BAKED_SEED, "turn": 1, "baked": "opening"},
               "rules": {"baked": "rules"}, "gene_program": {"baked": "genes"}}
    (openings / f"{BAKED_SEED}.json.gz").write_bytes(gzip.compress(json.dumps(opening).encode()))
    (stage / "baked.html").write_text(
        HARNESS.replace('<script src="shim.js">', '<script src="shim-baked.js">'), encoding="utf-8")


def engine_note(dev) -> dict | None:
    """The note over a world drawn ahead of its engine, or `None` when there
    is none: how far its middle is from the window's, its words and their
    size, how much of its bar is filled, and what it says of a recording."""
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
        more: note.querySelector('.civvis-engine-more').textContent,
      };
    })()""")


def check_a_first_visit_draws_a_baked_opening(dev, port: int) -> None:
    """While the engine is still on its way, a first visit's opening reads are
    answered from the baked bank, on the bank's seed, and the engine is asked
    them all the same; once this browser holds the engine, it is not."""
    dev.evaluate(
        "['civvis-watch-pace', 'civvis-between-game-countdown', 'civvis-engine-seen']"
        ".forEach((key) => localStorage.removeItem(key)), true"
    )
    dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/baked.html?site=1&cold=1&visit=baked"})
    deadline = time.time() + 15
    while time.time() < deadline:
        try:
            if dev.evaluate("location.href.includes('visit=baked') && !!window.__civvisBeta"):
                break
        except Exception:
            pass
        time.sleep(0.1)
    opening = dev.evaluate("fetch('/state?painted=&viewer=x&think=0&planet=1').then(r => r.json())")
    assert opening.get("baked") == "opening", opening
    assert dev.evaluate("fetch('/rules').then(r => r.json())") == {"baked": "rules"}
    # The page is told that the world's file was on its way, and when it is
    # in: what it would ask for at the file's own priority waits for this
    # (`FIRST_FRAME_SHEETS` in web/assets/app.js).
    assert dev.evaluate("window.CIVVIS_WORLD_FILE.then((told) => told === undefined ? 'in' : 'told')") == "in"
    assert dev.evaluate("fetch('/gene-program').then(r => r.json())") == {"baked": "genes"}
    calls = dev.evaluate("window.workerCalls")
    assert "/state?painted=&viewer=x&think=0&planet=1" in calls and "/rules" in calls, calls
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
    assert max(abs(off) for off in note["off"]) <= 1 and note["size"] >= 20 and note["more"] == "", note
    # This build's manifest does not say how large its engine is, so the note
    # counts what has arrived and its bar stays empty (the recording's check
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


#: The world whose first turns are staged as a recording, and how many.
#: The world a simulator page of its own opens on, baked: the AI Debugger's,
#: and the one request that page posts when its link names nothing else.
MODE_SEED = 454545
MODE_REQUEST = '{"spectate":false,"map_topology":"flat","force":true}'


def stage_a_modes_baked_world(stage: pathlib.Path) -> None:
    """A copy of the harness whose shim's bank holds the AI Debugger's world,
    as `bake_openings.mjs` leaves it: named by the request that makes it."""
    shim = (stage / "shim.js").read_text(encoding="utf-8")
    bank = {"settings": {"ms": 0, "between_game_countdown_ms": 5000}, "engine_pace": 500, "seeds": {},
            "modes": {"play": {"preset": MODE_REQUEST, "at": "0a1b2c3d4e5f-",
                               "seeds": {str(MODE_SEED): "0123456789abcdef"}}}}
    (stage / "shim-mode.js").write_text(
        shim.replace("const OPENING_BANK = null;", f"const OPENING_BANK = {json.dumps(bank)};"), encoding="utf-8")
    openings = stage / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    opening = {"state": {"seed": MODE_SEED, "turn": 1, "spectate": False, "baked": "mode"},
               "rules": {"baked": "rules"}, "gene_program": {"baked": "genes"}}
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
        dev.evaluate(
            "['civvis-watch-pace', 'civvis-between-game-countdown', 'civvis-engine-seen']"
            ".forEach((key) => localStorage.removeItem(key)), true"
        )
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

    visit("mode=play", "mode")
    opening = dev.evaluate(read)
    assert opening and opening.get("baked") == "mode", opening
    assert dev.evaluate("fetch('/rules').then(r => r.json())") == {"baked": "rules"}
    # Nothing has answered yet, and the engine has been asked all of it, the
    # world first.
    assert not dev.evaluate("window.__civvisBeta.ready")
    bodies = dev.evaluate("window.workerBodies")
    assert bodies[0] == ["/new", MODE_REQUEST], bodies[:3]
    asked = [path for path, _ in bodies]
    assert asked[1] == "/pace" and "/state?painted=&viewer=x&think=0&planet=1" in asked and "/rules" in asked, asked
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


RECORDED_SEED = 434343
RECORDED_TURNS = 4
#: Frames in the longer recording (`turns-long.html`): enough of them for a
#: hold that grows a quarter at a time to reach the slowest pace.
RECORDED_LONG = 12


def recorded_frame(turn: int) -> dict:
    """The harness engine's answer for the frame that follows turn `turn` of
    the baked world, asked for as the read-ahead asks (`readAhead`, shim.js)."""
    have, think = f"{RECORDED_SEED}:{turn}:0:{turn - 1}", str(5 * (turn - 1))
    return {
        "seed": RECORDED_SEED, "turn": turn + 1, "frame_sequence": turn, "spectate": True,
        "paused": False, "pace": 0, "winner": None, "finished": False,
        "frame_budget_ms": 0, "stepped": True, "asked": f"/state?have={have}&think={think}",
        "ai_reasoning": {"cursor": 5 * turn, "thoughts": []},
    }


def stage_recorded_turns(stage: pathlib.Path) -> None:
    """A copy of the harness as a lane with a recording leaves it: a bank of
    one baked world that is a watched one at the site's pace, the file of its
    first turns as `bake_openings.mjs` writes one (the first frame whole, each
    one after as what changed), and an engine that plays that same world.
    `turns-wrong.html` is the same with a recording that is not that engine's:
    the same frames by number, each after the first with something in it the
    engine does not say. `turns-long.html` is the first with more frames."""
    shim = (stage / "shim.js").read_text(encoding="utf-8")
    placeholder = "const OPENING_BANK = null;"
    assert shim.count(placeholder) == 1, "shim.js lost the bank placeholder bake_openings.mjs fills"
    openings = stage / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    opening = {
        "state": {"seed": RECORDED_SEED, "turn": 1, "frame_sequence": 0, "spectate": True, "paused": False,
                  "pace": 0, "winner": None, "finished": False, "frame_budget_ms": 0,
                  "ai_reasoning": {"cursor": 0, "thoughts": []}},
        "rules": {"baked": "rules"}, "gene_program": {"baked": "genes"}}
    harness = HARNESS.replace("seed: 11,", f"seed: {RECORDED_SEED},").replace("have=11:", f"have={RECORDED_SEED}:")
    assert harness.count(str(RECORDED_SEED)) == 2, "the harness no longer names its world's seed where this reads it"
    for at, (name, wrong, count) in enumerate((
            ("turns", False, RECORDED_TURNS), ("turns-wrong", True, RECORDED_TURNS),
            ("turns-long", False, RECORDED_LONG))):
        # The bank's seed is the address of its files. The world in them,
        # and the harness engine's, is the same in every staging.
        seed_file = RECORDED_SEED + at
        frames = []
        for turn in range(1, count + 1):
            frame = recorded_frame(turn)
            entry = {"have": frame["asked"].split("have=")[1].split("&")[0],
                     "think": frame["asked"].split("think=")[1]}
            if turn == 1:
                entry["frame"] = frame
            else:
                entry["patch"] = {"k": {
                    "turn": {"$": frame["turn"]}, "frame_sequence": {"$": frame["frame_sequence"]},
                    "asked": {"$": frame["asked"]},
                    "ai_reasoning": {"k": {"cursor": {"$": frame["ai_reasoning"]["cursor"]}}},
                    **({"units": {"$": [turn]}} if wrong else {})}}
            frames.append(entry)
        (openings / f"{seed_file}.json.gz").write_bytes(gzip.compress(json.dumps(opening).encode()))
        (openings / f"{seed_file}.turns.json.gz").write_bytes(gzip.compress(json.dumps({"frames": frames}).encode()))
        bank = {"settings": {"ms": 0, "between_game_countdown_ms": 5000}, "engine_pace": 500,
                "seeds": {str(seed_file): "0123456789abcdef"}, "turns": {str(seed_file): "fedcba9876543210"}}
        (stage / f"shim-{name}.js").write_text(
            shim.replace(placeholder, f"const OPENING_BANK = {json.dumps(bank)};"), encoding="utf-8")
        (stage / f"{name}.html").write_text(
            harness.replace('<script src="shim.js">', f'<script src="shim-{name}.js">'), encoding="utf-8")


def check_a_first_visits_opening_turns_play_from_the_recording(dev, port: int, build: pathlib.Path) -> None:
    """While the engine is on its way the watching loop's first requests are
    answered from the build's recording, paced, with the stopwatch running
    from the first of them; the engine is asked every one all the same, its
    answers for the frames already shown are held against them when it
    arrives, and the first it answers before the recording is where it takes
    over. A pause ends the recording, and so does a request it did not hold."""

    def open_page(name: str, visit: str, more: str = "", world: bool = True) -> None:
        """A first visit to the staging `name`, its engine not yet in, and
        (`world`) the page handed its world from the bank. `more` is more of
        the address: what the harness is to do with a file (`hold`, `lose`)."""
        dev.evaluate(
            "['civvis-watch-pace', 'civvis-between-game-countdown', 'civvis-engine-seen']"
            ".forEach((key) => localStorage.removeItem(key)), true")
        dev.call("Page.navigate", {
            "url": f"http://127.0.0.1:{port}/{name}.html?site=1&cold=1&played=check&visit={visit}{more}"})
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
        assert opening.get("turn") == 1 and opening.get("seed") == RECORDED_SEED, opening

    def next_frame(turn: int, wait_ms: int = 3000):
        """The watching loop's request for the frame after `turn`, as the
        viewer writes it; `None` if nothing has answered it in time. The page
        is handed the object itself, and writes on it as a viewer may."""
        think = 5 * (turn - 1)
        return dev.evaluate(
            f"Promise.race([fetch('/state?painted={turn}&world={RECORDED_SEED}&finished=0&frame={turn - 1}"
            f"&viewer=watch&have={RECORDED_SEED}:{turn}:0:{turn - 1}&think={think}').then(r => r.json())"
            ".then((frame) => { const read = JSON.parse(JSON.stringify(frame)); "
            "frame.turn = -1; frame.ai_reasoning.thoughts.push('written by the page'); return read; }), "
            f"new Promise((resolve) => setTimeout(() => resolve(null), {wait_ms}))])")

    played = lambda: dev.evaluate("JSON.stringify(window.__civvisBeta.played)")

    # --- the whole recording, the engine arriving after it
    open_page("turns", "recorded")
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is True
    # The recording was asked for with the world: after the world's own file
    # and at low priority, so the first frame waits on none of it, and
    # before the engine's thread was asked for anything, which is when the
    # engine's download begins. A server sends what it was asked for first,
    # and megabytes of engine asked for ahead of the recording are ahead of
    # the first move. It is asked for once. (The engine's thread is asked
    # once the recording's bytes are in, which is a moment after the page
    # has its world.)
    deadline = time.time() + 5
    while time.time() < deadline and not dev.evaluate("window.workerCalls.length"):
        time.sleep(0.05)
    order = dev.evaluate("window.askedInOrder")
    world_at = order.index(f"file {RECORDED_SEED}.json.gz high")
    recording_at = order.index(f"file {RECORDED_SEED}.turns.json.gz low")
    engine_at = next((at for at, what in enumerate(order) if what.startswith("engine ")), None)
    assert engine_at is not None, f"the recording is in and the engine is not asked for: {order}"
    assert world_at < recording_at < engine_at, order
    began = time.time()
    first = next_frame(1)
    assert first and first["turn"] == 2 and first["asked"] == f"/state?have={RECORDED_SEED}:1:0:0&think=0", first
    asked_by_the_first_move = dev.evaluate("window.workerCalls")
    # The world is being played, from here: the stopwatch is let go once.
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is False
    assert dev.evaluate("window.engineReadySeen") == [False]
    assert not dev.evaluate("window.__civvisBeta.ready")
    # Played from a recording, though: its engine is still loading, and the
    # world holds still for that.
    assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is True
    for turn in range(2, RECORDED_TURNS + 1):
        frame = next_frame(turn)
        assert frame and frame["turn"] == turn + 1, (turn, frame)
        # Made from the frame before as the engine answered it, whatever the
        # page has written on its own copy since.
        assert frame["ai_reasoning"] == {"cursor": 5 * turn, "thoughts": []}, frame
    # Held to a pace: three frames after the first, a quarter of a second
    # apart while the engine's download has said nothing of its rate.
    took = time.time() - began
    assert took >= 0.6, f"{RECORDED_TURNS} recorded frames were handed over in {took:.2f} s"
    assert json.loads(played()) == {"frames": RECORDED_TURNS, "turns": RECORDED_TURNS, "checked": 0, "differed": 0}
    # The engine was asked every one of them, in order, and nothing else of
    # the world.
    asked = [call for call in dev.evaluate("window.workerCalls") if "have=" in call]
    assert asked == [recorded_frame(turn)["asked"] for turn in range(1, RECORDED_TURNS + 1)] + [
        f"/state?have={RECORDED_SEED}:{RECORDED_TURNS + 1}:0:{RECORDED_TURNS}&think={5 * RECORDED_TURNS}"], asked
    # The recording is over and the engine is not in: the next frame waits.
    assert next_frame(RECORDED_TURNS + 1, wait_ms=700) is None
    # The note at the centre of the screen says whose turns those were.
    deadline = time.time() + 5
    while time.time() < deadline and not engine_note(dev):
        time.sleep(0.1)
    note = engine_note(dev)
    assert note and note["more"] == "First turns from a recording", note
    assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is True
    dev.evaluate("window.releaseRuntime(), true")
    deadline = time.time() + 10
    while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
        time.sleep(0.1)
    assert dev.evaluate("window.CIVVIS_ENGINE_LOADING") is False
    assert engine_note(dev) is None, engine_note(dev)
    after = next_frame(RECORDED_TURNS + 2)
    assert after and after["turn"] == RECORDED_TURNS + 3, after
    # Every frame it had been shown is the frame the engine then played.
    assert json.loads(played()) == {
        "frames": RECORDED_TURNS, "turns": RECORDED_TURNS, "checked": RECORDED_TURNS, "differed": 0}, played()
    assert dev.evaluate("window.engineReadySeen") == [False]
    order = dev.evaluate("window.askedInOrder")
    assert [what for what in order if ".turns.json.gz" in what] == [f"file {RECORDED_SEED}.turns.json.gz low"], order

    # --- the engine is asked for once the recording is in. Its thread is
    # asked nothing before, which is what begins its download: megabytes
    # asked for while the recording is on the line are sent along with it,
    # a piece of each in turn over HTTP/3, and the first move waits for half
    # of what the line can carry. What the page asked meanwhile is put to the
    # thread then, in the order it was asked.
    calls = lambda: dev.evaluate("window.workerCalls")

    def asked_within(seconds: float) -> list:
        """What the engine's thread has been asked, once it has been asked
        anything or `seconds` have gone by."""
        deadline = time.time() + seconds
        while time.time() < deadline and not calls():
            time.sleep(0.05)
        return calls()

    open_page("turns", "held", more="&hold=.turns.json.gz")
    assert dev.evaluate("window.workers.length") == 1
    assert asked_within(0.5) == [], f"the engine was asked for ahead of the recording: {calls()}"
    dev.evaluate("window.releaseFiles(), true")
    assert next_frame(1)["turn"] == 2
    held = calls()
    same = min(len(held), len(asked_by_the_first_move))
    assert same >= 3 and held[:same] == asked_by_the_first_move[:same], (held, asked_by_the_first_move)
    dev.evaluate("window.releaseRuntime(), true")

    # A recording that is not coming is not waited for: one that failed, and
    # one whose world's own file failed, which leaves the engine the world to
    # make.
    open_page("turns", "lost", more="&lose=.turns.json.gz")
    assert asked_within(3)[:1] == ["/runtime"], calls()
    dev.evaluate("window.releaseRuntime(), true")
    open_page("turns", "worldless", more=f"&hold=.turns.json.gz&lose={RECORDED_SEED}.json.gz", world=False)
    assert asked_within(3)[:1] == ["/runtime"], calls()
    dev.evaluate("window.releaseRuntime(), true")

    # And a recording that is slow to come is waited for only so long after
    # its world's file is in: the engine is asked for then, and the
    # recording still plays the turns it has when it arrives ahead of it.
    shim = (pathlib.Path(__file__).resolve().parent / "shim.js").read_text(encoding="utf-8")
    waits = int(re.search(r"const ENGINE_WAITS_MS = (\d+);", shim).group(1)) / 1000
    opened = time.time()
    open_page("turns", "late", more="&hold=.turns.json.gz")
    assert asked_within(waits + 3)[:1] == ["/runtime"], f"{time.time() - opened:.1f} s in the engine is not asked for"
    took = time.time() - opened
    assert took >= waits - 0.2, f"the engine was asked for {took:.1f} s in, its recording still to come"
    dev.evaluate("window.releaseFiles(), true")
    assert next_frame(1)["turn"] == 2
    dev.evaluate("window.releaseRuntime(), true")

    # --- the engine arriving in the middle of it
    open_page("turns", "overtaken")
    assert next_frame(1)["turn"] == 2
    # Let go as the page is handed the second frame, so its answer to the
    # third request is in long before the recording's is due.
    second = dev.evaluate(
        f"fetch('/state?painted=2&world={RECORDED_SEED}&finished=0&frame=1&viewer=watch"
        f"&have={RECORDED_SEED}:2:0:1&think=5').then(r => r.json())"
        ".then((frame) => (window.releaseRuntime(), frame))")
    assert second["turn"] == 3, second
    third = next_frame(3)
    assert third and third["turn"] == 4, third
    for turn in range(4, RECORDED_TURNS + 3):
        frame = next_frame(turn)
        assert frame and frame["turn"] == turn + 1, (turn, frame)
    assert json.loads(played()) == {"frames": RECORDED_TURNS, "turns": 2, "checked": 2, "differed": 0}, played()

    # --- held to the engine's arrival. Its download says how fast it is
    # coming, and the frames left are spread over the wait, none held longer
    # than the slowest pace. The page has to know how large the engine is,
    # which the build's manifest says.
    manifest = build.read_text(encoding="utf-8")
    build.write_text(BUILD_MANIFEST, encoding="utf-8")

    def arriving(first: int, then: int) -> None:
        """The engine's download reports `first` bytes in and, half a second
        later by the page's clock (the harness's stand-in), `then`, to a page
        that knows how large the engine is."""
        dev.evaluate("fetch('build.json').then((r) => r.json())"
                     ".then(() => new Promise((done) => setTimeout(done, 50)))")
        dev.evaluate(f"window.fakeNow = 1000, window.engineLoads({first}), true")
        dev.evaluate(f"window.fakeNow = 1500, window.engineLoads({then}), true")

    def every(wanted: int) -> int:
        """What the next recorded frame is held for, read once it is `wanted`
        (it is decided as the frame before it is handed over)."""
        deadline = time.time() + 2
        held = None
        while time.time() < deadline and held != wanted:
            held = dev.evaluate("window.__civvisBeta.playedEvery")
            time.sleep(0.05)
        return held

    open_page("turns-long", "slow")
    # 200 KB a second of a 7 MB engine is 36 s to come, more than the frames
    # left can cover: they are held the slowest pace there is, which the
    # hold reaches a quarter at a time from what a download that has said
    # nothing is given. One report of a slow line, such as the first of any
    # download, or a second in which a dropped packet held back what came
    # after it, costs a sixteenth of a second and not a second.
    arriving(100_000, 200_000)
    assert next_frame(1)["turn"] == 2
    assert every(313) == 313, every(313)
    began = time.time()
    assert next_frame(2)["turn"] == 3
    took = time.time() - began
    assert 0.25 <= took < 0.7, f"a frame held for 0.31 s was handed over after {took:.2f} s"
    climb = (391, 488, 610, 763, 954, 1192, 1490, 1863, 2328, 2400)
    assert len(climb) == RECORDED_LONG - 2
    for turn, held in enumerate(climb, start=3):
        assert every(held) == held, (turn, every(held))
        began = time.time()
        assert next_frame(turn)["turn"] == turn + 1
    took = time.time() - began
    assert took >= 1.9, f"a frame held for 2.4 s was handed over after {took:.2f} s"
    # The page knows how large this engine is: the note says how much of it
    # has arrived, and its bar is filled that far.
    note = engine_note(dev)
    assert note and note["words"] == "Loading the game engine · 2%", note
    assert abs(float(note["filled"].rstrip("%")) - 100 * 200_000 / 7_340_032) < 0.01, note
    dev.evaluate("window.releaseRuntime(), true")

    # A line that has gone quiet is a slower line with every moment. 4 MB in
    # half a second with 2.8 MB to come is 350 ms away, and with the 160 ms
    # the engine takes to play four turns again that is 170 ms for each of
    # the three frames left. Three seconds later with nothing more arrived,
    # the same 4 MB took 3.5 s: 2450 ms to come, and the two frames left
    # want the slowest pace, which they are given a quarter at a time: 313 ms,
    # then 391. At the rate of the last report they would have been held
    # 255 ms.
    open_page("turns", "quiet")
    arriving(540_032, 4_540_032)
    assert next_frame(1)["turn"] == 2
    assert every(170) == 170, every(170)
    dev.evaluate("window.fakeNow = 4500, true")
    assert next_frame(2)["turn"] == 3
    assert every(313) == 313, f"three quiet seconds on, the next frame is held {every(313)} ms"
    assert next_frame(3)["turn"] == 4
    assert every(391) == 391, f"and the one after it {every(391)} ms"
    dev.evaluate("window.releaseRuntime(), true")
    build.write_text(manifest, encoding="utf-8")

    # --- a pause ends it: what the engine would answer is no longer known
    open_page("turns", "paused")
    assert next_frame(1)["turn"] == 2
    dev.evaluate("fetch('/pace', {method: 'POST', body: JSON.stringify({paused: true})}), true")
    time.sleep(0.2)
    dev.evaluate("fetch('/pace', {method: 'POST', body: JSON.stringify({paused: false})}), true")
    time.sleep(0.2)
    assert next_frame(2, wait_ms=900) is None
    assert json.loads(played())["turns"] == 1
    dev.evaluate("window.releaseRuntime(), true")

    # --- and so does a request the recording does not hold (a page that has
    # not taken the last frame's reasoning in names an older thought)
    open_page("turns", "unrecorded")
    assert next_frame(1)["turn"] == 2
    stale = dev.evaluate(
        f"Promise.race([fetch('/state?painted=2&world={RECORDED_SEED}&finished=0&frame=1&viewer=watch"
        f"&have={RECORDED_SEED}:2:0:1&think=0').then(r => r.json()), "
        "new Promise((resolve) => setTimeout(() => resolve(null), 900))])")
    assert stale is None, stale
    assert json.loads(played())["turns"] == 1
    dev.evaluate("window.releaseRuntime(), true")

    # --- a recording that is not this engine's world is found out
    open_page("turns-wrong", "wrong")
    for turn in range(1, RECORDED_TURNS + 1):
        assert next_frame(turn)["turn"] == turn + 1
    dev.evaluate("window.releaseRuntime(), true")
    deadline = time.time() + 10
    while time.time() < deadline and json.loads(played())["checked"] < RECORDED_TURNS:
        time.sleep(0.1)
    assert json.loads(played()) == {
        "frames": RECORDED_TURNS, "turns": RECORDED_TURNS, "checked": RECORDED_TURNS,
        "differed": RECORDED_TURNS - 1}, played()


#: The one request CIVVIS: Three Fronts posts when its link names nothing
#: else, and the name its world's files go by in a bank.
EYES_REQUEST = (
    '{"spectate":true,"num_players":4,"map_script":"pangaea","map_topology":"planet","rival_strategy":"siege",'
    '"victory_conditions":{"science":false,"culture":false,"religious":false,"diplomatic":false,'
    '"domination":true,"score":true},"force":true}')
EYES_AT = "0e1f2a3b4c5d-"


def stage_a_watched_pages_recording(stage: pathlib.Path) -> None:
    """A copy of the harness as a lane leaves a page that watches its world
    as its first civilization sees it (`eyes.html`): its bank holds that
    page's world, baked through that civilization's eyes, and the world's
    first turns, as `bake_openings.mjs` writes them. The engine plays the
    world `stage_recorded_turns` stages."""
    shim = (stage / "shim.js").read_text(encoding="utf-8")
    openings = stage / "assets" / "openings"
    openings.mkdir(parents=True, exist_ok=True)
    opening = {
        "state": {"seed": RECORDED_SEED, "turn": 1, "frame_sequence": 0, "spectate": True, "paused": False,
                  "pace": 0, "winner": None, "finished": False, "frame_budget_ms": 0, "view_player": 0,
                  "ai_reasoning": {"cursor": 0, "thoughts": []}},
        "rules": {"baked": "rules"}, "gene_program": {"baked": "genes"}}
    frames = []
    for turn in range(1, RECORDED_TURNS + 1):
        frame = recorded_frame(turn)
        frames.append({"have": frame["asked"].split("have=")[1].split("&")[0],
                       "think": frame["asked"].split("think=")[1], "frame": frame})
    (openings / f"{EYES_AT}{RECORDED_SEED}.json.gz").write_bytes(gzip.compress(json.dumps(opening).encode()))
    (openings / f"{EYES_AT}{RECORDED_SEED}.turns.json.gz").write_bytes(
        gzip.compress(json.dumps({"frames": frames}).encode()))
    bank = {"settings": {"ms": 0, "between_game_countdown_ms": 5000}, "engine_pace": 500, "seeds": {},
            "modes": {"fronts": {"preset": EYES_REQUEST, "at": EYES_AT, "view": 0,
                                 "seeds": {str(RECORDED_SEED): "0123456789abcdef"},
                                 "turns": {str(RECORDED_SEED): "fedcba9876543210"}}}}
    (stage / "shim-eyes.js").write_text(
        shim.replace("const OPENING_BANK = null;", f"const OPENING_BANK = {json.dumps(bank)};"), encoding="utf-8")
    harness = HARNESS.replace("seed: 11,", f"seed: {RECORDED_SEED},").replace("have=11:", f"have={RECORDED_SEED}:")
    (stage / "eyes.html").write_text(
        harness.replace('<script src="shim.js">', '<script src="shim-eyes.js">'), encoding="utf-8")


def check_a_watched_page_plays_its_recording(dev, port: int) -> None:
    """CIVVIS: Three Fronts watches its world as its first civilization sees
    it. The world it draws from the bank is that view, the engine is told
    whose eyes straight after the request that makes the world and before
    any read of the page's, and the world's first turns play from the
    build's recording while the engine is on its way, as the stock world's
    do. A page that plays, or watches from above, is told nothing of eyes
    (`check_a_mode_page_draws_its_baked_world`: its second request is the
    opening settings)."""
    dev.evaluate(
        "['civvis-watch-pace', 'civvis-between-game-countdown', 'civvis-engine-seen']"
        ".forEach((key) => localStorage.removeItem(key)), true")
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
    assert opening.get("seed") == RECORDED_SEED and opening.get("turn") == 1 and opening.get("view_player") == 0, opening
    # The recording is asked for with the world and by that world's name, and
    # the engine once its bytes are in: the world first, then whose eyes.
    deadline = time.time() + 5
    while time.time() < deadline and len(dev.evaluate("window.workerBodies")) < 2:
        time.sleep(0.05)
    order = dev.evaluate("window.askedInOrder")
    world_at = order.index(f"file {EYES_AT}{RECORDED_SEED}.json.gz high")
    recording_at = order.index(f"file {EYES_AT}{RECORDED_SEED}.turns.json.gz low")
    engine_at = next((at for at, what in enumerate(order) if what.startswith("engine ")), None)
    assert engine_at is not None and world_at < recording_at < engine_at, order
    bodies = dev.evaluate("window.workerBodies")
    assert bodies[0] == ["/new", EYES_REQUEST] and bodies[1] == ["/view", '{"player":0}'], bodies[:3]
    assert [path for path, _ in bodies].count("/view") == 1, bodies

    def next_frame(turn: int, wait_ms: int = 3000):
        return dev.evaluate(
            f"Promise.race([fetch('/state?painted={turn}&world={RECORDED_SEED}&finished=0&frame={turn - 1}"
            f"&viewer=watch&have={RECORDED_SEED}:{turn}:0:{turn - 1}&think={5 * (turn - 1)}').then(r => r.json()), "
            f"new Promise((resolve) => setTimeout(() => resolve(null), {wait_ms}))])")

    for turn in range(1, RECORDED_TURNS + 1):
        frame = next_frame(turn)
        assert frame and frame["turn"] == turn + 1, (turn, frame)
    assert not dev.evaluate("window.__civvisBeta.ready")
    assert dev.evaluate("window.CIVVIS_ENGINE_AWAITED") is False
    played = dev.evaluate("window.__civvisBeta.played")
    assert played == {"frames": RECORDED_TURNS, "turns": RECORDED_TURNS, "checked": 0, "differed": 0}, played
    # The engine arrives, has every turn that was shown to play again, and
    # played the same ones.
    dev.evaluate("window.releaseRuntime(), true")
    deadline = time.time() + 10
    while time.time() < deadline and not dev.evaluate("window.__civvisBeta.ready"):
        time.sleep(0.1)
    after = next_frame(RECORDED_TURNS + 1)
    assert after and after["turn"] == RECORDED_TURNS + 2, after
    played = dev.evaluate("window.__civvisBeta.played")
    assert played == {"frames": RECORDED_TURNS, "turns": RECORDED_TURNS, "checked": RECORDED_TURNS, "differed": 0}, played
    assert [path for path, _ in dev.evaluate("window.workerBodies")].count("/view") == 1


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
        dev.evaluate(
            "['civvis-watch-pace', 'civvis-between-game-countdown', 'civvis-engine-seen']"
            ".forEach((key) => localStorage.removeItem(key)), true")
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
    dev.evaluate("document.querySelector('link[rel=prefetch][as=fetch]').onload(), true")
    assert dev.evaluate("localStorage.getItem('civvis-engine-seen')") == ahead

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


class Quiet(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".js": "text/javascript",
    }

    def do_GET(self):
        if self.path.split("?")[0] == "/build.json":
            HOLD_BUILD.wait(timeout=30)
        super().do_GET()

    def log_message(self, fmt, *args):
        pass


def main() -> int:
    here = pathlib.Path(__file__).resolve().parent
    stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-shim-"))
    profile = fresh_profile("civvis-shim-profile-")
    shutil.copy(here / "shim.js", stage / "shim.js")
    (stage / "index.html").write_text(HARNESS, encoding="utf-8")
    build = stage / "build.json"
    build.write_text(BUILD_MANIFEST, encoding="utf-8")

    # ⚠ The failure message runs in the same change that adds it. A diagnostic
    # nobody has exercised is a guess, and this one only ever prints on a
    # machine having a bad day — the worst time to discover it is wrong.
    check_stderr_tail(stage)
    check_opening_settings_match_the_viewer(here)
    stage_a_baked_opening(stage)
    stage_a_modes_baked_world(stage)
    stage_recorded_turns(stage)
    stage_a_watched_pages_recording(stage)
    stage_engine_differences(stage)

    port = free_port()
    # One thread a request: a held build.json must not hold everything else.
    socketserver.ThreadingTCPServer.daemon_threads = True
    server = socketserver.ThreadingTCPServer(
        ("127.0.0.1", port), functools.partial(Quiet, directory=str(stage))
    )
    threading.Thread(target=server.serve_forever, daemon=True).start()
    debug_port = free_port()
    chrome_log_path = stage / "chrome-stderr.log"
    chrome_log = chrome_log_path.open("wb")
    chrome = subprocess.Popen(
        [
            find_chrome(),
            "--headless=new",
            f"--remote-debugging-port={debug_port}",
            f"--user-data-dir={profile}",
            "--no-first-run",
            "--disable-gpu",
            f"http://127.0.0.1:{port}/?slow=1&site=1",
        ],
        stdout=subprocess.DEVNULL,
        # ⚠ NOT DEVNULL. When Chrome fails to start — a missing shared
        # library, a sandbox refusal, a port already taken — the reason it
        # printed is the only thing that says which. Throwing it away left
        # `Chrome never offered a debuggable page` as the entire diagnosis of
        # an intermittent CI failure, which is a sentence nobody can act on.
        stderr=chrome_log,
    )
    tether(chrome)

    try:
        target = None
        # What the last attempt actually saw, so a failure can say which of
        # the three shapes it was: Chrome died, the endpoint never answered,
        # or it answered with pages that were not yet debuggable.
        last_error: str | None = "the debugging endpoint never answered"
        seen: list[str] = []
        deadline = time.time() + CHROME_READY_SECONDS
        while time.time() < deadline and not target:
            # A Chrome that has already exited is never going to offer a page,
            # and waiting the whole deadline to say so hides its exit code.
            if chrome.poll() is not None:
                last_error = f"chrome exited with status {chrome.returncode}"
                break
            try:
                pages = json.load(
                    urllib.request.urlopen(
                        f"http://127.0.0.1:{debug_port}/json", timeout=2
                    )
                )
                target = next(
                    (
                        page
                        for page in pages
                        if page.get("type") == "page"
                        and page.get("webSocketDebuggerUrl")
                    ),
                    None,
                )
                if not target:
                    seen = sorted({str(page.get("type")) for page in pages})
                    last_error = (
                        f"the endpoint answered with {len(pages)} target(s) "
                        f"({', '.join(seen) or 'none'}) and no debuggable page"
                    )
            except Exception as why:
                last_error = f"{type(why).__name__}: {why}"
            if not target:
                # Sleep on BOTH paths. The original slept only after an
                # exception, so an endpoint that answered without a page yet
                # was polled in a tight loop for the whole deadline.
                time.sleep(0.2)
        if not target:
            raise RuntimeError(
                "Chrome never offered a debuggable page within "
                f"{CHROME_READY_SECONDS}s: {last_error}."
                + chrome_stderr_tail(chrome_log_path)
            )

        dev = Devtools(target["webSocketDebuggerUrl"])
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
        assert dev.evaluate("localStorage.getItem('civvis-unit-tail-turns')") == "2"
        dev.evaluate("window.releaseRuntime(), true")
        deadline = time.time() + 10
        while time.time() < deadline and not dev.evaluate(
            "window.__civvisBeta && window.__civvisBeta.ready"
        ):
            time.sleep(0.1)
        # The notice fades for 450ms after `ready`, so wait for it to go rather
        # than sleeping 500ms and trusting a loaded runner to keep that margin.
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
            {"ms": 0, "between_game_countdown_ms": 5000}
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

        # One more turn can land while the count's last check is out on the
        # network. The world it answers for is live again, so it stays.
        dev.evaluate("window.statusFinished = false; window.fakeNow = 64000")
        kept = dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        calls = dev.evaluate("window.workerCalls")
        assert kept["seed"] == 7, kept
        assert "/status" in calls, calls
        assert calls.count("/next-game") == 2, calls
        dev.evaluate("window.statusFinished = true; window.fakeNow = 0")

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
        build.write_text('{"commit":"fresh"}\n', encoding="utf-8")
        dev.evaluate("fetch('/state?have=1').then(r => r.json())")
        dev.evaluate("window.fakeNow = 3200")
        try:
            dev.evaluate("fetch('/state?have=2').then(r => r.json())")
        except Exception:
            # Navigation may retire the inspected execution context before the
            # fetch promise reports back through DevTools.
            pass
        deadline = time.time() + 10
        current_url = ""
        while time.time() < deadline:
            pages = json.load(
                urllib.request.urlopen(
                    f"http://127.0.0.1:{debug_port}/json", timeout=2
                )
            )
            # The stage's own page: a browser may list another beside it (Edge
            # opens a sign-in page of its own in a fresh profile).
            current_url = next(
                (page.get("url", "") for page in pages if page.get("type") == "page"
                 and page.get("url", "").startswith(f"http://127.0.0.1:{port}/")),
                "",
            )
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
            {"ms": 1000, "between_game_countdown_ms": 5000}
        ], opening_settings(dev)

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
        assert opening_settings(dev) == [{"between_game_countdown_ms": 5000}], opening_settings(dev)
        time.sleep(0.3)
        calls = dev.evaluate("window.workerCalls")
        assert calls[0] == "/new", calls
        assert not [path for path in calls if "have=11:" in path], calls
        check_a_first_visit_draws_a_baked_opening(dev, port)
        check_a_mode_page_draws_its_baked_world(dev, port)
        check_a_first_visits_opening_turns_play_from_the_recording(dev, port, build)
        check_a_watched_page_plays_its_recording(dev, port)
        check_a_browser_holding_an_older_engine_patches_it(dev, port)
        check_no_answer_waits_for_the_build_manifest(dev, port, build)
        check_a_split_pane_asks_its_hosts_engine(dev)
        print(
            "the WASM clock reads one frame ahead and never two, sends the viewer's "
            "opening settings first, honors selected holds, opens an installed "
            "successor build, draws a first visit's baked opening and a simulator page's own, and shows "
            "a watched world's first turns from the build's recording until the engine is level with them, "
            "on the stock page and on the page that watches through a civilization's eyes."
        )
        return 0
    finally:
        chrome.terminate()
        try:
            chrome.wait(timeout=5)
        except subprocess.TimeoutExpired:
            chrome.kill()
        # After the wait, so the tail read above sees everything Chrome wrote.
        chrome_log.close()
        server.shutdown()
        server.server_close()
        shutil.rmtree(stage, ignore_errors=True)
        shutil.rmtree(profile, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
