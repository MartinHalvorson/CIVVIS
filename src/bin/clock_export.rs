//! Play whole games and write what the victory clocks read on the way beside
//! how each game really ended, so the clocks can be fitted to the record.
//!
//! `cargo run --release --features developer-tools --bin clock_export --
//! --field site --games 500 --jobs 4 > clocks.jsonl`
//!
//! One line a game. `pulse` holds every major's cheap readings for every turn
//! (`AdvancedAi::victory_clock_pulse`), so a fit can read how fast each seat
//! has been growing; `samples` holds the parts of every road's clock every
//! `--every` turns (`AdvancedAi::victory_clock_probe`). The readings are taken
//! from the authoritative board at the start of the turn, which is the board
//! a watched table publishes its clocks from.
//!
//! `--time-clocks yes` also times, on every sampled turn, what publishing the
//! whole table's clocks costs beside the forecaster alone (each under one
//! query memo, as the server's state document prices them), and reports both
//! for the game on standard error.
//!
//! `--players`, `--speed`, `--map` and `--victories` (the victories left on,
//! by name and comma) play the site's table in another shape, to check a fit
//! on games it never saw. `--map-size` (a size's id), `--start-era` (an era's
//! number, the Ancient Era 0) and `--turn-limit` play it as a visitor's own
//! setup can: on another size of map than its majors are dealt, from a later
//! era, or to a turn limit that is not its speed's. `--mercy-rule` (the odds
//! that end it), `--required-victories` and `--teams` (how many, the seats
//! dealt round them in turn) play it under the setup's other rules; where a
//! winner needs more than one victory type, `banked_on` holds the turn each
//! seat finished each of its roads.
//!
//! Fields (`--field`):
//! - `site`: the world a first visit to civvis.ai opens on, six majors on a
//!   Small Continents planet, seated as the watched table seats them
//!   (`strategies::table`).
//! - `screen`: the gene screen's board (six majors, 74x46 Continents, nine
//!   city-states, barbarians at Deity), every seat an independent draw of the
//!   screenable genes around the deployment genome and a target from the
//!   screen's mix, and the screen's cycle of victory masks.
use civvis::ai::{AdvancedAi, Ai, BasicAi, VictoryTarget};
use civvis::game::{Action, Game, GameOptions, VictoryConditions};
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

/// The screen's cycle of victory masks: all lanes, no Diplomatic, no
/// Diplomatic or Religious, a third of the games each.
fn screen_victories(seed: u64) -> VictoryConditions {
    let mut victories = VictoryConditions {
        science: true,
        culture: true,
        religious: true,
        diplomatic: true,
        domination: true,
        score: true,
    };
    match seed % 3 {
        1 => victories.diplomatic = false,
        2 => {
            victories.diplomatic = false;
            victories.religious = false;
        }
        _ => {}
    }
    victories
}

/// One screen seat: the universe of engine repairs, then every screenable
/// gene on with the screen's odds (three in four when the ledger deploys it,
/// one in four otherwise), and a target from the screen's mix.
fn screen_seat(seed: u64, seat: usize) -> AdvancedAi {
    let mut rng = Rng::new(
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(seat as u64)
            .wrapping_add(0x5EED_6E4E),
    );
    let mut ai = AdvancedAi::new();
    ai.enable_engine_repairs_universe();
    for gene in civvis::ai::screenable_genes() {
        let deployed = civvis::ai::ledger_default_on(gene.tag).unwrap_or(gene.universe_on());
        let on = rng.chance(if deployed { 0.75 } else { 0.25 });
        if on != gene.universe_on() {
            if on {
                (gene.enable)(&mut ai);
            } else {
                (gene.disable)(&mut ai);
            }
        }
    }
    let mix = [
        None,
        Some(VictoryTarget::Science),
        Some(VictoryTarget::Culture),
        Some(VictoryTarget::Religion),
        Some(VictoryTarget::Diplomacy),
        Some(VictoryTarget::Domination),
        Some(VictoryTarget::Score),
    ];
    if let Some(target) = civvis::ai::player::target_for(seed, seat, &mix) {
        ai.retarget(target);
    }
    ai.enable_tournament_ballots();
    ai
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flags = [
        "--games",
        "--jobs",
        "--start-seed",
        "--every",
        "--field",
        "--speed",
        "--difficulty",
        "--players",
        "--map",
        "--victories",
        "--map-size",
        "--start-era",
        "--turn-limit",
        "--mercy-rule",
        "--required-victories",
        "--teams",
        "--time-clocks",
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
    let first_seed: u64 = number(&args, "--start-seed", "20261222000000");
    let every: u32 = number(&args, "--every", "5");
    let field = option(&args, "--field", "site");
    let speed_id = option(&args, "--speed", "online");
    let difficulty = option(&args, "--difficulty", "prince");
    let players: usize = number(&args, "--players", "6");
    let map = MapScript::from_id(&option(&args, "--map", "continents")).expect("unknown map");
    let victories = option(&args, "--victories", "");
    let victories =
        (!victories.is_empty()).then(|| VictoryConditions::parse(&victories).expect("--victories"));
    let map_size = option(&args, "--map-size", "");
    let map_size = (!map_size.is_empty()).then(|| {
        civvis::setup::CIV6_MAP_SIZES
            .iter()
            .find(|size| size.id == map_size)
            .expect("unknown map size")
    });
    let start_era: usize = number(&args, "--start-era", "0");
    let turn_limit: u32 = number(&args, "--turn-limit", "0");
    let mercy_rule: f64 = number(&args, "--mercy-rule", "0");
    let required_victories: usize = number(&args, "--required-victories", "1");
    let teams: usize = number(&args, "--teams", "0");
    let time_clocks = option(&args, "--time-clocks", "no") == "yes";
    assert!(games > 0 && jobs > 0 && every > 0 && players >= 2);
    assert!(matches!(field.as_str(), "site" | "screen"), "unknown field");
    assert!(
        field == "site"
            || (map == MapScript::Continents
                && victories.is_none()
                && map_size.is_none()
                && start_era == 0
                && turn_limit == 0
                && mercy_rule <= 0.0
                && required_victories == 1
                && teams == 0),
        "the screen brings its own map, victories and setup"
    );
    let speed = GameSpeed::from_id(&speed_id).expect("unknown speed");
    let output = Mutex::new(io::stdout());
    civvis::parallel::map(games, jobs, |index| {
        let seed = first_seed.checked_add(index as u64).expect("seed overflow");
        let started = std::time::Instant::now();
        let site = field == "site";
        let (mut game, mut ais): (Game, Vec<Box<dyn Ai + Send>>) = if site {
            let size = map_size.unwrap_or_else(|| MapSize::for_players(players));
            let topology = MapTopology::Planet;
            let (width, height) = size.dimensions(topology);
            let options = GameOptions::new(
                players,
                width,
                height,
                seed,
                if turn_limit > 0 {
                    turn_limit
                } else {
                    speed.turn_limit()
                },
                size.default_city_states,
            );
            let game = Game::new_with(GameOptions {
                start_era,
                mercy_rule: (mercy_rule > 0.0).then_some(mercy_rule),
                required_victory_types: required_victories,
                // Seats dealt round the teams in turn: three teams of two at six majors.
                teams: (0..if teams > 0 { players } else { 0 })
                    .map(|seat| Some(seat % teams))
                    .collect(),
                map_script: map,
                map_topology: topology,
                map_poles: MapPoles::Poles,
                difficulty: difficulty.clone(),
                speed: speed.id().to_string(),
                randomize_civs: true,
                victory_conditions: victories.unwrap_or(options.victory_conditions),
                ..options
            });
            let mut ais: Vec<Box<dyn Ai + Send>> = game
                .players
                .iter()
                .map(|p| -> Box<dyn Ai + Send> {
                    if p.is_minor || p.is_barbarian {
                        Box::new(BasicAi::new())
                    } else {
                        let mut ai = AdvancedAi::new();
                        ai.enable_site_deployment();
                        Box::new(ai)
                    }
                })
                .collect();
            let seats: Vec<usize> = game
                .players
                .iter()
                .filter(|p| !p.is_minor && !p.is_barbarian)
                .map(|p| p.id)
                .collect();
            let table = civvis::strategies::table(seats.len(), game.seed);
            for (seat, row) in seats.into_iter().zip(table) {
                ais[seat] = row.build();
            }
            (game, ais)
        } else {
            let mut game = Game::new_with(GameOptions {
                map_script: MapScript::Continents,
                difficulty: difficulty.clone(),
                barbarian_difficulty: "deity".to_string(),
                speed: speed.id().to_string(),
                randomize_civs: true,
                victory_conditions: screen_victories(seed),
                ..if players == 6 {
                    GameOptions::new(players, 74, 46, seed, speed.turn_limit(), 9)
                } else {
                    let size = MapSize::for_players(players);
                    let (width, height) = size.dimensions(MapTopology::Flat);
                    GameOptions::new(
                        players,
                        width,
                        height,
                        seed,
                        speed.turn_limit(),
                        size.default_city_states,
                    )
                }
            });
            game.native_competitions = true;
            let mut seat = 0;
            let ais: Vec<Box<dyn Ai + Send>> = game
                .players
                .iter()
                .map(|p| -> Box<dyn Ai + Send> {
                    if p.is_minor || p.is_barbarian {
                        Box::new(AdvancedAi::new())
                    } else {
                        seat += 1;
                        Box::new(screen_seat(seed, seat - 1))
                    }
                })
                .collect();
            (game, ais)
        };
        let majors: Vec<usize> = game
            .players
            .iter()
            .filter(|p| !p.is_minor && !p.is_barbarian)
            .map(|p| p.id)
            .collect();
        game.set_fog_memory(ais.iter().any(|ai| ai.uses_player_observation()));
        game.set_war_ledger(false);
        let mut pulse: Vec<Vec<Value>> = vec![Vec::new(); majors.len()];
        let mut samples = Vec::new();
        let mut observed_turn = None;
        let mut banked_on: std::collections::BTreeMap<
            usize,
            std::collections::BTreeMap<String, u32>,
        > = std::collections::BTreeMap::new();
        // Nanoseconds spent publishing a table's clocks and on the forecaster
        // alone, and the frames timed.
        let mut timing = (0u128, 0u128, 0u32);
        // Of that, the readings: what a seat's roads share, then each road's.
        let mut reading_costs = [0u128; 6];
        while game.winner.is_none() && game.turn <= game.max_turns {
            if observed_turn != Some(game.turn) {
                observed_turn = Some(game.turn);
                for (index, &pid) in majors.iter().enumerate() {
                    pulse[index].push(json!(AdvancedAi::victory_clock_pulse(&game, pid)));
                }
                if time_clocks && game.turn.is_multiple_of(every) {
                    // A frame prices every seat under one memo, as the
                    // server's state document does. Once to warm whatever
                    // either keeps beyond the memo, then the count.
                    for counted in [false, true] {
                        let start = std::time::Instant::now();
                        {
                            let _memo = game.query_memo();
                            for &pid in &majors {
                                std::hint::black_box(AdvancedAi::victory_forecasts_growing(
                                    &game, pid, 1.5,
                                ));
                            }
                        }
                        let forecaster = start.elapsed().as_nanos();
                        let start = std::time::Instant::now();
                        {
                            let _memo = game.query_memo();
                            for &pid in &majors {
                                std::hint::black_box(AdvancedAi::victory_clocks(&game, pid));
                            }
                        }
                        if counted {
                            timing.0 += start.elapsed().as_nanos();
                            timing.1 += forecaster;
                            timing.2 += 1;
                        }
                    }
                    // The readings by part, after the forecaster has asked
                    // the board what it asks, as when a clock is published.
                    let _memo = game.query_memo();
                    for &pid in &majors {
                        std::hint::black_box(AdvancedAi::victory_forecasts_growing(
                            &game, pid, 1.5,
                        ));
                        let costs = AdvancedAi::victory_clock_reading_costs(&game, pid);
                        for (total, cost) in reading_costs.iter_mut().zip(costs) {
                            *total += cost;
                        }
                    }
                }
                if game.turn.is_multiple_of(every) {
                    let seats: Vec<Value> = majors
                        .iter()
                        .map(|&pid| AdvancedAi::victory_clock_probe(&game, pid))
                        .collect();
                    samples.push(json!({"turn": game.turn, "seats": seats}));
                }
            }
            let pid = game.current;
            let turn = game.turn;
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                game.apply(pid, &Action::EndTurn).expect("end turn");
            }
            // Where a winner needs more than one victory type, the turn a
            // seat finished each of its roads.
            for (seat, types) in game.victories_won.iter() {
                for road in types {
                    banked_on
                        .entry(*seat)
                        .or_default()
                        .entry(road.clone())
                        .or_insert(turn);
                }
            }
        }
        let victories = game.effective_victory_conditions();
        let row = json!({
            "schema": "civvis-clock-v2", "field": field, "seed": seed,
            "reading_names": AdvancedAi::victory_clock_reading_names(),
            "players": majors.len(), "majors": majors,
            "width": game.map.width, "height": game.map.height,
            "max_turns": game.max_turns, "speed": game.speed,
            "start_era": game.start_era,
            "map_size": MapSize::from_dimensions(game.map.width, game.map.height).map(|size| size.id),
            "dealt_size": MapSize::for_players(majors.len()).id,
            "mercy_rule": game.mercy_rule,
            "required_victories": game.effective_required_victories(),
            "teams": majors
                .iter()
                .filter_map(|&pid| game.players[pid].team)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            "winner": game.winner,
            "banked": game.victories_won,
            "banked_on": banked_on,
            "map": game.map_script.id(),
            "difficulty": game.difficulty,
            "victories": VictoryConditions::NAMES
                .iter()
                .filter(|name| victories.is_enabled(name))
                .collect::<Vec<_>>(),
            "civs": majors.iter().map(|&pid| game.players[pid].civ.clone()).collect::<Vec<_>>(),
            "winners": game.winning_players(), "end_turn": game.turn,
            "victory": game.victory_type,
            "alive": majors.iter().map(|&pid| game.players[pid].alive).collect::<Vec<_>>(),
            "pulse": pulse, "samples": samples,
        });
        let mut writer = output.lock().expect("stdout lock");
        serde_json::to_writer(&mut *writer, &row).expect("write game");
        writeln!(writer).expect("write newline");
        writer.flush().expect("flush game");
        eprintln!(
            "seed {seed} ended turn {} ({:?}) in {:.1}s",
            game.turn,
            game.victory_type,
            started.elapsed().as_secs_f64()
        );
        if timing.2 > 0 {
            let frames = f64::from(timing.2) * 1000.0;
            eprintln!(
                "seed {seed} clocks: {:.1} us a frame published, {:.1} us the forecaster alone, {} frames of {} seats timed; readings shared {:.1}, science {:.1}, culture {:.1}, religion {:.1}, diplomacy {:.1}, domination {:.1}",
                timing.0 as f64 / frames,
                timing.1 as f64 / frames,
                timing.2,
                majors.len(),
                reading_costs[0] as f64 / frames,
                reading_costs[1] as f64 / frames,
                reading_costs[2] as f64 / frames,
                reading_costs[3] as f64 / frames,
                reading_costs[4] as f64 / frames,
                reading_costs[5] as f64 / frames,
            );
        }
    });
}
