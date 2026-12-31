#!/usr/bin/env node
// The engine's own checks stop it without a word each.
//
//   node tools/engine_checks.mjs ENGINE.wasm OUT.wasm
//
// Rust checks every index, every empty `Option` and every growing list, and
// each such place in the engine calls a function of the standard library that
// writes the message of a crash: the two numbers, and where in the source it
// was. The engine as published has nearly twenty thousand of these calls, none of
// which a game ever makes, and a visitor downloads and compiles them all.
//
// So the functions named below are emptied before `wasm-opt` shrinks the
// module: what is left of each is `unreachable`, the instruction a crash ends
// in anyway, and wasm-opt puts that in place of the call and drops what was
// handed to it. The engine stops at the same places and nowhere else.
//
// NO GAME CHANGES, for no game comes here. What is lost is the wording of
// these crashes ("index out of bounds: the len is 3 but the index is 5"). The
// page says where in the engine it stopped instead (`stoppedAt` in
// beta/worker.js), which the build's `functions.map` makes a function's name.
// A crash with words of somebody's own (`panic!`, `expect`, `assert!`,
// `unreachable!`, an `Err` unwrapped) says them as it always did.
//
// The names are the compiler's, from the module's own list of them. One that
// is not there is not emptied; with none of them there, or a module this
// cannot read, it stops with nothing written, and `beta/publish.sh` publishes
// the engine as it was compiled.

import {readFileSync, writeFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';
import {Reader, leb, sections} from './engine_hints.mjs';

/// Each never returns (`-> !`), and says nothing that its place does not.
export const CHECKS = [
  ['core', 'panicking', 'panic_bounds_check'],
  ['core', 'slice', 'index', 'slice_index_fail'],
  ['core', 'option', 'unwrap_failed'],
  ['core', 'cell', 'panic_already_borrowed'],
  ['core', 'cell', 'panic_already_mutably_borrowed'],
  ['alloc', 'raw_vec', 'handle_error'],
  ['alloc', 'raw_vec', 'capacity_overflow'],
  ['alloc', 'alloc', 'handle_alloc_error'],
];

// A path as the compiler writes it: `core::option::unwrap_failed` is
// `_RNvNtCs4MnC0F3lCve_4core6option13unwrap_failed`, the crate's own mark
// before its name, and `.llvm.` and a number after a function it moved.
const WRITTEN = CHECKS.map(path => new RegExp(
  `^_R(?:Nv)(?:Nt)*C(?:s[0-9A-Za-z]*_)${path.map(part => part.length + part).join('')}(?:\\.llvm\\.\\d+)?$`));

const IMPORTS = 2, CODE = 10;
const STOP = [0, 0x00, 0x0b];                              // no variables; unreachable; end

/// Which functions of the module are checks: their numbers, and their names.
export function checks(bytes) {
  const list = sections(bytes).find(one => one.name === 'name');
  if (!list) throw new Error('the module does not name its functions');
  const reader = new Reader(bytes, list.from), found = new Map();
  reader.text();
  while (reader.at < list.end) {
    const kind = reader.byte(), size = reader.number(), end = reader.at + size;
    if (kind === 1) {
      for (let left = reader.number(); left; left--) {
        const which = reader.number(), name = reader.text();
        if (WRITTEN.some(one => one.test(name))) found.set(which, name);
      }
    }
    reader.at = end;
  }
  return found;
}

/// The engine with those functions emptied. Everything else is as it was.
export function emptied(bytes, found) {
  const all = sections(bytes), code = all.find(one => one.id === CODE);
  const given = all.find(one => one.id === IMPORTS);
  if (given && new Reader(bytes, given.from).number()) throw new Error('the engine asks its host for something');
  const reader = new Reader(bytes, code.from), count = reader.number(), parts = [Uint8Array.from(leb(count))];
  for (let which = 0; which < count; which++) {
    const start = reader.at, size = reader.number();
    reader.at += size;
    parts.push(found.has(which) ? Uint8Array.from([...leb(STOP.length), ...STOP]) : bytes.subarray(start, reader.at));
  }
  if (reader.at !== code.end) throw new Error('the code ends where its functions do not');
  const size = parts.reduce((sum, part) => sum + part.length, 0);
  return Buffer.concat([bytes.subarray(0, code.start), Uint8Array.from([CODE, ...leb(size)]), ...parts, bytes.subarray(code.end)]);
}

function main([engine, out]) {
  if (!engine || !out) { console.error('usage: engine_checks.mjs ENGINE.wasm OUT.wasm'); process.exit(2); }
  const bytes = readFileSync(engine), found = checks(bytes);
  if (!found.size) throw new Error('none of the checks is in the engine by its name');
  const made = emptied(bytes, found);
  if (!WebAssembly.validate(made)) throw new Error('the engine without them is not a valid module');
  writeFileSync(out, made);
  console.log(`   ${found.size} of the standard library's checks stop the engine without a message`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(process.argv.slice(2)); } catch (error) { console.error(`   ${error.stack || error}`); process.exit(1); }
}
