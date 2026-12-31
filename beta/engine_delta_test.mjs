// The engine's differences, made and read back (run by engine_delta_test.py).
//
// Two halves. The format: for files that differ in each of the ways two
// builds of the engine do, the difference turns the old into the new in the
// lane's own `worker.js` (`applyEngineDelta`, the code a browser runs) and
// the new back into the old (`invert`, which is how the next build learned
// the old engines until 2026-12-31). And publishing: against a site served
// from a folder here, a lane is given the differences from the engines of
// both lanes, then becomes a lane of that site itself, and the build after it
// finds the engines of the builds before from nothing but what the site serves.

import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import { FOLDER, PLACEHOLDER, invert, make, publish, split, workersApply } from "./engine_delta.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const workerSource = fs.readFileSync(path.join(here, "worker.js"), "utf8");
const apply = workersApply(workerSource);
assert.equal(typeof apply, "function", "worker.js no longer has applyEngineDelta where engine_delta.mjs reads it");
assert.ok(fs.readFileSync(path.join(here, "shim.js"), "utf8").includes(PLACEHOLDER),
  "shim.js lost the placeholder engine_delta.mjs fills");

const sha = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");
const same = (a, b) => a.length === b.length && Buffer.compare(Buffer.from(a), Buffer.from(b)) === 0;

// Bytes that look like nothing in particular, the same every run.
function noise(seed, length) {
  const out = new Uint8Array(length);
  let state = seed >>> 0 || 1;
  for (let at = 0; at < length; at++) {
    state ^= state << 13; state >>>= 0; state ^= state >>> 17; state ^= state << 5; state >>>= 0;
    out[at] = state & 255;
  }
  return out;
}
const join = (...parts) => {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of parts) { out.set(part, at); at += part.length; }
  return out;
};
// An engine: the module's first bytes, then a body.
const engine = (body) => join(Uint8Array.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]), body);

const base = noise(7, 300000);
// A build apart: a function put in, one taken out, and the numbers after
// them moved along (a byte here and there, one more or one less).
function nextBuild(body, seed) {
  const moved = body.slice();
  const dice = noise(seed, moved.length);
  for (let at = 0; at < moved.length; at++) if (dice[at] < 5) moved[at] = (moved[at] + 1 + (dice[at] & 1) * 254) & 255;
  const cut = 40000 + (seed * 977) % 100000;
  return join(moved.subarray(0, cut), noise(seed + 100, 900), moved.subarray(cut, cut + 60000),
    moved.subarray(cut + 61500));
}

// ------------------------------------------------------------------- format

const pairs = {
  "a build apart": [engine(base), engine(nextBuild(base, 11))],
  "two builds apart": [engine(base), engine(nextBuild(nextBuild(base, 11), 12))],
  "the same engine": [engine(base), engine(base)],
  "a stretch moved to the front": [engine(base), engine(join(base.subarray(200000, 250000), base.subarray(0, 200000), base.subarray(250000)))],
  "a stretch used twice": [engine(base.subarray(0, 50000)), engine(join(base.subarray(0, 50000), base.subarray(10000, 30000)))],
  "nothing in common": [engine(noise(1, 20000)), engine(noise(2, 30000))],
  "from an empty file": [new Uint8Array(0), engine(noise(3, 5000))],
  "to an empty file": [engine(noise(3, 5000)), new Uint8Array(0)],
  "shorter than a match is found by": [Uint8Array.from([1, 2, 3]), Uint8Array.from([1, 2, 4, 5])],
};
for (const [name, [old, neu]] of Object.entries(pairs)) {
  const delta = make(old, neu);
  assert.ok(same(apply(old, delta), neu), `${name}: worker.js did not make the new engine`);
  assert.ok(same(invert(neu, delta), old), `${name}: the old engine did not come back`);
  assert.ok(same(make(old, neu), delta), `${name}: the same two files gave two differences`);
  // Without the bytes only the way back needs: no larger, and the same new
  // engine from the same `worker.js`; with them given apart, the old one.
  const { forward, gaps } = split(delta);
  assert.ok(forward.length <= delta.length - gaps.length, `${name}: the browser's file still has the gaps`);
  assert.ok(same(apply(old, forward), neu), `${name}: worker.js did not make the new engine without the gaps`);
  assert.ok(same(invert(neu, forward, gaps), old), `${name}: the old engine did not come back from the two files`);
  if (gaps.length) assert.throws(() => invert(neu, forward), /does not fill its engine/);
}
// Three copies of the same instructions start three different stretches.
// Inserting a few bytes just before the middle one should keep using that
// copy. Jumping to the first or last leaves a hole in the reverse patch.
{
  const common = noise(251, 48);
  const left = join(common, noise(252, 125));
  const right = join(common, noise(253, 110), common, noise(254, 70));
  const whole = join(left, right);
  for (let n = 1; n <= 8; n++) {
    const longer = join(left, noise(255, n), right);
    for (const [old, neu, missing] of [[whole, longer, 0], [longer, whole, n]]) {
      const { forward, gaps } = split(make(old, neu));
      assert.ok(same(apply(old, forward), neu));
      assert.ok(same(invert(neu, forward, gaps), old));
      assert.equal(gaps.length, missing, "a shifted copy left a hole of " + gaps.length + " bytes");
    }
  }
}
// The point of it: a build apart is a small file.
{
  const [old, neu] = pairs["a build apart"];
  const packed = zlib.gzipSync(make(old, neu), { level: 9 });
  assert.ok(packed.length < neu.length / 8, `a build apart took ${packed.length} of ${neu.length} bytes`);
  const [, far] = pairs["two builds apart"];
  const direct = zlib.gzipSync(make(old, far), { level: 9 }).length;
  const chained = packed.length + zlib.gzipSync(make(neu, far), { level: 9 }).length;
  assert.ok(direct < chained, `two builds in one difference (${direct}) should be less than in two (${chained})`);
}
// Read by the wrong engine, or cut short, it is refused and never half applied.
{
  const [old, neu] = pairs["a build apart"];
  const delta = make(old, neu);
  assert.throws(() => apply(old.subarray(1), delta), /another engine/);
  assert.throws(() => apply(old, delta.subarray(0, delta.length - 1)), /another engine/);
  assert.throws(() => apply(old, Uint8Array.from([1, 2, 3, 4, 5])), /not an engine difference/);
  assert.throws(() => invert(neu.subarray(1), delta), /does not end at this engine/);
}

// ------------------------------------------------------------------ publish

const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "civvis-engine-delta-test-"));
const siteRoot = path.join(scratch, "site");
fs.mkdirSync(path.join(siteRoot, "test"), { recursive: true });
// As the site answers: a file if there is one, and its front page, with a
// 200, for any address there is nothing at. A difference with a brotli copy
// is sent as that copy to what reads brotli (`DELTA` in `_worker.js`). Node's
// `fetch` reads it from anywhere and says so only over https, so it is sent
// here whatever the request says: what a build gets from the site.
let brotliSent = 0;
const server = http.createServer((request, response) => {
  const file = path.join(siteRoot, decodeURIComponent(new URL(request.url, "http://x").pathname));
  const copy = file.replace(/\.bin\.gz$/, ".bin.br");
  if (copy !== file && file.startsWith(siteRoot) && fs.existsSync(copy)) {
    brotliSent++;
    response.writeHead(200, { "Content-Type": "application/octet-stream", "Content-Encoding": "br" });
    response.end(fs.readFileSync(copy));
  } else if (file.startsWith(siteRoot) && fs.existsSync(file) && fs.statSync(file).isFile()) {
    response.writeHead(200, { "Content-Type": "application/octet-stream" });
    response.end(fs.readFileSync(file));
  } else {
    response.writeHead(200, { "Content-Type": "text/html" });
    response.end("<!doctype html><title>CIVVIS</title>");
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const site = new URL(`http://127.0.0.1:${server.address().port}/`);

const laneOf = (name, bytes, shim = `  ${PLACEHOLDER}\n`) => {
  const lane = path.join(scratch, name);
  fs.mkdirSync(lane, { recursive: true });
  fs.writeFileSync(path.join(lane, "civvis.wasm"), bytes);
  fs.writeFileSync(path.join(lane, "shim.js"), shim);
  fs.writeFileSync(path.join(lane, "worker.js"), workerSource);
  return lane;
};
// A lane goes live: the site serves it at that lane's address.
const deploy = (lane, at) => fs.cpSync(lane, path.join(siteRoot, at), { recursive: true });
const tableOf = (lane) => JSON.parse(/const ENGINE_DELTAS = (.*);/.exec(fs.readFileSync(path.join(lane, "shim.js"), "utf8"))[1]);
// Every difference a lane carries makes the lane's engine from the engine it names.
const checkLane = (lane, engines) => {
  const neu = new Uint8Array(fs.readFileSync(path.join(lane, "civvis.wasm")));
  const table = tableOf(lane);
  for (const [from, address] of Object.entries(table)) {
    const found = /^assets\/engine-deltas\/([0-9a-f]{16})\.bin\.gz\?v=([0-9a-f]{16})$/.exec(address);
    assert.ok(found && found[1] === from.slice(0, 16), address);
    const packed = fs.readFileSync(path.join(lane, FOLDER, `${found[1]}.bin.gz`));
    assert.equal(sha(packed).slice(0, 16), found[2]);
    const old = engines.find((bytes) => sha(bytes) === from);
    assert.ok(old, `a difference from an engine nobody served: ${from}`);
    const rawDelta = new Uint8Array(zlib.gunzipSync(packed));
    assert.ok(same(apply(old, rawDelta), neu));
    // Nothing in it that a browser has no use for.
    assert.equal(split(rawDelta).gaps.length, 0, `${found[1]}: a visit would download what only the next build needs`);
    // When the brotli sidecar is written (smaller than .bin.gz), it must
    // decompress byte-for-byte to the same raw delta payload.
    const brPath = path.join(lane, FOLDER, `${found[1]}.bin.br`);
    if (fs.existsSync(brPath)) {
      const brPacked = fs.readFileSync(brPath);
      assert.ok(brPacked.length < packed.length, `${brPath} should only be written when smaller than .bin.gz`);
      assert.ok(same(new Uint8Array(zlib.brotliDecompressSync(brPacked)), rawDelta));
    }
  }
  return Object.keys(table);
};

const [e1, e2, e3, e4, e5] = [1, 2, 3, 4, 5].reduce((made, seed) =>
  [...made, engine(nextBuild(made.length ? made[made.length - 1].subarray(8) : base, 20 + seed))], []);
const v = (bytes) => sha(bytes);
// These engines differ far more for their size than two builds of the real
// one do, so the rule that leaves out a difference too large to be worth a
// file is lifted except where it is the thing tried.
const roomy = { ceiling: Infinity };
try {
  // A site from before any of this: an engine a lane and nothing else.
  fs.writeFileSync(path.join(siteRoot, "civvis.wasm"), e1);
  fs.writeFileSync(path.join(siteRoot, "test", "civvis.wasm"), e2);

  // The first build after: a difference from each lane's engine.
  const third = laneOf("third", e3);
  const first = await publish(third, site, roomy);
  assert.deepEqual(checkLane(third, [e1, e2]).sort(), [v(e1), v(e2)].sort());
  assert.deepEqual(first.history, { "": [v(e1)], "test/": [v(e2)] });

  // It goes live as the test lane. The build after it has the test lane's
  // engine before that one only as a difference, and rebuilds it.
  deploy(third, "test");
  const fourth = laneOf("fourth", e4);
  const second = await publish(fourth, site, roomy);
  assert.deepEqual(checkLane(fourth, [e1, e2, e3]).sort(), [v(e1), v(e2), v(e3)].sort());
  assert.deepEqual(second.history, { "": [v(e1)], "test/": [v(e3), v(e2)] });
  // The older engines lie beside the differences, each as it is, and the site
  // sends nothing else to have them.
  assert.equal(brotliSent, 0);
  for (const old of [e1, e2, e3]) {
    const { file, v: version } = second.engines[v(old)], packed = fs.readFileSync(path.join(fourth, FOLDER, file));
    assert.deepEqual([file, version], [`${v(old).slice(0, 16)}.engine.gz`, sha(packed).slice(0, 16)]);
    assert.ok(same(zlib.gunzipSync(packed), old));
  }
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(fourth, FOLDER, "index.json"), "utf8")).engines, second.engines);
  // From a site published before that, which had the gaps of each difference in
  // a file of their own, or, before 2026-12-24, within it. A difference is read
  // from its brotli copy, or from the gzip file of a site that has none.
  for (const [gaps, copies] of [["apart", true], ["apart", false], ["within", false]]) {
    const folder = path.join(siteRoot, "test", FOLDER);
    const kept = fs.mkdtempSync(path.join(scratch, "kept-"));
    fs.cpSync(folder, kept, { recursive: true });
    const { engines: _, ...index } = JSON.parse(fs.readFileSync(path.join(folder, "index.json"), "utf8"));
    fs.rmSync(folder, { recursive: true });
    fs.mkdirSync(folder);
    const written = (name, bytes) => {
      const packed = zlib.gzipSync(bytes, { level: 9 });
      fs.writeFileSync(path.join(folder, name), packed);
      return { file: name, v: sha(packed).slice(0, 16) };
    };
    for (const from of Object.keys(index.deltas)) {
      const id = from.slice(0, 16), whole = make([e1, e2].find((bytes) => v(bytes) === from), e3), two = split(whole);
      index.deltas[from] = gaps === "within" ? written(`${id}.bin.gz`, whole)
        : { ...written(`${id}.bin.gz`, two.forward), gaps: written(`${id}.gaps.gz`, two.gaps) };
      if (copies) fs.writeFileSync(path.join(folder, `${id}.bin.br`), zlib.brotliCompressSync(two.forward));
    }
    fs.writeFileSync(path.join(folder, "index.json"), JSON.stringify(index));
    const sent = brotliSent, before = await publish(laneOf(`fourth-${gaps}-${copies}`, e4), site, roomy);
    assert.deepEqual([before.history, before.engines], [second.history, second.engines]);
    assert.equal(brotliSent > sent, copies);
    fs.rmSync(folder, { recursive: true });
    fs.cpSync(kept, folder, { recursive: true });
  }
  // One that cannot be read back is said, as a warning on the run.
  {
    const spoilt = path.join(siteRoot, "test", FOLDER, `${v(e2).slice(0, 16)}.engine.gz`), whole = fs.readFileSync(spoilt);
    for (const wrong of ["no engine", zlib.gzipSync(e1)]) {
      fs.writeFileSync(spoilt, wrong);
      const said = [];
      const without = await publish(laneOf("fourth-spoilt", e4), site, { ...roomy, say: (line) => said.push(line) });
      assert.deepEqual(without.history, { "": [v(e1)], "test/": [v(e3)] });
      assert.equal(said.filter((line) => line.startsWith("::warning ") && line.includes(v(e2).slice(0, 16))).length, 1, said.join("\n"));
    }
    fs.writeFileSync(spoilt, whole);
  }

  // Promoted: the same build is the front page's too. Its own engine is
  // part of each lane's past from here, and takes no difference.
  deploy(fourth, "test");
  deploy(fourth, "");
  const again = laneOf("fourth-again", e4);
  const third_ = await publish(again, site, roomy);
  assert.deepEqual(checkLane(again, [e1, e2, e3]).sort(), [v(e1), v(e2), v(e3)].sort());
  assert.deepEqual(third_.history, { "": [v(e4), v(e1)], "test/": [v(e4), v(e3), v(e2)] });
  // The same engines give the same files: a lane rebuilt is the same lane.
  for (const file of fs.readdirSync(path.join(fourth, FOLDER)).filter((name) => name.endsWith(".gz"))) {
    assert.ok(same(fs.readFileSync(path.join(fourth, FOLDER, file)), fs.readFileSync(path.join(again, FOLDER, file))), file);
  }

  // Only so much of the past is kept, the newest of each lane.
  deploy(again, "test");
  deploy(again, "");
  const fifth = laneOf("fifth", e5);
  const kept = await publish(fifth, site, { ...roomy, keep: 2 });
  assert.deepEqual(kept.history, { "": [v(e4), v(e1)], "test/": [v(e4), v(e3)] });
  assert.deepEqual(checkLane(fifth, [e1, e3, e4]).sort(), [v(e1), v(e3), v(e4)].sort());
  assert.deepEqual(Object.keys(kept.engines).sort(), [v(e1), v(e3), v(e4)].sort());
  // And only so many bytes of differences: the newest are the ones that fit.
  // The engines without one are part of the past all the same: a later build
  // may have the difference to its first part from them.
  const tight = laneOf("fifth-tight", e5);
  const near = fs.statSync(path.join(fifth, FOLDER, `${v(e4).slice(0, 16)}.bin.gz`)).size;
  const fitted = await publish(tight, site, { ...roomy, budget: near + 10 });
  assert.deepEqual(checkLane(tight, [e4]), [v(e4)]);
  assert.deepEqual(fitted.history, { "": [v(e4), v(e1)], "test/": [v(e4), v(e3), v(e2)] });
  assert.deepEqual(Object.keys(fitted.engines).sort(), [v(e1), v(e2), v(e3), v(e4)].sort());

  // A difference too large to be worth a file is not one.
  const far = laneOf("fifth-far", e5);
  const worth = await publish(far, site, { ceiling: near });
  assert.deepEqual(checkLane(far, [e4]), [v(e4)]);
  assert.deepEqual([worth.history, worth.engines], [fitted.history, fitted.engines]);

  // Left to itself, three days of the front page's engines are asked for, and
  // the last few of the test lane's.
  {
    const indexes = ["", "test"].map((at) => path.join(siteRoot, at, FOLDER, "index.json")), were = indexes.map((file) => fs.readFileSync(file, "utf8"));
    const gone = (letter) => Array.from({ length: 20 }, (_, at) => sha(Buffer.from(letter + at)));
    const history = { "": [v(e4), ...gone("a")], "test/": [v(e4), ...gone("b")] }, said = [];
    indexes.forEach((file, at) => fs.writeFileSync(file, JSON.stringify({ ...JSON.parse(were[at]), history })));
    await publish(laneOf("fifth-long", e5), site, { ...roomy, say: (line) => said.push(line) });
    const missed = said.filter((line) => line.includes("could not be had")).map((line) => line.trim().slice(0, 16));
    assert.deepEqual(missed.sort(), [...gone("a").slice(0, 11), ...gone("b").slice(0, 3)].map((version) => version.slice(0, 16)).sort());
    indexes.forEach((file, at) => fs.writeFileSync(file, were[at]));
  }

  // Left to itself, the rule keeps one that is at most half of the engine
  // packed the same way, however far past a twelfth of it, and no more.
  {
    const packed = (bytes) => zlib.gzipSync(bytes, { level: 6 }).length;
    const apart = (share) => engine(join(noise(900, Math.round(base.length * share)), e4.subarray(8 + Math.round(base.length * share))));
    for (const [share, stays] of [[0.3, true], [0.7, false]]) {
      const neu = apart(share);
      const size = zlib.gzipSync(split(make(e4, neu)).forward, { level: 9 }).length;
      assert.equal(size > neu.length / 12 && size <= packed(neu) / 2, stays, `${share}: ${size} of ${packed(neu)}`);
      const lane = laneOf(`apart-${share}`, neu);
      await publish(lane, site);
      assert.equal(checkLane(lane, [e1, e2, e3, e4]).includes(v(e4)), stays);
    }
  }

  // A revision whose shim or worker knows nothing of this is left as it was.
  const before = laneOf("before", e5, "const OPENING_BANK = null;\n");
  assert.equal(await publish(before, site), null);
  assert.ok(!fs.existsSync(path.join(before, FOLDER)));
  assert.equal(fs.readFileSync(path.join(before, "shim.js"), "utf8"), "const OPENING_BANK = null;\n");
  const oldWorker = laneOf("old-worker", e5);
  fs.writeFileSync(path.join(oldWorker, "worker.js"), "self.onmessage = () => {};\n");
  assert.equal(await publish(oldWorker, site), null);
  assert.ok(fs.readFileSync(path.join(oldWorker, "shim.js"), "utf8").includes(PLACEHOLDER));

  // A site with nothing to learn from: no differences, and a lane that says so.
  for (const file of ["civvis.wasm", "test/civvis.wasm"]) fs.rmSync(path.join(siteRoot, file));
  const alone = laneOf("alone", e5);
  const none = await publish(alone, site);
  assert.deepEqual(none.deltas, {});
  assert.deepEqual(tableOf(alone), {});

  // A site that cannot be reached at all fails, and the lane is not touched.
  await new Promise((resolve) => server.close(resolve));
  const unreached = laneOf("unreached", e5);
  await assert.rejects(publish(unreached, site));
  assert.ok(fs.readFileSync(path.join(unreached, "shim.js"), "utf8").includes(PLACEHOLDER));
  assert.ok(!fs.existsSync(path.join(unreached, FOLDER)));
} finally {
  server.close();
  fs.rmSync(scratch, { recursive: true, force: true });
}
console.log("engine differences: made, read by worker.js, run backwards, and carried from build to build off the site alone");
