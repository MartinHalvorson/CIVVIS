#!/usr/bin/env node
// The first world a visit draws, made ahead of time.
//
// On a first visit the engine is ~3.2 MB of the ~4 MB the browser fetches,
// and nothing could be drawn until it had arrived, compiled and answered:
// the page sat on its loading card for the length of the download. Yet the
// answers the page needs for its first frame are fixed by the build and the
// world's seed — the engine imports nothing and is deterministic per seed —
// so this script asks the lane's own `civvis.wasm` for them now, for a small
// bank of seeds, exactly as the page would. `shim.js` picks one of these
// seeds for a first visit, draws its world from the baked answers while the
// engine downloads, and hands over to the engine, which has been asked the
// very same requests in the very same order, the moment it is ready.
//
// What is baked, per seed, is one gzip file of two answers:
//   state  GET /state?painted=&viewer=…&think=0&planet=1 (the opening read;
//          the viewer id does not change the answer)
//   rules  GET /rules (the Future Era tree and the seat strategy vary by world)
// The state's globe is written shorter than the engine says it, and the shim
// makes the engine's words of it again (`withSeams`). The page asks for the
// gene program as well, which its first frame does without; that was 21 KB of
// the file until 2026-12-25 and comes from the engine now. A lane pinned to a
// shim from before then draws nothing from a file without it, so its files
// hold it still: a file holds what its own lane's shim reads (`answersRead`).
// The two are asked after the requests the page makes before them (`/runtime`, the shim's
// opening `/pace`, `/machine-metrics`), so the engine is in the state it will
// be in for the visitor. The only settings the opening `/pace` carries are
// the pace and the finale hold; the answer is baked at the published site's
// defaults, and the shim uses the bank only when the visit would send those.
//
// That is all that is baked: where a world starts. None of its play is. From
// 2026-12-06 to 2026-12-09 this script also recorded each world's first
// thirty-two turns, and `shim.js` handed them to the page in the engine's
// place while the engine came down; the operator had it out (2026-12-09:
// "we don't want a recording. we want the simulation to start immediately
// and be blazingly fast, but nothing from a precomputed recording"). Every
// turn a page shows is one its own engine played. A lane's shim from those
// days, which would still read a recording, is given none.
//
// And one world for each of the simulator's other pages (the AI Debugger,
// Doctor Strange, Edge of Tomorrow and the rest), which open on worlds of
// their own by posting one `/new` request before anything else. That
// request is read out of the lane's own `shim.js` (`modeWorld`, run from its
// source, for every page in its `SIMULATOR_PAGES`), the engine is asked it
// and then the same opening reads, and a second engine asked them in the
// order a page that does not wait asks them has to give the same bytes.
// Pages that post the same request share a file. The watched one, CIVVIS:
// Three Fronts, shows its world as its first civilization sees it
// (`modeEyes` in `shim.js`), and until 2026-12-06 asked the engine for that
// view once its first frame was in: its world was drawn seen from above
// until the engine arrived. Its world is baked as that civilization sees
// it, the engines here being told whose eyes straight after the request
// that makes the world, which is where `shim.js` tells the visitor's.
//
// usage: node bake_openings.mjs <lane dir> <salt> [count]
//
// The lane is changed in place: `assets/openings/<seed>.json.gz` and
// `<request>-<seed>.json.gz` are written, and the `OPENING_BANK = null`
// placeholder in `shim.js` becomes the bank (seeds, and the content hash
// each file is asked for by). A lane whose shim has no placeholder — a
// pinned revision from before this — is left alone, and one whose shim says
// nothing of its pages' worlds is given none of those.
// Gzip rather than brotli because the file is decoded by the page itself
// (`DecompressionStream`, which reads no brotli: Chrome 157, 2026-12-06), so
// it reads the same from any static host: Cloudflare, the desktop app's local
// server, the publish check's.
//
// And beside each file its text again in brotli (`<name>.json.br` beside
// `<name>.json.gz`), which is what the site sends a browser that asks for
// the gzip file and reads brotli (`beta/_worker.js`): the browser decodes it
// on the way in and the shim, which has always read such a file as gzip or as
// its text, is handed the text. Gzip sees 32 KB back and a world's file is
// megabytes of text: in brotli a world is 140 KB where it is 190 KB in gzip
// (2026-12-06, four civilizations on a Tiny globe; six on a Small one,
// 2026-12-09, 160 KB). Those are the bytes a first visit's world waits for.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import zlib from "node:zlib";

// ------------------------------------------------------- the other pages

// The `/new` request each simulator page of this shim posts when its link
// names nothing of its own, as the text it posts: `{<mode>: <request>}`.
// Empty for a shim that does not say (`// <mode-worlds>`), and a mode that
// asks for nothing but the stock world is left out.
export function modeRequests(shim) {
  const worlds = /\/\/ <mode-worlds>\n([\s\S]*?)\/\/ <\/mode-worlds>/.exec(shim);
  const pages = /^  const SIMULATOR_PAGES = (\{.*\});$/m.exec(shim);
  if (!worlds || !pages) return {};
  const modeWorld = new Function(`${worlds[1]}\nreturn modeWorld;`)();
  const requests = {};
  for (const mode of new Set(Object.values(new Function(`return ${pages[1]};`)()))) {
    const world = modeWorld(mode);
    // As `OPENING_PRESET` in shim.js ends it.
    if (Object.keys(world).length) requests[mode] = JSON.stringify({ ...world, force: true });
  }
  return requests;
}

// The simulator pages of this shim that watch their world as its first
// civilization sees it (`modeEyes`, beside `modeWorld`). None for a shim
// that does not say: its pages ask for the view themselves.
export function modesWithEyes(shim) {
  const worlds = /\/\/ <mode-worlds>\n([\s\S]*?)\/\/ <\/mode-worlds>/.exec(shim);
  const pages = /^  const SIMULATOR_PAGES = (\{.*\});$/m.exec(shim);
  if (!worlds || !pages) return [];
  const eyes = new Function(`${worlds[1]}\nreturn typeof modeEyes === "function" ? modeEyes : null;`)();
  if (!eyes) return [];
  return [...new Set(Object.values(new Function(`return ${pages[1]};`)()))].filter((mode) => eyes(mode) === true);
}

// Which of the engine's answers a shim reads from a file of its bank, by the
// list it keeps of those it has not handed over yet. The two lanes run shims
// of different ages and this one script bakes for both, so what goes in a
// file is the shim's to say: on 2026-12-26 the gene program was left out of
// every file, the stable lane's shim took none without it, and no publish
// could pass. All three for a shim that has no such list. A shim that asks how
// long the state was (`opening.state_bytes`) is told that as well.
export function answersRead(shim) {
  const found = /\bleft: new Set\((\[[^\]]*\])\)/.exec(shim);
  const names = found ? JSON.parse(found[1]) : ["state", "rules", "gene_program"];
  const unknown = names.filter((name) => !["state", "rules", "gene_program"].includes(name));
  if (unknown.length) throw new Error(`the shim reads ${unknown.join(" and ")} from a world's file, which nothing here bakes`);
  return /\bopening\.state_bytes\b/.test(shim) ? [...names, "state_bytes"] : names;
}

// The opening answers of the world one such request makes, as the engine's
// own bytes: `{state, rules, gene_program}`. `ask` and `again` are two
// engines that have been asked nothing. The first is asked as a page that
// waits for its world asks; the second as one drawing from the bank does,
// which waits for nothing and so has its other reads in between.
//
// `eyes` is a page that watches as its first civilization sees: both
// engines are told whose eyes straight after the world is asked for, the
// answers are the world seen so, and `view` in what is returned is that
// civilization's id. It is the first major civilization of the world, which
// is the one the page picks (`frontsRead` in web/assets/app_debugger.js).
export function modeOpening(ask, again, seed, request, settings, eyes = false) {
  const made = JSON.parse(ask("POST", "/new", request, seed).toString("utf8"));
  if (!made || typeof made !== "object" || made.error) {
    throw new Error(`the engine did not make the world ${request} asks for (${made && made.error})`);
  }
  let view = null;
  if (eyes) {
    const first = (Array.isArray(made.players) ? made.players : [])
      .find((player) => !player.is_minor && !player.is_barbarian && !player.is_free_city);
    if (!first || !Number.isSafeInteger(first.id)) {
      throw new Error(`the world ${request} asks for has no civilization to watch through`);
    }
    view = first.id;
    const seen = JSON.parse(ask("POST", "/view", JSON.stringify({ player: view }), seed).toString("utf8"));
    if (!seen || typeof seen !== "object" || seen.error) {
      throw new Error(`the engine did not show the world ${request} asks for through a civilization's eyes (${seen && seen.error})`);
    }
  }
  ask("GET", "/runtime", "", seed);
  ask("POST", "/pace", JSON.stringify(settings), seed);
  ask("GET", "/machine-metrics", "", seed);
  const opening = {
    gene_program: ask("GET", "/gene-program", "", seed),
    state: ask("GET", "/state?painted=&viewer=baked&think=0&planet=1", "", seed),
    rules: ask("GET", "/rules", "", seed),
  };
  again("POST", "/new", request, seed);
  if (eyes) again("POST", "/view", JSON.stringify({ player: view }), seed);
  again("POST", "/pace", JSON.stringify(settings), seed);
  again("GET", "/machine-metrics", "", seed);
  const second = {
    gene_program: again("GET", "/gene-program", "", seed),
    state: again("GET", "/state?painted=&viewer=again&think=0&planet=1", "", seed),
    rules: again("GET", "/rules", "", seed),
  };
  for (const name of Object.keys(opening)) {
    const parsed = JSON.parse(opening[name].toString("utf8"));
    if (!parsed || typeof parsed !== "object" || parsed.error) {
      throw new Error(`the engine's ${name} answer for ${request} is not a world`);
    }
    if (!opening[name].equals(second[name])) {
      throw new Error(`the engine did not open the world ${request} asks for the same way twice (${name})`);
    }
  }
  const world = JSON.parse(opening.state.toString("utf8"));
  if (world.seed !== seed) {
    throw new Error(`the world ${request} asks for is not the seed's`);
  }
  if (!eyes) return opening;
  if (world.view_player !== view) {
    throw new Error(`the world ${request} asks for is not seen through its first civilization's eyes`);
  }
  return { ...opening, view };
}

// The shim's own maker of a globe's grid (`globeGrid`), run from its source,
// or `null` for a shim from before it.
export function globeGridOf(shim) {
  const found = /\/\/ <globe-grid>\n([\s\S]*?)\/\/ <\/globe-grid>/.exec(shim);
  return found ? new Function(`${found[1]}\nreturn globeGrid;`)() : null;
}

// Which corners the cells of a grid share, as `globeGrid` reads it: a list a
// cell, and a number a corner, 0 for one no cell before had, else how many
// places back it was last named, at six places a cell.
export function gridSeams(cells) {
  const last = new Map();
  return cells.map((cell, at) => cell.slice(2).map((corner, side) => {
    const place = at * 6 + side, was = last.get(corner);
    last.set(corner, place);
    return was === undefined ? 0 : place - was;
  }));
}

// A state with its globe's grid written as its seams: 3.5 KB of brotli for
// 55 (a globe of 3,242 cells, 2026-12-25). `grid` is what the shim will make
// of them, and a grid it does not make again number for number is left as the
// engine wrote it. So is a solid with flat faces, which has more to it. The
// rest of the answer is the engine's own bytes.
export function withSeams(state, grid) {
  const text = state.toString("utf8"), planet = JSON.parse(text).map?.planet;
  if (!grid || !planet?.cells || planet.solid) return state;
  const whole = JSON.stringify(planet);
  try {
    const said = { frequency: planet.frequency, scale: planet.scale, seams: gridSeams(planet.cells) };
    if (JSON.stringify(grid(said)) !== whole) throw new Error("the shim makes another");
    // Nothing in a grid is text but its keys, so it ends at the brace that
    // closes its first.
    const from = text.indexOf('"planet":{') + '"planet":'.length;
    let to = from, open = 0;
    do {
      if (text[to] === "{") open++;
      else if (text[to] === "}") open--;
      to++;
    } while (open > 0 && to < text.length);
    if (JSON.stringify(JSON.parse(text.slice(from, to))) !== whole) throw new Error("it is not where it was looked for");
    return Buffer.from(text.slice(0, from) + JSON.stringify(said) + text.slice(to));
  } catch (error) {
    console.log(`::warning::the grid of a globe divided ${planet.frequency} times is baked whole (${error.message})`);
    return state;
  }
}

// Raw uncompressed JSON of a world's opening answers, as `shim.js` reads it:
// those of `names` (`answersRead`), and no others.
export function rawOpening(opening, grid, names) {
  return Buffer.concat([
    ...["state", "rules", "gene_program", "state_bytes"].filter((name) => names.includes(name)).flatMap((name, at) => [
      Buffer.from(`${at ? "," : "{"}"${name}":`),
      name === "state" ? withSeams(opening.state, grid)
        // How long the engine's own state is, before its grid is folded: the
        // page counts the frame it drew as that many bytes.
        : name === "state_bytes" ? Buffer.from(String(opening.state.length)) : opening[name]]),
    Buffer.from("}"),
  ]);
}

// ------------------------------------------------------- the brotli copies

const brotli = promisify(zlib.brotliCompress);

async function brotliFromRaw(said) {
  const copy = await brotli(said, { params: {
    [zlib.constants.BROTLI_PARAM_QUALITY]: zlib.constants.BROTLI_MAX_QUALITY,
    [zlib.constants.BROTLI_PARAM_LGWIN]: 24,
    [zlib.constants.BROTLI_PARAM_SIZE_HINT]: said.length,
  } });
  if (!zlib.brotliDecompressSync(copy).equals(said)) throw new Error("a brotli copy does not read back as its file");
  return copy;
}

// The text of one of the bank's gzip files, in brotli at its slowest setting
// and widest window, as publish.sh writes the engine's and the scripts'
// copies. It is read back here: what the site sends in a file's place has to
// be that file's text, byte for byte.
export async function brotliCopy(gzipped) {
  return brotliFromRaw(zlib.gunzipSync(gzipped));
}

// The name of a bank file's brotli copy, or `null` for a file that has none.
export function brotliName(name) {
  return name.endsWith(".json.gz") ? `${name.slice(0, -".gz".length)}.br` : null;
}

// A brotli copy beside every file of the bank in `folder`: how many, and
// their bytes. A folder that cannot have them all is left with none. The
// compressing runs off this thread, every file at once.
export async function writeBrotliCopies(folder) {
  const names = fs.readdirSync(folder).filter((name) => brotliName(name) !== null).sort();
  try {
    const copies = await Promise.all(names.map((name) => brotliCopy(fs.readFileSync(path.join(folder, name)))));
    names.forEach((name, at) => fs.writeFileSync(path.join(folder, brotliName(name)), copies[at]));
    return { files: names.length, bytes: copies.reduce((sum, copy) => sum + copy.length, 0) };
  } catch (error) {
    for (const name of names) fs.rmSync(path.join(folder, brotliName(name)), { force: true });
    throw error;
  }
}

// ------------------------------------------------------- the command line

async function main() {
  const [lane, salt, countArg] = process.argv.slice(2);
  if (!lane || !salt) {
    console.error("usage: node bake_openings.mjs <lane dir> <salt> [count]");
    process.exit(2);
  }
  const count = Math.max(1, Math.min(32, Number(countArg || 8) || 8));
  const shimPath = path.join(lane, "shim.js");
  const wasmPath = path.join(lane, "civvis.wasm");
  const PLACEHOLDER = "const OPENING_BANK = null;";

  const shim = fs.readFileSync(shimPath, "utf8");
  if (!shim.includes(PLACEHOLDER)) {
    console.log("   this revision's shim takes no baked openings; none written");
    return;
  }
  // The opening settings the published site sends when the visitor has chosen
  // none. Read from the shim itself so the two cannot drift apart.
  const constant = (name) => {
    const found = new RegExp(`const ${name} = (\\d+);`).exec(shim);
    if (!found) throw new Error(`shim.js no longer defines ${name}`);
    return Number(found[1]);
  };
  const settings = {
    ms: constant("PUBLISHED_SITE_PACE_MS"),
    between_game_countdown_ms: constant("DEFAULT_FINALE_MS"),
  };

  const grid = globeGridOf(shim);
  const names = answersRead(shim);
  const module = await WebAssembly.compile(fs.readFileSync(wasmPath));

  async function engine() {
    const exports = (await WebAssembly.instantiate(module, {})).exports;
    return (method, target, body, seed) => {
      const asked = new TextEncoder().encode(JSON.stringify({ method, path: target, body: body || "", seed }));
      const at = exports.civvis_alloc(asked.length);
      new Uint8Array(exports.memory.buffer, at, asked.length).set(asked);
      const answer = exports.civvis_request(at, asked.length);
      const length = new DataView(exports.memory.buffer).getUint32(answer, true);
      const bytes = Buffer.from(exports.memory.buffer.slice(answer + 4, answer + 4 + length));
      exports.civvis_free(answer, 4 + length);
      return bytes;
    };
  }

  // The bank's seeds come from the build, so every build shows new worlds and
  // rebuilding one revision bakes the same ones.
  function seedFor(index) {
    const digest = crypto.createHash("sha256").update(`${salt}:opening:${index}`).digest();
    return (digest.readUInt32LE(0) % 0xffffffff) + 1;
  }

  const folder = path.join(lane, "assets", "openings");
  fs.rmSync(folder, { recursive: true, force: true });
  fs.mkdirSync(folder, { recursive: true });
  const seeds = {};
  let largest = 0;
  let sharedRules = null;
  let sharedGeneProgram = null;
  const gzipAsync = promisify(zlib.gzip);
  const gzipJobs = [];
  const brotliJobs = [];
  const began = Date.now();
  for (let index = 0; index < count; index++) {
    const seed = seedFor(index);
    if (Object.hasOwn(seeds, seed)) continue;
    seeds[seed] = null;
    const ask = await engine();
    ask("GET", "/runtime", "", seed);
    ask("POST", "/pace", JSON.stringify(settings), seed);
    ask("GET", "/machine-metrics", "", seed);
    if (!sharedGeneProgram) sharedGeneProgram = ask("GET", "/gene-program", "", seed);
    const state = ask("GET", "/state?painted=&viewer=baked&think=0&planet=1", "", seed);
    if (!sharedRules) sharedRules = ask("GET", "/rules", "", seed);
    const checkList = index === 0
      ? [["state", state], ["rules", sharedRules], ["gene_program", sharedGeneProgram]]
      : [["state", state]];
    for (const [name, bytes] of checkList) {
      const parsed = JSON.parse(bytes.toString("utf8"));
      if (!parsed || typeof parsed !== "object" || parsed.error) {
        throw new Error(`seed ${seed}: the engine's ${name} answer is not a world (${bytes.toString("utf8").slice(0, 120)})`);
      }
    }
    const raw = rawOpening({ state, rules: sharedRules, gene_program: sharedGeneProgram }, grid, names);
    gzipJobs.push(gzipAsync(raw, { level: 9 }).then((packed) => {
      fs.writeFileSync(path.join(folder, `${seed}.json.gz`), packed);
      seeds[seed] = crypto.createHash("sha256").update(packed).digest("hex").slice(0, 16);
      largest = Math.max(largest, packed.length);
    }));
    brotliJobs.push({ name: `${seed}.json.br`, promise: brotliFromRaw(raw) });
  }
  await Promise.all(gzipJobs);

  // The pace the engine keeps when the shim names none — what a visit off the
  // published site, which sends only the finale hold, opens at.
  const fresh = await engine();
  const firstSeed = Number(Object.keys(seeds)[0]);
  fresh("GET", "/runtime", "", firstSeed);
  const enginePace = JSON.parse(fresh("GET", "/state?painted=&viewer=baked&think=0&planet=1", "", firstSeed).toString("utf8")).pace;
  if (typeof enginePace !== "number") throw new Error("the engine's state no longer says its pace");

  // The other pages' worlds: one seed a request, drawn from the build as the
  // bank's are. They cost only a head start too, so a request the engine
  // will not make the same way twice leaves the build without them, said
  // aloud, and not without its openings.
  //
  // A world seen through a civilization's eyes is another file than the
  // same request's seen from above.
  let modes = {};
  let modeBytes = 0;
  const written = {};
  const modeGzipJobs = [];
  const modeBrotliJobs = [];
  try {
    const watching = modesWithEyes(shim);
    for (const [mode, request] of Object.entries(modeRequests(shim))) {
      const eyes = watching.includes(mode);
      const world = eyes ? `${request} through its first civilization's eyes` : request;
      if (!Object.hasOwn(written, world)) {
        const named = crypto.createHash("sha256").update(world).digest("hex").slice(0, 12);
        const digest = crypto.createHash("sha256").update(`${salt}:page:${world}`).digest();
        const seed = (digest.readUInt32LE(0) % 0xffffffff) + 1;
        const ask = await engine();
        const again = await engine();
        const opening = modeOpening(
          ask, again, seed, request, { between_game_countdown_ms: settings.between_game_countdown_ms }, eyes);
        const raw = rawOpening(opening, grid, names);
        const entry = { preset: request, at: `${named}-`, seeds: {} };
        if (eyes) entry.view = opening.view;
        written[world] = entry;
        modeGzipJobs.push(gzipAsync(raw, { level: 9 }).then((packed) => {
          fs.writeFileSync(path.join(folder, `${named}-${seed}.json.gz`), packed);
          modeBytes += packed.length;
          entry.seeds[seed] = crypto.createHash("sha256").update(packed).digest("hex").slice(0, 16);
        }));
        modeBrotliJobs.push({ name: `${named}-${seed}.json.br`, promise: brotliFromRaw(raw) });
      }
      modes[mode] = written[world];
    }
    await Promise.all(modeGzipJobs);
  } catch (error) {
    console.log(`::warning::the simulator pages' own worlds could not be baked (${error.message}); they wait for the engine`);
    for (const job of modeGzipJobs) job.catch(() => {});
    for (const job of modeBrotliJobs) job.promise.catch(() => {});
    modeBrotliJobs.length = 0;
    for (const world of Object.values(written)) {
      for (const seed of Object.keys(world.seeds)) {
        fs.rmSync(path.join(folder, `${world.at}${seed}.json.gz`), { force: true });
      }
    }
    modes = {};
    modeBytes = 0;
  }

  // What the site sends in each file's place to a browser that reads brotli.
  // Each copy started compressing from its in-memory JSON as soon as its seed
  // finished baking, overlapping with the remaining seeds and skipping disk
  // read + gunzip. All-or-none: any failure removes every `.br` copy.
  let copies = null;
  const copying = Date.now();
  const allBrotli = [...brotliJobs, ...modeBrotliJobs];
  try {
    const built = await Promise.all(allBrotli.map((job) => job.promise));
    allBrotli.forEach((job, at) => fs.writeFileSync(path.join(folder, job.name), built[at]));
    copies = { files: allBrotli.length, bytes: built.reduce((sum, copy) => sum + copy.length, 0) };
  } catch (error) {
    for (const job of allBrotli) fs.rmSync(path.join(folder, job.name), { force: true });
    console.log(`::warning::the bank has no brotli copies (${error.message}); its files go out in gzip`);
  }

  const bank = { settings, engine_pace: enginePace, seeds };
  if (Object.keys(modes).length) bank.modes = modes;
  fs.writeFileSync(shimPath, shim.replace(PLACEHOLDER, `const OPENING_BANK = ${JSON.stringify(bank)};`));
  console.log(`   ${Object.keys(seeds).length} openings baked in ${((Date.now() - began) / 1000).toFixed(1)} s, ` +
    `largest ${largest.toLocaleString("en-US")} bytes` +
    (Object.keys(modes).length
      ? `; the worlds of ${Object.keys(modes).length} other pages, ${modeBytes.toLocaleString("en-US")} bytes in all`
      : "") +
    (copies
      ? `; ${copies.files} brotli copies in ${((Date.now() - copying) / 1000).toFixed(1)} s, ${copies.bytes.toLocaleString("en-US")} bytes in all`
      : ""));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main();
