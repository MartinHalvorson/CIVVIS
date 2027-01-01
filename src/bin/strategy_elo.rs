//! Measure the Elo of every Civ AI Agent and of Civilization VI's difficulty
//! rungs, and publish the result where the game reads it.
//!
//! Two kinds of table are played, all of them full games:
//!
//! - **pool** tables seat the registered agents (`strategies::ROSTER`) against
//!   each other at Prince, where the rules hand nobody anything. Each round
//!   deals the whole roster out, so every agent sits equally often;
//! - **rung** tables seat the reference agent (`strategies::CIV6_REFERENCE`)
//!   alone, with the rung's shipped AI handicap, at a table of roster agents
//!   who each play on the terms a person gets at that rung. It is rated as the
//!   entrant `civ6:<rung>`. That is the table Prince itself is measured at: the
//!   reference agent with nothing added, one seat among agents. The log calls
//!   these `lone`; its older `rung` lines are the retired shape, one
//!   challenger against the rung in every other seat, which the fit no longer
//!   reads (`docs/ELO.md` has the comparison that retired it).
//!
//! Every finished table is appended to the game log, so a run that is killed
//! resumes where it stopped and a later run only adds games. The ratings are
//! then refitted from the whole log (`strategies::fit`), pinned so that Prince
//! is `strategies::PRINCE_ELO`, and written to `data/strategy_elo.json`.
//!
//! ```text
//! cargo run --features developer-tools --profile ci --bin strategy_elo -- \
//!   --games 240 --rung-games 40 --jobs 4
//! ```
//!
//! `--games` and `--rung-games` are totals the log should reach, not amounts
//! to add: running the same command twice plays nothing the second time.
//! `--fit-only` refits and republishes without playing.
//!
//! A scheduled re-rate instead adds a labelled run and keeps a window:
//!
//! ```text
//! strategy_elo --run 2026-11-23-15125c4 --add-games 480 --add-rung-games 120 \
//!   --keep-runs 4 --jobs 3
//! ```
//!
//! The run's tables continue after the newest logged index of each series
//! (`strategies::added_indices`), carry the label, and resume under it if the
//! run is killed. `--keep-runs K` then drops every table outside the newest K
//! runs (`strategies::kept_runs`), so the window tracks the genome while the
//! margin of error shrinks as runs accumulate.
//!
//! `--rungs deity,immortal` plays rung tables at those rungs only. A rung
//! whose rival wins nearly every table (Deity) learns little from each one,
//! so its margin wants more tables than its neighbours':
//!
//! ```text
//! strategy_elo --run 2026-11-23-15125c4 --rungs deity --add-rung-games 960
//! ```
//!
//! `--no-diplo` plays every table with the Diplomatic victory switched off,
//! the other five on, and keeps that rating apart from the stock one: its own
//! log (`data/strategy_elo_no_diplo_games.jsonl`) and its own published file
//! (`data/strategy_elo_no_diplo.json`), unless `--log` and `--out` name
//! others. Each logged table says which game it was (`"diplomatic"`; a line
//! without the field is from before the switch existed, a stock game), and a
//! run fits only the tables played its way. Operator 2026-11-24: "add a
//! second elo for games with diplo off. we should maintain this because diplo
//! on or off makes a big difference".
//!
//! ```text
//! strategy_elo --no-diplo --run 2026-11-24-d27f49f --add-games 480 \
//!   --add-rung-games 120 --keep-runs 5 --jobs 6
//! ```
//!
//! `--setup <name>` plays every table at one of the named setups (`SETUPS`):
//! its seats, its map and the victories that can end it, each kept apart
//! from the others in its own log (`data/strategy_elo_<name>_games.jsonl`)
//! and published file (`data/strategy_elo_<name>.json`). Operator
//! 2026-11-27: "lets add victory type cols to elo rankings ... 6p Continents
//! Online (Diplo off, Diplo on, science, culture, religion, diplomacy,
//! domination, score) , 2P Pangaea (religion off, religion on). we can elo for
//! each". A victory's own setup has that victory alone on: a table nobody
//! wins that way by the turn limit is settled on score, as every table the
//! engine leaves undecided is (`"score-at-cap"`), and the published
//! `victories` say how many were.
//!
//! ```text
//! strategy_elo --setup continents6-science --run 2026-11-27-abc1234 \
//!   --add-games 240 --jobs 6
//! ```
//!
//! `--one-seat <agent>` rates nobody: it seats that agent alone against one
//! level's rival in every other seat, the table Civilization VI deals our
//! seat, so its games won there can stand beside those won in the real game.
//! `--games` is the tables to reach at each level (`--rungs`, Prince
//! included; every level without it). `--rules` names the files of rules the
//! live seat plays on top of the strategy: without them it is another player
//! that sits down. The seat votes in the World Congress as the live seat does,
//! and the table plays its scored competitions (`OneSeat::join_as_live`). It
//! wants its own `--log`, which no fit reads and
//! `beta/research_page.py --simulated-levels` counts:
//!
//! ```text
//! strategy_elo --one-seat moonshot --setup continents6 --games 48 \
//!   --rules deploy/live-force-on.txt,deploy/lane-force-on/science.txt \
//!   --rungs prince,deity --log /tmp/moonshot.jsonl --jobs 6
//! ```
//!
//! `--add-bonus-games N` rates the strategies the site ranks with an AI's
//! bonuses too (`strategies::RATED_WITH_BONUSES`): N tables under the run's
//! label for each step from what Prince pays its own AI to Deity's bonuses
//! (`strategies::BONUS_STEPS`). Every other seat plays with that step and the
//! seats between with one step fewer, so the steps join up down to the ratings
//! without bonuses. The log calls these
//! `bonus`, the published file keeps their ratings apart (`"boosted"`), and
//! they move no other rating (`strategies::fit_beside`). Operator 2026-12-30:
//! "we should test and rank our top CIVVIS strategies at higher cheat levels
//! too".
//!
//! ```text
//! strategy_elo --setup continents6 --run 2026-12-30-abc1234 \
//!   --add-bonus-games 240 --jobs 6
//! ```
//!
//! `--list` plays nothing: it prints the tables the same command would play,
//! a stretch of one series to a line, as the arguments that play it. With
//! those (`--series <pool or a rung> --start-seed S --games N`) the tables go
//! to standard output, as the log would have held them, and nothing is logged
//! or fitted. A series' seeds count up with its indices, so any part of a
//! stretch is a stretch: `tools/elo_run.py play --hosted` has them played on
//! GitHub's runners and adds the rows to the log here.
//!
//! `continents6-no-diplo-religion` has the Diplomatic and the Religious
//! victory both off, the third kind of 6P Continents game the tournaments
//! play (T11's "no diplo or religion") and the third of Home's non-cheating
//! tables (operator 2026-12-06: "a third noncheating new table with 6P
//! continents no diplo no religion").
use civvis::ai::{Ai, BasicAi};
use civvis::game::VictoryConditions;
use civvis::game::{Action, Game, GameOptions};
use civvis::game_elo;
use civvis::parallel;
use civvis::setup::{MapScript, MapSize};
use civvis::strategies::{
    self, Table, BONUS_STEPS, CIV6_REFERENCE, CIV6_RUNGS, MARGIN_Z, PRINCE, PRINCE_ELO, ROSTER,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

const DEFAULT_LOG: &str = "data/strategy_elo_games.jsonl";
const DEFAULT_OUT: &str = "data/strategy_elo.json";
/// Where `--no-diplo` logs and publishes, unless `--log` and `--out` say.
const NO_DIPLO_LOG: &str = "data/strategy_elo_no_diplo_games.jsonl";
const NO_DIPLO_OUT: &str = "data/strategy_elo_no_diplo.json";
/// The gene screen's speed and its turn limit, so a rating describes the same
/// length of game the genes were priced in.
const SPEED: &str = "online";
const DEFAULT_TURNS: u32 = 250;
/// The Barbarians' rung at every table: Deity, the gene screen's own
/// (`SCREEN_BARBARIAN_DIFFICULTY` in `gene_screen.rs`), whatever rung the
/// majors play. Operator, 2026-12-13: "our self-play tournaments should
/// increasingly reflect high-level deity gameplay. the barbarians at least
/// should reflect deity barbarians." Until then a table took the engine's
/// default for a normal game, Emperor, so an agent was rated against weaker
/// Barbarians than the genes it plays were priced against. Each logged table
/// says which it met (`"barbarians"`; a line without the field met Emperor's).
const TABLE_BARBARIANS: &str = "deity";
const BOOTSTRAP_ROUNDS: usize = 200;

/// A setup the ratings are measured at (`--setup`): how many seat a table,
/// on which map, and which victories can end it, in `VictoryConditions`'
/// order (Science, Culture, Religious, Diplomatic, Domination, Score).
struct Setup {
    name: &'static str,
    players: usize,
    map: MapScript,
    victories: [bool; 6],
}

const EVERY: [bool; 6] = [true; 6];
const fn only(at: usize) -> [bool; 6] {
    let mut on = [false; 6];
    on[at] = true;
    on
}
const fn but(at: usize) -> [bool; 6] {
    let mut on = [true; 6];
    on[at] = false;
    on
}
const fn but_two(at: usize, also: usize) -> [bool; 6] {
    let mut on = but(at);
    on[also] = false;
    on
}

/// The ratings Tournaments shows, a column each: 6P Continents Online with
/// every victory on, with the Diplomatic victory off, with the Diplomatic
/// and the Religious victory off, and with each victory alone; 2P Pangaea
/// with the Religious victory on and off.
const SETUPS: [Setup; 11] = [
    Setup {
        name: "continents6",
        players: 6,
        map: MapScript::Continents,
        victories: EVERY,
    },
    Setup {
        name: "continents6-no-diplo",
        players: 6,
        map: MapScript::Continents,
        victories: but(3),
    },
    Setup {
        name: "continents6-no-diplo-religion",
        players: 6,
        map: MapScript::Continents,
        victories: but_two(3, 2),
    },
    Setup {
        name: "continents6-science",
        players: 6,
        map: MapScript::Continents,
        victories: only(0),
    },
    Setup {
        name: "continents6-culture",
        players: 6,
        map: MapScript::Continents,
        victories: only(1),
    },
    Setup {
        name: "continents6-religion",
        players: 6,
        map: MapScript::Continents,
        victories: only(2),
    },
    Setup {
        name: "continents6-diplomacy",
        players: 6,
        map: MapScript::Continents,
        victories: only(3),
    },
    Setup {
        name: "continents6-domination",
        players: 6,
        map: MapScript::Continents,
        victories: only(4),
    },
    Setup {
        name: "continents6-score",
        players: 6,
        map: MapScript::Continents,
        victories: only(5),
    },
    Setup {
        name: "pangaea2",
        players: 2,
        map: MapScript::Pangaea,
        victories: EVERY,
    },
    Setup {
        name: "pangaea2-no-religion",
        players: 2,
        map: MapScript::Pangaea,
        victories: but(2),
    },
];

fn victory_conditions(on: [bool; 6]) -> VictoryConditions {
    VictoryConditions {
        science: on[0],
        culture: on[1],
        religious: on[2],
        diplomatic: on[3],
        domination: on[4],
        score: on[5],
    }
}

struct Options {
    players: usize,
    turns: u32,
    seed: u64,
    jobs: usize,
    games: usize,
    rung_games: usize,
    /// Tables a labelled run adds to the pool and to each rung.
    add_games: usize,
    add_rung_games: usize,
    /// Tables a labelled run adds to each step of the bonus series.
    add_bonus_games: usize,
    /// The label every table this run plays carries.
    run: Option<String>,
    /// Runs the window keeps; 0 keeps the whole log.
    keep_runs: usize,
    /// The rungs this run plays rung tables at; `None` is every rung.
    rungs: Option<Vec<String>>,
    log: String,
    out: String,
    fit_only: bool,
    /// The agent seated as every rung's rivals. Anything but the published
    /// reference is a calibration run and wants its own `--out`.
    reference: String,
    /// Whether the Diplomatic victory can end a table (`--no-diplo` switches
    /// it off). The other five victories are always on.
    diplomatic: bool,
    /// The named setup this run plays (`--setup`), or none: the stock tables,
    /// on the default map, with `diplomatic` the one switch.
    setup: Option<&'static Setup>,
    /// The agent that meets a level's rival in every other seat
    /// (`--one-seat`), or none: a run that rates.
    one_seat: Option<OneSeat>,
}

/// The agent `--one-seat` seats: a roster agent and the rules switched on
/// over its own (`--rules`).
struct OneSeat {
    id: String,
    rules: Vec<&'static str>,
}

impl OneSeat {
    fn build(&self) -> Box<dyn Ai + Send> {
        let mut name = self.id.clone();
        for tag in &self.rules {
            name.push('+');
            name.push_str(tag);
        }
        let (seat, _) =
            strategies::planner_named(&name).expect("a planner of the roster and registered rules");
        Box::new(seat)
    }

    /// What Civilization VI gives the live seat's game and the simulator
    /// leaves off: the host's own moves with its ballots, once the rivals
    /// have cast theirs (`Game::congress_host_joiners`).
    fn join_as_live(game: &mut Game, plan: &Plan) {
        game.congress_host_joiners
            .extend(plan.challengers.iter().copied());
    }
}

/// The rules a list names, one a word, `#` to the line's end a note: the form
/// of `deploy/live-force-on.txt` and `deploy/lane-force-on/`. A host-only rule
/// reads what only Civilization VI has, and is left out.
fn listed_rules(text: &str) -> Result<Vec<&'static str>, String> {
    let mut rules = Vec::new();
    for word in text
        .lines()
        .map(|line| line.split('#').next().unwrap_or(""))
        .flat_map(|line| line.split(|c: char| c == ',' || c.is_whitespace()))
        .filter(|word| !word.is_empty())
    {
        let gene = civvis::ai::gene(word).ok_or_else(|| format!("no rule named {word}"))?;
        if !gene.host_only() && !rules.contains(&gene.tag) {
            rules.push(gene.tag);
        }
    }
    Ok(rules)
}

fn text(args: &[String], key: &str) -> Option<String> {
    let at = args.iter().position(|arg| arg == key)?;
    args.get(at + 1).cloned()
}

fn number(args: &[String], key: &str, default: u64) -> u64 {
    match text(args, key) {
        None => default,
        Some(value) => value.parse().unwrap_or_else(|_| {
            eprintln!("{key} wants a whole number, not {value:?}");
            std::process::exit(2);
        }),
    }
}

/// One table to play.
#[derive(Clone)]
struct Plan {
    kind: &'static str,
    rung: String,
    /// Position in its own series, which is what makes a resumed run pick the
    /// same tables an uninterrupted one would have.
    index: usize,
    seed: u64,
    /// The ledger key in each major seat.
    seats: Vec<String>,
    /// The seats that play on the human's terms: every seat but the rung's
    /// own on a rung table, none at the pool.
    challengers: Vec<usize>,
    /// The bonuses each seat plays with on a bonus table, in steps of yields
    /// over none (`strategies::BONUS_STEPS`); empty on the others, whose seats
    /// play the rung's.
    bonuses: Vec<usize>,
}

/// What a rung table is logged as: the rung's rival alone among agents.
const RUNG_KIND: &str = "lone";
/// The retired shape's lines, still in logs written before 2026-11-22: one
/// challenger against the rung in every other seat. Not fitted, and not
/// counted when a series looks for where its indices end.
const RETIRED_RUNG_KIND: &str = "rung";
/// What a table of strategies with an AI's bonuses is logged as. Its `rung` is
/// the higher of its two steps, and `bonuses` says what each seat had, in
/// steps of yields over none (`strategies::BONUS_STEPS`).
const BONUS_KIND: &str = "bonus";
/// What keeps the bonus tables' deals and world seeds clear of the pool's and
/// the rungs', which end below ten million over the run's seed.
const BONUS_SERIES: u64 = 20_000_000;
/// The bonus series' names on the command line: this and the rung.
const BONUS_PREFIX: &str = "bonus-";
/// What `--one-seat` logs a table as: one agent, and the level's rival in
/// every other seat. No fit reads it.
const ONE_SEAT_KIND: &str = "one-seat";
/// How the one seat's World Congress was played: as the live seat's
/// (`OneSeat::join_as_live`). A table logged before 2026-12-23 19:00Z does not
/// say so: its seat never voted, and won nothing by Diplomacy.
const LIVE_CONGRESS: &str = "live";
/// What keeps a rung's deals and world seeds clear of the retired series at
/// the same rung. Far past any index a series reaches.
const LONE_SERIES: u64 = 500_000;

/// The `index`th pool table: a hand of the roster (`strategies::dealt`), so
/// every agent sits equally often and no table holds one agent twice.
fn pool_plan(options: &Options, index: usize) -> Plan {
    let seats = strategies::dealt(options.seed, index, options.players)
        .into_iter()
        .map(str::to_string)
        .collect();
    Plan {
        kind: "pool",
        rung: PRINCE.to_string(),
        index,
        seed: options.seed.wrapping_add(index as u64),
        seats,
        challengers: Vec::new(),
        bonuses: Vec::new(),
    }
}

/// The rung whose AI has the bonuses `step` steps over none.
fn rung_of_step(step: usize) -> &'static str {
    let prince = CIV6_RUNGS.iter().position(|(id, _)| *id == PRINCE);
    CIV6_RUNGS[prince.expect("Prince is a rung") + step - 1].0
}

/// The `index`th table that rates `step`: strategies with that many steps of
/// an AI's bonuses among strategies with one fewer
/// (`strategies::dealt_with_bonuses`).
fn bonus_plan(options: &Options, step: usize, index: usize) -> Plan {
    let series = options
        .seed
        .wrapping_add(BONUS_SERIES + 1_000_000 * (step as u64 - 1));
    let (seats, bonuses) = strategies::dealt_with_bonuses(series, step, index, options.players)
        .into_iter()
        .map(|(id, bonus)| (id.to_string(), bonus))
        .unzip();
    Plan {
        kind: BONUS_KIND,
        rung: rung_of_step(step).to_string(),
        index,
        seed: series.wrapping_add(index as u64),
        seats,
        challengers: Vec::new(),
        bonuses,
    }
}

/// The `index`th table at `rung`: the rung's rival sits alone, its seat
/// moving round the table, and a hand of the roster takes every other seat on
/// the human's terms.
fn rung_plan(options: &Options, rung_order: usize, rung: &str, index: usize) -> Plan {
    let alone = index % options.players;
    let series = options
        .seed
        .wrapping_add(1_000_000 * (rung_order as u64 + 1))
        .wrapping_add(LONE_SERIES);
    let mut hand = strategies::dealt(series, index, options.players - 1).into_iter();
    let seats = (0..options.players)
        .map(|seat| {
            if seat == alone {
                strategies::rung_key(rung)
            } else {
                hand.next().expect("a hand fills the table").to_string()
            }
        })
        .collect();
    Plan {
        kind: RUNG_KIND,
        rung: rung.to_string(),
        index,
        seed: series.wrapping_add(index as u64),
        seats,
        challengers: (0..options.players).filter(|seat| *seat != alone).collect(),
        bonuses: Vec::new(),
    }
}

/// The `index`th table of `--one-seat`: the agent on a person's terms, its
/// seat moving round the table, and the level's rival in every other. Two
/// agents meet the same worlds.
fn one_seat_plan(
    options: &Options,
    rung_order: usize,
    rung: &str,
    agent: &str,
    index: usize,
) -> Plan {
    let own = index % options.players;
    let series = options
        .seed
        .wrapping_add(1_000_000 * (rung_order as u64 + 1))
        .wrapping_add(LONE_SERIES);
    Plan {
        kind: ONE_SEAT_KIND,
        rung: rung.to_string(),
        index,
        seed: series.wrapping_add(index as u64),
        seats: (0..options.players)
            .map(|seat| {
                if seat == own {
                    agent.to_string()
                } else {
                    strategies::rung_key(rung)
                }
            })
            .collect(),
        challengers: vec![own],
        bonuses: Vec::new(),
    }
}

/// The options that say which tables a run plays, or where they go: `--list`
/// leaves them out of a stretch, which says the first and sends the rows to
/// standard output. Each but `--list` has a value.
const NOT_IN_A_STRETCH: [&str; 10] = [
    "--add-games",
    "--add-bonus-games",
    "--add-rung-games",
    "--games",
    "--rung-games",
    "--rungs",
    "--keep-runs",
    "--jobs",
    "--log",
    "--out",
];

/// What a series is called on the command line: its rung, the bonuses it
/// rates, or the pool.
fn series_name(plan: &Plan) -> String {
    match plan.kind {
        "pool" => "pool".to_string(),
        BONUS_KIND => format!("{BONUS_PREFIX}{}", plan.rung),
        _ => plan.rung.clone(),
    }
}

/// `series` as the arguments that play it, a line for each stretch of tables
/// whose seeds follow one another (`--list`).
fn stretches(args: &[String], series: &[Vec<Plan>]) -> Vec<String> {
    let mut shape = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if NOT_IN_A_STRETCH.contains(&word.as_str()) {
            words.next();
        } else if word != "--list" {
            shape.push(word.as_str());
        }
    }
    let shape = shape.join(" ");
    series
        .iter()
        .flat_map(|plans| plans.chunk_by(|a, b| a.seed + 1 == b.seed))
        .map(|run| {
            format!(
                "{shape} --series {} --start-seed {} --games {}",
                series_name(&run[0]),
                run[0].seed,
                run.len()
            )
            .trim_start()
            .to_string()
        })
        .collect()
}

/// The `games` tables of the series `name` from the one with seed `first` on.
fn stretch(options: &Options, name: &str, first: u64, games: usize) -> Result<Vec<Plan>, String> {
    let order = CIV6_RUNGS.iter().position(|(id, _)| *id == name);
    let bonus = name.strip_prefix(BONUS_PREFIX).and_then(|rung| {
        BONUS_STEPS
            .into_iter()
            .find(|step| rung_of_step(*step) == rung)
    });
    let at = |index: usize| match (bonus, order) {
        (Some(step), _) => bonus_plan(options, step, index),
        (None, Some(order)) => rung_plan(options, order, name, index),
        (None, None) => pool_plan(options, index),
    };
    if name != "pool" && bonus.is_none() && (order.is_none() || name == PRINCE) {
        return Err(format!(
            "--series wants pool, a rung other than {PRINCE} or {BONUS_PREFIX} and one from it up, not {name:?}"
        ));
    }
    let start = first
        .checked_sub(at(0).seed)
        .ok_or_else(|| format!("--series {name} starts at seed {}", at(0).seed))?
        as usize;
    Ok((start..start + games).map(at).collect())
}

/// Whether this run plays tables at `rung`: never at the pin, which the pool
/// measures, and only at the rungs `--rungs` names when it is given.
fn plays(options: &Options, rung: &str) -> bool {
    rung != PRINCE
        && options
            .rungs
            .as_ref()
            .is_none_or(|rungs| rungs.iter().any(|named| named == rung))
}

fn agent_for(options: &Options, key: &str) -> Box<dyn Ai + Send> {
    if let Some(seat) = options.one_seat.as_ref().filter(|seat| seat.id == key) {
        return seat.build();
    }
    let id = if key.starts_with("civ6:") {
        options.reference.as_str()
    } else {
        key
    };
    strategies::find(id)
        .unwrap_or_else(|| panic!("no agent named {id}"))
        .build()
}

/// Whether every major at the table plans on what its civilization can see:
/// what each logged table says of itself (`"fog_honest"`; a line without the
/// field is from before 2026-12-13, when a table's agents planned on the
/// whole board). The agents come that way (`PlayerStrategy::build`); this is
/// the read-back, taken from the agents seated rather than assumed.
fn seats_plan_through_fog(game: &Game, fleet: &[Box<dyn Ai + Send>]) -> bool {
    game.players
        .iter()
        .zip(fleet)
        .filter(|(player, _)| player.is_major())
        .all(|(_, agent)| agent.uses_player_observation())
}

/// The game one table is: the size's own map, Online speed, the plan's rung
/// for the majors and `TABLE_BARBARIANS` for the Barbarians. Its civilizations
/// are drawn from the seed, as a lobby draws them. Until 2026-12-25 every table
/// seated the roster's first ones in their order, and the first of them won a
/// third of the six-player tables.
fn table_setup(options: &Options, plan: &Plan) -> GameOptions {
    let size = MapSize::for_players(options.players);
    let mut setup = GameOptions::new(
        options.players,
        size.width,
        size.height,
        plan.seed,
        options.turns,
        size.default_city_states,
    );
    setup.speed = SPEED.to_string();
    setup.randomize_civs = true;
    // A bonus table is a Prince table, where the rules hand nobody anything,
    // and each seat has the bonuses it was dealt.
    setup.difficulty = if plan.bonuses.is_empty() {
        plan.rung.clone()
    } else {
        PRINCE.to_string()
    };
    // Its place on the scale of cheating, where Prince's own AI is at 0 too:
    // `opened` tells that one from a seat with none.
    let place = |step: &usize| step.saturating_sub(1);
    setup.seat_cheat_levels = plan.bonuses.iter().map(place).enumerate().collect();
    setup.barbarian_difficulty = TABLE_BARBARIANS.to_string();
    setup.fixed_barbarian_level = true;
    setup.victory_conditions.diplomatic = options.diplomatic;
    if let Some(named) = options.setup {
        setup.map_script = named.map;
        setup.victory_conditions = victory_conditions(named.victories);
    }
    setup.human_seats.extend(plan.challengers.iter().copied());
    setup
}

/// The agents at one table: the plan's for the majors, the game's own script
/// for the city-states and the Barbarians.
fn seated(options: &Options, plan: &Plan, game: &Game) -> Vec<Box<dyn Ai + Send>> {
    let mut fleet: Vec<Box<dyn Ai + Send>> = game
        .players
        .iter()
        .map(|player| -> Box<dyn Ai + Send> {
            if !player.is_major() {
                Box::new(BasicAi::new())
            } else {
                agent_for(options, &plan.seats[player.id])
            }
        })
        .collect();
    let rows: Vec<_> = plan.seats.iter().map(|key| strategies::find(key)).collect();
    strategies::announce(&rows, &mut fleet);
    fleet
}

/// The table before its first turn. A seat with one step of bonuses is paid
/// what Prince pays its own AI, which the engine marks on the player
/// (`Game::ai_handicap_spec`); Prince adds no unit at the start.
fn opened(options: &Options, plan: &Plan) -> Game {
    let mut game = Game::new_with(table_setup(options, plan));
    let prince = game.rules.difficulties[PRINCE].order + 1;
    for (seat, step) in plan.bonuses.iter().enumerate() {
        if *step == 1 {
            game.players[seat].observed_bonus_difficulty = Some(prince);
        }
    }
    game
}

fn play(options: &Options, plan: &Plan) -> Value {
    let mut game = opened(options, plan);
    if options.one_seat.is_some() {
        OneSeat::join_as_live(&mut game, plan);
    }
    let majors: Vec<usize> = game
        .players
        .iter()
        .filter(|player| player.is_major())
        .map(|player| player.id)
        .collect();
    assert_eq!(
        majors,
        (0..options.players).collect::<Vec<_>>(),
        "the major seats are the first player ids"
    );
    let mut fleet = seated(options, plan, &game);

    let fog_honest = seats_plan_through_fog(&game, &fleet);
    // A fog-honest seat deliberates from what it last saw (`ai::run_game`).
    game.set_fog_memory(fog_honest);
    for _ in 0..options.turns + 5 {
        if game.winner.is_some() {
            break;
        }
        for (pid, agent) in fleet.iter_mut().enumerate() {
            if game.winner.is_some() {
                break;
            }
            agent.take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
        }
    }

    let scores: Vec<i64> = majors.iter().map(|pid| game.score(*pid)).collect();
    // The engine awards the turn limit on score itself. A table it left
    // undecided is settled the same way rather than thrown away, and says so.
    let (winner, victory) = match game.winner {
        Some(pid) if pid < options.players => (
            pid,
            game.victory_type
                .clone()
                .unwrap_or_else(|| "unknown".to_string()),
        ),
        _ => {
            let best = (0..options.players)
                .filter(|pid| game.players[*pid].alive)
                .max_by_key(|pid| scores[*pid])
                .unwrap_or(0);
            (best, "score-at-cap".to_string())
        }
    };
    let finish = game_elo::finishes(&game);
    let mut line = json!({
        "kind": plan.kind,
        "rung": plan.rung,
        "index": plan.index,
        "seed": plan.seed,
        "players": options.players,
        "turns": options.turns,
        "reference": options.reference,
        "diplomatic": options.diplomatic,
        "setup": options.setup.map(|named| named.name),
        "barbarians": game.barbarian_difficulty,
        "fog_honest": fog_honest,
        "seats": plan.seats,
        "civs": civilizations(&game, options.players),
        "challengers": plan.challengers,
        "winner": winner,
        "victory": victory,
        "end_turn": game.turn,
        "scores": scores,
        // How many of the others each seat finished ahead of, as a share: a table has one
        // winner, and this says something of everybody (`tools/game_elo/form.py`).
        "finish": majors.iter().map(|pid| finish.get(pid)).collect::<Vec<_>>(),
    });
    if !plan.bonuses.is_empty() {
        line["bonuses"] = json!(plan.bonuses);
    }
    line
}

/// The civilization in each major seat.
fn civilizations(game: &Game, majors: usize) -> Vec<String> {
    let seats = game.players.iter().take(majors);
    seats.map(|player| player.civ.clone()).collect()
}

/// Log lines this run's settings can be rated with. A table played at another
/// size or length is a different instrument, and so is one played with the
/// Diplomatic victory switched the other way (a line from before the switch
/// was logged is a stock game, every victory on), a rung table whose rival
/// was another reference agent, or one of the retired shape. A pool table
/// never seats the reference as such, so it survives a change of reference,
/// and neither does a bonus table.
/// A log with tables whose civilizations were drawn (they name them) rates
/// those alone: the ones before seated the same few at every table.
fn read_log(options: &Options) -> Vec<Value> {
    let Ok(body) = std::fs::read_to_string(&options.log) else {
        return Vec::new();
    };
    let mut lines: Vec<Value> = body
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|line| {
            line["players"].as_u64() == Some(options.players as u64)
                && line["turns"].as_u64() == Some(options.turns as u64)
                && line["diplomatic"].as_bool().unwrap_or(true) == options.diplomatic
                && line["setup"].as_str() == options.setup.map(|named| named.name)
                && line["kind"] != RETIRED_RUNG_KIND
                && (line["kind"] == "pool"
                    || line["kind"] == BONUS_KIND
                    || line["reference"].as_str() == Some(options.reference.as_str()))
        })
        .collect();
    if lines.iter().any(|line| line["civs"].is_array()) {
        lines.retain(|line| line["civs"].is_array());
    }
    lines
}

fn known(key: &str) -> bool {
    ROSTER.iter().any(|row| row.id == key)
        || CIV6_RUNGS
            .iter()
            .any(|(rung, _)| strategies::rung_key(rung) == key)
}

/// The entrants a logged bonus table seated: each seat's strategy and its
/// steps of bonuses. `None` for a table that does not say, or that names an
/// agent no longer rated.
fn bonus_seats(line: &Value) -> Option<Vec<(String, usize)>> {
    let seats = line["seats"].as_array()?;
    let bonuses = line["bonuses"].as_array()?;
    if seats.len() != bonuses.len() {
        return None;
    }
    let entrant = |(seat, bonus): (&Value, &Value)| {
        let (id, step) = (seat.as_str()?, bonus.as_u64()? as usize);
        (known(id) && (step == 0 || BONUS_STEPS.contains(&step))).then(|| (id.to_string(), step))
    };
    seats.iter().zip(bonuses).map(entrant).collect()
}

/// The strategies rated with an AI's bonuses (`"boosted"` in the published
/// file), or nothing while no bonus table is logged: by strategy and then by
/// place on the scale of cheating, 1 at King's bonuses to 4 at Deity's. What
/// Prince pays its own AI is fitted and not listed: that is no place of its
/// own on the scale. `index`, `base` and `elo` are the rated tables without
/// bonuses and their fit, which stays as it is (`strategies::fit_beside`).
fn boosted(
    options: &Options,
    lines: &[Value],
    index: &BTreeMap<String, usize>,
    base: &[Table],
    elo: &[f64],
    anchor: usize,
    anchor_won: u32,
) -> Value {
    let mut entrants: BTreeMap<(String, usize), usize> = BTreeMap::new();
    let mut tables = Vec::new();
    let mut runs: Vec<(String, usize)> = Vec::new();
    // The steps that lost a table to a seat with one step fewer.
    let mut beaten: BTreeSet<usize> = BTreeSet::new();
    for line in lines {
        let Some((seated, winner)) = bonus_seats(line).zip(line["winner"].as_u64()) else {
            continue;
        };
        let winner = winner as usize;
        // A strategy without bonuses is held at its rating, so it needs one.
        let held = |(id, step): &(String, usize)| *step > 0 || index.contains_key(id);
        if seated.len() != options.players || winner >= seated.len() || !seated.iter().all(held) {
            continue;
        }
        let top = seated.iter().map(|(_, step)| *step).max().unwrap_or(0);
        if seated[winner].1 < top {
            beaten.insert(top);
        }
        let seats = seated
            .into_iter()
            .map(|(id, step)| match step {
                0 => index[&id],
                _ => {
                    let next = index.len() + entrants.len();
                    *entrants.entry((id, step)).or_insert(next)
                }
            })
            .collect();
        tables.push(Table { seats, winner });
        count_run(&mut runs, line);
    }
    if tables.is_empty() {
        return Value::Null;
    }
    let all = index.len() + entrants.len();
    let mut peers = vec![0; entrants.len()];
    for ((_, step), at) in &entrants {
        peers[at - index.len()] = *step;
    }
    let placed = strategies::fit_beside(elo, &peers, &tables);
    let sd = strategies::bootstrap_sd_beside(
        index.len(),
        base,
        &peers,
        &tables,
        anchor,
        BOOTSTRAP_ROUNDS,
        options.seed,
    );
    let (sat, won) = tally(all, &tables);
    let mut ratings: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    for ((id, step), at) in entrants {
        if step < 2 {
            continue;
        }
        // A step that never lost to the one below says how far above it is at
        // least, and so does every step over it.
        let placed_from = if (1..=step).all(|under| beaten.contains(&under)) {
            anchor_won
        } else {
            0
        };
        ratings.entry(id).or_default().insert(
            (step - 1).to_string(),
            rating(
                placed[at] - elo[anchor],
                sd[at],
                sat[at],
                won[at],
                placed_from,
            ),
        );
    }
    json!({ "tables": tables.len(), "runs": run_list(&runs), "ratings": ratings })
}

/// Count a table to the run that played it, oldest run first.
fn count_run(runs: &mut Vec<(String, usize)>, line: &Value) {
    let run = line["run"].as_str().unwrap_or("");
    match runs.iter_mut().find(|(label, _)| label == run) {
        Some((_, count)) => *count += 1,
        None => runs.push((run.to_string(), 1)),
    }
}

fn run_list(runs: &[(String, usize)]) -> Vec<Value> {
    runs.iter()
        .map(|(run, count)| json!({"run": run, "tables": count}))
        .collect()
}

/// How many tables each entrant sat at, and how many it won.
fn tally(entrants: usize, tables: &[Table]) -> (Vec<u32>, Vec<u32>) {
    let mut sat = vec![0_u32; entrants];
    let mut won = vec![0_u32; entrants];
    for table in tables {
        let seen: std::collections::BTreeSet<usize> = table.seats.iter().copied().collect();
        for seat in seen {
            sat[seat] += 1;
        }
        won[table.seats[table.winner]] += 1;
    }
    (sat, won)
}

fn round(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// An entrant as the published file has it, `above` the anchor by so much.
fn rating(above: f64, sd: f64, sat: u32, won: u32, anchor_won: u32) -> Value {
    json!({
        "elo": round(above + PRINCE_ELO),
        "sd": round(sd),
        // The 95% margin of error the rating is listed with.
        "margin95": (MARGIN_Z * sd).round(),
        "games": sat,
        "wins": won,
        "bound": strategies::bound(sat, won, anchor_won),
    })
}

fn publish(options: &Options) {
    let (bonus_lines, lines): (Vec<Value>, Vec<Value>) = read_log(options)
        .into_iter()
        .partition(|line| line["kind"] == BONUS_KIND);
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut tables = Vec::new();
    // The runs the window holds, oldest first, with their rated tables.
    let mut runs: Vec<(String, usize)> = Vec::new();
    let mut victories: BTreeMap<String, u32> = BTreeMap::new();
    for line in &lines {
        let seats: Vec<String> = line["seats"]
            .as_array()
            .map(|seats| {
                seats
                    .iter()
                    .filter_map(|seat| seat.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let Some(winner) = line["winner"].as_u64().map(|seat| seat as usize) else {
            continue;
        };
        // An agent that has since left the roster takes its tables with it.
        if seats.len() != options.players
            || winner >= seats.len()
            || !seats.iter().all(|s| known(s))
        {
            continue;
        }
        let seats = seats
            .iter()
            .map(|key| {
                let next = index.len();
                *index.entry(key.clone()).or_insert(next)
            })
            .collect();
        *victories
            .entry(line["victory"].as_str().unwrap_or("unknown").to_string())
            .or_default() += 1;
        tables.push(Table { seats, winner });
        count_run(&mut runs, line);
    }
    let reference = options.reference.as_str();
    let Some(&anchor) = index.get(reference) else {
        eprintln!("no rated table seats the reference agent {reference} yet; nothing published");
        return;
    };
    let elo = strategies::fit(index.len(), &tables);
    let sd = strategies::bootstrap_sd(index.len(), &tables, anchor, BOOTSTRAP_ROUNDS, options.seed);
    let (sat, won) = tally(index.len(), &tables);
    let mut ratings = BTreeMap::new();
    for (key, at) in &index {
        ratings.insert(
            key.clone(),
            rating(
                elo[*at] - elo[anchor],
                sd[*at],
                sat[*at],
                won[*at],
                won[anchor],
            ),
        );
    }
    // Prince's rivals are the reference agent with nothing added: one entrant
    // under two names.
    ratings.insert(strategies::rung_key(PRINCE), ratings[reference].clone());
    // The ladder a person is shown, once every rung has been played.
    let rungs: Vec<&Value> = CIV6_RUNGS
        .iter()
        .filter_map(|(rung, _)| ratings.get(&strategies::rung_key(rung)))
        .collect();
    let mut ladder = BTreeMap::new();
    if rungs.len() == CIV6_RUNGS.len() {
        let measured: Vec<f64> = rungs
            .iter()
            .map(|r| r["elo"].as_f64().unwrap_or(0.0))
            .collect();
        let weight: Vec<f64> = rungs
            .iter()
            .map(|r| r["games"].as_f64().unwrap_or(0.0))
            .collect();
        let pin = CIV6_RUNGS
            .iter()
            .position(|(rung, _)| *rung == PRINCE)
            .unwrap_or(0);
        for ((rung, _), elo) in CIV6_RUNGS
            .iter()
            .zip(strategies::monotone_ladder(&measured, &weight, pin))
        {
            ladder.insert(rung.to_string(), round(elo));
        }
    }
    let boosted = boosted(
        options,
        &bonus_lines,
        &index,
        &tables,
        &elo,
        anchor,
        won[anchor],
    );
    let mut file = json!({
        "protocol": 1,
        "prince_elo": PRINCE_ELO,
        "reference": reference,
        "players": options.players,
        "turns": options.turns,
        "speed": SPEED,
        // Whether the Diplomatic victory could end these tables.
        "diplomatic": options.diplomatic,
        // The named setup, its map and the victories that could end a table.
        "setup": options.setup.map(|named| named.name),
        "map": options.setup.map(|named| named.map.id()),
        "victory_conditions": options.setup.map(|named| {
            VictoryConditions::NAMES
                .iter()
                .zip(named.victories)
                .filter(|(_, on)| *on)
                .map(|(name, _)| *name)
                .collect::<Vec<_>>()
        }),
        "tables": tables.len(),
        "runs": run_list(&runs),
        "victories": victories,
        "ladder": ladder,
        "ratings": ratings,
    });
    if !boosted.is_null() {
        file["boosted"] = boosted;
    }
    let mut body = serde_json::to_string_pretty(&file).expect("ratings serialise");
    body.push('\n');
    std::fs::write(&options.out, body).expect("the ratings file is writable");

    let mut rows: Vec<(&String, &Value)> = ratings.iter().collect();
    rows.sort_by(|a, b| {
        b.1["elo"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&a.1["elo"].as_f64().unwrap_or(0.0))
    });
    println!(
        "{} rated tables{} -> {}",
        tables.len(),
        if options.diplomatic {
            ""
        } else {
            ", Diplomatic victory off"
        },
        options.out
    );
    println!("ladder: {}", json!(ladder));
    println!(
        "{:<18} {:>6} {:>5} {:>5} {:>6} {:>5}",
        "entrant", "elo", "sd", "±95%", "tables", "wins"
    );
    for (key, row) in rows {
        println!(
            "{:<18} {:>6.0} {:>5.0} {:>5.0} {:>6} {:>5}",
            key,
            row["elo"].as_f64().unwrap_or(0.0),
            row["sd"].as_f64().unwrap_or(0.0),
            row["margin95"].as_f64().unwrap_or(0.0),
            row["games"],
            row["wins"]
        );
    }
    for (id, steps) in file["boosted"]["ratings"].as_object().into_iter().flatten() {
        for (step, row) in steps.as_object().into_iter().flatten() {
            println!(
                "{:<18} {:>6} {:>5} {:>5} {:>6} {:>5}",
                format!("{id} +{step}"),
                row["elo"],
                row["sd"],
                row["margin95"],
                row["games"],
                row["wins"]
            );
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let setup = text(&args, "--setup").map(|name| {
        SETUPS
            .iter()
            .find(|named| named.name == name)
            .unwrap_or_else(|| {
                let names: Vec<&str> = SETUPS.iter().map(|named| named.name).collect();
                eprintln!("--setup wants one of {}, not {name:?}", names.join(", "));
                std::process::exit(2);
            })
    });
    if setup.is_some()
        && (args.iter().any(|arg| arg == "--no-diplo") || text(&args, "--players").is_some())
    {
        eprintln!("--setup names its own seats and victories: leave out --players and --no-diplo");
        std::process::exit(2);
    }
    let diplomatic = match setup {
        Some(named) => named.victories[3],
        None => !args.iter().any(|arg| arg == "--no-diplo"),
    };
    let named_log = setup.map(|named| {
        format!(
            "data/strategy_elo_{}_games.jsonl",
            named.name.replace('-', "_")
        )
    });
    let named_out =
        setup.map(|named| format!("data/strategy_elo_{}.json", named.name.replace('-', "_")));
    let (log, out) = match (&named_log, &named_out) {
        (Some(log), Some(out)) => (log.as_str(), out.as_str()),
        _ if diplomatic => (DEFAULT_LOG, DEFAULT_OUT),
        _ => (NO_DIPLO_LOG, NO_DIPLO_OUT),
    };
    let options = Options {
        players: match setup {
            Some(named) => named.players,
            None => number(&args, "--players", 4).clamp(2, ROSTER.len() as u64) as usize,
        },
        turns: number(&args, "--turns", DEFAULT_TURNS as u64).max(1) as u32,
        seed: number(&args, "--seed", 20_261_111),
        jobs: number(&args, "--jobs", parallel::default_jobs() as u64).max(1) as usize,
        games: number(&args, "--games", 0) as usize,
        rung_games: number(&args, "--rung-games", 0) as usize,
        add_games: number(&args, "--add-games", 0) as usize,
        add_rung_games: number(&args, "--add-rung-games", 0) as usize,
        add_bonus_games: number(&args, "--add-bonus-games", 0) as usize,
        run: text(&args, "--run").filter(|label| !label.is_empty()),
        keep_runs: number(&args, "--keep-runs", 0) as usize,
        rungs: text(&args, "--rungs").map(|list| {
            list.split(',')
                .map(|rung| rung.trim().to_string())
                .collect()
        }),
        log: text(&args, "--log").unwrap_or_else(|| log.to_string()),
        out: text(&args, "--out").unwrap_or_else(|| out.to_string()),
        fit_only: args.iter().any(|arg| arg == "--fit-only"),
        reference: text(&args, "--reference").unwrap_or_else(|| CIV6_REFERENCE.to_string()),
        diplomatic,
        setup,
        one_seat: text(&args, "--one-seat").map(|id| OneSeat {
            id,
            rules: text(&args, "--rules").map_or_else(Vec::new, |files| {
                let text: String = files
                    .split(',')
                    .map(|file| {
                        std::fs::read_to_string(file).unwrap_or_else(|error| {
                            eprintln!("--rules cannot read {file}: {error}");
                            std::process::exit(2);
                        }) + "\n"
                    })
                    .collect();
                listed_rules(&text).unwrap_or_else(|error| {
                    eprintln!("--rules: {error}");
                    std::process::exit(2);
                })
            }),
        }),
    };
    if strategies::find(&options.reference).map(|row| row.id) != Some(options.reference.as_str()) {
        eprintln!("--reference wants a roster id, not {:?}", options.reference);
        std::process::exit(2);
    }

    for rung in options.rungs.iter().flatten() {
        // The pool measures Prince, so a run that rates plays no table there.
        if (rung == PRINCE && options.one_seat.is_none())
            || !CIV6_RUNGS.iter().any(|(id, _)| id == rung)
        {
            eprintln!("--rungs wants rungs other than {PRINCE} by id, not {rung:?}");
            std::process::exit(2);
        }
    }

    if let Some(seat) = &options.one_seat {
        if strategies::find(&seat.id).map(|row| row.id) != Some(seat.id.as_str()) {
            eprintln!("--one-seat wants a roster id, not {:?}", seat.id);
            std::process::exit(2);
        }
        if text(&args, "--log").is_none() {
            eprintln!("--one-seat wants its own --log: its tables rate nobody");
            std::process::exit(2);
        }
        play_one_seat(&options, seat);
        return;
    }

    if let Some(name) = text(&args, "--series") {
        let first = number(&args, "--start-seed", 0);
        let plans = stretch(&options, &name, first, options.games).unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2);
        });
        for mut line in parallel::map(plans.len(), options.jobs, |at| play(&options, &plans[at])) {
            label(&options, &mut line);
            println!("{line}");
        }
        return;
    }

    let adding = options.add_games + options.add_rung_games + options.add_bonus_games > 0;
    if adding && options.run.is_none() {
        eprintln!("--add-games, --add-rung-games and --add-bonus-games want a --run label");
        std::process::exit(2);
    }
    if adding && (options.games > 0 || options.rung_games > 0) {
        eprintln!("--add-* adds a labelled run; --games/--rung-games fill totals. Pick one.");
        std::process::exit(2);
    }

    if !options.fit_only {
        let logged = read_log(&options);
        let have = |kind: &str, rung: &str| -> std::collections::BTreeSet<u64> {
            logged
                .iter()
                .filter(|line| line["kind"] == kind && line["rung"] == rung)
                .filter_map(|line| line["index"].as_u64())
                .collect()
        };
        // What each series (the pool, each rung) has to play.
        let mut series: Vec<Vec<Plan>> = Vec::new();
        // A labelled run: each series adds its count after its newest index.
        let added = |kind: &str, rung: &str, count: usize| {
            let run = options.run.as_deref();
            strategies::added_indices(
                logged
                    .iter()
                    .filter(|line| line["kind"] == kind && line["rung"] == rung)
                    .filter_map(|line| {
                        let index = line["index"].as_u64()? as usize;
                        Some((index, line["run"].as_str() == run))
                    }),
                count,
            )
        };
        if adding {
            series.push(
                added("pool", PRINCE, options.add_games)
                    .map(|index| pool_plan(&options, index))
                    .collect(),
            );
            for (order, (rung, _)) in CIV6_RUNGS.iter().enumerate() {
                if !plays(&options, rung) {
                    continue;
                }
                series.push(
                    added(RUNG_KIND, rung, options.add_rung_games)
                        .map(|index| rung_plan(&options, order, rung, index))
                        .collect(),
                );
            }
            for step in BONUS_STEPS {
                series.push(
                    added(BONUS_KIND, rung_of_step(step), options.add_bonus_games)
                        .map(|index| bonus_plan(&options, step, index))
                        .collect(),
                );
            }
        }
        let played = have("pool", PRINCE);
        series.push(
            (0..options.games)
                .filter(|index| !played.contains(&(*index as u64)))
                .map(|index| pool_plan(&options, index))
                .collect(),
        );
        for (order, (rung, _)) in CIV6_RUNGS.iter().enumerate() {
            if !plays(&options, rung) {
                continue;
            }
            let played = have(RUNG_KIND, rung);
            series.push(
                (0..options.rung_games)
                    .filter(|index| !played.contains(&(*index as u64)))
                    .map(|index| rung_plan(&options, order, rung, index))
                    .collect(),
            );
        }
        if args.iter().any(|arg| arg == "--list") {
            for line in stretches(&args, &series) {
                println!("{line}");
            }
            return;
        }
        play_series(&options, &series, logged.len());
    }
    if options.keep_runs > 0 {
        keep_window(&options);
    }
    publish(&options);
}

/// Fill `--one-seat`'s log to `--games` tables at each level asked for.
fn play_one_seat(options: &Options, seat: &OneSeat) {
    let logged = read_log(options);
    let series: Vec<Vec<Plan>> = CIV6_RUNGS
        .iter()
        .enumerate()
        .filter(|(_, (rung, _))| {
            options
                .rungs
                .as_ref()
                .is_none_or(|rungs| rungs.iter().any(|named| named == rung))
        })
        .map(|(order, (rung, _))| {
            (0..options.games)
                .map(|index| one_seat_plan(options, order, rung, &seat.id, index))
                .filter(|plan| {
                    !logged.iter().any(|line| {
                        line["kind"] == ONE_SEAT_KIND
                            && line["rung"] == plan.rung.as_str()
                            && line["index"] == plan.index
                            && line["seats"] == json!(plan.seats)
                            && line["rules"] == seat.rules.len()
                            && line["congress"] == LIVE_CONGRESS
                    })
                })
                .collect()
        })
        .collect();
    play_series(options, &series, logged.len());
}

/// Put the run's label, when it has one, on a table it played.
fn label(options: &Options, line: &mut Value) {
    if let Some(run) = &options.run {
        line["run"] = json!(run);
    }
}

/// Play every plan and append each finished table to the log.
fn play_series(options: &Options, series: &[Vec<Plan>], logged: usize) {
    // Every series advances through its own share together, so a run that
    // is cut short has measured a little of everything instead of all of
    // one thing. A table's index cannot order them: each series counts on
    // from wherever its own log ends.
    let counts: Vec<usize> = series.iter().map(Vec::len).collect();
    let plans: Vec<Plan> = strategies::interleaved(&counts)
        .into_iter()
        .map(|(series_at, place)| series[series_at][place].clone())
        .collect();
    println!(
        "{} tables to play ({logged} already logged), {} jobs",
        plans.len(),
        options.jobs
    );
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&options.log)
        .expect("the game log is writable");
    let started = std::time::Instant::now();
    let mut done = 0;
    for batch in plans.chunks(options.jobs * 2) {
        let results = parallel::map(batch.len(), options.jobs, |at| play(options, &batch[at]));
        for mut line in results {
            label(options, &mut line);
            if let Some(seat) = &options.one_seat {
                line["rules"] = json!(seat.rules.len());
                line["congress"] = json!(LIVE_CONGRESS);
            }
            writeln!(log, "{line}").expect("the game log is writable");
        }
        log.flush().expect("the game log is writable");
        done += batch.len();
        println!(
            "  {done}/{} tables, {:.0}s",
            plans.len(),
            started.elapsed().as_secs_f64()
        );
    }
}

/// Rewrite the log with only the newest `--keep-runs` runs' tables. The bonus
/// tables have a window of their own, so a run of them alone ages out none of
/// the tables the other ratings rest on.
fn keep_window(options: &Options) {
    let Ok(body) = std::fs::read_to_string(&options.log) else {
        return;
    };
    let lines: Vec<(&str, bool, String)> = body
        .lines()
        .filter_map(|line| {
            let value: Value = serde_json::from_str(line).ok()?;
            let run = value["run"].as_str().unwrap_or("").to_string();
            Some((line, value["kind"] == BONUS_KIND, run))
        })
        .collect();
    let kept = [false, true].map(|bonus| {
        let own = lines.iter().filter(|(_, kind, _)| *kind == bonus);
        strategies::kept_runs(own.map(|(_, _, run)| run.as_str()), options.keep_runs)
    });
    let mut out = String::new();
    let mut dropped = 0;
    for (line, bonus, run) in &lines {
        if kept[usize::from(*bonus)].contains(run) {
            out.push_str(line);
            out.push('\n');
        } else {
            dropped += 1;
        }
    }
    if dropped > 0 {
        std::fs::write(&options.log, out).expect("the game log is writable");
        println!(
            "window: kept the newest {} runs, dropped {dropped} older tables",
            options.keep_runs
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(setup: Option<&'static Setup>) -> Options {
        Options {
            players: setup.map_or(4, |named| named.players),
            turns: DEFAULT_TURNS,
            seed: 1,
            jobs: 1,
            games: 0,
            rung_games: 0,
            add_games: 0,
            add_rung_games: 0,
            add_bonus_games: 0,
            run: None,
            keep_runs: 0,
            rungs: None,
            log: String::new(),
            out: String::new(),
            fit_only: true,
            reference: CIV6_REFERENCE.to_string(),
            diplomatic: true,
            setup,
            one_seat: None,
        }
    }

    /// What `--list` prints plays the run's own tables: the same seats and
    /// seeds, whatever part of a stretch is asked for, and a hole in a series
    /// ends one stretch and starts the next.
    #[test]
    fn a_listed_stretch_is_the_runs_own_tables() {
        let options = options(None);
        let deity = CIV6_RUNGS.iter().position(|(id, _)| *id == "deity");
        let pool = [3, 4, 5, 9].map(|index| pool_plan(&options, index));
        let rung = [70, 71].map(|index| rung_plan(&options, deity.unwrap(), "deity", index));
        let bonus = [12, 13, 14].map(|index| bonus_plan(&options, 4, index));
        let args = "--no-diplo --seed 1 --run a --rungs deity --add-games 4 --jobs 2 --list";
        let args: Vec<String> = args.split(' ').map(str::to_string).collect();
        let lines = stretches(
            &args,
            &[pool.to_vec(), Vec::new(), rung.to_vec(), bonus.to_vec()],
        );
        let sizes: Vec<&str> = lines
            .iter()
            .map(|l| l.rsplit(' ').next().unwrap())
            .collect();
        assert_eq!(sizes, ["3", "1", "2", "3"]);
        let mut played = Vec::new();
        for line in &lines {
            let line: Vec<String> = line.split(' ').map(str::to_string).collect();
            assert_eq!(line[..5], ["--no-diplo", "--seed", "1", "--run", "a"]);
            let (name, first) = (text(&line, "--series"), number(&line, "--start-seed", 0));
            // In two parts, as two runners would have it.
            let games = number(&line, "--games", 0) as usize;
            for (from, count) in [(0, games / 2), (games / 2, games - games / 2)] {
                let from = first + from as u64;
                played.extend(stretch(&options, name.as_deref().unwrap(), from, count).unwrap());
            }
        }
        let same = |plan: &Plan| {
            let seats = (plan.seats.clone(), plan.bonuses.clone());
            (plan.kind, plan.rung.clone(), plan.index, plan.seed, seats)
        };
        let wanted: Vec<_> = pool.iter().chain(&rung).chain(&bonus).map(same).collect();
        assert_eq!(played.iter().map(same).collect::<Vec<_>>(), wanted);
        assert!(
            stretch(&options, PRINCE, 1, 1).is_err(),
            "the pool rates it"
        );
        assert!(
            stretch(&options, "deity", 1, 1).is_err(),
            "before its first"
        );
        assert!(
            stretch(&options, "bonus-warlord", 30_000_000, 1).is_err(),
            "no bonuses there"
        );
    }

    /// A bonus table is a Prince table whose seats each have the bonuses they
    /// were dealt and no more: the step it rates, and one fewer.
    #[test]
    fn a_bonus_table_hands_each_seat_what_it_was_dealt() {
        for setup in std::iter::once(None).chain(SETUPS.iter().map(Some)) {
            let options = options(setup);
            for step in BONUS_STEPS {
                let plan = bonus_plan(&options, step, 3);
                assert_eq!(plan.rung, CIV6_RUNGS[step + 2].0);
                let table = table_setup(&options, &plan);
                assert_eq!(table.difficulty, PRINCE);
                assert_eq!(table.barbarian_difficulty, TABLE_BARBARIANS);
                assert!(table.human_seats.is_empty());
                let dealt: Vec<usize> = table.seat_cheat_levels.values().copied().collect();
                let places: Vec<usize> = plan.bonuses.iter().map(|b| b.max(&1) - 1).collect();
                assert_eq!(dealt, places);
                assert_eq!(dealt.len(), options.players);
                let above = plan.bonuses.iter().filter(|bonus| **bonus == step).count();
                let below = plan
                    .bonuses
                    .iter()
                    .filter(|bonus| **bonus + 1 == step)
                    .count();
                assert_eq!((above, below), (options.players / 2, options.players / 2));
            }
        }
        let options = options(Some(&SETUPS[0]));
        // The higher step's seat, then the lower one's.
        let paid = |step: usize| {
            let game = opened(&options, &bonus_plan(&options, step, 0));
            [0, 1].map(|seat| {
                let yields = game.handicap_yield_pct(seat);
                (yields.production, yields.science)
            })
        };
        assert_eq!(paid(1), [(20.0, 8.0), (0.0, 0.0)], "Prince's own AI, none");
        assert_eq!(
            paid(2),
            [(40.0, 16.0), (20.0, 8.0)],
            "King, Prince's own AI"
        );
        assert_eq!(paid(5), [(100.0, 40.0), (80.0, 32.0)], "Deity, Immortal");
        let unpaid = Game::new_with(table_setup(&options, &pool_plan(&options, 0)));
        assert_eq!(unpaid.handicap_yield_pct(0).production, 0.0);
    }

    /// Bonus tables add their ratings to the published file and change nothing
    /// else in it, and a run of them alone ages out no other table.
    #[test]
    fn bonus_tables_move_no_other_rating() {
        let mut options = options(Some(&SETUPS[0]));
        let dir = std::env::temp_dir().join(format!("civvis-elo-bonus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        (options.log, options.out) = (path("games.jsonl"), path("ratings.json"));
        let line = |plan: &Plan, winner: usize, run: &str| {
            let mut line = json!({
                "kind": plan.kind, "rung": plan.rung, "index": plan.index,
                "players": options.players, "turns": options.turns, "diplomatic": true,
                "setup": SETUPS[0].name, "reference": options.reference, "seats": plan.seats,
                "civs": plan.seats, "winner": winner, "victory": "science", "run": run,
            });
            if !plan.bonuses.is_empty() {
                line["bonuses"] = json!(plan.bonuses);
            }
            line.to_string() + "\n"
        };
        let read = |options: &Options| -> Value {
            publish(options);
            serde_json::from_str(&std::fs::read_to_string(&options.out).unwrap()).unwrap()
        };
        // Two runs of the pool, any seat winning.
        let pool: String = (0..120)
            .map(|index| {
                let run = if index < 60 { "a" } else { "b" };
                line(
                    &pool_plan(&options, index),
                    index * 7 % options.players,
                    run,
                )
            })
            .collect();
        std::fs::write(&options.log, &pool).unwrap();
        let before = read(&options);
        assert!(before["boosted"].is_null());
        // Bonus tables, three in four won by a seat with the higher step.
        let mut appearances = BTreeMap::new();
        let bonus: String = BONUS_STEPS
            .flat_map(|step| (0..48).map(move |index| (step, index)))
            .map(|(step, index)| {
                let plan = bonus_plan(&options, step, index);
                for (id, bonus) in plan.seats.iter().zip(&plan.bonuses) {
                    *appearances.entry((id.clone(), *bonus)).or_insert(0) += 1;
                }
                let wanted = step - usize::from(index % 4 == 0);
                let mut able = (0..options.players).filter(|seat| plan.bonuses[*seat] == wanted);
                line(&plan, able.nth(index / 4 % 3).unwrap(), "c")
            })
            .collect();
        std::fs::write(&options.log, format!("{pool}{bonus}")).unwrap();
        let mut after = read(&options);
        let boosted = after.as_object_mut().unwrap().remove("boosted").unwrap();
        assert_eq!(after, before, "the other ratings stay as they were");
        assert_eq!(boosted["tables"], 5 * 48);
        assert_eq!(boosted["runs"], json!([{ "run": "c", "tables": 5 * 48 }]));
        for id in strategies::RATED_WITH_BONUSES {
            let steps = boosted["ratings"][id].as_object().unwrap();
            assert_eq!(steps.keys().collect::<Vec<_>>(), ["1", "2", "3", "4"]);
            assert!(steps["4"]["margin95"].as_f64().unwrap() > 0.0);
            // Six seats cannot hold all nine. Check the actual hands at
            // each step, including the lower side of the next step up.
            for step in 2..=5 {
                let expected = appearances[&(id.to_owned(), step)];
                assert_eq!(steps[&(step - 1).to_string()]["games"], expected);
            }
            assert_eq!(steps["4"]["bound"], "");
        }
        // Three wins to one a step, so 191 Elo a step. A strategy has few
        // tables of its own here, so all together.
        let mean = |step: &str| {
            let elo = |id: &str| boosted["ratings"][id][step]["elo"].as_f64().unwrap();
            strategies::RATED_WITH_BONUSES.map(elo).iter().sum::<f64>()
                / strategies::RATED_WITH_BONUSES.len() as f64
        };
        for (step, above) in [("1", "2"), ("2", "3"), ("3", "4")] {
            let gap = mean(above) - mean(step);
            assert!((120.0..270.0).contains(&gap), "{step} to {above}: {gap}");
        }
        // Had King's never lost to Prince's, every step would be "at least".
        let unbeaten: String = bonus
            .lines()
            .filter(|line| {
                let line: Value = serde_json::from_str(line).unwrap();
                line["rung"] != "king"
                    || line["bonuses"][line["winner"].as_u64().unwrap() as usize] == 2
            })
            .map(|line| line.to_string() + "\n")
            .collect();
        std::fs::write(&options.log, format!("{pool}{unbeaten}")).unwrap();
        let least = read(&options);
        for id in strategies::RATED_WITH_BONUSES {
            assert_eq!(least["boosted"]["ratings"][id]["4"]["bound"], "lower");
        }
        std::fs::write(&options.log, format!("{pool}{bonus}")).unwrap();
        // The newest two runs of either kind: both of the pool's are kept.
        options.keep_runs = 2;
        keep_window(&options);
        assert_eq!(
            std::fs::read_to_string(&options.log)
                .unwrap()
                .lines()
                .count(),
            120 + 5 * 48
        );
        options.keep_runs = 1;
        keep_window(&options);
        assert_eq!(
            std::fs::read_to_string(&options.log)
                .unwrap()
                .lines()
                .count(),
            60 + 5 * 48
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every table, at the pool and at each rung, in the stock shape and in
    /// each named setup, meets the tournament's Barbarians, and its majors
    /// keep the table's own rung.
    #[test]
    fn every_table_plays_the_tournaments_barbarians() {
        assert!(civvis::rules::Rules::shipped()
            .difficulties
            .contains_key(TABLE_BARBARIANS));
        for setup in std::iter::once(None).chain(SETUPS.iter().map(Some)) {
            let options = options(setup);
            for (rung, _) in CIV6_RUNGS {
                let plan = Plan {
                    kind: "pool",
                    rung: rung.to_string(),
                    index: 0,
                    seed: 7,
                    seats: Vec::new(),
                    challengers: vec![1],
                    bonuses: Vec::new(),
                };
                let table = table_setup(&options, &plan);
                assert_eq!(table.barbarian_difficulty, TABLE_BARBARIANS, "{rung}");
                assert_eq!(table.difficulty, rung, "the majors keep their rung");
                assert!(table.barbarians, "a table has Barbarians to meet");
                assert_eq!(table.human_seats.iter().copied().collect::<Vec<_>>(), [1]);
            }
        }
    }

    /// A seat meets many civilizations over a run, never one twice at a table,
    /// and two agents' tables of one seed seat the same ones.
    #[test]
    fn a_tables_civilizations_are_drawn_from_its_seed() {
        let options = options(None);
        let civs = |seed: u64| -> Vec<String> {
            let plan = Plan {
                kind: "pool",
                rung: PRINCE.to_string(),
                index: 0,
                seed,
                seats: Vec::new(),
                challengers: Vec::new(),
                bonuses: Vec::new(),
            };
            let game = Game::new_with(table_setup(&options, &plan));
            civilizations(&game, options.players)
        };
        let tables: Vec<Vec<String>> = (0..12).map(civs).collect();
        for seat in 0..options.players {
            let met: std::collections::BTreeSet<&String> =
                tables.iter().map(|table| &table[seat]).collect();
            assert!(met.len() > 6, "seat {seat} met {met:?}");
        }
        for table in &tables {
            let apart: std::collections::BTreeSet<&String> = table.iter().collect();
            assert_eq!(apart.len(), options.players, "{table:?}");
        }
        assert_eq!(civs(3), tables[3]);
    }

    /// A log's tables with drawn civilizations are not fitted with the ones
    /// from before, which seated the same few every time.
    #[test]
    fn a_fit_reads_the_drawn_tables_alone_once_a_log_has_them() {
        let mut options = options(None);
        let dir = std::env::temp_dir().join(format!("civvis-elo-civs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        options.log = dir.join("games.jsonl").to_string_lossy().into_owned();
        let line = |index: usize, civs: Option<[&str; 4]>| {
            let mut line = json!({
                "kind": "pool", "rung": PRINCE, "index": index, "players": options.players,
                "turns": options.turns, "diplomatic": options.diplomatic, "setup": null,
            });
            if let Some(civs) = civs {
                line["civs"] = json!(civs);
            }
            line.to_string()
        };
        let old = [line(0, None), line(1, None)].join("\n");
        std::fs::write(&options.log, &old).unwrap();
        assert_eq!(read_log(&options).len(), 2);
        let drawn = line(2, Some(["Rome", "Nubia", "Cree", "Inca"]));
        std::fs::write(&options.log, format!("{old}\n{drawn}\n")).unwrap();
        let read = read_log(&options);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0]["index"], 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every agent a table can seat plans on what its civilization can see:
    /// each roster row at a pool table, and the reference agent that stands
    /// in for a difficulty rung. A table says so of itself from the agents
    /// seated, so one that reads the whole board turns the answer over.
    #[test]
    fn every_seat_at_a_table_plans_through_fog() {
        let options = options(None);
        for row in ROSTER {
            assert!(
                agent_for(&options, row.id).uses_player_observation(),
                "{} plans on the whole board",
                row.handle
            );
        }
        for (rung, _) in CIV6_RUNGS {
            assert!(
                agent_for(&options, &strategies::rung_key(rung)).uses_player_observation(),
                "the {rung} rival plans on the whole board"
            );
        }
        let plan = Plan {
            kind: "pool",
            rung: PRINCE.to_string(),
            index: 0,
            seed: 7,
            seats: ROSTER
                .iter()
                .take(options.players)
                .map(|row| row.id.to_string())
                .collect(),
            challengers: Vec::new(),
            bonuses: Vec::new(),
        };
        let game = Game::new_with(table_setup(&options, &plan));
        let mut fleet = seated(&options, &plan, &game);
        assert!(seats_plan_through_fog(&game, &fleet));
        fleet[0].set_fog_honest(false);
        assert!(
            !seats_plan_through_fog(&game, &fleet),
            "one seat that reads the board and the table says so"
        );
    }

    #[test]
    fn one_seat_meets_the_level_in_every_other_seat() {
        let options = options(Some(&SETUPS[0]));
        for (order, (rung, _)) in CIV6_RUNGS.iter().enumerate() {
            for index in 0..2 * options.players {
                let plan = one_seat_plan(&options, order, rung, "moonshot", index);
                let own = index % options.players;
                for (seat, key) in plan.seats.iter().enumerate() {
                    if seat == own {
                        assert_eq!(key, "moonshot");
                    } else {
                        assert_eq!(*key, strategies::rung_key(rung));
                    }
                }
                // The agent alone plays on a person's terms, at the level.
                assert_eq!(plan.challengers, [own]);
                let setup = table_setup(&options, &plan);
                assert_eq!(setup.difficulty, *rung);
                assert!(setup.human_seats.iter().copied().eq([own]));
                // Another agent meets the same world, and no fit reads either.
                let other = one_seat_plan(&options, order, rung, "holy", index);
                assert_eq!(other.seed, plan.seed);
                assert!(![RUNG_KIND, RETIRED_RUNG_KIND, "pool"].contains(&plan.kind));
            }
        }
    }

    /// Until 2026-12-23 19:00Z the seat sat out every session, and until
    /// 2026-12-24 every agent with a victory of its own did at every rated
    /// table: one votes only when told to, and nothing told it.
    #[test]
    fn every_agent_votes_in_the_world_congress_as_the_live_seat_does() {
        let mut options = options(Some(&SETUPS[0]));
        options.one_seat = Some(OneSeat {
            id: "moonshot".to_string(),
            rules: Vec::new(),
        });
        let plan = one_seat_plan(&options, 0, "king", "moonshot", 2);
        let mut game = Game::new_with(table_setup(&options, &plan));
        assert!(game.congress_host_joiners.is_empty());
        OneSeat::join_as_live(&mut game, &plan);
        assert!(game.congress_host_joiners.iter().copied().eq([2]));
        game.congress = Some(civvis::game::CongressSession {
            convened: game.turn,
            closes: game.turn + 5,
            resolutions: vec![civvis::game::CongressResolution {
                id: "world_leader".into(),
                title: "World Leader".into(),
                choices: vec!["A:2".into(), "B:2".into()],
                ballots: Default::default(),
            }],
        });
        let planners = ROSTER.iter().filter(|row| {
            matches!(
                row.chassis,
                strategies::Chassis::Deployment | strategies::Chassis::Stock
            )
        });
        let mut seats: Vec<(&str, Box<dyn Ai + Send>)> =
            planners.map(|row| (row.id, row.build())).collect();
        assert!(seats.iter().any(|(id, _)| *id == "holy") && seats.len() > 5);
        let (named, written) = strategies::build_named("moonshot@culture").unwrap();
        assert_eq!(written, "moonshot@culture");
        seats.push(("moonshot@culture", named));
        seats.push(("the one seat", options.one_seat.as_ref().unwrap().build()));
        for (id, mut seat) in seats {
            let mut board = game.clone();
            board.current = 2;
            seat.take_turn(&mut board, 2);
            let session = board.congress.as_ref().unwrap();
            assert!(session.resolutions[0].ballots.contains_key(&2), "{id}");
        }
    }

    #[test]
    fn the_one_seat_plays_the_live_seat_s_rules() {
        let live = listed_rules(include_str!("../../deploy/live-force-on.txt")).unwrap();
        assert!(live.len() > 100, "{} rules", live.len());
        // Every lane's list is in the same form, and builds over the live one.
        for (id, lane) in [
            (
                "moonshot",
                include_str!("../../deploy/lane-force-on/science.txt"),
            ),
            (
                "holy",
                include_str!("../../deploy/lane-force-on/religious.txt"),
            ),
        ] {
            let mut rules = live.clone();
            rules.extend(listed_rules(lane).unwrap());
            let seat = OneSeat {
                id: id.to_string(),
                rules,
            };
            assert!(seat.build().uses_player_observation());
        }
        assert_eq!(
            listed_rules("anvil, anvil # breach-assault\n"),
            Ok(vec!["anvil"])
        );
        assert!(listed_rules("no-such-rule").is_err());
    }
}
