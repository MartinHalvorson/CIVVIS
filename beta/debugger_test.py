#!/usr/bin/env python3
"""Drive the Sim debugger's header box and split in a real browser against a toy engine.

`web/assets/app_debugger.js` is loaded as it ships, on a page that stands in
for the viewer (the handful of globals the bar reads) and an engine that
stands in for `POST /debug` (a turn counter with marks, save points and turn
breakpoints). Nothing here plays a game: what is checked is the wiring, that
each control sends the operation it is for and that the bar shows the answer.

A split is the same page twice more, in frames, so each half gets a toy engine
of its own, started from the host's. The toy's score rises faster under one
Civ AI than the other, which is all it takes to see that each half's steps
carry its own, and each kept turn has a print of its world that two halves
share only when they were played the same way, which is what the host's
timeline branches by. A request that names the other half as its twin is answered
the way the real engine answers one: when the two toy worlds are the same,
the other is made a copy of the answer and the answer says so.

Why this exists: on 2026-11-19 the bar's slider stopped doing anything. Its
handler drew the bar before reading where the slider had been dragged to, and
drawing puts a slider that is not being dragged back on the open turn. Both
suites were green, the script parsed, and three walks of the real site missed
it because none of them dragged the slider. A control that is not driven is
not tested.

Set `CIVVIS_TEST_CHROME` to run this with a particular browser binary.
"""

from __future__ import annotations

import functools
import http.server
import json
import pathlib
import shutil
import socketserver
import tempfile
import threading
import time

from changed_paths import untouched
from headless import Chrome, Devtools, free_port

ROOT = pathlib.Path(__file__).resolve().parent.parent

#: Everything this runs on: the page it opens is written below. Two minutes of
#: a hosted runner, the longest of the page tests by three times, and 6 of the
#: 600 pull requests merged before 2026-12-23 changed any of it. A pull
#: request that changes none stands it down (`changed_paths.py`); a push to
#: `main` always runs it, and so does a developer's machine.
#: `debugger_inputs_test.py` holds the list to what is read.
INPUTS = ("web/assets/app_debugger.js", "docs/SIM_DEBUGGER.md",
          "beta/debugger_test.py", "beta/headless.py", "beta/changed_paths.py")


def shipped(name: str) -> pathlib.Path:
    """A file of the repository this test reads, which has to be listed."""
    assert name in INPUTS, f"{name} is read here: list it in INPUTS"
    return ROOT / name


PAGE = r"""<!doctype html><html><head><meta charset="utf-8"><title>bar</title>
<style>
/* The viewer's own frame: a page exactly the size of the window, which never
   scrolls. Without the last rule the picker under the map makes this page a
   line taller than the window, and a browser whose scrollbars take room (the
   Linux runner's) then has a window 15px wider than anything fixed in it. */
* { box-sizing: border-box; margin: 0; } html, body { height: 100%; } body { overflow: hidden; }
/* The viewer's own layout: the left panel is the first column and the map
   area has the rest. The header box stands over the map area only. */
body { display: flex; }
#side { order: -1; flex: 0 0 200px; height: 100%; }
#maparea { flex: 1; min-width: 0; }
/* The viewer's result card is there only while a game is over. */
#winner { display: none; } #winner.visible { display: block; }
</style></head>
<body>
<div id="maparea"><div id="winner"></div><div id="moments"></div><div class="minimap-frame"></div><div id="map-controls-dock"></div></div>
<div id="side">
  <div class="spec-controls"><button id="restart-sim" class="primary human-start">Start new game</button></div>
  <div id="humanfooter" style="display:grid">
    <div class="autoplay-bar" id="autoplaybar">
      <div class="autoplay-fields">
        <label class="autoplay-field"><span>Civ AI</span><select id="autoplaystrategy"><option value="jack">1211 - JackOfAllTrades</option><option value="stock">1000 - ByTheBook</option></select></label>
        <label class="autoplay-field"><span>Turns</span><select id="autoplayturns"><option value="10" selected>10</option><option value="all">All</option></select></label>
      </div>
      <button id="autoplaybtn">Auto-play 10 turns</button>
      <div class="autoplay-note" id="autoplaynote"></div>
    </div>
  </div>
</div>
<script>
"use strict";
// ---- the computer
// The memory the browser says this computer has (`navigator.deviceMemory`),
// which Doctor Strange's worlds are held under (`tabMemoryGB`): the checks
// of a dozen worlds are on a computer with room for a dozen, and a check
// that asks for another says so where every page of the origin reads it,
// the worlds' pages too.
{
  const gb = Number(localStorage.getItem("civvis-toy-memory") || 64);
  Object.defineProperty(Navigator.prototype, "deviceMemory", {get: () => gb, configurable: true});
}
// ---- what the viewer gives the bar
// Which of the simulator's pages this is, as the viewer's head script says
// it: the address names it (/debugger, /doctor-strange, /doctor-strange-debugger, /edge-of-tomorrow,
// /moneyball, /three-fronts, /at-worlds-end), or an old link's `?mode=` does, which is how this page is asked.
window.CIVVIS_PAGE_MODE = ({debugger: "play", "doctor-strange": "strange", "doctor-strange-debugger": "strange", "edge-of-tomorrow": "tomorrow", moneyball: "moneyball", "three-fronts": "fronts", "at-worlds-end": "worldsend"})[
  location.pathname.replace(/\/(?:index\.html)?$/, "").split("/").pop()] || new URLSearchParams(location.search).get("mode");
let state = null, sel = null, selCity = null;
let SPEC = false, autoplaying = false, turnAdvancePending = false;
let toyScreenOpen = false;
function screenHoldsKeyboard() { return toyScreenOpen; }
const AUTOPLAY_BATCH_TIMEOUT_MS = 60000;
// The roster the viewer reads the Civ AIs' names from, and where it keeps its choice.
const RULES = {strategies: [{name: "jack", username: "Jack", elo: 1211}, {name: "stock", username: "Stock", elo: 1000}]};
// More rated strategies, below these two, for a check that wants a roster as
// long as the real one: [[name, elo], ...] kept where every page of the
// origin reads it, the worlds' pages too.
for (const [name, elo] of JSON.parse(localStorage.getItem("civvis-toy-strategies") || "[]")) {
  RULES.strategies.push({name, username: name, elo});
  document.getElementById("autoplaystrategy").insertAdjacentHTML("beforeend", `<option value="${name}">${elo} - ${name}</option>`);
}
const AUTOPLAY_STRATEGY_KEY = "civvis-autoplay-strategy-v1";
const unitOrders = new Map(), cityQueues = new Map();
let noticeLog = [], noticeDismissed = new Set(), noticeSeenTurn = 0;
let cam = {x: 0, y: 0, scale: 1, rot: 0, tilt: 0}, SKY_PAN = {x: 0, y: 0};
let cameraFlight = null, cameraZoom = null;
function saveCityQueues() {}
function clearCameraInertia() {}
function draw() {}
function drawMini() {}
function centerOn() {}
function refreshSaves() {}
function loadSave() {}
function togglePanel() {}
function gameFinished(st = state) { return !!(st && st.finished); }
function reportedTurn(st) { return (st || state).turn; }
function victoryVerdict(type) { return titleCase(type || "score") + " victory"; }
function reignSummary() { return ""; }
// The Civilization VI screen's Rankings: whether the standings and the
// victory tracker are open, and whether a played game's kept choice of it
// has been read.
let rankingsReportOpen = false, soloRankingsSettled = false;
function toggleRankingsReport(open) { rankingsReportOpen = open === undefined ? !rankingsReportOpen : !!open; }
// What the standings ask of the turn box for their height (app.js's, which
// Edge of Tomorrow measures again to its turn count).
function measureTurnPlateNeed(hud) { return 0; }
function drawTurnLoop() {}
// What the viewer's banners compare each turn with (`app_moments.js`), the
// banners waiting to be shown, and how many are up (in `#moments`).
let rivalsWorld = null, boostsWorld = null, momentsShowing = 0;
const momentQueue = [];
// The viewer's own result card, as far as Edge of Tomorrow reads it: a card
// in `#winner` while the seat has fallen or the game is over, drawn again
// only when the result's signature changes, offering another game and
// counting down to it. `finale` is how often that count was started and
// how often it was called off (`clearFinaleCountdown`).
const finale = {armed: 0, cleared: 0};
function clearFinaleCountdown() { finale.cleared += 1; }
function drawResult() {
  const card = document.getElementById("winner"), me = state.players[0];
  const fallen = !state.finished && me.alive === false;
  if (!fallen && !state.finished) {
    card.classList.remove("visible");
    if (card.dataset.signature) { delete card.dataset.signature; card.replaceChildren(); }
    return;
  }
  const signature = fallen ? `fallen|${state.seed}|${state.turn}` : `${state.seed}|${state.winner}|${state.turn}`;
  card.classList.add("visible");
  if (card.dataset.signature === signature) return;
  card.dataset.signature = signature;
  card.innerHTML = `<div class="winner-content"><span class="winner-kicker">${fallen || state.winner !== 0 ? "Defeat" : "Victory"}</span>` +
    `<span class="winner-meta">Turn ${state.turn}</span><button id="finale-restart">Start another game</button></div>`;
  finale.armed += 1;
}
// The page's two views of a held seat, and what the Single player switch asks
// the page to paint again or put away. `painted` is the record of it.
let SOLO_UI = false;
const painted = [];
for (const name of ["drawSoloHud", "drawLaunchBar", "drawPlayerHud", "drawSide", "drawUbar",
  "advanceToNextActionUnit", "clearUnitIntel", "closeCityScreen", "closeEmpire", "closeDiplomacy", "closeTrade"])
  window[name] = () => { painted.push(name); };
// How many debugger requests had been sent each time a world was drawn.
const drawn = [];
function render(next) { state = next; drawn.push(engine.sent.filter(call => call.path === "/debug").length); drawResult(); }
// Each time the page was told to price the policy deck on screen (the viewer's
// own `currentPolicyLedger`), and whether a turn was still being played.
const priced = [];
function currentPolicyLedger() { priced.push(autoplaying); }
function escapeAttr(text) {
  return String(text).replace(/[&<>"']/g, c => ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c]));
}
// The viewer writes what changed into the nodes a panel holds (`app.js`), and
// a row follows its `data-key`. Here a row keeps its element and no more.
function patchHudMarkup(root, markup) {
  const next = document.createElement("template"), at = root.scrollTop;
  next.innerHTML = markup;
  const rows = new Map([...root.querySelectorAll("[data-key]")].map(row => [row.dataset.key, row]));
  for (const row of next.content.querySelectorAll("[data-key]")) {
    const held = rows.get(row.dataset.key);
    if (!held) continue;
    for (const name of held.getAttributeNames()) held.removeAttribute(name);
    for (const {name, value} of row.attributes) held.setAttribute(name, value);
    held.replaceChildren(...row.childNodes);
    row.replaceWith(held);
  }
  root.replaceChildren(next.content);
  root.scrollTop = at;
}
function titleCase(text) { return String(text).replace(/\b\w/g, c => c.toUpperCase()); }
// A gene's name and what it does (`app.js`, whose wording `ai_notes_words_test.py` holds).
function geneTitle(tag) { return titleCase(tag.replaceAll("-", " ")); }
function geneBlurb(text) { return text || ""; }
function boostArticle(word) { return /^[aeiou]/i.test(word) ? "an" : "a"; }
// ---- what CIVVIS: Three Fronts reads off the viewer: a civilization's name
// and colours, the map's tiles by place, whether a view is being changed,
// and the camera, which the stand-in has no use for.
const TMAP = new Map();
function key(p) { return p[0] + "," + p[1]; }
function civName(id) { return (state.players.find(player => player.id === id) || {}).civ || `Player ${id}`; }
function civPossessive(civ) { return civ.toLowerCase().endsWith("s") ? civ + "'" : civ + "'s"; }
function pcol(id) { return ["#7b3fa0", "#2f6fd6", "#d6a12f", "#c0392b"][id % 4]; }
function hudJerseyInk() { return "#fcfbf6"; }
let viewChanging = false;
function spectatePlayer() {}
function stopCameraFollow() {}
const centred = [];
function centerWorld(pos) { centred.push(pos); }
// The Möbius Strip world's own module (web/assets/app_mobius.js), as far as
// CIVVIS: At World's End reads it: how many rows and columns the strip has
// (none on any other world), which map is the main one, and the swap.
let MOBIUS_H = 0, MOBIUS_W = 0, MOBIUS_MAIN_STRIP = false;
function mobiusSwap() { MOBIUS_MAIN_STRIP = !MOBIUS_MAIN_STRIP; return true; }
async function send() { return state; }
// A run waits a frame between turns, and a page nobody is looking at has none.
window.requestAnimationFrame = drawn => setTimeout(drawn, 0);

// ---- a toy engine: one line of turns, each kept
// `eras` is the first turn of each era the game has been through, and
// `eraAt` a turn on which the next one begins. `seat` is the Civ AI last
// named for the seat, and `by` the one whose play opened each turn.
// `worlds` is the print of each kept turn's world: the print of the turn it
// was played on from, and who played it. Two toy engines that were played
// the same way from one world give the same prints, as two halves of the
// real engine do (`world_print`).
const engine = {turn: 1, marks: [1], worlds: {1: 1}, saves: [], ids: 0, breaks: [], line: null, stopped: null, score: 0,
  seat: null, by: {}, seed: 7,
  current: 0, stepped: null, acted: 0, reveal: false, layers: [], wait: 0,
  eras: [{era: 0, name: "ancient", turn: 1}], eraAt: null,
  watch: {categories: [], phrases: [], important: false, every_seat: false, conditions: [], eras: false, nuclear: false}, sent: []};
const ERAS = ["ancient", "classical", "medieval"];
// The page's own list of the world eras (`app.js`), which the bar names an
// era it has not seen yet from.
const ERA_NAMES = ["ancient", "classical", "medieval", "renaissance", "industrial", "modern", "atomic",
  "information", "future"];
// The round: the played seat, one rival, and the Barbarians.
const SEATS = 3;
// The black swans the toy can strike (`BlackSwanKind`): the name of each and
// what it does in a line. Which one a seed draws is the seed's parity.
const SWANS = {pandemic: ["Pandemic", "Every city in the world loses half its people"],
  nuclear_war: ["Instant nuclear war", "Every civilization is at war with every other"]};
// Another frame's engine as it stands, for a half that is copied or kept:
// everything but the record of what this frame's own page sent.
function engineOf(frames, pane) {
  const frame = [...frames].find(held => paneOf(held.src) === pane);
  const {sent, ...world} = JSON.parse(JSON.stringify(frame.contentWindow.eval("engine")));
  return world;
}
// A toy engine's world: everything but the record of what its page sent and
// how slow the test made it.
// The toy's gene pool: tag, kind, its sentence and its rank, and the genes
// each Civ AI has on (`genes`). A Civ AI with none listed takes no genes.
const TOY_GENES = [
  ["war-reinforcement", "repair-war", "Reinforcements reach the front.", 2],
  ["founder-temple", "opt-in", "A founder builds a temple first.", 1],
  ["no-city-limit", "opt-in", null, null],
];
const TOY_GENES_ON = {jack: ["war-reinforcement"], stock: []};
function worldOf(held) {
  const {sent, wait, ...world} = JSON.parse(JSON.stringify(held));
  return world;
}
// The seat's line, as the engine keeps it: every kept turn up to the open
// one, and the turns ahead for as long as the Civ AI seated played them.
function engineLine() {
  const kept = engine.marks;
  let held = kept.filter(turn => turn <= engine.turn).length;
  const others = turn => engine.seat !== null && !!engine.by[turn] && engine.by[turn] !== engine.seat;
  while (held < kept.length && !others(kept[held])) held += 1;
  return kept.slice(0, held);
}
// The last turn ahead that playing on from the open turn would only play
// again: the Civ AI seated played every turn from here to it, and the open
// turn stands as it opened. A half of a split has none, as in the engine.
// A half's address is `?pane#<name>` (`debugPaneAddress`), or `?pane=<name>`.
const paneOf = address => { const url = new URL(address, location.href);
  return url.searchParams.get("pane") || (url.searchParams.has("pane") ? decodeURIComponent(url.hash.slice(1)) : "") || null; };
const HALF = !!paneOf(location.href) && window.parent !== window;
function enginePlayedAhead() {
  if (HALF || engine.seat === null || engine.acted > 0 || engine.current !== 0) return null;
  let last = engine.turn;
  while (engine.marks.includes(last + 1) && engine.by[last + 1] === engine.seat) last += 1;
  return last > engine.turn ? last : null;
}
// Whose play each stretch of the kept turns was, as the engine gives it
// (`Timeline::played_by`): a stretch begins on the turn its first turn was
// played from. Every kept turn is in it, the ones ahead that are not on the
// seat's line as well.
function enginePlayedBy(marks) {
  const stretches = [];
  for (let at = 1; at < marks.length; at++) {
    const by = engine.by[marks[at]] || null, last = stretches[stretches.length - 1];
    if (last && last.by === by) last.to = marks[at];
    else stretches.push({from: marks[at - 1], to: marks[at], by});
  }
  return stretches;
}
// How the seat stands, as the engine reads it for a search (`obs::standing`:
// a lean answer's `seat`, and one for each turn of a `play`). The state's own
// entry for the seat carries the same numbers.
function engineSeat() {
  return {turn: engine.turn, alive: true, score: engine.score, cities: 1, population: 1, gold_per_turn: 1,
    yields: {food: 1, production: 1, science: 1, culture: 1, gold: 1, faith: 0}};
}
function engineState(error = null) {
  const marks = engineLine(), kept = engine.marks, seat = engineSeat();
  // How a game goes against the seat is the test's to say: `engine.raids`,
  // the turns Greece declares war on it; `engine.falls`, the turn it has
  // fallen by; and `engine.over`, the turn the game is over by and who won
  // (a `winner` of null is a game nobody won).
  const fell = typeof engine.falls === "number" && engine.turn >= engine.falls;
  const over = engine.over && engine.turn >= engine.over.turn ? engine.over : null;
  return {error, turn: engine.turn, seed: engine.seed, current: engine.current, units: [], cities: [],
    world_era: engine.eras.filter(era => era.turn <= engine.turn).pop().era,
    ...(engine.limit ? {turn_limit: engine.limit} : {}), seat,
    wars: (engine.raids || []).filter(turn => turn <= engine.turn)
      .map(turn => ({highlights: [{turn, kind: "declared", actor: 1, subject: 0, city: null}]})),
    ...(over ? {finished: true, winner: over.winner, winners: over.winner === null ? [] : [over.winner], victory_type: "science", victory_turn: over.turn} : {}),
    players: [{id: 0, civ: "rome", ...(fell ? {alive: false} : {}),
      score: seat.score, cities: seat.cities, population: seat.population, military: 1,
      gold_per_turn: seat.gold_per_turn, yields: seat.yields,
      // What the seat has made so far grows with the score, so two worlds
      // played by different Civ AIs have different totals.
      totals: {production: engine.score * 1250, science: engine.score * 3, culture: engine.score * 2,
        gold: engine.score * 4 - 0.4, faith: 0}},
      {id: 1, civ: "greece"}, {id: 2, civ: "barbarians", is_barbarian: true}],
    debug: {turn: engine.turn, turns: [...marks], worlds: marks.map(turn => engine.worlds[turn]),
      first: marks[0], last: marks[marks.length - 1],
      seat: engine.seat, played_ahead: enginePlayedAhead(), beyond: marks.length < kept.length
        ? {from: kept[marks.length], to: kept[kept.length - 1], by: engine.by[kept[marks.length]] || null} : null,
      acted: engine.acted, can_undo: engine.acted > 0 && engine.current === 0,
      can_back: engine.acted > 0 || engine.turn > marks[0], can_forward: engine.turn < marks[marks.length - 1],
      breakpoints: {turns: [...engine.breaks], ...JSON.parse(JSON.stringify(engine.watch)),
        known_categories: ["War", "Wonder"], known_tests: [">", "changes"]},
      layers: [["research", "Research"], ["cities", "Cities"]].map(([id, label]) =>
        ({id, label, on: engine.layers.includes(id)})), assisted: 0, stopped: engine.stopped,
      stepped: engine.stepped, reveal: engine.reveal, playing: engine.current, memory_line: engine.line,
      eras: engine.eras.filter(era => era.turn <= marks[marks.length - 1]),
      played_by: enginePlayedBy(kept),
      // The black swans that struck the line as far as it is kept, and the
      // ones there are to strike (`Timeline::json`).
      swans: (engine.swans || []).filter(swan => swan.turn <= marks[marks.length - 1]),
      swan_kinds: Object.entries(SWANS).map(([id, [name, about]]) => ({id, name, about})),
      saves: engine.saves.map(save => ({...save}))}};
}
// ---- a search's lists, as the engine reads them (`src/server/autosearch.rs`)
function engineNumber(key) {
  if (key === "won" || key === "lost") return 0;
  const value = String(key).split(".").reduce((held, part) => held && typeof held === "object" ? held[part] : undefined, engineSeat());
  return typeof value === "number" ? value : null;
}
function engineTerms(lists) {
  const holds = term => {
    const now = engineNumber(term.key), line = term.value;
    return now !== null && ({"<": now < line, "<=": now <= line, ">": now > line, ">=": now >= line, "==": now === line, "!=": now !== line})[term.test];
  };
  return {turn: engine.turn, need: (lists.need || []).map(holds), avoid: (lists.avoid || []).map(holds),
    want: (lists.want || []).map(term => engineNumber(term.key)), dont_want: (lists.dont_want || []).map(term => engineNumber(term.key))};
}
// ---- the climb, as `POST /autosearch` runs it in the engine. The toy's is
// the engine's ranking (`Search::better`) with a climb cut short: every Civ
// AI alone, then every other Civ AI handed the rest of the best line from
// halfway, and done. The engine's own climb is held by its tests
// (`server/autosearch_tests.rs`); this one is what the page's pump and panel
// are held against.
const climb = {search: null};
function toyClimb(body) {
  const keyOf = plan => plan.map(([turn, name]) => `${turn}:${name}`).join(" ");
  if (body.op === "begin") {
    const letters = [...new Set([body.seated, ...(body.letters || [])])];
    climb.search = {from: body.from, end: body.end, seated: body.seated, letters, objective: body.objective,
      queue: letters.map(name => [[body.from, name]]), out: 0, lines: [], grown: false};
    return toyReport();
  }
  if (body.op === "end") { climb.search = null; return {ended: true}; }
  const search = climb.search;
  if (!search) return {error: "no search has begun"};
  if (body.op === "next") {
    if (!search.queue.length && !search.out && !search.grown) {
      search.grown = true;
      const best = toyReport().best, turn = search.from + Math.floor((search.end - search.from) / 2);
      if (best) for (const name of search.letters) {
        const held = best.plan.filter(([from]) => from <= turn).pop()[1];
        if (name !== held) search.queue.push([...best.plan.filter(([from]) => from < turn), [turn, name]]);
      }
    }
    const plan = search.queue.shift() || null;
    if (plan) search.out += 1;
    return {plan, from: search.from, done: !plan && !search.out && search.grown};
  }
  if (body.op === "took") {
    search.out -= 1;
    const series = body.series || [], last = series[series.length - 1] || {need: [], avoid: [], want: [], dont_want: []};
    const need = (search.objective.need || []).map((term, at) => term.when === "end" ? !!last.need[at] : series.some(held => held.need[at]));
    const avoid = (search.objective.avoid || []).map((term, at) => term.when === "end" ? !last.avoid[at] : !series.some(held => held.avoid[at]));
    search.lines.push({plan: body.plan, key: keyOf(body.plan), last: body.last, series,
      verdict: {need, avoid, broken: [...need, ...avoid].filter(kept => !kept).length, killed: null, want: last.want, dont_want: last.dont_want}});
  } else if (body.op === "failed") search.out -= 1;
  return toyReport();
}
function toyReport() {
  const search = climb.search, base = search.lines.find(line => line.plan.length === 1 && line.plan[0][1] === search.seated);
  const over = (now, then) => typeof now === "number" && typeof then === "number" ? 100 * (now - then) / Math.max(1, Math.abs(then)) : 0;
  const weights = [...(search.objective.want || []), ...(search.objective.dont_want || [])].map(term => term.weight);
  const shown = line => {
    const overs = base ? [...line.verdict.want.map((now, at) => over(now, base.verdict.want[at])),
      ...line.verdict.dont_want.map((now, at) => -over(now, base.verdict.dont_want[at]))] : [];
    return {plan: line.plan, key: line.key, last: line.last, verdict: line.verdict, feasible: line.verdict.broken === 0,
      gain: overs.reduce((sum, value, at) => sum + value * weights[at], 0), over: overs,
      chart: line.series.map(held => [held.turn, held.want[0] ?? null])};
  };
  const lines = search.lines.map(shown);
  const better = (one, other) => one.feasible !== other.feasible ? one.feasible
    : one.verdict.broken !== other.verdict.broken ? one.verdict.broken < other.verdict.broken
    : one.gain !== other.gain ? one.gain > other.gain : one.plan.length < other.plan.length;
  const best = base ? lines.reduce((held, line) => better(line, held) ? line : held, lines[0]) : null;
  return {from: search.from, end: search.end, lines: lines.length, played: 0, queued: search.queue.length,
    feasible: lines.filter(line => line.feasible).length, best, baseline: base ? shown(base) : null,
    front: best ? [best] : [], front_size: best ? 1 : 0, alone: lines.filter(line => line.plan.length === 1)};
}
// ---- copies of the toy engine, as `POST /forks` makes them of the real one
// (`beta/shim.js`): each holds this page's world and each half's as they
// stood, and from there plays its own history. `refuse` makes this an engine
// that cannot be copied, as the desktop program's is, and `wait` slows every
// copy so that a search can be seen on its way.
const forks = {held: [], refuse: null, wait: 0};
function forkEngines(count) {
  if (forks.refuse) return {error: forks.refuse};
  const frames = [...document.querySelectorAll("iframe")];
  forks.held = Array.from({length: count}, () => {
    const worlds = {"": worldOf(engine)};
    for (const frame of frames) {
      const pane = paneOf(frame.src);
      // A page still loading (Doctor Strange's next branch, made ahead of
      // time) holds no world yet.
      let held = null;
      try { held = frame.contentWindow.eval("typeof engine === 'object' ? engine : null"); } catch (_) {}
      if (pane && held) worlds[pane] = worldOf(held);
    }
    return worlds;
  });
  return count ? {forks: count, memory_bytes: 1 << 20, ms: 1} : {forks: 0};
}
// One request to one copy. The toy engine answers from whatever `engine`
// holds, so the copy's world is put there for as long as one answer takes,
// which awaits nothing, and what it became is kept as the copy's.
async function forkAnswer(number, path, body) {
  if (forks.wait) await new Promise(done => setTimeout(done, forks.wait));
  const pane = new URLSearchParams(path.split("?")[1] || "").get("pane") || "";
  const worlds = forks.held[number - 1], world = worlds && worlds[pane];
  if (!world) return {error: `there is no fork ${number}`};
  const mine = {...engine};
  const hold = held => {
    for (const key of Object.keys(engine)) delete engine[key];
    Object.assign(engine, held);
  };
  hold({...JSON.parse(JSON.stringify(world)), sent: [], wait: 0});
  try {
    const answer = engineDebug(body);
    worlds[pane] = worldOf(engine);
    return answer;
  } finally {
    hold(mine);
  }
}
// ---- a world's scout, as the published build keeps one for each world of
// Doctor Strange's Civ 6 (`beta/shim.js`): a copy of that half's engine as
// it stood when the scout was asked for, which plays the world's future
// (`foresee`) and is asked nothing else. `made` and `done` count the scouts
// made and let go of, and `wait` slows every answer.
const scouts = {held: {}, made: 0, done: 0, wait: 0};
async function scoutAnswer(pane, how, body) {
  if (scouts.wait) await new Promise(done => setTimeout(done, scouts.wait));
  if (how === "done") {
    if (scouts.held[pane]) scouts.done += 1;
    delete scouts.held[pane];
    return {error: null, scout: "done"};
  }
  if (how === "new" || !scouts.held[pane]) {
    const frame = [...document.querySelectorAll("iframe")].find(held => paneOf(held.src) === pane);
    if (!frame) return {error: "that world is not there"};
    scouts.held[pane] = worldOf(frame.contentWindow.eval("engine"));
    scouts.made += 1;
  }
  const mine = {...engine};
  const hold = held => {
    for (const key of Object.keys(engine)) delete engine[key];
    Object.assign(engine, held);
  };
  hold({...JSON.parse(JSON.stringify(scouts.held[pane])), sent: [], wait: 0});
  try {
    const answer = engineDebug(body);
    scouts.held[pane] = worldOf(engine);
    return answer;
  } finally {
    hold(mine);
  }
}
async function fetchJSON(path, init = {}) {
  const body = init.body ? JSON.parse(init.body) : null;
  engine.sent.push({path, body});
  if (path === "/saves") return {saves: []};
  // A half reads the world it holds after its twin was played for both.
  if (path === "/state") return engineState();
  if (path === "/forks") return forkEngines(body.count);
  // What the engine's host says of the computer (`/machine-metrics`).
  if (path === "/machine-metrics") return {cpu_percent: 12.5, memory_percent: 40.2};
  if (path === "/autosearch") return toyClimb(body);
  const forked = /^\/debug\?fork=(\d+)/.exec(path);
  if (forked) return forkAnswer(+forked[1], path, body);
  const scouted = /^\/debug\?pane=([a-z]-\w+)&scout=(\w+)$/.exec(path);
  if (scouted) return scoutAnswer(scouted[1], scouted[2], body);
  if (path !== "/debug") return {error: null};
  // A slowed engine, so that a run can be seen on its way.
  if (engine.wait) await new Promise(done => setTimeout(done, engine.wait));
  return engineDebug(body);
}
// One debugger operation on the world `engine` holds, answered at once.
function engineDebug(body) {
  // A request that names the other half as its twin. The real engine knows
  // from its own record whether the two are the same world; the toy reads
  // it off the two worlds as they stand before the request.
  const twin = body.twin ? [...window.parent.document.querySelectorAll("iframe")]
    .find(held => paneOf(held.src) === body.twin).contentWindow.eval("engine") : null;
  const alike = twin !== null && JSON.stringify(worldOf(engine)) === JSON.stringify(worldOf(twin));
  engine.stopped = null;
  engine.stepped = null;
  // A request that names a Civ AI seats it, whatever else it asks.
  if (body.strategy) engine.seat = body.strategy;
  // A turn that opens is whoever's play opened it, and the turns that were
  // ahead of it are gone.
  const played = by => {
    const behind = engine.marks.filter(turn => turn < engine.turn);
    engine.marks = behind.concat(engine.turn);
    engine.by = Object.fromEntries(Object.entries(engine.by).filter(([turn]) => +turn < engine.turn));
    if (by) engine.by[engine.turn] = by;
    // A turn played again is played in a world no swan has struck on it.
    engine.swans = (engine.swans || []).filter(swan => swan.turn < engine.turn);
    const from = engine.worlds[behind[behind.length - 1]] || 0;
    engine.worlds = Object.fromEntries(Object.entries(engine.worlds).filter(([turn]) => +turn < engine.turn));
    engine.worlds[engine.turn] = (from * 31 + (by === "stock" ? 2 : !by ? 3 : by.includes("!") && engine.turn % 4 === 0 ? 5 : 1)) % 2147483647;
  };
  // The round comes back to the played seat, and that is the next turn.
  const opens = () => {
    engine.current = 0;
    engine.turn += 1;
    played(null);
  };
  // Anything that plays, in the middle of a round, lets the round finish first.
  if (engine.current !== 0 && (body.op === "step" || body.op === "finish_round")) opens();
  const marks = engineLine(), at = marks.indexOf(engine.turn);
  const others = engine.marks[marks.length];
  let error = null, readings = null, terms = null, alerts = null, swan = null, foresight = null, genes = null;
  // One whole turn by the Civ AI seated.
  const step = () => {
    engine.turn += 1;
    // Which Civ AI plays the seat is the one thing that tells two halves apart.
    engine.score += body.strategy === "stock" ? 2 : 1;
    played(engine.seat);
    // A turn played again is played into whatever era the game was in.
    engine.eras = engine.eras.filter(era => era.turn < engine.turn);
    const dawn = engine.turn === engine.eraAt;
    if (dawn) engine.eras.push({era: engine.eras.length, name: ERAS[engine.eras.length], turn: engine.turn});
    if (engine.breaks.includes(engine.turn)) engine.stopped = {kind: "turn", turn: engine.turn};
    else if (dawn && engine.watch.eras) engine.stopped = {kind: "era", turn: engine.turn, era: engine.eras.length - 1};
    // A device goes off on each of the turns `engine.nukes` names.
    else if (engine.watch.nuclear && (engine.nukes || []).includes(engine.turn)) engine.stopped = {kind: "nuclear", turn: engine.turn};
    // The game is over at its last turn.
    else if (engine.limit && engine.turn >= engine.limit) engine.stopped = {kind: "end", turn: engine.turn};
    if (engine.scores) engine.scores[engine.turn] = engine.score;
  };
  if (body.op === "step_seat") {
    const seat = engine.current, next = (seat + 1) % SEATS;
    if (next === 0) opens(); else engine.current = next;
    engine.stepped = {seat, actions: 2 * seat, next};
  } else if (body.op === "step" && engine.turn >= 400) {
    // A run nobody stopped must still end.
    error = "this game has no turn left to play";
  } else if (["step", "play", "ahead"].includes(body.op) && engine.over && engine.turn >= engine.over.turn) {
    // Nor is a turn played past the end of a game that is over.
    error = "the game is over";
  } else if (["step", "play"].includes(body.op) && typeof engine.jam === "number" && engine.turn + 1 >= engine.jam) {
    // A turn the test says this world's engine cannot play (`engine.jam`),
    // though its game is not over.
    error = "this turn could not be played";
  } else if (body.op === "step") {
    step();
  } else if (body.op === "play") {
    // A run of steps asked for once, answered with how the seat stood as
    // each turn opened, and what each turn read of a search's lists. It
    // stops where a run stops.
    readings = [];
    terms = engine.objective ? [] : null;
    while (readings.length < body.turns && engine.turn < 400 && !engine.stopped && !(engine.over && engine.turn >= engine.over.turn)) {
      step();
      readings.push(engineSeat());
      if (terms) terms.push(engineTerms(engine.objective));
    }
    if (!readings.length) error = "this game has no turn left to play";
  } else if (body.op === "ahead") {
    // Played on from the end of the seat's line, with the world left on the
    // open turn as it stood. What is seen coming is the test's to say
    // (`engine.nukes`, the turns a device goes off on).
    const home = engine.turn, stood = engine.score, from = marks[marks.length - 1];
    engine.turn = from;
    if (engine.scores && engine.scores[from] !== undefined) engine.score = engine.scores[from];
    readings = [];
    while (readings.length < body.turns && engine.turn < 400 && !engine.stopped) {
      step();
      readings.push(engineSeat());
    }
    alerts = (engine.nukes || []).filter(turn => turn >= from && turn < engine.turn)
      .map(turn => ({turn, kind: "nuclear", text: "Greece detonates a nuclear device"}));
    engine.turn = home;
    engine.score = stood;
    engine.stopped = null;
  } else if (body.op === "foresee") {
    // The world's future, played on a copy from the end of the seat's line
    // to the end of the game, a stretch a request (`debug_foresee`). The
    // world itself is left as it stands. Each turn foreseen has the print
    // the world's own turn is given when the same Civ AI plays it. What is
    // seen coming is the test's to say: `engine.nukes` and `engine.wars`,
    // the turns a device goes off and a war is declared on. The ones on
    // record already when the copy is made are told with it.
    const last = engine.limit || 400, step = engine.seat === "stock" ? 2 : engine.seat ? 1 : 3;
    const noted = turn => [
      ...((engine.nukes || []).includes(turn) ? [{turn, kind: "nuclear", text: "Greece detonates a nuclear device", era: 6, era_name: "atomic"}] : []),
      ...((engine.wars || []).includes(turn) ? [{turn, kind: "war", text: "Rome declares war on Greece", era: 0, era_name: "ancient"}] : [])];
    let made = false;
    if (body.anew || !engine.seer || engine.seer.seat !== engine.seat) {
      const from = marks[marks.length - 1];
      made = true;
      engine.seer = {from, base: engine.worlds[from], seat: engine.seat, turn: from, world: engine.worlds[from],
        prints: [[from, engine.worlds[from]]], ended: false,
        seen: [...new Set([...(engine.nukes || []), ...(engine.wars || [])])].filter(turn => turn < from).sort((one, other) => one - other).flatMap(noted)};
    }
    const seer = engine.seer;
    let played = 0;
    while (played < body.turns && seer.turn < last) {
      seer.seen.push(...noted(seer.turn));
      seer.turn += 1;
      played += 1;
      seer.world = (seer.world * 31 + step) % 2147483647;
      seer.prints.push([seer.turn, seer.world]);
    }
    const done = seer.turn >= last;
    if (done && !seer.ended) { seer.ended = true; seer.seen.push({turn: seer.turn, kind: "over", text: "The game ends", era: 0, era_name: "ancient"}); }
    const known = !made && typeof body.known === "number" ? body.known : null;
    foresight = {from: seer.from, base: seer.base, seat: seer.seat, turn: seer.turn, done, limit: engine.limit || null, played,
      since: known, anew: made, worlds: seer.prints.filter(([turn]) => known === null || turn > known),
      eras: [{turn: seer.from, era: 0, name: "ancient"}, ...(engine.futureEras || []).filter(era => era.turn > seer.from && era.turn <= seer.turn)],
      seen: seer.seen.filter(seen => known === null || seen.turn >= known),
      detonations: seer.seen.filter(seen => seen.kind === "nuclear").length, victory: null};
  } else if (body.op === "black_swan") {
    // A black swan strikes the open turn's world (`debug_black_swan`): the
    // turns kept ahead of it are let go of, the open turn is marked again
    // with a print of its own, and whoever played into it still did. Which
    // one is named, or drawn by the seed. The toy's swan halves the score.
    const kind = body.kind || Object.keys(SWANS)[body.seed % 2];
    if (engine.current !== 0) error = "the rivals are playing; a black swan strikes on the seat's own turn";
    else if (!SWANS[kind]) error = `no black swan named ${JSON.stringify(kind)}`;
    else {
      // Swans that struck this turn already are part of the world it is.
      const held = (engine.swans || []).filter(struck => struck.turn <= engine.turn);
      played(engine.by[engine.turn] || null);
      engine.swans = held;
      engine.worlds[engine.turn] = (engine.worlds[engine.turn] * 31 + 7 + body.seed) % 2147483647;
      engine.score = Math.floor(engine.score / 2);
      if (engine.scores) engine.scores[engine.turn] = engine.score;
      swan = {turn: engine.turn, kind, name: SWANS[kind][0], text: `${SWANS[kind][0]}. The score is ${engine.score} now`,
        sites: [], player: null, until: engine.turn, ongoing: false};
      engine.swans.push(swan);
    }
  } else if (body.op === "objective") {
    // A search's lists, read off the toy's seat: a key it has no number for
    // is refused, as the engine refuses it.
    const lists = body.objective || null;
    const keys = lists ? ["need", "avoid", "want", "dont_want"].flatMap(list => (lists[list] || []).map(term => term.key)) : [];
    const missing = keys.find(key => engineNumber(key) === null);
    if (missing !== undefined) error = `seat 0 has no number called ${JSON.stringify(missing)}`;
    else engine.objective = lists;
  } else if (body.op === "remember") {
    // Only a copy made to search is asked this, and only of a half.
    engine.remembers = true;
  } else if (body.op === "walk") {
    // Along the turns the seated Civ AI already played, as far as asked and
    // no further than the first a breakpoint names. Nothing is played, so
    // nothing kept is let go and the score a step adds to stays as it is.
    const last = Math.min(enginePlayedAhead() ?? engine.turn, body.turn ?? Infinity);
    while (engine.turn < last && !engine.stopped) {
      engine.turn += 1;
      const dawn = engine.eras.find(era => era.turn === engine.turn);
      if (engine.breaks.includes(engine.turn)) engine.stopped = {kind: "turn", turn: engine.turn};
      else if (dawn && (body.era || engine.watch.eras)) engine.stopped = {kind: "era", turn: engine.turn, era: dawn.era};
      else if (engine.limit && engine.turn >= engine.limit) engine.stopped = {kind: "end", turn: engine.turn};
    }
  } else if (body.op === "jump") {
    const reached = marks.filter(turn => turn <= body.turn).pop();
    if (others !== undefined && others <= body.turn) error = `turn ${others} was played by another Civ AI`;
    else if (reached === undefined) error = "before this timeline begins"; else engine.turn = reached;
  } else if (body.op === "back") {
    if (at > 0) engine.turn = marks[at - 1]; else error = "this is where the timeline begins";
  } else if (body.op === "forward") {
    if (at < marks.length - 1) engine.turn = marks[at + 1];
    else error = others === undefined ? "nothing has been played past this turn" : `turn ${others} was played by another Civ AI`;
  } else if (body.op === "save_point") {
    engine.ids += 1;
    engine.saves.push({id: engine.ids, name: body.name || `Turn ${engine.turn}`, auto: false, turn: engine.turn, acted: 0});
  } else if (body.op === "goto_save") {
    const save = engine.saves.find(held => held.id === body.id);
    if (save) engine.turn = save.turn; else error = "no save point has that id";
  } else if (body.op === "drop_save") {
    engine.saves = engine.saves.filter(held => held.id !== body.id);
  } else if (body.op === "breakpoints") {
    // Whatever a request leaves out is cleared, as the engine does it.
    engine.breaks = body.turns || [];
    engine.watch = {categories: body.categories || [], phrases: body.phrases || [], important: !!body.important,
      every_seat: !!body.every_seat, conditions: body.conditions || [], eras: !!body.eras, nuclear: !!body.nuclear};
  } else if (body.op === "layers") {
    engine.layers = body.layers || [];
  } else if (body.op === "reveal") {
    engine.reveal = body.on === true;
  } else if (body.op === "undo") {
    if (engine.acted > 0) engine.acted -= 1; else error = "nothing has been done this turn";
  } else if (body.op === "room") {
    engine.line = body.megabytes;
  } else if (body.op === "genes") {
    // Every gene and whether it is on in the Civ AI named, or the one seated
    // (`routes::gene_switches`). The toy's pool is three genes: Jack has the
    // first on and Stock none, and a name's switches are thrown after.
    const name = body.of || engine.seat || "", at = name.search(/[+!]/);
    const base = at < 0 ? name : name.slice(0, at);
    if (!TOY_GENES_ON[base]) error = `${base} is scripted and takes no victory target or genes`;
    else {
      const on = new Set(TOY_GENES_ON[base]);
      for (const [, sign, tag] of (at < 0 ? "" : name.slice(at)).matchAll(/([+!])([^+!]*)/g)) {
        if (sign === "+") on.add(tag); else on.delete(tag);
      }
      genes = {strategy: name, on: on.size, genes: TOY_GENES.map(([tag, kind, description, rank]) =>
        ({tag, kind, on: on.has(tag), ...(description ? {description} : {}), ...(rank ? {rank} : {})}))};
    }
  } else if (body.op === "branch") {
    // A branch begins on the open turn: nothing kept past it is its own.
    engine.marks = engine.marks.filter(turn => turn <= engine.turn);
    for (const kept of [engine.by, engine.worlds])
      for (const turn of Object.keys(kept)) if (+turn > engine.turn) delete kept[turn];
  } else if (body.op === "copy") {
    Object.assign(engine, engineOf(window.parent.document.querySelectorAll("iframe"), body.from));
  } else if (body.op === "adopt") {
    Object.assign(engine, engineOf(document.querySelectorAll("iframe"), body.pane));
  }
  // The score is a count of the turns played, which the checks of what was
  // and was not played again read, and a walk leaves it alone. A toy asked
  // to keep each turn's score (`engine.scores`) has it put back by a walk,
  // as the real engine puts the whole world back: what a search reads.
  if (engine.scores && ["jump", "back", "forward", "walk", "goto_save"].includes(body.op) &&
      engine.scores[engine.turn] !== undefined) engine.score = engine.scores[engine.turn];
  const answer = engineState(error);
  if (readings !== null) answer.readings = readings;
  if (alerts !== null) answer.alerts = alerts;
  if (swan !== null) answer.black_swan = swan;
  if (foresight !== null) answer.foresight = foresight;
  if (genes !== null) answer.genes = genes;
  if (terms !== null) { answer.terms = terms; answer.killed = null; }
  // Played once for both: the twin is made a copy of what this half holds.
  if (twin !== null) {
    if (alike) Object.assign(twin, worldOf(engine));
    answer.debug.twinned = alike;
  }
  return answer;
}

// ---- the bar's script, and a half of a split
// A half starts on its host's world. The real page fetches that through the
// host's engine; here the half takes the toy engine as the host's stands.
const pane = window.parent !== window && paneOf(location.href);
const barScript = document.createElement("script");
barScript.src = "app_debugger.js";
if (!pane) document.body.appendChild(barScript);
else {
  // A half of a split has its left panel folded away, as the viewer's has.
  document.getElementById("side").style.display = "none";
  const {sent, ...world} = JSON.parse(JSON.stringify(window.parent.eval("engine")));
  Object.assign(engine, world);
  if (window.parent.eval("typeof lateScript !== 'undefined' && lateScript")) {
    // The first state is on the table before the bar's script has arrived.
    state = engineState();
    setTimeout(() => document.body.appendChild(barScript), 300);
  } else {
    barScript.onload = () => render(engineState());
    document.body.appendChild(barScript);
  }
}
</script>
</body></html>
"""


class Quiet(http.server.SimpleHTTPRequestHandler):
    #: Addresses that are the page itself, as the router serves the viewer at
    #: the simulator's own addresses (`SIMULATOR_PAGES`): Doctor Strange's,
    #: which sends it by itself, and Doctor Strange's Debugger.
    PAGES = ("/doctor-strange", "/doctor-strange-debugger")

    def do_GET(self):
        path, mark, query = self.path.partition("?")
        if path in self.PAGES:
            self.path = "/index.html" + mark + query
        return super().do_GET()

    def log_message(self, fmt, *args):
        pass


class Bar:
    """The bar on the stand-in page, driven the way a hand would drive it."""

    def __init__(self, dev: Devtools):
        self.dev = dev

    def ev(self, expression: str):
        return self.dev.evaluate(expression)

    def until(self, expression: str, why: str, seconds: float = 20.0):
        deadline = time.time() + seconds
        while time.time() < deadline:
            if self.ev(expression):
                return
            time.sleep(0.05)
        # Said without leaning on the page: a page that never loaded has no
        # engine to ask, and that is exactly when this is read.
        seen = self.ev("JSON.stringify({href: location.href, ready: document.readyState,"
                       " scripts: document.scripts.length, bar: typeof drawDebugBar,"
                       " engine: typeof engine === 'undefined' ? null : engine.sent.slice(-4),"
                       " note: (document.getElementById('dbg-note') || {}).textContent})")
        raise AssertionError(f"{why}: never true: {expression}; page {seen}; console {self.dev.console[-4:]}")

    def idle(self, expression: str, why: str):
        self.until(f"!debugBusy && !debugRunning && !autoplaying && ({expression})", why)

    def sent(self) -> list:
        # Not the line the page tells its engine to keep its turns under
        # (`debugRoomAsk`): that is told whenever the deck is drawn idle and
        # the engine does not hold it yet, between whatever a check presses.
        # Nor the game's future the one timeline reads in the background
        # while the era or nuclear breakpoint is set (`debugForesee`).
        return self.ev("engine.sent.filter(call => call.path === '/debug' && call.body.op !== 'room' && call.body.op !== 'foresee').map(call => call.body)")

    def forget(self) -> None:
        self.ev("engine.sent.length = 0, true")

    def note(self) -> str:
        return self.ev("document.getElementById('dbg-note').textContent")

    def click(self, selector: str) -> None:
        found = self.ev(f"(() => {{ const el = document.querySelector({json.dumps(selector)});"
                        " if (!el) return 'missing'; if (el.disabled) return 'disabled'; el.click(); return 'ok'; })()")
        assert found == "ok", f"{selector}: {found}"
        self.settled()

    def branch(self, name: str = "", wait: bool = True) -> None:
        """Branch: press it, and pick the Civ AI that plays the branch from the list it asks with.

        The branch is made when the Civ AI is picked. Not named here, it is
        the one the timeline has, so the two begin as one world with one Civ
        AI. `wait=False` comes back at once, with the window still held."""
        found = self.ev("(() => { const branch = document.querySelector('[data-dbg=\"split\"]');"
                        " if (!branch) return 'no Branch'; if (branch.disabled) return 'Branch is disabled';"
                        " if (debugAsk) return 'something is already asked';"
                        f" branch.click(); const name = {json.dumps(name)} || debugStrategy();"
                        " const pick = [...document.querySelectorAll('#dbg-ask [data-dbg-ask=\"seat\"]')].find(held => held.value === name);"
                        " if (!pick) return `Branch does not offer ${name}`; if (pick.disabled) return 'the pick is disabled';"
                        " pick.click(); return 'ok'; })()")
        assert found == "ok", f"Branch: {found}"
        if wait:
            self.settled()

    def settled(self) -> None:
        """One screen and two change places in one move, and the window is held until it is made.

        A press that begins one (Branch, Drop, the ✕ of a branch) is over
        when the other picture stands there and takes a press again."""
        self.until("!debugHeld && !debugMoving", "the window is let go of when the move is made")

    def drag(self, slider: str, turn: int) -> None:
        """Move a range input and let go of it: `input`, then `change`."""
        self.ev(f"(() => {{ const el = document.getElementById({json.dumps(slider)}); el.value = {turn};"
                " el.dispatchEvent(new Event('input', {bubbles: true}));"
                " el.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")

    def type_turn(self, turn: int) -> None:
        self.ev(f"(() => {{ const box = document.getElementById('dbg-turn'); box.focus(); box.value = '{turn}';"
                " box.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")

    def wheel(self, selector: str, delta: int) -> None:
        self.ev(f"(() => {{ document.querySelector({json.dumps(selector)}).dispatchEvent("
                f"new WheelEvent('wheel', {{deltaY: {delta}, bubbles: true, cancelable: true}})); return true; }})()")


LANE = '[data-dbg-lane=""]'

# Doctor Strange's box on the line of the open turn: where it stands, what
# each part of it says (a slot's unseen widest sayings are not what it says),
# and the games that are over listed beside it, None while that is put away.
TURN_BOX = """(() => { const hud = document.getElementById('strange-hud'), box = hud.querySelector('.strange-turn'), at = box.getBoundingClientRect();
  const said = name => hud.querySelector(name).textContent, list = hud.querySelector('[data-strange-ended]');
  return {at: [Math.round(at.left), Math.round(at.right), Math.round(at.top), Math.round(at.bottom)],
    says: [said('[data-strange="games"]'), said('[data-strange-games-word]'), said('.strange-times'), box.querySelector(':scope > span:not([class]):not([data-strange])').textContent,
      said('[data-strange="turn"]'), said('[data-strange="limit"]'), said('[data-strange="era"]')],
    ended: list.hidden ? null : [...list.children].map(chip => [chip.textContent, chip.dataset.strange, chip.dataset.how, chip.getAttribute('aria-pressed')])}; })()"""

# A game under the debugger opens on its one timeline. Every check but the
# one of the opening view asks for it by name, so that what a game opens on
# is that one check's to say.
ONE_TIMELINE = "?tracks=1"


def seat_the_timeline(bar: Bar, name: str) -> None:
    """Pick a Civ AI in the box's own picker, on the one timeline, and have the timeline play on with it.

    Another Civ AI than the one seated is asked about first (Switch, or
    Branch); the one already seated is nothing to ask."""
    bar.ev(f"(() => {{ const select = document.getElementById('dbg-agent'); select.value = '{name}';"
           " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    if bar.ev("!!debugAsk"):
        assert bar.ev("debugAsk.kind") == "switch", bar.ev("debugAsk")
        bar.click('#dbg-ask [data-dbg-ask="switch"]')


# Whether a select is as wide as it would be left to itself: its longest
# option, read whole without opening it.
PICKER_FITS = ("(select => { const twin = select.cloneNode(true); twin.removeAttribute('id');"
               " twin.style.cssText = 'width:auto;max-width:none;flex:none;position:absolute;visibility:hidden';"
               " select.parentNode.appendChild(twin); const need = twin.offsetWidth; twin.remove();"
               " return select.offsetWidth >= need; })")

def check_the_bar(bar: Bar) -> None:
    bar.ev("render(engineState()), true")
    assert bar.ev("!document.getElementById('debugbar').hidden"), "the bar is hidden on a played game"
    assert bar.ev("document.getElementById('dbg-turn').value") == "1"
    # The AI Debugger's seat takes orders by hand, and its map picks out what
    # is pressed; only Edge of Tomorrow's does neither.
    assert bar.ev("[window.civvisSeatHandsOff, window.civvisSeatLookOnly]") == [False, False]

    # The header box stands at the top of the window beside the left panel:
    # it begins at the panel's right side and runs to the window's right
    # edge, the panel keeps the window's whole height, and the map area
    # stands under the box.
    left, top, right, height, window = bar.ev(
        "(() => { const box = document.getElementById('debugbar').getBoundingClientRect();"
        " return [box.left, box.top, box.right, Math.ceil(box.height), document.documentElement.clientWidth]; })()")
    assert window == bar.ev("innerWidth"), "the stand-in page scrolls, and the viewer never does"
    side = bar.ev("(() => { const box = document.getElementById('side').getBoundingClientRect();"
                  " return [box.left, box.top, box.right, box.height]; })()")
    assert side == [0, 0, 200, bar.ev("innerHeight")], side
    assert (left, top, right) == (200, 0, window), (left, top, right, window)
    assert bar.ev("getComputedStyle(document.getElementById('debugbar')).position") == "fixed"
    assert bar.ev("getComputedStyle(document.body).paddingTop") == "0px"
    assert bar.ev("getComputedStyle(document.getElementById('maparea')).marginTop") == f"{height}px"
    assert bar.ev("(() => { const box = document.getElementById('maparea').getBoundingClientRect();"
                  " return [Math.round(box.left), Math.round(box.top)]; })()") == [200, height]
    # Auto-play is in the box, and the left panel's own copy is put away.
    assert bar.ev("getComputedStyle(document.getElementById('humanfooter')).display") == "none"
    # The timeline is twice the height it was. Under it the open turn stands
    # in the middle, under the middle of the timeline, with the turn buttons
    # either side of it in their order: turn 1, era start, ten back, one
    # back; one on, ten on. Auto-play (the turns, the button), layers and
    # breakpoints are at the left end in that order, before the turn buttons.
    box = ("(name => { const at = document.querySelector(name).getBoundingClientRect();"
           " return [at.left, at.top, at.right, at.bottom]; })")
    rail = bar.ev(f"{box}('{LANE} .dbg-rail')")
    deck = bar.ev(f"{box}('#debugbar .dbg-deck')")
    assert rail[3] - rail[1] >= 64 and rail[3] <= deck[1], (rail, deck)
    assert rail[0] > left and rail[2] < window, (rail, left, window)
    middle = (rail[0] + rail[2]) / 2
    turn_box = bar.ev(f"{box}('#dbg-turn')")
    assert abs((turn_box[0] + turn_box[2]) / 2 - middle) < 40, (turn_box, middle)
    order = ["#dbg-turns", "[data-dbg=autoplay]", "[data-dbg-pop=layers]", "[data-dbg-pop=breaks]",
             "[data-dbg=first]", "[data-dbg=era]", "[data-dbg=back10]", "[data-dbg=back]",
             "#dbg-turn", "[data-dbg=next]", "[data-dbg=next10]", "[data-dbg=era-next]", "[data-dbg=end]"]
    assert bar.ev("(names => { const all = [...document.querySelectorAll('#debugbar .dbg-deck *')];"
                  " const at = names.map(name => all.indexOf(document.querySelector('#debugbar .dbg-deck ' + name)));"
                  " return at.every((place, index) => place >= 0 && (index === 0 || place > at[index - 1])); })"
                  f"({json.dumps(order)})"), "the box's controls are not in their order"
    along = [bar.ev(f"{box}('#debugbar {name}')") for name in order[4:]]
    assert all(before[2] <= after[0] for before, after in zip(along, along[1:])), along
    assert along[3][2] <= middle <= along[5][0], "one back and one on are not either side of the middle"
    # The Civ AI picker is above the timeline, from where the rail begins
    # (operator, 2026-11-21: "move 1202 ffor... box ... above the timeline").
    picker = bar.ev(f"{box}('#dbg-agent')")
    assert picker[3] <= rail[1] and picker[0] >= rail[0] and picker[1] >= top, (picker, rail)
    assert bar.ev("!document.querySelector('#debugbar .dbg-deck #dbg-agent')"), "the picker is still in the deck"
    assert bar.ev("document.querySelector('#debugbar .dbg-who .dbg-field > span').textContent") == "Civ AI"
    # Branch stands under the timeline's marker, between the rail and the
    # deck, and says its name whatever room the box has (operator: "branch
    # should say \"Branch\" and should move around below where the timeline
    # \"cursor\" is. always rpesenting the option to branch").
    under = ("(() => { const pill = document.querySelector('" + LANE + " .dbg-cursor b').getBoundingClientRect();"
             " const branch = document.querySelector('#debugbar [data-dbg=split]').getBoundingClientRect();"
             " return [(pill.left + pill.right) / 2, (branch.left + branch.right) / 2, branch.top, branch.bottom, branch.width]; })()")
    pill_at, branch_at, branch_top, branch_bottom, branch_width = bar.ev(under)
    assert abs(pill_at - branch_at) < 1.5 and branch_width > 40, (pill_at, branch_at, branch_width)
    assert rail[3] <= branch_top and branch_bottom <= deck[1], (rail, branch_top, branch_bottom, deck)
    assert bar.ev("document.querySelector('#debugbar [data-dbg=split]').textContent.trim()") == "⑂Branch"
    assert bar.ev("!document.querySelector('#debugbar .dbg-deck [data-dbg=split]')"), "Branch is still in the deck"
    assert bar.ev("!document.querySelector('#debugbar [data-dbg=split] .dbg-word')"), "Branch loses its word in a tight box"
    # Branch asks nothing first: it is a button, and has no panel.
    assert bar.ev("!document.getElementById('dbg-pop-split') && !document.querySelector('[data-dbg-pop=split]')")
    # The timeline is the whole game, 250 turns when the game does not say:
    # turn 1 is named at its left end and the last turn at its right, with the
    # round turns between them on the ruler.
    assert bar.ev("(() => { const s = document.getElementById('dbg-slider'); return [s.min, s.max, s.disabled]; })()") \
        == ["1", "250", False]
    assert bar.ev("document.getElementById('dbg-slider').getBoundingClientRect().width") > rail[2] - rail[0] - 40
    assert bar.ev("document.getElementById('dbg-limit').textContent") == ""
    ends = ("(() => { const lane = document.querySelector('" + LANE + "'), flag = lane.querySelector('.dbg-flag');"
            " const start = lane.querySelector('.dbg-start'), rail = lane.querySelector('.dbg-rail').getBoundingClientRect();"
            " return [start.textContent, lane.querySelector('.dbg-finish').textContent,"
            " getComputedStyle(flag).display !== 'none', lane.querySelector('.dbg-ruler').textContent,"
            " start.getBoundingClientRect().right <= rail.left"
            " && lane.querySelector('.dbg-finish').getBoundingClientRect().left >= rail.right,"
            " lane.querySelectorAll('.dbg-finish-line').length, document.getElementById('dbg-limit').textContent]; })()")
    assert bar.ev(ends) == ["1", "250", False, "50100150200", True, 0, ""], bar.ev(ends)
    # A game that says which turn is its last has a chequered flag there: at
    # the right end of the timeline, or, when the game is played on past that
    # turn, as a line across the rail where the turn is.
    bar.ev("engine.limit = 250, render(engineState()), true")
    assert bar.ev(ends) == ["1", "250", True, "50100150200", True, 0, "/ 250"], bar.ev(ends)
    bar.ev("engine.limit = 30, render(engineState()), true")
    assert bar.ev(ends) == ["1", "30", True, "1020", True, 0, "/ 30"], bar.ev(ends)
    bar.ev("engine.limit = null, render(engineState()), true")

    # The turn box, a turn still ahead: played to, one step a request.
    bar.type_turn(6)
    bar.idle("state.turn === 6", "the turn box plays to a turn ahead")
    assert [call["op"] for call in bar.sent()] == ["step"] * 5, bar.sent()
    assert bar.note() == "Played to turn 6", bar.note()
    assert bar.ev("state.debug.turns.length") == 6
    assert bar.ev("document.querySelector('#debugbar .dbg-turnbox').dataset.played") == "Turns 1 to 6 played, every one kept"
    # The marker is on the turn that is open, and it moves right as turns open.
    marker = (f"(() => {{ const pill = document.querySelector('{LANE} .dbg-cursor b').getBoundingClientRect();"
              " return [document.querySelector('" + LANE + " .dbg-cursor b').textContent, (pill.left + pill.right) / 2]; })()")
    at_six = bar.ev(marker)
    bar.ev("engine.limit = 4, render(engineState()), true")
    assert bar.ev(ends) == ["1", "50", False, "10203040", True, 1, "/ 4"], bar.ev(ends)
    bar.ev("engine.limit = null, render(engineState()), true")

    # Letting go of the slider goes to that turn. (The regression this file
    # was written for: the handler read the slider after the bar was redrawn.)
    bar.forget()
    bar.drag("dbg-slider", 3)
    bar.idle("state.turn === 3", "letting go of the slider jumps")
    assert bar.sent() == [{"op": "jump", "turn": 3}], bar.sent()
    assert bar.ev("document.getElementById('dbg-turn').value") == "3"
    assert bar.ev(f"document.querySelector('{LANE} .dbg-cursor b').textContent") == "3"

    # The turn box, a turn already played: put back, nothing played.
    bar.forget()
    bar.type_turn(5)
    bar.idle("state.turn === 5", "the turn box jumps to a played turn")
    assert bar.sent() == [{"op": "jump", "turn": 5}], bar.sent()
    assert bar.ev("document.getElementById('dbg-slider').value") == "5"

    # Letting go of the slider on a turn still ahead plays to it from the turn
    # that is open, and while it plays the timeline shows where it is headed.
    bar.forget()
    bar.ev("engine.wait = 40, true")
    bar.drag("dbg-slider", 9)
    bar.until(f"debugRunning && debugGoal === 9 && !document.querySelector('{LANE} .dbg-goal').hidden",
              "a run to a turn shows where it is headed")
    assert bar.ev("document.getElementById('dbg-slider').disabled"), "the slider waits for the run"
    bar.ev("engine.wait = 0, true")
    bar.idle("state.turn === 9", "the slider plays to a turn ahead")
    # Turn 6 was played before: it is walked to, and the three past it played.
    assert [call["op"] for call in bar.sent()] == ["walk"] + ["step"] * 3, bar.sent()
    assert bar.note() == "Played to turn 9", bar.note()
    at_nine = bar.ev(marker)
    assert (at_six[0], at_nine[0]) == ("6", "9") and at_nine[1] > at_six[1], (at_six, at_nine)
    # Branch has moved with the marker.
    pill_at, branch_at = bar.ev(under)[:2]
    assert abs(pill_at - at_nine[1]) < 1.5 and abs(pill_at - branch_at) < 1.5, (at_nine, pill_at, branch_at)
    assert bar.ev(f"document.querySelector('{LANE} .dbg-goal').hidden"), "the goal goes with the run"

    # Under the pointer the timeline says what the turn there is, and what
    # letting go there would do.
    def hover(turn: int) -> str:
        bar.ev(f"(() => {{ const s = document.getElementById('dbg-slider'), box = s.getBoundingClientRect();"
               f" const x = box.left + 7 + ({turn} - s.min) / (s.max - s.min) * (box.width - 14);"
               " s.dispatchEvent(new PointerEvent('pointermove', {clientX: x, clientY: box.top + 4, bubbles: true}));"
               " return true; })()")
        assert bar.ev("!document.getElementById('dbg-hover').hidden"), "nothing is said under the pointer"
        return bar.ev("document.getElementById('dbg-hover').textContent")

    # A turn that was played is said with whose play opened it.
    assert hover(1) == "Turn 1", hover(1)
    assert hover(4) == "Turn 4 · Jack", hover(4)
    assert hover(9) == "Turn 9 · open now · Jack", hover(9)
    assert hover(40) == "Turn 40 · play to here", hover(40)
    bar.drag("dbg-slider", 2)
    bar.idle("state.turn === 2", "the slider goes back")
    assert hover(40) == "Turn 40 · play on from turn 2 to here", hover(40)
    bar.ev("document.getElementById('debugbar').dispatchEvent(new PointerEvent('pointerleave')), true")
    assert bar.ev("document.getElementById('dbg-hover').hidden"), "the pointer left and the words stayed"

    # The wheel over the timeline walks one played turn each way.
    bar.forget()
    bar.wheel("#dbg-slider", 100)
    bar.idle("state.turn === 3", "the wheel walks forward")
    bar.wheel(f"{LANE} .dbg-rail", -100)
    bar.idle("state.turn === 2", "the wheel walks back")
    assert [call["op"] for call in bar.sent()] == ["forward", "back"], bar.sent()

    # The turn buttons. They walk the turns already played, and past the last
    # of them the Civ AI plays on: ten on from turn 3, with turns 1 to 9
    # played, walks to turn 9 and plays four more.
    sent = lambda: [(call["op"], call.get("turn")) for call in bar.sent()]
    off = lambda name: bar.ev(f"document.querySelector('[data-dbg=\"{name}\"]').disabled")
    bar.forget()
    bar.click('[data-dbg="next"]')
    bar.idle("state.turn === 3", "next turn walks to a turn already played")
    assert sent() == [("forward", None)], sent()
    bar.forget()
    bar.click('[data-dbg="next10"]')
    bar.idle("state.turn === 13", "ten turns on walks to the last turn played and plays the rest")
    assert sent() == [("jump", 9)] + [("step", None)] * 4, sent()
    assert bar.note() == "Played to turn 13", bar.note()
    # What the box has to say stands inside the box, between the turn buttons
    # and the tools at the right, and not over the page beneath.
    said = bar.ev("(() => { const box = name => document.querySelector(name).getBoundingClientRect();"
                  " const note = box('#dbg-note'), whole = box('#debugbar'), on = box('#debugbar [data-dbg=next10]'),"
                  " tools = box('#debugbar .dbg-right .dbg-cluster');"
                  " return [note.width > 60, note.top >= whole.top && note.bottom <= whole.bottom,"
                  " note.left >= on.right, note.right <= tools.left]; })()")
    assert said == [True] * 4, said
    bar.forget()
    bar.click('[data-dbg="next"]')
    bar.idle("state.turn === 14", "next turn, past the last turn played, is one turn of the Civ AI")
    assert bar.sent() == [{"op": "step", "strategy": "jack"}], bar.sent()
    bar.forget()
    bar.click('[data-dbg="back10"]')
    bar.idle("state.turn === 4", "ten turns back")
    bar.click('[data-dbg="back"]')
    bar.idle("state.turn === 3", "one turn back")
    bar.click('[data-dbg="first"]')
    bar.idle("state.turn === 1", "Turn 1 goes to where the timeline begins")
    assert sent() == [("jump", 4), ("back", None), ("jump", 1)], sent()
    assert off("first") and off("back10") and off("back") and off("era"), "there is nothing before turn 1 to go back to"
    assert not off("next") and not off("next10")
    # Ten back from a turn nearer the start than that goes to the start.
    bar.type_turn(6)
    bar.idle("state.turn === 6", "the turn box goes to turn 6")
    bar.forget()
    bar.click('[data-dbg="back10"]')
    bar.idle("state.turn === 1", "ten back stops where the timeline begins")
    assert sent() == [("jump", 1)], sent()

    # The eras the game has been through are named on the timeline at the
    # turn each began. A name is clicked to go there, and Era Back goes back
    # to the first turn of the era that is open, then of the era before.
    eras = f"[...document.querySelectorAll('{LANE} .dbg-marks u b')].map(name => name.textContent)"
    assert bar.ev(eras) == ["Ancient"], bar.ev(eras)
    bar.ev("engine.eras.push({era: 1, name: 'classical', turn: 5}), render(engineState()), true")
    # Four turns apart, one name would lie over the other: the later keeps its
    # name and the earlier its line.
    assert bar.ev(eras) == ["Classical"], bar.ev(eras)
    places = bar.ev(f"[...document.querySelectorAll('{LANE} .dbg-marks u')].map(line => line.getBoundingClientRect().left)")
    assert places[0] < places[1] < bar.ev(marker)[1] + 400, places
    bar.forget()
    bar.click(f'{LANE} .dbg-marks u b[data-dbg-turn="5"]')
    bar.idle("state.turn === 5", "an era's name goes to the turn it began")
    # The marker is on the era's first turn now, and stands over its line.
    assert bar.ev(f"(() => {{ const pill = document.querySelector('{LANE} .dbg-cursor b').getBoundingClientRect();"
                  " const over = document.elementsFromPoint((pill.left + pill.right) / 2, (pill.top + pill.bottom) / 2);"
                  " const line = over.findIndex(found => found.matches('.dbg-marks u')),"
                  " mark = over.findIndex(found => found.matches('.dbg-cursor b'));"
                  " return getComputedStyle(document.querySelector('" + LANE + " .dbg-cursor')).zIndex === '3'"
                  " && (line < 0 || mark < 0 || mark < line); })()"), "an era's line is drawn over the marker"
    assert off("era") is False and "Ancient" in bar.ev("document.querySelector('[data-dbg=\"era\"]').title")
    bar.type_turn(9)
    bar.idle("state.turn === 9", "the turn box goes to turn 9")
    assert "turn 5" in bar.ev("document.querySelector('[data-dbg=\"era\"]').title")
    bar.forget()
    bar.click('[data-dbg="era"]')
    bar.idle("state.turn === 5", "Era Back goes to the first turn of the era that is open")
    bar.click('[data-dbg="era"]')
    bar.idle("state.turn === 1", "and from there to the first turn of the era before")
    assert sent() == [("jump", 5), ("jump", 1)], sent()
    assert off("era")
    # Era Next goes on to the first turn of the next era the turns already
    # played reach, and past the last of them the Civ AI plays until a new
    # era begins: from turn 5, it walks to the last turn played and plays the
    # three turns to the one the next era begins on.
    era_next = "document.querySelector('[data-dbg=\"era-next\"]').title"
    assert off("era-next") is False and "turn 5" in bar.ev(era_next), bar.ev(era_next)
    bar.forget()
    bar.click('[data-dbg="era-next"]')
    bar.idle("state.turn === 5", "Era Next goes to the first turn of the next era already played")
    assert sent() == [("jump", 5)], sent()
    assert "until the Medieval era begins" in bar.ev(era_next), bar.ev(era_next)
    score, last = bar.ev("[engine.score, debugTimeline().last]")
    assert last > 6, last
    bar.ev(f"engine.eraAt = {last + 3}, true")
    bar.forget()
    bar.click('[data-dbg="era-next"]')
    bar.idle(f"state.turn === {last + 3}", "Era Next walks to the last turn played and plays until a new era begins")
    assert sent() == [("jump", last)] + [("step", None)] * 3, sent()
    assert bar.note() == f"Stopped on turn {last + 3}: the Medieval era began", bar.note()
    # Play to End walks to the last turn played and plays the game out.
    last += 3
    bar.ev(f"engine.limit = {last + 4}, true")
    bar.type_turn(3)
    bar.idle("state.turn === 3", "the turn box goes to turn 3")
    assert bar.ev("document.querySelector('[data-dbg=\"end\"] .dbg-word').textContent") == "Play to End"
    bar.forget()
    bar.click('[data-dbg="end"]')
    bar.idle(f"state.turn === {last + 4}", "Play to End plays the game out")
    assert sent() == [("jump", last)] + [("step", None)] * 4, sent()
    assert bar.note() == f"The game ended on turn {last + 4}", bar.note()
    # A game in its last era has no next one.
    bar.ev(f"engine.eras.push({{era: 8, name: 'future', turn: {last + 4}}}), render(engineState()), true")
    assert off("era-next") and "the last era" in bar.ev(era_next), bar.ev(era_next)
    # Back to nine turns played and turn 2 open, for what follows.
    bar.ev(f"engine.eras.length = 1, engine.eraAt = null, engine.limit = null, engine.score = {score},"
           " engine.marks = [1, 2, 3, 4, 5, 6, 7, 8, 9], engine.turn = 2, render(engineState()), true")

    # A save point: set by name, flagged on the timeline, gone to by its flag,
    # and let go from the list. Its panel opens under its own button.
    flags = f"{LANE} .dbg-marks i[data-dbg-goto]"
    bar.forget()
    bar.click('[data-dbg-pop="saves"]')
    placed = bar.ev("(() => { const pop = document.getElementById('dbg-pop-saves').getBoundingClientRect(),"
                    " button = document.querySelector('[data-dbg-pop=\"saves\"]').getBoundingClientRect();"
                    " return [pop.left >= 0, pop.right <= innerWidth, pop.top >= button.bottom, pop.left <= button.left]; })()")
    assert placed == [True] * 4, placed
    bar.ev("document.querySelector('#dbg-pop-saves [data-dbg-field=pointname]').value = 'here', true")
    bar.click('[data-dbg="point"]')
    bar.idle("state.debug.saves.length === 1", "a save point is set")
    assert bar.sent()[-1] == {"op": "save_point", "name": "here"}, bar.sent()
    assert bar.ev("document.getElementById('dbg-point-count').textContent") == "1"
    assert bar.ev(f"document.querySelectorAll('{flags}').length") == 1
    assert hover(2) == "Turn 2 · open now · Jack · ⚑ here", hover(2)
    bar.drag("dbg-slider", 6)
    bar.idle("state.turn === 6", "the slider still jumps with a panel open")
    bar.click(flags)
    bar.idle("state.turn === 2", "a flag goes to its save point")
    assert bar.sent()[-1] == {"op": "goto_save", "id": 1}, bar.sent()
    bar.click("#dbg-point-list [data-dbg-drop]")
    bar.idle("state.debug.saves.length === 0", "a save point is let go")
    assert bar.sent()[-1] == {"op": "drop_save", "id": 1}, bar.sent()
    # Escape closes the panel.
    bar.ev("document.querySelector('#dbg-pop-saves [data-dbg-field=pointname]').dispatchEvent("
           "new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})), true")
    assert bar.ev("document.getElementById('dbg-pop-saves').hidden"), "Escape closes a panel"

    # A breakpoint on a turn ahead stands on the timeline as a mark: picked,
    # it is played to from turn 2, and the run stops because the engine said
    # so. The turns to 9 were played before and are walked: three are played.
    bar.ev("engine.breaks = [12], render(engineState()), true")
    bar.forget()
    bar.click(f'{LANE} .dbg-marks i.stop[data-dbg-turn="12"]')
    bar.idle("state.turn === 12", "a breakpoint ahead is played to")
    assert [call["op"] for call in bar.sent()] == ["walk"] + ["step"] * 3, bar.sent()
    assert bar.note() == "Stopped at turn 12", bar.note()
    bar.ev("engine.breaks = [], render(engineState()), true")

    # A long game does not keep every turn. The timeline shows which it still
    # has, and says where a turn that is gone would land.
    kept = bar.ev("engine.marks.slice()")
    bar.ev("engine.marks = [1, 4, 8, 12], render(engineState()), true")
    assert bar.ev(f"document.querySelector('{LANE}').classList.contains('dbg-thinned')")
    assert bar.ev(f"document.querySelectorAll('{LANE} .dbg-kept-turns i').length") == 4
    assert bar.ev("document.querySelector('#debugbar .dbg-turnbox').dataset.played") == "Turns 1 to 12 played, 4 kept"
    assert hover(6) == "Turn 6 · no longer kept, goes to turn 4", hover(6)
    bar.forget()
    bar.drag("dbg-slider", 6)
    bar.idle("state.turn === 4", "a turn no longer kept answers with the nearest before it")
    assert bar.note() == "Turn 6 is no longer kept. This is turn 4, the nearest before it", bar.note()
    bar.ev(f"engine.marks = {json.dumps(kept)}, engine.turn = 9, render(engineState()), true")
    assert not bar.ev(f"document.querySelector('{LANE}').classList.contains('dbg-thinned')")

    # The Civ AI that plays the seat is picked above the timeline, from what
    # the page's own picker lists, and a turn it plays carries it.
    agent = "document.getElementById('dbg-agent')"
    assert bar.ev(f"[...{agent}.options].map(option => option.value)") == ["jack", "stock"]
    assert bar.ev(f"{agent}.value") == "jack"
    # It lists them as the page does, Elo then name, and is wide enough to
    # read the longest of them whole without being opened.
    assert bar.ev(f"[...{agent}.options].map(option => option.textContent)") == ["1211 - JackOfAllTrades", "1000 - ByTheBook"]
    assert bar.ev(f"{PICKER_FITS}({agent})"), "the Civ AI picker cuts its longest listing short"

    def seat(name: str) -> None:
        seat_the_timeline(bar, name)
        assert bar.ev("document.getElementById('autoplaystrategy').value") == name

    last = bar.ev("Math.max(...state.debug.turns)")
    bar.type_turn(last)
    bar.idle(f"state.turn === {last}", "the turn box goes to the last turn played")
    seat("stock")
    bar.forget()
    bar.click('[data-dbg="next"]')
    bar.idle(f"state.turn === {last + 1}", "a turn with the Civ AI picked in the box")
    assert bar.sent() == [{"op": "step", "strategy": "stock"}], bar.sent()
    seat("jack")

    # Auto-play plays the number of turns picked, with the Civ AI picked, and
    # while it plays the button counts them and is its own Stop.
    turns = "document.getElementById('dbg-turns')"
    label = lambda: [bar.ev(f"document.getElementById('dbg-run-{part}').textContent") for part in ("sign", "word", "count")]
    # What it offers, in the operator's order, and it is set to Era from the
    # start: nothing has picked anything yet.
    assert bar.ev(f"[...{turns}.options].map(option => option.value).join()") == "1,3,5,10,20,era,100,indefinite"
    assert bar.ev(f"[...{turns}.options].map(option => option.textContent).join()") \
        == "1 turn,3 turns,5 turns,10 turns,20 turns,Era,100 turns,Indefinite"
    assert bar.ev(f"{turns}.value") == "era" and label() == ["▶▶", "Auto-play", ""], label()
    bar.ev(f"{turns}.value = '1', true")
    bar.forget()
    bar.click('[data-dbg="autoplay"]')
    bar.idle(f"state.turn === {last + 2}", "auto-play plays one turn")
    assert bar.sent() == [{"op": "step", "strategy": "jack"}], bar.sent()
    bar.ev(f"{turns}.value = '5', engine.wait = 60, true")
    bar.forget()
    bar.ev("drawn.length = 0, priced.length = 0, true")
    bar.click('[data-dbg="autoplay"]')
    bar.until("debugRunning && debugPlayed >= 2", "auto-play is under way")
    sign, word, count = label()
    assert (sign, word) == ("⏹\ufe0e", "Stop") and count.endswith("/5") and 2 <= int(count[:-2]) <= 5, label()
    assert bar.ev(f"{turns}.disabled && document.getElementById('dbg-agent').disabled"), "the picks are held while it plays"
    assert bar.ev("document.querySelector('[data-dbg=\"autoplay\"]').classList.contains('on')")
    bar.ev("engine.wait = 0, true")
    bar.idle(f"state.turn === {last + 7}", "auto-play plays the five turns picked")
    assert [call["op"] for call in bar.sent()] == ["step"] * 5, bar.sent()
    # Each turn but the last is drawn with the next already asked for: the
    # engine plays while the page draws, and never plays a turn past the count.
    assert bar.ev("drawn.join()") == "2,3,4,5,5", bar.ev("drawn.join()")
    # The policy deck is priced once, for the turn the run ended on, when
    # nothing is being played any more: not for each turn it passed through.
    assert bar.ev("priced.join()") == "false", bar.ev("priced.join()")
    assert bar.note() == f"Played to turn {last + 7}", bar.note()
    assert label() == ["▶▶", "Auto-play", ""], label()

    # Each stretch of the timeline is named by the Civ AI that played it
    # (operator, 2026-11-21: "lets label ai strats on the timeline too, to make
    # the branching more clear"): the one turn Stock played stands between
    # Jack's, every other stretch a shade darker and a line where the seat
    # changed hands. The last name has the rail ahead of it to run on over,
    # and steps past the marker that stands at the end of its stretch.
    assert bar.ev("state.debug.played_by.slice(-2)") == [
        {"from": last, "to": last + 1, "by": "stock"}, {"from": last + 1, "to": last + 7, "by": "jack"}], \
        bar.ev("state.debug.played_by")
    named = bar.ev(f"[...document.querySelectorAll('{LANE} .dbg-by s')].map(s => [s.textContent, s.className])")
    assert len(named) == bar.ev("state.debug.played_by.length") and named[-2][0] == "Stock" and named[-1][0] == "Jack", named
    assert "dbg-next" in named[-2][1] and "dbg-free" not in named[-2][1], named
    assert "dbg-next" in named[-1][1] and "dbg-free" in named[-1][1], named
    assert ("dbg-alt" in named[-2][1]) != ("dbg-alt" in named[-1][1]), named
    stands = bar.ev(
        "(() => { const s = document.getElementById('dbg-slider'), box = s.getBoundingClientRect();"
        " const x = turn => box.left + 7 + (turn - s.min) / (s.max - s.min) * (box.width - 14);"
        f" const all = document.querySelectorAll('{LANE} .dbg-by s'), stock = all[all.length - 2].getBoundingClientRect();"
        " const name = all[all.length - 1].querySelector('b').getBoundingClientRect();"
        f" const pill = document.querySelector('{LANE} .dbg-cursor b').getBoundingClientRect();"
        f" return [stock.left - x({last}), stock.right - x({last + 1}), name.left >= pill.right || name.right <= pill.left,"
        " name.width]; })()")
    assert abs(stands[0]) < 1.5 and abs(stands[1]) < 1.5, stands
    assert stands[2] and stands[3] > 20, f"the last name stands under the marker: {stands}"
    bar.ev(f"{turns}.value = '1', true")
    bar.click('[data-dbg="back"]')
    bar.idle(f"state.turn === {last + 6}", "one turn back")

    # A box with room has words on its tools; a narrow one keeps the signs,
    # and the map area still stands under whatever height the box comes to.
    # How wide "room" is depends on the type the browser has, so the two
    # windows here are far to either side of it.
    word = "getComputedStyle(document.querySelector('#debugbar .dbg-word')).display"
    tight = "document.getElementById('debugbar').classList.contains('dbg-tight')"
    under = ("getComputedStyle(document.getElementById('maparea')).marginTop ==="
             " Math.ceil(document.getElementById('debugbar').getBoundingClientRect().height) + 'px'")
    deck = "document.querySelector('#debugbar .dbg-deck').offsetHeight"

    def window_of(width: int) -> None:
        bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 900, "deviceScaleFactor": 1, "mobile": False})
        bar.until(f"document.documentElement.clientWidth === {width} && {under}", f"the box in a window {width} wide")

    window_of(3000)
    bar.until(f"!{tight}", "a box with room for the words went without them")
    assert bar.ev(word) != "none" and bar.ev(deck) < 70, (bar.ev(word), bar.ev(deck))
    window_of(520)
    bar.until(tight, "a narrow box kept the words on its tools")
    assert bar.ev(word) == "none"
    assert bar.ev(under), "the map area does not stand under a narrow box"
    # A box with no room for the tools beside the turn buttons stacks them:
    # the turn buttons first, and the tools under them.
    assert bar.ev("document.getElementById('debugbar').classList.contains('dbg-stacked')")
    assert bar.ev("document.querySelector('#debugbar .dbg-turnbox').getBoundingClientRect().bottom"
                  " <= document.querySelector('#debugbar .dbg-cluster').getBoundingClientRect().top"), \
        "the turn buttons are not over the tools in a narrow window"
    # A stacked box has no room for what it says, and says it under itself.
    bar.ev("debugSay('A word from the box'), true")
    assert bar.ev("document.getElementById('dbg-note').getBoundingClientRect().top"
                  " >= document.getElementById('debugbar').getBoundingClientRect().bottom"), "a stacked box's note is not under it"
    bar.ev("debugSay(''), true")
    assert bar.ev("getComputedStyle(document.getElementById('dbg-note')).display") == "none"
    # A phone held sideways has the width and not the height: three rows, the
    # Civ AI and the tools, the timeline, the turn buttons. Until 2026-12-25
    # its box took 295 of 390 pixels. (The left panel floats over a phone's
    # map; this stand-in's stands beside it.)
    bar.ev("window.CIVVIS_PHONE_BOX = true, document.getElementById('side').style.display = 'none', true")
    for width, height, tallest in ((844, 390, 175), (740, 360, 175), (667, 375, 210)):
        bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": height, "deviceScaleFactor": 1, "mobile": False})
        bar.until(f"innerWidth === {width} && {under} && document.getElementById('debugbar').classList.contains('dbg-low')", f"a phone {width} wide on its side")
        low = bar.ev("""(() => {
          const box = one => one.getBoundingClientRect(), bar = box(document.getElementById('debugbar'));
          const seen = [...document.querySelectorAll('#debugbar :is(.dbg-who select, .dbg-cluster button, .dbg-cluster select, .dbg-nav button, #dbg-turn)')].map(one => [one, box(one)]).filter(([, r]) => r.width);
          const row = pick => seen.filter(([one]) => one.closest(pick)).map(([, r]) => r), rail = box(document.querySelector('#debugbar .dbg-rail'));
          return {height: bar.height, shown: seen.length,
            out: seen.filter(([, r]) => r.left < bar.left || r.right > bar.right || r.bottom > bar.bottom).map(([one]) => one.outerHTML.slice(0, 60)),
            over: seen.flatMap(([a, r], i) => seen.slice(i + 1).filter(([, q]) => r.left < q.right - 1 && q.left < r.right - 1 && r.top < q.bottom - 1 && q.top < r.bottom - 1).map(([b]) => a.outerHTML.slice(0, 60) + ' on ' + b.outerHTML.slice(0, 60))),
            rows: [...row('.dbg-who'), ...row('.dbg-cluster')].every(r => r.bottom <= rail.top + 1) && row('.dbg-nav').every(r => r.top >= rail.bottom)};
        })()""")
        assert low["height"] <= tallest and low["shown"] == 21 and low["out"] == [] and low["over"] == [] and low["rows"] is True, (width, low)
        # The window a tool opens ends inside the screen.
        for tool in ("layers", "breaks", "saves"):
            bar.click(f'[data-dbg-pop="{tool}"]')
            assert bar.ev(f"!document.getElementById('dbg-pop-{tool}').hidden"), (width, tool)
            assert bar.ev(f"document.getElementById('dbg-pop-{tool}').getBoundingClientRect().bottom <= innerHeight"), (width, tool)
            bar.click(f'[data-dbg-pop="{tool}"]')
    # Held upright it is stacked as a narrow window's is, also while its
    # keyboard takes half the height.
    for height in (844, 440):
        bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": 390, "height": height, "deviceScaleFactor": 1, "mobile": False})
        bar.until(f"innerWidth === 390 && {under} && document.getElementById('debugbar').className.includes('dbg-stacked')", "a phone held upright")
        assert not bar.ev("document.getElementById('debugbar').classList.contains('dbg-low')"), height
    bar.ev("delete window.CIVVIS_PHONE_BOX, document.getElementById('side').style.display = '', true")
    bar.dev.call("Emulation.clearDeviceMetricsOverride")
    bar.until(f"document.documentElement.clientWidth === {window} && {under}", "the window is its own size again")

    # The left panel is folded away and brought back without the window
    # changing size, and the box follows the map area's left edge.
    # Its tools are fitted to each width afresh: a box that had words
    # before the panel was folded has them again when the panel is back.
    edge = "Math.round(document.getElementById('debugbar').getBoundingClientRect().left)"
    fitted = "document.getElementById('debugbar').className"
    before = bar.ev(fitted)
    bar.ev("document.getElementById('side').style.display = 'none', true")
    bar.until(f"{edge} === 0 && {under}", "the box takes the room a folded panel leaves")
    bar.ev("document.getElementById('side').style.display = '', true")
    bar.until(f"{edge} === 200 && {under}", "the box starts at the panel's right side again")
    assert bar.ev(fitted) == before, (before, bar.ev(fitted))

    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_breakpoints_and_a_run(bar: Bar) -> None:
    """Set breakpoints from the form, run to one, stop a run by hand."""
    form = "document.querySelector('#dbg-pop-breaks [data-dbg-field={}]')".format
    count = lambda: bar.ev("document.getElementById('dbg-break-count').textContent")

    def typed(field: str, text: str) -> dict:
        bar.forget()
        bar.ev(f"(() => {{ const box = {form(field)}; box.value = {json.dumps(text)};"
               " box.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
        bar.idle("true", f"the {field} field is sent")
        return bar.sent()[-1]

    # The runs here are played from the last turn played, so each turn of
    # them is a step: a run from an earlier turn walks the kept turns first
    # (`check_a_run_takes_the_turns_already_played`).
    bar.type_turn(bar.ev("Math.max(...state.debug.turns)"))
    bar.idle("state.turn === state.debug.last", "the last turn played is open")
    bar.click('[data-dbg-pop="breaks"]')
    # Turns are whole numbers, each once; anything else in the field is dropped.
    request = typed("turns", "12, 15, twelve, 12")
    assert request == {"op": "breakpoints", "turns": [12, 15], "categories": [], "phrases": [],
                       "important": False, "every_seat": False, "eras": False, "nuclear": False, "conditions": []}, request
    assert count() == "2", count()
    request = typed("phrases", "declared war, captured")
    assert request["phrases"] == ["declared war", "captured"] and request["turns"] == [12, 15], request
    assert count() == "4", count()

    # The categories on offer are the engine's; ticking one sends the lot.
    assert bar.ev("[...document.querySelectorAll('#dbg-category-list [data-dbg-category]')].map(b => b.dataset.dbgCategory)") \
        == ["War", "Wonder"]
    bar.forget()
    bar.click('#dbg-category-list [data-dbg-category="Wonder"]')
    bar.idle("state.debug.breakpoints.categories.length === 1", "a category is ticked")
    assert bar.sent()[-1]["categories"] == ["Wonder"] and bar.sent()[-1]["turns"] == [12, 15], bar.sent()
    bar.click('#dbg-pop-breaks [data-dbg-field=important]')
    bar.idle("state.debug.breakpoints.important === true", "any important event is ticked")
    assert count() == "6", count()

    # A condition is composed in the form and held by the engine; its fields
    # being changed is not a request, adding and removing it are.
    bar.forget()
    bar.ev(f"(() => {{ {form('cond-seat')}.value = '1'; {form('cond-key')}.value = 'score'; {form('cond-test')}.value = '>';"
           f" {form('cond-value')}.value = '5'; {form('cond-test')}.dispatchEvent(new Event('change', {{bubbles: true}})); return true; }})()")
    assert bar.sent() == [], bar.sent()
    bar.click('[data-dbg="cond-add"]')
    bar.idle("state.debug.breakpoints.conditions.length === 1", "a condition is added")
    assert bar.sent()[-1]["conditions"] == [{"seat": 1, "key": "score", "test": ">", "value": 5}], bar.sent()
    assert "Greece · Score > 5" in bar.ev("document.getElementById('dbg-condition-list').textContent")
    # What it can read is offered in words, most asked for first, and without
    # what never changes. The menu held "dvp", "id" and "p10 amenity city".
    assert bar.ev("debugReadsOffered(['dvp', 'id', 'odds_start', 'new_reading', 'score'])") == [
        ["score", "Score"], ["dvp", "Diplomatic Victory points"], ["new_reading", "new reading"]]
    bar.click('[data-dbg-cond-remove="0"]')
    bar.idle("state.debug.breakpoints.conditions.length === 0", "a condition is removed")

    # +10 adds the turn ten from now to the turns already there.
    turn = bar.ev("state.turn")
    bar.forget()
    bar.click('[data-dbg="break-plus"]')
    bar.idle(f"state.debug.breakpoints.turns.includes({turn + 10})", "+10 adds a turn")
    assert bar.sent()[-1]["turns"] == [12, 15, turn + 10], bar.sent()

    # Auto-play, set to Indefinite, plays until the engine says a breakpoint
    # stopped it.
    turns = "document.getElementById('dbg-turns')"
    request = typed("turns", str(turn + 3))
    assert request["turns"] == [turn + 3], request
    bar.ev(f"{turns}.value = 'indefinite', true")
    bar.forget()
    bar.click('[data-dbg="autoplay"]')
    bar.idle(f"state.turn === {turn + 3}", "auto-play stops on its breakpoint")
    assert [call["op"] for call in bar.sent()] == ["step"] * 3, bar.sent()
    assert bar.note() == f"Stopped at turn {turn + 3}", bar.note()
    assert bar.ev("document.getElementById('dbg-run-sign').textContent") == "▶▶"

    # An era breakpoint: ticked in the form, it stops auto-play on the first
    # turn of a new era, and the timeline names the era there.
    bar.forget()
    bar.click('#dbg-pop-breaks [data-dbg-field=eras]')
    bar.idle("state.debug.breakpoints.eras === true", "the era breakpoint is ticked")
    assert bar.sent()[-1]["eras"] is True and bar.sent()[-1]["turns"] == [turn + 3], bar.sent()
    held = count()
    bar.ev(f"engine.eraAt = {turn + 6}, true")
    bar.forget()
    bar.click('[data-dbg="autoplay"]')
    bar.idle(f"state.turn === {turn + 6}", "auto-play stops where the era begins")
    assert [call["op"] for call in bar.sent()] == ["step"] * 3, bar.sent()
    assert bar.note() == f"Stopped on turn {turn + 6}: the Classical era began", bar.note()
    assert bar.ev(f"[...document.querySelectorAll('{LANE} .dbg-marks u b')].map(name => name.textContent + name.dataset.dbgTurn)") \
        == ["Ancient1", f"Classical{turn + 6}"]
    bar.click('#dbg-pop-breaks [data-dbg-field=eras]')
    bar.idle("state.debug.breakpoints.eras === false", "the era breakpoint is unticked")
    assert int(count()) == int(held) - 1, (count(), held)
    bar.ev("engine.eraAt = null, true")

    # Era picked: auto-play plays until a new era begins with no breakpoint
    # ticked, and counts the turns as it goes, there being no number asked.
    era_at = int(bar.ev("state.turn")) + 4
    bar.ev(f"{turns}.value = 'era', engine.eraAt = {era_at}, true")
    bar.forget()
    bar.click('[data-dbg="autoplay"]')
    bar.idle(f"state.turn === {era_at}", "auto-play picked to an era plays until the era begins")
    assert [call["op"] for call in bar.sent()] == ["step"] * 4, bar.sent()
    assert bar.note() == f"Stopped on turn {era_at}: the Medieval era began", bar.note()
    bar.ev(f"engine.eraAt = null, {turns}.value = 'indefinite', true")

    # Clear all sends a request with nothing in it, and the count goes.
    bar.forget()
    bar.click('[data-dbg="break-clear"]')
    bar.idle("state.debug.breakpoints.turns.length === 0 && !state.debug.breakpoints.important", "the breakpoints are cleared")
    assert bar.sent() == [{"op": "breakpoints"}], bar.sent()
    assert count() == "", count()
    bar.click('[data-dbg-pop="breaks"]')

    # With nothing to stop it auto-play goes on counting, the same button is
    # its Stop, and the box says how far it got.
    bar.click('[data-dbg="autoplay"]')
    bar.until(f"debugRunning && state.turn > {era_at + 5}", "auto-play with no breakpoint keeps playing")
    assert bar.ev("document.getElementById('dbg-run-sign').textContent") == "⏹\ufe0e"
    assert bar.ev("document.getElementById('dbg-run-word').textContent") == "Stop"
    assert int(bar.ev("document.getElementById('dbg-run-count').textContent")) >= 5
    bar.click('[data-dbg="autoplay"]')
    bar.idle("true", "auto-play stops when told to")
    assert bar.note().startswith("Stopped by hand after "), bar.note()
    assert bar.ev("state.turn") < 400, "auto-play was stopped, not exhausted"
    bar.ev(f"{turns}.value = '1', true")


def check_breakpoint_lines(bar: Bar) -> None:
    """Breakpoints stand on the one timeline as red lines through it, named.

    Operator 2026-11-27: "breakpoints should add a vertical red line through
    the spot on the timeline. like a debugger. for uncretain lines, like
    future eras, we can make the line dashed. label lines with turn and/or
    era or whatever. a nuclear war breakpoint could have a dashed line too.
    actually we can just compute these out". A set turn is a solid line; the
    era and nuclear breakpoints are dashed lines at the turns the game's
    future (the engine's `foresee`) reaches them on.
    """
    lines = (f"[...document.querySelectorAll('{LANE} .dbg-marks i.stop')].map(line => "
             "[+line.dataset.dbgTurn, line.classList.contains('dbg-ahead'), line.textContent, getComputedStyle(line).borderLeftStyle])")
    field = "#dbg-pop-breaks [data-dbg-field={}]".format
    turns = "document.getElementById('dbg-turns')"
    last = int(bar.ev("state.debug.last"))
    first = int(bar.ev("state.debug.first"))
    era_now = bar.ev("debugEraName(state.debug.eras[state.debug.eras.length - 1])")
    begun = bar.ev(f"state.debug.eras.filter(era => era.turn > {first}).map(era => era.turn)")
    bar.click('[data-dbg-pop="breaks"]')

    # A turn set is a solid red line at that turn, named by it and its era.
    bar.ev(f"(() => {{ const box = document.querySelector({json.dumps(field('turns'))}); box.value = '{last + 10}';"
           " box.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    bar.idle(f"state.debug.breakpoints.turns.includes({last + 10})", "the turn breakpoint is set")
    assert bar.ev(lines) == [[last + 10, False, f"T{last + 10} · {era_now}", "solid"]], bar.ev(lines)

    # The era and nuclear breakpoints: the game's future is asked for, and
    # the era it begins and the device it sees go off are dashed lines at
    # their turns, beside the solid ones at the eras the line has begun.
    bar.ev(f"engine.futureEras = [{{turn: {last + 20}, era: 9, name: 'industrial'}}], engine.nukes = [{last + 30}], engine.seer = null, true")
    bar.forget()
    bar.click(field("eras"))
    bar.idle("state.debug.breakpoints.eras === true", "the era breakpoint is ticked")
    bar.click(field("nuclear"))
    bar.idle("state.debug.breakpoints.nuclear === true", "the nuclear breakpoint is ticked")
    assert bar.sent()[-1]["nuclear"] is True and bar.sent()[-1]["eras"] is True, bar.sent()
    assert bar.ev("document.getElementById('dbg-break-count').textContent") == "3"
    bar.until(f"!!document.querySelector('{LANE} .dbg-marks i.stop.dbg-ahead[data-dbg-turn=\"{last + 30}\"]')",
              "the nuclear war the future sees is drawn", seconds=20)
    drawn = bar.ev(lines)
    assert drawn == sorted([[turn, False, f"T{turn}", "solid"] for turn in begun] +
                           [[last + 10, False, f"T{last + 10} · {era_now}", "solid"],
                            [last + 20, True, f"Industrial ~T{last + 20}", "dashed"],
                            [last + 30, True, f"☢ ~T{last + 30}", "dashed"]]), drawn
    asked = bar.ev("engine.sent.filter(call => call.path === '/debug' && call.body.op === 'foresee').map(call => call.body)")
    assert asked and asked[0].get("anew") is True and all(call["lean"] is True and call["turns"] >= 1 for call in asked), asked
    assert all("known" in call for call in asked[1:]), asked

    # The nuclear breakpoint stops a run on the turn the device goes off.
    bar.click(field("eras"))
    bar.idle("state.debug.breakpoints.eras === false", "the era breakpoint is unticked")
    bar.ev(f"(() => {{ const box = document.querySelector({json.dumps(field('turns'))}); box.value = '';"
           " box.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    bar.idle("state.debug.breakpoints.turns.length === 0", "the turn breakpoint is cleared")
    bar.ev(f"{turns}.value = 'indefinite', true")
    bar.click('[data-dbg="autoplay"]')
    bar.idle(f"state.turn === {last + 30}", "auto-play stops where the device goes off")
    assert bar.note() == f"Stopped on turn {last + 30}: a nuclear device went off", bar.note()

    # Cleared, nothing is drawn and nothing more is asked of the future.
    bar.click('[data-dbg="break-clear"]')
    bar.idle("!state.debug.breakpoints.nuclear && !state.debug.breakpoints.eras", "the breakpoints are cleared")
    assert bar.ev(lines) == [], bar.ev(lines)
    bar.ev(f"engine.futureEras = [], engine.nukes = [], {turns}.value = '1', true")
    bar.click('[data-dbg-pop="breaks"]')


def check_layers_reveal_and_undo(bar: Bar) -> None:
    """The rest of the bar: who decides, the fog, and taking an action back."""
    sent = lambda: bar.sent()[-1]
    bar.click('[data-dbg-pop="layers"]')
    bar.click('#dbg-layer-list [data-dbg-layer="cities"]')
    bar.idle("state.debug.layers.find(layer => layer.id === 'cities').on", "a layer is switched on")
    assert sent() == {"op": "layers", "layers": ["cities"]}, sent()
    assert bar.ev("document.getElementById('dbg-layer-count').textContent") == "1"
    bar.click('[data-dbg="layers-all"]')
    bar.idle("state.debug.layers.every(layer => layer.on)", "Everything switches every layer on")
    assert sent() == {"op": "layers", "layers": ["research", "cities"]}, sent()
    bar.click('[data-dbg="assist"]')
    bar.idle("true", "the layers are applied to this turn")
    assert sent() == {"op": "assist", "strategy": "jack"}, sent()
    bar.click('[data-dbg="layers-none"]')
    bar.idle("state.debug.layers.every(layer => !layer.on)", "By hand switches every layer off")
    assert sent() == {"op": "layers", "layers": []}, sent()
    bar.click('[data-dbg-pop="layers"]')

    bar.click('[data-dbg="reveal"]')
    bar.idle("state.debug.reveal === true", "the fog is lifted")
    assert sent() == {"op": "reveal", "on": True}, sent()
    assert bar.ev("document.querySelector('[data-dbg=\"reveal\"]').classList.contains('on')")
    bar.click('[data-dbg="reveal"]')
    bar.idle("state.debug.reveal === false", "the fog is put back")
    assert sent() == {"op": "reveal", "on": False}, sent()

    # The Single player switch is the page's own: it sends the engine nothing,
    # paints the page again in the other view, and keeps the choice. Going to
    # Single player picks up a unit to order; going back puts the selection
    # and the seat's screens away.
    switch = "document.querySelector('[data-dbg=\"solo-ui\"]')"
    asked = len(bar.sent())
    assert bar.ev(f"SOLO_UI === false && !{switch}.classList.contains('on') && "
                  f"{switch}.getAttribute('aria-pressed') === 'false'"), "the debugger opens on the Debugger view"
    bar.ev("painted.length = 0, true")
    bar.click('[data-dbg="solo-ui"]')
    assert bar.ev(f"SOLO_UI === true && {switch}.classList.contains('on') && "
                  f"{switch}.getAttribute('aria-pressed') === 'true'"), "the switch is on"
    assert bar.ev("localStorage.getItem('civvis-debugger-view-v1')") == "single"
    painted = bar.ev("painted")
    assert "drawSoloHud" in painted and "advanceToNextActionUnit" in painted, painted
    assert "closeCityScreen" not in painted, painted
    bar.ev("sel = {id: 7}, selCity = {id: 1}, painted.length = 0, true")
    bar.click('[data-dbg="solo-ui"]')
    assert bar.ev(f"SOLO_UI === false && sel === null && selCity === null && !{switch}.classList.contains('on')")
    assert bar.ev("localStorage.getItem('civvis-debugger-view-v1')") == "debugger"
    painted = bar.ev("painted")
    assert "drawSoloHud" in painted and "closeCityScreen" in painted, painted
    assert "advanceToNextActionUnit" not in painted, painted
    assert len(bar.sent()) == asked, "the switch sent the engine something"

    # Undo, by its button and by the key the hand expects, and not when
    # there is nothing to take back.
    assert bar.ev("document.querySelector('[data-dbg=\"undo\"]').disabled")
    bar.ev("engine.acted = 2, render(engineState()), true")
    bar.forget()
    # The note stood on the action that is about to be taken back.
    bar.ev("debugSay('Civ AI: Move To · Settler · 2 more this turn', {x: 1, y: 1}), true")
    bar.click('[data-dbg="undo"]')
    bar.idle("state.debug.acted === 1", "the button takes back an action")
    bar.until("document.getElementById('dbg-note').textContent === 'Last action undone · 1 more can be undone'",
              "the note says an action was taken back, and no longer names it")
    bar.ev("window.dispatchEvent(new KeyboardEvent('keydown', {key: 'z', ctrlKey: true, bubbles: true})), true")
    bar.idle("state.debug.acted === 0", "Ctrl+Z takes back an action")
    bar.until("document.getElementById('dbg-note').textContent === 'Last action undone · nothing left to undo'",
              "the note says there is nothing left to take back")
    assert bar.sent() == [{"op": "undo"}] * 2, bar.sent()
    bar.ev("window.dispatchEvent(new KeyboardEvent('keydown', {key: 'z', ctrlKey: true, bubbles: true})), true")
    time.sleep(0.2)
    assert bar.sent() == [{"op": "undo"}] * 2, "Ctrl+Z with nothing to undo sends nothing"
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_stepping_a_seat(bar: Bar) -> None:
    """The round a civilization at a time, and what a turn means in the middle of one."""
    turn = bar.ev("state.turn")
    bar.forget()
    bar.click('[data-dbg="step-seat"]')
    bar.idle("state.current === 1", "the first press ends the seat's own turn")
    assert bar.note() == "Your turn ended · Greece plays next", bar.note()
    bar.click('[data-dbg="step-seat"]')
    bar.idle("state.current === 2", "the next press plays the rival")
    # Every seat is one civilization but the Barbarians, and the note agrees.
    assert bar.note() == "Greece played 2 actions · Barbarians play next", bar.note()
    bar.click('[data-dbg="step-seat"]')
    bar.idle(f"state.current === 0 && state.turn === {turn + 1}", "the last press brings the round back")
    assert bar.note() == f"Barbarians played 4 actions · turn {turn + 1} is yours", bar.note()
    assert bar.sent() == [{"op": "step_seat"}] * 3, bar.sent()

    # In the middle of a round the bar says whose turn it is for as long as
    # nothing newer is being said, an action by hand is not sent, and End
    # Turn lets the rest of the round play.
    bar.click('[data-dbg="step-seat"]')
    bar.idle("state.current === 1", "a round is in the middle")
    bar.ev("debugSay(''), true")
    assert bar.note() == "Greece plays next · ▸| steps it, 1▶ lets the round finish", bar.note()
    bar.forget()
    bar.ev("send({type: 'move'}), true")
    assert bar.note() == "Greece plays next; your turn comes back when the round finishes", bar.note()
    assert bar.sent() == [], bar.sent()
    bar.ev("send({type: 'end_turn'}), true")
    bar.idle(f"state.current === 0 && state.turn === {turn + 2}", "End Turn lets the round finish")
    assert bar.sent() == [{"op": "finish_round"}], bar.sent()
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_a_picked_civ_ai_plays_its_own_turns(bar: Bar) -> None:
    """Walked back and handed to another Civ AI, the seat goes forward by playing.

    Why this exists: on 2026-11-21 the operator walked a game back, picked
    another Civ AI and went on, and saw the turns recorded under the first
    one come back. The turn buttons, the turn box and the timeline all walk
    turns already played, and whose turns they were was not asked.
    """
    agent = "document.getElementById('dbg-agent')"
    beyond_shown = f"!document.querySelector('{LANE} .dbg-beyond').hidden"

    def seat(name: str) -> None:
        bar.forget()
        seat_the_timeline(bar, name)
        bar.idle(f"engine.seat === '{name}'", f"{name} is said to the engine when it is picked")
        # The pick is said at once, and nothing is played by saying it.
        assert bar.sent() == [{"op": "status", "strategy": name}], bar.sent()

    bar.type_turn(bar.ev("Math.max(...state.debug.turns)"))
    bar.idle("state.turn === state.debug.last && !state.debug.beyond", "the last turn played is open")
    seat("jack")
    assert bar.ev("localStorage.getItem(AUTOPLAY_STRATEGY_KEY)") == "jack", "the pick is the page's choice"
    start = bar.ev("state.turn")
    bar.ev("document.getElementById('dbg-turns').value = '5', true")
    bar.click('[data-dbg="autoplay"]')
    bar.idle(f"state.turn === {start + 5}", "Jack plays five turns")

    # Walked back under the Civ AI that played them, the turns ahead are this
    # timeline's: the turn button walks to the next one.
    bar.drag("dbg-slider", start + 1)
    bar.idle(f"state.turn === {start + 1}", "the timeline is walked back")
    assert bar.ev("[state.debug.last, state.debug.beyond]") == [start + 5, None]
    assert not bar.ev(beyond_shown)
    bar.forget()
    bar.click('[data-dbg="next"]')
    bar.idle(f"state.turn === {start + 2}", "a turn Jack played is walked to while Jack is picked")
    assert bar.sent() == [{"op": "forward"}], bar.sent()
    bar.click('[data-dbg="back"]')
    bar.idle(f"state.turn === {start + 1}", "one turn back")

    # Another Civ AI is picked there. The turns ahead are Jack's game: the
    # timeline's played part ends on the open turn, the kept turns past it
    # are drawn apart, and the box says whose they are.
    seat("stock")
    assert bar.ev("[state.debug.last, state.debug.can_forward, state.debug.beyond]") == \
        [start + 1, False, {"from": start + 2, "to": start + 5, "by": "jack"}]
    assert bar.ev(beyond_shown), "the turns another Civ AI played are not drawn on the lane"
    said = f"Stock plays on from here · turns {start + 2} to {start + 5} are by Jack"
    assert bar.note() == said, bar.note()
    words = bar.ev(f"debugTurnWords(debugLaneModels[''], {start + 3})")
    assert words == f"Turn {start + 3} · play to here, over the turns Jack played", words
    # The wheel walks played turns only, and there is none ahead to walk.
    bar.forget()
    bar.wheel(LANE, 100)
    time.sleep(0.2)
    assert bar.sent() == [] and bar.ev("state.turn") == start + 1, bar.sent()

    # Picked again before anything is played, Jack's turns are the timeline again.
    seat("jack")
    assert bar.ev("[state.debug.last, state.debug.beyond]") == [start + 5, None]
    assert not bar.ev(beyond_shown) and bar.note() == "", bar.note()
    seat("stock")

    # Every way forward now plays, with the Civ AI that is picked: the turn
    # button, ten at once, the turn box and the timeline itself.
    bar.forget()
    bar.click('[data-dbg="next"]')
    bar.idle(f"state.turn === {start + 2}", "1 on plays a turn with the Civ AI picked")
    assert bar.sent() == [{"op": "step", "strategy": "stock"}], bar.sent()
    assert bar.ev("[state.debug.last, state.debug.beyond]") == [start + 2, None], "Jack's turns are played over"
    assert not bar.ev(beyond_shown)

    def played_from(turn: int, forward, goal: int, why: str) -> None:
        """Jack plays `start` to `start + 5` again, the world is walked back, Stock is picked and `forward` is done."""
        seat("jack")
        bar.drag("dbg-slider", start)
        bar.idle(f"state.turn === {start}", "back to where Jack began")
        bar.type_turn(start + 5)
        bar.idle(f"state.turn === {start + 5}", "Jack plays its five turns again")
        assert bar.ev("Object.values(engine.by).slice(-5)") == ["jack"] * 5
        bar.drag("dbg-slider", turn)
        bar.idle(f"state.turn === {turn}", "the timeline is walked back")
        seat("stock")
        bar.forget()
        forward()
        bar.idle(f"state.turn === {goal}", why)
        sent = bar.sent()
        assert sent == [{"op": "step", "strategy": "stock"}] * (goal - turn), sent

    played_from(start + 1, lambda: bar.click('[data-dbg="next10"]'), start + 11, "10 on plays ten turns")
    played_from(start + 2, lambda: bar.type_turn(start + 4), start + 4, "the turn box plays to a turn Jack had played")
    played_from(start + 2, lambda: bar.drag("dbg-slider", start + 5), start + 5, "the timeline plays to a turn Jack had played")
    played_from(start + 1, lambda: bar.click('[data-dbg="autoplay"]'), start + 6, "Auto-play plays the turns picked")

    # The Civ AI picked before the walk back, and not after it, changes nothing:
    # the turns ahead are still another agent's.
    seat("jack")
    bar.drag("dbg-slider", start + 3)
    bar.idle(f"state.turn === {start + 3} && !!state.debug.beyond", "walked back onto turns Stock played")
    assert bar.ev("state.debug.beyond") == {"from": start + 4, "to": start + 6, "by": "stock"}
    bar.forget()
    bar.click('[data-dbg="next"]')
    bar.idle(f"state.turn === {start + 4}", "1 on plays")
    assert bar.sent() == [{"op": "step", "strategy": "jack"}], bar.sent()
    bar.ev("document.getElementById('dbg-turns').value = '1', true")


def check_a_run_takes_the_turns_already_played(bar: Bar) -> None:
    """Forward, back, forward again: the turns already played are not played again.

    Why this exists: on 2026-11-21 the operator played 50 turns on, went back
    20 and played 30 on, and the first 20 of those were played a second time
    although every one of them was kept. A run now asks the engine to walk
    to the latest kept turn on its way and plays on from there.
    """
    ops = lambda: [(call["op"], call.get("turn")) for call in bar.sent()]
    pick = lambda turns: bar.ev(f"document.getElementById('dbg-turns').value = '{turns}', true")

    def auto_play(goal: int, why: str) -> None:
        bar.forget()
        bar.click('[data-dbg="autoplay"]')
        bar.idle(f"state.turn === {goal}", why)

    bar.type_turn(bar.ev("Math.max(...state.debug.turns)"))
    bar.idle("state.turn === state.debug.last && !state.debug.beyond", "the last turn played is open")
    start = bar.ev("state.turn")
    pick(5)
    auto_play(start + 5, "five turns are played")
    assert ops() == [("step", None)] * 5 and bar.ev("state.debug.played_ahead") is None, ops()

    # Back three and five on: three of the five are kept, and two are played.
    bar.drag("dbg-slider", start + 2)
    bar.idle(f"state.turn === {start + 2}", "the timeline is walked back")
    assert bar.ev("state.debug.played_ahead") == start + 5
    score = bar.ev("engine.score")
    auto_play(start + 7, "Auto-play takes the kept turns and plays the rest")
    assert ops() == [("walk", start + 7)] + [("step", None)] * 2, ops()
    assert bar.sent()[0] == {"op": "walk", "turn": start + 7, "era": False, "strategy": "jack"}, bar.sent()
    assert bar.ev("engine.score") == score + 2, "a kept turn was played again"
    assert bar.note() == f"Played to turn {start + 7}", bar.note()

    # A run that ends on a kept turn plays nothing, and the turns past it stay.
    bar.drag("dbg-slider", start + 1)
    bar.idle(f"state.turn === {start + 1}", "the timeline is walked back")
    pick(3)
    auto_play(start + 4, "Auto-play to a kept turn goes to it")
    assert ops() == [("walk", start + 4)] and bar.ev("engine.score") == score + 2, ops()
    assert bar.note() == f"Played to turn {start + 4}", bar.note()
    assert bar.ev("[state.debug.last, state.debug.played_ahead]") == [start + 7, start + 7]

    # A breakpoint on a kept turn stops the walk there, as it stopped the run.
    bar.ev(f"engine.breaks = [{start + 5}], render(engineState()), true")
    pick(5)
    auto_play(start + 5, "the walk stops on a breakpoint's turn")
    assert ops() == [("walk", start + 9)], ops()
    assert bar.note() == f"Stopped at turn {start + 5}", bar.note()
    bar.ev("engine.breaks = [], render(engineState()), true")

    # The turn box, typed past the last turn played from an earlier one.
    bar.forget()
    bar.type_turn(start + 9)
    bar.idle(f"state.turn === {start + 9}", "the turn box takes the kept turns and plays the rest")
    assert ops() == [("walk", start + 9)] + [("step", None)] * 2, ops()
    assert bar.ev("engine.score") == score + 4, "a kept turn was played again"

    # A turn with something done in it by hand is not the turn that was
    # played: the Civ AI plays on from it, and no kept turn is taken.
    bar.drag("dbg-slider", start + 6)
    bar.idle(f"state.turn === {start + 6}", "the timeline is walked back")
    bar.ev("engine.acted = 1, render(engineState()), true")
    assert bar.ev("state.debug.played_ahead") is None
    pick(3)
    auto_play(start + 9, "Auto-play plays on from a turn that was touched")
    assert ops() == [("step", None)] * 3, ops()
    bar.ev("engine.acted = 0, render(engineState()), true")
    pick(1)


# The timeline of a split as it is drawn: whether it has branched and what the
# tag at the branch says; where each rail's sky is seen from and to, or None
# for one that is not seen; the turn each marker stands on, or None for one
# that is put away; and where on the page a turn stands. It is a tree on its
# side, so also: the top and bottom of each lane's rail (`rows`); for each
# half the branch on its way from the trunk to the half's row (`arm`: the
# place along the timeline where it is in the row, and how steeply it gets
# there), or None while there is none; and where the tag at the branch is.
TIMELINE = (
    "(() => { const lane = key => document.querySelector(`[data-dbg-lane=\"${key}\"]`);"
    " const box = held => held.getBoundingClientRect();"
    " const sky = key => { const held = lane(key).querySelector('.dbg-sky');"
    " return getComputedStyle(held).backgroundImage === 'none' ? null : [box(held).left, box(held).right]; };"
    " const marker = key => { const held = lane(key).querySelector('.dbg-cursor');"
    " return held.hidden ? null : +held.querySelector('b').textContent; };"
    " const rows = key => { const rail = box(lane(key).querySelector('.dbg-rail')); return [rail.top, rail.bottom]; };"
    " const arm = key => { const held = lane(key).querySelector('.dbg-arm'), style = getComputedStyle(held);"
    " if (style.display === 'none') return null;"
    " const rail = lane(key).querySelector('.dbg-rail');"
    " return {to: box(rail).left + rail.clientLeft + parseFloat(style.transformOrigin), slope: new DOMMatrix(style.transform).b}; };"
    " const tag = lane('').querySelector('.dbg-fork'), slider = document.getElementById('dbg-slider-a'), rail = box(slider);"
    " const at = turn => rail.left + 7 + (turn - slider.min) / (slider.max - slider.min) * (rail.width - 14);"
    " return {forked: debugBar.classList.contains('dbg-forked'), tag: tag.hidden ? null : tag.textContent,"
    " tagged: tag.hidden ? null : [box(tag).left, box(tag).top, box(tag).bottom],"
    " sky: {trunk: sky(''), a: sky('a'), b: sky('b')}, marker: {trunk: marker(''), a: marker('a'), b: marker('b')},"
    " rows: {trunk: rows(''), a: rows('a'), b: rows('b')}, arm: {a: arm('a'), b: arm('b')},"
    " rail: [box(lane('').querySelector('.dbg-rail')).left, box(lane('').querySelector('.dbg-rail')).right],"
    " at: Object.fromEntries(TURNS.map(turn => [turn, at(turn)]))}; })()")
# How far along a branch is in its own row, and how far the trunk is from it.
RUN, RISE = 32, 26


def timeline(bar: Bar, *turns: int) -> dict:
    return bar.ev(TIMELINE.replace("TURNS", json.dumps(list(turns))))


def a_tree(seen: dict, why: str) -> None:
    """The trunk is a rail in the middle, with A's row over it and B's under, and the dark between the two rows."""
    trunk, a, b = (seen["rows"][key] for key in ("trunk", "a", "b"))
    assert a[1] - a[0] == b[1] - b[0] == trunk[1] - trunk[0] > 20, (why, seen["rows"])
    assert b[0] - a[1] >= 20, (why, seen["rows"])
    assert trunk[0] + trunk[1] == a[0] + b[1] and trunk[0] - a[0] == b[0] - trunk[0] == RISE, (why, seen["rows"])


#: Whether B holds the turn given, and on every turn it holds the world A
#: holds there: the engine's word for two halves that are the same world.
SAME_WORLDS = (
    "(() => {{ const a = debugSplit.panes.a.marks, b = debugSplit.panes.b.marks; if (!a || !b) return false;"
    " const theirs = new Map(a.turns.map((turn, at) => [turn, a.worlds[at]]));"
    " return b.turns.includes({}) && b.turns.every((turn, at) => theirs.get(turn) === b.worlds[at]); }})()"
).format


def branched(bar: Bar, fork: int, a: int, b: int, why: str) -> None:
    """The timeline is a tree: one rail up to `fork`, and from there a branch for each half, up to A's row and down to B's."""
    seen = timeline(bar, fork)
    # The turn it branches on is said at the branch, unless both halves
    # stand on that very turn: then their marker is there, and says it.
    assert (seen["forked"], seen["tag"]) == (True, None if a == b == fork else f"⑂ {fork}"), (why, seen)
    a_tree(seen, why)
    joint = seen["at"][str(fork)]
    # The trunk ends on the turn the two share last. A branch leaves it there
    # for each half: where the trunk ends it stands where the trunk does, and
    # a little further along it is in the half's own row, where the half's
    # own rail begins.
    assert abs(seen["sky"]["trunk"][1] - joint) <= 1 and seen["sky"]["trunk"][0] == seen["rail"][0], (why, seen)
    for letter in "ab":
        arm, row = seen["arm"][letter], seen["rows"][letter]
        assert abs(arm["to"] - (joint + RUN)) <= 1 and abs(seen["sky"][letter][0] - arm["to"]) <= 1, (why, letter, seen)
        assert abs(row[0] + arm["slope"] * (joint - arm["to"]) - seen["rows"]["trunk"][0]) <= 1, (why, letter, seen)
        assert abs(seen["sky"][letter][1] - seen["rail"][1]) <= 1, (why, seen)
    # The turn it branches on is said between the two branches, where they
    # have parted.
    if seen["tagged"]:
        left, top, bottom = seen["tagged"]
        assert left >= joint + RUN and top >= seen["rows"]["a"][1] and bottom <= seen["rows"]["b"][0], (why, seen)
    # Two halves on one turn of the trunk have one marker, and a half that is
    # on a branch has its own.
    if a == b and a <= fork:
        assert seen["marker"] == {"trunk": a, "a": None, "b": None}, (why, seen)
    else:
        assert seen["marker"] == {"trunk": None, "a": a, "b": b}, (why, seen)


def check_the_split(bar: Bar) -> None:
    """Head to head: two halves, a Civ AI each, played to a turn and compared."""
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    # What a half was asked to play or walk. Being told which Civ AI holds its
    # seat is asked of the engine too (`status`), and is looked at by itself.
    ops = lambda letter: bar.ev(half(letter, json.dumps(
        "engine.sent.filter(call => call.path === '/debug' && call.body.op !== 'status')"
        ".map(call => [call.body.op, call.body.strategy])")))
    seated = lambda letter: bar.ev(half(letter, json.dumps(
        "engine.sent.filter(call => call.path === '/debug' && call.body.op === 'status').map(call => call.body.strategy)")))
    reported = ("debugSplit && ['a', 'b'].every(letter => debugSplit.panes[letter].turn === {} "
                "&& debugSplit.panes[letter].numbers)").format

    start = bar.ev("state.turn")
    # Branch, once a Civ AI is picked for the branch, splits the screen: side
    # by side, and locked. Head to
    # head, the two halves' numbers side by side, is open with it (operator
    # 2026-11-22: "Default the stats window open"): the strip's VS button
    # puts it away and brings it back, and the choice is kept.
    bar.branch()
    bar.until(reported(start), "both halves say where they stand")
    assert bar.ev("[debugSplit.dir, debugSplit.locked]") == ["row", True]
    versus = "[debugSplit.versus, !debugSplit.host.querySelector('[data-dbg-versus]').hidden, localStorage.getItem('civvis-debug-versus')]"
    assert bar.ev(versus) == [True, True, None], bar.ev(versus)
    bar.click('[data-dbg-split="versus"]')
    assert bar.ev(versus) == [False, False, "0"], bar.ev(versus)
    bar.click('[data-dbg-split="versus"]')
    assert bar.ev(versus) == [True, True, "1"], bar.ev(versus)
    # The strip between the halves, end to end (operator 2026-11-22: "the ai
    # debugger center should have "A=>B" and "A<-B" or something like that.
    # Should have Drop A and Drop B over Keep, as keep isnt informing the
    # user of the action of drop"): each half's name and the button that
    # drops it at that half's end, and the two copies in the middle, both
    # written A then B with the arrow the way the copy goes.
    strip = bar.ev("[...debugSplit.host.querySelectorAll('.dbg-divider [data-dbg-split]:not([data-dbg-split^=\"versus-\"]),"
                   " .dbg-divider .dbg-pane-name')].map(held => held.dataset.dbgSplit || held.dataset.dbgName)")
    assert strip == ["a", "drop-a", "copy-a", "copy-b", "view", "flip", "versus", "drop-b", "b"], strip
    # Head to head is open as a split opens, so the strip holds all of it in
    # the window: nothing it has is past its ends, and what drops a branch
    # is on the screen.
    fits = bar.ev("(() => { const strip = debugSplit.host.querySelector('.dbg-divider'), box = strip.getBoundingClientRect();"
                  " return [...strip.querySelectorAll('.dbg-pane-name, [data-dbg-split^=\"drop-\"], [data-dbg-split^=\"copy-\"]')]"
                  ".every(held => { const at = held.getBoundingClientRect(); return at.height > 0 && at.top >= box.top && at.bottom <= box.bottom"
                  " && at.bottom <= innerHeight; }); })()")
    assert fits, "the strip between the halves runs past the window"
    words = bar.ev("['drop-a', 'copy-a', 'copy-b', 'drop-b'].map(name =>"
                   " debugSplit.host.querySelector(`[data-dbg-split=\"${name}\"]`).textContent)")
    assert words == ["Drop A", "A ⇒ B", "A ⇐ B", "Drop B"], words
    assert bar.ev("debugSplit.host.textContent.includes('Keep')") is False
    # A branch that was just made is B, with the Civ AI picked for it when
    # Branch asked (`check_the_box_asks`): two screens are asked nothing.
    assert bar.ev("debugAsk") is None, bar.ev("debugAsk")

    # The host's bar stays up across the top, over the two halves, and its
    # timeline is theirs: one timeline up to the turn the split was made on,
    # and two from there, as the split opens (operator 2026-11-26: "branches
    # should split from 1 to 2... not 2 to 1"), though the two are still the
    # same world. Locked, as a split opens, the host's deck under it
    # is the one panel for both halves, and each half's own bar is put away.
    deck_shown = "getComputedStyle(document.querySelector('#debugbar .dbg-deck')).display !== 'none'"
    bar_shown = "'getComputedStyle(document.getElementById(\"debugbar\")).display !== \"none\"'"
    bar.until(f"debugBar.classList.contains('dbg-merged') && {deck_shown}", "the host's deck is the one panel of a locked split")
    bar.until("(() => { const top = document.getElementById('debugbar'), box = top.getBoundingClientRect();"
              " return !top.hidden && box.top === 0 && box.width === document.documentElement.clientWidth"
              " && Math.round(debugSplit.host.getBoundingClientRect().top) === Math.ceil(box.height); })()",
              "the split stands under the host's bar")
    shown = lambda lane: bar.ev(f"getComputedStyle(document.querySelector('[data-dbg-lane=\"{lane}\"]')).display") != "none"
    assert (shown(""), shown("a"), shown("b")) == (True, True, True)
    bar.until("debugSplit.panes.a.marks && debugSplit.panes.b.marks", "both halves say what they hold")
    branched(bar, start, start, start, "a split opens as two branches from the turn it was made on")
    # Each half's slider has the width of the window to itself, between the
    # timeline's two ends, which are named once.
    wide = bar.ev("['a', 'b'].map(letter => document.getElementById('dbg-slider-' + letter).getBoundingClientRect().width)")
    assert min(wide) > bar.ev("innerWidth") * 0.6, wide
    ends = ("(key => { const lane = document.querySelector(`[data-dbg-lane=\"${key}\"]`);"
            " return [lane.querySelector('.dbg-start'), lane.querySelector('.dbg-finish')]"
            ".map(end => end.offsetParent === null ? null : end.textContent); })")
    assert bar.ev(f"['', 'a', 'b'].map({ends})") == [["1", "250"], [None, None], [None, None]]
    # The timeline stands in the middle, between the two rows the halves'
    # sliders stand in, A's over B's (`a_tree`), and is not itself pressed:
    # a press on its top half is a press on A's slider, and one on its
    # bottom half a press on B's.
    assert bar.ev("getComputedStyle(document.querySelector('[data-dbg-lane=\"\"] .dbg-rail')).pointerEvents") == "none"
    pressed = bar.ev("(() => { const box = document.querySelector('[data-dbg-lane=\"\"] .dbg-rail').getBoundingClientRect();"
                     " const x = box.left + box.width / 2;"
                     " return [box.top + 4, box.bottom - 4].map(y => document.elementFromPoint(x, y).id); })()")
    assert pressed == ["dbg-slider-a", "dbg-slider-b"], pressed
    assert [bar.ev(half(letter, bar_shown)) for letter in "ab"] == [False, False], "a locked half shows a bar of its own"
    lanes = "['a', 'b'].map(letter => +document.getElementById('dbg-slider-' + letter).value)"
    assert bar.ev(lanes) == [start, start], bar.ev(lanes)
    assert bar.ev("[...debugSplit.host.querySelector('[data-dbg-strategy=\"b\"]').options].map(o => o.value)") \
        == ["jack", "stock"], "the pickers offer what the page's own picker lists"

    # A Civ AI of its own for B, told to the half.
    bar.ev("(() => { const select = debugSplit.host.querySelector('[data-dbg-strategy=\"b\"]'); select.value = 'stock';"
           " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    bar.until(half("b", "'debugStrategy()'") + " === 'stock'", "B is told which Civ AI plays its seat")
    assert bar.ev(half("a", "'debugStrategy()'")) == "jack"
    # The same choice stands at the end of each half's branch in the host's
    # bar, and is made there as well. A half has no picker of its own.
    head = "document.querySelector('#debugbar [data-dbg-agent=\"{}\"]')".format
    bar.until(f"{head('a')}.value === 'jack' && {head('b')}.value === 'stock'", "the lanes say which Civ AI each half seats")
    for select in (head("a"), head("b"), "debugSplit.host.querySelector('[data-dbg-strategy=\"a\"]')"):
        assert bar.ev(f"{PICKER_FITS}({select})"), f"{select} cuts its longest listing short"
    assert bar.ev(half("a", "'document.getElementById(\"dbg-agent\").offsetParent === null'")), "a half has a picker of its own"
    for name in ("stock", "jack"):
        bar.ev(f"(() => {{ const select = {head('a')}; select.value = '{name}';"
               " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
        bar.until(half("a", "'debugStrategy()'") + f" === '{name}'", f"A is seated with {name} from its lane")
        assert bar.ev(f"debugSplit.host.querySelector('[data-dbg-strategy=\"a\"]').value") == name
    # A half says the Civ AI it was given to its engine when it is given it,
    # and not first at the next step: its timeline is that agent's from then.
    bar.until(half("a", "'engine.seat'") + " === 'jack' && " + half("b", "'engine.seat'") + " === 'stock'",
              "each half's engine is told which Civ AI holds its seat")
    assert (seated("a"), seated("b")) == (["stock", "jack"], ["stock"]), (seated("a"), seated("b"))

    # Locked: A is run to the turn and B follows it turn by turn, each with
    # its own Civ AI on every step.
    def play_both_to(turn: int) -> None:
        bar.ev(f"debugSplit.host.querySelector('[data-dbg-until]').value = '{turn}', true")
        bar.click('[data-dbg-split="versus-run"]')
        bar.until(f"debugSplit.running === 0 && debugSplit.panes.a.turn === {turn} && debugSplit.panes.b.turn === {turn}"
                  f" && debugSplit.history.a.has({turn}) && debugSplit.history.b.has({turn})",
                  f"both halves are played to turn {turn}")

    play_both_to(start + 4)
    assert ops("a") == [["step", "jack"]] * 4, ops("a")
    assert ops("b") == [["step", "stock"]] * 4, ops("b")
    scores = bar.ev("[debugSplit.panes.a.numbers.score, debugSplit.panes.b.numbers.score]")
    assert scores[1] - scores[0] == 4, scores
    # The numbers are set side by side with the larger marked, and charted
    # from the turn of the split.
    score = bar.ev("[...debugSplit.host.querySelectorAll('[data-dbg-stat=\"score\"] b')].map(b => [b.textContent, b.className])")
    assert score == [[str(scores[0]), ""], [str(scores[1]), "lead"]], score
    assert bar.ev("[debugSplit.history.a.size, debugSplit.history.b.size]") == [5, 5]
    assert bar.ev("Math.min(...debugSplit.history.a.keys())") == start
    # Each slider is on its half's turn. The timeline is one up to the turn
    # of the split and branches there, each branch drawn in its half's own
    # colour.
    assert bar.ev(lanes) == [start + 4, start + 4], bar.ev(lanes)
    assert bar.ev("[debugSplit.panes.a.first, debugSplit.panes.b.last]") == [1, start + 4]
    assert bar.ev("['a', 'b'].every(letter => !document.querySelector(`[data-dbg-lane=\"${letter}\"] .dbg-own`).hidden)")
    bar.until("debugBar.classList.contains('dbg-forked')", "the timeline is branched")
    branched(bar, start, start + 4, start + 4, "two Civ AIs played from the split")
    assert bar.ev("debugSplitFork()") == {"turn": start, "forked": True, "first": {"a": 1, "b": 1},
                                          "last": {"a": start + 4, "b": start + 4}}

    # Unlocked: the host's deck goes, and each half has the tools for its own
    # world again, with neither a timeline nor a picker: the host has both.
    bar.click('[data-dbg-lock]')
    assert bar.ev("debugSplit.locked") is False
    bar.until(f"!({deck_shown})", "the host of an unlocked split shows no deck")
    for letter in "ab":
        bar.until(half(letter, bar_shown), f"{letter.upper()} has a bar of its own once unlocked")
        assert bar.ev(half(letter, "'getComputedStyle(document.querySelector(\"#debugbar .dbg-time\")).display'")) == "none"
        assert bar.ev(half(letter, "'getComputedStyle(document.querySelector(\"#debugbar .dbg-deck\")).display'")) != "none"
        assert bar.ev(half(letter, "'document.getElementById(\"dbg-agent\").offsetParent === null'")), "a half has a picker of its own"
    # Each half is run by itself.
    play_both_to(start + 6)
    assert ops("a")[4:] == [["step", "jack"]] * 2 and ops("b")[4:] == [["step", "stock"]] * 2, (ops("a"), ops("b"))

    # The same start again: both halves go back to the turn they split on,
    # each by one jump, and the button has nothing left to do there.
    back = "debugSplit.host.querySelector('[data-dbg-split=\"versus-back\"]')"
    assert bar.ev(back + ".disabled") is False and str(start) in bar.ev(back + ".title"), bar.ev(back + ".title")
    bar.click('[data-dbg-split="versus-back"]')
    bar.until(f"debugSplit.panes.a.turn === {start} && debugSplit.panes.b.turn === {start} && {back}.disabled",
              "both halves go back to the turn of the split")
    assert ops("a")[6:] == [["jump", None]] and ops("b")[6:] == [["jump", None]], (ops("a"), ops("b"))
    assert bar.ev("debugSplit.locked") is False
    # They stand on the trunk, on the one turn, and still hold the turns each
    # played: the branches stay, and the two have one marker between them.
    branched(bar, start, start, start, "both halves walked back to where the timeline branches")
    # They are played again from there, still each by itself.
    play_both_to(start + 6)
    assert ops("a")[7:] == [["step", "jack"]] * 6 and ops("b")[7:] == [["step", "stock"]] * 6, (ops("a"), ops("b"))
    assert bar.ev("[debugSplit.history.a.size, debugSplit.history.b.size]") == [7, 7]

    # Unlocked, a lane is the hand on its own half. B walks back two turns
    # along what it played and A stays where it is.
    both = "debugSplit.running === 0 && debugSplit.panes.a.turn === {} && debugSplit.panes.b.turn === {}".format
    bar.drag("dbg-slider-b", start + 4)
    bar.until(both(start + 6, start + 4), "B's lane walks B back")
    assert ops("b")[13:] == [["jump", None]] and len(ops("a")) == 13, (ops("a"), ops("b"))
    branched(bar, start, start + 6, start + 4, "each half on its own branch")
    # A turn ahead of what the half has played is played to, by its own Civ AI.
    bar.drag("dbg-slider-b", start + 8)
    bar.until(both(start + 6, start + 8), "B's lane plays B on")
    assert ops("b")[14:] == [["step", "stock"]] * 4 and len(ops("a")) == 13, (ops("a"), ops("b"))
    assert bar.ev(lanes) == [start + 6, start + 8], bar.ev(lanes)
    # The lock closes only on two halves that stand on the same turn: with B
    # two turns ahead of A it cannot be pressed, and asking does nothing.
    lock = "document.querySelector('[data-dbg-lock]')"
    assert bar.ev(f"[{lock}.disabled, {lock}.getAttribute('aria-pressed')]") == [True, "false"]
    bar.ev("debugSplitLock(true), true")
    assert bar.ev("debugSplit.locked") is False
    bar.drag("dbg-slider-b", start + 6)
    bar.until(both(start + 6, start + 6) + f" && !{lock}.disabled", "the lock is offered once both halves stand on one turn")
    bar.click('[data-dbg-lock]')
    assert bar.ev(f"[debugSplit.locked, {lock}.getAttribute('aria-pressed')]") == [True, "true"]
    # Locked, either lane moves both halves: back along what both have played,
    # and on past it with A run and B following turn by turn.
    bar.drag("dbg-slider-b", start + 2)
    bar.until(both(start + 2, start + 2), "a lane walks both halves back when they are locked")
    assert ops("a")[13:] == [["jump", None]] and ops("b")[-2:] == [["jump", None]] * 2, (ops("a"), ops("b"))
    bar.drag("dbg-slider-a", start + 10)
    bar.until(both(start + 10, start + 10), "a lane plays both halves on when they are locked")
    assert ops("a")[14:] == [["step", "jack"]] * 8, ops("a")
    assert ops("b")[-8:] == [["step", "stock"]] * 8, ops("b")
    assert bar.ev("debugSplit.until") is None, "the run is over and the lanes still show where it was headed"

    branched(bar, start, start + 10, start + 10, "both halves played on, each on its branch")
    # A ⇒ B makes B a copy of A, its line in the chart included. The two are
    # one world again, turn for turn, and still two branches from the turn of
    # the split.
    bar.click('[data-dbg-split="copy-a"]')
    bar.until("debugSplit.panes.b.numbers.score === debugSplit.panes.a.numbers.score", "B becomes a copy of A")
    assert ops("b")[-1][0] == "copy", ops("b")
    bar.until(SAME_WORLDS(start + 10), "a copy holds the worlds it was copied from")
    branched(bar, start, start + 10, start + 10, "B was made a copy of A")

    # Drop A: the split closes and the host plays on from the other half, B.
    kept = bar.ev("debugSplit.panes.b.id")
    bar.forget()
    bar.click('[data-dbg-split="drop-a"]')
    bar.until("!debugSplit", "the split closes")
    assert bar.sent() == [{"op": "adopt", "pane": kept}], bar.sent()
    assert bar.ev("state.turn") == start + 10
    assert bar.note() == "Branch A closed · B is the timeline", bar.note()
    # The half that is kept keeps its Civ AI: the seat is still that agent's,
    # the box says so, and it is the page's choice from here.
    assert bar.ev("[document.getElementById('autoplaystrategy').value, document.getElementById('dbg-agent').value,"
                  " localStorage.getItem(AUTOPLAY_STRATEGY_KEY)]") == ["stock"] * 3
    # The screen is whole again and the bar is the world's own.
    assert (shown(""), shown("a"), shown("b")) == (True, False, False)
    assert bar.ev("getComputedStyle(document.querySelector('#debugbar .dbg-deck')).display") != "none"
    bar.until("Math.round(document.getElementById('debugbar').getBoundingClientRect().left) === 200",
              "the box is beside the left panel again once the screen is whole")
    assert bar.ev("document.getElementById('dbg-slider').value") == str(start + 10)

    # A half that drew its first state before the bar's script arrived still
    # says where it stands. (It used to say nothing until something moved.)
    bar.ev("window.lateScript = true")
    bar.branch()
    bar.until(reported(start + 10), "a half whose script came late still reports")
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the second split closes")
    bar.ev("window.lateScript = false")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_the_lock(bar: Bar) -> None:
    """The lock that joins the two timelines, the one panel, and identical halves played once."""
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    # Everything a half's page asked its engine: the path, the operation, and the twin it named.
    calls = lambda letter: bar.ev(half(letter, json.dumps(
        "engine.sent.map(call => [call.path, call.body ? call.body.op : null, call.body ? call.body.twin || null : null])")))
    strategies = lambda letter: bar.ev(half(letter, json.dumps(
        "engine.sent.filter(call => call.body && call.body.op === 'step').map(call => call.body.strategy)")))

    def forget() -> None:
        for letter in "ab":
            bar.ev(half(letter, json.dumps("engine.sent.length = 0, true")))

    both = "debugSplit.panes.a.turn === {} && debugSplit.panes.b.turn === {}".format
    same_score = "debugSplit.panes.a.numbers.score === debugSplit.panes.b.numbers.score"
    deck_idle = "debugSplitDeck() && debugSplitDeck().idle"
    head = "document.querySelector('#debugbar [data-dbg-agent=\"{}\"]')".format

    def seat(letter: str, name: str) -> None:
        bar.ev(f"(() => {{ const select = {head(letter)}; select.value = '{name}';"
               " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
        bar.until(half(letter, "'debugStrategy()'") + f" === '{name}'", f"{letter.upper()} is seated with {name}")

    # The halves of a split start on the Civ AI picked in the box.
    seat_the_timeline(bar, "jack")
    bar.idle("engine.seat === 'jack'", "the Civ AI picked in the box is said to the engine")
    start = bar.ev("state.turn")
    bar.branch()
    bar.until(f"debugSplit && {both(start, start)} && debugSplit.panes.a.numbers && debugSplit.panes.b.numbers",
              "both halves say where they stand")
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy]") == ["jack", "jack"]
    a, b = bar.ev("[debugSplit.panes.a.id, debugSplit.panes.b.id]")
    bar.until(f"debugBar.classList.contains('dbg-merged') && {deck_idle}", "the one panel is up")

    # The lock joins the two halves: it stands at the root of the tree,
    # between the middles of their two rows, shut, and the two branch from
    # the turn of the split with one marker there.
    bar.until("debugSplit.panes.a.marks && debugSplit.panes.b.marks", "both halves say what they hold")
    branched(bar, start, start, start, "a split opens as two branches")
    lock = "document.querySelector('[data-dbg-lock]')"
    at = bar.ev("(() => { const middle = name => { const box = document.querySelector(name).getBoundingClientRect();"
                " return [box.width, (box.top + box.bottom) / 2, box.left]; };"
                " return [middle('[data-dbg-lock]'), middle('[data-dbg-lane=\"a\"] .dbg-rail'),"
                " middle('[data-dbg-lane=\"b\"] .dbg-rail')]; })()")
    assert at[0][0] > 0 and at[1][1] < at[0][1] < at[2][1] and at[0][2] < at[1][2], at
    assert bar.ev(f"[{lock}.disabled, {lock}.getAttribute('aria-pressed'), debugBar.classList.contains('dbg-locked'),"
                  " debugBar.classList.contains('dbg-joined')]") == [False, "true", True, True]
    assert bar.ev(f"{lock}.title").startswith("Locked: the two simulators stay on the same turn"), bar.ev(f"{lock}.title")

    # Two locked halves that are the same world, seated with the same Civ AI,
    # are played once: A is asked for both and names B as its twin, and B's
    # page only reads the world it then holds.
    bar.until(half("a", "'debugTwin'") + f" === '{b}'", "A is told who its twin is")
    forget()
    bar.click('[data-dbg="next"]')
    bar.until(f"{both(start + 1, start + 1)} && {same_score} && {deck_idle}", "the one panel plays both halves a turn")
    assert calls("a") == [["/debug", "step", b]], calls("a")
    assert calls("b") == [["/state", None, None]], calls("b")
    assert bar.ev("document.getElementById('dbg-turn').value") == str(start + 1)
    # They are one world still, on two branches.
    bar.until(SAME_WORLDS(start + 1), "B says it holds the turn its twin played")
    branched(bar, start, start + 1, start + 1, "twins were played a turn")

    # A change on the one panel that leaves the turn where it was is asked
    # once as well: a layer.
    forget()
    bar.click('[data-dbg-pop="layers"]')
    bar.until("!document.getElementById('dbg-pop-layers').hidden", "the one panel opens its own panels")
    bar.click('#dbg-pop-layers [data-dbg-layer="research"]')
    bar.until(half("b", "'state.debug.layers[0].on'") + " && debugSplitDeck().timeline.layers[0].on",
              "a layer set on the one panel is on in both halves")
    assert calls("a") == [["/debug", "layers", b]], calls("a")
    assert calls("b") == [["/state", None, None]], calls("b")
    assert bar.ev("document.getElementById('dbg-layer-count').textContent") == "1"
    bar.click('[data-dbg-pop="layers"]')

    # A Civ AI of its own in B: the two would not be asked the same thing, so
    # no twin is named, and each half plays its own turn.
    seat("b", "stock")
    bar.until(half("a", "'debugTwin'") + " === null", "A has no twin while B seats another Civ AI")
    forget()
    bar.click('[data-dbg="next"]')
    bar.until(f"{both(start + 2, start + 2)} && {deck_idle}", "the one panel plays both halves, each with its own Civ AI")
    assert calls("a") == [["/debug", "step", None]] and calls("b") == [["/debug", "step", None]], (calls("a"), calls("b"))
    assert (strategies("a"), strategies("b")) == (["jack"], ["stock"])
    assert not bar.ev(same_score), "the two halves have parted"
    # That turn is two worlds. The timeline still branches on the turn of
    # the split, and says so there.
    branched(bar, start, start + 2, start + 2, "another Civ AI played B's turn")
    hover = bar.ev("debugTurnWords(debugLaneModels.b, debugLaneModels.b.branches)")
    assert hover.endswith("A and B part here"), hover

    # The same Civ AI again, but no longer the same world: A names B, the
    # engine finds them apart, and B is asked to play its own turn.
    seat("b", "jack")
    bar.until(half("a", "'debugTwin'") + f" === '{b}'", "A is told who its twin is again")
    forget()
    bar.click('[data-dbg="next"]')
    bar.until(f"{both(start + 3, start + 3)} && {deck_idle}", "halves that have parted are both played")
    assert calls("a") == [["/debug", "step", b]] and calls("b") == [["/debug", "step", None]], (calls("a"), calls("b"))
    # What leaves the turn where it was is done in both: Reveal, and Undo.
    forget()
    bar.click('[data-dbg="reveal"]')
    bar.until(half("b", "'state.debug.reveal'") + " === true && debugSplitDeck().timeline.reveal === true",
              "Reveal on the one panel reveals both halves")
    assert calls("a") == [["/debug", "reveal", b]] and calls("b") == [["/debug", "reveal", None]], (calls("a"), calls("b"))

    # The turn box and the wheel over it walk both halves: A goes, B follows.
    bar.until(deck_idle, "the one panel is free")
    forget()
    bar.type_turn(start + 1)
    bar.until(f"{both(start + 1, start + 1)} && {deck_idle}", "the turn box walks both halves back")
    assert calls("a") == [["/debug", "jump", b]] and calls("b") == [["/debug", "jump", None]], (calls("a"), calls("b"))
    # The wheel over the timeline walks them as it walks a whole screen's:
    # back along the trunk, and on again.
    bar.wheel('[data-dbg-lane="b"] .dbg-rail input', -100)
    bar.until(f"{both(start, start)} && {deck_idle}", "the wheel over the timeline walks both halves back")
    bar.wheel('[data-dbg-lane="a"] .dbg-rail input', 100)
    bar.until(f"{both(start + 1, start + 1)} && {deck_idle}", "the wheel over the timeline walks both halves on")
    forget()
    # B's next turn was played by Stock, while B seated it, and B seats Jack
    # now. On B's lane the turns ahead are drawn apart as another Civ AI's,
    # and A's, which Jack played, are A's timeline as before.
    bar.until("debugSplit.panes.b.marks && debugSplit.panes.b.marks.beyond", "B says the turns ahead are another Civ AI's")
    assert bar.ev("[debugSplit.panes.a.marks.beyond, debugSplit.panes.b.marks.beyond]") == \
        [None, {"from": start + 2, "to": start + 3, "by": "stock"}]
    assert bar.ev("['a', 'b'].map(letter => document.querySelector(`[data-dbg-lane=\"${letter}\"] .dbg-beyond`).hidden)") \
        == [True, False]
    bar.wheel("#dbg-turn", 100)
    bar.until(f"{both(start + 2, start + 2)} && {deck_idle}", "the wheel over the turn box takes both halves on")
    # A walks to the turn it played. B does not walk to Stock's turn: it
    # plays the turn, with the Civ AI it seats now.
    assert calls("a") == [["/debug", "forward", b]] and calls("b") == [["/debug", "step", None]], (calls("a"), calls("b"))
    assert strategies("b") == ["jack"], strategies("b")
    bar.until("!debugSplit.panes.b.marks.beyond", "B has played over the turns that were another Civ AI's")
    # Auto-play on the one panel counts A's turns, and the lanes show where it
    # is headed. Set to one turn and pressed twice, it plays two.
    bar.ev("(() => { const turns = document.getElementById('dbg-turns'); turns.value = '1';"
           " turns.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    for turn in (start + 3, start + 4):
        bar.click('[data-dbg="autoplay"]')
        bar.until(f"{both(turn, turn)} && {deck_idle}", "Auto-play on the one panel plays both halves")
    assert bar.note() == f"Played to turn {start + 4}", bar.note()

    # B went back onto the trunk and played its turns again with the Civ AI A
    # seats. The toy's worlds are then A's turn for turn, and the two are
    # still two branches from the turn of the split. (They are still not
    # twins: the layers and the fog differ.)
    bar.until(SAME_WORLDS(start + 4), "halves that hold the same worlds again")
    branched(bar, start, start + 4, start + 4, "B played its turns again as A played them")
    # A -> B makes the two the same in everything, and they are played once again.
    bar.click('[data-dbg-split="copy-a"]')
    bar.until(same_score, "B becomes a copy of A")
    branched(bar, start, start + 4, start + 4, "B was made a copy of A")
    forget()
    bar.click('[data-dbg="next"]')
    bar.until(f"{both(start + 5, start + 5)} && {same_score} && {deck_idle}", "a copy is a twin")
    assert calls("a") == [["/debug", "step", b]] and calls("b") == [["/state", None, None]], (calls("a"), calls("b"))

    # Unlocked, the one panel goes and each half shows its own. A half's own
    # panel plays that half and nothing else, and names no twin.
    bar_shown = "'getComputedStyle(document.getElementById(\"debugbar\")).display !== \"none\"'"
    deck_shown = "getComputedStyle(document.querySelector('#debugbar .dbg-deck')).display !== 'none'"
    assert bar.ev(deck_shown) and [bar.ev(half(letter, bar_shown)) for letter in "ab"] == [False, False]
    bar.click('[data-dbg-lock]')
    bar.until(f"!debugSplit.locked && !({deck_shown}) && !debugBar.classList.contains('dbg-locked')",
              "the lock opens and the one panel goes")
    for letter in "ab":
        bar.until(half(letter, bar_shown), f"{letter.upper()} shows its own panel once unlocked")
    bar.until(half("a", "'debugTwin'") + " === null", "an unlocked half has no twin")
    forget()
    bar.ev(half("a", json.dumps("document.querySelector('[data-dbg=\"next\"]').click(), true")))
    bar.until(both(start + 6, start + 5), "A's own panel plays A alone")
    assert calls("a") == [["/debug", "step", None]] and calls("b") == [], (calls("a"), calls("b"))
    # A has played a turn B has not, by itself: A's branch reaches a turn
    # further, and each half's marker stands where the half does. What each
    # has played since the split is its own, in its colour.
    bar.until(f"debugSplit.panes.a.marks.turns.includes({start + 6})", "A says it holds the turn it played")
    branched(bar, start, start + 6, start + 5, "A played on alone")
    own = bar.ev("['a', 'b'].map(letter => { const band = document.querySelector(`[data-dbg-lane=\"${letter}\"] .dbg-own`);"
                 " return !band.hidden && band.getBoundingClientRect().width > 0"
                 " && getComputedStyle(band.parentNode).visibility === 'visible'; })")
    assert own == [True, True], own
    assert bar.ev("debugSplitFork()")["turn"] == start
    # Apart, the lock cannot close; B changes a layer of its own meanwhile.
    assert bar.ev(f"[{lock}.disabled, {lock}.getAttribute('aria-pressed')]") == [True, "false"]
    assert "same turn" in bar.ev(f"{lock}.title"), bar.ev(f"{lock}.title")
    bar.ev(half("b", json.dumps("document.querySelector('[data-dbg-pop=\"layers\"]').click(), true")))
    bar.ev(half("b", json.dumps("document.querySelector('#dbg-pop-layers [data-dbg-layer=\"cities\"]').click(), true")))
    bar.until(half("b", "'state.debug.layers[1].on'"), "B switches a layer on by itself")
    bar.ev(half("b", json.dumps("document.querySelector('[data-dbg=\"next\"]').click(), true")))
    bar.until(f"{both(start + 6, start + 6)} && !{lock}.disabled", "the lock is offered on the same turn")
    # B played the same turn by itself, with the same Civ AI, and holds the
    # world A does, on its own branch.
    bar.until(SAME_WORLDS(start + 6), "B says it holds the turn it played")
    branched(bar, start, start + 6, start + 6, "each half played the same turn by itself")
    # Locked again, B is made the same in what the one panel shows: A's layers.
    forget()
    bar.click('[data-dbg-lock]')
    bar.until(f"debugSplit.locked && debugBar.classList.contains('dbg-merged') && {deck_idle}", "the one panel is back")
    bar.until(half("b", "'state.debug.layers.map(layer => layer.on).join()'") + " === 'true,false'",
              "B takes A's layers when the two are locked")
    assert calls("a") == [] and calls("b") == [["/debug", "layers", None]], (calls("a"), calls("b"))
    assert [bar.ev(half(letter, bar_shown)) for letter in "ab"] == [False, False]

    # The timeline shows what stands on each half's: its breakpoint turns and
    # its save points. A half's own timeline is put away in a split, so the
    # host's is the only place to see them, and a mark is its half's own to
    # go to. Locked, the other half is brought along. Past the turn of the
    # split a mark both halves hold stands on each branch, in its own row
    # (what both hold on the trunk is said once there).
    mark = "document.querySelector('#debugbar [data-dbg-lane=\"{}\"] .dbg-marks {}')".format
    stop = f'i.stop[data-dbg-turn="{start + 16}"]'
    flag = lambda name: f'i[title^="{name}:"]'

    def point(name: str) -> None:
        bar.ev(f"document.querySelector('#dbg-pop-saves [data-dbg-field=pointname]').value = '{name}', true")
        bar.click('[data-dbg="point"]')
        bar.until(f"{mark('a', flag(name))} && {mark('b', flag(name))} && debugSplit.panes.b.marks.flags.some("
                  f"point => point.name === '{name}') && {deck_idle}",
                  f"the save point {name}, set on the one panel, is both halves' and stands on each branch")

    point("fork")
    bar.click('[data-dbg="break-plus"]')
    bar.until(f"{mark('a', stop)} && {mark('b', stop)} && debugSplit.panes.a.marks.stops.includes({start + 16})"
              f" && {deck_idle}", "a breakpoint turn is both halves' and stands on each branch")
    assert "play to it" in bar.ev(f"{mark('b', stop)}.title"), bar.ev(f"{mark('b', stop)}.title")
    bar.ev(f"{mark('b', stop)}.click(), true")
    bar.until(f"{both(start + 16, start + 16)} && {deck_idle}", "a breakpoint clicked on the timeline is played to by both halves")
    branched(bar, start, start + 16, start + 16, "both halves were played to the breakpoint as one")
    # A save point and a breakpoint on the same turn stand at the two edges
    # of a branch, the save point over the breakpoint, as on a whole screen's.
    point("there")
    for letter in "ab":
        apart = bar.ev(f"(() => {{ const box = held => held.getBoundingClientRect(), pin = box({mark(letter, flag('there'))}),"
                       f" dot = box({mark(letter, stop)}), sky = box(document.querySelector('[data-dbg-lane=\"{letter}\"] .dbg-sky'));"
                       " return [pin.bottom, dot.top, Math.abs(pin.left - dot.left), sky.top - pin.top, dot.bottom - sky.bottom]; })()")
        assert apart[0] <= apart[1] and apart[2] < 1 and 0 < apart[3] < 6 and 0 < apart[4] < 6, (letter, apart)
    forget()
    bar.ev(f"{mark('a', flag('fork'))}.click(), true")
    bar.until(f"{both(start + 6, start + 6)} && {deck_idle}", "a save point clicked on A's lane takes both halves to it")
    assert calls("a")[0][:2] == ["/debug", "goto_save"], calls("a")
    # Unlocked, a lane's marks are that half's alone, and so is going to one.
    bar.click('[data-dbg-lock]')
    bar.until("!debugSplit.locked", "the lock opens")
    bar.until(half("b", bar_shown), "B shows its own panel again")
    bar.ev(half("b", json.dumps("document.querySelector('[data-dbg=\"next\"]').click(), true")))
    bar.until(both(start + 6, start + 7), "B walks on alone")
    bar.ev(half("b", json.dumps("document.querySelector('[data-dbg=\"break-plus\"]').click(), true")))
    own = f'i.stop[data-dbg-turn="{start + 17}"]'
    bar.until(f"{mark('b', own)} && !{mark('a', own)}", "a breakpoint B sets by itself stands on B's lane alone")
    # Unlocked, each half's marks stand in its own row, the ones both hold
    # too: each is its own half's to go to.
    assert bar.ev(f"!!{mark('a', stop)} && !!{mark('b', stop)} && !!{mark('a', flag('fork'))} && !!{mark('b', flag('fork'))}")
    # The save point both hold stands on each branch, A's over B's, and
    # either is pressed.
    apart = bar.ev(f"(() => {{ const box = held => held.getBoundingClientRect(), a = {mark('a', flag('fork'))}, b = {mark('b', flag('fork'))};"
                   " const hit = held => document.elementFromPoint((box(held).left + box(held).right) / 2, (box(held).top + box(held).bottom) / 2);"
                   " return [box(b).top > box(a).bottom, hit(a) === a, hit(b) === b]; })()")
    assert apart == [True, True, True], apart
    # A half's marker stays in the half's own row, A's over the trunk and
    # B's under it.
    pins = bar.ev("['a', 'b'].map(letter => { const cursor = document.querySelector(`[data-dbg-lane=\"${letter}\"] .dbg-cursor`);"
                  " const pill = cursor.querySelector('b').getBoundingClientRect(), row = cursor.closest('.dbg-rail').getBoundingClientRect();"
                  " return [+cursor.querySelector('b').textContent, pill.top >= row.top - 2 && pill.bottom <= row.bottom + 2]; })")
    assert pins == [[start + 6, True], [start + 7, True]], pins
    forget()
    bar.ev(f"{mark('b', flag('fork'))}.click(), true")
    bar.until(both(start + 6, start + 6), "a save point clicked on B's lane takes B alone to it")
    bar.until(half("b", "'!debugBusy'"), "B is done")
    assert calls("a") == [] and calls("b") == [["/debug", "goto_save", None]], (calls("a"), calls("b"))

    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the split closes")
    assert bar.ev(deck_shown) and not bar.ev("debugBar.classList.contains('dbg-merged')")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_a_branch_forks_the_timeline(bar: Bar) -> None:
    """Branch under the marker, a fork on the turn branched on, an ✕ on each branch, and whose play each stretch was.

    Operator, 2026-11-21: "each branch should have an X on the left side.
    collapsing a branch should reduce the tree appropriately. a branch should
    fork the tree appropriate (1 timeline into 2 at the branch). if the
    initial is deleted though, the branchbecomes the main tree, transitioning
    from one ai strat to another. lets label ai strats on the timeline too".
    And 2026-11-22: "lets label the branches themselves", "move x deletes
    over to the right side please, right after each closable timeline ends".
    """
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    ops = lambda letter: bar.ev(half(letter, json.dumps(
        "engine.sent.filter(call => call.path === '/debug' && call.body.op !== 'status').map(call => call.body.op)")))
    both = "debugSplit.panes.a.turn === {} && debugSplit.panes.b.turn === {}".format
    deck_idle = "!!debugSplitDeck() && debugSplitDeck().idle && !debugSplit.busy"
    said = "debugSplit.panes.a.marks && debugSplit.panes.b.marks"
    names = lambda lane: bar.ev(f"[...document.querySelectorAll('[data-dbg-lane=\"{lane}\"] .dbg-deco .dbg-by s')].map(s => s.textContent)")
    shown = lambda name: bar.ev(f"document.querySelector({json.dumps(name)}).offsetParent !== null")

    # Jack plays six turns past the last one played, and the world is walked
    # four of them back: that is where the timeline is branched.
    seat_the_timeline(bar, "jack")
    bar.idle("engine.seat === 'jack'", "Jack holds the seat")
    # Nothing an earlier check left behind stops the run.
    bar.ev("debugOp({op: 'breakpoints'}), true")
    bar.idle("state.debug.breakpoints.turns.length === 0", "the breakpoints are cleared")
    bar.type_turn(bar.ev("Math.max(state.debug.last, state.turn)"))
    bar.idle("state.turn === Math.max(state.debug.last, state.turn)", "the world stands on the last turn played")
    end = bar.ev("state.turn") + 6
    bar.drag("dbg-slider", end)
    bar.idle(f"state.turn === {end}", "six turns are played on")
    back = end - 4
    bar.drag("dbg-slider", back)
    bar.idle(f"state.turn === {back} && state.debug.last === {end}", "the world is walked four turns back")
    assert shown("#debugbar [data-dbg=split]") and shown("#debugbar .dbg-who")
    bar.branch()
    bar.until(f"debugSplit && {both(back, back)} && {said} && {deck_idle}", "both branches say where they stand")
    # Two branches are the most there are: a split has no Branch, and each
    # branch's Civ AI is picked at the end of its branch.
    assert not shown("#debugbar [data-dbg=split]") and not shown("#debugbar .dbg-who")

    # A is the timeline as it was and keeps the turns it holds past the open
    # one. B is the branch: it is told that it begins here, and holds none.
    bar.until(f"Math.max(...debugSplit.panes.b.marks.turns) === {back} && debugBar.classList.contains('dbg-forked')",
              "the branch holds nothing past the turn it was made on")
    assert (ops("a"), ops("b")) == ([], ["branch"]), (ops("a"), ops("b"))
    # So the timeline forks there at once: one rail up to that turn, A's from
    # it with the turns A holds on it, and B's from it with nothing on it yet.
    branched(bar, back, back, back, "a branch made behind the last turn played")
    assert bar.ev("debugSplitFork()") == {"turn": back, "forked": True, "first": {"a": 1, "b": 1},
                                          "last": {"a": end, "b": back}}
    own = ("['a', 'b'].map(letter => { const band = document.querySelector(`[data-dbg-lane=\"${letter}\"] .dbg-own`);"
           " return !band.hidden && band.getBoundingClientRect().width > 0; })")
    assert bar.ev(own) == [True, False], bar.ev(own)
    # The timeline is a tree on its side (operator, 2026-11-22: "the branching
    # should form more of a distinct y shape. or like 4 or h like (the one can
    # be between the 2). but more of a tree like timeline please"). `branched`
    # has looked at its shape: the trunk in the middle, and from the fork a
    # branch up to A's row and down to B's. What is drawn on a half's rail is
    # drawn over again on its branch's way there, all but the words: the
    # turns A holds past the fork are on A's, and B's has none.
    bent = bar.ev("['a', 'b'].map(letter => { const arm = document.querySelector(`[data-dbg-lane=\"${letter}\"] .dbg-arm`);"
                  " const band = arm.querySelector('.dbg-bent .dbg-own');"
                  " return [!!band && !band.hidden, arm.querySelectorAll('b').length,"
                  " getComputedStyle(arm).clipPath.startsWith('polygon('), getComputedStyle(arm).pointerEvents]; })")
    assert bent == [[True, 0, True, "none"], [False, 0, True, "none"]], bent
    # A press on a branch is a press on that half's slider.
    pressed = bar.ev("['a', 'b'].map(letter => { const box = document.querySelector(`[data-dbg-lane=\"${letter}\"] .dbg-rail`)"
                     ".getBoundingClientRect(); return document.elementFromPoint(box.right - 40, (box.top + box.bottom) / 2).id; })")
    assert pressed == ["dbg-slider-a", "dbg-slider-b"], pressed
    # The turns are numbered once for the whole tree, beside its rails: over
    # the trunk up to the turn it forks on, and between the two branches
    # from there.
    numbers = bar.ev("(() => { const box = held => held.getBoundingClientRect();"
                     " const rail = key => box(document.querySelector(`[data-dbg-lane=\"${key}\"] .dbg-rail`));"
                     " return {inside: [...document.querySelectorAll('#debugbar .dbg-ruler b')].filter(held => held.offsetParent !== null).length,"
                     " axis: [...document.querySelectorAll('#debugbar .dbg-axis b')].map(held => [+held.textContent, box(held).top, box(held).bottom]),"
                     " trunk: rail('').top, a: rail('a').bottom, b: rail('b').top}; })()")
    assert numbers["inside"] == 0 and len(numbers["axis"]) >= 3, numbers
    for turn, top, bottom in numbers["axis"]:
        assert turn % 50 == 0, numbers
        assert bottom <= numbers["trunk"] if turn <= back else numbers["a"] <= top and bottom <= numbers["b"], (back, turn, numbers)
    # Who played what is named where it stands: on the trunk, and on A's
    # branch. A branch is named on itself, its letter before the name on its
    # first stretch, and B's, which nothing has been played on yet, by the
    # Civ AI seated in it: the one that will play it.
    assert names("")[-1] == "Jack" and names("a") == ["A · Jack"] and names("b") == ["B · Jack"], (names(""), names("a"), names("b"))
    # A branch's name stands on the branch: in its own row, past where the
    # branch has reached it.
    for letter in "ab":
        name, rail, at = bar.ev(
            f"(() => {{ const lane = document.querySelector('[data-dbg-lane=\"{letter}\"]');"
            " const box = held => { const b = held.getBoundingClientRect(); return [b.left, b.right, b.top, b.bottom]; };"
            " const slider = lane.querySelector('input').getBoundingClientRect();"
            f" return [box(lane.querySelector('.dbg-deco .dbg-by b')), box(lane.querySelector('.dbg-rail')),"
            f" slider.left + 7 + ({back} - 1) / (+lane.querySelector('input').max - 1) * (slider.width - 14)]; }})()")
        assert name[1] - name[0] > 20 and name[0] >= at + RUN - 1 and rail[2] <= name[2] and name[3] <= rail[3], (letter, name, rail, at)

    # The tree grows from the left, one timeline into two (operator,
    # 2026-11-26: "branches should split from 1 to 2... not 2 to 1"): the
    # lock and the game's first turn at the root of the trunk, and nothing of
    # either branch left of it. Each branch ends in what is its own: past its
    # rail, its letter, its picker and its ✕, and then the game's last turn,
    # which is said once for the tree.
    root = bar.ev("['[data-dbg-lock]', '[data-dbg-lane=\"\"] .dbg-start', '[data-dbg-lane=\"\"] .dbg-rail'].map(name => {"
                  " const box = document.querySelector('#debugbar ' + name).getBoundingClientRect(); return [box.left, box.right]; })")
    assert root[0][1] <= root[1][0] and root[1][1] <= root[2][0], root
    for letter in "ab":
        places = bar.ev(
            f"['[data-dbg-close=\"{letter}\"]', '[data-dbg-lane=\"{letter}\"] .dbg-lane-name', '[data-dbg-agent=\"{letter}\"]',"
            f" '[data-dbg-lane=\"{letter}\"] .dbg-rail', '{LANE} .dbg-finish'].map(name => {{"
            " const box = document.querySelector('#debugbar ' + name).getBoundingClientRect();"
            " return [box.left, box.right, box.top, box.bottom]; })")
        cross, name, picker, rail, finish = places
        assert root[2][0] <= rail[0] and rail[1] <= name[0] and name[1] <= picker[0] and picker[1] <= cross[0], (letter, places)
        assert cross[1] > cross[0] and cross[0] - picker[1] <= 12 and cross[1] <= finish[0], (letter, places)
        assert rail[2] <= (cross[2] + cross[3]) / 2 <= rail[3] and rail[2] <= (picker[2] + picker[3]) / 2 <= rail[3], (letter, places)
        assert bar.ev(f"document.querySelector('[data-dbg-close=\"{letter}\"]').textContent") == "✕"
    # In the page as it is written they follow their rail too, so the keys
    # reach them where the eye finds them.
    order = bar.ev("['a', 'b'].map(letter => [...document.querySelector(`[data-dbg-lane=\"${letter}\"]`).children]"
                   ".map(held => held.className.split(' ')[0]))")
    assert order == [["dbg-start", "dbg-rail", "dbg-lane-name", "dbg-agent", "dbg-close", "dbg-finish"]] * 2, order
    assert bar.ev("[...document.querySelector('#debugbar .dbg-time').children].map(held => held.className.split(' ')[0])") \
        == ["dbg-who", "dbg-tie", "dbg-lane", "dbg-lane", "dbg-lane"]

    # Locked, one turn on: A walks to the turn it holds, and B, which holds
    # none, plays it. Jack plays B's seat too, so the toy's two worlds are the
    # same on that turn, and the fork stays where the branch was made.
    bar.click('[data-dbg="next"]')
    bar.until(f"{both(back + 1, back + 1)} && {deck_idle} && {SAME_WORLDS(back + 1)}", "both branches go one turn on")
    assert (ops("a"), ops("b")) == (["forward"], ["branch", "step"]), (ops("a"), ops("b"))
    branched(bar, back, back + 1, back + 1, "the branch played the turn the timeline holds, the same way")

    # Another Civ AI in the branch, and one more turn: two worlds from there.
    bar.ev("(() => { const select = document.querySelector('#debugbar [data-dbg-agent=\"b\"]'); select.value = 'stock';"
           " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    bar.until(half("b", "'engine.seat'") + f" === 'stock' && {deck_idle}", "Stock holds the branch's seat")
    bar.click('[data-dbg="next"]')
    bar.until(f"{both(back + 2, back + 2)} && {deck_idle} && debugSplit.panes.b.marks.turns.includes({back + 2})",
              "both branches go another turn on")
    assert (ops("a"), ops("b")) == (["forward"] * 2, ["branch", "step", "step"]), (ops("a"), ops("b"))
    branched(bar, back, back + 2, back + 2, "another Civ AI played the branch's turn")
    # B's branch is Jack's for the turn it played as A did, and Stock's after.
    # That one turn is all on the branch's way to its row, where no word is
    # drawn: it is named nowhere, and the branch's letter goes on the first
    # stretch in its row.
    assert names("a") == ["A · Jack"] and names("b") == ["", "B · Stock"], (names("a"), names("b"))
    words = bar.ev(f"debugTurnWords(debugLaneModels.b, {back + 2})")
    assert words == f"B · turn {back + 2} · open now · Stock", words
    # A name on a branch does not stand under the branch's marker.
    clear = bar.ev("['a', 'b'].map(letter => { const lane = document.querySelector(`[data-dbg-lane=\"${letter}\"]`);"
                   " const name = lane.querySelector('.dbg-by b').getBoundingClientRect();"
                   " const pill = lane.querySelector('.dbg-cursor b').getBoundingClientRect();"
                   " return name.width > 20 && (name.left >= pill.right || name.right <= pill.left); })")
    assert clear == [True, True], clear

    # The ✕ on A closes the timeline as it was, and the branch is the
    # timeline: Jack's turns up to the fork, and Stock's from it.
    kept = bar.ev("debugSplit.panes.b.id")
    bar.forget()
    bar.click('[data-dbg-close="a"]')
    bar.until("!debugSplit", "the ✕ on A closes the split")
    assert bar.sent() == [{"op": "adopt", "pane": kept}], bar.sent()
    assert bar.note() == "Branch A closed · B is the timeline", bar.note()
    assert bar.ev("[state.turn, state.debug.last]") == [back + 2, back + 2]
    assert bar.ev("state.debug.played_by.slice(-1)") == [{"from": back + 1, "to": back + 2, "by": "stock"}]
    assert bar.ev("state.debug.played_by.slice(-2)[0].by") == "jack" and bar.ev("state.debug.played_by.slice(-2)[0].to") == back + 1
    assert names("")[-2:] == ["Jack", "Stock"], names("")
    assert bar.ev("document.getElementById('dbg-agent').value") == "stock"
    assert shown("#debugbar [data-dbg=split]") and shown("#debugbar .dbg-who")

    # Branched on the last turn played, there is nothing to leave with A: the
    # branch is asked nothing, and the timeline branches there at once.
    bar.branch()
    bar.until(f"debugSplit && {both(back + 2, back + 2)} && {said} && {deck_idle}", "a second branch opens")
    assert (ops("a"), ops("b")) == ([], []), (ops("a"), ops("b"))
    branched(bar, back + 2, back + 2, back + 2, "a branch made on the last turn played")
    # Played on, the two are told of each turn one after the other, so one is
    # a turn ahead for a moment every turn. The timeline stays branched
    # throughout: every change of it is counted here.
    bar.ev("(() => { window.flips = 0; let was = debugBar.classList.contains('dbg-forked');"
           " new MutationObserver(() => { const now = debugBar.classList.contains('dbg-forked');"
           " if (now !== was) { was = now; window.flips += 1; } }).observe(debugBar, {attributes: true, attributeFilter: ['class']});"
           " return true; })()")
    for turn in (back + 3, back + 4):
        bar.click('[data-dbg="next"]')
        bar.until(f"{both(turn, turn)} && {deck_idle} && debugSplit.panes.b.marks.turns.includes({turn})",
                  "both branches are played on as one")
    branched(bar, back + 2, back + 4, back + 4, "two branches played the same way")
    assert bar.ev("window.flips") == 0, "the timeline went back to one for a moment while two branches were played as one"
    # The ✕ on B closes the branch, and A is the timeline as it was.
    kept = bar.ev("debugSplit.panes.a.id")
    bar.forget()
    bar.click('[data-dbg-close="b"]')
    bar.until("!debugSplit", "the ✕ on B closes the split")
    assert bar.sent() == [{"op": "adopt", "pane": kept}], bar.sent()
    assert bar.note() == "Branch B closed · A is the timeline", bar.note()
    assert bar.ev("[state.turn, state.debug.last]") == [back + 4, back + 4]
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_the_box_asks(bar: Bar) -> None:
    """What the box asks: Switch or Branch for another Civ AI on the one timeline, and which Civ AI plays the branch Branch makes.

    Operator, 2026-11-22: "editable branches should be able to switch
    strategies. leading strategies should be editable and when edited to a
    different strategy, should ask to switch or branch". Then, 2026-11-24:
    "players can branch if they want (they should choose the new strategy
    when they branch)": Branch asks first, and the branch is made when its
    Civ AI is picked.
    """
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    both = "debugSplit.panes.a.turn === {0} && debugSplit.panes.b.turn === {0}".format
    deck_idle = "!!debugSplitDeck() && debugSplitDeck().idle && !debugSplit.busy"
    said = "debugSplit.panes.a.marks && debugSplit.panes.b.marks"
    seated = "[document.getElementById('autoplaystrategy').value, document.getElementById('dbg-agent').value]"
    asked = ("(() => { const box = document.getElementById('dbg-ask'); if (box.hidden || box.offsetParent === null) return null;"
             " const at = box.getBoundingClientRect();"
             " return {title: box.querySelector('h4').textContent,"
             " buttons: [...box.querySelectorAll('button')].map(held => [held.dataset.dbgAsk, held.value, held.textContent, held.classList.contains('on')]),"
             " left: at.left, top: at.top, right: at.right, bottom: at.bottom}; })()")
    under = ("(name => { const from = document.querySelector(name).getBoundingClientRect(), box = document.getElementById('dbg-ask').getBoundingClientRect();"
             " return box.top >= from.bottom && box.top - from.bottom <= 12 && Math.abs(box.left - from.left) <= 1"
             " && box.right <= innerWidth && box.bottom <= innerHeight; })")

    def pick(name: str) -> None:
        bar.ev(f"(() => {{ const select = document.getElementById('dbg-agent'); select.value = '{name}';"
               " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")

    seat_the_timeline(bar, "jack")
    bar.idle("engine.seat === 'jack'", "Jack holds the seat")
    turn = bar.ev("state.turn")
    assert bar.ev(asked) is None and bar.ev("debugAsk") is None

    # Another Civ AI picked on the one timeline is asked about before
    # anything is done with it: nothing is said to the engine, the seat is
    # still Jack's, and the picker shows what the question is about.
    bar.forget()
    pick("stock")
    assert bar.ev("debugAsk") == {"kind": "switch", "name": "stock"}, bar.ev("debugAsk")
    seen = bar.ev(asked)
    assert seen["title"] == f"Stock from turn {turn}: switch or branch?", seen
    assert [button[0] for button in seen["buttons"]] == ["switch", "branch", "close"], seen
    assert [button[2] for button in seen["buttons"]] == ["Switch", "⑂ Branch", "Cancel"], seen
    assert bar.ev(f"{under}('#dbg-agent')"), seen
    assert bar.ev(seated) == ["jack", "stock"] and bar.sent() == [], (bar.ev(seated), bar.sent())
    # Cancel leaves the timeline as it was, and so does Escape, and a press
    # anywhere else on the page.
    bar.click('#dbg-ask [data-dbg-ask="close"]')
    assert bar.ev(asked) is None and bar.ev(seated) == ["jack", "jack"] and bar.sent() == [], (bar.ev(seated), bar.sent())
    pick("stock")
    assert bar.ev(asked) is not None
    bar.ev("document.querySelector('#dbg-ask button').dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})), true")
    assert bar.ev(asked) is None and bar.ev(seated) == ["jack", "jack"] and bar.sent() == [], (bar.ev(seated), bar.sent())
    pick("stock")
    # A press on the question itself is not a press elsewhere.
    bar.ev("document.querySelector('#dbg-ask h4').dispatchEvent(new PointerEvent('pointerdown', {bubbles: true})), true")
    assert bar.ev(asked) is not None
    bar.ev("document.getElementById('maparea').dispatchEvent(new PointerEvent('pointerdown', {bubbles: true})), true")
    assert bar.ev(asked) is None and bar.ev(seated) == ["jack", "jack"] and bar.sent() == [], (bar.ev(seated), bar.sent())
    # The Civ AI already seated is nothing to ask: it is said to the engine,
    # as any pick is.
    pick("jack")
    bar.idle("engine.sent.some(call => call.path === '/debug')", "the seated Civ AI is said again")
    assert bar.ev(asked) is None and bar.sent() == [{"op": "status", "strategy": "jack"}], bar.sent()

    # Switch: this timeline plays on with it. It is seated as a pick always
    # was, said to the engine at once.
    bar.forget()
    pick("stock")
    bar.click('#dbg-ask [data-dbg-ask="switch"]')
    bar.idle("engine.seat === 'stock'", "Switch seats the Civ AI picked")
    assert bar.ev(asked) is None and bar.ev(seated) == ["stock", "stock"], bar.ev(seated)
    assert bar.sent() == [{"op": "status", "strategy": "stock"}], bar.sent()
    seat_the_timeline(bar, "jack")
    bar.idle("engine.seat === 'jack'", "Jack holds the seat again")

    # Branch: a second timeline begins here with the Civ AI picked, and this
    # one keeps its own. The branch was made for that Civ AI, so the box does
    # not ask which one plays it, and nothing is asked of this page's world.
    bar.forget()
    pick("stock")
    bar.click('#dbg-ask [data-dbg-ask="branch"]')
    bar.until(f"debugSplit && {both(turn)} && {said} && {deck_idle}", "Branch splits the timeline on the open turn")
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy, debugAsk]") == ["jack", "stock", None]
    assert bar.ev(asked) is None
    bar.until(half("a", "'debugStrategy()'") + " === 'jack' && " + half("b", "'debugStrategy()'") + " === 'stock'"
              " && " + half("b", "'engine.seat'") + " === 'stock'", "the branch is seated with the Civ AI it was made for")
    assert bar.ev("['a', 'b'].map(letter => debugLanes[letter].agent.value)") == ["jack", "stock"]
    assert [call for call in bar.sent() if call.get("op") != "adopt"] == [], bar.sent()
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the branch is dropped")
    assert bar.ev(seated) == ["jack", "jack"], bar.ev(seated)

    # Branch asks which Civ AI plays the branch before it makes one: every
    # Civ AI the page offers, as its picker lists them, the one this timeline
    # has marked as its own, under Branch, which shows it is asking. Nothing
    # is said to the engine and there is no branch yet.
    bar.forget()
    bar.click('[data-dbg="split"]')
    assert bar.ev("[debugAsk, debugSplit]") == [{"kind": "branch"}, None], bar.ev("debugAsk")
    seen = bar.ev(asked)
    assert seen["title"] == f"Branch on turn {turn}: which Civ AI plays it?", seen
    assert seen["buttons"] == [["seat", "jack", "1211 - JackOfAllTradesplays this timeline", False],
                               ["seat", "stock", "1000 - ByTheBook", False],
                               ["genes", "", "⇄ Jack with one gene flipped…", False],
                               ["close", "", "Cancel", False]], seen
    assert bar.ev(f"{under}('#debugbar [data-dbg=\"split\"]')"), seen
    lit = ("(() => { const branch = document.querySelector('#debugbar [data-dbg=\"split\"]');"
           " return [branch.classList.contains('on'), branch.getAttribute('aria-expanded')]; })()")
    assert bar.ev(lit) == [True, "true"], bar.ev(lit)
    assert bar.sent() == [], bar.sent()
    # Not answered, there is no branch: Cancel, Escape, a press anywhere else
    # on the page, and Branch pressed again each let it go.
    bar.click('#dbg-ask [data-dbg-ask="close"]')
    assert bar.ev(asked) is None and bar.ev("[debugAsk, debugSplit]") == [None, None] and bar.ev(lit) == [False, "false"]
    bar.click('[data-dbg="split"]')
    bar.ev("document.querySelector('#dbg-ask button').dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})), true")
    assert bar.ev(asked) is None and bar.ev("[debugAsk, debugSplit]") == [None, None]
    bar.click('[data-dbg="split"]')
    bar.ev("document.querySelector('#dbg-ask h4').dispatchEvent(new PointerEvent('pointerdown', {bubbles: true})), true")
    assert bar.ev(asked) is not None
    bar.ev("document.getElementById('maparea').dispatchEvent(new PointerEvent('pointerdown', {bubbles: true})), true")
    assert bar.ev(asked) is None and bar.ev("[debugAsk, debugSplit]") == [None, None]
    bar.click('[data-dbg="split"]')
    assert bar.ev(asked) is not None
    # (A press on Branch is a pointer going down on it and then its click.)
    bar.ev("document.querySelector('#debugbar [data-dbg=\"split\"]').dispatchEvent(new PointerEvent('pointerdown', {bubbles: true})), true")
    assert bar.ev(asked) is not None, "Branch pressed again let go of its question before its click"
    bar.click('[data-dbg="split"]')
    assert bar.ev(asked) is None and bar.ev("[debugAsk, debugSplit]") == [None, None] and bar.sent() == [], bar.sent()
    # Another Civ AI picked in the timeline's picker while Branch asks is
    # asked about instead: one question at a time.
    bar.click('[data-dbg="split"]')
    pick("stock")
    assert bar.ev("debugAsk") == {"kind": "switch", "name": "stock"} and bar.ev(lit) == [False, "false"]
    bar.click('#dbg-ask [data-dbg-ask="close"]')
    assert bar.ev(seated) == ["jack", "jack"] and bar.sent() == [], (bar.ev(seated), bar.sent())

    # Answered, the branch is made for the Civ AI picked, in one step: it
    # begins seated with it, this timeline keeps its own, and the box has
    # nothing left to ask.
    bar.click('[data-dbg="split"]')
    bar.click('#dbg-ask [data-dbg-ask="seat"][value="stock"]')
    bar.until(f"debugSplit && {both(turn)} && {said} && {deck_idle}", "Branch splits the timeline when a Civ AI is picked")
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy, debugAsk]") == ["jack", "stock", None]
    assert bar.ev(asked) is None
    bar.until(half("a", "'debugStrategy()'") + " === 'jack' && " + half("b", "'debugStrategy()'") + " === 'stock'"
              " && " + half("b", "'engine.seat'") + " === 'stock'", "the branch is seated with the Civ AI picked for it")
    assert bar.ev("['a', 'b'].map(letter => debugLanes[letter].agent.value)") == ["jack", "stock"]
    assert [call for call in bar.sent() if call.get("op") != "adopt"] == [], bar.sent()
    # A split has no Branch, and so nothing to ask: each branch's own picker
    # seats another Civ AI in it.
    bar.ev("(() => { const select = document.querySelector('#debugbar [data-dbg-agent=\"b\"]'); select.value = 'jack';"
           " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    bar.until(half("b", "'debugStrategy()'") + f" === 'jack' && {deck_idle}", "the branch is seated from its picker")
    assert bar.ev(asked) is None and bar.ev("debugAsk") is None
    bar.click('[data-dbg-close="b"]')
    bar.until("!debugSplit", "the branch is closed")
    # The Civ AI the timeline has may play the branch as well: the two are
    # then one world until one of them is played another way.
    bar.click('[data-dbg="split"]')
    bar.click('#dbg-ask [data-dbg-ask="seat"][value="jack"]')
    bar.until(f"debugSplit && {both(turn)} && {said} && {deck_idle}", "Branch splits the timeline for the Civ AI it has")
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy, debugAsk]") == ["jack", "jack", None]
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the branch is dropped")
    assert bar.ev(asked) is None and bar.ev("debugAsk") is None
    assert bar.ev("[state.turn, engine.seat]") == [turn, "jack"]
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_a_gene_flipped_branch(bar: Bar) -> None:
    """Branch with one gene of the timeline's Civ AI flipped, and the turn head to head says it first changed a move.

    Operator, 2026-12-02: "Add gene editing to the AI debugger menu from
    point in time in a given strategy we can flip a single gene to be on or
    off and play the strategy out see what about the game changes".
    """
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    ops = lambda letter: bar.ev(half(letter, json.dumps(
        "engine.sent.filter(call => call.path === '/debug' && call.body.op !== 'status').map(call => call.body.op)")))
    both = "debugSplit.panes.a.turn === {0} && debugSplit.panes.b.turn === {0}".format
    deck_idle = "!!debugSplitDeck() && debugSplitDeck().idle && !debugSplit.busy"
    said = "debugSplit.panes.a.marks && debugSplit.panes.b.marks"
    listed = ("[...document.querySelectorAll('#dbg-ask [data-dbg-ask=\"flip\"]')]"
              ".map(row => [row.value, row.querySelector('b').textContent, row.querySelector('i').textContent])")
    parted = "debugSplit.host.querySelector('[data-dbg-parted]').textContent"

    def find(words: str) -> None:
        bar.ev(f"(() => {{ const find = document.querySelector('#dbg-ask [data-dbg-gene-find]'); find.value = {json.dumps(words)};"
               " find.dispatchEvent(new Event('input', {bubbles: true})); return true; })()")

    # Jack plays two turns past the last one played, and the world is
    # walked back one: a branch made here has a turn ahead of it.
    seat_the_timeline(bar, "jack")
    bar.idle("engine.seat === 'jack'", "Jack holds the seat")
    bar.type_turn(bar.ev("Math.max(state.debug.last, state.turn)"))
    bar.idle("state.turn === Math.max(state.debug.last, state.turn)", "the world stands on the last turn played")
    end = bar.ev("state.turn") + 2
    bar.drag("dbg-slider", end)
    bar.idle(f"state.turn === {end}", "two turns are played on")
    turn = end - 1
    bar.drag("dbg-slider", turn)
    bar.idle(f"state.turn === {turn} && state.debug.last === {end}", "the world is walked a turn back")

    # Branch asks which Civ AI plays the branch, and offers this one with a
    # gene flipped. Nothing is asked of the engine until that is pressed.
    bar.forget()
    bar.click('[data-dbg="split"]')
    bar.click('#dbg-ask [data-dbg-ask="genes"]')
    assert bar.ev("debugAsk.kind") == "gene"
    bar.until(f"document.querySelectorAll('#dbg-ask [data-dbg-ask=\"flip\"]').length === 3", "Jack's genes are listed")
    assert bar.sent() == [{"op": "genes", "of": "jack", "lean": True}], bar.sent()
    assert bar.ev("document.querySelector('#dbg-ask h4').textContent") == f"Flip a gene of Jack on turn {turn}"
    assert f"this timeline plays turns {turn + 1} to {end} again" in bar.ev("document.querySelector('#dbg-ask p').textContent")
    assert bar.ev("document.activeElement === document.querySelector('#dbg-ask [data-dbg-gene-find]')"), "the field to type in is ready"
    # The ranking's best first, each with its state and what pressing it does.
    assert bar.ev(listed) == [["founder-temple", "Off", "switch on"], ["war-reinforcement", "On", "switch off"],
                              ["no-city-limit", "Off", "switch on"]], bar.ev(listed)
    # Each is named and described in words, not by its tag and the code it is in.
    assert bar.ev("document.querySelector('#dbg-ask [data-dbg-ask=\"flip\"] span').textContent") == "Founder Temple"
    # Each row holds what it says, its words under its name and over the
    # next row, also when the list is shorter than its rows and scrolls.
    rows_hold = """(() => { const list = document.querySelector('#dbg-ask .dbg-gene-list'); list.style.maxHeight = '40px';
      const box = el => el.getBoundingClientRect(), rows = [...list.querySelectorAll('[data-dbg-ask="flip"]')];
      const held = rows.every((row, n) => (n === 0 || box(rows[n - 1]).bottom <= box(row).top + 0.5) && (!row.querySelector('small') ||
        box(row.querySelector('small')).top >= box(row.querySelector('span')).bottom - 0.5 && box(row.querySelector('small')).bottom <= box(row).bottom + 0.5));
      list.style.maxHeight = ''; return held && list.querySelectorAll('small').length === 2; })()"""
    assert bar.ev(rows_hold), "each gene's row holds its words"
    shows = "[...document.querySelectorAll('#dbg-ask [data-dbg-ask=\"show\"]')].map(chip => [chip.value, chip.textContent, chip.classList.contains('on')])"
    assert bar.ev(shows) == [["all", "All 3", True], ["on", "On 1", False], ["off", "Off 2", False]], bar.ev(shows)
    # Found by a word of the tag or of what it does, and shown on or off.
    find("temple")
    assert bar.ev(listed) == [["founder-temple", "Off", "switch on"]]
    find("front")
    assert bar.ev(listed) == [["war-reinforcement", "On", "switch off"]]
    find("nothing like this")
    assert bar.ev(listed) == [] and "No gene matches" in bar.ev("document.querySelector('#dbg-ask [data-dbg-genes]').textContent")
    find("")
    bar.click('#dbg-ask [data-dbg-ask="show"][value="off"]')
    assert [row[0] for row in bar.ev(listed)] == ["founder-temple", "no-city-limit"]
    assert bar.ev("document.querySelector('#dbg-ask [data-dbg-gene-find]').value") == ""
    bar.click('#dbg-ask [data-dbg-ask="show"][value="on"]')
    assert [row[0] for row in bar.ev(listed)] == ["war-reinforcement"]
    # Back to the Civ AIs, and in again: the list is not asked for twice.
    bar.click('#dbg-ask [data-dbg-ask="civ-ais"]')
    assert bar.ev("debugAsk") == {"kind": "branch"}
    bar.click('#dbg-ask [data-dbg-ask="genes"]')
    bar.until(f"document.querySelectorAll('#dbg-ask [data-dbg-ask=\"flip\"]').length === 3", "Jack's genes are listed again")
    assert len(bar.sent()) == 1, bar.sent()

    # A gene picked makes the branch: Jack with that gene switched off, and
    # both halves played on from here, so A lets go of its turn ahead too.
    bar.click('#dbg-ask [data-dbg-ask="flip"][value="war-reinforcement"]')
    bar.until(f"debugSplit && {both(turn)} && {said} && {deck_idle}", "the branch with a gene flipped is made")
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy, debugAsk]") == ["jack", "jack!war-reinforcement", None]
    bar.until(half("b", "'debugStrategy()'") + " === 'jack!war-reinforcement' && " + half("b", "'engine.seat'") +
              " === 'jack!war-reinforcement'", "the branch is seated with the gene flipped")
    bar.until(f"!debugSplit.branches && !debugSplit.replays && Math.max(...debugSplit.panes.a.marks.turns) === {turn}",
              "both halves let go of the turn ahead")
    assert (ops("a"), ops("b")) == (["branch"], ["branch"]), (ops("a"), ops("b"))
    assert bar.ev("['a', 'b'].map(letter => debugLanes[letter].agent.value)") == ["jack", "jack!war-reinforcement"]
    named = "debugLanes.b.agent.selectedOptions[0].textContent"
    assert bar.ev(named) == "Jack without War Reinforcement", bar.ev(named)
    assert bar.ev(parted) == "B: War Reinforcement off · Play both on to see the turn the gene first changes a move.", bar.ev(parted)

    # Played on, the two are one game until the gene first makes another
    # move (the toy's gene does on every fourth turn), and head to head says
    # on which turn. Its button puts both halves on that turn.
    fires = next(at for at in range(turn + 1, turn + 9) if at % 4 == 0)
    until = fires + 2
    bar.ev(f"(() => {{ debugSplit.host.querySelector('[data-dbg-until]').value = '{until}'; debugVersusRun(); return true; }})()")
    bar.until(f"{both(until)} && debugSplit.running === 0 && {deck_idle} && "
              f"debugSplit.panes.a.marks.turns.includes({until}) && debugSplit.panes.b.marks.turns.includes({until})",
              "both halves are played on")
    assert bar.ev("debugSplitParted()") == {"same": fires - 1, "parted": fires}, bar.ev("debugSplitParted()")
    assert bar.ev(parted) == (f"B: War Reinforcement off · The same game through turn {fires - 1}: the gene first changed a move "
                              f"on turn {fires - 1}. Turn {fires - 1}"), bar.ev(parted)
    bar.click('[data-dbg-split="parted"]')
    bar.until(f"{both(fires - 1)} && {deck_idle}", "both halves stand on the last turn they share")
    bar.click('[data-dbg-close="b"]')
    bar.until("!debugSplit", "the branch is closed")


def check_the_game_opens_on_one_timeline(bar: Bar, address: str) -> None:
    """The opening view: a game under the debugger is drawn on its one timeline, with the top-rated Civ AI, and asks nothing.

    Operator, 2026-11-24: "ai debugger should start with 1 strategy (maybe
    the best strategy). players can branch if they want (they should choose
    the new strategy when they branch)". Before it, from 2026-11-22, every
    game opened on two tracks ("the opening view should go to the 2 track
    immediately"): a page asked for with `tracks=2` still does, and that
    opening asks nothing either ("branch b should only ask when branch is
    selected. not just auto ask rom the start").
    """
    both = "debugSplit.panes.a.turn === {0} && debugSplit.panes.b.turn === {0}".format
    deck_idle = "!!debugSplitDeck() && debugSplitDeck().idle && !debugSplit.busy"
    said = "debugSplit.panes.a.marks && debugSplit.panes.b.marks"
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    seated = ("[document.getElementById('autoplaystrategy').value, document.getElementById('dbg-agent').value,"
              " localStorage.getItem(AUTOPLAY_STRATEGY_KEY)]")
    shown = lambda selector: bar.ev(f"(() => {{ const el = document.querySelector({json.dumps(selector)});"
                                    " return !!el && !el.hidden && el.offsetParent !== null; })()")

    def settled() -> None:
        """Long enough for a page that was going to split to have done it."""
        bar.ev("new Promise(done => setTimeout(() => done(true), 250))")

    def opened(search: str) -> None:
        """The page again, loaded, with no game drawn yet."""
        bar.dev.call("Page.navigate", {"url": address + search})
        bar.until(f"{ready} && location.search === {json.dumps(search)}", "the page as it is opened, loaded")
        assert bar.ev("typeof debugSplit !== 'undefined' && debugSplit === null && state === null")

    # Every other check asked for the one timeline. The page as anyone opens
    # it, by somebody whose last game here was played by another Civ AI: the
    # page's picker begins on the one it remembers.
    opened("")
    # The checks before this one clicked the timeline to travel, and a page
    # opened after that does not say Click to travel. This one is opened as
    # by somebody who never has.
    assert bar.ev(f"[debugTravelKnown, localStorage.getItem('{TRAVEL_KEY}')]") == [True, "known"]
    bar.ev(f"localStorage.removeItem('{TRAVEL_KEY}'), debugTravelKnown = false, true")
    bar.ev("localStorage.setItem(AUTOPLAY_STRATEGY_KEY, 'stock'), document.getElementById('autoplaystrategy').value = 'stock', true")
    # Nothing is pressed: the first state is drawn on one screen, with one
    # timeline, and the best Civ AI there is takes the seat, the one with the
    # highest Elo. The engine is told of it, and of nothing else.
    bar.ev("render(engineState()), true")
    assert bar.ev("[debugSplit, debugHeld, document.getElementById('dbg-veil'), document.getElementById('debugsplit')]") == [None, False, None, None]
    bar.idle("debugOpenedGame === '7' && engine.seat === 'jack'", "the game is opened, with the best Civ AI in its seat")
    assert bar.sent() == [{"op": "status", "strategy": "jack"}], bar.sent()
    assert bar.ev("[debugBestAgent(), debugOpenedOnBest]") == ["jack", True]
    assert bar.ev(seated) == ["jack", "jack", "jack"], bar.ev(seated)
    settled()
    assert bar.ev("[debugSplit, debugAsk, document.getElementById('dbg-ask').hidden]") == [None, None, True]
    assert bar.ev("['', 'a', 'b'].map(key => getComputedStyle(document.querySelector(`[data-dbg-lane=\"${key}\"]`)).display !== 'none')") \
        == [True, False, False]
    # A second timeline is the person's to make: Branch is there, under the marker.
    assert shown("#debugbar [data-dbg=split]") and shown("#debugbar .dbg-who")
    # What the timeline says is how it is used: Click to travel.
    assert travel_said(bar) == {"words": "◀Click to travel▶", "inside": True, "clear": True, "size": 15,
                                "calling": "dbg-travel-call", "under": "travel"}, travel_said(bar)
    check_first_branch_hints(bar)
    # The best Civ AI is seated once a page. After that the seat is whoever
    # is picked for it, in this game and in the next one.
    bar.forget()
    seat_the_timeline(bar, "stock")
    bar.idle("engine.seat === 'stock'", "another Civ AI is picked for the timeline")
    bar.ev("Object.assign(engine, {seed: 8, turn: 1, marks: [1], worlds: {1: 1}, by: {}, score: 0, eras: [{era: 0, name: 'ancient', turn: 1}]}),"
           " engine.sent.length = 0, render(engineState()), true")
    settled()
    assert bar.ev("[debugSplit, debugOpenedGame]") == [None, "8"]
    assert bar.ev(seated) == ["stock", "stock", "stock"] and bar.sent() == [], (bar.ev(seated), bar.sent())
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"

    # Give the two-track opening below a first visit of its own.
    bar.ev(f"localStorage.removeItem('{TRAVEL_KEY}'), true")
    # A page whose Civ AIs nothing has rated has no best: the seat is left as it is.
    opened("")
    bar.ev("RULES.strategies.forEach(entry => { delete entry.elo; }), document.getElementById('autoplaystrategy').value = 'stock', true")
    bar.ev("render(engineState()), true")
    settled()
    assert bar.ev("[debugBestAgent(), debugOpenedOnBest, debugOpenedGame, debugSplit]") == [None, True, "7", None]
    assert bar.ev(seated) == ["stock", "stock", "stock"] and bar.sent() == [], (bar.ev(seated), bar.sent())

    # Two tracks at once is still a way to open a game, for a page that asks
    # for it. The best Civ AI is seated first, and both tracks begin on it.
    opened("?tracks=2")
    bar.ev("document.getElementById('autoplaystrategy').value = 'stock', render(engineState()), true")
    bar.settled()
    bar.until(f"debugSplit && debugSplit.shown && {both(1)} && {said} && {deck_idle}", "a page that asks for two tracks opens on them")
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy, debugOpenedGame]") == ["jack", "jack", "7"]
    assert bar.sent() == [{"op": "status", "strategy": "jack"}], bar.sent()
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"

    opened("?tracks=2")
    bar.ev(f"localStorage.removeItem('{TRAVEL_KEY}'), debugTravelKnown = false, true")
    # Nothing is pressed: the first state drawn splits the screen as Branch
    # does, side by side, locked, with head to head open. The game is not
    # shown on one screen first: in the task that draws its first state the
    # window goes under a veil, and stays there until the two are shown.
    veiled = bar.ev("(() => { render(engineState()); const veil = document.getElementById('dbg-veil');"
                    " return [!!debugSplit, debugSplit.shown, debugHeld, !!veil"
                    " && veil.getBoundingClientRect().width === innerWidth && veil.getBoundingClientRect().height === innerHeight,"
                    " +getComputedStyle(veil).zIndex > +getComputedStyle(debugBar).zIndex, debugBar.classList.contains('dbg-branching')]; })()")
    assert veiled == [True, False, True, True, True, False], veiled
    bar.settled()
    assert bar.ev("[debugSplit.shown, document.getElementById('dbg-veil')]") == [True, None]
    bar.until(f"debugSplit && {both(1)} && {said} && {deck_idle}", "the game opens on its two tracks")
    assert bar.ev("[debugSplit.dir, debugSplit.locked, debugSplit.versus, debugSplit.from]") == ["row", True, True, 1]
    assert bar.ev("['', 'a', 'b'].map(key => getComputedStyle(document.querySelector(`[data-dbg-lane=\"${key}\"]`)).display !== 'none')") == [True] * 3
    branched(bar, 1, 1, 1, "a game opens on two tracks that are one world, branched on its first turn")
    # Nothing was asked of the world that waits under the two halves: the
    # best Civ AI was the one its picker began on.
    assert bar.sent() == [], bar.sent()
    # And nothing is asked of the person: nobody pressed Branch.
    assert bar.ev("[debugAsk, document.getElementById('dbg-ask').hidden]") == [None, True]
    # What the timeline says instead is how it is used: Click to travel, on
    # the trunk, ahead of the marker, over the hand on A.
    assert travel_said(bar) == {"words": "◀Click to travel▶", "inside": True, "clear": True, "size": 14,
                                "calling": "dbg-travel-call", "under": "dbg-slider-a"}, travel_said(bar)
    # B's own picker seats another Civ AI in it.
    bar.ev("(() => { const select = document.querySelector('#debugbar [data-dbg-agent=\"b\"]'); select.value = 'stock';"
           " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    bar.until("debugSplit.panes.b.frame.contentWindow.eval('engine.seat') === 'stock' && " + deck_idle, "B is seated from its picker")
    assert bar.ev("debugAsk") is None
    # Played on, each track is its own Civ AI's.
    bar.click('[data-dbg="next"]')
    bar.until(f"{both(2)} && {deck_idle} && debugBar.classList.contains('dbg-forked')", "the two tracks part")
    branched(bar, 1, 2, 2, "two Civ AIs played the first turn")
    names = bar.ev("['a', 'b'].map(key => [...document.querySelectorAll(`[data-dbg-lane=\"${key}\"] .dbg-deco .dbg-by s`)].map(s => s.textContent))")
    assert names == [["A · Jack"], ["B · Stock"]], names

    # It is the opening view, given once a game: a track dropped leaves the
    # one timeline, which is not split again when it is next drawn.
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit && state.turn === 2", "B is dropped")
    bar.ev("render(engineState()), true")
    settled()
    assert bar.ev("debugSplit === null && debugAsk === null")
    # A new game opens on its two tracks again.
    bar.ev("Object.assign(engine, {seed: 8, turn: 1, marks: [1], worlds: {1: 1}, by: {}, score: 0, eras: [{era: 0, name: 'ancient', turn: 1}]}),"
           " render(engineState()), true")
    bar.settled()
    bar.until(f"debugSplit && {both(1)} && {said} && {deck_idle}", "a new game opens on its two tracks")
    assert bar.ev("[debugAsk, document.getElementById('dbg-ask').hidden]") == [None, True]
    bar.click('[data-dbg-split="drop-a"]')
    bar.until("!debugSplit", "A is dropped")
    assert bar.note() == "Branch A closed · B is the timeline", bar.note()

    # A game with no room for two halves opens on the one timeline, and so
    # does one whose seat is being played by hand in the Single player view.
    bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": 800, "height": 900, "deviceScaleFactor": 1, "mobile": False})
    bar.until("innerWidth === 800", "a narrow window")
    bar.ev("engine.seed = 9, render(engineState()), true")
    settled()
    assert bar.ev("debugSplit === null && debugOpenedGame === '9'")
    bar.dev.call("Emulation.clearDeviceMetricsOverride")
    bar.until("innerWidth > 1000", "the window is its own size again")
    bar.ev("render(engineState()), true")
    settled()
    assert bar.ev("debugSplit === null"), "a game that opened on one timeline was split later, by a window made wider"
    bar.ev("SOLO_UI = true, engine.seed = 10, render(engineState()), true")
    settled()
    assert bar.ev("debugSplit === null && debugOpenedGame === '10'")
    bar.ev("SOLO_UI = false, true")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"

    # Give the complete invitation a first visit in each finishing order.
    for last_a, last_b, fallen in [(54, 59, False), (59, 54, False), (59, 53, True)]:
        opened("")
        check_first_autoplay(bar, last_a, last_b, fallen)
    opened("")
    check_first_autoplay_controls(bar)


# Where the timeline says Click to travel, while it says it (None when it
# does not): its words, whether it stands inside the rail and clear of the
# marker, how large it is and whether it calls, and what a click on it
# reaches, either the turn 50 button or the rail's slider under the label.
TRAVEL_KEY = "civvis-debug-click-to-travel"


def travel_said(bar: Bar):
    return bar.ev(
        "(() => { const words = document.querySelector('" + LANE + " .dbg-travel');"
        " if (words.hidden || words.offsetParent === null) return null;"
        " const at = words.getBoundingClientRect(), rail = words.closest('.dbg-rail').getBoundingClientRect();"
        " const marker = document.querySelector('" + LANE + " .dbg-cursor b').getBoundingClientRect(), style = getComputedStyle(words);"
        " return {words: words.textContent,"
        " inside: at.top >= rail.top - 4 && at.bottom <= rail.bottom + 4 && at.left >= rail.left && at.right <= rail.right,"
        " clear: marker.width === 0 || at.left > marker.right || at.right < marker.left,"
        " size: parseFloat(style.fontSize), calling: getComputedStyle(words, '::before').animationName,"
        " under: (el => el.dataset.dbg || el.id)(document.elementFromPoint(at.left + at.width / 2, at.top + at.height / 2 - 4))}; })()")


def check_first_branch_hints(bar: Bar) -> None:
    """The first invitation goes to turn 50, then points out Branch and one alternative."""
    suggested = ("[...document.querySelectorAll('#debugbar .dbg-suggest')].filter(el => el.offsetParent)"
                 ".map(el => [el.dataset.dbg || el.value, getComputedStyle(el, '::after').animationName])")
    assert bar.ev("""(() => {
        const call = document.querySelector('.dbg-travel').getBoundingClientRect();
        const slider = document.getElementById('dbg-slider').getBoundingClientRect();
        return Math.round(1 + 249 * (call.left + call.width / 2 - slider.left - 7) / (slider.width - 14));
    })()""") == 50
    assert bar.ev(suggested) == []
    # A breakpoint stops the same run, without suggesting a branch there.
    bar.ev("engine.breaks = [3], true")
    bar.click(".dbg-travel")
    bar.idle("state.turn === 3", "the breakpoint interrupts travel")
    assert bar.ev(suggested) == []
    bar.until("document.querySelector('.dbg-travel').hidden", "the travel prompt fades")
    # A narrow rail has to shift the button away from the marker. The whole
    # button still goes to 50, including the arrow at its right edge.
    rail = f"document.querySelector('{LANE} .dbg-rail').style.maxWidth"
    bar.ev(f"{rail} = '242px', engine.breaks = [], engine.wait = 8, debugTravelKnown = false, render(engineState()), true")
    assert travel_said(bar)["clear"] and travel_said(bar)["under"] == "travel"
    # Check every marker position, including those just short of halfway,
    # where neither side can fit the usual padding on this rail.
    collisions = bar.ev("""(() => {
        const lane = debugLanes[""], model = debugLaneModels[""], bad = [];
        const rail = lane.input.closest(".dbg-rail").getBoundingClientRect();
        for (let turn = model.lo; turn <= model.hi; turn++) {
            debugDrawLane("", {...model, turn});
            const call = lane.travel.getBoundingClientRect(), mark = lane.pill.getBoundingClientRect();
            if (!call.width || call.left < rail.left || call.right > rail.right ||
                (call.left <= mark.right && call.right >= mark.left)) bad.push(turn);
        }
        debugDrawLane("", model);
        return bad;
    })()""")
    assert not collisions, collisions
    bar.click(".dbg-travel i:last-child")
    bar.until("debugRunning && debugGoal === 50", "a click requests turn 50")
    assert bar.ev(suggested) == []
    bar.ev(f"{rail} = '', engine.wait = 0, true")
    bar.idle("state.turn === 50", "the first trip arrives")
    assert bar.ev(suggested) == [["split", "dbg-suggest"]]
    bar.click('[data-dbg="split"]')
    assert bar.ev(suggested) == [["stock", "dbg-suggest"]]
    assert bar.ev("[debugStrategy(), debugSplit]") == ["jack", None]
    bar.dev.call("Emulation.setEmulatedMedia", {"features": [{"name": "prefers-reduced-motion", "value": "reduce"}]})
    assert bar.ev(suggested) == [["stock", "none"]]
    bar.dev.call("Emulation.setEmulatedMedia", {"features": []})
    bar.click('[data-dbg-ask="close"]')
    bar.click('[data-dbg="split"]')
    assert bar.ev(suggested) == [], "a dismissed suggestion returned"
    bar.click('[data-dbg-ask="seat"][value="stock"]')
    assert bar.ev(suggested) == [] and bar.ev("document.getElementById('dbg-turns').value") == "era"
    bar.click('[data-dbg-close="b"]')


def open_first_comparison(bar: Bar) -> None:
    """Take the first invitation, branch and pick the suggested Civ AI."""
    bar.ev(f"localStorage.removeItem('{TRAVEL_KEY}'), debugTravelKnown = false, render(engineState()), true")
    bar.idle("debugOpenedGame === '7'", "the first timeline opens")
    bar.click(".dbg-travel")
    bar.idle("state.turn === 50", "the invitation reaches turn 50")
    bar.click('[data-dbg="split"]')
    bar.click('[data-dbg-ask="seat"].dbg-suggest')
    bar.until("debugSplit.shown && debugSplit.locked && ['a', 'b'].every(k => debugSplit.panes[k].deck?.idle)",
              "both strategies are ready")


def check_first_autoplay(bar: Bar, last_a: int, last_b: int, fallen: bool = False) -> None:
    """One press on the suggested Auto-play plays each strategy to its own result."""
    open_first_comparison(bar)
    run = "document.querySelector('[data-dbg=autoplay]')"
    turns = "document.getElementById('dbg-turns')"
    assert bar.ev(f"[{turns}.value, {run}.disabled, {run}.classList.contains('dbg-suggest')]") == ["indefinite", False, True]
    assert bar.ev(f"getComputedStyle({run}, '::after').animationName") == "dbg-suggest"
    assert bar.ev(f"getComputedStyle({run}).position") == "relative"
    assert "Auto-play" in bar.note() and "both" in bar.note()
    bar.dev.call("Emulation.setEmulatedMedia", {"features": [{"name": "prefers-reduced-motion", "value": "reduce"}]})
    assert bar.ev(f"getComputedStyle({run}, '::after').animationName") == "none"
    bar.dev.call("Emulation.setEmulatedMedia", {"features": []})
    pane = lambda letter, code: f"debugSplit.panes.{letter}.frame.contentWindow.eval({json.dumps(code)})"
    games = [("a", last_a, "jack"), ("b", last_b, "stock")]
    # A change of era would stop the default run. Neither game should play
    # even one turn until the person accepts the suggestion.
    for letter, last, strategy in games:
        assert bar.ev(pane(letter, "[state.turn, debugStrategy(), debugRunning]")) == [50, strategy, False]
        # B can have turns waiting when its civilization falls. No queued
        # step should take it past that turn even if the world plays on.
        wait = 15 if letter == "a" else 55
        end = f"engine.falls = {last}" if fallen and letter == "b" else f"engine.limit = {last}, engine.over = {{turn: {last}, winner: 0}}"
        bar.ev(pane(letter, f"engine.eraAt = 52, {end}, engine.wait = {wait}, true"))
    bar.click('[data-dbg="autoplay"]')
    bar.until("debugSplitDeck().running", "the one button becomes Stop")
    assert not bar.ev(f"{run}.classList.contains('dbg-suggest')")
    bar.until("debugSplitDeck().idle && ['a', 'b'].every(k => debugSplit.panes[k].deck.idle && "
              "debugSplit.panes[k].frame.contentWindow.eval('gameFinished() || state.players[0].alive === false'))",
              "both games have ended")
    assert bar.note() == f"A ended on turn {last_a}. B ended on turn {last_b}.", bar.note()
    for letter, last, strategy in games:
        assert bar.ev(pane(letter, "state.turn")) == last
        assert bar.ev(pane(letter, "engine.sent.filter(call => call.body?.op === 'step').map(call => call.body.strategy)")) == [strategy] * (last - 50)
    assert not bar.ev(f"{run}.classList.contains('dbg-suggest')")
    bar.click('[data-dbg-close="b"]')
    assert bar.ev(f"{turns}.value") == "era"
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_first_autoplay_controls(bar: Bar) -> None:
    """A manual count, a breakpoint and Stop each take precedence over the hint."""
    open_first_comparison(bar)
    turns = "document.getElementById('dbg-turns')"
    run = '[data-dbg="autoplay"]'
    # The tools on the right can run over the ends of the words in the note.
    for width in [1280, 1000, 850]:
        bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 800, "deviceScaleFactor": 1, "mobile": False})
        bar.until(f"innerWidth === {width} && " + """(() => {
            const note = document.getElementById('dbg-note').getBoundingClientRect();
            return [...debugBar.querySelectorAll('.dbg-right .dbg-cluster > *')].every(tool => {
                const box = tool.getBoundingClientRect();
                return !box.width || note.right <= box.left + 1 || note.top >= box.bottom;
            });
        })()""", "the Auto-play hint is clear of the tools")
    bar.until("debugBar.classList.contains('dbg-tight')", "the compact controls")
    assert "Auto-play" in bar.ev(f"document.querySelector('{run}').innerText")
    bar.dev.call("Emulation.clearDeviceMetricsOverride")
    both = "debugSplitDeck().idle && ['a','b'].every(k => debugSplit.panes[k].deck.idle && debugSplit.panes[k].turn === {})".format
    for letter, last in [("a", 56), ("b", 80)]:
        bar.ev(f"debugSplit.panes.{letter}.frame.contentWindow.eval('engine.breaks = [55], engine.limit = {last}, engine.wait = 45, true')")
    bar.ev(f"{turns}.value = '3', {turns}.dispatchEvent(new Event('change', {{bubbles: true}}))")
    assert not bar.ev(f"document.querySelector('{run}').classList.contains('dbg-suggest')")
    bar.click(run)
    bar.until(both(53), "three turns play on both halves")
    bar.ev(f"{turns}.value = 'indefinite', {turns}.dispatchEvent(new Event('change', {{bubbles: true}}))")
    bar.click(run)
    bar.until(both(55), "the breakpoint interrupts Indefinite")
    bar.click(run)
    bar.until("debugSplit.panes.b.deck.running && debugSplit.panes.b.turn > 56", "B plays past A's end")
    assert bar.ev(f"document.querySelector('{run}').getAttribute('aria-label')") == "Stop"
    bar.click(run)
    bar.until("debugSplitDeck().idle && !debugSplit.panes.b.deck.running", "Stop reaches B")
    assert bar.ev("debugSplit.panes.a.turn === 56 && debugSplit.panes.b.turn < 80")
    assert "Stopped by hand" in bar.note(), bar.note()
    bar.click(run)
    bar.until("debugSplitDeck().idle && debugSplit.panes.b.turn === 80", "only B resumes")
    assert bar.ev("debugSplit.panes.a.turn") == 56
    bar.click('[data-dbg-close="b"]')
    assert bar.ev(f"{turns}.value") == "indefinite", "the person's choice is kept"
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_the_timeline_says_click_to_travel(bar: Bar) -> None:
    """The timeline says Click to travel, loud, until it has been clicked to travel, and then never again.

    Operator, 2026-11-22: "have the initial timeline say click to travel so
    people understand the mechanism. make the click to travel very visible
    at the start and then not appear once they understand".
    """
    assert bar.ev("debugSplit === null && !matchMedia('(prefers-reduced-motion: reduce)').matches")
    bar.ev(f"localStorage.removeItem('{TRAVEL_KEY}'), debugTravelKnown = false, render(engineState()), true")
    bar.idle("true", "the timeline can be travelled")
    # Large, calling, in the open rail beside the marker.
    assert travel_said(bar) == {"words": "◀Click to travel▶", "inside": True, "clear": True, "size": 15,
                                "calling": "dbg-travel-call", "under": "travel" if bar.ev("state.turn") < 50 else "dbg-slider"}, travel_said(bar)
    # On a rail as short as a phone's it stands on two lines, still beside the
    # marker: on one, the marker covered its middle and left "Click" and "vel".
    rail = f"document.querySelector('{LANE} .dbg-rail').style.maxWidth"
    bar.ev(f"{rail} = '242px', window.dispatchEvent(new Event('resize')), render(engineState()), true")
    bar.until(f"document.querySelector('{LANE} .dbg-travel').classList.contains('dbg-short')", "the rail is measured again")
    said = travel_said(bar)
    assert (said["inside"], said["clear"], said["size"]) == (True, True, 12), said
    bar.ev(f"{rail} = '', window.dispatchEvent(new Event('resize')), render(engineState()), true")
    bar.until(f"!document.querySelector('{LANE} .dbg-travel').classList.contains('dbg-short')", "and again")
    # A turn gone to some other way is not the timeline clicked: it is still said.
    start = bar.ev("state.turn")
    bar.type_turn(start + 2)
    bar.idle(f"state.turn === {start + 2}", "the turn box plays on")
    assert travel_said(bar) is not None
    # It is said while a click would travel, and not while turns are played.
    bar.ev("engine.wait = 120, true")
    bar.click('[data-dbg="next"]')
    bar.until("debugBusy", "a turn is played")
    assert travel_said(bar) is None
    bar.ev("engine.wait = 0, true")
    bar.idle(f"state.turn === {start + 3}", "the turn is played")
    assert travel_said(bar) is not None
    # Clicked to travel once, it goes, and is not said again, in this game or
    # the next: a page opened later reads it (`check_the_game_opens_on_one_timeline`).
    bar.drag("dbg-slider", start + 1)
    bar.idle(f"state.turn === {start + 1}", "the timeline travels")
    assert bar.ev(f"[debugTravelKnown, localStorage.getItem('{TRAVEL_KEY}')]") == [True, "known"]
    assert bar.ev(f"document.querySelector('{LANE} .dbg-travel').classList.contains('dbg-travel-gone')"), "it does not go, it vanishes"
    bar.until(f"document.querySelector('{LANE} .dbg-travel').hidden", "the words go")
    bar.ev("render(engineState()), true")
    assert travel_said(bar) is None
    # A mark on the rail clicked (an era's name) is the timeline clicked too;
    # a save point gone to from its panel is not.
    bar.ev(f"localStorage.removeItem('{TRAVEL_KEY}'), debugTravelKnown = false, render(engineState()), true")
    assert travel_said(bar) is not None
    bar.click(f"{LANE} .dbg-marks [data-dbg-turn]")
    bar.idle("true", "the era is gone to")
    assert bar.ev(f"[debugTravelKnown, localStorage.getItem('{TRAVEL_KEY}')]") == [True, "known"]
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_one_screen_and_two_change_places_in_one_move(bar: Bar, doc: str) -> None:
    """Branch, and closing a branch, hold the window as it stands and then change it once.

    Operator, 2026-11-22: "i do not like the whole transition between ai
    debugger 1 screen and 2 screens. please clean this up a lot more". A
    half is a whole page and takes a moment to be there. Before this the
    window showed all of it: an empty split, each half loading, the box
    without its deck and then with it.
    """
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    press = lambda selector: bar.ev(f"document.querySelector({json.dumps(selector)}).click(), true")
    held = ("[debugHeld, document.documentElement.classList.contains('dbg-held'),"
            " getComputedStyle(debugBar).pointerEvents]")
    one_timeline_box = ("[debugBar.classList.contains('dbg-split-on'), document.documentElement.classList.contains('dbg-split-open'),"
                        " document.getElementById('dbg-ask').hidden, debugAsk]")
    assert bar.ev("debugSplit === null && !debugHeld && !debugMoving")
    turn = bar.ev("state.turn")
    # What the split is shown with, taken down as it is shown.
    bar.ev("(() => { const show = window.realReveal = debugSplitReveal; window.shownWith = [];"
           " debugSplitReveal = function () { const {a, b} = debugSplit.panes;"
           " shownWith.push([a, b].map(pane => [pane.turn, !!pane.marks, !!pane.numbers, pane.agreed, pane.painted]).concat([!!a.deck, debugSplit.branches]));"
           " return show(); }; return true; })()")

    # The one screen is looking somewhere, and the halves will open looking there.
    bar.ev("cam.x = 111, cam.y = 222, cam.scale = 2, true")
    # The halves' own script comes late, so there is time to see the window held.
    bar.ev("window.lateScript = true")
    bar.branch(wait=False)
    # At once, when the Civ AI is picked: the split is made and its halves are
    # loading, unseen, and the window is as it was. The box is still the one
    # timeline's, takes no press, asks nothing more, and Branch says it is at work.
    unseen = "[debugSplit.shown, debugSplit.host.classList.contains('dbg-unseen'), getComputedStyle(debugSplit.host).opacity]"
    assert bar.ev("!!debugSplit") and bar.ev(unseen) == [False, True, "0"], bar.ev(unseen)
    assert bar.ev(held) == [True, True, "none"], bar.ev(held)
    assert bar.ev(one_timeline_box) == [False, False, True, None], bar.ev(one_timeline_box)
    assert bar.ev("debugBar.classList.contains('dbg-branching')")
    assert bar.ev("getComputedStyle(document.querySelector('#debugbar .dbg-branch'), '::after').content") == '"ing…"'
    # The unseen halves take no press, and nothing is asked of the world they are made from.
    assert bar.ev("[...debugSplit.host.children].every(part => getComputedStyle(part).pointerEvents === 'none')")
    assert bar.ev("send({type: 'end_turn'}).then(answer => answer === undefined)"), "a held world was asked to end its turn"
    bar.ev("new Promise(done => setTimeout(() => done(true), 150))")
    assert bar.ev("[debugSplit.shown, debugHeld, shownWith.length]") == [False, True, 0], \
        "the window was let go of before both halves were there"
    assert bar.ev(one_timeline_box) == [False, False, True, None]
    bar.ev("window.lateScript = false")
    bar.settled()
    # Shown once, and with everything a split is drawn from already there:
    # where each half stands, its timeline and its numbers, the deck of the
    # one panel, each half painted looking where it was told.
    assert bar.ev("shownWith") == [[[turn, True, True, True, True], [turn, True, True, True, True], True, False]], bar.ev("shownWith")
    assert bar.ev(unseen) == [True, False, "1"], bar.ev(unseen)
    assert bar.ev(held) == [False, False, "auto"], bar.ev(held)
    assert bar.ev("[debugBar.classList.contains('dbg-split-on'), debugBar.classList.contains('dbg-merged'),"
                  " debugBar.classList.contains('dbg-branching'), document.documentElement.classList.contains('dbg-split-open')]") \
        == [True, True, False, True]
    # The box asks nothing of two screens: the branch's Civ AI was picked
    # when Branch asked, before there was a branch.
    assert bar.ev("[debugAsk, document.getElementById('dbg-ask').hidden]") == [None, True]
    # Both halves look where the one screen was looking, and are let go of.
    looks = bar.ev("['a', 'b'].map(letter => debugSplit.panes[letter].frame.contentWindow.eval('[cam.x, cam.y, cam.scale]'))")
    assert looks == [[111, 222, 2], [111, 222, 2]], looks
    bar.until("['a', 'b'].every(letter => debugSplit.panes[letter].frame.contentWindow.eval('debugLookKept') === null)",
              "each half is told it is seen")
    assert bar.ev("send({type: 'end_turn'}).then(answer => answer === state)"), "the page's own End Turn is its own again"
    # Nothing is left of the move: no names for the browser to carry, no veil.
    assert bar.ev("[debugBar.style.viewTransitionName, document.getElementById('maparea').style.viewTransitionName,"
                  " debugSplit.panes.a.frame.style.viewTransitionName, document.documentElement.classList.contains('dbg-swapping'),"
                  " document.getElementById('dbg-veil')]") == ["", "", "", False, None]

    # Two screens become one the same way. A looks somewhere of its own.
    bar.ev(half("a", "'cam.x = 333, cam.scale = 3, true'"))
    bar.ev("engine.wait = 150, true")
    greyed = ("[...document.querySelectorAll('#debugsplit .dbg-divider button, #debugbar button, #debugbar select')]"
              ".filter(held => held.disabled).length")
    before = bar.ev(greyed)
    press('[data-dbg-split="drop-b"]')
    # At once: held as they stand. Nothing is greyed for the moment the engine takes, and nothing takes a press.
    assert bar.ev("[debugSplit.busy, debugSplit.host.classList.contains('dbg-closing')]") == [True, True]
    assert bar.ev(held) == [True, True, "none"], bar.ev(held)
    assert bar.ev(greyed) == before, "a split being closed is greyed"
    assert bar.ev("[...debugSplit.host.children].every(part => getComputedStyle(part).pointerEvents === 'none')")
    # What a half says meanwhile draws nothing.
    bar.ev("drawDebugSplit(), drawDebugBar(), true")
    assert bar.ev(f"[debugBar.classList.contains('dbg-split-on'), {greyed}]") == [True, before]
    bar.settled()
    bar.ev("engine.wait = 0, true")
    assert bar.ev("[debugSplit, document.getElementById('debugsplit'), debugBar.classList.contains('dbg-split-on')]") == [None, None, False]
    assert bar.note() == "Branch B closed · A is the timeline", bar.note()
    # The one screen looks where the kept half was looking.
    assert bar.ev("[cam.x, cam.scale]") == [333, 3], bar.ev("[cam.x, cam.scale]")

    # A half that never says it is there is not waited on for ever: the two
    # screens are shown as they are when the wait is up.
    bar.ev("(() => { window.realReady = debugSplitReady; debugSplitReady = () => {}; shownWith.length = 0; return true; })()")
    began = time.time()
    bar.branch(wait=False)
    bar.ev("new Promise(done => setTimeout(() => done(true), 600))")
    assert bar.ev("[debugSplit.shown, debugHeld]") == [False, True]
    bar.until("debugSplit.shown && !debugHeld && !debugMoving", "the split is shown when the wait is up", seconds=12)
    waited = time.time() - began
    patience = bar.ev("DEBUG_SPLIT_WAIT_MS")
    assert patience / 1000 - 0.5 <= waited, waited
    # The document gives the wait the script uses.
    said = f"after {patience // 1000} s the two are shown as they are"
    assert said in doc, f"docs/SIM_DEBUGGER.md no longer says: {said}"
    bar.ev("debugSplitReady = realReady, true")
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the branch is dropped")

    # A browser that takes a move and never makes it (a window it is not
    # painting) does not keep the change, nor the word that the move is over.
    # Skipping it refuses its `ready`, as a browser does, and that must not
    # reach the console as an error nobody caught.
    bar.ev("document.startViewTransition = () => { let refuse;"
           " const ready = new Promise((_, no) => { refuse = no; });"
           " return {ready, finished: new Promise(() => {}),"
           " skipTransition() { refuse(new DOMException('Transition was skipped', 'AbortError')); }}; }, true")
    began = time.time()
    bar.branch(wait=False)
    bar.until("debugSplit && debugSplit.shown && !debugHeld", "the two screens are shown though the browser never made the move")
    # (A window that is hidden is asked for no move at all, and has none to wait on.)
    seen = not bar.ev("document.hidden")
    assert bar.ev("[debugMoving, debugBar.classList.contains('dbg-split-on'), getComputedStyle(debugSplit.host).opacity]") == [seen, True, "1"]
    bar.until("!debugMoving", "the move is over though the browser never ended it")
    assert time.time() - began < 6, "the change waited on the browser"
    assert bar.ev("[debugBar.style.viewTransitionName, document.documentElement.classList.contains('dbg-swapping')]") == ["", False]
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the branch is dropped")
    bar.ev("delete document.startViewTransition, true")

    # Someone who has asked for less motion gets the change made, and no move.
    bar.dev.call("Emulation.setEmulatedMedia", {"features": [{"name": "prefers-reduced-motion", "value": "reduce"}]})
    bar.until("matchMedia('(prefers-reduced-motion: reduce)').matches", "less motion is asked for")
    bar.ev("(() => { window.moves = 0; const begin = document.startViewTransition.bind(document);"
           " document.startViewTransition = (...given) => { moves++; return begin(...given); }; return true; })()")
    bar.branch()
    assert bar.ev("[debugSplit.shown, moves]") == [True, 0]
    bar.click('[data-dbg-split="drop-a"]')
    bar.until("!debugSplit", "the branch is dropped")
    assert bar.ev("moves") == 0
    bar.dev.call("Emulation.setEmulatedMedia", {"features": []})
    bar.until("!matchMedia('(prefers-reduced-motion: reduce)').matches", "motion is as it was")
    bar.branch()
    assert bar.ev("moves") == (1 if seen else 0), "one screen became two without a move"
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the branch is dropped")
    assert bar.ev("moves") == (2 if seen else 0), "two screens became one without a move"
    bar.ev("delete document.startViewTransition, debugSplitReveal = realReveal, true")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_windows_move_by_their_titles(bar: Bar) -> None:
    """A panel of the box, and what the box asks, are moved by pressing their title and dragging.

    Operator, 2026-11-22: "also, important - clicking and dragging on a
    window title allows for repositioning".
    """
    box = ("(id => { const win = document.getElementById(id); if (win.hidden) return null;"
           " const at = win.getBoundingClientRect(); return [Math.round(at.left), Math.round(at.top), Math.round(at.width), Math.round(at.height)]; })")
    # Under its button, or as near under it as the box's right end lets it be.
    under = ("(id => { const win = document.getElementById(id).getBoundingClientRect(), box = debugBar.getBoundingClientRect(),"
             " from = document.querySelector(`[data-dbg-pop=\"${id.slice(8)}\"]`).getBoundingClientRect();"
             " const left = Math.max(box.left + 8, Math.min(from.left, box.right - win.width - 8));"
             " return Math.round(win.top - from.bottom) === 6 && Math.abs(win.left - left) <= 1; })")

    def near(found, wanted) -> bool:
        """The same place, to the pixel a pointer's own rounding allows."""
        return found is not None and all(abs(a - b) <= 1 for a, b in zip(found, wanted))

    def drag(win: str, dx: int, dy: int, let_go: bool = True) -> None:
        """Press the window's title, take the pointer somewhere, and let go."""
        bar.ev(f"(() => {{ const title = document.getElementById('{win}').firstElementChild, at = title.getBoundingClientRect();"
               " const x = at.left + 40, y = at.top + 8, said = (kind, to, px, py) => to.dispatchEvent(new PointerEvent(kind,"
               " {bubbles: true, cancelable: true, pointerId: 5, button: 0, clientX: px, clientY: py}));"
               f" said('pointerdown', title, x, y); said('pointermove', window, x + {dx} / 2, y + {dy} / 2);"
               f" said('pointermove', window, x + {dx}, y + {dy});"
               + (f" said('pointerup', window, x + {dx}, y + {dy});" if let_go else "") + " return true; })()")

    assert bar.ev("debugSplit === null && debugPopOpen === null")
    # Save points open at the right end of the box, and are taken left.
    for name, across in (("layers", 140), ("breaks", 140), ("saves", -140)):
        win = f"dbg-pop-{name}"
        bar.click(f'[data-dbg-pop="{name}"]')
        assert bar.ev(f"{under}('{win}')"), f"{name} does not open under its button"
        # Its title is what it is held by, and says so to the pointer.
        assert bar.ev(f"(() => {{ const title = document.getElementById('{win}').firstElementChild;"
                      " return [title.tagName, getComputedStyle(title).cursor]; })()") == ["H4", "grab"]
        before = bar.ev(f"{box}('{win}')")
        # A press that does not travel is a click: nothing moves.
        drag(win, 1, 1)
        assert bar.ev(f"{box}('{win}')") == before and bar.ev("Object.keys(debugWindowPlace)") == []
        # Dragged, it goes where the pointer went, and shows it is held until it is let go of.
        drag(win, across, 90, let_go=False)
        assert bar.ev(f"document.getElementById('{win}').classList.contains('dbg-moving')")
        bar.ev("window.dispatchEvent(new PointerEvent('pointerup', {pointerId: 5})), true")
        after = bar.ev(f"{box}('{win}')")
        assert near(after, [before[0] + across, before[1] + 90, before[2], before[3]]), (before, after)
        assert bar.ev(f"document.getElementById('{win}').classList.contains('dbg-moving')") is False
        # It stays there when the box is drawn again, and opens there again.
        bar.ev("drawDebugBar(), true")
        assert bar.ev(f"{box}('{win}')") == after
        bar.click(f'[data-dbg-pop="{name}"]')
        assert bar.ev(f"{box}('{win}')") is None
        bar.click(f'[data-dbg-pop="{name}"]')
        assert bar.ev(f"{box}('{win}')") == after
        # It cannot be taken out of the window, nor its title out of reach.
        drag(win, 5000, 5000)
        kept_in = bar.ev(f"{box}('{win}')")
        assert kept_in[0] + kept_in[2] <= bar.ev("innerWidth") and kept_in[1] <= bar.ev("innerHeight") - 44, kept_in
        drag(win, -9000, -9000)
        kept_in = bar.ev(f"{box}('{win}')")
        assert kept_in[0] >= 0 and kept_in[1] >= 0, kept_in
        # A double click on its title puts it back under its button.
        bar.ev(f"document.getElementById('{win}').firstElementChild.dispatchEvent(new MouseEvent('dblclick', {{bubbles: true}})), true")
        assert bar.ev(f"{under}('{win}')") and bar.ev("Object.keys(debugWindowPlace)") == []
        bar.click(f'[data-dbg-pop="{name}"]')
    # Only the title: a press on the rest of a panel moves nothing.
    bar.click('[data-dbg-pop="breaks"]')
    before = bar.ev(f"{box}('dbg-pop-breaks')")
    bar.ev("(() => { const text = document.querySelector('#dbg-pop-breaks p'), at = text.getBoundingClientRect();"
           " for (const [kind, to, x] of [['pointerdown', text, 0], ['pointermove', window, 80], ['pointerup', window, 80]])"
           "   to.dispatchEvent(new PointerEvent(kind, {bubbles: true, pointerId: 6, button: 0, clientX: at.left + 5 + x, clientY: at.top + 5}));"
           " return true; })()")
    assert bar.ev(f"{box}('dbg-pop-breaks')") == before
    bar.click('[data-dbg-pop="breaks"]')

    # What the box asks is a window too. Each of its two questions keeps its
    # own place: the one about another Civ AI on the one timeline, moved, is
    # not where the one about a new branch then opens.
    bar.ev("(() => { const select = document.getElementById('dbg-agent');"
           " select.value = [...select.options].find(option => option.value !== debugStrategy()).value;"
           " select.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    assert bar.ev("debugAsk.kind") == "switch"
    before = bar.ev(f"{box}('dbg-ask')")
    drag("dbg-ask", 200, 120)
    assert near(bar.ev(f"{box}('dbg-ask')")[:2], [before[0] + 200, before[1] + 120])
    assert bar.ev("debugAsk.kind") == "switch", "moving the question answered it"
    bar.click('#dbg-ask [data-dbg-ask="close"]')
    bar.click('[data-dbg="split"]')
    assert bar.ev("debugAsk") == {"kind": "branch"}
    assert bar.ev("(() => { const from = document.querySelector('#debugbar [data-dbg=\"split\"]').getBoundingClientRect(),"
                  " at = document.getElementById('dbg-ask').getBoundingClientRect(); return Math.round(at.top - from.bottom); })()") == 6
    # Moved over the map, it is still asked, and is answered where it stands.
    before = bar.ev(f"{box}('dbg-ask')")
    # To the side that has room: Branch stands under the open turn's marker,
    # which is far along a timeline that is nearly played out.
    across = 300 if before[0] + before[2] + 300 <= bar.ev("innerWidth") else -300
    drag("dbg-ask", across, 200)
    after = bar.ev(f"{box}('dbg-ask')")
    assert near(after[:2], [before[0] + across, before[1] + 200]), (before, after, bar.ev("[innerWidth, innerHeight, debugWindowPlace]"))
    assert bar.ev("debugAsk") == {"kind": "branch"}
    bar.click('#dbg-ask [data-dbg-ask="seat"][value="stock"]')
    bar.until("debugSplit && debugSplit.panes.b.frame.contentWindow.eval('engine.seat') === 'stock'", "the branch is made from the moved question")
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "the branch is dropped")
    bar.ev("for (const key of Object.keys(debugWindowPlace)) delete debugWindowPlace[key]; true")
def check_autosearch(bar: Bar, address: str) -> None:
    """Autosearch: the button, its panel, a search played on copies of the engine, and the line it found played on the page.

    Operator, 2026-11-22: "build out autosearch button in the ai debugger.
    make it a bit bigger than the others. autosearch should allow use to use
    some fraction of the cores of this machine to each run a search up and
    down the timeline. allow a reasonable objective function to be chosen.
    score or prod or city or fpt or gpt".

    The toy's score rises by two a turn under `stock` and by one under
    `jack`, so the best line there is from any turn is `stock` alone.
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    bar.dev.call("Page.navigate", {"url": f"{address}{ONE_TIMELINE}"})
    bar.until(f"{ready} && location.search === '{ONE_TIMELINE}' && state === null", "the one timeline, loaded again")
    # A walk back puts the score back with the world, as the real engine does.
    bar.ev("localStorage.removeItem('civvis-debug-search-v1'), localStorage.removeItem('civvis-debug-search-v2'), engine.scores = {[engine.turn]: engine.score}, render(engineState()), true")
    for turn in (2, 3, 4):
        bar.click('[data-dbg="next"]')
        bar.idle(f"state.turn === {turn}", f"turn {turn} is played")
    start, score = 4, bar.ev("engine.score")
    forked = "engine.sent.filter(call => call.path.startsWith('/debug?fork='))"
    copies = "engine.sent.filter(call => call.path === '/forks').map(call => call.body.count)"
    pick = lambda field, value: bar.ev(
        f"(() => {{ const held = document.getElementById('dbg-search-{field}'); held.value = '{value}';"
        " held.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    shown = "!document.getElementById('dbg-search').hidden"
    over = "!!debugSearch && !debugSearch.live"

    # The button stands with Layers and Breakpoints, after them, and is a
    # size larger than any other tool at either end of the deck. Auto-play
    # is the one exception in depth: the operator made it 60% deeper than the
    # tools (2026-11-26: "make the autoplay button 60% deeper please"), 42px,
    # and its type stays the deck's.
    sizes = bar.ev("(() => { const mine = document.querySelector('[data-dbg-search=\"open\"]');"
                   " const run = document.querySelector('#debugbar [data-dbg=\"autoplay\"]');"
                   " const tools = [...document.querySelectorAll('#debugbar .dbg-cluster button')].filter(held => held !== mine && held.offsetParent);"
                   " const tall = held => held.getBoundingClientRect().height, type = held => parseFloat(getComputedStyle(held).fontSize);"
                   " return {mine: [tall(mine), type(mine)], most: [Math.max(...tools.filter(held => held !== run).map(tall)), Math.max(...tools.map(type))],"
                   " run: tall(run), word: mine.textContent.trim(), after: mine.previousElementSibling.dataset.dbgPop,"
                   " side: !!mine.closest('.dbg-left .dbg-cluster')}; })()")
    assert sizes["mine"][0] > sizes["most"][0] and sizes["mine"][1] > sizes["most"][1], sizes
    assert round(sizes["run"]) == 42, sizes
    assert (sizes["word"], sizes["after"], sizes["side"]) == ("Autosearch", "breaks", True), sizes

    # Its panel: what to make the most of, in the operator's order first, how
    # far ahead, and how much of this computer, from one core to all of them.
    bar.click('[data-dbg-search="open"]')
    assert bar.ev(shown)
    options = lambda field: bar.ev(f"[...document.getElementById('dbg-search-{field}').options].map(held => [held.value, held.textContent])")
    # The four lists it is judged by (operator 2026-11-23): what the seat
    # Needs, Must Avoid, Wants and Doesn't Want. It opens on win, do not
    # lose, and the most score.
    lists = bar.ev("[...document.querySelectorAll('#dbg-search-lists .dbg-search-list')].map(list => [list.dataset.list,"
                   " [...list.querySelectorAll('.dbg-search-term')].map(row => [...row.querySelectorAll('select, input')].map(field => field.value))])")
    assert lists == [["need", [["won", "==", "1", "end"]]], ["avoid", [["lost", "==", "1", "always"]]],
                     ["want", [["score", "1"]]], ["dont_want", []]], lists
    # What each line is about can be read: the menus were squeezed to "W" and "L".
    assert bar.ev("Math.min(...[...document.querySelectorAll('#dbg-search-lists [data-term=key]')].map(menu => menu.offsetWidth))") >= 100
    assert bar.ev("document.querySelector('#dbg-search-lists [data-term=value]').selectedOptions[0].textContent") == "yes"
    # A term is added, read as it is typed, and taken out again.
    bar.click('#dbg-search [data-dbg-search="add"][value="dont_want"]')
    term = "document.querySelector('#dbg-search-lists [data-list=dont_want] [data-term={}]')".format
    bar.ev(f"(() => {{ const key = {term('key')}; key.value = 'yields.faith'; key.dispatchEvent(new Event('change', {{bubbles: true}})); return true; }})()")
    bar.ev(f"(() => {{ const weight = {term('weight')}; weight.value = '2'; weight.dispatchEvent(new Event('change', {{bubbles: true}})); return true; }})()")
    assert bar.ev("debugSearchSet.lists.dont_want") == [{"key": "yields.faith", "weight": 2}]
    assert bar.ev("JSON.parse(localStorage.getItem('civvis-debug-search-v2')).lists.dont_want") == [{"key": "yields.faith", "weight": 2}]
    bar.click('#dbg-search [data-dbg-search="remove"][data-list="dont_want"]')
    assert bar.ev("debugSearchSet.lists.dont_want") == []
    cores = bar.ev("Math.min(64, navigator.hardwareConcurrency || 4)")
    offered = options("cores")
    assert offered[0][1] == f"1 of {cores} cores", offered
    assert cores == 1 or offered[-1] == ["1", f"{cores} of {cores} cores · all"], offered
    assert bar.ev("['turns', 'cores'].map(field => document.getElementById('dbg-search-' + field).value)")[:1] == ["30"]
    assert bar.ev("document.getElementById('dbg-search-half').hidden") is True
    about = bar.ev("document.getElementById('dbg-search-about').textContent")
    assert about.startswith(f"From turn {start}: which Civ AIs should play your civilization, and when, to meet these lists by turn {start + 30}?"), about
    # A panel of the deck that opens takes its place, and it takes theirs.
    bar.click('[data-dbg-pop="layers"]')
    assert bar.ev(f"[{shown}, debugPopOpen]") == [False, "layers"]
    bar.click('[data-dbg-search="open"]')
    assert bar.ev(f"[{shown}, debugPopOpen]") == [True, None]
    # It is a window as they are (`check_windows_move_by_their_titles`): it
    # opens under its button, is moved by its title, stays where it was put
    # when it is drawn again, and a double click on the title puts it back.
    place = ("(() => { const at = document.getElementById('dbg-search').getBoundingClientRect(),"
             " from = document.querySelector('[data-dbg-search=\"open\"]').getBoundingClientRect();"
             " return [Math.round(at.left - from.left), Math.round(at.top - from.bottom)]; })()")
    under = lambda at: abs(at[0]) <= 1 and at[1] == 6
    home = bar.ev(place)
    assert under(home), home
    assert bar.ev("(() => { const title = document.getElementById('dbg-search').firstElementChild;"
                  " return [title.tagName, title.textContent, getComputedStyle(title).cursor]; })()") == ["H4", "Autosearch", "grab"]
    bar.ev("(() => { const title = document.getElementById('dbg-search').firstElementChild, at = title.getBoundingClientRect();"
           " const x = at.left + 40, y = at.top + 8, said = (kind, to, px, py) => to.dispatchEvent(new PointerEvent(kind,"
           " {bubbles: true, cancelable: true, pointerId: 7, button: 0, clientX: px, clientY: py}));"
           " said('pointerdown', title, x, y); said('pointermove', window, x + 60, y + 40); said('pointermove', window, x + 120, y + 80);"
           " said('pointerup', window, x + 120, y + 80); return true; })()")
    moved = bar.ev(place)
    assert abs(moved[0] - home[0] - 120) <= 1 and abs(moved[1] - home[1] - 80) <= 1, (home, moved)
    bar.ev("drawDebugBar(), true")
    assert bar.ev(place) == moved and bar.ev("Object.keys(debugWindowPlace)") == ["dbg-search"]
    bar.ev("document.getElementById('dbg-search').firstElementChild.dispatchEvent(new MouseEvent('dblclick', {bubbles: true})), true")
    assert under(bar.ev(place)) and bar.ev("Object.keys(debugWindowPlace)") == []

    # A search: ten turns on, on a quarter of the cores. Every copy is asked
    # to forget the page's breakpoints and stand on the turn the search
    # begins on, and a copy of the game itself is not asked to `remember`.
    pick("turns", 10)
    pick("cores", 0.25)
    # A quarter of the cores, rounded as the page rounds it (a half goes up).
    asked = max(1, int(cores * 0.25 + 0.5))
    bar.forget()
    bar.click('#dbg-search [data-dbg-search="go"]')
    bar.until(over, "the search ends", seconds=60)
    found = bar.ev("({state: debugSearch.state, best: debugSearch.report.best.plan, value: debugSearch.report.best.verdict.want[0],"
                   " alone: debugSearch.report.baseline.plan, was: debugSearch.report.baseline.verdict.want[0],"
                   " last: debugSearch.report.best.last, futures: debugSearch.futures, cores: debugSearch.cores})")
    assert found["state"] == "done", bar.ev("debugSearch.note")
    assert (found["best"], found["value"], found["last"]) == ([[start, "stock"]], score + 20, start + 10), found
    assert (found["alone"], found["was"], found["cores"]) == ([[start, "jack"]], score + 10, asked), found
    # The page's own game was asked nothing, and stands where it stood.
    assert bar.sent() == [] and bar.ev("[state.turn, engine.turn, engine.score]") == [start, start, score], bar.sent()
    # The copies were made once and let go when it ended.
    assert bar.ev(copies) == [asked, 0], bar.ev(copies)
    first = bar.ev(f"{forked}.filter(call => call.path === '/debug?fork=1').slice(0, 3).map(call => [call.body.op, call.body.turn ?? null])")
    assert first == [["breakpoints", None], ["objective", None], ["jump", start]], first
    # Each copy reads the four lists the panel was set to, and the climb is
    # the engine's: begun with them, asked for each line, told what each
    # came to, and let go when the search ended.
    assert bar.ev(f"{forked}.find(call => call.body.op === 'objective').body.objective") == {
        "need": [{"seat": 0, "key": "won", "test": "==", "value": 1, "when": "end"}],
        "avoid": [{"seat": 0, "key": "lost", "test": "==", "value": 1, "when": "always"}],
        "want": [{"seat": 0, "key": "score", "weight": 1}], "dont_want": []}
    climbed = bar.ev("engine.sent.filter(call => call.path === '/autosearch').map(call => call.body.op)")
    assert climbed[0] == "begin" and climbed[-1] == "end" and climbed.count("took") == found["futures"], climbed
    begun = bar.ev("engine.sent.find(call => call.path === '/autosearch').body")
    assert (begun["from"], begun["end"], begun["seated"], begun["forks"]) == (start, start + 10, "jack", asked), begun
    assert bar.ev(f"{forked}.every(call => call.body.lean === true)")
    assert bar.ev(f"{forked}.some(call => call.body.op === 'remember')") is False
    plays = bar.ev(f"{forked}.filter(call => call.body.op === 'play').map(call => [call.body.turns, call.body.strategy])")
    assert plays and all(1 <= turns <= 5 and agent in ("jack", "stock") for turns, agent in plays), plays
    # Each line is walked back to with the Civ AI that holds its turn named.
    walks = bar.ev(f"{forked}.filter(call => call.body.op === 'jump' && call.body.strategy).map(call => call.body.turn)")
    assert walks and all(start <= turn < start + 10 for turn in walks), walks
    assert found["futures"] > 2, "only the Civ AIs alone were played: the climb around the best of them never began"

    # What the panel says of it: the line, what it comes to beside the Civ AI
    # seated, the two of them over the turns, and each Civ AI alone.
    said = bar.ev("document.getElementById('dbg-search-best').textContent")
    gain = bar.ev(f"debugSearchPercent(100 * 10 / Math.max(1, {score + 10}))")
    assert said == (f"Best found: SCORE {score + 20} on turn {start + 10}, {gain} on your Wants compared with Jack alone "
                    f"(SCORE {score + 10})."), said
    # Nobody wins in ten turns, which is said as that; what any other Need
    # that no future meets says is that none of these Civ AIs can do it.
    front = "document.getElementById('dbg-search-front').textContent"
    assert bar.ev(front) == f"No future wins the game by turn {start + 10}, so the best is picked by your Wants.", bar.ev(front)
    assert bar.ev("""[["won", "cities"], ["won"], ["score"]].map(needs => debugSearchNoWin(
        {need: needs.map(key => ({key, test: "==", value: 1})), avoid: [{key: "lost", test: "==", value: 1}]}, {verdict: {avoid: [true]}}))""") == [False, True, False]
    assert bar.ev("""[[[true], [true]], [[true, false], [false]]].map(([need, avoid]) => debugSearchVerdict(
        {objective: {need, avoid}}, {verdict: {need, avoid}}))""") == ["meets your Need and breaks no Must avoid", "meets 1 of your 2 Needs and breaks 1 of 1 Must avoid"]
    assert bar.ev("document.getElementById('dbg-search-lone').textContent") == f"Each Civ AI playing alone, by Score on turn {start + 10} (yours in gold):"
    assert bar.ev("document.getElementById('dbg-search-status').textContent").startswith("Done in "), "the search does not say it is done"
    assert bar.ev("[...document.querySelectorAll('#dbg-search-plan span')].map(held => held.textContent)") == [f"Turn {start} Stock"]
    drawn = bar.ev("(() => { const chart = document.querySelector('#dbg-search-chart svg');"
                   " return [chart.querySelectorAll('path').length, chart.querySelectorAll('circle').length,"
                   " [...chart.querySelectorAll('text.dbg-value')].map(held => held.textContent),"
                   " [...document.querySelectorAll('#dbg-search-key span')].map(held => held.textContent)]; })()")
    assert drawn == [2, 2, [str(score + 10), str(score + 20)], ["Best plan", "Jack alone"]], drawn
    table = bar.ev("[...document.querySelectorAll('#dbg-search-table span')].map(held => held.textContent)")
    assert table == ["Stock", str(score + 20), "Jack", str(score + 10)], table
    assert bar.ev("document.getElementById('dbg-search-count').textContent") == ""
    # The turn under the pointer is read off the chart, and under the keys.
    bar.ev("(() => { const chart = document.querySelector('#dbg-search-chart svg'); chart.focus();"
           " chart.dispatchEvent(new KeyboardEvent('keydown', {key: 'ArrowLeft', bubbles: true})); return true; })()")
    tip = bar.ev("[...document.querySelectorAll('#dbg-search-chart .dbg-search-tip div')].map(held => held.textContent)")
    assert tip == [f"Turn {start + 9}", f"{score + 18}Best plan", f"{score + 9}Jack alone"], tip

    # Played: this timeline walks back to the turn the search began on with
    # the line's Civ AI named, plays the line out, and says what the seat has
    # beside what the search read.
    bar.forget()
    bar.click('#dbg-search [data-dbg-search="play"][value="here"]')
    bar.until("debugSearch.playing === null && !!debugSearch.said", "the line is played", seconds=60)
    ops = [[call["op"], call.get("turn"), call.get("strategy")] for call in bar.sent()]
    assert ops == [["jump", start, "stock"]] + [["step", None, "stock"]] * 10, ops
    done = f"Played to turn {start + 10}: SCORE {score + 20}, as found"
    assert bar.ev("[debugSearch.said, document.getElementById('dbg-note').textContent, state.turn, engine.score,"
                  " document.getElementById('autoplaystrategy').value]") == [done, done, start + 10, score + 20, "stock"]
    # A line that does not come to what was found says so.
    bar.ev("debugSearch.report.best.verdict.want[0] += 1, true")
    bar.click('#dbg-search [data-dbg-search="play"][value="here"]')
    bar.until(f"debugSearch.playing === null && debugSearch.said !== {json.dumps(done)}", "the line is played again", seconds=60)
    assert bar.ev("debugSearch.said") == f"Played to turn {start + 10}: SCORE {score + 20}, not the {score + 21} found"
    # Played from a turn that is no longer the world that was searched, it is refused.
    bar.ev("debugSearch.print = -1, true")
    bar.click('#dbg-search [data-dbg-search="play"][value="here"]')
    bar.until("debugSearch.playing === null && debugSearch.said.includes('no longer the world')", "another world is not played on")

    # Stopped by hand: the same button, and the copies are let go at once.
    # Slowed enough that a busy computer presses Stop before it is done.
    bar.ev("engine.sent.length = 0, forks.wait = 160, true")
    bar.click('#dbg-search [data-dbg-search="go"]')
    bar.until("debugSearch.state === 'running' && debugSearch.futures > 0", "a slowed search is on its way", seconds=60)
    assert bar.ev("[document.querySelector('#dbg-search [data-dbg-search=\"go\"]').textContent,"
                  " document.getElementById('dbg-search-run').hidden, document.querySelectorAll('#dbg-search-heads i').length,"
                  " document.getElementById('dbg-search-count').textContent !== '']") == ["⏹\ufe0e Stop", False, asked, True]
    # The panel put away, the search goes on and the button counts it.
    bar.ev("document.getElementById('dbg-search').dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})), true")
    assert bar.ev(f"[{shown}, debugSearch.live, document.querySelector('[data-dbg-search=\"open\"]').classList.contains('on')]") == [False, True, True]
    bar.click('[data-dbg-search="open"]')
    bar.click('#dbg-search [data-dbg-search="go"]')
    assert bar.ev("[debugSearch.live, debugSearch.state]") == [False, "stopped"]
    bar.until(f"JSON.stringify({copies}) === '[{asked},0]' && forks.held.length === 0", "a stopped search lets its copies go")
    assert bar.ev("document.getElementById('dbg-search-status').textContent").startswith("Stopped after ")
    bar.ev("forks.wait = 0, true")

    # An engine that cannot be copied has no cores to search with, and says so.
    bar.ev("forks.refuse = '/forks returned HTTP 404', true")
    bar.click('#dbg-search [data-dbg-search="go"]')
    bar.until("debugSearch.state === 'failed'", "an engine with no forks is not searched")
    refusal = bar.ev("document.getElementById('dbg-search-status').textContent")
    assert refusal.endswith("the downloaded program cannot make them. It runs on civvis.ai, in the browser") and "404" not in refusal, refusal
    assert bar.ev("document.getElementById('dbg-search-found').hidden") is True
    bar.ev("forks.refuse = null, true")

    # Two tracks: the search begins from the half that is picked, on copies
    # of that half, which are asked to keep their agents from there on.
    turn = bar.ev("state.turn")
    reported = (f"debugSplit && ['a', 'b'].every(letter => debugSplit.panes[letter].turn === {turn} && debugSplit.panes[letter].numbers"
                " && debugSplit.panes[letter].marks) && !!debugSplitDeck() && debugSplitDeck().idle")
    bar.branch()
    bar.until(reported, "both halves say where they stand")
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    sent = lambda letter: bar.ev(half(letter, json.dumps(
        "engine.sent.filter(call => call.path === '/debug' && call.body.op !== 'status').map(call => [call.body.op, call.body.strategy ?? call.body.from ?? null])")))
    # Each half is seated by the host: A with jack, to set beside the line.
    bar.ev("debugSplitSeat('a', 'jack'), debugSplitSeat('b', 'jack'), true")
    bar.until(half("a", "'engine.seat'") + " === 'jack' && " + half("b", "'engine.seat'") + " === 'jack' && debugSplitDeck().idle", "both halves seat jack")
    assert bar.ev(shown), "the panel is the box's own, and stays up when the timeline is branched"
    assert bar.ev("[document.getElementById('dbg-search-half').hidden, [...document.getElementById('dbg-search-half').options].map(held => held.textContent)]") == \
        [False, [f"A · turn {turn} · Jack", f"B · turn {turn} · Jack"]]
    pick("half", "b")
    base = bar.ev(half("b", "'engine.score'"))
    for letter in ("a", "b"):
        bar.ev(half(letter, "'engine.sent.length = 0, true'"))
    bar.ev("engine.sent.length = 0, true")
    bar.click('#dbg-search [data-dbg-search="go"]')
    bar.until(over, "the search from B ends", seconds=60)
    assert bar.ev("[debugSearch.state, debugSearch.letter, debugSearch.pane === debugSplit.panes.b.id, debugSearch.report.best.plan,"
                  " debugSearch.report.best.verdict.want[0]]") == \
        ["done", "b", True, [[turn, "stock"]], base + 20], bar.ev("debugSearch.note")
    assert bar.ev(f"{forked}.every(call => call.path.endsWith('&pane=' + debugSplit.panes.b.id))")
    assert bar.ev(f"{forked}.filter(call => call.body.op === 'remember').length") == asked
    # Neither half was asked anything while it was searched.
    assert sent("a") == [] and sent("b") == [], (sent("a"), sent("b"))
    words = bar.ev("[...document.querySelectorAll('#dbg-search-play button')].map(held => [held.textContent, held.disabled])")
    assert words == [["▶ Play it in A", False], ["▶ Play it in B", False]], words
    # Played in the other half: A is made a copy of B, walks back to the turn
    # and plays the line, each Civ AI of it said to the host as it sits down.
    # B, locked to it, plays the same turns under its own.
    bar.click('#dbg-search [data-dbg-search="play"][value="a"]')
    bar.until("debugSearch.playing === null && !!debugSearch.said", "the line is played in A", seconds=60)
    assert bar.ev("debugSearch.said") == f"Played to turn {turn + 10}: SCORE {base + 20}, as found"
    played_a = sent("a")
    assert played_a[:2] == [["copy", bar.ev("debugSplit.panes.b.id")], ["jump", "stock"]], played_a
    assert played_a[2:] == [["step", "stock"]] * 10, played_a
    bar.until(f"debugSplit.panes.a.turn === {turn + 10} && debugSplit.panes.b.turn === {turn + 10} && debugSplitDeck().idle", "B plays the same turns")
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy]") == ["stock", "jack"]
    assert [bar.ev(half(letter, "'engine.score'")) for letter in ("a", "b")] == [base + 20, base + 10]
    assert all(op == ["step", "jack"] for op in sent("b") if op[0] == "step") and len([op for op in sent("b") if op[0] == "step"]) == 10, sent("b")

    # Unlocked, each half has a panel of its own, and Autosearch on it is the
    # host's, begun from that half.
    bar.ev("debugSearchShow(false), true")
    bar.click("[data-dbg-lock]")
    for letter in ("b", "a"):
        bar.until(half(letter, "'debugBar && !debugBar.hidden && getComputedStyle(debugBar).display !== \"none\"'"), f"{letter.upper()}'s own panel is up")
        bar.ev(half(letter, "'document.querySelector(\"[data-dbg-search=open]\").click(), true'"))
        bar.until(f"{shown} && debugSearchSet.half === '{letter}'", f"Autosearch on {letter.upper()}'s panel opens the host's, from {letter.upper()}")
        assert bar.ev(half(letter, "'document.getElementById(\"dbg-search\").hidden'")) is True
        bar.ev("debugSearchShow(false), true")
    # A branch closed since the search: its line is another world's to play.
    bar.ev("debugSearchShow(true), true")
    bar.click('[data-dbg-split="drop-b"]')
    bar.until("!debugSplit", "B is dropped")
    assert bar.ev("[...document.querySelectorAll('#dbg-search-play button')].map(held => [held.value, held.disabled])") == [["here", True]]
    assert "search again" in bar.ev("document.getElementById('dbg-search-play').textContent")
    # A new game lets go of the search and of what it found.
    bar.ev("engine.seed += 1, render(engineState()), true")
    assert bar.ev("[debugSearch, document.getElementById('dbg-search-found').hidden]") == [None, True]
    bar.ev("debugSearchShow(false), true")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_doctor_strange(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS: the same split, shown as two worlds under the tree of their timeline.

    Operator, 2026-11-23: "it will have a scrolling guitar hero setup. where
    the timeline we are on and following is center screen. forward in time is
    up. forward will branch out more in the tree. bottom left quad and bottom
    right quad, roughly are our world to compare. 2 simulatoins. this is
    limited at 2 for this demo."

    Operator, 2026-11-24: "branches should be labeled with their series of
    player strategies. like MoonshotMaven-150-JackOfAllTrades-160-MoonshotMaven",
    "when we branch, we should select the player strategy and make the
    branch. in one step", "highlight a box in the lower part of the screen
    with the color of the branch. each box should have an exit to close the
    box. the boxes should somewhat automatically resize and the divide",
    "Play button should say Play Time and alternate to Pause Time", "The
    cursor over a world on the bottom should highlight that world's line. we
    should also not spew random lines on the timeline. Move turn count up to
    the center line".
    """
    turns = lambda letters, turn: " && ".join(f"debugSplit.panes.{letter}.turn === {turn}" for letter in letters)
    both = lambda turn: turns("ab", turn)
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
    bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "the page, asked for as Doctor Strange's CIVVIS")
    assert bar.ev("[STRANGE, STRANGE_PANE, document.documentElement.classList.contains('strange')]") == [True, False, True]
    # The toy keeps each turn's score, as the engine keeps each turn's world.
    # The first part of this is the page with no future played ahead, so
    # that what is played is what is asked for; the futures come after.
    bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
    bar.settled()
    bar.until(f"debugSplit && debugSplit.shown && {both(1)} && strangeIdle() && !debugSplit.locked", "its two worlds are there")
    # The page opens on the best player strategy and the one to beat it with
    # (operator 2026-11-24: "our top strategy on the right and the challenger
    # on the left"): the picker rates Jack 1211 and Stock 1000, so B, on the
    # right, is Jack, and A, on the left and followed, is Stock. The worlds
    # are locked by the page, and the split's own lock is left open.
    assert bar.ev("[debugSplit.panes.a.strategy, debugSplit.panes.b.strategy, strange.locked, debugSplit.locked, strange.follow]") == \
        ["stock", "jack", True, False, "a"]
    bar.until("debugSplit.panes.a.frame.contentWindow.eval('engine.seat') === 'stock'", "A is seated with the challenger")
    # The two worlds are a box each under the line of the open turn, half
    # the width each (operator 2026-12-03: "on bottom lets show the top 1 in
    # the left third, the second in the middle third, and the third third
    # split hoirzontally with 3 on top and 4 below"; two share the width):
    # the line is the divide between the climb and the boxes, and each box
    # hangs from it under its name plate.
    # The sky they stand on is the whole window, the bar is unseen and the
    # strip between the halves is gone. Each half knows what it is a half
    # of, which is what puts its panels away, its own bar among them, and
    # its world minimap (not drawn either) and map controls (operator
    # 2026-11-26: "lets drop the minimap and controls thing from the maps
    # doctor stranges civ 6"). What
    # the page costs is in the top right corner, at the head of a column that
    # runs down the right of the upper half: the black swan and the Outcome
    # Tracker under it (operator 2026-11-26: "cpu and memory can go at the
    # top. then: "Predicted Paths""; 2026-12-03: "change defeat tracker to
    # Outcome Tracker"). The standings and the victory tracker are not up
    # there at all ("player hud and victory tracker should show on the top 2
    # large screens", "and not up top at all"). The worlds' table goes across
    # the top between the title and that column ("from the right side of the
    # upper left box to the left side of the resources/predicted paths
    # box"), and the climb is drawn under it.
    layout = bar.ev("""(() => {
      const box = letter => debugSplit.panes[letter].frame.getBoundingClientRect(), a = box("a"), b = box("b");
      const sky = document.getElementById("strange-sky").getBoundingClientRect(), line = strangeGeometry().cy;
      const card = name => document.querySelector(`#strange-hud .${name}`).getBoundingClientRect();
      const meter = card("strange-meter"), versus = card("strange-versus"), title = card("strange-title"), column = card("strange-right");
      const order = [...document.querySelector("#strange-hud .strange-right").children].map(held => held.className.split(" ")[0]);
      return {
        a: [a.left === 0, Math.round(a.top) === line + 34, Math.round(a.right) === Math.round(innerWidth / 2), Math.round(a.bottom) === innerHeight],
        b: [Math.round(b.right) === innerWidth, Math.round(b.top) === line + 34, Math.round(b.left) === Math.round(innerWidth / 2), Math.round(b.bottom) === innerHeight],
        alike: Math.round(a.width) === Math.round(b.width) && Math.round(a.height) === Math.round(b.height),
        roomy: a.height > innerHeight * .3 && a.width > innerWidth * .4 && line >= strange.floor,
        sky: [sky.left, sky.top, sky.width === innerWidth, sky.height === innerHeight],
        bar: getComputedStyle(debugBar).visibility,
        strip: getComputedStyle(debugSplit.host.querySelector(".dbg-divider")).display,
        meter: [meter.top < 40, meter.right > innerWidth - 40],
        versus: [versus.top < 40, versus.left > title.right, versus.right < column.left, strange.treeTop >= versus.bottom],
        column: [column.top < 40, column.right > innerWidth - 40, column.bottom <= line, meter.top === column.top,
          order.join(" ") === "strange-meter strange-swans strange-outcomes-card" && !document.querySelector("#strange-hud .strange-standings, #strange-hud .strange-victory")],
        halves: ["a", "b"].map(letter => debugSplit.panes[letter].frame.contentWindow.eval(
          "[STRANGE, STRANGE_PANE, document.documentElement.classList.contains('strange-pane'), getComputedStyle(debugBar).display," +
          " ...['.minimap-frame', '#map-controls-dock'].map(s => getComputedStyle(document.querySelector(s)).display)," +
          " !String(drawMini).includes('function drawMini')]")),
      };
    })()""")
    assert layout == {"a": [True] * 4, "b": [True] * 4, "alike": True, "roomy": True, "sky": [0, 0, True, True],
                      "bar": "hidden", "strip": "none", "meter": [True, True], "versus": [True] * 4, "column": [True] * 5,
                      "halves": [[False, True, True, "none", "none", "none", True]] * 2}, layout
    # The climb is painted (operator 2026-12-03: "the path movement instead
    # of a serac in to the future can be a climb of x acis turn and y axis
    # score (or whatever category is selected. all sort by same)"): under the
    # table and over the line, turns along it from the first, and a press on
    # it goes to the turn under the pointer, which off it is none.
    bar.until("strange.canvas.width === Math.round(innerWidth * Math.min(2, devicePixelRatio || 1)) && strange.cam === 1 && strange.climb",
              "the climb is painted")
    geometry = bar.ev("(() => { const g = strangeGeometry(), climb = strange.climb, plot = climb.plot;"
                      " return [plot.top >= strange.treeTop, plot.bottom < g.cy, plot.left > document.querySelector('#strange-hud .strange-title').getBoundingClientRect().right,"
                      " climb.low, strangeClimbTurn(plot.left, plot.top + 5) === climb.low, strangeClimbTurn(plot.right, plot.top + 5) === Math.round(climb.high),"
                      " strangeClimbTurn(plot.left, g.cy + 20), strangeClimbKey(), strange.sort]; })()")
    assert geometry == [True, True, True, 1, True, True, None, "score", {"key": "score", "down": True}], geometry
    words = ("[...document.querySelectorAll('#strange-hud [data-strange]')].filter(held => !held.parentElement.closest('[data-strange=\"numbers\"]'))"
             ".map(held => [held.dataset.strange, held.textContent.trim(), !!held.disabled])")
    said = {name: [text, off] for name, text, off in bar.ev(words) if name != "numbers"}
    # To the fork and Futures are gone (operator 2026-11-26: "please drop to
    # the fork and future to the end"): the steps come first under the title.
    # Create Branch is a picker: the open turn and each player strategy the
    # followed world does not seat. Before it, Following: every open world,
    # by its number (operator 2026-12-03: "switch the letter numbering to
    # numbering number (1, 2, 3, 4, etc)") and its name, and between the two Branch Next Best and
    # Branch 5 Next Best, which wait here: both of the toy's two strategies
    # have a world on turn 1 already. Each box has its exit. Under the title,
    # 2P Pangaea New Game and 6P Continents New Game.
    assert said == {"new2": ["2P Pangaea New Game", False], "new6": ["6P Continents New Game", False], "play": ["▶ Play Time", False], "first": ["Turn 1", True], "era-back": ["◀◀Era", True],
                    "back10": ["−10", True], "back1": ["−1", True], "on1": ["+1", False],
                    "on10": ["+10", False], "era-on": ["Era▶▶", False], "base": ["1 · Stock2 · Jack", False],
                    "next1": ["Branch Next Best", True], "next5": ["Branch 5 Next Best", True],
                    "branch": ["⑂ 1-(player strategy)1-Jack", False], "search": ["Autosearch", False],
                    "swan": ["🦢 Generate Black Swan", False], "swan-kind": ["AnyPandemicInstant nuclear war", False],
                    "omen": ["", False], "send": ["Send it", False], "scale": ["Log scale", False],
                    "say": ["The same game in each box, with a different AI playing it. Press Play Time to watch them part", False],
                    "follow-a": ["Following", True], "follow-b": ["Follow", False],
                    "close-a": ["✕", False], "close-b": ["✕", False],
                    "games": ["2", False], "turn": ["1", False], "limit": ["", False], "era": ["Ancient era", False]}, said
    # The timeline followed is picked before Create Branch (operator
    # 2026-11-25: "the option to branch in the simulator should be preceded
    # by a selection of the base timeline"; 2026-11-26: "change base timeline
    # to "following:"" and "change "branch: ..." to "Create Branch: then the
    # button. don't need "branch" on the button""): its picker stands over
    # Create Branch's, with only Branch Next Best and Branch 5 Next Best
    # between (operator 2026-11-26: "above the branch button"), on the
    # followed world, in that world's colour, and each says what it is on
    # its left.
    base = ("(() => { const base = document.querySelector('#strange-hud [data-strange=\"base\"]'),"
            " branch = document.querySelector('#strange-hud [data-strange=\"branch\"]');"
            " const [over, under] = [base.getBoundingClientRect(), branch.getBoundingClientRect()];"
            " const pair = document.querySelector('#strange-hud [data-strange=\"next1\"]').getBoundingClientRect();"
            " return [base.value, [...base.options].map(option => option.textContent), base.style.getPropertyValue('--strange-base'),"
            " getComputedStyle(base).borderLeftColor, base.closest('label').textContent.startsWith('Following:')"
            "  && branch.closest('label').textContent.startsWith('Create Branch:'),"
            " !!(base.compareDocumentPosition(branch) & Node.DOCUMENT_POSITION_FOLLOWING), over.bottom <= pair.top && pair.bottom <= under.top,"
            " pair.top - over.bottom < 12 && under.top - pair.bottom < 12,"
            " Math.round(over.left) >= Math.round(under.left), Math.round(over.right) === Math.round(under.right)]; })()")
    assert bar.ev(base) == ["a", ["1 · Stock", "2 · Jack"], "#ff8f6b", "rgb(255, 143, 107)", True, True, True, True, True, True], bar.ev(base)
    # A branch is named by who plays it, and its box is in its colour. The
    # turn is written on the line of the open turn, not at the foot of the window.
    names = "strange.order.map(letter => document.querySelector(`#strange-hud [data-strange-name=\"${letter}\"]`).textContent)"
    assert bar.ev(names) == ["Stock", "Jack"]
    # Home, Other (Charts/ until 2026-12-25) and CIVVIS stand over the title
    # in a strip of their own
    # (operator 2026-11-27: "make the top buttons Home, Charts/, and CIVVIS
    # and color code them appropriately ... maybe make the buttons above it a
    # bit different section"), in the site list's colours: Home and Charts/
    # blue, CIVVIS gold.
    top = bar.ev("(() => { const card = document.querySelector('#strange-hud .strange-title'), row = card.querySelector('.strange-top'),"
                 " title = card.querySelector(':scope > b'), seen = held => getComputedStyle(held);"
                 " return [[...row.children].map(held => [held.tagName, held.textContent, held.getAttribute('href'), held.target || null]),"
                 " row.getBoundingClientRect().bottom <= title.getBoundingClientRect().top, seen(row).borderBottomStyle,"
                 " [...row.children].map(held => seen(held).color),"
                 " seen(row.children[2]).backgroundImage.startsWith('linear-gradient')]; })()")
    assert top == [[["A", "Home", "home", "_top"], ["A", "Other", "charts/general/", "_top"], ["A", "CIVVIS", "./", "_top"]], True, "solid",
                   ["rgb(168, 216, 245)", "rgb(168, 216, 245)", "rgb(23, 19, 12)"], True], top
    # The title a size up again (operator 2026-11-26: "title can be a bit
    # bigger"; 2026-11-27: "Make the title line a bit bigger. and more
    # readable"), on one line inside its card; under it the two new games,
    # side by side, and then the steps: To the fork and Futures are gone.
    head = bar.ev("(() => { const card = document.querySelector('#strange-hud .strange-title'), title = card.querySelector(':scope > b'),"
                  " deck = card.querySelector('.strange-time'), size = parseFloat(getComputedStyle(title).fontSize), news = card.querySelector('.strange-news');"
                  " const box = held => held.getBoundingClientRect(), [two, six] = [...news.children].map(box);"
                  " return [Math.abs(size - Math.min(25, Math.max(17, innerWidth * .025))) < .5,"
                  " box(title).height < size * 1.6, title.scrollWidth <= title.clientWidth, deck.firstElementChild.className,"
                  " box(title).bottom <= box(news).top, box(news).bottom <= box(deck).top, Math.round(two.top) === Math.round(six.top) && two.right <= six.left,"
                  " [...news.querySelectorAll('button > span')].every(held => held.scrollWidth <= held.clientWidth),"
                  " !!card.querySelector('[data-strange=\"fork\"], [data-strange=\"futures\"]')]; })()")
    assert head == [True, True, True, "strange-steps", True, True, True, True, False], head
    # Each is a new game on its world: the page again, with no game named,
    # and the players and map its address names (`beta/shim.js`).
    assert bar.ev("['new2', 'new6'].map(name => { const held = document.querySelector(`#strange-hud [data-strange=\"${name}\"]`);"
                  " return strangeNewGameAddress(+held.dataset.players, held.dataset.map, 'https://civvis.ai/test/doctor-strange?game=7&shape=flat'); })") == [
        "https://civvis.ai/test/doctor-strange?shape=flat&players=2&map=pangaea",
        "https://civvis.ai/test/doctor-strange?shape=flat&players=6&map=continents"]
    inks = ("strange.order.map(letter => [strange.tint[letter], getComputedStyle(debugSplit.panes[letter].frame).borderLeftColor,"
            " getComputedStyle(document.querySelector(`#strange-hud [data-strange-world=\"${letter}\"]`)).borderTopColor])")
    assert bar.ev(inks) == [["#ff8f6b", "rgb(255, 143, 107)", "rgb(255, 143, 107)"], ["#6fd3e0", "rgb(111, 211, 224)", "rgb(111, 211, 224)"]]
    # The turn is written on the line, in a box that stands still (operator
    # 2026-12-10: "the turn box should not be jumping around so much. we
    # should have this fixed ... box stationary"): its left edge on the left
    # edge of the worlds' table, its foot on the line. It says the games
    # still being played, the turn and the era (the same day: "we should add
    # a N games x Turn 226/250 Modern Era format"); the list of the games
    # that are over, beside it, is put away while none is.
    assert bar.ev(TURN_BOX) == {"at": bar.ev(TURN_BOX)["at"], "says": ["2", "GAMES", "×", "TURN", "1", "", "Ancient era"], "ended": None}, bar.ev(TURN_BOX)
    assert bar.ev("(() => { const turn = document.querySelector('#strange-hud .strange-turn').getBoundingClientRect(), g = strangeGeometry();"
                  " const table = document.querySelector('#strange-hud .strange-versus').getBoundingClientRect();"
                  " return [Math.round(turn.bottom) === g.cy, Math.round(turn.left) === Math.round(table.left), turn.right <= innerWidth - 12]; })()") == \
        [True, True, True]
    # One world so far, and one line on the tree. A turn played by two player strategies forks it there.
    assert bar.ev("[strangeTree().splits === Infinity, strange.order.join(''), strange.follow]") == [True, "ab", "a"]
    bar.click('#strange-hud [data-strange="on1"]')
    bar.until(f"{both(2)} && strangeIdle() && strangeTree().splits === 1", "the two worlds part")
    assert bar.ev("[document.querySelector('#strange-hud [data-strange=\"say\"]').textContent, strangeTree().worlds.b.parent]") == \
        ["1 and 2 parted on turn 1", "a"]
    # The worlds' table (operator 2026-12-03: "swap x and y axis in doc
    # strange number hud (below the player hud). first col is now elo. then
    # player name then score (and sort by score descending by default)"): a
    # head a column, sorted by Score, the most first, and a row a world in
    # that order. Elo is the player strategy's, as the picker rates it; the
    # player is the world's number and the strategy in its seat. A yield's
    # cell says what it makes a turn and, beside it, what the world has made
    # so far in whole numbers (operator 2026-11-23: "lets track cumulative
    # prod, science, culture, gold, faith next to the current turn yields"),
    # which its words on the pointer say too. The most of a column is gold.
    bar.until("debugSplit.panes.a.numbers.production_total !== debugSplit.panes.b.numbers.production_total",
              "the two worlds' totals part with them")
    scores = bar.ev("[debugSplit.panes.a.numbers.score, debugSplit.panes.b.numbers.score]")
    table = """(() => { const card = document.querySelector('#strange-hud [data-strange="numbers"]');
      const heads = [...card.querySelectorAll('.strange-head .strange-sort')].map(held => [held.dataset.sortKey,
        held.querySelector('.strange-long').textContent, held.classList.contains('on'), held.getAttribute('aria-sort')]);
      const rows = [...card.querySelectorAll('.strange-world-row')].map(row => ({world: row.dataset.rowWorld, rank: row.dataset.rank, tier: row.dataset.tier,
        player: [row.querySelector('.strange-num').textContent, row.querySelector('.strange-who').textContent],
        cells: Object.fromEntries([...row.querySelectorAll('[data-cell]')].filter(held => held.tagName === 'B').map(held => {
          const small = held.querySelector('small');
          return [held.dataset.cell, [held.firstChild ? held.firstChild.textContent : '', small ? small.textContent : null,
            held.className, small ? small.className : null, held.title]]; }))}));
      return {heads, rows, kinds: [...card.children].map(held => held.className.split(' ')[0])}; })()"""
    band = bar.ev(table)
    assert band["heads"] == [["elo", "Elo", False, "none"], ["player", "Player", False, "none"], ["score", "Score", True, "descending"],
                             ["cities", "Cities", False, "none"], ["population", "Population", False, "none"],
                             ["production", "Production", False, "none"], ["science", "Science", False, "none"],
                             ["culture", "Culture", False, "none"], ["gold", "Gold", False, "none"], ["faith", "Faith", False, "none"],
                             ["military", "Military", False, "none"]], band["heads"]
    first, second = ("a", "b") if scores[0] >= scores[1] else ("b", "a")
    assert band["kinds"] == ["strange-head", "strange-world-row", "strange-world-row"], band["kinds"]
    assert [[row["world"], row["rank"], row["tier"]] for row in band["rows"]] == [[first, "1", "1"], [second, "2", "1"]], band["rows"]
    rows = {row["world"]: row for row in band["rows"]}
    who = [bar.ev(f"strangeHandle(debugSplit.panes.{letter}.strategy)") for letter in "ab"]
    assert [rows["a"]["player"], rows["b"]["player"]] == [["1", who[0]], ["2", who[1]]] and who[0] != who[1], band["rows"]
    # Jack's 1211 is the most Elo, gold; Stock's 1000 is not.
    assert [rows["a"]["cells"]["elo"][:3], rows["b"]["cells"]["elo"][:3]] == [["1000", None, ""], ["1211", None, "lead"]], band["rows"]
    lead = ["", "lead"] if scores[1] > scores[0] else ["lead", ""]
    total = lambda value: f"{round(value):,}"
    row_a, row_b = rows["a"]["cells"], rows["b"]["cells"]
    assert row_a["production"][:4] == ["1", total(scores[0] * 1250), "", lead[0]], band
    assert row_b["production"][:4] == ["1", total(scores[1] * 1250), "", lead[1]], band
    assert row_a["production"][4] == f"1 · Production: 1 a turn, {total(scores[0] * 1250)} made so far", row_a["production"]
    assert [row_a["gold"][:2], row_b["gold"][:2]] == [["1", total(scores[0] * 4 - 0.4)], ["1", total(scores[1] * 4 - 0.4)]], band
    assert [row_a["faith"][:2], row_b["faith"][:2]] == [["0", "0"], ["0", "0"]], band
    low, high = sorted(scores)
    assert [row_a["score"][:2], row_b["score"][:2]] == [[str(scores[0]), None], [str(scores[1]), None]] and low < high, band
    # A head sorts the table by its column, the most first, and pressed again
    # the other way; a name sorts from A. The climb goes by the same column
    # ("all sort by same"), and Score again puts it back.
    order = "[...document.querySelectorAll('#strange-hud .strange-world-row')].map(row => row.dataset.rowWorld).join('')"
    # A row is its world's, wherever the order puts it.
    bar.ev("window.rowWas = document.querySelector('#strange-hud [data-row-world=\"a\"]'), true")
    bar.click('#strange-hud [data-strange="sort-elo"]')
    assert bar.ev(f"[{order}, strange.sort.key, strange.sort.down, strangeClimbKey()]") == ["ba", "elo", True, "score"]
    assert bar.ev("rowWas === document.querySelector('#strange-hud [data-row-world=\"a\"]') &&"
                  " rowWas.querySelector('[data-strange]').dataset.strange") == "close-a"
    bar.click('#strange-hud [data-strange="sort-elo"]')
    assert bar.ev(f"[{order}, strange.sort.down, document.querySelector('#strange-hud [data-strange=\"sort-elo\"]').getAttribute('aria-sort')]") == \
        ["ab", False, "ascending"]
    bar.click('#strange-hud [data-strange="sort-production"]')
    assert bar.ev(f"[{order}, strangeClimbKey()]") == [first + second, "production"]
    bar.click('#strange-hud [data-strange="sort-score"]')
    assert bar.ev(f"[{order}, strange.sort.key, strange.sort.down, strangeClimbKey()]") == [first + second, "score", True, "score"]
    # The climb's scale flips (operator 2026-12-08: "add an option to flip doc
    # strange civvis graph to a log scale on y axis"): Log scale is a button
    # in the climb's corner, beside what the climb is of. The climb opens on
    # it (2026-12-30: "default charts to log scale please"): ten times as many
    # stands as far up again, and none still has a place at the foot. Pressed,
    # the scale is even, and the page remembers it; pressed again, it is a log
    # scale once more.
    scale = ("(() => { const button = document.querySelector('#strange-hud [data-strange=\"scale\"]'), at = button.getBoundingClientRect(),"
             " plot = strange.climb.plot; return [button.hidden, button.getAttribute('aria-pressed'), strange.log, strange.climb.log,"
             " at.left > plot.left && at.right < plot.right && Math.abs((at.top + at.bottom) / 2 - (plot.top + 8)) <= 1.5,"
             " strangeLogKept(), strange.climbRange.log]; })()")
    # (The climb is drawn again a frame after the table was sorted.)
    bar.until("strange.scaleAt && strange.climbRange && strange.climbRange.key === 'score'", "the scale's button is put in the climb's corner")
    assert bar.ev(scale) == [False, "true", True, True, True, True, True], bar.ev(scale)
    # What the log scale runs to is in its own measure: the most on it, one
    # more, in tens. An even scale runs from nought.
    assert bar.ev(f"Math.abs(strange.climbRange.top - Math.log10(1 + {high})) < .2") is True, [bar.ev("strange.climbRange"), high]
    steps = bar.ev("(() => { const log = strangeClimbScale(true), even = strangeClimbScale(false), near = (a, b) => Math.abs(a - b) < 1e-9;"
                   " const reach = even.reach(0, 50), over = log.reach(9, 999), under = log.reach(-9, 99);"
                   " return [log.to(0), near(log.to(9), 1), near(log.to(99), 2), near(log.to(99) - log.to(9), log.to(999) - log.to(99)),"
                   " near(log.to(-9), -1), near(log.from(log.to(1234)), 1234), near(log.from(log.to(-56)), -56), even.to(7), even.from(7),"
                   " near(reach.top, 54) && reach.bottom === 0, log.reach(0, 0).bottom === 0 && log.reach(0, 0).top > 0,"
                   " over.bottom > 0 && over.bottom < 1 && over.top > 3, under.bottom < -1 && under.top > 2,"
                   " strangeLogTicks(0, 2000, 12), strangeLogTicks(0, 2000, 6), strangeLogTicks(300, 900, 5), strangeLogTicks(-12, 120, 12)]; })()")
    assert steps == [0, True, True, True, True, True, True, 7, 7, True, True, True, True,
                     [0, 1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000], [0, 1, 10, 100, 1000], [400, 600, 800],
                     [-10, -5, -2, -1, 0, 1, 2, 5, 10, 20, 50, 100]], steps
    bar.click('#strange-hud [data-strange="scale"]')
    bar.until("strange.climb.log === false && strange.climbRange", "the climb is drawn on an even scale")
    assert bar.ev(scale) == [False, "false", False, False, True, False, False], bar.ev(scale)
    assert bar.ev(f"strange.climbRange.bottom === 0 && strange.climbRange.top > {high}") is True, [bar.ev("strange.climbRange"), high]
    bar.click('#strange-hud [data-strange="scale"]')
    bar.until("strange.climb.log === true && strange.climbRange", "the climb is drawn on a log scale again")
    assert bar.ev(scale) == [False, "true", True, True, True, True, True], bar.ev(scale)
    # The pointer over a world's box, or its name plate, picks out its line.
    over = "[strange.over, ...['a', 'b'].map(letter => debugSplit.panes[letter].frame.classList.contains('strange-over'))]"
    bar.ev("debugSplit.panes.b.frame.dispatchEvent(new MouseEvent('mouseenter')), true")
    assert bar.ev(over) == ["b", False, True]
    bar.ev("debugSplit.panes.b.frame.dispatchEvent(new MouseEvent('mouseleave')), true")
    bar.ev("document.querySelector('#strange-hud [data-strange-world=\"a\"]').dispatchEvent(new MouseEvent('mouseenter')), true")
    assert bar.ev(over) == ["a", True, False]
    bar.ev("document.querySelector('#strange-hud [data-strange-world=\"a\"]').dispatchEvent(new MouseEvent('mouseleave')), true")
    assert bar.ev(over) == [None, False, False]
    # A branch is made in one step, by picking who plays it, and is a world
    # of its own (operator 2026-11-24: "simulating along 3 paths. 2 different
    # player-strategies at the start of the game and 1 branched during the
    # game"): a third page, C, beside the world it was made from, which is A
    # as A stands on the open turn with the picked strategy in the seat, a
    # colour of its own and a name that says who played it and from when.
    pick = ("(name => {{ const picker = document.querySelector('#strange-hud [data-strange=\"branch\"]'); picker.value = name;"
            " picker.dispatchEvent(new Event('change', {{bubbles: true}})); return picker.value; }})('{0}')").format
    assert bar.ev(pick("jack")) == ""
    bar.until(f"strange.order.join('') === 'acb' && debugSplit.panes.c && {turns('abc', 2)} && strangeIdle()"
              " && debugSplit.panes.c.marks && debugSplit.panes.c.marks.by.length === 1"
              " && debugSplit.panes.c.frame.contentWindow.eval('engine.seat') === 'jack'", "a branch is a third world, beside A")
    assert bar.ev(names) == ["Stock", "Stock-2-Jack", "Jack"]
    assert bar.ev(inks)[1] == ["#b79cff", "rgb(183, 156, 255)", "rgb(183, 156, 255)"]
    assert bar.ev("[document.querySelector('#strange-hud [data-strange=\"say\"]').textContent, debugSplit.panes.c.id.slice(2) === debugSplit.panes.a.id.slice(2),"
                  " strangeTree().worlds.c.parent, strangeTree().worlds.c.fork, strangeTree().worlds.c.parted]") == \
        ["Branch 2-Jack is world 3, from 1", True, "a", 2, False]
    assert bar.ev("debugSplit.panes.c.frame.contentWindow.eval('engine.sent.filter(call => call.path === \"/debug\")"
                  ".map(call => call.body.op)')").count("copy") == 1
    # Three boxes take a third of the width each, in the table's order (A
    # and C are the same world and come out even, so as their lines stand),
    # each hanging from the line under its name plate.
    boxes = ("(() => { const g = strangeGeometry(); return strangeRanks().map(letter => {"
             " const box = debugSplit.panes[letter].frame.getBoundingClientRect();"
             " return [Math.round(box.left), Math.round(box.width), Math.round(box.top) - g.cy, Math.round(box.bottom) === innerHeight]; }); })()")
    wide = bar.ev("innerWidth")
    three = bar.ev(boxes)
    assert [box[2:] for box in three] == [[34, True]] * 3, three
    assert all(abs(box[1] - wide / 3) <= 1 and abs(box[0] - at * wide / 3) <= 1 for at, box in enumerate(three)), three
    # Worlds that are the same world on the same turn keep a row each, and
    # the later one says which it is the same as (operator 2026-11-26: "can
    # merge equivalent states. mabye notation A,B"): C is A so far, and B is
    # a world of its own.
    same = "[...document.querySelectorAll('#strange-hud .strange-world-row')].map(row => [row.dataset.rowWorld, (row.querySelector('.strange-same') || {}).textContent || ''])"
    bar.until(f"JSON.stringify({same}) === '[[\"a\",\"\"],[\"c\",\"= 1\"],[\"b\",\"\"]]'", "C, the same world as A, says so")
    assert bar.ev("document.querySelector('#strange-hud [data-row-world=\"c\"] .strange-same').title") == "3 is the same world as 1 on turn 2"
    # The order is the order the worlds stood in, each moved up past every
    # world it is clearly ahead of: a point, or a hundredth of the other's
    # score where that is more, so worlds neck and neck keep their places
    # (and their boxes) from one turn to the next; a world with no score
    # stands after the rest.
    ranks = bar.ev("[strangeRankBy(['a', 'b', 'c'], {a: 10, b: 30, c: 20}), strangeRankBy(['a', 'b'], {a: 500, b: 504}),"
                   " strangeRankBy(['a', 'b'], {a: 500, b: 505}), strangeRankBy(['a', 'b'], {a: 3, b: 3.5}), strangeRankBy(['a', 'b'], {a: 3, b: 4}),"
                   " strangeRankBy(['a', 'b', 'c'], {a: -Infinity, b: 0, c: -Infinity})].map(order => order.join(''))")
    assert ranks == ["bca", "ab", "ba", "ab", "ba", "bac"], ranks
    # Each world's map is centred on its seat's ground and fits all of it
    # (operator 2026-12-03: "center each screen on our territory. all our
    # territory should fit in the map"): the camera, which is the point of
    # the world at the middle of the map, on the middle of the tiles the seat
    # owns, at the zoom that just fits them with a little room, never closer
    # than the viewer comes to one empire. Before the seat owns a tile, its
    # units. Read with the viewer's own measures stood in for here.
    fit = bar.ev("""(() => {
      const keep = state, measures = {S: 10, SQ3: Math.sqrt(3), COSR: 1, SINR: 0, MAPW: 200, MAPH: 150, mapProjectionY: () => 1,
        unwrapObservedPoints: anchors => anchors.map(anchor => ({x: S * SQ3 * (anchor.pos[0] + anchor.pos[1] / 2), y: S * 1.5 * anchor.pos[1]}))};
      Object.assign(window, measures);
      const at = pos => ({x: S * SQ3 * (pos[0] + pos[1] / 2), y: S * 1.5 * pos[1]});
      const seen = (goal, pos) => [MAPW / 2 + (at(pos).x - goal.x) * goal.scale, MAPH / 2 + (at(pos).y - goal.y) * goal.scale];
      try {
        const ground = [[2, 2], [20, 2], [6, 6]];
        state = {view_player: 0, map: {tiles: [...ground.map(pos => ({pos, owner: 0})), {pos: [40, 8], owner: 1}, {pos: [0, 0], owner: null}]}, cities: [], units: []};
        const wide = strangeTerritoryGoal(), shown = ground.map(pos => seen(wide, pos));
        state = {view_player: 0, map: {tiles: [{pos: [5, 5], owner: 1}]}, cities: [], units: [{pos: [3, 4], owner: 0}, {pos: [5, 4], owner: 0}, {pos: [30, 9], owner: 1}]};
        const first = strangeTerritoryGoal();
        state = {view_player: 0, map: {tiles: []}, cities: [], units: []};
        const none = strangeTerritoryGoal();
        return {middle: [Math.round(wide.x), Math.round(wide.y)], scale: +wide.scale.toFixed(3),
          inside: shown.every(([x, y]) => x >= 12 && x <= MAPW - 12 && y >= 12 && y <= MAPH - 12),
          snug: Math.round(Math.min(...shown.map(([x]) => x)) - S * SQ3 / 2 * wide.scale) === 12,
          first: [Math.round(first.x), Math.round(first.y), first.scale], none};
      } finally { state = keep; for (const name of Object.keys(measures)) delete window[name]; }
    })()""")
    assert fit == {"middle": [208, 60], "scale": 0.535, "inside": True, "snug": True, "first": [104, 60, 1.12], "none": None}, fit
    # A turn back is every world, as they stood.
    bar.click('#strange-hud [data-strange="back1"]')
    bar.until(f"{turns('abc', 1)} && strangeIdle()", "the worlds go back a turn")
    # Following C puts its timeline in the middle: a branch is then made from
    # C, which the base timeline's picker says, in C's colour.
    bar.click('#strange-hud [data-strange="follow-c"]')
    assert bar.ev("[strange.follow, document.querySelector('#strange-hud [data-strange=\"branch\"]').textContent]") == \
        ["c", "⑂ 1-(player strategy)1-Stock"]
    held = bar.ev(base)
    assert held[0] == "c" and held[1] == [f"{number} · {name}" for number, name in zip("132", bar.ev(names))] and held[2] == "#b79cff", held
    # Picking the base timeline there is the same: B is followed, and Branch
    # offers what B does not seat. C again, for what follows.
    rebase = ("(letter => { const base = document.querySelector('#strange-hud [data-strange=\"base\"]'); base.value = letter;"
              " base.dispatchEvent(new Event('change', {bubbles: true})); return [strange.follow, base.value,"
              " document.querySelector(`#strange-hud [data-strange=\"follow-${letter}\"]`).textContent,"
              " document.querySelector('#strange-hud [data-strange=\"branch\"]').textContent]; })('%s')")
    assert bar.ev(rebase % "b") == ["b", "b", "Following", "⑂ 1-(player strategy)1-Stock"], bar.ev(rebase % "b")
    assert bar.ev("debugSplit.panes.b.strategy") == "jack"
    assert bar.ev(rebase % "c") == ["c", "c", "Following", "⑂ 1-(player strategy)1-Stock"]
    # A press on the climb goes to the turn under the pointer: one ahead of
    # the last played is played to.
    bar.ev("(() => { const climb = strange.climb, plot = climb.plot;"
           " const x = plot.left + (3 - climb.low) / (climb.high - climb.low) * (plot.right - plot.left);"
           " strange.canvas.dispatchEvent(new MouseEvent('click', {clientX: x, clientY: plot.top + 10, bubbles: true})); return true; })()")
    bar.until(f"{turns('abc', 3)} && strangeIdle()", "a press on the highway plays to its turn")
    # Locked, which is how the worlds begin, they go through the turns
    # together (operator 2026-11-23: "the doctor strange tool should step
    # through turns in sync when locked (which is the default). always on the
    # same turn"). Each is asked for the same next turn at once and holds it
    # unshown until the rest have played their own, so none is ever seen a
    # turn ahead, and each plays every turn with its own player strategy.
    steps = "debugSplit.panes.{0}.frame.contentWindow.eval('engine.sent.filter(call => call.path === \"/debug\" && call.body.op === \"step\").length')".format
    stepped = bar.ev(f"[{steps('a')}, {steps('b')}, {steps('c')}]")
    bar.ev("window.strangeGaps = []; window.strangeWatch = setInterval(() => strangeGaps.push("
           "debugSplit.panes.a.turn - debugSplit.panes.b.turn, debugSplit.panes.a.turn - debugSplit.panes.c.turn), 4); true")
    bar.click('#strange-hud [data-strange="on10"]')
    bar.until(f"{turns('abc', 13)} && strangeIdle()", "ten turns on, the worlds together")
    gaps = bar.ev("clearInterval(strangeWatch), strangeGaps")
    assert gaps and max(map(abs, gaps)) <= 1, gaps
    assert bar.ev(f"[{steps('a')}, {steps('b')}, {steps('c')}]") == [count + 10 for count in stepped]
    # Paused, the worlds stop together, on the turn all were asked for.
    # Meanwhile Create Branch, which cannot be opened, says the turn on its
    # face alone: for a menu written anew Chrome reads every control of every
    # world's page, in case one is to be filled in.
    offers = "[...document.querySelector('#strange-hud [data-strange=\"branch\"]').options]"
    bar.click('#strange-hud [data-strange="play"]')
    bar.ev(f"window.offersWere = {offers}, true")
    assert bar.ev("document.querySelector('#strange-hud [data-strange=\"play\"]').textContent") == "⏸\ufe0e Pause Time"
    bar.until("debugSplit.panes.a.turn >= 16", "Play Time plays on")
    bar.until("offersWere[0].isConnected && /^⑂ (1[4-9]|[2-9][0-9])-\\(player strategy\\)$/.test(offersWere[0].textContent) || strange.run === null",
              "the menu's face says the turn")
    assert bar.ev("[strange.run !== null, offersWere.every(offer => offer.isConnected), offersWere[1].textContent.split('-')[0]]") == [True, True, "13"]
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("strange.run === null && strangeIdle()", "Pause stops the worlds")
    paused = bar.ev("[debugSplit.panes.a.turn, debugSplit.panes.b.turn, debugSplit.panes.c.turn, document.querySelector('#strange-hud [data-strange=\"say\"]').textContent]")
    assert paused[0] == paused[1] == paused[2] and paused[3] == f"Paused on turn {paused[0]}", paused
    assert {told.split("-")[0].removeprefix("⑂ ") for told in bar.ev(f"{offers}.map(offer => offer.textContent)")} == {str(paused[0])}
    # The worlds are always locked (operator 2026-11-26: "drop locked. should
    # always be locked."): there is no lock to press, and a turn back is every
    # world's.
    assert bar.ev("[strange.locked, document.querySelector('#strange-hud [data-strange=\"lock\"]'), typeof strangeLock]") == \
        [True, None, "undefined"]
    turn = paused[0]
    bar.click('#strange-hud [data-strange="back1"]')
    bar.until(f"{turns('abc', turn - 1)} && strangeIdle()", "every world goes back a turn")
    assert bar.ev("document.querySelector('#strange-hud [data-strange=\"play\"]').textContent") == "▶ Play Time"
    # Only what was played is a line: nothing on the tree is made up. (The
    # fan of ways a game might go was drawn from a dice the page no longer has.)
    assert bar.ev("typeof strangeDice") == "undefined"
    # The divide is dragged by the line of the open turn, and a double-click
    # gives it back to the page.
    placed = bar.ev("strangeGeometry().cy")
    bar.ev("(() => { const hold = document.querySelector('#strange-hud .strange-divide');"
           " for (const [kind, y] of [['pointerdown', %d], ['pointermove', %d], ['pointerup', %d]])"
           " hold.dispatchEvent(new PointerEvent(kind, {clientX: 300, clientY: y, pointerId: 1, bubbles: true})); return true; })()"
           % (placed, placed + 60, placed + 60))
    dragged = bar.ev("[strangeGeometry().cy, Math.round(debugSplit.panes.a.frame.getBoundingClientRect().top),"
                     " debugSplit.host.classList.contains('strange-dragging'), innerHeight, strange.floor]")
    assert dragged[:3] == [placed + 60, placed + 60 + 34, False], (placed, dragged)
    bar.ev("document.querySelector('#strange-hud .strange-divide').dispatchEvent(new MouseEvent('dblclick', {bubbles: true})), true")
    assert bar.ev("strangeGeometry().cy") == placed
    # A branch is deleted by its box's exit: its line goes from the tree and
    # its box from the window (operator 2026-11-24: "we should be able delete
    # branches and that removes the line and the window"). C is a page this
    # one made, and is let go of whole; the two that are left share the
    # width again.
    bar.click('#strange-hud [data-strange="close-c"]')
    bar.until("strange.order.join('') === 'ab' && strangeIdle()", "C is deleted")
    gone = bar.ev("[debugSplit.panes.c === undefined, document.querySelector('iframe[data-dbg-frame=\"c\"]'),"
                  " document.querySelector('#strange-hud [data-strange-world=\"c\"]'), strange.follow, Object.keys(strangeTree().worlds).join(''),"
                  " document.querySelector('#strange-hud [data-strange=\"say\"]').textContent]")
    assert gone == [True, None, None, "a", "ab", "Jack deleted"], gone
    two = bar.ev(boxes)
    assert two[0][0] == 0 and abs(two[0][1] - wide / 2) <= 1 and abs(two[1][0] - wide / 2) <= 1 and [box[2:] for box in two] == [[34, True]] * 2, two
    # A is one of the split's own two, so it is put out of sight and B has
    # the whole width, and more of the height: the line of the open turn
    # goes up. B is followed, the last box stays open, and time runs for B alone.
    paired = bar.ev("strangeGeometry().cy")
    bar.click('#strange-hud [data-strange="close-a"]')
    bar.until("strange.order.join('') === 'b' && strangeIdle()", "A is deleted")
    shut = bar.ev("""(() => {
      const box = debugSplit.panes.b.frame.getBoundingClientRect(), plate = document.querySelector('#strange-hud [data-strange-world="b"]');
      return {follow: strange.follow, wide: [Math.round(box.left), Math.round(box.width) === innerWidth, Math.round(plate.getBoundingClientRect().width) === innerWidth],
        hangs: Math.round(box.top) === strangeGeometry().cy + 34, line: strangeGeometry().cy,
        gone: [document.querySelector('#strange-hud [data-strange-world="a"]'), getComputedStyle(debugSplit.panes.a.frame).visibility],
        exit: document.querySelector('#strange-hud [data-strange="close-b"]').disabled,
        say: document.querySelector('#strange-hud [data-strange="say"]').textContent};
    })()""")
    assert shut == {"follow": "b", "wide": [0, True, True], "hangs": True, "line": shut["line"],
                    "gone": [None, "hidden"], "exit": True, "say": "Stock deleted"}, shut
    # One box takes the line up, as far as the cards at the top let it. In
    # this window (757 high) the floor under the title card holds two boxes'
    # line as well, since the base timeline's picker made the card a row
    # taller: then the two stand on the same line.
    floor = bar.ev("Math.ceil(Math.min(strange.floor, innerHeight * .6))")
    assert shut["line"] < paired or shut["line"] == paired == floor, (shut["line"], paired, floor)
    stood = bar.ev("[debugSplit.panes.a.turn, debugSplit.panes.b.turn]")
    bar.click('#strange-hud [data-strange="on1"]')
    bar.until(f"debugSplit.panes.b.turn === {stood[1] + 1} && strangeIdle()", "time runs for the open world")
    assert bar.ev("debugSplit.panes.a.turn") == stood[0]
    # A branch opens a box again: A is B as it stands, played by the strategy
    # picked, in another colour, in a box beside B's.
    assert bar.ev(pick("stock")) == ""
    bar.until(f"strange.order.join('') === 'ba' && {both(stood[1] + 1)} && strangeIdle() && debugSplit.panes.a.strategy === 'stock'",
              "a branch opens A's box again")
    opened = bar.ev("[strange.tint.a, strangeGeometry().cy, debugSplit.panes.b.frame.getBoundingClientRect().left === 0,"
                    " Math.round(debugSplit.panes.a.frame.getBoundingClientRect().left) === Math.round(innerWidth / 2), getComputedStyle(debugSplit.panes.a.frame).visibility]")
    assert opened == ["#8fe07a", paired, True, True, "visible"], opened
    bar.until(f"document.querySelector('#strange-hud [data-strange-name=\"a\"]').textContent.endsWith('-{stood[1] + 1}-Stock')",
              "the branch is named by who played it and who plays it from here")
    # What the page costs is read and shown: the toy's host says the
    # computer is at an eighth of its processors and two fifths of its memory.
    bar.until("document.querySelector('#strange-hud [data-strange-gauge=\"cpu\"]').textContent !== '–'", "what the page costs is read")
    assert bar.ev("[...document.querySelectorAll('#strange-hud [data-strange-gauge]')].map(held => held.textContent)"
                  ".concat(document.querySelector('#strange-hud [data-strange-worlds]').textContent)") == ["13%", "40%", "2 worlds open"]
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"

    # The futures (operator 2026-11-24: "we can compute (a degree in advance)
    # the futures of the paths we are on", "we should have for example
    # nuclear war visual forecasts out in the future (we will compute the
    # future of each path). these should alert on the top section out in the
    # distance"). Each world is played ahead of the open turn along its own
    # player strategy, a few turns at a request, and stays on the open turn:
    # the turns are kept ahead of it, which is the line the tree draws, and
    # what the engine saw coming is kept with the world for its line. In B's
    # world a device goes off five turns on.
    here = stood[1] + 1
    aheads = "debugSplit.panes.{0}.frame.contentWindow.eval('engine.sent.filter(call => call.path === \"/debug\" && call.body.op === \"ahead\").map(call => call.body.turns)')".format
    bar.ev(f"debugSplit.panes.b.frame.contentWindow.eval('engine.nukes = [{here + 5}]'), true")
    # Every world is asked at once, each for its own: none waits for another
    # to answer first.
    asked = bar.ev("(() => { strange.futures = true; strangeAheadNext(); strangeForesee(); strangeDraw();"
                   " return [strange.futures, Object.keys(strange.peeks).sort().join(''), Object.values(strange.peeks).map(peek => peek.turns)]; })()")
    assert asked == [True, "ab", [4, 4]], asked
    held = "['a', 'b'].every(letter => strangeKept(letter) - debugSplit.panes[letter].turn >= STRANGE_AHEAD)"
    quiet = "Object.keys(strange.peeks).length === 0"
    bar.until(f"strange.futures && {quiet} && {held}", "each world's future is played ahead of the open turn")
    future = bar.ev(f"[debugSplit.panes.a.turn, debugSplit.panes.b.turn, {aheads('a')}, {aheads('b')}, strangeTree().worlds.a.last, strangeTree().worlds.b.last,"
                    " debugSplit.panes.a.alerts, debugSplit.panes.b.alerts, debugSplit.panes.b.ahead.size]")
    assert future == [here, here, [4, 4, 4], [4, 4, 4], here + 12, here + 12, [],
                      [{"turn": here + 5, "kind": "nuclear", "text": "Greece detonates a nuclear device"}], 12], future

    # The whole of each world's future (operator 2026-11-24: "each branch in
    # doctor strange's civ 6 should simulate out to the end of the branch",
    # "The top of each branch should have either: no nuclear war in the next
    # N turns, no nuclear war, or nuclear war in N turns (Era). we should
    # note wars as well", "Can build out the most likely paths at all time").
    # Past the turns a world holds, its future is played to the end of its
    # game on a copy (the engine's `foresee`), asked for a stretch at a time
    # by the page itself and never of the world's own page. This engine has
    # none of its own for it, so each world plays its own, every world asked
    # at once, while the worlds stand still. In A's world a war is declared
    # thirty turns on.
    seen = "['a', 'b'].every(letter => debugSplit.panes[letter].sight && debugSplit.panes[letter].sight.done)"
    began = bar.ev(f"(() => {{ debugSplit.panes.a.frame.contentWindow.eval('engine.wars = [{here + 30}]');"
                   " const stood = [scouts.made, engine.sent.length]; strangeSightDrop('a'); strangeSightDrop('b'); strangeForesee();"
                   " return [...stood, strangeScouts(), Object.keys(strange.seeing).sort().join('')]; })()")
    assert began[2:] == [False, "ab"], began
    foreseen = f"engine.sent.slice({began[1]}).filter(call => /^\\/debug\\?pane=/.test(call.path) && call.body.op === 'foresee')"
    bar.until(seen, "each world's future is played to the end of its game")
    told = bar.ev(f"[{foreseen}.map(call => call.path.split('&scout=')[1]).filter(how => how === 'new').length, scouts.made - {began[0]},"
                  f" {foreseen}.every(call => call.body.lean === true && call.body.turns >= 1 && call.body.turns <= STRANGE_SEE_MOST),"
                  " ['a', 'b'].map(letter => debugSplit.panes[letter].frame.contentWindow.eval('engine.sent.filter(call => call.body && call.body.op === \"foresee\").length')),"
                  " ['a', 'b'].map(letter => [debugSplit.panes[letter].sight.from, debugSplit.panes[letter].sight.turn, debugSplit.panes[letter].sight.asked]),"
                  " ['a', 'b'].map(letter => strangeSightStale(letter))]")
    assert told == [2, 2, True, [0, 0], [[here + 12, 400, "stock"], [here + 12, 400, "jack"]], [False, False]], told
    # What each world's future comes to is the Outcome Tracker's Predicted
    # column (operator 2026-11-27: "make another row that is end outcome: and
    # list the XXX wins, turnXXX, no wars, no nuclear wars"; 2026-12-03:
    # "change defeat tracker to Outcome Tracker (Current 2nd col, predicted
    # 3rd col)"), in the column on the right, and it is not signed over each
    # branch. A's world has no nuclear war to the end of its game and a war
    # in thirty turns; B's has a nuclear war five turns on and no war, so A's
    # is the best and is lit. Current says where each game stands now: Rome
    # is first of the two civilizations, and at peace.
    assert bar.ev("[...document.querySelectorAll('#strange-hud .strange-fate')].every(sign => getComputedStyle(sign).display === 'none')")
    assert bar.ev("document.querySelector('#strange-hud [data-strange-paths]')") is None
    ends = ("[...document.querySelectorAll('#strange-hud [data-strange-outcomes] [data-end-world]')].map(line => [line.dataset.endWorld, line.dataset.outcome,"
            " line.textContent, !!line.querySelector('.strange-lit')])")
    assert bar.ev("[...document.querySelectorAll('#strange-hud [data-strange-outcomes] .strange-outcomes > em')].map(held => held.textContent)") == ["Current", "Predicted"]
    assert bar.ev("[...document.querySelectorAll('#strange-hud [data-strange-outcomes] [data-current-world]')].map(held => [held.dataset.currentWorld, held.textContent, held.dataset.outcome])"
                  ".sort()") == [["a", "1st of 2, at peace", "won"], ["b", "1st of 2, at peace", "won"]]
    ENDS_WANT = [
        ["a", "clear", "No winner, turn 400, 1 war, no nuclear wars", True],
        ["b", "nuclear", "No winner, turn 400, no wars, nuclear war turn %d" % (here + 5), False]]
    # A row a world, whichever order the rows stand in.
    assert sorted(bar.ev(ends)) == ENDS_WANT, bar.ev(ends)
    whole = bar.ev("(() => { const card = document.querySelector('#strange-hud [data-strange-outcomes]'), box = card.getBoundingClientRect();"
                   " return [...card.querySelectorAll('[data-end-world], [data-current-world]')].map(line => {"
                   "  const at = line.getBoundingClientRect(); return at.height > 0 && at.top >= box.top && at.bottom <= box.bottom + 1"
                   "  && at.right <= box.right + 1 && at.height <= 30; }); })()")
    assert whole == [True] * 4, whole
    # The pointer says the line whole, then all that is coming on the way.
    told = bar.ev("document.querySelector('#strange-hud [data-end-world=\"b\"]').title")
    assert told.startswith("No winner, turn 400, no wars, nuclear war turn %d\nWorld 2: on current path, nuclear war in 5 turns (Atomic Era)\n" % (here + 5)), told
    assert "Turn %d: Greece detonates a nuclear device" % (here + 5) in told, told
    # The words for the other ends: a win, the seat out of the game, and a
    # future still being played, which says how far it has got.
    said = bar.ev("(() => { const pane = debugSplit.panes.a, kept = pane.sight, turn = pane.turn;"
                  " const text = sight => { pane.sight = {...kept, ...sight}; return strangeEndOutcome('a').text; };"
                  " const out = [text({done: true, turn: turn + 90, seen: [{turn: turn + 90, kind: 'won', text: 'Rome wins the game', era: 7}]}),"
                  "  text({done: true, turn: turn + 60, seen: [{turn: turn + 20, kind: 'war', text: 'x'}, {turn: turn + 30, kind: 'war', text: 'y'},"
                  "   {turn: turn + 40, kind: 'nuclear', text: 'z', era: 6}, {turn: turn + 60, kind: 'over', text: 'Rome is out of the game', era: 7}]}),"
                  "  text({done: false, turn: turn + 46, seen: []})];"
                  " pane.sight = kept; return out; })()")
    assert said == ["Rome wins, turn %d, no wars, no nuclear wars" % (here + 90),
                    "Rome is out, turn %d, 2 wars, nuclear war turn %d" % (here + 60, here + 40),
                    "Not decided by turn %d, no wars so far, no nuclear wars so far" % (here + 46)], said
    # Until a future has been played to the end, its path says how far it
    # has been played with no nuclear war in it: the three things it says.
    said = bar.ev("(() => { const pane = debugSplit.panes.a, kept = pane.sight, turn = pane.turn;"
                  " const head = sight => { pane.sight = {...kept, ...sight}; return strangeFate('a').head; };"
                  " const heads = [head({done: false, turn: turn + 46, seen: []}), head({done: true, seen: []}),"
                  "  head({done: false, turn: turn + 90, seen: [{turn: turn + 83, kind: 'nuclear', text: 'x', era: 6, era_name: 'atomic'}]}),"
                  "  head({done: true, seen: [{turn: turn - 3, kind: 'nuclear', text: 'x', era: 5, era_name: 'modern'}]}),"
                  "  head({done: false, turn: turn + 1, seen: []})];"
                  " pane.sight = kept; return heads; })()")
    assert said == ["No nuclear war in the next 46 turns", "☮ No nuclear war", "☢ Nuclear war in 83 turns (Atomic Era)",
                    "☢ Nuclear war since turn %d (Modern Era)" % (here - 3), "No nuclear war in the next 1 turn"], said
    # The Outcome Tracker stands where the defeat tracker did, in the column
    # on the right under the black swan: its heading, a row a world in the
    # table's order with its number, and the first two bold.
    card = bar.ev("(() => { const held = document.querySelector('#strange-hud [data-strange-outcomes]'), box = held.getBoundingClientRect(),"
                  " versus = document.querySelector('#strange-hud .strange-versus').getBoundingClientRect();"
                  " return {title: held.querySelector('.hud-section-heading').textContent,"
                  "  rows: [...held.querySelectorAll('[data-outcome-world]')].map(row => [row.dataset.outcomeWorld, row.dataset.tier, row.querySelector('b').textContent]),"
                  "  beside: held.parentElement.classList.contains('strange-right') && box.top >= document.querySelector('#strange-hud .strange-swans').getBoundingClientRect().bottom && box.left > versus.right,"
                  "  kept: strange.cards.some(card => card.left <= box.left && card.right >= box.right && card.top <= box.top), ranked: strangeRanks()}; })()")
    assert card == {"title": "Outcome Tracker", "rows": [[letter, "1", {"a": "1", "b": "2"}[letter]] for letter in card["ranked"]],
                    "beside": True, "kept": True, "ranked": card["ranked"]} and sorted(card["ranked"]) == ["a", "b"], card
    # It is the future of the line it was played from. A world given another
    # player strategy has another, which is played out in its place, and the
    # one that kept its strategy keeps what was seen.
    kept = bar.ev("debugSplit.panes.b.sight.base")
    bar.ev("debugSplitSeat('a', 'jack'), true")
    bar.until("debugSplit.panes.a.strategy === 'jack' && debugSplit.panes.a.sight && debugSplit.panes.a.sight.asked === 'jack' && debugSplit.panes.a.sight.done",
              "A's future is played out again under its new player strategy")
    assert bar.ev(f"[scouts.made - {began[0]}, debugSplit.panes.b.sight.base, debugSplit.panes.b.sight.done]") == [3, kept, True]
    bar.ev("debugSplitSeat('a', 'stock'), true")
    bar.until("debugSplit.panes.a.strategy === 'stock' && debugSplit.panes.a.sight && debugSplit.panes.a.sight.asked === 'stock' && debugSplit.panes.a.sight.done"
              f" && strangeIdle() && {quiet} && {held}", "and again under the one it had")
    # Where each world's future has an engine of its own (the published
    # build's scouts), every world is asked at once, as many as the computer
    # has cores to spare beside the worlds and the page, and an engine whose
    # game has ended is let go of. With four cores and two worlds one core is
    # to spare, and the followed world is asked first.
    cores = ("Object.defineProperty(navigator, 'hardwareConcurrency', {{value: {0}, configurable: true}});"
             " window.__civvisBeta = {{scouts: 0}}; scouts.wait = 30; strangeSightDrop('a'); strangeSightDrop('b'); strangeForesee();"
             " return [strangeScouts(), Object.keys(strange.seeing).sort().join('')];").format
    assert bar.ev(f"(() => {{ {cores(4)} }})()") == [True, bar.ev("strange.follow")]
    bar.until(seen, "the futures are played out, one after the other")
    assert bar.ev(f"(() => {{ {cores(16)} }})()") == [True, "ab"]
    bar.until(seen, "both futures are played out at once")
    bar.until("scouts.done >= 4 && Object.keys(scouts.held).length === 0", "and their engines let go of")
    bar.ev("delete window.__civvisBeta, delete navigator.hardwareConcurrency, scouts.wait = 0, true")
    bar.until(f"JSON.stringify({ends}.sort()) === {json.dumps(json.dumps(ENDS_WANT, ensure_ascii=False, separators=(',', ':')), ensure_ascii=False)}",
              "the end outcomes read as before")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"
    # Time running on is shown the turns that were played ahead, and none is
    # played again: the worlds are asked for more of their futures as they
    # use them up, and never for a turn of their own.
    #
    # Operator 2026-11-24, later: "Right now Doctor Strange's Civ 6 goes 4
    # turns and pauses. This should not happen. It should be a continuous
    # effort. and blazingly fast." Time stopped every fourth turn while each
    # world in turn was played four turns on. Now a world is asked for the
    # one turn that each turn it is shown takes from what it holds: a turn
    # asked for, for every turn time ran, and never four with time held for
    # them. A world never asked for a turn of its own (`steps`) was never
    # short of the next turn, which is all that time waits on.
    #
    # And the page is not laid out again each time a world speaks, which is a
    # dozen times a turn: the bar is out of sight under the worlds, and in a
    # world there is none, so neither is measured, and the cards are measured
    # when one has changed its shape (what the title's card says, here), not
    # for every figure that changes on them.
    stepped = bar.ev(f"[{steps('a')}, {steps('b')}]")
    # What each world was asked for to hold its dozen turns: B once, and A
    # again under each player strategy it was given above.
    filled = bar.ev(f"[{aheads('a')}, {aheads('b')}]")
    assert filled == [[4, 4, 4] * 3, [4, 4, 4]], filled
    bar.ev("(() => { window.measured = {cards: 0, bar: 0, pane: 0};"
           " const cards = strangeCards; strangeCards = function () { measured.cards++; return cards(); };"
           " const left = debugMapLeft; debugMapLeft = function () { measured.bar++; return left(); };"
           " const pane = debugSplit.panes.a.frame.contentWindow, paneLeft = pane.debugMapLeft;"
           " pane.debugMapLeft = function () { measured.pane++; return paneLeft(); }; return true; })()")
    assert bar.ev("[debugBarUnseen(), debugSplit.panes.a.frame.contentWindow.debugBarUnseen()]") == [True, True]
    bar.click('#strange-hud [data-strange="play"]')
    bar.until(f"debugSplit.panes.b.turn >= {here + 6}", "time runs on through the turns played ahead")
    bar.click('#strange-hud [data-strange="play"]')
    bar.until(f"strange.run === null && strangeIdle() && {quiet} && {held}", "paused, with the futures played out again")
    ran = bar.ev(f"[debugSplit.panes.a.turn === debugSplit.panes.b.turn, {steps('a')}, {steps('b')}, debugSplit.panes.a.turn - {here}, {aheads('a')}, {aheads('b')}]")
    assert ran[:3] == [True, stepped[0], stepped[1]] and ran[3] >= 6, ran
    assert ran[4] == filled[0] + [1] * ran[3] and ran[5] == filled[1] + [1] * ran[3], ran
    assert bar.ev("typeof STRANGE_DWELL_MS") == "undefined", "a turn is held on the screen for no longer than the next takes"
    measured = bar.ev("measured")
    assert measured["bar"] == 0 and measured["pane"] == 0 and measured["cards"] < 2 * ran[3], (measured, ran[3])
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"

    # Black swans (operator 2026-11-24: "add a 'Generate Black Swan' - this
    # will be a random, unpredicted event that spawns and changes the game",
    # "black swans on a civilizational timeline"). The button stands in the
    # column on the right, under what the page costs (2026-11-26), with which
    # one beside it, and has
    # the engine strike one on the worlds as they stand. Locked, it is the
    # same one on every world: the followed world is struck first with a seed
    # and no kind named, and the rest with the kind it drew and the same seed.
    now = bar.ev("debugSplit.panes.a.turn")
    struck = "debugSplit.panes.{0}.frame.contentWindow.eval('engine.sent.filter(call => call.path === \"/debug\" && call.body.op === \"black_swan\").map(call => call.body)')".format
    scores = "strange.order.map(letter => debugSplit.panes[letter].numbers.score)"
    before = bar.ev(f"[{names}, {scores}, strange.locked, strange.follow, strange.order.join('')]")
    # The boxes as they stand, the world that is followed, and the other.
    order, lead = before[4], before[3]
    rest = next(letter for letter in order if letter != lead)
    assert before[2] is True and sorted(order) == ["a", "b"], before
    assert bar.ev("[...document.querySelectorAll('#strange-hud [data-strange=\"swan-kind\"] option')].map(option => [option.value, option.textContent, option.title])") == [
        ["", "Any", "One drawn at random, among those the world has something for"],
        ["pandemic", "Pandemic", "Every city in the world loses half its people"],
        ["nuclear_war", "Instant nuclear war", "Every civilization is at war with every other"]]
    placed = bar.ev("(() => { const box = name => document.querySelector(`#strange-hud .${name}`).getBoundingClientRect();"
                    " const swans = box('strange-swans'), meter = box('strange-meter'), defeat = box('strange-outcomes-card'), versus = box('strange-versus');"
                    " return [swans.top >= meter.bottom, swans.bottom <= defeat.top, Math.abs(swans.right - meter.right) < 1, swans.left > versus.right,"
                    " strange.cards.some(card => card.left <= swans.left && card.right >= swans.right && card.top <= swans.top && card.bottom >= swans.bottom)]; })()")
    assert placed == [True] * 5, placed
    # Asked in the same breath: a swift engine has struck before a second question.
    assert bar.ev("strangeSwan('', 8), [strange.swan !== null, strangeIdle(), document.querySelector('#strange-hud [data-strange=\"swan\"]').textContent,"
                  " document.querySelector('#strange-hud [data-strange=\"swan\"]').disabled]") == [True, False, "🦢 Striking…", True]
    bar.until("strange.swan === null && strange.omen !== null && ['a', 'b'].every(letter => (debugSplit.panes[letter].marks.swans || []).length === 1)",
              "a black swan strikes both worlds")
    asked = bar.ev(f"[{struck(lead)}, {struck(rest)}]")
    assert asked == [[{"op": "black_swan", "seed": 8}], [{"op": "black_swan", "seed": 8, "kind": "pandemic"}]], asked
    # The world is another world from there: its score is the swan's doing,
    # the future that was played ahead of it is let go of and played again,
    # and the worlds still stand on the turn they stood on. The swan is in
    # each line's name, on the turn it struck.
    bar.until(f"strangeIdle() && {quiet} && {held}", "each struck world's future is played again")
    after = bar.ev(f"[{names}, {scores}, debugSplit.panes.a.turn, debugSplit.panes.b.turn]")
    assert after == [[f"{name}-🦢{now}" for name in before[0]], [score // 2 for score in before[1]], now, now], (before, after)
    swans = bar.ev("['a', 'b'].map(letter => strangeSwans(letter).map(swan => [swan.turn, swan.kind, swan.name, swan.ongoing]))")
    assert swans == [[[now, "pandemic", "Pandemic", False]]] * 2, swans
    # What struck is said under the worlds' numbers for as long as it is news, with
    # the followed world's account, and on the deck's line. A press puts it
    # away.
    score = dict(zip(order, before[1]))
    omen = bar.ev("(() => { const omen = document.querySelector('#strange-hud [data-strange=\"omen\"]'), box = omen.getBoundingClientRect();"
                  " return [omen.hidden, [...omen.children].map(part => part.textContent), Math.abs(box.left + box.width / 2 - innerWidth / 2) < 2,"
                  " (versus => box.top > versus.bottom && box.top < versus.bottom + 20)(document.querySelector('#strange-hud .strange-versus').getBoundingClientRect()),"
                  " document.querySelector('#strange-hud [data-strange=\"say\"]').textContent]; })()")
    assert omen == [False, [f"🦢 Black swan · turn {now}", "Pandemic", f"The score is {score[lead] // 2} now",
                            f"Worlds {'abcdefghijkl'.index(lead) + 1} and {'abcdefghijkl'.index(rest) + 1}, the same on each"],
                    True, True, f"🦢 Black swan on turn {now}: Pandemic"], omen
    bar.click('#strange-hud [data-strange="omen"]')
    assert bar.ev("[strange.omen, document.querySelector('#strange-hud [data-strange=\"omen\"]').hidden]") == [None, True]
    # Gone back a turn the worlds are as they were, with the swan still ahead
    # on their line; back on its turn they are the worlds it struck, and no
    # turn was played again for it.
    bar.click('#strange-hud [data-strange="back1"]')
    bar.until(f"{both(now - 1)} && strangeIdle()", "the worlds go back before the swan")
    assert bar.ev(f"[{names}, strangeSwans('{lead}').length]") == [after[0], 1]
    bar.click('#strange-hud [data-strange="on1"]')
    bar.until(f"{both(now)} && strangeIdle() && {quiet} && {held}", "and forward onto its turn again")
    assert bar.ev(f"[{scores}, {steps('a')}, {steps('b')}]") == [after[1], stepped[0], stepped[1]]
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"

    # With no room for two worlds the game is on its one timeline, which is
    # the AI Debugger, with its bar in sight and saying why.
    bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": 800, "height": 900, "deviceScaleFactor": 1, "mobile": False})
    bar.until("innerWidth === 800", "a narrow window")
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange&narrow"})
    bar.until(f"{ready} && location.search === '?mode=strange&narrow' && state === null", "the page again, in a narrow window")
    bar.ev("render(engineState()), true")
    bar.until("debugOpenedGame !== null && strange.sorry", "a narrow window is told why it has one timeline")
    assert bar.ev("[debugSplit, getComputedStyle(debugBar).visibility]") == [None, "visible"]
    assert bar.note().startswith("Doctor Strange's CIVVIS sets two worlds side by side and needs a wider window"), bar.note()
    bar.dev.call("Emulation.clearDeviceMetricsOverride")
    bar.until("innerWidth > 1000", "the window is its own size again")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_doctor_strange_memory(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS holds its worlds under the tab's memory ceiling.

    Operator, a standing rule since 2026-11-23: "please be careful about a
    memory blowup on civvis. considering the typical amount of memory people
    computres have". On the 8 GB budget (`navigator.deviceMemory` 8, as
    Chrome says on an 8 GB laptop, or not said) a tab is kept under 1.5 GB,
    in which by the end of a game one world fits with its box, its engine at
    the least it is told and one future played beside it (`strangeBudgetOf`;
    measured in PR #5939), and the page's own two may still be open, each
    world's engine told the least. A third is refused with words that say
    why, Branch Next Best and Branch 5 Next Best make none, Send it only runs
    the two on,
    no page is made ahead for one, and deleting a world makes room for one
    again. A link that says the computer has more (`?memory=16`) has room for
    more.
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    said = "document.querySelector('#strange-hud [data-strange=\"say\"]').textContent"
    full = "2 worlds are open, which is the most this computer's memory holds (a tab is kept under 1.5 GB)"
    lines = "strange.order.map(letter => debugSplit.panes[letter].frame.contentWindow.eval('engine.line'))"
    frames = "document.querySelectorAll('#debugsplit iframe').length"
    two = "debugSplit && debugSplit.shown && strange.order.length === 2 && strange.order.every(letter => debugSplit.panes[letter].turn === 1) && strangeIdle()"
    buttons = ("['branch', 'next1', 'next5', 'send'].map(action => document.querySelector(`#strange-hud [data-strange=\"${action}\"]`))"
               ".map(held => [held.disabled, held.title])")
    # Two strategies more than the two worlds seat, so there is always one to branch.
    more = json.dumps(json.dumps([["s3", 990], ["s4", 980]]))
    bar.ev(f"localStorage.setItem('civvis-toy-memory', '8'), localStorage.setItem('civvis-toy-strategies', {more}), true")
    try:
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
        bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS on an 8 GB laptop")
        bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
        bar.settled()
        bar.until(two, "its two worlds are there")
        assert bar.ev("[navigator.deviceMemory, tabMemoryGB(), tabCeilingMB(), DEBUG_SMALL_DEVICE]") == [8, 8, 1536, False]
        assert bar.ev("strangeBudget()") == {"ceilingMB": 1536, "fits": 1, "most": 2, "futures": 1, "roomMB": 128}, bar.ev("strangeBudget()")
        # Each world's engine is told the line its share of the ceiling allows.
        bar.until(f"{lines}.every(line => line === 128)", "each world's engine is told its share", seconds=30)
        # Full: each way of making a world is off, and says why.
        state = bar.ev(buttons)
        assert [disabled for disabled, _ in state] == [True, True, True, False], state
        assert state[0][1] == state[1][1] == state[2][1] == f"{full}. Delete one to branch again", state
        assert state[3][1] == f"{full}: run all 2 worlds out to the end", state
        # Asked anyway, none is made, and the page says why.
        assert bar.ev("strangeBranch('jack')") is None
        assert bar.ev(said) == f"{full}. Delete one to branch again", bar.ev(said)
        assert bar.ev("strangeNext(5)") == []
        assert bar.ev(said) == f"{full}. Delete one to branch again", bar.ev(said)
        # And no page is made ahead for a world that would not fit
        # (`strangeSpare`: after STRANGE_SPARE_STILL_MS standing still).
        bar.ev("new Promise(done => setTimeout(() => done(true), 3500))")
        assert bar.ev(frames) == 2, bar.ev(frames)
        # B deleted: one world, and room for one more, made in B's box, which
        # is a page still: the world left is told the same line.
        bar.click('#strange-hud [data-strange="close-b"]')
        bar.until("strange.order.join('') === 'a' && strangeIdle()", "B is deleted")
        assert bar.ev("strangeBudget()") == {"ceilingMB": 1536, "fits": 1, "most": 2, "futures": 1, "roomMB": 128}, bar.ev("strangeBudget()")
        assert bar.ev(buttons)[0][0] is False
        assert bar.ev("strangeBranch('jack')") == "b"
        bar.until(two, "the branch is a world in B's box", seconds=30)
        bar.until(f"{lines}.every(line => line === 128)", "the branch's engine is told its share", seconds=30)
        assert bar.ev(f"[{frames}, {buttons}.map(([disabled]) => disabled)]") == [2, [True, True, True, False]]
        assert not bar.dev.console, f"the page complained: {bar.dev.console}"
    finally:
        bar.ev("localStorage.removeItem('civvis-toy-memory'), true")
    # A link that says the computer has 16 GB: a 3 GB tab holds six worlds,
    # and two futures are played at once.
    bar.ev("localStorage.setItem('civvis-toy-memory', '8'), true")
    try:
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange&memory=16"})
        bar.until(f"{ready} && location.search === '?mode=strange&memory=16' && state === null", "Doctor Strange's CIVVIS, told 16 GB")
        bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
        bar.settled()
        bar.until(two, "its two worlds are there")
        budget = "(({ceilingMB, most, futures}) => [tabMemoryGB(), ceilingMB, most, futures])(strangeBudget())"
        assert bar.ev(budget) == [16, 3072, 6, 2], bar.ev(budget)
        assert bar.ev(buttons)[0][0] is False
        assert bar.ev("strangeBranch('jack')") == "c"
        bar.until("strange.order.length === 3 && strangeIdle()", "a third world", seconds=30)
        assert not bar.dev.console, f"the page complained: {bar.dev.console}"
    finally:
        bar.ev("localStorage.removeItem('civvis-toy-memory'), localStorage.removeItem('civvis-toy-strategies'), true")


def check_doctor_strange_autosearch(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS has Autosearch: it searches from the base timeline on copies of that world, and the path found is made a branch.

    Operator, 2026-11-25: "add the autosearch stuff to doctor strange's civ
    6. we should be able to efficiently search paths to try to find a
    desirable path".

    The toy's score rises by two a turn under `stock` and by one under
    `jack`, so from B, which seats jack, the best path is stock alone.
    """
    turns = lambda letters, turn: " && ".join(f"debugSplit.panes.{letter}.turn === {turn}" for letter in letters)
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    # What an earlier search's panel was set to is read as the page loads.
    bar.ev("localStorage.removeItem('civvis-debug-search-v1'), localStorage.removeItem('civvis-debug-search-v2'), true")
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
    bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS, loaded again")
    bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
    bar.settled()
    bar.until(f"debugSplit && debugSplit.shown && {turns('ab', 1)} && strangeIdle()", "its two worlds are there")
    for turn in (2, 3):
        bar.click('#strange-hud [data-strange="on1"]')
        bar.until(f"{turns('ab', turn)} && strangeIdle()", f"the worlds play turn {turn}")
    half = "debugSplit.panes.{}.frame.contentWindow.eval({})".format
    score = lambda letter: bar.ev(half(letter, "'engine.score'"))
    playing = "['step', 'jump', 'play', 'copy', 'ahead', 'walk', 'back', 'forward']"
    sent = lambda letter: bar.ev(half(letter, json.dumps(
        f"engine.sent.filter(call => call.path === '/debug' && {playing}.includes(call.body.op))"
        ".map(call => [call.body.op, call.body.strategy ?? call.body.from ?? null])")))
    # B is the base timeline: it seats jack, which stock beats.
    bar.ev("(() => { const base = document.querySelector('#strange-hud [data-strange=\"base\"]'); base.value = 'b';"
           " base.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    assert bar.ev("[strange.follow, debugSplit.panes.b.strategy]") == ["b", "jack"]
    start, base, other, b = 3, score("b"), score("a"), bar.ev("debugSplit.panes.b.id")

    # The button is on the deck, under Create Branch, a size larger than the
    # deck's other buttons but Play Time, and opens the AI Debugger's own
    # panel, shown over the tree beside the card though the bar is unseen.
    button = '#strange-hud [data-strange="search"]'
    sizes = bar.ev(f"(() => {{ const mine = document.querySelector('{button}'), branch = document.querySelector('#strange-hud [data-strange=\"branch\"]');"
                   " const tall = held => held.getBoundingClientRect().height, type = held => parseFloat(getComputedStyle(held).fontSize);"
                   " const others = [...document.querySelectorAll('#strange-hud .strange-deck button')].filter(held => held !== mine && !held.classList.contains('strange-play'));"
                   " return [tall(mine) > Math.max(...others.map(tall)), type(mine) > Math.max(...others.map(type)), mine.previousElementSibling === branch.closest('label')]; })()")
    assert sizes == [True, True, True], sizes
    shown = "!document.getElementById('dbg-search').hidden"
    bar.click(button)
    assert bar.ev(f"[{shown}, getComputedStyle(document.getElementById('dbg-search')).visibility, getComputedStyle(debugBar).visibility,"
                  f" document.querySelector('{button}').classList.contains('on'), document.querySelector('{button}').getAttribute('aria-expanded')]") == \
        [True, "visible", "hidden", True, "true"]
    # Lit, its words are dark on gold, as its own colour says, and not the card's.
    assert bar.ev(f"(() => {{ const mine = document.querySelector('{button}'), word = mine.querySelector('span');"
                  " return [getComputedStyle(mine).backgroundColor, getComputedStyle(word).color]; })()") == ["rgb(243, 210, 122)", "rgb(16, 20, 15)"]
    place = bar.ev("(() => { const at = document.getElementById('dbg-search').getBoundingClientRect(),"
                   " card = document.querySelector('#strange-hud .strange-title').getBoundingClientRect();"
                   " const hit = document.elementFromPoint(at.left + 20, at.top + 20);"
                   " return [Math.round(at.left - card.right), Math.round(at.top - card.top), !!hit && !!hit.closest('#dbg-search')]; })()")
    assert abs(place[0] - 10) <= 1 and place[1:] == [0, True], place
    # It searches from the timeline followed: the deck picks it, so the panel
    # has no picker of its own.
    about = bar.ev("document.getElementById('dbg-search-about').textContent")
    assert about.startswith(f"From the timeline followed, 2, on turn {start}: which player strategies should play, and when, "
                            f"to meet these lists by turn {start + 30}."), about
    assert bar.ev("document.getElementById('dbg-search-half').hidden") is True
    pick = lambda field, value: bar.ev(
        f"(() => {{ const held = document.getElementById('dbg-search-{field}'); held.value = '{value}';"
        " held.dispatchEvent(new Event('change', {bubbles: true})); return true; })()")
    pick("turns", 10)
    pick("cores", 0.25)
    cores = bar.ev("Math.min(64, navigator.hardwareConcurrency || 4)")
    asked = max(1, int(cores * 0.25 + 0.5))

    # A search: on copies of B's own engine, each asked to keep its agents.
    # No world is asked anything while it runs.
    for letter in "ab":
        bar.ev(half(letter, "'engine.sent.length = 0, true'"))
    bar.ev("engine.sent.length = 0, true")
    bar.click('#dbg-search [data-dbg-search="go"]')
    bar.until("!!debugSearch && !debugSearch.live", "the search from B ends", seconds=60)
    found = bar.ev("[debugSearch.state, debugSearch.letter, debugSearch.pane, debugSearch.seated, debugSearch.report.best.plan,"
                   " debugSearch.report.best.verdict.want[0], debugSearch.report.best.last]")
    assert found == ["done", "b", b, "jack", [[start, "stock"]], base + 20, start + 10], (found, bar.ev("debugSearch.note"))
    assert bar.ev("engine.sent.filter(call => call.path === '/forks').map(call => call.body)") == [{"count": asked, "pane": b}, {"count": 0}]
    forked = "engine.sent.filter(call => call.path.startsWith('/debug?fork='))"
    assert bar.ev(f"{forked}.every(call => call.path.endsWith('&pane=' + {json.dumps(b)}))")
    assert bar.ev(f"{forked}.filter(call => call.body.op === 'remember').length") == asked
    assert sent("a") == [] and sent("b") == [], (sent("a"), sent("b"))
    assert bar.ev(f"[{turns('ab', start)}, strange.order.join('')]") == [True, "ab"]

    # The path found is made a branch: C, a copy of B, plays it from the
    # turn the search began on and comes to what the search read; locked,
    # A and B then play on to that turn beside it, each with its own.
    offer = "[...document.querySelectorAll('#dbg-search-play button')].map(held => [held.dataset.dbgSearch, held.textContent, held.disabled])"
    note = "document.querySelector('#dbg-search-play .dbg-search-status').textContent"
    assert bar.ev(offer) == [["branch", "⑂ Branch it", False]], bar.ev(offer)
    assert bar.ev(note) == f"Stock, from turn {start}."
    bar.click('#dbg-search [data-dbg-search="branch"]')
    bar.until(f"strange.order.length === 3 && strange.planning === null && debugSearch.playing === null && strange.run === null"
              f" && {turns('abc', start + 10)} && strangeIdle()", "the path is a branch, and the worlds stand on its last turn", seconds=60)
    assert bar.ev("[strange.order.join(''), debugSplit.panes.c.strategy, document.querySelector('[data-strange-name=\"c\"]').textContent]") == \
        ["abc", "stock", f"Jack-{start}-Stock"]
    assert [score(letter) for letter in "abc"] == [other + 20, base + 10, base + 20]
    played = sent("c")
    assert played[0] == ["copy", b] and ["jump", "stock"] in played and [op for op in played if op[0] == "step"] == [["step", "stock"]] * 10, played
    done = f"Played to turn {start + 10}: SCORE {base + 20}, as found"
    assert bar.ev("[debugSearch.said, document.querySelector('#strange-hud [data-strange=\"say\"]').textContent]") == \
        [done, f"World 3 is the path found, Stock. {done}"]
    # B has moved on since: the search was of B on turn 3, so it is not branched again.
    assert bar.ev(offer) == [["branch", "⑂ Branch it", True]], bar.ev(offer)
    assert bar.ev(note).startswith(f"2 is no longer on turn {start}, where the search began"), bar.ev(note)

    # While a search runs no world's future is begun beside it: the cores
    # are the search's. The button counts the paths played.
    bar.ev("window.__civvisBeta = {scouts: 0}, strange.futures = true, forks.wait = 160, true")
    bar.click('#dbg-search [data-dbg-search="go"]')
    bar.until("debugSearch.state === 'running' && debugSearch.futures > 0", "a slowed search is on its way", seconds=60)
    assert bar.ev(f"document.querySelector('{button}').textContent").startswith("Autosearch· "), bar.ev(f"document.querySelector('{button}').textContent")
    made = bar.ev("strangeSightDrop('a'), strangeSightDrop('b'), strangeSightDrop('c'), strangeForesee(), scouts.made")
    assert bar.ev("[Object.keys(strange.seeing).length, scouts.made]") == [0, made]
    bar.click('#dbg-search [data-dbg-search="go"]')
    assert bar.ev("[debugSearch.live, debugSearch.state]") == [False, "stopped"]
    bar.ev("forks.wait = 0, true")
    bar.until(f"scouts.made > {made}", "the futures carry on once the search is over", seconds=30)
    bar.ev("document.getElementById('dbg-search').dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true})), true")
    assert bar.ev(f"[{shown}, document.querySelector('{button}').classList.contains('on')]") == [False, False]
    bar.until("Object.keys(strange.seeing).length === 0", "the futures asked for are answered", seconds=30)
    bar.ev("delete window.__civvisBeta, true")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_doctor_strange_send_it(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS has Send it: the best player strategies branched from the base timeline up to twelve worlds, and time run on for all of them to the end, as fast as they are played.

    Operator, 2026-11-26: "add a button to the left side top half but the
    bottom of it in doctor strange that says "All 14,000,605" and when
    clicked every ai-strategy we have (we can say top 10 for now) spawns from
    the current point and all start simulating towards the end. time carries
    forward for all. spawn a window for each". Then 2026-11-27: "change the
    all 14,000,000... button to "Send it". hover text can say spwan 10
    branches and run all out to the end. also, work to optimize this process
    so we are runing branches as fast as possible ... actually lets have the
    button spawn up to a total of 12 worlds. so we can have a nice grid down
    below."

    The toy's roster is made thirteen long here, rated below Jack and Stock:
    the page's two worlds seat two, Send it branches ten, which makes twelve
    worlds, and one strategy is left without.
    """
    more = [[f"s{rank}", 1000 - 10 * (rank - 2)] for rank in range(3, 14)]
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    button = '#strange-hud [data-strange="send"]'
    said = "document.querySelector('#strange-hud [data-strange=\"say\"]').textContent"
    seats = "strange.order.map(letter => debugSplit.panes[letter].strategy)"
    turns = "strange.order.map(letter => debugSplit.panes[letter].turn)"
    together = lambda turn: f"strange.order.every(letter => debugSplit.panes[letter].turn >= {turn})"
    bar.ev(f"localStorage.setItem('civvis-toy-strategies', {json.dumps(json.dumps(more))}), true")
    try:
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
        bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS, with thirteen strategies")
        bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
        bar.settled()
        bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
                  "its two worlds are there")
        assert bar.ev("strangeRanked().names") == ["jack", "stock"] + [name for name, _ in more]
        assert bar.ev(f"[{seats}, strange.follow]") == [["stock", "jack"], "a"]
        # At the foot of the tree on the left, standing on the line: under
        # the title's card, clear of the turn written on the line, with the
        # line under all of it, the column on the right included.
        place = bar.ev(f"""(() => {{
          const box = name => document.querySelector(`#strange-hud ${{name}}`).getBoundingClientRect();
          const send = box('[data-strange="send"]'), title = box('.strange-title'), turn = box('.strange-turn'), column = box('.strange-right');
          const line = strangeGeometry().cy;
          return [Math.round(send.left) === 14, Math.round(send.bottom) === line - 12, Math.round(column.bottom) <= line - 12,
            send.top > title.bottom, send.right < turn.left, send.right < innerWidth / 2, line >= strange.floor,
            strange.cards.some(card => card.side < 0 && Math.round(card.top) === Math.round(send.top))];
        }})()""")
        assert place == [True] * 8, place
        # Its words are the operator's, in Doctor Strange's colours. The base,
        # A, seats Stock, and B seats Jack and is still the same world on
        # turn 1: ten of the eleven others fit in the twelve.
        look = bar.ev(f"(() => {{ const held = document.querySelector('{button}'), seen = getComputedStyle(held);"
                      " return [held.textContent, held.disabled, seen.color, seen.borderTopColor, seen.backgroundImage.startsWith('linear-gradient'), held.title]; })()")
        assert look == ["Send it", False, "rgb(255, 227, 163)", "rgb(255, 154, 46)", True,
                        "Spawn 10 branches of 1 and run all 12 worlds out to the end"], look
        assert bar.ev("strangeSendNames()") == [name for name, _ in more[:10]]
        # Pressed: a world for each, in a box of its own beside the base, best
        # first, each a copy of A on turn 1 with its own strategy in the seat;
        # then time runs on for all twelve, together, as fast as they go.
        bar.click(button)
        bar.until("strange.order.length === 12 && strange.send === null && strange.run !== null", "twelve worlds, and time runs",
                  seconds=60)
        assert bar.ev("[strange.order.join(''), strange.run.fast, strange.run.play]") == ["acdefghijklb", True, True]
        assert bar.ev(seats) == ["stock"] + [name for name, _ in more[:10]] + ["jack"]
        assert bar.ev(said) == "Send it: 10 branches of 1 from turn 1, and time runs on for all 12 worlds, to the end.", bar.ev(said)
        assert bar.ev("document.querySelectorAll('#debugsplit iframe:not(.strange-shut)').length") == 12
        # Four boxes, by the table's order (operator 2026-12-03: "the top 1
        # in the left third, the second in the middle third, and the third
        # third split hoirzontally with 3 on top and 4 below"), and the other
        # eight run headless: their pages are out of sight with their name
        # plates and draw nothing while their worlds play on, and the foot of
        # the right third says how many ("maybe at the bottom of the third col
        # we can note how many headless games are running").
        boxed = bar.ev("""(() => { const g = strangeGeometry(), ranked = strangeRanks(), third = innerWidth / 3;
          const box = letter => debugSplit.panes[letter].frame.getBoundingClientRect();
          const plate = letter => document.querySelector(`#strange-hud [data-strange-world="${letter}"]`);
          const note = document.querySelector('#strange-hud [data-strange-headless]'), at = note.getBoundingClientRect();
          const [one, two, three, four] = ranked.slice(0, 4).map(box);
          return {shown: [Math.round(one.left), Math.round(two.left) === Math.round(third), Math.round(three.left) === Math.round(2 * third),
              Math.round(four.left) === Math.round(2 * third), three.bottom <= four.top - 30, Math.round(one.bottom) === innerHeight,
              Math.round(four.bottom) === Math.round(at.top)],
            headless: ranked.slice(4).map(letter => [debugSplit.panes[letter].frame.classList.contains('strange-headless'),
              getComputedStyle(debugSplit.panes[letter].frame).visibility, getComputedStyle(plate(letter)).display, debugSplit.panes[letter].headless === true,
              g.boxes[letter] === undefined]),
            note: [note.hidden, note.textContent.startsWith('8 more games running headless'), Math.round(at.left) === Math.round(2 * third),
              Math.round(at.bottom) === innerHeight, g.headless]}; })()""")
        assert boxed == {"shown": [0, True, True, True, True, True, True], "headless": [[True, "hidden", "none", True, True]] * 8,
                         "note": [False, True, True, True, 8]}, boxed
        # With a dozen worlds the turn's box stands where it stood with two,
        # on the table's left edge, on the window and clear of Send it, and
        # says a dozen games.
        clear = bar.ev("""(() => { const turn = document.querySelector('#strange-hud .strange-turn').getBoundingClientRect(), g = strangeGeometry();
          const table = document.querySelector('#strange-hud .strange-versus').getBoundingClientRect();
          const send = document.querySelector('#strange-hud .strange-send').getBoundingClientRect();
          return [Math.round(turn.left) === Math.round(table.left), Math.round(turn.bottom) === g.cy, turn.right <= innerWidth - 12, send.right < turn.left,
            document.querySelector('#strange-hud [data-strange="games"]').textContent]; })()""")
        assert clear == [True, True, True, True, "12"], clear
        bar.until("strange.order.slice(1, 11).every(letter => debugSplit.panes[letter].frame.contentWindow.eval('engine.seat') === debugSplit.panes[letter].strategy)",
                  "each new world is seated with its own strategy")
        copies = bar.ev("strange.order.slice(1, 11).map(letter => debugSplit.panes[letter].frame.contentWindow.eval("
                        "'engine.sent.filter(call => call.path === \"/debug\" && call.body.op === \"copy\").length'))")
        assert copies == [1] * 10, copies
        bar.until(together(bar.ev(f"Math.max(...{turns})") + 3), "time carries forward for all twelve", seconds=60)
        # Twelve is the most it makes: pressed again it has nothing more to do.
        assert bar.ev(f"[document.querySelector('{button}').disabled, document.querySelector('{button}').title]") == \
            [True, "Running all 12 worlds out to the end"]
        bar.click('#strange-hud [data-strange="play"]')
        bar.until("strange.run === null && strangeIdle()", "Pause stops the worlds", seconds=30)
        assert len(set(bar.ev(turns))) == 1
        # With nothing left to branch, Send it runs the worlds on, as fast as
        # they are played and drawn: each world's future is played ahead of
        # the turn shown, and every turn on the way is shown, one after
        # another, with the label saying each (operator 2026-11-27: "turn count
        # appears to be skipping turns ... please fix such that the turn counts
        # iterates more smoothly and the mapstate match the turn count").
        assert bar.ev(f"document.querySelector('{button}').title") == "12 worlds are open, which is the most: run all 12 worlds out to the end"
        bar.ev("strange.futures = true, strangeAheadNext(), true")
        bar.until("Object.keys(strange.peeks).length === 0 && strangeOpen().every(letter => strangeKept(letter) - debugSplit.panes[letter].turn >= STRANGE_AHEAD)",
                  "each world holds its future ahead", seconds=60)
        stood = bar.ev(f"{turns}[0]")
        bar.ev("window.strangeShown = []; window.strangeSaid = []; window.strangeWatch = setInterval(() => { const run = strange.run;"
               " if (run && strangeShown[strangeShown.length - 1] !== run.at) strangeShown.push(run.at);"
               " const said = +document.querySelector('#strange-hud [data-strange=\"turn\"]').textContent;"
               " if (run && strangeSaid[strangeSaid.length - 1] !== said) strangeSaid.push(said); }, 2);"
               " window.strangeFramesSeen = []; (() => { const frame = () => { if (!window.strangeWatch) return;"
               " strangeFramesSeen.push(+document.querySelector('#strange-hud [data-strange=\"turn\"]').textContent);"
               " requestAnimationFrame(frame); }; requestAnimationFrame(frame); })(), true")
        bar.click(button)
        bar.until(f"strange.run !== null && strange.run.fast && {together(stood + 20)}", "Send it runs time on", seconds=60)
        assert bar.ev(said) == "Send it: time runs on for all 12 worlds, to the end.", bar.ev(said)
        shown, said_turns, painted = bar.ev("clearInterval(strangeWatch), window.strangeWatch = null, [strangeShown, strangeSaid, strangeFramesSeen]")
        steps = [later - earlier for earlier, later in zip(shown, shown[1:])]
        assert shown[0] == stood and steps and set(steps) == {1}, shown
        said_steps = [later - earlier for earlier, later in zip(said_turns, said_turns[1:])]
        assert said_steps and set(said_steps) == {1}, said_turns
        # And every turn is painted: from one frame to the next the count
        # moves a turn at most (operator 2026-11-27: "doc strange should show
        # 1 frame from every turn at least").
        painted_steps = {later - earlier for earlier, later in zip(painted, painted[1:]) if later != earlier}
        assert painted_steps == {1}, painted
        bar.click('#strange-hud [data-strange="play"]')
        bar.until("strange.run === null && strangeIdle()", "Pause stops the worlds", seconds=30)
        assert len(set(bar.ev(turns))) == 1
        assert not bar.dev.console, f"the page complained: {bar.dev.console}"
    finally:
        bar.ev("localStorage.removeItem('civvis-toy-strategies'), true")


def check_doctor_strange_headless_skips(bar: Bar, address: str) -> None:
    """While time runs, Doctor Strange moves each world with no box on to the turn shown from the numbers its engine read of that turn when it played it, walks it there itself every fifth turn, and walks it to where it stands when time stops.

    Goal 2026-12-03: "max out doc strange throughput for this cpu". Each
    turn shown used to walk every world to it, a request to each world's
    engine that it answered only after the turn of its future it was
    playing meanwhile, so the turn waited on the slowest of ten engines, and
    the page then read in the whole world of each, though past the four boxes
    they draw nothing.
    """
    more = [[f"s{rank}", 1000 - 10 * (rank - 2)] for rank in range(3, 14)]
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    turns = "strange.order.map(letter => debugSplit.panes[letter].turn)"
    together = lambda turn: f"strange.order.every(letter => debugSplit.panes[letter].turn >= {turn})"
    win = lambda letter: f"debugSplit.panes['{letter}'].frame.contentWindow"
    bar.ev(f"localStorage.setItem('civvis-toy-strategies', {json.dumps(json.dumps(more))}), true")
    try:
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
        bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS, with thirteen strategies")
        bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
        bar.settled()
        bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
                  "its two worlds are there")
        bar.click('#strange-hud [data-strange="send"]')
        bar.until("strange.order.length === 12 && strange.send === null && strange.run !== null", "twelve worlds, and time runs",
                  seconds=60)
        bar.until(together(bar.ev(f"Math.max(...{turns})") + 2), "time carries forward for all twelve", seconds=60)
        bar.click('#strange-hud [data-strange="play"]')
        bar.until("strange.run === null && strangeIdle()", "Pause stops the worlds", seconds=30)
        stood = bar.ev(f"{turns}[0]")
        bar.ev("strange.futures = true, strangeAheadNext(), true")
        bar.until("Object.keys(strange.peeks).length === 0 && strangeOpen().every(letter => strangeKept(letter) - debugSplit.panes[letter].turn >= STRANGE_AHEAD)",
                  "each world holds its future ahead", seconds=60)
        bar.ev("strangeOpen().forEach(letter => debugSplit.panes[letter].frame.contentWindow.eval('engine.sent.length = 0')), true")
        # What a world with no box says of a turn it was walked to comes once
        # it was shown it, and time does not wait for that: on a busy page it
        # can come after the page has moved the world on (the first real run
        # of this stalled on turn 7, a world's late word of its walk to the
        # turn before taken for where it stood). Here each world the page
        # moves on says it late, as it would there.
        bar.ev("""window.strangeStepReal = strangeHeadlessStep, window.strangeHeadlessStep = (letter, turn) => {
          const pane = debugSplit.panes[letter], stood = pane.own ?? pane.turn, from = pane.frame.contentWindow;
          strangeStepReal(letter, turn);
          const late = data => window.dispatchEvent(new MessageEvent('message', {data, origin: location.origin, source: from}));
          setTimeout(() => {
            late({civvis: 'pane-turn', pane: letter, turn: stood, how: 'follow'});
            late({civvis: 'pane-followed', pane: letter, turn: stood, wanted: stood});
          }, 5);
        }, true""")
        bar.click('#strange-hud [data-strange="send"]')
        bar.until(f"strange.run !== null && strange.run.fast && {together(stood + 16)}", "Send it runs time on", seconds=60)
        bar.click('#strange-hud [data-strange="play"]')
        bar.until("strange.run === null && strangeIdle()", "Pause stops the worlds", seconds=30)
        end = bar.ev(f"{turns}[0]")
        assert bar.ev(turns) == [end] * 12, bar.ev(turns)
        ranked = bar.ev("strangeRanks()")
        boxed, headless = ranked[:4], ranked[4:]
        assert len(headless) == 8 and all(bar.ev(f"debugSplit.panes['{letter}'].headless === true") for letter in headless), ranked
        # Each world's own page comes to the turn the worlds stopped on.
        bar.until(f"strange.order.every(letter => debugSplit.panes[letter].frame.contentWindow.eval('state.turn') === {end})",
                  "every world is walked to the turn time stopped on", seconds=30)
        walks = lambda letter: bar.ev(f"{win(letter)}.eval('engine.sent.filter(call => call.path === \"/debug\" && call.body.op === \"jump\")"
                                      f".map(call => call.body.turn)')")
        # A boxed world is walked to every turn it is shown.
        for letter in boxed:
            walked = walks(letter)
            assert walked == list(range(stood + 1, end + 1)), (letter, walked)
        for letter in headless:
            # One with no box only on a fifth of them, its own, and to the
            # turn time stopped on.
            index = "abcdefghijkl".index(letter)
            walked = walks(letter)
            own = [turn for turn in range(stood + 1, end + 1) if (turn + index) % 5 == 0]
            assert walked in (own, own + [end]), (letter, walked, own)
            # Its turn moved on with the rest all the same, with the numbers
            # its engine read of each turn, which stand in the table, the
            # climb and the order of the worlds; stopped, it says its own.
            said = bar.ev(f"""(() => {{ const pane = debugSplit.panes['{letter}'], held = {win(letter)};
              return [pane.own === {end}, pane.numbers.score === held.eval('engine.score'),
                Array.from({{length: {end} - {stood}}}, (_, at) => {stood} + 1 + at).every(turn => debugSplit.history['{letter}'].has(turn)),
                Array.from({{length: {end} - {stood}}}, (_, at) => {stood} + 1 + at).every(turn =>
                  debugSplit.history['{letter}'].get(turn).score === pane.ahead.get(turn).score)]; }})()""")
            assert said == [True] * 4, (letter, said)
        # A world the page moved on that is given a box while time runs (the
        # boxes go by the column the table is sorted by) is not seen on the
        # turn its own page stood on: no world in sight is one the page has
        # moved past its own page, and each stands on the turn shown or a
        # turn either side of it (a world shown a turn takes it as it draws
        # it, and is walked to the next before the turn after is shown).
        bar.ev("""window.strangeSeen = [], window.strangeLooking = true, (function look() {
          if (!window.strangeLooking) return;
          const run = strange.run, shown = strangeShowing();
          if (run && strangeBuffered(run)) for (const letter of strangeOpen()) {
            const pane = debugSplit.panes[letter];
            if (pane.frame.classList.contains('strange-headless')) continue;
            const turn = pane.frame.contentWindow.eval('state.turn');
            if (typeof pane.moved === 'number' || Math.abs(turn - shown) > 1) strangeSeen.push([letter, turn, shown, pane.moved ?? null]);
          }
          requestAnimationFrame(look);
        })(), true""")
        bar.click('#strange-hud [data-strange="send"]')
        bar.until(f"strange.run !== null && strange.run.fast && {together(end + 8)}", "Send it runs time on again", seconds=60)
        before = bar.ev("strangeRanks().slice(0, 4)")
        bar.ev("strangeSortBy('player'), true")
        bar.until(f"{together(end + 16)}", "time runs on with the worlds boxed by name", seconds=60)
        after = bar.ev("strangeRanks().slice(0, 4)")
        assert set(after) != set(before), (before, after)
        bar.ev("strangeSortBy('score'), true")
        bar.until(f"{together(end + 24)}", "time runs on with the worlds boxed by score again", seconds=60)
        bar.click('#strange-hud [data-strange="play"]')
        bar.until("strange.run === null && strangeIdle()", "Pause stops the worlds", seconds=30)
        assert bar.ev("window.strangeLooking = false, strangeSeen") == [], bar.ev("strangeSeen.slice(0, 12)")
        last = bar.ev(f"{turns}[0]")
        assert bar.ev(turns) == [last] * 12, bar.ev(turns)
        bar.until(f"strange.order.every(letter => debugSplit.panes[letter].frame.contentWindow.eval('state.turn') === {last})",
                  "every world is walked to the turn time stopped on", seconds=30)
        assert not bar.dev.console, f"the page complained: {bar.dev.console}"
    finally:
        bar.ev("window.strangeLooking = false, window.strangeStepReal && (window.strangeHeadlessStep = window.strangeStepReal), "
               "localStorage.removeItem('civvis-toy-strategies'), true")


def check_doctor_strange_sends_by_default(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS at its own address sends it by itself, and where Send it stood is a link to Doctor Strange's Debugger, the two worlds played by hand.

    Operator, 2026-12-03: "lest make this send it mode the default mode in
    doc strange. lets change the send it button to the Doctor Stranger's
    Debugger and have that link to the present default screen". The page at
    /doctor-strange branches the best player strategies up to twelve worlds
    and runs them all on as soon as its worlds are open, as a press of Send
    it does; at /doctor-strange-debugger it is the page as it was, two worlds
    and Send it, and nothing runs until asked. The roster is made thirteen
    long, as for Send it.
    """
    more = [[f"s{rank}", 1000 - 10 * (rank - 2)] for rank in range(3, 14)]
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    link = '#strange-hud [data-strange="debugger"]'
    bar.ev(f"localStorage.setItem('civvis-toy-strategies', {json.dumps(json.dumps(more))}), true")
    try:
        bar.dev.call("Page.navigate", {"url": f"{address}doctor-strange"})
        bar.until(f"{ready} && location.pathname === '/doctor-strange' && state === null", "Doctor Strange's own address")
        assert bar.ev("[STRANGE, STRANGE_SENDS, window.CIVVIS_PAGE_MODE]") == [True, True, "strange"]
        # The stand-in's engine is asked for its game here, as the site's
        # page asks its own when it opens.
        bar.ev("engine.scores = {1: 0}, render(engineState()), true")
        bar.until("debugSplit && strange.order.length === 12 && strange.send === null && strange.run !== null",
                  "it sends it by itself: twelve worlds, and time runs", seconds=90)
        assert bar.ev("document.querySelector('#strange-hud [data-strange=\"say\"]').textContent").startswith("Send it: 10 branches of 1 from turn 1")
        # The button is a link to the Debugger, in Send it's place and colours.
        look = bar.ev(f"""(() => {{ const held = document.querySelector('{link}'), seen = getComputedStyle(held), box = held.getBoundingClientRect();
          return [held.tagName, held.textContent, new URL(held.href).pathname, held.target, held.classList.contains('strange-send'),
            seen.borderTopColor, Math.round(box.left), Math.round(box.height), !!document.querySelector('#strange-hud [data-strange="send"]')]; }})()""")
        assert look == ["A", "Doctor Strange's Debugger", "/doctor-strange-debugger", "_top", True, "rgb(255, 154, 46)", 14, 36, False], look
        bar.click('#strange-hud [data-strange="play"]')
        bar.until("strange.run === null && strangeIdle()", "Pause stops the worlds", seconds=30)
        # A reload of the address sends it once more; the Debugger does not.
        bar.dev.call("Page.navigate", {"url": f"{address}doctor-strange-debugger"})
        bar.until(f"{ready} && location.pathname === '/doctor-strange-debugger' && state === null", "Doctor Strange's Debugger")
        bar.ev("engine.scores = {1: 0}, render(engineState()), true")
        bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
                  "its two worlds are there")
        time.sleep(1.5)
        held = bar.ev("[STRANGE, STRANGE_SENDS, strange.order.join(''), strange.run, strange.send, !!document.querySelector('" + link + "'),"
                      " document.querySelector('#strange-hud [data-strange=\"send\"]').textContent]")
        assert held == [True, False, "ab", None, None, False, "Send it"], held
        assert not bar.dev.console, f"the page complained: {bar.dev.console}"
    finally:
        bar.ev("localStorage.removeItem('civvis-toy-strategies'), true")


def check_doctor_strange_eras(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS steps read Turn 1, Era back, −10, −1, +1, +10, Era forward.

    Operator, 2026-11-27: "lets add era back and era forward to the controls.
    lets add a turn 1 option too. this should be a clean set of controls.
    lets try to put in order: turn 1, era back (which goes to the start of
    the era, then the last era start). we should make sure to save these
    turns for fast jumping". An era is the followed world's (A's here, whose
    next era begins on turn 6), and every world goes, together.
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    said = "document.querySelector('#strange-hud [data-strange=\"say\"]').textContent"
    turns = "strange.order.map(letter => debugSplit.panes[letter].turn)"
    off = lambda name: f"document.querySelector('#strange-hud [data-strange=\"{name}\"]').disabled"
    title = lambda name: f"document.querySelector('#strange-hud [data-strange=\"{name}\"]').title"
    stand = lambda turn, why: bar.until(f"strangeIdle() && strange.run === null && {turns}.every(turn => turn === {turn})", why, seconds=60)
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
    bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS")
    bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
    bar.settled()
    stand(1, "its two worlds are there")
    # One clean row, in the operator's order, inside the card.
    row = bar.ev("""(() => { const row = document.querySelector('#strange-hud .strange-steps'), card = row.closest('.strange-title').getBoundingClientRect();
      const held = [...row.children], boxes = held.map(button => button.getBoundingClientRect());
      return [held.map(button => button.dataset.strange), new Set(boxes.map(box => Math.round(box.top))).size,
        boxes.every((box, at) => at === 0 || box.left >= boxes[at - 1].right), boxes[0].left >= card.left, boxes[boxes.length - 1].right <= card.right,
        held.every(button => button.scrollWidth <= button.clientWidth)]; })()""")
    assert row == [["first", "era-back", "back10", "back1", "on1", "on10", "era-on"], 1, True, True, True, True], row
    assert bar.ev(f"[{off('first')}, {off('era-back')}, {off('era-on')}]") == [True, True, False]
    assert bar.ev(title("era-on")) == "Era forward: the worlds play on, each with its own player strategy, until 1 comes into a new era"
    for letter in "ab":
        bar.ev(f"debugSplit.panes.{letter}.frame.contentWindow.eval('engine.eraAt = 6'), true")
    # Era forward, with no next era played yet: time runs on until A comes
    # into one, and stops on its first turn.
    bar.click('#strange-hud [data-strange="era-on"]')
    stand(6, "Era forward plays on to the first turn of the next era")
    assert bar.ev(said) == "The Classical era began on turn 6", bar.ev(said)
    bar.click('#strange-hud [data-strange="on10"]')
    stand(16, "ten turns on")
    # Era back: the first turn of this era, then the first of the era before.
    assert bar.ev(title("era-back")).startswith("Era back: the worlds go back to turn 6, where the Classical era began for 1")
    bar.click('#strange-hud [data-strange="era-back"]')
    stand(6, "Era back goes to the start of the era")
    bar.click('#strange-hud [data-strange="era-back"]')
    stand(1, "and from there to the start of the era before")
    assert bar.ev(f"[{off('first')}, {off('era-back')}]") == [True, True]
    # Era forward to an era already played goes there, along the turns held.
    assert bar.ev(title("era-on")) == "Era forward: the worlds go on to turn 6, where the Classical era begins for 1"
    bar.click('#strange-hud [data-strange="era-on"]')
    stand(6, "Era forward goes to an era already played")
    # Turn 1.
    bar.click('#strange-hud [data-strange="first"]')
    stand(1, "Turn 1 goes back to the first turn")
    jumps = bar.ev("['a', 'b'].map(letter => debugSplit.panes[letter].frame.contentWindow.eval("
                   "'engine.sent.filter(call => call.path === \"/debug\" && call.body.op === \"jump\").map(call => call.body.turn)'))")
    assert all(jump[-3:] == [1, 6, 1] for jump in jumps), jumps
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_doctor_strange_next_best(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS has Branch Next Best and Branch 5 Next Best over Branch.

    Operator, 2026-11-26: "in doctor strange's civvis, above the branch
    button, Branch Next Best and "Branch 5 Next Best" on the right".

    The toy's roster is made fourteen long: Jack, Stock, then s3 to s14, so
    that the twelve worlds run out before the strategies do.
    """
    more = [[f"s{rank}", 1000 - 10 * (rank - 2)] for rank in range(3, 15)]
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    one, five = '#strange-hud [data-strange="next1"]', '#strange-hud [data-strange="next5"]'
    said = "document.querySelector('#strange-hud [data-strange=\"say\"]').textContent"
    seats = "strange.order.map(letter => debugSplit.panes[letter].strategy)"
    settled = lambda count: (f"strange.order.length === {count} && strangeIdle() && "
                             "strange.order.every(letter => debugSplit.panes[letter].turn === debugSplit.panes.a.turn)")
    def press(pick: str) -> None:
        """Pressed in the tick it is found pressable: the deck is drawn often, and a press waits as a hand would."""
        found = bar.ev(f"(async () => {{ const held = document.querySelector({json.dumps(pick)});"
                       " for (let n = 0; n < 200 && held.disabled; n++) await new Promise(done => setTimeout(done, 50));"
                       " if (held.disabled) return 'disabled'; held.click(); return 'ok'; })()")
        assert found == "ok", f"{pick}: {found}"
    bar.ev(f"localStorage.setItem('civvis-toy-strategies', {json.dumps(json.dumps(more))}), true")
    try:
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
        bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS, with fourteen strategies")
        bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
        bar.settled()
        bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
                  "its two worlds are there")
        assert bar.ev(f"[{seats}, strange.follow]") == [["stock", "jack"], "a"]
        # The two stand side by side in a row across the branching deck, under
        # Following and over Create Branch: Branch Next Best on the left,
        # Branch 5 Next Best on the right, the row from the deck's left edge
        # (where the labels start) to Create Branch's right.
        place = bar.ev(f"""(() => {{
          const box = pick => document.querySelector(pick).getBoundingClientRect();
          const a = box('{one}'), b = box('{five}'), branch = box('#strange-hud [data-strange="branch"]');
          const base = box('#strange-hud [data-strange="base"]'), label = box('#strange-hud .strange-create > span');
          return [document.querySelector('{one}').textContent, document.querySelector('{five}').textContent,
            Math.round(a.top) === Math.round(b.top), Math.round(a.left) === Math.round(label.left), Math.round(b.right) === Math.round(branch.right),
            a.right < b.left, a.bottom <= branch.top, base.bottom <= a.top,
            document.querySelector('{one}').disabled, document.querySelector('{five}').disabled];
        }})()""")
        assert place == ["Branch Next Best", "Branch 5 Next Best", True, True, True, True, True, True, False, False], place
        # A seats Stock, the base, and B seats Jack, still the same world on
        # turn 1: the next best are s3 down, and the titles name them.
        assert bar.ev("strangeNextNames()") == [name for name, _ in more]
        assert bar.ev(f"document.querySelector('{one}').title").endswith("best player strategy without a world of its own there, a world in a box of its own: 1-s3")
        assert bar.ev(f"document.querySelector('{five}').title").endswith("5 best player strategies without a world of their own there, each a world in a box of its own: 1-s3, 1-s4, 1-s5, 1-s6, 1-s7")
        # Branch Next Best: one world, s3's, beside the base, and time is left
        # as it was.
        press(one)
        bar.until(settled(3), "Branch Next Best made its world", seconds=60)
        assert bar.ev("strange.order.join('')") == "acb"
        assert bar.ev(seats) == ["stock", "s3", "jack"]
        assert bar.ev("strange.run") is None and bar.ev("debugSplit.running") == 0
        assert bar.ev(said) == "Branch 1-s3 is world 3, from 1: the best player strategy without a world there", bar.ev(said)
        # Branch 5 Next Best: the next five down the ranking, best first, each
        # a world of its own after the base.
        assert bar.ev("strangeNextNames()") == [name for name, _ in more[1:]]
        press(five)
        bar.until(settled(8), "Branch 5 Next Best made five worlds", seconds=60)
        assert bar.ev("strange.order.join('')") == "adefghcb"
        assert bar.ev(seats) == ["stock", "s4", "s5", "s6", "s7", "s8", "s3", "jack"]
        assert bar.ev(said) == "Branch 5 Next Best: 4 1-s4, 5 1-s5, 6 1-s6, 7 1-s7, 8 1-s8, from 1", bar.ev(said)
        bar.until("strange.order.slice(1, 6).every(letter => debugSplit.panes[letter].frame.contentWindow.eval('engine.seat') === debugSplit.panes[letter].strategy)",
                  "each new world is seated with its own strategy")
        # Twelve worlds is the most: with eight open, the next five make four,
        # the best of them, and the page says one did not fit. Then both are
        # spent, and say why.
        press(five)
        bar.until(settled(12), "Branch 5 Next Best filled the room", seconds=60)
        assert bar.ev("strange.order.join('')") == "aijkldefghcb"
        assert bar.ev(seats) == ["stock", "s9", "s10", "s11", "s12", "s4", "s5", "s6", "s7", "s8", "s3", "jack"]
        assert bar.ev(said) == "Branch 5 Next Best: 9 1-s9, 10 1-s10, 11 1-s11, 12 1-s12, from 1. 1 more did not fit: 12 worlds is the most", bar.ev(said)
        spent = bar.ev(f"[document.querySelector('{one}').disabled, document.querySelector('{five}').disabled, document.querySelector('{five}').title]")
        assert spent == [True, True, "12 worlds are open, which is the most. Delete one to branch again"], spent
    finally:
        bar.ev("localStorage.removeItem('civvis-toy-strategies'), true")
def check_doctor_strange_world_ends(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS: a world whose game is over says how in its own box, and time runs on for the rest.

    Operator, 2026-11-26: "for doctor strange, when a screen finishes it
    should not halt the game (unless the final screen). we should make a
    quikc summary screen to describe the outcome, with maybe a "view map"
    and a "close" option".
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    said = "document.querySelector('#strange-hud [data-strange=\"say\"]').textContent"
    pane = lambda letter, code: f"debugSplit.panes.{letter}.frame.contentWindow.eval({json.dumps(code)})"
    card = lambda letter: bar.ev(pane(letter, """(() => {
      const card = document.getElementById('strange-result'), chip = document.getElementById('strange-result-chip');
      if (!card) return null;
      const text = name => (card.querySelector(name) || {}).textContent || '';
      return {shown: !card.hidden, chip: chip.hidden ? null : chip.textContent, kicker: text('.sr-kicker'), title: text('.sr-title'),
        verdict: text('.sr-verdict'), meta: text('.sr-meta'), buttons: [...card.querySelectorAll('button')].map(b => [b.textContent, b.disabled]),
        winner: getComputedStyle(document.getElementById('winner')).display};
    })()"""))
    press = lambda letter, what: bar.ev(pane(letter, f"document.querySelector({json.dumps(what)}).click(), true"))
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
    bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS")
    bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
    bar.settled()
    bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
              "its two worlds are there")
    # B's game is won on turn 4. Time runs on for A past it; B stays where its
    # game ended, and its box says so: who won, how, on which turn, with what.
    # B is the world followed, and the turn written on the line is time's, not
    # the turn B's game stopped on.
    bar.ev(pane("b", "engine.over = {turn: 4, winner: 0}, true"))
    bar.ev("strange.follow = 'b', strangeDraw(), true")
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("debugSplit.panes.a.turn >= 8 && strange.run !== null", "time runs on for A after B's game is over", seconds=30)
    # The Outcome Tracker says so too, at once: its game is over, not still to
    # be decided, whether no future of it was played or one is on its way.
    tracker = lambda letter: bar.ev(f"[...document.querySelectorAll('#strange-hud [data-current-world=\"{letter}\"], #strange-hud [data-end-world=\"{letter}\"]')]"
                                    ".map(held => [held.textContent, held.dataset.outcome])")
    assert tracker("b") == [["Game over, 1st of 2", "won"], ["rome wins, turn 4", "won"]], tracker("b")
    halfway = bar.ev("(() => { const pane = debugSplit.panes.b, kept = pane.sight;"
                     " pane.sight = {from: 1, turn: 3, done: false, limit: 250, pace: 20, seen: [], prints: new Map()};"
                     " const said = strangeEndOutcome('b'); pane.sight = kept; return [said.text, said.outcome]; })()")
    assert halfway == ["rome wins, turn 4", "won"], halfway
    assert bar.ev("[debugSplit.panes.b.turn, debugSplit.panes.b.over]") == [4, {"turn": 4, "how": "won", "who": "rome"}]
    bar.until("+document.querySelector('#strange-hud [data-strange=\"turn\"]').textContent >= 8", "the line says time's turn")
    won = card("b")
    assert won == {"shown": True, "chip": None, "kicker": "Victory", "title": "rome won", "verdict": "Science victory",
                   "meta": won["meta"], "buttons": [["View map", False], ["Close", False]], "winner": "none"}, won
    assert won["meta"].startswith("Turn 4 · Score "), won
    # View map puts the card away and leaves a chip that brings it back.
    press("b", "#strange-result [data-sr=map]")
    assert card("b")["shown"] is False and card("b")["chip"] == "★ Victory · turn 4", card("b")
    press("b", "#strange-result-chip")
    assert card("b")["shown"] is True and card("b")["chip"] is None
    # Close deletes the world while time runs on for the other.
    press("b", "#strange-result [data-sr=close]")
    bar.until("strange.order.join('') === 'a' && debugSplit.panes.b.frame.classList.contains('strange-shut')", "Close deletes B")
    went = bar.ev("debugSplit.panes.a.turn")
    bar.until(f"debugSplit.panes.a.turn >= {went + 2} && strange.run !== null", "and time runs on for A", seconds=30)
    # The last world's game is over: now time stops, and its card says so.
    # (Time is paused while its end is set, so the end is a turn still ahead.)
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("strange.run === null && strangeIdle()", "Pause stops A", seconds=30)
    end = bar.ev("debugSplit.panes.a.turn") + 3
    bar.ev(pane("a", f"engine.over = {{turn: {end}, winner: 1}}, true"))
    bar.click('#strange-hud [data-strange="play"]')
    bar.until(f"strange.run === null && debugSplit.panes.a.turn === {end}", "time stops when the last world's game is over", seconds=30)
    assert bar.ev("debugSplit.panes.a.turn") == end
    assert bar.ev(said) == f"1's game is over on turn {end}", bar.ev(said)
    lost = card("a")
    assert [lost["shown"], lost["kicker"], lost["title"], lost["buttons"]] == \
        [True, "Defeat", "greece won", [["View map", False], ["Close", True]]], lost
    bar.until(f"document.querySelector('#strange-hud [data-end-world=\"a\"]').textContent === 'greece wins, turn {end}'", "the Outcome Tracker names the winner")
    assert tracker("a") == [["Game over, 1st of 2", "lost"], [f"greece wins, turn {end}", "lost"]], tracker("a")
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_doctor_strange_time_runs_on(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS: Play Time runs on past a world that cannot play a turn, until every world is done or it is stopped.

    Operator, 2026-11-26: "play time should not stop. when clicked, it
    should compute all the way out to the end or until stopped". A world
    whose engine fails a turn (or that ends its game on a turn and says so
    only after) used to stop time for every world, saying "B stopped on
    turn N, short of turn N+1".
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    said = "document.querySelector('#strange-hud [data-strange=\"say\"]').textContent"
    pane = lambda letter, code: f"debugSplit.panes.{letter}.frame.contentWindow.eval({json.dumps(code)})"
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
    bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS")
    bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
    bar.settled()
    bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
              "its two worlds are there")
    # B's engine cannot play turn 4. Time runs on for A; B stands on turn 3
    # and the deck says so. B is the world followed, and the turn on the line
    # is time's, not the turn B stands on.
    bar.ev(pane("b", "engine.jam = 4, true"))
    bar.ev("strange.follow = 'b', strangeDraw(), true")
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("debugSplit.panes.a.turn >= 8 && strange.run !== null", "time runs on for A while B cannot play turn 4", seconds=30)
    assert bar.ev("[debugSplit.panes.b.turn, debugSplit.panes.b.stood]") == [3, 3]
    assert bar.ev(said) == "2 stopped on turn 3, short of turn 4. Time runs on for the rest", bar.ev(said)
    bar.until("+document.querySelector('#strange-hud [data-strange=\"turn\"]').textContent >= 8", "the line says time's turn")
    # Paused, and pressed again once B's engine can play the turn: B is asked
    # for its turns again and comes back to the turn the others stand on.
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("strange.run === null && strangeIdle()", "Pause stops time", seconds=30)
    bar.ev(pane("b", "engine.jam = null, true"))
    went = bar.ev("debugSplit.panes.a.turn")
    bar.click('#strange-hud [data-strange="play"]')
    bar.until(f"debugSplit.panes.a.turn >= {went + 2} && debugSplit.panes.b.turn === debugSplit.panes.a.turn && strange.run !== null",
              "B plays again and keeps pace with A", seconds=30)
    assert bar.ev("debugSplit.panes.b.stood") is None
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("strange.run === null && strangeIdle()", "Pause stops time again", seconds=30)
    # Only when no world is left that can play does time stop by itself.
    turn = bar.ev("debugSplit.panes.a.turn")
    bar.ev(pane("a", f"engine.jam = {turn + 3}, true"))
    bar.ev(pane("b", f"engine.jam = {turn + 3}, true"))
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("strange.run === null", "time stops when no world can play on", seconds=30)
    assert bar.ev("[debugSplit.panes.a.turn, debugSplit.panes.b.turn]") == [turn + 2, turn + 2]
    assert bar.ev(said) == f"1 stopped on turn {turn + 2}, 2 stopped on turn {turn + 2}: no world could play on", bar.ev(said)
    # A world that stood because its game was over, and says so only after,
    # is over: once every world is, that is what is said.
    bar.ev(f"strangeOver('a', {{turn: {turn + 2}, how: 'won'}}), strangeOver('b', {{turn: {turn + 2}, how: 'lost'}}), true")
    assert bar.ev(f"[{said}, debugSplit.panes.a.stood, debugSplit.panes.b.stood]") == ["Every world's game is over", None, None]
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_doctor_strange_leaders_and_closing(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS lights the most of each of the worlds' numbers, and each row of them can delete its world.

    Operator, 2026-11-26: "in doctor strange hud, we should highlight the top
    value in each row. so the branch with the top score, most cities, etc. we
    should also be able to exit branches. maybe from the top, have an option
    to close branches".
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    row = lambda letter: f"document.querySelector('#strange-hud [data-strange=\"numbers\"] [data-strange=\"close-{letter}\"]')"
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
    bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange's CIVVIS")
    bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
    bar.settled()
    bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
              "its two worlds are there")
    # A seats Stock, which scores two a turn to Jack's one: a few turns on, A
    # has the top score and its cell is lit, gold on a wash of gold. Both
    # hold one city, so neither city count is.
    bar.click('#strange-hud [data-strange="on10"]')
    bar.until("strange.run === null && strangeIdle() && debugSplit.panes.a.turn === 11 && debugSplit.panes.a.numbers.score > debugSplit.panes.b.numbers.score",
              "A leads on score", seconds=30)
    band = bar.ev("""(() => Object.fromEntries([...document.querySelectorAll('#strange-hud [data-strange="numbers"] .strange-world-row')].map(row =>
      [row.dataset.rowWorld, Object.fromEntries(['score', 'cities'].map(key => { const held = row.querySelector(`[data-cell="${key}"]`);
        return [key, [held.classList.contains('lead'), getComputedStyle(held.querySelector('.strange-lit') || held).backgroundColor]]; }))])))()""")
    # A row a world: A's score is lit, B's is not, and neither city count.
    assert band["a"]["score"][0] is True and band["b"]["score"][0] is False, band
    assert band["a"]["score"][1] not in ("rgba(0, 0, 0, 0)", "transparent"), band
    assert band["a"]["cities"][0] is False and band["b"]["cities"][0] is False, band
    # Each world's row has an ✕, and it deletes the world while time runs
    # on for the rest.
    assert bar.ev(f"[{row('a')}.disabled, {row('b')}.disabled, {row('b')}.getAttribute('aria-label')]")[:2] == [False, False]
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("strange.run !== null && debugSplit.panes.a.turn >= 13", "time runs", seconds=30)
    assert bar.ev(f"{row('b')}.disabled") is False, "a world can be deleted while time runs"
    bar.click('#strange-hud [data-strange="numbers"] [data-strange="close-b"]')
    bar.until("strange.order.join('') === 'a'", "B's row deletes B")
    went = bar.ev("debugSplit.panes.a.turn")
    bar.until(f"strange.run !== null && debugSplit.panes.a.turn >= {went + 2}", "and time runs on for A", seconds=30)
    assert bar.ev(f"[{row('a')}.disabled, {row('a')}.title]") == [True, "The last world stays open"]
    bar.click('#strange-hud [data-strange="play"]')
    bar.until("strange.run === null && strangeIdle()", "Pause stops A", seconds=30)
    assert not bar.dev.console, f"the page complained: {bar.dev.console}"


def check_doctor_strange_turn_box_and_games_over(bar: Bar, address: str) -> None:
    """Doctor Strange's CIVVIS: the turn's box stands still and says the games, the games that are over are listed beside it and pressed take the leftmost box, and the table sets them apart.

    Operator, 2026-12-10: "in doc strange civvis, the turn box should not be
    jumping around so much. we should have this fixed. also, we should add a
    N games x Turn 226/250 Modern Era format. box stationaruy", "as the
    simulation happens, when a game is finished we should list the games to
    the right of this box. like W135.L26 and clicking should pull up the game
    in the leftmost box", and "the player hud should use up to the top 4 to
    show the finished winning strategies. and same on bottom for losing
    strategies. we should fix the values and gray out the box as is now. but
    just denoting wining and losing strats in the list better".

    The page is opened at its own address, where it sends it by itself:
    twelve worlds, and time runs. The roster is made thirteen long, as for
    Send it.
    """
    more = [[f"s{rank}", 1000 - 10 * (rank - 2)] for rank in range(3, 14)]
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    said_turn = "+document.querySelector('#strange-hud [data-strange=\"turn\"]').textContent"
    pane = lambda letter, code: f"debugSplit.panes.{letter}.frame.contentWindow.eval({json.dumps(code)})"
    rows = """[...document.querySelectorAll('#strange-hud .strange-world-row')].map(row => { const tag = row.querySelector('.strange-tag');
      return [row.dataset.rowWorld, row.classList.contains('strange-done'), row.dataset.ended || null, tag ? tag.textContent : null, row.dataset.tier]; })"""
    boxed = """strangeBoxes().slice(0, STRANGE_BOXES_MOST).map(letter => { const held = debugSplit.panes[letter], at = held.frame.getBoundingClientRect();
      return [letter, Math.round(at.left), getComputedStyle(held.frame).visibility, held.headless === true]; })"""
    bar.ev(f"localStorage.setItem('civvis-toy-strategies', {json.dumps(json.dumps(more))}), true")
    try:
        bar.dev.call("Page.navigate", {"url": f"{address}doctor-strange"})
        bar.until(f"{ready} && location.pathname === '/doctor-strange' && state === null", "Doctor Strange's own address")
        bar.ev("engine.scores = {1: 0}, render(engineState()), true")
        bar.until("debugSplit && strange.order.length === 12 && strange.send === null && strange.run !== null",
                  "it sends it by itself: twelve worlds, and time runs", seconds=90)
        # The box is watched from here on, every few milliseconds: wherever
        # it stands is kept.
        bar.ev("window.strangeBoxSeen = new Set(); window.strangeBoxWatch = setInterval(() => {"
               " const at = document.querySelector('#strange-hud .strange-turn').getBoundingClientRect();"
               " strangeBoxSeen.add([at.left, at.right, at.top, at.bottom].map(Math.round).join()); }, 4), true")
        # Time runs through turns of one, two and three figures, and each
        # world in turn is the one followed: the worlds stand in the order of
        # their scores, and the box moved a lane for each world left of the
        # followed one until 2026-12-10.
        for letter, turn in (("a", 12), ("l", 40), ("f", 70), ("a", 104)):
            bar.ev(f"strange.follow = '{letter}', strangeDraw(), true")
            bar.until(f"{said_turn} >= {turn} && strange.run !== null", f"time runs on to turn {turn}", seconds=60)
        stood = bar.ev("[...strangeBoxSeen]")
        assert len(stood) == 1, f"the turn's box moved while time ran: {stood}"
        box = bar.ev(TURN_BOX)
        assert box["says"][:4] == ["12", "GAMES", "×", "TURN"] and int(box["says"][4]) >= 104 and box["says"][6] == "Ancient era" and box["ended"] is None, box
        table = bar.ev("(() => { const table = document.querySelector('#strange-hud .strange-versus').getBoundingClientRect(), g = strangeGeometry();"
                       " return [Math.round(table.left), g.cy]; })()")
        assert [box["at"][0], box["at"][3]] == table and box["at"][1] <= bar.ev("innerWidth") - 12, (box, table)
        # It is one width whatever it says: every number of games, every turn
        # of as many figures as the game's last turn has, and every era by
        # name. Each is written into it here, read, and put back in one go.
        wide = bar.ev("""(() => { const hud = document.getElementById('strange-hud'), box = hud.querySelector('.strange-turn');
          const seen = new Set(), look = () => seen.add(Math.round(box.getBoundingClientRect().width * 4) / 4);
          const tried = (name, texts) => { const held = hud.querySelector(name), was = held.textContent;
            for (const text of texts) { held.textContent = text; look(); }
            held.textContent = was; };
          tried('[data-strange="games"]', ['0', '1', '4', '8', '10', '12']);
          tried('[data-strange-games-word]', ['GAME', 'GAMES']);
          tried('[data-strange="turn"]', ['1', '8', '11', '48', '100', '111', '248', '888', '999']);
          tried('[data-strange="era"]', ERA_NAMES.map(name => `${titleCase(name)} era`));
          return [...seen]; })()""")
        assert len(wide) == 1, f"the turn's box is not one width: {wide}"
        # A game with a last turn says it against the turn, "226/250", and
        # the turn's slot has room for as many figures as that turn has.
        limit = bar.ev("(() => { const was = state.turn_limit; state.turn_limit = 1250; strangeDraw();"
                       " const hud = document.getElementById('strange-hud'), slot = hud.querySelector('.strange-turn-count');"
                       " const said = [hud.querySelector('[data-strange=\"limit\"]').textContent, slot.dataset.digits, slot.querySelectorAll('i').length, slot.querySelector('i').textContent];"
                       " state.turn_limit = was; strangeDraw(); return [...said, hud.querySelector('[data-strange=\"limit\"]').textContent, slot.dataset.digits]; })()")
        assert limit == ["/1250", "4", 10, "0000", "", "3"], limit
        # Where there are more worlds than boxes, a game that is over gives
        # its box to one still being played: said here of the world with the
        # first box, as though its game were over, and unsaid at once. Among
        # four worlds or fewer every world has a box and none changes places.
        gave = bar.ev("""(() => { const all = strangeOpen(), rank = [...strange.rank], first = strangeBoxes(all)[0], held = debugSplit.panes[first];
          held.over = {turn: 1, how: 'lost'};
          const order = strangeSorted(all), many = strangeBoxes(all), four = [first, ...all.filter(letter => letter !== first).slice(0, 3)];
          const few = strangeBoxes(four).join('') === strangeSorted(four).join('');
          held.over = null; strange.rank = rank;
          return [order.indexOf(first) < STRANGE_BOXES_MOST, many.join('') === [...order.filter(letter => letter !== first), first].join(''), few]; })()""")
        assert gave == [True, True, True], gave
        # Games end, some way ahead of the turn the worlds stand on (each
        # holds some of its future already): five the seat wins, five it
        # loses and one nobody wins, each on a turn of its own. World 1 plays
        # on.
        now = bar.ev("Math.max(...strangeOpen().map(letter => debugSplit.panes[letter].turn))")
        ends = {"g": (20, 0), "d": (21, 1), "e": (22, None), "c": (23, 0), "h": (24, 0), "i": (25, 0), "k": (26, 1), "j": (27, 0),
                "b": (28, 1), "f": (29, 1), "l": (30, 1)}
        for letter, (after, winner) in ends.items():
            bar.ev(pane(letter, f"engine.over = {{turn: {now + after}, winner: {json.dumps(winner)}}}, true"))
        bar.until("strangeOpen().filter(letter => debugSplit.panes[letter].over).length === 11 && "
                  f"debugSplit.panes.a.turn >= {now + 34} && strange.run !== null", "eleven games are over, and time runs on for the twelfth", seconds=90)
        how = lambda winner: "over" if winner is None else "won" if winner == 0 else "lost"
        mark = lambda letter: f"{ {'won': 'W', 'lost': 'L', 'over': 'D'}[how(ends[letter][1])] }{now + ends[letter][0]}"
        assert bar.ev("Object.fromEntries(strangeOpen().filter(letter => debugSplit.panes[letter].over).map(letter => [letter, debugSplit.panes[letter].over]))") == \
            {letter: {"turn": now + after, "how": how(winner), **({} if winner is None else {"who": ["rome", "greece"][winner]})}
             for letter, (after, winner) in ends.items()}
        # The box says the one game still being played, and has not moved.
        # Beside it the games that are over, in the order they ended: W and
        # the turn for one won, L for one lost, D for one nobody won.
        box = bar.ev(TURN_BOX)
        assert box["says"][:4] == ["1", "GAME", "×", "TURN"], box
        assert box["ended"] == [[mark(letter), f"pull-{letter}", how(ends[letter][1]), "false"] for letter in ends], box["ended"]
        assert len(bar.ev("[...strangeBoxSeen]")) == 1, f"the turn's box moved as games ended: {bar.ev('[...strangeBoxSeen]')}"
        chips = bar.ev("""(() => { const box = document.querySelector('#strange-hud .strange-turn').getBoundingClientRect(), g = strangeGeometry();
          const list = document.querySelector('#strange-hud [data-strange-ended]'), chips = [...list.children].map(chip => chip.getBoundingClientRect());
          const ink = how => getComputedStyle(list.querySelector(`[data-how="${how}"]`)).color;
          return [chips[0].left >= box.right, chips.every((chip, at) => at === 0 || chip.left >= chips[at - 1].right),
            chips.every(chip => chip.top >= box.top && chip.bottom <= g.cy - 5), list.getBoundingClientRect().right <= innerWidth - 12,
            ink('won'), ink('lost'), ink('over')]; })()""")
        assert chips == [True, True, True, True, "rgb(143, 224, 122)", "rgb(255, 138, 128)", "rgb(201, 210, 205)"], chips
        # The table: the four games won soonest at its head, the soonest
        # first, and the four lost soonest at its foot, the soonest last;
        # between them, in the table's own order, the game still playing, the
        # one nobody won, and the fifth won and the fifth lost. A game that
        # is over is grey and says how it ended after its name; the game
        # still playing is the bold one, though five rows down.
        table = bar.ev(rows)
        order = [row[0] for row in table]
        assert order[:4] == ["g", "c", "h", "i"] and order[-4:] == ["f", "b", "k", "d"], order
        assert order[4:8] == bar.ev("strangeSorted().filter(letter => 'aejl'.includes(letter))") and sorted(order[4:8]) == ["a", "e", "j", "l"], order
        for letter, done, ended, tag, tier in table:
            if letter == "a":
                assert [done, ended, tag, tier] == [False, None, None, "1"], table
            else:
                assert [done, ended, tag, tier] == [True, how(ends[letter][1]), mark(letter), "2"], (letter, table)
        look = bar.ev("""(() => { const row = letter => document.querySelector(`#strange-hud .strange-world-row[data-row-world="${letter}"]`);
          const seen = (held, what) => getComputedStyle(held)[what];
          return [seen(row('g').querySelector('[data-cell="score"]'), 'color'), seen(row('g').querySelector('[data-cell="score"]'), 'fontWeight'),
            seen(row('a').querySelector('[data-cell="score"]'), 'fontWeight'),
            seen(row('g').querySelector('.strange-tag'), 'backgroundColor'), seen(row('d').querySelector('.strange-tag'), 'backgroundColor'),
            seen(row('e').querySelector('.strange-tag'), 'backgroundColor'),
            seen(row('g').querySelector('[data-cell="score"]'), 'backgroundColor') !== seen(row('d').querySelector('[data-cell="score"]'), 'backgroundColor')]; })()""")
        assert look == ["rgb(139, 154, 148)", "400", "700", "rgb(143, 224, 122)", "rgb(255, 138, 128)", "rgb(201, 210, 205)", True], look
        # Its numbers are the ones it ended on: time runs on, and its row
        # says what it said.
        cells = "[...document.querySelector('#strange-hud .strange-world-row[data-row-world=\"g\"]').querySelectorAll('[data-cell]')].map(held => held.textContent).join('|')"
        was, went, stopped = bar.ev(cells), bar.ev("debugSplit.panes.a.turn"), bar.ev("debugSplit.panes.g.turn")
        bar.until(f"debugSplit.panes.a.turn >= {went + 5} && strange.run !== null", "time runs on for the game still playing", seconds=30)
        assert bar.ev(cells) == was and bar.ev("debugSplit.panes.g.turn") == stopped, (was, bar.ev(cells), stopped)
        # The boxes: the game still playing has the first, and the rest go to
        # games that are over, in the table's own order. The note under them
        # counts no game running without a box, and the eight that are over.
        first = bar.ev(boxed)
        assert first[0] == ["a", 0, "visible", False] and [held[0] for held in first[1:]] == bar.ev("strangeSorted().filter(letter => letter !== 'a').slice(0, 3)"), first
        note = bar.ev("document.querySelector('#strange-hud [data-strange-headless]').textContent")
        assert note.startswith("0 more games running headless · 8 over"), note
        # A game that is over, pressed in the list, has the leftmost box: K,
        # which had none. Its mark in the list is pressed, and the game still
        # playing has the next box.
        assert "k" not in [held[0] for held in first], first
        bar.click('#strange-hud [data-strange="pull-k"]')
        bar.until("strange.pulled === 'k' && debugSplit.panes.k.headless !== true && getComputedStyle(debugSplit.panes.k.frame).visibility === 'visible'",
                  "the game pressed is given a box")
        pulled = bar.ev(boxed)
        assert pulled[0] == ["k", 0, "visible", False] and pulled[1][0] == "a" and pulled[1][1] > 0, pulled
        # Its own page stands where its game stopped, and shows it.
        assert bar.ev(pane("k", "state.turn")) == bar.ev("debugSplit.panes.k.turn") and bar.ev(pane("k", "!!document.getElementById('strange-result')"))
        assert [chip[3] for chip in bar.ev(TURN_BOX)["ended"]] == ["true" if letter == "k" else "false" for letter in ends]
        # Another pressed takes the box from it; pressed again, the box is
        # let go and the game still playing has it back.
        bar.click('#strange-hud [data-strange="pull-g"]')
        bar.until("strange.pulled === 'g' && getComputedStyle(debugSplit.panes.g.frame).visibility === 'visible'", "another game pressed takes the box")
        assert bar.ev(boxed)[0] == ["g", 0, "visible", False]
        bar.click('#strange-hud [data-strange="pull-g"]')
        assert bar.ev("strange.pulled") is None and bar.ev(boxed)[0] == ["a", 0, "visible", False], bar.ev(boxed)
        assert all(chip[3] == "false" for chip in bar.ev(TURN_BOX)["ended"])
        # A world deleted while its game has the box lets go of it, and its
        # mark goes from the list.
        bar.click('#strange-hud [data-strange="pull-d"]')
        bar.until("strange.pulled === 'd'", "a game pressed has the box")
        bar.until("!document.querySelector('#strange-hud [data-strange=\"numbers\"] [data-strange=\"close-d\"]').disabled", "its row's ✕ can be pressed")
        bar.click('#strange-hud [data-strange="numbers"] [data-strange="close-d"]')
        bar.until("!strange.order.includes('d')", "the world is deleted")
        gone = bar.ev(TURN_BOX)
        assert bar.ev("strange.pulled") is None and [chip[1] for chip in gone["ended"]] == [f"pull-{letter}" for letter in ends if letter != "d"], gone
        # Through all of it the box stood where it stood.
        stood = bar.ev("clearInterval(strangeBoxWatch), [...strangeBoxSeen]")
        assert len(stood) == 1, f"the turn's box moved: {stood}"
        bar.click('#strange-hud [data-strange="play"]')
        bar.until("strange.run === null && strangeIdle()", "Pause stops the world still playing", seconds=30)
        assert not bar.dev.console, f"the page complained: {bar.dev.console}"
    finally:
        bar.ev("localStorage.removeItem('civvis-toy-strategies'), true")


def check_edge_of_tomorrow(bar: Bar, address: str) -> None:
    """Edge of Tomorrow: the played game with a jump back.

    Operator, 2026-11-25: "above civ 6 and below ai debugger add: Edge of
    Tomorrow. This should be civ 6 with a jump back (like the concept from
    the movie)".
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    # The view the AI Debugger was left in is its own, and this page, which
    # is always the Civilization VI screen, does not write over it.
    view = bar.ev("localStorage.getItem('civvis-debugger-view-v1')")
    # On a phone the standings and the tracker cover the map, sideways all of
    # it, so there it opens without them and Rankings brings them up.
    bar.dev.call("Page.enable")
    phone = bar.dev.call("Page.addScriptToEvaluateOnNewDocument", {"source": "window.CIVVIS_PHONE = true;"})
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=tomorrow&on=phone"})
    bar.until(f"{ready} && location.search === '?mode=tomorrow&on=phone' && state === null", "Edge of Tomorrow on a phone")
    assert bar.ev("(render(engineState()), [rankingsReportOpen, soloRankingsSettled])") == [False, True]
    bar.dev.call("Page.removeScriptToEvaluateOnNewDocument", {"identifier": phone["identifier"]})
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=tomorrow"})
    bar.until(f"{ready} && location.search === '?mode=tomorrow' && state === null", "the page, asked for as Edge of Tomorrow")
    assert bar.ev("[TOMORROW, STRANGE, SOLO_UI, document.documentElement.classList.contains('tomorrow')]") == \
        [True, False, True, True]

    def key(letter: str, target: str = "body", **options: bool) -> bool:
        """Whether the page took the key, as opposed to leaving it to the focused control."""
        event = json.dumps({"key": letter, "bubbles": True, "cancelable": True, **options})
        return bar.ev(f"!document.querySelector({json.dumps(target)}).dispatchEvent(new KeyboardEvent('keydown', {event}))")

    def play(turns: int) -> int:
        """Turns played, whoever played them: the seat's turn opens again each time."""
        return bar.ev("(async () => { for (let n = 0; n < %d; n++) render(await fetchJSON('/debug', {method: 'POST',"
                      " body: JSON.stringify({op: 'step', strategy: 'jack'})})); return state.turn; })()" % turns)

    def rail() -> dict:
        return bar.ev("""(() => {
          const marks = kind => [...document.querySelectorAll(`#tmr-rail .${kind}`)].map(mark =>
            ({left: mark.style.left, width: mark.style.width, title: mark.title, text: mark.textContent, hand: mark.classList.contains('tmr-by-hand')}));
          const jump = document.getElementById('tmr-jump'), wake = document.getElementById('tmr-wake');
          return {now: marks('tmr-now'), wake: marks('tmr-wake'), lived: marks('tmr-lived'), done: marks('tmr-done'),
            ends: marks('tmr-end'), mem: marks('tmr-mem'), loop: document.getElementById('tmr-loop').textContent,
            said: document.getElementById('tmr-said').textContent,
            jump: {off: jump.disabled, to: jump.querySelector('small').textContent, due: jump.classList.contains('tmr-due')},
            here: {off: wake.disabled, says: wake.textContent}};
        })()""")

    # A game of forty turns in which Greece declares war on the seat on turn 4.
    assert not key("k")
    bar.ev("engine.limit = 40, engine.raids = [4], render(engineState()), true")
    bar.until("document.getElementById('tomorrowbar') && !document.getElementById('tomorrowbar').hidden",
              "the bar of Edge of Tomorrow is there")
    # Operator, 2026-11-26: "lets move the civvis: edge of tomorrow top bar
    # to the bottom of the screen". The bar stands across the foot of the
    # window from where the map area begins, with the map area ending above
    # it. The debugger's own bar is out of sight and holds no room.
    shape = bar.ev("""(() => {
      const box = id => { const r = document.getElementById(id).getBoundingClientRect();
        return {left: Math.round(r.left), top: Math.round(r.top), right: Math.round(r.right), bottom: Math.round(r.bottom), height: Math.round(r.height)}; };
      const root = document.documentElement, debug = document.getElementById('debugbar');
      return {bar: box('tomorrowbar'), area: box('maparea'), wide: innerWidth, tall: innerHeight, docked: root.classList.contains('tmr-docked'),
        foot: getComputedStyle(root).getPropertyValue('--tmr-bottom').trim(),
        debug: debug ? getComputedStyle(debug).display : 'none', debugDocked: root.classList.contains('dbg-docked')};
    })()""")
    assert shape["bar"]["left"] == 200 and shape["bar"]["bottom"] == shape["tall"] and shape["bar"]["right"] == shape["wide"], shape
    assert shape["bar"]["height"] > 40 and shape["area"]["top"] == 0 and shape["area"]["bottom"] == shape["bar"]["top"], shape
    assert shape["docked"] is True and shape["foot"] == f"{shape['bar']['height']}px", shape
    assert shape["debug"] == "none" and shape["debugDocked"] is False, shape
    # Operator, 2026-11-26: "on the right, the biuttons shold be: (top row):
    # turns, civ ai (bottom row): jump back, auto-play N turns, wake here. new
    # game remains in the left panel." The left panel's Auto-play is in the
    # bar, its pickers over the buttons, and its place in the left panel is
    # gone; Start new game stays there.
    acts = bar.ev("""(() => {
      const box = el => { const r = el.getBoundingClientRect(); return {left: Math.round(r.left), right: Math.round(r.right), top: Math.round(r.top), bottom: Math.round(r.bottom)}; };
      const field = id => box(document.getElementById(id).closest('label'));
      const button = id => box(document.getElementById(id));
      const inBar = id => !!document.getElementById(id).closest('#tomorrowbar .tmr-acts');
      return {turns: field('autoplayturns'), ai: field('autoplaystrategy'),
        jump: button('tmr-jump'), autoplay: button('autoplaybtn'), wake: button('tmr-wake'),
        inBar: ['autoplayturns', 'autoplaystrategy', 'autoplaybtn', 'autoplaynote'].every(inBar),
        footer: getComputedStyle(document.getElementById('humanfooter')).display,
        fresh: !!document.getElementById('restart-sim').closest('#side')};
    })()""")
    assert acts["inBar"] is True and acts["footer"] == "none" and acts["fresh"] is True, acts
    top, low = (acts["turns"], acts["ai"]), (acts["jump"], acts["autoplay"], acts["wake"])
    assert max(box["bottom"] for box in top) <= min(box["top"] for box in low), acts
    assert acts["turns"]["right"] <= acts["ai"]["left"], acts
    assert acts["jump"]["right"] <= acts["autoplay"]["left"] and acts["autoplay"]["right"] <= acts["wake"]["left"], acts
    assert acts["turns"]["left"] == acts["jump"]["left"] and acts["ai"]["right"] == acts["wake"]["right"], acts
    # Operator, 2026-11-26: "lets make sure the buttons in the lower right
    # aren't moving around when simming". The three buttons fill fixed
    # columns, so the words Auto-play takes as it plays move nothing: not
    # the buttons, not the pickers over them. And "make the turn selection
    # and (rename to CIVVIS AI:) things a bit large/taller".
    steady = bar.ev("""(() => {
      const spot = () => JSON.stringify(['tmr-jump', 'autoplaybtn', 'tmr-wake', 'autoplayturns', 'autoplaystrategy'].map(id => {
        const r = document.getElementById(id).getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top), Math.round(r.width)]; }));
      const button = document.getElementById('autoplaybtn'), words = button.innerHTML, widths = () =>
        ['tmr-jump', 'autoplaybtn', 'tmr-wake'].map(id => Math.round(document.getElementById(id).getBoundingClientRect().width));
      const before = spot(), wide = widths();
      button.textContent = '⏹ Stop · 1 turn left'; const short = spot();
      button.textContent = '▶▶ Auto-play 250 turns'; const long = spot();
      button.innerHTML = words;
      return {same: before === short && short === long, widths: wide,
        name: document.querySelector('#autoplaybar .tmr-ai > span').textContent,
        tall: ['autoplayturns', 'autoplaystrategy'].map(id => Math.round(document.getElementById(id).getBoundingClientRect().height))};
    })()""")
    assert steady == {"same": True, "widths": [150, 204, 150], "name": "CIVVIS AI", "tall": [36, 36]}, steady
    # Operator, 2026-11-26: "move the menu with quick deals and other stuff
    # inside, to the left of the victory tracker", and "lets start with the
    # player hud a more minimized size. turn count should completely show.
    # the stuff below it can be covered by the minimiziation". The hooks'
    # column beside the tracker was undone on 2026-11-27 (below). The
    # stand-in page has no Civilization VI screen, so the page's styles are
    # read. The standings are sized to the turn count: on a turn box of its
    # shape the height asked for ends 8px under it.
    placed = bar.ev("""(() => {
      const rules = [...document.styleSheets].flatMap(sheet => { try { return [...sheet.cssRules]; } catch (_) { return []; } })
        .filter(rule => rule.style);
      const lead = 'html.tomorrow body.civ6-frame.rankings-open #maparea:not(.player-hud-compact) ';
      const at = pick => rules.find(rule => rule.selectorText === lead + pick) || {style: {}};
      const hooks = at('#hooksbar').style;
      const hud = document.createElement('div');
      hud.style.cssText = 'position: fixed; top: 100px; left: 0; width: 200px; height: 300px; padding: 6px; box-sizing: border-box';
      hud.innerHTML = '<section class="victory-turn" style="display: block; height: 288px; margin: 0; padding: 0; box-sizing: border-box">' +
        '<div style="height: 40px"></div><div class="turn-count" style="height: 30px; margin: 0"></div>' +
        '<div class="turn-settings"><div style="height: 50px"></div></div></section>';
      document.body.append(hud);
      const need = measureTurnPlateNeed(hud);
      hud.remove();
      // The hooks stand as on every Civilization VI screen, a row in their
      // own order (operator 2026-11-27: "the bar with espioage should be in
      // the normal order and horizontal"): no rule of this page moves them.
      const moved = rules.filter(rule => /html\\.tomorrow[^{]*#(hooksbar|hooktabs)/.test(rule.selectorText)).map(rule => rule.selectorText);
      return {column: hooks.flexDirection || null, moved, tracker: at('#victoryhud').style.top || null, need};
    })()""")
    assert placed == {"column": None, "moved": [], "tracker": None, "need": 90}, placed
    # The yield strip is gone (operator 2026-11-27: "from edge of tomorrow
    # we can remove the old yield hud with science, culture, etc."), and so is
    # the room kept for it: the screen's own rules, which count its height,
    # stand the standings at the top and the bars and tracker under them. The
    # rules that set the strip under the standings went with it.
    strip = bar.ev("""(() => {
      const rules = [...document.styleSheets].flatMap(sheet => { try { return [...sheet.cssRules]; } catch (_) { return []; } })
        .filter(rule => rule.style);
      const at = pick => (rules.find(rule => rule.selectorText === pick) || {style: {getPropertyValue: () => ''}}).style;
      return {height: at('html.tomorrow body.civ6-frame #maparea').getPropertyValue('--civtop-height').trim(),
        under: rules.some(rule => rule.style.getPropertyValue('--tmr-civtop-top'))};
    })()""")
    assert strip == {"height": "0px", "under": False}, strip
    # What Auto-play's note says is said on the bar.
    bar.ev("document.getElementById('autoplaynote').textContent = 'Stopped · 3 turns unplayed', true")
    bar.until("document.getElementById('tmr-said').textContent === 'Stopped · 3 turns unplayed'", "the note is said on the bar")
    bar.ev("document.getElementById('autoplaynote').textContent = '', tomorrowSay(''), tomorrowDraw(false), true")
    # Operator, 2026-11-26: "civvis: edge of tomortrow should not have the
    # world minimap or <...(spin)x thing showing", and "we should also have
    # the victory tracker and player hud showing for this. and the governors
    # / tech / policy screen". The minimap and the map's controls are put
    # away; the Rankings (the standings and the victory tracker) were opened
    # before the first state was drawn, with the kept choice left unread; and
    # the seat's research box is asked for, without the live mirror's Pause
    # and New game.
    shown = bar.ev("""(() => {
      const hidden = [...document.styleSheets].flatMap(sheet => { try { return [...sheet.cssRules]; } catch (_) { return []; } })
        .filter(rule => rule.style && rule.style.display === 'none' && rule.style.getPropertyPriority('display') === 'important')
        .flatMap(rule => rule.selectorText.split(',').map(part => part.trim()));
      return {map: ['.minimap-frame', '#map-controls-dock'].map(pick => getComputedStyle(document.querySelector(pick)).display),
        ranked: [rankingsReportOpen, soloRankingsSettled], tracker: window.civvisSeatTracker,
        live: ['.livepause-buttons', '#livepause-note'].filter(part => hidden.includes('html.tomorrow ' + part))};
    })()""")
    assert shown == {"map": ["none", "none"], "ranked": [True, True], "tracker": True,
                     "live": [".livepause-buttons", "#livepause-note"]}, shown
    # Operator, 2026-11-26: "civ autoplay should be gold and new game grey.
    # in civ edge of tomorrow". The left panel's Auto-play wears the gold and
    # its Start new game the plain grey, where the page's own rules have them
    # the other way round.
    paint = bar.ev("""(() => {
      const look = id => getComputedStyle(document.getElementById(id)).backgroundImage;
      return {autoplay: look('autoplaybtn'), fresh: look('restart-sim')};
    })()""")
    assert paint["autoplay"].startswith("linear-gradient(135deg, rgb(216, 182, 99)"), paint
    assert paint["fresh"].startswith("linear-gradient(rgb(35, 39, 42)"), paint
    # The seat is the person's: nothing is asked of the engine to open the
    # game, where the AI Debugger seats its best Civ AI.
    assert bar.sent() == [], bar.sent()
    # And its only decisions are Auto-play and the jump (operator,
    # 2026-11-26: "a player's only controls are the auto play stuff and the
    # jump back / wake here ... the bottom stuff that player make decisions
    # we gotta remove"): the unit's commands, the turn's action panel, the
    # research and civic prompts are not shown, and End turn sent by hand
    # (a key, a tree) asks the engine nothing and leaves the turn open.
    # Operator, 2026-11-29, after #6126 had handed the seat back: "just
    # picking a streatgy and running and jumping back. player shouldn't be
    # able to move units around or select other things". The map picks
    # nothing out (`civvisSeatLookOnly`, read by app.js's map presses, keys
    # and city screen), the whole notice rail is gone, and the research box
    # is read rather than pressed.
    hands = bar.ev("""(async () => {
      const gone = id => { const held = document.getElementById(id); return held ? getComputedStyle(held).display === 'none' : 'absent'; };
      const turn = state.turn;
      await send({type: 'end_turn'});
      // The stand-in page has no Civilization VI screen, so the rule that
      // takes it away is read from the page's styles.
      const hidden = [...document.styleSheets].flatMap(sheet => { try { return [...sheet.cssRules]; } catch (_) { return []; } })
        .filter(rule => rule.style && rule.style.display === 'none' && rule.style.getPropertyPriority('display') === 'important')
        .flatMap(rule => rule.selectorText.split(',').map(part => part.trim()));
      const inert = [...document.styleSheets].flatMap(sheet => { try { return [...sheet.cssRules]; } catch (_) { return []; } })
        .filter(rule => rule.style && rule.style.pointerEvents === 'none').map(rule => rule.selectorText);
      return {off: window.civvisSeatHandsOff, look: window.civvisSeatLookOnly, same: state.turn === turn, pending: turnAdvancePending,
              autoplay: gone('autoplaybtn') === false,
              gone: ['#ubar', '#actionpanel', '#worldtracker', '#notify', '#civtop'].filter(part => hidden.includes('html.tomorrow ' + part)),
              read: inert.includes('html.tomorrow #livetracker .lt-study')};
    })()""")
    assert hands == {"off": True, "look": True, "same": True, "pending": False, "autoplay": True,
                     "gone": ["#ubar", "#actionpanel", "#worldtracker", "#notify", "#civtop"], "read": True}, hands
    assert bar.sent() == [], bar.sent()
    # Loop 1, on the first turn: there is nothing to jump back from and the
    # wake point is where it is.
    seen = rail()
    assert seen["loop"] == "1" and [mark["text"] for mark in seen["now"]] == ["1"], seen
    assert seen["jump"] == {"off": True, "to": "to turn 1", "due": False}, seen
    assert seen["here"] == {"off": True, "says": "Checkpoint here"}, seen
    assert seen["ends"] == [] and seen["mem"] == [], seen
    assert "Going badly? Jump back to turn 1." in seen["said"], seen
    assert not key("j") and not key("l")

    # K presses the relocated Auto-play control, including when it is Stop.
    # The toy does not run Auto-play itself, but records the button's effect.
    bar.ev("document.getElementById('autoplaybtn').onclick = () => { autoplaying = !autoplaying; }, true")
    assert key("k") and bar.ev("autoplaying")
    assert not key("k", repeat=True) and bar.ev("autoplaying")
    assert not key("k", metaKey=True) and bar.ev("autoplaying")
    assert not key("k", "#autoplayturns") and bar.ev("autoplaying")
    bar.ev("toyScreenOpen = true")
    assert not key("k") and bar.ev("autoplaying")
    bar.ev("toyScreenOpen = false")
    assert key("k") and not bar.ev("autoplaying")

    # Five turns on. The line is the whole game, turn 1 to turn 40: the open
    # turn stands 5 of its 39 turns along, with this loop's turns drawn up to
    # it from the turn woken on. The war of turn 4 is behind, and is this
    # loop's own to have seen.
    assert play(5) == 6
    seen = rail()
    assert seen["now"][0]["text"] == "6" and seen["now"][0]["left"] == "12.82%", seen
    assert seen["wake"][0]["left"] == "0%" and seen["done"][0]["width"] == "12.82%", seen
    assert seen["jump"]["off"] is False and seen["here"] == {"off": False, "says": "Checkpoint here"}, seen
    assert seen["mem"] == [] and seen["ends"] == [], seen
    assert bar.ev("[...tomorrow.now.values()]") == \
        [{"turn": 4, "kind": "declared", "loop": 1, "text": "greece declared war on rome"}]

    # Jump back. The engine is asked for the turn woken on, by name, once.
    # It is loop 2, the next unit waiting for orders is taken up as at the
    # top of any turn, and the banners take attendance again: they compare a
    # turn with the one before it, and announced a peace for a war not begun.
    # A banner that is up or waiting is of the turn that was left, and goes.
    bar.forget()
    bar.ev("""painted.length = 0, rivalsWorld = 7, boostsWorld = 7, momentQueue.push('a banner'), momentsShowing = 1,
      document.getElementById('moments').innerHTML = '<button class="moment">A new age</button>', true""")
    assert key("j")
    bar.until("state.turn === 1 && tomorrow.loop === 2 && tomorrowIdle()", "the world is back on the turn woken on, in loop 2")
    assert bar.sent() == [{"op": "jump", "turn": 1}], bar.sent()
    assert bar.ev("[painted.includes('advanceToNextActionUnit'), rivalsWorld, boostsWorld, momentQueue.length, momentsShowing,"
                  " document.querySelectorAll('#moments .moment').length]") == [True, None, None, 0, 0, 0]
    # Where loop 1 ended is on the line, as an end by hand, and what it saw
    # done to the seat is ahead of the open turn: the war, on turn 4.
    seen = rail()
    assert seen["loop"] == "2" and seen["now"][0]["text"] == "1", seen
    assert seen["ends"] == [{"left": "12.82%", "width": "", "title": "Loop 1 ended on turn 6: jumped back by hand", "text": "↺", "hand": True}], seen
    assert seen["mem"] == [{"left": "7.69%", "width": "", "title": "Loop 1, turn 4: greece declared war on rome", "text": "⚔", "hand": False}], seen
    assert seen["lived"][0]["width"] == "12.82%" and seen["done"][0]["width"] == "0%", seen
    assert seen["said"] == "Loop 1 ended on turn 6: jumped back by hand", seen
    assert seen["jump"]["off"] is True and seen["here"]["off"] is True, seen
    # A turn on, the bar says what is remembered of the turns ahead.
    assert play(1) == 2
    assert rail()["said"] == "Seen in loop 1: turn 4, greece declared war on rome"

    # Checkpoint here, on turn 3 (operator, 2026-11-26: "Change "wake here"
    # to "Checkpoint here""): the world as it stands is kept as a save point
    # of the engine's under the page's one name, and a jump back wakes there.
    assert play(1) == 3
    bar.forget()
    assert key("l")
    bar.until("tomorrow.wake.turn === 3 && tomorrowIdle()", "the wake point is moved to the open turn")
    assert bar.sent() == [{"op": "save_point", "name": "Edge of Tomorrow"}], bar.sent()
    kept = bar.ev("tomorrow.wake")
    assert kept["save"] == bar.ev("engine.saves.find(save => save.name === 'Edge of Tomorrow').id") and kept["acted"] == 0, kept
    seen = rail()
    assert seen["wake"][0]["left"] == "5.13%" and seen["jump"] == {"off": True, "to": "to turn 3", "due": False}, seen
    # Standing on the checkpoint, the button clears it.
    assert seen["here"] == {"off": False, "says": "Clear checkpoint"}, seen
    assert seen["said"] == "Checkpoint on turn 3: a jump back now returns here", seen
    # Past turn 4 nothing remembered is ahead any more.
    assert play(2) == 5
    assert rail()["mem"] == []

    # The seat falls. The page draws its own result card, offering another
    # game and counting down to one; a lost game is not the end of this one,
    # so the count is called off and the card is the loop's, with the jump
    # back where the new game was offered and a count of its own.
    cleared = bar.ev("finale.cleared")
    bar.ev("engine.falls = 5, render(engineState()), true")
    bar.until("document.querySelector('#winner .tmr-card') && tomorrow.count", "a lost loop has its card and its count")
    card = bar.ev("""(() => { const card = document.getElementById('winner');
      return {text: card.textContent.replace(/\\s+/g, ' ').trim(), restart: !!document.getElementById('finale-restart'),
        visible: card.classList.contains('visible'), jump: document.getElementById('tmr-card-jump').textContent,
        left: tomorrow.count.left, cleared: finale.cleared, fate: tomorrow.fate}; })()""")
    assert card["visible"] is True and card["restart"] is False and card["cleared"] == cleared + 1, card
    assert "Loop 2 ends · Turn 5" in card["text"] and "rome has been defeated" in card["text"], card
    assert "The world goes back to turn 3, as it stood" in card["text"], card
    assert card["jump"] == "Jump back to turn 3 (8)" and card["left"] == 8, card
    assert card["fate"] == {"how": "fell", "words": "rome has been defeated"}, card
    assert rail()["here"]["off"] is True
    # The page draws its card again whenever the result's signature changes,
    # and the loop's card takes its place again, the count to a new game
    # called off again. The count to the jump goes on as it was.
    bar.ev("document.getElementById('winner').dataset.signature = 'another', render(engineState()), true")
    assert bar.ev("[!!document.querySelector('#winner .tmr-card'), !!document.getElementById('finale-restart'), finale.cleared, !!tomorrow.count]") == \
        [True, False, cleared + 2, True]
    # Look around first: the count stops and the card is put away, and the
    # bar's Jump back waits, lit.
    bar.click("#tmr-card-stay")
    looking = bar.ev("""[tomorrow.count, tomorrow.looking, document.documentElement.classList.contains('tmr-looking'),
      getComputedStyle(document.getElementById('winner')).display]""")
    assert looking == [None, True, True, "none"], looking
    assert rail()["jump"] == {"off": False, "to": "to turn 3", "due": True}
    # Jump back from the bar: to the save point the wake point is kept as.
    bar.forget()
    bar.click("#tmr-jump")
    bar.until("state.turn === 3 && tomorrow.loop === 3 && tomorrowIdle()", "the world is back on the moved wake point, in loop 3")
    assert bar.sent() == [{"op": "goto_save", "id": kept["save"]}], bar.sent()
    gone = bar.ev("""[document.getElementById('winner').classList.contains('visible'), document.getElementById('winner').children.length,
      document.documentElement.classList.contains('tmr-looking'), tomorrow.fate, tomorrow.looking]""")
    assert gone == [False, 0, False, None, False], gone
    seen = rail()
    # Loop 1's end, by hand on turn 6, and loop 2's, a defeat on turn 5.
    assert [(end["title"], end["text"], end["hand"]) for end in seen["ends"]] == [
        ("Loop 1 ended on turn 6: jumped back by hand", "↺", True),
        ("Loop 2 ended on turn 5: rome has been defeated", "✕", False)], seen
    assert seen["loop"] == "3" and seen["jump"]["due"] is False, seen

    # Left alone, a lost loop jumps back when its count runs out.
    assert play(2) == 5
    bar.until("tomorrow.count && tomorrow.count.left === 8", "the next defeat counts down again")
    bar.forget()
    bar.ev("tomorrow.count.left = 1, true")
    bar.until("state.turn === 3 && tomorrow.loop === 4 && tomorrowIdle()", "the count ran out and the world went back", seconds=10)
    assert bar.sent() == [{"op": "goto_save", "id": kept["save"]}], bar.sent()
    assert bar.ev("tomorrow.count") is None

    # Somebody else wins: that is a lost loop too, and its card says who
    # won and how. The card's own button jumps at once.
    bar.ev("engine.falls = null, engine.over = {turn: 4, winner: 1}, true")
    assert play(1) == 4
    bar.until("document.querySelector('#winner .tmr-card') && tomorrow.count", "a game somebody else won is a lost loop")
    assert "greece won: Science victory" in bar.ev("document.getElementById('winner').textContent")
    bar.click("#tmr-card-jump")
    bar.until("state.turn === 3 && tomorrow.loop === 5 && tomorrowIdle()", "the card's button jumps back")

    # The seat wins: the page's own card stands, another game on offer, and
    # says which loop won it. Nothing counts down to a jump, and the count
    # to another game is the page's own to keep. Jump back is still there.
    cleared = bar.ev("finale.cleared")
    bar.ev("engine.over = {turn: 4, winner: 0}, true")
    assert play(1) == 4
    won = bar.ev("""[!!document.getElementById('finale-restart'), !!document.querySelector('#winner .tmr-card'),
      [...document.querySelectorAll('#winner .tmr-won')].map(line => line.textContent), tomorrow.count, finale.cleared,
      tomorrow.fate, document.getElementById('tmr-jump').disabled]""")
    assert won == [True, False, ["Won on loop 5"], None, cleared, {"how": "won", "words": "rome won"}, False], won
    # Drawn again, the card says it once.
    bar.ev("render(engineState()), true")
    assert bar.ev("document.querySelectorAll('#winner .tmr-won').length") == 1

    # Back on the moved wake point, the button moves the wake point to the
    # first turn again: the save point is let go of, and a jump goes there.
    bar.ev("engine.over = null, true")
    bar.click("#tmr-jump")
    bar.until("state.turn === 3 && tomorrow.loop === 6 && tomorrowIdle()", "a won game is jumped back from too")
    # A wake point is only as good as the save point the engine holds for
    # it: with that gone from the engine, a jump back wakes on turn 1.
    held = bar.ev("JSON.stringify(engine.saves)")
    bar.ev("engine.saves = [], render(engineState()), true")
    assert bar.ev("tomorrow.wake") == {"turn": 1, "save": None, "acted": 0}
    assert rail()["jump"]["to"] == "to turn 1"
    bar.ev(f"engine.saves = {held}, tomorrow.wake = {json.dumps(kept)}, render(engineState()), true")
    assert rail()["here"] == {"off": False, "says": "Clear checkpoint"}
    bar.forget()
    assert key("l")
    bar.until("tomorrow.wake.save === null && tomorrowIdle()", "the wake point is back on the first turn")
    assert bar.sent() == [{"op": "drop_save", "id": kept["save"]}], bar.sent()
    assert bar.ev("tomorrow.wake") == {"turn": 1, "save": None, "acted": 0}
    seen = rail()
    assert seen["jump"] == {"off": False, "to": "to turn 1", "due": False} and seen["here"] == {"off": False, "says": "Checkpoint here"}, seen
    bar.forget()
    bar.click("#tmr-jump")
    bar.until("state.turn === 1 && tomorrow.loop === 7 && tomorrowIdle()", "and a jump back wakes on turn 1")
    assert bar.sent() == [{"op": "jump", "turn": 1}], bar.sent()

    # With little room the line goes under the name and the buttons, nothing
    # is cut off, and the map area still ends above the whole bar.
    # (At 1,000 wide the line was 14 pixels long until 2026-12-25.)
    for width in (1000, 760):
        bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 800, "deviceScaleFactor": 1, "mobile": False})
        bar.until(f"innerWidth === {width}", "the window is narrow")
        bar.ev("window.dispatchEvent(new Event('resize')), true")
        narrow = bar.ev("""(() => { const top = pick => Math.round(document.querySelector(pick).getBoundingClientRect().top);
          const box = document.getElementById('tomorrowbar'), rect = box.getBoundingClientRect();
          return {name: top('#tomorrowbar .tmr-name'), acts: top('#tomorrowbar .tmr-acts'), track: top('#tomorrowbar .tmr-track'),
            line: document.getElementById('tmr-rail').offsetWidth,
            fits: box.scrollWidth <= box.clientWidth, right: Math.round(rect.right), wide: innerWidth,
            jump: Math.round(document.getElementById('tmr-wake').getBoundingClientRect().right),
            area: Math.round(document.getElementById('maparea').getBoundingClientRect().bottom), top: Math.round(rect.top),
            bottom: Math.round(rect.bottom), tall: innerHeight}; })()""")
        assert narrow["track"] > narrow["name"] and narrow["track"] > narrow["acts"] and narrow["line"] > 300, narrow
        assert narrow["fits"] is True and narrow["jump"] <= narrow["right"] == narrow["wide"], narrow
        assert narrow["area"] == narrow["top"] and narrow["bottom"] == narrow["tall"], narrow
    # On a phone they stand one under the other. Until 2026-12-23 the buttons
    # took more than the window: the name lay over Jump back, and the CIVVIS
    # AI picker, Checkpoint here and the sentence ran off the edge. (The left
    # panel floats over a phone's map; this stand-in's stands beside it.)
    bar.ev("document.getElementById('side').style.display = 'none', true")
    for width in (390, 320):
        bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 800, "deviceScaleFactor": 1, "mobile": False})
        bar.until(f"innerWidth === {width}", "the window is a phone's")
        bar.ev("""document.getElementById('autoplaybtn').textContent = '▶▶ Auto-play 250 turns',
          tomorrowSay('Going badly? Jump back to turn 1. What you saw stays marked here'), window.dispatchEvent(new Event('resize')), true""")
        phone = bar.ev("""(() => {
          const box = pick => { const r = document.querySelector(pick).getBoundingClientRect(); return {left: r.left, right: r.right, top: r.top, bottom: r.bottom}; };
          const cut = pick => { const one = document.querySelector(pick); return Math.max(one.scrollWidth - one.clientWidth, one.scrollHeight - one.clientHeight - 2); };
          const rows = ['#tomorrowbar .tmr-name', '#tomorrowbar .tmr-rail', '#tomorrowbar .tmr-said', '#tomorrowbar .tmr-acts'].map(box);
          const parts = ['#autoplayturns', '#autoplaystrategy', '#tmr-jump', '#autoplaybtn', '#tmr-wake', '#tmr-said'];
          return {apart: rows.every((row, i) => !i || row.top >= rows[i - 1].bottom), inside: parts.map(box).every(r => r.left >= 0 && r.right <= innerWidth),
            cut: parts.map(pick => [pick, cut(pick)]).filter(([, over]) => over > 1), foot: Math.round(box('#tomorrowbar').bottom), tall: innerHeight,
            map: Math.round(box('#maparea').bottom - box('#tomorrowbar').top), height: box('#tomorrowbar').bottom - box('#tomorrowbar').top};
        })()""")
        assert phone["apart"] and phone["inside"] and phone["cut"] == [], (width, phone)
        assert phone["foot"] == phone["tall"] and phone["map"] == 0 and phone["height"] < 220, (width, phone)
    # Held sideways it is one row over a lower line, with the sentence under
    # it: the bar took 161 of 390 pixels until 2026-12-25.
    bar.ev("document.documentElement.classList.add('phone'), true")
    for width, height in ((844, 390), (667, 375)):
        bar.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": height, "deviceScaleFactor": 1, "mobile": False})
        bar.until(f"innerWidth === {width}", "the phone is on its side")
        bar.ev("window.dispatchEvent(new Event('resize')), true")
        side = bar.ev("""(() => {
          const box = pick => { const r = document.querySelector(pick).getBoundingClientRect(); return {left: r.left, right: r.right, top: r.top, bottom: r.bottom, wide: r.width}; };
          const row = ['#tmr-loop', '#autoplayturns', '#autoplaystrategy', '#tmr-jump', '#autoplaybtn', '#tmr-wake'].map(box), line = box('#tmr-rail'), said = box('#tmr-said'), bar = box('#tomorrowbar');
          return {row: row.every((one, i) => one.wide > 0 && (!i || one.left >= row[i - 1].right) && one.right <= innerWidth && one.bottom <= line.top + 5),
            line: line.wide > innerWidth - 40, said: said.top >= line.bottom && said.bottom <= innerHeight && said.wide > 300,
            foot: Math.round(bar.bottom) === innerHeight, height: bar.bottom - bar.top, map: Math.round(box('#maparea').bottom - bar.top)};
        })()""")
        assert side.pop("height") <= 110 and side == {"row": True, "line": True, "said": True, "foot": True, "map": 0}, (width, side)
    bar.ev("document.documentElement.classList.remove('phone'), true")
    bar.ev("document.getElementById('side').style.display = '', tomorrowSay(''), tomorrowDraw(false), true")
    bar.dev.call("Emulation.clearDeviceMetricsOverride")
    bar.until("innerWidth > 760", "the window is wide again")
    bar.ev("window.dispatchEvent(new Event('resize')), true")

    # Another game is loop 1 again, with nothing remembered and the wake
    # point on its first turn.
    bar.ev("""engine.seed = 8, engine.turn = 1, engine.marks = [1], engine.worlds = {1: 1}, engine.by = {}, engine.saves = [],
      engine.raids = [], render(engineState()), true""")
    seen = rail()
    assert seen["loop"] == "1" and seen["ends"] == [] and seen["mem"] == [] and seen["jump"]["off"] is True, seen
    assert bar.ev("[tomorrow.loop, tomorrow.ends.length, tomorrow.seen.size, tomorrow.wake.turn, tomorrow.wake.save]") == [1, 0, 0, 1, None]
    # And the AI Debugger's view is as it was left.
    assert bar.ev("localStorage.getItem('civvis-debugger-view-v1')") == view

    # The map is framed on the ground the screen leaves open (operator
    # 2026-11-26: "please try to center edge of tomorrow map a bit bettter ,
    # consider what is on the screen"). A strip along a third or more of an
    # edge moves it in: the top strip and the launch buttons the top, the
    # tools the right. A box in a corner, smaller than that both ways, does
    # not cost the map a whole strip. (Overlays at fixed places, measured
    # against a canvas at the page's corner.)
    ground = bar.ev("""(() => {
      const had = window.cv; window.cv = document.documentElement;
      const made = [['civtop', 0, 10, 1000, 40], ['launchbar', 10, 50, 480, 110], ['hooksbar', 940, 50, 1000, 400]].map(([id, l, t, r, b]) => {
        let el = document.getElementById(id); const fresh = !el;
        if (fresh) { el = document.createElement('div'); el.id = id; document.body.append(el); }
        const was = el.getAttribute('style');
        el.setAttribute('style', `position:fixed;display:block;visibility:visible;left:${l}px;top:${t}px;width:${r - l}px;height:${b - t}px`);
        return [el, fresh, was]; });
      const corner = {left: 800, right: 1000, top: 650, bottom: 760};
      const open = tomorrowOpenGround({left: 0, right: 1000, top: 0, bottom: 800}, corner);
      const tall = tomorrowOpenGround({left: 0, right: 1000, top: 0, bottom: 800}, {left: 900, right: 1000, top: 300, bottom: 760});
      for (const [el, fresh, was] of made) { if (fresh) el.remove(); else if (was === null) el.removeAttribute('style'); else el.setAttribute('style', was); }
      window.cv = had;
      return [[open.left, open.right, open.top, open.bottom], [tall.left, tall.right, tall.top, tall.bottom], typeof openBesideBox === 'undefined' || openBesideBox === tomorrowOpenGround];
    })()""")
    assert ground == [[0, 940, 110, 800], [0, 900, 110, 800], True], ground


def check_three_fronts(bar: Bar, address: str) -> None:
    """CIVVIS: Three Fronts: one civilization of four watched, a card for each
    of its three rivals, the shape of the fighting, and the wire.

    Operator, 2026-12-02: "civ mode where we watch one civ in 4p tetrahedron
    or whatever. game commentary on the 3 separate battles, and any news
    between the others of a battle", and "3 v 1 and 2 v 2 and 1 v 1 v 1 v 1
    are al lvery common".

    The stand-in's frames carry no wars between four, so the frames here are
    made by hand, each one turn on from the last, and read as the page reads
    a frame.
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=fronts"})
    bar.until(f"{ready} && location.search === '?mode=fronts' && state === null", "the page, asked for as CIVVIS: Three Fronts")
    assert bar.ev("[FRONTS, MONEYBALL, TOMORROW, document.documentElement.classList.contains('fronts'),"
                  " !!document.getElementById('fronts')]") == [True, False, False, True, True]
    bar.ev("render(engineState()), true")
    # The shape of the fighting, from who is at war with whom.
    shape = """((pairs, allied = []) => {
      const war = (a, b) => pairs.some(([x, y]) => (x === a && y === b) || (x === b && y === a));
      const ally = (a, b) => allied.some(([x, y]) => (x === a && y === b) || (x === b && y === a));
      const made = frontsShape([0, 1, 2, 3], war, ally);
      return [made.label, made.idle, frontsShapeWords(made, 0)];
    })"""
    assert bar.ev(f"{shape}([])") == ["No wars", [0, 1, 2, 3], "Every civilization is at peace, for now."]
    assert bar.ev(f"{shape}([[1, 0], [2, 0], [3, 0]])")[:2] == ["3 v 1", []]
    assert bar.ev(f"{shape}([[0, 2], [0, 3], [1, 2], [1, 3]])")[:2] == ["2 v 2", []]
    assert bar.ev(f"{shape}([[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]])")[0] == "1 v 1 v 1 v 1"
    assert bar.ev(f"{shape}([[1, 2]])")[:2] == ["1 v 1", [0, 3]]
    # Two at war across, each pair allied: 2 v 2 with the allies together.
    assert bar.ev(f"{shape}([[0, 2], [1, 3]], [[0, 1], [2, 3]])")[0] == "2 v 2"
    # A world of four played turn by turn: Rome watched, Greece declares,
    # Egypt and China join in against Rome, Antium falls, Egypt and China
    # fall out, and Greece makes peace.
    frames = """(() => {
      const players = [["Rome", 300], ["Greece", 320], ["Egypt", 280], ["China", 260]].map(([civ, military], id) =>
        ({id, civ, alive: true, met: true, military}));
      const row = () => ({units_lost: 0, cities_lost: 0, unit_kinds: {}, city_losses: []});
      const front = (aggressor, defender, started, ended, lost = {}) => ({aggressor, defender, started, ended,
        losses: [aggressor, defender].map(player => ({player, ...row(), ...(lost[player] || {})})), last_action: null, last_action_at: null});
      const war = (conflict, front) => ({conflict, aggressor: front.aggressor, defender: front.defender, started: front.started,
        ended: front.ended, casus_belli: conflict === 1 ? "formal_war" : null, parties: [], fronts: [front]});
      const politics = wars => ({bonds: wars.length ? [] : [{first: 0, second: 1, kind: "friendship"}],
        wars: wars.filter(w => w.ended === null).map(w => ({first: Math.min(w.aggressor, w.defender), second: Math.max(w.aggressor, w.defender)})),
        attitudes: {civs: [0, 1, 2, 3], rows: ["-NNN", "N-NN", "NN-N", "NNN-"]}});
      const frame = (turn, wars) => ({...state, seed: "fronts-test", turn, view_player: 0, players, wars, world_politics: politics(wars)});
      const greece = front(1, 0, 11, null), lostAntium = {0: {units_lost: 2, unit_kinds: {archer: 2}, city_losses: [{name: "Antium", turn: 12, pop: 5, capital: false}]},
        1: {units_lost: 1, unit_kinds: {warrior: 1}}};
      return [
        frame(10, []),
        frame(11, [war(1, greece)]),
        frame(12, [war(1, front(1, 0, 11, null, lostAntium)), war(2, front(2, 0, 12, null)), war(3, front(3, 0, 12, null))]),
        frame(13, [war(1, front(1, 0, 11, null, lostAntium)), war(2, front(2, 0, 12, null)), war(3, front(3, 0, 12, null)), war(4, front(3, 2, 13, null))]),
        frame(14, [war(1, front(1, 0, 11, 14, lostAntium)), war(2, front(2, 0, 12, null)), war(3, front(3, 0, 12, null)), war(4, front(3, 2, 13, null))]),
      ];
    })()"""
    read = """(frame => { state = frame; frontsRead(); frontsDraw();
      return {shape: fronts.shape.label, words: fronts.shape.words, lines: fronts.lines.map(line => [line.turn, line.kind, line.text]),
        cards: [...document.querySelectorAll('#fronts .fr-card')].map(card => [card.querySelector('b').textContent,
          card.classList.contains('is-war'), card.querySelector('.fr-state').textContent,
          [...card.querySelectorAll('.fr-lines li')].map(li => li.children[1].textContent)]),
        wire: [...document.querySelectorAll('#fronts .fr-wire .fr-lines li')].map(li => li.children[1].textContent)}; })"""
    bar.ev(f"window.__frontsFrames = {frames}, true")
    seen = [bar.ev(f"{read}(window.__frontsFrames[{at}])") for at in range(5)]
    # The first frame is the world as found: nothing in it is news.
    assert seen[0]["lines"] == [] and seen[0]["shape"] == "No wars", seen[0]
    assert [card[0] for card in seen[0]["cards"]] == ["Greece", "Egypt", "China"], seen[0]["cards"]
    # Greece declares: a 1 v 1, told on Greece's card.
    assert seen[1]["shape"] == "1 v 1", seen[1]
    assert seen[1]["cards"][0][:2] == ["Greece", True], seen[1]["cards"]
    # (The stand-in's titleCase leaves an id's underscore where the viewer's
    # makes it a space.)
    assert any(line.startswith("War! Greece declares war on Rome (Formal") for line in seen[1]["cards"][0][3]), seen[1]["cards"]
    # Egypt and China join in: 3 v 1, Rome alone against the three. Antium
    # falls, and the battle is told with what each side lost.
    assert seen[2]["shape"] == "3 v 1", seen[2]
    assert seen[2]["words"] == "Rome stands alone against Greece, Egypt and China.", seen[2]["words"]
    greece = seen[2]["cards"][0][3]
    assert any("Antium" in line and "Greece" in line and "population 5" in line for line in greece), greece
    assert any("Greece loses a Warrior" in line and "Rome loses 2 Archers" in line for line in greece), greece
    assert all(card[1] for card in seen[2]["cards"]), seen[2]["cards"]
    assert any(line.startswith("War! Egypt declares war on Rome") or line.startswith("Egypt declares war on Rome")
               for line in seen[2]["cards"][1][3]), seen[2]["cards"]
    # Egypt and China fall out: that war is the wire's, not a card's.
    assert seen[3]["shape"] == "2 v 1 v 1", seen[3]
    assert any("China declares war on Egypt" in line for line in seen[3]["wire"]), seen[3]["wire"]
    assert not any("China declares war on Egypt" in line for card in seen[3]["cards"] for line in card[3]), seen[3]["cards"]
    # Peace with Greece, with the tally.
    assert seen[4]["cards"][0][1] is False, seen[4]["cards"]
    assert "Peace between Greece and Rome after 3 turns. Greece lost 1 unit, Rome lost 2 units and 1 city." in seen[4]["cards"][0][3], seen[4]["cards"]
    # Rome and Greece then sign an alliance, and the line reads as one says it.
    allied = bar.ev(f"""{read}((last => ({{...last, turn: 15, world_politics: {{...last.world_politics,
      bonds: [{{first: 0, second: 1, kind: "alliance", alliance: "economic"}}]}}}}))(window.__frontsFrames[4]))""")
    assert "Rome and Greece sign an economic alliance." in allied["cards"][0][3], allied["cards"]
    # Egypt takes Rome's last city. Its seat is still told it is at war, and
    # China once was with it: the board says who is out, and shows no war of
    # Rome's under a shape that counts the two left fighting.
    fallen = bar.ev(f"""{read}((last => ({{...last, turn: 16,
      players: last.players.map(player => ({{...player, alive: player.id !== 0, at_war_with_me: player.id > 1}})),
      wars: last.wars.map(war => war.defender === 0 ? {{...war, ended: 15, fronts: war.fronts.map(front => ({{...front, ended: 15}}))}} : war)
    }}))(window.__frontsFrames[4]))""")
    assert fallen["shape"] == "1 v 1", fallen
    assert [card[:3] for card in fallen["cards"]] == [[civ, False, "Rome is out"] for civ in ("Greece", "Egypt", "China")], fallen["cards"]
    # Every line is told once.
    told = [tuple(line) for line in seen[4]["lines"]]
    assert len(told) == len(set(told)), told
    bar.ev("delete window.__frontsFrames, true")


def check_at_worlds_end(bar: Bar, address: str) -> None:
    """CIVVIS: At World's End: a game of four on the Möbius Strip, with a log
    of who has been seen going round to its other side.

    Operator, 2026-12-03: "add a minigame - CIVVIS: At World's End that plays
    a 4P game on a Mobius strip. small continents / islands type map where
    players sail around".

    The stand-in has no strip, so the frames here are made by hand on a strip
    of 90 columns and 25 rows, 45 columns to a side (operator, 2026-12-23:
    "should be 2 sided"), each one turn on from the last, and read as the page
    reads a frame.
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=worldsend"})
    bar.until(f"{ready} && location.search === '?mode=worldsend' && state === null", "the page, asked for as CIVVIS: At World's End")
    assert bar.ev("[WORLDSEND, FRONTS, MONEYBALL, TOMORROW, document.documentElement.classList.contains('worldsend'),"
                  " !!document.getElementById('worldsend')]") == [True, False, False, False, True, True]
    # A world that is not a strip has no other side.
    bar.ev("render(engineState()), true")
    assert bar.ev("document.getElementById('worldsend').hidden") is True
    # Which way a move went: a side ends in the middle of the sheet and at its ends.
    assert bar.ev("[[[88, 0], [1, 0]], [[1, 0], [88, 0]], [[43, 0], [46, 0]], [[46, 0], [43, 0]], [[1, 0], [4, 0]], [[40, 0], [53, 0]],"
                  " [[89, 0], [0, 0]], [[44, 2], [41, 10]], [[43, 2], [41, 10]]].map(([from, to]) => worldsendCrossing(from, to, 90))"
                  ) == [1, -1, 1, -1, 0, 0, 1, 0, 1]
    frames = """(() => {
      const players = [0, 1, 2, 3].map(id => ({id, civ: ["Rome", "Greece", "Egypt", "China"][id], alive: true}));
      const frame = (turn, units, view = 0) => ({...state, seed: "worldsend-test", turn, view_player: view, players,
        units: units.map(([id, owner, kind, pos]) => ({id, owner, kind, pos}))});
      // Axial positions: column less half the row.
      return [
        frame(20, [[1, 0, "galley", [87, 3]], [2, 1, "scout", [-4, 10]], [3, 2, "caravel", [22, 17]]]),
        // Rome's galley east round the end of the sheet; Greece's scout walks on, on its side.
        frame(21, [[1, 0, "galley", [0, 3]], [2, 1, "scout", [-5, 10]], [3, 2, "caravel", [25, 17]]]),
        // Greece's scout goes west round it; a unit seen for the first time has not crossed.
        frame(22, [[1, 0, "galley", [1, 3]], [2, 1, "scout", [84, 10]], [3, 2, "caravel", [28, 17]], [4, 3, "settler", [70, 20]]]),
        // Read through other eyes: nothing in it is news.
        frame(23, [[1, 0, "galley", [40, 3]], [2, 1, "scout", [83, 10]]], 1),
        // Rome's galley was at the middle by turn 23, which nobody saw through Rome's eyes; east over the middle.
        frame(24, [[1, 0, "galley", [42, 3]], [2, 1, "scout", [82, 10]]], 0),
        frame(25, [[1, 0, "galley", [45, 3]], [2, 1, "scout", [81, 10]]], 0),
      ];
    })()"""
    read = """(frame => { MOBIUS_H = 25; MOBIUS_W = 90; state = frame; worldsendRead(); worldsendDraw();
      const panel = document.getElementById('worldsend');
      return {hidden: panel.hidden, turn: panel.querySelector('.we-turn').textContent,
        tally: [...panel.querySelectorAll('.we-civ')].map(chip => chip.textContent),
        lines: [...panel.querySelectorAll('.we-lines li')].map(li => [li.children[0].textContent, li.children[1].textContent, li.children[2].dataset.weAt]),
        none: !!panel.querySelector('.we-none'), round: panel.querySelector('.we-round').hidden ? null : panel.querySelector('.we-round').textContent}; })"""
    bar.ev(f"window.__worldsendFrames = {frames}, true")
    seen = [bar.ev(f"{read}(window.__worldsendFrames[{at}])") for at in range(6)]
    # The world as the page finds it is not news.
    assert seen[0]["hidden"] is False and seen[0]["none"] is True and seen[0]["turn"] == "Turn 20", seen[0]
    assert seen[0]["tally"] == ["Rome0", "Greece0", "Egypt0", "China0"], seen[0]
    galley = "Rome's Galley went east round the strip and is on its other side."
    scout = "Greece's Scout went west round the strip and is on its other side."
    assert seen[1]["lines"] == [["T21", galley, "0,3"]], seen[1]
    assert seen[1]["tally"] == ["Rome1", "Greece0", "Egypt0", "China0"] and seen[1]["round"] is None, seen[1]
    # The newest first; China's settler, first seen on the other side, is not counted.
    assert seen[2]["lines"] == [["T22", scout, "84,10"], ["T21", galley, "0,3"]], seen[2]
    assert seen[2]["tally"] == ["Rome1", "Greece1", "Egypt0", "China0"], seen[2]
    # Through other eyes, and back: neither frame tells anything.
    assert seen[3]["lines"] == seen[2]["lines"] and seen[4]["lines"] == seen[2]["lines"], (seen[3], seen[4])
    # Twice the same way is all the way round, and said once.
    assert seen[5]["lines"][0] == ["T25", galley, "45,3"] and seen[5]["tally"][0] == "Rome2", seen[5]
    assert seen[5]["round"] == ("Turn 25: Rome's Galley was the first seen all the way round: "
                                "over both sides of the strip, and home."), seen[5]
    # A line's mark shows its place, the 3D strip button swaps the maps, and the panel folds.
    assert bar.ev("""(() => { const panel = document.getElementById('worldsend'); centred.length = 0;
      panel.querySelector('.we-at').click();
      const strip = panel.querySelector('.we-strip'), before = strip.textContent; strip.click();
      const swapped = [MOBIUS_MAIN_STRIP, strip.textContent]; strip.click();
      panel.querySelector('.we-fold').click(); const folded = panel.classList.contains('is-folded'); panel.querySelector('.we-fold').click();
      return [centred, before, swapped, folded, panel.classList.contains('is-folded')]; })()""") == [
          [[45, 3]], "3D strip", [True, "Flat map"], True, False]
    # It stands under the standings and the Victory Tracker under them, not on
    # them; a tracker dragged down the map is not in its way, and on a short
    # window its head stays in view. It ends above a minimap in its column.
    stands = bar.ev("""(() => { const panel = document.getElementById('worldsend'), area = document.getElementById('maparea').getBoundingClientRect();
      // The stand-in page has not both cards: one it lacks is put up for this.
      const lent = [], cards = ['playerhud', 'victoryhud'].map(id => document.getElementById(id) || (() => {
        const card = document.createElement('div'); card.id = id; document.body.appendChild(card); lent.push(card); return card; })());
      const were = cards.map(card => card.style.cssText);
      const stand = (card, top, height) => { card.style.cssText = `display: block !important; position: fixed !important; box-sizing: border-box; margin: 0; ` +
        `left: ${area.left}px !important; top: ${top}px !important; width: 400px !important; height: ${height}px !important; min-height: 0; max-height: none; transform: none;`; };
      const place = (tracker, tall = 60) => { stand(cards[0], area.top, tall); stand(cards[1], tracker, 60); worldsendDraw();
        return Math.round(panel.getBoundingClientRect().top - area.top); };
      const room = top => { const chart = document.createElement('div'); chart.className = 'minimap-frame';
        document.querySelectorAll('.minimap-frame').forEach(old => { old.style.display = 'none'; });
        chart.style.cssText = `display: block !important; position: fixed !important; left: ${area.left}px !important; top: ${top}px !important; bottom: auto; width: 150px; height: 60px; margin: 0;`;
        document.getElementById('maparea').prepend(chart); worldsendDraw(); const got = panel.style.getPropertyValue('--we-room');
        chart.remove(); document.querySelectorAll('.minimap-frame').forEach(old => { old.style.display = ''; }); return got; };
      const out = [place(area.top + 66), room(area.top + 300), room(area.top + 150), place(area.top + 300), innerHeight - area.top - place(innerHeight - 20, innerHeight - area.top - 20)];
      cards.forEach((card, i) => { card.style.cssText = were[i]; }); lent.forEach(card => card.remove()); worldsendDraw(); return out; })()""")
    assert stands == [136, "154px", "90px", 70, 80], stands
    # A new world starts the log again.
    assert bar.ev(f"{read}({{...window.__worldsendFrames[0], seed: 'another', turn: 1}})")["none"] is True
    bar.ev("delete window.__worldsendFrames, MOBIUS_H = 0, MOBIUS_W = 0, true")


def check_moneyball(bar: Bar, address: str) -> None:
    """CIVVIS: Moneyball: the seat played by the strategy picked off a board
    of its futures, by their numbers alone.

    Operator, 2026-11-27: "add CIVVIS: Moneyball. This is a minigame where a
    user only looks at the stats and tries to play the best game. ... User
    essentially has N columns, each with a different player strategy
    simulated out N turns. rows are different stats. ... User selects how
    many turns out they want to skip at a time (default can be 10). We can
    also estimate how long the game will go ... How many guesses we expect a
    person to make. ... we can highlight top in each row. player strategy
    should be the top strategies but randomized on screen. user can chose a
    row to sort by though if they want."

    Operator, 2026-11-28: "civvis moneyball we can merge identical states."
    The stand-in plays every strategy but ByTheBook to the same world, so
    five of the six columns are one.
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    # Six rated strategies on offer: the stand-in's two and four more.
    bar.ev("localStorage.setItem('civvis-toy-strategies', JSON.stringify([['holy', 1150], ['moonshot', 1100], ['siege', 990], ['tourist', 980]])),"
           " localStorage.removeItem('civvis-moneyball-v1'), true")
    bar.dev.call("Page.navigate", {"url": f"{address}?mode=moneyball"})
    bar.until(f"{ready} && location.search === '?mode=moneyball' && state === null", "the page, asked for as CIVVIS: Moneyball")
    assert bar.ev("[MONEYBALL, TOMORROW, STRANGE, document.documentElement.classList.contains('moneyball'), window.civvisSeatHandsOff,"
                  " window.civvisSeatLookOnly]") == [True, False, False, True, True, False]
    # A game of sixty turns.
    bar.ev("engine.limit = 60, render(engineState()), true")
    board = """(() => {
      const table = document.getElementById('mb-table'), dealt = moneyball.dealt;
      const heads = [...table.querySelectorAll('thead th')].map(th => th.firstChild ? th.firstChild.textContent : '');
      const rows = [...table.querySelectorAll('tbody tr[data-row]')].map(tr => [tr.dataset.row,
        [...tr.querySelectorAll('td')].map(td => [td.firstChild ? td.firstChild.textContent : '', td.classList.contains('is-top')])]);
      const ends = [...table.querySelectorAll('tbody tr.mb-ends td')].map(td => td.textContent);
      const picks = [...table.querySelectorAll('thead th .mb-pick')].map(button => [button.dataset.mbPick, button.disabled]);
      // Where the Pick buttons stand: how many the table holds outside its
      // head, and whether each is above the first row of figures.
      const first = table.querySelector('tbody tr'), top = first ? first.getBoundingClientRect().top : null;
      const below = table.querySelectorAll('.mb-pick').length - picks.length;
      const above = [...table.querySelectorAll('thead th .mb-pick')].map(button => top !== null && button.getBoundingClientRect().bottom <= top);
      return {shown: !document.getElementById('moneyball').hidden, turn: state.turn, dealt: dealt && dealt.turn, turns: dealt && dealt.turns,
        names: dealt ? dealt.columns.map(column => [column.letter, column.name]) : [], heads, rows, ends, picks, below, above,
        estimate: document.getElementById('mb-estimate').textContent, how: document.getElementById('mb-how').textContent, said: document.getElementById('mb-said').textContent,
        history: [...document.querySelectorAll('#mb-picks li')].map(li => li.textContent),
        debug: getComputedStyle(document.getElementById('debugbar') || document.body).display};
    })()"""
    played_out = "moneyball.dealt && moneyball.dealt.columns.every(column => column.seat && column.end && column.end.done)"
    bar.until(played_out, "every column played its turns and on to the end of the game")
    seen = bar.ev(board)
    assert seen["shown"] and seen["debug"] == "none", seen
    # A column for each of the top six, each named by a letter only, in an
    # order drawn afresh, and the seat now on the left.
    assert [letter for letter, _ in seen["names"]] == list("ABCDEF"), seen
    assert sorted(name for _, name in seen["names"]) == sorted(["jack", "stock", "holy", "moonshot", "siege", "tourist"]), seen
    # Columns that played to the same world are one, named by all their
    # letters in the place of the first: ByTheBook's alone, and the other
    # five's together.
    letters = dict((name, letter) for letter, name in seen["names"])
    same = "=".join(letter for letter, name in seen["names"] if name != "stock")
    assert seen["heads"] == ["Stat", "Now"] + sorted([letters["stock"], same]), seen
    assert "are the same world on turn" in bar.ev("document.querySelector('#mb-table thead th.mb-same').title")
    assert len(seen["picks"]) == 2 and len(seen["ends"]) == 3, seen
    # Each column's Pick stands at its head, above the figures, and nowhere
    # else (operator, 2026-12-10: "in civ moneyball move the buttons to
    # select to the top").
    assert [letter for letter, _ in seen["picks"]] == [head[0] for head in seen["heads"][2:]], seen
    assert seen["below"] == 0 and seen["above"] == [True, True], seen
    assert bar.ev("document.querySelector('#mb-table tfoot') === null")
    assert (seen["dealt"], seen["turns"]) == (seen["turn"], 10), seen
    # The rows shown at first, in their order.
    assert [row for row, _ in seen["rows"]] == ["score", "cities", "population", "military", "food", "amenities", "housing",
                                                "production", "science", "culture", "gold"], seen
    # ByTheBook makes two a turn where the rest make one: its column is the
    # best Score, and the only one lit in that row.
    score = dict(seen["rows"])["score"]
    lit = [seen["heads"][2 + at] for at, (_, top) in enumerate(score[1:]) if top]
    assert lit == [letters["stock"]], (lit, score)
    # Where each column's game ends: the game's last turn.
    assert all(end.startswith("Nobody wins, turn 60") for end in seen["ends"][1:]), seen["ends"]
    # How long the game will go, and how many picks that is.
    assert "around turn 60" in seen["estimate"] and "about 6 more picks from now" in seen["estimate"], seen
    # What to do, for whoever has not picked twice yet.
    assert seen["how"].startswith("Each column is an AI player strategy, its name hidden, and shows your empire after it has played your next 10 turns.") and seen["how"].endswith("Letters joined by = come out the same after those turns."), seen
    # A row sorts the columns by it, the most first; again, back.
    drawn = seen["heads"][2:]
    bar.ev("document.querySelector('#mb-table [data-mb-sort=\"score\"]').click(), true")
    sorted_heads = bar.ev(board)["heads"]
    assert sorted_heads[2] == letters["stock"], sorted_heads
    bar.ev("document.querySelector('#mb-table [data-mb-sort=\"score\"]').click(), true")
    assert bar.ev(board)["heads"][2:] == drawn
    # Names says which strategy each column is.
    bar.ev("document.getElementById('mb-names').click(), true")
    assert bar.ev("[...document.querySelectorAll('#mb-table thead th small')].slice(1).map(small => small.textContent)") == \
        bar.ev("moneyballGroups(moneyball.dealt.columns).map(group => group.columns.map(column => debugSearchAgent(column.name)).join(' / '))")
    bar.ev("document.getElementById('mb-names').click(), true")
    # Picking a column plays its strategy ten turns on the world itself, and
    # the board is dealt again from there.
    turn = seen["turn"]
    bar.ev(f"document.querySelector('#mb-table [data-mb-pick=\"{letters['stock']}\"]').click(), true")
    bar.until(f"state.turn === {turn + 10} && moneyball.dealt && moneyball.dealt.turn === {turn + 10} && {played_out}",
              "the pick played ten turns and the board was dealt again")
    after = bar.ev(board)
    assert bar.ev("document.getElementById('autoplaystrategy').value") == "stock"
    stock = bar.ev("debugSearchAgent('stock')")
    assert after["history"] == [f"Turns {turn}–{turn + 9}: {letters['stock']}, played by {stock}"], after
    # The seat is played by the picks alone: the left panel's Auto-play is put away.
    assert bar.ev("getComputedStyle(document.getElementById('humanfooter') || document.body).display") == "none"
    assert "about 5 more picks from now" in after["estimate"] and after["how"], after
    # A merged column picked plays the first of its strategies, and the pick
    # is named by all its letters.
    first = next(name for _, name in after["names"] if name != "stock")
    same = "=".join(letter for letter, name in after["names"] if name != "stock")
    bar.ev(f"document.querySelector('#mb-table [data-mb-pick=\"{same[0]}\"]').click(), true")
    bar.until(f"state.turn === {turn + 20} && moneyball.dealt && moneyball.dealt.turn === {turn + 20} && {played_out}",
              "the merged column played ten turns and the board was dealt again")
    assert bar.ev(board)["history"][1] == f"Turns {turn + 10}–{turn + 19}: {same}, played by {bar.ev(f'debugSearchAgent({first!r})')}"
    assert bar.ev("document.getElementById('autoplaystrategy').value") == first
    # Turns a pick, and the stats shown, are the person's to choose.
    bar.ev("(() => { const turns = document.getElementById('mb-turns'); turns.value = '20'; turns.dispatchEvent(new Event('change')); return true; })()")
    bar.until(f"moneyball.dealt && moneyball.dealt.turns === 20 && {played_out}", "the board dealt again at twenty turns a pick")
    bar.ev("(() => { const box = document.querySelector('#mb-row-list input[value=\"score\"]'); box.checked = false; box.dispatchEvent(new Event('change')); return true; })()")
    assert "score" not in [row for row, _ in bar.ev(board)["rows"]]
    assert bar.ev("JSON.parse(localStorage.getItem('civvis-moneyball-v1')).turns") == 20
    # A game that is over says how it went and how many picks it took.
    bar.ev("engine.over = {turn: state.turn, winner: 0}, engine.limit = state.turn, render(engineState()), true")
    bar.until("!!document.querySelector('#mb-over .mb-over')", "the game's end on the board")
    over = bar.ev("document.querySelector('#mb-over .mb-over').textContent")
    assert "won on turn" in over and "Science victory" in over and "2 picks," in over and "Play again" in over, over
    # And nothing is left to pick.
    assert all(off for _, off in bar.ev(board)["picks"]), bar.ev(board)["picks"]
    bar.ev("localStorage.removeItem('civvis-toy-strategies'), localStorage.removeItem('civvis-moneyball-v1'), true")


def check_thought_exercises_tracking(bar: Bar, address: str) -> None:
    """Browser-local play tracking for Thought exercises / Minigames shown on Home.

    Verifies `civvis-thought-exercises-v1` across Edge of Tomorrow (one count
    per game across time loops, incremented on a new game), Doctor Strange
    (sets of simulations and total subsimulations across opening worlds,
    branches, Autosearch futures, and ignoring prewarmed spare frames), and
    Moneyball (one count per game across multiple picks).
    """
    ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
    read_rec = "JSON.parse(localStorage.getItem('civvis-thought-exercises-v1') || 'null')"
    bar.ev("localStorage.removeItem('civvis-thought-exercises-v1'), localStorage.removeItem('civvis-moneyball-v1'), true")
    try:
        # 1. Edge of Tomorrow: opening on turn 1 does not count; advancing
        # counts once even across a jump-back loop; a new seed counts again.
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=tomorrow"})
        bar.until(f"{ready} && location.search === '?mode=tomorrow' && state === null", "Edge of Tomorrow for tracking check")
        bar.ev("engine.limit = 40, render(engineState()), true")
        bar.until("document.getElementById('tomorrowbar') && !document.getElementById('tomorrowbar').hidden", "tomorrow bar shown")
        assert bar.ev(read_rec) is None, bar.ev(read_rec)
        bar.ev("(async () => { for (let n = 0; n < 3; n++) render(await fetchJSON('/debug', {method: 'POST', body: JSON.stringify({op: 'step', strategy: 'jack'})})); return state.turn; })()")
        assert bar.ev(f"{read_rec}.tomorrow.games") == 1, bar.ev(read_rec)
        # Jumping back starts loop 2 of the same game: still 1 game.
        bar.ev("(async () => { await tomorrowJump(); return tomorrow.loop; })()")
        assert bar.ev("tomorrow.loop") == 2
        bar.ev("(async () => { render(await fetchJSON('/debug', {method: 'POST', body: JSON.stringify({op: 'step', strategy: 'jack'})})); return state.turn; })()")
        assert bar.ev(f"{read_rec}.tomorrow.games") == 1, bar.ev(read_rec)
        # A brand-new game (new seed at turn 1) stays at 1 until played, then 2.
        bar.ev("engine.seed = 9001, engine.turn = 1, engine.first = 1, engine.last = 1, engine.acted = 0, render(engineState()), true")
        assert bar.ev(f"{read_rec}.tomorrow.games") == 1, bar.ev(read_rec)
        bar.ev("(async () => { render(await fetchJSON('/debug', {method: 'POST', body: JSON.stringify({op: 'step', strategy: 'jack'})})); return state.turn; })()")
        assert bar.ev(f"{read_rec}.tomorrow.games") == 2, bar.ev(read_rec)

        # 2. Doctor Strange's CIVVIS: opening 2 worlds idle does not count
        # (even if a spare hidden frame is prewarmed); branching records 1 set
        # plus opening worlds + each branch + Autosearch candidate futures;
        # a new session increments sets and adds its worlds to subsims.
        more = [[f"s{rank}", 1000 - 10 * (rank - 2)] for rank in range(3, 8)]
        bar.ev(f"localStorage.setItem('civvis-toy-strategies', {json.dumps(json.dumps(more))}), true")
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
        bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "Doctor Strange for tracking check")
        bar.ev("engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
        bar.settled()
        bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
                  "Doctor Strange opening pair ready")
        # Force a spare hidden frame to verify prewarmed frames are never counted.
        bar.ev("strange.stillSince = performance.now() - STRANGE_SPARE_STILL_MS - 100, strangeSpare(), true")
        rec = bar.ev(read_rec)
        assert (rec["strange"]["sets"], rec["strange"]["subsims"]) == (0, 0), rec
        # Branch Next Best creates world 3 (c): 1 set, 3 subsimulations (a, b, c).
        bar.ev("document.querySelector('#strange-hud [data-strange=\"next1\"]').click(), true")
        bar.until("strange.order.length === 3 && strangeIdle() && strange.order.every(l => debugSplit.panes[l].turn === 1)",
                  "third world branched", seconds=60)
        rec = bar.ev(read_rec)
        assert (rec["strange"]["sets"], rec["strange"]["subsims"]) == (1, 3), rec
        # Stepping +1 does not double-count the set or existing worlds.
        bar.ev("strangeGoTo(2), true")
        bar.until("strangeIdle() && strange.order.every(l => debugSplit.panes[l].turn === 2)", "stepped to turn 2", seconds=60)
        rec = bar.ev(read_rec)
        assert (rec["strange"]["sets"], rec["strange"]["subsims"]) == (1, 3), rec
        # Another branch adds +1 subsimulation without incrementing sets.
        bar.ev("document.querySelector('#strange-hud [data-strange=\"next1\"]').click(), true")
        bar.until("strange.order.length === 4 && strangeIdle() && strange.order.every(l => debugSplit.panes[l].turn === 2)",
                  "fourth world branched", seconds=60)
        rec = bar.ev(read_rec)
        assert (rec["strange"]["sets"], rec["strange"]["subsims"]) == (1, 4), rec
        # An Autosearch candidate future adds +1 subsimulation inside the same set.
        assert bar.ev("thoughtRecordStrangeSubsim()") is True
        rec = bar.ev(read_rec)
        assert (rec["strange"]["sets"], rec["strange"]["subsims"]) == (1, 5), rec
        # A second Doctor Strange session stepping forward records set #2 (+2 opening worlds = 7).
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=strange"})
        bar.until(f"{ready} && location.search === '?mode=strange' && state === null", "second Doctor Strange session")
        bar.ev("engine.seed = 4242, engine.scores = {1: 0}, strange.futures = false, render(engineState()), true")
        bar.settled()
        bar.until("debugSplit && debugSplit.shown && debugSplit.panes.a.turn === 1 && debugSplit.panes.b.turn === 1 && strangeIdle()",
                  "second Doctor Strange opening pair ready")
        bar.ev("strangeGoTo(2), true")
        bar.until("strangeIdle() && strange.order.every(l => debugSplit.panes[l].turn === 2)", "second session stepped", seconds=60)
        rec = bar.ev(read_rec)
        assert (rec["strange"]["sets"], rec["strange"]["subsims"]) == (2, 7), rec

        # 3. CIVVIS: Moneyball: dealing on turn 1 does not count; picking counts
        # once across multiple picks in the same game.
        bar.ev("localStorage.setItem('civvis-toy-strategies', JSON.stringify([['holy', 1150], ['moonshot', 1100], ['siege', 990], ['tourist', 980]])), true")
        bar.dev.call("Page.navigate", {"url": f"{address}?mode=moneyball"})
        bar.until(f"{ready} && location.search === '?mode=moneyball' && state === null", "Moneyball for tracking check")
        bar.ev("engine.limit = 60, render(engineState()), true")
        played_out = "moneyball.dealt && moneyball.dealt.columns.every(column => column.seat && column.end && column.end.done)"
        bar.until(played_out, "Moneyball first deal settled")
        assert bar.ev(f"{read_rec}.moneyball.games") == 0, bar.ev(read_rec)
        turn = bar.ev("state.turn")
        bar.ev("document.querySelector('#mb-table thead th .mb-pick').click(), true")
        bar.until(f"state.turn === {turn + 10} && moneyball.dealt && moneyball.dealt.turn === {turn + 10} && {played_out}",
                  "Moneyball first pick finished")
        assert bar.ev(f"{read_rec}.moneyball.games") == 1, bar.ev(read_rec)
        bar.ev("document.querySelector('#mb-table thead th .mb-pick').click(), true")
        bar.until(f"state.turn === {turn + 20} && moneyball.dealt && moneyball.dealt.turn === {turn + 20} && {played_out}",
                  "Moneyball second pick finished")
        rec = bar.ev(read_rec)
        assert (rec["tomorrow"]["games"], rec["strange"]["sets"], rec["strange"]["subsims"], rec["moneyball"]["games"]) == (2, 2, 7, 1), rec
    finally:
        bar.ev("localStorage.removeItem('civvis-thought-exercises-v1'), localStorage.removeItem('civvis-toy-strategies'), localStorage.removeItem('civvis-moneyball-v1'), true")


def main() -> int:
    if untouched(*INPUTS, on_a_push_too=True):
        print("not run: this change touches nothing the debugger test runs on "
              f"({', '.join(INPUTS)}). One push to main in sixteen runs it whatever it changes.")
        return 0
    stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-debugger-"))
    shutil.copy(shipped("web/assets/app_debugger.js"), stage / "app_debugger.js")
    (stage / "index.html").write_text(PAGE, encoding="utf-8")
    port = free_port()
    server = socketserver.TCPServer(("127.0.0.1", port), functools.partial(Quiet, directory=str(stage)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    chrome = Chrome("debugger", "--disable-gpu", "--window-size=1400,900",
                    url=f"http://127.0.0.1:{port}/{ONE_TIMELINE}")
    try:
        dev = chrome.dev
        dev.call("Runtime.enable")
        # A headless page is not focused, and then `focus()` fires no focus events.
        dev.call("Emulation.setFocusEmulationEnabled", {"enabled": True})
        bar = Bar(dev)
        # ⚠ The first run of this file on a CI runner failed right here:
        # after ten seconds neither script on the page was defined. The two
        # runs after it passed, and the one that was timed had the page ready
        # in 0.1s, so a slow start is not shown and the cause is not known.
        # So the page is opened
        # again when it has not arrived, and each time that happens the run
        # says what the page looked like, which is how the cause gets found.
        ready = "typeof drawDebugBar === 'function' && typeof engineState === 'function'"
        opened = time.time()
        for attempt in range(1, 5):
            try:
                bar.until(ready, "the bar's script loaded on the stand-in page", seconds=15)
                break
            except AssertionError as late:
                if attempt == 4:
                    raise
                print(f"attempt {attempt}: {late}; opening the page again.")
                dev.call("Page.navigate", {"url": f"http://127.0.0.1:{port}/{ONE_TIMELINE}"})
        print(f"the stand-in page was ready {time.time() - opened:.1f}s after Chrome answered.")
        check_the_bar(bar)
        print("the header box stands beside the left panel with the map area beneath it, the timeline "
              "on top and the open turn under its middle, and sends what each control is for: the "
              "turn box, the timeline back and ahead, the wheel, the turn buttons, the eras, Era Back, "
              "Era Next and Play to End, save points and their flags, a breakpoint picked from the "
              "timeline, and "
              "Auto-play with its count.")
        check_breakpoints_and_a_run(bar)
        check_breakpoint_lines(bar)
        check_layers_reveal_and_undo(bar)
        print("breakpoints are set from the form, auto-play stops on a turn, on a new era or by "
              "hand, layers, reveal and undo send what they are for, and the Single player switch "
              "changes the page's view and keeps the choice.")
        check_stepping_a_seat(bar)
        print("a round is stepped a civilization at a time, says who is next, and End Turn finishes it.")
        check_a_picked_civ_ai_plays_its_own_turns(bar)
        print("a Civ AI picked on an earlier turn is said to the engine at once, the turns another one "
              "played ahead are drawn apart and named, and the turn buttons, the turn box, the "
              "timeline and Auto-play all play from there with the Civ AI picked.")
        check_a_run_takes_the_turns_already_played(bar)
        print("a run takes the turns its Civ AI already played from where they are kept, stops on a "
              "breakpoint among them, and plays only the turns past the last of them.")
        check_the_split(bar)
        print("the split opens at once on one timeline, seats a Civ AI in each half, plays both to a "
              "turn locked and unlocked, branches the timeline on the last turn the two hold as one "
              "world, sets their numbers side by side, starts both again from the split, moves "
              "each half or both by its slider in the host's bar, copies, drops a branch by its name, and "
              "hears a half whose script came late.")
        check_the_lock(bar)
        print("the lock joins the two halves and closes only on one turn, the host's deck is the one "
              "panel of a locked split and each half's own comes back when it opens, two "
              "identical halves are played once and stay one timeline, a half that plays ahead "
              "alone has a branch of its own until the other plays the same turn, and the timeline shows each half's breakpoints and save "
              "points, once while they are locked, and goes to the one that is clicked.")
        check_a_branch_forks_the_timeline(bar)
        print("Branch under the marker forks the timeline on the turn it is pressed on, the branch "
              "holding nothing past it; the fork is drawn as a tree, the trunk in the middle and a branch "
              "up to A's row and down to B's, numbered once and each named on itself by its letter and its "
              "Civ AI; each branch has an ✕ after its right end, and closing the timeline as it was leaves the "
              "branch as the timeline, named by the Civ AI that played each stretch.")
        check_the_box_asks(bar)
        print("another Civ AI picked on the one timeline is asked about first, Switch seats it and Branch "
              "makes a branch for it; Branch asks which Civ AI plays the branch, under itself, before there is "
              "one, makes it when one is picked, and makes none when it is not.")
        check_a_gene_flipped_branch(bar)
        print("Branch offers the timeline's Civ AI with one gene flipped: its genes are listed on and off, the "
              "ranking's best first, found by a word and shown on or off; one picked makes the branch with that "
              "gene switched, both halves played on from the turn, and head to head says the turn it first "
              "changed a move and puts both halves there.")
        doc = " ".join(shipped("docs/SIM_DEBUGGER.md").read_text(encoding="utf-8").split())
        check_one_screen_and_two_change_places_in_one_move(bar, doc)
        print("Branch holds the window as it stands while the halves load unseen and shows the two screens once, "
              "with everything they are drawn from there and each looking where the one screen looked; closing a "
              "branch holds the two and greys nothing, and the one screen looks where the kept half did; a half "
              "that never arrives is not waited on for ever, a browser that never makes the move does not keep the "
              "change, and less motion asked for is no move at all.")
        check_windows_move_by_their_titles(bar)
        print("each panel of the box, and each thing the box asks, is moved by its title, stays where it was put, "
              "cannot leave the window, and goes back under its button on a double click.")
        check_the_timeline_says_click_to_travel(bar)
        print("the timeline says Click to travel, large and calling, in the open rail beside the marker, while a "
              "click would travel; a click on the timeline, or on a mark on it, makes it go for good.")
        check_the_game_opens_on_one_timeline(bar, f"http://127.0.0.1:{port}/")
        print("a game opens on its one timeline with the top-rated Civ AI in its seat, asks nothing and says Click "
              "to travel; the best is seated once a page, and not at all when nothing is rated; a page that asks "
              "for two tracks opens on them at once with head to head open, once a game, unless the window is "
              "narrow or the seat is played in the Single player view.")
        check_autosearch(bar, f"http://127.0.0.1:{port}/")
        print("Autosearch is a size larger than the tools beside it; its panel sets the four lists a line is "
              "judged by (Need, Must avoid, Want, Don't want), how far ahead and how many cores; the climb is the "
              "engine's, and a search plays on copies of the engine, leaves the "
              "page's game alone, finds the best line and lets its copies go; the line is played on the "
              "one timeline or in either half of a split, and says what it came to beside what was found.")
        check_doctor_strange(bar, f"http://127.0.0.1:{port}/")
        check_doctor_strange_memory(bar, f"http://127.0.0.1:{port}/")
        print("Doctor Strange's CIVVIS holds its worlds under the tab's memory ceiling: on an 8 GB laptop a tab is "
              "kept under 1.5 GB, where the page's two worlds may be open; a third is refused by Branch, Branch Next Best, Branch 5 Next "
              "Best with words that say why (Send it runs the two on), no page is made ahead for one, each world's engine is "
              "told its share of the ceiling, deleting a world makes room for one again, and a link that says the "
              "computer has 16 GB holds six.")
        print("Doctor Strange's CIVVIS is the split shown as worlds in boxes under the tree of their timelines: it "
              "opens on the top rated player strategy on the right and its challenger on the left; the open turn is "
              "the line across the window, which is the divide between the tree and the boxes and has the turn "
              "written on it; a branch is named by the player strategies that played it, its box is in its colour, "
              "and Create Branch is a picker that makes one in a step, a third world in a third box, from the timeline Following picks over it; "
              "Home and Other in blue and CIVVIS in gold stand over the title in a strip of their own, 2P Pangaea New Game and 6P Continents New Game under it; the worlds' table is a row a world (Elo, Player, Score and the yields), "
              "sorted by Score, the most first, a head sorting by its column, the first two bold and past the sixth faint, a world the same as one "
              "above it saying so; the climb under it is each world's line, turn by sorted column; Log scale beside its name puts the numbers up its side on a log scale, and pressed again on an even one; the boxes go by the table, 1 | 2 | 3 over 4, "
              "the first two with their standings and victory tracker, past four headless and counted at the foot of the right third, "
              "worlds named by number; each map is centred on its seat's ground and fits all of it; the pointer over a box "
              "picks out its line, the divide is dragged, and a box's exit deletes its branch, line and window; "
              "always locked, the worlds go through the turns together, never seen a turn apart, and Play Time and Pause "
              "Time start and stop them; what the page costs "
              "is read and shown; each world's future is played ahead of the open turn and kept, every world asked "
              "at once, what was seen coming is kept with it; past those turns each world's future is played to the "
              "end of its game on a copy, every world at once, on the world itself or on an engine of its own, "
              "and the sign over the far end of each branch says the nuclear war that is coming, in how many turns "
              "and in which era, or that there is none, to the end or as far as has been played, with the next war "
              "under it, and is played out again for a world given another player strategy; "
              "time running on is shown the turns held and plays "
              "none again, each world asked for one turn more for each turn it is shown and time never held for "
              "four, with nothing measured that is out of sight; "
              "Generate Black Swan, at the top of the sky, strikes the same event nothing saw coming on every "
              "world, any drawn by a seed or the one picked, says what struck, "
              "marks it in the line's name and has each struck world's future played again; a narrow "
              "window has the one timeline and says why.")
        check_doctor_strange_autosearch(bar, f"http://127.0.0.1:{port}/")
        print("Doctor Strange's CIVVIS has Autosearch on its deck under Branch, a size larger than the deck's other "
              "buttons; it opens the AI Debugger's panel over the tree and searches from the base timeline on copies "
              "of that world's own engine, asking no world anything; the path found is made a branch, a copy of "
              "the base that plays it to what the search read, the other worlds locked to it play on to the same "
              "turn, and no world's future is begun while a search runs.")
        check_doctor_strange_send_it(bar, f"http://127.0.0.1:{port}/")
        print("Doctor Strange's CIVVIS at its own address sends it by itself, up to twelve worlds run to the end, and where Send it "
              "stood is a link to Doctor Strange's Debugger, the two worlds played by hand with Send it, as the page was.")
        check_doctor_strange_sends_by_default(bar, f"http://127.0.0.1:{port}/")
        check_doctor_strange_headless_skips(bar, f"http://127.0.0.1:{port}/")
        print("Doctor Strange's CIVVIS, while time runs, moves each world with no box on to the turn shown with the "
              "numbers its engine read of that turn as it played it, walks it there itself every fifth turn, and walks "
              "it to the turn the worlds stand on when time stops.")
        check_doctor_strange_eras(bar, f"http://127.0.0.1:{port}/")
        check_doctor_strange_world_ends(bar, f"http://127.0.0.1:{port}/")
        check_doctor_strange_time_runs_on(bar, f"http://127.0.0.1:{port}/")
        print("Doctor Strange's CIVVIS runs time on past a world that cannot play a turn: that world stands where "
              "it stopped, the deck says so, the rest play on, Play asks it again, and time stops by itself only "
              "when no world can play on.")
        check_doctor_strange_leaders_and_closing(bar, f"http://127.0.0.1:{port}/")
        check_doctor_strange_turn_box_and_games_over(bar, f"http://127.0.0.1:{port}/")
        print("Doctor Strange's CIVVIS writes the turn in a box that stands still and is one width, with the games "
              "still being played before it and the era after; lists the games that are over beside it in the order "
              "they ended, W, L or D and the turn, and puts one that is pressed in the leftmost box; and sets up to "
              "four games won at the head of the worlds' table and up to four lost at its foot, each grey, with its "
              "numbers as it ended and how it ended after its name.")
        print("Doctor Strange's CIVVIS lights the most of each of the worlds' numbers in gold on a wash of gold, "
              "every world that has it unless they all do, and each row of the numbers begins with an ✕ that "
              "deletes its world, while time runs as well; the last world stays.")
        print("Doctor Strange's CIVVIS goes on when one world's game is over: that world stays on the turn it "
              "ended on with a card in its box (who won, how, the turn, the score), View map puts the card away "
              "behind a chip that brings it back, Close deletes the world while time runs on for the rest, and "
              "time stops only when the last world's game is over.")
        print("Doctor Strange's CIVVIS has Send it at the foot of the tree on the left: it branches the base "
              "timeline for the best player strategies without a world of their own there, up to twelve worlds, "
              "the first four in boxes by the table's order and the rest headless, best first, and runs time on for every world together to the end, showing "
              "every turn on the way, the count with it, while each world's future is played ahead; with nothing left to "
              "branch it runs the worlds on. Its steps read Turn 1, Era back, -10, -1, +1, +10, Era forward: Era "
              "back goes to the start of the followed world's era, then of the era before, and Era forward to the "
              "next era's first turn, playing on to it when it has not been played.")
        check_doctor_strange_next_best(bar, f"http://127.0.0.1:{port}/")
        print("Doctor Strange's CIVVIS has Branch Next Best and Branch 5 Next Best side by side over Branch: each "
              "branches the base timeline on its open turn for the best player strategies without a world of their "
              "own there, one or five, best first, leaves time as it is, takes the next ones when pressed again, and "
              "makes as many as fit in the twelve.")
        check_edge_of_tomorrow(bar, f"http://127.0.0.1:{port}/")
        check_moneyball(bar, f"http://127.0.0.1:{port}/")
        check_thought_exercises_tracking(bar, f"http://127.0.0.1:{port}/")
        check_three_fronts(bar, f"http://127.0.0.1:{port}/")
        check_at_worlds_end(bar, f"http://127.0.0.1:{port}/")
        print("CIVVIS: At World's End logs who has been seen going round to the other side of a Möbius Strip world, "
              "east or west, a count for each civilization, the first unit seen all the way round, each line's place "
              "a click away, and a button that swaps the flat map for the 3D strip.")
        print("CIVVIS: Three Fronts watches one civilization of four: a card for each of its three rivals with the war, "
              "the losses on each side and the dispatches, the shape of the fighting (3 v 1, 2 v 2, 1 v 1 v 1 v 1) "
              "with the turn it took it, and the wire for every war the others fight among themselves.")
        print("CIVVIS: Moneyball is a board over the map: a column for each of the top six player strategies, named by "
              "a letter in an order drawn afresh with its Pick at its head, each played ten turns on a copy of the world and on to the end of the "
              "game, a row for each stat with the best lit, a row's name sorting the columns by it, where each game ends "
              "and how many picks that leaves; a pick plays its strategy on the world and the board is dealt again, and "
              "the turns a pick and the stats shown are the person's to choose.")
        print("Edge of Tomorrow is the played game on the Civilization VI screen with a bar of its own across the "
              "foot of the window, the map area ending above it, the left panel's Auto-play in it (Turns and CIVVIS AI, "
              "36px tall, over Jump back, Auto-play and Checkpoint here, in fixed columns that the words Auto-play "
              "takes as it plays do not move) and Start new game left in the left panel, no minimap or map "
              "controls, the standings (opened as tall as the turn count), the victory tracker with the hooks in a "
              "column beside it, and the research box asked for, and the seat's only decisions "
              "Auto-play's, nothing on the map picked out; Jump back asks the engine for the turn woken on "
              "and begins the next loop, with where each loop ended and what it saw done to the seat kept on the "
              "line; Checkpoint here keeps the open turn as the engine's save point and a jump goes there, and "
              "Clear checkpoint on it goes back to the first turn; a lost game, the seat fallen or somebody else the winner, "
              "has the loop's card in place of the offer of another game, counts down to the jump and jumps, or "
              "is looked around first; a won game keeps its own card and says which loop won it; another game "
              "is loop 1 again, and a narrow window has the line under the buttons.")
        return 0
    finally:
        chrome.close()
        server.shutdown()
        server.server_close()
        shutil.rmtree(stage, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
