//! Production curves: named agents at the same tables, read on their economy.
//!
//! A rating says who wins; this says who builds. Each table seats the agents
//! `--agents` names (roster ids, or a row with genes on top as
//! `strategies::build_named` writes them, `jack+some-gene!another`), dealt in
//! turn round the seats so every agent sits in every chair equally often and
//! meets the others on the same maps. The board is the rating's own
//! `continents6` setup: six majors on the size's own Continents map, Online
//! speed to turn 250, Prince, Deity Barbarians, every agent planning through
//! fog.
//!
//! Each map is played once for every agent named, the agents moving one chair
//! on each time, so every chair of a map is played by every agent: the pairs
//! `--read` compares share the map, the civilization and the start. `--games`
//! counts games, not maps. `--until TURN` closes a table there, on the full
//! game's clock, for a question that only the opening answers. `--victories`
//! names the ways to win that stay open, every one by default. `--players 2`
//! plays duels, on the rating's Pangaea.
//!
//! One JSON row per major seat. `marks` samples the seat at each
//! [`MARKS`] turn: Production a turn and the total so far, what the worked
//! tiles, the districts and the rest pay of it, what the Production went into
//! by kind of build, and the science, culture, population and score beside it,
//! because Production that costs the rest of the economy is not a gain.
//!
//! ```text
//! production_curve --agents jack,foundry --games 60 --jobs 6 --start-seed 1 --out rows.jsonl
//!                  [--field prince|deity-no-diplo] [--until 100]
//!                  [--victories science,culture,domination,score] [--players 2]
//! production_curve --agents live-religion,live-science --field deity-no-diplo
//!                  --games 48 --until 100 --jobs 6 --out deity_t100.jsonl
//! production_curve --read rows.jsonl [--against jack]
//! ```
//!
//! `--read` prints each agent's mean at every mark, then its paired
//! difference from `--against` (the first agent by default) with the standard
//! error taken over tables, not seats: the seats of one table share a map and
//! a winner.
use civvis::ai::{run_game_observed, run_game_until, AdvancedAi, Ai, BasicAi, VictoryTarget};
use civvis::game::{Game, GameOptions, Item, VictoryConditions};
use civvis::host_tactics::{HostTactics, HostTacticsSeat, FIRAXIS_RATES};
use civvis::parallel;
use civvis::rival_war_pace::{Pace, PacedSeat};
use civvis::setup::{MapScript, MapSize};
use civvis::strategies;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

/// The technologies and civics whose first turn a row carries.
const STEPS: [&str; 17] = [
    "foreign_trade",
    "mining",
    "bronze_working",
    "writing",
    "currency",
    "construction",
    "apprenticeship",
    "education",
    "mass_production",
    "industrialization",
    "steam_power",
    "electricity",
    "craftsmanship",
    "early_empire",
    "political_philosophy",
    "feudalism",
    "exploration",
];

/// The turns a seat is sampled on. Online speed: turn 50 is Civilization VI's
/// Standard turn 100, and a peaceful win lands about turn 180.
const MARKS: [u32; 10] = [20, 35, 50, 65, 80, 100, 120, 140, 160, 180];
const TURNS: u32 = 250;

fn text(args: &[String], key: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == key)?;
    args.get(at + 1).cloned()
}

fn number(args: &[String], key: &str, default: u64) -> u64 {
    text(args, key).map_or(default, |value| {
        value.parse().unwrap_or_else(|_| {
            eprintln!("{key} wants a whole number, not {value:?}");
            std::process::exit(2);
        })
    })
}

/// What kind of build a queue's head is, for the spending columns.
fn kind(g: &Game, item: &Item) -> &'static str {
    match item {
        Item::Unit { unit } if unit == "settler" => "settler",
        Item::Unit { unit } if unit == "builder" => "builder",
        Item::Unit { unit } if unit == "trader" => "trader",
        Item::Unit { .. } | Item::Formation { .. } => "army",
        Item::Building { building } => {
            let spec = &g.rules.buildings[building];
            if spec.district.is_some_and(|d| &*d == "industrial_zone") {
                "industry"
            } else {
                "building"
            }
        }
        Item::District { district, .. } => {
            let row = &g.rules.districts[district];
            if district == "industrial_zone" || row.replaces.as_deref() == Some("industrial_zone") {
                "industry"
            } else {
                "district"
            }
        }
        Item::Wonder { .. } => "wonder",
        Item::Repair { .. } => "repair",
        Item::Project { .. } | Item::Product { .. } => "project",
    }
}

/// One seat's Production so far, and what it went into. A city's queue is
/// empty on the turn after a build lands, before its seat has picked again, so
/// that turn's Production waits in `unplaced` for the build that takes it.
#[derive(Default)]
struct Ledger {
    total: f64,
    spent: BTreeMap<&'static str, f64>,
    unplaced: BTreeMap<u32, f64>,
}

/// What a seat's Builders have done with their turns.
#[derive(Default)]
struct Crew {
    /// Each living Builder's tile and charges when last seen.
    seen: BTreeMap<u32, (civvis::Pos, i32)>,
    trained: u32,
    /// Gone with more than one charge in hand.
    lost: u32,
    worked: u32,
    walked: u32,
    stood: u32,
    /// Builder-turns stood still while a citizen worked a tile one could improve.
    stood_wanted: u32,
}

/// Tiles a citizen works bare that a Builder could improve today.
fn wanted(g: &Game, pid: usize) -> usize {
    g.player_city_ids(pid)
        .into_iter()
        .flat_map(|cid| g.city_yield_ledger(cid).tiles)
        .filter(|(pos, _)| {
            let tile = &g.map.tiles[pos];
            tile.district.is_none()
                && tile.improvement.is_none()
                && g.valid_improvements(pid, *pos)
                    .iter()
                    .any(|name| g.rules.improvements[name.as_str()].builder_buildable)
        })
        .count()
}

impl Crew {
    fn watch(&mut self, g: &Game, pid: usize) {
        let now: BTreeMap<u32, (civvis::Pos, i32)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "builder")
            .map(|uid| (uid, (g.units[&uid].pos, g.units[&uid].charges)))
            .collect();
        let mut still = 0;
        for (uid, (pos, charges)) in &self.seen {
            match now.get(uid) {
                Some((_, left)) if left < charges => self.worked += 1,
                Some((at, _)) if at != pos => self.walked += 1,
                Some(_) => still += 1,
                None if *charges <= 1 => self.worked += 1,
                None => self.lost += 1,
            }
        }
        self.trained += now
            .keys()
            .filter(|uid| !self.seen.contains_key(uid))
            .count() as u32;
        self.stood += still;
        if still > 0 && wanted(g, pid) > 0 {
            self.stood_wanted += still;
        }
        self.seen = now;
    }
}

fn sample(g: &Game, pid: usize, ledger: &Ledger, crew: &Crew) -> Value {
    let cities = g.player_city_ids(pid);
    let mut yields = g.player_yield_extras(pid);
    let (mut tiles, mut districts, mut specialists, mut buildings_base, mut pop, mut worked) =
        (0.0, 0.0, 0.0, 0.0, 0i64, 0usize);
    let mut built: BTreeMap<String, usize> = BTreeMap::new();
    let mut improved: BTreeMap<String, usize> = BTreeMap::new();
    let (mut bare_hills, mut bare_woods) = (0usize, 0usize);
    for cid in &cities {
        yields.add(g.city_yields(*cid));
        let city = &g.cities[cid];
        pop += i64::from(city.pop);
        let split = g.city_yield_ledger(*cid);
        tiles += split.center.production;
        tiles += split.tiles.iter().map(|(_, y)| y.production).sum::<f64>();
        worked += split.tiles.len();
        districts += split
            .districts
            .iter()
            .map(|(_, _, y)| y.production)
            .sum::<f64>();
        specialists += split
            .specialists
            .iter()
            .map(|(_, y)| y.production)
            .sum::<f64>();
        buildings_base += city
            .buildings
            .iter()
            .filter_map(|b| g.rules.buildings.get(b.as_str()))
            .map(|spec| spec.yields.production)
            .sum::<f64>();
        for (name, _, _) in &split.districts {
            *built.entry(name.clone()).or_default() += 1;
        }
        for stage in ["workshop", "factory", "coal_power_plant", "oil_power_plant"] {
            if city.buildings.iter().any(|b| b == stage) {
                *built.entry(stage.to_string()).or_default() += 1;
            }
        }
        for (pos, _) in &split.tiles {
            let tile = &g.map.tiles[pos];
            match &tile.improvement {
                Some(kind) => *improved.entry(kind.to_string()).or_default() += 1,
                None if tile.hills => bare_hills += 1,
                None if tile.feature.is_some_and(|f| f == "forest") => bare_woods += 1,
                None => {}
            }
        }
    }
    let player = &g.players[pid];
    let mut routes = civvis::rules::Yields::default();
    let mut domestic = 0usize;
    for route in g.routes.iter().filter(|route| route.owner == pid) {
        if g.cities.contains_key(&route.dest) {
            routes.add(g.trade_route_yields(pid, route.dest));
            domestic += usize::from(g.cities[&route.dest].owner == pid);
        }
    }
    let mut mood: BTreeMap<&str, usize> = BTreeMap::new();
    let mut housing_bound = 0usize;
    for cid in &cities {
        *mood.entry(g.city_happiness(&g.cities[cid])).or_default() += 1;
        housing_bound += usize::from(g.city_housing_headroom(&g.cities[cid]) < 2.0);
    }
    let cards: BTreeMap<String, usize> = player
        .policies
        .iter()
        .map(|card| (card.to_string(), 1))
        .collect();
    let mut rule: BTreeMap<String, usize> = BTreeMap::new();
    rule.insert(player.government.clone().unwrap_or("none".into()), 1);
    rule.insert(
        format!("pantheon {}", player.pantheon.as_deref().unwrap_or("none")),
        1,
    );
    for (governor, state) in player.governor_roster.iter() {
        rule.insert(format!("governor {governor}"), 1 + state.promotions.len());
    }
    json!({
        "turn": g.turn,
        "alive": player.alive,
        "cities": cities.len(),
        "pop": pop,
        "worked": worked,
        "production": yields.production,
        "production_total": ledger.total,
        "from_tiles": tiles,
        "from_districts": districts,
        "from_specialists": specialists,
        "from_buildings_base": buildings_base,
        "from_rest": yields.production - tiles - districts,
        "spent": ledger.spent,
        "food": yields.food,
        "science": yields.science,
        "culture": yields.culture,
        "gold": yields.gold,
        "faith": yields.faith,
        "techs": player.techs.len(),
        "civics": player.civics.len(),
        "score": g.score(pid),
        "routes": g.routes.iter().filter(|route| route.owner == pid).count(),
        "domestic_routes": domestic,
        "route_yields": routes,
        "treasury": player.gold,
        "mood": mood,
        "housing_bound": housing_bound,
        "cards": cards,
        "rule": rule,
        "built": built,
        "improved": improved,
        "improved_owned": cities.iter().flat_map(|cid| &g.cities[cid].owned_tiles)
            .filter(|pos| g.map.tiles[*pos].improvement.is_some()).count(),
        "wanted": wanted(g, pid),
        "crew": {"trained": crew.trained, "lost": crew.lost, "worked": crew.worked,
            "walked": crew.walked, "stood": crew.stood, "stood_wanted": crew.stood_wanted},
        "bare_hills": bare_hills,
        "bare_woods": bare_woods,
    })
}

/// The table's scripted seats, which close it at `until` so that a question
/// about the opening does not pay for the rest of the game.
struct Scripted {
    ai: BasicAi,
    until: u32,
}

impl Ai for Scripted {
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        if g.turn > self.until {
            g.winner = Some(pid);
            return;
        }
        self.ai.take_turn(g, pid);
    }
}

/// Which benchmark field each table plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    /// Six-seat Prince self-play (`continents6` or 2P Pangaea).
    Prince,
    /// Calibrated 6-seat Deity Continents with Diplomatic off (`deity-no-diplo`):
    /// one unhandicapped measured seat rotating across chairs vs five calibrated
    /// Firaxis Science rivals on real yields.
    DeityNoDiplo,
}

impl Field {
    fn parse(raw: Option<&str>) -> Result<Self, String> {
        match raw.unwrap_or("prince") {
            "prince" => Ok(Self::Prince),
            "deity-no-diplo" => Ok(Self::DeityNoDiplo),
            other => Err(format!(
                "unknown --field {other:?}; expected prince or deity-no-diplo"
            )),
        }
    }
}

fn parse_force_tags(text: &str) -> Vec<&str> {
    text.lines()
        .flat_map(|line| {
            line.split('#')
                .next()
                .unwrap_or_default()
                .split(|c: char| c == ',' || c.is_ascii_whitespace())
        })
        .filter(|tag| !tag.is_empty())
        .collect()
}

/// Build either a live deployment genome (`live`, `live-science`, `live-religion`,
/// `live-culture`, `live-diplomatic`, `live-domination`, with optional `+gene` /
/// `!gene` switches) or a named strategy from `strategies::build_named`.
fn parse_agent(spec: &str) -> Result<(Box<dyn Ai + Send>, String), String> {
    let sign = |c: char| c == '+' || c == '!';
    let cut = spec.find(sign).unwrap_or(spec.len());
    let head = spec[..cut].trim();
    let live_lane = match head {
        "live" => Some(("live", None, "")),
        "live-science" => Some((
            "live-science",
            Some(VictoryTarget::Science),
            include_str!("../../deploy/lane-force-on/science.txt"),
        )),
        "live-religion" | "live-religious" => Some((
            "live-religion",
            Some(VictoryTarget::Religion),
            include_str!("../../deploy/lane-force-on/religious.txt"),
        )),
        "live-culture" => Some((
            "live-culture",
            Some(VictoryTarget::Culture),
            include_str!("../../deploy/lane-force-on/culture.txt"),
        )),
        "live-diplomatic" => Some((
            "live-diplomatic",
            Some(VictoryTarget::Diplomacy),
            include_str!("../../deploy/lane-force-on/diplomatic.txt"),
        )),
        "live-domination" => Some((
            "live-domination",
            Some(VictoryTarget::Domination),
            include_str!("../../deploy/lane-force-on/domination.txt"),
        )),
        _ => None,
    };
    let Some((canonical_head, target, lane_text)) = live_lane else {
        return strategies::build_named(spec);
    };

    let mut ai = AdvancedAi::new();
    ai.enable_native_deployment();
    for tag in parse_force_tags(include_str!("../../deploy/live-force-on.txt")) {
        if let Some(gene) = civvis::ai::gene(tag) {
            (gene.enable)(&mut ai);
        }
    }
    for tag in parse_force_tags(lane_text) {
        if let Some(gene) = civvis::ai::gene(tag) {
            (gene.enable)(&mut ai);
        }
    }
    if let Some(target) = target {
        ai.retarget(target);
        ai.set_keeps_its_assignment();
    }
    ai.enable_tournament_ballots();

    let mut written = canonical_head.to_string();
    let mut rest = &spec[cut..];
    while let Some(on) = rest.chars().next().map(|c| c == '+') {
        let body = &rest[1..];
        let end = body.find(sign).unwrap_or(body.len());
        let tag = body[..end].trim();
        rest = &body[end..];
        if tag.is_empty() {
            continue;
        }
        let gene = civvis::ai::gene(tag).ok_or_else(|| format!("unknown gene {tag:?}"))?;
        if on {
            (gene.enable)(&mut ai);
            written.push('+');
        } else {
            (gene.disable)(&mut ai);
            written.push('!');
        }
        written.push_str(gene.tag);
    }
    Ok((Box::new(ai), written))
}

fn build_deity_no_diplo_rival(seed: u64, offset: usize) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_native_deployment();
    ai.retarget(VictoryTarget::Science);
    ai.enable_tournament_ballots();
    ai.set_rival_leaves_the_statue();
    ai.set_rival_votes_host_world_leader(seed);
    ai.set_rival_races_for_the_prophet(seed, offset);
    ai.set_rival_knows_the_drawn_tree();
    ai.set_rival_leaves_fertility_rites();
    ai.set_rival_guards_no_faith();
    ai.set_rival_scouts();
    ai.set_rival_city_pace(if offset == 0 { 2 } else { 0 });
    ai
}

struct BoxSeat(Box<dyn Ai + Send>);

impl Ai for BoxSeat {
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        self.0.take_turn(g, pid);
    }
    fn uses_player_observation(&self) -> bool {
        self.0.uses_player_observation()
    }
}

/// What every table of a run shares.
struct Tables {
    agents: Vec<String>,
    field: Field,
    players: usize,
    turns: u32,
    until: u32,
    victories: VictoryConditions,
}

fn play_deity_no_diplo(tables: &Tables, seed: u64, index: usize) -> Vec<Value> {
    let players = 6usize;
    let map_step = index / tables.agents.len();
    let measured = map_step % players;
    let agent_name = &tables.agents[index % tables.agents.len()];
    let size = MapSize::for_players(players);

    let mut setup = GameOptions::new(
        players,
        size.width,
        size.height,
        seed,
        tables.turns,
        size.default_city_states,
    );
    setup.speed = "online".to_string();
    setup.difficulty = "deity".to_string();
    setup.barbarian_difficulty = "deity".to_string();
    setup.fixed_barbarian_level = true;
    setup.map_script = MapScript::Continents;
    setup.victory_conditions = tables.victories;
    setup.handicap_exempt = BTreeSet::from([measured]);
    setup.ai_yield_rung = Some("emperor".to_string());
    setup.ai_space_project_cost_pct = Some(700);
    setup.ai_yield_curve = Some(Default::default());
    setup.ai_space_tech_floor = Some(57);
    setup.ai_leaves_the_statue = true;

    let mut game = Game::new_with(setup);
    game.congress_host_joiners = BTreeSet::from([measured]);

    let host = HostTactics {
        seed,
        victims: vec![measured],
        gate: true,
        rates: FIRAXIS_RATES,
    };
    let pace = Pace {
        pct: 100,
        walls_pct: None,
        seed,
        targets: vec![measured],
        opening: true,
        own_wars: false,
        live_army: false,
        moods: false,
        table: false,
        peace_rate: None,
    };

    let mut fleet: Vec<HostTacticsSeat<BoxSeat>> = game
        .players
        .iter()
        .map(|player| {
            if !player.is_major() {
                HostTacticsSeat::new(BoxSeat(Box::new(BasicAi::new())), None)
            } else if player.id == measured {
                let seat = parse_agent(agent_name)
                    .expect("checked before the first table")
                    .0;
                HostTacticsSeat::new(BoxSeat(seat), None)
            } else {
                let offset = (player.id + players - measured - 1) % players;
                let rival = build_deity_no_diplo_rival(seed, offset);
                let paced = PacedSeat::new(rival, Some(pace.clone()));
                HostTacticsSeat::new(BoxSeat(Box::new(paced)), Some(host.clone()))
            }
        })
        .collect();

    let mut ledger = Ledger::default();
    let mut crew = Crew::default();
    let mut marks: Vec<Value> = Vec::new();
    let mut learned: BTreeMap<&str, u32> = BTreeMap::new();
    let stop_at = (tables.until < u32::MAX).then_some(tables.until);
    run_game_until(&mut game, &mut fleet, stop_at, |g| {
        for cid in g.player_city_ids(measured) {
            let made = g.city_yields(cid).production;
            ledger.total += made;
            let waiting = ledger.unplaced.entry(cid).or_default();
            *waiting += made;
            if let Some(item) = g.cities[&cid].queue.first() {
                let made = std::mem::take(waiting);
                *ledger.spent.entry(kind(g, item)).or_default() += made;
            }
        }
        for step in STEPS {
            let known = g.players[measured].techs.iter().any(|name| name == step)
                || g.players[measured].civics.iter().any(|name| name == step);
            if known && !learned.contains_key(step) {
                learned.insert(step, g.turn);
            }
        }
        crew.watch(g, measured);
        if MARKS.contains(&g.turn) {
            marks.push(sample(g, measured, &ledger, &crew));
        }
    });
    let total: i64 = (0..players).map(|pid| game.score(pid).max(0)).sum();
    vec![json!({
        "seed": seed,
        "seat": measured,
        "field": "deity-no-diplo",
        "agent": agent_name,
        "civ": game.players[measured].civ,
        "won": game.winner == Some(measured),
        "victory": game.victory_type,
        "end_turn": game.turn,
        "alive": game.players[measured].alive,
        "score_share": game.score(measured).max(0) as f64 / total.max(1) as f64,
        "learned": learned,
        "marks": marks,
    })]
}

fn play(tables: &Tables, seed: u64, index: usize) -> Vec<Value> {
    let (agents, players, until) = (&tables.agents, tables.players, tables.until);
    let size = MapSize::for_players(players);
    let mut setup = GameOptions::new(
        players,
        size.width,
        size.height,
        seed,
        tables.turns,
        size.default_city_states,
    );
    setup.speed = "online".to_string();
    setup.difficulty = "prince".to_string();
    setup.barbarian_difficulty = "deity".to_string();
    setup.fixed_barbarian_level = true;
    // The rating's own maps: Pangaea for a duel, Continents for a full table.
    setup.map_script = if players == 2 {
        MapScript::Pangaea
    } else {
        MapScript::Continents
    };
    setup.victory_conditions = tables.victories;
    let mut game = Game::new_with(setup);
    let seats: Vec<&String> = (0..players)
        .map(|seat| &agents[(seat + index) % agents.len()])
        .collect();
    let mut fleet: Vec<Box<dyn Ai + Send>> = game
        .players
        .iter()
        .map(|player| -> Box<dyn Ai + Send> {
            if !player.is_major() {
                Box::new(Scripted {
                    ai: BasicAi::new(),
                    until,
                })
            } else {
                strategies::build_named(seats[player.id])
                    .expect("checked before the first table")
                    .0
            }
        })
        .collect();
    let mut ledgers: Vec<Ledger> = (0..players).map(|_| Ledger::default()).collect();
    let mut crews: Vec<Crew> = (0..players).map(|_| Crew::default()).collect();
    let mut marks: Vec<Vec<Value>> = vec![Vec::new(); players];
    let mut learned: Vec<BTreeMap<&str, u32>> = vec![BTreeMap::new(); players];
    run_game_observed(&mut game, &mut fleet, |g| {
        for pid in 0..players {
            for cid in g.player_city_ids(pid) {
                let made = g.city_yields(cid).production;
                ledgers[pid].total += made;
                let waiting = ledgers[pid].unplaced.entry(cid).or_default();
                *waiting += made;
                if let Some(item) = g.cities[&cid].queue.first() {
                    let made = std::mem::take(waiting);
                    *ledgers[pid].spent.entry(kind(g, item)).or_default() += made;
                }
            }
            for step in STEPS {
                let known = g.players[pid].techs.iter().any(|name| name == step)
                    || g.players[pid].civics.iter().any(|name| name == step);
                if known && !learned[pid].contains_key(step) {
                    learned[pid].insert(step, g.turn);
                }
            }
            crews[pid].watch(g, pid);
            if MARKS.contains(&g.turn) {
                marks[pid].push(sample(g, pid, &ledgers[pid], &crews[pid]));
            }
        }
    });
    let total: i64 = (0..players).map(|pid| game.score(pid).max(0)).sum();
    (0..players)
        .map(|pid| {
            json!({
                "seed": seed,
                "seat": pid,
                "agent": seats[pid],
                "civ": game.players[pid].civ,
                "won": game.winner == Some(pid),
                "victory": game.victory_type,
                "end_turn": game.turn,
                "alive": game.players[pid].alive,
                "score_share": game.score(pid).max(0) as f64 / total.max(1) as f64,
                "learned": learned[pid],
                "marks": marks[pid],
            })
        })
        .collect()
}

/// Mean and standard error of one number a table.
fn mean_se(values: &[f64]) -> (f64, f64) {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n.max(1.0);
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    (mean, (var / n.max(1.0)).sqrt())
}

/// Every number a mark carries, nested ones as `spent.settler`.
fn flat(mark: &Value) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for (key, value) in mark.as_object().into_iter().flatten() {
        if let Some(number) = value.as_f64() {
            out.insert(key.clone(), number);
        }
        for (inner, value) in value.as_object().into_iter().flatten() {
            if let Some(number) = value.as_f64() {
                out.insert(format!("{key}.{inner}"), number);
            }
        }
    }
    out
}

fn read(path: &str, against: Option<String>) {
    let body = std::fs::read_to_string(path).unwrap_or_else(|why| {
        eprintln!("{path}: {why}");
        std::process::exit(2);
    });
    let rows: Vec<Value> = body
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let mut agents: Vec<String> = Vec::new();
    for row in &rows {
        let name = row["agent"].as_str().unwrap_or_default().to_string();
        if !agents.contains(&name) {
            agents.push(name);
        }
    }
    agents.sort();
    let base = against.unwrap_or_else(|| agents[0].clone());
    // agent -> table -> (key -> (sum, seats)); a key is "<turn> <column>".
    type Cells = BTreeMap<String, (f64, f64)>;
    let mut cells: BTreeMap<&str, BTreeMap<u64, Cells>> = BTreeMap::new();
    let mut columns: BTreeSet<String> = BTreeSet::new();
    for row in &rows {
        let agent = row["agent"].as_str().unwrap_or_default();
        let table = cells
            .entry(agent)
            .or_default()
            .entry(row["seed"].as_u64().unwrap_or(0))
            .or_default();
        let mut add = |key: String, value: f64| {
            let cell = table.entry(key).or_insert((0.0, 0.0));
            cell.0 += value;
            cell.1 += 1.0;
        };
        add(
            "end won".into(),
            f64::from(u8::from(row["won"] == json!(true))),
        );
        add(
            "end alive".into(),
            f64::from(u8::from(row["alive"] == json!(true))),
        );
        add(
            "end score_share".into(),
            row["score_share"].as_f64().unwrap_or(0.0),
        );
        for mark in row["marks"].as_array().into_iter().flatten() {
            let turn = mark["turn"].as_u64().unwrap_or(0);
            for (column, value) in flat(mark) {
                if column != "turn" && column != "alive" {
                    columns.insert(column.clone());
                    add(format!("{turn} {column}"), value);
                }
            }
        }
    }
    let show = |key: &str| {
        for agent in &agents {
            let tables = &cells[agent.as_str()];
            // A column a seat never filled (no Factory yet) reads zero, so a
            // table's mean is over the seats that reached the mark.
            let turn = key.split(' ').next().unwrap_or("end");
            let marker = if turn == "end" {
                "end won".to_string()
            } else {
                format!("{turn} cities")
            };
            let value = |t: &Cells| -> Option<f64> {
                let seats = t.get(&marker)?.1;
                Some(t.get(key).map_or(0.0, |c| c.0) / seats)
            };
            let own: Vec<f64> = tables.values().filter_map(value).collect();
            let (mean, se) = mean_se(&own);
            let mut line = format!("  {agent:<44} {mean:>9.3} ±{se:<7.3}");
            if *agent != base {
                let paired: Vec<f64> = tables
                    .iter()
                    .filter_map(|(seed, t)| {
                        Some(value(t)? - value(cells[base.as_str()].get(seed)?)?)
                    })
                    .collect();
                let (d, se) = mean_se(&paired);
                let (b, _) = mean_se(
                    &cells[base.as_str()]
                        .values()
                        .filter_map(value)
                        .collect::<Vec<_>>(),
                );
                line += &format!(
                    "  diff {d:>+9.3} ±{se:<7.3} z {:>+6.1}  {:>+6.1}%",
                    d / se.max(1e-9),
                    100.0 * d / b.abs().max(1e-9)
                );
            }
            println!("{line}");
        }
    };
    println!(
        "{} rows, {} agents, against {base}",
        rows.len(),
        agents.len()
    );
    for key in ["end won", "end alive", "end score_share"] {
        println!("{key}");
        show(key);
    }
    let turns: Vec<u32> = match std::env::var("TURNS") {
        Ok(list) => list.split(',').filter_map(|t| t.parse().ok()).collect(),
        Err(_) => MARKS.to_vec(),
    };
    for turn in turns {
        for column in &columns {
            println!("turn {turn} {column}");
            show(&format!("{turn} {column}"));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(path) = text(&args, "--read") {
        return read(&path, text(&args, "--against"));
    }
    let field = Field::parse(text(&args, "--field").as_deref()).unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(2);
    });
    let agents: Vec<String> = text(&args, "--agents")
        .unwrap_or_else(|| match field {
            Field::Prince => "jack".to_string(),
            Field::DeityNoDiplo => "live-religion,live-science".to_string(),
        })
        .split(',')
        .map(|name| match parse_agent(name) {
            Ok((_, written)) => written,
            Err(why) => {
                eprintln!("{name}: {why}");
                std::process::exit(2);
            }
        })
        .collect();
    let games = number(&args, "--games", 12) as usize;
    let seed = number(&args, "--start-seed", 1);
    let default_victories = || match field {
        Field::Prince => VictoryConditions::default(),
        Field::DeityNoDiplo => {
            VictoryConditions::parse("domination,science,culture,religious,score")
                .expect("deity-no-diplo victories")
        }
    };
    let victories = text(&args, "--victories").map_or_else(default_victories, |list| {
        VictoryConditions::parse(&list).unwrap_or_else(|why| {
            eprintln!("--victories: {why}");
            std::process::exit(2);
        })
    });
    let tables = Tables {
        agents,
        field,
        players: number(&args, "--players", 6) as usize,
        turns: number(&args, "--turns", u64::from(TURNS)) as u32,
        until: number(&args, "--until", u64::from(u32::MAX)) as u32,
        victories,
    };
    let jobs = number(&args, "--jobs", parallel::default_jobs() as u64) as usize;
    let out = text(&args, "--out").unwrap_or_else(|| {
        eprintln!("--out PATH is where the rows go");
        std::process::exit(2);
    });
    let file = std::sync::Mutex::new(std::fs::File::create(&out).expect("--out opens"));
    parallel::map(games, jobs, |index| {
        let map = seed + (index / tables.agents.len()) as u64;
        let rows = match tables.field {
            Field::Prince => play(&tables, map, index),
            Field::DeityNoDiplo => play_deity_no_diplo(&tables, map, index),
        };
        let mut file = file.lock().expect("no table panicked");
        for row in rows {
            writeln!(file, "{row}").expect("the row is written");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{parse_agent, parse_force_tags, Field};

    #[test]
    fn field_parser_accepts_prince_and_deity_no_diplo() {
        assert_eq!(Field::parse(None).unwrap(), Field::Prince);
        assert_eq!(Field::parse(Some("prince")).unwrap(), Field::Prince);
        assert_eq!(
            Field::parse(Some("deity-no-diplo")).unwrap(),
            Field::DeityNoDiplo
        );
        assert!(Field::parse(Some("unknown")).is_err());
    }

    #[test]
    fn parse_force_tags_splits_commas_newlines_and_comments() {
        let parsed =
            parse_force_tags("tag-one, tag-two # note\ntag-three\n# full comment\ntag-four");
        assert_eq!(parsed, vec!["tag-one", "tag-two", "tag-three", "tag-four"]);
    }

    #[test]
    fn parse_agent_builds_live_lanes_switches_and_named_strategies() {
        let (_, sci) = parse_agent("live-science").expect("live-science");
        assert_eq!(sci, "live-science");

        let (_, rel) =
            parse_agent("live-religious!builder-before-the-army-2").expect("live-religion switch");
        assert_eq!(rel, "live-religion!builder-before-the-army-2");

        let (_, jack) = parse_agent("jack").expect("jack");
        assert_eq!(jack, "jack");

        assert!(parse_agent("live-science+not-a-real-gene-tag").is_err());
    }
}
