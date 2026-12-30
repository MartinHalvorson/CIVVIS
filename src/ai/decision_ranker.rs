//! Fog-honest decision rankers and bounded-horizon payoff evaluators.
//!
//! Covers three strictly fog-honest decision domains:
//!
//! 1. **City-site selection (`CitySiteRanker`)**: extracts 26 fog-honest
//!    features (`FEATURE_COUNT`) for any legal settleable plot using explored
//!    tiles, currently visible units (`unit_visible_to`), visible resources
//!    (`resource_visible_to`), explored rival cities (with remembered population
//!    under fog), own empire state, and a deterministic, allocation-free 40-turn
//!    analytical city-growth horizon forecast (`bounded_city_horizon_payoff`).
//!    Supports both legacy v1 pairwise gating (`"civvis-city-site-ranker-v1"`)
//!    and pool-size-calibrated v2 listwise Plackett-Luce softmax margin gating
//!    (`"civvis-city-site-ranker-v2"`, `P_softmax(best) - P_softmax(expert) >= min_margin`).
//! 2. **War go/no-go & target choice (`WarDecisionRanker`)**: extracts 24
//!    fog-honest war-readiness and target-choice features (`WAR_FEATURE_COUNT`)
//!    for staying at peace vs declaring war on each legal major rival target,
//!    scored via pool-size-calibrated listwise softmax margin gating
//!    (`"civvis-war-decision-ranker-v2"`).
//! 3. **Early production queue (`EarlyProdRanker`, turns 1–60)**: extracts 32
//!    fog-honest city, empire, defensive, and strategic-bucket interaction
//!    features (`EARLY_PROD_FEATURE_COUNT`) across Settler, Military, Walls,
//!    District, Building, and Civilian candidates, scored via pool-size-calibrated
//!    listwise softmax margin gating (`"civvis-early-prod-ranker-v2"`).
//! 4. **Mid/late production queue (`MidLateProdRanker`, turns 61+)**: extracts
//!    28 fog-honest victory-clock, Space Race, chop/trade infrastructure, and
//!    threat interaction features (`MID_LATE_PROD_FEATURE_COUNT`) across
//!    VictoryProject, District, Building, Military, Civilian, and
//!    WonderOrDefense candidates, scored via pool-size-calibrated listwise
//!    Plackett-Luce softmax margin gating (`"civvis-mid-late-prod-ranker-v2"`).
//!
//! Artifacts are produced by `tools/train_decision_ranker.py`. Malformed,
//! non-finite, or feature-mismatched artifacts fail closed, and weak margins
//! abstain in favor of the scripted `AdvancedAi` heuristic.
//!
//! Production `AdvancedAi` leaves all rankers unset (`None`) unless empirically
//! promoted on unseen Deity seeds; offline evaluation and counterfactual corpus
//! collection attach them explicitly through `AdvancedAi::set_city_site_ranker`,
//! `AdvancedAi::set_war_decision_ranker`, `AdvancedAi::set_early_prod_ranker`,
//! and `AdvancedAi::set_mid_late_prod_ranker`.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::game::{effective_strength, Game, Item};
use crate::Pos;

/// Legacy v1 JSON schema (pairwise max-sibling probability gating).
pub const CITY_SITE_RANKER_SCHEMA_V1: &str = "civvis-city-site-ranker-v1";

/// Listwise v2 JSON schema (Plackett-Luce full-pool softmax margin gating).
pub const CITY_SITE_RANKER_SCHEMA_V2: &str = "civvis-city-site-ranker-v2";

/// Current canonical city-site ranker schema shared with `tools/train_decision_ranker.py`.
pub const CITY_SITE_RANKER_SCHEMA: &str = CITY_SITE_RANKER_SCHEMA_V2;

/// Canonical war go/no-go & target-choice ranker schema shared with `tools/train_decision_ranker.py`.
pub const WAR_DECISION_RANKER_SCHEMA: &str = "civvis-war-decision-ranker-v2";

/// Canonical early production queue ranker schema shared with `tools/train_decision_ranker.py`.
pub const EARLY_PROD_RANKER_SCHEMA: &str = "civvis-early-prod-ranker-v2";

/// Canonical mid/late production queue ranker schema shared with `tools/train_decision_ranker.py`.
pub const MID_LATE_PROD_RANKER_SCHEMA: &str = "civvis-mid-late-prod-ranker-v2";

/// Canonical active-war peace-timing ranker schema shared with `tools/train_decision_ranker.py`.
pub const PEACE_TIMING_RANKER_SCHEMA: &str = "civvis-peace-timing-ranker-v2";

/// Inclusive upper raw turn bound for the early production queue domain (`1..=60`).
pub const EARLY_PROD_MAX_TURN: u32 = 60;

/// Inclusive lower raw turn bound for the mid/late production queue domain (`61..`).
pub const MID_LATE_PROD_MIN_TURN: u32 = EARLY_PROD_MAX_TURN + 1;

/// Stack-allocated pool limit for allocation-free softmax ranking on the hot path.
const STACK_POOL_CAP: usize = 64;

/// Analytical lookahead horizon (in turns) for [`bounded_city_horizon_payoff`].
pub const HORIZON_TURNS: usize = 40;

/// Number of fog-honest features per candidate city site.
pub const FEATURE_COUNT: usize = 26;

/// Canonical feature names in exact vector order. Every loaded ranker artifact
/// must match this list verbatim so feature drift fails closed at load time.
pub const FEATURE_NAMES: [&str; FEATURE_COUNT] = [
    "heuristic_score",
    "horizon_payoff",
    "center_food",
    "center_prod",
    "ring1_top3_food",
    "ring1_top3_prod",
    "ring2_top6_yield",
    "fresh_water",
    "is_coastal",
    "on_hills",
    "river_edges",
    "rough_ring1_share",
    "shield_ring1_share",
    "best_campus_adj",
    "best_iz_adj",
    "luxury_resources",
    "strategic_bonus_resources",
    "walk_turns",
    "own_city_dist",
    "foreign_border_pressure",
    "rival_city_proximity",
    "visible_hostile_threat",
    "loyalty_balance",
    "ix_capital_walk",
    "ix_border_exposed",
    "ix_early_growth",
];

/// Extracted fog-honest features for one candidate city site.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CitySiteFeatures {
    pub values: [f64; FEATURE_COUNT],
}

impl CitySiteFeatures {
    #[inline]
    pub fn as_slice(&self) -> &[f64] {
        &self.values
    }
}

/// Outcome of ranking a list of candidate actions against the scripted expert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RankDecision {
    /// Index of the highest-scoring candidate overall.
    pub best_index: usize,
    /// Index of the highest-scoring non-expert sibling, if any.
    pub best_sibling: Option<usize>,
    /// Calibrated pairwise win probability `P(best_sibling > expert)`.
    pub sibling_probability: f64,
    /// Calibrated full-pool softmax probability of `best_sibling` (`0.0` if none).
    pub best_softmax_probability: f64,
    /// Calibrated full-pool softmax probability of `expert_index`.
    pub expert_softmax_probability: f64,
    /// Full-pool listwise softmax margin `P_softmax(best_sibling) - P_softmax(expert)`.
    pub softmax_margin: f64,
    /// Chosen non-expert sibling index when calibrated confidence clears the
    /// active gate (`min_probability` for v1 pairwise, `min_margin` for v2
    /// listwise softmax margin), otherwise `None` (retain scripted expert).
    pub override_index: Option<usize>,
}

/// Schema-validated, calibrated linear ranker over [`CitySiteFeatures`].
///
/// Supports both v1 (`civvis-city-site-ranker-v1`, pairwise `min_probability`
/// gating) and v2 (`civvis-city-site-ranker-v2`, full-pool Plackett-Luce
/// softmax margin gating `P_softmax(best) - P_softmax(expert) >= min_margin`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct CitySiteRanker {
    pub schema: String,
    pub feature_names: Vec<String>,
    pub feature_means: Vec<f64>,
    pub feature_stds: Vec<f64>,
    pub weights: Vec<f64>,
    #[serde(default)]
    pub bias: f64,
    pub temperature: f64,
    /// Pairwise probability threshold in `(0.5, 1.0)` for v1 artifacts.
    #[serde(default)]
    pub min_probability: f64,
    /// Listwise softmax probability margin threshold in `(0.0, 1.0)` for v2 artifacts.
    #[serde(default)]
    pub min_margin: f64,
}

/// Numerically stable, cross-platform deterministic sigmoid via `libm::exp`.
#[inline]
pub fn deterministic_sigmoid(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.5;
    }
    if x >= 0.0 {
        if x > 60.0 {
            1.0
        } else {
            1.0 / (1.0 + libm::exp(-x))
        }
    } else if x < -60.0 {
        0.0
    } else {
        let e = libm::exp(x);
        e / (1.0 + e)
    }
}

/// Numerically stable, cross-platform deterministic softmax via `libm::exp`.
///
/// Writes normalized probabilities summing to `1.0` into `out` and returns
/// `true`, or returns `false` (fail closed) on empty, mismatched, or non-finite
/// inputs.
pub fn deterministic_softmax(logits: &[f64], out: &mut [f64]) -> bool {
    if logits.is_empty() || logits.len() != out.len() {
        return false;
    }
    let mut max_logit = f64::NEG_INFINITY;
    for &x in logits {
        if !x.is_finite() {
            return false;
        }
        if x > max_logit {
            max_logit = x;
        }
    }
    let mut sum = 0.0;
    for (dst, &x) in out.iter_mut().zip(logits.iter()) {
        let shifted = x - max_logit;
        let w = if shifted < -700.0 {
            0.0
        } else {
            libm::exp(shifted)
        };
        *dst = w;
        sum += w;
    }
    if !sum.is_finite() || sum <= 0.0 {
        return false;
    }
    let inv = 1.0 / sum;
    for dst in out.iter_mut() {
        *dst *= inv;
        if !dst.is_finite() {
            return false;
        }
    }
    true
}

fn rank_scores(
    scores: &[f64],
    expert_index: usize,
    temperature: f64,
    listwise_min_margin: Option<f64>,
    pairwise_min_probability: f64,
) -> Option<RankDecision> {
    if scores.is_empty()
        || expert_index >= scores.len()
        || !temperature.is_finite()
        || temperature <= 0.0
    {
        return None;
    }
    let expert_score = scores[expert_index];
    if !expert_score.is_finite() {
        return None;
    }
    let mut best_index = expert_index;
    let mut best_score = expert_score;
    let mut best_sibling: Option<(usize, f64)> = None;

    for (idx, &score) in scores.iter().enumerate() {
        if !score.is_finite() {
            return None;
        }
        if score > best_score || (score == best_score && idx < best_index) {
            best_score = score;
            best_index = idx;
        }
        if idx != expert_index {
            let better_sibling = match best_sibling {
                None => true,
                Some((prev_idx, prev_score)) => {
                    score > prev_score || (score == prev_score && idx < prev_idx)
                }
            };
            if better_sibling {
                best_sibling = Some((idx, score));
            }
        }
    }

    let Some((sib_idx, sib_score)) = best_sibling else {
        return Some(RankDecision {
            best_index,
            best_sibling: None,
            sibling_probability: 0.5,
            best_softmax_probability: 0.0,
            expert_softmax_probability: 1.0,
            softmax_margin: -1.0,
            override_index: None,
        });
    };

    let pair_margin = (sib_score - expert_score) / temperature;
    if !pair_margin.is_finite() {
        return None;
    }
    let sibling_probability = deterministic_sigmoid(pair_margin);

    let (best_softmax_probability, expert_softmax_probability) = if scores.len() <= STACK_POOL_CAP {
        let mut scaled = [0.0; STACK_POOL_CAP];
        let mut probs = [0.0; STACK_POOL_CAP];
        let n = scores.len();
        for i in 0..n {
            scaled[i] = scores[i] / temperature;
        }
        if !deterministic_softmax(&scaled[..n], &mut probs[..n]) {
            return None;
        }
        (probs[sib_idx], probs[expert_index])
    } else {
        let scaled: Vec<f64> = scores.iter().map(|&s| s / temperature).collect();
        let mut probs = vec![0.0; scores.len()];
        if !deterministic_softmax(&scaled, &mut probs) {
            return None;
        }
        (probs[sib_idx], probs[expert_index])
    };

    let softmax_margin = best_softmax_probability - expert_softmax_probability;
    if !softmax_margin.is_finite() {
        return None;
    }

    let override_index = match listwise_min_margin {
        Some(min_margin) => {
            (best_index != expert_index && softmax_margin >= min_margin).then_some(sib_idx)
        }
        None => (sibling_probability >= pairwise_min_probability).then_some(sib_idx),
    };

    Some(RankDecision {
        best_index,
        best_sibling: Some(sib_idx),
        sibling_probability,
        best_softmax_probability,
        expert_softmax_probability,
        softmax_margin,
        override_index,
    })
}

impl CitySiteRanker {
    /// Returns `true` when this artifact uses v2 full-pool listwise softmax
    /// margin gating (`P_softmax(best) - P_softmax(expert) >= min_margin`).
    #[inline]
    pub fn is_listwise(&self) -> bool {
        self.schema == CITY_SITE_RANKER_SCHEMA_V2
    }

    /// Validate every schema, dimension, feature-name, and finiteness invariant.
    pub fn validate(&self) -> Result<(), String> {
        let is_v1 = self.schema == CITY_SITE_RANKER_SCHEMA_V1;
        let is_v2 = self.schema == CITY_SITE_RANKER_SCHEMA_V2;
        if !is_v1 && !is_v2 {
            return Err(format!(
                "unsupported ranker schema {:?}; expected {:?} or {:?}",
                self.schema, CITY_SITE_RANKER_SCHEMA_V1, CITY_SITE_RANKER_SCHEMA_V2
            ));
        }
        if self.feature_names.len() != FEATURE_COUNT
            || self.feature_means.len() != FEATURE_COUNT
            || self.feature_stds.len() != FEATURE_COUNT
            || self.weights.len() != FEATURE_COUNT
        {
            return Err(format!(
                "ranker feature dimensions must all equal {FEATURE_COUNT}"
            ));
        }
        for (idx, expected) in FEATURE_NAMES.iter().enumerate() {
            if self.feature_names[idx] != *expected {
                return Err(format!(
                    "feature name mismatch at index {idx}: got {:?}, expected {:?}",
                    self.feature_names[idx], expected
                ));
            }
        }
        if !self.feature_means.iter().all(|v| v.is_finite()) {
            return Err("non-finite feature mean".into());
        }
        if !self.feature_stds.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("feature stds must be strictly positive and finite".into());
        }
        if !self.weights.iter().all(|v| v.is_finite()) || !self.bias.is_finite() {
            return Err("non-finite weight or bias".into());
        }
        if !self.temperature.is_finite() || self.temperature <= 0.0 {
            return Err("temperature must be strictly positive and finite".into());
        }
        if is_v1 {
            if !self.min_probability.is_finite()
                || self.min_probability <= 0.5
                || self.min_probability >= 1.0
            {
                return Err("min_probability must be finite and strictly in (0.5, 1.0)".into());
            }
        } else if !self.min_margin.is_finite() || self.min_margin <= 0.0 || self.min_margin >= 1.0 {
            return Err("min_margin must be finite and strictly in (0.0, 1.0)".into());
        }
        Ok(())
    }

    /// Parse and validate a JSON ranker artifact.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self =
            serde_json::from_str(raw).map_err(|err| format!("invalid ranker JSON: {err}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    /// Load and validate a JSON ranker artifact from disk.
    pub fn load_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        Self::from_json(&raw)
    }

    /// Deterministic, allocation-free linear score for one candidate site.
    /// Returns `None` if any feature is non-finite.
    #[inline]
    pub fn score_features(&self, features: &[f64; FEATURE_COUNT]) -> Option<f64> {
        let mut acc = self.bias;
        for (i, &x) in features.iter().enumerate() {
            if !x.is_finite() {
                return None;
            }
            let z = (x - self.feature_means[i]) / self.feature_stds[i];
            acc += self.weights[i] * z;
        }
        acc.is_finite().then_some(acc)
    }

    /// Calibrated probability that candidate `a` yields higher horizon payoff
    /// than candidate `b`.
    #[inline]
    pub fn pairwise_win_prob(
        &self,
        a: &[f64; FEATURE_COUNT],
        b: &[f64; FEATURE_COUNT],
    ) -> Option<f64> {
        let sa = self.score_features(a)?;
        let sb = self.score_features(b)?;
        let margin = (sa - sb) / self.temperature;
        margin.is_finite().then(|| deterministic_sigmoid(margin))
    }

    /// Rank any slice of candidate feature vectors against `expert_index`.
    /// Ties retain lower candidate index (preserving scripted expert ordering);
    /// non-finite rows fail closed (`None`). Uses v1 pairwise gating or v2
    /// full-pool listwise softmax margin gating according to schema version.
    pub fn rank_candidates(
        &self,
        candidates: &[CitySiteFeatures],
        expert_index: usize,
    ) -> Option<RankDecision> {
        if candidates.is_empty() || expert_index >= candidates.len() {
            return None;
        }
        let listwise_margin = self.is_listwise().then_some(self.min_margin);
        if candidates.len() <= STACK_POOL_CAP {
            let mut scores = [0.0; STACK_POOL_CAP];
            let n = candidates.len();
            for i in 0..n {
                scores[i] = self.score_features(&candidates[i].values)?;
            }
            rank_scores(
                &scores[..n],
                expert_index,
                self.temperature,
                listwise_margin,
                self.min_probability,
            )
        } else {
            let mut scores = Vec::with_capacity(candidates.len());
            for c in candidates {
                scores.push(self.score_features(&c.values)?);
            }
            rank_scores(
                &scores,
                expert_index,
                self.temperature,
                listwise_margin,
                self.min_probability,
            )
        }
    }
}

/// Compact fixed-size tile yield summary for stack-only horizon lookahead.
#[derive(Clone, Copy, Default)]
struct WorkSlot {
    food: f64,
    prod: f64,
    extra: f64,
    key: f64,
}

#[inline]
fn insert_top_k<const K: usize>(slots: &mut [WorkSlot; K], count: &mut usize, item: WorkSlot) {
    let mut pos = *count;
    if pos < K {
        slots[pos] = item;
        *count += 1;
    } else if item.key > slots[K - 1].key {
        pos = K - 1;
        slots[pos] = item;
    } else {
        return;
    }
    while pos > 0 && slots[pos].key > slots[pos - 1].key {
        slots.swap(pos, pos - 1);
        pos -= 1;
    }
}

/// Deterministic, allocation-free 40-turn bounded horizon payoff model for a
/// prospective city founded after `walk_turns` delay.
///
/// Simulates population growth (`pop 1..=10`) under Civ VI food thresholds and
/// fresh-water/coastal/dry housing caps, unlocking ring-2 tiles after natural
/// border expansion, plus discounted Campus/Industrial Zone district payoff.
#[allow(clippy::too_many_arguments)]
pub fn bounded_city_horizon_payoff(
    center_food: f64,
    center_prod: f64,
    center_extra: f64,
    ring1_slots: &[(f64, f64, f64)],
    ring2_slots: &[(f64, f64, f64)],
    fresh_water: f64,
    walk_turns: f64,
    best_campus_adj: f64,
    best_iz_adj: f64,
) -> f64 {
    let delay = walk_turns.clamp(0.0, 20.0).round() as usize;
    let housing = if fresh_water >= 0.9 {
        5.0
    } else if fresh_water >= 0.4 {
        3.0
    } else {
        2.0
    };

    let mut pop: usize = 1;
    let mut food_bank = 0.0;
    let mut discount = 1.0;
    let mut total_payoff = 0.0;

    // Pre-merge ring1 + ring2 top-6 for post-expansion turns (stack only).
    let mut merged = [WorkSlot::default(); 6];
    let mut merged_len = 0usize;
    for &(f, p, e) in ring1_slots {
        insert_top_k(
            &mut merged,
            &mut merged_len,
            WorkSlot {
                food: f,
                prod: p,
                extra: e,
                key: f + 1.25 * p + 0.35 * e,
            },
        );
    }
    for &(f, p, e) in ring2_slots {
        insert_top_k(
            &mut merged,
            &mut merged_len,
            WorkSlot {
                food: f,
                prod: p,
                extra: e,
                key: f + 1.25 * p + 0.35 * e,
            },
        );
    }

    for turn in 0..HORIZON_TURNS {
        if turn >= delay {
            let age = turn - delay;
            let mut worked_food = center_food;
            let mut worked_prod = center_prod;
            let mut worked_extra = center_extra;

            let workers = pop.min(6);
            if age < 12 {
                let take = workers.min(ring1_slots.len());
                for &(f, p, e) in &ring1_slots[..take] {
                    worked_food += f;
                    worked_prod += p;
                    worked_extra += e;
                }
            } else {
                let take = workers.min(merged_len);
                for slot in &merged[..take] {
                    worked_food += slot.food;
                    worked_prod += slot.prod;
                    worked_extra += slot.extra;
                }
            }

            let net_food = worked_food - 2.0 * pop as f64;
            let housing_mult = if pop as f64 >= housing {
                0.25
            } else if pop as f64 >= housing - 1.0 {
                0.50
            } else {
                1.0
            };
            food_bank += if net_food > 0.0 {
                net_food * housing_mult
            } else {
                net_food
            };
            if food_bank < 0.0 {
                food_bank = 0.0;
            }
            let prev = (pop as f64 - 1.0).max(0.0);
            let growth_cost = 15.0 + 8.0 * prev + libm::pow(prev, 1.5);
            if food_bank >= growth_cost && pop < 10 {
                food_bank -= growth_cost;
                pop += 1;
            }

            let district_sci = if age >= 16 { best_campus_adj } else { 0.0 };
            let district_prod = if age >= 24 { best_iz_adj } else { 0.0 };
            let pop_yield = 0.5 * pop as f64 + 0.3 * pop as f64;
            let turn_value = 1.35 * (worked_prod + district_prod)
                + 0.55 * net_food.max(0.0)
                + 0.90 * (pop_yield + district_sci)
                + 0.30 * worked_extra;
            total_payoff += discount * turn_value;
        }
        discount *= 0.985;
    }

    total_payoff
}

/// Extract the 26 fog-honest city-site features for `candidate_pos` using a
/// caller-supplied visibility predicate (zero allocations on the hot path).
///
/// Fog-honesty guarantees:
/// - Unexplored tiles (`!explored.contains(&p)` or `terrain == "unknown"`) are
///   never inspected for terrain, features, resources, hills, rivers, or borders.
/// - Rival units are read only when `is_visible(unit.pos)` AND
///   `g.unit_visible_to(unit.id, pid)`.
/// - Rival cities are read only when explored; if currently under fog, only
///   `remembered_cities` population (or a default of `1`) is read, never the
///   live hidden population.
/// - Resources are read only when `g.resource_visible_to(pid, res)`.
pub fn extract_city_site_features_with_visibility(
    g: &Game,
    pid: usize,
    _settler_pos: Pos,
    candidate_pos: Pos,
    walk_turns: f64,
    heuristic_score: f64,
    is_visible: impl Fn(Pos) -> bool,
) -> CitySiteFeatures {
    let player = &g.players[pid];
    let explored = &player.explored;

    let tile_explored = |p: Pos| -> Option<&crate::world::Tile> {
        if !explored.contains(&p) {
            return None;
        }
        let tile = g.map.get(p)?;
        (tile.terrain.as_str() != "unknown").then_some(tile)
    };

    // 1. Center tile properties (strictly fog-honest).
    let (center_food, center_prod, center_extra, on_hills, river_edges, mut has_fresh) =
        if let Some(center) = tile_explored(candidate_pos) {
            let mut y = g.rules.tile_yields(center);
            if let Some(res) = center.resource {
                if !g.resource_visible_to(pid, res) {
                    if let Some(spec) = g.rules.resources.get(res) {
                        y.food = (y.food - spec.yields.food).max(0.0);
                        y.production = (y.production - spec.yields.production).max(0.0);
                        y.gold = (y.gold - spec.yields.gold).max(0.0);
                        y.science = (y.science - spec.yields.science).max(0.0);
                        y.culture = (y.culture - spec.yields.culture).max(0.0);
                        y.faith = (y.faith - spec.yields.faith).max(0.0);
                    }
                }
            }
            let rivers = center.river_edges.iter().filter(|e| **e).count();
            let observed_fresh = g.observed_fresh_water.get(&candidate_pos).copied();
            let fresh = observed_fresh.unwrap_or_else(|| center.has_river());
            (
                y.food.max(2.0),
                y.production.max(1.0),
                y.gold + y.science + y.culture + y.faith,
                if center.hills { 1.0 } else { 0.0 },
                rivers as f64 / 6.0,
                fresh,
            )
        } else {
            (2.0, 1.0, 0.0, 0.0, 0.0, false)
        };

    // 2. Ring 1 & Ring 2 single-pass scan (stack-only top-K buffers).
    let mut ring1_top = [WorkSlot::default(); 6];
    let mut ring1_len = 0usize;
    let mut ring2_top = [WorkSlot::default(); 6];
    let mut ring2_len = 0usize;

    let mut is_coastal = false;
    let mut ring1_passable = 0usize;
    let mut ring1_rough = 0usize;
    let mut ring1_shield = 0usize;
    let mut ring1_total = 0usize;

    let mut luxury_count = 0usize;
    let mut strategic_bonus_count = 0usize;
    let mut best_campus_adj = 0.0_f64;
    let mut best_iz_adj = 0.0_f64;

    let coast_name = crate::name!("coast");
    let ocean_name = crate::name!("ocean");
    let mountain_name = crate::name!("mountain");
    let forest_name = crate::name!("forest");
    let jungle_name = crate::name!("jungle");
    let reef_name = crate::name!("reef");
    let geothermal_name = crate::name!("geothermal_fissure");

    g.map.for_each_disk(candidate_pos, 2, |p| {
        if p == candidate_pos {
            return;
        }
        let dist = g.wdist(candidate_pos, p);
        let Some(tile) = tile_explored(p) else {
            return;
        };

        let water = g.rules.is_water(tile);
        let passable = g.rules.is_passable(tile);
        let is_mountain = tile.terrain == mountain_name;

        if dist == 1 {
            ring1_total += 1;
            if g.observed_fresh_water.is_empty()
                && !has_fresh
                && g.rules.is_fresh_water_source(tile)
            {
                has_fresh = true;
            }
            if tile.terrain == coast_name || tile.terrain == ocean_name {
                is_coastal = true;
            }
            if water || !passable || is_mountain {
                ring1_shield += 1;
            } else {
                ring1_passable += 1;
                if tile.hills
                    || tile.feature == Some(forest_name)
                    || tile.feature == Some(jungle_name)
                {
                    ring1_rough += 1;
                }
            }
        }

        // Only count unowned or own-owned tiles as workable by this prospective city.
        let available_to_us = tile
            .owner_city
            .is_none_or(|cid| g.cities.get(&cid).is_some_and(|c| c.owner == pid));
        if !available_to_us {
            return;
        }

        // Visible resources in ring 1..=2.
        if let Some(res) = tile.resource {
            if g.resource_visible_to(pid, res) {
                if let Some(spec) = g.rules.resources.get(res) {
                    match spec.class.as_str() {
                        "luxury" => luxury_count += 1,
                        "strategic" | "bonus" => strategic_bonus_count += 1,
                        _ => {}
                    }
                }
            }
        }

        // Workable tile yields (strip hidden resource yields for strict fog honesty).
        if passable && !is_mountain && !g.tile_is_natural_wonder(tile) {
            let mut y = g.rules.tile_yields(tile);
            if let Some(res) = tile.resource {
                if !g.resource_visible_to(pid, res) {
                    if let Some(spec) = g.rules.resources.get(res) {
                        y.food = (y.food - spec.yields.food).max(0.0);
                        y.production = (y.production - spec.yields.production).max(0.0);
                        y.gold = (y.gold - spec.yields.gold).max(0.0);
                        y.science = (y.science - spec.yields.science).max(0.0);
                        y.culture = (y.culture - spec.yields.culture).max(0.0);
                        y.faith = (y.faith - spec.yields.faith).max(0.0);
                    }
                }
            }
            let extra = y.gold + y.science + y.culture + y.faith;
            let slot = WorkSlot {
                food: y.food,
                prod: y.production,
                extra,
                key: y.food + 1.25 * y.production + 0.35 * extra,
            };
            if dist == 1 {
                insert_top_k(&mut ring1_top, &mut ring1_len, slot);
            } else {
                insert_top_k(&mut ring2_top, &mut ring2_len, slot);
            }

            // Fog-honest Campus & Industrial Zone district adjacency estimate on
            // buildable land tiles in ring 1..=2.
            if !water {
                let mut campus = 0.0_f64;
                let mut rainforests = 0usize;
                let mut iz = 0.0_f64;
                let mut mines = 0usize;
                for nbr_pos in g.nbrs(p) {
                    let Some(nbr) = tile_explored(nbr_pos) else {
                        continue;
                    };
                    if nbr.terrain == mountain_name {
                        campus += 1.0;
                    }
                    if nbr.feature == Some(reef_name) || nbr.feature == Some(geothermal_name) {
                        campus += 2.0;
                    }
                    if nbr.feature == Some(jungle_name) {
                        rainforests += 1;
                    }
                    if nbr.hills {
                        mines += 1;
                    }
                    if let Some(res) = nbr.resource {
                        if g.resource_visible_to(pid, res) {
                            if let Some(spec) = g.rules.resources.get(res) {
                                if spec.class == "strategic" {
                                    iz += 1.0;
                                }
                            }
                        }
                    }
                }
                campus += (rainforests / 2) as f64;
                iz += (mines / 2) as f64;
                if tile.has_river() {
                    iz += 1.0;
                }
                if campus > best_campus_adj {
                    best_campus_adj = campus;
                }
                if iz > best_iz_adj {
                    best_iz_adj = iz;
                }
            }
        }
    });

    // 3. Foreign border provocation within radius 3 (explored tiles only!).
    let mut foreign_border_tiles = 0usize;
    g.map.for_each_disk(candidate_pos, 3, |p| {
        let Some(tile) = tile_explored(p) else {
            return;
        };
        if let Some(cid) = tile.owner_city {
            if let Some(city) = g.cities.get(&cid) {
                let owner = city.owner;
                if owner != pid
                    && g.players
                        .get(owner)
                        .is_some_and(|pl| pl.alive && pl.is_major())
                {
                    foreign_border_tiles += 1;
                }
            }
        }
    });

    // 4. Empire geometry, explored rival cities, and fog-honest loyalty pressure.
    let mut own_cities = 0usize;
    let mut nearest_own_dist = i32::MAX;
    let mut nearest_rival_dist = i32::MAX;
    let mut own_loyalty_pressure = 0.0_f64;
    let mut rival_loyalty_pressure = 0.0_f64;

    for city in g.cities.values() {
        if city.owner == pid {
            own_cities += 1;
            let d = g.wdist(city.pos, candidate_pos);
            if d < nearest_own_dist {
                nearest_own_dist = d;
            }
            if d <= 9 {
                own_loyalty_pressure += city.pop.max(1) as f64 * (10 - d) as f64;
            }
        } else if explored.contains(&city.pos) {
            let is_major_rival = g
                .players
                .get(city.owner)
                .is_some_and(|pl| pl.alive && pl.is_major());
            if is_major_rival {
                let d = g.wdist(city.pos, candidate_pos);
                if d < nearest_rival_dist {
                    nearest_rival_dist = d;
                }
                if d <= 9 {
                    let known_pop = if is_visible(city.pos) {
                        city.pop.max(1)
                    } else {
                        player
                            .remembered_cities
                            .get(&city.id)
                            .map(|m| m.pop.max(1))
                            .unwrap_or(1)
                    };
                    rival_loyalty_pressure += known_pop as f64 * (10 - d) as f64;
                }
            }
        }
    }

    // 5. Currently visible hostile & neighboring rival military threat within radius 5.
    let mut visible_threat = 0.0_f64;
    for unit in g.units.values() {
        if unit.owner == pid {
            continue;
        }
        let d = g.wdist_capped(unit.pos, candidate_pos, 6);
        if d > 5 {
            continue;
        }
        if !is_visible(unit.pos) || !g.unit_visible_to(unit.id, pid) {
            continue;
        }
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military" {
            continue;
        }
        let weight = if g.is_at_war(pid, unit.owner) || g.players[unit.owner].is_barbarian {
            1.0
        } else if !g.players[unit.owner].is_minor && !g.same_team(pid, unit.owner) {
            0.35
        } else {
            0.0
        };
        if weight > 0.0 {
            let eff = effective_strength(g.unit_strength(unit, false), unit.hp).max(1.0);
            let proximity = (6 - d) as f64 / 5.0;
            visible_threat += weight * eff * proximity;
        }
    }

    // 6. Aggregate summary statistics & 40-turn bounded horizon lookahead.
    let fresh_water = if has_fresh {
        1.0
    } else if is_coastal {
        0.5
    } else {
        0.0
    };

    let ring1_top3 = ring1_len.min(3);
    let (ring1_top3_food, ring1_top3_prod) = if ring1_top3 > 0 {
        let mut f = 0.0;
        let mut p = 0.0;
        for slot in &ring1_top[..ring1_top3] {
            f += slot.food;
            p += slot.prod;
        }
        (f / ring1_top3 as f64, p / ring1_top3 as f64)
    } else {
        (0.0, 0.0)
    };

    let mut ring1_tuples = [(0.0, 0.0, 0.0); 6];
    for i in 0..ring1_len {
        ring1_tuples[i] = (ring1_top[i].food, ring1_top[i].prod, ring1_top[i].extra);
    }
    let mut ring2_tuples = [(0.0, 0.0, 0.0); 6];
    for i in 0..ring2_len {
        ring2_tuples[i] = (ring2_top[i].food, ring2_top[i].prod, ring2_top[i].extra);
    }

    // Top-6 merged yield across ring 1 + ring 2.
    let mut top6 = [WorkSlot::default(); 6];
    let mut top6_len = 0usize;
    for slot in &ring1_top[..ring1_len] {
        insert_top_k(&mut top6, &mut top6_len, *slot);
    }
    for slot in &ring2_top[..ring2_len] {
        insert_top_k(&mut top6, &mut top6_len, *slot);
    }
    let ring2_top6_yield = if top6_len > 0 {
        top6[..top6_len].iter().map(|s| s.key).sum::<f64>() / top6_len as f64
    } else {
        0.0
    };

    let clamped_walk = walk_turns.clamp(0.0, 20.0);
    let horizon_payoff = bounded_city_horizon_payoff(
        center_food,
        center_prod,
        center_extra,
        &ring1_tuples[..ring1_len],
        &ring2_tuples[..ring2_len],
        fresh_water,
        clamped_walk,
        best_campus_adj,
        best_iz_adj,
    );

    let rough_ring1_share = if ring1_passable > 0 {
        ring1_rough as f64 / ring1_passable as f64
    } else {
        0.0
    };
    let shield_ring1_share = if ring1_total > 0 {
        ring1_shield as f64 / ring1_total as f64
    } else {
        0.0
    };
    let own_city_dist = if own_cities == 0 || nearest_own_dist == i32::MAX {
        0.0
    } else {
        (nearest_own_dist as f64 / 12.0).clamp(0.0, 2.0)
    };
    let rival_city_proximity = if nearest_rival_dist == i32::MAX {
        0.0
    } else {
        (1.0 - nearest_rival_dist as f64 / 12.0).clamp(0.0, 1.0)
    };
    let foreign_border_pressure = (foreign_border_tiles as f64 / 12.0).clamp(0.0, 1.5);
    let loyalty_balance = ((own_loyalty_pressure - rival_loyalty_pressure) / 50.0).clamp(-1.0, 1.0);
    let visible_hostile_threat = (visible_threat / 100.0).clamp(0.0, 2.0);
    let walk_norm = (clamped_walk / 10.0).clamp(0.0, 2.0);
    let is_capital = if own_cities == 0 { 1.0 } else { 0.0 };
    let turn_fraction = (g.turn as f64 / g.max_turns.max(1) as f64).clamp(0.0, 1.0);

    let norm_ring1_prod = (ring1_top3_prod / 4.0).clamp(0.0, 2.0);
    let defensibility =
        (0.5 * on_hills + 0.3 * shield_ring1_share + 0.2 * river_edges).clamp(0.0, 1.0);
    let ix_capital_walk = is_capital * walk_norm;
    let ix_border_exposed = foreign_border_pressure * (1.0 - defensibility);
    let ix_early_growth = (1.0 - turn_fraction) * fresh_water * norm_ring1_prod;

    CitySiteFeatures {
        values: [
            (heuristic_score / 100.0).clamp(-5.0, 5.0),
            (horizon_payoff / 250.0).clamp(0.0, 4.0),
            (center_food / 4.0).clamp(0.0, 2.0),
            (center_prod / 4.0).clamp(0.0, 2.0),
            (ring1_top3_food / 4.0).clamp(0.0, 2.0),
            norm_ring1_prod,
            (ring2_top6_yield / 6.0).clamp(0.0, 2.0),
            fresh_water,
            if is_coastal { 1.0 } else { 0.0 },
            on_hills,
            river_edges,
            rough_ring1_share,
            shield_ring1_share,
            (best_campus_adj / 5.0).clamp(0.0, 2.0),
            (best_iz_adj / 5.0).clamp(0.0, 2.0),
            (luxury_count as f64 / 3.0).clamp(0.0, 1.0),
            (strategic_bonus_count as f64 / 4.0).clamp(0.0, 1.0),
            walk_norm,
            own_city_dist,
            foreign_border_pressure,
            rival_city_proximity,
            visible_hostile_threat,
            loyalty_balance,
            ix_capital_walk,
            ix_border_exposed,
            ix_early_growth,
        ],
    }
}

/// Convenience wrapper that computes `g.player_visibility(pid)` once and
/// extracts all 26 fog-honest features for `candidate_pos`.
pub fn extract_city_site_features(
    g: &Game,
    pid: usize,
    settler_pos: Pos,
    candidate_pos: Pos,
    walk_turns: f64,
    heuristic_score: f64,
) -> CitySiteFeatures {
    let vis = g.player_visibility(pid);
    extract_city_site_features_with_visibility(
        g,
        pid,
        settler_pos,
        candidate_pos,
        walk_turns,
        heuristic_score,
        |pos| vis.contains(&pos),
    )
}

/// Number of fog-honest features per candidate action in War Go/No-Go & Target Choice.
pub const WAR_FEATURE_COUNT: usize = 24;

/// Canonical feature names in exact vector order for [`WarDecisionRanker`].
pub const WAR_FEATURE_NAMES: [&str; WAR_FEATURE_COUNT] = [
    "is_war_action",
    "is_scripted_choice",
    "ln_power_ratio",
    "ln_visible_front_ratio",
    "nearest_city_proximity",
    "border_contact_share",
    "staged_force_share",
    "target_known_cities",
    "target_wall_tier",
    "target_city_defense_gap",
    "own_siege_readiness",
    "own_active_major_wars",
    "target_active_major_wars",
    "own_cities_norm",
    "tech_lead",
    "score_ratio_ln",
    "own_economy_strength",
    "target_victory_threat",
    "is_domination_lane",
    "turn_fraction",
    "has_casus_belli",
    "hostile_diplomatic_state",
    "ix_power_x_proximity",
    "ix_power_x_unwalled",
];

/// Counterfactual / runtime war-action override for one acting turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarDecisionOverride {
    /// Hold off declaring any new major war on this turn.
    StayAtPeace,
    /// Open war on the specified major rival player ID on this turn.
    Declare(usize),
    /// Keep fighting an active war with the specified major rival on this turn.
    ContinueWar(usize),
    /// Accept or propose peace to settle an active war with the specified major rival on this turn.
    MakePeace(usize),
}

/// Extracted fog-honest features for one war-decision candidate action
/// (`StayAtPeace` or `Declare(target)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarDecisionFeatures {
    pub values: [f64; WAR_FEATURE_COUNT],
}

impl WarDecisionFeatures {
    #[inline]
    pub fn as_slice(&self) -> &[f64] {
        &self.values
    }
}

/// Schema-validated, listwise softmax-margin linear ranker over [`WarDecisionFeatures`].
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct WarDecisionRanker {
    pub schema: String,
    pub feature_names: Vec<String>,
    pub feature_means: Vec<f64>,
    pub feature_stds: Vec<f64>,
    pub weights: Vec<f64>,
    #[serde(default)]
    pub bias: f64,
    pub temperature: f64,
    /// Listwise softmax probability margin threshold `P_softmax(best) - P_softmax(expert)`
    /// strictly in `(0.0, 1.0)`.
    pub min_margin: f64,
    /// Optional active-war peace-timing ranker attached alongside or in place
    /// of war-declaration ranking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peace_timing: Option<PeaceTimingRanker>,
    /// When `true`, war-declaration ranking is bypassed and only `peace_timing`
    /// runs at active-war checkpoints.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub peace_only: bool,
}

impl WarDecisionRanker {
    /// Wrap a standalone [`PeaceTimingRanker`] so it can be attached through
    /// `AdvancedAi::set_war_decision_ranker` without enabling war-declaration overrides.
    pub fn from_peace_timing(peace: PeaceTimingRanker) -> Result<Self, String> {
        peace.validate()?;
        Ok(Self {
            schema: WAR_DECISION_RANKER_SCHEMA.to_string(),
            feature_names: WAR_FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
            feature_means: vec![0.0; WAR_FEATURE_COUNT],
            feature_stds: vec![1.0; WAR_FEATURE_COUNT],
            weights: vec![0.0; WAR_FEATURE_COUNT],
            bias: 0.0,
            temperature: 1.0,
            min_margin: 0.50,
            peace_timing: Some(peace),
            peace_only: true,
        })
    }

    /// Attach a [`PeaceTimingRanker`] alongside an existing war-declaration ranker.
    pub fn with_peace_timing(mut self, peace: PeaceTimingRanker) -> Result<Self, String> {
        peace.validate()?;
        self.peace_timing = Some(peace);
        Ok(self)
    }

    /// Validate every schema, dimension, feature-name, and finiteness invariant.
    pub fn validate(&self) -> Result<(), String> {
        if self.peace_only && self.peace_timing.is_none() {
            return Err("peace_only WarDecisionRanker requires peace_timing".into());
        }
        if let Some(ref peace) = self.peace_timing {
            peace.validate()?;
        }
        if self.schema != WAR_DECISION_RANKER_SCHEMA {
            return Err(format!(
                "unsupported war ranker schema {:?}; expected {:?}",
                self.schema, WAR_DECISION_RANKER_SCHEMA
            ));
        }
        if self.feature_names.len() != WAR_FEATURE_COUNT
            || self.feature_means.len() != WAR_FEATURE_COUNT
            || self.feature_stds.len() != WAR_FEATURE_COUNT
            || self.weights.len() != WAR_FEATURE_COUNT
        {
            return Err(format!(
                "war ranker feature dimensions must all equal {WAR_FEATURE_COUNT}"
            ));
        }
        for (idx, expected) in WAR_FEATURE_NAMES.iter().enumerate() {
            if self.feature_names[idx] != *expected {
                return Err(format!(
                    "war feature name mismatch at index {idx}: got {:?}, expected {:?}",
                    self.feature_names[idx], expected
                ));
            }
        }
        if !self.feature_means.iter().all(|v| v.is_finite()) {
            return Err("non-finite war feature mean".into());
        }
        if !self.feature_stds.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("war feature stds must be strictly positive and finite".into());
        }
        if !self.weights.iter().all(|v| v.is_finite()) || !self.bias.is_finite() {
            return Err("non-finite war weight or bias".into());
        }
        if !self.temperature.is_finite() || self.temperature <= 0.0 {
            return Err("war temperature must be strictly positive and finite".into());
        }
        if !self.min_margin.is_finite() || self.min_margin <= 0.0 || self.min_margin >= 1.0 {
            return Err("war min_margin must be finite and strictly in (0.0, 1.0)".into());
        }
        Ok(())
    }

    /// Parse and validate a JSON war ranker artifact.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self =
            serde_json::from_str(raw).map_err(|err| format!("invalid war ranker JSON: {err}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    /// Load and validate a JSON war ranker artifact from disk.
    pub fn load_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        Self::from_json(&raw)
    }

    /// Deterministic, allocation-free linear score for one war-decision candidate.
    #[inline]
    pub fn score_features(&self, features: &[f64; WAR_FEATURE_COUNT]) -> Option<f64> {
        let mut acc = self.bias;
        for (i, &x) in features.iter().enumerate() {
            if !x.is_finite() {
                return None;
            }
            let z = (x - self.feature_means[i]) / self.feature_stds[i];
            acc += self.weights[i] * z;
        }
        acc.is_finite().then_some(acc)
    }

    /// Rank candidate war/peace actions against `expert_index` using full-pool
    /// listwise softmax margin gating.
    pub fn rank_candidates(
        &self,
        candidates: &[WarDecisionFeatures],
        expert_index: usize,
    ) -> Option<RankDecision> {
        if candidates.is_empty() || expert_index >= candidates.len() {
            return None;
        }
        if candidates.len() <= STACK_POOL_CAP {
            let mut scores = [0.0; STACK_POOL_CAP];
            let n = candidates.len();
            for i in 0..n {
                scores[i] = self.score_features(&candidates[i].values)?;
            }
            rank_scores(
                &scores[..n],
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        } else {
            let mut scores = Vec::with_capacity(candidates.len());
            for c in candidates {
                scores.push(self.score_features(&c.values)?);
            }
            rank_scores(
                &scores,
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        }
    }
}

/// Fog-honest feature vector for the baseline `"stay at peace"` action.
/// All war-specific target features are zero; `is_scripted_choice` indicates
/// whether the scripted AI chose to stay at peace on this turn.
pub fn extract_war_peace_features(is_scripted_choice: bool) -> WarDecisionFeatures {
    let mut values = [0.0; WAR_FEATURE_COUNT];
    values[1] = if is_scripted_choice { 1.0 } else { 0.0 };
    WarDecisionFeatures { values }
}

#[inline]
fn wall_tier_from_max(wall_max: i32) -> f64 {
    if wall_max <= 0 {
        0.0
    } else if wall_max <= 100 {
        1.0 / 3.0
    } else if wall_max <= 200 {
        2.0 / 3.0
    } else {
        1.0
    }
}

#[inline]
fn remembered_city_defense(pop: i32, wall_max: i32, is_capital: bool) -> f64 {
    let wall_bonus = if wall_max > 200 {
        15.0
    } else if wall_max > 100 {
        10.0
    } else if wall_max > 0 {
        5.0
    } else {
        0.0
    };
    10.0 + 2.0 * pop.max(1) as f64 + wall_bonus + if is_capital { 3.0 } else { 0.0 }
}

/// Extract the 24 strictly fog-honest war-readiness and target-choice features
/// for declaring war on major rival `target`.
///
/// Fog-honesty guarantees:
/// - Only public HUD ribbon stats (`military_power`, `score`,
///   `observed_public_empire_stats`, `science_projects`, `dvp`, diplomacy with
///   met rivals) are read at the empire level.
/// - Rival cities are read ONLY when `explored.contains(&city.pos)`. If a rival
///   city is under fog (`!is_visible(city.pos)`), wall tier and defense read
///   exclusively from `player.remembered_cities`, never live hidden city state.
/// - Rival military units are read ONLY when `is_visible(unit.pos)` AND
///   `g.unit_visible_to(unit.id, pid)`.
#[allow(clippy::too_many_arguments)]
pub fn extract_war_target_features_with_visibility(
    g: &Game,
    pid: usize,
    target: usize,
    is_scripted_choice: bool,
    is_domination_lane: bool,
    has_casus_belli: bool,
    is_visible: impl Fn(Pos) -> bool,
) -> WarDecisionFeatures {
    let player = &g.players[pid];
    let target_player = &g.players[target];
    let explored = &player.explored;

    // 1. Public HUD military power & scoreboard ratio.
    let own_power = g.military_power(pid).max(0.0);
    let rival_power = g.military_power(target).max(0.0);
    let ln_power_ratio = libm::log((own_power + 10.0) / (rival_power + 10.0)).clamp(-2.5, 2.5);

    let own_score = g.score(pid).max(0) as f64;
    let target_score = g.score(target).max(0) as f64;
    let score_ratio_ln = libm::log((own_score + 20.0) / (target_score + 20.0)).clamp(-2.0, 2.0);

    // 2. Own cities and explored rival cities (fog-honest geometry & defense).
    let own_city_positions: Vec<Pos> = g
        .cities
        .values()
        .filter(|c| c.owner == pid)
        .map(|c| c.pos)
        .collect();
    let own_cities = own_city_positions.len();

    let mut explored_target_cities = 0usize;
    let mut nearest_city_dist = i32::MAX;
    let mut nearest_city_info: Option<(u32, Pos, f64, f64)> = None; // (id, pos, wall_tier, defense)
    let mut border_contact_own = 0usize;
    let mut explored_target_positions: Vec<Pos> = Vec::new();

    for city in g.cities.values() {
        if city.owner != target || !explored.contains(&city.pos) {
            continue;
        }
        explored_target_cities += 1;
        explored_target_positions.push(city.pos);
        let d = own_city_positions
            .iter()
            .map(|&p| g.wdist(p, city.pos))
            .min()
            .unwrap_or(i32::MAX);
        let (wall_tier, defense) = if is_visible(city.pos) {
            (
                wall_tier_from_max(g.city_max_wall_hp(city)),
                g.city_strength(city.id).max(10.0),
            )
        } else {
            let mem = player.remembered_cities.get(&city.id);
            let wall_max = mem.map(|m| m.wall_max).unwrap_or(0);
            let pop = mem.map(|m| m.pop).unwrap_or(1);
            let is_cap = mem.is_some_and(|m| m.is_capital);
            (
                wall_tier_from_max(wall_max),
                remembered_city_defense(pop, wall_max, is_cap),
            )
        };
        let is_nearer = d < nearest_city_dist
            || (d == nearest_city_dist
                && nearest_city_info.is_none_or(|(prev_id, _, _, _)| city.id < prev_id));
        if is_nearer {
            nearest_city_dist = d;
            nearest_city_info = Some((city.id, city.pos, wall_tier, defense));
        }
    }

    if own_cities > 0 && !explored_target_positions.is_empty() {
        for &own_pos in &own_city_positions {
            if explored_target_positions
                .iter()
                .any(|&tp| g.wdist(own_pos, tp) <= 8)
            {
                border_contact_own += 1;
            }
        }
    }

    let nearest_city_proximity = if nearest_city_dist == i32::MAX {
        0.0
    } else {
        (1.0 - nearest_city_dist as f64 / 20.0).clamp(0.0, 1.0)
    };
    let border_contact_share = if own_cities > 0 {
        (border_contact_own as f64 / own_cities as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (nearest_pos, target_wall_tier, target_defense) = match nearest_city_info {
        Some((_, pos, wall_tier, defense)) => (Some(pos), wall_tier, defense),
        None => (None, 0.0, 20.0),
    };

    // 3. Own military staging, siege readiness, and best attacker vs visible rival front.
    let mut own_total_mil = 0.0_f64;
    let mut own_staged_mil = 0.0_f64;
    let mut own_best_attacker = 0.0_f64;
    let mut own_siege_score = 0.0_f64;

    for unit in g.units.values() {
        if unit.owner != pid {
            continue;
        }
        let spec = &g.rules.units[unit.kind];
        let is_breaker = spec.siege
            || spec.promotion_class == "air_bomber"
            || matches!(unit.kind.as_str(), "battering_ram" | "siege_tower");
        if spec.class != "military" && !is_breaker {
            continue;
        }
        let base_str = spec
            .strength
            .max(spec.ranged_strength)
            .max(spec.bombard_strength);
        let eff = effective_strength(g.unit_strength(unit, false).max(base_str), unit.hp).max(1.0);
        if spec.class == "military" {
            own_total_mil += eff;
            if eff > own_best_attacker {
                own_best_attacker = eff;
            }
        }
        let near_target = nearest_pos.is_some_and(|tp| g.wdist_capped(unit.pos, tp, 9) <= 6);
        let near_front = nearest_pos.is_some_and(|tp| g.wdist_capped(unit.pos, tp, 9) <= 8);
        if spec.class == "military" && near_target {
            own_staged_mil += eff;
        }
        if is_breaker {
            own_siege_score += if near_front { 1.0 } else { 0.35 };
        }
    }

    let mut visible_rival_front = 0.0_f64;
    for unit in g.units.values() {
        if unit.owner != target {
            continue;
        }
        if !is_visible(unit.pos) || !g.unit_visible_to(unit.id, pid) {
            continue;
        }
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military" {
            continue;
        }
        let near_target_city = nearest_pos.is_some_and(|tp| g.wdist_capped(unit.pos, tp, 9) <= 8);
        let near_own_city = own_city_positions
            .iter()
            .any(|&op| g.wdist_capped(unit.pos, op, 9) <= 8);
        if near_target_city || near_own_city {
            let eff = effective_strength(g.unit_strength(unit, false), unit.hp).max(1.0);
            visible_rival_front += eff;
        }
    }

    let ln_visible_front_ratio =
        libm::log((own_staged_mil + 15.0) / (visible_rival_front + 15.0)).clamp(-2.5, 2.5);
    let staged_force_share = if own_total_mil > 0.0 {
        (own_staged_mil / own_total_mil).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let target_city_defense_gap = ((target_defense - own_best_attacker) / 30.0).clamp(-1.5, 1.5);
    let own_siege_readiness = (own_siege_score / 3.0).clamp(0.0, 1.5);

    // 4. Active wars (ours and target's wars against OTHER met majors).
    let mut own_active_wars = 0usize;
    let mut target_active_wars = 0usize;
    for other in &g.players {
        if other.id == pid || !other.alive || !other.is_major() {
            continue;
        }
        if g.is_at_war(pid, other.id) {
            own_active_wars += 1;
        }
        if other.id != target && g.has_met(pid, other.id) && g.is_at_war(target, other.id) {
            target_active_wars += 1;
        }
    }
    let own_active_major_wars = (own_active_wars as f64 / 3.0).clamp(0.0, 2.0);
    let target_active_major_wars = (target_active_wars as f64 / 3.0).clamp(0.0, 2.0);

    // 5. Economy, tech lead, and public victory progress.
    let own_techs = player.techs.len() as f64;
    let target_techs = g
        .observed_public_empire_stats
        .get(&target)
        .and_then(|s| s.techs)
        .unwrap_or_else(|| {
            if g.has_met(pid, target) {
                target_player.techs.len()
            } else {
                0
            }
        }) as f64;
    let tech_lead = ((own_techs - target_techs) / 15.0).clamp(-2.0, 2.0);

    let own_prod_pt: f64 = g
        .player_city_ids(pid)
        .into_iter()
        .map(|cid| g.city_yields(cid).production)
        .sum();
    let own_economy_strength = (own_prod_pt / 100.0).clamp(0.0, 2.0) * 0.6
        + (player.gold.max(0.0) / 500.0).clamp(0.0, 2.0) * 0.4;

    let sci_progress = g
        .observed_public_empire_stats
        .get(&target)
        .and_then(|s| {
            let pts = s.science_victory_points?;
            let need = s.science_victory_points_needed?.max(1.0);
            Some((pts / need).clamp(0.0, 1.0))
        })
        .unwrap_or_else(|| (target_player.science_projects.len() as f64 / 5.0).clamp(0.0, 1.0));
    let diplo_progress = (target_player.dvp as f64 / 20.0).clamp(0.0, 1.0);
    let culture_progress = g
        .observed_public_empire_stats
        .get(&target)
        .and_then(|s| {
            let foreign = s.foreign_tourists? as f64;
            let max_dom = g
                .observed_public_empire_stats
                .iter()
                .filter(|(&other_id, _)| other_id != target)
                .filter_map(|(_, st)| st.domestic_tourists)
                .max()
                .unwrap_or(0) as f64;
            Some((foreign / (max_dom + 1.0)).clamp(0.0, 1.0))
        })
        .unwrap_or(0.0);
    let target_victory_threat = sci_progress.max(diplo_progress).max(culture_progress);

    // 6. Diplomatic posture.
    let target_denounced_us = target_player
        .denounced_until
        .get(&pid)
        .is_some_and(|&until| until > g.turn);
    let we_denounced_target = player
        .denounced_until
        .get(&target)
        .is_some_and(|&until| until > g.turn);
    let observed_hostility: f64 = match target_player
        .observed_diplomatic_state
        .get(&pid)
        .map(String::as_str)
    {
        Some("DENOUNCED") => 1.0,
        Some("UNFRIENDLY") => 0.85,
        Some("NEUTRAL") => 0.25,
        _ => 0.0,
    };
    let hostile_diplomatic_state = if target_denounced_us {
        1.0
    } else if we_denounced_target {
        observed_hostility.max(0.5)
    } else {
        observed_hostility
    };

    let own_cities_norm = (own_cities as f64 / 8.0).clamp(0.0, 2.0);
    let target_known_cities = (explored_target_cities as f64 / 8.0).clamp(0.0, 2.0);
    let turn_fraction = (g.turn as f64 / g.max_turns.max(1) as f64).clamp(0.0, 1.0);
    let ix_power_x_proximity = ln_power_ratio * nearest_city_proximity;
    let ix_power_x_unwalled =
        ln_power_ratio * (1.0 - target_wall_tier) - 0.5 * own_active_major_wars;

    WarDecisionFeatures {
        values: [
            1.0,
            if is_scripted_choice { 1.0 } else { 0.0 },
            ln_power_ratio,
            ln_visible_front_ratio,
            nearest_city_proximity,
            border_contact_share,
            staged_force_share,
            target_known_cities,
            target_wall_tier,
            target_city_defense_gap,
            own_siege_readiness,
            own_active_major_wars,
            target_active_major_wars,
            own_cities_norm,
            tech_lead,
            score_ratio_ln,
            own_economy_strength,
            target_victory_threat,
            if is_domination_lane { 1.0 } else { 0.0 },
            turn_fraction,
            if has_casus_belli { 1.0 } else { 0.0 },
            hostile_diplomatic_state,
            ix_power_x_proximity,
            ix_power_x_unwalled,
        ],
    }
}

/// Convenience wrapper that computes `g.player_visibility(pid)` once and
/// extracts all 24 fog-honest war-decision features for `target`.
pub fn extract_war_target_features(
    g: &Game,
    pid: usize,
    target: usize,
    is_scripted_choice: bool,
    is_domination_lane: bool,
    has_casus_belli: bool,
) -> WarDecisionFeatures {
    let vis = g.player_visibility(pid);
    extract_war_target_features_with_visibility(
        g,
        pid,
        target,
        is_scripted_choice,
        is_domination_lane,
        has_casus_belli,
        |pos| vis.contains(&pos),
    )
}

/// Number of fog-honest features per candidate production item in the turns
/// 1–60 early production queue domain.
pub const EARLY_PROD_FEATURE_COUNT: usize = 32;

/// Canonical feature names in exact vector order for [`EarlyProdRanker`].
/// Every loaded artifact must match this list verbatim.
pub const EARLY_PROD_FEATURE_NAMES: [&str; EARLY_PROD_FEATURE_COUNT] = [
    "is_scripted_choice",
    "scripted_rank_inv",
    "bucket_settler",
    "bucket_military",
    "bucket_walls",
    "bucket_district",
    "bucket_building",
    "bucket_civilian",
    "is_ranged_military",
    "is_campus_or_holy_site",
    "is_encampment",
    "is_builder",
    "is_scout",
    "is_trader",
    "turns_to_complete",
    "item_cost_norm",
    "ix_walls_x_threat",
    "ix_walls_x_frontier",
    "ix_military_x_threat",
    "ix_military_x_power_gap",
    "ix_military_x_early",
    "ix_settler_x_safe_early",
    "ix_settler_x_pop",
    "ix_settler_x_capital",
    "ix_settler_x_threat",
    "ix_district_x_peace",
    "ix_district_x_infra",
    "ix_building_x_capital",
    "ix_building_x_infra",
    "ix_builder_x_tile_pressure",
    "ix_scout_x_early",
    "ix_turns_x_threat",
];

/// High-leverage strategic bucket for an early-game (turns 1–60) city
/// production candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EarlyProdBucket {
    Settler,
    Military,
    Walls,
    District,
    Building,
    Civilian,
    Other,
}

impl EarlyProdBucket {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Settler => "settler",
            Self::Military => "military",
            Self::Walls => "walls",
            Self::District => "district",
            Self::Building => "building",
            Self::Civilian => "civilian",
            Self::Other => "other",
        }
    }
}

/// Classify any legal production [`Item`] into its strategic early-game bucket.
pub fn classify_early_prod_bucket(g: &Game, item: &Item) -> EarlyProdBucket {
    match item {
        Item::Unit { unit } => {
            if *unit == "settler" {
                EarlyProdBucket::Settler
            } else if *unit == "builder" || *unit == "trader" {
                EarlyProdBucket::Civilian
            } else if let Some(spec) = g.rules.units.get(*unit) {
                if spec.promotion_class == "recon" {
                    EarlyProdBucket::Civilian
                } else if spec.class == "military" {
                    EarlyProdBucket::Military
                } else {
                    EarlyProdBucket::Other
                }
            } else {
                EarlyProdBucket::Other
            }
        }
        Item::Building { building } => {
            if g.rules.is_wall(*building) {
                EarlyProdBucket::Walls
            } else {
                EarlyProdBucket::Building
            }
        }
        Item::District { .. } => EarlyProdBucket::District,
        _ => EarlyProdBucket::Other,
    }
}

/// Extracted fog-honest features for one early production queue candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EarlyProdFeatures {
    pub values: [f64; EARLY_PROD_FEATURE_COUNT],
}

impl EarlyProdFeatures {
    #[inline]
    pub fn as_slice(&self) -> &[f64] {
        &self.values
    }
}

/// Precomputed city & empire fog-honest context shared across all candidate
/// items evaluated for a single city production decision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EarlyProdContext {
    pub turn_norm: f64,
    pub own_cities_norm: f64,
    pub is_capital: f64,
    pub city_pop_norm: f64,
    pub visible_enemy_near_city: f64,
    pub visible_enemy_near_empire: f64,
    pub nearest_foreign_city_prox: f64,
    pub active_major_wars: f64,
    pub ln_military_power_ratio: f64,
    pub city_has_walls: f64,
    pub city_infra_density: f64,
    pub worker_tile_pressure: f64,
}

/// Strictly fog-honest public HUD military strength reader.
///
/// For `viewer`, returns own military power. For met rivals, reads ONLY the
/// frozen public Civ VI HUD ribbon figure (`observed_military_power`) when
/// available, never live hidden rival treasuries (`players[other].gold`) or
/// unseen units. When called on an unprojected board without
/// `observed_military_power`, counts only units visible to `viewer`.
fn public_hud_military_power(
    g: &Game,
    viewer: usize,
    other: usize,
    is_visible: &impl Fn(Pos) -> bool,
) -> f64 {
    if other == viewer {
        return g.military_power(viewer).max(0.0);
    }
    if !g.has_met(viewer, other) {
        return 0.0;
    }
    if let Some(&hud) = g.observed_military_power.get(&other) {
        return hud.max(0.0);
    }
    let mut visible_sum = 0.0;
    for unit in g.units.values() {
        if unit.owner != other {
            continue;
        }
        if !is_visible(unit.pos) || !g.unit_visible_to(unit.id, viewer) {
            continue;
        }
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military" {
            continue;
        }
        visible_sum += effective_strength(g.unit_strength(unit, false), unit.hp).max(1.0);
    }
    visible_sum
}

impl EarlyProdContext {
    /// Extract the strictly fog-honest city and empire defensive/economic
    /// context for city `cid` of player `pid`.
    ///
    /// Fog-honesty guarantees:
    /// - Never reads unexplored tiles (`!explored.contains(&p)` or
    ///   `terrain == "unknown"`).
    /// - Rival units are read ONLY when `is_visible(u.pos)` AND
    ///   `g.unit_visible_to(u.id, pid)`.
    /// - Foreign cities are read ONLY when `explored.contains(&city.pos)`
    ///   (position only; never live hidden walls, pop, or queues).
    /// - Rival military strength reads ONLY `observed_military_power` (public
    ///   HUD ribbon for met rivals) and never live hidden rival treasuries.
    /// - Resource bonuses on own unimproved tiles check `resource_visible_to`.
    pub fn extract_with_visibility(
        g: &Game,
        pid: usize,
        cid: u32,
        is_visible: impl Fn(Pos) -> bool,
    ) -> Self {
        let player = &g.players[pid];
        let explored = &player.explored;
        let city = &g.cities[&cid];
        let city_pos = city.pos;

        let mut own_city_positions: Vec<Pos> = Vec::new();
        let mut nearest_foreign_dist = i32::MAX;
        for c in g.cities.values() {
            if c.owner == pid {
                own_city_positions.push(c.pos);
            } else if explored.contains(&c.pos)
                && g.players
                    .get(c.owner)
                    .is_some_and(|pl| pl.alive && pl.is_major())
            {
                let d = g.wdist(city_pos, c.pos);
                if d < nearest_foreign_dist {
                    nearest_foreign_dist = d;
                }
            }
        }

        let mut enemy_near_city = 0.0_f64;
        let mut enemy_near_empire = 0.0_f64;
        let mut own_builders = 0usize;
        for unit in g.units.values() {
            if unit.owner == pid {
                if unit.kind == "builder" {
                    own_builders += 1;
                }
                continue;
            }
            if !is_visible(unit.pos) || !g.unit_visible_to(unit.id, pid) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" {
                continue;
            }
            let weight = if g.is_at_war(pid, unit.owner) || g.players[unit.owner].is_barbarian {
                1.0
            } else if g.players[unit.owner].is_major() && !g.same_team(pid, unit.owner) {
                0.35
            } else {
                0.0
            };
            if weight <= 0.0 {
                continue;
            }
            let eff = effective_strength(g.unit_strength(unit, false), unit.hp).max(1.0);
            let d_city = g.wdist_capped(unit.pos, city_pos, 7);
            if d_city <= 5 {
                let prox = (6 - d_city) as f64 / 5.0;
                enemy_near_city += weight * eff * prox;
            }
            let mut min_emp_dist = d_city;
            for &op in &own_city_positions {
                let d = g.wdist_capped(unit.pos, op, 7);
                if d < min_emp_dist {
                    min_emp_dist = d;
                }
            }
            if min_emp_dist <= 6 {
                let prox = (7 - min_emp_dist) as f64 / 6.0;
                enemy_near_empire += weight * eff * prox;
            }
        }

        let mut active_wars = 0usize;
        let mut max_met_rival_power = 0.0_f64;
        for other in &g.players {
            if other.id == pid || !other.alive || !other.is_major() {
                continue;
            }
            if g.is_at_war(pid, other.id) {
                active_wars += 1;
            }
            if g.has_met(pid, other.id) {
                let p = public_hud_military_power(g, pid, other.id, &is_visible);
                if p > max_met_rival_power {
                    max_met_rival_power = p;
                }
            }
        }
        let own_power = public_hud_military_power(g, pid, pid, &is_visible);
        let ln_military_power_ratio = if max_met_rival_power > 0.0 {
            libm::log((own_power + 10.0) / (max_met_rival_power + 10.0)).clamp(-2.5, 2.5)
        } else {
            0.0
        };

        // Unimproved workable owned land tiles in this city's ring 1..=3.
        let mountain_name = crate::name!("mountain");
        let mut unimproved_score = 0.0_f64;
        g.map.for_each_disk(city_pos, 3, |p| {
            if p == city_pos || !explored.contains(&p) {
                return;
            }
            let Some(tile) = g.map.get(p) else {
                return;
            };
            if tile.terrain.as_str() == "unknown" || tile.owner_city != Some(cid) {
                return;
            }
            if g.rules.is_water(tile)
                || !g.rules.is_passable(tile)
                || tile.terrain == mountain_name
                || g.tile_is_natural_wonder(tile)
                || tile.improvement.is_some()
                || city.districts.iter().any(|(_, dp)| *dp == p)
            {
                return;
            }
            unimproved_score += 1.0;
            if let Some(res) = tile.resource {
                if g.resource_visible_to(pid, res) {
                    unimproved_score += 0.5;
                }
            }
        });
        let worker_tile_pressure = (unimproved_score
            / ((city.pop.max(1) as f64 + 1.0) * (1.0 + own_builders as f64)))
            .clamp(0.0, 2.0);

        Self {
            turn_norm: (g.turn as f64 / EARLY_PROD_MAX_TURN as f64).clamp(0.0, 1.5),
            own_cities_norm: (own_city_positions.len() as f64 / 6.0).clamp(0.0, 2.0),
            is_capital: if city.is_capital { 1.0 } else { 0.0 },
            city_pop_norm: (city.pop.max(1) as f64 / 8.0).clamp(0.0, 2.0),
            visible_enemy_near_city: (enemy_near_city / 100.0).clamp(0.0, 2.5),
            visible_enemy_near_empire: (enemy_near_empire / 150.0).clamp(0.0, 2.5),
            nearest_foreign_city_prox: if nearest_foreign_dist == i32::MAX {
                0.0
            } else {
                (1.0 - nearest_foreign_dist as f64 / 16.0).clamp(0.0, 1.0)
            },
            active_major_wars: (active_wars as f64 / 3.0).clamp(0.0, 1.5),
            ln_military_power_ratio,
            city_has_walls: if g.city_max_wall_hp(city) > 0 {
                1.0
            } else {
                0.0
            },
            city_infra_density: ((city.districts.len() + city.buildings.len()) as f64 / 6.0)
                .clamp(0.0, 2.0),
            worker_tile_pressure,
        }
    }
}

/// Extract all 32 strictly fog-honest features for one production candidate
/// `item` in city `cid` given precomputed [`EarlyProdContext`].
pub fn extract_early_prod_features_with_context(
    g: &Game,
    pid: usize,
    cid: u32,
    item: &Item,
    ctx: &EarlyProdContext,
    is_scripted_choice: bool,
    scripted_rank: usize,
) -> EarlyProdFeatures {
    let bucket = classify_early_prod_bucket(g, item);
    let bucket_settler = if bucket == EarlyProdBucket::Settler {
        1.0
    } else {
        0.0
    };
    let bucket_military = if bucket == EarlyProdBucket::Military {
        1.0
    } else {
        0.0
    };
    let bucket_walls = if bucket == EarlyProdBucket::Walls {
        1.0
    } else {
        0.0
    };
    let bucket_district = if bucket == EarlyProdBucket::District {
        1.0
    } else {
        0.0
    };
    let bucket_building = if bucket == EarlyProdBucket::Building {
        1.0
    } else {
        0.0
    };
    let bucket_civilian = if bucket == EarlyProdBucket::Civilian {
        1.0
    } else {
        0.0
    };

    let (is_ranged_military, is_builder, is_scout, is_trader) = match item {
        Item::Unit { unit } => {
            let spec = g.rules.units.get(*unit);
            let ranged = spec.is_some_and(|s| s.class == "military" && s.ranged_strength > 0.0);
            let scout = spec.is_some_and(|s| s.promotion_class == "recon");
            (
                if ranged { 1.0 } else { 0.0 },
                if *unit == "builder" { 1.0 } else { 0.0 },
                if scout { 1.0 } else { 0.0 },
                if *unit == "trader" { 1.0 } else { 0.0 },
            )
        }
        _ => (0.0, 0.0, 0.0, 0.0),
    };

    let (is_campus_or_holy_site, is_encampment) = match item {
        Item::District { district, .. } => {
            let fam = g.district_family(*district);
            (
                if fam == "campus" || fam == "holy_site" {
                    1.0
                } else {
                    0.0
                },
                if fam == "encampment" { 1.0 } else { 0.0 },
            )
        }
        _ => (0.0, 0.0),
    };

    let remaining_cost = g.item_remaining_cost_for_city(pid, cid, item).max(0.0);
    let city_prod = g.city_production_for_item(cid, item).max(1.0);
    let turns_to_complete = ((remaining_cost / city_prod) / 15.0).clamp(0.0, 2.0);
    let item_cost_norm = (remaining_cost / 120.0).clamp(0.0, 2.5);

    let war_pressure = ctx.active_major_wars.min(1.0);
    let threat_local =
        (ctx.visible_enemy_near_city + 0.75 * war_pressure + 0.5 * ctx.nearest_foreign_city_prox)
            .clamp(0.0, 2.5);
    let threat_empire = (ctx.visible_enemy_near_empire
        + 0.75 * war_pressure
        + 0.5 * (-ctx.ln_military_power_ratio).max(0.0))
    .clamp(0.0, 2.5);
    let peace_safe = ((1.0 - war_pressure)
        * (1.0 - (ctx.visible_enemy_near_empire / 1.5).clamp(0.0, 1.0)))
    .clamp(0.0, 1.0);
    let low_infra = (1.0 - (ctx.city_infra_density / 1.5).clamp(0.0, 1.0)).clamp(0.0, 1.0);

    let ix_walls_x_threat = bucket_walls * threat_local * (1.0 - ctx.city_has_walls);
    let ix_walls_x_frontier =
        bucket_walls * ctx.nearest_foreign_city_prox * (1.0 - ctx.city_has_walls);
    let ix_military_x_threat = bucket_military * threat_empire;
    let ix_military_x_power_gap = bucket_military * (-ctx.ln_military_power_ratio).clamp(-1.5, 2.0);
    let ix_military_x_early = bucket_military * (1.0 - ctx.turn_norm.min(1.0));
    let ix_settler_x_safe_early =
        bucket_settler * peace_safe * (1.0 - ctx.own_cities_norm.min(1.0));
    let ix_settler_x_pop = bucket_settler * ctx.city_pop_norm;
    let ix_settler_x_capital = bucket_settler * ctx.is_capital;
    let ix_settler_x_threat = bucket_settler * threat_empire;
    let ix_district_x_peace = bucket_district * peace_safe * ctx.turn_norm.min(1.0);
    let ix_district_x_infra = bucket_district * low_infra;
    let ix_building_x_capital = bucket_building * ctx.is_capital * low_infra;
    let ix_building_x_infra = bucket_building * low_infra;
    let ix_builder_x_tile_pressure = is_builder * ctx.worker_tile_pressure * peace_safe;
    let ix_scout_x_early =
        is_scout * (1.0 - ctx.turn_norm.min(1.0)) * (1.0 - 0.5 * ctx.nearest_foreign_city_prox);
    let ix_turns_x_threat = turns_to_complete * threat_local;

    EarlyProdFeatures {
        values: [
            if is_scripted_choice { 1.0 } else { 0.0 },
            1.0 / (1.0 + scripted_rank as f64),
            bucket_settler,
            bucket_military,
            bucket_walls,
            bucket_district,
            bucket_building,
            bucket_civilian,
            is_ranged_military,
            is_campus_or_holy_site,
            is_encampment,
            is_builder,
            is_scout,
            is_trader,
            turns_to_complete,
            item_cost_norm,
            ix_walls_x_threat,
            ix_walls_x_frontier,
            ix_military_x_threat,
            ix_military_x_power_gap,
            ix_military_x_early,
            ix_settler_x_safe_early,
            ix_settler_x_pop,
            ix_settler_x_capital,
            ix_settler_x_threat,
            ix_district_x_peace,
            ix_district_x_infra,
            ix_building_x_capital,
            ix_building_x_infra,
            ix_builder_x_tile_pressure,
            ix_scout_x_early,
            ix_turns_x_threat,
        ],
    }
}

/// Convenience wrapper computing visibility and context once for a single
/// production candidate `item` in city `cid`.
pub fn extract_early_prod_features(
    g: &Game,
    pid: usize,
    cid: u32,
    item: &Item,
    is_scripted_choice: bool,
    scripted_rank: usize,
) -> EarlyProdFeatures {
    let vis = g.player_visibility(pid);
    let ctx = EarlyProdContext::extract_with_visibility(g, pid, cid, |pos| vis.contains(&pos));
    extract_early_prod_features_with_context(
        g,
        pid,
        cid,
        item,
        &ctx,
        is_scripted_choice,
        scripted_rank,
    )
}

/// Schema-validated, listwise softmax-margin linear ranker over
/// [`EarlyProdFeatures`] (turns 1–60 early production queue domain).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct EarlyProdRanker {
    pub schema: String,
    pub feature_names: Vec<String>,
    pub feature_means: Vec<f64>,
    pub feature_stds: Vec<f64>,
    pub weights: Vec<f64>,
    #[serde(default)]
    pub bias: f64,
    pub temperature: f64,
    /// Listwise softmax probability margin threshold `P_softmax(best) - P_softmax(expert)`
    /// strictly in `(0.0, 1.0)`.
    pub min_margin: f64,
    /// Turns of scripted play that followed each choice when its payoff was
    /// measured. The payoffs say nothing about a second override inside that
    /// time, so the controller makes none. `0` (artifacts written before this
    /// field) sets no limit.
    #[serde(default)]
    pub horizon_turns: u32,
}

impl EarlyProdRanker {
    /// Validate every schema, dimension, feature-name, and finiteness invariant.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != EARLY_PROD_RANKER_SCHEMA {
            return Err(format!(
                "unsupported early-prod ranker schema {:?}; expected {:?}",
                self.schema, EARLY_PROD_RANKER_SCHEMA
            ));
        }
        if self.feature_names.len() != EARLY_PROD_FEATURE_COUNT
            || self.feature_means.len() != EARLY_PROD_FEATURE_COUNT
            || self.feature_stds.len() != EARLY_PROD_FEATURE_COUNT
            || self.weights.len() != EARLY_PROD_FEATURE_COUNT
        {
            return Err(format!(
                "early-prod ranker feature dimensions must all equal {EARLY_PROD_FEATURE_COUNT}"
            ));
        }
        for (idx, expected) in EARLY_PROD_FEATURE_NAMES.iter().enumerate() {
            if self.feature_names[idx] != *expected {
                return Err(format!(
                    "early-prod feature name mismatch at index {idx}: got {:?}, expected {:?}",
                    self.feature_names[idx], expected
                ));
            }
        }
        if !self.feature_means.iter().all(|v| v.is_finite()) {
            return Err("non-finite early-prod feature mean".into());
        }
        if !self.feature_stds.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("early-prod feature stds must be strictly positive and finite".into());
        }
        if !self.weights.iter().all(|v| v.is_finite()) || !self.bias.is_finite() {
            return Err("non-finite early-prod weight or bias".into());
        }
        if !self.temperature.is_finite() || self.temperature <= 0.0 {
            return Err("early-prod temperature must be strictly positive and finite".into());
        }
        if !self.min_margin.is_finite() || self.min_margin <= 0.0 || self.min_margin >= 1.0 {
            return Err("early-prod min_margin must be finite and strictly in (0.0, 1.0)".into());
        }
        Ok(())
    }

    /// Parse and validate a JSON early-prod ranker artifact.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(raw)
            .map_err(|err| format!("invalid early-prod ranker JSON: {err}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    /// Load and validate a JSON early-prod ranker artifact from disk.
    pub fn load_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        Self::from_json(&raw)
    }

    /// Deterministic, allocation-free linear score for one production candidate.
    #[inline]
    pub fn score_features(&self, features: &[f64; EARLY_PROD_FEATURE_COUNT]) -> Option<f64> {
        let mut acc = self.bias;
        for (i, &x) in features.iter().enumerate() {
            if !x.is_finite() {
                return None;
            }
            let z = (x - self.feature_means[i]) / self.feature_stds[i];
            acc += self.weights[i] * z;
        }
        acc.is_finite().then_some(acc)
    }

    /// Rank candidate production items against `expert_index` using full-pool
    /// stack-allocated listwise softmax margin gating (`libm::exp`).
    pub fn rank_candidates(
        &self,
        candidates: &[EarlyProdFeatures],
        expert_index: usize,
    ) -> Option<RankDecision> {
        if candidates.is_empty() || expert_index >= candidates.len() {
            return None;
        }
        if candidates.len() <= STACK_POOL_CAP {
            let mut scores = [0.0; STACK_POOL_CAP];
            let n = candidates.len();
            for i in 0..n {
                scores[i] = self.score_features(&candidates[i].values)?;
            }
            rank_scores(
                &scores[..n],
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        } else {
            let mut scores = Vec::with_capacity(candidates.len());
            for c in candidates {
                scores.push(self.score_features(&c.values)?);
            }
            rank_scores(
                &scores,
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        }
    }
}

/// Number of fog-honest features per candidate production item in the turns
/// `61+` mid/late production queue domain.
pub const MID_LATE_PROD_FEATURE_COUNT: usize = 28;

/// Canonical feature names in exact vector order for [`MidLateProdRanker`].
/// Every loaded artifact must match this list verbatim.
pub const MID_LATE_PROD_FEATURE_NAMES: [&str; MID_LATE_PROD_FEATURE_COUNT] = [
    "is_scripted_choice",
    "scripted_rank_inv",
    "bucket_victory_project",
    "bucket_district",
    "bucket_building",
    "bucket_military",
    "bucket_civilian",
    "bucket_wonder_or_defense",
    "is_space_race_item",
    "is_spy_or_builder_or_trader",
    "is_siege_or_air_military",
    "is_science_or_prod_infra",
    "is_culture_or_trade_infra",
    "turns_to_complete",
    "item_cost_norm",
    "ix_space_x_late_turn",
    "ix_space_x_own_space_stage",
    "ix_space_x_high_prod_city",
    "ix_spy_x_rival_space_threat",
    "ix_builder_x_chop_and_tiles",
    "ix_trader_x_route_slack",
    "ix_military_x_threat",
    "ix_military_x_power_gap",
    "ix_siege_air_x_active_war",
    "ix_sci_prod_infra_x_runway",
    "ix_cult_trade_infra_x_peace",
    "ix_defense_x_local_threat",
    "ix_turns_x_urgency",
];

/// High-leverage strategic bucket for a mid/late-game (turns `61+`) city
/// production candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MidLateProdBucket {
    VictoryProject,
    District,
    Building,
    Military,
    Civilian,
    WonderOrDefense,
    Other,
}

impl MidLateProdBucket {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::VictoryProject => "victory_project",
            Self::District => "district",
            Self::Building => "building",
            Self::Military => "military",
            Self::Civilian => "civilian",
            Self::WonderOrDefense => "wonder_or_defense",
            Self::Other => "other",
        }
    }
}

fn is_space_race_project_name(name: &str) -> bool {
    Game::is_space_race_project(name)
}

/// Classify any legal production [`Item`] into its strategic mid/late-game bucket.
pub fn classify_mid_late_prod_bucket(g: &Game, item: &Item) -> MidLateProdBucket {
    match item {
        Item::Project { .. } => MidLateProdBucket::VictoryProject,
        Item::District { district, .. } => {
            if g.district_family(*district) == "spaceport" {
                MidLateProdBucket::VictoryProject
            } else {
                MidLateProdBucket::District
            }
        }
        Item::Building { building } => {
            if g.rules.is_wall(*building) {
                MidLateProdBucket::WonderOrDefense
            } else {
                MidLateProdBucket::Building
            }
        }
        Item::Wonder { .. } | Item::Repair { .. } => MidLateProdBucket::WonderOrDefense,
        Item::Unit { unit } => {
            if matches!(
                unit.as_str(),
                "builder" | "trader" | "spy" | "settler" | "naturalist" | "rock_band"
            ) {
                MidLateProdBucket::Civilian
            } else if let Some(spec) = g.rules.units.get(*unit) {
                if spec.promotion_class == "recon" {
                    MidLateProdBucket::Civilian
                } else if spec.class == "military" {
                    MidLateProdBucket::Military
                } else {
                    MidLateProdBucket::Other
                }
            } else {
                MidLateProdBucket::Other
            }
        }
        _ => MidLateProdBucket::Other,
    }
}

/// Extracted fog-honest features for one mid/late production queue candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MidLateProdFeatures {
    pub values: [f64; MID_LATE_PROD_FEATURE_COUNT],
}

impl MidLateProdFeatures {
    #[inline]
    pub fn as_slice(&self) -> &[f64] {
        &self.values
    }
}

/// Precomputed city & empire fog-honest context shared across all candidate
/// items evaluated for a single mid/late city production decision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MidLateProdContext {
    pub late_turn_progress: f64,
    pub own_space_stages_norm: f64,
    pub rival_space_race_threat: f64,
    pub chop_and_tile_pressure: f64,
    pub trade_route_slack: f64,
    pub visible_enemy_near_city: f64,
    pub visible_enemy_near_empire: f64,
    pub nearest_foreign_city_prox: f64,
    pub active_major_wars: f64,
    pub ln_military_power_ratio: f64,
    pub city_has_walls: f64,
}

impl MidLateProdContext {
    /// Extract strictly fog-honest mid/late city, victory-clock, and threat
    /// context for city `cid` of player `pid`.
    pub fn extract_with_visibility(
        g: &Game,
        pid: usize,
        cid: u32,
        is_visible: impl Fn(Pos) -> bool,
    ) -> Self {
        let player = &g.players[pid];
        let explored = &player.explored;
        let city = &g.cities[&cid];
        let city_pos = city.pos;

        let mut own_city_positions: Vec<Pos> = Vec::new();
        let mut nearest_foreign_dist = i32::MAX;
        let mut trade_hub_count = 0usize;
        for c in g.cities.values() {
            if c.owner == pid {
                own_city_positions.push(c.pos);
                let has_trade_district = c.districts.iter().any(|(d, _)| {
                    matches!(g.district_family(*d).as_str(), "commercial_hub" | "harbor")
                });
                if has_trade_district {
                    trade_hub_count += 1;
                }
            } else if explored.contains(&c.pos)
                && g.players
                    .get(c.owner)
                    .is_some_and(|pl| pl.alive && pl.is_major())
            {
                let d = g.wdist(city_pos, c.pos);
                if d < nearest_foreign_dist {
                    nearest_foreign_dist = d;
                }
            }
        }

        let mut enemy_near_city = 0.0_f64;
        let mut enemy_near_empire = 0.0_f64;
        let mut own_builders = 0usize;
        let mut own_traders = 0usize;
        for unit in g.units.values() {
            if unit.owner == pid {
                if unit.kind == "builder" {
                    own_builders += 1;
                } else if unit.kind == "trader" {
                    own_traders += 1;
                }
                continue;
            }
            if !is_visible(unit.pos) || !g.unit_visible_to(unit.id, pid) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" {
                continue;
            }
            let weight = if g.is_at_war(pid, unit.owner) || g.players[unit.owner].is_barbarian {
                1.0
            } else if g.players[unit.owner].is_major() && !g.same_team(pid, unit.owner) {
                0.35
            } else {
                0.0
            };
            if weight <= 0.0 {
                continue;
            }
            let eff = effective_strength(g.unit_strength(unit, false), unit.hp).max(1.0);
            let d_city = g.wdist_capped(unit.pos, city_pos, 7);
            if d_city <= 5 {
                let prox = (6 - d_city) as f64 / 5.0;
                enemy_near_city += weight * eff * prox;
            }
            let mut min_emp_dist = d_city;
            for &op in &own_city_positions {
                let d = g.wdist_capped(unit.pos, op, 7);
                if d < min_emp_dist {
                    min_emp_dist = d;
                }
            }
            if min_emp_dist <= 6 {
                let prox = (7 - min_emp_dist) as f64 / 6.0;
                enemy_near_empire += weight * eff * prox;
            }
        }

        let mut active_wars = 0usize;
        let mut max_met_rival_power = 0.0_f64;
        let mut max_rival_space_stages = 0usize;
        for other in &g.players {
            if other.id == pid || !other.alive || !other.is_major() {
                continue;
            }
            if g.is_at_war(pid, other.id) {
                active_wars += 1;
            }
            if g.has_met(pid, other.id) {
                let p = public_hud_military_power(g, pid, other.id, &is_visible);
                if p > max_met_rival_power {
                    max_met_rival_power = p;
                }
                let stages = other.science_projects.len();
                if stages > max_rival_space_stages {
                    max_rival_space_stages = stages;
                }
            }
        }
        let own_power = public_hud_military_power(g, pid, pid, &is_visible);
        let ln_military_power_ratio = if max_met_rival_power > 0.0 {
            libm::log((own_power + 10.0) / (max_met_rival_power + 10.0)).clamp(-2.5, 2.5)
        } else {
            0.0
        };

        let mountain_name = crate::name!("mountain");
        let mut chop_and_tile_score = 0.0_f64;
        g.map.for_each_disk(city_pos, 3, |p| {
            if p == city_pos || !explored.contains(&p) {
                return;
            }
            let Some(tile) = g.map.get(p) else {
                return;
            };
            if tile.terrain.as_str() == "unknown" || tile.owner_city != Some(cid) {
                return;
            }
            if g.rules.is_water(tile)
                || !g.rules.is_passable(tile)
                || tile.terrain == mountain_name
                || g.tile_is_natural_wonder(tile)
                || city.districts.iter().any(|(_, dp)| *dp == p)
            {
                return;
            }
            if tile.improvement.is_none() {
                chop_and_tile_score += 1.0;
                if let Some(res) = tile.resource {
                    if g.resource_visible_to(pid, res) {
                        chop_and_tile_score += 0.5;
                    }
                }
            }
            if tile
                .feature
                .is_some_and(|feat| matches!(feat.as_str(), "woods" | "rainforest" | "marsh"))
                && tile.improvement.is_none()
            {
                chop_and_tile_score += 0.75;
            }
        });
        let chop_and_tile_pressure = (chop_and_tile_score
            / ((city.pop.max(1) as f64 + 1.0) * (1.0 + own_builders as f64)))
            .clamp(0.0, 2.5);

        let approx_route_cap = 1usize.saturating_add(trade_hub_count);
        let trade_route_slack =
            (approx_route_cap.saturating_sub(own_traders) as f64 / 3.0).clamp(0.0, 1.5);

        Self {
            late_turn_progress: (g.turn.saturating_sub(EARLY_PROD_MAX_TURN) as f64 / 140.0)
                .clamp(0.0, 1.5),
            own_space_stages_norm: (player.science_projects.len() as f64 / 4.0).clamp(0.0, 1.5),
            rival_space_race_threat: (max_rival_space_stages as f64 / 3.0).clamp(0.0, 1.5),
            chop_and_tile_pressure,
            trade_route_slack,
            visible_enemy_near_city: (enemy_near_city / 120.0).clamp(0.0, 2.5),
            visible_enemy_near_empire: (enemy_near_empire / 180.0).clamp(0.0, 2.5),
            nearest_foreign_city_prox: if nearest_foreign_dist == i32::MAX {
                0.0
            } else {
                (1.0 - nearest_foreign_dist as f64 / 16.0).clamp(0.0, 1.0)
            },
            active_major_wars: (active_wars as f64 / 3.0).clamp(0.0, 1.5),
            ln_military_power_ratio,
            city_has_walls: if g.city_max_wall_hp(city) > 0 {
                1.0
            } else {
                0.0
            },
        }
    }
}

/// Extract all 28 strictly fog-honest features for one mid/late production
/// candidate `item` in city `cid` given precomputed [`MidLateProdContext`].
pub fn extract_mid_late_prod_features_with_context(
    g: &Game,
    pid: usize,
    cid: u32,
    item: &Item,
    ctx: &MidLateProdContext,
    is_scripted_choice: bool,
    scripted_rank: usize,
) -> MidLateProdFeatures {
    let bucket = classify_mid_late_prod_bucket(g, item);
    let bucket_victory_project = if bucket == MidLateProdBucket::VictoryProject {
        1.0
    } else {
        0.0
    };
    let bucket_district = if bucket == MidLateProdBucket::District {
        1.0
    } else {
        0.0
    };
    let bucket_building = if bucket == MidLateProdBucket::Building {
        1.0
    } else {
        0.0
    };
    let bucket_military = if bucket == MidLateProdBucket::Military {
        1.0
    } else {
        0.0
    };
    let bucket_civilian = if bucket == MidLateProdBucket::Civilian {
        1.0
    } else {
        0.0
    };
    let bucket_wonder_or_defense = if bucket == MidLateProdBucket::WonderOrDefense {
        1.0
    } else {
        0.0
    };

    let is_space_race_item = match item {
        Item::District { district, .. } if g.district_family(*district) == "spaceport" => 1.0,
        Item::Project { project } if is_space_race_project_name(project.as_str()) => 1.0,
        _ => 0.0,
    };

    let (is_spy, is_builder, is_trader, is_siege_or_air_military): (f64, f64, f64, f64) = match item
    {
        Item::Unit { unit } => {
            let spec = g.rules.units.get(*unit);
            let siege_or_air = spec.is_some_and(|s| {
                s.class == "military"
                    && (s.domain.as_deref() == Some("air")
                        || s.promotion_class == "siege"
                        || s.bombard_strength > 0.0)
            });
            (
                if *unit == "spy" { 1.0 } else { 0.0 },
                if *unit == "builder" { 1.0 } else { 0.0 },
                if *unit == "trader" { 1.0 } else { 0.0 },
                if siege_or_air { 1.0 } else { 0.0 },
            )
        }
        _ => (0.0, 0.0, 0.0, 0.0),
    };
    let is_spy_or_builder_or_trader = (is_spy + is_builder + is_trader).min(1.0);

    let (is_science_or_prod_infra, is_culture_or_trade_infra, is_wall_or_repair) = match item {
        Item::District { district, .. } => {
            let fam = g.district_family(*district);
            (
                if matches!(fam.as_str(), "campus" | "industrial_zone") {
                    1.0
                } else {
                    0.0
                },
                if matches!(fam.as_str(), "theater" | "commercial_hub" | "harbor") {
                    1.0
                } else {
                    0.0
                },
                0.0,
            )
        }
        Item::Building { building } => {
            if g.rules.is_wall(*building) {
                (0.0, 0.0, 1.0)
            } else {
                let dist_fam = g
                    .rules
                    .buildings
                    .get(*building)
                    .and_then(|b| b.district.as_ref())
                    .map(|d| g.district_family(*d).as_str())
                    .unwrap_or("");
                (
                    if matches!(dist_fam, "campus" | "industrial_zone") {
                        1.0
                    } else {
                        0.0
                    },
                    if matches!(dist_fam, "theater" | "commercial_hub" | "harbor") {
                        1.0
                    } else {
                        0.0
                    },
                    0.0,
                )
            }
        }
        Item::Repair { .. } => (0.0, 0.0, 1.0),
        _ => (0.0, 0.0, 0.0),
    };

    let remaining_cost = g.item_remaining_cost_for_city(pid, cid, item).max(0.0);
    let city_prod = g.city_production_for_item(cid, item).max(1.0);
    let city_prod_norm = (city_prod / 60.0).clamp(0.0, 2.5);
    let turns_to_complete = ((remaining_cost / city_prod) / 15.0).clamp(0.0, 2.5);
    let item_cost_norm = (remaining_cost / 400.0).clamp(0.0, 2.5);

    let war_pressure = ctx.active_major_wars.min(1.0);
    let threat_local =
        (ctx.visible_enemy_near_city + 0.75 * war_pressure + 0.4 * ctx.nearest_foreign_city_prox)
            .clamp(0.0, 2.5);
    let threat_empire = (ctx.visible_enemy_near_empire
        + 0.75 * war_pressure
        + 0.5 * (-ctx.ln_military_power_ratio).max(0.0))
    .clamp(0.0, 2.5);
    let peace_safe = ((1.0 - war_pressure)
        * (1.0 - (ctx.visible_enemy_near_empire / 1.5).clamp(0.0, 1.0)))
    .clamp(0.0, 1.0);

    let ix_space_x_late_turn = is_space_race_item * ctx.late_turn_progress;
    let ix_space_x_own_space_stage = is_space_race_item * (0.5 + ctx.own_space_stages_norm);
    let ix_space_x_high_prod_city = is_space_race_item * city_prod_norm;
    let ix_spy_x_rival_space_threat = is_spy * (0.4 + ctx.rival_space_race_threat);
    let ix_builder_x_chop_and_tiles = is_builder * ctx.chop_and_tile_pressure * peace_safe;
    let ix_trader_x_route_slack = is_trader * ctx.trade_route_slack;
    let ix_military_x_threat = bucket_military * threat_empire;
    let ix_military_x_power_gap = bucket_military * (-ctx.ln_military_power_ratio).clamp(-1.5, 2.0);
    let ix_siege_air_x_active_war = is_siege_or_air_military * (0.3 + war_pressure);
    let ix_sci_prod_infra_x_runway = is_science_or_prod_infra
        * (1.2 - 0.6 * ctx.late_turn_progress).clamp(0.2, 1.2)
        * peace_safe;
    let ix_cult_trade_infra_x_peace = is_culture_or_trade_infra * peace_safe;
    let ix_defense_x_local_threat =
        is_wall_or_repair * threat_local * (1.0 - 0.5 * ctx.city_has_walls);
    let ix_turns_x_urgency =
        turns_to_complete * (threat_local + ctx.rival_space_race_threat).clamp(0.0, 2.5);

    MidLateProdFeatures {
        values: [
            if is_scripted_choice { 1.0 } else { 0.0 },
            1.0 / (1.0 + scripted_rank as f64),
            bucket_victory_project,
            bucket_district,
            bucket_building,
            bucket_military,
            bucket_civilian,
            bucket_wonder_or_defense,
            is_space_race_item,
            is_spy_or_builder_or_trader,
            is_siege_or_air_military,
            is_science_or_prod_infra,
            is_culture_or_trade_infra,
            turns_to_complete,
            item_cost_norm,
            ix_space_x_late_turn,
            ix_space_x_own_space_stage,
            ix_space_x_high_prod_city,
            ix_spy_x_rival_space_threat,
            ix_builder_x_chop_and_tiles,
            ix_trader_x_route_slack,
            ix_military_x_threat,
            ix_military_x_power_gap,
            ix_siege_air_x_active_war,
            ix_sci_prod_infra_x_runway,
            ix_cult_trade_infra_x_peace,
            ix_defense_x_local_threat,
            ix_turns_x_urgency,
        ],
    }
}

/// Convenience wrapper computing visibility and context once for a single
/// mid/late production candidate `item` in city `cid`.
pub fn extract_mid_late_prod_features(
    g: &Game,
    pid: usize,
    cid: u32,
    item: &Item,
    is_scripted_choice: bool,
    scripted_rank: usize,
) -> MidLateProdFeatures {
    let vis = g.player_visibility(pid);
    let ctx = MidLateProdContext::extract_with_visibility(g, pid, cid, |pos| vis.contains(&pos));
    extract_mid_late_prod_features_with_context(
        g,
        pid,
        cid,
        item,
        &ctx,
        is_scripted_choice,
        scripted_rank,
    )
}

/// Schema-validated, listwise Plackett-Luce softmax-margin linear ranker over
/// [`MidLateProdFeatures`] (turns `61+` mid/late production queue domain).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct MidLateProdRanker {
    pub schema: String,
    pub feature_names: Vec<String>,
    pub feature_means: Vec<f64>,
    pub feature_stds: Vec<f64>,
    pub weights: Vec<f64>,
    #[serde(default)]
    pub bias: f64,
    pub temperature: f64,
    /// Listwise softmax probability margin threshold `P_softmax(best) - P_softmax(expert)`
    /// strictly in `(0.0, 1.0)`.
    pub min_margin: f64,
    /// Turns of scripted play that followed each choice when its payoff was
    /// measured (`0` sets no limit).
    #[serde(default)]
    pub horizon_turns: u32,
}

impl MidLateProdRanker {
    /// Validate every schema, dimension, feature-name, and finiteness invariant.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != MID_LATE_PROD_RANKER_SCHEMA {
            return Err(format!(
                "unsupported mid-late-prod ranker schema {:?}; expected {:?}",
                self.schema, MID_LATE_PROD_RANKER_SCHEMA
            ));
        }
        if self.feature_names.len() != MID_LATE_PROD_FEATURE_COUNT
            || self.feature_means.len() != MID_LATE_PROD_FEATURE_COUNT
            || self.feature_stds.len() != MID_LATE_PROD_FEATURE_COUNT
            || self.weights.len() != MID_LATE_PROD_FEATURE_COUNT
        {
            return Err(format!(
                "mid-late-prod ranker feature dimensions must all equal {MID_LATE_PROD_FEATURE_COUNT}"
            ));
        }
        for (idx, expected) in MID_LATE_PROD_FEATURE_NAMES.iter().enumerate() {
            if self.feature_names[idx] != *expected {
                return Err(format!(
                    "mid-late-prod feature name mismatch at index {idx}: got {:?}, expected {:?}",
                    self.feature_names[idx], expected
                ));
            }
        }
        if !self.feature_means.iter().all(|v| v.is_finite()) {
            return Err("non-finite mid-late-prod feature mean".into());
        }
        if !self.feature_stds.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("mid-late-prod feature stds must be strictly positive and finite".into());
        }
        if !self.weights.iter().all(|v| v.is_finite()) || !self.bias.is_finite() {
            return Err("non-finite mid-late-prod weight or bias".into());
        }
        if !self.temperature.is_finite() || self.temperature <= 0.0 {
            return Err("mid-late-prod temperature must be strictly positive and finite".into());
        }
        if !self.min_margin.is_finite() || self.min_margin <= 0.0 || self.min_margin >= 1.0 {
            return Err(
                "mid-late-prod min_margin must be finite and strictly in (0.0, 1.0)".into(),
            );
        }
        Ok(())
    }

    /// Parse and validate a JSON mid/late-prod ranker artifact.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(raw)
            .map_err(|err| format!("invalid mid-late-prod ranker JSON: {err}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    /// Load and validate a JSON mid/late-prod ranker artifact from disk.
    pub fn load_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        Self::from_json(&raw)
    }

    /// Deterministic, allocation-free linear score for one production candidate.
    #[inline]
    pub fn score_features(&self, features: &[f64; MID_LATE_PROD_FEATURE_COUNT]) -> Option<f64> {
        let mut acc = self.bias;
        for (i, &x) in features.iter().enumerate() {
            if !x.is_finite() {
                return None;
            }
            let z = (x - self.feature_means[i]) / self.feature_stds[i];
            acc += self.weights[i] * z;
        }
        acc.is_finite().then_some(acc)
    }

    /// Rank candidate production items against `expert_index` using full-pool
    /// stack-allocated listwise softmax margin gating (`libm::exp`).
    pub fn rank_candidates(
        &self,
        candidates: &[MidLateProdFeatures],
        expert_index: usize,
    ) -> Option<RankDecision> {
        if candidates.is_empty() || expert_index >= candidates.len() {
            return None;
        }
        if candidates.len() <= STACK_POOL_CAP {
            let mut scores = [0.0; STACK_POOL_CAP];
            let n = candidates.len();
            for i in 0..n {
                scores[i] = self.score_features(&candidates[i].values)?;
            }
            rank_scores(
                &scores[..n],
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        } else {
            let mut scores = Vec::with_capacity(candidates.len());
            for c in candidates {
                scores.push(self.score_features(&c.values)?);
            }
            rank_scores(
                &scores,
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        }
    }
}

/// Number of strictly fog-honest features for active-war peace-timing decisions
/// (`ContinueWar` vs `MakePeace`).
pub const PEACE_TIMING_FEATURE_COUNT: usize = 20;

/// Canonical feature names in exact vector order for [`PeaceTimingRanker`].
pub const PEACE_TIMING_FEATURE_NAMES: [&str; PEACE_TIMING_FEATURE_COUNT] = [
    "is_peace_action",
    "is_scripted_choice",
    "ln_power_ratio",
    "ln_visible_front_ratio",
    "war_duration_norm",
    "net_cities_captured_norm",
    "own_threatened_city_share",
    "target_damaged_city_prox",
    "own_siege_on_front",
    "own_amenity_strain",
    "own_other_major_wars",
    "own_cities_norm",
    "tech_lead",
    "score_ratio_ln",
    "is_peaceful_victory_lane",
    "is_domination_lane",
    "has_incoming_peace_offer",
    "incoming_net_gold_norm",
    "ix_peaceful_lane_x_stall",
    "ix_outgunned_or_multifront",
];

/// Extracted fog-honest features for one active-war peace-timing candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeaceTimingFeatures {
    pub values: [f64; PEACE_TIMING_FEATURE_COUNT],
}

impl PeaceTimingFeatures {
    #[inline]
    pub fn as_slice(&self) -> &[f64] {
        &self.values
    }
}

/// Schema-validated, listwise softmax-margin linear ranker over [`PeaceTimingFeatures`].
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct PeaceTimingRanker {
    pub schema: String,
    pub feature_names: Vec<String>,
    pub feature_means: Vec<f64>,
    pub feature_stds: Vec<f64>,
    pub weights: Vec<f64>,
    #[serde(default)]
    pub bias: f64,
    pub temperature: f64,
    pub min_margin: f64,
}

impl PeaceTimingRanker {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != PEACE_TIMING_RANKER_SCHEMA {
            return Err(format!(
                "unsupported peace-timing ranker schema {:?}; expected {:?}",
                self.schema, PEACE_TIMING_RANKER_SCHEMA
            ));
        }
        if self.feature_names.len() != PEACE_TIMING_FEATURE_COUNT
            || self.feature_means.len() != PEACE_TIMING_FEATURE_COUNT
            || self.feature_stds.len() != PEACE_TIMING_FEATURE_COUNT
            || self.weights.len() != PEACE_TIMING_FEATURE_COUNT
        {
            return Err(format!(
                "peace-timing ranker feature dimensions must all equal {PEACE_TIMING_FEATURE_COUNT}"
            ));
        }
        for (idx, expected) in PEACE_TIMING_FEATURE_NAMES.iter().enumerate() {
            if self.feature_names[idx] != *expected {
                return Err(format!(
                    "peace-timing feature name mismatch at index {idx}: got {:?}, expected {:?}",
                    self.feature_names[idx], expected
                ));
            }
        }
        if !self.feature_means.iter().all(|v| v.is_finite()) {
            return Err("non-finite peace-timing feature mean".into());
        }
        if !self.feature_stds.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("peace-timing feature stds must be strictly positive and finite".into());
        }
        if !self.weights.iter().all(|v| v.is_finite()) || !self.bias.is_finite() {
            return Err("non-finite peace-timing weight or bias".into());
        }
        if !self.temperature.is_finite() || self.temperature <= 0.0 {
            return Err("peace-timing temperature must be strictly positive and finite".into());
        }
        if !self.min_margin.is_finite() || self.min_margin <= 0.0 || self.min_margin >= 1.0 {
            return Err("peace-timing min_margin must be finite and strictly in (0.0, 1.0)".into());
        }
        Ok(())
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(raw)
            .map_err(|err| format!("invalid peace-timing ranker JSON: {err}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn load_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        Self::from_json(&raw)
    }

    #[inline]
    pub fn score_features(&self, features: &[f64; PEACE_TIMING_FEATURE_COUNT]) -> Option<f64> {
        let mut acc = self.bias;
        for (i, &x) in features.iter().enumerate() {
            if !x.is_finite() {
                return None;
            }
            let z = (x - self.feature_means[i]) / self.feature_stds[i];
            acc += self.weights[i] * z;
        }
        acc.is_finite().then_some(acc)
    }

    pub fn rank_candidates(
        &self,
        candidates: &[PeaceTimingFeatures],
        expert_index: usize,
    ) -> Option<RankDecision> {
        if candidates.is_empty() || expert_index >= candidates.len() {
            return None;
        }
        if candidates.len() <= STACK_POOL_CAP {
            let mut scores = [0.0; STACK_POOL_CAP];
            let n = candidates.len();
            for i in 0..n {
                scores[i] = self.score_features(&candidates[i].values)?;
            }
            rank_scores(
                &scores[..n],
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        } else {
            let mut scores = Vec::with_capacity(candidates.len());
            for c in candidates {
                scores.push(self.score_features(&c.values)?);
            }
            rank_scores(
                &scores,
                expert_index,
                self.temperature,
                Some(self.min_margin),
                0.5,
            )
        }
    }
}

/// Fog-honest feature vector for the baseline `"continue_war"` action.
pub fn extract_continue_war_features(is_scripted_choice: bool) -> PeaceTimingFeatures {
    let mut values = [0.0; PEACE_TIMING_FEATURE_COUNT];
    values[1] = if is_scripted_choice { 1.0 } else { 0.0 };
    PeaceTimingFeatures { values }
}

/// Extract the 20 strictly fog-honest active-war peace-timing features for
/// settling an active war with major rival `rival`.
#[allow(clippy::too_many_arguments)]
pub fn extract_make_peace_features_with_visibility(
    g: &Game,
    pid: usize,
    rival: usize,
    is_scripted_choice: bool,
    is_peaceful_victory_lane: bool,
    is_domination_lane: bool,
    has_incoming_offer: bool,
    incoming_net_gold: f64,
    is_visible: impl Fn(Pos) -> bool,
) -> PeaceTimingFeatures {
    let player = &g.players[pid];
    let rival_player = &g.players[rival];
    let explored = &player.explored;

    let own_power = public_hud_military_power(g, pid, pid, &is_visible);
    let rival_power = public_hud_military_power(g, pid, rival, &is_visible);
    let ln_power_ratio = libm::log((own_power + 10.0) / (rival_power + 10.0)).clamp(-2.5, 2.5);

    let own_score = g.score(pid).max(0) as f64;
    let rival_score = if g.has_met(pid, rival) {
        g.score(rival).max(0) as f64
    } else {
        0.0
    };
    let score_ratio_ln = libm::log((own_score + 20.0) / (rival_score + 20.0)).clamp(-2.0, 2.0);

    let war_key = (pid.min(rival), pid.max(rival));
    let war_duration_norm = g
        .wars
        .get(&war_key)
        .map(|w| g.turn.saturating_sub(w.started) as f64 / 30.0)
        .unwrap_or(0.5)
        .clamp(0.0, 2.0);

    let own_city_ids = g.player_city_ids(pid);
    let own_cities = own_city_ids.len();
    let mut own_city_positions = Vec::with_capacity(own_cities);
    let mut captured_from_rival = 0i32;
    let mut damaged_own_cities = 0usize;
    let mut negative_amenity_cities = 0usize;
    for &cid in &own_city_ids {
        let city = &g.cities[&cid];
        own_city_positions.push(city.pos);
        if city.original_owner == rival {
            captured_from_rival += 1;
        }
        if city.hp < 185 {
            damaged_own_cities += 1;
        }
        if g.city_amenity_surplus(city) < 0 {
            negative_amenity_cities += 1;
        }
    }

    let mut lost_to_rival = 0i32;
    let mut explored_rival_positions: Vec<Pos> = Vec::new();
    let mut target_damaged_city_prox = 0.0_f64;
    for city in g.cities.values() {
        if city.owner != rival || !explored.contains(&city.pos) {
            continue;
        }
        explored_rival_positions.push(city.pos);
        if city.original_owner == pid {
            lost_to_rival += 1;
        }
        let observed_hp = if is_visible(city.pos) {
            city.hp
        } else {
            player
                .remembered_cities
                .get(&city.id)
                .map(|m| m.hp)
                .unwrap_or(200)
        };
        if observed_hp < 200 {
            let dmg_frac = ((200 - observed_hp.clamp(0, 200)) as f64 / 200.0).clamp(0.0, 1.0);
            let min_d = own_city_positions
                .iter()
                .map(|&op| g.wdist(op, city.pos))
                .min()
                .unwrap_or(20);
            let prox = (1.0 - min_d as f64 / 16.0).clamp(0.15, 1.0);
            target_damaged_city_prox = target_damaged_city_prox.max(dmg_frac * prox);
        }
    }

    let net_cities_captured_norm =
        ((captured_from_rival - lost_to_rival) as f64 / 2.0).clamp(-2.0, 2.0);

    let mut own_front_mil = 0.0_f64;
    let mut own_siege_score = 0.0_f64;
    let mut visible_rival_front = 0.0_f64;
    let mut visible_hostiles_near_own_cities = 0usize;

    for unit in g.units.values() {
        if unit.owner == pid {
            let spec = &g.rules.units[unit.kind];
            let is_breaker = spec.siege
                || spec.promotion_class == "air_bomber"
                || matches!(unit.kind.as_str(), "battering_ram" | "siege_tower");
            if spec.class != "military" && !is_breaker {
                continue;
            }
            let base_str = spec
                .strength
                .max(spec.ranged_strength)
                .max(spec.bombard_strength);
            let eff =
                effective_strength(g.unit_strength(unit, false).max(base_str), unit.hp).max(1.0);
            let near_rival = explored_rival_positions
                .iter()
                .any(|&rp| g.wdist_capped(unit.pos, rp, 8) <= 7);
            let near_own = own_city_positions
                .iter()
                .any(|&op| g.wdist_capped(unit.pos, op, 6) <= 5);
            if spec.class == "military" && (near_rival || near_own) {
                own_front_mil += eff;
            }
            if is_breaker && near_rival {
                own_siege_score += 1.0;
            }
        } else if unit.owner == rival && is_visible(unit.pos) && g.unit_visible_to(unit.id, pid) {
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" {
                continue;
            }
            let eff = effective_strength(g.unit_strength(unit, false), unit.hp).max(1.0);
            let near_rival = explored_rival_positions
                .iter()
                .any(|&rp| g.wdist_capped(unit.pos, rp, 8) <= 7);
            let near_own_close = own_city_positions
                .iter()
                .any(|&op| g.wdist_capped(unit.pos, op, 4) <= 3);
            let near_own = near_own_close
                || own_city_positions
                    .iter()
                    .any(|&op| g.wdist_capped(unit.pos, op, 8) <= 7);
            if near_own_close {
                visible_hostiles_near_own_cities += 1;
            }
            if near_rival || near_own {
                visible_rival_front += eff;
            }
        }
    }

    let ln_visible_front_ratio =
        libm::log((own_front_mil + 15.0) / (visible_rival_front + 15.0)).clamp(-2.5, 2.5);
    let own_siege_on_front = (own_siege_score / 3.0).clamp(0.0, 1.5);
    let own_threatened_city_share = if own_cities > 0 {
        ((damaged_own_cities + visible_hostiles_near_own_cities.min(own_cities)) as f64
            / own_cities as f64)
            .clamp(0.0, 1.5)
    } else {
        0.0
    };
    let own_amenity_strain = if own_cities > 0 {
        (negative_amenity_cities as f64 / own_cities as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let other_wars = g
        .players
        .iter()
        .filter(|other| {
            other.id != pid
                && other.id != rival
                && other.alive
                && other.is_major()
                && g.is_at_war(pid, other.id)
        })
        .count();
    let own_other_major_wars = (other_wars as f64 / 2.0).clamp(0.0, 2.0);
    let own_cities_norm = (own_cities as f64 / 8.0).clamp(0.0, 2.0);

    let own_techs = player.techs.len() as f64;
    let rival_techs = g
        .observed_public_empire_stats
        .get(&rival)
        .and_then(|s| s.techs)
        .unwrap_or_else(|| {
            if g.has_met(pid, rival) {
                rival_player.techs.len()
            } else {
                0
            }
        }) as f64;
    let tech_lead = ((own_techs - rival_techs) / 15.0).clamp(-2.0, 2.0);

    let peaceful_lane = if is_peaceful_victory_lane { 1.0 } else { 0.0 };
    let dom_lane = if is_domination_lane { 1.0 } else { 0.0 };
    let incoming_flag = if has_incoming_offer { 1.0 } else { 0.0 };
    let incoming_net_gold_norm = (incoming_net_gold / 300.0).clamp(-2.0, 2.0);
    let ix_peaceful_lane_x_stall =
        peaceful_lane * war_duration_norm * (1.0 - target_damaged_city_prox);
    let ix_outgunned_or_multifront =
        (-ln_power_ratio).max(0.0) + own_other_major_wars + own_threatened_city_share;

    PeaceTimingFeatures {
        values: [
            1.0,
            if is_scripted_choice { 1.0 } else { 0.0 },
            ln_power_ratio,
            ln_visible_front_ratio,
            war_duration_norm,
            net_cities_captured_norm,
            own_threatened_city_share,
            target_damaged_city_prox,
            own_siege_on_front,
            own_amenity_strain,
            own_other_major_wars,
            own_cities_norm,
            tech_lead,
            score_ratio_ln,
            peaceful_lane,
            dom_lane,
            incoming_flag,
            incoming_net_gold_norm,
            ix_peaceful_lane_x_stall,
            ix_outgunned_or_multifront,
        ],
    }
}

/// Convenience wrapper computing `g.player_visibility(pid)` once for `extract_make_peace_features_with_visibility`.
#[allow(clippy::too_many_arguments)]
pub fn extract_make_peace_features(
    g: &Game,
    pid: usize,
    rival: usize,
    is_scripted_choice: bool,
    is_peaceful_victory_lane: bool,
    is_domination_lane: bool,
    has_incoming_offer: bool,
    incoming_net_gold: f64,
) -> PeaceTimingFeatures {
    let vis = g.player_visibility(pid);
    extract_make_peace_features_with_visibility(
        g,
        pid,
        rival,
        is_scripted_choice,
        is_peaceful_victory_lane,
        is_domination_lane,
        has_incoming_offer,
        incoming_net_gold,
        |pos| vis.contains(&pos),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use crate::name;

    fn sample_ranker(weight0: f64, weight1: f64, min_prob: f64) -> CitySiteRanker {
        let mut weights = vec![0.0; FEATURE_COUNT];
        weights[0] = weight0;
        weights[1] = weight1;
        CitySiteRanker {
            schema: CITY_SITE_RANKER_SCHEMA_V1.to_string(),
            feature_names: FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
            feature_means: vec![0.0; FEATURE_COUNT],
            feature_stds: vec![1.0; FEATURE_COUNT],
            weights,
            bias: 0.0,
            temperature: 1.0,
            min_probability: min_prob,
            min_margin: 0.0,
        }
    }

    fn sample_v2_ranker(weight0: f64, weight1: f64, min_margin: f64) -> CitySiteRanker {
        let mut weights = vec![0.0; FEATURE_COUNT];
        weights[0] = weight0;
        weights[1] = weight1;
        CitySiteRanker {
            schema: CITY_SITE_RANKER_SCHEMA_V2.to_string(),
            feature_names: FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
            feature_means: vec![0.0; FEATURE_COUNT],
            feature_stds: vec![1.0; FEATURE_COUNT],
            weights,
            bias: 0.0,
            temperature: 1.0,
            min_probability: 0.0,
            min_margin,
        }
    }

    fn sample_war_ranker(weight0: f64, weight2: f64, min_margin: f64) -> WarDecisionRanker {
        let mut weights = vec![0.0; WAR_FEATURE_COUNT];
        weights[0] = weight0;
        weights[2] = weight2;
        WarDecisionRanker {
            schema: WAR_DECISION_RANKER_SCHEMA.to_string(),
            feature_names: WAR_FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
            feature_means: vec![0.0; WAR_FEATURE_COUNT],
            feature_stds: vec![1.0; WAR_FEATURE_COUNT],
            weights,
            bias: 0.0,
            temperature: 1.0,
            min_margin,
            peace_timing: None,
            peace_only: false,
        }
    }

    #[test]
    fn schema_validation_rejects_malformed_artifacts() {
        let valid = sample_ranker(0.2, 1.5, 0.65);
        assert!(valid.validate().is_ok());

        let mut bad_schema = valid.clone();
        bad_schema.schema = "wrong-schema".into();
        assert!(bad_schema.validate().is_err());

        let mut bad_name = valid.clone();
        bad_name.feature_names[1] = "drifted_feature".into();
        assert!(bad_name.validate().is_err());

        let mut zero_std = valid.clone();
        zero_std.feature_stds[0] = 0.0;
        assert!(zero_std.validate().is_err());

        let mut nan_weight = valid.clone();
        nan_weight.weights[0] = f64::NAN;
        assert!(nan_weight.validate().is_err());

        let mut bad_temp = valid.clone();
        bad_temp.temperature = -1.0;
        assert!(bad_temp.validate().is_err());

        let mut bad_prob = valid.clone();
        bad_prob.min_probability = 0.5;
        assert!(bad_prob.validate().is_err());

        let json = serde_json::to_string(&valid).expect("serializes");
        let parsed = CitySiteRanker::from_json(&json).expect("round-trips");
        assert_eq!(parsed, valid);
    }

    #[test]
    fn abstains_below_threshold_and_overrides_above_threshold() {
        let ranker = sample_ranker(0.0, 2.0, 0.70);
        let mut expert = CitySiteFeatures {
            values: [0.0; FEATURE_COUNT],
        };
        let mut strong_sib = expert;
        strong_sib.values[1] = 1.0; // margin = 2.0 -> sigmoid(2.0) = 0.8808 >= 0.70
        let mut weak_sib = expert;
        weak_sib.values[1] = 0.1; // margin = 0.2 -> sigmoid(0.2) = 0.5498 < 0.70

        let d1 = ranker
            .rank_candidates(&[expert, strong_sib, weak_sib], 0)
            .expect("valid decision");
        assert_eq!(d1.best_index, 1);
        assert_eq!(d1.override_index, Some(1));
        assert!((d1.sibling_probability - deterministic_sigmoid(2.0)).abs() < 1e-12);

        let d2 = ranker
            .rank_candidates(&[expert, weak_sib], 0)
            .expect("valid decision");
        assert_eq!(d2.best_index, 1);
        assert_eq!(d2.override_index, None);

        // Exact tie retains the scripted expert.
        let d3 = ranker
            .rank_candidates(&[expert, expert], 0)
            .expect("valid tie");
        assert_eq!(d3.best_index, 0);
        assert_eq!(d3.override_index, None);

        // Non-finite features fail closed.
        expert.values[0] = f64::NAN;
        assert!(ranker.rank_candidates(&[expert, strong_sib], 0).is_none());
    }

    #[test]
    fn bounded_horizon_payoff_rewards_freshwater_hills_and_penalizes_long_walks() {
        let rich_ring1 = [(2.0, 2.0, 0.0), (3.0, 1.0, 0.0), (2.0, 2.0, 1.0)];
        let poor_ring1 = [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0)];

        let fresh_near = bounded_city_horizon_payoff(
            2.0,
            2.0,
            0.0,
            &rich_ring1,
            &rich_ring1,
            1.0,
            0.0,
            3.0,
            2.0,
        );
        let dry_near = bounded_city_horizon_payoff(
            2.0,
            2.0,
            0.0,
            &rich_ring1,
            &rich_ring1,
            0.0,
            0.0,
            3.0,
            2.0,
        );
        let fresh_far = bounded_city_horizon_payoff(
            2.0,
            2.0,
            0.0,
            &rich_ring1,
            &rich_ring1,
            1.0,
            6.0,
            3.0,
            2.0,
        );
        let poor_site = bounded_city_horizon_payoff(
            2.0,
            1.0,
            0.0,
            &poor_ring1,
            &poor_ring1,
            0.0,
            0.0,
            0.0,
            0.0,
        );

        assert!(fresh_near > dry_near, "{fresh_near} must beat {dry_near}");
        assert!(fresh_near > fresh_far, "{fresh_near} must beat {fresh_far}");
        assert!(dry_near > poor_site, "{dry_near} must beat {poor_site}");
    }

    #[test]
    fn extractor_is_strictly_fog_honest_on_authoritative_board() {
        let mut g = Game::new(4, 30, 20, 42, 100, 2);
        let settler_uid = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind.as_str() == "settler")
            .expect("seat 0 starts with a settler");
        let origin = g.units[&settler_uid].pos;
        let baseline = extract_city_site_features(&g, 0, origin, origin, 0.0, 85.0);
        assert!(baseline.values.iter().all(|v| v.is_finite()));

        // Mutate unexplored tiles (terrain, hills, resources) and spawn/modify
        // rival units outside seat 0's visibility. Every single feature must
        // remain bit-identical.
        let vis = g.player_visibility(0);
        let explored = g.players[0].explored.clone();
        let hidden_tiles: Vec<Pos> = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| !explored.contains(pos) && !vis.contains(pos))
            .take(8)
            .collect();
        assert!(!hidden_tiles.is_empty(), "fresh map must have fog");
        for pos in &hidden_tiles {
            if let Some(tile) = g.map.tiles.get_mut(pos) {
                tile.hills = !tile.hills;
                tile.resource = Some(name!("iron"));
            }
        }
        // Also mutate a rival unit outside visibility if one exists.
        let hidden_rival_uid = g
            .units
            .values()
            .find(|u| u.owner != 0 && !vis.contains(&u.pos))
            .map(|u| u.id);
        if let Some(uid) = hidden_rival_uid {
            g.units.get_mut(&uid).unwrap().hp = 17;
        }
        // Also place a hidden rival unit on a fogged tile within distance 5 if any exists.
        if let Some(&fog_near) = g
            .map
            .disk(origin, 5)
            .iter()
            .find(|pos| !vis.contains(pos) && !explored.contains(pos))
        {
            if let Some(tile) = g.map.tiles.get_mut(&fog_near) {
                tile.hills = true;
                tile.resource = Some(name!("diamonds"));
            }
            if let Some(uid) = hidden_rival_uid {
                g.units.get_mut(&uid).unwrap().pos = fog_near;
            }
        }

        let after = extract_city_site_features(&g, 0, origin, origin, 0.0, 85.0);
        assert_eq!(
            baseline.values, after.values,
            "fogged tiles or hidden rival units leaked into city-site features"
        );
    }

    #[test]
    fn sigmoid_matches_closed_form_values() {
        assert!((deterministic_sigmoid(0.0) - 0.5).abs() < 1e-15);
        assert!((deterministic_sigmoid(2.0) - 0.8807970779778823).abs() < 1e-12);
        assert!((deterministic_sigmoid(-2.0) - 0.11920292202211755).abs() < 1e-12);
        assert_eq!(deterministic_sigmoid(100.0), 1.0);
        assert_eq!(deterministic_sigmoid(-100.0), 0.0);
    }

    #[test]
    fn standardized_score_and_pairwise_prob_match_python_trainer_reference() {
        // Exact closed-form reference matching `tools/train_decision_ranker.py`:
        // z_a = [(1.5-0.5)/2.0, (2.0-1.0)/0.5, 0...] = [0.5, 2.0, ...]
        // z_b = [(0.5-0.5)/2.0, (1.0-1.0)/0.5, 0...] = [0.0, 0.0, ...]
        // score(a) = 0.25 + 0.8*0.5 + (-0.6)*2.0 = -0.55
        // score(b) = 0.25
        // margin = (-0.55 - 0.25) / 1.6 = -0.5
        // prob = sigmoid(-0.5) = 0.3775406687981454
        let mut means = vec![0.0; FEATURE_COUNT];
        let mut stds = vec![1.0; FEATURE_COUNT];
        let mut weights = vec![0.0; FEATURE_COUNT];
        means[0] = 0.5;
        means[1] = 1.0;
        stds[0] = 2.0;
        stds[1] = 0.5;
        weights[0] = 0.8;
        weights[1] = -0.6;
        let ranker = CitySiteRanker {
            schema: CITY_SITE_RANKER_SCHEMA_V1.to_string(),
            feature_names: FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
            feature_means: means,
            feature_stds: stds,
            weights,
            bias: 0.25,
            temperature: 1.6,
            min_probability: 0.60,
            min_margin: 0.0,
        };
        assert!(ranker.validate().is_ok());

        let mut a = [0.0; FEATURE_COUNT];
        a[0] = 1.5;
        a[1] = 2.0;
        let mut b = [0.0; FEATURE_COUNT];
        b[0] = 0.5;
        b[1] = 1.0;

        let sa = ranker.score_features(&a).expect("score a");
        let sb = ranker.score_features(&b).expect("score b");
        assert!((sa - (-0.55)).abs() < 1e-12, "sa={sa}");
        assert!((sb - 0.25).abs() < 1e-12, "sb={sb}");

        let prob = ranker.pairwise_win_prob(&a, &b).expect("prob");
        assert!((prob - 0.3775406687981454).abs() < 1e-12, "prob={prob}");
    }

    fn turn1_seed_with_ranker_decision(
        abstaining: &std::sync::Arc<CitySiteRanker>,
        force_settle_sooner: bool,
    ) -> u64 {
        use crate::ai::{AdvancedAi, Ai};

        // Opening walk budgets (`settle-sooner`) can prune turn-1 candidates on
        // a single seed down to just the starting tile (`pool_len < 2`), so
        // pick the first seed in a small fixed window where the ranker runs.
        for seed in 77..127 {
            let mut game = Game::new(2, 32, 20, seed, 30, 2);
            let mut ai = AdvancedAi::new();
            ai.enable_live_bridge();
            if force_settle_sooner {
                ai.enable_settle_sooner();
            }
            ai.set_city_site_ranker(Some(std::sync::Arc::clone(abstaining)));
            ai.take_turn(&mut game, 0);
            if ai.city_site_ranker_stats().0 > 0 {
                return seed;
            }
        }
        panic!(
            "ranker evaluated zero turn-1 settler sites across seeds 77..127 (force_settle_sooner={force_settle_sooner})"
        );
    }

    #[test]
    fn attached_ranker_abstains_bit_identically_when_threshold_is_strict() {
        use crate::ai::{AdvancedAi, Ai};
        use std::sync::Arc;

        // Zero weights produce margin 0 -> probability 0.5 < 0.99, so the
        // ranker must evaluate candidates yet abstain on every single turn.
        let abstaining = Arc::new(sample_ranker(0.0, 0.0, 0.99));
        let seed = turn1_seed_with_ranker_decision(&abstaining, false);
        let mut base_game = Game::new(2, 32, 20, seed, 30, 2);
        let mut ranked_game = base_game.clone();

        let mut base_ai = AdvancedAi::new();
        base_ai.enable_live_bridge();
        let mut ranked_ai = base_ai.clone();

        ranked_ai.set_city_site_ranker(Some(abstaining));

        base_ai.take_turn(&mut base_game, 0);
        ranked_ai.take_turn(&mut ranked_game, 0);

        let (decisions, overrides) = ranked_ai.city_site_ranker_stats();
        assert!(
            decisions > 0,
            "ranker should have evaluated turn-1 settler sites"
        );
        assert_eq!(overrides, 0, "zero-weight ranker must never override");
        assert_eq!(
            base_game.player_city_ids(0),
            ranked_game.player_city_ids(0),
            "abstaining ranker must match stock cities"
        );
        assert_eq!(
            base_game.player_unit_ids(0),
            ranked_game.player_unit_ids(0),
            "abstaining ranker must match stock units"
        );
    }

    #[test]
    fn attached_ranker_abstains_bit_identically_with_settle_sooner_enabled() {
        use crate::ai::{AdvancedAi, Ai};
        use std::sync::Arc;

        let abstaining = Arc::new(sample_ranker(0.0, 0.0, 0.99));
        let seed = turn1_seed_with_ranker_decision(&abstaining, true);
        let mut base_game = Game::new(2, 32, 20, seed, 30, 2);
        let mut ranked_game = base_game.clone();

        let mut base_ai = AdvancedAi::new();
        base_ai.enable_live_bridge();
        base_ai.enable_settle_sooner();
        let mut ranked_ai = base_ai.clone();
        ranked_ai.set_city_site_ranker(Some(abstaining));

        base_ai.take_turn(&mut base_game, 0);
        ranked_ai.take_turn(&mut ranked_game, 0);

        let (decisions, overrides) = ranked_ai.city_site_ranker_stats();
        assert!(
            decisions > 0,
            "ranker should have evaluated turn-1 settler sites with settle-sooner"
        );
        assert_eq!(overrides, 0, "zero-weight ranker must never override");
        assert_eq!(
            base_game.player_city_ids(0),
            ranked_game.player_city_ids(0),
            "abstaining ranker must match stock cities"
        );
        assert_eq!(
            base_game.player_unit_ids(0),
            ranked_game.player_unit_ids(0),
            "abstaining ranker must match stock units"
        );
    }

    #[test]
    fn listwise_v2_schema_and_softmax_margin_match_python_reference() {
        // Exact closed-form reference matching `tools/train_decision_ranker.py`:
        // 4 candidates with standardized scores [0.0, 1.2, 0.4, -0.3], T = 1.2.
        // scaled logits = [0.0, 1.0, 1/3, -0.25]
        // exp(logits) = [1.0, e^1, e^(1/3), e^(-0.25)]
        // p_best = 0.46129687885898557, p_expert = 0.16970163800877414
        // margin = 0.29159524085021143
        let mut ranker = sample_v2_ranker(0.0, 1.0, 0.25);
        ranker.temperature = 1.2;
        assert!(ranker.validate().is_ok());
        assert!(ranker.is_listwise());

        // Reject invalid v2 min_margin values.
        let mut bad_zero = ranker.clone();
        bad_zero.min_margin = 0.0;
        assert!(bad_zero.validate().is_err());
        let mut bad_one = ranker.clone();
        bad_one.min_margin = 1.0;
        assert!(bad_one.validate().is_err());

        let make = |v1: f64| {
            let mut f = CitySiteFeatures {
                values: [0.0; FEATURE_COUNT],
            };
            f.values[1] = v1;
            f
        };
        let cands = [make(0.0), make(1.2), make(0.4), make(-0.3)];
        let d = ranker
            .rank_candidates(&cands, 0)
            .expect("valid v2 decision");
        assert_eq!(d.best_index, 1);
        assert_eq!(d.best_sibling, Some(1));
        assert!((d.best_softmax_probability - 0.46129687885898557).abs() < 1e-12);
        assert!((d.expert_softmax_probability - 0.16970163800877414).abs() < 1e-12);
        assert!((d.softmax_margin - 0.29159524085021143).abs() < 1e-12);
        assert_eq!(d.override_index, Some(1));

        // Raising min_margin above 0.2916 abstains cleanly.
        let mut strict = ranker.clone();
        strict.min_margin = 0.30;
        let d_strict = strict
            .rank_candidates(&cands, 0)
            .expect("strict v2 decision");
        assert_eq!(d_strict.override_index, None);

        // JSON round-trip preserves v2 semantics without needing min_probability.
        let raw = r#"{
            "schema": "civvis-city-site-ranker-v2",
            "feature_names": ["heuristic_score","horizon_payoff","center_food","center_prod","ring1_top3_food","ring1_top3_prod","ring2_top6_yield","fresh_water","is_coastal","on_hills","river_edges","rough_ring1_share","shield_ring1_share","best_campus_adj","best_iz_adj","luxury_resources","strategic_bonus_resources","walk_turns","own_city_dist","foreign_border_pressure","rival_city_proximity","visible_hostile_threat","loyalty_balance","ix_capital_walk","ix_border_exposed","ix_early_growth"],
            "feature_means": [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],
            "feature_stds": [1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1],
            "weights": [0,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],
            "bias": 0.0,
            "temperature": 1.2,
            "min_margin": 0.25
        }"#;
        let parsed = CitySiteRanker::from_json(raw).expect("v2 JSON without min_probability");
        assert_eq!(parsed, ranker);
    }

    #[test]
    fn listwise_softmax_margin_prevents_pool_size_override_inflation_across_k_2_4_8_16() {
        // Deterministic splitmix64 standard normal draws (Box-Muller) over 400
        // null trials per pool size K in {2, 4, 8, 16}.
        let mut state: u64 = 0x51A7_E202_6122_4009;
        let mut next_u01 = || -> f64 {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            (((z >> 11) as f64) + 0.5) / (1u64 << 53) as f64
        };
        let mut next_normal = || -> f64 {
            let u1 = next_u01().max(1e-12);
            let u2 = next_u01();
            (-2.0 * libm::log(u1)).sqrt() * libm::cos(std::f64::consts::TAU * u2)
        };

        let v1 = sample_ranker(0.0, 0.35, 0.56);
        let v2 = sample_v2_ranker(0.0, 0.35, 0.14);
        let trials = 400usize;
        let mut v1_rates = [0.0; 4];
        let mut v2_rates = [0.0; 4];

        for (slot, &k) in [2usize, 4, 8, 16].iter().enumerate() {
            let mut v1_hits = 0usize;
            let mut v2_hits = 0usize;
            for _ in 0..trials {
                let mut pool = Vec::with_capacity(k);
                for _ in 0..k {
                    let mut f = CitySiteFeatures {
                        values: [0.0; FEATURE_COUNT],
                    };
                    f.values[1] = next_normal();
                    pool.push(f);
                }
                if v1
                    .rank_candidates(&pool, 0)
                    .unwrap()
                    .override_index
                    .is_some()
                {
                    v1_hits += 1;
                }
                if v2
                    .rank_candidates(&pool, 0)
                    .unwrap()
                    .override_index
                    .is_some()
                {
                    v2_hits += 1;
                }
            }
            v1_rates[slot] = v1_hits as f64 / trials as f64;
            v2_rates[slot] = v2_hits as f64 / trials as f64;
        }

        // Pairwise max-sibling (v1) inflates dramatically from K=4 to K=16.
        assert!(
            v1_rates[3] > v1_rates[1] + 0.15,
            "expected v1 inflation from K=4 ({:.3}) to K=16 ({:.3})",
            v1_rates[1],
            v1_rates[3]
        );
        // Listwise softmax margin (v2) never inflates from K=4 to K=16.
        assert!(
            v2_rates[3] <= v2_rates[1] + 0.02,
            "v2 must not inflate from K=4 ({:.3}) to K=16 ({:.3}); all={v2_rates:?}",
            v2_rates[1],
            v2_rates[3]
        );

        // Meanwhile, a genuine standout candidate at K=16 still clears v2's gate.
        let mut pool = vec![
            CitySiteFeatures {
                values: [0.0; FEATURE_COUNT],
            };
            16
        ];
        pool[7].values[1] = 8.0; // score = 2.8 vs 0.0 for all other 15 plots
        let strong = v2.rank_candidates(&pool, 0).expect("standout decision");
        assert_eq!(strong.override_index, Some(7));
        assert!(strong.softmax_margin >= 0.14);
    }

    #[test]
    fn war_ranker_validates_and_scores_peace_vs_targets() {
        let ranker = sample_war_ranker(-0.3, 1.5, 0.20);
        assert!(ranker.validate().is_ok());

        let mut bad_schema = ranker.clone();
        bad_schema.schema = "bad-war-schema".into();
        assert!(bad_schema.validate().is_err());

        let mut bad_margin = ranker.clone();
        bad_margin.min_margin = 0.0;
        assert!(bad_margin.validate().is_err());

        let peace = extract_war_peace_features(true);
        let mut weak_rival = WarDecisionFeatures {
            values: [0.0; WAR_FEATURE_COUNT],
        };
        weak_rival.values[0] = 1.0;
        weak_rival.values[2] = 1.4; // strong power edge -> score = -0.3 + 2.1 = 1.8
        let mut strong_rival = WarDecisionFeatures {
            values: [0.0; WAR_FEATURE_COUNT],
        };
        strong_rival.values[0] = 1.0;
        strong_rival.values[2] = -1.0; // outgunned -> score = -0.3 - 1.5 = -1.8

        let d = ranker
            .rank_candidates(&[peace, weak_rival, strong_rival], 0)
            .expect("valid war decision");
        assert_eq!(d.best_index, 1);
        assert_eq!(d.override_index, Some(1));
        assert!(d.softmax_margin >= 0.20);

        // When only a stronger rival exists, stay at peace (expert index 0).
        let d_peace = ranker
            .rank_candidates(&[peace, strong_rival], 0)
            .expect("valid peace decision");
        assert_eq!(d_peace.best_index, 0);
        assert_eq!(d_peace.override_index, None);
    }

    #[test]
    fn war_feature_extractor_is_strictly_fog_honest() {
        let mut g = Game::new(3, 36, 22, 99, 120, 2);
        // Found cities for seat 0 and seat 1 so we have geometry.
        for pid in [0usize, 1] {
            g.current = pid;
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind.as_str() == "settler")
                .expect("starting settler");
            g.apply(pid, &crate::game::Action::FoundCity { unit: settler })
                .expect("found capital");
        }
        g.current = 0;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);

        // Pin public HUD stats just as `player_decision_view` does so mutations
        // to hidden live units/cities test strict fog-honesty of spatial reads.
        let p1_city_id = g.player_city_ids(1)[0];
        let p1_city_pos = g.cities[&p1_city_id].pos;
        g.players[0].explored.insert(p1_city_pos);
        g.players[0].remembered_cities.insert(
            p1_city_id,
            crate::game::RememberedCity {
                id: p1_city_id,
                name: g.cities[&p1_city_id].name.clone(),
                owner: 1,
                pos: p1_city_pos,
                pop: 2,
                hp: 200,
                is_capital: true,
                palace: None,
                original_owner: 1,
                captured_from: None,
                occupied_from: None,
                wall_hp: 0,
                wall_max: 0,
                encampment_hp: 0,
                encampment_wall_hp: 0,
                encampment_pillaged: false,
                defending_districts: Vec::new(),
                religion: None,
                seen_turn: 1,
            },
        );

        let vis = g.player_visibility(0);
        assert!(
            !vis.contains(&p1_city_pos),
            "test requires rival capital to be explored but currently under fog"
        );
        // Freeze observed HUD figures like `player_decision_view` does.
        let view_before = g.player_decision_view(0);
        let baseline = extract_war_target_features(&view_before, 0, 1, false, true, false);
        assert!(baseline.values.iter().all(|v| v.is_finite()));

        // Mutate live hidden wall_max and pop on the fogged rival city WITHOUT
        // updating seat 0's remembered city memory; also mutate an unexplored
        // tile and a hidden rival unit outside seat 0's vision.
        let mut mutated = view_before.clone();
        if let Some(city) = mutated.cities.get_mut(&p1_city_id) {
            city.pop = 18;
            city.wall_hp = 300;
            city.buildings.push(name!("walls"));
        }
        let hidden_rival_uid = mutated
            .units
            .values()
            .find(|u| u.owner == 1 && !vis.contains(&u.pos))
            .map(|u| u.id);
        if let Some(uid) = hidden_rival_uid {
            mutated.units.get_mut(&uid).unwrap().hp = 12;
        }

        let after = extract_war_target_features(&mutated, 0, 1, false, true, false);
        assert_eq!(
            baseline.values, after.values,
            "live fogged city walls/pop or hidden units leaked into war features"
        );
    }

    fn sample_early_prod_ranker(
        weight_walls_threat: f64,
        weight_mil_threat: f64,
        min_margin: f64,
    ) -> EarlyProdRanker {
        let mut weights = vec![0.0; EARLY_PROD_FEATURE_COUNT];
        weights[16] = weight_walls_threat; // ix_walls_x_threat
        weights[18] = weight_mil_threat; // ix_military_x_threat
        EarlyProdRanker {
            schema: EARLY_PROD_RANKER_SCHEMA.to_string(),
            feature_names: EARLY_PROD_FEATURE_NAMES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            feature_means: vec![0.0; EARLY_PROD_FEATURE_COUNT],
            feature_stds: vec![1.0; EARLY_PROD_FEATURE_COUNT],
            weights,
            bias: 0.0,
            temperature: 1.0,
            min_margin,
            horizon_turns: 0,
        }
    }

    #[test]
    fn early_prod_ranker_validates_fails_closed_and_matches_softmax_margin() {
        let ranker = sample_early_prod_ranker(2.0, 1.2, 0.25);
        assert!(ranker.validate().is_ok());

        let mut bad_schema = ranker.clone();
        bad_schema.schema = "bad-early-prod-schema".into();
        assert!(bad_schema.validate().is_err());

        let mut bad_name = ranker.clone();
        bad_name.feature_names[16] = "drifted_feature".into();
        assert!(bad_name.validate().is_err());

        let mut nan_weight = ranker.clone();
        nan_weight.weights[0] = f64::NAN;
        assert!(nan_weight.validate().is_err());

        let mut bad_margin = ranker.clone();
        bad_margin.min_margin = 0.0;
        assert!(bad_margin.validate().is_err());

        let json = serde_json::to_string(&ranker).expect("serialize");
        let parsed = EarlyProdRanker::from_json(&json).expect("round-trip");
        assert_eq!(parsed, ranker);
        // Artifacts written before the horizon was kept still load, without a limit.
        let older = json.replace(",\"horizon_turns\":0", "");
        assert_ne!(older, json);
        assert_eq!(EarlyProdRanker::from_json(&older), Ok(ranker.clone()));

        // Expert = greedy Settler (score 0.0); Walls under threat (score 2.0);
        // Military under threat (score 0.6).
        let expert = EarlyProdFeatures {
            values: [0.0; EARLY_PROD_FEATURE_COUNT],
        };
        let mut walls = expert;
        walls.values[4] = 1.0;
        walls.values[16] = 1.0;
        let mut military = expert;
        military.values[3] = 1.0;
        military.values[18] = 0.5;

        let d = ranker
            .rank_candidates(&[expert, walls, military], 0)
            .expect("valid decision");
        assert_eq!(d.best_index, 1);
        assert_eq!(d.override_index, Some(1));
        assert!(d.softmax_margin >= 0.25);

        // High threshold abstains cleanly to scripted choice.
        let mut strict = ranker.clone();
        strict.min_margin = 0.90;
        let d_strict = strict
            .rank_candidates(&[expert, walls, military], 0)
            .expect("strict abstention");
        assert_eq!(d_strict.override_index, None);

        // Non-finite features fail closed.
        let mut bad_cand = walls;
        bad_cand.values[16] = f64::INFINITY;
        assert!(ranker.rank_candidates(&[expert, bad_cand], 0).is_none());
    }

    #[test]
    fn early_prod_feature_extractor_is_strictly_fog_honest() {
        let mut g = Game::new(4, 36, 22, 137, 120, 2);
        // Found cities for seats 0, 1, 2.
        for pid in [0usize, 1, 2] {
            g.current = pid;
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind.as_str() == "settler")
                .expect("starting settler");
            g.apply(pid, &crate::game::Action::FoundCity { unit: settler })
                .expect("found capital");
        }
        g.current = 0;
        g.turn = 25;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);

        let p0_city = g.player_city_ids(0)[0];
        let view_before = g.player_decision_view(0);
        let vis = view_before.player_visibility(0);
        let explored = view_before.players[0].explored.clone();

        let probe_items = [
            Item::Unit {
                unit: name!("settler"),
            },
            Item::Unit {
                unit: name!("warrior"),
            },
            Item::Unit {
                unit: name!("slinger"),
            },
            Item::Building {
                building: name!("walls"),
            },
            Item::Building {
                building: name!("monument"),
            },
            Item::Unit {
                unit: name!("builder"),
            },
            Item::Unit {
                unit: name!("scout"),
            },
        ];

        let baseline: Vec<EarlyProdFeatures> = probe_items
            .iter()
            .enumerate()
            .map(|(rank, item)| {
                extract_early_prod_features(&view_before, 0, p0_city, item, rank == 0, rank)
            })
            .collect();
        for f in &baseline {
            assert!(f.values.iter().all(|v| v.is_finite()));
        }

        // Mutate:
        // (1) Hidden/unexplored rival tiles (terrain, hills, resources)
        // (2) Hidden/fogged rival cities & walls (both met seat 1 and unmet seat 2)
        // (3) Hidden rival units outside visibility
        // (4) Hidden rival treasuries (both met seat 1 and unmet seat 2)
        let mut mutated = view_before.clone();
        let hidden_tiles: Vec<Pos> = mutated
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| !explored.contains(pos) && !vis.contains(pos))
            .take(12)
            .collect();
        assert!(!hidden_tiles.is_empty(), "map must have unexplored tiles");
        for pos in &hidden_tiles {
            if let Some(tile) = mutated.map.tiles.get_mut(pos) {
                tile.hills = !tile.hills;
                tile.resource = Some(name!("iron"));
            }
        }
        // Mutate any hidden/unexplored rival cities & walls, and inject a hidden
        // rival city on an unexplored tile.
        for city in mutated.cities.values_mut() {
            if city.owner != 0 && !vis.contains(&city.pos) {
                city.pop = 22;
                city.wall_hp = 300;
                city.buildings.push(name!("walls"));
            }
        }
        // Mutate hidden rival units outside visibility.
        for unit in mutated.units.values_mut() {
            if unit.owner != 0 && !vis.contains(&unit.pos) {
                unit.hp = 13;
                unit.pos = hidden_tiles[0];
            }
        }
        // Mutate hidden rival treasuries massively for both met & unmet rivals!
        mutated.players[1].gold = 99_999.0;
        mutated.players[2].gold = 88_888.0;
        mutated.players[3].gold = 77_777.0;

        let after: Vec<EarlyProdFeatures> = probe_items
            .iter()
            .enumerate()
            .map(|(rank, item)| {
                extract_early_prod_features(&mutated, 0, p0_city, item, rank == 0, rank)
            })
            .collect();
        assert_eq!(
            baseline, after,
            "hidden rival tiles, cities/walls, units, or treasuries leaked into early-prod features"
        );
    }

    fn sample_mid_late_prod_ranker(
        weight_space_late: f64,
        weight_spy_threat: f64,
        min_margin: f64,
    ) -> MidLateProdRanker {
        let mut weights = vec![0.0; MID_LATE_PROD_FEATURE_COUNT];
        weights[15] = weight_space_late; // ix_space_x_late_turn
        weights[18] = weight_spy_threat; // ix_spy_x_rival_space_threat
        MidLateProdRanker {
            schema: MID_LATE_PROD_RANKER_SCHEMA.to_string(),
            feature_names: MID_LATE_PROD_FEATURE_NAMES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            feature_means: vec![0.0; MID_LATE_PROD_FEATURE_COUNT],
            feature_stds: vec![1.0; MID_LATE_PROD_FEATURE_COUNT],
            weights,
            bias: 0.0,
            temperature: 1.0,
            min_margin,
            horizon_turns: 0,
        }
    }

    #[test]
    fn mid_late_prod_ranker_validates_fails_closed_and_matches_softmax_margin() {
        let ranker = sample_mid_late_prod_ranker(2.2, 1.3, 0.25);
        assert!(ranker.validate().is_ok());

        let mut bad_schema = ranker.clone();
        bad_schema.schema = "bad-mid-late-prod-schema".into();
        assert!(bad_schema.validate().is_err());

        let mut bad_name = ranker.clone();
        bad_name.feature_names[15] = "drifted_feature".into();
        assert!(bad_name.validate().is_err());

        let mut nan_weight = ranker.clone();
        nan_weight.weights[0] = f64::NAN;
        assert!(nan_weight.validate().is_err());

        let mut bad_margin = ranker.clone();
        bad_margin.min_margin = 1.0;
        assert!(bad_margin.validate().is_err());

        let json = serde_json::to_string(&ranker).expect("serialize");
        let parsed = MidLateProdRanker::from_json(&json).expect("round-trip");
        assert_eq!(parsed, ranker);

        let expert = MidLateProdFeatures {
            values: [0.0; MID_LATE_PROD_FEATURE_COUNT],
        };
        let mut space = expert;
        space.values[2] = 1.0;
        space.values[15] = 1.0;
        let mut spy = expert;
        spy.values[6] = 1.0;
        spy.values[18] = 0.5;

        let d = ranker
            .rank_candidates(&[expert, space, spy], 0)
            .expect("valid decision");
        assert_eq!(d.best_index, 1);
        assert_eq!(d.override_index, Some(1));
        assert!(d.softmax_margin >= 0.25);

        let mut strict = ranker.clone();
        strict.min_margin = 0.92;
        assert_eq!(
            strict
                .rank_candidates(&[expert, space, spy], 0)
                .expect("strict abstention")
                .override_index,
            None
        );

        let mut bad_cand = space;
        bad_cand.values[15] = f64::NEG_INFINITY;
        assert!(ranker.rank_candidates(&[expert, bad_cand], 0).is_none());
    }

    #[test]
    fn mid_late_prod_feature_extractor_is_strictly_fog_honest() {
        let mut g = Game::new(4, 36, 22, 149, 250, 2);
        for pid in [0usize, 1, 2] {
            g.current = pid;
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind.as_str() == "settler")
                .expect("starting settler");
            g.apply(pid, &crate::game::Action::FoundCity { unit: settler })
                .expect("found capital");
        }
        g.current = 0;
        g.turn = 135;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);

        let p0_city = g.player_city_ids(0)[0];
        let view_before = g.player_decision_view(0);
        let vis = view_before.player_visibility(0);
        let explored = view_before.players[0].explored.clone();

        let probe_items = [
            Item::Project {
                project: name!("launch_earth_satellite"),
            },
            Item::Building {
                building: name!("research_lab"),
            },
            Item::Building {
                building: name!("walls"),
            },
            Item::Unit { unit: name!("spy") },
            Item::Unit {
                unit: name!("builder"),
            },
            Item::Unit {
                unit: name!("trader"),
            },
            Item::Unit {
                unit: name!("bombard"),
            },
        ];

        let baseline: Vec<MidLateProdFeatures> = probe_items
            .iter()
            .enumerate()
            .map(|(rank, item)| {
                extract_mid_late_prod_features(&view_before, 0, p0_city, item, rank == 0, rank)
            })
            .collect();
        for f in &baseline {
            assert!(f.values.iter().all(|v| v.is_finite()));
        }

        let mut mutated = view_before.clone();
        let hidden_tiles: Vec<Pos> = mutated
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| !explored.contains(pos) && !vis.contains(pos))
            .take(12)
            .collect();
        assert!(!hidden_tiles.is_empty());
        for pos in &hidden_tiles {
            if let Some(tile) = mutated.map.tiles.get_mut(pos) {
                tile.hills = !tile.hills;
                tile.resource = Some(name!("aluminum"));
            }
        }
        for city in mutated.cities.values_mut() {
            if city.owner != 0 && !vis.contains(&city.pos) {
                city.pop = 26;
                city.wall_hp = 400;
                city.buildings.push(name!("walls"));
            }
        }
        for unit in mutated.units.values_mut() {
            if unit.owner != 0 && !vis.contains(&unit.pos) {
                unit.hp = 9;
                unit.pos = hidden_tiles[0];
            }
        }
        mutated.players[1].gold = 99_999.0;
        mutated.players[2].gold = 88_888.0;
        mutated.players[3].gold = 77_777.0;

        let after: Vec<MidLateProdFeatures> = probe_items
            .iter()
            .enumerate()
            .map(|(rank, item)| {
                extract_mid_late_prod_features(&mutated, 0, p0_city, item, rank == 0, rank)
            })
            .collect();
        assert_eq!(
            baseline, after,
            "hidden rival tiles, cities/walls, units, or treasuries leaked into mid-late-prod features"
        );
    }

    #[test]
    fn peace_timing_ranker_validates_and_extractor_is_strictly_fog_honest() {
        let mut weights = vec![0.0; PEACE_TIMING_FEATURE_COUNT];
        weights[18] = 1.6; // ix_peaceful_lane_x_stall
        weights[19] = 1.2; // ix_outgunned_or_multifront
        let peace_ranker = PeaceTimingRanker {
            schema: PEACE_TIMING_RANKER_SCHEMA.to_string(),
            feature_names: PEACE_TIMING_FEATURE_NAMES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            feature_means: vec![0.0; PEACE_TIMING_FEATURE_COUNT],
            feature_stds: vec![1.0; PEACE_TIMING_FEATURE_COUNT],
            weights,
            bias: 0.0,
            temperature: 1.0,
            min_margin: 0.20,
        };
        assert!(peace_ranker.validate().is_ok());
        let carrier = WarDecisionRanker::from_peace_timing(peace_ranker.clone()).unwrap();
        assert!(carrier.peace_only);
        assert!(carrier.validate().is_ok());

        let cont = extract_continue_war_features(true);
        let mut peace = PeaceTimingFeatures {
            values: [0.0; PEACE_TIMING_FEATURE_COUNT],
        };
        peace.values[0] = 1.0;
        peace.values[18] = 1.0;
        let dec = peace_ranker
            .rank_candidates(&[cont, peace], 0)
            .expect("peace decision");
        assert_eq!(dec.override_index, Some(1));

        // Strict fog-honesty test on an active war board.
        let mut g = Game::new(3, 36, 22, 173, 160, 2);
        for pid in [0usize, 1] {
            g.current = pid;
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind.as_str() == "settler")
                .unwrap();
            g.apply(pid, &crate::game::Action::FoundCity { unit: settler })
                .unwrap();
        }
        g.current = 0;
        g.turn = 55;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        let _ = g.apply(0, &crate::game::Action::DeclareWar { player: 1 });
        let p1_city_id = g.player_city_ids(1)[0];
        let p1_city_pos = g.cities[&p1_city_id].pos;
        g.players[0].explored.insert(p1_city_pos);

        let view_before = g.player_decision_view(0);
        let vis = view_before.player_visibility(0);
        let baseline =
            extract_make_peace_features(&view_before, 0, 1, false, true, false, false, 0.0);
        assert!(baseline.values.iter().all(|v| v.is_finite()));

        let mut mutated = view_before.clone();
        if !vis.contains(&p1_city_pos) {
            if let Some(city) = mutated.cities.get_mut(&p1_city_id) {
                city.hp = 40;
                city.pop = 20;
            }
        }
        for unit in mutated.units.values_mut() {
            if unit.owner != 0 && !vis.contains(&unit.pos) {
                unit.hp = 5;
            }
        }
        mutated.players[1].gold = 75_000.0;
        let after = extract_make_peace_features(&mutated, 0, 1, false, true, false, false, 0.0);
        assert_eq!(
            baseline.values, after.values,
            "hidden fogged city HP, hidden units, or rival gold leaked into peace-timing features"
        );
    }
}
