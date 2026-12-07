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
  const ENGINE_FROM = (() => {
    if (!ENGINE_DELTAS) return null;
    try {
      const held = localStorage.getItem(ENGINE_SEEN_KEY);
      if (!held || held === WASM_URL) return null;
      const at = new URL(held);
      if (at.origin !== window.location.origin || !at.pathname.endsWith("/civvis.wasm")) return null;
      const version = at.searchParams.get("v") || "";
      if (!Object.hasOwn(ENGINE_DELTAS, version)) return null;
      return { held, delta: new URL(ENGINE_DELTAS[version], here).href };
    } catch (_) {
      return null;
    }
  })();

  // Everything the engine answers. A path not in here is a real file, such as
  // a strategic map sprite atlas, and goes to the network untouched.
  const ENGINE_ROUTES = new Set([
    "/state", "/status", "/runtime", "/rules", "/gene-program", "/pedia", "/save", "/saves",
    "/load", "/action", "/step", "/autoplay", "/debug", "/play-on", "/route", "/forecast", "/city-focus", "/city-citizen", "/view", "/fog-honest", "/chaos",
    "/intel", "/spectator-status", "/next-game-settings", "/new",
    "/supervisor-new", "/pace", "/next-game", "/forks", "/autosearch",
    "/machine-metrics", "/civ6", "/civ6/start", "/policy-effects", "/map-search-buildings",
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
      ["civvis-unit-tail-turns", "2"],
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
  function pausedHold() {
    return new Promise((done) => {
      const letGo = () => { clearTimeout(timer); pausedWaits.delete(letGo); done(); };
      const timer = setTimeout(letGo, PAUSED_POLL_MS);
      pausedWaits.add(letGo);
    });
  }
  function endPausedHolds() {
    for (const letGo of [...pausedWaits]) letGo();
  }

  const SAVE_PREFIX = "civvis.save.";
  const AUTOSAVE_NAME = "autosave";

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
    played: null,   // a first visit's recorded opening turns (`playedAhead`)
    playedEvery: null, // ms a recorded frame is held for, as last decided (`playedWait`)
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
  const pending = new Map();
  let nextId = 1;
  // What the page's engine has yet to be asked, in the order it was asked
  // for, while a first visit's recorded turns are on their way (below,
  // "A first visit's engine is asked for once"); `null` when the engine's
  // thread is asked as the page asks. Its download begins with the first
  // thing it is asked.
  let engineUnasked = null;
  function askEngineNow() {
    const unasked = engineUnasked;
    engineUnasked = null;
    if (unasked) for (const message of unasked) worker.postMessage(message);
  }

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
    if (!ok) { waiting.reject(new Error(error)); return; }
    if (waiting.raw) { waiting.resolve(answer); return; }
    const parsed = JSON.parse(new TextDecoder().decode(answer));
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
  // `{settings, engine_pace, seeds: {<seed>: <content hash>}, turns: {…},
  // modes: {<mode>: {preset, at, seeds: {…}}}}` here, a mode's world with
  // `view` and `turns: {…}` as well on a page `modeEyes` names.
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
      // world: islands on a sheet whose east side is its west side upside down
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
  // world). `bake_openings.mjs` reads this too, bakes such a page's world
  // as that civilization sees it, and records its first turns so
  // (`OPENING_BANK.modes.<mode>.view`).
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
      openingPresetStarted = ask("POST", "/new", JSON.stringify(OPENING_PRESET))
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
      // world so, and its recording was made so: the engine is told whose
      // before any read of the page's reaches it, which is where
      // `bake_openings.mjs` told its own. The page finds the view it would
      // have asked for already taken and asks for none. The answer is a
      // whole state nobody reads.
      if (baked && baked.view !== null) {
        ask("POST", "/view", JSON.stringify({ player: baked.view }), true).catch(() => {});
      }
    }
    return openingPresetStarted;
  }

  function ask(method, path, body, raw = false) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject, path, raw });
      if (PANE !== null) {
        window.parent.postMessage(
          { civvis: "pane-ask", id, pane: PANE, method, path, body: body || "" },
          window.location.origin);
        return;
      }
      const message = { id, method, path, body: body || "", wasmUrl: WASM_URL, seed: OPENING_SEED };
      if (engineUnasked) engineUnasked.push(message);
      else worker.postMessage(message);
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
  // asked after.
  async function forkOf(from) {
    const { module, memory } = await tell(from, { fork: "leave", wasmUrl: WASM_URL }, [], "/forks", true);
    const home = new Worker(ENGINE_SCRIPT);
    home.onmessage = answered;
    home.onerror = (event) => release(home, event.message || "a world's engine stopped");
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
    if (!HOMES) return null;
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

  // One message to one worker, answered with whatever it answers. The
  // page's own engine hears what it was asked before this first.
  function tell(target, message, transfer, path, raw) {
    if (target === worker) askEngineNow();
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
  let ahead = null; // { have, think, answer: Promise, taken } — the one frame asked for early
  // A first visit's recorded opening turns, while one may still answer in
  // the engine's place (`playedAhead`): { read, fetch, never, at, last, lastAt }.
  let played = null;
  let aheadMispredicted = 0; // in a row
  // The world and the last thought in the state the page was most recently
  // handed, to tell from its next request whether it took that reasoning in.
  let handedSeed = null;
  let handedCursor = null;

  function queryValue(target, name) {
    const match = new RegExp(`[?&]${name}=([^&]*)`).exec(target);
    return match ? match[1] : null;
  }

  function dropAhead(mispredicted) {
    // The recorded opening turns answer one sequence of requests and no
    // other (`playedAhead`).
    played = null;
    if (ahead === null) return;
    ahead = null;
    report.aheadMisses++;
    if (mispredicted) aheadMispredicted++;
  }

  // Called with the state the page is about to be handed, and the thought its
  // request for that state named.
  function readAhead(answer, askedThink) {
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
    if (![answer.seed, answer.turn, answer.frame_sequence, cursor].every(Number.isSafeInteger)) return;
    const have = `${answer.seed}:${answer.turn}:0:${answer.frame_sequence}`;
    const think = keepsUp || askedThink === null ? String(cursor) : askedThink;
    const reading = { have, think, ...playedAhead(have, think, ask("GET", `/state?have=${have}&think=${think}`, "")) };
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
    if (ahead.have === have && ahead.think === queryValue(target, "think")) {
      const reading = ahead;
      ahead = null;
      report.aheadHits++;
      aheadMispredicted = 0;
      if (reading.taken) reading.taken();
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
  const WATCH_PACES_MS = new Set([0, 200, 500, 1000, 2000, 4000, 10000]);
  const PUBLISHED_SITE_PACE_MS = 0;
  const FINALE_KEY = "civvis-between-game-countdown";
  const DEFAULT_FINALE_MS = 5000;
  let openingSettingsSent = false;
  function openingSettings() {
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
      const picked = stored(WATCH_PACE_KEY);
      if (WATCH_PACES_MS.has(picked)) settings.ms = picked;
      else if (window.CIVVIS_PUBLISHED_SITE) settings.ms = PUBLISHED_SITE_PACE_MS;
    }
    const hold = stored(FINALE_KEY);
    settings.between_game_countdown_ms = FINALE_OPTIONS_MS.has(hold) ? hold : DEFAULT_FINALE_MS;
    return settings;
  }
  function sendOpeningSettings() {
    if (openingSettingsSent) return;
    openingSettingsSent = true;
    const settings = openingSettings();
    if (typeof settings.ms === "number") pace = settings.ms;
    betweenGameCountdownMs = settings.between_game_countdown_ms;
    // The answer is a whole state nobody reads; taken as bytes, it is never
    // parsed. Requests reach the engine in the order they are posted, so the
    // page's first read is answered at this pace without waiting here.
    ask("POST", "/pace", JSON.stringify(settings), true).catch(() => {});
  }

  // The first visit's world, drawn before the engine has arrived.
  //
  // On a first visit the engine is ~3.2 MB of the ~4 MB the page fetches, and
  // nothing could be drawn until it had downloaded, compiled and answered.
  // But the answers the first frame needs — the opening `/state`, `/rules`
  // and `/gene-program` — are fixed by the build and the seed, so publish.sh
  // asks the lane's own engine for them ahead of time for a small bank of
  // seeds (`beta/bake_openings.mjs`, which fills `OPENING_BANK` in). A visit
  // that would open on the stock world with the settings the bank was baked
  // at takes one of those seeds, fetches its ~190 KB of answers, and draws
  // the world from them. The engine is still asked every request, in the
  // same order, so the world it builds is the one on screen; whichever
  // answers a read first is the answer, and the next turn is the engine's.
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
  // controls shut until the engine has said whose turn it is. A watched
  // page has nobody to wait for, and its first turns are recorded as the
  // stock world's are (CIVVIS: Three Fronts, seen as `modeEyes` says).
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
    try {
      if (localStorage.getItem(ENGINE_SEEN_KEY) === WASM_URL) return null;
    } catch (_) {
      return null;
    }
    // The engine keeps its own pace when the shim names none (off the
    // published site), and the bank records which that is. A page with a
    // world of its own names no pace at all, and its world was baked so.
    const settings = openingSettings();
    const sentPace = typeof settings.ms === "number" ? settings.ms : OPENING_BANK.engine_pace;
    if ((OPENING_PRESET === null && sentPace !== OPENING_BANK.settings.ms) ||
        settings.between_game_countdown_ms !== OPENING_BANK.settings.between_game_countdown_ms) return null;
    const seeds = Object.keys(world.seeds);
    if (!seeds.length) return null;
    const seed = seeds[Math.floor(Math.random() * seeds.length)];
    const url = new URL(`assets/openings/${world.at || ""}${seed}.json.gz?v=${world.seeds[seed]}`, here).href;
    const read = bakedFile(url)
      .then((opening) => (opening && opening.state && opening.rules && opening.gene_program ? opening : null))
      .catch(() => null);
    // The page is told that this file is on its way, and when it is in or
    // lost. Until then it does not ask for what it would ask for at the
    // file's own priority, the first frame's picture sheets
    // (`FIRST_FRAME_SHEETS` in web/assets/app.js): over HTTP/3 a server
    // shares a line among everything asked for at one priority, and the
    // world's file is what the first frame cannot be drawn without.
    window.CIVVIS_WORLD_FILE = read.then(() => {});
    // The address of this world's recorded first turns, if the build
    // recorded them (`playRecorded`), and the recording itself, asked for
    // here: with the world, at low priority, and before the engine's thread
    // is first asked for anything (the last lines of this file), which is
    // when its download begins.
    //
    // It was asked for once the world had arrived, at high priority, and
    // the first move waited on it for as long again as the world had
    // stood: by then the server had finished the first frame's files and
    // begun on the engine, megabytes that a later request does not get
    // ahead of. Over HTTP/2 the two shared the line (the engine had 43% of
    // it), and on a line with a queue of its own the engine's bytes already
    // sent were ahead of the recording's first. Through a 3 Mbit/s line,
    // 2026-12-06: first move 0.7 to 1.1 s after the world over HTTP/2, and
    // 0.7 to 1.8 s after it over HTTP/3, the recording's first byte as much
    // as 2 s after it was asked for.
    //
    // Asked for here, the server has it in hand before the engine: it
    // comes straight after the first frame's files (they are asked for at
    // high priority, and neither waits on this), with no request to make
    // and nothing of the engine ahead of it. The same visits, this shim
    // against the one before on the live site: first move 0.2 to 0.4 s
    // after the world over HTTP/2 (at 2.7 to 2.8 s where it was 3.1 to
    // 3.4 s), and over HTTP/3, where one visit is less like the next, at
    // 3.2 s on average where it was 3.7 s, the latest of six at 3.7 s where
    // it was 4.5 s; the world itself no later in either. Asked for after
    // the engine instead, the same request waited for half of the engine.
    //
    // And the engine is not asked for until the recording's bytes are in
    // (below, "A first visit's engine is asked for once").
    const version = (world.turns && world.turns[seed]) || null;
    const turns = version
      ? new URL(`assets/openings/${world.at || ""}${seed}.turns.json.gz?v=${version}`, here).href : null;
    let recorded = null;
    if (turns && !ENGINE_FROM) {
      if (worker) engineUnasked = [];
      recorded = bakedFile(turns, "low", askEngineNow).catch(() => null);
    }
    // Whose eyes the world was baked through, on a page that watches so.
    const view = world !== OPENING_BANK && modeEyes(PAGE_MODE) && Number.isSafeInteger(world.view) ? world.view : null;
    return { seed: Number(seed), read, left: new Set(["state", "rules", "gene_program"]), turns, recorded, view };
  })();
  // A first visit's engine is asked for once its recorded turns are in.
  //
  // Asked for first is not sent first on every line. Over HTTP/2 the server
  // sends in the order it was asked, and the recording, asked for ahead of
  // the engine, arrives ahead of it. Over HTTP/3, which is how Chrome
  // reaches the site, two requests of one priority are sent a piece of each
  // in turn: the recording had half the line and megabytes of engine the
  // other half, and the engine's bytes stood in the line's queue ahead of
  // the first frame's files as well. Through a 3 Mbit/s line, 2026-12-06,
  // this shim against the one before on the live site, thirteen visits
  // each over HTTP/3: the first move at 2.6 s on average where it was
  // 3.3 s (2.3 to 3.3 s where it was 2.8 to 4.0 s), and the world at 2.3 s
  // where it was 2.7 s. Over HTTP/2 the same as before (first move at 2.6
  // to 2.7 s). The engine in at the same moment in both, 11.5 to 12 s, the
  // line being as full either way.
  //
  // So until the recording's bytes have arrived the engine's thread is
  // asked nothing, which is what begins its download, and what the page
  // asks of it meanwhile is kept in order (`engineUnasked`). Their arrival
  // is what ends the wait, not their reading: on a fast line the recording
  // is in a tenth of a second or two after it was asked for, and reading
  // it, behind the first frame being drawn, took as long again (the
  // engine answering 0.5 to 0.8 s later than it had; ended at their
  // arrival, a tenth of a second later).
  //
  // The wait ends without the recording when there is none to come (it
  // failed, or the world's own file did and the engine has the world to
  // make), `ENGINE_WAITS_MS` after the world's file is in (the recording
  // follows it down the line by less than a second at 3 Mbit/s), and
  // `ENGINE_WAITS_MOST_MS` into the visit whatever has arrived. A browser
  // that holds an engine has no recording to wait for, and its engine is
  // asked at once.
  const ENGINE_WAITS_MS = 4000;
  const ENGINE_WAITS_MOST_MS = 12000;
  if (engineUnasked) {
    baked.read.then((opening) => {
      if (opening) setTimeout(askEngineNow, ENGINE_WAITS_MS);
      else askEngineNow();
    });
    setTimeout(askEngineNow, ENGINE_WAITS_MOST_MS);
  }
  // One file of the bank: gzip the page decodes itself, so it reads the same
  // from any static host, or the JSON as a host that sent it encoded has
  // already left it. The site is such a host: a browser that reads brotli is
  // sent the file's text in brotli, two thirds of the bytes for a world and
  // half for its first turns (`BANKED` in beta/_worker.js). Asked for at high priority
  // unless told otherwise: it is what the first frame is made of. `arrived`
  // is called once, when the file's bytes are all in and before they are
  // read, or when it is known that they are not coming.
  async function bakedFile(url, priority = "high", arrived = () => {}) {
    let bytes;
    try {
      const response = await networkFetch(url, { priority });
      if (!response.ok) return null;
      bytes = new Uint8Array(await response.arrayBuffer());
    } finally {
      arrived();
    }
    const text = bytes[0] === 0x1f && bytes[1] === 0x8b
      ? await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"))).text()
      : new TextDecoder().decode(bytes);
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
  // And the world holds still until the engine itself has answered, through
  // its recorded first turns as well: a world that turned while its engine
  // was on its way looked like a game already running (operator 2026-12-06:
  // "lets not spin the world while the simulation is loaded. keep still,
  // then spin"). The page reads this before every turn of the world
  // (web/assets/app.js, `engineLoading`), and `engineAnswered` lowers it.
  if (baked) window.CIVVIS_ENGINE_LOADING = true;

  // Which baked answer a request is, the first time it is asked: the page's
  // opening read of the world (whatever its viewer id, which the answer does
  // not depend on), the rules, the gene program.
  function bakedAnswerFor(method, target) {
    if (!baked || method !== "GET") return null;
    const url = new URL(target, "https://engine.invalid");
    const query = url.searchParams;
    let name = null;
    if (url.pathname === "/rules" && !url.search) name = "rules";
    else if (url.pathname === "/gene-program" && !url.search) name = "gene_program";
    else if (url.pathname === "/state" &&
             [...query.keys()].sort().join(",") === "painted,planet,think,viewer" &&
             query.get("painted") === "" && query.get("think") === "0" && query.get("planet") === "1") {
      name = "state";
    }
    if (name === null || !baked.left.delete(name)) return null;
    return name;
  }

  // The engine's answer or the baked one, whichever comes first. The engine
  // is always asked: it must hear every request the page makes, in order.
  function askOpening(method, target, body) {
    const engineAnswer = ask(method, target, body);
    const name = bakedAnswerFor(method, target);
    if (name === null) return engineAnswer;
    const read = baked.read;
    return new Promise((resolve, reject) => {
      let settled = false;
      let drawn = null; // the baked world the page was handed, to hold the engine's to
      engineAnswer.then(
        (answer) => {
          if (!settled) { settled = true; resolve(answer); return; }
          // The engine has made the world that was drawn, or the bank is
          // not this engine's: the same world at the same turn on a visit,
          // the same answer whole with `?played=check` (beta/verify.py).
          if (drawn === null) return;
          report.opening.checked = true;
          report.opening.differed = !answer || answer.seed !== drawn.seed || answer.turn !== drawn.turn ||
            answer.spectate !== drawn.spectate || (drawn.whole !== null && JSON.stringify(answer) !== drawn.whole);
        },
        (error) => { if (!settled) { settled = true; reject(error); } });
      read.then((opening) => {
        if (!opening || settled) return;
        settled = true;
        if (name === "state") {
          // Before the page is handed the world: its next request is asked
          // for as it is (`readAhead`), and is the recording's first.
          playRecorded(baked ? baked.turns : null, baked ? baked.recorded : null);
          const world = opening.state;
          drawn = { seed: world.seed, turn: world.turn, spectate: world.spectate,
            whole: PLAYED_CHECK_WHOLE ? JSON.stringify(world) : null };
        }
        resolve(opening[name]);
        if (name !== "state") return;
        report.opening = { seed: OPENING_SEED, baked: true, ms: Math.round(performance.now()) };
        finishLoading();
        engineNoteSoon();
      });
    });
  }

  // --------------------------------------------- the opening's first turns
  //
  // A baked world stood still until the engine arrived, and on a slow line
  // that is most of a first visit: the picture at 3 s and its first turn at
  // 12 s through 3 Mbit/s (measured 2026-12-06), under a note saying why
  // (operator 2026-11-27: "sometimes has map and clock starts but nothing
  // moving"; 2026-12-05: "civvis appears to stall a bit on slow internet
  // loading the simulation ... no stall"). The engine is 3.3 MB and cannot
  // be had sooner. But its first turns are as fixed by the build and the
  // seed as its opening is, so `bake_openings.mjs` records those too — the
  // answers to the watching loop's first requests, each for the frame after
  // the one before — and the page is handed them in the engine's place
  // while the engine is on its way.
  //
  // Who plays the world does not change. The engine is still asked every
  // request, in order, and plays every one of these turns itself when it
  // arrives. Its answer to a request the recording has already answered is
  // held against the frame that was shown (`report.played`), and the first
  // request it answers before the recording does is where it takes over.
  // It plays an opening turn in about half the time a page takes to show
  // one, so it comes level a moment after it arrives.
  //
  // The frames are handed over at the pace that has the last of them on
  // screen as the engine comes level: what is left of its download at the
  // rate it is arriving, and the time it will take to play the recorded
  // turns again, shared among the frames still to show; never faster than
  // PLAYED_MIN_MS a frame or slower than PLAYED_MAX_MS. A world that plays
  // slowly and keeps playing is the point: one that ran through its
  // recording at the engine's own pace would then stand still for longer
  // than it did with no recording at all, the engine having every one of
  // those turns to play before its first new one.
  //
  // It plays through the read-ahead (`readAhead`), which asks for each frame
  // as the one before it is handed over, and it stops where the read-ahead
  // drops its guess: a pause, a pace, a new game, a request that is not the
  // one recorded. From there the engine's answers are the only ones.
  //
  // The slowest pace is what decides how slow a line the recording covers:
  // thirty-two frames at PLAYED_MAX_MS each. It was 600 ms, 19 s of playing,
  // and on a line whose engine took 16 s where 12 was expected the last
  // frames were held at that and still ran out 2.6 s before the engine's
  // first new turn (2026-12-06, the real line sagging during a visit
  // through the 3 Mbit/s relay). At 1200 ms the same frames reached 38 s,
  // which is an engine arriving at 0.7 Mbit/s, and on any line slower than
  // that the world played its recording out and stood still for what was
  // left of the download: 17 s of a 0.5 Mbit/s line. At 2400 ms they reach
  // 77 s, an engine arriving at 0.35 Mbit/s. A line that slow took 14 s to
  // draw the world at all, and a turn every two seconds there is a world
  // still being played, which one standing still is not. No line faster
  // than 0.7 Mbit/s is played any slower for it: the pace is what the
  // download asks for, and only a slower line asks for more than 1200 ms.
  const PLAYED_MIN_MS = 50;
  const PLAYED_MAX_MS = 2400;
  // Before the engine's download says how fast it is arriving.
  const PLAYED_UNKNOWN_MS = 250;
  // A frame is held at most this many times as long as the one before it
  // (PLAYED_UNKNOWN_MS standing for a shorter one, and for none). What a
  // download says of its rate over a second or two is not its rate. Its
  // first kilobyte arrives behind whatever was ahead of it on the line, and
  // at that rate the engine is forty seconds away. And on a line that drops
  // a packet, what was sent behind the lost one waits for it to be sent
  // again: a second or two with nothing reported, then all of it at once.
  // Over HTTP/3 through the 3 Mbit/s line the engine's download began that
  // way on half the visits (2026-12-06), and with the hold let double, a
  // world playing a turn every 0.3 s held the next three for 0.5, 1.0 and
  // 1.2 s and then went back to 0.3 s. A quarter more each time, the same
  // quiet second or two is 0.4 to 0.7 s a frame. A line that really has
  // slowed says so again at every frame, and the hold reaches the slowest
  // pace in eleven.
  const PLAYED_GROWS = 1.25;
  // What the engine takes to play a recorded turn again: 25 to 50 ms in the
  // opening turns (see the read-ahead's own measurements, above).
  const PLAYED_AGAIN_MS = 40;
  // `?played=check` holds every frame the engine plays again against the
  // recorded one, whole. The publish check opens the lane that way, which is
  // how a build proves its recording is its engine's own world
  // (beta/verify.py); a visit only checks which frame it is.
  const PLAYED_CHECK_WHOLE = new URL(window.location.href).searchParams.get("played") === "check";

  // One recorded frame from the one before it and what changed. These lines
  // are run by `bake_openings.mjs` as they stand, on every frame it records,
  // so a recording is only ever written in a form this file reads back
  // exactly; the markers are how it finds them.
  // <opening-turns-patch>
  function patchedFrame(prev, node) {
    if (Object.hasOwn(node, "$")) return node.$;
    if (Object.hasOwn(node, "s")) {
      // An array as runs of the old one and values of its own, in order.
      const out = [];
      for (const run of node.s) {
        if (Array.isArray(run)) for (let at = run[0]; at < run[0] + run[1]; at++) out.push(prev[at]);
        else for (const value of run.$) out.push(value);
      }
      return out;
    }
    if (Object.hasOwn(node, "n")) {
      // An array place by place: its new length, and the places that changed.
      const out = prev.slice(0, node.n);
      for (const place of Object.keys(node.c)) {
        const at = Number(place);
        out[at] = at < prev.length ? patchedFrame(prev[at], node.c[place]) : node.c[place].$;
      }
      return out;
    }
    // An object: the keys it keeps in the order it had them, changed where
    // the patch says, then the keys that are new.
    const out = {};
    const gone = new Set(node.d || []);
    for (const key of Object.keys(prev)) {
      if (gone.has(key)) continue;
      out[key] = Object.hasOwn(node.k, key) ? patchedFrame(prev[key], node.k[key]) : prev[key];
    }
    for (const key of Object.keys(node.k)) {
      if (!Object.hasOwn(prev, key)) out[key] = node.k[key].$;
    }
    return out;
  }
  // </opening-turns-patch>

  // Called as the baked world is handed to the page, with the address of
  // that world's recording.
  function playRecorded(url, early) {
    if (!url || report.ready || played) return;
    let begin = null;
    let asked = false;
    const mine = {
      read: new Promise((resolve) => { begin = resolve; }),
      at: 0,
      last: null,
      lastAt: null,
      // What the frame before was held for (`playedWait`).
      held: 0,
      fetch() {
        if (asked) return;
        asked = true;
        begin((early || bakedFile(url))
          .then((turns) => (turns && Array.isArray(turns.frames) && turns.frames.length ? turns : null))
          .catch(() => null));
      },
      // Whether it had never been asked for, and now never will be.
      never() {
        if (asked) return false;
        asked = true;
        begin(null);
        return true;
      },
    };
    played = mine;
    report.played = { frames: 0, turns: 0, checked: 0, differed: 0 };
    mine.read.then((turns) => { if (turns) report.played.frames = turns.frames.length; });
    // A browser patching the engine it holds has this build's a moment
    // after the world, and the recording would only be on the line ahead of
    // it. It is asked for if the patch comes to nothing (`engineLoading`).
    // Any other has had it on its way since the world was asked for
    // (`early`, from `baked`).
    if (!ENGINE_FROM) mine.fetch();
  }

  // The engine's answer to a request for the next frame, or the recorded
  // frame, whichever is first. A recorded frame is handed over when it is
  // due and the page has asked for it (`taken`), not before: what is shown
  // is what the page has, and the pace is kept between frames it was given.
  function playedAhead(have, think, engineAnswer) {
    const mine = played;
    if (!mine) return { answer: engineAnswer, taken: null };
    let settled = false;
    let next = null;   // the recorded answer to this request
    let due = false;
    let asked = false;
    let shown = null;  // the frame the page was handed in the engine's place
    let finish = null;
    const hand = () => {
      if (!due || !asked || settled || played !== mine) return;
      settled = true;
      shown = next.patch ? patchedFrame(mine.last, next.patch) : next.frame;
      mine.last = shown;
      mine.at += 1;
      mine.lastAt = performance.now();
      report.played.turns = mine.at;
      // The world is being played, from here: its stopwatch may run.
      worldPlaying();
      engineSay();
      // The page's copy is its own, all the way down. It is handed the
      // object and not its text (`json`), it is free to write on what it is
      // handed, and the next frame is made from this one as the engine
      // answered it.
      finish(structuredClone(shown));
    };
    const answer = new Promise((resolve, reject) => {
      finish = resolve;
      engineAnswer.then(
        (frame) => {
          if (settled) {
            if (shown) checkPlayed(shown, frame);
            return;
          }
          settled = true;
          // The engine is level with the page. The rest is its to play.
          if (played === mine) played = null;
          resolve(frame);
        },
        (error) => { if (!settled) { settled = true; reject(error); } });
      mine.read.then((turns) => {
        if (!turns || settled || played !== mine) return;
        const recorded = turns.frames[mine.at];
        if (!recorded || recorded.have !== have || recorded.think !== think) {
          // Not the request that was recorded: the engine's to answer.
          played = null;
          return;
        }
        next = recorded;
        setTimeout(() => { due = true; hand(); }, playedWait(mine, turns.frames.length - mine.at));
      });
    });
    return { answer, taken() { asked = true; hand(); } };
  }

  // How long from now the next recorded frame is held.
  function playedWait(mine, left) {
    if (mine.lastAt === null) return 0;
    const arrives = engineArrives();
    const gap = arrives === null ? PLAYED_UNKNOWN_MS
      : (arrives + PLAYED_AGAIN_MS * (mine.at + left)) / left;
    const held = Math.max(PLAYED_MIN_MS, Math.min(
      PLAYED_MAX_MS, gap, PLAYED_GROWS * Math.max(mine.held, PLAYED_UNKNOWN_MS)));
    mine.held = held;
    report.playedEvery = Math.round(held);
    return Math.max(0, held - (performance.now() - mine.lastAt));
  }

  // The engine has played a turn the recording already showed. It is the
  // same frame of the same world or the recording is not this engine's.
  function checkPlayed(shown, answer) {
    report.played.checked += 1;
    const same = !!answer && answer.seed === shown.seed && answer.turn === shown.turn &&
      answer.frame_sequence === shown.frame_sequence &&
      (!PLAYED_CHECK_WHOLE || JSON.stringify(answer) === JSON.stringify(shown));
    if (!same) report.played.differed += 1;
  }

  async function installedSuccessorBuild() {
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
    const successor = await installedSuccessorBuild();
    // That check crossed the network, and One more turn or a pause can land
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
        }, new TextEncoder().encode(text));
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
  const seenWorld = { turn: 0, civ: null, difficulty: null };
  function noteWorld(answer) {
    // The seat at the keyboard is always the first player.
    if (!answer || answer.spectate !== false || typeof answer.turn !== "number") return;
    seenWorld.turn = answer.turn;
    if (answer.difficulty) seenWorld.difficulty = answer.difficulty;
    const civ = answer.players?.[0]?.civ;
    if (civ) seenWorld.civ = civ;
  }

  async function writeSave(name) {
    const bytes = await ask("GET", "/save", "", true);
    try {
      await writeRecord(await saveDatabase(),
        { name, ...seenWorld, savedAt: Date.now(), bytes: bytes.byteLength }, bytes);
    } catch (error) {
      return { error: `there is no room to save ${name}: ${error.message}` };
    }
    return { error: null, name, turn: seenWorld.turn };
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
    if (!keepsReadAhead(method, path, parsed)) { dropAhead(false); endPausedHolds(); }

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
      const held = await readSave(String(parsed.name));
      if (held === null) return json({ error: `there is no save called ${parsed.name}` });
      // Spliced, not parsed: the engine reads this request, and nothing on the
      // page needs to look inside the game on its way there.
      const game = new TextDecoder().decode(held);
      return json(await ask("POST", "/load", `{"game":${game}}`));
    }

    if (method === "POST" && path === "/pace") {
      if (typeof parsed.ms === "number") pace = parsed.ms;
      if (typeof parsed.between_game_countdown_ms === "number" &&
          FINALE_OPTIONS_MS.has(parsed.between_game_countdown_ms)) {
        // Changed while a result is being held: the new length counts from
        // now, exactly as the socket server re-arms its own hold. A shorter
        // choice asks for the next world sooner, not for it this instant.
        const changed = betweenGameCountdownMs !== parsed.between_game_countdown_ms;
        betweenGameCountdownMs = parsed.between_game_countdown_ms;
        if (changed && finaleEndsAt !== null) { finaleEndsAt = performance.now() + betweenGameCountdownMs; finaleHold += 1; }
      }
      if (typeof parsed.paused === "boolean") {
        paused = parsed.paused;
        // Pausing voids a running countdown, exactly as it does on a socket.
        if (paused) finaleEndsAt = null;
      }
      // A page that changed how it watches may ask differently from here on,
      // so a read-ahead that had stopped guessing starts again.
      aheadMispredicted = 0;
      return json(await ask("POST", "/pace", body));
    }

    // A spectator asking for the next turn. On a socket this request is held
    // until a stepper thread has played past the frame the page named; here
    // the request *is* the step, so the wait that paces it happens after.
    const wantsNextTurn = path === "/state" && /[?&]have=/.test(target);
    if (wantsNextTurn) report.paints++;
    if (wantsNextTurn && paused) await pausedHold();

    const started = performance.now();
    const worldRead = method === "GET" && path === "/state";
    let answer = await ((worldRead && takeAhead(target)) || askOpening(method, target, body));
    // The page's own read of the world — the watching loop's, or the read it
    // opens on — and so the one whose successor it will ask for next. The
    // planet's geometry is read through `/state` too and is neither.
    if (worldRead && (wantsNextTurn || /[?&]painted=/.test(target))) {
      readAhead(answer, queryValue(target, "think"));
    }
    // Playing on sets the engine's pause from its own request, so this clock
    // has to be told, or the resumed world is priced and held as a paused one.
    if (path === "/play-on" && typeof answer?.paused === "boolean") paused = answer.paused;
    noteWorld(answer);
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
      writeSave(AUTOSAVE_NAME).catch(() => {});
      // The page reads `autosaved` — the field the desktop build sets once the
      // write succeeded. The write here is deliberately not awaited: a turn is
      // not held up by storage.
      answer.autosaved = turn;
    }
    return json(withPublishedBuild(answer));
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
    try {
      path = new URL(target, window.location.href).pathname;
    } catch (error) {
      return networkFetch(input, options);
    }

    if (!ENGINE_ROUTES.has(path)) return networkFetch(input, options);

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
    const failed = (error) => json({ error: String(error.message || error) });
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
    .civvis-engine-words { font: 600 20px/1.3 system-ui, sans-serif; letter-spacing: 0.01em; color: #d7b66a; }
    .civvis-engine-bar {
      height: 4px; margin-top: 12px; border-radius: 2px; overflow: hidden;
      background: rgba(215, 182, 106, 0.22);
    }
    .civvis-engine-bar > div { width: 0; height: 100%; background: #d7b66a; transition: width 200ms linear; }
    #civvis-engine-note {
      position: fixed; left: 50%; top: 50%; z-index: 99998; transform: translate(-50%, -50%);
      box-sizing: border-box; max-width: calc(100vw - 32px); padding: 20px 28px;
      border: 1px solid rgba(215, 182, 106, 0.55); border-radius: 14px;
      background: rgba(7, 17, 15, 0.9); box-shadow: 0 12px 44px rgba(0, 0, 0, 0.55);
      pointer-events: none; animation: civvis-engine-note-in 300ms ease both;
    }
    .civvis-engine-more { margin-top: 10px; font: 13px/1.3 system-ui, sans-serif; color: #9eaea6; text-align: center; }
    .civvis-engine-more:empty { display: none; }
    @keyframes civvis-engine-note-in { from { opacity: 0; } }
    @media (prefers-reduced-motion: reduce) {
      #civvis-beta-loading, .civvis-engine-bar > div { transition: none; }
      #civvis-engine-note { animation: none; }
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
  let engineNote = null;
  let engineNoteTimer = null;
  let engineBytes = null;
  runningBuildManifest.then((manifest) => {
    if (Number.isSafeInteger(manifest?.wasm_bytes) && manifest.wasm_bytes > 0) engineBytes = manifest.wasm_bytes;
  });
  function engineWords() {
    const load = engineLoad;
    if (!load) return "";
    if (load.failed) return "The game engine could not load. Reload the page to try again";
    if (load.retrying) return /stopped/.test(load.why || "")
      ? "The download stalled · trying again"
      : "The connection dropped · trying again";
    if (load.done) return "Starting the game engine";
    if (!load.bytes) return "Loading the game engine";
    return engineBytes
      ? `Loading the game engine · ${Math.min(99, Math.floor(100 * load.bytes / engineBytes))}%`
      : `Loading the game engine · ${(load.bytes / 1048576).toFixed(1)} MB`;
  }
  // How much of the engine has arrived, of 1; `null` while that is not known.
  function engineShare() {
    const load = engineLoad;
    if (!load || load.failed) return null;
    if (load.done) return 1;
    return load.bytes && engineBytes ? Math.min(0.99, load.bytes / engineBytes) : null;
  }
  function engineSay() {
    if (report.ready) return;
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
    // While the opening turns are being shown from the build's recording, the
    // note says that too: what is moving is not yet the engine's own play.
    const playing = report.played && report.played.turns > 0;
    if (engineNote) engineNote.lastChild.textContent = playing ? "First turns from a recording" : "";
  }
  // How long until the engine is expected to answer, in milliseconds, from
  // how fast its download has been arriving lately; `null` while that is not
  // known. Lately, because the engine is sent last: its first bytes share
  // the line with what the first frame still needs, and the rate then says
  // nothing of the rate after.
  const ENGINE_RATE_OVER_MS = 2000;
  let engineArrivals = []; // { at, bytes } of this attempt's download
  function engineArrived(loading) {
    const last = engineArrivals[engineArrivals.length - 1];
    if (last && loading.bytes < last.bytes) engineArrivals = [];
    const at = performance.now();
    engineArrivals.push({ at, bytes: loading.bytes });
    while (engineArrivals.length > 2 && at - engineArrivals[1].at >= ENGINE_RATE_OVER_MS) engineArrivals.shift();
  }
  function engineArrives() {
    const load = engineLoad;
    if (report.ready || (load && load.done)) return 0;
    if (!load || !load.bytes || !engineBytes || engineArrivals.length < 2) return null;
    const first = engineArrivals[0];
    const last = engineArrivals[engineArrivals.length - 1];
    if (last.at - first.at < 400 || last.bytes <= first.bytes) return null;
    // The time since the last bytes counts as time they took: a line gone
    // quiet is arriving more slowly with every moment, and a rate that
    // stopped at its last report would go on promising the engine at the
    // pace of the line before it went quiet.
    const over = Math.max(last.at, performance.now()) - first.at;
    return Math.max(0, (engineBytes - last.bytes) * over / (last.bytes - first.bytes));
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
  function keepWholeEngine() {
    const line = navigator.connection;
    if (line && (line.saveData || /2g|3g/.test(line.effectiveType || ""))) return;
    const fetchAhead = () => {
      const hint = document.createElement("link");
      hint.rel = "prefetch";
      hint.as = "fetch";
      hint.crossOrigin = "anonymous";
      hint.href = WASM_URL;
      hint.onload = engineHeld;
      document.head.appendChild(hint);
    };
    if (window.requestIdleCallback) requestIdleCallback(fetchAhead, { timeout: 4000 });
    else setTimeout(fetchAhead, 1500);
  }
  function engineLoading(loading) {
    engineLoad = loading;
    report.download = loading;
    if (loading.held) engineHeld();
    if (loading.bytes) engineArrived(loading);
    if (loading.unpatched) {
      report.unpatched = loading.unpatched;
      // The whole engine is coming after all, and its first turns can be
      // shown meanwhile.
      if (played) played.fetch();
    }
    if (loading.patched) {
      report.patched = true;
      keepWholeEngine();
    }
    engineSay();
  }
  function engineNoteSoon() {
    if (report.ready || engineNoteTimer !== null) return;
    engineNoteTimer = setTimeout(() => {
      if (report.ready || engineNote || !document.body) return;
      engineNote = document.createElement("div");
      engineNote.id = "civvis-engine-note";
      engineNote.setAttribute("role", "status");
      engineNote.setAttribute("aria-live", "polite");
      const more = document.createElement("div");
      more.className = "civvis-engine-more";
      engineNote.append(engineProgress(), more);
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
  // A world drawn ahead of its engine is being played from here, by the
  // engine or from the build's recording of its first turns, and the page's
  // stopwatch may run (`CIVVIS_ENGINE_AWAITED`; the event is named for the
  // first of the two, which was once the only one).
  function worldPlaying() {
    if (window.CIVVIS_ENGINE_AWAITED !== true) return;
    window.CIVVIS_ENGINE_AWAITED = false;
    window.dispatchEvent(new Event("civvis-engine-ready"));
  }
  // The engine has answered. A recording that was never asked for never
  // will be; one that is playing plays on until the engine is level with it
  // (`playedAhead`).
  function engineAnswered() {
    report.ready = true;
    // The world may turn from here (`CIVVIS_ENGINE_LOADING`).
    if (window.CIVVIS_ENGINE_LOADING === true) window.CIVVIS_ENGINE_LOADING = false;
    dropEngineNote();
    if (played && played.never()) played = null;
    worldPlaying();
  }

  ensureOpeningPreset()
    .then(() => ask("GET", "/runtime", ""))
    .then(() => {
      engineAnswered();
      baked = null;
    })
    .catch((error) => {
      report.error = String(error.message || error);
    })
    .then(finishLoading);
})();
