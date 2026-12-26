//! EXPERIMENT ONLY (this branch): the final war until every city is one
//! side's. Stands in `clock_export`'s place because the hosted games workflow
//! plays that program; the final commit restores the real one.
use civvis::ai::{Ai, BasicAi};
use civvis::game::{Action, Game, GameOptions, PlayOnMode};
use civvis::setup::{GameSpeed, MapPoles, MapScript, MapSize, MapTopology};
use serde_json::{json, Value};
use std::io::{self, Write};
use std::sync::Mutex;

fn option(args: &[String], flag: &str, default: &str) -> String {
    args.iter()
        .position(|arg| arg == flag)
        .map(|index| args.get(index + 1).expect("option needs a value").clone())
        .unwrap_or_else(|| default.to_string())
}

fn number<T: std::str::FromStr>(args: &[String], flag: &str, default: &str) -> T {
    option(args, flag, default)
        .parse()
        .unwrap_or_else(|_| panic!("invalid {flag}"))
}

fn seat_row(g: &Game, pid: usize) -> Value {
    let p = &g.players[pid];
    if !p.alive {
        return Value::Null;
    }
    let cities = g.player_city_ids(pid);
    let mut prod = 0.0;
    let mut sci = 0.0;
    let mut pop = 0;
    for cid in &cities {
        let y = g.city_yields(*cid);
        prod += y.production;
        sci += y.science;
        pop += g.cities[cid].pop;
    }
    let mut land = 0;
    let mut air = 0;
    let mut bombers = 0;
    let mut subs = 0;
    let mut gdr = 0;
    let mut sea = 0;
    for uid in g.player_unit_ids(pid) {
        let u = &g.units[&uid];
        let spec = &g.rules.units[u.kind];
        if spec.class != "military" {
            continue;
        }
        match spec.domain.as_deref() {
            Some("air") => {
                air += 1;
                bombers += i32::from(spec.wmd_capable);
            }
            Some("sea") => {
                sea += 1;
                subs += i32::from(spec.wmd_capable);
            }
            _ => {
                land += 1;
                gdr += i32::from(u.kind == "giant_death_robot");
            }
        }
    }
    let silos = cities
        .iter()
        .flat_map(|cid| g.cities[cid].owned_tiles.iter())
        .filter(|pos| {
            g.map
                .get(**pos)
                .is_some_and(|t| t.improvement.as_deref() == Some("missile_silo") && !t.pillaged)
        })
        .count();
    let ruined = cities
        .iter()
        .filter(|cid| g.cities[cid].center_pillaged)
        .count();
    let count = |key: &str| p.counters.get(key).copied().unwrap_or(0);
    let has = |t: &str| i32::from(p.techs.iter().any(|x| x.as_str() == t));
    json!([
        cities.len(),
        pop,
        prod.round() as i64,
        sci.round() as i64,
        p.gold.round() as i64,
        (p.gold_per_turn * 10.0).round() / 10.0,
        land,
        sea,
        air,
        bombers,
        subs,
        gdr,
        silos,
        count("project_effect:nuclear_devices"),
        count("project_effect:thermonuclear_devices"),
        count("wmd_strikes"),
        g.strategic_stockpile(pid, civvis::name!("uranium")).round() as i64,
        (g.strategic_resource_rate(pid, "uranium") * 10.0).round() / 10.0,
        g.strategic_stockpile(pid, civvis::name!("oil")).round() as i64,
        g.strategic_stockpile(pid, civvis::name!("aluminum"))
            .round() as i64,
        i32::from(
            p.science_projects
                .iter()
                .any(|x| x.as_str() == "manhattan_project")
        ),
        i32::from(
            p.science_projects
                .iter()
                .any(|x| x.as_str() == "operation_ivy")
        ),
        has("nuclear_fission"),
        has("telecommunications"),
        has("nuclear_fusion"),
        has("robotics"),
        has("advanced_flight"),
        p.techs.len(),
        ruined
    ])
}

/// Cities of city-states, and of the Free Cities.
fn others(g: &Game) -> (usize, usize) {
    let of = |free: bool| {
        g.cities
            .values()
            .filter(|city| {
                let owner = &g.players[city.owner];
                owner.is_minor && owner.is_free_city == free
            })
            .count()
    };
    (of(false), of(true))
}

fn inspect(g: &Game) {
    for p in g.players.iter().filter(|p| p.alive && p.is_major()) {
        let (mut gross, mut dist, mut bld, mut prod, mut hubs, mut harbors, mut camps, mut hubprod, mut unhappy) = (0.0, 0.0, 0.0, 0.0, 0, 0, 0, 0.0, 0);
        let mut by: std::collections::BTreeMap<String, (i32, f64)> = Default::default();
        for cid in g.player_city_ids(p.id) {
            let c = &g.cities[&cid];
            let y = g.city_yields(cid);
            gross += y.gold;
            prod += y.production;
            for b in c.buildings.iter() {
                let m = g.rules.buildings[*b].maintenance;
                bld += m;
                let e = by.entry(b.as_str().to_string()).or_default();
                e.0 += 1;
                e.1 += m;
            }
            for (d, _at) in c.districts.iter() {
                dist += g.rules.districts[*d].maintenance;
                if d.as_str() == "commercial_hub" { hubs += 1; hubprod += y.production; }
                if d.as_str() == "harbor" { harbors += 1; }
                if d.as_str() == "encampment" { camps += 1; }
            }
            if g.city_amenity_surplus(c) < 0 { unhappy += 1; }
        }
        let units: f64 = g.player_unit_ids(p.id).iter().map(|u| g.rules.units[g.units[u].kind].maintenance).sum();
        let mut kinds: std::collections::BTreeMap<&str, usize> = Default::default();
        for u in g.player_unit_ids(p.id) { *kinds.entry(g.units[&u].kind.as_str()).or_default() += 1; }
        let mut queues: std::collections::BTreeMap<String, usize> = Default::default();
        for cid in g.player_city_ids(p.id) { *queues.entry(format!("{:?}", g.cities[&cid].queue.first())).or_default() += 1; }
        eprintln!("== t{} p{} gold {:.0} gpt {:.1} gross {gross:.0} prod {prod:.0} districts {dist:.0} buildings {bld:.0} units {units:.0} {kinds:?} hubs {hubs} hubprod {hubprod:.0} harbors {harbors} camps {camps} unhappy {unhappy}", g.turn, p.id, p.gold, p.gold_per_turn);
        let mut dmg = std::collections::BTreeMap::<String, (usize, usize)>::new();
        let mut gold: Vec<(i64, i64, i64, String)> = Vec::new();
        for cid in g.player_city_ids(p.id) {
            let c = &g.cities[&cid];
            gold.push((g.city_yields(cid).gold.round() as i64, c.pop as i64, g.city_amenity_surplus(c), c.name.clone()));
            for (d, at) in c.districts.iter() {
                let e = dmg.entry(d.as_str().to_string()).or_default();
                e.0 += 1;
                if g.map.tiles[at].pillaged { e.1 += 1; }
            }
            for b in c.pillaged_buildings.iter() { dmg.entry(format!("b:{}", b.as_str())).or_default().1 += 1; }
        }
        gold.sort();
        eprintln!("   GOLD {gold:?}");
        eprintln!("   DMG {dmg:?}");
        eprintln!("   gov {:?} policies {:?}", p.government, p.policies);
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
        eprintln!("   {:?}", &by[..by.len().min(25)]);
        eprintln!("   {queues:?}");
    }
    for city in g.cities.values().filter(|c| g.players[c.owner].is_minor) {
        eprintln!("== t{} {} hp {} wall {} strength {} suzerain {:?}", g.turn, city.name, city.hp, city.wall_hp, g.city_strength(city.id), g.suzerain_of(city.owner));
        for pos in g.wdisk(city.pos, 3) {
            let Some(t) = g.map.get(pos) else { continue };
            if g.wdist(pos, city.pos) <= 2 {
                for near in g.nbrs(pos) {
                    let inner = g.wdist(near, city.pos) == 1 && g.rules.is_passable(&g.map.tiles[&near]);
                    if inner && g.rules.is_passable(t) {
                        eprintln!("      edge {pos:?} -> {near:?} dir {:?} back {:?} cliff {} ", g.map.direction_to(pos, near), g.map.direction_to(near, pos), g.map.has_cliff_edge(pos, near));
                        for id in g.unit_ids_at(pos) {
                            let u = &g.units[id];
                            let mut c = g.clone();
                            c.current = u.owner;
                            { let m = c.units.get_mut(id).unwrap(); m.moves_left = 4.0; m.attacks_left = 1; }
                            eprintln!("        #{id} {} can_move {} apply {:?}", u.kind.as_str(), c.can_move(*id, near), c.apply(u.owner, &Action::Move { unit: *id, to: near }));
                        }
                    }
                }
            }
            let units: Vec<String> = g.unit_ids_at(pos).iter().map(|id| { let u = &g.units[id]; format!("{}#{}/p{}/hp{}/m{}", u.kind.as_str(), id, u.owner, u.hp, u.moves_left) }).collect();
            eprintln!("  gap {} {:?} {} hills {} {:?} improvement {:?} district {:?} cliffs {:?} fallout_until {} {:?}", g.wdist(pos, city.pos), pos, t.terrain.as_str(), t.hills, t.feature.map(|f| f.as_str()), t.improvement.map(|f| f.as_str()), t.district.map(|f| f.as_str()), t.cliff_edges, t.fallout_until, units);
            for id in g.unit_ids_at(pos) {
                let u = &g.units[id];
                if g.players[u.owner].is_minor || g.wdist(pos, city.pos) > 1 { continue; }
                let mut c = g.clone();
                c.current = u.owner;
                { let m = c.units.get_mut(id).unwrap(); m.moves_left = 4.0; m.attacks_left = 1; }
                let r = c.apply(u.owner, &Action::Attack { unit: *id, target: city.pos });
                eprintln!("      #{} attack -> {:?} strengths {:?} city now p{} hp {}", id, r, g.city_melee_exchange_strengths(*id, city.id), c.cities[&city.id].owner, c.cities[&city.id].hp);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flags = [
        "--games",
        "--jobs",
        "--start-seed",
        "--cs",
        "--city-states",
        "--map",
        "--after",
        "--every",
        "--turn-limit",
        "--players",
        "--journal",
    ];
    let (pairs, remainder) = args[1..].as_chunks::<2>();
    assert!(remainder.is_empty(), "every option needs a value");
    for pair in pairs {
        assert!(
            flags.contains(&pair[0].as_str()),
            "unknown option {}",
            pair[0]
        );
    }
    let games: usize = number(&args, "--games", "8");
    let jobs: usize = number(&args, "--jobs", "1");
    let first_seed: u64 = number(&args, "--start-seed", "1000");
    let cs = option(&args, "--cs", "last");
    // Before any thread starts.
    unsafe { std::env::set_var("LAST_CIV_CS", &cs) };
    let city_states: i64 = number(&args, "--city-states", "-1");
    let after: u32 = number(&args, "--after", "300");
    let map = MapScript::from_id(&option(&args, "--map", "continents")).expect("unknown map");
    let every: u32 = number(&args, "--every", "10");
    let players: usize = number(&args, "--players", "6");
    let turn_limit: u32 = number(&args, "--turn-limit", "0");
    // `--journal FILE`: every seat's decisions of the final war, one game.
    let journal_path = option(&args, "--journal", "");
    let speed = GameSpeed::Online;
    let output = Mutex::new(io::stdout());
    civvis::parallel::map(games, jobs, |index| {
        let seed = first_seed + index as u64;
        let world = seed;
        let started = std::time::Instant::now();
        let size = MapSize::for_players(players);
        let topology = MapTopology::Planet;
        let (width, height) = size.dimensions(topology);
        let options = GameOptions::new(
            players,
            width,
            height,
            world,
            if turn_limit > 0 {
                turn_limit
            } else {
                speed.turn_limit()
            },
            if city_states >= 0 {
                city_states as usize
            } else {
                size.default_city_states
            },
        );
        let mut game = Game::new_with(GameOptions {
            map_script: map,
            map_topology: topology,
            map_poles: MapPoles::Poles,
            difficulty: "prince".to_string(),
            speed: speed.id().to_string(),
            randomize_civs: true,
            ..options
        });
        let mut ais: Vec<Box<dyn Ai + Send>> = game
            .players
            .iter()
            .map(|_| -> Box<dyn Ai + Send> { Box::new(BasicAi::new()) })
            .collect();
        let majors: Vec<usize> = game
            .players
            .iter()
            .filter(|p| p.is_major())
            .map(|p| p.id)
            .collect();
        let table = civvis::strategies::table(majors.len(), game.seed);
        let mut agents = Vec::new();
        for (seat, row) in majors.iter().zip(table) {
            ais[*seat] = row.build();
            agents.push(row.id);
        }
        game.set_fog_memory(ais.iter().any(|ai| ai.uses_player_observation()));
        game.set_war_ledger(false);
        let journal = (!journal_path.is_empty()).then(civvis::reasoning::Journal::recording);
        let mut cursor = 0;
        let mut said = String::new();
        let mut pressed: Option<u32> = None;
        let mut first = Value::Null;
        let mut trace: Vec<Value> = Vec::new();
        let mut seen_turn = None;
        let mut out_on: Vec<Option<u32>> = vec![None; majors.len()];
        let mut at_peace = 0u32;
        let mut rivals_out: Option<(u32, usize, usize)> = None;
        let mut fell: Vec<Value> = Vec::new();
        let mut closed_wars = 0usize;
        let mut war_seconds = 0.0;
        let mut press_clock = started;
        loop {
            if game.is_finished() || (pressed.is_none() && game.turn > game.max_turns) {
                if pressed.is_some() || game.winner.is_none() {
                    break;
                }
                first =
                    json!({"winner": game.winner, "victory": game.victory_type, "turn": game.turn});
                pressed = Some(game.turn);
                press_clock = std::time::Instant::now();
                if !game.play_on(PlayOnMode::LastCivStanding) || game.is_finished() {
                    break;
                }
                game.set_war_ledger(true);
                if let Some(journal) = &journal {
                    for pid in &majors {
                        ais[*pid].attach_journal(journal.handle());
                    }
                }
            }
            if let Some(from) = pressed {
                if seen_turn != Some(game.turn) {
                    seen_turn = Some(game.turn);
                    for (index, pid) in majors.iter().enumerate() {
                        if !game.players[*pid].alive && out_on[index].is_none() {
                            out_on[index] = Some(game.turn - from);
                        }
                        for other in &majors[index + 1..] {
                            if game.players[*pid].alive
                                && game.players[*other].alive
                                && !game.is_at_war(*pid, *other)
                            {
                                at_peace += 1;
                            }
                        }
                    }
                    let (minor, free) = others(&game);
                    if rivals_out.is_none()
                        && majors.iter().filter(|p| game.players[**p].alive).count() <= 1
                    {
                        rivals_out = Some((game.turn - from, minor, free));
                    }
                    if (game.turn - from) % every == 0 {
                        fell.push(json!([game.turn - from, minor, free]));
                        trace.push(json!({
                            "t": game.turn - from,
                            "s": majors.iter().map(|pid| seat_row(&game, *pid)).collect::<Vec<_>>(),
                        }));
                    }
                    if std::env::var("INSPECT")
                        .ok()
                        .and_then(|t| t.parse::<u32>().ok())
                        .is_some_and(|t| (t..t + 3).contains(&(game.turn - from)))
                    {
                        inspect(&game);
                    }
                    if game.turn - from >= after {
                        break;
                    }
                }
            }
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            if !game.is_finished() && game.current == pid {
                game.apply(pid, &Action::EndTurn).expect("end turn");
            }
            if let Some(journal) = &journal {
                use std::fmt::Write as _;
                let window = journal.since(cursor);
                for thought in &window.thoughts {
                    let _ = writeln!(
                        said,
                        "t{} p{} {:?} {:?} {} | {}",
                        thought.turn,
                        thought.player,
                        thought.topic,
                        thought.level,
                        thought.headline,
                        thought.detail
                    );
                }
                cursor = window.cursor;
            }
        }
        if !journal_path.is_empty() {
            std::fs::write(&journal_path, &said).expect("journal");
        }
        if pressed.is_some() {
            war_seconds = press_clock.elapsed().as_secs_f64();
            closed_wars = game
                .chronicle
                .concluded_wars
                .iter()
                .filter(|war| {
                    war.ended.is_some_and(|turn| turn > pressed.unwrap())
                        && !war.peace_terms.is_empty()
                })
                .count();
        }
        let holders: Vec<i64> = {
            let mut held = vec![0; majors.len()];
            for city in game.cities.values() {
                if let Some(at) = majors.iter().position(|m| *m == city.owner) {
                    held[at] += 1;
                }
            }
            held
        };
        let left: Vec<Value> = game
            .cities
            .values()
            .filter(|city| {
                Some(city.owner) != majors.iter().copied().find(|p| game.players[*p].alive)
            })
            .take(12)
            .map(|city| {
                let owner = &game.players[city.owner];
                json!([
                    city.name.as_str(),
                    owner.civ.as_str(),
                    owner.is_minor,
                    city.pop,
                    city.wall_hp,
                    city.hp,
                    city.pos
                ])
            })
            .collect();
        let row = json!({
            "seed": seed, "world": world, "cs": cs, "rivals_out": rivals_out, "others": fell, "left": left, "agents": agents,
            "civs": majors.iter().map(|pid| game.players[*pid].civ.clone()).collect::<Vec<_>>(),
            "first": first, "pressed": pressed, "end": game.turn,
            "winner": game.winner, "victory": game.victory_type, "out_on": out_on,
            "cities": holders, "at_peace": at_peace, "closed_wars": closed_wars,
            "strikes": majors.iter().map(|pid| game.players[*pid].counters.get("wmd_strikes").copied().unwrap_or(0)).collect::<Vec<_>>(),
            "seconds": started.elapsed().as_secs_f64(), "war_seconds": war_seconds,
            "trace": trace,
        });
        let mut writer = output.lock().expect("stdout lock");
        serde_json::to_writer(&mut *writer, &row).expect("write game");
        writeln!(writer).expect("write newline");
        writer.flush().expect("flush game");
        eprintln!(
            "seed {seed} first {:?} rivals out {:?} end {} winner {:?} in {:.1}s ({:.1}s of war)",
            pressed,
            rivals_out,
            game.turn,
            game.winner,
            started.elapsed().as_secs_f64(),
            war_seconds
        );
    });
}
