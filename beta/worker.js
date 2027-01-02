// The engine, off the main thread.
//
// `civvis.wasm` answers one request at a time and a turn on a large map is not
// a quick call. On the page's own thread that is a freeze: the spectator loop
// paints on `requestAnimationFrame`, so an engine that blocks the thread stops
// the very frames it is producing turns for. Here it blocks nothing anyone can
// see.
//
// The protocol is the module's own: UTF-8 JSON in, UTF-8 JSON out, with the
// answer's byte length as a little-endian `u32` in front of it.

const UTF8_ENCODER = new TextEncoder();
const UTF8_DECODER = new TextDecoder();

let engine = null;
let ready = null;
// The compiled module. A fork is handed this rather than sent to the network
// for it, so a fork is running the very code its engine was.
let compiled = null;
let memoryBuffer = null;
let memoryView = null;
let memoryBytes = null;

function memoryViews() {
  const buf = engine.memory.buffer;
  if (buf !== memoryBuffer) {
    memoryBuffer = buf;
    memoryView = new DataView(buf);
    memoryBytes = new Uint8Array(buf);
  }
  return { buf, view: memoryView, bytes: memoryBytes };
}

function boot(wasmUrl) {
  if (!ready) {
    ready = download(wasmUrl).then((result) => {
      compiled = result.module;
      engine = result.instance.exports;
      return woken();
    });
  }
  return ready;
}

// An engine with a world on it, as the last visit left it for this one
// (`shim.js`, "the next visit's world").
//
// The world a visit back opens on was made by the visit before, and its engine
// made the same one again before it could play, which took as long as its first
// turn. So the memory of the engine that made it is kept as well, and the one
// that starts goes on from there. It reads that on this thread, unless the page
// hands it over (`handed`). The memory of another build's engine would be
// nonsense, so its address names the build. Where there is none, or it is not
// read `within` so many ms of the engine's start, the world is made as before.
let kept = null;
function wakes({ kept: url, cache, within }) {
  const read = handed.has(url) ? handed.get(url).file
    : caches.open(cache).then((files) => files.match(url)).then((file) => file && file.arrayBuffer());
  kept = { url, read: read.catch(() => null), within };
}
async function woken() {
  const own = kept;
  kept = null;
  const memory = own && !behind && await Promise.race([own.read, new Promise((resolve) => setTimeout(resolve, own.within, null))]);
  if (own) handed.delete(own.url);
  const more = memory ? memory.byteLength - engine.memory.buffer.byteLength : -1;
  if (more < 0 || more % PAGE_BYTES !== 0) return engine;
  if (more > 0) engine.memory.grow(more / PAGE_BYTES);
  new Uint8Array(engine.memory.buffer).set(new Uint8Array(memory));
  tell({ woken: true });
  return engine;
}

// The engine's download, seen through. A first visit draws a baked opening
// before the engine has arrived (`shim.js`, "baked"), and it was asked for
// once: a download that failed kept its failure for every request after it,
// and one that stopped was waited on for ever. Either way the opening stood
// on screen with its clock running and nothing moving (operator 2026-11-27:
// "civvis,.ai doesnt always appear to start a game", "sometimes has map and
// clock starts but nothing moving"). Now a download that goes STALL_MS
// without a byte is given up, and one that broke on the way is asked for
// again after a pause that grows, for as long as the page is open. A slow
// download is never given up while bytes are still arriving.
//
// What it has got so far goes to the page as it comes (`loading`), so a page
// with a world on screen and no engine yet can say so.
//
// The compiler is handed the response the network gave, and never a copy of
// its bytes. A browser keeps the code it compiled for a module beside that
// module in its cache, and hands it back on the next visit in place of
// compiling again, but only for a response of its own: one made here around
// a stream of the same bytes belongs to no cache entry, so every visit
// compiled all of the engine again, and played its first turns on code
// compiled as each function was first called. That is what this did from
// 2026-11-27, when the bytes were counted by passing them through a stream
// on their way to the compiler. They are counted on a second reading of the
// same body now (`clone`), which leaves the response the compiler gets alone.
const STALL_MS = 15000;
const RETRY_AFTER_MS = [1000, 2000, 4000, 8000, 15000];
const TOLD_EVERY_MS = 250;

async function download(wasmUrl) {
  const from = engineFrom;
  engineFrom = null;
  const whole = handed.has(wasmUrl);
  if (whole || halves && halves.held && (self.navigator.userAgentData || handed.size)) {
    try {
      const result = await joined(wasmUrl, whole ? wasmUrl : halves.parts);
      tell({ attempt: 0, done: true, [whole ? "held" : "joined"]: true });
      return result;
    } catch (_) {
      // One of them has gone from the cache: they are taken as they come.
    }
  }
  if (halves && halves.start) {
    try {
      return await inHalves(wasmUrl, halves.start);
    } catch (error) {
      // The parts a visit takes that holds nothing.
      tell({ attempt: 0, unpatched: String((error && error.message) || error) });
    }
  } else if (from) {
    try {
      const result = await patched(wasmUrl, from);
      tell({ attempt: 0, done: true, patched: true });
      return result;
    } catch (error) {
      // Whatever went wrong, the whole engine is asked for, as it always was.
      tell({ attempt: 0, unpatched: String((error && error.message) || error) });
    }
  }
  if (halves) {
    try {
      return await inHalves(wasmUrl, halves);
    } catch (_) {
      // The same: the first part was not to be had, and the whole engine is.
    }
  }
  const result = await arrived(wasmUrl);
  // `held`: all of it came by its own address, so the browser's cache
  // has it for the next visit.
  tell({ attempt: result.attempt, done: true, held: true });
  return result;
}

// A module of the engine's, asked for until it is here. `about` goes with
// all the page is told of it. With `keep` its bytes are given back as well,
// and with no `imports` they are all that is wanted; a `keep` that can be called
// is shown what there is each time more of it comes. `coming` is told how it
// goes: when this try began, how much of it is in, when the last of that came,
// and how often it was asked for before.
async function arrived(url, imports = {}, about = {}, keep = false, coming = {}) {
  for (let attempt = 0; ; attempt += 1) {
    try {
      return { ...await downloadOnce(url, attempt, imports, about, keep || !imports, coming), attempt };
    } catch (error) {
      if (!error || !error.retry) {
        tell({ ...about, attempt, failed: String((error && error.message) || error) });
        throw error;
      }
      const pause = RETRY_AFTER_MS[Math.min(attempt, RETRY_AFTER_MS.length - 1)];
      tell({ ...about, attempt, retrying: pause, why: error.message });
      await new Promise((resolve) => setTimeout(resolve, pause));
    }
  }
}

let toldAt = -Infinity;
function tell(loading, often = true) {
  const now = performance.now();
  if (!often && now - toldAt < TOLD_EVERY_MS) return;
  toldAt = now;
  self.postMessage(dueAt ? { loading, due: dueAt() } : { loading });
}

function retryable(error) {
  const again = new Error((error && error.message) || String(error));
  again.retry = true;
  return again;
}

async function downloadOnce(wasmUrl, attempt, imports, about, keep, came) {
  const since = performance.now();
  Object.assign(came, { since, bytes: 0, at: since, attempt });
  const abort = new AbortController();
  let stalled = false;
  let timer = 0;
  const watch = () => {
    clearTimeout(timer);
    timer = setTimeout(() => { stalled = true; abort.abort(); }, STALL_MS);
  };
  watch();
  try {
    let response;
    try {
      // A try after the first goes to the network itself: the browser would
      // otherwise hand it the copy the try before it stopped on. `reload`
      // and not `no-store`: what it brings back replaces that copy, where
      // `no-store` kept it out of the cache, and the visit after a download
      // that had to be retried downloaded the whole engine again.
      //
      // At low priority: the engine is megabytes, and a first visit's world
      // is drawn from a baked opening while it comes down, so the little
      // that drawing needs is sent first.
      response = await fetch(wasmUrl, {
        signal: abort.signal, cache: attempt ? "reload" : "default", priority: "low",
      });
    } catch (error) {
      throw retryable(stalled ? new Error("the engine's download stopped") : error);
    }
    if (!response.ok) {
      const error = new Error(`could not load CIVVIS (${response.status})`);
      error.retry = response.status >= 500 || response.status === 408 || response.status === 429;
      throw error;
    }
    // The engine imports nothing, so there is no glue to keep in step with it
    // and nothing to pass in (`imports`: a later part's first, "an engine in
    // parts"). Decide from the response MIME type before
    // trying streaming: a basic static host that mistypes the module can fall
    // straight back to bytes instead of downloading the whole module again.
    const mime = (response.headers.get("Content-Type") || "")
      .split(";", 1)[0].trim().toLowerCase();
    // The bytes are counted as they come: each one puts the stall off again.
    // `whole` settles when the body has ended, true if all of it arrived.
    const counter = (imports ? response.clone() : response).body.getReader();
    const kept = [];
    const whole = (async () => {
      for (;;) {
        const part = await counter.read();
        if (part.done) return true;
        came.bytes += part.value.byteLength;
        came.at = performance.now();
        if (keep) kept.push(part.value);
        if (keep.call) keep(kept, came.bytes);
        watch();
        tell({ ...about, attempt, bytes: came.bytes + (about.had || 0) }, false);
      }
    })().catch(() => false).finally(() => clearTimeout(timer));
    try {
      if (!imports) {
        if (await whole) return { bytes: laidOut(kept) };
        throw new Error("the engine's download broke off");
      }
      const { module, instance } = mime === "application/wasm" &&
          typeof WebAssembly.instantiateStreaming === "function"
        ? await WebAssembly.instantiateStreaming(response, imports)
        : await WebAssembly.instantiate(await response.arrayBuffer(), imports);
      return { module, instance, bytes: keep && await whole ? laidOut(kept) : null };
    } catch (error) {
      // A module cut off on its way is not a broken module: it is asked for
      // again. One that arrived whole and does not compile is.
      if (await whole) throw error;
      throw retryable(stalled ? new Error("the engine's download stopped") : error);
    } finally {
      counter.cancel().catch(() => {});
    }
  } finally {
    clearTimeout(timer);
  }
}

// Pieces laid end to end.
function laidOut(pieces) {
  const all = new Uint8Array(pieces.reduce((sum, piece) => sum + piece.length, 0));
  let at = 0;
  for (const piece of pieces) { all.set(piece, at); at += piece.length; }
  return all;
}

// ----------------------------------------------------- an engine in parts
//
// A first visit has its world on screen in a second or two and waited for all
// of the engine to see it move, 4.6 MB, of which a world's first turns run
// little more than a third. So a build has its engine a second time in parts
// (`beta/engine_halves.mjs`, where they are set out), in the order a visit
// comes to need them. The first runs by itself, with everything left out that
// no opening is known to run in its first turns. The second is an engine too,
// on the memory of the first, with what some more turns run, and the game goes
// over to it when it comes; and then to the third, which has its functions
// whole. The others fill in what that lacks. The page names them before its first
// request (`engineHalves`), when its browser holds no engine this build's can
// be made from. The others are fetched behind the first, one after the other,
// each as the difference from those before it.
//
// The first is of use before all of it is in. A world has to be made before it
// can play, a tenth of a second on a fast computer and half a second on a slow
// one, and the engine's thread had nothing to do while the line brought what the
// turns want. So that file has stages one after the other (`stagesOf`), and
// is read as it comes: on the first the world is made, on the second it takes
// its first turns, and the third is all of that part's code. (2026-12-31: at 5 Mbit/s
// a world plays 0.7 s sooner for it, at 100 Mbit/s 0.08 s.)
//
// The fourth is no engine but data. Of what the engine has in its memory from the
// start an opening reads a third by then, and the rest, what the panels say most of
// all, stood before the first turn: 0.3 MB, a fifth of what that waited for. It
// lies after the code now, and is put in the memory when it comes; no world goes
// further for it (`further`). To read what is not there yet would stop nothing and
// give a wrong answer, so until then nothing is asked but what the openings were
// counted for (`OPENS`). (2027-01-01: the first turn comes 0.2 s sooner at 20 Mbit/s
// and 0.44 s at 8.)
//
// How far a watched opening goes on the parts that are in is known (`turns`),
// and it is not asked for the turn after that until the next part is in. A
// fast computer would be there long before a slow line has brought it, and
// the world would run and then stand still: 2 s at turn 30 on 5 Mbit/s
// (2026-12-31). So the turns until then are spread over the time the part
// will take, and it is where it would have been when the part is in.
//
// Anything else may want what was left out. That stops the engine where it
// stands, and what it had begun is half done. The request waits for the rest,
// and then a new engine is asked everything this one was, from the first
// request on: the engine is the same every time it is asked the same, so it
// comes to the same place, and answers. No answer is ever given that the whole
// engine would not have given.
//
// The parts that are cut to a world's first turns (`cut` says how many they are)
// are soon over, and a computer compiles anew what runs on each: on the second
// 4 to 11% of all the work to turn 30. So where the next is in at once anyway
// (`SOON`), the game goes from the first straight to the third, and from the
// first part's first stage straight to its last (`NOW`).
//
// Chrome keeps the code it compiled for the next page this browser opens, but only
// for the whole engine ("compiled code, for the next visit"), and most of what the
// parts compile is thrown away where the next takes over. So on a line that brings
// the whole engine in time it is taken in place of all that comes after the first
// part (`STRAIGHT`), or else after the second (`MEANWHILE`). The memory of the engine
// that runs is put in it between two turns, and from there it is that engine. How
// long a world plays on what is there depends on the computer, and it is told by how
// long its first code took: 6 ms on a fast one, 65 on one of four cores that are 4 to
// 5 times slower, and 135 on one of two. (2027-01-01: on those with four the page
// after a first visit shows its tenth turn 1.2 s sooner for it and its twentieth 2 s,
// with two 2.7 and 4 s, and the first visit's own twentieth comes no later.)
//
// A browser that holds an older engine has less to wait for: the difference that makes
// this one whole of it (`delta`), 0.36 MB where those that make the later parts are 0.5.
// The file itself is fetched when the page is idle, as it was, and the code goes with it.
//
// A browser for which another page of the site has fetched all the parts (`near`) has
// nothing to wait for. It starts on the first as well, and puts the whole together of
// them behind the world.
//
// A part that is not to be had (the site was published anew since the page was
// opened) leaves an engine that would stop sooner or later, so the whole one
// is fetched in its place and takes over in the same way.
//
// A browser that holds an older engine (`from`) takes the first part as the
// difference from that one, less than half of it, the next that is cut, and
// then all the rest in one (`start`; beta/engine_delta.mjs makes them). It runs
// none before it is the part it should be (`versions`). One that holds an engine
// of some days ago has the difference to the first part alone, and the others
// as a first visit has them: `versions` says how many are made of the old one.
let halves = null;
const SOON = 300, NOW = 80;
// How long the whole engine may take to come, in ms, or in times of that first code,
// if that is more. And how much more of it there is to send than of the first part: its
// difference from an older one is 1.3 to 2.5 times what makes that part (`DIFFERS`). And
// how long a world that can go on without that one does so, once its code is made.
const STRAIGHT = 300, MEANWHILE = 600, FIRST_CODES = 30, TIMES = 2.5, DIFFERS = 2, WARM = 2000;
// What a watched opening asks by itself, and all that is asked of a stage before
// the last (`stagesOf`): what else a visitor or another page of the site may ask
// first waits for the whole of the first part, which is made for that as well,
// and everything asked after it waits behind it.
const OPENS = new RegExp("^GET /(runtime|machine-metrics|live-pause" +
  "|state\\?(have=\\d+:\\d+:0:\\d+(&sight=tiles)?(&paths=[01])?|painted=&viewer=[^&]*&think=0&planet=1&baked=[\\d:]+)) $" +
  "|^POST /(pace \\{.*\"state\":false\\}|spectator-status \\{\"paused\":false\\})$");
// What the page asks at once as well and has no use for yet: the AI's rules with a
// sentence on each, for a panel. That waits for the whole of the first part by
// itself, and holds up nothing that is asked after it.
const AFTERWARDS = /^GET \/gene-program$/;
// While parts are still to come: `asked`, every request so far; `rest`, the
// arrival of the last of them; `next`, of the next; `turns`, how far a watched
// opening goes on the parts so far, and then on each one more; `due`, in how
// many ms the next will be in; `gone`, when a watched world last went on;
// `waiting`, that something waits for the rest and will go on to the new engine
// itself; `whole`, the engine that came in their place; `staged`, that the first
// part is not all in; `opens`, that it may be asked meanwhile (`OPENS`);
// `plays`, that a world has something to go on; `wanted`, that it can go no
// further without the next, and `all`, without any of them; `hurry` tells one
// that is in so; `rehearse` takes the next turn that is asked for to another thread
// as well ("code made aside").
let behind = null;

// The next part is wanted now, or every one that is to come (`all`). Says whether
// one was in, and only its code was waited for ("code made aside").
function hurried(all = false) {
  const { hurry } = behind;
  behind.wanted = true;
  behind.all ||= all;
  if (hurry) hurry();
  return Boolean(hurry);
}

async function inHalves(wasmUrl, sent) {
  const { bytes, turns, cut = 1, opens, held, near, from } = sent, stages = [bytes[0]].flat(), sizes = bytes.flat(), ends = endsOf(stages);
  const about = { of: ends.at(-1) }, modules = [];
  let now = null, runs = null, passed = 0, next = null, attempt = 0, due = () => 0, inOne = false, lies = false;
  const comes = () => { now.next = new Promise((resolve) => { next = resolve; }); };
  // The page counts this as the first part being in.
  const plays = () => {
    now.plays = true;
    Object.assign(about, { behind: true, of: sizes.slice(1).reduce((sum, size) => sum + size, 0), had: -ends[0] });
    tell({ attempt, done: true });
  };
  // What is told of the parts as they are brought (`bring`), in their order.
  const put = async (one) => {
    if (one.due) {
      ({ due } = one);
      return;
    }
    const { at, module, ready, hand, whole } = one;
    ({ attempt } = one);
    if (!module) {
      passed++;
      return;
    }
    // (Of the whole engine that is done with the next turn of this very world.)
    if (hand) now.rehearse = (asked) => {
      now.rehearse = null;
      const memory = engine.memory.buffer.slice(0);
      hand.postMessage({ rehearse: { module, memory, asked } }, [memory]);
    };
    // One that comes while a world plays is put to work once its code is made
    // ("code made aside"), or as soon as the world can go no further without it. An
    // engine made of an older one is ready long before that, and later put to work
    // (`WARM`): the browser has optimised what the world runs on by then, and begins
    // anew with another.
    if (at >= stages.length && ready && !now.wanted) {
      const further = new Promise((resolve) => { now.hurry = resolve; });
      await Promise.race([whole && !one.lies ? ready.then(() => new Promise((resolve) => setTimeout(resolve, WARM))) : ready, further]);
    }
    if (now) now.rehearse = null;
    if (whole) {
      const fresh = await instanceOf(module);
      // (Nothing is awaited from here on: a turn would be lost.)
      filled(fresh, runs.memory.buffer);
      if (engine === runs) engine = fresh;
      runs = fresh;
      modules.splice(0, modules.length, module);
      inOne = true;
      ({ lies = false } = one);
      now.staged = false;
      next();
      return;
    }
    // Put in between two turns of the game.
    const { exports } = await WebAssembly.instantiate(module, at ? { first: runs } : {});
    // (Another engine is made without those that are cut but the first.)
    if (!at || at >= cut) modules.push(module);
    if (!at) {
      runs = exports;
      // All the parts in this browser's cache: nothing is gained by a start on one.
      now = behind = { asked: [], rest: null, next: null, turns: [...turns], due: () => due(), gone: -Infinity, waiting: held, whole: null,
        staged: stages.length > 1, opens, plays: false, wanted: false, all: false, hurry: null, rehearse: null };
      comes();
      if (!now.staged) plays();
      return;
    }
    if (exports.civvis_request) {
      if (engine === runs) engine = exports;
      runs = exports;
    }
    now.turns.splice(0, passed + 1);
    passed = 0;
    now.staged = at + 1 < stages.length;
    now.wanted = now.all;
    now.hurry = null;
    if (!now.plays) plays();
    next();
    comes();
  };
  let begun;
  const first = new Promise((resolve) => { begun = resolve; }), all = brought({ ...sent, wasmUrl }, about, async (one) => {
    await put(one);
    if (now) begun();
  });
  await Promise.race([first, all]);
  now.rest = all.then(() => {
    compiled = inOne ? modules[0] : modules;
    behind = null;
    if (lies) keepCode(wasmUrl);
    tell({ behind: true, attempt, held: true, ...(lies && { whole: true }), ...(from && { patched: true }), ...(near && inOne && { joined: true }) });
  }).catch(async (error) => {
    now.whole = await arrived(wasmUrl, {}, now.plays ? { behind: true } : {});
    compiled = now.whole.module;
    if (!now.plays) plays();
    behind = null;
    tell({ behind: true, attempt: now.whole.attempt, held: true, whole: true, why: String((error && error.message) || error) });
    if (!now.waiting) await (ready = askedAgain(now));
  });
  // Told to the page above, and to whatever request comes to need it.
  now.rest.catch(() => { now.turns = []; now.staged = false; });
  if (held) await now.rest;
  // (Asked for when it is put to work, and the second may be in by then.)
  return now.whole || { module: compiled || modules[0], get instance() { return { exports: runs }; } };
}

// The whole engine, to go on with a world of this build's: another build's would
// make nonsense of its memory.
async function itself(wasmUrl, about, coming) {
  const wanted = wantedOf(wasmUrl), come = await arrived(wasmUrl, {}, about, true, coming);
  if (await versionOf(come.bytes) !== wanted) throw new Error("that engine is not this build's");
  return come;
}

// The same out of an older one, or of its first part and the others out of the browser's cache.
async function renewed(wasmUrl, old, delta, about, coming) {
  const wanted = wantedOf(wasmUrl), { bytes: sent, attempt } = await arrived(delta, null, about, false, coming);
  return madeHere(applyEngineDelta(old, await unzipped(sent)), wanted, attempt);
}
async function putTogether(wasmUrl, stages, others) {
  const wanted = wantedOf(wasmUrl);
  return madeHere(wholeEngine(...stages, ...await Promise.all(others.map((one) => engineHeld(one)))), wanted, 0);
}
async function madeHere(bytes, wanted, attempt) {
  if (await versionOf(bytes) !== wanted) throw new Error("the engine made here is not this build's");
  return { module: await WebAssembly.compile(bytes), attempt };
}

// Where each of the first part's stages ends in the one file they are in.
function endsOf(stages) {
  let end = stages.length > 1 ? 5 + 4 * stages.length : 0;
  return stages.map((size) => end += size);
}

// Brings the parts, one after the other. `put` is given each as it is compiled
// (`at`, which of them; `module`; `attempt`, how often it was asked for before),
// or without a module if it is passed over, and before each but the first how
// long it will be (`due`). `compile` makes a module of a part, and is given the
// first of them too. Where the whole engine (of `size` bytes) comes in place of the
// later ones it is the last that is put, as `whole`, and `lies` says that its file
// is in the browser's cache.
async function bring({ wasmUrl, whole: size, delta, parts: [first, ...later], bytes, turns, opens, cut = 1, held, near, from, versions }, about, put, compile = (part) => WebAssembly.compile(part)) {
  // How long this thread was at work since then: what came meanwhile lay there
  // unseen, and the line is no slower for it.
  const spent = busyMs, worked = () => busyMs - spent + putIn;
  let putIn = 0;
  const began = performance.now(), in_ = [], stages = [bytes[0]].flat(), sizes = bytes.flat(), come = [];
  let older = from, took = 0, seen = 0;
  const ends = endsOf(stages), end = ends.at(-1), of = sizes.slice(1).reduce((sum, size) => sum + size, 0);
  // One that is only data is no engine, and a world goes no further for it.
  const further = (at) => !(turns[at] <= turns[at - 1]);
  // The first file, and each of its stages as soon as that is in.
  const pieces = stages.map(() => new Promise((resolve) => { come.push(resolve); })), line = {};
  const file = arrived(first, null, about, (kept, size) => {
    if (kept[0][0] === 31 || size < ends[seen]) return;
    const all = stagesOf(laidOut(kept));
    while (size >= ends[seen]) come[seen](all[seen++]);
  }, line).then(async (one) => {
    took = performance.now() - began - worked();
    stagesOf(await unzipped(one.bytes)).forEach((piece, at) => come[at](piece));
  });
  const piece = (at) => Promise.race([pieces[at], file.then(() => pieces[at])]);
  const laid = async (sent) => {
    const plain = older ? await unzipped(sent) : sent, from_ = performance.now(), part = partOf(in_, plain);
    putIn += performance.now() - from_;
    if (older && await versionOf(part) !== versions[in_.length - 1]) throw new Error("the patched engine is not this build's");
    in_.push(part);
    // The others are the differences from this build's own parts.
    if (older && in_.length > versions.length) {
      in_.shift();
      older = null;
    }
    return part;
  };
  const [sent, old] = await Promise.all([piece(0), from && engineHeld(from)]);
  if (old) in_.push(old);
  const one = await laid(sent);
  const since = performance.now(), module = await compile(one, 0, one), able = FIRST_CODES * (performance.now() - since);
  await put({ at: 0, module, attempt: line.attempt });
  const ask = (at) => {
    const coming = {}, had = sizes.slice(1, at).reduce((sum, size) => sum + size, 0);
    const file = arrived(later[at - stages.length], null, { behind: true, of, had }, false, coming);
    file.catch(() => {});                                      // it is waited for in its turn
    return { file, coming };
  };
  let ahead = null, all = null;
  for (let at = 1; at < sizes.length; at++) {
    if (at === stages.length) {
      await file;
      // (A first part out of the browser's cache says nothing of the line.)
      const [lay] = performance.getEntriesByName ? performance.getEntriesByName(new URL(first, self.location.href).href).slice(-1) : [];
      const { userAgentData, connection } = self.navigator, times = delta ? DIFFERS : TIMES, within = times * took;
      if (near && userAgentData) {
        const now = performance.now();
        all = { file: putTogether(wasmUrl, [...in_], later).catch(() => null), coming: { since: now, at: now, bytes: size }, whole: size, times: 1, for: at };
      } else if ((delta || size) && userAgentData && !(connection && connection.saveData) && !(lay && lay.transferSize === 0) && !held && cut > at && within < Math.max(MEANWHILE, able)) {
        const coming = {}, whole = delta ? times * end : size, about = { behind: true, of: whole };
        const file = (delta ? renewed(wasmUrl, old, delta, about, coming) : itself(wasmUrl, about, coming)).catch(() => null);
        all = { file, coming, whole, times, for: within < Math.max(STRAIGHT, able) ? at : cut };
      }
    }
    if (all && at === all.for) {
      // (By the same pace: the first file was as much to send as one of its `times` pieces.)
      const { file, coming, whole, times } = all, pace = () => (took + coming.at - coming.since) / (whole / times + coming.bytes);
      put({ due: () => (whole - coming.bytes) * pace() - (performance.now() - coming.at) });
      const come = await file;
      if (come) {
        await put({ at, module: come.module, attempt: come.attempt, whole: true, lies: !delta && !near });
        return;
      }
      // It was not to be had, and the parts may be: on with this one.
      all = null;
    }
    // By the pace of the line from when the first was asked for to the last
    // that came. (A line that has stopped holds the world up no longer than
    // it was expected to: it goes on to the last turn it can.)
    const within = at < stages.length, goal = (within ? ends[at] : sizes[at]) + (further(at) ? 0 : sizes[at + 1]);
    const { file: whole, coming } = within ? { coming: line } : ahead || ask(at);
    ahead = null;
    const pace = () => (within ? coming.at - began - worked() : took + coming.at - coming.since) / ((within ? 0 : end) + coming.bytes);
    put({ due: () => (goal - coming.bytes) * pace() - (performance.now() - coming.at) });
    // One that will be passed over is not waited for before the next is asked for.
    const passes = () => !all && sizes[at + 1] * pace() < SOON;
    if (!within && at < cut && passes()) ahead = ask(at + 1);
    const part = await laid(within ? await piece(at) : (await whole).bytes);
    // A stage is passed over only where the next is as good as there (what
    // came while this thread was at work has still to be read): no first turn
    // is kept waiting to save the computer work.
    const soon = at + 1 < stages.length ? further(at + 1) && (!opens || (ends[at + 1] - coming.bytes) * pace() < NOW)
      : !within && passes();
    // Compiled beside the game.
    const passed = at < cut && (held || soon);
    await put({ at, module: passed ? null : await compile(part, at, one), attempt: coming.attempt });
  }
}

// ------------------------------------------------------------ code made aside
//
// Chrome compiles a function of the engine when it is first called, on the
// thread that calls it. The first turn a world plays calls 4,600 functions for
// the first time, and two thirds of its time is that; and where the game goes
// over from one part to the next it all comes again, for the next is another
// module: one turn of every first visit took five times as long as the one
// before it, 0.13 s on a fast computer and 0.5 s on one four times slower
// (2026-12-31).
//
// What is compiled belongs to the module and not to the thread. So the parts are
// brought by a thread of their own (`byHand`), which is not kept from it by the
// engine's work, and as soon as one is compiled another calls each function that
// the turns want (`poke`), on an empty memory, so that the code is there when the
// game comes to it. A function called so does nothing: the engine's stack is at
// address 0 there, every number it is given is the first address after that
// memory, and the first thing nearly all of them do is to read or write below the
// one or at the other, which ends them. (Given -1 they end as well, but one that
// took it for a count went round for 5 s. 19,000 of them in nine orders took 0.4 s
// each time, and none of them 3 ms.) Nothing it does is seen anywhere: the
// engine imports nothing, and that memory is thrown away. It cannot grow
// either, or the engine would ask for gigabytes of it.
//
// The whole engine is left as it is, or its code would be that of another module, and
// there is nothing in it to call them by. So that thread is given a copy of the world
// and plays its next turn on it, beside the engine that runs, and that is thrown away
// (`rehearse`). It takes 0.1 s on a fast computer, and 1 s on one of four slow cores.
//
// A call that never ends would be the end of that thread alone, which is given
// `ENOUGH` ms once the last part is in. Nobody waits for it longer than the world
// can go on without (`hurry`).
//
// Only Chromium compiles so late. And it is a third thread at work while the page
// draws its first pictures, so a computer that runs no more than two does it all
// on the engine's, as does a browser that cannot start one from here.
//
// One that runs a few more (`FEW`) has none to spare until the world plays. The page
// draws its first pictures, Chrome's own compilers are at work for both, and making the
// code of the first part's stages beside the engine took from the engine what it was to
// save it. There only the later parts' code is made so, and the thread that makes it is
// started when there is something for it to do. (2027-01-01: with four slow cores the
// first turn comes 0.2 s sooner on a fast line, and at 10 Mbit/s the second 0.35 and
// the twentieth 0.57. With eight fast ones the second would come 0.03 s later.)
const ASIDE = () => Boolean(self.navigator.userAgentData && self.navigator.hardwareConcurrency > 2 && typeof Worker === "function");
const FEW = () => self.navigator.hardwareConcurrency < 8;
const POKES = "pokes", ENOUGH = 5000;
const clock = () => performance.timeOrigin + performance.now();
let dueAt = null;

// The parts for `put`, by that thread or, where there is none, by this one.
async function brought(sent, about, put) {
  let begun = false;
  const given = (one) => {
    begun = true;
    return put(one);
  };
  if (!sent.held && ASIDE()) {
    try {
      return await aside(sent, about, given);
    } catch (error) {
      if (begun) throw error;
    }
  }
  return bring(sent, about, given);
}

function aside(sent, about, put) {
  const hand = new Worker(self.location.href);
  return new Promise((resolve, reject) => {
    const made = new Map();
    let last = Promise.resolve();
    hand.onmessage = ({ data: { loading, due, one, poked, all, failed, over } }) => {
      if (over) {
        hand.terminate();
        return;
      }
      if (due !== undefined) put({ due: () => due - clock() });
      // (Of the first file it says what this thread would: a world may play on
      // one of its stages by now.)
      if (loading) tell(loading.behind ? loading : { ...loading, ...about, ...(loading.bytes && { bytes: loading.bytes + (about.had || 0) }) });
      if (one) {
        const ready = one.code && new Promise((done) => { made.set(one.at, done); });
        last = last.then(() => put({ ...one, ready, ...(one.whole && { hand }) }));
        last.catch(reject);
      }
      if (poked) made.get(poked)();
      if (all) last.then(resolve, reject);
      if (failed) last.then(() => reject(new Error(failed)), reject);
    };
    hand.onerror = (event) => reject(new Error(event.message || "the parts' thread stopped"));
    hand.postMessage({ hand: sent });
  }).catch((error) => {
    hand.terminate();
    throw error;
  });
}

// That thread. It stays until the last code is made.
async function byHand(sent) {
  const { cut = 1, turns } = sent, codes = new Map(), few = FEW(), stages = few ? [sent.bytes[0]].flat().length : 0;
  let wants = null, poker = null, poking = null, made = null, last = null, whole = false, spare = few ? null : new Worker(self.location.href);
  const put = ({ due, ...one }) => {
    if (due) {
      dueAt = () => clock() + due();
      self.postMessage({ due: dueAt() });
      return;
    }
    const code = codes.get(one.at);
    ({ whole = false } = one);
    self.postMessage({ one: { ...one, code: Boolean(code || whole) } });
    if (!code && !whole) return;
    // Of the one before it no more is wanted, and it may be waited for.
    if (poker) {
      poker.terminate();
      made();
    }
    poking = new Promise((resolve) => { made = resolve; }).then(() => self.postMessage({ poked: one.at }));
    if (whole) {
      rehearsed = made;
      return;
    }
    poker = spare || new Worker(self.location.href);
    spare = null;
    poker.onmessage = poker.onerror = made;
    poker.postMessage({ poke: { module: one.module, first: code.first } });
  };
  // (The first makes the world while the next is on its way, and is given no help.
  // Nor is a stage where there are few cores; what the last of them that has code
  // wants is what the whole engine will be asked for, all the same.)
  const compile = (part, at, first) => {
    let code = null;
    try {
      if (at && at < stages) {
        if (turns[at] > turns[at - 1]) last = part;
      } else if (at && at <= cut) code = pokable(part, first, at === cut ? wants || (last && pokable(last, first).wants) : null);
    } catch (_) {
      // An engine that is not as this knows it is compiled as it is.
    }
    if (code) {
      wants = code.wants;
      codes.set(at, code);
    }
    return WebAssembly.compile(code ? code.bytes : part);
  };
  try {
    await bring(sent, { of: endsOf([sent.bytes[0]].flat()).at(-1) }, put, compile);
    self.postMessage({ all: true });
    await Promise.race([poking, new Promise((resolve) => setTimeout(resolve, ENOUGH))]);
    // (A world that stands still asks for no turn.)
    if (whole) {
      made();
      await poking;
    }
  } catch (error) {
    self.postMessage({ failed: String((error && error.message) || error) });
  }
  // (Ended by the one that began it. One that closed itself was still there a minute
  // later in many visits, and with it all it held: the parts, and the copy of the
  // engine's memory that `rehearse` was given, 90 to 180 MB. Chrome, 2027-01-01.)
  self.postMessage({ over: true });
}

// A turn of the world that plays, on a copy of it and of the engine it will play on.
let rehearsed = null;
async function rehearse({ module, memory, asked }) {
  try {
    await adopt(module, memory);
    request(...asked);
  } catch (_) {
    // The engine that runs will say so, if it comes to that.
  }
  rehearsed();
}

// Each of a module's functions in the table `pokable` gave it, called once.
async function poke({ module, first }) {
  Error.stackTraceLimit = 0;
  const kinds = {
    memory: ({ least }) => new WebAssembly.Memory({ initial: least, maximum: least }),
    table: ({ least }) => new WebAssembly.Table({ element: "anyfunc", initial: least }),
    global: ({ value, mutable }) => new WebAssembly.Global({ value, mutable }, value === "i64" ? 0n : 0),
  };
  const { exports: { [POKES]: table } } = await WebAssembly.instantiate(module, { first: Object.fromEntries(first.map((one) => [one.name, kinds[one.kind](one)])) });
  // (As text, which is a number of whatever kind is asked for.)
  const beyond = Array(16).fill(String(65536 * first.find(({ kind }) => kind === "memory").least));
  for (let which = 0; which < table.length; which++) {
    try {
      table.get(which)(...beyond);
    } catch (_) {
      // As it should.
    }
  }
  self.postMessage({ poked: true });
}

// A later part of the engine with one more table, of the functions to call: what
// it has of those a turn wants. That is every function the `start`, on which a
// world is made, had not or had less of, the longest first; or those of a part
// before it (`only`), where this one has far more than is wanted soon. With what
// it takes from the first part, to make something in its place (`first`), and
// which functions they are (`wants`).
function pokable(part, start, only) {
  let bytes = part, at = 0;
  const number = () => {
    let value = 0, shift = 0, byte;
    do {
      byte = bytes[at++];
      value |= (byte & 127) << shift;
      shift += 7;
    } while (byte & 128);
    return value >>> 0;
  };
  const leb = (value) => {
    const out = [];
    for (; value > 127; value >>>= 7) out.push(value & 127 | 128);
    return [...out, value];
  };
  const sections = () => {
    const found = [];
    for (at = 8; at < bytes.length;) {
      const from = at, id = bytes[at++], size = number();
      found.push({ id, from, body: at, end: at += size });
    }
    return found;
  };
  // Where each function begins and ends, two numbers each.
  const bodies = (from) => {
    at = from;
    const found = new Int32Array(2 * number());
    for (let which = 0; which < found.length; at = found[which - 1]) {
      const size = number();
      found[which++] = at;
      found[which++] = at + size;
    }
    return found;
  };
  bytes = start;
  const before = bodies(sections().find(({ id }) => id === 10).body);
  bytes = part;
  const all = sections(), find = (one) => all.find(({ id }) => id === one), code = bodies(find(10).body);
  const text = () => {
    const long = number();
    return UTF8_DECODER.decode(bytes.subarray(at, at += long));
  };
  // What it takes, and how much of it at least.
  const first = [], limits = () => {
    const most = bytes[at++] & 1, least = number();
    if (most) number();
    return least;
  };
  at = find(2).body;
  for (let left = number(); left > 0; left--) {
    text();
    const name = text(), kind = bytes[at++];
    if (kind === 1) at++;
    if (kind === 1 || kind === 2) first.push({ name, kind: kind === 1 ? "table" : "memory", least: limits() });
    else if (kind === 3) first.push({ name, kind: "global", value: { 127: "i32", 126: "i64", 125: "f32", 124: "f64" }[bytes[at++]], mutable: bytes[at++] === 1 });
    else throw new Error("it takes a function");
  }
  const size = (which) => code[2 * which + 1] - code[2 * which];
  const same = (which) => {
    const mine = code[2 * which], its = before[2 * which], long = size(which);
    if (before[2 * which + 1] - its !== long) return false;
    for (let byte = 0; byte < long; byte++) if (start[its + byte] !== part[mine + byte]) return false;
    return true;
  };
  const wants = only || Array.from({ length: code.length / 2 }, (_, which) => which).filter((which) => !same(which));
  const listed = [...wants].sort((one, other) => size(other) - size(one)), tables = find(4);
  let table = first.filter(({ kind }) => kind === "table").length;
  if (tables) {
    at = tables.body;
    table += number();
  }
  const pieces = [part.subarray(0, 8)];
  const written = (id, ...body) => pieces.push(Uint8Array.from([id, ...leb(body.reduce((sum, one) => sum + one.length, 0))]), ...body.map((one) => Uint8Array.from(one)));
  const longer = ({ id, body, end }, more) => {
    at = body;
    const had = number();
    written(id, leb(had + 1), part.subarray(at, end), more);
  };
  const its = [0x70, 0, ...leb(listed.length)];
  let put = Boolean(tables);
  for (const found of all) {
    // A list of tables stands before what the module has of its own after it.
    if (!put && found.id > 4) {
      written(4, [1], its);
      put = true;
    }
    if (found.id === 4) longer(found, its);
    else if (found.id === 7) longer(found, [POKES.length, ...UTF8_ENCODER.encode(POKES), 1, ...leb(table)]);
    else if (found.id === 9) longer(found, [2, ...leb(table), 0x41, 0, 0x0b, 0, ...leb(listed.length), ...listed.flatMap(leb)]);
    else pieces.push(part.subarray(found.from, found.end));
  }
  return { bytes: laidOut(pieces), first, wants };
}

// How many ms a watched world that is asked to go on from a turn
// (`/state?have=SEED:TURN:`) is held for the next part's sake: until it is in,
// if the parts that are in were not made for the turn, and else its share of
// the time until then. (Their parts are made for a page that has the engine play
// a turn ahead of each, `paths=1`, and one that has more of them played is that
// much further on.) And whatever a stage is not made for, until there is one that
// is.
function heldFor(method, path, body) {
  if (behind && behind.staged && !(behind.opens &&= OPENS.test(`${method} ${path} ${body || ""}`))) return Infinity;
  const from = behind && method === "GET" && /^\/state\?have=\d+:(\d+):/.exec(path);
  if (!from) return 0;
  const left = behind.turns[0] - from[1] - Math.max(0, (/&paths=([2-5])\b/.exec(path)?.[1] ?? 1) - 1);
  if (left <= 0) return Infinity;
  const share = (behind.hurry ? 0 : behind.due()) / left - (performance.now() - behind.gone);
  if (share > 0) return share;
  behind.gone = performance.now();
  return 0;
}

// Another engine in place of the one that had only some of its parts, come to
// where that one was; `answer` is of the last thing it was asked.
async function askedAgain({ asked }, heard = () => {}) {
  engine = await instanceOf(compiled);
  stopped = false;
  let answer = null;
  for (const one of asked) answer = request(...one);
  heard(answer);
  return engine;
}

// An engine of a module `boot` or `leave` had: the whole one, or its parts,
// each put in the last of them that is an engine by itself.
async function instanceOf(module) {
  let runs = {};
  for (const part of [module].flat()) {
    const { exports } = await WebAssembly.instantiate(part, { first: runs });
    if (exports.civvis_request) runs = exports;
  }
  return runs;
}

// The answer to one request, on as much of the engine as there is.
async function answered(asked) {
  const short = behind;
  if (!short) return request(...asked);
  short.asked.push(asked);
  if (short.rehearse && /^\/state\?have=/.test(asked[1])) short.rehearse(asked);
  try {
    return request(...asked);
  } catch (_) {
    let answer = null;
    short.waiting = true;
    if (behind) hurried(true);
    // Before anything is awaited, so that what the page asks next waits too.
    ready = short.rest.then(() => askedAgain(short, (last) => { answer = last; }));
    tell({ behind: true, wanted: true });
    await ready;
    return answer;
  }
}

// The stages of the first part as it was sent: the engine as far as a world is
// made on it, as far as its first turns go, and all of that part, each the
// difference from those before it. In front stand how many they are and their
// sizes. (Nothing else is sent so, and is one by itself.)
function stagesOf(sent) {
  if (sent[0] !== 67 || sent[2] !== 83) return [sent];
  const view = new DataView(sent.buffer, sent.byteOffset), count = sent[4];
  let at = 5 + 4 * count;
  return Array.from({ length: count }, (_, which) => sent.subarray(at, at += view.getUint32(5 + 4 * which, true)));
}

// A part of the engine as it runs, from the one that was sent and those `before`
// it. The first is sent as it is, and so were all of them until 2026-12-31;
// since then each other is sent as the difference from the ones before it, laid
// end to end (`applyEngineDelta`).
const partOf = (before, sent) => sent[0] === 67 ? applyEngineDelta(laidOut(before), sent) : sent;

// The engine out of its parts as they were sent, byte for byte. The first is
// the engine with some of it left out and some of its lists longer at the end;
// each of the others has some functions whole, and ends in a note that says
// which they are (a bit a function) and how much longer the lists are. What
// the engine says of its rare branches lies in the first that says anything.
function wholeEngine(...sent) {
  const modules = [];
  for (const one of sent.flatMap(stagesOf)) modules.push(partOf(modules, one));
  const [first, ...later] = modules;
  const number = (bytes, at) => {
    let value = 0, scale = 1;
    for (;;) {
      const byte = bytes[at++];
      value += (byte & 127) * scale;
      if (byte < 128) return [value, at];
      scale *= 128;
    }
  };
  const leb = (value) => {
    const out = [];
    for (; value > 127; value = Math.floor(value / 128)) out.push(value % 128 + 128);
    return Uint8Array.from([...out, value]);
  };
  const sections = (bytes) => {
    const found = [];
    for (let at = 8; at < bytes.length;) {
      const [size, from] = number(bytes, at + 1);
      found.push({ id: bytes[at], start: at, from, end: from + size });
      at = from + size;
    }
    return found;
  };
  // What a later one has of the engine's data, which the first has not.
  const data = (bytes) => dataIn(bytes, sections(bytes).find((one) => one.id === 11), number);
  const late = later.map((bytes) => ({ bytes, pieces: data(bytes) })).find((one) => one.pieces.length);
  // What it says of its rare branches (`tools/engine_hints.mjs`).
  const rare = (bytes) => sections(bytes).find(({ id, from }) => {
    if (id !== 0) return false;
    const [size, at] = number(bytes, from);
    return String.fromCharCode(...bytes.subarray(at, at + size)) === "metadata.code.branch_hint";
  });
  const longer = new Map();
  let count = 0;
  const others = later.filter((bytes) => sections(bytes).some((one) => one.id === 10)).map((bytes) => {
    const its = sections(bytes), note = its[its.length - 1];
    let [name, noted] = number(bytes, note.from), at, lists;
    noted += name;
    [count, at] = number(bytes, its.find((one) => one.id === 10).from);
    const where = bytes.subarray(noted, noted += Math.ceil(count / 8));
    [lists, noted] = number(bytes, noted);
    for (; lists > 0; lists--) {
      let id, more, size;
      [id, noted] = number(bytes, noted);
      [more, noted] = number(bytes, noted);
      [size, noted] = number(bytes, noted);
      longer.set(id, [more, size]);
    }
    return { bytes, where, at };
  });
  const parts = [first.subarray(0, 8)];
  const written = (id, body) => {
    parts.push([id], leb(body.reduce((sum, part) => sum + part.length, 0)));
    for (const part of body) parts.push(part);
  };
  const says = rare(first) ? null : later.find(rare), said = says && rare(says);
  for (const { id, start, from, end } of sections(first)) {
    // It stands before the code it is about.
    if (id === 10 && said) parts.push(says.subarray(said.start, said.end));
    if (longer.has(id)) {
      const [more, size] = longer.get(id), [had, at] = number(first, from);
      written(id, [leb(had - more), first.subarray(at, end - size)]);
    } else if (id === 10) {
      let [, ours] = number(first, from);
      const bodies = [leb(count)];
      for (let which = 0; which < count; which++) {
        const [mine, begun] = number(first, ours);
        let body = first.subarray(ours, begun + mine);
        ours = begun + mine;
        for (const other of others) {
          const [size, met] = number(other.bytes, other.at);
          if (other.where[which >> 3] & (1 << (which & 7))) body = other.bytes.subarray(other.at, met + size);
          other.at = met + size;
        }
        bodies.push(body);
      }
      written(id, bodies);
    } else if (id === 11 && late) {
      const body = first.slice(start, end), its = data(first);
      let which = 0;
      for (const { place, at, size } of late.pieces) {
        while (its[which].place + its[which].size <= place) which++;
        body.set(late.bytes.subarray(at, at + size), its[which].at - start + place - its[which].place);
      }
      parts.push(body);
    } else {
      parts.push(first.subarray(start, end));
    }
  }
  return laidOut(parts);
}

// The pieces of data a module puts in memory: at which address each goes
// (`place`), and where in the module it is.
function dataIn(bytes, section, number) {
  const found = [];
  if (!section) return found;
  let [left, at] = number(bytes, section.from);
  for (; left > 0; left--) {
    let place, size;
    // (A kind, 0, and the address as an instruction that says it.)
    [place, at] = number(bytes, at + 2);
    [size, at] = number(bytes, at + 1);
    found.push({ place, at, size });
    at += size;
  }
  return found;
}

// ------------------------------------------------------- an engine, patched
//
// The engine changes with nearly every build and a browser that had one
// build's downloaded the next build's whole: megabytes for a file that is
// mostly the one it holds. A build is published with the differences from
// the engines the site served before it (`beta/engine_delta.mjs`, where the
// format is set out), 0.4 to 1.7 MB each. When the page's browser holds
// one of those engines the page says so before its first request
// (`engineFrom`: the held engine's address and the difference's), and this
// build's engine is made here: the old one read out of the browser's cache,
// the difference fetched and applied, and the result run only if it is this
// build's engine byte for byte, which its address says (`v`, the SHA-256 of
// the file, `beta/cache_bust.py`). Anything short of that and the whole
// engine is downloaded as before.
let engineFrom = null;

// A stream's bytes, all of them; `heard` is told of each piece as it comes.
// When `expectedSize` is known and trustworthy (unencoded Content-Length),
// write directly into one preallocated buffer to avoid retaining every chunk
// alongside the assembled copy.
async function gathered(stream, heard, expectedSize = 0) {
  const reader = stream.getReader();
  if (expectedSize > 0) {
    let out = new Uint8Array(expectedSize);
    let at = 0;
    for (;;) {
      const part = await reader.read();
      if (part.done) break;
      if (heard) heard();
      const chunk = part.value;
      const need = at + chunk.byteLength;
      if (need > out.length) {
        const grown = new Uint8Array(Math.max(need, out.length + Math.min(out.length, 2 * 1024 * 1024)));
        grown.set(out.subarray(0, at));
        out = grown;
      }
      out.set(chunk, at);
      at = need;
    }
    return at === out.length ? out : out.slice(0, at);
  }
  const parts = [];
  let size = 0;
  for (;;) {
    const part = await reader.read();
    if (part.done) break;
    if (heard) heard();
    parts.push(part.value);
    size += part.value.byteLength;
  }
  const whole = new Uint8Array(size);
  let at = 0;
  for (let i = 0; i < parts.length; i++) {
    whole.set(parts[i], at);
    at += parts[i].byteLength;
    parts[i] = null;
  }
  parts.length = 0;
  return whole;
}

// A file's bytes, given up on if it stops arriving.
async function fetchedWhole(what, url, options) {
  const abort = new AbortController();
  let timer = 0;
  const watch = () => {
    clearTimeout(timer);
    timer = setTimeout(() => abort.abort(), STALL_MS);
  };
  watch();
  try {
    const response = await fetch(url, { ...options, signal: abort.signal });
    if (!response.ok) throw new Error(`${what}: ${response.status}`);
    // Local cache reads (`only-if-cached`) already live on disk; reading via
    // `arrayBuffer()` avoids holding streamed chunks beside the assembled copy
    // (~20 MB peak RAM saved on the old WASM engine during delta patching).
    if (options && options.cache === "only-if-cached") {
      return new Uint8Array(await response.arrayBuffer());
    }
    const encoded = response.headers && response.headers.get("content-encoding");
    const rawLen = !encoded && response.headers ? Number(response.headers.get("content-length")) : 0;
    const expected = Number.isSafeInteger(rawLen) && rawLen > 0 && rawLen <= 64 * 1024 * 1024 ? rawLen : 0;
    return await gathered(response.body, watch, expected);
  } catch (error) {
    throw new Error(`${what}: ${(error && error.message) || error}`.replace(`${what}: ${what}: `, `${what}: `));
  } finally {
    clearTimeout(timer);
  }
}

// The new engine: `old` with `delta` applied (`beta/engine_delta.mjs`).
function applyEngineDelta(old, delta) {
  if (delta[0] !== 67 || delta[1] !== 86 || delta[2] !== 68 || delta[3] !== 49) {
    throw new Error("not an engine difference");
  }
  let at = 4;
  const header = () => {
    let value = 0, scale = 1;
    for (;;) {
      const byte = delta[at++];
      value += (byte & 0x7f) * scale;
      if (byte < 0x80) return value;
      scale *= 128;
    }
  };
  const newSize = header(), oldSize = header(), steps = header();
  const ctrlLen = header(), runsLen = header(), dataLen = header(), extraLen = header(), gapsLen = header();
  let ctrlAt = at, runsAt = ctrlAt + ctrlLen, dataAt = runsAt + runsLen, extraAt = dataAt + dataLen;
  if (extraAt + extraLen + gapsLen !== delta.length || old.length !== oldSize) {
    throw new Error("an engine difference for another engine");
  }
  const out = new Uint8Array(newSize);
  // Most steps are short. Avoid making a typed array view for each
  // of them. Large stretches still use the native bulk copy.
  const copy = (source, start, length, dest) => {
    if (length < 32) {
      for (let i = 0; i < length; i++) out[dest + i] = source[start + i];
    } else {
      out.set(source.subarray(start, start + length), dest);
    }
  };
  let to = 0, from = 0, zeros = 0, changed = 0;
  // The publisher verifies each patch by running this worker in a Node
  // context. Looking up Math.min across that boundary for every run
  // costs more than the copy itself.
  for (let step = 0; step < steps; step++) {
    let extra = 0, length = 0, seek = 0;
    for (let scale = 1; ; scale *= 128) { const b = delta[ctrlAt++]; extra += (b & 0x7f) * scale; if (b < 0x80) break; }
    for (let scale = 1; ; scale *= 128) { const b = delta[ctrlAt++]; length += (b & 0x7f) * scale; if (b < 0x80) break; }
    for (let scale = 1; ; scale *= 128) { const b = delta[ctrlAt++]; seek += (b & 0x7f) * scale; if (b < 0x80) break; }
    from += seek % 2 ? -((seek + 1) / 2) : seek / 2;
    if (from < 0 || from + length > oldSize || to + extra + length > newSize) {
      throw new Error("an engine difference that reads outside its engines");
    }
    copy(delta, extraAt, extra, to);
    to += extra;
    extraAt += extra;
    // The old engine's bytes, and then the few of them that changed.
    copy(old, from, length, to);
    for (let left = length, spot = to; left > 0;) {
      if (zeros === 0 && changed === 0) {
        for (let scale = 1; ; scale *= 128) { const b = delta[runsAt++]; zeros += (b & 0x7f) * scale; if (b < 0x80) break; }
        for (let scale = 1; ; scale *= 128) { const b = delta[runsAt++]; changed += (b & 0x7f) * scale; if (b < 0x80) break; }
      }
      if (zeros > 0) {
        const skip = zeros < left ? zeros : left;
        zeros -= skip; spot += skip; left -= skip;
        continue;
      }
      const count = changed < left ? changed : left;
      for (let t = 0; t < count; t++) out[spot + t] += delta[dataAt + t];
      changed -= count; spot += count; left -= count; dataAt += count;
    }
    to += length;
    from += length;
  }
  if (to !== newSize) throw new Error("an engine difference that does not fill its engine");
  return out;
}

// What the page reads of the engine for this thread (`ENGINE_FILES` in shim.js).
//
// Safari passes what a worker fetches through the page's thread. That one is
// drawing its first map just then, so each `fetch` here stood still until it
// had a moment, and so did each answer: an engine that lay in the cache in its
// parts was ready to run 575 ms after the page was opened. The page asks for
// them before it has anything to draw, and it is at 180 ms.
//
// By address: what will be the file's bytes, or null if the page could not
// read it, or has not in the time a line is given. This thread then asks.
const handed = new Map();
function handOver({ engineFiles, engineFile, bytes }) {
  for (const url of engineFiles || []) {
    let come;
    const file = new Promise((resolve) => { come = resolve; });
    setTimeout(come, STALL_MS, null);
    handed.set(url, { file, come });
  }
  if (engineFile && handed.has(engineFile)) handed.get(engineFile).come(bytes ? new Uint8Array(bytes) : null);
}

// An engine this browser holds: out of its cache or not at all, since the old
// one is never downloaded to make the new one. It may lie there in its parts.
async function engineHeld(held) {
  const kept = async (url) => {
    const brought = handed.get(url), bytes = brought && await brought.file;
    handed.delete(url);
    return bytes || fetchedWhole("the engine held", url, { cache: "only-if-cached", mode: "same-origin" });
  };
  return Array.isArray(held) ? wholeEngine(...await Promise.all(held.map(kept))) : kept(held);
}

// A difference as it was sent. A host that served it with `Content-Encoding:
// gzip` has already decoded it.
const unzipped = (sent) => sent[0] === 0x1f && sent[1] === 0x8b
  ? gathered(new Blob([sent]).stream().pipeThrough(new DecompressionStream("gzip")))
  : sent;

async function versionOf(bytes) {
  const digest = new Uint8Array(await self.crypto.subtle.digest("SHA-256", bytes));
  return Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

// This build's engine, run only if `bytes` are that: its address has the
// SHA-256 of the file (`v`, beta/cache_bust.py).
function wantedOf(wasmUrl) {
  const wanted = new URL(wasmUrl, self.location.href).searchParams.get("v") || "";
  if (!/^[0-9a-f]{64}$/.test(wanted) || !self.crypto || !self.crypto.subtle) {
    throw new Error("an engine made here could not be checked");
  }
  return wanted;
}

// The whole engine out of its parts, which are all in the browser's cache. It
// starts no sooner than they do, but it is the engine whose compiled code the
// browser can keep ("compiled code, for the next visit"), and one module where
// the page brings them. Or the engine as it is, where that is what lies there.
// It is compiled while its version is read: neither takes this thread's time.
async function joined(wasmUrl, held) {
  const wanted = wantedOf(wasmUrl), bytes = await engineHeld(held);
  const [version, result] = await Promise.all([versionOf(bytes), WebAssembly.instantiate(bytes, {})]);
  if (version !== wanted) throw new Error("the joined engine is not this build's");
  return result;
}

async function patched(wasmUrl, from) {
  const wanted = wantedOf(wasmUrl);
  if (typeof DecompressionStream !== "function") throw new Error("a difference could not be read here");
  tell({ attempt: 0, patching: true });
  let [old, sent] = await Promise.all([
    engineHeld(from.held),
    // At the priority the whole engine is asked at, for the same reason.
    fetchedWhole("the engine's difference", from.delta, { priority: "low" }),
  ]);
  let delta = await unzipped(sent);
  sent = null;
  const bytes = applyEngineDelta(old, delta);
  old = delta = null;
  if (await versionOf(bytes) !== wanted) throw new Error("the patched engine is not this build's");
  return WebAssembly.instantiate(bytes, {});
}

// ------------------------------------------- compiled code, for the next visit
//
// Chrome keeps the code it compiled for a module beside that module in its
// cache, and the next visit takes it up. Only for a response out of that cache,
// though: an engine patched here is run from its bytes, so the visit after an
// update left nothing, and the one after that, which has the whole engine in the
// cache, compiled all of it again.
//
// Once the whole engine has arrived (`keepWholeEngine` in shim.js) it is
// compiled from the cache too. A browser process has one copy of the code of a
// module, whoever asked for it, so this takes up what the running engine has
// (20 ms, nothing compiled twice), and what is compiled from then on is kept
// as well. Read out of the cache or not at all. Not in Safari or Firefox: they
// would compile it a second time, and neither has `userAgentData`. Nor of an
// engine in parts, which is another module than the whole. So a first visit
// leaves code where the line brings the whole engine in time ("an engine in
// parts"). Where it does not, the next finds all the parts in the cache, runs the
// whole engine joined of them (`joined`) and has it fetched once it is idle; and
// every visit after that has the code.
let codeKept = null;
async function keepCode(wasmUrl) {
  if (codeKept || !compiled || Array.isArray(compiled) || !self.navigator.userAgentData) return;
  try {
    codeKept = await WebAssembly.compileStreaming(
      fetch(wasmUrl, { cache: "only-if-cached", mode: "same-origin" }));
    self.postMessage({ loading: { codeKept: true } });
  } catch (_) {}   // The next visit compiles it, as it always did.
}

// ---------------------------------------------------------------------- forks
//
// The module imports nothing and keeps everything it knows in its own memory:
// the game, the turns behind it, both halves of a split. Between two requests
// nothing of it is anywhere else. So a second instance of the same module,
// given a copy of that memory, *is* the same engine, and from there the two
// play their own histories. Copying takes about as long as the memory is big
// (a few tens of milliseconds) where saving a game and loading it takes
// seconds, and a fork runs on its own thread: this is what lets many futures
// of one world be played at the same time (`shim.js`, "forks").

const PAGE_BYTES = 65536;

// This engine's memory as it stands: one half of a fork.
function leave() {
  return { module: compiled, memory: engine.memory.buffer.slice(0) };
}

// Become the engine that memory was taken from. `ready` is replaced before
// anything is awaited, so a request posted straight after this one waits for
// the adopted engine rather than fetching a new one.
function adopt(module, memory) {
  ready = instanceOf(module).then((fresh) => {
    filled(fresh, memory);
    // It has been written over, and is given back here and now. Left to be
    // collected it lay beside this engine's own, as large, for as long as the
    // thread had nothing to do, which one that waits on a person does not.
    memory.transfer?.(0);
    compiled = module;
    engine = fresh;
    stopped = false;
    return engine;
  });
  return ready;
}

// That engine, with the memory of another.
function filled(fresh, memory) {
  const short = memory.byteLength - fresh.memory.buffer.byteLength;
  if (short < 0 || short % PAGE_BYTES !== 0) {
    throw new Error("that memory was not taken from this engine");
  }
  if (short > 0) fresh.memory.grow(short / PAGE_BYTES);
  new Uint8Array(fresh.memory.buffer).set(new Uint8Array(memory));
}

// The same engine from its beginning, with no world in it: what a page asks
// for when the one it had has stopped. Nothing is downloaded or compiled. A
// thread that has no engine is handed another's `module` for it, which is
// that engine's code as far as it is compiled (`shim.js`, "the next visit's
// world").
function afresh(module) {
  if (module) compiled = module;
  ready = (async () => {
    if (behind) {
      behind.waiting = true;
      hurried(true);
      await behind.rest.catch(() => {});
    }
    engine = await instanceOf(compiled);
    stopped = false;
    return engine;
  })();
  return ready;
}

// Read a length-prefixed answer out of the module's memory and free it.
function take(ptr) {
  const { view, bytes: mem } = memoryViews();
  const length = view.getUint32(ptr, true);
  const bytes = mem.slice(ptr + 4, ptr + 4 + length);
  engine.civvis_free(ptr, 4 + length);
  return bytes;
}

// A Rust panic on wasm32 aborts, and all the caller sees is `unreachable` and
// a list of function indices. The module records the message before it dies,
// and its memory survives the trap, so the real diagnosis is still there to be
// asked for.
function lastPanic() {
  try {
    const text = UTF8_DECODER.decode(take(engine.civvis_last_panic()));
    return text || null;
  } catch (error) {
    return null;
  }
}

// Where the engine stopped, for a crash that says nothing: an index past the
// end of a list, an empty `Option` (tools/engine_checks.mjs). The browser gives
// each function on the way there by its number and its place in the file, the
// innermost first, and the build's `functions.map` has the names.
function stoppedAt(error) {
  const places = String((error && error.stack) || "").match(/wasm-function\[\d+\](?::0x[\da-f]+)?/g);
  return places ? ` at ${places.slice(0, 5).join(", ")}` : "";
}

// An error in the engine ends it: what it was doing is half done, and it holds
// on to what it had in hand, so nothing it is asked after that is answered.
// The page is told so with the refusal (`stopped`) and asks for another engine
// (`fork: "fresh"`; `shim.js`, "an engine that has stopped").
let stopped = false;

function request(method, path, body, seed) {
  if (stopped) throw new Error("the engine has stopped");
  const began = performance.now();
  const encoded = UTF8_ENCODER.encode(
    JSON.stringify({ method, path, body: body || "", seed }),
  );
  try {
    const inPtr = engine.civvis_alloc(encoded.length);
    // Every view is taken *after* the call that might have grown the module's
    // memory: growth detaches the old ArrayBuffer, and a view built before it
    // reads zeroes.
    memoryViews().bytes.set(encoded, inPtr);

    // Copied out of the module's memory before it is freed, and sent on as a
    // transferable so the answer crosses to the page without a second copy.
    const answer = take(engine.civvis_request(inPtr, encoded.length));
    busyMs += performance.now() - began;
    return answer;
  } catch (error) {
    stopped = true;
    throw error;
  }
}

// How long the engine has spent answering, since it began.
let busyMs = 0;

// The engine cannot see the computer from inside a page, so its answer to
// `/machine-metrics` says nothing of it. What is known here is added: the
// memory the module holds, and the time it has spent at work. A page that
// shows what it costs (Doctor Strange's Civ 6, `strangeMeasure`) reads how
// busy the engine is from two of these.
function metered(answer) {
  try {
    const told = JSON.parse(UTF8_DECODER.decode(answer));
    if (!told || typeof told !== "object" || Array.isArray(told)) return answer;
    told.engine_bytes = engine.memory.buffer.byteLength;
    told.engine_busy_ms = Math.round(busyMs);
    return UTF8_ENCODER.encode(JSON.stringify(told));
  } catch (error) {
    return answer;
  }
}

self.onmessage = async (event) => {
  if (event.data.engineFrom) {
    engineFrom = event.data.engineFrom;
    return;
  }
  if (event.data.engineHalves) {
    halves = event.data.engineHalves;
    return;
  }
  if (event.data.engineHeld) {
    keepCode(event.data.engineHeld);
    return;
  }
  if (event.data.engineFiles || event.data.engineFile) {
    handOver(event.data);
    return;
  }
  if (event.data.kept) {
    wakes(event.data);
    return;
  }
  // (What a thread is for that an engine's has started: "code made aside".)
  if (event.data.hand) {
    byHand(event.data.hand);
    return;
  }
  if (event.data.rehearse) {
    rehearse(event.data.rehearse);
    return;
  }
  if (event.data.poke) {
    poke(event.data.poke).catch(() => self.postMessage({ poked: false }));
    return;
  }
  const { id, method, path, body, wasmUrl, seed, fork } = event.data;
  try {
    if (fork === "adopt") {
      await adopt(event.data.module, event.data.memory);
      self.postMessage({ id, ok: true, answer: null });
      return;
    }
    if (fork === "fresh") {
      await afresh(event.data.module);
      self.postMessage({ id, ok: true, answer: null });
      return;
    }
    // `ready` is another engine after a request that needed the rest of it:
    // whatever was waiting for the one before it waits for that one. Nothing
    // is awaited between the last look at it and the asking.
    let held = false;
    for (let waited; ;) {
      await (waited = boot(wasmUrl));
      if (waited !== ready) continue;
      if (!fork && behind && behind.staged && AFTERWARDS.test(`${method} ${path}`)) {
        await Promise.race([behind.next, behind.rest]).catch(() => {});
        continue;
      }
      const wait = fork ? 0 : heldFor(method, path, body);
      if (!(wait > 0)) break;
      const come = Promise.race([behind.next, behind.rest]);
      if (wait < Infinity) {
        await Promise.race([come, new Promise((resolve) => setTimeout(resolve, wait))]).catch(() => {});
        continue;
      }
      // One that is in goes in as it is. (Until a world plays, the page says
      // that it waits of the first part.)
      if (!hurried() && !held && behind.plays) {
        held = true;
        tell({ behind: true, wanted: true });
      }
      await come.catch(() => {});
    }
    if (held && !(behind && behind.waiting)) tell({ behind: true, wanted: false });
    if (fork === "leave") {
      // One that is only wanted if it costs no wait (`shim.js`, "the next
      // turn, played ahead") is not made while the rest is on its way:
      // everything asked meanwhile would wait for that as well.
      if (behind && event.data.idle) {
        self.postMessage({ id, ok: true, answer: null });
        return;
      }
      // Only its code, for another engine from the beginning.
      if (event.data.code) {
        self.postMessage({ id, ok: true, answer: { module: compiled } });
        return;
      }
      // A copy is a copy of all of it.
      if (behind) {
        hurried(true);
        await (ready = behind.rest.catch(() => {}).then(() => engine));
      }
      if (behind) throw new Error("the rest of the engine could not be loaded");
      const answer = leave();
      self.postMessage({ id, ok: true, answer }, [answer.memory]);
      return;
    }
    if (fork === "keep") {
      // Copied before anything is awaited: the next request changes it.
      const memory = new Response(engine.memory.buffer.slice(0));
      await (await caches.open(event.data.cache)).put(event.data.as, memory);
      self.postMessage({ id, ok: true, answer: null });
      return;
    }
    let answer = await answered([method, path, body, seed]);
    if (String(path).split("?")[0] === "/machine-metrics") answer = metered(answer);
    // What this engine holds and has spent rides on every answer, so a page
    // with many engines can read them all without asking one that is busy
    // (`shim.js`, "a world's own engine").
    const meter = { bytes: engine.memory.buffer.byteLength, busy: Math.round(busyMs) };
    self.postMessage({ id, ok: true, answer, meter }, [answer.buffer]);
  } catch (error) {
    const reported = String((error && error.message) || error);
    const panic = engine ? lastPanic() : null;
    self.postMessage({
      id,
      ok: false,
      error: panic ? `${panic} (${reported})` : reported + stoppedAt(error),
      stopped,
    });
  }
};
