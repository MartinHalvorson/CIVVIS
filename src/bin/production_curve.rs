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
//!                  [--until 125] [--victories science,culture,domination,score]
//!                  [--players 2]
//! production_curve --read rows.jsonl [--against jack]
//! ```
//!
//! `--read` prints each agent's mean at every mark, then its paired
//! difference from `--against` (the first agent by default) with the standard
//! error taken over tables, not seats: the seats of one table share a map and
//! a winner.
#![recursion_limit = "512"]
use civvis::ai::{run_game_observed, Ai, BasicAi};
use civvis::game::{Game, GameOptions, Item, VictoryConditions};
use civvis::parallel;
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
const MARKS: [u32; 12] = [10, 20, 27, 30, 33, 40, 50, 60, 70, 80, 90, 100];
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
            if spec.wonder {
                "wonder"
            } else if spec.district.is_some_and(|d| &*d == "industrial_zone") {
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
    let (mut tiles, mut districts, mut pop, mut worked) = (0.0, 0.0, 0i64, 0usize);
    let mut built: BTreeMap<String, usize> = BTreeMap::new();
    let mut improved: BTreeMap<String, usize> = BTreeMap::new();
    let (mut bare_hills, mut bare_woods) = (0usize, 0usize);
    let mut kinds: BTreeMap<String, (usize, f64, f64, usize)> = BTreeMap::new();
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
        for (name, _, _) in &split.districts {
            *built.entry(name.clone()).or_default() += 1;
        }
        for stage in ["workshop", "factory", "coal_power_plant", "oil_power_plant"] {
            if city.buildings.iter().any(|b| b == stage) {
                *built.entry(stage.to_string()).or_default() += 1;
            }
        }
        for (pos, y) in &split.tiles {
            let tile = &g.map.tiles[pos];
            let key = format!(
                "{}{}|{}|{}|{}",
                tile.terrain,
                if tile.hills { "_hills" } else { "" },
                tile.feature.map(|f| f.to_string()).unwrap_or_default(),
                tile.improvement.as_ref().map(|f| f.to_string()).unwrap_or_default(),
                tile.district.as_ref().map(|f| f.to_string()).unwrap_or_default(),
            );
            let row = kinds.entry(key).or_insert((0usize, 0.0f64, 0.0f64, 0usize));
            row.0 += 1;
            row.1 += y.production;
            row.2 += y.food;
            row.3 += usize::from(tile.resource.is_some());
            match &tile.improvement {
                Some(kind) => *improved.entry(kind.to_string()).or_default() += 1,
                None if tile.hills => bare_hills += 1,
                None if tile.feature.is_some_and(|f| f == "forest") => bare_woods += 1,
                None => {}
            }
        }
    }
    let mut own: BTreeMap<String, usize> = BTreeMap::new();
    for pos in cities.iter().flat_map(|cid| &g.cities[cid].owned_tiles) {
        let tile = &g.map.tiles[pos];
        let key = format!(
            "{}{}|{}|{}|{}",
            tile.terrain,
            if tile.hills { "_hills" } else { "" },
            tile.feature.map(|f| f.to_string()).unwrap_or_default(),
            tile.improvement.as_ref().map(|f| f.to_string()).unwrap_or_default(),
            tile.district.as_ref().map(|f| f.to_string()).unwrap_or_default(),
        );
        *own.entry(key).or_default() += 1;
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
    let known_land = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            !tile.terrain.as_str().contains("mountain")
                && !["coast", "ocean", "lake"].contains(&tile.terrain.as_str())
                && player.explored.contains(pos)
        })
        .count();
    // Room for more cities in the land this seat knows, within ten tiles of its own.
    let known_cities: Vec<civvis::Pos> = g
        .cities
        .values()
        .filter(|c| c.owner == pid || player.explored.contains(&c.pos))
        .map(|c| c.pos)
        .collect();
    let mut free: Vec<(i32, civvis::Pos)> = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            player.explored.contains(pos)
                && !tile.terrain.as_str().contains("mountain")
                && !["coast", "ocean", "lake"].contains(&tile.terrain.as_str())
                && tile.owner_city.is_none_or(|cid| g.cities[&cid].owner == pid)
                && known_cities.iter().all(|c| g.wdist(*c, **pos) >= 4)
        })
        .filter_map(|(pos, _)| {
            let near = cities.iter().map(|cid| g.wdist(g.cities[cid].pos, *pos)).min()?;
            (near <= 10).then_some((near, *pos))
        })
        .collect();
    free.sort();
    let mut room: Vec<civvis::Pos> = Vec::new();
    for (_, pos) in &free {
        if room.iter().all(|c| g.wdist(*c, *pos) >= 4) {
            room.push(*pos);
        }
    }
    let room = [free.len(), room.len(), known_cities.len() - cities.len()];
    let mut standing = BTreeMap::<String, u32>::new();
    for uid in g.player_unit_ids(pid) {
        *standing.entry(g.units[&uid].kind.to_string()).or_default() += 1;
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
        "kinds": kinds,
        "owned": own,
        "friends": player.friends_until.iter().filter(|(_, until)| **until > g.turn).count(),
        "allies": player.alliances.values().filter(|a| a.ends > g.turn).count(),
        "at_war": g.players.iter().filter(|o| o.is_major() && o.alive && o.id != pid && g.is_at_war(pid, o.id)).count(),
        "met": g.players.iter().filter(|o| o.is_major() && o.alive && o.id != pid && g.has_met(pid, o.id)).count(),
        "known_land": known_land,
        "standing": standing,
        "room": room,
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

/// What every table of a run shares.
struct Tables {
    agents: Vec<String>,
    players: usize,
    turns: u32,
    until: u32,
    victories: VictoryConditions,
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
    setup.difficulty = std::env::var("PC_DIFF").unwrap_or("prince".to_string());
    setup.barbarian_difficulty = "deity".to_string();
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
    // `PC_WHY=<folder>`: each seat's reasons, in the live program's own lines.
    let why = std::env::var("PC_WHY").ok();
    let journal = civvis::reasoning::Journal::recording();
    if why.is_some() {
        for ai in fleet.iter_mut().take(players) {
            ai.attach_journal(journal.handle());
        }
    }
    let mut cursor = 0;
    let mut ledgers: Vec<Ledger> = (0..players).map(|_| Ledger::default()).collect();
    // Settlers: first turn, last turn, turns stood still, last tile.
    let mut walkers: Vec<BTreeMap<u32, (u32, u32, u32, civvis::Pos)>> = vec![BTreeMap::new(); players];
    let mut founded: Vec<BTreeMap<u32, (u32, civvis::Pos)>> = vec![BTreeMap::new(); players];
    let mut crews: Vec<Crew> = (0..players).map(|_| Crew::default()).collect();
    let mut marks: Vec<Vec<Value>> = vec![Vec::new(); players];
    let mut learned: Vec<BTreeMap<&str, u32>> = vec![BTreeMap::new(); players];
    run_game_observed(&mut game, &mut fleet, |g| {
        if let Some(folder) = &why {
            let delta = journal.since(cursor);
            cursor = delta.cursor;
            for thought in &delta.thoughts {
                if thought.player >= players || ![21, 24, 27, 30, 33].contains(&thought.turn) {
                    continue;
                }
                let path = format!("{folder}/{seed}-{}-{}--explain.txt", thought.player, thought.turn);
                let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("the reasons folder");
                writeln!(file, "[why] t{} {:?}/{:?} {} | {}", thought.turn, thought.topic, thought.level, thought.headline, thought.detail).expect("a line");
            }
        }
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
            for uid in g.player_unit_ids(pid) {
                if g.units[&uid].kind != "settler" {
                    continue;
                }
                let pos = g.units[&uid].pos;
                let row = walkers[pid].entry(uid).or_insert((g.turn, g.turn, 0, pos));
                if row.1 != g.turn {
                    row.2 += u32::from(row.3 == pos);
                }
                (row.1, row.3) = (g.turn, pos);
            }
            for cid in g.player_city_ids(pid) {
                founded[pid].entry(cid).or_insert((g.turn, g.cities[&cid].pos));
            }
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
                "settlers": walkers[pid].values().map(|w| json!([w.0, w.1, w.2, w.3])).collect::<Vec<_>>(),
                "founded": founded[pid].values().map(|f| json!([f.0, f.1])).collect::<Vec<_>>(),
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
    let agents: Vec<String> = text(&args, "--agents")
        .unwrap_or_else(|| "jack".to_string())
        .split(',')
        .map(|name| match strategies::build_named(name) {
            Ok((_, written)) => written,
            Err(why) => {
                eprintln!("{name}: {why}");
                std::process::exit(2);
            }
        })
        .collect();
    let games = number(&args, "--games", 12) as usize;
    let seed = number(&args, "--start-seed", 1);
    let victories = text(&args, "--victories").map_or_else(VictoryConditions::default, |list| {
        VictoryConditions::parse(&list).unwrap_or_else(|why| {
            eprintln!("--victories: {why}");
            std::process::exit(2);
        })
    });
    let tables = Tables {
        agents,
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
        let rows = play(&tables, map, index);
        let mut file = file.lock().expect("no table panicked");
        for row in rows {
            writeln!(file, "{row}").expect("the row is written");
        }
    });
}
