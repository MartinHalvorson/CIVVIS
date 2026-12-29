//! Science race: one CIVVIS Science seat, armed exactly as the live bridge arms it, against five handicapped rivals, read on the seat's own Science-victory clock.
//!
//! ## Why this exists (2026-11-28)
//!
//! The live Deity benchmark is 1 CIVVIS seat + 5 Firaxis AI, 6 players,
//! Continents, Small, Online. Our Science lane there finishes about 30 turns
//! behind the rival that wins (`tools/clock_margin.py`), and the gene screen
//! cannot price that: it plays Prince self-play with six of our own seats and
//! reads a pooled win rate. This binary plays the live table instead and
//! reads one number per game that every game defines, the turn our seat's
//! Exoplanet Expedition lands, so two gene lists can be compared on paired
//! seeds in minutes.
//!
//! ## What one game is
//!
//! - **Our seat** (major `--seat`, default 0, the first mover as in a live
//!   game) is built the way `civvis_orders` builds it for `--victory science`:
//!   `AdvancedAi::targeting(VictoryTarget::Science)`, then
//!   `enable_live_bridge_universe` + `apply_gene_ledger_with_forced_live` on
//!   the `--with` list, then every `--without` tag disabled
//!   (`configure_live_bridge` in `src/bin/civvis_orders/agent.rs`). It plays the
//!   rung without its handicap (`GameOptions::handicap_exempt`), as a person's
//!   seat.
//! - **The five rival chairs** carry the rung's full handicap. `--field`
//!   chooses who sits in them: `calibrated` (default) is `oldguard`
//!   (`AdvancedAi::legacy`, the Elo table's closest stand-in for a Firaxis
//!   level) with a 62-tech space floor and space projects at 175%, the
//!   setting that matched the live Deity Diplomatic-off tables of
//!   2026-11-22..28 on 12 seeds: rival Science win t183.5 against live t188,
//!   rival science at t100/t150 1.03x/0.93x live, our seat 35.5 turns behind
//!   against live 36 (`docs/eval/2026-11-28-science-race.md`); its rivals
//!   hold half live's cities. `faithful` is the deployment genome on a lane
//!   hashed from the seed and chair, as `gene_screen --rivals
//!   firaxis-faithful` seats it, with that field's Immortal calibration
//!   (yield rung two below the game's, the live city pace, late science 75%,
//!   the same floor and project cost); at Deity its rivals win Culture from
//!   t120 and land Science 25 turns early. `faithful-raw` is the same chairs
//!   with no knob, `oldguard` and `stock` (`AdvancedAi::new`) bare. Each knob
//!   can be overridden one at a time.
//! - **The board** defaults to the benchmark: 6 majors on 74x46 Continents,
//!   9 city-states, Online speed to its 250-turn clock, barbarians at the
//!   game's rung, victories science, culture, domination and score (the
//!   Tournament 7 tables switch Diplomatic and Religious off).
//!
//! ## Reading a Culture seat
//!
//! Use `--victory culture --stop-at-first-victory`. `won_culture` counts an
//! actual Culture win. `first_victory.our_culture` and the fixed-turn marks
//! carry the visiting tourists and target from the game's victory tracker.
//! `first_victory.our_alive` distinguishes losses by elimination at that
//! point from later deaths in play-on. `culture` in a mark is civic yield.
//! `finish` still times only Science. `milestones` samples the first frame
//! of each world turn before a result. A concert's targeted Tourism
//! (including nearby pressure) can appear at the next frame or only in
//! the final result. The milestones stop even when Science plays on.
//!
//! ## What one row records
//!
//! The first decided result (who won, how and when: the live outcome), then,
//! unless `--stop-at-first-victory`, the game is played on past it
//! (`Game::play_on(PlayOnMode::Indefinite)`, which refuses every later crown)
//! so the turn our expedition lands is measured, not projected: `finish`.
//! `finish` is `null` when the seat had not landed by the turn limit
//! (`finish_censored`) or was eliminated. Beside it the clock-margin
//! projection (`tools/clock_margin.py`'s rule: the expedition's flight left
//! at its speed, or the launches left at the landed pace plus a base-speed
//! flight) at the first result and at the end, per-seat economy marks at
//! turns 50/75/100/125/150/175/200/225 (cities, population, yields with the
//! handicap, techs, boosted techs, civics, Campuses, districts), our science
//! and the best rival's every five turns, each major's Spaceport turn and
//! space-project turns, rival expedition landings, and our city-count turns.
//!
//! ⚠ Known biases, all shared by both arms of a paired comparison: seat 0
//! moves first (the old ladder proxy measured symmetric seat-0 wins 44 of
//! 114 against 20/29/21 for the others); after the first result the world is
//! played on, so `Game::turn_limit` reads `None` and the agents' remaining-
//! clock checks relax for the turns that follow; the rivals are our own
//! agent with Firaxis's bonuses, not Firaxis's AI.
//!
//! Usage:
//!   science_race --seeds 900001,900002 | --start-seed N --games N
//!                [--jobs N] [--out rows.jsonl] [--append] [--label NAME]
//!                [--with FILE|tag,tag] [--without FILE|tag,tag] [--strict-arm]
//!                [--victory science] [--seat 0] [--civ CIV]
//!                [--field calibrated|faithful|faithful-raw|oldguard|stock]
//!                [--rival-rung RUNG|-N|off] [--rival-pace on|off]
//!                [--rival-late-science PCT|off] [--rival-space-floor TECHS|off]
//!                [--rival-victory-pace PCT|off]
//!                [--rival-lanes science:9,culture:6,religious:4,own:2]
//!                [--difficulty deity] [--barbarians RUNG] [--players 6]
//!                [--width 74] [--height 46] [--city-states 9] [--turns 250]
//!                [--speed online] [--map WORLD_ID]
//!                [--victories science,culture,domination,score]
//!                [--stop-at-first-victory]
//!   science_race --arm --with FILE [--without FILE]   (print the arm with its active tags and exit)
//!
//! WORLD_ID is a lobby world map (default continents). Player count,
//! dimensions and city-states are separate options.
use civvis::ai::{AdvancedAi, Ai, VictoryTarget};
use civvis::game::{Action, Game, GameOptions, PlayOnMode, VictoryConditions};
use civvis::setup::MapScript;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// The rungs in ladder order, for `--rival-rung -N`.
const RUNGS: [&str; 8] = [
    "settler",
    "chieftain",
    "warlord",
    "prince",
    "king",
    "emperor",
    "immortal",
    "deity",
];

/// The four space projects, in launch order (`Game::is_space_project`).
const SPACE_PROJECTS: [&str; 4] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "launch_mars_colony",
    "exoplanet_expedition",
];

/// Turns at which every major's economy is written onto the row.
const MARKS: [u32; 8] = [50, 75, 100, 125, 150, 175, 200, 225];

/// Our science and the best rival's are sampled this often.
const SERIES_EVERY: u32 = 5;

/// `tools/clock_margin.py` `EXPEDITION_BASE_SPEED`: light years a turn with
/// no laser station, used only to time a flight that has not started.
const EXPEDITION_BASE_SPEED: f64 = 1.0;

/// The lanes a faithful chair pursues: `gene_screen`'s `LIVE_IMMORTAL_LANES`
/// (science 9 : culture 6 : religious 4 : own choice 2), with a religious
/// draw played as own choice when the table closes that victory.
const FAITHFUL_LANES: [(Option<VictoryTarget>, u64); 4] = [
    (Some(VictoryTarget::Science), 9),
    (Some(VictoryTarget::Culture), 6),
    (Some(VictoryTarget::Religion), 4),
    (None, 2),
];

/// `gene_screen`'s `FAITHFUL_LANE_SALT`, so a seed deals the same lanes.
const FAITHFUL_LANE_SALT: u64 = 0xFA17_4F01_1A4E_5EED;

/// `gene_screen`'s `RIVAL_PACE_BEST_EXTRA`: the one chair a game allows two
/// cities over the live curve, the live best rival's margin.
const RIVAL_PACE_BEST_EXTRA: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Chairs {
    Faithful,
    Oldguard,
    Stock,
}

/// Who sits in the rival chairs and the rival-only calibration knobs
/// (`GameOptions::ai_yield_rung`, `ai_late_science_pct`,
/// `ai_space_tech_floor`, `ai_space_project_cost_pct`, and
/// `AdvancedAi::set_rival_city_pace`).
#[derive(Clone, Debug, PartialEq)]
struct Field {
    name: String,
    chairs: Chairs,
    rung: Option<String>,
    pace: bool,
    late_science: Option<u32>,
    space_floor: Option<u32>,
    victory_pace: Option<u32>,
    /// The lane mix a faithful chair draws from (`--rival-lanes`).
    lanes: Vec<(Option<VictoryTarget>, u64)>,
}

impl Field {
    fn named(name: &str) -> Result<Field, String> {
        let bare = |chairs| Field {
            name: name.to_string(),
            chairs,
            rung: None,
            pace: false,
            late_science: None,
            space_floor: None,
            victory_pace: None,
            lanes: FAITHFUL_LANES.to_vec(),
        };
        match name {
            // docs/GENE_SCREEN.md, "Recalibrated to the live finish": rung
            // -2 + pace + late science 75 + space floor 62 + victory pace 175.
            "faithful" => Ok(Field {
                rung: Some("-2".to_string()),
                pace: true,
                late_science: Some(75),
                space_floor: Some(62),
                victory_pace: Some(175),
                ..bare(Chairs::Faithful)
            }),
            // Fitted 2026-11-28 to the live Deity Diplomatic-off tables
            // (module header).
            "calibrated" => Ok(Field {
                space_floor: Some(62),
                victory_pace: Some(175),
                ..bare(Chairs::Oldguard)
            }),
            "faithful-raw" => Ok(bare(Chairs::Faithful)),
            "oldguard" => Ok(bare(Chairs::Oldguard)),
            "stock" => Ok(bare(Chairs::Stock)),
            other => Err(format!(
                "unknown --field {other:?}; calibrated, faithful, faithful-raw, oldguard or stock"
            )),
        }
    }

    fn as_json(&self, difficulty: &str) -> Value {
        json!({
            "name": self.name,
            "chairs": format!("{:?}", self.chairs).to_lowercase(),
            "rung": self.rung.as_ref().map(|rung| resolve_rung(rung, difficulty)),
            "pace": self.pace,
            "late_science": self.late_science,
            "space_floor": self.space_floor,
            "victory_pace": self.victory_pace,
            "lanes": lanes_text(&self.lanes),
        })
    }
}

/// `-N` rungs below the game's, or a rung named outright.
fn resolve_rung(spec: &str, game_rung: &str) -> String {
    match spec
        .strip_prefix('-')
        .and_then(|steps| steps.parse::<usize>().ok())
    {
        Some(steps) => {
            let at = RUNGS
                .iter()
                .position(|rung| *rung == game_rung)
                .unwrap_or(0);
            RUNGS[at.saturating_sub(steps)].to_string()
        }
        None => spec.to_string(),
    }
}

/// `--rival-lanes science:9,culture:6,religious:4,own:2`: lane names as
/// `VictoryTarget` reads them, `own` for an untargeted chair.
fn parse_lanes(text: &str) -> Result<Vec<(Option<VictoryTarget>, u64)>, String> {
    let mut lanes = Vec::new();
    for part in text.split(',').filter(|part| !part.is_empty()) {
        let (name, weight) = part
            .split_once(':')
            .ok_or_else(|| format!("--rival-lanes {part:?}: lane:weight"))?;
        let weight: u64 = weight
            .parse()
            .map_err(|_| format!("--rival-lanes {part:?}: the weight is a whole number"))?;
        let lane = match name {
            "own" => None,
            name => Some(
                name.parse::<VictoryTarget>()
                    .map_err(|_| format!("--rival-lanes: unknown lane {name:?}"))?,
            ),
        };
        lanes.push((lane, weight));
    }
    if lanes.iter().map(|(_, weight)| weight).sum::<u64>() == 0 {
        return Err("--rival-lanes needs a positive weight".to_string());
    }
    Ok(lanes)
}

fn lanes_text(lanes: &[(Option<VictoryTarget>, u64)]) -> String {
    lanes
        .iter()
        .map(|(lane, weight)| format!("{}:{weight}", lane.map_or("own", VictoryTarget::as_str)))
        .collect::<Vec<_>>()
        .join(",")
}

/// One `faithful` chair's lane: `gene_screen::faithful_lane`'s hash over
/// `lanes`, with a religious draw played as own choice on a table that
/// closes that victory.
fn faithful_lane(
    seed: u64,
    offset: usize,
    religious_open: bool,
    lanes: &[(Option<VictoryTarget>, u64)],
) -> Option<VictoryTarget> {
    let total: u64 = lanes.iter().map(|(_, weight)| weight).sum();
    let mut rng = civvis::rng::Rng::new(
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(offset as u64)
            .wrapping_add(FAITHFUL_LANE_SALT),
    );
    let mut slot = rng.next_u64() % total;
    for &(target, weight) in lanes {
        if slot < weight {
            return target.filter(|lane| religious_open || *lane != VictoryTarget::Religion);
        }
        slot -= weight;
    }
    None
}

/// The arm our seat plays: the `--with` tags `civvis_orders` would seat and
/// the `--without` tags it would withhold, after its own validation.
#[derive(Clone, Debug, Default)]
struct Arm {
    label: String,
    victory: String,
    forced: Vec<&'static str>,
    withheld: Vec<&'static str>,
    /// Named in `--with` but already in the deployment genome: idempotent.
    already_deployed: Vec<String>,
    /// Named but not a tag this build can seat or withhold.
    refused: Vec<String>,
}

impl Arm {
    /// Validate the lists as `civvis_orders::forced_live_treatments` and
    /// `withhold_live_treatment` do. A name they would refuse is collected in
    /// `refused` (a hard error under `strict`): a live list written by an
    /// older or newer host binary names tags this build may not carry.
    fn resolve(
        label: String,
        victory: String,
        with: &[String],
        without: &[String],
        strict: bool,
    ) -> Result<Arm, String> {
        let mut arm = Arm {
            label,
            victory,
            ..Arm::default()
        };
        let deployed = civvis::ai::gene_ledger::deployment_treatments();
        for name in with {
            match civvis::ai::gene(name) {
                Some(gene)
                    if civvis::ai::gene_ledger::ledger_held_live_treatment(gene.tag)
                        || civvis::ai::gene_ledger::ledger_held_opt_in(gene.tag) =>
                {
                    if !arm.forced.contains(&gene.tag) {
                        arm.forced.push(gene.tag);
                    }
                }
                Some(gene) if deployed.contains(&gene.tag) => {
                    arm.already_deployed.push(name.clone());
                }
                _ => arm.refused.push(format!("with:{name}")),
            }
        }
        for name in without {
            match civvis::ai::gene(name) {
                Some(gene)
                    if gene.live()
                        || (gene.opt_in()
                            && civvis::ai::ledger_default_on(gene.tag) == Some(true)) =>
                {
                    if arm.forced.contains(&gene.tag) {
                        return Err(format!(
                            "{name:?} cannot be both --with and --without in one arm"
                        ));
                    }
                    if !arm.withheld.contains(&gene.tag) {
                        arm.withheld.push(gene.tag);
                    }
                }
                _ => arm.refused.push(format!("without:{name}")),
            }
        }
        if strict && !arm.refused.is_empty() {
            return Err(format!(
                "--strict-arm: {} name(s) this build cannot seat or withhold: {}",
                arm.refused.len(),
                arm.refused.join(", ")
            ));
        }
        Ok(arm)
    }

    /// `civvis_orders::victory_lane` + `configure_live_bridge`.
    fn seat(&self) -> AdvancedAi {
        let mut ai = if self.victory == "civvis" {
            AdvancedAi::new()
        } else {
            AdvancedAi::targeting(
                self.victory
                    .parse::<VictoryTarget>()
                    .expect("validated at startup"),
            )
        };
        // `enable_live_bridge` is exactly this with an empty list.
        ai.enable_live_bridge_universe();
        ai.apply_gene_ledger_with_forced_live(&self.forced);
        for tag in &self.withheld {
            let gene = civvis::ai::gene(tag).expect("validated at startup");
            (gene.disable)(&mut ai);
        }
        ai
    }

    /// The treatments the seat plays, as `civvis_orders` reports them.
    fn treatments(&self) -> Vec<&'static str> {
        let mut treatments =
            civvis::ai::gene_ledger::deployment_treatments_with_forced_live(&self.forced);
        treatments.retain(|tag| !self.withheld.contains(tag));
        treatments.sort_unstable();
        treatments
    }

    /// FNV-1a of the sorted, reported treatment list. Preserve the input
    /// order too. Some version setters clear a sibling even if both names
    /// remain in the report.
    fn hash(&self) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.treatments().join(",").bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    fn manifest(&self) -> Value {
        let mut manifest = self.as_json();
        manifest["active"] = json!(self.treatments());
        manifest
    }

    fn as_json(&self) -> Value {
        json!({
            "label": self.label,
            "victory": self.victory,
            "hash": self.hash(),
            "treatments": self.treatments().len(),
            "forced": self.forced.len(),
            "withheld": self.withheld.len(),
            "already_deployed": self.already_deployed.len(),
            "refused": self.refused,
        })
    }
}

#[derive(Clone, Debug)]
struct Config {
    seeds: Vec<u64>,
    jobs: usize,
    out: Option<String>,
    append: bool,
    seat: usize,
    civ: Option<String>,
    field: Field,
    difficulty: String,
    barbarians: String,
    players: usize,
    width: i32,
    height: i32,
    city_states: usize,
    turns: u32,
    speed: String,
    map: MapScript,
    victories: VictoryConditions,
    victories_text: String,
    play_on: bool,
}

/// Flags that take a value, and flags that stand alone.
const VALUE_FLAGS: [&str; 26] = [
    "--seeds",
    "--start-seed",
    "--games",
    "--jobs",
    "--out",
    "--label",
    "--with",
    "--without",
    "--victory",
    "--seat",
    "--civ",
    "--field",
    "--rival-rung",
    "--rival-pace",
    "--rival-late-science",
    "--rival-space-floor",
    "--rival-victory-pace",
    "--difficulty",
    "--barbarians",
    "--players",
    "--width",
    "--height",
    "--city-states",
    "--turns",
    "--speed",
    "--map",
];
const VALUE_FLAGS_MORE: [&str; 2] = ["--victories", "--rival-lanes"];
const BARE_FLAGS: [&str; 5] = [
    "--append",
    "--strict-arm",
    "--stop-at-first-victory",
    "--arm",
    "--help",
];

/// Every flag's value, refusing unknown and repeated flags: a second
/// `--with` that is silently ignored runs a different arm than the one asked
/// for (the old ladder proxy lost an afternoon to exactly that).
fn parse_flags(args: &[String]) -> Result<BTreeMap<String, Option<String>>, String> {
    let mut flags = BTreeMap::new();
    let mut at = 0;
    while at < args.len() {
        let flag = args[at].as_str();
        let value = if VALUE_FLAGS.contains(&flag) || VALUE_FLAGS_MORE.contains(&flag) {
            at += 1;
            Some(
                args.get(at)
                    .cloned()
                    .ok_or_else(|| format!("{flag} needs a value"))?,
            )
        } else if BARE_FLAGS.contains(&flag) {
            None
        } else {
            return Err(format!("unknown argument {flag:?} (see --help)"));
        };
        if flags.insert(flag.to_string(), value).is_some() {
            return Err(format!(
                "{flag} given twice; put every tag in one list or file"
            ));
        }
        at += 1;
    }
    Ok(flags)
}

/// A tag list: a file of tags (commas, whitespace or newlines; `#` starts a
/// comment) when the value names one, else the value itself, comma-separated.
fn tag_list(value: &str) -> Result<Vec<String>, String> {
    let text = if std::path::Path::new(value).is_file() {
        std::fs::read_to_string(value).map_err(|error| format!("{value}: {error}"))?
    } else {
        value.to_string()
    };
    Ok(text
        .lines()
        .map(|line| line.split('#').next().unwrap_or(""))
        .flat_map(|line| line.split(|c: char| c == ',' || c.is_whitespace()))
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect())
}

fn number<T: std::str::FromStr>(
    flags: &BTreeMap<String, Option<String>>,
    flag: &str,
    default: T,
) -> Result<T, String> {
    match flags.get(flag).and_then(Option::as_deref) {
        Some(text) => text
            .parse()
            .map_err(|_| format!("{flag} {text:?} is not a number")),
        None => Ok(default),
    }
}

/// An optional percentage or count: a number, or `off`.
fn knob(
    flags: &BTreeMap<String, Option<String>>,
    flag: &str,
    default: Option<u32>,
) -> Result<Option<u32>, String> {
    match flags.get(flag).and_then(Option::as_deref) {
        Some("off") => Ok(None),
        Some(text) => text
            .parse()
            .map(Some)
            .map_err(|_| format!("{flag} {text:?}: a number or off")),
        None => Ok(default),
    }
}

fn text(flags: &BTreeMap<String, Option<String>>, flag: &str) -> Option<String> {
    flags.get(flag).cloned().flatten()
}

fn world_map_ids() -> String {
    civvis::setup::world_map_scripts()
        .into_iter()
        .map(|spec| spec.id)
        .collect::<Vec<_>>()
        .join(", ")
}

fn parse(args: &[String]) -> Result<(Config, Arm, bool), String> {
    let flags = parse_flags(args)?;
    if flags.contains_key("--help") {
        return Err(String::new());
    }
    let seeds: Vec<u64> = match (text(&flags, "--seeds"), flags.contains_key("--start-seed")) {
        (Some(_), true) => return Err("--seeds or --start-seed, not both".to_string()),
        (Some(list), false) => tag_list(&list)?
            .iter()
            .map(|seed| {
                seed.parse()
                    .map_err(|_| format!("--seeds: {seed:?} is not a seed"))
            })
            .collect::<Result<_, _>>()?,
        (None, true) => {
            let start: u64 = number(&flags, "--start-seed", 0)?;
            let games: u64 = number(&flags, "--games", 1)?;
            (start..start + games).collect()
        }
        (None, false) => Vec::new(),
    };
    let difficulty = text(&flags, "--difficulty").unwrap_or_else(|| "deity".to_string());
    if !RUNGS.contains(&difficulty.as_str()) {
        return Err(format!(
            "unknown --difficulty {difficulty:?}; one of {RUNGS:?}"
        ));
    }
    let mut field = Field::named(&text(&flags, "--field").unwrap_or_else(|| "calibrated".into()))?;
    if let Some(rung) = text(&flags, "--rival-rung") {
        field.rung = match rung.as_str() {
            "off" => None,
            spec if spec.starts_with('-') || RUNGS.contains(&spec) => Some(spec.to_string()),
            spec => return Err(format!("--rival-rung {spec:?}: a rung, -N or off")),
        };
    }
    if let Some(pace) = text(&flags, "--rival-pace") {
        field.pace = match pace.as_str() {
            "on" => true,
            "off" => false,
            other => return Err(format!("--rival-pace {other:?}: on or off")),
        };
    }
    field.late_science = knob(&flags, "--rival-late-science", field.late_science)?;
    field.space_floor = knob(&flags, "--rival-space-floor", field.space_floor)?;
    field.victory_pace = knob(&flags, "--rival-victory-pace", field.victory_pace)?;
    if let Some(lanes) = text(&flags, "--rival-lanes") {
        if field.chairs != Chairs::Faithful {
            return Err("--rival-lanes deals a faithful chair's lane; use --field faithful".into());
        }
        field.lanes = parse_lanes(&lanes)?;
    }
    if field.pace && field.chairs != Chairs::Faithful {
        return Err("--rival-pace caps a faithful chair's city plan; use --field faithful".into());
    }
    let victories_text = text(&flags, "--victories")
        .unwrap_or_else(|| "science,culture,domination,score".to_string());
    let victories = VictoryConditions::parse(&victories_text)?;
    let map_id = text(&flags, "--map").unwrap_or_else(|| "continents".to_string());
    let map = MapScript::from_id(&map_id)
        .filter(|script| !script.is_battlefield())
        .ok_or_else(|| format!("--map {map_id:?}: choose a world map ({})", world_map_ids()))?;
    let players: usize = number(&flags, "--players", 6)?;
    let seat: usize = number(&flags, "--seat", 0)?;
    if players < 2 || seat >= players {
        return Err(format!("--seat {seat} is not a major of {players}"));
    }
    let civ = text(&flags, "--civ");
    if civ.is_some() && seat != 0 {
        return Err("--civ names seat 0's civilization; use it with --seat 0".to_string());
    }
    let victory = text(&flags, "--victory").unwrap_or_else(|| "science".to_string());
    if victory != "civvis" && victory.parse::<VictoryTarget>().is_err() {
        return Err(format!("unknown --victory {victory:?}"));
    }
    let with = text(&flags, "--with")
        .map(|value| tag_list(&value))
        .transpose()?
        .unwrap_or_default();
    let without = text(&flags, "--without")
        .map(|value| tag_list(&value))
        .transpose()?
        .unwrap_or_default();
    let label = text(&flags, "--label").unwrap_or_else(|| {
        text(&flags, "--with")
            .map(|value| {
                std::path::Path::new(&value)
                    .file_stem()
                    .map_or(value.clone(), |stem| stem.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "ledger".to_string())
    });
    let arm = Arm::resolve(
        label,
        victory,
        &with,
        &without,
        flags.contains_key("--strict-arm"),
    )?;
    let config = Config {
        seeds,
        jobs: number(&flags, "--jobs", 1usize)?.max(1),
        out: text(&flags, "--out"),
        append: flags.contains_key("--append"),
        seat,
        civ,
        field,
        barbarians: text(&flags, "--barbarians").unwrap_or_else(|| difficulty.clone()),
        difficulty,
        players,
        width: number(&flags, "--width", 74)?,
        height: number(&flags, "--height", 46)?,
        city_states: number(&flags, "--city-states", 9)?,
        turns: number(&flags, "--turns", 250)?,
        speed: text(&flags, "--speed").unwrap_or_else(|| "online".to_string()),
        map,
        victories,
        victories_text,
        play_on: !flags.contains_key("--stop-at-first-victory"),
    };
    Ok((config, arm, flags.contains_key("--arm")))
}

fn record_milestones(g: &Game, pid: usize, seen: &mut BTreeMap<&'static str, u32>) {
    let player = &g.players[pid];
    for (key, reached) in [
        (
            "humanism",
            player.civics.contains(&civvis::name!("humanism")),
        ),
        (
            "cold_war",
            player.civics.contains(&civvis::name!("cold_war")),
        ),
        (
            "targeted_tourism",
            player.targeted_tourism.values().any(|&amount| amount > 0.0),
        ),
        (
            "chemistry",
            player.techs.contains(&civvis::name!("chemistry")),
        ),
        (
            "rocketry",
            player.techs.contains(&civvis::name!("rocketry")),
        ),
    ] {
        if reached {
            seen.entry(key).or_insert(g.turn);
        }
    }
}

fn culture_race(g: &Game, pid: usize) -> Value {
    // The leading score normalizes only the Score race.
    let races = g.victory_races(pid, 0);
    json!({
        "tourists": races.foreign_tourists,
        "target": races.culture_target,
        "targeted_tourism": round1(g.players[pid].targeted_tourism.values().sum()),
        "percent": round1(races.culture),
    })
}

/// One major's economy at a mark, and whether seat `us` has met it (the
/// live marks read the best MET rival).
fn sample(g: &Game, pid: usize, us: usize) -> Value {
    let _memo = g.query_memo();
    let cities = g.player_city_ids(pid);
    let mut yields = g.player_yield_extras(pid);
    let (mut population, mut campuses, mut districts) = (0i64, 0usize, 0usize);
    let mut theaters = 0;
    for cid in &cities {
        yields.add(g.city_yields(*cid));
        if let Some(city) = g.cities.get(cid) {
            population += i64::from(city.pop);
            districts += city
                .districts
                .keys()
                .filter(|name| name.as_str() != "city_center")
                .count();
            if g.city_has_district_family(city, civvis::name!("campus")) {
                campuses += 1;
            }
            if g.city_has_district_family(city, civvis::name!("theater_square")) {
                theaters += 1;
            }
        }
    }
    let player = &g.players[pid];
    json!({
        "alive": player.alive,
        "cities": cities.len(),
        "pop": population,
        "science": round1(yields.science),
        "production": round1(yields.production),
        "culture": round1(yields.culture),
        "theaters": theaters,
        "faith": round1(yields.faith),
        "tourism": round1(g.tourism_per_turn(pid)),
        "culture_race": culture_race(g, pid),
        "gold": round1(yields.gold),
        "techs": player.techs.len(),
        "boosted_techs": player.boosted_techs.len(),
        "civics": player.civics.len(),
        "campuses": campuses,
        "districts": districts,
        "score": g.score(pid),
        "met": pid == us || g.has_met(us, pid),
    })
}

fn science(g: &Game, pid: usize) -> f64 {
    let mut yields = g.player_yield_extras(pid);
    for cid in g.player_city_ids(pid) {
        yields.add(g.city_yields(cid));
    }
    yields.science
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Space projects landed, of four.
fn stages(g: &Game, pid: usize) -> usize {
    SPACE_PROJECTS
        .iter()
        .filter(|project| g.players[pid].science_projects.contains(**project))
        .count()
}

/// `tools/clock_margin.py` `_science_turns`: turns until an expedition lands,
/// from the flight left at its speed, or the launches left at the landed
/// pace plus a base-speed flight. `None` with fewer than two launches landed
/// and none flying: no honest estimate.
fn science_turns(stages: usize, svp: f64, needed: f64, rate: f64, landed: &[u32]) -> Option<f64> {
    if needed <= 0.0 {
        return None;
    }
    if stages >= 4 {
        return Some(round1(
            (needed - svp).max(0.0) / rate.max(EXPEDITION_BASE_SPEED),
        ));
    }
    if landed.len() < 2 {
        return None;
    }
    let gap = f64::from(landed[landed.len() - 1] - landed[0]) / (landed.len() - 1) as f64;
    Some(round1(
        (4 - stages) as f64 * gap + needed / EXPEDITION_BASE_SPEED,
    ))
}

/// Our seat's projected finish turn on this board.
fn projected_finish(g: &Game, pid: usize, projects: &BTreeMap<String, u32>) -> Option<f64> {
    let mut landed: Vec<u32> = SPACE_PROJECTS
        .iter()
        .filter_map(|project| projects.get(*project).copied())
        .collect();
    landed.sort_unstable();
    science_turns(
        stages(g, pid),
        g.science_victory_points(pid),
        g.science_victory_points_needed(pid),
        g.exoplanet_speed(pid),
        &landed,
    )
    .map(|turns| round1(f64::from(g.turn) + turns))
}

/// The share of the lane done, clock_margin's `progress`: (launches + the
/// expedition's flown share) / 5.
fn progress(g: &Game, pid: usize) -> f64 {
    let stages = stages(g, pid);
    let needed = g.science_victory_points_needed(pid);
    let share = if stages >= 4 && needed > 0.0 {
        (g.science_victory_points(pid) / needed).min(1.0)
    } else {
        0.0
    };
    (stages as f64 + share) / 5.0
}

fn landed(g: &Game, pid: usize) -> bool {
    g.players[pid]
        .science_projects
        .contains("exoplanet_expedition")
        && g.players[pid].exoplanet_distance >= g.science_victory_points_needed(pid)
}

fn rival_seat(cfg: &Config, seed: u64, offset: usize) -> AdvancedAi {
    match cfg.field.chairs {
        Chairs::Oldguard => AdvancedAi::legacy(),
        Chairs::Stock => AdvancedAi::new(),
        Chairs::Faithful => {
            // The deployment genome: the universe with the ledger applied,
            // what `faithful_rival_seat` seats in `gene_screen`.
            let mut ai = AdvancedAi::new();
            ai.enable_engine_repairs();
            if let Some(lane) =
                faithful_lane(seed, offset, cfg.victories.religious, &cfg.field.lanes)
            {
                ai.retarget(lane);
            }
            if cfg.field.pace {
                // The best-rival chair rotates with the seed, not the seat.
                let best = (seed % (cfg.players as u64 - 1)) as usize;
                ai.set_rival_city_pace(if offset == best {
                    RIVAL_PACE_BEST_EXTRA
                } else {
                    0
                });
            }
            ai
        }
    }
}

fn run_one(cfg: &Config, arm: &Arm, seed: u64) -> Value {
    let started = Instant::now();
    let mut g = Game::new_with(GameOptions {
        speed: cfg.speed.clone(),
        map_script: cfg.map,
        randomize_civs: true,
        civs: cfg.civ.iter().cloned().collect(),
        victory_conditions: cfg.victories,
        difficulty: cfg.difficulty.clone(),
        barbarian_difficulty: cfg.barbarians.clone(),
        fixed_barbarian_level: true,
        handicap_exempt: BTreeSet::from([cfg.seat]),
        ai_yield_rung: cfg
            .field
            .rung
            .as_ref()
            .map(|rung| resolve_rung(rung, &cfg.difficulty)),
        ai_space_project_cost_pct: cfg.field.victory_pace,
        ai_late_science_pct: cfg.field.late_science,
        ai_space_tech_floor: cfg.field.space_floor,
        ..GameOptions::new(
            cfg.players,
            cfg.width,
            cfg.height,
            seed,
            cfg.turns,
            cfg.city_states,
        )
    });
    let majors: Vec<usize> = (0..g.players.len())
        .filter(|&pid| g.players[pid].is_major())
        .collect();
    let us = majors[cfg.seat];
    let mut ais: Vec<AdvancedAi> = Vec::with_capacity(g.players.len());
    let mut offset = 0;
    for pid in 0..g.players.len() {
        ais.push(if pid == us {
            arm.seat()
        } else if majors.contains(&pid) {
            offset += 1;
            rival_seat(cfg, seed, offset - 1)
        } else {
            AdvancedAi::new()
        });
    }
    let civs: Vec<String> = majors
        .iter()
        .map(|&pid| g.players[pid].civ.clone())
        .collect();

    let mut marks: BTreeMap<u32, Vec<Value>> = BTreeMap::new();
    let mut series: Vec<(u32, f64, f64)> = Vec::new();
    let mut projects: BTreeMap<usize, BTreeMap<String, u32>> = BTreeMap::new();
    let mut spaceport: BTreeMap<usize, u32> = BTreeMap::new();
    let mut rival_landed: BTreeMap<usize, u32> = BTreeMap::new();
    let mut city_turns: Vec<u32> = Vec::new();
    let mut war_turns = 0u32;
    let mut first: Option<Value> = None;
    let mut finish: Option<u32> = None;
    let mut observed = None;
    let mut milestones = BTreeMap::new();

    g.set_fog_memory(ais.iter().any(|ai| ai.uses_player_observation()));
    g.set_war_ledger(false);
    loop {
        if let Some(winner) = g.winner {
            let kind = g.victory_type.clone().unwrap_or_default();
            if first.is_none() {
                first = Some(json!({
                    "turn": g.reported_turn(),
                    "seat": majors.iter().position(|&pid| pid == winner),
                    "civ": g.players[winner].civ,
                    "victory": kind,
                    "ours": winner == us,
                    "our_alive": g.players[us].alive,
                    "our_culture": culture_race(&g, us),
                    "our_projected_finish": projected_finish(&g, us, projects.entry(us).or_default()),
                    "our_progress": round1(progress(&g, us) * 100.0) / 100.0,
                }));
            }
            if winner == us && kind == "science" {
                finish = Some(g.turn);
                break;
            }
            if !cfg.play_on || !g.players[us].alive || !g.play_on(PlayOnMode::Indefinite) {
                break;
            }
            continue;
        }
        if g.turn > g.max_turns || g.is_draw() {
            break;
        }
        if observed != Some(g.turn) {
            observed = Some(g.turn);
            if first.is_none() && g.players[us].alive {
                record_milestones(&g, us, &mut milestones);
            }
            for &pid in &majors {
                for project in SPACE_PROJECTS {
                    if g.players[pid].science_projects.contains(project) {
                        projects
                            .entry(pid)
                            .or_default()
                            .entry(project.to_string())
                            .or_insert(g.turn);
                    }
                }
                if !spaceport.contains_key(&pid)
                    && g.player_city_ids(pid).iter().any(|cid| {
                        g.cities.get(cid).is_some_and(|city| {
                            g.city_has_district_family(city, civvis::name!("spaceport"))
                        })
                    })
                {
                    spaceport.insert(pid, g.turn);
                }
                if pid != us && !rival_landed.contains_key(&pid) && landed(&g, pid) {
                    rival_landed.insert(pid, g.turn);
                }
            }
            let cities = g.player_city_ids(us).len();
            while city_turns.len() + 1 < cities {
                city_turns.push(g.turn);
            }
            if majors
                .iter()
                .any(|&pid| pid != us && g.players[pid].alive && g.is_at_war(us, pid))
            {
                war_turns += 1;
            }
            if g.turn.is_multiple_of(SERIES_EVERY) {
                let _memo = g.query_memo();
                let best = majors
                    .iter()
                    .filter(|&&pid| pid != us && g.players[pid].alive)
                    .map(|&pid| science(&g, pid))
                    .fold(0.0, f64::max);
                series.push((g.turn, round1(science(&g, us)), round1(best)));
            }
            if MARKS.contains(&g.turn) {
                marks.insert(
                    g.turn,
                    majors.iter().map(|&pid| sample(&g, pid, us)).collect(),
                );
            }
        }
        let pid = g.current;
        if pid == us {
            if !g.players[us].alive {
                break;
            }
            // Played on, the engine crowns nobody: the expedition landing
            // at the start of our own turn is the finish.
            if g.played_on() && landed(&g, us) {
                finish = Some(g.turn);
                break;
            }
        }
        ais[pid].take_turn(&mut g, pid);
        if g.winner.is_none() && g.current == pid {
            let _ = g.apply(pid, &Action::EndTurn);
        }
    }

    let our_projects = projects.remove(&us).unwrap_or_default();
    let alive = g.players[us].alive;
    let censored = finish.is_none() && alive;
    let seat_of = |pid: usize| majors.iter().position(|&p| p == pid).unwrap_or(pid);
    let rival_projects: BTreeMap<String, BTreeMap<String, u32>> = projects
        .into_iter()
        .map(|(pid, list)| (seat_of(pid).to_string(), list))
        .collect();
    let first = first.unwrap_or(Value::Null);
    json!({
        "seed": seed,
        "arm": arm.as_json(),
        "field": cfg.field.as_json(&cfg.difficulty),
        "difficulty": cfg.difficulty,
        "barbarians": cfg.barbarians,
        "shape": format!(
            "{}p {:?} {}x{} cs{} {} {}",
            cfg.players, cfg.map, cfg.width, cfg.height, cfg.city_states, cfg.speed, cfg.turns
        ),
        "victories": cfg.victories_text,
        "play_on": cfg.play_on,
        "seat": cfg.seat,
        "civs": civs,
        "commit": std::env::var("CIVVIS_COMMIT").ok(),
        "first_victory": first,
        "milestones": milestones,
        "won": first["ours"] == true,
        "won_science": first["ours"] == true && first["victory"] == "science",
        "won_culture": first["ours"] == true && first["victory"] == "culture",
        "finish": finish,
        "finish_censored": censored,
        "eliminated": !alive,
        "projected_end": if finish.is_none() && alive {
            projected_finish(&g, us, &our_projects)
        } else {
            None
        },
        "progress_end": round1(progress(&g, us) * 100.0) / 100.0,
        "turn_end": g.turn,
        "our_projects": our_projects,
        "rival_projects": rival_projects,
        "spaceport": spaceport.iter().map(|(&pid, &turn)| (seat_of(pid).to_string(), turn)).collect::<BTreeMap<_, _>>(),
        "rival_landed": rival_landed.iter().map(|(&pid, &turn)| (seat_of(pid).to_string(), turn)).collect::<BTreeMap<_, _>>(),
        "city_turns": city_turns,
        "cities_lost": g.cities.values().filter(|city| city.original_owner == us && city.owner != us).count(),
        "war_turns": war_turns,
        "marks": marks.iter().map(|(turn, seats)| (turn.to_string(), seats.clone())).collect::<BTreeMap<_, _>>(),
        "science_series": series,
        "secs": round1(started.elapsed().as_secs_f64()),
    })
}

fn usage() -> ! {
    eprintln!(
        "{}",
        include_str!("science_race.rs")
            .lines()
            .skip_while(|line| !line.starts_with("//! Usage:"))
            .take_while(|line| line.starts_with("//!"))
            .map(|line| line.trim_start_matches("//!").trim_start_matches(' '))
            .collect::<Vec<_>>()
            .join("\n")
    );
    eprintln!("World maps: {}", world_map_ids());
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cfg, arm, arm_only) = match parse(&args) {
        Ok(parsed) => parsed,
        Err(error) if error.is_empty() => usage(),
        Err(error) => {
            eprintln!("science_race: {error}");
            std::process::exit(2);
        }
    };
    eprintln!(
        "arm {} · {} treatments (hash {}) · {} forced · {} withheld · {} already deployed · {} refused{}",
        arm.label,
        arm.treatments().len(),
        arm.hash(),
        arm.forced.len(),
        arm.withheld.len(),
        arm.already_deployed.len(),
        arm.refused.len(),
        if arm.refused.is_empty() {
            String::new()
        } else {
            format!(": {}", arm.refused.join(" "))
        }
    );
    if arm_only {
        println!("{}", arm.manifest());
        return;
    }
    if cfg.seeds.is_empty() {
        eprintln!("science_race: no seeds (--seeds LIST or --start-seed N --games N)");
        std::process::exit(2);
    }
    eprintln!(
        "field {} · {} · victories {} · {} seeds · {} jobs",
        cfg.field.as_json(&cfg.difficulty),
        cfg.difficulty,
        cfg.victories_text,
        cfg.seeds.len(),
        cfg.jobs
    );
    let out = cfg.out.as_ref().map(|path| {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .append(cfg.append)
            .create(cfg.append)
            .create_new(!cfg.append)
            .open(path)
            .unwrap_or_else(|error| {
                eprintln!("science_race: --out {path}: {error} (use --append to add to it)");
                std::process::exit(2);
            });
        Mutex::new(file)
    });
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..cfg.jobs.min(cfg.seeds.len()) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                let Some(&seed) = cfg.seeds.get(index) else {
                    break;
                };
                let row = run_one(&cfg, &arm, seed);
                eprintln!(
                    "seed {seed} [{}]: first {} {} t{} (ours {}) · finish {} · projected {} · sci100 {} · secs {}",
                    arm.label,
                    row["first_victory"]["civ"].as_str().unwrap_or("-"),
                    row["first_victory"]["victory"].as_str().unwrap_or("none"),
                    row["first_victory"]["turn"],
                    row["won"],
                    row["finish"],
                    row["first_victory"]["our_projected_finish"],
                    row["marks"]["100"][cfg.seat]["science"],
                    row["secs"]
                );
                match &out {
                    Some(file) => {
                        let mut file = file.lock().expect("one writer at a time");
                        writeln!(file, "{row}").expect("write the row");
                        file.flush().expect("flush the row");
                    }
                    None => println!("{row}"),
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn culture_marks_use_visitors_and_the_rival_bar_separately_from_civic_yield() {
        let mut game = Game::new_full(2, 30, 20, 79_208, 250, 0, false);
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        game.players[1].culture_lifetime = 1_000.0;
        game.players[0].tourism_lifetime = 2_000.0;
        let mark = sample(&game, 0, 0);
        assert_eq!(game.domestic_tourists(1), 5);
        assert_eq!(
            mark["culture_race"]["target"],
            game.domestic_tourists(1) + 1
        );
        assert_eq!(mark["culture_race"]["tourists"], game.foreign_tourists(0));
        assert_eq!(mark["culture_race"]["percent"], 83.3);
        assert!(mark["culture"].is_number());
        assert!(mark["tourism"].is_number());
    }

    #[test]
    fn milestone_turns_are_first_observations_for_one_seat() {
        let mut game = Game::new_full(2, 30, 20, 79_210, 250, 0, false);
        let mut seen = BTreeMap::new();
        game.turn = 120;
        game.players[0].civics.insert(civvis::name!("cold_war"));
        game.players[1].techs.insert(civvis::name!("rocketry"));
        record_milestones(&game, 0, &mut seen);
        game.turn = 125;
        game.players[0].techs.insert(civvis::name!("chemistry"));
        game.players[0].targeted_tourism.insert(1, 750.0);
        record_milestones(&game, 0, &mut seen);
        assert_eq!(seen["cold_war"], 120);
        assert_eq!(seen["chemistry"], 125);
        assert_eq!(seen["targeted_tourism"], 125);
        assert!(!seen.contains_key("rocketry"));
        assert_eq!(culture_race(&game, 0)["targeted_tourism"], 750.0);
    }

    #[test]
    fn the_projection_is_clock_margins_rule() {
        // Flying: the distance left at its speed, never below base speed.
        assert_eq!(
            science_turns(4, 30.0, 50.0, 2.0, &[100, 110, 120]),
            Some(10.0)
        );
        assert_eq!(science_turns(4, 30.0, 50.0, 0.0, &[]), Some(20.0));
        // Two launches landed ten turns apart: two more at that pace, then
        // the whole flight at base speed.
        assert_eq!(science_turns(2, 0.0, 50.0, 0.0, &[150, 160]), Some(70.0));
        // One launch is no pace.
        assert_eq!(science_turns(1, 0.0, 50.0, 0.0, &[150]), None);
        assert_eq!(science_turns(4, 0.0, 0.0, 1.0, &[]), None);
    }

    #[test]
    fn a_lane_mix_reads_back_as_written() {
        let lanes = parse_lanes("science:9,culture:6,religious:4,own:2").unwrap();
        assert_eq!(lanes, FAITHFUL_LANES.to_vec());
        assert_eq!(lanes_text(&lanes), "science:9,culture:6,religious:4,own:2");
        assert!(parse_lanes("science").is_err());
        assert!(parse_lanes("chess:3").is_err());
        assert!(parse_lanes("science:0").is_err());
        // A science-only mix deals every chair the science lane.
        let only = parse_lanes("science:1").unwrap();
        assert!((0..50u64)
            .all(|seed| { faithful_lane(seed, 0, false, &only) == Some(VictoryTarget::Science) }));
    }

    #[test]
    fn a_relative_rung_counts_down_the_ladder() {
        assert_eq!(resolve_rung("-2", "deity"), "emperor");
        assert_eq!(resolve_rung("-9", "king"), "settler");
        assert_eq!(resolve_rung("immortal", "deity"), "immortal");
    }

    #[test]
    fn a_closed_religious_table_plays_a_religious_draw_as_own_choice() {
        let mut religious_draws = 0;
        for seed in 0..400u64 {
            for offset in 0..5 {
                let open = faithful_lane(seed, offset, true, &FAITHFUL_LANES);
                let closed = faithful_lane(seed, offset, false, &FAITHFUL_LANES);
                if open == Some(VictoryTarget::Religion) {
                    religious_draws += 1;
                    assert_eq!(closed, None);
                } else {
                    assert_eq!(closed, open);
                }
            }
        }
        assert!(religious_draws > 0, "the mix deals religious chairs");
    }

    #[test]
    fn every_lobby_world_is_measurable_with_the_requested_seat() {
        assert_eq!(parse(&[]).unwrap().0.map, MapScript::Continents);
        for spec in civvis::setup::world_map_scripts() {
            let flags = ["--map", spec.id, "--players", "4", "--seat", "3"].map(str::to_string);
            let (cfg, _, _) = parse(&flags).unwrap();
            assert_eq!(cfg.map, spec.script, "{}", spec.id);
            assert_eq!((cfg.players, cfg.seat), (4, 3));
        }
        let islands = parse(&["--map".into(), "archipelago".into()]).unwrap().0;
        assert_eq!(islands.map, MapScript::Islands);
    }

    #[test]
    fn a_battle_or_unknown_map_cannot_start_a_world_race() {
        for id in ["battlefield", "tactics_ocean", "trafalgar", "bogus"] {
            let err = parse(&["--map".into(), id.into()]).err().unwrap();
            assert!(err.contains(id) && err.contains("islands") && err.contains("continents"));
        }
    }

    #[test]
    fn a_repeated_or_unknown_flag_is_refused() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(parse_flags(&args(&["--with", "a", "--with", "b"])).is_err());
        assert!(parse_flags(&args(&["--on", "a"])).is_err());
        assert!(parse_flags(&args(&["--with"])).is_err());
        let flags = parse_flags(&args(&["--seeds", "1,2", "--append"])).unwrap();
        assert_eq!(flags["--seeds"].as_deref(), Some("1,2"));
        assert_eq!(flags["--append"], None);
    }

    #[test]
    fn a_tag_list_reads_commas_lines_and_comments() {
        assert_eq!(
            tag_list("a,b ,c").unwrap(),
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        let path =
            std::env::temp_dir().join(format!("science_race_tags_{}.txt", std::process::id()));
        std::fs::write(&path, "a # first\n\n b,c\n# all comment\n").unwrap();
        let tags = tag_list(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            tags,
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
    }

    /// The seat is the live bridge's: with no list it is `enable_live_bridge`
    /// on the Science target, the same treatments `civvis_orders` reports.
    #[test]
    fn an_empty_arm_plays_the_deployment_genome() {
        let arm = Arm::resolve("ledger".into(), "science".into(), &[], &[], true).unwrap();
        assert_eq!(arm.forced.len(), 0);
        let mut treatments = civvis::ai::gene_ledger::deployment_treatments();
        treatments.sort_unstable();
        assert_eq!(arm.treatments(), treatments);
        assert_eq!(arm.manifest()["active"], json!(treatments));
        assert_eq!(arm.manifest()["treatments"], treatments.len());
        assert!(arm.as_json().get("active").is_none());
        assert!(Arm::resolve(
            "x".into(),
            "science".into(),
            &["no-such-gene".to_string()],
            &[],
            true
        )
        .is_err());
        let lenient = Arm::resolve(
            "x".into(),
            "science".into(),
            &["no-such-gene".to_string()],
            &[],
            false,
        )
        .unwrap();
        assert_eq!(lenient.refused, vec!["with:no-such-gene".to_string()]);
    }
}
