// CIVVIS in a page with nothing behind it.
//
// `web/index.html` talks to the engine over HTTP: it fetches `/state`, posts
// `/action`, asks `/rules` at boot. The published build keeps every one of
// those calls and removes the server, by answering them here — the engine is
// `civvis.wasm` in a worker, and `fetch` is intercepted before it reaches the
// network.
//
// The viewer is not modified to suit this. It is copied from the repository
// byte for byte apart from the asset paths a subdirectory forces, which is
// what keeps a published build honestly the same program as the one that runs
// on a desktop.
//
// Three things the socket server did are genuinely the page's job now and are
// done here rather than in the module:
//
//   * **The clock.** A spectated turn is paced in wall-clock milliseconds. The
//     module plays the turn; the wait that spaces turns out belongs on a
//     thread that is allowed to be idle.
//   * **The finale countdown.** The viewer-selected interval between a result
//     and the next world, counted where there is a clock to count with.
//   * **Saved games.** There is no disk. IndexedDB holds them, and the engine
//     only ever sees a save as an uploaded game.

(function () {
  "use strict";

  const UTF8_ENCODER = new TextEncoder();
  const UTF8_DECODER = new TextDecoder();

  const here = new URL(".", document.currentScript.src);
  const WASM_URL = new URL("civvis.wasm", here).href;
  const WORKER_URL = new URL("worker.js", here).href;
  const BUILD_URL = new URL("build.json", here);
  // What an engine's thread is started from. A published build carries
  // worker.js inside this file (beta/cache_bust.py writes it over the `null`),
  // and the thread starts from that copy, with nothing to fetch. Asked for
  // by its address it was the last file of the page to arrive: a browser
  // asks for a worker's script at its lowest priority, and a server that
  // honours priorities sends it after everything else it has been asked for,
  // the engine's megabytes included. So the thread began only once the
  // whole engine had come down (measured on civvis.ai, 2026-12-05: asked for
  // at 1.37 s, started at 2.22 s, 60 ms after the engine's last byte), the
  // engine was compiled after its download instead of during it, and the
  // page was told nothing of how the download was going until it was over.
  // A build without the copy (the desktop channel's tests, a page served
  // straight from the tree) starts it from the file as before.
  const WORKER_SOURCE = null;
  const ENGINE_SCRIPT = WORKER_SOURCE === null ? WORKER_URL
    : URL.createObjectURL(new Blob([WORKER_SOURCE], { type: "text/javascript" }));

  // The engine this browser holds, when this build's can be made from it.
  // The engine changes with nearly every build, and a visit after one
  // downloaded the new engine whole: 3.3 MB for a file that is mostly the one
  // the browser already has. A published build carries the differences from
  // the engines the site served before it (beta/engine_delta.mjs writes the
  // table over the `null`: an engine's version, the address of what turns it
  // into this build's), each about a fifteenth of the engine. Which engine
  // the browser holds is the address noted the last time one arrived whole
  // (`ENGINE_SEEN_KEY`); the engine's thread is told of it before its first
  // request and makes this build's engine from the two (`worker.js`, "an
  // engine, patched"), or downloads it as before if it cannot.
  const ENGINE_SEEN_KEY = "civvis-engine-seen";
  const ENGINE_DELTAS = null;
  // And the engine in parts, for a browser that holds none: a world plays when
  // most of the first is in, little more than a third of the download
  // (`worker.js`, "an engine in parts"; beta/engine_halves.mjs makes them and
  // writes their addresses, their sizes, the first's stage by stage, and how
  // far each goes over the `null`). A browser that has them all has the engine they are parts of,
  // noted beside the other key as `{whole, first, second, third, fourth, fifth}`:
  // the engine's address and the parts'. A build from before 2026-12-31 had
  // two, and those of that day three and four.
  const ENGINE_PARTS_KEY = "civvis-engine-parts";
  const ENGINE_HALVES = null;
  // For a browser that holds an older engine, by that one's version: the
  // difference that makes this build's first part of it, on which the world
  // plays as on the first of those, the one that makes the second, and the one
  // that brings all the rest (beta/engine_delta.mjs, over the `null`). The first
  // part is in stages, and `bytes` has a list for that; `versions` are of all
  // that is made of the older engine, stage by stage.
  const ENGINE_STARTS = null;
  // And for one whose engine is some days old, by the first sixteen digits of
  // its version: the difference to the first part alone, its version and its
  // stages' sizes. The other parts it takes as a first visit does.
  const ENGINE_FIRSTS = null;
  const partsNamed = (table) => [table.first, table.second, table.third, table.fourth, table.fifth].filter((url) => url !== undefined);
  const ENGINE_HELD = (() => {
    const kept = (key) => { try { return localStorage.getItem(key); } catch (_) { return null; } };
    let parts = null;
    try { parts = JSON.parse(kept(ENGINE_PARTS_KEY)); } catch (_) {}
    const said = parts && [parts.whole, parts.first, parts.second, ...partsNamed(parts)].every((url) => typeof url === "string");
    return { whole: kept(ENGINE_SEEN_KEY), parts: said ? parts : null };
  })();
  // This build's engine is in the browser's cache already, whole or in the
  // parts this build has it in: the same engine cut for other worlds is other
  // files.
  const ENGINE_CUT = ENGINE_HALVES && partsNamed(ENGINE_HALVES).map((part) => new URL(part, here).href);
  const ENGINE_IN_PARTS = Boolean(ENGINE_CUT && ENGINE_HELD.parts && ENGINE_HELD.whole !== WASM_URL &&
    [WASM_URL, ...ENGINE_CUT].join() === [ENGINE_HELD.parts.whole, ...partsNamed(ENGINE_HELD.parts)].join());
  const ENGINE_KEPT = ENGINE_HELD.whole === WASM_URL || ENGINE_IN_PARTS;
  // Another page of the site fetched those parts (`ENGINE_PREFETCH` in
  // beta/cache_bust.py), and the simulator has not been opened with them.
  const ENGINE_AHEAD = ENGINE_IN_PARTS && ENGINE_HELD.parts.ahead === true;
  // The version of an engine of this site's by its address, or "" if it or one
  // of the files it is `held` in is none.
  const engineVersion = (whole, held) => {
    try {
      const urls = [whole, ...[held].flat()].map((url) => new URL(url));
      if (urls.some((url) => url.origin !== window.location.origin) || !urls[0].pathname.endsWith("/civvis.wasm")) return "";
      return urls[0].searchParams.get("v") || "";
    } catch (_) {
      return "";
    }
  };
  const ENGINE_FROM = (() => {
    if (!ENGINE_DELTAS || ENGINE_KEPT) return null;
    const made = (whole, held) => {
      const version = engineVersion(whole, held);
      return Object.hasOwn(ENGINE_DELTAS, version) ? { held, delta: new URL(ENGINE_DELTAS[version], here).href } : null;
    };
    const { whole, parts } = ENGINE_HELD;
    return made(whole, whole) || (parts && made(parts.whole, partsNamed(parts)));
  })();
  const ENGINE_START = (() => {
    if (!ENGINE_FROM && !ENGINE_KEPT && ENGINE_FIRSTS && ENGINE_CUT) {
      const { whole, parts } = ENGINE_HELD;
      for (const [engine, held] of [[whole, whole], parts ? [parts.whole, partsNamed(parts)] : []]) {
        const older = engineVersion(engine, held).slice(0, 16);
        if (!older || !Object.hasOwn(ENGINE_FIRSTS.from, older)) continue;
        const [version, sizes] = ENGINE_FIRSTS.from[older];
        return { parts: [new URL(`assets/engine-deltas/${older}.first.bin.gz?v=${version}`, here).href, ...ENGINE_CUT.slice(1)],
          bytes: [sizes, ...ENGINE_HALVES.bytes.slice(1)], turns: ENGINE_HALVES.turns, cut: ENGINE_HALVES.cut,
          versions: ENGINE_FIRSTS.versions, first: true, held: false, from: held };
      }
    }
    if (!ENGINE_FROM || !ENGINE_STARTS) return null;
    const { turns, cut, versions, from } = ENGINE_STARTS;
    const held = Object.keys(from).find((version) => new URL(ENGINE_DELTAS[version], here).href === ENGINE_FROM.delta);
    return held ? { parts: from[held].parts.map((part) => new URL(part, here).href), bytes: from[held].bytes,
      turns, cut, versions, delta: ENGINE_FROM.delta, held: false, from: ENGINE_FROM.held } : null;
  })();

  // Everything the engine answers. A path not in here is a real file, such as
  // a strategic map sprite atlas, and goes to the network untouched.
  const ENGINE_ROUTES = new Set([
    "/state", "/status", "/runtime", "/rules", "/gene-program", "/pedia", "/save", "/saves",
    "/load", "/action", "/travel", "/step", "/autoplay", "/debug", "/play-on", "/seek", "/route", "/forecast", "/shop", "/city-focus", "/city-citizen", "/view", "/fog-honest", "/chaos",
    "/intel", "/spectator-status", "/next-game-settings", "/new",
    "/supervisor-new", "/pace", "/next-game", "/forks", "/autosearch",
    "/machine-metrics", "/civ6", "/civ6/start", "/policy-effects", "/reasoning", "/map-search-buildings",
    "/stat-sources",
    "/live-pause", "/live-new-game",
  ]);
  const LOCAL_DESKTOP_HOST = here.pathname.startsWith("/wasm/");
  // The page's front door is for the public site: the desktop app's local
  // channel was opened by someone who already chose what they are doing.
  window.CIVVIS_PUBLISHED_BUILD = !LOCAL_DESKTOP_HOST;

  // Seed public-site defaults before the viewer reads its preferences. An
  // explicit choice, including spin off or no trail, always wins on return.
  // The spin key is the viewer's `WORLD_SPIN_STORAGE_KEY`: only its button
  // and bar write there, never a drag of the map.
  function applyPublishedViewDefaults(storage) {
    for (const [key, value] of [
      ["civvis-world-spin-2", "1"],
      ["civvis-unit-tail-turns", "1"],
    ]) {
      if (storage.getItem(key) === null) storage.setItem(key, value);
    }
  }
  if (!LOCAL_DESKTOP_HOST) {
    try { applyPublishedViewDefaults(localStorage); } catch (_) {}
  }

  // Keep the browser build to the same four choices as the socket server.
  // It starts at ten seconds until the page posts its persisted preference.
  const FINALE_OPTIONS_MS = new Set([0, 3000, 5000, 10000]);
  let betweenGameCountdownMs = 10000;
  // Last civ standing left Always on: a result's count ends in the same world.
  let alwaysPlayOn = false;
  // A paused page asks for its next turn over and over, and every answer is
  // the turn it already has, which it draws again in full: map, chart,
  // standings and deck. On a socket that request is held until there is a
  // next turn. Here it is held (`pausedHold`) until the engine is asked for
  // something that could change the answer (anything `keepsReadAhead` does
  // not keep: the resume itself, a pace, a seat to watch as, a new game),
  // which lets it go at once, or for this long. It was 150 ms and nothing
  // let it go early: on a slow laptop that was four whole paints a second of
  // a world standing still and a third of the page's thread (2026-12-05),
  // and a fast one has time for six.
  const PAUSED_POLL_MS = 1000;
  const pausedWaits = new Set();
  // If Pause asked for no copy of the world, the next read still
  // owes the viewer that picture. Only the idle polls after it wait.
  let pausedPictureDue = false;
  // While the world is paused and untouched, every 1 s poll asks for the same
  // unchanged snapshot. Keep a clean copy so idle polls do not wake the worker
  // or serialize, transfer, decode, and JSON.parse ~450 KB every second.
  let pausedAnswer = null;
  function clonePausedAnswer(value) {
    if (!value || typeof value !== "object") return value;
    const copy = { ...value };
    if (value.map && typeof value.map === "object") copy.map = { ...value.map };
    return copy;
  }
  function pausedHold() {
    return new Promise((done) => {
      const letGo = () => { clearTimeout(timer); pausedWaits.delete(letGo); done(); };
      const timer = setTimeout(letGo, PAUSED_POLL_MS);
      pausedWaits.add(letGo);
    });
  }
  function endPausedHolds() {
    pausedPictureDue = false;
    pausedAnswer = null;
    for (const letGo of [...pausedWaits]) letGo();
  }

  const SAVE_PREFIX = "civvis.save.";
  const AUTOSAVE_NAME = "autosave";
  // The game the newest one took the autosave's place from (`writeSave`).
  const EARLIER_NAME = "earlier-game";
  // The furthest turn of the same game, when it was gone on with from before it.
  const LATER_NAME = "later-turn";

  // What a build check can read from outside the page.
  //
  // Worth stating plainly, because it is the one guarantee this architecture
  // gets for free: the engine plays a frame only for a request that names the
  // frame before it, and the viewer only issues that request after `render()`
  // has finished the previous turn. The read-ahead below asks for exactly one
  // frame early — the one the page is about to ask for — and never a second
  // until the page has taken the first, so frames still reach the page one at
  // a time and in order and none can be played past unseen. The
  // frame-per-turn contract is structural here rather than enforced by a
  // delivery gate. `turns` and `paints` should match.
  const report = (window.__civvisBeta = {
    ready: false,
    error: null,
    requests: 0,
    turns: 0,     // turns the engine played for this page
    paints: 0,    // next-turn requests, each one an acknowledged repaint
    aheadHits: 0,   // frames the page was handed from the read-ahead
    aheadMisses: 0, // read-ahead frames the page turned out not to ask for
    lastTurn: null,
    seenTurns: new Set(),
    fullMapFrames: 0,
    patchFrames: 0,
    fullMapTiles: 0,
    patchTiles: 0,
    fullMapBytes: 0,
    patchBytes: 0,
  });

  // The network as the page found it. Everything the engine does not answer
  // goes here untouched, and so do this file's own reads of the manifest.
  const networkFetch = window.fetch.bind(window);

  // ------------------------------------------------------------------ worker

  // One half of a split Sim debugger (`assets/app_debugger.js`). The page in
  // each half is this whole build again in a frame, but it starts no engine:
  // its requests go to the engine of the page that framed it, with the half's
  // name on each, and are answered there from a session kept for that half
  // (`src/server/panes.rs`). One engine holds every half, so a half can be
  // forked, copied and kept with all the turns behind it.
  // A half's name, from its address: `?pane#<name>` (`debugPaneAddress`, so
  // every half loads the viewer's one cached page), or `?pane=<name>`.
  function paneNamed(address) {
    const url = new URL(address, window.location.href);
    return url.searchParams.get("pane") ||
      (url.searchParams.has("pane") ? decodeURIComponent(url.hash.slice(1)) : "") || null;
  }
  const PANE = (() => {
    const pane = paneNamed(window.location.href);
    return pane && window.parent !== window ? pane : null;
  })();

  // Which of the simulator's pages this is (operator 2026-11-26: "maybe
  // change the url for this to be of the form: civvis.ai/edge-of-tomorrow.
  // the others can be civvis.ai/debugger and civvis.ai/doctor-strange"): the
  // address names it, or an old link's `mode=` does. The page's head script
  // reads the same (`CIVVIS_PAGE_MODE`, web/index.html), after this has run,
  // and beta/_worker.js serves the viewer at those addresses; the three hold
  // one table (`SIMULATOR_PAGES`).
  const SIMULATOR_PAGES = {debugger: "play", "doctor-strange": "strange", "doctor-strange-debugger": "strange", "edge-of-tomorrow": "tomorrow", moneyball: "moneyball", "three-fronts": "fronts", "at-worlds-end": "worldsend"};
  const PAGE_MODE = (() => {
    const page = window.location.pathname.replace(/\/(?:index\.html)?$/, "").split("/").pop();
    if (Object.hasOwn(SIMULATOR_PAGES, page)) return SIMULATOR_PAGES[page];
    const asked = (new URL(window.location.href).searchParams.get("mode") || "").trim().toLowerCase();
    return /^[a-z0-9_]+$/.test(asked) ? asked : null;
  })();

  // `let`: Doctor Strange's split closed onto a world with an engine of its
  // own makes that engine the page's (`adoptHome`).
  let worker = PANE === null ? new Worker(ENGINE_SCRIPT) : null;
  // Said before the engine is first asked for anything.
  if (worker && ENGINE_FROM) worker.postMessage({ engineFrom: ENGINE_FROM });
  // What this browser holds of this engine, or of the one that will be made into
  // it, read here for the engine's thread and handed over. In Safari what that
  // thread asks for waits for this one, which is about to draw a map (`handed`
  // in worker.js). Every browser on an iPhone is Safari in this. One that
  // cannot be read is said to be missing, and that thread sees for itself.
  const PAGE_READS = Boolean(worker) && !LOCAL_DESKTOP_HOST && /^Apple/.test(navigator.vendor || "");
  const ENGINE_FILES = !PAGE_READS ? []
    : ENGINE_IN_PARTS ? ENGINE_CUT
    : ENGINE_KEPT ? [WASM_URL]
    : [(ENGINE_START || { from: ENGINE_FROM && ENGINE_FROM.held }).from || []].flat();
  if (ENGINE_FILES.length) worker.postMessage({ engineFiles: ENGINE_FILES });
  for (const url of ENGINE_FILES) {
    networkFetch(url, { cache: "only-if-cached", mode: "same-origin" })
      .then((response) => response.ok ? response.arrayBuffer() : null)
      .catch(() => null)
      .then((bytes) => worker.postMessage({ engineFile: url, bytes }, bytes ? [bytes] : []));
  }
  const pending = new Map();
  let nextId = 1;

  const answered = (event) => {
    // How the engine's download goes (`worker.js`, "seen through"): only the
    // page's own engine is the one a visitor waits on.
    if (event.data && event.data.loading) {
      if (event.target === worker) engineLoading(event.data.loading);
      return;
    }
    const { id, ok, answer, error, meter } = event.data;
    if (meter && event.target && event.target !== window) meters.set(event.target, meter);
    const waiting = pending.get(id);
    if (!waiting) return;
    pending.delete(id);
    if (!ok) {
      // The page's own engine: a fork's or a world's belongs to who made it.
      if (event.data.stopped && worker && event.target === worker) engineStopped(error);
      waiting.reject(refusal(error, event.data.stopped));
      return;
    }
    if (waiting.raw) { waiting.resolve(answer); return; }
    const parsed = JSON.parse(UTF8_DECODER.decode(answer));
    // A fork's frames are not the page's: they are not what it is watching.
    if (!waiting.on && waiting.path.startsWith("/state")) {
      const bytes = answer.byteLength;
      if (Array.isArray(parsed?.map?.tiles)) {
        report.fullMapFrames++;
        report.fullMapTiles += parsed.map.tiles.length;
        report.fullMapBytes += bytes;
      } else if (Array.isArray(parsed?.map?.tiles_changed)) {
        report.patchFrames++;
        report.patchTiles += parsed.map.tiles_changed.length;
        report.patchBytes += bytes;
      }
    }
    waiting.resolve(parsed);
  };
  if (worker) {
    worker.onmessage = answered;
    worker.onerror = (event) => {
      for (const waiting of pending.values()) {
        waiting.reject(new Error(event.message || "the engine stopped"));
      }
      pending.clear();
    };
  }

  // The world this visit opens on. The engine is deterministic per seed and
  // imports nothing, so it has no way to vary on its own — without this every
  // visitor watches the same six civilizations play the same map for ever.
  // `?game=<n>` pins it, which is what makes a world worth showing shareable.
  // A first visit may trade it for one of the build's baked openings
  // (`baked`, below), which are random seeds too, drawn when the build was.
  // The build's baked openings: `null` until beta/bake_openings.mjs writes
  // `{settings, engine_pace, seeds: {<seed>: <content hash>},
  // modes: {<mode>: {preset, at, seeds: {…}}}}` here, a mode's world with
  // `view` as well on a page `modeEyes` names.
  const OPENING_BANK = null;
  let OPENING_SEED = (() => {
    const asked = Number(new URL(window.location.href).searchParams.get("game"));
    if (Number.isSafeInteger(asked) && asked > 0) return asked;
    return Math.floor(Math.random() * 0xffffffff) + 1;
  })();

  // The world a simulator page opens on by itself: who is at the keyboard,
  // and for some of them a map of their own. A link that names its own
  // players, map or shape still has those (`OPENING_PRESET`).
  // `bake_openings.mjs` runs these lines as they stand to learn the request
  // each page makes, and bakes the world it opens (`OPENING_BANK.modes`);
  // the markers are how it finds them.
  // <mode-worlds>
  function modeWorld(mode) {
    const payload = {};
    // Who is at the keyboard. The AI Debugger (`/debugger`, once `mode=play`)
    // seats the visitor in the first chair — a single-player game on the
    // settings the link names — and `mode=watch` leaves the world to its AIs.
    // Anything else leaves the stock setting standing, which is the spectated
    // exhibition. This is how the home page's "Play" quadrants differ from
    // its "Watch" ones.
    if (mode === "play") payload.spectate = false;
    else if (mode === "strange") payload.spectate = false;
    // Edge of Tomorrow is a played game too: the same seat, with a jump back.
    else if (mode === "tomorrow") payload.spectate = false;
    // And so is CIVVIS: Moneyball, its seat played by the strategy picked.
    else if (mode === "moneyball") payload.spectate = false;
    // CIVVIS: Three Fronts is watched: every civilization plays itself.
    else if (mode === "fronts") payload.spectate = true;
    // CIVVIS: At World's End is played from the first seat.
    else if (mode === "worldsend") payload.spectate = false;
    else if (mode === "watch") payload.spectate = true;
    // Two of the played pages open on a world of their own, and a link that
    // names its own players, map or shape still has those. Doctor Strange's
    // Civ 6 is four civilizations on a Pangaea (operator, 2026-11-25: "lets
    // use 4p pangaea maps for doctor strange's civ 6"), which is a Tiny
    // world. Edge of Tomorrow is a Duel, the visitor and one Civ AI ("2p
    // Duel maps for edge of tomorrow ... Goal of Edge of Tomorrow is to try
    // to 1v1 beat an AI given a back button"): two seats are what make the
    // engine lay a Duel-sized world, on Continents, Civilization VI's own
    // first map type. Both are laid flat, as Civilization VI lays its maps,
    // rather than on the stock world's globe. The AI Debugger keeps the stock
    // world, laid flat as well (operator, 2026-11-26: "lets use flat map on
    // debugger").
    const MODE_WORLDS = {
      play: {map_topology: "flat"},
      strange: {num_players: 4, map_script: "pangaea", map_topology: "flat"},
      tomorrow: {num_players: 2, map_script: "continents", map_topology: "flat"},
      // CIVVIS: Moneyball plays every column's future on a copy of the
      // world before each pick, so it has Doctor Strange's small world, four
      // civilizations on a Pangaea, whose turns are the quickest to play.
      moneyball: {num_players: 4, map_script: "pangaea", map_topology: "flat"},
      // CIVVIS: Three Fronts is four civilizations on a globe, every one in
      // reach of every other. Its world is for war: Domination and Score are
      // the only victories, and every seat is SiegeTheDay. Played on the
      // stock settings, test games of four went three hundred turns without
      // one war between the four, and SiegeTheDay with every victory open
      // fought none either (2026-12-02).
      fronts: {num_players: 4, map_script: "pangaea", map_topology: "planet", rival_strategy: "siege",
        victory_conditions: {science: false, culture: false, religious: false, diplomatic: false, domination: true, score: true}},
      // CIVVIS: At World's End is four civilizations on the Möbius Strip
      // world: islands on both sides of a band with a half twist in it
      // (operator, 2026-12-03: "plays a 4P game on a Mobius strip. small
      // continents / islands type map where players sail around").
      worldsend: {num_players: 4, map_script: "mobius_strip", map_topology: "mobius"},
    };
    for (const [setting, value] of Object.entries(MODE_WORLDS[mode] || {})) {
      if (!(setting in payload)) payload[setting] = value;
    }
    return payload;
  }
  // Whether a page watches its world as its first civilization sees it,
  // and not from above. CIVVIS: Three Fronts does: the page asks for that
  // view once its first frame is in (`frontsRead` in
  // web/assets/app_debugger.js: the first major civilization of the
  // world). `bake_openings.mjs` reads this too and bakes such a page's world
  // as that civilization sees it (`OPENING_BANK.modes.<mode>.view`).
  function modeEyes(mode) {
    return mode === "fronts";
  }
  // </mode-worlds>

  // The lobby choices a link made before the page loaded. The home page's
  // preset cards — and anybody sharing a configured world — arrive with
  // settings in the query string; they become the one `/new` request the
  // setup screen would have posted, so the first world such a visit watches
  // is the one the link named rather than the stock exhibition. The worlds
  // after it stay on theme too: the engine rolls each successor from the
  // session's own parameters. A value the engine does not recognise is left
  // where the stock setting stood, exactly as the lobby's own request would
  // be, so a mistyped link still opens on a world.
  const OPENING_PRESET = (() => {
    const search = new URL(window.location.href).searchParams;
    const whole = (name) => {
      const value = Number(search.get(name));
      return Number.isSafeInteger(value) && value > 0 ? value : null;
    };
    const word = (name) => {
      const value = (search.get(name) || "").trim().toLowerCase();
      return /^[a-z0-9_]+$/.test(value) ? value : null;
    };
    const payload = {};
    // The bounds are the tab's own protection, not rules of the game: the
    // engine happily builds what a URL asks for, and a hand-typed
    // `players=5000` would freeze the one machine the game runs on — the
    // visitor's. A hundred seats is the largest world the lobby offers.
    const players = whole("players");
    if (players && players <= 100) payload.num_players = players;
    const map = word("map");
    if (map) payload.map_script = map;
    const shape = word("shape");
    if (shape) payload.map_topology = shape;
    const poles = word("poles");
    if (poles) payload.map_poles = poles;
    const startPosition = word("start_position");
    if (startPosition) payload.start_position = startPosition;
    const worldAge = word("world_age");
    if (worldAge) payload.world_age = worldAge;
    const disasters = word("disasters");
    if (/^[0-4]$/.test(disasters || "")) payload.disasters = Number(disasters);
    const barbarians = word("barbarians");
    if (barbarians === "on" || barbarians === "off") payload.barbarians = barbarians === "on";
    const speed = word("speed");
    if (speed) payload.game_speed = speed;
    // `era` names both ends of the same question, so it travels as both: the
    // era the world opens in, and — on a battlefield — the era its armies are
    // drawn from, which is a Tactics rule of its own rather than a start-era
    // spelling. Sending only the first is what made every linked battle an
    // Information-era one: `tactics_era` stayed on the previous world's rule,
    // which on a fresh engine is Start, so the armies followed `start_era`
    // forever. Sending both also means a link naming Medieval cannot inherit
    // a Random rolled by the battle before it.
    //
    // `era=random` is the roll itself — a fresh era for every battle of the
    // series — and is a Tactics rule only. There is no such start era, so it
    // deliberately does not travel as one; a full game asked for it opens
    // where it would have anyway.
    const era = word("era");
    if (era && era !== "random") payload.start_era = era;
    if (era) payload.tactics_era = era;
    const turns = whole("turns");
    if (turns) payload.max_turns = turns;
    // The page's own world (`modeWorld`), where the link has not named
    // that setting itself.
    for (const [setting, value] of Object.entries(modeWorld(PAGE_MODE))) {
      if (!(setting in payload)) payload[setting] = value;
    }
    // A battlefield's dimensions are their own setting — no seat count
    // implies an arena size — so they travel as the one token the lobby's
    // size control uses to name them: `arena=20x20`.
    const arena = /^(\d{1,2})x(\d{1,2})$/.exec((search.get("arena") || "").trim());
    if (arena && Number(arena[1]) > 0 && Number(arena[2]) > 0) {
      payload.width = Number(arena[1]);
      payload.height = Number(arena[2]);
    }
    // `victories=domination,score` enables exactly the named tracks and
    // disables the rest. The engine re-checks what a mode allows, so a
    // battlefield link may name none and still end in a battle's two lanes.
    const victories = search.get("victories");
    if (victories) {
      const asked = new Set(victories.split(",").map((track) => track.trim().toLowerCase()));
      payload.victory_conditions = Object.fromEntries(
        ["science", "culture", "religious", "diplomatic", "domination", "score"]
          .map((track) => [track, asked.has(track)]));
    }
    if (!Object.keys(payload).length) return null;
    // By the time this request lands the opening world is a live spectator
    // game, and replacing one of those is deliberately an explicit act.
    payload.force = true;
    return payload;
  })();

  // The one request that applies the link's settings. Every engine request
  // waits behind it, so the first `/state` cannot answer with the stock
  // world a preset visit never asked to see; on failure the stock world is
  // exactly what should play, and the report says why.
  let openingPresetStarted = null;
  // Nothing is waiting behind that request: there is none to make, or it has
  // been answered. From then on a request goes to the engine as it is made.
  let openingPresetSettled = PANE !== null || OPENING_PRESET === null;
  function ensureOpeningPreset() {
    // A half of a split opens on the session its host forks for it.
    if (PANE !== null) return Promise.resolve(null);
    if (OPENING_PRESET === null) return Promise.resolve(null);
    if (openingPresetStarted === null) {
      // Only whether it was refused is read, so the engine answers no more
      // than that (`state`, src/wasm.rs): the world is the page's next read.
      openingPresetStarted = ask("POST", "/new", JSON.stringify({ ...OPENING_PRESET, state: false }))
        .then((answer) => {
          if (answer && answer.error) report.presetError = String(answer.error);
          return null;
        })
        .catch((error) => {
          report.presetError = String(error.message || error);
          return null;
        })
        .then(() => {
          openingPresetSettled = true;
          return null;
        });
      // A page that watches through one civilization's eyes drew its baked
      // world so: the engine is told whose before any read of the page's
      // reaches it, which is where `bake_openings.mjs` told its own. The
      // page finds the view it would have asked for already taken and asks
      // for none.
      if (baked && baked.view !== null) {
        ask("POST", "/view", JSON.stringify({ player: baked.view, state: false }), true).catch(() => {});
      }
    }
    return openingPresetStarted;
  }

  function ask(method, path, body, raw = false) {
    if (takingOver) return takingOver.then(() => ask(method, path, body, raw));
    if (turnOpening) return turnOpening.then(() => ask(method, path, body, raw));
    if (!keepsTurnAhead(method, path)) dropTurnAhead();
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject, path, raw });
      if (PANE !== null) {
        window.parent.postMessage(
          { civvis: "pane-ask", id, pane: PANE, method, path, body: body || "" },
          window.location.origin);
        return;
      }
      worker.postMessage({ id, method, path, body: body || "", wasmUrl: WASM_URL, seed: OPENING_SEED });
    });
  }

  // The bridge between a half and its host. The host passes a half's
  // request to its own engine untouched but for the half's name, and hands
  // back the engine's bytes; the half reads them exactly as it would its own
  // worker's reply. Only a frame this page itself holds is answered.
  window.addEventListener("message", (event) => {
    if (event.origin !== window.location.origin) return;
    const data = event.data;
    if (!data || typeof data.civvis !== "string") return;
    if (PANE !== null) {
      if (data.civvis === "pane-answer" && event.source === window.parent) answered({ data });
      return;
    }
    // A top window is its own parent, so "a frame of mine" has to say both.
    const framed = event.source && event.source !== window && event.source.parent === window;
    if (data.civvis !== "pane-ask" || !framed) return;
    if (!/^[a-z]-[0-9A-Za-z]{1,22}$/.test(String(data.pane))) return;
    halvesHeld = true;
    const path = String(data.path);
    const named = `${path}${path.includes("?") ? "&" : "?"}pane=${data.pane}`;
    const reply = (ok, answer, error) => {
      try {
        event.source.postMessage(
          { civvis: "pane-answer", id: data.id, ok, answer, error }, window.location.origin);
      } catch (_) { /* the half was closed while its request was out */ }
    };
    askPane(String(data.pane), String(data.method), named, String(data.body || ""))
      .then((bytes) => reply(true, bytes, null), (error) => reply(false, null, String(error.message || error)));
  });

  // ------------------------------------------------------- a world's own engine
  //
  // Doctor Strange's Civ 6 (`/doctor-strange`) holds up to a dozen worlds, each
  // a half of one split, and one engine held them all. An engine is one
  // thread, so a turn of three worlds, or the futures played ahead of them,
  // took three turns' time one after another while the computer's other cores
  // sat idle: three worlds played twelve turns ahead at turn 60 took 4.0 s on
  // the one engine and 1.5 s on an engine each, to the same futures byte for
  // byte (operator 2026-11-24: "we want the doctor strange's civ 6 search
  // across the timeline(s) to be blazingly fast").
  //
  // So on that page each world is given an engine of its own (`homes`): a
  // fork of the engine that held it, made the first time the world asks
  // anything, and every request the world makes from then on is answered
  // there. The engines run on threads of their own, so the worlds play at
  // the same time. Each still holds the split as it stood when it was made;
  // only its own world is ever asked of it again.
  //
  // What one engine did across its worlds is done across engines here:
  //   - a world made a copy of another (`op: "copy"`, a branch) is given a
  //     fork of that other world's engine, and the copy is made there;
  //   - a request naming another world as its `twin` is played once for both
  //     only where both are on one engine, so the name is dropped otherwise
  //     and the twin's own page asks for its own turn, as when two are apart;
  //   - the split closed onto one world (`op: "adopt"`) makes that world's
  //     engine the page's own;
  //   - a world whose page has gone (a deleted branch, an earlier split) has
  //     its engine let go, once whatever it was asked has been answered.
  const HOMES = PANE === null && PAGE_MODE === "strange";
  // A world's engine, by the world's pane name, and the making of one under
  // way: a world's requests wait for its engine to be made or changed.
  const homes = new Map();
  const moving = new Map();
  // The engine each world's future is played out on, by the world's pane
  // name (`askScout`): {engine, making}. How many there are is in the report
  // on this page alone (`window.__civvisBeta.scouts`), which is how the page
  // knows a world's future has an engine of its own to be played on.
  const scouts = new Map();
  if (HOMES) report.scouts = 0;
  // What each engine last said it holds and has spent (`worker.js` puts it on
  // every answer), for the page's own reading of what it all costs.
  const meters = new Map();
  // The time engines let go of had spent, so what is added up never falls.
  let retiredBusy = 0;
  function retire(home) {
    const known = meters.get(home);
    if (known) retiredBusy += known.busy;
    meters.delete(home);
  }

  function homeOf(pane) {
    return homes.get(pane) || worker;
  }

  // How many worlds have an engine of their own, for anyone reading the
  // report (`window.__civvisBeta.homes`).
  function counted() {
    report.homes = new Set(homes.values()).size;
    if (HOMES) report.scouts = scouts.size;
  }

  // A new engine that is `from` as it stands: its memory between two of its
  // requests, so it is everything `from` was asked before this, and nothing
  // asked after. For a turn played ahead, the engine may be busy
  // (`worker.js`, "leave") or the person may have moved on during the copy.
  // In either case skip the new worker and the second copy of the game.
  async function forkOf(from, turn = null) {
    const left = await tell(from, { fork: "leave", idle: !!turn, wasmUrl: WASM_URL }, [], "/forks", true);
    if (!left || turn?.gone) return null;
    const { module, memory } = left;
    const home = new Worker(ENGINE_SCRIPT);
    home.onmessage = answered;
    home.onerror = (event) => release(home, event.message || "a world's engine stopped");
    // A click during adoption can stop this worker too. The turn can
    // answer the click only once this copy is ready (`takeTurnAhead`).
    if (turn) turn.engine = home;
    await tell(home, { fork: "adopt", module, memory }, [memory], "/forks", true);
    return home;
  }

  // An engine no world needs is let go of once it has answered what it was
  // asked: the cheapest question there is goes in behind all of that.
  function letGo(home) {
    if (!home || home === worker || [...homes.values()].includes(home)) return;
    retire(home);
    const done = () => release(home, "that world's engine was let go");
    tell(home, { method: "GET", path: "/runtime", body: "", wasmUrl: WASM_URL, seed: OPENING_SEED }, [], "/runtime", true)
      .then(done, done);
  }

  // A world's request, answered by its own engine.
  function askHome(home, method, path, body) {
    if (home === worker) return ask(method, path, body, true);
    return tell(home, { method, path, body: body || "", wasmUrl: WASM_URL, seed: OPENING_SEED }, [], path, true);
  }

  // Each world's engine is changed by one thing at a time, and its requests
  // wait for that.
  function changing(pane, made) {
    const settled = made.then(() => null, () => null);
    moving.set(pane, settled);
    settled.then(() => { if (moving.get(pane) === settled) moving.delete(pane); });
    return made;
  }

  function askPane(pane, method, path, body) {
    if (!HOMES) return ask(method, path, body, true);
    const go = () => {
      const parsed = method === "POST" && path.split("?")[0] === "/debug" ? safeParse(body) : null;
      // A copy of a world on another engine: a fork of that engine, with the
      // copy made in it, is this world's engine from now on.
      const from = parsed && parsed.op === "copy" && typeof parsed.from === "string" ? parsed.from : null;
      if (from !== null && from !== pane) {
        return changing(pane, (async () => {
          await (moving.get(from) || null);
          const source = homeOf(from);
          if (source === homeOf(pane)) return askHome(source, method, path, body);
          const home = await forkOf(source);
          const was = homes.get(pane);
          homes.set(pane, home);
          counted();
          letGo(was);
          return askHome(home, method, path, body);
        })());
      }
      if (parsed && typeof parsed.twin === "string" && homeOf(parsed.twin) !== homeOf(pane)) {
        delete parsed.twin;
        body = JSON.stringify(parsed);
      }
      const home = homes.get(pane);
      const answer = askHome(homeOf(pane), method, path, body);
      // The first thing a world asks seats it on the page's engine; the
      // engine is forked behind that request and the fork is the world's.
      // A page out of sight is no world yet, and is given none (`unseen`).
      if (!home && !unseen(pane)) changing(pane, forkOf(worker).then((made) => { homes.set(pane, made); counted(); }));
      return answer;
    };
    const waiting = moving.get(pane);
    return waiting ? waiting.then(go) : go();
  }

  // The split closed onto a world that has an engine of its own: that engine
  // is asked, and is the page's engine from then on.
  async function adoptHome(pane, body) {
    await (moving.get(pane) || null);
    const home = homes.get(pane);
    if (!home) return ask("POST", "/debug", body);
    const answer = await tell(home, { method: "POST", path: "/debug", body, wasmUrl: WASM_URL, seed: OPENING_SEED }, [], "/debug", false);
    if (answer && !answer.error) {
      const was = worker;
      home.onerror = was.onerror;
      worker = home;
      const rest = [...homes.values()];
      homes.clear();
      moving.clear();
      for (const held of scouts.values()) dropScout(held);
      scouts.clear();
      counted();
      // The engine that is the page's now answers `/machine-metrics` itself.
      meters.delete(home);
      for (const other of [was, ...rest]) if (other !== home) {
        retire(other);
        const done = () => release(other, "the split was closed onto another world");
        tell(other, { method: "GET", path: "/runtime", body: "", wasmUrl: WASM_URL, seed: OPENING_SEED }, [], "/runtime", true)
          .then(done, done);
      }
    }
    return answer;
  }

  // ------------------------------------------------------- a world's scout
  //
  // Operator 2026-11-24: "each branch in doctor strange's civ 6 should
  // simulate out to the end of the branch. we can multithread this across
  // the processor to help."
  //
  // A world's future is played to the end of its game by the engine's
  // `foresee` (`src/server/debugger.rs`): a copy of the world played on, a
  // stretch a request, with nothing kept but what was seen coming. That is a
  // game's worth of turns, and a world's own engine is one thread with the
  // world's own turns to play. So the page asks for it on a scout: a fork of
  // the world's engine as it stands, on a thread of its own, that is asked
  // nothing else. Every world has its own, so the futures of all of them are
  // played at once on cores the worlds are not using, and a world's turn
  // never waits behind its future.
  //
  // The page names the world and says what it wants of its scout:
  //   <engine request>?pane=<world>&scout=new   a new scout, forked from the
  //                         world's engine now, in place of any there was;
  //   <engine request>?pane=<world>&scout=1     the scout there is, or a new
  //                         one where there is none;
  //   <engine request>?pane=<world>&scout=done  the scout is let go, and
  //                         nothing is asked of any engine.
  // A scout holds the world as it stood when it was made, so the page asks
  // for a new one when the world has been played another way since. One
  // whose world's page has gone is let go with it. On the desktop build,
  // where one process holds every world, `scout` means nothing and the same
  // request is answered by the world itself.

  function dropScout(held) {
    const gone = () => {
      if (!held.engine) return;
      retire(held.engine);
      release(held.engine, "that world's scout was let go");
    };
    if (held.engine) gone(); else if (held.making) held.making.then(gone, gone);
  }

  // Which world's scout a request names, what it wants of it, and the
  // request without that word.
  function scoutNamed(target) {
    if (!HOMES || !target.includes("scout")) return null;
    const url = new URL(target, window.location.href);
    const how = url.searchParams.get("scout"), pane = url.searchParams.get("pane");
    if (how === null || !/^[a-z]-[0-9A-Za-z]{1,22}$/.test(String(pane))) return null;
    url.searchParams.delete("scout");
    return { pane, how, target: url.pathname + url.search };
  }

  async function askScout(named, method, body) {
    const { pane, how, target } = named;
    let held = scouts.get(pane);
    if (held && (how === "done" || how === "new")) {
      scouts.delete(pane);
      dropScout(held);
      held = undefined;
      counted();
    }
    if (how === "done") return { error: null, scout: "done" };
    if (!held) {
      held = { engine: null, making: null };
      scouts.set(pane, held);
      counted();
      held.making = (async () => {
        await (moving.get(pane) || null);
        held.engine = await forkOf(homeOf(pane));
      })();
    }
    try {
      await held.making;
    } catch (error) {
      if (scouts.get(pane) === held) { scouts.delete(pane); counted(); }
      throw error;
    }
    if (scouts.get(pane) !== held) throw new Error("that world's scout was let go");
    return tell(held.engine, {
      method, path: target, body: body || "", wasmUrl: WASM_URL, seed: OPENING_SEED,
    }, [], target, false);
  }

  // A world's page out of sight (`strange-shut`, `assets/app_debugger.js`)
  // holds no world: a box that was closed, kept to be the next branch's, or
  // a page made ahead for the next branch. Its engine is let go of, so the
  // memory it held is given back (an engine's memory never shrinks while it
  // lives), and it is given none until it is a world again: a branch made
  // in it copies the world it branches, on a fork of that world's engine.
  function unseen(pane) {
    return [...document.querySelectorAll("iframe.strange-shut")].some((frame) => {
      try { return paneNamed(frame.src) === pane; } catch (_) { return false; }
    });
  }

  // A world whose page has gone, or is out of sight, is not asked anything
  // again.
  if (HOMES) {
    setInterval(() => {
      const shown = new Set([...document.querySelectorAll("iframe:not(.strange-shut)")].map((frame) => {
        try { return paneNamed(frame.src); } catch (_) { return null; }
      }));
      for (const [pane, home] of [...homes]) {
        if (shown.has(pane) || moving.has(pane)) continue;
        homes.delete(pane);
        counted();
        letGo(home);
      }
      for (const [pane, held] of [...scouts]) {
        if (shown.has(pane)) continue;
        scouts.delete(pane);
        counted();
        dropScout(held);
      }
    }, 5000);
  }

  // What the engines hold and have spent, added together: the page's engine
  // answers for itself and the worlds' engines are read from their last
  // answers, so a reading never waits behind a world's turn.
  function meteredHomes(answer) {
    if (!HOMES || !answer || typeof answer !== "object" || typeof answer.engine_bytes !== "number") return answer;
    const engines = new Set(homes.values());
    for (const held of scouts.values()) if (held.engine) engines.add(held.engine);
    engines.delete(worker);
    let bytes = answer.engine_bytes, busy = (answer.engine_busy_ms || 0) + retiredBusy;
    for (const home of engines) {
      const known = meters.get(home);
      if (!known) continue;
      bytes += known.bytes;
      busy += known.busy;
    }
    answer.engine_bytes = bytes;
    answer.engine_busy_ms = busy;
    answer.engine_threads = 1 + engines.size;
    return answer;
  }

  // ------------------------------------------------------------------- forks
  //
  // A fork is the whole engine again, on a thread of its own: the same game,
  // the same turns behind it, the same split halves, as they stood when it
  // was made (`worker.js`, "forks"). From there it plays its own history and
  // the page's engine never hears of it, so any number of futures of one
  // world can be played at once and only read, which is what a search does.
  //
  //   POST /forks {"count": N}   N forks of the engine as it stands now, in
  //                              place of any there were; 0 lets them all go.
  //   POST /forks {"count": N, "pane": "<world>"}   the same, of that world's
  //                              own engine on Doctor Strange's page, where
  //                              each world has one (`homes`): its Autosearch
  //                              searches the base timeline, and the page's
  //                              own engine holds that world as it stood
  //                              when the world was given an engine. Where
  //                              one engine holds every world it is that one.
  //   <any engine request>?fork=K   answered by fork K (1..N) instead.
  //
  // A fork costs the engine's memory over again and a copy of it takes a few
  // tens of milliseconds, so making them is cheap and keeping many is not.
  // The most is a fork for every core of a large workstation: the Sim
  // debugger's Autosearch (`assets/app_debugger.js`) asks for a share of the
  // cores the browser says this computer has, up to all of them.
  const FORKS_MOST = 64;
  const forks = [];

  // One message to one worker, answered with whatever it answers.
  function tell(target, message, transfer, path, raw) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject, path, raw, on: target });
      target.postMessage({ id, ...message }, transfer);
    });
  }

  // Nothing is coming from a fork that has gone.
  function release(fork, why) {
    fork.terminate();
    for (const [id, waiting] of pending) {
      if (waiting.on !== fork) continue;
      pending.delete(id);
      waiting.reject(new Error(why));
    }
  }

  async function forkEngine(count, pane = null) {
    if (!worker) throw new Error("only the page that holds the engine can fork it");
    if (!Number.isInteger(count) || count < 0 || count > FORKS_MOST) {
      throw new Error(`a count of forks is 0 to ${FORKS_MOST}`);
    }
    // An engine about to be another one (`takeTurnAhead`) is not copied.
    if (turnOpening) await turnOpening;
    const started = performance.now();
    while (forks.length > count) release(forks.pop(), "that fork was let go");
    if (count === 0) return { forks: 0 };
    // The engine the forks are made of: a world's own, once it has been
    // given one and whatever it was asked before has been answered.
    let source = worker;
    if (HOMES && typeof pane === "string" && pane) {
      await (moving.get(pane) || null);
      source = homeOf(pane);
    }
    // Asked before any fork is started: the engine answers in turn, so this
    // is its memory between two requests and never part-way through one.
    const { module, memory } = await tell(source, { fork: "leave", wasmUrl: WASM_URL }, [], "/forks", true);
    const bytes = memory.byteLength;
    // Each fork is the engine's memory again, and a worker's memory never
    // shrinks while it lives: no more are made than fit beside the engines
    // the tab holds, under its ceiling (`tabEnginesMB`,
    // `assets/app_debugger.js`), and always one. The answer says how many.
    count = forksThatFit(bytes, count);
    while (forks.length > count) release(forks.pop(), "that fork was let go");
    while (forks.length < count) {
      const fork = new Worker(ENGINE_SCRIPT);
      fork.onmessage = answered;
      fork.onerror = (event) => release(fork, event.message || "a fork stopped");
      forks.push(fork);
    }
    // Each fork is sent its own copy; the last is given the one in hand.
    await Promise.all(forks.map((fork, at) => tell(
      fork, { fork: "adopt", module, memory }, at === forks.length - 1 ? [memory] : [], "/forks", true)));
    return { forks: forks.length, memory_bytes: bytes, ms: Math.round(performance.now() - started) };
  }

  // How many forks of an engine of `bytes` fit beside the engines this page
  // holds (its own, each world's and each world's scout, as each last said),
  // in the room the page gives every engine together; `count` where the page
  // gives none.
  function forksThatFit(bytes, count) {
    const room = typeof window.tabEnginesMB === "function" ? Number(window.tabEnginesMB()) : Infinity;
    if (!Number.isFinite(room)) return count;
    const alive = new Set([worker, ...homes.values()]);
    for (const held of scouts.values()) if (held.engine) alive.add(held.engine);
    let held = 0;
    for (const engine of alive) held += (meters.get(engine) || { bytes: 0 }).bytes;
    return Math.max(1, Math.min(count, Math.floor((room * 1048576 - held) / Math.max(1, bytes))));
  }

  // Which fork a request names, if it names one, and the request without the name.
  function forkNamed(target) {
    if (!target.includes("fork")) return null;
    const url = new URL(target, window.location.href);
    const named = url.searchParams.get("fork");
    if (named === null) return null;
    url.searchParams.delete("fork");
    return { number: Number(named), target: url.pathname + url.search };
  }

  function askFork(named, method, body) {
    const fork = Number.isInteger(named.number) ? forks[named.number - 1] : undefined;
    if (!fork) return Promise.reject(new Error(`there is no fork ${named.number}`));
    return tell(fork, {
      method, path: named.target, body: body || "", wasmUrl: WASM_URL, seed: OPENING_SEED,
    }, [], named.target, false);
  }

  const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

  // ------------------------------------------------------------ read-ahead

  // A watched turn used to cost the engine's time *plus* the page's: the
  // engine played a frame only when asked, the page asked only once it had
  // painted the frame before, and so each stood idle while the other worked.
  // In the opening turns the two are about the same size — 25 to 50 ms of
  // engine against 30 ms of parse, paint and wait for the display — so the
  // turn counter ran at little more than half the pace either side could
  // keep, and it opened slowest of all: the first step waited behind the
  // first paint, the largest paint of the game.
  //
  // So the frame the page is about to ask for is asked for here, the moment
  // the page is handed the one before it. The request is the page's own next
  // request, predicted: the watching loop names the frame it holds and the
  // last thought it holds. The frame is the one in the answer it was just
  // given. The thought is that answer's too if the page has been taking each
  // answer's reasoning in as it arrives, and otherwise the one it named last
  // time — the viewer only takes reasoning in when it repaints its side
  // panel, and which of the two it is doing shows in what it asks. When the
  // page does ask, the answer is already in hand or already on its way. A
  // turn then costs the larger of the two times instead of their sum.
  //
  // Only at Lightning. At every slower pace a frame is held for its share of
  // the turn budget, the engine is finished long before the page may have it,
  // and there is nothing to gain by asking early.
  //
  // It is one frame and never two. A second is not asked for until the page
  // has taken the first, so the engine is never more than one frame past the
  // glass and every frame still reaches the page in order. And it is only
  // ever a guess at a request: the engine answers what it is actually asked.
  // If the page asks for something else — it resynchronised, or its cursor
  // moved — the guess is dropped and the page's request goes to the engine as
  // written, which answers with the world as it stands and a whole map, the
  // way it answers any page that is not holding the frame on the table.
  // Anything that can change the world or what a state says about it — a
  // pause, a pace, a new game, a seat to watch as — drops the guess the same
  // way, so a frame built before the change is never shown after it.
  //
  // `?ahead=0` turns it off, which is how its effect is measured.
  const READ_AHEAD = new URL(window.location.href).searchParams.get("ahead") !== "0";
  // A page that never asks for the predicted frame is a viewer this file does
  // not understand. Each miss costs a whole map where a patch would have
  // done, so a run of them ends the guessing for this visit.
  const READ_AHEAD_MISS_LIMIT = 3;
  let ahead = null; // { have, think, tileSight, answer: Promise } — the one frame asked for early
  let aheadMispredicted = 0; // in a row
  // The world and the last thought in the state the page was most recently
  // handed, to tell from its next request whether it took that reasoning in.
  let handedSeed = null;
  let handedCursor = null;

  function queryValue(target, name) {
    const q = target.indexOf("?");
    if (q < 0) return null;
    const needle = name + "=", nlen = needle.length;
    let at = q + 1;
    while (at <= target.length) {
      if (target.startsWith(needle, at)) {
        const end = target.indexOf("&", at + nlen);
        return end < 0 ? target.slice(at + nlen) : target.slice(at + nlen, end);
      }
      const next = target.indexOf("&", at);
      if (next < 0) return null;
      at = next + 1;
    }
    return null;
  }

  function dropAhead(mispredicted) {
    if (ahead === null) return;
    if (ahead.id && typeof pending !== "undefined") {
      const dropped = pending.get(ahead.id);
      if (dropped) dropped.raw = true;
    }
    ahead = null;
    report.aheadMisses++;
    if (mispredicted) aheadMispredicted++;
  }

  // Called with the state the page is about to be handed, and the thought its
  // request for that state named: none (`null`) from a page whose reasoning
  // panel is folded, which will not name one next time either.
  function readAhead(answer, askedThink, tileSight, paths = null) {
    if (!answer || typeof answer !== "object") return;
    const cursor = answer.ai_reasoning ? answer.ai_reasoning.cursor : null;
    // Whether the page took in the reasoning it was handed last time. A page
    // that did names that state's last thought; one that did not is still
    // naming an older one, and will go on naming it until it repaints.
    const keepsUp = answer.seed !== handedSeed || handedCursor === null ||
      askedThink === handedCursor;
    handedSeed = answer.seed;
    handedCursor = Number.isSafeInteger(cursor) ? String(cursor) : null;
    if (!READ_AHEAD || ahead !== null || paused || answer.error) return;
    if (aheadMispredicted >= READ_AHEAD_MISS_LIMIT) return;
    // Only a watched world plays itself, and a held or finished one does not.
    if (answer.spectate !== true || answer.paused === true) return;
    if (answer.finished === true || (answer.winner !== undefined && answer.winner !== null)) return;
    if (answer.pace !== 0) return;
    if (![answer.seed, answer.turn, answer.frame_sequence, askedThink === null ? 0 : cursor].every(Number.isSafeInteger)) return;
    const have = `${answer.seed}:${answer.turn}:0:${answer.frame_sequence}`;
    const think = askedThink === null ? null : keepsUp ? String(cursor) : askedThink;
    const sight = tileSight ? "&sight=tiles" : "";
    const id = typeof nextId === "number" ? nextId : 0;
    const preview = paths === null ? "" : `&paths=${paths}`;
    const reading = { have, think, tileSight, paths, id,
      answer: ask("GET", `/state?have=${have}${think === null ? "" : `&think=${think}`}${sight}${preview}`, "") };
    // Its failure belongs to the request that is handed it. One nobody takes
    // must not surface as an unhandled rejection.
    reading.answer.catch(() => {});
    ahead = reading;
  }

  // The page asking for a state. The read-ahead is the answer when it is the
  // very request the page made; a whole-world read that names no frame is the
  // engine's to answer and leaves the read-ahead standing, because it changes
  // nothing the read-ahead was built on.
  function takeAhead(target) {
    if (ahead === null) return null;
    const have = queryValue(target, "have");
    if (have === null) return null;
    // The first prediction follows an ordinary opening read. Its explicit
    // sight lists work for any reader. A compact answer needs an opt-in.
    if (ahead.have === have && ahead.think === queryValue(target, "think") &&
        ahead.paths === queryValue(target, "paths") &&
        (!ahead.tileSight || queryValue(target, "sight") === "tiles")) {
      const reading = ahead;
      ahead = null;
      report.aheadHits++;
      aheadMispredicted = 0;
      return reading.answer;
    }
    dropAhead(true);
    return null;
  }

  // What leaves a frame already asked for still true. Every `GET` is a read.
  // The page's status heartbeat restates the pause it already has, and only
  // changes anything when it says paused; saving reads the engine and writes
  // to this page's own storage.
  function keepsReadAhead(method, path, parsed) {
    if (method === "GET") return true;
    if (path === "/save") return true;
    return path === "/spectator-status" && parsed.paused !== true;
  }

  // ------------------------------------------------------- opening settings

  // The pace and the between-game hold the page is about to ask for, sent
  // ahead of its first read.
  //
  // The module opens every world at Max with a ten-second hold; the viewer
  // opens the public site at Max with a five-second one, or on whatever
  // the visitor last picked. It used to say so only after its first paint:
  // two `/pace` posts on the first frame, each answered with a whole state
  // the page parsed and drew again, in the same moment the first turns were
  // due. Said here instead, the first state the page reads already agrees
  // with it, nothing is posted, and the first frame after it can be asked for
  // early at the right pace.
  //
  // These are the viewer's rules (`restorePace`, `restoreBetweenGameCountdown`
  // in `web/assets/app.js`) and `beta/shim_test.py` holds the two files to the
  // same keys and values. If they ever did differ, the viewer would post its
  // own choice on its first frame exactly as it always has.
  //
  // A link that configured its own world keeps the module's pace: a Tactics
  // battle opens at 2 turns/s whatever the visitor watches full games at, and the
  // viewer is the one that knows which kind of world arrived.
  const WATCH_PACE_KEY = "civvis-watch-pace";
  const WATCH_PACES_MS = new Set([0, 100, 200, 500, 1000, 2000, 5000, 10000]);
  const PUBLISHED_SITE_PACE_MS = 0;
  const FINALE_KEY = "civvis-between-game-countdown";
  const DEFAULT_FINALE_MS = 5000;
  const ALWAYS_PLAY_ON_KEY = "civvis-always-one-more-turn";
  let openingSettingsSent = false;
  function openingSettings(published = window.CIVVIS_PUBLISHED_SITE) {
    const stored = (key) => {
      try {
        const value = localStorage.getItem(key);
        return value === null || value === "" ? NaN : Number(value);
      } catch (_) {
        return NaN;
      }
    };
    const settings = {};
    if (OPENING_PRESET === null) {
      // The four-second cap is five now, as in the viewer's `restorePace`.
      const kept = stored(WATCH_PACE_KEY);
      const picked = kept === 4000 ? 5000 : kept;
      if (WATCH_PACES_MS.has(picked)) settings.ms = picked;
      else if (published) settings.ms = PUBLISHED_SITE_PACE_MS;
    }
    const hold = stored(FINALE_KEY);
    settings.between_game_countdown_ms = FINALE_OPTIONS_MS.has(hold) ? hold : DEFAULT_FINALE_MS;
    // Off unless the visitor ticked it, and then not worth a word.
    if (stored(ALWAYS_PLAY_ON_KEY) === 1) settings.always_play_on = true;
    return settings;
  }
  function sendOpeningSettings() {
    if (openingSettingsSent) return;
    openingSettingsSent = true;
    const settings = openingSettings();
    if (typeof settings.ms === "number") { pace = settings.ms; paceNamed = true; }
    betweenGameCountdownMs = settings.between_game_countdown_ms;
    alwaysPlayOn = settings.always_play_on === true;
    // Nobody reads the answer, so the engine is told to make none (`state`,
    // src/wasm.rs): it was the whole world, 2.3 MB of it, built ahead of the
    // page's first read. Requests reach the engine in the order they are
    // posted, so that read is answered at this pace without waiting here.
    ask("POST", "/pace", JSON.stringify({ ...settings, state: false }), true).catch(() => {});
  }

  // The first visit's world, drawn before the engine has arrived.
  //
  // On a first visit the engine is ~3.2 MB of the ~4 MB the page fetches, and
  // nothing could be drawn until it had downloaded, compiled and answered.
  // But the answers the first frame needs — the opening `/state` and
  // `/rules` — are fixed by the build and the seed, so publish.sh asks the
  // lane's own engine for them ahead of time for a small bank of seeds
  // (`beta/bake_openings.mjs`, which fills `OPENING_BANK` in). A visit
  // that would open on the stock world with the settings the bank was baked
  // at takes one of those seeds, fetches its ~100 KB of answers, and draws
  // the world from them. The engine is still asked every request, in the
  // same order, so the world it builds is the one on screen; whichever
  // answers a read first is the answer, and every turn is the engine's.
  //
  // It is a picture of where that world starts, and no more. The build
  // records none of its play: from 2026-12-06 to 2026-12-09 a first visit
  // was handed the world's first thirty-two turns from a recording while
  // the engine came down, and the operator had it out (2026-12-09: "we
  // don't want a recording. we want the simulation to start immediately and
  // be blazingly fast, but nothing from a precomputed recording"). Nothing
  // on the page moves until the engine moves it, and the note over the
  // world says how much of the engine has arrived meanwhile
  // (`engineNoteSoon`).
  //
  // Only while this browser does not hold this build's engine: a returning
  // visit has it in its cache, is drawn about as soon either way, and keeps
  // a world nobody else has.
  //
  // The simulator's other pages open on worlds of their own
  // (`modeWorld`), and until 2026-12-06 showed a curtain for as long as the
  // engine took: 11.3 s for Doctor Strange through a 3 Mbit/s line. The
  // bank holds one of each page's worlds too (`OPENING_BANK.modes`), made
  // by the request that page posts, and a page that posts exactly that
  // request, its link naming nothing of its own, draws it. What the page
  // shows on it meanwhile is its own to decide: a played page keeps its
  // controls shut until the engine has said whose turn it is, and a watched
  // one (CIVVIS: Three Fronts, seen as `modeEyes` says) stands as the stock
  // world does until the engine plays it.
  // <globe-grid>
  // The grid of a globe world, out of the little its file says of it: which
  // of a cell's corners a cell before it had too. The engine sends each cell
  // with its corners by number, and where every corner lies. That was 55 KB
  // of the file's 176, and all but which corners are shared can be told from
  // how often the globe is divided: where a cell's middle lies
  // (`rhombus_point` in crates/civvis-foundation/src/sphere.rs), and that a
  // corner is the middle of the three cells it is shared by.
  //
  // `seams` has a list a cell, in the map's order, and in it a number a
  // corner: 0 for one no cell before had, else how many places back it was
  // last named, at six places a cell. The bake runs this very function and
  // writes a grid so only if every number of it comes out as the engine's
  // (`withSeams`, beta/bake_openings.mjs). Only roots and sums are taken
  // here, which every browser works out to the same last bit.
  function globeGrid({ frequency, scale, seams }) {
    const n = frequency, root = Math.sqrt(5), ring = 2 / root, high = 1 / root;
    const c1 = ring * (root - 1) / 4, c2 = ring * (root + 1) / 4;
    const s1 = ring * Math.sqrt(10 + 2 * root) / 4, s2 = ring * Math.sqrt(10 - 2 * root) / 4;
    // The twelve corners of the solid: a pole, five round it, five more
    // half a step on round the other, and that.
    const X = [0, ring, c1, -c2, -c2, c1, c2, -c1, -ring, -c1, c2, 0];
    const Y = [0, 0, s1, s2, -s2, -s1, s2, s1, 0, -s1, -s2, 0];
    const Z = [1, high, high, high, high, high, -high, -high, -high, -high, -high, -1];
    const cells = [], corners = [];
    let made = 0;
    for (let column = -n; column < 5 * n; column++) {
      for (let row = 0; row < 2 * n + 2; row++) {
        const along = column + (row >> 1), pole = row === 0 || row === 2 * n + 1;
        if (pole ? along !== 0 : along < 0 || along >= 5 * n) continue;
        let x = 0, y = 0, z = row === 0 ? 1 : -1;
        if (!pole) {
          // The rhombus of two of the solid's faces it lies in, and where.
          const five = Math.floor(along / n), next = (five + 1) % 5, south = row > n;
          const u = along % n + 1, v = (row - 1) % n, far = u + v > n;
          const corner = south ? [1 + next, 6 + five, 6 + next, 11] : [6 + five, 1 + five, 1 + next, 0];
          const [A, B, C] = far ? corner.slice(1) : corner;
          const a = far ? n - v : n - u - v, b = far ? n - u : u, c = far ? u + v - n : v;
          x = a * X[A] + b * X[B] + c * X[C];
          y = a * Y[A] + b * Y[B] + c * Y[C];
          z = a * Z[A] + b * Z[B] + c * Z[C];
          const length = Math.sqrt(x * x + y * y + z * z);
          x /= length; y /= length; z /= length;
        }
        const at = cells.length, cell = [column, row], seam = seams[at];
        for (let side = 0; side < seam.length; side++) {
          if (seam[side] === 0) {
            cell.push(made++);
            corners.push(x, y, z);
            continue;
          }
          const was = at * 6 + side - seam[side], of = was % 6, corner = cells[(was - of) / 6][2 + of];
          cell.push(corner);
          corners[3 * corner] += x; corners[3 * corner + 1] += y; corners[3 * corner + 2] += z;
        }
        cells.push(cell);
      }
    }
    for (let at = 0; at < corners.length; at += 3) {
      const x = corners[at], y = corners[at + 1], z = corners[at + 2];
      const out = scale / Math.sqrt(x * x + y * y + z * z);
      // `+ 0`: no number of the engine's is a minus nought.
      corners[at] = Math.round(x * out) + 0;
      corners[at + 1] = Math.round(y * out) + 0;
      corners[at + 2] = Math.round(z * out) + 0;
    }
    return { cells, corners, frequency, scale };
  }
  // </globe-grid>
  // ------------------------------------------------- the next visit's world
  //
  // A browser that holds this build's engine draws no world of the bank: every
  // world it opens on is a new one. But it had to wait for the engine to start,
  // make that world and write 3.5 MB of answers, and the page to read them, and
  // so a visit back showed its world later than a first visit did (512 ms
  // against 360 on a fast computer; on a slow one 1.8 s against 1.1:
  // 2026-12-31). So a visit makes the next one's world as well: some time after
  // its own is playing, a second engine on a thread of its own is asked for
  // the opening of a new seed, exactly as this page asked, and the answers are
  // kept in the browser (Cache Storage). The next visit draws that world at
  // once, while its engine makes the same one, as a first visit does with a
  // world of the bank. It is taken once: the visit after has another.
  //
  // It is good for this engine and these settings only, which its note says
  // (`NEXT_WORLD_KEY`), and the seed in the answers is held against the note's.
  // The settings are what the visitor chose, without the site's own pace: this
  // script runs before the page says it is the site's (web/index.html), so the
  // next visit reads the note not knowing that, and it was written knowing it.
  const NEXT_WORLD_KEY = "civvis-next-world";
  const WORLD_AHEAD_KEY = "civvis-world-ahead";
  const NEXT_WORLD_AFTER_MS = 8000;
  const NEXT_WORLD_READ_MS = 1000; // how long its file may still take once the engine has answered
  const nextWorldUrl = (seed, what = "json") => new URL(`next-world/${seed}.${what}${new URL(WASM_URL).search}`, here).href;
  const nextWorldNote = (seed) => ({ engine: WASM_URL, settings: JSON.stringify(openingSettings(false)), seed });
  // The memory of the engine that made it is kept too where the next visit's
  // engine has use for it: one that is whole from the start and comes without
  // compiled code. With that, which Chrome has from the third visit on, a world
  // is made again in the time its memory takes to read. Firefox starts on the
  // parts each time, and the whole engine is not there to go on.
  const nextEngineWakes = () => {
    if (PAGE_READS) return true;
    try { return Boolean(navigator.userAgentData) && localStorage.getItem(ENGINE_SEEN_KEY) !== WASM_URL; } catch (_) { return false; }
  };
  function nextWorldNoted() {
    try {
      const { engine, settings, seed, kept } = JSON.parse(localStorage.getItem(NEXT_WORLD_KEY)) || {};
      const now = nextWorldNote(seed);
      return engine === now.engine && settings === now.settings && Number.isSafeInteger(seed) && seed > 0 ? { seed, kept: kept === true } : null;
    } catch (_) {
      return null;
    }
  }
  function worldAhead() {
    const noted = typeof caches === "object" ? nextWorldNoted() : null;
    if (noted === null) return null;
    const { seed } = noted;
    try { localStorage.removeItem(NEXT_WORLD_KEY); } catch (_) { return null; }
    const files = caches.open(NEXT_WORLD_KEY), memory = nextWorldUrl(seed, "memory");
    // The engine that made it, for this one's thread to go on from
    // (`worker.js`, "an engine with a world on it").
    if (noted.kept && PAGE_READS) {
      worker.postMessage({ engineFiles: [memory] });
      files.then((kept) => kept.match(memory)).then((file) => file ? file.arrayBuffer() : null).catch(() => null)
        .then((bytes) => worker.postMessage({ engineFile: memory, bytes }, bytes ? [bytes] : []));
    }
    if (noted.kept) worker.postMessage({ kept: memory, cache: NEXT_WORLD_KEY, within: NEXT_WORLD_READ_MS });
    const read = files.then((kept) => kept.match(nextWorldUrl(seed)))
      .then((file) => file ? file.json() : null)
      .then((opening) => opening && opening.rules && opening.state && opening.state.seed === seed ? opening : null)
      .catch(() => null);
    window.CIVVIS_WORLD_FILE = read.then(() => {});
    return { seed, read, left: new Set(["state", "rules"]), view: null, ahead: true };
  }
  async function makeNextWorld() {
    if (nextWorldNoted() !== null) return;
    const began = performance.now();
    const code = await tell(worker, { fork: "leave", idle: true, code: true, wasmUrl: WASM_URL }, [], "/forks", true);
    // The rest of this one is still on its way (`worker.js`, "leave").
    if (!code) { nextWorldTimer = null; nextWorldSoon(); return; }
    const maker = new Worker(ENGINE_SCRIPT);
    maker.onmessage = answered;
    maker.onerror = () => release(maker, "the next world's engine stopped");
    try {
      const seed = Math.floor(Math.random() * 0xffffffff) + 1, note = nextWorldNote(seed);
      const asks = (method, path, body = "") => tell(maker, { method, path, body, wasmUrl: WASM_URL, seed }, [], path, true);
      await Promise.all([
        tell(maker, { fork: "fresh", module: code.module }, [], "/forks", true),
        asks("POST", "/pace", JSON.stringify({ ...openingSettings(), state: false })),
      ]);
      await caches.delete(NEXT_WORLD_KEY);
      // Its memory with the world on it and nothing else, 19 MB: once it has
      // written that down for a page it is 31. Without room for it the world is
      // kept alone, and the next engine makes it once more.
      const kept = nextEngineWakes() && await tell(maker, { fork: "keep", cache: NEXT_WORLD_KEY, as: nextWorldUrl(seed, "memory"), wasmUrl: WASM_URL }, [], "/forks", true)
        .then(() => true, () => false);
      const [state, rules] = await Promise.all([asks("GET", "/state?painted=&viewer=ahead&think=0&planet=1"), asks("GET", "/rules")]);
      const file = new Blob(['{"state":', state, ',"rules":', rules, `,"state_bytes":${state.byteLength}}`], { type: "application/json" });
      await (await caches.open(NEXT_WORLD_KEY)).put(nextWorldUrl(seed), new Response(file));
      localStorage.setItem(NEXT_WORLD_KEY, JSON.stringify({ ...note, kept }));
      report.nextWorld = { seed, kept, bytes: file.size, ms: Math.round(performance.now() - began) };
    } finally {
      meters.delete(maker);
      release(maker, "the next world is made");
    }
  }
  let nextWorldTimer = null;
  function nextWorldSoon() {
    if (nextWorldTimer !== null || !OPENING_BANK || PANE !== null || PAGE_MODE !== null || OPENING_PRESET !== null || LOCAL_DESKTOP_HOST || typeof caches !== "object") return;
    nextWorldTimer = setTimeout(() => makeNextWorld().catch((error) => { report.nextWorld = { error: String(error.message || error) }; }), NEXT_WORLD_AFTER_MS);
  }
  let baked = (() => {
    if (!OPENING_BANK || PANE !== null) return null;
    let world = null;
    if (OPENING_PRESET === null) {
      if (PAGE_MODE === null) world = OPENING_BANK;
    } else if (OPENING_BANK.modes && Object.hasOwn(OPENING_BANK.modes, PAGE_MODE) &&
               OPENING_BANK.modes[PAGE_MODE].preset === JSON.stringify(OPENING_PRESET)) {
      world = OPENING_BANK.modes[PAGE_MODE];
    }
    if (world === null) return null;
    if (new URL(window.location.href).searchParams.has("game")) return null;
    if (typeof DecompressionStream !== "function") return null;
    // (A visitor from another page of the site has seen none of the bank's worlds.)
    const next = ENGINE_KEPT && world === OPENING_BANK ? worldAhead() : null;
    if (next || (ENGINE_KEPT && !ENGINE_AHEAD)) return next;
    // The engine keeps its own pace when the shim names none (off the
    // published site), and the bank records which that is. A page with a
    // world of its own names no pace at all, and its world was baked so.
    const settings = openingSettings();
    const sentPace = typeof settings.ms === "number" ? settings.ms : OPENING_BANK.engine_pace;
    if ((OPENING_PRESET === null && sentPace !== OPENING_BANK.settings.ms) ||
        settings.between_game_countdown_ms !== OPENING_BANK.settings.between_game_countdown_ms) return null;
    const seeds = Object.keys(world.seeds);
    if (!seeds.length) return null;
    const fileOf = (seed) => new URL(`assets/openings/${world.at || ""}${seed}.json.gz?v=${world.seeds[seed]}`, here).href;
    // Another page of the site has drawn one of them for this visit and fetched it
    // (`ENGINE_PREFETCH` in beta/cache_bust.py). Once: the visit after draws its own.
    let fetched = null;
    if (world === OPENING_BANK) {
      try { fetched = localStorage.getItem(WORLD_AHEAD_KEY); localStorage.removeItem(WORLD_AHEAD_KEY); } catch (_) {}
    }
    const seed = seeds.find((one) => fileOf(one) === fetched) ?? seeds[Math.floor(Math.random() * seeds.length)];
    const url = fileOf(seed);
    const read = bakedFile(url).then((opening) => {
      if (!opening || !opening.state || !opening.rules) return null;
      const map = opening.state.map;
      if (map?.planet?.seams) map.planet = globeGrid(map.planet);
      return opening;
    }).catch(() => null);
    // The page is told that this file is on its way, and when it is in or
    // lost. Until then it does not ask for what it would ask for at the
    // file's own priority, the first frame's picture sheets
    // (`FIRST_FRAME_SHEETS` in web/assets/app.js): over HTTP/3 a server
    // shares a line among everything asked for at one priority, and the
    // world's file is what the first frame cannot be drawn without.
    window.CIVVIS_WORLD_FILE = read.then(() => {});
    // Whose eyes the world was baked through, on a page that watches so.
    const view = world !== OPENING_BANK && modeEyes(PAGE_MODE) && Number.isSafeInteger(world.view) ? world.view : null;
    return { seed: Number(seed), read, left: new Set(["state", "rules"]), view };
  })();
  // The engine's parts, for a visit that has none of it: said to its thread
  // before it is first asked for anything. The first part is made for the
  // bank's worlds (beta/engine_halves.mjs), so only a visit that opens on one
  // of them starts on it: most others would stop for the rest within a few
  // turns, and the parts together are 14% more than the engine. Nor does
  // Moneyball, which plays its columns' futures on copies of the engine before
  // it shows its first figure, and a copy takes all of it.
  const ENGINE_PARTS = (() => {
    if (!ENGINE_CUT || LOCAL_DESKTOP_HOST || ENGINE_HELD.whole === WASM_URL) return null;
    if (!ENGINE_IN_PARTS && (baked === null || PAGE_MODE === "moneyball")) return null;
    // The front page's own worlds are made while the first part is still on its
    // way: what its page asks for one is what the stages before the last are for.
    const opens = baked !== null && PAGE_MODE === null;
    // With all of them in the cache it starts on the first as well, and the whole engine is
    // put together of them behind the world. (Safari fetches nothing ahead.) A computer that
    // runs two threads at most has none to do that on: there it is put together first, and
    // the world goes on no later than it did, where after ten turns on the first it was 1.4 s
    // behind.
    const near = ENGINE_AHEAD && baked !== null && !baked.ahead && PAGE_MODE !== "moneyball" && !ENGINE_FILES.length &&
      navigator.hardwareConcurrency > 2;
    if (ENGINE_AHEAD) partsHeld();
    return { parts: ENGINE_CUT, bytes: ENGINE_HALVES.bytes, opens, turns: ENGINE_HALVES.turns, cut: ENGINE_HALVES.cut, whole: ENGINE_HALVES.whole,
      held: ENGINE_IN_PARTS && !near, ...(near && { near }),
      ...(ENGINE_START && { start: { ...ENGINE_START, opens } }) };
  })();
  if (worker && ENGINE_PARTS) worker.postMessage({ engineHalves: ENGINE_PARTS });
  // The engine answers before a world has a turn to go on to where it comes in
  // parts, and nothing on the page is to run until it has (`done` of what
  // `worker.js` tells).
  let enginePlays = null;
  const engineCanPlay = worker && ENGINE_PARTS ? new Promise((resolve) => { enginePlays = resolve; }) : null;
  // One file of the bank: gzip the page decodes itself, so it reads the same
  // from any static host, or the JSON as a host that sent it encoded has
  // already left it. The site is such a host: a browser that reads brotli is
  // sent the file's text in brotli, two thirds of the bytes (`BANKED` in
  // beta/_worker.js). Asked for at high priority: it is what the first
  // frame is made of.
  async function bakedFile(url) {
    const response = await networkFetch(url, { priority: "high" });
    if (!response.ok) return null;
    const bytes = new Uint8Array(await response.arrayBuffer());
    const text = bytes[0] === 0x1f && bytes[1] === 0x8b
      ? await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"))).text()
      : UTF8_DECODER.decode(bytes);
    return JSON.parse(text);
  }
  if (baked) OPENING_SEED = baked.seed;
  // A baked world is a picture until the engine that will play it has
  // answered, and the page's stopwatch reads how long the world on screen
  // has been playing. It ran from the moment the picture was drawn: on a
  // slow line it had counted seconds before a single turn was played
  // (operator 2026-12-05: "clock sometimes runs to 2s before the sim
  // starts"; measured that day at 3 Mbit/s, 8.0 s). So the page is told the
  // engine is still awaited, here before any of its scripts has run, and
  // told again when it has answered (`engineAnswered`); the stopwatch holds
  // at zero in between (web/assets/app_clock.js, `engineAwaited`).
  if (baked) window.CIVVIS_ENGINE_AWAITED = true;
  // And the world holds still until the engine has answered: a world that
  // turned while its engine was on its way looked like a game already
  // running (operator 2026-12-06: "lets not spin the world while the
  // simulation is loaded. keep still, then spin"). The page reads this
  // before every turn of the world (web/assets/app.js, `engineLoading`),
  // and `engineAnswered` lowers it.
  if (baked) window.CIVVIS_ENGINE_LOADING = true;

  // `?opening=check` holds the engine's own opening answer against the baked
  // one that was drawn, whole and not only as which world at which turn. The
  // publish check opens a lane that way, which is how a build proves the
  // world it draws ahead of its engine is that engine's (beta/verify.py).
  const OPENING_CHECK_WHOLE = new URL(window.location.href).searchParams.get("opening") === "check";

  // Which baked answer a request is, the first time it is asked: the page's
  // opening read of the world (whatever its viewer id, which the answer does
  // not depend on), or the rules.
  function bakedAnswerFor(method, target) {
    if (!baked || method !== "GET") return null;
    const url = new URL(target, "https://engine.invalid");
    const query = url.searchParams;
    query.delete("paths"); // A baked opening has no engine to play ahead yet.
    let name = null;
    if (url.pathname === "/rules" && !url.search) name = "rules";
    else if (url.pathname === "/state" &&
             [...query.keys()].sort().join(",") === "painted,planet,think,viewer" &&
             query.get("painted") === "" && query.get("think") === "0" && query.get("planet") === "1") {
      name = "state";
    }
    if (name === null || !baked.left.delete(name)) return null;
    return name;
  }

  // Settles once the engine has answered at all, or has failed to.
  let engineHeard;
  const engineCame = new Promise((resolve) => { engineHeard = () => resolve(null); });

  // An opening read without the units' next turns, for which the engine would
  // play a turn: a file has none to hold against them, and the marks are
  // answered before the engine comes to that. The first turn's own answer
  // brings them.
  const withoutPaths = (target) => target.replace(/&paths=\d+/, "");
  // How long a baked world's file may still take once the engine has answered.
  // The engine is the slower way to it: it has to write the whole world out,
  // 0.2 s of a fast computer, and for most of these worlds that takes code of
  // the parts still on their way (beta/engine_halves.mjs). A file the site's
  // edge does not have at hand takes 0.2 to 0.6 s where it takes 0.1 s else, and
  // on a fast line the engine was there first (2027-01-01): turn 10 came at 1.7 s,
  // and with this wait it comes at 1.0 s.
  const WORLD_FILE_LATE_MS = 500;
  // The engine's answer or the baked one, whichever comes first, the file with
  // that start. (A world made ahead is on this computer, and its file is waited
  // for longer.) When the opening file wins, the page has its rules and map.
  // Ask the engine to remember the tiles for the next turn. The publish check
  // still compares both worlds whole. The gene program comes separately from
  // the engine.
  function askOpening(method, target, body) {
    const name = bakedAnswerFor(method, target);
    if (name === null) return ask(method, target, body);
    const {read, view, ahead} = baked;
    const check = name === "state" && OPENING_CHECK_WHOLE ? ask(method, withoutPaths(target), body) : null;
    const ready = check ? check.then(() => null, () => null) : engineCame.then(() => sleep(ahead ? NEXT_WORLD_READ_MS : WORLD_FILE_LATE_MS));
    return Promise.race([read, ready]).then((opening) => {
      if (!opening) return check || ask(method, target, body);
      if (name !== "state") return opening[name];
      const world = opening.state;
      report.opening = { seed: OPENING_SEED, baked: true, ms: Math.round(performance.now()) };
      if (check) {
        const drawn = JSON.stringify(world);
        check.then((answer) => {
          report.opening.checked = true;
          report.opening.differed = JSON.stringify(answer) !== drawn;
        }, () => {});
      } else {
        // Name the exact frame drawn. A seat, an older file without its
        // byte count, or an older engine still gets the whole answer. It
        // stays packed. Queue the request before handing the page its map.
        const marks = view == null && world.spectate === true && !world.finished &&
          world.seed === OPENING_SEED && world.turn === 1 && world.frame_sequence === 0 &&
          Number.isSafeInteger(opening.state_bytes) && opening.state_bytes > 0;
        const path = marks ? withoutPaths(target) + "&baked=" + world.seed + ":1:0:0" : target;
        const tiles = world.map?.tiles?.length || 0;
        ask(method, path, body, true).then((answer) => {
          report.fullMapFrames++;
          report.fullMapTiles += tiles;
          report.fullMapBytes += marks ? opening.state_bytes : answer.byteLength;
        }, () => {});
      }
      finishLoadingOnceDrawn();
      engineNoteSoon();
      return world;
    });
  }

  // How often a page left open looks for a build newer than its own. It asks
  // when a world has ended, and the front page's worlds end every 15 seconds:
  // asked each time, one open tab was 240 requests an hour that no cache may
  // answer, each a run of the site's Worker. On 2026-12-24 the site had spent
  // 75,000 of its 100,000 Worker requests for the day by noon UTC, and 18 open
  // tabs are enough for all of them. A lane is published at most twice an hour.
  // The first count is from the page's own load, which had the newest build.
  // The desktop app's local server is asked every time, as it always was.
  const SUCCESSOR_EVERY_MS = 10 * 60 * 1000;
  let successorAskedAt = 0;

  async function installedSuccessorBuild() {
    const now = performance.now();
    if (!LOCAL_DESKTOP_HOST && now - successorAskedAt < SUCCESSOR_EVERY_MS) return null;
    successorAskedAt = now;
    try {
      const [runtime, response] = await Promise.all([
        ask("GET", "/runtime", ""),
        networkFetch(new URL(`build.json?fresh=${Date.now()}`, here), {
          cache: "no-store",
        }),
      ]);
      if (!response.ok) return null;
      const manifest = await response.json();
      if (typeof runtime.commit !== "string" || typeof manifest.commit !== "string" ||
          runtime.commit === manifest.commit) return null;
      return manifest.commit;
    } catch (error) {
      return null;
    }
  }

  // The manifest belongs to the module this document loaded. Keep that first
  // reading even if a deployment replaces build.json underneath a long-lived
  // game; installedSuccessorBuild deliberately performs its own fresh reads
  // to notice that separate event.
  //
  // Read once, asked for while this script is still loading, and never
  // waited for. What it adds to an answer is the build marker's words (the
  // build's size and hour), and an answer that leaves before it has arrived
  // goes without them: the page reads them off every state, so the marker
  // fills in with the first frame after. It used to be waited for by every
  // answer, the opening world among them, and it is the one file of the page
  // a browser may never keep: on a visit with everything else in its cache
  // the first frame stood still for a round trip to the network, 0.3 s on a
  // line with 300 ms of latency (measured 2026-12-05) and as long as the
  // line is slow.
  let buildManifest = null;
  const runningBuildManifest = networkFetch(BUILD_URL, { cache: "no-store" })
    .then((response) => response.ok ? response.json() : null)
    .catch(() => null)
    .then((manifest) => (buildManifest = manifest && typeof manifest === "object" ? manifest : null));

  function reloadInstalledSuccessor(commit) {
    const target = new URL(window.location.href);
    // A pinned `game=` is the world that just ended. The newly installed
    // module starts the next default simulation, not a replay of that seed.
    target.searchParams.delete("game");
    target.searchParams.delete("instance");
    target.searchParams.set("build", commit);
    report.refreshingTo = commit;
    window.location.replace(target.href);
  }

  // ------------------------------------------------------- clock and finale

  let pace = 0;
  let paceNamed = false; // whether that is a pace anything asked for
  let paused = false;
  let finaleEndsAt = null;
  // Which hold the countdown belongs to, exactly as the socket server counts
  // its own: bumped when a hold starts or starts over, and published as
  // `restart_hold` so the viewer's clock re-anchors to a re-armed hold.
  let finaleHold = 0;

  // A result holds the screen for the selected interval and then the next
  // world opens. Reading it off each answer keeps the countdown attached to
  // the state the page is actually looking at, rather than to a timer running
  // beside it.
  async function withFinale(state) {
    if (!state || typeof state !== "object") return state;
    const configured = state.between_game_countdown_ms;
    if (typeof configured === "number" && FINALE_OPTIONS_MS.has(configured))
      betweenGameCountdownMs = configured;
    // A finished world is held whether or not it has a winner: a Tactics
    // battle that runs out its clock is drawn, and a draw once held the
    // published build's screen for ever because only a winner counted.
    const finished = state.finished === true || (state.winner !== undefined && state.winner !== null);
    // A paused result stays on screen for as long as it is paused, which is
    // what the page says and what a socket server does. Voiding the clock in
    // `/pace` alone was not enough: this ran on the very next poll and armed it
    // again, so the "paused" result was replaced ten seconds later anyway.
    if (!finished || paused) {
      finaleEndsAt = null;
      return state;
    }
    if (finaleEndsAt === null) {
      finaleEndsAt = performance.now() + betweenGameCountdownMs;
      finaleHold += 1;
    }
    const left = finaleEndsAt - performance.now();
    if (left > 0) {
      state.restart_in = Math.ceil(left / 1000);
      state.restart_in_ms = Math.ceil(left);
      state.restart_hold = finaleHold;
      return state;
    }
    finaleEndsAt = null;
    // Always on: the count ends in Last civ standing. The engine refuses it for a
    // draw and for a world whose cities are all one side's, and for one the
    // viewer has just played on by hand; those go the ordinary way below.
    if (alwaysPlayOn) {
      const live = await ask("POST", "/play-on", '{"mode":"last_civ_standing"}');
      if (live && !live.error) return live;
    }
    const successor = await installedSuccessorBuild();
    // That check crossed the network, and Last civ standing or a pause can land
    // while it is out. The world as it stands now decides, never the answer
    // this count began from: only a result still on the table is replaced.
    const current = await ask("GET", "/status", "");
    if (paused || current.finished !== true || current.seed !== state.seed) {
      return await ask("GET", "/state", "");
    }
    if (successor !== null) {
      reloadInstalledSuccessor(successor);
      return state;
    }
    return await ask("POST", "/next-game", "{}");
  }

  // ------------------------------------------------------------------ saves

  // A game is megabytes. In localStorage that was a game killer on two counts:
  // the whole browser gets about 5 MB there, which a Tiny map reached by about
  // turn 130, and the write was synchronous on the page's thread every turn.
  // IndexedDB holds as much as the disk will give it, and takes the save as the
  // bytes the engine produced, so nothing here parses or stringifies a world.
  // What the list needs is stored apart, so listing never loads a game.
  const SAVE_DB = "civvis-saves";
  const SAVE_META = "meta";
  const SAVE_BODY = "body";
  let saveDb = null;

  function saveDatabase() {
    if (saveDb === null) {
      saveDb = new Promise((resolve, reject) => {
        const opening = indexedDB.open(SAVE_DB, 1);
        opening.onupgradeneeded = () => {
          opening.result.createObjectStore(SAVE_META, { keyPath: "name" });
          opening.result.createObjectStore(SAVE_BODY);
        };
        opening.onsuccess = () => resolve(opening.result);
        opening.onerror = () => reject(opening.error);
      }).then(moveLegacySaves);
    }
    return saveDb;
  }

  function finished(transaction, value) {
    return new Promise((resolve, reject) => {
      transaction.oncomplete = () => resolve(value());
      transaction.onerror = () => reject(transaction.error);
      transaction.onabort = () => reject(transaction.error);
    });
  }

  function writeRecord(db, meta, bytes) {
    const transaction = db.transaction([SAVE_META, SAVE_BODY], "readwrite");
    transaction.objectStore(SAVE_META).put(meta);
    transaction.objectStore(SAVE_BODY).put(bytes, meta.name);
    return finished(transaction, () => meta);
  }

  // What a save written before this change left behind. It moves once, and the
  // localStorage copy goes only after IndexedDB has confirmed it holds the game.
  async function moveLegacySaves(db) {
    const keys = [];
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (key && key.startsWith(SAVE_PREFIX)) keys.push(key);
    }
    for (const key of keys) {
      const text = localStorage.getItem(key);
      try {
        const held = JSON.parse(text);
        const game = held.game ?? held;
        await writeRecord(db, {
          name: key.slice(SAVE_PREFIX.length),
          turn: game.turn ?? 0,
          civ: game.players?.[game.human_seats?.[0] ?? 0]?.civ ?? null,
          difficulty: game.difficulty ?? null,
          savedAt: Date.now(),
        }, UTF8_ENCODER.encode(text));
        localStorage.removeItem(key);
      } catch (error) {
        // A half-written entry is not a save. It stays where it is and costs
        // nothing here; the list no longer reads that storage.
      }
    }
    return db;
  }

  async function storedSaves() {
    const db = await saveDatabase();
    const reading = db.transaction(SAVE_META).objectStore(SAVE_META).getAll();
    const saves = await new Promise((resolve, reject) => {
      reading.onsuccess = () => resolve(reading.result);
      reading.onerror = () => reject(reading.error);
    });
    return saves.sort((a, b) => (b.savedAt ?? 0) - (a.savedAt ?? 0));
  }

  async function readSave(name) {
    const db = await saveDatabase();
    const reading = db.transaction(SAVE_BODY).objectStore(SAVE_BODY).get(name);
    return new Promise((resolve, reject) => {
      reading.onsuccess = () => resolve(reading.result ?? null);
      reading.onerror = () => reject(reading.error);
    });
  }

  // The world a save belongs to, as the last answer described it. Reading it
  // back out of the save would mean parsing the thing this exists to avoid.
  const seenWorld = { turn: 0, civ: null, difficulty: null, over: false };
  // Which game a save is of: another at every new world, and a loaded one's own.
  let gameKey = `${Date.now()}-0`;
  const anotherGame = () => { gameKey = `${Date.now()}-${games}`; };
  function noteWorld(answer) {
    if (answer && typeof answer.spectate === "boolean" && typeof answer.turn === "number")
      onTable = { seed: answer.seed, turn: answer.turn, played: !answer.spectate };
    // The seat at the keyboard is always the first player.
    if (!answer || answer.spectate !== false || typeof answer.turn !== "number") return;
    seenWorld.turn = answer.turn;
    if (answer.difficulty) seenWorld.difficulty = answer.difficulty;
    const civ = answer.players?.[0]?.civ;
    if (civ) seenWorld.civ = civ;
    seenWorld.over = typeof answer.winner === "number";
  }

  async function writeSave(name) {
    const game = games;
    const asked = { ...seenWorld, game: gameKey };
    const bytes = await ask("GET", "/save", "", true);
    // What came meanwhile is of the same world, or of a game begun since.
    const seen = game === games ? { ...seenWorld, game: gameKey } : asked;
    try {
      const db = await saveDatabase();
      if (name === AUTOSAVE_NAME) await keepWhatItReplaces(db, seen);
      await writeRecord(db, { name, ...seen, savedAt: Date.now(), bytes: bytes.byteLength }, bytes);
    } catch (error) {
      return { error: `there is no room to save ${name}: ${error.message}` };
    }
    if (game === games) lastSave = { name, turn: seenWorld.turn };
    return { error: null, name, turn: seenWorld.turn };
  }

  // The first turn of a new game took the place of the last game's autosave,
  // the only copy there was of it. It is kept under a name of its own instead.
  // So is a turn further on in the same game: turn 50 loaded and one unit moved
  // there took the place of turn 80 (2026-12-27). Of those the furthest stays.
  function keepWhatItReplaces(db, seen) {
    const transaction = db.transaction([SAVE_META, SAVE_BODY], "readwrite");
    const meta = transaction.objectStore(SAVE_META), body = transaction.objectStore(SAVE_BODY);
    const last = meta.get(AUTOSAVE_NAME), later = meta.get(LATER_NAME);
    later.onsuccess = () => {
      const held = last.result, kept = later.result;
      if (!held || held.over || !(held.turn > 1)) return;
      const same = held.game === seen.game;
      if (same && (held.turn <= seen.turn || (kept && kept.game === held.game && kept.turn >= held.turn))) return;
      const name = same ? LATER_NAME : EARLIER_NAME;
      const bytes = body.get(AUTOSAVE_NAME);
      bytes.onsuccess = () => {
        meta.put({ ...held, name });
        body.put(bytes.result, name);
      };
    };
    return finished(transaction, () => null);
  }

  // --------------------------------------------- a game a reload would end
  //
  // The engine is in this page, so a reload, a closed tab or a phone that
  // wants its memory back ends the game. The engine says when a turn the
  // player ended is due a save (`autosave_due`), and of the turns a Civ AI
  // plays for the player it says nothing: a game taken to turn 138 in the AI
  // Debugger had no save at all, and a reload opened another world with no
  // word of it (2026-12-27). So a played game that has moved on is saved once
  // its turns stop coming, and every so often while they come. Looking back
  // at a turn already played is not moving on: the save stays at the furthest.
  //
  // So are the orders of a turn under way. The save due at its top holds none
  // of them, and a phone that dropped the page, or a pull down that reloaded
  // it, took back all that was ordered since (2026-12-27). Those of turn 1 are
  // not: a game nobody has gone on with does not take the last one's place.
  const ORDERS = new Set(["/action", "/travel", "/city-focus", "/city-citizen"]);
  const SAVE_QUIET_MS = 1500;
  const SAVE_AT_LEAST_MS = 20000;
  const LOOKS_BACK = new Set(["back", "forward", "jump", "walk", "restart", "undo", "goto_save"]);
  let saveTimer = 0;
  let unsavedSince = null;

  function saveNow() {
    clearTimeout(saveTimer);
    if (unsavedSince === null) return;
    unsavedSince = null;
    autosave();
  }

  // The menu says that a game saves itself every turn. Where the browser has no
  // room for it, or keeps nothing for this page, the player is told, once.
  let saidUnsaved = false;
  function autosave() {
    writeSave(AUTOSAVE_NAME).then((done) => {
      if (!done.error || saidUnsaved) return;
      saidUnsaved = true;
      const { card, button } = noteCard("civvis-unsaved", "This game is not being saved",
        "Your browser has no room for a saved game, or does not let this page keep one. If you close or reload the page, the game is lost.");
      card.setAttribute("role", "alert");
      button("Play on", () => card.remove());
    }).catch(() => {}); // the engine has stopped, which says so itself
  }

  // `before` is the world as the page last heard of it, ahead of this answer.
  function saveWhenQuiet(path, asked, before, answer) {
    const ordered = ORDERS.has(path);
    if (!GOES_ON || halvesHeld || forks.length || !onTable || !onTable.played || (!ordered && path !== "/debug" && path !== "/autoplay") ||
        !answer || (answer.error && path !== "/travel") || answer.turn === undefined) return; // a walk has gone as far as it could
    const furthest = lastSave ? lastSave.turn : 1;
    if (ordered) {
      // A turn that has just opened is saved as it is, with what was owed.
      if (answer.autosave_due != null) { unsavedSince = null; clearTimeout(saveTimer); return; }
      if (answer.turn <= 1 || answer.turn < furthest) return;
    } else {
      const onward = answer.turn > (before && before.seed === answer.seed ? before.turn : 1);
      if (answer.turn <= furthest && !(onward && !LOOKS_BACK.has(asked.op))) return;
    }
    const now = Date.now();
    if (unsavedSince === null) unsavedSince = now;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(saveNow, Math.max(0, Math.min(SAVE_QUIET_MS, unsavedSince + SAVE_AT_LEAST_MS - now)));
  }
  // A phone may never come back to a page it puts away.
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") saveNow(); });

  // The page that opens on a new world says that the last game is still there.
  const COMES_BACK_WITHIN_MS = 30 * 24 * 3600 * 1000;
  const LOOK_FOR_IT_MS = 1200; // the world is drawn first
  let comeback = "due"; // then its card, while that is up

  function sinceWords(at) {
    const minutes = Math.floor((Date.now() - at) / 60000);
    if (minutes < 1) return "just now";
    const [count, unit] = minutes < 60 ? [minutes, "minute"] : minutes < 1440 ? [Math.floor(minutes / 60), "hour"] : [Math.floor(minutes / 1440), "day"];
    return `${count} ${unit}${count === 1 ? "" : "s"} ago`;
  }

  function offerLastGame() {
    if (comeback instanceof Element && onTable && onTable.turn > 1) { comeback.remove(); comeback = null; }
    if (comeback !== "due" || !onTable) return;
    comeback = null; // of the world the page opens on, and of no later one
    if (GOES_ON && onTable.played && onTable.turn <= 1) setTimeout(lookForLastGame, LOOK_FOR_IT_MS);
  }

  async function lookForLastGame() {
    const last = (await storedSaves().catch(() => []))[0]; // no storage, no game kept in it
    if (!last || last.over || last.game === gameKey || !(last.turn > 1) || Date.now() - last.savedAt > COMES_BACK_WITHIN_MS ||
        !onTable || !onTable.played || onTable.turn > 1 || typeof window.loadSave !== "function") return;
    const { card, button } = noteCard("civvis-comeback", "Your last game is still here",
      `${last.civ ? `${last.civ}, turn` : "Turn"} ${last.turn}, saved ${sinceWords(last.savedAt)}. You can play on from that turn, but not go back before it. It also stays in Saved games, under Game setup.`);
    card.setAttribute("role", "status");
    const close = () => { card.remove(); comeback = null; };
    button("Continue that game", () => { close(); window.loadSave(last.name); });
    button("Play the new game", close);
    comeback = card;
  }

  // ------------------------------------------------ an engine that has stopped
  //
  // An error in the engine ends it, and nothing it is asked after that is
  // answered (`worker.js`, `stopped`). The page was handed each refusal as if it
  // were a world, could not draw it and asked again, for ever: a watched world
  // stood still under a running clock with nothing said, and a played game was
  // lost with its autosave lying beside it (2026-12-26).
  //
  // So the thread starts the same engine again, with nothing to download, and
  // it is given a world: a played game its last save, a watched one another
  // world on the same settings. What the page had asked for is answered with
  // that world, and a card says what happened and offers to report it. A page
  // whose engine holds more than the one world, or that has been stopped
  // STOPS_MOST times within a minute, is given the card alone, with a button
  // that opens the page anew.
  const STOPS_MOST = 4;
  const STOPS_WITHIN_MS = 60000;
  const STOP_CARD_MS = 30000;
  const GOES_ON = PANE === null && (PAGE_MODE === null || PAGE_MODE === "watch" || PAGE_MODE === "play");
  // The requests that are answered with a world.
  const GIVES_A_WORLD = new Set(["/state", "/action", "/travel", "/step", "/autoplay", "/play-on", "/new",
    "/load", "/pace", "/view"]);
  const stops = [];
  // The settings the world was asked for on, where any were named; its last
  // save; what the page last heard of it; and how many games there have been.
  let lobby = OPENING_PRESET;
  let lastSave = null;
  let onTable = null;
  let games = 0; // a save under way when the game changed is not the new one's
  // Whether a half of a split asks this page's engine for a world of its own.
  let halvesHeld = false;
  let takingOver = null; // while another engine is on its way: whether one came
  let overForGood = false;

  function refusal(error, stopped) {
    const failure = new Error(error);
    failure.stopped = stopped === true;
    return failure;
  }

  function engineStopped(error) {
    if (takingOver || overForGood) return;
    const world = onTable;
    report.stopped = { error, seed: world && world.seed, turn: world && world.turn };
    console.error(`CIVVIS: the engine stopped: ${error}`);
    dropAhead(false);
    dropTurnAhead();
    endPausedHolds();
    finaleEndsAt = null;
    const now = Date.now();
    stops.push(now);
    while (stops[0] < now - STOPS_WITHIN_MS) stops.shift();
    // Nothing else it was asked is coming either.
    for (const [id, waiting] of pending) {
      if (waiting.on && waiting.on !== worker) continue;
      pending.delete(id);
      waiting.reject(refusal(error, true));
    }
    takingOver = takeOver(world).catch(() => null).then((how) => {
      takingOver = null;
      overForGood = how === null;
      sayStopped(error, world, how);
      if (how !== null && world && world.played) showWorld();
      return how !== null;
    });
  }

  // A watching page asks for its world all the time, a played one only with
  // the player's next move: where the engine stopped over something else (the
  // autosave behind a turn), the page would show the turn that was lost.
  // `render` and `adoptTiles` are the viewer's own (web/assets/app.js).
  async function showWorld() {
    const state = await window.fetch("/state").then((answer) => answer.json());
    if (state.error || typeof window.render !== "function" || typeof window.adoptTiles !== "function") return;
    window.render(window.adoptTiles(state));
  }

  // ------------------------------------------------ the next turn, played ahead
  //
  // In a played game every rival moves when the person ends the turn, and the
  // person waited for all of them: 40 ms at turn 40 on a fast computer, 150
  // at turn 125, and several times that on a slow one or at a large table.
  // Before that the engine stood idle, for as long as the person looked at
  // the map.
  //
  // So once the page says that nothing is left to order (`civvisTurnReady`,
  // called by `drawTurnLoop` in web/assets/app.js), or that the person steps
  // the AI Debugger a turn at a time (`debugStep`), the turn is ended on a
  // fork (`forkOf`). When the person then ends it with the very request the
  // fork was given, the answer is the fork's, and the fork is the page's
  // engine from there on. A fork is the engine's memory, byte for byte, and
  // the engine reads nothing else, so it is the turn the engine would have
  // played: rivals, chance, saved game and all.
  //
  // Anything asked of the engine in between that may change the world drops
  // the fork (`keepsTurnAhead`), and so does an answer that gives the page
  // another list of tiles, since the request names the list (`tiles_held`).
  // What does not work out costs nothing but the other core: the engine
  // itself has not moved, and plays the turn as it always did.
  //
  // `?turnahead=0` turns it off, which is how its effect is measured. A phone
  // never does it. A fork is as much memory again as the engine holds, which
  // is 60 MB on turn 20 and 220 by 120: on a computer of 4 GB the two together
  // stay within what the page lets one engine keep there (`smallMB`,
  // web/assets/app_debugger.js), so late in a long game it does without.
  const TURN_AHEAD = GOES_ON && new URL(window.location.href).searchParams.get("turnahead") !== "0" &&
    (navigator.hardwareConcurrency || 0) >= 2 && (navigator.deviceMemory || 8) >= 4 &&
    !/iPhone|iPad|Android/.test(navigator.userAgent) &&
    !(/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1); // an iPad that says it is a Mac
  const TURN_AHEAD_ROOM = (navigator.deviceMemory || 8) > 4 ? Infinity : 384 * 1048576;
  // Orders come in bursts: units walked on as a turn opens, a city's queue.
  const TURN_AHEAD_AFTER_MS = 60;
  // A map that is being dragged wants the core that would play the turn, where
  // there are two or three: the turn waits until the hand is off it.
  const TURN_AHEAD_GIVES_WAY = navigator.hardwareConcurrency < 4;
  // Forks in one turn that the person then went on giving orders after, and
  // forks in a row that could not be made or stopped: then no more of them.
  const TURN_AHEAD_UNUSED_MOST = 4;
  const TURN_AHEAD_FAILED_MOST = 3;
  let turnSoon = null; // { body, timer }: about to be played
  let turnAhead = null; // being copied, being played, or played
  let turnOpening = null; // while the person's End Turn is answered by a fork
  let turnAheadOf = null; // the turn the count below is of
  let turnAheadUnused = 0;
  let turnAheadFailed = 0;
  report.turnAheadPlayed = 0; // turns a fork has played
  report.turnAheadHits = 0;   // and those the person then ended just so
  report.turnAheadMisses = 0;

  // The requests that leave the world as it is (`only_reads`, src/server/panes.rs),
  // but for a read that names the frame it holds: that one asks for the next.
  function keepsTurnAhead(method, path) {
    if (method === "GET") return !/[?&]have=/.test(path);
    return path === "/route" || path === "/forecast" || path === "/shop" || path === "/intel";
  }

  function dropTurnAhead() {
    if (turnSoon) { clearTimeout(turnSoon.timer); turnSoon = null; }
    if (!turnAhead) return;
    const held = turnAhead;
    turnAhead = null;
    held.gone = true;
    report.turnAheadMisses++;
    turnAheadUnused++;
    if (held.engine) letTurnGo(held.engine);
  }

  function letTurnGo(engine) {
    release(engine, "that turn was not the one played");
    meters.delete(engine);
  }

  // The page has nothing left to order, and would end the turn with `body`.
  // It says so each time it draws the button.
  window.civvisTurnReady = (body, path = "/action", handOnMap = null) => {
    const now = turnAhead || turnSoon;
    if (!TURN_AHEAD || (now && now.body === body && now.path === path)) return;
    dropTurnAhead();
    const soon = turnSoon = { body, path, timer: 0 };
    const play = () => {
      if (TURN_AHEAD_GIVES_WAY && handOnMap?.(performance.now())) { soon.timer = setTimeout(play, TURN_AHEAD_AFTER_MS); return; }
      turnSoon = null;
      playTurnAhead(body, path);
    };
    soon.timer = setTimeout(play, TURN_AHEAD_AFTER_MS);
  };

  function playTurnAhead(body, path) {
    if (takingOver || turnOpening || overForGood || halvesHeld || forks.length || !onTable || !onTable.played ||
        document.visibilityState === "hidden" || turnAheadFailed >= TURN_AHEAD_FAILED_MOST) return;
    const turn = `${onTable.seed}:${onTable.turn}`;
    if (turnAheadOf !== turn) { turnAheadOf = turn; turnAheadUnused = 0; }
    if (turnAheadUnused >= TURN_AHEAD_UNUSED_MOST) return;
    if (2 * (meters.get(worker)?.bytes || 0) > TURN_AHEAD_ROOM) return;
    const held = turnAhead = { body, path, engine: null, playing: false, answer: null, gone: false };
    held.answer = forkOf(worker, held).then((engine) => {
      if (!engine || held.gone) return null;
      held.playing = true;
      return tell(engine, { method: "POST", path, body, wasmUrl: WASM_URL, seed: OPENING_SEED }, [], path, true);
    });
    held.answer.then((bytes) => {
      if (bytes) report.turnAheadPlayed++;
      else if (turnAhead === held) turnAhead = null;
    }, () => {
      if (!held.gone) turnAheadFailed++;
      if (turnAhead === held) { turnAhead = null; if (held.engine) letTurnGo(held.engine); }
    });
  }

  // The person ends the turn: the fork's answer, where a fork is playing it or
  // has. One that is still being made is behind an engine that starts now.
  function takeTurnAhead(method, target, body) {
    const held = turnAhead;
    if (!held?.playing || method !== "POST" || target !== held.path || held.body !== body) return null;
    turnAhead = null;
    const was = worker;
    const opened = held.answer.then((bytes) => {
      const answer = JSON.parse(UTF8_DECODER.decode(bytes));
      held.engine.onerror = was.onerror;
      worker = held.engine;
      report.turnAheadHits++;
      turnAheadFailed = 0;
      // The engine before it is let go behind whatever it was still asked.
      const done = () => letTurnGo(was);
      tell(was, { method: "GET", path: "/runtime", body: "", wasmUrl: WASM_URL, seed: OPENING_SEED }, [], "/runtime", true)
        .then(done, done);
      return answer;
    }, () => {
      letTurnGo(held.engine);
      return tell(was, { method, path: target, body, wasmUrl: WASM_URL, seed: OPENING_SEED }, [], target, false);
    });
    // Whatever is asked meanwhile is asked of the engine that has the new turn.
    const settled = () => { turnOpening = null; };
    turnOpening = opened.then(settled, settled);
    return opened;
  }

  // Another engine with a world in it. Says which: "save", "new", or null.
  async function takeOver(world) {
    if (!GOES_ON || halvesHeld || forks.length || stops.length >= STOPS_MOST) return null;
    // Asked of the thread itself: what the page asks waits for this (`ask`).
    const fresh = () => tell(worker, { fork: "fresh" }, [], "/forks", true);
    const put = (path, body, raw = false) => tell(worker,
      { method: "POST", path, body, wasmUrl: WASM_URL, seed: OPENING_SEED }, [], path, raw);
    await fresh();
    let how = null;
    if (world && world.played && lastSave) {
      const held = await readSave(lastSave.name).catch(() => null);
      const loaded = held && await put("/load", `{"game":${UTF8_DECODER.decode(held)}}`).catch(() => null);
      if (loaded && !loaded.error) how = "save";
      else await fresh();
    }
    if (how === null) {
      // The same seed would come to the same error.
      OPENING_SEED = Math.floor(Math.random() * 0xffffffff) + 1;
      games += 1;
      anotherGame();
      lastSave = null;
      const made = await put("/new",
        JSON.stringify({ ...lobby, seed: OPENING_SEED, paused, force: true, state: false }));
      if (made.error) throw new Error(made.error);
      how = "new";
    }
    await put("/pace", JSON.stringify({ ...(paceNamed ? { ms: pace } : {}), paused, state: false,
      between_game_countdown_ms: betweenGameCountdownMs, always_play_on: alwaysPlayOn }), true);
    return how;
  }

  // A card over the foot of the page: a heading, a line, and what to press.
  function noteCard(id, heading, words) {
    const card = document.createElement("div");
    card.id = id;
    card.className = "civvis-note-card";
    const line = (tag, text) => card.appendChild(Object.assign(document.createElement(tag), { textContent: text }));
    line("b", heading);
    line("p", words);
    const buttons = card.appendChild(document.createElement("div"));
    const button = (text, press) => {
      const made = buttons.appendChild(Object.assign(document.createElement("button"), { type: "button", textContent: text }));
      made.addEventListener("click", () => press(made));
      return made;
    };
    if (!style.isConnected) document.head.appendChild(style);
    document.body.appendChild(card);
    return { card, button };
  }

  let stopCard = null;
  function sayStopped(error, world, how) {
    if (stopCard) stopCard.remove();
    if (comeback instanceof Element) { comeback.remove(); comeback = null; }
    const { card, button } = noteCard("civvis-stopped", "An error in CIVVIS stopped this game",
      how === "save" ? `You are back at its last save, turn ${lastSave.turn}.`
        : how === null ? "Start again to open a new one. Your saved games are kept."
          : world && world.played ? "It had no save to go back to, so this is a new game."
            : "This is a new one, on the same settings.");
    stopCard = card;
    card.setAttribute("role", "alert");
    if (how === null) button("Start again", () => window.location.reload());
    button("Report the error", (pressed) => reportStop(pressed, error, world))
      .title = "Sends the error, the turn and the game's settings to the project's public list of problems. Nothing about you or your computer.";
    button("Close", () => card.remove());
    // A world nobody plays may have nobody there to close it.
    if (how === "new" && !(world && world.played)) setTimeout(() => card.remove(), STOP_CARD_MS);
  }

  // Sent by the site itself, as the home page's report form is (`fileReport`,
  // beta/_worker.js), or on GitHub's own form where that cannot be had.
  async function reportStop(pressed, error, world) {
    pressed.disabled = true;
    const title = `The engine stopped: ${error.replace(/\s+/g, " ")}`.slice(0, 140);
    const details = [
      "Sent from the card the page shows when its engine stops.", `Error: ${error}`,
      world ? `Seed ${world.seed}, turn ${world.turn}, ${world.played ? "played" : "watched"}` : "Before its first world",
      `Page: ${window.location.pathname}`, `Settings asked for: ${lobby ? JSON.stringify(lobby) : "none"}`,
    ].join("\n\n").slice(0, 4900);
    let filed = null;
    try {
      const answer = await networkFetch(new URL("report", here), {
        method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ kind: "issue", title, details, reporter: "anonymous", device: "", website: "" }),
      });
      if (answer.ok) filed = await answer.json();
    } catch (_) {}
    const link = document.createElement("a");
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    link.textContent = filed ? "Reported. Thank you." : "Open GitHub's form with it";
    link.href = filed ? filed.url || "https://civvis.ai/github/issues"
      : `https://civvis.ai/github/issues/new?${new URLSearchParams({ title, body: details })}`;
    pressed.replaceWith(link);
  }

  // --------------------------------------------------------------- dispatch

  // An engine answer, as the `Response` the page's `fetch` expects.
  //
  // The answer is already an object here: it was parsed once, off the bytes
  // the worker sent. It used to be turned back into text for the `Response`
  // and parsed a second time by the page — a megabyte and a half at boot, a
  // few hundred kilobytes every turn after, all on the thread that paints.
  // The page reads these with `.json()`, so that is answered with the object
  // itself; `.text()` still gives the text to anything that wants it.
  function json(value) {
    const response = new Response(null, {
      status: 200,
      headers: { "Content-Type": "application/json" },
    });
    response.json = () => Promise.resolve(value);
    response.text = () => Promise.resolve(JSON.stringify(value));
    response.clone = () => json(value);
    return response;
  }

  async function serve(method, target, body) {
    const path = target.split("?")[0];
    const parsed = body ? safeParse(body) : {};
    const changes = !keepsReadAhead(method, path, parsed);
    if (changes) { dropAhead(false); endPausedHolds(); }
    // An opening is of the world as it was made, and that one plays from here.
    if (changes || /[?&]have=/.test(target)) baked = null;

    // The routes that need storage the engine cannot reach.
    if (method === "GET" && path === "/saves") {
      try {
        return json({ saves: await storedSaves() });
      } catch (error) {
        return json({ saves: [], error: `saves are unavailable: ${error.message}` });
      }
    }

    if (method === "POST" && path === "/save") {
      const name = String(parsed.name || "");
      if (!/^[A-Za-z0-9_-]+$/.test(name)) {
        return json({ error: "a save name is letters, digits, - and _" });
      }
      return json(await writeSave(name));
    }

    if (method === "POST" && path === "/load" && parsed.name) {
      const name = String(parsed.name);
      const held = await readSave(name);
      if (held === null) return json({ error: `there is no save called ${parsed.name}` });
      // Spliced, not parsed: the engine reads this request, and nothing on the
      // page needs to look inside the game on its way there.
      const game = UTF8_DECODER.decode(held);
      const loaded = await ask("POST", "/load", `{"game":${game}}`);
      if (loaded && !loaded.error) {
        games += 1;
        anotherGame();
        gameKey = ((await storedSaves().catch(() => [])).find((save) => save.name === name) || {}).game || gameKey;
        lastSave = { name, turn: loaded.turn };
      }
      noteWorld(loaded);
      offerLastGame();
      return json(loaded);
    }

    // The world asked for is the one on the table before it is made: an error
    // in the making of it is followed by another on those settings.
    const replaced = method === "POST" && path === "/new" ? [lobby, lastSave, onTable] : null;
    if (replaced) {
      games += 1;
      [lobby, lastSave, onTable] = [parsed, null, { seed: parsed.seed, turn: 0, played: parsed.spectate === false }];
    }

    if (method === "POST" && path === "/pace") {
      if (typeof parsed.ms === "number") { pace = parsed.ms; paceNamed = true; }
      if (typeof parsed.between_game_countdown_ms === "number" &&
          FINALE_OPTIONS_MS.has(parsed.between_game_countdown_ms)) {
        // Changed while a result is being held: the new length counts from
        // now, exactly as the socket server re-arms its own hold. A shorter
        // choice asks for the next world sooner, not for it this instant.
        const changed = betweenGameCountdownMs !== parsed.between_game_countdown_ms;
        betweenGameCountdownMs = parsed.between_game_countdown_ms;
        if (changed && finaleEndsAt !== null) { finaleEndsAt = performance.now() + betweenGameCountdownMs; finaleHold += 1; }
      }
      if (typeof parsed.always_play_on === "boolean") alwaysPlayOn = parsed.always_play_on;
      if (typeof parsed.paused === "boolean") {
        paused = parsed.paused;
        // Pausing voids a running countdown, exactly as it does on a socket.
        if (paused) finaleEndsAt = null;
      }
      // A page that changed how it watches may ask differently from here on,
      // so a read-ahead that had stopped guessing starts again.
      aheadMispredicted = 0;
      pausedPictureDue = paused && parsed.state === false;
      return json(withAlwaysPlayOn(await ask("POST", "/pace", body)));
    }

    // A spectator asking for the next turn. On a socket this request is held
    // until a stepper thread has played past the frame the page named; here
    // the request *is* the step, so the wait that paces it happens after.
    // A turn button's own picture (`seek=1`, app_setup.js) is of a turn that
    // has been played already, so it is not held, paced or read past.
    const sought = /[?&]seek=1/.test(target);
    const wantsNextTurn = !sought && path === "/state" && /[?&]have=/.test(target);
    if (wantsNextTurn) report.paints++;
    if (wantsNextTurn && paused) {
      if (!pausedPictureDue) await pausedHold();
      pausedPictureDue = false;
    }

    const started = performance.now();
    const worldRead = method === "GET" && path === "/state";
    const pausedKey = wantsNextTurn && paused
      ? `${queryValue(target, "have") || ""}|${queryValue(target, "think") || ""}|${queryValue(target, "sight") || ""}|${queryValue(target, "planet") || ""}|${queryValue(target, "paths") || ""}`
      : null;
    const reusedPaused = pausedKey !== null && pausedAnswer !== null && pausedAnswer.key === pausedKey;
    let answer = reusedPaused
      ? clonePausedAnswer(pausedAnswer.answer)
      : await ((worldRead && takeAhead(target)) || takeTurnAhead(method, target, body) || askOpening(method, target, body));
    if (!reusedPaused && pausedKey !== null && paused && answer &&
        answer.paused === true && !answer.error && answer.autosave_due == null) {
      pausedAnswer = { key: pausedKey, answer: clonePausedAnswer(answer) };
    } else if (!paused || (worldRead && answer && answer.paused === false)) {
      pausedAnswer = null;
    }
    // The page's own read of the world — the watching loop's, or the read it
    // opens on — and so the one whose successor it will ask for next. The
    // planet's geometry is read through `/state` too and is neither.
    if (worldRead && !sought && (wantsNextTurn || /[?&]painted=/.test(target))) {
      // The opening read names a thought whatever the page shows (its baked
      // answer is found by it), so it does not say that one is read.
      readAhead(answer, wantsNextTurn ? queryValue(target, "think") : null, queryValue(target, "sight") === "tiles", queryValue(target, "paths"));
    }
    // Playing on sets the engine's pause from its own request, so this clock
    // has to be told, or the resumed world is priced and held as a paused one.
    if (path === "/play-on" && typeof answer?.paused === "boolean") paused = answer.paused;
    if (replaced && answer && answer.error) [lobby, lastSave, onTable] = replaced;
    else if (replaced) { anotherGame(); unsavedSince = null; clearTimeout(saveTimer); }
    const before = onTable;
    noteWorld(answer);
    if (method === "POST") saveWhenQuiet(path, parsed, before, answer);
    offerLastGame();
    report.requests++;
    if (answer && typeof answer.turn === "number") {
      report.lastTurn = answer.turn;
      // Counted per world: a new game restarts at turn one, and turns already
      // seen in the world before it must not make the new one look replayed.
      const stamp = `${answer.seed}:${answer.turn}`;
      if (!report.seenTurns.has(stamp)) {
        report.seenTurns.add(stamp);
        report.turns = report.seenTurns.size;
      }
    }
    if (wantsNextTurn && !paused) {
      // The engine prices the frame it just played: a seat's share of the
      // whole-turn budget, so Blitz here is the socket server's two turns a
      // second whether the frame is one army of two or one seat of twenty.
      // Waiting the whole `pace` per frame was wrong twice over — every seat
      // frame charged the full turn budget, and until a hand touched the
      // control this clock still held its opening zero while the module
      // reported Blitz, so the exhibition ran unpaced under a Blitz label.
      // An engine too old to price frames keeps the prior whole-pace wait.
      const budget = answer && typeof answer.frame_budget_ms === "number"
        ? answer.frame_budget_ms : pace;
      const owed = budget - (performance.now() - started);
      if (owed > 0) await sleep(owed);
    }

    // Only a world-state response is allowed to start, advance, or clear the
    // finale clock. The viewer asks for metadata such as `/runtime` while the
    // result is on screen; those answers have no `winner` field and used to
    // clear the countdown on every poll, leaving the finished world forever.
    if (path === "/state") answer = await withFinale(answer);
    if (path === "/machine-metrics") answer = meteredHomes(answer);

    // Civ 6 autosaves at the top of every turn and so does the desktop build.
    // The engine cannot, so it says when one is due and the page keeps it.
    if (answer && answer.autosave_due !== undefined && answer.autosave_due !== null) {
      const turn = answer.autosave_due;
      delete answer.autosave_due;
      autosave();
      // The page reads `autosaved` — the field the desktop build sets once the
      // write succeeded. The write here is deliberately not awaited: a turn is
      // not held up by storage.
      answer.autosaved = turn;
    }
    return json(withPublishedBuild(withAlwaysPlayOn(answer)));
  }

  // The count is this file's, so what it ends in is said here and not by the
  // engine: on every state, as a socket server says its own.
  function withAlwaysPlayOn(answer) {
    if (answer && typeof answer.between_game_countdown_ms === "number") answer.always_play_on = alwaysPlayOn;
    return answer;
  }

  function safeParse(text) {
    try {
      return JSON.parse(text) || {};
    } catch (error) {
      return {};
    }
  }

  // ------------------------------------------------------- the interception

  // Publication records the page's download after `wasm-opt` and brotli have
  // finished. Rust cannot truthfully bake that size into the module itself:
  // changing the embedded number changes the file, and optimization happens
  // afterwards. So the manifest beside this file says it, and what it says is
  // attached only when it names the same revision as the running module.
  // That prevents a page caught during a deployment from showing the
  // successor's size or hour. An answer made before the manifest has been
  // read is left as the engine gave it (`buildManifest`).
  function withPublishedBuild(answer) {
    const build = buildManifest;
    if (!build || !answer || typeof answer !== "object") return answer;
    const runningCommit = answer.server_commit ?? answer.commit;
    if (typeof build.commit !== "string" || build.commit !== runningCommit) return answer;
    const ofServer = Object.prototype.hasOwnProperty.call(answer, "server_commit");
    const ofBuild = Object.prototype.hasOwnProperty.call(answer, "commit");
    if (ofServer && Number.isSafeInteger(build.wasm_bytes) && build.wasm_bytes > 0) {
      answer.server_wasm_bytes = build.wasm_bytes;
    }
    // When the module was built is the manifest's to say, for the same reason
    // as its size. Published builds no longer stamp the hour into the module:
    // those few bytes gave an unchanged engine a new address on every
    // deployment, and each visitor downloaded and compiled all of it again.
    // A module that does carry its own stamp keeps it.
    const builtAt = build.built_at;
    if (typeof builtAt === "string" && builtAt) {
      if (ofServer && (answer.server_built_at === null || answer.server_built_at === undefined)) {
        answer.server_built_at = builtAt;
      }
      if (ofBuild && (answer.built_at === null || answer.built_at === undefined)) {
        answer.built_at = builtAt;
      }
    }
    // The Build size a visitor is shown is what their browser downloads for
    // the game: every file of the page, compressed as it is served. A
    // manifest from before that was recorded still names the module.
    const download = build.download_bytes;
    const counted = Number.isSafeInteger(download) && download > 0;
    const bytes = counted ? download : build.wasm_bytes;
    const kind = counted ? "download" : "WASM";
    if (!Number.isSafeInteger(bytes) || bytes <= 0) return answer;
    if (ofServer) {
      answer.server_artifact_bytes = bytes;
      answer.server_artifact_kind = kind;
    }
    if (ofBuild) {
      answer.artifact_bytes = bytes;
      answer.artifact_kind = kind;
    }
    report.artifactBytes = bytes;
    return answer;
  }

  window.fetch = function (input, options) {
    const options_ = options || {};
    const target = typeof input === "string" ? input : (input && input.url) || "";
    let path;
    if (target.charCodeAt(0) === 47 && target.charCodeAt(1) !== 47 &&
        !target.includes("#") && !target.includes("..") && !target.includes("\\")) {
      const q = target.indexOf("?");
      path = q < 0 ? target : target.slice(0, q);
    } else {
      try {
        path = new URL(target, window.location.href).pathname;
      } catch (error) {
        return networkFetch(input, options);
      }
    }

    if (!ENGINE_ROUTES.has(path)) return networkFetch(input, options);
    if (takingOver) return takingOver.then(() => window.fetch(input, options));
    if (overForGood) return sleep(5000).then(() => json({ error: report.stopped.error }));

    const method = (options_.method || (input && input.method) || "GET").toUpperCase();
    // The engine is given the request target rather than the URL: several
    // routes read their parameters straight off the query string.
    const relative = target.startsWith("http") ? path + new URL(target).search : target;
    const fork = forkNamed(relative);
    const asked = () => {
      sendOpeningSettings();
      // A fork answers for itself, and making forks is this file's own
      // work: neither is a request to the page's engine.
      if (fork !== null) return askFork(fork, method, options_.body || "").then(json);
      // A world's scout answers for the world it was forked from.
      const scout = scoutNamed(relative);
      if (scout !== null) return askScout(scout, method, options_.body || "").then(json);
      if (HOMES && path === "/debug" && method === "POST") {
        const parsed = safeParse(options_.body || "{}");
        if (parsed.op === "adopt" && homes.has(String(parsed.pane))) {
          return adoptHome(String(parsed.pane), options_.body).then(json);
        }
      }
      if (path === "/forks") {
        dropAhead(false);
        const wanted = safeParse(options_.body || "{}");
        return forkEngine(wanted.count, wanted.pane).then(json);
      }
      return serve(method, relative, options_.body || "");
    };
    const failed = (error) => {
      const refused = json({ error: String(error.message || error) });
      if (!error.stopped || !takingOver || !GIVES_A_WORLD.has(path)) return refused;
      return takingOver.then((came) => came ? window.fetch("/state") : refused);
    };
    // The request is with the engine when this returns, as a request to a
    // server is on its way when `fetch` returns. Handing it over in a
    // `then` left it behind whatever the caller did next in the same task:
    // the debugger asks for the next turn and then draws the one it has, so
    // the engine sat through every draw before it heard there was a turn to
    // play (`docs/SIM_DEBUGGER.md`). Only a visit whose link names a world
    // has anything to wait for, and only until that world is made. One
    // drawing that world from the bank does not wait either: the request
    // that makes it was posted as this file ran, the engine hears requests
    // in the order they are posted, and the page's first reads are already
    // answered.
    if (openingPresetSettled || baked) {
      try {
        return asked().catch(failed);
      } catch (error) {
        return Promise.resolve(failed(error));
      }
    }
    return ensureOpeningPreset().then(asked).catch(failed);
  };

  // ----------------------------------------------------------- first impression

  // The local game can take a moment to prepare on a first visit. Say what is
  // actually happening in visitor language rather than exposing the engine
  // implementation or implying that a server is being started.
  const curtain = document.createElement("div");
  curtain.id = "civvis-beta-loading";
  curtain.setAttribute("role", "status");
  curtain.setAttribute("aria-live", "polite");
  curtain.innerHTML =
    '<div class="civvis-beta-mark">CIVVIS</div>' +
    '<div class="civvis-beta-note">Starting a new world</div>' +
    '<div class="civvis-beta-detail">Runs in this browser</div>';
  // What the engine is doing, in words and as a bar of how much of it has
  // arrived: the same on the curtain and over a world drawn ahead of its
  // engine (`engineNoteSoon`), and written by `engineSay`.
  function engineProgress() {
    const progress = document.createElement("div");
    progress.className = "civvis-engine-progress";
    progress.innerHTML =
      '<div class="civvis-engine-words"></div>' +
      '<div class="civvis-engine-bar"><div></div></div>';
    return progress;
  }
  const curtainProgress = engineProgress();
  // The curtain is up for a world being made as well: the line keeps its
  // place, out of sight, until the engine has something to say.
  curtainProgress.style.visibility = "hidden";
  curtain.insertBefore(curtainProgress, curtain.lastChild);
  const style = document.createElement("style");
  style.textContent = `
    #civvis-beta-loading {
      position: fixed; inset: 0; z-index: 99999;
      display: flex; flex-direction: column; gap: 14px;
      align-items: center; justify-content: center;
      background: #07110f; color: #d7b66a;
      font-family: Georgia, "Times New Roman", serif;
      transition: opacity 400ms ease;
    }
    #civvis-beta-loading.gone { opacity: 0; pointer-events: none; }
    .civvis-beta-mark { font-size: 40px; letter-spacing: 0.34em; text-indent: 0.34em; }
    .civvis-beta-note { font-size: 13px; letter-spacing: 0.18em; color: #6f8279; text-transform: uppercase; }
    .civvis-beta-detail { font: 12px/1.4 system-ui, sans-serif; color: #9eaea6; }
    .civvis-engine-progress { width: min(360px, calc(100vw - 96px)); text-align: center; }
    .civvis-engine-words { font: 600 20px/1.3 system-ui, sans-serif; letter-spacing: 0.01em; color: #d7b66a; text-wrap: balance; }
    .civvis-engine-bar {
      height: 4px; margin-top: 12px; border-radius: 2px; overflow: hidden;
      background: rgba(215, 182, 106, 0.22);
    }
    .civvis-engine-bar > div { width: 0; height: 100%; background: #d7b66a; transition: width 200ms linear; }
    #civvis-engine-note {
      position: fixed; left: 50%; top: 50%; z-index: 11; transform: translate(-50%, -50%);
      box-sizing: border-box; max-width: calc(100vw - 32px); padding: 20px 28px;
      border: 1px solid rgba(215, 182, 106, 0.55); border-radius: 14px;
      background: rgba(7, 17, 15, 0.97); box-shadow: 0 12px 44px rgba(0, 0, 0, 0.55);
      pointer-events: none; animation: civvis-engine-note-in 300ms ease both;
    }
    .civvis-note-card {
      position: fixed; left: 50%; bottom: calc(96px + env(safe-area-inset-bottom, 0px)); z-index: 99998;
      transform: translateX(-50%); box-sizing: border-box; width: max-content; max-width: min(460px, calc(100vw - 32px));
      padding: 16px 20px; border: 1px solid rgba(215, 182, 106, 0.55); border-radius: 14px;
      background: rgba(7, 17, 15, 0.96); box-shadow: 0 12px 44px rgba(0, 0, 0, 0.55); color: #e6ece9;
      font: 14px/1.45 system-ui, sans-serif; animation: civvis-engine-note-in 300ms ease both;
    }
    .civvis-note-card b { color: #d7b66a; font-size: 16px; }
    .civvis-note-card p { margin: 4px 0 12px; }
    .civvis-note-card div { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }
    .civvis-note-card button {
      min-height: 44px; padding: 0 16px; border: 1px solid rgba(215, 182, 106, 0.55); border-radius: 8px;
      background: #13231f; color: #e6ece9; font: inherit; font-weight: 600; cursor: pointer;
    }
    .civvis-note-card button:hover, .civvis-note-card button:focus-visible { background: #1d352f; }
    .civvis-note-card button:focus-visible, .civvis-note-card a:focus-visible { outline: 2px solid #d7b66a; outline-offset: 2px; border-radius: 3px; }
    .civvis-note-card button:disabled { opacity: 0.6; cursor: default; }
    .civvis-note-card a { color: #d7b66a; }
    .civvis-note-card a:hover, .civvis-note-card a:focus-visible { color: #f6e4ac; }
    @keyframes civvis-engine-note-in { from { opacity: 0; } }
    @media (prefers-reduced-motion: reduce) {
      #civvis-beta-loading, .civvis-engine-bar > div { transition: none; }
      #civvis-engine-note, .civvis-note-card { animation: none; }
    }
  `;
  const LOADING_NOTICE_DELAY_MS = 350;
  let loadingFinished = false;
  let loadingNoticeTimer = null;
  const raise = () => {
    if (loadingFinished || curtain.isConnected) return;
    document.head.appendChild(style);
    document.body.appendChild(curtain);
  };
  // Fast cached visits should go straight to the game rather than flash a
  // full-screen status card. First visits still get a clear explanation after
  // a short grace period, once there is something worth explaining.
  loadingNoticeTimer = setTimeout(() => {
    if (document.body) raise();
    else document.addEventListener("DOMContentLoaded", raise, { once: true });
  }, LOADING_NOTICE_DELAY_MS);

  // The engine is ready when it has answered something. `/runtime` is the
  // cheapest question there is — it builds no observation at all. A preset
  // visit applies its settings first, so the curtain holds until the world
  // the link named exists rather than dropping on the stock one.
  //
  // A baked opening (`baked`) lifts it sooner, when its world is handed over.
  function finishLoading() {
    if (loadingFinished) return;
    loadingFinished = true;
    clearTimeout(loadingNoticeTimer);
    if (!curtain.isConnected) return;
    curtain.classList.add("gone");
    setTimeout(() => curtain.remove(), 450);
  }
  // An engine that answers from the cache, or on a slow line, is ready before
  // the page's own scripts have arrived. The curtain went with its answer, off
  // a page that could not be used yet: on a phone at 1.6 Mbit/s a menu whose
  // buttons did nothing for two and a half seconds, and then the world
  // (2026-12-25). So a curtain that is up stays until those scripts have run.
  // One that is not up yet is not raised for them.
  function finishLoadingWithThePage() {
    if (curtain.isConnected && document.readyState === "loading")
      document.addEventListener("DOMContentLoaded", finishLoadingOnceDrawn, { once: true });
    else finishLoadingOnceDrawn();
  }
  // And a page that has its world has still to draw it, half a second's work
  // on a slow computer. The curtain left Moneyball for an empty map and a bare
  // menu, which then moved down by 295 pixels as the board came (2026-12-25;
  // docs/VIEWER_SMOOTHNESS.md, "The opening card left before the world was
  // drawn"). So one that is up stays until the page has drawn (`seat-known`),
  // goes with the frame that shows it, and quickly, for the world is there to
  // be seen. It waits no longer than CURTAIN_WAITS_MS. The exhibition needs
  // none of it: it keeps its own stage unseen until its world is in place.
  const CURTAIN_WAITS_MS = 4000;
  const CURTAIN_LIFTS_MS = 120;
  let curtainWaits = false;
  function finishLoadingOnceDrawn() {
    const page = document.documentElement.classList;
    if (!curtain.isConnected || report.error || page.contains("exhibition-boot")) return finishLoading();
    if (curtainWaits) return;
    curtainWaits = true;
    setTimeout(finishLoading, CURTAIN_WAITS_MS);
    const look = () => {
      if (!page.contains("seat-known")) return;
      watch.disconnect();
      curtain.style.transitionDuration = `${CURTAIN_LIFTS_MS}ms`;
      requestAnimationFrame(finishLoading);
    };
    const watch = new MutationObserver(look);
    watch.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
    look();
  }
  // ------------------------------------------------- the engine on its way
  //
  // A first visit's opening is drawn before the engine has arrived (`baked`),
  // and stands still until it has: on a slow line that is a world with its
  // clock running and nothing moving, which looked like a game that never
  // started (operator 2026-11-27: "sometimes has map and clock starts but
  // nothing moving"). So the page says what it is waiting for and how far it
  // has got, on the curtain while it is up and in a note over the world
  // once it has gone, from a moment after the world is handed over until
  // the engine answers. A download that broke and is being asked for again
  // says so. The moment is short enough that a still world is explained
  // before it looks stuck, and the note fades in, so an engine that arrives
  // just as it would have appeared does not flash it.
  //
  // The note stands at the centre of the screen in large type, over a bar
  // of how much of the engine has arrived. It was a line of small type
  // along the foot of the window, and on the curtain the last words of its
  // smallest line, and a world waiting on its engine read as one that had
  // stalled (operator 2026-12-06: "lets have 'loading the game engine' more
  // visible. center of screen when that needs to happen").
  const ENGINE_NOTE_DELAY_MS = 800;
  let engineLoad = null;
  // How the rest of the engine comes on behind its first part, and whether the
  // world waits for it (`worker.js`, "an engine in parts").
  let engineRest = null;
  let engineWanted = false;
  let engineNote = null;
  let engineNoteTimer = null;
  let engineBytes = null;
  runningBuildManifest.then((manifest) => {
    if (Number.isSafeInteger(manifest?.wasm_bytes) && manifest.wasm_bytes > 0) engineBytes = manifest.wasm_bytes;
  });
  function engineWords() {
    const load = engineWanted ? engineRest : engineLoad;
    if (!load) return "";
    // Lockdown Mode on an iPhone, iPad or Mac switches it off, and so do some
    // strict settings elsewhere: no reload brings that back.
    if (load.failed && typeof WebAssembly === "undefined")
      return "This browser has WebAssembly switched off, and the game needs it. If Lockdown Mode is on, turn it off for this website.";
    if (load.failed) return "The game engine could not load. Reload the page to try again.";
    if (load.retrying) return /stopped/.test(load.why || "")
      ? "The download stalled · trying again"
      : "The connection dropped · trying again";
    if (load.done) return "Starting the game engine";
    const loading = load.behind ? "Loading the rest of the game engine" : "Loading the game engine";
    if (!load.bytes) return loading;
    const all = load.of || engineBytes;
    return all
      ? `${loading} · ${Math.min(99, Math.floor(100 * load.bytes / all))}%`
      : `${loading} · ${(load.bytes / 1048576).toFixed(1)} MB`;
  }
  // How much of the engine has arrived, of 1; `null` while that is not known.
  function engineShare() {
    const load = engineWanted ? engineRest : engineLoad;
    if (!load || load.failed) return null;
    if (load.done) return 1;
    const all = load.of || engineBytes;
    return load.bytes && all ? Math.min(0.99, load.bytes / all) : null;
  }
  function engineSay() {
    if (report.ready && !engineWanted) return;
    const share = engineShare();
    for (const progress of [curtainProgress, engineNote && engineNote.firstChild]) {
      if (!progress) continue;
      // The note is only ever up for an engine on its way, and says so before
      // the engine's thread has said anything of its download.
      const words = engineWords() || (progress === curtainProgress ? "" : "Loading the game engine");
      progress.style.visibility = words ? "" : "hidden";
      progress.firstChild.textContent = words;
      progress.lastChild.firstChild.style.width = `${100 * (share || 0)}%`;
    }
  }
  // This build's engine is in the browser's cache, whole, under its own
  // address: the next visit has nothing to download and nothing to patch.
  // Noted when that is so and not when the engine first answers, which a
  // patched one does with the whole engine nowhere in the cache.
  function engineHeld() {
    try { localStorage.setItem(ENGINE_SEEN_KEY, WASM_URL); } catch (_) {}
  }
  // After a start on a patched engine, the whole one for the visits after
  // it: fetched once the page has gone idle, at the browser's lowest
  // priority, and not at all on a connection that asks to save data or
  // reports itself as 2G/3G, as the site's other pages fetch it ahead
  // (beta/cache_bust.py, `ENGINE_PREFETCH`). Until it has arrived a visit
  // patches the engine again, from files it already has.
  //
  // One that had only the first part of an older engine lacks no more than that
  // part, and has it fetched.
  function keepWholeEngine() {
    const part = ENGINE_START && ENGINE_START.first ? ENGINE_CUT[0] : null;
    const line = navigator.connection;
    if (line && (line.saveData || /2g|3g/.test(line.effectiveType || ""))) return;
    const kept = () => {
      if (part) return partsHeld();
      engineHeld();
      // The code this visit compiled goes with it (`worker.js`, "compiled code").
      if (worker) worker.postMessage({ engineHeld: WASM_URL });
    };
    const fetchAhead = () => {
      const hint = document.createElement("link");
      // Safari knows no `prefetch`, and nothing said so: until 2026-12-31 each
      // visit there patched the same old engine again. It is read to its end
      // and dropped, which leaves it in the cache as well.
      if (hint.relList && !hint.relList.supports("prefetch")) {
        networkFetch(part || WASM_URL, { priority: "low" }).then(async (response) => {
          if (!response.ok) return;
          const body = response.body.getReader();
          while (!(await body.read()).done);
          kept();
        }).catch(() => {});
        return;
      }
      hint.rel = "prefetch";
      hint.as = "fetch";
      hint.crossOrigin = "anonymous";
      hint.href = part || WASM_URL;
      hint.onload = kept;
      document.head.appendChild(hint);
    };
    if (window.requestIdleCallback) requestIdleCallback(fetchAhead, { timeout: 4000 });
    else setTimeout(fetchAhead, 1500);
  }
  // Or it is there in its parts.
  function partsHeld() {
    const [first, second, third, fourth, fifth] = ENGINE_CUT;
    try { localStorage.setItem(ENGINE_PARTS_KEY, JSON.stringify({ whole: WASM_URL, first, second, third, fourth, fifth })); } catch (_) {}
  }
  function engineLoading(loading) {
    if (loading.codeKept) { report.codeKept = true; return; }
    if (loading.woken) { report.woken = true; return; }
    if (loading.behind) return engineRestLoading(loading);
    engineLoad = loading;
    report.download = loading;
    if (loading.done && enginePlays) enginePlays();
    if (loading.held) engineHeld();
    if (loading.unpatched) report.unpatched = loading.unpatched;
    if (loading.patched || loading.joined) {
      report[loading.patched ? "patched" : "joined"] = true;
      // (Safari keeps no code of an engine, so its parts do as well.)
      if (loading.patched || !ENGINE_FILES.length) keepWholeEngine();
    }
    engineSay();
  }
  // The world plays on the first part, and the others come in behind it with
  // nothing said, unless something was asked that waits for them.
  function engineRestLoading(loading) {
    report.rest = loading;
    if (loading.wanted) {
      report.restWanted = true;
      engineWanted = true;
      engineNoteSoon();
    } else if (loading.wanted === undefined) {
      engineRest = loading;
    }
    if (loading.held || loading.wanted === false) {
      engineWanted = false;
      if (report.ready) dropEngineNote();
    }
    if (loading.held) {
      // `whole`: a part was not to be had, and the engine came whole.
      // `patched`: they were made of an older engine, and lie nowhere.
      if (loading.whole) engineHeld();
      else if (loading.patched || loading.joined) {
        report[loading.patched ? "patched" : "joined"] = true;
        keepWholeEngine();
      } else partsHeld();
    }
    engineSay();
  }
  function engineNoteSoon() {
    const needless = () => report.ready && !engineWanted;
    if (needless() || engineNoteTimer !== null) return;
    engineNoteTimer = setTimeout(() => {
      if (needless() || engineNote || !document.body) return;
      engineNote = document.createElement("div");
      engineNote.id = "civvis-engine-note";
      engineNote.setAttribute("role", "status");
      engineNote.setAttribute("aria-live", "polite");
      engineNote.append(engineProgress());
      engineSay();
      document.head.appendChild(style);
      document.body.appendChild(engineNote);
    }, ENGINE_NOTE_DELAY_MS);
  }
  function dropEngineNote() {
    clearTimeout(engineNoteTimer);
    engineNoteTimer = null;
    curtainProgress.style.visibility = "hidden";
    if (engineNote) engineNote.remove();
    engineNote = null;
  }
  // A world drawn ahead of its engine is being played from here, and the
  // page's stopwatch may run (`CIVVIS_ENGINE_AWAITED`).
  function worldPlaying() {
    if (window.CIVVIS_ENGINE_AWAITED !== true) return;
    window.CIVVIS_ENGINE_AWAITED = false;
    window.dispatchEvent(new Event("civvis-engine-ready"));
  }
  // The engine has answered, and every turn from here is one it played.
  function engineAnswered() {
    report.ready = true;
    // The world may turn from here (`CIVVIS_ENGINE_LOADING`).
    if (window.CIVVIS_ENGINE_LOADING === true) window.CIVVIS_ENGINE_LOADING = false;
    dropEngineNote();
    worldPlaying();
  }

  // The engine is asked for here, as this file runs and whatever else the
  // visit is waiting for: the first thing its thread is asked is what begins
  // its download. From 2026-12-06 to 2026-12-09 a first visit's engine was
  // not asked for until that world's recorded turns had arrived, so that
  // the recording had the line first. There is no recording now and nothing
  // for the engine to stand behind: a first visit to civvis.ai on a fast
  // line had its engine asked for 0.4 to 0.7 s after this file ran
  // (2026-12-09), and that wait was all the simulation's. The engine is
  // still asked for at low priority (`worker.js`), so a server that honours
  // priorities sends the first frame's few files ahead of its megabytes.
  ensureOpeningPreset()
    .then(() => ask("GET", "/runtime", ""))
    .then(() => engineCanPlay)
    .then(() => {
      engineAnswered();
      nextWorldSoon();
    })
    .catch((error) => {
      report.error = String(error.message || error);
    })
    .then(() => {
      engineHeard();
      finishLoadingWithThePage();
    });
})();
