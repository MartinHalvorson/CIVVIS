"use strict";
// The setup controller is deliberately a second classic script.  It is loaded
// after app.js so its first pass can resolve the renderer's shared helpers, but
// before any user event or /rules response can reach the controls. Keeping this
// boundary lets setup work land without reopening the 32k-line map renderer.
// Mode state, declared here rather than beside the functions that use it: the
// wiring immediately below calls syncSetupMode() during load, and a `let` read
// before its own statement has run is a ReferenceError rather than an
// undefined.
let civ6Status = null;
let civ6StatusTimer = null;
let civ6StatusInFlight = false;
let civvisMapOptions = null;
let civvisSizeOptions = null;
let civVictoryChoices = null;
let victoryRoster = "civvis";
// The Tactics size last chosen for each map, so moving between maps and back
// returns to the size that was picked rather than to the smallest.
const tacticsSizeChoices = {};
document.getElementById("humanplayers").addEventListener("change", syncSetupMode);
document.getElementById("humanplayers").addEventListener("change", () => refreshSaves());
document.getElementById("gamemode").addEventListener("change", syncSetupMode);
document.getElementById("leaderpool").addEventListener("change", syncLeaderPool);
document.getElementById("leaderselection").addEventListener("change", syncCustomLeaderSelection);
document.getElementById("teams").addEventListener("change", syncCustomLeaderSelection);
// Each Tactics world question re-fits the ones below it, on the select
// itself so the work is done before `#newgame-options`'s delegated listener
// stages what is now selected. The battle decides whether the world type and
// map are asked at all, and brings its own era and clock; the world type
// decides which maps are offered; the map decides which sizes are.
document.getElementById("maptype").addEventListener("change", () => {
  syncEarthShape();
  if (tacticsMode()) syncBattlefieldSizes(true);
});
document.getElementById("tacticsworldtype").addEventListener("change", () => {
  syncMapRoster(false, true);
  syncBattlefieldSizes(true);
});
document.getElementById("tactics-scenario").addEventListener("change", () => {
  const scenario = historicalScenario(tacticsScenarioId());
  syncBattlefieldSizes(true);
  if (scenario) scenarioTurnChoice(scenario.turns);
  syncScenarioChoice();
});
// Customize is the one era choice with configuration of its own, so choosing
// it is what unfolds the pool — on the select itself, ahead of the panel's
// delegated staging listener, like every other Tactics control that reshapes
// the form.
document.getElementById("tacticsera").addEventListener("change", () => {
  syncTacticsEraPool();
  const pool = document.getElementById("tactics-era-pool");
  if (pool && !pool.hidden) pool.scrollIntoView({block: "nearest"});
});
// Bound on the select itself, so it has re-fitted the splits to the new size
// before the panel's own delegated listener stages what is now selected.
document.getElementById("np").addEventListener("change", () => {
  // In Tactics the pick is remembered for the map it was made on, so moving
  // to another map and back returns to it.
  if (tacticsMode()) tacticsSizeChoices[tacticsMapScript()] = readSetting("np");
  syncTeams();
  syncCustomLeaderSelection();
});
document.getElementById("savebtn").onclick = () => writeSave();
syncSetupMode();
syncEarthShape();
document.getElementById("diplomacybtn").onclick = () => openDiplomacy();
document.getElementById("paneltoggle").onclick = () => togglePanel();
bindMapAreaEditor();
document.getElementById("collapsepause").onclick = toggleSpecPause;
document.getElementById("specpause").onclick = toggleSpecPause;
document.getElementById("livepause-button").onclick = toggleLivePause;
document.getElementById("livenewgame-button").onclick = pressLiveNewGame;
function chooseWatchPace(value) {
  const select = document.getElementById("specspeed");
  const ms = Number(value);
  if (!select || !Number.isFinite(ms) || !paceOffered(select, ms)) return;
  select.value = String(ms);
  rememberPace(ms); // the pick outranks any state already in flight
  setPace({ms: paceChoice});
}
// The arena's fog rule, flipped for the battle on screen. The lobby's own
// control follows the flip so a client-issued restart carries the rule the
// battle was just fought under; the server moves its own params in the same
// request, so its automatic successor carries it too.
function chooseTacticsFog(on) {
  const select = document.getElementById("tacticsfog");
  if (select) select.value = on ? "1" : "0";
  setPace({tactics_fog: on});
}
// The turn box has no Fog-honest AI row since 2026-11-26 (operator: "remove
// fog honest ai from turn box (this should alawys be true)"). Every world the
// engine deals opens with its Civ AIs planning on what their civilizations
// can see (operator 2026-11-23: "it should pretty much always be set to
// true"), and with no row to turn it off, every world on the site stays so.
// The engine keeps the setting (`/fog-honest`, `Session::set_fog_honest`) for
// the tools and tests that compare the two.
document.getElementById("specspeed").onchange = event => chooseWatchPace(event.currentTarget.value);
// ---- A shut section has no body until the page has opened
//
// The stylesheet leaves the bodies of the deck's shut sections out for as long
// as a section is not `findable`, so that what a browser asks of a page as it
// loads does not lay them out (docs/VIEWER_SMOOTHNESS.md, 2026-12-31). Then,
// or as soon as somebody goes looking for words, each is as it always was.
const SECTIONS_FINDABLE_AFTER_MS = 15000;
function makeSectionsFindable() {
  window.removeEventListener("keydown", findableOnSearch, true);
  for (const section of document.querySelectorAll(SIDEBAR_SECTIONS)) section.classList.add("findable");
}
function findableOnSearch(event) {
  if (event.key === "F3" || ((event.ctrlKey || event.metaKey) && /^[fg]$/i.test(event.key))) makeSectionsFindable();
}
addEventListener("keydown", findableOnSearch, true);
addEventListener("load", () => setTimeout(makeSectionsFindable, SECTIONS_FINDABLE_AFTER_MS), {once:true});

// ---- The turn buttons: Start, -era, -10, -1, +1, +10, +era
//
// Operator 2026-12-30: "buttons for moving forward and backward the
// simulation". The engine keeps a watched game as it stood on some of its
// turns, puts the nearest on the table and plays on from there, to the same
// turns as before (`POST /seek`, src/server/watched.rs). Ask for the adjacent
// turn even for a known era: the engine can otherwise take a saved turn and
// skip all the ones on the way there. Start alone goes straight to the first
// saved turn. The simulation keeps its pause setting.
const SEEK_INTERVAL_MS = 100;
const SEEK_HOLD_MS = 300;
const SEEK_REPLAY_LIMIT = 4; // the turns between nearby five-turn marks in watched.rs
for (const button of document.querySelectorAll("#seek-row button"))
  button.onclick = () => pressTurnSeek(button);
function pressTurnSeek(button, key) {
  if (!SPEC || !state?.trail || newSimulationBusy || worldTransitionPending()) return;
  if (key) TURN_SEEK.held = {key, button, after: performance.now() + SEEK_HOLD_MS};
  const {step, steps} = TURN_SEEK, last = steps.at(-1);
  const by = Number(button.dataset.seek) || 0, era = Number(button.dataset.seekEra) || 0;
  const start = button.dataset.seekStart !== undefined;
  TURN_SEEK.pressed = button;
  if (start) {
    // Finish any frame already requested, then go straight back even if
    // the viewer was on the way to another era.
    TURN_SEEK.held = null;
    steps.length = 0;
    steps.push({start});
    TURN_SEEK.wake?.();
  } else {
    const target = last || step;
    if (by && target?.by) {
      if (last) last.by += by;
      else aimTurnSeek(step, step.to + by);
      if (Math.abs(by) > 1) target.showPause = true;
    } else steps.push({by, era, showPause: !!era || Math.abs(by) > 1});
  }
  if (step) syncTurnSeek(state);
  else void runTurnSeek();
}
function aimTurnSeek(step, turn) {
  step.to = Math.max(state.trail.first, turn);
}
// The next press, with its goal named: a turn, or an era not yet begun. Goals
// are read off the turn on screen. The engine may already have played past it.
function nextTurnSeek() {
  let step;
  // Presses that came to nothing, as +1 and -1 do, are passed over.
  do step = TURN_SEEK.steps.shift(); while (step && !step.by && !step.era && !step.start);
  if (!step) return null;
  if (step.start) return {start: true, to: state.trail.first};
  const {first, eras} = state.trail, begun = eras.filter(([turn]) => turn <= state.turn);
  if (step.by) aimTurnSeek(step, state.turn + step.by);
  else if (step.era < 0) aimTurnSeek(step, begun.filter(([turn]) => turn < state.turn).at(-1)?.[0] ?? first);
  else step.to_era = (begun.at(-1)?.[1] ?? 0) + 1;
  return step;
}
function turnSeekReached(step) {
  return step.to_era === undefined ? state.turn === step.to
    : state.trail.eras.some(([turn, era]) => turn <= state.turn && era >= step.to_era);
}
// Only repeat a key after the last turn has appeared. A slow board never
// builds a queue of turns that would play after the key comes up.
function canRepeatTurn() {
  const held = TURN_SEEK.held;
  return held && !held.button.disabled && !document.hidden && !screenHoldsKeyboard() &&
    !document.activeElement?.isContentEditable && !newSimulationBusy && !worldTransitionPending();
}
function waitForTurnSeek(ms) {
  return new Promise(resolve => {
    const timer = setTimeout(wake, ms);
    function wake() {
      clearTimeout(timer);
      TURN_SEEK.wake = null;
      resolve();
    }
    TURN_SEEK.wake = wake;
  });
}
// Ask for a longer return trip only when the visitor actually goes
// back. The engine also limits it by how much memory the world uses.
function seekReturnTurns(device) {
  if (device?.deviceMemory <= 2) return 0;
  return device?.deviceMemory >= 8 && device.hardwareConcurrency >= 4 && !device.userAgentData?.mobile ? 100 : 30;
}
// Rebuilding an earlier turn can take several requests from a distant
// mark. Finish just that turn, even on Pause. Never show the rebuild.
async function seekOneTurn(to, seed, mine) {
  const retain = to < state.turn ? seekReturnTurns(globalThis.navigator) : 0;
  let at;
  do {
    at = await fetchJSON("/seek", {method: "POST",
      headers: {"Content-Type": "application/json"},
      body: JSON.stringify({to, most: SEEK_REPLAY_LIMIT, retain})}, 60000);
    if (!mine() || state?.seed !== seed) return;
    if (at.error) throw new Error(at.error);
    if (at.seed !== seed) return;
  } while (!at.done && !at.finished);
  return drawSoughtTurn(at.turn, mine);
}
async function runTurnSeek() {
  const run = ++TURN_SEEK.run, seed = state.seed, mine = () => run === TURN_SEEK.run;
  // A frame the loop asked for before the press is not the next one any more.
  specFetchGeneration++;
  specFetchAbort?.abort();
  specFetchAbort = null;
  specFetching = false;
  specPending = null;
  workerGroundBakeCancelPending();
  TURN_SEEK.stop = false;
  let ready = 0;
  try {
    while (!TURN_SEEK.stop && (TURN_SEEK.step = nextTurnSeek())) {
      updateSpecPauseButtons();
      syncTurnSeek(state);
      const step = TURN_SEEK.step;
      while (!TURN_SEEK.stop) {
        const there = turnSeekReached(step);
        if (there && (TURN_SEEK.steps.length || !canRepeatTurn())) break;
        const wait = (there ? Math.max(ready, TURN_SEEK.held.after) : ready) - performance.now();
        if (wait > 0) await waitForTurnSeek(wait);
        if (!mine() || state?.seed !== seed || TURN_SEEK.stop || !SPEC || !state.trail) return;
        if (TURN_SEEK.steps[0]?.start) break;
        // Another press can change the destination while a turn is being drawn.
        if (turnSeekReached(step)) {
          if (TURN_SEEK.steps.length || !canRepeatTurn()) break;
          aimTurnSeek(step, state.turn + Number(TURN_SEEK.held.button.dataset.seek));
        }
        const began = performance.now();
        const back = step.to < state.turn;
        if (!back && gameFinished(state)) break;
        const shown = await seekOneTurn(step.start ? step.to : state.turn + (back ? -1 : 1), seed, mine);
        if (!mine() || !shown || state?.seed !== seed || !state.trail) return;
        if (step.start) break;
        // At Lightning the paint above already yields once per turn. Start
        // fetching the next one immediately. Keep the deliberate cadence
        // for visitors who picked a speed ceiling.
        const now = performance.now();
        ready = specPace() === 0 ? 0 : Math.max(began + SEEK_INTERVAL_MS, now + (now - began) / 4);
      }
    }
  } catch (error) {
    if (mine()) showNewSimulationError(error, "go to that turn");
  } finally {
    if (mine()) endTurnSeek();
  }
}
// The engine compares the tiles against the frame the page holds in either
// direction. Fall back to the whole map if the patch no longer fits.
async function drawSoughtTurn(turn, mine) {
  // The press may have landed between the map and its panels. Let the
  // ordinary loop finish both before naming the frame the page holds.
  while (panelsOwed) {
    await new Promise(requestAnimationFrame);
    if (!mine()) return;
  }
  if (turn === state.turn) tileStore = null;
  for (let whole = !tileStore; ; whole = true) {
    if (whole) tileStore = null;
    const st = await fetchJSON(`/state${paintedQuery()}&seek=1`);
    if (!mine() || st.seed !== state?.seed) return;
    TURN_SEEK.paintDue = true;
    await new Promise(requestAnimationFrame);
    if (!mine()) return;
    TURN_SEEK.paintDue = false;
    if (st.seed !== state?.seed) return;
    try { adoptTiles(st); } catch (error) { if (whole) throw error; continue; }
    // A slow Lightning turn can draw the same two pictures as live
    // play. Start the next seek while its panels finish. The read above
    // waits for them, and the last step waits here before handing back.
    const lightning = specPace() === 0 && window.__civvisBeta &&
        (!window.CIVVIS_PAGE_MODE || window.CIVVIS_PAGE_MODE === "watch");
    const began = performance.now();
    mapFirst = panelsWithoutMap = lightning && turnCost > TURN_FITS_TWO_MS;
    TURN_SEEK.drawing = true;
    try { render(st); } finally { TURN_SEEK.drawing = mapFirst = false; }
    if (lightning) turnCost = performance.now() - began;
    if (panelsOwed && (TURN_SEEK.stop || turnSeekReached(TURN_SEEK.step))) {
      while (panelsOwed) {
        await new Promise(requestAnimationFrame);
        if (!mine()) return;
      }
    }
    return true;
  }
}
// Pause, while the world is on its way to another turn: it stays where it has
// got to. Says whether it was on its way.
function stopTurnSeek() {
  if (!TURN_SEEK.step) return false;
  TURN_SEEK.stop = true;
  TURN_SEEK.wake?.();
  TURN_SEEK.steps = [];
  return true;
}
// Nothing is on its way any more, whatever was asked for.
function endTurnSeek() {
  TURN_SEEK.run++;
  TURN_SEEK.paintDue = false;
  TURN_SEEK.wake?.();
  TURN_SEEK.held = TURN_SEEK.step = TURN_SEEK.pressed = null;
  TURN_SEEK.steps = [];
  if (!state) return;
  updateSpecPauseButtons();
  syncTurnSeek(state);
  specFetch();
}
function syncTurnSeek(st) {
  const row = document.getElementById("seek-row"), trail = SPEC ? st.trail : null, {step, pressed} = TURN_SEEK;
  // The picture of a game being played elsewhere has no turns to go to.
  const none = SPEC && !trail;
  if (row.hidden !== none) {
    row.hidden = none;
    document.querySelector(".shortcut-arrows")?.classList.toggle("no-turns", none); // the arrow keys go with the row
  }
  if (!trail) return;
  const at = step?.to ?? st.turn, over = !step && gameFinished(st);
  // An arena is fought in one era. Every game sends `tactics`, so that says nothing.
  const noNextEra = trail.last_era || isBattlefieldMapScript(st.map?.script);
  for (const button of row.children) {
    const era = Number(button.dataset.seekEra) || 0;
    let off = newSimulationBusy;
    if (button.dataset.seekStart !== undefined) off ||= !!step?.start || (!step && st.turn <= trail.first);
    else if (era < 0 || Number(button.dataset.seek) < 0) off ||= at <= trail.first;
    else off ||= over || (era > 0 && noNextEra);
    if (button.disabled !== off) button.disabled = off;
    if (button.classList.contains("going") !== (!!step && button === pressed)) button.classList.toggle("going");
  }
}
// What the logs hold from the turn gone back to on is yet to happen, and is
// written again as it does.
function forgetLaterTurns(st) {
  const opening = "A new world begins";
  for (const [view, events] of eventLogs)
    eventLogs.set(view, events.filter(event => event.turn < st.turn || event.text.startsWith(opening)));
  const before = seen => new Set([...seen].filter(key => Number(key.split("|")[1]) < st.turn));
  seenServerEvents = before(seenServerEvents);
  seenServerEventsPrev = before(seenServerEventsPrev);
  reasoningAwaited = null;
  reasoningLog.rewound = true;
  reasoningLog.thoughts = reasoningLog.thoughts.filter(thought => thought.turn < st.turn);
  chronicleServer(st);
}
restorePace();
document.getElementById("between-game-countdown").onchange = () =>
  chooseBetweenGameCountdown(betweenGameCountdownMs());
// The Tactics card's post-match control is the same knob offered where a
// match is set up, so it goes through the same chooser — which pushes the
// choice to the server and re-syncs every copy, this one included.
document.getElementById("tacticspostmatch").onchange = event =>
  chooseBetweenGameCountdown(Number(event.currentTarget.value));
// The result screen offers the same choice where a viewer actually meets it,
// as a copy of the Display Settings control; the copy is re-rendered with the
// screen, so the listener lives on the permanent overlay.
document.getElementById("winner").addEventListener("change", event => {
  const select = event.target.closest?.("#finale-countdown");
  if (select) chooseBetweenGameCountdown(Number(select.value));
});
restoreBetweenGameCountdown();
document.getElementById("renderresolution").onchange = () => {
  rememberRenderResolution(document.getElementById("renderresolution").value);
  refreshRenderResolution();
};
document.getElementById("performancepreset").onchange = () => {
  const preset = document.getElementById("performancepreset").value;
  rememberRenderResolution(PERFORMANCE_PRESET_RESOLUTION[preset] || "native");
  refreshRenderResolution();
};
restoreRenderResolution();
// Whoever is playing watches nobody else (`mayWatch`, app.js). Once their game is
// over or their civilization has fallen they may, and that leaves the game and its
// timeline for good (`set_view_player` in src/server.rs): the first press says so,
// and it takes a second.
const WATCH_ASKED_MS = 8000;
let watchAsked = -WATCH_ASKED_MS;
function givesUpTheSeat() {
  if (SPEC || performance.now() - watchAsked < WATCH_ASKED_MS) return true;
  watchAsked = performance.now();
  sayAtPress("Watching leaves your game for good. Press again to do it");
  return false;
}
async function spectatePlayer(player) {
  if (!state || viewChanging) return;
  if (!mayWatch()) { syncViewPlayer(); return; }
  if (!givesUpTheSeat()) { syncViewPlayer(); return; }
  viewChanging = true;
  syncViewPlayer();
  clearTimeout(specTimer);
  try {
    const seen = await fetchJSON("/view", { method: "POST",
      headers: {"Content-Type": "application/json"},
      body: JSON.stringify({player}) });
    cityTextSprites.cutTurn = seen.turn;
    render(seen, false);
  } catch (e) {
    const errEl = document.getElementById("err");
    errEl.textContent = `Could not change view: ${e.message}`;
    errEl.style.display = "block";
    setTimeout(() => errEl.style.display = "none", 2500);
  } finally {
    viewChanging = false;
    syncViewPlayer();
    scheduleSpec(state);
  }
}
document.getElementById("viewplayer").onchange = ev => {
  const select = ev.currentTarget;
  const player = select.value === "spectator" ? null : +select.value;
  spectatePlayer(player);
};
let newSimulationBusy = false;
let activeSimulationSettingsKey = null;
let settingsStageChain = Promise.resolve();
function readSetting(id) {
  const select = document.getElementById(id);
  return select ? select.value : "";
}
// The Mercy Rule select stores its threshold as the option's text number, so
// a value arriving as 0.9 must still find the "0.90" option: match on the
// number, not the string.
function setMercySelect(select, value) {
  if (!select) return;
  const target = value == null ? null : Number(value);
  const match = [...select.options].find(option =>
    (option.value === "" ? null : Number(option.value)) === target);
  if (match) select.value = match.value;
}
// Require-N can never exceed the victory conditions actually enabled: cap the
// choices live as the checkboxes change, and pull an over-cap selection down.
function syncRequiredVictoriesCap() {
  const select = document.getElementById("requiredvictories");
  if (!select) return;
  const enabled = VICTORY_TRACKS.filter(track =>
    readVictorySetting(`victory-${track.id}`)).length || 1;
  for (const option of select.options)
    option.disabled = Number(option.value) > enabled;
  if (Number(select.value) > enabled) select.value = String(enabled);
}
function readVictorySetting(id) {
  const box = document.getElementById(id);
  return box ? box.checked : true;
}
// A blank numeric field means "use the normal setting for this map or speed".
// Number inputs still accept pasted text, so keep the payload on whole safe
// integers and make a bad value visible on the start control instead of
// silently replacing it with a different world.
function readOptionalWholeSetting(id) {
  const input = document.getElementById(id);
  if (!input || !input.value.trim()) return null;
  const value = input.valueAsNumber;
  return input.validity.valid && Number.isSafeInteger(value) ? value : null;
}
function worldSetupInputError() {
  for (const [id, label] of [
    ["mapseed", "Map seed"],
  ]) {
    const input = document.getElementById(id);
    if (input && input.value.trim() && readOptionalWholeSetting(id) === null)
      return `${label} must be a whole number in the range shown`;
  }
  // A customized era pool with nothing in it names no army at all; the
  // server would refuse it, so the start control says why first.
  if (tacticsMode() && readSetting("tacticsera") === "custom" && !tacticsEraPool().length)
    return "The era pool needs at least one era checked";
  return "";
}
// The eras the Customize pool has checked, earliest first. The ladder is
// written inside the function for the same load-order reason
// `syncScenarioSettings` documents: a top-level const would still be in its
// temporal dead zone when the load path first reads settings.
function tacticsEraPool() {
  const ladder = ["ancient", "classical", "medieval", "renaissance",
                  "industrial", "modern", "atomic", "information"];
  return ladder.filter(era => document.getElementById(`erapool-${era}`)?.checked);
}
// Customize's configuration appears exactly while Customize is the era
// choice — choosing it in the box is what "opens" the pool, and any other
// choice folds it away rather than leaving a dead checklist under a decided
// control.
function syncTacticsEraPool() {
  const pool = document.getElementById("tactics-era-pool");
  if (pool) pool.hidden = readSetting("tacticsera") !== "custom";
}
// The seed on screen belongs to the world on screen, not to the next one.
//
// The panel used to copy it into the Map seed field with the rest of the
// world's settings, so "New game · same settings" sent it straight back
// and replayed the identical map with the identical civilizations. A new
// world now leaves the field blank — a fresh map and a fresh deal of
// civilizations on every start — and names its own seed underneath, one press
// away for anybody who does want that exact world again.
let shownWorldSeed = null;
function showWorldSeed(seed) {
  const input = document.getElementById("mapseed");
  if (input) input.value = "";
  const known = Number.isSafeInteger(seed) && seed >= 0;
  shownWorldSeed = known ? seed : null;
  const line = document.getElementById("mapseed-current");
  const value = document.getElementById("mapseed-current-value");
  if (value) value.textContent = known ? String(seed) : "";
  if (line) line.hidden = !known;
}
// Asking for this world again is a choice like any other on the panel: it is
// staged for the next game and turns the start control into a change.
function replayShownWorldSeed() {
  const input = document.getElementById("mapseed");
  if (!input || shownWorldSeed === null) return;
  input.value = String(shownWorldSeed);
  stageSelectedSimulationSettings();
}
// What this computer can do about the other game, and what a run it can see is
// doing. The verification-only mode is retained everywhere and refused where it
// cannot run, so the refusal needs somewhere to be read: a run that silently
// never starts is how a dead Steam client cost eleven ladder attempts, every one
// of them recorded as a loss rather than an attempt that never began.
async function refreshCiv6Status() {
  if (civ6StatusInFlight) return;
  civ6StatusInFlight = true;
  try {
    civ6Status = await fetchJSON("/civ6");
  } catch (error) {
    civ6Status = {ready: false, blocked: `this server did not answer (${error.message || error})`};
  } finally {
    civ6StatusInFlight = false;
  }
  drawCiv6Status();
  updateRestartSimulationButton();
  // A run takes minutes to reach its first turn and hours to finish, so this
  // is a slow poll, and it only runs while somebody is looking at the mode.
  clearTimeout(civ6StatusTimer);
  if (document.body.classList.contains("playing-civ6"))
    civ6StatusTimer = setTimeout(refreshCiv6Status, 10000);
}
function civ6RunLine(run) {
  if (!run) return "";
  const who = [run.leader, run.civ]
    .map(name => (name || "").replace(/^(LEADER|CIVILIZATION)_/, "").toLowerCase())
    .filter(Boolean)
    .map(titleCase);
  // Joined after the names are cased, because titleCase upper-cases every word
  // it is given and "Wu Zetian Of China" is not how anybody writes that.
  const seat = who.length ? who.join(" of ") : "a seat";
  const rung = (run.difficulty || "").replace(/^DIFFICULTY_/, "").toLowerCase();
  const turn = run.max_turns ? `turn ${run.turn} of ${run.max_turns}` : `turn ${run.turn}`;
  const empire = `${run.cities} ${run.cities === 1 ? "city" : "cities"}`;
  const verb = run.live ? "playing" : "played";
  const ended = run.live ? ""
    : run.won === true ? " · won"
    : run.reason ? ` · ${run.reason}` : "";
  return `<b>${escapeAttr(seat)}</b> ${verb} ${rung ? rung + ", " : ""}${turn} · ${empire}${ended}`;
}
function drawCiv6Status() {
  const box = document.getElementById("civ6-status");
  const host = document.getElementById("civ6-host");
  const runLine = document.getElementById("civ6-run");
  if (!box || !host || !runLine) return;
  const status = civ6Status;
  const playing = !!(status && status.run && status.run.live);
  box.classList.toggle("ready", !!(status && status.ready) && !playing);
  box.classList.toggle("blocked", !!(status && status.blocked) && !playing);
  box.classList.toggle("playing", playing);
  host.textContent = !status ? "Checking this computer…"
    : playing ? "A game is being played on this computer"
    : status.blocked ? `Cannot start: ${status.blocked}`
    : "Civilization VI is installed here and free";
  runLine.innerHTML = civ6RunLine(status && status.run);
  runLine.hidden = !runLine.innerHTML;
}
// Prince in an ordinary human game still pays AI yields and XP. Only
// restore the extra choice if every rival was explicitly dealt zero.
function setupDifficulty(rung, levels, players, spectate) {
  if (rung !== "prince" || !levels || !(players >= 2)) return rung;
  if (!spectate && levels[0] != null && levels[0] !== 0) return rung;
  for (let seat = spectate ? 0 : 1; seat < players; seat++)
    if (levels[seat] !== 0) return rung;
  return "fair4";
}
// A cached engine can describe the queued map without its handicap. In
// that case retain the setting just read from the active world's seats.
function applyQueuedDifficulty(settings, spectate) {
  if (!settings.difficulty) return;
  document.getElementById("difficulty").value = setupDifficulty(
    settings.difficulty, settings.seat_cheat_levels, settings.players, spectate);
}
function syncChallengeOption(civ6) {
  // The external game has its own setup. Never send it a simulator option.
  const select = document.getElementById("difficulty");
  const fair = select && [...select.options].find(option => option.value === "fair4");
  if (!fair) return;
  if (civ6 && select.value === "fair4") select.value = "prince";
  fair.disabled = fair.hidden = civ6;
}
function selectedSimulationSettings() {
  const humanPlayers = readSetting("humanplayers");
  // In Tactics the size control holds a map-size id rather than a seat count:
  // every Tactics map seats two sides, and its dimensions travel
  // explicitly because no seat count implies them. The map is the battle
  // chosen, or the custom map under it; the shape is the size's own.
  const tactics = tacticsMode();
  const battlefield = tactics ? battlefieldSize(readSetting("np")) : null;
  const np = battlefield ? 2 : +readSetting("np");
  const mapScript = tactics ? tacticsMapScript() : readSetting("maptype");
  const mapTopology = battlefield ? (battlefield.topology || "flat") : readSetting("mapshape");
  const mapPoles = readSetting("mappoles");
  const startPosition = readSetting("startposition");
  const worldAge = readSetting("worldage");
  const disasters = Number(readSetting("disasters") || 2);
  const barbarians = readSetting("barbarians") !== "off";
  const gameSpeed = readSetting("gamespeed");
  const leaderPool = readSetting("leaderpool");
  const baseRuleset = readSetting("baseruleset");
  const startEra = readSetting("startera");
  const futureEra = readSetting("futureera");
  const victoryConditions = Object.fromEntries(VICTORY_TRACKS.map(track =>
    [track.id, readVictorySetting(`victory-${track.id}`)]));
  const mercyRule = readSetting("mercyrule");
  const requiredVictories = Number(readSetting("requiredvictories")) || 1;
  const leader = readSetting("leader");
  const choice = readSetting("difficulty");
  const difficulty = choice === "fair4" ? "prince" : choice;
  const rivalStrategy = readSetting("rivalstrategy");
  const leaderSelection = readSetting("leaderselection") || "automatic";
  const customLeaders = leaderSelection === "custom" ? customLeaderRowsFromDom() : [];
  const customCivs = customLeaders.map(row => row.civ).filter(Boolean);
  const teams = leaderSelection === "custom" && customLeaders.length === np
    ? customLeaders.map(row => row.team === "" ? null : Number(row.team))
    : teamAssignment(np, readSetting("teams"));
  const mapSeed = readOptionalWholeSetting("mapseed");
  // In the Civilization VI mode the map control holds one of that game's
  // scripts, so it travels as `civ6_map` and `map_script` keeps a world this
  // engine could still build — the payload has to stay a valid description of a
  // CIVVIS world for the settings staging and the summary line, which are the
  // same code in every mode.
  const civ6 = humanPlayers === "civ6";
  const civ6Map = civ6 ? mapScript : "";
  const ourMap = civ6
    ? (civ6Maps().find(map => map.id === civ6Map) || {}).civvis || "continents"
    : mapScript;
  return {num_players: np, map_script: ourMap, map_topology: mapTopology,
          map_poles: mapPoles, start_position: startPosition, world_age: worldAge,
          disasters, barbarians,
          game_speed: gameSpeed,
          leader_pool: leaderPool,
          leader_selection: leaderSelection,
          base_ruleset: baseRuleset, start_era: startEra,
          future_era: futureEra,
          // Automatic mode carries the split rule. Custom mode carries the
          // table's seat-by-seat team assignment and civilization choices.
          teams,
          ...(leaderSelection === "custom" ? {custom_leaders: customLeaders} : {}),
          // A fresh league draw must clear the last game's named seats.
          ...(humanPlayers === "ai_sim" && leaderSelection === "automatic"
              && baseRuleset === "cpl_practice" && readSetting("teams") === "cpl4v4"
            ? {civs: []} : {}),
          victory_conditions: victoryConditions,
          mercy_rule: mercyRule === "" ? null : Number(mercyRule),
          required_victory_types: requiredVictories,
          // The arena's settings travel always, not only in Tactics: the
          // server reads them on a battlefield and carries them everywhere
          // else, so a world is unaffected and a mode switch needs no second
          // request.
          tactics_fog: readSetting("tacticsfog") === "1",
          tactics_flag: readSetting("tacticsflag") === "1",
          tactics_turn_limit: Number(readSetting("tacticsturnlimit")) || 250,
          tactics_cities: Number(readSetting("tacticscities")) || 0,
          tactics_production: Number(readSetting("tacticsproduction")) || 0,
          tactics_gold: Number(readSetting("tacticsgold")) || 0,
          tactics_turns_per_tech: Number(readSetting("tacticsturnspertech")) || 0,
          tactics_best_of: Number(readSetting("tacticsbestof")) || 1,
          tactics_unique_units: readSetting("tacticsuniqueunits") === "1",
          tactics_era: readSetting("tacticsera") || "random",
          tactics_eras: tacticsEraPool(),
          ...(mapSeed === null ? {} : {seed: mapSeed}),
          // A battlefield's dimensions are its own setting: no seat count
          // implies an arena size, so the chosen one travels explicitly and
          // the server derives everything else from the battlefield map.
          ...(battlefield ? {width: battlefield.width, height: battlefield.height} : {}),
          spectate: humanPlayers === "ai_sim",
          ...(civ6 ? {mode: "civ6", civ6_map: civ6Map} : {}),
          // A spectated world has nobody to hand a leader or a handicap to.
          // Neither has this one, but its difficulty is the point of it: the
          // other game hands its handicap bonuses to human seats only, which is
          // what makes the ladder climbable from one.
          ...(humanPlayers === "ai_sim"
            ? (leaderSelection === "custom" ? {civs: customCivs} : {})
            : {civs: civ6 || !leader ? [] : [leader], difficulty}),
          ...(choice === "fair4" && !civ6 ? {difficulty, cheat_levels: 0} : {}),
          // The other game seats its own AI; ours seats the agent asked for.
          ...(humanPlayers === "ai_sim" || civ6 || !rivalStrategy ? {} : {rival_strategy: rivalStrategy})};
}
// The handoff screen describes the world being built, so it reports the values
// the payload actually carries rather than re-reading the panel behind it.
function selectedSimulationSummary(settings = null) {
  const chosenText = (id, value) => {
    const select = document.getElementById(id);
    if (!select) return "";
    const option = value === undefined || value === null
      ? select.selectedOptions?.[0]
      : [...select.options].find(entry => entry.value === String(value));
    return (option?.textContent || (value ?? select.value) || "").toString().trim();
  };
  const spectate = settings ? settings.spectate
    : document.getElementById("humanplayers").value === "ai_sim";
  const civ6 = settings ? settings.mode === "civ6"
    : document.getElementById("humanplayers").value === "civ6";
  const tactics = settings ? isBattlefieldMapScript(settings.map_script)
    : readSetting("gamemode") === "tactics";
  const mode = civ6 ? "Firaxis Civ 6"
    : spectate === true ? "AI simulation" : "AI Debugger";
  const arena = !civ6 && tactics ? "Tactics" : "";
  // The world-size option already includes its dimensions and seat count; the
  // compact first clause is enough to identify the choice without turning the
  // handoff screen into a settings table.
  // A named battle is not on the map control — it is chosen one control up
  // — so it is named from the catalog, and its one chart needs no size
  // clause beside it; any other map is named from the control. A Tactics
  // payload carries no seat count that names a size, so its size is found
  // from the dimensions it carries instead.
  const script = settings ? settings.map_script : tactics ? tacticsMapScript() : readSetting("maptype");
  const battle = tactics ? historicalScenario(script) : null;
  const ground = tactics && settings ? battlefieldSizesForScript(script)
    .find(entry => entry.width === settings.width && entry.height === settings.height) : null;
  const size = battle ? "" : ground ? ground.name.split(" · ")[0]
    : chosenText("np", settings?.num_players).split(" · ")[0];
  const map = battle ? battle.name : chosenText("maptype", script).split(" · ")[0];
  const speed = chosenText("gamespeed", settings?.game_speed).split(" · ")[0];
  // The era is named only when it is not the stock start: every other setting
  // on this line is one somebody chose, and "Ancient" is what you get by
  // choosing nothing. It is compared by value rather than by where it sits in
  // the list — the stock start is the first rung that can actually be picked,
  // not the first one listed, because the ladder opens on an age nobody has
  // built.
  const eras = document.getElementById("startera");
  const startEra = settings ? settings.start_era : eras?.value;
  const stockEra = [...(eras?.options || [])]
    .find(option => option.value && !option.disabled)?.value;
  // A Tactics world's era is the arena's own control, whose stock choice is
  // Random; a named battle needs no clause because the battle's name already
  // says more than its era would.
  const tacticsEra = settings ? settings.tactics_era : readSetting("tacticsera");
  const era = tactics
    ? (battle || !tacticsEra || tacticsEra === "random" ? ""
       : tacticsEra === "custom" ? "Cross-era"
       : chosenText("tacticsera", tacticsEra).split(" · ")[0])
    : startEra && startEra !== stockEra ? chosenText("startera", startEra) : "";
  const futures = document.getElementById("futureera");
  const futureEra = settings ? settings.future_era : futures?.value;
  const stockFuture = [...(futures?.options || [])]
    .find(option => option.value && !option.disabled)?.value;
  const future = futureEra && futureEra !== stockFuture
    ? chosenText("futureera", futureEra) : "";
  const baseRuleset = settings ? settings.base_ruleset : readSetting("baseruleset");
  const ruleset = baseRuleset && baseRuleset !== "civ6"
    ? chosenText("baseruleset", baseRuleset) : "";
  // Free-for-all is what you get by choosing nothing, so only a real division
  // is worth a clause — and it is named by its split, which is the part that
  // depends on a size this line has already reported.
  const players = settings ? settings.num_players
    : +document.getElementById("np").value || 2;
  const teamRule = settings
    ? teamRuleFromArray(settings.teams)
    : document.getElementById("teams")?.value;
  const teams = teamRule && teamRule !== "ffa" ? teamPhrase(players, teamRule) : "";
  const fair = !civ6 && (settings ? settings.cheat_levels === 0 : readSetting("difficulty") === "fair4");
  return [mode, arena, size, map, speed, ruleset, era, future, teams, fair && "No difficulty bonuses"].filter(Boolean).join(" · ");
}
function simulationSettingsKey(settings) {
  return JSON.stringify(settings);
}
function applyQueuedSimulationSettings(settings) {
  if (!settings) return;
  // Staged settings describe a spectated world, so they adopt that mode while
  // one is on screen. They must not overrule the person who just asked for a
  // single-player game and is now looking at it.
  if (SPEC) document.getElementById("humanplayers").value = "ai_sim";
  // The staged map says which game mode the queue describes: a battlefield
  // is the Tactics mode's arena, read back as the battle or the custom world
  // type and map, with the size control holding the Tactics size whose
  // dimensions the queue carries.
  const tactics = isBattlefieldMapScript(settings.map);
  if (tactics) {
    adoptTacticsWorld(settings.map, settings.width, settings.height);
  } else {
    document.getElementById("gamemode").value = "civ";
    syncSetupMode();
    document.getElementById("np").value = String(settings.players);
  }
  // The staged size decides which splits exist, so it is in place first and
  // the queued assignment is read back as the rule that would produce it.
  syncTeams();
  document.getElementById("teams").value = teamRuleFromArray(settings.teams);
  applyQueuedDifficulty(settings, SPEC);
  if (!tactics) {
    document.getElementById("maptype").value = settings.map;
    if (settings.shape) document.getElementById("mapshape").value = settings.shape;
  }
  if (settings.poles) document.getElementById("mappoles").value = settings.poles;
  if (settings.start_position) document.getElementById("startposition").value = settings.start_position;
  if (settings.world_age) document.getElementById("worldage").value = settings.world_age;
  if (settings.disasters != null) document.getElementById("disasters").value = String(settings.disasters);
  if (settings.barbarians != null) document.getElementById("barbarians").value = settings.barbarians ? "on" : "off";
  syncEarthShape();
  document.getElementById("gamespeed").value = settings.speed;
  // The queue's seed is not read back. It always holds one — the live world's
  // own when nobody typed another — so adopting it would pin the next game to
  // the map on screen, which is the replay `showWorldSeed` exists to prevent.
  document.getElementById("leaderpool").value = normalizedLeaderPoolId(settings.leader_pool || "civ6");
  if (settings.leader_selection)
    document.getElementById("leaderselection").value = settings.leader_selection;
  syncLeaderPool();
  syncCustomLeaderSelection();
  document.getElementById("baseruleset").value = settings.base_ruleset || "civ6";
  syncModSummary();
  if (settings.start_era) document.getElementById("startera").value = settings.start_era;
  if (settings.future_era) document.getElementById("futureera").value = settings.future_era;
  const victories = new Set(settings.victories || []);
  for (const track of VICTORY_TRACKS)
    document.getElementById(`victory-${track.id}`).checked = victories.has(track.id);
}
function updateRestartSimulationButton() {
  const button = document.getElementById("restart-sim");
  const settings = selectedSimulationSettings();
  const setupError = worldSetupInputError();
  // Picking single player turns the specbar's one start control into the way
  // into that game: it becomes Start new game, and always reads as a change
  // from the world on screen.
  const human = settings.spectate !== true;
  // The control is named after the game it starts, and the other game's name
  // is the whole point of choosing it: nothing else on the screen says that
  // pressing this takes over a real Civilization VI window for hours.
  const civ6 = settings.mode === "civ6";
  const blocked = civ6 && !!(civ6Status && !civ6Status.ready);
  const changed = human || (activeSimulationSettingsKey !== null &&
    simulationSettingsKey(settings) !== activeSimulationSettingsKey);
  button.classList.toggle("primary", changed && !blocked);
  button.classList.toggle("human-start", human);
  // A refusal is shown rather than hidden: the button stays, says so, and the
  // reason sits above it.
  button.disabled = blocked || !!setupError;
  button.querySelector(".lbl").textContent = civ6
    ? "Play Firaxis Civ 6"
    : human
    ? "Start new game"
    : "New game";
  button.title = setupError || (civ6
    ? blocked
      ? `Cannot start: ${civ6Status.blocked}`
      : "Start a real Civilization VI game on this computer and play it"
    : human
    ? "Start a sim debugger game with the selected settings"
    : changed
    ? "Start a new game with the selected settings"
    : "Start a new game with the same settings, on a fresh map");
  button.querySelector(".sub").textContent = civ6
    ? "on this computer"
    : human || changed
    ? "with selected settings"
    : "same settings";
  // Keep the launch action beside the choices as well as above the deck.
  // Both controls use the same validation and request path.
  const setupStart = document.getElementById("setup-start");
  // The two set worlds are this engine's, not Civilization VI's.
  for (const preset of document.querySelectorAll("#preset-games button")) preset.disabled = civ6 || newSimulationBusy;
  setupStart.hidden = !human || civ6;
  setupStart.disabled = button.disabled || newSimulationBusy;
  setupStart.textContent = button.querySelector(".lbl").textContent;
  setupStart.title = button.title;
}
function stageSelectedSimulationSettings() {
  updateRestartSimulationButton();
  if (worldSetupInputError()) return;
  const payload = selectedSimulationSettings();
  settingsStageChain = settingsStageChain.catch(() => {}).then(async () => {
    const queued = await fetchJSON("/next-game-settings", {method: "POST",
      headers: {"Content-Type": "application/json"},
      body: JSON.stringify(payload)});
    if (queued.error) throw new Error(queued.error);
  });
  settingsStageChain.catch(error => showNewSimulationError(error, "save settings"));
}
function newSimulationPayload() {
  const setupError = worldSetupInputError();
  if (setupError) throw new Error(setupError);
  const settings = selectedSimulationSettings();
  return {...settings, seed: settings.seed ?? Math.floor(Math.random() * 1e9), force: true};
}
const simulationBusyControls = new Map();
function setNewSimulationBusy(busy) {
  newSimulationBusy = busy;
  const controls = [
    ...document.querySelectorAll("#newgame-options select, #newgame-options input, #newgame-options button"),
    document.getElementById("restart-sim"), document.getElementById("specpause"),
    document.getElementById("collapsepause"), document.getElementById("phone-pause"),
    document.getElementById("setup-start"),
    ...document.querySelectorAll("#preset-games button"),
  ].filter(Boolean);
  if (busy) {
    for (const control of controls) {
      if (!simulationBusyControls.has(control))
        simulationBusyControls.set(control, control.disabled);
      control.disabled = true;
    }
  } else {
    for (const [control, disabled] of simulationBusyControls) control.disabled = disabled;
    simulationBusyControls.clear();
    syncEarthShape();
  }
}
function showNewSimulationError(error, action = "start simulation") {
  const errEl = document.getElementById("err");
  errEl.textContent = `Could not ${action}: ${error.message || error}`;
  errEl.style.display = "block";
  setTimeout(() => errEl.style.display = "none", 4000);
}
// The mode select says what the *next* game will be, and it opens on the
// AI-only simulation. Once a world is on screen it opens on that world's mode
// instead, so the persistent restart control describes what it will start.
function adoptRunningMode() {
  const select = document.getElementById("humanplayers");
  if (!select || !state) return;
  select.value = SPEC ? "ai_sim" : "single";
  syncSetupMode();
  updateRestartSimulationButton();
}
// Leader and difficulty are meaningless in a spectated world: nobody is at
// the keyboard. The restart control remains above the settings in either mode
// and transforms to describe the selected next game.
//
// The Civilization VI mode is a third state rather than a variation on either:
// a difficulty is chosen and it is real (that game hands its handicaps to human
// seats, which is the whole reason to occupy one), and nobody is at the
// keyboard once it starts. So the settings follow single player and the
// controls follow the simulation. See docs/CIV6_GAME_MODE.md.
//
// Tactics is a game-mode axis rather than a fourth keyboard state: who plays
// is still the Human players control, and what they play — the full Civ game
// or a battlefield arena — swaps the size and map rosters the way Civ 6
// swaps the map list. Civ 6 outranks it while chosen, because that mode's
// panel configures the other game entirely.
function syncSetupMode() {
  const seats = (document.getElementById("humanplayers") || {}).value || "ai_sim";
  const civ6 = seats === "civ6";
  const tactics = !civ6 && readSetting("gamemode") === "tactics";
  document.body.classList.toggle("spectating", seats === "ai_sim");
  document.body.classList.toggle("playing-civ6", civ6);
  syncChallengeOption(civ6);
  document.body.classList.toggle("playing-tactics", tactics);
  // The pass is asked in the order the mode asks it, and each Tactics
  // question is re-fitted from the one above it: the battle, then the maps
  // its world type offers, then the sizes its map is drawn at.
  placeSetupControls(tactics);
  syncScenarioMenu();
  syncMapRoster(civ6, tactics);
  syncBattlefieldSizes(tactics);
  // Again here rather than only inside the call above, which has several
  // early returns: leaving the arena card greyed out after a switch back to
  // a rolled map would be worse than never having greyed it.
  syncScenarioChoice();
  syncBattlefieldVictories(tactics);
  // The control's label is not relabelled from here. This runs once during
  // load, before the settings state it would read has been initialised, and
  // `#newgame-options`'s delegated change listener already relabels it on
  // every real selection.
  if (civ6) refreshCiv6Status();
}
// In the Civilization VI mode the map control is that game's own list, not
// ours. The two rosters overlap without either containing the other — Grand
// Canals is a CIVVIS world with no counterpart there, Shuffle and Tilted Axis
// are its worlds with no counterpart here — so the list is replaced rather
// than filtered, and a choice that exists in both survives the switch.
function civ6Maps() {
  return (RULES && RULES.civ6 && Array.isArray(RULES.civ6.maps)) ? RULES.civ6.maps : [];
}
function battlefieldScripts() {
  return (RULES && Array.isArray(RULES.battlefield_scripts)) ? RULES.battlefield_scripts : [];
}
function battlefieldSizes() {
  return (RULES && Array.isArray(RULES.battlefield_sizes)) ? RULES.battlefield_sizes : [];
}
// Which Tactics maps are scripted battles. A scenario is fought under the
// economy its battle had rather than the one the arena card offers, so the
// controls the server is about to overrule are shown as fixed instead of
// live. The clock and the series length are still the player's: neither is a
// claim about the battle, only about how long they want to play.
function scenarioScripts() {
  return (RULES && Array.isArray(RULES.scenario_scripts)) ? RULES.scenario_scripts : [];
}
function historicalScenarios() {
  return (RULES && Array.isArray(RULES.historical_scenarios)) ? RULES.historical_scenarios : [];
}
function historicalScenario(id) {
  return historicalScenarios().find(scenario => scenario.id === id) || null;
}
function scenarioTerrainName(terrain) {
  return ({
    land: "Land",
    land_water: "Land & Water",
    water: "Water",
    water_air: "Water & Air",
    land_air: "Land & Air",
    land_water_air: "Land/Water/Air",
  })[terrain] || titleCase(terrain);
}
function scenarioEraNames() {
  return ["Ancient", "Classical", "Medieval", "Renaissance", "Industrial", "Modern", "Atomic", "Information", "Future"];
}
// Whether the setup panel is describing a Tactics game: the mode is chosen,
// and the Civilization VI mode — which configures the other game entirely —
// has not outranked it.
function tacticsMode() {
  return readSetting("humanplayers") !== "civ6" && readSetting("gamemode") === "tactics";
}
// The battle chosen in the Scenario control, or "" for Custom. The control is
// the one source of that answer, so nothing else has to be kept in step with
// it; it is only meaningful while Tactics is the mode.
function tacticsScenarioId() {
  return readSetting("tactics-scenario");
}
// The world type a custom battle is fought on: a flat field or a globe.
function tacticsWorldType() {
  return readSetting("tacticsworldtype") === "planet" ? "planet" : "flat";
}
// The map the Tactics lobby is about to send: a named battle brings its own,
// a custom one is whichever map the world type offers.
function tacticsMapScript() {
  return tacticsScenarioId() || readSetting("maptype");
}
// Which world type a Tactics map belongs to, read from the sizes it is
// offered at: every size of a map carries the topology it is built on, and
// the same /rules answer publishes both lists.
function tacticsScriptWorldType(script) {
  const size = battlefieldSizesForScript(script)[0];
  return size && size.topology === "planet" ? "planet" : "flat";
}
// The custom maps a world type offers: Land on a flat field, Land or Ocean on
// a globe. A named battle is never on it — a battle brings its own map and is
// chosen one control up.
function tacticsMapsForWorldType(worldType) {
  return battlefieldScripts().filter(script =>
    !isScenarioMapScript(script.id) && tacticsScriptWorldType(script.id) === worldType);
}
// Choose an option a select actually offers; a value it does not is left
// alone rather than blanking the control.
// The Map menu's options under the heading each belongs to: Original,
// Expanded, Comp, Geometric, in the order /rules lists the groups. A type whose
// group the build does not name is listed after them, and a build that names
// no groups gets the plain list it always had.
function groupedMapOptions(entries, groups) {
  const known = Array.isArray(groups) ? groups : [];
  const loose = entries.filter(entry => !known.some(group => group.id === entry.group));
  return known.map(group => {
    const inside = entries.filter(entry => entry.group === group.id).map(entry => entry.html).join("");
    return inside
      ? `<optgroup label="${escapeAttr(group.name)}" title="${escapeAttr(group.description)}" ` +
        `data-group="${escapeAttr(group.id)}">${inside}</optgroup>`
      : "";
  }).join("") + loose.map(entry => entry.html).join("");
}
function setSelectValue(id, value) {
  const select = document.getElementById(id);
  if (!select) return false;
  if (![...select.options].some(option => option.value === value)) return false;
  select.value = value;
  return true;
}
// The Scenario control: Custom first and by default, then every named battle
// the catalog carries, grouped by era, earliest first. Filled from /rules
// once it has answered, so a battle added to the catalog reaches the menu
// without a markup change; the choice made before a refill survives it.
function syncScenarioMenu() {
  const select = document.getElementById("tactics-scenario");
  const scenarios = historicalScenarios();
  if (!select || !scenarios.length || select.dataset.filled === String(scenarios.length)) return;
  const chosen = select.value;
  select.innerHTML = `<option value="">Custom</option>` + scenarioEraNames().map(era => {
    const battles = scenarios.filter(scenario => scenario.era === era);
    if (!battles.length) return "";
    return `<optgroup label="${escapeAttr(era)}">` + battles.map(scenario =>
      `<option value="${escapeAttr(scenario.id)}" title="${escapeAttr(scenario.summary)}">` +
      `${escapeAttr(scenario.name)} · ${escapeAttr(scenario.date)}</option>`).join("") + `</optgroup>`;
  }).join("");
  select.dataset.filled = String(scenarios.length);
  if (!setSelectValue("tactics-scenario", chosen)) select.value = "";
}
function scenarioBriefMarkup(scenario) {
  const forces = scenario.forces.map((force, index) =>
    `<div class="scenario-force"><strong>${escapeAttr(force.label)}</strong> ` +
    `<small>${escapeAttr(scenario.civs[index])} · ${escapeAttr(force.commander)}</small> ` +
    `<small>${force.units.map(titleCase).map(escapeAttr).join(" · ")}</small></div>`).join("");
  const weather = (scenario.disasters || [])
    .map(kind => SCENARIO_WEATHER_LABELS[kind] || titleCase(kind).toLowerCase())
    .join(" · ");
  return `<h4>${escapeAttr(scenario.name)} · ${escapeAttr(scenario.date)}</h4>` +
    `<div class="scenario-brief-facts"><span>${escapeAttr(scenario.location)}</span> <span>${escapeAttr(scenarioTerrainName(scenario.terrain))}</span> ` +
    `<span>${escapeAttr(scenario.turns)} recommended turns</span> <span>${escapeAttr(scenario.width)}×${escapeAttr(scenario.height)} chart</span>` +
    (weather ? ` <span title="The weather the real battle is remembered for — the one disaster class this arena still runs">Historical weather: ${escapeAttr(weather)}</span>` : "") +
    `</div>` +
    `<p class="scenario-brief-objective"><strong>Objective:</strong> ${escapeAttr(scenario.objective)}</p>` +
    `<p class="scenario-brief-lede">${escapeAttr(scenario.summary)}</p>` +
    `<div class="scenario-brief-forces">${forces}</div>`;
}
// The briefing sits directly under the Scenario control and describes the
// battle chosen there; Custom has no history to brief and shows nothing.
function renderScenarioBrief(scenario) {
  const brief = document.getElementById("tactics-scenario-brief");
  if (!brief) return;
  brief.hidden = !scenario;
  brief.innerHTML = scenario ? scenarioBriefMarkup(scenario) : "";
}
// Everything that follows from which battle is chosen: a named battle hides
// the world-type and map controls it decides itself, fixes the arena economy
// it was fought under, and shows its briefing; Custom hands all of it back.
// Leaving Tactics hands it back too, whatever the control still says.
function syncScenarioChoice() {
  const scenario = tacticsMode() ? historicalScenario(tacticsScenarioId()) : null;
  document.body.classList.toggle("tactics-preset", !!scenario);
  syncScenarioSettings();
  renderScenarioBrief(scenario);
}
// Read a Tactics world back into the panel: the battle if its map is a named
// one, else Custom with the map's world type and the map itself, and then
// the size whose dimensions these are. The mode and the battle are put in
// place first so `syncSetupMode` rebuilds every roster around them; the map
// and the size are chosen after, once their rosters exist.
function adoptTacticsWorld(script, width, height) {
  const scenario = historicalScenario(script);
  document.getElementById("gamemode").value = "tactics";
  if (!setSelectValue("tactics-scenario", scenario ? script : "")) {
    const select = document.getElementById("tactics-scenario");
    if (select) select.value = "";
  }
  if (!scenario) setSelectValue("tacticsworldtype", tacticsScriptWorldType(script));
  syncSetupMode();
  if (!scenario) setSelectValue("maptype", script);
  syncBattlefieldSizes(true);
  const size = battlefieldSizesForScript(script)
    .find(size => size.width === width && size.height === height);
  if (size && setSelectValue("np", size.id)) {
    tacticsSizeChoices[script] = size.id;
    document.getElementById("np").dataset.tacticsChoice = size.id;
  }
  syncScenarioChoice();
}
function scenarioTurnChoice(turns) {
  const select = document.getElementById("tacticsturnlimit");
  if (!select) return;
  const choices = [...select.options].map(option => Number(option.value)).filter(Number.isFinite);
  if (!choices.length) return;
  select.value = String(choices.reduce((best, choice) =>
    Math.abs(choice - turns) < Math.abs(best - turns) ? choice : best, choices[0]));
}
function isScenarioMapScript(id) {
  return scenarioScripts().some(script => script.id === id);
}
function syncScenarioSettings() {
  // The arena settings a scenario decides for itself, by control id. Inside
  // the function deliberately: `syncSetupMode` calls this during load, from a
  // top-level statement that runs *above* where this file's later constants
  // are initialised. A `const` list up there is in its temporal dead zone at
  // that moment, and reading it threw a ReferenceError out of the load path —
  // which took the rest of the module with it and left the whole page blank.
  // A function declaration hoists; the array it closes over must not need to.
  const fixed = ["tacticsfog", "tacticsflag", "tacticscities", "tacticsproduction",
                 "tacticsgold", "tacticsturnspertech", "tacticsuniqueunits"];
  const scenario = tacticsMode() && !!historicalScenario(tacticsScenarioId());
  for (const id of fixed) {
    const select = document.getElementById(id);
    if (!select) continue;
    select.disabled = scenario;
    const label = select.closest("label");
    if (label) label.classList.toggle("setting-fixed", scenario);
    // Show what will actually be played rather than a stale choice sitting
    // under a greyed control: every one of these is off or zero on a
    // scenario, and "0" is the option value both spellings use.
    if (scenario && [...select.options].some(option => option.value === "0")) {
      if (select.dataset.scenarioSaved === undefined) select.dataset.scenarioSaved = select.value;
      select.value = "0";
    } else if (!scenario && select.dataset.scenarioSaved !== undefined) {
      const saved = select.dataset.scenarioSaved;
      if ([...select.options].some(option => option.value === saved)) select.value = saved;
      delete select.dataset.scenarioSaved;
    }
  }
  // The era control is fixed the same way, but to the battle's own era
  // rather than to "0": Gettysburg is Industrial whatever was chosen, and
  // the greyed control should say so. The ladder is written here rather than
  // at top level for the load-order reason above.
  const eras = document.getElementById("tacticsera");
  if (eras) {
    const ladder = ["ancient", "classical", "medieval", "renaissance",
                    "industrial", "modern", "atomic", "information", "future"];
    const battle = tacticsMode() ? historicalScenario(tacticsScenarioId()) : null;
    eras.disabled = !!battle;
    const label = eras.closest("label");
    if (label) label.classList.toggle("setting-fixed", !!battle);
    if (battle && ladder[battle.era_index] &&
        [...eras.options].some(option => option.value === ladder[battle.era_index])) {
      if (eras.dataset.scenarioSaved === undefined) eras.dataset.scenarioSaved = eras.value;
      eras.value = ladder[battle.era_index];
    } else if (!battle && eras.dataset.scenarioSaved !== undefined) {
      const saved = eras.dataset.scenarioSaved;
      if ([...eras.options].some(option => option.value === saved)) eras.value = saved;
      delete eras.dataset.scenarioSaved;
    }
  }
  syncTacticsEraPool();
}
function battlefieldSizesForScript(script) {
  return battlefieldSizes().filter(size => !size.script || size.script === script);
}
function battlefieldSize(id) {
  return battlefieldSizes().find(size => size.id === id) || null;
}
function isBattlefieldMapScript(id) {
  return id === "battlefield" || battlefieldScripts().some(script => script.id === id);
}
// The world on screen right now, in the one term the arena's own rules care
// about. Before the first observation the query string is the only evidence
// there is, and a link into a battlefield carries the map in it — so a deep
// link is read as an arena from its first frame rather than its second.
function watchingBattlefield() {
  if (state && state.map && state.map.script !== undefined)
    return isBattlefieldMapScript(state.map.script);
  const asked = new URL(location.href).searchParams.get("map") || "";
  return isBattlefieldMapScript(asked.trim().toLowerCase());
}
function syncMapRoster(civ6, tactics) {
  const select = document.getElementById("maptype");
  if (!select) return;
  const maps = civ6Maps();
  // Before /rules has answered there is nothing to swap to; syncSetupMode runs
  // again once it has.
  if (civ6 && !maps.length) return;
  if (tactics && !battlefieldScripts().length) return;
  const roster = civ6 ? "civ6" : tactics ? "tactics" : "civvis";
  // In Tactics the roster is the chosen world type's, so a change of world
  // type is a change of roster too.
  const world = tactics ? tacticsWorldType() : "";
  const offered = tactics ? tacticsMapsForWorldType(world) : [];
  if (tactics && !offered.length) return;
  // `/rules` refills this control after load, so what is put back must be
  // whatever it holds now rather than the markup it was born with.
  if (select.dataset.roster !== "civ6" && select.dataset.roster !== "tactics")
    civvisMapOptions = select.innerHTML;
  if ((select.dataset.roster || "civvis") === roster && (select.dataset.tacticsWorld || "") === world)
    return;
  const chosen = select.value;
  const chosenName = select.selectedOptions[0]?.textContent || "";
  // The world chosen for the Civ game survives a round trip through either
  // other roster, so flipping a mode on and off costs nobody their map; the
  // Tactics map likewise survives a trip out to Civ and back.
  if (select.dataset.roster !== "civ6" && select.dataset.roster !== "tactics")
    select.dataset.civvisChoice = chosen;
  if (select.dataset.roster === "tactics") select.dataset.tacticsChoice = chosen;
  if (civ6) {
    select.innerHTML = maps.map(map =>
      `<option value="${escapeAttr(map.id)}">${map.name}</option>`).join("");
    const carried = maps.find(map => map.civvis === chosen);
    select.value = carried ? carried.id : (RULES.civ6.default_map || maps[0].id);
  } else if (tactics) {
    // The Tactics menu is the maps of the chosen world type — Land on a flat
    // field, Land or Ocean on a globe — cut from the battlefield roster in
    // the same /rules answer, so a new arena arrives without a page change.
    // Land stays Land across a change of world type: the same map on the
    // other shape, else the map last chosen here, else the first offered.
    select.innerHTML = offered.map(script =>
      `<option value="${escapeAttr(script.id)}" title="${escapeAttr(script.description)}">${script.name}</option>`).join("");
    const sameName = select.dataset.roster === "tactics" && offered.find(script => script.name === chosenName);
    const carried = sameName || offered.find(script => script.id === select.dataset.tacticsChoice) || offered[0];
    select.value = carried.id;
  } else {
    select.innerHTML = civvisMapOptions;
    const carried = maps.find(map => map.id === chosen);
    const restored = carried && carried.civvis ? carried.civvis : select.dataset.civvisChoice;
    if (restored && [...select.options].some(option => option.value === restored))
      select.value = restored;
  }
  select.dataset.roster = roster;
  select.dataset.tacticsWorld = world;
  syncEarthShape();
}
// An arena is fought over, not converted or researched to death: entering
// Tactics has one victory lane: last army standing through Domination. Its
// clock is a draw deadline, not Score. Leaving it puts back whatever was
// chosen for the Civ game. Its two state variables are declared with the
// other mode state, before the wiring that calls this during load.
function syncBattlefieldVictories(tactics) {
  const roster = tactics ? "tactics" : "civvis";
  if (roster === victoryRoster) return;
  victoryRoster = roster;
  const boxes = VICTORY_TRACKS
    .map(track => [track.id, document.getElementById(`victory-${track.id}`)])
    .filter(([, box]) => box);
  if (tactics) {
    civVictoryChoices = new Set(boxes.filter(([, box]) => box.checked).map(([id]) => id));
    for (const [id, box] of boxes) box.checked = id === "domination";
  } else if (civVictoryChoices) {
    for (const [id, box] of boxes) box.checked = civVictoryChoices.has(id);
  }
  syncRequiredVictoriesCap();
}
// The world-size control is the Tactics-map-size control in Tactics: the same
// select carries a different roster, exactly as the map control does for Civ 6
// above. Which sizes it offers follows from the battle, world type and map
// chosen above it — a named battle lists only the sizes it is charted at, a
// custom map the sizes it is drawn at. Every Tactics map seats exactly two
// sides, so the option says so and the seat-dependent controls re-fit when
// the roster moves either way.
function syncBattlefieldSizes(tactics) {
  const sizes = document.getElementById("np");
  if (!sizes) return;
  if (tactics && !battlefieldSizes().length) return;
  const roster = tactics ? "tactics" : "civvis";
  const sameRoster = (sizes.dataset.roster || "civvis") === roster;
  const label = sizes.closest("label");
  if (sizes.dataset.roster !== "tactics") civvisSizeOptions = sizes.innerHTML;
  if (tactics) {
    if (!sameRoster) sizes.dataset.civvisChoice = sizes.value;
    const script = tacticsMapScript();
    const available = battlefieldSizesForScript(script);
    if (!available.length) return;
    // The size last chosen for this map, if it was this map's roster that
    // was on the control; else the one remembered for the map from an
    // earlier visit; else the smallest.
    const held = sameRoster && sizes.dataset.tacticsScript === script ? sizes.value : "";
    const chosen = held || tacticsSizeChoices[script] || sizes.dataset.tacticsChoice;
    sizes.innerHTML = available.map(size =>
      `<option value="${escapeAttr(size.id)}">${size.name} · 2 civs</option>`).join("");
    const carried = chosen && available.some(size => size.id === chosen)
      ? chosen : available[0].id;
    sizes.value = carried;
    sizes.dataset.tacticsChoice = carried;
    sizes.dataset.tacticsScript = script;
    tacticsSizeChoices[script] = carried;
    // A named battle charted at one size has nothing to choose here: the
    // control stays, saying what will be played, but reads as reported.
    const fixed = !!historicalScenario(script) && available.length === 1;
    sizes.disabled = fixed;
    if (label) label.classList.toggle("setting-fixed", fixed);
  } else {
    if (sameRoster) return;
    const chosen = sizes.value;
    sizes.dataset.tacticsChoice = chosen;
    sizes.innerHTML = civvisSizeOptions;
    const restored = sizes.dataset.civvisChoice;
    if (restored && [...sizes.options].some(option => option.value === restored))
      sizes.value = restored;
    sizes.disabled = false;
    if (label) label.classList.remove("setting-fixed");
  }
  sizes.dataset.roster = roster;
  // Which Tactics map is selected decides how much of the arena card is still
  // the player's, so this follows every change of it.
  syncScenarioSettings();
  syncTeams();
  syncCustomLeaderSelection();
}

function normalizedLeaderPoolId(id) {
  return id === "expanded" ? "historical" : id;
}

// Every leader of a pool. `pick` is what the server is asked for: the name of the
// civilization for its usual leader, and for another his or her own.
function leaderPoolEntries(pool) {
  const usual = (pool?.leaders || []).map(entry =>
    ({...entry, leader: entry.leader || entry.civ, pick: entry.civ}));
  const others = (pool?.other_leaders || []).map(entry =>
    ({...usual.find(first => first.civ === entry.civ), ...entry, pick: entry.leader}));
  return [...usual, ...others];
}
// Eleanor and Kublai Khan have a civilization in their names, as they lead two.
function leaderLabel(entry) { return entry.leader.replace(` (${entry.civ})`, ""); }

// The server owns the ordered roster data.  That makes the picker match the
// identities it can actually seat, including future Today's Leaders records
// that do not have an entry in the Civilization VI rules data.
function syncLeaderPool() {
  const select = document.getElementById("leader");
  const pool = document.getElementById("leaderpool");
  if (!select || !pool || !RULES || !Array.isArray(RULES.leader_pools)) return;
  const selected = select.value;
  const requested = normalizedLeaderPoolId(pool.value);
  const pools = RULES.leader_pools;
  const active = pools.find(entry => entry.id === requested && entry.available)
    || pools.find(entry => entry.available);
  if (!active) return;
  pool.innerHTML = pools.map(entry =>
    `<option value="${escapeAttr(entry.id)}"${entry.available ? "" : " disabled"}` +
    ` title="${escapeAttr(entry.description || "")}">${escapeAttr(entry.name)}</option>`
  ).join("");
  pool.value = active.id;
  const leaders = leaderPoolEntries(active)
    .map(entry => ({...entry, latitude: Number(entry.latitude), longitude: Number(entry.longitude)}))
    .sort((first, second) => first.leader.localeCompare(second.leader));
  select.innerHTML = `<option value="">Random leader</option>` + leaders.map(entry =>
    `<option value="${escapeAttr(entry.pick)}" title="${escapeAttr(
      `True Start: ${entry.latitude.toFixed(2)}°, ${entry.longitude.toFixed(2)}°`
    )}">${escapeAttr(leaderLabel(entry))} of ${escapeAttr(entry.civ)}</option>`).join("");
  if (leaders.some(entry => entry.pick === selected)) select.value = selected;
  syncCustomLeaderSelection();
}

function activeLeaderPool() {
  const requested = normalizedLeaderPoolId(readSetting("leaderpool"));
  const pools = Array.isArray(RULES?.leader_pools) ? RULES.leader_pools : [];
  return pools.find(pool => pool.id === requested && pool.available)
    || pools.find(pool => pool.available) || null;
}
function customLeaderEntries() {
  return leaderPoolEntries(activeLeaderPool())
    .sort((first, second) => `${first.civ} ${first.leader}`.localeCompare(`${second.civ} ${second.leader}`));
}
function customLeaderRowsFromDom() {
  return [...document.querySelectorAll("#custom-leader-rows tr[data-seat]")].map(row => ({
    team: row.querySelector("[data-custom-team]")?.value ?? "",
    civ: row.querySelector("[data-custom-civ]")?.value ?? "",
    leader: row.querySelector("[data-custom-civ] option:checked")?.dataset.leader || "",
  }));
}
function customTeamOptions(players, rule, selected) {
  const count = teamCount(players, rule);
  if (!count) return `<option value="" selected>Free-for-all</option>`;
  return Array.from({length: count}, (_, team) =>
    `<option value="${team}"${String(team) === String(selected) ? " selected" : ""}>Team ${team + 1}</option>`
  ).join("");
}
function syncCustomLeaderSelection() {
  const section = document.getElementById("custom-leader-selection");
  const body = document.getElementById("custom-leader-rows");
  if (!section || !body) return;
  const custom = readSetting("leaderselection") === "custom";
  section.hidden = !custom;
  if (!custom) return;
  const prior = customLeaderRowsFromDom();
  const entries = customLeaderEntries();
  const usual = entries.filter(entry => entry.pick === entry.civ);
  // A battlefield id in the size control means two seats, not a seat count.
  const players = battlefieldSize(readSetting("np"))
    ? 2 : Math.max(0, Number(readSetting("np")) || 0);
  const rule = readSetting("teams");
  const automaticTeams = teamAssignment(players, rule);
  if (!entries.length || !players) {
    body.innerHTML = `<tr><td class="custom-leader-empty" colspan="2">No leaders are available in this pool.</td></tr>`;
    return;
  }
  const rows = Array.from({length: players}, (_, seat) => {
    const old = prior[seat] || {};
    const entry = entries.find(candidate => candidate.pick === old.civ) || usual[seat % usual.length];
    const team = teamCount(players, rule)
      ? (Number.isInteger(Number(old.team)) && Number(old.team) < teamCount(players, rule)
        ? String(old.team) : String(automaticTeams[seat] ?? 0))
      : "";
    return {
      team,
      civ: entry.pick,
      leader: entry.leader,
    };
  });
  body.innerHTML = rows.map((row, seat) => `<tr data-seat="${seat}">
    <td><select data-custom-team aria-label="Team for seat ${seat + 1}">${customTeamOptions(players, rule, row.team)}</select></td>
    <td><select data-custom-civ aria-label="Civilization and leader for seat ${seat + 1}">${entries.map(entry =>
      `<option value="${escapeAttr(entry.pick)}" data-leader="${escapeAttr(entry.leader)}"` +
      `${entry.pick === row.civ ? " selected" : ""}>${escapeAttr(entry.civ)} — ${escapeAttr(leaderLabel(entry))}</option>`
    ).join("")}</select></td>
  </tr>`).join("");
}

// Teams are permanent and decided before the world exists, so the lobby is
// where they are chosen. The control carries the *rule* — two teams, pairs —
// rather than the assignment it makes, because which assignment that is
// depends on a world size chosen two rows further down.
//
// A function rather than a `const`, for the reason above: `syncTeams` is
// reachable from the setup panel's load-time sync, and this is declared far
// below the top-level statement that starts it. Only an early return keeps
// today's load from getting here — the same latent trap that #1447 turned
// into a live one two functions away. A declaration hoists; a `const` does
// not, and reading one early blanks the page.
function teamRules() { return ["2", "3", "4", "pairs", "cpl4v4"]; }
// A team of one is not a team, so a split is only on offer while every team it
// makes can seat at least two civilizations.
function teamCount(players, rule) {
  if (!Number.isFinite(players) || players < 4) return 0;
  if (rule === "cpl4v4") return players === 8 ? 2 : 0;
  const most = Math.floor(players / 2);
  if (rule === "pairs") return most;
  const teams = Number(rule);
  return Number.isFinite(teams) && teams >= 2 && teams <= most ? teams : 0;
}
// The ordinary splits deal out seats in blocks, largest team first, so a division that
// does not come out even puts its spare civ at the top rather than scattering
// odd teams through the middle. Seat 0 is the person at the keyboard, so a
// human always leads the first team.
function teamAssignment(players, rule) {
  const teams = teamCount(players, rule);
  if (!teams) return [];
  // CPL Premier League Season 6, in playing order without caster slots.
  if (rule === "cpl4v4") return [0, 1, 1, 0, 1, 0, 0, 1];
  const smallest = Math.floor(players / teams);
  const larger = players % teams;
  const assignment = [];
  for (let team = 0; team < teams; team++)
    for (let seat = smallest + (team < larger ? 1 : 0); seat > 0; seat--)
      assignment.push(team);
  return assignment;
}
function teamSizes(players, rule) {
  const sizes = [];
  for (const team of teamAssignment(players, rule)) sizes[team] = (sizes[team] || 0) + 1;
  return sizes;
}
// "4v4", or "4v3v3" where the seats do not divide evenly — until there are so
// many teams that the list stops being readable and the shape is described
// instead: a hundred civilizations in pairs is "50 teams of 2".
function teamSplit(players, rule) {
  const sizes = teamSizes(players, rule);
  if (sizes.length <= 6) return sizes.join("v");
  const smallest = Math.min(...sizes), largest = Math.max(...sizes);
  return `${sizes.length} teams of ` +
    (smallest === largest ? smallest : `${smallest}–${largest}`);
}
// How a division is said inside a sentence rather than inside its own option.
function teamPhrase(players, rule) {
  const split = teamSplit(players, rule);
  if (split && rule === "cpl4v4") return "4v4 in CPL seat order";
  return !split || split.includes("teams") ? split : `${split} teams`;
}
// The world on screen and the staged world both arrive as an assignment, which
// is read back here as the rule that would produce it.
function teamRuleFromArray(teams) {
  if (!Array.isArray(teams)) return "ffa";
  if (teams.length === 8 && teamAssignment(8, "cpl4v4").every((team, i) => teams[i] === team))
    return "cpl4v4";
  const distinct = new Set(teams.filter(team => team !== null && team !== undefined));
  if (distinct.size < 2) return "ffa";
  const count = String(distinct.size);
  return teamRules().includes(count) ? count : "pairs";
}
// Which splits this world size can actually seat, said in the option itself:
// "2 teams · 4v4" is the whole answer, and a split this size cannot seat is
// disabled where it can be seen rather than quietly dropped from the list.
function syncTeams() {
  const select = document.getElementById("teams");
  const size = document.getElementById("np");
  if (!select || !size) return;
  // A battlefield id in the size control means two seats, not a seat count.
  const players = battlefieldSize(size.value) ? 2 : +size.value;
  for (const option of select.options) {
    if (!teamRules().includes(option.value)) continue;
    const name = option.value === "cpl4v4" ? "CPL seat order"
      : option.value === "pairs" ? "Pairs" : `${option.value} teams`;
    const split = teamSplit(players, option.value);
    option.disabled = !split;
    option.textContent = split ? `${name} · ${split}` : name;
  }
  // A size that cannot seat the chosen split leaves the lobby free-for-all
  // rather than starting a game with a division nobody asked for.
  if (select.selectedOptions[0]?.disabled) select.value = "ffa";
}

// Any map can be laid out on any shape, with one exception the engine makes
// too (`MapScript::shape_built`): the zones of Portals are all alike, so True
// Start Earth, with a homeland for each civilization, is not cut into them.
function syncEarthShape() {
  const type = document.getElementById("maptype");
  const shape = document.getElementById("mapshape");
  if (!type || !shape) return;
  const portals = [...shape.options].find(option => option.value === "portals");
  if (!portals) return;
  portals.disabled = type.value === "true_start_earth";
  if (portals.disabled && shape.value === "portals") shape.value = "planet";
}

// The saves this server is holding. A build without the save endpoints simply
// does not show the group, rather than showing one that cannot work.
let savesKnown = null;
async function refreshSaves() {
  // A world of Doctor Strange's Civ 6 is a map with no lobby to list saves
  // in, and it was reading every save again on each turn it was shown.
  if (document.documentElement.classList.contains("strange-pane")) return;
  const group = document.getElementById("saves-group");
  const browsingSaves = () => !SPEC || readSetting("humanplayers") === "single";
  if (!group || !browsingSaves()) { if (group) group.style.display = "none"; return; }
  let saves;
  try { saves = (await fetchJSON("/saves", {}, 4000)).saves; }
  catch (error) { group.style.display = "none"; savesKnown = null; return; }
  if (!Array.isArray(saves)) { group.style.display = "none"; return; }
  savesKnown = saves;
  // A returning player must be able to load before creating a replacement
  // world. Recheck the selection after the request in case they went back
  // to watching while the list was loading.
  if (!browsingSaves()) { group.style.display = "none"; return; }
  group.style.display = "block";
  document.getElementById("saves-count").textContent = saves.length ? ` ${saves.length}` : "";
  document.getElementById("saves-list").innerHTML = saves.length
    ? saves.map(save =>
        `<div class="save-entry"><div><b>${escapeAttr(save.name)}</b><br>` +
        `<span>Turn ${save.turn}${save.civ ? ` · ${escapeAttr(save.civ)}` : ""}` +
        `${save.difficulty ? ` · ${titleCase(save.difficulty)}` : ""}</span></div>` +
        `<button title="${escapeAttr(`Load saved game ${save.name} (Turn ${save.turn})`)}" onclick='loadSave(${JSON.stringify(save.name)})'>Load</button></div>`).join("")
    : `<div class="empty-state">No saves yet. In a game you play, each turn you end is saved here by itself.</div>`;
}
async function loadSave(name) {
  try {
    sel = null; selCity = null;
    const next = await fetchJSON("/load", {method: "POST",
      headers: {"Content-Type": "application/json"},
      body: JSON.stringify({name})});
    if (next.error) throw new Error(next.error);
    // An earlier turn of this same world: the journeys and sleepers are the later one's.
    if (state && next.seed === state.seed && next.turn !== state.turn) unitOrders.clear();
    render(next);
  } catch (error) {
    showNewSimulationError(error, "load that save");
  }
}
async function writeSave() {
  const box = document.getElementById("savename");
  const name = (box.value || "").trim() || `turn-${state ? state.turn : 0}`;
  try {
    const done = await fetchJSON("/save", {method: "POST",
      headers: {"Content-Type": "application/json"},
      body: JSON.stringify({name})});
    if (done.error) throw new Error(done.error);
    box.value = "";
    await refreshSaves();
  } catch (error) {
    showNewSimulationError(error, "write that save");
  }
}

// Start a real game of Civilization VI on the computer serving this page.
//
// Nothing about the world-handoff path applies: no CIVVIS world is built, this
// server is not replaced, and the page keeps showing whatever it was showing.
// What is started is another application, and it takes about three minutes to
// reach its first turn — so the reply is a receipt and the status line above
// the button is where the run is then followed.
async function startCiv6Game() {
  const button = document.getElementById("restart-sim");
  const host = document.getElementById("civ6-host");
  if (button) button.disabled = true;
  if (host) host.textContent = "Starting Civilization VI…";
  try {
    const reply = await fetchJSON("/civ6/start", {method: "POST",
      headers: {"Content-Type": "application/json"},
      body: JSON.stringify(selectedSimulationSettings())}, 30000);
    if (reply.error) throw new Error(reply.error);
    if (host) host.textContent =
      `Started ${reply.started.tag} · the game takes a few minutes to come up`;
  } catch (error) {
    showNewSimulationError(error, "start Civilization VI");
  } finally {
    if (button) button.disabled = false;
    refreshCiv6Status();
  }
}
async function startNewSimulation(restartSource = "manual") {
  if (newSimulationBusy) return;
  if (readSetting("humanplayers") === "civ6") { startCiv6Game(); return; }
  if (TURN_SEEK.step) endTurnSeek();
  cancelFinaleCountdown();
  // A pause carries over to the world that replaces a running one. A pause
  // on a finished result was put there to hold the result, which is what
  // Pause on the result card asks for, so the next game opens playing.
  const wasPaused = specPaused && !gameFinished(state);
  const payload = {...newSimulationPayload(), paused: wasPaused};
  const supervised = !!(state && state.supervised) && payload.spectate;
  const handoff = {
    requestedAt: Date.now(), paused: wasPaused, targetSeed: payload.seed,
    supervised, reusePage: supervised,
    finishedInstance: state?.server_instance ?? null,
    finishedSeed: state?.seed ?? null,
    summary: selectedSimulationSummary(payload),
  };
  setNewSimulationBusy(true);
  showWorldTransition(handoff);
  try {
    // A change event stages settings immediately. Let every already-issued
    // settings write finish before the process handoff so none can arrive late
    // and accidentally queue itself on the successor as *its* next game.
    await settingsStageChain.catch(() => {});
    setWorldTransitionStage("Starting the selected world");
    // The supervisor owns the AI exhibition — each simulation is a fresh
    // process on freshly built code. A single-player game is not part of that
    // cycle: it takes over this process in place, so sitting down to play
    // starts immediately instead of waiting out a process handoff.
    sel = null; selCity = null;
    clearTimeout(specTimer);
    if (supervised) {
      // Use the identity captured before the settings write above. The port
      // may belong to a successor by the time this POST runs; that server must
      // reject a request created for the world it replaced.
      const finishedInstance = handoff.finishedInstance;
      const finishedSeed = handoff.finishedSeed;
      const requested = await fetchJSON("/supervisor-new", { method: "POST",
        headers: {"Content-Type": "application/json"},
        body: JSON.stringify({...payload, mode: "restart",
          restart_source: restartSource, replace_world: {
          server_instance: finishedInstance, seed: finishedSeed,
        }}) });
      if (requested.error) throw new Error(requested.error);
      const respawn = document.getElementById("respawn");
      if (respawn) respawn.textContent = "restarting sim on existing code";
      setWorldTransitionStage("Restart accepted · changing worlds");
      waitForSupervisedSuccessor(finishedInstance, finishedSeed);
      return;
    }

    specPaused = wasPaused;
    updateSpecPauseButtons();
    const next = await fetchJSON("/new", { method: "POST",
      headers: {"Content-Type": "application/json"},
      body: JSON.stringify(payload) });
    if (next.error) throw new Error(next.error);
    // Another ruleset's costs come before the picture: nothing would draw them
    // again until a person ends the first turn. The same ruleset's can follow.
    if (next.base_ruleset !== state?.base_ruleset) await adoptWorldRules(next);
    render(next);
    setPace({paused: wasPaused});
    reportSpecStatus();
    scheduleSpec(state);
    setNewSimulationBusy(false);
  } catch (error) {
    cancelSupervisedSuccessorWatch();
    clearWorldTransition();
    specPaused = wasPaused;
    updateSpecPauseButtons();
    reportSpecStatus();
    scheduleSpec(state);
    setNewSimulationBusy(false);
    showNewSimulationError(error);
  }
}
// Keep the world that just ended instead of taking the next one. Looking
// around uses the next-victory rule but holds the world on its final frame;
// the two play choices resume immediately and either stop for the next
// distinct victory or suppress every later result.
//
// This has to outrun nothing, but it does have to *stop* things: the countdown
// on screen, the successor watcher armed when the result appeared, and — on the
// exhibition — the supervisor's own cooldown, which reads the cleared winner
// out of `/state` and stands down.
let playOnBusy = false;
async function playOnPastVictory(mode, paused) {
  if (playOnBusy) return;
  playOnBusy = true;
  const buttons = [...document.querySelectorAll(".winner-playon, #finale-new-game, #finale-pause")];
  for (const button of buttons) button.disabled = true;
  cancelSupervisedSuccessorWatch();
  cancelFinaleCountdown();
  try {
    const next = await fetchJSON("/play-on", {method: "POST",
      headers: {"Content-Type": "application/json"}, body: JSON.stringify({mode, paused})});
    if (next.error) throw new Error(next.error);
    render(next);
    scheduleSpec(state);
  } catch (error) {
    showNewSimulationError(error, "play on");
    // The world is being retired after all, so put the watcher back or a
    // supervised page would sit on a dead result until somebody reloads it.
    if (state && state.supervised && SPEC)
      waitForSupervisedSuccessor(state.server_instance, state.seed);
  } finally {
    playOnBusy = false;
    for (const button of buttons) button.disabled = false;
  }
}
document.getElementById("restart-sim").onclick = startNewSimulation;
document.getElementById("setup-start").onclick = startNewSimulation;
// 2P Pangaea New Game and 6P Continents New Game (operator 2026-11-27: "these
// function the same as the new game except set the player count and map as
// well to the claimed settings"): World size and Map are set on Game Setup,
// as a person picking them would (each select's own listener re-fits what
// follows from it, and the panel stages them), and the game is started as
// Start new game starts it, with every other setting as it stands.
// A button that names a shape sets World shape too: a mirror world is a
// globe, and the lobby should say so before the engine does. One that names
// none leaves the shape alone.
function startPresetGame(players, map, shape) {
  if (newSimulationBusy) return;
  // A shape only a set world is built on does not outlive it. After a
  // Tetrahedron, a Möbius Strip or Portals, a button that names no shape means a
  // planet again, not its own map laid out on what the last game left
  // selected.
  if (!shape && ["tetrahedron", "mobius", "portals"].includes(document.getElementById("mapshape")?.value)) shape = "planet";
  for (const [id, value] of [["np", String(players)], ["mapshape", shape], ["maptype", map]]) {
    const select = document.getElementById(id);
    if (!select || ![...select.options].some(option => option.value === value)) continue;
    if (select.value === value) continue;
    select.value = value;
    select.dispatchEvent(new Event("change", {bubbles: true}));
  }
  startNewSimulation();
}
for (const button of document.querySelectorAll("#preset-games [data-preset-players]"))
  button.onclick = () => startPresetGame(Number(button.dataset.presetPlayers), button.dataset.presetMap, button.dataset.presetShape);
// The league's 4v4 lobby (docs/COMPETITIVE.md): each setting the league fixes
// that this panel has, and a map drawn from those of its pool the engine
// draws. With no named seats, the world seed drafts all eight leaders.
// A person who selected a leader keeps that choice.
const LEAGUE_MAPS = ["lakes", "pangaea", "rich_highlands", "continents_islands", "east_west", "primordial", "rich_riverlands", "seven_seas", "tilted_axis"];
const LEAGUE_LOBBY = {
  np: "8", gamespeed: "online", startera: "ancient", teams: "cpl4v4", leaderselection: "automatic",
  leaderpool: "civ6", futureera: "classic", mappoles: "poles",
  startposition: "balanced", worldage: "new", disasters: "0", barbarians: "off",
  baseruleset: "cpl_practice",
  difficulty: "fair4",
  mercyrule: "", requiredvictories: "1",
};
function startLeagueGame() {
  if (newSimulationBusy) return;
  // Both lists arrive with the rules. Starting earlier would silently use
  // the previous difficulty or omit the league overlay.
  for (const id of ["baseruleset", "difficulty"]) {
    const options = document.getElementById(id).options;
    if (![...options].some(option => option.value === LEAGUE_LOBBY[id] && !option.disabled))
      return showNewSimulationError(new Error("League practice needs the CPL rules and no-bonus options"), "start game");
  }
  if (tacticsMode()) {
    document.getElementById("gamemode").value = "civ";
    syncSetupMode();
  }
  document.getElementById("mapseed").value = "";
  for (const [id, value] of Object.entries(LEAGUE_LOBBY)) {
    const select = document.getElementById(id);
    if (select && [...select.options].some(option => option.value === value)) select.value = value;
    // The size decides which team splits there are to choose from.
    if (id === "np") syncTeams();
  }
  for (const track of VICTORY_TRACKS) document.getElementById(`victory-${track.id}`).checked = true;
  syncRequiredVictoriesCap();
  syncModSummary();
  syncLeaderPool();
  syncCustomLeaderSelection();
  startPresetGame(8, LEAGUE_MAPS[Math.floor(Math.random() * LEAGUE_MAPS.length)], "flat");
}
document.getElementById("league-game").onclick = startLeagueGame;
document.getElementById("mapseed-replay").onclick = replayShownWorldSeed;
document.getElementById("newgame-options").addEventListener("change", stageSelectedSimulationSettings);

// ---- A city's glow is drawn once, not on every frame
//
// On the globe a major city's badge glows in its owner's colour. That glow
// was a canvas shadow (`shadowBlur` 7) left on across `drawCityIcon`, so each
// of the icon's four to six fills and strokes cast its own Gaussian blur,
// for every major city, on every frame the map was drawn: some two hundred
// blurs a frame on a forty-city world, at sixty frames a second while the
// globe turns. The page's own thread barely notices (a blur is one call),
// but the GPU process rasterises every one, and they were nearly all of what
// the map's 2D ink cost it: on the exhibition at turn ~70 (M4 Air, headless
// Chrome, 1 turn/s), leaving the city icons out took the GPU process from
// 770 to 440 ms of CPU a second, the globe alone being ~410 (measured
// 2026-11-28, PR #6124). The GPU process presents the frames, so that was
// the time the globe dropped to 30-40 frames a second in a late game.
//
// The glow is the same picture for every city of one owner at one size, so
// it is drawn once into a small sprite (shadows only: the icon is drawn far
// off the sprite and its shadow offset back onto it) and stamped under the
// icon, which is still drawn crisp, as vectors, without a shadow. What is
// lost is only the faint tint the gate and the pennant cast over the icon's
// own skyline, a fraction of a pixel in a ten-pixel badge.
//
// `shadowBlur` and `shadowOffsetX` are in device pixels whatever the
// transform, so the sprite is made at the context's own device scale and the
// blur stays the 7 device pixels it always was. Sizes are bucketed to half a
// device pixel (the glow is a blur; half a pixel of it is invisible) and the
// cache keeps the most recent `CITY_GLOW_SPRITE_LIMIT`, a few KB each.
const CITY_GLOW_BLUR = 7;
const CITY_GLOW_SPRITE_LIMIT = 48;
const cityGlowSprites = new Map();
function cityGlowSprite(scale, radius, color, outline, capital) {
  const step = Math.max(.5, Math.round(radius * scale * 2) / 2);
  const key = `${scale}|${step}|${color}|${outline}|${capital ? 1 : 0}`;
  let sprite = cityGlowSprites.get(key);
  if (sprite) {
    cityGlowSprites.delete(key);              // most recently used goes last
  } else {
    // A blur of 7 is a Gaussian of sigma 3.5, gone by about three sigmas; the
    // capital's pennant stands r * 1.04 above the badge's centre.
    const half = Math.ceil(step * 1.1 + CITY_GLOW_BLUR * 2);
    sprite = document.createElement("canvas");
    sprite.width = sprite.height = half * 2;
    const g = sprite.getContext("2d");
    const away = sprite.width * 2;
    g.setTransform(scale, 0, 0, scale, 0, 0);
    g.shadowColor = color;
    g.shadowBlur = CITY_GLOW_BLUR;
    g.shadowOffsetX = away;
    drawCityIcon(g, (half - away) / scale, half / scale, step / scale, color, outline,
                 false, capital);
    if (cityGlowSprites.size >= CITY_GLOW_SPRITE_LIMIT)
      cityGlowSprites.delete(cityGlowSprites.keys().next().value);
  }
  cityGlowSprites.set(key, sprite);
  return {sprite, step};
}
function drawCityIconGlow(context, x, y, radius, color, outline, capital) {
  const m = context.getTransform();
  const scale = Math.hypot(m.a, m.b) || 1;
  const r = Math.max(.75, radius);            // drawCityIcon's own floor
  const {sprite, step} = cityGlowSprite(scale, r, color, outline, capital);
  // Drawn in the context's units: the sprite's half-width, in device pixels,
  // stretched by however far this radius is from its bucket.
  const half = sprite.width / 2 * (r * scale / step) / scale;
  context.drawImage(sprite, x - half, y - half, half * 2, half * 2);
}

// ---- A health figure too small to read is not drawn
//
// A damaged unit's bar carries its hit points as a stroked number sized to
// the bar, and the bar is sized to the counter. At the exhibition's own zoom
// that number came out at 0.3 to 2.7 CSS pixels (median 1.1, measured over
// 6,000 draws on the exhibition's globe, 2026-11-28): a smudge on the bar, not
// a figure. It was still the costliest thing a counter drew: `strokeText` is
// not glyph-cached, and the health renderer was 6% of the page's thread
// while the globe turned. The bar alone says how hurt a unit is; the figure
// comes back as soon as the map is close enough for it to be read.
const HEALTH_FIGURE_MIN_DEVICE_PX = 6;
function healthFigureLegible(context, size, scale = canvasScale(context)) {
  return size * scale >= HEALTH_FIGURE_MIN_DEVICE_PX;
}
// A bar grows with the map, and the browser makes a font for every size it is asked for:
// a zoom asked for some hundred that nothing would use again, and as it keeps fifty to a
// canvas the plates' own went with them. So the letters keep to one size and the canvas
// grows them, round the point they are written at. The caller restores it.
const HEALTH_FIGURE_FONT = '900 10px "Arial Narrow",Inter,sans-serif';
function inOneFont(context, font, size, x, y) {
  const grown = size / parseFloat(font.slice(font.indexOf(" ")));
  context.save();
  context.translate(x * (1 - grown), y * (1 - grown)); context.scale(grown, grown);
  context.font = font;
  return grown;
}
// How many device pixels one unit of a canvas is. Each answer is an object of
// the browser's own, about a kilobyte that stays until the browser next clears
// up, so a painter that has just set the scale itself hands it on instead: the
// globe and the minimap paint at `DPR` (docs/VIEWER_SMOOTHNESS.md, 2026-12-24).
function canvasScale(context) {
  const m = context.getTransform();
  return Math.hypot(m.a, m.b);
}

// ---- The stage is measured a few times a second, not eighteen times a frame
//
// `observedFrameRect` (the stage an automatic frame fits the world into) asks
// the page where the map canvas and the live controls are, two
// `getBoundingClientRect`s, and every sky helper that turns a stop into a zoom
// asks it again: about eighteen times in each frame of a turning globe, 900
// layout reads a second. Worse, the first of them each frame lands after the
// page's CSS animations (the turn gauge, the panels' glows) have dirtied its
// style, so it forces a whole style recalculation and layout in the middle
// of the frame, which the browser then does again at its end: one forced
// layout on every frame, ~0.6 ms each on an M4 and four times that on a
// slow laptop (measured with a Chrome trace, 2026-11-28, PR #6124).
//
// The answer only moves when the map area does or the live controls come and
// go, so it is kept while the map's size and insets and the controls' `hidden`
// are the ones it was measured against, and for at most
// `OBSERVED_FRAME_KEEP_MS` in any case. A page that puts its own stage in
// (Edge of Tomorrow, app_debugger.js) replaces this along with the original.
const OBSERVED_FRAME_KEEP_MS = 250;
{
  const measure = observedFrameRect;
  let kept = null;
  observedFrameRect = function () {
    const at = `${MAPW}|${MAPH}|${mapAreaInsets.left}|${mapAreaInsets.top}|` +
      `${mapAreaInsets.right}|${mapAreaInsets.bottom}|` +
      `${document.getElementById("livepause")?.hidden}`;
    const now = performance.now();
    if (kept?.at !== at || now - kept.when > OBSERVED_FRAME_KEEP_MS)
      kept = {at, when:now, rect:measure()};
    return {...kept.rect};
  };
}

// ---- A fitted map does not follow every pixel the standings move
//
// The fitted map area stands against the standings at the top, and the
// standings' height moves with their contents: 223, 219, 213, 211, 213 px
// over one exhibition world as rows and the turn plate refit. Every move
// resized both map canvases (the 2D ink and the GPU globe), which clears and
// reallocates them and repaints the whole map: a 70-100 ms task at a Retina
// window's 1916x1058 backing store, and the globe jumping a few pixels,
// about once every six seconds of a Max-speed game (measured 2026-11-28,
// PR #6124). So within one world and one window size, the top edge follows
// the standings down at once but not back up by a few pixels: a strip of up
// to `MAP_AREA_TOP_SLACK` px of the dark page shows between them instead.
// A new world, a resize, a hand-set area, or a bigger change fits afresh.
// The camera composes against the standings' own box (`uncoveredMapBox`),
// so where the world is framed does not move with this.
//
// Nor does the edge follow the standings down by a pixel or two: up to
// `MAP_AREA_TOP_OVERLAP` px of the map's top runs under the standings
// (z-index 7 over the map's 1) instead. On a first visit the turn plate
// refits a pixel taller on the world's second paint, and resizing the GPU
// globe's canvas makes the page wait until the graphics process has drawn
// the first world: 0.7-5 s of a 4 GB laptop's boot spent waiting for one
// pixel (measured 2026-12-08).
const MAP_AREA_TOP_SLACK = 24;
const MAP_AREA_TOP_OVERLAP = 4;
{
  const wanted = wantedMapAreaInsets;
  let held = null;
  wantedMapAreaInsets = function () {
    const insets = wanted();
    if (!MAP_AREA.auto) { held = null; return insets; }
    const {width, height} = mapAreaSize();
    const world = state?.seed ?? null;
    if (held && held.world === world && held.width === width && held.height === height &&
        insets.top <= held.top + MAP_AREA_TOP_OVERLAP &&
        insets.top >= held.top - MAP_AREA_TOP_SLACK)
      return {...insets, top:held.top};
    held = {world, width, height, top:insets.top};
    return insets;
  };
}

// ---- The text fitter asks each panel only for the rules that can be in it
//
// Every patch of a fitted panel (the standings, the tracker, the deck) runs
// `fitResponsiveType`, and that asked the panel for every one of the fifty-odd
// rules' selectors: `root.querySelectorAll` fifty times over its subtree,
// once per changed panel, ten times a second while a world plays seat by
// seat. Most rules are written for one panel by its id (`#playerhud …`,
// `#side …`), and an element they select must stand inside that element, so
// in any other panel the query can only come back empty. It was nearly half
// of the fitter's time (measured on civvis.ai at a slow laptop's speed,
// 2026-11-29, PR #6139). A rule all of whose selectors start at an id
// whose element is neither the panel, inside it, nor around it is skipped
// for that panel; anything else (a rule by class, an id not on the page, a
// selector list with a comma inside parentheses) is asked exactly as before.
{
  const anchors = new Map();
  const ruleAnchors = rule => {
    if (!anchors.has(rule)) {
      const selector = rule.selector;
      const parts = /\([^)]*,/.test(selector) ? [null]
        : selector.split(",").map(part => /^\s*#([\w-]+)(?=$|[\s>+~.:[])/.exec(part)?.[1] ?? null);
      anchors.set(rule, parts.every(Boolean) ? parts : null);
    }
    return anchors.get(rule);
  };
  const elsewhere = (root, id) => {
    const anchor = document.getElementById(id);
    return !!anchor && anchor !== root && !root.contains(anchor) && !anchor.contains(root);
  };
  responsiveTextTargets = function (root) {
    const targets = new Map();
    for (const rule of RESPONSIVE_TEXT_RULES) {
      const ids = ruleAnchors(rule);
      if (ids && ids.every(id => elsewhere(root, id))) continue;
      if (root.matches?.(rule.selector)) targets.set(root, rule);
      for (const element of root.querySelectorAll(rule.selector)) targets.set(element, rule);
    }
    return targets;
  };
}

// ---- Text in a shut section is fitted when the section opens, not while it is shut
//
// The deck stands beside the map with every section shut, and a world playing
// itself still writes into them: the research line, the war log and the
// strategy plan every turn, and five rows of simulation figures four times a
// second in a settings group two sections deep. Each of those writes ran the
// text fitter on the deck, and the fitter measured every run it found there,
// shut or not. A browser keeps no layout for the body of a shut <details>
// (Chromium holds it under `content-visibility: hidden`), so each measurement
// made it style that body and lay it out there and then, for text nobody
// could see. On a 4 GB Windows-on-ARM laptop watching civvis.ai (2026-12-06)
// the fitter took 135 ms of each second of the page's thread; with the
// figures unwritten and the shut bodies unmeasured, 48 ms.
//
// A run in the body of a shut <details> is not one of a panel's targets. The
// first <summary> of a shut section is not its body: it shows, and is fitted
// as before. When a section opens, the panel it stands in is fitted from
// nothing in the same task, before the browser paints the opened body, so
// nothing is seen at a size the fitter did not give it. The simulation
// figures are not written while a shut section holds them, as the rest of
// their group already was not, and both are written the moment it opens
// rather than on the next frame the map draws.
{
  const unseen = element => {
    for (let node = element, parent; (parent = node.parentElement); node = parent) {
      if (parent.localName !== "details" || parent.open) continue;
      let summary = parent.firstElementChild;
      while (summary && summary.localName !== "summary") summary = summary.nextElementSibling;
      if (node !== summary) return true;
    }
    return false;
  };
  const every = responsiveTextTargets;
  responsiveTextTargets = function (root) {
    const targets = every(root);
    for (const element of [...targets.keys()]) if (unseen(element)) targets.delete(element);
    return targets;
  };
  const figures = () => document.getElementById("performance-simulation-value");
  const written = updateSimulationStatsDisplay;
  updateSimulationStatsDisplay = function (now) {
    const row = figures();
    if (row && unseen(row)) return;
    written(now);
  };
  if (typeof MutationObserver === "function")
    new MutationObserver(records => {
      const opened = records.map(record => record.target)
        .filter(target => target.localName === "details" && target.open);
      if (!opened.length) return;
      const row = figures();
      if (row && !unseen(row) && opened.some(section => section.contains(row)))
        updatePerformanceStatsDisplay(performance.now(), true);
      const panels = new Set(opened.map(section => section.closest(RESPONSIVE_TYPE_ROOT_SELECTOR)));
      panels.delete(null);
      for (const panel of panels) scheduleResponsiveType(panel);
      if (panels.size) flushResponsiveType();
    }).observe(document.documentElement, {subtree:true, attributes:true, attributeFilter:["open"]});
}

// ---- The standings' identity bias is read once per band, not once per frame
//
// `syncPlayerHudColumns` runs on every patch of the standings and began by
// reading `--hud-identity-bias` off the panel's computed style. A computed
// read right after the patch makes the browser lay the page out there and
// then, a few writes later, again for the tracker (`fitVictoryTracker`): one
// whole layout per seat frame for a number that only three rules in
// index.html set: 1 on `#playerhud`, 1.3 from 2200px wide, 1.25 in the roomy
// band. It is read again whenever the panel's band, its classes or that
// media query changes, and kept otherwise.
{
  const read = playerHudColumnBias;
  const wide = typeof matchMedia === "function" ? matchMedia("(min-width: 2200px)") : null;
  let kept = null;
  playerHudColumnBias = function (hud) {
    const at = `${hud.dataset.typeSize}|${hud.className}|${wide?.matches}`;
    if (kept?.hud !== hud || kept.at !== at) kept = {hud, at, bias:read(hud)};
    return kept.bias;
  };
}

// ---- A movement tail reuses its colours' gradient instead of making two a frame
//
// Each walked route on the globe is stroked twice (the owner's trim, then its
// colour) on a head-to-tail alpha ramp, and the ramp was a new
// `createLinearGradient` per stroke because its two ends are the route's ends
// on screen, which move every frame the globe turns: some two hundred
// gradients a frame on a busy world. Making them, not drawing with them, was
// what cost: on a slow laptop's speed (the M4's efficiency cores) with the
// game paused and the globe turning, leaving the tails out freed 53 ms of the
// page's thread a second, drawing them solid 42, and reusing gradients 30
// (measured 2026-11-29, PR #6144).
//
// Trace the path at screen coordinates first. Canvas keeps that path in
// place when the transform changes for the stroke. A unit gradient along x
// then covers the route from its oldest point to its newest. Divide the
// widths and dashes by the length the transform multiplies back.
{
  const stroke = strokePlanetTailRoute;
  const ramps = new Map();
  const ramp = hex => {
    let gradient = ramps.get(hex);
    if (!gradient) {
      gradient = cx.createLinearGradient(0, 0, 1, 0);
      gradient.addColorStop(0, `${hex}66`);
      gradient.addColorStop(1, `${hex}e6`);
      ramps.set(hex, gradient);
    }
    return gradient;
  };
  strokePlanetTailRoute = function (points, color, trim, alpha, future = false, tip = true) {
    if (points.length < 2 || alpha <= 0) return;
    const start = future ? points.at(-1) : points[0], end = future ? points[0] : points.at(-1);
    const dx = end.x - start.x, dy = end.y - start.y, length2 = dx * dx + dy * dy;
    if (!(length2 > 1e-6) || ramps.size > 256) return stroke(points, color, trim, alpha, future, tip);
    cx.save();
    cx.beginPath();
    traceUnitRoute(cx, points, 1, future, tip);
    cx.transform(dx, dy, -dy, dx, start.x, start.y);
    strokeRouteInk(ramp(color), ramp(trim), alpha, 1 / Math.sqrt(length2), future);
    cx.restore();
  };
}

// ---- The turn gauge steps when turns come faster than it can glide
//
// The tracker's gold bar glides to each new turn (`transition: --rise .45s`
// in index.html). `--rise` is a registered custom property that every part
// of the gauge inherits and its clip paths and head line are computed from,
// so while it glides the gauge is restyled, laid out and repainted on every
// frame. At Max speed turns come every 200-400 ms, the glide never finishes
// and that is every frame of the game: turning the transition off freed
// ~100 ms of the page's thread a second at a slow laptop's speed (measured
// 2026-11-29, PR #6144). A turn is 1/250 of the bar, a pixel or two, so
// while turns arrive faster than the glide takes (`turns-quick` on the page)
// the bar steps; it glides again as soon as they slow down.
const TURN_GAUGE_GLIDE_MS = 450;
{
  const draw = render;
  let lastTurn = null, lastTurnAt = -Infinity;
  render = function (st, ...rest) {
    if (st && st.turn !== undefined && st.turn !== lastTurn) {
      const now = performance.now();
      document.documentElement.classList.toggle("turns-quick",
        now - lastTurnAt < TURN_GAUGE_GLIDE_MS * 1.5);
      lastTurn = st.turn;
      lastTurnAt = now;
    }
    return draw.call(this, st, ...rest);
  };
}

// ---- Two per-turn questions answered from what the turn already has
//
// Each painted frame asks which civilizations the map search may offer
// (`mapSearchKnownCivilizations`), and that built its own Set of every
// visible tile's key, the same Set `tileSight` already keeps for the frame's
// state; and the standings ask whether one of their pace menus is open
// (`hudFogHeldOpen`) by gathering every such menu on the page to compare
// with the focused element. On a slow laptop's speed both were among the
// larger pieces of a turn's paint (measured on the M4's efficiency cores,
// 2026-11-29, PR #6147). The same answers, from the frame's own Set and the
// focused element itself.
{
  const known = mapSearchKnownCivilizations;
  mapSearchKnownCivilizations = function (st) {
    if (!st?.map?.tiles || st !== state || (!st._sightFromTiles && !Array.isArray(st.visible))) return known(st);
    const visible = tileSight().visible;
    const owners = new Set();
    const noteOwner = owner => {
      if (owner !== null && owner !== undefined) owners.add(String(owner));
    };
    // Neighbouring tiles mostly share an owner, and that one is noted already.
    let noted = null;
    for (const {owner} of st.map.tiles) if (owner !== noted) noteOwner(noted = owner);
    for (const city of st.cities || []) noteOwner(city.owner);
    for (const unit of st.units || []) if (visible.has(key(unit.pos))) noteOwner(unit.owner);
    return (st.players || []).filter(player =>
      player && !player.is_barbarian && player.civ && owners.has(String(player.id))
    );
  };
}
hudFogHeldOpen = function () {
  return !!document.activeElement?.matches?.("[data-hud-fog]");
};

// ---- A road's last priced estimate holds for a few turns
//
// The tracker stands the road somebody is estimated to finish first on top,
// and a road must be clearly sooner to pass the one above it
// (`rankVictoryTracksBySoonest`, operator 2026-11-09). But a road the
// planner prices on one turn and not the next counted as unknown on the
// second, and an unknown road gives way to every priced one: on the
// exhibition Score went from third to last and back on turns 81, 82, 84 and
// 85, the whole column jumping 68px each time (watched 2026-11-29, PR
// #6151). A road that was priced keeps its last estimate, less the turns
// since, for `VICTORY_ESTIMATE_HOLD_TURNS`; one unpriced for longer goes back
// to unknown as before, and a road newly priced moves up at once as before.
// Only the ranking reads this (`victoryRoadTurns`).
const VICTORY_ESTIMATE_HOLD_TURNS = 3;
{
  const estimate = victoryRoadTurns;
  const held = new Map();
  let world = null;
  victoryRoadTurns = function (player, road) {
    const turns = estimate(player, road);
    if (state?.seed !== world) { world = state?.seed; held.clear(); }
    const at = `${player?.id}|${road}`, turn = state?.turn ?? 0;
    if (Number.isFinite(turns)) {
      held.set(at, {turns, turn});
      return turns;
    }
    const last = held.get(at);
    const since = last ? turn - last.turn : Infinity;
    if (since >= 0 && since <= VICTORY_ESTIMATE_HOLD_TURNS) return Math.max(0, last.turns - since);
    held.delete(at);
    return turns;
  };
}

// ---- The exhibition's stage appears once its first world is in place
//
// index.html holds the exhibition's stage unseen (`exhibition-boot`, PR
// #6139) so that its first world does not arrive as a jump. `render` marks
// the first world with `seat-known` before it draws it; the stage is shown in
// the frame after, once the standings, the tracker and the map area have taken
// the sizes that world gives them. The next turn waits for that (`stageHeld`,
// `specFrame`): until 2026-12-31 the stage took two frames, the turn was drawn
// in them, and a slow computer kept its first world unseen for a quarter of a
// second (docs/VIEWER_SMOOTHNESS.md).
// A page whose world never comes shows its stage anyway after
// `STAGE_REVEAL_FALLBACK_MS`, so nothing in it (an error, a notice) is
// kept out of sight.
const STAGE_REVEAL_FALLBACK_MS = 8000;
{
  const page = document.documentElement;
  if (page.classList.contains("exhibition-boot") && !page.classList.contains("stage-settled")) {
    let watching = null, fallback = 0;
    stageHeld = true;
    const settle = () => {
      stageHeld = false;
      page.classList.add("stage-settled");
      watching?.disconnect();
      clearTimeout(fallback);
    };
    const settleSoon = () => requestAnimationFrame(settle);
    fallback = setTimeout(settle, STAGE_REVEAL_FALLBACK_MS);
    if (page.classList.contains("seat-known")) settleSoon();
    else if (typeof MutationObserver === "function") {
      watching = new MutationObserver(() => {
        if (!page.classList.contains("seat-known")) return;
        watching.disconnect();
        settleSoon();
      });
      watching.observe(page, {attributes:true, attributeFilter:["class"]});
    }
  }
}

// ---- A finished move is let go of, drawn or not
//
// A unit's move (`anim.moves`) was let go of on the flat board only when the
// board drew the unit that made it (`drawScene`). The move of a unit that
// then died, or walked out of sight, stayed for the rest of the world, and
// while one stayed the map counted itself as moving (`animTick`) and drew
// itself again as often as it could, for ever. By the end of a game hundreds
// had piled up, so every map at rest drew itself about twenty times a second
// for nothing, and every drawing (about 2,000 saves, 1,400 paths and 13,000
// fills and strokes on a late-game board) left Blink's heap garbage it
// collects late:
// Doctor Strange's two boxes took a tab on the 8 GB budget from 1.6 GB to
// 2.1-2.2 GB within a minute of the end of a game (measured 2026-11-28, PR
// #6117). The globe already lets every effect go by its time, drawn or not
// (`retirePlanetEffects`); this is the same for the flat board's moves.
{
  const tick = animTick;
  animTick = function (now) {
    for (const [id, move] of anim.moves) if (walkIsOver(move, now)) anim.moves.delete(id);
    return tick(now);
  };
}

// Coalesce sprite-sheet onload repaints onto one animation frame instead of
// triggering up to four synchronous full-map + minimap renders during boot.
let assetRepaintFrame = 0;
let assetRepaintMini = false;
function scheduleAssetRepaint(withMini = false) {
  if (withMini) assetRepaintMini = true;
  if (typeof state === "undefined" || !state) return;
  if (typeof requestAnimationFrame !== "function") {
    const mini = assetRepaintMini;
    assetRepaintMini = false;
    draw();
    if (mini) drawMini();
    return;
  }
  if (assetRepaintFrame) return;
  assetRepaintFrame = requestAnimationFrame(() => {
    const mini = assetRepaintMini;
    assetRepaintFrame = 0;
    assetRepaintMini = false;
    if (typeof state === "undefined" || !state) return;
    draw();
    if (mini) drawMini();
  });
}

// Measure one unit glyph's 64x64 cell on first draw instead of reading back
// the whole 768x768 (2.36 MB) atlas synchronously at boot.
function measureCiv6UnitIconCell(type) {
  if (!CIV6_UNIT_ICON_ATLAS_READY) return CIV6_UNIT_ICON_FULL_CELL;
  const index = CIV6_UNIT_ICON_INDEX.get(type);
  if (index === undefined) return CIV6_UNIT_ICON_FULL_CELL;
  const cell = CIV6_UNIT_ICON_CELL;
  const ox = (index % CIV6_UNIT_ICON_COLUMNS) * cell;
  const oy = Math.floor(index / CIV6_UNIT_ICON_COLUMNS) * cell;
  const w = CIV6_UNIT_ICON_ATLAS.naturalWidth, h = CIV6_UNIT_ICON_ATLAS.naturalHeight;
  if (!w || !h || ox + cell > w || oy + cell > h) return CIV6_UNIT_ICON_FULL_CELL;
  const scratch = document.createElement("canvas");
  scratch.width = scratch.height = cell;
  const g = scratch.getContext("2d", {willReadFrequently: true});
  g.drawImage(CIV6_UNIT_ICON_ATLAS, ox, oy, cell, cell, 0, 0, cell, cell);
  let pixels;
  try { pixels = g.getImageData(0, 0, cell, cell).data; }
  catch { CIV6_UNIT_ICON_BOXES.set(type, CIV6_UNIT_ICON_FULL_CELL); return CIV6_UNIT_ICON_FULL_CELL; }
  finally { scratch.width = scratch.height = 0; }
  let x0 = cell, y0 = cell, x1 = -1, y1 = -1;
  for (let y = 0; y < cell; y++) {
    let at = y * cell * 4 + 3;
    for (let x = 0; x < cell; x++, at += 4) {
      if (pixels[at] < CIV6_UNIT_ICON_ALPHA_FLOOR) continue;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
  }
  const box = x1 < x0 || y1 < y0
    ? CIV6_UNIT_ICON_FULL_CELL
    : {x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1};
  CIV6_UNIT_ICON_BOXES.set(type, box);
  return box;
}

const PLANET_MINI_RGB_STYLES = new Map();
function planetMiniRgbStyle(packed) {
  let style = PLANET_MINI_RGB_STYLES.get(packed);
  if (!style) {
    style = `rgb(${packed >> 16 & 255},${packed >> 8 & 255},${packed & 255})`;
    PLANET_MINI_RGB_STYLES.set(packed, style);
  }
  return style;
}

// Per-root layout epoch + target-map cache for steady-turn text fitting:
// bumped/cleared whenever a root resizes, columns change, or childList
// mutates, so text-only turns skip querySelectorAll scans and responsiveFitBox
// forced layout reads when every element's text shape holds.
const responsiveTypeRootEpoch = new WeakMap();
function bumpResponsiveTypeEpoch(root) {
  if (root) responsiveTypeRootEpoch.set(root, (responsiveTypeRootEpoch.get(root) || 0) + 1);
}
const responsiveTextTargetsCache = new WeakMap();
function clearResponsiveTextTargetsCache(root) {
  if (root) responsiveTextTargetsCache.delete(root);
}
{
  const scanTargets = responsiveTextTargets;
  responsiveTextTargets = function (root) {
    const cached = responsiveTextTargetsCache.get(root);
    if (cached) {
      let live = true;
      for (const el of cached.keys()) { if (!el.isConnected) { live = false; break; } }
      if (live) return cached;
    }
    const fresh = scanTargets(root);
    if (root && typeof root === "object") responsiveTextTargetsCache.set(root, fresh);
    return fresh;
  };
}
// All that is not to be measured is known: the panels that wait are fitted.
responsiveTypeReady = true;
if (responsiveTypeRoots.size && !responsiveTypeFrame) responsiveTypeFrame = requestAnimationFrame(fitResponsiveType);

// Cache widestPlayerHudText span-probe widths per font-status, type size, and
// computed face/text signature so repeated handles, ratings, and Elo deltas do
// not append temporary DOM spans or force synchronous layout.
const HUD_TEXT_WIDTH_CACHE = new Map();
let hudTextWidthFontStatus = "";
function widestPlayerHudTextCached(cells, typeSize) {
  const fontStatus = typeof document !== "undefined" ? pageFontsStatus() : "";
  if (fontStatus !== hudTextWidthFontStatus) { HUD_TEXT_WIDTH_CACHE.clear(); hudTextWidthFontStatus = fontStatus; }
  const seen = new Set(), read = [];
  let widest = 0;
  for (const cell of cells) {
    const style = getComputedStyle(cell), fieldStyle = getComputedStyle(cell.parentElement);
    const inset = (parseFloat(fieldStyle.paddingLeft) || 0) + (parseFloat(fieldStyle.paddingRight) || 0) +
      (parseFloat(fieldStyle.borderLeftWidth) || 0) + (parseFloat(fieldStyle.borderRightWidth) || 0);
    const face = HUD_PROBE_FACE.map(name => style[name]), text = cell.textContent;
    const sig = `${typeSize}|${face.join("|")}|${inset}|${text}`;
    if (seen.has(sig)) continue;
    seen.add(sig);
    if (HUD_TEXT_WIDTH_CACHE.has(sig)) { widest = Math.max(widest, HUD_TEXT_WIDTH_CACHE.get(sig)); continue; }
    read.push({face, text, inset, sig});
  }
  if (!read.length) return widest;
  const probes = read.map(({face, text}) => {
    const probe = document.createElement("span");
    probe.style.cssText = "position:fixed; visibility:hidden; inset:auto; display:inline-block; width:max-content; min-width:max-content; max-width:none; overflow:visible; white-space:nowrap; pointer-events:none; line-height:1;";
    HUD_PROBE_FACE.forEach((name, at) => { probe.style[name] = face[at]; });
    probe.style.fontSize = `${typeSize}px`; probe.textContent = text;
    return probe;
  });
  document.body.append(...probes);
  probes.forEach((probe, at) => {
    const w = Math.ceil(probe.getBoundingClientRect().width + read[at].inset + 1);
    if (HUD_TEXT_WIDTH_CACHE.size >= 512) HUD_TEXT_WIDTH_CACHE.clear();
    HUD_TEXT_WIDTH_CACHE.set(read[at].sig, w);
    if (w > widest) widest = w;
  });
  probes.forEach(probe => probe.remove());
  return widest;
}
widestPlayerHudText = widestPlayerHudTextCached;

// ---- The minimap projects each corner of the planet once a redraw
//
// The planet minimap is redrawn on every turn and while the camera moves
// (`drawPlanetMini`). It used to project every cell's corners afresh, and
// every corner is shared by three cells, so each was projected three times.
// Each time it made two small arrays, and a list of points per cell: garbage
// for every corner of every cell, every redraw. In 45 s of play on a 4 GB
// laptop the projection was 3.6% of the page's thread and garbage collection
// 6.7% (2026-12-08). A redraw now projects each corner once into typed arrays
// and traces the cell paths from them. The arithmetic is
// `azimuthalMiniScreenPoint`'s and `orthographicMiniScreenPoint`'s (with the
// limb clamp) step for step, so the canvas is given the same commands with
// the same numbers. A corner that has no point (the chart's exact antipode,
// or the globe's dead centre behind it) is NaN.
let PLANET_MINI_CORNERS = null;
function planetMiniCornerScreen(projection) {
  const corners = PLANET.corners, count = corners.length / 3;
  if (PLANET_MINI_CORNERS?.planet !== PLANET)
    PLANET_MINI_CORNERS = {planet:PLANET, x:new Float64Array(count),
                           y:new Float64Array(count), toward:new Float64Array(count),
                           within:new Uint8Array(count)};
  const {x, y, toward, within} = PLANET_MINI_CORNERS;
  const {out, right:across, up:upward} = projection.basis;
  const {centerX, centerY, half} = projection;
  const globe = projection.kind === "globe", reach = half + 1;
  for (let id = 0, at = 0; id < count; id++, at += 3) {
    const c0 = corners[at], c1 = corners[at + 1], c2 = corners[at + 2];
    const ahead = c0 * out[0] + c1 * out[1] + c2 * out[2];
    let right = c0 * across[0] + c1 * across[1] + c2 * across[2];
    let up = c0 * upward[0] + c1 * upward[1] + c2 * upward[2];
    toward[id] = ahead;
    if (globe) {
      if (ahead < 0) {
        const length = Math.hypot(right, up);
        if (!(length > 1e-9)) { x[id] = y[id] = NaN; continue; }
        right /= length; up /= length;
      }
      x[id] = centerX + right * half;
      y[id] = centerY - up * half;
    } else {
      const ring = Math.hypot(right, up);
      if (ring < 1e-9 && ahead < 0) { x[id] = y[id] = NaN; within[id] = 16; continue; }
      const angle = Math.atan2(ring, Math.max(-1, Math.min(1, ahead)));
      const stretch = ring > 1e-9 ? angle / ring : 1;
      const dx = right * stretch / AZIMUTHAL_MINI_SQUARE_HALF * half;
      const dy = -(up * stretch / AZIMUTHAL_MINI_SQUARE_HALF * half);
      x[id] = centerX + dx;
      y[id] = centerY + dy;
      // Which of the square's four sides this corner is inside of.
      within[id] = (dx > -reach) | (dx < reach) << 1 | (dy > -reach) << 2 | (dy < reach) << 3;
    }
  }
  return PLANET_MINI_CORNERS;
}
// Whether a cell is painted: on the chart, when every corner has a point; on
// the globe, when any of it reaches the front and three corners have points.
function planetMiniCellShows(entry, projection, screen) {
  const ids = entry.cell.ids;
  if (projection.kind !== "globe") {
    // The square holds four fifths of the world: a cell off it, all of it past
    // one side, is not drawn.
    let sides = 0;
    for (let index = 0; index < ids.length; index++) sides |= screen.within[ids[index]];
    return sides === 15;
  }
  let front = false, points = 0;
  for (let index = 0; index < ids.length; index++) {
    if (screen.toward[ids[index]] >= 0) front = true;
    if (!Number.isNaN(screen.x[ids[index]])) points++;
  }
  if (!front && dot3(entry.cell.center, projection.basis.out) < 0) return false;
  return points >= 3;
}
function planetMiniCellPath(entry, screen) {
  const ids = entry.cell.ids;
  let started = false;
  for (let index = 0; index < ids.length; index++) {
    const id = ids[index], px = screen.x[id];
    if (Number.isNaN(px)) continue;
    if (started) mx2.lineTo(px, screen.y[id]);
    else { mx2.moveTo(px, screen.y[id]); started = true; }
  }
  mx2.closePath();
}
// The cells' corners and what lies across each side, as numbers, read off the
// globe once: side `i` runs from corner `i` to the next one of its cell.
function planetMiniSeams(index) {
  if (index.seams) return index.seams;
  const {entries} = index, at = new Map(), first = new Int32Array(entries.length + 1);
  entries.forEach((entry, cell) => { at.set(entry.key, cell); first[cell + 1] = first[cell] + entry.cell.ids.length; });
  const corner = new Int32Array(first[entries.length]), across = new Int32Array(first[entries.length]);
  entries.forEach(({cell:{ids, nbrs}}, cell) => {
    for (let side = 0; side < ids.length; side++) {
      corner[first[cell] + side] = ids[side];
      across[first[cell] + side] = at.get(nbrs[side]) ?? -1;
    }
  });
  const corners = PLANET.corners.length / 3;
  return index.seams = {first, corner, across, next:new Int32Array(corners), mark:new Int32Array(corners), stamp:0,
                        shown:new Int32Array(entries.length)};
}
// The outline of all the shown cells of one colour, as one path: a side with
// the same colour across it is inside a patch and shows nowhere. False, with
// nothing drawn, where two patches of the colour touch at a bare corner.
function planetMiniPatchPath(seams, cells, color, screen) {
  const {first, corner, across, next, mark, shown} = seams, stamp = ++seams.stamp, starts = [];
  for (const cell of cells) {
    const from = first[cell], to = first[cell + 1];
    for (let side = from; side < to; side++) {
      if (across[side] >= 0 && shown[across[side]] === color) continue;
      const a = corner[side];
      if (mark[a] === stamp) return false;
      mark[a] = stamp; next[a] = corner[side + 1 < to ? side + 1 : from];
      starts.push(a);
    }
  }
  mx2.beginPath();
  for (let a of starts) {
    if (mark[a] !== stamp) continue;
    let started = false;
    for (; mark[a] === stamp; a = next[a]) {
      mark[a] = 0;
      const x = screen.x[a];
      if (Number.isNaN(x)) continue;
      if (started) mx2.lineTo(x, screen.y[a]); else { mx2.moveTo(x, screen.y[a]); started = true; }
    }
    if (started) mx2.closePath();
  }
  return true;
}

// ---- The minimap's ground is looked up, not painted
//
// It was the outlines of some 45 colours, each filled and stroked again wherever the
// camera went. The graphics process paints a path that wide as a mask of its own, on
// its one thread, and a minimap 163 pixels a side took it 19 ms on a 4 GB laptop
// (2026-12-23, "The minimap cost more than the map" in docs/VIEWER_SMOOTHNESS.md).
// So the page works the picture out by itself: a pixel is a direction,
// `planetMiniLookMap` says which cell lies that way, and one small picture is handed
// over. A pixel is looked up once, at its middle, and four times more where the one
// beside it has another colour.
//
// The map of directions is the ball folded onto an eight-sided solid and opened
// flat, a square with some two of its places to a degree. It takes 40 ms to draw up
// the first time there, which is no thing to add to a page's opening: it is done in
// moments the page has to spare (`planetMiniLookSoon`), and until then the ground is
// painted.
const PLANET_MINI_LOOK_SIDE = 512;
// Of a world with more cells than this many are smaller than a pixel, and one of
// them would stand for its neighbours: that one is painted still.
const PLANET_MINI_LOOK_MOST = 20000;
let PLANET_MINI_LOOK = null;
function* planetMiniLookMap(index) {
  const side = PLANET_MINI_LOOK_SIDE, half = side / 2, {entries} = index, {first, across} = planetMiniSeams(index);
  const map = new Uint16Array(side * side), inward = new Float64Array(3 * first[entries.length]);
  entries.forEach(({edges}, cell) => edges.forEach(({normal, sign}, edge) => {
    for (let axis = 0; axis < 3; axis++) inward[3 * (first[cell] + edge) + axis] = sign * normal[axis];
  }));
  yield;
  const wayOf = (column, row) => {
    const x = (2 * column + 1) / side - 1, y = (2 * row + 1) / side - 1, z = 1 - Math.abs(x) - Math.abs(y);
    return z < 0 ? [(1 - Math.abs(y)) * (x < 0 ? -1 : 1), (1 - Math.abs(x)) * (y < 0 ? -1 : 1), z] : [x, y, z];
  };
  const within = (edge, x, y, z) => inward[3 * edge] * x + inward[3 * edge + 1] * y + inward[3 * edge + 2] * z;
  // The cell that way: from one near it, over whichever side it lies furthest beyond.
  const cellAt = (cell, x, y, z) => {
    for (let steps = 0; steps < side; steps++) {
      let beyond = 0, next = -1;
      for (let edge = first[cell]; edge < first[cell + 1]; edge++) {
        const inside = within(edge, x, y, z);
        if (inside < beyond && across[edge] >= 0) { beyond = inside; next = across[edge]; }
      }
      if (next < 0) return cell;
      cell = next;
    }
    const long = Math.hypot(x, y, z);
    return entries.indexOf(planetMiniCellAt([x / long, y / long, z / long], index));
  };
  // Along a row the way is a straight line but where it goes over an edge of the
  // solid, so it is said at once how many of the places ahead a cell still holds.
  for (let row = 0, rowCell = 0; row < side; row++) {
    const near = Math.min(row, side - 1 - row);
    let cell = rowCell = cellAt(rowCell, ...wayOf(0, row));
    for (const [from, to] of [[0, half - near], [half - near, half], [half, half + near], [half + near, side]]) {
      if (from >= to) continue;
      const [x0, y0, z0] = wayOf(from, row), [x1, y1, z1] = wayOf(to - 1, row), many = Math.max(1, to - 1 - from);
      const sx = (x1 - x0) / many, sy = (y1 - y0) / many, sz = (z1 - z0) / many;
      for (let column = from; column < to;) {
        const x = x0 + (column - from) * sx, y = y0 + (column - from) * sy, z = z0 + (column - from) * sz;
        cell = cellAt(cell, x, y, z);
        let ahead = to - column;
        for (let edge = first[cell]; edge < first[cell + 1]; edge++) {
          const slope = within(edge, sx, sy, sz);
          if (slope < 0) ahead = Math.min(ahead, 1 + Math.max(0, Math.floor(within(edge, x, y, z) / -slope)));
        }
        map.fill(cell, row * side + column, row * side + column + ahead);
        column += ahead;
      }
    }
    if (row % 8 === 7) yield;
  }
  index.look = map;
}
// ★★ A SLOW COMPUTER'S PAGE IS NEVER IDLE while a game runs, so there the wait is what
// each slice takes. At two seconds the map was not there 102 turns into a game, and
// their minimaps cost 25 ms each, not 11 (2026-12-25, docs/VIEWER_SMOOTHNESS.md).
const PLANET_MINI_LOOK_SLICE_MS = 4;
const PLANET_MINI_LOOK_WAIT_MS = 50;
function planetMiniLookSoon(index, projection, width, height) {
  if (index.lookFor) { index.lookFor = [projection, width, height]; return; }
  index.lookFor = [projection, width, height];
  if (typeof workerGroundBakeRequestMiniLook === "function" && workerGroundBakeRequestMiniLook(index)) return;
  const drawnUp = planetMiniLookMap(index);
  const ask = () => typeof requestIdleCallback === "function"
    ? requestIdleCallback(some, {timeout:PLANET_MINI_LOOK_WAIT_MS}) : setTimeout(some, PLANET_MINI_LOOK_WAIT_MS);
  const some = () => {
    if (PLANET_MINI_INDEX !== index) return;                // of a world that has gone
    if (index.look) {
      if (!PLANET_MINI_LOOK && index.lookFor) PLANET_MINI_LOOK = planetMiniLookStage(...index.lookFor);
      return;
    }
    if (index.lookWorkerGen && typeof WORKER_GROUND_BAKE !== "undefined" &&
        WORKER_GROUND_BAKE.miniLookPending && WORKER_GROUND_BAKE.miniLookPending.index === index) return;
    const until = performance.now() + PLANET_MINI_LOOK_SLICE_MS;
    while (!index.look && performance.now() < until) drawnUp.next();
    if (index.look) PLANET_MINI_LOOK = planetMiniLookStage(...index.lookFor); else ask();
  };
  ask();
}
// What of the picture stays the same while the camera moves: which way each pixel
// looks (toward the viewer, right, up; one more of them than pixels each way, for
// the looks between), where each row begins and ends, and the pixels the globe's
// edge crosses with how much of each is globe.
function planetMiniLookStage(projection, width, height) {
  const {kind, centerX, centerY, half} = projection, globe = kind === "globe", wide = width + 1;
  const room = typeof planetSoftRoom === "function" ? planetSoftRoom() : null;
  const image = new ImageData(width, height), rim = [];
  const stage = {kind, width, height, dpr:DPR, rim, image, room, shade:null, index:null, key:""};
  // A room of its own, even on a page whose main globe is drawn by the
  // graphics processor. Only a new size or world needs the full tables.
  const make = (name, Type, length) => {
    if (room?.mini) room.make(stage, name, Type, length);
    else stage[name] = new Type(length);
  };
  make("ways", Float32Array, 3 * wide * (height + 1));
  make("spans", Uint32Array, 2 * height);
  make("middles", Uint32Array, width * height);
  if (room?.mini) {
    make("directions", Uint16Array, PLANET_MINI_LOOK_SIDE * PLANET_MINI_LOOK_SIDE);
    make("painted", Uint32Array, width * height);
    stage.painted.fill(0xff0f1107);
  }
  stage.out = new Uint32Array(image.data.buffer).fill(0xff0f1107);
  // The room can move its arrays while it grows. Read them after the last allocation.
  const {ways, spans} = stage;
  for (let y = 0, at = 0; y <= height; y++) for (let x = 0; x < wide; x++, at += 3) {
    let h = ((x + .5) / DPR - centerX) / half, v = (centerY - (y + .5) / DPR) / half;
    const away = Math.sqrt(h * h + v * v), part = globe ? Math.min(1, half * DPR * (1 - away) + .5) : Math.abs(h) <= 1 && Math.abs(v) <= 1 ? 1 : 0;
    if (globe) {
      if (away > 1) { h /= away; v /= away; }
      ways[at] = Math.sqrt(Math.max(0, 1 - h * h - v * v)); ways[at + 1] = h; ways[at + 2] = v;
    } else {
      const angle = Math.min(Math.PI, away * AZIMUTHAL_MINI_SQUARE_HALF), k = away > 1e-6 ? Math.sin(angle) / away : AZIMUTHAL_MINI_SQUARE_HALF;
      ways[at] = Math.cos(angle); ways[at + 1] = h * k; ways[at + 2] = v * k;
    }
    if (!(part > 0) || x === width || y === height) continue;
    const pixel = y * width + x;
    if (!spans[2 * y + 1]) spans[2 * y] = pixel;
    spans[2 * y + 1] = pixel + 1;
    if (part < 1) rim.push(pixel, Math.round(part * 256));
  }
  return stage;
}
// The minimap's ground as a picture; null where it has to be painted. `key` names
// everything it depends on: while that is the same the picture there is will do.
function planetMiniLooked(projection, index, key) {
  const {entries} = index;
  if (entries.length > PLANET_MINI_LOOK_MOST || typeof ImageData !== "function") return null;
  const width = Math.max(1, Math.round(projection.width * DPR)), height = Math.max(1, Math.round(projection.height * DPR));
  if (!index.look) { planetMiniLookSoon(index, projection, width, height); return null; }
  let held = PLANET_MINI_LOOK;
  if (!held || held.kind !== projection.kind || held.width !== width || held.height !== height || held.dpr !== DPR)
    held = PLANET_MINI_LOOK = planetMiniLookStage(projection, width, height);
  if (held.index === index && held.key === key) return held.image;
  if (held.shade?.length !== entries.length) {
    if (held.room?.mini) held.room.make(held, "shade", Uint32Array, entries.length);
    else held.shade = new Uint32Array(entries.length);
  }
  for (let cell = 0; cell < entries.length; cell++) {
    const [red, green, blue] = entries[cell].color;
    held.shade[cell] = 255 << 24 | (blue + .5 | 0) << 16 | (green + .5 | 0) << 8 | (red + .5 | 0);
  }
  planetMiniLookFill(held, index.look, projection.basis);
  held.index = index; held.key = key;
  return held.image;
}
function planetMiniLookFill(stage, map, basis) {
  const {room, ways, spans, middles, rim, out, painted, directions, shade, width, height} = stage;
  if (room?.mini) {
    if (stage.look !== map) { directions.set(map); stage.look = map; }
    room.mini(ways.byteOffset, spans.byteOffset, middles.byteOffset, painted.byteOffset,
      directions.byteOffset, shade.byteOffset, shade.length, width, height, PLANET_MINI_LOOK_SIDE,
      ...basis.out, ...basis.right, ...basis.up);
    out.set(painted);
  } else planetMiniLookPixels(stage, map, basis);
  // The globe's edge goes over to the dark round it within a pixel.
  for (let at = 0; at < rim.length; at += 2) {
    const c = out[rim[at]], part = rim[at + 1], rest = 256 - part;
    out[rim[at]] = 255 << 24 | (c & 0xff00ff) * part + 0x0f0007 * rest >>> 8 & 0xff00ff | ((c >>> 8 & 255) * part + 0x11 * rest >>> 8) << 8;
  }
}
// The same pixels on a page without vector WebAssembly.
function planetMiniLookPixels({ways, spans, out, middles, shade, width, height}, map, basis) {
  const [ox, oy, oz] = basis.out, [rx, ry, rz] = basis.right, [ux, uy, uz] = basis.up;
  const side = PLANET_MINI_LOOK_SIDE, half = side / 2, wide = 3 * (width + 1);
  const look = (x, y, z) => {
    const ax = x < 0 ? -x : x, ay = y < 0 ? -y : y, k = half / (ax + ay + (z < 0 ? -z : z));
    let column = x * k, row = y * k;
    if (z < 0) { column = half - ay * k; if (x < 0) column = -column; row = half - ax * k; if (y < 0) row = -row; }
    column = column + half | 0; row = row + half | 0;
    return shade[map[(row < side ? row : side - 1) * side + (column < side ? column : side - 1)]];
  };
  for (let y = 0; y < height; y++)
    for (let pixel = spans[2 * y], end = spans[2 * y + 1], at = 3 * (pixel + y); pixel < end; pixel++, at += 3) {
      const z = ways[at], h = ways[at + 1], v = ways[at + 2];
      middles[pixel] = look(ox * z + rx * h + ux * v, oy * z + ry * h + uy * v, oz * z + rz * h + uz * v);
    }
  for (let y = 0; y < height; y++)
    for (let begin = spans[2 * y], end = spans[2 * y + 1], pixel = begin, at = 3 * (pixel + y); pixel < end; pixel++, at += 3) {
      const own = middles[pixel];
      if ((pixel === begin || middles[pixel - 1] === own) && (pixel === end - 1 || middles[pixel + 1] === own) &&
          (y === 0 || middles[pixel - width] === own) && (y === height - 1 || middles[pixel + width] === own)) {
        out[pixel] = own;
        continue;
      }
      // An eighth of a pixel one way and three the other, four times round.
      const z = ways[at], h = ways[at + 1], v = ways[at + 2];
      const az = (ways[at + 3] - z) / 8, ah = (ways[at + 4] - h) / 8, av = (ways[at + 5] - v) / 8;
      const dz = (ways[at + wide] - z) / 8, dh = (ways[at + wide + 1] - h) / 8, dv = (ways[at + wide + 2] - v) / 8;
      let odd = 0x20002, even = 2;
      for (let turn = 0, across = -1, down = -3; turn < 4; turn++) {
        const lz = z + across * az + down * dz, lh = h + across * ah + down * dh, lv = v + across * av + down * dv;
        const c = look(ox * lz + rx * lh + ux * lv, oy * lz + ry * lh + uy * lv, oz * lz + rz * lh + uz * lv);
        odd += c & 0xff00ff; even += c >>> 8 & 255;
        const was = across; across = -down; down = was;
      }
      out[pixel] = 255 << 24 | odd >>> 2 & 0xff00ff | even >>> 2 << 8;
    }
}

// Where every empire's name belongs. A turn moves the borders of one empire or
// two, so a spectator's page keeps what it worked out for the rest: finding
// every territory again was a thirtieth of a slow computer's turn (2026-12-22,
// docs/VIEWER_SMOOTHNESS.md).
let PLANET_EMPIRE_GROUND = null;
function planetEmpireLabelSpots(visible, spectator, spacing) {
  const tiles = state.map.tiles;
  let ground = PLANET_EMPIRE_GROUND;
  const place = (tile, take) => {
    if (tile.owner === null || tile.owner === undefined) return;
    ground.moved.add(tile.owner);
    const at = key(tile.pos);
    let cells = ground.cells.get(tile.owner);
    if (!take) { cells?.delete(at); return; }
    const cell = PLANET.cells.get(at);
    if (!cell || (!spectator && !visible.has(at))) return;
    if (!cells) ground.cells.set(tile.owner, cells = new Map());
    cells.set(at, cell);
  };
  if (spectator && ground?.planet === PLANET && ground.tiles && ground.tiles === tiles._prevTiles && tiles._changedIndices) {
    for (const index of tiles._changedIndices) {
      const was = ground.tiles[index], now = tiles[index];
      if (was.owner !== now.owner) { place(was, false); place(now, true); }
    }
  } else {
    ground = PLANET_EMPIRE_GROUND = {planet:PLANET, cells:new Map(), spots:new Map(), moved:new Set()};
    for (const tile of tiles) place(tile, true);
  }
  // What a seat sees moves with its units, so its answer is not kept.
  ground.tiles = spectator ? tiles : null;
  for (const owner of ground.moved) ground.spots.set(owner, planetEmpireGroundSpots(ground.cells.get(owner), spacing));
  ground.moved.clear();
  const spots = [];
  for (const [owner, own] of ground.spots) {
    const player = state.players[owner];
    if (!player || player.is_barbarian || player.met === false || !player.civ) continue;
    const name = player.civ.toUpperCase(), minor = Boolean(player.is_minor);
    for (const {spot, size} of own) spots.push({owner, name, minor, spot, size});
  }
  return spots.sort((a, b) => b.size - a.size);
}
// One empire's: a spot for each stretch of ground it holds, or four for a
// stretch that wraps too much of the globe to have a middle.
function planetEmpireGroundSpots(cells, spacing) {
  const spots = [], left = new Map(cells);
  for (const [startKey, start] of left) {
    left.delete(startKey);
    const members = [], pending = [start];
    while (pending.length) {
      const cell = pending.pop();
      members.push({cell});
      for (const neighbourKey of cell.nbrs || []) {
        const neighbour = left.get(neighbourKey);
        if (neighbour) { left.delete(neighbourKey); pending.push(neighbour); }
      }
    }
    if (members.length < 2) continue;
    const whole = planetGroundMiddle(members, spacing);
    if (whole.reach >= PLANET_EMPIRE_LABEL_SPLIT_REACH) {
      spots.push({spot:whole.spot, size:members.length});
      continue;
    }
    const quadrants = [[], [], [], []];
    for (const member of members) {
      const [x, y] = member.cell.center;
      quadrants[Math.min(3, Math.floor((Math.atan2(y, x) + Math.PI) / (Math.PI / 2)))].push(member);
    }
    for (const part of quadrants) {
      if (part.length < Math.max(2, members.length * .12)) continue;
      spots.push({spot:planetGroundMiddle(part, spacing).spot, size:part.length});
    }
  }
  return spots;
}

// ---- WebGL 2 batched globe overlays on lean pages
//
// Even with the globe ground, ocean, borders, and marks drawn in two WebGL 2
// calls (`drawPlanetGpuMap`), a turning exhibition globe still pushed ~350-450
// Canvas 2D Skia RasterDecoder ops per frame for city badges, movement tails,
// unit flags, small health bars, and the atmosphere rim (~30-45 ms/frame in
// CrGpuMain on a 4 GB ARM64 laptop). On lean `gpuInk` frames with no
// interactive under-unit Canvas overlays, batch all seven layers directly onto
// `PLANET_GPU.canvas` in <= 6 WebGL 2 instanced draw calls (~1 ms GPU), with
// async `KHR_parallel_shader_compile` (zero boot stall) and incremental dirty-
// rect atlas sync (zero steady-frame texture uploads).
// Its programs are in app_palette.js, which makes them early.
//
// Since 2026-12-23 every page's globe is drawn this way, not only a lean one's,
// except where `?fx=full` asks for the painters. A page that is not lean has
// finer pictures (`unitFlagFineness`), and what differed from the painters was
// put right for both: a small health bar has its round corners, lines meet
// without a bead, and a unit that stands over a city's name is drawn over it.
// ("Every page's globe is drawn by the graphics processor" in
// docs/VIEWER_SMOOTHNESS.md.)
//
// And whoever is looking: a player's own globe, and a side's that is watched, have
// the line round what is in sight drawn here too, under all that stands on it.
// What a selected unit may do stays on the page's canvas. Its tiles say where they
// are, as a name does, and what stands on one is painted there after it.
// ("A player's globe" in docs/VIEWER_SMOOTHNESS.md.)
const PLANET_GPU_OVERLAY_STATS = {
  frames: 0, wonders: 0, badges: 0, tails: 0, units: 0, health: 0, yields: 0, rims: 0, uploads: 0,
};
const planetGpuOverlayRgbCache = new Map();
function planetGpuOverlayColor(css) {
  let rgba = planetGpuOverlayRgbCache.get(css);
  if (rgba) return rgba;
  if (typeof css === "string" && css[0] === "#") {
    const h = css.slice(1);
    if (h.length === 3 || h.length === 4) {
      rgba = [
        parseInt(h[0] + h[0], 16) / 255, parseInt(h[1] + h[1], 16) / 255,
        parseInt(h[2] + h[2], 16) / 255, h.length === 4 ? parseInt(h[3] + h[3], 16) / 255 : 1,
      ];
    } else if (h.length === 6 || h.length === 8) {
      rgba = [
        parseInt(h.slice(0, 2), 16) / 255, parseInt(h.slice(2, 4), 16) / 255,
        parseInt(h.slice(4, 6), 16) / 255, h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1,
      ];
    }
  }
  if (!rgba && typeof rgbOf === "function") {
    const c = rgbOf(css);
    rgba = [c[0] / 255, c[1] / 255, c[2] / 255, 1];
  }
  if (!rgba) rgba = [1, 1, 1, 1];
  planetGpuOverlayRgbCache.set(css, rgba);
  return rgba;
}

const planetGpuOverlayState = {
  active: false, paused: false, gpu: null, overlay: null,
  citySheet: null, unitSheet: null, wonderSheet: null, yieldSheet: null, rim: null,
  // Set when a wonder was painted on the page's own canvas, which lies over
  // this one: its outline then has to be painted there too, over the wonder.
  wonderOnPage: false,
  wonder: {data: new Float32Array(16 * 12), count: 0},
  wonderEdge: {data: new Float32Array(256 * 11), count: 0},
  city: {data: new Float32Array(64 * 12), count: 0},
  // The units' flags and their health bars, in the order they are painted: a
  // unit that stands over another covers its bar as well.
  unit: {data: new Float32Array(512 * 12), count: 0},
  // The tile each of those is cut to, twelve numbers beside its own twelve
  // (nothing is, until `cuts`), and the tile the next ones will be.
  cut: {data: new Float32Array(512 * 12), count: 0}, cuts: false, cutTo: null,
  tail: {data: new Float32Array(256 * 11), count: 0},
  // What the tiles yield, over the units: there are none of these until asked for.
  yields: {data: new Float32Array(0), count: 0},
  // Where the page's own canvas has a city's name or plate on this frame, four
  // numbers each. That canvas lies over this one, so what is to stand on one of
  // them has to be painted there too.
  ink: [],
};
function planetGpuOverlayGrow(batch, stride, extra = 1) {
  const need = (batch.count + extra) * stride;
  if (need <= batch.data.length) return batch.data;
  let next = batch.data.length || stride * 64;
  while (next < need) next *= 2;
  const grown = new Float32Array(next);
  grown.set(batch.data.subarray(0, batch.count * stride));
  return batch.data = grown;
}
// Whether anything queued this frame is to be stamped from `sheet`. The overlay
// is drawn when the frame's ink is done, so such a sheet is not wiped until then:
// what is queued would show whatever took its place.
function planetGpuOverlayHolds(sheet) {
  const s = planetGpuOverlayState;
  return s.active && ((s.unitSheet === sheet && s.unit.count > 0) || (s.citySheet === sheet && s.city.count > 0) ||
                      (s.yieldSheet === sheet && s.yields.count > 0));
}
function planetGpuOverlayBegin(gpu) {
  const s = planetGpuOverlayState;
  s.active = false; s.paused = false; s.gpu = null; s.overlay = null;
  s.city.count = 0; s.unit.count = 0; s.tail.count = 0; s.cuts = false; s.cutTo = null;
  s.wonder.count = 0; s.wonderEdge.count = 0; s.wonderOnPage = false;
  s.citySheet = null; s.unitSheet = null; s.wonderSheet = null; s.rim = null;
  s.yields.count = 0; s.yieldSheet = null;
  s.ink.length = 0;
  if (!unitFlagFineness() || !gpu || gpu.lost || gpu.soft || !(gpu.width > 0 && gpu.height > 0)) return false;
  if (mapLens && (mapLens === "settler" || planetLensWrites(gpu.map))) return false;
  if (mapSearchQuery || mapSearchCivId || state?.arena_flags?.length ||
      unitIntelLayers().length || sitePick || routePreviewNow() || anim.blasts.length)
    return false;
  const ov = planetGpuOverlayResources(gpu);
  if (!ov) return false;
  s.active = true; s.gpu = gpu; s.overlay = ov;
  return true;
}
function planetGpuOverlayActive() {
  return planetGpuOverlayState.active && !planetGpuOverlayState.paused;
}
function planetGpuOverlayPause(pause) {
  planetGpuOverlayState.paused = !!pause;
}
function planetGpuOverlayInked(left, top, width, height) {
  if (planetGpuOverlayActive()) planetGpuOverlayState.ink.push(left, top, left + width, top + height);
}
// A whole tile, with the half of a line along its border that is outside it.
function planetGpuOverlayInkedTile(points) {
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (const {x, y} of points) {
    left = Math.min(left, x); right = Math.max(right, x);
    top = Math.min(top, y); bottom = Math.max(bottom, y);
  }
  planetGpuOverlayInked(left - 2, top - 2, right - left + 4, bottom - top + 4);
}
// Whether the page's canvas holds a name, a plate or a marked tile within `r` of
// this point; `first`: only among that many numbers of the list.
function planetGpuOverlayOnInk(x, y, r, first = planetGpuOverlayState.ink.length) {
  const ink = planetGpuOverlayState.ink;
  for (let i = 0; i < first; i += 4)
    if (x + r > ink[i] && x - r < ink[i + 2] && y + r > ink[i + 1] && y - r < ink[i + 3]) return true;
  return false;
}
// A unit alone on its tile is cut to the tile where that is narrower than its
// flag, as tiles are toward the globe's edge: a fifth of the flags in view. The
// flag and its health bar can be cut here if both are drawn here, which a big
// flag's figures are not. Answers whether they will be, until told `null`.
function planetGpuOverlayCutTo(points, r = 0) {
  const s = planetGpuOverlayState, bar = r * .4;           // `drawStrategicUnitHealth`'s own
  s.cutTo = points && planetGpuOverlayActive() && points.length > 2 && points.length < 7 &&
    bar <= 4 && bar * .76 * DPR < HEALTH_FIGURE_MIN_DEVICE_PX ? points : null;
  return s.cutTo !== null;
}
// Beside the one just added to the units' batch.
function planetGpuOverlayCutLast() {
  const s = planetGpuOverlayState, points = s.cutTo;
  if (!points && !s.cuts) return;
  const at = (s.cut.count = s.unit.count - 1) * 12, data = planetGpuOverlayGrow(s.cut, 12, 1);
  if (!s.cuts) { s.cuts = true; data.fill(0, 0, at); }   // none before it was cut
  if (!points) { data.fill(0, at, at + 12); return; }
  // Clockwise as the page counts, so that inside is the same side of each.
  let area = 0;
  for (let i = 0, n = points.length; i < n; i++) {
    const a = points[i], b = points[(i + 1) % n];
    area += a.x * b.y - a.y * b.x;
  }
  for (let i = 0; i < 6; i++) {
    const j = Math.min(i, points.length - 1), point = points[area < 0 ? points.length - 1 - j : j];
    data[at + i * 2] = point.x; data[at + i * 2 + 1] = point.y;
  }
}
function planetGpuOverlayQueueSprite(batch, sheet, picture, x, y, w, h, alpha) {
  const side = sheet.side || sheet.canvas?.width || 1;
  const data = planetGpuOverlayGrow(batch, 12, 1);
  const at = batch.count * 12;
  const inv = 1 / side;
  data[at] = x; data[at + 1] = y; data[at + 2] = w; data[at + 3] = h;
  data[at + 4] = picture.x * inv; data[at + 5] = picture.y * inv;
  data[at + 6] = (picture.x + picture.side) * inv; data[at + 7] = (picture.y + picture.side) * inv;
  data[at + 8] = 1; data[at + 9] = 1; data[at + 10] = 1; data[at + 11] = alpha;
  batch.count++;
}
function planetGpuOverlayQueueCityBadge(sheet, picture, x, y, w, h, alpha = 1) {
  if (!planetGpuOverlayActive() || !sheet.canvas) return false;
  planetGpuOverlayState.citySheet = sheet;
  planetGpuOverlayQueueSprite(planetGpuOverlayState.city, sheet, picture, x, y, w, h, alpha);
  return true;
}
function planetGpuOverlayQueueUnitFlag(sheet, picture, x, y, w, h) {
  if (!planetGpuOverlayActive() || !sheet.canvas) return false;
  planetGpuOverlayState.unitSheet = sheet;
  planetGpuOverlayQueueSprite(planetGpuOverlayState.unit, sheet, picture, x, y, w, h, 1);
  planetGpuOverlayCutLast();
  PLANET_GPU_OVERLAY_STATS.units++;
  return true;
}
function planetGpuOverlayQueueYield(sheet, picture, x, y, w, h) {
  planetGpuOverlayState.yieldSheet = sheet;
  planetGpuOverlayQueueSprite(planetGpuOverlayState.yields, sheet, picture, x, y, w, h, 1);
}
function planetGpuOverlayQueueWonder(sheet, picture, x, y, w, h) {
  planetGpuOverlayState.wonderSheet = sheet;
  planetGpuOverlayQueueSprite(planetGpuOverlayState.wonder, sheet, picture, x, y, w, h, 1);
}
// The outlines of the natural wonders (`drawPlanetNaturalWonderPerimeters`).
// False when they have to be painted on the page's canvas.
function planetGpuOverlayQueueWonderEdges(byWeight, lanes) {
  return !planetGpuOverlayState.wonderOnPage && planetGpuOverlayQueueEdges(byWeight, lanes);
}
// A painter's own segments and lanes, each segment a line with round ends as the
// canvas draws it, less the end that the one before it has where it starts.
function planetGpuOverlayQueueEdges(byWeight, lanes) {
  const s = planetGpuOverlayState;
  if (!planetGpuOverlayActive()) return false;
  const joined = new Map();
  for (const [weight, segments] of byWeight) {
    // A corner as one number: written out as text, 900 of them took a quarter of a player's frame.
    const ends = new Set(), corner = (x, y) => x * 8192 + y;
    for (const at of segments) ends.add(corner(at[2], at[3]));
    joined.set(weight, segments.map(at => ends.has(corner(at[0], at[1]))));
  }
  for (const [color, width, alpha] of lanes) {
    const c = planetGpuOverlayColor(color);
    for (const [weight, segments] of byWeight) {
      const data = planetGpuOverlayGrow(s.wonderEdge, 11, segments.length), goesOn = joined.get(weight);
      for (let i = 0; i < segments.length; i++) {
        const [ax, ay, bx, by] = segments[i];
        const at = s.wonderEdge.count++ * 11;
        data[at] = ax; data[at + 1] = ay; data[at + 2] = bx; data[at + 3] = by;
        data[at + 4] = c[0]; data[at + 5] = c[1]; data[at + 6] = c[2]; data[at + 7] = c[3] * alpha;
        data[at + 8] = goesOn[i] ? -width * weight : width * weight;
        data[at + 9] = data[at + 10] = 1;
      }
    }
  }
  return true;
}
// A solid rectangle with corners of radius `round`, or its outline alone,
// `line` wide and inside it.
function planetGpuOverlayPushRect(x, y, w, h, rgba, alphaScale = 1, round = 0, line = 0) {
  const batch = planetGpuOverlayState.unit;
  const data = planetGpuOverlayGrow(batch, 12, 1);
  const at = batch.count * 12;
  data[at] = x; data[at + 1] = y; data[at + 2] = w; data[at + 3] = h;
  data[at + 4] = Math.min(round, w / 2, h / 2); data[at + 5] = line; data[at + 6] = -1; data[at + 7] = 0;
  data[at + 8] = rgba[0]; data[at + 9] = rgba[1]; data[at + 10] = rgba[2]; data[at + 11] = rgba[3] * alphaScale;
  batch.count++;
  planetGpuOverlayCutLast();
  PLANET_GPU_OVERLAY_STATS.health++;
}
function planetGpuOverlayQueueHealth(x, by, bw, bh, frame, frac, color, pulseAlpha) {
  // The corners are the painter's own (`drawStrategicUnitHealth`).
  const left = x - bw / 2 - frame, top = by - frame, wide = bw + frame * 2, high = bh + frame * 2;
  planetGpuOverlayPushRect(left, top, wide, high, planetGpuOverlayColor("#10151dd8"), 1, bh * .55);
  if (bw * frac > 0)
    planetGpuOverlayPushRect(x - bw / 2, by, bw * frac, bh, planetGpuOverlayColor(color), 1, bh * .45);
  if (pulseAlpha > 0) {
    const line = Math.min(1, frame);
    planetGpuOverlayPushRect(left, top, wide, high, planetGpuOverlayColor("#ff7060"), pulseAlpha, bh * .55 + line / 2, line);
  }
}
// `segs` is four numbers a step; `joined[i]` says step i starts where the one
// before it ends; `along` is two numbers a step, how far its two ends are down
// the ramp, 0 at the trail's oldest point and 1 at its newest.
function planetGpuOverlayQueueTail(segs, trimColor, fillColor, alpha, joined, along) {
  const n = segs.length >> 2;
  if (!n) return;
  const batch = planetGpuOverlayState.tail;
  const data = planetGpuOverlayGrow(batch, 11, n * 2);
  const trim = planetGpuOverlayColor(trimColor), fill = planetGpuOverlayColor(fillColor);
  for (let pass = 0; pass < 2; pass++) {
    const c = pass === 0 ? trim : fill, width = pass === 0 ? ROUTE_INK.edge : ROUTE_INK.core;
    const a = c[3] * (pass === 0 ? alpha : routeCoreAlpha(alpha)) * TRAIL_FADE_FULL, climb = 1 - TRAIL_FADE_FROM;
    for (let i = 0; i < segs.length; i += 4) {
      const at = batch.count * 11, step = i >> 2;
      data[at] = segs[i]; data[at + 1] = segs[i + 1]; data[at + 2] = segs[i + 2]; data[at + 3] = segs[i + 3];
      data[at + 4] = c[0]; data[at + 5] = c[1]; data[at + 6] = c[2]; data[at + 7] = a;
      data[at + 8] = joined[step] ? -width : width;
      data[at + 9] = TRAIL_FADE_FROM + climb * along[step * 2];
      data[at + 10] = TRAIL_FADE_FROM + climb * along[step * 2 + 1];
      batch.count++;
    }
  }
}
function planetGpuOverlayQueueRim(centerX, centerY, radius) {
  if (!planetGpuOverlayActive()) return false;
  planetGpuOverlayState.rim = {centerX, centerY, radius};
  return true;
}
function planetGpuOverlaySyncSheet(gl, ov, texState, sheet) {
  if (!sheet?.canvas) return false;
  const side = sheet.side || sheet.canvas.width;
  if (texState.ready && texState.serial === sheet.serial && texState.wiped === sheet.wiped && texState.side === side)
    return true;
  gl.bindTexture(gl.TEXTURE_2D, texState.tex);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
  try {
    // Up to eight squares are copied off the sheet; those that bring their pixels cost next to nothing.
    const full = !texState.ready || texState.wiped !== sheet.wiped || texState.side !== side ||
      !sheet.dirty?.length || sheet.dirty.length > PICTURE_SHEET_DIRTY ||
      sheet.dirty.filter(rect => !rect.pixels).length > 8;
    if (full) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sheet.canvas);
    } else {
      if (!ov.scratch) {
        ov.scratch = document.createElement("canvas");
        ov.scratchCtx = ov.scratch.getContext("2d");
      }
      const sc = ov.scratch, sg = ov.scratchCtx;
      for (const rect of sheet.dirty) {
        if (rect.pixels) {
          gl.texSubImage2D(gl.TEXTURE_2D, 0, rect.x, rect.y, gl.RGBA, gl.UNSIGNED_BYTE, rect.pixels);
          continue;
        }
        sc.width = rect.w; sc.height = rect.h;
        sg.clearRect(0, 0, rect.w, rect.h);
        sg.drawImage(sheet.canvas, rect.x, rect.y, rect.w, rect.h, 0, 0, rect.w, rect.h);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, rect.x, rect.y, gl.RGBA, gl.UNSIGNED_BYTE, sc);
      }
      sc.width = sc.height = 1;
    }
    PLANET_GPU_OVERLAY_STATS.uploads++;
  } finally {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
  }
  if (sheet.dirty) sheet.dirty.length = 0;
  texState.serial = sheet.serial; texState.wiped = sheet.wiped; texState.side = side; texState.ready = true;
  return true;
}
function planetGpuOverlayDrawQuads(gl, ov, gpu, batch, tex, cut = null) {
  if (!batch.count) return;
  gl.useProgram(ov.quad.program);
  gl.bindVertexArray(cut ? ov.cutVao : ov.quadVao);
  gl.uniform2f(ov.quad.at.uViewport, gpu.width, gpu.height);
  gl.uniform1f(ov.quad.at.uMapH, MAPH);
  gl.uniform1f(ov.quad.at.uDpr, DPR);
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.uniform1i(ov.quad.at.uSheet, 0);
  if (cut) {
    gl.bindBuffer(gl.ARRAY_BUFFER, ov.cutBuf);
    gl.bufferData(gl.ARRAY_BUFFER, cut.data.subarray(0, batch.count * 12), gl.STREAM_DRAW);
  }
  gl.bindBuffer(gl.ARRAY_BUFFER, ov.quadBuf);
  gl.bufferData(gl.ARRAY_BUFFER, batch.data.subarray(0, batch.count * 12), gl.STREAM_DRAW);
  gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, batch.count);
}
function planetGpuOverlayDrawLines(gl, ov, gpu, batch) {
  if (!batch.count) return;
  gl.useProgram(ov.tail.program);
  gl.bindVertexArray(ov.tailVao);
  gl.uniform2f(ov.tail.at.uViewport, gpu.width, gpu.height);
  gl.uniform1f(ov.tail.at.uMapH, MAPH);
  gl.uniform1f(ov.tail.at.uDpr, DPR);
  gl.bindBuffer(gl.ARRAY_BUFFER, ov.tailBuf);
  gl.bufferData(gl.ARRAY_BUFFER, batch.data.subarray(0, batch.count * 11), gl.STREAM_DRAW);
  gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, batch.count);
}
function planetGpuOverlayFlush() {
  const s = planetGpuOverlayState;
  if (!s.active) return;
  const gpu = s.gpu, ov = s.overlay, gl = gpu.gl;
  s.active = false; s.paused = false;
  if (!s.city.count && !s.tail.count && !s.unit.count && !s.rim &&
      !s.wonder.count && !s.wonderEdge.count && !s.yields.count) return;
  gl.viewport(0, 0, gpu.width, gpu.height);
  gl.activeTexture(gl.TEXTURE0);
  gl.disable(gl.SCISSOR_TEST);
  gl.disable(gl.DEPTH_TEST);
  gl.enable(gl.BLEND);
  gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  if (s.wonder.count && planetGpuOverlaySyncSheet(gl, ov, ov.wonderTex, s.wonderSheet))
    planetGpuOverlayDrawQuads(gl, ov, gpu, s.wonder, ov.wonderTex.tex);
  planetGpuOverlayDrawLines(gl, ov, gpu, s.wonderEdge);
  if (s.city.count && planetGpuOverlaySyncSheet(gl, ov, ov.cityTex, s.citySheet))
    planetGpuOverlayDrawQuads(gl, ov, gpu, s.city, ov.cityTex.tex);
  planetGpuOverlayDrawLines(gl, ov, gpu, s.tail);
  // Bars alone, with every flag on the page's own canvas, need no sheet.
  if (s.unit.count && (!s.unitSheet || planetGpuOverlaySyncSheet(gl, ov, ov.unitTex, s.unitSheet)))
    planetGpuOverlayDrawQuads(gl, ov, gpu, s.unit, ov.unitTex.tex, s.cuts ? s.cut : null);
  if (s.yields.count && planetGpuOverlaySyncSheet(gl, ov, ov.yieldTex, s.yieldSheet))
    planetGpuOverlayDrawQuads(gl, ov, gpu, s.yields, ov.yieldTex.tex);
  if (s.rim) {
    const pad = s.rim.radius * 1.05 + 2;
    const x0 = Math.max(0, s.rim.centerX - pad), y0 = Math.max(0, s.rim.centerY - pad);
    const x1 = Math.min(MAPW, s.rim.centerX + pad), y1 = Math.min(MAPH, s.rim.centerY + pad);
    if (x1 > x0 && y1 > y0) {
      gl.useProgram(ov.rim.program);
      gl.bindVertexArray(ov.rimVao);
      gl.uniform4f(ov.rim.at.uBounds, x0, y0, x1, y1);
      gl.uniform2f(ov.rim.at.uViewport, gpu.width, gpu.height);
      gl.uniform1f(ov.rim.at.uMapH, MAPH);
      gl.uniform1f(ov.rim.at.uDpr, DPR);
      gl.uniform2f(ov.rim.at.uCenter, s.rim.centerX, s.rim.centerY);
      gl.uniform1f(ov.rim.at.uRadius, s.rim.radius);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      PLANET_GPU_OVERLAY_STATS.rims++;
    }
  }
  gl.bindVertexArray(null);
  gl.bindTexture(gl.TEXTURE_2D, null);
  gl.activeTexture(gl.TEXTURE0);
  gl.disable(gl.BLEND);
  PLANET_GPU_OVERLAY_STATS.frames++;
  PLANET_GPU_OVERLAY_STATS.wonders += s.wonder.count;
  PLANET_GPU_OVERLAY_STATS.badges += s.city.count;
  PLANET_GPU_OVERLAY_STATS.tails += s.tail.count;
  PLANET_GPU_OVERLAY_STATS.yields += s.yields.count;
}

// ---- A page that cannot hold its frame rate sheds what the reader barely sees
//
// The blur behind a panel (`backdrop-filter`) is paid for again on every frame
// the map under it moves: a second drawing of whatever is under a panel that is
// nine tenths opaque itself. What always stands over the map no longer has one,
// and the grain that lay over the whole window is gone from every page.
// On a fast graphics processor it is not noticed. On a slow one such passes
// were half of a frame (index.html has the measurement), and the page cannot
// see it: its own work is done in a few milliseconds and the rest is the
// browser's, in another process.
//
// So the page reads the one thing it can, how often it is given a frame. A
// frame slower than `LEAN_FX_SLOW_FRAME_MS` is late. A stretch of
// `LEAN_FX_WINDOW_MS` counts two when half of its frames are late, and one
// when `LEAN_FX_LATE_SHARE` of them are: a page at 36 to 50 pictures a second,
// which stayed as it was while a slower computer went lean and passed it. Slow
// stretches running that come to `LEAN_FX_SLOW_ENOUGH` put `lean-fx` on the
// page (index.html has the rules) and write the day down, so the visits
// of the next week open lean (the head script reads it). A long frame now and
// then does not count. A stretch with the tab hidden in it, or with a frame
// over a second (a sleeping computer, a stopped debugger), is not a
// measurement, and neither is the first, which is the load's own.
//
// Two pages say nothing about the computer and are not measured
// (`leanFxMeasures`). A world in a box is ticked as its host sees fit: Doctor
// Strange gives one it does not show a few ticks a second, and each such world
// wrote down that this was a slow computer, however fast, so that the front
// page opened lean for a week. And Doctor Strange itself spends its frames on
// eleven worlds, which leaner effects do not shorten.
//
// A computer that says it is a small one opens lean without being measured,
// and `?fx=full` or `?fx=lean` decides for any computer (the head script).
// A lean page also has its chart follow a turning world less often
// (`miniTurningPaintInterval` in app.js), for the same reason.
const LEAN_FX_KEY = "civvis-lean-measured";
const LEAN_FX_SLOW_FRAME_MS = 1000 / 40;
const LEAN_FX_WINDOW_MS = 3000;
const LEAN_FX_LATE_SHARE = 1 / 5;
const LEAN_FX_SLOW_ENOUGH = 4;
const LEAN_FX_FEWEST_FRAMES = 3;
const LEAN_FX_NOT_A_FRAME_MS = 1000;
const LEAN_FX_WORDS = {
  "": "Full",
  full: "Full · kept by ?fx=full",
  asked: "Lean · asked for by ?fx=lean",
  memory: "Lean · a computer with 4 GB of memory or less",
  transparency: "Lean · this system asks for less transparency",
  measured: "Lean · slow frames were measured here",
};
function leanFxWindowSlow(intervals) {
  if (intervals.length < LEAN_FX_FEWEST_FRAMES) return 0;
  const late = intervals.filter(interval => interval > LEAN_FX_SLOW_FRAME_MS).length / intervals.length;
  return late > 1 / 2 ? 2 : late >= LEAN_FX_LATE_SHARE ? 1 : 0;
}
function leanFxMeasures() {
  return !(window.parent && window.parent !== window) && window.CIVVIS_PAGE_MODE !== "strange";
}
// `frame(now)` is told of each animation frame and answers true once, on the
// frame that ends the last of the slow stretches; `spoil()` says the stretch
// in hand is not a measurement.
function leanFxWatcher() {
  let from = null, last = null, intervals = [], slow = 0, spoiled = true;
  return {
    spoil() { spoiled = true; },
    frame(now) {
      if (from === null) { from = last = now; return false; }
      const interval = now - last;
      last = now;
      if (interval > LEAN_FX_NOT_A_FRAME_MS) spoiled = true;
      intervals.push(interval);
      if (now - from < LEAN_FX_WINDOW_MS) return false;
      const by = spoiled ? 0 : leanFxWindowSlow(intervals);
      slow = by && slow + by;
      from = now; intervals = []; spoiled = false;
      return slow >= LEAN_FX_SLOW_ENOUGH;
    },
  };
}
{
  const page = document.documentElement;
  const say = () => {
    const readout = document.getElementById("performance-effects-value");
    if (readout) readout.textContent = LEAN_FX_WORDS[window.CIVVIS_LEAN_FX || ""] ?? LEAN_FX_WORDS[""];
  };
  say();
  if (!page.classList.contains("lean-fx") && window.CIVVIS_LEAN_FX !== "full" && leanFxMeasures()) {
    const watcher = leanFxWatcher();
    let watching = true;
    document.addEventListener("visibilitychange", () => watcher.spoil());
    const tick = animTick;
    animTick = function (now) {
      // Counted from the first world: before it there is nothing to slow down.
      if (watching && state && watcher.frame(now)) {
        watching = false;
        page.classList.add("lean-fx");
        window.CIVVIS_LEAN_FX = "measured";
        try { localStorage.setItem(LEAN_FX_KEY, String(Date.now())); } catch (_) {}
        say();
      }
      return tick(now);
    };
  }
}

// ---- On a lean page a unit's flag is stamped from one sheet of pictures
//
// A flag on the globe is its silhouette filled, the plate's art, the
// silhouette stroked and the unit's icon (`drawPlanetUnitFlag`): four
// drawings a flag, each under the flag's own clip, every frame the globe
// turns. The script issues them in microseconds. The browser's graphics
// process, which the page cannot time, is what pays, and it pays by the
// drawing: on the 4 GB laptop lean effects were measured on (index.html),
// in play at turns 88-116 with 161-189 units, a frame cost it 75-106 ms with
// the flags painted that way and 42-51 with each flag one stamp (8-12 frames
// a second against 15-25), and paused with 202 units 39-51 ms against 28-34
// (19-28 frames a second against 32-39), three alternating pairs of each.
//
// So on a lean page a flag is painted once, by the same painters, into a
// place of its own on one sheet (`UNIT_FLAG_SHEET_SIDE` device pixels
// square, the places on shelves by size), and stamped from there. One sheet
// and not a picture apiece: a world in play has some 1,600 kinds of flag by
// its 117th turn (which fill a seventh of the sheet), and a canvas for each
// was a texture for each, fifteen more of them a second in play. A flag is
// painted at the next size up a ladder `UNIT_FLAG_PICTURE_STEP` apart,
// because its radius follows its cell's as the globe turns and a picture per
// radius would never be stamped twice; it is stamped at the flag's own
// radius, so only ever smaller, by a fifth at most. Its key is everything
// the painters read, the art that has arrived so far included, so a flag
// painted before its sheet of art loaded is painted again after. A sheet
// with no room left is wiped and begun again. A flag drawn through (the
// settler lens) is left to the painters: a stamp would fade as one piece
// where they fade four, and so is one too large for the sheet.
//
// Since 2026-12-22 a page that is not lean does the same, from finer pictures.
// A lean page's are up to a quarter larger than the flag, and stamped off the
// pixel grid they lose some of the outline. Made `UNIT_FLAG_FULL_FINE` times
// finer, on a ladder of closer steps and with the outline as wide as the
// middle of a step wants, they come out nearer to what the flag should look
// like than painting it does: the icon is no longer brought down from its 64
// pixels to ten in one go. ("Every page stamps its flags" in
// docs/VIEWER_SMOOTHNESS.md has the cost and the look of each.) They take some
// six times the room, so a lean page keeps its own. A flag whose picture would
// pass `UNIT_FLAG_FULL_BOX` is painted: that is a globe seen close, with few
// flags on it. `?fx=full` paints them all, to be compared with.
//
// A picture is painted on a small canvas the processor paints, and laid on the
// sheet from there. Painted on the sheet itself, forty or more in a frame, as many
// as one in nine came out without its outline on a 4 GB laptop, and was kept that
// way (2026-12-23, "A flag keeps its outline" in docs/VIEWER_SMOOTHNESS.md). A
// picture takes about a third of a millisecond of the page's time there, so they
// are made as the time allows (`unitFlagTimeLeft`). Until its own is made a flag is
// stamped from the picture it had at the last size, or painted if it had none.
const UNIT_FLAG_PICTURE_STEP = 1.25;
const UNIT_FLAG_SHEET_START = 512;
const UNIT_FLAG_SHEET_SIDE = 2048;
const UNIT_FLAG_FULL_FINE = 1.8;
const UNIT_FLAG_FULL_STEP = 1.118;
const UNIT_FLAG_FULL_BOX = 128;
// Up to this radius, in the screen's pixels, every type's icon is the same few specks of
// ink, and up to the smaller one every plate is the same dot: such flags share a picture,
// a warrior's. Another type or plate there changes the flag by less than an eighth of its
// size does ("The smallest flags share a picture", docs/VIEWER_SMOOTHNESS.md).
const UNIT_FLAG_SPECK = 1.6;
const UNIT_FLAG_DOT = 1.26;
const UNIT_FLAG_MAKING_MS = 3;
const UNIT_FLAG_MAKING_SHARE = .2;
const unitFlagMaking = {spent: 0, asOf: 0, canvas: null, context: null};
// Whether another picture may be made: three milliseconds' worth at a go, and
// then a fifth of the time that passes.
function unitFlagTimeLeft(now) {
  const making = unitFlagMaking;
  making.spent = Math.max(0, making.spent - Math.max(0, now - making.asOf) * UNIT_FLAG_MAKING_SHARE);
  making.asOf = now;
  return making.spent < UNIT_FLAG_MAKING_MS;
}
// An empty canvas of at least `box` pixels a side that is not the graphics
// processor's to paint. What is drawn on it has to be in memory too, an image or a
// canvas like it: anything else is fetched back, 5 ms each on a 4 GB laptop.
function unitFlagMakingContext(box) {
  const making = unitFlagMaking;
  if (!making.canvas || making.canvas.width < box) {
    making.canvas = document.createElement("canvas");
    making.canvas.width = making.canvas.height = Math.max(box, UNIT_FLAG_FULL_BOX);
    making.context = making.canvas.getContext("2d", {willReadFrequently: true});
  } else {
    making.context.setTransform(1, 0, 0, 1, 0, 0);
    making.context.clearRect(0, 0, making.canvas.width, making.canvas.height);
  }
  return making.context;
}
const unitFlagSheet = {canvas: null, context: null, full: false, side: UNIT_FLAG_SHEET_SIDE, places: new Map(), shelves: new Map(), below: 0, wiped: 0, serial: 0, dirty: []};
function unitFlagPictureRadius(r, dpr, ladder = UNIT_FLAG_PICTURE_STEP) {
  const step = Math.ceil(Math.log(Math.max(1, r * dpr)) / Math.log(ladder) - 1e-9);
  return ladder ** step / dpr;
}
// How many of a picture's pixels stand for one of the page's along each side;
// none when the page paints its flags.
function unitFlagFineness() {
  if (leanEffects()) return 1;
  return window.CIVVIS_LEAN_FX === "full" ? 0 : UNIT_FLAG_FULL_FINE;
}
// A picture was laid on a sheet: the copy of it that the overlay stamps from lacks
// that square (`planetGpuOverlaySyncSheet`). `making`: the canvas in memory that it
// was painted on, whose pixels are sent as they are. Copied off the sheet instead,
// all of the sheet is copied before the next is laid on it. With more new squares
// than `PICTURE_SHEET_DIRTY` the sheet is sent whole.
const PICTURE_SHEET_DIRTY = 32;
function pictureSheetLaid(sheet, x, y, side, making = null) {
  sheet.serial++;
  if (sheet.dirty.length > PICTURE_SHEET_DIRTY) return;
  const there = typeof planetGpuOverlayState !== "undefined" && planetGpuOverlayState.active;
  sheet.dirty.push({x, y, w: side, h: side, pixels: making && there ? making.getImageData(0, 0, side, side) : null});
}
// Whether a full sheet has to wait for the next frame (`planetGpuOverlayHolds`).
function pictureSheetHeld(sheet) {
  return typeof planetGpuOverlayHolds === "function" && planetGpuOverlayHolds(sheet);
}
// A square of `side` device pixels on the sheet: the next along the shelf of
// that size, or the first of a new shelf under the others; null when the
// sheet has no room for it.
function unitFlagSheetPlace(side) {
  const sheet = unitFlagSheet;
  const limit = sheet.side;
  let shelf = sheet.shelves.get(side);
  if (!shelf || shelf.x + side > limit) {
    if (side > limit || sheet.below + side > limit) return null;
    shelf = {x: 0, y: sheet.below};
    sheet.below += side;
    sheet.shelves.set(side, shelf);
  }
  const place = {x: shelf.x, y: shelf.y};
  shelf.x += side;
  return place;
}
// A full sheet begun again, twice the size while it can grow, with room for `box`.
function renewUnitFlagSheet(box = 0) {
  const sheet = unitFlagSheet;
  if (sheet.side < UNIT_FLAG_SHEET_SIDE) {
    let next = sheet.side;
    while (next < UNIT_FLAG_SHEET_SIDE && (next === sheet.side || next < box))
      next = Math.min(UNIT_FLAG_SHEET_SIDE, next * 2);
    sheet.side = next;
    sheet.canvas.width = sheet.canvas.height = next;
  }
  sheet.full = false;
  wipeUnitFlagSheet();
}
function wipeUnitFlagSheet() {
  const sheet = unitFlagSheet;
  sheet.places.clear();
  sheet.shelves.clear();
  sheet.below = 0;
  sheet.wiped++;
  sheet.serial++;
  sheet.dirty.length = 0;
  sheet.context.setTransform(1, 0, 0, 1, 0, 0);
  sheet.context.clearRect(0, 0, sheet.side, sheet.side);
}
{
  const paint = drawPlanetUnitFlag;
  // A unit's key is the same string while its parts are, and the globe asks
  // for it on every frame it turns: it is kept beside the unit and joined
  // again only when a part moves (2026-12-08, "The turning world made
  // garbage" in docs/VIEWER_SMOOTHNESS.md).
  const keys = new WeakMap();
  // The picture of a flag of radius `made`, in its place on the sheet; null
  // when it is too large for one.
  const make = (unit, key, made, outline, fine, soft, style, type) => {
    const sheet = unitFlagSheet, scale = DPR * fine, finer = fine > 1;
    // The plate's art reaches furthest: its box is the radius over the reach.
    const line = finer ? outline * Math.sqrt(UNIT_FLAG_FULL_STEP) : outline;
    const half = Math.ceil((Math.max(1, 1 / CIV6_FLAG_PLATE_REACH) * made + line + 1) * scale);
    const box = half * 2;
    if (box > (finer ? UNIT_FLAG_FULL_BOX : UNIT_FLAG_SHEET_SIDE)) return null;
    if (!sheet.canvas) {
      // Finer pictures would soon fill the smaller ones, and each is wiped to grow.
      sheet.side = !finer && box <= UNIT_FLAG_SHEET_START / 2 ? UNIT_FLAG_SHEET_START : UNIT_FLAG_SHEET_SIDE;
      sheet.canvas = document.createElement("canvas");
      sheet.canvas.width = sheet.canvas.height = sheet.side;
      sheet.context = sheet.canvas.getContext("2d");
    }
    // Where the processor stamps, a sheet is copied whole after each new flag on it: there each has its own.
    const own = soft ? document.createElement("canvas") : null;
    if (own) { own.width = own.height = box; if (sheet.places.size > 2000) { sheet.places.clear(); sheet.wiped++; } }
    let place = own ? {x: 0, y: 0} : unitFlagSheetPlace(box);
    if (!place) {
      if (pictureSheetHeld(sheet)) { sheet.full = true; return null; }
      renewUnitFlagSheet(box);
      place = unitFlagSheetPlace(box);
    }
    if (!place) return null;
    const g = own ? own.getContext("2d") : unitFlagMakingContext(box), page = cx;
    g.save();
    g.beginPath(); g.rect(0, 0, box, box); g.clip();
    g.setTransform(scale, 0, 0, scale, half, half);
    cx = g;
    try { paint(unit, 0, 0, made, line, style, type); } finally { cx = page; g.restore(); }
    if (!own) sheet.context.drawImage(unitFlagMaking.canvas, 0, 0, box, box, place.x, place.y, box, box);
    const picture = {x: place.x, y: place.y, side: box, half: half / scale, made, own};
    sheet.places.set(key, picture);
    pictureSheetLaid(sheet, place.x, place.y, box, own ? null : g);
    return picture;
  };
  drawPlanetUnitFlag = function (unit, x, y, r, outline) {
    const fine = unitFlagFineness();
    if (!fine || !(r > 0) || cx.globalAlpha !== 1) return paint(unit, x, y, r, outline);
    const sheet = unitFlagSheet, finer = fine > 1;
    if (sheet.full && !pictureSheetHeld(sheet)) renewUnitFlagSheet();
    const plate = civ6UnitFlagStyle(unit);
    const fill = pcol(unit.owner), tokenInk = unitTokenInk(unit.owner);
    const ink = sel?.id === unit.id ? "#fff2a8" : tokenInk;
    const made = unitFlagPictureRadius(r, DPR, finer ? UNIT_FLAG_FULL_STEP : UNIT_FLAG_PICTURE_STEP);
    // What the picture shows, which is less than the unit has on the smallest flags.
    const style = made * DPR <= UNIT_FLAG_DOT ? "base" : plate, type = made * DPR <= UNIT_FLAG_SPECK ? "warrior" : unit.type;
    const shaped = !!civ6FlagPlateShape(style);
    const plated = typeof CIV6_FLAG_PLATE_SHAPES !== "undefined" ? shaped : !!civ6UnitFlagPlate(style, fill);
    const iconed = typeof CIV6_UNIT_ICON_ATLAS_READY !== "undefined" && typeof CIV6_UNIT_ICON_INDEX !== "undefined"
      ? (CIV6_UNIT_ICON_ATLAS_READY && CIV6_UNIT_ICON_INDEX.has(type))
      : !!civ6UnitIconSprite(type, tokenInk);
    let held = keys.get(unit);
    if (!held || held.plate !== plate || held.fill !== fill || held.ink !== ink ||
        held.tokenInk !== tokenInk || held.outline !== outline || held.type !== unit.type ||
        held.made !== made || held.dpr !== DPR || held.reach !== CIV6_FLAG_PLATE_REACH ||
        held.shaped !== shaped || held.plated !== plated || held.iconed !== iconed || held.fine !== fine) {
      const look = [fill, ink, tokenInk, outline, DPR, CIV6_FLAG_PLATE_REACH, shaped, plated, iconed, fine].join("|");
      const kind = plate + "|" + unit.type + "|" + look;
      // The same flag at the size it had: what to stamp until this one is made.
      const last = held?.kind === kind && held.wiped === sheet.wiped ? held.picture || held.last : null;
      held = {plate, fill, ink, tokenInk, outline, type: unit.type, made, dpr: DPR,
              reach: CIV6_FLAG_PLATE_REACH, shaped, plated, iconed, fine,
              kind, key: made + "|" + style + "|" + type + "|" + look, picture: null, last, wiped: last ? sheet.wiped : -1};
      keys.set(unit, held);
    }
    let picture = held.wiped === sheet.wiped ? held.picture : null;
    if (!picture) {
      picture = sheet.places.get(held.key);
      let standsIn = false;
      if (!picture) {
        const started = performance.now(), soft = typeof PLANET_GPU !== "undefined" && PLANET_GPU?.soft;
        if (soft || unitFlagTimeLeft(started)) {
          picture = make(unit, held.key, made, outline, fine, soft, style, type);
          unitFlagMaking.spent += performance.now() - started;
        } else if (held.last && held.wiped === sheet.wiped) {
          // Up to a quarter off its size: more would show, even for the few frames it is for.
          const by = held.last.made / made;
          standsIn = by > .799 && by < 1.251;
          if (standsIn) picture = held.last;
        }
        if (!picture) return paint(unit, x, y, r, outline);
      }
      if (!standsIn) {
        held.picture = picture;
        held.last = null;
        held.wiped = sheet.wiped;
      }
    }
    const half = picture.half * r / picture.made;
    if (typeof planetGpuOverlayQueueUnitFlag === "function" &&
        planetGpuOverlayQueueUnitFlag(sheet, picture, x - half, y - half, half * 2, half * 2))
      return plate;
    cx.drawImage(picture.own || sheet.canvas, picture.x, picture.y, picture.side, picture.side,
                 x - half, y - half, half * 2, half * 2);
    return plate;
  };
}

// ---- The globe's programs compile while the first world's panels are drawn
//
// `planetGpuMapResources` links the globe's ground and ocean programs and asks
// at once whether they linked, and that answer waits for the graphics process
// to compile them: 226, 243 and 287 ms of the first world's render in three
// boots of the live page on a 4 GB laptop (2026-12-08). That render draws the
// deck and the standings before the globe (`render` in app.js), about a second
// of the page's thread there, so the two are linked as the deck is drawn and
// compile meanwhile (`KHR_parallel_shader_compile`); they are asked about
// where they always were, and the wait was 4-14 ms. It is done only when the
// globe's GPU path would draw this world and has not made its programs, and a
// program linked early is used only for the same shaders and attribute names.
//
// Since 2026-12-22 the page's first script does this sooner, and draws with
// both (`PLANET_GPU_EARLY`, app_palette.js). What is linked here is for a page
// that has no such surface: one opened in the background, or one that made its
// first globe after minutes. The first draw is then made as the globe's
// resources are, so the driver works while the page paints the ground.
{
  const link = planetGpuMapLink, side = drawSide, resources = planetGpuMapResources;
  let early = PLANET_GPU_EARLY;
  planetGpuMapResources = function (gpu) {
    const fresh = gpu.map === undefined, map = resources(gpu);
    if (fresh && map && !(early?.gl === gpu.gl && early.drawn)) planetGpuMapDrawOnce(gpu.gl, map.ground.program, map.ocean.program);
    return map;
  };
  planetGpuMapLink = function (gl, vertex, fragment, attributes) {
    const held = early?.gl === gl ? early.links.get(vertex) : null;
    if (held) {
      early.links.delete(vertex);
      if (held.fragment === fragment && held.attributes === attributes.join()) return held.linked;
      gl.deleteShader(held.linked.vertex);
      gl.deleteShader(held.linked.fragment);
      gl.deleteProgram(held.linked.program);
    }
    return link(gl, vertex, fragment, attributes);
  };
  drawSide = function (...given) {
    if (!early?.drawn) early?.ask?.();                      // not the overlay's, right before a frame
    // Still to be taken over, or taken: there is an early surface.
    const ahead = early && (early.canvas || early.gl === PLANET_GPU?.gl);
    if (!ahead && PLANET_GPU_MAP && PLANET_GPU?.map === undefined && state?.map &&
        !planetGpuMapDeclines(planetCameraBase())) {
      const gl = createPlanetGpu()?.gl;
      if (gl && typeof WebGL2RenderingContext !== "undefined" && gl instanceof WebGL2RenderingContext &&
          gl.getParameter(gl.MAX_VERTEX_ATTRIBS) >= 10 && gl.getParameter(gl.MAX_TEXTURE_IMAGE_UNITS) >= 2) {
        early = {gl, links: new Map()};
        for (const [vertex, fragment, attributes] of [
          [PLANET_GPU_MAP_GROUND_VS, PLANET_GPU_MAP_GROUND_FS, PLANET_GPU_MAP_GROUND_ATTRIBUTES],
          [PLANET_GPU_MAP_OCEAN_VS, PLANET_GPU_MAP_OCEAN_FS, ["aCorner"]]]) {
          early.links.set(vertex, {fragment, attributes: attributes.join(),
                                   linked: link(gl, vertex, fragment, attributes)});
        }
      }
    }
    return side.apply(this, given);
  };
}

// ---- On a lean page a city's badge is stamped from one sheet
//
// Each city on the globe drew a cached glow sprite plus a 21-vertex castle
// silhouette, arched gate, capital pennant, and outer ring (~37 canvas calls
// per city, ~865 calls per frame on a 50-city world). On a lean page each
// distinct (scale, radius, owner, capital, city-state) badge is painted once
// into a slot on one compact 512x512 sheet and stamped with a single drawImage.
//
// Since 2026-12-23 a page that is not lean stamps the badges on its globe too,
// from pictures as much finer as its unit flags' (`unitFlagFineness`) on a
// sheet twice the side; the ones on its minimap it paints. ("Every page stamps
// its cities" in docs/VIEWER_SMOOTHNESS.md.) A city-state's is drawn through:
// that is painted into its picture, a shape at a time as on the page, for a
// picture faded as a whole comes out greyer.
const CITY_BADGE_SHEET_SIDE = 512, CITY_BADGE_FULL_SIDE = 1024;
const cityBadgeSheet = {canvas: null, context: null, full: false, side: CITY_BADGE_SHEET_SIDE, places: new Map(), shelves: new Map(), below: 0, wiped: 0, serial: 0, dirty: []};
// The minimap's badges have a sheet to themselves, in memory as the minimap is.
const cityMiniBadgeSheet = {...cityBadgeSheet, places: new Map(), shelves: new Map(), dirty: []};
function cityBadgeSheetPlace(side, sheet = cityBadgeSheet) {
  let shelf = sheet.shelves.get(side);
  if (!shelf || shelf.x + side > sheet.side) {
    if (side > sheet.side || sheet.below + side > sheet.side) return null;
    shelf = {x: 0, y: sheet.below};
    sheet.below += side;
    sheet.shelves.set(side, shelf);
  }
  const place = {x: shelf.x, y: shelf.y};
  shelf.x += side;
  return place;
}
function wipeCityBadgeSheet(sheet = cityBadgeSheet) {
  sheet.places.clear();
  sheet.shelves.clear();
  sheet.below = 0;
  sheet.wiped++;
  sheet.serial++;
  sheet.dirty.length = 0;
  sheet.context.setTransform(1, 0, 0, 1, 0, 0);
  sheet.context.clearRect(0, 0, sheet.side, sheet.side);
}
function cityBadgeStamp(context, x, y, radius, color, outline, cityState, capital, withAura, badge = true, known = 0) {
  const fine = unitFlagFineness();
  if (!fine || (fine > 1 && !withAura) || !(radius > 0)) return false;
  const scale = known || canvasScale(context) || 1;
  const r = Math.max(.75, radius);
  const step = Math.max(.5, Math.round(r * scale * 2) / 2), through = context.globalAlpha ?? 1;
  const key = `${withAura ? "b" : (badge ? "m" : "s")}|${scale}|${step}|${color}|${outline}|${cityState ? 1 : 0}|${capital ? 1 : 0}|${fine}|${through}`;
  const sheet = withAura ? cityBadgeSheet : cityMiniBadgeSheet;
  if (sheet.full && !pictureSheetHeld(sheet)) { sheet.full = false; wipeCityBadgeSheet(sheet); }
  let picture = sheet.places.get(key);
  if (!picture) {
    const bakeScale = withAura ? scale * fine : scale * 2;
    const r0 = step / scale;
    const half = !withAura || cityState
      ? Math.ceil(r0 * bakeScale * 1.45 + 2)
      : Math.ceil(Math.max(step * 1.1 + CITY_GLOW_BLUR * 2, (r0 + 3 + 1.2) * scale) * fine + 1);
    const side = half * 2;
    const room = fine > 1 ? CITY_BADGE_FULL_SIDE : CITY_BADGE_SHEET_SIDE;
    if (side > room) return false;
    if (!sheet.canvas) {
      sheet.side = room;
      sheet.canvas = document.createElement("canvas");
      sheet.canvas.width = sheet.canvas.height = sheet.side;
      sheet.context = sheet.canvas.getContext("2d", withAura ? undefined : {willReadFrequently: true});
    }
    let place = cityBadgeSheetPlace(side, sheet);
    if (!place && pictureSheetHeld(sheet)) { sheet.full = true; return false; }
    if (!place) { wipeCityBadgeSheet(sheet); place = cityBadgeSheetPlace(side, sheet); }
    if (!place) return false;
    const g = sheet.context;
    g.save();
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.beginPath(); g.rect(place.x, place.y, side, side); g.clip();
    g.setTransform(bakeScale, 0, 0, bakeScale, place.x + half, place.y + half);
    g.globalAlpha = through;
    if (withAura && !cityState) {
      const away = sheet.side * 2;
      g.save();
      g.shadowColor = color;
      g.shadowBlur = CITY_GLOW_BLUR * fine;    // in the picture's pixels
      g.shadowOffsetX = away;
      drawCityIcon(g, -away / bakeScale, 0, r0, color, outline, false, capital, badge);
      g.restore();
    }
    drawCityIcon(g, 0, 0, r0, color, outline, cityState, capital, badge);
    if (withAura && !cityState) {
      g.strokeStyle = color; g.lineWidth = 1.2;
      g.beginPath(); g.arc(0, 0, r0 + 3, 0, 7); g.stroke();
    }
    g.restore();
    picture = {x: place.x, y: place.y, side, half: half / bakeScale, step};
    sheet.places.set(key, picture);
    pictureSheetLaid(sheet, place.x, place.y, side);
  }
  const half = picture.half * (r * scale / picture.step);
  if (withAura && typeof planetGpuOverlayQueueCityBadge === "function" &&
      typeof cx !== "undefined" && context === cx &&
      planetGpuOverlayQueueCityBadge(sheet, picture, x - half, y - half, half * 2, half * 2, 1))
    return true;
  context.globalAlpha = 1;
  context.drawImage(sheet.canvas, picture.x, picture.y, picture.side, picture.side,
                    x - half, y - half, half * 2, half * 2);
  context.globalAlpha = through;
  return true;
}
drawPlanetCityStamp = function (context, x, y, radius, color, outline, cityState, capital, scale) {
  return cityBadgeStamp(context, x, y, radius, color, outline, cityState, capital, true, true, scale);
};
drawPlanetMiniCityStamp = function (context, x, y, radius, color, outline, cityState, capital, badge = true, scale) {
  return cityBadgeStamp(context, x, y, radius, color, outline, cityState, capital, false, badge, scale);
};

// ---- On a lean page a natural wonder is stamped from a sheet too
//
// A wonder on the globe was a dozen canvas shapes inside a clip of its own
// hexes, and all of the wonders' outlines three strokes round the whole ball
// for each weight of line, on every frame it turned: 8.6 ms a frame of the
// graphics process on a 4 GB laptop, with seven of them in the world. The same
// painters now paint each wonder once, at the next size up a ladder a factor
// of 1.25 apart, and `planetGpuOverlayFlush` stamps it under the outlines,
// the cities and the units. The picture is not clipped: the art is laid out to
// stand inside its hexes and the outline is drawn over what reaches them.
//
// A page that is not lean has them as much finer as its flags and as close a
// ladder, on a sheet twice the side. Asked for more than the sheet holds at
// once, either kind paints them until it is asked for something else.
const WONDER_PICTURE_STEP = 1.25;
const wonderPictureSheet = {canvas: null, context: null, overfull: "", side: CITY_BADGE_SHEET_SIDE, places: new Map(), shelves: new Map(), below: 0, wiped: 0, serial: 0, dirty: []};
// How far from its middle a wonder's art reaches, in the painters' own units:
// the tallest silhouette there is, on `hexes` of them (`paintNaturalWonder`).
function wonderPictureReach(hexes) {
  return 34 * (S / 31) * Math.max(1, Math.sqrt(hexes) * .92) * .66;
}
function wonderPictureStep(scale, fine) {
  const ladder = fine > 1 ? UNIT_FLAG_FULL_STEP : WONDER_PICTURE_STEP;
  return ladder ** Math.ceil(Math.log(Math.max(.25, scale * DPR)) / Math.log(ladder) - 1e-9);
}
// The picture of one wonder at `scale`, or null when the sheet cannot hold it.
function wonderPicture(feature, entries, scale, through = 1) {
  const sheet = wonderPictureSheet, fine = Math.max(1, unitFlagFineness());
  const step = wonderPictureStep(scale, fine);
  const key = `${feature}|${entries.length}|${step}|${LITF}|${fine}|${through}`;
  const held = sheet.places.get(key);
  if (held) return held;
  // Room in eights of a picture's half, so that wonders of a few sizes share a shelf.
  const made = step * fine;
  const half = Math.ceil((wonderPictureReach(entries.length) * made + 1) / 8) * 8, side = half * 2;
  const room = sheet.canvas ? sheet.side : fine > 1 ? CITY_BADGE_FULL_SIDE : CITY_BADGE_SHEET_SIDE;
  if (side > room || !NATURAL_WONDER_ART[feature]) return null;
  if (!sheet.canvas) {
    sheet.side = room;
    sheet.canvas = document.createElement("canvas");
    sheet.canvas.width = sheet.canvas.height = room;
    sheet.context = sheet.canvas.getContext("2d");
  }
  let place = cityBadgeSheetPlace(side, sheet);
  if (!place) { wipeCityBadgeSheet(sheet); place = cityBadgeSheetPlace(side, sheet); }
  const g = sheet.context, page = cx;
  g.save();
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.beginPath(); g.rect(place.x, place.y, side, side); g.clip();
  g.setTransform(made, 0, 0, made, place.x + half, place.y + half);
  g.globalAlpha = through;    // out of a player's sight it is painted through, a shape at a time
  cx = g;
  try { paintNaturalWonder(feature, 0, 0, entries); } finally { cx = page; g.restore(); }
  const picture = {x: place.x, y: place.y, side, half: half / made};
  sheet.places.set(key, picture);
  pictureSheetLaid(sheet, place.x, place.y, side);
  return picture;
}
{
  const paint = drawPlanetNaturalWonders;
  const mean = (entries, of) => entries.reduce((sum, entry) => sum + of(entry), 0) / entries.length;
  drawPlanetNaturalWonders = function (cells, visible, spectator) {
    if (!planetGpuOverlayActive()) return paint(cells, visible, spectator);
    if (mapLens) {   // the lens tints a wonder after it, on the page
      planetGpuOverlayState.wonderOnPage = true;
      return paint(cells, visible, spectator);
    }
    const wonders = [...buildPlanetNaturalWonderPlacements(cells).values()].map(({feature, entries}) => ({
      feature, entries, scale: mean(entries, planetStrategicScale),
      through: mean(entries, entry => planetStrategicAlpha(entry, visible, spectator)),
      x: mean(entries, entry => entry.center.x), y: mean(entries, entry => entry.center.y)}));
    // A sheet wiped for a later picture has lost the earlier ones: ask again.
    let pictures = [null], wiped = wonderPictureSheet.wiped;
    const asked = wonders.map(({feature, entries, scale, through}) => `${feature} ${entries.length} ${through} ${wonderPictureStep(scale, unitFlagFineness())}`).join();
    for (let tries = 0; tries < 2 && wonderPictureSheet.overfull !== asked; tries++) {
      wiped = wonderPictureSheet.wiped;
      pictures = wonders.map(wonder => wonderPicture(wonder.feature, wonder.entries, wonder.scale, wonder.through));
      if (wiped === wonderPictureSheet.wiped) break;
    }
    if (wiped !== wonderPictureSheet.wiped || pictures.includes(null)) {
      wonderPictureSheet.overfull = asked;
      planetGpuOverlayState.wonderOnPage = true;
      return paint(cells, visible, spectator);
    }
    wonders.forEach(({x, y, scale}, index) => {
      const half = pictures[index].half * scale;
      planetGpuOverlayQueueWonder(wonderPictureSheet, pictures[index], x - half, y - half, half * 2, half * 2);
    });
  };
}

// ---- A lens on this globe
//
// A map lens used to stand the whole-globe path down, so the page painted every
// tile's ground, coast and landmark again by hand on every frame, sixteen frames
// a second on a slow computer where the plain map had thirty-one. Nothing on the
// ground has changed under a lens: it lays one colour over each tile. That colour
// travels with the tile (`iMark.zw`, unused until then) and the graphics processor
// mixes it in last, over the ink and the landmarks, where the page laid it.
//
// What a lens writes (a number on a tile, a ring or a bar at a city, a continent's
// name) stays on the page's canvas. Units and cities have to come out over it, and
// the overlay's lie under that canvas, so a lens that writes has them painted by the
// page (`planetLensWrites`). The Settler lens is only outlines, over the same ground.
function planetLensTinted() {
  return mapLens && mapLens !== "settler" && mapLens !== "empire" ? `${mapLens}|${RULES ? 1 : 0}` : "";
}
function planetLensHasValues() {
  return mapLens === "appeal" || mapLens === "tourism" || Boolean(districtLensDistrict());
}
// The same number on a tile takes a cell this wide to be read.
const PLANET_LENS_VALUE_INRADIUS = 6.5;
function planetLensValuesFit(map) {
  return planetCamera().radius * cam.scale * (map?.inradiusMax ?? Infinity) > PLANET_LENS_VALUE_INRADIUS;
}
function planetLensWrites(map) {
  if (!mapLens || mapLens === "political" || mapLens === "government") return false;
  return !planetLensHasValues() || planetLensValuesFit(map);
}
// Over the whole known world, not the side in view: the strongest tourism is what
// the other tiles' colours are measured against, and they must not change as it turns.
let planetLensSaid = {state: null, context: null};
function planetLensContext() {
  if (planetLensSaid.state !== state) planetLensSaid = {state, context: mapLensContext(state.map.tiles)};
  return planetLensSaid.context;
}
// Each cell's tint, and `changed(index)` for every one that is not what it was.
function planetLensTints(map, data, tiles, lens, changed) {
  const context = lens ? planetLensContext() : null, packed = new Map();
  for (let index = 0; index < tiles.length; index++) {
    const at = index * 8 + 6, tile = tiles[index];
    let colour = 0, alpha = 0;
    if (lens && tile && !isNaturalWonder(tile.feature)) {
      const style = lensTileStyle(tile, context);
      if (style) {
        colour = packed.get(style.fill);
        if (colour === undefined) {
          const [red, green, blue] = rgbOf(style.fill);
          packed.set(style.fill, colour = red * 65536 + green * 256 + blue);
        }
        alpha = Math.fround(style.alpha);
      }
    }
    if (data[at] === colour && data[at + 1] === alpha) continue;
    data[at] = colour; data[at + 1] = alpha;
    changed(index);
  }
}
// Every known tile on this side of the world and where its centre falls: three
// products each, with none of the corners `planetCells` projects.
function planetLensCenters(visit = null) {
  const {camera, scale, centerX, centerY} = PLANET_HIT_FRAME, map = PLANET_GPU.map;
  const {right, up, out} = planetViewBasis(camera), radius = camera.radius * scale, found = [];
  const behind = planetEdge(camera, scale, centerX, centerY);
  for (let index = 0; index < map.cells.length; index++) {
    const cell = map.cells[index], z = dot3(cell.center, out);
    if (z <= behind) continue;
    const tile = TMAP.get(map.cellKeys[index]);
    if (!tile) continue;
    const x = dot3(cell.center, right), y = dot3(cell.center, up), length = radius * planetGpuSpread(camera.chart, x, y, z);
    const center = {x: centerX + x * length, y: centerY - y * length, z};
    if (visit) visit(tile, center, cell); else found.push({tile, center});
  }
  return found;
}
function drawPlanetLensValue(tile, center, inradius) {
  if (!(inradius > PLANET_LENS_VALUE_INRADIUS)) return;
  const value = lensTileValue(tile), alpha = cx.globalAlpha;
  if (!value) return;
  cx.globalAlpha = 1;
  drawCityStrokedText(cx, value, center.x, center.y, 900, 8, "#fff7de", "#101514", 2.6, "middle", "Inter,sans-serif");
  cx.globalAlpha = alpha;
}
function drawPlanetLensValues() {
  if (!planetLensValuesFit(PLANET_GPU.map)) return;
  const {camera, scale, centerX, centerY} = PLANET_HIT_FRAME, radius = camera.radius * scale;
  const context = planetLensContext();
  planetLensCenters((tile, center, cell) => {
    if (center.x < -40 || center.x > MAPW + 40 || center.y < -40 || center.y > MAPH + 40) return;
    // Only a tile the lens colours says a number: the sea has an appeal too.
    if (lensTileValue(tile) && lensTileStyle(tile, context))
      drawPlanetLensValue(tile, center, planetCellInradiusFromCache(cell, center, camera, scale, centerX, centerY, radius));
  });
}
// What a lens says under a city, hung from its top edge. The size follows the
// city's cell, so it is asked for as the picture's own size with an outline to
// match: three pictures of each label at most, however the globe turns.
function drawLensCityText(text, x, y, scale) {
  const size = 8.2 * scale, type = Math.max(8, Math.ceil(size));
  drawCityStrokedText(cx, text, x, y, 850, size, "#fff5d9", "#07100e", 2.6 * type / 8.2, "top", "Inter,sans-serif");
}
// How many steps each tile within `reach` of `pos` is from it, by key, on a globe.
// A tile's row and column say nothing there about what is near it, so it is walked
// from neighbour to neighbour. A walk from a city is kept: the lenses ask on every
// draw, and a world does not change its shape.
const globeWalks = {
  globe: null, from: new Map(),
};
function tilesWithin(pos, reach) {
  if (globeWalks.globe !== PLANET) { globeWalks.globe = PLANET; globeWalks.from.clear(); }
  const about = `${key(pos)}|${reach}`, kept = globeWalks.from.get(about);
  if (kept) return kept;
  const steps = new Map([[key(pos), 0]]);
  let ring = [key(pos)];
  for (let far = 1; far <= reach; far++) {
    const next = [];
    for (const at of ring) for (const beside of PLANET?.cells?.get(at)?.nbrs || []) {
      if (steps.has(beside)) continue;
      steps.set(beside, far); next.push(beside);
    }
    ring = next;
  }
  if (reach > 2) globeWalks.from.set(about, steps);
  return steps;
}
// About how many steps apart two tiles of a globe are, by the angle between them:
// exact to two, a step out now and then beyond. It is for "which is nearer"; where a
// rule draws the line, `tilesWithin` walks it.
function globeSteps(a, b) {
  const here = PLANET?.cells?.get(key(a)), there = PLANET?.cells?.get(key(b));
  if (!here || !there) return hexDist(a, b);
  const angle = (one, two) => Math.acos(Math.max(-1, Math.min(1,
    one.center[0] * two.center[0] + one.center[1] * two.center[1] + one.center[2] * two.center[2])));
  if (here.step === undefined) {
    const beside = here.nbrs.map(at => PLANET.cells.get(at)).filter(Boolean);
    here.step = beside.reduce((sum, cell) => sum + angle(here, cell), 0) / (beside.length || 1) || 1;
  }
  return Math.ceil(angle(here, there) / here.step - .15);
}
// The tiles within two of a site, each with its distance from it.
function settleDisk(pos) {
  const disk = planetMap()
    ? [...tilesWithin(pos, 2)].map(([at, distance]) => [TMAP.get(at), distance])
    : SETTLE_DISK.map(d => [nbrTile(pos, d), Math.max(Math.abs(d[0]), Math.abs(d[1]), Math.abs(d[0] + d[1]))]);
  return disk.filter(([tile]) => tile);
}
// How far a tile is from a city, as far as settling asks: past five is Infinity on a globe.
function settleDistance(city, pos) {
  return planetMap() ? tilesWithin(city, 5).get(key(pos)) ?? Infinity : whexDist(pos, city);
}
// Whether a tile is within three of a city. The cities' places decide it, not the
// turn, and the Settler lens asks it of every free tile on every turn.
const settleNear = {
  state: null, about: "", tiles: new Map(),
};
function settleTooNearCity(pos) {
  if (settleNear.state !== state) {
    const about = JSON.stringify([state.seed, state.map.width, state.map.height, mapWrapsX(), mapWrapsY(),
                                  state.cities.map(city => city.pos)]);
    if (about !== settleNear.about) { settleNear.about = about; settleNear.tiles.clear(); }
    settleNear.state = state;
  }
  const tileKey = key(pos);
  let near = settleNear.tiles.get(tileKey);
  if (near === undefined) settleNear.tiles.set(tileKey, near = state.cities.some(city => settleDistance(city.pos, pos) < 4));
  return near;
}
// The cell a city stands on, out of the frame's own or, where the frame holds
// only the cells that carry ink, projected now.
function planetLensCellAt(cells, gpuMode) {
  const held = new Map(cells.map(cell => [key(cell.tile.pos), cell]));
  if (!gpuMode) return pos => held.get(key(pos));
  const {camera, scale, centerX, centerY} = PLANET_HIT_FRAME, behind = planetEdge(camera, scale, centerX, centerY);
  return pos => {
    const tileKey = key(pos);
    if (!held.has(tileKey)) {
      const tile = TMAP.get(tileKey);
      held.set(tileKey, tile ? planetCellEntry(tile, camera, scale, centerX, centerY, behind) : null);
    }
    return held.get(tileKey);
  };
}

// ---- Tile yields are stamped from a sheet
//
// With tile yields shown (Y, or the lens menu), every tile in view had its signs
// painted on every frame: each kind's plate, with a blurred shadow of its own, then
// each icon, and a ring where the tile is worked, all cut to the tile. A blurred
// shadow is half a millisecond of the graphics process's time on a 4 GB laptop, and
// a standard map seen whole has 1,700 tiles in view: a frame took over a second,
// and zoomed in it was 7 or 8 a second ("Tile yields are stamped" in
// docs/VIEWER_SMOOTHNESS.md).
//
// There are only so many different clusters of signs, whatever the map: a kind
// and how many of it. Each is painted once at a size, by the page's own painter, on
// a canvas the processor paints, and laid on one sheet, as a unit's flag is; so is
// a ring of each size. A tile stamps its own: in the overlay where there is one, but
// for a tile under a city's name or plate, which the page's own canvas has over it.
// They are cut to the tile only where one would leave it by more than a pixel: 900
// clips were four fifths of a frame. A tile out of sight is drawn through: its
// pictures are painted through, a shape at a time, as the painter does it.
//
// They are made as the time allows (`unitFlagTimeLeft`), all but the first of each,
// which is made at the size of the nearest tile and stands in for the others.
// `?fx=full` paints them all, to be compared with.
const TILE_YIELD_UNIT = 4.4;      // a sign's radius in a tile's own measure, close in
const TILE_YIELD_BOX = 256;       // a picture past this is painted: few tiles are in view then
const TILE_YIELD_SHEET_START = 1024;   // doubled once, zoomed in
const tileYieldSheet = {canvas: null, context: null, full: false, side: 0, places: new Map(), shelves: new Map(), below: 0, wiped: 0, serial: 0, dirty: []};
{
  const paint = drawPlanetTileYieldOverlay, sheet = tileYieldSheet;
  const pieces = new Map(), plans = new Map(), found = [];
  // As fine as a flag's on an ordinary page, everywhere: they are small, and a lean page's icons need it most.
  const fine = UNIT_FLAG_FULL_FINE, step = UNIT_FLAG_FULL_STEP, climb = Math.log(step);
  let planned = new WeakMap(), asked = "", frame = 0, wipedIn = -1, lateIn = -1, soft = false, nearest = 0;
  // What each tile shows, which a turning globe asks for on every frame and a new state changes.
  const showsNone = (now = {}) => ({state: null, worked: null, visible: null, size: 0, r: 0, ...now, of: new Map(), map: null, tiles: null});
  let shown = showsNone();
  const forget = () => {
    pieces.clear(); plans.clear(); planned = new WeakMap(); shown = showsNone(); sheet.full = false;
    if (sheet.canvas) wipeCityBadgeSheet(sheet);
  };
  // A full sheet begun again, larger while it can be.
  const renew = () => {
    sheet.full = false;
    if (sheet.side < UNIT_FLAG_SHEET_SIDE) sheet.canvas.width = sheet.canvas.height = sheet.side = UNIT_FLAG_SHEET_SIDE;
    wipeCityBadgeSheet(sheet);
  };
  const pieceOf = (key, half, blur, draw) => {
    let piece = pieces.get(key);
    if (!piece) pieces.set(key, piece = {half, blur, draw, wiped: -1, made: null});
    return piece;
  };
  const plan = (yields, r) => {
    const at = tileYieldPlan(yields, r);
    if (!at) return null;
    const signs = at.clusters.map(({kind, signs, x, y}) => {
      const amount = Math.round(Number(yields[kind]) * 10) / 10;
      const made = yieldPipCluster(kind, amount, TILE_YIELD_UNIT), widest = Math.max(...made.signs.map(sign => sign.r));
      // The painter's shadow, in device pixels whatever the tile's size.
      const blur = leanEffects() ? 0 : Math.max(1.1, widest * .3) * 1.5 + Math.max(.35, widest * .12);
      return {x, y, size: signs[0].r / made.signs[0].r,
              piece: pieceOf(kind + "|" + amount, Math.max(made.width, made.height) / 2, blur, shadow => drawYieldCluster(made.signs, 0, 0, shadow))};
    });
    const size = r / TILE_YIELD_UNIT, around = Math.round(Math.hypot(at.width, at.height) / 2 / size * 20) / 20;
    const ring = {x: 0, y: at.middle, size, piece: pieceOf("ring|" + around, around + 3, 0, () => drawWorkedYieldRing(0, 0, around * 2, 0, TILE_YIELD_UNIT))};
    const reach = Math.hypot(at.width / 2, Math.abs(at.middle) + at.height / 2);
    // A ring is that far round, and 1.25 and half its line beyond (`drawWorkedYieldRing`).
    return {signs, worked: [ring, ...signs], reach, ringReach: Math.max(reach, Math.abs(at.middle) + (around + 2.3) * size)};
  };
  const planOf = (tile, r) => {
    const own = tile.yields, last = own ? planned.get(tile) : null;
    if (last && last.r === r && last.food === own.food && last.production === own.production && last.gold === own.gold &&
        last.science === own.science && last.culture === own.culture && last.faith === own.faith) return last.plan;
    const full = tileYieldFull(tile), key = `${r}|${full.food}|${full.production}|${full.gold}|${full.science}|${full.culture}|${full.faith}`;
    let at = plans.get(key);
    if (at === undefined) {
      if (plans.size > 4000) plans.clear();
      plans.set(key, at = plan(full, r));
    }
    if (own) planned.set(tile, {r, food: own.food, production: own.production, gold: own.gold,
                                science: own.science, culture: own.culture, faith: own.faith, plan: at});
    return at;
  };
  const shownOn = (tile, r, worked, visible) => {
    const at = tile.district || tile.wonder ? null : planOf(tile, r);
    if (!at) return null;
    const pos = key(tile.pos), ringed = worked.has(pos);
    return {pos, ringed, signs: ringed ? at.worked : at.signs, reach: ringed ? at.ringReach : at.reach,
            out: !visible || visible.has(pos) ? 0 : 1};
  };
  const rung = px => Math.ceil(Math.log(Math.max(1, px)) / climb - 1e-9);
  // Half a picture's side, in its own pixels. A shelf of the sheet is of one height, so there are few of them.
  const halfOf = (piece, n) => {
    const half = piece.half * step ** n / TILE_YIELD_UNIT * fine + piece.blur * fine * Math.sqrt(step) + 1;
    const by = half <= 16 ? 2 : half <= 32 ? 4 : half <= 64 ? 8 : 16;
    return Math.ceil(half / by) * by;
  };
  const make = (piece, n, out) => {
    const half = halfOf(piece, n), side = half * 2, scale = step ** n / TILE_YIELD_UNIT * fine;
    if (!soft && !sheet.canvas) {
      sheet.side = TILE_YIELD_SHEET_START;
      sheet.canvas = document.createElement("canvas");
      sheet.canvas.width = sheet.canvas.height = sheet.side;
      sheet.context = sheet.canvas.getContext("2d");
    }
    // Where the processor stamps, a sheet is copied whole after each new picture on it: there each has its own.
    const own = soft ? document.createElement("canvas") : null;
    if (own) own.width = own.height = side;
    let place = own ? {x: 0, y: 0} : cityBadgeSheetPlace(side, sheet);
    if (!place && pictureSheetHeld(sheet)) sheet.full = true;
    else if (!place && wipedIn !== frame) {
      wipedIn = frame;
      renew();
      place = cityBadgeSheetPlace(side, sheet);
    }
    if (!place) return null;
    const g = own ? own.getContext("2d") : unitFlagMakingContext(side), page = cx;
    g.save();
    g.beginPath(); g.rect(0, 0, side, side); g.clip();
    g.setTransform(scale, 0, 0, scale, half, half);
    if (out) g.globalAlpha = TILE_OUT_OF_SIGHT;
    cx = g;
    try { piece.draw(fine * Math.sqrt(step)); } finally { cx = page; g.restore(); }
    if (!own) {
      sheet.context.drawImage(unitFlagMaking.canvas, 0, 0, side, side, place.x, place.y, side, side);
      pictureSheetLaid(sheet, place.x, place.y, side, g);
    }
    return {x: place.x, y: place.y, side, half: half / scale, own};
  };
  // The picture of `piece` on step `n` of the ladder of sizes: its own, or one that stands in. Null: paint it.
  const pictureOf = (piece, n, out) => {
    if (piece.wiped !== sheet.wiped) { piece.wiped = sheet.wiped; piece.made = [[], []]; }
    const made = piece.made[out], held = made[n];
    if (held) return held;
    if (halfOf(piece, n) * 2 > TILE_YIELD_BOX) return null;
    const first = !made.length, started = first || soft || lateIn !== frame ? performance.now() : 0;
    // Once this frame's time is spent, the clock is not asked for each of the rest.
    if (!first && !soft && lateIn !== frame && !unitFlagTimeLeft(started)) lateIn = frame;
    if (first || soft || lateIn !== frame) {
      const size = first && !soft && nearest > n && halfOf(piece, nearest) * 2 <= TILE_YIELD_BOX ? nearest : n;
      const picture = make(piece, size, out);
      unitFlagMaking.spent += performance.now() - started;
      if (picture) {
        if (piece.wiped !== sheet.wiped) { piece.wiped = sheet.wiped; piece.made = [[], []]; }
        return piece.made[out][size] = picture;
      }
    }
    // A larger one, or a smaller that is still as fine as the page (1.8 over 1.118 five times); failing those, any.
    for (let d = 1; d < 64; d++) if (made[n + d] || (d < 6 && made[n - d])) return made[n + d] || made[n - d];
    for (let d = 6; d <= n; d++) if (made[n - d]) return made[n - d];
    return null;
  };
  // The tiles in view that show something, or that the catalog has yet to say of, the
  // nearest last: the globe's own list is a few hundred then (`planetGpuMapOverlayCells`),
  // and to list them all for this had every other layer go over 1,700 as well.
  const showing = ({camera, scale, centerX, centerY}, map, city, r, worked, sight) => {
    if (shown.map !== map) {
      shown.map = map; shown.tiles = [];
      map.cells.forEach((cell, index) => {
        const name = map.cellKeys[index], tile = TMAP.get(name);
        if (tile) shown.tiles.push({name, tile, cell, shows: undefined});
      });
    }
    const place = planetNearPlacer(camera, scale, centerX, centerY), view = {camera, scale, centerX, centerY, radius: camera.radius * scale};
    const out = []; let near = 0;
    for (const it of shown.tiles) {
      if (it.shows === null || (city && !city.has(it.name))) continue;
      const center = place(it.cell);
      if (!center) continue;
      let shows = it.shows;
      if (shows === undefined) {
        shows = shownOn(it.tile, r, worked, sight);
        if (it.tile.yields) it.shows = shows;
        if (!shows) continue;
      }
      const entry = new PlanetNearCell(it.tile, it.cell, center, view);
      entry.shows = shows;
      if (out.length && center.z > out[near].center.z) near = out.length;
      out.push(entry);
    }
    if (out.length) out.push(...out.splice(near, 1));
    return out;
  };
  drawPlanetTileYieldOverlay = function (cells, visible, spectator) {
    const city = SHOW_YIELDS ? null : cityYieldTiles();
    if (!SHOW_YIELDS && !city) {
      if (sheet.canvas) { forget(); sheet.canvas.width = sheet.canvas.height = 0; sheet.canvas = sheet.context = null; }
      return;
    }
    if (cam.scale < .5) return;
    const few = typeof PLANET_HIT_FRAME !== "undefined" && PLANET_HIT_FRAME?.few ? PLANET_HIT_FRAME : null;
    const alone = few && unitFlagFineness() && !few.camera.chart;
    if (few && !alone) cells = planetGpuMapNearCells(PLANET_GPU.map, few.camera, few.scale, few.centerX, few.centerY);
    if (!alone && !cells.length) return;
    if (!unitFlagFineness()) return paint(cells, visible, spectator);
    soft = !!(typeof PLANET_GPU !== "undefined" && PLANET_GPU?.soft);
    // What a picture is made of: painted without its art, or for another screen, it is not kept.
    const now = `${leanEffects()}|${DPR}|${CIV6_YIELD_ICON_ATLAS_READY}|${soft}`;
    if (now !== asked) { asked = now; forget(); }
    else if (sheet.full) renew();
    frame++;
    const overlay = typeof planetGpuOverlayQueueYield === "function" && planetGpuOverlayActive() && !soft;
    const worked = planetWorkedTileSet(state.cities), r = Math.round(tileYieldRadius() * 20) / 20;
    const sight = spectator ? null : visible, size = sight ? sight.size : 0;
    if (shown.state !== state || shown.worked !== worked || shown.visible !== sight || shown.size !== size || shown.r !== r)
      shown = showsNone({state, worked, visible: sight, size, r});
    if (alone) cells = showing(few, PLANET_GPU.map, city, r, worked, sight);
    if (!cells.length) return;
    nearest = rung(r * planetStrategicScale(cells[cells.length - 1]) * DPR);
    for (const entry of cells) {
      const {tile} = entry;
      let shows = alone ? entry.shows : shown.of.get(tile);
      if (shows === undefined) {
        shows = shownOn(tile, r, worked, sight);
        if (tile.yields) shown.of.set(tile, shows);   // else they are the catalog's, which may still arrive
      }
      if (!shows || (city && !city.has(shows.pos))) continue;
      const inradius = planetCellInradius(entry);
      if (inradius < 2) continue;
      const {signs, out, ringed} = shows, scale = inradius / PLANET_STRATEGIC_INRADIUS;
      const own = rung(TILE_YIELD_UNIT * scale * DPR);
      let before = -1, whole = true;
      // A picture made for this tile may have wiped the sheet of those found before it: then they are found again.
      for (let tries = 0; tries < 2 && before !== sheet.wiped; tries++) {
        before = sheet.wiped; whole = true;
        for (let i = 0; i < signs.length; i++) {
          const {piece, size} = signs[i];
          found[i] = pictureOf(piece, size === 1 ? own : rung(TILE_YIELD_UNIT * size * scale * DPR), out);
          if (!found[i]) whole = false;
        }
      }
      if (!whole || before !== sheet.wiped) {
        withPlanetStrategicCell(entry, visible, spectator, () => drawTileYields(tile, 0, 0, ringed));
        continue;
      }
      const cut = shows.reach * scale > inradius + 1;
      const there = overlay && !cut && !planetGpuOverlayOnInk(entry.center.x, entry.center.y, inradius);
      if (cut) { cx.save(); planetPath(cx, entry.points); cx.clip(); }
      for (let i = 0; i < signs.length; i++) {
        const {x, y, size} = signs[i], picture = found[i], half = picture.half * size * scale;
        const left = entry.center.x + x * scale - half, top = entry.center.y + y * scale - half;
        if (there) planetGpuOverlayQueueYield(sheet, picture, left, top, half * 2, half * 2);
        else cx.drawImage(picture.own || sheet.canvas, picture.x, picture.y, picture.side, picture.side, left, top, half * 2, half * 2);
      }
      if (cut) cx.restore();
    }
  };
}
// ---- end of the yields' sheet

// ---- A flat map seen from afar stamps its landmarks
//
// With a whole world in view a tile is 3 to 13 pixels wide, and its hill, mine,
// badge or district was inked at that size as it is on a tile that fills the
// screen: some sixty canvas calls each, a thousand tiles, once a turn. Most of
// them are alike: 64 pictures cover four marked tiles of five. So a kind of
// tile is painted once on a sheet, and every tile of that kind is stamped.
//
// What a kind is, the globe's marks have worked out: all a tile says that its
// painters read (`planetGpuMapMarkFields`). Those a drawing finds missing are painted
// on the sheet before it stamps any, the commonest first: a sheet written to between
// two stamps would be copied each time.
// A map unit is less than this many points wide and less than this many of the canvas's
// pixels; and a picture has so many pixels for each one that it covers.
const FLAT_MARK_FAR = .5, FLAT_MARK_SHARP = .8, FLAT_MARK_FINE = 1.75;
// Half a picture, in map units: the glow round a wonder on a hill is what reaches furthest.
const FLAT_MARK_HALF = S * 1.6, FLAT_MARK_ACROSS = 24, FLAT_MARK_SIDE = 2048;
const FLAT_MARK_TILES = new WeakMap();
const flatMarks = {
  canvas: null, context: null, places: new Map(), free: [], next: 0, across: 0, side: 0, fine: 0, about: "", drawing: 0, rot: 0,
};
function beginFlatMarks(fine, about) {
  const sheet = flatMarks, side = 2 * (Math.ceil(FLAT_MARK_HALF * fine) + 1);
  const across = Math.min(FLAT_MARK_ACROSS, Math.floor(FLAT_MARK_SIDE / side));
  if (!sheet.canvas) { sheet.canvas = document.createElement("canvas"); sheet.context = sheet.canvas.getContext("2d"); }
  sheet.canvas.width = sheet.canvas.height = side * across;
  for (const place of sheet.places.values()) place.kind = null;
  sheet.places.clear(); sheet.free.length = 0;
  Object.assign(sheet, {fine, about, side, across, next: 0});
}
function dropFlatMarks() {
  dropFlatTowns();
  const sheet = flatMarks;
  if (!sheet.canvas) return;
  sheet.canvas.width = sheet.canvas.height = 0;
  Object.assign(sheet, {canvas: null, context: null, fine: 0});
}
// For one drawing of the ground: `ready` is given its tiles and paints the pictures that
// are missing, `stamp` answers whether a tile is dealt with. Null when the map is too near,
// or is being turned: a landmark is cut to its hex, which turns with the map while the
// landmark does not, so a sheet is of one bearing. A player's map keeps to one until it
// has found north, and one that a hand is turning has another in every drawing.
function flatMarkStamper(cityTiles, campSet, districtBuildings) {
  const shown = cam.scale * DPR;
  const turning = flatMarks.rot !== cam.rot;
  flatMarks.rot = cam.rot;
  if (cam.scale >= FLAT_MARK_FAR || shown >= FLAT_MARK_SHARP || turning) return null;
  const sheet = flatMarks, near = sheet.fine / (shown * FLAT_MARK_FINE);
  const about = [state.seed, SHOW_RESOURCES, RESOURCE_DISPLAY, SHOW_ARTIFACT_SITES,
                 shouldDrawResourceBadges(), state.view_player ?? "", cam.rot].join("|");
  if (!(near >= .75 && near <= 1.4) || sheet.about !== about) beginFlatMarks(shown * FLAT_MARK_FINE, about);
  const {canvas, places, side} = sheet, half = side / 2 / sheet.fine, drawing = ++sheet.drawing;
  // Weather that moves is not the tile's own, and stays on the page.
  const weather = new Set();
  for (const event of state.active_disasters || []) for (const pos of event.tiles || []) weather.add(key(pos));
  const paintMissing = missing => {
    const squares = sheet.across ** 2;
    // Kinds that this drawing has no use for give up their squares.
    if (missing.size > squares - sheet.next + sheet.free.length)
      for (const [kind, place] of places)
        if (place.used !== drawing) { places.delete(kind); place.kind = null; sheet.free.push(place); }
    for (const [kind, alike] of [...missing].sort((a, b) => b[1].length - a[1].length)) {
      let place = sheet.free.pop();
      if (!place) {
        if (sheet.next === squares) break;
        const n = sheet.next++;
        place = {x: n % sheet.across * side, y: Math.floor(n / sheet.across) * side};
      }
      const made = {x: place.x, y: place.y, kind, used: drawing}, {t, k} = alike[0];
      paintFlatMark(made.x, made.y, () => drawFlatTileMarks(t, k, 0, 0, cityTiles, campSet, districtBuildings));
      places.set(kind, made);
      for (const {own} of alike) own.place = made;
    }
  };
  return {
    ready(onscreen) {
      const missing = new Map();
      for (const [, , t] of onscreen) {
        if (isNaturalWonder(t.feature)) continue;      // it is painted whole, over all its tiles
        const k = key(t.pos);
        let own = FLAT_MARK_TILES.get(t);
        if (!own || own.about !== about) {
          const badge = resourceMarkerVisible(t);
          own = {about, badge, place: null, camp: false, seated: false, buildings: "", drawing: 0, inked: false,
                 bare: !(t.terrain === "mountain" || t.feature || t.hills || t.improvement || badge || t.district ||
                         t.wonder || t.storm || t.drought || t.flooded || t.submerged)};
          FLAT_MARK_TILES.set(t, own);
        }
        const camp = campSet.has(k);
        own.drawing = drawing; own.inked = weather.size > 0 && weather.has(k);
        if (own.inked || own.bare && !camp) { own.place = null; continue; }
        const seated = hillSeatsLow(t, k, cityTiles);
        const buildings = t.district ? JSON.stringify(districtBuildings.get(k) || null) : "";
        if (!own.place?.kind || own.camp !== camp || own.seated !== seated || own.buildings !== buildings) {
          const kind = `${planetGpuMapMarkFields(t)}|${own.badge ? 1 : 0}${camp ? 1 : 0}${seated ? 1 : 0}|${buildings}`;
          Object.assign(own, {place: places.get(kind) || null, camp, seated, buildings});
          if (!own.place) {
            own.inked = true;                          // unless there is a square for it
            const alike = missing.get(kind);
            if (alike) alike.push({own, t, k}); else missing.set(kind, [{own, t, k}]);
          }
        }
        if (own.place) own.place.used = drawing;
      }
      if (missing.size) paintMissing(missing);
    },
    stamp(t, x, y) {
      const own = FLAT_MARK_TILES.get(t);
      if (own?.drawing !== drawing) return false;
      const {place} = own;
      if (!place) return !own.inked;
      cx.drawImage(canvas, place.x, place.y, side, side, x - half, y - half, half * 2, half * 2);
      return true;
    },
  };
}
function paintFlatMark(x, y, paint, sheet = flatMarks) {
  const {context: g, side, fine} = sheet, page = cx;
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.clearRect(x, y, side, side);
  g.save();
  g.beginPath(); g.rect(x, y, side, side); g.clip();
  g.setTransform(fine, 0, 0, fine, x + side / 2, y + side / 2);
  g.textAlign = "center"; g.textBaseline = "middle";
  cx = g;
  try { paint(); } finally { cx = page; g.restore(); }
}
// The towns of a world seen from afar, likewise: houses and a keep of some
// twelve to forty strokes in a few pixels, painted again for every frame. One
// picture to a city, of its size and its empire's colour.
const FLAT_TOWN_HALF = 32, FLAT_TOWN_ACROSS = 16;
const flatTowns = {
  canvas: null, context: null, places: new Map(), free: [], next: 0, side: 0, fine: 0, drawing: 0,
};
function dropFlatTowns() {
  if (!flatTowns.canvas) return;
  flatTowns.canvas.width = flatTowns.canvas.height = 0;
  Object.assign(flatTowns, {canvas: null, context: null, fine: 0});
}
function flatTownStamper() {
  const shown = cam.scale * DPR, sheet = flatTowns, near = sheet.fine / (shown * FLAT_MARK_FINE);
  if (cam.scale >= FLAT_MARK_FAR || shown >= FLAT_MARK_SHARP) return null;
  if (!(near >= .75 && near <= 1.4)) {
    const fine = shown * FLAT_MARK_FINE, side = 2 * (Math.ceil(FLAT_TOWN_HALF * fine) + 1);
    if (!sheet.canvas) { sheet.canvas = document.createElement("canvas"); sheet.context = sheet.canvas.getContext("2d"); }
    sheet.canvas.width = sheet.canvas.height = side * FLAT_TOWN_ACROSS;
    sheet.places.clear(); sheet.free.length = 0;
    Object.assign(sheet, {fine, side, next: 0});
  }
  const {canvas, places, side, fine} = sheet, half = side / 2 / fine, drawing = ++sheet.drawing, missing = new Map();
  return {
    stamp(city, x, y) {
      const kind = `${city.pos}|${city.pop}|${cityBannerColor(city.owner)}|${city.is_capital ? 1 : 0}|${LITF}`;
      const place = places.get(kind);
      if (!place) { missing.set(kind, city); return false; }
      place.used = drawing;
      cx.drawImage(canvas, place.x, place.y, side, side, x - half, y - half, half * 2, half * 2);
      return true;
    },
    made() {
      if (missing.size > FLAT_TOWN_ACROSS ** 2 - sheet.next + sheet.free.length)
        for (const [kind, place] of places) if (place.used !== drawing) { places.delete(kind); sheet.free.push(place); }
      for (const [kind, city] of missing) {
        let place = sheet.free.pop();
        if (!place) {
          if (sheet.next === FLAT_TOWN_ACROSS ** 2) break;
          const n = sheet.next++;
          place = {x: n % FLAT_TOWN_ACROSS * side, y: Math.floor(n / FLAT_TOWN_ACROSS) * side};
        }
        paintFlatMark(place.x, place.y, () => drawSettlement(city, 0, 0), sheet);
        places.set(kind, {x: place.x, y: place.y, used: drawing});
      }
    },
  };
}
// ---- end of the flat map's stamps

// ---- Zoomed in, a lean page stamps a tile's landmark from a picture too
//
// Zoomed past what the ground's bake can hold, every tile on the stage is inked
// by the canvas on every frame: its hill, woods, mine or badge as shapes inside
// a clip of its own hex, some sixty calls each (docs/VIEWER_SMOOTHNESS.md,
// "Zoomed in, the landmarks were painted again on every frame").
//
// The pictures are the GPU globe's own marks: the same painter, asked again
// when the same key changes (`planetGpuMapMarkKeys`). The sheet is a grid of
// equal squares, as large as the zoom asks and as small as it takes for every
// landmark on the stage to have one, so none is left to be painted by hand.
// All that are missing are painted before any is stamped: writing to a canvas
// already drawn from in this frame makes the browser copy it, 16 MB a time.
const MARK_PICTURE_STEP = 1.25, MARK_REFRESH_MS = 3, MARK_SHEET_SIDE = 2048, MARK_SHEET_IDLE_MS = 8000;
const markSheet = {
  canvas: null, context: null, places: new Map(), free: [], next: 0, side: 0, step: 0, asked: NaN,
  capacity: 0, frame: 0, keys: null, light: {}, usedAt: 0, timer: 0, painted: 0, begun: 0, entries: [], items: [],
};
const markPictureSide = step => 2 * (Math.ceil(PLANET_GPU_MAP_MARK_HALF * MARK_PICTURE_STEP ** step) + 1);
// A new grid for `count` landmarks, of which the largest is `exact` steps.
function beginMarkSheet(exact, count) {
  const sheet = markSheet;
  let step = Math.round(exact), across;
  for (;; step--) {
    across = Math.floor(MARK_SHEET_SIDE / markPictureSide(step));
    if (across * across >= count * 1.15 || step < -12) break;
  }
  if (!sheet.canvas) {
    sheet.canvas = document.createElement("canvas");
    sheet.canvas.width = sheet.canvas.height = MARK_SHEET_SIDE;
    sheet.context = sheet.canvas.getContext("2d");
  }
  sheet.places.clear(); sheet.free.length = sheet.next = 0;
  Object.assign(sheet, {step, asked: exact, side: markPictureSide(step), capacity: across * across});
  sheet.context.setTransform(1, 0, 0, 1, 0, 0);
  sheet.context.clearRect(0, 0, MARK_SHEET_SIDE, MARK_SHEET_SIDE);
  sheet.begun++;
}
// Eight seconds without a zoomed-in frame and the sheet's memory goes back.
function markSheetIdle() {
  const sheet = markSheet, left = sheet.usedAt + MARK_SHEET_IDLE_MS - performance.now();
  if (left > 0) { sheet.timer = setTimeout(markSheetIdle, left + 50); return; }
  if (sheet.canvas) sheet.canvas.width = sheet.canvas.height = 1;
  sheet.places.clear(); sheet.entries.length = sheet.items.length = 0;
  Object.assign(sheet, {timer: 0, canvas: null, context: null, keys: null, asked: NaN, capacity: 0});
}
function paintMarkPicture(item, place, step, context) {
  const g = markSheet.context, page = cx, {x, y} = place, made = MARK_PICTURE_STEP ** step, side = markPictureSide(step);
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.clearRect(x, y, markSheet.side, markSheet.side);
  g.save();
  g.beginPath(); g.rect(x, y, side, side); g.clip();
  g.setTransform(made, 0, 0, made, x + side / 2, y + side / 2);
  cx = g;
  try {
    drawPlanetStrategicMark(item.tile, item.tileKey, context.cityTiles, context.campSet, context.districtBuildings);
  } finally { cx = page; g.restore(); }
  markSheet.painted++;
  return {x, y, side, half: side / 2 / made, step};
}
// What stamps the landmarks of this frame's `cells`: told a cell, it draws the
// tile's picture. Null when the page is not a lean one.
function planetMarkStamper(cells, visible, spectator) {
  if (!leanEffects()) return null;
  const sheet = markSheet, now = performance.now(), log = Math.log(MARK_PICTURE_STEP);
  const about = [state.seed, SHOW_RESOURCES, RESOURCE_DISPLAY, SHOW_ARTIFACT_SITES,
                 shouldDrawResourceBadges(), spectator, state.view_player ?? ""].join("|");
  let keys = sheet.keys;
  if (!keys || keys.state !== state || keys.visible !== visible || keys.about !== about || keys.held !== falloutHeld)
    keys = sheet.keys = {state, visible, about,
                         ...planetGpuMapMarkKeys({visible, spectator}, keys?.about === about ? keys : null)};
  const detail = about + "|" + planetGpuMapMarkDetail(sheet.light);
  const moving = Boolean(PLANET_GPU?.map && planetGpuMapSettling(PLANET_GPU.map));
  const frame = ++sheet.frame, {entries, items} = sheet;
  sheet.usedAt = now;
  if (!sheet.timer) sheet.timer = setTimeout(markSheetIdle, MARK_SHEET_IDLE_MS + 50);
  let count = 0, largest = 0;
  for (const entry of cells) {
    const tileKey = PLANET_GPU_MARK_TILES.get(entry.tile)?.tileKey ?? key(entry.tile.pos);
    const item = keys.byIndex[keys.indexByKey.get(tileKey)];
    if (!item || planetCellInradius(entry) < 2) continue;
    entries[count] = entry; items[count++] = item;
    largest = Math.max(largest, planetStrategicScale(entry));
  }
  if (count) {
    const exact = Math.log(largest * DPR) / log;
    // Under a moving zoom the pictures are stretched or shrunk up to twofold.
    if (count > sheet.capacity || !(Math.abs(exact - sheet.asked) <= (moving ? 3 : .75))) beginMarkSheet(exact, count);
  }
  const missing = [];
  for (let i = 0; i < count; i++) {
    const item = items[i], old = sheet.places.get(item.tileKey);
    const step = Math.min(sheet.step, Math.round(Math.log(planetStrategicScale(entries[i]) * DPR) / log));
    if (old) {
      old.used = frame;
      if (old.key === item.markKey && old.detail === detail) {
        // A tile that nears the edge of the world shrinks; its picture follows
        // in steps, a few milliseconds a frame, so that it does not sparkle.
        const off = old.step - step;
        if (moving ? Math.abs(off) <= 3 : off >= 0 && off <= 2) continue;
        if (performance.now() - now > MARK_REFRESH_MS) continue;
      }
      sheet.places.set(item.tileKey, {...paintMarkPicture(item, old, step, keys.context), key: item.markKey, detail, used: frame});
    } else missing.push(item, step);
  }
  // The tiles that have left the stage give their squares to those that came.
  if (missing.length / 2 > sheet.free.length + sheet.capacity - sheet.next)
    for (const [tileKey, picture] of sheet.places)
      if (picture.used !== frame) { sheet.places.delete(tileKey); sheet.free.push({x: picture.x, y: picture.y}); }
  const across = Math.floor(MARK_SHEET_SIDE / sheet.side);
  for (let i = 0; i < missing.length; i += 2) {
    const item = missing[i];
    let place = sheet.free.pop();
    if (!place) { const n = sheet.next++; place = {x: n % across * sheet.side, y: Math.floor(n / across) * sheet.side}; }
    sheet.places.set(item.tileKey, {...paintMarkPicture(item, place, missing[i + 1], keys.context), key: item.markKey, detail, used: frame});
  }
  return (entry, tileKey) => {
    const picture = sheet.places.get(tileKey);
    if (picture?.used !== frame) return;                 // bare ground, or a sliver at the edge of the world
    const {center} = entry, half = picture.half * planetStrategicScale(entry);
    cx.save();
    cx.globalAlpha = planetStrategicAlpha(entry, visible, spectator); // out of sight is faint: a picture serves both
    planetPath(cx, entry.points); cx.clip();
    cx.drawImage(sheet.canvas, picture.x, picture.y, picture.side, picture.side,
                 center.x - half, center.y - half, half * 2, half * 2);
    cx.restore();
  };
}

// ---- Active movement tails resolve their planet cells once per turn
//
// Keep a sliver of the secondary colour visible around a clear centre.
// Widths are in screen pixels on the globe. On the flat map let the line
// grow with the tiles, within bounds at either end of the zoom range.
const ROUTE_INK = {edge: 3.4, core: 2, dash: 6, gap: 7};
// Let the primary show through on a bright tile, where the trim underneath
// would otherwise wash it out. Both layers still fade along the same ramp.
function routeCoreAlpha(alpha) {
  return Math.min(1, alpha * 1.25);
}
function flatRouteScale() {
  return Math.max(.6, Math.min(1.5, cam.scale)) / cam.scale;
}
function strokeRouteInk(color, trim, alpha, scale, future) {
  cx.lineCap = cx.lineJoin = "round";
  cx.globalAlpha = alpha;
  if (future) cx.setLineDash([ROUTE_INK.dash * scale, ROUTE_INK.gap * scale]);
  cx.strokeStyle = trim; cx.lineWidth = ROUTE_INK.edge * scale; cx.stroke();
  cx.globalAlpha = routeCoreAlpha(alpha);
  cx.strokeStyle = color; cx.lineWidth = ROUTE_INK.core * scale; cx.stroke();
}

// Trace a preview backwards so a whole dash always lands on the destination.
// Each wing fits in one dash. Leave it off a clipped run or a portal crossing,
// and shrink it away where the last two cells crowd together at the horizon.
function traceUnitRoute(pen, points, scale, future, tip) {
  const step = future ? -1 : 1, end = future ? 0 : points.length - 1;
  let i = future ? points.length - 1 : 0;
  let x = points[i].x ?? points[i][0], y = points[i].y ?? points[i][1];
  if (future && tip) {
    const a = points[i - 1], dx = (a.x ?? a[0]) - x, dy = (a.y ?? a[1]) - y;
    const length = Math.hypot(dx, dy);
    if (length > 10 * scale) {
      const size = Math.min(scale, (length - 10 * scale) / 10) / length;
      const u = dx * size, v = dy * size;
      pen.moveTo(x, y); pen.lineTo(x + 4.6 * u - 3.6 * v, y + 4.6 * v + 3.6 * u);
      pen.moveTo(x, y); pen.lineTo(x + 4.6 * u + 3.6 * v, y + 4.6 * v - 3.6 * u);
    }
  }
  pen.moveTo(x, y);
  while (i !== end) {
    i += step;
    const b = points[i], bx = b.x ?? b[0], by = b.y ?? b[1];
    if (i !== end) {
      const c = points[i + step], dx = bx - x, dy = by - y;
      const ex = (c.x ?? c[0]) - bx, ey = (c.y ?? c[1]) - by;
      // Round only the inside of a bend. Never cut across a reversal or
      // spend more than a quarter of either step on the curve.
      const cross = dx * ey - dy * ex, dot = dx * ex + dy * ey;
      if (Math.abs(cross) > .12 * Math.abs(dot)) {
        const before = Math.hypot(dx, dy), after = Math.hypot(ex, ey);
        const r = Math.min(10 * scale, .25 * before, .25 * after);
        const enter = r / before, leave = r / after;
        pen.lineTo(bx - dx * enter, by - dy * enter);
        pen.quadraticCurveTo(bx, by, bx + ex * leave, by + ey * leave);
        x = bx; y = by;
        continue;
      }
    }
    pen.lineTo(bx, by);
    x = bx; y = by;
  }
}

// `state.unit_move_trails` carries up to ~512 routes while only the last
// `UNIT_TAIL_TURNS` turns are drawn. Pre-filtering the active routes and
// resolving each position to its PLANET cell once per turn avoids walking all
// 512 routes, concatenating coordinate keys, and building full 6-corner cell
// geometry on every frame of a turning globe.
// A move is stamped with the turn it was made on. At the start of turn
// 12 the last move was on 11. Halfway through 12, only the seats that
// already played have a new tail. Keep both windows relative to each seat.
function unitMovementRoutes() {
  const past = state.unit_move_trails, next = state.unit_future_paths;
  const back = UNIT_TAIL_TURNS, ahead = next?.length ? UNIT_FUTURE_TURNS : 0;
  const {turn, current} = state;
  const kept = unitMovementRoutes.cache;
  if (kept && kept.past === past && kept.next === next && kept.turn === turn &&
      kept.current === current && kept.back === back && kept.ahead === ahead) return kept.routes;
  const routes = [];
  function add(trails, span, future) {
    if (!span || !Array.isArray(trails)) return;
    for (const {owner, path, turn: walked} of trails) {
      const first = turn + (owner < current ? 1 : 0);
      const age = future ? walked - first : Math.max(0, first - 1 - walked);
      if (age < 0 || age >= span || (!future && walked > turn) || !Array.isArray(path) || path.length < 2) continue;
      routes.push({owner, path, future, alpha: .75 * (1 - age / span)});
    }
  }
  add(past, back, false);
  add(next, ahead, true);
  unitMovementRoutes.cache = {past, next, turn, current, back, ahead, routes};
  return routes;
}

function planetCellCenter(cell, camera, scale, centerX, centerY, behind = -Infinity) {
  if (camera.solid && !camera.chart) {
    const g = solidCellGeometry(cell, camera, scale, centerX, centerY, behind);
    return g ? g.center : null;
  }
  const center = planetProject(cell.center, camera, scale, centerX, centerY);
  if (camera.chart && center.z < planetChartAntipodeFloor()) return null;
  return center.z <= behind ? null : center;
}
{
  const fallback = drawPlanetUnitMovementTails;
  let kept = null;
  drawPlanetUnitMovementTails = function (cellByKey, onSheet, unitAlpha) {
    const trails = unitMovementRoutes();
    if (!trails.length) return;
    if (!cellByKey?.centerOf || !PLANET?.cells) return fallback(cellByKey, onSheet, unitAlpha);
    if (!kept || kept.trails !== trails || kept.planet !== PLANET || kept.tmap !== TMAP) {
      const active = [];
      const groupMap = new Map();
      for (const {owner, path, alpha, future} of trails) {
        const cells = new Array(path.length);
        for (let i = 0; i < path.length; i++) {
          const tileKey = key(path[i]);
          cells[i] = TMAP.has(tileKey) ? (PLANET.cells.get(tileKey) || null) : null;
        }
        const color = pcol(owner), trim = pcol2(owner);
        active.push({cells, alpha, color, trim, future});
        const gk = `${owner}|${alpha}|${future}`;
        let group = groupMap.get(gk);
        if (!group) { group = {color, trim, alpha, future, trails: []}; groupMap.set(gk, group); }
        group.trails.push(cells);
      }
      kept = {trails, planet: PLANET, tmap: TMAP, active, groups: [...groupMap.values()]};
    }
    const minZ = onSheet ?? .025;
    const cull = !onSheet && typeof planetGroundProjection === "function" && planetGroundProjection() >= .999999 &&
      typeof MAPW === "number" && typeof MAPH === "number";
    const useGpuTails = typeof planetGpuOverlayQueueTail === "function" && planetGpuOverlayActive();
    const run = [];
    if (useGpuTails) {
      const segs = [], joined = [], along = [];
      const period = ROUTE_INK.dash + ROUTE_INK.gap;
      let origin, dx, dy, length2, future, x, y, drawing, phase;
      const at = (px, py) => length2 > 1e-6 ? ((px - origin.x) * dx + (py - origin.y) * dy) / length2 : .75;
      // The overlay takes straight segments. Keep the dash phase through
      // each bend and across culled steps as the camera moves.
      const pen = {
        moveTo(px, py) { x = px; y = py; phase = 0; },
        lineTo(px, py) {
          const ax = x, ay = y;
          x = px; y = py;
          const out = cull && ((ax < -16 && x < -16) || (ax > MAPW + 16 && x > MAPW + 16) ||
                               (ay < -16 && y < -16) || (ay > MAPH + 16 && y > MAPH + 16));
          if (!future) {
            if (!out) {
              segs.push(ax, ay, x, y);
              joined.push(drawing);
              along.push(at(ax, ay), at(x, y));
            }
          } else {
            const vx = x - ax, vy = y - ay, length = Math.hypot(vx, vy);
            if (!out && length > 0) {
              const start = at(ax, ay), slope = at(x, y) - start;
              for (let d = -phase; d < length; d += period) {
                const lo = Math.max(0, d) / length, hi = Math.min(length, d + ROUTE_INK.dash) / length;
                if (!(hi > lo)) continue;
                segs.push(ax + vx * lo, ay + vy * lo, ax + vx * hi, ay + vy * hi);
                joined.push(d <= 0 && drawing);
                along.push(start + slope * lo, start + slope * hi);
              }
            }
            phase = (phase + length) % period;
          }
          // Only a painted end can share its cap with the next piece.
          drawing = !out && (!future || (phase > 0 && phase < ROUTE_INK.dash));
        },
        quadraticCurveTo(bx, by, px, py) {
          const ax = x, ay = y;
          for (let i = 1; i <= 4; i++) {
            const t = i / 4, u = 1 - t;
            this.lineTo(u*u*ax + 2*u*t*bx + t*t*px, u*u*ay + 2*u*t*by + t*t*py);
          }
        },
      };
      const flush = tip => {
        if (run.length > 1) {
          origin = future ? run.at(-1) : run[0];
          const end = future ? run[0] : run.at(-1);
          dx = end.x - origin.x; dy = end.y - origin.y;
          length2 = dx * dx + dy * dy;
          drawing = false;
          traceUnitRoute(pen, run, 1, future, tip);
        }
        run.length = 0;
      };
      for (const group of kept.groups) {
        const alpha = unitAlpha * group.alpha;
        if (!(alpha > 0)) continue;
        future = group.future;
        segs.length = joined.length = along.length = 0;
        for (const cells of group.trails) {
          for (const cell of cells) {
            const center = cell && cellByKey.centerOf(cell);
            if (!center || center.z < minZ) flush(false);
            else run.push(center);
          }
          flush(true);
        }
        if (segs.length) planetGpuOverlayQueueTail(segs, group.trim, group.color, alpha, joined, along);
      }
      return;
    }
    // A path per visible run keeps the lean page's paint bounds small.
    const lean = typeof leanEffects === "function" && leanEffects();
    let opened = false;
    for (const trail of kept.active) {
      const alpha = unitAlpha * trail.alpha;
      if (!(alpha > 0)) continue;
      let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
      const flush = tip => {
        if (run.length > 1 && (!cull || (maxX >= -16 && minX <= MAPW + 16 && maxY >= -16 && minY <= MAPH + 16))) {
          if (lean) {
            if (!opened) { cx.save(); opened = true; }
            cx.beginPath();
            traceUnitRoute(cx, run, 1, trail.future, tip);
            strokeRouteInk(trail.color, trail.trim, alpha * .78, 1, trail.future);
          } else strokePlanetTailRoute(run, trail.color, trail.trim, alpha, trail.future, tip);
        }
        run.length = 0; minX = Infinity; maxX = -Infinity; minY = Infinity; maxY = -Infinity;
      };
      for (const cell of trail.cells) {
        const center = cell && cellByKey.centerOf(cell);
        if (!center || center.z < minZ) { flush(false); continue; }
        if (center.x < minX) minX = center.x; if (center.x > maxX) maxX = center.x;
        if (center.y < minY) minY = center.y; if (center.y > maxY) maxY = center.y;
        run.push(center);
      }
      flush(true);
    }
    if (opened) cx.restore();
  };
}

// ---- Lean small health bars and cached natural-wonder perimeters
//
// At exhibition zoom a unit's health bar is ~2 px tall, so roundRect spent
// FillRRectOp passes per damaged unit for a sub-pixel corner radius. On lean
// pages bars <= 4 px tall without legible digits draw with batched fillRect.
// Natural-wonder perimeter edges are static for a map, so caching them once
// per (PLANET, TMAP) avoids scanning all 3,242 minimap cells and neighbour
// lookups on every redraw.
{
  const paintHealth = drawStrategicUnitHealth;
  drawStrategicUnitHealth = function (x, y, r, hp, now, style = null, scale = undefined) {
    const onGpu = typeof planetGpuOverlayQueueHealth === "function" && planetGpuOverlayActive();
    if (typeof leanEffects !== "function" || !(onGpu || leanEffects()) || !Number.isFinite(hp))
      return paintHealth(x, y, r, hp, now, style, scale);
    const health = Math.max(0, Math.min(100, Math.round(hp)));
    if (!(r > 0) || health >= 100) return;
    const bh = r * 0.4;
    if (bh > 4 || healthFigureLegible(cx, bh * .76, scale)) return paintHealth(x, y, r, hp, now, style, scale);
    const frac = health / 100, frame = r * 0.05;
    const by = y + r * 0.24 - bh / 2;
    const room = strategicUnitCounterHalfWidth(r, by + bh + frame - y, style);
    const bw = Math.min(r * 1.28, Math.max(0, room - frame) * 2);
    const color = frac > 0.5 ? "#4fd45c" : (frac > 0.25 ? "#f0b429" : "#f04f3f");
    if (onGpu) {
      planetGpuOverlayQueueHealth(x, by, bw, bh, frame, frac, color,
        frac <= 0.25 ? (0.35 + 0.3 * Math.sin(now / 160)) : 0);
      return;
    }
    cx.fillStyle = "#10151dd8";
    cx.fillRect(x - bw / 2 - frame, by - frame, bw + frame * 2, bh + frame * 2);
    cx.fillStyle = color;
    cx.fillRect(x - bw / 2, by, bw * frac, bh);
    if (frac <= 0.25) {
      cx.save();
      cx.globalAlpha = 0.35 + 0.3 * Math.sin(now / 160);
      cx.strokeStyle = "#ff7060"; cx.lineWidth = Math.min(1, frame);
      cx.strokeRect(x - bw / 2 - frame / 2, by - frame / 2, bw + frame, bh + frame);
      cx.restore();
    }
  };

  let wonderEdgeCache = null;
  function planetNaturalWonderEdges() {
    if (wonderEdgeCache && wonderEdgeCache.planet === PLANET && wonderEdgeCache.tmap === TMAP)
      return wonderEdgeCache;
    const edges = [];
    const wonderCells = new Set();
    if (PLANET?.cells && TMAP) {
      for (const [cellKey, cell] of PLANET.cells) {
        const tile = TMAP.get(cellKey);
        if (!tile || !isNaturalWonder(tile.feature)) continue;
        let hasEdge = false;
        for (let side = 0; side < cell.ids.length; side++) {
          const neighbor = TMAP.get(cell.nbrs[side]);
          if (naturalWonderContinues(tile, neighbor)) continue;
          const idA = cell.ids[side], idB = cell.ids[(side + 1) % cell.ids.length];
          hasEdge = true;
          edges.push([
            [PLANET.corners[3 * idA], PLANET.corners[3 * idA + 1], PLANET.corners[3 * idA + 2]],
            [PLANET.corners[3 * idB], PLANET.corners[3 * idB + 1], PLANET.corners[3 * idB + 2]],
          ]);
        }
        if (hasEdge) wonderCells.add(cell);
      }
    }
    return wonderEdgeCache = {planet: PLANET, tmap: TMAP, edges, wonderCells};
  }
  const paintMiniWonders = drawPlanetMiniNaturalWonderPerimeters;
  drawPlanetMiniNaturalWonderPerimeters = function (cells, projection) {
    if (!PLANET?.cells || !TMAP) return paintMiniWonders(cells, projection);
    const {edges} = planetNaturalWonderEdges();
    if (!edges.length) return;
    const segments = [];
    for (const [a, b] of edges) {
      const first = planetMiniScreenPoint(a, projection);
      const second = planetMiniScreenPoint(b, projection);
      if (!first || !second || Math.hypot(first[0] - second[0], first[1] - second[1]) > projection.half)
        continue;
      segments.push([first[0], first[1], second[0], second[1]]);
    }
    if (!segments.length) return;
    mx2.save(); mx2.lineCap = "round"; mx2.lineJoin = "round";
    for (const [color, width] of [["#201707", 2.5], ["#f0c94e", 1.15]]) {
      mx2.beginPath();
      for (const [ax, ay, bx, by] of segments) {
        mx2.moveTo(ax, ay); mx2.lineTo(bx, by);
      }
      mx2.strokeStyle = color; mx2.lineWidth = width; mx2.stroke();
    }
    mx2.restore();
  };
  const paintPlanetWonders = drawPlanetNaturalWonderPerimeters;
  drawPlanetNaturalWonderPerimeters = function (cells) {
    if (!PLANET?.cells || !TMAP) return paintPlanetWonders(cells);
    const {wonderCells} = planetNaturalWonderEdges();
    if (!wonderCells.size) return;
    const filtered = [];
    for (const entry of cells) {
      if (entry.cell && wonderCells.has(entry.cell)) filtered.push(entry);
    }
    if (filtered.length) paintPlanetWonders(filtered);
  };
}

// ---- A flat world's minimap is looked up, not painted
//
// It was every tile's outline, filled by colour and again by owner, each turn: 3,404 of
// them on 224 by 80 pixels, 3.2 ms of a turn and 13 at a quarter of the speed
// (2026-12-25, "A flat world's minimap was 3,404 shapes" in docs/VIEWER_SMOOTHNESS.md).
// But its tiles stay where they are: which of them a pixel holds, and how much of each,
// is worked out once (`flatMiniStage`), and a turn only mixes their colours.
//
// Working it out takes some 10 ms, so a turn does an eighth of it, and the tiles are
// painted (`drawFlatMiniTiles`) until it is done. A chart that still grows is laid out
// anew with every tile found, so it never gets that far and is painted as it was.
const FLAT_MINI_GOES = 8;
let flatMini = null;
function flatMiniLooked(tiles, layout, visible, chart, width, height) {
  if (typeof ImageData !== "function") return false;
  const wide = Math.max(1, Math.round(width * DPR)), tall = Math.max(1, Math.round(height * DPR));
  const asked = `${wide}|${tall}|${DPR}|${chart}|${layout.size}|${layout.originX}|${layout.originY}|${tiles.length}`;
  if (flatMini?.asked !== asked) { flatMini = {asked, stage:null}; return false; }
  const stage = flatMini.stage ||= flatMiniStage(tiles, layout, chart, width, height, wide, tall);
  if (stage.done < tall) { stage.some(Math.ceil(tall / FLAT_MINI_GOES)); return false; }
  const {columns, rows, shade, out, ends, cells, parts} = stage, inks = new Map(), everyone = visible.size >= tiles.length;
  for (let i = 0; i < tiles.length; i++) {
    const {pos, owner} = tiles[i], color = tileGroundColor(tiles[i]);
    if (columns[i] !== pos[0] || rows[i] !== pos[1]) { flatMini = null; return false; }
    const held = owner === null || owner === undefined ? 0 : owner + 1, seen = everyone || visible.has(key(pos)) ? 1 : 0;
    let own = inks.get(color);
    if (!own) inks.set(color, own = []);
    shade[i] = own[2 * held + seen] ??= flatMiniInk(color, held ? owner : null, seen);
  }
  for (let pixel = 0, i = 0; pixel < out.length; pixel++) {
    const end = ends[pixel];
    if (end - i === 1) { out[pixel] = shade[cells[i++]]; continue; }
    let odd = 0x800080, even = 128;
    for (; i < end; i++) {
      const ink = shade[cells[i]], part = parts[i];
      odd += (ink & 0xff00ff) * part; even += (ink >>> 8 & 255) * part;
    }
    out[pixel] = 255 << 24 | odd >>> 8 & 0xff00ff | even >>> 8 << 8;
  }
  mx2.putImageData(stage.image, 0, 0);
  return true;
}
// A tile's ground, darker where it is out of sight, under its owner's wash.
function flatMiniInk(color, owner, seen) {
  let ink = rgbOf(seen ? color : shade(color, 0.42));
  if (owner !== null) {
    const over = rgbOf(cityBannerColor(owner)), alpha = TERRITORY_TINT_SCALE * (ownerIsCityState(owner)
      ? MAP_CIV_HIERARCHY.minimapCityState : MAP_CIV_HIERARCHY.minimapMajor);
    ink = ink.map((part, i) => part * (1 - alpha) + over[i] * alpha);
  }
  return (255 << 24 | Math.round(ink[2]) << 16 | Math.round(ink[1]) << 8 | Math.round(ink[0])) >>> 0;
}
// Which tiles each pixel holds, in 256ths of it: the pixel's own run of `cells` and
// `parts` ends at `ends`. A place past the world's edge holds cell `many`, which is black.
function flatMiniStage(tiles, layout, chart, width, height, wide, tall) {
  const {size, originX, originY} = layout, stepX = SQ3 * size / 2, stepY = 1.5 * size, many = tiles.length;
  const columns = new Int32Array(many), rows = new Int32Array(many), across = new Int32Array(many), down = new Int32Array(many);
  let west = Infinity, east = -Infinity, north = Infinity, south = -Infinity;
  tiles.forEach(({pos}, i) => {
    const [x, y] = miniHexCenter(pos, layout);
    columns[i] = pos[0]; rows[i] = pos[1];
    across[i] = Math.round((x - originX) / stepX); down[i] = Math.round((y - originY) / stepY);
    west = Math.min(west, across[i]); east = Math.max(east, across[i]);
    north = Math.min(north, down[i]); south = Math.max(south, down[i]);
  });
  // A place is counted in half columns and rows, with two to spare on every side.
  west -= 2; east += 2; north -= 2; south += 2;
  const row = east - west + 1, bottom = south - north, grid = new Int32Array(row * (bottom + 1)).fill(-1);
  for (let i = 0; i < many; i++) grid[(down[i] - north) * row + across[i] - west] = i;
  // Every other place of a row is a tile's middle, and a point is the tile's whose middle
  // is nearest: that of the row above or that of the row below.
  const odd = many ? across[0] - west + down[0] - north & 1 : 0;
  const cellAt = (u, v) => {
    if (!(u >= 1 && u < row - 2 && v >= 0 && v < bottom)) return many;
    const above = v | 0;
    let best = -1, near = Infinity;
    for (let j = above; j <= above + 1; j++) {
      const first = j + odd & 1, k = 2 * ((u - first) / 2 + .5 | 0) + first;
      const dx = (u - k) * stepX, dy = (v - j) * stepY, far = dx * dx + dy * dy;
      if (far < near) { near = far; best = grid[j * row + k]; }
    }
    return best < 0 ? many : best;
  };
  // Four looks each way where a tile is hardly wider than a pixel, or two.
  const looks = size * DPR < 3 ? 4 : 2, part = 256 / (looks * looks), fine = 1 / (looks * DPR);
  const cos = Math.cos(chart), sin = Math.sin(chart), midX = width / 2, midY = height / 2;
  const image = new ImageData(wide, tall), shade = new Uint32Array(many + 1), ends = new Uint32Array(wide * tall), cells = [], parts = [];
  shade[many] = 0xff000000;
  const some = goes => {
    const from = stage.done, to = stage.done = Math.min(tall, from + goes);
    for (let y = from, pixel = from * wide; y < to; y++) for (let x = 0; x < wide; x++, pixel++) {
      const begin = cells.length;
      for (let j = 0; j < looks; j++) for (let i = 0; i < looks; i++) {
        const h = (x * looks + i + .5) * fine - midX, v = (y * looks + j + .5) * fine - midY;
        const cell = cellAt((midX + h * cos + v * sin - originX) / stepX - west, (midY - h * sin + v * cos - originY) / stepY - north);
        let at = begin;
        while (at < cells.length && cells[at] !== cell) at++;
        if (at < cells.length) parts[at] += part; else { cells.push(cell); parts.push(part); }
      }
      ends[pixel] = cells.length;
    }
    if (to === tall) { stage.cells = Uint32Array.from(cells); stage.parts = Uint16Array.from(parts); }
  };
  const stage = {done:0, some, image, out:new Uint32Array(image.data.buffer), shade, columns, rows, ends, cells, parts};
  return stage;
}
// --- end of the looked-up minimap of a flat world

// ---- Flat map, flat minimap, and flat movement-tail batching
//
// Simulator views (/debugger, /doctor-strange, /edge-of-tomorrow, /moneyball,
// flat Tactics) spend thousands of individual Canvas 2D stroke/fill calls on
// tile outlines, grid lines, territory washes, and the 3,242-tile flat minimap.
// Chunk-batching in 48-hex runs keeps every path small across all browser 2D
// backends (Skia/D3D11, Metal, Cairo, CoreGraphics) while cutting draw calls
// ~40x, and flat movement tails pre-filter once per turn and batch on lean pages.
const FLAT_HEX_BATCH_CHUNK = 48;
function collectFlatOnscreenTiles(halfW, topY, botY) {
  const onscreen = [];
  const w = state.map?.width || 0, h = state.map?.height || 0;
  const total = state.map?.tiles?.length || 0;
  if (w > 0 && h > 0 && TMAP.size > 0) {
    const invYS = 1 / YS;
    const vx0 = -halfW, vx1 = halfW, vy0 = topY * invYS, vy1 = botY * invYS;
    let minCol = Infinity, maxCol = -Infinity, minRow = Infinity, maxRow = -Infinity;
    for (let k = 0; k < 4; k++) {
      const vx = (k & 1) ? vx1 : vx0, vy = (k & 2) ? vy1 : vy0;
      const wx = COSR * vx + SINR * vy + cam.x;
      const wy = -SINR * vx + COSR * vy + cam.y;
      const col = wx / (S * SQ3), row = wy / (S * 1.5);
      if (col < minCol) minCol = col; if (col > maxCol) maxCol = col;
      if (row < minRow) minRow = row; if (row > maxRow) maxRow = row;
    }
    const wrapH = mapWrapsX(), wrapV = mapWrapsY();
    let r0 = Math.floor(minRow) - 2, r1 = Math.ceil(maxRow) + 2;
    let c0 = Math.floor(minCol) - 2, c1 = Math.ceil(maxCol) + 2;
    if (!wrapV) { r0 = Math.max(0, r0); r1 = Math.min(h - 1, r1); }
    else if (r1 - r0 + 1 >= h) { r0 = 0; r1 = h - 1; }
    if (!wrapH) { c0 = Math.max(0, c0); c1 = Math.min(w - 1, c1); }
    else if (c1 - c0 + 1 >= w) { c0 = 0; c1 = w - 1; }
    const area = (r1 >= r0 && c1 >= c0) ? (r1 - r0 + 1) * (c1 - c0 + 1) : 0;
    if (area < total * 0.65) {
      for (let rr = r0; rr <= r1; rr++) {
        const row = wrapV ? ((rr % h) + h) % h : rr;
        const shift = (row - (row & 1)) >> 1;
        const rawY = S * 1.5 * row;
        const wy = wrapY(rawY) - cam.y;
        for (let cc = c0; cc <= c1; cc++) {
          const col = wrapH ? ((cc % w) + w) % w : cc;
          const q = col - shift;
          const t = TMAP.get(q + "," + row);
          if (!t) continue;
          const wx = wrapX(S * SQ3 * (q + row / 2)) - cam.x;
          const x = COSR * wx - SINR * wy;
          const y = (SINR * wx + COSR * wy) * YS;
          if (x < -halfW || x > halfW || y < topY || y > botY) continue;
          onscreen.push([y, x, t]);
        }
      }
      return onscreen;
    }
  }
  const sheet = state.map.tiles;
  for (let i = 0; i < sheet.length; i++) {
    const t = sheet[i], q = t.pos[0], r = t.pos[1];
    const wx = wrapX(S * SQ3 * (q + r / 2)) - cam.x;
    const wy = wrapY(S * 1.5 * r) - cam.y;
    const x = COSR * wx - SINR * wy;
    const y = (SINR * wx + COSR * wy) * YS;
    if (x < -halfW || x > halfW || y < topY || y > botY) continue;
    onscreen.push([y, x, t]);
  }
  return onscreen;
}
// --- Ground that a panel hides ------------------------------------------------
//
// In the two large boxes of Doctor Strange's a world's standings and its
// victory tracker stand over its map (`strangePaneHuds`), and nothing shows
// through them. On a laptop they cover seven eighths of it, and it was drawn in
// full behind them, several times a second. What lies under a panel with all of
// its ink is left out.
//
// The panels are measured when the browser says that one has another size: the
// page is laid out then and not painted yet. Ground that a panel has just left
// is drawn there and then, so nobody sees that it was missing.
const FLAT_COVER_TILE = 3.3;          // hex sides: paper fades into a tile from past its neighbour
const FLAT_COVER_CITY = [5, 2];       // across: the longest nameplate; then up and down
const FLAT_COVER_GLOW = 8;            // pixels: a nameplate's glow is as wide at any zoom
const flatCover = {
  watch: null,
  panels: [],
  place: "",
  cut: null,
};
function flatCoverPlace() {
  return [MAPW, MAPH, mapAreaInsets.left, mapAreaInsets.top].join();
}
function measureFlatCover() {
  const map = cv.getBoundingClientRect(), panels = [];
  for (const id of ["playerhud", "victoryhud"]) {
    const box = document.getElementById(id).getBoundingClientRect();
    if (box.width > 0 && box.height > 0) panels.push([box.left - map.left, box.top - map.top, box.right - map.left, box.bottom - map.top]);
  }
  const left = flatCover.cut;
  flatCover.panels = panels; flatCover.place = flatCoverPlace();
  const holds = was => panels.some(now => now[0] <= was[0] && now[1] <= was[1] && now[2] >= was[2] && now[3] >= was[3]);
  if (left && !left.every(holds)) { flatCover.cut = null; repaintMap(); }
}
// Whether a panel hides what stands at a point of the view and reaches so far
// from it: null where none does. A sheet that a glide will move is wider than
// the map, and is painted whole.
function flatCoverTest(across, down = across) {
  if (typeof strangePaneHudsOn === "undefined" || !strangePaneHudsOn || typeof ResizeObserver !== "function") return null;
  if (!flatCover.watch) {
    flatCover.watch = new ResizeObserver(measureFlatCover);
    for (const id of ["map", "playerhud", "victoryhud"]) flatCover.watch.observe(document.getElementById(id));
  }
  if (cx.canvas.width !== cv.width || cx.canvas.height !== cv.height || flatCover.place !== flatCoverPlace()) return null;
  const scaleX = cam.scale, scaleY = cam.scale * cameraTiltProjection(), boxes = [];
  for (const [left, top, right, bottom] of flatCover.panels) {
    // No ink is seen past an edge of the map, so a panel that reaches one hides all of that side.
    const box = [left <= 0 ? -Infinity : (left - MAPW / 2) / scaleX + across, top <= 0 ? -Infinity : (top - MAPH / 2) / scaleY + down,
                 right >= MAPW ? Infinity : (right - MAPW / 2) / scaleX - across, bottom >= MAPH ? Infinity : (bottom - MAPH / 2) / scaleY - down];
    if (box[0] < box[2] && box[1] < box[3]) boxes.push(box);
  }
  if (!boxes.length) return null;
  flatCover.cut = flatCover.panels;
  return (x, y) => boxes.some(box => x > box[0] && x < box[2] && y > box[1] && y < box[3]);
}
// The same of what stands on the ground, or past the edges of the map. The ground asks for
// the tiles in view; cities and units were painted wherever they were, in every frame.
function flatUnseenTest(across, down = across) {
  const covered = flatCoverTest(across, down);
  const right = MAPW / (2 * cam.scale) + across, bottom = MAPH / (2 * cam.scale * cameraTiltProjection()) + down;
  return (x, y) => x < -right || x > right || y < -bottom || y > bottom || covered !== null && covered(x, y);
}
function flatCityHidden() {
  const glow = FLAT_COVER_GLOW / cam.scale;
  return flatUnseenTest(FLAT_COVER_CITY[0] * S + glow, FLAT_COVER_CITY[1] * S + glow);
}
// Of a line through some points: whether the box round it is past an edge of the map.
function flatPathUnseenTest() {
  const right = MAPW / (2 * cam.scale) + FLAT_COVER_TILE * S;
  const bottom = MAPH / (2 * cam.scale * cameraTiltProjection()) + FLAT_COVER_TILE * S;
  return points => points.every(([x]) => x > right) || points.every(([x]) => x < -right) ||
                   points.every(([, y]) => y > bottom) || points.every(([, y]) => y < -bottom);
}
function uncoveredFlatTiles(onscreen) {
  flatCover.cut = null;
  const hidden = flatCoverTest(FLAT_COVER_TILE * S);
  // A natural wonder is one picture over several tiles.
  return hidden ? onscreen.filter(([y, x, tile]) => !hidden(x, y) || isNaturalWonder(tile.feature)) : onscreen;
}
// --- end of the ground that a panel hides
function drawFlatTerrainBatch(onscreen) {
  if (!onscreen.length) return;
  const byColor = new Map();
  for (let i = 0; i < onscreen.length; i++) {
    const entry = onscreen[i], t = entry[2];
    const color = tileGroundColor(t);
    let coords = byColor.get(color);
    if (!coords) { coords = []; byColor.set(color, coords); }
    coords.push(entry[1], entry[0] - elev(t));
  }
  const chunk = FLAT_HEX_BATCH_CHUNK * 2;
  const size = S + 0.6;
  // Neighbours lie over each other by a hair, so the colours have an order of
  // their own: by the first tile met, a tile more or less at an edge of the
  // view moved the line between two others.
  for (const [color, coords] of [...byColor].sort((a, b) => a[0] < b[0] ? -1 : 1)) {
    cx.fillStyle = color;
    for (let start = 0; start < coords.length; start += chunk) {
      const end = Math.min(coords.length, start + chunk);
      cx.beginPath();
      for (let i = start; i < end; i += 2) appendHexPath(coords[i], coords[i + 1], size, true);
      cx.fill();
    }
  }
}
function drawFlatFogBatch(onscreen, visSet) {
  if (!onscreen.length || visSet === TMAP) return;
  const edgeCoords = [], deepCoords = [];
  for (let i = 0; i < onscreen.length; i++) {
    const entry = onscreen[i], t = entry[2];
    if (visSet.has(key(t.pos))) continue;
    let edge = false;
    for (let d = 0; d < 6; d++) {
      const n = nbrTile(t.pos, DIRS[d]);
      if (n && visSet.has(key(n.pos))) { edge = true; break; }
    }
    const target = edge ? edgeCoords : deepCoords;
    target.push(entry[1], entry[0] - elev(t));
  }
  const chunk = FLAT_HEX_BATCH_CHUNK * 2, size = S + 0.6;
  for (const [coords, color] of [[edgeCoords, "rgba(6,9,15,0.26)"], [deepCoords, "rgba(6,9,15,0.45)"]]) {
    if (!coords.length) continue;
    cx.fillStyle = color;
    for (let start = 0; start < coords.length; start += chunk) {
      const end = Math.min(coords.length, start + chunk);
      cx.beginPath();
      for (let i = start; i < end; i += 2) appendHexPath(coords[i], coords[i + 1], size, true);
      cx.fill();
    }
  }
}
// The fog over ground explored but not in sight, and the edge of the known world.
function drawFlatVeil({hiddenMap, onscreen, tiles, visSet}) {
  drawFlatFogBatch(onscreen, visSet);
  // The frontier is the longest continuous line on
  // the map and it was the one that did not flow: surveyed land simply stopped
  // against blank vellum on a hard hex sawtooth. Each unexplored cell that
  // touches a known tile now washes parchment a little way past its own border,
  // and the overlapping halos dissolve the boundary the way an antique map
  // fades from surveyed coast into empty paper. Feathering outward from the
  // unknown side, rather than inward per edge, is what keeps it a soft front
  // instead of a row of chevrons.
  if (hiddenMap.cells.length) {
    const haloed = new Set();
    for (const t of tiles) {
      for (let i = 0; i < 6; i++) {
        const nq = t.pos[0] + DIRS[i][0], nr = t.pos[1] + DIRS[i][1];
        if (!hiddenMapCellAt(nq, nr, hiddenMap.open)) continue;
        const hk = nq + "," + nr;
        if (haloed.has(hk)) continue;
        haloed.add(hk);
        const [px, py] = hexXY(nq, nr);
        // reach varies per cell, so the front is an irregular fade rather than
        // a regular scallop — the give-away that it is still a hex grid
        const rr2 = S * (1.12 + 0.34 * hash2(nq * 13 + 5, nr * 7 + 2));
        const g = cx.createRadialGradient(px, py, S * 0.5, px, py, rr2);
        g.addColorStop(0, "rgba(199,181,138,.95)");
        g.addColorStop(0.55, "rgba(199,181,138,.5)");
        g.addColorStop(1, "rgba(199,181,138,0)");
        cx.fillStyle = g;
        cx.beginPath(); cx.arc(px, py, rr2, 0, 7); cx.fill();
      }
    }
    // A fine engraved survey line sits over the soft paper fade. It gives the
    // frontier a deliberate hand-drawn edge without outlining every hidden
    // hex, and disappears one segment at a time as that ground is explored.
    drawHiddenMapFrontier(tiles);
  }
}
// --- The ground of a flat map, held as a picture ----------------------------
//
// A unit's walk is ten or more frames, and the camera glides after most turns.
// Every one of those frames used to paint the whole chart again: the parchment,
// the terrain, the borders, the rivers and every mark on the land, to move a
// few tokens. Now the ground is painted once, on a sheet a little wider than
// the view, and the frames that follow show the sheet where the camera has got
// to and paint what moves over it. The fog and the edge of the known world lie
// over the marks that move, so they are a second sheet, clear without fog.
//
// Only the animation loop shows a sheet painted earlier (`drawAnimationFrame`).
// Every other `draw` paints from the state, so whatever asks for one (a new
// turn, a lens, a switch, art that has just arrived) is never shown old ground.
// A computer that paints the ground inside a frame anyway is left to do it.
const FLAT_SHEET_PAD = 64, FLAT_SHEET_STRETCH = 1.1, FLAT_SHEET_WORTH_MS = 5;
// `moving` is null outside the animation loop, and inside it whether the camera is.
const flatGround = {
  moving: null, picture: null, veil: null, drawn: null, state: null, view: "",
  x: 0, y: 0, scale: 1, pad: 0, cost: 0, shown: false, served: 0, last: null, now: null,
};
function drawAnimationFrame(cameraMoving) {
  const began = performance.now();
  flatGround.moving = cameraMoving; flatGround.shown = false; flatGround.last = flatGround.now; flatGround.now = null;
  try { draw(); } finally { flatGround.moving = null; }
  if (!flatGround.now) dropFlatSheets();
  // The pace follows what frames cost, and these cost a fraction of the last.
  if (flatGround.shown) drawCost = Math.min(drawCost, 1.5 * (performance.now() - began));
}
function flatWorldTransform() {
  const SC = DPR * cam.scale;
  cx.setTransform(SC, 0, 0, SC * cameraTiltProjection(), DPR * MAPW / 2, DPR * MAPH / 2);
}
// The ground under this frame: a sheet if one serves, or painted on the page.
function flatGroundFor(now0) {
  flatGround.now = {x: cam.x, y: cam.y, scale: cam.scale, at: performance.now()};
  const held = chartedFlatGround(now0) || heldFlatGround(now0);
  if (held) return held;
  const began = performance.now(), drawn = drawFlatGround(now0);
  flatGround.cost = performance.now() - began;
  return drawn;
}
function heldFlatGround(now0) {
  const {moving, served} = flatGround;
  const walking = anim.moves.size > 0 || anim.slotMoves.size > 0;
  if (moving !== null && flatSheetServes()) {
    flatGround.shown = true; flatGround.served++;
    return showFlatSheet("picture");
  }
  flatGround.drawn = null; flatGround.served = 0;
  // A turn is painted on a sheet for the walk that follows it. Where turns come
  // so fast that nobody saw the last walk, the sheet would be thrown away.
  if (moving === null && !(walking && served)) return null;
  if (flatGround.cost < FLAT_SHEET_WORTH_MS || (moving && !flatSheetWouldLast())) return null;
  // Fallout breathes, so ground that carries some is painted every time.
  if (falloutHeld.size || state.map.tiles.some(tile => tile.fallout_until && falloutStrength(tile))) return null;
  Object.assign(flatGround, {state, view: flatSheetView(), x: cam.x, y: cam.y, scale: cam.scale,
                             pad: Math.ceil(FLAT_SHEET_PAD * DPR)});
  const began = performance.now();
  const drawn = paintFlatSheet("picture", () => drawFlatGround(now0));
  flatGround.cost = performance.now() - began;
  paintFlatSheet("veil", () => {
    cx.setTransform(1, 0, 0, 1, 0, 0);
    cx.clearRect(0, 0, cx.canvas.width, cx.canvas.height);
    flatWorldTransform();
    drawFlatVeil(drawn);
  });
  flatGround.drawn = drawn;
  return showFlatSheet("picture");
}
// A canvas in the page, unseen. Letters are smoothed and set as the page's style says,
// which a canvas outside it does not know: names changed a little as a walk ended.
function canvasBesideTheMap() {
  const canvas = document.createElement("canvas");
  canvas.hidden = true; cv.after(canvas);
  return canvas;
}
// The painters measure the view by MAPW and MAPH and paint through `cx`, so a
// sheet is a wider view about the same point.
function paintFlatSheet(name, paint) {
  const page = cx, width = MAPW, height = MAPH, {pad} = flatGround;
  const canvas = flatGround[name] ||= canvasBesideTheMap();
  if (canvas.width !== cv.width + 2 * pad || canvas.height !== cv.height + 2 * pad) {
    canvas.width = cv.width + 2 * pad; canvas.height = cv.height + 2 * pad;
  }
  cx = canvas.getContext("2d"); MAPW += 2 * pad / DPR; MAPH += 2 * pad / DPR;
  try { return paint(); } finally { cx = page; MAPW = width; MAPH = height; }
}
function flatSheetView() {
  return [cam.rot, cam.tilt, DPR, MAPW, MAPH, cv.width, cv.height, mapLens].join();
}
// Where the sheet lies on the page now: its scale, and its top left corner.
function flatSheetPlace() {
  const k = cam.scale / flatGround.scale, SC = DPR * cam.scale;
  const wx = wrapX(flatGround.x) - cam.x, wy = wrapY(flatGround.y) - cam.y;
  const x = DPR * MAPW / 2 * (1 - k) + SC * (COSR * wx - SINR * wy) - k * flatGround.pad;
  const y = DPR * MAPH / 2 * (1 - k) + SC * (SINR * wx + COSR * wy) * YS * cameraTiltProjection() - k * flatGround.pad;
  // An unscaled sheet stays sharp on whole pixels.
  return k === 1 ? [k, Math.round(x), Math.round(y), wx, wy] : [k, x, y, wx, wy];
}
function flatSheetServes() {
  if (!flatGround.drawn || flatGround.state !== state || flatGround.view !== flatSheetView()) return false;
  if (cam.x === flatGround.x && cam.y === flatGround.y && cam.scale === flatGround.scale) return true;
  if (!flatGround.moving) return false;
  const [k, x, y, wx, wy] = flatSheetPlace();
  if (k > FLAT_SHEET_STRETCH || k < 1 / FLAT_SHEET_STRETCH) return false;
  if (x > 0 || y > 0 || x + k * flatGround.picture.width < cv.width || y + k * flatGround.picture.height < cv.height) return false;
  return !flatSeamInView(wx, wy);
}
// A world that comes round is drawn in the copy nearest the camera, so its seam
// moves with the camera, and a sheet's own seam must stay out of the view.
function flatSeamInView(wx = 0, wy = 0) {
  const across = MAPW / (2 * cam.scale), down = MAPH / (2 * cam.scale * YS * cameraTiltProjection());
  const reachX = Math.abs(COSR) * across + Math.abs(SINR) * down + Math.abs(wx) + 2 * S;
  const reachY = Math.abs(SINR) * across + Math.abs(COSR) * down + Math.abs(wy) + 2 * S;
  return (mapWrapsX() && reachX >= WW() / 2) || (mapWrapsY() && reachY >= WH() / 2);
}
// A sheet costs more than a view, so one is made only for a camera slow enough
// to use it for a few frames, at the pace those frames will have.
const FLAT_SHEET_LASTS_MS = 60;
function flatSheetWouldLast() {
  const {last, now} = flatGround;
  if (!last || flatSeamInView()) return false;
  const pace = FLAT_SHEET_LASTS_MS / Math.max(1, now.at - last.at);
  const px = Math.hypot(wrapX(last.x) - cam.x, wrapY(last.y) - cam.y) * cam.scale;
  return px * pace < FLAT_SHEET_PAD && Math.abs(Math.log(cam.scale / last.scale)) * pace < Math.log(FLAT_SHEET_STRETCH);
}
function showFlatSheet(name) {
  const [k, x, y] = flatSheetPlace();
  cx.setTransform(k, 0, 0, k, x, y);
  cx.drawImage(flatGround[name], 0, 0);
  flatWorldTransform();
  // The last frame of a glide is painted again, sharp, once the camera rests.
  if (cam.x !== flatGround.x || cam.y !== flatGround.y || cam.scale !== flatGround.scale) gpuNeedsSettledPaint = true;
  return flatGround.drawn;
}
function showFlatVeil(ground) {
  if (flatGround.drawn === ground) showFlatSheet("veil");
  else drawFlatVeil(ground);
}
// --- The camera's way to another place, as one picture ------------------------
//
// ★★ After every order the camera goes to the next unit, which takes a second and a
// half. It was some forty whole drawings of the map, at 20 a second on a slow
// computer, while the engine wanted the same cores. But where the camera is going is
// known as it sets off, and next to nothing moves meanwhile. So the whole way is
// painted once, on a canvas as much larger than the view as the way is long, with
// every mark and unit that rests; each picture shows the part the camera has got to,
// with those that walk or strike on top (`restlessUnits`).
//
// - As with a sheet, only the animation loop is shown one painted earlier. Every other
//   `draw` paints from the state: the whole way, where the camera is about to set off
//   (an order's answer, `render`). Once it rests the map is painted again, sharp.
// - Marks that breathe (a camp on the alert, a city about to leave, a flag to be
//   taken) go on in steps of `FLAT_GLIDE_BEAT_MS`.
// - A way too long for that canvas is painted as it was until enough of it is behind.
// - A world known whole has its ground from `flatChart`.
const FLAT_GLIDE_MOST = 3;            // views
const FLAT_GLIDE_BEAT_MS = 300;
const FLAT_GLIDE_PAUSE = 3;           // drawings without one where the last was shown only once
const flatGlide = {
  canvas: null, state: null, ground: null, restless: null, boxes: null, asked: null,
  x: 0, y: 0, right: 0, below: 0, at: 0, served: 0, pause: 0,
};
function drawFlatGlide(now0 = performance.now()) {
  const kept = flatGlide, looping = flatGround.moving !== null;
  if (!looping && !cameraFlight) { dropFlatGlide(); return false; }
  if (!(looping && flatGlideServes(now0)) && !paintFlatGlide(now0)) return false;
  showFlatGlide();
  drawFlatOverGround(kept.ground, now0, kept.restless);
  return true;
}
// What is drawn on it besides the state, and the view it was drawn for.
function flatGlideAsked() {
  return [flatSheetView(), cam.scale, sel, selCity, sitePick, routePreviewNow(), tacks.length];
}
function flatMapBreathes() {
  return Boolean(state.barbarian_alerts?.length || anim.claims.length || state.arena_flags?.length ||
    state.cities.some(({loyalty, amenity_surplus}) => Number.isFinite(loyalty) && loyalty < 35 || amenity_surplus <= -5));
}
function flatGlidePlace() {
  const {x, y, right, below} = flatGlide, SC = DPR * cam.scale, wx = wrapX(x) - cam.x, wy = wrapY(y) - cam.y;
  return [Math.round(SC * (COSR * wx - SINR * wy)) - right, Math.round(SC * (SINR * wx + COSR * wy) * YS * cameraTiltProjection()) - below];
}
function flatGlideServes(now0) {
  const kept = flatGlide, page = cx.canvas;
  if (kept.state === null || kept.state !== state || rdrag) return false;
  const asked = flatGlideAsked();
  if (kept.asked.some((what, at) => what !== asked[at])) return false;
  if (now0 - kept.at > FLAT_GLIDE_BEAT_MS && flatMapBreathes()) return false;
  // It rests on the picture, and has been told to go since.
  for (const id of anim.moves.keys()) if (!kept.restless.has(id)) return false;
  for (const id of anim.slotMoves.keys()) if (!kept.restless.has(id)) return false;
  if (anim.strike && !kept.restless.has(anim.strike.id)) return false;
  const [left, top] = flatGlidePlace();
  return left <= 0 && top <= 0 && left + kept.canvas.width >= page.width && top + kept.canvas.height >= page.height;
}
function paintFlatGlide(now0) {
  const kept = flatGlide, goal = cameraFlight, own = cx, page = cx.canvas, {x, y} = cam, width = MAPW, height = MAPH;
  endFlatGlide();
  if (!goal || goal.scale !== cam.scale || goal.rot !== undefined || goal.tilt !== undefined || rdrag || cameraFollowManual) return false;
  if (kept.pause > 0) { kept.pause--; return false; }
  const SC = DPR * cam.scale, dx = goal.x - x, dy = goal.y - y;
  const right = Math.ceil(Math.abs(SC * (COSR * dx - SINR * dy)) / 2 + 2), across = page.width + 2 * right;
  const below = Math.ceil(Math.abs(SC * (SINR * dx + COSR * dy) * YS * cameraTiltProjection()) / 2 + 2), down = page.height + 2 * below;
  if (across * down > FLAT_GLIDE_MOST * page.width * page.height || flatChartView() !== "") return false;
  // Fallout breathes, so ground that carries some is painted every time.
  if (falloutHeld.size || state.map.tiles.some(tile => tile.fallout_until && falloutStrength(tile))) return false;
  const canvas = kept.canvas ||= canvasBesideTheMap(), restless = restlessUnits(mapUnits());
  if (canvas.width !== across || canvas.height !== down) { canvas.width = across; canvas.height = down; }
  // A wider view from half way, as the painters measure it (`paintFlatSheet`).
  cx = canvas.getContext("2d");
  cam.x = x + dx / 2; cam.y = y + dy / 2; MAPW += 2 * right / DPR; MAPH += 2 * below / DPR;
  try {
    if (flatSeamInView()) return false;
    const ground = drawFlatGround(now0);
    drawFlatOverGround(ground, now0, null, restless);
    Object.assign(kept, {ground, restless, boxes: cityPlateBoxes, x: cam.x, y: cam.y, right, below, at: now0, served: 0});
  } finally {
    cx = own; cam.x = x; cam.y = y; MAPW = width; MAPH = height;
  }
  kept.state = state; kept.asked = flatGlideAsked();
  return true;
}
function showFlatGlide() {
  const kept = flatGlide, [left, top] = flatGlidePlace();
  cx.setTransform(1, 0, 0, 1, 0, 0); cx.globalAlpha = 1; cx.lineCap = "butt"; cx.lineJoin = "miter";
  cx.drawImage(kept.canvas, left, top);
  flatWorldTransform();
  // A nameplate is found where it is shown (`cityPlateAt`).
  cityPlateBoxes = kept.boxes.map(box => ({...box, x: box.x + left / DPR, y: box.y + top / DPR}));
  flatGround.now = {x: cam.x, y: cam.y, scale: cam.scale, at: performance.now()}; flatGround.shown = true;
  gpuNeedsSettledPaint = true;
  kept.served++;
}
function endFlatGlide() {
  const kept = flatGlide;
  if (kept.state !== null && kept.served < 2) kept.pause = FLAT_GLIDE_PAUSE;
  kept.state = kept.ground = kept.restless = kept.boxes = kept.asked = null;
}
function dropFlatGlide() {
  endFlatGlide();
  if (flatGlide.canvas) { flatGlide.canvas.width = 0; flatGlide.canvas.remove(); flatGlide.canvas = null; }
}
// A globe needs no sheets, and two of a large screen are tens of megabytes.
function dropFlatSheets() {
  dropFlatPictures();
  dropFlatGlide();
  dropFlatChart();
  dropFlatMarks();
}
function dropFlatPictures() {
  for (const name of ["picture", "veil"]) if (flatGround[name]) { flatGround[name].width = 0; flatGround[name].remove(); flatGround[name] = null; }
  flatGround.drawn = null;
}
// --- The ground of a whole world, kept from turn to turn ----------------------
//
// With a whole world in view its camera seldom rests: it drifts, or follows, a
// little every frame. No sheet made for a place of the camera could serve that
// (the seam where a round world is cut stands at the edge of the view), so all of
// the ground was painted once or twice a turn, some 3,400 tiles, for the thirty
// that had changed. This picture is of the world, not of the view: a turn paints
// boxes round what changed, and every frame shows it where the camera has got to,
// a second time past the seam.
//
// It is asked for ground that nobody has to be told about: a world known whole,
// with no lens and no fog. A drawing asked for twice in one turn is asked for by
// something no tile shows (a switch, art that has arrived), and paints it all.
//
// A zoom has another scale in every frame, and none of them is worth a picture. It is
// shown the one there is, larger or smaller by up to twice, and turns go on being
// painted at that one's scale; once the camera rests it is painted for where it stopped.
const FLAT_CHART_TURNS = 32;          // it is painted whole after 2 turns then 4 and so on up to so many
const FLAT_CHART_MOST = 2.5;          // views: of a map nearer than that a sheet is smaller
const FLAT_CHART_SHARE = .4;          // of the picture: past this it is painted whole
const FLAT_CHART_REACH = 2.4;         // hex sides from a tile's middle that a change of it may show
const FLAT_CHART_NEAR = 1.7;          // and that a change of its marks or its owner does
const FLAT_CHART_INK = 1.65;          // hex sides from its middle that its own ink reaches
const FLAT_CHART_BLOCK = 4;           // pixels: the grid that boxes are laid on
const FLAT_CHART_STRETCH = 2;         // times larger or smaller than painted: in a zoom only
const FLAT_CHART_PINCH_MS = 120;      // fingers that moved so lately still zoom
const flatChart = {
  canvas: null,
  work: null,
  asked: "",
  view: "",
  scale: 0,
  zoomed: 0,
  state: null,
  tiles: null,
  beside: null,
  over: null,
  near: null,
  turns: 0,
  lasts: 2,
  x: 0,
  y: 0,
  stats: {whole: 0, patched: 0, shown: 0, share: 0},
};
// What the engine says of a tile that no painter of the ground reads.
const FLAT_TILE_UNREAD = new Set(["pos", "appeal", "yields", "disaster_yields", "improvement_yields", "tourism", "adjacency",
  "district_yields", "owner_city", "owner_city_name", "continent", "coastal_lowland", "planned_district", "resource_inactive"]);
const FLAT_TILE_NEAR = new Set(["owner", "improvement", "pillaged", "resource", "district", "wonder", "storm", "drought"]);
// What the picture is good for at any scale, or "" for a view that is painted as it was.
function flatChartView() {
  const {width, height} = state.map, page = cx.canvas;
  if (!(width > 0) || TMAP.size < width * height || tileSight().turnVisible !== TMAP) return "";
  if (mapLens || cam.rot || cameraTiltProjection() !== 1 || mapWrapsY() || falloutHeld.size) return "";
  if (Number.isInteger(state.view_player) || chartIsOpen() || mapEdgeVeiled()) return "";
  if (document.documentElement.classList.contains("strange-pane")) return "";
  if (Math.abs(DPR * MAPW - page.width) > 1 || Math.abs(DPR * MAPH - page.height) > 1) return "";
  return [DPR, YS, state.seed, width, height, mapWrapsX()].join();
}
function flatChartFits() {
  const page = cx.canvas, pixels = DPR * cam.scale;
  return WW() * pixels * WH() * YS * pixels <= FLAT_CHART_MOST * page.width * page.height;
}
function chartedFlatGround(now0) {
  const chart = flatChart, view = flatChartView(), {scale} = cam, before = chart.asked;
  chart.asked = view && `${view}|${scale}`;
  if (chart.asked !== before) chart.zoomed = now0;
  // Asked for at one scale twice, the camera rests or only moves. But a turn has a drawing
  // of its own, which comes between two frames of a zoom at the scale of the first.
  const glides = Boolean(cameraZoom || cameraFlight || touchGesture && now0 - chart.zoomed < FLAT_CHART_PINCH_MS);
  const stood = view !== "" && chart.asked === before && !glides;
  const zooms = !stood && (flatGround.moving || glides) && before.startsWith(`${view}|`);
  const stretch = view !== "" && chart.view === view ? scale / chart.scale : 0;
  const serves = stood ? stretch === 1 : stretch >= 1 / FLAT_CHART_STRETCH && stretch <= FLAT_CHART_STRETCH;
  if (view === "" || !(serves || (stood || zooms) && flatChartFits())) { dropFlatChart(); return null; }
  if (!serves) beginFlatChart(view);
  const again = chart.state === state;
  if (!again || stood && flatGround.moving === null) paintFlatChart(now0, again || ++chart.turns >= chart.lasts);
  if (chart.scale !== scale || again && glides && flatGround.moving === null) gpuNeedsSettledPaint = true;
  dropFlatPictures();
  flatGround.shown = true;
  showFlatChart();
  if (chart.state === state) return chart.over;
  chart.state = state;
  // What lies over the ground asks this of it, and the same of every frame of a turn.
  const {visible, turnVisible} = tileSight();
  return chart.over = {
    hiddenMap: {open: false, solid: false, cells: [], monsterCells: []}, onscreen: [], tiles: state.map.tiles, visible, visSet: turnVisible,
    workedSet: new Set(state.cities.flatMap(city => city.citizens ? city.citizens.worked_tiles.map(key) : [])),
  };
}
function beginFlatChart(view) {
  const chart = flatChart, across = DPR * cam.scale, down = across * YS, room = 2 * Math.ceil(3 * S * across);
  chart.view = view; chart.scale = cam.scale; chart.lasts = 2; chart.tiles = null; chart.state = null;
  chart.canvas ||= document.createElement("canvas"); chart.work ||= document.createElement("canvas");
  let width = Math.ceil(WW() * across) + room, height = Math.ceil(WH() * down) + room;
  width += (width ^ cx.canvas.width) & 1; height += (height ^ cx.canvas.height) & 1;
  for (const canvas of [chart.canvas, chart.work]) { canvas.width = width; canvas.height = height; }
  // About the middle of the world, on the pixels of the page as it now stands.
  chart.x = cam.x + Math.round((WW() / 2 - cam.x) * across) / across;
  chart.y = cam.y + Math.round((WH() / 2 - cam.y) * down) / down;
}
function dropFlatChart() {
  const chart = flatChart;
  for (const name of ["canvas", "work"]) if (chart[name]) { chart[name].width = 0; chart[name] = null; }
  chart.view = ""; chart.state = chart.tiles = chart.beside = chart.over = null;
  dropFlatStand();
}
// How far from the tile's middle it looks another way, in hex sides.
function flatTileChange(tile, old) {
  let reach = 0;
  const compare = name => {
    const now = tile[name], was = old[name];
    if (now === was || FLAT_TILE_UNREAD.has(name) || (now ?? false) === (was ?? false)) return;
    if (now && was && typeof now === "object" && typeof was === "object" && JSON.stringify(now) === JSON.stringify(was)) return;
    reach = Math.max(reach, FLAT_TILE_NEAR.has(name) ? FLAT_CHART_NEAR : FLAT_CHART_REACH);
  };
  for (const name in tile) compare(name);
  for (const name in old) if (!(name in tile)) compare(name);
  return reach;
}
// Everything the ground is painted from that is not a tile's own.
function flatChartBeside() {
  const beside = new Map(), note = (tileKey, what) => beside.set(tileKey, `${beside.get(tileKey) || ""}|${what}`);
  for (const pos of state.camps) note(key(pos), "camp");
  for (const city of state.cities) note(key(city.pos), "city");
  for (const [tileKey, buildings] of districtBuildingsByTile()) note(tileKey, JSON.stringify(buildings));
  // Weather moves and fallout glows: both are painted again every turn.
  for (const tile of falloutTiles()) note(key(tile.pos), `fallout${state.turn}`);
  for (const event of state.active_disasters || []) for (const pos of event.tiles || []) note(key(pos), `${event.kind}${state.turn}`);
  return beside;
}
// The places that look another way than when they were painted, or null for all.
function flatChartChanged() {
  const chart = flatChart, tiles = state.map.tiles, before = chart.tiles, was = chart.beside, beside = flatChartBeside(), changed = [];
  chart.tiles = tiles; chart.beside = beside;
  if (!before || before.length !== tiles.length) return null;
  for (let at = 0; at < tiles.length; at++) {
    const tile = tiles[at], old = before[at];
    if (tile === old) continue;
    const reach = flatTileChange(tile, old);
    if (!reach) continue;
    // A natural wonder is one picture over several tiles.
    if (tile.pos[0] !== old.pos[0] || tile.pos[1] !== old.pos[1] ||
        tile.feature !== old.feature && (isNaturalWonder(tile.feature) || isNaturalWonder(old.feature))) return null;
    changed.push([...tile.pos, reach]);
  }
  const beheld = tileKey => changed.push([...tileKey.split(",").map(Number), FLAT_CHART_REACH]);
  for (const [tileKey, what] of beside) if (was.get(tileKey) !== what) beheld(tileKey);
  for (const tileKey of was.keys()) if (!beside.has(tileKey)) beheld(tileKey);
  return changed;
}
// Boxes of the picture round those places, and which tiles have ink in them.
function flatChartBoxes(changed) {
  const {canvas, stats} = flatChart, block = FLAT_CHART_BLOCK, scale = DPR * cam.scale, ink = FLAT_CHART_INK * S * scale + 1;
  const across = Math.ceil(canvas.width / block), down = Math.ceil(canvas.height / block);
  const stale = new Uint8Array(across * down), near = new Uint8Array(across * down);
  const mark = (grid, x, y, far) => {
    const x0 = Math.max(0, Math.floor((x - far) / block)), x1 = Math.min(across - 1, Math.floor((x + far) / block));
    const y0 = Math.max(0, Math.floor((y - far) / block)), y1 = Math.min(down - 1, Math.floor((y + far) / block));
    if (x0 <= x1) for (let row = y0; row <= y1; row++) grid.fill(1, row * across + x0, row * across + x1 + 1);
  };
  const toX = x => x * scale + canvas.width / 2, toY = y => y * scale + canvas.height / 2;
  const round = WW() * scale, copies = mapWrapsX() ? [-round, 0, round] : [0];
  for (const [q, r, sides] of changed) {
    const [x, y] = hexXY(q, r), reach = sides * S * scale + 1;
    // What stands by the seam shows on both sides of it.
    for (const past of copies) {
      mark(stale, toX(x) + past, toY(y), reach);
      mark(near, toX(x) + past, toY(y), reach + ink + block);
    }
  }
  const boxes = []; let open = [], area = 0;
  for (let row = 0; row < down; row++) {
    const now = [];
    for (let col = 0; col < across; col++) {
      if (!stale[row * across + col]) continue;
      let end = col; while (end < across && stale[row * across + end]) end++;
      let box = open.find(above => above.col === col && above.end === end);
      if (box) box.to++; else boxes.push(box = {col, end, from: row, to: row + 1});
      now.push(box); area += end - col; col = end;
    }
    open = now;
  }
  stats.share = area / (across * down);
  if (stats.share > FLAT_CHART_SHARE) return null;
  const at = (x, y) => Math.floor(toY(y) / block) * across + Math.floor(toX(x) / block);
  return {boxes, near: ([y, x, tile]) => near[at(x, y)] === 1 || isNaturalWonder(tile.feature)};
}
// The ground as this turn has it: boxes of it, or all.
function paintFlatChart(now0, whole) {
  const chart = flatChart, page = cx, {x, y, scale} = cam, width = MAPW, height = MAPH, {canvas, work, stats} = chart;
  let done = false;
  cam.x = chart.x; cam.y = chart.y; cam.scale = chart.scale; MAPW = canvas.width / DPR; MAPH = canvas.height / DPR;
  try {
    const changed = flatChartChanged(), patch = whole || !changed ? null : flatChartBoxes(changed);
    if (!patch) {
      chart.near = () => true; cx = canvas.getContext("2d");
      drawFlatGround(now0);
      if (chart.turns >= chart.lasts) chart.lasts = Math.min(FLAT_CHART_TURNS, 2 * chart.lasts);
      chart.turns = 0; stats.whole++;
    } else if (patch.boxes.length) {
      chart.near = patch.near; cx = work.getContext("2d");
      drawFlatGround(now0);
      const g = canvas.getContext("2d"), block = FLAT_CHART_BLOCK;
      g.setTransform(1, 0, 0, 1, 0, 0);
      for (const {col, end, from, to} of patch.boxes) {
        const box = [col * block, from * block, (end - col) * block, (to - from) * block];
        g.clearRect(...box);
        g.drawImage(work, ...box, ...box);
      }
      stats.patched++;
    }
    done = true;
  } finally {
    cx = page; cam.x = x; cam.y = y; cam.scale = scale; MAPW = width; MAPH = height; chart.near = null;
    if (!done) chart.tiles = null;
  }
}
function flatChartCorner() {
  const {canvas, x, y} = flatChart, scale = DPR * cam.scale, stretch = cam.scale / flatChart.scale, width = canvas.width * stretch, height = canvas.height * stretch;
  // On whole pixels, as a sheet is: between two of them the picture would be soft.
  const place = stretch === 1 ? Math.round : at => at;
  return {width, height, stretch, left: place(DPR * MAPW / 2 + scale * (wrapX(x) - cam.x) - width / 2),
          top: place(DPR * MAPH / 2 + scale * YS * (y - cam.y) - height / 2)};
}
function showFlatChart() {
  const {canvas, stats} = flatChart, {left, top, width, height, stretch} = flatChartCorner();
  const page = cx.canvas, round = Math.floor(WW() * DPR * cam.scale);
  stats.shown++;
  cx.setTransform(1, 0, 0, 1, 0, 0);
  cx.globalAlpha = 1; cx.lineCap = "butt"; cx.lineJoin = "miter";
  cx.fillStyle = "#0a0e14"; cx.fillRect(0, 0, page.width, page.height);
  const lay = at => { if (stretch === 1) cx.drawImage(canvas, at, top); else cx.drawImage(canvas, at, top, width, height); };
  if (!mapWrapsX()) lay(left);
  else {
    cx.save();
    if (round < page.width) clipToFlatWorld(left + width / 2, top + height / 2, round);
    for (const at of [left - round, left, left + round]) if (at < page.width && at + width > 0) lay(at);
    cx.restore();
  }
  flatWorldTransform();
}
// --- What stands still on a flat map, kept between two turns -------------------
//
// ★★ A watched world drifts a pixel or so from picture to picture and some units walk.
// For that every city, nameplate and unit was drawn again two or three times a turn,
// which was most of such a picture on a slow computer. A lean page now keeps the
// picture as it stands when all that rests is drawn and nothing that moves is, and the
// pictures up to the next turn show that, moved by the pixels the ground has moved
// (`flatChartCorner`), with those that walk, strike or flash on top (`restlessUnits`).
//
// - Only the animation loop is shown it. Every other `draw` paints from the state.
// - The rings of land that changes hands and of camps on the alert lie under the
//   cities, so they go on in steps: with every turn, or after `FLAT_STAND_MS`.
// - What drifts into view at the edge has its ground at once, and its marks with the
//   next picture that is drawn whole; more than `FLAT_STAND_FAR` is never owed them.
const FLAT_STAND_FAR = 12;                // pixels of the canvas
const FLAT_STAND_MS = 150;                // and two pictures at least
const FLAT_STAND_PAUSE = 8;               // whole drawings without one once nobody was shown the last
const flatStand = {
  canvas: null,
  state: null,
  ground: null,
  restless: null,
  boxes: null,
  left: 0,
  top: 0,
  at: 0,
  served: 0,
  pause: 0,
};
const restlessUnits = units => new Set(units.filter(unit => anim.moves.has(unit.id) || anim.slotMoves.has(unit.id) ||
  anim.strike?.id === unit.id || unitHasHealth(unit) && unit.hp <= 25).map(unit => unit.id));
function flatStandAsks(ground) {
  return leanEffects() && ground === flatChart.over && flatChart.scale === cam.scale && !sel && !selCity && !rdrag && !sitePick;
}
function flatStandShift() {
  const {left, top} = flatChartCorner();
  return [left - flatStand.left, top - flatStand.top];
}
function flatStandServes(now0) {
  const kept = flatStand, page = cx.canvas;
  if (flatGround.moving === null || !kept.canvas || kept.state !== state || !flatStandAsks(kept.ground)) return false;
  if (kept.canvas.width !== page.width || kept.canvas.height !== page.height || flatChartView() !== flatChart.view) return false;
  if (kept.served > 1 && now0 - kept.at > FLAT_STAND_MS || anim.strike && !kept.restless.has(anim.strike.id)) return false;
  // It stands still on the kept picture, and has been told to go since.
  for (const id of anim.moves.keys()) if (!kept.restless.has(id)) return false;
  return flatStandShift().every(far => Math.abs(far) <= FLAT_STAND_FAR);
}
function keepFlatStand(ground, restless, now0) {
  const kept = flatStand, page = cx.canvas, {served} = kept;
  // In the animation loop only where the last one lasted: a hand moves the map too far for any.
  if (flatGround.moving !== null && served < 2) return;
  if (kept.state && !served) kept.pause = FLAT_STAND_PAUSE;
  kept.state = null;
  if (kept.pause > 0) { kept.pause--; return; }
  kept.canvas ||= document.createElement("canvas");
  if (kept.canvas.width !== page.width || kept.canvas.height !== page.height) { kept.canvas.width = page.width; kept.canvas.height = page.height; }
  const g = kept.canvas.getContext("2d", {alpha: false}), {left, top} = flatChartCorner();
  g.globalCompositeOperation = "copy"; g.drawImage(page, 0, 0);
  Object.assign(kept, {state, ground, restless, boxes: cityPlateBoxes, left, top, at: now0, served: 0});
}
function showFlatStand() {
  const kept = flatStand, [right, down] = flatStandShift(), {width, height} = cx.canvas;
  if (right || down) {
    cx.save(); cx.setTransform(1, 0, 0, 1, 0, 0); cx.beginPath();
    if (right) cx.rect(right > 0 ? 0 : width + right, 0, Math.abs(right), height);
    if (down) cx.rect(0, down > 0 ? 0 : height + down, width, Math.abs(down));
    cx.clip(); showFlatChart(); cx.restore();
  }
  cx.setTransform(1, 0, 0, 1, 0, 0); cx.globalAlpha = 1; cx.lineCap = "butt"; cx.lineJoin = "miter";
  cx.drawImage(kept.canvas, right, down);
  flatWorldTransform();
  // A nameplate is found where it is shown (`cityPlateAt`).
  cityPlateBoxes = kept.boxes.map(box => ({...box, x: box.x + right / DPR, y: box.y + down / DPR}));
  flatGround.now = {x: cam.x, y: cam.y, scale: cam.scale, at: performance.now()}; flatGround.shown = true;
  kept.served++;
  return kept.ground;
}
function dropFlatStand() {
  const kept = flatStand;
  if (kept.canvas) kept.canvas.width = 0;
  kept.canvas = kept.state = kept.ground = kept.restless = kept.boxes = null;
}
// A view wider than the world shows it once: every tile where it is nearest to
// the camera, and so an edge that runs along the hexes on both sides.
function clipToFlatWorld(midX, midY, round) {
  const {x, y} = flatChart, scale = DPR * cam.scale, hex = S * SQ3, edge = [];
  for (let row = 0; row < state.map.height; row++) {
    const first = cam.x - WW() / 2, odd = (row & 1) / 2, col = Math.ceil(first / hex - odd - 1e-9);
    let at = midX + scale * ((col + odd - .5) * hex - x);
    // On the copy of the picture that this edge is in.
    at += round * Math.round((DPR * MAPW / 2 - scale * WW() / 2 - at) / (scale * WW()));
    const down = midY + scale * YS * (S * 1.5 * row - y);
    edge.push([at, down - scale * YS * S / 2], [at, down + scale * YS * S / 2]);
  }
  const past = 2 * S * scale, [[first, from]] = edge, [last, to] = edge[edge.length - 1];
  edge.unshift([first, from - past]); edge.push([last, to + past]);
  cx.beginPath();
  for (const [at, down] of edge) cx.lineTo(at, down);
  for (const [at, down] of edge.reverse()) cx.lineTo(at + round, down);
  cx.closePath(); cx.clip();
}
// --- end of the kept ground of a whole world
function strokeFlatHexBatch(onscreen, color) {
  if (!onscreen.length) return;
  cx.strokeStyle = color;
  cx.lineWidth = 1;
  for (let start = 0; start < onscreen.length; start += FLAT_HEX_BATCH_CHUNK) {
    const end = Math.min(onscreen.length, start + FLAT_HEX_BATCH_CHUNK);
    cx.beginPath();
    for (let i = start; i < end; i++) {
      const entry = onscreen[i];
      appendHexPath(entry[1], entry[0] - elev(entry[2]), S);
    }
    cx.stroke();
  }
}
function drawFlatTerritoryWashes(onscreen) {
  const byOwner = new Map();
  for (let i = 0; i < onscreen.length; i++) {
    const entry = onscreen[i], t = entry[2];
    if (t.owner === null || t.owner === undefined) continue;
    let coords = byOwner.get(t.owner);
    if (!coords) { coords = []; byOwner.set(t.owner, coords); }
    coords.push(entry[1], entry[0] - elev(t));
  }
  if (!byOwner.size) return;
  const owners = [...byOwner].sort((a, b) => a[0] - b[0]);
  const chunk = FLAT_HEX_BATCH_CHUNK * 2;
  cx.globalAlpha = TERRITORY_TINT_SCALE * 0.11;
  for (const [owner, coords] of owners) {
    cx.fillStyle = pcol(owner);
    for (let start = 0; start < coords.length; start += chunk) {
      const end = Math.min(coords.length, start + chunk);
      cx.beginPath();
      for (let i = start; i < end; i += 2) appendHexPath(coords[i], coords[i + 1], S + 0.15, true);
      cx.fill();
    }
  }
  for (const [owner, coords] of owners) {
    cx.fillStyle = pcol(owner);
    cx.globalAlpha = TERRITORY_TINT_SCALE * (ownerIsCityState(owner)
      ? MAP_CIV_HIERARCHY.flatWashCityState
      : MAP_CIV_HIERARCHY.flatWashMajorStrategic);
    for (let start = 0; start < coords.length; start += chunk) {
      const end = Math.min(coords.length, start + chunk);
      cx.beginPath();
      for (let i = start; i < end; i += 2) appendHexPath(coords[i], coords[i + 1], S - 0.5, true);
      cx.fill();
    }
  }
  cx.globalAlpha = 1;
}
function drawFlatMiniTiles(tiles, layout, visible) {
  const terrainBatches = new Map();
  const ownerBatches = new Map();
  for (let i = 0; i < tiles.length; i++) {
    const t = tiles[i];
    const [x, y] = miniHexCenter(t.pos, layout);
    const terrainColor = tileGroundColor(t);
    const color = visible.has(key(t.pos)) ? terrainColor : shade(terrainColor, 0.42);
    let coords = terrainBatches.get(color);
    if (!coords) { coords = []; terrainBatches.set(color, coords); }
    coords.push(x, y);
    if (t.owner !== null && t.owner !== undefined) {
      let own = ownerBatches.get(t.owner);
      if (!own) { own = []; ownerBatches.set(t.owner, own); }
      own.push(x, y);
    }
  }
  const size = layout.size + 0.12;
  const chunk = FLAT_HEX_BATCH_CHUNK * 2;
  for (const [color, coords] of terrainBatches) {
    mx2.fillStyle = color;
    for (let start = 0; start < coords.length; start += chunk) {
      const end = Math.min(coords.length, start + chunk);
      mx2.beginPath();
      for (let i = start; i < end; i += 2) appendMiniHexPath(coords[i], coords[i + 1], size, true);
      mx2.fill();
    }
  }
  for (const [owner, coords] of ownerBatches) {
    mx2.fillStyle = cityBannerColor(owner);
    mx2.globalAlpha = TERRITORY_TINT_SCALE * (ownerIsCityState(owner)
      ? MAP_CIV_HIERARCHY.minimapCityState : MAP_CIV_HIERARCHY.minimapMajor);
    for (let start = 0; start < coords.length; start += chunk) {
      const end = Math.min(coords.length, start + chunk);
      mx2.beginPath();
      for (let i = start; i < end; i += 2) appendMiniHexPath(coords[i], coords[i + 1], size, true);
      mx2.fill();
    }
  }
  mx2.globalAlpha = 1;
}
{
  let keptFlat = null;
  drawUnitMovementTails = function (unitAlpha) {
    const trails = unitMovementRoutes();
    if (!trails.length) return;
    if (!keptFlat || keptFlat.trails !== trails) {
      const active = [];
      for (const {owner, path, alpha, future} of trails) {
        const color = pcol(owner), trim = pcol2(owner);
        // A portal ends a stroke, but only the real last tile gets a tip.
        const paths = state.map?.zones ? portalTrailSegments(path) : [path];
        for (const segment of paths) {
          active.push({path:segment, alpha, color, trim, future, tip:segment.at(-1) === path.at(-1)});
        }
      }
      keptFlat = {trails, active};
    }
    const lean = typeof leanEffects === "function" && leanEffects();
    const scale = flatRouteScale(), points = [];
    if (lean) { cx.save(); cx.translate(0, 7); }
    for (const {path, color, trim, alpha, future, tip} of keptFlat.active) {
      let nearX = cam.x, nearY = cam.y;
      points.length = 0;
      for (const pos of path) {
        const point = unitMapPoint(pos, nearX, nearY);
        nearX = point.x; nearY = point.y;
        points.push(mapPointToView(point));
      }
      if (lean) {
        cx.beginPath();
        traceUnitRoute(cx, points, scale, future, tip);
        strokeRouteInk(color, trim, unitAlpha * alpha * .78, scale, future);
      } else strokeUnitTailRoute(points, color, trim, unitAlpha * alpha, future, tip);
    }
    if (lean) cx.restore();
  };
}

// ── what each tile is worth to a district ───────────────────────────────────
// The district lens's sums, for app.js, which has no room left for them.
function districtLensNaturalWonder(feature) {
  return Boolean(ruleSpec("features", feature)?.natural_wonder);
}
function districtLensNeighbors(tile) {
  if (!tile || !state) return [];
  if (planetMap()) {
    const cell = PLANET?.cells?.get(key(tile.pos));
    return cell ? cell.nbrs.map(neighbor => TMAP.get(neighbor)).filter(Boolean) : [];
  }
  return DIRS.map(direction =>
    TMAP.get(key(worldCanonPos([tile.pos[0] + direction[0], tile.pos[1] + direction[1]]))))
    .filter(Boolean);
}
function districtLensNeighborIndex(tile, position) {
  if (!tile || !position) return -1;
  const wanted = key(position);
  if (planetMap()) return PLANET?.cells?.get(key(tile.pos))?.nbrs?.indexOf(wanted) ?? -1;
  return DIRS.findIndex(direction =>
    key(worldCanonPos([tile.pos[0] + direction[0], tile.pos[1] + direction[1]])) === wanted);
}
function districtLensWorldDistance(a, b) {
  if (!a || !b || !state) return Infinity;
  if (planetMap()) {
    const from = PLANET?.cells?.get(key(a));
    const target = key(b);
    if (from) {
      const seen = new Set([key(a)]), queue = [{at:key(a), distance:0}];
      while (queue.length) {
        const next = queue.shift();
        if (next.at === target) return next.distance;
        if (next.distance >= 3) continue;
        for (const neighbor of PLANET.cells.get(next.at)?.nbrs || []) {
          if (seen.has(neighbor)) continue;
          seen.add(neighbor); queue.push({at:neighbor, distance:next.distance + 1});
        }
      }
      return Infinity;
    }
  }
  const columns = worldWrapsX() ? [-state.map.width, 0, state.map.width] : [0];
  const bColumn = offsetColumn(b);
  return Math.min(...columns.map(column =>
    hexDist(a, [bColumn + column - Math.floor(b[1] / 2), b[1]])));
}
// The one observed seat's technologies. Above the world there is no observed
// seat — `state.me` follows the acting major there, so the omniscient lens
// reads null and skips tech gates entirely rather than flickering through a
// different empire's laboratory every simulated turn.
function districtLensKnownTechs() {
  return districtLensOmniscient() ? null : new Set(state?.me?.techs || []);
}
function districtLensPlacementIsVisible(tile, spec, neighbors, cityCenters, city, owner) {
  if (!tile || !spec || tile.flooded || tile.submerged || tile.district || tile.planned_district ||
      tile.wonder || cityCenters.has(key(tile.pos)) || tile.improvement === "national_park" ||
      tile.terrain === "mountain" || tileImpassable(tile) || districtLensNaturalWonder(tile.feature))
    return false;
  const knownTechs = districtLensKnownTechs();
  const civ = state?.players?.[owner]?.civ;
  const vietnamSpecialty = civ === "Vietnam" && spec.specialty !== false && !spec.water;
  const removalTech = {forest:"mining", jungle:"bronze_working", marsh:"irrigation"}[tile.feature];
  if (vietnamSpecialty && !["forest", "jungle", "marsh"].includes(tile.feature)) return false;
  if (!vietnamSpecialty && removalTech && knownTechs && !knownTechs.has(removalTech)) return false;
  const resource = ruleSpec("resources", tile.resource);
  if (resource && !["bonus", "artifact"].includes(resource.class)) return false;
  const resourceImprovement = ruleSpec("improvements", resource?.improvement);
  if (resourceImprovement?.tech && knownTechs && !knownTechs.has(resourceImprovement.tech)) return false;

  const water = isWater(tile);
  const placement = spec.placement || (spec.water ? "water" : "land");
  const adjacentCity = neighbors.some(neighbor => cityCenters.has(key(neighbor.pos)));
  const adjacentOwnCity = !!city && neighbors.some(neighbor => key(neighbor.pos) === key(city.pos));
  const adjacentLand = neighbors.some(neighbor => !isWater(neighbor));
  let valid;
  switch (placement) {
    case "coast":
    case "water_park":
      valid = water && ["coast", "lake"].includes(tile.terrain) &&
        tile.feature !== "reef" && adjacentLand;
      break;
    case "flat_land": valid = !water && !tile.hills; break;
    case "hills": valid = !water && !!tile.hills; break;
    case "hills_adjacent_city": valid = !water && !!tile.hills && adjacentOwnCity; break;
    case "not_adjacent_city": valid = !water && !adjacentCity; break;
    case "forest": valid = !water && ["forest", "jungle"].includes(tile.feature); break;
    case "vietnam_feature": valid = !water && ["forest", "jungle", "marsh"].includes(tile.feature); break;
    case "aqueduct": {
      const cityEdge = districtLensNeighborIndex(tile, city?.pos);
      const riverSource = (tile.river_edges || []).some((present, edge) => present && edge !== cityEdge);
      const waterSource = riverSource || neighbors.some(neighbor =>
        neighbor.terrain === "mountain" || neighbor.feature === "oasis" || neighbor.terrain === "lake");
      valid = !water && adjacentOwnCity && waterSource;
      break;
    }
    case "dam":
      valid = !water && ["floodplains", "grassland_floodplains", "plains_floodplains"]
        .includes(tile.feature) && !!tile.river;
      break;
    case "canal": {
      const connections = neighbors
        .filter(neighbor => (city && key(neighbor.pos) === key(city.pos)) || isWater(neighbor))
        .map(neighbor => districtLensNeighborIndex(tile, neighbor.pos))
        .filter(index => index >= 0);
      valid = !water && !tile.hills && connections.some(left => connections.some(right => {
        const difference = Math.abs(left - right);
        return Math.min(difference, 6 - difference) >= 2;
      }));
      break;
    }
    case "land":
    case "": valid = !water && !spec.water; break;
    default: valid = water === !!spec.water;
  }
  return valid && !(civ === "Gaul" && spec.specialty !== false && adjacentOwnCity);
}
function districtLensSourceCount(source, tile, neighbors, district, cityCenters, owner, includePlans = false) {
  switch (source) {
    case "self": return 1;
    case "river": return tile.river ? 1 : 0;
    case "mountain": return neighbors.filter(neighbor => neighbor.terrain === "mountain").length;
    case "forest":
    case "woods": return neighbors.filter(neighbor => neighbor.feature === "forest").length;
    case "rainforest":
    case "jungle": return neighbors.filter(neighbor => neighbor.feature === "jungle").length;
    case "natural_wonder": return neighbors.filter(neighbor =>
      districtLensNaturalWonder(neighbor.feature)).length;
    case "reef": return neighbors.filter(neighbor =>
      ["reef", "great_barrier_reef"].includes(neighbor.feature)).length;
    case "great_barrier_reef": return neighbors.filter(neighbor =>
      neighbor.feature === "great_barrier_reef").length;
    case "geothermal_fissure": return neighbors.filter(neighbor =>
      neighbor.feature === "geothermal_fissure").length;
    case "pamukkale": return neighbors.filter(neighbor => neighbor.feature === "pamukkale").length;
    case "district": {
      const gaul = state?.players?.[owner]?.civ === "Gaul" &&
        RULES?.districts?.[district]?.specialty !== false;
      return gaul ? 0 : neighbors.filter(neighbor =>
        !!neighbor.district || cityCenters.has(key(neighbor.pos)) ||
        (includePlans && !!neighbor.planned_district)).length;
    }
    case "city_center": return neighbors.filter(neighbor => cityCenters.has(key(neighbor.pos))).length;
    case "wonder": return neighbors.filter(neighbor => !!neighbor.wonder).length;
    case "coast_resource":
    case "sea_resource": return neighbors.filter(neighbor => isWater(neighbor) && !!neighbor.resource).length;
    case "strategic_resource": return neighbors.filter(neighbor =>
      ruleSpec("resources", neighbor.resource)?.class === "strategic").length;
    case "luxury_resource": return neighbors.filter(neighbor =>
      ruleSpec("resources", neighbor.resource)?.class === "luxury").length;
    case "resource": return neighbors.filter(neighbor => !!neighbor.resource).length;
    case "mine":
    case "quarry":
    case "lumber_mill":
    case "plantation":
    case "farm": return neighbors.filter(neighbor => neighbor.improvement === source).length;
    default:
      return RULES?.districts?.[source]
        ? neighbors.filter(neighbor =>
          (neighbor.district && districtLensIsFamily(neighbor.district, source)) ||
          (includePlans && neighbor.planned_district?.district &&
            districtLensIsFamily(neighbor.planned_district.district, source))).length
        : 0;
  }
}
function districtLensPolicyPercent(district, owner) {
  // Policies are private. The focused player's cards are the one set the
  // observation legitimately carries, so only use them for that player's
  // prospective and existing districts; foreign sites stay at their visible
  // map-derived amount. The omniscient view has no focused player — `me`
  // follows the acting major — so every empire stays at the map-derived
  // figure there rather than one empire's total flickering by turn.
  if (districtLensOmniscient() || owner !== districtLensViewer()) return 0;
  const family = districtLensFamily(district);
  const effect = `${family}_adjacency_pct`;
  let percent = 0;
  for (const policy of state?.me?.policies || [])
    percent += Number(RULES?.policies?.[policy]?.effects?.[effect]) || 0;
  return percent;
}
function districtLensYields(district, tile, neighbors, cityCenters, owner, includePlans = false) {
  const spec = RULES?.districts?.[district];
  const yields = districtLensBlankYields();
  if (!spec) return yields;
  for (const [source, bonus] of Object.entries(spec.adjacency || {})) {
    const count = districtLensSourceCount(
      source, tile, neighbors, district, cityCenters, owner, includePlans);
    for (const kind of DISTRICT_LENS_YIELDS)
      yields[kind] += Math.trunc(count * (Number(bonus?.[kind]) || 0));
  }
  if (state?.players?.[owner]?.civ === "Gaul" && spec.specialty !== false) {
    const kind = {
      campus:"science", holy_site:"faith", commercial_hub:"gold", harbor:"gold",
      theater_square:"culture", industrial_zone:"production",
    }[districtLensFamily(district)];
    if (kind) yields[kind] += Math.trunc(
      neighbors.filter(neighbor => neighbor.improvement === "mine").length * .5);
  }
  const percent = districtLensPolicyPercent(district, owner);
  if (percent) for (const kind of DISTRICT_LENS_YIELDS)
    yields[kind] += yields[kind] * percent / 100;
  return yields;
}
function districtLensCityVisibleDistricts(city, visible) {
  return (state?.map?.tiles || []).filter(tile =>
    visible.has(key(tile.pos)) && tile.owner_city === city.id &&
    (tile.district || tile.planned_district?.district));
}
function districtLensCityCanBuild(district, city, visible) {
  const spec = RULES?.districts?.[district];
  if (!spec || !city) return false;
  const tiles = districtLensCityVisibleDistricts(city, visible);
  const familyCount = family => tiles.filter(tile =>
    districtLensIsFamily(tile.district || tile.planned_district?.district, family)).length;
  const ownTiles = (state?.map?.tiles || []).filter(tile =>
    visible.has(key(tile.pos)) && tile.owner === city.owner &&
    (tile.district || tile.planned_district?.district));
  const perCity = spec.max_per_city === null ? Infinity
    : (Number.isFinite(spec.max_per_city) ? spec.max_per_city : 1);
  if (familyCount(district) >= perCity) return false;
  if (Number.isFinite(spec.max_per_empire) && ownTiles.filter(tile =>
    districtLensIsFamily(tile.district || tile.planned_district?.district, district)).length >= spec.max_per_empire)
    return false;
  if ((spec.excludes || []).some(excluded => familyCount(excluded) > 0)) return false;
  if (spec.specialty !== false) {
    const capacity = 1 + Math.floor((Math.max(1, Number(city.pop) || 1) - 1) / 3);
    if (tiles.filter(tile => RULES?.districts?.[tile.district || tile.planned_district?.district]?.specialty !== false)
      .length >= capacity) return false;
  }
  return true;
}
function districtLensData() {
  const district = districtLensDistrict();
  if (!district || !state || !RULES?.districts?.[district])
    return {values:new Map(), high:1};
  const planet = planetMap() ? PLANET : null;
  if (districtLensCache.state === state && districtLensCache.rules === RULES &&
      districtLensCache.district === district && districtLensCache.planet === planet)
    return districtLensCache.data;

  const omniscient = districtLensOmniscient();
  const visible = state._sightFromTiles || Array.isArray(state.visible) ? tileSight().visible : new Set();
  const cityCenters = new Set((state.cities || [])
    .filter(city => Array.isArray(city.pos) && visible.has(key(city.pos)))
    .map(city => key(city.pos)));
  const viewer = districtLensViewer();
  // Whose prospective sites this lens forecasts: the observed seat's cities,
  // or every empire's at once above the world — the omniscient spectator is
  // entitled to all information, and tying candidates to the acting player
  // made the lens flash a different empire's plots every simulated turn.
  const planCities = new Map((state.cities || [])
    .filter(city => (omniscient
      ? city.owner !== null && city.owner !== undefined
      : city.owner === viewer) && Array.isArray(city.pos) && visible.has(key(city.pos)))
    .map(city => [city.id, city]));
  const cityBuildable = new Map();
  const values = new Map();
  let high = 0;
  for (const tile of state.map.tiles || []) {
    const tileKey = key(tile.pos);
    // Remembered tiles are deliberately excluded, including from the neighbor
    // sets below. A value can therefore change when a different civilization
    // looks at the same ground, but it can never disclose fogged information.
    if (!visible.has(tileKey)) continue;
    const owner = tile.owner;
    const neighbors = districtLensNeighbors(tile).filter(neighbor => visible.has(key(neighbor.pos)));
    if (tile.district) {
      // Any member of the selected family lights up — a rival's seowon under
      // the campus lens — and is priced by its own rules, not the lens's.
      if (!districtLensIsFamily(tile.district, district)) continue;
      const yields = districtLensYields(tile.district, tile, neighbors, cityCenters, owner);
      // Existing districts in another empire are the one exception to the
      // no-foreign-planning rule for a seated viewer: show only when visible
      // surroundings give it a bonus. The omniscient spectator instead sees
      // every standing member of the family, +0 included.
      if (!omniscient && !districtLensHasBonus(yields)) continue;
      values.set(tileKey, {kind:"existing", yields});
      high = Math.max(high, Math.abs(districtLensTotal(yields)));
      continue;
    }
    const city = planCities.get(tile.owner_city);
    if (!city || owner !== city.owner || districtLensWorldDistance(tile.pos, city.pos) > 3) continue;
    // Each empire plans with the district its civilization actually builds:
    // the campus family lens prices a seowon on Korean ground.
    const variant = omniscient
      ? districtLensCivVariant(district, state.players?.[city.owner]?.civ)
      : district;
    if (!RULES.districts[variant]) continue;
    if (!cityBuildable.has(city.id))
      cityBuildable.set(city.id, districtLensCityCanBuild(variant, city, visible));
    if (!cityBuildable.get(city.id) || !districtLensPlacementIsVisible(
      tile, RULES.districts[variant], neighbors, cityCenters, city, city.owner)) continue;
    const yields = districtLensYields(variant, tile, neighbors, cityCenters, city.owner, true);
    values.set(tileKey, {kind:"candidate", yields});
    high = Math.max(high, Math.abs(districtLensTotal(yields)));
  }
  const data = {values, high:Math.max(1, high)};
  districtLensCache = {state, rules:RULES, district, planet, data};
  return data;
}

// ── lean city nameplate shells ───────────────────────────────────────────────
// On a lean page the pill, strokes, population and name of each city nameplate
// are painted once, on a small canvas of their own, and stamped in a single
// drawImage call. Not on one sheet for all, as the unit flags are: some city
// grows nearly every turn, and the first stamp off a sheet the graphics
// processor holds waits for it after every change. Chrome keeps a canvas this
// small in memory.
const CITY_PLATE_SCALE_STEP = 1.25, CITY_PLATE_SIDE = 1024, CITY_PLATES_KEPT = 256;
const cityPlates = new Map(), cityPlatesLatest = new Map();
function stampCityNameplateShell(ctx, bx, by, tw, bannerHeight, popWidth, minorPlate, bannerColor, strokeColor, nameInk, pop, name, nameFont, toPage) {
  if (!leanEffects() || ctx.globalAlpha !== 1 || !toPage) return false;
  if (Math.abs(toPage.b) > 1e-4 || Math.abs(toPage.c) > 1e-4 || !(toPage.a > 0) || !(toPage.d > 0) || Math.abs(toPage.a - toPage.d) > 1e-3) return false;
  const made = CITY_PLATE_SCALE_STEP ** Math.ceil(Math.log(Math.max(0.5, toPage.a)) / Math.log(CITY_PLATE_SCALE_STEP) - 1e-9);
  const pad = 2, pw = Math.ceil((tw + pad * 2) * made), ph = Math.ceil((bannerHeight + pad * 2) * made);
  if (pw > CITY_PLATE_SIDE || ph > CITY_PLATE_SIDE) return false;
  const key = `${minorPlate ? 1 : 0}|${Math.round(tw)}|${bannerColor}|${strokeColor}|${nameInk}|${pop}|${name}|${made}`;
  let pic = cityPlates.get(key);
  if (!pic && cityInkWaits()) {
    // The one it had, stretched; null if it has had none.
    pic = cityPlatesLatest.get(name);
    if (!pic) return null;
  }
  if (!pic) {
    pic = document.createElement("canvas");
    pic.width = pw; pic.height = ph;
    const g = pic.getContext("2d");
    g.setTransform(made, 0, 0, made, pad * made, pad * made);
    g.textAlign = "center"; g.textBaseline = "middle";
    g.fillStyle = shade(bannerColor, minorPlate ? .43 : .31);
    g.beginPath(); g.roundRect(0, 0, tw, bannerHeight, bannerHeight / 2); g.fill();
    g.strokeStyle = strokeColor; g.lineWidth = minorPlate ? 1 : 2.5; g.stroke();
    if (!minorPlate) {
      g.strokeStyle = bannerColor; g.lineWidth = 1;
      g.beginPath(); g.roundRect(2, 2, tw - 4, bannerHeight - 4, (bannerHeight - 4) / 2); g.stroke();
    }
    g.fillStyle = bannerColor;
    g.beginPath(); g.roundRect(2, 2, popWidth, bannerHeight - 4, (bannerHeight - 4) / 2); g.fill();
    g.fillStyle = "#10151d"; g.font = `700 ${minorPlate ? 10 : 12}px Georgia, serif`;
    g.fillText(pop, 2 + popWidth / 2, bannerHeight / 2 + .5);
    g.fillStyle = nameInk; g.font = nameFont; g.textAlign = "left";
    g.fillText(name, popWidth + 7, bannerHeight / 2 + .5);
    if (cityPlates.size >= CITY_PLATES_KEPT) cityPlates.delete(cityPlates.keys().next().value);
    cityPlates.set(key, pic); cityPlatesLatest.set(name, pic);
    if (cityPlatesLatest.size > 512) cityPlatesLatest.clear();
  }
  ctx.drawImage(pic, bx - pad, by - pad, pw / made, ph / made);
  return true;
}

// ── the signs on a nameplate ─────────────────────────────────────────────────
// A capital's star is not in the plate's font, nor a building's sign in any the
// page names: the first of each sends the browser looking for a font that has
// it, 79 ms for the star on a slow computer, and that came in the middle of the
// first zoom on a city. So did the narrow figures of a health bar, 30 ms. They
// are looked for once the page has been up a while: by a worker, which has
// nothing to paint meanwhile, and what it has found is found for the page too
// (283 ms of first uses came to 38, docs/VIEWER_SMOOTHNESS.md). The page asks
// for each after it, in an idle moment of its own: that is quick then, and where
// there is no such worker it is how they are found.
const CITY_SIGN_FONT = "'Segoe UI Symbol', 'Segoe UI Emoji', sans-serif", MAP_LETTERS_AFTER_MS = 1500;
const MAP_LETTERS = [["800 12px Georgia, serif", "★ CITY"], ["700 12px Georgia, serif", "12"], [HEALTH_FIGURE_FONT, "72"], ["12px " + CITY_SIGN_FONT, "⬡"], ["12px " + CITY_SIGN_FONT, "🏛"], ["12px " + CITY_SIGN_FONT, "🛠"], ["10px " + CITY_SIGN_FONT, "🛡"]];
const MAP_LETTERS_WORKER = `onmessage = event => {
  const g = new OffscreenCanvas(1, 1).getContext("2d");
  for (const [font, letters] of event.data) { g.font = font; g.measureText(letters); }
  postMessage(0);
};`;
function findMapLetters() {
  if (!MAP_LETTERS.length || typeof requestIdleCallback !== "function") return;
  requestIdleCallback(() => {
    const g = document.createElement("canvas").getContext("2d"), [font, letters] = MAP_LETTERS.shift();
    g.font = font; g.measureText(letters);
    findMapLetters();
  });
}
function sendForMapLetters() {
  try {
    const source = URL.createObjectURL(new Blob([MAP_LETTERS_WORKER], {type: "text/javascript"}));
    const worker = new Worker(source);
    worker.onmessage = worker.onerror = () => { worker.terminate(); URL.revokeObjectURL(source); findMapLetters(); };
    worker.postMessage(MAP_LETTERS);
  } catch (_) { findMapLetters(); }
}
setTimeout(sendForMapLetters, MAP_LETTERS_AFTER_MS);

// ── a nameplate's glow ───────────────────────────────────────────────────────
// A page that is not lean has a soft glow of the owner's colour round each
// major city's plate: a blurred shadow under its fill, and another under its
// outline. Blurred on every frame, sixteen plates took the graphics process of
// a 4 GB laptop 15 ms (docs/VIEWER_SMOOTHNESS.md, "A nameplate's glow is
// blurred once"). Each is blurred once now, on a small canvas that holds the
// two and nothing else, and stamped where it was; the plate, its lines and its
// letters are drawn on the page as they were.
//
// `shadowBlur` is in device pixels whatever the transform, so a glow is made at
// the page's own scale, to the nearest of steps 6% apart: a zoom would want a
// new one on every frame, and a blur stretched by 3% is the same blur.
const CITY_PLATE_GLOW_BLUR = 7, CITY_PLATE_GLOW_STEP = 1.06, CITY_PLATE_GLOWS_KEPT = 192;
const cityPlateGlows = new Map();
// The glow of a plate `width` by `height`, or null where the page has to blur
// it itself: on a map turned under its camera.
function cityPlateGlow(width, height, color, toPage) {
  if (!(toPage.a > 0) || !(toPage.d > 0) || Math.abs(toPage.b) > 1e-4 || Math.abs(toPage.c) > 1e-4) return null;
  const near = scale => CITY_PLATE_GLOW_STEP ** Math.round(Math.log(scale) / Math.log(CITY_PLATE_GLOW_STEP));
  const sx = near(toPage.a), sy = near(toPage.d);
  const key = `${Math.round(width)}|${height}|${color}|${sx}|${sy}`;
  let glow = cityPlateGlows.get(key);
  if (glow) {
    cityPlateGlows.delete(key);                // most recently used goes last
  } else {
    // Half the outline's width, and the blur, gone by three and a half sigmas.
    const room = Math.ceil(1.25 * Math.max(sx, sy)) + 13;
    const w = Math.ceil(width * sx) + room * 2, h = Math.ceil(height * sy) + room * 2;
    if (w > CITY_PLATE_SIDE || h > CITY_PLATE_SIDE) return null;
    const canvas = document.createElement("canvas");
    canvas.width = w; canvas.height = h * 2;
    const g = canvas.getContext("2d"), away = w * 2;
    g.shadowColor = color; g.shadowBlur = CITY_PLATE_GLOW_BLUR;
    g.shadowOffsetX = away;                    // the shape itself stays off the canvas
    g.lineWidth = 2.5;
    for (const part of [0, 1]) {
      g.save();
      g.beginPath(); g.rect(0, part * h, w, h); g.clip();
      g.setTransform(sx, 0, 0, sy, room - away, room + part * h);
      g.beginPath(); g.roundRect(0, 0, width, height, height / 2);
      if (part) g.stroke(); else g.fill();
      g.restore();
    }
    glow = {canvas, w, h, room, width, sx, sy};
    if (cityPlateGlows.size >= CITY_PLATE_GLOWS_KEPT) cityPlateGlows.delete(cityPlateGlows.keys().next().value);
  }
  cityPlateGlows.set(key, glow);
  return glow;
}
// `part` 0 is the fill's, 1 the outline's.
function stampCityPlateGlow(ctx, glow, part, x, y, width) {
  const {canvas, w, h, room} = glow, kx = width / (glow.width * glow.sx), ky = 1 / glow.sy;
  ctx.drawImage(canvas, 0, part * h, w, h, x - room * kx, y - room * ky, w * kx, h * ky);
}

// ── cached stroked city text sprites, worked-tile set, and affine orbit rings ─
// Skia does not glyph-cache `strokeText`, so stroking every city name,
// governor posting and turn counter on every spinning frame costs measurable
// main-thread time. Quantizing to whole-point sprites (modelled on
// `planetEmpireLabelSprite`) turns each stroke+fill pair into one `drawImage`.
const CITY_TEXT_SPRITE_FONT = "system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
// A zoom passes through every size, and making fifty names again is a tenth of
// a second on a slow computer: while a hand is on the camera a picture spends
// CITY_TEXT_HAND_MS on them, the rest wear the size they have, and a name that
// has none yet comes a picture or two later. So it is after a cut to another
// view ("Watch as"), which is answered first and named in the next pictures:
// `cutTurn` is its turn, and the next turn's picture has every name.
const cityTextSprites = { map: new Map(), measure: null, latest: new Map(), spent: 0, cutTurn: null };
const CITY_TEXT_HAND_MS = 6, CITY_TEXT_CUT_MS = 16;
// A plate stamped again is a tenth of this: here something was made for it, the
// plate or the first of a glyph beside it, which the browser fetches by then.
const CITY_PLATE_MADE_MS = 1;
function cityPlateDrawn(began) {
  const spent = performance.now() - began;
  if (spent > CITY_PLATE_MADE_MS) cityTextSprites.spent += spent;
}
// Whether this picture has made as many names and plates as it may. A zoom is
// asked for itself: on a slow computer one picture outlasts the time a hand is
// remembered for, and the next had made all fifty again.
function cityInkWaits() {
  const {spent, cutTurn} = cityTextSprites, zooming = typeof cameraZoom !== "undefined" && Boolean(cameraZoom);
  if (!(spent > CITY_TEXT_HAND_MS && (zooming || typeof handOnCamera === "function" && handOnCamera(performance.now()) ||
      cutTurn !== null && cutTurn === state?.turn && spent > (viewChanging ? 1 : 2) * CITY_TEXT_CUT_MS))) return false;
  return gpuNeedsSettledPaint = true;
}
function drawCityStrokedText(ctx, text, x, y, weight, size, fill, stroke, lineWidth, baseline = "middle",
                             family = CITY_TEXT_SPRITE_FONT) {
  if (!text) return;
  if (typeof document === "undefined" || typeof ctx.drawImage !== "function") {
    ctx.font = `${weight} ${size}px ${family}`;
    ctx.textAlign = "center";
    ctx.strokeStyle = stroke; ctx.lineWidth = lineWidth;
    ctx.strokeText(text, x, y);
    ctx.fillStyle = fill;
    ctx.fillText(text, x, y);
    return;
  }
  const type = Math.max(8, Math.ceil(size));
  const toPage = typeof ctx.getTransform === "function" ? ctx.getTransform() : null;
  const pageScale = toPage ? Math.hypot(toPage.a, toPage.b) : (typeof DPR === "number" ? DPR : 1);
  const res = Math.max(1, Math.min(3, Math.ceil(Math.max(1, pageScale) * 2) / 2));
  const lineKey = Math.round(lineWidth * 10);
  const id = `${res}|${weight}|${type}|${baseline}|${fill}|${stroke}|${lineKey}|${family}|${text}`;
  const map = cityTextSprites.map, kin = `${weight}|${baseline}|${fill}|${stroke}|${family}|${text}`;
  let sprite = map.get(id), shown = id, started = 0;
  if (!sprite && cityInkWaits()) {
    sprite = map.get(shown = cityTextSprites.latest.get(kin));
    if (!sprite) return;
  }
  if (sprite) {
    map.delete(shown);
    map.set(shown, sprite);
  } else {
    started = performance.now();
    const canvas = document.createElement("canvas");
    const g = canvas.getContext("2d");
    const font = `${weight} ${type}px ${family}`;
    g.font = font;
    const textWidth = g.measureText(text).width;
    const pad = Math.ceil(lineWidth) + 2;
    const lw = Math.ceil(textWidth + pad * 2);
    const ascent = baseline === "alphabetic" ? Math.ceil(type * 1.15) + pad : 0;
    const lh = baseline === "alphabetic"
      ? ascent + Math.ceil(type * 0.45) + pad
      : Math.ceil(type * 1.5 + pad * 2);
    canvas.width = Math.max(1, Math.ceil(lw * res));
    canvas.height = Math.max(1, Math.ceil(lh * res));
    const width = canvas.width / res, height = canvas.height / res;
    const drawY = baseline === "alphabetic" ? ascent : height / 2;
    g.setTransform(res, 0, 0, res, 0, 0);
    g.font = font;
    g.textAlign = "center";
    g.textBaseline = baseline;
    g.lineJoin = "round";
    g.strokeStyle = stroke; g.lineWidth = lineWidth;
    g.strokeText(text, width / 2, drawY);
    g.fillStyle = fill;
    g.fillText(text, width / 2, drawY);
    sprite = { canvas, width, height, anchorY: drawY, type };
    map.set(id, sprite); cityTextSprites.latest.set(kin, id);
    if (cityTextSprites.latest.size > 512) cityTextSprites.latest.clear();
    // A lens has as many labels again as there are cities' names.
    const cap = (typeof leanEffects === "function" && leanEffects() ? 128 : 256) * (typeof mapLens !== "undefined" && mapLens ? 2 : 1);
    while (map.size > cap) {
      const oldest = map.keys().next().value;
      const evicted = map.get(oldest);
      if (evicted?.canvas) evicted.canvas.width = evicted.canvas.height = 0;
      map.delete(oldest);
    }
  }
  const shrink = size / sprite.type, dw = sprite.width * shrink, dh = sprite.height * shrink;
  ctx.drawImage(sprite.canvas, x - dw / 2, y - sprite.anchorY * shrink, dw, dh);
  if (typeof planetGpuOverlayInked === "function" && ctx === cx) planetGpuOverlayInked(x - dw / 2, y - sprite.anchorY * shrink, dw, dh);
  // To here, because the browser puts most of the work off until the first use.
  if (started) cityTextSprites.spent += performance.now() - started;
}

// On an orthographic globe, a circular satellite orbit projects to an exact 2D
// ellipse determined by the projected images of its two basis axes, avoiding
// 73 trig + projection calls per launched civilization on every frame.
//
// The part across the Earth's disc is left out. The ellipse shares the disc's
// centre, so the square of a point's distance from it is a cosine of twice the
// angle along the ellipse, and where that passes the disc's edge is known: two
// arcs, or the whole ring. A clip round the disc says the same and is a mask
// the size of the stage, painted in memory and uploaded on every frame: 3.7 ms
// of the graphics process on a 4 GB laptop for four orbits, against 0.8. It is
// kept for the shapes that are not ellipses.
function drawSkySatelliteOrbitPath(ctx, basis, view, radius, centerX, centerY) {
  if (!view.chart && !view.solid && typeof ctx.transform === "function") {
    const r = basis.ring;
    const u = planetProject([r * basis.ux, r * basis.uy, r * basis.uz], view, radius, centerX, centerY);
    const w = planetProject([r * basis.wx, r * basis.wy, r * basis.wz], view, radius, centerX, centerY);
    const ax = u.x - centerX, ay = u.y - centerY;
    const bx = w.x - centerX, by = w.y - centerY;
    if (Math.abs(ax * by - ay * bx) > 1e-2) {
      const uu = ax * ax + ay * ay, ww = bx * bx + by * by, uw = ax * bx + ay * by;
      const middle = (uu + ww) / 2, swing = Math.hypot((uu - ww) / 2, uw);
      const edge = (radius * radius - middle) / Math.max(swing, 1e-9);
      if (edge >= 1) return;
      const far = Math.atan2(uw, (uu - ww) / 2) / 2;
      ctx.save();
      ctx.transform(ax, ay, bx, by, centerX, centerY);
      ctx.beginPath();
      if (edge <= -1) ctx.arc(0, 0, 1, 0, Math.PI * 2);
      else for (const at of [far, far + Math.PI]) {
        const half = Math.acos(edge) / 2;
        ctx.moveTo(Math.cos(at - half), Math.sin(at - half));
        ctx.arc(0, 0, 1, at - half, at + half);
      }
      ctx.restore();
      ctx.stroke();
      return;
    }
  }
  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, MAPW, MAPH);
  ctx.arc(centerX, centerY, radius, 0, Math.PI * 2);
  ctx.clip("evenodd");
  ctx.beginPath();
  for (let step = 0; step <= 72; step++) {
    const point = planetProject(skySatelliteSite(basis, step / 72 * 6.283), view, radius, centerX, centerY);
    step ? ctx.lineTo(point.x, point.y) : ctx.moveTo(point.x, point.y);
  }
  ctx.stroke();
  ctx.restore();
}

let workedTileSetCities = null, workedTileSetCache = null;
function planetWorkedTileSet(cities) {
  if (cities === workedTileSetCities && workedTileSetCache) return workedTileSetCache;
  const worked = new Set();
  if (Array.isArray(cities)) {
    for (let i = 0; i < cities.length; i++) {
      const tiles = cities[i]?.citizens?.worked_tiles;
      if (!Array.isArray(tiles)) continue;
      for (let j = 0; j < tiles.length; j++) worked.add(key(tiles[j]));
    }
  }
  workedTileSetCities = cities;
  return workedTileSetCache = worked;
}

// ---- The globe's painted ground, a square at a time ------------------------

// Roads, cliffs and rivers are drawn in groups of one weight and one shade. A
// patch meets the groups in another order than a whole face: a fixed one keeps
// the same ink on top where two of them overlap.
function planetGroupsInOrder(groups) {
  return [...groups.byWeight.values()].sort((a, b) => a.weight - b.weight || a.alpha - b.alpha);
}

// Whether the ground of a known tile, `across`, changes when the tile next to
// it is found. Until then its inks took that side for foreign, dry, roadless
// and, under ice, frozen over.
function planetGpuMapFoundShows(tile, across) {
  if (!across) return false;
  const water = isWater(tile);
  return (across.owner != null && across.owner === tile.owner) || (hasRoad(across) && hasRoad(tile)) ||
    (water ? !isWater(across) : Boolean(across.river_edges?.some(Boolean))) ||
    (across.feature === "ice" && tile.feature !== "ice") || (across.feature === "volcanic_soil" && isVolcano(tile.feature));
}

// The cells to paint again when `tileKey` comes into sight or leaves it: its
// own, and the water its cliffs stand in.
function planetGpuMapSightTouches(map, tileKey, dirty) {
  const index = map.cellIndex.get(tileKey), cell = map.cells[index];
  if (index === undefined || !planetGpuMapSightShows(tileKey, cell)) return;
  dirty.add(index);
  TMAP.get(tileKey).cliff_edges?.forEach((cliff, side) => {
    const foot = cliff ? map.cellIndex.get(cell.nbrs[side]) : undefined;
    if (foot !== undefined) dirty.add(foot);
  });
}

// Whether the painted ground of a cell looks different in and out of sight.
// Only what `planetStrategicAlpha` fades there does: roads, coasts, cliffs,
// rivers, ice, volcanic soil and fallout, each drawn by its own cell with that
// cell's own sight. The terrain under them is dimmed by the graphics processor.
function planetGpuMapSightShows(tileKey, cell) {
  const tile = TMAP.get(tileKey);
  if (!tile) return false;
  if (hasRoad(tile) || tile.feature === "ice" || tile.feature === "volcanic_soil" || tile.fallout_until) return true;
  if (tile.river_edges?.some(Boolean) || tile.cliff_edges?.some(Boolean)) return true;
  return !isWater(tile) && cell.nbrs.some(neighbour => { const across = TMAP.get(neighbour); return across && isWater(across); });
}

// The six faces are painted and kept in squares of at most this many texels a
// side (docs/VIEWER_SMOOTHNESS.md, "A zoom painted the whole globe in one
// frame"): what is off the stage waits until it is on it, and a sharper ground
// is made a few squares a frame while the one it replaces is still shown.
const PLANET_GPU_MAP_SQUARE = 512, PLANET_GPU_MAP_AHEAD_MS = 8;
// How far the painted ground is stretched or shrunk under a moving camera
// before the cells are inked one by one instead, which costs twice the frame.
const PLANET_GPU_MAP_MOVING_STRETCH = 4, PLANET_GPU_MAP_MOVING_SHRINK = 8;
// By squares a side: each one's face, place, middle and reach.
const PLANET_GPU_MAP_SQUARES = new Map();
function planetGpuMapSquares(size) {
  const n = Math.max(1, Math.ceil(size / PLANET_GPU_MAP_SQUARE));
  let squares = PLANET_GPU_MAP_SQUARES.get(n);
  if (squares) return squares;
  PLANET_GPU_MAP_SQUARES.set(n, squares = []);
  for (let face = 0; face < 6; face++) {
    const axes = [planetGpuMapFaceCoords(face, 1, 0, 0), planetGpuMapFaceCoords(face, 0, 1, 0), planetGpuMapFaceCoords(face, 0, 0, 1)];
    const toward = (a, b) => {
      const s = Math.tan((a / n - .5) * Math.PI / 2), t = Math.tan((b / n - .5) * Math.PI / 2), long = Math.hypot(1, s, t);
      return axes.map(axis => (axis[0] + s * axis[1] + t * axis[2]) / long);
    };
    for (let b = 0; b < n; b++) for (let a = 0; a < n; a++) {
      const out = toward(a + .5, b + .5);
      const nearest = Math.min(...[[a, b], [a + 1, b], [a, b + 1], [a + 1, b + 1]].map(corner => {
        const p = toward(...corner); return out[0] * p[0] + out[1] * p[1] + out[2] * p[2]; }));
      squares.push({face, a, b, n, out, reach:Math.acos(Math.max(-1, Math.min(1, nearest)))});
    }
  }
  return squares;
}
// Adds a rectangle to a list of ones that do not touch: those it touches, and
// those the joined one then does, become one with it. Answers the joined one.
function planetGpuMapJoinRect(rects, {x0, y0, x1, y1}) {
  for (let i = 0; i < rects.length;) {
    const r = rects[i];
    if (r.x1 < x0 || x1 < r.x0 || r.y1 < y0 || y1 < r.y0) { i++; continue; }
    x0 = Math.min(x0, r.x0); y0 = Math.min(y0, r.y0);
    x1 = Math.max(x1, r.x1); y1 = Math.max(y1, r.y1);
    rects.splice(i, 1);
    i = 0;
  }
  const joined = {x0, y0, x1, y1};
  rects.push(joined);
  return joined;
}
function planetGpuMapSquareRect({a, b, n}, size) {
  return {x0:Math.round(a * size / n), y0:Math.round(b * size / n), x1:Math.round((a + 1) * size / n), y1:Math.round((b + 1) * size / n)};
}
// Whether any of a square can be on the stage: the stage is taken for the
// circle round it, and a margin is left for the light and the coarser copies.
function planetGpuMapSquareShows(square, frame) {
  const out = frame.basis?.out; if (!out) return true;
  const w = typeof MAPW === "number" ? MAPW : 0, h = typeof MAPH === "number" ? MAPH : 0;
  const half = w && h && frame.centerX !== undefined && frame.centerY !== undefined
    ? Math.hypot(Math.max(frame.centerX, w - frame.centerX), Math.max(frame.centerY, h - frame.centerY)) : Infinity;
  const reach = square.reach + .085 + (frame.sheet != null ? half / frame.radius : half < frame.radius ? Math.asin(half / frame.radius) : Math.PI / 2);
  return square.out[0] * out[0] + square.out[1] * out[1] + square.out[2] * out[2] >= Math.cos(Math.min(Math.PI, reach));
}
function planetGpuMapPaintSquare(gl, map, bake, square, bakeFrame) {
  const size = bake.faceSize, geometry = planetGpuMapFaceGeometry(map, bake, square.face);
  planetGpuMapPaintPatches(gl, map, [{face:square.face, geometry, rect:planetGpuMapSquareRect(square, size)}], size,
                           2 * size / (Math.PI * bake.radius), bakeFrame);
  bake.pending.delete(square);
}
// What a turn changed on one face: its own patches, or, when that would be
// most of the face, the painted squares it falls in.
function planetGpuMapChangedPatches(map, bake, face, dirty, frame) {
  const size = bake.faceSize, k = 2 * size / (Math.PI * bake.radius);
  const squares = planetGpuMapSquares(size).filter(square => square.face === face && !bake.pending.has(square));
  if (!squares.length) return [];
  const geometry = planetGpuMapFaceGeometry(map, bake, face), rects = planetGpuMapDirtyRects(geometry, dirty, size, k);
  if (rects[0] !== null) return rects.map(rect => ({face, geometry, rect}));
  const pad = geometry.reach * PLANET_GPU_MAP_INK_REACH, boxes = [];
  for (const index of dirty) { const entry = geometry.byIndex.get(index); if (entry) boxes.push(entry.box); }
  const patches = [];
  for (const square of squares) {
    const rect = planetGpuMapSquareRect(square, size);
    if (!boxes.some(box => size / 2 + (box[2] + pad) * k > rect.x0 && size / 2 + (box[0] - pad) * k < rect.x1 &&
                           size / 2 + (box[3] + pad) * k > rect.y0 && size / 2 + (box[1] - pad) * k < rect.y1)) continue;
    if (planetGpuMapSquareShows(square, frame)) patches.push({face, geometry, rect});
    else bake.pending.add(square);   // painted when it comes round
  }
  return patches;
}
// Ground past the horizon keeps what it has until the globe brings it round:
// what several turns changed there is painted once, and on the home page a third
// of what a turn changes is there. How far a tile faces the viewer is the cosine
// of its angle: 1 in the middle of the stage, 0 on the horizon. A tile is due
// three of its own radii before the horizon, for its size and for what is drawn
// over its edges, and every painting takes with it what is nearly due.
const PLANET_GPU_MAP_NEARLY_DUE = .12;
function planetGpuMapFacing(map, index, out) {
  const [x, y, z] = map.cells[index].center;
  return x * out[0] + y * out[1] + z * out[2];
}
function planetGpuMapDueAt(map, frame) { return frame.sheet ?? -6 / Math.sqrt(map.cells.length); }
function planetGpuMapOwedDue(map, bake, frame) {
  if (!bake.owed?.size) return false;
  const out = frame.basis.out, due = planetGpuMapDueAt(map, frame);
  for (const index of bake.owed) if (planetGpuMapFacing(map, index, out) > due) return true;
  return false;
}
// Leave out of `dirty` the tiles that can wait, and add the ones that no longer can.
function planetGpuMapOwe(map, bake, frame, dirty) {
  const out = frame.basis?.out, away = planetGpuMapDueAt(map, frame) - PLANET_GPU_MAP_NEARLY_DUE;
  if (!out || away <= -1) return;
  const owed = bake.owed ||= new Set();
  for (const index of owed) dirty.add(index);
  owed.clear();
  for (const index of dirty) if (planetGpuMapFacing(map, index, out) < away) { owed.add(index); dirty.delete(index); }
}
function planetGpuMapIsCurrent(bake, frame) {
  return bake.tiles === state.map.tiles && bake.turn === state.turn && bake.held === falloutHeld && (frame.spectator || bake.visible === frame.visible);
}
function planetGpuMapPaintChanges(gl, map, bake, frame, bakeFrame) {
  const dirty = planetGpuMapIsCurrent(bake, frame) ? new Set() : planetGpuMapDirtyCells(map, bake, frame), size = bake.faceSize;
  planetGpuMapOwe(map, bake, frame, dirty);
  let painted = 0; const patches = [];
  if (dirty.size) for (let face = 0; face < 6; face++) {
    const changed = planetGpuMapChangedPatches(map, bake, face, dirty, frame);
    if (changed.length) { painted++; patches.push(...changed); }
  }
  // Squares go one at a time: together they would grow the sheet they share.
  const k = 2 * size / (Math.PI * bake.radius), small = patches.filter(({rect}) => rect.x1 - rect.x0 < PLANET_GPU_MAP_SQUARE / 2);
  if (small.length) planetGpuMapPaintPatches(gl, map, small, size, k, bakeFrame);
  for (const patch of patches) if (!small.includes(patch)) planetGpuMapPaintPatches(gl, map, [patch], size, k, bakeFrame);
  bake.tiles = state.map.tiles; bake.turn = state.turn; bake.held = falloutHeld; bake.visible = frame.visible;
  return painted;
}
function planetGpuMapPainterFrame(bake, frame) {
  return {...frame, radius:bake.radius, scale:bake.radius / Math.max(1e-9, frame.radius) * frame.scale};
}
function planetGpuMapDropAhead(gl, map) {
  if (map.ahead) gl.deleteTexture(map.ahead.texture);
  map.ahead = null;
}
// Paint some of the ground this camera wants beside the ground it has.
// Answers whether it has taken the old one's place: once every square on the
// stage is painted, with whatever the turns changed while it was being made.
function planetGpuMapBakeAhead(gl, map, frame, want, settling) {
  const started = performance.now();
  let ahead = map.ahead;
  if (ahead && (ahead.signature !== want.signature || (!settling && ahead.faceSize !== want.faceSize) ||
                Math.abs(frame.radius / ahead.radius - 1) > (settling ? .5 : PLANET_GPU_MAP_REBAKE_DRIFT))) {
    planetGpuMapDropAhead(gl, map); ahead = null;
  }
  if (!ahead) {
    ahead = map.ahead = {...want, texture:planetGpuMapTexture(gl, gl.TEXTURE_CUBE_MAP), pending:new Set(planetGpuMapSquares(want.faceSize)),
                         tiles:state.map.tiles, turn:state.turn, held:falloutHeld, visible:frame.visible};
    for (let face = 0; face < 6; face++)
      gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, want.faceSize, want.faceSize, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  }
  gl.bindTexture(gl.TEXTURE_CUBE_MAP, ahead.texture);
  const painter = planetGpuMapPainterFrame(ahead, frame);
  // A turn's frame shows all of that turn: the ground of another view is
  // finished for it, and only the frames before it may go without.
  const cut = !want.beside && ahead.ground !== map.bake.ground, budget = cut && ahead.turn !== state.turn ? Infinity : PLANET_GPU_MAP_AHEAD_MS * (settling || want.beside ? 1 : cut && !viewChanging ? 6 : 3);
  let painted = 0;
  for (const square of [...ahead.pending]) {
    if (!planetGpuMapSquareShows(square, frame)) continue;
    if (painted && performance.now() - started > budget) return false;
    planetGpuMapPaintSquare(gl, map, ahead, square, painter); painted++;
  }
  if (!planetGpuMapIsCurrent(ahead, frame))
    planetGpuMapPaintChanges(gl, map, ahead, frame, painter);
  gl.generateMipmap(gl.TEXTURE_CUBE_MAP);
  gl.deleteTexture(map.lines);
  const {texture, ...bake} = ahead;
  map.lines = texture; map.bake = bake; map.ahead = null; bake.madeAt = performance.now();
  PLANET_GPU_MAP_STATS.fullBakes++;
  return true;
}
// A camera that follows an empire flies for a whole game, but after the first
// turns it hardly comes nearer or goes farther. Answers whether it has kept its
// distance for a while: its ground is painted for that, as under one that stands.
const PLANET_GPU_MAP_KEPT_MS = 1000, PLANET_GPU_MAP_KEPT_DRIFT = .1;
function planetGpuMapKeepsDistance(map, radius, now) {
  if (!(Math.abs(radius / map.keptRadius - 1) <= PLANET_GPU_MAP_KEPT_DRIFT)) { map.keptRadius = radius; map.keptSince = now; }
  return now - map.keptSince >= PLANET_GPU_MAP_KEPT_MS;
}
// The ground under this frame: painted, patched, or on its way. Answers why
// the painted ground cannot serve the frame, or "" when it can.
function planetGpuMapBakeLines(gl, map, frame) {
  // Another world, another seat's view, another screen: not this ground at all.
  const world = [state.seed, DPR].join("|"), ground = [world, frame.spectator, state.view_player ?? ""].join("|");
  const signature = [ground, frame.scale > PLANET_STRATEGIC_DETAIL_SCALE, frame.radius >= SKY_MARKERS].join("|");
  let bake = map.bake;
  // Half as sharp while the camera moves: a quarter of the painting, so it is
  // ready while it is still of use. The sharp one follows when it stops.
  // Six faces of 2048 are 134 MB with their smaller copies: a lean page, which
  // is short of memory as a rule, goes over to the squares at half of that size.
  const most = !map.soft && typeof leanEffects === "function" && leanEffects() ? Math.min(map.maxCube, 1024) : map.maxCube;
  const sharp = map.soft ? planetSoftFaceSize(frame.radius) : planetGpuMapFaceSize(frame.radius), far = sharp > most, started = performance.now();
  // "Watch as": the ground there is stands in while the other view's is painted
  // beside it, so that the click is answered at once. The fills are the new
  // view's from the first frame; the lines on them follow in the next few. Not
  // between two people at one screen, who may not see each other's lines.
  const drawn = bake ? frame.radius / bake.radius : 0, begun = far ? map.closeAhead : map.ahead;
  const standsIn = Boolean(bake) && bake.ground !== ground && bake.world === world && drawn <= PLANET_GPU_MAP_MOVING_STRETCH &&
    drawn * PLANET_GPU_MAP_MOVING_SHRINK >= 1 && (viewChanging || begun?.ground === ground);
  // A cut to another view is no zoom: its ground is made once, and sharp.
  const whole = !bake || bake.ground !== ground && !standsIn;
  // Few known tiles and no graphics processor: the canvas goes on with them
  // until this ground is painted beside it, a square or two a frame.
  const beside = Boolean(map.soft) && (whole || standsIn) && planetSoftFew();
  const moving = beside ? planetGpuMapSettling(map) : !whole && planetGpuMapSettling(map) && !(standsIn && map.cameraMovedAt < started);
  const keeps = planetGpuMapKeepsDistance(map, frame.radius, started) && moving && !far && !standsIn, settling = moving && !keeps;
  const faceSize = settling ? Math.max(256, Math.min(most, sharp / 2)) : sharp;
  // Sharper than six faces can be: the squares on the stage, by themselves.
  // Until they are painted the faces there are serve, stretched.
  // Those of a view just cut to are finished for the next turn's frame.
  const bare = whole || drawn > PLANET_GPU_MAP_MOVING_STRETCH || standsIn && begun?.ground === ground && begun.turn !== state.turn;
  if (map.soft && far && !settling) return "zoomed past the bake";
  map.closeOn = far && !map.soft && (planetGpuClose(gl, map, frame, {ground, signature, cut:standsIn}, bare) ||
    standsIn && !map.closeAhead && planetGpuClose(gl, map, frame, {ground, signature}, true));
  if (map.closeOn) { planetGpuMapDropAhead(gl, map); return ""; }
  if (far && standsIn && map.closeAhead) return "";
  if (!far) planetGpuCloseIdle(gl, map);
  if (far && (whole || standsIn)) return "zoomed past the bake";
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
  const canvasContext = cx; let painted = 0;
  try {
    if (beside) {
      planetGpuMapBakeAhead(gl, map, frame, {world, ground, signature, radius:frame.radius, faceSize, beside}, settling);
      gpuNeedsSettledPaint = true; return "first squares";
    }
    if (standsIn) {
      if (!planetGpuMapBakeAhead(gl, map, frame, {world, ground, signature, radius:frame.radius, faceSize}, settling)) { gpuNeedsSettledPaint = true; return ""; }
      bake = map.bake;
    } else if (!whole) {
      const drift = frame.radius / bake.radius;
      const renew = far && !settling ? false : bake.signature !== signature || (settling
        ? (drift > 1 + PLANET_GPU_MAP_MOVING_DRIFT || drift * PLANET_GPU_MAP_MOVING_STRETCH < 1) && started - (bake.madeAt ?? -Infinity) > PLANET_GPU_MAP_MOVING_REBAKE_MS
        : keeps ? Math.max(drift, 1 / drift) > 1 + PLANET_GPU_MAP_MOVING_DRIFT || 2 * bake.faceSize <= faceSize
        : Math.abs(drift - 1) > PLANET_GPU_MAP_REBAKE_DRIFT || faceSize !== bake.faceSize);
      if (renew) {
        if (planetGpuMapBakeAhead(gl, map, frame, {world, ground, signature, radius:frame.radius, faceSize}, moving)) bake = map.bake;
        else gpuNeedsSettledPaint = true;
      } else if (!settling) planetGpuMapDropAhead(gl, map);
      // A still globe gets no more frames by itself: ask for the sharp one.
      clearTimeout(map.settles);
      if (moving && (bake.radius !== frame.radius || bake.faceSize !== sharp))
        map.settles = setTimeout(() => { gpuNeedsSettledPaint = true; }, PLANET_GPU_MAP_SETTLE_MS + 20);
      const stretch = frame.radius / bake.radius;
      if (stretch > PLANET_GPU_MAP_MOVING_STRETCH || stretch * PLANET_GPU_MAP_MOVING_SHRINK < 1) return "zooming";
    } else {
      planetGpuMapDropAhead(gl, map);
      bake = map.bake = {world, ground, signature, radius:frame.radius, faceSize, madeAt:started, pending:new Set()};
    }
    const waiting = whole ? [] : [...bake.pending].filter(square => planetGpuMapSquareShows(square, frame));
    const sameState = !whole && planetGpuMapIsCurrent(bake, frame) && !planetGpuMapOwedDue(map, bake, frame);
    if (sameState && !waiting.length) return "";
    const painter = planetGpuMapPainterFrame(bake, frame);
    gl.bindTexture(gl.TEXTURE_CUBE_MAP, map.lines);
    if (typeof workerGroundBakeApply === "function" &&
        workerGroundBakeApply(gl, map, bake, frame, whole)) {
      painted = 1;
    } else if (whole) {
      painted = planetGpuMapPaintFaces(gl, map, bake, frame, painter);
    } else {
      if (!sameState) painted = planetGpuMapPaintChanges(gl, map, bake, frame, painter);
      for (const square of waiting) { planetGpuMapPaintSquare(gl, map, bake, square, painter); painted++; }
    }
    if (painted || whole) gl.generateMipmap(gl.TEXTURE_CUBE_MAP);
  } finally {
    cx = canvasContext; gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    if (whole) map.faceCanvas.width = map.faceCanvas.height = 1;
    if (map.patchCanvas.width * map.patchCanvas.height > 262144) map.patchCanvas.width = map.patchCanvas.height = 1;
    PLANET_GPU_MAP_STATS.faceBakes += painted; if (whole && !beside) PLANET_GPU_MAP_STATS.fullBakes++;
    const spent = performance.now() - started; PLANET_GPU_MAP_STATS.bakeMs += spent; PLANET_GPU_MAP_STATS.lineMs += spent;
  }
  return "";
}
// ---- Without a graphics processor the globe's ground is looked up ---------
//
// A browser with no graphics acceleration (a virtual machine, a remote
// desktop, a driver it refuses) drew the globe on the canvas, some 1,700 tiles
// filled, washed and stroked again on every frame that turned them, all of it
// on the page's own thread. Nothing of that is new from one frame to the next
// but where it stands, which is what the graphics path above is made of, and
// all it asks of a graphics processor is to keep squares of painted ground and
// to look them up. So here is one that does: `planetSoftGl` keeps the squares
// in memory, handed over by the same calls, and `planetSoftDraw` does for each
// pixel of the globe what the ground's shaders do
// (docs/VIEWER_SMOOTHNESS.md, "Without a graphics processor").
//
// It is the quicker however few tiles are known, one people's first hundred on a
// globe of bare parchment too. A view closer than the largest face serves,
// PLANET_SOFT_STRETCH times what that is sharpest for, is the canvas's still.
const PLANET_SOFT_FACE_MAX = 1536, PLANET_SOFT_STRETCH = 1.4, PLANET_SOFT_NOBODY = 65535, PLANET_SOFT_STEPS = 4096;
function planetSoftFaceSize(radius) {
  const size = planetGpuMapFaceSize(radius);
  return size > PLANET_SOFT_FACE_MAX && radius * DPR * Math.PI / 2 * PLANET_GPU_MAP_FACE_QUALITY <= PLANET_SOFT_FACE_MAX * PLANET_SOFT_STRETCH ? PLANET_SOFT_FACE_MAX : size;
}
// The squares take many frames' time to paint. The canvas paints a picture of the
// whole globe in no less, but one of few tiles in a fraction of it. So where
// few are known the page's first pictures are the canvas's, and the squares are
// begun a frame after the stage has been seen (`stage-settled`, above) and the
// engine is there, which needs the processor more until then (`engineLoading`).
const PLANET_SOFT_FEW = 1000;
function planetSoftFew() { return state.map.tiles.length < PLANET_SOFT_FEW; }
function planetSoftWaits(gpu) {
  if (gpu.seen === undefined) {
    gpu.seen = !planetSoftFew();
    if (gpu.seen) return false;
    const page = document.documentElement.classList, unseen = () => page.contains("exhibition-boot") && !page.contains("stage-settled") || engineLoading();
    const next = () => requestAnimationFrame(() => unseen() ? next() : requestAnimationFrame(() => setTimeout(() => { gpu.seen = true; if (state) draw(); })));
    next();
  }
  return !gpu.seen;
}
// A pixel is some forty steps of arithmetic, and vector instructions take four
// channels or four pixels a step, and four pixels of one tile are looked up
// together: `planetSoftFill` below, built from
// tools/globe_fill.rs by tools/globe_fill.py. It reads only its own memory, so
// what it reads is kept there from the start (`planetSoftRoom`), and nothing
// large is copied for a picture. A browser without them fills in JavaScript.
const PLANET_SOFT_FILL_OF = "ad813e6031672301", PLANET_SOFT_FILL =
  "AGFzbQEAAAABKgRgBn9/f39/fwF/YAF/AGACf38AYBN/f39/f39/f39/fHx8fHx8fHx8AAMFBAABAgMFAwEAAQYNAn8BQYAgC38AQcAiCwcmBAZtZW1vcnkCAARmaWxsAAEEbWluaQADC19faGVhcF9iYXNlAwEKlT8E+AQEAX8DfQF/AnsCQCAFQQFxRQ0AIAAoAiwgAkECdCIGaioCACIHIAOylCAAKAIkIAZqKgIAkkMAAAA/kiAHQ2Zm5j9gIAdDZmZmQGBqIgNBF3RBgICA/ANzviIIlEMAAAC/kiIJQwAAAD9gRQ0AIAggByAEspQgACgCKCAGaioCAJJDAAAAP5KUQwAAAL+SIgdDAAAAP2BFDQAgCSAAKALAASADdUF+arIiCF9FDQAgByAIX0UNACAAIANBAnRqKAKYASAAKAI0IAJBAnQiBGooAgAgA3UgB/wAIgpqIAAoAsQBIAN1IgZsQQJ0aiAAKAIwIARqKAIAIAN1QQJ0aiAJ/AAiBEECdGoiAyAGQQJ0aiAD/V0AAP1XAAABIgv9U0UNAP0MAAEAAQABAAEAAQABAAEAASAJIASyk0MAAIBBlPwAQQR0/QAEoKCAgAAgC/2KASAL/YkBIgv9kQEgByAKspNDAACAQZT8AP0Q/ZUBIAtBBP2LAf2OAf2VASILIAsgC/0NCAkKCwwNDg8ICQoLDA0OD/2OAUEI/Y0BIgv9DIUAhQCFAIUAhQCFAIUAhQD9lQFBCP2NASALIAVBBHEbIgsgC/0NBgcGBwYHBgcODw4PDg8ODyIMIAxBB/2NAf2OAf2RASAB/RH9iQH9lQFBCP2NASAL/Y4BIgsgC/1m/RsAQYCAgHhyIQELAkAgBUECcUUNACAAKAIgIAJBAnQiBWovAQAiAv0QIAAoAhwgBWr9CQIA/YkB/ZUBQYACIAJr/RAgAf0R/YkB/ZUB/Y4BQQj9jQEgC/0NAAIEAAAAAAAAAAAAAAAAAP0bAEGAgIB4ciEBCyABC+cpEwJ/AnsBfwF9B38HewN/AX0Cewl/A3sOfwF9AnsBfwd7GX8EfQF7I4CAgIAAQcAAayIBJICAgIAAAkAgACgCsAEiAkEBSA0AIAD9AALIASIDIAP9DQABAgMAAQIDAAECAwABAgMhBCAAKAK8ASEFIAP9HwMhBiAAQZgBaiEHIABB0ABqIQggAEE4aiEJQQAgACgCtAEiCmshCyAAKAKoASIMQQJ0IQ0gAP0AAuwBIg4gA/0NDA0ODwwNDg8MDQ4PDA0ODyEPIA4gA/0NAAECAwABAgMAAQIDAAECAyEQIAD9AALoASIOIAP9DQwNDg8MDQ4PDA0ODwwNDg8hESAOIAP9DQABAgMAAQIDAAECAwABAgMhEiAA/QAC5AEiDiAD/Q0MDQ4PDA0ODwwNDg8MDQ4PIRMgDiAD/Q0AAQIDAAECAwABAgMAAQIDIRQgACgCACIVIAAoAqwBIhYgDGxBAnRqIRdDAACAPyAD/R8BIhiV/RMhGSAD/R8CQwAAAL+S/RMhGiAAKAIwIRsgACgCNCEcIAAoAsQBIR0gACgCJCEeIAAoAighHyAAKALAASEgIAAoAiwhISAAKAIYISIgACgCpAEhIyAA/QkC4AEhJCAA/QkC3AEhJSAA/QkC2AEhJiAAKAIIIScgACgCBCEoIAAoArgBISkgACgCDCEqIAAoAhQhKyAAKAIQISxBACEtQQAhLgNAAkAgLCAuQQJ0Ii9qKAIAIjAgKyAvaigCACIxTg0AIBUgDCAWIC5qIjJsQQJ0aiEzICogKSAuQQJ2bEECdGohNCAGIDKyIjWTQwAAAL+SIBiV/RMhNgNAIBkgMP0R/QwAAAAAAQAAAAIAAAADAAAA/a4B/foBIjcgGv3lAf3mASEDICggLUECdCIvaiI4/QAAACEOAkACQCAnDQAgNiE5DAELIDYgJyAvav0AAAAiOv3mASE5IAMgOv3mASEDCwJAAkACQCAOICb95gEgAyAU/eYB/eQBIDkgE/3mAf3kASI6/eABIjsgDiAl/eYBIAMgEv3mAf3kASA5IBH95gH95AEiPP3gASI9/UYgOyAOICT95gEgAyAQ/eYB/eQBIDkgD/3mAf3kASI5/eABIj79Rv1OIgP9owENACA9ID79RiI/IAP9TyI7/aMBDQECQCADID/9UP1TDQAgOiA6/eEBIDn9DAAAAAAAAAAAAAAAAAAAAAD9RCID/VIhOv0MBAAAAAQAAAAEAAAABAAAAP0MBQAAAAUAAAAFAAAABQAAACAD/VIhAyA8/eEBITkgPiE7DAMLIDogOf3hASI+IDogA/1SIj0gPf3hASA6IDwgOSA7/VIgA/1SIj/9DAAAAAAAAAAAAAAAAAAAAAD9RCI9/VIgO/1SITogPf0MAQAAAAEAAAABAAAAAQAAAP0MAwAAAAMAAAADAAAAAwAAAP0MBQAAAAUAAAAFAAAABQAAACA7/VIgA/1S/a4BIQMgOSA+ID39UiA8/eEBIDv9UiE5ID/94AEhOwwCCyA5/eEBIDkgOv0MAAAAAAAAAAAAAAAAAAAAAP1EIgP9UiE6/QwBAAAAAQAAAAEAAAABAAAAIAP9TyEDIDz94QEhOQwBCyA5IDn94QEgPP0MAAAAAAAAAAAAAAAAAAAAAP1EIgP9UiE5/QwCAAAAAgAAAAIAAAACAAAA/QwDAAAAAwAAAAMAAAADAAAAIAP9UiEDID0hOwsgASAEIAQgO/3nASI7IDn95gH95AH9+AEiOf0LBCAgASAEIDsgOv3mAf3kAf34ASI6/QsEECABIAP9CwQAAkACQAJAAkACQCAxIDBrIi9BA0wNACAD/RsAIkAgA/0bAUcNACBAIAP9GwJHDQAgQCAD/RsDRw0AIDMgMEECdGohQQJAIAkgQEECdCJCaigCACJADQAgQSA0IDAgCmsiL0F8cWooAgA2AgAgQSA0IC9BAWpBfHFqKAIANgIEIEEgNCAvQQJqQXxxaigCADYCCCBBIDQgL0EDakF8cWooAgA2AgwMBAsgQCAjIDn9GwBBAXRqLwEAIkNBCGoiREEEdiAFbEEBdGogIyA6/RsAQQF0ai8BACJFQQhqIkZBA3ZB/v8AcWovAQAiR0H//wNGDQAgQCAjIDn9GwFBAXRqLwEAIkhBCGoiSUEEdiAFbEEBdGogIyA6/RsBQQF0ai8BACJKQQhqIktBA3ZB/v8AcWovAQAiTEH//wNGDQAgQCAjIDn9GwJBAXRqLwEAIk1BCGoiTkEEdiAFbEEBdGogIyA6/RsCQQF0ai8BACJPQQhqIlBBA3ZB/v8AcWovAQAiUUH//wNGDQAgQCAjIDn9GwNBAXRqLwEAIlJBCGoiU0EEdiAFbEEBdGogIyA6/RsDQQF0ai8BACJUQQhqIlVBA3ZB/v8AcWovAQAiVkH//wNGDQACQCAiIFZBAnRqICIgUUECdGogIiBMQQJ0aiAiIEdBAnQiV2r9XAIA/VYCAAH9VgIAAv1WAgADIgP9owENACAD/VMNASBBIDQgMCAKayIvQXxxaigCADYCACBBIDQgL0EBakF8cWooAgA2AgQgQSA0IC9BAmpBfHFqKAIANgIIIEEgNCAvQQNqQXxxaigCADYCDAwEC0EAIVgCQAJAICdFDQAgBSFADAELIAUhQAJAIA79DM3MDD/NzAw/zcwMP83MDD/9Rv2kAQ4QAAICAgICAgICAgICAgICAQILQQIhWAJAAkAgDv0McT2KPnE9ij5xPYo+cT2KPv1D/aQBDhAAAwMDAwMDAwMDAwMDAwMBAwtBASFYCyAFIFh2IkBBBHRBb2oiL0EASA0CQQAgUyBYdiI4QXhqIkMgLyBDIC9JGyA4QQhJGyFSQQAgVSBYdiI4QXhqIkMgLyBDIC9JGyA4QQhJGyFUQQAgTiBYdiI4QXhqIkMgLyBDIC9JGyA4QQhJGyFNQQAgUCBYdiI4QXhqIkMgLyBDIC9JGyA4QQhJGyFPQQAgSSBYdiI4QXhqIkMgLyBDIC9JGyA4QQhJGyFIQQAgSyBYdiI4QXhqIkMgLyBDIC9JGyA4QQhJGyFKQQAgRCBYdiI4QXhqIkMgLyBDIC9JGyA4QQhJGyFDQQAgRiBYdiI4QXhqIkUgLyBFIC9JGyA4QQhJGyFFCyAD/QwAAAD/AAAA/wAAAP8AAAD/Ij39UCEOIAP9TUEY/a0BIgP9UyE4AkACQCAIIFhBGGxqIEJqKAIAIi8gSEEEdiBAbEECdGogSkECdkH8////A3FqIkQgQEECdCJCaiBE/V0AAP1XAAABIjkgLyBDQQR2IEBsQQJ0aiBFQQJ2Qfz///8DcWoiRCBCaiBE/V0AAP1XAAABIjr9UCAvIE1BBHYgQGxBAnRqIE9BAnZB/P///wNxaiJEIEJqIET9XQAA/VcAAAEiO/1QIC8gUkEEdiBAbEECdGogVEECdkH8////A3FqIi8gQmogL/1dAAD9VwAAASI8/VD9Uw0AIDhFDQEgDv2KASE7IA79iQEhDgwEC/0MAAEAAQABAAEAAQABAAEAASI+IE9BD3FBBHT9AASgoICAACA7/YoBIDv9iQEiO/2RASBNQQ9x/RD9lQEgO0EE/YsB/Y4B/ZUBIjsgVEEPcUEEdP0ABKCggIAAIDz9igEgPP2JASI8/ZEBIFJBD3H9EP2VASA8QQT9iwH9jgH9lQEiPP0NCAkKCwwNDg8YGRobHB0eHyA7IDz9DQABAgMEBQYHEBESExQVFhf9jgFBCP2NASI7IAP9DQYHBgcGBwYHDg8ODw4PDg8iPCA8QQf9jQH9jgH9kQEgDv2KAf2VAUEI/Y0BIDv9jgH9DP8A/wD/AP8A/wD/AP8A/wAiPP2XASE7ID4gRUEPcUEEdP0ABKCggIAAIDr9igEgOv2JASI6/ZEBIENBD3H9EP2VASA6QQT9iwH9jgH9lQEiOiBKQQ9xQQR0/QAEoKCAgAAgOf2KASA5/YkBIjn9kQEgSEEPcf0Q/ZUBIDlBBP2LAf2OAf2VASI5/Q0ICQoLDA0ODxgZGhscHR4fIDogOf0NAAECAwQFBgcQERITFBUWF/2OAUEI/Y0BIjkgA/0NBgcGBwYHBgcODw4PDg8ODyI6IDpBB/2NAf2OAf2RASAO/YkB/ZUBQQj9jQEgOf2OASA8/ZcBIQ4gOA0DIA4gO/1mID39UCEOCyBBIA79CwAADAMLIC9BBCAvQQRIGyFDAkAgMSAwRg0AIAsgMGohUiAXIDBBAnRqIUBBACFBIAEhLyABQRBqIUcgAUEgaiFCA0ACQAJAAkACQCAJIC8oAgBBAnQiUWooAgAiTEUNACBMICMgQigCAEEBdGovAQAiSEEIaiJUQQR2IAVsQQF0aiAjIEcoAgBBAXRqLwEAIkpBCGoiTEEDdkH+/wBxai8BACJFQf//A0YNACAiIEVBAnRqKAIAIlZFDQBBACFPAkAgJ0UNACAFIU0MAwsgBSFNIDgqAgAiWUPNzAw/XUUNAiAFQQJBASBZQ3E9ij5dGyJPdiJNQQR0QW9qIkpBf0wNAUEAIFQgT3YiSEF4aiJUIEogVCBKSRsgSEEISRshSEEAIEwgT3YiTEF4aiJUIEogVCBKSRsgTEEISRshSgwCCyA0IFIgQWpBfHFqKAIAIUwMAgsgAUEwakGwooCAABCCgICAAAALIFZBgICAeHIhTCBWQX9zQRh2IVYCQCAIIE9BGGxqIFFqKAIAIEhBBHYgTWxBAnRqIEpBAnZB/P///wNxaiJRIE1BAnRqIFH9XQAA/VcAAAEiA/1TRQ0A/QwAAQABAAEAAQABAAEAAQABIEpBD3FBBHT9AASgoICAACAD/YoBIAP9iQEiA/2RASBIQQ9x/RD9lQEgA0EE/YsB/Y4B/ZUBIgMgAyAD/Q0ICQoLDA0ODwgJCgsMDQ4P/Y4BQQj9jQEiAyAD/Q0GBwYHBgcGBw4PDg8ODw4PIg4gDkEH/Y0B/Y4B/ZEBIEz9Ef2JAf2VAUEI/Y0BIAP9jgEiAyAD/Wb9GwBBgICAeHIhTAsgVkUNACAAIEwgRSAwIEFqIDIgVhCAgICAACFMCyBAIEw2AgAgQEEEaiFAIDhBBGohOCBCQQRqIUIgR0EEaiFHIC9BBGohLyBDIEFBAWoiQUcNAAsLIEMgLWohLSBDIDBqITAMAwsgAUEwakGgooCAABCCgICAAAALAkACQAJAIEcgTEcNACBHIFFGDQELIAP9FgAhLwwBCyAD/RYAIS8gRyBWRw0AIC9BAnENAAJAICEgV2oqAgAiWSA1lCAfIFdqKgIAkkMAAAA/kiBZQ2Zm5j9gIFlDZmZmQGBqIkBBF3RBgICA/ANzviJalEMAAAC/kiJbQwAAAD9gRQ0AIFsgICBAdUF+arIiXF9FDQAgWv0TIFn9EyA3/eYBIB4gV2r9CQIA/eQB/QwAAAA/AAAAPwAAAD8AAAA/Ijn95AH95gH9DAAAAL8AAAC/AAAAvwAAAL/95AEiAyBc/RP9RSADIDn9Rv1O/aQBIkdFDQAgByBAQQJ0aigCACAcIFdqKAIAIEB1IFv8ACI4aiAdIEB1IkJsQQJ0aiFMIBsgV2ooAgAgQHUhQCAD/QwAAIBBAACAQQAAgEEAAIBB/eYB/fgBIT79DAAAAAAAAAAAAAAAAAAAAAAiAyE5AkAgR0EBcUUNACBMIEBBAnRqID79GwBBBHVBAnRqIlEgQkECdGogUf1dAAD9VwAAASE5CyADIToCQCBHQQJxRQ0AIEwgQEECdGogPv0bAUEEdUECdGoiUSBCQQJ0aiBR/V0AAP1XAAABIToLIAMhPAJAIEdBBHFFDQAgTCBAQQJ0aiA+/RsCQQR1QQJ0aiJRIEJBAnRqIFH9XQAA/VcAAAEhPAsCQCBHQQhxRQ0AIEwgQEECdGogPv0bA0EEdUECdGoiQCBCQQJ0aiBA/V0AAP1XAAABIQMLIDogOf1QIDz9UCAD/VD9U0UNAP0MAAEAAQABAAEAAQABAAEAASI3ID79DA8AAAAPAAAADwAAAA8AAAD9TiI+/RsCQQR0/QAEoKCAgAAgPP2KASA8/YkBIj/9kQEgWyA4spNDAACAQZT8AP0QIjz9lQEgP0EE/YsB/Y4B/ZUBIj8gPv0bA0EEdP0ABKCggIAAIAP9igEgA/2JASID/ZEBIDz9lQEgA0EE/YsB/Y4B/ZUBIgP9DQgJCgsMDQ4PGBkaGxwdHh8gPyAD/Q0AAQIDBAUGBxAREhMUFRYX/Y4BQQj9jQEiA/0MhQCFAIUAhQCFAIUAhQCFACI//ZUBQQj9jQEgAyAvQQRxIi8bIgMgA/0NBgcGBwYHBgcODw4PDg8ODyJdIF1BB/2NAf2OAf2RASA7/ZUBQQj9jQEgA/2OASE7IDcgPv0bAEEEdP0ABKCggIAAIDn9igEgOf2JASID/ZEBIDz9lQEgA0EE/YsB/Y4B/ZUBIgMgPv0bAUEEdP0ABKCggIAAIDr9igEgOv2JASI5/ZEBIDz9lQEgOUEE/YsB/Y4B/ZUBIjn9DQgJCgsMDQ4PGBkaGxwdHh8gAyA5/Q0AAQIDBAUGBxAREhMUFRYX/Y4BQQj9jQEiAyA//ZUBQQj9jQEgAyAvGyIDIAP9DQYHBgcGBwYHDg8ODw4PDg8iOSA5QQf9jQH9jgH9kQEgDv2VAUEI/Y0BIAP9jgEhDgsgQSAO/QwAAAAAAAAAAAAAAAAAAAAAIgP9mAH9DP8A/wD/AP8A/wD/AP8A/wAiDv2WASA7IAP9mAEgDv2WAf1mID39UP0LAAAMAQsgQSAO/Qz/AP8A/wD/AP8A/wD/AP8AIjn9TiA7IDn9Tv1mID39UCIO/QsAACAD/RYEIUACQCAvQf8BcUUNACBBIAAgDv0bACBHIDAgMiAvEICAgIAANgIACyAD/RYIIS8CQCBAQf8BcUUNACBBIAAgDv0bASBMIDBBAWogMiBAEICAgIAANgIECyAD/RYMIUACQCAvQf8BcUUNACBBIAAgDv0bAiBRIDBBAmogMiAvEICAgIAANgIICyBAQf8BcUUNACBBIAAgDv0bAyBWIDBBA2ogMiBAEICAgIAANgIMCyAtQQRqIS0gMEEEaiEwCyAwIDFIDQALCyAXIA1qIRcgLkEBaiIuIAJHDQALCyABQcAAaiSAgICAAAsDAAALqxAHDHsGfwV7CH8Bfgl7AX4CQCAIRQ0AIAlBAXa4/RQhEyAJQX9q/REhFCAJ/REhFSAS/RQhFiAP/RQhFyAM/RQhGCAR/RQhGSAO/RQhGiAL/RQhGyAQ/RQhHCAN/RQhHSAK/RQhHkEAIR8DQAJAIAEgH0EDdGoiCSgCACIgIAkoAgQiIU8NACACICBBAnRqISIgACAgIB9qQQxsaiEJA0BBACEjQQAhJAJAIAYgBCATIBMgHCAJ/QAAACIlIAlBEGr9XQAAIib9DQgJCgsUFRYXAAECAwABAgP9XyIn/fIBIB4gJSAT/Q0AAQIDDA0ODwABAgMAAQID/V8iKP3yASAdICUgJv0NBAUGBxAREhMAAQIDAAECA/1fIiX98gH98AH98AEiJiATIBYgJ/3yASAYICj98gEgFyAl/fIB/fAB/fABIin97AEgJv3sASAZICf98gEgGyAo/fIBIBogJf3yAf3wAf3wASIn/ewB/fAB/fAB/fMBIij98gEiJf3sAf3xASIm/e0BICYgJyAo/fIBIif9DAAAAAAAAAAAAAAAAAAAAAAiKP1J/VIgJyApICj9SSIm/VL98AH9/QEgFP23ASAV/bUBIBMgEyAn/ewB/fEBIif97QEgJyAlICj9Sf1SICUgJv1S/fAB/f0BIBT9twH9rgEiJf0bAEEBdGovAQAiKk0NACAFICpBAnRqKAIAISQLAkAgBiAEICX9GwFBAXRqLwEAIipNDQAgBSAqQQJ0aigCACEjCyAiICQ2AgACQCAgQQFqICFPDQAgIkEEaiAjNgIACyAJQRhqIQkgIkEIaiEiICBBAmoiICAhSQ0ACwsgH0EBaiIfIAhHDQALIAdBDGwhKyACIAdBAnQiCWshLCACIAlqIS1BACEuA0AgLiIvQQFqIS4CQCABIC9BA3RqIgkoAgQiIiAJKAIAIglNDQAgCUECdCEjICIgCWsiMEF/aiExIAAgCSAvakEMbGohCUEAISIgLCEqIC0hHyACISAgAyEkA0AgICAjaiIHKAIAISECQAJAAkAgIkUNACAhIAdBfGooAgBHDQELAkAgMSAiRg0AICEgB0EEaigCAEcNAQsCQCAvRQ0AICEgKiAjaigCAEcNAQsCQCAuIAhGDQAgISAfICNqKAIARw0BCyAkICNqICE2AgAMAQtCACEyAkAgBiAEIBMgEyAeIAkqAgC7IhL9FCIpIAlBDGoqAgC7IBKhRAAAAAAAAMA/ov0UIjP9DAAAAAAAAPC/AAAAAAAACEAiJf3yAf3wASAJICtqIiFBDGoqAgC7IBKhRAAAAAAAAMA/ov0UIjT9DAAAAAAAAAjAAAAAAAAA8L8iJ/3yAf3wASIo/fIBIB0gCUEEaioCALsiEv0UIjUgCUEQaioCALsgEqFEAAAAAAAAwD+i/RQiNiAl/fIB/fABICFBEGoqAgC7IBKhRAAAAAAAAMA/ov0UIjcgJ/3yAf3wASIm/fIB/fABIBwgCUEIaioCALsiEv0UIjggCUEUaioCALsgEqFEAAAAAAAAwD+i/RQiOSAl/fIB/fABICFBFGoqAgC7IBKhRAAAAAAAAMA/ov0UIjogJ/3yAf3wASIl/fIB/fABIicgEyAYICj98gEgFyAm/fIB/fABIBYgJf3yAf3wASI7/ewBICf97AEgGyAo/fIBIBogJv3yAf3wASAZICX98gH98AEiJf3sAf3wAf3wAf3zASIo/fIBIif97AH98QEiJv3tASAmICUgKP3yASIo/QwAAAAAAAAAAAAAAAAAAAAAIiX9Sf1SICggOyAl/UkiJv1S/fAB/f0BIBT9twEgFf21ASATIBMgKP3sAf3xASIo/e0BICggJyAl/Un9UiAnICb9Uv3wAf39ASAU/bcB/a4BIif9GwBBAXRqLwEAIiFNDQAgBSAhQQJ0ajUCACEyCwJAIAYgBCAn/RsBQQF0ai8BACIhTQ0AIAUgIUECdGo1AgBCIIYgMoQhMgtCACE8AkAgBiAEIBMgEyAeICkgM/0MAAAAAAAA8D8AAAAAAAAIwCIn/fIB/fABIDT9DAAAAAAAAAhAAAAAAAAA8D8iKP3yAf3wASIm/fIBIB0gNSA2ICf98gH98AEgNyAo/fIB/fABIin98gH98AEgHCA4IDkgJ/3yAf3wASA6ICj98gH98AEiJ/3yAf3wASIoIBMgGCAm/fIBIBcgKf3yAf3wASAWICf98gH98AEiM/3sASAo/ewBIBsgJv3yASAaICn98gH98AEgGSAn/fIB/fABIij97AH98AH98AH98wEiJv3yASIn/ewB/fEBIin97QEgKSAoICb98gEiKCAl/Un9UiAoIDMgJf1JIib9Uv3wAf39ASAU/bcBIBX9tQEgEyATICj97AH98QEiKP3tASAoICcgJf1J/VIgJyAm/VL98AH9/QEgFP23Af2uASIl/RsAQQF0ai8BACIhTQ0AIAUgIUECdGo1AgAhPAsCQCAGIAQgJf0bAUEBdGovAQAiIU0NACAFICFBAnRqNQIAQiCGIDyEITwLICQgI2ogMqciIUH/gfwHcSAyQiCIp0H/gfwHcWogPKciB0H/gfwHcWogPEIgiKdB/4H8B3FqQYKACGpBAnZB/4H8B3EgIUEIdkH/AXEgMkIoiKdB/wFxaiAHQQh2Qf8BcWogPEIoiKdB/wFxakEGdEGAAWpBgP4PcXJBgICAeHI2AgALICpBBGohKiAfQQRqIR8gIEEEaiEgIAlBDGohCSAkQQRqISQgMCAiQQFqIiJHDQALCyAuIAhHDQALCwsLyAIBAEGAIAvAAnRvb2xzL2dsb2JlX2ZpbGwucnMAAAAAAAAAAAAAAAAAEAAQABAAEAAAAAAAAAAAAA8ADwAPAA8AAQABAAEAAQAOAA4ADgAOAAIAAgACAAIADQANAA0ADQADAAMAAwADAAwADAAMAAwABAAEAAQABAALAAsACwALAAUABQAFAAUACgAKAAoACgAGAAYABgAGAAkACQAJAAkABwAHAAcABwAIAAgACAAIAAgACAAIAAgABwAHAAcABwAJAAkACQAJAAYABgAGAAYACgAKAAoACgAFAAUABQAFAAsACwALAAsABAAEAAQABAAMAAwADAAMAAMAAwADAAMADQANAA0ADQACAAIAAgACAA4ADgAOAA4AAQABAAEAAQAPAA8ADwAPAAAQAAATAAAAAQEAADAAAAAAEAAAEwAAAAICAAAyAAAA";
// Arrays by the name they have on an object, `make(object, name, ...)`, in the
// fill's memory where there is one. That grows for a large window or a close
// look, and cannot shrink: once three quarters of it are empty what is left moves
// to a new one. Either way arrays move only as one is made, and a view that was
// kept from before is stale: they are read off their objects.
const PLANET_SOFT_SPARE = 1 << 25;
function planetSoftRoom() {
  let parts = [], module = null, fill = null, mini = null, memory = null, base = 0;
  const open = () => { let start; ({fill, mini, memory, __heap_base:start} = new WebAssembly.Instance(module, {}).exports); base = start.value + 15 & ~15; };
  const look = part => part.owner[part.name] = new part.Type(memory.buffer, part.at, part.length);
  const grown = end => end > memory.buffer.byteLength && memory.grow(end - memory.buffer.byteLength + 65535 >> 16) > 0;
  const move = () => {
    const from = memory.buffer; open(); let at = base;
    grown(parts.reduce((end, part) => end + part.bytes, base));
    for (const part of parts) {
      const bytes = part.length * part.Type.BYTES_PER_ELEMENT;
      new Uint8Array(memory.buffer, at, bytes).set(new Uint8Array(from, part.at, bytes));
      part.at = at; at += part.bytes; look(part);
    }
  };
  try { module = new WebAssembly.Module(Uint8Array.from(atob(PLANET_SOFT_FILL), code => code.charCodeAt(0))); open(); } catch (_) { fill = null; }
  const room = {
    get fill() { return fill; },
    get mini() { return fill && mini; },
    drop(owner, name) { parts = parts.filter(part => part.owner !== owner || name !== undefined && part.name !== name); },
    make(owner, name, Type, length) {
      room.drop(owner, name);
      // The first gap it fits, and sixteen bytes that four pixels at a time may read past its end.
      const bytes = length * Type.BYTES_PER_ELEMENT + 31 & ~15; let at = base, next = 0;
      try {
        if (fill && memory.buffer.byteLength > 4 * parts.reduce((all, part) => all + part.bytes, bytes) + PLANET_SOFT_SPARE) move();
        at = base;
        while (next < parts.length && parts[next].at - at < bytes) { at = parts[next].at + parts[next].bytes; next++; }
        if (fill && grown(at + bytes)) parts.forEach(look);
      } catch (_) { fill = null; }   // Out of memory: what there is stays where it is, and JavaScript reads it there.
      if (!fill) return owner[name] = new Type(length);
      const part = {owner, name, Type, length, at, bytes};
      parts.splice(next, 0, part);
      return look(part).fill(0);
    },
  };
  room.make(room, "frame", Int32Array, 64);
  return room;
}
function planetSoftGl() {
  const bound = {}, skip = {x:0, y:0}, none = () => {}, room = planetSoftRoom();
  const made = (width, height) => {
    const face = {width, height, inks:[]};
    for (let level = 0; level < 3; level++) room.make(face.inks, level, Uint32Array, (width >> level) * (height >> level));
    return face;
  };
  // For an 8-bit channel times alpha, round the product divided by 255 by
  // adding 128, adding the high byte of that sum, then taking the high byte.
  // Even 255 * 255 + 128 + 254 fits in 16 bits, so red cannot carry into blue.
  function premultiplied(c, a) {
    const rb = Math.imul(c & 0xff00ff, a) + 0x800080, g = Math.imul(c >>> 8 & 255, a) + 128;
    return (a << 24 | (rb + (rb >>> 8 & 0xff00ff)) >>> 8 & 0xff00ff | g + (g >>> 8) & 0xff00) >>> 0;
  }
  // A canvas's pixels, their colour multiplied by how opaque they are.
  const put = (to, x, y, width, height, canvas) => {
    const from = new Uint32Array(canvas.getContext("2d").getImageData(skip.x, skip.y, width, height).data.buffer), [ink] = to.inks;
    for (let row = 0, at = 0; row < height; row++) {
      let into = (y + row) * to.width + x;
      for (const end = at + width; at < end; at++, into++) {
        const c = from[at], a = c >>> 24;
        ink[into] = a === 255 ? c : !a ? 0 : premultiplied(c, a);
      }
    }
    // And the same at half and at a quarter of the size, for the globe's edge.
    for (let level = 1; level < 3; level++) {
      const fine = to.inks[level - 1], small = to.inks[level], wide = to.width >> level - 1, less = to.width >> level;
      const right = Math.min(less, x + width - 1 + (1 << level) >> level), bottom = Math.min(to.height >> level, y + height - 1 + (1 << level) >> level);
      for (let row = y >> level; row < bottom; row++)
        for (let column = x >> level; column < right; column++) {
          const at = 2 * (row * wide + column), a = fine[at], b = fine[at + 1], c = fine[at + wide], d = fine[at + wide + 1];
          small[row * less + column] = (((a >>> 8 & 0xff00ff) + (b >>> 8 & 0xff00ff) + (c >>> 8 & 0xff00ff) + (d >>> 8 & 0xff00ff) >>> 2 & 0xff00ff) << 8 |
            (a & 0xff00ff) + (b & 0xff00ff) + (c & 0xff00ff) + (d & 0xff00ff) >>> 2 & 0xff00ff) >>> 0;
        }
    }
  };
  const gl = {
    TEXTURE_2D:1, TEXTURE_CUBE_MAP:2, ARRAY_BUFFER:3, UNPACK_SKIP_PIXELS:4, UNPACK_SKIP_ROWS:5, TEXTURE_CUBE_MAP_POSITIVE_X:16,
    room, createTexture:() => ({faces:[]}),
    deleteTexture:texture => { if (!texture) return; for (const face of texture.faces) if (face) room.drop(face.inks); texture.faces = []; },
    bindTexture(target, texture) { bound[target] = texture; },
    pixelStorei(name, value) { if (name === gl.UNPACK_SKIP_PIXELS) skip.x = value; else if (name === gl.UNPACK_SKIP_ROWS) skip.y = value; },
    texImage2D(target, level, format, ...rest) {
      const canvas = rest.length === 3 ? rest[2] : null, width = canvas ? canvas.width : rest[0], height = canvas ? canvas.height : rest[1];
      const {faces} = bound[target < 16 ? target : gl.TEXTURE_CUBE_MAP], at = target < 16 ? 0 : target - 16;
      if (faces[at]) room.drop(faces[at].inks);
      const face = faces[at] = made(width, height);
      if (canvas) put(face, 0, 0, width, height, canvas);
    },
    texSubImage2D(target, level, x, y, ...rest) {
      const canvas = rest.at(-1), sized = rest.length === 5, face = target < 16 ? bound[target].faces[0] : bound[gl.TEXTURE_CUBE_MAP].faces[target - 16];
      put(face, x, y, sized ? rest[0] : canvas.width, sized ? rest[1] : canvas.height, canvas);
    },
    createBuffer:() => ({data:null}), bindBuffer(target, buffer) { bound[target] = buffer; }, bufferData(target, data) { bound[target].data = data; },
    bufferSubData:none, texParameteri:none, texParameterf:none, generateMipmap:none, getExtension:() => null,
  };
  return gl;
}
function planetSoftGpu() {
  const gl = planetSoftGl(), lines = planetGpuMapTexture(gl, gl.TEXTURE_CUBE_MAP), marks = planetGpuMapTexture(gl, gl.TEXTURE_2D);
  for (let face = 0; face < 6; face++) gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  return {soft:true, canvas:null, gl, width:0, height:0, maxWidth:Infinity, maxHeight:Infinity, lost:false, overlay:null,
          map:planetGpuMapHolds({soft:{ids:[], size:0, planet:null, stage:null, room:gl.room}, lines, marks, staticBuffer:gl.createBuffer(), dynamicBuffer:gl.createBuffer(),
                                 maxTexture:2048, maxCube:PLANET_SOFT_FACE_MAX, maxClose:0})};
}
const PLANET_SOFT_NO_IDS = new Uint16Array(0);
// Which tile each texel of a face is, filled a row at a time from the outlines
// the ink is painted along.
function planetSoftFaceIds(map, bake, face) {
  const size = bake.faceSize, ids = new Uint16Array(size * size).fill(PLANET_SOFT_NOBODY), k = 2 * size / (Math.PI * bake.radius);
  for (const {index, points, box} of planetGpuMapFaceGeometry(map, bake, face).entries) {
    const first = Math.max(0, Math.ceil(box[1] * k + size / 2 - .5)), last = Math.min(size - 1, Math.ceil(box[3] * k + size / 2 - .5) - 1);
    for (let row = first; row <= last; row++) {
      const y = (row + .5 - size / 2) / k;
      let from = Infinity, to = -Infinity;
      for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
        const a = points[j], b = points[i];
        if ((a.y <= y) === (b.y <= y)) continue;
        const x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
        if (x < from) from = x; if (x > to) to = x;
      }
      if (!(from <= to)) continue;
      const x0 = Math.max(0, Math.ceil(from * k + size / 2 - .5)), x1 = Math.min(size, Math.ceil(to * k + size / 2 - .5));
      if (x1 > x0) ids.fill(index, row * size + x0, row * size + x1);
    }
  }
  return ids;
}
// The texel a coordinate of a face is in, in sixteenths: 4/pi of its arctangent,
// looked up.
function planetSoftColumn(size) {
  return Uint16Array.from({length:2 * PLANET_SOFT_STEPS + 2}, (_, step) =>
    16 * Math.max(0, Math.min(size - 1.05, (Math.atan((step + .5) / PLANET_SOFT_STEPS - 1) * 4 / Math.PI + 1) * size / 2 - .5)));
}
// Where the globe's pixels are, and how far each stands toward the viewer: the
// same for as long as the globe turns in one place. On a chart a pixel's
// distance from the middle is an angle.
function planetSoftStage(gpu, frame) {
  const {soft} = gpu.map, {room} = soft, held = soft.stage, {width, height} = gpu, chart = frame.sheet != null;
  if (held && held.width === width && held.height === height && held.dpr === DPR && held.radius === frame.radius &&
      held.centerX === frame.centerX && held.centerY === frame.centerY && held.sheet === frame.sheet) return held;
  const R = frame.radius * DPR, X = frame.centerX * DPR, Y = frame.centerY * DPR;
  const reach = chart ? Math.acos(Math.max(-1, frame.sheet)) * R : R + .5;
  const top = Math.max(0, Math.floor(Y - reach)), bottom = Math.min(height, Math.ceil(Y + reach)), rows = Math.max(0, bottom - top);
  if (held) room.drop(held);
  const stage = {}, start = new Int32Array(rows + 1), sized = !(soft.out && held && held.width === width && held.height === height);
  room.make(stage, "from", Int32Array, rows); room.make(stage, "to", Int32Array, rows);
  if (sized) room.make(soft, "out", Uint32Array, width * height);
  let {from, to} = stage;
  for (let row = 0; row < rows; row++) {
    const v = top + row + .5 - Y, half = Math.sqrt(Math.max(0, reach * reach - v * v));
    from[row] = Math.min(width, Math.max(0, Math.ceil(X - half - .5))); to[row] = Math.max(from[row], Math.min(width, Math.ceil(X + half - .5)));
    start[row + 1] = start[row] + to[row] - from[row];
  }
  const count = start[rows], rim = [];
  stage.spread = null; room.make(stage, "toward", Float32Array, count); if (chart) room.make(stage, "spread", Float32Array, count);
  const {toward, spread} = stage; ({from, to} = stage);
  for (let row = 0, at = 0; row < rows; row++) {
    const v = (top + row + .5 - Y) / R;
    for (let x = from[row]; x < to[row]; x++, at++) {
      const h = (x + .5 - X) / R, away = h * h + v * v;
      if (chart) { const angle = Math.sqrt(away); toward[at] = Math.cos(angle); spread[at] = angle > 1e-5 ? Math.sin(angle) / angle : 1; continue; }
      toward[at] = away < 1 ? Math.sqrt(1 - away) : 0;
      if (away > (1 - .5 / R) ** 2) rim.push((top + row) * width + x, Math.round(256 * Math.max(0, Math.min(1, R - Math.sqrt(away) * R + .5))));
    }
  }
  let left = width, right = 0;
  for (let row = 0; row < rows; row++) if (to[row] > from[row]) { left = Math.min(left, from[row]); right = Math.max(right, to[row]); }
  return soft.stage = Object.assign(stage, {width, height, dpr:DPR, radius:frame.radius, centerX:frame.centerX, centerY:frame.centerY, sheet:frame.sheet, R, X, Y,
    top, rows, rim, left, right, ocean:null, ink:null, fresh:true});
}
// The bare sphere under tiles nobody has seen: the canvas's own gradient, one
// look for every four pixels each way.
function planetSoftOcean(stage, frame, room) {
  if (stage.ocean?.spectator === frame.spectator) return stage.ink;
  const canvas = document.createElement("canvas"), g = canvas.getContext("2d", {willReadFrequently:true});
  const wide = Math.max(1, stage.right - stage.left + 3 >> 2), tall = Math.max(1, stage.rows + 3 >> 2);
  const r = frame.sheet != null ? planetStageReach(frame.centerX, frame.centerY) * DPR : stage.R, x = stage.X - stage.left, y = stage.Y - stage.top;
  canvas.width = wide; canvas.height = tall; g.scale(.25, .25);
  const wash = g.createRadialGradient(x - r * .32, y - r * .36, r * .05, x, y, r);
  (frame.spectator ? ["#46679f", "#14315e", "#091a3a", "#020714"] : PARCH_SPHERE).forEach((stop, index) => wash.addColorStop([0, .52, .88, 1][index], stop));
  g.fillStyle = wash; g.fillRect(0, 0, 4 * wide, 4 * tall);
  stage.ocean = {spectator:frame.spectator}; room.make(stage, "ink", Uint32Array, wide * tall).set(new Uint32Array(g.getImageData(0, 0, wide, tall).data.buffer));
  return stage.ink;
}
// What the vertex shader works out for a tile: its colour as it is lit, the
// tint a lens lays over it, and where in the sheet its mark is from.
// Zero means unseen. The globe is opaque everywhere else, so clearing
// bits in the alpha byte carries the mark (1), tint (2) and dimming (4)
// with the colour. Both fills restore the byte before painting.
function planetSoftCells(map, frame, marks) {
  const count = map.cells.length, soft = map.soft;
  if (soft.colour?.length !== count) for (const [name, Type] of [["colour", Uint32Array], ["tint", Uint32Array], ["tinted", Int32Array], ["markX", Float32Array],
    ["markY", Float32Array], ["markStep", Float32Array], ["slotX", Int32Array], ["slotY", Int32Array]]) soft.room.make(soft, name, Type, count);
  const {colour, tint, tinted, markX, markY, markStep, slotX, slotY} = soft, at = map.staticBuffer.data, ground = map.instances.data;
  const {basis:{out, right, up}, radius, centerX, centerY} = frame, chart = frame.sheet != null, behind = frame.sheet ?? -.03;
  const slot = marks ? marks.slot : 0, texels = marks ? slot / (2 * PLANET_GPU_MAP_MARK_HALF) : 0, ringX = new Float64Array(6), ringY = new Float64Array(6);
  const reachX = MAPW + 80, reachY = MAPH + 80, byte = value => value >= 1 ? 255 : value * 255 + .5 | 0;
  for (let cell = 0; cell < count; cell++) {
    const s = cell * 21, d = cell * 8, x = at[s], y = at[s + 1], z = at[s + 2], facing = x * out[0] + y * out[1] + z * out[2];
    if (ground[d + 3] < -.5 || facing <= behind) { colour[cell] = 0; continue; }
    const light = ground[d + 3] > .5 ? chart ? 1 : .70 + .34 * Math.max(0, facing) : .30;
    colour[cell] = (255 << 24 | byte(ground[d + 2] * light) << 16 | byte(ground[d + 1] * light) << 8 | byte(ground[d] * light)) >>> 0;
    const lens = ground[d + 7];
    if (lens > 0) {
      const rgb = ground[d + 6];
      tint[cell] = (255 << 24 | (rgb & 255) << 16 | (rgb >>> 8 & 255) << 8 | rgb >>> 16 & 255) >>> 0; tinted[cell] = Math.round(lens * 256); colour[cell] &= ~(2 << 24);
    }
    if (!slot || ground[d + 4] < 0) continue;
    const across = x * right[0] + y * right[1] + z * right[2], along = -(x * up[0] + y * up[1] + z * up[2]), stretch = planetGpuSpread(chart, across, along, facing);
    const px = across * stretch, py = along * stretch, screenX = centerX + px * radius, screenY = centerY + py * radius;
    if (screenX < -80 || screenY < -80 || screenX > reachX || screenY > reachY) continue;
    for (let k = 0; k < 6; k++) {
      const c = s + 3 + 3 * k, a = at[c], b = at[c + 1], e = at[c + 2], f = a * out[0] + b * out[1] + e * out[2];
      let qx = a * right[0] + b * right[1] + e * right[2], qy = -(a * up[0] + b * up[1] + e * up[2]);
      const grow = chart ? planetGpuSpread(true, qx, qy, f) : f < 0 ? 1 / Math.max(1e-9, Math.hypot(qx, qy)) : 1;
      ringX[k] = qx * grow; ringY[k] = qy * grow;
    }
    let inradius = Infinity;
    for (let k = 0; k < 6; k++) {
      const next = (k + 1) % 6, ex = ringX[next] - ringX[k], ey = ringY[next] - ringY[k], span = Math.sqrt(ex * ex + ey * ey);
      if (span * radius >= 1e-6) inradius = Math.min(inradius, Math.abs((ringX[k] - px) * ey - (ringY[k] - py) * ex) / span);
    }
    inradius *= radius;
    if (!(inradius >= 2 && inradius < 1e8)) continue;
    const step = texels * PLANET_STRATEGIC_INRADIUS / inradius;
    slotX[cell] = ground[d + 4]; slotY[cell] = ground[d + 5]; markStep[cell] = step / DPR;
    markX[cell] = .5 * slot + (.5 / DPR - screenX) * step - .5; markY[cell] = .5 * slot + (.5 / DPR - screenY) * step - .5;
    colour[cell] &= ~((ground[d + 3] > .5 ? 1 : 5) << 24);
  }
}
// The fragment shader, a pixel at a time. Colours are multiplied two channels
// at a time, in 256ths.
function planetSoftFill(stage, ocean, basis, size, faces, ids, soft, slot, sheet) {
  const {width, top, rows, from, to, toward, spread, R, X, Y, left, right} = stage, {out} = soft, oceans = right - left + 3 >> 2, {colour, tint, tinted, markX, markY, markStep, slotX, slotY} = soft;
  const [ox, oy, oz] = basis.out, [rx, ry, rz] = basis.right, [ux, uy, uz] = basis.up, steps = PLANET_SOFT_STEPS;
  const column = soft.column, inks = [0, 1, 2].map(level => faces.map(face => face.inks[level])), slots = [0, 1, 2].map(level => (slot >> level) - 2);
  let at = 0;
  for (let row = 0; row < rows; row++) {
    const y = top + row, v = (Y - y - .5) / R;
    for (let x = from[row], end = to[row], pixel = y * width + x; x < end; x++, at++, pixel++) {
      const k = spread === null ? 1 : spread[at], h = (x + .5 - X) / R * k, w = v * k, z = toward[at];
      const dx = ox * z + rx * h + ux * w, dy = oy * z + ry * h + uy * w, dz = oz * z + rz * h + uz * w;
      const ax = dx < 0 ? -dx : dx, ay = dy < 0 ? -dy : dy, az = dz < 0 ? -dz : dz;
      let face = 0, s = 0, t = 0, major = 0;                // planetGpuMapFaceCoords
      if (ax >= ay && ax >= az) { major = ax; t = -dy; if (dx > 0) s = -dz; else { face = 1; s = dz; } }
      else if (ay >= az) { major = ay; s = dx; if (dy > 0) { face = 2; t = dz; } else { face = 3; t = -dz; } }
      else { major = az; t = -dy; if (dz > 0) { face = 4; s = dx; } else { face = 5; s = -dx; } }
      const scale = steps / major, a = column[s * scale + steps | 0], b = column[t * scale + steps | 0];
      const cell = ids[face][(b + 8 >> 4) * size + (a + 8 >> 4)];
      let c = colour[cell] | 0;                             // 0 for no tile, too
      if (c === 0) { out[pixel] = ocean[(row >> 2) * oceans + (x - left >> 2)]; continue; }
      const what = ~c >>> 24;
      c |= 0xff000000;
      // Toward the edge a pixel covers several texels: there it looks at fewer, larger ones.
      let level = 0, line = size, p = a, q = b;
      if (spread === null && z < .55) {
        level = z < .27 ? 2 : 1; line = size >> level;
        const last = (line << 4) - 17;
        p = (a + 8 >> level) - 8; q = (b + 8 >> level) - 8;
        p = p < 0 ? 0 : p > last ? last : p; q = q < 0 ? 0 : q > last ? last : q;
      }
      const ink = inks[level][face], first = (q >> 4) * line + (p >> 4), c0 = ink[first], c1 = ink[first + 1], c2 = ink[first + line], c3 = ink[first + line + 1];
      if ((c0 | c1 | c2 | c3) !== 0) {
        const fa = p & 15, fb = q & 15, w3 = fa * fb, w1 = (fa << 4) - w3, w2 = (fb << 4) - w3, w0 = 256 - w1 - w2 - w3;
        const rb = (Math.imul(c0 & 0xff00ff, w0) + Math.imul(c1 & 0xff00ff, w1) + Math.imul(c2 & 0xff00ff, w2) + Math.imul(c3 & 0xff00ff, w3) | 0) >>> 8 & 0xff00ff;
        const ga = (Math.imul(c0 >>> 8 & 0xff00ff, w0) + Math.imul(c1 >>> 8 & 0xff00ff, w1) + Math.imul(c2 >>> 8 & 0xff00ff, w2) + Math.imul(c3 >>> 8 & 0xff00ff, w3) | 0) >>> 8 & 0xff00ff;
        const alpha = ga >>> 16, rest = 256 - alpha - (alpha >>> 7);
        c = -16777216 | (Math.imul(c & 0xff00ff, rest) >>> 8 & 0xff00ff) + rb | (Math.imul(c >>> 8 & 255, rest) >>> 8) + (ga & 255) << 8;
      }
      if (what !== 0) {
        if ((what & 1) !== 0) {
          const step = markStep[cell], size = step < 1.8 ? 0 : step < 3.6 ? 1 : 2, small = 1 / (1 << size), most = slots[size], marks = sheet.inks[size], wide = sheet.width >> size;
          const u = (x * step + markX[cell] + .5) * small - .5, q = (y * step + markY[cell] + .5) * small - .5;
          if (u >= .5 && q >= .5 && u <= most && q <= most) {
            const iu = u | 0, iq = q | 0, place = ((slotY[cell] >> size) + iq) * wide + (slotX[cell] >> size) + iu, m0 = marks[place], m1 = marks[place + 1], m2 = marks[place + wide], m3 = marks[place + wide + 1];
            if ((m0 | m1 | m2 | m3) !== 0) {
              const fa = (u - iu) * 16 | 0, fb = (q - iq) * 16 | 0, w3 = fa * fb, w1 = (fa << 4) - w3, w2 = (fb << 4) - w3, w0 = 256 - w1 - w2 - w3;
              let rb = (Math.imul(m0 & 0xff00ff, w0) + Math.imul(m1 & 0xff00ff, w1) + Math.imul(m2 & 0xff00ff, w2) + Math.imul(m3 & 0xff00ff, w3) | 0) >>> 8 & 0xff00ff;
              let ga = (Math.imul(m0 >>> 8 & 0xff00ff, w0) + Math.imul(m1 >>> 8 & 0xff00ff, w1) + Math.imul(m2 >>> 8 & 0xff00ff, w2) + Math.imul(m3 >>> 8 & 0xff00ff, w3) | 0) >>> 8 & 0xff00ff;
              if ((what & 4) !== 0) { rb = Math.imul(rb, 133) >>> 8 & 0xff00ff; ga = Math.imul(ga, 133) >>> 8 & 0xff00ff; }   // .52: out of sight
              const alpha = ga >>> 16, rest = 256 - alpha - (alpha >>> 7);
              c = -16777216 | (Math.imul(c & 0xff00ff, rest) >>> 8 & 0xff00ff) + rb | (Math.imul(c >>> 8 & 255, rest) >>> 8) + (ga & 255) << 8;
            }
          }
        }
        if ((what & 2) !== 0) {
          const over = tint[cell], more = tinted[cell], rest = 256 - more;
          c = -16777216 | (Math.imul(c & 0xff00ff, rest) + Math.imul(over & 0xff00ff, more) | 0) >>> 8 & 0xff00ff | (Math.imul(c >>> 8 & 255, rest) + Math.imul(over >>> 8 & 255, more) >>> 8) << 8;
        }
      }
      out[pixel] = c;
    }
  }
}
// The same by tools/globe_fill.rs, or false where something it reads is not in its
// memory. The words are the fields of its `Frame`, in their order.
function planetSoftFillFast(stage, ocean, basis, size, faces, ids, soft, slot, sheet) {
  const {fill, frame:words} = soft.room, {buffer} = words; let whole = Boolean(fill);
  const at = array => { if (!array?.length) return 0; if (array.buffer !== buffer) whole = false; return array.byteOffset; };
  words.set([soft.out, stage.toward, stage.spread, ocean, stage.from, stage.to, soft.colour, soft.tint, soft.tinted, soft.markX, soft.markY, soft.markStep, soft.slotX, soft.slotY,
    ...ids, ...[0, 1, 2].flatMap(level => faces.map(face => face.inks[level])), ...[0, 1, 2].map(level => sheet?.inks[level]), soft.column].map(at));
  words.set([stage.width, stage.top, stage.rows, stage.left, stage.right - stage.left + 3 >> 2, size, slot, sheet?.width || 0], 42);
  new Float32Array(buffer, words.byteOffset, 64).set([PLANET_SOFT_STEPS, stage.R, stage.X, stage.Y, ...basis.out, ...basis.right, ...basis.up], 50);
  if (whole) fill(words.byteOffset);
  return whole;
}
function planetSoftDraw(gpu, frame) {
  const {map} = gpu, {soft, bake} = map, {room} = soft, size = bake.faceSize, stage = planetSoftStage(gpu, frame);
  if (soft.size !== size || soft.planet !== map.planet) {
    room.drop(soft.ids); Object.assign(soft, {size, planet:map.planet, ids:[]});
    const column = planetSoftColumn(size); room.make(soft, "column", Uint16Array, column.length).set(column);
  }
  for (const square of planetGpuMapSquares(size))
    if (!soft.ids[square.face] && planetGpuMapSquareShows(square, frame)) room.make(soft.ids, square.face, Uint16Array, size * size).set(planetSoftFaceIds(map, bake, square.face));
  const marks = frame.scale > PLANET_STRATEGIC_DETAIL_SCALE ? map.marks_ : null;
  planetSoftCells(map, frame, marks); planetSoftOcean(stage, frame, room);
  if (stage.fresh) soft.out.fill(0xff000000);
  // From here nothing makes room, and what is read off them now stays.
  const ids = [0, 1, 2, 3, 4, 5].map(face => soft.ids[face] || PLANET_SOFT_NO_IDS);
  const asked = [stage, stage.ink, frame.basis, size, map.lines.faces, ids, soft, marks ? marks.slot : 0, map.marks.faces[0]];
  if (!planetSoftFillFast(...asked)) planetSoftFill(...asked);
  // The globe's edge fades into the black behind it over a pixel.
  const {out} = soft, {rim, width, height} = stage;
  for (let at = 0; at < rim.length; at += 2) {
    const c = out[rim[at]], part = rim[at + 1];
    out[rim[at]] = -16777216 | Math.imul(c & 0xff00ff, part) >>> 8 & 0xff00ff | (Math.imul(c >>> 8 & 255, part) >>> 8) << 8;
  }
  if (soft.image?.data.buffer !== out.buffer || soft.image.data.byteOffset !== out.byteOffset || soft.image.width !== width || soft.image.height !== height)
    soft.image = new ImageData(new Uint8ClampedArray(out.buffer, out.byteOffset, out.byteLength), width, height);
  stage.fresh = false;
}
// ---- Zoomed in, only the squares on the stage are kept --------------------
//
// Six faces sharp enough for a close view would take gigabytes, so past
// PLANET_GPU_MAP_FACE_MAX the canvas used to ink every tile on the stage on
// every frame (docs/VIEWER_SMOOTHNESS.md, "Zoomed in, the ground stays on the
// graphics processor"). The stage holds a few dozen squares of such a face,
// however close it is. They are painted by the same painters onto one sheet,
// and the ground's shader asks a small table where on it each square is.
const PLANET_GPU_CLOSE_IDLE_MS = 8000, PLANET_GPU_CLOSE_STRETCH = 2, PLANET_GPU_CLOSE_AHEAD_PX = 160;
// The most squares a stage is given, a megabyte each. A screen of 1080 lines
// asks for 30 to 40, one of four times the pixels for 90 to 175: past this
// they are made coarser until they are no more than this.
const PLANET_GPU_CLOSE_MOST = 96, PLANET_GPU_CLOSE_MOST_LEAN = 48;
function planetGpuCloseSide(radius) {
  return Math.max(2, Math.round(radius * DPR * Math.PI / 2 * PLANET_GPU_MAP_FACE_QUALITY / PLANET_GPU_CLOSE_PITCH));
}
// Nine points of a square, as directions.
function planetGpuClosePoints(square) {
  if (square.points) return square.points;
  const {face, a, b, n} = square, points = square.points = [];
  const axes = [planetGpuMapFaceCoords(face, 1, 0, 0), planetGpuMapFaceCoords(face, 0, 1, 0), planetGpuMapFaceCoords(face, 0, 0, 1)];
  for (const down of [b, b + .5, b + 1]) for (const along of [a, a + .5, a + 1]) {
    const s = Math.tan((along / n - .5) * Math.PI / 2), t = Math.tan((down / n - .5) * Math.PI / 2), long = Math.hypot(1, s, t);
    points.push(axes.map(axis => (axis[0] + s * axis[1] + t * axis[2]) / long));
  }
  return points;
}
// ---- The chart -------------------------------------------------------------
//
// "Swap maps" lays the same ground out as a sheet: the angle from its middle
// becomes a length (`planetProject`). The graphics processor does that a corner
// at a time, and here it is for the squares and marks that are looked for on
// the stage. `frame.sheet` is null on a globe, and on a chart the cosine past
// which nothing is laid. A line painted for the middle of the sheet is drawn
// out sideways towards its rim, by an angle over its sine: where the stage goes
// far enough round for that to show, the canvas inks the chart as it did.
const PLANET_GPU_SHEET_REACH = 2.5;
// The cosine past which nothing is drawn: the horizon, or a chart's far corner.
function planetEdge(camera, scale, centerX, centerY) {
  return camera.chart ? planetChartHorizon(camera, scale, planetStageReach(centerX, centerY)) : -.03;
}
function planetGpuSpread(chart, x, y, out) {
  if (!chart) return 1;
  const away = Math.hypot(x, y);
  return away > 1e-9 ? Math.atan2(away, out) / away : 1;
}
// The furthest anything on the stage is drawn out.
function planetGpuSheetStretch(frame) {
  return frame.sheet == null ? 1 : Math.acos(frame.sheet) / Math.max(.1, Math.sqrt(1 - frame.sheet * frame.sheet));
}
// The paper of a chart seen by one empire shows between its tiles and is the
// canvas's own, so that one stays there too.
function planetGpuSheetDeclines(camera) {
  return Number.isInteger(state.view_player) || !mapProjectionsSwapped() ||
    planetStageReach(...planetStageCenter()) > camera.radius * cam.scale * PLANET_GPU_SHEET_REACH;
}
// Whether a square is on the stage, or within `margin` pixels of it.
function planetGpuCloseShows(square, frame, margin = 0) {
  const {right, up, out} = frame.basis;
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity, front = -1;
  for (const p of planetGpuClosePoints(square)) {
    let x = p[0] * right[0] + p[1] * right[1] + p[2] * right[2], y = p[0] * up[0] + p[1] * up[1] + p[2] * up[2];
    const toward = p[0] * out[0] + p[1] * out[1] + p[2] * out[2];
    front = Math.max(front, toward);
    const spread = planetGpuSpread(frame.sheet != null, x, y, toward); x *= spread; y *= spread;
    x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y);
  }
  if (front < (frame.sheet ?? -.02)) return false;
  // How far the sphere can bulge past the nine points, and a tile's own bleed.
  const pad = margin + 8 + frame.radius * .32 / (square.n * square.n), {centerX:cX, centerY:cY, radius:R} = frame;
  return cX + x1 * R > -pad && cX + x0 * R < MAPW + pad && cY - y0 * R > -pad && cY - y1 * R < MAPH + pad;
}
function planetGpuCloseMake(gl, map, stage, want, radius) {
  const across = Math.floor(map.maxClose / PLANET_GPU_CLOSE_SLOT), lean = typeof leanEffects === "function" && leanEffects();
  if (!(across > 0)) return null;
  const frame = {...stage, radius}, most = Math.min(lean ? PLANET_GPU_CLOSE_MOST_LEAN : PLANET_GPU_CLOSE_MOST, across * across), shown = side =>
    planetGpuMapSquares(side * PLANET_GPU_MAP_SQUARE).filter(square => planetGpuCloseShows(square, frame)).length;
  let side = planetGpuCloseSide(radius), count = shown(side);
  while (count > most && side > 2) count = shown(side = Math.max(2, Math.min(side - 1, Math.round(side * Math.sqrt(most / count)))));
  // Some more than the stage holds, for those the turning globe brings.
  const slots = Math.ceil(count * 1.25) + 5, columns = Math.min(across, Math.ceil(Math.sqrt(slots))), rows = Math.min(across, Math.ceil(slots / columns));
  if (!count || columns * rows < count) return null;
  const close = {...want, side, faceSize:side * PLANET_GPU_CLOSE_PITCH, radius, planet:map.planet, columns, rows,
    places:new Map(), free:[], table:new Uint8Array(side * side * 24), tiles:state.map.tiles, turn:state.turn, held:falloutHeld, visible:frame.visible};
  for (let slot = columns * rows; slot--;) close.free.push(slot);
  close.ink = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, close.ink);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texStorage2D(gl.TEXTURE_2D, 3, gl.RGBA8, columns * PLANET_GPU_CLOSE_SLOT, rows * PLANET_GPU_CLOSE_SLOT);
  close.where = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, close.where);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, side * 6, side);
  return close;
}
function planetGpuCloseFree(gl, close) { if (close) { gl.deleteTexture(close.ink); gl.deleteTexture(close.where); } return null; }
function planetGpuCloseDrop(gl, map) {
  map.close = planetGpuCloseFree(gl, map.close); map.closeAhead = planetGpuCloseFree(gl, map.closeAhead); map.closeOn = false;
}
// Eight seconds without a close view and its memory goes back.
function planetGpuCloseIdle(gl, map) {
  if ((map.close || map.closeAhead) && performance.now() - map.closeUsedAt > PLANET_GPU_CLOSE_IDLE_MS) planetGpuCloseDrop(gl, map);
}
function planetGpuClosePut(close, square, slot) {
  const at = (square.b * close.side * 6 + square.face * close.side + square.a) * 4;
  close.table[at] = slot % close.columns; close.table[at + 1] = Math.floor(slot / close.columns); close.table[at + 3] = slot < 0 ? 0 : 255;
  if (slot < 0) { close.free.push(close.places.get(square)); close.places.delete(square); } else close.places.set(square, slot);
  close.moved = true;
}
// A part of a square a turn changed, or all of it, as a patch for its sheet.
function planetGpuClosePatch(map, close, square, box = null) {
  const x = square.a * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER, y = square.b * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER, slot = close.places.get(square);
  const rect = box || {x0:x, y0:y, x1:x + PLANET_GPU_CLOSE_SLOT, y1:y + PLANET_GPU_CLOSE_SLOT};
  return {face:square.face, geometry:planetGpuMapFaceGeometry(map, close, square.face), rect,
    at:[slot % close.columns * PLANET_GPU_CLOSE_SLOT + rect.x0 - x, Math.floor(slot / close.columns) * PLANET_GPU_CLOSE_SLOT + rect.y0 - y]};
}
function planetGpuClosePaint(gl, map, close, patches, frame) {
  if (!patches.length) return;
  gl.bindTexture(gl.TEXTURE_2D, close.ink);
  planetGpuMapPaintPatches(gl, map, patches, close.faceSize, 2 * close.faceSize / (Math.PI * close.radius), planetGpuMapPainterFrame(close, frame));
  close.stale = true; PLANET_GPU_MAP_STATS.faceBakes += patches.length;
}
// Paint the squares of `list` that are not there yet, for `budget` ms, each in
// the place of one that has left. Answers how many are still missing.
function planetGpuCloseFill(gl, map, close, list, frame, budget, ahead = false) {
  const started = performance.now(), missing = list.filter(square => !close.places.has(square));
  let done = 0;
  for (const square of missing) {
    if (done && performance.now() - started > budget) break;
    if (!close.free.length) for (const kept of [...close.places.keys()]) if (!planetGpuCloseShows(kept, frame, PLANET_GPU_CLOSE_AHEAD_PX)) planetGpuClosePut(close, kept, -1);
    if (!close.free.length && !ahead) for (const kept of [...close.places.keys()]) if (!planetGpuCloseShows(kept, frame)) planetGpuClosePut(close, kept, -1);
    if (!close.free.length) break;
    planetGpuClosePut(close, square, close.free.pop());
    planetGpuClosePaint(gl, map, close, [planetGpuClosePatch(map, close, square)], frame); done++;
  }
  return missing.length - done;
}
// What the turns since have changed on the squares there are.
function planetGpuCloseChanges(gl, map, close, frame) {
  if (planetGpuMapIsCurrent(close, frame)) return;
  const dirty = planetGpuMapDirtyCells(map, close, frame), boxes = [], k = 2 * close.faceSize / (Math.PI * close.radius), half = close.faceSize / 2, small = [];
  if (dirty.size) for (const square of [...close.places.keys()]) {
    const {face} = square, geometry = planetGpuMapFaceGeometry(map, close, face), pad = geometry.reach * PLANET_GPU_MAP_INK_REACH;
    boxes[face] ||= [...dirty].map(index => geometry.byIndex.get(index)?.box).filter(Boolean).map(box => [
      Math.floor(half + (box[0] - pad) * k), Math.floor(half + (box[1] - pad) * k), Math.ceil(half + (box[2] + pad) * k), Math.ceil(half + (box[3] + pad) * k)]);
    const x = square.a * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER, y = square.b * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER;
    // Each spot by itself: one box round two at opposite corners is the square.
    const spots = [];
    for (const box of boxes[face]) {
      const x0 = Math.max(x, box[0]), y0 = Math.max(y, box[1]), x1 = Math.min(x + PLANET_GPU_CLOSE_SLOT, box[2]), y1 = Math.min(y + PLANET_GPU_CLOSE_SLOT, box[3]);
      if (x1 > x0 && y1 > y0) planetGpuMapJoinRect(spots, {x0, y0, x1, y1});
    }
    if (!spots.length) continue;
    if (!planetGpuCloseShows(square, frame)) { planetGpuClosePut(close, square, -1); continue; }   // painted again when it comes round
    for (const spot of spots) {
      const patch = planetGpuClosePatch(map, close, square, spot);
      if (spot.x1 - spot.x0 < PLANET_GPU_CLOSE_SLOT / 2) small.push(patch); else planetGpuClosePaint(gl, map, close, [patch], frame);
    }
  }
  planetGpuClosePaint(gl, map, close, small, frame);
  close.tiles = state.map.tiles; close.turn = state.turn; close.held = falloutHeld; close.visible = frame.visible;
}
// Whether the squares can serve this frame, once what they lack is painted.
// Squares of another zoom are stretched until the camera stops, or until they
// are twice too coarse; shrunk past half they would no longer cover the stage.
// Then the faces serve, and where they cannot (`bare`: there are none, or none
// near this zoom) the squares are all painted at once: a frame inked by the
// canvas costs several times that.
function planetGpuClose(gl, map, frame, want, bare, again = false) {
  const started = performance.now();
  map.closeUsedAt = started;
  for (const kept of [map.close, map.closeAhead]) if (kept && (kept.ground !== want.ground || kept.planet !== map.planet)) { planetGpuCloseDrop(gl, map); break; }
  let close = map.close;
  const settling = planetGpuMapSettling(map);
  const fits = (made, drift) => Boolean(made && made.signature === want.signature && Math.abs(frame.radius / made.radius - 1) <= drift);
  const serves = () => Boolean(close && close.signature === want.signature && frame.radius / close.radius * PLANET_GPU_CLOSE_STRETCH >= 1);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
  try {
    if (fits(close, PLANET_GPU_MAP_REBAKE_DRIFT)) map.closeAhead = planetGpuCloseFree(gl, map.closeAhead);
    else if (!settling || want.cut || bare && !serves() || serves() && frame.radius / close.radius > PLANET_GPU_CLOSE_STRETCH) {
      // Another zoom: a sheet of its own, a few squares a frame beside this one.
      // With the camera drawing back and nothing else to show, one for a wider
      // view than this: it will do for the rest of the way, or most of it.
      if (map.closeAhead && !fits(map.closeAhead, settling ? .6 : PLANET_GPU_MAP_REBAKE_DRIFT)) map.closeAhead = planetGpuCloseFree(gl, map.closeAhead);
      const ahead = map.closeAhead ||= planetGpuCloseMake(gl, map, frame, want, settling && bare && !serves() ? frame.radius / 1.5 : frame.radius);
      if (!ahead) return false;
      const left = planetGpuCloseFill(gl, map, ahead, planetGpuMapSquares(ahead.side * PLANET_GPU_MAP_SQUARE).filter(square => planetGpuCloseShows(square, frame)), frame, serves() ? PLANET_GPU_MAP_AHEAD_MS : bare ? Infinity : (want.cut && !viewChanging ? 6 : 3) * PLANET_GPU_MAP_AHEAD_MS);
      if (left) gpuNeedsSettledPaint = true;
      else { planetGpuCloseFree(gl, close); close = map.close = ahead; map.closeAhead = null; PLANET_GPU_MAP_STATS.fullBakes++; }
    }
    // A still globe gets no more frames by itself: ask for the sharp one.
    clearTimeout(map.settles);
    if (settling) map.settles = setTimeout(() => { gpuNeedsSettledPaint = true; }, PLANET_GPU_MAP_SETTLE_MS + 20);
    if (!serves()) return false;
    if (typeof workerGroundBakeApplyClose !== "function" ||
        !workerGroundBakeApplyClose(gl, map, close, frame))
      planetGpuCloseChanges(gl, map, close, frame);
    const squares = planetGpuMapSquares(close.side * PLANET_GPU_MAP_SQUARE);
    if (planetGpuCloseFill(gl, map, close, squares.filter(square => planetGpuCloseShows(square, frame)), frame, Infinity)) {
      // Drawn back so far that the stage holds more of them than the sheet.
      close.signature = "too few places"; gpuNeedsSettledPaint = true;
      return bare && !again && planetGpuClose(gl, map, frame, want, bare, true);
    }
    // One of those about to come round, so that a drag finds them painted.
    if (!close.stale && !map.closeAhead) planetGpuCloseFill(gl, map, close, squares.filter(square => planetGpuCloseShows(square, frame, PLANET_GPU_CLOSE_AHEAD_PX)), frame, 0, true);
    if (close.stale) { gl.bindTexture(gl.TEXTURE_2D, close.ink); gl.generateMipmap(gl.TEXTURE_2D); close.stale = false; }
    if (close.moved) {
      gl.bindTexture(gl.TEXTURE_2D, close.where); gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, close.side * 6, close.side, gl.RGBA, gl.UNSIGNED_BYTE, close.table);
      close.moved = false;
    }
    return true;
  } finally {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    const spent = performance.now() - started; PLANET_GPU_MAP_STATS.bakeMs += spent; PLANET_GPU_MAP_STATS.lineMs += spent;
  }
}
// The ground's shader is told of the squares, or given a texel of nothing.
function planetGpuCloseBind(gl, ground, map) {
  const close = map.closeOn ? map.close : null;
  if (!map.closeNone) {
    map.closeNone = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, map.closeNone);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.bindTexture(gl.TEXTURE_2D, map.marks);
  }
  gl.uniform1f(ground.at.uClose, close ? 1 : 0);
  gl.uniform1f(ground.at.uCloseSide, close ? close.side : 1);
  gl.uniform2f(ground.at.uCloseSheet, close ? close.columns * PLANET_GPU_CLOSE_SLOT : 1, close ? close.rows * PLANET_GPU_CLOSE_SLOT : 1);
  gl.activeTexture(gl.TEXTURE0 + 2); gl.bindTexture(gl.TEXTURE_2D, close ? close.where : map.closeNone); gl.uniform1i(ground.at.uClosePlaces, 2);
  gl.activeTexture(gl.TEXTURE0 + 3); gl.bindTexture(gl.TEXTURE_2D, close ? close.ink : map.closeNone); gl.uniform1i(ground.at.uCloseInk, 3);
}
// The first ground of a world: every face at once, or on a lean page those on
// the stage.
function planetGpuMapPaintFaces(gl, map, bake, frame, painter) {
  const size = bake.faceSize, k = 2 * size / (Math.PI * bake.radius), canvas = map.faceCanvas, g = map.faceContext, canvasContext = cx;
  const defer = typeof leanEffects === "function" && leanEffects() && Boolean(frame.basis?.out);
  let painted = 0;
  for (let face = 0; face < 6; face++) {
    const squares = planetGpuMapSquares(size).filter(square => square.face === face);
    if (defer && !squares.some(square => planetGpuMapSquareShows(square, frame))) {
      gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      for (const square of squares) bake.pending.add(square);
      continue;
    }
    if (canvas.width !== size || canvas.height !== size) { canvas.width = size; canvas.height = size; }
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.globalAlpha = 1;
    g.clearRect(0, 0, size, size);
    g.save();
    g.setTransform(k, 0, 0, k, size / 2, size / 2);
    cx = g;
    try { planetGpuMapPaintGround(planetGpuMapFaceEntries(map, planetGpuMapFaceGeometry(map, bake, face)), painter); }
    finally { cx = canvasContext; }
    g.restore();
    gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvas);
    painted++;
  }
  bake.tiles = state.map.tiles; bake.turn = state.turn; bake.held = falloutHeld; bake.visible = frame.visible;
  return painted;
}

// A field is one of sixteen: four widths by four heights, tilts and crops. Side
// by side they still differ, and those of one kind share a picture.
function farmLot({pos}) {
  return Math.floor(hash2(pos[0] * 23 + 3, pos[1] * 29 + 11) * 4) * 4 + Math.floor(hash2(pos[0] * 37 + 7, pos[1] * 13 + 5) * 4);
}
// Deals the pictures of a sheet to the tiles that are to have one. `looks` says
// where the picture of each mark key is and how many tiles show it. One that
// nobody shows any more is kept until its place is wanted: fog comes and goes
// over the same tiles every turn. Answers what has yet to be painted.
function planetGpuMapMarkDeal(marks, wanted) {
  const {looks, slotOf, keyOf} = marks, now = new Map(), dirtyItems = [];
  for (const item of wanted) now.set(item.tileKey, item.markKey);
  let moved = 0;
  for (const [tileKey, markKey] of keyOf) {
    if (now.get(tileKey) === markKey) continue;
    looks.get(markKey).uses--; keyOf.delete(tileKey); slotOf.delete(tileKey); moved++;
  }
  for (const item of wanted) {
    if (keyOf.has(item.tileKey)) continue;
    let look = looks.get(item.markKey);
    if (!look) {
      looks.set(item.markKey, look = {slot:planetGpuMapMarkPlace(marks), uses:0});
      item.slot = look.slot; dirtyItems.push(item);
    }
    look.uses++; keyOf.set(item.tileKey, item.markKey); slotOf.set(item.tileKey, look.slot); moved++;
  }
  return {dirtyItems, moved};
}
// The marks a sheet shows in this picture: the looks it has, and up to `more`
// new ones while there is a place. The rest wait, for the next picture of a
// camera on its way or for a larger sheet. Out of a close-up a hundred came at
// once, and held a slow computer for 160 ms.
const PLANET_GPU_MAP_MARKS_MOVING = 12;
function planetGpuMapMarkFits(marks, wanted, more) {
  const kept = new Set(wanted.filter(item => marks.looks.has(item.markKey)).map(item => item.markKey)), most = Math.min(marks.capacity, kept.size + more);
  return wanted.filter(({markKey}) => kept.has(markKey) || kept.size < most && kept.add(markKey));
}
function planetGpuMapMarkPlace(marks) {
  if (marks.next < marks.capacity) return marks.next++;
  for (const [markKey, look] of marks.looks) if (!look.uses) { marks.looks.delete(markKey); return look.slot; }
  return marks.next++;                                    // never: a sheet has a place for every look
}

// The marks' sheet of another size or detail, made the same way: a row of
// sprites at a time beside the sheet in use, which it then replaces. A mark
// that changes meanwhile is put right by the turn's own update afterwards.
function planetGpuMapDropMarksAhead(gl, map) {
  if (map.marksAhead) gl.deleteTexture(map.marksAhead.texture);
  map.marksAhead = null;
}
function planetGpuMapMarksAhead(gl, map, want, {wanted, plan, stage}, context) {
  const started = performance.now();
  let ahead = map.marksAhead;
  if (ahead && (ahead.signature !== want.signature || ahead.asked !== want.asked)) { planetGpuMapDropMarksAhead(gl, map); ahead = null; }
  if (!ahead) {
    ahead = map.marksAhead = {...want, turn:state.turn, slot:plan.size, atlas:plan.atlas, capacity:plan.capacity, context:map.markContext, stage,
      slotOf:new Map(), keyOf:new Map(), looks:new Map(), next:0, serial:(map.marks_?.serial || 0) + 1, fresh:false, texture:planetGpuMapTexture(gl, gl.TEXTURE_2D)};
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, ahead.atlas, ahead.atlas, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  }
  // The first marks of a zoom from afar are missed until they are there.
  const settling = planetGpuMapSettling(map), budget = !map.marks_ && !settling && ahead.turn !== state.turn ? Infinity : PLANET_GPU_MAP_AHEAD_MS * (map.marks_ && settling ? 1 : 3);
  const size = ahead.slot, columns = ahead.atlas / size, asked = new Map(wanted.map(item => [item.markKey, item]));
  const left = [...asked.values()].filter(item => !ahead.looks.has(item.markKey));
  gl.bindTexture(gl.TEXTURE_2D, ahead.texture);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
  let done = 0;
  try {
    while (done < left.length && ahead.next < ahead.capacity) {
      if (done && performance.now() - started > budget) { gpuNeedsSettledPaint = true; return false; }
      const column = ahead.next % columns, row = left.slice(done, done + columns - column);
      map.markCanvas.width = row.length * size; map.markCanvas.height = size;
      row.forEach((item, at) => {
        planetGpuMapPaintMark(ahead, item, context, at * size, 0);
        ahead.looks.set(item.markKey, {slot:ahead.next + at, uses:0});
      });
      gl.texSubImage2D(gl.TEXTURE_2D, 0, column * size, Math.floor(ahead.next / columns) * size, gl.RGBA, gl.UNSIGNED_BYTE, map.markCanvas);
      ahead.next += row.length; done += row.length;
    }
  } finally {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); map.markCanvas.width = map.markCanvas.height = 1;
    PLANET_GPU_MAP_STATS.markPaints += done;
    const spent = performance.now() - started; PLANET_GPU_MAP_STATS.bakeMs += spent; PLANET_GPU_MAP_STATS.markMs += spent;
  }
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.deleteTexture(map.marks);
  const {texture, ...marks} = ahead;
  map.marks = texture; map.marks_ = marks; map.marksAhead = null;
  return true;
}

// ------------------------------------------- the AI's notes, in plain words
//
// A decision factor is written where the decision is made, for the people who
// tune the agent: a rule's tag in front, ids for names, the engine's own
// debug print of an order. The engine's text stays as it is (the live tools
// read it); these are the words a visitor reads it in.
//
// Ids with spaces for underscores, to the name the game prints. `anywhere` are
// words that are never plain English in a note; the rest ("mine", "camp",
// "engineering", "walls") are read as names only where a name is due.
let noteNames = null;
const NOTE_PLAIN_WORDS = new Set(["bath", "camp", "canal", "corporation", "dam", "digger", "farm", "fort", "grove", "industry",
  "legion", "mine", "mission", "mound", "oracle", "palace", "preserve", "ranger", "sanctuary", "stable", "walls"]);
function noteNamesRead() {
  if (noteNames && noteNames.rules === RULES) return noteNames;
  const all = new Map(), anywhere = [];
  for (const kind of ["resources", "governors", "great_people", "beliefs", "governments", "policies", "civics", "techs", "projects",
    "improvements", "wonders", "buildings", "districts", "units"]) {
    const free = ["governors", "great_people", "projects", "improvements", "wonders", "buildings", "districts", "units"].includes(kind);
    for (const id of Object.keys(RULES?.[kind] || {})) {
      const said = id.replaceAll("_", " ");
      all.set(said, titleCase(id));
      if (free && !NOTE_PLAIN_WORDS.has(said) && (kind !== "improvements" || said.includes(" "))) anywhere.push(said);
    }
  }
  anywhere.sort((a, b) => b.length - a.length);
  const units = new Set(Object.keys(RULES?.units || {}).map(titleCase));
  noteNames = {rules: RULES, all, units, anywhere: anywhere.length ? new RegExp(`(^|[^\\w-])(${anywhere.join("|")})(s?)(?![\\w-])`, "g") : null};
  return noteNames;
}
function noteName(said) {
  const {all} = noteNamesRead(), plain = String(said).replaceAll("_", " ");
  return all.get(plain) || said;
}
// What a deal is about: a resource, a treaty, or a kind of Great Work, two of
// which share their id with a technology.
const noteGoods = item => ["writing", "art", "music", "artifact", "relic"].includes(item)
  ? `a Great Work (${titleCase(item)})` : titleCase(item);
// A technology or civic, by the name of its own tree where the note says which.
function noteStudy(tree, said) {
  const id = String(said).replaceAll(" ", "_");
  const own = tree || (RULES.techs?.[id] ? "techs" : RULES.civics?.[id] ? "civics" : "");
  return own && RULES[own]?.[id] ? studyName(own, id) : noteName(said);
}
// "B:forest on deforestation treaty": the side and target of a ballot.
function noteVote(side, target, resolution, votes) {
  const id = resolution.replaceAll(" ", "_"), cast = votes || "";
  if (target === "support" || target === "oppose") {
    const event = id.startsWith("competition:") ? id.slice(12) : "";
    const what = event ? `the ${COMPETITION_NAMES[event] || titleCase(event.toLowerCase())}` : "the emergency";
    return `Voting ${target === "support" ? "for" : "against"} ${what}${cast}`;
  }
  return `Voting on ${titleCase(id)}${cast}: ${congressWords(id, side, target.replaceAll(" ", "_"))}`;
}
const noteYes = said => said === "true" ? "yes" : "no";
const noteSites = (cities, walking, wanted) =>
  `${cities} ${cities === "1" ? "city" : "cities"} and ${walking} ${walking === "1" ? "Settler" : "Settlers"} on the way, ${wanted} wanted`;
// Why a city keeps what it is building over what the rule asks for.
const NOTE_HELD = {"queue finishes within one turn": "the city finishes this first, within a turn", "queue type or invested progress is not deferrable": "what the city builds now cannot wait",
  "early settler floor": "more early Settlers come first", "military queue protected during a major war": "soldiers come first in a major war"};
const NOTE_PHRASES = [
  [/\bcity: (\d+)\b/, (words, id) => { const city = state?.cities?.find(city => city.id === +id); return city ? `city: ${city.name}` : words; }],
  [/^the host's rows put (.+) at (\d+) of this unit's charges within the eligible campaigns$/, "cheapest city to convert next: $1, for $2 of this unit’s charges"],
  [/^No Settler: the walker would take no free seat from (.+)$/i, "No Settler: no good site is within reach of $1"],
  [/\bno site the walker would accept lies within reach\b/, "no good site lies within reach"],
  [/^(\d+) cities and (\d+) walking against (?:a (?:target|floor) of )?(\d+)(?: planned)?\b/, (_, cities, walking, wanted) => noteSites(cities, walking, wanted)],
  [/\b(\d+) its queue keeps its item\b/, "$1 busy with another build"],
  [/\b(\d+) no holdable seat\b/, "$1 with no site it could hold"],
  [/\b(\d+) a raider in its ring\b/, "$1 with a raider beside it"],
  [/\b(\d+) at the threatened city\b/, "$1 under threat"],
  [/\b(\d+) sites?, (\d+) acceptable, (\d+) holdable\b/, (_, sites, good, held) => `sites in reach: ${sites}, good enough: ${good}, could be held: ${held}`],
  [/\bbest holdable seat\b/, "best site it could hold"], [/\bholdable land\b/, "land it can hold"],
  [/\bfree seat(s|\(s\))?(?![a-z])/g, "free site$1"], [/\bfounded sites on this rung\b/, "sites it settled at this stage"],
  [/\bunder the (\d+) floor\b/, "under the $1 it asks for"],
  [/ for the early city floor$/, ", to have enough cities early"], [/ trains no floor settler$/i, " trains no Settler"],
  [/\bthe seat (?=is|has|holds|leads|plays)/g, "the civilization "],
  [/^target (?:Some\()?(\w+)\)?; posture (\w+); governors /, (_, target, plan) =>
    `${target === "None" ? "No victory assigned" : `Told to aim for ${target}`}; plan now: ${plan}; Governors: `],
  [/^posture (\w+); age (\d+)\/(\d+); safe old (\w+); old Spaceport (\w+); disabled (\w+); promotion (\w+)$/, (_, plan, age, least, safe, port, off, skill) =>
    `plan now: ${plan}; turns in this city: ${age} (at least ${least} before moving); city safe: ${noteYes(safe)}; Spaceport here: ${noteYes(port)}; ` +
    `${off === "true" ? "neutralized; " : ""}Space Initiative earned: ${noteYes(skill)}`],
  [/^Checking the earned launch policy$/, "Could Pingala speed up a launch from another city?"],
  [/^Reviewing Pingala's committed launch post$/, "Should Pingala stay in this city for the launch?"],
  [/^(\w+) \{ \w+: "([^"]+)"(?:, pos: (\([^)]*\)))? \} in (.+) ahead of a floor of [\d.]+ with (\d+) held$/, (_, kind, item, at, city, held) =>
    `${noteName(item)} in ${city}${at ? ` at ${at}` : ""}: with ${held} military unit${+held === 1 ? "" : "s"} there ${+held === 1 ? "is" : "are"} enough for now`],
  [/^Early peace gate for (.+)$/, "Checking for an early peace with $1"],
  [/^first (.+); \d+ unit\(s\) of ours on the board$/, "the first order refused: $1"],
  [/ for civic tempo$/, " to reach new civics sooner"],
  [/ for the worked backlog$/, " for its unimproved tiles"], [/ answers the whole worked backlog$/, " can improve every tile still waiting"],
  [/; held by (.+?); queue (.+)$/, (_, why, item) => {
    const first = /^(?:producer |backlog )?(.+) claim$/.exec(why);
    return `; not yet: ${NOTE_HELD[why] || (first ? `${noteName(first[1])} comes first` : why)}; building now: ${noteName(item)}`;
  }],
  [/^Assault forecast for (.+): (\d+)% by turn \+(\d+), ([\d.]+) units lost, short of: (.+)$/, (_, city, odds, turns, lost, need) =>
    `Chance to take ${city} within ${turns} turn${+turns === 1 ? "" : "s"}: ${odds}%, losing ${+lost} unit${+lost === 1 ? "" : "s"}${need === "nothing" ? "" : `; still needed: ${need.replace(/\bbreaker\b/, "a unit that breaks walls").replace(/\btaker\b/, "a unit that can enter the city").replace(/\bbodies\b/, "more units")}`}`],
  [/; damage ready false with .+? endurance\b/, "; cannot keep up the damage yet"],
  [/; damage ready true with ([\d.]+) turns \/ [\d.]+ endurance\b/, (_, turns) => `; can keep up the damage for ${turns} turn${+turns === 1 ? "" : "s"}`],
  [/; ring (none|\[.*?\]); ready (none|\[.*?\]); marching (none|\[.*?\])$/, (_, ring, ready, marching) =>
    [["around the city", ring], ["ready", ready], ["on the way", marching]].map(([lead, who]) => `; ${lead}: ${who === "[]" ? "none" : who.replace(/^\[|\]$/g, "")}`).join("")],
  [/^no fall within two enemy turns, so no ring posts\b/, "the city cannot fall within two enemy turns, so nobody is posted around it"],
  [/\b(a|no) capturer reaches the city next turn\b/, "$1 unit that could take it is a turn away"],
  [/, (\d+) strength \(-?(\d+) near\) against a bill of (\d+)/, ", strength $1 ($2 near) of the $3 it needs"],
  [/; [a-z]+(?:-[a-z0-9]+){2,}(?=$|:)/, ""],
  [/^no package$/i, "no attack to prepare"], [/^No current eligible offensive siege for (.+)$/, (_, units) => `No siege under way needs ${units.replaceAll("unit:", "a ")}`],
  [/^Clearing chop (\w+)/, (_, what) => `Clearing the ${noteName(what)}`],
  [/(?:\bcity )?\bcaptured (true|false)$/, (_, said) => said === "true" ? "the city was taken" : "the city was not taken"],
  [/\bthe ([a-z]+(?:-[a-z0-9]+)+) and ([a-z]+(?:-[a-z0-9]+)+) genes\b/, (_, one, other) => `the rules ${geneTitle(one)} and ${geneTitle(other)}`],
  [/\bso the pad is elsewhere\b/, "so the Spaceport is elsewhere"],
  [/^The frame stepped past (\d+) refused order\(s\) and ran the rest$/, (_, count) =>
    `The game refused ${count} order${+count === 1 ? "" : "s"}; the rest went through`],
  [/ stands down; it is going nowhere$/, " stops here: it was getting nowhere"],
  [/ acts on the decision the unit pass left standing$/, " takes the step it had already decided on"],
  [/ holds its decision for a turn$/, " waits a turn before its next step"],
  [/ releases the decision it was not acting on$/, " drops a plan it was not carrying out"],
  [/ stops re-asking a move the host keeps refusing$/, " stops asking for a move the game keeps refusing"],
  [/^sell of (.+) priced at the counterparty's ceiling$/, (_, item) => `Selling ${noteGoods(item)} for the most the buyer would pay`],
  [/^buy of (.+) priced at the counterparty's ceiling$/, (_, item) => `Buying ${noteGoods(item)} on the best terms the seller would take`],
  [/^Budgeting (\d+) votes? for ([AB]):(.+) on (.+)$/, (_, votes, side, target, about) =>
    noteVote(side, target, about, ` (${votes} vote${votes === "1" ? "" : "s"})`)],
  [/^Adopting the (.+) civic$/, (_, civic) => `Studying the ${noteStudy("civics", civic)} civic`],
  [/\bthe most valuable step toward (.+), which (\w+) needs$/, (_, goal, plan) =>
    `the most valuable step toward ${noteStudy("", goal)}, which the ${plan} plan needs`],
  [/^(worth -?\d+ to the \w+ plan, ahead of )(.+)( at -?\d+)$/, (_, lead, other, worth) => lead + noteStudy("", other) + worth],
  [/; (.+) was the oldest card the plan does not want$/, (_, card) => `; ${noteName(card)} was the oldest card the plan does not want`],
  [/^Slotted ((?!.* over ).+)$/, (_, card) => `Slotted ${noteName(card)}`],
  [/^Keeping (.+) while income is not positive$/, (_, card) => `Keeping ${noteName(card)} while income is not positive`],
  [/; (.+) would have taken its slot$/, (_, card) => `; ${noteName(card)} would have taken its slot`],
  [/ repairs first: repairs to the (.+)$/, (_, item) => ` puts repairs first: the ${noteName(item)}`],
  [/\b1 blow\(s\) finish\b/, "1 blow finishes"],
  [/\bbest of 1 that fit this tile\b/, "the only one that fits this tile"],
  [/^(Free shot: )(\w+) (\d+)\b/, (_, lead, unit, id) => `${lead}${titleCase(unit)} #${id}`],
  [/ for ([a-z]+(?:-[a-z0-9]+){2,})$/, (_, tag) => ` for the rule ${geneTitle(tag)}`],
  [/ \(([a-z]+(?:-[a-z0-9]+){2,})\)$/, (_, tag) => ` for the rule ${geneTitle(tag)}`],
  [/ -> /g, " to "],
  [/\bthe city is below settler_min_pop\b/i, "the city is too small for one"],
  [/\bpast settler_stop_turn\b/i, "it is too late in the game for another"],
  [/\bafter a host queue release\b/, "after the game cleared the city’s build list"],
  [/\bunquoted host turn\(s\) left\b/, "with no word yet on the turns left"],
  [/^the religion lane still needs a religion\b/, "a Religious victory still needs a religion"],
  [/\bahead of the lane's portfolio\b/, "ahead of the plan’s other cards"],
  [/\bthe assigned lane\b/, "the victory it was told to aim for"],
  [/\bTrade \{ player: (\d+), offer: .*? \} \}/, (_, id) => `a deal with ${state?.players?.[id]?.civ || `player ${id}`}`],
  [/^Settler HELD short of /, "Settler held up short of "],
  [/\ba long-wandering settler holds the delegated pipeline\b/i, "a Settler is still on a long walk to its site"],
  [/\bthe settler pipeline is full\b/i, "enough Settlers are on their way"],
  [/\bfollowing the assigned victory lane\b/, "following the victory it was told to aim for"],
  [/\bits best available victory lane\b/, "its best chance of a victory"],
  [/\balready well down its best victory lane\b/, "already well on the way to its best victory"],
  [/ for the (\w+) (?:lane|seat)$/, " for a $1 victory"],
  [/\b(keeps its|pauses .+ for) walls\b/g, "$1 Ancient Walls"],
  [/^Handing the (\w+) lane to (\w+)$/, (_, from, to) => `Aiming for ${titleCase(to)} instead of ${from}`],
  // 100 there says only that this victory was chosen for the agent, on turn 1 as on turn 200.
  [/; best lane \w+ at 100% progress$/, ""],
  [/; best lane (\w+) at (\d+)% progress$/, (_, lane, share) => `; nearest victory: ${titleCase(lane)}, ${share}% of the way`],
  [/\bthe native nearby-city pressure\b/, "the pull of nearby cities"],
  [/\bthe host('s)?\b/g, "the game$1"],
  [/\b(our |my )?power (?=\d)/g, "$1military strength "],
  [/(\d) power\b/g, "$1 military strength"],
  [/\b(holds|held|hold) (\d+) military for\b/, "$1 $2 military units for"],
];
const NOTE_LAST_ORDER = {battle_planner: "its battle plan", immediate_kills: "a sure kill", guns_out_of_reach: "keeping guns out of reach",
  falling_city: "a city about to fall", stand_down: "standing down", swap_rotation: "swapping with a fresh unit", upgrade_return: "going home to upgrade",
  siege_doctrine: "the siege", civilian_capture: "capturing a civilian", raid_prize: "a raid", raids: "a raid", hunts: "a hunt",
  centre_garrison: "guarding a City Center", garrison: "guarding a city", defend_hold: "holding a city", tactical_attack: "an attack", tactical: "the fighting nearby",
  barbarian_response: "answering barbarians", coordinated: "a joint advance", peacetime: "a peacetime move", turn_start: "the start of the turn",
  escort: "escorting", healing: "healing", explorer: "exploring", rotation: "pulling back to heal", positions: "taking position", air: "an air mission",
  withdraw: "a retreat", staging: "gathering for a siege", picket: "standing watch", reinforcement: "reinforcing", hold: "holding still"};
const noteSaid = new Map();
function noteWords(text) {
  const raw = String(text ?? "");
  if (!raw || typeof RULES === "undefined" || !RULES) return raw;
  if (noteSaid.has(raw)) return noteSaid.get(raw);
  const {all, anywhere, units} = noteNamesRead();
  let said = raw;
  const vote = /^Voting ([AB]):(.+?) on (.+?)( \(\d+ votes?\))?$/.exec(raw);
  const lost = /^Lost (\w+) (\d+): last ordered by `(\w+)`$/.exec(raw);
  if (vote) said = noteVote(vote[1], vote[2], vote[3], vote[4]);
  else if (lost) said = `Lost ${titleCase(lost[1])} #${lost[2]}` +
    (lost[3] === "unordered" || lost[3] === "other" ? "" : `. Its last order was for ${NOTE_LAST_ORDER[lost[3]] || lost[3].replaceAll("_", " ")}`);
  else {
    for (const [from, to] of NOTE_PHRASES) said = said.replace(from, to);
    said = said
      .replace(/^(Grand strategy: |Policy portfolio for the |Handing .* to )(\w+)/, (_, lead, plan) => lead + titleCase(plan))
      .replace(/^Researching (.+)$/, (_, item) => `Researching ${noteStudy("", item)}`)
      .replace(/^Slotted (.+) over (.+)$/, (_, card, old) => `Slotted ${noteName(card)} in place of ${noteName(old)}`)
      .replace(/^(wants, in order: )(.+)$/, (_, lead, cards) => lead + cards.split(", ").map(noteName).join(", "))
      .replace(/^(Building )an? (.+?)( (?:at|on) \(.*)$/, (_, lead, item, at) => {
        const name = noteName(item);
        return `${lead}${/s$/.test(name) ? "" : /^[AEIOU]/.test(name) ? "an " : "a "}${name}${at}`;
      })
      .replace(/^(.+? (?:starts|resumes|buys|claims)|Buying) (an? |the |its )?(.+?)( district| project)?( (?:at|for|to|as|with|under|before|after) .*)?$/, (_, lead, article, item, tail, rest) => {
        const name = noteName(item);
        const a = !article || !/^an? $/.test(article) || name === item ? article || "" : /^[AEIOU]/.test(name) ? "an " : "a ";
        return `${lead} ${a}${name}${tail || ""}${rest || ""}`;
      })
      // An order as the engine prints it: "Move { unit: 250, to: (24, 32) }".
      .replace(/\bSome\(([^()]*)\)/g, "$1").replace(/\bNone\b/g, "none")
      .replace(/\bitem: (\w+) \{ ([^{}]*) \}/g, "$2")
      .replace(/\b([A-Z][A-Za-z]+) \{ ([^{}]*) \}/g, (_, order, fields) =>
        `${order.replace(/([a-z])(?=[A-Z])/g, "$1 ")} (${fields.replaceAll(": ", " ")})`)
      .replace(/\[\]/g, "none").replace(/\["([^\]]*)"\]/g, (_, list) => list.split('", "').map(titleCase).join(", "))
      .replace(/"([^"]*)"/g, (_, id) => noteName(id))
      .replace(/\bcivilization (\d+)\b/g, (words, id) => state?.players?.[id]?.civ || words)
      .replace(/\b[a-z]+(?:_[a-z0-9]+)+\b/g, id => titleCase(id))
      .replace(/(^|[^\w.])-0(?![.\d])/g, "$10")
      .replace(/(\d+\.\d)\d{2,}/g, "$1")
      .replace(/(\d+)((?: [\w'-]+){1,4}?)\((e?s)\)/g, (_, count, words, s) => count + words + (count === "1" ? "" : s));
    said = said.replace(/(^|[^\d.,\/+-])1 (tile|charge|turn|unit|citie|site|sortie|member|hostile|placement|Settler)s\b/g, (_, before, what) => `${before}1 ${what === "citie" ? "city" : what}`);
    if (anywhere) said = said.replace(anywhere, (_, before, name, s) => before + all.get(name) + s);
    // A unit by its number on the board.
    said = said.replace(/^([A-Z][^\d]*?) (\d+)(?= [a-z])/, (words, unit, number) => units.has(unit) ? `${unit} #${number}` : words)
      .replace(/\b(Settler|Builder|guard|unit) (\d+)\b(?! [a-z]+ (?:out|or) )/g, "$1 #$2")
      .replace(/\b([Aa]) (?=[aeio](?!ne\b|nce\b|u[r])|[AEIO](?!ne\b|ur)|un(?!i)|up)/g, "$1n ").replace(/\b([Aa])n (?=[BCDFGHJKLMNPQRSTVWXYZ][a-z])/g, "$1 ");
  }
  said = said.charAt(0).toUpperCase() + said.slice(1);
  if (noteSaid.size > 4000) noteSaid.clear();
  noteSaid.set(raw, said);
  return said;
}
// The tag a note opens with is the rule that made the decision, by the name
// the gene program lists it under: "score-seat-keeps-friends: Cree: ...".
function noteParts(text) {
  const tag = /^([a-z0-9]+(?:-[a-z0-9]+)+)(?: \w+)?: (.+)$/s.exec(String(text ?? ""));
  return tag ? {rule: geneTitle(tag[1]), words: noteWords(tag[2])} : {rule: "", words: noteWords(text)};
}

// The Government panel's lines for a running emergency and a running World
// Congress competition, as the civilization `seat` stands in each. A player
// reads "your"; a spectator reads the name of the civilization being watched.
function seatOwn(seat) { return SPEC ? `${state.players[seat]?.civ || "This civilization"}'s` : "your"; }
function turnsLeftWords(ends) {
  const turns = Math.max(0, ends - state.turn);
  return `${turns} turn${turns === 1 ? "" : "s"} left`;
}
// One more than half: at exactly half the target has held out
// (src/game/emergencies.rs, `emergency_outcome`).
function religiousTurnsNeeded(emergency) { return Math.floor((emergency.ends - emergency.started) / 2) + 1; }
// When the members of an Emergency win. One still to be voted on has no end yet.
function emergencyGoal(emergency) {
  const target = state.players[emergency.target]?.civ || `player ${emergency.target}`;
  const city = (state.cities || []).find(each => each.id === emergency.city)?.name;
  if (emergency.kind === "religious") {
    const turns = emergency.ends ? `${religiousTurnsNeeded(emergency)} turns in all` : "more than half of the time";
    return `once ${city || "the Holy City"} has spent ${turns} without ` +
      `${emergency.religion ? titleCase(emergency.religion) : "the new faith"} as its religion`;
  }
  const capital = emergency.kind === "nuclear" || emergency.kind === "betrayal";
  return `if ${target} loses ${capital ? `its Capital${city ? `, ${city},` : ""}` : city || "the city it took"} in time`;
}
function emergencyRow(emergency, seat) {
  const target = state.players[emergency.target]?.civ || `player ${emergency.target}`;
  const religious = emergency.kind === "religious", member = emergency.members?.includes(seat);
  const progress = (religious ? ` · ${emergency.turns_held || 0} of ${religiousTurnsNeeded(emergency)} turns done` : "") +
    (member ? ` · ${seatOwn(seat)} score ${compactStat(emergency.contributions?.[seat] ?? 0)}` : "");
  // Canada's ability doubles what a member earns, not what a target does.
  const words = `Its members win ${emergencyGoal(emergency)}.` + (member
    ? ` Score 1 a turn for each ${religious ? "religious unit in that city’s land"
      : `military unit in ${target}’s land, 5 for each attack on its cities and 5 for each of its units killed`}.` +
      ` If they win, any score above 0 earns ${state.players[seat]?.civ === "Canada" ? 200 : 100} Favor.`
    : seat === emergency.target ? ` If they do not, ${SPEC ? `${target} earns` : "you earn"} 200 Favor.` : "");
  return `<div class="row"><span class="muted">${REQUEST_NAMES[emergency.kind] || titleCase(emergency.kind)}</span> ` +
    `<b>${target} · ${turnsLeftWords(emergency.ends)}${progress}</b></div><div class="action-sub">${escapeAttr(words)}</div>`;
}
// What calling a Special Session for a request leads to.
function sessionWords(request) {
  const vote = "The World Congress votes on it next turn.";
  if (String(request.kind).startsWith("send_")) return `${vote} Those who vote for it compete to send you Gold.`;
  const target = state.players[request.target]?.civ || `player ${request.target}`;
  return `${vote} Those who vote for it ${request.kind === "religious" ? "" : `go to war with ${target} and `}win ${emergencyGoal(request)}.`;
}
// What each World Congress competition counts, and the Diplomatic Victory
// points of first place (src/game/city/competitions.rs, `NATIVE_COMPETITIONS`).
const COMPETITION_SCORES = {
  EMERGENCY_WORLDS_FAIR: ["1 for each Great Person point earned", 1],
  EMERGENCY_WORLD_GAMES: ["50 for each Train Athletes project, and each turn 1 for every Stadium and Aquatics Center", 1],
  EMERGENCY_CLIMATE_ACCORDS: ["each turn, how far CO₂ output is below the biggest polluter’s; 100 for each power plant decommissioned", 2],
  EMERGENCY_SPACE_STATION: ["30 for each Train Astronauts project, and each turn 5 for every Spaceport and 1 for every Campus", 1],
  EMERGENCY_SEND_AID: ["200 for each Send Aid project, 1 for each Gold given; war with whoever asked, or more CO₂ than average, costs points", 2],
  EMERGENCY_SEND_MILITARY_AID: ["200 for each Send Aid project, 1 for each Gold given; war with whoever asked costs points", 2],
};
function competitionWords(kind) {
  const [scores, points] = COMPETITION_SCORES[kind] || [];
  return scores ? `Score: ${scores}. First place earns ${points} Diplomatic Victory Point${points === 1 ? "" : "s"}.` : "";
}
// What a vote for a Special Session's request, or for a competition, commits
// the voter to if it passes. `request` is absent for a competition.
function supportWords(id, request) {
  const passes = "It goes ahead if this side wins";
  if (request && request.target === state.player) return `${passes}.`;
  if (!request || request.kind.startsWith("send_")) {
    const kind = request ? `EMERGENCY_${request.kind.toUpperCase()}` : id.replace("competition:", "");
    return `${passes}, and you take part. ${competitionWords(kind)}`.trim();
  }
  const target = state.players[request.target]?.civ || `player ${request.target}`;
  return request.kind === "religious" ? `${passes}, and you take part. You win ${emergencyGoal(request)}.`
    : `${passes}. You then go to war with ${target}, unless a peace treaty holds, and win ${emergencyGoal(request)}.`;
}
function competitionRow(running, seat) {
  const scores = running.scores || {};
  const [leader, best] = Object.entries(scores).sort((a, b) => b[1] - a[1])[0] || [];
  const ours = running.target === seat ? `${seatOwn(seat)} request`
    : running.members?.length && !running.members.includes(seat)
      ? SPEC ? `${state.players[seat]?.civ || "This civilization"} takes no part` : "you take no part"
      : `${seatOwn(seat)} score ${compactStat(scores[seat] || 0)}`;
  const ahead = best > 0 && Number(leader) !== seat
    ? ` · ${state.players[leader]?.civ || `player ${leader}`} leads with ${compactStat(best)}` : "";
  const words = running.target === seat || (running.members?.length && !running.members.includes(seat))
    ? "" : competitionWords(running.kind);
  const asker = Number.isInteger(running.target) && running.target !== seat
    ? ` for ${state.players[running.target]?.civ || `player ${running.target}`}` : "";
  return `<div class="row"><span class="muted">${COMPETITION_NAMES[running.kind] || titleCase(running.kind)}${asker}</span> ` +
    `<b>${ours}${ahead} · ${turnsLeftWords(running.ends)}</b></div>${words ? `<div class="action-sub">${words}</div>` : ""}`;
}

// The markup of one entry of the AI strategy log, made once: a turn adds a few
// and shows 240.
const reasonRowsMade = new WeakMap();
function reasonRow(thought, tint) {
  const made = reasonRowsMade.get(thought);
  if (made?.tint === tint) return made.html;
  const html = reasonItemHtml(thought);
  reasonRowsMade.set(thought, {tint, html});
  return html;
}

// A long list in the side panel: `rows` is the markup of each entry, one element
// with its own id in it. What is there already stays where it is; only entries
// that came or went are touched. Writing all 240 of them again on every turn
// kept a slow computer at 7 frames a second for as long as a log was open.
function writeListRows(el, rows) {
  const held = el._rows && el._rows.length === el.childElementCount &&
    el._rows.every(row => row.node.parentNode === el) ? el._rows : [];
  const place = new Map(rows.map((html, index) => [html, index])), kept = [], gone = [];
  let last = -1;
  for (const row of held) {
    const index = place.get(row.html) ?? -1;
    if (index > last) { kept.push({index, node: row.node}); last = index; } else gone.push(row.node);
  }
  if (!kept.length) el.innerHTML = rows.join("");
  else {
    for (const node of gone) node.remove();
    let next = 0;
    for (const {index, node} of kept) {
      if (index > next) node.insertAdjacentHTML("beforebegin", rows.slice(next, index).join(""));
      next = index + 1;
    }
    if (next < rows.length) el.insertAdjacentHTML("beforeend", rows.slice(next).join(""));
    if (el.childElementCount !== rows.length) el.innerHTML = rows.join("");
  }
  el._rows = el.childElementCount === rows.length
    ? rows.map((html, index) => ({html, node: el.children[index]})) : null;
}

// ── deferred cross-file init ─────────────────────────────────────────────────
// app.js loads before this file, so its load-time init cannot call anything
// defined here (readSetting, initAdvancedSettings, …) — the first such call
// threw and the crash cascaded until the page never registered as a viewer.
// Those calls live HERE, at the very end of the second script, where every
// declaration in both files is guaranteed initialized, and still before boot
// goes on past the engine's first answer (boot's synchronous prefix ends at
// its first await, and it then waits for every script of the page to have
// run: `pageScriptsRan`, declared in app_palette.js).
initAdvancedSettings();

// ---- The ground is painted in a worker, beside the page ----------------------
// What a turn changes of the globe's ground, a face or a close-up square made anew,
// and the keys of its marks are a third of a turn's work where the page paints them on
// the processor itself, as a lean one does. There a worker (`ground_bake_worker.js`)
// makes them with the same painters (`ground_bake_shared.js`), and the page hands
// the pictures to the graphics card. The turn waits for them (`workerGroundBakeHold`),
// so its picture is complete, and the globe turns meanwhile. With full effects the
// graphics card paints the ground, and a worker gained little.
// `?worker-bake=1` has it there too, and 0 nowhere.
const WORKER_GROUND_BAKE_SCRIPT = "/assets/ground_bake_worker.js";
const WORKER_GROUND_BAKE_SHARED = "/assets/ground_bake_shared.js";
const WORKER_GROUND_BAKE_TIMEOUT_MS = 8000;
// Memory cap (8 GB laptop rule): whole-face worker bakes stay within 1024px
// faces and <= 24 MB transient transfer (defers off-stage faces at 1024px;
// every ImageBitmap closes immediately on commit and worker sheet shrinks back
// to 512x512 = 1 MB steady state). Close-up fills cap at 3 squares per turn.
const WORKER_GROUND_BAKE_WHOLE_MAX_FACE = 1024;
const WORKER_GROUND_BAKE_MAX_TRANSIT_BYTES = 24 * 1024 * 1024;
const WORKER_GROUND_BAKE_CLOSE_FILL_CAP = 3;

var WORKER_GROUND_BAKE = {
  worker: null,
  asked: null,
  failed: false,
  failReason: "",
  worldGen: 0,
  syncedWorldGen: -1,
  syncedPlanet: null,
  syncedSeed: null,
  syncedTiles: null,
  syncedCellCount: 0,
  syncedFirstCell: null,
  queuedTileDeltas: [],
  syncedRules: null,
  rulesVersion: 0,
  markEpoch: 0,
  bakeSeq: 0,
  pending: null,
  ready: null,
  declined: null,
  miniLookGen: -1,
  miniLookPending: null,
  stats: {
    dispatched: 0,
    completed: 0,
    droppedStale: 0,
    fallbacks: 0,
    resets: 0,
    uploadedPatches: 0,
    wholeBakes: 0,
    closeBakes: 0,
    markKeyCommits: 0,
    miniLookDispatched: 0,
    miniLookCompleted: 0,
    miniLookDropped: 0,
  },
};

// On two processors the engine and the page have one each, and none is left; and
// it takes 40 MB, which a computer with 2 GB has no room for.
function workerGroundBakeWanted() {
  const asked = /[?&]worker-bake=([01])/.exec(location.search)?.[1];
  return asked ? asked === "1" : leanEffects() && (navigator.hardwareConcurrency || 4) > 2 && (navigator.deviceMemory || 4) > 2;
}
function workerGroundBakeEnabled() {
  return !WORKER_GROUND_BAKE.failed && typeof Worker === "function" && typeof OffscreenCanvas === "function" && workerGroundBakeWanted();
}

function workerGroundBakePending() {
  return Boolean(WORKER_GROUND_BAKE.pending);
}

function workerGroundBakeCloseBitmaps(bitmaps) {
  if (!Array.isArray(bitmaps)) return;
  for (let i = 0; i < bitmaps.length; i++) {
    const bm = bitmaps[i];
    if (bm && typeof bm.close === "function") {
      try { bm.close(); } catch (e) {}
    }
  }
}

function workerGroundBakeDropReady() {
  if (!WORKER_GROUND_BAKE.ready) return;
  workerGroundBakeCloseBitmaps(WORKER_GROUND_BAKE.ready.bitmaps);
  WORKER_GROUND_BAKE.ready = null;
}

function workerGroundBakeCancelPending() {
  const pending = WORKER_GROUND_BAKE.pending;
  if (pending) {
    if (pending.timer) clearTimeout(pending.timer);
    WORKER_GROUND_BAKE.pending = null;
    WORKER_GROUND_BAKE.bakeSeq++;
  }
  workerGroundBakeDropReady();
}

function workerGroundBakeMiniLookFallback() {
  const wb = WORKER_GROUND_BAKE;
  const held = wb.miniLookPending;
  wb.miniLookPending = null;
  wb.miniLookGen = -1;
  if (!held || !held.index) return;
  const index = held.index;
  index.lookWorkerGen = 0;
  if (!index.look && typeof PLANET_MINI_INDEX !== "undefined" && PLANET_MINI_INDEX === index &&
      index.lookFor && typeof planetMiniLookSoon === "function") {
    const args = index.lookFor;
    index.lookFor = null;
    planetMiniLookSoon(index, ...args);
  }
}

function workerGroundBakeRequestMiniLook(index) {
  if (!index || index.look || !workerGroundBakeEnabled()) return false;
  const wb = WORKER_GROUND_BAKE;
  if (!wb.worker || wb.syncedWorldGen !== wb.worldGen || wb.syncedPlanet !== index.planet) return false;
  if (wb.miniLookGen === wb.worldGen) return Boolean(wb.miniLookPending && wb.miniLookPending.index === index);
  const count = index.entries ? index.entries.length : 0;
  if (!count || count > PLANET_MINI_LOOK_MOST || count !== wb.syncedCellCount) return false;
  if (index.entries[0]?.cell !== wb.syncedFirstCell) return false;
  const worldGen = wb.worldGen;
  wb.miniLookGen = worldGen;
  wb.miniLookPending = {worldGen, index};
  index.lookWorkerGen = worldGen;
  wb.stats.miniLookDispatched++;
  try {
    wb.worker.postMessage({type: "buildMiniLook", worldGen, side: PLANET_MINI_LOOK_SIDE});
    return true;
  } catch (err) {
    workerGroundBakeFail(err && err.message ? err.message : err);
    return false;
  }
}

function workerGroundBakeReset() {
  const wb = WORKER_GROUND_BAKE;
  workerGroundBakeCancelPending();
  workerGroundBakeDropReady();
  wb.miniLookPending = null;
  wb.miniLookGen = -1;
  wb.worldGen++;
  wb.syncedWorldGen = -1;
  wb.syncedPlanet = null;
  wb.syncedSeed = null;
  wb.syncedTiles = null;
  wb.syncedCellCount = 0;
  wb.syncedFirstCell = null;
  wb.queuedTileDeltas = [];
  wb.syncedRules = null;
  wb.rulesVersion = 0;
  wb.markEpoch = 0;
  wb.stats.resets++;
  if (wb.worker) {
    try { wb.worker.postMessage({type: "resetWorld", worldGen: wb.worldGen}); }
    catch (e) { workerGroundBakeFail("reset post failed"); }
  }
}

function workerGroundBakeFail(reason) {
  const wb = WORKER_GROUND_BAKE;
  const held = wb.pending;
  if (held && held.timer) clearTimeout(held.timer);
  wb.pending = null;
  workerGroundBakeDropReady();
  wb.failed = true;
  wb.failReason = String(reason || "worker error");
  wb.stats.fallbacks++;
  if (wb.worker) {
    try { wb.worker.terminate(); } catch (e) {}
    wb.worker = null;
  }
  wb.syncedWorldGen = -1;
  wb.syncedPlanet = null;
  wb.syncedSeed = null;
  wb.syncedTiles = null;
  wb.syncedCellCount = 0;
  wb.syncedFirstCell = null;
  wb.queuedTileDeltas = [];
  wb.syncedRules = null;
  wb.rulesVersion = 0;
  wb.markEpoch = 0;
  workerGroundBakeMiniLookFallback();
  if (held && held.onto === state && !specPending) specPending = held.st;   // the page paints this one itself
}

function workerGroundBakeResolveUrl(assetPath) {
  try {
    if (typeof location !== "undefined" && location.href)
      return new URL(assetPath, location.href).href;
  } catch (e) {}
  return assetPath;
}

// The painters come with the first turn that could use them, when the page is up
// and the engine is there. Until then the page paints its ground itself.
function workerGroundBakePainters() {
  if (globalThis.CIVVIS_GROUND_BAKE) return true;
  if (!WORKER_GROUND_BAKE.asked) {
    const shared = WORKER_GROUND_BAKE.asked = document.createElement("script");
    shared.src = workerGroundBakeResolveUrl(WORKER_GROUND_BAKE_SHARED);
    document.head.append(shared);
  }
  return false;
}

function workerGroundBakeEnsure() {
  const wb = WORKER_GROUND_BAKE;
  if (wb.failed) return null;
  if (wb.worker) return wb.worker;
  try {
    const worker = new Worker(workerGroundBakeResolveUrl(WORKER_GROUND_BAKE_SCRIPT));
    worker.onmessage = workerGroundBakeOnMessage;
    worker.onerror = event => workerGroundBakeFail(event && event.message ? event.message : "worker onerror");
    worker.onmessageerror = () => workerGroundBakeFail("worker messageerror");
    worker.postMessage({type: "init", sharedUrl: workerGroundBakeResolveUrl(WORKER_GROUND_BAKE_SHARED)});
    wb.worker = worker;
    return worker;
  } catch (err) {
    workerGroundBakeFail(err && err.message ? err.message : err);
    return null;
  }
}

function workerGroundBakeOnMessage(event) {
  const msg = event && event.data;
  if (!msg || typeof msg.type !== "string") return;
  const wb = WORKER_GROUND_BAKE;
  if (msg.type === "error") {
    workerGroundBakeFail(msg.message || "worker paint error");
    return;
  }
  if (msg.type === "miniLookReady") {
    const held = wb.miniLookPending;
    wb.miniLookPending = null;
    const index = held && held.index;
    if (!held || msg.worldGen !== wb.worldGen || held.worldGen !== msg.worldGen ||
        !index || index.look ||
        (typeof PLANET_MINI_INDEX !== "undefined" && PLANET_MINI_INDEX !== index) ||
        !index.entries || index.entries.length !== msg.cellCount ||
        !(msg.look instanceof Uint16Array)) {
      if (index) index.lookWorkerGen = 0;
      wb.stats.miniLookDropped++;
      return;
    }
    index.look = msg.look;
    index.lookWorkerGen = 0;
    wb.stats.miniLookCompleted++;
    return;
  }
  if (msg.type === "miniLookStale") {
    workerGroundBakeMiniLookFallback();
    return;
  }
  if (msg.type !== "baked") return;
  const pending = wb.pending;
  if (!pending || msg.worldGen !== wb.worldGen || msg.bakeSeq !== pending.bakeSeq) {
    workerGroundBakeCloseBitmaps(msg.bitmaps);
    wb.stats.droppedStale++;
    return;
  }
  if (pending.timer) clearTimeout(pending.timer);
  wb.pending = null;
  wb.stats.completed++;
  // Something else was drawn meanwhile (another view, say) or a newer state is
  // already queued for `specFrame`. Never clobber newer work or leak bitmaps.
  if (pending.onto !== state || (specPending && specPending !== pending.st)) {
    workerGroundBakeCloseBitmaps(msg.bitmaps);
    wb.stats.droppedStale++;
    return;
  }
  workerGroundBakeDropReady();
  wb.ready = {
    st: pending.st,
    worldGen: msg.worldGen,
    bakeSeq: msg.bakeSeq,
    bitmaps: msg.bitmaps || [],
    placements: msg.placements || [],
    whole: Boolean(msg.whole),
    mode: msg.mode || pending.plan.mode || "patches",
    markResult: msg.markResult || null,
    plan: pending.plan,
  };
  specPending = pending.st;   // `specFrame` draws it next, as a turn that has just arrived
}

function workerGroundBakeNextTmap(tiles) {
  const lined = typeof tilesBefore === "function" && state?.map?.tiles
    ? tilesBefore(state.map.tiles, tiles) : null;
  if (lined && !tiles._added && Array.isArray(tiles._changedIndices) && typeof TMAP !== "undefined") {
    const changed = new Map();
    for (let i = 0; i < tiles._changedIndices.length; i++) {
      const idx = tiles._changedIndices[i];
      const tile = tiles[idx], old = lined[idx];
      if (old && (!tile || old.pos[0] !== tile.pos[0] || old.pos[1] !== tile.pos[1]))
        changed.set(key(old.pos), undefined);
      if (tile) changed.set(key(tile.pos), tile);
    }
    return tileKey => changed.has(tileKey) ? changed.get(tileKey) : TMAP.get(tileKey);
  }
  const map = new Map();
  for (let i = 0; i < tiles.length; i++) {
    const tile = tiles[i];
    if (tile && tile.pos) map.set(key(tile.pos), tile);
  }
  return tileKey => map.get(tileKey);
}

function workerGroundBakeDirtyCells(map, bake, st, getTile, spectator, nextVisible) {
  const api = globalThis.CIVVIS_GROUND_BAKE;
  const tiles = st.map.tiles;
  const exact = Boolean(map.soft) || (typeof leanEffects === "function" && leanEffects());
  const dirty = new Set();
  const held = typeof falloutHeld !== "undefined" ? falloutHeld : new Set();
  const touch = (tileKey, tile, old) => {
    const index = map.cellIndex.get(tileKey);
    if (index === undefined) return;
    const all = !tile || !old || planetGpuMapTerrainChanged(tile, old);
    const border = !all && tile.owner !== old.owner;
    const road = !all && hasRoad(tile) !== hasRoad(old);
    if (!all && !border && !road) return;
    dirty.add(index);
    for (const neighbour of map.cells[index].nbrs) {
      if (!all) {
        const across = getTile(neighbour);
        const sharesBorder = border && !exact && across?.owner != null &&
          (across.owner === tile.owner || across.owner === old.owner);
        if (!sharesBorder && !(road && hasRoad(across))) continue;
      }
      const other = map.cellIndex.get(neighbour);
      if (other !== undefined) dirty.add(other);
    }
  };
  const found = (tile, tileKey) => {
    const index = map.cellIndex.get(tileKey);
    if (index === undefined) return;
    dirty.add(index);
    for (const neighbour of map.cells[index].nbrs) {
      if (planetGpuMapFoundShows(tile, getTile(neighbour))) {
        const other = map.cellIndex.get(neighbour);
        if (other !== undefined) dirty.add(other);
      }
    }
  };
  if (bake.held !== held) {
    for (const tileKey of bake.held || []) if (!held.has(tileKey)) touch(tileKey);
    for (const tileKey of held) if (!bake.held?.has(tileKey)) touch(tileKey);
  }
  const lined = tilesBefore(bake.tiles, tiles);
  if (lined) {
    let fallout = tiles._added ? null : map.falloutIndices;
    if (!fallout) {
      fallout = new Set();
      for (let i = 0; i < lined.length; i++) if (lined[i]?.fallout_until) fallout.add(i);
      map.falloutIndices = fallout;
    }
    for (const index of tiles._changedIndices) {
      const tile = tiles[index], old = lined[index];
      if (tile?.fallout_until) fallout.add(index); else fallout.delete(index);
      if (tile?.fallout_until &&
          api.falloutStrength(tile, bake.turn, held) !== api.falloutStrength(tile, st.turn, held))
        touch(key(tile.pos));
      if (tile === old) continue;
      if (tile && old && tile.pos[0] === old.pos[0] && tile.pos[1] === old.pos[1])
        touch(key(tile.pos), tile, old);
      else if (tile && !old) found(tile, key(tile.pos));
      else { if (tile) touch(key(tile.pos)); if (old) touch(key(old.pos)); }
    }
    for (const index of fallout) {
      const tile = tiles[index];
      if (!tile?.fallout_until) { fallout.delete(index); continue; }
      if (api.falloutStrength(tile, bake.turn, held) !== api.falloutStrength(tile, st.turn, held))
        touch(key(tile.pos));
    }
  } else {
    const before = bake.tiles.length !== tiles.length
      ? new Map(bake.tiles.map(t => [key(t.pos), t])) : null;
    for (let index = 0; index < tiles.length; index++) {
      const tile = tiles[index];
      const pos = before && key(tile.pos), old = before ? before.get(pos) : bake.tiles[index];
      if (before) before.delete(pos);
      if (tile?.fallout_until &&
          api.falloutStrength(tile, bake.turn, held) !== api.falloutStrength(tile, st.turn, held))
        touch(key(tile.pos));
      if (tile === old) continue;
      if (tile && old && tile.pos[0] === old.pos[0] && tile.pos[1] === old.pos[1])
        touch(key(tile.pos), tile, old);
      else if (before && tile) found(tile, pos);
      else { if (tile) touch(key(tile.pos)); if (old) touch(key(old.pos)); }
    }
    if (before) for (const tileKey of before.keys()) touch(tileKey);
  }
  if (!spectator && nextVisible && bake.visible !== nextVisible) {
    const sightShows = (tileKey, cell) => {
      const tile = getTile(tileKey);
      if (!tile) return false;
      if (hasRoad(tile) || tile.feature === "ice" || tile.feature === "volcanic_soil" || tile.fallout_until)
        return true;
      if (tile.river_edges?.some(Boolean) || tile.cliff_edges?.some(Boolean)) return true;
      return !isWater(tile) && cell.nbrs.some(n => { const a = getTile(n); return a && isWater(a); });
    };
    for (const tileKey of sightMoved(bake.visible, nextVisible)) {
      const index = map.cellIndex.get(tileKey), cell = map.cells[index];
      if (index === undefined || !sightShows(tileKey, cell)) continue;
      dirty.add(index);
      getTile(tileKey).cliff_edges?.forEach((cliff, side) => {
        const foot = cliff ? map.cellIndex.get(cell.nbrs[side]) : undefined;
        if (foot !== undefined) dirty.add(foot);
      });
    }
  }
  return dirty;
}

function workerGroundBakeBuildPalette(st) {
  const palette = {};
  const players = st && st.players;
  if (!Array.isArray(players)) return palette;
  const prevState = state;
  state = st;
  try {
    for (let id = 0; id < players.length; id++) {
      if (!players[id]) continue;
      palette[id] = {
        col: pcol(id),
        lanes: jerseyLanes(id),
        cs: ownerIsCityState(id),
      };
    }
  } finally {
    state = prevState;
  }
  return palette;
}

function workerGroundBakeExtractRules() {
  const volcanoFeatures = [];
  const naturalWonderFeatures = [];
  let buildingSpecs = null;
  if (typeof RULES !== "undefined" && RULES) {
    if (RULES.features) {
      for (const [fname, fspec] of Object.entries(RULES.features)) {
        if (!fspec) continue;
        if (fspec.volcano) volcanoFeatures.push(fname);
        if (fspec.natural_wonder) naturalWonderFeatures.push(fname);
      }
    }
    if (RULES.buildings) {
      buildingSpecs = {};
      for (const [id, bspec] of Object.entries(RULES.buildings)) {
        if (!bspec || !bspec.district || bspec.district === "city_center") continue;
        buildingSpecs[id] = {district: bspec.district, cost: bspec.cost || 0};
      }
    }
  }
  return {volcanoFeatures, naturalWonderFeatures, buildingSpecs};
}

function workerGroundBakeBuildMarkRequest(st, map, spectator) {
  if (!(cam.scale > PLANET_STRATEGIC_DETAIL_SCALE)) return null;
  if (typeof SHOW_RESOURCES === "undefined") return null;
  const api = globalThis.CIVVIS_GROUND_BAKE;
  const showBadges = typeof shouldDrawResourceBadges === "function"
    ? Boolean(shouldDrawResourceBadges()) : Boolean(SHOW_RESOURCES);
  const showArtifacts = typeof SHOW_ARTIFACT_SITES !== "undefined" && Boolean(SHOW_ARTIFACT_SITES);
  const resDisplay = typeof RESOURCE_DISPLAY !== "undefined" ? RESOURCE_DISPLAY : "symbol_word";
  const about = [st.seed, SHOW_RESOURCES, resDisplay, showArtifacts, showBadges].join("|");
  const seenBy = `${about}|${spectator}|${st.view_player ?? ""}`;
  const wb = WORKER_GROUND_BAKE;
  const prevKeys = map.markKeys;
  const prevMarkEpoch = (
    prevKeys && prevKeys._workerMarkEpoch &&
    prevKeys._workerMarkEpoch === wb.markEpoch &&
    prevKeys.about === seenBy &&
    prevKeys.tiles === wb.syncedTiles &&
    !st.map.tiles._added
  ) ? prevKeys._workerMarkEpoch : 0;
  const cities = Array.isArray(st.cities)
    ? st.cities.map(c => ({
        pos: c.pos,
        districts: c.districts || null,
        buildings: c.buildings || null,
        pillaged_buildings: c.pillaged_buildings || null,
      }))
    : [];
  const activeDisasters = [];
  if (Array.isArray(st.active_disasters)) {
    for (let i = 0; i < st.active_disasters.length; i++) {
      const event = st.active_disasters[i];
      if (!event || !api.PLANET_GPU_MARK_DISASTERS.has(event.kind)) continue;
      activeDisasters.push({kind: event.kind, tiles: event.tiles || []});
    }
  }
  return {
    about: seenBy,
    incremental: prevMarkEpoch > 0,
    prevMarkEpoch,
    showResourceBadges: showBadges,
    showArtifactSites: showArtifacts,
    camps: Array.isArray(st.camps) ? st.camps : [],
    cities,
    activeDisasters,
  };
}

function workerGroundBakeApplyMarkKeys(map, frame, ready) {
  const mr = ready && ready.markResult;
  if (!mr || !(frame.scale > PLANET_STRATEGIC_DETAIL_SCALE)) return false;
  if (typeof SHOW_RESOURCES === "undefined") return false;
  const showBadges = typeof shouldDrawResourceBadges === "function"
    ? Boolean(shouldDrawResourceBadges()) : Boolean(SHOW_RESOURCES);
  const showArtifacts = typeof SHOW_ARTIFACT_SITES !== "undefined" && Boolean(SHOW_ARTIFACT_SITES);
  const resDisplay = typeof RESOURCE_DISPLAY !== "undefined" ? RESOURCE_DISPLAY : "symbol_word";
  const about = [state.seed, SHOW_RESOURCES, resDisplay, showArtifacts, showBadges].join("|");
  const seenBy = `${about}|${frame.spectator}|${state.view_player ?? ""}`;
  if (mr.about !== seenBy) return false;
  const tiles = state.map.tiles;
  const held = typeof falloutHeld !== "undefined" ? falloutHeld : new Set();
  const wb = WORKER_GROUND_BAKE;

  if (mr.mode === "delta") {
    const prevKeys = map.markKeys;
    if (!prevKeys || !prevKeys._workerMarkEpoch ||
        prevKeys._workerMarkEpoch !== mr.prevMarkEpoch ||
        prevKeys.about !== seenBy ||
        !prevKeys.byIndex || prevKeys.byIndex.length !== tiles.length) {
      return false;
    }
    const campSet = mr.campKeys ? new Set(mr.campKeys) : prevKeys.context.campSet;
    const cityTiles = mr.cityKeys ? new Set(mr.cityKeys) : prevKeys.context.cityTiles;
    const districtBuildings = mr.districtBuildingEntries
      ? new Map(mr.districtBuildingEntries) : prevKeys.context.districtBuildings;
    const disasters = mr.disasterEntries ? new Map(mr.disasterEntries) : prevKeys.disasters;
    const byIndex = prevKeys.byIndex;
    const indexByKey = prevKeys.indexByKey;
    const falloutIndices = prevKeys.falloutIndices;
    if (Array.isArray(mr.falloutAdded)) {
      for (let i = 0; i < mr.falloutAdded.length; i++) falloutIndices.add(mr.falloutAdded[i]);
    }
    if (Array.isArray(mr.falloutRemoved)) {
      for (let i = 0; i < mr.falloutRemoved.length; i++) falloutIndices.delete(mr.falloutRemoved[i]);
    }
    // Refresh live tile references on changed tiles so old tile objects can be GC'd.
    if (Array.isArray(tiles._changedIndices)) {
      for (let i = 0; i < tiles._changedIndices.length; i++) {
        const idx = tiles._changedIndices[i];
        if (byIndex[idx] && tiles[idx]) byIndex[idx].tile = tiles[idx];
      }
    }
    const changes = mr.changes || [];
    for (let i = 0; i < changes.length; i++) {
      const [idx, tileKey, markKey] = changes[i];
      const prevItem = byIndex[idx];
      if (prevItem && prevItem.tileKey !== tileKey && indexByKey.get(prevItem.tileKey) === idx) {
        indexByKey.delete(prevItem.tileKey);
      }
      if (tileKey) indexByKey.set(tileKey, idx);
      if (markKey === null) {
        byIndex[idx] = null;
      } else {
        const center = prevItem && prevItem.center !== undefined
          ? prevItem.center
          : (map.cells[map.cellIndex.get(tileKey)]?.center || null);
        byIndex[idx] = {tile: tiles[idx], tileKey, markKey, center};
      }
    }
    const wanted = [];
    for (let i = 0; i < byIndex.length; i++) if (byIndex[i]) wanted.push(byIndex[i]);
    map.markKeys = {
      state,
      visible: frame.visible,
      about: seenBy,
      wanted,
      context: {campSet, cityTiles, districtBuildings},
      tiles,
      turn: state.turn || 0,
      held,
      disasters,
      byIndex,
      indexByKey,
      falloutIndices,
      looks: mr.looks,
      _workerMarkEpoch: mr.markEpoch,
    };
    wb.markEpoch = mr.markEpoch;
    wb.stats.markKeyCommits++;
    return true;
  }

  if (mr.mode === "full") {
    const byIndex = new Array(tiles.length).fill(null);
    const indexByKey = new Map();
    for (let i = 0; i < tiles.length; i++) {
      const t = tiles[i];
      if (t && t.pos) indexByKey.set(key(t.pos), i);
    }
    const wanted = [];
    const entries = mr.entries || [];
    for (let i = 0; i < entries.length; i++) {
      const [idx, tileKey, markKey] = entries[i];
      const tile = tiles[idx];
      if (!tile) continue;
      const center = map.cells[map.cellIndex.get(tileKey)]?.center || null;
      const item = {tile, tileKey, markKey, center};
      byIndex[idx] = item;
      wanted.push(item);
    }
    map.markKeys = {
      state,
      visible: frame.visible,
      about: seenBy,
      wanted,
      context: {
        campSet: new Set(mr.campKeys || []),
        cityTiles: new Set(mr.cityKeys || []),
        districtBuildings: new Map(mr.districtBuildingEntries || []),
      },
      tiles,
      turn: state.turn || 0,
      held,
      disasters: new Map(mr.disasterEntries || []),
      byIndex,
      indexByKey,
      falloutIndices: new Set(mr.falloutIndices || []),
      looks: mr.looks,
      _workerMarkEpoch: mr.markEpoch,
    };
    wb.markEpoch = mr.markEpoch;
    wb.stats.markKeyCommits++;
    return true;
  }
  return false;
}

function workerGroundBakePlanWhole(st, map, frame, worldKey, groundKey, signature, faceSize, mode, held, spectator, nextVisible) {
  if (faceSize > WORKER_GROUND_BAKE_WHOLE_MAX_FACE) return null;
  const deferLean = typeof leanEffects === "function" && leanEffects() && Boolean(frame.basis?.out);
  const deferBudget = Boolean(frame.basis?.out) && faceSize >= WORKER_GROUND_BAKE_WHOLE_MAX_FACE;
  const defer = deferLean || deferBudget;
  const patches = [];
  const deferredSquares = [];
  for (let face = 0; face < 6; face++) {
    const squares = planetGpuMapSquares(faceSize).filter(sq => sq.face === face);
    if (defer && !squares.some(sq => planetGpuMapSquareShows(sq, frame))) {
      for (const sq of squares) deferredSquares.push(sq);
      continue;
    }
    patches.push({face, patchIndex: patches.length});
  }
  if (!patches.length) return null;
  if (patches.length * faceSize * faceSize * 4 > WORKER_GROUND_BAKE_MAX_TRANSIT_BYTES) return null;
  const k = 2 * faceSize / (Math.PI * frame.radius);
  const painter = {
    ...frame,
    radius: frame.radius,
    scale: frame.scale,
  };
  return {
    mode,
    whole: true,
    st,
    map,
    worldKey,
    groundKey,
    signature,
    faceSize,
    radius: frame.radius,
    k,
    painter,
    patches,
    deferredSquares,
    tiles: st.map.tiles,
    turn: st.turn,
    held,
    spectator,
    visibleList: spectator ? null : [...nextVisible],
    markRequest: workerGroundBakeBuildMarkRequest(st, map, spectator),
  };
}

function workerGroundBakePlanClose(st, map, frame, worldKey, groundKey, signature, held, spectator, nextVisible, settling) {
  const close = map.close;
  if (!close || close.ground !== groundKey || close.planet !== map.planet || close.signature !== signature)
    return null;
  const serves = frame.radius / close.radius * PLANET_GPU_CLOSE_STRETCH >= 1;
  const fits = Math.abs(frame.radius / close.radius - 1) <= PLANET_GPU_MAP_REBAKE_DRIFT;
  if (!serves || (!fits && !(settling && frame.radius / close.radius <= PLANET_GPU_CLOSE_STRETCH)))
    return null;
  const isCurrent = close.tiles === st.map.tiles && close.turn === st.turn && close.held === held &&
    (spectator || close.visible === nextVisible);
  const getTile = workerGroundBakeNextTmap(st.map.tiles);
  const dirty = isCurrent ? new Set() : workerGroundBakeDirtyCells(map, close, st, getTile, spectator, nextVisible);
  const k = 2 * close.faceSize / (Math.PI * close.radius);
  const half = close.faceSize / 2;
  const boxes = [];
  const patches = [];
  const dirtyPatches = [];
  const evictSquares = [];
  if (dirty.size) {
    for (const square of close.places.keys()) {
      const {face} = square;
      const geometry = planetGpuMapFaceGeometry(map, close, face);
      const pad = geometry.reach * PLANET_GPU_MAP_INK_REACH;
      boxes[face] ||= [...dirty].map(index => geometry.byIndex.get(index)?.box).filter(Boolean).map(box => [
        Math.floor(half + (box[0] - pad) * k),
        Math.floor(half + (box[1] - pad) * k),
        Math.ceil(half + (box[2] + pad) * k),
        Math.ceil(half + (box[3] + pad) * k),
      ]);
      const x = square.a * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER;
      const y = square.b * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER;
      const spots = [];
      for (const box of boxes[face]) {
        const x0 = Math.max(x, box[0]), y0 = Math.max(y, box[1]);
        const x1 = Math.min(x + PLANET_GPU_CLOSE_SLOT, box[2]);
        const y1 = Math.min(y + PLANET_GPU_CLOSE_SLOT, box[3]);
        if (x1 > x0 && y1 > y0) planetGpuMapJoinRect(spots, {x0, y0, x1, y1});
      }
      if (!spots.length) continue;
      if (!planetGpuCloseShows(square, frame)) { evictSquares.push(square); continue; }
      const slot = close.places.get(square);
      for (const spot of spots) {
        const patchIndex = patches.length;
        patches.push({
          face,
          rect: spot,
          at: [
            (slot % close.columns) * PLANET_GPU_CLOSE_SLOT + spot.x0 - x,
            Math.floor(slot / close.columns) * PLANET_GPU_CLOSE_SLOT + spot.y0 - y,
          ],
          patchIndex,
        });
        dirtyPatches.push({square, slot, patchIndex});
      }
    }
  }
  const fillSquares = [];
  const squares = planetGpuMapSquares(close.side * PLANET_GPU_MAP_SQUARE);
  const simFree = close.free.slice();
  for (const square of squares) {
    if (fillSquares.length >= WORKER_GROUND_BAKE_CLOSE_FILL_CAP || !simFree.length) break;
    if (close.places.has(square) || !planetGpuCloseShows(square, frame)) continue;
    const slot = simFree.pop();
    const x = square.a * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER;
    const y = square.b * PLANET_GPU_CLOSE_PITCH - PLANET_GPU_CLOSE_GUTTER;
    const patchIndex = patches.length;
    patches.push({
      face: square.face,
      rect: {x0: x, y0: y, x1: x + PLANET_GPU_CLOSE_SLOT, y1: y + PLANET_GPU_CLOSE_SLOT},
      at: [
        (slot % close.columns) * PLANET_GPU_CLOSE_SLOT,
        Math.floor(slot / close.columns) * PLANET_GPU_CLOSE_SLOT,
      ],
      patchIndex,
    });
    fillSquares.push({square, slot, patchIndex});
  }
  if (!patches.length) return null;
  const painter = planetGpuMapPainterFrame(close, frame);
  return {
    mode: "close",
    whole: false,
    st,
    map,
    close,
    places: new Map(close.places),
    prevTiles: close.tiles,
    prevTurn: close.turn,
    worldKey,
    groundKey,
    signature,
    faceSize: close.faceSize,
    radius: close.radius,
    k,
    painter,
    patches,
    dirtyPatches,
    fillSquares,
    evictSquares,
    tiles: st.map.tiles,
    turn: st.turn,
    held,
    spectator,
    visibleList: spectator ? null : [...nextVisible],
    markRequest: workerGroundBakeBuildMarkRequest(st, map, spectator),
  };
}

function workerGroundBakePlan(st) {
  if (!state || !st || !st.map || !Array.isArray(st.map.tiles)) return null;
  if (st.seed !== state.seed || st.turn < state.turn || st.view_player !== state.view_player) return null;
  if (typeof gameFinished === "function" && gameFinished(st)) return null;
  if (st.nuclear_strikes?.length || st.blasts?.length) return null;
  if (!PLANET_GPU_MAP || typeof planetMap !== "function" || !planetMap()) return null;
  if (typeof planetReady !== "function" || !planetReady()) return null;
  if (typeof tetraNetIsOpen === "function" && tetraNetIsOpen()) return null;
  const gpu = PLANET_GPU;
  if (!gpu || gpu.lost || gpu.soft || !gpu.map) return null;
  const map = gpu.map, bake = map.bake;
  if (map.planet !== PLANET) return null;
  const camera = planetCamera();
  if (planetGpuMapDeclines(camera)) return null;
  const scale = cam.scale, radius = camera.radius * scale;
  const [centerX, centerY] = planetEarthCenter(radius);
  if (!skyOnCanvas({x: centerX, y: centerY, r: radius})) return null;
  const spectator = !Number.isInteger(st.view_player);
  const basis = planetViewBasis(camera);
  const reach = camera.chart ? planetStageReach(centerX, centerY) : 0;
  const nextVisible = spectator
    ? null
    : new Set((st.turn_visible || st.visible || []).map(key));
  const frame = {
    scale, radius, visible: nextVisible, spectator, centerX, centerY, basis, lens: "",
    sheet: reach ? Math.max(planetChartHorizon(camera, scale, reach), planetChartAntipodeFloor()) : null,
  };
  const worldKey = [st.seed, DPR].join("|");
  const groundKey = [worldKey, spectator, st.view_player ?? ""].join("|");
  const signature = [groundKey, scale > PLANET_STRATEGIC_DETAIL_SCALE, radius >= SKY_MARKERS].join("|");
  const most = typeof leanEffects === "function" && leanEffects() ? Math.min(map.maxCube, 1024) : map.maxCube;
  const sharp = planetGpuMapFaceSize(radius);
  const far = sharp > most;
  const held = typeof falloutHeld !== "undefined" ? falloutHeld : new Set();

  if (far) {
    const settling = planetGpuMapSettling(map);
    return workerGroundBakePlanClose(st, map, frame, worldKey, groundKey, signature, held, spectator, nextVisible, settling);
  }

  const drawn = bake ? radius / bake.radius : 0;
  const standsIn = Boolean(bake) && bake.ground !== groundKey && bake.world === worldKey &&
    drawn <= PLANET_GPU_MAP_MOVING_STRETCH && drawn * PLANET_GPU_MAP_MOVING_SHRINK >= 1 &&
    (viewChanging || map.ahead?.ground === groundKey);
  if (standsIn) return null;

  const whole = !bake || bake.ground !== groundKey;
  const moving = !whole && planetGpuMapSettling(map);
  const keeps = moving && typeof PLANET_GPU_MAP_KEPT_DRIFT === "number" &&
    Math.abs(radius / map.keptRadius - 1) <= PLANET_GPU_MAP_KEPT_DRIFT &&
    performance.now() - map.keptSince >= PLANET_GPU_MAP_KEPT_MS;
  const settling = moving && !keeps;
  const faceSize = settling ? Math.max(256, Math.min(most, sharp / 2)) : sharp;
  if (whole) {
    return workerGroundBakePlanWhole(st, map, frame, worldKey, groundKey, signature, faceSize, "whole", held, spectator, nextVisible);
  }

  const drift = radius / bake.radius;
  const renew = bake.signature !== signature || (settling
    ? (drift > 1 + PLANET_GPU_MAP_MOVING_DRIFT || drift * PLANET_GPU_MAP_MOVING_STRETCH < 1)
    : keeps ? Math.max(drift, 1 / drift) > 1 + PLANET_GPU_MAP_MOVING_DRIFT || 2 * bake.faceSize <= faceSize
    : Math.abs(drift - 1) > PLANET_GPU_MAP_REBAKE_DRIFT || faceSize !== bake.faceSize);
  // The page makes that one itself, a few squares a picture and without a turn
  // waiting: it was ready before the worker's six times in seven.
  if (renew) return null;
  if (drift > PLANET_GPU_MAP_MOVING_STRETCH || drift * PLANET_GPU_MAP_MOVING_SHRINK < 1) return null;

  const isCurrent = bake.tiles === st.map.tiles && bake.turn === st.turn && bake.held === held &&
    (spectator || bake.visible === nextVisible);
  const getTile = workerGroundBakeNextTmap(st.map.tiles);
  const dirty = isCurrent ? new Set() : workerGroundBakeDirtyCells(map, bake, st, getTile, spectator, nextVisible);

  // Compute owed deferral without mutating bake.owed until commit.
  const nextOwed = new Set();
  const out = frame.basis?.out;
  const away = planetGpuMapDueAt(map, frame) - PLANET_GPU_MAP_NEARLY_DUE;
  if (out && away > -1) {
    if (bake.owed) for (const idx of bake.owed) dirty.add(idx);
    for (const idx of [...dirty]) {
      if (planetGpuMapFacing(map, idx, out) < away) {
        nextOwed.add(idx);
        dirty.delete(idx);
      }
    }
  } else if (bake.owed) {
    for (const idx of bake.owed) dirty.add(idx);
  }

  const size = bake.faceSize;
  const k = 2 * size / (Math.PI * bake.radius);
  const patches = [];
  const pending = new Set(bake.pending);   // the squares that wait for the stage to turn to them, after this turn

  if (dirty.size) {
    for (let face = 0; face < 6; face++) {
      const squares = planetGpuMapSquares(size).filter(sq => sq.face === face && !bake.pending.has(sq));
      if (!squares.length) continue;
      const geometry = planetGpuMapFaceGeometry(map, bake, face);
      const rects = planetGpuMapDirtyRects(geometry, dirty, size, k);
      if (rects[0] !== null) {
        for (const rect of rects) patches.push({face, rect, patchIndex: patches.length});
        continue;
      }
      const pad = geometry.reach * PLANET_GPU_MAP_INK_REACH;
      const boxes = [];
      for (const idx of dirty) { const entry = geometry.byIndex.get(idx); if (entry) boxes.push(entry.box); }
      for (const square of squares) {
        const rect = planetGpuMapSquareRect(square, size);
        if (!boxes.some(box => size / 2 + (box[2] + pad) * k > rect.x0 && size / 2 + (box[0] - pad) * k < rect.x1 &&
                               size / 2 + (box[3] + pad) * k > rect.y0 && size / 2 + (box[1] - pad) * k < rect.y1)) continue;
        if (planetGpuMapSquareShows(square, frame)) patches.push({face, rect, patchIndex: patches.length});
        else pending.add(square);
      }
    }
  }
  for (const square of bake.pending) {
    if (planetGpuMapSquareShows(square, frame)) {
      patches.push({face: square.face, rect: planetGpuMapSquareRect(square, size), patchIndex: patches.length});
      pending.delete(square);
    }
  }
  if (!patches.length) return null;

  const painter = planetGpuMapPainterFrame(bake, frame);
  return {
    mode: "patches",
    whole: false,
    st,
    map,
    worldKey,
    groundKey,
    signature,
    faceSize: size,
    radius: bake.radius,
    k,
    painter,
    patches,
    nextOwed,
    pending,
    tiles: st.map.tiles,
    turn: st.turn,
    held,
    spectator,
    visibleList: spectator ? null : [...nextVisible],
    markRequest: workerGroundBakeBuildMarkRequest(st, map, spectator),
  };
}

function workerGroundBakeTileDelta(tiles) {
  const wb = WORKER_GROUND_BAKE;
  const api = globalThis.CIVVIS_GROUND_BAKE;
  const lined = wb.syncedTiles ? tilesBefore(wb.syncedTiles, tiles) : null;
  if (lined && Array.isArray(tiles._changedIndices)) {
    const hasAdded = Array.isArray(tiles._added) && tiles._added.length > 0;
    const queued = wb.queuedTileDeltas;
    if (hasAdded && queued.length) {
      wb.queuedTileDeltas = [];
      return {tileDelta: null, tilesAdded: null, fullTiles: tiles.map(api.slimTile)};
    }
    const delta = queued.length ? queued.slice() : [];
    wb.queuedTileDeltas = [];
    for (let i = 0; i < tiles._changedIndices.length; i++) {
      const idx = tiles._changedIndices[i];
      const tile = tiles[idx], old = lined[idx];
      if (!hasAdded && !api.tileGroundOrMarkChanged(tile, old)) continue;
      const oldKey = old ? key(old.pos) : null;
      const newKey = tile ? key(tile.pos) : null;
      delta.push([idx, newKey, tile ? api.slimTile(tile) : null, oldKey !== newKey ? oldKey : null]);
    }
    return {
      tileDelta: delta,
      tilesAdded: hasAdded ? tiles._added : null,
      fullTiles: null,
    };
  }
  wb.queuedTileDeltas = [];
  return {tileDelta: null, tilesAdded: null, fullTiles: tiles.map(api.slimTile)};
}

function workerGroundBakeQueueSkippedDelta(st) {
  const wb = WORKER_GROUND_BAKE;
  if (!wb.worker || wb.syncedWorldGen !== wb.worldGen || wb.syncedSeed !== st?.seed || !wb.syncedTiles) return;
  const tiles = st?.map?.tiles;
  if (!Array.isArray(tiles) || (Array.isArray(tiles._added) && tiles._added.length)) {
    wb.queuedTileDeltas = [];
    wb.syncedTiles = null;
    return;
  }
  const lined = tilesBefore(wb.syncedTiles, tiles);
  if (!lined || !Array.isArray(tiles._changedIndices)) {
    wb.queuedTileDeltas = [];
    wb.syncedTiles = null;
    return;
  }
  const api = globalThis.CIVVIS_GROUND_BAKE;
  for (let i = 0; i < tiles._changedIndices.length; i++) {
    const idx = tiles._changedIndices[i];
    const tile = tiles[idx], old = lined[idx];
    if (!api.tileGroundOrMarkChanged(tile, old)) continue;
    const oldKey = old ? key(old.pos) : null;
    const newKey = tile ? key(tile.pos) : null;
    wb.queuedTileDeltas.push([idx, newKey, tile ? api.slimTile(tile) : null, oldKey !== newKey ? oldKey : null]);
  }
  if (wb.queuedTileDeltas.length > 500) {
    wb.queuedTileDeltas = [];
    wb.syncedTiles = null;
    return;
  }
  wb.syncedTiles = tiles;
}

// A turn's ground is asked for as the turn arrives. Asked for by the picture after
// that, and drawn by the picture after the answer, a turn cost a refresh of the
// screen more than it does without a worker. A hand on the map comes first, as in
// `specFrame`, and what is no new turn of this world is left to that.
function workerGroundBakeAhead() {
  const st = specPending, now = performance.now();
  if (!st || !state || panelsOwed || !workerGroundBakeEnabled() || st.seed !== state.seed ||
      gameFinished(st) || gameFinished(state) || samePausedSnapshot(state, st)) return;
  if (now < turnGivesWayUntil && (handOnCamera(now) || now - handDragAt < HAND_ON_CAMERA_MS)) return;
  try {
    adoptTiles(st);
    if (workerGroundBakeHold(st)) specPending = null;
    else WORKER_GROUND_BAKE.declined = st;   // not asked a second time by `specFrame`
  } catch (e) {}   // `specFrame` meets the same, and knows what to do
}

// Whether a turn waits for its ground: that is painted beside the page, which
// goes on with the turn before it and gets this one back when it is done.
function workerGroundBakeHold(st) {
  if (!workerGroundBakeEnabled()) return false;
  const wb = WORKER_GROUND_BAKE;
  const newWorld = !state || !st || st.seed !== state.seed || st.turn < state.turn;
  if (newWorld) {
    if (wb.worker || wb.pending || wb.ready) workerGroundBakeReset();
    return false;
  }
  if (wb.ready && wb.ready.st === st && wb.ready.worldGen === wb.worldGen)
    return false;
  if (wb.ready) workerGroundBakeDropReady();
  if (wb.declined === st) { wb.declined = null; return false; }

  const plan = PLANET_GPU?.map && !PLANET_GPU.soft && workerGroundBakePainters() && workerGroundBakePlan(st);
  if (!plan) {
    if (wb.pending) workerGroundBakeCancelPending();
    workerGroundBakeQueueSkippedDelta(st);
    return false;
  }

  const worker = workerGroundBakeEnsure();
  if (!worker) return false;
  if (wb.pending) workerGroundBakeCancelPending();

  const api = globalThis.CIVVIS_GROUND_BAKE;
  const map = plan.map;
  const curRules = typeof RULES !== "undefined" ? RULES : null;
  let tileDelta = null, tilesAdded = null, fullTiles = null, rulesUpdate = null;
  if (wb.syncedWorldGen !== wb.worldGen || wb.syncedPlanet !== PLANET || wb.syncedSeed !== st.seed) {
    const extracted = workerGroundBakeExtractRules();
    wb.rulesVersion++;
    worker.postMessage({
      type: "initWorld",
      worldGen: wb.worldGen,
      seed: st.seed,
      cells: map.cells.map(c => ({pos: c.pos, center: c.center, ids: c.ids, nbrs: c.nbrs})),
      corners: new Float64Array(PLANET.corners),
      cellKeys: map.cellKeys,
      trueArea: new Float64Array(map.trueArea),
      trueInradius: new Float64Array(map.trueInradius),
      faceCells: map.faceCells,
      tiles: st.map.tiles.map(api.slimTile),
      volcanoFeatures: extracted.volcanoFeatures,
      naturalWonderFeatures: extracted.naturalWonderFeatures,
      buildingSpecs: extracted.buildingSpecs,
      rulesVersion: wb.rulesVersion,
    });
    wb.syncedWorldGen = wb.worldGen;
    wb.syncedPlanet = PLANET;
    wb.syncedSeed = st.seed;
    wb.syncedTiles = st.map.tiles;
    wb.syncedCellCount = map.cells.length;
    wb.syncedFirstCell = map.cells[0] || null;
    wb.queuedTileDeltas = [];
    wb.syncedRules = curRules;
    wb.markEpoch = 0;
    if (plan.markRequest) {
      plan.markRequest.incremental = false;
      plan.markRequest.prevMarkEpoch = 0;
    }
  } else {
    ({tileDelta, tilesAdded, fullTiles} = workerGroundBakeTileDelta(st.map.tiles));
    wb.syncedTiles = st.map.tiles;
    if (curRules !== wb.syncedRules) {
      const extracted = workerGroundBakeExtractRules();
      wb.rulesVersion++;
      wb.syncedRules = curRules;
      rulesUpdate = {...extracted, rulesVersion: wb.rulesVersion};
      if (plan.markRequest) {
        plan.markRequest.incremental = false;
        plan.markRequest.prevMarkEpoch = 0;
      }
    }
  }

  const bakeSeq = ++wb.bakeSeq;
  const worldGen = wb.worldGen;
  const timer = setTimeout(() => {
    if (wb.pending && wb.pending.bakeSeq === bakeSeq && wb.pending.worldGen === worldGen)
      workerGroundBakeFail("worker bake timeout");
  }, WORKER_GROUND_BAKE_TIMEOUT_MS);

  wb.pending = {
    st,
    onto: state,
    worldGen,
    bakeSeq,
    plan,
    timer,
  };
  wb.stats.dispatched++;

  try {
    worker.postMessage({
      type: "bakePatches",
      worldGen,
      bakeSeq,
      turn: st.turn,
      seed: st.seed,
      mode: plan.mode,
      tileDelta,
      tilesAdded,
      fullTiles,
      rulesUpdate,
      palette: workerGroundBakeBuildPalette(st),
      env: {
        scale: plan.painter.scale,
        radius: plan.painter.radius,
        turn: st.turn || 0,
        spectator: plan.spectator,
        visible: plan.visibleList,
        empireLens: mapLens === "empire",
        roadProminence: roadProminence(),
        falloutHeld: plan.held && plan.held.size ? [...plan.held] : null,
      },
      size: plan.faceSize,
      k: plan.k,
      whole: Boolean(plan.whole),
      patches: plan.patches,
      markRequest: plan.markRequest || null,
    });
    if (typeof PLANET_MINI_INDEX !== "undefined" && PLANET_MINI_INDEX && !PLANET_MINI_INDEX.look) {
      workerGroundBakeRequestMiniLook(PLANET_MINI_INDEX);
    }
  } catch (err) {
    workerGroundBakeFail(err && err.message ? err.message : err);
    return false;
  }
  return true;
}

function workerGroundBakeUploadWholeFaces(gl, map, ready, size) {
  const paintedFaces = new Set();
  if (map.readOut) {
    const canvas = map.faceCanvas, g = map.faceContext;
    if (canvas.width !== size || canvas.height !== size) {
      canvas.width = size;
      canvas.height = size;
    }
    for (let i = 0; i < ready.placements.length; i++) {
      const {face, bitmapIndex} = ready.placements[i];
      const bitmap = ready.bitmaps[bitmapIndex || 0];
      g.setTransform(1, 0, 0, 1, 0, 0);
      g.globalAlpha = 1;
      g.clearRect(0, 0, size, size);
      g.drawImage(bitmap, 0, 0, size, size);
      gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE,
                    g.getImageData(0, 0, size, size));
      paintedFaces.add(face);
    }
  } else {
    for (let i = 0; i < ready.placements.length; i++) {
      const {face, bitmapIndex} = ready.placements[i];
      const bitmap = ready.bitmaps[bitmapIndex || 0];
      gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
      paintedFaces.add(face);
    }
  }
  for (let face = 0; face < 6; face++) {
    if (!paintedFaces.has(face)) {
      gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + face, 0, gl.RGBA, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    }
  }
  return paintedFaces.size;
}

function workerGroundBakeApplyClose(gl, map, close, frame) {
  const wb = WORKER_GROUND_BAKE;
  const ready = wb.ready;
  if (!ready || ready.st !== state || ready.worldGen !== wb.worldGen) return false;
  const plan = ready.plan;
  if (plan.mode !== "close" || ready.whole) return false;
  const held = typeof falloutHeld !== "undefined" ? falloutHeld : new Set();
  if (plan.close !== close || close.tiles !== plan.prevTiles || close.turn !== plan.prevTurn ||
      plan.signature !== close.signature || plan.tiles !== state.map.tiles ||
      plan.turn !== state.turn || plan.held !== held ||
      plan.spectator !== Boolean(frame.spectator)) {
    workerGroundBakeDropReady();
    return false;
  }
  try {
    // One that came round meanwhile shows the turn before: it is painted once more.
    for (const [square, slot] of [...close.places])
      if (plan.places.get(square) !== slot) planetGpuClosePut(close, square, -1);
    for (let i = 0; i < plan.evictSquares.length; i++) {
      const sq = plan.evictSquares[i];
      if (close.places.has(sq) && !planetGpuCloseShows(sq, frame)) {
        planetGpuClosePut(close, sq, -1);
      }
    }
    const approved = new Set();
    for (let i = 0; i < plan.dirtyPatches.length; i++) {
      const {square, slot, patchIndex} = plan.dirtyPatches[i];
      if (close.places.get(square) === slot) approved.add(patchIndex);
    }
    for (let i = 0; i < plan.fillSquares.length; i++) {
      const {square, slot, patchIndex} = plan.fillSquares[i];
      if (close.places.has(square)) continue;
      const freeIdx = close.free.indexOf(slot);
      if (freeIdx < 0) continue;
      close.free.splice(freeIdx, 1);
      planetGpuClosePut(close, square, slot);
      approved.add(patchIndex);
    }
    let uploaded = 0;
    gl.bindTexture(gl.TEXTURE_2D, close.ink);
    if (map.readOut) {
      const canvas = map.patchCanvas, g = map.patchContext;
      for (let i = 0; i < ready.placements.length; i++) {
        const p = ready.placements[i];
        if (!approved.has(p.patchIndex) || !p.at) continue;
        const bitmap = ready.bitmaps[p.bitmapIndex || 0];
        if (canvas.width < p.width || canvas.height < p.height) {
          canvas.width = Math.max(canvas.width, p.width);
          canvas.height = Math.max(canvas.height, p.height);
        }
        g.setTransform(1, 0, 0, 1, 0, 0);
        g.globalAlpha = 1;
        g.clearRect(0, 0, p.width, p.height);
        g.drawImage(bitmap, p.x, p.y, p.width, p.height, 0, 0, p.width, p.height);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, p.at[0], p.at[1], gl.RGBA, gl.UNSIGNED_BYTE,
                         g.getImageData(0, 0, p.width, p.height));
        uploaded++;
      }
    } else {
      for (let i = 0; i < ready.placements.length; i++) {
        const p = ready.placements[i];
        if (!approved.has(p.patchIndex) || !p.at) continue;
        const bitmap = ready.bitmaps[p.bitmapIndex || 0];
        gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, p.x);
        gl.pixelStorei(gl.UNPACK_SKIP_ROWS, p.y);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, p.at[0], p.at[1], p.width, p.height,
                         gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
        uploaded++;
      }
      gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, 0);
      gl.pixelStorei(gl.UNPACK_SKIP_ROWS, 0);
    }
    if (uploaded) close.stale = true;
    close.tiles = state.map.tiles;
    close.turn = state.turn;
    close.held = held;
    close.visible = frame.visible;
    workerGroundBakeApplyMarkKeys(map, frame, ready);
    wb.stats.closeBakes++;
    wb.stats.uploadedPatches += uploaded;
    PLANET_GPU_MAP_STATS.faceBakes += uploaded;
    return true;
  } finally {
    if (map.patchCanvas.width * map.patchCanvas.height > 262144)
      map.patchCanvas.width = map.patchCanvas.height = 1;
    workerGroundBakeDropReady();
  }
}

function workerGroundBakeApply(gl, map, bake, frame, whole = false) {
  const wb = WORKER_GROUND_BAKE;
  const ready = wb.ready;
  if (!ready || ready.st !== state || ready.worldGen !== wb.worldGen) return false;
  const plan = ready.plan;
  const held = typeof falloutHeld !== "undefined" ? falloutHeld : new Set();
  if (whole) {
    if (plan.mode !== "whole" || !ready.whole ||
        plan.faceSize !== bake.faceSize || Math.abs(plan.radius - bake.radius) > 1e-6 ||
        plan.signature !== bake.signature || plan.tiles !== state.map.tiles ||
        plan.turn !== state.turn || plan.held !== held ||
        plan.spectator !== Boolean(frame.spectator)) {
      workerGroundBakeDropReady();
      return false;
    }
    try {
      const uploaded = workerGroundBakeUploadWholeFaces(gl, map, ready, bake.faceSize);
      for (const sq of plan.deferredSquares || []) bake.pending.add(sq);
      bake.tiles = state.map.tiles;
      bake.turn = state.turn;
      bake.held = held;
      bake.visible = frame.visible;
      workerGroundBakeApplyMarkKeys(map, frame, ready);
      wb.stats.wholeBakes++;
      wb.stats.uploadedPatches += uploaded;
      return true;
    } finally {
      workerGroundBakeDropReady();
    }
  }
  if (plan.mode !== "patches" || ready.whole ||
      plan.faceSize !== bake.faceSize || plan.radius !== bake.radius ||
      plan.signature !== bake.signature || plan.tiles !== state.map.tiles ||
      plan.turn !== state.turn || plan.held !== held ||
      plan.spectator !== Boolean(frame.spectator)) {
    workerGroundBakeDropReady();
    return false;
  }
  try {
    if (map.readOut) {
      const canvas = map.patchCanvas, g = map.patchContext;
      for (let i = 0; i < ready.placements.length; i++) {
        const {face, rect, x, y, width, height, wholeFace, bitmapIndex} = ready.placements[i];
        const bitmap = ready.bitmaps[bitmapIndex || 0];
        const target = gl.TEXTURE_CUBE_MAP_POSITIVE_X + face;
        if (wholeFace) {
          gl.texImage2D(target, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
          continue;
        }
        if (canvas.width < width || canvas.height < height) {
          canvas.width = Math.max(canvas.width, width);
          canvas.height = Math.max(canvas.height, height);
        }
        g.setTransform(1, 0, 0, 1, 0, 0);
        g.globalAlpha = 1;
        g.clearRect(0, 0, width, height);
        g.drawImage(bitmap, x, y, width, height, 0, 0, width, height);
        gl.texSubImage2D(target, 0, rect.x0, rect.y0, gl.RGBA, gl.UNSIGNED_BYTE,
                         g.getImageData(0, 0, width, height));
      }
    } else {
      for (let i = 0; i < ready.placements.length; i++) {
        const {face, rect, x, y, width, height, wholeFace, bitmapIndex} = ready.placements[i];
        const bitmap = ready.bitmaps[bitmapIndex || 0];
        const target = gl.TEXTURE_CUBE_MAP_POSITIVE_X + face;
        if (wholeFace) {
          gl.texImage2D(target, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
          continue;
        }
        gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, x);
        gl.pixelStorei(gl.UNPACK_SKIP_ROWS, y);
        gl.texSubImage2D(target, 0, rect.x0, rect.y0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
      }
      gl.pixelStorei(gl.UNPACK_SKIP_PIXELS, 0);
      gl.pixelStorei(gl.UNPACK_SKIP_ROWS, 0);
    }
    // What the stage turned to meanwhile was painted as it was the turn before, and
    // waits again: `bake.owed` and `bake.pending` are as they were when this was asked for.
    bake.owed = plan.nextOwed;
    bake.pending = plan.pending;
    bake.tiles = state.map.tiles;
    bake.turn = state.turn;
    bake.held = held;
    bake.visible = frame.visible;
    workerGroundBakeApplyMarkKeys(map, frame, ready);
    wb.stats.uploadedPatches += ready.placements.length;
    return true;
  } finally {
    workerGroundBakeDropReady();
  }
}
