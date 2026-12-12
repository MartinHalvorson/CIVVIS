"use strict";
// The player standings' own figures and headings, carved out of app.js so the
// renderer stays under the size a client script is held to
// (`tools/test_web_assets.py`).
//
// ⚠ THIS SCRIPT IS LOADED BEFORE app.js, for the reason app_palette.js gives
// at length: every script the page loads shares one global scope, and a name
// moved EARLIER can never be read before its declaration has run. Nothing
// here runs app.js code at load: `exactStat` and `PLAYER_HUD_HEAD_LABELS` are
// read only when the standings are drawn or a heading is hovered.
//
// Four of the columns are per-city averages (operator 2026-11-26: "in the
// player hud, to the right of city let's track avg loyalty. to the right of
// pop, lets track avg housing surplus. . to the right of food, lets track avg
// happiness. have all default on", then "lets change food to avg food
// surplus"). `src/obs.rs` sends them on each player: `avg_loyalty_per_turn`,
// `avg_housing_surplus`, `avg_food_surplus` and `avg_amenity_surplus`
// (happiness is amenities over need, the number Civ VI's moods are cut from).
// LOY is the change in loyalty a turn, signed, not the loyalty itself
// (operator 2026-11-26: "loy should be the avg change in loyalty (often like
// +20 or +5 ot -7). avg of those").
// FOOD keeps its key, so a saved layout or sort carries over to the new figure.

// Values move every turn. The headings and the controls between them only
// change when the visible columns, sort or viewing seat do. Patch that row
// separately so the HTML parser never has to rebuild it just to compare it.
const playerHudHeadingHtml = new WeakMap();
function syncPlayerHudHeading(hud, markup) {
  const heading = hud.querySelector(".ribbon-stat-heading");
  if (!heading || playerHudHeadingHtml.get(heading) === markup) return;
  patchHudMarkup(heading, markup);
  playerHudHeadingHtml.set(heading, markup);
}

// One bar per seam between two adjacent flexible columns. A fixed track such
// as Watch-as owns no bar of its own: the bar on its left edge belongs to the
// boundary before it and trades width between its flexible neighbors, exactly
// as the old two-block layout drew that seam on Leader's edge.
function playerHudColumnSeams() {
  const seams = [];
  let left = null;
  for (const right of visiblePlayerHudColumns()) {
    if (right.fixed) continue;
    if (left) seams.push({left, right, index: seams.length});
    left = right;
  }
  return seams;
}

// A change of columns changes the bars that stand between them.
function playerHudColumnGrips() {
  return `<div class="hud-col-grips">` + playerHudColumnSeams().map(seam =>
    `<button class="hud-col-grip" type="button" data-hud-column-seam="${seam.index}" ` +
    `role="separator" aria-orientation="vertical" aria-valuemin="0" aria-valuemax="100" ` +
    `title="Drag to divide ${seam.left.label} and ${seam.right.label} · ` +
    `arrow keys also move it · double-click to fit ${seam.left.label} to its contents · ` +
    `Home resets the pair" ` +
    `aria-label="Width divider between the ${seam.left.label} and ${seam.right.label} ` +
    `columns; drag or use the arrow keys"></button>`).join("") + `</div>`;
}

// The heading can change width when the deck or the victory rail folds,
// even if the list of players stays the same height. Watch both boxes.
// Re-observing either asks for another initial size report, which would
// repeat the column measurements on each turn that updates a score.
let observedPlayerRibbon = null, observedPlayerHeading = null;
function observePlayerRibbon() {
  if (!playerRibbonSizeObserver) return;
  const hud = document.getElementById("playerhud");
  const ribbon = hud?.querySelector(".diplomacy-ribbon") ?? null;
  const heading = hud?.querySelector(".ribbon-stat-heading") ?? null;
  if (ribbon === observedPlayerRibbon && heading === observedPlayerHeading) return;
  playerRibbonSizeObserver.disconnect();
  observedPlayerRibbon = ribbon;
  observedPlayerHeading = heading;
  if (ribbon) playerRibbonSizeObserver.observe(ribbon);
  if (heading) playerRibbonSizeObserver.observe(heading);
}

// Every unit a civilization fields, of any kind. A world that does not say —
// a replay recorded before the count existed, or a mirrored game whose host
// has not sent one — has no figure, which is not the same as having no units.
function playerUnitCount(player) {
  const count = player.unit_count;
  return count === null || count === undefined || !Number.isFinite(+count) ? null : +count;
}

function unitCountTitle(player) {
  const count = playerUnitCount(player);
  if (count === null) return "Units fielded: not reported";
  const military = player.military_unit_count;
  return `Units fielded: ${exactStat(count)}` +
    (military === null || military === undefined ? "" : ` · ${exactStat(military)} military`);
}

// The per-city averages (LOY, HOUS, FOOD, HAP) keep one decimal below ten,
// where a whole number would flatten +0.4 and +1.4 alike, and a surplus says
// its sign. A figure this view is not shown, a rival's loyalty under fog or a
// mirrored game's, is a dash: it is not a zero.
const PLAYER_HUD_AVERAGES = new Set(["loyalty", "housing", "food", "happiness"]);
function averageStat(value) {
  return value === null || value === undefined || !Number.isFinite(+value) ? null : +value;
}
function ribbonAverage(kind, value) {
  if (value === null) return "—";
  const text = Math.abs(value) < 10 ? value.toFixed(1).replace(/\.0$/, "") : String(Math.round(value));
  return value > 0 ? `+${text}` : text;
}
function averageTitle(name, value, signed = true) {
  const n = averageStat(value);
  return n === null ? `${name}: not shown to this view`
    : `${name}: ${signed && n > 0 ? "+" : ""}${n} per city`;
}
// P10 HAP: the tenth percentile of the civ's city happiness (amenities over
// need), and its cell points at the city standing there (operator 2026-11-26:
// "change min hap to p10 hap", after "to the left of hap, add min hap which is
// the least happy city. clicking on a civ's min hap should point at that's civs
// least happy city"). The engine reads the percentile and names the city
// (`tenth_percentile` in src/obs.rs). The cell answers with the `city` action
// the city list's names use (`focusHudCity`): the map goes to the city and the
// spectator's side panel opens on it. A view that is not shown the city, or a
// page that has not got it, keeps the watch action every other figure has.
function p10HappinessCity(player) {
  const id = player.p10_amenity_city;
  return Number.isInteger(id) ? (state?.cities || []).find(city => city.id === id) || null : null;
}
function p10HappinessRow(key, player) {
  const value = averageStat(player.p10_amenity_surplus), city = p10HappinessCity(player);
  return [key, "P10 HAP", value, value === null ? "10th percentile happiness: not shown to this view"
    : `10th percentile happiness: ${value > 0 ? "+" : ""}${value} amenities over need · ${city?.name || "a city"} stands there`];
}
function p10HappinessCell(player, value, label, isLeader) {
  const city = p10HappinessCity(player), civ = escapeAttr(player.civ);
  const [action, verb] = city
    ? [`data-hud-action="city" data-hud-city="${city.id}"`, `Go to ${escapeAttr(city.name || "the city")}`]
    : [`data-hud-action="watch"`, `Watch ${civ}`];
  return `<button class="ribbon-stat p10_happiness${isLeader ? " category-leader" : ""}" data-hud-col="p10_happiness" ` +
    `${action} data-hud-civ="${player.id}" title="${escapeAttr(label)} · ${verb}" ` +
    `aria-label="${escapeAttr(label)}; ${verb.toLowerCase()}"><b>${ribbonAverage("p10_happiness", value)}</b></button>`;
}

// One standings row for an average: [key, heading, figure, tooltip].
function averageRow(key, label, value, name, signed = true, extra = "") {
  return [key, label, averageStat(value), averageTitle(name, value, signed) + extra];
}

// What each figure means, in a sentence, shown in a box under its heading
// while the pointer rests there or the heading has focus (operator
// 2026-11-26: "we might need to have expand on hover explanations. keep the
// explanations short and simple though").
const PLAYER_HUD_HEAD_EXPLAIN = {
  cities:"How many cities this civ holds.",
  loyalty:"Average change in its cities' loyalty per turn. Below 0, cities slide toward breaking away.",
  population:"Citizens across all its cities.",
  housing:"Average spare housing per city. Near 0 or below, cities grow slowly.",
  food:"Average food left per city after feeding its citizens. More means faster growth.",
  p10_happiness:"Happiness near the bottom of its cities (10th percentile), so one unhappy city does not set it. Click a cell to go to the city there.",
  happiness:"Average amenities beyond what each city needs. 3 or more is happy; below 0 hurts.",
  production:"Production per turn, all cities.", science:"Science per turn.",
  culture:"Culture per turn.", tourism:"Tourism per turn: its culture's pull on other civs.",
  faith:"Faith per turn. * means it founded a religion.", gold:"Gold per turn after costs.",
  units:"Units it fields, of every kind.", military:"Strength of its fighting units.",
  nukes:"Nuclear weapons it holds.", suzerain:"City-states that follow it as suzerain.",
  wonders:"World wonders it holds.", score:"Game score.",
};
let hudExplainTimer = 0;
function hudExplainBox() {
  let box = document.getElementById("hudexplain");
  if (!box) {
    box = Object.assign(document.createElement("div"), {id:"hudexplain", hidden:true});
    box.setAttribute("role", "tooltip");
    document.body.append(box);
  }
  return box;
}
function hideHudExplain() {
  clearTimeout(hudExplainTimer);
  const box = document.getElementById("hudexplain");
  if (box) box.hidden = true;
}
function showHudExplain(head) {
  const key = head.dataset.hudCol, text = PLAYER_HUD_HEAD_EXPLAIN[key];
  if (!text || !head.isConnected) return hideHudExplain();
  const box = hudExplainBox();
  box.innerHTML = `<b>${PLAYER_HUD_HEAD_LABELS[key][1]}</b>${text}<small>Click to sort · drag to move</small>`;
  box.hidden = false;
  const at = head.getBoundingClientRect(), width = box.offsetWidth;
  box.style.left = `${Math.max(6, Math.min(at.left, innerWidth - width - 6))}px`;
  box.style.top = `${at.bottom + 4}px`;
}
const hudExplainHead = event => event.target?.closest?.("#playerhud .hud-head-stat[data-hud-col]");
document.addEventListener("pointerover", event => {
  const head = hudExplainHead(event);
  if (!head || head.contains(event.relatedTarget)) return;
  clearTimeout(hudExplainTimer);
  hudExplainTimer = setTimeout(() => showHudExplain(head), 120);
});
document.addEventListener("pointerout", event => {
  const head = hudExplainHead(event);
  if (head && !head.contains(event.relatedTarget)) hideHudExplain();
});
document.addEventListener("focusin", event => {
  const head = hudExplainHead(event);
  if (head) showHudExplain(head); else hideHudExplain();
});
document.addEventListener("focusout", event => { if (hudExplainHead(event)) hideHudExplain(); });
document.addEventListener("pointerdown", hideHudExplain, true);
addEventListener("scroll", hideHudExplain, true);

// --------------------------------------------- a live game shows its standings
// The mirror of a live Firaxis game ("Mode: Firaxis Civ VI Testing" on the
// turn plate) shows the player standings and the victory tracker whatever
// this browser last chose (operator 2026-12-11: "please show player hud and
// victory tracker by default in testing mode"). Nobody sits at that page: it
// is a window beside the game, opened again for every game, and the overlay
// choice is kept per address, so one saved long before left that window
// showing a map and nothing about who was winning. `?display=dedicated`
// answers the same fault for the one window that is opened with it; this
// answers it for every window on a live game.
//
// Once per page, when the live status (`adoptLivePause` in app.js) first says
// a game is on. The saved choice is not written, so the simulator's own pages
// keep it, and either panel still closes for the rest of this page's life.
let liveStandingsShown = false;
function showLiveStandings() {
  if (liveStandingsShown) return;
  liveStandingsShown = true;
  const hidden = ["players", "victory"].filter(name => !OVERLAY_VISIBILITY[name]);
  if (!hidden.length) return;
  const priorFocus = currentMapFocusWorld();
  for (const name of hidden) {
    OVERLAY_VISIBILITY[name] = true;
    const checkbox = document.querySelector(`[data-overlay="${name}"]`);
    if (checkbox) checkbox.checked = true;
  }
  applyOverlayVisibility();
  // The panels take their edges of the map back, as when a person opens one.
  refitMapAreaToChrome();
  reframeCurrentMapFocus(priorFocus);
}
