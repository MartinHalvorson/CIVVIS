//! Deity counterfactual corpus collector and unseen paired A/B evaluator for
//! fog-honest decision rankers for city sites, production queues and war.
//!
//! Uses the shared `civvis::rival_war_pace` (`PacedSeat` + `rival_army`) and
//! `civvis::host_tactics` (`HostTacticsSeat`, `RHAI_RATES`, `FIRAXIS_RATES`)
//! library harness with full `#10176` 5/5-calibrated `rhai-5-live` parity
//! (`--rival-war-pace 560`, `live_army`, `--rival-luxury-sales 60`,
//! `--rival-live-yields` RHAI curve, `--rival-peace-rate 65`).
//!
//! Two subcommands support the pipeline (`src/ai/decision_ranker.rs`,
//! `tools/train_decision_ranker.py`):
//!
//! 1. `collect`: plays deterministic Deity trajectories (`rhai-5-live`,
//!    `deity-no-diplo-religion`, `deity-duel-domination`, or
//!    `deity-domination-active`) under the exact fog-honest observed-player
//!    contract (`Game::player_decision_view(0)`), with optional CRN-paired
//!    multi-rollout variance reduction (`--rollout-repeats R`):
//!    - `--domain city-site` (default): clones at Settler siting decisions,
//!      pins that Settler to up to `M` diverse candidate plots, and rolls
//!      forward `H` turns to measure each site's matched causal payoff.
//!    - `--domain early-prod-queue`: clones at idle-city production decisions
//!      in turns `1..=60`, pins each strategic-bucket candidate (Settler,
//!      Military, Walls, District, Building, Civilian) until completion, and
//!      rolls forward `H` turns (default 40).
//!    - `--domain mid-late-prod-queue` samples idle cities from turn 61
//!      using the 28 mid/late features and the same matched rollouts.
//!    - `--domain war-go-no-go`: clones at eligible war-readiness / declaration
//!      checkpoints (`--trigger general|declaration`), intervenes for one turn
//!      (`StayAtPeace` vs `Declare(rival)`), and rolls forward `H` turns
//!      (default 40).
//!    - `--domain peace-timing` samples active wars with a legal peace partner.
//!    - With rankers, `--dagger-beta B` uses the scripted expert with probability
//!      B each turn (default 0). Counterfactuals continue under the expert.
//! 2. `eval`: loads optional schema-validated `CitySiteRanker` (`--city-ranker`
//!    / `--ranker`), either production ranker (`--prod-ranker`), and/or
//!    `WarDecisionRanker` (`--war-ranker`) JSON artifacts and plays exact
//!    paired Deity maps on unseen seeds.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use civvis::ai::decision_ranker::{
    extract_city_site_features, extract_continue_war_features, extract_make_peace_features,
    extract_war_peace_features, extract_war_target_features, CitySiteFeatures, CitySiteRanker,
    EarlyProdRanker, MidLateProdRanker, PeaceTimingRanker, WarDecisionOverride, WarDecisionRanker,
    EARLY_PROD_FEATURE_NAMES, EARLY_PROD_MAX_TURN, EARLY_PROD_RANKER_SCHEMA, FEATURE_COUNT,
    FEATURE_NAMES, MID_LATE_PROD_FEATURE_NAMES, MID_LATE_PROD_MIN_TURN,
    MID_LATE_PROD_RANKER_SCHEMA, PEACE_TIMING_FEATURE_COUNT, PEACE_TIMING_FEATURE_NAMES,
    WAR_FEATURE_COUNT, WAR_FEATURE_NAMES,
};
use civvis::ai::player::{parse_targets, target_for};
use civvis::ai::{AdvancedAi, Ai, VictoryTarget};
use civvis::game::{Action, Game, GameOptions, Item, RivalYieldCurve, VictoryConditions};
use civvis::host_tactics::{HostTactics, HostTacticsSeat, FIRAXIS_RATES, RHAI_RATES};
use civvis::rival_war_pace::{rollout_seed_offset, Pace, PacedSeat};
use civvis::rng::Rng;
use civvis::setup::{GameSpeed, MapScript};
use civvis::Pos;
use serde::{Deserialize, Serialize};

const RHAI_LIVE_EDGE: f64 = 3.0;
const RHAI_LIVE_LUXURY_SALE_PCT: u32 = 60;
const RHAI_LIVE_PEACE_RATE: u32 = 65;
const RHAI_LIVE_CHAIRS_TXT: &str = include_str!("gene_screen/rhai_live_chairs.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeityProfile {
    Rhai5Live,
    DeityNoDiploReligion,
    DeityDuelDomination,
    DeityDominationActive,
}

impl DeityProfile {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "rhai-5-live" => Ok(Self::Rhai5Live),
            "deity-no-diplo-religion" => Ok(Self::DeityNoDiploReligion),
            "deity-duel-domination" => Ok(Self::DeityDuelDomination),
            "deity-domination-active" => Ok(Self::DeityDominationActive),
            other => Err(format!(
                "unknown --profile {other:?}; use rhai-5-live|deity-no-diplo-religion|deity-duel-domination|deity-domination-active"
            )),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rhai5Live => "rhai-5-live",
            Self::DeityNoDiploReligion => "deity-no-diplo-religion",
            Self::DeityDuelDomination => "deity-duel-domination",
            Self::DeityDominationActive => "deity-domination-active",
        }
    }

    fn default_turns(self) -> u32 {
        match self {
            Self::Rhai5Live => 120,
            Self::DeityNoDiploReligion
            | Self::DeityDuelDomination
            | Self::DeityDominationActive => 250,
        }
    }

    fn default_horizon(self, domain: DecisionDomain) -> u32 {
        match domain {
            DecisionDomain::WarGoNoGo
            | DecisionDomain::PeaceTiming
            | DecisionDomain::Production(_) => 40,
            DecisionDomain::CitySite => match self {
                Self::Rhai5Live => 40,
                Self::DeityNoDiploReligion | Self::DeityDominationActive => 45,
                Self::DeityDuelDomination => 50,
            },
        }
    }

    /// Calibrated `--rival-war-pace` percentage matching `tools/deity_gene_screen.py`.
    fn default_war_pace_pct(self) -> u32 {
        match self {
            Self::Rhai5Live => 560,
            Self::DeityNoDiploReligion | Self::DeityDominationActive => 100,
            Self::DeityDuelDomination => 1500,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecisionDomain {
    CitySite,
    Production(ProdPhase),
    WarGoNoGo,
    PeaceTiming,
}

impl DecisionDomain {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "city-site" => Ok(Self::CitySite),
            "early-prod-queue" => Ok(Self::Production(ProdPhase::Early)),
            "mid-late-prod-queue" => Ok(Self::Production(ProdPhase::MidLate)),
            "war-go-no-go" => Ok(Self::WarGoNoGo),
            "peace-timing" => Ok(Self::PeaceTiming),
            other => Err(format!(
                "unknown --domain {other:?}; use city-site|early-prod-queue|mid-late-prod-queue|war-go-no-go|peace-timing"
            )),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::CitySite => "city-site",
            Self::Production(ProdPhase::Early) => "early-prod-queue",
            Self::Production(ProdPhase::MidLate) => "mid-late-prod-queue",
            Self::WarGoNoGo => "war-go-no-go",
            Self::PeaceTiming => "peace-timing",
        }
    }

    fn default_candidates(self) -> usize {
        match self {
            Self::Production(_) => 6,
            Self::CitySite | Self::WarGoNoGo => 4,
            Self::PeaceTiming => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WarTrigger {
    General,
    Declaration,
}

impl WarTrigger {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "general" => Ok(Self::General),
            "declaration" => Ok(Self::Declaration),
            other => Err(format!(
                "unknown --trigger {other:?}; use general|declaration"
            )),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Declaration => "declaration",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProdPhase {
    Early,
    MidLate,
}

struct ProdChoice {
    item: Item,
    bucket: &'static str,
    role: String,
    heuristic_score: f64,
    scripted_rank: usize,
    features: Vec<f64>,
}

impl ProdPhase {
    fn turns(self, last: u32) -> std::ops::RangeInclusive<u32> {
        match self {
            Self::Early => 1..=last.min(EARLY_PROD_MAX_TURN),
            Self::MidLate => MID_LATE_PROD_MIN_TURN..=last,
        }
    }

    fn schema(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Early => ("civvis-early-prod-corpus-v1", &EARLY_PROD_FEATURE_NAMES),
            Self::MidLate => (
                "civvis-mid-late-prod-corpus-v1",
                &MID_LATE_PROD_FEATURE_NAMES,
            ),
        }
    }

    // Both probes choose candidates on the player's view. Convert their
    // differently sized feature arrays only at the corpus boundary.
    fn probe(
        self,
        ai: &AdvancedAi,
        view: &Game,
        cid: u32,
        limit: usize,
    ) -> Option<(Item, Vec<ProdChoice>)> {
        match self {
            Self::Early => {
                let (expert, choices) = ai.probe_early_prod_decision(view, 0, cid, limit)?;
                let pool = choices
                    .into_iter()
                    .map(|c| ProdChoice {
                        item: c.item,
                        bucket: c.bucket.as_str(),
                        role: c.role,
                        heuristic_score: c.heuristic_score,
                        scripted_rank: c.scripted_rank,
                        features: c.features.values.to_vec(),
                    })
                    .collect();
                Some((expert, pool))
            }
            Self::MidLate => {
                let (expert, choices) = ai.probe_mid_late_prod_decision(view, 0, cid, limit)?;
                let pool = choices
                    .into_iter()
                    .map(|c| ProdChoice {
                        item: c.item,
                        bucket: c.bucket.as_str(),
                        role: c.role,
                        heuristic_score: c.heuristic_score,
                        scripted_rank: c.scripted_rank,
                        features: c.features.values.to_vec(),
                    })
                    .collect();
                Some((expert, pool))
            }
        }
    }
}

#[derive(Clone, Debug)]
enum ProdRanker {
    Early(Arc<EarlyProdRanker>),
    MidLate(Arc<MidLateProdRanker>),
}

impl ProdRanker {
    fn parse(raw: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Header {
            schema: String,
        }
        let header: Header =
            serde_json::from_str(raw).map_err(|err| format!("invalid production ranker: {err}"))?;
        match header.schema.as_str() {
            EARLY_PROD_RANKER_SCHEMA => Ok(Self::Early(Arc::new(EarlyProdRanker::from_json(raw)?))),
            MID_LATE_PROD_RANKER_SCHEMA => {
                Ok(Self::MidLate(Arc::new(MidLateProdRanker::from_json(raw)?)))
            }
            other => Err(format!("unsupported production ranker schema {other:?}")),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct WorldConfig {
    turns_override: Option<u32>,
    war_pace_override: Option<u32>,
    rival_moods: bool,
    seat_target_override: Option<String>,
    seat_cheat_level_override: Option<usize>,
    city_ranker: Option<Arc<CitySiteRanker>>,
    early_prod_ranker: Option<Arc<EarlyProdRanker>>,
    mid_late_prod_ranker: Option<Arc<MidLateProdRanker>>,
    war_ranker: Option<Arc<WarDecisionRanker>>,
    peace_ranker: Option<Arc<PeaceTimingRanker>>,
    /// DAgger expert mixing probability `beta` in `[0.0, 1.0]`. `0.0` (default)
    /// always attaches configured rankers; `1.0` runs pure scripted expert.
    dagger_beta: f64,
}

impl WorldConfig {
    fn has_any_ranker(&self) -> bool {
        self.city_ranker.is_some()
            || self.early_prod_ranker.is_some()
            || self.mid_late_prod_ranker.is_some()
            || self.war_ranker.is_some()
            || self.peace_ranker.is_some()
    }

    fn attach_rankers(&self, ai: &mut AdvancedAi) {
        if let Some(ref r) = self.city_ranker {
            ai.set_city_site_ranker(Some(Arc::clone(r)));
        }
        if let Some(ref r) = self.early_prod_ranker {
            ai.set_early_prod_ranker(Some(Arc::clone(r)));
        }
        if let Some(ref r) = self.mid_late_prod_ranker {
            ai.set_mid_late_prod_ranker(Some(Arc::clone(r)));
        }
        match (&self.war_ranker, &self.peace_ranker) {
            (Some(w), Some(p)) => {
                let combined = (**w)
                    .clone()
                    .with_peace_timing((**p).clone())
                    .expect("validated peace_timing");
                ai.set_war_decision_ranker(Some(Arc::new(combined)));
            }
            (Some(w), None) => ai.set_war_decision_ranker(Some(Arc::clone(w))),
            (None, Some(p)) => {
                let carrier = WarDecisionRanker::from_peace_timing((**p).clone())
                    .expect("validated peace_timing");
                ai.set_war_decision_ranker(Some(Arc::new(carrier)));
            }
            (None, None) => {}
        }
    }

    // A deterministic draw for each visited turn, independent of worker scheduling
    // and of the random stream shared by the paired counterfactuals.
    fn use_rankers_on_turn(&self, seed: u64, turn: u32) -> bool {
        if !self.has_any_ranker() || self.dagger_beta >= 1.0 {
            return false;
        }
        if self.dagger_beta <= 0.0 {
            return true;
        }
        let mut z = seed.wrapping_add(u64::from(turn).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let u = (z >> 11) as f64 / (1_u64 << 53) as f64;
        u >= self.dagger_beta
    }
}

fn default_one() -> usize {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CandidateOutcome {
    pos: [i32; 2],
    role: String,
    heuristic_score: f64,
    walk_turns: f64,
    features: Vec<f64>,
    survived: bool,
    won: bool,
    founded: bool,
    city_survived: bool,
    score_ratio: f64,
    prod_pt: f64,
    sci_pt: f64,
    cities_owned: usize,
    end_turn: u32,
    payoff: f64,
    #[serde(default)]
    payoff_std: f64,
    #[serde(default)]
    payoff_spread: f64,
    #[serde(default)]
    repeat_payoffs: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DecisionRecord {
    schema: String,
    profile: String,
    seed: u64,
    turn: u32,
    settler_uid: u32,
    settler_pos: [i32; 2],
    own_cities: usize,
    horizon: u32,
    #[serde(default = "default_one")]
    rollout_repeats: usize,
    feature_names: Vec<String>,
    candidates: Vec<CandidateOutcome>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProdCandidateOutcome {
    item: String,
    bucket: String,
    role: String,
    heuristic_score: f64,
    scripted_rank: usize,
    features: Vec<f64>,
    survived: bool,
    won: bool,
    cities_lost_delta: i32,
    score_ratio: f64,
    prod_pt: f64,
    sci_pt: f64,
    cities_owned: usize,
    end_turn: u32,
    payoff: f64,
    #[serde(default)]
    payoff_std: f64,
    #[serde(default)]
    payoff_spread: f64,
    #[serde(default)]
    repeat_payoffs: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProdDecisionRecord {
    schema: String,
    profile: String,
    seed: u64,
    turn: u32,
    city_id: u32,
    is_capital: bool,
    own_cities: usize,
    scripted_item: String,
    horizon: u32,
    #[serde(default = "default_one")]
    rollout_repeats: usize,
    feature_names: Vec<String>,
    candidates: Vec<ProdCandidateOutcome>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WarCandidateOutcome {
    action: String,
    target_pid: Option<usize>,
    role: String,
    heuristic_score: f64,
    features: Vec<f64>,
    survived: bool,
    won: bool,
    cities_captured_delta: i32,
    cities_lost_delta: i32,
    score_ratio: f64,
    prod_pt: f64,
    sci_pt: f64,
    cities_owned: usize,
    end_turn: u32,
    payoff: f64,
    #[serde(default)]
    payoff_std: f64,
    #[serde(default)]
    payoff_spread: f64,
    #[serde(default)]
    repeat_payoffs: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WarDecisionRecord {
    schema: String,
    profile: String,
    seed: u64,
    turn: u32,
    own_cities: usize,
    scripted_target: Option<usize>,
    trigger: String,
    horizon: u32,
    #[serde(default = "default_one")]
    rollout_repeats: usize,
    feature_names: Vec<String>,
    candidates: Vec<WarCandidateOutcome>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SeatEvalOutcome {
    won: bool,
    alive_end: bool,
    alive_t80: bool,
    alive_t100: bool,
    alive_t120: bool,
    cities_lost_t100: u32,
    t100_production: f64,
    score_ratio: f64,
    cities_founded: usize,
    cities_owned_end: usize,
    cities_taken: u32,
    rival_wars_declared: u32,
    own_wars_opened: u32,
    end_turn: u32,
    victory_type: String,
    ranker_decisions: u64,
    ranker_overrides: u64,
    early_prod_ranker_decisions: u64,
    early_prod_ranker_overrides: u64,
    mid_late_prod_ranker_decisions: u64,
    mid_late_prod_ranker_overrides: u64,
    prod_ranker_decisions: u64,
    prod_ranker_overrides: u64,
    war_ranker_decisions: u64,
    war_ranker_overrides: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PairEvalRow {
    seed: u64,
    control: SeatEvalOutcome,
    treatment: SeatEvalOutcome,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EvalSummary {
    profile: String,
    war_pace_pct: u32,
    city_ranker_path: Option<String>,
    early_prod_ranker_path: Option<String>,
    mid_late_prod_ranker_path: Option<String>,
    prod_ranker_path: Option<String>,
    war_ranker_path: Option<String>,
    peace_ranker_path: Option<String>,
    games: usize,
    start_seed: u64,
    turns: u32,
    control_wins: usize,
    treatment_wins: usize,
    win_diff_pp: f64,
    map_wins_treatment: usize,
    map_ties: usize,
    map_wins_control: usize,
    sign_p_value: f64,
    control_alive_t80_pp: f64,
    treatment_alive_t80_pp: f64,
    control_alive_t100_pp: f64,
    treatment_alive_t100_pp: f64,
    control_alive_t120_pp: f64,
    treatment_alive_t120_pp: f64,
    control_cities_lost_t100: f64,
    treatment_cities_lost_t100: f64,
    control_t100_prod: f64,
    treatment_t100_prod: f64,
    control_score_ratio: f64,
    treatment_score_ratio: f64,
    score_ratio_diff: f64,
    score_ratio_z: f64,
    control_cities_founded: f64,
    treatment_cities_founded: f64,
    control_cities_taken: f64,
    treatment_cities_taken: f64,
    control_rival_wars_declared: f64,
    treatment_rival_wars_declared: f64,
    control_own_wars_opened: f64,
    treatment_own_wars_opened: f64,
    total_ranker_decisions: u64,
    total_ranker_overrides: u64,
    total_prod_ranker_decisions: u64,
    total_prod_ranker_overrides: u64,
    total_war_ranker_decisions: u64,
    total_war_ranker_overrides: u64,
    changed_games: usize,
    elapsed_sec: f64,
    rows: Vec<PairEvalRow>,
}

fn rhai_live_tags() -> BTreeSet<&'static str> {
    RHAI_LIVE_CHAIRS_TXT
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn build_rhai_live_chair(seed: u64, offset: usize) -> AdvancedAi {
    let tags = rhai_live_tags();
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    for gene in civvis::ai::GENES.iter() {
        if gene.opt_in() {
            if tags.contains(gene.tag) {
                (gene.enable)(&mut ai);
            } else {
                (gene.disable)(&mut ai);
            }
        }
    }
    configure_faithful_rival(&mut ai, seed, offset, false);
    ai.set_rival_votes_as_rhai_five();
    ai.set_rival_rules_frozen();
    ai.enable_gold_unit_buys_read_the_host_quote();
    ai
}

fn configure_faithful_rival(ai: &mut AdvancedAi, seed: u64, offset: usize, pace: bool) {
    let lanes = [
        None,
        Some(VictoryTarget::Science),
        Some(VictoryTarget::Culture),
        Some(VictoryTarget::Domination),
        Some(VictoryTarget::Religion),
        Some(VictoryTarget::Diplomacy),
    ];
    let mixed = seed
        .wrapping_mul(0x9e3779b97f4a7c15)
        .wrapping_add((offset as u64).wrapping_mul(0xbf58476d1ce4e5b9));
    if let Some(target) = lanes[(mixed as usize) % lanes.len()] {
        ai.retarget(target);
    }
    ai.set_rival_leaves_the_statue();
    ai.set_rival_votes_host_world_leader(seed);
    ai.set_rival_races_for_the_prophet(seed, offset);
    ai.set_rival_knows_the_drawn_tree();
    ai.set_rival_leaves_fertility_rites();
    ai.set_rival_guards_no_faith();
    ai.set_rival_scouts();
    if pace {
        ai.set_rival_city_pace(if offset == 0 { 2 } else { 0 });
    }
}

type EvalSeat = HostTacticsSeat<PacedSeat>;

fn build_deity_world(profile: DeityProfile, seed: u64, cfg: &WorldConfig) -> (Game, Vec<EvalSeat>) {
    let turns = cfg
        .turns_override
        .unwrap_or_else(|| profile.default_turns());
    let war_pace_pct = cfg
        .war_pace_override
        .unwrap_or_else(|| profile.default_war_pace_pct());
    let (
        players,
        width,
        height,
        city_states,
        map_script,
        victories,
        ai_yield_rung,
        ai_yield_curve,
        ai_luxury_sale_pct,
        space_floor_and_pace,
        default_seat_cheat_level,
    ) = match profile {
        DeityProfile::Rhai5Live => (
            6,
            74,
            46,
            9,
            MapScript::Continents,
            VictoryConditions {
                science: true,
                culture: true,
                religious: true,
                diplomatic: true,
                domination: true,
                score: true,
            },
            None,
            // Exact `#10176` `RHAI_LIVE_ARGS` calibration: `--rival-live-yields`
            // with RHAI curve + `--rival-luxury-sales 60` + `--rival-peace-rate 65`.
            Some(RivalYieldCurve::of_rhai()),
            Some(RHAI_LIVE_LUXURY_SALE_PCT),
            None,
            None,
        ),
        DeityProfile::DeityNoDiploReligion => (
            6,
            74,
            46,
            9,
            MapScript::Continents,
            VictoryConditions {
                science: true,
                culture: true,
                religious: false,
                diplomatic: false,
                domination: true,
                score: true,
            },
            Some("king".to_string()),
            Some(RivalYieldCurve::default()),
            None,
            Some((57, 700)),
            None,
        ),
        DeityProfile::DeityDominationActive => (
            6,
            74,
            46,
            9,
            MapScript::Continents,
            VictoryConditions {
                science: true,
                culture: true,
                religious: false,
                diplomatic: false,
                domination: true,
                score: true,
            },
            Some("king".to_string()),
            Some(RivalYieldCurve::default()),
            None,
            Some((57, 700)),
            Some(2),
        ),
        DeityProfile::DeityDuelDomination => (
            2,
            44,
            26,
            3,
            MapScript::Pangaea,
            VictoryConditions {
                science: false,
                culture: false,
                religious: false,
                diplomatic: false,
                domination: true,
                score: true,
            },
            None,
            None,
            None,
            None,
            None,
        ),
    };

    let mut opts = GameOptions::new(players, width, height, seed, turns, city_states);
    opts.speed = GameSpeed::Online.id().to_string();
    opts.map_script = map_script;
    opts.randomize_civs = true;
    opts.victory_conditions = victories;
    opts.difficulty = "deity".to_string();
    opts.barbarian_difficulty = "deity".to_string();
    opts.fixed_barbarian_level = true;
    opts.handicap_exempt = BTreeSet::from([0]);
    if let Some(level) = cfg.seat_cheat_level_override.or(default_seat_cheat_level) {
        if level > 0 {
            opts.seat_cheat_levels = BTreeMap::from([(0, level)]);
        }
    }
    opts.ai_yield_rung = ai_yield_rung;
    opts.ai_yield_curve = ai_yield_curve;
    opts.ai_luxury_sale_pct = ai_luxury_sale_pct;
    if let Some((floor, pace)) = space_floor_and_pace {
        opts.ai_space_tech_floor = Some(floor);
        opts.ai_space_project_cost_pct = Some(pace);
    }
    opts.ai_leaves_the_statue = true;

    let mut world = Game::new_with(opts);
    world.native_competitions = profile == DeityProfile::Rhai5Live;
    world.congress_host_joiners = BTreeSet::from([0]);

    let uses_rhai_mod = matches!(
        profile,
        DeityProfile::Rhai5Live | DeityProfile::DeityDuelDomination
    );
    if uses_rhai_mod {
        for rival in 1..players {
            for bundle in ["rhai5", "rhai5_maintenance_2", "rhai5_maintenance_4"] {
                world
                    .attach_modifier_to_player(rival, bundle)
                    .unwrap_or_else(|why| panic!("rhai modifier attach failed: {why}"));
            }
        }
    }
    if profile == DeityProfile::Rhai5Live {
        let rules = world.edit_rules();
        if let Some(rung) = rules.difficulties.get_mut("deity") {
            rung.ai_combat_strength += RHAI_LIVE_EDGE;
        }
    }

    let seat0_targets = if let Some(ref raw) = cfg.seat_target_override {
        parse_targets(raw).unwrap_or_else(|why| panic!("invalid --seat-target {raw:?}: {why}"))
    } else {
        match profile {
            DeityProfile::Rhai5Live => {
                parse_targets("civvis,science,culture,religion,diplomatic,domination,score")
                    .unwrap()
            }
            DeityProfile::DeityNoDiploReligion => {
                parse_targets("science,culture,domination,civvis").unwrap()
            }
            DeityProfile::DeityDuelDomination => parse_targets("domination,civvis").unwrap(),
            DeityProfile::DeityDominationActive => parse_targets("domination").unwrap(),
        }
    };

    let mut seats = Vec::with_capacity(world.players.len());
    for pid in 0..world.players.len() {
        if !world.players[pid].is_major() {
            seats.push(HostTacticsSeat::new(
                PacedSeat::new(AdvancedAi::new(), None),
                None,
            ));
            continue;
        }
        if pid == 0 {
            let mut ai = AdvancedAi::new();
            ai.enable_live_bridge();
            ai.enable_tournament_ballots();
            target_for(seed, 0, &seat0_targets).give(&mut ai);
            // Evaluation and fully on-policy collection keep their counters for the whole game.
            if cfg.dagger_beta == 0.0 {
                cfg.attach_rankers(&mut ai);
            }
            seats.push(HostTacticsSeat::new(PacedSeat::new(ai, None), None));
        } else {
            let offset = pid - 1;
            let mut ai = if profile == DeityProfile::Rhai5Live {
                build_rhai_live_chair(seed, offset)
            } else {
                let mut rival = AdvancedAi::new();
                rival.enable_live_bridge();
                let pace = matches!(
                    profile,
                    DeityProfile::DeityNoDiploReligion
                        | DeityProfile::DeityDuelDomination
                        | DeityProfile::DeityDominationActive
                );
                configure_faithful_rival(&mut rival, seed, offset, pace);
                if matches!(
                    profile,
                    DeityProfile::DeityNoDiploReligion | DeityProfile::DeityDominationActive
                ) {
                    let bucket = (seed
                        .wrapping_mul(0x517cc1b727220a95)
                        .wrapping_add(offset as u64 * 17))
                        % 100;
                    if bucket < 85 {
                        rival.retarget(VictoryTarget::Science);
                    } else if bucket < 90 {
                        rival.retarget(VictoryTarget::Culture);
                    }
                } else if profile == DeityProfile::DeityDuelDomination {
                    rival.retarget(VictoryTarget::Domination);
                    rival.enable_gold_unit_buys_read_the_host_quote();
                }
                rival
            };
            ai.enable_tournament_ballots();
            let is_rhai = profile == DeityProfile::Rhai5Live;
            let pace = (war_pace_pct > 0).then(|| Pace {
                pct: war_pace_pct,
                walls_pct: None,
                seed,
                targets: vec![0],
                opening: true,
                own_wars: false,
                live_army: is_rhai,
                moods: is_rhai && cfg.rival_moods,
                table: false,
                peace_rate: is_rhai.then_some(RHAI_LIVE_PEACE_RATE),
            });
            let rates = if is_rhai { RHAI_RATES } else { FIRAXIS_RATES };
            let host = Some(HostTactics {
                seed,
                victims: vec![0],
                gate: true,
                rates,
            });
            seats.push(HostTacticsSeat::new(PacedSeat::new(ai, pace), host));
        }
    }

    world.set_fog_memory(true);
    world.set_war_ledger(true);
    (world, seats)
}

fn clear_rollout_rankers(ai: &mut AdvancedAi) {
    ai.set_city_site_ranker(None);
    ai.set_early_prod_ranker(None);
    ai.set_mid_late_prod_ranker(None);
    ai.set_war_decision_ranker(None);
}

/// The board one repeat is played on. Every candidate of a repeat meets the same
/// dice, and every repeat other ones: with the board's own dice in all of them a
/// fight, a village or a Barbarian camp would fall out the same way each time,
/// and the mean over the repeats would keep that luck. Repeat 0 is the board as
/// it stands, so `--rollout-repeats 1` plays as it always did.
fn clone_world_for_repeat(world: &Game, repeat_index: usize) -> Game {
    let mut sim = world.clone();
    if repeat_index > 0 {
        sim.rng = Rng::new(rollout_seed_offset(sim.rng.next_u64(), repeat_index));
    }
    sim
}

fn clone_seats_for_repeat(seats: &[EvalSeat], repeat_index: usize) -> Vec<EvalSeat> {
    seats
        .iter()
        .map(|seat| {
            let mut inner = seat.inner.clone();
            inner.reseed_for_rollout(repeat_index);
            let mut host = seat.host.clone();
            if repeat_index > 0 {
                if let Some(h) = host.as_mut() {
                    h.seed = rollout_seed_offset(h.seed, repeat_index);
                }
            }
            HostTacticsSeat::new(inner, host)
        })
        .collect()
}

/// Summarize matched CRN rollout payoffs as `(mean, population_std, spread)`.
/// For `R = 1`, returns `(payoffs[0], 0.0, 0.0)`.
fn summarize_repeat_payoffs(payoffs: &[f64]) -> (f64, f64, f64) {
    if payoffs.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let n = payoffs.len() as f64;
    let mean = payoffs.iter().sum::<f64>() / n;
    if payoffs.len() == 1 {
        return (mean, 0.0, 0.0);
    }
    let var = payoffs.iter().map(|p| (p - mean) * (p - mean)).sum::<f64>() / n;
    let min_p = payoffs.iter().copied().fold(f64::INFINITY, f64::min);
    let max_p = payoffs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (mean, var.max(0.0).sqrt(), max_p - min_p)
}

fn step_one_turn_for_current(game: &mut Game, seats: &mut [EvalSeat]) {
    let pid = game.current;
    seats[pid].take_turn(game, pid);
    if game.winner.is_none() && game.current == pid {
        let _ = game.apply(pid, &Action::EndTurn);
    }
}

// Only the trajectory takes a learned step. Remove the temporary rankers
// before probing the expert or cloning the next counterfactual continuation.
fn step_collection_turn(game: &mut Game, seats: &mut [EvalSeat], cfg: &WorldConfig, seed: u64) {
    let learned =
        game.current == 0 && cfg.dagger_beta > 0.0 && cfg.use_rankers_on_turn(seed, game.turn);
    if learned {
        cfg.attach_rankers(&mut seats[0].inner.ai);
    }
    step_one_turn_for_current(game, seats);
    if learned {
        clear_rollout_rankers(&mut seats[0].inner.ai);
    }
}

fn seat0_score_ratio(g: &Game) -> f64 {
    let own = g.score(0).max(0) as f64;
    let best_rival = g
        .players
        .iter()
        .filter(|p| p.id != 0 && p.alive && p.is_major())
        .map(|p| g.score(p.id).max(0) as f64)
        .fold(0.0_f64, f64::max);
    if best_rival <= 0.0 {
        if own > 0.0 {
            2.0
        } else {
            0.0
        }
    } else {
        own / best_rival
    }
}

fn seat0_yields(g: &Game) -> (f64, f64) {
    let mut prod = 0.0;
    let mut sci = 0.0;
    for cid in g.player_city_ids(0) {
        let y = g.city_yields(cid);
        prod += y.production;
        sci += y.science;
    }
    (prod, sci)
}

/// Composite win- and survival-aligned horizon utility for one counterfactual
/// city-site rollout. Higher is strictly better for seat 0.
#[allow(clippy::too_many_arguments)]
fn compute_horizon_payoff(
    won: bool,
    survived: bool,
    city_survived: bool,
    score_ratio: f64,
    prod_pt: f64,
    sci_pt: f64,
    cities_owned: usize,
    decision_turn: u32,
    end_turn: u32,
    horizon: u32,
) -> f64 {
    if won {
        return 2.0;
    }
    if !survived {
        let lived = end_turn.saturating_sub(decision_turn) as f64 / horizon.max(1) as f64;
        return -1.0 + 0.5 * lived.clamp(0.0, 1.0);
    }
    0.40 * score_ratio.clamp(0.0, 2.0)
        + 0.25 * (prod_pt / 100.0).clamp(0.0, 2.0)
        + 0.15 * (sci_pt / 100.0).clamp(0.0, 2.0)
        + 0.10 * (cities_owned as f64 / 8.0).clamp(0.0, 1.5)
        + 0.10 * if city_survived { 1.0 } else { 0.0 }
}

/// Composite win-, survival-, and early-tempo-aligned horizon utility for one
/// counterfactual production-queue rollout. Higher is strictly better for seat 0.
#[allow(clippy::too_many_arguments)]
fn compute_prod_horizon_payoff(
    won: bool,
    survived: bool,
    cities_lost_delta: i32,
    score_ratio: f64,
    prod_pt: f64,
    sci_pt: f64,
    cities_owned: usize,
    decision_turn: u32,
    end_turn: u32,
    horizon: u32,
) -> f64 {
    if won {
        return 2.0;
    }
    if !survived {
        let lived = end_turn.saturating_sub(decision_turn) as f64 / horizon.max(1) as f64;
        return -1.0 + 0.5 * lived.clamp(0.0, 1.0);
    }
    let loss_penalty = 0.25 * (cities_lost_delta.max(0) as f64).min(3.0);
    (0.35 * score_ratio.clamp(0.0, 2.0)
        + 0.25 * (prod_pt / 100.0).clamp(0.0, 2.0)
        + 0.15 * (sci_pt / 100.0).clamp(0.0, 2.0)
        + 0.25 * (cities_owned as f64 / 6.0).clamp(0.0, 1.5)
        - loss_penalty)
        .clamp(-0.9, 1.9)
}

/// Composite win-, survival-, and conquest-aligned horizon utility for one
/// counterfactual war go/no-go rollout. Higher is strictly better for seat 0.
#[allow(clippy::too_many_arguments)]
fn compute_war_horizon_payoff(
    won: bool,
    survived: bool,
    cities_captured_delta: i32,
    cities_lost_delta: i32,
    score_ratio: f64,
    prod_pt: f64,
    sci_pt: f64,
    cities_owned: usize,
    decision_turn: u32,
    end_turn: u32,
    horizon: u32,
) -> f64 {
    if won {
        return 2.0;
    }
    if !survived {
        let lived = end_turn.saturating_sub(decision_turn) as f64 / horizon.max(1) as f64;
        return -1.0 + 0.5 * lived.clamp(0.0, 1.0);
    }
    let net_conquest = (cities_captured_delta - cities_lost_delta) as f64;
    0.35 * score_ratio.clamp(0.0, 2.0)
        + 0.20 * (prod_pt / 100.0).clamp(0.0, 2.0)
        + 0.15 * (sci_pt / 100.0).clamp(0.0, 2.0)
        + 0.15 * (cities_owned as f64 / 8.0).clamp(0.0, 1.5)
        + 0.15 * ((net_conquest + 2.0) / 4.0).clamp(-0.5, 1.5)
}

/// Select up to `max_candidates` diverse legal sites from the fog-honest ranking.
fn select_diverse_candidates(
    ranked: &[(Pos, f64, f64, CitySiteFeatures)],
    max_candidates: usize,
) -> Vec<(usize, &'static str)> {
    if ranked.is_empty() || max_candidates == 0 {
        return Vec::new();
    }
    let mut chosen: Vec<(usize, &'static str)> = Vec::with_capacity(max_candidates);
    chosen.push((0, "expert"));

    let already =
        |chosen: &[(usize, &'static str)], idx: usize| chosen.iter().any(|(i, _)| *i == idx);

    if chosen.len() < max_candidates {
        if let Some((idx, _)) = ranked
            .iter()
            .enumerate()
            .filter(|(i, _)| !already(&chosen, *i))
            .max_by(|a, b| {
                a.1 .3.values[1]
                    .total_cmp(&b.1 .3.values[1])
                    .then_with(|| b.0.cmp(&a.0))
            })
        {
            chosen.push((idx, "horizon_best"));
        }
    }

    if chosen.len() < max_candidates {
        let safety_key = |f: &CitySiteFeatures| -> f64 {
            0.35 * f.values[9] + 0.20 * f.values[10] + 0.30 * f.values[12] + 0.25 * f.values[22]
                - 0.60 * f.values[19]
                - 0.50 * f.values[20]
                - 0.60 * f.values[21]
                + 0.25 * f.values[1]
        };
        if let Some((idx, _)) = ranked
            .iter()
            .enumerate()
            .filter(|(i, _)| !already(&chosen, *i))
            .max_by(|a, b| {
                safety_key(&a.1 .3)
                    .total_cmp(&safety_key(&b.1 .3))
                    .then_with(|| b.0.cmp(&a.0))
            })
        {
            chosen.push((idx, "defensive_best"));
        }
    }

    if chosen.len() < max_candidates {
        if let Some((idx, _)) = ranked
            .iter()
            .enumerate()
            .filter(|(i, _)| !already(&chosen, *i))
            .min_by(|a, b| {
                a.1 .2
                    .total_cmp(&b.1 .2)
                    .then_with(|| b.1 .1.total_cmp(&a.1 .1))
                    .then_with(|| a.0.cmp(&b.0))
            })
        {
            chosen.push((idx, "tempo_nearest"));
        }
    }

    for idx in 0..ranked.len() {
        if chosen.len() >= max_candidates {
            break;
        }
        if !already(&chosen, idx) {
            chosen.push((idx, "runner_up"));
        }
    }
    chosen
}

#[allow(clippy::too_many_arguments)]
fn collect_game_decisions(
    profile: DeityProfile,
    seed: u64,
    horizon: u32,
    cfg: &WorldConfig,
    max_decisions: usize,
    max_candidates: usize,
    rollout_repeats: usize,
) -> Vec<DecisionRecord> {
    let repeats = rollout_repeats.max(1);
    let max_decision_turn = match profile {
        DeityProfile::Rhai5Live => 75,
        _ => 95,
    };
    let (mut world, mut seats) = build_deity_world(profile, seed, cfg);
    let mut records = Vec::new();
    let mut sampled_settlers: BTreeSet<u32> = BTreeSet::new();

    while world.winner.is_none()
        && world.turn <= world.max_turns
        && world.turn <= max_decision_turn
        && records.len() < max_decisions
    {
        if world.current == 0 && world.players[0].alive {
            let candidate_settler = world
                .player_unit_ids(0)
                .into_iter()
                .filter(|uid| {
                    !sampled_settlers.contains(uid) && world.units[uid].kind.as_str() == "settler"
                })
                .min();

            if let Some(uid) = candidate_settler {
                sampled_settlers.insert(uid);
                let decision_turn = world.turn;
                let settler_pos = world.units[&uid].pos;
                let own_cities = world.player_city_ids(0).len();
                let view = world.player_decision_view(0);
                let radius = if own_cities == 0 { 3 } else { 10 };
                let raw_ranking = seats[0]
                    .inner
                    .ai
                    .settle_ranking(&view, 0, settler_pos, radius);

                let unit_moves = view.rules.units[view.units[&uid].kind].moves.max(1.0);
                let mut pool: Vec<(Pos, f64, f64, CitySiteFeatures)> = Vec::new();
                if own_cities == 0
                    && view.can_found_city(uid)
                    && !raw_ranking.iter().any(|(p, _)| *p == settler_pos)
                {
                    let h = raw_ranking.first().map(|(_, v)| *v - 1.0).unwrap_or(80.0);
                    let f = extract_city_site_features(&view, 0, settler_pos, settler_pos, 0.0, h);
                    pool.push((settler_pos, h, 0.0, f));
                }
                for (pos, hscore) in raw_ranking.into_iter().take(24) {
                    if pos != settler_pos && view.route_step(uid, pos, 0).is_none() {
                        continue;
                    }
                    let dist = view.wdist(settler_pos, pos) as f64;
                    let walk_turns = if pos == settler_pos {
                        0.0
                    } else {
                        (dist * 1.35 / unit_moves).max(0.5)
                    };
                    let feats =
                        extract_city_site_features(&view, 0, settler_pos, pos, walk_turns, hscore);
                    pool.push((pos, hscore, walk_turns, feats));
                }

                if pool.len() >= 2 {
                    let picks = select_diverse_candidates(&pool, max_candidates);
                    let mut outcomes = Vec::with_capacity(picks.len());
                    let existing_cities_before: BTreeSet<u32> =
                        world.player_city_ids(0).into_iter().collect();

                    for (idx, role) in picks {
                        let (pos, hscore, walk_turns, feats) = pool[idx];
                        let mut repeat_payoffs = Vec::with_capacity(repeats);
                        let mut survived_count = 0usize;
                        let mut won_count = 0usize;
                        let mut founded_count = 0usize;
                        let mut city_survived_count = 0usize;
                        let mut score_ratio_sum = 0.0;
                        let mut prod_sum = 0.0;
                        let mut sci_sum = 0.0;
                        let mut cities_owned_sum = 0usize;
                        let mut end_turn_sum = 0u64;

                        for repeat_idx in 0..repeats {
                            let mut sim = clone_world_for_repeat(&world, repeat_idx);
                            let mut sim_seats = clone_seats_for_repeat(&seats, repeat_idx);
                            clear_rollout_rankers(&mut sim_seats[0].inner.ai);
                            sim_seats[0]
                                .inner
                                .ai
                                .set_forced_settler_target(Some((uid, pos)));
                            let stop_turn = (decision_turn + horizon).min(sim.max_turns);
                            let mut founded_city_id: Option<u32> = None;

                            while sim.winner.is_none()
                                && sim.turn <= stop_turn
                                && sim.players[0].alive
                            {
                                step_one_turn_for_current(&mut sim, &mut sim_seats);
                                if founded_city_id.is_none() && !sim.units.contains_key(&uid) {
                                    founded_city_id = sim
                                        .player_city_ids(0)
                                        .into_iter()
                                        .filter(|cid| !existing_cities_before.contains(cid))
                                        .min_by_key(|cid| sim.wdist(sim.cities[cid].pos, pos));
                                    sim_seats[0].inner.ai.set_forced_settler_target(None);
                                }
                            }

                            let won = sim.winner == Some(0);
                            let survived = sim.players[0].alive;
                            let founded = founded_city_id.is_some();
                            let city_survived = founded_city_id.is_some_and(|cid| {
                                sim.cities.get(&cid).is_some_and(|c| c.owner == 0)
                            });
                            let score_ratio = seat0_score_ratio(&sim);
                            let (prod_pt, sci_pt) = seat0_yields(&sim);
                            let cities_owned = sim.player_city_ids(0).len();
                            let end_turn = sim.reported_turn();
                            let p = compute_horizon_payoff(
                                won,
                                survived,
                                city_survived,
                                score_ratio,
                                prod_pt,
                                sci_pt,
                                cities_owned,
                                decision_turn,
                                end_turn,
                                horizon,
                            );
                            repeat_payoffs.push(p);
                            if survived {
                                survived_count += 1;
                            }
                            if won {
                                won_count += 1;
                            }
                            if founded {
                                founded_count += 1;
                            }
                            if city_survived {
                                city_survived_count += 1;
                            }
                            score_ratio_sum += score_ratio;
                            prod_sum += prod_pt;
                            sci_sum += sci_pt;
                            cities_owned_sum += cities_owned;
                            end_turn_sum += u64::from(end_turn);
                        }

                        let r_f = repeats as f64;
                        let (payoff, payoff_std, payoff_spread) =
                            summarize_repeat_payoffs(&repeat_payoffs);
                        outcomes.push(CandidateOutcome {
                            pos: [pos.0, pos.1],
                            role: role.to_string(),
                            heuristic_score: hscore,
                            walk_turns,
                            features: feats.values.to_vec(),
                            survived: survived_count * 2 >= repeats,
                            won: won_count * 2 >= repeats,
                            founded: founded_count * 2 >= repeats,
                            city_survived: city_survived_count * 2 >= repeats,
                            score_ratio: score_ratio_sum / r_f,
                            prod_pt: prod_sum / r_f,
                            sci_pt: sci_sum / r_f,
                            cities_owned: (cities_owned_sum + repeats / 2) / repeats,
                            end_turn: ((end_turn_sum + (repeats as u64 / 2)) / repeats as u64)
                                as u32,
                            payoff,
                            payoff_std,
                            payoff_spread,
                            repeat_payoffs,
                        });
                    }

                    records.push(DecisionRecord {
                        schema: "civvis-city-site-corpus-v1".to_string(),
                        profile: profile.name().to_string(),
                        seed,
                        turn: decision_turn,
                        settler_uid: uid,
                        settler_pos: [settler_pos.0, settler_pos.1],
                        own_cities,
                        horizon,
                        rollout_repeats: repeats,
                        feature_names: FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
                        candidates: outcomes,
                    });
                }
            }
        }
        step_collection_turn(&mut world, &mut seats, cfg, seed);
    }

    records
}

#[allow(clippy::too_many_arguments)]
fn collect_prod_game_decisions(
    phase: ProdPhase,
    profile: DeityProfile,
    seed: u64,
    horizon: u32,
    cfg: &WorldConfig,
    max_decisions: usize,
    max_candidates: usize,
    rollout_repeats: usize,
) -> Vec<ProdDecisionRecord> {
    let repeats = rollout_repeats.max(1);
    let (mut world, mut seats) = build_deity_world(profile, seed, cfg);
    let mut records = Vec::new();
    let mut last_sampled_turn: u32 = 0;

    let turns = phase.turns(world.max_turns);
    let (schema, names) = phase.schema();
    while world.winner.is_none() && world.turn <= *turns.end() && records.len() < max_decisions {
        if world.current == 0
            && world.players[0].alive
            && turns.contains(&world.turn)
            && (last_sampled_turn == 0 || world.turn >= last_sampled_turn.saturating_add(6))
        {
            let idle_cities: Vec<u32> = world
                .player_city_ids(0)
                .into_iter()
                .filter(|cid| world.cities[cid].queue.is_empty())
                .collect();
            if let Some(&cid) = idle_cities.first() {
                let view = world.player_decision_view(0);
                if let Some((scripted_item, candidates)) =
                    phase.probe(&seats[0].inner.ai, &view, cid, max_candidates)
                {
                    let decision_turn = world.turn;
                    last_sampled_turn = decision_turn;
                    let own_cities = world.player_city_ids(0).len();
                    let is_capital = world.cities[&cid].is_capital;
                    let own_cities_before: BTreeSet<u32> =
                        world.player_city_ids(0).into_iter().collect();

                    let mut outcomes = Vec::with_capacity(candidates.len());
                    for cand in candidates {
                        let mut repeat_payoffs = Vec::with_capacity(repeats);
                        let mut survived_count = 0usize;
                        let mut won_count = 0usize;
                        let mut lost_delta_sum = 0i64;
                        let mut score_ratio_sum = 0.0;
                        let mut prod_sum = 0.0;
                        let mut sci_sum = 0.0;
                        let mut cities_owned_sum = 0usize;
                        let mut end_turn_sum = 0u64;

                        for repeat_idx in 0..repeats {
                            let mut sim = clone_world_for_repeat(&world, repeat_idx);
                            let mut sim_seats = clone_seats_for_repeat(&seats, repeat_idx);
                            clear_rollout_rankers(&mut sim_seats[0].inner.ai);
                            sim_seats[0].inner.ai.set_forced_early_prod(Some((
                                cid,
                                decision_turn,
                                cand.item.clone(),
                            )));
                            let stop_turn = (decision_turn + horizon).min(sim.max_turns);
                            while sim.winner.is_none()
                                && sim.turn <= stop_turn
                                && sim.players[0].alive
                            {
                                step_one_turn_for_current(&mut sim, &mut sim_seats);
                            }

                            let won = sim.winner == Some(0);
                            let survived = sim.players[0].alive;
                            let own_after: BTreeSet<u32> =
                                sim.player_city_ids(0).into_iter().collect();
                            let cities_lost_delta = own_cities_before
                                .iter()
                                .filter(|id| !own_after.contains(id))
                                .count() as i32;
                            let score_ratio = seat0_score_ratio(&sim);
                            let (prod_pt, sci_pt) = seat0_yields(&sim);
                            let cities_owned = own_after.len();
                            let end_turn = sim.reported_turn();
                            let p = compute_prod_horizon_payoff(
                                won,
                                survived,
                                cities_lost_delta,
                                score_ratio,
                                prod_pt,
                                sci_pt,
                                cities_owned,
                                decision_turn,
                                end_turn,
                                horizon,
                            );
                            repeat_payoffs.push(p);
                            if survived {
                                survived_count += 1;
                            }
                            if won {
                                won_count += 1;
                            }
                            lost_delta_sum += i64::from(cities_lost_delta);
                            score_ratio_sum += score_ratio;
                            prod_sum += prod_pt;
                            sci_sum += sci_pt;
                            cities_owned_sum += cities_owned;
                            end_turn_sum += u64::from(end_turn);
                        }

                        let r_f = repeats as f64;
                        let (payoff, payoff_std, payoff_spread) =
                            summarize_repeat_payoffs(&repeat_payoffs);
                        outcomes.push(ProdCandidateOutcome {
                            item: format!("{:?}", cand.item),
                            bucket: cand.bucket.to_string(),
                            role: cand.role,
                            heuristic_score: cand.heuristic_score,
                            scripted_rank: cand.scripted_rank,
                            features: cand.features,
                            survived: survived_count * 2 >= repeats,
                            won: won_count * 2 >= repeats,
                            cities_lost_delta: ((lost_delta_sum as f64 / r_f).round()) as i32,
                            score_ratio: score_ratio_sum / r_f,
                            prod_pt: prod_sum / r_f,
                            sci_pt: sci_sum / r_f,
                            cities_owned: (cities_owned_sum + repeats / 2) / repeats,
                            end_turn: ((end_turn_sum + (repeats as u64 / 2)) / repeats as u64)
                                as u32,
                            payoff,
                            payoff_std,
                            payoff_spread,
                            repeat_payoffs,
                        });
                    }

                    records.push(ProdDecisionRecord {
                        schema: schema.to_string(),
                        profile: profile.name().to_string(),
                        seed,
                        turn: decision_turn,
                        city_id: cid,
                        is_capital,
                        own_cities,
                        scripted_item: format!("{scripted_item:?}"),
                        horizon,
                        rollout_repeats: repeats,
                        feature_names: names.iter().map(|s| s.to_string()).collect(),
                        candidates: outcomes,
                    });
                }
            }
        }
        step_collection_turn(&mut world, &mut seats, cfg, seed);
    }

    records
}

#[allow(clippy::too_many_arguments)]
fn collect_war_game_decisions(
    profile: DeityProfile,
    seed: u64,
    horizon: u32,
    cfg: &WorldConfig,
    trigger: WarTrigger,
    max_decisions: usize,
    max_candidates: usize,
    rollout_repeats: usize,
) -> Vec<WarDecisionRecord> {
    let repeats = rollout_repeats.max(1);
    let (mut world, mut seats) = build_deity_world(profile, seed, cfg);
    let max_decision_turn = match trigger {
        WarTrigger::General => match profile {
            DeityProfile::Rhai5Live => 85,
            _ => 170,
        },
        WarTrigger::Declaration => world.max_turns.saturating_sub(20).max(85),
    };
    let mut records = Vec::new();
    let mut last_sampled_turn: u32 = 0;
    let mut staged_non_scripted_samples = 0usize;
    let max_staged_non_scripted = max_decisions.saturating_sub(1).max(1);

    while world.winner.is_none()
        && world.turn <= world.max_turns
        && world.turn <= max_decision_turn
        && records.len() < max_decisions
    {
        if world.current == 0 && world.players[0].alive && world.turn >= 25 {
            let own_cities = world.player_city_ids(0).len();
            if own_cities >= 2 {
                let view = world.player_decision_view(0);
                let legal_targets = AdvancedAi::legal_major_war_targets(&view, 0);
                // Keep targets with at least one explored city so spatial
                // war-readiness features are grounded on the map.
                let explored_targets: Vec<(usize, bool)> = legal_targets
                    .into_iter()
                    .filter(|&(tid, _)| {
                        view.cities
                            .values()
                            .any(|c| c.owner == tid && view.players[0].explored.contains(&c.pos))
                    })
                    .collect();

                if !explored_targets.is_empty() {
                    let scripted_target = seats[0]
                        .inner
                        .ai
                        .probe_scripted_war_declaration(&view, 0)
                        .filter(|tid| explored_targets.iter().any(|&(t, _)| t == *tid));
                    let is_dom =
                        seats[0].inner.ai.victory_target() == Some(VictoryTarget::Domination);

                    let should_sample = match trigger {
                        WarTrigger::General => {
                            let periodic_due = world.turn >= last_sampled_turn.saturating_add(18)
                                && view.military_power(0) >= 35.0;
                            (scripted_target.is_some() && world.turn > last_sampled_turn)
                                || periodic_due
                        }
                        WarTrigger::Declaration => {
                            if scripted_target.is_some() && world.turn > last_sampled_turn {
                                true
                            } else if staged_non_scripted_samples < max_staged_non_scripted
                                && world.turn >= last_sampled_turn.saturating_add(15)
                                && view.military_power(0) >= 120.0
                            {
                                // Sample genuine staged-army / local front-advantage
                                // peace checkpoints alongside scripted declarations so
                                // both war-vs-peace and target-choice contrasts are rich.
                                explored_targets.iter().any(|&(tid, has_cb)| {
                                    let f = extract_war_target_features(
                                        &view, 0, tid, false, is_dom, has_cb,
                                    );
                                    let ln_power = f.values[2];
                                    let ln_front = f.values[3];
                                    let prox = f.values[4];
                                    let staged = f.values[6];
                                    prox >= 0.35
                                        && ((staged >= 0.20
                                            && (ln_power >= -0.35 || ln_front >= 0.25))
                                            || ln_power >= 0.05)
                                })
                            } else {
                                false
                            }
                        }
                    };

                    if should_sample {
                        let decision_turn = world.turn;
                        last_sampled_turn = decision_turn;
                        if scripted_target.is_none() {
                            staged_non_scripted_samples += 1;
                        }

                        // Build candidate list with candidate 0 = scripted expert choice.
                        let mut pool: Vec<(
                            WarDecisionOverride,
                            &'static str,
                            f64,
                            [f64; WAR_FEATURE_COUNT],
                        )> = Vec::new();
                        if let Some(st) = scripted_target {
                            let has_cb = explored_targets
                                .iter()
                                .find(|&&(t, _)| t == st)
                                .is_some_and(|&(_, cb)| cb);
                            let f = extract_war_target_features(&view, 0, st, true, is_dom, has_cb);
                            pool.push((
                                WarDecisionOverride::Declare(st),
                                "expert_war",
                                1.0,
                                f.values,
                            ));
                            let fp = extract_war_peace_features(false);
                            pool.push((WarDecisionOverride::StayAtPeace, "peace", 0.0, fp.values));
                        } else {
                            let fp = extract_war_peace_features(true);
                            pool.push((
                                WarDecisionOverride::StayAtPeace,
                                "expert_peace",
                                1.0,
                                fp.values,
                            ));
                        }

                        // Sort additional legal targets by nearest proximity + power edge.
                        let mut extras: Vec<(usize, bool, [f64; WAR_FEATURE_COUNT])> =
                            explored_targets
                                .iter()
                                .filter(|&&(tid, _)| Some(tid) != scripted_target)
                                .map(|&(tid, has_cb)| {
                                    let f = extract_war_target_features(
                                        &view, 0, tid, false, is_dom, has_cb,
                                    );
                                    (tid, has_cb, f.values)
                                })
                                .collect();
                        extras.sort_by(|a, b| {
                            // Prefer nearer + weaker rivals when truncating to max_candidates.
                            let ka = a.2[4] + 0.5 * a.2[2];
                            let kb = b.2[4] + 0.5 * b.2[2];
                            kb.total_cmp(&ka).then_with(|| a.0.cmp(&b.0))
                        });
                        for (tid, _, vals) in extras {
                            if pool.len() >= max_candidates {
                                break;
                            }
                            pool.push((
                                WarDecisionOverride::Declare(tid),
                                "rival_target",
                                0.0,
                                vals,
                            ));
                        }

                        if pool.len() >= 2 {
                            let own_cities_before: BTreeSet<u32> =
                                world.player_city_ids(0).into_iter().collect();
                            let foreign_owned_before = world
                                .player_city_ids(0)
                                .into_iter()
                                .filter(|cid| world.cities[cid].original_owner != 0)
                                .count()
                                as i32;

                            let mut outcomes = Vec::with_capacity(pool.len());
                            for (choice, role, hscore, feat_vals) in pool {
                                let mut repeat_payoffs = Vec::with_capacity(repeats);
                                let mut survived_count = 0usize;
                                let mut won_count = 0usize;
                                let mut cap_delta_sum = 0i64;
                                let mut lost_delta_sum = 0i64;
                                let mut score_ratio_sum = 0.0;
                                let mut prod_sum = 0.0;
                                let mut sci_sum = 0.0;
                                let mut cities_owned_sum = 0usize;
                                let mut end_turn_sum = 0u64;

                                for repeat_idx in 0..repeats {
                                    let mut sim = clone_world_for_repeat(&world, repeat_idx);
                                    let mut sim_seats = clone_seats_for_repeat(&seats, repeat_idx);
                                    clear_rollout_rankers(&mut sim_seats[0].inner.ai);
                                    sim_seats[0]
                                        .inner
                                        .ai
                                        .set_forced_war_decision(Some((decision_turn, choice)));
                                    let stop_turn = (decision_turn + horizon).min(sim.max_turns);
                                    while sim.winner.is_none()
                                        && sim.turn <= stop_turn
                                        && sim.players[0].alive
                                    {
                                        step_one_turn_for_current(&mut sim, &mut sim_seats);
                                    }

                                    let won = sim.winner == Some(0);
                                    let survived = sim.players[0].alive;
                                    let own_after: BTreeSet<u32> =
                                        sim.player_city_ids(0).into_iter().collect();
                                    let foreign_owned_after = own_after
                                        .iter()
                                        .filter(|cid| sim.cities[cid].original_owner != 0)
                                        .count()
                                        as i32;
                                    let cities_captured_delta =
                                        (foreign_owned_after - foreign_owned_before).max(0);
                                    let cities_lost_delta = own_cities_before
                                        .iter()
                                        .filter(|cid| !own_after.contains(cid))
                                        .count()
                                        as i32;
                                    let score_ratio = seat0_score_ratio(&sim);
                                    let (prod_pt, sci_pt) = seat0_yields(&sim);
                                    let cities_owned = own_after.len();
                                    let end_turn = sim.reported_turn();
                                    let p = compute_war_horizon_payoff(
                                        won,
                                        survived,
                                        cities_captured_delta,
                                        cities_lost_delta,
                                        score_ratio,
                                        prod_pt,
                                        sci_pt,
                                        cities_owned,
                                        decision_turn,
                                        end_turn,
                                        horizon,
                                    );
                                    repeat_payoffs.push(p);
                                    if survived {
                                        survived_count += 1;
                                    }
                                    if won {
                                        won_count += 1;
                                    }
                                    cap_delta_sum += i64::from(cities_captured_delta);
                                    lost_delta_sum += i64::from(cities_lost_delta);
                                    score_ratio_sum += score_ratio;
                                    prod_sum += prod_pt;
                                    sci_sum += sci_pt;
                                    cities_owned_sum += cities_owned;
                                    end_turn_sum += u64::from(end_turn);
                                }

                                let r_f = repeats as f64;
                                let (payoff, payoff_std, payoff_spread) =
                                    summarize_repeat_payoffs(&repeat_payoffs);
                                let (action_str, target_pid) = match choice {
                                    WarDecisionOverride::StayAtPeace => ("peace".to_string(), None),
                                    WarDecisionOverride::Declare(tid) => {
                                        (format!("declare:{tid}"), Some(tid))
                                    }
                                    WarDecisionOverride::ContinueWar(tid) => {
                                        (format!("continue_war:{tid}"), Some(tid))
                                    }
                                    WarDecisionOverride::MakePeace(tid) => {
                                        (format!("make_peace:{tid}"), Some(tid))
                                    }
                                };
                                outcomes.push(WarCandidateOutcome {
                                    action: action_str,
                                    target_pid,
                                    role: role.to_string(),
                                    heuristic_score: hscore,
                                    features: feat_vals.to_vec(),
                                    survived: survived_count * 2 >= repeats,
                                    won: won_count * 2 >= repeats,
                                    cities_captured_delta: ((cap_delta_sum as f64 / r_f).round())
                                        as i32,
                                    cities_lost_delta: ((lost_delta_sum as f64 / r_f).round())
                                        as i32,
                                    score_ratio: score_ratio_sum / r_f,
                                    prod_pt: prod_sum / r_f,
                                    sci_pt: sci_sum / r_f,
                                    cities_owned: (cities_owned_sum + repeats / 2) / repeats,
                                    end_turn: ((end_turn_sum + (repeats as u64 / 2))
                                        / repeats as u64)
                                        as u32,
                                    payoff,
                                    payoff_std,
                                    payoff_spread,
                                    repeat_payoffs,
                                });
                            }

                            records.push(WarDecisionRecord {
                                schema: "civvis-war-decision-corpus-v1".to_string(),
                                profile: profile.name().to_string(),
                                seed,
                                turn: decision_turn,
                                own_cities,
                                scripted_target,
                                trigger: trigger.name().to_string(),
                                horizon,
                                rollout_repeats: repeats,
                                feature_names: WAR_FEATURE_NAMES
                                    .iter()
                                    .map(|s| s.to_string())
                                    .collect(),
                                candidates: outcomes,
                            });
                        }
                    }
                }
            }
        }
        step_collection_turn(&mut world, &mut seats, cfg, seed);
    }

    records
}

#[allow(clippy::too_many_arguments)]
fn collect_peace_game_decisions(
    profile: DeityProfile,
    seed: u64,
    horizon: u32,
    cfg: &WorldConfig,
    max_decisions: usize,
    rollout_repeats: usize,
) -> Vec<WarDecisionRecord> {
    let repeats = rollout_repeats.max(1);
    let (mut world, mut seats) = build_deity_world(profile, seed, cfg);
    let max_decision_turn = world.max_turns.saturating_sub(15).max(85);
    let mut records = Vec::new();
    let mut last_sampled_turn: u32 = 0;

    while world.winner.is_none()
        && world.turn <= world.max_turns
        && world.turn <= max_decision_turn
        && records.len() < max_decisions
    {
        if world.current == 0
            && world.players[0].alive
            && world.turn >= 25
            && (last_sampled_turn == 0 || world.turn >= last_sampled_turn.saturating_add(8))
        {
            let view = world.player_decision_view(0);
            let partners = AdvancedAi::legal_major_peace_partners(&view, 0);
            if let Some(&(rival, incoming_id, incoming_net_gold)) = partners.first() {
                let decision_turn = world.turn;
                last_sampled_turn = decision_turn;
                let own_cities = world.player_city_ids(0).len();
                let scripted_peaces = seats[0].inner.ai.probe_scripted_peace_partners(&view, 0);
                let scripted_makes_peace = scripted_peaces.contains(&rival);
                let target_lane = seats[0].inner.ai.victory_target();
                let is_dom = target_lane == Some(VictoryTarget::Domination);
                let is_peaceful = matches!(
                    target_lane,
                    Some(
                        VictoryTarget::Science
                            | VictoryTarget::Culture
                            | VictoryTarget::Religion
                            | VictoryTarget::Diplomacy
                    )
                );

                let pool: [(
                    WarDecisionOverride,
                    &'static str,
                    f64,
                    [f64; PEACE_TIMING_FEATURE_COUNT],
                ); 2] = if scripted_makes_peace {
                    [
                        (
                            WarDecisionOverride::MakePeace(rival),
                            "expert_peace",
                            1.0,
                            extract_make_peace_features(
                                &view,
                                0,
                                rival,
                                true,
                                is_peaceful,
                                is_dom,
                                incoming_id.is_some(),
                                incoming_net_gold,
                            )
                            .values,
                        ),
                        (
                            WarDecisionOverride::ContinueWar(rival),
                            "continue_war",
                            0.0,
                            extract_continue_war_features(false).values,
                        ),
                    ]
                } else {
                    [
                        (
                            WarDecisionOverride::ContinueWar(rival),
                            "expert_continue",
                            1.0,
                            extract_continue_war_features(true).values,
                        ),
                        (
                            WarDecisionOverride::MakePeace(rival),
                            "peace_offer",
                            0.0,
                            extract_make_peace_features(
                                &view,
                                0,
                                rival,
                                false,
                                is_peaceful,
                                is_dom,
                                incoming_id.is_some(),
                                incoming_net_gold,
                            )
                            .values,
                        ),
                    ]
                };

                let own_cities_before: BTreeSet<u32> =
                    world.player_city_ids(0).into_iter().collect();
                let foreign_owned_before = world
                    .player_city_ids(0)
                    .into_iter()
                    .filter(|cid| world.cities[cid].original_owner != 0)
                    .count() as i32;

                let mut outcomes = Vec::with_capacity(2);
                for (choice, role, hscore, feat_vals) in pool {
                    let mut repeat_payoffs = Vec::with_capacity(repeats);
                    let mut survived_count = 0usize;
                    let mut won_count = 0usize;
                    let mut cap_delta_sum = 0i64;
                    let mut lost_delta_sum = 0i64;
                    let mut score_ratio_sum = 0.0;
                    let mut prod_sum = 0.0;
                    let mut sci_sum = 0.0;
                    let mut cities_owned_sum = 0usize;
                    let mut end_turn_sum = 0u64;

                    for repeat_idx in 0..repeats {
                        let mut sim = clone_world_for_repeat(&world, repeat_idx);
                        let mut sim_seats = clone_seats_for_repeat(&seats, repeat_idx);
                        clear_rollout_rankers(&mut sim_seats[0].inner.ai);
                        sim_seats[0]
                            .inner
                            .ai
                            .set_forced_war_decision(Some((decision_turn, choice)));
                        let stop_turn = (decision_turn + horizon).min(sim.max_turns);
                        while sim.winner.is_none() && sim.turn <= stop_turn && sim.players[0].alive
                        {
                            step_one_turn_for_current(&mut sim, &mut sim_seats);
                        }

                        let won = sim.winner == Some(0);
                        let survived = sim.players[0].alive;
                        let own_after: BTreeSet<u32> = sim.player_city_ids(0).into_iter().collect();
                        let foreign_owned_after = own_after
                            .iter()
                            .filter(|cid| sim.cities[cid].original_owner != 0)
                            .count() as i32;
                        let cities_captured_delta =
                            (foreign_owned_after - foreign_owned_before).max(0);
                        let cities_lost_delta = own_cities_before
                            .iter()
                            .filter(|cid| !own_after.contains(cid))
                            .count() as i32;
                        let score_ratio = seat0_score_ratio(&sim);
                        let (prod_pt, sci_pt) = seat0_yields(&sim);
                        let cities_owned = own_after.len();
                        let end_turn = sim.reported_turn();
                        let p = compute_war_horizon_payoff(
                            won,
                            survived,
                            cities_captured_delta,
                            cities_lost_delta,
                            score_ratio,
                            prod_pt,
                            sci_pt,
                            cities_owned,
                            decision_turn,
                            end_turn,
                            horizon,
                        );
                        repeat_payoffs.push(p);
                        if survived {
                            survived_count += 1;
                        }
                        if won {
                            won_count += 1;
                        }
                        cap_delta_sum += i64::from(cities_captured_delta);
                        lost_delta_sum += i64::from(cities_lost_delta);
                        score_ratio_sum += score_ratio;
                        prod_sum += prod_pt;
                        sci_sum += sci_pt;
                        cities_owned_sum += cities_owned;
                        end_turn_sum += u64::from(end_turn);
                    }

                    let r_f = repeats as f64;
                    let (payoff, payoff_std, payoff_spread) =
                        summarize_repeat_payoffs(&repeat_payoffs);
                    let action_str = match choice {
                        WarDecisionOverride::ContinueWar(tid) => format!("continue_war:{tid}"),
                        WarDecisionOverride::MakePeace(tid) => format!("make_peace:{tid}"),
                        _ => unreachable!(),
                    };
                    outcomes.push(WarCandidateOutcome {
                        action: action_str,
                        target_pid: Some(rival),
                        role: role.to_string(),
                        heuristic_score: hscore,
                        features: feat_vals.to_vec(),
                        survived: survived_count * 2 >= repeats,
                        won: won_count * 2 >= repeats,
                        cities_captured_delta: ((cap_delta_sum as f64 / r_f).round()) as i32,
                        cities_lost_delta: ((lost_delta_sum as f64 / r_f).round()) as i32,
                        score_ratio: score_ratio_sum / r_f,
                        prod_pt: prod_sum / r_f,
                        sci_pt: sci_sum / r_f,
                        cities_owned: (cities_owned_sum + repeats / 2) / repeats,
                        end_turn: ((end_turn_sum + (repeats as u64 / 2)) / repeats as u64) as u32,
                        payoff,
                        payoff_std,
                        payoff_spread,
                        repeat_payoffs,
                    });
                }

                records.push(WarDecisionRecord {
                    schema: "civvis-peace-timing-corpus-v1".to_string(),
                    profile: profile.name().to_string(),
                    seed,
                    turn: decision_turn,
                    own_cities,
                    scripted_target: scripted_makes_peace.then_some(rival),
                    trigger: "active-war".to_string(),
                    horizon,
                    rollout_repeats: repeats,
                    feature_names: PEACE_TIMING_FEATURE_NAMES
                        .iter()
                        .map(|s| s.to_string())
                        .collect(),
                    candidates: outcomes,
                });
            }
        }
        step_collection_turn(&mut world, &mut seats, cfg, seed);
    }

    records
}

fn play_eval_leg(profile: DeityProfile, seed: u64, cfg: &WorldConfig) -> SeatEvalOutcome {
    let (mut world, mut seats) = build_deity_world(profile, seed, cfg);
    let mut alive_t80 = true;
    let mut alive_t100 = true;
    let mut alive_t120 = true;
    let mut t100_production = 0.0;
    let mut cities_lost_t100 = 0u32;
    let mut seen_t80 = false;
    let mut seen_t100 = false;
    let mut seen_t120 = false;
    let mut observed_turn = None;
    let mut known_own_cities: BTreeSet<u32> = BTreeSet::new();
    let mut cities_founded = 0usize;
    let mut cities_taken = 0u32;
    let mut own_wars_opened = 0u32;

    while world.winner.is_none() && world.turn <= world.max_turns {
        if observed_turn != Some(world.turn) {
            observed_turn = Some(world.turn);
            let current_own: BTreeSet<u32> = world.player_city_ids(0).into_iter().collect();
            for &cid in &current_own {
                if !known_own_cities.contains(&cid) {
                    if let Some(city) = world.cities.get(&cid) {
                        if city.original_owner == 0 {
                            cities_founded += 1;
                        } else {
                            cities_taken += 1;
                        }
                    }
                }
            }
            if world.turn <= 100 {
                for &cid in &known_own_cities {
                    if !current_own.contains(&cid) {
                        cities_lost_t100 += 1;
                    }
                }
            }
            known_own_cities = current_own;

            if !seen_t80 && world.turn >= 80 {
                seen_t80 = true;
                alive_t80 = world.players[0].alive;
            }
            if !seen_t100 && world.turn >= 100 {
                seen_t100 = true;
                alive_t100 = world.players[0].alive;
                t100_production = seat0_yields(&world).0;
            }
            if !seen_t120 && world.turn >= 120 {
                seen_t120 = true;
                alive_t120 = world.players[0].alive;
            }
        }
        let is_seat0_turn = world.current == 0;
        let wars_before: BTreeSet<usize> = if is_seat0_turn {
            world
                .players
                .iter()
                .filter(|p| p.id != 0 && p.alive && p.is_major() && world.is_at_war(0, p.id))
                .map(|p| p.id)
                .collect()
        } else {
            BTreeSet::new()
        };
        step_one_turn_for_current(&mut world, &mut seats);
        if is_seat0_turn {
            for p in &world.players {
                if p.id != 0
                    && p.alive
                    && p.is_major()
                    && world.is_at_war(0, p.id)
                    && !wars_before.contains(&p.id)
                {
                    own_wars_opened += 1;
                }
            }
        }
    }

    if !seen_t80 {
        alive_t80 = world.players[0].alive;
    }
    if !seen_t100 {
        alive_t100 = world.players[0].alive;
        t100_production = seat0_yields(&world).0;
    }
    if !seen_t120 {
        alive_t120 = world.players[0].alive;
    }
    let current_own: BTreeSet<u32> = world.player_city_ids(0).into_iter().collect();
    for &cid in &current_own {
        if !known_own_cities.contains(&cid) {
            if let Some(city) = world.cities.get(&cid) {
                if city.original_owner == 0 {
                    cities_founded += 1;
                } else {
                    cities_taken += 1;
                }
            }
        }
    }

    let rival_wars_declared: u32 = seats
        .iter()
        .skip(1)
        .map(|s| s.inner.declared.len() as u32)
        .sum();
    let (ranker_decisions, ranker_overrides) = seats[0].inner.ai.city_site_ranker_stats();
    let (early_prod_ranker_decisions, early_prod_ranker_overrides) =
        seats[0].inner.ai.early_prod_ranker_stats();
    let (mid_late_prod_ranker_decisions, mid_late_prod_ranker_overrides) =
        seats[0].inner.ai.mid_late_prod_ranker_stats();
    let prod_ranker_decisions = early_prod_ranker_decisions + mid_late_prod_ranker_decisions;
    let prod_ranker_overrides = early_prod_ranker_overrides + mid_late_prod_ranker_overrides;
    let (war_ranker_decisions, war_ranker_overrides) =
        seats[0].inner.ai.war_decision_ranker_stats();
    SeatEvalOutcome {
        won: world.winner == Some(0),
        alive_end: world.players[0].alive,
        alive_t80,
        alive_t100,
        alive_t120,
        cities_lost_t100,
        t100_production,
        score_ratio: seat0_score_ratio(&world),
        cities_founded,
        cities_owned_end: world.player_city_ids(0).len(),
        cities_taken,
        rival_wars_declared,
        own_wars_opened,
        end_turn: world.reported_turn(),
        victory_type: world.victory_type.unwrap_or_else(|| "none".to_string()),
        ranker_decisions,
        ranker_overrides,
        early_prod_ranker_decisions,
        early_prod_ranker_overrides,
        mid_late_prod_ranker_decisions,
        mid_late_prod_ranker_overrides,
        prod_ranker_decisions,
        prod_ranker_overrides,
        war_ranker_decisions,
        war_ranker_overrides,
    }
}

/// Exact two-sided binomial sign test p-value for `(wins, losses)` with `p = 0.5`.
fn two_sided_sign_p(wins: usize, losses: usize) -> f64 {
    let n = wins + losses;
    if n == 0 {
        return 1.0;
    }
    let k = wins.min(losses);
    let mut tail = 0.0;
    let mut coeff = 1.0;
    let scale = libm::pow(0.5, n as f64);
    for i in 0..=k {
        if i > 0 {
            coeff *= (n - i + 1) as f64 / i as f64;
        }
        tail += coeff * scale;
    }
    (2.0 * tail).min(1.0)
}

fn run_parallel<T, F>(count: usize, jobs: usize, f: F) -> Vec<T>
where
    T: Send,
    F: Fn(usize) -> T + Sync,
{
    let workers = jobs.max(1).min(count.max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, T)>> = Mutex::new(Vec::with_capacity(count));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if idx >= count {
                    break;
                }
                let value = f(idx);
                results.lock().unwrap().push((idx, value));
            });
        }
    });
    let mut out = results.into_inner().unwrap();
    out.sort_by_key(|(idx, _)| *idx);
    out.into_iter().map(|(_, v)| v).collect()
}

fn flag_str<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn flag_present(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn flag_usize(args: &[String], name: &str, default: usize) -> Result<usize, String> {
    match flag_str(args, name) {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| format!("invalid integer for {name}: {raw:?}")),
        None => Ok(default),
    }
}

fn flag_u64(args: &[String], name: &str, default: u64) -> Result<u64, String> {
    match flag_str(args, name) {
        Some(raw) => raw
            .parse::<u64>()
            .map_err(|_| format!("invalid integer for {name}: {raw:?}")),
        None => Ok(default),
    }
}

fn flag_u32_opt(args: &[String], name: &str) -> Result<Option<u32>, String> {
    match flag_str(args, name) {
        Some(raw) => raw
            .parse::<u32>()
            .map(Some)
            .map_err(|_| format!("invalid integer for {name}: {raw:?}")),
        None => Ok(None),
    }
}

fn flag_usize_opt(args: &[String], name: &str) -> Result<Option<usize>, String> {
    match flag_str(args, name) {
        Some(raw) => raw
            .parse::<usize>()
            .map(Some)
            .map_err(|_| format!("invalid integer for {name}: {raw:?}")),
        None => Ok(None),
    }
}

fn collection_beta(args: &[String]) -> Result<f64, String> {
    let mut positions = args
        .iter()
        .enumerate()
        .filter(|(_, arg)| *arg == "--dagger-beta");
    let Some((i, _)) = positions.next() else {
        return Ok(0.0);
    };
    if positions.next().is_some() {
        return Err("supply --dagger-beta only once".into());
    }
    args.get(i + 1)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|value| (0.0..=1.0).contains(value))
        .ok_or_else(|| "--dagger-beta must be finite and in [0.0, 1.0]".to_string())
}

#[allow(clippy::type_complexity)]
fn load_ranker_flags(
    args: &[String],
) -> Result<
    (
        Option<Arc<CitySiteRanker>>,
        Option<Arc<EarlyProdRanker>>,
        Option<Arc<MidLateProdRanker>>,
        Option<Arc<WarDecisionRanker>>,
        Option<Arc<PeaceTimingRanker>>,
    ),
    String,
> {
    let city_path = flag_str(args, "--city-ranker").or_else(|| flag_str(args, "--ranker"));
    let early_path = flag_str(args, "--early-prod-ranker");
    let mid_late_path = flag_str(args, "--mid-late-prod-ranker");
    let prod_path = flag_str(args, "--prod-ranker");
    let war_path = flag_str(args, "--war-ranker");
    let peace_path = flag_str(args, "--peace-ranker");

    let city_ranker = match city_path {
        Some(p) => Some(Arc::new(CitySiteRanker::load_path(Path::new(p))?)),
        None => None,
    };
    let mut early_prod_ranker = match early_path {
        Some(p) => Some(Arc::new(EarlyProdRanker::load_path(Path::new(p))?)),
        None => None,
    };
    let mut mid_late_prod_ranker = match mid_late_path {
        Some(p) => Some(Arc::new(MidLateProdRanker::load_path(Path::new(p))?)),
        None => None,
    };
    if let Some(p) = prod_path {
        let raw = fs::read_to_string(p).map_err(|err| format!("failed to read {p}: {err}"))?;
        match ProdRanker::parse(&raw)? {
            ProdRanker::Early(r) => {
                if early_prod_ranker.is_some() {
                    return Err(
                        "cannot specify both --early-prod-ranker and an early --prod-ranker".into(),
                    );
                }
                early_prod_ranker = Some(r);
            }
            ProdRanker::MidLate(r) => {
                if mid_late_prod_ranker.is_some() {
                    return Err(
                        "cannot specify both --mid-late-prod-ranker and a mid-late --prod-ranker"
                            .into(),
                    );
                }
                mid_late_prod_ranker = Some(r);
            }
        }
    }
    let war_ranker = match war_path {
        Some(p) => Some(Arc::new(WarDecisionRanker::load_path(Path::new(p))?)),
        None => None,
    };
    let peace_ranker = match peace_path {
        Some(p) => Some(Arc::new(PeaceTimingRanker::load_path(Path::new(p))?)),
        None => None,
    };
    Ok((
        city_ranker,
        early_prod_ranker,
        mid_late_prod_ranker,
        war_ranker,
        peace_ranker,
    ))
}

fn cmd_collect(args: &[String]) -> Result<(), String> {
    let profile =
        DeityProfile::parse(flag_str(args, "--profile").unwrap_or("deity-duel-domination"))?;
    let domain = DecisionDomain::parse(flag_str(args, "--domain").unwrap_or("city-site"))?;
    let trigger = WarTrigger::parse(flag_str(args, "--trigger").unwrap_or("general"))?;
    let games = flag_usize(args, "--games", 24)?;
    let start_seed = flag_u64(args, "--start-seed", 95_000_000)?;
    let turns_override = flag_u32_opt(args, "--turns")?;
    let horizon =
        flag_u32_opt(args, "--horizon")?.unwrap_or_else(|| profile.default_horizon(domain));
    let war_pace_override = flag_u32_opt(args, "--war-pace")?;
    let war_pace_pct = war_pace_override.unwrap_or_else(|| profile.default_war_pace_pct());
    let rival_moods = flag_present(args, "--rival-moods");
    let seat_target_override = flag_str(args, "--seat-target").map(str::to_string);
    let seat_cheat_level_override = flag_usize_opt(args, "--seat-cheat-level")?;
    let max_decisions = flag_usize(args, "--max-decisions-per-game", 4)?;
    let max_candidates = flag_usize(args, "--candidates", domain.default_candidates())?;
    let rollout_repeats = flag_usize(args, "--rollout-repeats", 1)?;
    if rollout_repeats == 0 {
        return Err("--rollout-repeats must be >= 1".to_string());
    }
    let dagger_beta = collection_beta(args)?;
    let (city_ranker, early_prod_ranker, mid_late_prod_ranker, war_ranker, peace_ranker) =
        load_ranker_flags(args)?;
    let jobs = flag_usize(args, "--jobs", 4)?;
    let out_path = PathBuf::from(
        flag_str(args, "--out").ok_or_else(|| "--out PATH.jsonl is required".to_string())?,
    );

    let cfg = WorldConfig {
        turns_override,
        war_pace_override,
        rival_moods,
        seat_target_override,
        seat_cheat_level_override,
        city_ranker,
        early_prod_ranker,
        mid_late_prod_ranker,
        war_ranker,
        peace_ranker,
        dagger_beta,
    };

    let started = Instant::now();
    eprintln!(
        "decision_corpus collect: domain={} profile={} trigger={} war_pace={} moods={} repeats={} games={} seeds={}..{} horizon={} max_decisions={} candidates={} jobs={} dagger_beta={dagger_beta}",
        domain.name(),
        profile.name(),
        trigger.name(),
        war_pace_pct,
        rival_moods,
        rollout_repeats,
        games,
        start_seed,
        start_seed + games.saturating_sub(1) as u64,
        horizon,
        max_decisions,
        max_candidates,
        jobs,
    );

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed creating {}: {e}", parent.display()))?;
        }
    }
    let file = File::create(&out_path)
        .map_err(|e| format!("failed creating {}: {e}", out_path.display()))?;
    let mut writer = BufWriter::new(file);
    let mut total_decisions = 0usize;
    let mut total_candidates = 0usize;
    let mut games_with_decisions = 0usize;
    let mut scripted_war_decisions = 0usize;
    let mut payoff_std_sum = 0.0_f64;

    match domain {
        DecisionDomain::CitySite => {
            let per_game = run_parallel(games, jobs, |i| {
                let seed = start_seed + i as u64;
                collect_game_decisions(
                    profile,
                    seed,
                    horizon,
                    &cfg,
                    max_decisions,
                    max_candidates,
                    rollout_repeats,
                )
            });
            for mut game_records in per_game {
                if !game_records.is_empty() {
                    games_with_decisions += 1;
                }
                game_records.sort_by_key(|r| (r.seed, r.turn, r.settler_uid));
                for record in game_records {
                    debug_assert_eq!(record.feature_names.len(), FEATURE_COUNT);
                    total_decisions += 1;
                    total_candidates += record.candidates.len();
                    payoff_std_sum += record.candidates.iter().map(|c| c.payoff_std).sum::<f64>();
                    serde_json::to_writer(&mut writer, &record)
                        .map_err(|e| format!("serialization failed: {e}"))?;
                    writeln!(writer).map_err(|e| format!("write failed: {e}"))?;
                }
            }
        }
        DecisionDomain::Production(phase) => {
            let per_game = run_parallel(games, jobs, |i| {
                let seed = start_seed + i as u64;
                collect_prod_game_decisions(
                    phase,
                    profile,
                    seed,
                    horizon,
                    &cfg,
                    max_decisions,
                    max_candidates,
                    rollout_repeats,
                )
            });
            for mut game_records in per_game {
                if !game_records.is_empty() {
                    games_with_decisions += 1;
                }
                game_records.sort_by_key(|r| (r.seed, r.turn, r.city_id));
                for record in game_records {
                    debug_assert!(record
                        .candidates
                        .iter()
                        .all(|c| c.features.len() == record.feature_names.len()));
                    total_decisions += 1;
                    total_candidates += record.candidates.len();
                    payoff_std_sum += record.candidates.iter().map(|c| c.payoff_std).sum::<f64>();
                    serde_json::to_writer(&mut writer, &record)
                        .map_err(|e| format!("serialization failed: {e}"))?;
                    writeln!(writer).map_err(|e| format!("write failed: {e}"))?;
                }
            }
        }
        DecisionDomain::WarGoNoGo => {
            let per_game = run_parallel(games, jobs, |i| {
                let seed = start_seed + i as u64;
                collect_war_game_decisions(
                    profile,
                    seed,
                    horizon,
                    &cfg,
                    trigger,
                    max_decisions,
                    max_candidates,
                    rollout_repeats,
                )
            });
            for mut game_records in per_game {
                if !game_records.is_empty() {
                    games_with_decisions += 1;
                }
                game_records.sort_by_key(|r| (r.seed, r.turn));
                for record in game_records {
                    debug_assert_eq!(record.feature_names.len(), WAR_FEATURE_COUNT);
                    if record.scripted_target.is_some() {
                        scripted_war_decisions += 1;
                    }
                    total_decisions += 1;
                    total_candidates += record.candidates.len();
                    payoff_std_sum += record.candidates.iter().map(|c| c.payoff_std).sum::<f64>();
                    serde_json::to_writer(&mut writer, &record)
                        .map_err(|e| format!("serialization failed: {e}"))?;
                    writeln!(writer).map_err(|e| format!("write failed: {e}"))?;
                }
            }
        }
        DecisionDomain::PeaceTiming => {
            let per_game = run_parallel(games, jobs, |i| {
                let seed = start_seed + i as u64;
                collect_peace_game_decisions(
                    profile,
                    seed,
                    horizon,
                    &cfg,
                    max_decisions,
                    rollout_repeats,
                )
            });
            for mut game_records in per_game {
                if !game_records.is_empty() {
                    games_with_decisions += 1;
                }
                game_records.sort_by_key(|r| (r.seed, r.turn));
                for record in game_records {
                    debug_assert_eq!(record.feature_names.len(), PEACE_TIMING_FEATURE_COUNT);
                    if record.scripted_target.is_some() {
                        scripted_war_decisions += 1;
                    }
                    total_decisions += 1;
                    total_candidates += record.candidates.len();
                    payoff_std_sum += record.candidates.iter().map(|c| c.payoff_std).sum::<f64>();
                    serde_json::to_writer(&mut writer, &record)
                        .map_err(|e| format!("serialization failed: {e}"))?;
                    writeln!(writer).map_err(|e| format!("write failed: {e}"))?;
                }
            }
        }
    }
    writer.flush().map_err(|e| format!("flush failed: {e}"))?;

    let mean_std = if total_candidates > 0 {
        payoff_std_sum / total_candidates as f64
    } else {
        0.0
    };
    let war_note = if domain == DecisionDomain::WarGoNoGo {
        format!(
            " scripted_war={}/{} ({:.1}%)",
            scripted_war_decisions,
            total_decisions,
            if total_decisions > 0 {
                scripted_war_decisions as f64 * 100.0 / total_decisions as f64
            } else {
                0.0
            }
        )
    } else {
        String::new()
    };
    println!(
        "collected {} {} decisions ({} candidates, R={}, mean_payoff_std={:.4}{}) across {}/{} {} games in {:.1}s -> {}",
        total_decisions,
        domain.name(),
        total_candidates,
        rollout_repeats,
        mean_std,
        war_note,
        games_with_decisions,
        games,
        profile.name(),
        started.elapsed().as_secs_f64(),
        out_path.display(),
    );
    Ok(())
}

fn cmd_eval(args: &[String]) -> Result<(), String> {
    let profile =
        DeityProfile::parse(flag_str(args, "--profile").unwrap_or("deity-duel-domination"))?;
    let city_ranker_path = flag_str(args, "--city-ranker").or_else(|| flag_str(args, "--ranker"));
    let early_prod_ranker_path = flag_str(args, "--early-prod-ranker");
    let mid_late_prod_ranker_path = flag_str(args, "--mid-late-prod-ranker");
    let prod_ranker_path = flag_str(args, "--prod-ranker");
    let war_ranker_path = flag_str(args, "--war-ranker");
    let peace_ranker_path = flag_str(args, "--peace-ranker");
    let baseline_only = flag_present(args, "--baseline-only");
    let (city_ranker, early_prod_ranker, mid_late_prod_ranker, war_ranker, peace_ranker) =
        load_ranker_flags(args)?;
    if city_ranker.is_none()
        && early_prod_ranker.is_none()
        && mid_late_prod_ranker.is_none()
        && war_ranker.is_none()
        && peace_ranker.is_none()
        && !baseline_only
    {
        return Err(
            "supply --city-ranker/--ranker, --early-prod-ranker, --mid-late-prod-ranker, --prod-ranker, --war-ranker, --peace-ranker PATH.json, or --baseline-only"
                .to_string(),
        );
    }

    let games = flag_usize(args, "--games", 48)?;
    let start_seed = flag_u64(args, "--start-seed", 96_000_000)?;
    let turns_override = flag_u32_opt(args, "--turns")?;
    let war_pace_override = flag_u32_opt(args, "--war-pace")?;
    let rival_moods = flag_present(args, "--rival-moods");
    let war_pace_pct = war_pace_override.unwrap_or_else(|| profile.default_war_pace_pct());
    let jobs = flag_usize(args, "--jobs", 4)?;
    let json_out = flag_str(args, "--json").map(PathBuf::from);
    let turns = turns_override.unwrap_or_else(|| profile.default_turns());

    let ctrl_cfg = WorldConfig {
        turns_override,
        war_pace_override,
        rival_moods,
        seat_target_override: None,
        seat_cheat_level_override: None,
        city_ranker: None,
        early_prod_ranker: None,
        mid_late_prod_ranker: None,
        war_ranker: None,
        peace_ranker: None,
        dagger_beta: 0.0,
    };
    let treat_cfg = WorldConfig {
        city_ranker,
        early_prod_ranker,
        mid_late_prod_ranker,
        war_ranker,
        peace_ranker,
        ..ctrl_cfg.clone()
    };

    let started = Instant::now();
    eprintln!(
        "decision_corpus eval: profile={} war_pace={} moods={} games={} seeds={}..{} turns={} jobs={} city={:?} early_prod={:?} mid_late_prod={:?} prod={:?} war={:?} peace={:?}",
        profile.name(),
        war_pace_pct,
        rival_moods,
        games,
        start_seed,
        start_seed + games.saturating_sub(1) as u64,
        turns,
        jobs,
        city_ranker_path,
        early_prod_ranker_path,
        mid_late_prod_ranker_path,
        prod_ranker_path,
        war_ranker_path,
        peace_ranker_path,
    );

    let rows = run_parallel(games, jobs, |i| {
        let seed = start_seed + i as u64;
        let control = play_eval_leg(profile, seed, &ctrl_cfg);
        let treatment = if baseline_only {
            control.clone()
        } else {
            play_eval_leg(profile, seed, &treat_cfg)
        };
        PairEvalRow {
            seed,
            control,
            treatment,
        }
    });

    let n = rows.len().max(1) as f64;
    let control_wins = rows.iter().filter(|r| r.control.won).count();
    let treatment_wins = rows.iter().filter(|r| r.treatment.won).count();
    let map_wins_treatment = rows
        .iter()
        .filter(|r| r.treatment.won && !r.control.won)
        .count();
    let map_wins_control = rows
        .iter()
        .filter(|r| r.control.won && !r.treatment.won)
        .count();
    let map_ties = rows.len() - map_wins_treatment - map_wins_control;
    let sign_p = two_sided_sign_p(map_wins_treatment, map_wins_control);

    let mean = |f: fn(&SeatEvalOutcome) -> f64, treat: bool| -> f64 {
        rows.iter()
            .map(|r| f(if treat { &r.treatment } else { &r.control }))
            .sum::<f64>()
            / n
    };

    let diffs: Vec<f64> = rows
        .iter()
        .map(|r| r.treatment.score_ratio - r.control.score_ratio)
        .collect();
    let mean_diff = diffs.iter().sum::<f64>() / n;
    let var_diff = if rows.len() > 1 {
        diffs
            .iter()
            .map(|d| (d - mean_diff) * (d - mean_diff))
            .sum::<f64>()
            / (rows.len() - 1) as f64
    } else {
        0.0
    };
    let se_diff = (var_diff / n).sqrt();
    let score_ratio_z = if se_diff > 1e-12 {
        mean_diff / se_diff
    } else {
        0.0
    };

    let total_ranker_decisions: u64 = rows.iter().map(|r| r.treatment.ranker_decisions).sum();
    let total_ranker_overrides: u64 = rows.iter().map(|r| r.treatment.ranker_overrides).sum();
    let total_prod_ranker_decisions: u64 =
        rows.iter().map(|r| r.treatment.prod_ranker_decisions).sum();
    let total_prod_ranker_overrides: u64 =
        rows.iter().map(|r| r.treatment.prod_ranker_overrides).sum();
    let total_war_ranker_decisions: u64 =
        rows.iter().map(|r| r.treatment.war_ranker_decisions).sum();
    let total_war_ranker_overrides: u64 =
        rows.iter().map(|r| r.treatment.war_ranker_overrides).sum();
    let changed_games = rows
        .iter()
        .filter(|r| {
            r.treatment.won != r.control.won
                || (r.treatment.score_ratio - r.control.score_ratio).abs() > 1e-9
                || r.treatment.end_turn != r.control.end_turn
                || r.treatment.cities_founded != r.control.cities_founded
                || r.treatment.cities_lost_t100 != r.control.cities_lost_t100
                || (r.treatment.t100_production - r.control.t100_production).abs() > 1e-9
                || r.treatment.own_wars_opened != r.control.own_wars_opened
        })
        .count();

    let summary = EvalSummary {
        profile: profile.name().to_string(),
        war_pace_pct,
        city_ranker_path: city_ranker_path.map(str::to_string),
        early_prod_ranker_path: early_prod_ranker_path.map(str::to_string),
        mid_late_prod_ranker_path: mid_late_prod_ranker_path.map(str::to_string),
        prod_ranker_path: prod_ranker_path.map(str::to_string),
        war_ranker_path: war_ranker_path.map(str::to_string),
        peace_ranker_path: peace_ranker_path.map(str::to_string),
        games: rows.len(),
        start_seed,
        turns,
        control_wins,
        treatment_wins,
        win_diff_pp: (treatment_wins as f64 - control_wins as f64) * 100.0 / n,
        map_wins_treatment,
        map_ties,
        map_wins_control,
        sign_p_value: sign_p,
        control_alive_t80_pp: mean(|o| if o.alive_t80 { 100.0 } else { 0.0 }, false),
        treatment_alive_t80_pp: mean(|o| if o.alive_t80 { 100.0 } else { 0.0 }, true),
        control_alive_t100_pp: mean(|o| if o.alive_t100 { 100.0 } else { 0.0 }, false),
        treatment_alive_t100_pp: mean(|o| if o.alive_t100 { 100.0 } else { 0.0 }, true),
        control_alive_t120_pp: mean(|o| if o.alive_t120 { 100.0 } else { 0.0 }, false),
        treatment_alive_t120_pp: mean(|o| if o.alive_t120 { 100.0 } else { 0.0 }, true),
        control_cities_lost_t100: mean(|o| o.cities_lost_t100 as f64, false),
        treatment_cities_lost_t100: mean(|o| o.cities_lost_t100 as f64, true),
        control_t100_prod: mean(|o| o.t100_production, false),
        treatment_t100_prod: mean(|o| o.t100_production, true),
        control_score_ratio: mean(|o| o.score_ratio, false),
        treatment_score_ratio: mean(|o| o.score_ratio, true),
        score_ratio_diff: mean_diff,
        score_ratio_z,
        control_cities_founded: mean(|o| o.cities_founded as f64, false),
        treatment_cities_founded: mean(|o| o.cities_founded as f64, true),
        control_cities_taken: mean(|o| o.cities_taken as f64, false),
        treatment_cities_taken: mean(|o| o.cities_taken as f64, true),
        control_rival_wars_declared: mean(|o| o.rival_wars_declared as f64, false),
        treatment_rival_wars_declared: mean(|o| o.rival_wars_declared as f64, true),
        control_own_wars_opened: mean(|o| o.own_wars_opened as f64, false),
        treatment_own_wars_opened: mean(|o| o.own_wars_opened as f64, true),
        total_ranker_decisions,
        total_ranker_overrides,
        total_prod_ranker_decisions,
        total_prod_ranker_overrides,
        total_war_ranker_decisions,
        total_war_ranker_overrides,
        changed_games,
        elapsed_sec: started.elapsed().as_secs_f64(),
        rows,
    };

    println!(
        "paired Deity eval [{} @ war_pace={}] ({} unseen maps, seeds {}..{}, {:.1}s):",
        summary.profile,
        summary.war_pace_pct,
        summary.games,
        start_seed,
        start_seed + summary.games.saturating_sub(1) as u64,
        summary.elapsed_sec,
    );
    println!(
        "  wins:           treatment={}/{} ({:.1}%) vs control={}/{} ({:.1}%)  delta={:+.1} pp  pairs(W/T/L)={}/{}/{}  sign_p={:.4}",
        summary.treatment_wins,
        summary.games,
        summary.treatment_wins as f64 * 100.0 / n,
        summary.control_wins,
        summary.games,
        summary.control_wins as f64 * 100.0 / n,
        summary.win_diff_pp,
        summary.map_wins_treatment,
        summary.map_ties,
        summary.map_wins_control,
        summary.sign_p_value,
    );
    println!(
        "  alive t80/100/120: treatment={:.1}% / {:.1}% / {:.1}% vs control={:.1}% / {:.1}% / {:.1}%",
        summary.treatment_alive_t80_pp,
        summary.treatment_alive_t100_pp,
        summary.treatment_alive_t120_pp,
        summary.control_alive_t80_pp,
        summary.control_alive_t100_pp,
        summary.control_alive_t120_pp,
    );
    println!(
        "  cities_lost100: treatment={:.2} vs control={:.2}  (delta={:+.2})",
        summary.treatment_cities_lost_t100,
        summary.control_cities_lost_t100,
        summary.treatment_cities_lost_t100 - summary.control_cities_lost_t100,
    );
    println!(
        "  t100_prod:      treatment={:.1} vs control={:.1}  (delta={:+.1})",
        summary.treatment_t100_prod,
        summary.control_t100_prod,
        summary.treatment_t100_prod - summary.control_t100_prod,
    );
    println!(
        "  score_ratio:    treatment={:.3}x vs control={:.3}x  (delta={:+.4}, z={:+.2})",
        summary.treatment_score_ratio,
        summary.control_score_ratio,
        summary.score_ratio_diff,
        summary.score_ratio_z,
    );
    println!(
        "  cities founded: treatment={:.2} vs control={:.2} | taken: {:.2} vs {:.2}",
        summary.treatment_cities_founded,
        summary.control_cities_founded,
        summary.treatment_cities_taken,
        summary.control_cities_taken,
    );
    println!(
        "  wars (rival/own): treatment={:.2}/{:.2} vs control={:.2}/{:.2}",
        summary.treatment_rival_wars_declared,
        summary.treatment_own_wars_opened,
        summary.control_rival_wars_declared,
        summary.control_own_wars_opened,
    );
    if summary.total_ranker_decisions > 0 || summary.city_ranker_path.is_some() {
        println!(
            "  city ranker:    decisions={} overrides={} ({:.1}%) changed_games={}/{}",
            summary.total_ranker_decisions,
            summary.total_ranker_overrides,
            if summary.total_ranker_decisions > 0 {
                summary.total_ranker_overrides as f64 * 100.0
                    / summary.total_ranker_decisions as f64
            } else {
                0.0
            },
            summary.changed_games,
            summary.games,
        );
    }
    if summary.total_prod_ranker_decisions > 0
        || summary.prod_ranker_path.is_some()
        || summary.early_prod_ranker_path.is_some()
        || summary.mid_late_prod_ranker_path.is_some()
    {
        println!(
            "  prod ranker:    decisions={} overrides={} ({:.1}%) changed_games={}/{}",
            summary.total_prod_ranker_decisions,
            summary.total_prod_ranker_overrides,
            if summary.total_prod_ranker_decisions > 0 {
                summary.total_prod_ranker_overrides as f64 * 100.0
                    / summary.total_prod_ranker_decisions as f64
            } else {
                0.0
            },
            summary.changed_games,
            summary.games,
        );
    }
    if summary.total_war_ranker_decisions > 0
        || summary.war_ranker_path.is_some()
        || summary.peace_ranker_path.is_some()
    {
        println!(
            "  war ranker:     decisions={} overrides={} ({:.1}%) changed_games={}/{}",
            summary.total_war_ranker_decisions,
            summary.total_war_ranker_overrides,
            if summary.total_war_ranker_decisions > 0 {
                summary.total_war_ranker_overrides as f64 * 100.0
                    / summary.total_war_ranker_decisions as f64
            } else {
                0.0
            },
            summary.changed_games,
            summary.games,
        );
    }

    if let Some(path) = json_out {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed creating {}: {e}", parent.display()))?;
            }
        }
        let body = serde_json::to_string_pretty(&summary)
            .map_err(|e| format!("JSON serialize failed: {e}"))?;
        fs::write(&path, body).map_err(|e| format!("failed writing {}: {e}", path.display()))?;
        println!("  wrote {}", path.display());
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("collect") => cmd_collect(&args[1..]),
        Some("eval") => cmd_eval(&args[1..]),
        _ => Err(
            "usage: decision_corpus <collect|eval> --profile <rhai-5-live|deity-no-diplo-religion|deity-duel-domination|deity-domination-active> [--domain city-site|early-prod-queue|mid-late-prod-queue|war-go-no-go|peace-timing] [--dagger-beta B] [--trigger general|declaration] [--rollout-repeats R] ..."
                .to_string(),
        ),
    };
    if let Err(err) = result {
        eprintln!("error: {err}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_phases_match_the_runtime_turn_boundary_and_model_schema() {
        for (domain, phase, schema, width) in [
            (
                "early-prod-queue",
                ProdPhase::Early,
                EARLY_PROD_RANKER_SCHEMA,
                32,
            ),
            (
                "mid-late-prod-queue",
                ProdPhase::MidLate,
                MID_LATE_PROD_RANKER_SCHEMA,
                28,
            ),
        ] {
            let parsed = DecisionDomain::parse(domain).unwrap();
            assert_eq!(parsed, DecisionDomain::Production(phase));
            assert_eq!(parsed.name(), domain);
            assert_eq!(phase.turns(120).contains(&60), phase == ProdPhase::Early);
            assert_eq!(phase.turns(120).contains(&61), phase == ProdPhase::MidLate);
            let (corpus, names) = phase.schema();
            assert_eq!(corpus, schema.replace("ranker-v2", "corpus-v1"));
            assert_eq!(names.len(), width);
            let mut artifact = serde_json::json!({
                "schema": schema, "feature_names": names, "weights": vec![0.0; width],
                "feature_means": vec![0.0; width], "feature_stds": vec![1.0; width],
                "temperature": 1.0, "min_margin": 0.2, "horizon_turns": 25,
            });
            let ranker = ProdRanker::parse(&artifact.to_string()).unwrap();
            assert_eq!(
                matches!(ranker, ProdRanker::MidLate(_)),
                phase == ProdPhase::MidLate
            );
            artifact.as_object_mut().unwrap().remove("min_margin");
            assert!(ProdRanker::parse(&artifact.to_string()).is_err());
        }
    }

    #[test]
    fn profiles_domains_triggers_and_sign_test_are_exact() {
        assert_eq!(
            DeityProfile::parse("rhai-5-live").unwrap(),
            DeityProfile::Rhai5Live
        );
        assert_eq!(
            DeityProfile::parse("deity-domination-active").unwrap(),
            DeityProfile::DeityDominationActive
        );
        assert_eq!(DeityProfile::Rhai5Live.default_war_pace_pct(), 560);
        assert_eq!(
            DeityProfile::DeityNoDiploReligion.default_war_pace_pct(),
            100
        );
        assert_eq!(
            DeityProfile::DeityDuelDomination.default_war_pace_pct(),
            1500
        );
        assert_eq!(
            DecisionDomain::parse("city-site").unwrap(),
            DecisionDomain::CitySite
        );
        assert_eq!(
            DecisionDomain::parse("early-prod-queue").unwrap(),
            DecisionDomain::Production(ProdPhase::Early)
        );
        assert_eq!(
            DecisionDomain::parse("war-go-no-go").unwrap(),
            DecisionDomain::WarGoNoGo
        );
        assert_eq!(WarTrigger::parse("general").unwrap(), WarTrigger::General);
        assert_eq!(
            WarTrigger::parse("declaration").unwrap(),
            WarTrigger::Declaration
        );
        assert!(DeityProfile::parse("bogus").is_err());
        assert!(DecisionDomain::parse("bogus").is_err());
        assert!(WarTrigger::parse("bogus").is_err());

        assert!((two_sided_sign_p(0, 0) - 1.0).abs() < 1e-12);
        assert!((two_sided_sign_p(5, 5) - 1.0).abs() < 1e-12);
        assert!((two_sided_sign_p(10, 0) - (2.0 / 1024.0)).abs() < 1e-12);
    }

    #[test]
    fn rhai_live_world_carries_calibrated_10176_options() {
        let cfg = WorldConfig::default();
        let (world, seats) = build_deity_world(DeityProfile::Rhai5Live, 95_210_001, &cfg);
        assert_eq!(world.ai_luxury_sale_pct, Some(RHAI_LIVE_LUXURY_SALE_PCT));
        assert_eq!(world.ai_yield_curve, Some(RivalYieldCurve::of_rhai()));
        assert!(world.native_competitions);
        let pace = seats[1].inner.pace.as_ref().expect("rival pace");
        assert_eq!(pace.pct, 560);
        assert!(pace.live_army);
        assert_eq!(pace.peace_rate, Some(RHAI_LIVE_PEACE_RATE));
        assert!(!pace.moods);

        let repeat0 = clone_seats_for_repeat(&seats, 0);
        assert_eq!(
            repeat0[1].inner.pace.as_ref().unwrap().seed,
            pace.seed,
            "repeat 0 must stay bit-identical"
        );
        let repeat2 = clone_seats_for_repeat(&seats, 2);
        assert_ne!(repeat2[1].inner.pace.as_ref().unwrap().seed, pace.seed);
        assert_ne!(
            repeat2[1].host.as_ref().unwrap().seed,
            seats[1].host.as_ref().unwrap().seed
        );
    }

    #[test]
    fn a_repeat_rolls_its_own_dice_and_its_candidates_share_them() {
        let (world, _) = build_deity_world(
            DeityProfile::DeityNoDiploReligion,
            95_210_002,
            &WorldConfig::default(),
        );
        let dice = |repeat| {
            let mut sim = clone_world_for_repeat(&world, repeat);
            [(); 4].map(|()| sim.rng.next_u64())
        };
        let mut own = world.rng.clone();
        assert_eq!(dice(0), [(); 4].map(|()| own.next_u64()));
        assert_eq!(dice(1), dice(1), "two candidates of one repeat");
        assert_ne!(dice(1), dice(0));
        assert_ne!(dice(1), dice(2));
    }

    #[test]
    fn summarize_repeat_payoffs_is_exact_for_r1_and_r3() {
        let (m1, s1, sp1) = summarize_repeat_payoffs(&[0.75]);
        assert!((m1 - 0.75).abs() < 1e-12);
        assert_eq!(s1, 0.0);
        assert_eq!(sp1, 0.0);

        let (m3, s3, sp3) = summarize_repeat_payoffs(&[0.2, 0.5, 0.8]);
        assert!((m3 - 0.5).abs() < 1e-12);
        assert!((sp3 - 0.6).abs() < 1e-12);
        assert!((s3 - (0.06_f64).sqrt()).abs() < 1e-12);
    }

    #[test]
    fn horizon_payoffs_order_win_above_survival_above_elimination() {
        let win = compute_horizon_payoff(true, true, true, 1.2, 80.0, 50.0, 5, 10, 50, 40);
        let alive = compute_horizon_payoff(false, true, true, 0.8, 60.0, 40.0, 4, 10, 50, 40);
        let lost_city = compute_horizon_payoff(false, true, false, 0.8, 60.0, 40.0, 4, 10, 50, 40);
        let dead_late = compute_horizon_payoff(false, false, false, 0.0, 0.0, 0.0, 0, 10, 45, 40);
        let dead_early = compute_horizon_payoff(false, false, false, 0.0, 0.0, 0.0, 0, 10, 15, 40);

        assert!(win > alive);
        assert!(alive > lost_city);
        assert!(lost_city > dead_late);
        assert!(dead_late > dead_early);

        let prod_win = compute_prod_horizon_payoff(true, true, 0, 1.0, 60.0, 35.0, 4, 10, 50, 40);
        let prod_clean =
            compute_prod_horizon_payoff(false, true, 0, 0.7, 50.0, 30.0, 4, 10, 50, 40);
        let prod_lost_city =
            compute_prod_horizon_payoff(false, true, 1, 0.7, 50.0, 30.0, 3, 10, 50, 40);
        let prod_dead = compute_prod_horizon_payoff(false, false, 2, 0.0, 0.0, 0.0, 0, 10, 35, 40);
        assert!(prod_win > prod_clean);
        assert!(prod_clean > prod_lost_city);
        assert!(prod_lost_city > prod_dead);

        let war_win = compute_war_horizon_payoff(true, true, 2, 0, 1.2, 80.0, 50.0, 6, 40, 80, 40);
        let war_capture =
            compute_war_horizon_payoff(false, true, 2, 0, 0.9, 60.0, 40.0, 5, 40, 80, 40);
        let war_lost =
            compute_war_horizon_payoff(false, true, 0, 2, 0.9, 60.0, 40.0, 3, 40, 80, 40);
        let war_dead = compute_war_horizon_payoff(false, false, 0, 3, 0.0, 0.0, 0.0, 0, 40, 70, 40);
        assert!(war_win > war_capture);
        assert!(war_capture > war_lost);
        assert!(war_lost > war_dead);
    }

    #[test]
    fn collection_beta_rejects_missing_ambiguous_and_out_of_range_values() {
        let flag = "--dagger-beta".to_owned();
        assert_eq!(collection_beta(&[]).unwrap(), 0.0);
        assert_eq!(collection_beta(&[flag.clone(), "0.5".into()]).unwrap(), 0.5);
        assert!(collection_beta(std::slice::from_ref(&flag)).is_err());
        for raw in ["NaN", "inf", "-0.1", "1.1", "--other"] {
            assert!(collection_beta(&[flag.clone(), raw.into()]).is_err());
        }
        assert!(collection_beta(&[flag.clone(), "1".into(), flag, "0".into()]).is_err());
    }

    #[test]
    fn dual_prod_peace_and_dagger_schedule_work_simultaneously() {
        assert_eq!(
            DecisionDomain::parse("peace-timing").unwrap(),
            DecisionDomain::PeaceTiming
        );
        let early = Arc::new(EarlyProdRanker {
            schema: EARLY_PROD_RANKER_SCHEMA.into(),
            feature_names: EARLY_PROD_FEATURE_NAMES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            feature_means: vec![0.0; EARLY_PROD_FEATURE_NAMES.len()],
            feature_stds: vec![1.0; EARLY_PROD_FEATURE_NAMES.len()],
            weights: vec![0.0; EARLY_PROD_FEATURE_NAMES.len()],
            bias: 0.0,
            temperature: 1.0,
            min_margin: 0.25,
            horizon_turns: 25,
        });
        let mid_late = Arc::new(MidLateProdRanker {
            schema: MID_LATE_PROD_RANKER_SCHEMA.into(),
            feature_names: MID_LATE_PROD_FEATURE_NAMES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            feature_means: vec![0.0; MID_LATE_PROD_FEATURE_NAMES.len()],
            feature_stds: vec![1.0; MID_LATE_PROD_FEATURE_NAMES.len()],
            weights: vec![0.0; MID_LATE_PROD_FEATURE_NAMES.len()],
            bias: 0.0,
            temperature: 1.0,
            min_margin: 0.25,
            horizon_turns: 25,
        });
        let peace = Arc::new(PeaceTimingRanker {
            schema: civvis::ai::decision_ranker::PEACE_TIMING_RANKER_SCHEMA.into(),
            feature_names: PEACE_TIMING_FEATURE_NAMES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            feature_means: vec![0.0; PEACE_TIMING_FEATURE_COUNT],
            feature_stds: vec![1.0; PEACE_TIMING_FEATURE_COUNT],
            weights: vec![0.0; PEACE_TIMING_FEATURE_COUNT],
            bias: 0.0,
            temperature: 1.0,
            min_margin: 0.25,
        });

        let mut cfg = WorldConfig {
            early_prod_ranker: Some(early),
            mid_late_prod_ranker: Some(mid_late),
            peace_ranker: Some(peace),
            dagger_beta: 0.5,
            ..WorldConfig::default()
        };
        let schedule = |seed| {
            (1..=100)
                .map(|turn| cfg.use_rankers_on_turn(seed, turn))
                .collect::<Vec<_>>()
        };
        let first = schedule(95_000_001);
        assert_eq!(first, schedule(95_000_001));
        assert_ne!(first, schedule(95_000_002));
        let attached = first.iter().filter(|&&draw| draw).count();
        assert!(
            (30..=70).contains(&attached),
            "{attached}/100 learned turns"
        );
        cfg.dagger_beta = 1.0;
        assert!(!(1..=100).any(|turn| cfg.use_rankers_on_turn(95_000_001, turn)));
        cfg.dagger_beta = 0.0;
        assert!((1..=100).all(|turn| cfg.use_rankers_on_turn(95_000_001, turn)));
        assert!(!WorldConfig::default().use_rankers_on_turn(95_000_001, 1));
        let (_world, seats) = build_deity_world(DeityProfile::Rhai5Live, 95_000_001, &cfg);
        assert_eq!(seats[0].inner.ai.early_prod_ranker_stats(), (0, 0));
        assert_eq!(seats[0].inner.ai.mid_late_prod_ranker_stats(), (0, 0));
        assert_eq!(seats[0].inner.ai.war_decision_ranker_stats(), (0, 0));
    }
}
