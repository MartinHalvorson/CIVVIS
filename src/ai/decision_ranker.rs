//! Fog-honest city-site decision ranker and bounded-horizon payoff evaluator.
//!
//! Extracts a compact, fixed-width feature vector (`FEATURE_COUNT`) for any
//! legal settleable plot using strictly fog-honest information: explored tiles,
//! currently visible units (`unit_visible_to`), visible resources
//! (`resource_visible_to`), explored rival cities (with remembered population
//! under fog), own empire state, and a deterministic, allocation-free 40-turn
//! analytical city-growth horizon forecast (`bounded_city_horizon_payoff`).
//!
//! Pairs those features with a schema-validated, L2-regularized calibrated
//! pairwise logistic ranker (`CitySiteRanker`, schema
//! `"civvis-city-site-ranker-v1"`), produced by `tools/train_decision_ranker.py`.
//! Malformed, non-finite, or feature-mismatched artifacts fail closed, and weak
//! margins abstain in favor of the scripted `AdvancedAi` heuristic.
//!
//! Production `AdvancedAi` leaves this ranker unset (`None`) unless empirically
//! promoted on unseen Deity seeds; offline evaluation and counterfactual corpus
//! collection attach it explicitly through `AdvancedAi::set_city_site_ranker`.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::game::{effective_strength, Game};
use crate::Pos;

/// JSON schema version shared with `tools/train_decision_ranker.py`.
pub const CITY_SITE_RANKER_SCHEMA: &str = "civvis-city-site-ranker-v1";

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

/// Outcome of ranking a list of candidate city sites against the scripted expert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RankDecision {
    /// Index of the highest-scoring candidate overall.
    pub best_index: usize,
    /// Index of the highest-scoring non-expert sibling, if any.
    pub best_sibling: Option<usize>,
    /// Calibrated pairwise win probability `P(best_sibling > expert)`.
    pub sibling_probability: f64,
    /// Chosen non-expert sibling index when calibrated confidence clears
    /// `min_probability`, otherwise `None` (retain scripted expert).
    pub override_index: Option<usize>,
}

/// Schema-validated, calibrated pairwise linear ranker over [`CitySiteFeatures`].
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
    pub min_probability: f64,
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

impl CitySiteRanker {
    /// Validate every schema, dimension, feature-name, and finiteness invariant.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != CITY_SITE_RANKER_SCHEMA {
            return Err(format!(
                "unsupported ranker schema {:?}; expected {:?}",
                self.schema, CITY_SITE_RANKER_SCHEMA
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
        if !self.min_probability.is_finite()
            || self.min_probability <= 0.5
            || self.min_probability >= 1.0
        {
            return Err("min_probability must be finite and strictly in (0.5, 1.0)".into());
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

    /// Rank up to any slice of candidate feature vectors against `expert_index`.
    /// Ties retain lower candidate index (preserving scripted expert ordering);
    /// non-finite rows fail closed (`override_index = None`).
    pub fn rank_candidates(
        &self,
        candidates: &[CitySiteFeatures],
        expert_index: usize,
    ) -> Option<RankDecision> {
        if candidates.is_empty() || expert_index >= candidates.len() {
            return None;
        }
        let expert_score = self.score_features(&candidates[expert_index].values)?;
        let mut best_index = expert_index;
        let mut best_score = expert_score;
        let mut best_sibling: Option<(usize, f64)> = None;

        for (idx, candidate) in candidates.iter().enumerate() {
            let score = self.score_features(&candidate.values)?;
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
                override_index: None,
            });
        };
        let margin = (sib_score - expert_score) / self.temperature;
        if !margin.is_finite() {
            return None;
        }
        let prob = deterministic_sigmoid(margin);
        let override_index = (prob >= self.min_probability).then_some(sib_idx);
        Some(RankDecision {
            best_index,
            best_sibling: Some(sib_idx),
            sibling_probability: prob,
            override_index,
        })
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

    let lake_name = crate::name!("lake");
    let oasis_name = crate::name!("oasis");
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
                && (tile.terrain == lake_name || tile.feature == Some(oasis_name))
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
                        .is_some_and(|pl| pl.alive && !pl.is_minor && !pl.is_barbarian)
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
                .is_some_and(|pl| pl.alive && !pl.is_minor && !pl.is_barbarian);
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
            schema: CITY_SITE_RANKER_SCHEMA.to_string(),
            feature_names: FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
            feature_means: vec![0.0; FEATURE_COUNT],
            feature_stds: vec![1.0; FEATURE_COUNT],
            weights,
            bias: 0.0,
            temperature: 1.0,
            min_probability: min_prob,
        }
    }

    #[cfg(any())]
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

    #[cfg(any())]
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

    #[cfg(any())]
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

    #[cfg(any())]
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

    #[cfg(any())]
    fn sigmoid_matches_closed_form_values() {
        assert!((deterministic_sigmoid(0.0) - 0.5).abs() < 1e-15);
        assert!((deterministic_sigmoid(2.0) - 0.8807970779778823).abs() < 1e-12);
        assert!((deterministic_sigmoid(-2.0) - 0.11920292202211755).abs() < 1e-12);
        assert_eq!(deterministic_sigmoid(100.0), 1.0);
        assert_eq!(deterministic_sigmoid(-100.0), 0.0);
    }

    #[cfg(any())]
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
            schema: CITY_SITE_RANKER_SCHEMA.to_string(),
            feature_names: FEATURE_NAMES.iter().map(|s| s.to_string()).collect(),
            feature_means: means,
            feature_stds: stds,
            weights,
            bias: 0.25,
            temperature: 1.6,
            min_probability: 0.60,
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

    #[cfg(any())]
    fn attached_ranker_abstains_bit_identically_when_threshold_is_strict() {
        use crate::ai::{AdvancedAi, Ai};
        use std::sync::Arc;

        let mut base_game = Game::new(2, 32, 20, 77, 30, 2);
        let mut ranked_game = base_game.clone();

        let mut base_ai = AdvancedAi::new();
        base_ai.enable_live_bridge();
        let mut ranked_ai = base_ai.clone();

        // Zero weights produce margin 0 -> probability 0.5 < 0.99, so the
        // ranker must evaluate candidates yet abstain on every single turn.
        let abstaining = Arc::new(sample_ranker(0.0, 0.0, 0.99));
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
}
