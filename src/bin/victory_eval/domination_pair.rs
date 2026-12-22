//! Same-seed policy probe for one Domination seat against adaptive CIVVIS
//! rivals. This is a simulator probe, not native Civ VI
//! verification or a deployment-ledger screen.
//!
//! victory_eval --domination-pair siege-is-progress-3 --games 16 \
//!   --start-seed 37140000 --out /tmp/domination-pairs.jsonl
//!
//! By default both legs use 4 players, 60x38 Pangaea, 6 city-states, Online,
//! barbarians, all victory conditions and the natural 250-turn clock.
//! `--difficulty` accepts every canonical rung, including Immortal and Deity,
//! and sets both player and barbarian difficulty.
//! Omission preserves the historical King-player/Emperor-barbarian profile.
//! Only seat zero's named policy is disabled/enabled. The other seats keep
//! their adaptive deployed controllers. The focal seat also carries the
//! repository's compiled live-force-on bundle, recorded in every pair.
//! `--profile macedon-continents` selects Macedon, 6 players, 74x46
//! Continents, 9 city-states and Deity by default. `--force-file PATH`
//! freezes a host bundle for the focal seat; the tested gene alone is toggled.
//! `--profile gran-colombia-duel` is Tournament 9's table: Gran Colombia and
//! one rival on the shipped 44x26 Duel map, 3 city-states, Deity by default,
//! with only Domination and Score switched on. `gran-colombia-duel-3` seats a
//! second rival on the same map, as the ladder's three-major duels do.
//! These probes use CIVVIS rivals and cannot establish native win rates.
//! `--rival-host-tactics on` governs the rival majors' soldiers near the
//! focal seat at the live host's fitted strike, target and hold rates
//! (`civvis::host_tactics`, `docs/HOST_ENEMY_MODEL.md`); each arm then also
//! records how the rivals fought (`rival_tactics`). Off by default.
use civvis::ai::{gene, run_game_observed, AdvancedAi, Ai, Gene, VictoryTarget};
use civvis::game::{Action, Game, GameOptions, LeaderPool};
use civvis::host_tactics::{HostTactics, HostTacticsSeat};
use civvis::setup::MapScript;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const FORCED: &str = include_str!("../../../deploy/live-force-on.txt");

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum ProbeProfile {
    #[default]
    GranColombiaPangaea,
    MacedonContinents,
    /// Tournament 9's table: two majors on the shipped Duel map.
    GranColombiaDuel,
    /// Tournament 9's three-major table on the same Duel map.
    GranColombiaDuelThree,
}

impl ProbeProfile {
    fn is_duel(self) -> bool {
        matches!(self, Self::GranColombiaDuel | Self::GranColombiaDuelThree)
    }
}

struct Config {
    policy: &'static Gene,
    setup: ProbeProfile,
    forced: Vec<String>,
    difficulty: Option<&'static str>,
    games: u64,
    start_seed: u64,
    out: PathBuf,
    /// The clock; 250 (the natural one) unless `--max-turns` shortens it for
    /// an economy probe read at the earlier `ECONOMY_MARKS`.
    max_turns: u32,
    /// `--rival-host-tactics on`: the rival majors fight at the live host's
    /// fitted rates (`civvis::host_tactics`).
    rival_host_tactics: bool,
}

fn parse(args: &[String]) -> Result<Config, String> {
    let mut policy = None;
    let mut setup = ProbeProfile::default();
    let mut force_file = None;
    let mut difficulty = None;
    let mut games = 16;
    let mut start_seed = 37_140_000;
    let mut out = None;
    let mut max_turns = 250;
    let mut rival_host_tactics = false;
    let mut seen = BTreeSet::new();
    for pair in args.chunks(2) {
        let flag = &pair[0];
        if !seen.insert(flag) {
            return Err(format!("duplicate argument {flag}"));
        }
        let value = pair.get(1).ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--domination-pair" => {
                policy = Some(gene(value).ok_or_else(|| format!("unknown policy {value}"))?);
            }
            "--profile" => {
                setup = match value.as_str() {
                    "gran-colombia-pangaea" => ProbeProfile::GranColombiaPangaea,
                    "macedon-continents" => ProbeProfile::MacedonContinents,
                    "gran-colombia-duel" => ProbeProfile::GranColombiaDuel,
                    "gran-colombia-duel-3" => ProbeProfile::GranColombiaDuelThree,
                    _ => return Err(format!("unknown Domination profile {value}")),
                };
            }
            "--force-file" => force_file = Some(PathBuf::from(value)),
            "--difficulty" => {
                difficulty = Some(
                    civvis::civ6::difficulty_for_civvis(value)
                        .ok_or_else(|| {
                            format!(
                                "--difficulty must be one of {}",
                                civvis::civ6::DIFFICULTIES
                                    .iter()
                                    .map(|spec| spec.civvis)
                                    .collect::<Vec<_>>()
                                    .join("|"),
                            )
                        })?
                        .civvis,
                );
            }
            "--games" => games = value.parse::<u64>().map_err(|e| e.to_string())?,
            "--start-seed" => start_seed = value.parse::<u64>().map_err(|e| e.to_string())?,
            "--out" => out = Some(PathBuf::from(value)),
            "--rival-host-tactics" => {
                rival_host_tactics = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err("--rival-host-tactics takes on or off".to_string()),
                };
            }
            "--max-turns" => {
                max_turns = value.parse::<u32>().map_err(|e| e.to_string())?;
                if !(40..=250).contains(&max_turns) {
                    return Err("--max-turns must be 40-250".to_string());
                }
            }
            _ => {
                return Err(format!(
                    "unsupported argument {flag} for fixed-profile Domination probe"
                ))
            }
        }
    }
    if games == 0 || start_seed.checked_add(games - 1).is_none() {
        return Err("games must be positive and the seed range must fit u64".to_string());
    }
    let bundle = match force_file {
        Some(path) => std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?,
        None => FORCED.to_string(),
    };
    let forced: Vec<String> = bundle
        .split([',', '\n'])
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect();
    if forced.is_empty() {
        return Err("focal policy bundle must not be empty".to_string());
    }
    for tag in &forced {
        gene(tag).ok_or_else(|| format!("unregistered focal bundle policy {tag}"))?;
    }
    if setup != ProbeProfile::GranColombiaPangaea && difficulty.is_none() {
        difficulty = Some("deity");
    }
    Ok(Config {
        setup,
        forced,
        policy: policy.ok_or("--domination-pair is required")?,
        difficulty,
        games,
        start_seed,
        out: out.ok_or("--out is required; existing files are never overwritten")?,
        max_turns,
        rival_host_tactics,
    })
}

fn options(
    seed: u64,
    difficulty: Option<&str>,
    max_turns: u32,
    setup: ProbeProfile,
) -> GameOptions {
    let (map_script, civ, players, width, height, city_states) = match setup {
        ProbeProfile::GranColombiaPangaea => (MapScript::Pangaea, "Gran Colombia", 4, 60, 38, 6),
        ProbeProfile::MacedonContinents => (MapScript::Continents, "Macedon", 6, 74, 46, 9),
        // Shipped Maps.xml: Duel 2/44x26/3.
        ProbeProfile::GranColombiaDuel => (MapScript::Pangaea, "Gran Colombia", 2, 44, 26, 3),
        ProbeProfile::GranColombiaDuelThree => (MapScript::Pangaea, "Gran Colombia", 3, 44, 26, 3),
    };
    let mut victory_conditions = civvis::game::VictoryConditions::default();
    if setup.is_duel() {
        // Tournament 9 leaves only Domination and Score switched on.
        victory_conditions.science = false;
        victory_conditions.culture = false;
        victory_conditions.religious = false;
        victory_conditions.diplomatic = false;
    }
    GameOptions {
        victory_conditions,
        map_script,
        difficulty: difficulty.unwrap_or("king").to_string(),
        // Explicit native-rung probes must not inherit the engine’s default
        // Emperor barbarians. Keep omission compatible with archived probes.
        barbarian_difficulty: difficulty.unwrap_or("emperor").to_string(),
        speed: "online".to_string(),
        civs: vec![civ.to_string()],
        leader_pool: LeaderPool::Civ6,
        randomize_civs: true,
        handicap_exempt: BTreeSet::from([0]),
        barbarians: true,
        // Shipped Maps.xml: Tiny 4/60x38/6, Small 6/74x46/9.
        ..GameOptions::new(players, width, height, seed, max_turns, city_states)
    }
}

fn profile(
    seed: u64,
    difficulty: Option<&str>,
    max_turns: u32,
    setup: ProbeProfile,
) -> serde_json::Value {
    let setup = options(seed, difficulty, max_turns, setup);
    serde_json::json!({
        "players": setup.players, "width": setup.width, "height": setup.height,
        "map": format!("{:?}", setup.map_script), "difficulty": setup.difficulty,
        "speed": setup.speed, "max_turns": setup.max_turns,
        "city_states": setup.city_states, "barbarians": setup.barbarians,
        "barbarian_difficulty": setup.barbarian_difficulty,
        "handicap_exempt": setup.handicap_exempt, "human_seats": setup.human_seats,
        "leader_pool": setup.leader_pool.id(), "civs": setup.civs,
        "randomize_civs": setup.randomize_civs, "victories": setup.victory_conditions,
        "mercy_rule": setup.mercy_rule, "required_victory_types": setup.required_victory_types,
        "game_modes": setup.game_modes, "teams": setup.teams,
        "disaster_intensity": setup.disaster_intensity,
        "base_ruleset": format!("{:?}", setup.base_ruleset),
        "future_era": format!("{:?}", setup.future_era), "start_era": setup.start_era,
        "turn_structure": format!("{:?}", setup.turn_structure),
        "map_topology": format!("{:?}", setup.map_topology),
        "map_poles": format!("{:?}", setup.map_poles),
    })
}

fn fleet(game: &Game, policy: &Gene, enabled: bool, forced: &[String]) -> Vec<AdvancedAi> {
    let mut ais = AdvancedAi::fleet(game);
    for ai in &mut ais {
        ai.enable_live_bridge();
    }
    ais[0] = AdvancedAi::targeting(VictoryTarget::Domination);
    ais[0].enable_live_bridge_universe();
    let forced: Vec<&str> = forced.iter().map(String::as_str).collect();
    ais[0].apply_gene_ledger_with_forced_live(&forced);
    if enabled {
        (policy.enable)(&mut ais[0]);
    } else {
        (policy.disable)(&mut ais[0]);
    }
    ais
}

#[derive(Debug, Serialize)]
struct Outcome {
    winner: Option<usize>,
    victory: Option<String>,
    turn: u32,
    focal_won: bool,
    focal_domination_won: bool,
    focal_score: i64,
    foreign_cities_observed_held: usize,
    foreign_cities_held_at_end: usize,
    applied_actions: usize,
    conquest: ConquestProgress,
    /// The focal seat's air-surge census at the end of the game.
    air_surge: String,
    /// The focal seat's economy beside the strongest rival's at
    /// `ECONOMY_MARKS`, so a build-order policy is read on the axis it moves.
    economy: Vec<EconomySnapshot>,
    /// Turns the focal seat spent bankrupt (its bankruptcy Amenity penalty
    /// above zero), so a treasury policy is read on the failure it guards.
    bankrupt_turns: u32,
    /// Schema 7: the focal seat's units killed and lost in combat, and its
    /// civilians taken and lost (`game/combat_ledger.rs`), so a tactics
    /// policy is read on the exchange as well as on the cities.
    focal_units: civvis::game::CombatLedger,
    /// Schema 7: the focal seat's military units that died, by the step that
    /// last ordered them, `[ended within two tiles of a visible hostile,
    /// beyond]` (`ai/advanced/last_orders.rs`).
    focal_last_orders: BTreeMap<String, [u32; 2]>,
    /// Schema 8: the focal seat's orders that crossed another claim on the
    /// unit, `owner:step: [crossed, deliberate, refused]`, and its military
    /// unit-turns with those no step ordered (`ai/advanced/unit_owner.rs`).
    focal_claim_crossings: BTreeMap<String, [u32; 3]>,
    focal_unit_turns: u32,
    focal_unordered_unit_turns: u32,
    /// Schema 8: cities the focal seat captured (its `captures` counter) and
    /// cities it founded that another seat holds at the end.
    focal_cities_taken: i64,
    focal_cities_lost: usize,
    /// `--rival-host-tactics on`: how the rival majors fought the focal seat,
    /// `row: [hits, rows]` (`civvis::host_tactics::TacticsCensus::report`).
    /// Empty — and absent — with the switch off.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rival_tactics: BTreeMap<String, [f64; 2]>,
}

/// Turns at which [`EconomySnapshot`] is taken: the live ladder's own
/// checkpoints (`cities_at_60`, `techs_at_100`) and a later one.
/// Schema 5 adds turns 40, 80, 120 and 200 so a production policy is read on
/// the curve it bends, not only at the ladder's checkpoints.
const ECONOMY_MARKS: [u32; 10] = [40, 60, 80, 100, 120, 140, 150, 160, 180, 200];

#[derive(Debug, Default, Serialize, Clone)]
struct SeatEconomy {
    techs: usize,
    civics: usize,
    treasury: f64,
    science: f64,
    culture: f64,
    gold: f64,
    population: i64,
    cities: usize,
    districts: usize,
    monuments: usize,
    granaries: usize,
    libraries: usize,
    /// City production a turn (handicap included, as the engine pays it).
    production: f64,
    /// Every turn's city production summed from turn one to this mark.
    production_to_date: f64,
    industrial_zones: usize,
    workshops: usize,
    factories: usize,
    power_plants: usize,
    military_units: usize,
    /// Live trade routes other majors own that end in this seat's cities:
    /// each grants its owner +25% Tourism against this seat.
    inbound_foreign_routes: usize,
    /// Farms, Mines and Lumber Mills on this seat's tiles: the Builder's mix,
    /// for a policy that moves it.
    farms: usize,
    mines: usize,
    lumber_mills: usize,
    /// Food surplus summed over the seat's cities (Food less two a citizen).
    food_surplus: f64,
    /// Cities within one citizen of their Housing.
    housing_bound_cities: usize,
}

impl SeatEconomy {
    fn of(g: &Game, pid: usize, production_to_date: f64) -> Self {
        let mut seat = SeatEconomy {
            techs: g.players[pid].techs.len(),
            civics: g.players[pid].civics.len(),
            treasury: g.players[pid].gold,
            production_to_date,
            military_units: g
                .units
                .values()
                .filter(|unit| unit.owner == pid && g.rules.units[unit.kind].class == "military")
                .count(),
            inbound_foreign_routes: g
                .routes
                .iter()
                .filter(|route| {
                    route.owner != pid
                        && route.ends > g.turn
                        && !g.players[route.owner].is_minor
                        && g.cities
                            .get(&route.dest)
                            .is_some_and(|city| city.owner == pid)
                })
                .count(),
            ..Default::default()
        };
        for city in g.cities.values().filter(|city| city.owner == pid) {
            for pos in &city.owned_tiles {
                match g
                    .map
                    .tiles
                    .get(pos)
                    .and_then(|tile| tile.improvement.as_deref())
                {
                    Some("farm") => seat.farms += 1,
                    Some("mine") => seat.mines += 1,
                    Some("lumber_mill") => seat.lumber_mills += 1,
                    _ => {}
                }
            }
            seat.housing_bound_cities += usize::from(g.city_housing_headroom(city) <= 1.0);
            let yields = g.city_yields(city.id);
            seat.food_surplus += yields.food - 2.0 * f64::from(city.pop);
            seat.science += yields.science;
            seat.culture += yields.culture;
            seat.gold += yields.gold;
            seat.production += yields.production;
            seat.population += i64::from(city.pop);
            seat.cities += 1;
            seat.districts += city
                .districts
                .keys()
                .filter(|district| g.rules.districts[district].specialty)
                .count();
            let has = |name: &str| city.buildings.iter().any(|b| b.as_str() == name);
            seat.monuments += usize::from(has("monument"));
            seat.granaries += usize::from(has("granary"));
            seat.libraries += usize::from(has("library"));
            seat.industrial_zones +=
                usize::from(g.city_has_district_family(city, civvis::name!("industrial_zone")));
            seat.workshops += usize::from(has("workshop"));
            seat.factories += usize::from(has("factory") || has("electronics_factory"));
            seat.power_plants += usize::from(
                has("coal_power_plant") || has("oil_power_plant") || has("nuclear_power_plant"),
            );
        }
        seat
    }

    /// Field-wise maximum, so `best_rival` reads the strongest rival on each
    /// axis rather than one rival on all of them.
    fn max(self, other: Self) -> Self {
        SeatEconomy {
            techs: self.techs.max(other.techs),
            civics: self.civics.max(other.civics),
            treasury: self.treasury.max(other.treasury),
            science: self.science.max(other.science),
            culture: self.culture.max(other.culture),
            gold: self.gold.max(other.gold),
            population: self.population.max(other.population),
            cities: self.cities.max(other.cities),
            districts: self.districts.max(other.districts),
            monuments: self.monuments.max(other.monuments),
            granaries: self.granaries.max(other.granaries),
            libraries: self.libraries.max(other.libraries),
            production: self.production.max(other.production),
            production_to_date: self.production_to_date.max(other.production_to_date),
            industrial_zones: self.industrial_zones.max(other.industrial_zones),
            workshops: self.workshops.max(other.workshops),
            factories: self.factories.max(other.factories),
            power_plants: self.power_plants.max(other.power_plants),
            military_units: self.military_units.max(other.military_units),
            inbound_foreign_routes: self
                .inbound_foreign_routes
                .max(other.inbound_foreign_routes),
            farms: self.farms.max(other.farms),
            mines: self.mines.max(other.mines),
            lumber_mills: self.lumber_mills.max(other.lumber_mills),
            food_surplus: self.food_surplus.max(other.food_surplus),
            housing_bound_cities: self.housing_bound_cities.max(other.housing_bound_cities),
        }
    }
}

#[derive(Debug, Serialize)]
struct EconomySnapshot {
    turn: u32,
    focal: SeatEconomy,
    best_rival: SeatEconomy,
    /// Every living major's `(seat, domestic tourists, foreign tourists)`:
    /// a Culture victory is foreign tourists above every other major's
    /// domestic count, so this names who holds the bar.
    tourists: Vec<(usize, i64, i64)>,
}

/// Adds each seat's city production for this turn to its running total.
/// Called once per observed turn boundary.
fn accrue_production(g: &Game, totals: &mut Vec<f64>) {
    totals.resize(g.players.len(), 0.0);
    for city in g.cities.values() {
        if let Some(total) = totals.get_mut(city.owner) {
            *total += g.city_yields(city.id).production;
        }
    }
}

fn observe_economy(g: &Game, totals: &[f64], economy: &mut Vec<EconomySnapshot>) {
    let Some(&mark) = ECONOMY_MARKS.get(economy.len()) else {
        return;
    };
    if g.turn < mark {
        return;
    }
    let to_date = |pid: usize| totals.get(pid).copied().unwrap_or(0.0);
    let best_rival = g
        .players
        .iter()
        .filter(|p| p.id != 0 && p.alive && !p.is_minor && !p.is_barbarian)
        .map(|p| SeatEconomy::of(g, p.id, to_date(p.id)))
        .fold(SeatEconomy::default(), SeatEconomy::max);
    let tourists = g
        .players
        .iter()
        .filter(|p| p.alive && !p.is_minor && !p.is_barbarian)
        .map(|p| (p.id, g.domestic_tourists(p.id), g.foreign_tourists(p.id)))
        .collect();
    economy.push(EconomySnapshot {
        turn: g.turn,
        focal: SeatEconomy::of(g, 0, to_date(0)),
        best_rival,
        tourists,
    });
}

/// Observations occur at turn boundaries and once at the end. These times are
/// first *observed* turns, not exact action timestamps; transient ownership
/// between observations is deliberately not counted as a held city.
#[derive(Debug, Default, Serialize)]
struct ConquestProgress {
    first_major_war_observed_turn: Option<u32>,
    first_focal_major_declaration_observed_turn: Option<u32>,
    focal_major_declarations: usize,
    focal_minor_declarations: usize,
    first_major_city_held_observed_turn: Option<u32>,
    first_foreign_capital_held_observed_turn: Option<u32>,
    foreign_major_cities_observed_held: BTreeSet<u32>,
    foreign_capitals_observed_held: BTreeSet<u32>,
    foreign_capitals_held_at_end: usize,
    own_original_capital_held_at_end: bool,
    /// The air lane: when the focal seat first held Flight and Advanced
    /// Flight, when its first Bomber stood, and the most it fielded at once.
    flight_observed_turn: Option<u32>,
    advanced_flight_observed_turn: Option<u32>,
    first_bomber_observed_turn: Option<u32>,
    peak_bombers: usize,
    #[serde(skip)]
    observed_actions: usize,
}

impl ConquestProgress {
    fn observe(&mut self, g: &Game) {
        let major = |pid: usize| {
            g.players
                .get(pid)
                .is_some_and(|p| !p.is_minor && !p.is_barbarian)
        };
        if g.players
            .iter()
            .any(|p| p.id != 0 && major(p.id) && g.is_at_war(0, p.id))
        {
            self.first_major_war_observed_turn.get_or_insert(g.turn);
        }
        // Applied declarations distinguish attacking from being attacked and
        // retain wars opened and closed between boundary observations.
        for (seat, action) in g.log.since(self.observed_actions) {
            if *seat != 0 {
                continue;
            }
            let target = match action {
                Action::DeclareWar { player } | Action::DeclareWarWithCasusBelli { player, .. } => {
                    *player
                }
                _ => continue,
            };
            if major(target) {
                self.focal_major_declarations += 1;
                self.first_focal_major_declaration_observed_turn
                    .get_or_insert(g.turn);
                self.first_major_war_observed_turn.get_or_insert(g.turn);
            } else {
                self.focal_minor_declarations += 1;
            }
        }
        self.observed_actions = g.log.len();
        let techs = &g.players[0].techs;
        if techs.iter().any(|tech| tech.as_str() == "flight") {
            self.flight_observed_turn.get_or_insert(g.turn);
        }
        if techs.iter().any(|tech| tech.as_str() == "advanced_flight") {
            self.advanced_flight_observed_turn.get_or_insert(g.turn);
        }
        let bombers = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == 0 && g.rules.units[unit.kind].promotion_class == "air_bomber"
            })
            .count();
        if bombers > 0 {
            self.first_bomber_observed_turn.get_or_insert(g.turn);
        }
        self.peak_bombers = self.peak_bombers.max(bombers);
        self.foreign_capitals_held_at_end = 0;
        self.own_original_capital_held_at_end = false;
        for city in g.cities.values().filter(|city| city.owner == 0) {
            if city.original_owner == 0 {
                self.own_original_capital_held_at_end |= city.is_capital;
            } else if major(city.original_owner) {
                self.first_major_city_held_observed_turn
                    .get_or_insert(g.turn);
                self.foreign_major_cities_observed_held.insert(city.id);
                if city.is_capital {
                    self.first_foreign_capital_held_observed_turn
                        .get_or_insert(g.turn);
                    self.foreign_capitals_observed_held.insert(city.id);
                    self.foreign_capitals_held_at_end += 1;
                }
            }
        }
    }
}

struct Trial {
    outcome: Outcome,
    // Compare the complete canonical applied-action records, not a rounded
    // score or an outcome that could match despite different decisions.
    actions: Vec<u8>,
    civs: Vec<String>,
}

fn trial(seed: u64, config: &Config, enabled: bool) -> Trial {
    let mut game = Game::new_with(options(
        seed,
        config.difficulty,
        config.max_turns,
        config.setup,
    ));
    let civs = game
        .players
        .iter()
        .filter(|p| !p.is_minor && !p.is_barbarian)
        .map(|p| p.civ.clone())
        .collect();
    let mut ais = fleet(&game, config.policy, enabled, &config.forced);
    // `CIVVIS_PAIR_EXPLAIN=<dir>` records the focal seat's journal and writes
    // it as `<dir>/<seed>-<on|off>.why.log`, the same lines `--explain` prints.
    let explain_dir = std::env::var_os("CIVVIS_PAIR_EXPLAIN").map(PathBuf::from);
    let journal = explain_dir.as_ref().map(|_| {
        let journal = civvis::reasoning::Journal::recording();
        ais[0].attach_journal(journal.handle());
        journal
    });
    let mut held = BTreeSet::new();
    let mut conquest = ConquestProgress::default();
    let mut economy = Vec::new();
    let mut production_totals = Vec::new();
    let mut accrued_turn = None;
    let mut bankrupt_turns = 0u32;
    let mut bankrupt_seen_turn = None;
    // The journal is a ring of the last few thousand thoughts; drain it at
    // every turn boundary so the file holds the whole game.
    let mut lines = String::new();
    let mut cursor = 0;
    let mut observe = |g: &Game| {
        conquest.observe(g);
        if accrued_turn != Some(g.turn) {
            accrued_turn = Some(g.turn);
            accrue_production(g, &mut production_totals);
        }
        observe_economy(g, &production_totals, &mut economy);
        if g.players[0].bankruptcy_amenity_penalty > 0 && bankrupt_seen_turn != Some(g.turn) {
            bankrupt_seen_turn = Some(g.turn);
            bankrupt_turns += 1;
        }
        for city in g.cities.values() {
            if city.owner == 0 && city.original_owner != 0 {
                held.insert(city.id);
            }
        }
        if let Some(journal) = &journal {
            let delta = journal.since(cursor);
            cursor = delta.cursor;
            for thought in delta.thoughts {
                lines.push_str(&format!(
                    "[why] t{} {:?}/{:?} {} | {}\n",
                    thought.turn, thought.topic, thought.level, thought.headline, thought.detail
                ));
            }
        }
    };
    // `--rival-host-tactics on`: every rival major plays inside the switch.
    // Off, nothing is wrapped and the arm is what it always was.
    let mut rival_tactics = BTreeMap::new();
    if config.rival_host_tactics {
        let majors: BTreeSet<usize> = game
            .players
            .iter()
            .filter(|p| !p.is_minor && !p.is_barbarian && p.id != 0)
            .map(|p| p.id)
            .collect();
        let host = HostTactics {
            seed,
            victims: vec![0],
            gate: true,
            rates: civvis::host_tactics::FIRAXIS_RATES,
        };
        let mut seats: Vec<HostTacticsSeat<AdvancedAi>> = ais
            .drain(..)
            .enumerate()
            .map(|(pid, ai)| HostTacticsSeat::new(ai, majors.contains(&pid).then(|| host.clone())))
            .collect();
        run_game_observed(&mut game, &mut seats, &mut observe);
        let mut census = civvis::host_tactics::TacticsCensus::default();
        for seat in &seats {
            census.absorb(&seat.census);
        }
        rival_tactics = census.report();
        ais = seats.into_iter().map(|seat| seat.inner).collect();
    } else {
        run_game_observed(&mut game, &mut ais, &mut observe);
    }
    observe(&game);
    ais[0].settle_last_orders(&game, 0);
    if let Some(dir) = explain_dir {
        let path = dir.join(format!(
            "{seed}-{}.why.log",
            if enabled { "on" } else { "off" }
        ));
        if let Err(error) = std::fs::write(&path, &lines) {
            eprintln!("{}: {error}", path.display());
        }
    }
    let outcome = Outcome {
        winner: game.winner,
        victory: game.victory_type.clone(),
        turn: game.reported_turn(),
        focal_won: game.winner == Some(0),
        focal_domination_won: game.winner == Some(0)
            && game.victory_type.as_deref() == Some("domination"),
        focal_score: game.score(0),
        foreign_cities_observed_held: held.len(),
        foreign_cities_held_at_end: game
            .cities
            .values()
            .filter(|c| c.owner == 0 && c.original_owner != 0)
            .count(),
        applied_actions: game.log.len(),
        conquest,
        air_surge: ais[0].air_surge_census_summary(),
        economy,
        bankrupt_turns,
        focal_units: game.combat_ledger(0),
        focal_last_orders: ais[0].strategy_census().last_orders.map(),
        focal_claim_crossings: ais[0].strategy_census().claims.map(),
        focal_unit_turns: ais[0].strategy_census().claims.unit_turns,
        focal_unordered_unit_turns: ais[0].strategy_census().claims.unordered_unit_turns,
        focal_cities_taken: game.players[0]
            .counters
            .get("captures")
            .copied()
            .unwrap_or(0),
        focal_cities_lost: game
            .cities
            .values()
            .filter(|city| city.original_owner == 0 && city.owner != 0)
            .count(),
        rival_tactics,
    };
    Trial {
        outcome,
        actions: serde_json::to_vec(&game.log).expect("applied actions serialize"),
        civs,
    }
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let config = parse(args)?;
    let output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&config.out)
        .map_err(|e| format!("{}: {e}", config.out.display()))?;
    let mut output = BufWriter::new(output);
    let mut changed = 0;
    let mut wins = [0, 0];
    let mut domination = [0, 0];
    for index in 0..config.games {
        let seed = config.start_seed + index;
        // Alternate execution order to avoid confounding every treatment
        // with the second leg. Both worlds and controllers start fresh.
        let (off, on) = if index % 2 == 0 {
            (trial(seed, &config, false), trial(seed, &config, true))
        } else {
            let on = trial(seed, &config, true);
            (trial(seed, &config, false), on)
        };
        if off.civs != on.civs {
            return Err(format!("paired civilizations differ at seed {seed}"));
        }
        let actions_identical = off.actions == on.actions;
        changed += usize::from(!actions_identical);
        for (i, arm) in [&off, &on].into_iter().enumerate() {
            wins[i] += usize::from(arm.outcome.focal_won);
            domination[i] += usize::from(arm.outcome.focal_domination_won);
        }
        let row = serde_json::json!({
            "schema": 8, "kind": "simulator_domination_policy_pair",
            "policy": config.policy.tag, "seed": seed,
            "execution_order": if index % 2 == 0 { "off,on" } else { "on,off" },
            "profile": profile(seed, config.difficulty, config.max_turns, config.setup), "civilizations": off.civs,
            "focal_seat": 0, "focal_target": "domination",
            "rivals": if config.rival_host_tactics {
                "adaptive CIVVIS live bridge, soldiers at the live host's fitted strike/target/hold rates (--rival-host-tactics on); not Firaxis AI"
            } else {
                "adaptive CIVVIS live bridge; not Firaxis AI"
            },
            "forced_focal_policies": config.forced,
            "actions_identical": actions_identical,
            "off": off.outcome, "on": on.outcome,
        });
        serde_json::to_writer(&mut output, &row).map_err(|e| e.to_string())?;
        writeln!(output).map_err(|e| e.to_string())?;
        output.flush().map_err(|e| e.to_string())?;
        eprintln!("pair {}/{}, seed {seed}: wins off/on {wins:?}, domination {domination:?}, changed {changed}", index + 1, config.games);
    }
    if changed == 0 {
        return Err(
            "all paired action records are identical; this batch provides no behavioral contrast"
                .to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
#[path = "domination_pair_tests.rs"]
mod tests;
