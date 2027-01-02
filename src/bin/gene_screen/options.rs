//! What the command line asks for, read once and checked before a game is
//! played. A batch that would not be the one its flags describe is refused.

use super::*;
use civvis::game::VictoryConditions;
use std::ops::RangeInclusive;

/// Say why the screen cannot run as asked, and stop.
pub(super) fn refuse(why: impl std::fmt::Display) -> ! {
    eprintln!("{why}");
    std::process::exit(2);
}

/// Why the measured seat cannot play `--seat-civ CIV`, or `None` when the
/// lobby seats it.
///
/// ⚠ A screen's lobby is Civilization VI's, and the game seats a named
/// civilization only from its lobby's roster (`civvis::game::seat_civs`: a
/// name outside it "is ignored rather than fatal"). Until 2026-12-26 this
/// asked only whether the roster lists the name, so its 21 civilizations
/// from outside Civilization VI were accepted, the measured seat played a
/// shuffled one in their place, and a sweep of 630 games was read under
/// names nobody had played.
pub(super) fn seat_civ_refusal(civ: &str) -> Option<String> {
    if !civvis::leader_roster::is_selectable(civ) {
        return Some(format!("--seat-civ {civ}: not a selectable civilization"));
    }
    if !civvis::leader_roster::uses_civ6_mechanics(civ) {
        return Some(format!(
            "--seat-civ {civ}: not a Civilization VI civilization, so the lobby would seat \
             another in its place"
        ));
    }
    None
}

/// The value of `flag` as `parse` reads it. A value that does not parse is
/// refused under the flag's own name.
fn parsed<T, E: std::fmt::Display>(
    args: &[String],
    flag: &str,
    parse: impl FnOnce(&str) -> Result<T, E>,
) -> Option<T> {
    text(args, flag).map(|spec| parse(&spec).unwrap_or_else(|why| refuse(format!("{flag}: {why}"))))
}

/// The whole number after `flag`, held to `range`, when the flag is given. A
/// value that is no number reads as `default`.
fn knob(args: &[String], flag: &str, default: i64, range: RangeInclusive<i64>) -> Option<u32> {
    present(args, flag)
        .then(|| number(args, flag, default).clamp(*range.start(), *range.end()) as u32)
}

/// The genes this build knows, each with the state an unscreened seat plays it
/// in: the deployment genome's, or under `--live-genome` the live seat's.
///
/// The live seat forces some 300 tags beside the ledger's defaults, and a gene
/// that only matters beside a forced one (a faith war only opens under
/// `faith-war-before-the-flip-2`) reads as something else against the
/// deployment genome.
pub(super) fn genes_in_force(args: &[String]) -> Vec<Gene> {
    let mut genes = gene_table();
    let Some(path) = text(args, "--live-genome") else {
        return genes;
    };
    let on = std::fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| live_genome_tags(&text))
        .unwrap_or_else(|error| refuse(format!("--live-genome {path}: {error}")));
    if on.is_empty() {
        // It would turn every gene off.
        refuse(format!("--live-genome {path}: names no tags"));
    }
    let left_out = defaults_left_out(&genes, &on);
    let unknown = apply_live_genome(&mut genes, &on);
    eprintln!(
        "live genome: {} of {} genes on from {path}; {} named tag(s) this build does not carry",
        genes.iter().filter(|gene| gene.default_on).count(),
        genes.len(),
        unknown.len()
    );
    if left_out > FEW_DEFAULTS {
        eprintln!(
            "⚠ {left_out} rules that are on by default are off in {path}. The list is the \
             seat's whole genome, not an addition to the defaults: a live seat plays the \
             defaults (docs/gene_ledger.json, `deployment_genome`) and deploy/live-force-on.txt \
             together."
        );
    }
    genes
}

/// How many defaults a list may leave out before it reads as an addition to
/// them. A live seat's own list withholds a few, and an arm of a test takes out
/// up to a block of 25; `deploy/live-force-on.txt` alone, which two sessions
/// passed by mistake, left out 101 on 2026-11-13 and 195 on 2026-12-24.
const FEW_DEFAULTS: usize = 40;

/// The genes that are on by default and off under the list `on`.
fn defaults_left_out(genes: &[Gene], on: &LiveGenome) -> usize {
    genes
        .iter()
        .filter(|gene| gene.default_on && !on.contains_key(gene.tag))
        .count()
}

/// The lanes and tags of a `--lane-genes` file, each one known.
pub(super) fn read_lane_genes(text: &str) -> Result<BTreeMap<String, Vec<String>>, String> {
    let lanes: BTreeMap<String, Vec<String>> =
        serde_json::from_str(text).map_err(|why| why.to_string())?;
    for (lane, tags) in &lanes {
        civvis::ai::player::parse_targets(lane)?;
        if let Some(tag) = tags.iter().find(|tag| civvis::ai::gene(tag).is_none()) {
            return Err(format!("no gene is called {tag:?}"));
        }
    }
    Ok(lanes)
}

/// The switches the seats read as they are built, set once for the process.
pub(super) fn set_process_switches(args: &[String]) {
    // See `HOST_JOIN_OFF`.
    if present(args, "--no-host-join") {
        let _ = HOST_JOIN_OFF.set(());
    }
    // See `ASSIGNED_LANES_STAY`.
    if present(args, "--assigned-lanes-stay") {
        let _ = ASSIGNED_LANES_STAY.set(());
    }
    // See `MEASURED_PACTS_OFF`.
    if present(args, "--no-measured-pacts") {
        let _ = MEASURED_PACTS_OFF.set(());
    }
    // See `BARBARIAN_RUNG`.
    if let Some(rung) = text(args, "--barbarian-difficulty") {
        let rules = civvis::rules::Rules::shared();
        let rungs = difficulty_ladder(&rules);
        if !rungs.contains(&rung.as_str()) {
            refuse(format!(
                "unknown --barbarian-difficulty {rung:?}; choose one of {rungs:?}"
            ));
        }
        let _ = BARBARIAN_RUNG.set(rung);
    }
    if present(args, "--no-barbarians") {
        let _ = NO_BARBARIANS.set(());
    }
    if let Some(id) = text(args, "--base-ruleset") {
        let ruleset = civvis::setup::BaseRuleset::from_id(&id).unwrap_or_else(|| {
            refuse(format!(
                "unknown --base-ruleset {id:?}; use civ6|bbg|rise_and_fall|standard|cpl_practice"
            ))
        });
        let _ = BASE_RULESET.set(ruleset);
    }
    // See `VIEW_YIELDS`. The audit wins when both are given: it is the one
    // that can fail.
    if present(args, "--audit-kept-yields") {
        let _ = VIEW_YIELDS.set(ViewYields::Audited);
    } else if present(args, "--no-kept-yields") {
        let _ = VIEW_YIELDS.set(ViewYields::Derived);
    }
    // See `SEAT_GENES`.
    if let Some(tags) = text(args, "--seat-genes") {
        let tags: Vec<String> = tags.split(',').map(str::to_string).collect();
        if let Some(tag) = tags.iter().find(|tag| civvis::ai::gene(tag).is_none()) {
            refuse(format!("--seat-genes: no gene is called {tag:?}"));
        }
        if !present(args, "--deployment-genome") {
            // A row's `genome` is what the ledger reads, and it would not say it.
            refuse("--seat-genes goes with --deployment-genome: a screen draws its genes");
        }
        let _ = SEAT_GENES.set(tags);
    }
    // See `LANE_GENES`.
    if let Some(file) = text(args, "--lane-genes") {
        let lanes = std::fs::read_to_string(&file)
            .map_err(|why| why.to_string())
            .and_then(|text| read_lane_genes(&text))
            .unwrap_or_else(|why| refuse(format!("--lane-genes {file}: {why}")));
        let _ = LANE_GENES.set(lanes);
    }
    // See `AUTO_ARMS_OFF`.
    if let Some(permille) = text(args, "--auto-arms-off") {
        let permille = permille
            .parse::<u32>()
            .ok()
            .filter(|permille| (1..=1000).contains(permille))
            .unwrap_or_else(|| refuse("--auto-arms-off is a whole number from 1 to 1000"));
        let _ = AUTO_ARMS_OFF.set(permille);
    }
    // See `ONE_OF_EACH_LANE`.
    if present(args, "--one-of-each-lane") {
        let _ = ONE_OF_EACH_LANE.set(());
    }
    // See `HOST_ONLY_KEEP`.
    if let Some(p) = text(args, "--host-only-p") {
        let keep = p
            .parse::<f64>()
            .ok()
            .filter(|keep| *keep > 0.0 && *keep < 1.0)
            .unwrap_or_else(|| {
                refuse(format!(
                    "--host-only-p must be strictly between 0 and 1, got {p}"
                ))
            });
        eprintln!(
            "host-only: every measured seat keeps each of {} host-only genes with probability {keep}",
            civvis::ai::host_only_tags().len()
        );
        let _ = HOST_ONLY_KEEP.set(keep);
    }
}

/// The games of a batch that one process plays: every `of`-th, from `index`.
///
/// ⚠ A SLICE IS NOT A SMALLER BATCH. A game's index in its batch decides its
/// rival chairs, its measured seat and its draw as well as its map, so the
/// same seeds started as batches of their own are other games: on 2026-12-25
/// games 1 and 2 of a batch of three, each played as a batch of one, had
/// another civilization in the measured seat. The slices of one batch are its
/// own games, and their rows together are the rows of the whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Slice {
    pub(super) index: usize,
    pub(super) of: usize,
}

impl Slice {
    pub(super) const WHOLE: Slice = Slice { index: 0, of: 1 };

    /// `I/N`, with `I` from 0 to `N`-1.
    pub(super) fn parse(spec: &str) -> Option<Slice> {
        let (index, of) = spec.split_once('/')?;
        let (index, of) = (index.parse().ok()?, of.parse().ok()?);
        (index < of).then_some(Slice { index, of })
    }

    /// The indices of its games in a batch of `games`.
    pub(super) fn games(self, games: usize) -> Vec<usize> {
        (self.index..games).step_by(self.of).collect()
    }
}

/// How many games, from which seed, and how they are run.
pub(super) struct Run {
    pub(super) games: usize,
    /// Which of them this process plays.
    pub(super) slice: Slice,
    /// The size the whole screen was registered at, over all its sessions.
    pub(super) target_games: usize,
    pub(super) start_seed: u64,
    pub(super) jobs: usize,
    pub(super) quiet: bool,
}

impl Run {
    pub(super) fn from_args(args: &[String]) -> Run {
        let games = number(args, "--games", 200).max(1) as usize;
        let slice = match (present(args, "--slice"), text(args, "--slice")) {
            (false, _) => Slice::WHOLE,
            (true, spec) => spec
                .as_deref()
                .and_then(Slice::parse)
                .filter(|slice| slice.index < games)
                .unwrap_or_else(|| {
                    refuse(format!(
                        "gene_screen: --slice takes I/N, game I of the {games} and every N-th \
                         after it (I from 0 to N-1, and below {games}), got {}",
                        spec.unwrap_or_default()
                    ))
                }),
        };
        Run {
            games,
            slice,
            // ⭐ PRE-REGISTER THE SIZE. A single-session batch declares it by
            // playing it, so `--games` is the default target and no operator has
            // to remember a second flag. `--target-games` is for the screen
            // deliberately split over `--append` sessions: each segment declares
            // its share of the whole on its own disjoint start seed, and
            // `--analyze` sums them. Either way the header carries the intention
            // before the first game finishes, so a run that stops early is
            // visibly partial instead of quietly complete.
            target_games: number(args, "--target-games", games as i64).max(1) as usize,
            start_seed: number(args, "--start-seed", 26_081_900) as u64,
            jobs: number(args, "--jobs", civvis::parallel::default_jobs() as i64).max(1) as usize,
            quiet: present(args, "--quiet"),
        }
    }

    /// The map seed of game `game`.
    pub(super) fn seed(&self, game: usize) -> u64 {
        self.start_seed + game as u64
    }
}

/// The targets a seat's plan is drawn from, as `--target-mix` spells them.
pub(super) fn target_mix(args: &[String]) -> String {
    text(args, "--target-mix").unwrap_or_else(|| civvis::ai::player::TRAINING_TARGETS.to_string())
}

/// How a batch's games are shared between the standard table and the CPL one.
pub(super) fn table_mix(args: &[String]) -> Option<TableMix> {
    if present(args, "--table-mix") && text(args, "--table-mix").is_none() {
        refuse("--table-mix takes shares, such as cpl:70,standard:30");
    }
    parsed(args, "--table-mix", TableMix::parse)
}

impl Profile {
    /// The standard screen, which a batch plays when no flag changes it.
    ///
    /// ⚠ THE SCREEN IS ONE SHAPE (operator, 2026-08-22). A batch that changes a
    /// leg of it is a probe, not the screen: `tools/genes.py` refuses a source
    /// that does not match. The shape is Civilization VI's own six-player row
    /// (`CIV6_MAP_SIZES`, "small": 74x46, nine city-states, three continents)
    /// so the games the ledger is read from are the games the deployment shape
    /// plays, not a cheaper stand-in.
    pub(super) fn screen() -> Profile {
        let speed = GameSpeed::Online;
        Profile {
            cpl: false,
            cpl_stressors: tables::CplStressors::default(),
            draw_stride: SCREEN_PLAYERS,
            target_mix: civvis::ai::player::parse_targets(civvis::ai::player::TRAINING_TARGETS)
                .expect("the training targets parse"),
            players: SCREEN_PLAYERS,
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
            turns: speed.turn_limit(),
            city_states: SCREEN_CITY_STATES,
            speed,
            map: SCREEN_MAP,
            randomize_civs: true,
            victories: VictoryConditions::default(),
            field: Vec::new(),
            native_competitions: true,
            simultaneous: None,
            field_genes: Vec::new(),
            victory_mask: None,
            difficulty: civvis::game::default_difficulty(),
            difficulty_rotate: None,
            rivals: false,
            faithful: false,
            oldguard: false,
            trace: false,
            stop_at: None,
            rival_rung: None,
            rival_pace: false,
            seat_pace: false,
            rival_victory_pace: None,
            rival_late_science: None,
            rival_live_yields: false,
            rival_space_floor: None,
            rival_luxury_sales: None,
            rival_war_pace: None,
            rival_peace_rate: None,
            rival_walls: None,
            rival_host_tactics: false,
            rival_sieges: false,
            rival_mod: None,
            rival_lanes: None,
            rival_statue: None,
            lobby: lobby::Lobby::default(),
            rival_contests_diplomacy: false,
            rival_apostle_attacks: None,
            rival_no_era_boosts: false,
            seat_cheat_level: None,
            exp: Vec::new(),
            chair_tactics_census: false,
            seat_civ: None,
            rival_chairs: 1,
            handicap_rivals: false,
            journal_seeds: BTreeSet::new(),
            journal_base: String::new(),
            journal_detail: false,
        }
    }

    /// The standard screen with what the flags change, or a refusal when they
    /// do not fit together.
    pub(super) fn from_args(args: &[String], genes: &[Gene]) -> Profile {
        let rules = civvis::rules::Rules::embedded();
        let rungs = difficulty_ladder(&rules);
        let mut profile = Profile::screen();
        profile.read_table(args);
        profile.read_cpl_stressors(args);
        profile.read_difficulty(args, &rungs);
        profile.read_rivals(args, &rungs);
        profile.refuse_stray_rival_flags();
        profile.read_contested_field(args, genes);
        profile.stop_at = profile.stop_turn(args).unwrap_or_else(|why| refuse(why));
        profile
    }

    /// The turn `--stop-at` leaves every game at, or why it cannot: a game left
    /// between two marks, or without `--trace`, has no board to score.
    fn stop_turn(&self, args: &[String]) -> Result<Option<u32>, String> {
        let Some(turn) = numeric::<u32>(args, "--stop-at")? else {
            return match present(args, "--stop-at") {
                true => Err("--stop-at needs a turn".into()),
                false => Ok(None),
            };
        };
        if !self.trace {
            return Err(
                "--stop-at leaves a game to be scored from its --trace; add --trace".into(),
            );
        }
        if self.simultaneous.is_some() {
            return Err("--stop-at does not combine with --turn-structure simultaneous".into());
        }
        if !TRACE_TURNS.contains(&turn) || turn > self.turns {
            return Err(format!(
                "--stop-at {turn}: a game is left at a turn --trace writes, before its last ({}): \
                 {TRACE_TURNS:?}",
                self.turns
            ));
        }
        Ok(Some(turn))
    }

    /// How many seats of a game draw a genome and are measured.
    pub(super) fn measured_seats(&self) -> usize {
        let cpl_chairs = if self.cpl {
            self.cpl_stressors.chairs()
        } else {
            0
        };
        self.players
            - self.field.len()
            - cpl_chairs
            - if self.rivals { self.rival_chairs } else { 0 }
    }

    /// Competitive CPL human-realism stressors (`--cpl-*`), checked against
    /// `--table-mix` when [`Tables::new`] builds the batch's tables.
    fn read_cpl_stressors(&mut self, args: &[String]) {
        let unstack = present(args, "--cpl-unstack");
        let refuse_deals = if present(args, "--cpl-refuse") && text(args, "--cpl-refuse").is_none()
        {
            refuse("--cpl-refuse takes luxuries, pacts or both");
        } else {
            parsed(args, "--cpl-refuse", civvis::ffa::refusals::Refusal::parse)
        };
        let positive = |flag: &str,
                        set: bool,
                        got: Result<Option<usize>, String>,
                        range_note: &str| match (set, got) {
            (false, _) => None,
            (true, Ok(Some(n))) => Some(
                std::num::NonZeroUsize::new(n)
                    .unwrap_or_else(|| refuse(format!("{flag}: {range_note}"))),
            ),
            (true, Ok(None)) => refuse(format!("{flag}: {range_note}")),
            (true, Err(why)) => refuse(why),
        };
        let order_limit = positive(
            "--cpl-order-limit",
            present(args, "--cpl-order-limit"),
            numeric::<usize>(args, "--cpl-order-limit"),
            "need a positive order limit",
        );
        let seconds_per_order = positive(
            "--cpl-seconds-per-order",
            present(args, "--cpl-seconds-per-order"),
            numeric::<usize>(args, "--cpl-seconds-per-order"),
            "need 1 to 24 seconds per order",
        );
        let inputs = civvis::ffa::inputs::Inputs::parse(order_limit, seconds_per_order)
            .unwrap_or_else(|why| {
                refuse(format!(
                    "--cpl-order-limit / --cpl-seconds-per-order: {why}"
                ))
            });
        let chairs = |flag: &str, got: Result<Option<usize>, String>, set: bool| match (set, got) {
            (false, _) => 0,
            (true, Ok(Some(n))) if (1..=8).contains(&n) => n,
            (true, Ok(_)) => refuse(format!(
                "{flag} takes 1 to 8 chairs, leaving at least two measured seats"
            )),
            (true, Err(why)) => refuse(why),
        };
        let raiders = chairs(
            "--cpl-raiders",
            numeric::<usize>(args, "--cpl-raiders"),
            present(args, "--cpl-raiders"),
        );
        let ffa = chairs(
            "--cpl-ffa",
            numeric::<usize>(args, "--cpl-ffa"),
            present(args, "--cpl-ffa"),
        );
        if raiders + ffa > 8 {
            refuse(
                "--cpl-raiders and --cpl-ffa together may seat at most 8 chairs of the 10, \
                 leaving at least two measured seats",
            );
        }
        self.cpl_stressors = tables::CplStressors {
            unstack,
            refuse: refuse_deals,
            inputs,
            order_limit,
            seconds_per_order,
            raiders,
            ffa,
        };
    }

    /// The board, the clock and the victories, and what is recorded of a game.
    fn read_table(&mut self, args: &[String]) {
        self.players = number(args, "--players", SCREEN_PLAYERS as i64).max(2) as usize;
        self.draw_stride = self.players;
        self.target_mix =
            civvis::ai::player::parse_targets(&target_mix(args)).unwrap_or_else(|why| refuse(why));
        self.width = number(args, "--width", SCREEN_WIDTH as i64) as i32;
        self.height = number(args, "--height", SCREEN_HEIGHT as i64) as i32;
        self.city_states = number(args, "--city-states", SCREEN_CITY_STATES as i64).max(0) as usize;
        // ⚠ Stock seating is a FIXED civ per seat (Rome, Egypt, Greece, China…),
        // and on the first 250-pair run seats 0 and 2 won twice as often as seat
        // 3 whoever sat there. Shuffling per map is a leg of the screen;
        // `--stock-civs` is the probe escape.
        self.randomize_civs = !present(args, "--stock-civs");
        // ⚠ THE LANES DECIDE WHICH GENES CAN EVEN ACT, so the screen leaves all
        // six live and the ledger reads one world. Restricting them
        // (`--victories domination,score`) once gave the war and siege genes a
        // game that did not end by conversion at turn 149; that was a second
        // regime, its columns were never comparable with the six-lane ones, and
        // it is now a probe rather than a ledger source. Continents is what
        // de-biases the religion lane now: 48% of Pangaea endings were
        // conversions against 28% here.
        if let Some(list) = text(args, "--victories") {
            self.victories = VictoryConditions::parse(&list).unwrap_or_else(|why| {
                refuse(format!(
                    "--victories: {why}; choose from {:?}",
                    VictoryConditions::NAMES
                ))
            });
        }
        self.victory_mask =
            text(args, "--victory-mask").map(|spec| victory_mask(&spec, self.victories));
        if let Some(id) = text(args, "--speed") {
            self.speed = GameSpeed::from_id(&id).unwrap_or_else(|| {
                refuse(format!(
                    "unknown --speed {id:?}; use online|quick|standard|epic|marathon|ultramarathon|super_ultramarathon"
                ))
            });
        }
        self.turns = if present(args, "--turns") {
            number(args, "--turns", 250).max(1) as u32
        } else {
            self.speed.turn_limit()
        };
        if let Some(id) = text(args, "--map") {
            self.map =
                MapScript::from_id(&id).unwrap_or_else(|| refuse(format!("unknown --map {id:?}")));
        }
        // ⭐ THE FAST SELF-PLAY PROBE. `--turn-structure simultaneous` plays
        // every game under the simultaneous turn structure
        // (`src/simultaneous.rs`): each seat plans its whole turn against the
        // board as it stood at the top of the turn, so the seats deliberate at
        // once, across `--planners` threads (default one per major), and their
        // plans are committed in seat order through the ordinary rules. A
        // 6-major game ran in 8-11 s on 4 planners against 23-29 s sequential
        // (2026-11-22). It is a different game, which is why the batch is a
        // probe and never a ledger source; the planner count is an execution
        // detail and changes nothing in it.
        self.simultaneous = match text(args, "--turn-structure").as_deref() {
            None | Some("sequential") => None,
            Some("simultaneous") => {
                Some(number(args, "--planners", self.players as i64).max(1) as usize)
            }
            Some(other) => refuse(format!(
                "--turn-structure: `{other}` is neither `sequential` nor `simultaneous`"
            )),
        };
        // ⚠ THE DIPLOMATIC LANE NEEDS A ROUTE TO 20 POINTS TO EXIST AT ALL.
        // `docs/FIDELITY.md` is blunt about it: the competition sources that pay
        // Diplomatic Victory Points through the whole second half of a real game
        // are the difference between the live board and this one, and
        // `Game::native_competitions` — which runs the two of them CIVVIS models
        // — ships OFF. It is on here for the observed-player contract.
        // Historical anchors still default off in Game; old files retain their
        // historical shape and cannot pool with this new contract. Explicit
        // disabling is a nonstandard probe.
        self.native_competitions = !present(args, "--no-native-competitions");
        self.trace = present(args, "--trace");
        // ⭐ `--seat-pace`: every measured seat settles to the live seat's own
        // city curve. Opt-in, for absolute-rate reads of genes that do not
        // change expansion: it masks any gene that does.
        self.seat_pace = present(args, "--seat-pace");
        // ⭐ `--journal SEED[,SEED]`: the measured seats of these seeds, and the
        // seat `--live-genome` pins, write their reasoning journal beside the
        // rows. Diagnostic only: no row changes.
        if let Some(seeds) = text(args, "--journal") {
            self.journal_seeds = seeds
                .split(',')
                .map(|seed| {
                    seed.trim().parse().unwrap_or_else(|_| {
                        refuse(format!(
                            "--journal takes seeds separated by commas, not {seed:?}"
                        ))
                    })
                })
                .collect();
        }
        // `--journal-detail`: those journals keep the working under each
        // decision as well.
        self.journal_detail = present(args, "--journal-detail");
        if self.journal_detail && self.journal_seeds.is_empty() {
            refuse("--journal-detail says how much --journal SEED,... keeps: name the seeds");
        }
    }

    /// ⭐ THE MAJORS' RUNG. One rung for every game, or a weighted rotation
    /// drawn per game from the seed. Provenance in the header, not a shape leg;
    /// the barbarian seat keeps its own rung either way.
    fn read_difficulty(&mut self, args: &[String], rungs: &[&str]) {
        self.difficulty =
            text(args, "--difficulty").unwrap_or_else(civvis::game::default_difficulty);
        if !rungs.contains(&self.difficulty.as_str()) {
            refuse(format!(
                "unknown --difficulty {:?}; choose one of {rungs:?}",
                self.difficulty
            ));
        }
        self.difficulty_rotate = parsed(args, "--difficulty-rotate", |spec| {
            DifficultyRotation::parse(spec, rungs)
        });
        if self.difficulty_rotate.is_some() && present(args, "--difficulty") {
            refuse("--difficulty and --difficulty-rotate name the majors' rung two ways; pass one");
        }
    }

    /// ⭐ THE RIVAL MIX: chairs that play a fixed opponent and are never
    /// measured (`RIVAL_KINDS`, `FAITHFUL_KIND`, `OLDGUARD_KIND`), and the knobs
    /// that hold those chairs to the live field.
    fn read_rivals(&mut self, args: &[String], rungs: &[&str]) {
        (self.rivals, self.faithful, self.oldguard) = match text(args, "--rivals").as_deref() {
            None | Some("none") => (false, false, false),
            Some("firaxis-mix") => (true, false, false),
            Some(FAITHFUL_KIND) => (true, true, false),
            Some(OLDGUARD_KIND) => (true, false, true),
            Some(other) => refuse(format!(
                "unknown --rivals {other:?}; use firaxis-mix, {FAITHFUL_KIND}, {OLDGUARD_KIND}, or none"
            )),
        };
        // ⭐ THE HANDICAPPED RIVALS: who plays the rung's bonuses, and how many
        // chairs the rival takes. See `rival_settings`.
        let chairs = present(args, "--rival-chairs")
            .then(|| number(args, "--rival-chairs", 1).max(0) as u64);
        (self.handicap_rivals, self.rival_chairs) = rival_settings(
            text(args, "--handicap").as_deref(),
            chairs,
            self.rivals,
            self.players,
        )
        .unwrap_or_else(|why| refuse(why));
        // ⭐ THE CALIBRATION KNOBS (2026-10-31): the faithful field held DOWN to
        // the live Immortal field.
        self.rival_rung = text(args, "--rival-rung")
            .map(|spec| RivalRung::parse(&spec, rungs).unwrap_or_else(|why| refuse(why)));
        self.rival_pace = present(args, "--rival-pace");
        // The native field turns its science into a launch faster than the live
        // Firaxis AI (see docs/GENE_SCREEN.md).
        self.rival_victory_pace = knob(args, "--rival-victory-pace", 100, 1..=1000);
        self.rival_late_science = knob(args, "--rival-late-science", 100, 1..=1000);
        self.rival_live_yields = present(args, "--rival-live-yields");
        self.rival_space_floor =
            knob(args, "--rival-space-floor", 0, 0..=200).filter(|floor| *floor > 0);
        self.rival_luxury_sales = knob(args, "--rival-luxury-sales", 100, 0..=100);
        // The chairs declare on the measured seats with the live-fitted hazard,
        // take peace at a fixed rate once the war is as old as RHAI lets one
        // end, and wall only a share of their cities. See `rival_war_pace`.
        self.rival_war_pace = knob(args, "--rival-war-pace", 100, 1..=10_000);
        self.rival_peace_rate = knob(args, "--rival-peace-rate", 100, 1..=1_000);
        self.rival_walls = knob(args, "--rival-walls", 100, 0..=100);
        self.rival_host_tactics = present(args, "--rival-host-tactics");
        self.rival_sieges = present(args, "--rival-sieges");
        self.chair_tactics_census = present(args, "--chair-tactics-census");
        self.rival_mod = text(args, "--rival-mod");
        self.rival_lanes = parsed(args, "--rival-lanes", rival_lanes::RivalLanes::parse);
        self.rival_statue = parsed(args, "--rival-statue", rival_statue::RivalStatue::parse);
        self.lobby = parsed(args, "--lobby", lobby::Lobby::parse).unwrap_or_default();
        self.rival_contests_diplomacy = present(args, "--rival-contests-diplomacy");
        self.rival_apostle_attacks = text(args, "--rival-apostle-attacks").map(|spec| {
            attack_shares(&spec).unwrap_or_else(|| {
                refuse(format!(
                    "--rival-apostle-attacks takes two percentages, HEALTHY:HURT, such as 50:100; \
                     {spec:?} is not"
                ))
            })
        });
        self.rival_no_era_boosts = present(args, "--rival-no-era-boosts");
        self.seat_cheat_level = text(args, "--seat-cheat-level").map(|spec| {
            spec.parse()
                .ok()
                .filter(|level| (1..=6).contains(level))
                .unwrap_or_else(|| {
                    refuse(format!(
                        "--seat-cheat-level takes a level from 1 to 6 (Deity's own is 4); {spec:?} is not"
                    ))
                })
        });
        self.exp = text(args, "--exp")
            .map(|names| names.split(',').map(str::to_string).collect())
            .unwrap_or_default();
        self.seat_civ = text(args, "--seat-civ");
    }

    /// Refuse a rival flag whose chairs are not there to act on: the batch
    /// would run without it, or a measured seat would play it too.
    fn refuse_stray_rival_flags(&self) {
        let calibrated = self.faithful || self.oldguard;
        let statue_left = rivals_leave_the_statue(self.faithful, self.oldguard);
        if (self.rival_victory_pace.is_some()
            || self.rival_late_science.is_some()
            || self.rival_space_floor.is_some()
            || self.rival_luxury_sales.is_some()
            || self.rival_live_yields)
            && !(calibrated && self.handicap_rivals)
        {
            refuse(format!(
                "--rival-victory-pace, --rival-late-science, --rival-space-floor, \
                 --rival-luxury-sales and --rival-live-yields act on the handicapped \
                 rival chairs, so they need --rivals {FAITHFUL_KIND}|{OLDGUARD_KIND} and --handicap rivals"
            ));
        }
        if self.rival_peace_rate.is_some() && self.rival_war_pace.is_none() {
            refuse("--rival-peace-rate needs --rival-war-pace");
        }
        if let Some(civ) = &self.seat_civ {
            if let Some(why) = seat_civ_refusal(civ) {
                refuse(why);
            }
            if !self.rivals {
                refuse(
                    "--seat-civ names the measured seat beside the rival chairs, so it needs --rivals",
                );
            }
        }
        if let Some(name) = &self.rival_mod {
            if rival_mod_bundles(name).is_none() {
                refuse(format!(
                    "unknown --rival-mod {name:?}; use {}",
                    RIVAL_MODS.join(", ")
                ));
            }
            if !self.rivals {
                refuse("--rival-mod sets the rival chairs' rules, so it needs --rivals");
            }
            if fights_as_live_rhai(name)
                && !(self.rival_host_tactics
                    && self.rival_war_pace.is_some()
                    && self.handicap_rivals)
            {
                refuse(format!(
                    "--rival-mod {name} needs --handicap rivals, --rival-host-tactics and --rival-war-pace"
                ));
            }
        }
        if let Some(lanes) = &self.rival_lanes {
            if !self.faithful {
                refuse(format!("--rival-lanes sets the faithful chairs' lanes, so it needs --rivals {FAITHFUL_KIND}"));
            }
            if let Some(off) = lanes
                .targets()
                .find(|lane| !self.victories.is_enabled(lane.as_str()))
            {
                refuse(format!(
                    "--rival-lanes {}: --victories leaves that victory off, so its chairs could not win",
                    off.as_str()
                ));
            }
        }
        // Only the handicapped calibrated chairs leave the Statue alone, so
        // only they can take it up.
        if self.rival_statue.is_some() && !(statue_left && self.handicap_rivals) {
            refuse(format!(
                "--rival-statue lets the calibrated chairs build what they leave alone, so it needs \
                 --rivals {FAITHFUL_KIND}|{OLDGUARD_KIND} and --handicap rivals"
            ));
        }
        if self.rival_contests_diplomacy && !(statue_left && self.handicap_rivals) {
            refuse(format!(
                "--rival-contests-diplomacy acts on the calibrated chairs, so it needs --rivals \
                 {FAITHFUL_KIND}|{OLDGUARD_KIND} and --handicap rivals"
            ));
        }
        if self.rival_apostle_attacks.is_some() && !self.handicap_rivals {
            refuse(
                "--rival-apostle-attacks acts on the handicapped chairs, so it needs --handicap rivals",
            );
        }
        if self.rival_no_era_boosts && !self.handicap_rivals {
            refuse(
                "--rival-no-era-boosts acts on the handicapped rival chairs, so it needs --rivals and \
                 --handicap rivals",
            );
        }
        if self.seat_cheat_level.is_some() && !self.handicap_rivals {
            refuse(
                "--seat-cheat-level gives the exempt measured seats a level of their own, so it needs \
                 --rivals and --handicap rivals",
            );
        }
        if (self.rival_host_tactics || self.chair_tactics_census) && !self.rivals {
            refuse(
                "--rival-host-tactics and --chair-tactics-census act on the rival chairs, so they need --rivals",
            );
        }
        if self.rival_sieges
            && !(self.rival_host_tactics
                && !self.rival_mod.as_deref().is_some_and(fights_as_live_rhai))
        {
            refuse(
                "--rival-sieges raises how often Civ VI's own AI attacks a city, so it needs \
                 --rival-host-tactics and no --rival-mod that fights as RHAI does",
            );
        }
        if (self.rival_war_pace.is_some() || self.rival_walls.is_some()) && !self.rivals {
            refuse(
                "--rival-war-pace and --rival-walls act on the rival chairs, so they need --rivals",
            );
        }
        if self.rival_rung.is_some() && !calibrated {
            refuse(format!("--rival-rung calibrates a fixed rival field, so it needs --rivals {FAITHFUL_KIND}|{OLDGUARD_KIND}"));
        }
        if self.rival_pace && !self.faithful {
            refuse(format!(
                "--rival-pace calibrates the faithful field, so it needs --rivals {FAITHFUL_KIND}"
            ));
        }
        if self.rival_rung.is_some() && !self.handicap_rivals {
            refuse(
                "--rival-rung moves the handicapped seats' yield bonus, so it needs --handicap rivals: \
                 otherwise every measured seat would play it too",
            );
        }
        // The rival-pacing and host-tactics probes wrap the seats for the
        // sequential runner; the simultaneous one plans the bare seats.
        if self.simultaneous.is_some()
            && (self.rival_war_pace.is_some()
                || self.rival_walls.is_some()
                || self.rival_host_tactics)
        {
            refuse(
                "--turn-structure simultaneous plays the bare seats; it does not combine with \
                 --rival-war-pace, --rival-walls or --rival-host-tactics",
            );
        }
    }

    /// ⭐ THE CONTESTED FIELD. `--contested` is the default field — one
    /// diplomatic pursuer and one culture pursuer, the two lanes that take 83%
    /// of the live seat's early losses. `--contested-field a,b` names it
    /// exactly. Both make the batch a probe: it is measuring denial against a
    /// board that threatens something, which is a different question from the
    /// one the ledger's columns answer, and `shape_of` says so.
    fn read_contested_field(&mut self, args: &[String], genes: &[Gene]) {
        self.field = match text(args, "--contested-field") {
            Some(list) => named(&list)
                .map(|lane| {
                    lane.parse::<VictoryTarget>().unwrap_or_else(|why| {
                        refuse(format!(
                            "--contested-field: {why}; lanes are {}",
                            VictoryTarget::ALL
                                .iter()
                                .map(|target| target.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                    })
                })
                .collect(),
            None if present(args, "--contested") => CONTESTED_FIELD
                .iter()
                .map(|lane| lane.parse::<VictoryTarget>().expect("a known lane"))
                .collect(),
            None => Vec::new(),
        };
        // ⚠ A field needs somebody to measure. Two, in fact: with one drawn
        // seat every gene's on-arm and off-arm would be different GAMES rather
        // than different seats of the same game, and the clustered error this
        // screen is built on would have nothing left to cluster.
        if self.field.len() + 2 > self.players {
            refuse(format!(
                "--contested-field pins {} of {} seats and the screen measures the rest; \
                 leave at least two drawn seats (raise --players, or name fewer lanes)",
                self.field.len(),
                self.players
            ));
        }
        if self.field.is_empty() {
            return;
        }
        for lane in &self.field {
            if !self.victories.is_enabled(lane.as_str()) {
                refuse(format!(
                    "--contested-field {}: that lane is disabled by --victories, so the pinned seat \
                     would pursue a victory the game cannot award",
                    lane.as_str()
                ));
            }
        }
        if self.victory_mask.is_some() {
            refuse(
                "--victory-mask cannot be combined with a contested field: the mask would close the \
                 pinned pursuer's lane in some games and it would chase a victory the game cannot award",
            );
        }
        if self.rivals {
            refuse("--rivals cannot be combined with a contested field: the field already pins rival seats");
        }
        // The pursuers' own genome over the deployment one. The default and
        // `none` are the same thing: the deployment genome, for the reason
        // `CONTESTED_FIELD_GENES` records.
        self.field_genes = match text(args, "--contested-field-genes").as_deref() {
            None | Some("none") => Vec::new(),
            Some("lanes") => CONTESTED_FIELD_GENES
                .iter()
                .map(|tag| (*tag).to_string())
                .collect(),
            Some(list) => named(list)
                .map(|tag| {
                    if !genes.iter().any(|gene| gene.tag == tag) {
                        refuse(format!(
                            "--contested-field-genes: unknown gene {tag:?}; `gene_screen --list` names them"
                        ));
                    }
                    tag.to_string()
                })
                .collect(),
        };
    }
}

/// The names in a list separated by commas.
pub(super) fn named(list: &str) -> impl Iterator<Item = &str> {
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

/// ⭐ THE ROTATING VICTORY MASK. Per game, from the seed, N of the five real
/// conditions are closed and score stays on; every lane is live across the
/// batch, so this is still the standard shape (`shape_of`).
fn victory_mask(spec: &str, victories: VictoryConditions) -> VictoryMask {
    let mask =
        VictoryMask::parse(spec).unwrap_or_else(|why| refuse(format!("--victory-mask: {why}")));
    let lanes = mask.lanes(victories);
    if mask.fewest_open(victories) == 0 {
        refuse(format!(
            "--victory-mask {spec}: only {} real conditions are enabled ({}); a mask must \
             leave at least one open every game (a fixed restriction is --victories)",
            lanes.len(),
            lanes.join(",")
        ));
    }
    if let Some(lane) = mask
        .cycle
        .iter()
        .flatten()
        .find(|lane| !victories.is_enabled(lane))
    {
        refuse(format!(
            "--victory-mask {spec}: {lane} is already disabled by --victories, so no game \
             could close it"
        ));
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `deploy/live-force-on.txt` is an addition to the defaults, and
    /// `--live-genome` takes a whole genome: read alone it plays a seat no live
    /// game has.
    #[test]
    fn the_live_list_read_alone_leaves_defaults_out_and_the_union_does_not() {
        let genes = gene_table();
        let live = live_genome_tags(
            &include_str!("../../../deploy/live-force-on.txt")
                .lines()
                .map(|line| line.split('#').next().unwrap_or(""))
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .expect("the live list");
        assert!(defaults_left_out(&genes, &live) > FEW_DEFAULTS);
        let mut union = live;
        for gene in genes.iter().filter(|gene| gene.default_on) {
            union.entry(gene.tag.to_string()).or_insert(None);
        }
        assert_eq!(defaults_left_out(&genes, &union), 0);
    }

    /// Every civilization `--seat-civ` accepts is the one the game seats, and
    /// the roster's civilizations from outside Civilization VI are refused by
    /// name: the lobby would drop them without a word.
    #[test]
    fn a_seat_civilization_is_accepted_only_if_the_lobby_seats_it() {
        let rules = civvis::rules::Rules::shared();
        let known = rules.civs.keys().cloned().collect();
        let lobby = GameOptions::new(6, 74, 46, 1, 10, 9).leader_pool;
        let (mut accepted, mut refused) = (0, 0);
        for record in civvis::leader_roster::all() {
            let asked = [String::new(), record.civ.clone()];
            let seated = civvis::game::seat_civs(6, &asked, &known, lobby);
            match seat_civ_refusal(&record.civ) {
                None => {
                    assert_eq!(seated[1], record.civ, "accepted, and not seated");
                    accepted += 1;
                }
                Some(why) => {
                    assert_ne!(seated[1], record.civ, "refused, and seated: {why}");
                    assert!(why.contains(&record.civ), "{why}");
                    refused += 1;
                }
            }
        }
        // Civilization VI's fifty, and at least the roster's others.
        assert_eq!(accepted, 50);
        assert!(refused >= 21, "{refused}");
        assert!(seat_civ_refusal("Rome").is_none());
        assert!(seat_civ_refusal("Argentina").is_some_and(|why| why.contains("Civilization VI")));
        assert!(seat_civ_refusal("Atlantis").is_some_and(|why| why.contains("selectable")));
    }

    #[test]
    fn a_game_is_left_only_at_a_turn_its_trace_writes() {
        let asked = |list: &[&str], change: fn(&mut Profile)| {
            let args: Vec<String> = list.iter().map(|word| word.to_string()).collect();
            let mut profile = Profile::screen();
            profile.trace = true;
            profile.turns = 250;
            change(&mut profile);
            profile.stop_turn(&args)
        };
        assert_eq!(asked(&[], |_| {}), Ok(None));
        assert_eq!(asked(&["--stop-at", "125"], |_| {}), Ok(Some(125)));
        for (list, change) in [
            (&["--stop-at"][..], (|_| {}) as fn(&mut Profile)),
            (&["--stop-at", "soon"], |_| {}),
            (&["--stop-at", "126"], |_| {}),
            (&["--stop-at", "150"], |profile| profile.turns = 125),
            (&["--stop-at", "125"], |profile| profile.trace = false),
            (&["--stop-at", "125"], |profile| {
                profile.simultaneous = Some(2)
            }),
        ] {
            let why = asked(list, change).unwrap_err();
            assert!(why.contains("--stop-at"), "{why}");
        }
    }

    #[test]
    fn the_slices_of_a_batch_play_each_of_its_games_once() {
        for (games, of) in [(1, 1), (7, 3), (96, 8), (5, 5)] {
            let mut played: Vec<usize> = (0..of)
                .flat_map(|index| Slice { index, of }.games(games))
                .collect();
            played.sort_unstable();
            assert_eq!(played, (0..games).collect::<Vec<_>>(), "{games} over {of}");
        }
        assert_eq!(Slice { index: 1, of: 3 }.games(7), [1, 4]);
        assert_eq!(Slice::WHOLE.games(3), [0, 1, 2]);
    }

    #[test]
    fn a_slice_is_one_of_n_counted_from_zero() {
        assert_eq!(Slice::parse("2/8"), Some(Slice { index: 2, of: 8 }));
        for bad in ["8/8", "0/0", "1", "-1/3", "a/3", "1/3/5", ""] {
            assert_eq!(Slice::parse(bad), None, "{bad:?}");
        }
    }
}
