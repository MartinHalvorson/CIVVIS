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
//! - `roster`: a Single Player study. On a flat map each major plays the
//!   specified strategy without difficulty bonuses. Barbarians use the chosen
//!   difficulty. Give `--roster FILE` with one table per seed, in seat order.
//!   The two seats of `--players 2 --start-seed 42 --games 1` could play
//!   `{"agents":{"a":"jack@science","b":"jack@culture"},"tables":{"42":["a","b"]}}`.
//!   Every player sees who sits where, as on the site.
//!   Names accept the same switches as `strategies::build_named`. An agent can
//!   also be `{"name":"jack","level":4,"live":true,"table":true}`: with the
//!   bonuses of that level (4 is Deity's), by the rules of a live seat
//!   (`AdvancedAi::set_keeps_its_assignment`), and told who else of ours plays
//!   (`strategies::sit_at`), as the Workshop's rivals are. One with
//!   `"person":true` sits in a person's chair and stands in for them. One with
//!   `"war":200` attacks: it declares on whom it has met at twice the odds of
//!   Civ VI's own AI and then fights to conquer (`rival_war_pace`). With
//!   `"war":560,"army":true` it does so as live RHAI v5 rivals do, with an army
//!   as large as theirs. One with `"draw":0.15` plays each game with other
//!   settings: every screenable gene is switched over with that chance, by a
//!   draw of the game and the seat. The line of the game says in `drawn` which
//!   genes each such seat ended up with (`gene_mask`). The same file works
//!   across runner slices via `tools/hosted_games.py play --program
//!   clock_export`. Keep it alongside the results, which name the seat keys.
//!
//! `--brief yes` leaves `pulse` and `samples` out, for studies that only ask who
//! won and when.
use civvis::ai::player::{parse_targets, target_for, TRAINING_TARGETS};
use civvis::ai::{AdvancedAi, Ai, BasicAi};
use civvis::game::{Action, Game, GameOptions, VictoryConditions};
use civvis::rival_war_pace::{Pace, PacedSeat};
use civvis::rng::Rng;
use civvis::setup::{GameSpeed, MapPoles, MapScript, MapSize, MapTopology};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::Mutex;

/// Never derive the lineup from a worker's local index. A hosted run can
/// start a different worker at any seed, even halfway through a rotation.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Roster {
    agents: BTreeMap<String, Agent>,
    tables: BTreeMap<u64, Vec<String>>,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Agent {
    Named(String),
    Dealt(Dealt),
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Dealt {
    name: String,
    #[serde(default)]
    level: usize,
    #[serde(default)]
    person: bool,
    #[serde(default)]
    live: bool,
    #[serde(default)]
    table: bool,
    /// Goes to war, at this many percent of the odds at which Civ VI's own AI declares on
    /// a seat of ours, more often through turn 45, and then plays to conquer for thirty
    /// turns (`rival_war_pace`). Without it a seat goes to war when its own AI wants to.
    #[serde(default)]
    war: Option<u32>,
    /// With `war`: keeps the army that live RHAI v5 rivals keep at this difficulty, and
    /// goes to war when they do (`rival_war_pace::rival_army`).
    #[serde(default)]
    army: bool,
    /// Switches every screenable gene over with this chance, anew for each game and seat.
    #[serde(default)]
    draw: Option<f64>,
}

/// The genes a strategy's name turns on, as hexadecimal digits: the first digit holds the
/// first four of `screenable_genes`, the lowest bit the first of them.
fn gene_mask(name: &str) -> Result<String, String> {
    let held = civvis::strategies::genes_on(name)?.1;
    let genes = civvis::ai::screenable_genes();
    let digit = |four: &[&civvis::ai::Gene]| {
        let bits = four.iter().enumerate();
        let bits = bits.map(|(bit, gene)| u32::from(held.contains(&gene.tag)) << bit);
        char::from_digit(bits.sum(), 16).expect("four bits")
    };
    Ok(genes.chunks(4).map(digit).collect())
}

/// Where an [`Agent`] sits: what it hears of its table, and whom it could attack.
#[derive(Default)]
struct Chair {
    told: Option<String>,
    seed: u64,
    place: usize,
    others: Vec<usize>,
}

impl Agent {
    fn name(&self) -> &str {
        match self {
            Agent::Named(name) => name,
            Agent::Dealt(dealt) => &dealt.name,
        }
    }

    fn level(&self) -> usize {
        match self {
            Agent::Named(_) => 0,
            Agent::Dealt(dealt) => dealt.level,
        }
    }

    /// The player of the site's list that a watched game's lobby shows in this chair.
    /// `None` for a victory given with `@` and for an agent with rules of its own: a
    /// played game and a live one announce nobody.
    fn row(&self) -> Option<&'static civvis::strategies::PlayerStrategy> {
        match self {
            Agent::Named(name) => civvis::strategies::find(name.split(['+', '!']).next()?),
            Agent::Dealt(_) => None,
        }
    }

    fn is_person(&self) -> bool {
        matches!(self, Agent::Dealt(dealt) if dealt.person)
    }

    /// The name it plays under at `place` of the game `seed`: its own, and for one that
    /// draws its settings the genes it switches over.
    fn plays(&self, seed: u64, place: usize) -> Result<String, String> {
        let mut name = self.name().to_string();
        let Some(chance) = self.draw() else {
            return Ok(name);
        };
        if !(0.0..=1.0).contains(&chance) {
            return Err(format!("{chance} is no chance"));
        }
        let held = civvis::strategies::genes_on(&name)?.1;
        let mut rng = Rng::new(
            seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(place as u64)
                .wrapping_add(0x000D_2A55),
        );
        for gene in civvis::ai::screenable_genes() {
            if rng.chance(chance) {
                name.push(if held.contains(&gene.tag) { '!' } else { '+' });
                name.push_str(gene.tag);
            }
        }
        Ok(name)
    }

    fn draw(&self) -> Option<f64> {
        match self {
            Agent::Named(_) => None,
            Agent::Dealt(dealt) => dealt.draw,
        }
    }

    /// The player, told of its table if it is one that hears of it.
    fn build(&self, chair: Chair) -> Result<Box<dyn Ai + Send>, String> {
        let dealt = match self {
            Agent::Named(name) => return Ok(civvis::strategies::build_named(name)?.0),
            Agent::Dealt(dealt) => dealt,
        };
        let name = self.plays(chair.seed, chair.place)?;
        let (mut ai, _) = civvis::strategies::planner_named(&name)?;
        if dealt.live {
            ai.set_keeps_its_assignment();
        }
        if let Some(table) = chair.told.filter(|_| dealt.table) {
            civvis::strategies::sit_at(&mut ai, &table)?;
        }
        let Some(pct) = dealt.war else {
            if dealt.army {
                return Err("an army goes with a war".into());
            }
            return Ok(Box::new(ai));
        };
        let pace = Pace {
            pct,
            walls_pct: None,
            seed: chair.seed,
            targets: chair.others,
            opening: true,
            own_wars: false,
            live_army: dealt.army,
            moods: false,
            peace_rate: None,
        };
        Ok(Box::new(PacedSeat::new(ai, Some(pace))))
    }
}

impl Roster {
    /// The computer seats of one game as the one at `seat` hears of them
    /// (`strategies::sit_at`). A person's plans are nobody's to tell.
    fn told(&self, seed: u64, seat: usize, civs: &[String]) -> String {
        let mut words = Vec::new();
        for (other, label) in self.tables[&seed].iter().enumerate() {
            let agent = &self.agents[label];
            if !agent.is_person() {
                let me = if other == seat { ":me" } else { "" };
                let barred = if civs[other] == "Kongo" {
                    ":no-prophet"
                } else {
                    ""
                };
                words.push(format!("{}{barred}{me}", agent.name()));
            }
        }
        words.join(",")
    }

    fn check(&self, first: u64, games: usize, players: usize) -> Result<(), String> {
        for (label, agent) in &self.agents {
            let ai = agent.build(Chair::default())?;
            if !ai.uses_player_observation() {
                return Err(format!("{label} does not use player observation"));
            }
        }
        for index in 0..games {
            let seed = first.checked_add(index as u64).ok_or("seed overflow")?;
            let seats = self
                .tables
                .get(&seed)
                .ok_or_else(|| format!("missing table for seed {seed}"))?;
            if seats.len() != players {
                return Err(format!("seed {seed} needs {players} seats"));
            }
            for label in seats {
                if !self.agents.contains_key(label) {
                    return Err(format!("unknown seat key {label:?} on seed {seed}"));
                }
            }
        }
        Ok(())
    }
}

/// What stands at a holdout's cities, for `--tell`.
fn tell_the_siege(game: &Game, seed: u64, pid: usize, founder: usize) {
    let faith = game.players[founder].religion.clone().unwrap_or_default();
    let cities = game.player_city_ids(pid);
    let far = |pos| {
        cities
            .iter()
            .map(|cid| game.wdist(game.cities[cid].pos, pos))
            .min()
            .unwrap_or(99)
    };
    let mut wave = Vec::new();
    for unit in game.units.values() {
        if unit.owner == pid
            || game.rules.units[unit.kind].class != "religious"
            || unit.religion.as_deref() != Some(faith.as_str())
            || far(unit.pos) > 6
        {
            continue;
        }
        let nearest = game
            .units
            .values()
            .filter(|own| own.owner == pid && game.rules.units[own.kind].class == "military")
            .map(|own| game.wdist(own.pos, unit.pos))
            .min()
            .unwrap_or(99);
        wave.push(format!(
            "{}x{} d{} soldier{} own{}",
            unit.kind,
            unit.charges,
            far(unit.pos),
            nearest,
            unit.owner
        ));
    }
    let corps: Vec<String> = game
        .units
        .values()
        .filter(|own| own.owner == pid && game.rules.units[own.kind].class == "religious")
        .map(|own| {
            format!(
                "{}x{}{}",
                own.kind,
                own.charges,
                if own.religion == game.players[pid].religion {
                    ""
                } else {
                    "!"
                }
            )
        })
        .collect();
    let towns: Vec<String> = cities
        .iter()
        .map(|cid| {
            let city = &game.cities[cid];
            let held = |faith: &str| city.pressure.get(faith).copied().unwrap_or(0.0).round();
            let ours = game.players[pid].religion.as_deref().map_or(0.0, held);
            format!(
                "{}{ours}/{}",
                if game.city_religion(city) == Some(faith.as_str()) {
                    "*"
                } else {
                    ""
                },
                held(&faith)
            )
        })
        .collect();
    eprintln!(
        "SIEGE seed {seed} t{} p{pid} {} v p{founder} {} war {} friends {} ally {} treaty {:?} faith {:.0} power {:.0}/{:.0} wave [{}] corps [{}] towns [{}]",
        game.turn,
        game.players[pid].civ,
        game.players[founder].civ,
        game.is_at_war(pid, founder),
        game.are_friends(pid, founder),
        game.alliance_with(pid, founder).is_some(),
        game.peace_treaty_until(pid, founder),
        game.players[pid].faith,
        game.military_power(pid),
        game.military_power(founder),
        wave.join(", "),
        corps.join(", "),
        towns.join(" "),
    );
}

/// The founder nearest a Religious Victory once at most two majors stand out,
/// and what each of those holdouts has against it.
fn holdouts(game: &Game, majors: &[usize]) -> Option<Value> {
    let living: Vec<usize> = majors
        .iter()
        .copied()
        .filter(|&pid| game.players[pid].alive)
        .collect();
    let (founder, faith, out) = living
        .iter()
        .filter_map(|&pid| {
            let faith = game.players[pid].religion.clone()?;
            let out: Vec<usize> = living
                .iter()
                .copied()
                .filter(|&other| other != pid && !game.civ_follows_religion(other, &faith))
                .collect();
            Some((pid, faith, out))
        })
        .min_by_key(|(pid, _, out)| (out.len(), *pid))?;
    if out.len() > 2 {
        return None;
    }
    let seats: Vec<Value> = out
        .iter()
        .map(|&pid| {
            let cities = game.player_city_ids(pid);
            let lost = cities
                .iter()
                .filter(|cid| game.city_religion(&game.cities[cid]) == Some(faith.as_str()))
                .count();
            let near = |unit: &civvis::game::Unit| {
                cities
                    .iter()
                    .any(|cid| game.wdist(game.cities[cid].pos, unit.pos) <= 6)
            };
            let spreaders = game
                .units
                .values()
                .filter(|unit| {
                    unit.owner == founder
                        && game.rules.units[unit.kind].class == "religious"
                        && near(unit)
                })
                .count();
            let soldiers = game
                .units
                .values()
                .filter(|unit| {
                    unit.owner == pid
                        && game.rules.units[unit.kind].class == "military"
                        && near(unit)
                })
                .count();
            let wars = living
                .iter()
                .filter(|&&other| other != pid && game.is_at_war(pid, other))
                .count();
            json!([
                pid,
                cities.len(),
                lost,
                game.players[pid].religion.is_some(),
                game.is_at_war(pid, founder),
                wars,
                game.military_power(pid).round() as i64,
                game.military_power(founder).round() as i64,
                spreaders,
                soldiers,
                game.players[pid].faith.round() as i64,
                if game.alliance_with(pid, founder).is_some() {
                    "ally"
                } else if game.are_friends(pid, founder) {
                    "friend"
                } else if game.peace_treaty_until(pid, founder).is_some() {
                    "treaty"
                } else {
                    "none"
                }
            ])
        })
        .collect();
    Some(json!([game.turn, founder, seats]))
}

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
    let mix = parse_targets(TRAINING_TARGETS).expect("the standard mix");
    target_for(seed, seat, &mix).give(&mut ai);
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
        "--roster",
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
        "--brief",
        "--tell",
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
    let brief = option(&args, "--brief", "no") == "yes";
    // What the last holdouts against a faith thought, on standard error.
    let tell = option(&args, "--tell", "no") == "yes";
    assert!(games > 0 && jobs > 0 && every > 0 && players >= 2);
    assert!(
        matches!(field.as_str(), "site" | "screen" | "roster"),
        "unknown field"
    );
    let roster_path = option(&args, "--roster", "");
    assert_eq!(
        field == "roster",
        !roster_path.is_empty(),
        "use --field roster and --roster FILE together"
    );
    let roster = (field == "roster").then(|| {
        let roster: Roster =
            serde_json::from_slice(&std::fs::read(roster_path).expect("read --roster"))
                .expect("parse --roster");
        roster
            .check(first_seed, games, players)
            .expect("check --roster");
        roster
    });
    assert!(
        field != "screen"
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
        let (mut game, mut ais): (Game, Vec<Box<dyn Ai + Send>>) = if field != "screen" {
            let size = map_size.unwrap_or_else(|| MapSize::for_players(players));
            let topology = if roster.is_some() {
                MapTopology::Flat
            } else {
                MapTopology::Planet
            };
            let (width, height) = size.dimensions(topology);
            let mut options = GameOptions::new(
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
            if let Some(plan) = &roster {
                options.handicap_exempt = (0..players).collect();
                options.barbarian_difficulty.clone_from(&difficulty);
                options.fixed_barbarian_level = true;
                for (seat, label) in plan.tables[&seed].iter().enumerate() {
                    let agent = &plan.agents[label];
                    if agent.level() > 0 {
                        options.seat_cheat_levels.insert(seat, agent.level());
                    }
                    if agent.is_person() {
                        options.human_seats.insert(seat);
                    }
                }
            }
            let game = Game::new_with(GameOptions {
                start_era,
                mercy_rule: (mercy_rule > 0.0).then_some(mercy_rule),
                mercy_evaluator: Some(civvis::odds::mercy_leader),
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
                    if !p.is_major() || roster.is_some() {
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
                .filter(|p| p.is_major())
                .map(|p| p.id)
                .collect();
            let mut lobby = vec![None; ais.len()];
            if let Some(plan) = &roster {
                let labels = &plan.tables[&seed];
                assert_eq!(seats.len(), labels.len());
                let civs: Vec<String> = seats
                    .iter()
                    .map(|&seat| game.players[seat].civ.clone())
                    .collect();
                for (place, (&seat, label)) in seats.iter().zip(labels).enumerate() {
                    let agent = &plan.agents[label];
                    assert!(game.is_handicap_exempt(seat));
                    assert_eq!(game.ai_handicap_spec(seat).is_some(), agent.level() > 0);
                    let told = (!agent.is_person()).then(|| plan.told(seed, place, &civs));
                    let others = seats
                        .iter()
                        .copied()
                        .filter(|&other| other != seat)
                        .collect();
                    let chair = Chair {
                        told,
                        seed,
                        place,
                        others,
                    };
                    ais[seat] = agent.build(chair).expect("checked strategy");
                    lobby[seat] = agent.row();
                }
            } else {
                let table = civvis::strategies::table(seats.len(), game.seed);
                for (seat, row) in seats.into_iter().zip(table) {
                    ais[seat] = row.build();
                    lobby[seat] = Some(row);
                }
            }
            // The site and the rating games show every player who sits where.
            civvis::strategies::announce(&lobby, &mut ais);
            (game, ais)
        } else {
            let game = Game::new_with(GameOptions {
                map_script: MapScript::Continents,
                difficulty: difficulty.clone(),
                barbarian_difficulty: "deity".to_string(),
                fixed_barbarian_level: true,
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
            let mut seat = 0;
            let ais: Vec<Box<dyn Ai + Send>> = game
                .players
                .iter()
                .map(|p| -> Box<dyn Ai + Send> {
                    if !p.is_major() {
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
            .filter(|p| p.is_major())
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
        let mut faith_turn = None;
        let mut told: Vec<usize> = Vec::new();
        let mut converter = 0;
        let mut cursor = 0;
        let journal = civvis::reasoning::Journal::recording();
        if tell {
            for ai in ais.iter_mut() {
                ai.attach_journal(journal.handle());
            }
        }
        let mut faith_trace: Vec<Value> = Vec::new();
        // TRIAL, not for merging: what each computer founder's spreaders do.
        let mut mission: Vec<Value> = Vec::new();
        let mut corps: std::collections::BTreeMap<u32, (usize, i32)> = Default::default();
        let mut turned: std::collections::BTreeSet<(usize, u32)> = Default::default();
        while game.winner.is_none() && game.turn <= game.max_turns {
            if faith_turn != Some(game.turn) {
                faith_turn = Some(game.turn);
                told.clear();
                if game.turn >= 50 {
                    let founders: Vec<usize> = majors
                        .iter()
                        .copied()
                        .filter(|pid| !game.human_seats.contains(pid))
                        .filter(|&pid| game.players[pid].religion.is_some())
                        .collect();
                    let now: std::collections::BTreeMap<u32, (usize, i32)> = game
                        .units
                        .values()
                        .filter(|unit| founders.contains(&unit.owner))
                        .filter(|unit| game.rules.units[unit.kind].class == "religious")
                        .map(|unit| (unit.id, (unit.owner, unit.charges)))
                        .collect();
                    let mut held = std::collections::BTreeSet::new();
                    for &pid in &founders {
                        let faith = game.players[pid].religion.clone().unwrap_or_default();
                        for city in game.cities.values() {
                            if game.human_seats.contains(&city.owner)
                                && game.city_religion(city) == Some(faith.as_str())
                            {
                                held.insert((pid, city.id));
                            }
                        }
                        let mine = || now.values().filter(move |(owner, _)| *owner == pid);
                        let before = || corps.iter().filter(move |(_, (owner, _))| *owner == pid);
                        let spent: i32 = before()
                            .map(|(id, (_, had))| match now.get(id) {
                                Some((_, left)) => (had - left).max(0),
                                None if *had == 1 => 1,
                                None => 0,
                            })
                            .sum();
                        let lost = before()
                            .filter(|(id, (_, had))| *had > 1 && !now.contains_key(*id))
                            .count();
                        let of = |set: &std::collections::BTreeSet<(usize, u32)>| -> Vec<u32> {
                            set.iter()
                                .filter(|(who, _)| *who == pid)
                                .map(|(_, c)| *c)
                                .collect()
                        };
                        let (had, has) = (of(&turned), of(&held));
                        mission.push(json!([
                            game.turn,
                            pid,
                            game.players[pid].faith.round() as i64,
                            mine().count(),
                            mine().map(|(_, charges)| *charges).sum::<i32>(),
                            spent,
                            lost,
                            has.iter().filter(|c| !had.contains(c)).count(),
                            had.iter().filter(|c| !has.contains(c)).count(),
                        ]));
                    }
                    corps = now;
                    turned = held;
                }
                for &pid in majors.iter().filter(|_| game.turn >= 50) {
                    if !game.human_seats.contains(&pid) && game.players[pid].religion.is_some() {
                        game.players[pid].faith += 60.0;
                    }
                }
                if let Some(entry) = holdouts(&game, &majors) {
                    if tell {
                        eprintln!("HOLD seed {seed} {entry}");
                        converter = entry[1].as_u64().unwrap_or(0) as usize;
                        told = entry[2]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|seat| seat[0].as_u64().map(|pid| pid as usize))
                            .collect();
                    }
                    faith_trace.push(entry);
                }
            }
            if !brief && observed_turn != Some(game.turn) {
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
            if told.contains(&pid) {
                tell_the_siege(&game, seed, pid, converter);
            }
            ais[pid].take_turn(&mut game, pid);
            if tell {
                let delta = journal.since(cursor);
                cursor = delta.cursor;
                for thought in delta.thoughts.iter().filter(|_| told.contains(&pid)) {
                    use civvis::reasoning::Topic;
                    if matches!(
                        thought.topic,
                        Topic::Faith | Topic::Diplomacy | Topic::Military
                    ) {
                        eprintln!(
                            "THINK seed {seed} t{turn} p{pid} {:?} {} | {}",
                            thought.topic, thought.headline, thought.detail
                        );
                    }
                }
            }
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
        let mut row = json!({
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
            "pulse": pulse, "samples": samples, "holdouts": faith_trace, "mission": mission,
            "condemned": majors.iter().map(|&pid| game.players[pid].counters.iter()
                .filter(|(name, _)| name.starts_with("condemned:"))
                .map(|(_, n)| *n).sum::<i64>()).collect::<Vec<_>>(),
            "inquisition": majors.iter().map(|&pid| game.players[pid].counters
                .get("inquisition").copied().unwrap_or(0)).collect::<Vec<_>>(),
        });
        if let Some(plan) = &roster {
            let labels = &plan.tables[&seed];
            row["roster"] = json!(labels);
            if labels
                .iter()
                .any(|label| plan.agents[label].draw().is_some())
            {
                let masks = labels.iter().enumerate().map(|(place, label)| {
                    let agent = &plan.agents[label];
                    let name = agent.draw().and_then(|_| agent.plays(seed, place).ok())?;
                    gene_mask(&name).ok()
                });
                row["drawn"] = json!(masks.collect::<Vec<Option<String>>>());
            }
            row["handicap_exempt"] = json!(majors);
            row["barbarian_difficulty"] = json!(game.barbarian_difficulty);
        }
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

#[cfg(test)]
mod tests {
    use super::{gene_mask, Agent, Chair, Game, Roster};

    fn deal() -> Roster {
        serde_json::from_str(
            r#"{
                "agents":{"a":"jack@science","b":"jack@culture"},
                "tables":{"42":["a","b"],"43":["b","a"]}
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn a_runner_can_start_inside_the_schedule() {
        let plan = deal();
        plan.check(42, 2, 2).unwrap();
        plan.check(43, 1, 2).unwrap();
        assert_eq!(plan.tables[&43], ["b", "a"]);
        assert!(plan.check(43, 2, 2).is_err());
        assert!(plan.check(42, 1, 3).is_err());
    }

    #[test]
    fn no_fallback_for_an_unknown_seat_or_misspelled_strategy() {
        let mut plan = deal();
        plan.tables.get_mut(&43).unwrap()[0] = "other".to_string();
        assert!(plan.check(42, 2, 2).is_err());
        let unknown = Agent::Named("unknown-player".into());
        plan.agents.insert("other".into(), unknown);
        assert!(plan.check(42, 2, 2).is_err());
    }

    #[test]
    fn the_lobby_shows_the_players_of_the_list_and_nobody_else() {
        let row = |agent: &str| {
            let agent: Agent = serde_json::from_str(agent).unwrap();
            agent.row().map(|row| row.id)
        };
        assert_eq!(row(r#""jack""#), Some("jack"));
        assert_eq!(row(r#""swing+converter-gets-no-pact""#), Some("swing"));
        assert_eq!(row(r#""jack@science""#), None);
        assert_eq!(row(r#"{"name":"jack","person":true}"#), None);
        assert_eq!(row(r#"{"name":"jack","level":4,"live":true}"#), None);
    }

    #[test]
    fn an_agent_takes_a_level_and_hears_who_else_of_ours_plays() {
        let plan: Roster = serde_json::from_str(
            r#"{
                "agents":{
                    "plain":"jack",
                    "deity":{"name":"jack","level":4,"live":true,"table":true},
                    "guest":{"name":"jack@culture","person":true},
                    "holy":{"name":"holy","live":true,"table":true},
                    "late":{"name":"foundry","table":true},
                    "vote":{"name":"swing","table":true}
                },
                "tables":{"7":["guest","holy","deity","late","vote","plain"]}
            }"#,
        )
        .unwrap();
        plan.check(7, 1, 6).unwrap();
        assert_eq!(plan.agents["plain"].level(), 0);
        assert_eq!(plan.agents["deity"].level(), 4);
        let civs = ["Rome", "Rome", "Kongo", "Rome", "Rome", "Rome"].map(String::from);
        assert_eq!(
            plan.told(7, 2, &civs),
            "holy,jack:no-prophet:me,foundry,swing,jack"
        );
        assert_eq!(
            plan.told(7, 1, &civs),
            "holy:me,jack:no-prophet,foundry,swing,jack"
        );
        let nobody: Agent = serde_json::from_str(r#"{"name":"nobody"}"#).unwrap();
        assert!(nobody.build(Chair::default()).is_err());
        assert!(serde_json::from_str::<Agent>(r#"{"name":"jack","bonus":4}"#).is_err());
        let army: Agent = serde_json::from_str(r#"{"name":"jack","army":true}"#).unwrap();
        assert!(army.build(Chair::default()).is_err(), "an army for no war");
    }

    /// Two neighbours leave each other alone until one of them is dealt a war.
    #[test]
    fn an_agent_dealt_a_war_attacks_a_neighbour_it_has_met() {
        let at_war = |war: &str| {
            let agent = format!(r#"{{"name":"jack","person":true{war}}}"#);
            let agent: Agent = serde_json::from_str(&agent).unwrap();
            let mut game = Game::new_full(2, 20, 14, 7_301, 60, 0, false);
            let mut seats: Vec<_> = [vec![1], vec![0]]
                .into_iter()
                .map(|others| {
                    let chair = Chair {
                        told: None,
                        seed: game.seed,
                        place: 0,
                        others,
                    };
                    agent.build(chair).unwrap()
                })
                .collect();
            while game.turn < 25 && !game.is_at_war(0, 1) {
                let pid = game.current;
                seats[pid].take_turn(&mut game, pid);
            }
            game.is_at_war(0, 1)
        };
        assert!(!at_war(""));
        assert!(at_war(r#","war":10000"#));
    }

    /// A seat that draws its settings plays others each game and in each chair, the same
    /// again when the game is played again, and the line of the game can say which.
    #[test]
    fn an_agent_can_draw_its_settings_for_each_game() {
        let genes = civvis::ai::screenable_genes();
        let drawn = |chance: f64, seed: u64, place: usize| {
            let agent = format!(r#"{{"name":"holy","draw":{chance}}}"#);
            let agent: Agent = serde_json::from_str(&agent).unwrap();
            agent.plays(seed, place).unwrap()
        };
        let switched = |name: &str| name.matches(['+', '!']).count();
        assert_eq!(drawn(0.0, 7, 1), "holy");
        assert_eq!(switched(&drawn(1.0, 7, 1)), genes.len());
        let one = drawn(0.15, 7, 1);
        assert_eq!(one, drawn(0.15, 7, 1));
        assert_ne!(one, drawn(0.15, 8, 1));
        assert_ne!(one, drawn(0.15, 7, 2));
        let share = switched(&one) as f64 / genes.len() as f64;
        assert!((0.1..0.2).contains(&share), "{share}");

        let on = |mask: &str, index: usize| {
            let digit = mask.as_bytes()[index / 4] as char;
            (digit.to_digit(16).unwrap() >> (index % 4)) & 1 == 1
        };
        for name in ["holy", one.as_str()] {
            let held = civvis::strategies::genes_on(name).unwrap().1;
            let mask = gene_mask(name).unwrap();
            assert_eq!(mask.len(), genes.len().div_ceil(4));
            for (index, gene) in genes.iter().enumerate() {
                assert_eq!(on(&mask, index), held.contains(&gene.tag), "{}", gene.tag);
            }
        }
        let odds: Agent = serde_json::from_str(r#"{"name":"holy","draw":1.5}"#).unwrap();
        assert!(odds.build(Chair::default()).is_err());
    }
}
