"use strict";
// The main menu of the published site.
//
// civvis.ai lands on a live game of AIs, and this screen does not stand in
// front of it. It opens only when someone asks: `?menu` in the address, or
// from inside a game. Game setup in the sidebar stays the way in from the
// landing page.
//
// Nothing here builds a game. Every control writes the same setup selects the
// sidebar uses and "Begin game" calls the same `startNewSimulation()`, so the
// two ways in cannot disagree about what a game is.
//
// It is a third classic script for the same reason `app_setup.js` is a second:
// it reads shared top-level bindings (`state`, `RULES`) and helpers from the
// scripts before it, and keeping it apart keeps this work out of the renderer.

// The desktop app and the operator's exhibition tabs never show the menu:
// the shim's presence is the whole condition.
const frontDoorHost = () => !!window.CIVVIS_PUBLISHED_BUILD;
// A visitor lands on the AI game, so only the address can ask for this at load.
function frontDoorWanted() {
  return frontDoorHost() && new URLSearchParams(location.search).has("menu");
}
const fdElement = id => document.getElementById(id);
const FD_ESCAPE = text => String(text ?? "").replace(/[&<>"']/g,
  c => ({"&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;"}[c]));
let fdChoice = "";       // the leader's `pick` on the Create Game screen ("" = random)
let fdLeaderFilter = "";
// A stable hue from a civ's name: the tiles need to be told apart at a glance
// and must not change between visits. Art for fifty leaders would be better;
// this is what can be honest about being a crest and not a portrait.
function fdHue(name) {
  let hash = 0;
  for (const char of String(name)) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return hash % 360;
}
function fdMonogram(name) {
  const words = String(name).split(/\s+/).filter(Boolean);
  return (words.length > 1 ? words[0][0] + words[1][0] : words[0].slice(0, 2)).toUpperCase();
}
function fdCrest(name, size = "") {
  return `<span class="fd-crest ${size}" style="--crest:${fdHue(name)}" aria-hidden="true">` +
    `<span>${FD_ESCAPE(fdMonogram(name))}</span></span>`;
}
function fdLeaders() {
  const pools = Array.isArray(RULES?.leader_pools) ? RULES.leader_pools : [];
  const pool = pools.find(entry => entry.id === "civ6") || pools[0];
  // A civilization's other leaders follow the usual one.
  return leaderPoolEntries(pool).filter(entry => entry.available !== false)
    .sort((a, b) => a.civ.localeCompare(b.civ));
}
function fdCivRules(civ) {
  const civs = RULES?.civs;
  if (!civs) return null;
  return civs[civ] || civs[String(civ).toLowerCase()] ||
    civs[String(civ).toLowerCase().replaceAll(" ", "_")] || null;
}
// What a leader who is not the civilization's usual one can do.
function fdOtherLeader(civ, leader) {
  const pools = Array.isArray(RULES?.leader_pools) ? RULES.leader_pools : [];
  return pools.flatMap(pool => pool.other_leaders || [])
    .find(entry => entry.civ === civ && entry.leader === leader)?.note || "";
}
// Strip engine trait citations and audit-only modelling clauses from a civ/leader note.
function fdCleanAbilityNote(civ, leader = "") {
  // A note can end by citing the engine's trait ids, or by saying which part
  // of the civilization is modelled: both are for the audit and not for a
  // player. They stay in the data: its fingerprint is audited.
  // Its second line is the usual leader's.
  const other = fdOtherLeader(civ, leader);
  const whole = fdCivRules(civ)?.note || "";
  return (other ? `${whole.split("\n")[0]}\n${other}` : whole)
    .replace(/\s*\((?=[^)]*_)[A-Z0-9_ +]+\)/g, "")
    .replace(/; [^;.:]*\bis(?: not)?(?: modelled(?: yet)?)?(?=[;.]|$)/g, "");
}
function fdSplitAbility(line) {
  const trimmed = line.trim();
  const colon = trimmed.indexOf(":");
  const sentence = text => text ? text.charAt(0).toUpperCase() + text.slice(1) : "";
  return colon < 0 ? {name: "", text: sentence(trimmed)}
    : {name: trimmed.slice(0, colon).trim(), text: sentence(trimmed.slice(colon + 1).trim())};
}
// "Royal Road: +1 gold and +2 combat strength" reads better split.
function fdAbility(civ, leader = "") {
  return fdSplitAbility(fdCleanAbilityNote(civ, leader));
}
// Civilization and leader abilities sit on separate lines in the data; render each
// with its own heading instead of running the leader ability inline.
function fdAbilities(civ, leader = "") {
  return fdCleanAbilityNote(civ, leader).split("\n").map(line => line.trim()).filter(Boolean).map(fdSplitAbility);
}
function fdGameDifficulty(game) {
  const players = (game.players || []).filter(p => !p.is_minor && !p.is_barbarian).length;
  return setupDifficulty(game.difficulty, game.seat_cheat_levels, players, false) === "fair4"
    ? "No difficulty bonuses" : titleCase(game.difficulty || "");
}
function fdDifficultyNote(id) {
  if (id === "fair4") return "Both sides play without extra yields, strength, experience or starting units from difficulty.";
  const rules = RULES?.difficulties?.[id];
  if (!rules) return "";
  const edge = rules.human_combat_strength || 0;
  const prod = rules.ai_yield_pct?.production || 0;
  const sci = rules.ai_yield_pct?.science || 0;
  const combat = rules.ai_combat_strength || 0;
  const xp = rules.ai_xp_pct || 0;
  const head = Object.values(rules.ai_bonus_units || {}).reduce((sum, n) => sum + n, 0);
  // The level is what the rules hand each side; how well a rival plays is who it is.
  if (edge > 0) return `Your units fight at +${edge} strength. The rivals get no help, and play as well as at any other level.`;
  if (!prod && !sci && !combat && !xp && !head) return "An even match: nobody gets a head start.";
  const parts = [];
  if (prod) parts.push(`+${prod}% production & gold`);
  if (sci) parts.push(`+${sci}% science, culture & faith`);
  if (combat) parts.push(`+${combat} combat strength`);
  if (xp) parts.push(`+${xp}% unit XP`);
  if (head) parts.push(`${head} extra starting unit${head === 1 ? "" : "s"}`);
  return `Rivals get ${parts.join(", ")}.`;
}
// A rival of ours plays its best at Settler too, and one of them wins by turn 150 or
// so. The agent made for a first game was in Advanced setup, where nobody starting
// one looks.
const FD_FIRST_RIVALS = "wheels";
function fdRivalsNote(name, difficulty) {
  const roster = Array.isArray(RULES?.strategies) ? RULES.strategies : [];
  const row = roster.find(entry => entry.name === name), first = roster.find(entry => entry.name === FD_FIRST_RIVALS);
  if (row) return FD_ESCAPE(row.blurb || "");
  const hard = (RULES?.difficulties?.[difficulty]?.order ?? 0) > (RULES?.difficulties?.prince?.order ?? 3);
  return "Each rival goes for a victory of its own and plays as well as it can." + (first && !hard
    ? ` <div>For a first game, pick <button type="button" class="fd-link" title="Select a simpler scripted opponent built for a first game" id="fd-first-rivals">${FD_ESCAPE(first.username || first.name)}</button></div>` : "");
}
function fdSelectOptions(id) {
  return [...(fdElement(id)?.options || [])]
    .filter(option => !option.disabled && !option.hidden)
    .map(option => ({value: option.value, label: option.textContent, selected: option.selected}));
}
// A lobby select's markup for its mirror here, keeping the headings its
// options are listed under (the Map menu has four).
function fdMirrorMarkup(id) {
  const usable = option => !option.disabled && !option.hidden;
  const one = option =>
    `<option value="${FD_ESCAPE(option.value)}"${option.title ? ` title="${FD_ESCAPE(option.title)}"` : ""}${option.selected ? " selected" : ""}>${FD_ESCAPE(option.textContent)}</option>`;
  return [...(fdElement(id)?.children || [])].map(child => {
    if (child.tagName !== "OPTGROUP") return usable(child) ? one(child) : "";
    const inside = [...child.children].filter(usable).map(one).join("");
    return inside ? `<optgroup label="${FD_ESCAPE(child.label)}">${inside}</optgroup>` : "";
  }).join("");
}
function fdSet(id, value) {
  const select = fdElement(id);
  if (!select || select.value === String(value)) return;
  select.value = String(value);
  select.dispatchEvent(new Event("change", {bubbles: true}));
}
function fdShow(panel) {
  fdElement("fd-menu").hidden = panel !== "menu";
  fdElement("fd-create").hidden = panel !== "create";
  fdElement("fd-pause").hidden = panel !== "pause";
  fdElement("fd-intro").hidden = panel !== "intro";
  fdElement("frontdoor").classList.toggle("fd-centered", panel === "pause" || panel === "intro");
  const focus = {create: "fd-begin", pause: "fd-resume", intro: "fd-intro-go"}[panel] || "fd-play";
  fdElement(focus)?.focus({preventScroll: true});
}
function fdLeaderTip(entry) {
  const abilities = fdAbilities(entry.civ, entry.leader);
  const first = abilities[0];
  const preview = first ? (first.name ? `${first.name}: ${first.text}` : first.text) : "";
  return `${entry.civ} (${leaderLabel(entry)})${preview ? ` — ${preview}` : ""}`;
}
function fdRenderLeaders() {
  const grid = fdElement("fd-leaders");
  if (!grid) return;
  const needle = fdLeaderFilter.trim().toLowerCase();
  const leaders = fdLeaders().filter(entry => !needle ||
    `${entry.civ} ${entry.leader}`.toLowerCase().includes(needle));
  const tile = (pick, title, sub, crest, tip = "") =>
    `<button type="button" class="fd-leader${fdChoice === pick ? " on" : ""}" role="radio" ` +
    `aria-checked="${fdChoice === pick}" data-pick="${FD_ESCAPE(pick)}"` +
    `${tip ? ` title="${FD_ESCAPE(tip)}"` : ""}>${crest}` +
    `<span class="fd-leader-text"><b>${FD_ESCAPE(title)}</b> <small>${FD_ESCAPE(sub)}</small></span></button>`;
  grid.innerHTML =
    (needle ? "" : tile("", "Random", "Surprise me",
      `<span class="fd-crest fd-crest-random" aria-hidden="true"><span>?</span></span>`,
      "Let history pick a random civilization and leader for you")) +
    leaders.map(entry => tile(entry.pick, entry.civ, leaderLabel(entry), fdCrest(entry.civ), fdLeaderTip(entry))).join("") +
    (leaders.length ? "" : `<p class="fd-empty">No civilization matches that.</p>`);
}
function fdRenderDossier() {
  const box = fdElement("fd-dossier");
  if (!box) return;
  if (!fdChoice) {
    box.innerHTML = `<span class="fd-crest fd-crest-random fd-crest-large" aria-hidden="true"><span>?</span></span>` +
      `<div class="fd-dossier-text"><h3>Any civilization</h3>` +
      `<p class="fd-dossier-sub">History decides who you are.</p>` +
      `<p class="fd-ability">Every civilization has its own strengths. Play the hand you are dealt, or pick one from the list.</p></div>`;
    return;
  }
  const leader = fdLeaders().find(entry => entry.pick === fdChoice);
  const civ = leader?.civ || fdChoice;
  const abilities = fdAbilities(civ, leader?.leader);
  box.innerHTML = fdCrest(civ, "fd-crest-large") +
    `<div class="fd-dossier-text"><h3>${FD_ESCAPE(leader ? leaderLabel(leader) : fdChoice)}</h3>` +
    `<p class="fd-dossier-sub">leads ${FD_ESCAPE(civ)}</p>` +
    abilities.map(ability => ability.name
      ? `<p class="fd-ability"><b>${FD_ESCAPE(ability.name)}</b> ${FD_ESCAPE(ability.text)}</p>`
      : `<p class="fd-ability">${FD_ESCAPE(ability.text)}</p>`).join("") + `</div>`;
}
const FD_MIRRORS = [["fd-rivals", "rivalstrategy"], ["fd-map", "maptype"], ["fd-size", "np"], ["fd-speed", "gamespeed"]];
function fdRenderOptions() {
  const difficulty = fdElement("fd-difficulty");
  if (difficulty) {
    const options = fdSelectOptions("difficulty");
    difficulty.innerHTML = options.map(option => {
      const tip = fdDifficultyNote(option.value);
      return `<button type="button" role="radio" aria-checked="${option.selected}" ` +
        `class="fd-step${option.selected ? " on" : ""}" data-value="${FD_ESCAPE(option.value)}"` +
        `${tip ? ` title="${FD_ESCAPE(tip)}"` : ""}>` +
        `${FD_ESCAPE(option.label)}</button>`;
    }).join("");
    const chosen = options.find(option => option.selected);
    fdElement("fd-difficulty-note").textContent = chosen ? fdDifficultyNote(chosen.value) : "";
  }
  for (const [mirror, source] of FD_MIRRORS) {
    const select = fdElement(mirror);
    if (!select) continue;
    select.innerHTML = fdMirrorMarkup(source);
  }
  fdElement("fd-rivals-note").innerHTML = fdRivalsNote(fdElement("rivalstrategy").value, fdElement("difficulty").value);
}
function fdRenderCreate() {
  // The engine can still be arriving: the page paints before the module loads,
  // and everything this screen offers is read from `/rules`. Hold the button
  // and keep looking rather than offering a game with no civilizations in it.
  const begin = fdElement("fd-begin");
  begin.disabled = !RULES;
  if (!RULES) {
    begin.textContent = "Loading…";
    setTimeout(() => { if (!fdElement("fd-create").hidden) fdRenderCreate(); }, 250);
  } else begin.textContent = "Begin game";
  // The sidebar's own form holds the choices. Single player is chosen first
  // because that is what makes the leader and difficulty rows mean something.
  fdSet("humanplayers", "single");
  fdRenderLeaders();
  fdRenderDossier();
  fdRenderOptions();
}
async function fdRefreshContinue() {
  const button = fdElement("fd-continue");
  if (!button) return;
  // A game on the table is what Continue means, and it goes straight back to
  // it. Only an AI game in the background sends a player to their saves.
  if (state && !SPEC) {
    const me = state.players?.[0];
    delete button.dataset.save;
    button.hidden = false;
    fdElement("fd-continue-sub").textContent = `${me?.civ || "Your game"} · Turn ${state.turn}` +
      (state.difficulty ? ` · ${fdGameDifficulty(state)}` : "");
    return;
  }
  let saves = [];
  try { saves = (await fetchJSON("/saves", {}, 4000)).saves || []; } catch (_) { saves = []; }
  // The list comes newest first, so this is the seat they last left, whether
  // the game saved itself or they did.
  const latest = saves[0];
  button.hidden = !latest;
  if (!latest) return;
  button.dataset.save = latest.name;
  fdElement("fd-continue-sub").textContent =
    `${latest.civ ? `${latest.civ} · ` : ""}Turn ${latest.turn}` +
    (latest.difficulty ? ` · ${titleCase(latest.difficulty)}` : "");
}
function closeFrontDoor() {
  const door = fdElement("frontdoor");
  if (!door) return;
  door.hidden = true;
  document.body.classList.remove("frontdoor-open", "frontdoor-over-game");
}
function fdRefreshWatch() {
  const sub = fdElement("fd-watch-sub");
  if (!sub) return;
  const majors = Array.isArray(state?.players)
    ? state.players.filter(p => !p.is_minor && !p.is_barbarian) : [];
  const alive = majors.filter(p => !p.eliminated).length;
  const n = alive || majors.length;
  const words = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
  const label = n >= 2 ? `${words[n] || n} AIs` : "AIs";
  sub.textContent = `This game is live: ${label} playing right now`;
}
function openFrontDoor(panel = "menu") {
  const door = fdElement("frontdoor");
  if (!door) return;
  door.hidden = false;
  document.body.classList.add("frontdoor-open");
  fdRefreshWatch();
  fdRefreshContinue();
  if (panel === "create") fdRenderCreate();
  fdShow(panel);
}
// The menu a game keeps: Escape, or the top bar's menu button. Over a game the
// chrome stays where it is, because this is a pause and not a change of scene.
function openPauseMenu() {
  if (!frontDoorHost() || !state || SPEC) return false;
  fdElement("frontdoor").hidden = false;
  document.body.classList.add("frontdoor-over-game");
  fdElement("fd-sound-label").textContent = `Sound: ${soundEnabled ? "on" : "off"}`;
  fdElement("fd-save-note").textContent = "Your game also saves itself every turn";
  fdShow("pause");
  return true;
}
async function fdSaveGame() {
  const note = fdElement("fd-save-note");
  const name = `${(state.players?.[0]?.civ || "game").replace(/[^A-Za-z0-9]+/g, "-")}-turn-${state.turn}`;
  note.textContent = "Saving…";
  try {
    const done = await fetchJSON("/save", {method: "POST",
      headers: {"Content-Type": "application/json"}, body: JSON.stringify({name})});
    note.textContent = done.error ? `Could not save: ${done.error}` : `Saved as ${name}`;
  } catch (error) {
    note.textContent = `Could not save: ${error.message || error}`;
  }
}
// The first screen of a game says who you are and what you are trying to do,
// once, before the map asks for anything.
function fdShowIntro() {
  const me = state?.players?.[0];
  if (!me || SPEC || state.turn !== 1) return;
  const abilities = fdAbilities(me.civ, me.leader);
  fdElement("fd-intro-crest").innerHTML = fdCrest(me.civ, "fd-crest-large");
  fdElement("fd-intro-kicker").textContent = `${me.civ} · ${fdGameDifficulty(state)}`;
  fdElement("fd-intro-leader").textContent = me.leader || me.civ;
  fdElement("fd-intro-ability").innerHTML = abilities.map(ability =>
    `<span class="fd-ability-part">${ability.name ? `<b>${FD_ESCAPE(ability.name)}</b> ` : ""}${FD_ESCAPE(ability.text)}</span>`
  ).join(" ");
  fdElement("fd-intro-goal").textContent =
    "Found your capital, then build, research and expand. Right-click or tap a tile to move a unit." +
    (matchMedia("(hover: none)").matches ? " Press and hold a button to read what it does." : "");
  fdElement("frontdoor").hidden = false;
  document.body.classList.add("frontdoor-over-game");
  fdShow("intro");
}
async function fdBegin() {
  fdSet("humanplayers", "single");
  fdSet("leader", fdChoice);
  // A game begun here is a fresh map. The seed field is blank unless somebody
  // asked Advanced setup to replay a world, and that request was made of the
  // start control beside it, not of this door.
  fdSet("mapseed", "");
  closeFrontDoor();
  await startNewSimulation();
  fdShowIntro();
}
function frontDoorHandleEscape() {
  const door = fdElement("frontdoor");
  if (!door || door.hidden) return false;
  if (!fdElement("fd-create").hidden) fdShow("menu");
  else closeFrontDoor();
  return true;
}
function fdWire() {
  const door = fdElement("frontdoor");
  fdElement("fd-play").onclick = () => { fdRenderCreate(); fdShow("create"); };
  fdElement("fd-watch").onclick = () => closeFrontDoor();
  fdElement("fd-back").onclick = () => fdShow("menu");
  fdElement("fd-begin").onclick = fdBegin;
  fdElement("fd-resume").onclick = () => closeFrontDoor();
  fdElement("fd-intro-go").onclick = () => closeFrontDoor();
  fdElement("fd-save").onclick = fdSaveGame;
  fdElement("fd-sound").onclick = () => {
    toggleSound();
    fdElement("fd-sound-label").textContent = `Sound: ${soundEnabled ? "on" : "off"}`;
  };
  fdElement("fd-settings").onclick = () => { closeFrontDoor(); togglePanel(false); };
  fdElement("fd-exit").onclick = () => { closeFrontDoor(); openFrontDoor(); };
  fdElement("fd-continue").onclick = async () => {
    const name = fdElement("fd-continue").dataset.save;
    fdSet("humanplayers", "single");
    closeFrontDoor();
    if (name) await loadSave(name);
  };
  fdElement("fd-advanced").onclick = () => {
    fdSet("humanplayers", "single");
    fdSet("leader", fdChoice);
    closeFrontDoor();
    if (typeof togglePanel === "function") togglePanel(false);
    const setup = fdElement("setupsec");
    if (setup) {
      if (typeof openSidebarSection === "function") openSidebarSection(setup);
      else setup.open = true;
      setup.scrollIntoView?.({block: "nearest"});
    }
  };
  fdElement("fd-leaders").addEventListener("click", event => {
    const tile = event.target.closest(".fd-leader");
    if (!tile) return;
    fdChoice = tile.dataset.pick;
    fdRenderLeaders();
    fdRenderDossier();
  });
  fdElement("fd-difficulty").addEventListener("click", event => {
    const step = event.target.closest(".fd-step");
    if (!step) return;
    fdSet("difficulty", step.dataset.value);
    fdRenderOptions();
  });
  fdElement("fd-rivals-note").addEventListener("click", event => {
    if (event.target.id !== "fd-first-rivals") return;
    fdSet("rivalstrategy", FD_FIRST_RIVALS);
    fdRenderOptions();
    fdElement("fd-rivals").focus();
  });
  for (const [mirror, source] of FD_MIRRORS)
    fdElement(mirror).addEventListener("change", event => {
      fdSet(source, event.target.value);
      fdRenderOptions();
    });
  fdElement("fd-search").addEventListener("input", event => {
    fdLeaderFilter = event.target.value;
    fdRenderLeaders();
  });
  // The map's keys (1 ends a turn, arrows pan) must not fire through the menu,
  // and Escape walks back out one screen at a time.
  door.addEventListener("keydown", event => {
    event.stopPropagation();
    if (event.key !== "Escape") return;
    event.preventDefault();
    frontDoorHandleEscape();
  });
  // A brand link in the sidebar or the game menu can ask for it back later.
  document.addEventListener("click", event => {
    if (!event.target.closest?.("[data-open-front-door]")) return;
    event.preventDefault();
    openFrontDoor();
  });
}
fdWire();
// `/rules` arrives after this script runs. The option lists it fills are what
// the Create Game screen mirrors, so a first paint waits for it.
if (frontDoorWanted()) {
  document.body.classList.add("frontdoor-open");
  fdElement("frontdoor").hidden = false;
  fdRefreshWatch();
  fdShow("menu");
  fdRefreshContinue();
}
