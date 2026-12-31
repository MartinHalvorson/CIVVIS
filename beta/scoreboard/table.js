  // fair-elo: begin
  // The site's one Elo table (`.fair-elo`), put into Home, Tournaments and
  // ELO Rankings from this one file (`beta/elo_page.py`). (Operator
  // 2026-12-08: "we should have a noncheating elo section on home as teh
  // default and user can check cheating to include the cheating as well
  // (they can uncheck noncheating if they want)"). The record's
  // `scoreboard` (`beta/elo_page.py`) is its rows, a player each with its
  // place on the Scale of Cheating and its Elo in each of the four kinds of
  // game ("4 cols: 6P continenst (all (often diplo), no diplo (often
  // religion), no diplo or religion (often science or culture)), and 2P
  // domination or score only"), every figure from the official games in
  // Civilization VI against the Firaxis AI alone ("only can count official
  // games played against firaxis ai (single player or hotseat setups)"), Lv
  // 4 Prince held at 1000 in each ("lv 4 prince is 1000 for all elo
  // scales"). The two checks say which rows are listed: the players given
  // no AI bonus (Non-cheating, the one checked when the page opens) and the
  // players given some (Cheating, which opens a check for each of their
  // levels), so with both checked every player is ranked together, and with
  // neither none is. The third check lists the
  // centaurs (operator 2026-12-09: "on our home/ elo chart, we should have
  // an option to check "include centaur games" and add the centaur games
  // into the elo table"), off when the page opens: a game a person began
  // and a strategy closed out, played by a player of its own named for the
  // person, the Online turn they handed over at and the strategy
  // (`dev-54-leapoffaith`). They were placed as a person is, so listing
  // them moves no other figure. The heading says who is listed (operator
  // 2026-12-10: "change elo rankings to ELO Leaderboard: Civ 6 no-cheat AI
  // (and swaps to ...Civ 6 AI)"), and the Scale of Cheating is a column of
  // its own before the kinds of game, always ("add scale of cheating to the
  // tpo elo chart too. col before the maps"). The switch over the table
  // says which games rate it ("we should expand the first table with an
  // firaxis play or civvis self-play. defaults to firaxis but same table
  // with values for both that swap with the switch"): Firaxis play, the
  // official games above, or CIVVIS self-play, a row's `self` figures, each
  // column read at its self-play fit (`elo_page.self_fit`), a level by its
  // stand-in, our agent with that level's handicap, Prince's at 1000. It
  // opens on Firaxis play unless nothing is rated there. A margin of error
  // over 200 is white, as its figure is: the uncertain figures are the ones
  // marked ("we should highlight elo margins of error over 200 games in
  // white too"; 2026-12-13: "right now we highlight the +- score
  // uncertainty when under the limit, we should highlight the over").
  // A column's name ranks the
  // table by it; a player with no figure in that column follows those with
  // one, by its best figure elsewhere. The page opens ranked by 6P
  // Continents with the Diplomatic victory off (operator 2026-12-13: "lets
  // make 6p continents no diplo the default col to sort the elo table by"),
  // and by the first column with a figure where that one has none. A player
  // given no bonus says "(none)" on the Scale of Cheating, a little faint
  // ("add a somewhat faint (none) to the scale of cheating col for
  // strategies that don't cheat"). A player not rated yet keeps its row
  // ("we want all civvis ai strategies, eventually all tested 0-4 cheat
  // level"), its figures dashes: of the strategies, the ones Civilization
  // VI can test, and no other is in the record (operator 2026-12-12: "we
  // should only have testable strategies in the elo rankings";
  // `elo_page.TESTABLE`), so self-play lists the same strategies, and says
  // so. Every figure arrives through textContent.
  (() => {
    let data = null;
    try { data = JSON.parse(document.getElementById("elo-data").textContent); } catch (_) { return; }
    const block = document.querySelector(".fair-elo");
    const board = data && typeof data === "object" ? data.scoreboard : null;
    if (!block || !board || !Array.isArray(board.rows) || !Array.isArray(board.columns)) return;
    const section = block.closest("section") || document;
    // The table is named by its section's title, whichever page it stands on.
    const title = section.querySelector("[data-fair-title]");
    if (title && title.id) block.querySelector("table").setAttribute("aria-labelledby", title.id);
    const make = (tag, cls, text) => {
      const node = document.createElement(tag);
      if (cls) node.className = cls;
      if (text != null) node.textContent = text;
      return node;
    };
    const count = (n) => Number.isSafeInteger(n = Number(n)) ? String(n).replace(/\B(?=(?:\d{3})+$)/g, ",") : n.toLocaleString("en-US");
    const SAYS = { continents6: "6P Continents, every victory on", continents6_no_diplo: "6P Continents, Diplomatic victory off",
      continents6_no_diplo_religion: "6P Continents, Diplomatic and Religious victories off",
      pangaea2_domination: "2P Pangaea duel, Domination or Score only" };
    // A self-play fit a column is read at when it has none of its own.
    const FITS = { ...SAYS, pangaea2_no_religion: "2P Pangaea, Religious victory off" };
    // A margin of error over this is a figure still uncertain: white.
    const UNSURE = 200;
    const unsure = (x) => Number(x.margin) > UNSURE;
    // A place on the Scale of Cheating in stars, a star a step (operator
    // 2026-12-10: "lets use stars to denote cheat level"). None is no star,
    // and the cell says so: "(none)".
    const stars = (n) => "★".repeat(Math.max(0, Number(n) || 0));
    const NONE = "(none)";
    const CHEAT_STEPS = {
      0: "Plays under base Prince rules with no AI-only bonuses.",
      1: "King (1 step): +16% Science/Culture/Faith, +40% Production/Gold, +1 Combat Strength, +20% unit XP, +1 Warrior, +1 Builder.",
      2: "Emperor (2 steps): +24% Science/Culture/Faith, +60% Production/Gold, +2 Combat Strength, +30% unit XP, +2 Warriors, +1 Builder, +1 Settler.",
      3: "Immortal (3 steps): +32% Science/Culture/Faith, +80% Production/Gold, +3 Combat Strength, +40% unit XP, +3 Warriors, +2 Builders, +1 Settler.",
      4: "Deity (4 steps): +40% Science/Culture/Faith, +100% Production/Gold, +4 Combat Strength, +50% unit XP, +4 Warriors, +2 Builders, +2 Settlers.",
      5: "Lv 9 (5 steps): +48% Science/Culture/Faith, +120% Production/Gold, +5 Combat Strength, +60% unit XP, +5 Warriors, +3 Builders, +2 Settlers.",
      6: "Lv 10 (6 steps): +56% Science/Culture/Faith, +140% Production/Gold, +6 Combat Strength, +70% unit XP, +6 Warriors, +3 Builders, +3 Settlers.",
    };
    // The scale counts steps over Prince, whose own AI is not paid nothing.
    const PRINCE_AI = "Civilization VI’s own AI at Prince, where the scale starts, gains +8% Science/Culture/Faith, +20% Production/Gold and +10% unit XP.";
    const modNote = (r) => r.kind === "mod" && /\bRHAI\b/.test(r.player || r.name || "")
      ? "\nRHAI = RomanHoliday\u2019s AI Rework" + (/\bFair\b/.test(r.player || r.name || "") ? " (Fair variant: AI-only bonuses removed)." : ".")
      : "";
    const cheatSaid = (r) => "Scale of Cheating " + r.cheat + (r.cheat > 0 ? " (" + stars(r.cheat) + ")" : " (none)")
      + "\n" + (r.cheat_note || (r.kind === "level" && !r.cheat && PRINCE_AI) || CHEAT_STEPS[r.cheat] || (r.cheat + " steps of Civilization VI AI bonuses over Prince.")) + modNote(r);
    // The levels a player can have the AI bonuses of. Cheating opens a check
    // for each (operator 2026-12-30: "we should also allow users to select the
    // cheat levels they want to include, when cheating filter is selected.
    // they can include Lv4 (prince) through lv 8 (deity). and check or uncheck
    // any of them"), and one for a level past Deity once a player there is rated.
    const LEVELS = { 4: "Prince", 5: "King", 6: "Emperor", 7: "Immortal", 8: "Deity", 9: "Deity+1", 10: "Deity+2" };
    const levelOf = (r) => r.level || (board.baseline || 4) + r.cheat;
    const pickable = Object.keys(LEVELS).map(Number).filter((level) => level <= 8 || board.rows.some((r) => r.cheat > 0 && levelOf(r) === level));
    // The column the page opens ranked by: 6P Continents, Diplomatic victory off.
    const OPEN = "continents6_no_diplo";
    const KINDS = { agent: "CIVVIS AI strategy", level: "Civilization VI’s own AI", mod: "AI mod", person: "Person",
      centaur: "Centaur: a person opens, a CIVVIS AI strategy closes the game out" };
    const PLAYBOOKS = {
      holy: "Races for a Great Prophet, develops Holy Sites, and sends coordinated Apostle waves (formerly HolyRoller).",
      tourist: "Builds a cultural core, Theater Squares, and Great Works to push Tourism (formerly TouristTrap).",
      moonshot: "Prioritizes Campuses, industry, and Spaceports to race straight through space projects (formerly MoonshotMaven).",
      swing: "Courts city-states, banks Diplomatic Favor, and contests World Congress and Statue of Liberty.",
      siege: "Assembles a combined field army and late air power to press directly for capitals.",
      jack: "Reads the map and pivots toward whichever victory path is most open.",
      forward: "Same adaptive planner as JackOfAllTrades, founding new cities wherever another city pays back its cost.",
      foundry: "Builds an Industrial Zone core first, then channels high Production into an open victory (formerly ProdMaxxer).",
      tally: "Runs up the score with districts and wonders first, then goes for Science. If only Score can win, it takes a neighbour's cities instead (RunUpTheScore).",
    };
    const playbookOf = (r) => r.kind === "agent" && PLAYBOOKS[r.id] ? "\nPlaybook: " + PLAYBOOKS[r.id] : "";
    const ORDER = ["agent", "centaur", "person", "mod", "level"];
    const columns = board.columns.map((c) => c.key);
    const days = board.days || 30;
    const columnOf = (key) => board.columns.find((c) => c.key === key) || {};
    const nameOf = (key) => { const head = block.querySelector('[data-fair-col="' + key + '"] b'); return head ? head.textContent : key; };
    // A row's figures in a play: the official games' (`elo`) or self-play's (`self`).
    const ratedIn = (play, r, key) => ((play === "self" ? r.self : r.elo) || {})[key] || null;
    const opening = (play) => [OPEN, ...columns].find((key) => columns.includes(key) && board.rows.some((r) => ratedIn(play, r, key))) || null;
    const play = opening("firaxis") || !opening("self") ? "firaxis" : "self";
    const state = { play, fair: true, cheat: false, levels: new Set(pickable), centaur: false, sort: opening(play) || columns[0] };
    // A link to a comparison opens with the bonus rows alongside the fair
    // ones. Keep the normal defaults for unknown and unrated setups.
    const comparison = new URLSearchParams(location.search).get("compare");
    if (columns.includes(comparison) && columnOf(comparison).rated) {
      state.sort = comparison;
      state.cheat = true;
    }
    const rated = (r, key) => ratedIn(state.play, r, key);
    // After just one game the estimate can mostly reflect the prior. Show
    // the actual result alongside it instead of suggesting a hard limit.
    const provisional = (x) => state.play === "firaxis" && x && !x.baseline && x.games === 1;
    const figure = (x) => provisional(x) ? "≈" + Math.round(x.elo)
      : (x.bound === "upper" ? "≤" : x.bound === "lower" ? "≥" : "") + Math.round(x.elo);
    // For a level or mod the ledger counts CIVVIS wins against that AI.
    const result = (r, x) => (r.kind === "level" || r.kind === "mod" ? !x.wins : x.wins) ? "1 win" : "1 loss";
    // A player in full: its level, its maker, its AI and, for CIVVIS, the
    // version last rated, e.g. "Lv 8 (Deity) CIVVIS LeapOfFaith 20261224".
    const versionOf = (r) => (r.version || {})[state.play === "self" ? "self" : "elo"] || "";
    const fullName = (r) => [r.player || r.name, versionOf(r)].filter(Boolean).join(" ");
    const best = (r) => Math.max(-Infinity, ...columns.map((key) => (rated(r, key) ? rated(r, key).elo : -Infinity)));
    // Whether a row is listed: a centaur by its own check, every other
    // player by its place on the Scale of Cheating, and one with bonuses by
    // its level's check too. A strategy with bonuses is listed in the play
    // that rated it: the other would add four rows of dashes for each.
    const listing = (r) => r.kind === "centaur" ? state.centaur
      : !(r.cheat > 0) ? state.fair
      : state.cheat && state.levels.has(levelOf(r)) && (r.kind !== "agent" || columns.some((key) => rated(r, key)));
    // The levels checked, in words, while some are not: "Lv 5 and Lv 8".
    const picked = () => state.levels.size === pickable.length ? ""
      : listOf(pickable.filter((level) => state.levels.has(level)).map((level) => "Lv " + level));
    // A centaur's handover, in words: "Dev to turn 54 (counted at Online speed), then LeapOfFaith".
    const handed = (r) => r.kind === "centaur"
      ? "\n" + (r.person || "") + " to turn " + (r.turn == null ? "?" : r.turn) + " (counted at Online speed), then " + (r.closer || "") : "";
    const interval = (x) => (x.margin ? " ±" + Math.round(x.margin) + " (95% interval " + Math.round(x.elo - x.margin) + "–" + Math.round(x.elo + x.margin) + ")" : "");
    // A player who never lost has no upper limit the games can show, and one
    // who never won no lower one. The figure is the middle of what is likely,
    // with its ±, and not itself a limit: until 2026-12-24 it was said to be
    // ("so at least this" of ≥2135 ±399, four wins of four).
    const HIGHER = ", so it could be far higher", LOWER = ", so it could be far lower";
    const bounded = (x, never, none) => (x.bound === "lower" ? "; " + never + HIGHER : x.bound === "upper" ? "; " + none + LOWER : "");
    // In self-play every winner's figure is a floor in a fit where Prince,
    // which sets the scale, won no table (docs/ELO.md, "Bounds"). Its margin
    // is for setting it beside another such figure, so no interval is said.
    // Stand-in levels (`x.stand`) carry no game counts of their own, so check
    // whether Lv 4 (Prince) itself is an upper bound in that column.
    const princeFloored = (key) => state.play === "self" && board.rows.some((row) => {
      if (row.kind !== "level" || row.level !== (board.baseline || 4)) return false;
      const base = ratedIn("self", row, key);
      return !!(base && base.bound === "upper");
    });
    const floored = (x, key) => state.play === "self" && !!x && x.bound === "lower"
      && (x.stand ? princeFloored(key) : x.wins < x.games);
    // In CIVVIS self-play: the column's fit, the nearest one where it has none of its own.
    const selfSaid = (r, key) => {
      const x = rated(r, key);
      const fit = (columnOf(key).self || {}).fit;
      const at = fit && fit !== key ? " (read at the " + (FITS[fit] || fit) + " self-play fit, the nearest one played)" : "";
      const who = fullName(r) + " · " + (SAYS[key] || key) + ", CIVVIS self-play";
      if (!x) return who + ": " + (r.kind === "agent" || r.kind === "level" ? "not rated there yet" : "plays no CIVVIS self-play");
      if (x.baseline) return who + ": the simulator’s stand-in for it, a CIVVIS agent with Prince’s handicap, held at 1000: the baseline every other figure is measured from" + at;
      if (x.stand) return who + ": " + figure(x) + (floored(x, key) ? "" : interval(x))
        + "; the simulator’s stand-in for it, a CIVVIS agent with " + x.stand + "’s handicap" + at
        + bounded(x, floored(x, key) ? "Lv 4 (Prince) won none there" : "never beaten there", "it has not won there yet");
      return who + ": " + figure(x) + (floored(x, key) ? "" : interval(x)) + "; won " + count(x.wins) + " of " + count(x.games) + (x.games === 1 ? " self-play table" : " self-play tables") + at
        + bounded(x, floored(x, key) ? "Lv 4 (Prince) won none there" : "never beaten there", "it has not won there yet");
    };
    const said = (r, key) => {
      if (state.play === "self") return selfSaid(r, key);
      const x = rated(r, key);
      const where = SAYS[key] || key;
      if (!x) return fullName(r) + " · " + where + ": no official game leads to Lv 4 (Prince) yet";
      if (provisional(x)) return fullName(r) + " · " + where + " · provisional Elo " + Math.round(x.elo) + interval(x)
        + "\n" + result(r, x) + (x.cross ? " in another setup" : "") + " in the last " + days + (days === 1 ? " day" : " days")
        + (x.matchup ? " · " + x.matchup : "");
      if (x.baseline) return fullName(r) + " · " + where + ": the baseline, held at 1000. CIVVIS won "
        + count(x.wins) + " of " + count(x.games) + (x.games === 1 ? " official game" : " official games") + " against it in the last " + days + (days === 1 ? " day" : " days");
      const games = r.kind === "level" || r.kind === "mod"
        ? "CIVVIS won " + count(x.wins) + " of " + count(x.games) + " official games against it"
        : x.cross
          ? "no games of this kind yet, so placed from its others: won " + count(x.wins) + " of " + count(x.games) + " official games"
          : "won " + count(x.wins) + " of " + count(x.games) + " official games";
      return fullName(r) + " · " + where + ": " + figure(x)
        + interval(x) + "; " + games + " in the last " + days + (days === 1 ? " day" : " days") + bounded(x, "never beaten there", "it has not won there yet");
    };
    // A column's name, as its button says it: the games it counts.
    const headSaid = (key) => {
      const column = columnOf(key);
      if (state.play === "self") {
        const own = column.self;
        return (SAYS[key] || "") + ": " + (own && own.tables
          ? "CIVVIS self-play, " + count(own.tables) + (own.tables === 1 ? " simulator table" : " simulator tables") + (own.players ? " of " + own.players + " players" : "")
            + (own.fit !== key ? ", read at the " + (FITS[own.fit] || own.fit) + " fit, the nearest one played" : "") + ". Rank by this column"
          : "no CIVVIS self-play fit yet");
      }
      return (SAYS[key] || "") + ": " + (column.rated
        ? count(column.rated) + (column.rated === 1 ? " official game" : " official games") + " in the last " + days + (days === 1 ? " day" : " days") + ". Rank by this column"
        : column.games ? count(column.games) + (column.games === 1 ? " official game" : " official games") + " in the last " + days + (days === 1 ? " day" : " days") + ", none against Lv 4 (Prince) yet: nothing here can be measured from it"
        : "no official game in the last " + days + (days === 1 ? " day" : " days"));
    };
    const total = board.columns.reduce((sum, c) => sum + (c.rated || 0), 0);
    const fitted = [...new Map(board.columns.filter((c) => c.self && c.self.fit).map((c) => [c.self.fit, c.self])).values()];
    // The strategies at Lv 5 and up are rated from games of their own
    // (`strategy_elo --add-bonus-games`), counted while those levels are listed.
    const simulated = () => fitted.reduce((sum, f) => sum + (f.tables || 0)
      + (state.cheat && [...state.levels].some((level) => level > 4) ? f.boosted || 0 : 0), 0);
    // The mods' games are among the ones that rate it, so it says so: until
    // 2026-12-22 it said "against the Firaxis AI alone", of 2,128 games with
    // some 800 against the mods.
    const modded = board.rows.some((r) => r.kind === "mod" && columns.some((key) => ratedIn("firaxis", r, key)));
    const sub = () => {
      const boostedAgents = state.play === "self" && board.rows.some((r) => r.kind === "agent" && r.cheat > 0 && listing(r));
      return (state.play === "self" ? "The stand-in for the Firaxis AI" : "The Firaxis AI") + " at Lv 4 (Prince) is set at 1000. " + (state.play === "self"
        ? "Across " + count(simulated()) + (simulated() === 1 ? " simulated game" : " simulated games") + ", CIVVIS uses each difficulty’s bonuses "
          + (boostedAgents ? "both to model the Firaxis AI and to rate boosted CIVVIS strategies (matching Advanced Setup → CIVVIS bonuses in the Steam mod). "
            : "to model the Firaxis AI. ")
          + "Only the strategies Civilization VI can test are listed."
          + board.columns.filter((c) => c.self && c.self.fit && c.self.fit !== c.key)
            .map((c) => " " + nameOf(c.key) + " uses ratings from the closest setup tested, " + (FITS[c.self.fit] || c.self.fit) + ".").join("")
        : "Ratings use " + count(total) + (total === 1 ? " game" : " games") + " in Civilization VI against the built-in AI" + (modded ? " and AI mods" : "")
          + " across difficulty levels in the last " + days + (days === 1 ? " day" : " days") + ".");
    };
    // Which strategy leads the column it is ranked by, and which others the
    // games cannot tell from it. Every ± on the table is measured from
    // Prince; how far two strategies stand apart is known better than that,
    // or worse, and the medals say nothing of it.
    const strategy = (id) => board.rows.find((r) => r.kind === "agent" && r.id === id && !r.cheat);
    const behind = (r, key) => {
      const lead = state.play === "self" ? null : columnOf(key).lead;
      const first = lead && strategy(lead.id), x = r && rated(r, key);
      if (!first || !x || r.kind !== "agent" || r.cheat || !(r.id in lead.gaps)) return null;
      const by = rated(first, key).elo - x.elo;
      return { first: first.name, name: r.name, by, needs: lead.gaps[r.id], clear: by > lead.gaps[r.id] };
    };
    // The order can turn round from column to column, so the line opens with
    // the one it speaks of.
    const WITHIN = { continents6: "With every victory on", continents6_no_diplo: "With the Diplomatic victory off",
      continents6_no_diplo_religion: "With the Diplomatic and Religious victories off", pangaea2_domination: "In the two-player duel" };
    const NUMBER = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    const listOf = (names) => names.length < 2 ? names.join("") : names.slice(0, -1).join(", ") + " and " + names[names.length - 1];
    const leads = () => {
      const column = columnOf(state.sort), gaps = column.lead ? Object.keys(column.lead.gaps).map((id) => behind(strategy(id), state.sort)).filter(Boolean) : [];
      if (!gaps.length || !state.fair) return "";
      const clear = gaps.filter((g) => g.clear).map((g) => g.name), open = gaps.filter((g) => !g.clear).map((g) => g.name);
      const group = state.cheat ? "no-cheat CIVVIS" : "CIVVIS";
      const first = (WITHIN[state.sort] || "In " + nameOf(state.sort)) + ", " + gaps[0].first + (clear.length ? " is clearly ahead of " : " is rated highest of the " + group + " strategies, but ");
      if (!open.length) return first + (clear.length > 2 ? "every other " + group + " strategy" : listOf(clear)) + ".";
      if (!clear.length) return first + (open.length > 2 ? "the other " + (NUMBER[open.length] || open.length) + " could each" : listOf(open) + " could") + " be as strong.";
      return first + listOf(clear) + "; " + (open.length > 2 ? "the other " + (NUMBER[open.length] || open.length) + " " + group + " strategies could each" : listOf(open) + " could") + " be as strong.";
    };
    // What each mark on the table says, and whether it is on it.
    const marks = (listed) => {
      const cells = listed.flatMap((r) => columns.map((key) => [key, rated(r, key)]));
      const shown = cells.map((pair) => pair[1]);
      return [
        ["±", "95% margin of error, white if over " + UNSURE, shown.some((x) => x && !x.baseline && x.margin)],
        ["≈", "provisional Elo from one game", shown.some(provisional)],
        ["≥", (cells.some(([key, x]) => x && floored(x, key)) ? "Lv 4 (Prince) won no table there" : "unbeaten there") + HIGHER,
          shown.some((x) => x && !provisional(x) && x.bound === "lower")],
        ["≤", "has not won there yet" + LOWER, shown.some((x) => x && !provisional(x) && x.bound === "upper")],
        ["↗", "no games of this kind yet: placed from others", state.play !== "self" && shown.some((x) => x && x.cross)],
        ["–", "not rated there", shown.some((x) => !x)],
        ["★", "one step of AI bonuses; the Firaxis AI has " + stars(4) + " at Deity", listed.some((r) => r.cheat > 0)],
      ].filter((mark) => mark[2]);
    };
    const body = block.querySelector("tbody");
    // Show the audited free-for-alls separately by speed and seat count.
    // A comparison reveals the opponents and ranks the same table by the
    // setup they played, even when that is not the default column.
    const hotseat = block.querySelector("[data-fair-hotseat]");
    let hotseatGames = 0;
    for (const column of board.columns) {
      if (!column.hotseat || !column.hotseat.length) continue;
      if (column.key === comparison) hotseat.open = true;
      const heading = make("p");
      heading.append(make("b", "", SAYS[column.key]));
      hotseat.append(heading);
      for (const match of column.hotseat) {
        hotseatGames += match.games;
        const line = make("p");
        line.append(make("b", "", "CIVVIS won " + count(match.wins) + " of " + count(match.games)),
          " against " + match.opponent + " · " + match.speed + " speed · " + match.ours + " CIVVIS "
          + (match.ours === 1 ? "seat" : "seats") + " and " + match.theirs + " rival " + (match.theirs === 1 ? "seat" : "seats"));
        hotseat.append(line);
      }
      const compare = make("button", "", "Compare ratings");
      compare.type = "button";
      compare.title = "Sort the leaderboard by " + SAYS[column.key] + " and show both fair and AI-bonus rows side by side";
      compare.setAttribute("aria-label", "Compare ratings for " + SAYS[column.key]);
      compare.addEventListener("click", () => {
        state.sort = column.key;
        state.fair = true;
        listCheating();
        draw();
        block.querySelector('[data-fair-col="' + state.sort + '"] button').focus();
      });
      const actions = make("div", "fair-elo-play");
      actions.append(compare);
      hotseat.append(actions);
    }
    if (Array.isArray(board.other_hotseat) && board.other_hotseat.length) {
      const heading = make("p");
      heading.append(make("b", "", "Other setups · outside the four rated columns"));
      hotseat.append(heading);
      for (const match of board.other_hotseat) {
        hotseatGames += match.games;
        const line = make("p");
        line.append(make("b", "", "CIVVIS won " + count(match.wins) + " of " + count(match.games)),
          " against " + match.opponent + " · " + match.setup + " · " + match.speed + " speed · " + match.ours + " CIVVIS "
          + (match.ours === 1 ? "seat" : "seats") + " and " + match.theirs + " rival " + (match.theirs === 1 ? "seat" : "seats"));
        hotseat.append(line);
      }
    }
    hotseat.querySelector("summary").textContent = "Hot Seat results · " + count(hotseatGames)
      + (hotseatGames === 1 ? " game" : " games") + " in the last " + days + (days === 1 ? " day" : " days");
    const levelChecks = block.querySelector("[data-fair-levels]");
    for (const level of pickable) {
      const label = make("label"), check = make("input");
      check.type = "checkbox";
      check.dataset.fairLevel = String(level);
      check.addEventListener("change", () => { state.levels[check.checked ? "add" : "delete"](level); draw(); });
      label.title = level === 4 ? "Players at Prince that still have AI bonuses of their own, such as RomanHoliday\u2019s AI Rework (RHAI). A player with none is under Non-cheating."
        : CHEAT_STEPS[level - 4];
      label.append(check, " Lv " + level + " (" + LEVELS[level] + ")");
      levelChecks.append(label);
    }
    // Every player with bonuses, at every level.
    const listCheating = () => { state.cheat = true; state.levels = new Set(pickable); };
    const draw = () => {
      for (const check of block.querySelectorAll("[data-fair-check]")) check.checked = state[check.dataset.fairCheck];
      for (const check of levelChecks.querySelectorAll("input")) check.checked = state.levels.has(Number(check.dataset.fairLevel));
      levelChecks.hidden = !state.cheat;
      // With every level unchecked nobody with bonuses is listed.
      const cheating = state.cheat && state.levels.size > 0, levels = picked();
      hotseat.hidden = state.play !== "firaxis" || !hotseatGames;
      const listed = board.rows.filter(listing);
      listed.sort((a, b) => {
        const x = rated(a, state.sort), y = rated(b, state.sort);
        if (!x !== !y) return x ? -1 : 1;
        if (x && y && x.elo !== y.elo) return y.elo - x.elo;
        const p = best(a), q = best(b);
        if (p !== q) return q - p;
        return (ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind)) || String(a.name).localeCompare(String(b.name)) || (a.cheat - b.cheat);
      });
      body.textContent = "";
      const MEDALS = { 1: ["gold", "Gold medal"], 2: ["silver", "Silver medal"], 3: ["bronze", "Bronze medal"] };
      // If a person (Dev) ranks first, leave them unmedaled above the podium
      // and give gold/silver/bronze starting at the first AI model (operator
      // 2026-12-14: "no medal for dev ranking if dev is first. give gold to
      // the first ai model").
      const isAiModel = (r) => r.kind !== "person" && r.kind !== "centaur";
      let place = 0, ranked = 0, previousElo = null, personLeads = null;
      for (const r of listed) {
        const row = make("tr", "is-" + r.kind);
        row.dataset.cheat = String(r.cheat);
        if (r.kind === "mod" && r.id) row.dataset.mod = r.id;
        const rankCell = make("td", "is-n");
        const score = rated(r, state.sort);
        if (score) {
          if (personLeads === null) personLeads = r.kind === "person";
          if (personLeads && place === 0 && !isAiModel(r)) {
            rankCell.textContent = "–";
            rankCell.title = r.kind === "person"
              ? "No medal while first; gold goes to the first AI model"
              : "No medal before the first AI model";
          } else {
            // Other columns and names order tied rows but award no advantage.
            ranked++;
            if (score.elo !== previousElo) place = ranked;
            previousElo = score.elo;
            const medal = MEDALS[place];
            if (medal) {
              const badge = make("span", "fair-elo-medal is-" + medal[0], String(place));
              badge.setAttribute("aria-label", place + " (" + medal[1] + ")");
              rankCell.title = medal[1];
              rankCell.append(badge);
            } else {
              rankCell.textContent = String(place);
            }
          }
        }
        row.append(rankCell);
        const name = make("td", "is-ident"), who = make("span", "fair-elo-name");
        // The level, a little fainter, then the player it is the level of.
        const [, level, rest] = /^(Lv \d+ \([^)]*\)) (.*)$/.exec(r.player || "") || [null, "", r.name];
        const ai = make("span", "fair-elo-ai");
        if (level) who.append(make("span", "fair-elo-level", level), " ");
        // A name may take more lines on a phone, broken between its words
        // (MoonshotFactory's are two) and never inside a version's date.
        const parts = String(rest).split(/(\([^)]*\))/).flatMap((part, at) =>
          at % 2 ? part : part.replace(/([a-z])(?=[A-Z])/g, "$1\n").split("\n"));
        for (const part of parts) {
          if (!part) continue;
          if (ai.firstChild && part[0] !== "(") ai.append(make("wbr"));
          ai.append(part[0] === "(" ? make("span", "", part) : part);
        }
        if (versionOf(r)) ai.append(" ", make("span", "fair-elo-version", versionOf(r)));
        who.append(ai);
        name.append(who);
        if (r.note || r.cheat > 0) {
          const note = make("small");
          if (r.note) note.append(make("span", "fair-elo-tilt", r.note));
          if (r.cheat > 0) note.dataset.stars = stars(r.cheat);
          who.append(" ", note);
        }
        name.title = fullName(r) + (r.note ? " · " + r.note : "") + "\n" + (KINDS[r.kind] || "") + " · Scale of Cheating " + r.cheat
          + (r.cheat_note ? ": " + r.cheat_note
            : r.cheat > 0 ? ": plays with " + r.cheat + (r.cheat === 1 ? " step" : " steps") + " of the AI bonuses Civilization VI hands its own AI over Prince"
            // The game pays any AI of its own a little at Prince (`PRINCE_AI`).
            : r.kind === "level" || r.kind === "mod" ? ": plays with only the small bonus Civilization VI gives an AI at Prince"
            : ": plays with no bonus") + handed(r) + playbookOf(r) + modNote(r);
        row.append(name);
        // Its place on the scale in stars, a star a step: none is no star,
        // and "(none)", a little faint. The cell says the number to a reader
        // who is read the page.
        const cheat = make("td", "is-cheat" + (r.cheat > 0 ? " is-on" : " is-fair"), r.cheat > 0 ? stars(r.cheat) : NONE);
        cheat.setAttribute("aria-label", String(r.cheat));
        cheat.title = cheatSaid(r);
        row.append(cheat);
        for (const key of columns) {
          const x = rated(r, key);
          const cell = make("td", (x ? "is-value" : "is-none") + (x && x.cross && state.play !== "self" ? " is-cross" : "") + (key === state.sort ? " is-sorted" : ""), x ? figure(x) : "–");
          if (x) cell.append(make("small", !x.baseline && unsure(x) ? "is-unsure" : "", x.baseline ? "base" : x.margin ? "±" + Math.round(x.margin) : ""));
          if (provisional(x)) cell.append(make("span", "fair-elo-result", result(r, x)));
          const gap = behind(r, key);
          cell.title = said(r, key) + (gap ? "\n" + Math.round(gap.by) + " behind " + gap.first + (gap.clear ? ": more than the " + gap.needs + " luck alone can make" : ": too close to call, as luck alone can make " + gap.needs) : "");
          row.append(cell);
        }
        body.append(row);
      }
      for (const head of block.querySelectorAll("[data-fair-col]")) {
        const on = head.dataset.fairCol === state.sort;
        head.classList.toggle("is-sorted", on);
        if (on) head.setAttribute("aria-sort", "descending"); else head.removeAttribute("aria-sort");
        head.querySelector("button").title = headSaid(head.dataset.fairCol);
      }
      for (const button of block.querySelectorAll("[data-fair-play]")) button.setAttribute("aria-pressed", String(button.dataset.fairPlay === state.play));
      block.querySelector("[data-fair-empty]").hidden = listed.length > 0;
      block.querySelector("[data-fair-empty-says]").textContent = !state.cheat ? "Check Non-cheating, Cheating or Include centaur games to list players."
        : cheating ? "No player with bonuses is rated at " + (levels || "these levels") + (state.play === "self" ? " in CIVVIS self-play." : " in Firaxis play.")
        : "Check a cheating level to list players.";
      block.querySelector(".fair-elo-scroll").hidden = listed.length === 0;
      title.textContent = "ELO Leaderboard: " + (cheating ? "Civ 6 AI" : "Civ 6 no-cheat AI");
      section.querySelector("[data-fair-scale]").textContent = [state.play === "self" ? "CIVVIS self-play" : "Firaxis play",
        state.fair && !cheating ? "Scale of Cheating: no stars" : !cheating ? ""
          : state.fair ? "non-cheating and cheating" + (levels ? " at " + levels : "")
          : levels ? "cheating at " + levels : "Scale of Cheating: " + stars(1) + " and up",
        state.centaur ? "centaur games included" : ""].filter(Boolean).join(" · ");
      const answer = leads();
      block.querySelector("[data-fair-sub]").replaceChildren(...(answer ? [make("b", "", answer), " "] : []), sub());
      const cheatHint = block.querySelector("[data-fair-cheat-hint]");
      const showCheatBtn = block.querySelector("[data-fair-show-cheat]");
      if (cheatHint && showCheatBtn) {
        const hasBonusRows = board.rows.some((r) => r.cheat > 0 && columns.some((key) => rated(r, key)));
        cheatHint.hidden = !state.fair || state.cheat || !hasBonusRows;
        if (!cheatHint.hidden) {
          const bonusAgents = state.play === "self"
            && board.rows.some((r) => r.kind === "agent" && r.cheat > 0 && columns.some((key) => rated(r, key)));
          const bonusMods = state.play === "firaxis"
            ? board.rows.filter((r) => r.kind === "mod" && r.cheat > 0 && columns.some((key) => rated(r, key)))
            : [];
          const hasRhai = bonusMods.some((r) => /rhai/i.test(r.player || r.name || ""));
          showCheatBtn.title = state.play === "self"
            ? bonusAgents
              ? "Include King\u2013Deity CIVVIS strategies and Firaxis stand-ins alongside no-cheat CIVVIS rows in the table"
              : "Include King\u2013Deity Firaxis stand-ins alongside no-cheat CIVVIS rows in the table"
            : hasRhai
              ? "Include King\u2013Deity Firaxis AI and bonus-adding AI mods like RomanHoliday\u2019s AI Rework (RHAI) alongside no-cheat CIVVIS rows in the table"
              : "Include King\u2013Deity Firaxis AI and bonus-adding AI mods alongside no-cheat CIVVIS rows in the table";
          showCheatBtn.textContent = state.play === "self"
            ? bonusAgents
              ? "Compare with King–Deity CIVVIS & Firaxis stand-ins (★+) →"
              : "Compare with King–Deity Firaxis stand-ins (★+) →"
            : hasRhai
              ? "Compare with King–Deity Firaxis AI & RHAI (★+) →"
              : bonusMods.length
                ? "Compare with King–Deity Firaxis AI & AI mods (★+) →"
                : "Compare with King–Deity Firaxis AI (★+) →";
        }
      }
      block.querySelector("[data-fair-key]").replaceChildren(...marks(listed).map(([mark, words]) => {
        const item = make("li", "");
        item.append(make("b", "", mark), " " + words);
        return item;
      }));
    };
    const showCheatBtn = block.querySelector("[data-fair-show-cheat]");
    if (showCheatBtn) {
      showCheatBtn.addEventListener("click", () => {
        const cheatBox = block.querySelector('[data-fair-check="cheat"]');
        listCheating();
        draw();
        if (cheatBox) cheatBox.focus();
      });
    }
    const showFairBtn = block.querySelector("[data-fair-show-fair]");
    if (showFairBtn) {
      showFairBtn.addEventListener("click", () => {
        state.fair = true;
        const fairBox = block.querySelector('[data-fair-check="fair"]');
        draw();
        if (fairBox) fairBox.focus();
      });
    }
    for (const head of block.querySelectorAll("[data-fair-col]")) {
      head.querySelector("button").addEventListener("click", () => { state.sort = head.dataset.fairCol; draw(); });
    }
    // The switch: the same rows and columns, the other play's figures. A
    // column with nothing rated in that play gives the ranking to the first
    // one that has.
    for (const button of block.querySelectorAll("[data-fair-play]")) {
      button.addEventListener("click", () => {
        state.play = button.dataset.fairPlay;
        if (!board.rows.some((r) => rated(r, state.sort))) state.sort = opening(state.play) || state.sort;
        draw();
      });
    }
    for (const check of block.querySelectorAll("[data-fair-check]")) {
      check.addEventListener("change", () => { state[check.dataset.fairCheck] = check.checked; draw(); });
    }
    draw();
    block.hidden = false;
    section.hidden = false;
  })();
  // fair-elo: end
