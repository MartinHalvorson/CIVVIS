//! EXPERIMENT ONLY (this branch): the final war, played by two doctrines at
//! one table. Stands in `clock_export`'s place because the hosted games
//! workflow plays that program; the final commit restores the real one.
//!
//! Every major is dealt a set of doctrine levers (`--levers N` of them, by
//! coin); seeds come in pairs on one world, the second with every lever
//! flipped. The site's stock table plays to its first result, then to its
//! last civilization, for up to `--after` turns.
use civvis::ai::{AdvancedAi, Ai, BasicAi};
use civvis::game::{Action, Game, GameOptions, PlayOnMode};
use civvis::rng::Rng;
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flags = [
        "--games",
        "--jobs",
        "--start-seed",
        "--levers",
        "--after",
        "--every",
        "--turn-limit",
        "--players",
        "--force",
        "--journal",
        "--master",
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
    let levers: u32 = number(&args, "--levers", "0");
    let after: u32 = number(&args, "--after", "300");
    let every: u32 = number(&args, "--every", "10");
    let players: usize = number(&args, "--players", "6");
    let turn_limit: u32 = number(&args, "--turn-limit", "0");
    // One mask for every seat instead of the coins; -1 deals the coins.
    let force: i64 = number(&args, "--force", "-1");
    // `--journal FILE`: every seat's decisions of the final war, one game.
    let journal_path = option(&args, "--journal", "");
    let speed = GameSpeed::Online;
    let output = Mutex::new(io::stdout());
    civvis::parallel::map(games, jobs, |index| {
        let seed = first_seed + index as u64;
        let world = seed / 2;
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
            size.default_city_states,
        );
        let mut game = Game::new_with(GameOptions {
            map_script: MapScript::Continents,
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
        // Half the table on for each lever, by a shuffle, then the pair's flip.
        let mut masks = vec![0u32; majors.len()];
        let mut rng = Rng::new(world.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xF17A_1CA5);
        for lever in 0..levers {
            let mut order: Vec<usize> = (0..majors.len()).collect();
            for last in (1..order.len()).rev() {
                order.swap(last, rng.below(last + 1));
            }
            for seat in order.iter().take(majors.len() / 2) {
                masks[*seat] |= 1 << lever;
            }
        }
        if seed % 2 == 1 {
            for mask in &mut masks {
                *mask ^= (1u32 << levers) - 1;
            }
        }
        if force >= 0 {
            masks.iter_mut().for_each(|mask| *mask = force as u32);
        }
        // `--master 1`: lever 0 is the whole doctrine, off is the one of before.
        if number::<u32>(&args, "--master", "0") == 1 && force < 0 {
            masks
                .iter_mut()
                .for_each(|mask| *mask = if *mask & 1 == 1 { 1 } else { 128 });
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
                    if (game.turn - from) % every == 0 {
                        trace.push(json!({
                            "t": game.turn - from,
                            "s": majors.iter().map(|pid| seat_row(&game, *pid)).collect::<Vec<_>>(),
                        }));
                    }
                    if game.turn - from >= after {
                        break;
                    }
                }
            }
            let pid = game.current;
            let seat = majors.iter().position(|major| *major == pid);
            AdvancedAi::set_final_war_levers(seat.map_or(0, |seat| masks[seat]));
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
        let row = json!({
            "seed": seed, "world": world, "masks": masks, "agents": agents,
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
            "seed {seed} first {:?} end {} winner {:?} in {:.1}s ({:.1}s of war)",
            pressed,
            game.turn,
            game.winner,
            started.elapsed().as_secs_f64(),
            war_seconds
        );
    });
}
