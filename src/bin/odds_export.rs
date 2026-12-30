//! Export forecasts made before an outcome, followed by the real result.
//!
//! `cargo run --profile ci --features developer-tools --bin odds_export --
//! --games 48 --jobs 4 > odds.jsonl`
//! Each line is one complete game, so calibration and holdout splits can keep
//! every seat and turn of a game together. Mercy is disabled: the forecast
//! being measured must never manufacture its own target.
//!
//! `--controller roster` seats the rated Civ AI Agents instead of one script,
//! dealt as the Elo tables deal them, each sitting down at its published
//! rating. `--rungs prince,king,deity` turns the tables through those rungs:
//! at any but Prince the reference agent sits alone with the rung's AI bonuses
//! and the agents play on a person's terms. `--brief true` leaves out the
//! forecaster's own readings and keeps what Game Elo is fitted on
//! (`tools/game_elo`).
use civvis::ai::{AdvancedAi, Ai, BasicAi};
use civvis::game::{Action, Game, GameOptions, VictoryConditions};
use civvis::game_elo::Rated;
use civvis::setup::MapSize;
use civvis::strategies::{self, CIV6_REFERENCE, PRINCE};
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

fn snapshot(game: &Game, clock_growth: &[f64]) -> Value {
    let odds = civvis::odds::table(game, |_| 1500.0_f64);
    let leading_score = game
        .players
        .iter()
        .filter(|player| player.is_major())
        .map(|player| game.team_score_rank_key(player.id).0)
        .max()
        .unwrap_or(0);
    let seats: Vec<Value> = odds
        .iter()
        .map(|(pid, odds)| {
            let player = &game.players[*pid];
            let cities = game.player_city_ids(*pid);
            let mut yields = [0.0; 4];
            for cid in &cities {
                let y = game.city_yields(*cid);
                yields[0] += y.production;
                yields[1] += y.science;
                yields[2] += y.culture;
                yields[3] += y.faith;
            }
            let races = game.victory_races(*pid, leading_score);
            let clocks: Vec<Value> = clock_growth
                .iter()
                .map(|k| {
                    let lanes: Vec<Value> = AdvancedAi::victory_forecasts_growing(game, *pid, *k)
                        .into_iter()
                        .map(|forecast| {
                            json!([
                                forecast.target.as_str(),
                                forecast.finish_turn,
                                forecast.confidence,
                                forecast.bottleneck,
                                forecast.optimistic_finish_turn,
                                forecast.preparation_turns,
                            ])
                        })
                        .collect();
                    json!([k, lanes])
                })
                .collect();
            json!({
                "pid": pid, "alive": player.alive, "start": odds.start,
                "now": odds.now, "prior_elo": odds.prior_elo,
                "standing_elo": odds.standing_elo, "race_pct": odds.race_pct,
                "score": game.score(*pid), "military": game.military_power(*pid),
                "cities": cities.len(), "yields": yields,
                "techs": player.techs.len(), "civics": player.civics.len(),
                "races": [races.science, races.culture, races.religious,
                           races.diplomatic, races.domination],
                "exoplanet": [races.exoplanet_distance, races.exoplanet_distance_target,
                              races.exoplanet_speed],
                "projects": player.science_projects.iter().collect::<Vec<_>>(),
                "dvp": player.dvp,
                "tourism": game.tourism_per_turn(*pid),
                "visitors": game.foreign_tourists(*pid),
                "domestic": game.domestic_tourists(*pid),
                "religion": player.religion.as_deref(),
                "clocks": clocks,
                "published": AdvancedAi::victory_clocks(game, *pid)
                    .into_iter()
                    .map(|forecast| json!([forecast.target.as_str(), forecast.finish_turn]))
                    .collect::<Vec<_>>(),
                "probe": AdvancedAi::victory_clock_probe(game, *pid),
            })
        })
        .collect();
    json!({"turn": game.turn, "terminal": game.winner.is_some(), "seats": seats})
}

/// The one series every table's agents are dealt from, by its seed.
const DEAL: u64 = 0x6A3E_E100;

/// What a corpus calls a seat of the site's house rivals.
const HOUSE: &str = civvis::game_elo::HOUSE;

/// What Game Elo is fitted on: each seat's position as the standings publish
/// it, and the published clock of each road to a win. Its reading by the model
/// in this build goes beside them, for `fit.py --check`.
fn brief(game: &Game, rated: &[Rated]) -> Value {
    let odds = civvis::odds::table(game, |pid| rated[pid].elo);
    let finish: std::collections::BTreeMap<usize, Vec<civvis::game_elo::Clock>> = odds
        .keys()
        .filter(|pid| game.players[**pid].alive)
        .map(|pid| {
            let clocks = AdvancedAi::victory_clocks(game, *pid);
            let named = clocks
                .iter()
                .filter_map(|clock| Some((clock.target.as_str(), clock.finish_turn?)));
            (*pid, named.collect())
        })
        .collect();
    let clocks = |pid: usize| finish.get(&pid).cloned().unwrap_or_default();
    let readings =
        civvis::game_elo::table(game, |pid| Some(rated[pid]), clocks).unwrap_or_default();
    // The seat's reading when nothing has rated whoever plays it.
    let unrated = |pid: usize| {
        let rating = |seat: usize| (seat != pid).then_some(rated[seat]);
        let table = civvis::game_elo::table(game, rating, clocks)?;
        Some(table.get(&pid)?.reading?.elo)
    };
    let leading_score = game
        .players
        .iter()
        .filter(|player| player.is_major())
        .map(|player| game.team_score_rank_key(player.id).0)
        .max()
        .unwrap_or(0);
    let seats: Vec<Value> = odds
        .iter()
        .map(|(pid, odds)| {
            let player = &game.players[*pid];
            if !player.alive {
                return json!({"alive": false, "start": odds.start, "now": odds.now,
                    "handicap": odds.handicap_elo,
                    "game_elo": readings.get(pid).and_then(|seat| Some(seat.reading?.elo))});
            }
            let cities = game.player_city_ids(*pid);
            let mut yields = [0.0; 6];
            let mut population = 0;
            for cid in &cities {
                let y = game.city_yields(*cid);
                let row = [y.food, y.production, y.gold, y.science, y.culture, y.faith];
                for (sum, value) in yields.iter_mut().zip(row) {
                    *sum += value;
                }
                population += game.cities[cid].pop;
            }
            let races = game.victory_races(*pid, leading_score);
            json!({
                "alive": true, "start": odds.start, "now": odds.now,
                "handicap": odds.handicap_elo, "standing": odds.standing_elo,
                "race": odds.race_pct, "score": game.score(*pid),
                "military": game.military_power(*pid), "cities": cities.len(),
                "pop": population, "yields": yields, "techs": player.techs.len(),
                "civics": player.civics.len(),
                "races": [races.science, races.culture, races.religious,
                          races.diplomatic, races.domination],
                "dvp": player.dvp, "tourism": game.tourism_per_turn(*pid),
                "clocks": finish[pid].iter().copied().collect::<std::collections::BTreeMap<_, _>>(),
                "game_elo": readings.get(pid).and_then(|seat| Some(seat.reading?.elo)),
                "game_elo_unrated": unrated(*pid),
            })
        })
        .collect();
    json!({"turn": game.turn, "seats": seats})
}

/// `science,culture,...` as the victories a game can end by; empty is all six.
fn victories(named: &str) -> VictoryConditions {
    let on = |lane: &str| named.is_empty() || named.split(',').any(|word| word == lane);
    for word in named.split(',').filter(|word| !word.is_empty()) {
        assert!(
            [
                "science",
                "culture",
                "religious",
                "diplomatic",
                "domination",
                "score"
            ]
            .contains(&word),
            "unknown victory {word}"
        );
    }
    VictoryConditions {
        science: on("science"),
        culture: on("culture"),
        religious: on("religious"),
        diplomatic: on("diplomatic"),
        domination: on("domination"),
        score: on("score"),
    }
}

/// Read-only replay against a recorded host outcome. The counterfactual clears
/// only city-total knowledge: every other observation is identical. It is the
/// pre-fix odds path, without rerunning or changing a single game action.
fn replay(path: &str, every: u32, clock_growth: &[f64]) {
    let path = std::path::Path::new(path);
    let summary: Value = serde_json::from_str(
        &std::fs::read_to_string(path.join("summary.json")).expect("read summary"),
    )
    .expect("parse summary");
    assert_eq!(summary["configured"], true, "setup must be verified");
    assert_ne!(
        summary["seat"]["isolated_action_probes"], true,
        "exclude perturbed games"
    );
    assert_eq!(
        summary["outcome"]["kind"], "victory",
        "a real outcome is required"
    );
    assert_eq!(
        summary["seat"]["local_player"], 0,
        "replay expects local seat zero"
    );
    let players = summary["seat"]["players"].as_u64().expect("player count") as usize;
    let turns = summary["seat"]["max_turns"].as_u64().expect("turn limit") as u32;
    let end_turn = summary["outcome"]["turn"].as_u64().expect("outcome turn") as u32;
    let winner = summary["outcome"]["team"].as_u64().expect("winner") as usize;
    assert!(
        winner < players,
        "replay requires stock free-for-all team IDs"
    );
    let events = path.join("events.jsonl");
    let mut samples = Vec::new();
    for turn in (every..end_turn).step_by(every as usize) {
        let Ok(board) = civvis::mirror::snapshot_from_events_at(&events, Some(turn)) else {
            continue;
        };
        let Some(state) = civvis::mirror::state_from_events(&events, Some(turn)) else {
            continue;
        };
        if state.turn != turn {
            continue;
        }
        let game = civvis::mirror::rebuild_from_state(&board, &state, players, 1, turns, 0).game;
        let before = civvis::odds::table_with_located_cities(&game, |_| 1500.0_f64);
        let mut sample = snapshot(&game, clock_growth);
        for seat in sample["seats"].as_array_mut().expect("seats") {
            let pid = seat["pid"].as_u64().expect("seat id") as usize;
            seat["legacy_now"] = json!(before[&pid].now);
            seat["public_cities"] = json!(game
                .observed_public_empire_stats
                .get(&pid)
                .and_then(|s| s.city_count));
        }
        samples.push(sample);
    }
    println!(
        "{}",
        json!({
            "schema": "civvis-odds-v1", "source": "host-replay", "run": path.file_name().unwrap().to_string_lossy(),
            "seed": summary["seat"]["game_seed"], "players": players,
            "max_turns": turns, "speed": summary["speed"], "difficulty": summary["difficulty"],
            "winners": [winner], "end_turn": end_turn, "victory": summary["outcome"]["victory_type"],
            "victories": summary["seat"]["victories"],
            "reading_names": AdvancedAi::victory_clock_reading_names(),
            "samples": samples,
        })
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flags = [
        "--games",
        "--jobs",
        "--start-seed",
        "--players",
        "--turns",
        "--width",
        "--height",
        "--city-states",
        "--every",
        "--controller",
        "--difficulty",
        "--speed",
        "--map",
        "--human-seat",
        "--replay",
        "--clock-growth",
        "--rungs",
        "--house",
        "--victories",
        "--brief",
    ];
    let (pairs, remainder) = args[1..].as_chunks::<2>();
    assert!(remainder.is_empty(), "every option needs a value");
    let mut seen = std::collections::BTreeSet::new();
    for pair in pairs {
        assert!(
            flags.contains(&pair[0].as_str()),
            "unknown option {}",
            pair[0]
        );
        assert!(seen.insert(&pair[0]), "duplicate option {}", pair[0]);
    }
    let games: usize = number(&args, "--games", "48");
    let jobs: usize = number(&args, "--jobs", "4");
    let first_seed: u64 = number(&args, "--start-seed", "940000");
    let players: usize = number(&args, "--players", "4");
    let controller = option(&args, "--controller", "basic");
    let roster = controller == "roster";
    // A table of agents is the size's own world unless told otherwise.
    let size = MapSize::for_players(players);
    let own = |stock: i32, scripted: &str| {
        if roster {
            stock.to_string()
        } else {
            scripted.to_string()
        }
    };
    let width: i32 = number(&args, "--width", &own(size.width, "32"));
    let height: i32 = number(&args, "--height", &own(size.height, "22"));
    // The Elo tables' length of game.
    let turns: u32 = number(&args, "--turns", &own(250, "220"));
    let city_states: usize = number(
        &args,
        "--city-states",
        &own(size.default_city_states as i32, "2"),
    );
    let every: u32 = number(&args, "--every", "10");
    let clock_growth: Vec<f64> = option(&args, "--clock-growth", "0")
        .split(',')
        .map(|k| k.parse().expect("invalid --clock-growth"))
        .collect();
    if args.iter().any(|arg| arg == "--replay") {
        assert!(every > 0);
        replay(&option(&args, "--replay", ""), every, &clock_growth);
        return;
    }
    let short: bool = number(&args, "--brief", "false");
    let rungs: Vec<String> = option(&args, "--rungs", PRINCE)
        .split(',')
        .map(str::to_string)
        .collect();
    // How many seats of each table the site's house rivals take: the fleet that
    // plays against a person, which nothing rates. All but one make the table a
    // person sits at.
    let house: usize = number(&args, "--house", "0");
    assert!(
        house == 0 || roster && house < players,
        "--house wants a roster table"
    );
    let open = victories(&option(&args, "--victories", ""));
    let difficulty = option(&args, "--difficulty", "prince");
    let speed = option(&args, "--speed", "online");
    let map = option(&args, "--map", "tennis_ball");
    let human_seat = option(&args, "--human-seat", "none");
    let human_seat =
        (human_seat != "none").then(|| human_seat.parse::<usize>().expect("invalid human seat"));
    assert!(games > 0 && jobs > 0 && every > 0 && turns > 0);
    assert!(matches!(
        controller.as_str(),
        "basic" | "advanced" | "roster"
    ));
    assert!(!short || roster, "--brief reads rated seats");
    assert!(human_seat.is_none_or(|pid| pid < players));
    assert!(
        civvis::setup::GameSpeed::from_id(&speed).is_some(),
        "unknown speed"
    );
    let map_script = civvis::setup::MapScript::from_id(&map).expect("unknown map");
    let output = Mutex::new(io::stdout());
    civvis::parallel::map(games, jobs, |index| {
        let seed = first_seed.checked_add(index as u64).expect("seed overflow");
        let mut options = GameOptions::new(players, width, height, seed, turns, city_states);
        options.difficulty = difficulty.clone();
        options.speed = speed.clone();
        options.map_script = map_script;
        options.human_seats.extend(human_seat);
        options.randomize_civs = true;
        options.victory_conditions = open;
        // The rung's reference agent sits alone, its seat moving round the
        // table, as an Elo rung table seats it.
        // Everything about a table follows from its seed, so any stretch of
        // seeds is a stretch of the same games (`tools/hosted_games.py`).
        let place = usize::try_from(seed).expect("a seed names its table");
        let rung = &rungs[place % rungs.len()];
        // With house rivals in every other seat the one left is a person's, who
        // plays without the bonuses the rung gives its rivals.
        let person = (house + 1 == players).then_some((place + house) % players);
        let alone = (roster && rung != PRINCE && person.is_none())
            .then_some((place / rungs.len()) % players);
        let mut seats: Vec<&'static str> = Vec::new();
        if roster {
            options.difficulty = rung.clone();
            options.barbarian_difficulty = "deity".to_string();
            options.fixed_barbarian_level = true;
            seats = strategies::dealt(DEAL, place, players);
            if let Some(alone) = alone {
                seats[alone] = CIV6_REFERENCE;
                let others = (0..players).filter(|seat| *seat != alone);
                options.human_seats.extend(others);
            }
            options.human_seats.extend(person);
        }
        // The rated agents move round the table, so no one always sits first.
        for guest in 0..house {
            seats[(place + guest) % players] = HOUSE;
        }
        let published = &strategies::published().ratings;
        let unrated = civvis::game_elo::house_elo().unwrap_or(strategies::PRINCE_ELO);
        let ratings: Vec<f64> = seats
            .iter()
            .map(|id| published.get(*id).map_or(unrated, |r| r.elo))
            .collect();
        let rated = seats.iter().zip(&ratings).map(|(id, elo)| Rated {
            elo: *elo,
            agent: Some(*id),
        });
        let rated: Vec<Rated> = rated.collect();
        let mut game = Game::new_with(options);
        assert!(
            game.rules.difficulties.contains_key(difficulty.as_str()),
            "unknown difficulty"
        );
        let mut ais: Vec<Box<dyn Ai>> = if controller == "basic" {
            BasicAi::fleet(&game)
                .into_iter()
                .map(|ai| Box::new(ai) as Box<dyn Ai>)
                .collect()
        } else if roster {
            let rows: Vec<_> = seats.iter().map(|id| strategies::find(id)).collect();
            let mut fleet: Vec<Box<dyn Ai + Send>> = game
                .players
                .iter()
                .map(|player| match rows.get(player.id).copied().flatten() {
                    Some(row) => row.build(),
                    None if player.is_major() => {
                        let mut ai = AdvancedAi::new();
                        ai.enable_site_deployment();
                        ai.set_fog_honest(true);
                        Box::new(ai) as Box<dyn Ai + Send>
                    }
                    None => Box::new(BasicAi::new()) as Box<dyn Ai + Send>,
                })
                .collect();
            strategies::announce(&rows, &mut fleet);
            fleet.into_iter().map(|ai| ai as Box<dyn Ai>).collect()
        } else {
            AdvancedAi::fleet(&game)
                .into_iter()
                .map(|ai| Box::new(ai) as Box<dyn Ai>)
                .collect()
        };
        game.set_fog_memory(roster);
        game.set_war_ledger(false);
        let mut samples = Vec::new();
        let mut sampled_turn = None;
        let mut fell: std::collections::BTreeMap<usize, u32> = Default::default();
        while game.winner.is_none() && game.turn <= game.max_turns {
            if sampled_turn != Some(game.turn)
                && (game.turn == 1 || game.turn.is_multiple_of(every))
            {
                samples.push(if short {
                    brief(&game, &rated)
                } else {
                    snapshot(&game, &clock_growth)
                });
                sampled_turn = Some(game.turn);
            }
            for player in game.players.iter().filter(|player| player.is_major()) {
                if !player.alive {
                    fell.entry(player.id).or_insert(game.turn);
                }
            }
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                game.apply(pid, &Action::EndTurn).expect("end turn");
            }
        }
        // The board the result was read on. The odds of a decided game say who
        // won, so only what each seat had built is of use here.
        let last = short.then(|| brief(&game, &rated));
        let row = json!({
            "schema": "civvis-odds-v1", "seed": seed,
            "seats": seats, "ratings": ratings, "alone": alone, "fell": fell,
            "last": last, "victories": game.victory_conditions, "players": players,
            "width": width, "height": height, "city_states": city_states,
            "max_turns": turns, "speed": game.speed, "difficulty": game.difficulty,
            "map": game.map_script.id(), "human_seat": human_seat,
            "controller": controller, "winners": game.winning_players(),
            "end_turn": game.turn, "victory": game.victory_type, "samples": samples,
        });
        let mut writer = output.lock().expect("stdout lock");
        serde_json::to_writer(&mut *writer, &row).expect("write game");
        writeln!(writer).expect("write newline");
        writer.flush().expect("flush game");
        eprintln!(
            "completed seed {seed} at turn {} ({:?})",
            game.turn, game.victory_type
        );
    });
}
