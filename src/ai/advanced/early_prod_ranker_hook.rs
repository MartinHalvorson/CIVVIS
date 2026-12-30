//! Runtime and counterfactual hook for [`EarlyProdRanker`] in `AdvancedAi`.
//!
//! Keeps all turns 1–60 early production queue evaluation, candidate-bucket
//! construction, and counterfactual intervention logic cleanly decoupled from
//! `src/ai/advanced.rs` and `src/ai/advanced/empire_turn.rs`.
//!
//! When neither `early_prod_ranker` nor `forced_early_prod` is attached (the
//! production default), `AdvancedAi` skips this module completely with zero
//! extra work and bit-identical production play.

use std::collections::BTreeSet;

use crate::ai::decision_ranker::{
    classify_early_prod_bucket, classify_mid_late_prod_bucket,
    extract_early_prod_features_with_context, extract_mid_late_prod_features_with_context,
    EarlyProdBucket, EarlyProdContext, EarlyProdFeatures, MidLateProdBucket, MidLateProdContext,
    MidLateProdFeatures, EARLY_PROD_MAX_TURN, MID_LATE_PROD_MIN_TURN,
};
use crate::game::{Action, Game, Item};
use crate::shared_sort::SharedSort;

use super::{AdvancedAi, StrategicPlan};

/// Canonical maximum strategic candidate pool size shared between
/// `decision_corpus collect --domain early-prod-queue` and live `EarlyProdRanker`
/// evaluation so training and live inference see the exact same pool shape.
pub const EARLY_PROD_DEFAULT_POOL_CAP: usize = 6;

/// Canonical maximum strategic candidate pool size for `MidLateProdRanker`
/// (`turns >= 61`).
pub const MID_LATE_PROD_DEFAULT_POOL_CAP: usize = 6;

/// One legal mid/late production candidate (`turns >= 61`) with its strategic
/// role, scripted heuristic score/rank, and strictly fog-honest features.
#[derive(Clone, Debug)]
pub struct MidLateProdCandidate {
    pub item: Item,
    pub bucket: MidLateProdBucket,
    pub role: String,
    pub heuristic_score: f64,
    pub scripted_rank: usize,
    pub features: MidLateProdFeatures,
}

/// One legal early production candidate with its strategic role, scripted
/// heuristic score/rank, and extracted strictly fog-honest features.
#[derive(Clone, Debug)]
pub struct EarlyProdCandidate {
    pub item: Item,
    pub bucket: EarlyProdBucket,
    pub role: String,
    pub heuristic_score: f64,
    pub scripted_rank: usize,
    pub features: EarlyProdFeatures,
}

fn item_stable_key(item: &Item) -> String {
    format!("{item:?}")
}

fn item_role_label(g: &Game, item: &Item, is_expert: bool) -> String {
    let bucket = classify_early_prod_bucket(g, item);
    let prefix = if is_expert { "expert_" } else { "" };
    match item {
        Item::Unit { unit } => format!("{prefix}{}:{}", bucket.as_str(), unit.as_str()),
        Item::Building { building } => format!("{prefix}{}:{}", bucket.as_str(), building.as_str()),
        Item::District { district, .. } => {
            format!("{prefix}{}:{}", bucket.as_str(), district.as_str())
        }
        Item::Wonder { wonder, .. } => format!("{prefix}wonder:{}", wonder.as_str()),
        Item::Project { project } => format!("{prefix}project:{}", project.as_str()),
        Item::Repair { repair, .. } => format!("{prefix}repair:{}", repair.as_str()),
        _ => format!("{prefix}{}", bucket.as_str()),
    }
}

/// Build a deterministic, deduplicated strategic candidate pool (candidate 0 =
/// `scripted_item`) from legal producible items and their scripted
/// `production_values` scores.
///
/// Phase 1: Candidate 0 is ALWAYS `scripted_item`.
/// Phase 2: One best legal item (by scripted score) for each of the 6 core
///          strategic buckets not yet represented: Settler, Military, Walls,
///          District, Building, Civilian.
/// Phase 3: If fewer than `max_candidates` buckets are legal (e.g. turns 1–15
///          before Walls/Districts unlock), fill remaining slots with distinct
///          high-leverage sub-types (ranged military, builder, scout, trader,
///          campus/holy_site/encampment, extra building) up to `max_candidates`.
pub(crate) fn build_early_prod_candidate_pool(
    g: &Game,
    pid: usize,
    cid: u32,
    scripted_item: &Item,
    scored_items: &[(Item, f64)],
    max_candidates: usize,
) -> Vec<EarlyProdCandidate> {
    if max_candidates == 0 || !g.cities.contains_key(&cid) {
        return Vec::new();
    }

    // Sort all legal items deterministically by descending scripted score so
    // `scripted_rank` and bucket-best picks are 100% reproducible.
    let mut ranked: Vec<(Item, f64, String)> = scored_items
        .iter()
        .filter(|(item, _)| g.can_produce(pid, cid, item))
        .map(|(item, score)| (item.clone(), *score, item_stable_key(item)))
        .collect();
    ranked.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then_with(|| a.2.cmp(&b.2)));

    let scripted_score_for = |target: &Item| -> (f64, usize) {
        if let Some(pos) = ranked.iter().position(|(it, _, _)| it == target) {
            (ranked[pos].1, pos)
        } else {
            (0.0, ranked.len())
        }
    };

    let mut picked_items: Vec<(Item, bool)> = Vec::with_capacity(max_candidates);
    let mut seen_keys: BTreeSet<String> = BTreeSet::new();
    let mut seen_buckets: BTreeSet<EarlyProdBucket> = BTreeSet::new();

    // Phase 1: candidate 0 = scripted expert choice.
    let expert_key = item_stable_key(scripted_item);
    seen_keys.insert(expert_key);
    seen_buckets.insert(classify_early_prod_bucket(g, scripted_item));
    picked_items.push((scripted_item.clone(), true));

    // Phase 2: best legal representative from each core strategic bucket not yet covered.
    let core_buckets = [
        EarlyProdBucket::Settler,
        EarlyProdBucket::Military,
        EarlyProdBucket::Walls,
        EarlyProdBucket::District,
        EarlyProdBucket::Building,
        EarlyProdBucket::Civilian,
    ];
    for bucket in core_buckets {
        if picked_items.len() >= max_candidates {
            break;
        }
        if seen_buckets.contains(&bucket) {
            continue;
        }
        // For Military, prefer land combat units in early turns unless only naval exists.
        let pick = if bucket == EarlyProdBucket::Military {
            ranked
                .iter()
                .find(|(it, _, key)| {
                    !seen_keys.contains(key)
                        && classify_early_prod_bucket(g, it) == EarlyProdBucket::Military
                        && matches!(it, Item::Unit { unit } if g.rules.units.get(*unit).is_some_and(|s| s.domain.as_deref().unwrap_or("land") == "land"))
                })
                .or_else(|| {
                    ranked.iter().find(|(it, _, key)| {
                        !seen_keys.contains(key)
                            && classify_early_prod_bucket(g, it) == EarlyProdBucket::Military
                    })
                })
        } else {
            ranked.iter().find(|(it, _, key)| {
                !seen_keys.contains(key) && classify_early_prod_bucket(g, it) == bucket
            })
        };
        if let Some((item, _, key)) = pick {
            seen_keys.insert(key.clone());
            seen_buckets.insert(bucket);
            picked_items.push((item.clone(), false));
        }
    }

    // Phase 3: fill remaining slots with distinct high-leverage early sub-choices
    // (e.g., Slinger/Archer vs Warrior, Builder vs Scout vs Trader, extra district/building).
    let sub_predicates: [fn(&Game, &Item) -> bool; 6] = [
        |g, it| matches!(it, Item::Unit { unit } if g.rules.units.get(*unit).is_some_and(|s| s.class == "military" && s.ranged_strength > 0.0)),
        |_g, it| matches!(it, Item::Unit { unit } if *unit == "builder"),
        |g, it| matches!(it, Item::Unit { unit } if g.rules.units.get(*unit).is_some_and(|s| s.promotion_class == "recon")),
        |_g, it| matches!(it, Item::Unit { unit } if *unit == "trader"),
        |g, it| matches!(it, Item::District { district, .. } if matches!(g.district_family(*district).as_str(), "campus" | "holy_site" | "encampment")),
        |g, it| classify_early_prod_bucket(g, it) == EarlyProdBucket::Building,
    ];
    for pred in sub_predicates {
        if picked_items.len() >= max_candidates {
            break;
        }
        if picked_items.iter().any(|(it, _)| pred(g, it)) {
            continue;
        }
        if let Some((item, _, key)) = ranked
            .iter()
            .find(|(it, _, key)| !seen_keys.contains(key) && pred(g, it))
        {
            seen_keys.insert(key.clone());
            picked_items.push((item.clone(), false));
        }
    }

    let vis = g.player_visibility(pid);
    let ctx = EarlyProdContext::extract_with_visibility(g, pid, cid, |p| vis.contains(&p));

    picked_items
        .into_iter()
        .enumerate()
        .map(|(pool_idx, (item, is_expert))| {
            let (_raw_score, rank) = scripted_score_for(&item);
            let effective_rank = if is_expert { 0 } else { rank.saturating_add(1) };
            let heuristic_score = if is_expert {
                1.0
            } else {
                0.5 / (1.0 + pool_idx as f64)
            };
            let features = extract_early_prod_features_with_context(
                g,
                pid,
                cid,
                &item,
                &ctx,
                is_expert,
                effective_rank,
            );
            let bucket = classify_early_prod_bucket(g, &item);
            let role = item_role_label(g, &item, is_expert);
            EarlyProdCandidate {
                item,
                bucket,
                role,
                heuristic_score,
                scripted_rank: effective_rank,
                features,
            }
        })
        .collect()
}

fn mid_late_item_role_label(g: &Game, item: &Item, is_expert: bool) -> String {
    let bucket = classify_mid_late_prod_bucket(g, item);
    let prefix = if is_expert { "expert_" } else { "" };
    match item {
        Item::Unit { unit } => format!("{prefix}{}:{}", bucket.as_str(), unit.as_str()),
        Item::Building { building } => format!("{prefix}{}:{}", bucket.as_str(), building.as_str()),
        Item::District { district, .. } => {
            format!("{prefix}{}:{}", bucket.as_str(), district.as_str())
        }
        Item::Wonder { wonder, .. } => format!("{prefix}wonder:{}", wonder.as_str()),
        Item::Project { project } => format!("{prefix}project:{}", project.as_str()),
        Item::Repair { repair, .. } => format!("{prefix}repair:{}", repair.as_str()),
        _ => format!("{prefix}{}", bucket.as_str()),
    }
}

/// Build a deterministic, deduplicated mid/late strategic candidate pool
/// (candidate 0 = `scripted_item`) across VictoryProject, District, Building,
/// Military, Civilian, and WonderOrDefense buckets.
pub(crate) fn build_mid_late_prod_candidate_pool(
    g: &Game,
    pid: usize,
    cid: u32,
    scripted_item: &Item,
    scored_items: &[(Item, f64)],
    max_candidates: usize,
) -> Vec<MidLateProdCandidate> {
    if max_candidates == 0 || !g.cities.contains_key(&cid) {
        return Vec::new();
    }

    let mut ranked: Vec<(Item, f64, String)> = scored_items
        .iter()
        .filter(|(item, _)| g.can_produce(pid, cid, item))
        .map(|(item, score)| (item.clone(), *score, item_stable_key(item)))
        .collect();
    ranked.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then_with(|| a.2.cmp(&b.2)));

    let scripted_score_for = |target: &Item| -> (f64, usize) {
        if let Some(pos) = ranked.iter().position(|(it, _, _)| it == target) {
            (ranked[pos].1, pos)
        } else {
            (0.0, ranked.len())
        }
    };

    let mut picked_items: Vec<(Item, bool)> = Vec::with_capacity(max_candidates);
    let mut seen_keys: BTreeSet<String> = BTreeSet::new();
    let mut seen_buckets: BTreeSet<MidLateProdBucket> = BTreeSet::new();

    seen_keys.insert(item_stable_key(scripted_item));
    seen_buckets.insert(classify_mid_late_prod_bucket(g, scripted_item));
    picked_items.push((scripted_item.clone(), true));

    let core_buckets = [
        MidLateProdBucket::VictoryProject,
        MidLateProdBucket::District,
        MidLateProdBucket::Building,
        MidLateProdBucket::Military,
        MidLateProdBucket::Civilian,
        MidLateProdBucket::WonderOrDefense,
    ];
    for bucket in core_buckets {
        if picked_items.len() >= max_candidates {
            break;
        }
        if seen_buckets.contains(&bucket) {
            continue;
        }
        if let Some((item, _, key)) = ranked.iter().find(|(it, _, key)| {
            !seen_keys.contains(key) && classify_mid_late_prod_bucket(g, it) == bucket
        }) {
            seen_keys.insert(key.clone());
            seen_buckets.insert(bucket);
            picked_items.push((item.clone(), false));
        }
    }

    let sub_predicates: [fn(&Game, &Item) -> bool; 6] = [
        |_g, it| matches!(it, Item::Unit { unit } if *unit == "spy"),
        |_g, it| matches!(it, Item::Unit { unit } if *unit == "builder"),
        |_g, it| matches!(it, Item::Unit { unit } if *unit == "trader"),
        |g, it| matches!(it, Item::Unit { unit } if g.rules.units.get(*unit).is_some_and(|s| s.class == "military" && (s.domain.as_deref() == Some("air") || s.promotion_class == "siege" || s.bombard_strength > 0.0))),
        |g, it| classify_mid_late_prod_bucket(g, it) == MidLateProdBucket::Building,
        |g, it| classify_mid_late_prod_bucket(g, it) == MidLateProdBucket::Military,
    ];
    for pred in sub_predicates {
        if picked_items.len() >= max_candidates {
            break;
        }
        if picked_items.iter().any(|(it, _)| pred(g, it)) {
            continue;
        }
        if let Some((item, _, key)) = ranked
            .iter()
            .find(|(it, _, key)| !seen_keys.contains(key) && pred(g, it))
        {
            seen_keys.insert(key.clone());
            picked_items.push((item.clone(), false));
        }
    }

    let vis = g.player_visibility(pid);
    let ctx = MidLateProdContext::extract_with_visibility(g, pid, cid, |p| vis.contains(&p));

    picked_items
        .into_iter()
        .enumerate()
        .map(|(pool_idx, (item, is_expert))| {
            let (_raw_score, rank) = scripted_score_for(&item);
            let effective_rank = if is_expert { 0 } else { rank.saturating_add(1) };
            let heuristic_score = if is_expert {
                1.0
            } else {
                0.5 / (1.0 + pool_idx as f64)
            };
            let features = extract_mid_late_prod_features_with_context(
                g,
                pid,
                cid,
                &item,
                &ctx,
                is_expert,
                effective_rank,
            );
            let bucket = classify_mid_late_prod_bucket(g, &item);
            let role = mid_late_item_role_label(g, &item, is_expert);
            MidLateProdCandidate {
                item,
                bucket,
                role,
                heuristic_score,
                scripted_rank: effective_rank,
                features,
            }
        })
        .collect()
}

impl AdvancedAi {
    /// Probe the scripted early production choice and full strategic candidate
    /// pool for idle city `cid` on fog-honest decision view `view`, without
    /// mutating `self` or `view`.
    pub fn probe_early_prod_decision(
        &self,
        view: &Game,
        pid: usize,
        cid: u32,
        max_candidates: usize,
    ) -> Option<(Item, Vec<EarlyProdCandidate>)> {
        if view.turn == 0 || view.turn > EARLY_PROD_MAX_TURN {
            return None;
        }
        let city = view.cities.get(&cid)?;
        if city.owner != pid || !city.queue.is_empty() {
            return None;
        }

        // Run a clean clone through `plan_observed_turn` to capture the exact
        // scripted expert production choice (including opening book, claims,
        // governors, and `claim_opening_archer`).
        let mut probe_ai = self.clone();
        probe_ai.early_prod_ranker = None;
        probe_ai.mid_late_prod_ranker = None;
        probe_ai.forced_early_prod = None;
        probe_ai.early_prod_turn_decisions.borrow_mut().clear();
        probe_ai.war_decision_ranker = None;
        probe_ai.forced_war_decision = None;
        let mut probe_g = view.clone();
        probe_ai.plan_observed_turn(&mut probe_g, pid);
        let scripted_item = probe_g.cities.get(&cid)?.queue.first()?.clone();
        if !view.can_produce(pid, cid, &scripted_item) {
            return None;
        }

        // Compute scripted `production_values` on `view` for deterministic
        // within-bucket selection (strictly on the fog-honest view).
        let plan = probe_ai.assess(view, pid);
        let counts = probe_ai.counts_without_city_queue(view, pid, cid);
        let items = view.producible_items(pid, cid);
        let scores = probe_ai.production_values(view, pid, cid, &items, &plan, counts);
        let scored: Vec<(Item, f64)> = items.into_iter().zip(scores).collect();

        let candidates = build_early_prod_candidate_pool(
            view,
            pid,
            cid,
            &scripted_item,
            &scored,
            max_candidates,
        );
        if candidates.len() < 2 {
            return None;
        }
        Some((scripted_item, candidates))
    }

    /// Probe the scripted mid/late (`turns >= 61`) production choice and full
    /// strategic candidate pool for idle city `cid` on fog-honest decision view
    /// `view`, without mutating `self` or `view`.
    pub fn probe_mid_late_prod_decision(
        &self,
        view: &Game,
        pid: usize,
        cid: u32,
        max_candidates: usize,
    ) -> Option<(Item, Vec<MidLateProdCandidate>)> {
        if view.turn < MID_LATE_PROD_MIN_TURN {
            return None;
        }
        let city = view.cities.get(&cid)?;
        if city.owner != pid || !city.queue.is_empty() {
            return None;
        }

        let mut probe_ai = self.clone();
        probe_ai.early_prod_ranker = None;
        probe_ai.mid_late_prod_ranker = None;
        probe_ai.forced_early_prod = None;
        probe_ai.early_prod_turn_decisions.borrow_mut().clear();
        probe_ai.war_decision_ranker = None;
        probe_ai.forced_war_decision = None;
        let mut probe_g = view.clone();
        probe_ai.plan_observed_turn(&mut probe_g, pid);
        let scripted_item = probe_g.cities.get(&cid)?.queue.first()?.clone();
        if !view.can_produce(pid, cid, &scripted_item) {
            return None;
        }

        let plan = probe_ai.assess(view, pid);
        let counts = probe_ai.counts_without_city_queue(view, pid, cid);
        let items = view.producible_items(pid, cid);
        let scores = probe_ai.production_values(view, pid, cid, &items, &plan, counts);
        let scored: Vec<(Item, f64)> = items.into_iter().zip(scores).collect();

        let candidates = build_mid_late_prod_candidate_pool(
            view,
            pid,
            cid,
            &scripted_item,
            &scored,
            max_candidates,
        );
        if candidates.len() < 2 {
            return None;
        }
        Some((scripted_item, candidates))
    }

    /// Runtime and counterfactual early production queue hook invoked right
    /// after `run_production` ONLY when `early_prod_ranker` or
    /// `forced_early_prod` is attached. Production play never enters this path.
    pub(super) fn apply_early_prod_ranker(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        idle_cities_before: &[u32],
    ) {
        // 1. Counterfactual pinned production item (used by `decision_corpus collect`).
        if let Some((forced_cid, start_turn, forced_item)) = self.forced_early_prod.clone() {
            let expired = g.turn > start_turn.saturating_add(25)
                || !g.cities.get(&forced_cid).is_some_and(|c| c.owner == pid);
            if expired {
                self.forced_early_prod = None;
            } else if g.turn == start_turn {
                if g.can_produce(pid, forced_cid, &forced_item) {
                    let _ = g.apply(
                        pid,
                        &Action::Produce {
                            city: forced_cid,
                            item: forced_item,
                        },
                    );
                }
                return;
            } else if g.turn > start_turn {
                // If the city finished (queue was empty before `run_production`
                // on a subsequent turn), release the pin so ordinary AI resumes.
                if idle_cities_before.contains(&forced_cid) {
                    self.forced_early_prod = None;
                } else if g.can_produce(pid, forced_cid, &forced_item) {
                    let _ = g.apply(
                        pid,
                        &Action::Produce {
                            city: forced_cid,
                            item: forced_item,
                        },
                    );
                } else {
                    self.forced_early_prod = None;
                }
                return;
            }
        }

        // 2. Runtime listwise `EarlyProdRanker` (turns 1..=60) or
        //    `MidLateProdRanker` (turns 61+) evaluation.
        if g.turn == 0 {
            return;
        }
        if g.turn >= MID_LATE_PROD_MIN_TURN {
            self.apply_mid_late_prod_ranker(g, pid, plan, idle_cities_before);
            return;
        }
        let Some(ranker) = self.early_prod_ranker.clone() else {
            return;
        };

        // Of earlier turns keep only the overrides: the next one waits for them.
        self.early_prod_turn_decisions
            .borrow_mut()
            .retain(|&(t, _), chosen| t == g.turn || chosen.is_some());

        for &cid in idle_cities_before {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if city.owner != pid {
                continue;
            }
            // Preserve consistent per-turn choice across multi-frame observed passes.
            if let Some(cached) = self
                .early_prod_turn_decisions
                .borrow()
                .get(&(g.turn, cid))
                .cloned()
            {
                if let Some(override_item) = cached {
                    if g.can_produce(pid, cid, &override_item) {
                        let _ = g.apply(
                            pid,
                            &Action::Produce {
                                city: cid,
                                item: override_item,
                            },
                        );
                    }
                }
                continue;
            }
            if self.early_prod_override_stands(g.turn, ranker.horizon_turns) {
                continue;
            }

            let Some(scripted_item) = city.queue.first().cloned() else {
                continue;
            };
            if !g.can_produce(pid, cid, &scripted_item) {
                continue;
            }

            let counts = self.counts_without_city_queue(g, pid, cid);
            let items = g.producible_items(pid, cid);
            let scores = self.production_values(g, pid, cid, &items, plan, counts);
            let scored: Vec<(Item, f64)> = items.into_iter().zip(scores).collect();

            let candidates = build_early_prod_candidate_pool(
                g,
                pid,
                cid,
                &scripted_item,
                &scored,
                EARLY_PROD_DEFAULT_POOL_CAP,
            );
            if candidates.len() < 2 {
                self.early_prod_turn_decisions
                    .borrow_mut()
                    .insert((g.turn, cid), None);
                continue;
            }

            let feats: Vec<EarlyProdFeatures> = candidates.iter().map(|c| c.features).collect();
            let (decisions, overrides) = self.early_prod_ranker_stats.get();
            let chosen_override = if let Some(decision) = ranker.rank_candidates(&feats, 0) {
                if let Some(idx) = decision.override_index {
                    self.early_prod_ranker_stats
                        .set((decisions + 1, overrides + 1));
                    Some(candidates[idx].item.clone())
                } else {
                    self.early_prod_ranker_stats.set((decisions + 1, overrides));
                    None
                }
            } else {
                None
            };

            if let Some(ref override_item) = chosen_override {
                let _ = g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: override_item.clone(),
                    },
                );
            }
            self.early_prod_turn_decisions
                .borrow_mut()
                .insert((g.turn, cid), chosen_override);
        }
    }

    /// Whether an override, in any city, is younger than the `horizon` its
    /// payoff was measured over. Scripted play has to follow it until then.
    fn early_prod_override_stands(&self, turn: u32, horizon: u32) -> bool {
        self.early_prod_turn_decisions
            .borrow()
            .iter()
            .any(|(&(made, _), chosen)| chosen.is_some() && turn < made.saturating_add(horizon))
    }

    fn apply_mid_late_prod_ranker(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        idle_cities_before: &[u32],
    ) {
        let Some(ranker) = self.mid_late_prod_ranker.clone() else {
            return;
        };

        self.early_prod_turn_decisions
            .borrow_mut()
            .retain(|&(t, _), chosen| t == g.turn || chosen.is_some());

        for &cid in idle_cities_before {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if city.owner != pid {
                continue;
            }
            if let Some(cached) = self
                .early_prod_turn_decisions
                .borrow()
                .get(&(g.turn, cid))
                .cloned()
            {
                if let Some(override_item) = cached {
                    if g.can_produce(pid, cid, &override_item) {
                        let _ = g.apply(
                            pid,
                            &Action::Produce {
                                city: cid,
                                item: override_item,
                            },
                        );
                    }
                }
                continue;
            }
            if self.early_prod_override_stands(g.turn, ranker.horizon_turns) {
                continue;
            }

            let Some(scripted_item) = city.queue.first().cloned() else {
                continue;
            };
            if !g.can_produce(pid, cid, &scripted_item) {
                continue;
            }

            let counts = self.counts_without_city_queue(g, pid, cid);
            let items = g.producible_items(pid, cid);
            let scores = self.production_values(g, pid, cid, &items, plan, counts);
            let scored: Vec<(Item, f64)> = items.into_iter().zip(scores).collect();

            let candidates = build_mid_late_prod_candidate_pool(
                g,
                pid,
                cid,
                &scripted_item,
                &scored,
                MID_LATE_PROD_DEFAULT_POOL_CAP,
            );
            if candidates.len() < 2 {
                self.early_prod_turn_decisions
                    .borrow_mut()
                    .insert((g.turn, cid), None);
                continue;
            }

            let feats: Vec<MidLateProdFeatures> = candidates.iter().map(|c| c.features).collect();
            let (decisions, overrides) = self.mid_late_prod_ranker_stats.get();
            let chosen_override = if let Some(decision) = ranker.rank_candidates(&feats, 0) {
                if let Some(idx) = decision.override_index {
                    self.mid_late_prod_ranker_stats
                        .set((decisions + 1, overrides + 1));
                    Some(candidates[idx].item.clone())
                } else {
                    self.mid_late_prod_ranker_stats
                        .set((decisions + 1, overrides));
                    None
                }
            } else {
                None
            };

            if let Some(ref override_item) = chosen_override {
                let _ = g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: override_item.clone(),
                    },
                );
            }
            self.early_prod_turn_decisions
                .borrow_mut()
                .insert((g.turn, cid), chosen_override);
        }
    }

    /// Re-assert any active `forced_early_prod` pin or same-turn
    /// `EarlyProdRanker` override after late turn-closing writers (such as
    /// `claim_opening_archer`). Exact no-op when no override was made.
    pub(super) fn reassert_early_prod_override(&mut self, g: &mut Game, pid: usize) {
        if let Some((forced_cid, start_turn, forced_item)) = self.forced_early_prod.clone() {
            if g.turn >= start_turn
                && g.cities
                    .get(&forced_cid)
                    .is_some_and(|c| c.owner == pid && c.queue.first() != Some(&forced_item))
                && g.can_produce(pid, forced_cid, &forced_item)
            {
                let _ = g.apply(
                    pid,
                    &Action::Produce {
                        city: forced_cid,
                        item: forced_item,
                    },
                );
            }
            return;
        }
        let active_for_turn = if g.turn >= MID_LATE_PROD_MIN_TURN {
            self.mid_late_prod_ranker.is_some()
        } else {
            self.early_prod_ranker.is_some() && g.turn > 0
        };
        if !active_for_turn {
            return;
        }
        let overrides: Vec<(u32, Item)> = self
            .early_prod_turn_decisions
            .borrow()
            .iter()
            .filter_map(|(&(t, cid), opt)| {
                (t == g.turn)
                    .then(|| opt.as_ref().map(|item| (cid, item.clone())))
                    .flatten()
            })
            .collect();
        for (cid, item) in overrides {
            if g.cities
                .get(&cid)
                .is_some_and(|c| c.owner == pid && c.queue.first() != Some(&item))
                && g.can_produce(pid, cid, &item)
            {
                let _ = g.apply(pid, &Action::Produce { city: cid, item });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::ai::decision_ranker::{
        EarlyProdRanker, MidLateProdRanker, EARLY_PROD_FEATURE_COUNT, EARLY_PROD_FEATURE_NAMES,
        EARLY_PROD_RANKER_SCHEMA, MID_LATE_PROD_FEATURE_COUNT, MID_LATE_PROD_FEATURE_NAMES,
        MID_LATE_PROD_RANKER_SCHEMA,
    };
    use crate::ai::Ai;
    use crate::name;

    fn early_prod_ranker(bucket_idx: usize, weight: f64, min_margin: f64) -> EarlyProdRanker {
        let mut weights = vec![0.0; EARLY_PROD_FEATURE_COUNT];
        weights[bucket_idx] = weight;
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

    /// Turns in `1..=60` on which a ranker that always wants another item gets
    /// its way in a capital that is idle every turn.
    fn override_turns(horizon_turns: u32) -> Vec<u32> {
        let mut start = Game::new(2, 32, 20, 105, 80, 2);
        start.current = 0;
        let settler = start
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| start.units[uid].kind.as_str() == "settler")
            .expect("starting settler");
        start
            .apply(0, &Action::FoundCity { unit: settler })
            .expect("found capital");
        let cid = start.player_city_ids(0)[0];
        start.cities.get_mut(&cid).unwrap().queue.clear();

        // The scripted choice scores below every other candidate.
        let ranker = Arc::new(EarlyProdRanker {
            horizon_turns,
            ..early_prod_ranker(0, -6.0, 0.01)
        });
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge();
        ai.set_early_prod_ranker(Some(ranker));
        let mut turns = Vec::new();
        for turn in 1..=EARLY_PROD_MAX_TURN {
            // The same idle capital every turn, so only the ranker's own memory differs.
            let mut g = start.clone();
            g.turn = turn;
            let before = ai.early_prod_ranker_stats().1;
            ai.take_turn(&mut g, 0);
            if ai.early_prod_ranker_stats().1 > before {
                turns.push(turn);
            }
        }
        turns
    }

    #[test]
    fn an_override_is_followed_by_the_scripted_play_its_payoff_assumed() {
        let free = override_turns(0);
        assert!(free.len() > 30, "no limit without a horizon: {free:?}");
        let held = override_turns(20);
        assert_eq!(held.first(), free.first(), "the first override is not held");
        assert!(held.len() > 1, "the ranker acts again after the horizon");
        assert!(
            held.windows(2).all(|pair| pair[1] - pair[0] >= 20),
            "{held:?}"
        );
    }

    #[test]
    fn abstaining_early_prod_ranker_matches_stock_and_confident_ranker_overrides() {
        let mut base_game = Game::new(2, 32, 20, 105, 80, 2);
        base_game.current = 0;
        let settler = base_game
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| base_game.units[uid].kind.as_str() == "settler")
            .expect("starting settler");
        base_game
            .apply(0, &Action::FoundCity { unit: settler })
            .expect("found capital");
        let cid = base_game.player_city_ids(0)[0];
        base_game.cities.get_mut(&cid).unwrap().queue.clear();
        base_game.turn = 12;
        base_game.current = 0;

        let mut abstain_game = base_game.clone();
        let mut override_game = base_game.clone();

        let mut base_ai = AdvancedAi::new();
        base_ai.enable_live_bridge();
        let mut abstain_ai = base_ai.clone();
        abstain_ai.set_early_prod_ranker(Some(Arc::new(early_prod_ranker(0, 0.0, 0.90))));

        // Strongly prefer Civilian (Scout/Builder, index 7) if stock chose
        // Military, or Military (index 3) otherwise — both are legal from turn 1
        // for every civilization (including Rome, which starts with a free Monument).
        let view = base_game.player_decision_view(0);
        let (scripted, pool) = base_ai
            .probe_early_prod_decision(&view, 0, cid, EARLY_PROD_DEFAULT_POOL_CAP)
            .expect("probed candidates");
        assert!(pool.len() >= 2);
        let target_bucket_idx =
            if classify_early_prod_bucket(&view, &scripted) == EarlyProdBucket::Civilian {
                3 // bucket_military
            } else {
                7 // bucket_civilian
            };
        let mut override_ai = base_ai.clone();
        override_ai.set_early_prod_ranker(Some(Arc::new(early_prod_ranker(
            target_bucket_idx,
            6.0,
            0.20,
        ))));

        base_ai.take_turn(&mut base_game, 0);
        abstain_ai.take_turn(&mut abstain_game, 0);
        override_ai.take_turn(&mut override_game, 0);

        assert_eq!(
            base_game.cities[&cid].queue, abstain_game.cities[&cid].queue,
            "abstaining early-prod ranker must match stock production queue bit-identically"
        );
        let (a_dec, a_ovr) = abstain_ai.early_prod_ranker_stats();
        assert_eq!((a_dec, a_ovr), (1, 0));

        assert_ne!(
            base_game.cities[&cid].queue.first(),
            override_game.cities[&cid].queue.first(),
            "confident early-prod ranker must override stock queue"
        );
        let (o_dec, o_ovr) = override_ai.early_prod_ranker_stats();
        assert_eq!((o_dec, o_ovr), (1, 1));
    }

    #[test]
    fn forced_early_prod_pins_chosen_item_on_target_turn() {
        let mut g = Game::new(2, 32, 20, 108, 80, 2);
        g.current = 0;
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind.as_str() == "settler")
            .expect("starting settler");
        g.apply(0, &Action::FoundCity { unit: settler })
            .expect("found capital");
        let cid = g.player_city_ids(0)[0];
        g.cities.get_mut(&cid).unwrap().queue.clear();
        g.turn = 8;
        g.current = 0;

        let forced_item = Item::Unit {
            unit: name!("builder"),
        };
        assert!(g.can_produce(0, cid, &forced_item));

        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge();
        ai.set_forced_early_prod(Some((cid, 8, forced_item.clone())));
        ai.take_turn(&mut g, 0);

        assert_eq!(g.cities[&cid].queue.first(), Some(&forced_item));
    }

    fn mid_late_prod_ranker(bucket_idx: usize, weight: f64, min_margin: f64) -> MidLateProdRanker {
        let mut weights = vec![0.0; MID_LATE_PROD_FEATURE_COUNT];
        weights[bucket_idx] = weight;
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
    fn abstaining_mid_late_prod_ranker_matches_stock_and_confident_ranker_overrides() {
        let mut base_game = Game::new(2, 32, 20, 109, 200, 2);
        base_game.current = 0;
        let settler = base_game
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| base_game.units[uid].kind.as_str() == "settler")
            .expect("starting settler");
        base_game
            .apply(0, &Action::FoundCity { unit: settler })
            .expect("found capital");
        let cid = base_game.player_city_ids(0)[0];
        base_game.cities.get_mut(&cid).unwrap().queue.clear();
        base_game.turn = 85;
        base_game.current = 0;

        let mut abstain_game = base_game.clone();
        let mut override_game = base_game.clone();

        let mut base_ai = AdvancedAi::new();
        base_ai.enable_live_bridge();
        let mut abstain_ai = base_ai.clone();
        abstain_ai.set_mid_late_prod_ranker(Some(Arc::new(mid_late_prod_ranker(0, 0.0, 0.90))));

        let view = base_game.player_decision_view(0);
        let (scripted, pool) = base_ai
            .probe_mid_late_prod_decision(&view, 0, cid, MID_LATE_PROD_DEFAULT_POOL_CAP)
            .expect("probed mid-late candidates");
        assert!(pool.len() >= 2);
        let target_bucket_idx =
            if classify_mid_late_prod_bucket(&view, &scripted) == MidLateProdBucket::Civilian {
                5 // bucket_military
            } else {
                6 // bucket_civilian
            };
        let mut override_ai = base_ai.clone();
        override_ai.set_mid_late_prod_ranker(Some(Arc::new(mid_late_prod_ranker(
            target_bucket_idx,
            6.0,
            0.20,
        ))));

        base_ai.take_turn(&mut base_game, 0);
        abstain_ai.take_turn(&mut abstain_game, 0);
        override_ai.take_turn(&mut override_game, 0);

        assert_eq!(
            base_game.cities[&cid].queue, abstain_game.cities[&cid].queue,
            "abstaining mid-late-prod ranker must match stock production queue bit-identically"
        );
        assert_eq!(abstain_ai.mid_late_prod_ranker_stats(), (1, 0));

        assert_ne!(
            base_game.cities[&cid].queue.first(),
            override_game.cities[&cid].queue.first(),
            "confident mid-late-prod ranker must override stock queue"
        );
        assert_eq!(override_ai.mid_late_prod_ranker_stats(), (1, 1));
    }
}
