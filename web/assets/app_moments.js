"use strict";
// What finishing something feels like.
//
// A technology, a wonder or a new era used to arrive as one more icon in the
// notification rail, in silence. These are the payoffs a turn is played for,
// so each now gets a banner and a sound. Nothing here changes the game: it
// reads the turn's events, shows them, and gets out of the way. Banners never
// block the map, and the rail keeps its record of everything.
const MOMENT_LIFE_MS = 5000;
const MOMENT_BIG_LIFE_MS = 7500;
const MOMENT_STACK = 2;      // on screen at once; the rest wait their turn
const MOMENT_PER_TURN = 5;   // a late-game turn can finish a dozen things
const SOUND_PREFERENCE_KEY = "civvis-sound-v1";

// ------------------------------------------------------------------ sound
// Every sound is synthesised here, so the site ships no audio files and a
// player who keeps it muted pays nothing. A browser will not start audio before
// the first gesture, which is why the context is made on demand.
let soundEnabled = true;
try { soundEnabled = localStorage.getItem(SOUND_PREFERENCE_KEY) !== "off"; } catch (_) {}
let audioCtx = null, audioOut = null;
// An open device runs a thread hundreds of times a second whether or not
// anything sounds, so it is closed a little after the last sound.
const SOUND_REST_MS = 8000;
const SOUND_LATE_MS = 400;
let soundAt = 0, soundResting = 0;
function soundRest() {
  soundResting = 0;
  const left = soundAt + SOUND_REST_MS - performance.now();
  if (left > 0) soundResting = setTimeout(soundRest, left);
  else if (audioCtx.state === "running") {
    // A sound asked for while it closes has it open again.
    audioCtx.suspend().then(() => { if (soundAt + SOUND_REST_MS > performance.now()) audioReady(); }, () => {});
  }
}
function audioReady() {
  if (!soundEnabled) return null;
  const Context = window.AudioContext || window.webkitAudioContext;
  if (!Context) return null;
  if (!audioCtx) {
    audioCtx = new Context();
    audioOut = audioCtx.createGain();
    audioOut.gain.value = .5;
    audioOut.connect(audioCtx.destination);
  }
  soundAt = performance.now();
  if (!soundResting) soundResting = setTimeout(soundRest, SOUND_REST_MS);
  if (audioCtx.state === "suspended") audioCtx.resume().catch(() => {});
  return audioCtx.state === "running" ? audioCtx : null;
}
function sfxTone(freq, {at = 0, dur = .3, gain = .1, type = "sine", to = 0} = {}) {
  const context = audioReady();
  if (!context) return;
  const start = context.currentTime + at;
  const osc = context.createOscillator(), env = context.createGain();
  osc.type = type;
  osc.frequency.setValueAtTime(freq, start);
  if (to) osc.frequency.exponentialRampToValueAtTime(to, start + dur);
  env.gain.setValueAtTime(.0001, start);
  env.gain.exponentialRampToValueAtTime(gain, start + Math.min(.02, dur / 4));
  env.gain.exponentialRampToValueAtTime(.0001, start + dur);
  osc.connect(env).connect(audioOut);
  osc.start(start);
  osc.stop(start + dur + .02);
}
function thud({at = 0, dur = .22, gain = .22, cutoff = 420} = {}) {
  const context = audioReady();
  if (!context) return;
  const start = context.currentTime + at;
  const length = Math.ceil(context.sampleRate * dur);
  const buffer = context.createBuffer(1, length, context.sampleRate);
  const data = buffer.getChannelData(0);
  for (let i = 0; i < length; i++) data[i] = (Math.random() * 2 - 1) * (1 - i / length);
  const source = context.createBufferSource(), filter = context.createBiquadFilter();
  const env = context.createGain();
  source.buffer = buffer;
  filter.type = "lowpass"; filter.frequency.value = cutoff;
  env.gain.setValueAtTime(gain, start);
  env.gain.exponentialRampToValueAtTime(.0001, start + dur);
  source.connect(filter).connect(env).connect(audioOut);
  source.start(start);
}
const arpeggio = (notes, step, options) =>
  notes.forEach((freq, i) => sfxTone(freq, {...options, at: i * step}));
const GAME_SOUNDS = {
  click: () => sfxTone(1320, {dur: .05, gain: .025, type: "triangle"}),
  endTurn: () => { sfxTone(196, {dur: .45, gain: .1}); sfxTone(294, {dur: .45, gain: .06, at: .04}); },
  newTurn: () => arpeggio([392, 587], .09, {dur: .32, gain: .06, type: "triangle"}),
  research: () => arpeggio([523, 659, 784], .08, {dur: .38, gain: .07, type: "triangle"}),
  civic: () => arpeggio([440, 554, 740], .09, {dur: .42, gain: .06}),
  city: () => { for (const freq of [262, 330, 392]) sfxTone(freq, {dur: .8, gain: .06, type: "triangle"}); },
  person: () => arpeggio([659, 880, 1319], .1, {dur: .6, gain: .05}),
  wonder: () => {
    for (const freq of [196, 294, 392]) sfxTone(freq, {dur: 1.6, gain: .06, type: "triangle"});
    arpeggio([587, 784, 988, 1175], .14, {dur: .9, gain: .05, at: .2});
  },
  era: () => {
    for (const freq of [131, 196, 262]) sfxTone(freq, {dur: 2, gain: .07, type: "sawtooth"});
    arpeggio([392, 523, 659, 784], .18, {dur: 1, gain: .05, type: "triangle"});
  },
  war: () => { thud(); thud({at: .24}); sfxTone(98, {dur: .7, gain: .1, type: "sawtooth", to: 73}); },
  contact: () => arpeggio([294, 440, 392], .16, {dur: .5, gain: .06, type: "triangle"}),
};
// A closed device takes a moment to open, and the sound waits for it: not for
// long, since a browser may hold it closed until the next press.
function playSound(name) {
  const sound = GAME_SOUNDS[name], play = () => { try { sound(); } catch (_) {} };
  if (!sound || !soundEnabled) return;
  try { if (audioReady() || !audioCtx) return play(); } catch (_) { return; }
  const asked = performance.now();
  audioCtx.resume().then(() => { if (soundEnabled && performance.now() - asked < SOUND_LATE_MS) play(); }, () => {});
}
function setSoundEnabled(on) {
  soundEnabled = on;
  try { localStorage.setItem(SOUND_PREFERENCE_KEY, on ? "on" : "off"); } catch (_) {}
  if (on) playSound("click");
  else if (audioCtx) audioCtx.suspend().catch(() => {});
}
function toggleSound() {
  setSoundEnabled(!soundEnabled);
  drawCivTop();
}
const soundButtonLabel = () => soundEnabled ? "Mute sound" : "Turn sound on";
// A click on any control in a game ticks. The canvas stays quiet: selecting
// tiles is not worth a sound, and it would never stop.
const SOUND_CONTROLS = "button, summary, [role=button]";
document.addEventListener("click", event => {
  if (!state || SPEC) return;
  if (event.target.closest?.(SOUND_CONTROLS)) playSound("click");
}, true);
// The press opens a closed device, so it is open by the time the click ticks.
document.addEventListener("pointerdown", event => {
  if (!state || SPEC || !audioCtx || audioCtx.state !== "suspended") return;
  if (event.target.closest?.(SOUND_CONTROLS)) try { audioReady(); } catch (_) {}
}, true);

// ---------------------------------------------------------------- moments
// One line per kind of payoff, in the order they deserve a player's attention
// when a turn has more than it can show.
const MOMENT_KINDS = [
  {kicker: "A new age", test: /^(.+) entered the (.+) era$/i, sound: "era", big: true,
   name: match => `The ${titleCase(match[2])} Era`, note: () => state.me?.age ? `Your civilization is in a ${titleCase(state.me.age)} Age` : "", category: "General"},
  {kicker: "Wonder completed", test: /^(.+) completed (.+)$/, sound: "wonder", big: true,
   name: match => match[2], category: "Cities", place: true},
  {kicker: "City founded", test: /^(.+) founded (.+)$/, sound: "city",
   name: match => match[2], category: "Cities", place: true},
  {kicker: "City captured", test: /^(.+) (?:captured|took over) (?:the city-state )?(.+?)(?: from .+)?$/, sound: "war",
   name: match => match[2], category: "War", place: true, big: true},
  {kicker: "City lost", test: /^(.+) lost (.+) to the Free Cities$/, sound: "war",
   name: match => match[2], category: "War", place: true, big: true},
  {kicker: "Great person", test: /^(.+) recruited (.+)$/, sound: "person",
   name: match => match[2], category: "People", place: true},
  {kicker: "Technology researched", test: /^(.+) researched (.+)$/, sound: "research",
   name: match => match[2], category: "Science", unlocks: "techs"},
  {kicker: "Civic completed", test: /^(.+?) completed (?:the )?(.+) civic$/, sound: "civic",
   name: match => match[2], category: "Culture", unlocks: "civics"},
  // Both the band's owner and its host read this one.
  {kicker: "Your concert", theirs: "A rival's concert", test: /^(.+) played a concert in (.+?): (.+)$/, sound: "wonder",
   name: (match, ours) => ours ? match[2] : `${match[1]} in ${match[2]}`, note: match => match[3],
   category: "Culture", place: true},
];
// What a technology or civic unlocks for the civilization on screen. As in
// Civilization VI, another people's unique units and buildings are not among
// it, nor is anything our own unique ones take the place of.
function treeUnlocks(spec) {
  const civ = state?.players?.[state.player ?? state.view_player]?.civ;
  const tables = ["units", "buildings", "districts", "improvements"];
  const rule = entry => RULES[`${entry.kind}s`]?.[entry.id];
  const replaced = new Set(!civ ? [] : tables.flatMap(table => Object.values(RULES[table] || {}))
    .filter(row => row.unique_to === civ && row.replaces).map(row => row.replaces));
  return (spec?.unlocks || []).filter(entry =>
    !civ || !rule(entry) || (rule(entry).unique_to ? rule(entry).unique_to === civ : !replaced.has(entry.id)));
}
// Who or what stands on a tile an order is aimed at. A row and a column of the
// map tell a player nothing.
function targetWords(pos) {
  const at = thing => thing.pos[0] === pos[0] && thing.pos[1] === pos[1];
  const city = (state.cities || []).find(at), unit = city ? null : (state.units || []).find(u => at(u) && u.owner !== 0);
  if (city) return city.name;
  const tile = unit ? null : TMAP.get(key(pos));
  return unit ? `${(state.players[unit.owner] || {}).civ || ""} ${titleCase(unit.type)}`.trim()
    : titleCase(tile?.wonder || tile?.district || tile?.improvement || tile?.terrain || "tile");
}
// The Grievances each kind of war gives whoever it is declared on (src/game.rs,
// `casus_belli_profile`; src/game/actions.rs, `add_war_grievances`).
const WAR_GRIEVANCES = {surprise_war: 150, formal_war: 100, territorial_war: 75, holy_war: 50, colonial_war: 50,
  retribution_war: 50, ideological_war: 50, golden_age_war: 25, reconquest_war: 0, protectorate_war: 0, liberation_war: 0};
// Cyrus answers for a surprise war as for a Formal War.
const surpriseGrievances = () => state.players[0]?.leader === "Cyrus" ? WAR_GRIEVANCES.formal_war : WAR_GRIEVANCES.surprise_war;
function warWords(kind, target) {
  if (target.is_minor) {
    const suzerain = target.suzerain ? state.players[target.suzerain]?.civ : "";
    return "A surprise war. " + (suzerain
      ? `Its Suzerain (${suzerain}) gains 100 Grievances against you, and every other civilization with an Envoy there 50`
      : "Every civilization with an Envoy there gains 50 Grievances against you");
  }
  const surprise = surpriseGrievances();
  if (kind === "surprise_war") return `A surprise war. They gain ${surprise} Grievances against you, ` +
    "their allies up to half of that and their friends up to a quarter";
  const cost = WAR_GRIEVANCES[kind];
  return cost === undefined ? "A war with a cause"
    : `${cost ? `They gain ${cost} Grievances against you` : "Gives them no Grievances against you"}. A surprise war gives them ${surprise}`;
}
function denounceWords() {
  const wait = {epic: 10, marathon: 15, ultramarathon: 34, super_ultramarathon: 65}[state.game_speed] || 5;
  return `They gain 25 Grievances against you. From ${wait} turns later you may declare a Formal War on them, ` +
    `which gives them ${WAR_GRIEVANCES.formal_war} Grievances; a surprise war gives ${surpriseGrievances()}`;
}
// What a deal trades, where the id is a kind of Great Work.
function workKindWords(kind, amount = 1) {
  const s = amount === 1 ? "" : "s";
  return {writing: `Great Work${s} of Writing`, art: `Great Work${s} of Art`, religious_art: `Great Work${s} of Religious Art`,
    music: `Great Work${s} of Music`, artifact: `Artifact${s}`, relic: `Relic${s}`}[kind] || titleCase(kind);
}
// Quick Deals in four parts: what both sides gain by, what else a rival would sell
// and for how much at least, what is out of reach for now, and what no sum buys.
// `asking_prices` has every good of every met rival, at a price no higher than the
// market's (`quick_deals`), so the market's own rows of things to buy make room.
const DEAL_PARTS = [
  {id: "fair", title: ""},
  {id: "dear", title: "Also for sale", note: "The least they would take, though CIVVIS reckons it is worth less to you"},
  {id: "later", title: "Out of reach for now", note: "The least they would take, and what is in the way"},
  {id: "never", title: "Not for sale at any price", note: "No sum buys these: the rules keep them out of every trade"},
];
function dealsByPart(filter = "all") {
  const parts = {fair: [], dear: [], later: [], never: []}, asks = state?.asking_prices;
  const wanted = (category, direction) => filter === "all" || filter === direction || filter === category;
  (state?.quick_deals || []).forEach((deal, index) => {
    if (asks && deal.direction === "buy") return;
    if (wanted(deal.category, deal.direction)) parts.fair.push({deal, index, list: "quick_deals", gain: +deal.my_value || 0});
  });
  (asks || []).forEach((deal, index) => {
    if (!wanted(deal.category, "buy")) return;
    const gain = deal.worth - deal.price;
    const part = deal.asking === "never" ? "never" : deal.asking !== "open" ? "later" : gain > 0 ? "fair" : "dear";
    parts[part].push({deal, index, list: "asking_prices", gain});
  });
  parts.fair.sort((left, right) => right.gain - left.gain);
  for (const part of [parts.dear, parts.later]) part.sort((left, right) => left.deal.price - right.deal.price);
  return parts;
}
function dealCityName(id) {
  return (state?.cities || []).find(city => city.id === +id)?.name || "a city";
}
// What an asking price is for: "Lyon", "10 Iron", "your captured Spy".
function askedGoods(ask) {
  if (ask.category === "city") return dealCityName(ask.item);
  if (ask.category === "recover_spy") return "your captured Spy";
  const amount = ask.request.resources?.[ask.item] || ask.request.diplomatic_favor || 1;
  return `${amount > 1 ? `${amount} ` : ""}${workKindWords(ask.item)}`;
}
function askingPriceCard({deal, index}, busy) {
  const gold = amount => `${Math.round(amount).toLocaleString("en-US")} Gold`;
  const partner = state.players[deal.partner]?.civ || "Unknown civilization", open = deal.asking === "open";
  const obstacle = deal.why || (deal.short ? `You are ${gold(deal.short)} short` : "");
  const terms = open ? dealTerms(deal.offer, "give") : [`<span class="term give">🪙 ${gold(deal.price)}</span>`];
  return `<article class="quick-deal${open ? "" : " deal-waits"}">
      <div class="deal-icon">${deal.category === "city" ? "🏙" : tradeItemIcon(deal.item)}</div>
      <div class="deal-main"><div class="deal-name">Buy ${askedGoods(deal)}</div>
        <div class="deal-partner">${partner} · ${titleCase(deal.category)} · <span class="mutual-gain" title="The least they would take for it, and what CIVVIS reckons it is worth to you">asks ${gold(deal.price)}, worth about ${gold(deal.worth)} to you</span></div>
        <div class="deal-terms">${terms.join(" ")} <span class="term-arrow">→</span> ${dealTerms(deal.request, "get").join(" ")}</div></div>
      <div class="deal-action">${open
        ? `<button class="primary" onclick="acceptQuickDeal(${index}, 'asking_prices')" ${busy ? "disabled" : ""}>Accept deal</button>`
        : `<span class="deal-obstacle">${obstacle}</span>`}</div>
    </article>`;
}
// One line for each rival and rule, not a card for each capital.
function pricelessLines(rows) {
  const lines = new Map();
  for (const {deal} of rows) {
    const key = `${deal.partner}/${deal.why}`;
    if (!lines.has(key)) lines.set(key, {deal, goods: []});
    lines.get(key).goods.push(askedGoods(deal));
  }
  return [...lines.values()].map(({deal, goods}) => `<div class="deal-priceless"><b>${listInWords(goods)}</b> · ` +
    `${state.players[deal.partner]?.civ || "Unknown civilization"} · ${deal.why}</div>`).join("");
}
// The turns a technology or civic takes from here, with its Eureka or
// Inspiration and any earlier work on it already paid.
const studyBanked = (tree, name) => Number(state.me?.banked_study?.[tree]?.[name]) || 0;
let momentUnlocksRules = null, momentUnlocksIndex = null;
function momentUnlocks(table, name) {
  if (momentUnlocksRules !== RULES) {
    momentUnlocksRules = RULES;
    momentUnlocksIndex = new Map();
  }
  let byName = momentUnlocksIndex.get(table);
  if (!byName) {
    byName = new Map();
    for (const [id, spec] of Object.entries(RULES?.[table] || {}))
      byName.set(studyName(table, id).toLowerCase(), spec);
    momentUnlocksIndex.set(table, byName);
  }
  const spec = byName.get(name.toLowerCase());
  const list = treeUnlocks(spec).map(entry => titleCase(entry.id)).slice(0, 4);
  return list.length ? `Unlocks ${list.join(", ")}` : "";
}
function momentFrom(event) {
  if (event.player !== 0) return null;
  for (const [rank, kind] of MOMENT_KINDS.entries()) {
    if (kind.category !== event.category) continue;
    const match = String(event.text || "").match(kind.test);
    if (!match) continue;
    // One sentence is sent to both sides of a capture, and it reads very
    // differently from the other one.
    const ours = match[1] === state.players?.[0]?.civ;
    const lost = kind.category === "War" && !ours;
    return {rank, kicker: lost ? "City lost" : !ours && kind.theirs || kind.kicker, sound: kind.sound, big: !!kind.big,
      name: kind.name(match, ours), note: kind.unlocks ? momentUnlocks(kind.unlocks, match[2]) : kind.note?.(match) || "",
      pos: kind.place ? event.pos : null};
  }
  return null;
}
// Who the player has met and is fighting. Neither arrives as an event of its
// own: both are facts that change between one turn and the next, so each turn
// is compared with the last. The first look at a world only takes attendance,
// or loading a save would announce every neighbour again.
let rivalsSeen = null, rivalsWorld = null;
function rivalMoments() {
  const rivals = (state.players || []).filter(player =>
    player.id !== 0 && !player.is_minor && !player.is_barbarian && player.alive !== false);
  const known = new Map(rivals.map(player => [player.id, {met: !!player.met, war: !!player.at_war_with_me}]));
  const before = rivalsWorld === state.seed ? rivalsSeen : null;
  rivalsWorld = state.seed;
  rivalsSeen = known;
  if (!before) return [];
  const moments = [];
  for (const rival of rivals) {
    const now = known.get(rival.id), then = before.get(rival.id);
    if (!then) continue;
    if (now.war !== then.war)
      moments.push({rank: 1, kicker: now.war ? "War" : "Peace", sound: now.war ? "war" : "civic",
        big: now.war, name: `${now.war ? "At war with" : "At peace with"} ${rival.civ}`, note: "", pos: null});
    if (now.met && !then.met)
      moments.push({rank: 3, kicker: "First contact", sound: "contact", big: false,
        name: rival.civ, note: rival.leader ? `Led by ${rival.leader}` : "", pos: null});
  }
  return moments;
}
// Who is close to winning. A religion took a player's cities one by one and
// then the game, and nothing on the page said so: the figures stood in the
// World Rankings for whoever opened them. In 21 games played to the end (12-27)
// the marks below came 9 to 25 turns before a Religious victory, 16 to 29
// before a Science one and 3 to 40 before a Diplomatic one. Culture can come at
// a jump, so it is told from half way: 3 to 15.
// Only leaders the player has met are named, as in the rankings.
// The religion that is taking the player's own cities. Half of the games lost to
// one had lost their own cities to it 9 to 66 turns before it led in most of the
// world, and once all are lost a civilization can buy no Missionaries of its own.
function foreignFaith(me, rivals) {
  const mine = (state.cities || []).filter(city => city.owner === 0), counts = new Map();
  // Who founded it is not said of a city, so an ally's cannot be told from a rival's.
  if (state.players.some(player => player.id !== 0 && onTeam(me) && player.team === me.team && player.founded_religion_exists)) return null;
  for (const {religion} of mine) if (religion && religion !== state.me?.religion) counts.set(religion, (counts.get(religion) || 0) + 1);
  const [name, cities] = [...counts].sort((a, b) => b[1] - a[1])[0] || [];
  if (!name) return null;
  const founders = rivals.filter(rival => rival.founded_religion_exists), needs = Math.floor(mine.length / 2) + 1;
  const strangers = state.players.some(player => player.id !== 0 && !player.is_minor && !player.is_barbarian && player.met === false);
  return {name, cities, of: mine.length, needs, leads: cities >= needs, founder: founders.length === 1 && !strangers ? founders[0] : null, help: foreignFaith.help()};
}
foreignFaith.help = () => {
  const own = state.me?.religion, faithful = (state.cities || []).filter(city => city.owner === 0 && own && city.religion === own);
  if (faithful.length) return `Missionaries from a city that still follows ${own} can win cities back.` +
    (faithful.some(city => (city.buildings || []).includes("shrine")) ? " Buy them there with Faith." : " One with a Shrine sells them for Faith.");
  return "Missionaries of another religion can win cities back, and in a war your soldiers can condemn its own.";
};
const RACE_WORDS = {religious: "Religious", science: "Science", culture: "Culture", diplomatic: "Diplomatic", domination: "Domination"};
function victoryThreats() {
  // A decided game that is played on has nothing left to lose, nor has a watcher,
  // and a battlefield is won on the board.
  if (SPEC || !state?.players || watchingBattlefield() || gameFinished() || state.turn_limit === null || (state.players[0] || {}).alive === false) return [];
  const on = lane => state.victory_conditions?.[lane] !== false, me = state.players[0];
  const wins = +state.required_victory_types > 1 ? "completes that victory" : "wins the game";
  const rivals = state.players.filter(player => player.id !== 0 && player.met && player.alive !== false && player.victories
    && !player.is_minor && !player.is_barbarian && !(onTeam(me) && player.team === me.team));
  const nearest = new Map();
  // `last`: one more step wins. `rank`: of two rivals in one race, the nearer.
  const tell = (lane, rival, last, rank, label, detail) => {
    if (on(lane) && !(nearest.get(lane)?.rank >= rank)) nearest.set(lane, {lane, rival: rival.id, last, rank, label, detail});
  };
  const faith = foreignFaith(me, rivals);
  if (faith && on("religious") && (faith.leads || faith.cities + 1 === faith.needs)) {
    const {name, cities, of, needs, leads, founder, help} = faith, whose = founder ? `${founder.civ}'s` : "its founder's";
    nearest.set("faith", {lane: "faith", rival: name, subject: founder?.id, last: leads, passing: true, kicker: "A rival's religion spreads",
      label: leads ? `${name} leads in your civilization` : `${name} is one city from leading in your civilization`,
      detail: `${of === 1 ? "Your only city follows it" : `${cities} of your ${of} cities follow${cities === 1 ? "s" : ""} it`}. ${leads ? "You now count" : `With ${needs} you count`} toward ${whose} Religious Victory. ${help}`});
  }
  for (const rival of rivals) {
    const {religious, science, culture, diplomatic, domination} = rival.victories, name = rival.civ;
    const nears = lane => `${name} nears a ${RACE_WORDS[lane]} Victory`;
    // The server counts a lone civilization among those its own religion must
    // lead in, and a team not at all; a capital count has the whole side in it.
    const converted = religious.converted, abroad = converted - (onTeam(rival) ? 0 : 1);
    if (abroad > 0 && converted < religious.target && 3 * converted >= 2 * religious.target) {
      const last = converted === religious.target - 1;
      // Every other civilization has fallen, and no foreign faith leads here.
      if (last && !onTeam(me) && !faith?.leads && (state.cities || []).some(city => city.owner === 0)) {
        const {cities, of, needs, help} = faith?.founder === rival ? faith : {help: foreignFaith.help()};
        nearest.delete("faith");
        tell("religious", rival, true, 1, `Only your cities stand in ${name}'s way`,
          `Its religion leads in every other civilization. ${cities ? `${cities} of your ${of} cities follow${cities === 1 ? "s" : ""} it, and with ${needs}` : "When it leads in yours too,"} it ${wins}. ${help}`);
      } else tell("religious", rival, last, converted / religious.target, last ? `${name} needs one more civilization` : nears("religious"),
        `Its religion leads in ${converted} of ${religious.target} civilizations and ${wins} when it leads in all of them. Missionaries of another religion, Inquisitors or a war can stop it.`);
    }
    const left = science.project_target - science.projects, far = science.distance_target - science.distance;
    if (left <= 0 && far > 0) {
      const turns = science.speed > 0 ? Math.ceil(far / science.speed) : 0;
      tell("science", rival, true, 9, `${name} has sent its expedition to another star`, `It ${wins} on arrival${turns ? `, in about ${turns === 1 ? "1 turn" : `${turns} turns`}` : ""}.`);
    } else if (left === 1 || left === 2)
      tell("science", rival, left === 1, 3 - left, left === 1 ? `${name} is one launch from its Science Victory` : nears("science"),
        `${left === 1 ? "One more space project" : "Two more space projects"} and the flight, and it ${wins}. A Spy can disrupt its Spaceport, and an army can pillage it.`);
    const drawn = culture.tourists / culture.target;
    if (drawn >= .5 && drawn < 1)
      tell("culture", rival, drawn >= .75, drawn, drawn >= .75 ? nears("culture") : `${name} is half way to a Culture Victory`,
        `It has drawn ${culture.tourists} of the ${culture.target} tourists it needs, and a concert can add many at once. It draws fewer from you without your Open Borders and Trade Routes.`);
    const short = diplomatic.target - diplomatic.points;
    if (short > 0 && short <= 4)
      tell("diplomatic", rival, short <= 2, -short, short > 2 ? nears("diplomatic") : `${name} is ${short === 1 ? "1 point" : "2 points"} from a Diplomatic Victory`,
        `It has ${diplomatic.points} of the ${diplomatic.target} Diplomatic Victory points it needs. The World Congress can take points away.`);
    const side = onTeam(rival) ? state.players.filter(player => player.team === rival.team && !player.is_minor).length : 1;
    if (domination.capitals > side && domination.capitals < domination.target && 3 * domination.capitals >= 2 * domination.target)
      tell("domination", rival, domination.capitals === domination.target - 1, domination.capitals, nears("domination"),
        `It holds ${domination.capitals} of the ${domination.target} original Capitals and ${wins} with all of them.`);
  }
  const turns = (+state.turn_limit || 0) - state.turn, best = Math.max(...rivals.map(rival => rival.victories.score.points));
  if (turns >= 0 && turns <= 20 && me.victories && best > me.victories.score.points) {
    const leader = rivals.find(rival => rival.victories.score.points === best);
    tell("score", leader, turns <= 5, 0, `The game ends ${turns ? `in ${turns === 1 ? "1 turn" : `${turns} turns`}` : "this turn"}, and ${leader.civ} leads`,
      `Its score is ${best} and yours is ${me.victories.score.points}. The highest score wins when the turns run out.`);
  }
  return [...nearest.values()].sort((a, b) => b.last - a.last);
}
// Under the result of a player's own game: what the winner did, what stops it the
// next time, and how near the player came. "Religious victory" says none of it.
function howItWasWon(st, winnerIds) {
  const me = st.players?.[0], winner = st.players?.[winnerIds[0]], lane = st.victory_type, race = winner?.victories?.[lane];
  if (SPEC || !me || !race) return "";
  const mine = winnerIds.includes(0), side = winnerIds.length > 1, They = mine ? "You" : side ? "They" : "It", their = mine ? "Your" : side ? "Their" : "Its";
  const cities = (st.cities || []).filter(city => city.owner === 0), abroad = new Map();
  if (!mine) for (const {religion} of cities) if (religion && religion !== st.me?.religion) abroad.set(religion, (abroad.get(religion) || 0) + 1);
  const [faith, following] = [...abroad].sort((a, b) => b[1] - a[1])[0] || [];
  const [did, stop] = ({
    // The one that leads in the player's own cities is the winner's: it leads everywhere.
    religious: () => [`${their} religion${2 * following > cities.length ? `, ${faith}, leads in every civilization, and ${cities.length === 1 ? "in your city" : `in ${following} of your ${cities.length} cities`}` : " leads in every civilization"}.`,
      "Missionaries of another religion, Inquisitors or a war"],
    science: () => [`${They} finished the space projects, and the expedition reached another star.`,
      "a Spy at the Spaceport, or an army that pillages it"],
    culture: () => [`${They} drew ${race.tourists} visiting tourists and needed ${race.target}.`,
      "more Culture of your own, which keeps your tourists at home, and no Open Borders or Trade Routes with the winner"],
    diplomatic: () => [`${They} reached ${race.target} Diplomatic Victory points.`,
      "votes in the World Congress, which can take points away"],
    domination: () => [`${They} hold${They === "It" ? "s" : ""} all ${race.target} original Capitals.`,
      "one original Capital that does not fall"],
    score: () => [`The turns ran out, and ${their.toLowerCase()} score was the highest: ${race.points}${mine || !me.victories ? "" : ` to your ${me.victories.score.points}`}.`],
  }[lane] || (() => []))();
  if (!did) return "";
  const near = mine ? "" : nearestRace(st, me);
  return `<span class="winner-how">${escapeAttr(did)}${stop && !mine ? ` What stops it: ${escapeAttr(stop)}.` : ""}${near ? `<br>${escapeAttr(near)}` : ""}</span>`;
}
// The race the player was furthest along in, once a quarter of it was done.
function nearestRace(st, me) {
  const {science, culture, religious, diplomatic, domination} = me.victories || {}, on = lane => st.victory_conditions?.[lane] !== false;
  if (!science) return "";
  const flying = science.projects >= science.project_target;
  const [best] = [
    ["science", science.projects / science.project_target, flying ? `your expedition had flown ${Math.floor(science.distance)} of the ${science.distance_target} light-years`
      : `${science.projects} of ${science.project_target} space projects done`],
    ["culture", culture.tourists / culture.target, `${culture.tourists} of the ${culture.target} tourists it takes`],
    // A religion leads at home before it has won anyone over.
    ["religious", religious.converted > 1 ? religious.converted / religious.target : 0, `your religion leading in ${religious.converted} of ${religious.target} civilizations`],
    ["diplomatic", diplomatic.points / diplomatic.target, `${diplomatic.points} of ${diplomatic.target} points`],
    ["domination", domination.capitals > 1 ? domination.capitals / domination.target : 0, `${domination.capitals} of ${domination.target} original Capitals`],
  ].filter(([lane, part]) => on(lane) && part >= .25 && part <= 1).sort((a, b) => b[1] - a[1]);
  return best ? `You were nearest to a ${RACE_WORDS[best[0]]} Victory: ${best[2]}.` : "";
}
// Each is said once, and again when one more step would win.
let racesTold = new Set(), racesWorld = null;
function raceMoments() {
  if (racesWorld !== state.seed) { racesWorld = state.seed; racesTold = new Set(); }
  const fresh = victoryThreats().filter(({lane, rival, last}) => !racesTold.has(`${lane}:${rival}:${last}`) && !racesTold.has(`${lane}:${rival}:true`));
  for (const {lane, rival, subject = rival, last, label, detail} of fresh) {
    racesTold.add(`${lane}:${rival}:${last}`);
    addEvent("⚠", `${label}: ${detail}`, state.turn, state, true, 5, "", "General", [subject]);
  }
  if (fresh.length) drawEvents();
  return fresh.map(({last, label, detail, kicker, passing}) => ({kicker: kicker || (last ? "One step from winning" : "A rival is close to winning"),
    sound: "war", big: last && !passing, slow: true, name: label, note: detail, pos: null}));
}
// A boost lands mid-turn with no event of its own, and it is the best news a
// study can get: a player's scout or quarry just saved them turns of research.
// Each turn is compared with the last, like the rivals above, and the first
// look at a world only takes attendance.
let boostsSeen = null, boostsWorld = null;
function boostMoments() {
  const me = state.me;
  if (!me) return [];
  const held = new Set([...(me.boosted_techs || []).map(name => `tech:${name}`),
    ...(me.boosted_civics || []).map(name => `civic:${name}`)]);
  const before = boostsWorld === state.seed ? boostsSeen : null;
  boostsWorld = state.seed;
  boostsSeen = held;
  if (!before) return [];
  return [...held].filter(id => !before.has(id)).map(id => {
    const [kind, name] = id.split(":");
    return {rank: 4, kicker: kind === "tech" ? "Eureka!" : "Inspiration!", pos: null,
      sound: kind === "tech" ? "research" : "civic", big: false, name: studyName(`${kind}s`, name),
      note: kind === "tech" ? "A head start on this research" : "A head start on this civic"};
  });
}
// What has happened since this was last asked. An event's turn does not say
// whether it is news: rivals move in the turn the player has just ended, and an
// order is answered in the turn it is given. Asking for later turns alone let
// every city founded, and all that rivals did, pass without a word.
let eventsHeard = new Set();
const eventKey = event => `${event.turn}|${event.category}|${event.text}`;
function freshEvents() {
  const events = state.events || [];
  const fresh = events.filter(event => event.turn > noticeSeenTurn && !eventsHeard.has(eventKey(event)));
  eventsHeard = new Set(events.map(eventKey));
  noticeSeenTurn = Math.max(0, state.turn - 1);
  return fresh;
}
// What rivals, storms and unrest did to the player while the others moved. The
// engine writes down wars and captured cities and nothing smaller, so a dead
// soldier, a pillaged farm or a city turned to another faith was only found by
// looking for it. The player's side of the board as they left it is compared
// with the board their next turn opens on.
const LOSS_KINDS = {"⚔": "War", "⚜": "CityState", "⚖": "Diplomacy", "☥": "Faith"};
let seatLeft = null;
// An empty treasury cuts Amenities, and at 10 Gold short it drops a unit a turn. The
// player is told this many turns ahead, once on the way down.
const GOLD_WARNING = 5;
function goldRunway({gold, income}) { return income < 0 ? Math.floor(gold / -income) + 1 : Infinity; }
function seatPicture() {
  const mine = list => (list || []).filter(thing => thing.owner === 0), land = new Map();
  const cities = mine(state.cities).map(({id, name, pos, pop, hp, religion, loyalty, wall_hp, wall_max, food_surplus, loyalty_per_turn, queue, wonders, owned_tiles}) => {
    for (const at of owned_tiles || []) {
      const tile = TMAP.get(key(at)), what = tile?.improvement || tile?.district;
      if (what) land.set(key(at), {what, pos: at, city: name, pillaged: !!tile.pillaged, district: !tile.improvement});
    }
    return {id, name, pos, pop, hp, religion, loyalty, wall_hp, wall_max, food_surplus, loyalty_per_turn, wonders, making: queue?.[0] || {}};
  });
  return {seed: state.seed, turn: state.turn, cities, land, gold: Number(state.me?.gold) || 0, income: Number(state.me?.gold_per_turn) || 0,
    units: mine(state.units).map(({id, type, pos, levied_until}) => ({id, type, pos, levied_until})),
    routes: (state.me?.routes || []).map(({origin, dest, ends}) => ({origin, dest, ends})),
    players: (state.players || []).map(({id, civ, alive, met, is_minor, is_barbarian, suzerain, at_war_with_me, friend, alliance}) =>
      ({id, civ, alive, met, is_minor, is_barbarian, suzerain, at_war_with_me, friend, alliance}))};
}
// The worst first: the banner names the first and lists what follows.
function seatLosses(was, now) {
  const told = [], tell = (icon, label, detail = "", pos = null, tone = "bad") => told.push({icon, label, detail, pos, tone});
  const beside = pos => {
    const [city] = now.cities.map(city => [city.name, whexDist(city.pos, pos)]).sort((a, b) => a[1] - b[1]).filter(([, far]) => far <= 8);
    return city ? ` near ${city[0]}` : "";
  };
  const held = new Set(now.units.map(unit => unit.id)), cityNow = new Map(now.cities.map(city => [city.id, city]));
  // A Trader's own loss is its Trade Route's, and a levied soldier goes home.
  const fallen = was.units.filter(unit => !held.has(unit.id) && unit.type !== "trader" && !(unit.levied_until && unit.levied_until <= now.turn));
  const short = -Math.floor(was.gold + now.income), dropped = short >= 10 && fallen.length > 0;
  for (const unit of fallen)
    if (dropped && fallen.length === 1) tell("⛁", `${titleCase(unit.type)} disbanded: no Gold`, `You were ${short} Gold short`, unit.pos);
    else tell("⚔", `${titleCase(unit.type)} lost${beside(unit.pos)}`, "", unit.pos);
  const purse = (label, detail, tone = "bad") => told.push({icon: "⛁", label, detail, pos: null, tone, act: () => openEmpire("cities")});
  if (dropped && fallen.length > 1) purse("One of them was disbanded: no Gold", `You were ${short} Gold short`);
  if (short > 0 && was.gold > 0) purse("Out of Gold", "Your cities lose Amenities, and at 10 Gold short a unit disbands each turn");
  else if (now.gold > 0 && !was.goldTold && goldRunway(now) <= GOLD_WARNING) {
    const turns = goldRunway(now);
    now.goldTold = true;
    purse(`Gold runs out in ${turns} turn${turns === 1 ? "" : "s"}`, `You lose ${-now.income} a turn. With none, units disband`, "warn");
  }
  const kept = was.cities.filter(city => cityNow.has(city.id)).map(city => [city, cityNow.get(city.id)]);
  for (const [old, city] of kept)
    if (city.hp < old.hp) tell("⚔", `${city.name} was attacked`, `${Math.round(city.hp)} of 200 health`, city.pos);
    else if (city.wall_hp < old.wall_hp) tell("⚔", `The walls of ${city.name} were hit`, `${Math.round(city.wall_hp)} of ${city.wall_max} left`, city.pos);
  for (const [old, city] of kept) if (old.loyalty >= 50 && city.loyalty < 50)
    tell("⚑", `${city.name} may break away`, `Loyalty ${Math.round(city.loyalty)} of 100, ${city.loyalty_per_turn} a turn`, city.pos);
  const ruined = new Map();
  for (const [at, old] of was.land) {
    const tile = now.land.get(at), gone = !tile && !old.district && cityNow.size && now.cities.some(city => city.name === old.city)
      && TMAP.get(at)?.owner === 0 && !TMAP.get(at).wonder;
    if (!gone && !(tile?.pillaged && !old.pillaged)) continue;
    const kind = `${old.city}|${gone}`;
    if (!ruined.has(kind)) ruined.set(kind, {city: old.city, gone, pos: old.pos, what: []});
    ruined.get(kind).what.push(titleCase(old.what));
  }
  for (const {city, gone, pos, what} of ruined.values()) {
    const many = what.length > 2 || what[0] === what[1];
    tell("⌂", `${many ? `${what.length} tiles` : what.join(" and ")} ${gone ? "destroyed" : "pillaged"} at ${city}`, many ? what.join(", ") : "", pos);
  }
  const named = id => (state.cities || []).find(city => city.id === id)?.name;
  for (const route of was.routes) {
    if (!(route.ends > now.turn) || now.routes.some(({origin, dest, ends}) => origin === route.origin && dest === route.dest && ends === route.ends)) continue;
    if (named(route.origin) && named(route.dest)) tell("⇄", `Trade Route from ${named(route.origin)} to ${named(route.dest)} lost`, "Plundered, or closed by a war");
  }
  for (const [old, city] of kept) if (old.making.wonder && city.making.wonder !== old.making.wonder && !city.wonders?.[old.making.wonder])
    tell("★", `Another civilization finished ${titleCase(old.making.wonder)}`, `${city.name} was building it`, city.pos);
  const leaders = new Map(now.players.map(player => [player.id, player]));
  for (const old of was.players) {
    const player = leaders.get(old.id);
    if (!player || player.id === 0 || player.is_barbarian) continue;
    if (old.suzerain === 0 && player.suzerain !== 0 && player.alive)
      tell("⚜", `You are no longer Suzerain of ${player.civ}`, leaders.get(player.suzerain)?.met ? `${leaders.get(player.suzerain).civ} is now` : "");
    if (player.is_minor && player.at_war_with_me && !old.at_war_with_me) tell("⚔", `${player.civ} is at war with you`);
    if (!player.is_minor && player.alive && !player.at_war_with_me) {
      if (old.alliance && !player.alliance) tell("⚖", `Your alliance with ${player.civ} has ended`, "", null, "warn");
      else if (old.friend && !player.friend) tell("⚖", `Your friendship with ${player.civ} has ended`, "", null, "warn");
    }
  }
  for (const [old, city] of kept) if (old.religion !== city.religion && (old.religion || city.religion))
    tell("☥", city.religion ? `${city.name} now follows ${city.religion}` : `${city.name} no longer follows ${old.religion}`, "", city.pos,
      city.religion && city.religion === state.me?.religion ? "good" : "warn");
  for (const [old, city] of kept) if (city.pop < old.pop && old.making.unit !== "settler")
    tell("♟", `${city.name} lost ${old.pop - city.pop === 1 ? "a citizen" : `${old.pop - city.pop} citizens`}`, city.food_surplus < 0 ? "It is starving" : "", city.pos);
  return told;
}
// Asked at every picture of the board, before `announceMoments` shows what waits. Only the player's own End Turn is
// answered: an agent's losses are not theirs to hear, and a turn walked to on
// the timeline does not follow the one that was left.
function tellLosses(opens) {
  const was = seatLeft, now = seatLeft = seatPicture();
  now.goldTold = was?.seed === now.seed && was.goldTold && goldRunway(now) <= GOLD_WARNING;
  if (opens) dropOldNews();
  if (!opens || !turnAdvancePending || autoplaying || was?.seed !== now.seed || was.turn !== now.turn - 1) return [];
  const told = seatLosses(was, now);
  if (told.length && !debuggerView()) {
    const [first, ...rest] = told, more = rest.slice(0, 3).map(one => one.label).join(" · ") + (rest.length > 3 ? ` · and ${rest.length - 3} more` : "");
    momentQueue.unshift({kicker: "Since your last turn", since: true, sound: first.tone === "bad" ? "war" : "civic", big: false, name: first.label, note: more || first.detail, pos: first.pos});
  }
  // The banner leaves and the rail scrolls: the log keeps every one. Written
  // from the last, for it reads newest first.
  for (const {icon, label, detail, pos} of [...told].reverse())
    addEvent(icon, detail ? `${label}: ${detail}` : label, now.turn, state, false, 3, "", LOSS_KINDS[icon] || "Cities", [0], pos);
  if (told.length) drawEvents();
  return told.map(one => ({...one, kind: `fell:${now.turn}:${one.label}`, turn: now.turn}));
}
const momentQueue = [];
let momentsShowing = 0, leaveNews = null;
// "Since your last turn" is about that turn alone. Turns can be ended faster than a
// banner leaves, and "Gold runs out in 5 turns" stood there when it had run out.
function dropOldNews() {
  momentQueue.splice(0, momentQueue.length, ...momentQueue.filter(moment => !moment.since));
  leaveNews?.();
}
function showNextMoment() {
  const host = document.getElementById("moments");
  // A phone has room for one above the panel that asks for an order.
  if (!host || momentsShowing >= (window.CIVVIS_PHONE ? 1 : MOMENT_STACK)) return;
  const moment = momentQueue.shift();
  if (!moment) return;
  momentsShowing++;
  const card = document.createElement("button");
  card.type = "button";
  card.className = `moment${moment.big ? " moment-big" : ""}`;
  card.innerHTML = `<span class="moment-kicker">${escapeAttr(moment.kicker)}</span>` +
    `<b class="moment-name">${escapeAttr(moment.name)}</b>` +
    (moment.note ? `<span class="moment-note">${escapeAttr(moment.note)}</span>` : "");
  const leave = () => {
    if (!card.isConnected) return;
    card.remove();
    if (leaveNews === leave) leaveNews = null;
    momentsShowing--;
    showNextMoment();
  };
  card.onclick = () => {
    if (moment.pos) { centerOn(moment.pos); draw(); }
    leave();
  };
  host.append(card);
  if (moment.since) leaveNews = leave;
  playSound(moment.sound);
  setTimeout(leave, moment.big || moment.slow ? MOMENT_BIG_LIFE_MS : MOMENT_LIFE_MS);
  setTimeout(showNextMoment, 420);
}
// Called with what is fresh as a turn opens, and after each order. An agent holding the seat is
// playing dozens of turns a minute, and a banner for each would be a blur.
// The debugger's own view is for reading the game, and keeps the map clear.
function announceMoments(events) {
  if (SPEC || autoplaying || debuggerView()) return;
  const moments = [...events.map(momentFrom).filter(Boolean), ...rivalMoments(), ...boostMoments()]
    .sort((a, b) => a.rank - b.rank).slice(0, MOMENT_PER_TURN);
  momentQueue.push(...moments);
  // Turns can be ended faster than banners leave: what waits is the newest.
  momentQueue.splice(0, momentQueue.length - MOMENT_PER_TURN);
  // Nothing else a turn brings matters as much as the end of the game.
  momentQueue.unshift(...raceMoments());
  showNextMoment();
}

// The game in figures. Civ VI closes a game with graphs of how every empire
// grew, and so does this result card: a finished world sends its whole history
// as `game_stats` (one turn axis, a series per civilization), and each measure
// gets one chart with every civilization on it, in the civilization's own
// colour (operator, 2026-12-30: "lets have the charts be of things like:
// cities, prod, science, culture, gpt and fpt on the same chart, and score.
// then all civs on each graph", "in the color of the civ"). Six charts fill
// the card 3 by 2, so the whole game is on screen at once with nothing to
// scroll. A chart is drawn for the pixels it is given, on a scale of its own
// measure, and each line ends in its last figure. The key over the charts
// names the civilizations and points out one's lines. The charts start on a
// linear scale. One switch changes all six and the page remembers the choice.
const GAME_STATS_CHARTS = [
  {key: "cities", label: "Cities", about: "How many cities each civilization held", lines: [{key: "cities", label: "Cities"}]},
  {key: "production", label: "Production", unit: "per turn", lines: [{key: "production", label: "Production"}]},
  {key: "science", label: "Science", unit: "per turn", lines: [{key: "science", label: "Science"}]},
  {key: "culture", label: "Culture", unit: "per turn", lines: [{key: "culture", label: "Culture"}]},
  // A civilization's two lines share its colour, so Faith's are dashed.
  {key: "gold", label: "Gold and Faith", unit: "per turn",
    lines: [{key: "gold", label: "Gold"}, {key: "faith", label: "Faith", dashed: true}]},
  {key: "score", label: "Score", about: "Each civilization’s score", lines: [{key: "score", label: "Score"}]},
];
const GAME_STATS_LOG_KEY = "civvis-game-stats-log-v1";
// The size a chart is drawn at before the card has been measured.
const GAME_STATS_UNMEASURED = {w: 340, h: 240};
// What the charts stand on, near enough: the card's gradient under a plot.
const GAME_STATS_GROUND = "#0a1310";
let gameStatsView = null, gameStatsFrame = null, gameStatsDrawn = "", gameStatsObserver = null;
let gameStatsHoverKey = "";

function gameStatsLogScale() {
  try { return localStorage.getItem(GAME_STATS_LOG_KEY) === "1"; } catch (e) { return false; }
}

// How many charts across and down: 3 by 2, and on a card that is not wider
// than it is tall 2 by 3, which keeps each chart wider than it is tall.
function gameStatsLayout(upright = false) {
  return upright ? {cols: 2, rows: 3} : {cols: 3, rows: 2};
}

// The colour each civilization's lines are drawn in, by player: its jersey's
// first colour, as it is wherever that shows on the card and is not all but the
// colour of a civilization before it. The rest take what is still free, first
// the same colour made lighter, then the jersey's other one; a black or grey
// jersey is known by its other colour, so there that goes first. They are given
// out in the order the players sit, never by rank, so one world always has the
// same colours.
function gameStatsInks(ids) {
  const inks = new Map(), seats = [...ids].sort((a, b) => a - b);
  const lit = (col, mix) => "#" + rgbOf(col).map(v => Math.round(v + (255 - v) * mix).toString(16).padStart(2, "0")).join("");
  const shows = col => contrastRatio(col, GAME_STATS_GROUND) >= 3;
  // How far a colour is from the nearest already given out.
  const apart = col => Math.min(Infinity, ...[...inks.values()].map(taken =>
    Math.hypot(...rgbOf(col).map((v, i) => (v - rgbOf(taken)[i]) * [.55, .77, .34][i]))));
  for (const id of seats) if (shows(pcol(id)) && apart(pcol(id)) >= 32) inks.set(id, pcol(id));
  for (const id of seats) if (!inks.has(id)) {
    const lighter = col => [0, .1, .2, .3, .4, .5, .6, .7].map(mix => lit(col, mix)).filter(shows);
    const first = rgbOf(pcol(id)), grey = Math.max(...first) - Math.min(...first) < 30;
    const own = lighter(pcol(id)), other = lighter(pcol2(id));
    const offers = grey ? [...other, ...own] : [...own, ...other];
    inks.set(id, offers.find(col => apart(col) >= 32) ?? offers.reduce((best, col) => apart(col) > apart(best) ? col : best));
  }
  return inks;
}

// The last turn of the axis a series has a figure for, or -1.
function gameStatsLastPlayed(values) {
  for (let i = (values?.length ?? 0) - 1; i >= 0; i--)
    if (values[i] !== null && values[i] !== undefined) return i;
  return -1;
}

// Whether a result has a history to chart: not a running game, not a Tactics
// battle (its card must not cover the field), and not a world too young.
function gameStatsAvailable(st) {
  const stats = st?.game_stats;
  return !!stats && Array.isArray(stats.turns) && stats.turns.length >= 2 &&
    Array.isArray(stats.players) && stats.players.length > 0 && !isBattlefieldMapScript(st.map?.script);
}

// The result card opens on its verdict and the count to the next game; the
// charts are one click away, on its Charts button (operator, 2026-11-21).
// Opening them puts the section into the card, which is what turns the card
// into the end screen of charts below; closing takes it out again.
let gameStatsHeld = false;
function gameStatsButton(st) {
  gameStatsHeld = false;
  gameStatsObserver?.disconnect();
  gameStatsView = null; gameStatsFrame = null; gameStatsDrawn = ""; gameStatsHoverKey = "";
  return gameStatsAvailable(st)
    ? `<button class="winner-again winner-playon" id="finale-charts" onclick="toggleGameStats()"
        aria-expanded="false" title="Graphs of every civilization’s cities, yields and score over the whole game.">Charts</button>`
    : ``;
}
// A watched game's count belongs to the simulation, and five seconds is no
// time to read a chart, so opening them holds the result with the card's own
// Pause. Closing them lets it go again, if the charts were what held it.
function toggleGameStats() {
  const card = document.querySelector("#winner .winner-content");
  const button = document.getElementById("finale-charts");
  if (!card || !button) return;
  const open = card.querySelector(":scope > .game-stats");
  if (open) {
    open.remove();
    gameStatsObserver?.disconnect();
    gameStatsView = null; gameStatsFrame = null; gameStatsDrawn = ""; gameStatsHoverKey = "";
    if (gameStatsHeld && SPEC && specPaused) toggleSpecPause();
    gameStatsHeld = false;
  } else {
    const markup = gameStatsMarkup(state);
    if (!markup) return;
    card.insertAdjacentHTML("beforeend", markup);
    if (SPEC && !specPaused) { toggleSpecPause(); gameStatsHeld = true; }
  }
  button.textContent = open ? "Charts" : "Hide Charts";
  button.setAttribute("aria-expanded", String(!open));
}

// The section the Charts button opens. Empty when there is nothing to chart.
function gameStatsMarkup(st) {
  const stats = st?.game_stats;
  gameStatsView = null;
  if (!gameStatsAvailable(st)) return "";
  const winners = new Set(Array.isArray(st.winners) && st.winners.length ? st.winners : [st.winner]);
  const last = stats.turns.length - 1;
  const seated = stats.players.filter(row => st.players?.[row.id]);
  const inks = gameStatsInks(seated.map(row => row.id));
  const rows = seated.map(row => {
    const player = st.players[row.id];
    const played = gameStatsLastPlayed(row.cities);
    return {...row, civ: player.civ, color: inks.get(row.id), won: winners.has(row.id),
      points: Number(player.score) || 0, wonders: player.wonder_count ?? 0,
      population: player.population ?? 0, held: player.cities ?? 0,
      // A watched table is a contest between Civ AI Agents, so the key names
      // the one that played each civilization, in full as everywhere. Its
      // rating and its playbook are in the hover.
      by: SPEC && player.ai_username ? seatPlayerName(player) : "",
      rated: SPEC && player.ai_username && playerHudEloValue(player) !== null ? `, Elo ${playerEloLabel(player)}` : "",
      blurb: SPEC && player.ai_username && typeof seatStrategyBlurb === "function" ? seatStrategyBlurb(player) : "",
      out: player.alive === false && played >= 0 && played < last ? stats.turns[played] : null};
  }).sort((a, b) => b.won - a.won || b.points - a.points || a.id - b.id);
  // A game whose record was begun before it kept the score has none to draw.
  const drawn = GAME_STATS_CHARTS.filter(chart =>
    chart.lines.some(line => rows.some(row => gameStatsLastPlayed(row[line.key]) >= 0)));
  gameStatsView = {turns: stats.turns, rows, charts: drawn};
  const layout = gameStatsLayout();
  const charts = gameStatsCharts(gameStatsView, gameStatsLogScale(), GAME_STATS_UNMEASURED.w, GAME_STATS_UNMEASURED.h);
  gameStatsDrawn = "";
  // The card's markup is in the page by the time this runs, and can be measured.
  queueMicrotask(gameStatsMount);
  const fmtInt = n => GAME_STATS_WHOLE ? GAME_STATS_WHOLE.format(n) : String(n);
  const count = (n, one, many) => `${fmtInt(n)} ${n === 1 ? one : many}`;
  const key = rows.map(row => {
    const about = [`${row.civ}${row.by ? `, played by ${row.by}${row.rated}` : ""}`, row.blurb,
      `Score ${fmtInt(Math.round(row.points))}, ${count(row.held, "city", "cities")}, ${fmtInt(row.population)} Population, ${
        count(row.wonders, "wonder", "wonders")}`].filter(Boolean).join("\n");
    return `<span class="gs-key" data-player="${row.id}" title="${escapeAttr(about)}"><i style="--c:${row.color}"></i>${escapeAttr(row.civ)}${
      row.by ? `<small class="gs-by">${escapeAttr(row.by)}</small>` : ``}${
      row.won ? `<small class="gs-won">Winner</small>` : row.out !== null ? `<small class="gs-out">Out on turn ${row.out}</small>` : ``}</span>`;
  }).join("");
  return `<section class="game-stats${rows.length > 8 ? " game-stats-many" : ""}" aria-label="Game stats">
    <div class="game-stats-head">
      <span class="game-stats-key" aria-label="Civilizations">${key}</span>
      <label class="game-stats-log" title="On a log scale equal steps up the side are equal multiples, so the early game is as easy to read as the late game"><input type="checkbox" id="game-stats-log"
        ${gameStatsLogScale() ? "checked" : ""} onchange="setGameStatsLogScale(this.checked)">Log scale</label>
    </div>
    <div class="game-stats-grid" style="--gs-cols:${layout.cols};--gs-rows:${layout.rows}">${drawn.map((chart, i) =>
      `<figure class="game-stats-measure" data-chart="${chart.key}">
        <figcaption title="${escapeAttr(`${chart.about ?? `${chart.label} ${chart.unit}, for each civilization`}, over the course of the game`)}">${chart.lines.length === 1 ? chart.label : chart.lines.map(line =>
          `<span class="gs-line-name"><i${line.dashed ? ' class="gs-dashed"' : ""} style="--c:currentColor"></i>${line.label}</span>`).join("")}${
          chart.unit ? `<small>${chart.unit}</small>` : ``}</figcaption>
        <div class="game-stats-plot">${charts[i]}</div>
      </figure>`).join("")}</div>
    <div class="game-stats-tip" hidden></div>
  </section>`;
}

// Watches the chart grid, so the charts are drawn for the card as it first
// appears and again whenever the window gives it a different size.
function gameStatsMount() {
  const grid = document.querySelector("#winner .game-stats-grid");
  if (!grid || !gameStatsView) return;
  if (typeof ResizeObserver !== "function") { gameStatsFit(); return; }
  if (!gameStatsObserver) gameStatsObserver = new ResizeObserver(gameStatsFit);
  gameStatsObserver.disconnect();
  gameStatsObserver.observe(grid);
}

// Settles the arrangement for the grid's shape and redraws every chart at the
// size one cell came to. Nothing is drawn while the card is hidden, or twice
// for one size.
function gameStatsFit() {
  const grid = document.querySelector("#winner .game-stats-grid"), view = gameStatsView;
  if (!grid || !view || !grid.clientWidth || !grid.clientHeight) return;
  const layout = gameStatsLayout(grid.clientWidth < grid.clientHeight * 1.1);
  grid.style.setProperty("--gs-cols", layout.cols);
  grid.style.setProperty("--gs-rows", layout.rows);
  const plots = [...grid.querySelectorAll(".game-stats-plot")];
  const w = plots[0]?.clientWidth || 0, h = plots[0]?.clientHeight || 0, log = gameStatsLogScale();
  const drawn = `${w}x${h}|${log}`;
  if (w < 60 || h < 60 || drawn === gameStatsDrawn) return;
  gameStatsDrawn = drawn;
  gameStatsHoverKey = "";
  const charts = gameStatsCharts(view, log, w, h);
  plots.forEach((plot, i) => { plot.innerHTML = charts[i] || ""; });
}

function setGameStatsLogScale(log) {
  try { localStorage.setItem(GAME_STATS_LOG_KEY, log ? "1" : "0"); } catch (e) {}
  gameStatsDrawn = "";
  gameStatsFit();
}

// A round number at or above `value`: 1, 2, 2.5 or 5 times a power of ten.
function gameStatsNiceCeiling(value) {
  if (!(value > 0)) return 1;
  const power = 10 ** Math.floor(Math.log10(value));
  return power * ([1, 2, 2.5, 5, 10].find(step => step * power >= value) ?? 10);
}

// The gap between two rules for a span of `value`: the same round numbers,
// and whole ones, because every figure drawn is whole.
function gameStatsStep(value) {
  const step = gameStatsNiceCeiling(value);
  return step < 10 ? Math.ceil(step) : step;
}

// Where a chart `w` by `h` pixels puts its parts: the plot, then the turn
// labels under it. The left margin fits the widest axis label and the right
// one a line's last figure and the stroke that leads to it.
function gameStatsBox(w, h, widest, widestRight = 3) {
  const font = w >= 620 && h >= 340 ? 12 : w >= 430 && h >= 220 ? 11 : 10;
  const left = Math.max(22, Math.ceil(widest * font * 0.6) + 8);
  const right = w - Math.max(Math.ceil(font * 3.2), Math.ceil(widestRight * font * 0.62) + GAME_STATS_LEAD + 2);
  return {w, h, font, left, right, top: Math.ceil(font / 2) + 2, bottom: h - font - (h < 105 ? 3 : 6)};
}
// From a line's end to its figure.
const GAME_STATS_LEAD = 13;

// Every chart's scale, in the view's order: one turn axis, at the same place
// in each, and up the side a scale of the chart's own measure.
function gameStatsScales(view, log, w, h) {
  const t0 = view.turns[0], t1 = view.turns[view.turns.length - 1];
  // Enough rules to read a height from, never so many that their labels
  // crowd. The plot's height does not depend on how wide its labels are.
  const rough = gameStatsBox(w, h, 3), tall = rough.bottom - rough.top;
  const wanted = Math.min(6, Math.max(2, Math.floor(tall / 32)));
  let widest = 1, widestRight = 3;
  const reaches = view.charts.map(chart => {
    let high = 1, low = 0;
    for (const row of view.rows) for (const line of chart.lines) {
      const values = row[line.key] || [];
      for (const value of values) if (value !== null) {
        if (value > high) high = value;
        if (value < low) low = value;
      }
      const last = gameStatsLastPlayed(values);
      if (last >= 0) widestRight = Math.max(widestRight, compactStat(values[last]).length);
    }
    let top, bottom = 0, ticks = [];
    if (log) {
      // A little air over the highest figure; the rules are the powers of ten
      // and as many of the round numbers between them as there is room for.
      top = Math.max(2, high * 1.12);
      const room = ratio => tall * Math.log10(ratio) / Math.log10(top) >= 26;
      const steps = room(2) ? [1, 2, 5] : room(3) ? [1, 3] : [1];
      for (let power = 1; power <= top; power *= 10)
        for (const step of steps) if (step * power <= top) ticks.push(step * power);
    } else {
      // The ceiling is the first half step clear of the highest figure, so the
      // lines take the plot's height and no step is spent on empty space.
      const step = gameStatsStep(high / wanted), half = step / 2;
      top = Math.max(step, Math.ceil(high * 1.02 / half) * half);
      // A deficit is rarely deep, so the floor is its own round number and not
      // a whole step below zero.
      bottom = low < 0 ? -gameStatsNiceCeiling(-low) : 0;
      for (let tick = Math.ceil(bottom / step) * step; tick <= top; tick += step) ticks.push(tick);
      if (!ticks.includes(bottom)) ticks.push(bottom);
    }
    for (const tick of ticks) widest = Math.max(widest, compactStat(tick).length);
    return {top, bottom, ticks};
  });
  const box = gameStatsBox(w, h, widest, widestRight);
  const x = turn => box.left + (box.right - box.left) * (turn - t0) / Math.max(1, t1 - t0);
  return reaches.map(({top, bottom, ticks}) => ({box, x, t0, t1, ticks, bottom,
    // Log: anything under 1 (a deficit, a turn of anarchy) sits on the floor.
    y: log ? value => box.bottom - (box.bottom - box.top) * Math.log10(Math.max(1, value)) / Math.log10(top)
      : value => box.bottom - (box.bottom - box.top) * (value - bottom) / (top - bottom)}));
}

// The turns to rule and label: round numbers far enough apart to read, clear
// of the first and last turn's own labels.
function gameStatsTurnTicks(scale) {
  const {box, x, t0, t1} = scale;
  const room = box.font * 5.4;
  const step = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000]
    .find(size => (box.right - box.left) * size / Math.max(1, t1 - t0) >= room);
  const ticks = [];
  if (step) for (let turn = Math.ceil((t0 + 1) / step) * step; turn < t1; turn += step)
    if (x(turn) - box.left >= room && box.right - x(turn) >= room * 0.7) ticks.push(turn);
  return ticks;
}

// A line through the turns a civilization played, broken where it did not.
function gameStatsPath(turns, values, x, y) {
  let path = "", open = false;
  for (let i = 0; i < turns.length; i++) {
    const value = values?.[i];
    if (value === null || value === undefined) { open = false; continue; }
    path += `${open ? "L" : "M"}${x(turns[i]).toFixed(1)} ${y(value).toFixed(1)}`;
    open = true;
  }
  return path;
}

// Every measure's chart as SVG, `w` by `h` pixels each, in the view's order.
function gameStatsCharts(view, log, w, h) {
  const scales = gameStatsScales(view, log, w, h), turns = view.turns;
  if (!scales.length) return [];
  const box = scales[0].box, labelY = box.h - 3;
  gameStatsFrame = {left: box.left, right: box.right};
  const axis = gameStatsTurnTicks(scales[0]).map(turn => { const x = scales[0].x(turn).toFixed(1); return (
      `<line class="gs-grid gs-turn" x1="${x}" x2="${x}" y1="${box.top}" y2="${box.bottom}"/>` +
      `<text x="${x}" y="${labelY}" text-anchor="middle">${turn}</text>`); }).join("") +
    `<text x="${box.left}" y="${labelY}">Turn ${scales[0].t0}</text>` +
    `<text x="${box.right}" y="${labelY}" text-anchor="end">${scales[0].t1}</text>`;
  // The winner's lines are drawn last, over the others.
  const under = [...view.rows].reverse();
  return view.charts.map((chart, index) => {
    const scale = scales[index];
    // Zero and the ceiling are labelled first, and a rule whose label would
    // touch one already written is drawn without it.
    const written = [];
    const rules = [...scale.ticks].sort((a, b) => (b === 0) - (a === 0) || b - a).map(tick => {
      const y = scale.y(tick), clear = written.every(other => Math.abs(other - y) >= box.font + 2);
      if (clear) written.push(y);
      return `<line class="gs-grid${tick === 0 && scale.bottom < 0 ? " gs-zero" : ""}" x1="${box.left}" x2="${box.right}" y1="${y.toFixed(1)}" y2="${y.toFixed(1)}"/>` +
        (clear ? `<text x="${box.left - 5}" y="${(y + box.font * 0.35).toFixed(1)}" text-anchor="end">${compactStat(tick)}</text>` : "");
    }).join("");
    const lines = under.map(row => chart.lines.map(line =>
      `<path class="gs-line${line.dashed ? " gs-dashed" : ""}" data-player="${row.id}" stroke="${row.color}" d="${
        gameStatsPath(turns, row[line.key], scale.x, scale.y)}"/>`).join("")).join("");
    const ends = gameStatsEnds(view, chart, scale);
    const summary = view.rows.map(row => `${row.civ} ${chart.lines.map(line => {
      const at = gameStatsLastPlayed(row[line.key]);
      return at < 0 ? "none" : compactStat(row[line.key][at]) + (chart.lines.length > 1 ? ` ${line.label}` : "");
    }).join(" and ")}`).join(", ");
    return `<svg class="game-stats-chart" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img"
      style="font-size:${box.font}px"
      aria-label="${escapeAttr(`${chart.label}${chart.unit ? ` ${chart.unit}` : ""}, turns ${scale.t0} to ${scale.t1}. Last turn played: ${summary}.`)}">
      ${rules}${axis}${lines}${ends.map(end => {
        const x = end.x.toFixed(1), at = end.at.toFixed(1);
        return `<g class="gs-end" data-player="${end.id}"><circle cx="${x}" cy="${at}" r="2.5" fill="${end.color}"/>` +
          (end.y === null ? "" : `<path class="gs-lead" stroke="${end.color}" d="M${x} ${at}L${(box.right + GAME_STATS_LEAD - 4).toFixed(1)} ${end.y.toFixed(1)}"/>` +
            `<text class="gs-last" x="${(box.right + GAME_STATS_LEAD - 2).toFixed(1)}" y="${(end.y + box.font * 0.35).toFixed(1)}">${end.text}</text>`) + `</g>`;
      }).join("")}
      <line class="gs-cursor" x1="0" x2="0" y1="${box.top}" y2="${box.bottom}" visibility="hidden"/>
    </svg>`;
  });
}

// The end of each line: a dot, and beside the last turn its figure, with a
// stroke in the civilization's colour from the one to the other. Figures that
// would overprint are moved apart, kept in their order. Where there are more
// than fit, the best placed civilizations' are written, and pointing at a turn
// gives them all. A civilization that fell on the way has the dot alone, and
// the key says when.
function gameStatsEnds(view, chart, scale) {
  const {box} = scale, room = box.font + 1, last = view.turns.length - 1;
  const ends = chart.lines.flatMap(line => view.rows.map(row => {
    const values = row[line.key], i = gameStatsLastPlayed(values);
    if (i < 0) return null;
    // The game can end before the rest of the table has its last turn.
    const at = scale.y(values[i]), stayed = i >= last - 1;
    return {id: row.id, label: line.label, color: row.color, text: compactStat(values[i]),
      x: scale.x(view.turns[i]), at, y: stayed ? at : null};
  })).filter(Boolean);
  const fits = Math.floor((box.bottom + 2 - box.top) / room) + 1;
  const written = ends.filter(end => end.y !== null);
  for (const end of written.splice(fits)) end.y = null;
  written.sort((a, b) => a.y - b.y);
  for (let i = 1; i < written.length; i++) written[i].y = Math.max(written[i].y, written[i - 1].y + room);
  for (let i = written.length - 1; i >= 0; i--)
    written[i].y = Math.min(written[i].y, i === written.length - 1 ? box.bottom + 2 : written[i + 1].y - room);
  return ends;
}

const GAME_STATS_WHOLE = typeof Intl === "object" ? new Intl.NumberFormat("en-US") : null;
let gameStatsTipSize = {key: "", w: 0, h: 0};

// Hover: one turn cursor on every chart, so the same turn reads across the
// measures, and for the chart under the pointer every civilization's figure on
// that turn, the most first. A civilization pointed at in the key has its
// lines to itself: the others' fade.
function gameStatsHover(event) {
  const view = gameStatsView, frame = gameStatsFrame;
  if (!view || !frame) return;
  const section = document.querySelector("#winner .game-stats");
  const tip = section?.querySelector(".game-stats-tip");
  const svg = event.target.closest?.(".game-stats-chart");
  const cursors = document.querySelectorAll("#winner .gs-cursor");
  const chart = svg && view.charts.find(entry => entry.key === svg.closest("figure")?.dataset.chart);
  if (!chart || !tip) {
    const named = section ? event.target.closest?.(".gs-key")?.dataset.player ?? "" : "";
    const hoverKey = named && `key|${named}`;
    if (hoverKey === gameStatsHoverKey) return;
    cursors.forEach(line => line.setAttribute("visibility", "hidden"));
    if (tip) tip.hidden = true;
    gameStatsPointOut(section, named);
    gameStatsHoverKey = hoverKey;
    return;
  }
  // Read both container rects up front before any DOM write.
  const rect = svg.getBoundingClientRect();
  const host = section.getBoundingClientRect();
  const turns = view.turns, lastIdx = turns.length - 1;
  const t0 = turns[0], t1 = turns[lastIdx];
  const fraction = (event.clientX - rect.left - frame.left) / (frame.right - frame.left);
  const turn = t0 + Math.min(1, Math.max(0, fraction)) * (t1 - t0);
  let lo = 0, hi = lastIdx;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (turns[mid] < turn) lo = mid + 1; else hi = mid;
  }
  const index = lo > 0 && Math.abs(turns[lo - 1] - turn) <= Math.abs(turns[lo] - turn) ? lo - 1 : lo;
  const hoverKey = `${chart.key}|${index}`;
  if (hoverKey !== gameStatsHoverKey) {
    if (gameStatsHoverKey.startsWith("key|")) gameStatsPointOut(section, "");
    gameStatsHoverKey = hoverKey;
    const x = (frame.left + (frame.right - frame.left) * (turns[index] - t0) / Math.max(1, t1 - t0)).toFixed(1);
    cursors.forEach(line => {
      line.setAttribute("x1", x); line.setAttribute("x2", x); line.setAttribute("visibility", "visible");
    });
    const figure = value => value === null || value === undefined ? "—"
      : (GAME_STATS_WHOLE ? GAME_STATS_WHOLE.format(Math.round(value)) : String(Math.round(value)));
    const first = chart.lines[0].key, on = row => row[first]?.[index] ?? -Infinity;
    const rows = [...view.rows].sort((a, b) => on(b) - on(a) || a.id - b.id);
    tip.style.setProperty("--gs-figures", chart.lines.length);
    tip.innerHTML = `<b>Turn ${turns[index]}</b>${chart.lines.map(line => `<b class="gs-figure">${line.label}</b>`).join("")}` +
      rows.map(row => `<em><i style="--c:${row.color}"></i>${escapeAttr(row.civ)}</em>${
        chart.lines.map(line => `<span class="gs-figure">${figure(row[line.key]?.[index])}</span>`).join("")}`).join("");
    tip.hidden = false;
    gameStatsTipSize = {key: hoverKey, w: tip.offsetWidth, h: tip.offsetHeight};
  }
  const width = gameStatsTipSize.w || tip.offsetWidth, height = gameStatsTipSize.h || tip.offsetHeight;
  const left = event.clientX - host.left + 14;
  tip.style.left = `${Math.max(0, left + width > host.width ? left - width - 28 : left)}px`;
  tip.style.top = `${Math.max(0, Math.min(host.height - height, event.clientY - host.top - height / 2))}px`;
}
function gameStatsPointOut(section, player) {
  for (const mark of section?.querySelectorAll(".gs-line, .gs-end, .gs-key") ?? [])
    mark.classList.toggle("gs-faded", player !== "" && mark.dataset.player !== player);
}
document.getElementById("winner")?.addEventListener("pointermove", gameStatsHover);
document.getElementById("winner")?.addEventListener("pointerleave", gameStatsHover);

// ------------------------------------------------------ the World Congress
// Whom or what a World Congress resolution is aimed at: a civilization by its
// seat's number, or an id the ruleset has a name for.
const congressTarget = target => state.players[target] ? state.players[target].civ : titleCase(target);
// What a side of a resolution does (`congress_words` of /rules).
function congressWords(resolution, side, target) {
  const sides = (RULES.congress_words || {})[resolution];
  return sides ? sides[side === "B" ? 1 : 0].replaceAll("{}", congressTarget(target)).replace(/\b([Aa]) (?=[AEIO])/g, "$1n ")
    : `Option ${side}: ${congressTarget(target)}`;
}
// The ballot: a resolution each, with its target and how many votes to cast.
// The engine offers every vote at the most the seat's Favor can buy, so the
// page starts at the free one and prints what more would cost.
const congressPicks = new Map();
function pickBallot(resolution, field, value) {
  congressPicks.set(resolution, {...congressPicks.get(resolution), [field]: value});
  drawSide();
  drawTurnLoop();
}
function congressBallots() {
  const offered = new Map();
  for (const vote of legalFor("congress_vote")) {
    if (!offered.has(vote.resolution)) offered.set(vote.resolution, []);
    offered.get(vote.resolution).push(vote);
  }
  return [...offered].map(([id, votes]) => {
    const resolution = (state.congress?.resolutions || []).find(r => r.id === id);
    const request = (state.pending_emergencies || []).find(e => id === `emergency:${e.id}`);
    const about = request ? `: ${state.players[request.target]?.civ || `player ${request.target}`}` : "";
    const picked = congressPicks.get(id) || {};
    const most = votes[0].votes, bank = votes[0].cost || 0;
    const price = n => most > 1 ? Math.round(bank * n * (n - 1) / (most * (most - 1))) : 0;
    const cast = Math.min(most, Number(picked.votes) || 1);
    const menu = (field, label, options, chosen) => `<label>${label} <select ` +
      `onchange="pickBallot(${escapeAttr(JSON.stringify(id))}, '${field}', this.value)">` +
      options.map(([value, words]) => `<option value="${escapeAttr(value)}"${String(value) === String(chosen)
        ? " selected" : ""}>${escapeAttr(words)}</option>`).join("") + `</select></label>`;
    const button = (vote, words) => vote ? `<button type="button" title="${escapeAttr(
      `Cast ${cast} vote${cast === 1 ? "" : "s"} (${cast > 1 ? `${price(cast)} Favor` : "free"}) for this side`)}" onclick="${escapeAttr(
      `send(${JSON.stringify({type: "congress_vote", resolution: id, choice: vote.choice, votes: cast})})`)}">${words}</button>` : "";
    const targets = [...new Set(votes.map(vote => vote.choice.slice(2)))];
    const plain = targets.every(target => target === "support" || target === "oppose");
    const target = targets.includes(picked.target) ? picked.target : targets[0];
    const side = letter => {
      const vote = votes.find(other => other.choice === `${letter}:${plain ? letter === "A" ? "support" : "oppose" : target}`);
      return button(vote, plain ? letter === "A"
        ? `<b>Support</b> ${escapeAttr(supportWords(id, request))}`
        : "<b>Oppose</b> It does not go ahead if this side wins."
        : `<b>${letter}</b> ${escapeAttr(congressWords(id, letter, target))}`);
    };
    return `<div class="ballot"><div class="ballot-title">⚖ ${escapeAttr((resolution?.title || titleCase(id)) + about)}</div>` +
      `<div class="ballot-menus">` +
      (plain ? "" : menu("target", "Target", targets.map(value => [value, congressTarget(value)]), target)) +
      menu("votes", "Cast", Array.from({length: most}, (_, i) => [i + 1,
        `${i + 1} vote${i ? "s" : ""} · ${i ? `${price(i + 1)} Favor` : "free"}`]), cast) +
      `</div>${side("A")}${side("B")}</div>`;
  }).join("") + `<div class="action-sub">Favor spent on the side that loses comes back.</div>`;
}
// The resolutions the Congress has passed that still hold.
function congressLaws() {
  return (state.active_congress_effects || []).filter(law => law.expires > state.turn).map(law => ({
    key: `${law.resolution}|${law.outcome}|${law.target}|${law.expires}`,
    title: titleCase(law.resolution), turns: law.expires - state.turn,
    words: congressWords(law.resolution, law.outcome, law.target)}));
}
// Civ 6's names for a Spy's four levels. The engine counts them from 0.
const SPY_RANKS = ["Recruit", "Agent", "Secret Agent", "Master Spy"];
function spyRank(spy) {
  const level = Math.min(Math.max(Number(spy.level) || 0, 0), 3);
  return `Level ${level + 1} of 4 · ${SPY_RANKS[level]}`;
}
// What a mission does when it succeeds (src/game/espionage.rs, `apply_spy_mission_effect`).
const SPY_MISSIONS = {
  gain_sources: "Makes your later missions in this city likelier to succeed, for a time.",
  listening_post: "Shows you more of what this player is doing while it runs.",
  counterspy: "Guards this district and the ones beside it from enemy Spies.",
  fabricate_scandal: "The rival with the most Envoys here loses 3, and 1 more for each level above the first.",
  siphon_funds: "Steals the Gold this city earns while the mission runs.",
  steal_tech_boost: "Takes a Eureka for a technology they have and you do not.",
  great_work_heist: "Steals a Great Work from this city.",
  sabotage_production: "Pillages every building in the Industrial Zone.",
  recruit_partisans: "Rebels appear around this city and attack it.",
  foment_unrest: "This city loses 20 Loyalty, and 5 more for each level above the first.",
  neutralize_governor: "Its Governor has to leave and cannot serve for a few turns.",
  disrupt_rocketry: "Pillages the Spaceport.",
  breach_dam: "Pillages the Dam and floods the river below it.",
};
// One mission on offer: its button, its length and odds, and what it does. A
// Counterspy is offered once for each district, so its button names the one.
function spyMissionRow(offer) {
  const tile = offer.mission === "counterspy" && TMAP.get(key(offer.target));
  const where = tile ? `: ${titleCase(tile.district || "city_center")}` : "";
  const terms = [
    typeof offer.odds === "number" ? `${Math.round(offer.odds * 100)}% to succeed` : "",
    offer.turns ? `${offer.turns} turn${offer.turns === 1 ? "" : "s"}` : "",
  ].filter(Boolean).join(" · ");
  return `<div class="spy-mission">${empireAct(offer, `⚙ ${titleCase(offer.mission)}${where}`, "primary")}` +
    `<span>${terms ? `<b>${terms}.</b> ` : ""}${SPY_MISSIONS[offer.mission] || ""}</span></div>`;
}

// The ways out of a city for a Spy that was seen, with the turns home (the shipped
// `Districts.TravelTime`), and one of them as a button.
const SPY_WAYS_OUT = {
  aerodrome: ["By plane from the Aerodrome", 1],
  harbor: ["By boat from the Harbor", 2],
  commercial_hub: ["By car from the Commercial Hub", 3],
  city_center: ["On foot from the City Center", 4],
};
function spyWay(by) {
  const [words, turns] = SPY_WAYS_OUT[by] || [titleCase(by), 4];
  return [words, `${turns} turn${turns === 1 ? "" : "s"} home`];
}
function spyWayOut(offer) {
  const [words, home] = spyWay(offer.by);
  return `<div class="spy-mission">${empireAct(offer, words, "primary")}` +
    `<span><b>${home}.</b> ${offer.by === "city_center"
      ? "The safest way: the police watch it least." : "The police watch a quicker way more often."}</span></div>`;
}

// The Civilopedia's prices are Standard speed's, and most games here run faster.
function pediaSpeedNote(entry) {
  const percent = gameSpeedPercent();
  if (percent === 100 || !state || !entry.facts.some(([label, value]) => label === "Cost" && /\d/.test(value))) return "";
  return `<div class="pedia-note">Costs are for Standard speed. This game runs at ${titleCase(state.game_speed)} speed, where they are ${percent}% of that.</div>`;
}

// Who a city-state follows, and the number of Envoys there is to beat.
function suzerainWords(player, short = false) {
  const most = player.rival_envoys || 0;
  if (player.suzerain === 0) return `${short ? "you" : "You are its Suzerain"}${most ? ` · the next has ${most}` : ""}`;
  if (player.suzerain === null || player.suzerain === undefined)
    return `${short ? "none" : "No Suzerain"}${most ? ` · the most anyone else has is ${most}` : ""}`;
  return `${short ? "" : "Suzerain: "}${(state.players[player.suzerain] || {}).civ || "another"}${most ? `, with ${most}` : ""}`;
}
// What a Trade Route pays the city it starts from, running or on offer.
function routeYields(route) {
  return Object.entries(route.yields || {}).filter(([, much]) => much > 0);
}
function routePays(route, home) {
  const pays = routeYields(route).map(([kind, much]) => `+${Math.round(much * 10) / 10} ${titleCase(kind)}`);
  return pays.length ? `Pays ${home} ${pays.join(", ")} a turn. ` : "";
}

// What a city-state brings at 1, 3 and 6 Envoys and to its Suzerain, in the
// Civilopedia's own words, with a tick on what the player already has.
function cityStateGains(player, mine) {
  const rows = (RULES.city_state_words || {})[player.civ] || [];
  return rows.filter(([label]) => /^\d|^As /.test(label)).map(([label, words]) => {
    const has = /^\d/.test(label) ? mine >= parseInt(label, 10) : player.suzerain === 0;
    return `<div class="cs-gain${has ? " has" : ""}"><b>${has ? "✓ " : ""}${label}:</b> ${escapeAttr(words)}</div>`;
  }).join("");
}

// The Civilopedia's list follows the page that is open: a link from a unit or a
// tile opened its page and left the list at the first of 1,400 names.
function pediaListTo(list) {
  const on = list.querySelector("button.on");
  if (!on) { list.scrollTop = 0; return; }
  // Places in the layout: on screen the opening panel is drawn at 99% for a
  // moment, and 1% of this list is a panel's height.
  const at = on.offsetTop - list.offsetTop, high = list.clientHeight;
  if (at < list.scrollTop || at + on.offsetHeight > list.scrollTop + high) list.scrollTop = at - high / 3;
}

// The Civilopedia's search: the pages a word names (`named`), those that only
// say it in their lines (`mentioned`), and the one to open. Accents do not
// count, so "Schrodinger" finds Schrödinger.
const pediaPlain = text => String(text).normalize("NFD").replace(/[\u0300-\u036f]/g, "")
  .toLowerCase().replace(/æ/g, "ae");
function pediaFind(query) {
  const entries = PEDIA || [], needle = pediaPlain(query || "").trim();
  if (!needle) return {named: entries, mentioned: [], best: entries[0]};
  const named = [], mentioned = [];
  let best = null, bestRank = 9;
  for (const entry of entries) {
    const name = pediaPlain(entry.name);
    const rank = name === needle ? 0 : name.startsWith(needle) ? 1 : name.includes(needle) ? 2
      : pediaPlain(titleCase(entry.category) + "\n" + entry.summary).includes(needle) ? 3
      : entry.facts.some(([, value]) => pediaPlain(value).includes(needle)) ? 4 : 9;
    if (rank === 9) continue;
    (rank === 4 ? mentioned : named).push(entry);
    if (rank < bestRank) { best = entry; bestRank = rank; }
  }
  return {named, mentioned, best};
}

// ------------------------------------------------ why an order came to nothing
// The page sends only orders the engine will take, so one it cannot follow was
// dropped without a word: a press on a mountain, on the sea before Shipbuilding,
// with no Movement left. It is answered where the press was. A reason is named
// only where this page can read it; the last line is for the rest.
function sayAtPress(words) {
  if (words && mapPressAt) showMapHint(mapPressAt[0], mapPressAt[1], words);
}
// Whoever holds a tile against this player: a unit on it, or the city there.
function rivalOn(tile) {
  const at = key(tile.pos), other = one => one.owner !== state.player && key(one.pos) === at;
  const city = state.cities.find(other), held = city || state.units.find(other);
  if (!held) return null;
  const player = state.players[held.owner] || {};
  return {civ: player.civ || "another player", city: !!city, hostile: !!(player.at_war_with_me || player.is_barbarian)};
}
function cannotStrikeWords(unit, tile) {
  const spec = RULES?.units?.[unit.type] || {}, rival = rivalOn(tile);
  if (!rival) return "Nothing to attack there";
  if (!rival.hostile) return `You are not at war with ${rival.civ}`;
  if (!(spec.strength > 0 || spec.ranged_strength > 0 || spec.religious_strength > 0)) return "This unit cannot attack";
  const reach = Math.max(1, spec.range || 0);
  return whexDist(unit.pos, tile.pos) <= reach ? "It cannot attack that from here"
    : `It must be ${reach > 1 ? `within ${reach} tiles of` : "beside"} its target to attack`;
}
// The player whose land is closed to this unit, or null.
function closedTo(unit, tile) {
  const host = tile.owner === state.player ? null : state.players[tile.owner];
  return host && host.open_borders_to_me === false && !host.at_war_with_me && !host.is_barbarian &&
    unit.type !== "trader" && RULES?.units?.[unit.type]?.class !== "religious" ? host : null;
}
// The technology this unit still needs for that water, or "": what the rules say opens it.
function waterNeeds(unit, tile) {
  const sails = RULES?.units?.[unit.type]?.domain === "sea";
  const opens = tile.terrain === "ocean" ? "ocean_navigation" : !isWater(tile) || sails ? ""
    : unit.type === "builder" || unit.type === "trader" ? `${unit.type}_embark` : "land_unit_embark";
  const techs = Object.keys(RULES?.techs || {}).filter(tech => opens && RULES.techs[tech].effects?.[opens]);
  return techs.some(tech => state.me?.techs?.includes(tech)) ? "" : techs[0] || "";
}
// Whether this unit can stand on that kind of tile at all, for Explore to aim at.
function canGoOn(unit, tile) {
  const ship = RULES?.units?.[unit.type]?.domain === "sea";
  return !tileImpassable(tile) && !(ship && !isWater(tile)) && !waterNeeds(unit, tile) &&
    !closedTo(unit, tile) && !rivalOn(tile)?.city;
}
function cannotGoWords(unit, tile) {
  const spec = RULES?.units?.[unit.type] || {}, water = isWater(tile), at = key(tile.pos);
  if (tile.unknown) return "You have not explored that tile yet";
  if (spec.domain === "air") return "Aircraft change base with Rebase";
  if (tileImpassable(tile)) {
    const feature = (ruleSpec("features", tile.feature) || {}).impassable;
    return `This tile is impassable (${titleCase(feature ? tile.feature : tile.terrain)})`;
  }
  const rival = rivalOn(tile);
  if (rival) return rival.hostile ? cannotStrikeWords(unit, tile)
    : rival.city ? "Units cannot enter another player's city in peace" : `${civPossessive(rival.civ)} unit is there`;
  const host = closedTo(unit, tile), tech = waterNeeds(unit, tile);
  if (host) return `${civPossessive(host.civ)} borders are closed to you`;
  if (spec.domain === "sea" && !water && !tile.district && !tile.wonder) return "Ships cannot go on land";
  if (tech) return `You need ${titleCase(tech)} to cross ${tile.terrain === "ocean" ? "Ocean" : "water"}`;
  if (state.units.some(other => other.id !== unit.id && key(other.pos) === at)) return "Another of your units is there";
  return "There is no way there for this unit";
}
// What an order does, for its button's hover: a player new to the game knows
// "Condemn Heretic" or "Priority target" by nothing but the name.
const ORDER_TIPS = {
  found_city: "Start a new city on this tile. The Settler is used up",
  pillage: "Wreck what stands on this tile and take loot. It gives nothing until it is repaired",
  repair_improvement: "Mend what was pillaged here, so that it pays again. Uses no charge",
  clear_contamination: "Clean the nuclear fallout off this tile. Uses 1 charge",
  coastal_raid: "Wreck what stands on that tile from the sea and take loot",
  air_rebase: "Fly to another base. Ends this unit’s turn",
  air_strike: "Attack that tile from the air. Fighters and anti-air guns near it can hit back",
  air_pillage: "Wreck what stands on that tile from the air. It brings no loot",
  priority_target: "Strike the support unit there, and not the unit that guards it",
  air_patrol: "Guard the sky here against enemy aircraft that come near. Ends this unit’s turn",
  swap: "The two units change places",
  build_railroad: "The fastest way over land. Takes 1 Iron and 1 Coal",
  build_road: "Units walk faster along roads. Uses 1 charge",
  pillage_road: "Wreck the road on this tile, so that it speeds nobody until it is repaired. Brings no loot",
  repair_road: "Mend the road that was pillaged here. Uses no charge",
  remove_improvement: "Clear away what is built on this tile and leave the land bare. Uses no charge",
  contribute_district: "Puts 20% of its cost into what is being built here, or 15% into a wonder. Uses 1 charge",
  contribute_project: "Puts Production into the project this city runs. Uses up the Builder, and counts each charge it has left",
  disband_unit: "Removes this unit for good. You get nothing for it",
  combine_units: "The two become one stronger unit",
  upgrade_unit: "Becomes the newer unit and keeps its promotions",
  upgrade: "Becomes the newer unit and keeps its promotions",
  spread: "Preach here, so that more of this city follows your religion. Uses 1 charge",
  theological_attack: "Fight that unit with words. The loser’s religion fades in the cities around, and the winner’s grows",
  condemn_heretic: "Destroys that religious unit",
  heal_religious: "Heals 40 health of each of your religious units here and beside it. Uses 1 charge",
  remove_heresy: "Drives most of the other religions out of this city. Uses 1 charge",
  launch_inquisition: "Lets you buy Inquisitors, who drive other religions out of your cities. Usually uses up the Apostle",
  convert_barbarians: "The Barbarian units beside it join you. Uses 1 charge",
  perform_concert: "Play here for a burst of Tourism. The band may break up afterwards",
};
// A Builder's job: what it pays at once, what the tile and the city gain, and the charge it takes.
function jobTip(action, u) {
  const spec = RULES.improvements[action.improvement] || {}, tile = TMAP.get(key(action.pos || u.pos)) || {};
  const sums = yields => Object.entries(yields || {}).filter(([, n]) => Math.abs(n) >= .05)
    .map(([kind, n]) => `${n > 0 ? "+" : "−"}${Math.abs(Math.round(n * 10) / 10)} ${titleCase(kind)}`).join(", ");
  const once = sums(action.once), gain = sums(action.gain), resource = RULES.resources[tile.resource] || {};
  const left = u.charges === 1 ? `the ${titleCase(u.type)}'s last charge` : `1 of ${u.charges} charges`;
  return [once && `At once: ${once}`, gain && `Each turn a Citizen works this tile: ${gain}`,
    spec.housing && `The city: +${spec.housing} Housing`,
    ["luxury", "strategic"].includes(resource.class) && (spec.resources || []).includes(tile.resource) && `You get its ${titleCase(tile.resource)}`,
    `Uses ${left}`].filter(Boolean).join(". ");
}
function orderTip(action, u) {
  if (action.gain) return escapeAttr(jobTip(action, u));
  if (action.type === "build_railroad" && RULES?.techs?.scientific_theory?.effects?.railroad_iron_only) {
    return "The fastest way over land. Takes 1 Iron";
  }
  if (action.type === "evangelize_belief") {
    const belief = Object.values(RULES.beliefs).map(kind => kind[action.belief]).find(Boolean) || {};
    return escapeAttr(`Adds this belief to your religion: ${belief.note || titleCase(action.belief)}. Uses up the Apostle`);
  }
  return escapeAttr(ORDER_TIPS[action.type] || "");
}
// Why the Settler on this tile has no Found city button. "" where it has one.
function noCityHereWords(unit) {
  const tile = unit.type === "settler" && TMAP.get(key(unit.pos));
  if (!tile || state.legal_actions.some(action => action.type === "found_city" && action.unit === unit.id)) return "";
  const far = city => settleDistance(city.pos, unit.pos);
  const near = state.cities.filter(city => far(city) < 4).sort((first, second) => far(first) - far(second))[0];
  const host = tile.owner === state.player ? null : state.players[tile.owner];
  return "No city can be founded here: " + (isWater(tile) ? "a city needs land."
    : near ? `${near.name} is too close. Two cities need 3 tiles between them.`
    : host ? `this is ${civPossessive(host.civ)} land.`
    : !(unit.moves_left > 0) ? "no Movement left this turn."
    : tile.feature === "oasis" || /^burn/.test(tile.feature) || (ruleSpec("features", tile.feature) || {}).natural_wonder
      ? `not on ${titleCase(tile.feature)}.`
    : "another city is too close, one you have not seen. Two cities need 3 tiles between them.");
}

// What the engine says of an order it refused, as a sentence. Those a player can
// meet that speak of the engine's own affairs get words of their own.
const REFUSALS = {
  "unreachable": "This unit cannot get there this turn",
  "invalid move": "This unit cannot go there",
  "no moves left": "No Movement left this turn",
  "unit has no movement left": "No Movement left this turn",
  "not enough movement to attack": "Not enough Movement left to attack",
  "stopped by zone of control": "An enemy beside this unit stops it here for this turn (zone of control)",
  "non-combat unit cannot act after entering zone of control": "An enemy beside this unit stops it here for this turn (zone of control)",
  "cannot afford": "You cannot pay for that",
  "deal can no longer be fulfilled": "One side no longer has what the deal promises",
  "invalid trade terms": "One side does not have what the deal promises",
  "both civilizations must benefit from the trade": "They gain too little from that deal to accept it",
  "trade outside league team terms": "Teams may not trade that",
  "cannot produce that": "This city cannot make that now",
  "tech unavailable": "You cannot research that yet",
  "civic unavailable": "You cannot work on that civic yet",
};
function refusalWords(error) {
  const said = REFUSALS[error] || String(error);
  return said.replace(/^./, first => first.toUpperCase()).replace(/[^.!?]$/, "$&.");
}

// What a Corps or an Army adds to each strength of its unit, the Zulu 5 more on
// land (`Game::unit_formation_bonus`), and what it costs to keep
// (`Game::formation_upkeep`).
function formationStrength(unit, formation, owner = 0) {
  if (!formation) return 0;
  const civ = ((RULES && RULES.civs) || {})[((state && state.players[owner]) || {}).civ] || {};
  const land = !["sea", "air"].includes(((RULES && RULES.units[unit]) || {}).domain);
  return (formation >= 2 ? 17 : 10) + (land && Number((civ.effects || {}).formation_combat_strength) || 0);
}
function formationUpkeep(gold, formation) {
  return formation >= 2 ? gold * 2 : formation ? Math.ceil(gold * 1.5) : gold;
}

// Where a Spy can go, under the name of whoever has the cities: yours first, then
// each civilization, then the city-states. In one list of sixty names nothing
// said whose a city was.
function spyPosts(assign) {
  const groups = new Map();
  for (const action of assign) {
    const city = state.cities.find(each => each.id === action.city) || {};
    const owner = state.players[city.owner] || {};
    const [rank, whose] = city.owner === 0 ? [0, "one of your cities"]
      : owner.is_free_city ? [3, "a Free City"] : owner.is_minor ? [2, "a city-state"] : [1, owner.civ ? `a city of ${owner.civ}` : "another city"];
    if (!groups.has(whose)) groups.set(whose, {rank, posts: []});
    groups.get(whose).posts.push([city.name || `city ${action.city}`, action]);
  }
  return [...groups].sort((a, b) => a[1].rank - b[1].rank || a[0].localeCompare(b[0]))
    .flatMap(([whose, {posts}]) => [`<div class="empire-act-head">Post to ${escapeAttr(whose)}:</div>`,
      ...posts.sort((a, b) => a[0].localeCompare(b[0]))
        .map(([name, action]) => empireAct(action, escapeAttr(name), "", `Post this Spy to ${name}`))]);
}

// "Japan, America and Khmer".
function listInWords(names) {
  return names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}
// A team wins together, and the server counts three of the six victories for
// the whole of it: the rivals it has converted, the capitals and the score.
function onTeam(player) {
  return Number.isInteger(player?.team);
}
function teamOf(player) {
  return onTeam(player) ? state.players
    .filter(other => other.id !== player.id && other.team === player.team && other.met !== false)
    .map(other => other.civ) : [];
}
function trackLabel(track, player) {
  return track.id === "score" && onTeam(player) ? "Team score" : track.label;
}

// "Mapuche and 2 city-states": the city-states stand further down the screen.
function enemiesInWords(enemies) {
  const minor = enemies.filter(player => player.is_minor);
  const said = enemies.filter(player => !player.is_minor).map(player => player.civ);
  if (minor.length) said.push(minor.length === 1 ? minor[0].civ : `${minor.length} city-states`);
  return listInWords(said);
}

// A leader's tag on the ribbon: the two letters of `fdMonogram`, or as many as
// it takes to tell them from the others here. Korea and the Kongo were both "KO".
function ribbonTag(civ, civs) {
  const others = civs.filter(name => name !== civ);
  if (others.every(name => fdMonogram(name) !== fdMonogram(civ))) return fdMonogram(civ);
  const cut = (name, letters) => name.replace(/\s+/g, "").slice(0, letters).toUpperCase();
  let letters = 3;
  while (letters < 6 && others.some(name => cut(name, letters) === cut(civ, letters))) letters++;
  return cut(civ, letters);
}

// ------------------------------------------- the lines of the two trees
// The lines of the tree. A node's own box gives the ends of each curve, so the
// layout stays with the stylesheet; the gutters between the era columns are
// where the lines show, and the nodes sit above them. Hovering a node lights
// the whole chain still standing between the player and it.
const SVG_NS = "http://www.w3.org/2000/svg";
function drawTreeLines(holder, specs, known, current, plan) {
  const nodes = new Map([...holder.querySelectorAll(".tnode[data-n]")]
    .map(node => [node.dataset.n, node]));
  holder.querySelector(".tlines")?.remove();
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("class", "tlines");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("width", holder.scrollWidth);
  svg.setAttribute("height", holder.scrollHeight);
  const onPath = n => n === current || plan.includes(n);
  for (const [name, node] of nodes) {
    for (const need of specs[name].requires) {
      const from = nodes.get(need);
      if (!from) continue;
      const x1 = from.offsetLeft + from.offsetWidth, y1 = from.offsetTop + from.offsetHeight / 2;
      const y2 = node.offsetTop + node.offsetHeight / 2;
      // Two nodes of one era stack in one column, so that line bows out into
      // the gutter and comes back rather than running through the column.
      const sameColumn = from.parentElement === node.parentElement;
      const x2 = sameColumn ? x1 : node.offsetLeft;
      const bend = sameColumn ? 18 : Math.max(16, (x2 - x1) / 2);
      const line = document.createElementNS(SVG_NS, "path");
      line.setAttribute("d", sameColumn
        ? `M${x1} ${y1}C${x1 + bend} ${y1} ${x1 + bend} ${y2} ${x2} ${y2}`
        : `M${x1} ${y1}C${x1 + bend} ${y1} ${x2 - bend} ${y2} ${x2} ${y2}`);
      line.setAttribute("class", onPath(name) && (onPath(need) || known.has(need)) ? "on-path"
        : known.has(name) ? "studied" : known.has(need) ? "open" : "");
      line.dataset.from = need;
      line.dataset.to = name;
      svg.append(line);
    }
  }
  holder.append(svg);
  holder.onmouseover = event => {
    const node = event.target.closest?.(".tnode[data-n]");
    const chain = new Set(node ? [node.dataset.n] : []);
    for (const name of chain)
      if (!known.has(name)) for (const need of specs[name].requires) chain.add(need);
    for (const line of svg.children)
      line.classList.toggle("lit", chain.has(line.dataset.to) && chain.has(line.dataset.from) &&
        !known.has(line.dataset.to));
  };
}
// A line ends at its node's box, and that box has its height once the text in
// it has its size (`responsiveFit`): read before, the lines stood as much as 244
// pixels off. So they are drawn when the browser has laid the nodes out, before
// it shows them, and again whenever a node comes to another size.
let treeIsLaid = null;
const treeNodeSizes = typeof ResizeObserver === "function" ? new ResizeObserver(() => {
  if (document.getElementById("tree").classList.contains("open")) treeIsLaid?.();
}) : null;
function onceTreeIsLaid(holder, act) {
  treeIsLaid = act;
  if (!treeNodeSizes) { act(); return; }
  treeNodeSizes.disconnect();
  for (const node of holder.querySelectorAll(".tnode")) treeNodeSizes.observe(node);
}
