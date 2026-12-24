//! Gene screen: price EVERY gene from ONE batch of random-genome games.
//!
//! A gene is one boolean behaviour flag on `AdvancedAi`; the genome a seat
//! plays is the set of genes it has on. The question asked of every gene is
//! the same: *does a seat win more with this gene on than off?*
//!
//! The design is deliberately the simplest one that answers it cleanly. Every
//! game seats `players` majors, and EVERY major seat draws its own genome
//! independently of every other seat and every other game: each screened gene
//! is on with probability one quarter, or three quarters for a gene the
//! deployment genome already ships on. The standard tournament samples a
//! small set of costly default-off genes at lower rates. Nothing is
//! paired, mirrored or complemented — the operator asked for the randomness,
//! because a gene priced against a structured background can ride on the
//! genes it happens to be drawn beside, and here it cannot: averaged over
//! thousands of random backgrounds, each gene holds its own. Every game is
//! written as one row per major seat — genome beside outcome — so nothing is
//! ever replayed to ask a new question of it.
//!
//! What it prices per gene, with intervals, **per seat**:
//!
//! - win rate of the seats with the gene on against the seats with it off
//!   (the seat winning by any victory), Δ in points with a 95% CI and z. The
//!   seats of one game share a winner, so every error is clustered by game;
//! - the same for **score share** (a seat's score over all majors' scores), a
//!   continuous outcome that resolves an edge at a fraction of the seats a
//!   win/loss count needs;
//! - ⭐ the same for **science pace** (2026-09-01): techs known at the
//!   Standard-turn-150 mark on the batch's own clock (`techs_150`, turn 99
//!   at Online speed — `SCIENCE_PACE_STANDARD_TURN`), the end-of-game tech
//!   count and the end science yield, so a science gene is priced by research
//!   speed and not only by the win share a 250-turn clock can see;
//! - an OLS-adjusted Δ that regresses the seat outcome on every screened
//!   gene at once (plus an intercept), so a gene is not credited with the
//!   chance imbalance of its neighbours (printed once the seat count can
//!   support it);
//! - three newest-first, non-overlapping replication tranches of about
//!   `REPRO_WINDOW_SEATS` seats, whole games only, so an apparent win or loss
//!   is auditable for replication before it changes the genome;
//! - the incremental simulation cost of enabling the gene on one major seat.
//!
//! ⚠ It is a SCREEN. A hundred genes at |z| ≥ 2 flag ~4.5 of them by chance
//! alone; the table prints that number, the family-wise |z| bar, and the
//! smallest Δ the run could resolve at 80% power, so a `~` row is read as
//! "unresolved at this size" and never as "no effect". Two-factor interactions
//! are a separate scan (`--analyze --interactions`), estimated from the same
//! rows.
//!
//! Both engines use the shared production bundle. Bridge-era fixed flags
//! remain outside the variable genome, preserving gene bit order. Information
//! access and target mixture are recorded as separate experimental contracts;
//! files from different contracts cannot be pooled.
//!
//! Every batch stamps the binary that played it — the commit, whether that
//! tree was dirty, a sha256 of the executable, and a sha256 of the gene set
//! compiled into it — and pre-registers the size it was launched to play
//! (`Build`, `Batch`): `tools/genes.py` refuses a source whose gene set
//! does not match the code at the commit it names, and `--analyze` reports
//! actual against intended so a run that stopped early cannot read as a
//! finished screen.
//!
//! Usage:
//!   gene_screen [--games N] [--start-seed N] [--jobs N] [--out PATH]
//!               [--genes tag,tag,...] [--target-games N] [--append] [--quiet]
//!               [--p-on 0.25] [--p-default-on 0.75]
//!               PROBE ONLY, and a batch using any of them is not a ledger
//!               source: [--contested] [--contested-field lane,lane]
//!               [--contested-field-genes lanes|tag,tag]
//!               [--native-competitions] [--no-native-competitions]
//!               [--players N] [--turns N] [--width N] [--height N]
//!               [--city-states N] [--speed ID] [--map ID] [--victories a,b]
//!               [--victory-mask rotate:N] [--difficulty RUNG]
//!               [--difficulty-rotate king:1,emperor:2,immortal:1]
//!               [--rivals firaxis-mix|firaxis-faithful|oldguard]
//!               [--handicap all|rivals] [--rival-chairs N] [--stock-civs] [--trace]
//!               [--rival-rung RUNG|-N] [--rival-pace] [--rival-victory-pace PCT] [--seat-pace]
//!               [--rival-late-science PCT] [--rival-space-floor TECHS] [--rival-live-yields]
//!               [--rival-lanes LANE:WEIGHT,...] [--rival-no-era-boosts]
//!               [--rival-statue PCT:FROM-TO] [--rival-contests-diplomacy]
//!               [--rival-apostle-attacks HEALTHY:HURT]
//!               [--rival-war-pace PCT] [--rival-walls PCT] [--seat-civ CIV]
//!   gene_screen --analyze PATH [PATH ...] [--json OUT] [--interactions]
//!               [--denial] [--top N] [--by-civ TAG] [--mask KEY]
//!   gene_screen --list
//!
//! ⭐ THE CONTESTED FIELD (`--contested`, 2026-08-24) is an ADDED MODE, never a
//! redefinition. The standard screen above is untouched and every recorded
//! column keeps comparing; a contested batch changes two legs of the header
//! (`contested_field`, `native_competitions`), `shape_of` reads it as `legacy`,
//! and `tools/genes.py` refuses it as a ledger source. What it adds is an
//! opponent: some major seats are PINNED to pursue a victory lane and are
//! not measured, the rest draw genomes as usual, and a drawn seat that
//! does not deny the pursuer loses to it. It exists because the fieldless
//! screen ends 0-1% of its games diplomatically while the live seat loses
//! 19.6% of its games that way — so every denial gene in the tables has been
//! priced against a field that never threatens the thing the gene denies.
//! `--analyze --denial` is the axis those genes are actually read on.
//!
//! Those shares are the fieldless screen of August and September 2026. Since
//! the ledger batches draw a lane for each measured seat (`--target-mix`,
//! `player::TRAINING_TARGETS`, one seat in seven per lane) the standard screen
//! itself ends about a quarter of its games diplomatically: 24-26% Diplomatic,
//! 23-27% Culture, 4-8% Religious and 38-43% Science in the seven batches of
//! 2026-11-23 to 12-01 (`endings.by_kind` in each `docs/gene_screens` batch
//! file). So a lane gene's row in the ranking is a reading, at one seat in
//! seven: read the batch's `endings` before calling the screen blind to a lane.
//!
//! ⭐ ONE SCREEN, and the bare defaults are it: six majors on 74x46 Continents
//! with nine city-states, Online speed to its own 250-turn clock, all six
//! victory lanes, every seat carrying its own drawn genome, civilizations
//! shuffled per map (`SCREEN_PLAYERS` and friends below). That is
//! Civilization VI's own six-player map row and the deployment shape, so the
//! ledger is read from the games the agent actually plays.
//! `gene_screen --games N --out rows.jsonl` is a screen; anything that moves
//! a leg of the profile is a probe, and `tools/genes.py` refuses it as
//! a source rather than mixing shapes.
//!
//! Files written by the earlier paired designs (every header before this one
//! says `foldover` or `prior`) still analyse: their rows are seats with a
//! genome and an outcome like any other, and the estimator here never needed
//! the pairing. Only the sampling changed.
use civvis::ai::player::ViewYields;
use civvis::ai::{run_game_observed, AdvancedAi, Ai, VictoryTarget};
use civvis::game::{Game, GameOptions, DIPLOMATIC_VICTORY_POINTS};
use civvis::host_tactics::{
    HostTactics, HostTacticsSeat, TacticsCensus, FIRAXIS_RATES, RHAI_RATES,
};
use civvis::reasoning::{Journal, Level, Topic};
use civvis::rng::Rng;
use civvis::setup::{GameSpeed, MapScript};
use serde::{Deserialize, Serialize};
use sha256::sha256_hex;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};
use std::time::Instant;

#[cfg(test)]
#[path = "gene_screen/combat_genes_outclassed_tests.rs"]
mod combat_genes_outclassed_tests;
#[path = "gene_screen/edge_ledger.rs"]
mod edge_ledger;
#[cfg(test)]
#[path = "gene_screen/edge_ledger_tests.rs"]
mod edge_ledger_tests;
#[cfg(test)]
#[path = "gene_screen/edge_unit_takes_the_soft_city_tests.rs"]
mod edge_unit_takes_the_soft_city_tests;
#[cfg(test)]
#[path = "gene_screen/host_only_tests.rs"]
mod host_only_tests;
#[cfg(test)]
#[path = "gene_screen/host_tactics_tests.rs"]
mod host_tactics_tests;
#[cfg(test)]
#[path = "gene_screen/one_upgrade_lifts_every_city_tests.rs"]
mod one_upgrade_lifts_every_city_tests;
#[path = "gene_screen/replay.rs"]
mod replay;
#[path = "gene_screen/rival_army.rs"]
mod rival_army;
#[path = "gene_screen/rival_lanes.rs"]
mod rival_lanes;
#[path = "gene_screen/rival_moods.rs"]
mod rival_moods;
#[path = "gene_screen/rival_statue.rs"]
mod rival_statue;
#[path = "gene_screen/rival_war_pace.rs"]
mod rival_war_pace;
#[path = "gene_screen/seat_fit.rs"]
mod seat_fit;
#[path = "gene_screen/sha256.rs"]
mod sha256;
#[path = "gene_screen/unit_ledger.rs"]
mod unit_ledger;
#[cfg(test)]
#[path = "gene_screen/war_gate_tests.rs"]
mod war_gate_tests;

/// ⭐ `--no-kept-yields` / `--audit-kept-yields`: how every seat's planning
/// views answer for a city yield they have already derived
/// ([`ViewYields`]). Kept is the default and what a screen should run. The
/// other two are instruments and play the same games to the same rows:
/// `--no-kept-yields` derives every yield afresh, which prices the keeping,
/// and `--audit-kept-yields` derives every reused answer again and panics on
/// a difference, which is how a new gene's write to the board is shown to
/// drop what it must. A process-wide switch rather than a leg of the
/// profile, because it is not one: no row can tell which mode wrote it.
static VIEW_YIELDS: std::sync::OnceLock<ViewYields> = std::sync::OnceLock::new();

/// ⭐ `--host-only-p P` (2026-12-13): PRICE THE HOST-ONLY GENES.
///
/// A `Kind::HostOnly` gene is on in every seat, live and native alike
/// (`enable_engine_repairs_universe` is `enable_live_bridge_universe`), and is
/// kept out of the screen genome, so none of the 35 had ever been priced. Some
/// read host state a native board lacks and do nothing here, but many are
/// strategy: `land-grab`, `parallel-settlers`, `era-paced-expansion`,
/// `opening-settler-waits`, `expansion-pantheon`, `no-elective-war`.
///
/// With the flag every measured seat keeps each one with probability P and
/// switches the rest off, writing the withheld tags on its row
/// (`host_only_off`): the native counterpart of `civvis_orders --without`, so
/// a Deity probe can say which of them a live seat should withhold. Rival
/// chairs and field seats keep every one. Without the flag nothing changes.
static HOST_ONLY_KEEP: std::sync::OnceLock<f64> = std::sync::OnceLock::new();

/// ⭐ `--no-host-join` (2026-12-15): the probe escape from the live host's
/// World Congress join (`Game::congress_host_joiners`). Without the flag the
/// measured seats of a game with rival chairs join as [`host_joiners`] says;
/// with it no seat does, which is how a probe prices the join. A process-wide
/// switch like [`VIEW_YIELDS`]: a screen runs without it.
static HOST_JOIN_OFF: std::sync::OnceLock<()> = std::sync::OnceLock::new();

/// The seats whose World Congress ballots move onto the side the other cast
/// votes carry, as the live host moves ours: the measured seats of a table
/// with rival chairs, and nobody where all of them are ours.
///
/// ⭐ From 2026-12-15 to 12-24 all six seats of a self-play game moved. Live,
/// one seat of six can: the rivals vote first and cannot answer it. With six
/// moving, every ballot ended on the winning side and paid its Diplomatic
/// Victory point: of the same 160 deals with every victory on, 140 ended by
/// Diplomacy with it and 53 without (`data/interpretability/congress_votes.json`),
/// so the screen priced every rule in a race no seat of Civilization VI plays (operator
/// 2026-12-24, asked whether self-play should stop moving votes after seeing
/// the others': "yes").
fn host_joiners(players: usize, rival_chair: impl Fn(usize) -> bool) -> BTreeSet<usize> {
    if HOST_JOIN_OFF.get().is_some() || !(0..players).any(&rival_chair) {
        return BTreeSet::new();
    }
    (0..players).filter(|&index| !rival_chair(index)).collect()
}

/// Switch off the host-only genes one measured seat withholds under
/// `--host-only-p` and return their tags. The draw is the seat's own, from the
/// game's seed and the seat's major index, apart from its genome draw.
fn withhold_host_only(keep: f64, seed: u64, index: usize, ai: &mut AdvancedAi) -> Vec<String> {
    let mut rng = Rng::new(
        seed.wrapping_mul(0xD1B5_4A32_D192_ED03)
            .wrapping_add(index as u64)
            .wrapping_add(0x4057_0417),
    );
    let mut withheld = Vec::new();
    for tag in civvis::ai::host_only_tags() {
        if rng.chance(keep) {
            continue;
        }
        if let Some(gene) = civvis::ai::gene(tag) {
            (gene.disable)(ai);
            withheld.push(tag.to_string());
        }
    }
    withheld
}

/// City yields the batch's planning views answered from what they kept, and
/// derived while keeping, summed over every seat of every game.
static VIEW_YIELD_READS: [std::sync::atomic::AtomicU64; 2] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];

// Test scaffolding (`war_gate_tests`): a per-thread observer `play_game`
// hands every turn's board and the last one. Outside tests it is a no-op.
#[cfg(test)]
type GameObserver = Box<dyn FnMut(&Game)>;

#[cfg(test)]
thread_local! {
    static GAME_OBSERVER: std::cell::RefCell<Option<GameObserver>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn test_observe(g: &Game) {
    GAME_OBSERVER.with(|observer| {
        if let Some(observe) = observer.borrow_mut().as_mut() {
            observe(g);
        }
    });
}

#[cfg(not(test))]
fn test_observe(_: &Game) {}

// Test scaffolding (`edge_unit_takes_the_soft_city_tests`): a per-thread hook
// `play_game` hands the new world before its first turn, so one arm of a
// pair can play changed rules in the same process. Outside tests a no-op.
#[cfg(test)]
type GameSetup = Box<dyn FnMut(&mut Game)>;

#[cfg(test)]
thread_local! {
    static GAME_SETUP: std::cell::RefCell<Option<GameSetup>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn test_setup(g: &mut Game) {
    GAME_SETUP.with(|setup| {
        if let Some(setup) = setup.borrow_mut().as_mut() {
            setup(g);
        }
    });
}

#[cfg(not(test))]
fn test_setup(_: &mut Game) {}

/// ⭐ THE SCREEN. One shape, so two batches are comparable without an argument
/// about which regime read which gene (operator, 2026-08-22). Six majors on
/// Civilization VI's own six-player map row — `CIV6_MAP_SIZES` "small", 74x46
/// with nine city-states and three continents — at Online speed to its own
/// 250-turn clock, every victory lane live, every seat carrying its own drawn
/// genome.
///
/// Continents rather than Pangaea because Pangaea's religion wins were 48% of
/// all endings and drowned everything else; the same seeds on continents read
/// 28% religious, 18% culture and 52% at the clock, for +11.9% wall per game
/// (`docs/GENE_SCREEN.md`, "Why continents"). A batch that changes any leg of
/// this is a probe: `tools/genes.py` refuses it as a ledger source.
const SCREEN_PLAYERS: usize = 6;
const SCREEN_WIDTH: i32 = 74;
const SCREEN_HEIGHT: i32 = 46;
const SCREEN_CITY_STATES: usize = 9;
const SCREEN_MAP: MapScript = MapScript::Continents;
// Operator tournament policy, 2026-09-10; normal games retain their own default.
const SCREEN_BARBARIAN_DIFFICULTY: &str = "deity";

fn tournament_options(mut options: GameOptions) -> GameOptions {
    options.barbarian_difficulty = SCREEN_BARBARIAN_DIFFICULTY.to_string();
    options
}

/// The five conditions a victory mask may close. Score is never among them:
/// it is the clock, the ending that turns a game the 250-turn limit reaches
/// into a decided one rather than a truncation.
const MASKABLE_LANES: [&str; 5] = [
    "science",
    "culture",
    "religious",
    "diplomatic",
    "domination",
];

/// ⭐ THE ROTATING VICTORY MASK (`--victory-mask rotate:N`, 2026-08-25).
///
/// The standard screen leaves all six lanes live in every game, and on this
/// board science and diplomatic victories land past the clock while religious
/// conversion decides most of the games that end early — so a gene for a lane
/// nobody finishes is priced on a board where its lane never decides
/// anything, and a gene for the lane that does decide is priced against a
/// board where that lane is always open. The live Civilization VI ladder
/// loses diplomatic 32 : culture 27 : religious 8 : science 4 : domination 1.
///
/// `rotate:N` closes N of the five real conditions per game, deterministically
/// from the game's seed: the C(5,N) N-subsets of the maskable lanes in one
/// fixed order, indexed by `seed % count`, so a consecutive seed window plays
/// every mask an equal number of times and every lane is closed in exactly
/// N/5 of the games. Score stays on in every game. Across the batch every
/// lane is live, which is why a rotating batch keeps the standard shape:
/// `victories` in the header is the batch-level set (all six), `victory_mask`
/// names the rotation, and each row carries the lanes its own game closed
/// (`victories_off`) so `--analyze` can read a lane gene with its lane open
/// against closed.
///
/// ⭐ THE EXPLICIT CYCLE (`--victory-mask cycle:none,diplomatic,diplomatic+religious`,
/// 2026-12-11). The same per-game machinery with the masks named instead of
/// enumerated: the game on `seed` plays entry `seed % count` of the list, each
/// entry the lanes it closes joined with `+` (`none` closes nothing), and a
/// repeated entry weights its mask. That cycle mirrors Home's three 6P Elo
/// columns — all lanes, no Diplomatic, no Diplomatic or Religious — a third
/// of the games each. Those are the live Lv 8 testing kinds. In the unmasked
/// screen a Diplomatic victory decides 28.5% of games, and a gene that acts
/// only with Diplomatic off never fires. Every lane must be open in at least
/// one entry, so every lane is still live across the batch and the batch
/// keeps the standard shape exactly as a rotation does. A cycle of one entry
/// would close the same lanes in every game: that is `--victories`, a probe.
#[derive(Clone, Debug, PartialEq, Eq)]
struct VictoryMask {
    /// How many real conditions each game closes under `rotate:N`; 0 for a
    /// cycle.
    rotate: usize,
    /// `cycle:`'s masks in the order given, each sorted by name; empty for a
    /// rotation.
    cycle: Vec<Vec<&'static str>>,
}

impl VictoryMask {
    fn parse(text: &str) -> Result<VictoryMask, String> {
        if let Some(list) = text.strip_prefix("cycle:") {
            return Self::parse_cycle(list);
        }
        let Some(n) = text.strip_prefix("rotate:") else {
            return Err(format!(
                "unknown victory mask {text:?}; the forms are rotate:N and cycle:MASK,MASK,... \
                 (a MASK is lanes joined with + or none)"
            ));
        };
        let rotate: usize = n
            .trim()
            .parse()
            .map_err(|_| format!("rotate:{n}: N must be a whole number"))?;
        if rotate == 0 {
            return Err("rotate:0 closes nothing; leave --victory-mask off instead".to_string());
        }
        Ok(VictoryMask {
            rotate,
            cycle: Vec::new(),
        })
    }

    /// `cycle:none,diplomatic,diplomatic+religious`: the masks in order.
    fn parse_cycle(list: &str) -> Result<VictoryMask, String> {
        let mut cycle = Vec::new();
        for entry in list.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                return Err(format!(
                    "cycle:{list}: an empty mask; write none to close nothing"
                ));
            }
            let mut mask: Vec<&'static str> = Vec::new();
            if entry != "none" {
                for lane in entry.split('+') {
                    let lane = lane.trim();
                    let Some(&known) = MASKABLE_LANES.iter().find(|known| **known == lane) else {
                        return Err(format!(
                            "cycle:{list}: {lane:?} is not a maskable lane ({}); score is the clock \
                             and never closes",
                            MASKABLE_LANES.join(",")
                        ));
                    };
                    if mask.contains(&known) {
                        return Err(format!("cycle:{list}: {entry} names {lane} twice"));
                    }
                    mask.push(known);
                }
                mask.sort_unstable();
            }
            cycle.push(mask);
        }
        if cycle.len() < 2 {
            return Err(format!(
                "cycle:{list}: one mask closes the same lanes in every game; that is a fixed \
                 restriction (--victories), not a cycle"
            ));
        }
        if let Some(lane) = MASKABLE_LANES
            .iter()
            .find(|lane| cycle.iter().all(|mask| mask.contains(lane)))
        {
            return Err(format!(
                "cycle:{list}: every mask closes {lane}, so the lane is dead across the batch; \
                 leave it open in at least one mask or restrict --victories instead"
            ));
        }
        Ok(VictoryMask { rotate: 0, cycle })
    }

    fn id(&self) -> String {
        if self.cycle.is_empty() {
            format!("rotate:{}", self.rotate)
        } else {
            format!(
                "cycle:{}",
                self.cycle
                    .iter()
                    .map(|mask| mask_key(mask))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
    }

    /// The fewest real conditions any game of the batch leaves open, given
    /// the lanes `victories` enables: a mask must never leave a game that only
    /// score can end.
    fn fewest_open(&self, victories: civvis::game::VictoryConditions) -> usize {
        let lanes = self.lanes(victories);
        if self.cycle.is_empty() {
            return lanes.len().saturating_sub(self.rotate);
        }
        self.cycle
            .iter()
            .map(|mask| lanes.iter().filter(|lane| !mask.contains(lane)).count())
            .min()
            .unwrap_or(lanes.len())
    }

    /// The lanes the rotation draws from: the maskable lanes `victories`
    /// leaves enabled at the batch level.
    fn lanes(&self, victories: civvis::game::VictoryConditions) -> Vec<&'static str> {
        MASKABLE_LANES
            .iter()
            .copied()
            .filter(|lane| victories.is_enabled(lane))
            .collect()
    }

    /// Every mask the rotation cycles through, in one fixed order: the
    /// N-subsets of [`VictoryMask::lanes`], lexicographic by lane position,
    /// each subset sorted by name. Empty when fewer than N lanes are enabled.
    /// A cycle's masks are its list, each narrowed to the lanes `victories`
    /// enables (closing a lane the batch never opened changes nothing).
    fn masks(&self, victories: civvis::game::VictoryConditions) -> Vec<Vec<&'static str>> {
        if !self.cycle.is_empty() {
            return self
                .cycle
                .iter()
                .map(|mask| {
                    mask.iter()
                        .copied()
                        .filter(|lane| victories.is_enabled(lane))
                        .collect()
                })
                .collect();
        }
        combinations(&self.lanes(victories), self.rotate)
            .into_iter()
            .map(|mut mask| {
                mask.sort_unstable();
                mask
            })
            .collect()
    }

    /// The lanes closed in the game played on `seed`, sorted by name. The
    /// seed modulo the mask count: exactly balanced over any seed window
    /// that is a multiple of the count, never more than one game apart
    /// otherwise, and the same game reproduces the same mask.
    fn closed(&self, seed: u64, victories: civvis::game::VictoryConditions) -> Vec<&'static str> {
        let masks = self.masks(victories);
        if masks.is_empty() {
            return Vec::new();
        }
        masks[(seed % masks.len() as u64) as usize].clone()
    }

    /// The conditions the game on `seed` is played with. Score is on
    /// whatever the batch-level set said: the mask must never leave a game
    /// nobody can win.
    fn apply(
        &self,
        seed: u64,
        victories: civvis::game::VictoryConditions,
    ) -> civvis::game::VictoryConditions {
        let mut conditions = victories;
        for lane in self.closed(seed, victories) {
            match lane {
                "science" => conditions.science = false,
                "culture" => conditions.culture = false,
                "religious" => conditions.religious = false,
                "diplomatic" => conditions.diplomatic = false,
                "domination" => conditions.domination = false,
                _ => {}
            }
        }
        conditions.score = true;
        conditions
    }

    /// Games per mask over `games` consecutive seeds from `start_seed`, keyed
    /// by the closed lanes joined with `+` — what the header pre-registers.
    fn games_by_mask(
        &self,
        start_seed: u64,
        games: usize,
        victories: civvis::game::VictoryConditions,
    ) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for game in 0..games {
            let key = mask_key(&self.closed(start_seed + game as u64, victories));
            *counts.entry(key).or_default() += 1;
        }
        counts
    }
}

/// The k-subsets of `items` in lexicographic order of position.
fn combinations(items: &[&'static str], k: usize) -> Vec<Vec<&'static str>> {
    if k == 0 {
        return vec![Vec::new()];
    }
    if items.len() < k {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, &first) in items.iter().enumerate() {
        for mut rest in combinations(&items[i + 1..], k - 1) {
            rest.insert(0, first);
            out.push(rest);
        }
    }
    out
}

/// ⭐ THE MAJORS' RUNG ROTATION (`--difficulty-rotate king:1,emperor:2,immortal:1`,
/// 2026-08-25).
///
/// The difficulty is the AI handicap every major seat plays with — the yield,
/// combat, experience and era-boost bonuses of `data/difficulties.json` —
/// and the live Civilization VI verification ladder plays Emperor and above,
/// while every screen so far played at the Prince default. A weighted list of
/// rungs is drawn per game from the seed: the weights are laid end to end
/// and the game on `seed` takes the rung at `seed % total`, so a consecutive
/// seed window plays each rung in exactly its share. The barbarian seat keeps
/// its own rung (`SCREEN_BARBARIAN_DIFFICULTY`, Deity) whatever the
/// majors draw. Rows carry the rung their game played, so `--analyze` can
/// read a gene per rung.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DifficultyRotation {
    /// Rung and weight, in the order given.
    rungs: Vec<(String, usize)>,
}

impl DifficultyRotation {
    /// `king:1,emperor:2,immortal:1`; a rung without a weight counts once.
    fn parse(text: &str, known: &[&str]) -> Result<DifficultyRotation, String> {
        let mut rungs = Vec::new();
        for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let (rung, weight) = match entry.split_once(':') {
                Some((rung, weight)) => (
                    rung.trim(),
                    weight
                        .trim()
                        .parse::<usize>()
                        .map_err(|_| format!("{entry}: the weight must be a whole number"))?,
                ),
                None => (entry, 1),
            };
            if !known.contains(&rung) {
                return Err(format!(
                    "unknown difficulty {rung:?}; choose from {known:?}"
                ));
            }
            if weight == 0 {
                return Err(format!(
                    "{entry}: a rung with weight 0 is never played; leave it out"
                ));
            }
            if rungs.iter().any(|(seen, _): &(String, usize)| seen == rung) {
                return Err(format!("{rung} is named twice"));
            }
            rungs.push((rung.to_string(), weight));
        }
        if rungs.len() < 2 {
            return Err(
                "a rotation names at least two rungs (a single rung is --difficulty)".to_string(),
            );
        }
        Ok(DifficultyRotation { rungs })
    }

    fn id(&self) -> String {
        self.rungs
            .iter()
            .map(|(rung, weight)| format!("{rung}:{weight}"))
            .collect::<Vec<_>>()
            .join(",")
    }

    fn total(&self) -> usize {
        self.rungs.iter().map(|(_, weight)| weight).sum()
    }

    /// The rung the game on `seed` plays.
    fn rung(&self, seed: u64) -> &str {
        let mut slot = (seed % self.total() as u64) as usize;
        for (rung, weight) in &self.rungs {
            if slot < *weight {
                return rung;
            }
            slot -= weight;
        }
        &self.rungs[0].0
    }

    /// Games per rung over `games` consecutive seeds from `start_seed` — what
    /// the header pre-registers.
    fn games_by_rung(&self, start_seed: u64, games: usize) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for game in 0..games {
            *counts
                .entry(self.rung(start_seed + game as u64).to_string())
                .or_default() += 1;
        }
        counts
    }
}

/// One mask's name: its closed lanes joined with `+`, or `none`.
fn mask_key<S: AsRef<str>>(closed: &[S]) -> String {
    if closed.is_empty() {
        "none".to_string()
    } else {
        closed
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join("+")
    }
}

/// ⭐ THE DRAW (operator, 2026-08-24). Every tournament genome STARTS FROM
/// THE DEFAULT GENOME: a gene the deployment ships on stays on with
/// probability three quarters (a one-in-four chance of turning off), and a
/// gene it ships off normally stays off with probability three quarters.
/// The batch is deliberately biased toward the genome
/// people actually get — *"we want high level tournament competition and want
/// to select for genes that improve upon this performance, not some baseline
/// performance"* — while every gene still has both arms populated. A gene
/// that is on then picks its version: the top version 60% of the time, one of
/// the others 40% (`BEST_VERSION_SHARE`). Each seat's genome is drawn
/// independently of every other seat and every other game; nothing is paired
/// or complemented. (Until 2026-08-24 a default-off gene was on at one half.)
/// Percentage points per unit of standard error at 80% power, α = 0.05,
/// two-sided: 2.8 standard errors, and 100 to carry a proportion into points.
/// See [`resolving_power`].
const POWER_FACTOR: f64 = 280.0;

const P_ON: f64 = 0.25;
const P_DEFAULT_ON: f64 = 0.75;

/// ⭐ THE CONTESTED FIELD, and why it exists (2026-08-24).
///
/// The standard screen draws every seat's genome from one controller and reads
/// a gene as seats-on against seats-off. That is a good instrument for what it
/// measures and structurally blind to what actually beats us:
///
/// | ending | the standard screen | the live seat, against Firaxis' AI |
/// |---|---:|---:|
/// | diplomatic | 0–1% | **32 of 74 rival wins** — 19.6% of terminal games |
/// | culture | 11–18% | **27 of 74** |
/// | religious | 28–48% | 8 |
///
/// (The standard screen's column is its shares at that date. With the per-seat
/// lane draw of `--target-mix` it ends 24-26% of its games diplomatically; see
/// the module note above and `endings.by_kind` in a batch file.)
///
/// Diplomatic and culture are **83% of every early loss on the live seat** and
/// barely happen here, so every DENIAL gene in the tables has been priced
/// against a field that never threatens the thing the gene denies. That is not
/// a hypothesis: `congress_counter_leader`'s own field doc declines the
/// `world_leader` veto because the census found *"no diplomatic victory in 40
/// games. There is no headroom there to take"* — a census taken in a regime
/// where diplomatic victories do not happen at all.
///
/// The contested field is the answer: `field.len()` major seats are PINNED to
/// pursue a lane with [`AdvancedAi::retarget`], the drawn seats play the same
/// game, and a seat that does not deny the pursuer loses to it. The default
/// field is one of each lane the live seat actually loses to.
const CONTESTED_FIELD: &[&str] = &["diplomatic", "culture"];

/// ⭐ THE FIVE VICTORY-LANE OPT-INS, offered to a field seat by
/// `--contested-field-genes lanes` — and NOT the default, because it was tried
/// and measured worse.
///
/// The reasoning was good and the measurement disagreed.
/// `docs/VICTORY_GENES.md`'s four `lane-*` genes and
/// `competition-victory-points` are precisely the deciders that read the raced
/// lane — Great Person patronage, the policy deck, the Naturalist and the Rock
/// Bands, the space race, and the Diplomatic Victory Points a scored
/// competition pays — and all five ship **off**, so a pursuer seated with the
/// deployment genome alone looked like a pursuer with its lane behaviour
/// switched off.
///
/// Both fields were then run on the same board and the same seeds (92000000+,
/// one diplomatic and one culture pursuer, native competitions on; the
/// artifacts are `docs/gene_screens/2026-08-24-contested-field-*.json`):
///
/// | the field's own genome | games | held the board's top DVP | the most visiting tourists | won |
/// |---|---:|---:|---:|---:|
/// | the deployment genome | 27 | 8 | 7 | **0** |
/// | plus these five | 35 | 4 | 6 | **0** |
///
/// The lane genes made the pursuers hold their own lane's lead **less** often,
/// not more, and neither field ever converted. Two of the five are among the
/// genes this same batch priced on its measured seats, at −17.0 pp ± 6.9 and
/// −15.9 pp ± 7.0 (27 games, 108 seats) — a discovery-sized reading on a small
/// batch, but pointing the other way from the change. So the default stays the
/// deployment genome, which is also the rival the agent actually meets, and the
/// five are kept behind a flag for whoever wants to try again with n behind
/// them.
const CONTESTED_FIELD_GENES: &[&str] = &[
    "lane-great-people",
    "lane-space-race",
    "competition-victory-points",
];

/// One boolean treatment flag read as a gene.
///
/// `after_setup_on` is the flag's state after the seat is built (stock
/// production plus `enable_engine_repairs_universe`), `stock_on` its state on
/// the production agent alone, and `flip` the toggle that moves it away from
/// `after_setup_on`.
struct Gene {
    field: &'static str,
    tag: &'static str,
    /// On after `enable_engine_repairs_universe` — the genome's universe.
    after_setup_on: bool,
    stock_on: bool,
    /// On in the explicit deployment genome, or the universe state for a tag
    /// the native screen cannot price. See `gene_ledger.rs`.
    default_on: bool,
    /// The ledger's pooled on−off win difference in points — the gene's
    /// tracked wins over every screen that priced it (`win_diff_pp`).
    /// `None` for an unmeasured gene. Decides which version of a family is
    /// the best; see `best_version`.
    tracked_wins: Option<f64>,
    flip: fn(&mut AdvancedAi),
    /// A recorded restore that the registry order alone would erase.
    restore_order: Option<usize>,
}

/// A literal tag list just sets the bits. A live header may also need
/// explicit restores after the registry pass, in the recorded caller order.
type LiveGenome = BTreeMap<String, Option<usize>>;

fn live_genome_tags(text: &str) -> Result<LiveGenome, String> {
    use civvis::ai::gene_ledger::active_treatment_versions;

    let text = text.trim();
    if !text.starts_with('{') {
        return Ok(text
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(|tag| (tag.to_string(), None))
            .collect());
    }
    // Read one genome event from why.log, or a whole (possibly pretty
    // printed) run summary. Trailing diagnostic records are not JSON.
    let record = serde_json::Deserializer::from_str(text)
        .into_iter::<serde_json::Value>()
        .next()
        .ok_or("missing genome header")?
        .map_err(|error| format!("not a genome header: {error}"))?;
    let header = record.get("genome_treatments").unwrap_or(&record);
    let treatments = header["treatments"]
        .as_array()
        .ok_or("the genome header has no `treatments` array")?;
    let strings = |key: &str| {
        header[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|tag| tag.as_str())
            .collect::<Vec<_>>()
    };
    let mut tags = strings("production_on");
    let legacy = header["production_on"].is_null()
        && header["ledger_withheld"].is_array()
        && !treatments.is_empty()
        && !treatments
            .iter()
            .filter_map(|tag| tag.as_str())
            .any(|tag| civvis::ai::gene(tag).is_some_and(|gene| gene.production()));
    if legacy {
        // The old live event listed repairs, host adapters and opt-ins
        // only. Its missing stock rows do not mean every one was off.
        eprintln!(
            "legacy live genome has no production_on list, using this build's production defaults"
        );
        tags.extend(
            civvis::ai::GENES
                .iter()
                .filter(|gene| gene.production() && ledger_default(gene.tag, true))
                .map(|gene| gene.tag),
        );
    }
    tags.extend(treatments.iter().filter_map(|tag| tag.as_str()));
    let forced = strings("forced");
    if forced.is_empty() && !legacy && header["production_on"].is_null() {
        return Ok(tags
            .into_iter()
            .map(|tag| (tag.to_string(), None))
            .collect());
    }
    // Older headers could name an inactive sibling beside the winner.
    // Preserve both when the later restore did not clear its sibling.
    let active = active_treatment_versions(tags, &forced);
    let mut on: LiveGenome = active.iter().map(|tag| (tag.to_string(), None)).collect();
    let registry: BTreeSet<_> = active_treatment_versions(active, &[]).into_iter().collect();
    for (order, tag) in forced.into_iter().enumerate() {
        if !registry.contains(tag) {
            if let Some(restore) = on.get_mut(tag) {
                *restore = Some(order);
            }
        }
    }
    Ok(on)
}

/// Hold unscreened genes at the recorded defaults. Report any names this
/// build cannot vary, including the fixed host adapters.
fn apply_live_genome(genes: &mut [Gene], on: &LiveGenome) -> Vec<String> {
    for gene in genes.iter_mut() {
        gene.default_on = on.contains_key(gene.tag);
        gene.restore_order = on.get(gene.tag).copied().flatten();
    }
    on.keys()
        .filter(|tag| !genes.iter().any(|gene| gene.tag == tag.as_str()))
        .cloned()
        .collect()
}

/// The deployment default for a tag: the ledger's say, else the universe.
fn ledger_default(tag: &str, universe_on: bool) -> bool {
    civvis::ai::ledger_default_on(tag).unwrap_or(universe_on)
}

/// Every gene this screen can vary, in the order the genome bits are written.
///
/// ⚠ Discovered from the registry (`src/ai/advanced/genes.rs`), never listed
/// by hand: every `screenable()` row — the engine repairs, the production
/// genes and the opt-ins — in registry order. A host-only gene reads Civ 6
/// state a native board does not have and is excluded rather than measured.
fn gene_table() -> Vec<Gene> {
    civvis::ai::screenable_genes()
        .into_iter()
        .map(|gene| Gene {
            field: gene.field,
            tag: gene.tag,
            after_setup_on: gene.universe_on(),
            stock_on: gene.stock_on(),
            default_on: ledger_default(gene.tag, gene.universe_on()),
            tracked_wins: civvis::ai::ledger_verdict(gene.tag).and_then(|row| row.win_diff_pp),
            restore_order: None,
            flip: if gene.universe_on() {
                gene.disable
            } else {
                gene.enable
            },
        })
        .collect()
}

fn is_zero_usize(value: &usize) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

/// ⭐ THE RIVAL MIX (`--rivals firaxis-mix`, 2026-08-25).
///
/// The standard screen's opposition is the other drawn genomes: every effect
/// is averaged over random opposing genomes drawn from the same controller,
/// which is the right instrument for "does this gene help against the
/// ecosystem" and a blind one for "does it help against a rival that is not
/// us". With the mix, ONE major seat per game — its chair rotating with the
/// game index like a contested pin, so no position is always the rival —
/// plays a fixed opponent instead of a drawn genome, and the kind of opponent
/// rotates per game from the seed:
///
/// - `legacy` — [`AdvancedAi::legacy`], the frozen anchor;
/// - `firaxis-mix` — the STOCK agent, [`AdvancedAi::new`], retargeted at one
///   victory lane drawn in the shares the live Civilization VI ladder lost to
///   in August: diplomatic 32 : culture 27 : religious 8 : science 4 :
///   domination 1 ([`FIRAXIS_MIX_LANES`], the Hall of Fame census in
///   `docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md`);
/// - `random` — a genome with every screened gene on at one half, drawn like
///   any seat's (under `--deployment-genome`, where nothing is screened, that
///   is exactly the deployment genome).
///
/// ⚠ **`AdvancedAi::new()` is NOT the deployment genome**, whatever this
/// comment said when the mix was written. Since #3749 (2026-09-24) the
/// deployment genome is the universe plus the ledger
/// (`AdvancedAi::enable_engine_repairs`); the stock constructor carries only
/// the six `Production` genes and `Weights::default().city_target` of 4. At
/// Immortal behind `--handicap rivals` it holds 3–4 cities to turn 150 and
/// builds 0.2 wonders by turn 80, against a live Immortal rival's 6 cities and
/// 3.7 wonders at turn 80 and 9.3 cities at 150. `--rivals firaxis-faithful`
/// ([`FAITHFUL_KIND`]) seats the deployment genome in every chair instead.
///
/// The rival seat is NOT measured: its row is written with `kind: "rival"`
/// so every estimator — which reads `kind == "game"` — skips it, and every
/// measured row of the game says `rival_mix: "measured"`. `--analyze` then
/// reads every gene past the family-wise bar on the three kinds apart and
/// says whether its sign agrees.
const RIVAL_KINDS: [&str; 3] = ["legacy", "firaxis-mix", "random"];

/// `--handicap rivals`: the header value, and the one word the flag accepts
/// besides `all`.
const HANDICAP_RIVALS: &str = "rivals";

/// ⭐ THE HANDICAPPED RIVALS (`--handicap rivals --rival-chairs N`, 2026-09-08).
///
/// The rung the screen plays (`--difficulty emperor`) hands its bonuses to
/// EVERY major alike, because no seat is a person's — so an Emperor screen
/// prices genes among six equally boosted seats, which is not what the live
/// Civilization VI seat meets: there WE get nothing and every rival AI gets
/// Emperor's +16% science/culture, +40% production/gold and its bonus start
/// units. `--handicap rivals` exempts every MEASURED seat from the handicap
/// (`GameOptions::handicap_exempt`) so only the rival chairs play with it,
/// and `--rival-chairs N` seats up to `players - 1` of them, so a six-player
/// game can be one measured seat against five handicapped rivals — the live
/// shape. Both are provenance in the header; `tools/genes.py` records them
/// on the source and `--analyze` refuses to merge files that disagree.
///
/// ⚠ A win column from such a source is a statement about the seat against
/// handicapped rivals, not comparable to the self-play columns; see
/// `docs/GENE_SCREEN.md`.
///
/// `(handicap_rivals, rival_chairs)`, or why the request is refused.
fn rival_settings(
    handicap: Option<&str>,
    rival_chairs: Option<u64>,
    rivals: bool,
    players: usize,
) -> Result<(bool, usize), String> {
    let handicap_rivals = match handicap {
        None | Some("all") => false,
        Some(HANDICAP_RIVALS) => true,
        Some(other) => {
            return Err(format!(
                "unknown --handicap {other:?}; all (every major plays the rung's bonuses) or \
                 rivals (only the rival chairs do)"
            ))
        }
    };
    if handicap_rivals && !rivals {
        return Err(
            "--handicap rivals exempts the measured seats and hands the rung to the rival \
             chairs, so it needs --rivals firaxis-mix|firaxis-faithful|oldguard"
                .to_string(),
        );
    }
    let chairs = match rival_chairs {
        None => 1,
        Some(_) if !rivals => {
            return Err("--rival-chairs seats rival chairs, so it needs --rivals \
                 firaxis-mix|firaxis-faithful|oldguard"
                .to_string())
        }
        Some(0) => return Err("--rival-chairs seats at least one chair".to_string()),
        Some(chairs) if chairs as usize >= players => {
            let most = players.saturating_sub(1);
            return Err(format!(
                "--rival-chairs {chairs} leaves no measured seat among {players} players; at most {most}"
            ));
        }
        Some(chairs) => chairs as usize,
    };
    Ok((handicap_rivals, chairs))
}

/// The lanes a `firaxis-mix` rival pursues, weighted by the live ladder's
/// losses (diplomatic 32 : culture 27 : religious 8 : science 4 : domination 1).
const FIRAXIS_MIX_LANES: [(VictoryTarget, u64); 5] = [
    (VictoryTarget::Diplomacy, 32),
    (VictoryTarget::Culture, 27),
    (VictoryTarget::Religion, 8),
    (VictoryTarget::Science, 4),
    (VictoryTarget::Domination, 1),
];

/// ⭐ `--rivals firaxis-faithful` (2026-10-31): the one kind every rival chair
/// of such a batch plays — the deployment genome, handicapped like any rival,
/// on a lane drawn per chair from [`LIVE_IMMORTAL_LANES`]. No rotation through
/// [`RIVAL_KINDS`]: the stock agent and the frozen anchor are what made the
/// mix's win column unreadable against the live Immortal field.
///
/// Why: on the 49-game Immortal culture screen of 2026-10-30 the measured seat
/// won 12/17 games against the stock `firaxis-mix` chair (every one of them on
/// the diplomatic lane), 4/16 against `legacy` and 0/16 against `random`,
/// which under `--deployment-genome` is this genome; the live Lv 7 seat won 0
/// of ~20 culture seats. See `docs/GENE_SCREEN.md`, "firaxis-faithful".
const FAITHFUL_KIND: &str = "firaxis-faithful";

/// ⭐ `--rivals oldguard`: every rival chair plays the frozen legacy stand-in
/// (`AdvancedAi::legacy()`), the one stand-in both the Elo model and native
/// probes agree tracks live Firaxis win rates from Prince to Deity
/// (`docs/GENE_SCREEN.md`, "Calibration"). Gives every game to the calibrated
/// field instead of spending two games in three on uncalibrated `firaxis-mix`
/// chairs. Since 2026-12-18 the chair handles its units as a current
/// controller does (`AdvancedAi::oldguard_rival_chair`): the frozen anchor
/// lost 5.7 Settlers and 14.6 Builders a game to barbarians, which no live
/// rival does. The `legacy` kind of the `firaxis-mix` rotation is unchanged.
/// At Deity it also settles like the live Deity field
/// ([`oldguard_settles_like_deity`]), and at every rung it leaves the Statue
/// of Liberty to others ([`rivals_leave_the_statue`]).
const OLDGUARD_KIND: &str = "oldguard";

/// ⭐ AN OLDGUARD CHAIR AT DEITY SETTLES WITH `rapid-city-expansion-2`
/// (2026-12-18). The live Deity field builds out every free site: across the
/// 223 six-player Small Deity games of the T11 lane (2026-12-08..17), the
/// rival mean city count reads 3.6 / 4.9 / 6.4 / 7.3 / 9.7 at raw turns
/// 30 / 50 / 80 / 100 / 150, and the best rival holds 9 cities at turn 100 and
/// 12 at 150. The anchor's own city plan (three, plus one each 60 turns,
/// one Settler in flight) held the oldguard chairs to 3.6 / 4.0 / 4.4 / 5.2,
/// and the land they left went to our seat. Against those chairs our Science
/// seat won 10 of 40 games where the live seat wins 7 of 90. The chair keeps
/// the anchor's plan in everything else. Other rungs have no live city census
/// and keep the anchor's pace.
fn oldguard_settles_like_deity(kind: &str, difficulty: &str) -> bool {
    kind == OLDGUARD_KIND && difficulty == "deity"
}

/// The two percentages of `--rival-apostle-attacks HEALTHY:HURT`.
fn attack_shares(spec: &str) -> Option<(u8, u8)> {
    let (healthy, hurt) = spec.split_once(':')?;
    let read = |share: &str| share.trim().parse().ok().filter(|share: &u8| *share <= 100);
    Some((read(healthy)?, read(hurt)?))
}

/// ⭐ A CALIBRATED CHAIR LEAVES THE STATUE OF LIBERTY TO OTHERS
/// (`GameOptions::ai_leaves_the_statue`): the faithful chairs since
/// 2026-12-17, the oldguard chairs since 2026-12-22. In the 73 six-player
/// Deity games of 2026-12-04..22 against the Firaxis AI with every victory
/// on, no rival's Statue ever stood on a plot our seat had seen, and across
/// every rung the host took back its offer of the Statue in 4 of the 118
/// games that made one, never before turn 179 at Deity. Free to build it, an
/// oldguard chair held it at the end of 69 of 200 Deity maps; leaving it, our
/// Diplomatic seat built it in 161 of the same maps instead of 113.
///
/// RHAI v5 does build it: 21 of 37 live Immortal and Deity games.
/// `--rival-statue` ([`rival_statue`]) gives the chairs its pace.
fn rivals_leave_the_statue(faithful: bool, oldguard: bool) -> bool {
    faithful || oldguard
}

/// ⭐ THE LANES A `firaxis-faithful` CHAIR PURSUES, weighted by what beats the
/// live seat. Re-fit 2026-12-15 to the six-player Small Deity corpus, the
/// live lane's own shape: of the 639 games with every victory on that
/// finished from 2026-11-20 (`civvis_ladder.jsonl`), a rival won 455 —
/// technology 390, culture 59, religious 6, diplomatic 0. `None` is an
/// untargeted chair: no `retarget`, so the deployment genome picks its own
/// lane as a `random` rival does; it keeps the tenth of the draw it had.
///
/// Why re-fit: the first fit (2026-10-30, 53 Immortal Pericles seats on
/// four-player Tiny maps: technology 9, culture 6, religious 4 of 19 rival
/// wins) sent a fifth of the chairs down the religion lane, and on the
/// calibrated Deity proxy those chairs won by religion in 6 to 9 of 30 games
/// where live Deity rivals do in 1% (6 of 639). A Religion chair is our own
/// religion strategy, which converts founders the live AIs keep: live rival
/// founders hold their own faith in 75% of the games past turn 120 (210 of
/// 279, 117 logs of 2026-12) and one faith never held every rival met (0 of
/// 117), where the proxy's held all five in 7 of 30.
/// A named constant so it can be re-fit as the corpus accumulates.
const LIVE_IMMORTAL_LANES: [(Option<VictoryTarget>, u64); 4] = [
    (Some(VictoryTarget::Science), 390),
    (Some(VictoryTarget::Culture), 59),
    (Some(VictoryTarget::Religion), 6),
    (None, 50),
];

/// Salt for [`faithful_lane`]'s hash, so it shares no stream with
/// [`draw_genome`]'s.
const FAITHFUL_LANE_SALT: u64 = 0xFA17_4F01_1A4E_5EED;

/// The lane `firaxis-faithful` chair `offset` of the game on `seed` pursues:
/// one draw from [`LIVE_IMMORTAL_LANES`] in their weights, hashed from the
/// seed AND the chair. Unlike [`firaxis_mix_target`], whose 72-slot sequence
/// indexed by `seed / 3` hands 96 consecutive seeds the diplomatic lane,
/// neighbouring seeds and the chairs of one game draw independently, so a
/// short batch already plays the census's mix. `None` is an untargeted chair.
fn faithful_lane(seed: u64, offset: usize) -> Option<VictoryTarget> {
    let total: u64 = LIVE_IMMORTAL_LANES.iter().map(|(_, weight)| weight).sum();
    let mut rng = Rng::new(
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(offset as u64)
            .wrapping_add(FAITHFUL_LANE_SALT),
    );
    let mut slot = rng.next_u64() % total;
    for &(target, weight) in &LIVE_IMMORTAL_LANES {
        if slot < weight {
            return target;
        }
        slot -= weight;
    }
    LIVE_IMMORTAL_LANES[0].0
}

/// What a `firaxis-faithful` chair's row says it pursued.
fn faithful_lane_name(seed: u64, offset: usize) -> &'static str {
    faithful_lane(seed, offset).map_or("own-choice", VictoryTarget::as_str)
}

/// The genome every `firaxis-faithful` chair plays: each gene at its ledger
/// default, read from the registry ([`ledger_default`]) rather than from
/// `Gene::default_on`, which `--live-genome` rewrites. It is what a
/// `--deployment-genome` measured seat plays, and no arm's draw reaches it.
fn faithful_genome(genes: &[Gene]) -> Vec<bool> {
    genes
        .iter()
        .map(|gene| ledger_default(gene.tag, gene.after_setup_on))
        .collect()
}

/// The AI mods `--rival-mod` can seat in the rival chairs.
const RIVAL_MODS: &[&str] = &["rhai-5", RHAI_LIVE, RHAI_MOODS];
/// RHAI v5's rules, and its army, assaults and strength as live games show them.
const RHAI_LIVE: &str = "rhai-5-live";
/// [`RHAI_LIVE`] with wars and friendships that follow the relationship.
const RHAI_MOODS: &str = "rhai-5-moods";
/// Combat Strength a `rhai-5-live` chair's soldiers carry over the rung's own:
/// RHAI's extra level of Diplomatic Visibility (audit: `docs/CHEAT_SCALE.md`).
const RHAI_LIVE_EDGE: f64 = 3.0;

/// ⭐ `--rival-mod`: the runtime modifier bundles (`data/modifiers.json`) a
/// rival chair carries to play under an AI mod's AI-only rules, by the mod's
/// name in the rival mod registry (`tools/civ6_control/rival_mods.py`).
///
/// `rhai-5`, RHAI v5.222 Beta (audit: `docs/CHEAT_SCALE.md`): its Lua gold
/// purchase discounts (Settlers, Builders, Medieval+ and Modern+ units),
/// 45%/35% upgrade discounts, -1/-2/-4 unit maintenance, -20% strategic unit
/// cost, a Corps/Army discount and Siege Move-and-Shoot. The rest of the
/// audit (free strategics and amenities, Tourism, faith-bought civilians,
/// free Settlers and Builders from buildings, the gold vault) is not modelled.
///
/// ⭐ `rhai-5-live` (2026-12-22): those rules, and the chairs fight as live RHAI
/// does. They keep its army (`rival_army`), attack our cities at its rates
/// (`RHAI_RATES`), join each other's wars, carry [`RHAI_LIVE_EDGE`] and play a
/// frozen genome ([`rhai_live_genome`]). It needs `--rival-host-tactics` and `--rival-war-pace`.
///
/// ⭐ `rhai-5-moods` (2026-12-22): `rhai-5-live` whose wars and friendships
/// follow what each chair thinks of our seat (`rival_moods`). Its
/// `--rival-war-pace` counts from RHAI's own fit: 100 is the live rate.
fn rival_mod_bundles(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "rhai-5" | RHAI_LIVE | RHAI_MOODS => {
            Some(&["rhai5", "rhai5_maintenance_2", "rhai5_maintenance_4"])
        }
        _ => None,
    }
}

/// ⭐ `--rival-no-era-boosts` (2026-12-22): on this world the rung hands out no
/// free Eurekas and Inspirations at a new era, as Gathering Storm does not.
///
/// The engine grants every AI above Prince its rung's `ai_era_boosts` of each,
/// on any technology or civic of any era. That is the base game's `HIGH_DIFFICULTY_FREE_{TECH,CIVIC}_BOOSTS`, and the expansions
/// take both away (`DLC/Expansion2/Data/Expansion1_Leaders.xml:136`, `<Delete
/// TraitType="TRAIT_LEADER_MAJOR_CIV"
/// ModifierId="HIGH_DIFFICULTY_FREE_TECH_BOOSTS"/>`; no row of the merged
/// `TraitModifiers` attaches either). An Inspiration for a late civic credits
/// 40% of its cost to lifetime Culture, so the chairs hold two to three times
/// the live rivals' home tourists, and no Culture victory gets past them.
fn without_era_boosts(world: &mut Game, difficulty: &str) {
    let rules = std::sync::Arc::make_mut(&mut world.rules);
    if let Some(rung) = rules.difficulties.get_mut(difficulty) {
        rung.ai_era_boosts = 0;
    }
}

/// The genome of a [`RHAI_LIVE`] chair, frozen: live RHAI stays as it is when
/// our defaults move. The 91 defaults that moved on 2026-12-22 alone took our
/// seat's survival to turn 100 from 75% to 63% (240 paired games). A gene the
/// registry no longer carries is passed over; one it gained since is off.
fn rhai_live_genome(genes: &[Gene]) -> Vec<bool> {
    let on: BTreeSet<&str> = include_str!("gene_screen/rhai_live_chairs.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    genes.iter().map(|gene| on.contains(gene.tag)).collect()
}

/// A [`faithful_rival_seat`] on `genome`.
fn rival_seat_on(
    genes: &[Gene],
    genome: &[bool],
    seed: u64,
    offset: usize,
    pace: bool,
) -> AdvancedAi {
    let mut ai = seat_from_bits(genes, genome, false);
    if let Some(target) = faithful_lane(seed, offset) {
        ai.retarget(target);
    }
    // The live Deity field leaves the Statue of Liberty to us; see
    // `AdvancedAi::rival_leaves_the_statue`.
    ai.set_rival_leaves_the_statue();
    // ...and votes on World Leader the way the live field does: `A` on
    // itself until a rival nears twenty points. See
    // `AdvancedAi::set_rival_votes_host_world_leader`.
    ai.set_rival_votes_host_world_leader();
    // ...and races for the Great Prophet on every lane, as the live Deity
    // field does: our genome keeps a Science chair out of the race and a
    // Culture chair out of it at Deity, which left the third and fourth
    // religions 17 and 29 turns behind the live field. Each chair enters at
    // its own turn of the live field's spread. See
    // `AdvancedAi::set_rival_races_for_the_prophet`.
    ai.set_rival_races_for_the_prophet(seed, offset);
    // ...and plans on the game's drawn future tree, as the Firaxis AI does,
    // where our seats plan on the nodes the host has shown them. See
    // `AdvancedAi::set_rival_knows_the_drawn_tree`.
    ai.set_rival_knows_the_drawn_tree();
    // ...and leaves the Fertility Rites pantheon, with its free Builder, to
    // us. See `AdvancedAi::set_rival_leaves_fertility_rites`.
    ai.set_rival_leaves_fertility_rites();
    // ...and sends out Scouts, which is how most live contacts happen. See
    // `AdvancedAi::set_rival_scouts`.
    ai.set_rival_scouts();
    if pace {
        ai.set_rival_city_pace(rival_pace_extra(offset));
    }
    ai
}

/// A `firaxis-faithful` chair: the deployment genome on its own lane. It
/// takes no genome argument on purpose — nothing a measured arm drew, and no
/// `--live-genome` file, can reach the opposition.
fn faithful_rival_seat(genes: &[Gene], seed: u64, offset: usize, pace: bool) -> AdvancedAi {
    rival_seat_on(genes, &faithful_genome(genes), seed, offset, pace)
}

/// ⭐ `--rival-pace`: the cities over the live curve a faithful chair may
/// plan for. Chair 0 of every game — which rotates with the game index — is
/// the field's best rival at [`RIVAL_PACE_BEST_EXTRA`]; the rest plan the
/// curve itself (`rival_pace::LIVE_RIVAL_CITY_PACE` in
/// `src/ai/advanced/rival_pace.rs`).
fn rival_pace_extra(offset: usize) -> usize {
    if offset == 0 {
        RIVAL_PACE_BEST_EXTRA
    } else {
        0
    }
}

/// How far the live Immortal field's best rival runs over its mean: 7 against
/// 6.0 cities at turn 80, 8 against 6.7 at turn 100, 11 against 9.3 at 150
/// (the 4p Tiny Lv 7 census, 2026-10-30), rounded up for the chair that may
/// take it.
const RIVAL_PACE_BEST_EXTRA: usize = 2;

/// ⭐ `--rival-rung`: the rung whose YIELD bonus (`ai_yield_pct`) the rival
/// chairs play (`GameOptions::ai_yield_rung`), named outright (`king`) or as
/// rungs below the game's own (`-2`), so a `--difficulty-rotate` batch keeps
/// the gap on every rung. Every discrete grant — the bonus start units, the
/// era boosts, combat strength and experience — stays on the game's rung.
#[derive(Clone, Debug, PartialEq)]
enum RivalRung {
    Named(String),
    Below(usize),
}

impl RivalRung {
    fn parse(text: &str, known: &[&str]) -> Result<RivalRung, String> {
        let text = text.trim();
        if let Some(steps) = text.strip_prefix('-') {
            return match steps.parse::<usize>() {
                Ok(steps) if steps > 0 => Ok(RivalRung::Below(steps)),
                _ => Err(format!(
                    "--rival-rung {text:?}: a relative rung is -N, N at least 1"
                )),
            };
        }
        if known.contains(&text) {
            Ok(RivalRung::Named(text.to_string()))
        } else {
            Err(format!(
                "unknown --rival-rung {text:?}; name a rung of {known:?} or -N rungs below the game's"
            ))
        }
    }

    /// The header's spelling: the rung's key, or `-N`.
    fn id(&self) -> String {
        match self {
            RivalRung::Named(rung) => rung.clone(),
            RivalRung::Below(steps) => format!("-{steps}"),
        }
    }

    /// The yield rung of a game played at `game_rung` on `ladder` (ladder
    /// order): `-N` steps down, never below the ladder's first rung.
    fn resolve(&self, game_rung: &str, ladder: &[&str]) -> String {
        match self {
            RivalRung::Named(rung) => rung.clone(),
            RivalRung::Below(steps) => {
                let at = ladder
                    .iter()
                    .position(|rung| *rung == game_rung)
                    .unwrap_or(0);
                ladder[at.saturating_sub(*steps)].to_string()
            }
        }
    }
}

/// The kind of rival the game on `seed` seats: the three kinds in turn.
fn rival_kind(seed: u64) -> &'static str {
    RIVAL_KINDS[(seed % RIVAL_KINDS.len() as u64) as usize]
}

/// The header's `rivals` value for a batch with rival chairs.
fn batch_rival_mix(faithful: bool) -> &'static str {
    if faithful {
        FAITHFUL_KIND
    } else {
        "firaxis-mix"
    }
}

/// The kind of rival the game on `seed` seats under the batch's `--rivals`:
/// always [`FAITHFUL_KIND`] for `firaxis-faithful`, else [`rival_kind`].
fn batch_rival_kind(faithful: bool, seed: u64) -> &'static str {
    if faithful {
        FAITHFUL_KIND
    } else {
        rival_kind(seed)
    }
}

/// The major (by index among the majors) that plays the rival in `game`:
/// rotates with the game index, for the reason [`pinned_seats`] gives.
fn rival_index(players: usize, game: usize) -> usize {
    if players == 0 {
        0
    } else {
        game % players
    }
}

/// ⭐ RIVAL CHAIRS (`--rival-chairs N`, 2026-09-08): the `N` majors that play
/// the rival in `game` are the [`rival_index`] chair and the `N - 1` after it,
/// as [`pinned_seats`] lays a field out. `Some(offset)` when major `index`
/// is the `offset`th rival chair of this game, `None` when it is measured.
fn rival_offset(players: usize, game: usize, chairs: usize, index: usize) -> Option<usize> {
    if players == 0 {
        return None;
    }
    (0..chairs).find(|offset| (rival_index(players, game) + offset) % players == index)
}

/// The seed a rival chair draws its `firaxis-mix` lane from: the game's
/// seed advanced one lane slot per chair, so the chairs of one game walk
/// consecutive slots of [`firaxis_mix_target`]'s sequence and a batch's
/// chairs still play each lane its share. Chair 0 draws from the seed
/// itself, so a one-chair batch is byte for byte what it was.
fn rival_lane_seed(seed: u64, offset: usize) -> u64 {
    seed + offset as u64 * RIVAL_KINDS.len() as u64
}

/// The lane a `firaxis-mix` rival on `seed` pursues, drawn from
/// [`FIRAXIS_MIX_LANES`] in their weights: the weights laid end to end and
/// indexed by `seed / 3` (the kind took `seed % 3`), so 72 consecutive
/// firaxis-mix games play each lane exactly its share.
fn firaxis_mix_target(seed: u64) -> VictoryTarget {
    let total: u64 = FIRAXIS_MIX_LANES.iter().map(|(_, weight)| weight).sum();
    let mut slot = (seed / RIVAL_KINDS.len() as u64) % total;
    for &(target, weight) in &FIRAXIS_MIX_LANES {
        if slot < weight {
            return target;
        }
        slot -= weight;
    }
    FIRAXIS_MIX_LANES[0].0
}

/// Games per rival kind over `games` consecutive seeds from `start_seed`.
#[cfg(test)]
fn rival_games(faithful: bool, start_seed: u64, games: usize) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for game in 0..games {
        *counts
            .entry(batch_rival_kind(faithful, start_seed + game as u64).to_string())
            .or_default() += 1;
    }
    counts
}

/// The header's `rivals` value for a batch with rival chairs, covering
/// `oldguard` alongside `firaxis-faithful` and `firaxis-mix`.
fn batch_rival_mode_mix(faithful: bool, oldguard: bool) -> &'static str {
    if oldguard {
        OLDGUARD_KIND
    } else {
        batch_rival_mix(faithful)
    }
}

/// The kind of rival the game on `seed` seats under the batch's `--rivals`:
/// [`OLDGUARD_KIND`] for `oldguard`, [`FAITHFUL_KIND`] for `firaxis-faithful`,
/// else [`rival_kind`].
fn batch_rival_mode_kind(faithful: bool, oldguard: bool, seed: u64) -> &'static str {
    if oldguard {
        OLDGUARD_KIND
    } else {
        batch_rival_kind(faithful, seed)
    }
}

/// Games per rival kind over `games` consecutive seeds from `start_seed`.
fn rival_mode_games(
    faithful: bool,
    oldguard: bool,
    start_seed: u64,
    games: usize,
) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for game in 0..games {
        *counts
            .entry(batch_rival_mode_kind(faithful, oldguard, start_seed + game as u64).to_string())
            .or_default() += 1;
    }
    counts
}

/// The rival seat itself. `random_genome` is the drawn genome a `random`
/// rival plays; the other kinds ignore it.
fn rival_seat(kind: &str, seed: u64, genes: &[Gene], random_genome: &[bool]) -> AdvancedAi {
    match kind {
        "legacy" => AdvancedAi::legacy(),
        OLDGUARD_KIND => AdvancedAi::oldguard_rival_chair(),
        "firaxis-mix" => {
            let mut ai = AdvancedAi::new();
            ai.retarget(firaxis_mix_target(seed));
            ai
        }
        _ => seat_with_genome(genes, random_genome),
    }
}

/// ⭐ THE SCIENCE-PACE MARK, in Standard-speed turns (2026-09-01).
///
/// `techs_150` on a row is the seat's tech count at the start of this
/// batch's own turn equivalent to Standard turn 150 — `Game::standard_duration`,
/// the same `GameSpeed::scale_turns` conversion `science-expansion-phase` uses
/// for its Standard turn 188 (~t125 Online) — so the standard screen at Online
/// speed reads it at turn 99, and a Standard-speed probe at turn 150 itself.
///
/// Why a mid-game count at all: the screen prices every gene by the win share
/// of a six-player game on a 250-turn Online clock, and 52% of those games end
/// on score at the clock, where research speed is invisible. The science-pace
/// genes (`science-building-first`, `first-research-building-reserve`,
/// `science-expansion-phase`, `campus-adjacency-threshold`, the `boost-*`
/// family, `research-tier-premium`, `power-the-laboratory`) sat at ranks
/// 24–193 straddling zero while the live King seat ended every deep game
/// 12–33 techs behind. Standard turn 150 is the middle game: late enough for
/// a Campus-first opening to have compounded, early enough that no lane has
/// been decided.
const SCIENCE_PACE_STANDARD_TURN: u32 = 150;

/// ⭐ THE OPENING BAND MARK, in Standard-speed turns.
///
/// `cities_60` on a row is the seat's city count at the start of this batch's
/// own turn equivalent to Standard turn 60, read exactly the way `techs_150`
/// reads its own mark, so an Online screen takes it at turn 39.
///
/// Why this mark and not another: turn 60 is where the live corpus's single
/// strongest result lives. Over 218 completed live runs **every one of the
/// nine recorded wins had four to six cities at turn 60, and nothing outside
/// that band won** — 0 of 128, one-sided Fisher *p* = 2.6 × 10⁻⁴. It is what
/// `expansion_schedule::EXPANSION_BAND_FLOOR` aims the whole opening at and
/// what `rapid_city_expansion::city_target` composes.
///
/// The live ladder has recorded `cities_at_60` on 359 of its deep runs since
/// long before this; the simulator recorded nothing comparable, so
/// `civ6_trajectory_fidelity.py` could not ask whether a screened game opens
/// the way a live one does — on the one axis the corpus says decides a game.
/// That is the whole reason for the column.
const OPENING_BAND_STANDARD_TURN: u32 = 60;

/// ⭐ THE MARKS THE LIVE LADDER ACTUALLY READS, IN RAW GAME TURNS.
///
/// The two constants above are converted through `Game::standard_duration`,
/// so an Online batch reads them at turns 39 and 99. That is right for
/// comparing screens with each other: a Standard-speed probe and an Online
/// screen then read the same *content*.
///
/// It is wrong for comparing with the live seat, and that mismatch published
/// two false gaps before it was caught. `civ6_play::OPENING_TEMPO_TURN` is 60
/// RAW game turns and `civ6_ladder::tech_marks` reads the first frame at or
/// after RAW turn 150 — no speed conversion on either. So the live figures
/// were being read 21 and 51 turns later than the simulated ones, and were
/// larger for that reason alone: 46 techs against 22, a "2.09x research gap"
/// that was entirely the clock.
///
/// Both corpora run Online, so a raw turn is the same moment on each side.
/// These columns are read at the raw turn and exist only for that comparison;
/// `civ6_trajectory_fidelity.py` uses them and nothing else does.
const LIVE_BAND_GAME_TURN: u32 = 60;
/// A major's `dvp:` counters (`Game::tally_dvp`), keyed by source.
fn dvp_sources(game: &Game, pid: usize) -> BTreeMap<String, i64> {
    game.players[pid]
        .counters
        .iter()
        .filter_map(|(key, points)| {
            key.strip_prefix("dvp:")
                .map(|source| (source.to_string(), *points))
        })
        .collect()
}

/// The live tech mark, in raw game turns. See `LIVE_BAND_GAME_TURN`.
const LIVE_PACE_GAME_TURN: u32 = 150;

/// ⭐ THE TRACE MARKS (`--trace`, 2026-10-31), in raw game turns: the turns
/// the live fidelity census reads a rival at (`events.jsonl` `kind: "state"`
/// rows, first frame of the turn), plus the decades between them.
const TRACE_TURNS: [u32; 15] = [
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 125, 150, 175, 200, 225,
];

/// One major's economy at one [`TRACE_TURNS`] mark: what the live seat's
/// `public_stats`, `culture`, `science`, `tourism` and `domestic_tourists`
/// read for a rival, so a native rival's trajectory can be set beside a live
/// one. Yields are per turn and include the rung's handicap, as the host's do.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct TraceSample {
    turn: u32,
    alive: bool,
    /// Whether this seat played the rung's bonuses (`--handicap rivals`
    /// exempts every measured seat).
    handicapped: bool,
    cities: usize,
    population: i64,
    production: f64,
    food: f64,
    science: f64,
    culture: f64,
    gold: f64,
    faith: f64,
    tourism: f64,
    /// ⚠ `Game::domestic_tourists` is not floored at zero, so a seat whose
    /// people mostly visit others can read negative natively; the host never
    /// does. Engine-side, recorded here as found.
    domestic: i64,
    foreign: i64,
    techs: usize,
    civics: usize,
    wonders: usize,
    districts: usize,
    /// Whether this major has founded a religion, and whether it holds a Holy
    /// Site: the Religion lane's founding gate (`religion-seat-founds-first`).
    /// Absent in older batches.
    #[serde(default)]
    religion: bool,
    #[serde(default)]
    holy_site: bool,
    /// Cities anywhere following this major's founded faith, and the other
    /// living majors whose cities it holds a majority of: the religious
    /// lane's own progress. Absent in older batches.
    #[serde(default)]
    cities_following: usize,
    #[serde(default)]
    majors_following: usize,
    /// ⭐ Cities standing behind walls (any wall hit points). The live census
    /// of the Firaxis field's known cities reads 11% walled at turn 60, 38% at
    /// 100, 53% at 150 and 64% at 200 (11-04, Standard Immortal), which is
    /// what a chair's defence is calibrated against. Absent in older batches.
    #[serde(default)]
    walled: usize,
    /// ⭐ Cities within 2 of their housing ceiling, and of those the ones
    /// with more than 4 surplus food: the growth the ceiling holds back. Live
    /// Deity Online reads 59% of city-turns t30-100 within 2, and 54% of
    /// those over +4 food (11-04). Absent in older batches.
    #[serde(default)]
    near_housing: usize,
    #[serde(default)]
    near_housing_fed: usize,
    /// ⭐ The seat's unit ledger at the mark (`game/combat_ledger.rs`), the
    /// row's end-of-game columns of the same names read mid-game. Absent in
    /// older batches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_killed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_lost: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_lost_to_majors: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_lost_to_barbarians: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    civilians_lost: Option<u32>,
    /// ⭐ The seat's trade at the mark: route capacity (`Game::trade_capacity`),
    /// routes running, how many of those end in another player's city, and
    /// what the routes pay their origins a turn before policies
    /// (`Game::trade_route_yields`): Gold, and every other yield summed. The
    /// live state rows carry the same readings as `trade_capacity` and
    /// `trade_routes[].yields`. Absent in older batches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trade_capacity: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trade_routes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trade_routes_foreign: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route_gold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route_other_yields: Option<f64>,
    /// ⭐ The treasury and the net Gold a turn the last budget settled
    /// (`Player::gold_per_turn`: income less upkeep, with deals), where
    /// `gold` above is the cities' gross yield. Absent in older batches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    treasury: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    net_gold: Option<f64>,
    /// Experiment only: where the measured seat's yields come from.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    books: BTreeMap<String, f64>,
}

/// Experiment only: a seat's worked tiles, districts, specialists, buildings,
/// Amenities and Housing at a mark, summed over its cities.
fn seat_books(g: &Game, pid: usize) -> BTreeMap<String, f64> {
    let mut books: BTreeMap<String, f64> = BTreeMap::new();
    let mut add = |key: String, value: f64| *books.entry(key).or_default() += value;
    for cid in g.player_city_ids(pid) {
        let split = g.city_yield_ledger(cid);
        let city = &g.cities[&cid];
        let pop = f64::from(city.pop);
        add("center_prod".into(), split.center.production);
        add("center_food".into(), split.center.food);
        for (pos, yields) in &split.tiles {
            let tile = &g.map.tiles[pos];
            add("tiles_n".into(), 1.0);
            add("tile_food".into(), yields.food);
            add("tile_prod".into(), yields.production);
            add("tile_gold".into(), yields.gold);
            add("tile_sci".into(), yields.science);
            let kind = match &tile.improvement {
                Some(kind) => kind.to_string(),
                None => format!("bare{}", if tile.hills { "_hills" } else { "" }),
            };
            add(format!("n:{kind}"), 1.0);
            add(format!("p:{kind}"), yields.production);
        }
        for (_, yields) in &split.specialists {
            add("spec_n".into(), 1.0);
            add("spec_prod".into(), yields.production);
            add("spec_sci".into(), yields.science);
        }
        for (_, _, yields) in &split.districts {
            add("dist_prod".into(), yields.production);
            add("dist_sci".into(), yields.science);
        }
        for building in &city.buildings {
            add(format!("b:{building}"), 1.0);
        }
        let surplus = g.city_amenity_surplus(city) as f64;
        add("amenity_surplus_pop".into(), surplus * pop);
        if surplus < 0.0 {
            add("amenity_short_pop".into(), pop);
        }
        if g.city_housing_headroom(city) < 1.0 {
            add("housing_full_n".into(), 1.0);
        }
        add(format!("mood:{}", g.city_happiness(city)), pop);
    }
    let me = &g.players[pid];
    add("faith_bank".into(), me.faith);
    for belief in &me.religion_beliefs {
        add(format!("bel:{belief}"), 1.0);
    }
    // Temporary: what the seat knows of the rivals it has met.
    let ground = |from: Vec<civvis::Pos>| {
        let mut seen: std::collections::BTreeSet<civvis::Pos> = from.iter().copied().collect();
        let mut queue = from;
        while let Some(at) = queue.pop() {
            for next in g.nbrs(at) {
                let walk = g
                    .map
                    .get(next)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile));
                if walk && seen.insert(next) {
                    queue.push(next);
                }
            }
        }
        seen
    };
    let home_ground = ground(
        g.player_city_ids(pid)
            .iter()
            .map(|cid| g.cities[cid].pos)
            .collect(),
    );
    let eyes: Vec<civvis::Pos> = g
        .player_unit_ids(pid)
        .iter()
        .filter(|uid| g.rules.units[g.units[*uid].kind].promotion_class == "recon")
        .map(|uid| g.units[uid].pos)
        .collect();
    let scout_ground = ground(eyes.clone());
    for rival in g.players.iter().filter(|rival| {
        rival.id != pid
            && rival.alive
            && !rival.is_minor
            && !rival.is_barbarian
            && !rival.is_free_city
            && g.has_met(pid, rival.id)
    }) {
        let cities = g.player_city_ids(rival.id);
        let known = cities
            .iter()
            .filter(|cid| me.explored.contains(&g.cities[cid].pos))
            .count();
        let wanted = (cities.len() / 2 + 2).min(cities.len());
        add("r_met".into(), 1.0);
        // Where the cities the seat does not know lie: on ground its own cities
        // or its Scouts reach on foot, borders aside, or over water.
        let open_to_us = g.has_open_borders(pid, rival.id);
        for cid in &cities {
            let pos = g.cities[cid].pos;
            if me.explored.contains(&pos) {
                continue;
            }
            add("m_n".into(), 1.0);
            let ours = home_ground.contains(&pos);
            add("m_home".into(), f64::from(u8::from(ours)));
            add("m_home_open".into(), f64::from(u8::from(ours && open_to_us)));
            let scout = eyes.iter().map(|eye| g.wdist(*eye, pos)).min();
            let reach = scout_ground.contains(&pos);
            add("m_scout".into(), f64::from(u8::from(reach)));
            add("m_scout_open".into(), f64::from(u8::from(reach && open_to_us)));
            if let Some(far) = scout {
                add("m_far".into(), f64::from(far));
                add("m_far_n".into(), 1.0);
            }
        }
        add("r_cities".into(), cities.len() as f64);
        add("r_known".into(), known as f64);
        add("r_charted".into(), f64::from(u8::from(known >= wanted)));
        add(
            "r_open".into(),
            f64::from(u8::from(
                g.enforces_borders(rival.id) && g.has_open_borders(pid, rival.id),
            )),
        );
    }
    for uid in g.player_unit_ids(pid) {
        if g.rules.units[g.units[&uid].kind].promotion_class == "recon" {
            add("r_scouts".into(), 1.0);
        }
    }
    add(
        "founders".into(),
        g.players.iter().filter(|p| p.religion.is_some()).count() as f64,
    );
    for cid in g.player_city_ids(pid) {
        let city = &g.cities[&cid];
        if g.city_has_district_family(city, civvis::name!("holy_site")) {
            add("holy_n".into(), 1.0);
        }
    }
    for uid in g.player_unit_ids(pid) {
        let unit = &g.units[&uid];
        if matches!(
            unit.kind.as_str(),
            "missionary" | "apostle" | "guru" | "inquisitor" | "settler" | "scout"
        ) {
            add(format!("u:{}", unit.kind), 1.0);
            add(format!("c:{}", unit.kind), f64::from(unit.charges));
        }
    }
    for city in g.cities.values().filter(|city| city.owner != pid) {
        let owner = &g.players[city.owner];
        if owner.is_minor || owner.is_barbarian {
            continue;
        }
        add("their_cities".into(), 1.0);
        if me.met.contains(&city.owner) {
            add("met_cities".into(), 1.0);
        }
        if me.explored.contains(&city.pos) {
            add("seen_cities".into(), 1.0);
        }
        match (g.city_religion(city), me.religion.as_deref()) {
            (Some(theirs), Some(ours)) if theirs == ours => add("ours_abroad".into(), 1.0),
            (Some(_), _) => add("other_faith_abroad".into(), 1.0),
            (None, _) => add("no_faith_abroad".into(), 1.0),
        }
    }
    for rival in g.players.iter().filter(|p| !p.is_minor && !p.is_barbarian) {
        if rival.id != pid && rival.alive && me.met.contains(&rival.id) {
            add("met_majors".into(), 1.0);
        }
    }
    books
}

impl TraceSample {
    fn observe(g: &Game, pid: usize) -> Self {
        let cities = g.player_city_ids(pid);
        let mut yields = g.player_yield_extras(pid);
        let (mut population, mut wonders, mut districts) = (0i64, 0usize, 0usize);
        let mut holy_site = false;
        let mut walled = 0usize;
        let (mut near_housing, mut near_housing_fed) = (0usize, 0usize);
        for cid in &cities {
            let city_yields = g.city_yields(*cid);
            yields.add(city_yields);
            if let Some(city) = g.cities.get(cid) {
                if g.city_housing_headroom(city) <= 2.0 {
                    near_housing += 1;
                    if city_yields.food - 2.0 * f64::from(city.pop) > 4.0 {
                        near_housing_fed += 1;
                    }
                }
                if g.city_max_wall_hp(city) > 0 {
                    walled += 1;
                }
                population += i64::from(city.pop);
                wonders += city.wonders.len();
                districts += city.districts.len();
                holy_site |= g.city_has_district_family(city, civvis::name!("holy_site"));
            }
        }
        let routes: Vec<_> = g.routes.iter().filter(|route| route.owner == pid).collect();
        let mut route_yields = civvis::rules::Yields::default();
        for route in &routes {
            if g.cities.contains_key(&route.dest) {
                route_yields.add(g.trade_route_yields(pid, route.dest));
            }
        }
        Self {
            turn: g.turn,
            alive: g.players[pid].alive,
            handicapped: !g.is_handicap_exempt(pid),
            cities: cities.len(),
            population,
            production: yields.production,
            food: yields.food,
            science: yields.science,
            culture: yields.culture,
            gold: yields.gold,
            faith: yields.faith,
            tourism: g.tourism_per_turn(pid),
            domestic: g.domestic_tourists(pid),
            foreign: g.foreign_tourists(pid),
            techs: g.players[pid].techs.len(),
            civics: g.players[pid].civics.len(),
            wonders,
            districts,
            religion: g.players[pid].religion.is_some(),
            holy_site,
            cities_following: g.cities_following_religion(pid),
            majors_following: g.players[pid].religion.as_deref().map_or(0, |faith| {
                (0..g.players.len())
                    .filter(|other| {
                        *other != pid
                            && g.players[*other].alive
                            && !g.players[*other].is_minor
                            && !g.players[*other].is_barbarian
                            && g.civ_follows_religion(*other, faith)
                    })
                    .count()
            }),
            walled,
            near_housing,
            near_housing_fed,
            units_killed: Some(g.combat_ledger(pid).units_killed),
            units_lost: Some(g.combat_ledger(pid).units_lost),
            units_lost_to_majors: Some(g.combat_ledger(pid).units_lost_to_majors),
            units_lost_to_barbarians: Some(g.combat_ledger(pid).units_lost_to_barbarians),
            civilians_lost: Some(g.combat_ledger(pid).civilians_lost),
            trade_capacity: Some(g.trade_capacity(pid)),
            trade_routes: Some(routes.len() as i64),
            trade_routes_foreign: Some(
                routes
                    .iter()
                    .filter(|route| {
                        g.cities
                            .get(&route.dest)
                            .is_some_and(|city| city.owner != pid)
                    })
                    .count() as i64,
            ),
            route_gold: Some(route_yields.gold),
            route_other_yields: Some(route_yields.total() - route_yields.gold),
            treasury: Some(g.players[pid].gold),
            net_gold: Some(g.players[pid].gold_per_turn),
            books: if g.is_handicap_exempt(pid) {
                seat_books(g, pid)
            } else {
                BTreeMap::new()
            },
        }
    }
}

/// One seat of one screened game, written to the JSONL file and read back by
/// `--analyze`. A game yields one row per major seat.
#[derive(Clone, Serialize, Deserialize, Debug)]
struct Row {
    #[serde(default)]
    player_target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    victory_portfolio: Option<civvis::ai::PortfolioReport>,
    /// All measured seats contribute trajectories, not just winners. Empty
    /// in older batches means unmeasured, never a zero-valued trajectory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trajectory: Vec<civvis::ai::player::PaceSample>,
    /// ⭐ `--host-only-p`: the host-only genes this measured seat withheld
    /// ([`HOST_ONLY_KEEP`]). Empty, and so absent, without the flag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    host_only_off: Vec<String>,
    /// ⭐ `--trace`: this seat's economy at every [`TRACE_TURNS`] mark it
    /// lived to, rival chairs included. Empty — and so absent from the row —
    /// without the flag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trace: Vec<TraceSample>,
    /// ⭐ `--trace`: the turn this seat landed each space project it landed
    /// (`launch_earth_satellite` … `exoplanet_expedition`), rival chairs
    /// included. Empty — and so absent — without the flag, or with none landed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    project_turns: BTreeMap<String, u32>,
    /// ⭐ `--rival-war-pace`: the turns a rival chair declared war on this
    /// seat through the knob ([`rival_war_pace`]). Empty — and absent —
    /// without the flag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rival_war_turns: Vec<u32>,
    /// ⭐ `--rival-war-pace`: the friendship census of the rival chairs with
    /// this seat, per raw-turn band of [`rival_war_pace::BOND_BANDS`] (1-30
    /// … 151 on): chair-turns met and at peace, and of those the turns they
    /// were friends. The live Deity shares are 1/13/37/46/46/38% (see
    /// [`rival_war_pace`]). Empty — and absent — without the flag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rival_friend_census: Vec<[u32; 2]>,
    /// ⭐ `--rival-mod`: the rivals' turns at peace with this seat by what they
    /// were to it, with the wars that opened out of each state, and every war
    /// as it opened ([`rival_moods::Census`]). Empty, and absent, without it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rival_moods: Vec<rival_moods::MoodRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rival_openings: Vec<rival_moods::Opening>,
    /// When this seat met each chair, and when the two became friends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rival_contacts: Vec<rival_moods::Contact>,
    /// ⭐ `--trace` or `--rival-war-pace`: the turns this seat entered a war
    /// with another major, whoever declared it — the live ladder's war
    /// census, for calibrating the knob. Empty — and absent — otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    war_starts: Vec<u32>,
    /// ⭐ `--trace` or `--rival-war-pace`: cities this seat founded and
    /// somebody else held at raw turn 100, and cities it had captured by
    /// then — the live ladder's turn-100 marks. `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cities_lost_100: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cities_taken_100: Option<usize>,
    /// `game` for a screened seat. (Files written by the earlier paired designs
    /// also hold `anchor` rows; those are skipped by every estimate here.)
    kind: String,
    /// The game's index in its batch: seed `start_seed + game`.
    #[serde(default)]
    game: usize,
    /// ⚠ Legacy only. Files written by the paired designs name a row by the
    /// map pair it came from and the arm it played; seats of one game share
    /// `(seed, arm)`. New files write neither.
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pair: usize,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    arm: u8,
    seed: u64,
    seat: usize,
    /// One char per gene in header order: `1` on, `0` off.
    genome: String,
    win: bool,
    winner: Option<usize>,
    victory: String,
    turn: u32,
    score: i64,
    /// This seat's score over the sum of every major's score.
    score_share: f64,
    /// 1 = highest score among majors.
    rank: usize,
    cities: usize,
    alive: bool,
    /// Whole-game wall seconds; every seat of one game carries the same value.
    secs: f64,
    /// CPU seconds the game's own thread spent playing it, where the platform
    /// says ([`thread_cpu_seconds`]); every seat of one game carries the same
    /// value.
    ///
    /// ★ WALL SECONDS COUNT THE TIME A WORKER STOOD STOPPED. A tournament that
    /// shares its host is paused by a governor
    /// (`tools/continuous_batch_scheduler.py`), and since 2026-11-22 that
    /// governor stops whole workers: one game waits minutes and its neighbour
    /// not at all, so `secs` says how long the host was busy as much as what
    /// the genome cost. This does not move while the thread is stopped or
    /// waiting for a core. The cost columns are fitted on it whenever every
    /// timed game carries it ([`cost_clock`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cpu_secs: Option<f64>,
    /// ★ WHY THE SEAT LOST, NOT ONLY THAT IT DID. The first native runs said
    /// two thirds of games ended by RELIGIOUS conversion at a median of turn
    /// 149 — the single largest failure mode on the board — and the rows could
    /// not say one thing about how the losing seat stood in that race. These
    /// fields are the cheapest possible answer, all end-of-game reads, and
    /// they turn "lost to religion" into a diagnosis: did it found a faith at
    /// all, how many of its own cities were flying a foreign one at the end,
    /// was the faith banked rather than spent, and had it ever unlocked the
    /// Inquisitor.
    ///
    /// `#[serde(default)]` on every one of them, so a file written before they
    /// existed still analyses.
    #[serde(default)]
    founded_religion: bool,
    /// Our cities whose MAJORITY religion is somebody else's faith.
    #[serde(default)]
    foreign_faith_cities: usize,
    /// Religions founded in the world by the end, ours included, and the
    /// most living majors other than this seat that follow one religion in
    /// a majority of their cities. A Religious victory needs every other
    /// major converted, so a world of one or two faiths is a short race.
    /// Live Deity games of 2026-12 end with 2.9 founded (2.4 by rivals) and
    /// a largest bloc of 1.8 of the 3.1 rivals met (117 logs past turn 120);
    /// the calibrated Deity proxy's rivals won by religion 3-9 times in 30
    /// games where live Deity rivals do in 1.5% (2026-12-15), and these say
    /// whether its rivals found too few faiths to block each other.
    #[serde(default)]
    religions_founded: usize,
    #[serde(default)]
    rival_majority_bloc: usize,
    /// Living majors other than this seat at the end, and how many of them
    /// follow this seat's religion in a majority of their cities. A
    /// Religious victory needs every one. The calibrated Deity proxy's
    /// Religious lane won 0 of 180 games on 2026-12-16 where the live lane
    /// won 4 of 37 since 2026-12-13, and the live loss
    /// `civvis-t11-20261216T062147Z` ended with three of five rivals on our
    /// faith (`state.rivals[].religion`): these say whether the proxy's seat
    /// converts as far as the live one does.
    #[serde(default)]
    rivals_alive: usize,
    #[serde(default)]
    rivals_on_our_faith: usize,
    /// Who holds the Statue of Liberty at the end — `"ours"`, `"rival"` (a
    /// major), `"minor"`, or absent when nobody built it — and the most
    /// Production one of this seat's cities had put into a Statue, paused
    /// or building.
    /// Its four Diplomatic Victory points are a fifth of the win: live Deity
    /// Small games with every victory on (2026-12, 18 logs past turn 120)
    /// end with our Statue in 7 of 18, and all four Statues our Science seat
    /// built on 2026-12-07/08 ended in Diplomatic wins. On the calibrated
    /// Deity proxy our seat ended with no wonder at all in 58 of 60 games
    /// (2026-12-15) with the Statue genes on, and these say whether a rival
    /// beat it to the Statue or it never got one built.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statue_of_liberty: Option<String>,
    #[serde(default)]
    statue_progress: f64,
    /// Faith still in the bank at the end. A seat losing the conversion race
    /// with a thousand faith unspent is a spending defect, not a race it could
    /// not have run.
    #[serde(default)]
    faith: f64,
    /// Whether an Inquisition was ever launched — the gate that has to fall
    /// before an Inquisitor can be bought at all.
    #[serde(default)]
    inquisition: bool,
    #[serde(default)]
    techs: usize,
    /// ⭐ SCIENCE PACE (2026-09-01): techs known at the start of the turn
    /// equivalent to Standard turn `SCIENCE_PACE_STANDARD_TURN` on this
    /// batch's clock, or the final count when the game ended before it (no
    /// research happens after the end). `techs` above is the end-of-game
    /// count. `None` in every file written before the field existed, and not
    /// written then, so `--analyze` reports `science_pace` as null for such
    /// a file rather than a Δ of zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    techs_150: Option<usize>,
    /// ⭐ CITY DEVELOPMENT: districts and buildings the empire finished, and
    /// the specialty districts among them.
    ///
    /// The empire's failure at Emperor is CONVERSION, not width, and nothing
    /// on this row could show it. Measured over the 30-game deployment-shape
    /// run in `docs/fidelity/`, against the best rival: cities **0.83**, but
    /// science per city **0.32** and faith per city **0.30**. We hold the
    /// leader's land and each of our cities yields about a third of theirs.
    /// The shortfall is uniform across yields, so it is one cause rather than
    /// a science-specific one — and the obvious candidate is that the cities
    /// are simply not built up. `docs/` already records the anecdote from
    /// three deep games ("11 cities with 3 Libraries", "9 Campus districts
    /// against 3 science buildings"); these columns make it a standing number
    /// that any screen can read.
    ///
    /// `specialty_districts` is the count Civilization VI treats as
    /// specialty (`Game::city_specialty_district_count`) — the ones that carry
    /// the yield buildings — as distinct from walls, an aqueduct or a canal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    districts: Option<usize>,
    /// See `districts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    specialty_districts: Option<usize>,
    /// See `districts`. Wonders are counted separately by `wonders`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    buildings: Option<usize>,
    /// ⭐ THE CITY LEDGER, the starkest number the live corpus reports.
    ///
    /// `cities_taken` is the seat's `captures` counter — cities it conquered,
    /// the one `capture_rewards` bumps. `cities_lost` is read off the final
    /// board: a city this seat FOUNDED (`original_owner`) that somebody else
    /// holds at the end. Together they are the sim-side twin of the live
    /// `combat` block's `cities_taken` / `cities_lost`.
    ///
    /// Why they are worth a column: over 96 deep live Emperor runs the seat
    /// took **2 cities and lost 65**. Nothing on this side could be set beside
    /// that, so nobody could tell whether the empire loses cities because the
    /// strategy is wrong or because the live bridge cannot execute the orders
    /// the strategy gives — which are different problems with different fixes.
    ///
    /// Unit kills and losses are the `units_*` columns below, read off the
    /// engine's per-player ledger rather than invented here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cities_taken: Option<usize>,
    /// The other half of the city ledger. See `cities_taken`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cities_lost: Option<usize>,
    /// Cities of this seat that revolted to the Free Cities on Loyalty (the
    /// world's `loyalty_revolts` tally), whoever founded them. `cities_lost`
    /// cannot tell a revolt from a conquest. On the calibrated Deity field our
    /// Science seat lost a founded city in 137 of 343 games while declaring
    /// a war in about 1 in 30, so most of those losses look like revolts.
    /// This column measures the share directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    loyalty_revolts: Option<usize>,
    /// Whether this seat holds its own original capital when the game ends
    /// (the city it founded as its capital, `is_capital`, still its own).
    /// The live corpus's `capital_kpi` column; `None` in every file written
    /// before the field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    capital_held: Option<bool>,
    /// ⭐ THE UNIT LEDGER, the city ledger's twin for the army (2026-11-12):
    /// enemy military units this seat's units, cities and districts killed;
    /// its own military units lost, and of those the ones a major and the
    /// barbarians struck (`units_lost_to_city_states` is the third split;
    /// the Free Cities' are in none); its own civilians and support units
    /// captured or destroyed. Read off `Game::combat_ledger`, which counts
    /// each unit where the engine removes it (`game/combat_ledger.rs`).
    /// `None` in every file written before, and not written then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_killed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_lost: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_lost_to_majors: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_lost_to_city_states: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units_lost_to_barbarians: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    civilians_lost: Option<u32>,
    /// ⭐ THE EDGE LEDGER (2026-11-13): every unit-on-unit blow this seat's
    /// units took and struck, by base gap (the ruleset's attack strength
    /// minus the target's Combat strength) and by total gap (the strengths
    /// the blow was resolved with), and the majors' mean base gap by turn
    /// bucket. Read off `Game::combat_ledger` (`game/combat_ledger.rs`,
    /// `docs/EDGE_LEDGER.md`). `None` in every file written before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edge: Option<civvis::game::EdgeLedger>,
    /// ⭐ The edge ledger's marks: at each Online-equivalent turn 50, 100
    /// and 150 the seat lived to, its land army, how much of it could
    /// upgrade, its treasury, and the rival majors' land units in its sight
    /// (`edge_ledger::EdgeMark`). Empty — and absent — in files written
    /// before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    edge_marks: Vec<edge_ledger::EdgeMark>,
    /// ⭐ WHO ORDERED THE UNITS THAT DIED: this seat's military units that
    /// died, by the step that last moved, held or struck with them, as
    /// `step: [ended its last turn within two tiles of a visible hostile,
    /// beyond]`. Only steps that saw a death are written; `other` is an
    /// order no step named. See `ai/advanced/last_orders.rs`. Empty — and
    /// absent — in files written before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    last_orders: BTreeMap<String, [u32; 2]>,
    /// ⭐ ONE OWNER PER UNIT: this seat's orders that crossed another claim
    /// on the unit, as `owner:step: [crossed, deliberate, refused]` (refused
    /// only under `one-owner-per-unit`). Only cells that saw anything are
    /// written. See `ai/advanced/unit_owner.rs`. Empty — and absent — in
    /// files written before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    claim_crossings: BTreeMap<String, [u32; 3]>,
    /// ⭐ `--rival-host-tactics` / `--chair-tactics-census`: how this game's
    /// rival chairs fought the measured seat, `row: [hits, rows]` in the
    /// table `tools/fit_host_enemy.py rates` prints for the live host, and
    /// what the switch did (`gate: ...`). Empty — and absent — otherwise.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    chair_tactics: BTreeMap<String, [f64; 2]>,
    /// This seat's military unit-turns, counted at the end of each of its
    /// turns, and those no step ordered. `None` in files written before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unit_turns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unordered_unit_turns: Option<u32>,
    /// ⭐ THE OPENING BAND: cities held at the start of the turn equivalent to
    /// Standard turn `OPENING_BAND_STANDARD_TURN`, or the final count when the
    /// game ended before it. `None` in every file written before the field
    /// existed, and not written then, so a reader can tell "not recorded" from
    /// "opened with none".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cities_60: Option<usize>,
    /// Cities held at the mark `techs_150` reads, turn 99 of an Online game,
    /// or the final count when the game ended before it. `None` in every file
    /// written before 2026-12-23, and not written then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cities_150: Option<usize>,
    /// The districts finished and the Production a turn at that mark
    /// ([`unit_ledger::built`]), or the final ones when the game ended before
    /// it. `None` in every file written before 2026-12-24, and not written
    /// then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    districts_150: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    production_150: Option<f64>,
    /// Cities at RAW game turn `LIVE_BAND_GAME_TURN`, the mark the live
    /// ladder reads. Only `civ6_trajectory_fidelity.py` consumes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cities_at_game_turn_60: Option<usize>,
    /// The game turn this seat founded (or took) its second city, and its
    /// third: the turn before the first turn it began holding that many.
    /// `None` when it never did, and in files written before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    city_two_turn: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    city_three_turn: Option<u32>,
    /// This seat's road to a religion, as game turns: its first finished Holy
    /// Site, its Great Prophet, its religion founded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    religion_marks: Option<[Option<u32>; 3]>,
    /// This seat's road to the Statue of Liberty, as game turns: Civil
    /// Engineering learned, its first Harbor, the first turn one of its cities
    /// held Production in the Statue, and the turn it held the finished
    /// Statue. `None` where it never got there. Live (2026-12-07/08, Deity
    /// Small) our seat started the Statue the turn it was offered (126-166)
    /// and finished it 19-28 turns later; on the Deity proxy every loss with
    /// `diplomat-budgets-the-congress` on ended at 17-19 points without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statue_civic_turn: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statue_harbor_turn: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statue_started_turn: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statue_built_turn: Option<u32>,
    /// Turns one of this seat's cities had the Statue at the head of its
    /// queue, and that city's mean Production a turn over them. Live
    /// (2026-12-05/06, Deity Small) the seat built it without a pause in
    /// 29-33 turns from cities making 12-27 a turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statue_build_turns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statue_city_production: Option<f64>,
    /// The Aid Requests of the game, two Diplomatic points each to first
    /// place, with this seat's score and the best rival's at the last reading
    /// (one round before the close). In 94 finished live requests
    /// (2026-12-12 to 12-23) our seat led 64 and a rival had scored in 29.
    /// Empty in older batches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aid_requests: Vec<AidRequest>,
    /// Techs at RAW game turn `LIVE_PACE_GAME_TURN`, the mark the live ladder
    /// reads. Only `civ6_trajectory_fidelity.py` consumes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    techs_at_game_turn_150: Option<usize>,
    /// Science per turn over this seat's cities at the end of the game
    /// (`Game::city_yields`, the read `victory_eval` prints). `None` as above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    science_end: Option<f64>,
    /// ★ Wonders standing in this seat's cities at the end. `Game::score_parts`
    /// awards **15 points a wonder** — the densest line of a score tally that
    /// decides three quarters of the games this screen plays — and the
    /// `Item::Wonder` arm of `production_value` refuses every wonder outside a
    /// Culture plan, a Score target or an untargeted Egypt or China. Whether
    /// that refusal actually costs the agent a wonder was argued from prose for
    /// months and never read out of a batch; this field is the reading. ⚠ It is
    /// a census, not a lever: within one arm wonders track score share and so
    /// do cities, and only an on−off contrast says which way it runs.
    #[serde(default)]
    wonders: usize,
    #[serde(default)]
    military: f64,
    /// The civilization this seat played. Empty in files written before the
    /// field existed.
    #[serde(default)]
    civ: String,
    /// The war this seat chose and what it took: surprise wars the
    /// `opportunistic-war` gene opened (`raid_wars`), Settlers and Builders
    /// captured by entering their tile (`captured:*`), tiles and district
    /// layers pillaged (`pillages`). A gene that fires in no game measures
    /// nothing — these say whether it fired.
    #[serde(default)]
    raid_wars: i64,
    /// The science-denial rungs: `science-threat-denial`'s denunciations of
    /// a science threat (`denial_denunciations`) and spy postings to a
    /// threat's launch city (`denial_spy_posts`); `science-denial-war`'s
    /// wars opened for a rival's pad (`denial_wars`) and the pads its raid
    /// actually pillaged (`denial_pillages`). One counter per rung that
    /// reaches the board, so a row says which of them ever did.
    #[serde(default)]
    denial_denunciations: i64,
    #[serde(default)]
    denial_spy_posts: i64,
    #[serde(default)]
    denial_wars: i64,
    #[serde(default)]
    denial_pillages: i64,
    /// The `city-campaign-3` gene's plans drawn, wars found open under a plan,
    /// and planned cities taken, and the `campaign-pillage` gene's pillages
    /// (`campaign:*`, 2026-08-24).
    #[serde(default)]
    campaign_plans: i64,
    #[serde(default)]
    campaign_wars: i64,
    #[serde(default)]
    campaign_captures: i64,
    #[serde(default)]
    campaign_pillages: i64,
    /// Accepted promotions changed by `siege-promotions-open-the-walls`.
    #[serde(default)]
    siege_wall_promotions: i64,
    #[serde(default)]
    settlers_captured: i64,
    /// Settlers this seat lost to a barbarian capture: the live ladder's
    /// `settlers_captured` column (`tools/civ6_settler_captures.py`), which
    /// counts the other way round from `settlers_captured` here. In 251 live
    /// Deity small-map runs since 2026-12-01 the live seat lost 0.61 a game,
    /// 99 runs at least one, mostly between turns 20 and 60; runs losing two
    /// or more won 6.4% against 17.6% with none (since 2026-11-15). Absent
    /// in older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settlers_lost_to_barbarians: Option<i64>,
    /// Builders this seat lost to a barbarian capture. As above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    builders_lost_to_barbarians: Option<i64>,
    #[serde(default)]
    builders_captured: i64,
    /// Religious units of this seat condemned by the barbarian seat
    /// (`religious_lost_to_barbarians`, 2026-08-24): what the barbarian
    /// heretic hunt takes, and what `missionary-evades-raiders` keeps.
    #[serde(default)]
    religious_lost: i64,
    #[serde(default)]
    pillages: i64,
    /// The seat's decisions, tracked to completion (`commit:*`,
    /// `docs/COMMITMENTS.md`): settle sites, Builder tiles and the Conquest
    /// target city, summed. `forgotten_turns` are open decisions the
    /// owner did not act on with movement to spend; `stalled_turns` acted on
    /// without getting closer; `late_turns` open past the ETA they were priced
    /// at. `open_turns` is their denominator.
    #[serde(default)]
    commit_made: i64,
    #[serde(default)]
    commit_completed: i64,
    #[serde(default)]
    commit_retargeted: i64,
    #[serde(default)]
    commit_abandoned: i64,
    #[serde(default)]
    commit_lost: i64,
    #[serde(default)]
    commit_open_turns: i64,
    #[serde(default)]
    commit_forgotten_turns: i64,
    #[serde(default)]
    commit_stalled_turns: i64,
    #[serde(default)]
    commit_late_turns: i64,
    #[serde(default)]
    commit_completion_turns: i64,
    #[serde(default)]
    commit_eta_turns: i64,
    /// Settlers counted as prizes at the raids' declarations.
    #[serde(default)]
    raid_settler_prizes: i64,
    /// ⭐ WHERE THIS SEAT STOOD IN THE TWO LANES THAT ACTUALLY BEAT US, and
    /// where the best rival stood.
    ///
    /// 83% of every early loss on the live Civilization VI seat is diplomatic
    /// or culture (`docs/FIDELITY.md`), and until the contested field existed
    /// the screen could not say whether anybody on the board was even
    /// *running* those races. `dvp` is Diplomatic Victory Points against the
    /// twenty a diplomatic victory needs; `tourists` is the visiting tourists
    /// a culture victory is decided on. The `rival_` pair is the highest
    /// either reached on any OTHER major seat, so a measured seat's row proves
    /// the pursuit was real without the pursuer's own row having to exist.
    ///
    /// `#[serde(default)]`, so a file written before the contested field still
    /// analyses; zero is exactly what its absence meant.
    #[serde(default)]
    dvp: i64,
    #[serde(default)]
    rival_dvp: i64,
    /// Where this seat's Diplomatic Victory Points came from, and the best
    /// other major's (the one `rival_dvp` reads): `congress_prediction`,
    /// `world_leader` (net of the points voted away), `competition`, `wonder`
    /// and `tech_or_civic`, from the `dvp:` counters (`Game::tally_dvp`).
    /// Live Deity Small games with every victory on end with ours on about
    /// 19.6 and the best rival's on about 11.5 (18 logs of 2026-12); the
    /// calibrated Deity proxy read 15-16 and 13-14 (2026-12-15), and these
    /// say which source holds the gap. Empty in older batches.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    dvp_sources: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    rival_dvp_sources: BTreeMap<String, i64>,
    #[serde(default)]
    tourists: i64,
    #[serde(default)]
    rival_tourists: i64,
    /// This seat's DOMESTIC tourists — the bar a culture pursuer has to clear,
    /// because `check_culture_victory` asks for more visiting tourists than the
    /// best rival's domestic total and there is no fixed threshold to quote.
    #[serde(default)]
    domestic: i64,
    /// How much of the tree this seat researched with a boost in hand: the
    /// engine only inserts a node into `boosted_*` while it is unresearched,
    /// so the intersection with the researched set is exactly the nodes whose
    /// boost landed before completion. The live ladder's `summary.boosts`
    /// reads the same two ratios off the host's frames, so a screen and a
    /// live run can be compared on one instrument. Written by
    /// `chase-every-boost`'s probe first (2026-09-01); zero on older files.
    #[serde(default)]
    techs_researched: i64,
    #[serde(default)]
    techs_boosted: i64,
    #[serde(default)]
    civics_adopted: i64,
    #[serde(default)]
    civics_inspired: i64,
    /// ⭐ The victory lanes the rotating mask CLOSED in this seat's game,
    /// sorted by name (`--victory-mask rotate:N`). Every seat of one game
    /// carries the same list. Empty in an unmasked game and in every file
    /// written before the mask existed, and not written at all then, so a
    /// standard row is byte for byte what it was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    victories_off: Vec<String>,
    /// ⭐ The difficulty rung the majors played in this seat's game
    /// (`--difficulty`, or the draw of `--difficulty-rotate`). Every seat of
    /// one game carries the same rung. Empty in every file written before
    /// 2026-08-25, which means the Prince default those batches played.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    difficulty: String,
    /// ⭐ THE RIVAL MIX: `measured` on a measured seat's row; on the fixed
    /// opponent's own row (`kind: "rival"`, skipped by every estimator) the
    /// kind it played — `legacy`, `firaxis-mix` or `random`. Empty in a batch
    /// without the mix and in every file written before 2026-08-25.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    rival_mix: String,
    /// The lane a `firaxis-mix` rival pursued, on its own row only.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    rival_target: String,
}

/// The game a row belongs to. Seats of one game share a winner and a timing,
/// so every standard error here is clustered on this key. A screened game is
/// its seed; a legacy paired file plays two games on one seed and tells them
/// apart by arm.
type GameKey = (u64, u8);

impl Row {
    fn game_key(&self) -> GameKey {
        (self.seed, self.arm)
    }

    fn bits(&self) -> Vec<bool> {
        self.genome.chars().map(|c| c == '1').collect()
    }
}

/// ⭐ THE BINARY A SCREEN WAS PLAYED BY, stamped into the batch's own header.
///
/// ⚠⚠ NOTHING CHECKED THIS, AND IT HAS COST THE PROJECT THREE TIMES.
/// `docs/gene_ledger.json` records where a column came from; it never recorded
/// which binary produced it, so a screen could price code that no longer
/// existed and read as current:
///
/// - **P10, 2026-08-22.** #2266 culled ten genes. P10's simulation binary was
///   built 1h43m before that merge, so the batch was already in flight and
///   published a **+63** column for `holy-lane-parity` after the gene's code
///   was gone. The reading was real; the gene came back (#2299) and confirmed
///   directly at +99, z +4.05 (#2307). The project got the right answer from a
///   careful reader, not from a gate.
/// - **#2307's own write-up** had to state its source commit and its binary's
///   SHA-256 in prose, because the artefact had nowhere to put them.
/// - **2026-08-23.** The first standard-shape screen re-priced a gene while a
///   sibling change was minutes from culling it on a legacy reading — which
///   would have made a brand-new screen a source pricing a gene the code no
///   longer had.
///
/// `genes_sha256` is the load-bearing field, and it is the one that cannot go
/// stale: it is hashed from `gene_table()` **as compiled into this binary**,
/// never read back from a file, an environment variable, or a working tree.
/// A commit can be misreported; the gene set of the running code cannot. So
/// `tools/genes.py` re-derives the gene tags at the commit a source
/// claims and refuses that source when the two disagree **in either
/// direction** — a gene priced here and absent there, or a gene present there
/// and never compiled in here. The second is what an unmeasured gene quietly
/// looks like.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq, Eq)]
struct Build {
    /// The commit this binary was built from, or empty when nothing could say
    /// so honestly. Empty is a refusal at the ledger, never a guess.
    commit: String,
    /// Where `commit` came from, so a weak answer cannot pass for a strong
    /// one: `env` (`CIVVIS_COMMIT`, what every supervisor already sets),
    /// `binary-name` (a promoted `civvis-<40-hex>` executable), `build-tree`
    /// (Git in the directory this crate was compiled from), or `unstamped`.
    commit_source: String,
    /// Whether the tree that answered had uncommitted changes to anything the
    /// games are played out of. A dirty tree is not a commit, so the ledger
    /// refuses it: the code that played the games is not recoverable from any
    /// revision.
    ///
    /// Scoped to `BUILD_INPUTS` rather than the whole worktree, and untracked
    /// files are not counted. Both narrowings are the same argument: an
    /// edited analysis tool or an untracked scratch file cannot change how a
    /// game plays out, while anything that can — a source file, the manifest,
    /// the lockfile, a data table — is a tracked change under one of those
    /// paths. A guard that fired on every open editor buffer would be turned
    /// off, and a guard that is turned off measures nothing.
    dirty: bool,
    /// ⭐ The gene set, hashed: sha256 over the tags this binary can vary, in
    /// header order, one per line. See `gene_set_fingerprint`.
    genes_sha256: String,
    /// sha256 of this executable's own bytes — the exact artefact. This is
    /// what `docs/eval/2026-08-22-standard-gene-screen-23622-paired-seats.md`
    /// had to write out by hand as "release binary SHA-256".
    binary_sha256: String,
}

/// ⭐ WHAT THE BATCH WAS LAUNCHED TO PLAY, declared before its first game.
///
/// P10 "ended early at the operator's request" at 5,858 of a planned 10,000
/// games. Stopping early is legitimate and stays legitimate — the operator
/// does it deliberately — but with no pre-registered target the analysis
/// tranche is chosen after seeing the data, and the artefact cannot tell a
/// completed screen from a truncated one. The target is therefore written into
/// the header before the first game finishes, and every `--analyze` reports
/// actual against intended whether or not anyone asks.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq, Eq)]
struct Batch {
    /// Games this segment was launched to play — `--target-games`, else
    /// `--games`. Zero in a file written before pre-registration existed.
    #[serde(default)]
    target_games: usize,
    /// The seat observations that target implies: `target_games × players`.
    /// This is the unit the analysis counts, so intended and actual are the
    /// same currency and their ratio means something.
    #[serde(default)]
    target_seats: usize,
    /// ⚠ Legacy only: the paired designs pre-registered map PAIRS and the
    /// matched seat COMPARISONS (one on-seat against one off-seat) they
    /// implied. Read back so an old file still reports actual against
    /// intended, in seats: a comparison is two seats. New files write neither.
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    target_pairs: usize,
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    target_comparisons: usize,
    /// The seed window the target reserves, inclusive. A run that stops early
    /// leaves the tail of this window unplayed, which is exactly the gap the
    /// analysis prints.
    seed_first: u64,
    seed_last: u64,
}

impl Batch {
    /// The seats this batch was launched to observe, in whichever currency the
    /// file pre-registered. Zero when nothing was pre-registered.
    fn intended_seats(&self) -> usize {
        if self.target_seats > 0 {
            self.target_seats
        } else {
            self.target_comparisons * 2
        }
    }

    fn pre_registered(&self) -> bool {
        self.intended_seats() > 0
    }
}

/// The fingerprint of the gene set a binary can vary: sha256 over the tags in
/// header order, one per line, each newline-terminated.
///
/// `tools/genes.py::gene_set_fingerprint` computes the same string from
/// the registry, `src/ai/advanced/genes.rs` — every `screenable()` row in
/// order — **at any commit** (and from the three tables that preceded it at
/// older commits), which is how a screen is checked against the code it
/// claims to have played.
/// `the_gene_table_is_exactly_what_the_ledger_re_derives_from_the_tables`
/// holds the two rules together against the compiled table itself.
fn gene_set_fingerprint(genes: &[Gene]) -> String {
    let mut text = String::new();
    for gene in genes {
        text.push_str(gene.tag);
        text.push('\n');
    }
    sha256_hex(text.as_bytes())
}

/// Run `git` in `dir`, or `None` when it cannot answer.
fn git(dir: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// A promoted `civvis-<40-hex-sha>` executable names its own revision, exactly
/// as `server.rs` reads it. Kept in step with that reader by
/// `a_promoted_binary_names_its_own_revision`.
fn promoted_binary_commit(name: &str) -> Option<String> {
    let commit = name.strip_prefix("civvis-")?;
    (commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| commit.to_owned())
}

/// Seconds since the epoch that this executable's bytes were last written.
fn binary_mtime_secs(path: &std::path::Path) -> Option<u64> {
    path.metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|since| since.as_secs())
}

/// Everything a played game comes out of: the crate's sources, what pins its
/// build, and the tables it reads. A tracked change under any of these makes
/// the revision a lie; a change anywhere else — an analysis tool, a document —
/// cannot reach a game.
const BUILD_INPUTS: &[&str] = &["src", "Cargo.toml", "Cargo.lock", "build.rs", "data"];

/// Stamp the running binary: its gene set, its own bytes, and the revision it
/// was built from.
///
/// ⚠ THE ORDER IS THE POINT. `CIVVIS_COMMIT` is what every supervisor in this
/// repository already sets (`server.rs`, `spectator_supervisor.py`,
/// `simloop/iterate.sh`) and is the launcher's own word; a promoted
/// `civvis-<sha>` name is the artefact's word; the build tree is a *guess*,
/// because a worktree moves on after a binary is built. That guess is refused
/// outright when the tree's HEAD is newer than this executable's bytes — a
/// stale revision reported confidently is the failure this whole struct
/// exists to stop, and `build.rs` deliberately keeps the revision out of
/// Cargo's inputs (#892) so it cannot be baked in at compile time instead.
fn stamp_build(genes: &[Gene]) -> Build {
    let executable = std::env::current_exe().ok();
    let binary_sha256 = executable
        .as_deref()
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| sha256_hex(&bytes))
        .unwrap_or_default();
    let mut build = Build {
        commit: String::new(),
        commit_source: "unstamped".to_string(),
        dirty: false,
        genes_sha256: gene_set_fingerprint(genes),
        binary_sha256,
    };
    if let Some(commit) = std::env::var("CIVVIS_COMMIT")
        .ok()
        .filter(|commit| !commit.is_empty())
    {
        build.commit = commit;
        build.commit_source = "env".to_string();
        return build;
    }
    if let Some(commit) = executable
        .as_deref()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
        .and_then(promoted_binary_commit)
    {
        build.commit = commit;
        build.commit_source = "binary-name".to_string();
        return build;
    }
    let tree = env!("CARGO_MANIFEST_DIR");
    let Some(head) = git(tree, &["rev-parse", "HEAD"]) else {
        return build;
    };
    // ⚠ Against the last commit that touched a BUILD INPUT, not against HEAD.
    // This fleet lands a hundred merges a day and most of them are tools and
    // documents; comparing with HEAD would call a perfectly good binary stale
    // every time somebody committed a Python file, and a guard that cries wolf
    // is a guard that gets waved through. What matters is whether the tree
    // changed the code the games are played out of since this executable was
    // linked.
    let mut last_touch = vec!["log", "-1", "--format=%ct", "--"];
    last_touch.extend_from_slice(BUILD_INPUTS);
    let code_time: Option<u64> = git(tree, &last_touch).and_then(|at| at.parse().ok());
    let built = executable.as_deref().and_then(binary_mtime_secs);
    if let (Some(code_time), Some(built)) = (code_time, built) {
        if built < code_time {
            // The tree changed the engine after this binary was linked, so its
            // HEAD is not what played the games. Say nothing rather than
            // something false: the ledger refuses an unstamped source, and the
            // fix is a rebuild or an explicit `CIVVIS_COMMIT`.
            //
            // ⚠ The residual this cannot see is a checkout *backwards* — a
            // bisect that moves the tree to an older commit whose code the
            // binary does not have. The gene-set fingerprint is what catches
            // that, whenever the gene set is one of the things that differ.
            build.commit_source = "unstamped-tree-moved".to_string();
            return build;
        }
    }
    build.commit = head;
    build.commit_source = "build-tree".to_string();
    let mut status = vec!["status", "--porcelain", "--untracked-files=no", "--"];
    status.extend_from_slice(BUILD_INPUTS);
    build.dirty = git(tree, &status)
        .map(|changed| !changed.is_empty())
        .unwrap_or(true);
    build
}

/// The first line of the JSONL file: the gene order every genome string is
/// written in, and the profile the games were played at.
#[derive(Clone, Serialize, Deserialize, Debug)]
struct Header {
    #[serde(default)]
    target_mix: String,
    /// Empty means the historical omniscient/native-repair regime.
    #[serde(default)]
    player_contract: String,
    kind: String,
    genes: Vec<String>,
    screened: Vec<String>,
    players: usize,
    width: i32,
    height: i32,
    turns: u32,
    city_states: usize,
    speed: String,
    map: String,
    /// What an un-screened gene is held at. Always `best` — the deployment
    /// genome — for a screen; the earlier designs also had `repairs` and
    /// `stock` probes, which old files may still say.
    baseline: String,
    start_seed: u64,
    /// Whether every seat's civilization was shuffled per map instead of the
    /// stock order (Rome, Egypt, Greece, China, … by seat). Absent in files
    /// written before the flag existed, which means `false`.
    #[serde(default)]
    randomize_civs: bool,
    /// The victory lanes left enabled, comma separated. Absent in files written
    /// before the flag existed, which means all six.
    #[serde(default)]
    victories: String,
    /// Every major seat carries its own drawn genome, so each game yields one
    /// observation per major. Always true for a screen; the classic
    /// one-treated-seat files say `false` (or nothing, which is the same).
    #[serde(default)]
    all_seats: bool,
    /// `independent` — every seat's genome drawn on its own. Files written by
    /// the earlier paired designs say `foldover` or `prior`; absent means
    /// `foldover`. They analyse the same way: rows are rows.
    #[serde(default = "foldover")]
    design: String,
    /// The effective on-probability of each gene in header order, including
    /// family shares and tournament cost limits. A legacy foldover file leaves it
    /// empty, which the analysis reads as one half for every screened gene.
    #[serde(default)]
    prior: Vec<f64>,
    /// The two draw probabilities the batch ran with. Zero in a legacy file.
    #[serde(default)]
    p_on: f64,
    #[serde(default)]
    p_default_on: f64,
    /// ⭐ A FIDELITY RUN, NOT A SCREEN (`--deployment-genome`): every measured
    /// seat played the genome the ledger ships, and no gene was screened, so
    /// this file prices nothing and `tools/genes.py` refuses it as a source.
    /// Absent and unwritten in every ordinary screen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    deployment_genome: bool,
    /// ⭐ The gene FAMILIES: every versioned gene with its versions, in
    /// version order, base first (`war-economy`, `war-economy-2`, …). A seat
    /// plays at most one version of a family, so the screen can say whether
    /// the improvement improved. Re-derived from the tags by `--analyze`;
    /// recorded so a reader of the file sees it too. Empty when no gene is
    /// versioned, and in every legacy file.
    #[serde(default)]
    families: Vec<Vec<String>>,
    /// ⭐ THE CONTESTED FIELD: the victory lanes rival seats were PINNED to
    /// pursue, comma separated, or empty for the standard fieldless screen.
    /// One major seat is pinned per entry and the pinned positions rotate with
    /// the game index.
    ///
    /// A batch with a field is a PROBE by construction: `shape_of` reads it as
    /// `legacy` and `tools/genes.py` refuses it as a ledger source. That is
    /// the whole safety property — a gene priced against a board racing for a
    /// diplomatic victory is not priced against the board every recorded
    /// column was taken on, and the two must never pool.
    ///
    /// ⚠ NAMED `contested_field`, not `field`. Every header the retired paired
    /// designs wrote already carries a `field` — the name of the agent the
    /// treated seat played against (`"advanced"`) — and reusing it would have
    /// made nine historical ledger records read as contested boards. The
    /// collision was caught by `tools/genes.py check` reporting drift on the
    /// ledger's own history, which is exactly what that gate is for.
    #[serde(default)]
    contested_field: String,
    /// Whether this batch ran CIVVIS' own scored competitions
    /// (`Game::native_competitions`). On in the observed-player screen; off in
    /// the historical screen and every file before 2026-08-24. A recurring route to
    /// Diplomatic Victory Points that recurs through the second half of a
    /// game. This is a profile leg; differently configured batches never pool.
    #[serde(default)]
    native_competitions: bool,
    /// ⭐ `simultaneous` when every game played the simultaneous turn
    /// structure (`--turn-structure simultaneous`), empty for the sequential
    /// games every ledger column was taken on. A profile leg: `shape_of` reads
    /// a simultaneous batch as `legacy` and `tools/genes.py` refuses it as a
    /// source, because each of its seats plans against the board as it stood
    /// before anybody moved. Absent from a sequential header, so every file
    /// written before it reads as it always did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    turn_structure: String,
    /// The genes a FIELD seat played on top of the deployment genome, comma
    /// separated (`CONTESTED_FIELD_GENES`). Provenance, not a shape leg — a
    /// batch that has a field is already refused as a source by
    /// `contested_field` — but a reader of the file cannot reconstruct what the
    /// pursuers were without it. Empty in a fieldless batch and in every file
    /// written before 2026-08-24.
    #[serde(default)]
    contested_field_genes: String,
    /// ⭐ THE ROTATING VICTORY MASK: `rotate:N` when each game closed N of
    /// the five real conditions from its seed ([`VictoryMask`]), empty when
    /// every game played the batch-level set. NOT a shape leg: `victories`
    /// above stays the batch-level set and every lane is live across a
    /// rotating batch, so `shape_of` reads it as the standard screen. Absent
    /// in every file written before 2026-08-25.
    #[serde(default)]
    victory_mask: String,
    /// The games this segment pre-registered per mask, keyed by the closed
    /// lanes joined with `+` — derived from the seed window before the first
    /// game, so a stopped batch's intended split is on record. Empty when
    /// there is no mask.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    victory_mask_games: BTreeMap<String, usize>,
    /// ⭐ The majors' difficulty rung when every game played one
    /// (`--difficulty`), or empty under a rotation. Absent in every file
    /// written before 2026-08-25, which means the Prince default. Provenance,
    /// not a shape leg: `tools/genes.py` records it on the source.
    #[serde(default)]
    difficulty: String,
    /// ⭐ THE RUNG ROTATION, `king:1,emperor:2,immortal:1`
    /// ([`DifficultyRotation`]), or empty when every game played `difficulty`.
    #[serde(default)]
    difficulty_rotate: String,
    /// Tournament barbarian rung. Empty in historical files: do not relabel
    /// their unrecorded setting with today's tournament default.
    #[serde(default)]
    barbarian_difficulty: String,
    /// The games this segment pre-registered per rung, from its seed window,
    /// before the first game. Empty without a rotation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    difficulty_games: BTreeMap<String, usize>,
    /// ⭐ THE RIVAL MIX: `firaxis-mix` when one major seat per game played a
    /// fixed opponent ([`RIVAL_KINDS`], rotating per game from the seed),
    /// empty when every major drew a genome. Provenance on the source, not a
    /// shape leg. Absent in every file written before 2026-08-25.
    #[serde(default)]
    rivals: String,
    /// The games this segment pre-registered per rival kind. Empty without
    /// the mix.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    rival_games: BTreeMap<String, usize>,
    /// ⭐ WHO PLAYS THE RUNG'S HANDICAP (`--handicap`, 2026-09-08): `rivals`
    /// when every measured seat was exempted from the difficulty bonuses and
    /// only the rival chairs played with them — the live seat's shape, where
    /// we get nothing at Emperor and every rival AI gets the rung — or empty
    /// for `all`, every major handicapped alike, which every file written
    /// before this field played. Provenance on the source, not a shape leg:
    /// `tools/genes.py` records it when set and refuses to merge files that
    /// disagree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    handicap: String,
    /// Rival chairs per game (`--rival-chairs N`), written with the mix; zero
    /// in a file without the mix and in every file written before
    /// 2026-09-08, which seated one.
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    rival_chairs: usize,
    /// ⭐ `--rival-rung` (2026-10-31): the rung whose yield bonus the rival
    /// chairs played — a rung's key, or `-N` rungs below each game's — or
    /// empty for the game's own, which every earlier file played.
    /// Provenance on the source: `tools/genes.py` records it when set and
    /// `--analyze` refuses to merge files that disagree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    rival_rung: String,
    /// ⭐ `--rival-pace` (2026-10-31): whether every faithful chair held its
    /// city horizon to the live field's curve. Recorded like `rival_rung`.
    #[serde(default, skip_serializing_if = "is_false")]
    rival_pace: bool,
    /// ⭐ `--seat-pace` (2026-11-01): whether every measured seat held its city
    /// horizon to the live seat's own curve. Recorded like `rival_rung`.
    #[serde(default, skip_serializing_if = "is_false")]
    seat_pace: bool,
    /// ⭐ `--rival-victory-pace` (2026-10-31): the percentage the rival chairs
    /// paid for the four space projects, or 0 for their ordinary cost, which
    /// every earlier file played. Recorded like `rival_rung`.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    rival_victory_pace: u32,
    /// ⭐ `--rival-late-science` (2026-10-31): the share of their Science the
    /// rival chairs kept from Online turn 100, in percent, or 0 for all of it,
    /// which every earlier file played. Recorded like `rival_rung`.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    rival_late_science: u32,
    /// ⭐ `--rival-live-yields` (2026-12-23): the rival chairs made the live
    /// AI's Production, Science and Culture a citizen
    /// (`GameOptions::ai_yield_curve`). Absent from every earlier file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    rival_live_yields: bool,
    /// ⭐ `--rival-space-floor` (2026-10-31): the techs a rival chair needed
    /// before a space project, or 0 for none, which every earlier file played.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    rival_space_floor: u32,
    /// ⭐ `--rival-war-pace` (2026-11-04): the odds multiplier, in percent, on
    /// the rival chairs' live-fitted declaration hazard, or 0 for no knob,
    /// which every earlier file played. See [`rival_war_pace`].
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    rival_war_pace: u32,
    /// ⭐ `--rival-walls` (2026-11-04): the share of a chair's cities, in
    /// percent, that may raise walls, or 0 for every city, which every earlier
    /// file played. See [`rival_war_pace::veto_walls`].
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    rival_walls: u32,
    /// ⭐ `--rival-host-tactics` (2026-11-12): the rival chairs' land fighters
    /// strike, pick targets and hold at the live host's fitted rates
    /// (`src/host_tactics.rs`). False — and absent — in every earlier file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    rival_host_tactics: bool,
    /// ⭐ `--rival-mod` (2026-12-17): the Civilization VI AI mod whose
    /// AI-only rules the rival chairs play under (`rival_mod_bundles`), or
    /// empty for none, which every earlier file played.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    rival_mod: String,
    /// ⭐ `--rival-lanes` (2026-12-22): the weights the rival chairs' lanes
    /// were drawn from ([`rival_lanes`]), or empty for the field's own draw,
    /// which every earlier file played.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    rival_lanes: String,
    /// ⭐ `--rival-statue` (2026-12-23): the share of games in which the rival
    /// chairs build the Statue of Liberty and the turns they start from
    /// ([`rival_statue`]), or empty for never, which every earlier file played.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    rival_statue: String,
    /// ⭐ `--rival-contests-diplomacy` (2026-12-23): the rival chairs contest the
    /// leader of the Diplomatic race as the live CIVVIS opponents do
    /// (`Game::contests_the_leader`). False, and absent, in every earlier file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    rival_contests_diplomacy: bool,
    /// ⭐ `--rival-apostle-attacks` (2026-12-24): the chances, in percent, a rival
    /// chair takes to attack a healthy and a hurt religious unit of our seat
    /// (`Game::rival_apostle_passes`). Absent, as in every earlier file, is all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rival_apostle_attacks: Option<(u8, u8)>,
    /// ⭐ `--rival-no-era-boosts` (2026-12-22): the rival chairs enter a new
    /// era without the free Eurekas and Inspirations of
    /// `DifficultySpec::ai_era_boosts`. False, and absent, in every earlier file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    rival_no_era_boosts: bool,
    /// ⭐ `--seat-civ` (2026-11-05): the civilization every measured seat
    /// plays, or empty for the shuffled draw, which every earlier file played.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    seat_civ: String,
    /// ⭐ The binary that played these games. Absent in files written before
    /// 2026-08-23, which `tools/genes.py` grandfathers as history and
    /// marks `pre-fingerprint` rather than accepting silently.
    #[serde(default)]
    build: Build,
    /// ⭐ What the batch was launched to play, declared before its first game.
    /// Absent in files written before 2026-08-23, where actual cannot be read
    /// against intended at all.
    #[serde(default)]
    batch: Batch,
}

fn foldover() -> String {
    "foldover".to_string()
}

/// ⭐ VERSIONED GENES. An improvement to a gene is a NEW gene, `<base>-<n>`
/// (`war-economy-2`), with its own flag, toggles and code path, screened
/// beside the original under the same rules. The original keeps its tag and
/// its history and is version one. Versions form a FAMILY: a seat plays at
/// most one of them — off, the original, or one improvement — so every
/// version is priced against the same "off" and, head to head, against the
/// version it claims to improve (operator, 2026-08-23).
///
/// Discovered from the tags, never listed: a tag `<base>-<n>` with `n ≥ 2`
/// whose `<base>` is itself a gene is that gene's version `n`. Returned as
/// header indices, one list per family, base first then ascending versions.
fn families_of(tags: &[String]) -> Vec<Vec<usize>> {
    let index_of = |tag: &str| tags.iter().position(|candidate| candidate == tag);
    let mut found: BTreeMap<usize, Vec<(u32, usize)>> = BTreeMap::new();
    for (i, tag) in tags.iter().enumerate() {
        let Some((base, version)) = tag.rsplit_once('-') else {
            continue;
        };
        let Ok(version) = version.parse::<u32>() else {
            continue;
        };
        if version < 2 {
            continue;
        }
        if let Some(base_index) = index_of(base) {
            found.entry(base_index).or_default().push((version, i));
        }
    }
    found
        .into_iter()
        .map(|(base_index, mut versions)| {
            versions.sort_unstable();
            std::iter::once(base_index)
                .chain(versions.into_iter().map(|(_, index)| index))
                .collect()
        })
        .collect()
}

impl Header {
    /// The families among this file's genes, as header indices.
    fn families(&self) -> Vec<Vec<usize>> {
        families_of(&self.genes)
    }

    /// Which header genes were screened, as a mask over the gene order.
    fn screened_mask(&self) -> Vec<bool> {
        self.genes
            .iter()
            .map(|gene| self.screened.contains(gene))
            .collect()
    }

    /// The on-probability each gene was drawn with, in header order. A legacy
    /// file without the field drew every screened gene at one half.
    fn on_probabilities(&self) -> Vec<f64> {
        if self.prior.len() == self.genes.len() {
            return self.prior.clone();
        }
        self.screened_mask()
            .into_iter()
            .map(|screened| if screened { 0.5 } else { 0.0 })
            .collect()
    }
}

fn number(args: &[String], flag: &str, default: i64) -> i64 {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn real(args: &[String], flag: &str, default: f64) -> f64 {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn text(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

fn present(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

/// ⚠ AN UNKNOWN FLAG IS REFUSED, NOT IGNORED. Every flag this screen reads
/// goes through `number`, `real`, `text` or `present` (or a direct match) by
/// its literal name, so a flag this build does not know used to be skipped
/// in silence and the run went ahead as a different screen. On 11-05 three
/// reads of `capital-keeps-its-defender-2` passed `--rival-war-pace 200
/// --rival-walls 55 --seat-civ Korea` to builds without #4429's harness:
/// two ran the uncalibrated field and every seat was a shuffled civ, and
/// their opposite-signed results were taken for noise.
///
/// The known set is every `"--…"` literal in this file's own source, so it
/// cannot drift from what the screen reads.
fn unknown_flags(args: &[String]) -> Vec<String> {
    const FILE: &str = include_str!("gene_screen.rs");
    // The tests name flags this screen does not read; only the screen's own
    // code counts.
    let source = FILE
        .split("\n#[cfg(test)]\nmod tests")
        .next()
        .unwrap_or(FILE);
    let known: std::collections::BTreeSet<&str> = source
        .match_indices("\"--")
        .filter_map(|(at, _)| {
            let rest = &source[at + 1..];
            let end = rest[2..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .map_or(rest.len(), |end| end + 2);
            (end > 2).then(|| &rest[..end])
        })
        .collect();
    args.iter()
        .filter(|arg| arg.starts_with("--") && !known.contains(arg.as_str()))
        .cloned()
        .collect()
}

/// ⭐ THE VERSION PICK (operator, 2026-08-24). A gene that is on plays its
/// TOP version — the head by tracked wins, `best_version` — 60% of the time
/// and one of its other versions — drawn uniformly among the rest — the
/// other 40%; a gene with one version plays that version. So the batch
/// mostly plays what ships, while every challenger is still priced against
/// off and against the best on every screen it sits in, and a challenger
/// that overtakes the head on the pooled record takes the 60% (and ships)
/// from the next `genes.py write` on. At two versions the head-to-head loses ~4% of its
/// precision against an equal split (error² ∝ 1/p_a + 1/p_b: 4.17/p against
/// 4/p). A family with no measured top version (see `best_version`) shares
/// equally instead.
const BEST_VERSION_SHARE: f64 = 0.6;

/// The share of a family's on-probability each drawable version takes:
/// `BEST_VERSION_SHARE` to the best, the remainder split evenly among the
/// rest; a lone version takes everything; with no best known, even shares.
fn version_shares(candidates: &[usize], best: Option<usize>) -> Vec<f64> {
    let count = candidates.len();
    match best {
        Some(best) if count > 1 => candidates
            .iter()
            .map(|&i| {
                if i == best {
                    BEST_VERSION_SHARE
                } else {
                    (1.0 - BEST_VERSION_SHARE) / (count - 1) as f64
                }
            })
            .collect(),
        _ => vec![1.0 / count as f64; count],
    }
}

/// ⭐ THE BEST VERSION of a family, among the given drawable members: the
/// priced version with the highest tracked wins (the ledger's pooled on−off
/// win difference), ties to the higher version — the family HEAD, which is
/// also what a pinned family ships (`tools/genes.py::family_head`; operator,
/// 2026-08-25: *"our highest performing version should be shown in the table
/// and should be the gene default"*). When no member is priced, the version
/// the ledger ships if any, else `None`, so an unmeasured family shares its
/// probability equally. The same reading ranks a screen's display.
fn best_version(genes: &[Gene], candidates: &[usize]) -> Option<usize> {
    candidates
        .iter()
        .copied()
        .filter(|&i| genes[i].tracked_wins.is_some())
        .max_by(|&a, &b| {
            genes[a]
                .tracked_wins
                .partial_cmp(&genes[b].tracked_wins)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        })
        .or_else(|| candidates.iter().copied().find(|&i| genes[i].default_on))
}

/// ⭐ THE CAP (operator, 2026-08-25): a family holds at most three versions
/// at a time. Before a fourth is added, the third-best by tracked wins leaves
/// the code (`python3 tools/genes.py versions --add <base>` names it). The
/// ledger tool refuses a larger family; the registry test below does too.
const MAX_VERSIONS: usize = 3;

/// The on-probability of every gene in header order: `p_default_on` for a
/// screened gene the deployment genome ships on, `p_on` for any other screened
/// gene, and 0 or 1 for a gene held at its default.
///
/// A FAMILY is drawn as one level — off, or exactly one of its versions — so
/// its members' probabilities here are MARGINALS: the family is on with the
/// probability its deployment state says (`p_default_on` if any version ships
/// on, else `p_on`), shared among the screened versions with the BEST version
/// taking `BEST_VERSION_SHARE` of it and the rest splitting the remainder
/// evenly (`version_shares`; operator, 2026-08-24: *"a 60% chance of using the
/// top version of the gene and a 40% chance of using a different gene
/// version (randomly pick among the rest)"* — the top version is the head by
/// tracked wins, see `best_version`). A version
/// held ON at its default forces its siblings off; a version held off simply
/// takes no share. The draw reads the family back off these marginals.
fn on_probabilities(
    genes: &[Gene],
    screened: &[bool],
    p_on: f64,
    p_default_on: f64,
    families: &[Vec<usize>],
) -> Vec<f64> {
    let mut probabilities: Vec<f64> = genes
        .iter()
        .zip(screened)
        .map(
            |(gene, &is_screened)| match (is_screened, gene.default_on) {
                (true, true) => p_default_on,
                (true, false) => p_on,
                (false, true) => 1.0,
                (false, false) => 0.0,
            },
        )
        .collect();
    for family in families {
        let candidates: Vec<usize> = family
            .iter()
            .copied()
            .filter(|&i| probabilities[i] > 0.0 && probabilities[i] < 1.0)
            .collect();
        let forced_on = family.iter().any(|&i| probabilities[i] >= 1.0);
        if forced_on {
            for &i in &candidates {
                probabilities[i] = 0.0;
            }
            continue;
        }
        if candidates.is_empty() {
            continue;
        }
        let family_p = candidates
            .iter()
            .map(|&i| probabilities[i])
            .fold(0.0, f64::max);
        let best = best_version(genes, &candidates);
        for (&i, share) in candidates.iter().zip(version_shares(&candidates, best)) {
            probabilities[i] = family_p * share;
        }
    }
    probabilities
}

/// Draw one seat's genome: gene `i` on with probability `probabilities[i]`,
/// seeded from the screen's start seed and the seat's position in the batch
/// (`game × players + seat`), so a run reproduces exactly and two runs on
/// disjoint seed windows draw disjoint genomes. Every seat of every game is
/// an independent draw — nothing is paired, mirrored or complemented.
///
/// A family is then drawn as ONE level over its drawable versions: on with
/// the family's probability (the sum of its members' marginals), and if on,
/// one version in proportion to the marginals — the best version takes
/// `BEST_VERSION_SHARE`, the rest split the remainder — never two versions on
/// one seat.
fn draw_genome(
    start_seed: u64,
    game: usize,
    players: usize,
    seat: usize,
    probabilities: &[f64],
    families: &[Vec<usize>],
) -> Vec<bool> {
    let mut rng = Rng::new(
        start_seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((game * players + seat) as u64)
            .wrapping_add(0x5EED_6E4E),
    );
    let mut genome: Vec<bool> = probabilities
        .iter()
        .map(|&p| {
            if p >= 1.0 {
                true
            } else if p <= 0.0 {
                false
            } else {
                rng.chance(p)
            }
        })
        .collect();
    for family in families {
        let candidates: Vec<usize> = family
            .iter()
            .copied()
            .filter(|&i| probabilities[i] > 0.0 && probabilities[i] < 1.0)
            .collect();
        if candidates.is_empty() {
            continue;
        }
        for &i in &candidates {
            genome[i] = false;
        }
        let family_p: f64 = candidates.iter().map(|&i| probabilities[i]).sum();
        if rng.chance(family_p.min(1.0)) {
            let mut roll = rng.f64() * family_p;
            let mut pick = candidates[candidates.len() - 1];
            for &i in &candidates {
                if roll < probabilities[i] {
                    pick = i;
                    break;
                }
                roll -= probabilities[i];
            }
            genome[pick] = true;
        }
    }
    genome
}

fn genome_string(genome: &[bool]) -> String {
    genome
        .iter()
        .map(|&on| if on { '1' } else { '0' })
        .collect()
}

/// Build a seat: production plus the whole repair universe, then every gene
/// set to the genome bit. The genome string carries every gene, held ones
/// included, so a seat's row says exactly what it played.
fn seat_with_genome(genes: &[Gene], genome: &[bool]) -> AdvancedAi {
    seat_from_bits(genes, genome, true)
}

/// Fixed faithful rivals ignore the measured arm's restore order just as
/// they ignore its defaults.
fn seat_from_bits(genes: &[Gene], genome: &[bool], live_order: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    // The universe, not the deployment genome: every gene is set explicitly
    // below, and `after_setup_on` describes the universe.
    ai.enable_engine_repairs_universe();
    let mut restores = Vec::new();
    for (gene, &on) in genes.iter().zip(genome) {
        if on != gene.after_setup_on {
            (gene.flip)(&mut ai);
        }
        if let Some(order) = gene.restore_order {
            if live_order && on {
                restores.push((order, gene.tag));
            }
        }
    }
    restores.sort_unstable();
    for (_, tag) in restores {
        if let Some(gene) = civvis::ai::gene(tag) {
            (gene.enable)(&mut ai);
        }
    }
    ai
}

struct Profile {
    target_mix: Vec<Option<VictoryTarget>>,
    players: usize,
    width: i32,
    height: i32,
    turns: u32,
    city_states: usize,
    speed: GameSpeed,
    map: MapScript,
    randomize_civs: bool,
    victories: civvis::game::VictoryConditions,
    /// ⭐ THE CONTESTED FIELD. One major seat is pinned to each lane named
    /// here; the rest draw genomes and are the seats the screen measures.
    /// Empty is the standard fieldless screen.
    field: Vec<VictoryTarget>,
    /// `Game::native_competitions`.
    native_competitions: bool,
    /// `--turn-structure simultaneous`: the planning threads each game fans
    /// its seats across (`--planners`), `None` for the sequential screen.
    simultaneous: Option<usize>,
    /// Genes switched on for a field seat over the deployment genome
    /// (`CONTESTED_FIELD_GENES`). Never applied to a measured seat.
    field_genes: Vec<String>,
    /// ⭐ The rotating victory mask, `None` for the plain batch-level set.
    victory_mask: Option<VictoryMask>,
    /// The majors' rung when every game plays one.
    difficulty: String,
    /// ⭐ The majors' rung rotation, `None` when every game plays `difficulty`.
    difficulty_rotate: Option<DifficultyRotation>,
    /// ⭐ Whether one major seat per game plays a fixed rival ([`RIVAL_KINDS`]).
    rivals: bool,
    /// ⭐ `--rivals firaxis-faithful`: every rival chair is [`FAITHFUL_KIND`]
    /// instead of the rotating mix. Only meaningful with `rivals`.
    faithful: bool,
    /// ⭐ `--rivals oldguard`: every rival chair is [`OLDGUARD_KIND`]
    /// (`AdvancedAi::legacy()`). Only meaningful with `rivals`.
    oldguard: bool,
    /// ⭐ `--trace`: write every major's [`TraceSample`]s at [`TRACE_TURNS`]
    /// onto its row. Off by default, so a row is byte for byte what it was.
    trace: bool,
    /// ⭐ `--rival-rung`: the rung whose yield bonus the rival chairs play.
    /// `None` is the game's own rung.
    rival_rung: Option<RivalRung>,
    /// ⭐ `--rival-pace`: every faithful chair's city horizon follows the live
    /// field's curve ([`rival_pace_extra`]).
    rival_pace: bool,
    /// ⭐ `--seat-pace`: every measured seat's city horizon follows the live
    /// seat's own curve (`rival_pace::LIVE_SEAT_CITY_PACE`).
    seat_pace: bool,
    /// ⭐ `--rival-victory-pace`: the space-project cost the rival chairs pay,
    /// in percent (`GameOptions::ai_space_project_cost_pct`). `None` is 100.
    rival_victory_pace: Option<u32>,
    /// ⭐ `--rival-late-science`: the share of their Science the rival chairs
    /// keep from Online turn 100 (`GameOptions::ai_late_science_pct`).
    rival_late_science: Option<u32>,
    /// ⭐ `--rival-live-yields`: the rival chairs make the live AI's yields a
    /// citizen (`GameOptions::ai_yield_curve`).
    rival_live_yields: bool,
    /// ⭐ `--rival-space-floor`: the techs a rival chair needs before a space
    /// project (`GameOptions::ai_space_tech_floor`).
    rival_space_floor: Option<u32>,
    /// ⭐ `--rival-war-pace`: the rival chairs' declaration odds on the
    /// measured seats, in percent of the live-fitted hazard
    /// ([`rival_war_pace`]). `None` is no knob.
    rival_war_pace: Option<u32>,
    /// ⭐ `--rival-walls`: the share of a chair's cities that may raise walls
    /// ([`rival_war_pace::veto_walls`]). `None` is no knob.
    rival_walls: Option<u32>,
    /// ⭐ `--rival-host-tactics`: the rival chairs' land fighters near a
    /// measured seat strike, pick targets and hold at the live host's fitted
    /// rates (`civvis::host_tactics`). Off: no seat is wrapped.
    rival_host_tactics: bool,
    /// ⭐ `--rival-mod`: the AI mod whose AI-only rules every rival chair
    /// plays under (`rival_mod_bundles`). `None`: Civilization VI's own.
    rival_mod: Option<String>,
    /// ⭐ `--rival-lanes`: the weights each rival chair's lane is drawn from
    /// ([`rival_lanes`]). `None` is the field's own draw.
    rival_lanes: Option<rival_lanes::RivalLanes>,
    /// ⭐ `--rival-statue`: how often, and from which turns, the chairs may
    /// build the Statue of Liberty ([`rival_statue`]). `None` is never.
    rival_statue: Option<rival_statue::RivalStatue>,
    /// ⭐ `--rival-contests-diplomacy`: see the header field.
    rival_contests_diplomacy: bool,
    /// ⭐ `--rival-apostle-attacks`: see the header field.
    rival_apostle_attacks: Option<(u8, u8)>,
    /// ⭐ `--rival-no-era-boosts`: no free boosts for the chairs at a new era
    /// ([`without_era_boosts`]).
    rival_no_era_boosts: bool,
    /// ⭐ `--chair-tactics-census`: read how the chairs fight (the same table
    /// as `tools/fit_host_enemy.py rates`) onto each measured row, without
    /// changing anything they do.
    chair_tactics_census: bool,
    /// ⭐ `--seat-civ`: the civilization every measured seat plays
    /// ([`seated_civs`]). `None` keeps the shuffled draw.
    seat_civ: Option<String>,
    /// ⭐ Rival chairs per game ([`rival_offset`]); one is the 2026-08-25 mix.
    rival_chairs: usize,
    /// ⭐ `--handicap rivals`: every measured seat is exempt from the rung's
    /// handicap (`GameOptions::handicap_exempt`) and only the rival chairs
    /// play with it.
    handicap_rivals: bool,
    /// ⭐ `--journal SEED[,SEED]`: the seeds whose measured seats, and the
    /// seat `--live-genome` pins, record their reasoning journal (`think!`:
    /// strategy, military, diplomacy, research and city decisions), written
    /// to `<out>.journal.<seed>.txt`.
    /// Empty records nothing, and recording changes no decision.
    journal_seeds: BTreeSet<u64>,
    /// The `--out` path the journal files are named after.
    journal_base: String,
}

/// ⭐ WHICH MAJOR SEATS THE FIELD PINS, AND TO WHAT — one entry per major
/// seat, in seat order, `None` for a seat that draws a genome and is measured.
///
/// ⚠ The pinned positions ROTATE with the game index. Seat position is not
/// neutral on this board — the note on `--stock-civs` records seats 0 and 2
/// winning twice as often as seat 3 *whoever sat there* — so pinning a fixed
/// position would confound the field with the seat and hand every measured
/// gene the leftovers of one particular chair. Rotating gives every position
/// an equal share of both roles across the batch.
fn pinned_seats(
    players: usize,
    game: usize,
    field: &[VictoryTarget],
) -> Vec<Option<VictoryTarget>> {
    let mut pinned = vec![None; players];
    if players == 0 {
        return pinned;
    }
    for (offset, &target) in field.iter().enumerate() {
        pinned[(game + offset) % players] = Some(target);
    }
    pinned
}

/// A field seat: the deployment genome plus `lane_genes`, pinned to one victory
/// lane.
///
/// Not a drawn genome and not the repair universe. It starts from
/// `AdvancedAi::new()` — exactly the genome the ledger ships, the rival the
/// agent actually meets — and is held CONSTANT across the batch, so it
/// contributes no variance of its own to any gene's contrast. `retarget` is the
/// same call the rollout planner and the retired `live_target_<lane>` arms
/// used, so the pursuit is the controller's real victory-lane behaviour rather
/// than a label: `victory_focus` resolves to the assigned lane, and the ballot,
/// the Great Person race, the policy deck, the culture spending pass and the
/// space race all read it. `lane_genes` is empty by default — the deployment
/// genome is the whole of a pursuer — and `--contested-field-genes lanes`
/// switches on the seven lane opt-ins instead; see `CONTESTED_FIELD_GENES` for
/// the 62 games that chose between them.
fn field_seat(target: VictoryTarget, lane_genes: &[String]) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    for gene in civvis::ai::screenable_genes() {
        if lane_genes.iter().any(|tag| tag == gene.tag) {
            (gene.enable)(&mut ai);
        }
    }
    ai.retarget(target);
    ai
}

/// Play one game in which every DRAWN major seat carries its own genome, and
/// report one row per drawn major. Minor and barbarian seats stay stock.
///
/// Fieldless — the standard screen — every major is drawn, so the opposition
/// is the other drawn majors: effects are averaged over random opposing
/// genomes rather than measured against a fixed production field, which is
/// the point: a flag that only pays against untreated opponents is a flag the
/// mixed ecosystem does not have.
///
/// ⭐ With a CONTESTED FIELD, `profile.field.len()` of the majors are instead
/// pinned pursuers ([`field_seat`]) and are NOT measured: no row is written
/// for them. They are the threat, not the observation. Their score still
/// counts in every measured seat's `score_share`, and their Diplomatic
/// Victory Points and tourists are what `rival_dvp` / `rival_tourists`
/// report, so a measured row can say how close the pursuer came.
/// `--journal`: append every thought after `cursor` on the strategy, war and
/// diplomacy topics, at Decision depth or above, as `t<turn> p<player>
/// <topic> <headline> | <detail>`. Returns the cursor to ask with next.
/// Record, per seat, the turn it founded (or took) its second and its third
/// city. `counts` are the seats' cities at the START of game turn `turn`, as
/// `run_game_observed` reads them, so a count first reached now was reached
/// during the turn before. Each turn is kept once, the first time.
/// The most Production one of `seat`'s cities holds in a Statue of Liberty,
/// paused or building.
fn statue_progress(game: &Game, seat: usize) -> f64 {
    game.player_city_ids(seat)
        .into_iter()
        .filter_map(|cid| game.cities.get(&cid))
        .map(|city| {
            let saved: f64 = city
                .production_progress
                .iter()
                .filter(|(key, _)| key.starts_with("wonder:statue_of_liberty:"))
                .map(|(_, progress)| *progress)
                .sum();
            let building = city.queue.first().is_some_and(|item| {
                matches!(item, civvis::game::Item::Wonder { wonder, .. } if wonder.as_str() == "statue_of_liberty")
            });
            saved + if building { city.production } else { 0.0 }
        })
        .fold(0.0, f64::max)
}

/// One seat's road to the Statue of Liberty: the first turn of each step
/// (Civil Engineering, a Harbor, Production in the Statue, the finished
/// Statue; see `Row::statue_civic_turn`), and the turns and Production its
/// building city put in.
#[derive(Clone, Copy, Default)]
struct StatueRoad {
    marks: [Option<u32>; 4],
    building_turns: u32,
    building_production: f64,
}

/// Record, per seat, the first turn of each step on its road to the Statue,
/// and every turn one of its cities has the Statue at the head of its queue.
fn note_statue_marks(roads: &mut [StatueRoad], game: &Game, seats: &[usize]) {
    for &seat in seats {
        let Some(road) = roads.get_mut(seat) else {
            continue;
        };
        if let Some(city) = game.player_city_ids(seat).into_iter().find(|cid| {
            game.cities.get(cid).is_some_and(|city| {
                city.queue.first().is_some_and(|item| {
                    matches!(item, civvis::game::Item::Wonder { wonder, .. } if wonder.as_str() == "statue_of_liberty")
                })
            })
        }) {
            road.building_turns += 1;
            road.building_production += game.city_yields(city).production;
        }
        let mark = &mut road.marks;
        if mark.iter().all(Option::is_some) {
            continue;
        }
        let cities: Vec<_> = game
            .player_city_ids(seat)
            .into_iter()
            .filter_map(|cid| game.cities.get(&cid))
            .collect();
        let reached = [
            game.players[seat]
                .civics
                .contains(&civvis::name!("civil_engineering")),
            cities
                .iter()
                .any(|city| game.city_has_district_family(city, civvis::name!("harbor"))),
            statue_progress(game, seat) > 0.0,
            cities.iter().any(|city| {
                city.wonders
                    .keys()
                    .any(|wonder| wonder.as_str() == "statue_of_liberty")
            }),
        ];
        for (slot, now) in mark.iter_mut().zip(reached) {
            if slot.is_none() && now {
                *slot = Some(game.turn);
            }
        }
    }
}

/// One Aid Request of a game, as the measured seat saw it; see
/// `Row::aid_requests`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct AidRequest {
    /// The turn it was first seen running, and the turn it ends.
    opened: u32,
    ends: u32,
    /// The player it helps, who cannot score.
    target: Option<usize>,
    /// This seat's score and the best other major's at the last reading.
    ours: f64,
    best_rival: f64,
}

/// Follow the Aid Request that is running, for one seat: a new entry the turn
/// it opens, and its scores every turn after.
fn note_aid_request(requests: &mut Vec<AidRequest>, game: &Game, seat: usize) {
    let Some(running) = game
        .competition
        .as_ref()
        .filter(|running| running.target.is_some())
    else {
        return;
    };
    if requests.last().is_none_or(|last| last.ends != running.ends) {
        requests.push(AidRequest {
            opened: game.turn,
            ends: running.ends,
            target: running.target,
            ..AidRequest::default()
        });
    }
    let request = requests.last_mut().expect("just pushed");
    request.ours = running.scores.get(&seat).copied().unwrap_or(0.0);
    request.best_rival = running
        .scores
        .iter()
        .filter(|(pid, _)| **pid != seat)
        .map(|(_, score)| *score)
        .fold(0.0, f64::max);
}

fn note_city_milestones(
    milestones: &mut [[Option<u32>; 2]],
    counts: impl Iterator<Item = usize>,
    turn: u32,
) {
    for (marks, count) in milestones.iter_mut().zip(counts) {
        for (mark, needed) in marks.iter_mut().zip([2, 3]) {
            if mark.is_none() && count >= needed {
                *mark = Some(turn.saturating_sub(1));
            }
        }
    }
}

fn drain_journal(journal: &Journal, cursor: u64, lines: &mut Vec<String>) -> u64 {
    let delta = journal.since(cursor);
    for thought in delta.thoughts {
        if !matches!(
            thought.topic,
            Topic::Strategy | Topic::Military | Topic::Diplomacy | Topic::Research | Topic::Cities
        ) || thought.level > Level::Decision
        {
            continue;
        }
        let detail = if thought.detail.is_empty() {
            String::new()
        } else {
            format!(" | {}", thought.detail)
        };
        lines.push(format!(
            "t{} p{} {:?} {}{detail}",
            thought.turn, thought.player, thought.topic, thought.headline
        ));
    }
    delta.cursor
}

/// ⭐ `--seat-civ`: the lobby's civilization list for this game. The measured
/// seat rotates with the game index, so the list names every seat up to and
/// including it: the measured seats play `seat_civ`, the seats before them
/// draw distinct Civilization VI civilizations from a seed-keyed shuffle, and
/// the engine fills the rest as before. Empty (the shuffled draw) without the
/// flag, so every earlier batch seats exactly as it did.
fn seated_civs(profile: &Profile, game: usize, seed: u64) -> Vec<String> {
    let Some(seat_civ) = &profile.seat_civ else {
        return Vec::new();
    };
    let measured: Vec<usize> = (0..profile.players)
        .filter(|&index| {
            !profile.rivals
                || rival_offset(profile.players, game, profile.rival_chairs, index).is_none()
        })
        .collect();
    let Some(&last) = measured.iter().max() else {
        return Vec::new();
    };
    let mut pool: Vec<String> = civvis::leader_roster::all()
        .iter()
        .filter(|record| {
            record.available
                && record.civ != *seat_civ
                && civvis::leader_roster::uses_civ6_mechanics(&record.civ)
        })
        .map(|record| record.civ.clone())
        .collect();
    pool.sort();
    pool.dedup();
    let mut rng = Rng::new(seed ^ 0x5345_4154_4349_5600);
    for i in (1..pool.len()).rev() {
        pool.swap(i, rng.below(i + 1));
    }
    let mut others = pool.into_iter();
    (0..=last)
        .map(|index| {
            if measured.contains(&index) {
                seat_civ.clone()
            } else {
                others.next().unwrap_or_default()
            }
        })
        .collect()
}

fn play_game(
    profile: &Profile,
    genes: &[Gene],
    game: usize,
    seed: u64,
    genomes: &[Vec<bool>],
) -> Vec<Row> {
    play_game_with_target(profile, genes, game, seed, genomes, None)
}

fn play_game_with_target(
    profile: &Profile,
    genes: &[Gene],
    game: usize,
    seed: u64,
    genomes: &[Vec<bool>],
    change: Option<&replay::Target>,
) -> Vec<Row> {
    let started = Instant::now();
    let cpu_started = thread_cpu_seconds();
    let request = |index| replay::target_for(seed, index, &profile.target_mix, change);
    // ⭐ THE MASK IS PER GAME, FROM THE SEED: the batch-level set minus the
    // lanes this game's mask closes, score always on.
    let closed: Vec<String> = profile
        .victory_mask
        .as_ref()
        .map(|mask| {
            mask.closed(seed, profile.victories)
                .into_iter()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let victories = profile
        .victory_mask
        .as_ref()
        .map_or(profile.victories, |mask| {
            mask.apply(seed, profile.victories)
        });
    // ⭐ THE MAJORS' RUNG, per game from the seed under a rotation. The
    // barbarian seat keeps its own tournament rung, independent of the majors.
    let difficulty = profile
        .difficulty_rotate
        .as_ref()
        .map_or(profile.difficulty.as_str(), |rotation| rotation.rung(seed))
        .to_string();
    // ⭐ THE RIVAL CHAIRS: `rival_chairs` majors play a fixed opponent of a
    // kind drawn from the seed, in chairs that rotate with the game index.
    // Major `index` is rival chair `offset`, or measured when `None`.
    let rival_chair = |index: usize| {
        profile
            .rivals
            .then(|| rival_offset(profile.players, game, profile.rival_chairs, index))
            .flatten()
    };
    // ⭐ `--handicap rivals`: the majors are pids `0..players`, and every one
    // that is not a rival chair plays the rung without its handicap. Set
    // through the options, because the bonus start units are placed at setup.
    let handicap_exempt: BTreeSet<usize> = if profile.handicap_rivals {
        (0..profile.players)
            .filter(|&index| rival_chair(index).is_none())
            .collect()
    } else {
        BTreeSet::new()
    };
    // ⭐ `--rival-rung`: the rival chairs' yield bonus on its own rung, resolved
    // against this game's rung so a rotation keeps the gap on every rung.
    let ai_yield_rung = profile.rival_rung.as_ref().map(|rung| {
        let rules = civvis::rules::Rules::shared();
        rung.resolve(&difficulty, &difficulty_ladder(&rules))
    });
    let mut world = Game::new_with(tournament_options(GameOptions {
        speed: profile.speed.id().to_string(),
        map_script: profile.map,
        randomize_civs: profile.randomize_civs,
        civs: seated_civs(profile, game, seed),
        victory_conditions: victories,
        difficulty: difficulty.clone(),
        handicap_exempt,
        ai_yield_rung,
        ai_space_project_cost_pct: profile.rival_victory_pace,
        ai_late_science_pct: profile.rival_late_science,
        ai_yield_curve: profile.rival_live_yields.then(Default::default),
        ai_space_tech_floor: profile.rival_space_floor,
        ai_leaves_the_statue: rivals_leave_the_statue(profile.faithful, profile.oldguard),
        ai_statue_opens: profile.rival_statue.as_ref().and_then(|s| s.opens(seed)),
        ai_contests_diplomacy: profile.rival_contests_diplomacy,
        ai_theological_attack_pct: profile.rival_apostle_attacks,
        ..GameOptions::new(
            profile.players,
            profile.width,
            profile.height,
            seed,
            profile.turns,
            profile.city_states,
        )
    }));
    // ⚠ Set on the world rather than through `GameOptions`, which has no such
    // field: `civvis simulate --native-competitions` reaches it exactly the
    // same way. Nothing in the engine changes for this — the flag has shipped
    // since the competitions landed, off by default and waiting for an
    // instrument that could price it.
    world.native_competitions = profile.native_competitions;
    // ⭐ The live host's World Congress join (`Game::congress_host_joiners`):
    // live, our seat's ballots are moved onto the side the rivals' cast votes
    // carry (`CivvisWcJoinCast`, `DvJoinCast`). See `host_joiners`.
    world.congress_host_joiners =
        host_joiners(profile.players, |index| rival_chair(index).is_some());
    // Test scaffolding: see `test_setup`. Nothing outside tests.
    test_setup(&mut world);
    // ⭐ `--rival-mod`: the chairs carry the mod's AI-only rules as runtime
    // player attachments, which the engine's consumers already sum.
    let rival_bundles = profile.rival_mod.as_deref().and_then(rival_mod_bundles);
    for &bundle in rival_bundles.unwrap_or(&[]) {
        for index in (0..profile.players).filter(|&index| rival_chair(index).is_some()) {
            world
                .attach_modifier_to_player(index, bundle)
                .unwrap_or_else(|why| panic!("--rival-mod: {why}"));
        }
    }
    let rhai_moods = profile.rival_mod.as_deref() == Some(RHAI_MOODS);
    let rhai_live = rhai_moods || profile.rival_mod.as_deref() == Some(RHAI_LIVE);
    if rhai_live {
        // The measured seats are off the handicap, so the rung's bonus is the
        // chairs' alone.
        let rules = std::sync::Arc::make_mut(&mut world.rules);
        if let Some(rung) = rules.difficulties.get_mut(difficulty.as_str()) {
            rung.ai_combat_strength += RHAI_LIVE_EDGE;
        }
    }
    if profile.rival_no_era_boosts {
        without_era_boosts(&mut world, &difficulty);
    }
    let pinned = pinned_seats(profile.players, game, &profile.field);
    let kind = batch_rival_mode_kind(profile.faithful, profile.oldguard, seed);
    let mut majors = Vec::new();
    let mut host_only_off: Vec<Vec<String>> = vec![Vec::new(); world.players.len()];
    let mut ais: Vec<AdvancedAi> = (0..world.players.len())
        .map(|pid| {
            if world.players[pid].is_minor || world.players[pid].is_barbarian {
                AdvancedAi::new()
            } else {
                let index = majors.len();
                majors.push(pid);
                match (pinned.get(index).copied().flatten(), rival_chair(index)) {
                    (Some(target), _) => field_seat(target, &profile.field_genes),
                    // ⭐ A faithful chair is built from the registry alone:
                    // `genomes[index]` — the arm's draw — never reaches it.
                    (None, Some(offset)) => {
                        let mut ai = if rhai_live && profile.faithful {
                            let genome = rhai_live_genome(genes);
                            rival_seat_on(genes, &genome, seed, offset, profile.rival_pace)
                        } else if profile.faithful {
                            faithful_rival_seat(genes, seed, offset, profile.rival_pace)
                        } else {
                            rival_seat(kind, rival_lane_seed(seed, offset), genes, &genomes[index])
                        };
                        if let Some(lanes) = &profile.rival_lanes {
                            lanes.assign(&mut ai, seed, offset);
                        }
                        if oldguard_settles_like_deity(kind, &difficulty) {
                            ai.enable_rapid_city_expansion_2();
                        }
                        // A mod's purchase discounts only change what a chair
                        // buys if it tests its reserve against the quoted
                        // price rather than the list price.
                        if rival_bundles.is_some() {
                            ai.enable_gold_unit_buys_read_the_host_quote();
                        }
                        ai
                    }
                    (None, None) => {
                        let mut ai = seat_with_genome(genes, &genomes[index]);
                        if let Some(&keep) = HOST_ONLY_KEEP.get() {
                            host_only_off[pid] = withhold_host_only(keep, seed, index, &mut ai);
                        }
                        if profile.seat_pace {
                            ai.set_seat_city_pace();
                        }
                        if let Some(target) = request(index) {
                            ai.retarget(target);
                        }
                        ai
                    }
                }
            }
        })
        .collect();
    // A target guides this player's strategy. Every major still takes
    // part in the regular World Congress, including field and rival seats.
    for &pid in &majors {
        ais[pid].enable_tournament_ballots();
    }
    // ⭐ `--no-kept-yields` / `--audit-kept-yields`: see `VIEW_YIELDS`.
    if let Some(&mode) = VIEW_YIELDS.get() {
        for ai in &mut ais {
            ai.set_view_yields(mode);
        }
    }
    // ⭐ `--journal`: one shared log for this game's measured seats and the
    // seat `--live-genome` pins (every seat but a rival chair), drained every
    // turn so the ring (`reasoning::RING_CAPACITY`) never drops a turn.
    let journal = profile
        .journal_seeds
        .contains(&seed)
        .then(Journal::recording);
    if let Some(journal) = &journal {
        for (index, &pid) in majors.iter().enumerate() {
            if rival_chair(index).is_none() {
                ais[pid].attach_journal(journal.handle());
            }
        }
    }
    let mut journal_cursor = 0;
    let mut journal_lines: Vec<String> = Vec::new();
    // ⭐ THE SCIENCE-PACE READ: every seat's tech count at the start of the
    // turn equivalent to Standard turn `SCIENCE_PACE_STANDARD_TURN` on this
    // batch's clock. A game that ends before it leaves this `None`, and the
    // row then carries the final count, which is what the seat knew then.
    let pace_turn = world.standard_duration(SCIENCE_PACE_STANDARD_TURN);
    let mut techs_at_pace: Option<Vec<usize>> = None;
    let mut cities_at_pace: Option<Vec<usize>> = None;
    let mut built_at_pace: Option<Vec<(usize, f64)>> = None;
    // The opening band, read the same way at its own mark. See
    // `OPENING_BAND_STANDARD_TURN`.
    let band_turn = world.standard_duration(OPENING_BAND_STANDARD_TURN);
    let mut cities_at_band: Option<Vec<usize>> = None;
    // The same two readings at the RAW turns the live ladder uses, for the
    // fidelity ledger. See `LIVE_BAND_GAME_TURN`.
    let mut cities_at_live_band: Option<Vec<usize>> = None;
    let mut techs_at_live_pace: Option<Vec<usize>> = None;
    // The turns each seat founded its second and third city. See
    // `note_city_milestones`.
    let mut city_milestones: Vec<[Option<u32>; 2]> = vec![[None; 2]; world.players.len()];
    let mut religion_marks: Vec<[Option<u32>; 3]> = vec![[None; 3]; world.players.len()];
    // Every major's road to the Statue, the pinned live seat's included. See
    // `note_statue_marks`.
    let mut statue_marks: Vec<StatueRoad> = vec![StatueRoad::default(); world.players.len()];
    // Each seat's `AidRequest`s; see `note_aid_request`.
    let mut aid_requests: Vec<Vec<AidRequest>> = vec![Vec::new(); world.players.len()];
    let mut trajectories = vec![Vec::new(); world.players.len()];
    let mut traces: Vec<Vec<TraceSample>> = vec![Vec::new(); world.players.len()];
    // ⭐ The edge ledger's marks (`edge_ledger::MARKS`), on this game's clock.
    let mut edge_due = edge_ledger::due_marks(world.game_speed);
    let mut edge_marks: Vec<Vec<edge_ledger::EdgeMark>> = vec![Vec::new(); world.players.len()];
    let mut project_turns: Vec<BTreeMap<String, u32>> = vec![BTreeMap::new(); world.players.len()];
    // ⭐ `--trace` / `--rival-war-pace`: the live ladder's war census for each
    // measured seat — the turns it entered a war with another major, and its
    // cities lost and taken at raw turn 100.
    let war_census =
        profile.trace || profile.rival_war_pace.is_some() || profile.rival_walls.is_some();
    let mut war_starts: Vec<Vec<u32>> = vec![Vec::new(); world.players.len()];
    let mut at_war_with: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); world.players.len()];
    let mut marks_100: Option<Vec<(usize, usize)>> = None;
    // ⭐ `--rival-war-pace`: the rival chairs roll the live declaration
    // hazard ahead of their turns. Without the flag nothing is wrapped and the
    // loop below plays the bare seats, byte for byte as before.
    let measured: Vec<usize> = majors
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            pinned.get(*index).copied().flatten().is_none() && rival_chair(*index).is_none()
        })
        .map(|(_, &pid)| pid)
        .collect();
    let chairs: BTreeSet<usize> = majors
        .iter()
        .enumerate()
        .filter(|(index, _)| rival_chair(*index).is_some())
        .map(|(_, &pid)| pid)
        .collect();
    let mut mood_census = rival_moods::Census::with_opinions(rhai_moods.then_some(seed));
    let mut observe = |g: &Game| {
        test_observe(g);
        if profile.rival_mod.is_some() {
            for &seat in &measured {
                mood_census.note(g, seat, chairs.iter().copied());
            }
        }
        if war_census {
            for &seat in &measured {
                for &other in &majors {
                    let war = other != seat && g.is_at_war(seat, other);
                    if war && at_war_with[seat].insert(other) {
                        war_starts[seat].push(g.turn);
                    } else if !war {
                        at_war_with[seat].remove(&other);
                    }
                }
            }
            if marks_100.is_none() && g.turn >= 100 {
                marks_100 = Some(
                    (0..g.players.len())
                        .map(|seat| {
                            let lost = g
                                .cities
                                .values()
                                .filter(|city| city.original_owner == seat && city.owner != seat)
                                .count();
                            let taken = g.players[seat]
                                .counters
                                .get("captures")
                                .copied()
                                .unwrap_or(0)
                                .max(0) as usize;
                            (lost, taken)
                        })
                        .collect(),
                );
            }
        }
        if let Some(journal) = &journal {
            journal_cursor = drain_journal(journal, journal_cursor, &mut journal_lines);
        }
        if profile.trace {
            for &pid in &majors {
                for project in &g.players[pid].science_projects {
                    project_turns[pid]
                        .entry(project.to_string())
                        .or_insert(g.turn);
                }
            }
        }
        if g.turn.is_multiple_of(25) {
            for &pid in &majors {
                trajectories[pid].push(civvis::ai::player::PaceSample::observe(g, pid));
            }
        }
        if profile.trace && TRACE_TURNS.contains(&g.turn) {
            for &pid in &majors {
                traces[pid].push(TraceSample::observe(g, pid));
            }
        }
        while let Some(&(mark, turn)) = edge_due.first() {
            if g.turn < turn {
                break;
            }
            edge_due.remove(0);
            for (pid, sample) in edge_ledger::observe(g, &majors, mark) {
                edge_marks[pid].push(sample);
            }
        }
        if techs_at_pace.is_none() && g.turn >= pace_turn {
            techs_at_pace = Some(g.players.iter().map(|p| p.techs.len()).collect());
            built_at_pace = Some(
                g.players
                    .iter()
                    .map(|p| unit_ledger::built(g, p.id))
                    .collect(),
            );
            cities_at_pace = Some(
                g.players
                    .iter()
                    .map(|p| g.player_city_ids(p.id).len())
                    .collect(),
            );
        }
        if cities_at_band.is_none() && g.turn >= band_turn {
            cities_at_band = Some(
                g.players
                    .iter()
                    .map(|p| g.player_city_ids(p.id).len())
                    .collect(),
            );
        }
        if cities_at_live_band.is_none() && g.turn >= LIVE_BAND_GAME_TURN {
            cities_at_live_band = Some(
                g.players
                    .iter()
                    .map(|p| g.player_city_ids(p.id).len())
                    .collect(),
            );
        }
        if techs_at_live_pace.is_none() && g.turn >= LIVE_PACE_GAME_TURN {
            techs_at_live_pace = Some(g.players.iter().map(|p| p.techs.len()).collect());
        }
        for (pid, marks) in religion_marks.iter_mut().enumerate() {
            let player = &g.players[pid];
            if marks[2].is_some() || player.is_minor || player.is_barbarian {
                continue;
            }
            let site = g.cities.values().any(|city| {
                city.owner == pid && g.city_has_district_family(city, civvis::name!("holy_site"))
            });
            let reached = [
                site,
                player.prophet_pending || player.religion.is_some(),
                player.religion.is_some(),
            ];
            for (mark, reached) in marks.iter_mut().zip(reached) {
                if reached && mark.is_none() {
                    *mark = Some(g.turn);
                }
            }
        }
        note_city_milestones(
            &mut city_milestones,
            g.players.iter().map(|p| g.player_city_ids(p.id).len()),
            g.turn,
        );
        note_statue_marks(&mut statue_marks, g, &majors);
        for &seat in &majors {
            note_aid_request(&mut aid_requests[seat], g, seat);
        }
    };
    let mut rival_war_turns: Vec<Vec<u32>> = vec![Vec::new(); world.players.len()];
    let mut rival_friend_census: Vec<Vec<[u32; 2]>> = vec![Vec::new(); world.players.len()];
    // ⭐ `--rival-host-tactics` / `--chair-tactics-census`: the chairs play
    // inside `HostTacticsSeat`, which reads their turns and, with the switch,
    // governs their soldiers near a measured seat. Without either flag
    // nothing is wrapped and the game is byte for byte what it was.
    let host_tactics =
        (profile.rival_host_tactics || profile.chair_tactics_census).then(|| HostTactics {
            seed,
            victims: measured.clone(),
            gate: profile.rival_host_tactics,
            rates: if rhai_live { RHAI_RATES } else { FIRAXIS_RATES },
        });
    let host_for = |pid: usize| host_tactics.clone().filter(|_| chairs.contains(&pid));
    let mut chair_tactics = TacticsCensus::default();
    if profile.rival_war_pace.is_some() || profile.rival_walls.is_some() {
        let pct = profile.rival_war_pace.unwrap_or(0);
        let mut paced: Vec<rival_war_pace::PacedSeat> = ais
            .drain(..)
            .enumerate()
            .map(|(pid, ai)| {
                let pace = chairs.contains(&pid).then(|| rival_war_pace::Pace {
                    pct,
                    walls_pct: profile.rival_walls,
                    seed,
                    targets: measured.clone(),
                    // The Deity opening rush (see `rival_war_pace`).
                    opening: difficulty == "deity",
                    // An oldguard chair declares for itself after it.
                    own_wars: profile.oldguard && difficulty == "deity",
                    live_army: rhai_live,
                    moods: rhai_moods,
                });
                rival_war_pace::PacedSeat::new(ai, pace)
            })
            .collect();
        if host_tactics.is_some() {
            let mut wrapped: Vec<HostTacticsSeat<rival_war_pace::PacedSeat>> = paced
                .into_iter()
                .enumerate()
                .map(|(pid, seat)| HostTacticsSeat::new(seat, host_for(pid)))
                .collect();
            run_game_observed(&mut world, &mut wrapped, &mut observe);
            for seat in &wrapped {
                chair_tactics.absorb(&seat.census);
            }
            paced = wrapped.into_iter().map(|seat| seat.inner).collect();
        } else {
            run_game_observed(&mut world, &mut paced, &mut observe);
        }
        for seat in &mut paced {
            for &(turn, _, target) in &seat.declared {
                rival_war_turns[target].push(turn);
            }
            for (&target, bands) in &seat.bond_census {
                let census = &mut rival_friend_census[target];
                census.resize(bands.len(), [0; 2]);
                for (cell, band) in census.iter_mut().zip(bands) {
                    cell[0] += band[0];
                    cell[1] += band[1];
                }
            }
        }
        ais = paced.into_iter().map(|seat| seat.ai).collect();
    } else if host_tactics.is_some() {
        let mut wrapped: Vec<HostTacticsSeat<AdvancedAi>> = ais
            .drain(..)
            .enumerate()
            .map(|(pid, ai)| HostTacticsSeat::new(ai, host_for(pid)))
            .collect();
        run_game_observed(&mut world, &mut wrapped, &mut observe);
        for seat in &wrapped {
            chair_tactics.absorb(&seat.census);
        }
        ais = wrapped.into_iter().map(|seat| seat.inner).collect();
    } else if let Some(planners) = profile.simultaneous {
        civvis::simultaneous::run_simultaneous_observed(
            &mut world,
            &mut ais,
            planners,
            &mut observe,
        );
    } else {
        run_game_observed(&mut world, &mut ais, &mut observe);
    }
    for ai in &ais {
        let seat = ai.view_yields();
        VIEW_YIELD_READS[0].fetch_add(seat.reused, std::sync::atomic::Ordering::Relaxed);
        VIEW_YIELD_READS[1].fetch_add(seat.derived, std::sync::atomic::Ordering::Relaxed);
    }
    test_observe(&world);
    if let Some(journal) = &journal {
        drain_journal(journal, journal_cursor, &mut journal_lines);
        let path = format!("{}.journal.{seed}.txt", profile.journal_base);
        if let Err(error) = std::fs::write(&path, journal_lines.join("\n") + "\n") {
            eprintln!("cannot write {path}: {error}");
        }
    }
    let secs = started.elapsed().as_secs_f64();
    let cpu_secs = cpu_started
        .zip(thread_cpu_seconds())
        .map(|(from, to)| to - from);
    majors
        .iter()
        .enumerate()
        .filter(|(index, _)| pinned.get(*index).copied().flatten().is_none())
        .map(|(index, &seat)| {
            let this_rival = rival_chair(index);
            let mut row = row_for_seat(
                &world,
                game,
                seed,
                seat,
                match (this_rival, kind) {
                    // Only a random rival has a genome in header order.
                    (Some(_), "random") | (None, _) => genome_string(&genomes[index]),
                    (Some(_), _) => String::new(),
                },
                secs,
            );
            row.cpu_secs = cpu_secs;
            row.victories_off = closed.clone();
            row.trajectory = trajectories[seat].clone();
            row.host_only_off = std::mem::take(&mut host_only_off[seat]);
            row.trace = std::mem::take(&mut traces[seat]);
            row.edge_marks = std::mem::take(&mut edge_marks[seat]);
            row.project_turns = std::mem::take(&mut project_turns[seat]);
            row.rival_war_turns = std::mem::take(&mut rival_war_turns[seat]);
            row.rival_friend_census = std::mem::take(&mut rival_friend_census[seat]);
            (row.rival_moods, row.rival_openings, row.rival_contacts) = mood_census.take(seat);
            if war_census && this_rival.is_none() {
                row.war_starts = std::mem::take(&mut war_starts[seat]);
                row.cities_lost_100 = marks_100.as_ref().map(|marks| marks[seat].0);
                row.cities_taken_100 = marks_100.as_ref().map(|marks| marks[seat].1);
            }
            row.victory_portfolio = Some(ais[seat].victory_portfolio_report());
            // The deaths since the seat's last turn are counted first: the
            // game is over, so nothing it decides can follow.
            ais[seat].settle_last_orders(&world, seat);
            row.last_orders = ais[seat].strategy_census().last_orders.map();
            let claims = ais[seat].strategy_census().claims;
            row.claim_crossings = claims.map();
            row.unit_turns = Some(claims.unit_turns);
            row.unordered_unit_turns = Some(claims.unordered_unit_turns);
            row.player_target = request(index)
                .map_or("civvis", VictoryTarget::as_str)
                .to_string();
            row.difficulty = difficulty.clone();
            row.techs_150 = Some(
                techs_at_pace
                    .as_ref()
                    .map_or(world.players[seat].techs.len(), |counts| counts[seat]),
            );
            row.cities_60 = Some(
                cities_at_band
                    .as_ref()
                    .map_or_else(|| world.player_city_ids(seat).len(), |counts| counts[seat]),
            );
            row.cities_150 = Some(
                cities_at_pace
                    .as_ref()
                    .map_or_else(|| world.player_city_ids(seat).len(), |counts| counts[seat]),
            );
            let (districts, production) = built_at_pace
                .as_ref()
                .map_or_else(|| unit_ledger::built(&world, seat), |marks| marks[seat]);
            row.districts_150 = Some(districts);
            row.production_150 = Some(production);
            // ⚠ `None` rather than the final count when the game ended before
            // the mark: the live side records nothing for a run that never
            // reached it, and a fallback here would compare a finished game
            // with an unfinished one.
            row.cities_at_game_turn_60 = cities_at_live_band.as_ref().map(|counts| counts[seat]);
            [row.city_two_turn, row.city_three_turn] = city_milestones[seat];
            row.religion_marks = Some(religion_marks[seat]);
            [
                row.statue_civic_turn,
                row.statue_harbor_turn,
                row.statue_started_turn,
                row.statue_built_turn,
            ] = statue_marks[seat].marks;
            row.aid_requests = std::mem::take(&mut aid_requests[seat]);
            let road = statue_marks[seat];
            if road.building_turns > 0 {
                row.statue_build_turns = Some(road.building_turns);
                row.statue_city_production =
                    Some(road.building_production / f64::from(road.building_turns));
            }
            row.techs_at_game_turn_150 = techs_at_live_pace.as_ref().map(|counts| counts[seat]);
            row.districts = Some(
                world
                    .cities
                    .values()
                    .filter(|city| city.owner == seat)
                    .map(|city| city.districts.len())
                    .sum(),
            );
            row.specialty_districts = Some(
                world
                    .cities
                    .values()
                    .filter(|city| city.owner == seat)
                    .map(|city| world.city_specialty_district_count(city))
                    .sum(),
            );
            row.buildings = Some(
                world
                    .cities
                    .values()
                    .filter(|city| city.owner == seat)
                    .map(|city| city.buildings.len())
                    .sum(),
            );
            row.cities_taken = Some(
                world.players[seat]
                    .counters
                    .get("captures")
                    .copied()
                    .unwrap_or(0)
                    .max(0) as usize,
            );
            // Founded by this seat, held by somebody else when the game ended.
            row.cities_lost = Some(
                world
                    .cities
                    .values()
                    .filter(|city| city.original_owner == seat && city.owner != seat)
                    .count(),
            );
            row.loyalty_revolts = Some(
                world.players[seat]
                    .counters
                    .get("loyalty_revolts")
                    .copied()
                    .unwrap_or(0)
                    .max(0) as usize,
            );
            row.capital_held =
                Some(world.cities.values().any(|city| {
                    city.is_capital && city.original_owner == seat && city.owner == seat
                }));
            match this_rival {
                Some(offset) => {
                    row.player_target = String::new();
                    // ⭐ NOT a measured seat: `kind` is what every estimator
                    // filters on, so the fixed opponent prices no gene.
                    row.kind = "rival".to_string();
                    row.rival_mix = kind.to_string();
                    if let Some(lanes) = &profile.rival_lanes {
                        row.rival_target = lanes.name(seed, offset).to_string();
                    } else if kind == "firaxis-mix" {
                        row.rival_target = firaxis_mix_target(rival_lane_seed(seed, offset))
                            .as_str()
                            .to_string();
                    } else if kind == FAITHFUL_KIND {
                        row.rival_target = faithful_lane_name(seed, offset).to_string();
                    }
                }
                None if profile.rivals => {
                    row.rival_mix = "measured".to_string();
                    if host_tactics.is_some() {
                        row.chair_tactics = chair_tactics.report();
                    }
                }
                None => {}
            }
            row
        })
        .collect()
}

/// One finished game read from one seat's point of view.
fn row_for_seat(
    game: &Game,
    index: usize,
    seed: u64,
    seat: usize,
    genome: String,
    secs: f64,
) -> Row {
    let majors: Vec<usize> = game
        .players
        .iter()
        .filter(|player| !player.is_minor && !player.is_barbarian)
        .map(|player| player.id)
        .collect();
    let scores: BTreeMap<usize, i64> = majors.iter().map(|&pid| (pid, game.score(pid))).collect();
    let total: i64 = scores.values().sum();
    let score = scores.get(&seat).copied().unwrap_or(0);
    let rank = 1 + scores.values().filter(|&&other| other > score).count();
    let religion = game.players[seat].religion.clone();
    let foreign_faith_cities = game
        .player_city_ids(seat)
        .iter()
        .filter_map(|cid| game.cities.get(cid))
        .filter(|city| {
            game.city_religion(city)
                .is_some_and(|faith| Some(faith) != religion.as_deref())
        })
        .count();
    let counter = |key: &str| game.players[seat].counters.get(key).copied().unwrap_or(0);
    // ⭐ The two lanes the live seat actually loses to, read off the finished
    // world: this seat's standing and the best OTHER major's. `rival_dvp` is
    // what says a pinned diplomatic pursuer was a real threat — or that it was
    // not, which is a finding and not a bug.
    let rival = |value: &dyn Fn(usize) -> i64| {
        majors
            .iter()
            .filter(|&&pid| pid != seat)
            .map(|&pid| value(pid))
            .max()
            .unwrap_or(0)
    };
    Row {
        player_target: String::new(),
        victory_portfolio: None,
        trajectory: Vec::new(),
        host_only_off: Vec::new(),
        trace: Vec::new(),
        project_turns: BTreeMap::new(),
        rival_war_turns: Vec::new(),
        rival_friend_census: Vec::new(),
        rival_moods: Vec::new(),
        rival_openings: Vec::new(),
        rival_contacts: Vec::new(),
        war_starts: Vec::new(),
        cities_lost_100: None,
        cities_taken_100: None,
        kind: "game".to_string(),
        game: index,
        pair: 0,
        arm: 0,
        seed,
        seat,
        genome,
        win: game.winner == Some(seat),
        winner: game.winner,
        victory: game.victory_type.clone().unwrap_or_default(),
        turn: game.reported_turn(),
        score,
        score_share: if total > 0 {
            score as f64 / total as f64
        } else {
            0.0
        },
        rank,
        cities: game.player_city_ids(seat).len(),
        alive: game.players[seat].alive,
        secs,
        cpu_secs: None,
        founded_religion: religion.is_some(),
        foreign_faith_cities,
        religions_founded: game
            .players
            .iter()
            .filter(|p| !p.is_minor && !p.is_barbarian && p.religion.is_some())
            .count(),
        rival_majority_bloc: {
            let mut blocs: BTreeMap<&str, usize> = BTreeMap::new();
            for other in game
                .players
                .iter()
                .filter(|p| p.id != seat && p.alive && !p.is_minor && !p.is_barbarian)
            {
                if let Some(faith) = game.majority_religion_of(other.id) {
                    *blocs.entry(faith).or_insert(0) += 1;
                }
            }
            blocs.values().copied().max().unwrap_or(0)
        },
        rivals_alive: game
            .players
            .iter()
            .filter(|p| p.id != seat && p.alive && !p.is_minor && !p.is_barbarian)
            .count(),
        rivals_on_our_faith: religion.as_deref().map_or(0, |ours| {
            game.players
                .iter()
                .filter(|p| p.id != seat && p.alive && !p.is_minor && !p.is_barbarian)
                .filter(|p| game.majority_religion_of(p.id) == Some(ours))
                .count()
        }),
        statue_of_liberty: game
            .cities
            .values()
            .find(|city| {
                city.wonders
                    .keys()
                    .any(|wonder| wonder.as_str() == "statue_of_liberty")
            })
            .map(|city| {
                if city.owner == seat {
                    "ours"
                } else if game.players[city.owner].is_minor {
                    "minor"
                } else {
                    "rival"
                }
                .to_string()
            }),
        statue_progress: statue_progress(game, seat),
        faith: game.players[seat].faith,
        inquisition: game.players[seat]
            .counters
            .get("inquisition")
            .is_some_and(|launched| *launched > 0),
        techs: game.players[seat].techs.len(),
        science_end: Some(
            game.player_city_ids(seat)
                .iter()
                .map(|&cid| game.city_yields(cid).science)
                .sum(),
        ),
        wonders: game
            .player_city_ids(seat)
            .iter()
            .filter_map(|cid| game.cities.get(cid))
            .map(|city| city.wonders.len())
            .sum(),
        military: game.military_power(seat),
        civ: game.players[seat].civ.clone(),
        raid_wars: counter("raid_wars"),
        denial_denunciations: counter("denial_denunciations"),
        denial_spy_posts: counter("denial_spy_posts"),
        denial_wars: counter("denial_wars"),
        denial_pillages: counter("denial_pillages"),
        campaign_plans: counter("campaign:planned"),
        campaign_wars: counter("campaign:declared"),
        campaign_captures: counter("campaign:taken"),
        campaign_pillages: counter("campaign:pillaged"),
        siege_wall_promotions: counter("siege-promotions:walls"),
        settlers_captured: counter("captured:settler"),
        builders_captured: counter("captured:builder"),
        settlers_lost_to_barbarians: Some(counter("lost_to_barbarians:settler")),
        builders_lost_to_barbarians: Some(counter("lost_to_barbarians:builder")),
        religious_lost: counter("religious_lost_to_barbarians"),
        pillages: counter("pillages"),
        raid_settler_prizes: counter("raid_prize:settler"),
        commit_made: counter("commit:made"),
        commit_completed: counter("commit:completed"),
        commit_retargeted: counter("commit:retargeted"),
        commit_abandoned: counter("commit:abandoned"),
        commit_lost: counter("commit:lost"),
        commit_open_turns: counter("commit:open_turns"),
        commit_forgotten_turns: counter("commit:forgotten_turns"),
        commit_stalled_turns: counter("commit:stalled_turns"),
        commit_late_turns: counter("commit:late_turns"),
        commit_completion_turns: counter("commit:completion_turns"),
        commit_eta_turns: counter("commit:eta_turns"),
        dvp: game.players[seat].dvp,
        rival_dvp: rival(&|pid| game.players[pid].dvp),
        dvp_sources: dvp_sources(game, seat),
        rival_dvp_sources: majors
            .iter()
            .copied()
            .filter(|&pid| pid != seat)
            .max_by_key(|&pid| (game.players[pid].dvp, std::cmp::Reverse(pid)))
            .map(|pid| dvp_sources(game, pid))
            .unwrap_or_default(),
        tourists: game.foreign_tourists(seat),
        rival_tourists: rival(&|pid| game.foreign_tourists(pid)),
        domestic: game.domestic_tourists(seat),
        techs_researched: game.players[seat].techs.len() as i64,
        techs_boosted: game.players[seat]
            .techs
            .iter()
            .filter(|node| game.players[seat].boosted_techs.contains(node))
            .count() as i64,
        civics_adopted: game.players[seat].civics.len() as i64,
        civics_inspired: game.players[seat]
            .civics
            .iter()
            .filter(|node| game.players[seat].boosted_civics.contains(node))
            .count() as i64,
        // Filled in by `play_game`, which knows the game's mask and rung, and
        // took the mid-game science-pace and opening-band reads.
        techs_150: None,
        cities_60: None,
        cities_150: None,
        districts_150: None,
        production_150: None,
        cities_at_game_turn_60: None,
        city_two_turn: None,
        city_three_turn: None,
        religion_marks: None,
        statue_civic_turn: None,
        statue_harbor_turn: None,
        statue_started_turn: None,
        statue_built_turn: None,
        statue_build_turns: None,
        statue_city_production: None,
        aid_requests: Vec::new(),
        techs_at_game_turn_150: None,
        districts: None,
        specialty_districts: None,
        buildings: None,
        cities_taken: None,
        cities_lost: None,
        loyalty_revolts: None,
        capital_held: None,
        units_killed: Some(game.combat_ledger(seat).units_killed),
        units_lost: Some(game.combat_ledger(seat).units_lost),
        units_lost_to_majors: Some(game.combat_ledger(seat).units_lost_to_majors),
        units_lost_to_city_states: Some(game.combat_ledger(seat).units_lost_to_city_states),
        units_lost_to_barbarians: Some(game.combat_ledger(seat).units_lost_to_barbarians),
        civilians_lost: Some(game.combat_ledger(seat).civilians_lost),
        edge: Some(game.combat_ledger(seat).edge),
        // Filled in by `play_game`, which read the marks.
        edge_marks: Vec::new(),
        // Filled in by `play_game`, which holds the seat's agent.
        last_orders: BTreeMap::new(),
        claim_crossings: BTreeMap::new(),
        chair_tactics: BTreeMap::new(),
        unit_turns: None,
        unordered_unit_turns: None,
        victories_off: Vec::new(),
        difficulty: String::new(),
        rival_mix: String::new(),
        rival_target: String::new(),
    }
}

// ----------------------------------------------------------------- statistics

/// Standard normal CDF (Abramowitz & Stegun 7.1.26, |error| < 1.5e-7).
fn normal_cdf(z: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.3275911 * z.abs() / std::f64::consts::SQRT_2);
    let poly = t
        * (0.254829592
            + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    let erf = 1.0 - poly * (-(z * z) / 2.0).exp();
    0.5 * (1.0 + if z >= 0.0 { erf } else { -erf })
}

/// Upper-tail quantile: the `z` with `P(Z > z) = p`, by bisection.
fn normal_quantile_upper(p: f64) -> f64 {
    let (mut lo, mut hi) = (0.0f64, 40.0f64);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if 1.0 - normal_cdf(mid) > p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Solve `A x = b` in place by Gaussian elimination with partial pivoting.
/// Returns `None` when the matrix is singular to working precision.
#[cfg(test)]
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-9 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let factor = a[row][col] / a[col][col];
            if factor == 0.0 {
                continue;
            }
            let pivot_row = a[col].clone();
            for (entry, pivot_entry) in a[row].iter_mut().zip(&pivot_row).skip(col) {
                *entry -= factor * pivot_entry;
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let mut sum = b[row];
        for k in row + 1..n {
            sum -= a[row][k] * x[k];
        }
        x[row] = sum / a[row][row];
    }
    Some(x)
}

/// Invert a symmetric positive matrix; `None` if singular.
///
/// Bit-identical to calling [`solve`] once per unit column `e_j`, but it runs
/// the elimination of `a` once instead of `n` times. The pivots and row
/// factors depend on `a` alone, so every right-hand side sees the same swaps
/// and the same `b[row] -= factor * b[col]` updates in the same order, and the
/// back substitution subtracts over `k` in the same ascending order. Solving
/// per column cost O(n⁴): with ~1,000 screened genes the 2026-11-18 publication
/// analysis spent over an hour of one core here, four inversions of the
/// design (whole batch plus three reproducibility windows).
fn invert(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut a = a.to_vec();
    // b[row][j] is row `row` of the right-hand side e_j.
    let mut b: Vec<Vec<f64>> = (0..n)
        .map(|row| (0..n).map(|j| if row == j { 1.0 } else { 0.0 }).collect())
        .collect();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-9 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let factor = a[row][col] / a[col][col];
            if factor == 0.0 {
                continue;
            }
            let (upper, lower) = a.split_at_mut(row);
            for (entry, pivot_entry) in lower[0].iter_mut().zip(&upper[col]).skip(col) {
                *entry -= factor * pivot_entry;
            }
            let (upper, lower) = b.split_at_mut(row);
            for (entry, pivot_entry) in lower[0].iter_mut().zip(&upper[col]) {
                *entry -= factor * pivot_entry;
            }
        }
    }
    // x[row][j] is entry (row, j) of the inverse: row `row` of solution j.
    let mut x = vec![vec![0.0; n]; n];
    for row in (0..n).rev() {
        let mut sums = b[row].clone();
        for k in row + 1..n {
            let coefficient = a[row][k];
            for (sum, solved) in sums.iter_mut().zip(&x[k]) {
                *sum -= coefficient * solved;
            }
        }
        let diagonal = a[row][row];
        for sum in &mut sums {
            *sum /= diagonal;
        }
        x[row] = sums;
    }
    Some(x)
}

/// Two regressions can have different outcomes yet exactly the same
/// independent variables. The game timing fits share this inverse and the
/// row partition used for their large matrix products.
struct OlsDesign {
    inverse: Vec<Vec<f64>>,
    sets: Vec<Vec<usize>>,
}

impl OlsDesign {
    fn new<R: AsRef<[f64]> + Sync>(design: &[R], k: usize) -> Option<Self> {
        let sets = ols_column_sets(k, ols_threads(k));
        let xtx = weighted_cross_product(design, k, &sets, |_| 1.0);
        Self::from_cross_product(&xtx, sets)
    }

    fn from_cross_product(xtx: &[Vec<f64>], sets: Vec<Vec<usize>>) -> Option<Self> {
        let inverse = invert(xtx)?;
        Some(Self { inverse, sets })
    }

    fn coefficients<R: AsRef<[f64]>>(&self, design: &[R], y: &[f64]) -> Vec<f64> {
        let k = self.inverse.len();
        let mut xty = vec![0.0; k];
        for (row, &value) in design.iter().zip(y) {
            let row = row.as_ref();
            for i in 0..k {
                xty[i] += row[i] * value;
            }
        }
        self.inverse
            .iter()
            .map(|row| row.iter().zip(&xty).map(|(a, b)| a * b).sum())
            .collect()
    }

    /// The diagonal of the sandwich covariance, for either a clustered
    /// seat fit or HC1 on independent games. Each supplies its own scale.
    fn estimates(&self, beta: &[f64], meat: &[Vec<f64>], scale: f64) -> Vec<(f64, f64)> {
        let inverse = &self.inverse;
        let k = inverse.len();
        // Read inverse[b][i] along a row of the transpose.
        let transposed: Vec<Vec<f64>> = (0..k)
            .map(|i| (0..k).map(|b| inverse[b][i]).collect())
            .collect();
        let variances = ols_owned_values(k, &self.sets, |i| {
            (0..k)
                .map(|a| {
                    (0..k)
                        .map(|b| inverse[i][a] * meat[a][b] * transposed[i][b])
                        .sum::<f64>()
                })
                .sum::<f64>()
                * scale
        });
        variances
            .into_iter()
            .enumerate()
            .map(|(i, variance)| (beta[i], variance.max(0.0).sqrt()))
            .collect()
    }
}

/// Xᵀ W X for diagonal W. The two halves are equal, so assign just the
/// upper triangle by column and preserve input row order in every entry.
/// The timing fit needs (xᵢ × xⱼ) × residual² in that exact order.
fn weighted_cross_product<R: AsRef<[f64]> + Sync>(
    design: &[R],
    k: usize,
    sets: &[Vec<usize>],
    weight: impl Fn(usize) -> f64 + Sync,
) -> Vec<Vec<f64>> {
    let product = ols_owned_rows(k, sets, |mine, out| {
        for (index, row) in design.iter().enumerate() {
            let row = row.as_ref();
            let w = weight(index);
            for (&i, acc) in mine.iter().zip(out.iter_mut()) {
                let value = row[i];
                for j in i..k {
                    acc[j] += value * row[j] * w;
                }
            }
        }
    });
    symmetric_product(product)
}

fn symmetric_product(mut product: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    for i in 1..product.len() {
        let (above, from_i) = product.split_at_mut(i);
        for (j, row) in above.iter().enumerate() {
            from_i[0][j] = row[i];
        }
    }
    product
}

/// OLS of `y` on `design` — rows that already carry their intercept column —
/// with cluster-robust (sandwich) standard errors: the seats of one game share
/// a winner, so their residuals are correlated and a per-seat error would be
/// too small. Each cluster's score vector `Σᵢ xᵢeᵢ` is summed whole before it
/// is squared: `(XᵀX)⁻¹ (Σ_g s_g s_gᵀ) (XᵀX)⁻¹`, scaled by `G/(G−1)`.
///
/// Returns `(coefficient, se)` per column, or `None` when the design cannot
/// support it (fewer rows than columns plus ten, fewer than two clusters, or a
/// singular matrix — a gene that never varied, for instance).
#[cfg(test)]
fn ols_clustered<R>(design: &[R], y: &[f64], clusters: &[GameKey]) -> Option<Vec<(f64, f64)>>
where
    R: AsRef<[f64]> + Sync,
{
    let n = y.len();
    let k = design.first()?.as_ref().len();
    if k == 0 || n < k + 10 {
        return None;
    }
    // ⚡ Every sum below adds the same terms in the same order as the serial
    // loops this replaced (rows ascending, groups in key order), so each
    // coefficient and error is the same float; threads only split which
    // entries a core owns. `ols_clustered_reference` in the tests is the old
    // code, and the tests hold the two equal to the bit.
    let rows = design.len().min(n).min(clusters.len());
    let fit = OlsDesign::new(&design[..rows], k)?;
    let groups = cluster_groups(&clusters[..rows]);
    clustered_estimates(&fit, &design[..rows], y, &groups)
}

fn clustered_estimates<R: AsRef<[f64]>>(
    fit: &OlsDesign,
    design: &[R],
    y: &[f64],
    groups: &(usize, Vec<usize>),
) -> Option<Vec<(f64, f64)>> {
    let k = fit.inverse.len();
    let beta = fit.coefficients(design, y);
    let (count, group_of) = (groups.0, &groups.1);
    if count < 2 {
        return None;
    }
    let mut scores = vec![0.0; count * k];
    for ((row, &value), &group) in design.iter().zip(y).zip(group_of) {
        let row = row.as_ref();
        let fitted: f64 = row.iter().zip(&beta).map(|(x, b)| x * b).sum();
        let residual = value - fitted;
        let score = &mut scores[group * k..(group + 1) * k];
        for i in 0..k {
            score[i] += row[i] * residual;
        }
    }
    let meat = ols_owned_rows(k, &fit.sets, |mine, out| {
        for score in scores.chunks_exact(k) {
            for (&i, acc) in mine.iter().zip(out.iter_mut()) {
                let left = score[i];
                for j in 0..k {
                    acc[j] += left * score[j];
                }
            }
        }
    });
    let small_sample = count as f64 / (count - 1) as f64;
    Some(fit.estimates(&beta, &meat, small_sample))
}

/// Designs at least this wide split their `k × k` work across cores:
/// `Seats::adjusted`, every screened gene at once (~1,200 columns), is; a
/// gene's two-column contrast is not, and a thread per call would cost more
/// than the call.
const OLS_PARALLEL_COLUMNS: usize = 64;

fn ols_threads(k: usize) -> usize {
    if k < OLS_PARALLEL_COLUMNS {
        return 1;
    }
    std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(k)
}

/// `0..k` dealt to `parts` owners back and forth (0, 1, …, p−1, p−1, …, 0), so
/// the long and short rows of a triangle even out between them.
fn ols_column_sets(k: usize, parts: usize) -> Vec<Vec<usize>> {
    let parts = parts.max(1);
    let mut sets = vec![Vec::new(); parts];
    for i in 0..k {
        let (round, at) = (i / parts, i % parts);
        sets[if round % 2 == 0 { at } else { parts - 1 - at }].push(i);
    }
    sets
}

/// The `k` rows of a `k × k` product, row `i` built by the owner of `i`'s set:
/// `fill(set, rows)` gets the set and one zeroed row per member, in order.
fn ols_owned_rows<F>(k: usize, sets: &[Vec<usize>], fill: F) -> Vec<Vec<f64>>
where
    F: Fn(&[usize], &mut [Vec<f64>]) + Sync,
{
    let build = |set: &Vec<usize>| {
        let mut out = vec![vec![0.0; k]; set.len()];
        fill(set, &mut out);
        out
    };
    let built: Vec<Vec<Vec<f64>>> = if sets.len() == 1 {
        vec![build(&sets[0])]
    } else {
        std::thread::scope(|scope| {
            let handles: Vec<_> = sets
                .iter()
                .map(|set| scope.spawn(move || build(set)))
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().expect("an ols worker panicked"))
                .collect()
        })
    };
    let mut rows = vec![Vec::new(); k];
    for (set, set_rows) in sets.iter().zip(built) {
        for (&i, row) in set.iter().zip(set_rows) {
            rows[i] = row;
        }
    }
    rows
}

/// One value per column, `value(i)` computed by the owner of `i`'s set.
fn ols_owned_values<F>(k: usize, sets: &[Vec<usize>], value: F) -> Vec<f64>
where
    F: Fn(usize) -> f64 + Sync,
{
    let value = &value;
    let built: Vec<Vec<f64>> = if sets.len() == 1 {
        vec![sets[0].iter().map(|&i| value(i)).collect()]
    } else {
        std::thread::scope(|scope| {
            let handles: Vec<_> = sets
                .iter()
                .map(|set| scope.spawn(move || set.iter().map(|&i| value(i)).collect::<Vec<f64>>()))
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().expect("an ols worker panicked"))
                .collect()
        })
    };
    let mut out = vec![0.0; k];
    for (set, values) in sets.iter().zip(built) {
        for (&i, v) in set.iter().zip(values) {
            out[i] = v;
        }
    }
    out
}

type SeatGroups = std::rc::Rc<(usize, Vec<usize>)>;

/// Each row's cluster as a dense group number, groups numbered in key order
/// (the order the `BTreeMap` this replaced iterated in), and the group count.
/// An analysis asks thousands of two-column regressions over one clustering —
/// every gene's contrast on every outcome — so each thread keeps the last
/// clustering it numbered and reuses it while the keys are the same.
fn cluster_groups(clusters: &[GameKey]) -> SeatGroups {
    type Numbered = (Vec<GameKey>, SeatGroups);
    thread_local! {
        static LAST: std::cell::RefCell<Option<Numbered>> = const { std::cell::RefCell::new(None) };
    }
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some((keys, groups)) = last.as_ref() {
            if keys.as_slice() == clusters {
                return std::rc::Rc::clone(groups);
            }
        }
        let mut sorted = clusters.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let group_of = clusters
            .iter()
            .map(|key| {
                sorted
                    .binary_search(key)
                    .expect("a row's own key is among the keys")
            })
            .collect();
        let groups = std::rc::Rc::new((sorted.len(), group_of));
        *last = Some((clusters.to_vec(), std::rc::Rc::clone(&groups)));
        groups
    })
}

/// The screened rows of a file as the analysis sees them: one seat per row
/// with its ±1 sign on every screened gene, its game, and its outcomes.
struct Seats<'a> {
    rows: Vec<&'a Row>,
    /// Header-order index of each screened gene, in column order.
    columns: Vec<usize>,
    /// The intercept followed by ±1 per screened gene. The adjusted fit
    /// borrows these rows directly. Gene indexes still start at zero.
    design: Vec<Vec<f64>>,
    clusters: Vec<GameKey>,
    groups: std::cell::OnceCell<SeatGroups>,
    wins: Vec<f64>,
    shares: Vec<f64>,
    /// `docs/COMMITMENTS.md`: the seat's decisions completed, as a share of
    /// those made; and the share of its open commitment-turns on which the
    /// owner had movement and did not act. Zero for a seat that made none.
    done: Vec<f64>,
    forgotten: Vec<f64>,
    /// ⭐ Science pace: `techs_150`, the end-of-game `techs` and
    /// `science_end`, each `Some` only when every screened row carries it,
    /// so a file written before the fields existed reads as no measurement
    /// rather than as a Δ of zero.
    techs_150: Option<Vec<f64>>,
    techs_end: Option<Vec<f64>>,
    science_end: Option<Vec<f64>>,
    /// ⭐ Boosted share, in points: of the techs this seat researched, the
    /// percentage that arrived with a Eureka in hand (`techs_boosted /
    /// techs_researched`), and of its civics the percentage that arrived
    /// inspired. The direct read of a boost gene — the one that says whether
    /// its plan fired, which win and pace cannot. `Some` only when the rows
    /// carry the census (written since 2026-09-01); an older file reads all
    /// zeros, which is no measurement.
    techs_boosted_share: Option<Vec<f64>>,
    civics_inspired_share: Option<Vec<f64>>,
    /// ⭐ The city and unit ledgers, column by column (`unit_ledger::COLUMNS`).
    unit_ledger: Vec<Option<Vec<f64>>>,
    /// ⭐ The edge ledger's blow counts, column by column
    /// (`edge_ledger::COLUMNS`).
    edge_ledger: Vec<Option<Vec<f64>>>,
}

impl<'a> Seats<'a> {
    fn of(header: &Header, rows: impl IntoIterator<Item = &'a Row>) -> Self {
        let k = header.genes.len();
        let screened = header.screened_mask();
        let columns: Vec<usize> = (0..k).filter(|&i| screened[i]).collect();
        let rows: Vec<&Row> = rows
            .into_iter()
            .filter(|row| row.kind == "game" && row.genome.chars().count() == k)
            .collect();
        let design = rows
            .iter()
            .map(|row| {
                let bits = row.bits();
                std::iter::once(1.0)
                    .chain(columns.iter().map(|&i| if bits[i] { 1.0 } else { -1.0 }))
                    .collect()
            })
            .collect();
        let clusters = rows.iter().map(|row| row.game_key()).collect();
        let wins = rows
            .iter()
            .map(|row| f64::from(u8::from(row.win)))
            .collect();
        let shares = rows.iter().map(|row| row.score_share).collect();
        let ratio = |part: i64, whole: i64| {
            if whole > 0 {
                part as f64 / whole as f64
            } else {
                0.0
            }
        };
        let done = rows
            .iter()
            .map(|row| ratio(row.commit_completed, row.commit_made))
            .collect();
        let forgotten = rows
            .iter()
            .map(|row| ratio(row.commit_forgotten_turns, row.commit_open_turns))
            .collect();
        let every = |value: &dyn Fn(&Row) -> Option<f64>| -> Option<Vec<f64>> {
            rows.iter()
                .map(|row| value(row))
                .collect::<Option<Vec<f64>>>()
                .filter(|values| !values.is_empty())
        };
        let techs_150 = every(&|row| row.techs_150.map(|n| n as f64));
        let science_end = every(&|row| row.science_end);
        // `techs` has been on every row since the census fields landed; a
        // file older than that reads all zeros, which is no measurement.
        let techs_end = rows
            .iter()
            .any(|row| row.techs > 0)
            .then(|| rows.iter().map(|row| row.techs as f64).collect());
        // A share is a measurement only where some row has a denominator;
        // a seat that researched nothing reads zero, as it does for the
        // commitment ratios above.
        let share_of = |part: &dyn Fn(&Row) -> (i64, i64)| -> Option<Vec<f64>> {
            rows.iter().any(|row| part(row).1 > 0).then(|| {
                rows.iter()
                    .map(|row| {
                        let (numerator, denominator) = part(row);
                        100.0 * ratio(numerator, denominator)
                    })
                    .collect()
            })
        };
        let techs_boosted_share = share_of(&|row| (row.techs_boosted, row.techs_researched));
        let civics_inspired_share = share_of(&|row| (row.civics_inspired, row.civics_adopted));
        let unit_ledger = unit_ledger::outcomes(&rows);
        let edge_ledger = edge_ledger::outcomes(&rows);
        Seats {
            rows,
            columns,
            design,
            clusters,
            groups: std::cell::OnceCell::new(),
            wins,
            shares,
            done,
            forgotten,
            techs_150,
            techs_end,
            science_end,
            techs_boosted_share,
            civics_inspired_share,
            unit_ledger,
            edge_ledger,
        }
    }

    fn signs(&self) -> impl Iterator<Item = &[f64]> {
        self.design.iter().map(|row| &row[1..])
    }

    fn groups(&self) -> &SeatGroups {
        self.groups.get_or_init(|| cluster_groups(&self.clusters))
    }

    fn games(&self) -> usize {
        self.groups().0
    }

    fn overall_win(&self) -> f64 {
        if self.wins.is_empty() {
            0.0
        } else {
            self.wins.iter().sum::<f64>() / self.wins.len() as f64
        }
    }

    fn column(&self, column: usize) -> GeneColumn {
        let design = self.signs().map(|row| [1.0, row[column]]).collect();
        GeneColumn::new(design, self.groups().clone())
    }

    fn contrast(&self, column: usize, outcome: &[f64]) -> (f64, f64) {
        self.column(column).contrast(outcome)
    }
}

/// The two columns [1, sign] for one gene in seat order. Every outcome
/// for this gene has the same design and game clusters.
struct GeneColumn {
    design: Vec<[f64; 2]>,
    groups: SeatGroups,
    fit: std::cell::OnceCell<Option<OlsDesign>>,
}

impl GeneColumn {
    fn new(design: Vec<[f64; 2]>, groups: SeatGroups) -> Self {
        debug_assert_eq!(design.len(), groups.1.len());
        Self {
            design,
            groups,
            fit: std::cell::OnceCell::new(),
        }
    }

    /// The unscaled slope and its clustered standard error. Family
    /// comparisons use 0/1 indicators. Single genes use ±1.
    fn slope(&self, outcome: &[f64]) -> Option<(f64, f64)> {
        debug_assert_eq!(outcome.len(), self.design.len());
        // The design and game numbers are fixed across outcomes. Keep a
        // singular fit too, so all outcomes use the same fallback below.
        let fit = self.fit.get_or_init(|| {
            if self.design.len() < 2 + 10 {
                return None;
            }
            OlsDesign::new(&self.design, 2)
        });
        clustered_estimates(fit.as_ref()?, &self.design, outcome, &self.groups)
            .map(|estimates| estimates[1])
    }

    /// On the ±1 design the slope is half the on−off difference exactly.
    fn contrast(&self, outcome: &[f64]) -> (f64, f64) {
        match self.slope(outcome) {
            Some((slope, error)) => {
                let (delta, se) = (2.0 * slope, 2.0 * error);
                (delta, se.max(self.empty_arm_floor(outcome)))
            }
            None => {
                // Too few seats for an error: report the raw difference and no
                // precision, so the row reads as unresolved rather than exact.
                let (mut on, mut n_on, mut off, mut n_off) = (0.0, 0usize, 0.0, 0usize);
                for (row, &value) in self.design.iter().zip(outcome) {
                    if row[1] > 0.0 {
                        on += value;
                        n_on += 1;
                    } else {
                        off += value;
                        n_off += 1;
                    }
                }
                let mean = |sum: f64, n: usize| if n > 0 { sum / n as f64 } else { 0.0 };
                (mean(on, n_on) - mean(off, n_off), f64::INFINITY)
            }
        }
    }

    /// A floor under the clustered error for a binary outcome one of whose
    /// arms has NO EVENTS AT ALL.
    ///
    /// ⚠⚠ A GENE THAT CANNOT FIRE ONCE PRINTED `HURTS **` AT z -18.21. With
    /// `--genes <tag>` only that gene varies, so a gene that does not fire
    /// plays both arms as the same game; each game still has exactly one
    /// winner, and whether that winner drew the gene is chance. When none of
    /// them did, the sandwich estimator answers a two-point interval instead
    /// of refusing. Reproduced on 2026-08-25 by editing a gene's predicate to
    /// `return false` unconditionally:
    ///
    /// ```text
    /// gene_screen --games 12 --jobs 6 --genes <tag> --start-seed 99000000
    ///   16/56  0.0%  21.4%  -21.4pp z-18.21  [-23.7, -19.1]  HURTS **
    /// ```
    ///
    /// The same block had already reported that identical number for two real
    /// implementations with OPPOSITE semantics, which is what exposed it.
    ///
    /// The difference is still real and is still reported; what is not to be
    /// believed is its precision. So this widens rather than refuses, and
    /// widens to a figure that is defensible on its own: the ordinary
    /// difference-of-proportions error, multiplied by the design effect of the
    /// seats sharing a game (mean cluster size), which is exactly the
    /// correction clustering exists to apply. It can only ever make a row less
    /// significant, never more.
    ///
    /// Deliberately not a refusal, and deliberately not gated on the event
    /// count: a gene that wins every game it is drawn into ALSO empties an
    /// arm, and that one is real. On the planted fixture in this file it keeps
    /// |z| above ten; on the block above it takes |z| below two.
    fn empty_arm_floor(&self, outcome: &[f64]) -> f64 {
        let mut seats = [0.0, 0.0];
        let mut events = [0.0, 0.0];
        for (row, &value) in self.design.iter().zip(outcome) {
            let arm = usize::from(row[1] > 0.0);
            seats[arm] += 1.0;
            if value == 1.0 {
                events[arm] += 1.0;
                // No later observation can make an arm empty again.
                if events[0] > 0.0 && events[1] > 0.0 {
                    return 0.0;
                }
            } else if value != 0.0 {
                return 0.0;
            }
        }
        let [off_events, on_events] = events;
        let [off_seats, on_seats] = seats;
        if on_seats <= 0.0 || off_seats <= 0.0 {
            return 0.0;
        }
        let variance = |events: f64, seats: f64| {
            let rate = events / seats;
            rate * (1.0 - rate) / seats
        };
        let clusters = self.groups.0.max(1) as f64;
        let design_effect = (on_seats + off_seats) / clusters;
        (variance(on_events, on_seats) + variance(off_events, off_seats))
            .max(0.0)
            .sqrt()
            * design_effect.max(1.0).sqrt()
    }
}

impl Seats<'_> {
    /// Every gene's win Δ at once: the regression of the win on an intercept
    /// and every screened sign, so a gene is not credited with the chance
    /// imbalance of its neighbours. `None` until the seats can support it.
    fn adjusted(&self, outcome: &[f64]) -> Option<Vec<(f64, f64)>> {
        debug_assert_eq!(outcome.len(), self.design.len());
        let design = seat_fit::signed_design(&self.design)?;
        let fit = clustered_estimates(&design, &self.design, outcome, self.groups())?;
        Some(
            fit.into_iter()
                .skip(1)
                .enumerate()
                .map(|(column, (b, se))| {
                    // The adjusted column is the same estimate from a wider
                    // design and inherits the same defect, so it takes the
                    // same floor. See `empty_arm_floor`.
                    (
                        2.0 * b,
                        (2.0 * se).max(self.column(column).empty_arm_floor(outcome)),
                    )
                })
                .collect(),
        )
    }
}

/// One gene's estimates from the seats.
#[derive(Clone, Debug)]
struct GeneEstimate {
    tag: String,
    /// Seats with the gene on / off behind `win_on` / `win_off`.
    n_on: usize,
    n_off: usize,
    win_on: f64,
    win_off: f64,
    /// Win-rate Δ (on − off) with its standard error.
    win_delta: f64,
    win_se: f64,
    share_delta: f64,
    share_se: f64,
    adjusted: Option<(f64, f64)>,
    /// Decisiveness (`docs/COMMITMENTS.md`): on−off Δ of the share of
    /// decisions completed, and of the share of open commitment-turns
    /// forgotten, each with its clustered error. Zero-width when the rows
    /// predate the ledger.
    done_delta: f64,
    done_se: f64,
    forgotten_delta: f64,
    forgotten_se: f64,
    /// ⭐ Science pace: on−off Δ of techs known at the Standard-turn-150
    /// mark, of techs at the end, and of end science per turn, each with its
    /// clustered error from the same contrast the win column uses. `None`
    /// when the rows predate the field.
    techs_150: Option<(f64, f64)>,
    techs_end: Option<(f64, f64)>,
    science_end: Option<(f64, f64)>,
    /// ⭐ Boosted share: on−off Δ, in points, of the share of researched
    /// techs that arrived boosted and of adopted civics that arrived
    /// inspired, from the same contrast. `None` when the rows predate the
    /// census.
    techs_boosted_share: Option<(f64, f64)>,
    civics_inspired_share: Option<(f64, f64)>,
    /// ⭐ On−off Δ of each ledger column (`unit_ledger::COLUMNS`), `None`
    /// where the rows predate it.
    unit_ledger: Vec<Option<(f64, f64)>>,
    /// ⭐ On−off Δ of each edge-ledger count (`edge_ledger::COLUMNS`),
    /// `None` where the rows predate it.
    edge_ledger: Vec<Option<(f64, f64)>>,
}

fn win_z(delta: f64, se: f64) -> f64 {
    if se > 0.0 && se.is_finite() {
        delta / se
    } else {
        0.0
    }
}

impl GeneEstimate {
    fn seats(&self) -> usize {
        self.n_on + self.n_off
    }
    fn win_z(&self) -> f64 {
        win_z(self.win_delta, self.win_se)
    }
    fn share_z(&self) -> f64 {
        if self.share_se > 0.0 && self.share_se.is_finite() {
            self.share_delta / self.share_se
        } else {
            0.0
        }
    }
}

/// The whole table's worth of estimates, plus what they rest on.
struct Estimates {
    genes: Vec<GeneEstimate>,
    games: usize,
    seats: usize,
    overall_win: f64,
    overall_share: f64,
}

fn estimate(header: &Header, rows: &[Row]) -> Estimates {
    let seats = Seats::of(header, rows);
    let n = seats.rows.len();
    let overall_win = seats.overall_win();
    let overall_share = if n > 0 {
        seats.shares.iter().sum::<f64>() / n as f64
    } else {
        0.0
    };
    let adjusted = seats.adjusted(&seats.wins);
    let genes = seats
        .columns
        .iter()
        .enumerate()
        .map(|(column, &index)| {
            let (mut wins_on, mut n_on, mut wins_off, mut n_off) = (0usize, 0usize, 0usize, 0usize);
            for (row, seat) in seats.signs().zip(&seats.rows) {
                if row[column] > 0.0 {
                    n_on += 1;
                    wins_on += usize::from(seat.win);
                } else {
                    n_off += 1;
                    wins_off += usize::from(seat.win);
                }
            }
            let design = seats.column(column);
            let (win_delta, win_se) = design.contrast(&seats.wins);
            let (share_delta, share_se) = design.contrast(&seats.shares);
            let (done_delta, done_se) = design.contrast(&seats.done);
            let (forgotten_delta, forgotten_se) = design.contrast(&seats.forgotten);
            let pace =
                |outcome: &Option<Vec<f64>>| outcome.as_ref().map(|values| design.contrast(values));
            let rate = |wins: usize, n: usize| if n > 0 { wins as f64 / n as f64 } else { 0.0 };
            GeneEstimate {
                tag: header.genes[index].clone(),
                n_on,
                n_off,
                win_on: rate(wins_on, n_on),
                win_off: rate(wins_off, n_off),
                win_delta,
                win_se,
                share_delta,
                share_se,
                adjusted: adjusted.as_ref().map(|all| all[column]),
                done_delta,
                done_se,
                forgotten_delta,
                forgotten_se,
                techs_150: pace(&seats.techs_150),
                techs_end: pace(&seats.techs_end),
                science_end: pace(&seats.science_end),
                techs_boosted_share: pace(&seats.techs_boosted_share),
                civics_inspired_share: pace(&seats.civics_inspired_share),
                unit_ledger: seats.unit_ledger.iter().map(pace).collect(),
                edge_ledger: seats.edge_ledger.iter().map(pace).collect(),
            }
        })
        .collect();
    Estimates {
        genes,
        games: seats.games(),
        seats: n,
        overall_win,
        overall_share,
    }
}

/// One cell of a family table: the seats that played one level of the
/// family — `off`, or one of its versions — and how they did.
#[derive(Clone, Debug)]
struct FamilyCell {
    label: String,
    seats: usize,
    win: f64,
    share: f64,
}

/// One head-to-head inside a family: `b` against `a`, on seats that played
/// exactly one of the two, errors clustered by game.
#[derive(Clone, Debug)]
struct FamilyContrast {
    a: String,
    b: String,
    win_delta: f64,
    win_se: f64,
    share_delta: f64,
    share_se: f64,
}

impl FamilyContrast {
    fn win_z(&self) -> f64 {
        win_z(self.win_delta, self.win_se)
    }
    fn share_z(&self) -> f64 {
        if self.share_se > 0.0 && self.share_se.is_finite() {
            self.share_delta / self.share_se
        } else {
            0.0
        }
    }
}

/// A versioned gene read as one family: what each level did, and whether
/// each version beats `off` and beats the version before it.
#[derive(Clone, Debug)]
struct FamilyEstimate {
    base: String,
    versions: Vec<String>,
    cells: Vec<FamilyCell>,
    contrasts: Vec<FamilyContrast>,
}

/// Every family's cells and contrasts. A seat that somehow played two
/// versions (impossible under the screen's draw; possible in a hand-built
/// file) is left out of that family rather than filed under either.
fn estimate_families(header: &Header, rows: &[Row]) -> Vec<FamilyEstimate> {
    let seats = Seats::of(header, rows);
    header
        .families()
        .into_iter()
        .filter(|family| family.len() >= 2)
        .map(|family| {
            let labels: Vec<String> = std::iter::once("off".to_string())
                .chain(family.iter().map(|&i| header.genes[i].clone()))
                .collect();
            // Level per seat: 0 = off, k = version k (1-based in `family`).
            let levels: Vec<Option<usize>> = seats
                .rows
                .iter()
                .map(|row| seat_fit::family_level(&row.genome, header.genes.len(), &family))
                .collect();
            let cells: Vec<FamilyCell> = (0..labels.len())
                .map(|level| {
                    let members: Vec<usize> = levels
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| **l == Some(level))
                        .map(|(r, _)| r)
                        .collect();
                    let n = members.len();
                    let mean = |values: &[f64]| {
                        if n == 0 {
                            0.0
                        } else {
                            members.iter().map(|&r| values[r]).sum::<f64>() / n as f64
                        }
                    };
                    FamilyCell {
                        label: labels[level].clone(),
                        seats: n,
                        win: mean(&seats.wins),
                        share: mean(&seats.shares),
                    }
                })
                .collect();
            let contrast = |a: usize, b: usize| -> FamilyContrast {
                let picked: Vec<usize> = levels
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| **l == Some(a) || **l == Some(b))
                    .map(|(r, _)| r)
                    .collect();
                let design = picked
                    .iter()
                    .map(|&r| [1.0, if levels[r] == Some(b) { 1.0 } else { 0.0 }])
                    .collect();
                let clusters: Vec<GameKey> = picked.iter().map(|&r| seats.clusters[r]).collect();
                let column = GeneColumn::new(design, cluster_groups(&clusters));
                let fit = |outcome: &[f64]| -> (f64, f64) {
                    let y: Vec<f64> = picked.iter().map(|&r| outcome[r]).collect();
                    column
                        .slope(&y)
                        .unwrap_or((cells[b].win - cells[a].win, f64::INFINITY))
                };
                let (win_delta, win_se) = fit(&seats.wins);
                let (share_delta, share_se) = fit(&seats.shares);
                FamilyContrast {
                    a: labels[a].clone(),
                    b: labels[b].clone(),
                    win_delta,
                    win_se,
                    share_delta,
                    share_se,
                }
            };
            let mut contrasts = Vec::new();
            for version in 1..labels.len() {
                contrasts.push(contrast(0, version));
            }
            for version in 2..labels.len() {
                contrasts.push(contrast(version - 1, version));
            }
            FamilyEstimate {
                base: header.genes[family[0]].clone(),
                versions: family.iter().map(|&i| header.genes[i].clone()).collect(),
                cells,
                contrasts,
            }
        })
        .collect()
}

/// One gene's causal simulation-cost estimate. Effects stay on the log scale
/// internally: a coefficient of `ln(1.10)` means enabling the gene for one
/// major seat makes the measured quantity 10% larger. Log ratios are the
/// right unit here because a 100 ms delay means something very different in a
/// two-second game and a two-minute game, and they keep a temporarily slow
/// worker from dominating the estimate.
#[derive(Clone, Copy, Debug)]
struct CostEstimate {
    /// Games with usable seconds and turn counts behind the fit.
    games: usize,
    /// Change in seconds per completed game turn, per enabled major seat.
    compute_log_delta: f64,
    compute_log_se: f64,
    /// Change in whole-game seconds, per enabled major seat.
    time_log_delta: f64,
    time_log_se: f64,
}

impl CostEstimate {
    fn percent(log_delta: f64) -> f64 {
        100.0 * log_delta.exp_m1()
    }

    /// Delta-method standard error after changing from log units to percent.
    fn percent_se(log_delta: f64, log_se: f64) -> f64 {
        100.0 * log_delta.exp() * log_se
    }

    fn compute_pct(&self) -> f64 {
        Self::percent(self.compute_log_delta)
    }

    fn compute_se_pct(&self) -> f64 {
        Self::percent_se(self.compute_log_delta, self.compute_log_se)
    }

    fn time_pct(&self) -> f64 {
        Self::percent(self.time_log_delta)
    }

    fn time_se_pct(&self) -> f64 {
        Self::percent_se(self.time_log_delta, self.time_log_se)
    }
}

/// OLS with HC1 heteroskedasticity-robust errors. Timing variance grows with a
/// game's size and length even after taking logs, so a homoskedastic error
/// would be optimistic here. Rows are one independent game each; no further
/// clustering is required.
fn robust_cost_regressions(
    design: &[Vec<f64>],
    compute: &[f64],
    time: &[f64],
) -> Option<Vec<CostPair>> {
    let n = design.len();
    let k = design.first()?.len();
    if k == 0 || n < 2 * k + 10 || compute.len() != n || time.len() != n {
        return None;
    }
    let fit = OlsDesign::new(design, k)?;
    let hc1 = n as f64 / (n - k) as f64;
    let regress = |y: &[f64]| {
        let beta = fit.coefficients(design, y);
        let squared: Vec<_> = design
            .iter()
            .zip(y)
            .map(|(row, &d)| {
                let fitted: f64 = row.iter().zip(&beta).map(|(x, b)| x * b).sum();
                (d - fitted).powi(2)
            })
            .collect();
        let meat = weighted_cross_product(design, k, &fit.sets, |i| squared[i]);
        fit.estimates(&beta, &meat, hc1)
    };
    Some(regress(compute).into_iter().zip(regress(time)).collect())
}

/// (log seconds per turn, log seconds per game), each as (coefficient, SE).
type CostPair = ((f64, f64), (f64, f64));

/// Fit the game timings on an intercept and every screened gene at once. The
/// intercept absorbs machine-load drift; the gene coefficients therefore
/// cannot inherit a small chance imbalance in which genomes happened to run
/// first. When a short pilot cannot support the full matrix, fit each gene
/// with the same intercept rather than publishing no measurement at all.
fn adjusted_cost_effects(
    counts: &[Vec<f64>],
    compute: &[f64],
    time: &[f64],
) -> Vec<Option<CostPair>> {
    let Some(k) = counts.first().map(Vec::len) else {
        return Vec::new();
    };
    let with_intercept: Vec<Vec<f64>> = counts
        .iter()
        .map(|row| std::iter::once(1.0).chain(row.iter().copied()).collect())
        .collect();
    if let Some(all) = robust_cost_regressions(&with_intercept, compute, time) {
        return all.into_iter().skip(1).map(Some).collect();
    }
    (0..k)
        .map(|column| {
            let one: Vec<Vec<f64>> = counts.iter().map(|row| vec![1.0, row[column]]).collect();
            robust_cost_regressions(&one, compute, time).and_then(|fit| fit.get(1).copied())
        })
        .collect()
}

/// Which of a row's two timings the cost columns are fitted on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CostClock {
    /// The game thread's CPU seconds (`Row::cpu_secs`).
    Cpu,
    /// Whole-game wall seconds (`Row::secs`): every file written before the
    /// rows carried CPU seconds, and any platform that cannot report them.
    Wall,
}

impl CostClock {
    fn name(self) -> &'static str {
        match self {
            CostClock::Cpu => "cpu",
            CostClock::Wall => "wall",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            CostClock::Cpu => "CPU seconds",
            CostClock::Wall => "wall seconds",
        }
    }

    fn method(self) -> serde_json::Value {
        let unit = self.unit();
        serde_json::json!({
            "unit": "percent change per enabled major seat; positive is slower",
            "compute": format!("log of {unit} per completed turn, per game"),
            "time": format!("log of whole-game {unit}, per game"),
            "fit": "OLS on how many seats had each screened gene on, with an intercept; one observation per game with HC1 robust errors",
        })
    }

    /// The row's seconds on this clock, when it has a usable timing at all.
    fn seconds(self, row: &Row) -> Option<f64> {
        let usable = |seconds: f64| seconds.is_finite() && seconds > 0.0;
        if !usable(row.secs) || row.turn == 0 {
            return None;
        }
        match self {
            CostClock::Cpu => row.cpu_secs.filter(|seconds| usable(*seconds)),
            CostClock::Wall => Some(row.secs),
        }
    }
}

/// CPU seconds when every timed game carries them, else wall seconds for all.
///
/// One clock for the whole fit, never a mixture: a file that joins rows from
/// before and after the CPU column would otherwise regress two different
/// quantities as one.
fn cost_clock(rows: &[Row]) -> CostClock {
    let mut timed = rows
        .iter()
        .filter(|row| CostClock::Wall.seconds(row).is_some())
        .peekable();
    if timed.peek().is_some() && timed.all(|row| CostClock::Cpu.seconds(row).is_some()) {
        CostClock::Cpu
    } else {
        CostClock::Wall
    }
}

/// CPU seconds this thread has used so far, where the platform can say.
///
/// A game is played from its first turn to its last on the thread that calls
/// `play_game`, so the difference of two readings is what the game cost
/// that thread. Unlike a wall clock it does not run while the thread is
/// stopped by a signal or waits for a core.
#[cfg(all(
    any(target_os = "macos", target_os = "linux"),
    target_pointer_width = "64"
))]
fn thread_cpu_seconds() -> Option<f64> {
    /// `struct timespec` on 64-bit macOS and Linux: two 64-bit integers.
    #[repr(C)]
    struct Timespec {
        seconds: i64,
        nanoseconds: i64,
    }
    extern "C" {
        fn clock_gettime(clock: std::ffi::c_int, time: *mut Timespec) -> std::ffi::c_int;
    }
    /// `CLOCK_THREAD_CPUTIME_ID` in each platform's `<time.h>`.
    const THREAD_CPU: std::ffi::c_int = if cfg!(target_os = "macos") { 16 } else { 3 };
    let mut time = Timespec {
        seconds: 0,
        nanoseconds: 0,
    };
    // SAFETY: `clock_gettime` writes one `timespec` through the pointer, which
    // is valid and exclusively ours for the call, and keeps nothing.
    let status = unsafe { clock_gettime(THREAD_CPU, &mut time) };
    (status == 0).then_some(time.seconds as f64 + time.nanoseconds as f64 * 1e-9)
}

#[cfg(not(all(
    any(target_os = "macos", target_os = "linux"),
    target_pointer_width = "64"
)))]
fn thread_cpu_seconds() -> Option<f64> {
    None
}

/// Estimate the incremental runtime cost of enabling every screened gene from
/// the screen rows that already exist. No heuristic is timed in its hot path
/// and no profiling-only game is required.
///
/// A game's timing is regressed on how many of its major seats had each gene
/// on, so the coefficient is the cost of enabling the gene for one major
/// seat, with one independent observation per game rather than `players`
/// duplicate timings.
///
/// `compute` is seconds per completed turn: it answers whether the simulation
/// does more work at the same game length. `time` is whole-game seconds: it
/// is the throughput impact operators actually pay, including a gene that
/// reaches the same victory in more or fewer turns. Both are read on one
/// clock, [`cost_clock`]: the game thread's CPU seconds when every timed game
/// carries them, else wall seconds.
fn estimate_costs(
    header: &Header,
    rows: &[Row],
    clock: CostClock,
) -> BTreeMap<String, CostEstimate> {
    let seats = Seats::of(header, rows);
    let width = seats.columns.len();
    // key -> (count of seats with each gene on, compute log, time log)
    let mut games: BTreeMap<GameKey, (Vec<f64>, f64, f64)> = BTreeMap::new();
    for ((row, signs), key) in seats.rows.iter().zip(seats.signs()).zip(&seats.clusters) {
        let Some(seconds) = clock.seconds(row) else {
            continue;
        };
        let game = games.entry(*key).or_insert_with(|| {
            (
                vec![0.0; width],
                (seconds / f64::from(row.turn)).ln(),
                seconds.ln(),
            )
        });
        for (count, sign) in game.0.iter_mut().zip(signs) {
            if *sign > 0.0 {
                *count += 1.0;
            }
        }
    }
    if games.is_empty() {
        return BTreeMap::new();
    }
    let counts: Vec<Vec<f64>> = games.values().map(|game| game.0.clone()).collect();
    let compute_y: Vec<f64> = games.values().map(|game| game.1).collect();
    let time_y: Vec<f64> = games.values().map(|game| game.2).collect();
    let effects = adjusted_cost_effects(&counts, &compute_y, &time_y);
    seats
        .columns
        .iter()
        .enumerate()
        .filter_map(|(column, &index)| {
            let ((compute_log_delta, compute_log_se), (time_log_delta, time_log_se)) =
                effects.get(column).copied().flatten()?;
            (compute_log_delta.is_finite()
                && compute_log_se.is_finite()
                && time_log_delta.is_finite()
                && time_log_se.is_finite())
            .then(|| {
                (
                    header.genes[index].clone(),
                    CostEstimate {
                        games: games.len(),
                        compute_log_delta,
                        compute_log_se,
                        time_log_delta,
                        time_log_se,
                    },
                )
            })
        })
        .collect()
}

/// A chronological replication tranche holds about this many seats — whole
/// games only, since the seats of one game share a winner and splitting them
/// across tranches would make the purported replications correlated. Twenty
/// thousand seats is the precision the old design's 10,000 seat pairs bought.
const REPRO_WINDOW_SEATS: usize = 20_000;
const REPRO_WINDOW_COUNT: usize = 3;

/// Subgroups publish marginal wins only. Fit the same clustered
/// contrast as the main table, without the joint fit or other outcomes.
struct WinEstimate {
    tag: String,
    n_on: usize,
    n_off: usize,
    win_delta: f64,
    win_se: f64,
}

impl WinEstimate {
    fn win_z(&self) -> f64 {
        win_z(self.win_delta, self.win_se)
    }
}

struct WinTable {
    seats: usize,
    games: usize,
    overall_win: f64,
    estimates: Vec<WinEstimate>,
}

fn win_table<'a>(header: &Header, rows: impl IntoIterator<Item = &'a Row>) -> WinTable {
    let seats = Seats::of(header, rows);
    let n = seats.rows.len();
    let estimates = seats
        .columns
        .iter()
        .enumerate()
        .map(|(column, &index)| {
            let gene = seats.column(column);
            let n_on = gene.design.iter().filter(|row| row[1] > 0.0).count();
            let (win_delta, win_se) = gene.contrast(&seats.wins);
            WinEstimate {
                tag: header.genes[index].clone(),
                n_on,
                n_off: n - n_on,
                win_delta,
                win_se,
            }
        })
        .collect();
    WinTable {
        seats: n,
        games: seats.games(),
        overall_win: seats.overall_win(),
        estimates,
    }
}

/// Split the newest data into non-overlapping, chronological replication
/// tranches. "Newest" is input order, deliberately, rather than the seed:
/// appended runs can use any disjoint seed range, while input order is what
/// "latest" means. A whole game moves as one unit, so the requested width is
/// approximate only when it would otherwise split a game.
fn reproducibility_tranches(
    header: &Header,
    rows: &[Row],
    window_seats: usize,
    window_count: usize,
) -> Vec<WinTable> {
    let k = header.genes.len();
    let mut grouped: BTreeMap<GameKey, (usize, Vec<&Row>)> = BTreeMap::new();
    for (ordinal, row) in rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.kind == "game" && row.genome.chars().count() == k)
    {
        let game = grouped.entry(row.game_key()).or_insert((0, Vec::new()));
        game.0 = game.0.max(ordinal);
        game.1.push(row);
    }
    let mut games: Vec<(usize, Vec<&Row>)> = grouped.into_values().collect();
    games.sort_by_key(|(ordinal, _)| *ordinal);

    let target = window_seats.max(1);
    let mut end = games.len();
    let mut tranches = Vec::new();
    while end > 0 && tranches.len() < window_count {
        let mut start = end;
        let mut count = 0usize;
        while start > 0 && count < target {
            start -= 1;
            count += games[start].1.len();
        }
        // Choose the closest boundary, but never create an empty window.
        if count > target {
            let without_first = count - games[start].1.len();
            if without_first > 0 && target - without_first < count - target {
                start += 1;
            }
        }
        let tranche_rows = games[start..end]
            .iter()
            .flat_map(|(_, seats)| seats.iter().copied());
        tranches.push(win_table(header, tranche_rows));
        end = start;
    }
    tranches
}

fn tranche_estimate<'a>(tranche: &'a WinTable, tag: &str) -> Option<&'a WinEstimate> {
    tranche
        .estimates
        .iter()
        .find(|estimate| estimate.tag == tag)
}

/// A compact table cell for one chronological win-rate replication tranche.
/// The effect is in percentage points and the z retains the window's
/// cluster-aware uncertainty rather than pretending the raw seat rows are
/// independent.
fn tranche_cell(tranche: Option<&WinTable>, tag: &str) -> String {
    match tranche.and_then(|tranche| tranche_estimate(tranche, tag)) {
        Some(estimate) => format!(
            "{:+.1}pp z{:+.2}",
            100.0 * estimate.win_delta,
            estimate.win_z()
        ),
        None => "—".to_string(),
    }
}

/// The family-wise 5% bar for `k` genes (Bonferroni, two-sided).
fn family_wise_z(k: usize) -> f64 {
    normal_quantile_upper(0.025 / k.max(1) as f64)
}

/// The |z| a reading needs before the run that produced it was powered to
/// find an effect that size.
///
/// [`POWER_FACTOR`] is 2.8 standard errors, so "the smallest Δ this run
/// resolves at 80% power" and "|z| = 2.8" are the same statement about the
/// same row. Anything below it is a difference the run could have missed.
const POWERED_Z: f64 = 2.8;

/// ⚠⚠ A VERDICT MUST NOT OUTRUN THE POWER THAT PRODUCED IT.
///
/// The bars below are significance bars: |z| ≥ 2 for a flag, the family-wise
/// bar for a starred one, both at α = 0.05. The run's own resolving power is a
/// different quantity — [`POWERED_Z`] standard errors — and it is the LARGER
/// of the two whenever a single gene is screened, because the family-wise bar
/// for one gene is 1.96.
///
/// So a row could read `HELPS **` while sitting below the smallest effect its
/// run was powered to detect, which is the regime where a significant estimate
/// is most likely to be an overestimate. That is not hypothetical:
/// `docs/gene_screens/fires/defensible-sites.json` was written on 2026-08-25
/// reading
///
/// ```text
/// win_delta_pp +42.9   win_resolves_pp 57.1   read "HELPS **"
/// ```
///
/// a forty-three point reading, a family-wise verdict, and a run that cannot
/// resolve anything under fifty-seven. #2465 taught the artifact to carry its
/// resolving power; this teaches the verdict to consult it.
///
/// Underpowered readings keep their flag and gain a word: `helps * (thin)`.
/// Nothing is suppressed — the difference is still real and still reported —
/// but no row can now assert a starred verdict the run could not support, and
/// `**` is reserved for readings that clear both bars.
fn read_column(win_z: f64, share_z: f64, family_z: f64) -> String {
    let word = |z: f64| -> Option<String> {
        let thin = z.abs() < POWERED_Z;
        let verdict = if z.abs() >= family_z && !thin {
            if z > 0.0 {
                "HELPS **"
            } else {
                "HURTS **"
            }
        } else if z.abs() >= 2.0 {
            if z > 0.0 {
                "helps *"
            } else {
                "hurts *"
            }
        } else {
            return None;
        };
        Some(if thin {
            format!("{verdict} (thin)")
        } else {
            verdict.to_string()
        })
    };
    match (word(win_z), word(share_z)) {
        (None, None) => "~".to_string(),
        (Some(win), None) => win,
        (None, Some(share)) => format!("share {share}"),
        (Some(win), Some(share)) => format!("{win} · share {share}"),
    }
}

/// One two-factor interaction between screened genes.
#[derive(Clone, Debug)]
struct Interaction {
    a: usize,
    b: usize,
    /// How much more gene `b` is worth when gene `a` is on (and symmetrically),
    /// on the outcome's own scale. `4γ` in the centred ±1 parameterisation.
    synergy: f64,
    se: f64,
}

impl Interaction {
    fn z(&self) -> f64 {
        if self.se > 0.0 && self.se.is_finite() {
            self.synergy / self.se
        } else {
            0.0
        }
    }
}

/// Every two-factor interaction, estimated marginally from the seats.
///
/// Write the outcome as `y = μ + Σβᵢzᵢ + Σγᵢⱼzᵢzⱼ` with `zᵢ` the ±1 gene sign
/// CENTRED on its draw probability (`sᵢ − (2pᵢ − 1)`), so that under the
/// independent draw every product `zᵢzⱼ` is uncorrelated with every main
/// effect and every other product in expectation. Each `γᵢⱼ` is then the
/// marginal regression of the centred outcome on `zᵢzⱼ`, errors clustered by
/// game. A hundred genes have 4,950 two-factor terms and no affordable run
/// fits them all at once, so the marginal estimate is what is affordable; what
/// it pays is variance, since every other interaction and the game's own
/// difficulty sit in the residual. The reported figure is `4γ`: **how much
/// more one gene is worth when the other is on**.
///
/// ⚠ Far noisier than the main effects from the same run. Read the
/// multiplicity bar, not the top row.
fn interactions(
    header: &Header,
    rows: &[Row],
    outcome: fn(&Row) -> f64,
) -> (Vec<Interaction>, usize) {
    let seats = Seats::of(header, rows);
    let n = seats.rows.len();
    // A product of two centred signs needs all four on/off cells populated
    // before its ratio estimate means anything; below a few dozen seats the
    // scan prints arithmetic, not evidence.
    if n < 30 {
        return (Vec::new(), n);
    }
    let probabilities = header.on_probabilities();
    let centres: Vec<f64> = seats
        .columns
        .iter()
        .map(|&i| 2.0 * probabilities[i] - 1.0)
        .collect();
    let y: Vec<f64> = seats.rows.iter().map(|row| outcome(row)).collect();
    let mean = y.iter().sum::<f64>() / n as f64;
    let centred: Vec<f64> = y.iter().map(|value| value - mean).collect();
    let width = seats.columns.len();
    let mut found = Vec::with_capacity(width * width / 2);
    for a in 0..width {
        for b in a + 1..width {
            let w: Vec<f64> = seats
                .signs()
                .map(|row| (row[a] - centres[a]) * (row[b] - centres[b]))
                .collect();
            let ww: f64 = w.iter().map(|x| x * x).sum();
            if ww <= 0.0 {
                continue;
            }
            let gamma = w.iter().zip(&centred).map(|(x, y)| x * y).sum::<f64>() / ww;
            // Cluster-robust error of the ratio estimator: each game's score
            // summed whole before squaring.
            let mut scores: BTreeMap<GameKey, f64> = BTreeMap::new();
            for ((x, y), key) in w.iter().zip(&centred).zip(&seats.clusters) {
                *scores.entry(*key).or_insert(0.0) += x * (y - gamma * x);
            }
            let se = scores.values().map(|s| s * s).sum::<f64>().sqrt() / ww;
            found.push(Interaction {
                a,
                b,
                synergy: 4.0 * gamma,
                se: 4.0 * se,
            });
        }
    }
    (found, n)
}

/// Print the strongest two-factor interactions on one outcome.
fn print_interactions(
    header: &Header,
    rows: &[Row],
    label: &str,
    scale: f64,
    unit: &str,
    outcome: fn(&Row) -> f64,
    top: usize,
) {
    let (mut found, seats) = interactions(header, rows, outcome);
    if found.is_empty() {
        println!("\ninteractions ({label}): not enough seats");
        return;
    }
    let screened = header.screened_mask();
    let names: Vec<&String> = header
        .genes
        .iter()
        .zip(screened)
        .filter(|(_, screened)| *screened)
        .map(|(gene, _)| gene)
        .collect();
    let tests = found.len();
    let family_z = normal_quantile_upper(0.025 / tests as f64);
    found.sort_by(|a, b| b.z().abs().total_cmp(&a.z().abs()));
    let flagged = found.iter().filter(|row| row.z().abs() >= family_z).count();
    // ⚠ THE COUNT AT |z|≥2 IS THE ONLY HONEST HEADLINE HERE, and it is a
    // count against an expectation, not a list of exciting rows. 4,950 tests
    // throw ~225 flags at |z|≥2 with nothing whatever going on, so a table
    // that printed its top twelve without this line would read as twelve
    // findings every single time it was run — including on pure noise.
    let loose = found.iter().filter(|row| row.z().abs() >= 2.0).count();
    let expected_loose = tests as f64 * 0.0455;
    println!(
        "\ntwo-factor interactions on {label} · {seats} seats · {tests} gene pairs tested · \
         {loose} at |z|≥2 against {expected_loose:.0} expected by chance · \
         {flagged} past the family-wise bar |z|≥{family_z:.2} against {:.2} expected{}",
        0.05,
        if loose as f64 <= expected_loose && flagged == 0 {
            " ⇒ THIS LAYER IS INDISTINGUISHABLE FROM NOISE at this size; the rows below are the loudest noise, not findings"
        } else {
            ""
        }
    );
    println!(
        "estimated marginally from the same seats as the main table; the figure is how much more \
         one gene is worth when the other is on"
    );
    println!(
        "\n{:<28} {:<28} {:>10} {:>8} {:>7}  read",
        "gene", "with", "synergy", "±se", "z"
    );
    for row in found.iter().take(top) {
        let z = row.z();
        let read = if z.abs() >= family_z {
            if z > 0.0 {
                "SYNERGY **"
            } else {
                "ANTAGONISM **"
            }
        } else if z.abs() >= 2.0 {
            if z > 0.0 {
                "synergy *"
            } else {
                "antagonism *"
            }
        } else {
            "~"
        };
        println!(
            "{:<28} {:<28} {:>+9.2}{unit} {:>7.2} {:>+7.2}  {}",
            names[row.a],
            names[row.b],
            scale * row.synergy,
            scale * row.se,
            z,
            read
        );
    }
    if tests > top {
        println!("… {} weaker pairs not shown (--top N)", tests - top);
    }
}

/// Both renderings use one fit. Preserve the header order for JSON
/// while the printed table ranks its own copy by effect.
struct ScreenAnalysis {
    estimates: Estimates,
    clock: CostClock,
    costs: BTreeMap<String, CostEstimate>,
    tranches: Vec<WinTable>,
    families: Vec<FamilyEstimate>,
}

impl ScreenAnalysis {
    fn new(header: &Header, rows: &[Row]) -> Self {
        let clock = cost_clock(rows);
        Self {
            estimates: estimate(header, rows),
            clock,
            costs: estimate_costs(header, rows, clock),
            tranches: reproducibility_tranches(
                header,
                rows,
                REPRO_WINDOW_SEATS,
                REPRO_WINDOW_COUNT,
            ),
            families: estimate_families(header, rows),
        }
    }
}

fn print_table(header: &Header, rows: &[Row], analysis: &ScreenAnalysis) {
    let ScreenAnalysis {
        estimates,
        clock,
        costs,
        tranches,
        families,
    } = analysis;
    println!(
        "\ngene screen · {} seats in {} games · {}p {}x{} {} · {} · {} turns · {} city-states · {} · {} · design {}",
        estimates.seats,
        estimates.games,
        header.players,
        header.width,
        header.height,
        header.map,
        header.speed,
        header.turns,
        header.city_states,
        if header.randomize_civs {
            "shuffled civs"
        } else {
            "stock-seated civs"
        },
        if header.victories.is_empty()
            || header.victories.split(',').count() == civvis::game::VictoryConditions::NAMES.len()
        {
            "all lanes".to_string()
        } else {
            format!("lanes {}", header.victories)
        },
        header.design
    );
    println!("{}", build_line(header));
    println!("{}", field_line(header));
    println!("{}", mask_line(header));
    println!("{}", difficulty_line(header));
    println!("{}", rivals_line(header));
    println!("{}", completeness_line(header, estimates.seats));
    println!(
        "a seat overall: win {:.1}% (chance {:.1}%) · score share {:.1}% (equal share {:.1}%)",
        100.0 * estimates.overall_win,
        100.0 / header.players as f64,
        100.0 * estimates.overall_share,
        100.0 / header.players as f64
    );
    if header.design == "independent" {
        let screened = header.screened_mask();
        let mut by_p: BTreeMap<String, usize> = BTreeMap::new();
        for (p, &s) in header.prior.iter().zip(&screened) {
            if s {
                *by_p.entry(format!("{:.2}", p)).or_default() += 1;
            }
        }
        println!(
            "draw: every seat's genome independent, genes on at p = {}; Δ is the seats-on against \
             seats-off difference, errors clustered by game; adjΔpp is the OLS over every screened gene",
            by_p
                .iter()
                .map(|(p, n)| format!("{p}×{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    {
        // The regime, so a table is never read without knowing what decided
        // its games: two thirds of native 4p games end by conversion before
        // a siege can matter, and that is visible only here.
        let screened_rows: Vec<&Row> = rows.iter().filter(|row| row.kind == "game").collect();
        let mut census: BTreeMap<&str, (usize, Vec<u32>)> = BTreeMap::new();
        for row in &screened_rows {
            let entry = census
                .entry(row.victory.as_str())
                .or_insert((0, Vec::new()));
            entry.0 += 1;
            entry.1.push(row.turn);
        }
        let mut kinds: Vec<_> = census.into_iter().collect();
        kinds.sort_by_key(|kind| std::cmp::Reverse(kind.1 .0));
        let parts: Vec<String> = kinds
            .iter()
            .map(|(kind, (count, turns))| {
                let mut turns = turns.clone();
                turns.sort_unstable();
                format!(
                    "{} {} ({:.0}%, median t{})",
                    if kind.is_empty() { "unfinished" } else { kind },
                    count,
                    100.0 * *count as f64 / screened_rows.len().max(1) as f64,
                    turns[turns.len() / 2]
                )
            })
            .collect();
        if !parts.is_empty() {
            println!("how the games ended (by seat): {}", parts.join(" · "));
        }
        print_drift_meter(rows);
        // ⭐ THE TWO LANES THE LIVE SEAT ACTUALLY LOSES TO. Printed whenever
        // the rows carry the fields, fieldless or contested, so the standard
        // screen's own answer to "was anybody even racing?" is visible beside
        // the contested one instead of having to be argued.
        let instrumented = screened_rows
            .iter()
            .any(|row| row.dvp > 0 || row.rival_dvp > 0 || row.tourists > 0 || row.domestic > 0);
        if instrumented && !screened_rows.is_empty() {
            let n = screened_rows.len() as f64;
            let mean =
                |f: fn(&Row) -> i64| screened_rows.iter().map(|row| f(row) as f64).sum::<f64>() / n;
            let best =
                |f: fn(&Row) -> i64| screened_rows.iter().map(|row| f(row)).max().unwrap_or(0);
            let share = |f: fn(&Row) -> bool| {
                100.0 * screened_rows.iter().filter(|row| f(row)).count() as f64 / n
            };
            println!(
                "the contested lanes: DVP own {:.1} (best {}) · best rival {:.1} (best {}) of the {} a \
                 diplomatic victory needs — somebody held all {} in {:.0}% of seats · visiting \
                 tourists own {:.0}, best rival {:.0}, against this seat's own {:.0} domestic \
                 (the bar a culture victory has to clear)",
                mean(|row| row.dvp),
                best(|row| row.dvp),
                mean(|row| row.rival_dvp),
                best(|row| row.rival_dvp),
                DIPLOMATIC_VICTORY_POINTS,
                DIPLOMATIC_VICTORY_POINTS,
                share(|row| row.dvp >= DIPLOMATIC_VICTORY_POINTS
                    || row.rival_dvp >= DIPLOMATIC_VICTORY_POINTS),
                mean(|row| row.tourists),
                mean(|row| row.rival_tourists),
                mean(|row| row.domestic),
            );
            println!(
                "  what a denial gene has to reduce: {:.1}% of measured seats lost to a rival's \
                 DIPLOMATIC victory, {:.1}% to a rival's CULTURE victory, {:.1}% to a rival's \
                 religion, and {:.1}% won something themselves",
                share(|row| lost_to(row, "diplomatic")),
                share(|row| lost_to(row, "culture")),
                share(|row| lost_to(row, "religious")),
                share(|row| row.win),
            );
        }
    }
    {
        // The religion census: how a seat stood in the race that decides so
        // many of these games. Printed only when the rows carry it, so a file
        // written before the instrumentation still analyses.
        let played: Vec<&Row> = rows.iter().filter(|row| row.kind == "game").collect();
        let instrumented = played
            .iter()
            .any(|row| row.founded_religion || row.faith > 0.0 || row.techs > 0);
        if instrumented && !played.is_empty() {
            let n = played.len() as f64;
            let founded = played.iter().filter(|row| row.founded_religion).count();
            let lost_to_faith: Vec<&&Row> = played
                .iter()
                .filter(|row| !row.win && row.victory == "religious")
                .collect();
            let mean = |rows: &[&&Row], f: fn(&Row) -> f64| {
                if rows.is_empty() {
                    0.0
                } else {
                    rows.iter().map(|row| f(row)).sum::<f64>() / rows.len() as f64
                }
            };
            println!(
                "religion census: founded a faith in {:.0}% of seats · inquisition launched in {:.0}% · \
                 own cities under a foreign faith at the end {:.1} of {:.1} · faith left banked {:.0}",
                100.0 * founded as f64 / n,
                100.0 * played.iter().filter(|row| row.inquisition).count() as f64 / n,
                played.iter().map(|row| row.foreign_faith_cities as f64).sum::<f64>() / n,
                played.iter().map(|row| row.cities as f64).sum::<f64>() / n,
                played.iter().map(|row| row.faith).sum::<f64>() / n,
            );
            if !lost_to_faith.is_empty() {
                println!(
                    "  of the {} seats lost to a rival's religion: {:.0}% had founded one of our own, \
                     {:.1} of {:.1} cities had flipped, {:.0} faith was still banked",
                    lost_to_faith.len(),
                    100.0
                        * lost_to_faith
                            .iter()
                            .filter(|row| row.founded_religion)
                            .count() as f64
                        / lost_to_faith.len() as f64,
                    mean(&lost_to_faith, |row| row.foreign_faith_cities as f64),
                    mean(&lost_to_faith, |row| row.cities as f64),
                    mean(&lost_to_faith, |row| row.faith),
                );
            }
        }
    }
    {
        // ★ The wonder census. `Game::score_parts` pays 15 points a wonder, the
        // densest line of a tally that decides three quarters of these games,
        // and the `Item::Wonder` arm refuses one unless a narrow set of gates
        // opens. This says whether a seat ever built one — the actuation
        // question — and is printed only when the rows carry the field.
        let played: Vec<&Row> = rows.iter().filter(|row| row.kind == "game").collect();
        if played.iter().any(|row| row.wonders > 0) {
            let n = played.len() as f64;
            let built = played.iter().filter(|row| row.wonders > 0).count();
            let total: usize = played.iter().map(|row| row.wonders).sum();
            let mut by_civ: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
            for row in &played {
                let entry = by_civ.entry(row.civ.as_str()).or_default();
                entry.0 += 1;
                entry.1 += row.wonders;
            }
            let civs = by_civ
                .iter()
                .filter(|(civ, _)| !civ.is_empty())
                .map(|(civ, (seats, wonders))| {
                    format!("{civ} {:.2}", *wonders as f64 / (*seats).max(1) as f64)
                })
                .collect::<Vec<_>>()
                .join(" · ");
            println!(
                "wonder census: {:.1}% of seats finished a wonder · {:.2} a seat · {:.0} tally points a seat",
                100.0 * built as f64 / n.max(1.0),
                total as f64 / n.max(1.0),
                15.0 * total as f64 / n.max(1.0),
            );
            if !civs.is_empty() {
                println!("  wonders per seat by civilization: {civs}");
            }
        }
    }
    let mut genes = estimates.genes.clone();
    if genes.is_empty() {
        print_rival_mix(header, rows);
        println!("no screened genes with seats");
        return;
    }
    let tranche_sizes = tranches
        .iter()
        .enumerate()
        .map(|(index, tranche)| {
            let label = match index {
                0 => "latest",
                1 => "previous",
                _ => "earlier",
            };
            format!("{label}={} seats/{} games", tranche.seats, tranche.games)
        })
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "reproducibility windows (newest first): {tranche_sizes}; target {REPRO_WINDOW_SEATS} seats each, \
         rounded only to keep every game whole"
    );
    let k = genes.len();
    let family_z = family_wise_z(k);
    let median_se = {
        let mut ses: Vec<f64> = genes
            .iter()
            .map(|e| e.win_se)
            .filter(|se| se.is_finite())
            .collect();
        ses.sort_by(|a, b| a.total_cmp(b));
        ses.get(ses.len() / 2).copied().unwrap_or(f64::INFINITY)
    };
    let median_share_se = {
        let mut ses: Vec<f64> = genes
            .iter()
            .map(|e| e.share_se)
            .filter(|se| se.is_finite())
            .collect();
        ses.sort_by(|a, b| a.total_cmp(b));
        ses.get(ses.len() / 2).copied().unwrap_or(f64::INFINITY)
    };
    println!(
        "resolution: {} genes; this run resolves a win Δ of ±{:.1} pp (share Δ ±{:.2} pp) at 80% power; \
         |z|≥2 flags ~{:.1} genes by chance, family-wise 5% bar is |z|≥{:.2}",
        k,
        POWER_FACTOR * median_se,
        POWER_FACTOR * median_share_se,
        k as f64 * 0.0455,
        family_z
    );
    let adjusted_shown = genes.iter().any(|e| e.adjusted.is_some());
    if !adjusted_shown {
        println!(
            "adjusted column needs at least {} seats (genes+11) — showing marginal estimates only",
            k + 11
        );
    }
    genes.sort_by(|a, b| b.win_z().total_cmp(&a.win_z()));
    println!(
        "\n{:<28} {:>13} {:>6} {:>6} {:>16} {:>16} {:>16} {:>15} {:>6}  {:>8} {:>6}  {:>9}  {:>16} {:>16}  read",
        "gene",
        "on n/off n",
        "on%",
        "off%",
        "latest 20k",
        "previous 20k",
        "earlier 20k",
        "all 95% CI",
        "z",
        "shareΔ",
        "z",
        "adjΔpp",
        "compute cost",
        "time cost"
    );
    for e in &genes {
        let z = e.win_z();
        let read = read_column(z, e.share_z(), family_z);
        let adjusted = match e.adjusted {
            Some((effect, se)) => format!("{:+.1}±{:.1}", 100.0 * effect, 100.0 * se),
            None => "-".to_string(),
        };
        let count = format!("{}/{}", e.n_on, e.n_off);
        let latest = tranche_cell(tranches.first(), &e.tag);
        let previous = tranche_cell(tranches.get(1), &e.tag);
        let earlier = tranche_cell(tranches.get(2), &e.tag);
        let (compute_cost, time_cost) = match costs.get(&e.tag) {
            Some(cost) => (
                format!("{:+.2}±{:.2}%", cost.compute_pct(), cost.compute_se_pct()),
                format!("{:+.2}±{:.2}%", cost.time_pct(), cost.time_se_pct()),
            ),
            None => ("-".to_string(), "-".to_string()),
        };
        println!(
            "{:<28} {:>13} {:>5.1}% {:>5.1}% {:>16} {:>16} {:>16} [{:>+6.1},{:>+6.1}] {:>+6.2}  {:>+7.2}pp {:>+6.2}  {:>9}  {:>16} {:>16}  {}",
            e.tag,
            count,
            100.0 * e.win_on,
            100.0 * e.win_off,
            latest,
            previous,
            earlier,
            100.0 * (e.win_delta - 1.96 * e.win_se),
            100.0 * (e.win_delta + 1.96 * e.win_se),
            z,
            100.0 * e.share_delta,
            e.share_z(),
            adjusted,
            compute_cost,
            time_cost,
            read
        );
    }
    // Decisiveness (`docs/COMMITMENTS.md`), only for rows that carry the
    // ledger: the genes that most change how many decisions complete and
    // how many committed turns are forgotten.
    if genes
        .iter()
        .any(|e| e.done_se > 0.0 && e.done_se.is_finite())
    {
        println!(
            "\n{:<28} {:>14} {:>7}  {:>14} {:>7}",
            "decisiveness", "doneΔpp", "z", "forgottenΔpp", "z"
        );
        let mut by_forgotten: Vec<&GeneEstimate> = genes.iter().collect();
        by_forgotten.sort_by(|a, b| {
            let za = if a.forgotten_se > 0.0 {
                a.forgotten_delta / a.forgotten_se
            } else {
                0.0
            };
            let zb = if b.forgotten_se > 0.0 {
                b.forgotten_delta / b.forgotten_se
            } else {
                0.0
            };
            za.abs().total_cmp(&zb.abs()).reverse()
        });
        for e in by_forgotten {
            let z = |delta: f64, se: f64| {
                if se > 0.0 && se.is_finite() {
                    delta / se
                } else {
                    0.0
                }
            };
            println!(
                "{:<28} {:>+7.2}±{:<5.2} {:>+7.2}  {:>+7.2}±{:<5.2} {:>+7.2}",
                e.tag,
                100.0 * e.done_delta,
                100.0 * e.done_se,
                z(e.done_delta, e.done_se),
                100.0 * e.forgotten_delta,
                100.0 * e.forgotten_se,
                z(e.forgotten_delta, e.forgotten_se),
            );
        }
    }
    // ⭐ Science pace, only for rows that carry it: the genes that most
    // change how many techs a seat knows at the Standard-turn-150 mark, with
    // the end-of-game tech count and science per turn beside them.
    if genes.iter().any(|e| e.techs_150.is_some()) {
        println!(
            "\n{:<28} {:>14} {:>7}  {:>14} {:>7}  {:>14} {:>7}",
            "science pace", "techs@150Δ", "z", "techs@endΔ", "z", "science/turnΔ", "z"
        );
        let mut by_pace: Vec<&GeneEstimate> = genes.iter().collect();
        by_pace.sort_by(|a, b| {
            pace_abs_z(a.techs_150)
                .total_cmp(&pace_abs_z(b.techs_150))
                .reverse()
        });
        for e in by_pace {
            println!(
                "{:<28} {}  {}  {}",
                e.tag,
                pace_cell(e.techs_150),
                pace_cell(e.techs_end),
                pace_cell(e.science_end)
            );
        }
        println!(
            "science pace cells are seats-on minus seats-off in techs (or science per turn) ± one \
             clustered standard error, then z; techs@150 is the count at the Standard-turn-150 \
             mark on this batch's clock (`SCIENCE_PACE_STANDARD_TURN`)"
        );
    }
    // ⭐ Boosted share, only for rows that carry the census: the genes that
    // most change how much of the tree a seat researched with a boost in
    // hand — the read that says whether a boost gene's plan fired at all.
    if genes.iter().any(|e| e.techs_boosted_share.is_some()) {
        println!(
            "\n{:<28} {:>14} {:>7}  {:>14} {:>7}",
            "boosted share", "techs boostedΔ", "z", "civics inspiredΔ", "z"
        );
        let mut by_share: Vec<&GeneEstimate> = genes.iter().collect();
        by_share.sort_by(|a, b| {
            pace_abs_z(a.techs_boosted_share)
                .total_cmp(&pace_abs_z(b.techs_boosted_share))
                .reverse()
        });
        for e in by_share {
            println!(
                "{:<28} {}  {}",
                e.tag,
                pace_cell(e.techs_boosted_share),
                pace_cell(e.civics_inspired_share)
            );
        }
        println!(
            "boosted share cells are seats-on minus seats-off in points of the seat's researched \
             techs (adopted civics) that arrived boosted, ± one clustered standard error, then z"
        );
    }
    println!(
        "\n`*` = |z|≥2 (a screen flag, ~1 in 22 by chance); `**` = past the family-wise bar; the read \
         column names the win Δ first and the score-share Δ when it says more. `~` = unresolved at \
         this size, NOT no effect. Each 20k cell is that window's win Δpp / clustered z; on% minus \
         off% is the win Δ. shareΔ is the score-share Δ in points; adjΔpp is the OLS win Δ over \
         every screened gene at once. Cost cells are percent change per enabled major seat ± one \
         standard error. Compute is {unit} per completed turn, time is whole-game {unit}, \
         and positive is slower.",
        unit = clock.unit()
    );
    unit_ledger::print(&genes);
    edge_ledger::print(&genes, rows);
    print_families(families);
    print_victory_masks(header, rows);
    print_difficulty_rungs(header, rows);
    print_rival_mix(header, rows);
}

/// The family tables: for every versioned gene, what each level did and
/// whether each version beats `off` and the version before it.
fn print_families(families: &[FamilyEstimate]) {
    if families.is_empty() {
        return;
    }
    println!(
        "\nversioned genes · a seat plays at most one version of a family; every contrast is \
         seats-on-b against seats-on-a, errors clustered by game"
    );
    for family in families {
        let cells = family
            .cells
            .iter()
            .map(|cell| {
                format!(
                    "{} {} seats win {:.1}% share {:.1}%",
                    cell.label,
                    cell.seats,
                    100.0 * cell.win,
                    100.0 * cell.share
                )
            })
            .collect::<Vec<_>>()
            .join(" · ");
        println!("\n{}: {}", family.base, cells);
        for contrast in &family.contrasts {
            println!(
                "  {} − {}: win {:+.1} pp ± {:.1} (z {:+.2}) · share {:+.2} pp (z {:+.2})",
                contrast.b,
                contrast.a,
                100.0 * contrast.win_delta,
                100.0 * contrast.win_se,
                contrast.win_z(),
                100.0 * contrast.share_delta,
                contrast.share_z()
            );
        }
    }
    println!(
        "\nan improvement improves when its \"against the version before it\" contrast is \
         positive on the win axis and it also beats off; the ledger keeps one version of a \
         family on — the best by tracked wins — and never two, and the draw plays that best \
         version {:.0}% of the time the family is on, the rest sharing the remaining {:.0}%",
        100.0 * BEST_VERSION_SHARE,
        100.0 * (1.0 - BEST_VERSION_SHARE)
    );
}

/// One gene's contrast split by the civilization the seat played — the
/// subgroup the marginal table averages away: a flag can be worth nothing on
/// average and still be a real strategy for one civilization, or the reverse.
/// Errors cluster by game as everywhere else.
fn print_by_civ(header: &Header, rows: &[Row], tag: &str) {
    let Some(index) = header.genes.iter().position(|gene| gene == tag) else {
        println!("\nby-civ: {tag:?} is not a gene in this file's header");
        return;
    };
    if !header.screened.iter().any(|gene| gene == tag) {
        println!("\nby-civ: {tag:?} was not screened in this file");
        return;
    }
    let k = header.genes.len();
    let mut by_civ: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    let mut unlabelled = 0usize;
    for row in rows
        .iter()
        .filter(|row| row.kind == "game" && row.genome.chars().count() == k)
    {
        if row.civ.is_empty() {
            unlabelled += 1;
            continue;
        }
        by_civ.entry(row.civ.as_str()).or_default().push(row);
    }
    if unlabelled > 0 {
        println!(
            "\nby-civ: {unlabelled} seats have no civ on their rows (written before the field existed) and are left out"
        );
    }
    if by_civ.is_empty() {
        println!("\nby-civ: no labelled seats");
        return;
    }
    let civs = by_civ.len();
    let family_z = normal_quantile_upper(0.025 / civs as f64);
    println!(
        "\n{tag} by civilization · {} civs · family-wise 5% bar |z|≥{family_z:.2} (a subgroup scan: treat a flag as where to point a run, not a finding)",
        civs
    );
    println!(
        "{:<16} {:>6} {:>7} {:>15} {:>6}  {:>8} {:>6}  read",
        "civ", "seats", "Δpp", "95% CI", "z", "shareΔ", "z"
    );
    let mut table: Vec<(&str, usize, f64, f64, f64, f64)> = by_civ
        .iter()
        .map(|(civ, seats)| {
            let design = seats
                .iter()
                .map(|row| {
                    [
                        1.0,
                        if seat_fit::enabled(&row.genome, k, index) {
                            1.0
                        } else {
                            -1.0
                        },
                    ]
                })
                .collect();
            let clusters: Vec<GameKey> = seats.iter().map(|row| row.game_key()).collect();
            let column = GeneColumn::new(design, cluster_groups(&clusters));
            let wins: Vec<f64> = seats
                .iter()
                .map(|row| f64::from(u8::from(row.win)))
                .collect();
            let shares: Vec<f64> = seats.iter().map(|row| row.score_share).collect();
            let contrast = |y: &[f64]| match column.slope(y) {
                Some((slope, error)) => (2.0 * slope, 2.0 * error),
                None => (0.0, f64::INFINITY),
            };
            let (wd, wse) = contrast(&wins);
            let (sd, sse) = contrast(&shares);
            (
                *civ,
                seats.len(),
                wd,
                wse,
                sd,
                if sse > 0.0 && sse.is_finite() {
                    sd / sse
                } else {
                    0.0
                },
            )
        })
        .collect();
    table.sort_by(|a, b| {
        let za = if a.3 > 0.0 && a.3.is_finite() {
            a.2 / a.3
        } else {
            0.0
        };
        let zb = if b.3 > 0.0 && b.3.is_finite() {
            b.2 / b.3
        } else {
            0.0
        };
        zb.total_cmp(&za)
    });
    for (civ, seats, wd, wse, sd, sz) in table {
        let z = if wse > 0.0 && wse.is_finite() {
            wd / wse
        } else {
            0.0
        };
        println!(
            "{:<16} {:>6} {:>+7.1} [{:>+6.1},{:>+6.1}] {:>+6.2}  {:>+7.2}pp {:>+6.2}  {}",
            civ,
            seats,
            100.0 * wd,
            100.0 * (wd - 1.96 * wse),
            100.0 * (wd + 1.96 * wse),
            z,
            100.0 * sd,
            sz,
            read_column(z, sz, family_z)
        );
    }
}

/// The analysis as data: one object per screened gene with the numbers the
/// table prints, plus the profile. `tools/genes.py` reads this to
/// build `docs/gene_ledger.json` and the generated Rust table, so the
/// deployment genome is derived from the screens rather than typed in.
/// Two-sided 80% power at α = 0.05 needs about 2.8 standard errors, and the
/// estimates here are proportions, so a percentage-point figure is 280 × SE.
///
/// ⚠⚠ THIS NUMBER IS WHY A SIX-GAME PROBE CANNOT PRICE A GENE, AND UNTIL
/// 2026-08-25 IT LIVED ONLY IN THE TERMINAL. A twelve-game single-gene probe
/// resolves a win Δ of about **±28.6 pp**; the ninety-game nine-gene screen
/// beside it resolves **±10.3 pp**. Nine genes probed at twelve games read
/// between +22.2 and −21.1 pp and every one of those readings was inside its
/// own run's noise. Re-measured together at 540 seats, eight of the nine came
/// back indistinguishable from zero — `conversion-majority-alarm` from +22.2
/// to +0.2, `diplomatic-lane-forecast` from +18.5 to −0.8.
///
/// `docs/gene_screens/fires/*.json` recorded the point estimates and not this,
/// so a committed probe carried a Δ with nothing beside it saying whether the
/// run could have resolved it. Now it carries both.
fn resolving_power(standard_error: f64) -> Option<f64> {
    standard_error
        .is_finite()
        .then_some(POWER_FACTOR * standard_error)
}

/// A science-pace z: zero when the error is missing or infinite, so the row
/// reads as unresolved rather than as exact.
fn pace_z(diff: f64, se: f64) -> f64 {
    if se > 0.0 && se.is_finite() {
        diff / se
    } else {
        0.0
    }
}

fn pace_abs_z(estimate: Option<(f64, f64)>) -> f64 {
    estimate.map_or(0.0, |(diff, se)| pace_z(diff, se).abs())
}

/// One printed science-pace cell: `Δ±se z`, or dashes for rows without it.
fn pace_cell(estimate: Option<(f64, f64)>) -> String {
    match estimate {
        Some((diff, se)) => format!("{:>+7.2}±{:<6.2} {:>+7.2}", diff, se, pace_z(diff, se)),
        None => format!("{:>14} {:>7}", "-", "-"),
    }
}

/// One science-pace contrast as the analysis JSON carries it
/// (`science_pace`, `techs_end`, `science_end`): `null` for a file whose rows
/// predate the field, else the on−off Δ, its clustered standard error, z, and
/// the two arms behind it — the same seats the win column counts.
fn pace_json(estimate: Option<(f64, f64)>, n_on: usize, n_off: usize) -> serde_json::Value {
    match estimate {
        Some((diff, se)) => serde_json::json!({
            "diff": diff,
            "se": se,
            "z": pace_z(diff, se),
            "n_on": n_on,
            "n_off": n_off,
        }),
        None => serde_json::Value::Null,
    }
}

/// The median standard error across the screened genes, which is what the
/// printed `resolution:` line reports for the run as a whole.
fn median_win_se(genes: &[GeneEstimate]) -> f64 {
    median_se(genes.iter().map(|gene| gene.win_se))
}

fn median_share_se(genes: &[GeneEstimate]) -> f64 {
    median_se(genes.iter().map(|gene| gene.share_se))
}

fn median_se(values: impl Iterator<Item = f64>) -> f64 {
    let mut finite: Vec<f64> = values.filter(|se| se.is_finite()).collect();
    finite.sort_by(|left, right| left.total_cmp(right));
    finite
        .get(finite.len() / 2)
        .copied()
        .unwrap_or(f64::INFINITY)
}

fn write_json_summary(path: &str, header: &Header, rows: &[Row], analysis: &ScreenAnalysis) {
    let ScreenAnalysis {
        estimates,
        clock,
        costs,
        tranches,
        families,
    } = analysis;
    let family_z = family_wise_z(estimates.genes.len());
    let genes: Vec<serde_json::Value> = estimates
        .genes
        .iter()
        .map(|e| {
            let cost = costs.get(&e.tag);
            let win_tranches: Vec<serde_json::Value> = tranches
                .iter()
                .enumerate()
                .filter_map(|(index, tranche)| {
                    let estimate = tranche_estimate(tranche, &e.tag)?;
                    Some(serde_json::json!({
                        "position": match index {
                            0 => "latest",
                            1 => "previous",
                            _ => "earlier",
                        },
                        "seats": estimate.n_on + estimate.n_off,
                        "games": tranche.games,
                        "win_delta_pp": 100.0 * estimate.win_delta,
                        "win_se_pp": 100.0 * estimate.win_se,
                        "win_z": estimate.win_z(),
                    }))
                })
                .collect();
            serde_json::json!({
                "tag": e.tag,
                "seats": e.seats(),
                "n_on": e.n_on,
                "n_off": e.n_off,
                "win_on": e.win_on,
                "win_off": e.win_off,
                "win_delta_pp": 100.0 * e.win_delta,
                "win_se_pp": 100.0 * e.win_se,
                "win_z": e.win_z(),
                // ⚠⚠ THE POINT ESTIMATE ABOVE MUST NOT TRAVEL WITHOUT THIS.
                // The smallest win Δ this row could have resolved at 80%
                // power. A `win_delta_pp` smaller than its own
                // `win_resolves_pp` is inside the noise of the run that
                // produced it, whatever its sign and however many blocks
                // agree on that sign. See `POWER_FACTOR`.
                "win_resolves_pp": resolving_power(e.win_se),
                "share_delta_pp": 100.0 * e.share_delta,
                "share_se_pp": 100.0 * e.share_se,
                "share_z": e.share_z(),
                "share_resolves_pp": resolving_power(e.share_se),
                // Decisiveness, `docs/COMMITMENTS.md`: decisions completed
                // and commitment-turns forgotten, on − off, in points.
                "done_delta_pp": 100.0 * e.done_delta,
                "done_se_pp": 100.0 * e.done_se,
                "forgotten_delta_pp": 100.0 * e.forgotten_delta,
                "forgotten_se_pp": 100.0 * e.forgotten_se,
                // ⭐ Science pace: on − off Δ in techs (or science per
                // turn), errors clustered by game; null for a file whose rows
                // predate the field, never a Δ of zero.
                "science_pace": pace_json(e.techs_150, e.n_on, e.n_off),
                "techs_end": pace_json(e.techs_end, e.n_on, e.n_off),
                "science_end": pace_json(e.science_end, e.n_on, e.n_off),
                // ⭐ Boosted share: on − off Δ in points of the researched
                // techs (adopted civics) that arrived boosted; null for a
                // file whose rows predate the census, never a Δ of zero.
                "techs_boosted_share_pp": pace_json(e.techs_boosted_share, e.n_on, e.n_off),
                "civics_inspired_share_pp": pace_json(e.civics_inspired_share, e.n_on, e.n_off),
                // ⭐ The city and unit ledgers: on − off Δ per column; null
                // where the rows predate it.
                "unit_ledger": unit_ledger::json(e),
                // ⭐ The edge ledger's blow counts: on − off Δ per column;
                // null where the rows predate it.
                "edge_ledger": edge_ledger::json(e),
                "adjusted_pp": e.adjusted.map(|(b, _)| 100.0 * b),
                "adjusted_se_pp": e.adjusted.map(|(_, se)| 100.0 * se),
                "read": read_column(e.win_z(), e.share_z(), family_z),
                "win_tranches": win_tranches,
                "cost_games": cost.map(|c| c.games),
                "compute_cost_pct": cost.map(CostEstimate::compute_pct),
                "compute_cost_se_pct": cost.map(CostEstimate::compute_se_pct),
                "time_cost_pct": cost.map(CostEstimate::time_pct),
                "time_cost_se_pct": cost.map(CostEstimate::time_se_pct),
            })
        })
        .collect();
    let intended = header.batch.intended_seats();
    let summary = serde_json::json!({
        "kind": "gene_screen_analysis",
        "profile": header,
        // ⭐ `standard` is THE screen; anything else is a probe, and
        // `tools/genes.py` refuses it as a source.
        "shape": shape_of(header),
        // ⭐ INTENDED AGAINST ACTUAL. The target was written into the header
        // before the first game finished, so a batch that stopped early is a
        // partial screen in its own artefact rather than an unmarked one. A
        // file written before 2026-08-23 carries nulls here, which is the
        // honest answer: nothing was pre-registered, so nothing can be read
        // against it.
        "batch": {
            "target_games": (header.batch.target_games > 0).then_some(header.batch.target_games),
            "target_seats": (intended > 0).then_some(intended),
            "complete_seats": estimates.seats,
            "complete_games": estimates.games,
            "completion": (intended > 0).then(|| estimates.seats as f64 / intended as f64),
            "partial": (intended > 0).then_some(estimates.seats < intended),
            "seed_window": header.batch.pre_registered()
                .then_some([header.batch.seed_first, header.batch.seed_last]),
            "seed_window_played": played_seed_window(rows).map(|(low, high)| [low, high]),
            "read": completeness_line(header, estimates.seats),
        },
        "seats": estimates.seats,
        "games": estimates.games,
        // Which timing `compute_cost_pct` and `time_cost_pct` were fitted on.
        "cost_clock": clock.name(),
        "endings": ending_census(rows),
        "drift": drift_meter(rows).map(|meter| meter.json()),
        "victory_masks": mask_report(header, rows).map(|report| report.json()),
        "genes_by_mask": genes_by_mask(header, rows),
        "difficulty": rung_report(header, rows).map(|report| report.json()),
        "rival_mix": rival_report(header, rows).map(|report| report.json()),
        "overall_win": estimates.overall_win,
        "overall_share": estimates.overall_share,
        "family_wise_z": family_z,
        // The `resolution:` line this run prints, kept rather than left in the
        // terminal. Everything an artifact needs to be read honestly on its
        // own is now in the artifact.
        "resolution": {
            "genes": estimates.genes.len(),
            "win_pp": resolving_power(median_win_se(&estimates.genes)),
            "share_pp": resolving_power(median_share_se(&estimates.genes)),
            "power": 0.8,
            "alpha": 0.05,
            "expected_flags_by_chance": estimates.genes.len() as f64 * 0.0455,
            "read": "the smallest Δ this run could resolve at 80% power; a Δ \
                     below it is inside the run's own noise",
        },
        "reproducibility": {
            "unit": "seats",
            "target_seats_per_window": REPRO_WINDOW_SEATS,
            "windows": "newest first; whole games only",
        },
        "families": families
            .iter()
            .map(|family| {
                serde_json::json!({
                    "base": family.base,
                    "versions": family.versions,
                    "cells": family.cells.iter().map(|cell| serde_json::json!({
                        "label": cell.label,
                        "seats": cell.seats,
                        "win": cell.win,
                        "share": cell.share,
                    })).collect::<Vec<_>>(),
                    "contrasts": family.contrasts.iter().map(|c| serde_json::json!({
                        "a": c.a,
                        "b": c.b,
                        "win_delta_pp": 100.0 * c.win_delta,
                        "win_se_pp": 100.0 * c.win_se,
                        "win_z": c.win_z(),
                        "share_delta_pp": 100.0 * c.share_delta,
                        "share_se_pp": 100.0 * c.share_se,
                        "share_z": c.share_z(),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>(),
        "cost_method": clock.method(),
        "genes": genes,
    });
    std::fs::write(
        path,
        serde_json::to_string_pretty(&summary).expect("summary serializes"),
    )
    .unwrap_or_else(|error| {
        eprintln!("cannot write {path}: {error}");
        std::process::exit(2);
    });
    println!("analysis written to {path}");
}

fn read_rows(paths: &[String]) -> (Header, Vec<Row>) {
    let mut header: Option<Header> = None;
    // Pre-registration is per segment, keyed by the seed window it reserved:
    // an `--append` session declares its own share of the screen on its own
    // disjoint start seed, and the screen's intended size is their sum. A
    // header rewritten over the same window — the same segment restarted —
    // counts once rather than twice.
    let mut targets: BTreeMap<u64, Batch> = BTreeMap::new();
    let mut rows = Vec::new();
    for path in paths {
        let file = std::fs::File::open(path).unwrap_or_else(|error| {
            eprintln!("cannot open {path}: {error}");
            std::process::exit(2);
        });
        for (line_no, line) in std::io::BufReader::new(file).lines().enumerate() {
            let line = line.unwrap_or_else(|error| {
                eprintln!("{path}:{}: {error}", line_no + 1);
                std::process::exit(2);
            });
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(found) = serde_json::from_str::<Header>(&line) {
                if found.kind == "header" {
                    if found.batch.pre_registered() {
                        targets.insert(found.batch.seed_first, found.batch.clone());
                    }
                    match &header {
                        None => header = Some(found),
                        Some(first) => {
                            if first.genes != found.genes {
                                eprintln!(
                                    "{path} was written with a different gene order than {}; \
                                     it cannot be merged (regenerate both with the same build)",
                                    paths[0]
                                );
                                std::process::exit(2);
                            }
                            if first.player_contract != found.player_contract
                                || first.target_mix != found.target_mix
                                || first.native_competitions != found.native_competitions
                                || first.contested_field != found.contested_field
                                || first.turn_structure != found.turn_structure
                                || first.players != found.players
                                || first.width != found.width
                                || first.height != found.height
                                || first.turns != found.turns
                                || first.speed != found.speed
                                || first.map != found.map
                                || first.baseline != found.baseline
                                || first.randomize_civs != found.randomize_civs
                                || first.victories != found.victories
                                || first.victory_mask != found.victory_mask
                                || first.difficulty != found.difficulty
                                || first.difficulty_rotate != found.difficulty_rotate
                                || first.barbarian_difficulty != found.barbarian_difficulty
                                || first.rivals != found.rivals
                                || first.handicap != found.handicap
                                || first.rival_chairs != found.rival_chairs
                                || first.rival_rung != found.rival_rung
                                || first.rival_pace != found.rival_pace
                                || first.seat_pace != found.seat_pace
                                || first.rival_victory_pace != found.rival_victory_pace
                                || first.rival_late_science != found.rival_late_science
                                || first.rival_live_yields != found.rival_live_yields
                                || first.rival_space_floor != found.rival_space_floor
                                || first.rival_war_pace != found.rival_war_pace
                                || first.rival_walls != found.rival_walls
                                || first.rival_host_tactics != found.rival_host_tactics
                                || first.rival_mod != found.rival_mod
                                || first.rival_lanes != found.rival_lanes
                                || first.rival_statue != found.rival_statue
                                || first.rival_contests_diplomacy != found.rival_contests_diplomacy
                                || first.rival_apostle_attacks != found.rival_apostle_attacks
                                || first.rival_no_era_boosts != found.rival_no_era_boosts
                                || first.seat_civ != found.seat_civ
                                || first.all_seats != found.all_seats
                                || first.design != found.design
                                || first.prior != found.prior
                            {
                                eprintln!(
                                    "{path} was played at a different profile or draw than {}; a merged \
                                     table would mix two experiments",
                                    paths[0]
                                );
                                std::process::exit(2);
                            }
                        }
                    }
                    continue;
                }
            }
            match serde_json::from_str::<Row>(&line) {
                Ok(row) => rows.push(row),
                Err(error) => {
                    eprintln!("{path}:{}: not a row: {error}", line_no + 1);
                    std::process::exit(2);
                }
            }
        }
    }
    let Some(mut header) = header else {
        eprintln!("no header line found; was this file written by gene_screen?");
        std::process::exit(2);
    };
    header.batch = merged_target(&targets);
    (header, rows)
}

/// The whole screen's pre-registration, from every segment that declared one.
/// Empty when no merged file carried a target, which is what a file written
/// before 2026-08-23 looks like.
fn merged_target(targets: &BTreeMap<u64, Batch>) -> Batch {
    Batch {
        target_games: targets.values().map(|batch| batch.target_games).sum(),
        target_seats: targets.values().map(|batch| batch.target_seats).sum(),
        target_pairs: targets.values().map(|batch| batch.target_pairs).sum(),
        target_comparisons: targets.values().map(|batch| batch.target_comparisons).sum(),
        seed_first: targets
            .values()
            .map(|batch| batch.seed_first)
            .min()
            .unwrap_or(0),
        seed_last: targets
            .values()
            .map(|batch| batch.seed_last)
            .max()
            .unwrap_or(0),
    }
}

/// The seed window a file's finished games actually cover, or `None` when it
/// holds no game rows.
fn played_seed_window(rows: &[Row]) -> Option<(u64, u64)> {
    let mut seeds = rows
        .iter()
        .filter(|row| row.kind == "game")
        .map(|row| row.seed);
    let first = seeds.next()?;
    Some(seeds.fold((first, first), |(low, high), seed| {
        (low.min(seed), high.max(seed))
    }))
}

/// Whether an analysis was played at the screen or is a probe. Every leg is
/// checked, because any one of them changes what a column means: the lanes
/// decide which genes can act, the map decides how the game ends, and the
/// player count decides the chance base the column is measured against. The
/// draw design is NOT a leg: a foldover file at this shape and an independent
/// one price the same genes on the same board, and the estimator reads both.
///
/// ⭐ Neither is a ROTATING VICTORY MASK (`victory_mask: "rotate:N"`). The
/// `victories` leg is the batch-level set and a rotating batch leaves all six
/// live across the batch — every lane open in (5−N)/5 of its games, every game
/// still ending on score at the clock — so it is accepted as the standard
/// screen; `tools/genes.py` records the mask on the source and reads the same
/// way. A `--victories` restriction is a second regime and stays a probe.
fn shape_of(header: &Header) -> &'static str {
    let all_lanes = header.victories.is_empty()
        || header.victories.split(',').count() == civvis::game::VictoryConditions::NAMES.len();
    let standard = header.players == SCREEN_PLAYERS
        && header.width == SCREEN_WIDTH
        && header.height == SCREEN_HEIGHT
        && header.city_states == SCREEN_CITY_STATES
        && header.map == SCREEN_MAP.id()
        && header.speed == GameSpeed::Online.id()
        && header.turns == GameSpeed::Online.turn_limit()
        && all_lanes
        && header.all_seats
        && header.randomize_civs
        // ⚠ THE CONTESTED FIELD IS A DIFFERENT WORLD, and the reason this
        // check exists at all is that a batch which looks standard in every
        // other leg would otherwise pool with the standard screen and
        // re-price a hundred genes against a board they were never measured
        // on. Both legs default to the fieldless values, so every file
        // written before 2026-08-24 keeps the shape it always had.
        && header.contested_field.is_empty()
        && header.turn_structure.is_empty()
        && header.rival_mod.is_empty()
        && header.rival_lanes.is_empty()
        && header.rival_statue.is_empty()
        && !header.rival_contests_diplomacy
        && header.rival_apostle_attacks.is_none()
        && !header.rival_no_era_boosts
        && header.native_competitions
            == (header.player_contract == civvis::ai::player::CONTRACT)
        && header.baseline == "best";
    if standard {
        "standard"
    } else {
        "legacy"
    }
}

/// ⭐ HOW THE GAMES ENDED, INTO THE ARTEFACT AND NOT ONLY THE TERMINAL.
///
/// A gene column is a claim about code and the header already proves which
/// code. The census is a claim about the BOARD, and until now it existed only
/// in a run's stdout: `docs/gene_screens/*.json` carried no record of what
/// decided its games. That is exactly the evidence a contested batch stands on
/// — "the diplomatic lane now completes" is a count, and a count belongs in the
/// file — so it is written for every batch, contested or not.
///
/// `won_by_field` is the count of games whose winner is not one of the measured
/// seats. Fieldless that is always zero; contested it is how often the pinned
/// pursuer converted, which is the difference between a threat and a label.
fn ending_census(rows: &[Row]) -> serde_json::Value {
    let played: Vec<&Row> = rows.iter().filter(|row| row.kind == "game").collect();
    if played.is_empty() {
        return serde_json::Value::Null;
    }
    let mut seats_of_game: BTreeMap<GameKey, Vec<&Row>> = BTreeMap::new();
    for row in &played {
        seats_of_game.entry(row.game_key()).or_default().push(row);
    }
    let games = seats_of_game.len();
    let mut endings: BTreeMap<&str, (usize, usize, usize, Vec<u32>)> = BTreeMap::new();
    for seats in seats_of_game.values() {
        let first = seats[0];
        let kind = if first.victory.is_empty() {
            "unfinished"
        } else {
            first.victory.as_str()
        };
        let measured: Vec<usize> = seats.iter().map(|row| row.seat).collect();
        let entry = endings.entry(kind).or_insert((0, 0, 0, Vec::new()));
        entry.0 += 1;
        entry.1 += seats.len();
        if first
            .winner
            .is_some_and(|winner| !measured.contains(&winner))
        {
            entry.2 += 1;
        }
        entry.3.push(first.turn);
    }
    let by_kind: serde_json::Map<String, serde_json::Value> = endings
        .into_iter()
        .map(|(kind, (game_count, seat_count, field_wins, mut turns))| {
            turns.sort_unstable();
            (
                kind.to_string(),
                serde_json::json!({
                    "games": game_count,
                    "seats": seat_count,
                    "share": game_count as f64 / games as f64,
                    "median_turn": turns[turns.len() / 2],
                    "won_by_field": field_wins,
                }),
            )
        })
        .collect();
    let n = played.len() as f64;
    let mean = |f: fn(&Row) -> i64| played.iter().map(|row| f(row) as f64).sum::<f64>() / n;
    let share = |f: fn(&Row) -> bool| played.iter().filter(|row| f(row)).count() as f64 / n;
    serde_json::json!({
        "unit": "games, and the seats of those games",
        "games": games,
        "by_kind": by_kind,
        "won_by_field": played
            .iter()
            .filter(|row| row.winner.is_some_and(|winner| winner != row.seat))
            .count(),
        "lanes": {
            "dvp_mean": mean(|row| row.dvp),
            "rival_dvp_mean": mean(|row| row.rival_dvp),
            "dvp_required": DIPLOMATIC_VICTORY_POINTS,
            "seats_where_somebody_reached_the_threshold": share(|row| {
                row.dvp >= DIPLOMATIC_VICTORY_POINTS || row.rival_dvp >= DIPLOMATIC_VICTORY_POINTS
            }),
            "tourists_mean": mean(|row| row.tourists),
            "rival_tourists_mean": mean(|row| row.rival_tourists),
            "domestic_mean": mean(|row| row.domestic),
        },
        "lost_to": {
            "diplomatic": share(|row| lost_to(row, "diplomatic")),
            "culture": share(|row| lost_to(row, "culture")),
            "religious": share(|row| lost_to(row, "religious")),
            "science": share(|row| lost_to(row, "science")),
        },
        "by_target": target_census(&played),
        "by_mask_target": mask_target_census(&played),
    })
}

/// ⭐ WHO WINS, BY THE LANE A SEAT WAS DEALT (2026-12-11). Each measured seat
/// draws its target from `--target-mix` (`player::target_for`), and
/// `civvis` is the unassigned seat that picks its own. Over 125,000 seats of
/// the 12-08..12-11 batches the Diplomatic lane won 33.4% and the Culture
/// lane 14.2%, against 16.7% by symmetry. The Domination lane won 10.9%, all
/// by Science. That is what this records, per report, so the Tournaments
/// page can show which lane the genome serves and which it fails. Rows with
/// no target (older files, rival chairs) are left out. Per target: seats,
/// wins, the win share, and the victories its wins came by.
fn target_census(played: &[&Row]) -> serde_json::Value {
    let mut by: BTreeMap<&str, (usize, usize, BTreeMap<&str, usize>)> = BTreeMap::new();
    for row in played.iter().filter(|row| !row.player_target.is_empty()) {
        let entry = by
            .entry(row.player_target.as_str())
            .or_insert((0, 0, BTreeMap::new()));
        entry.0 += 1;
        if row.win {
            entry.1 += 1;
            *entry.2.entry(row.victory.as_str()).or_default() += 1;
        }
    }
    if by.is_empty() {
        return serde_json::Value::Null;
    }
    by.into_iter()
        .map(|(target, (seats, wins, won_by))| {
            (
                target.to_string(),
                serde_json::json!({
                    "seats": seats,
                    "wins": wins,
                    "win": wins as f64 / seats as f64,
                    "won_by": won_by,
                }),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// [`target_census`] within each victory mask (`victories_off`, keyed as
/// [`mask_key`]), so a lane's record with its own lane closed or another one
/// closed can be read apart. `null` for a batch no mask touched.
fn mask_target_census(played: &[&Row]) -> serde_json::Value {
    if played.iter().all(|row| row.victories_off.is_empty()) {
        return serde_json::Value::Null;
    }
    let mut by_mask: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
    for row in played {
        by_mask
            .entry(mask_key(&row.victories_off))
            .or_default()
            .push(row);
    }
    by_mask
        .into_iter()
        .map(|(mask, rows)| (mask, target_census(&rows)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// ⭐ EACH GENE, READ WITHIN EACH VICTORY MASK (2026-12-11). The batch's win
/// Δ pools every mask, and the masks are different games: with Diplomatic
/// and Religious Victory closed (the live Lv 8 six-player kind) Science
/// ended 244 of the first 291 games of batch 20261211T212733Z-0d0b, against
/// about half with every lane open. A gene that pays only where the live
/// seat plays can read flat in the pool. This is each mask's own read, the
/// same cluster-aware contrast as `genes` ([`estimate`] on that mask's
/// games alone), kept to what a pooled per-mask selection needs. `null` for
/// a batch no mask touched.
fn genes_by_mask(header: &Header, rows: &[Row]) -> serde_json::Value {
    if rows.iter().all(|row| row.victories_off.is_empty()) {
        return serde_json::Value::Null;
    }
    let mut by_mask: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.kind == "game") {
        by_mask
            .entry(mask_key(&row.victories_off))
            .or_default()
            .push(row);
    }
    by_mask
        .into_iter()
        .map(|(mask, rows)| {
            let estimates = win_table(header, rows);
            let genes: Vec<serde_json::Value> = estimates
                .estimates
                .iter()
                .map(|e| {
                    serde_json::json!({
                        "tag": e.tag,
                        "n_on": e.n_on,
                        "n_off": e.n_off,
                        "win_delta_pp": 100.0 * e.win_delta,
                        "win_se_pp": 100.0 * e.win_se,
                        "win_z": e.win_z(),
                    })
                })
                .collect();
            (
                mask,
                serde_json::json!({
                    "games": estimates.games,
                    "seats": estimates.seats,
                    "overall_win": estimates.overall_win,
                    "genes": genes,
                }),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// `--analyze --mask KEY`: only the games whose closed lanes are `KEY`
/// ([`mask_key`]: `none`, `diplomatic`, `diplomatic+religious`, ...), so every
/// table reads that kind of game alone. Rows that are not games are kept.
fn rows_in_mask(rows: Vec<Row>, key: &str) -> Vec<Row> {
    rows.into_iter()
        .filter(|row| row.kind != "game" || mask_key(&row.victories_off) == key)
        .collect()
}

/// ⭐ THE DENIAL TABLE: per gene, the change in how often this seat LOST the
/// game to a rival's victory of each kind.
///
/// The win column answers "does this seat win more". A denial gene is not for
/// winning more; it is for stopping somebody else winning, and on a six-player
/// board those are different numbers — a denial that works hands the game to
/// one of the four empires that are not us about four times out of five, and
/// the win column cannot see the difference between that and nothing
/// happening. `docs/FIDELITY.md` records the live seat losing 107 of 299
/// terminal games to a rival's victory, **15 of them while leading on score**;
/// this is the axis those games live on.
///
/// Estimated exactly like the win column — the seats-on minus seats-off
/// difference from a regression on `[1, sign]`, errors clustered by game — so
/// it is read with the same bars, and the same warning applies twice over: a
/// hundred genes at |z| >= 2 flag about 4.5 of them by chance.
fn print_denial(header: &Header, rows: &[Row], top: Option<usize>) {
    let seats = Seats::of(header, rows);
    if seats.rows.len() < 2 {
        println!("denial: too few seats to price anything");
        return;
    }
    // The lanes worth a column are the ones that actually ended games here.
    // Reading a fixed list would print four empty columns on a board where
    // nothing but religion happens, which is how a table teaches somebody the
    // wrong thing about their own instrument.
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for row in &seats.rows {
        if !row.win && !row.victory.is_empty() {
            *counts.entry(row.victory.as_str()).or_default() += 1;
        }
    }
    let mut lanes: Vec<(&str, usize)> = counts.into_iter().collect();
    lanes.sort_by_key(|(lane, count)| (std::cmp::Reverse(*count), *lane));
    lanes.retain(|(_, count)| *count > 0);
    lanes.truncate(4);
    if lanes.is_empty() {
        println!("denial: no seat in this batch lost to a rival's victory — nothing to deny");
        return;
    }
    let n = seats.rows.len() as f64;
    println!(
        "\ndenial axis — Δ in the rate this seat LOST to a rival's victory, on minus off (negative \
         is denial). Base rates over {} seats: {}",
        seats.rows.len(),
        lanes
            .iter()
            .map(|(lane, count)| format!("{lane} {:.1}%", 100.0 * *count as f64 / n))
            .collect::<Vec<_>>()
            .join(" · ")
    );
    let outcomes: Vec<Vec<f64>> = lanes
        .iter()
        .map(|(lane, _)| {
            seats
                .rows
                .iter()
                .map(|row| f64::from(u8::from(lost_to(row, lane))))
                .collect()
        })
        .collect();
    let mut table: Vec<(String, Vec<(f64, f64)>)> = Vec::new();
    for (column, &index) in seats.columns.iter().enumerate() {
        let cells: Vec<(f64, f64)> = outcomes
            .iter()
            .map(|outcome| {
                let (delta, se) = seats.contrast(column, outcome);
                (100.0 * delta, 100.0 * se)
            })
            .collect();
        table.push((header.genes[index].clone(), cells));
    }
    // Most denial first, by the leading lane's z. A gene that reduces the
    // biggest killer is the one the reader is looking for.
    table.sort_by(|a, b| {
        let z = |cells: &Vec<(f64, f64)>| {
            let (delta, se) = cells[0];
            if se > 0.0 && se.is_finite() {
                delta / se
            } else {
                0.0
            }
        };
        z(&a.1)
            .partial_cmp(&z(&b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some(top) = top {
        table.truncate(top.max(1));
    }
    let header_cells: Vec<String> = lanes
        .iter()
        .map(|(lane, _)| format!("{:>18}", format!("lost to {lane}")))
        .collect();
    println!("{:<30}{}", "gene", header_cells.join(""));
    for (tag, cells) in &table {
        let rendered: Vec<String> = cells
            .iter()
            .map(|&(delta, se)| {
                if se.is_finite() && se > 0.0 {
                    format!("{:>18}", format!("{delta:+.2} (z {:+.2})", delta / se))
                } else {
                    format!("{:>18}", format!("{delta:+.2} (z   —)"))
                }
            })
            .collect();
        println!("{tag:<30}{}", rendered.join(""));
    }
    println!(
        "⚠ These are the SAME seats as the win table, read on a different outcome. A gene may deny \
         a lane and still lose the game, and a gene that denies nothing here has no headroom on \
         this board whatever its win column says."
    );
}

/// Whether this seat lost the game to a rival's victory of one kind. The
/// denial axis: a denial gene's job is not to win more games, it is to stop
/// somebody else winning one, and those are different numbers whenever the
/// board has more than two empires on it.
fn lost_to(row: &Row, kind: &str) -> bool {
    !row.win && row.victory == kind
}

/// One line naming the board a batch was played on: fieldless, or the lanes
/// its pinned pursuers were racing.
///
/// Printed beside the build line, because "which genes" and "which board" are
/// the two things a column cannot be read without, and this project has
/// already published a column whose board was typed by hand and differed from
/// the intended one in four axes
/// (`docs/eval/2026-08-23-the-congress-purchase-verdict-and-a-name-for-the-contested-b.md`).
fn field_line(header: &Header) -> String {
    if header.contested_field.is_empty() {
        return format!(
            "field: none — the standard fieldless screen{}",
            if header.native_competitions {
                if header.player_contract == civvis::ai::player::CONTRACT {
                    " · observed-player competitions ON"
                } else {
                    " · ⚠ native competitions ON (a probe: this is not the standard screen)"
                }
            } else {
                ""
            }
        );
    }
    format!(
        "field: ⭐ CONTESTED — {} pinned to pursue, {} drawn seats measured · native competitions {}",
        header
            .contested_field
            .split(',')
            .collect::<Vec<_>>()
            .join(" + "),
        header
            .players
            .saturating_sub(header.contested_field.split(',').filter(|lane| !lane.is_empty()).count()),
        if header.native_competitions {
            "on"
        } else {
            "⚠ OFF — the diplomatic lane has no recurring route to 20 points"
        }
    ) + &if header.contested_field_genes.is_empty() {
        " · pursuers play the deployment genome alone".to_string()
    } else {
        format!(
            " · pursuers also play {}",
            header.contested_field_genes.replace(',', ", ")
        )
    }
}

/// One line saying what the rotating victory mask did, or that there was none.
fn mask_line(header: &Header) -> String {
    if header.victory_mask.is_empty() {
        return "victory mask: none — every game plays the batch-level lanes".to_string();
    }
    let closes = match header.victory_mask.strip_prefix("rotate:") {
        Some(n) => format!("closes {n} of the five real conditions"),
        None => "closes its entry of the cycle".to_string(),
    };
    format!(
        "victory mask: ⭐ {} — each game {} from its seed, score \
         always on; {} masks pre-registered ({}) · still the standard shape: every lane is live across \
         the batch",
        header.victory_mask,
        closes,
        header.victory_mask_games.len(),
        header
            .victory_mask_games
            .iter()
            .map(|(mask, games)| format!("{mask}×{games}"))
            .collect::<Vec<_>>()
            .join(" ")
    )
}

/// ⭐ WHICH LANE A LANE GENE IS FOR, so the mask can read it with that lane
/// open against closed. The registry's own words (`src/ai/advanced/genes.rs`):
/// `competition-victory-points` prices the points a scored competition pays,
/// and the space race is its lane by name. The remaining `lane-*` genes substitute WHICHEVER lane the seat is racing at one
/// decider, so they belong to no single lane and are read on all five.
const LANE_GENE_LANES: [(&str, &str); 2] = [
    ("competition-victory-points", "diplomatic"),
    ("lane-space-race", "science"),
];

/// The lanes a gene is read on by the mask split: one for a gene of one lane,
/// all five for a `lane-*` gene of no single lane, none for every other gene.
/// A version (`lane-space-race-2`) is read as its base.
fn lane_gene_lanes(tag: &str) -> Option<Vec<&'static str>> {
    let base = match tag.rsplit_once('-') {
        Some((base, version)) if version.parse::<usize>().is_ok() => base,
        _ => tag,
    };
    if let Some((_, lane)) = LANE_GENE_LANES.iter().find(|(gene, _)| *gene == base) {
        return Some(vec![lane]);
    }
    if base.starts_with("lane-") {
        return Some(MASKABLE_LANES.to_vec());
    }
    None
}

/// One lane gene's win Δ with one lane open against closed.
struct MaskSplit {
    tag: String,
    lane: &'static str,
    /// (Δ, standard error, seats) with the lane open.
    open: (f64, f64, usize),
    /// The same with the lane closed.
    closed: (f64, f64, usize),
}

impl MaskSplit {
    /// Open minus closed, with the error of a difference of two independent
    /// estimates — the two subsets share no game.
    fn difference(&self) -> (f64, f64) {
        let se = (self.open.1 * self.open.1 + self.closed.1 * self.closed.1).sqrt();
        (self.open.0 - self.closed.0, se)
    }
}

/// ⭐ THE VICTORY MASK READ BACK: how many games each mask took, how often
/// each lane was open, and every lane gene with its lane open against closed.
struct MaskReport {
    mask: String,
    games: usize,
    by_mask: BTreeMap<String, usize>,
    /// Per lane: games with it open, games with it closed.
    lanes: Vec<(&'static str, usize, usize)>,
    splits: Vec<MaskSplit>,
}

impl MaskReport {
    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "mask": self.mask,
            "games": self.games,
            "by_mask": self.by_mask,
            "lanes": self.lanes.iter().map(|(lane, open, closed)| {
                serde_json::json!({"lane": lane, "open_games": open, "closed_games": closed})
            }).collect::<Vec<_>>(),
            "lane_genes": self.splits.iter().map(|split| {
                let (delta, se) = split.difference();
                serde_json::json!({
                    "tag": split.tag,
                    "lane": split.lane,
                    "open_seats": split.open.2,
                    "open_win_delta_pp": 100.0 * split.open.0,
                    "open_win_se_pp": 100.0 * split.open.1,
                    "closed_seats": split.closed.2,
                    "closed_win_delta_pp": 100.0 * split.closed.0,
                    "closed_win_se_pp": 100.0 * split.closed.1,
                    "open_minus_closed_pp": 100.0 * delta,
                    "open_minus_closed_se_pp": 100.0 * se,
                })
            }).collect::<Vec<_>>(),
        })
    }
}

/// A gene's win Δ on the seats `keep` selects, with its clustered error and
/// the seat count. `None` when the gene is not screened in this header.
fn subset_win_contrast(
    header: &Header,
    rows: &[Row],
    gene: usize,
    keep: impl Fn(&Row) -> bool,
) -> Option<(f64, f64, usize)> {
    if !header.screened.contains(header.genes.get(gene)?) {
        return None;
    }
    // A lane split needs one column, even when the pool has thousands.
    // Retain the seat filter and character indexing of Seats::of.
    let mut design = Vec::new();
    let mut wins = Vec::new();
    let mut clusters = Vec::new();
    for row in rows.iter().filter(|row| keep(row)) {
        if row.kind != "game" || row.genome.chars().count() != header.genes.len() {
            continue;
        }
        let on = row.genome.chars().nth(gene) == Some('1');
        design.push([1.0, if on { 1.0 } else { -1.0 }]);
        wins.push(f64::from(u8::from(row.win)));
        clusters.push(row.game_key());
    }
    let (delta, se) = GeneColumn::new(design, cluster_groups(&clusters)).contrast(&wins);
    Some((delta, se, wins.len()))
}

/// The report, or `None` for a batch no mask touched (no header mask and no
/// row with a closed lane).
fn mask_report(header: &Header, rows: &[Row]) -> Option<MaskReport> {
    let played: Vec<&Row> = rows.iter().filter(|row| row.kind == "game").collect();
    if header.victory_mask.is_empty() && played.iter().all(|row| row.victories_off.is_empty()) {
        return None;
    }
    let mut first_of_game: BTreeMap<GameKey, &Row> = BTreeMap::new();
    for row in &played {
        first_of_game.entry(row.game_key()).or_insert(row);
    }
    let mut by_mask: BTreeMap<String, usize> = BTreeMap::new();
    for row in first_of_game.values() {
        *by_mask.entry(mask_key(&row.victories_off)).or_default() += 1;
    }
    let lanes = MASKABLE_LANES
        .iter()
        .map(|&lane| {
            let closed = first_of_game
                .values()
                .filter(|row| row.victories_off.iter().any(|off| off == lane))
                .count();
            (lane, first_of_game.len() - closed, closed)
        })
        .collect();
    let mut splits = Vec::new();
    for (index, tag) in header.genes.iter().enumerate() {
        if !header.screened.iter().any(|screened| screened == tag) {
            continue;
        }
        let Some(gene_lanes) = lane_gene_lanes(tag) else {
            continue;
        };
        for lane in gene_lanes {
            let open = subset_win_contrast(header, rows, index, |row| {
                !row.victories_off.iter().any(|off| off == lane)
            });
            let closed = subset_win_contrast(header, rows, index, |row| {
                row.victories_off.iter().any(|off| off == lane)
            });
            if let (Some(open), Some(closed)) = (open, closed) {
                splits.push(MaskSplit {
                    tag: tag.clone(),
                    lane,
                    open,
                    closed,
                });
            }
        }
    }
    Some(MaskReport {
        mask: header.victory_mask.clone(),
        games: first_of_game.len(),
        by_mask,
        lanes,
        splits,
    })
}

/// The "Victory masks" section of `--analyze`: mask counts, lane open/closed
/// counts, and every lane gene read with its own lane open against closed.
fn print_victory_masks(header: &Header, rows: &[Row]) {
    let Some(report) = mask_report(header, rows) else {
        return;
    };
    println!(
        "\nVictory masks · {} · {} games",
        if report.mask.is_empty() {
            "(rows carry closed lanes, header names no mask)".to_string()
        } else {
            report.mask.clone()
        },
        report.games
    );
    println!(
        "  masks: {}",
        report
            .by_mask
            .iter()
            .map(|(mask, games)| format!("{mask}×{games}"))
            .collect::<Vec<_>>()
            .join(" · ")
    );
    println!(
        "  lanes: {}",
        report
            .lanes
            .iter()
            .map(|(lane, open, closed)| format!("{lane} open {open} / closed {closed}"))
            .collect::<Vec<_>>()
            .join(" · ")
    );
    if report.splits.is_empty() {
        println!("  no lane gene screened, so no open/closed split");
        return;
    }
    println!(
        "  {:<28} {:<11} {:>22} {:>22} {:>16}",
        "lane gene", "lane", "lane OPEN winΔ (seats)", "lane CLOSED winΔ (seats)", "open−closed"
    );
    let cell = |(delta, se, seats): (f64, f64, usize)| {
        if se.is_finite() {
            format!("{:+.1}±{:.1}pp ({seats})", 100.0 * delta, 100.0 * se)
        } else {
            format!("{:+.1}pp ({seats})", 100.0 * delta)
        }
    };
    for split in &report.splits {
        let (delta, se) = split.difference();
        println!(
            "  {:<28} {:<11} {:>22} {:>22} {:>16}",
            split.tag,
            split.lane,
            cell(split.open),
            cell(split.closed),
            if se.is_finite() {
                format!("{:+.1}±{:.1}pp", 100.0 * delta, 100.0 * se)
            } else {
                format!("{:+.1}pp", 100.0 * delta)
            }
        );
    }
    println!(
        "  a lane gene pays through its lane: a Δ that is larger with the lane open than closed is \
         the lane paying, one that is the same either way is the gene paying through score share or \
         not at all. Errors are clustered by game; the two subsets share no game."
    );
}

/// One line saying what rung the majors played, or how they rotated.
fn difficulty_line(header: &Header) -> String {
    let barbarians = if header.barbarian_difficulty.is_empty() {
        "unrecorded"
    } else {
        &header.barbarian_difficulty
    };
    if !header.difficulty_rotate.is_empty() {
        return format!(
            "difficulty: ⭐ majors rotate {} per game from the seed ({}) · barbarians at their own rung ({})",
            header.difficulty_rotate,
            header
                .difficulty_games
                .iter()
                .map(|(rung, games)| format!("{rung}×{games}"))
                .collect::<Vec<_>>()
                .join(" "),
            barbarians
        );
    }
    format!(
        "difficulty: majors at {} in every game · barbarians at their own rung ({})",
        if header.difficulty.is_empty() {
            format!(
                "{} (the default, unrecorded)",
                civvis::game::default_difficulty()
            )
        } else {
            header.difficulty.clone()
        },
        barbarians
    )
}

/// The rung a row's game played, with the pre-2026-08-25 default filled in.
fn row_rung(row: &Row) -> String {
    if row.difficulty.is_empty() {
        civvis::game::default_difficulty()
    } else {
        row.difficulty.clone()
    }
}

/// The ruleset's rungs in ladder order, Settler first and Deity last.
fn difficulty_ladder(rules: &civvis::rules::Rules) -> Vec<&str> {
    let mut names: Vec<&str> = rules.difficulties.keys().map(|k| k.as_str()).collect();
    names.sort_by_key(|name| rules.difficulties[*name].order);
    names
}

/// A gene's (win Δ, standard error, seats) on each subset of a batch, in the
/// report's subset order — one cell per rung, per rival kind, and so on.
type SubsetCells = Vec<(f64, f64, usize)>;

/// ⭐ THE RUNG ROTATION READ BACK: games per rung, and the top genes by |win Δ|
/// read on every rung separately.
struct RungReport {
    rotation: String,
    /// Rung, games — in ladder order.
    games: Vec<(String, usize)>,
    /// Per gene: tag, whole-batch win Δ, and (Δ, se, seats) per rung in
    /// `games` order.
    genes: Vec<(String, f64, SubsetCells)>,
}

impl RungReport {
    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "rotation": self.rotation,
            "games": self.games.iter().map(|(rung, games)| {
                serde_json::json!({"rung": rung, "games": games})
            }).collect::<Vec<_>>(),
            "top_genes": self.genes.iter().map(|(tag, delta, per_rung)| {
                serde_json::json!({
                    "tag": tag,
                    "win_delta_pp": 100.0 * delta,
                    "by_rung": self.games.iter().zip(per_rung).map(|((rung, _), (d, se, n))| {
                        serde_json::json!({
                            "rung": rung,
                            "seats": n,
                            "win_delta_pp": 100.0 * d,
                            "win_se_pp": 100.0 * se,
                        })
                    }).collect::<Vec<_>>(),
                })
            }).collect::<Vec<_>>(),
        })
    }
}

/// How many genes the rung table shows: the top by |win Δ| over the batch.
const RUNG_TABLE_GENES: usize = 10;

/// The report, or `None` when every game played one rung and no rotation was
/// declared.
fn rung_report(header: &Header, rows: &[Row]) -> Option<RungReport> {
    let played: Vec<&Row> = rows.iter().filter(|row| row.kind == "game").collect();
    let mut first_of_game: BTreeMap<GameKey, &Row> = BTreeMap::new();
    for row in &played {
        first_of_game.entry(row.game_key()).or_insert(row);
    }
    let mut by_rung: BTreeMap<String, usize> = BTreeMap::new();
    for row in first_of_game.values() {
        *by_rung.entry(row_rung(row)).or_default() += 1;
    }
    if header.difficulty_rotate.is_empty() && by_rung.len() < 2 {
        return None;
    }
    // Ladder order, not alphabetical: settler first, deity last.
    let rules = civvis::rules::Rules::embedded();
    let ladder = difficulty_ladder(&rules);
    let mut games: Vec<(String, usize)> = ladder
        .iter()
        .filter_map(|rung| by_rung.get(*rung).map(|&n| ((*rung).to_string(), n)))
        .collect();
    for (rung, n) in &by_rung {
        if !ladder.contains(&rung.as_str()) {
            games.push((rung.clone(), *n));
        }
    }
    let estimates = estimate(header, rows);
    let mut top: Vec<&GeneEstimate> = estimates.genes.iter().collect();
    top.sort_by(|a, b| {
        b.win_delta
            .abs()
            .partial_cmp(&a.win_delta.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let genes = top
        .iter()
        .take(RUNG_TABLE_GENES)
        .filter_map(|estimate| {
            let index = header.genes.iter().position(|tag| *tag == estimate.tag)?;
            let per_rung = games
                .iter()
                .map(|(rung, _)| {
                    subset_win_contrast(header, rows, index, |row| row_rung(row) == *rung)
                        .unwrap_or((0.0, f64::INFINITY, 0))
                })
                .collect();
            Some((estimate.tag.clone(), estimate.win_delta, per_rung))
        })
        .collect();
    Some(RungReport {
        rotation: header.difficulty_rotate.clone(),
        games,
        genes,
    })
}

/// The "Difficulty rungs" section of `--analyze`: games per rung and the top
/// genes by |win Δ| read on every rung.
fn print_difficulty_rungs(header: &Header, rows: &[Row]) {
    let Some(report) = rung_report(header, rows) else {
        return;
    };
    println!(
        "\nDifficulty rungs · {} · {}",
        if report.rotation.is_empty() {
            "(rows carry more than one rung, header names no rotation)".to_string()
        } else {
            report.rotation.clone()
        },
        report
            .games
            .iter()
            .map(|(rung, games)| format!("{rung}×{games} games"))
            .collect::<Vec<_>>()
            .join(" · ")
    );
    if report.genes.is_empty() {
        return;
    }
    let cell = |(delta, se, seats): (f64, f64, usize)| {
        if se.is_finite() {
            format!("{:+.1}±{:.1} ({seats})", 100.0 * delta, 100.0 * se)
        } else {
            format!("{:+.1} ({seats})", 100.0 * delta)
        }
    };
    let head: Vec<String> = report
        .games
        .iter()
        .map(|(rung, _)| format!("{rung:>20}"))
        .collect();
    println!(
        "  {:<28} {:>9} {}",
        format!("top {} by |winΔ|", report.genes.len()),
        "all pp",
        head.join(" ")
    );
    for (tag, delta, per_rung) in &report.genes {
        println!(
            "  {:<28} {:>+9.1} {}",
            tag,
            100.0 * delta,
            per_rung
                .iter()
                .map(|&cell_value| format!("{:>20}", cell(cell_value)))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    println!(
        "  win Δpp ± one clustered standard error (seats) per rung; a gene whose sign holds on every \
         rung pays at every handicap, one that flips is a gene for one rung. The barbarian seat \
         plays its own rung throughout."
    );
}

/// One line saying whether a fixed rival sat in every game, how many chairs
/// it took, and who played the rung's handicap.
fn rivals_line(header: &Header) -> String {
    if header.rivals.is_empty() {
        return "rivals: none — every major draws a genome and is measured".to_string();
    }
    if header.rivals == OLDGUARD_KIND {
        return format!(
            "rivals: ⭐ {} — {} per game play the legacy oldguard stand-in \
             (AdvancedAi::legacy); those seats are not measured · handicap: {} · calibration: {}",
            header.rivals,
            match header.rival_chairs {
                0 | 1 => "one chair".to_string(),
                chairs => format!("{chairs} chairs"),
            },
            handicap_read(header),
            calibration_read(header)
        );
    }
    if header.rivals == FAITHFUL_KIND {
        return format!(
            "rivals: ⭐ {} — {} per game play the deployment genome, each on a lane drawn \
             per chair from the live Deity census (science 390 : culture 59 : religious 6 : \
             own choice 50); those seats are not measured · handicap: {} · calibration: {}",
            header.rivals,
            match header.rival_chairs {
                0 | 1 => "one chair".to_string(),
                chairs => format!("{chairs} chairs"),
            },
            handicap_read(header),
            calibration_read(header)
        );
    }
    format!(
        "rivals: ⭐ {} — {} per game play a fixed opponent, rotating {} from the seed ({}); \
         those seats are not measured · handicap: {}",
        header.rivals,
        match header.rival_chairs {
            0 | 1 => "one chair".to_string(),
            chairs => format!("{chairs} chairs"),
        },
        RIVAL_KINDS.join(" / "),
        header
            .rival_games
            .iter()
            .map(|(kind, games)| format!("{kind}×{games}"))
            .collect::<Vec<_>>()
            .join(" "),
        handicap_read(header)
    )
}

/// How a faithful field was held down to the live one, for the banner.
fn calibration_read(header: &Header) -> String {
    let rung = if header.rival_rung.is_empty() {
        "yields on the game's rung".to_string()
    } else if header.rival_rung.starts_with('-') {
        format!(
            "yields {} rung(s) below the game's (start, boosts and combat on the game's)",
            &header.rival_rung[1..]
        )
    } else {
        format!(
            "yields on {} (start, boosts and combat on the game's rung)",
            header.rival_rung
        )
    };
    let pace = if header.rival_pace {
        "cities held to the live curve, the King field's at King and the Immortal field's elsewhere (one chair +2)"
    } else {
        "cities unpaced"
    };
    let mut line = format!("{rung}, {pace}");
    if header.seat_pace {
        line.push_str(", the measured seats held to the live seat's own city curve");
    }
    if header.rival_victory_pace > 0 {
        line.push_str(&format!(
            ", space projects at {}% of their cost",
            header.rival_victory_pace
        ));
    }
    if header.rival_late_science > 0 {
        line.push_str(&format!(
            ", {}% of their Science from turn 100",
            header.rival_late_science
        ));
    }
    if header.rival_live_yields {
        line.push_str(", the live AI's yields a citizen");
    }
    if header.rival_space_floor > 0 {
        line.push_str(&format!(
            ", space projects from {} techs",
            header.rival_space_floor
        ));
    }
    if !header.seat_civ.is_empty() {
        line.push_str(&format!(", the measured seat plays {}", header.seat_civ));
    }
    if header.rival_walls > 0 {
        line.push_str(&format!(
            ", walls in {}% of the chairs' cities",
            header.rival_walls
        ));
    }
    if header.rival_host_tactics {
        line.push_str(", the chairs' soldiers strike and hold at the live host's rates");
    }
    if !header.rival_mod.is_empty() {
        line.push_str(&format!(
            ", the chairs play {}'s AI-only rules",
            header.rival_mod
        ));
    }
    if header.rival_no_era_boosts {
        line.push_str(", no free boosts for the chairs at a new era");
    }
    if !header.rival_lanes.is_empty() {
        line.push_str(&format!(", the chairs' lanes at {}", header.rival_lanes));
    }
    if !header.rival_statue.is_empty() {
        line.push_str(&format!(
            ", the chairs may build the Statue of Liberty at {}",
            header.rival_statue
        ));
    }
    if header.rival_contests_diplomacy {
        line.push_str(", the chairs contest the leader of the Diplomatic race");
    }
    if let Some((healthy, hurt)) = header.rival_apostle_attacks {
        line.push_str(&format!(
            ", the chairs take {healthy}% of their chances at a healthy religious unit of ours \
             and {hurt}% at a hurt one"
        ));
    }
    if header.rival_war_pace > 0 {
        line.push_str(&format!(
            ", wars on the measured seats at {}% of the live declaration odds",
            header.rival_war_pace
        ));
    }
    line
}

/// How the rung's handicap was dealt, for the banner and the report.
fn handicap_read(header: &Header) -> &'static str {
    if header.handicap == HANDICAP_RIVALS {
        "rivals only — every measured seat plays the rung without its bonuses, as the live seat does"
    } else {
        "all — every major plays the rung's bonuses alike"
    }
}

/// Graded live-benchmark summary for a rival batch: score ratio against the
/// best rival, eliminations, city captures, and victory/end-turn distributions
/// so progress shows up in tens of games rather than hundreds of binary wins.
struct GradedSummary {
    measured_seats: usize,
    wins: usize,
    eliminations: usize,
    score_ratio_median: Option<f64>,
    score_ratio_wins_median: Option<f64>,
    score_ratio_losses_median: Option<f64>,
    cities_taken_mean: Option<f64>,
    games_with_capture: usize,
    our_win_turn_median: Option<u32>,
    rival_win_turn_median: Option<u32>,
    rival_science_turn_median: Option<u32>,
    our_wins_by_victory: BTreeMap<String, usize>,
    rival_wins_by_victory: BTreeMap<String, usize>,
}

impl GradedSummary {
    fn from_rows(rows: &[Row]) -> Option<Self> {
        let mut best_rival_score: BTreeMap<GameKey, i64> = BTreeMap::new();
        let mut rival_winner_victory: BTreeMap<GameKey, (String, u32)> = BTreeMap::new();
        for row in rows.iter().filter(|row| row.kind == "rival") {
            let entry = best_rival_score.entry(row.game_key()).or_insert(i64::MIN);
            if row.score > *entry {
                *entry = row.score;
            }
            if row.win {
                rival_winner_victory
                    .entry(row.game_key())
                    .or_insert_with(|| (row.victory.clone(), row.turn));
            }
        }
        let measured: Vec<&Row> = rows.iter().filter(|row| row.kind == "game").collect();
        if measured.is_empty() {
            return None;
        }
        let mut wins = 0usize;
        let mut eliminations = 0usize;
        let mut ratios_all = Vec::new();
        let mut ratios_wins = Vec::new();
        let mut ratios_losses = Vec::new();
        let mut taken_sum = 0usize;
        let mut taken_count = 0usize;
        let mut games_with_capture = 0usize;
        let mut our_win_turns = Vec::new();
        let mut rival_win_turns = Vec::new();
        let mut rival_science_turns = Vec::new();
        let mut our_wins_by_victory: BTreeMap<String, usize> = BTreeMap::new();
        let mut rival_wins_by_victory: BTreeMap<String, usize> = BTreeMap::new();
        for row in &measured {
            if row.win {
                wins += 1;
                our_win_turns.push(row.turn);
                let label = if row.victory.is_empty() {
                    "unknown".to_string()
                } else {
                    row.victory.clone()
                };
                *our_wins_by_victory.entry(label).or_default() += 1;
            } else if !row.alive {
                eliminations += 1;
            } else if let Some((vic, turn)) = rival_winner_victory.get(&row.game_key()) {
                rival_win_turns.push(*turn);
                let label = if vic.is_empty() {
                    "unknown".to_string()
                } else {
                    vic.clone()
                };
                if label == "science" {
                    rival_science_turns.push(*turn);
                }
                *rival_wins_by_victory.entry(label).or_default() += 1;
            }
            if let Some(&best) = best_rival_score.get(&row.game_key()) {
                if best > 0 {
                    let ratio = row.score as f64 / best as f64;
                    ratios_all.push(ratio);
                    if row.win {
                        ratios_wins.push(ratio);
                    } else {
                        ratios_losses.push(ratio);
                    }
                }
            }
            if let Some(taken) = row.cities_taken {
                taken_sum += taken;
                taken_count += 1;
                if taken > 0 {
                    games_with_capture += 1;
                }
            }
        }
        let median_f64 = |mut values: Vec<f64>| -> Option<f64> {
            if values.is_empty() {
                return None;
            }
            values.sort_by(|a, b| a.total_cmp(b));
            let mid = values.len() / 2;
            Some(if values.len() % 2 == 1 {
                values[mid]
            } else {
                0.5 * (values[mid - 1] + values[mid])
            })
        };
        let median_u32 = |mut values: Vec<u32>| -> Option<u32> {
            if values.is_empty() {
                return None;
            }
            values.sort_unstable();
            Some(values[values.len() / 2])
        };
        Some(Self {
            measured_seats: measured.len(),
            wins,
            eliminations,
            score_ratio_median: median_f64(ratios_all),
            score_ratio_wins_median: median_f64(ratios_wins),
            score_ratio_losses_median: median_f64(ratios_losses),
            cities_taken_mean: (taken_count > 0).then(|| taken_sum as f64 / taken_count as f64),
            games_with_capture,
            our_win_turn_median: median_u32(our_win_turns),
            rival_win_turn_median: median_u32(rival_win_turns),
            rival_science_turn_median: median_u32(rival_science_turns),
            our_wins_by_victory,
            rival_wins_by_victory,
        })
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "measured_seats": self.measured_seats,
            "wins": self.wins,
            "eliminations": self.eliminations,
            "score_ratio_median": self.score_ratio_median,
            "score_ratio_wins_median": self.score_ratio_wins_median,
            "score_ratio_losses_median": self.score_ratio_losses_median,
            "cities_taken_mean": self.cities_taken_mean,
            "games_with_capture": self.games_with_capture,
            "our_win_turn_median": self.our_win_turn_median,
            "rival_win_turn_median": self.rival_win_turn_median,
            "rival_science_turn_median": self.rival_science_turn_median,
            "our_wins_by_victory": self.our_wins_by_victory,
            "rival_wins_by_victory": self.rival_wins_by_victory,
        })
    }
}

/// ⭐ THE RIVAL MIX READ BACK: games and rival wins per kind, and every gene
/// past the family-wise bar read against each kind of rival apart.
struct RivalReport {
    rivals: String,
    /// `Header::handicap`: empty for `all`.
    handicap: String,
    /// Rival chairs per game; a pre-2026-09-08 file seated one.
    rival_chairs: usize,
    /// Kind, games, games the rival itself won — in [`RIVAL_KINDS`] order, or
    /// the one [`FAITHFUL_KIND`] / [`OLDGUARD_KIND`] of a single-kind batch.
    kinds: Vec<(String, usize, usize)>,
    /// Per gene past the bar: tag, whole-batch win Δ, (Δ, se, seats) per
    /// kind in `kinds` order, and whether every kind's sign agrees with the
    /// whole batch's.
    genes: Vec<(String, f64, SubsetCells, bool)>,
    family_z: f64,
    graded: Option<GradedSummary>,
}

impl RivalReport {
    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "rivals": self.rivals,
            "handicap": if self.handicap.is_empty() { "all" } else { self.handicap.as_str() },
            "rival_chairs": self.rival_chairs,
            "family_wise_z": self.family_z,
            "kinds": self.kinds.iter().map(|(kind, games, won)| {
                serde_json::json!({"kind": kind, "games": games, "rival_won": won})
            }).collect::<Vec<_>>(),
            "graded": self.graded.as_ref().map(GradedSummary::json),
            "genes_past_the_bar": self.genes.iter().map(|(tag, delta, per_kind, agree)| {
                serde_json::json!({
                    "tag": tag,
                    "win_delta_pp": 100.0 * delta,
                    "signs_agree": agree,
                    "by_kind": self.kinds.iter().zip(per_kind).map(|((kind, _, _), (d, se, n))| {
                        serde_json::json!({
                            "kind": kind,
                            "seats": n,
                            "win_delta_pp": 100.0 * d,
                            "win_se_pp": 100.0 * se,
                        })
                    }).collect::<Vec<_>>(),
                })
            }).collect::<Vec<_>>(),
        })
    }
}

/// The report, or `None` for a batch with no rival rows and no mix declared.
fn rival_report(header: &Header, rows: &[Row]) -> Option<RivalReport> {
    let mut kind_of_game: BTreeMap<GameKey, (&str, bool)> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.kind == "rival") {
        // A game with several rival chairs is a rival win when ANY of them won.
        let entry = kind_of_game
            .entry(row.game_key())
            .or_insert((row.rival_mix.as_str(), false));
        entry.1 |= row.win;
    }
    if header.rivals.is_empty() && kind_of_game.is_empty() {
        return None;
    }
    let mix: &[&str] = if header.rivals == FAITHFUL_KIND {
        &[FAITHFUL_KIND]
    } else if header.rivals == OLDGUARD_KIND {
        &[OLDGUARD_KIND]
    } else {
        &RIVAL_KINDS
    };
    let kinds: Vec<(String, usize, usize)> = mix
        .iter()
        .map(|&kind| {
            let games = kind_of_game.values().filter(|(k, _)| *k == kind).count();
            let won = kind_of_game
                .values()
                .filter(|(k, w)| *k == kind && *w)
                .count();
            (kind.to_string(), games, won)
        })
        .collect();
    let estimates = estimate(header, rows);
    let family_z = family_wise_z(estimates.genes.len());
    let genes = estimates
        .genes
        .iter()
        .filter(|estimate| estimate.win_z().abs() >= family_z)
        .filter_map(|estimate| {
            let index = header.genes.iter().position(|tag| *tag == estimate.tag)?;
            let per_kind: SubsetCells = kinds
                .iter()
                .map(|(kind, _, _)| {
                    subset_win_contrast(header, rows, index, |row| {
                        kind_of_game
                            .get(&row.game_key())
                            .is_some_and(|(k, _)| *k == kind.as_str())
                    })
                    .unwrap_or((0.0, f64::INFINITY, 0))
                })
                .collect();
            let agree = per_kind
                .iter()
                .filter(|(_, _, n)| *n > 0)
                .all(|(delta, _, _)| delta.signum() == estimate.win_delta.signum());
            Some((estimate.tag.clone(), estimate.win_delta, per_kind, agree))
        })
        .collect();
    Some(RivalReport {
        rivals: header.rivals.clone(),
        handicap: header.handicap.clone(),
        rival_chairs: header.rival_chairs.max(1),
        kinds,
        genes,
        family_z,
        graded: GradedSummary::from_rows(rows),
    })
}

/// The "Rival mix" section of `--analyze`: games and rival wins per kind, and
/// every gene past the family-wise bar read per kind with its sign agreement.
fn print_rival_mix(header: &Header, rows: &[Row]) {
    let Some(report) = rival_report(header, rows) else {
        return;
    };
    println!(
        "\nRival mix · {} · {} · {} chair(s) per game · handicap: {}",
        if report.rivals.is_empty() {
            "(rows carry rival seats, header names no mix)".to_string()
        } else {
            report.rivals.clone()
        },
        report
            .kinds
            .iter()
            .map(|(kind, games, won)| format!("{kind}×{games} games (rival won {won})"))
            .collect::<Vec<_>>()
            .join(" · "),
        report.rival_chairs,
        handicap_read(header)
    );
    if let Some(graded) = &report.graded {
        let rate = 100.0 * graded.wins as f64 / graded.measured_seats.max(1) as f64;
        let elim = 100.0 * graded.eliminations as f64 / graded.measured_seats.max(1) as f64;
        let ratio = graded
            .score_ratio_median
            .map_or_else(|| "—".to_string(), |v| format!("{v:.2}x"));
        let taken = graded
            .cities_taken_mean
            .map_or_else(|| "—".to_string(), |v| format!("{v:.2}"));
        let our_t = graded
            .our_win_turn_median
            .map_or_else(|| "—".to_string(), |t| format!("t{t}"));
        let riv_t = graded
            .rival_win_turn_median
            .map_or_else(|| "—".to_string(), |t| format!("t{t}"));
        let sci_t = graded
            .rival_science_turn_median
            .map_or_else(|| "—".to_string(), |t| format!("t{t}"));
        println!(
            "  graded: wins {}/{} ({:.1}%) · elim {}/{} ({:.1}%) · score/rival {} · \
             captures/game {} ({} w/ capture) · median end our={} rival={} rival-sci={}",
            graded.wins,
            graded.measured_seats,
            rate,
            graded.eliminations,
            graded.measured_seats,
            elim,
            ratio,
            taken,
            graded.games_with_capture,
            our_t,
            riv_t,
            sci_t,
        );
        if !graded.our_wins_by_victory.is_empty() || !graded.rival_wins_by_victory.is_empty() {
            let fmt_map = |m: &BTreeMap<String, usize>| {
                if m.is_empty() {
                    "none".to_string()
                } else {
                    m.iter()
                        .map(|(k, v)| format!("{k} {v}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            };
            println!(
                "  victories: ours [{}] · rivals [{}]",
                fmt_map(&graded.our_wins_by_victory),
                fmt_map(&graded.rival_wins_by_victory),
            );
        }
    }
    if report.genes.is_empty() {
        println!(
            "  no gene past the family-wise bar |z|≥{:.2}, so no sign agreement to read",
            report.family_z
        );
        return;
    }
    let cell = |(delta, se, seats): (f64, f64, usize)| {
        if se.is_finite() {
            format!("{:+.1}±{:.1} ({seats})", 100.0 * delta, 100.0 * se)
        } else {
            format!("{:+.1} ({seats})", 100.0 * delta)
        }
    };
    println!(
        "  {:<28} {:>9} {} {:>8}",
        format!("past |z|≥{:.2}", report.family_z),
        "all pp",
        report
            .kinds
            .iter()
            .map(|(kind, _, _)| format!("{kind:>20}"))
            .collect::<Vec<_>>()
            .join(" "),
        "signs"
    );
    for (tag, delta, per_kind, agree) in &report.genes {
        println!(
            "  {:<28} {:>+9.1} {} {:>8}",
            tag,
            100.0 * delta,
            per_kind
                .iter()
                .map(|&value| format!("{:>20}", cell(value)))
                .collect::<Vec<_>>()
                .join(" "),
            if *agree { "agree" } else { "SPLIT" }
        );
    }
    println!(
        "  win Δpp ± one clustered standard error (measured seats) in the games whose fixed rival was \
         of each kind; `agree` = every kind's sign is the whole batch's, `SPLIT` = a gene that pays \
         against one rival and not another. The rival seat itself prices no gene."
    );
}

/// ⭐ THE LIVE LOSS CENSUS the screen is read against: how the live
/// Civilization VI verification seat's games ended when a rival won, from
/// the Hall of Fame census in
/// `docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md`
/// — diplomatic 32 : culture 27 : religious 8 : science 4 : domination 1.
/// The board the screen plays is not that board (science and diplomatic land
/// past its clock; conversion decides most of its early endings), and the
/// drift meter says by how much.
const LIVE_LOSS_CENSUS: [(&str, usize); 5] = [
    ("diplomatic", 32),
    ("culture", 27),
    ("religious", 8),
    ("science", 4),
    ("domination", 1),
];
const LIVE_LOSS_CENSUS_SOURCE: &str =
    "docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md";

/// Where the live ladder's own record is read from when `--analyze` runs in
/// a checkout: its `attempts[].victory_type` are the endings of every
/// finished live game, ours or a rival's.
const LIVE_LADDER_JSON: &str = "docs/civ6_ladder.json";

/// A live `victory_type` as the screen names the ending, or `None` for a
/// value that is not an ending (`VICTORY_DEFAULT`, an unfinished game).
fn live_ending(victory_type: &str) -> Option<&'static str> {
    match victory_type {
        "VICTORY_SCORE" => Some("score"),
        "VICTORY_DIPLOMATIC" => Some("diplomatic"),
        "VICTORY_CULTURE" => Some("culture"),
        "VICTORY_RELIGIOUS" => Some("religious"),
        "VICTORY_TECHNOLOGY" => Some("science"),
        "VICTORY_CONQUEST" => Some("domination"),
        _ => None,
    }
}

/// The live ladder's endings from `docs/civ6_ladder.json`, if the file is
/// readable here and carries any: ending → games.
fn live_ladder_endings(path: &str) -> Option<BTreeMap<&'static str, usize>> {
    let text = std::fs::read_to_string(path).ok()?;
    let ladder: serde_json::Value = serde_json::from_str(&text).ok()?;
    let mut endings: BTreeMap<&'static str, usize> = BTreeMap::new();
    for attempt in ladder.get("attempts")?.as_array()? {
        if let Some(ending) = attempt
            .get("victory_type")
            .and_then(serde_json::Value::as_str)
            .and_then(live_ending)
        {
            *endings.entry(ending).or_default() += 1;
        }
    }
    (!endings.is_empty()).then_some(endings)
}

/// ⭐ THE DRIFT METER: the batch's share of games ended by each condition
/// beside the live seat's, so a reader sees which lanes the screen is not
/// exercising before reading a lane gene's column.
struct DriftMeter {
    /// Games in the batch, and per ending its games.
    games: usize,
    batch: BTreeMap<&'static str, usize>,
    /// The live ladder's own endings, when `LIVE_LADDER_JSON` was readable.
    ladder: Option<BTreeMap<&'static str, usize>>,
}

/// The six endings in the lobby's order, then `unfinished`.
const DRIFT_ENDINGS: [&str; 7] = [
    "science",
    "culture",
    "religious",
    "diplomatic",
    "domination",
    "score",
    "unfinished",
];

impl DriftMeter {
    fn share(count: usize, total: usize) -> f64 {
        if total == 0 {
            0.0
        } else {
            count as f64 / total as f64
        }
    }

    fn json(&self) -> serde_json::Value {
        let ladder_total: usize = self.ladder.iter().flat_map(|l| l.values()).sum();
        let census_total: usize = LIVE_LOSS_CENSUS.iter().map(|(_, n)| n).sum();
        serde_json::json!({
            "unit": "share of games ended by each condition",
            "games": self.games,
            "batch": DRIFT_ENDINGS.iter().map(|ending| {
                let games = self.batch.get(ending).copied().unwrap_or(0);
                (ending.to_string(), serde_json::json!(Self::share(games, self.games)))
            }).collect::<serde_json::Map<_, _>>(),
            "live_ladder": self.ladder.as_ref().map(|ladder| serde_json::json!({
                "source": LIVE_LADDER_JSON,
                "games": ladder_total,
                "shares": ladder.iter().map(|(ending, n)| {
                    (ending.to_string(), serde_json::json!(Self::share(*n, ladder_total)))
                }).collect::<serde_json::Map<_, _>>(),
            })),
            "live_loss_census": {
                "source": LIVE_LOSS_CENSUS_SOURCE,
                "games": census_total,
                "shares": LIVE_LOSS_CENSUS.iter().map(|(ending, n)| {
                    (ending.to_string(), serde_json::json!(Self::share(*n, census_total)))
                }).collect::<serde_json::Map<_, _>>(),
            },
        })
    }
}

/// The meter over the batch's games, or `None` for a batch with no games.
fn drift_meter(rows: &[Row]) -> Option<DriftMeter> {
    drift_meter_with(rows, LIVE_LADDER_JSON)
}

fn drift_meter_with(rows: &[Row], ladder_path: &str) -> Option<DriftMeter> {
    let mut first_of_game: BTreeMap<GameKey, &Row> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.kind == "game") {
        first_of_game.entry(row.game_key()).or_insert(row);
    }
    if first_of_game.is_empty() {
        return None;
    }
    let mut batch: BTreeMap<&'static str, usize> = BTreeMap::new();
    for row in first_of_game.values() {
        let ending = DRIFT_ENDINGS
            .iter()
            .copied()
            .find(|ending| *ending == row.victory)
            .unwrap_or("unfinished");
        *batch.entry(ending).or_default() += 1;
    }
    Some(DriftMeter {
        games: first_of_game.len(),
        batch,
        ladder: live_ladder_endings(ladder_path),
    })
}

/// The drift table: one row per ending, the batch's share beside the live
/// ladder's (when its JSON is readable here) and the live loss census.
fn print_drift_meter(rows: &[Row]) {
    let Some(meter) = drift_meter(rows) else {
        return;
    };
    let ladder_total: usize = meter.ladder.iter().flat_map(|l| l.values()).sum();
    let census_total: usize = LIVE_LOSS_CENSUS.iter().map(|(_, n)| n).sum();
    println!(
        "drift · share of games ended by each condition · {} batch games · live loss census {} rival \
         wins ({LIVE_LOSS_CENSUS_SOURCE}){}",
        meter.games,
        census_total,
        match &meter.ladder {
            Some(_) => format!(" · live ladder {ladder_total} finished games ({LIVE_LADDER_JSON})"),
            None => format!(" · {LIVE_LADDER_JSON} not readable here, ladder column omitted"),
        }
    );
    println!(
        "  {:<11} {:>9} {:>13}{}",
        "ending",
        "batch",
        "live losses",
        if meter.ladder.is_some() {
            format!(" {:>12}", "live ladder")
        } else {
            String::new()
        }
    );
    for ending in DRIFT_ENDINGS {
        let batch = DriftMeter::share(meter.batch.get(ending).copied().unwrap_or(0), meter.games);
        let census = LIVE_LOSS_CENSUS
            .iter()
            .find(|(name, _)| *name == ending)
            .map(|(_, n)| format!("{:>12.0}%", 100.0 * DriftMeter::share(*n, census_total)))
            .unwrap_or_else(|| format!("{:>13}", "-"));
        let ladder = meter
            .ladder
            .as_ref()
            .map(|ladder| {
                format!(
                    " {:>11.0}%",
                    100.0
                        * DriftMeter::share(ladder.get(ending).copied().unwrap_or(0), ladder_total)
                )
            })
            .unwrap_or_default();
        println!("  {ending:<11} {:>8.0}% {census}{ladder}", 100.0 * batch);
    }
    println!(
        "  the live loss census is how the live seat's games ended when a RIVAL won; the ladder column \
         is every finished live game, ours included. A lane the batch never ends on is a lane its \
         genes cannot pay through on the win axis — read their share column."
    );
}

/// One line naming the binary a batch was played by, printed before the first
/// game and again by `--analyze`.
///
/// An unstamped or dirty build is called out here rather than left for the
/// ledger to discover hours later: `tools/genes.py` refuses both, and
/// the cheapest moment to learn that is before the batch starts.
fn build_line(header: &Header) -> String {
    let build = &header.build;
    if build.genes_sha256.is_empty() {
        return "build: pre-fingerprint — this file predates the build stamp (2026-08-23)"
            .to_string();
    }
    let short = |sha: &str| sha.chars().take(12).collect::<String>();
    let revision = if build.commit.is_empty() {
        format!(
            "⚠ UNSTAMPED ({}) — set CIVVIS_COMMIT, or the ledger will refuse this batch",
            build.commit_source
        )
    } else {
        format!(
            "{} ({}{})",
            short(&build.commit),
            build.commit_source,
            if build.dirty {
                ", ⚠ DIRTY TREE — the ledger will refuse this batch"
            } else {
                ""
            }
        )
    };
    format!(
        "build: {revision} · {} genes sha {} · binary sha {}",
        header.genes.len(),
        short(&build.genes_sha256),
        if build.binary_sha256.is_empty() {
            "unknown".to_string()
        } else {
            short(&build.binary_sha256)
        }
    )
}

/// Actual against intended, in seats.
///
/// ⚠ THE ANALYSIS MUST NOT BE ABLE TO PRESENT A TRUNCATED RUN AS A COMPLETED
/// ONE. P10 stopped at 5,858 of a planned 10,000 games at the operator's
/// request — a legitimate decision that left an artefact which read like a
/// finished screen. Every printed table now says which it is, and a file
/// written before pre-registration says that instead of guessing.
fn completeness_line(header: &Header, seats: usize) -> String {
    let target = header.batch.intended_seats();
    if target == 0 {
        return "⚠ batch size was not pre-registered: this file predates pre-registration \
                (2026-08-23), so actual cannot be read against intended"
            .to_string();
    }
    let window = format!(
        "seeds {}..{} reserved",
        header.batch.seed_first, header.batch.seed_last
    );
    let percent = 100.0 * seats as f64 / target as f64;
    if seats < target {
        format!(
            "⚠⚠ PARTIAL SCREEN · {seats} of {target} intended seats \
             ({percent:.1}%) · {window} — a truncated run, not a completed one"
        )
    } else {
        format!("screen complete · {seats} of {target} intended seats ({percent:.1}%) · {window}")
    }
}

fn usage() -> ! {
    eprintln!(
        "the screen: gene_screen [--games N] [--start-seed N] [--jobs N] [--genes tag,tag,...] \
         [--target-games N] [--out PATH] [--append] [--quiet] [--p-on 0.25] [--p-default-on 0.75]\n       \
         a standard self-play screen draws five costly, losing default-off genes at 0.05 (see docs/GENE_SCREEN.md); \
         pass --p-on 0.25 for the uniform default-off rate\n       \
         [--target-mix civvis,science,culture,religion,diplomatic,domination,score] (independent per seat; repetitions weight a target)\n       \
         (6 majors, 74x46 continents, 9 city-states, online/250, all six lanes, every seat its own \
         random genome, shuffled civs — the one shape the ledger accepts)\n       \
         probe only, NOT a ledger source: [--turn-structure simultaneous [--planners N]] (every seat plans against the board at the top of the turn, the seats in parallel across N threads, default one per major; a different, faster game) [--contested] [--contested-field lane,lane] \
         [--contested-field-genes lanes|tag,tag] [--native-competitions] [--no-native-competitions] \
         [--players N] [--turns N] [--width N] \
         [--height N] [--city-states N] [--speed ID] [--map ID] [--victories a,b,...] [--stock-civs]\n       \
         still the screen (all lanes live across the batch): [--victory-mask rotate:N] closes N of the \
         five real conditions per game from its seed, score always on, C(5,N) masks at equal shares; \
         [--victory-mask cycle:none,diplomatic,diplomatic+religious] plays the named masks in turn by \
         seed (lanes joined with +, none closes nothing, a repeat weights its mask)\n       \
         the majors' rung: [--difficulty RUNG] (default {}) or [--difficulty-rotate king:1,emperor:2,immortal:1] \
         drawn per game from the seed in those shares; barbarians stay at {}\n       \
         the rival mix: [--rivals firaxis-mix] seats one fixed opponent per game — legacy anchor / \
         STOCK agent (AdvancedAi::new, not the deployment genome) retargeted at an August-census lane / \
         random genome, in turn — that is not measured\n       \
         the faithful field: [--rivals firaxis-faithful] seats the deployment genome in EVERY rival chair \
         (no rotation), built from the ledger alone so no arm's draw or --live-genome reaches it, each chair \
         on a lane hashed from (seed, chair) over science 390 : culture 59 : religious 6 : own choice 50; the live \
         shape since 2026-10-31 is the screen's own default board (6p 74x46 continents, 9 city-states = Small), \
         so add only --difficulty immortal|deity --handicap rivals --rival-chairs 5 \
         (the Lv 7 corpus of 2026-10-30 was 4p Tiny: --players 4 --width 60 --height 38 --city-states 6 --map pangaea)\n       \
         the calibrated faithful field: [--rival-rung RUNG|-N] the rival chairs play a lower rung's \
         YIELD bonus (bonus start units, era boosts, combat strength and XP stay on the game's rung), \
         named or N rungs below each game's, needs --handicap rivals; [--rival-pace] every faithful chair's \
         city horizon follows the live Immortal field's curve (4/5/6/7/9/10/11 at t40/60/80/100/150/175/225, \
         the King field's 2/4/4/5/7/8/10 at --difficulty king, one chair per game +2); both need --rivals \
         firaxis-faithful; [--seat-pace] every measured seat's city horizon follows the live seat's own \
         curve (3/4/5/6/8/9/10 at t40/60/80/100/150/175/225), for absolute-rate reads of genes that do not \
         change expansion (it masks any that do)\n       \
         the rival trajectories: [--trace] writes every major's economy (cities, population, yields, tourism, \
         tourists, techs, civics, wonders, districts) at turns 10..100 by tens, 125, 150, 175, 200, 225 onto its \
         row as `trace`; rows are unchanged without it; [--journal SEED[,SEED]] writes those seeds' \
         measured and pinned seats' reasoning (strategy, war, diplomacy, research and city decisions) to \
         <out>.journal.<seed>.txt\n       \
         [--replay-game INDEX] runs only the zero-based game in the original --games N --start-seed S batch. \
         Pass its original setup flags. Writes one diagnostic JSON document to a new --out path.\n       \
         [--replay-flip SEAT:TAG] toggles one gene outside a version family on one measured seat \
         after the original draw. Requires --replay-game. Seats start at zero.\n       \
         [--replay-target SEAT:LANE] replaces one measured seat's request with an enabled victory \
         or civvis after the draw. Requires --replay-game.\n       \
         [--replay-family SEAT:TAG=on|off] selects exactly this version (on) or clears its whole \
         family (off) on one measured seat after the draw. Requires --replay-game. Choose at most \
         one of --replay-flip, --replay-target and --replay-family.\n       \
         the same games the slow way: [--no-kept-yields] derives every city yield a planning view is asked \
         for instead of keeping it between the plan's passes; [--audit-kept-yields] keeps them, derives every \
         reused one again and panics on a difference; neither changes a row\n       \
         the handicapped rivals: [--handicap all|rivals] (default all; rivals exempts every measured seat from \
         the rung's bonuses so only the rival chairs play with them, as the live seat meets Emperor) \
         [--rival-chairs N] (default 1, at most players-1); both need --rivals\n       \
         (--contested pins one rival seat per lane to actually pursue it — {} by default — and turns \
         on native scored competitions, the only recurring native route to the {DIPLOMATIC_VICTORY_POINTS} \
         Diplomatic Victory Points that lane needs)\n       \
         the fidelity run, NOT a screen: [--deployment-genome] every measured seat plays the genome the ledger ships, no gene is screened, and the file prices nothing — the shape `civ6_trajectory_fidelity.py` compares against the live seat\n       \
         [--live-genome FILE] set unscreened genes from why.log, a run summary or a literal tag list. Older live records lack production flags and use this build's production defaults. [--host-only-p P] every measured seat keeps each host-only gene (on in every seat, never screened) with probability P and switches the rest off, writing them on the row as `host_only_off`, to price them.
       gene_screen --analyze PATH [PATH ...] [--json OUT] [--interactions] [--denial] [--top N] [--by-civ TAG] [--mask KEY]\n       \
         --mask KEY reads only the games that closed exactly those lanes: none, diplomatic, diplomatic+religious, ...\n       \
         gene_screen --list",
        civvis::game::default_difficulty(),
        SCREEN_BARBARIAN_DIFFICULTY,
        CONTESTED_FIELD.join("+")
    );
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if present(&args, "--help") || present(&args, "-h") {
        usage();
    }
    let unknown = unknown_flags(&args);
    if !unknown.is_empty() {
        eprintln!(
            "gene_screen: unknown flag(s) {}: this build does not read them, and \
             ignoring them would run a different screen (see --help)",
            unknown.join(" ")
        );
        std::process::exit(2);
    }
    let games_to_play = number(&args, "--games", 200).max(1) as usize;
    let replay_flags = [
        "--replay-game",
        "--replay-flip",
        "--replay-target",
        "--replay-family",
    ];
    let replay_game = replay_flags
        .iter()
        .any(|flag| present(&args, flag))
        .then(|| {
            replay::index(&args, games_to_play).unwrap_or_else(|error| {
                eprintln!("gene_screen: {error}");
                std::process::exit(2);
            })
        });
    let mut genes = gene_table();
    // `--live-genome`: price genes against the genome the live seat plays.
    // The live seat forces some 300 tags beside the ledger's defaults, and a
    // gene that only matters beside a forced one (a faith war only opens
    // under `faith-war-before-the-flip-2`) reads as something else against
    // the deployment genome.
    if let Some(path) = text(&args, "--live-genome") {
        let on = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| live_genome_tags(&text))
            .and_then(|on| {
                // An empty file would turn every gene off: refuse it.
                if on.is_empty() {
                    Err("names no tags".to_string())
                } else {
                    Ok(on)
                }
            })
            .unwrap_or_else(|error| {
                eprintln!("--live-genome {path}: {error}");
                std::process::exit(2);
            });
        let unknown = apply_live_genome(&mut genes, &on);
        eprintln!(
            "live genome: {} of {} genes on from {path}; {} named tag(s) this build does not carry",
            genes.iter().filter(|gene| gene.default_on).count(),
            genes.len(),
            unknown.len()
        );
    }
    let genes = genes;

    if present(&args, "--list") {
        println!(
            "{} genes (bit order) · default = the deployment genome (docs/gene_ledger.json) · \
             p = base on-probability ({P_ON} / {P_DEFAULT_ON} for a default-on gene; \
             see --help for tournament cost limits)",
            genes.len()
        );
        let tags: Vec<String> = genes.iter().map(|gene| gene.tag.to_string()).collect();
        for family in families_of(&tags) {
            println!(
                "family {}: {} — a seat plays at most one version",
                tags[family[0]],
                family
                    .iter()
                    .map(|&i| tags[i].as_str())
                    .collect::<Vec<_>>()
                    .join(" · ")
            );
        }
        for (i, gene) in genes.iter().enumerate() {
            let verdict = civvis::ai::ledger_verdict(gene.tag)
                .map(|row| row.verdict.as_str())
                .unwrap_or("unmeasured");
            println!(
                "{i:>3}  {:<28} {:<32} universe:{} stock:{} default:{} ledger:{:<10} p:{:.2}",
                gene.tag,
                gene.field,
                if gene.after_setup_on { "on " } else { "off" },
                if gene.stock_on { "on " } else { "off" },
                if gene.default_on { "on " } else { "off" },
                verdict,
                if gene.default_on { P_DEFAULT_ON } else { P_ON },
            );
        }
        return;
    }

    if let Some(index) = args.iter().position(|arg| arg == "--analyze") {
        let paths: Vec<String> = args[index + 1..]
            .iter()
            .take_while(|arg| !arg.starts_with("--"))
            .cloned()
            .collect();
        if paths.is_empty() {
            eprintln!("--analyze needs at least one JSONL path");
            usage();
        }
        let (header, rows) = read_rows(&paths);
        let rows = match text(&args, "--mask") {
            Some(key) => {
                let rows = rows_in_mask(rows, &key);
                if !rows.iter().any(|row| row.kind == "game") {
                    eprintln!("--mask {key}: no game in these rows closed exactly those lanes");
                    std::process::exit(2);
                }
                rows
            }
            None => rows,
        };
        let analysis = ScreenAnalysis::new(&header, &rows);
        print_table(&header, &rows, &analysis);
        if let Some(path) = text(&args, "--json") {
            write_json_summary(&path, &header, &rows, &analysis);
        }
        if let Some(tag) = text(&args, "--by-civ") {
            print_by_civ(&header, &rows, &tag);
        }
        if present(&args, "--denial") {
            let top = args
                .iter()
                .any(|arg| arg == "--top")
                .then(|| number(&args, "--top", 20).max(1) as usize);
            print_denial(&header, &rows, top);
        }
        if present(&args, "--interactions") {
            let top = number(&args, "--top", 20).max(1) as usize;
            print_interactions(
                &header,
                &rows,
                "win rate",
                100.0,
                "pp",
                |row| f64::from(u8::from(row.win)),
                top,
            );
            print_interactions(
                &header,
                &rows,
                "score share",
                100.0,
                "pp",
                |row| row.score_share,
                top,
            );
        }
        return;
    }

    for retired in [
        "--pairs",
        "--target-pairs",
        "--anchor-pairs",
        "--design",
        "--single-seat",
        "--field",
        "--baseline",
        "--p-helps",
        "--p-hurts",
        "--p-unresolved",
    ] {
        if present(&args, retired) {
            eprintln!(
                "{retired} belonged to the paired designs, which are gone: every seat now draws its own \
                 genome independently. Size the batch with --games N (one game = {SCREEN_PLAYERS} seats at \
                 the screen) and tune the draw with --p-on / --p-default-on."
            );
            std::process::exit(2);
        }
    }

    let start_seed = number(&args, "--start-seed", 26_081_900) as u64;
    // ⭐ PRE-REGISTER THE SIZE. A single-session batch declares it by playing
    // it, so `--games` is the default target and no operator has to remember a
    // second flag. `--target-games` is for the screen deliberately split over
    // `--append` sessions: each segment declares its share of the whole on its
    // own disjoint start seed, and `--analyze` sums them. Either way the
    // header carries the intention before the first game finishes, so a run
    // that stops early is visibly partial instead of quietly complete.
    let target_games = number(&args, "--target-games", games_to_play as i64).max(1) as usize;
    // ⚠ THE SCREEN IS ONE SHAPE (operator, 2026-08-22). Every default below
    // is a leg of it, and a batch that changes one is a probe, not the screen:
    // `tools/genes.py` refuses a source that does not match. The shape is
    // Civilization VI's own six-player row (`CIV6_MAP_SIZES`, "small": 74x46,
    // nine city-states, three continents) so the games the ledger is read from
    // are the games the deployment shape plays, not a cheaper stand-in.
    let players = number(&args, "--players", SCREEN_PLAYERS as i64).max(2) as usize;
    let target_mix_text = text(&args, "--target-mix")
        .unwrap_or_else(|| civvis::ai::player::TRAINING_TARGETS.to_string());
    let target_mix = civvis::ai::player::parse_targets(&target_mix_text).unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(2);
    });
    let width = number(&args, "--width", SCREEN_WIDTH as i64) as i32;
    let height = number(&args, "--height", SCREEN_HEIGHT as i64) as i32;
    let city_states = number(&args, "--city-states", SCREEN_CITY_STATES as i64).max(0) as usize;
    let jobs = number(&args, "--jobs", civvis::parallel::default_jobs() as i64).max(1) as usize;
    let quiet = present(&args, "--quiet");
    // See `HOST_JOIN_OFF`.
    if present(&args, "--no-host-join") {
        let _ = HOST_JOIN_OFF.set(());
    }
    // See `VIEW_YIELDS`. The audit wins when both are given: it is the one
    // that can fail.
    if present(&args, "--audit-kept-yields") {
        let _ = VIEW_YIELDS.set(ViewYields::Audited);
    } else if present(&args, "--no-kept-yields") {
        let _ = VIEW_YIELDS.set(ViewYields::Derived);
    }
    // ⚠ Stock seating is a FIXED civ per seat (Rome, Egypt, Greece, China…),
    // and on the first 250-pair run seats 0 and 2 won twice as often as seat 3
    // whoever sat there. Shuffling per map is a leg of the screen;
    // `--stock-civs` is the probe escape.
    let randomize_civs = !present(&args, "--stock-civs");
    // ⚠ THE LANES DECIDE WHICH GENES CAN EVEN ACT, so the screen leaves all six
    // live and the ledger reads one world. Restricting them (`--victories
    // domination,score`) once gave the war and siege genes a game that did not
    // end by conversion at turn 149; that was a second regime, its columns were
    // never comparable with the six-lane ones, and it is now a probe rather
    // than a ledger source. Continents is what de-biases the religion lane
    // now: 48% of Pangaea endings were conversions against 28% here.
    let victories = match text(&args, "--victories") {
        None => civvis::game::VictoryConditions::default(),
        Some(list) => civvis::game::VictoryConditions::parse(&list).unwrap_or_else(|why| {
            eprintln!(
                "--victories: {why}; choose from {:?}",
                civvis::game::VictoryConditions::NAMES
            );
            std::process::exit(2);
        }),
    };
    // ⭐ THE ROTATING VICTORY MASK. Per game, from the seed, N of the five
    // real conditions are closed and score stays on; every lane is live
    // across the batch, so this is still the standard shape (`shape_of`).
    let victory_mask = text(&args, "--victory-mask").map(|spec| {
        let mask = VictoryMask::parse(&spec).unwrap_or_else(|why| {
            eprintln!("--victory-mask: {why}");
            std::process::exit(2);
        });
        let lanes = mask.lanes(victories);
        if mask.fewest_open(victories) == 0 {
            eprintln!(
                "--victory-mask {spec}: only {} real conditions are enabled ({}); a mask must \
                 leave at least one open every game (a fixed restriction is --victories)",
                lanes.len(),
                lanes.join(",")
            );
            std::process::exit(2);
        }
        if let Some(lane) = mask
            .cycle
            .iter()
            .flatten()
            .find(|lane| !victories.is_enabled(lane))
        {
            eprintln!(
                "--victory-mask {spec}: {lane} is already disabled by --victories, so no game \
                 could close it"
            );
            std::process::exit(2);
        }
        mask
    });
    // ⭐ THE MAJORS' RUNG. One rung for every game, or a weighted rotation
    // drawn per game from the seed. Provenance in the header, not a shape
    // leg; the barbarian seat keeps its own rung either way.
    let rules = civvis::rules::Rules::embedded();
    let known_rungs = difficulty_ladder(&rules);
    let difficulty = text(&args, "--difficulty").unwrap_or_else(civvis::game::default_difficulty);
    if !known_rungs.contains(&difficulty.as_str()) {
        eprintln!("unknown --difficulty {difficulty:?}; choose one of {known_rungs:?}");
        std::process::exit(2);
    }
    let difficulty_rotate = text(&args, "--difficulty-rotate").map(|spec| {
        DifficultyRotation::parse(&spec, &known_rungs).unwrap_or_else(|why| {
            eprintln!("--difficulty-rotate: {why}");
            std::process::exit(2);
        })
    });
    if difficulty_rotate.is_some() && present(&args, "--difficulty") {
        eprintln!("--difficulty and --difficulty-rotate name the majors' rung two ways; pass one");
        std::process::exit(2);
    }
    // ⭐ THE RIVAL MIX. One chair per game plays a fixed opponent that is
    // never measured; see `RIVAL_KINDS`.
    // ⭐ `firaxis-faithful` seats the deployment genome in every rival chair
    // instead of the rotation; see `FAITHFUL_KIND`.
    // ⭐ `oldguard` seats `AdvancedAi::legacy()` in every rival chair; see
    // `OLDGUARD_KIND`.
    let (rivals, faithful, oldguard) = match text(&args, "--rivals").as_deref() {
        None | Some("none") => (false, false, false),
        Some("firaxis-mix") => (true, false, false),
        Some(FAITHFUL_KIND) => (true, true, false),
        Some(OLDGUARD_KIND) => (true, false, true),
        Some(other) => {
            eprintln!(
                "unknown --rivals {other:?}; use firaxis-mix, {FAITHFUL_KIND}, {OLDGUARD_KIND}, or none"
            );
            std::process::exit(2);
        }
    };
    let trace = present(&args, "--trace");
    let handicap_arg = text(&args, "--handicap");
    let rival_chairs_arg =
        present(&args, "--rival-chairs").then(|| number(&args, "--rival-chairs", 1).max(0) as u64);
    // ⭐ THE CALIBRATION KNOBS (2026-10-31): the faithful field held DOWN to
    // the live Immortal field. Both need the faithful chairs, and the rung
    // needs `--handicap rivals`, or it would reach a measured seat too.
    let rival_rung = text(&args, "--rival-rung").map(|spec| {
        RivalRung::parse(&spec, &known_rungs).unwrap_or_else(|why| {
            eprintln!("{why}");
            std::process::exit(2);
        })
    });
    let rival_pace = present(&args, "--rival-pace");
    // ⭐ `--seat-pace`: every measured seat settles to the live seat's own
    // city curve. Opt-in, for absolute-rate reads of genes that do not change
    // expansion: it masks any gene that does.
    let seat_pace = present(&args, "--seat-pace");
    // ⭐ `--journal SEED[,SEED]`: the measured seats of these seeds, and the
    // seat `--live-genome` pins, write their reasoning journal beside the
    // rows. Diagnostic only: no row changes.
    let journal_seeds: BTreeSet<u64> = text(&args, "--journal")
        .map(|spec| {
            spec.split(',')
                .map(|seed| {
                    seed.trim().parse().unwrap_or_else(|_| {
                        eprintln!("--journal takes seeds separated by commas, not {seed:?}");
                        std::process::exit(2);
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // ⭐ `--rival-victory-pace PCT`: the rival chairs' space projects cost PCT
    // percent. The native field turns its science into a launch faster than
    // the live Firaxis AI (see docs/GENE_SCREEN.md).
    let rival_victory_pace = present(&args, "--rival-victory-pace")
        .then(|| number(&args, "--rival-victory-pace", 100).clamp(1, 1000) as u32);
    // ⭐ `--rival-late-science PCT`: the rival chairs keep PCT percent of their
    // Science from Online turn 100 (`GameOptions::ai_late_science_pct`).
    let rival_late_science = present(&args, "--rival-late-science")
        .then(|| number(&args, "--rival-late-science", 100).clamp(1, 1000) as u32);
    // ⭐ `--rival-live-yields`: the rival chairs make the live AI's
    // Production, Science and Culture a citizen, whatever genome they play
    // (`GameOptions::ai_yield_curve`).
    let rival_live_yields = present(&args, "--rival-live-yields");
    // ⭐ `--rival-space-floor TECHS`: no rival space project before TECHS techs
    // (`GameOptions::ai_space_tech_floor`).
    let rival_space_floor = present(&args, "--rival-space-floor")
        .then(|| number(&args, "--rival-space-floor", 0).clamp(0, 200) as u32)
        .filter(|floor| *floor > 0);
    if (rival_victory_pace.is_some()
        || rival_late_science.is_some()
        || rival_space_floor.is_some()
        || rival_live_yields)
        && (!(faithful || oldguard) || handicap_arg.as_deref() != Some(HANDICAP_RIVALS))
    {
        eprintln!(
            "--rival-victory-pace, --rival-late-science, --rival-space-floor and \
             --rival-live-yields act on the handicapped rival chairs, \
             so they need --rivals {FAITHFUL_KIND}|{OLDGUARD_KIND} and --handicap rivals"
        );
        std::process::exit(2);
    }
    // ⭐ `--rival-war-pace PCT`: the rival chairs declare on the measured
    // seats with the live-fitted hazard, its odds at PCT percent. See
    // `rival_war_pace`.
    let rival_war_pace = present(&args, "--rival-war-pace")
        .then(|| number(&args, "--rival-war-pace", 100).clamp(1, 10_000) as u32);
    // ⭐ `--rival-walls PCT`: only PCT percent of a chair's cities may raise
    // walls; the rest build a soldier (`rival_war_pace::veto_walls`).
    let rival_walls = present(&args, "--rival-walls")
        .then(|| number(&args, "--rival-walls", 100).clamp(0, 100) as u32);
    // ⭐ `--seat-civ CIV`: every measured seat plays CIV (the live seat's
    // civilization), the rest of the field drawn as before. See `seated_civs`.
    let seat_civ = text(&args, "--seat-civ");
    if let Some(civ) = &seat_civ {
        if !civvis::leader_roster::all()
            .iter()
            .any(|record| record.available && record.civ == *civ)
        {
            eprintln!("--seat-civ {civ}: not a selectable civilization");
            std::process::exit(2);
        }
    }
    if seat_civ.is_some() && !rivals {
        eprintln!(
            "--seat-civ names the measured seat beside the rival chairs, so it needs --rivals"
        );
        std::process::exit(2);
    }
    // ⭐ `--rival-host-tactics`: the chairs' land fighters near a measured
    // seat strike, pick targets and hold at the live host's fitted rates
    // (`civvis::host_tactics`). `--chair-tactics-census` reads how the chairs
    // fight onto each measured row and changes nothing.
    let rival_host_tactics = present(&args, "--rival-host-tactics");
    let chair_tactics_census = present(&args, "--chair-tactics-census");
    // ⭐ `--rival-mod NAME`: every rival chair plays under that Civilization
    // VI AI mod's AI-only rules (`rival_mod_bundles`).
    let rival_mod = text(&args, "--rival-mod");
    if let Some(name) = &rival_mod {
        if rival_mod_bundles(name).is_none() {
            eprintln!(
                "unknown --rival-mod {name:?}; use {}",
                RIVAL_MODS.join(", ")
            );
            std::process::exit(2);
        }
        if !rivals {
            eprintln!("--rival-mod sets the rival chairs' rules, so it needs --rivals");
            std::process::exit(2);
        }
        if (name == RHAI_LIVE || name == RHAI_MOODS)
            && !(rival_host_tactics
                && present(&args, "--rival-war-pace")
                && handicap_arg.as_deref() == Some(HANDICAP_RIVALS))
        {
            eprintln!(
                "--rival-mod {name} needs --handicap rivals, --rival-host-tactics and --rival-war-pace"
            );
            std::process::exit(2);
        }
    }
    // ⭐ `--rival-lanes LANE:WEIGHT,…`: the victories the faithful chairs play
    // for, in place of the field's own draw. See `rival_lanes`.
    let rival_lanes = text(&args, "--rival-lanes").map(|spec| {
        rival_lanes::RivalLanes::parse(&spec).unwrap_or_else(|why| {
            eprintln!("--rival-lanes: {why}");
            std::process::exit(2);
        })
    });
    if let Some(lanes) = &rival_lanes {
        if !faithful {
            eprintln!("--rival-lanes sets the faithful chairs' lanes, so it needs --rivals {FAITHFUL_KIND}");
            std::process::exit(2);
        }
        if let Some(off) = lanes.targets().find(|t| !victories.is_enabled(t.as_str())) {
            eprintln!(
                "--rival-lanes {}: --victories leaves that victory off, so its chairs could not win",
                off.as_str()
            );
            std::process::exit(2);
        }
    }
    // ⭐ `--rival-statue PCT:FROM-TO`: see `rival_statue`. Only the handicapped
    // calibrated chairs leave the Statue alone, so only they can take it up.
    let rival_statue = text(&args, "--rival-statue").map(|spec| {
        rival_statue::RivalStatue::parse(&spec).unwrap_or_else(|why| {
            eprintln!("--rival-statue: {why}");
            std::process::exit(2);
        })
    });
    if rival_statue.is_some()
        && (!rivals_leave_the_statue(faithful, oldguard)
            || handicap_arg.as_deref() != Some(HANDICAP_RIVALS))
    {
        eprintln!(
            "--rival-statue lets the calibrated chairs build what they leave alone, so it needs \
             --rivals {FAITHFUL_KIND}|{OLDGUARD_KIND} and --handicap rivals"
        );
        std::process::exit(2);
    }
    // ⭐ `--rival-contests-diplomacy`: see `Game::contests_the_leader`.
    let rival_contests_diplomacy = present(&args, "--rival-contests-diplomacy");
    if rival_contests_diplomacy
        && (!rivals_leave_the_statue(faithful, oldguard)
            || handicap_arg.as_deref() != Some(HANDICAP_RIVALS))
    {
        eprintln!(
            "--rival-contests-diplomacy acts on the calibrated chairs, so it needs --rivals \
             {FAITHFUL_KIND}|{OLDGUARD_KIND} and --handicap rivals"
        );
        std::process::exit(2);
    }
    // ⭐ `--rival-apostle-attacks HEALTHY:HURT`: see `Game::rival_apostle_passes`.
    let rival_apostle_attacks = text(&args, "--rival-apostle-attacks").map(|spec| {
        attack_shares(&spec).unwrap_or_else(|| {
            eprintln!(
                "--rival-apostle-attacks takes two percentages, HEALTHY:HURT, such as 50:100; \
                 {spec:?} is not"
            );
            std::process::exit(2);
        })
    });
    if rival_apostle_attacks.is_some() && handicap_arg.as_deref() != Some(HANDICAP_RIVALS) {
        eprintln!(
            "--rival-apostle-attacks acts on the handicapped chairs, so it needs --handicap rivals"
        );
        std::process::exit(2);
    }
    // ⭐ `--rival-no-era-boosts`: see `without_era_boosts`.
    let rival_no_era_boosts = present(&args, "--rival-no-era-boosts");
    if rival_no_era_boosts && (!rivals || handicap_arg.as_deref() != Some(HANDICAP_RIVALS)) {
        eprintln!(
            "--rival-no-era-boosts acts on the handicapped rival chairs, so it needs --rivals and \
             --handicap rivals"
        );
        std::process::exit(2);
    }
    if (rival_host_tactics || chair_tactics_census) && !rivals {
        eprintln!(
            "--rival-host-tactics and --chair-tactics-census act on the rival chairs, so they need --rivals"
        );
        std::process::exit(2);
    }
    if (rival_war_pace.is_some() || rival_walls.is_some()) && !rivals {
        eprintln!(
            "--rival-war-pace and --rival-walls act on the rival chairs, so they need --rivals"
        );
        std::process::exit(2);
    }
    if rival_rung.is_some() && !(faithful || oldguard) {
        eprintln!("--rival-rung calibrates a fixed rival field, so it needs --rivals {FAITHFUL_KIND}|{OLDGUARD_KIND}");
        std::process::exit(2);
    }
    if rival_pace && !faithful {
        eprintln!(
            "--rival-pace calibrates the faithful field, so it needs --rivals {FAITHFUL_KIND}"
        );
        std::process::exit(2);
    }
    if rival_rung.is_some() && handicap_arg.as_deref() != Some(HANDICAP_RIVALS) {
        eprintln!(
            "--rival-rung moves the handicapped seats' yield bonus, so it needs --handicap rivals: \
             otherwise every measured seat would play it too"
        );
        std::process::exit(2);
    }
    let speed = match text(&args, "--speed") {
        None => GameSpeed::Online,
        Some(id) => GameSpeed::from_id(&id).unwrap_or_else(|| {
            eprintln!("unknown --speed {id:?}; use online|quick|standard|epic|marathon");
            std::process::exit(2);
        }),
    };
    let turns = if present(&args, "--turns") {
        number(&args, "--turns", 250).max(1) as u32
    } else {
        speed.turn_limit()
    };
    let map = match text(&args, "--map") {
        None => SCREEN_MAP,
        Some(id) => MapScript::from_id(&id).unwrap_or_else(|| {
            eprintln!("unknown --map {id:?}");
            std::process::exit(2);
        }),
    };
    // ⭐ THE FAST SELF-PLAY PROBE. `--turn-structure simultaneous` plays every
    // game under the simultaneous turn structure (`src/simultaneous.rs`): each
    // seat plans its whole turn against the board as it stood at the top of
    // the turn, so the seats deliberate at once, across `--planners` threads
    // (default one per major), and their plans are committed in seat order
    // through the ordinary rules. A 6-major game ran in 8-11 s on 4 planners
    // against 23-29 s sequential (2026-11-22). It is a different game, which
    // is why the batch is a probe and never a ledger source; the planner count
    // is an execution detail and changes nothing in it.
    let simultaneous = match text(&args, "--turn-structure").as_deref() {
        None | Some("sequential") => None,
        Some("simultaneous") => Some(number(&args, "--planners", players as i64).max(1) as usize),
        Some(other) => {
            eprintln!("--turn-structure: `{other}` is neither `sequential` nor `simultaneous`");
            std::process::exit(2);
        }
    };
    // ⭐ THE CONTESTED FIELD. `--contested` is the default field — one
    // diplomatic pursuer and one culture pursuer, the two lanes that take 83%
    // of the live seat's early losses. `--contested-field a,b` names it
    // exactly. Both make the batch a probe: it is measuring denial against a
    // board that threatens something, which is a different question from the
    // one the ledger's columns answer, and `shape_of` says so.
    let field: Vec<VictoryTarget> = match (
        present(&args, "--contested"),
        text(&args, "--contested-field"),
    ) {
        (false, None) => Vec::new(),
        (_, Some(list)) => list
            .split(',')
            .map(str::trim)
            .filter(|lane| !lane.is_empty())
            .map(|lane| {
                lane.parse::<VictoryTarget>().unwrap_or_else(|why| {
                    eprintln!(
                        "--contested-field: {why}; lanes are {}",
                        VictoryTarget::ALL
                            .iter()
                            .map(|target| target.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    std::process::exit(2);
                })
            })
            .collect(),
        (true, None) => CONTESTED_FIELD
            .iter()
            .map(|lane| lane.parse::<VictoryTarget>().expect("a known lane"))
            .collect(),
    };
    // ⚠ A field needs somebody to measure. Two, in fact: with one drawn seat
    // every gene's on-arm and off-arm would be different GAMES rather than
    // different seats of the same game, and the clustered error this screen is
    // built on would have nothing left to cluster.
    if field.len() + 2 > players {
        eprintln!(
            "--contested-field pins {} of {players} seats and the screen measures the rest;              leave at least two drawn seats (raise --players, or name fewer lanes)",
            field.len()
        );
        std::process::exit(2);
    }
    for lane in &field {
        if !victories.is_enabled(lane.as_str()) {
            eprintln!(
                "--contested-field {}: that lane is disabled by --victories, so the pinned seat                  would pursue a victory the game cannot award",
                lane.as_str()
            );
            std::process::exit(2);
        }
    }
    if victory_mask.is_some() && !field.is_empty() {
        eprintln!(
            "--victory-mask cannot be combined with a contested field: the mask would close the \
             pinned pursuer's lane in some games and it would chase a victory the game cannot award"
        );
        std::process::exit(2);
    }
    if rivals && !field.is_empty() {
        eprintln!("--rivals cannot be combined with a contested field: the field already pins rival seats");
        std::process::exit(2);
    }
    // Two players is a duel: one rival chair and one measured seat. Until
    // 2026-12-22 this asked for three, so the live duel had no screen.
    if rivals && players < 2 {
        eprintln!("--rivals seats at least one fixed opponent per game and measures the rest; needs --players 2 or more");
        std::process::exit(2);
    }
    // ⭐ THE HANDICAPPED RIVALS: who plays the rung's bonuses, and how many
    // chairs the rival takes. See `rival_settings`.
    let (handicap_rivals, rival_chairs) =
        rival_settings(handicap_arg.as_deref(), rival_chairs_arg, rivals, players).unwrap_or_else(
            |why| {
                eprintln!("{why}");
                std::process::exit(2);
            },
        );
    // The pursuers' own genome over the deployment one. `none` reproduces the
    // weaker deployment-genome-only field the constant's doc measured.
    let field_genes: Vec<String> = if field.is_empty() {
        Vec::new()
    } else {
        match text(&args, "--contested-field-genes").as_deref() {
            // The default and `none` are the same thing: the deployment genome,
            // for the reason `CONTESTED_FIELD_GENES` records.
            None | Some("none") => Vec::new(),
            Some("lanes") => CONTESTED_FIELD_GENES
                .iter()
                .map(|tag| (*tag).to_string())
                .collect(),
            Some(list) => list
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(|tag| {
                    if !genes.iter().any(|gene| gene.tag == tag) {
                        eprintln!(
                            "--contested-field-genes: unknown gene {tag:?}; `gene_screen --list` names them"
                        );
                        std::process::exit(2);
                    }
                    tag.to_string()
                })
                .collect(),
        }
    };
    // ⚠ THE DIPLOMATIC LANE NEEDS A ROUTE TO 20 POINTS TO EXIST AT ALL.
    // `docs/FIDELITY.md` is blunt about it: the competition sources that pay
    // Diplomatic Victory Points through the whole second half of a real game
    // are the difference between the live board and this one, and
    // `Game::native_competitions` — which runs the two of them CIVVIS models —
    // ships OFF. A contested field turns it on, because pinning a seat to a
    // lane it cannot finish is the cosmetic version of this feature. It stays
    // on for the observed-player contract. Historical anchors still default
    // off in Game; old files retain their historical shape and cannot pool
    // with this new contract. Explicit disabling is a nonstandard probe.
    let native_competitions = !present(&args, "--no-native-competitions");
    let drawn = players - field.len() - if rivals { rival_chairs } else { 0 };
    let p_on = real(&args, "--p-on", P_ON);
    let p_default_on = real(&args, "--p-default-on", P_DEFAULT_ON);
    // ⭐ THE FIDELITY RUN: every seat plays the genome the ladder ships.
    //
    // A screen draws each seat's genome — a default-on gene at
    // `--p-default-on`, the rest at `--p-on` — because pricing a gene needs
    // seats on both sides of it. That makes every measured seat a NEIGHBOUR of
    // the deployment genome and none of them the deployment genome itself,
    // which is fine for a screen and wrong for the one question
    // `civ6_trajectory_fidelity.py` asks: does a simulated game go the way a
    // live one does? The live seat plays exactly one genome.
    //
    // An unscreened gene is already pinned to its deployment state by
    // `on_probabilities` (1.0 on, 0.0 off), so this needs no new genome
    // machinery: it screens NOTHING, which the ordinary path refuses on
    // purpose, and every seat falls through to the shipped genome.
    let deployment_genome = present(&args, "--deployment-genome");
    if !deployment_genome {
        for (name, p) in [("--p-on", p_on), ("--p-default-on", p_default_on)] {
            if !(p > 0.0 && p < 1.0) {
                eprintln!(
                    "{name} must be strictly between 0 and 1 (both arms need seats), got {p}"
                );
                std::process::exit(2);
            }
        }
    }
    // ⭐ `--host-only-p`: see `HOST_ONLY_KEEP`.
    if let Some(p) = text(&args, "--host-only-p") {
        let keep = p
            .parse::<f64>()
            .ok()
            .filter(|keep| *keep > 0.0 && *keep < 1.0)
            .unwrap_or_else(|| {
                eprintln!("--host-only-p must be strictly between 0 and 1, got {p}");
                std::process::exit(2);
            });
        eprintln!(
            "host-only: every measured seat keeps each of {} host-only genes with probability {keep}",
            civvis::ai::host_only_tags().len()
        );
        let _ = HOST_ONLY_KEEP.set(keep);
    }
    let screened: Vec<bool> = match text(&args, "--genes") {
        _ if deployment_genome => vec![false; genes.len()],
        None => vec![true; genes.len()],
        Some(list) => {
            let wanted: Vec<&str> = list
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            for name in &wanted {
                if !genes
                    .iter()
                    .any(|gene| gene.tag == *name || gene.field == *name)
                {
                    eprintln!("unknown gene {name:?}; `gene_screen --list` names them");
                    std::process::exit(2);
                }
            }
            genes
                .iter()
                .map(|gene| {
                    wanted
                        .iter()
                        .any(|name| gene.tag == *name || gene.field == *name)
                })
                .collect()
        }
    };
    let screened_count = screened.iter().filter(|&&s| s).count();
    if screened_count == 0 && !deployment_genome {
        eprintln!("nothing to screen");
        std::process::exit(2);
    }
    if deployment_genome && text(&args, "--genes").is_some() {
        eprintln!("--deployment-genome screens nothing, so --genes cannot be given with it");
        std::process::exit(2);
    }
    let tags: Vec<String> = genes.iter().map(|gene| gene.tag.to_string()).collect();
    let families = families_of(&tags);
    // ⭐ At most three versions of a gene at a time: the fourth waits for the
    // third-best to leave (`tools/genes.py versions --add <base>`).
    for family in &families {
        if family.len() > MAX_VERSIONS {
            eprintln!(
                "{} has {} versions; at most {MAX_VERSIONS} at a time — drop the third-best by \
                 tracked wins before adding another (`python3 tools/genes.py versions --add {}`)",
                genes[family[0]].tag,
                family.len(),
                genes[family[0]].tag
            );
            std::process::exit(2);
        }
    }
    // ⚠ A version screened without its family measures nothing: a sibling
    // held ON at its default forces every screened version off (the family
    // is one level per seat), so the row comes back +0.0 and reads as inert.
    // Versions are priced in the standard batch beside everything else; a
    // probe that names one must name them all.
    for family in &families {
        let named: Vec<&str> = family
            .iter()
            .filter(|&&i| screened[i])
            .map(|&i| genes[i].tag)
            .collect();
        let held_on: Vec<&str> = family
            .iter()
            .filter(|&&i| !screened[i] && genes[i].default_on)
            .map(|&i| genes[i].tag)
            .collect();
        if !named.is_empty() && !held_on.is_empty() {
            let whole: Vec<&str> = family.iter().map(|&i| genes[i].tag).collect();
            eprintln!(
                "{} is a version of {}, and {} is held on at its default: a held-on version \
                 forces its siblings off, so screen the family together — --genes {}",
                named.join(","),
                genes[family[0]].tag,
                held_on.join(","),
                whole.join(",")
            );
            std::process::exit(2);
        }
    }
    let probabilities = on_probabilities(&genes, &screened, p_on, p_default_on, &families);

    // Validate before opening the output. Both the field and the rivals
    // rotate with the original worker index.
    let no_changes = (None, None, None);
    let (replay_flip, replay_target, replay_family) = replay_game.map_or(no_changes, |game| {
        let pinned = pinned_seats(players, game, &field);
        let measured = |seat: usize| {
            seat < players
                && pinned[seat].is_none()
                && !(rivals && rival_offset(players, game, rival_chairs, seat).is_some())
        };
        let flip = text(&args, "--replay-flip").map(|value| {
            replay::Flip::parse(&value, &tags, &families, measured).unwrap_or_else(|error| {
                eprintln!("gene_screen: {error}");
                std::process::exit(2);
            })
        });
        let target = text(&args, "--replay-target").map(|value| {
            let seed = start_seed + game as u64;
            let enabled = victory_mask
                .as_ref()
                .map_or(victories, |mask| mask.apply(seed, victories));
            replay::Target::parse(&value, seed, &target_mix, enabled, measured).unwrap_or_else(
                |error| {
                    eprintln!("gene_screen: {error}");
                    std::process::exit(2);
                },
            )
        });
        let family = text(&args, "--replay-family").map(|value| {
            replay::Family::parse(&value, &tags, &families, measured).unwrap_or_else(|error| {
                eprintln!("gene_screen: {error}");
                std::process::exit(2);
            })
        });
        (flip, target, family)
    });
    let out_path = text(&args, "--out").unwrap_or_else(|| match replay_game {
        Some(game) if replay_flip.is_some() => {
            format!("gene_screen-replay-{start_seed}-{game}-flip.json")
        }
        Some(game) if replay_target.is_some() => {
            format!("gene_screen-replay-{start_seed}-{game}-target.json")
        }
        Some(game) if replay_family.is_some() => {
            format!("gene_screen-replay-{start_seed}-{game}-family.json")
        }
        Some(game) => format!("gene_screen-replay-{start_seed}-{game}.json"),
        None => format!("gene_screen-{start_seed}.jsonl"),
    });
    let append = present(&args, "--append");
    if replay_game.is_none()
        && !append
        && std::fs::metadata(&out_path)
            .map(|meta| meta.len() > 0)
            .unwrap_or(false)
    {
        eprintln!(
            "{out_path} already holds rows; pass --append to add to it (with a disjoint --start-seed) or --out for a new file"
        );
        std::process::exit(2);
    }
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .create_new(replay_game.is_some())
        .append(true)
        .open(&out_path)
        .unwrap_or_else(|error| {
            eprintln!("cannot open {out_path}: {error}");
            std::process::exit(2);
        });
    // The rival-pacing and host-tactics probes wrap the seats for the
    // sequential runner; the simultaneous one plans the bare seats.
    if simultaneous.is_some()
        && (rival_war_pace.is_some() || rival_walls.is_some() || rival_host_tactics)
    {
        eprintln!(
            "--turn-structure simultaneous plays the bare seats; it does not combine with \
             --rival-war-pace, --rival-walls or --rival-host-tactics"
        );
        std::process::exit(2);
    }
    let header = Header {
        target_mix: target_mix_text,
        player_contract: civvis::ai::player::CONTRACT.to_string(),
        kind: "header".to_string(),
        genes: genes.iter().map(|gene| gene.tag.to_string()).collect(),
        screened: genes
            .iter()
            .zip(&screened)
            .filter(|(_, &s)| s)
            .map(|(gene, _)| gene.tag.to_string())
            .collect(),
        players,
        width,
        height,
        turns,
        city_states,
        speed: speed.id().to_string(),
        map: map.id().to_string(),
        baseline: "best".to_string(),
        start_seed,
        randomize_civs,
        victories: civvis::game::VictoryConditions::NAMES
            .iter()
            .filter(|name| victories.is_enabled(name))
            .copied()
            .collect::<Vec<_>>()
            .join(","),
        all_seats: true,
        contested_field: field
            .iter()
            .map(|target| target.as_str())
            .collect::<Vec<_>>()
            .join(","),
        native_competitions,
        turn_structure: if simultaneous.is_some() {
            "simultaneous".to_string()
        } else {
            String::new()
        },
        contested_field_genes: field_genes.join(","),
        victory_mask: victory_mask
            .as_ref()
            .map(VictoryMask::id)
            .unwrap_or_default(),
        victory_mask_games: victory_mask
            .as_ref()
            .map(|mask| mask.games_by_mask(start_seed, games_to_play, victories))
            .unwrap_or_default(),
        difficulty: if difficulty_rotate.is_some() {
            String::new()
        } else {
            difficulty.clone()
        },
        difficulty_rotate: difficulty_rotate
            .as_ref()
            .map(DifficultyRotation::id)
            .unwrap_or_default(),
        barbarian_difficulty: SCREEN_BARBARIAN_DIFFICULTY.to_string(),
        difficulty_games: difficulty_rotate
            .as_ref()
            .map(|rotation| rotation.games_by_rung(start_seed, games_to_play))
            .unwrap_or_default(),
        rivals: if rivals {
            batch_rival_mode_mix(faithful, oldguard).to_string()
        } else {
            String::new()
        },
        rival_games: if rivals {
            rival_mode_games(faithful, oldguard, start_seed, games_to_play)
        } else {
            BTreeMap::new()
        },
        handicap: if handicap_rivals {
            HANDICAP_RIVALS.to_string()
        } else {
            String::new()
        },
        rival_chairs: if rivals { rival_chairs } else { 0 },
        rival_rung: rival_rung.as_ref().map(RivalRung::id).unwrap_or_default(),
        rival_pace,
        seat_pace,
        rival_victory_pace: rival_victory_pace.unwrap_or(0),
        rival_late_science: rival_late_science.unwrap_or(0),
        rival_live_yields,
        rival_space_floor: rival_space_floor.unwrap_or(0),
        rival_war_pace: rival_war_pace.unwrap_or(0),
        rival_walls: rival_walls.unwrap_or(0),
        rival_host_tactics,
        rival_mod: rival_mod.clone().unwrap_or_default(),
        rival_lanes: rival_lanes
            .as_ref()
            .map(rival_lanes::RivalLanes::id)
            .unwrap_or_default(),
        rival_statue: rival_statue
            .as_ref()
            .map(rival_statue::RivalStatue::id)
            .unwrap_or_default(),
        rival_contests_diplomacy,
        rival_apostle_attacks,
        rival_no_era_boosts,
        seat_civ: seat_civ.clone().unwrap_or_default(),
        deployment_genome,
        design: "independent".to_string(),
        prior: probabilities,
        families: families
            .iter()
            .map(|family| family.iter().map(|&i| tags[i].clone()).collect())
            .collect(),
        p_on,
        p_default_on,
        build: stamp_build(&genes),
        batch: Batch {
            target_games,
            // ⚠ MEASURED seats, not chairs. A pinned pursuer plays the game and
            // is never observed, so counting it here would report a screen as
            // complete a third before it was.
            target_seats: target_games * drawn,
            target_pairs: 0,
            target_comparisons: 0,
            seed_first: start_seed,
            seed_last: start_seed + target_games as u64 - 1,
        },
    };
    let probabilities = &header.prior;
    // ⚠ PRINTED BEFORE THE BATCH, not after it. An eight-hour screen whose
    // build could not be identified is eight hours the ledger will refuse, and
    // the operator can see that in the first line instead of at the end.
    println!("{}", build_line(&header));
    println!("{}", field_line(&header));
    if let Some(planners) = simultaneous {
        println!(
            "turn structure: simultaneous across {planners} planner(s) — the fast self-play \
             probe: every seat plans against the board as it stood at the top of the turn; \
             a different game, so never a ledger source"
        );
    }
    println!("{}", mask_line(&header));
    println!("{}", difficulty_line(&header));
    println!("{}", rivals_line(&header));
    if replay_game.is_none() {
        writeln!(
            out,
            "{}",
            serde_json::to_string(&header).expect("header serializes")
        )
        .expect("write header");
    }

    let profile = Profile {
        target_mix,
        players,
        width,
        height,
        turns,
        city_states,
        speed,
        map,
        randomize_civs,
        victories,
        field: field.clone(),
        native_competitions,
        simultaneous,
        field_genes: field_genes.clone(),
        victory_mask,
        difficulty,
        difficulty_rotate,
        rivals,
        faithful,
        oldguard,
        trace,
        rival_rung: rival_rung.clone(),
        rival_pace,
        seat_pace,
        rival_victory_pace,
        rival_late_science,
        rival_live_yields,
        rival_space_floor,
        rival_war_pace,
        rival_walls,
        rival_host_tactics,
        rival_mod,
        rival_lanes,
        rival_statue,
        rival_contests_diplomacy,
        rival_apostle_attacks,
        rival_no_era_boosts,
        chair_tactics_census,
        seat_civ,
        rival_chairs,
        handicap_rivals,
        journal_seeds,
        journal_base: out_path.clone(),
    };
    let uniform: Vec<f64> = probabilities
        .iter()
        .zip(&screened)
        .map(|(&p, &s)| if s { 0.5 } else { p })
        .collect();
    // The game index controls the draw and rival seats as well as the map seed.
    let draw = |game: usize| -> Vec<Vec<bool>> {
        let seed = start_seed + game as u64;
        (0..players)
            .map(|seat| {
                // ⭐ A `random` rival plays every screened gene at one
                // half — the draw's own machinery, a flat prior.
                if rivals
                    && !faithful
                    && !oldguard
                    && rival_kind(seed) == "random"
                    && rival_offset(players, game, rival_chairs, seat).is_some()
                {
                    draw_genome(start_seed, game, players, seat, &uniform, &families)
                } else {
                    draw_genome(start_seed, game, players, seat, probabilities, &families)
                }
            })
            .collect()
    };
    if let Some(game) = replay_game {
        let seed = start_seed + game as u64;
        println!("replaying game {game} of {games_to_play}, seed {seed}");
        let mut genomes = draw(game);
        let change = replay_flip
            .map(|flip| flip.apply(&mut genomes))
            .or_else(|| replay_family.map(|family| family.apply(&mut genomes)));
        let rows = play_game_with_target(
            &profile,
            &genes,
            game,
            seed,
            &genomes,
            replay_target.as_ref(),
        );
        replay::write(
            &mut out,
            &header,
            games_to_play,
            game,
            &rows,
            change,
            replay_target.as_ref(),
        )
        .expect("write replay");
        out.flush().expect("flush replay");
        println!("diagnostic replay written to {out_path}");
        return;
    }
    let play = |game: usize| {
        play_game(
            &profile,
            &genes,
            game,
            start_seed + game as u64,
            &draw(game),
        )
    };
    println!(
        "gene screen: {games_to_play} games ({} measured seats of {} chairs, every drawn seat its own genome, on at p={p_on} / {p_default_on} default-on) · {} of {} genes screened · {players}p {width}x{height} {} · {} · {turns} turns · {city_states} city-states · {} civs · seeds {start_seed}..{} · {jobs} jobs · rows → {out_path}",
        games_to_play * drawn,
        games_to_play * players,
        screened_count,
        genes.len(),
        map.id(),
        speed.id(),
        if randomize_civs { "shuffled" } else { "stock-seated" },
        start_seed + games_to_play as u64 - 1
    );

    let started = Instant::now();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(out);
    let played: Vec<Vec<Row>> = civvis::parallel::map_reporting(
        games_to_play,
        jobs,
        play,
        |_game, game_rows| {
            let mut out = out.lock().expect("row writer");
            for row in game_rows {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string(row).expect("row serializes")
                )
                .expect("write row");
            }
            out.flush().expect("flush rows");
            let finished = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if !quiet {
                let elapsed = started.elapsed().as_secs_f64();
                let row = &game_rows[0];
                // The measured seats' civs, so a reader can see what was
                // measured (a shuffled civ or the one asked for).
                let measured = game_rows
                    .iter()
                    .map(|row| format!("{} {}", row.seat, row.civ))
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "[{finished:>5}/{games_to_play}] game {} seed {} ({} seats; measured {measured}) · {} · t{} · {} · {:.0}s ({:.2} games/s, ~{:.0}s left)",
                    row.game,
                    row.seed,
                    game_rows.len(),
                    if row.victory.is_empty() { "-" } else { &row.victory },
                    row.turn,
                    match game_rows.iter().find(|r| r.win) {
                        Some(winner) => format!("winner seat {} ({})", winner.seat, winner.civ),
                        None => "no winner".to_string(),
                    },
                    row.secs,
                    finished as f64 / elapsed.max(1e-9),
                    elapsed / finished as f64 * (games_to_play - finished) as f64
                );
            }
        },
    );
    let rows: Vec<Row> = played.into_iter().flatten().collect();
    println!(
        "\n{games_to_play} games ({} seats) in {:.0}s ({:.2} games/s)",
        rows.len(),
        started.elapsed().as_secs_f64(),
        games_to_play as f64 / started.elapsed().as_secs_f64().max(1e-9),
    );
    println!(
        "city yields on the planning views ({}): {} answered from what a view kept, {} derived",
        match VIEW_YIELDS.get().copied().unwrap_or_default() {
            ViewYields::Kept => "kept",
            ViewYields::Derived => "--no-kept-yields",
            ViewYields::Audited => "--audit-kept-yields, every reuse derived again and compared",
        },
        VIEW_YIELD_READS[0].load(std::sync::atomic::Ordering::Relaxed),
        VIEW_YIELD_READS[1].load(std::sync::atomic::Ordering::Relaxed),
    );
    print_table(&header, &rows, &ScreenAnalysis::new(&header, &rows));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_shares_are_two_percentages() {
        assert_eq!(attack_shares("50:100"), Some((50, 100)));
        for bad in ["50", "50:101", "50:-1", "x:50", ""] {
            assert_eq!(attack_shares(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn an_unknown_flag_is_refused_and_every_read_flag_is_known() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // The flags the live screens pass, and values that only look like
        // flags (a negative rung), are known or not flags at all.
        assert!(unknown_flags(&args(&[
            "--rivals",
            "firaxis-faithful",
            "--handicap",
            "rivals",
            "--rival-chairs",
            "5",
            "--rival-rung",
            "-2",
            "--rival-pace",
            "--difficulty",
            "deity",
            "--live-genome",
            "g.json",
            "--speed",
            "online",
            "--games",
            "12",
            "--out",
            "o.jsonl",
        ]))
        .is_empty());
        // The live-seat field's flags are known here.
        assert!(unknown_flags(&args(&[
            "--rival-war-pace",
            "200",
            "--rival-walls",
            "55",
            "--seat-civ",
            "Indonesia",
        ]))
        .is_empty());
        // 11-05: a harness flag this build does not carry, and a misspelling.
        assert_eq!(
            unknown_flags(&args(&[
                "--games",
                "12",
                "--rival-moods",
                "3",
                "--gams",
                "3"
            ])),
            vec!["--rival-moods".to_string(), "--gams".to_string()]
        );
    }

    #[test]
    fn journal_keeps_research_decisions_and_advances_past_filtered_detail() {
        let journal = Journal::recording();
        journal.begin_turn(123, 4);
        journal.note(
            Topic::Research,
            Level::Decision,
            "Researching satellites".into(),
            "the next launch technology".into(),
            None,
        );
        journal.note(
            Topic::Research,
            Level::Detail,
            "candidate scores".into(),
            String::new(),
            None,
        );
        let mut lines = Vec::new();
        let cursor = drain_journal(&journal, 0, &mut lines);
        assert_eq!(
            lines,
            ["t123 p4 Research Researching satellites | the next launch technology"]
        );
        assert_eq!(cursor, 2, "the cursor also passes filtered detail");
        assert_eq!(drain_journal(&journal, cursor, &mut lines), cursor);
        assert_eq!(
            lines.len(),
            1,
            "the next drain must not duplicate a decision"
        );
    }

    #[test]
    fn a_live_genome_header_or_tag_list_sets_every_default() {
        let mut genes = gene_table();
        let (first, second) = (genes[0].tag, genes[1].tag);
        let list = live_genome_tags(&format!("{first},\n{second} unknown-tag")).unwrap();
        let unknown = apply_live_genome(&mut genes, &list);
        assert_eq!(unknown, vec!["unknown-tag".to_string()]);
        assert!(genes[0].default_on && genes[1].default_on);
        assert!(genes[2..].iter().all(|gene| !gene.default_on));

        let header = format!(r#"{{"forced":["{first}"],"treatments":["{second}"]}}"#);
        let played = live_genome_tags(&header).unwrap();
        assert!(apply_live_genome(&mut genes, &played).is_empty());
        assert!(
            !genes[0].default_on,
            "the header's treatments, not its forced list"
        );
        assert!(genes[1].default_on);
        assert!(live_genome_tags(r#"{"forced":[]}"#).is_err());
    }

    #[test]
    fn live_headers_distinguish_recorded_production_from_an_old_missing_list() {
        let mut genes = gene_table();
        let old = live_genome_tags(
            r#"{"treatments":["siege-commitment"],"forced":[],"ledger_withheld":[]}
[why] further lines are diagnostics"#,
        )
        .unwrap();
        for gene in genes.iter().filter(|gene| gene.stock_on) {
            assert_eq!(old.contains_key(gene.tag), gene.default_on, "{}", gene.tag);
        }
        let explicit = live_genome_tags(
            r#"{"treatments":["strategic-wonders"],"ledger_withheld":[],"forced":[]}"#,
        )
        .unwrap();
        assert_eq!(explicit.len(), 1);
        for rows in [vec![], vec!["strategic-wonders"]] {
            let summary = serde_json::json!({"genome_treatments":{
                "treatments":["siege-commitment"],
                "production_on":rows, "ledger_withheld":[], "forced":[]
            }});
            let tags = live_genome_tags(&serde_json::to_string_pretty(&summary).unwrap()).unwrap();
            assert!(apply_live_genome(&mut genes, &tags).is_empty());
            let bits: Vec<_> = genes.iter().map(|gene| gene.default_on).collect();
            let ai = seat_with_genome(&genes, &bits);
            assert!(ai.siege_commitment);
            assert_eq!(ai.strategic_wonders, !rows.is_empty());
            assert!(!ai.great_person_housing);
        }
    }

    fn test_header(genes: &[&str]) -> Header {
        Header {
            target_mix: civvis::ai::player::TRAINING_TARGETS.to_string(),
            player_contract: String::new(),
            kind: "header".into(),
            genes: genes.iter().map(|gene| (*gene).to_string()).collect(),
            screened: genes.iter().map(|gene| (*gene).to_string()).collect(),
            players: 3,
            width: 1,
            height: 1,
            turns: 1,
            city_states: 0,
            speed: "online".into(),
            map: "pangaea".into(),
            baseline: "best".into(),
            start_seed: 1,
            randomize_civs: false,
            victories: String::new(),
            all_seats: true,
            contested_field: String::new(),
            native_competitions: false,
            turn_structure: String::new(),
            contested_field_genes: String::new(),
            victory_mask: String::new(),
            victory_mask_games: BTreeMap::new(),
            difficulty: String::new(),
            difficulty_rotate: String::new(),
            barbarian_difficulty: String::new(),
            difficulty_games: BTreeMap::new(),
            rivals: String::new(),
            rival_games: BTreeMap::new(),
            handicap: String::new(),
            rival_chairs: 0,
            rival_rung: String::new(),
            rival_pace: false,
            seat_pace: false,
            rival_victory_pace: 0,
            rival_late_science: 0,
            rival_live_yields: false,
            rival_space_floor: 0,
            rival_war_pace: 0,
            rival_walls: 0,
            rival_host_tactics: false,
            rival_mod: String::new(),
            rival_lanes: String::new(),
            rival_statue: String::new(),
            rival_contests_diplomacy: false,
            rival_apostle_attacks: None,
            rival_no_era_boosts: false,
            seat_civ: String::new(),
            design: "independent".into(),
            prior: vec![0.5; genes.len()],
            p_on: 0.5,
            p_default_on: 0.75,
            deployment_genome: false,
            families: Vec::new(),
            build: Build::default(),
            batch: Batch::default(),
        }
    }

    /// ⭐ The endings census records each dealt lane's seats, wins and the
    /// victories they won by, and splits them per victory mask once a mask
    /// closed a lane; rows with no target are left out.
    #[test]
    fn the_endings_census_records_who_wins_by_dealt_lane_and_mask() {
        let mut rows = Vec::new();
        for game in 0..4usize {
            let closed: Vec<String> = if game % 2 == 1 {
                vec!["diplomatic".to_string()]
            } else {
                Vec::new()
            };
            for (seat, target) in ["science", "culture", "civvis", ""].into_iter().enumerate() {
                let win = (game < 2 && seat == 0) || (game >= 2 && seat == 2);
                let mut row = test_row(game, seat, "1", win);
                row.player_target = target.to_string();
                row.winner = Some(if game < 2 { 0 } else { 2 });
                row.victory = if game < 2 { "science" } else { "culture" }.to_string();
                row.victories_off = closed.clone();
                rows.push(row);
            }
        }
        let census = ending_census(&rows);
        let science = &census["by_target"]["science"];
        assert_eq!(science["seats"], 4);
        assert_eq!(science["wins"], 2);
        assert_eq!(science["win"], 0.5);
        assert_eq!(science["won_by"]["science"], 2);
        assert_eq!(census["by_target"]["civvis"]["won_by"]["culture"], 2);
        assert_eq!(census["by_target"]["culture"]["wins"], 0);
        assert!(
            census["by_target"].get("").is_none(),
            "a row with no target is not a lane"
        );
        assert_eq!(census["by_mask_target"]["none"]["science"]["seats"], 2);
        assert_eq!(census["by_mask_target"]["diplomatic"]["civvis"]["wins"], 1);
        for row in &mut rows {
            row.victories_off.clear();
        }
        assert!(
            ending_census(&rows)["by_mask_target"].is_null(),
            "an unmasked batch has no per-mask split"
        );
    }

    /// ⭐ Each gene is read within each victory mask on that mask's games
    /// alone, and `--mask` keeps exactly one mask's games.
    #[test]
    fn a_gene_is_read_within_each_victory_mask() {
        let header = test_header(&["g"]);
        let mut rows = Vec::new();
        // Gene on wins every game with Diplomatic closed; off wins every
        // game with every lane open.
        for game in 0..8usize {
            let closed: Vec<String> = if game % 2 == 1 {
                vec!["diplomatic".to_string(), "religious".to_string()]
            } else {
                Vec::new()
            };
            for (seat, genome) in ["1", "0"].into_iter().enumerate() {
                let win = if closed.is_empty() {
                    seat == 1
                } else {
                    seat == 0
                };
                let mut row = test_row(game, seat, genome, win);
                row.victories_off = closed.clone();
                rows.push(row);
            }
        }
        let read = genes_by_mask(&header, &rows);
        let closed = &read["diplomatic+religious"];
        assert_eq!(closed["games"], 4);
        assert_eq!(closed["genes"][0]["tag"], "g");
        assert_eq!(closed["genes"][0]["n_on"], 4);
        assert!(closed["genes"][0]["win_delta_pp"].as_f64().unwrap() > 99.0);
        assert!(read["none"]["genes"][0]["win_delta_pp"].as_f64().unwrap() < -99.0);
        let kept = rows_in_mask(rows.clone(), "diplomatic+religious");
        assert_eq!(kept.len(), 8);
        assert!(kept.iter().all(|row| row.victories_off.len() == 2));
        for row in &mut rows {
            row.victories_off.clear();
        }
        assert!(
            genes_by_mask(&header, &rows).is_null(),
            "an unmasked batch has no per-mask read"
        );
    }

    fn test_row(game: usize, seat: usize, genome: &str, win: bool) -> Row {
        Row {
            player_target: String::new(),
            victory_portfolio: None,
            trajectory: Vec::new(),
            host_only_off: Vec::new(),
            trace: Vec::new(),
            project_turns: BTreeMap::new(),
            rival_war_turns: Vec::new(),
            rival_friend_census: Vec::new(),
            rival_moods: Vec::new(),
            rival_openings: Vec::new(),
            rival_contacts: Vec::new(),
            war_starts: Vec::new(),
            cities_lost_100: None,
            cities_taken_100: None,
            kind: "game".into(),
            game,
            pair: 0,
            arm: 0,
            seed: game as u64,
            seat,
            genome: genome.into(),
            win,
            winner: None,
            victory: String::new(),
            turn: 1,
            score: 0,
            score_share: if win { 0.4 } else { 0.2 },
            rank: 1,
            cities: 0,
            alive: true,
            secs: 0.0,
            cpu_secs: None,
            founded_religion: false,
            foreign_faith_cities: 0,
            religions_founded: 0,
            rival_majority_bloc: 0,
            rivals_alive: 0,
            rivals_on_our_faith: 0,
            statue_of_liberty: None,
            statue_progress: 0.0,
            faith: 0.0,
            inquisition: false,
            techs: 0,
            techs_150: None,
            cities_60: None,
            cities_150: None,
            districts_150: None,
            production_150: None,
            cities_at_game_turn_60: None,
            city_two_turn: None,
            city_three_turn: None,
            religion_marks: None,
            statue_civic_turn: None,
            statue_harbor_turn: None,
            statue_started_turn: None,
            statue_built_turn: None,
            statue_build_turns: None,
            statue_city_production: None,
            aid_requests: Vec::new(),
            techs_at_game_turn_150: None,
            districts: None,
            specialty_districts: None,
            buildings: None,
            cities_taken: None,
            cities_lost: None,
            loyalty_revolts: None,
            capital_held: None,
            units_killed: None,
            units_lost: None,
            units_lost_to_majors: None,
            units_lost_to_city_states: None,
            units_lost_to_barbarians: None,
            civilians_lost: None,
            edge: None,
            edge_marks: Vec::new(),
            last_orders: BTreeMap::new(),
            claim_crossings: BTreeMap::new(),
            chair_tactics: BTreeMap::new(),
            unit_turns: None,
            unordered_unit_turns: None,
            science_end: None,
            wonders: 0,
            military: 0.0,
            civ: String::new(),
            raid_wars: 0,
            denial_denunciations: 0,
            denial_spy_posts: 0,
            denial_wars: 0,
            denial_pillages: 0,
            campaign_plans: 0,
            campaign_wars: 0,
            campaign_captures: 0,
            campaign_pillages: 0,
            siege_wall_promotions: 0,
            settlers_captured: 0,
            builders_captured: 0,
            settlers_lost_to_barbarians: None,
            builders_lost_to_barbarians: None,
            religious_lost: 0,
            pillages: 0,
            raid_settler_prizes: 0,
            commit_made: 0,
            commit_completed: 0,
            commit_retargeted: 0,
            commit_abandoned: 0,
            commit_lost: 0,
            commit_open_turns: 0,
            commit_forgotten_turns: 0,
            commit_stalled_turns: 0,
            commit_late_turns: 0,
            commit_completion_turns: 0,
            commit_eta_turns: 0,
            dvp: 0,
            rival_dvp: 0,
            dvp_sources: BTreeMap::new(),
            rival_dvp_sources: BTreeMap::new(),
            tourists: 0,
            rival_tourists: 0,
            domestic: 0,
            techs_researched: 0,
            techs_boosted: 0,
            civics_adopted: 0,
            civics_inspired: 0,
            victories_off: Vec::new(),
            difficulty: String::new(),
            rival_mix: String::new(),
            rival_target: String::new(),
        }
    }

    #[test]
    fn a_replay_preserves_the_batch_draw_without_becoming_a_screen_row() {
        let header = test_header(&["sample"]);
        let mut row = test_row(17, 0, "1", true);
        row.seed = header.start_seed + 17;
        let mut bytes = Vec::new();
        replay::write(&mut bytes, &header, 625, 17, &[row], None, None).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(doc["kind"], "gene_screen_replay");
        assert!(doc.get("flip").is_none());
        assert!(doc.get("target").is_none());
        assert_eq!(doc["batch_games"], 625);
        assert_eq!(doc["game"], 17);
        assert_eq!(doc["seed"], doc["rows"][0]["seed"]);
        assert_eq!(doc["header"]["start_seed"], header.start_seed);
        assert_eq!(doc["rows"][0]["genome"], "1");
        assert!(serde_json::from_slice::<Row>(&bytes).is_err());
        assert!(serde_json::from_slice::<Header>(&bytes).is_err());
    }

    #[test]
    fn a_replay_flip_changes_one_drawn_bit_and_records_both_values() {
        let header = test_header(&["a", "b", "c"]);
        let draw = |seat| draw_genome(header.start_seed, 17, 2, seat, &[0.5, 0.5, 0.5], &[]);
        let original = [draw(0), draw(1)];
        let mut genomes = original.clone();
        for before in [original[1][1], !original[1][1]] {
            let flip = replay::Flip::parse("1:b", &header.genes, &[], |seat| seat < 2).unwrap();
            let change = flip.apply(&mut genomes);
            let mut expected = original.clone();
            expected[1][1] = !before;
            assert_eq!(genomes, expected);
            let mut row = test_row(17, 1, &genome_string(&genomes[1]), true);
            row.seed = header.start_seed + 17;
            let mut bytes = Vec::new();
            replay::write(&mut bytes, &header, 625, 17, &[row], Some(change), None).unwrap();
            let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(doc["kind"], "gene_screen_replay_flip");
            assert!(doc.get("target").is_none());
            assert_eq!(
                doc["flip"],
                serde_json::json!({
                    "seat": 1, "tag": "b", "before": before, "after": !before
                })
            );
            assert_eq!(doc["rows"][0]["genome"], genome_string(&expected[1]));
            assert!(serde_json::from_slice::<Row>(&bytes).is_err());
            assert!(serde_json::from_slice::<Header>(&bytes).is_err());
        }
        assert_eq!(genomes, original);
    }

    #[test]
    fn a_replay_family_records_one_choice_outside_screen_rows() {
        let header = test_header(&["grain", "fruit", "fruit-2"]);
        let groups = families_of(&header.genes);
        let mut genomes = [vec![true, true, false]];
        for (setting, bits, before, after) in [
            ("on", "101", Some("fruit"), Some("fruit-2")),
            ("off", "100", Some("fruit-2"), None),
            ("off", "100", None, None),
        ] {
            let value = format!("0:fruit-2={setting}");
            let family = replay::Family::parse(&value, &header.genes, &groups, |s| s == 0).unwrap();
            let change = family.apply(&mut genomes);
            assert_eq!(genome_string(&genomes[0]), bits);
            let mut row = test_row(17, 0, bits, true);
            row.seed = header.start_seed + 17;
            let mut bytes = Vec::new();
            replay::write(&mut bytes, &header, 625, 17, &[row], Some(change), None).unwrap();
            let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(doc["kind"], "gene_screen_replay_family");
            assert!(doc.get("flip").is_none() && doc.get("target").is_none());
            assert_eq!(
                doc["family"],
                serde_json::json!({
                    "seat": 0, "tag": "fruit-2", "enabled": setting == "on",
                    "members": ["fruit", "fruit-2"], "before": before, "after": after
                })
            );
            assert_eq!(doc["rows"][0]["genome"], bits);
            assert!(serde_json::from_slice::<Row>(&bytes).is_err());
            assert!(serde_json::from_slice::<Header>(&bytes).is_err());
        }
    }

    #[test]
    fn a_replay_target_records_the_draw_and_canonical_request_outside_screen_rows() {
        let header = test_header(&["sample"]);
        let mut row = test_row(17, 0, "1", true);
        row.seed = header.start_seed + 17;
        let target = replay::Target::parse(
            "0:diplomacy",
            row.seed,
            &[None],
            civvis::game::VictoryConditions::default(),
            |seat| seat == 0,
        )
        .unwrap();
        let mut bytes = Vec::new();
        replay::write(&mut bytes, &header, 625, 17, &[row], None, Some(&target)).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(doc["kind"], "gene_screen_replay_target");
        assert!(doc.get("flip").is_none());
        assert_eq!(
            doc["target"],
            serde_json::json!({"seat": 0, "before": "civvis", "after": "diplomatic"})
        );
        assert_eq!(doc["rows"][0]["genome"], "1");
        assert!(serde_json::from_slice::<Row>(&bytes).is_err());
        assert!(serde_json::from_slice::<Header>(&bytes).is_err());
    }

    /// A synthetic screen: `games` games of three seats over `k` genes, every
    /// seat's genome drawn by the real draw, outcomes supplied by `outcome`
    /// from the seat's bits.
    fn synthetic(
        k: usize,
        games: usize,
        outcome: impl Fn(&[bool], usize) -> (bool, f64),
    ) -> (Header, Vec<Row>) {
        let names: Vec<String> = (0..k).map(|i| format!("g{i}")).collect();
        let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let header = test_header(&name_refs);
        let probabilities = vec![0.5; k];
        let mut rows = Vec::new();
        for game in 0..games {
            for seat in 0..3 {
                let bits = draw_genome(11, game, 3, seat, &probabilities, &[]);
                let (win, share) = outcome(&bits, seat);
                let mut row = test_row(game, seat, &genome_string(&bits), win);
                row.score_share = share;
                rows.push(row);
            }
        }
        (header, rows)
    }

    /// The gene table is discovered from the repository's tables and every
    /// row can actually be flipped on a real controller.
    #[test]
    fn every_gene_is_a_real_flag_with_a_toggle() {
        let genes = gene_table();
        assert_eq!(
            genes.len(),
            civvis::ai::GENES.iter().filter(|g| g.screenable()).count()
        );
        let mut tags: Vec<&str> = genes.iter().map(|g| g.tag).collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), genes.len(), "a gene tag is repeated");
        // Host-only flags are excluded by construction, not by luck. A
        // `HostOnly` row never reaches the genome.
        for gene in &genes {
            let row = civvis::ai::gene(gene.tag).expect("registered");
            assert!(
                !row.host_only(),
                "{} is host-only and would screen as noise",
                gene.tag
            );
        }
        // Flipping every gene on a live controller must not panic.
        let mut ai = AdvancedAi::new();
        ai.enable_engine_repairs();
        for gene in &genes {
            (gene.flip)(&mut ai);
        }
    }

    /// The same seed, game and seat draw the same genome; different seats of
    /// one game are independent draws; a held gene never moves.
    #[test]
    fn a_seat_reproduces_from_its_seed_and_seats_are_independent() {
        let probabilities = [0.5, 0.75, 1.0, 0.0, 0.5];
        let a = draw_genome(7, 3, 6, 2, &probabilities, &[]);
        assert_eq!(a, draw_genome(7, 3, 6, 2, &probabilities, &[]));
        assert!(a[2], "a gene held on stays on");
        assert!(!a[3], "a gene held off stays off");
        let mut identical = 0;
        for game in 0..200 {
            let seat0 = draw_genome(7, game, 6, 0, &probabilities, &[]);
            let seat1 = draw_genome(7, game, 6, 1, &probabilities, &[]);
            if seat0 == seat1 {
                identical += 1;
            }
            // No seat is ever another seat's complement by construction: the
            // held genes agree, and the drawn ones are independent coins.
            assert_eq!(seat0[2], seat1[2]);
        }
        assert!(
            identical < 60,
            "{identical} of 200 seat pairs drew the same genome: the seats are not independent"
        );
        assert_eq!(genome_string(&[true, false, true]), "101");
    }

    /// Over many seats a gene is on about as often as its probability says —
    /// one half for an ordinary gene, three quarters for a default-on one.
    #[test]
    fn genes_follow_their_draw_probabilities() {
        let probabilities = [0.5, 0.75, 0.5, 0.75];
        let mut on = [0usize; 4];
        let seats = 4000;
        for index in 0..seats {
            for (i, &bit) in draw_genome(99, index / 6, 6, index % 6, &probabilities, &[])
                .iter()
                .enumerate()
            {
                on[i] += usize::from(bit);
            }
        }
        for (i, count) in on.iter().enumerate() {
            let rate = *count as f64 / seats as f64;
            let want = probabilities[i];
            assert!(
                (rate - want).abs() < 0.04,
                "gene {i} on-rate {rate} is not near {want}"
            );
        }
    }

    /// The draw probability of every gene in header order: the deployment's
    /// default-on genes at `p_default_on`, the rest at `p_on`, and a gene held
    /// out of the screen pinned to its default.
    #[test]
    fn on_probabilities_follow_the_deployment_default() {
        let genes = gene_table();
        let mut screened = vec![true; genes.len()];
        screened[0] = false;
        let p = on_probabilities(&genes, &screened, 0.5, 0.75, &[]);
        assert_eq!(p[0], if genes[0].default_on { 1.0 } else { 0.0 });
        for (gene, (&p, &s)) in genes.iter().zip(p.iter().zip(&screened)).skip(1) {
            assert!(s);
            assert_eq!(p, if gene.default_on { 0.75 } else { 0.5 }, "{}", gene.tag);
        }
        assert!(
            genes.iter().any(|gene| gene.default_on) && genes.iter().any(|gene| !gene.default_on),
            "the table should hold both default-on and default-off genes"
        );
    }

    /// A seat plays exactly the genome it was drawn: the bit wins over the
    /// universe and over the ledger's default.
    #[test]
    fn a_seat_plays_a_public_gene_exactly() {
        // Nothing observable is exposed for most flags, so this test pins the
        // logic on a public flag: `siege_commitment` remains observable after
        // the genome is applied.
        let genes = gene_table();
        let index = genes
            .iter()
            .position(|g| g.tag == "siege-commitment")
            .expect("siege-commitment is a registered gene");
        let mut on = vec![false; genes.len()];
        on[index] = true;
        assert!(seat_with_genome(&genes, &on).siege_commitment);
        let off = vec![false; genes.len()];
        assert!(!seat_with_genome(&genes, &off).siege_commitment);
        let universe: Vec<bool> = genes.iter().map(|gene| gene.after_setup_on).collect();
        assert_eq!(
            seat_with_genome(&genes, &universe).siege_commitment,
            genes[index].after_setup_on
        );
    }

    #[test]
    fn the_read_column_names_both_axes() {
        assert_eq!(read_column(0.5, -0.3, 3.33), "~");
        assert_eq!(read_column(-0.8, -7.2, 3.33), "share HURTS **");
        assert_eq!(read_column(-3.5, -1.0, 3.33), "HURTS **");
        // ⚠ 2.0 <= |z| < 2.8 is a reading the run was not powered to find.
        // It keeps its flag and says so; see `POWERED_Z`.
        assert_eq!(read_column(2.4, 0.1, 3.33), "helps * (thin)");
        assert_eq!(
            read_column(2.1, 4.9, 3.33),
            "helps * (thin) · share HELPS **"
        );
    }

    /// ⚠⚠ THE ROW THAT PROMPTED THIS. `defensible-sites`' fires artifact was
    /// written on 2026-08-25 reading `win_delta_pp +42.9` beside
    /// `win_resolves_pp 57.1` — a forty-three point difference from a run that
    /// cannot resolve anything under fifty-seven — and the verdict column
    /// printed `HELPS **` on it, because the family-wise bar for a single gene
    /// is 1.96 while the run's own 80%-power threshold is `POWERED_Z`.
    #[test]
    fn a_starred_verdict_needs_the_power_to_back_it() {
        // The artifact's own numbers: Δ 42.9 pp against a 57.1 pp resolution
        // is z = 42.9 / (57.1 / 2.8) ≈ 2.10, and one gene bars at 1.96.
        let z = 42.9 / (57.1 / POWERED_Z);
        assert!((2.0..POWERED_Z).contains(&z), "the artifact's z is {z}");
        assert_eq!(
            read_column(z, 0.0, 1.96),
            "helps * (thin)",
            "a run that cannot resolve the difference must not star it"
        );

        // Clear of the power bar, the same single-gene screen stars it.
        assert_eq!(read_column(3.0, 0.0, 1.96), "HELPS **");
        // And the thin band still reports the difference — nothing is hidden.
        assert!(read_column(-2.5, 0.0, 1.96).starts_with("hurts *"));
        assert!(read_column(-2.5, 0.0, 1.96).ends_with("(thin)"));
    }

    #[test]
    fn the_normal_tables_are_right() {
        assert!((normal_cdf(0.0) - 0.5).abs() < 1e-6);
        assert!((normal_cdf(1.96) - 0.975).abs() < 1e-4);
        assert!((normal_quantile_upper(0.025) - 1.96).abs() < 1e-3);
        assert!((normal_quantile_upper(0.025 / 57.0) - 3.33).abs() < 0.02);
    }

    /// Noise-free planted on−off differences come back exactly from the
    /// all-genes regression, and the marginal contrast of each gene agrees
    /// with it up to the neighbours' chance imbalance.
    #[test]
    fn ols_recovers_planted_effects() {
        let planted = [0.3, -0.2, 0.0, 0.1, 0.05];
        let (header, rows) = synthetic(5, 400, |bits, _| {
            let share = 0.2
                + bits
                    .iter()
                    .zip(&planted)
                    .map(|(&b, d)| if b { d / 2.0 } else { -d / 2.0 })
                    .sum::<f64>();
            (false, share)
        });
        let seats = Seats::of(&header, &rows);
        let fitted = seats
            .adjusted(&seats.shares)
            .expect("1,200 seats support 5 genes");
        for (i, (effect, se)) in fitted.iter().enumerate() {
            assert!(
                (effect - planted[i]).abs() < 1e-9,
                "gene {i}: {effect} vs {}",
                planted[i]
            );
            assert!(
                se.abs() < 1e-6,
                "noise-free fit should carry no error, got {se}"
            );
        }
        // The marginal contrast on a single gene is the adjusted figure up to
        // the other genes' imbalance, which 1,200 seats leave small.
        let (marginal, _) = seats.contrast(0, &seats.shares);
        assert!((marginal - planted[0]).abs() < 0.03, "marginal {marginal}");
    }

    /// A gene that decides the outcome reads as such; a gene that does nothing
    /// reads as nothing — each holds its own against the other's randomness.
    #[test]
    fn estimate_reads_a_planted_gene_and_clears_an_inert_one() {
        // Gene 0 wins the seat unless it sits in chair 2, so the outcome is
        // decided by the gene and still carries variance for an error.
        let (header, rows) = synthetic(3, 300, |bits, seat| {
            (bits[0] && seat < 2, if bits[0] { 0.4 } else { 0.2 })
        });
        let estimates = estimate(&header, &rows);
        assert_eq!(estimates.seats, 900);
        assert_eq!(estimates.games, 300);
        let planted = &estimates.genes[0];
        assert_eq!(planted.tag, "g0");
        assert!(
            (planted.win_on - 2.0 / 3.0).abs() < 0.06,
            "on {}",
            planted.win_on
        );
        assert!(planted.win_off.abs() < 1e-9);
        assert!(
            (planted.win_delta - 2.0 / 3.0).abs() < 0.06,
            "Δ {}",
            planted.win_delta
        );
        assert!(planted.win_z() > 10.0, "z {}", planted.win_z());
        assert!(
            planted.n_on > 350 && planted.n_off > 350,
            "{}/{}",
            planted.n_on,
            planted.n_off
        );
        let inert = &estimates.genes[1];
        assert!(inert.win_z().abs() < 3.0, "inert gene z {}", inert.win_z());
        assert!(
            inert.win_delta.abs() < 0.12,
            "inert gene Δ {}",
            inert.win_delta
        );
        assert!(inert.adjusted.is_some());
    }

    /// `ols_clustered` before it split its work across cores and dropped its
    /// per-group map, kept verbatim as the bit-for-bit reference.
    fn ols_clustered_reference(
        design: &[Vec<f64>],
        y: &[f64],
        clusters: &[GameKey],
    ) -> Option<Vec<(f64, f64)>> {
        let n = y.len();
        let k = design.first()?.len();
        if k == 0 || n < k + 10 {
            return None;
        }
        let mut xtx = vec![vec![0.0; k]; k];
        let mut xty = vec![0.0; k];
        for (row, &value) in design.iter().zip(y) {
            for i in 0..k {
                xty[i] += row[i] * value;
                for j in i..k {
                    xtx[i][j] += row[i] * row[j];
                }
            }
        }
        // Mirror the upper triangle accumulated above into the lower one.
        for i in 1..k {
            let (above, from_i) = xtx.split_at_mut(i);
            for (j, row) in above.iter().enumerate() {
                from_i[0][j] = row[i];
            }
        }
        let inverse = invert(&xtx)?;
        let beta: Vec<f64> = (0..k)
            .map(|i| (0..k).map(|j| inverse[i][j] * xty[j]).sum())
            .collect();
        let mut scores: BTreeMap<GameKey, Vec<f64>> = BTreeMap::new();
        for ((row, &value), key) in design.iter().zip(y).zip(clusters) {
            let fitted: f64 = row.iter().zip(&beta).map(|(x, b)| x * b).sum();
            let residual = value - fitted;
            let score = scores.entry(*key).or_insert_with(|| vec![0.0; k]);
            for i in 0..k {
                score[i] += row[i] * residual;
            }
        }
        let groups = scores.len();
        if groups < 2 {
            return None;
        }
        let mut meat = vec![vec![0.0; k]; k];
        for score in scores.values() {
            for i in 0..k {
                for j in 0..k {
                    meat[i][j] += score[i] * score[j];
                }
            }
        }
        let small_sample = groups as f64 / (groups - 1) as f64;
        Some(
            (0..k)
                .map(|i| {
                    let variance: f64 = (0..k)
                        .map(|a| {
                            (0..k)
                                .map(|b| inverse[i][a] * meat[a][b] * inverse[b][i])
                                .sum::<f64>()
                        })
                        .sum::<f64>()
                        * small_sample;
                    (beta[i], variance.max(0.0).sqrt())
                })
                .collect(),
        )
    }

    /// A seeded ±1 design (intercept first), a 0/1 outcome with one winner per
    /// six-seat game, and game clusters written out of key order.
    fn screen_like(
        games: usize,
        width: usize,
        seed: u64,
    ) -> (Vec<Vec<f64>>, Vec<f64>, Vec<GameKey>) {
        let mut rng = Rng::new(seed);
        let (mut design, mut y, mut clusters) = (Vec::new(), Vec::new(), Vec::new());
        for game in 0..games {
            let winner = rng.below(6);
            for seat in 0..6 {
                let mut row = vec![1.0];
                row.extend((1..width).map(|_| if rng.chance(0.25) { 1.0 } else { -1.0 }));
                design.push(row);
                y.push(if seat == winner { 1.0 } else { 0.0 } + 0.01 * seat as f64);
                clusters.push(((games - game) as u64 * 7 % 1_000, (seat % 2) as u8));
            }
        }
        (design, y, clusters)
    }

    fn same_bits(left: &[(f64, f64)], right: &[(f64, f64)]) -> bool {
        left.len() == right.len()
            && left
                .iter()
                .zip(right)
                .all(|(a, b)| a.0.to_bits() == b.0.to_bits() && a.1.to_bits() == b.1.to_bits())
    }

    /// ⚡ The threaded wide fit and the cached-cluster narrow fit are the old
    /// fit to the bit: coefficients and clustered errors, a design wide
    /// enough to split across threads and the two-column contrast shape, a
    /// clustering reused across calls and one that changes between them.
    #[test]
    fn ols_clustered_is_the_serial_fit_to_the_bit() {
        for (games, width, seed) in [
            (90, 70, 1),
            (60, 130, 2),
            (300, 2, 3),
            (40, 2, 4),
            (25, 9, 5),
        ] {
            let (design, y, clusters) = screen_like(games, width, seed);
            let reference = ols_clustered_reference(&design, &y, &clusters).expect("fits");
            assert!(
                same_bits(&ols_clustered(&design, &y, &clusters).unwrap(), &reference),
                "{games} games, {width} columns"
            );
            // Again on the cached numbering, then with arrays for rows.
            assert!(same_bits(
                &ols_clustered(&design, &y, &clusters).unwrap(),
                &reference
            ));
            if width == 2 {
                let pairs: Vec<[f64; 2]> = design.iter().map(|row| [row[0], row[1]]).collect();
                assert!(same_bits(
                    &ols_clustered(&pairs, &y, &clusters).unwrap(),
                    &reference
                ));
            }
            // A clustering that differs from the cached one is numbered afresh.
            let merged: Vec<GameKey> = clusters.iter().map(|&(game, _)| (game, 0)).collect();
            assert!(same_bits(
                &ols_clustered(&design, &y, &merged).unwrap(),
                &ols_clustered_reference(&design, &y, &merged).unwrap()
            ));
        }
        assert!(ols_column_sets(5, 2).concat().len() == 5);
        assert_eq!(ols_column_sets(5, 2), vec![vec![0, 3, 4], vec![1, 2]]);
    }

    /// The seats of one game share a winner, so the error is clustered on the
    /// game: a file whose seats are all in one game cannot carry an error at
    /// all, and perfectly duplicated seats do not shrink it.
    #[test]
    fn errors_cluster_by_game() {
        let design: Vec<Vec<f64>> = (0..40)
            .map(|i| vec![1.0, if i % 2 == 0 { 1.0 } else { -1.0 }])
            .collect();
        let y: Vec<f64> = (0..40)
            .map(|i| if i % 2 == 0 { 1.0 } else { 0.0 } + (i % 5) as f64 * 0.1)
            .collect();
        let one_game: Vec<GameKey> = vec![(1, 0); 40];
        assert!(ols_clustered(&design, &y, &one_game).is_none());
        let own_games: Vec<GameKey> = (0..40).map(|i| (i as u64, 0)).collect();
        let (_, se_independent) = ols_clustered(&design, &y, &own_games).unwrap()[1];
        // Duplicate every row inside its own game: the seat count doubles,
        // the information does not.
        let mut design2 = design.clone();
        design2.extend(design.iter().cloned());
        let mut y2 = y.clone();
        y2.extend(y.iter().copied());
        let mut games2 = own_games.clone();
        games2.extend(own_games.iter().copied());
        let (_, se_clustered) = ols_clustered(&design2, &y2, &games2).unwrap()[1];
        assert!(
            (se_clustered - se_independent).abs() < 0.2 * se_independent,
            "clustered {se_clustered} vs {se_independent}: duplicates inside a game must not count twice"
        );
        // Treated as independent seats, the duplicates would halve the variance.
        let naive: Vec<GameKey> = (0..80).map(|i| (i as u64, 0)).collect();
        let (_, se_naive) = ols_clustered(&design2, &y2, &naive).unwrap()[1];
        assert!(
            se_naive < 0.8 * se_clustered,
            "naive {se_naive} vs clustered {se_clustered}"
        );
    }

    /// The one-elimination inverse is the per-column `solve` inverse bit for
    /// bit: on an X'X-shaped design (zero entries skip rows, row swaps happen)
    /// and on a non-symmetric matrix that must pivot; a singular matrix is
    /// still `None`.
    #[test]
    fn invert_matches_solving_each_unit_column_bit_for_bit() {
        fn per_column(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
            let n = a.len();
            let columns: Option<Vec<Vec<f64>>> = (0..n)
                .map(|j| {
                    solve(
                        a.to_vec(),
                        (0..n).map(|i| f64::from(u8::from(i == j))).collect(),
                    )
                })
                .collect();
            let columns = columns?;
            Some(
                (0..n)
                    .map(|i| (0..n).map(|j| columns[j][i]).collect())
                    .collect(),
            )
        }
        // Deterministic pseudo-random 0/1 design with an intercept column.
        let (rows, k) = (400usize, 24usize);
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut design = Vec::with_capacity(rows);
        for _ in 0..rows {
            let mut row = vec![1.0];
            for _ in 1..k {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                row.push(if state.is_multiple_of(3) { 1.0 } else { 0.0 });
            }
            design.push(row);
        }
        let mut xtx = vec![vec![0.0; k]; k];
        for row in &design {
            for i in 0..k {
                for j in 0..k {
                    xtx[i][j] += row[i] * row[j];
                }
            }
        }
        let pivoting = vec![
            vec![0.0, 2.0, 1.0, 0.0],
            vec![3.0, 0.0, 0.0, 1.0],
            vec![1.0, 1.0, 4.0, 0.0],
            vec![0.0, 5.0, 0.0, 2.0],
        ];
        for matrix in [&xtx, &pivoting] {
            let fast = invert(matrix).expect("invertible");
            let slow = per_column(matrix).expect("invertible");
            for (fast_row, slow_row) in fast.iter().zip(&slow) {
                for (f, s) in fast_row.iter().zip(slow_row) {
                    assert_eq!(f.to_bits(), s.to_bits(), "{f} != {s}");
                }
            }
        }
        let singular = vec![vec![1.0, 2.0], vec![2.0, 4.0]];
        assert!(invert(&singular).is_none());
        assert!(per_column(&singular).is_none());
    }

    /// Mask, lane and tranche reads must keep the pooled estimator's seat
    /// filter, game clusters and uncertainty even for a sparse subgroup.
    #[test]
    fn win_only_tables_and_single_columns_agree_with_the_full_table() {
        let (mut header, mut rows) = synthetic(4, 56, |bits, seat| (bits[1] && seat != 0, 0.4));
        header.screened.retain(|name| name != "g2");
        rows.push(test_row(57, 0, "0é01", true));
        rows.push(test_row(58, 1, "001", true));
        let mut other = test_row(59, 2, "1000", false);
        other.kind = "other".into();
        rows.push(other);

        let check = |keep: fn(&Row) -> bool| {
            let selected: Vec<_> = rows.iter().filter(|row| keep(row)).cloned().collect();
            let full = estimate(&header, &selected);
            let wins = win_table(&header, rows.iter().filter(|row| keep(row)));
            assert_eq!((full.games, full.seats), (wins.games, wins.seats));
            assert_eq!(full.overall_win.to_bits(), wins.overall_win.to_bits());
            assert_eq!(full.genes.len(), wins.estimates.len());
            for (all, one) in full.genes.iter().zip(&wins.estimates) {
                assert_eq!(all.tag, one.tag);
                assert_eq!((all.n_on, all.n_off), (one.n_on, one.n_off));
                assert_eq!(all.win_delta.to_bits(), one.win_delta.to_bits());
                assert_eq!(all.win_se.to_bits(), one.win_se.to_bits());
                assert_eq!(all.win_z().to_bits(), one.win_z().to_bits());
                let index = header
                    .genes
                    .iter()
                    .position(|name| *name == all.tag)
                    .unwrap();
                let (delta, se, n) = subset_win_contrast(&header, &rows, index, keep).unwrap();
                assert_eq!(n, full.seats);
                assert_eq!(delta.to_bits(), all.win_delta.to_bits());
                assert_eq!(se.to_bits(), all.win_se.to_bits());
            }
        };
        check(|_| true);
        check(|row| row.seat != 0);
        check(|row| row.genome.starts_with('1'));
        check(|row| row.seed == 0);
        check(|_| false);
        assert!(subset_win_contrast(&header, &rows, 2, |_| true).is_none());
        assert!(subset_win_contrast(&header, &rows, 4, |_| true).is_none());
    }

    /// Tranches are newest first (input order), never split a game, and
    /// their seats add up to what was analysed.
    #[test]
    fn reproducibility_tranches_are_newest_first_and_whole_game() {
        let (header, rows) = synthetic(2, 10, |bits, _| (bits[0], 0.3));
        let tranches = reproducibility_tranches(&header, &rows, 9, 3);
        assert_eq!(tranches.len(), 3);
        // 30 seats in games of 3: a 9-seat target is exactly 3 games.
        assert!(
            tranches.iter().all(|t| t.seats % 3 == 0),
            "{:?}",
            tranches.iter().map(|t| t.seats).collect::<Vec<_>>()
        );
        assert_eq!(tranches[0].seats, 9);
        assert_eq!(tranches[0].games, 3);
        // Re-ordering the input re-orders the tranches: the newest games are
        // the last written, not the highest seed.
        let mut reversed = rows.clone();
        reversed.reverse();
        let again = reproducibility_tranches(&header, &reversed, 9, 1);
        assert_eq!(again[0].seats, 9);
        // Everything analysed lands in some tranche when the count allows.
        let all = reproducibility_tranches(&header, &rows, 9, 10);
        assert_eq!(all.iter().map(|t| t.seats).sum::<usize>(), 30);
    }

    /// A planted two-factor synergy is recovered with its sign and size, and
    /// a pure main effect does not masquerade as one.
    #[test]
    fn interactions_recover_a_planted_synergy() {
        let (header, rows) = synthetic(3, 1500, |bits, _| {
            let s = |b: bool| if b { 1.0 } else { -1.0 };
            // y = 0.5 + 0.1·s0 + 0.05·(s1·s2): a main effect and one synergy.
            (
                false,
                0.5 + 0.1 * s(bits[0]) + 0.05 * s(bits[1]) * s(bits[2]),
            )
        });
        let (found, seats) = interactions(&header, &rows, |row| row.score_share);
        assert_eq!(seats, 4500);
        let pair = |a: usize, b: usize| found.iter().find(|i| i.a == a && i.b == b).expect("pair");
        let synergy = pair(1, 2);
        // Marginal, so the other terms' finite-sample correlation leaks in a
        // little; 4,500 seats hold it to the second decimal.
        assert!(
            (synergy.synergy - 0.2).abs() < 0.03,
            "4γ should be near 0.2, got {}",
            synergy.synergy
        );
        assert!(synergy.z() > 10.0, "z {}", synergy.z());
        let none = pair(0, 1);
        assert!(
            none.synergy.abs() < 0.03,
            "a main effect is not a synergy: {}",
            none.synergy
        );
    }

    // Original full-matrix serial timing fit, independent of the shared
    // implementation. Guard both outcomes down to the last bit.
    fn serial_cost_reference(design: &[Vec<f64>], y: &[f64]) -> Option<Vec<(f64, f64)>> {
        let n = y.len();
        let k = design.first()?.len();
        if k == 0 || n < 2 * k + 10 {
            return None;
        }
        let mut xtx = vec![vec![0.0; k]; k];
        let mut xty = vec![0.0; k];
        for (row, &d) in design.iter().zip(y) {
            for i in 0..k {
                xty[i] += row[i] * d;
                for j in 0..k {
                    xtx[i][j] += row[i] * row[j];
                }
            }
        }
        let inverse = invert(&xtx)?;
        let beta: Vec<f64> = (0..k)
            .map(|i| (0..k).map(|j| inverse[i][j] * xty[j]).sum())
            .collect();
        let mut meat = vec![vec![0.0; k]; k];
        for (row, &d) in design.iter().zip(y) {
            let fitted: f64 = row.iter().zip(&beta).map(|(x, b)| x * b).sum();
            let residual2 = (d - fitted).powi(2);
            for i in 0..k {
                for j in 0..k {
                    meat[i][j] += row[i] * row[j] * residual2;
                }
            }
        }
        let hc1 = n as f64 / (n - k) as f64;
        Some(
            (0..k)
                .map(|i| {
                    let variance: f64 = (0..k)
                        .map(|a| {
                            (0..k)
                                .map(|b| inverse[i][a] * meat[a][b] * inverse[b][i])
                                .sum::<f64>()
                        })
                        .sum::<f64>()
                        * hc1;
                    (beta[i], variance.max(0.0).sqrt())
                })
                .collect(),
        )
    }

    #[test]
    fn both_timing_fits_match_the_serial_reference() {
        for k in [2, 7, OLS_PARALLEL_COLUMNS + 1] {
            let n = k * 4 + 20;
            let design: Vec<Vec<f64>> = (0..n)
                .map(|i| {
                    let bits = draw_genome(19, i, 1, 0, &vec![0.5; k - 1], &[]);
                    std::iter::once(1.0)
                        .chain(bits.iter().map(|bit| f64::from(u8::from(*bit))))
                        .collect()
                })
                .collect();
            let time: Vec<_> = (0..n).map(|i| (4.0 + (i % 29) as f64 * 0.3).ln()).collect();
            let compute: Vec<_> = time
                .iter()
                .enumerate()
                .map(|(i, t)| t - (120.0 + (i % 31) as f64).ln())
                .collect();
            let expected = serial_cost_reference(&design, &compute)
                .unwrap()
                .into_iter()
                .zip(serial_cost_reference(&design, &time).unwrap());
            let got = robust_cost_regressions(&design, &compute, &time).unwrap();
            assert_eq!(got.len(), k);
            for ((a, b), (c, d)) in expected.zip(got) {
                for (left, right) in [(a, c), (b, d)] {
                    assert_eq!(left.0.to_bits(), right.0.to_bits());
                    assert_eq!(left.1.to_bits(), right.1.to_bits());
                }
            }

            // Two identical columns make the joint fit singular. Each
            // single-gene fit must still use both outcomes.
            let duplicated: Vec<_> = design.iter().map(|x| vec![x[1], x[1]]).collect();
            let single: Vec<_> = design.iter().map(|x| x[..2].to_vec()).collect();
            let expected = Some((
                serial_cost_reference(&single, &compute).unwrap()[1],
                serial_cost_reference(&single, &time).unwrap()[1],
            ));
            assert_eq!(
                adjusted_cost_effects(&duplicated, &compute, &time),
                vec![expected; 2]
            );
        }
    }

    /// The cost column is the cost of enabling a gene on ONE seat: a game's
    /// seconds per turn grow with how many of its seats carry the gene.
    #[test]
    fn timing_cost_is_per_enabled_seat() {
        let (header, mut rows) = synthetic(2, 400, |bits, _| (bits[0], 0.3));
        let mut on_count: BTreeMap<GameKey, usize> = BTreeMap::new();
        for row in &rows {
            *on_count.entry(row.game_key()).or_default() += usize::from(row.bits()[0]);
        }
        for row in rows.iter_mut() {
            let n = on_count[&row.game_key()] as f64;
            row.turn = 100;
            // +10% compute per enabled seat on gene 0; gene 1 costs nothing.
            row.secs = 50.0 * 1.10f64.powf(n);
        }
        let costs = estimate_costs(&header, &rows, cost_clock(&rows));
        let g0 = costs.get("g0").expect("gene 0 priced");
        assert!(
            (g0.compute_pct() - 10.0).abs() < 0.05,
            "{}",
            g0.compute_pct()
        );
        assert!((g0.time_pct() - 10.0).abs() < 0.05, "{}", g0.time_pct());
        let g1 = costs.get("g1").expect("gene 1 priced");
        assert!(g1.compute_pct().abs() < 0.05, "{}", g1.compute_pct());
        assert_eq!(g0.games, 400);
    }

    /// A stopped worker's game has long wall seconds and ordinary CPU seconds:
    /// when every timed game carries CPU seconds the cost is read on those,
    /// and one row without them sends the whole fit back to the wall clock.
    #[test]
    fn timing_cost_reads_cpu_seconds_when_every_game_has_them() {
        let (header, mut rows) = synthetic(2, 400, |bits, _| (bits[0], 0.3));
        let mut on_count: BTreeMap<GameKey, usize> = BTreeMap::new();
        for row in &rows {
            *on_count.entry(row.game_key()).or_default() += usize::from(row.bits()[0]);
        }
        let keys: Vec<GameKey> = on_count.keys().copied().collect();
        for row in rows.iter_mut() {
            let n = on_count[&row.game_key()] as f64;
            let game = keys.iter().position(|key| *key == row.game_key()).unwrap();
            row.turn = 100;
            // +10% CPU per enabled seat on gene 0. Every third game with the
            // gene on nowhere stood stopped for ten minutes of wall time.
            let cpu = 50.0 * 1.10f64.powf(n);
            let stopped = if n == 0.0 && game % 3 == 0 {
                600.0
            } else {
                0.0
            };
            row.cpu_secs = Some(cpu);
            row.secs = cpu + stopped;
        }
        let cpu = ScreenAnalysis::new(&header, &rows);
        assert_eq!(cpu.clock, CostClock::Cpu);
        assert_eq!(
            cpu.clock.method()["compute"],
            "log of CPU seconds per completed turn, per game"
        );
        assert_eq!(
            cpu.clock.method()["time"],
            "log of whole-game CPU seconds, per game"
        );
        let costs = cpu.costs;
        let g0 = costs.get("g0").expect("gene 0 priced");
        assert!(
            (g0.compute_pct() - 10.0).abs() < 0.05,
            "{}",
            g0.compute_pct()
        );
        // The same rows on the wall clock: the stopped games make the gene
        // look cheap.
        rows[0].cpu_secs = None;
        let mixed = ScreenAnalysis::new(&header, &rows);
        assert_eq!(mixed.clock, CostClock::Wall);
        assert_eq!(
            mixed.clock.method()["compute"],
            "log of wall seconds per completed turn, per game"
        );
        assert_eq!(
            mixed.clock.method()["time"],
            "log of whole-game wall seconds, per game"
        );
        let wall = mixed.costs;
        assert!(
            wall["g0"].compute_pct() < 5.0,
            "{}",
            wall["g0"].compute_pct()
        );
    }

    /// The thread clock runs while the thread computes and not while it
    /// sleeps.
    #[test]
    fn thread_cpu_seconds_count_work_not_waiting() {
        let Some(before) = thread_cpu_seconds() else {
            return; // a platform without the clock writes rows without the column
        };
        std::thread::sleep(std::time::Duration::from_millis(60));
        let slept = thread_cpu_seconds().unwrap() - before;
        assert!((0.0..0.03).contains(&slept), "sleeping cost {slept} CPU s");
        // The tournament can leave a background test with much less than
        // 20 ms on a core in a 60 ms window. Give it more windows if needed,
        // still requiring real CPU time and a bounded wait for a broken clock.
        let mut sum = 0u64;
        let mut worked = 0.0;
        for _ in 0..10 {
            let started = Instant::now();
            while started.elapsed().as_millis() < 60 {
                sum = std::hint::black_box(sum.wrapping_mul(31).wrapping_add(7));
            }
            worked = thread_cpu_seconds().unwrap() - before - slept;
            if worked > 0.02 {
                break;
            }
        }
        assert!(worked > 0.02, "computation cost {worked} CPU s");
    }

    /// Rows without a timing publish no cost guess.
    #[test]
    fn rows_without_timings_publish_no_cost() {
        let (header, rows) = synthetic(2, 50, |bits, _| (bits[0], 0.3));
        assert!(
            estimate_costs(&header, &rows, cost_clock(&rows)).is_empty(),
            "secs are 0.0 in test rows"
        );
    }

    /// The second and third city are each noted once, on the turn before the
    /// first start of turn that counts them; a seat that never reaches the
    /// count keeps `None`, and a row without the marks writes neither key.
    #[test]
    fn city_milestones_mark_the_founding_turns_once() {
        let mut marks = vec![[None; 2]; 3];
        for (turn, counts) in [
            (1, [1, 0, 1]),
            (12, [2, 1, 1]),
            (20, [1, 1, 3]),
            (31, [3, 1, 3]),
        ] {
            note_city_milestones(&mut marks, counts.into_iter(), turn);
        }
        assert_eq!(
            marks[0],
            [Some(11), Some(30)],
            "a lost city does not reset the mark"
        );
        assert_eq!(marks[1], [None, None]);
        assert_eq!(marks[2], [Some(19), Some(19)], "two cities in one turn");
        let mut row = test_row(0, 0, "10", true);
        let text = serde_json::to_string(&row).unwrap();
        assert!(
            !text.contains("city_two_turn") && !text.contains("city_three_turn"),
            "{text}"
        );
        [row.city_two_turn, row.city_three_turn] = marks[0];
        let back: Row = serde_json::from_str(&serde_json::to_string(&row).unwrap()).unwrap();
        assert_eq!(
            (back.city_two_turn, back.city_three_turn),
            (Some(11), Some(30))
        );
    }

    /// ⚠ No fallback to the final count on these two, unlike `cities_60`.
    /// The live side records NOTHING for a run that never reached the mark, so
    /// a fallback here would set a finished game beside an unfinished one.
    #[test]
    fn a_live_mark_is_absent_rather_than_guessed_when_the_game_ended_first() {
        let legacy = r#"{"kind":"game","game":0,"seed":7,"seat":1,"genome":"10","win":false,
            "winner":0,"victory":"score","turn":250,"score":900,"score_share":0.3,"rank":2,
            "cities":8,"alive":true,"secs":50.0,"techs":41}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert_eq!(old.cities_at_game_turn_60, None);
        assert_eq!(old.techs_at_game_turn_150, None);
        let text = serde_json::to_string(&old).unwrap();
        assert!(
            !text.contains("cities_at_game_turn_60") && !text.contains("techs_at_game_turn_150"),
            "an old row stays byte for byte what it was: {text}"
        );
        let mut row = test_row(0, 0, "10", true);
        row.cities_at_game_turn_60 = Some(4);
        row.techs_at_game_turn_150 = Some(31);
        let back: Row = serde_json::from_str(&serde_json::to_string(&row).unwrap()).unwrap();
        assert_eq!(back.cities_at_game_turn_60, Some(4));
        assert_eq!(back.techs_at_game_turn_150, Some(31));
    }

    /// The whole point: a live mark is read at the RAW turn, with no speed
    /// conversion, because the live ladder records it that way. A
    /// `standard_duration` creeping onto either read would silently restore
    /// the mismatch that published two false gaps.
    #[test]
    fn a_live_mark_is_read_without_a_speed_conversion() {
        assert_eq!(LIVE_BAND_GAME_TURN, 60, "civ6_play::OPENING_TEMPO_TURN");
        assert_eq!(LIVE_PACE_GAME_TURN, 150, "civ6_ladder::tech_marks");
        let source = include_str!("gene_screen.rs");
        for constant in ["LIVE_BAND_GAME_TURN", "LIVE_PACE_GAME_TURN"] {
            let reads: Vec<&str> = source
                .lines()
                .filter(|line| line.contains(constant) && line.contains("g.turn >="))
                .collect();
            assert_eq!(reads.len(), 1, "{constant} is read once: {reads:?}");
            assert!(
                !reads[0].contains("standard_duration"),
                "{constant} must be a raw turn: {}",
                reads[0]
            );
        }
        // And the Standard-scaled marks ARE converted, which is why they are
        // a different reading and stay on the row for the science-pace table.
        for constant in ["OPENING_BAND_STANDARD_TURN", "SCIENCE_PACE_STANDARD_TURN"] {
            assert!(
                source.contains(&format!("standard_duration({constant})")),
                "{constant} is converted"
            );
        }
    }

    #[test]
    fn city_development_is_absent_on_an_old_row_and_round_trips_on_a_new_one() {
        let legacy = r#"{"kind":"game","game":0,"seed":7,"seat":1,"genome":"10","win":false,
            "winner":0,"victory":"score","turn":250,"score":900,"score_share":0.3,"rank":2,
            "cities":8,"alive":true,"secs":50.0,"techs":41}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert_eq!(old.districts, None, "a row that never counted says so");
        assert_eq!(old.specialty_districts, None);
        assert_eq!(old.buildings, None);
        let text = serde_json::to_string(&old).unwrap();
        for field in ["districts", "specialty_districts", "buildings"] {
            assert!(
                !text.contains(field),
                "an old row stays byte for byte what it was: {text}"
            );
        }
        let mut row = test_row(0, 0, "10", true);
        row.districts = Some(9);
        row.specialty_districts = Some(4);
        row.buildings = Some(0);
        let back: Row = serde_json::from_str(&serde_json::to_string(&row).unwrap()).unwrap();
        assert_eq!(back.districts, Some(9));
        assert_eq!(back.specialty_districts, Some(4));
        assert_eq!(
            back.buildings,
            Some(0),
            "an empire that built nothing is a reading, not a gap"
        );
    }

    /// The specialty count is the engine's own, not a second list here. A
    /// duplicate would drift the first time Firaxis moved a district.
    #[test]
    fn the_specialty_count_is_asked_of_the_engine() {
        let source = include_str!("gene_screen.rs");
        assert!(
            source.contains("world.city_specialty_district_count(city)"),
            "gene_screen asks the engine which districts are specialty"
        );
        // ⚠ Built at run time. Written as a literal, the needle would appear
        // in this test's own text — `include_str!` includes the tests — and
        // the assertion would fail on itself.
        let duplicate = format!("{}{}", "].", "specialty");
        assert!(
            !source.contains(&duplicate),
            "and reads no district spec directly, which would be a second list"
        );
    }

    #[test]
    fn the_city_ledger_is_absent_on_an_old_row_and_round_trips_on_a_new_one() {
        let legacy = r#"{"kind":"game","game":0,"seed":7,"seat":1,"genome":"10","win":false,
            "winner":0,"victory":"score","turn":250,"score":900,"score_share":0.3,"rank":2,
            "cities":8,"alive":true,"secs":50.0,"techs":41}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert_eq!(old.cities_taken, None, "a row that never counted says so");
        assert_eq!(old.cities_lost, None);
        let text = serde_json::to_string(&old).unwrap();
        assert!(
            !text.contains("cities_taken") && !text.contains("cities_lost"),
            "an old row stays byte for byte what it was: {text}"
        );
        let mut row = test_row(0, 0, "10", true);
        row.cities_taken = Some(2);
        row.cities_lost = Some(0);
        let text = serde_json::to_string(&row).unwrap();
        let back: Row = serde_json::from_str(&text).unwrap();
        assert_eq!(back.cities_taken, Some(2));
        assert_eq!(
            back.cities_lost,
            Some(0),
            "zero lost is a real reading and must survive the round trip"
        );
    }

    #[test]
    fn the_opening_band_is_absent_on_an_old_row_and_round_trips_on_a_new_one() {
        // A row written before the column existed says nothing about the band,
        // which a reader must be able to tell from "opened with none".
        let legacy = r#"{"kind":"game","game":0,"seed":7,"seat":1,"genome":"10","win":false,
            "winner":0,"victory":"score","turn":250,"score":900,"score_share":0.3,"rank":2,
            "cities":8,"alive":true,"secs":50.0,"techs":41}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert_eq!((old.cities_60, old.cities_150), (None, None));
        assert_eq!((old.districts_150, old.production_150), (None, None));
        assert_eq!(old.cities, 8, "the end-of-game count is a different number");
        let text = serde_json::to_string(&old).unwrap();
        assert!(
            !["cities_60", "cities_150", "districts_150", "production_150"]
                .iter()
                .any(|name| text.contains(name)),
            "an old row stays byte for byte what it was: {text}"
        );
        let mut row = test_row(0, 0, "10", true);
        row.cities_60 = Some(5);
        row.cities_150 = Some(9);
        row.districts_150 = Some(12);
        row.production_150 = Some(97.5);
        let text = serde_json::to_string(&row).unwrap();
        assert!(text.contains("\"cities_60\":5,\"cities_150\":9"), "{text}");
        let back: Row = serde_json::from_str(&text).unwrap();
        assert_eq!((back.cities_60, back.cities_150), (Some(5), Some(9)));
        assert_eq!(
            (back.districts_150, back.production_150),
            (Some(12), Some(97.5))
        );
    }

    /// The band mark is the one the live corpus records against, and the two
    /// marks convert through the same speed rule.
    #[test]
    fn the_two_turn_marks_convert_on_the_batchs_own_clock() {
        assert_eq!(OPENING_BAND_STANDARD_TURN, 60, "the measured band's turn");
        let online = civvis::game::Game::new_full(2, 24, 16, 91_009, 250, 0, false);
        let band = online.standard_duration(OPENING_BAND_STANDARD_TURN);
        let pace = online.standard_duration(SCIENCE_PACE_STANDARD_TURN);
        assert!(band > 0, "the band converts to a real turn on this clock");
        assert!(
            band < pace,
            "the opening is read before the middle game: {band} then {pace}"
        );
    }

    #[test]
    fn science_pace_fields_are_absent_on_an_old_row_and_null_in_its_analysis() {
        // A row written before 2026-09-01: no `techs_150`, no `science_end`.
        let legacy = r#"{"kind":"game","game":0,"seed":7,"seat":1,"genome":"10","win":false,
            "winner":0,"victory":"score","turn":250,"score":900,"score_share":0.3,"rank":2,
            "cities":8,"alive":true,"secs":50.0,"techs":41}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert_eq!(old.techs_150, None);
        assert_eq!(old.science_end, None);
        assert_eq!(old.techs, 41);
        let text = serde_json::to_string(&old).unwrap();
        assert!(
            !text.contains("techs_150") && !text.contains("science_end"),
            "an old row stays byte for byte what it was: {text}"
        );
        // A new row carries both and reads them back.
        let mut row = test_row(0, 0, "10", true);
        row.techs_150 = Some(23);
        row.science_end = Some(88.5);
        let text = serde_json::to_string(&row).unwrap();
        assert!(text.contains("\"techs_150\":23"), "{text}");
        let back: Row = serde_json::from_str(&text).unwrap();
        assert_eq!(back.techs_150, Some(23));
        assert_eq!(back.science_end, Some(88.5));
        // A file without the field analyses, and says so: no estimate, and
        // `null` in the JSON rather than a Δ of zero.
        let header = test_header(&["a", "b"]);
        let rows: Vec<Row> = (0..4)
            .flat_map(|game| {
                ["10", "01", "11"]
                    .iter()
                    .enumerate()
                    .map(move |(seat, genome)| test_row(game, seat, genome, seat == 0))
            })
            .collect();
        let estimates = estimate(&header, &rows);
        assert_eq!(estimates.genes.len(), 2);
        for e in &estimates.genes {
            assert_eq!(e.techs_150, None);
            assert_eq!(
                e.techs_end, None,
                "every fixture row has techs 0: no measurement"
            );
            assert_eq!(e.science_end, None);
            assert_eq!(
                (e.techs_boosted_share, e.civics_inspired_share),
                (None, None),
                "no fixture row researched anything: a share of nothing is no measurement"
            );
            assert_eq!(
                pace_json(e.techs_150, e.n_on, e.n_off),
                serde_json::Value::Null
            );
        }
        // One row lacking the field is enough: the file is read as predating it.
        let mut mixed = rows.clone();
        for row in mixed.iter_mut().skip(1) {
            row.techs_150 = Some(20);
        }
        let seats = Seats::of(&header, &mixed);
        assert!(seats.techs_150.is_none());
    }

    /// `science_pace` is the on − off Δ of `techs_150` from the same
    /// clustered contrast the win column uses: seats with the gene on knowing
    /// four more techs at the mark read +4.00, on the same arms the win
    /// column counts, and the JSON block carries exactly that.
    /// The boosted share is the on − off Δ, in points, of the seat's own
    /// ratio `techs_boosted / techs_researched` (and the civic pair), from
    /// the same clustered contrast: seats on arriving boosted at half their
    /// techs against a quarter off read +25.00, a seat that researched
    /// nothing reads zero rather than dividing by it, and the JSON block
    /// carries exactly that under `techs_boosted_share_pp`.
    #[test]
    fn boosted_share_is_the_on_minus_off_share_of_nodes_that_arrived_boosted() {
        let header = test_header(&["a"]);
        let mut rows = Vec::new();
        for game in 0..12 {
            for seat in 0..3 {
                let on = (game + seat) % 2 == 0;
                let mut row = test_row(game, seat, if on { "1" } else { "0" }, false);
                row.techs_researched = 40;
                row.techs_boosted = if on { 20 } else { 10 };
                row.civics_adopted = 20;
                row.civics_inspired = if on { 2 } else { 4 };
                rows.push(row);
            }
        }
        let estimates = estimate(&header, &rows);
        let e = &estimates.genes[0];
        let (techs, se) = e.techs_boosted_share.expect("every row carries the census");
        assert!((techs - 25.0).abs() < 1e-9, "Δ techs boosted share {techs}");
        assert!(se >= 0.0 && se.is_finite(), "se {se}");
        let (civics, _) = e
            .civics_inspired_share
            .expect("every row carries the census");
        assert!(
            (civics + 10.0).abs() < 1e-9,
            "Δ civics inspired share {civics}"
        );
        let json = pace_json(e.techs_boosted_share, e.n_on, e.n_off);
        assert!((json["diff"].as_f64().unwrap() - 25.0).abs() < 1e-9);
        assert_eq!(json["n_on"], 18);
        // A seat that researched nothing is a zero, not a division by zero,
        // and does not make the file read as unmeasured.
        rows[0].techs_researched = 0;
        rows[0].techs_boosted = 0;
        let seats = Seats::of(&header, &rows);
        let shares = seats.techs_boosted_share.expect("other rows carry it");
        assert_eq!(shares[0], 0.0);
        assert!(shares.iter().all(|share| share.is_finite()));
    }

    #[test]
    fn science_pace_is_the_on_minus_off_techs_at_the_standard_turn_mark() {
        let header = test_header(&["a"]);
        let mut rows = Vec::new();
        for game in 0..12 {
            for seat in 0..3 {
                let on = (game + seat) % 2 == 0;
                let mut row = test_row(game, seat, if on { "1" } else { "0" }, false);
                row.techs = if on { 40 } else { 35 };
                row.techs_150 = Some(if on { 24 } else { 20 });
                row.science_end = Some(if on { 90.0 } else { 70.0 });
                rows.push(row);
            }
        }
        let estimates = estimate(&header, &rows);
        let e = &estimates.genes[0];
        assert_eq!((e.n_on, e.n_off), (18, 18));
        let (diff, se) = e.techs_150.expect("every row carries the field");
        assert!((diff - 4.0).abs() < 1e-9, "Δ techs@150 {diff}");
        assert!(se >= 0.0 && se.is_finite(), "se {se}");
        let (end, _) = e.techs_end.expect("every row carries techs");
        assert!((end - 5.0).abs() < 1e-9, "Δ techs at the end {end}");
        let (science, _) = e.science_end.expect("every row carries science_end");
        assert!(
            (science - 20.0).abs() < 1e-9,
            "Δ science per turn {science}"
        );
        let json = pace_json(e.techs_150, e.n_on, e.n_off);
        assert_eq!(json["n_on"], 18);
        assert_eq!(json["n_off"], 18);
        assert!((json["diff"].as_f64().unwrap() - 4.0).abs() < 1e-9);
        assert_eq!(json["z"], pace_z(diff, se));
        // The printed cell and the sort key agree with the block.
        assert!(pace_cell(e.techs_150).starts_with("  +4.00±"));
        assert_eq!(pace_cell(None), format!("{:>14} {:>7}", "-", "-"));
        assert_eq!(pace_abs_z(None), 0.0);
    }

    #[test]
    fn rows_round_trip_through_json_and_a_legacy_row_still_reads() {
        let mut row = test_row(3, 2, "0110", true);
        row.seed = 42;
        row.winner = Some(2);
        row.victory = "science".into();
        row.civ = "rome".into();
        let text = serde_json::to_string(&row).unwrap();
        assert!(
            !text.contains("\"pair\""),
            "a new row carries no pair: {text}"
        );
        assert!(
            !text.contains("\"arm\""),
            "a new row carries no arm: {text}"
        );
        let back: Row = serde_json::from_str(&text).unwrap();
        assert_eq!(back.genome, "0110");
        assert_eq!(back.winner, Some(2));
        assert_eq!(back.game_key(), (42, 0));
        assert!(serde_json::from_str::<Header>(&text)
            .map(|h| h.kind != "header")
            .unwrap_or(true));
        // A paired-design row: the two arms of one pair share a seed and are
        // two games, which the game key tells apart.
        let legacy = r#"{"kind":"game","pair":3,"arm":1,"seed":42,"seat":2,"genome":"0110","win":true,
            "winner":2,"victory":"science","turn":210,"score":1234,"score_share":0.31,"rank":1,
            "cities":9,"alive":true,"secs":12.5}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert_eq!(old.game_key(), (42, 1));
        assert_eq!(old.game, 0);
    }

    /// A file written by the paired designs still analyses: its rows are
    /// seats with genomes, its draw reads as one half, and its pre-registered
    /// comparisons read back as seats.
    #[test]
    fn a_legacy_file_still_analyses() {
        let mut header = test_header(&["a", "b"]);
        header.design = "foldover".into();
        header.prior = Vec::new();
        header.p_on = 0.0;
        header.p_default_on = 0.0;
        assert_eq!(header.on_probabilities(), vec![0.5, 0.5]);
        header.batch = Batch {
            target_games: 0,
            target_seats: 0,
            target_pairs: 100,
            target_comparisons: 600,
            seed_first: 1,
            seed_last: 100,
        };
        assert_eq!(header.batch.intended_seats(), 1_200);
        assert!(header.batch.pre_registered());
        let mut rows = Vec::new();
        for pair in 0..60u64 {
            for arm in 0..2u8 {
                for seat in 0..3 {
                    let bit = (pair as usize + seat).is_multiple_of(2) == (arm == 0);
                    let genome = if bit { "10" } else { "01" };
                    let mut row = test_row(0, seat, genome, bit);
                    row.seed = pair;
                    row.arm = arm;
                    row.pair = pair as usize;
                    rows.push(row);
                }
            }
        }
        let estimates = estimate(&header, &rows);
        assert_eq!(estimates.seats, 360);
        assert_eq!(estimates.games, 120, "two arms on one seed are two games");
        assert!((estimates.genes[0].win_delta - 1.0).abs() < 1e-9);
        assert!((estimates.genes[1].win_delta + 1.0).abs() < 1e-9);
    }

    /// The one-shape rule: the draw design is not a leg of the shape, so a
    /// foldover file at the screen's shape and an independent one both read
    /// `standard`; moving any map leg makes a probe.
    #[test]
    fn the_shape_ignores_the_draw_and_checks_every_map_leg() {
        let mut header = test_header(&["a"]);
        header.players = SCREEN_PLAYERS;
        header.width = SCREEN_WIDTH;
        header.height = SCREEN_HEIGHT;
        header.city_states = SCREEN_CITY_STATES;
        header.map = SCREEN_MAP.id().to_string();
        header.speed = GameSpeed::Online.id().to_string();
        header.turns = GameSpeed::Online.turn_limit();
        header.randomize_civs = true;
        assert_eq!(shape_of(&header), "standard");
        header.design = "foldover".into();
        assert_eq!(shape_of(&header), "standard");
        header.map = "pangaea".into();
        assert_eq!(shape_of(&header), "legacy");
    }

    /// ⚠⚠ THE CONTESTED FIELD MUST NEVER POOL WITH THE STANDARD SCREEN. Every
    /// recorded gene column was taken fieldless, and a contested batch differs
    /// in no map leg at all — same players, map, size, city-states, speed,
    /// clock, lanes and civ shuffle — so without these two legs it would read
    /// `standard` and re-price a hundred genes against a board they were never
    /// measured on. That is the whole safety property of the mode, and it is
    /// the one thing here worth a test of its own.
    #[test]
    fn a_contested_batch_is_never_the_standard_screen() {
        let mut header = test_header(&["a"]);
        header.players = SCREEN_PLAYERS;
        header.width = SCREEN_WIDTH;
        header.height = SCREEN_HEIGHT;
        header.city_states = SCREEN_CITY_STATES;
        header.map = SCREEN_MAP.id().to_string();
        header.speed = GameSpeed::Online.id().to_string();
        header.turns = GameSpeed::Online.turn_limit();
        header.randomize_civs = true;
        assert_eq!(
            shape_of(&header),
            "standard",
            "the fieldless control is the screen"
        );

        header.contested_field = "diplomatic,culture".into();
        assert_eq!(
            shape_of(&header),
            "legacy",
            "a pinned field is a different board"
        );
        header.contested_field = String::new();

        // And the competitions on their own, because a fieldless batch that
        // seats scored competitions is also not the world the ledger holds.
        header.native_competitions = true;
        assert_eq!(shape_of(&header), "legacy");
        header.native_competitions = false;
        assert_eq!(shape_of(&header), "standard");
        header.player_contract = civvis::ai::player::CONTRACT.to_string();
        assert_eq!(
            shape_of(&header),
            "legacy",
            "missing competitions is an observed-player probe"
        );
        header.native_competitions = true;
        assert_eq!(shape_of(&header), "standard");
        header.contested_field = "diplomatic".into();
        assert_eq!(
            shape_of(&header),
            "legacy",
            "no reserved seats in either standard contract"
        );
    }

    /// Both legs default to the fieldless values, so every file written before
    /// the contested field keeps exactly the shape it always had.
    #[test]
    fn a_file_written_before_the_contested_field_is_still_the_screen() {
        let before = r#"{"kind":"header","genes":["a"],"screened":["a"],"players":6,"width":74,
            "height":46,"turns":250,"city_states":9,"speed":"online","map":"continents",
            "baseline":"best","start_seed":1,"randomize_civs":true,"all_seats":true,
            "design":"independent","prior":[0.5],"p_on":0.5,"p_default_on":0.75}"#
            .replace(['\n', ' '], "");
        let header: Header = serde_json::from_str(&before).expect("a pre-field header parses");
        assert!(header.contested_field.is_empty());
        assert!(!header.native_competitions);
        assert_eq!(shape_of(&header), "standard");
    }

    /// ⭐ The fast self-play probe is a different game: a simultaneous batch
    /// reads `legacy`, a sequential header carries no `turn_structure` at all
    /// (so every file before the leg is byte-for-byte what it was), and the
    /// leg survives a round trip.
    #[test]
    fn a_simultaneous_batch_is_never_the_screen() {
        let mut header = screen_header(&["a"]);
        header.player_contract = civvis::ai::player::CONTRACT.to_string();
        header.native_competitions = true;
        assert_eq!(shape_of(&header), "standard");
        let sequential = serde_json::to_string(&header).expect("a header serializes");
        assert!(!sequential.contains("turn_structure"));
        header.turn_structure = "simultaneous".into();
        assert_eq!(shape_of(&header), "legacy");
        let written = serde_json::to_string(&header).expect("a header serializes");
        let read: Header = serde_json::from_str(&written).expect("and parses back");
        assert_eq!(read.turn_structure, "simultaneous");
        assert_eq!(shape_of(&read), "legacy");
    }

    fn screen_header(genes: &[&str]) -> Header {
        let mut header = test_header(genes);
        header.players = SCREEN_PLAYERS;
        header.width = SCREEN_WIDTH;
        header.height = SCREEN_HEIGHT;
        header.city_states = SCREEN_CITY_STATES;
        header.map = SCREEN_MAP.id().to_string();
        header.speed = GameSpeed::Online.id().to_string();
        header.turns = GameSpeed::Online.turn_limit();
        header.randomize_civs = true;
        header
    }

    /// ⭐ `rotate:2` is ten masks, each seed always the same one, every mask
    /// exactly a tenth of a thousand consecutive seeds, every lane closed in
    /// exactly two fifths of them — and score never.
    #[test]
    fn the_victory_mask_is_deterministic_and_balanced() {
        let mask = VictoryMask::parse("rotate:2").expect("parses");
        let all = civvis::game::VictoryConditions::default();
        assert_eq!(mask.masks(all).len(), 10, "C(5,2)");
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut closed_per_lane: BTreeMap<&str, usize> = BTreeMap::new();
        for seed in 26_081_900u64..26_082_900 {
            let closed = mask.closed(seed, all);
            assert_eq!(
                closed,
                mask.closed(seed, all),
                "the same seed, the same mask"
            );
            assert_eq!(closed.len(), 2);
            let mut sorted = closed.clone();
            sorted.sort_unstable();
            assert_eq!(closed, sorted, "closed lanes are sorted");
            assert!(
                !closed.contains(&"score"),
                "score is the clock and never closes"
            );
            for lane in &closed {
                *closed_per_lane.entry(lane).or_default() += 1;
            }
            *counts.entry(mask_key(&closed)).or_default() += 1;
            let applied = mask.apply(seed, all);
            assert!(applied.score);
            for lane in MASKABLE_LANES {
                assert_eq!(
                    applied.is_enabled(lane),
                    !closed.contains(&lane),
                    "{lane} at {seed}"
                );
            }
        }
        assert_eq!(counts.len(), 10);
        assert!(counts.values().all(|&n| n == 100), "{counts:?}");
        assert_eq!(closed_per_lane.len(), 5);
        assert!(
            closed_per_lane.values().all(|&n| n == 400),
            "{closed_per_lane:?}"
        );
        assert_eq!(
            mask.games_by_mask(26_081_900, 1000, all),
            counts,
            "the header pre-registers exactly what the seeds play"
        );
    }

    /// Score stays on for every N, and a rotation must leave a real lane open.
    #[test]
    fn the_victory_mask_never_closes_score_at_any_width() {
        let all = civvis::game::VictoryConditions::default();
        for n in 1..=4 {
            let mask = VictoryMask::parse(&format!("rotate:{n}")).expect("parses");
            for seed in 0..64u64 {
                assert!(mask.apply(seed, all).score);
                assert!(!mask.closed(seed, all).contains(&"score"));
            }
        }
        // A batch-level restriction narrows what the rotation draws from.
        let two = civvis::game::VictoryConditions::parse("science,culture,score").expect("parses");
        let mask = VictoryMask::parse("rotate:1").expect("parses");
        assert_eq!(mask.lanes(two), vec!["science", "culture"]);
        assert_eq!(mask.masks(two), vec![vec!["science"], vec!["culture"]]);
        assert!(VictoryMask::parse("rotate:0").is_err());
        assert!(VictoryMask::parse("random:2").is_err());
        assert!(VictoryMask::parse("rotate:x").is_err());
    }

    /// ⭐ `cycle:` plays its named masks in turn by seed: Home's three 6P
    /// columns a third of the games each, every lane live across the batch,
    /// score never closed, and the header pre-registers what the seeds play.
    #[test]
    fn a_victory_mask_cycle_plays_its_masks_in_turn() {
        let spec = "cycle:none,diplomatic,religious+diplomatic";
        let mask = VictoryMask::parse(spec).expect("parses");
        assert_eq!(
            mask.id(),
            "cycle:none,diplomatic,diplomatic+religious",
            "each mask's lanes sorted, the order of the list kept"
        );
        assert_eq!(
            VictoryMask::parse(&mask.id()).expect("the id parses back"),
            mask
        );
        let all = civvis::game::VictoryConditions::default();
        assert_eq!(mask.fewest_open(all), 3);
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for seed in 20_261_009_830_260u64..20_261_009_830_260 + 900 {
            let closed = mask.closed(seed, all);
            assert_eq!(
                closed,
                mask.closed(seed, all),
                "the same seed, the same mask"
            );
            let expected: Vec<&str> = match seed % 3 {
                0 => vec![],
                1 => vec!["diplomatic"],
                _ => vec!["diplomatic", "religious"],
            };
            assert_eq!(closed, expected, "seed {seed}");
            let applied = mask.apply(seed, all);
            assert!(applied.score && applied.science && applied.culture && applied.domination);
            assert_eq!(applied.diplomatic, seed % 3 == 0);
            assert_eq!(applied.religious, seed % 3 != 2);
            *counts.entry(mask_key(&closed)).or_default() += 1;
        }
        assert_eq!(
            counts,
            BTreeMap::from([
                ("none".to_string(), 300),
                ("diplomatic".to_string(), 300),
                ("diplomatic+religious".to_string(), 300),
            ])
        );
        assert_eq!(
            mask.games_by_mask(20_261_009_830_260, 900, all),
            counts,
            "the header pre-registers exactly what the seeds play"
        );
        // A repeated entry weights its mask.
        let weighted = VictoryMask::parse("cycle:none,diplomatic+religious,diplomatic+religious")
            .expect("parses");
        let closed_games = (0..300u64)
            .filter(|&seed| !weighted.closed(seed, all).is_empty())
            .count();
        assert_eq!(closed_games, 200);
    }

    /// A cycle must be a cycle of real masks that keeps every lane live.
    #[test]
    fn a_victory_mask_cycle_refuses_what_is_not_the_standard_shape() {
        for bad in [
            "cycle:diplomatic",
            "cycle:",
            "cycle:none,",
            "cycle:none,score",
            "cycle:none,diplomatic+diplomatic",
            "cycle:none,diplomacy",
            "cycle:diplomatic,diplomatic+religious",
        ] {
            assert!(VictoryMask::parse(bad).is_err(), "{bad} must be refused");
        }
        let everything =
            VictoryMask::parse("cycle:none,science+culture+religious+diplomatic+domination")
                .expect("parses: every lane is open in the first mask");
        let all = civvis::game::VictoryConditions::default();
        assert_eq!(
            everything.fewest_open(all),
            0,
            "main refuses a mask that leaves only score to end the game"
        );
        // A batch-level restriction narrows what a mask can close.
        let narrow = civvis::game::VictoryConditions::parse("science,culture,diplomatic,score")
            .expect("parses");
        let mask = VictoryMask::parse("cycle:none,diplomatic").expect("parses");
        assert_eq!(mask.fewest_open(narrow), 2);
        assert_eq!(mask.masks(narrow), vec![vec![], vec!["diplomatic"]]);
    }

    /// A row carries the lanes its game closed, sorted; an unmasked row writes
    /// nothing and a file written before the field reads as unmasked.
    #[test]
    fn rows_carry_the_lanes_their_game_closed() {
        let mut row = test_row(3, 1, "01", false);
        let text = serde_json::to_string(&row).expect("serializes");
        assert!(
            !text.contains("victories_off"),
            "an unmasked row is unchanged: {text}"
        );
        let back: Row = serde_json::from_str(&text).expect("parses");
        assert!(back.victories_off.is_empty());
        row.victories_off = vec!["culture".into(), "science".into()];
        let text = serde_json::to_string(&row).expect("serializes");
        assert!(
            text.contains(r#""victories_off":["culture","science"]"#),
            "{text}"
        );
        let back: Row = serde_json::from_str(&text).expect("parses");
        assert_eq!(back.victories_off, row.victories_off);
    }

    /// ⭐ A rotating batch IS the standard screen: `victories` is the batch-level
    /// set and every lane is live across the batch. A `--victories`
    /// restriction stays a probe.
    #[test]
    fn a_rotating_mask_batch_is_the_standard_screen() {
        let mut header = screen_header(&["a"]);
        assert_eq!(shape_of(&header), "standard");
        header.victory_mask = "rotate:2".into();
        header.victory_mask_games = BTreeMap::from([("culture+science".to_string(), 1)]);
        assert_eq!(
            shape_of(&header),
            "standard",
            "every lane is live across the batch"
        );
        header.victories = "domination,score".into();
        assert_eq!(
            shape_of(&header),
            "legacy",
            "a restricted batch-level set is a probe"
        );
    }

    /// ⭐ `king:1,emperor:2,immortal:1` over a thousand consecutive seeds is
    /// 250 / 500 / 250 exactly, the same seed always the same rung, and the
    /// header pre-registers what the seeds play.
    #[test]
    fn the_rung_rotation_is_deterministic_and_takes_its_shares() {
        let known = ["prince", "king", "emperor", "immortal", "deity"];
        let rotation =
            DifficultyRotation::parse("king:1,emperor:2,immortal:1", &known).expect("parses");
        assert_eq!(rotation.id(), "king:1,emperor:2,immortal:1");
        assert_eq!(rotation.total(), 4);
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for seed in 26_081_900u64..26_082_900 {
            let rung = rotation.rung(seed);
            assert_eq!(rung, rotation.rung(seed));
            *counts.entry(rung.to_string()).or_default() += 1;
        }
        assert_eq!(
            counts,
            BTreeMap::from([
                ("king".to_string(), 250),
                ("emperor".to_string(), 500),
                ("immortal".to_string(), 250)
            ])
        );
        assert_eq!(rotation.games_by_rung(26_081_900, 1000), counts);
        // A bare rung counts once; the refusals.
        let bare = DifficultyRotation::parse("king,emperor", &known).expect("parses");
        assert_eq!(bare.id(), "king:1,emperor:1");
        assert!(
            DifficultyRotation::parse("king:1", &known).is_err(),
            "one rung is --difficulty"
        );
        assert!(DifficultyRotation::parse("king:0,emperor:1", &known).is_err());
        assert!(DifficultyRotation::parse("king:1,king:1", &known).is_err());
        assert!(DifficultyRotation::parse("king:1,godlike:1", &known).is_err());
        assert!(DifficultyRotation::parse("king:x,emperor:1", &known).is_err());
    }

    /// A row carries its game's rung; an old row reads as the Prince default.
    #[test]
    fn rows_carry_the_rung_their_game_played() {
        let mut row = test_row(1, 0, "1", true);
        let text = serde_json::to_string(&row).expect("serializes");
        assert!(!text.contains("difficulty"), "{text}");
        assert_eq!(
            row_rung(&serde_json::from_str::<Row>(&text).expect("parses")),
            "prince"
        );
        row.difficulty = "emperor".into();
        let back: Row = serde_json::from_str(&serde_json::to_string(&row).expect("serializes"))
            .expect("parses");
        assert_eq!(back.difficulty, "emperor");
        assert_eq!(row_rung(&back), "emperor");
    }

    #[test]
    fn tournaments_use_deity_barbarians_without_changing_normal_games() {
        let options = GameOptions::new(2, 12, 10, 42, 5, 0);
        assert_eq!(options.barbarian_difficulty, "emperor");
        let normal_rung = options.difficulty.clone();
        let game = Game::new_with(tournament_options(options));
        assert_eq!(game.barbarian_difficulty, "deity");
        assert_eq!(game.difficulty, normal_rung);
        assert!(game.players.iter().any(|player| player.is_barbarian));
    }

    /// The tournament's Barbarians know what half of a live Deity table's
    /// AIs know by each turn: no seat here plays Deity, so the rung has to
    /// bring that field with it (`DifficultySpec::barb_field_techs`). A
    /// normal game's rung carries no clock.
    #[test]
    fn tournament_barbarians_keep_the_deity_fields_clock() {
        let options = GameOptions::new(2, 12, 10, 42, 5, 0);
        let normal = Game::new_with(options.clone());
        assert!(
            normal.rules.difficulties[normal.barbarian_difficulty.as_str()]
                .barb_field_techs
                .is_empty()
        );
        let game = Game::new_with(tournament_options(options));
        let clock = &game.rules.difficulties[SCREEN_BARBARIAN_DIFFICULTY].barb_field_techs;
        assert!(
            clock.len() > 60,
            "the tournament's barbarian rung lost its field clock ({} entries)",
            clock.len()
        );
        assert!(clock.keys().all(|tech| game.rules.techs.contains_key(tech)));
        assert!(clock.values().all(|turn| (1..=250).contains(turn)));
    }

    #[test]
    fn barbarian_provenance_round_trips_without_relabeling_old_results() {
        let mut header = screen_header(&["a"]);
        header.barbarian_difficulty = SCREEN_BARBARIAN_DIFFICULTY.into();
        let mut value = serde_json::to_value(&header).unwrap();
        let restored: Header = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(restored.barbarian_difficulty, "deity");
        assert!(difficulty_line(&restored).contains("(deity)"));
        value
            .as_object_mut()
            .unwrap()
            .remove("barbarian_difficulty");
        let historical: Header = serde_json::from_value(value).unwrap();
        assert!(historical.barbarian_difficulty.is_empty());
        assert!(difficulty_line(&historical).contains("(unrecorded)"));
        assert!(!difficulty_line(&historical).contains("deity"));
    }

    /// A rotating batch at the screen's shape is the standard screen: the
    /// rung is provenance, not a leg.
    #[test]
    fn a_rung_rotation_batch_is_the_standard_screen() {
        let mut header = screen_header(&["a"]);
        header.difficulty = "emperor".into();
        assert_eq!(shape_of(&header), "standard");
        header.difficulty = String::new();
        header.difficulty_rotate = "king:1,emperor:2,immortal:1".into();
        assert_eq!(shape_of(&header), "standard");
    }

    /// The per-rung table on a synthetic rotating batch: games per rung in
    /// ladder order, the top genes by |win Δ|, and a gene that pays on one
    /// rung only reads that way.
    #[test]
    fn the_rung_table_reads_a_gene_per_rung() {
        let known = ["king", "emperor", "immortal"];
        let rotation =
            DifficultyRotation::parse("king:1,emperor:2,immortal:1", &known).expect("parses");
        let mut header = screen_header(&["only-on-immortal", "everywhere", "inert"]);
        header.difficulty_rotate = rotation.id();
        let probabilities = vec![0.5; 3];
        let mut rows = Vec::new();
        let games = 400;
        for game in 0..games {
            let seed = 700_000 + game as u64;
            let rung = rotation.rung(seed).to_string();
            let genomes: Vec<Vec<bool>> = (0..6)
                .map(|seat| draw_genome(9, game, 6, seat, &probabilities, &[]))
                .collect();
            // `everywhere` wins on every rung; `only-on-immortal` decides
            // only immortal games, where it outranks everything.
            let winner = if rung == "immortal" {
                genomes.iter().position(|bits| bits[0]).unwrap_or(game % 6)
            } else {
                genomes.iter().position(|bits| bits[1]).unwrap_or(game % 6)
            };
            for (seat, bits) in genomes.iter().enumerate() {
                let mut row = test_row(game, seat, &genome_string(bits), seat == winner);
                row.seed = seed;
                row.difficulty = rung.clone();
                rows.push(row);
            }
        }
        let report = rung_report(&header, &rows).expect("a rotating batch reports");
        assert_eq!(
            report.games,
            vec![
                ("king".to_string(), 100),
                ("emperor".to_string(), 200),
                ("immortal".to_string(), 100)
            ],
            "ladder order, exact shares"
        );
        assert_eq!(report.genes.len(), 3);
        let immortal_only = report
            .genes
            .iter()
            .find(|(tag, _, _)| tag == "only-on-immortal")
            .expect("in the table");
        let per_rung = &immortal_only.2;
        assert!(per_rung[2].0 > 0.3, "immortal Δ {:+.3}", per_rung[2].0);
        assert!(per_rung[0].0.abs() < 0.15, "king Δ {:+.3}", per_rung[0].0);
        assert_eq!(per_rung[0].2 + per_rung[1].2 + per_rung[2].2, 2400);
        let json = report.json();
        assert_eq!(json["rotation"], rotation.id());
        assert_eq!(json["top_genes"].as_array().expect("array").len(), 3);
        // One rung throughout, no rotation declared: nothing to split.
        let plain = screen_header(&["a"]);
        let plain_rows = vec![test_row(0, 0, "1", true), test_row(0, 1, "0", false)];
        assert!(rung_report(&plain, &plain_rows).is_none());
        print_difficulty_rungs(&header, &rows);
    }

    /// ⭐ The rival kind rotates through the three kinds exactly, the chair
    /// rotates with the game, and a firaxis-mix rival's lane comes in the
    /// live census's shares over a window of 72 firaxis-mix games.
    #[test]
    fn the_rival_mix_rotates_kind_chair_and_lane_deterministically() {
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for seed in 26_081_900u64..26_082_899 {
            assert_eq!(rival_kind(seed), rival_kind(seed));
            *kinds.entry(rival_kind(seed)).or_default() += 1;
        }
        assert_eq!(
            kinds.values().copied().collect::<Vec<_>>(),
            vec![333, 333, 333]
        );
        assert_eq!(
            rival_games(false, 26_081_900, 999)
                .values()
                .copied()
                .collect::<Vec<_>>(),
            vec![333, 333, 333]
        );
        assert_eq!(
            (0..12).map(|game| rival_index(6, game)).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 0, 1, 2, 3, 4, 5]
        );
        // Every third seed is a firaxis-mix game; 72 of them play each lane
        // in its weight exactly.
        let mut lanes: BTreeMap<&str, usize> = BTreeMap::new();
        let mut seen = 0;
        let mut seed = 0u64;
        while seen < 72 {
            if rival_kind(seed) == "firaxis-mix" {
                *lanes.entry(firaxis_mix_target(seed).as_str()).or_default() += 1;
                seen += 1;
            }
            seed += 1;
        }
        assert_eq!(
            lanes,
            BTreeMap::from([
                ("diplomatic", 32),
                ("culture", 27),
                ("religious", 8),
                ("science", 4),
                ("domination", 1)
            ])
        );
        // The three seats build.
        let genes = gene_table();
        let genome = vec![false; genes.len()];
        assert!(rival_seat("legacy", 1, &genes, &genome)
            .victory_target()
            .is_none());
        assert!(rival_seat(OLDGUARD_KIND, 1, &genes, &genome)
            .victory_target()
            .is_none());
        // Only an oldguard chair at Deity settles like the live Deity field.
        assert!(oldguard_settles_like_deity(OLDGUARD_KIND, "deity"));
        assert!(!oldguard_settles_like_deity(OLDGUARD_KIND, "immortal"));
        assert!(!oldguard_settles_like_deity(OLDGUARD_KIND, "prince"));
        assert!(!oldguard_settles_like_deity(FAITHFUL_KIND, "deity"));
        assert!(!oldguard_settles_like_deity("legacy", "deity"));
        // Both calibrated fields leave the Statue of Liberty to our seat; the
        // `firaxis-mix` and self-play fields race it for the wonder.
        assert!(rivals_leave_the_statue(false, true));
        assert!(rivals_leave_the_statue(true, false));
        assert!(!rivals_leave_the_statue(false, false));
        assert_eq!(
            rival_seat("firaxis-mix", 1, &genes, &genome).victory_target(),
            Some(firaxis_mix_target(1))
        );
        assert!(rival_seat("random", 1, &genes, &genome)
            .victory_target()
            .is_none());
    }

    /// ⭐ `firaxis-faithful`: one kind in every game, and a lane hashed per
    /// (seed, chair) that keeps the census's shares, never runs in blocks,
    /// and splits the chairs of one game.
    #[test]
    fn firaxis_faithful_seats_one_kind_and_draws_each_chairs_lane() {
        for seed in 29_500_000u64..29_500_300 {
            assert_eq!(batch_rival_kind(true, seed), FAITHFUL_KIND);
            assert_eq!(batch_rival_kind(false, seed), rival_kind(seed));
            assert_eq!(faithful_lane(seed, 2), faithful_lane(seed, 2));
        }
        assert_eq!(
            rival_games(true, 29_500_000, 99),
            BTreeMap::from([(FAITHFUL_KIND.to_string(), 99)])
        );
        assert_eq!(batch_rival_mix(true), FAITHFUL_KIND);
        assert_eq!(batch_rival_mix(false), "firaxis-mix");
        // The census's shares over 21,000 games of five chairs.
        let total: u64 = LIVE_IMMORTAL_LANES.iter().map(|(_, weight)| weight).sum();
        let mut lanes: BTreeMap<&str, usize> = BTreeMap::new();
        let draws = 21_000 * 5;
        for seed in 0u64..21_000 {
            for chair in 0..5 {
                *lanes.entry(faithful_lane_name(seed, chair)).or_default() += 1;
            }
        }
        for (target, weight) in LIVE_IMMORTAL_LANES {
            let name = target.map_or("own-choice", VictoryTarget::as_str);
            let share = lanes[name] as f64 / draws as f64;
            let want = weight as f64 / total as f64;
            assert!(
                (share - want).abs() < 0.01,
                "{name}: {share:.4} vs {want:.4}"
            );
        }
        assert_eq!(
            lanes.keys().copied().collect::<Vec<_>>(),
            ["culture", "own-choice", "religious", "science"]
        );
        // ⚠ No blocks: `firaxis_mix_target` hands 96 consecutive seeds one
        // lane; the faithful draw mixes inside any short window, the 49-game
        // window of the 2026-10-30 screen included.
        for start in [0u64, 29_500_000, 29_500_105, 31_000_000] {
            let window: BTreeSet<&str> = (start..start + 24)
                .map(|seed| faithful_lane_name(seed, 0))
                .collect();
            assert!(window.len() >= 3, "seeds {start}..+24 drew {window:?}");
        }
        // The chairs of one game draw independently: five chairs share one
        // lane about as often as the weights' fifth powers say (27% with the
        // Science lane at 390 of 505), not in the blocks a per-game draw
        // would give.
        let games = 2_000u64;
        let all_one_lane = (0..games)
            .filter(|&seed| {
                (0..5)
                    .map(|chair| faithful_lane(seed, chair))
                    .collect::<Vec<_>>()
                    .windows(2)
                    .all(|pair| pair[0] == pair[1])
            })
            .count();
        let expected: f64 = LIVE_IMMORTAL_LANES
            .iter()
            .map(|(_, weight)| (*weight as f64 / total as f64).powi(5))
            .sum();
        let share = all_one_lane as f64 / games as f64;
        assert!(
            (share - expected).abs() < 0.04,
            "{all_one_lane} of {games} games gave every chair one lane, against {expected:.3}"
        );
        // The seat retargets at its lane, and an own-choice chair at nothing.
        let genes = gene_table();
        for seed in 0u64..40 {
            for chair in 0..3 {
                assert_eq!(
                    faithful_rival_seat(&genes, seed, chair, false).victory_target(),
                    faithful_lane(seed, chair)
                );
            }
        }
        assert!((0u64..200).any(|seed| faithful_lane(seed, 0).is_none()));
    }

    /// The switch takes the free boosts from the rung the game plays and
    /// leaves the rest of its handicap.
    #[test]
    fn chairs_without_era_boosts_keep_the_rest_of_the_handicap() {
        let mut world = Game::new_full(2, 24, 16, 77_000_001, 250, 0, false);
        // The shipped rungs grant none since 2026-12-23; a mod's may.
        for rung in ["immortal", "deity"] {
            let rules = std::sync::Arc::make_mut(&mut world.rules);
            let spec = rules.difficulties.get_mut(rung).unwrap();
            assert_eq!(spec.ai_era_boosts, 0, "{rung} ships none");
            spec.ai_era_boosts = 4;
        }
        let before = world.rules.difficulties["deity"].clone();
        without_era_boosts(&mut world, "deity");
        let after = &world.rules.difficulties["deity"];
        assert_eq!(after.ai_era_boosts, 0);
        assert_eq!(after.ai_combat_strength, before.ai_combat_strength);
        assert_eq!(after.ai_xp_pct, before.ai_xp_pct);
        assert!(world.rules.difficulties["immortal"].ai_era_boosts > 0);
    }

    /// The `rhai-5-live` chairs' frozen genome is the list it was matched with,
    /// not the defaults of the day, and the registry still carries most of it.
    /// If this fails for want of genes, match the field to live again.
    #[test]
    fn a_rhai_live_chair_plays_its_frozen_genome() {
        let genes = gene_table();
        let genome = rhai_live_genome(&genes);
        let on = genome.iter().filter(|&&on| on).count();
        let listed = include_str!("gene_screen/rhai_live_chairs.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .count();
        assert_eq!(listed, 486);
        assert!(on * 10 >= listed * 7, "{on} of {listed} still exist");
        assert_ne!(genome, faithful_genome(&genes));
    }

    /// ⭐ THE ARM NEVER REACHES THE OPPOSITION. A faithful chair plays the
    /// ledger's deployment genome — what a `--deployment-genome` measured seat
    /// draws — whatever the arms drew and whatever `--live-genome` rewrote,
    /// and `faithful_rival_seat` takes no genome to be handed one.
    #[test]
    fn the_arms_genome_never_reaches_a_faithful_chair() {
        let genes = gene_table();
        let deployment = faithful_genome(&genes);
        assert_eq!(
            deployment,
            genes.iter().map(|gene| gene.default_on).collect::<Vec<_>>(),
            "the faithful chair plays the ledger default"
        );
        assert!(deployment.iter().any(|&on| on) && deployment.iter().any(|&on| !on));
        // It is exactly what a measured seat of a `--deployment-genome` run
        // draws, in every seat of every game.
        let tags: Vec<String> = genes.iter().map(|gene| gene.tag.to_string()).collect();
        let families = families_of(&tags);
        let nothing = vec![false; genes.len()];
        let pinned = on_probabilities(&genes, &nothing, 0.25, 0.75, &families);
        for game in 0..4 {
            for seat in 0..6 {
                assert_eq!(
                    draw_genome(29_500_000, game, 6, seat, &pinned, &families),
                    deployment
                );
            }
        }
        // A screen's arms draw genomes that differ from it, seat by seat...
        let screened = vec![true; genes.len()];
        let drawn = on_probabilities(&genes, &screened, 0.25, 0.75, &families);
        let arms: Vec<Vec<bool>> = (0..6)
            .map(|seat| draw_genome(29_500_000, 0, 6, seat, &drawn, &families))
            .collect();
        assert!(arms.iter().all(|arm| *arm != deployment));
        // ...and `--live-genome` rewrites every `default_on`, but the faithful
        // genome is read from the ledger, not from the table it rewrote.
        let mut rewritten = gene_table();
        apply_live_genome(&mut rewritten, &LiveGenome::new());
        assert!(rewritten.iter().all(|gene| !gene.default_on));
        assert_eq!(faithful_genome(&rewritten), deployment);
    }

    /// ⭐ `--trace` adds a `trace` array to a row and nothing else: a row
    /// without one serializes exactly as before, and one with it round-trips.
    #[test]
    fn a_trace_is_absent_without_the_flag_and_round_trips_with_it() {
        let plain = test_row(0, 0, "1", false);
        let text = serde_json::to_string(&plain).expect("serializes");
        assert!(!text.contains("\"trace\""), "{text}");
        let mut traced = plain.clone();
        traced.trace = vec![TraceSample {
            turn: 80,
            alive: true,
            handicapped: true,
            cities: 6,
            population: 45,
            production: 134.5,
            food: 60.0,
            science: 89.5,
            culture: 94.9,
            gold: 40.0,
            faith: 10.0,
            tourism: 41.3,
            domestic: 35,
            foreign: 2,
            techs: 29,
            civics: 20,
            wonders: 4,
            districts: 12,
            religion: true,
            holy_site: true,
            cities_following: 0,
            majors_following: 0,
            walled: 0,
            near_housing: 0,
            near_housing_fed: 0,
            units_killed: Some(3),
            units_lost: Some(5),
            units_lost_to_majors: Some(4),
            units_lost_to_barbarians: Some(1),
            civilians_lost: None,
            trade_capacity: Some(3),
            trade_routes: Some(2),
            trade_routes_foreign: Some(1),
            route_gold: Some(9.0),
            route_other_yields: Some(4.0),
            treasury: Some(120.5),
            net_gold: Some(-3.5),
            books: BTreeMap::new(),
        }];
        let text = serde_json::to_string(&traced).expect("serializes");
        let back: Row = serde_json::from_str(&text).expect("parses");
        assert_eq!(back.trace, traced.trace);
        let without: Row =
            serde_json::from_str(&serde_json::to_string(&plain).expect("serializes"))
                .expect("parses");
        assert!(without.trace.is_empty());
        assert!(TRACE_TURNS.windows(2).all(|pair| pair[0] < pair[1]));
        for mark in [20, 40, 60, 80, 100, 125, 150, 175] {
            assert!(
                TRACE_TURNS.contains(&mark),
                "the live census reads turn {mark}"
            );
        }
    }

    /// ⭐ `--rival-rung` names a rung or steps below each game's, never off
    /// the ladder, and `--rival-pace` gives one chair per game the best
    /// rival's two cities over the curve.
    #[test]
    fn the_rival_rung_resolves_on_the_ladder_and_the_pace_marks_one_chair() {
        let rules = civvis::rules::Rules::embedded();
        let ladder = difficulty_ladder(&rules);
        assert_eq!(
            RivalRung::parse("king", &ladder),
            Ok(RivalRung::Named("king".into()))
        );
        assert_eq!(RivalRung::parse("-2", &ladder), Ok(RivalRung::Below(2)));
        assert!(RivalRung::parse("-0", &ladder).is_err());
        assert!(RivalRung::parse("-x", &ladder).is_err());
        assert!(RivalRung::parse("godlike", &ladder).is_err());
        assert_eq!(RivalRung::Below(2).id(), "-2");
        assert_eq!(RivalRung::Named("prince".into()).id(), "prince");
        assert_eq!(RivalRung::Below(2).resolve("immortal", &ladder), "king");
        assert_eq!(RivalRung::Below(2).resolve("emperor", &ladder), "prince");
        assert_eq!(RivalRung::Below(3).resolve("immortal", &ladder), "prince");
        assert_eq!(RivalRung::Below(30).resolve("prince", &ladder), ladder[0]);
        assert_eq!(
            RivalRung::Named("king".into()).resolve("deity", &ladder),
            "king"
        );
        let genes = gene_table();
        for seed in 0u64..6 {
            for chair in 0..5 {
                let paced = faithful_rival_seat(&genes, seed, chair, true);
                assert_eq!(
                    paced.rival_city_pace(),
                    Some(if chair == 0 { RIVAL_PACE_BEST_EXTRA } else { 0 })
                );
                assert_eq!(paced.victory_target(), faithful_lane(seed, chair));
                assert_eq!(
                    faithful_rival_seat(&genes, seed, chair, false).rival_city_pace(),
                    None
                );
            }
        }
    }

    /// The calibration is provenance: absent from a header that did not
    /// set it, kept through a round trip, and named in the banner.
    #[test]
    fn the_calibration_rides_the_header_only_when_set() {
        let mut header = screen_header(&["a"]);
        header.rivals = FAITHFUL_KIND.into();
        header.handicap = HANDICAP_RIVALS.into();
        header.rival_chairs = 5;
        let plain = serde_json::to_string(&header).expect("serializes");
        assert!(!plain.contains("rival_rung") && !plain.contains("rival_pace"));
        assert!(rivals_line(&header).contains("yields on the game's rung, cities unpaced"));
        header.rival_rung = "-2".into();
        header.rival_pace = true;
        let back: Header =
            serde_json::from_str(&serde_json::to_string(&header).expect("serializes"))
                .expect("parses");
        assert_eq!((back.rival_rung.as_str(), back.rival_pace), ("-2", true));
        assert!(rivals_line(&back).contains("yields 2 rung(s) below the game's"));
        assert!(rivals_line(&back).contains("held to the live curve"));
        assert!(!rivals_line(&back).contains("live seat's own city curve"));
        let mut seat = back.clone();
        seat.seat_pace = true;
        let seat: Header = serde_json::from_str(&serde_json::to_string(&seat).expect("serializes"))
            .expect("parses");
        assert!(seat.seat_pace);
        assert!(rivals_line(&seat).contains("held to the live seat's own city curve"));
        let plain = serde_json::to_string(&back).expect("serializes");
        assert!(!plain.contains("rival_victory_pace"));
        let mut paced = back.clone();
        paced.rival_victory_pace = 150;
        let again: Header =
            serde_json::from_str(&serde_json::to_string(&paced).expect("serializes"))
                .expect("parses");
        assert_eq!(again.rival_victory_pace, 150);
        assert!(rivals_line(&again).contains("space projects at 150% of their cost"));
        let mut late = again.clone();
        late.rival_late_science = 85;
        assert!(rivals_line(&late).contains("85% of their Science from turn 100"));
        assert!(!rivals_line(&late).contains("yields a citizen"));
        late.rival_live_yields = true;
        assert!(rivals_line(&late).contains("the live AI's yields a citizen"));
        late.rival_space_floor = 58;
        assert!(rivals_line(&late).contains("space projects from 58 techs"));
    }

    /// The faithful header names its one kind in the banner and the report.
    #[test]
    fn a_faithful_header_reads_one_kind() {
        let mut header = screen_header(&["a"]);
        header.rivals = FAITHFUL_KIND.into();
        header.handicap = HANDICAP_RIVALS.into();
        header.rival_chairs = 5;
        assert!(rivals_line(&header).contains("deployment genome"));
        assert!(rivals_line(&header).contains("5 chairs"));
        let mut rows = vec![test_row(0, 0, "1", false), test_row(0, 1, "1", true)];
        for row in &mut rows {
            row.kind = "rival".into();
            row.rival_mix = FAITHFUL_KIND.into();
        }
        let report = rival_report(&header, &rows).expect("reports");
        assert_eq!(report.kinds, vec![(FAITHFUL_KIND.to_string(), 1, 1)]);
    }

    /// ⭐ Rival chairs: `N` consecutive chairs from the rotating rival index,
    /// chair 0 exactly where the one-chair mix put it, and each chair walks
    /// its own lane slot so five chairs of one firaxis-mix game are not five
    /// copies of one lane.
    #[test]
    fn rival_chairs_follow_the_rotating_index_and_walk_their_own_lanes() {
        for game in 0..12 {
            assert_eq!(rival_offset(6, game, 1, rival_index(6, game)), Some(0));
            let chairs: Vec<usize> = (0..6)
                .filter(|&index| rival_offset(6, game, 5, index).is_some())
                .collect();
            assert_eq!(chairs.len(), 5, "game {game}");
            assert!(rival_offset(6, game, 5, (game + 5) % 6).is_none());
        }
        // A duel seats one rival, and the measured seat takes both chairs in turn.
        for game in 0..4 {
            assert_eq!(rival_offset(2, game, 1, game % 2), Some(0));
            assert_eq!(rival_offset(2, game, 1, (game + 1) % 2), None);
        }
        assert_eq!(rival_offset(0, 3, 5, 0), None);
        assert_eq!(rival_lane_seed(7, 0), 7);
        // Over the batch every lane keeps its share, chairs included.
        let mut lanes: BTreeMap<&str, usize> = BTreeMap::new();
        let mut seed = 0;
        while lanes.values().sum::<usize>() < 72 * 5 {
            if rival_kind(seed) == "firaxis-mix" {
                for offset in 0..5 {
                    *lanes
                        .entry(firaxis_mix_target(rival_lane_seed(seed, offset)).as_str())
                        .or_default() += 1;
                }
            }
            seed += 1;
        }
        assert_eq!(lanes["diplomatic"], 32 * 5);
        assert_eq!(lanes["domination"], 5);
    }

    /// Live, one seat's votes move after the others are cast. A table of our
    /// own seats has no such seat, and one with rivals moves only ours.
    #[test]
    fn only_a_seat_facing_rival_chairs_moves_its_votes_after_theirs() {
        assert!(host_joiners(6, |_| false).is_empty());
        for game in 0..12 {
            let chair = |index: usize| rival_offset(6, game, 5, index).is_some();
            let ours: BTreeSet<usize> = (0..6).filter(|&index| !chair(index)).collect();
            assert_eq!(ours.len(), 1);
            assert_eq!(host_joiners(6, chair), ours, "game {game}");
        }
        assert_eq!(
            host_joiners(4, |index| index % 2 == 0),
            BTreeSet::from([1, 3])
        );
    }

    /// ⭐ `--handicap rivals` and `--rival-chairs` need the mix, the chairs
    /// leave at least one measured seat, and the header carries both.
    #[test]
    fn the_handicap_flags_need_the_mix_and_the_header_carries_them() {
        assert_eq!(rival_settings(None, None, false, 6), Ok((false, 1)));
        assert_eq!(rival_settings(Some("all"), None, true, 6), Ok((false, 1)));
        assert_eq!(
            rival_settings(Some("rivals"), Some(5), true, 6),
            Ok((true, 5))
        );
        assert!(rival_settings(Some("rivals"), None, false, 6).is_err());
        assert!(rival_settings(Some("nobody"), None, true, 6).is_err());
        assert!(rival_settings(None, Some(2), false, 6).is_err());
        assert!(rival_settings(None, Some(0), true, 6).is_err());
        assert!(rival_settings(None, Some(6), true, 6).is_err());
        assert_eq!(rival_settings(None, Some(5), true, 6), Ok((false, 5)));
        // The duel: one measured seat against one handicapped rival, no more.
        assert_eq!(rival_settings(Some("rivals"), None, true, 2), Ok((true, 1)));
        assert!(rival_settings(Some("rivals"), Some(2), true, 2).is_err());
        // The header: absent in a plain batch, written with the mix, and
        // read back; a file that disagrees is a different experiment.
        let mut header = screen_header(&["a"]);
        let text = serde_json::to_string(&header).expect("serializes");
        assert!(
            !text.contains("handicap") && !text.contains("rival_chairs"),
            "{text}"
        );
        header.rivals = "firaxis-mix".into();
        header.handicap = HANDICAP_RIVALS.into();
        header.rival_chairs = 5;
        let back: Header =
            serde_json::from_str(&serde_json::to_string(&header).expect("serializes"))
                .expect("parses");
        assert_eq!((back.handicap.as_str(), back.rival_chairs), ("rivals", 5));
        assert_eq!(shape_of(&back), "standard", "provenance, not a shape leg");
        assert!(rivals_line(&back).contains("5 chairs"));
        assert!(rivals_line(&back).contains("rivals only"));
        let report = rival_report(&back, &[]).expect("a mixed header reports");
        let json = report.json();
        assert_eq!(json["handicap"], "rivals");
        assert_eq!(json["rival_chairs"], 5);
        let plain = rival_report(&screen_header(&["a"]), &[]).is_none();
        assert!(plain);
        // A rival win is any chair's win: two chairs, one of them won.
        let mut rows = vec![test_row(0, 0, "1", false), test_row(0, 1, "1", true)];
        for row in &mut rows {
            row.kind = "rival".into();
            row.rival_mix = "legacy".into();
        }
        let report = rival_report(&back, &rows).expect("reports");
        assert_eq!(report.kinds[0], ("legacy".to_string(), 1, 1));
    }

    #[test]
    fn oldguard_rival_mode_and_graded_summary_report_live_benchmark_metrics() {
        assert_eq!(batch_rival_mode_mix(false, true), OLDGUARD_KIND);
        assert_eq!(batch_rival_mode_kind(false, true, 42), OLDGUARD_KIND);
        assert_eq!(
            rival_mode_games(false, true, 100, 12),
            BTreeMap::from([(OLDGUARD_KIND.to_string(), 12)])
        );
        let mut header = screen_header(&["a"]);
        header.rivals = OLDGUARD_KIND.into();
        header.handicap = HANDICAP_RIVALS.into();
        header.rival_chairs = 5;
        assert!(rivals_line(&header).contains("oldguard"));
        let mut win_row = test_row(1, 0, "1", true);
        win_row.score = 600;
        win_row.turn = 165;
        win_row.victory = "religious".into();
        win_row.cities_taken = Some(2);
        let mut rival_lose = test_row(1, 1, "0", false);
        rival_lose.kind = "rival".into();
        rival_lose.rival_mix = OLDGUARD_KIND.into();
        rival_lose.score = 1000;
        let mut loss_row = test_row(2, 0, "1", false);
        loss_row.score = 300;
        loss_row.turn = 185;
        loss_row.alive = true;
        loss_row.cities_taken = Some(0);
        let mut rival_win = test_row(2, 1, "0", true);
        rival_win.kind = "rival".into();
        rival_win.rival_mix = OLDGUARD_KIND.into();
        rival_win.score = 1000;
        rival_win.turn = 185;
        rival_win.victory = "science".into();
        let mut elim_row = test_row(3, 0, "1", false);
        elim_row.score = 150;
        elim_row.turn = 95;
        elim_row.alive = false;
        elim_row.cities_taken = Some(0);
        let mut rival_elim = test_row(3, 1, "0", true);
        rival_elim.kind = "rival".into();
        rival_elim.rival_mix = OLDGUARD_KIND.into();
        rival_elim.score = 1000;
        rival_elim.turn = 190;
        rival_elim.victory = "science".into();
        let rows = vec![
            win_row, rival_lose, loss_row, rival_win, elim_row, rival_elim,
        ];
        let report = rival_report(&header, &rows).expect("oldguard reports");
        assert_eq!(report.kinds, vec![(OLDGUARD_KIND.to_string(), 3, 2)]);
        let graded = report.graded.as_ref().expect("graded summary");
        assert_eq!(
            (graded.measured_seats, graded.wins, graded.eliminations),
            (3, 1, 1)
        );
        assert_eq!(graded.games_with_capture, 1);
        assert_eq!(graded.our_win_turn_median, Some(165));
        assert_eq!(graded.rival_science_turn_median, Some(185));
        assert!((graded.score_ratio_median.unwrap() - 0.30).abs() < 1e-9);
        assert_eq!(report.json()["graded"]["eliminations"], 1);
    }

    /// A rival's row is `kind: "rival"` and prices nothing; the measured rows
    /// say `measured`; the split reads a gene per rival kind.
    #[test]
    fn the_rival_seat_prices_no_gene_and_the_split_reads_per_kind() {
        let mut header = screen_header(&["pays-vs-legacy", "everywhere"]);
        header.rivals = "firaxis-mix".into();
        let probabilities = vec![0.5; 2];
        let mut rows = Vec::new();
        let games = 600;
        for game in 0..games {
            let seed = 900_000 + game as u64;
            let kind = rival_kind(seed);
            let at = rival_index(6, game);
            let genomes: Vec<Vec<bool>> = (0..6)
                .map(|seat| draw_genome(3, game, 6, seat, &probabilities, &[]))
                .collect();
            // `everywhere` wins whatever the rival; against the legacy anchor
            // a seat with `pays-vs-legacy` as well takes precedence.
            let measured = |wanted: &dyn Fn(&[bool]) -> bool| {
                genomes
                    .iter()
                    .enumerate()
                    .find(|(seat, bits)| *seat != at && wanted(bits))
                    .map(|(seat, _)| seat)
            };
            let winner = (kind == "legacy")
                .then(|| measured(&|bits| bits[0] && bits[1]))
                .flatten()
                .or_else(|| measured(&|bits| bits[1]))
                .unwrap_or(at);
            for (seat, bits) in genomes.iter().enumerate() {
                let mut row = test_row(game, seat, &genome_string(bits), seat == winner);
                row.seed = seed;
                if seat == at {
                    row.kind = "rival".into();
                    row.rival_mix = kind.into();
                    row.genome = String::new();
                } else {
                    row.rival_mix = "measured".into();
                }
                rows.push(row);
            }
        }
        let estimates = estimate(&header, &rows);
        assert_eq!(estimates.seats, games * 5, "the rival seat is not a seat");
        let report = rival_report(&header, &rows).expect("a mixed batch reports");
        assert_eq!(
            report
                .kinds
                .iter()
                .map(|(_, games, _)| *games)
                .collect::<Vec<_>>(),
            vec![200, 200, 200]
        );
        assert!(report
            .genes
            .iter()
            .any(|(tag, _, _, _)| tag == "everywhere"));
        let everywhere = report
            .genes
            .iter()
            .find(|(tag, _, _, _)| tag == "everywhere")
            .expect("past the bar");
        assert!(everywhere.3, "pays against every kind: {:?}", everywhere.2);
        assert_eq!(
            everywhere.2.iter().map(|(_, _, n)| *n).sum::<usize>(),
            games * 5
        );
        if let Some(legacy_only) = report
            .genes
            .iter()
            .find(|(tag, _, _, _)| tag == "pays-vs-legacy")
        {
            assert!(
                legacy_only.2[0].0 > legacy_only.2[1].0,
                "{:?}",
                legacy_only.2
            );
        }
        let json = report.json();
        assert_eq!(json["rivals"], "firaxis-mix");
        assert_eq!(json["kinds"].as_array().expect("array").len(), 3);
        // Round trip: the rival row keeps its kind and mix.
        let rival = rows
            .iter()
            .find(|row| row.kind == "rival")
            .expect("a rival row");
        let back: Row = serde_json::from_str(&serde_json::to_string(rival).expect("serializes"))
            .expect("parses");
        assert_eq!(
            (back.kind.as_str(), back.rival_mix.as_str()),
            ("rival", rival.rival_mix.as_str())
        );
        // No mix, no report; and the mix is not a shape leg.
        let plain = screen_header(&["a"]);
        assert!(rival_report(&plain, &[test_row(0, 0, "1", true)]).is_none());
        assert_eq!(shape_of(&header), "standard");
        print_rival_mix(&header, &rows);
    }

    /// ⭐ The drift meter reads the batch by GAME, maps the live ladder's own
    /// `victory_type`s, and keeps the loss census beside them.
    #[test]
    fn the_drift_meter_reads_the_batch_beside_the_live_census() {
        let mut rows = Vec::new();
        for game in 0..10 {
            for seat in 0..3 {
                let mut row = test_row(game, seat, "1", seat == 0);
                row.victory = match game % 4 {
                    0 | 1 => "score".into(),
                    2 => "religious".into(),
                    _ => "culture".into(),
                };
                rows.push(row);
            }
        }
        let dir = std::env::temp_dir().join(format!("civvis-drift-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let ladder = dir.join("ladder.json");
        std::fs::write(
            &ladder,
            r#"{"attempts":[{"victory_type":"VICTORY_SCORE"},{"victory_type":"VICTORY_DIPLOMATIC"},
                {"victory_type":"VICTORY_DIPLOMATIC"},{"victory_type":"VICTORY_DEFAULT"},{"won":false}]}"#,
        )
        .expect("write");
        let meter = drift_meter_with(&rows, ladder.to_str().expect("path")).expect("games");
        assert_eq!(meter.games, 10, "by game, not by seat");
        assert_eq!(
            meter.batch,
            BTreeMap::from([("score", 6), ("religious", 2), ("culture", 2)])
        );
        assert_eq!(
            meter.ladder,
            Some(BTreeMap::from([("score", 1), ("diplomatic", 2)])),
            "VICTORY_DEFAULT and an unfinished attempt are not endings"
        );
        let json = meter.json();
        assert!((json["batch"]["score"].as_f64().expect("share") - 0.6).abs() < 1e-9);
        assert_eq!(json["live_ladder"]["games"], 3);
        assert_eq!(json["live_loss_census"]["games"], 72);
        assert_eq!(json["live_loss_census"]["source"], LIVE_LOSS_CENSUS_SOURCE);
        let _ = std::fs::remove_dir_all(&dir);
        // Unreadable ladder: the column is omitted, the meter still reads.
        let without = drift_meter_with(&rows, "/nonexistent/ladder.json").expect("games");
        assert!(without.ladder.is_none());
        assert!(drift_meter_with(&[], "/nonexistent").is_none());
        print_drift_meter(&rows);
        // The real ledger's record, when this test runs in a checkout, maps.
        if let Some(live) = live_ladder_endings(LIVE_LADDER_JSON) {
            assert!(live.values().sum::<usize>() > 0);
        }
        assert_eq!(live_ending("VICTORY_TECHNOLOGY"), Some("science"));
        assert_eq!(live_ending("VICTORY_CONQUEST"), Some("domination"));
        assert_eq!(live_ending("VICTORY_DEFAULT"), None);
    }

    /// The pinned positions rotate with the game index, because seat position
    /// is not neutral on this board: a fixed pin would hand every measured
    /// gene the leftovers of one particular chair for the whole batch.
    #[test]
    fn the_field_rotates_so_no_seat_is_always_pinned() {
        let field = [VictoryTarget::Diplomacy, VictoryTarget::Culture];
        let mut pinned_count = [0usize; 6];
        let mut measured_count = [0usize; 6];
        for game in 0..60 {
            let pinned = pinned_seats(6, game, &field);
            assert_eq!(pinned.iter().filter(|seat| seat.is_some()).count(), 2);
            assert_eq!(
                pinned.iter().filter(|seat| seat.is_none()).count(),
                4,
                "four drawn seats are measured"
            );
            for (seat, target) in pinned.iter().enumerate() {
                match target {
                    Some(_) => pinned_count[seat] += 1,
                    None => measured_count[seat] += 1,
                }
            }
        }
        assert!(
            pinned_count.iter().all(|&count| count == 20),
            "every seat is pinned equally often: {pinned_count:?}"
        );
        assert!(measured_count.iter().all(|&count| count == 40));
        // The lanes keep their identity: seat `game` is always the first lane.
        assert_eq!(
            pinned_seats(6, 7, &field)[1],
            Some(VictoryTarget::Diplomacy)
        );
        assert_eq!(pinned_seats(6, 7, &field)[2], Some(VictoryTarget::Culture));
    }

    /// A fieldless batch pins nobody, which is what keeps the standard screen
    /// byte-for-byte the game it always played.
    #[test]
    fn no_field_pins_no_seat() {
        assert_eq!(pinned_seats(6, 3, &[]), vec![None; 6]);
    }

    /// A field seat is pinned to its lane; a drawn seat is ADAPTIVE, whatever
    /// genome it drew. That separation is the mode: the pursuit belongs to the
    /// field and never leaks into the seats being measured.
    #[test]
    fn only_the_field_carries_a_pinned_lane() {
        for target in VictoryTarget::ALL {
            assert_eq!(field_seat(target, &[]).victory_target(), Some(target));
        }
        let genes = gene_table();
        for bits in [vec![false; genes.len()], vec![true; genes.len()]] {
            assert_eq!(
                seat_with_genome(&genes, &bits).victory_target(),
                None,
                "a drawn seat plays the adaptive victory planner, on any genome"
            );
        }
    }

    /// ⭐ A PURSUER PLAYS ITS LANE'S GENES; A MEASURED SEAT NEVER DOES. The
    /// seven `lane-*`/`competition-victory-points` opt-ins are the deciders
    /// that read the raced lane and they all ship off, so a field seated with
    /// the deployment genome alone races with its lane behaviour switched off —
    /// and the seven that read it are kept behind a flag because seating them
    /// measured WORSE — see `CONTESTED_FIELD_GENES`.
    #[test]
    fn the_field_genes_are_real_genes_and_reach_only_the_field() {
        let tags: Vec<&str> = civvis::ai::screenable_genes()
            .into_iter()
            .map(|gene| gene.tag)
            .collect();
        for tag in CONTESTED_FIELD_GENES {
            assert!(tags.contains(tag), "{tag} is not a registered gene");
        }
        let lane_genes: Vec<String> = CONTESTED_FIELD_GENES
            .iter()
            .map(|tag| (*tag).to_string())
            .collect();
        // The pursuit survives the extra genes, and the bare form is still
        // reachable for the comparison the constant's doc records.
        assert_eq!(
            field_seat(VictoryTarget::Diplomacy, &lane_genes).victory_target(),
            Some(VictoryTarget::Diplomacy)
        );
        assert_eq!(
            field_seat(VictoryTarget::Culture, &[]).victory_target(),
            Some(VictoryTarget::Culture)
        );
    }

    /// The denial axis reads the outcome the win column cannot see: losing the
    /// game to somebody else's victory of a named kind.
    #[test]
    fn denial_reads_a_loss_to_a_named_rival_victory() {
        let mut row = test_row(0, 0, "1", false);
        row.victory = "diplomatic".into();
        assert!(lost_to(&row, "diplomatic"));
        assert!(!lost_to(&row, "culture"));
        row.win = true;
        assert!(
            !lost_to(&row, "diplomatic"),
            "winning the diplomatic victory is not losing to one"
        );
        let unfinished = test_row(0, 0, "1", false);
        assert!(!lost_to(&unfinished, "diplomatic"), "no ending, no denial");
    }

    /// The board a batch played is printed beside the binary it played with,
    /// and a fieldless line says so rather than saying nothing.
    #[test]
    fn the_field_line_names_the_board() {
        let mut header = test_header(&["a"]);
        header.players = 6;
        assert!(field_line(&header).contains("none"));
        header.contested_field = "diplomatic,culture".into();
        header.native_competitions = true;
        let line = field_line(&header);
        assert!(line.contains("CONTESTED"), "{line}");
        assert!(line.contains("diplomatic + culture"), "{line}");
        assert!(line.contains("4 drawn seats"), "{line}");
        header.native_competitions = false;
        assert!(
            field_line(&header).contains("OFF"),
            "a contested field with no route to 20 points says so"
        );
    }

    /// A tag `<base>-<n>` whose base is a gene is that gene's version `n`;
    /// anything else is just a name.
    #[test]
    fn tags_form_families_only_when_the_base_is_a_gene() {
        let tags: Vec<String> = [
            "war-economy",
            "war-economy-2",
            "war-economy-3",
            "one-launch-pad",
            "search-cadence-20",
            "war-economy-1",
        ]
        .iter()
        .map(|t| t.to_string())
        .collect();
        let families = families_of(&tags);
        assert_eq!(families, vec![vec![0, 1, 2]], "{families:?}");
        assert!(families_of(&["a".to_string(), "b-2".to_string()]).is_empty());
    }

    /// A family is one level per seat: off, or exactly one version. Over many
    /// seats the family is on as often as its probability says and each
    /// version takes an equal share of it.
    #[test]
    fn a_family_is_drawn_one_version_at_a_time() {
        // genes: g0 plain, g1 = base, g2 = base-2, g3 = base-3; family p = 0.75
        let probabilities = [0.5, 0.25, 0.25, 0.25];
        let families = vec![vec![1, 2, 3]];
        let seats = 6000;
        let mut on = [0usize; 4];
        let mut family_on = 0usize;
        for index in 0..seats {
            let genome = draw_genome(5, index / 6, 6, index % 6, &probabilities, &families);
            let versions_on = genome[1..].iter().filter(|&&b| b).count();
            assert!(
                versions_on <= 1,
                "seat {index} played two versions: {genome:?}"
            );
            family_on += versions_on;
            for (i, &bit) in genome.iter().enumerate() {
                on[i] += usize::from(bit);
            }
        }
        let rate = |count: usize| count as f64 / seats as f64;
        assert!(
            (rate(family_on) - 0.75).abs() < 0.03,
            "family on {}",
            rate(family_on)
        );
        for (i, &count) in on.iter().enumerate().skip(1) {
            assert!(
                (rate(count) - 0.25).abs() < 0.03,
                "version {i} on {}",
                rate(count)
            );
        }
        assert!((rate(on[0]) - 0.5).abs() < 0.03);
        // Reproducible from the seed.
        assert_eq!(
            draw_genome(5, 7, 6, 2, &probabilities, &families),
            draw_genome(5, 7, 6, 2, &probabilities, &families)
        );
    }

    /// The best version plays most: with marginals 0.30 / 0.45 the family is
    /// on three quarters of the time and version 2 takes 60% of that.
    #[test]
    fn the_best_version_is_drawn_sixty_percent_of_the_time() {
        let probabilities = [0.5, 0.30, 0.45];
        let families = vec![vec![1, 2]];
        let seats = 6000;
        let mut on = [0usize; 3];
        for index in 0..seats {
            let genome = draw_genome(9, index / 6, 6, index % 6, &probabilities, &families);
            assert!(
                !(genome[1] && genome[2]),
                "seat {index} played two versions"
            );
            for (i, &bit) in genome.iter().enumerate() {
                on[i] += usize::from(bit);
            }
        }
        let rate = |count: usize| count as f64 / seats as f64;
        assert!(
            (rate(on[1]) - 0.30).abs() < 0.03,
            "version 1 on {}",
            rate(on[1])
        );
        assert!(
            (rate(on[2]) - 0.45).abs() < 0.03,
            "version 2 on {}",
            rate(on[2])
        );
        assert!((rate(on[1] + on[2]) - 0.75).abs() < 0.03);
    }

    /// ⭐ The tournament draw starts from the default genome: a default-on
    /// gene turns off one time in four, a default-off gene turns on one time
    /// in four, and a gene that is on plays its top version 60% of the time,
    /// the rest sharing the other 40% evenly. One version takes everything.
    #[test]
    fn the_draw_starts_from_the_default_genome() {
        assert_eq!(P_DEFAULT_ON, 0.75);
        assert_eq!(P_ON, 0.25);
        assert_eq!(BEST_VERSION_SHARE, 0.6);
        let close = |p: &[f64], want: &[f64]| {
            assert!(
                p.len() == want.len() && p.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12),
                "{p:?} != {want:?}"
            );
        };
        close(&version_shares(&[4], Some(4)), &[1.0]);
        close(&version_shares(&[4], None), &[1.0]);
        close(&version_shares(&[4, 5], Some(5)), &[0.4, 0.6]);
        close(&version_shares(&[4, 5, 6], Some(4)), &[0.6, 0.2, 0.2]);
        close(
            &version_shares(&[4, 5, 6, 7], Some(6)),
            &[0.4 / 3.0, 0.4 / 3.0, 0.6, 0.4 / 3.0],
        );
        close(&version_shares(&[4, 5, 6], None), &[1.0 / 3.0; 3]);
        // Over the real gene table at the defaults: every screened gene sits at
        // exactly one of the two levels, or is a family member whose family
        // sums to one of them.
        let genes = gene_table();
        let tags: Vec<String> = genes.iter().map(|gene| gene.tag.to_string()).collect();
        let families = families_of(&tags);
        let screened = vec![true; genes.len()];
        let p = on_probabilities(&genes, &screened, P_ON, P_DEFAULT_ON, &families);
        let mut in_family = vec![false; genes.len()];
        for family in &families {
            let family_p: f64 = family.iter().map(|&i| p[i]).sum();
            let ships = family.iter().any(|&i| genes[i].default_on);
            let want = if ships { P_DEFAULT_ON } else { P_ON };
            assert!(
                (family_p - want).abs() < 1e-9,
                "{}: family on at {family_p}, want {want}",
                genes[family[0]].tag
            );
            for &i in family {
                in_family[i] = true;
            }
        }
        for (i, gene) in genes.iter().enumerate() {
            if in_family[i] {
                continue;
            }
            let want = if gene.default_on { P_DEFAULT_ON } else { P_ON };
            assert_eq!(p[i], want, "{}", gene.tag);
        }
    }

    /// ⭐ A family holds at most three versions (operator, 2026-08-25): the
    /// registry is checked, and the fourth waits for the third-best to leave.
    #[test]
    fn no_family_exceeds_three_versions() {
        assert_eq!(MAX_VERSIONS, 3);
        let genes = gene_table();
        let tags: Vec<String> = genes.iter().map(|gene| gene.tag.to_string()).collect();
        for family in families_of(&tags) {
            assert!(
                family.len() <= MAX_VERSIONS,
                "{} has {} versions; at most {MAX_VERSIONS} — drop the third-best by tracked \
                 wins first (`python3 tools/genes.py versions --add {}`)",
                tags[family[0]],
                family.len(),
                tags[family[0]]
            );
        }
        let four: Vec<String> = ["g", "g-2", "g-3", "g-4"]
            .iter()
            .map(|t| t.to_string())
            .collect();
        assert_eq!(families_of(&four), vec![vec![0, 1, 2, 3]]);
        assert!(
            families_of(&four)[0].len() > MAX_VERSIONS,
            "the cap is a rule, not a parser"
        );
    }

    /// The family's marginals: the family probability shared among the
    /// screened versions, 60% to the best version and the rest split evenly;
    /// a version held on forces its siblings off.
    #[test]
    fn family_marginals_share_the_family_probability() {
        let synthetic = |tag: &'static str, default_on: bool, tracked_wins: Option<f64>| Gene {
            field: tag,
            tag,
            after_setup_on: false,
            stock_on: false,
            default_on,
            tracked_wins,
            restore_order: None,
            flip: |_| {},
        };
        let close = |p: &[f64], want: &[f64]| {
            assert!(
                p.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12),
                "{p:?} != {want:?}"
            );
        };
        // An unmeasured family shares equally.
        let genes = vec![
            synthetic("g", false, None),
            synthetic("g-2", false, None),
            synthetic("g-3", false, None),
        ];
        let families = vec![vec![0, 1, 2]];
        let p = on_probabilities(&genes, &[true, true, true], 0.5, 0.75, &families);
        close(&p, &[0.5 / 3.0, 0.5 / 3.0, 0.5 / 3.0]);
        // The best version by tracked wins takes 60% even when the ledger
        // still ships its sibling (a pin the next `genes.py write` moves to
        // the head); the family is on at p_default_on because a version
        // ships.
        let genes = vec![
            synthetic("g", true, Some(0.4)),
            synthetic("g-2", false, Some(0.9)),
        ];
        let families = vec![vec![0, 1]];
        let p = on_probabilities(&genes, &[true, true], 0.5, 0.75, &families);
        close(&p, &[0.30, 0.45]);
        // With no version priced, the shipping version is the best.
        let genes = vec![synthetic("g", true, None), synthetic("g-2", false, None)];
        let p = on_probabilities(&genes, &[true, true], 0.5, 0.75, &families);
        close(&p, &[0.45, 0.30]);
        assert_eq!(best_version(&genes, &[0, 1]), Some(0));
        let genes = vec![synthetic("g", false, None), synthetic("g-2", false, None)];
        assert_eq!(best_version(&genes, &[0, 1]), None);
        // With nothing shipping, tracked wins decide, ties to the higher
        // version; the other two split the remaining 40% evenly.
        let genes = vec![
            synthetic("g", false, Some(0.4)),
            synthetic("g-2", false, Some(0.9)),
            synthetic("g-3", false, Some(0.9)),
        ];
        let p = on_probabilities(&genes, &[true, true, true], 0.5, 0.75, &[vec![0, 1, 2]]);
        close(&p, &[0.1, 0.1, 0.3]);
        // Hold a version at its default: on → its siblings are forced off;
        // off → it takes no share and the rest of the family carries on.
        let genes = vec![
            synthetic("g", true, Some(0.4)),
            synthetic("g-2", false, Some(0.9)),
        ];
        let held = on_probabilities(&genes, &[false, true], 0.5, 0.75, &[vec![0, 1]]);
        assert_eq!(held, vec![1.0, 0.0]);
        let held = on_probabilities(&genes, &[true, false], 0.5, 0.75, &[vec![0, 1]]);
        assert_eq!(held, vec![0.75, 0.0]);
    }

    /// A planted improvement reads as one: version 2 beats off and beats
    /// version 1; version 1 beats off; the cells carry the seats.
    #[test]
    fn family_contrasts_read_a_planted_improvement() {
        let names = ["g", "g-2"];
        let header = {
            let mut h = test_header(&names);
            h.families = vec![vec!["g".into(), "g-2".into()]];
            h.prior = vec![0.375, 0.375];
            h
        };
        let families = vec![vec![0, 1]];
        let mut rows = Vec::new();
        for game in 0..1500 {
            for seat in 0..3 {
                let bits = draw_genome(3, game, 3, seat, &[0.375, 0.375], &families);
                // off wins 20%, v1 30%, v2 50%, decided by a hash of the seat.
                let roll = ((game * 7 + seat * 13) % 10) as f64 / 10.0;
                let threshold = if bits[1] {
                    0.5
                } else if bits[0] {
                    0.3
                } else {
                    0.2
                };
                let win = roll < threshold;
                let mut row = test_row(game, seat, &genome_string(&bits), win);
                row.score_share = threshold;
                rows.push(row);
            }
        }
        assert_eq!(header.families(), vec![vec![0, 1]]);
        let families = estimate_families(&header, &rows);
        assert_eq!(families.len(), 1);
        let family = &families[0];
        assert_eq!(family.base, "g");
        assert_eq!(
            family
                .cells
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>(),
            ["off", "g", "g-2"]
        );
        assert_eq!(family.cells.iter().map(|c| c.seats).sum::<usize>(), 4500);
        let by = |a: &str, b: &str| {
            family
                .contrasts
                .iter()
                .find(|c| c.a == a && c.b == b)
                .unwrap_or_else(|| panic!("contrast {b} − {a}"))
        };
        let v1 = by("off", "g");
        let v2 = by("off", "g-2");
        let step = by("g", "g-2");
        assert!(
            (v1.win_delta - 0.10).abs() < 0.05,
            "v1 − off {}",
            v1.win_delta
        );
        assert!(
            (v2.win_delta - 0.30).abs() < 0.05,
            "v2 − off {}",
            v2.win_delta
        );
        assert!(
            (step.win_delta - 0.20).abs() < 0.05,
            "v2 − v1 {}",
            step.win_delta
        );
        assert!(step.win_z() > 4.0, "z {}", step.win_z());
        // The share axis was planted noise-free, so it is exact.
        assert!((step.share_delta - 0.20).abs() < 1e-9);
    }

    // ─── provenance: the binary a screen was played by ────────────────────

    /// Every double-quoted string in `text`, with `//` and `/* */` comments
    /// removed first so a tag named inside a comment cannot join the table.
    ///
    /// ⚠ THIS IS `tools/genes.py::_quoted` IN THE OTHER LANGUAGE, and
    /// the rule is deliberately the simplest one that both can state without
    /// argument: strip comments, take the quoted strings in order.
    fn quoted(text: &str) -> Vec<String> {
        let mut stripped = String::with_capacity(text.len());
        let mut rest = text;
        loop {
            let line = rest.find("//");
            let block = rest.find("/*");
            match (line, block) {
                (None, None) => {
                    stripped.push_str(rest);
                    break;
                }
                (Some(at), None) => {
                    stripped.push_str(&rest[..at]);
                    rest = rest[at..].find('\n').map_or("", |end| &rest[at + end..]);
                }
                (None, Some(at)) => {
                    stripped.push_str(&rest[..at]);
                    rest = rest[at..]
                        .find("*/")
                        .map_or("", |end| &rest[at + end + 2..]);
                }
                (Some(a), Some(b)) if a < b => {
                    stripped.push_str(&rest[..a]);
                    rest = rest[a..].find('\n').map_or("", |end| &rest[a + end..]);
                }
                (Some(_), Some(b)) => {
                    stripped.push_str(&rest[..b]);
                    rest = rest[b..].find("*/").map_or("", |end| &rest[b + end + 2..]);
                }
            }
        }
        stripped
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    }

    /// The body of `pub const <name>: … = &[ … ];`, brackets balanced.
    fn table_body<'a>(text: &'a str, name: &str) -> &'a str {
        let start = text
            .find(&format!("pub const {name}"))
            .unwrap_or_else(|| panic!("{name} is not declared"));
        let open = text[start..].find("= &[").expect("a slice literal") + start + 4;
        let mut depth = 1usize;
        for (offset, byte) in text[open..].bytes().enumerate() {
            match byte {
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return &text[open..open + offset];
                    }
                }
                _ => {}
            }
        }
        panic!("{name} is not closed");
    }

    /// The gene tags a reader gets from the registry's text alone, in the
    /// order `gene_table()` builds them: every `Gene { tag: "…", field: "…",
    /// kind: Kind::… }` row of `GENES` whose kind is screenable — anything but
    /// a plain `Kind::HostOnly` — in order. `tools/genes.py` implements
    /// the same reading (and the older three-table one for older commits).
    fn tags_from_source_tables(root: &std::path::Path) -> Vec<String> {
        let registry = std::fs::read_to_string(root.join("src/ai/advanced/genes.rs"))
            .expect("src/ai/advanced/genes.rs");
        let body = table_body(&registry, "GENES");
        let mut tags = Vec::new();
        for row in body.split("Gene {").skip(1) {
            let strings = quoted(row);
            let tag = strings.first().expect("a row names its tag").clone();
            let kind = row
                .split("kind:")
                .nth(1)
                .and_then(|rest| rest.split(',').next())
                .map(str::trim)
                .expect("a row names its kind");
            if kind != "Kind::HostOnly" {
                tags.push(tag);
            }
        }
        tags
    }

    /// ⭐ THE GUARD'S FOUNDATION. `tools/genes.py` recomputes a screen's
    /// gene-set fingerprint from these two files at the commit the screen
    /// claims, by exactly this rule, and refuses the screen when the answer
    /// differs. If the text rule and the compiled table ever disagreed, that
    /// guard would refuse every honest screen instead of the dishonest one —
    /// so the rule is pinned here, against the table the binary actually
    /// varies, in the same change that adds the guard.
    #[test]
    fn the_gene_table_is_exactly_what_the_ledger_re_derives_from_the_tables() {
        let compiled: Vec<String> = gene_table()
            .iter()
            .map(|gene| gene.tag.to_string())
            .collect();
        let parsed = tags_from_source_tables(std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
        assert_eq!(
            parsed, compiled,
            "the source tables and the compiled gene table disagree; \
             tools/genes.py reads the registry"
        );
        assert!(compiled.len() > 50, "the tables scrape found too few genes");
    }

    /// The fingerprint is the tags, newline-terminated, hashed — the exact
    /// string `tools/genes.py::gene_set_fingerprint` builds. Pinned on a
    /// literal so a change to either side is a failure and not a surprise.
    #[test]
    fn the_gene_set_fingerprint_is_the_tags_newline_terminated() {
        let genes = gene_table();
        let expected = sha256_hex(
            genes
                .iter()
                .map(|gene| format!("{}\n", gene.tag))
                .collect::<String>()
                .as_bytes(),
        );
        assert_eq!(gene_set_fingerprint(&genes), expected);
        // Two tags, so the constant below can be checked by hand against any
        // sha256 tool: printf 'a\nb\n' | shasum -a 256
        let two = [
            Gene {
                field: "a",
                tag: "a",
                after_setup_on: false,
                stock_on: false,
                default_on: false,
                tracked_wins: None,
                restore_order: None,
                flip: |_| {},
            },
            Gene {
                field: "b",
                tag: "b",
                after_setup_on: false,
                stock_on: false,
                default_on: false,
                tracked_wins: None,
                restore_order: None,
                flip: |_| {},
            },
        ];
        assert_eq!(
            gene_set_fingerprint(&two),
            "911169ddaaf146aff539f58c26c489af3b892dff0fe283c1c264c65ae5aa59a2"
        );
    }

    /// FIPS 180-4's own vectors, plus the length-block boundary a hand-written
    /// implementation gets wrong.
    #[test]
    fn sha256_matches_the_published_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 55, 56 and 64 bytes: either side of the padding boundary and exactly
        // one block, where an off-by-one loses or doubles a chunk.
        assert_eq!(
            sha256_hex(&[b'a'; 55]),
            "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318"
        );
        assert_eq!(
            sha256_hex(&[b'a'; 56]),
            "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"
        );
        assert_eq!(
            sha256_hex(&[b'a'; 64]),
            "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb"
        );
    }

    /// The promoted-executable fallback reads the same names `server.rs` does.
    #[test]
    fn a_promoted_binary_names_its_own_revision() {
        let sha = "d23f92d944cd889aa4c9dfe58c37aceb8e55eabd";
        assert_eq!(
            promoted_binary_commit(&format!("civvis-{sha}")).as_deref(),
            Some(sha)
        );
        assert_eq!(promoted_binary_commit("gene_screen"), None);
        assert_eq!(promoted_binary_commit("civvis-not-a-sha"), None);
        assert_eq!(
            promoted_binary_commit(&format!("civvis-{}", &sha[..39])),
            None
        );
    }

    /// The operator learns before the batch, not after it.
    #[test]
    fn the_build_line_calls_out_an_unstamped_or_dirty_build() {
        let mut header = test_header(&["a", "b"]);
        header.build = Build {
            commit: "d23f92d944cd889aa4c9dfe58c37aceb8e55eabd".into(),
            commit_source: "env".into(),
            dirty: false,
            genes_sha256: "0".repeat(64),
            binary_sha256: "1".repeat(64),
        };
        let clean = build_line(&header);
        assert!(clean.contains("d23f92d944cd"), "{clean}");
        assert!(clean.contains("2 genes"), "{clean}");
        assert!(!clean.contains("⚠"), "{clean}");

        header.build.dirty = true;
        assert!(build_line(&header).contains("DIRTY TREE"));

        header.build.commit = String::new();
        header.build.commit_source = "unstamped-tree-moved".into();
        let unstamped = build_line(&header);
        assert!(unstamped.contains("UNSTAMPED"), "{unstamped}");
        assert!(unstamped.contains("unstamped-tree-moved"), "{unstamped}");

        header.build = Build::default();
        assert!(build_line(&header).contains("pre-fingerprint"));
    }

    /// A header written before 2026-08-23 still parses, and reads as
    /// unstamped rather than as a build that could not be identified.
    #[test]
    fn a_pre_fingerprint_header_still_reads() {
        let legacy = r#"{"kind":"header","genes":["a"],"screened":["a"],"players":6,
            "width":60,"height":38,"turns":250,"city_states":6,"speed":"online",
            "map":"pangaea","baseline":"best","field":"advanced","start_seed":1}"#;
        let header: Header = serde_json::from_str(legacy).expect("legacy header parses");
        assert_eq!(header.build, Build::default());
        assert_eq!(header.batch, Batch::default());
        assert!(header.build.genes_sha256.is_empty());
        assert_eq!(header.batch.target_comparisons, 0);
    }

    /// ⚠ A TRUNCATED RUN MUST NOT READ AS A COMPLETED ONE. P10 stopped at
    /// 5,858 of a planned 10,000 games and its artefact said nothing about it.
    #[test]
    fn a_partial_run_says_partial_and_a_complete_one_says_complete() {
        let mut header = test_header(&["a"]);
        header.batch = Batch {
            target_games: 10_000,
            target_seats: 60_000,
            target_pairs: 0,
            target_comparisons: 0,
            seed_first: 100_000_000,
            seed_last: 100_009_999,
        };
        let partial = completeness_line(&header, 17_574);
        assert!(partial.contains("PARTIAL SCREEN"), "{partial}");
        assert!(partial.contains("17574 of 60000"), "{partial}");
        assert!(partial.contains("29.3%"), "{partial}");
        assert!(partial.contains("100000000..100009999"), "{partial}");

        let done = completeness_line(&header, 60_000);
        assert!(done.contains("screen complete"), "{done}");
        assert!(!done.contains("PARTIAL"), "{done}");

        // A file written before pre-registration says so rather than guessing.
        header.batch = Batch::default();
        let unknown = completeness_line(&header, 17_574);
        assert!(unknown.contains("not pre-registered"), "{unknown}");
        assert!(!unknown.contains("complete"), "{unknown}");
    }

    /// Segments of one screen sum; the same segment written twice counts once.
    #[test]
    fn merged_targets_sum_segments_and_count_a_rewritten_header_once() {
        let segment = |first: u64, games: usize| Batch {
            target_games: games,
            target_seats: games * 6,
            target_pairs: 0,
            target_comparisons: 0,
            seed_first: first,
            seed_last: first + games as u64 - 1,
        };
        let mut targets = BTreeMap::new();
        for batch in [
            segment(1_000, 400),
            segment(2_000, 600),
            // the first segment's header, written again on a restart
            segment(1_000, 400),
        ] {
            targets.insert(batch.seed_first, batch);
        }
        let merged = merged_target(&targets);
        assert_eq!(merged.target_games, 1_000);
        assert_eq!(merged.target_seats, 6_000);
        assert_eq!((merged.seed_first, merged.seed_last), (1_000, 2_599));
        assert_eq!(merged_target(&BTreeMap::new()), Batch::default());
    }

    /// The seed window the finished games actually cover, which is the half of
    /// "actual against intended" the rows know.
    /// ⚠⚠ THE BLOCK THAT PRINTED `HURTS **` FOR A GENE THAT COULD NOT FIRE.
    ///
    /// See [`Seats::empty_arm_floor`]. Both shapes are held here, because the
    /// fix is only correct if it separates them: an empty arm with a handful
    /// of events must lose its precision, and an empty arm under an
    /// overwhelming effect must keep it.
    #[test]
    fn an_empty_arm_loses_its_precision_unless_the_effect_is_overwhelming() {
        let header = test_header(&["alpha"]);

        // The artifact: twelve games, six seats, one winner each, and no
        // winner ever drew the gene. The difference is real; the confidence
        // is not.
        let mut rows = Vec::new();
        for game in 0..12 {
            for seat in 0..6 {
                rows.push(test_row(
                    game,
                    seat,
                    if seat < 2 { "1" } else { "0" },
                    seat == 5,
                ));
            }
        }
        let seats = Seats::of(&header, &rows);
        let (delta, se) = seats.contrast(0, &seats.wins);
        assert!(delta < -0.1, "the difference is reported ({delta})");
        assert!(
            (delta / se).abs() < 2.0,
            "but it must not read significant (z {})",
            delta / se
        );

        // The real thing: the same empty arm, but the gene wins every game it
        // is drawn into. That effect is overwhelming and keeps its error.
        let mut planted = Vec::new();
        for game in 0..12 {
            for seat in 0..6 {
                planted.push(test_row(
                    game,
                    seat,
                    if seat < 2 { "1" } else { "0" },
                    seat == 0,
                ));
            }
        }
        let seats = Seats::of(&header, &planted);
        let (delta, se) = seats.contrast(0, &seats.wins);
        assert!(delta > 0.1, "the planted effect is reported ({delta})");
        assert!(
            (delta / se).abs() > 2.0,
            "and it must still read significant (z {})",
            delta / se
        );
    }

    /// ⚠⚠ A POINT ESTIMATE MUST NOT TRAVEL WITHOUT THE POWER THAT PRODUCED IT.
    ///
    /// `resolving_power` is the figure the `resolution:` line prints, and the
    /// two must be the same arithmetic or an artifact and its terminal output
    /// disagree about whether a reading means anything. See `POWER_FACTOR`.
    #[test]
    fn a_reading_carries_the_smallest_delta_its_run_could_resolve() {
        // A twelve-game single-gene probe's standard error, in proportion
        // units: the `+2.7 pp [-17.3, +22.7]` row this was taken from.
        let probe_se = 0.102;
        assert!(
            (resolving_power(probe_se).expect("finite") - 28.6).abs() < 0.1,
            "a twelve-game probe resolves about ±28.6 pp, not {:?}",
            resolving_power(probe_se)
        );
        // Which is the whole point: that run's own +2.7 pp reading is inside
        // its own noise, and so was every probe reading in this series.
        assert!(2.7 < resolving_power(probe_se).expect("finite"));
        assert!(22.2 < resolving_power(probe_se).expect("finite"));

        // A ninety-game nine-gene screen resolves about ±10.3 pp.
        let screen_se = 0.0368;
        assert!(
            (resolving_power(screen_se).expect("finite") - 10.3).abs() < 0.1,
            "{:?}",
            resolving_power(screen_se)
        );

        // An infinite error -- the empty-arm case #2452 widened -- has no
        // resolving power to report, and says so rather than inventing one.
        assert_eq!(resolving_power(f64::INFINITY), None);

        // The median is what the run-level figure reports, so a single
        // un-resolvable row cannot drag the whole run's number to infinity.
        let se = |win: f64| GeneEstimate {
            unit_ledger: Vec::new(),
            edge_ledger: Vec::new(),
            techs_150: None,
            techs_end: None,
            science_end: None,
            techs_boosted_share: None,
            civics_inspired_share: None,
            tag: "t".into(),
            n_on: 1,
            n_off: 1,
            win_on: 0.0,
            win_off: 0.0,
            win_delta: 0.0,
            win_se: win,
            share_delta: 0.0,
            share_se: win,
            adjusted: None,
            done_delta: 0.0,
            done_se: 0.0,
            forgotten_delta: 0.0,
            forgotten_se: 0.0,
        };
        let genes = vec![se(0.05), se(0.10), se(f64::INFINITY)];
        assert!(
            (median_win_se(&genes) - 0.10).abs() < 1e-9,
            "{}",
            median_win_se(&genes)
        );
    }

    #[test]
    fn the_played_seed_window_is_read_from_the_game_rows() {
        let mut rows = vec![
            test_row(0, 0, "1", true),
            test_row(0, 1, "0", false),
            test_row(7, 0, "1", true),
        ];
        rows[0].seed = 141_000_000;
        rows[1].seed = 141_000_000;
        rows[2].seed = 141_000_006;
        let mut anchor = test_row(9, 0, "1", true);
        anchor.kind = "anchor".into();
        anchor.seed = 999;
        rows.push(anchor);
        assert_eq!(
            played_seed_window(&rows),
            Some((141_000_000, 141_000_006)),
            "legacy anchors are not screened games and do not widen the window"
        );
        assert_eq!(played_seed_window(&[]), None);
    }

    /// ⭐ The unit ledger and the last-order map are absent on a row written
    /// before them — a reader can tell "not recorded" from "lost none" — and
    /// round-trip on a row that carries them.
    #[test]
    fn the_unit_ledger_is_absent_on_an_old_row_and_round_trips_on_a_new_one() {
        let legacy = r#"{"kind":"game","game":0,"seed":7,"seat":1,"genome":"10","win":false,
            "winner":0,"victory":"score","turn":250,"score":900,"score_share":0.3,"rank":2,
            "cities":8,"alive":true,"secs":50.0,"techs":41,"cities_taken":1,"cities_lost":2}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert_eq!(old.units_killed, None);
        assert_eq!(old.units_lost, None);
        assert_eq!(old.units_lost_to_majors, None);
        assert_eq!(old.units_lost_to_city_states, None);
        assert_eq!(old.units_lost_to_barbarians, None);
        assert_eq!(old.civilians_lost, None);
        assert!(old.last_orders.is_empty());
        let text = serde_json::to_string(&old).unwrap();
        for field in ["units_", "civilians_lost", "last_orders"] {
            assert!(
                !text.contains(field),
                "an old row stays what it was: {text}"
            );
        }
        let mut row = test_row(0, 0, "10", true);
        row.units_killed = Some(7);
        row.units_lost = Some(5);
        row.units_lost_to_majors = Some(3);
        row.units_lost_to_city_states = Some(0);
        row.units_lost_to_barbarians = Some(2);
        row.civilians_lost = Some(1);
        row.last_orders = BTreeMap::from([
            ("coordinated".to_string(), [2, 1]),
            ("other".to_string(), [0, 1]),
        ]);
        let text = serde_json::to_string(&row).unwrap();
        assert!(text.contains("\"units_lost\":5"), "{text}");
        assert!(
            text.contains("\"last_orders\":{\"coordinated\":[2,1],\"other\":[0,1]}"),
            "{text}"
        );
        let back: Row = serde_json::from_str(&text).unwrap();
        assert_eq!(back.units_killed, Some(7));
        assert_eq!(back.units_lost, Some(5));
        assert_eq!(back.units_lost_to_majors, Some(3));
        assert_eq!(back.units_lost_to_city_states, Some(0));
        assert_eq!(back.units_lost_to_barbarians, Some(2));
        assert_eq!(back.civilians_lost, Some(1));
        assert_eq!(back.last_orders, row.last_orders);
    }

    /// ⭐ `--analyze` reads the unit ledger as an on−off Δ beside the city
    /// ledger, and says nothing for a file that predates it.
    #[test]
    fn the_unit_ledger_reads_on_minus_off_beside_the_city_ledger() {
        let header = test_header(&["a"]);
        let mut rows = Vec::new();
        for game in 0..12 {
            for seat in 0..3 {
                let on = (game + seat) % 2 == 0;
                let mut row = test_row(game, seat, if on { "1" } else { "0" }, false);
                row.cities_60 = Some(3);
                row.cities_150 = Some(if on { 9 } else { 7 });
                row.districts_150 = Some(if on { 13 } else { 10 });
                row.production_150 = Some(if on { 97.0 } else { 73.0 });
                row.cities_taken = Some(if on { 2 } else { 1 });
                row.cities_lost = Some(0);
                row.loyalty_revolts = Some(if on { 0 } else { 1 });
                row.units_killed = Some(if on { 9 } else { 6 });
                row.units_lost = Some(if on { 4 } else { 7 });
                row.units_lost_to_majors = Some(if on { 3 } else { 5 });
                row.units_lost_to_barbarians = Some(1);
                row.civilians_lost = Some(if on { 0 } else { 2 });
                rows.push(row);
            }
        }
        let estimates = estimate(&header, &rows);
        let e = &estimates.genes[0];
        let names: Vec<&str> = unit_ledger::COLUMNS.iter().map(|(name, _)| *name).collect();
        assert_eq!(e.unit_ledger.len(), names.len());
        let delta = |name: &str| {
            let column = names.iter().position(|n| *n == name).unwrap();
            e.unit_ledger[column]
                .expect("every row carries the column")
                .0
        };
        for (name, expected) in [
            ("cities_60", 0.0),
            ("cities_150", 2.0),
            ("districts_150", 3.0),
            ("production_150", 24.0),
            ("cities_taken", 1.0),
            ("cities_lost", 0.0),
            ("loyalty_revolts", -1.0),
            ("units_killed", 3.0),
            ("units_lost", -3.0),
            ("units_lost_to_majors", -2.0),
            ("units_lost_to_barbarians", 0.0),
            ("civilians_lost", -2.0),
        ] {
            assert!(
                (delta(name) - expected).abs() < 1e-9,
                "{name}: {}",
                delta(name)
            );
        }
        let json = unit_ledger::json(e);
        assert!((json["units_lost"]["diff"].as_f64().unwrap() + 3.0).abs() < 1e-9);
        assert_eq!(json["units_lost"]["n_on"], 18);
        // A file written before the ledger: no measurement, never a Δ of 0.
        let old: Vec<Row> = rows
            .iter()
            .cloned()
            .map(|mut row| {
                row.units_lost = None;
                row
            })
            .collect();
        let estimates = estimate(&header, &old);
        let column = names.iter().position(|n| *n == "units_lost").unwrap();
        assert_eq!(estimates.genes[0].unit_ledger[column], None);
        assert_eq!(
            unit_ledger::json(&estimates.genes[0])["units_lost"],
            serde_json::Value::Null
        );
    }

    /// ⭐ The edge ledger is absent on a row written before it, round-trips
    /// on a new one, reads its blow counts on−off, and pools into the
    /// metrics the live ledger prints.
    #[test]
    fn the_edge_ledger_round_trips_reads_on_minus_off_and_pools() {
        use civvis::game::{EdgeCell, EdgeLedger};
        let legacy = r#"{"kind":"game","game":0,"seed":7,"seat":1,"genome":"10","win":false,
            "winner":0,"victory":"score","turn":250,"score":900,"score_share":0.3,"rank":2,
            "cities":8,"alive":true,"secs":50.0}"#;
        let old: Row = serde_json::from_str(legacy).unwrap();
        assert!(old.edge.is_none() && old.edge_marks.is_empty());
        let text = serde_json::to_string(&old).unwrap();
        assert!(
            !text.contains("edge"),
            "an old row stays what it was: {text}"
        );
        let header = test_header(&["a"]);
        let mut rows = Vec::new();
        for game in 0..12 {
            for seat in 0..3 {
                let on = (game + seat) % 2 == 0;
                let mut row = test_row(game, seat, if on { "1" } else { "0" }, false);
                let mut edge = EdgeLedger::default();
                edge.taken_base[0][4] =
                    EdgeCell::from([if on { 3 } else { 7 }, 200, 0, if on { 1 } else { 4 }, 0]);
                edge.taken_base[0][1].blows = 2;
                edge.struck_total[0][0].blows = if on { 5 } else { 8 };
                edge.struck_total[2][4] =
                    EdgeCell::from([if on { 6 } else { 2 }, 300, 20, if on { 3 } else { 1 }, 0]);
                row.edge = Some(edge);
                row.edge_marks = vec![edge_ledger::EdgeMark {
                    mark: 100,
                    turn: 100,
                    army: 10,
                    unlocked: if on { 6 } else { 2 },
                    gain_sum: 20.0,
                    gold: 100.0,
                    our_strength_sum: 300.0,
                    rival_units: 4,
                    rival_strength_sum: 200.0,
                    ..edge_ledger::EdgeMark::default()
                }];
                rows.push(row);
            }
        }
        let text = serde_json::to_string(&rows[0]).unwrap();
        let back: Row = serde_json::from_str(&text).unwrap();
        assert_eq!(back.edge, rows[0].edge);
        assert_eq!(back.edge_marks, rows[0].edge_marks);
        let e = &estimate(&header, &rows).genes[0];
        for ((name, _), (column, expected)) in edge_ledger::COLUMNS
            .iter()
            .zip([-4.0, -4.0, -3.0, 1.0, -3.0, 4.0, 2.0].iter().enumerate())
        {
            let delta = e.edge_ledger[column]
                .expect("every row carries the ledger")
                .0;
            assert!((delta - expected).abs() < 1e-9, "{name}: {delta}");
        }
        assert_eq!(edge_ledger::json(e)["blows_struck_high"]["n_on"], 18);
        let all: Vec<&Row> = rows.iter().collect();
        let metrics: BTreeMap<String, Option<f64>> =
            edge_ledger::metrics(&all).into_iter().collect();
        let near = |name: &str, expected: f64| {
            let value = metrics[name].expect(name);
            assert!((value - expected).abs() < 1e-9, "{name}: {value}");
        };
        // 18 seats at 3 blows past +10 and 18 at 7, every one with 2 more at -9..-4.
        near("major_share_ge10", 180.0 / 252.0);
        near("major_death_per_blow_ge10", 90.0 / 180.0);
        near("unlocked_100", 0.4);
        near("gain_100", (18.0 * 20.0 / 6.0 + 18.0 * 20.0 / 2.0) / 36.0);
        near("strength_gap_100", 50.0 - 30.0);
        assert_eq!(
            metrics["unlocked_50"], None,
            "no row reached turn 50's mark"
        );
        assert!(edge_ledger::render(&all).is_some_and(|tables| tables.contains("(a) blows")));
        // A file written before the ledger: no measurement, never a Δ of 0.
        let old: Vec<Row> = rows
            .iter()
            .cloned()
            .map(|mut row| {
                row.edge = None;
                row
            })
            .collect();
        assert_eq!(estimate(&header, &old).genes[0].edge_ledger[0], None);
    }

    /// ⭐ The edge marks fall on Online-equivalent turns 50, 100 and 150.
    #[test]
    fn the_edge_marks_fall_on_the_online_clock() {
        assert_eq!(
            edge_ledger::due_marks(GameSpeed::Online),
            [(50, 50), (100, 100), (150, 150)]
        );
        assert_eq!(
            edge_ledger::due_marks(GameSpeed::Standard),
            [(50, 100), (100, 200), (150, 300)]
        );
    }

    /// ⭐ A traced mark carries the ledger at that turn, read off the engine.
    #[test]
    fn a_trace_mark_reads_the_seats_ledger() {
        let mut g = Game::new_full(2, 24, 16, 91_011, 250, 0, false);
        g.players[0].combat_ledger.units_killed = 4;
        g.players[0].combat_ledger.units_lost = 2;
        g.players[0].combat_ledger.units_lost_to_barbarians = 2;
        g.players[0].combat_ledger.civilians_lost = 1;
        let sample = TraceSample::observe(&g, 0);
        assert_eq!(sample.units_killed, Some(4));
        assert_eq!(sample.units_lost, Some(2));
        assert_eq!(sample.units_lost_to_majors, Some(0));
        assert_eq!(sample.units_lost_to_barbarians, Some(2));
        assert_eq!(sample.civilians_lost, Some(1));
    }

    /// ⭐ One short game of production agents played to its end: each major's
    /// row carries the engine's unit ledger, and the last-order census names
    /// the step behind the deaths it counted. The census is read the way
    /// `play_game` reads it, settled after the last turn.
    #[test]
    fn a_short_game_records_the_exchange_and_who_ordered_the_dead() {
        let seed = 4_242;
        let mut world = Game::new_full(4, 32, 20, seed, 120, 2, true);
        let mut ais: Vec<AdvancedAi> = (0..world.players.len())
            .map(|_| AdvancedAi::new())
            .collect();
        civvis::ai::run_game(&mut world, &mut ais);
        let majors: Vec<usize> = world
            .players
            .iter()
            .filter(|player| !player.is_minor && !player.is_barbarian)
            .map(|player| player.id)
            .collect();
        let mut steps: BTreeMap<String, [u32; 2]> = BTreeMap::new();
        let (mut killed, mut lost) = (0u32, 0u32);
        let mut seats = Vec::new();
        let mut sample = String::new();
        let mut finished = 0;
        for &seat in &majors {
            // What it built is read off the same board: a seat that holds a
            // city makes something a turn.
            let (districts, production) = unit_ledger::built(&world, seat);
            let own = world.cities.values().filter(|city| city.owner == seat);
            assert_eq!(
                districts,
                own.map(|city| city.districts.len()).sum::<usize>()
            );
            assert_eq!(production > 0.0, !world.player_city_ids(seat).is_empty());
            finished += districts;
            let before = ais[seat].strategy_census().last_orders.deaths();
            ais[seat].settle_last_orders(&world, seat);
            let mut row = row_for_seat(&world, 0, seed, seat, String::new(), 0.0);
            let ledger = world.combat_ledger(seat);
            assert_eq!(row.units_killed, Some(ledger.units_killed));
            assert_eq!(row.units_lost, Some(ledger.units_lost));
            assert_eq!(row.civilians_lost, Some(ledger.civilians_lost));
            killed += ledger.units_killed;
            lost += ledger.units_lost;
            let census = ais[seat].strategy_census().last_orders;
            seats.push(format!(
                "seat {seat} {} alive={} ledger={ledger:?} census {before}->{} disbands={}",
                world.players[seat].civ,
                world.players[seat].alive,
                census.deaths(),
                world
                    .log
                    .iter()
                    .filter(|(actor, action)| {
                        *actor == seat && matches!(action, civvis::game::Action::DisbandUnit { .. })
                    })
                    .count()
            ));
            for (step, pair) in census.map() {
                let total = steps.entry(step).or_default();
                total[0] += pair[0];
                total[1] += pair[1];
            }
            row.last_orders = census.map();
            let text = serde_json::to_string(&row).unwrap();
            let back: Row = serde_json::from_str(&text).unwrap();
            assert_eq!(back.units_lost, row.units_lost);
            assert_eq!(back.last_orders, row.last_orders);
            if world.players[seat].alive {
                sample = text;
            }
        }
        let deaths: u32 = steps.values().map(|pair| pair[0] + pair[1]).sum();
        let other = steps.get("other").map_or(0, |pair| pair[0] + pair[1]);
        let report = format!(
            "turn {} winner {:?} {:?}; majors killed {killed} and lost {lost} military units; \
             the census counted {deaths} deaths, {other} of them `other` ({:.1}%); by step \
             {steps:?}; {}",
            world.turn,
            world.winner,
            world.victory_type,
            100.0 * f64::from(other) / f64::from(deaths.max(1)),
            seats.join("; ")
        );
        assert!(lost > 0, "the game has to have a fight in it: {report}");
        assert!(finished > 0, "somebody has to finish a district: {report}");
        assert!(deaths > 0, "{report}");
        assert!(
            f64::from(other) <= 0.25 * f64::from(deaths),
            "most deaths are credited to a named step: {report}"
        );
        // `cargo test -- --nocapture` prints what this game counted.
        eprintln!("{report}\nsample row: {sample}");
    }

    /// A lane gene's lane is read off the registry's own words; a version is
    /// read as its base; a gene of no lane has no split.
    #[test]
    fn lane_genes_map_to_their_lanes() {
        assert_eq!(lane_gene_lanes("lane-space-race"), Some(vec!["science"]));
        assert_eq!(lane_gene_lanes("lane-space-race-2"), Some(vec!["science"]));
        assert_eq!(
            lane_gene_lanes("competition-victory-points"),
            Some(vec!["diplomatic"])
        );
        assert_eq!(
            lane_gene_lanes("lane-great-people"),
            Some(MASKABLE_LANES.to_vec())
        );
        assert_eq!(lane_gene_lanes("settler-guard"), None);
    }

    /// The analyze split on a synthetic masked batch: a lane gene that pays
    /// only when its lane is open reads larger open than closed, the mask
    /// counts come back from the rows, and the report lands in the JSON.
    #[test]
    fn the_mask_split_reads_a_lane_gene_open_against_closed() {
        let mask = VictoryMask::parse("rotate:2").expect("parses");
        let all = civvis::game::VictoryConditions::default();
        let mut header = screen_header(&["lane-space-race", "lane-great-people", "settler-guard"]);
        header.victory_mask = mask.id();
        let probabilities = vec![0.5; 3];
        let mut rows = Vec::new();
        let games = 400;
        for game in 0..games {
            let seed = 500_000 + game as u64;
            let closed: Vec<String> = mask
                .closed(seed, all)
                .iter()
                .map(|s| s.to_string())
                .collect();
            let science_open = !closed.iter().any(|lane| lane == "science");
            // Six seats; the winner is the lowest seat with the space-race gene
            // on when science is open, else a fixed rotation independent of it.
            let genomes: Vec<Vec<bool>> = (0..6)
                .map(|seat| draw_genome(7, game, 6, seat, &probabilities, &[]))
                .collect();
            let winner = if science_open {
                genomes.iter().position(|bits| bits[0]).unwrap_or(game % 6)
            } else {
                game % 6
            };
            for (seat, bits) in genomes.iter().enumerate() {
                let mut row = test_row(game, seat, &genome_string(bits), seat == winner);
                row.seed = seed;
                row.victories_off = closed.clone();
                rows.push(row);
            }
        }
        let report = mask_report(&header, &rows).expect("a masked batch reports");
        assert_eq!(report.games, games);
        assert_eq!(report.by_mask.len(), 10);
        assert!(
            report.by_mask.values().all(|&n| n == 40),
            "{:?}",
            report.by_mask
        );
        let science = report
            .lanes
            .iter()
            .find(|(lane, _, _)| *lane == "science")
            .expect("science");
        assert_eq!((science.1, science.2), (240, 160));
        // One split for the space race (science), five for the Great People,
        // none for settler-guard.
        assert_eq!(
            report.splits.len(),
            6,
            "{:?}",
            report
                .splits
                .iter()
                .map(|s| (&s.tag, s.lane))
                .collect::<Vec<_>>()
        );
        let race = report
            .splits
            .iter()
            .find(|s| s.tag == "lane-space-race")
            .expect("space race");
        assert_eq!(race.lane, "science");
        assert!(race.open.0 > 0.3, "open Δ {:+.3}", race.open.0);
        assert!(race.closed.0.abs() < 0.1, "closed Δ {:+.3}", race.closed.0);
        assert!(race.difference().0 > 0.3);
        assert!(report.splits.iter().all(|s| s.tag != "settler-guard"));
        let json = report.json();
        assert_eq!(json["mask"], "rotate:2");
        assert_eq!(json["lane_genes"].as_array().expect("array").len(), 6);
        // And an unmasked batch reports nothing at all.
        let plain = screen_header(&["lane-space-race"]);
        let plain_rows = vec![test_row(0, 0, "1", true), test_row(0, 1, "0", false)];
        assert!(mask_report(&plain, &plain_rows).is_none());
        print_victory_masks(&header, &rows);
    }
}
