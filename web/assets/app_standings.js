"use strict";
// The player standings' own figures and headings, carved out of app.js so the
// renderer stays under the size a client script is held to
// (`tools/test_web_assets.py`).
//
// ⚠ THIS SCRIPT IS LOADED BEFORE app.js, for the reason app_palette.js gives
// at length: every script the page loads shares one global scope, and a name
// moved EARLIER can never be read before its declaration has run. Nothing
// here runs app.js code at load: `exactStat` and `PLAYER_HUD_HEAD_LABELS` are
// read only when the standings are drawn or a heading is hovered, and the
// masthead's height helpers at the end read app.js's `PLAYER_HUD_*` constants,
// `playerHudChrome` and `SPEC` only when a draw asks for a height.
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

// A player's whole name: its level, who made its AI, which AI it is and, for
// CIVVIS, the version playing (operator 2026-12-24: "lets standardize the
// player naming format to "Lv 8 (Deity) CIVVIS HolyRoller" or "Lv 4 (Prince)
// RHAI v5.222 Beta" or "Lv 6 (Emperor) Firaxis". like that for all players").
// `strategies::player_name` writes it. `ai_username` and `player_username` stay
// the short handles, and are what a record is kept under.
function seatPlayerName(player) {
  return player?.player_username ? player.player_shown || player.player_username
    : player?.ai_player || player?.ai_username || player?.ai_name || "AI player";
}
// The same name on the two lines a row of the standings has room for: the
// level and the maker over the AI. On one line it took three columns' width.
function playerNameLines(name) {
  const cut = /^(Lv \d+ \([^)]*\)(?: CIVVIS| Human)?) (.+)$/.exec(name);
  return cut
    ? `<span class="player-line player-level">${escapeAttr(cut[1])} </span>` +
      `<span class="player-line">${escapeAttr(cut[2])}</span>`
    : escapeAttr(name);
}
function seatStrategyBlurb(player) {
  if (!player || player.player_username || typeof RULES === "undefined" || !Array.isArray(RULES?.strategies)) return "";
  const row = RULES.strategies.find(entry =>
    (player.ai_agent && entry.name === player.ai_agent) ||
    (player.ai_username && entry.username === player.ai_username));
  return row?.blurb || "";
}
function seatPlayerTitle(player) {
  const name = seatPlayerName(player);
  const blurb = seatStrategyBlurb(player);
  return [name, player?.ai_strat_label].filter(Boolean).join(" · ") + (blurb ? ` — ${blurb}` : "");
}
function seatPlayerLines(name) {
  return `<span class="diplomacy-player">${playerNameLines(name)}</span>`;
}

// Keep the strategy under CIV when Player gives way for space.
// A deliberately hidden Player column hides both. Never infer
// a controller from a nickname or the changing victory plan (ai_strategy).
function compactStrategyName(player) {
  if (!playerHudShedColumns.has("player") || playerHudHiddenColumns.has("player") || player.player_username ||
      (!metPlayer(player) && !player.mirror_standing)) return "";
  if (player.ai_controller) return player.ai_controller;
  const name = player.ai_username;
  if (!name) return "";
  if (player.ai_agent) return name;
  // Mirror handles are one word. "CIVVIS AI fix" only identifies the mod.
  return /^CIVVIS (\S+)$/.exec(name)?.[1] || "";
}

// Values move every turn. The headings and the controls between them only
// change when the visible columns, sort or viewing seat do. Patch that row
// separately so the HTML parser never has to rebuild it just to compare it.
const playerHudHeadingHtml = new WeakMap();
function syncPlayerHudHeading(hud, markup) {
  const heading = hud.querySelector(".ribbon-stat-heading");
  if (!heading || playerHudHeadingHtml.get(heading) === markup) return false;
  patchHudMarkup(heading, markup);
  playerHudHeadingHtml.set(heading, markup);
  return true;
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
let P10_CITY_INDEX_LIST = null, P10_CITY_INDEX = null;
function p10HappinessCity(player) {
  const id = player.p10_amenity_city;
  if (!Number.isInteger(id)) return null;
  const cities = state?.cities;
  if (!Array.isArray(cities) || !cities.length) return null;
  if (cities !== P10_CITY_INDEX_LIST) {
    P10_CITY_INDEX_LIST = cities;
    P10_CITY_INDEX = new Map();
    for (let i = 0; i < cities.length; i++) P10_CITY_INDEX.set(cities[i].id, cities[i]);
  }
  return P10_CITY_INDEX.get(id) || null;
}
function p10HappinessRow(key, player) {
  const value = averageStat(player.p10_amenity_surplus), city = p10HappinessCity(player);
  return [key, "P10 HAP", value, value === null ? "Happiness of its less happy cities: not shown to this view"
    : `Happiness of its less happy cities (10th percentile): ${value > 0 ? "+" : ""}${value} Amenities over need, as in ${city?.name || "one of its cities"}. About one city in ten is no happier`];
}
function p10HappinessCell(player, value, label, isLeader) {
  const city = p10HappinessCity(player), civ = escapeAttr(player.civ);
  const [action, verb] = city
    ? [`data-hud-action="city" data-hud-city="${city.id}"`, `Go to ${escapeAttr(city.name || "the city")}`]
    : SPEC && mayWatch() ? [`data-hud-action="watch"`, `Watch ${civ}`] : [`data-hud-action="dossier"`, `Open the ${civ} dossier`];
  return `<button class="ribbon-stat p10_happiness${isLeader ? " category-leader" : ""}" data-hud-col="p10_happiness" ` +
    `${action} data-hud-civ="${player.id}" title="${escapeAttr(label)} · ${verb}" ` +
    `aria-label="${escapeAttr(label)}; ${verb.toLowerCase()}"><b>${ribbonAverage("p10_happiness", value)}</b></button>`;
}

// One standings row for an average: [key, heading, figure, tooltip].
function averageRow(key, label, value, name, signed = true, extra = "") {
  return [key, label, averageStat(value), averageTitle(name, value, signed) + extra];
}

// Game Elo comes from the server (`src/game_elo.rs`): how strongly each empire
// is playing this game, from a forecast fitted to self-play games of rated
// agents, or to recorded games of Civ VI when the page shows one of those.

// "62 above its own 1500": what the game has done to a player's rating so far.
// Civ VI's own AI has no rating but its level's, bonuses and all.
function gameEloMove(reading) {
  const move = reading.elo - reading.own;
  return `${move ? `${Math.abs(move)} ${move > 0 ? "above" : "below"}` : "level with"} ` +
    (reading.level ? `the ${reading.own} of ${/^[EI]/.test(reading.level) ? "an" : "a"} ${reading.level} AI`
      : reading.rated ? `its own ${reading.own}` : `the ${reading.own} its play suggests`);
}

// The first turn an unrated player is read on: the tenth at Online speed.
const GAME_ELO_FIRST = {online:10, quick:14, standard:20, epic:30, marathon:60,
                        ultramarathon:250, super_ultramarathon:500};
function gameEloNote(player) {
  const reading = player.game_elo;
  if (reading) {
    return `${reading.elo} · ${gameEloMove(reading)}` + (gameFinished() ? " · final"
      : player.alive === false ? " · out of the game"
      : ` · a win makes it ${reading.if_won}, a loss from here ${reading.if_lost}`);
  }
  const first = GAME_ELO_FIRST[state.game_speed];
  return state.start_era && state.start_era !== "ancient" ? "Available for Ancient starts"
    : player.alive !== false && reportedTurn(state) < first ? `First estimate on turn ${first}`
    : player.met === false ? "Not met yet"
    : "No current reading";
}

// Beside the turn on the result card of a game you played.
function playedGameElo(st) {
  const you = st.players.find(player => player.id === st.player);
  return you?.game_elo ? ` · <span title="${escapeAttr(`Game Elo ${gameEloNote(you)}`)}">Your Game Elo ${you.game_elo.elo}</span>` : "";
}

// Online turn and median empire output for stock Prince through Deity.
// See docs/ELO.md for the sample, fit and limitations. Only the seat's
// rules-based handicap enters here, never its identity, rating or win odds.
const GAME_ELO_PACE = [
  [10, 32.83, 35.19, 42.75, 47.38, 49.7],
  [15, 38.2, 40.33, 49.76, 54.68, 66.18],
  [20, 44.65, 52.18, 61.41, 70.5, 83.3],
  [30, 60.55, 69.85, 94.86, 110.34, 126.81],
  [40, 81.73, 102.19, 137.7, 156.7, 175.34],
  [50, 106.92, 130.38, 180.78, 199.57, 231.28],
  [60, 134.85, 168.63, 226.64, 242.74, 283.82],
  [70, 166.48, 204.39, 260.16, 291.07, 338.6],
  [80, 197.01, 240.51, 296.89, 339.39, 397.74],
  [90, 228.51, 269.19, 339.6, 394.67, 455.57],
  [100, 258.79, 306.12, 383.65, 439.42, 508.72],
  [110, 282.48, 342.21, 426.61, 490.85, 564.78],
  [120, 308.75, 382.86, 476.09, 545.53, 619.56],
  [130, 343.62, 423.11, 532.56, 604.88, 695.59],
  [140, 371.3, 460.87, 584.86, 665.22, 751.97],
  [150, 400.64, 499.42, 646.15, 726.35, 819.63],
  [160, 439.53, 557.02, 691.64, 786.59, 880.95],
  [170, 471.86, 589.64, 752.56, 857.94, 963.68],
  [180, 502.49, 628.71, 801.99, 899.13, 1024.58],
];
const GAME_ELO_SPEED = {online:50, quick:67, standard:100, epic:150, marathon:300,
                        ultramarathon:1250, super_ultramarathon:2500};
// Rounded prices of the five packages (src/odds.rs, handicap_elo).
const GAME_ELO_BONUSES = [63, 266, 470, 673, 876];

function gameEloReference(age) {
  const rows = GAME_ELO_PACE, i = rows.findIndex(row => row[0] >= age);
  // Extend the last 30 turns' trend beyond the sample.
  const a = i < 0 ? rows.at(-4) : rows[Math.max(0, i - 1)];
  const b = i < 0 ? rows.at(-1) : rows[Math.max(1, i)];
  const f = (age - a[0]) / (b[0] - a[0]);
  return b.slice(1).map((value, j) => Math.log(a[j + 1] + f * (value - a[j + 1])));
}

function gameEloTarget(p, age, reference) {
  const y = p.yields, bonus = p.odds_handicap_elo;
  if (![p.score, p.military, y?.science, y?.culture, y?.faith, y?.production, bonus].every(Number.isFinite) ||
      p.score < 0 || p.military < 0 || y.production < 0) return null;
  // Floors limit the value of doubling a tiny economy or a lone unit.
  const output = .80 * Math.log(20 + p.score) + .10 * Math.log(15 + y.production) +
    .03 * (Math.log(80 + p.military) + Math.log(6 + Math.max(0, y.faith))) +
    .02 * (Math.log(4 + Math.max(0, y.science)) + Math.log(4 + Math.max(0, y.culture)));
  const scale = 944 / (reference[4] - reference[0]);
  const prices = GAME_ELO_BONUSES;
  let excess;
  if (bonus <= prices[0]) excess = scale * (output - reference[0]) + prices[0] - bonus;
  else if (bonus >= prices[4]) excess = scale * (output - reference[4]) + prices[4] - bonus;
  else {
    const i = prices.findIndex(cost => cost >= bonus);
    const f = (bonus - prices[i - 1]) / (prices[i] - prices[i - 1]);
    excess = scale * (output - (reference[i - 1] + f * (reference[i] - reference[i - 1])));
  }
  // Keep the measured 944 point span linear. Compress the tails smoothly
  // so struggling empires don't all tie at 400, or runaways at 2600.
  const tail = (x, room) => room * x / Math.hypot(room, x);
  if (excess < 0) excess = tail(excess, 600);
  if (excess > 944) excess = 944 + tail(excess - 944, 656);
  // A ten-turn opening contains little evidence either way. Give departures
  // from the common 1000 benchmark half weight at turn 25.
  return 1000 + excess * age ** 2 / (age ** 2 + 25 ** 2);
}

// Sample once per observed game turn, independently of HUD redraws, sorting
// and wall-clock playback speed. A sustained gain on the same-age benchmark
// pulls the fast average above the slow one. Limit that trend to 80 points.
function gameEloStep(previous, age, target) {
  if (!previous || previous.age > age)
    return {age, fast:target, slow:target, value:target};
  const elapsed = age - previous.age;
  if (!elapsed) return previous;
  const horizon = 3 + age / 30;
  const limit = 50 * elapsed / (1 + age / 40);
  // Bound a single spike in the averages themselves as well as the display.
  const follow = (old, time) => {
    const step = (target - old) * (1 - Math.exp(-elapsed / time));
    return old + Math.max(-limit, Math.min(limit, step));
  };
  const fast = follow(previous.fast, horizon), slow = follow(previous.slow, 3 * horizon);
  const trend = Math.max(-80, Math.min(80, .5 * (fast - slow)));
  const change = Math.max(-limit, Math.min(limit, fast + trend - previous.value));
  return {age, fast, slow, value:Math.max(400, Math.min(2600, previous.value + change))};
}

// Keep only visible majors. A rewind, a new world or a switch into another
// seat's fog starts afresh, even if the same seat ids appear again.
let gameEloSeats = new Map();
function updatePerformanceElo(st, reset) {
  const previous = gameEloSeats;
  gameEloSeats = new Map();
  const age = reportedTurn(st) * 50 / GAME_ELO_SPEED[st.game_speed];
  if (!Number.isFinite(age) || age < 10 || (st.start_era && st.start_era !== "ancient") ||
      isBattlefieldMapScript(st.map.script)) return;
  const reference = gameEloReference(age);
  for (const p of st.players) {
    if (!p.alive || p.is_minor || p.is_barbarian || p.is_free_city ||
        (!metPlayer(p) && !p.mirror_standing)) continue;
    const target = gameEloTarget(p, age, reference);
    if (target === null) continue;
    const old = !reset && previous.get(p.id);
    gameEloSeats.set(p.id, gameEloStep(old, age, target));
  }
}

function performanceEloRow(player) {
  const seat = gameEloSeats.get(player.id);
  const value = seat ? Math.round(seat.value / 10) * 10 : null;
  const first = GAME_ELO_FIRST[state.game_speed];
  const note = seat
    ? `${value} · ${seat.age < 25 ? "Early estimate" : seat.age > 180 ? "Projected pace" : "This game"} · ` +
      `Seat handicap ${player.odds_handicap_elo > 0 ? "+" : ""}${player.odds_handicap_elo} Elo accounted for`
    : state.start_era && state.start_era !== "ancient" ? "Available for Ancient starts"
    : reportedTurn(state) < first ? `First estimate on turn ${first}` : "No current reading";
  return ["game_elo", "Game ELO est", value, `Performance only · ${note}`];
}

function gameEloRow(player, performanceOnly = false) {
  if (performanceOnly) return performanceEloRow(player);
  return ["game_elo", "Game ELO est", player.game_elo?.elo ?? null, `Game ELO est · ${gameEloNote(player)}`];
}

// What each figure means, in a sentence, shown in a box under its heading
// while the pointer rests there or the heading has focus (operator
// 2026-11-26: "we might need to have expand on hover explanations. keep the
// explanations short and simple though").
//
// The headings before the figures have one too: START 25, NOW 74 and score-82
// say nothing to whoever has not met them, nor that the first two are per cent.
const PLAYER_HUD_HEAD_EXPLAIN = {
  player:"The level whose AI bonuses it gets, who made it, its name and its version’s date. A player given none is at Lv 4 (Prince). Hover any CIVVIS strategy to read its playbook.",
  elo:"How strong the player is, from rated games before this one. Lv 4 (Prince) is 1000.",
  elo_delta:"What its position now is worth in Elo, against the civs still in the game.",
  win_start:"Its chance of winning when the game began, in %. " +
    "Between AI agents it goes by how each has been doing lately, so it can differ from ELO.",
  win_delta:"Its chance of winning since the start: ↗ up, ↘ down, → about the same.",
  win:"Its chance of winning now, in %, from its player’s strength and how it stands on the board.",
  game_elo:"How strongly it is playing this game. It starts at the player’s own rating and moves with its chance of winning and where it stands. Winning ends above that rating, losing does not.",
  closest_victory:"The victory it is nearest to and about how many turns away: score-82 is a Score victory in about 82 turns.",
  plan:"The victory its AI is playing for now.",
  age:"Its age this era, as in Civ 6: Dark, Normal, Golden or Heroic.",
  cities:"How many cities this civ holds. ✕ means it lost its capital.",
  loyalty:"Average change in its cities’ loyalty per turn. Below 0, cities slide toward breaking away.",
  population:"Citizens across all its cities.",
  housing:"Average spare housing per city. Near 0 or below, cities grow slowly.",
  food:"Average food left per city after feeding its citizens. More means faster growth.",
  p10_happiness:"Happiness near the bottom of its cities (10th percentile), so one unhappy city does not set it. Click a cell to go to the city there.",
  happiness:"Average amenities beyond what each city needs. 3 or more is happy; below 0 hurts.",
  production:"Production per turn, all cities, with what is there to stay: envoys, wonders, buildings and the civilization’s own bonuses.",
  production_effective:"Base production plus what can be changed around for the builds at hand: policy cards, government, governors. A city with 6 and a +100% card toward ships puts 12 into a ship.", science:"Science per turn.",
  culture:"Culture per turn.", tourism:"Tourism per turn: its culture’s pull on other civs.",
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
  clearInterval(hudStatTimer);
  hudStatCell = null;
  const box = document.getElementById("hudexplain");
  if (box) box.hidden = true;
}
function showHudExplain(head) {
  const key = head.dataset.hudCol;
  const text = key === "game_elo" && playerHudPerformanceOnly
    ? "Performance only. Compares this empire’s development with the pace for its turn and handicap. Sustained gains lift the estimate. Ratings and win odds are excluded."
    : PLAYER_HUD_HEAD_EXPLAIN[key];
  if (!text || !head.isConnected) return hideHudExplain();
  const box = hudExplainBox();
  box.className = "";
  box.innerHTML = `<b>${PLAYER_HUD_HEAD_LABELS[key][1]}</b>${text}<small>Click to sort · drag to move</small>`;
  box.hidden = false;
  const at = head.getBoundingClientRect(), width = box.offsetWidth;
  box.style.left = `${Math.max(6, Math.min(at.left, innerWidth - width - 6))}px`;
  box.style.top = `${at.bottom + 4}px`;
}

// ------------------------------------------------ what a figure is made of
// Resting on a figure opens what makes it: Poland's Science, by Campus, Library
// and city-state (operator, 2026-12-30: "if you hover over a given box (like
// poland sci) you get a quick breakdown of how poland is getting all their
// science ... lets do this for everything"). The engine takes the figure apart
// (`GET /stat-sources`, src/game/stat_sources.rs) when a row is pointed at, all
// its figures at once, so going along the row asks nothing more. A cell the
// engine has no lines for, the odds or the age, tells what its tooltip did.
//
// PROD is two figures since then ("lets also split prod into base prod and
// effective prod"): what the cities make with all that stays, Envoys among it,
// and what goes into the builds at hand with the cards and Governors that can
// be changed around ("envoys are typically there to stay"). Of a rival under fog only the public figure is known.
function productionRow(key, player) {
  const base = player.production_base ?? player.yields?.production, effective = player.production_effective ?? null;
  return key === "production" ? [key, "B PROD", base, `Base production: ${exactStat(base)} per turn`]
    : [key, "E PROD", effective, effective === null ? "Effective production: not shown to this view"
      : `Effective production: ${exactStat(effective)} per turn toward what is being built`];
}
function playerHudCityYield(city, key) {
  return playerHudCityFigure(key === "production" ? city.production_base ?? city.yields?.production
    : key === "production_effective" ? city.production_effective : city.yields?.[key]);
}
const playerHudYieldName = key => key === "production" ? "base production"
  : key === "production_effective" ? "effective production" : key;

// The box stands in for the browser's own tooltip, which would open over it.
function explainedCell(column, markup) {
  return column.key === "lock" || column.key === "watch" ? markup : markup.replaceAll(' title="', ' data-tip="');
}

const hudStatAnswers = new Map();
let hudStatCell = null, hudStatShown = "", hudStatAsking = false, hudStatTimer = 0;
const hudStatRow = cell => {
  const row = cell.closest(".diplomacy-card"), of = cell.dataset.hudCiv ?? row?.querySelector("[data-hud-civ]")?.dataset.hudCiv;
  const city = cell.dataset.hudOfCity;
  return {player:Number(of), city:city === undefined ? null : Number(city), key:`${of}:${city ?? ""}`};
};
// A figure's answer is good for the turn on the page. At full speed the engine
// is a turn ahead of it, and a page looking back at an old turn has none.
const hudStatFresh = held => held && held.turn === state?.turn && held.seed === state?.seed && held.view === state?.view_player;
function hudStatAnswer(row) {
  const held = hudStatAnswers.get(row.key);
  if (!hudStatFresh(held) && !hudStatAsking) {
    const asked = {turn:state.turn, seed:state.seed, view:state.view_player, answer:null};
    hudStatAsking = true;
    fetchJSON(`/stat-sources?player=${row.player}` + (row.city === null ? "" : `&city=${row.city}`)).catch(() => null).then(answer => {
      hudStatAsking = false;
      if (hudStatAnswers.size > 40) hudStatAnswers.clear();
      const ahead = answer?.stats ? answer.turn - asked.turn : NaN;
      hudStatAnswers.set(row.key, {...asked, answer:ahead >= 0 && ahead <= 2 ? answer : null});
      if (hudStatCell) drawHudStat();
    });
  }
  return held && held.seed === state?.seed && held.view === state?.view_player ? held : null;
}

// Tenths only where a line of the box has some, so the points line up.
function hudStatNumber(value, tenths) {
  const size = Math.abs(value).toLocaleString("en-US", {minimumFractionDigits:tenths ? 1 : 0, maximumFractionDigits:tenths ? 1 : 0});
  return `${value < 0 ? "−" : ""}${size}`;
}
function hudStatLines(stat, key) {
  const tenths = [stat.total, ...stat.lines.map(line => line.amount)].some(value => value % 1);
  const pair = (name, said, tone = "") => `<span class="hud-stat-name">${name}</span><span class="hud-stat-said${tone}">${said}</span>`;
  const total = `${PLAYER_HUD_AVERAGES.has(key) && stat.total > 0 ? "+" : ""}${hudStatNumber(stat.total, tenths)}`;
  const facts = stat.facts.map(([name, said]) => pair(escapeAttr(name), escapeAttr(said))).join("");
  const lines = stat.lines.map(line => pair(escapeAttr(line.label) + (line.count ? ` <i>×${line.count}</i>` : ""),
    hudStatNumber(line.amount, tenths), line.amount < 0 ? " less" : " sum")).join("");
  const list = !stat.list ? "" : `<em>${escapeAttr(stat.list.title)}</em>` +
    stat.list.rows.map(([name, said]) => pair(escapeAttr(name), escapeAttr(said))).join("");
  return {total, body:[facts, lines, list].filter(Boolean).map(part => `<div class="hud-stat-part">${part}</div>`).join("")};
}
// What a city's own figure is, where the column's name is about all of them.
const HUD_CITY_FIGURES = {food:"Food per turn, before its citizens eat", population:"Population", plan:"Building now"};
function drawHudStat() {
  const cell = hudStatCell;
  if (!cell?.isConnected || !state) return hideHudExplain();
  const key = cell.dataset.hudCol, row = hudStatRow(cell), player = state.players?.[row.player];
  const tip = cell.querySelector("[data-tip]")?.dataset.tip ?? cell.dataset.tip ?? "";
  if (!player) return hideHudExplain();
  const city = row.city === null ? null : state.cities?.find(one => one.id === row.city);
  const counted = PLAYER_HUD_COLUMN_BY_KEY.get(key)?.block === "stats" && key !== "game_elo";
  const held = counted ? hudStatAnswer(row) : null, stat = held?.answer?.stats?.[key];
  let [first, ...rest] = tip.split(" · ").filter(Boolean);
  let total = "", body = "";
  // "Game ELO est · 1550 · 7 above its own": the heading has said the first.
  if (key === "game_elo" && rest.length > 1) { first = ""; total = escapeAttr(rest.shift()); }
  if (stat) ({total, body} = hudStatLines(stat, key));
  else {
    // What the page itself has to say: its own tooltip, a line each.
    body = [first, ...rest].filter(Boolean).map(line => `<p>${escapeAttr(line)}</p>`).join("");
    if (counted && held?.answer && !held.answer.known) body += `<p class="hud-stat-note">What makes it is hidden from this view.</p>`;
  }
  if (!body && !total) return hideHudExplain();
  const does = stat && row.city === null ? rest.find(part => /^(Watch|Open|Close|Go to|List|Hide) /.test(part)) : "";
  const html = `<b class="hud-stat-head"><span>${escapeAttr(city?.name ?? player.civ)} · ${escapeAttr((city && HUD_CITY_FIGURES[key]) || (PLAYER_HUD_HEAD_LABELS[key]?.[1] ?? ""))}</span>` +
    `<span>${total}</span></b>${body}${does ? `<small>Click to ${escapeAttr(does[0].toLowerCase() + does.slice(1))}</small>` : ""}`;
  const box = hudExplainBox();
  if (html !== hudStatShown || box.hidden) {
    box.className = "hud-stat-box";
    box.innerHTML = hudStatShown = html;
    box.hidden = false;
  }
  // Under its cell, or over it where the page ends first.
  const at = cell.getBoundingClientRect(), {offsetWidth:width, offsetHeight:height} = box;
  const under = at.bottom + 5, top = under + height <= innerHeight - 6 ? under : at.top - height - 5;
  box.style.left = `${Math.max(6, Math.min(at.left, innerWidth - width - 6))}px`;
  box.style.top = `${top >= 6 ? top : Math.max(6, innerHeight - height - 6)}px`;
}
function showHudStat(cell) {
  hudStatCell = cell;
  clearInterval(hudStatTimer);
  // The turns go on under the pointer, and a row may change its civilization.
  hudStatTimer = setInterval(drawHudStat, 250);
  drawHudStat();
}
const hudStatCellAt = event => event.target?.closest?.("#playerhud .diplomacy-card [data-hud-col]:not(.hud-city-blank)");
document.addEventListener("pointerover", event => {
  // A finger opens it by holding a figure (app_touch.js), and it stays.
  const cell = event.pointerType === "touch" ? null : hudStatCellAt(event);
  if (!cell || cell.contains(event.relatedTarget)) return;
  if (cell.dataset.hudCol === "lock" || cell.dataset.hudCol === "watch") return;
  clearTimeout(hudExplainTimer);
  // Once one is open the next opens at once, as a menu does.
  hudExplainTimer = setTimeout(() => showHudStat(cell), hudStatLeft + 300 > performance.now() ? 0 : 160);
});
let hudStatLeft = -1e9;
document.addEventListener("pointerout", event => {
  const cell = event.pointerType === "touch" ? null : hudStatCellAt(event);
  if (!cell || cell.contains(event.relatedTarget)) return;
  if (hudStatCell) hudStatLeft = performance.now();
  hideHudExplain();
});
document.addEventListener("focusin", event => {
  const cell = hudStatCellAt(event);
  if (cell && cell.matches(":focus-visible") && !/^(lock|watch)$/.test(cell.dataset.hudCol)) showHudStat(cell);
});
document.addEventListener("focusout", event => { if (hudStatCellAt(event)) hideHudExplain(); });

const hudExplainHead = event => event.target?.closest?.("#playerhud .hud-head-cell[data-hud-col]");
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
  if (head) showHudExplain(head); else if (!hudStatCellAt(event)) hideHudExplain();
});
document.addEventListener("focusout", event => { if (hudExplainHead(event)) hideHudExplain(); });
document.addEventListener("pointerdown", hideHudExplain, true);
addEventListener("scroll", hideHudExplain, true);

// ------------------------------------------------ a watched result's standings
// The card a watched game ends on (operator, 2026-12-20: "lets refine the
// between game screen. Turn N (symbol) Player (Civ) (symbol) Victory type.
// game paused can be moved to be above this. below the line, lets list the
// players in the final score order. we can place a box around the winner so
// they stand out. cols can be Civ, Player, Start ELO, now ELO (if we are
// using these games to update ELO), closest victory-turns, cities, prod, sci,
// cul, tour, fpt, gpt, mil, suz, wonders, score. we can box the leading cols
// like we do in the player hud").
//
// The headline is two lines since 2026-12-23 (operator: "maybe have turn|time on
// top. then player (civ) victory type"): the turn and the live time the game
// took, parted by a bar that stands on the card's centre line ("lets use |
// instead of dot on the turn and time line and have the | centered"); under
// them which civilization won and how (operator, 2026-12-26: "swap win screen
// order to civ - victory type (rather than the reverse)"), ending in a small
// "won by", and the player on a line of their own (operator, 2026-12-30: "lets
// have the player name all on one line too. "played by" will be the last words
// of the previous line", then "can change wording to "won by" actually"). A
// name is never broken: `--name-length` lets the sheet set a long one smaller.
// A table that names no players stops at how, and a game this page did not
// time whole says its turn alone, with no bar.
function watchedResultHeadline(st, winnerIds, verdict) {
  const won = winnerIds.map(id => st.players[id]).filter(Boolean);
  const civs = won.map(player => escapeAttr(player.civ)).join(" + ");
  const names = won.filter(player => player.player_username || player.ai_username).map(seatPlayerName);
  const by = names.map(name => `<span class="winner-name">${escapeAttr(name)}</span>`).join(" + ");
  const took = liveClockResult(), turn = `Turn ${reportedTurn(st)}`;
  const when = took ? `<span>${turn}</span> <span class="winner-bar" aria-hidden="true">|</span> <span>${took}</span>` : turn;
  return `<strong class="winner-title"><span class="winner-turn">${when}</span> ` +
    `<span class="winner-who">${civs} -</span> ` +
    `<span class="winner-kind">${escapeAttr(verdict.replace(/ victory$/, ""))}</span>` +
    `${by ? ` <small class="winner-by">won by</small> <span class="winner-names" style="--name-length:${
      Math.max(...names.map(name => name.length))}">${by}</span>` : ""}</strong>`;
}

// The line under it, over the table: the count to what happens next, and to its
// right what governs the count, Pause and then how long it is (operator,
// 2026-12-30: "move the end game pause button up to the right of the time
// countdown", "move the time select dropdown to the right"). The count's words
// are painted by render() and paintExhibitionCountdown(), app.js.
//
// Pause is always gold ("pause can always be gold as that is always an option
// for us", 2026-12-24). It is the simulation's own pause: a paused result stays
// up, and its count starts again on Unpause.
function watchedResultCount() {
  return `<span class="winner-next"><span class="winner-countdown" id="respawn" role="timer"></span>
    <button class="primary winner-again" id="finale-pause" onclick="toggleSpecPause()"
      title="Keep this result on screen. Nothing happens next until you unpause.">Pause</button>
    ${finaleCountdownChoiceMarkup()}</span>`;
}

// Where a watched result can go, in one row under the table (operator,
// 2026-12-30: "lets have the bottom buttons be: View Map, Charts, Play On, Next
// Game"). `answers` is what this result has between the first and the last:
// Charts and Play On after a win, nothing after a draw.
//
// Gold is what happens next if nobody chooses (2026-12-24: "we should have the
// "next action" be gold"): Next Game, or Play On while it is left Always on.
function watchedResultMenu(st, answers = "") {
  resultMapHeld = false;
  return `<span class="winner-actions winner-actions-sim">
    <button class="winner-again winner-playon" id="finale-map" onclick="viewResultMap(true)"
      title="Put this result away and look over the finished map. Nothing happens next until you come back.">View Map</button>
    ${answers}
    <button class="winner-again${playsOnByItself(st) ? "" : " primary"}" id="finale-new-game" onclick="startNewSimulation()"
      title="Start the next game now.">Next Game</button></span>
    <button class="winner-again" id="finale-back" onclick="viewResultMap(false)"
      title="Show this game’s result again.">Show Result</button>`;
}
// View Map puts all of the card away but the button that brings it back, which
// stands at the top of the map. A count of five seconds is no time to look over
// a map, so it holds the result with the card's own Pause, as Charts does, and
// coming back lets it go again if this was what held it. The class is on the
// card's content, which the next result replaces, so no result opens put away.
let resultMapHeld = false;
function viewResultMap(on) {
  const content = document.querySelector("#winner .winner-content");
  if (!content || content.classList.contains("viewing-map") === on) return;
  content.classList.toggle("viewing-map", on);
  if (on && SPEC && !specPaused) { toggleSpecPause(); resultMapHeld = true; }
  else if (!on) {
    if (resultMapHeld && SPEC && specPaused) toggleSpecPause();
    resultMapHeld = false;
  }
  document.getElementById(on ? "finale-back" : "finale-map")?.focus({preventScroll: true});
}
// Play On, with its Always on inside the same box. The box is drawn round the
// two, for a checkbox cannot stand inside a button. It was "One more turn", then
// "Last civ standing" (2026-12-25), and since 2026-12-30 it says both what it
// does and until when (operator: "change last civ standing to: Play On: Last
// Civ Standing", on two lines); the ids and the saved choice keep the first
// name, so nobody loses their tick.
function oneMoreTurnMarkup(st) {
  return `<span class="winner-playon-box${playsOnByItself(st) ? " primary" : ""}" id="play-on-box" role="group" aria-label="Play On: Last Civ Standing">
    <button class="winner-again winner-playon" id="play-on-one-more-turn"
      onclick="playOnPastVictory('last_civ_standing', false)"
      title="Keep this world playing until one civilization owns every city.">Play On:<small>Last Civ Standing</small></button>${alwaysPlayOnMarkup()}</span>`;
}
// The gold moves with Always on, on a card already drawn.
function markNextAction() {
  const playsOn = playsOnByItself(state);
  document.getElementById("play-on-box")?.classList.toggle("primary", playsOn);
  document.getElementById("finale-new-game")?.classList.toggle("primary", !playsOn);
}

// Always on, inside Play On's box (operator, 2026-12-24: "lets add a "Always on"
// checkbox to the right of one more turn", "default off but can be turned on",
// then "move always on cleanly inside the one more turn box"), its words on two
// lines so that it is narrow (2026-12-30: "shorten the width of the always on
// check box").
// With it on, the count under a result ends in Last civ standing
// instead of a new game: the result is still shown for as long as Between
// games says, so the box can be reached to turn it off again, and then the
// same world plays on until one civilization owns every city (operator,
// 2026-12-26: "not just all capitals"). That last result, and a
// draw, have no further turn, so after them the next game starts as ever.
//
// Whoever owns the count does it: the site's shim (`withFinale`, beta/shim.js)
// or the server's own stepper. The page keeps the choice in this browser,
// tells a server process that has not heard it, and after that shows what the
// server says, so two people watching one server see one setting.
// While it is chosen, by the button or by Always on, NUK is on the standings
// (operator, 2026-12-25: "if last civ standing is selected (manually or by
// default) we should have nukes showing as a col in the player hud"). It is
// among the first columns a narrow table gives up, so it joins the ones no
// layout takes out (PLAYER_HUD_ALWAYS_SHOWN_COLUMNS, app.js) until the choice
// ends. A viewer who has unticked it finds it unticked again after that.
function lastCivStandingChosen() {
  return state?.decided?.mode === "last_civ_standing" || Boolean(SPEC && alwaysPlayOn);
}
// True when the column's place changed, which needs a repaint.
function holdNukesColumn() {
  const hold = lastCivStandingChosen();
  if (hold === PLAYER_HUD_ALWAYS_SHOWN_COLUMNS.has("nukes")) return false;
  if (hold) PLAYER_HUD_ALWAYS_SHOWN_COLUMNS.add("nukes");
  else PLAYER_HUD_ALWAYS_SHOWN_COLUMNS.delete("nukes");
  renderHudColumnList();
  return true;
}
const ALWAYS_PLAY_ON_KEY = "civvis-always-one-more-turn";
let alwaysPlayOn = false;
try { alwaysPlayOn = localStorage.getItem(ALWAYS_PLAY_ON_KEY) === "1"; } catch (e) {}
let alwaysPlayOnHeardBy;
let alwaysPlayOnTelling = 0;
function playsOnByItself(st) {
  return alwaysPlayOn && st.winner !== null && st.winner !== undefined &&
    (st.last_civ_standing === null || st.last_civ_standing === undefined);
}
function alwaysPlayOnMarkup() {
  return `<label class="winner-always" title="Do this after every game: when the count ends, the same world plays on instead of a new game starting.">` +
    `<input type="checkbox" id="always-one-more-turn" onchange="chooseAlwaysPlayOn(this.checked)"${alwaysPlayOn ? " checked" : ""}><span>Always on</span></label>`;
}
function chooseAlwaysPlayOn(on) {
  alwaysPlayOn = on;
  try {
    if (on) localStorage.setItem(ALWAYS_PLAY_ON_KEY, "1");
    else localStorage.removeItem(ALWAYS_PLAY_ON_KEY);
  } catch (e) {}
  markNextAction();
  if (holdNukesColumn()) drawPlayerHud();
  paintExhibitionCountdown();
  return tellAlwaysPlayOn();
}
// The answer is a whole state that says nothing new of the world on screen, so
// it is not drawn; a server that could not be told is believed on its next one.
async function tellAlwaysPlayOn() {
  alwaysPlayOnTelling++;
  try {
    await fetchJSON("/pace", {method: "POST", headers: {"Content-Type": "application/json"},
      body: JSON.stringify({always_play_on: alwaysPlayOn})});
  } catch (e) {} finally { alwaysPlayOnTelling--; }
}
function syncAlwaysPlayOn(st) {
  if (typeof st?.always_play_on !== "boolean" || alwaysPlayOnTelling) return;
  const server = st.server_instance ?? null, heard = alwaysPlayOnHeardBy === server;
  alwaysPlayOnHeardBy = server;
  if (st.always_play_on === alwaysPlayOn) return;
  if (!heard && alwaysPlayOn) { tellAlwaysPlayOn(); return; }
  alwaysPlayOn = st.always_play_on;
  const box = document.getElementById("always-one-more-turn");
  if (box) box.checked = alwaysPlayOn;
  markNextAction();
  if (holdNukesColumn()) drawPlayerHud();
}

// The figures of the standings the table carries, in its order, each under
// the head the masthead gives it. They are read from playerHudStats(), so a
// figure here is the figure the masthead showed on the last turn.
const FINAL_STANDINGS_STATS = [
  ["cities", "Cities"], ["production", "Prod"], ["science", "Sci"], ["culture", "Cul"],
  ["tourism", "Tour"], ["faith", "FPT"], ["gold", "GPT"], ["military", "Mil"],
  ["suzerain", "Suz"], ["wonders", "Wonders"], ["score", "Score"],
];

// Every major civilization in the order of the final score, the winner's row
// boxed, the highest figure of each column in a tile as the masthead has it
// (ties included, none where the highest is zero).
//
// One rating column, not two: a rating is published (`data/strategy_elo.json`,
// measured over pool tables) and a game watched here changes nobody's, so the
// rating a player sat down with is the one it leaves with. The column is
// there only where the table seats rated players.
//
// FPT carries the masthead's star for a civilization that founded a religion,
// and Cities a red cross for one whose own capital stands under somebody else
// (operator, 2026-12-20: "add a similar setup (maybe a red X) to the city col
// denoting if a civ lost their capital", "red x can be normal text size. maybe
// add a tad of space between the city and the X"). A captured capital keeps
// `is_capital` and the `original_owner` that founded it.
//
// A Tactics arena grants its economy and has no such figures, so its corner
// card gets no table.
//
// The masthead's city count wears the same cross while the game is played
// (operator, 2026-12-23: "we should use the X notation in the player hud for
// when players lose their capital"), so the rule is one: a founder of a
// capital who does not sit in it, from the masthead's `capitalIndex()` or the
// table's own two sets.
function lostItsCapital({founded, seat}, id) {
  return founded.has(id) && !seat.has(id);
}
function finalStandingsMarkup(st, winnerIds) {
  if (!worldStandingsInPlay()) return "";
  const majors = st.players
    .filter(player => !player.is_minor && !player.is_barbarian && (metPlayer(player) || player.mirror_standing))
    .sort((a, b) => b.score - a.score || a.id - b.id);
  if (!majors.length) return "";
  const stats = new Map(majors.map((player, index) => [player.id, playerHudStats(player, index + 1)]));
  const figure = (player, kind) => stats.get(player.id).find(([key]) => key === kind) || [kind, "", 0, ""];
  const best = new Map(FINAL_STANDINGS_STATS.map(([kind]) =>
    [kind, Math.max(...majors.map(player => Number(figure(player, kind)[2] || 0)))]));
  const rated = majors.some(player => playerHudEloValue(player) !== null);
  const bestElo = Math.max(...majors.map(player => playerHudEloValue(player) ?? -Infinity));
  const played = majors.some(player => player.game_elo);
  const bestGame = Math.max(...majors.map(player => player.game_elo?.elo ?? -Infinity));
  const founded = new Set(), seat = new Set();
  for (const city of st.cities || []) {
    if (!city.is_capital) continue;
    founded.add(city.original_owner);
    if (city.owner === city.original_owner) seat.add(city.owner);
  }
  const lostCapital = player => lostItsCapital({founded, seat}, player.id);
  // A column that carries a mark on any row keeps the mark on every row,
  // unseen where it does not apply, so the figures under one head still end
  // on one line and every row is as tall as the next.
  const anyFounded = majors.some(player => foundedReligionMarker(player));
  const anyLost = majors.some(lostCapital);
  const winners = new Set(winnerIds);
  const tile = (leads, text) => leads ? `<b class="category-leader">${text}</b>` : `<b>${text}</b>`;
  const head = `<th scope="col" class="final-civ" title="Civilization (badge shows its map color; highlighted row marks the winner)">Civ</th>` +
    `<th scope="col" class="final-player" title="Bonus level, AI maker/strategy, and version date (hover any row to read its playbook and bonus details)">Level-Player-Version</th>` +
    (rated ? `<th scope="col" class="elo" title="Each player’s published Elo rating when this game began. A game watched here changes no rating.">Elo</th>` : ``) +
    (played ? `<th scope="col" class="game-elo" title="How strongly each player played this game. The winner ends above its own rating, and the others no higher than theirs.">Game Elo</th>` : ``) +
    `<th scope="col" class="final-closest" title="The victory each civilization was closest to, and how many turns away its AI judged it. The winner’s is the victory it won, at 0 turns.">Closest victory</th>` +
    FINAL_STANDINGS_STATS.map(([kind, label]) =>
      `<th scope="col" title="${escapeAttr(PLAYER_HUD_HEAD_EXPLAIN[kind] || label)}">${label}</th>`).join("");
  const rows = majors.map((player, index) => {
    const won = winners.has(player.id);
    const name = seatPlayerName(player);
    const elo = playerHudEloValue(player);
    const closest = playerClosestVictory(player);
    const tone = closest ? CLOSEST_VICTORY_PLAN_CLASS[closest.victory] || "" : "";
    const cells = FINAL_STANDINGS_STATS.map(([kind]) => {
      const [, , value, title, marker = ""] = figure(player, kind);
      const leads = best.get(kind) !== 0 && Number(value || 0) === best.get(kind);
      const mark = kind === "faith" && anyFounded
        ? marker
          ? `<span class="founded-religion-marker" title="Founded a religion" aria-label=", founded a religion">*</span>`
          : `<span class="founded-religion-marker absent" aria-hidden="true">*</span>`
        : kind === "cities" && anyLost
        ? lostCapital(player)
          ? `<span class="lost-capital-marker" title="Lost its capital" aria-label=", lost its capital">✕</span>`
          : `<span class="lost-capital-marker absent" aria-hidden="true">✕</span>`
        : ``;
      return `<td class="final-stat ${kind}" title="${escapeAttr(title)}${leads ? " · Category leader" : ""}">` +
        `${tile(leads, kind === "score" ? ribbonScore(value) : ribbonStat(value))}${mark}</td>`;
    }).join("");
    return `<tr class="${won ? "final-winner" : ""}${player.alive === false ? " final-dead" : ""}"` +
      `${won ? ` aria-label="${escapeAttr(player.civ)}, the winner"` : ``}>` +
      `<th scope="row" class="final-civ"><span class="final-jersey" style="background:${pcol(player.id)};color:${hudJerseyInk(player.id)}" ` +
      `title="Score rank ${index + 1}${player.alive === false ? " · defeated" : ""}">${escapeAttr(player.civ)}</span>` +
      // Under its civilization on a phone, where the Player column is not shown.
      `<span class="final-name">${playerNameLines(name)}</span></th>` +
      `<td class="final-player" title="${escapeAttr(seatPlayerTitle(player))}">${playerNameLines(name)}</td>` +
      (rated ? `<td class="final-stat elo" title="${escapeAttr(playerEloTitle(player))}">` +
        `${tile(elo !== null && elo === bestElo, playerEloLabel(player))}</td>` : ``) +
      (played ? `<td class="final-stat game-elo" title="${escapeAttr(`Game Elo ${gameEloNote(player)}`)}">` +
        `${tile(player.game_elo?.elo === bestGame, player.game_elo?.elo ?? "—")}</td>` : ``) +
      `<td class="final-closest" title="${escapeAttr(closestVictoryTitle(player))}">` +
      (closest
        ? `<span class="ai-plan${tone ? ` ${tone}` : ""}">${escapeAttr(titleCase(closest.victory))} ` +
          `-${closestVictoryTurnsLabel(closest.turns)}</span>`
        : "—") + `</td>${cells}</tr>`;
  }).join("");
  return `<div class="final-standings" role="region" aria-label="Final standings" tabindex="0">` +
    `<table><thead><tr>${head}</tr></thead><tbody>${rows}</tbody></table></div>`;
}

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

// ------------------------------------------------ a phone opens on the map
//
// The simulator's page on a phone (`html.phone-stage`; index.html's head says
// which, and its styles say why) is the world and two bars. The strip over it
// says the turn and who leads, and pauses; the bar under it opens the deck or
// one of three panels: the standings, the victory tracker, the minimap. They
// are the panels every page has, shown and hidden by the same flags, one at a
// time because each takes the same ground. What a phone last had open is not
// kept: it opens on the map.
//
// A panel put away is not drawn (`drawPlayerHud`, `drawMini`), which is the
// other half of the reason. At 390 by 844 with the panels hidden and the
// standings still being built, the page's own thread had 39% less to do.
const PHONE_PANELS = ["players", "victory", "minimap"];
// They are up only while they are read, and take what they need of the map.
const PHONE_STANDINGS_SHARE = .66;
// Whether this page is arranged so now. A game begun on it is played in Civ
// VI's frame or in the debugger's, and each of those arranges itself.
function phoneStage() {
  return window.CIVVIS_PHONE_STAGE === true && !document.body.classList.contains("playing-solo");
}
// The AI Debugger on a phone, and the pages with its box over their map: the
// box takes a third of the screen, and the standings and the tracker took half
// of the rest. The same bar opens them. A game taken over there is played in
// Civ VI's frame, which has its own.
function phoneBox() {
  return window.CIVVIS_PHONE_BOX === true && !document.body.classList.contains("civ6-frame");
}
function phonePanelsAway() {
  return phoneStage() && !OVERLAY_VISIBILITY.players && !OVERLAY_VISIBILITY.victory &&
    !hudOpenDossiers.length;
}
// `name`'s panel up and the others away, or all of them away.
function showPhonePanel(name) {
  const shown = PHONE_PANELS.find(panel => OVERLAY_VISIBILITY[panel]) || null;
  if (hudOpenDossiers.length) { // a civ's window takes the same ground
    hudOpenDossiers = [];
    if (state) drawPlayerHud();
  }
  if (shown && shown !== name) setOverlayVisibility(shown, false);
  if (!name || shown === name) return;
  if (!document.body.classList.contains("sidebar-hidden")) togglePanel(true, false);
  setOverlayVisibility(name, true);
  // It was not drawn while it was away.
  if (name !== "minimap" && state) drawPlayerHud();
}
function syncPhoneButtons() {
  for (const button of document.querySelectorAll("[data-phone-sheet]"))
    button.setAttribute("aria-expanded", String(OVERLAY_VISIBILITY[button.dataset.phoneSheet] === true));
}
// The page went from a watched world to a played one, or back. A played one
// reads these flags for its own panels, whose places are not a phone's.
function settlePhoneStage() {
  const watching = phoneStage() || phoneBox();
  for (const name of PHONE_PANELS) OVERLAY_VISIBILITY[name] = !watching;
  playerHudMapShare = watching ? PHONE_STANDINGS_SHARE : PLAYER_HUD_DEFAULT_MAP_SHARE;
  applyOverlayVisibility();
}
// Who the strip says is ahead: by win odds, as the standings' own column has
// them, and by score in a world that gives no odds.
function phoneLeader() {
  const majors = state.players.filter(p =>
    !p.is_minor && !p.is_barbarian && p.alive && (metPlayer(p) || p.mirror_standing));
  const rated = majors.filter(p => oddsValue(p.odds_now) !== null);
  if (rated.length) return rated.reduce((best, p) => +p.odds_now > +best.odds_now ? p : best);
  return majors.length ? majors.reduce((best, p) => p.score > best.score ? p : best) : null;
}
function drawPhoneBar() {
  if (!state || !phoneStage()) return;
  setTextIfChanged(document.getElementById("phone-turn"), `Turn ${reportedTurn()} / ${turnCapLabel()}`);
  const leader = phoneLeader(), odds = leader ? oddsPct(leader.odds_now) : null;
  setTextIfChanged(document.getElementById("phone-leader"),
    !leader ? "" : odds === null ? `${leader.civ} leads` : leader.civ);
  setTextIfChanged(document.getElementById("phone-odds"), odds === null ? "" : `${odds}%`);
  const mark = document.getElementById("phone-leader-mark"), colour = leader ? pcol(leader.id) : "transparent";
  if (mark.dataset.colour !== colour) { mark.dataset.colour = colour; mark.style.background = colour; }
  const pause = document.getElementById("phone-pause"), says = specPaused ? "Resume simulation" : "Pause simulation";
  setTextIfChanged(pause, specPaused ? "▶" : "⏸\uFE0E");
  if (pause.getAttribute("aria-label") !== says) pause.setAttribute("aria-label", says);
  if (pause.hidden === SPEC) pause.hidden = !SPEC;
}
if (window.CIVVIS_PHONE_STAGE || window.CIVVIS_PHONE_BOX) {
  liveStandingsShown = true; // a live game opens none of them on a phone either
  for (const button of document.querySelectorAll("[data-phone-sheet]"))
    button.addEventListener("click", () => {
      const name = button.dataset.phoneSheet;
      showPhonePanel(OVERLAY_VISIBILITY[name] ? null : name);
    });
  document.getElementById("phone-pause").addEventListener("click", () => {
    toggleSpecPause();
    drawPhoneBar();
  });
  // The site's name over the globe goes with the first finger on the map.
  document.getElementById("map").addEventListener("pointerdown", () =>
    document.documentElement.classList.add("phone-touched"), {once: true, passive: true});
  // The rows are shorter on a phone's side, and their height is kept by what
  // the table is, which a turn of the phone does not change.
  matchMedia("(orientation: landscape)").addEventListener("change", () => {
    playerHudPitchKey = playerHudMetricsKey = null;
    if (state) drawPlayerHud();
  });
}

// ── The masthead's height, in whole rows ─────────────────────────────────
// (carved out of app.js with the four-row default, operator 2026-12-06; six
// rows since 2026-12-13).

// Assigning `el.textContent = sameString` replaces the child Text node and
// fires MutationObserver (`responsiveTypeMutationObserver` on `#side`) even
// when nothing changed. Guarding unchanged badge/title writes avoids needless
// style/layout passes on every turn and paused poll across all browsers.
function setTextIfChanged(el, text, title) {
  if (!el) return;
  if (el.textContent !== text) el.textContent = text;
  if (title !== undefined && el.title !== title) el.title = title;
}

// Tabular numeric HUD figures of identical digit-shape ("89" -> "91",
// "220" -> "229", "73" -> "74", "1/20" -> "2/20") keep the exact same width,
// so characterData updates on them need not refit the whole masthead or
// victory tracker (`responsiveTypeMutationObserver` in app.js). Record each
// Text node's last fitted value in a WeakMap (seeded by `patchHudChildren`
// before its first write) so the observer needs no `characterDataOldValue`.
const TABULAR_HUD_SELECTOR = ".ribbon-stat b, .turn-count, .turn-live, .victory-entry, [data-live-time], .diplomacy-rank, .diplomacy-elo-value, .diplomacy-elo-delta-value, .diplomacy-expected span";
const tabularHudLastValue = new WeakMap();
function hudTextSameTabularShape(prev, next) {
  if (typeof prev !== "string" || typeof next !== "string") return false;
  if (next === prev) return true;
  return prev.replace(/\d/g, "0") === next.replace(/\d/g, "0");
}
function noteHudTextBeforeWrite(node) {
  if (node && typeof node.nodeValue === "string" && !tabularHudLastValue.has(node)) {
    tabularHudLastValue.set(node, node.nodeValue);
  }
}
function hudNumericTickKeepsShape(record) {
  if (record.type !== "characterData") return false;
  const target = record.target;
  const host = target?.parentElement;
  if (!host?.closest?.(TABULAR_HUD_SELECTOR)) return false;
  const next = target.nodeValue;
  const prev = record.oldValue ?? tabularHudLastValue.get(target);
  if (typeof next === "string") tabularHudLastValue.set(target, next);
  return hudTextSameTabularShape(prev, next);
}
// The fitter sizes the victory tracker's headings and none of its paths, whose
// rows change places on most turns, and nothing in the two logs of the side
// panel: no `RESPONSIVE_TEXT_RULES` rule reaches in.
function hudOutsideTheFitter(record) {
  const target = record.target;
  return Boolean((target?.closest ? target : target?.parentElement)?.closest?.(".victory-ribbon, .reason-list, .event-list"));
}

// ★★★ A SIZE THE STANDINGS HAVE HELD IS NOT MEASURED AGAIN. A cell's room is its
// column's, so a figure that gains a digit, or two rows that change places, ask
// for a size some cell of that column has had: 84 of 100 fits over a game
// (2026-12-23), each of three layouts of the page. Kept for as long as the
// panel's own size and tracks are (`responsiveTypeRootEpoch`); a page that comes
// to rest is still fitted from nothing (`settleResponsiveType`).
const hudFitsKnown = new WeakMap();
function hudFitsOf(root) {
  const epoch = responsiveTypeRootEpoch.get(root) || 0;
  let known = hudFitsKnown.get(root);
  if (known?.epoch !== epoch) hudFitsKnown.set(root, known = {epoch, fits:new Map(), columns:new Map(), worn:new Map(), full:new Map()});
  return known;
}
// Every column is a share of the table's width. A turn whose sizes are all known
// reads no box, so a table that is given another width says so here: a wider
// turn plate beside it, or a scroll bar at its edge.
// The table says its width when it is first watched too, so a fit from nothing
// notes the one it is for: the first world was fitted twice.
let standingsWidthFitted = 0;
// Less the border and the scroll bar.
function standingsWidth(table) {
  return table.getBoundingClientRect().width - (table.offsetWidth - table.clientWidth);
}
function noteStandingsWidth(entries) {
  const table = entries.find(entry => entry.target.classList.contains("diplomacy-ribbon"));
  const width = table ? standingsWidth(table.target) : 0;
  if (!table || Math.abs(width - standingsWidthFitted) < .5) return;
  standingsWidthFitted = width;
  scheduleResponsiveType(document.getElementById("playerhud"));
}
function hudFitPlace(element, root) {
  // All the cell says, for the marks beside a name take their room from it.
  const cell = root?.id === "playerhud" ? element.closest("[data-hud-col]") : null;
  if (!cell) return null;
  let place = `${element.textContent}|${cell.textContent}|${element.className}`.replace(/\d/g, "0");
  for (let up = element.parentElement; up && up !== root; up = up.parentElement)
    place += `|${up.className}|${up.dataset.hudCol || ""}`;
  return place;
}
// A column fitted `together` has the size of its tightest cell: that size holds
// for as long as the column holds the same cells, in whichever rows. Listed
// once a pass (`fitResponsiveType` clears it): no cell's words change within one.
const hudColumnsThisPass = new Map();
function hudColumnCells(rule, root, targets) {
  let cells = hudColumnsThisPass.get(rule);
  if (cells === undefined) {
    const places = [];
    for (const [element, its] of targets) if (its === rule) places.push(hudFitPlace(element, root));
    hudColumnsThisPass.set(rule, cells = places.sort().join("\n"));
  }
  return cells;
}
// The sizes one rule's cells have held; a `together` column's for each set of
// cells it has held, for a mark that comes and goes brings the old set back. It
// is known again if that set had the size the column wears now (`worn`): with
// another, every cell of it is owed one, and it is measured as a new set is.
const HUD_COLUMNS_KEPT = 24;
function hudFitsHeld(known, rule, root, targets, make = false) {
  let held = known.fits;
  let name = rule;
  if (rule.together) {
    held = known.columns.get(rule);
    if (!held) { if (!make) return undefined; known.columns.set(rule, held = new Map()); }
    name = hudColumnCells(rule, root, targets);
    if (make && !held.has(name) && held.size >= HUD_COLUMNS_KEPT) held.delete(held.keys().next().value);
  }
  let fits = held.get(name);
  if (!fits && make) held.set(name, fits = new Map());
  return fits;
}
// A figure alone in its cell stands within a longer one that fitted there at
// full size: the figures are as wide as each other, so "00" fits where "000" did.
function hudFigureShape(element, rule, place) {
  if (rule.together || !element.matches(TABULAR_HUD_SELECTOR)) return null;
  const words = element.textContent;
  if (!/\d/.test(words) || element.closest("[data-hud-col]").textContent !== words) return null;
  const shape = words.replace(/\d/g, "0");
  // The wash behind the figure that leads its column takes no room from it.
  return {shape, among:place.slice(2 * shape.length + 1).replace(/^(\|*ribbon-stat \w+) category-leader/, "$1")};
}
function hudShapeWithin(shape, longer) {
  let at = 0;
  for (const letter of longer) if (letter === shape[at]) at++;
  return at === shape.length;
}
function rememberHudFit(element, fit, root, targets) {
  const place = hudFitPlace(element, root);
  if (place === null) return;
  const known = hudFitsOf(root);
  hudFitsHeld(known, fit.rule, root, targets, true).set(place, {css:fit.css, clipped:fit.clipped, box:fit.box});
  if (fit.rule.together) known.worn.set(fit.rule, fit.css);
  const figure = !fit.clipped && fit.css === `${fit.rule.max}px` ? hudFigureShape(element, fit.rule, place) : null;
  if (!figure) return;
  let full = known.full.get(fit.rule);
  if (!full) known.full.set(fit.rule, full = new Map());
  const longest = full.get(figure.among);
  if (longest === undefined || hudShapeWithin(longest, figure.shape)) full.set(figure.among, figure.shape);
}
function recallHudFit(element, rule, root, targets) {
  const place = hudFitPlace(element, root);
  if (place === null) return false;
  const known = hudFitsOf(root);
  let fit = hudFitsHeld(known, rule, root, targets)?.get(place);
  if (!fit) {
    const figure = known.full.has(rule) ? hudFigureShape(element, rule, place) : null;
    const longest = figure && known.full.get(rule).get(figure.among);
    if (!longest || !hudShapeWithin(figure.shape, longest)) return false;
    fit = {css:`${rule.max}px`, clipped:false, box:""};   // read when the boxes next are
  }
  if (rule.together && known.worn.get(rule) !== fit.css) return false;
  if (element.style.fontSize !== fit.css) element.style.fontSize = fit.css;
  if (fit.clipped) element.dataset.fitClipped = "true";
  else if ("fitClipped" in element.dataset) delete element.dataset.fitClipped;
  responsiveTypeFits.set(element, {rule, text:element.textContent, look:element.className,
                                   css:element.style.fontSize, clipped:fit.clipped, box:fit.box, epoch:known.epoch});
  return true;
}

// A paused poll that returns the exact same unchanged world snapshot owes no
// DOM rebuild or map repaint: skipping it stops idle paused frames from
// churning Blink Oilpan DOM nodes, forced layouts, and minimap redraws.
function samePausedSnapshot(cur, next) {
  return cur?.paused === true && next?.paused === true &&
    cur.restart_in === next.restart_in && samePaintedWorld(cur, next);
}
function samePaintedWorld(cur, next) {
  if (cur.seed !== next.seed || cur.turn !== next.turn ||
      stateFrameSequence(cur) !== stateFrameSequence(next)) return false;
  if (cur.winner !== next.winner || cur.victory_type !== next.victory_type ||
      cur.view_player !== next.view_player || cur.spectate !== next.spectate ||
      cur.pace !== next.pace) return false;
  if (Array.isArray(next.map?.tiles) || (next.map?.tiles_changed?.length || 0) > 0) return false;
  if ((cur.players?.length || 0) !== (next.players?.length || 0) ||
      (cur.cities?.length || 0) !== (next.cities?.length || 0) ||
      (cur.units?.length || 0) !== (next.units?.length || 0) ||
      (cur.events?.length || 0) !== (next.events?.length || 0)) return false;
  return Boolean(paintedFrame && paintedFrame.seed === next.seed &&
                 paintedFrame.turn === next.turn &&
                 paintedFrame.sequence === stateFrameSequence(next));
}

// A finished world stands still too, but it is not paused: the count to the
// next game runs, so every poll differed from the last by that number, and the
// globe, the chart and every panel were painted again under the result for each
// one, as fast as the page could ask (2026-12-22, docs/VIEWER_SMOOTHNESS.md).
// The world is painted once. A later answer that brings nothing but the count
// moves the count, and this returns how long to wait before asking again: never
// past the end of the count, so the next game opens when it always did. Zero
// means the answer has something to paint.
const FINISHED_POLL_MS = 200;
function heldFinishedWorld(cur, next) {
  if (!cur || !next || !gameFinished(cur) || !gameFinished(next)) return 0;
  if (cur.paused === true || next.paused === true) return 0;
  const left = Number(next.restart_in_ms ?? next.restart_in * 1000);
  if (!(left > 0) || cur.restart_in === undefined || !document.getElementById("respawn") ||
      next.ai_reasoning?.thoughts?.length || !samePaintedWorld(cur, next)) return 0;
  for (const name of ["restart_in", "restart_in_ms", "restart_hold", "between_game_countdown_ms", "always_play_on"]) cur[name] = next[name];
  updateBetweenGameCountdownControl(next);
  syncAlwaysPlayOn(next);
  syncExhibitionCountdown(next);
  return Math.min(FINISHED_POLL_MS, left);
}

let playerHudMetricsKey = null;
let playerHudMetricsHud = null;
let playerHudMetricsValues = null;
let playerHudPitchKey = null;
let playerHudPitchValue = null;
const playerHudMetricsObserver = typeof ResizeObserver === "function"
  ? new ResizeObserver(() => { playerHudMetricsKey = null; playerHudPitchKey = null; })
  : null;
function playerHudMetricsCacheKey(hud) {
  if (!hud) return "";
  const ribbon = hud.querySelector?.(".diplomacy-ribbon");
  const plate = hud.querySelector?.(".victory-turn");
  return [
    hud.dataset?.typeSize || "",
    hud.className || "",
    hud.style?.getPropertyValue?.("--turn-plate-width") || "",
    hud.style?.getPropertyValue?.("--hud-columns") || "",
    ribbon?.style?.getPropertyValue?.("--hud-rows") || "",
    plate ? 1 : 0,
    ribbon ? 1 : 0,
    typeof SPEC !== "undefined" && SPEC ? 1 : 0,
    typeof livePause !== "undefined" && livePause?.available ? 1 : 0,
  ].join("|");
}
function ensurePlayerHudMetricsCache(hud) {
  if (hud !== playerHudMetricsHud) {
    playerHudMetricsObserver?.disconnect();
    playerHudMetricsHud = hud;
    if (hud && playerHudMetricsObserver) {
      try { playerHudMetricsObserver.observe(hud, {box: "border-box"}); } catch (_) {}
    }
    playerHudMetricsKey = null;
    playerHudMetricsValues = null;
    playerHudPitchKey = null;
  }
  const key = playerHudMetricsCacheKey(hud);
  if (playerHudMetricsKey === key && playerHudMetricsValues) return playerHudMetricsValues;
  playerHudMetricsKey = key;
  playerHudMetricsValues = {plateNeed: null, chrome: null};
  return playerHudMetricsValues;
}

function playerHudRowPitch() {
  const hud = document.getElementById("playerhud");
  const key = hud ? `${hud.dataset?.typeSize || ""}|${hud.className || ""}` : "";
  if (hud && hud === playerHudMetricsHud && playerHudPitchKey === key && playerHudPitchValue !== null)
    return playerHudPitchValue;
  const style = hud ? getComputedStyle(hud) : null;
  const height = Number.parseFloat(style?.getPropertyValue("--hud-row-height"));
  const gap = Number.parseFloat(style?.getPropertyValue("--hud-row-gap"));
  const pitch = (Number.isFinite(height) ? height : PLAYER_HUD_ROW_HEIGHT) +
    (Number.isFinite(gap) ? gap : PLAYER_HUD_ROW_GAP);
  if (hud && hud === playerHudMetricsHud) { playerHudPitchKey = key; playerHudPitchValue = pitch; }
  return pitch;
}

// The height the seats take by default: a row each up to six, in whole rows
// no taller than the map's share.
function playerHudSeatHeight(seats, mapHeight) {
  const room = Math.floor((mapHeight * playerHudMapShare - playerHudChrome) /
    playerHudRowPitch());
  return playerHudContentHeight(Math.min(seats, PLAYER_HUD_DEFAULT_ROWS, Math.max(0, room)));
}

function playerHudContentHeight(rows) {
  // A watched world's turn plate opens with its live stopwatch, a section of
  // its own above the age, so its floor keeps one more row's room: early on,
  // with two civilizations met, the stopwatch otherwise pushed the plate's
  // whole list — the Map row first — out of the masthead.
  const floor = PLAYER_HUD_MIN_HEIGHT + (SPEC ? playerHudRowPitch() : 0);
  return Math.max(floor, playerHudChrome + rows * playerHudRowPitch());
}

// The turn box's turn count is the height's floor: a short roster's table can
// end above it. The list under the count (Mode, POV, the civilizations and
// city-states left) no longer makes the masthead taller than its rows
// (operator 2026-12-06, above); it is covered until the box is pulled taller,
// as Edge of Tomorrow's minimized masthead first did (operator 2026-11-26).
// Read after each draw into `turnPlateNeed` (app.js). A folded box asks
// for nothing. Cached across turns while the masthead's structure and box
// stay unchanged so numeric updates do not force a synchronous layout.
function measureTurnPlateNeed(hud) {
  const cached = ensurePlayerHudMetricsCache(hud);
  if (cached.plateNeed !== null) return cached.plateNeed;
  const plate = hud.querySelector(".victory-turn");
  const count = plate?.querySelector(".turn-count");
  const box = plate?.getBoundingClientRect();
  if (!count || !box.height) return cached.plateNeed = 0;
  // 8px: the plate's own bottom padding and border, under its turn count.
  return cached.plateNeed = Math.ceil(count.getBoundingClientRect().bottom - box.top + 8 +
    hud.getBoundingClientRect().height - box.height);
}

// What the drawn masthead spends besides its rows (`playerHudChrome`): its
// height less the ribbon's, less the gap the last row leaves unused. Nothing
// to read while the standings are folded away.
function measurePlayerHudChrome(hud) {
  const cached = ensurePlayerHudMetricsCache(hud);
  if (cached.chrome !== null) return cached.chrome;
  const ribbon = hud.querySelector(".diplomacy-ribbon");
  if (!ribbon?.getClientRects().length) return playerHudChrome;
  const gap = Number.parseFloat(getComputedStyle(ribbon).rowGap);
  return cached.chrome = Math.round(hud.getBoundingClientRect().height - ribbon.getBoundingClientRect().height -
    (Number.isFinite(gap) ? gap : PLAYER_HUD_ROW_GAP));
}

// Steady-turn #playerhud patching: cache the turn plate and per-row HTML so
// unchanged rows skip <template> parsing and detached DOM allocation.
let hudPatchTemplate = null;
const playerHudPartsCache = new WeakMap();
let pendingHudParts = null;
function hudPatchParse(markup) {
  if (!hudPatchTemplate) hudPatchTemplate = document.createElement("template");
  hudPatchTemplate.innerHTML = markup;
  return hudPatchTemplate.content;
}
function clearHudPatchTemplate() {
  if (hudPatchTemplate) hudPatchTemplate.innerHTML = "";
}
// A change of rank used to give each row the other player's colours, names,
// buttons and labels. Move the cards first, then patch each against its own
// markup. Require the same seats, each in one row, and leave focus alone.
function alignPlayerHudRows(ribbon, prev, parts) {
  const was = prev.rowSeats, now = parts.rowSeats;
  if (!was || !now || was.length !== prev.rowStrings.length || now.length !== was.length ||
      now.every((id, i) => id === was[i]) || ribbon.contains(document.activeElement)) return prev.rowStrings;
  const bySeat = new Map(was.map((id, i) => [id, i]));
  const cards = [], rows = [];
  for (const id of now) {
    const index = bySeat.get(id);
    if (index === undefined) return prev.rowStrings;
    bySeat.delete(id);
    cards.push(ribbon.children[index]);
    rows.push(prev.rowStrings[index]);
  }
  // Cards still at their old rank are already in order. The cards
  // between them are put in place immediately before their successors.
  let next = null;
  for (let i = cards.length - 1; i >= 0; i--) {
    if (was[i] !== now[i] && cards[i].nextSibling !== next) ribbon.insertBefore(cards[i], next);
    next = cards[i];
  }
  return rows;
}
function patchPlayerHudFast(root, parts) {
  const prev = playerHudPartsCache.get(root);
  if (!prev || prev.rowStrings.length !== parts.rowStrings.length) return false;
  const plate = root.querySelector("section.victory-turn");
  const ribbon = root.querySelector(".diplomacy-ribbon");
  if (!plate || !ribbon || ribbon.children.length !== parts.rowStrings.length) return false;
  if (parts.turnPlate !== prev.turnPlate && !hudWriteChanges(plate, parts.turnPlate, prev.turnPlate)) {
    const parsed = hudPatchParse(parts.turnPlate);
    const fresh = parsed.firstElementChild;
    if (!fresh || parsed.childElementCount !== 1 || fresh.nodeName !== plate.nodeName) {
      clearHudPatchTemplate(); return false;
    }
    patchHudAttributes(plate, fresh);
    patchHudChildren(plate, fresh);
    hudRemember(plate, parts.turnPlate);
  }
  if (prev.windowed !== parts.windowed) ribbon.classList.toggle("hud-windowed", parts.windowed);
  if (prev.rows !== parts.rows) setCssProp(ribbon.style, "--hud-rows", String(parts.rows));
  const before = alignPlayerHudRows(ribbon, prev, parts);
  for (let i = 0; i < parts.rowStrings.length; i++) {
    const rowHtml = parts.rowStrings[i];
    if (rowHtml === before[i]) continue;
    const live = ribbon.children[i];
    if (live && hudWriteChanges(live, rowHtml, before[i])) continue;
    const parsed = hudPatchParse(rowHtml);
    const fresh = parsed.firstElementChild;
    if (!live || !fresh || parsed.childElementCount !== 1 || fresh.nodeName !== live.nodeName) {
      clearHudPatchTemplate(); return false;
    }
    patchHudAttributes(live, fresh);
    patchHudChildren(live, fresh);
    hudRemember(live, rowHtml);
  }
  clearHudPatchTemplate();
  playerHudPartsCache.set(root, parts);
  return true;
}

// ---------------------------------------------- a panel's changes, by its text
// A turn changes some 200 of the 3,000 tags and runs of text the standings and
// the victory tracker are written with, and their shape on one turn in fifty.
// Reading all of it as HTML to find those was a tenth of a slow computer's turn
// (2026-12-22, docs/VIEWER_SMOOTHNESS.md). So the markup is compared with the
// markup before it as text, and what differs is written to the nodes it named.
//
// A part with a `data-key` is compared with the part that had its key, and
// follows its key when the order changes, as in `patchHudChildren`. Whatever
// this cannot be sure of (another shape, a menu, a node somebody else has
// replaced) it leaves to that patch, whole, and has written none of it.
const HUD_PART = "\0";
const HUD_VOID_TAG = /^<(?:area|br|col|embed|hr|img|input|link|meta|source|track|wbr)\b/i;
const HUD_OTHER_ENTITY = /&(?!(?:amp|lt|gt|quot|#39|nbsp);)/;
const HUD_ENTITIES = {amp:"&", lt:"<", gt:">", quot:'"', "#39":"'", nbsp:"\u00a0"};
const hudRemembered = new WeakMap();

// The markup as a tree of its keyed parts: each with its own tags and text in
// order, a mark where a part inside it stands, and those parts by key.
function hudParts(markup) {
  const part = () => ({tokens:[], parts:new Map(), order:[], live:null, nodes:[]});
  const root = part(), open = [];
  let at = root, depth = 0;
  const keyed = markup.includes(' data-key="');
  const pieces = markup.split(/(<[^>]*>)/);
  for (let i = 0; i < pieces.length; i++) {
    const piece = pieces[i];
    if (!(i & 1)) { if (piece) at.tokens.push(piece); continue; }
    if (piece[1] === "/") {
      at.tokens.push(piece);
      if (--depth === 0 && open.length) [at, depth] = open.pop();
      continue;
    }
    const key = keyed && i > 1 ? / data-key="([^"]*)"/.exec(piece)?.[1] : undefined, ends = HUD_VOID_TAG.test(piece);
    if (key !== undefined) {
      if (at.parts.has(key) || ends) return null;
      const inner = part();
      at.tokens.push(HUD_PART); at.parts.set(key, inner); at.order.push(key);
      open.push([at, depth]);
      at = inner; depth = 0;
    }
    at.tokens.push(piece);
    if (!ends) depth++;
  }
  return depth === 0 && !open.length ? root : null;
}
function hudUnescaped(text) {
  return text.includes("&") ? text.replace(/&(amp|lt|gt|quot|#39|nbsp);/g, (_, name) => HUD_ENTITIES[name]) : text;
}
const hudTagName = tag => /^<([^\s>\/]+)/.exec(tag)?.[1].toLowerCase();

// Match a part to the nodes it stands for, starting at `node`: false when the
// document holds anything the markup does not say.
function hudMatch(part, node) {
  const inside = [];
  let next = node, asked = 0;
  part.live = node; part.nodes.length = 0;
  for (let i = 0; i < part.tokens.length; i++) {
    const token = part.tokens[i];
    if (token[0] === "<" && token[1] === "/") {
      if (next || !inside.length) return false;
      next = inside.pop().nextSibling;
      continue;
    }
    if (!next) return false;
    if (token === HUD_PART) {
      const key = part.order[asked++];
      if (next.nodeType !== 1 || next.getAttribute("data-key") !== key || !hudMatch(part.parts.get(key), next)) return false;
      next = next.nextSibling;
    } else if (token[0] === "<") {
      if (next.nodeType !== 1 || next.localName !== hudTagName(token)) return false;
      part.nodes[i] = next;
      if (HUD_VOID_TAG.test(token)) next = next.nextSibling;
      else { inside.push(next); next = next.firstChild; }
    } else {
      if (next.nodeType !== 3 || next.nodeValue !== hudUnescaped(token)) return false;
      part.nodes[i] = next; next = next.nextSibling;
    }
  }
  return !inside.length && (part.whole || !next);
}
function hudRemember(live, markup, within = false) {
  const root = hudParts(markup);
  // An element's own markup ends with it; what a panel holds ends with the panel.
  const mark = part => { part.whole = true; part.parts.forEach(mark); };
  if (root) { root.parts.forEach(mark); root.whole = !within; }
  if (root && hudMatch(root, within ? live.firstChild : live)) hudRemembered.set(live, {markup, root});
  else hudRemembered.delete(live);
}

// A masthead patched whole may have put other nodes where its rows' were.
function hudForgetRows(root) {
  for (const live of root.querySelectorAll("section.victory-turn, .diplomacy-ribbon > *")) hudRemembered.delete(live);
}

// What turns `was` into `now`, as writes to make: false when it takes more.
function hudDifferences(was, now, writes, moves) {
  if (was.tokens.length !== now.tokens.length || was.order.length !== now.order.length) return false;
  for (let i = 0, run = 0, asked = 0; i <= was.tokens.length; i++) {
    const a = was.tokens[i], b = now.tokens[i];
    // Parts that stand side by side may change places, and only those.
    if (a === HUD_PART && b === HUD_PART) { asked++; continue; }
    if (asked > run) {
      const before = was.order.slice(run, asked), after = now.order.slice(run, asked);
      if (before.some((key, k) => key !== after[k])) {
        const held = new Set(before);
        if (!after.every(key => held.delete(key))) return false;
        moves.push([before.map(key => was.parts.get(key).live), after.map(key => was.parts.get(key).live)]);
      }
      run = asked;
    }
    if (a === b) continue;
    if (a === HUD_PART || b === HUD_PART) return false;
    const node = was.nodes[i];
    if (!node?.isConnected || HUD_OTHER_ENTITY.test(b)) return false;
    if (a[0] !== "<" && b[0] !== "<") { writes.push([node, null, hudUnescaped(b)]); continue; }
    if (a[0] !== "<" || b[0] !== "<" || a[1] === "/" || b[1] === "/") return false;
    const name = hudTagName(b);
    if (name !== hudTagName(a) || /^(?:select|option|input|textarea)$/.test(name)) return false;
    const had = hudAttributes(a, name), has = hudAttributes(b, name);
    if (!had || !has) return false;
    writes.push([node, had, has]);
  }
  for (const [key, part] of now.parts) {
    const held = was.parts.get(key);
    if (!held?.live.isConnected || !hudDifferences(held, part, writes, moves)) return false;
    part.live = held.live; part.nodes = held.nodes;
  }
  return true;
}
// A tag's attributes by name, or null for a tag written any other way than
// `name="value"` and bare names: a quote left open is a `>` inside a value.
// Read each attribute at the end of the previous one. A gap is a tag
// for the browser to parse. Nothing to replace or to collect between matches.
function hudAttributes(tag, name) {
  const named = new Map();
  const attribute = /\s+([^\s"'=<>\/]+)(?:="([^"]*)")?(?=\s|>)/y;
  attribute.lastIndex = 1 + name.length;
  while (attribute.lastIndex < tag.length - 1) {
    const at = attribute.lastIndex, found = attribute.exec(tag);
    if (!found) return tag.slice(at, -1).trim() ? null : named;
    if (!named.has(found[1])) named.set(found[1], found[2] ?? "");
  }
  return named;
}
// Bring `live` from the markup it was last given to `markup`. False, with
// nothing written, when it is not known to hold `before` or the change is one
// of shape. `within` is for a panel given what it holds, not its own tag.
function hudWriteChanges(live, markup, before = null, within = false) {
  const held = hudRemembered.get(live);
  if (!held || (before !== null && held.markup !== before)) return false;
  const now = hudParts(markup), writes = [], moves = [];
  if (!now || !hudDifferences(held.root, now, writes, moves)) return false;
  now.live = held.root.live; now.nodes = held.root.nodes;
  for (const [node, had, has] of writes) {
    if (had === null) { noteHudTextBeforeWrite(node); node.nodeValue = has; continue; }
    for (const [name, value] of has)
      if (had.get(name) !== value) node.setAttribute(name, hudUnescaped(value));
    for (const name of had.keys())
      if (!has.has(name) && !HUD_PATCH_KEEPS.has(name)) node.removeAttribute(name);
  }
  for (const [before, after] of moves) {
    const parent = before[0].parentNode;
    let next = before.at(-1).nextSibling;
    for (let i = after.length - 1; i >= 0; i--) {
      if (after[i].nextSibling !== next) parent.insertBefore(after[i], next);
      next = after[i];
    }
  }
  hudRemembered.set(live, {markup, root:now});
  return true;
}
