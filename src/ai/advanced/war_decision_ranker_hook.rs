//! Runtime and counterfactual hook for [`WarDecisionRanker`] in `AdvancedAi`.
//!
//! Keeps all war-go/no-go decision evaluation and counterfactual intervention
//! logic decoupled from `src/ai/advanced/diplomacy.rs`. When neither
//! `war_decision_ranker` nor `forced_war_decision` is attached (the production
//! default), `AdvancedAi::take_turn_inner` calls `advanced_diplomacy` directly
//! with zero extra work.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::ai::decision_ranker::{
    extract_continue_war_features, extract_make_peace_features_with_visibility,
    extract_war_peace_features, extract_war_target_features_with_visibility, PeaceTimingFeatures,
    WarDecisionFeatures, WarDecisionOverride,
};
use crate::ai::VictoryTarget;
use crate::game::{Action, ActionFamilies, Game};

use super::{AdvancedAi, StrategicPlan};

fn casus_belli_grievance_cost(casus_belli: &str) -> u32 {
    match casus_belli {
        "reconquest_war" | "protectorate_war" | "liberation_war" => 0,
        "golden_age_war" => 25,
        "holy_war" | "colonial_war" | "retribution_war" | "ideological_war" => 50,
        "territorial_war" => 75,
        _ => 100,
    }
}

/// Return sorted `(target_pid, has_casus_belli)` for every alive, met major
/// rival that `pid` can legally declare war on right now.
pub(crate) fn legal_major_war_targets(g: &Game, pid: usize) -> Vec<(usize, bool)> {
    let legal = g.legal_actions_within(pid, ActionFamilies::DIPLOMACY);
    let mut targets: BTreeSet<usize> = BTreeSet::new();
    let mut with_cb: BTreeSet<usize> = BTreeSet::new();
    for action in &legal {
        match action {
            Action::DeclareWar { player } => {
                if let Some(other) = g.players.get(*player) {
                    if other.id != pid
                        && other.alive
                        && other.is_major()
                        && g.has_met(pid, other.id)
                        && !g.is_at_war(pid, other.id)
                    {
                        targets.insert(other.id);
                    }
                }
            }
            Action::DeclareWarWithCasusBelli { player, .. } => {
                if let Some(other) = g.players.get(*player) {
                    if other.id != pid
                        && other.alive
                        && other.is_major()
                        && g.has_met(pid, other.id)
                        && !g.is_at_war(pid, other.id)
                    {
                        targets.insert(other.id);
                        with_cb.insert(other.id);
                    }
                }
            }
            _ => {}
        }
    }
    targets
        .into_iter()
        .map(|tid| (tid, with_cb.contains(&tid)))
        .collect()
}

/// Choose the lowest-grievance legal declaration action on `target` (`Casus
/// Belli` preferred over `Surprise War`).
fn best_legal_war_action(g: &Game, pid: usize, target: usize) -> Option<Action> {
    let legal = g.legal_actions_within(pid, ActionFamilies::DIPLOMACY);
    let casus = legal
        .iter()
        .filter_map(|action| match action {
            Action::DeclareWarWithCasusBelli {
                player,
                casus_belli,
            } if *player == target => {
                Some((casus_belli_grievance_cost(casus_belli), casus_belli, action))
            }
            _ => None,
        })
        .min_by_key(|(cost, name, _)| (*cost, *name))
        .map(|(_, _, action)| action.clone());
    if casus.is_some() {
        return casus;
    }
    legal
        .into_iter()
        .find(|action| matches!(action, Action::DeclareWar { player } if *player == target))
}

fn active_major_wars(g: &Game, pid: usize) -> BTreeSet<usize> {
    g.players
        .iter()
        .filter(|p| p.id != pid && p.alive && p.is_major() && g.is_at_war(pid, p.id))
        .map(|p| p.id)
        .collect()
}

/// Return sorted `(rival_pid, incoming_deal_id, incoming_net_gold)` for every
/// active major war of `pid` that can legally be settled on this turn.
pub(crate) fn legal_major_peace_partners(g: &Game, pid: usize) -> Vec<(usize, Option<u32>, f64)> {
    let legal = g.legal_actions_within(pid, ActionFamilies::DIPLOMACY);
    let mut proposable: BTreeSet<usize> = BTreeSet::new();
    for action in &legal {
        if let Action::ProposeDeal {
            player,
            peace: true,
            ..
        } = action
        {
            if g.players
                .get(*player)
                .is_some_and(|p| p.id != pid && p.alive && p.is_major())
                && g.has_met(pid, *player)
                && g.is_at_war(pid, *player)
            {
                proposable.insert(*player);
            }
        }
    }
    let mut out = Vec::new();
    for p in &g.players {
        if p.id == pid
            || !p.alive
            || !p.is_major()
            || !g.has_met(pid, p.id)
            || !g.is_at_war(pid, p.id)
        {
            continue;
        }
        if g.fight_to_the_last(pid, p.id) {
            continue;
        }
        let incoming = g
            .pending_deals
            .iter()
            .find(|d| d.from == p.id && d.to == pid && d.peace);
        if let Some(deal) = incoming {
            let net_gold =
                (deal.give_gold - deal.request_gold) + 30.0 * (deal.give_gpt - deal.request_gpt);
            out.push((p.id, Some(deal.id), net_gold));
        } else if proposable.contains(&p.id) {
            out.push((p.id, None, 0.0));
        }
    }
    out
}

impl AdvancedAi {
    /// Legal met major rivals that `pid` can declare war on right now, as
    /// `(target_pid, has_casus_belli)`.
    pub fn legal_major_war_targets(g: &Game, pid: usize) -> Vec<(usize, bool)> {
        legal_major_war_targets(g, pid)
    }

    /// Legal active-war major rivals whose war with `pid` can be settled this
    /// turn, as `(rival_pid, incoming_deal_id, incoming_net_gold)`.
    pub fn legal_major_peace_partners(g: &Game, pid: usize) -> Vec<(usize, Option<u32>, f64)> {
        legal_major_peace_partners(g, pid)
    }

    /// Probe which active-war major rivals the scripted `advanced_diplomacy`
    /// settles or sends a peace offer to on this turn without mutating `self` or `g`.
    pub fn probe_scripted_peace_partners(&self, g: &Game, pid: usize) -> BTreeSet<usize> {
        let before = active_major_wars(g, pid);
        if before.is_empty() {
            return BTreeSet::new();
        }
        let mut probe_ai = self.clone();
        probe_ai.war_decision_ranker = None;
        probe_ai.forced_war_decision = None;
        let mut probe_g = g.clone();
        let plan = probe_ai.assess(&probe_g, pid);
        probe_ai.advanced_diplomacy(&mut probe_g, pid, &plan);
        before
            .into_iter()
            .filter(|&rival| {
                !probe_g.is_at_war(pid, rival)
                    || probe_ai.peace_offers.contains(&rival)
                    || probe_g
                        .pending_deals
                        .iter()
                        .any(|d| d.from == pid && d.to == rival && d.peace)
            })
            .collect()
    }

    /// Probe which major rival (if any) the shipped scripted `advanced_diplomacy`
    /// would declare war on during this turn on `g` without mutating `self` or `g`.
    pub fn probe_scripted_war_declaration(&self, g: &Game, pid: usize) -> Option<usize> {
        let mut probe_ai = self.clone();
        probe_ai.war_decision_ranker = None;
        probe_ai.forced_war_decision = None;
        let mut probe_g = g.clone();
        let plan = probe_ai.assess(&probe_g, pid);
        let before = active_major_wars(&probe_g, pid);
        probe_ai.advanced_diplomacy(&mut probe_g, pid, &plan);
        let after = active_major_wars(&probe_g, pid);
        after.difference(&before).copied().next()
    }

    fn run_diplomacy_blocking(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        blocked_targets: &[usize],
    ) {
        let turn = g.turn;
        let mut inserted: Vec<(usize, usize, u32)> = Vec::new();
        if !blocked_targets.is_empty() {
            let blocks = Arc::make_mut(&mut g.host_war_blocks);
            for &target in blocked_targets {
                let key = (pid, target, turn);
                if blocks.insert(key) {
                    inserted.push(key);
                }
            }
        }
        self.advanced_diplomacy(g, pid, plan);
        if !inserted.is_empty() {
            let blocks = Arc::make_mut(&mut g.host_war_blocks);
            for key in inserted {
                blocks.remove(&key);
            }
        }
    }

    fn apply_war_decision_override(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        legal_targets: &[(usize, bool)],
        choice: WarDecisionOverride,
    ) {
        match choice {
            WarDecisionOverride::StayAtPeace => {
                let all_targets: Vec<usize> = legal_targets.iter().map(|&(t, _)| t).collect();
                self.run_diplomacy_blocking(g, pid, plan, &all_targets);
            }
            WarDecisionOverride::Declare(target) => {
                let others: Vec<usize> = legal_targets
                    .iter()
                    .map(|&(t, _)| t)
                    .filter(|&t| t != target)
                    .collect();
                self.run_diplomacy_blocking(g, pid, plan, &others);
                if !g.is_at_war(pid, target) {
                    if let Some(action) = best_legal_war_action(g, pid, target) {
                        self.base.war_eve_liquidation(g, pid, &action);
                        if g.apply(pid, &action).is_ok() {
                            self.air_surge_join_declared_war(g, pid, target);
                        }
                    }
                }
            }
            WarDecisionOverride::ContinueWar(rival) => {
                let incoming_ids: Vec<u32> = g
                    .pending_deals
                    .iter()
                    .filter(|d| d.from == rival && d.to == pid && d.peace)
                    .map(|d| d.id)
                    .collect();
                for deal_id in incoming_ids {
                    let _ = g.apply(pid, &Action::RejectDeal { deal: deal_id });
                }
                self.advanced_diplomacy(g, pid, plan);
                self.peace_offers.remove(&rival);
                self.peace_asks_city.remove(&rival);
                g.pending_deals
                    .retain(|d| !(d.from == pid && d.to == rival && d.peace));
            }
            WarDecisionOverride::MakePeace(rival) => {
                let incoming_id = g
                    .pending_deals
                    .iter()
                    .find(|d| d.from == rival && d.to == pid && d.peace)
                    .map(|d| d.id);
                if let Some(deal_id) = incoming_id {
                    let _ = g.apply(pid, &Action::AcceptDeal { deal: deal_id });
                }
                self.advanced_diplomacy(g, pid, plan);
                if g.is_at_war(pid, rival)
                    && !g
                        .pending_deals
                        .iter()
                        .any(|d| d.from == pid && d.to == rival && d.peace)
                {
                    self.peace_offers.insert(rival);
                    let (request_gold, request_gpt) =
                        self.peace_reparations_ask(g, pid, rival, false, false);
                    let (give_gold, give_gpt) = self.peace_tribute_offer(g, pid, rival);
                    let offer = Action::ProposeDeal {
                        player: rival,
                        give_gold,
                        give_gpt,
                        request_gold,
                        request_gpt,
                        open_borders: false,
                        friendship: false,
                        peace: true,
                        alliance: None,
                    };
                    if g.apply(pid, &offer).is_err() {
                        let white = Action::ProposeDeal {
                            player: rival,
                            give_gold: 0.0,
                            give_gpt: 0.0,
                            request_gold: 0.0,
                            request_gpt: 0.0,
                            open_borders: false,
                            friendship: false,
                            peace: true,
                            alliance: None,
                        };
                        let _ = g.apply(pid, &white);
                    }
                }
            }
        }
    }

    /// Diplomacy wrapper invoked ONLY when `war_decision_ranker` or
    /// `forced_war_decision` is attached. Production play never enters this path.
    pub(super) fn advanced_diplomacy_with_war_ranker(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        // 1. Counterfactual single-turn intervention (used by `decision_corpus collect`).
        if let Some((forced_turn, choice)) = self.forced_war_decision {
            if g.turn == forced_turn {
                let legal_targets = legal_major_war_targets(g, pid);
                self.apply_war_decision_override(g, pid, plan, &legal_targets, choice);
                return;
            }
            if g.turn > forced_turn {
                self.forced_war_decision = None;
            }
        }

        // 2. Runtime listwise WarDecisionRanker / PeaceTimingRanker evaluation.
        let Some(ranker) = self.war_decision_ranker.clone() else {
            self.advanced_diplomacy(g, pid, plan);
            return;
        };
        let legal_targets = if ranker.peace_only {
            Vec::new()
        } else {
            legal_major_war_targets(g, pid)
        };
        let peace_partners = if ranker.peace_timing.is_some() {
            legal_major_peace_partners(g, pid)
        } else {
            Vec::new()
        };
        if legal_targets.is_empty() && peace_partners.is_empty() {
            self.advanced_diplomacy(g, pid, plan);
            return;
        }

        // Preserve consistent per-turn choice across multi-frame observed-player passes.
        if let Some((decided_turn, cached_override)) = self.war_ranker_turn_decision.get() {
            if decided_turn == g.turn {
                match cached_override {
                    Some(choice) => {
                        self.apply_war_decision_override(g, pid, plan, &legal_targets, choice);
                    }
                    None => self.advanced_diplomacy(g, pid, plan),
                }
                return;
            }
        }

        let vis = g.player_visibility(pid);
        let is_dom = self.victory_target == Some(VictoryTarget::Domination);
        let is_peaceful = matches!(
            self.victory_target,
            Some(
                VictoryTarget::Science
                    | VictoryTarget::Culture
                    | VictoryTarget::Religion
                    | VictoryTarget::Diplomacy
            )
        );

        let mut chosen_override: Option<WarDecisionOverride> = None;

        // 2a. Active-war peace-timing check runs first when an active war is settleable.
        if let (Some(ref peace_ranker), Some(&(rival, incoming_id, incoming_net_gold))) =
            (&ranker.peace_timing, peace_partners.first())
        {
            let scripted_peaces = self.probe_scripted_peace_partners(g, pid);
            let scripted_makes_peace = scripted_peaces.contains(&rival);
            let (actions, feats): ([WarDecisionOverride; 2], [PeaceTimingFeatures; 2]) =
                if scripted_makes_peace {
                    (
                        [
                            WarDecisionOverride::MakePeace(rival),
                            WarDecisionOverride::ContinueWar(rival),
                        ],
                        [
                            extract_make_peace_features_with_visibility(
                                g,
                                pid,
                                rival,
                                true,
                                is_peaceful,
                                is_dom,
                                incoming_id.is_some(),
                                incoming_net_gold,
                                |p| vis.contains(&p),
                            ),
                            extract_continue_war_features(false),
                        ],
                    )
                } else {
                    (
                        [
                            WarDecisionOverride::ContinueWar(rival),
                            WarDecisionOverride::MakePeace(rival),
                        ],
                        [
                            extract_continue_war_features(true),
                            extract_make_peace_features_with_visibility(
                                g,
                                pid,
                                rival,
                                false,
                                is_peaceful,
                                is_dom,
                                incoming_id.is_some(),
                                incoming_net_gold,
                                |p| vis.contains(&p),
                            ),
                        ],
                    )
                };
            let (decisions, overrides) = self.war_decision_ranker_stats.get();
            if let Some(decision) = peace_ranker.rank_candidates(&feats, 0) {
                if let Some(override_idx) = decision.override_index {
                    self.war_decision_ranker_stats
                        .set((decisions + 1, overrides + 1));
                    chosen_override = Some(actions[override_idx]);
                } else {
                    self.war_decision_ranker_stats
                        .set((decisions + 1, overrides));
                }
            }
        }

        // 2b. War go/no-go & target choice when not peace_only and no peace-timing override fired.
        if chosen_override.is_none() && !ranker.peace_only && !legal_targets.is_empty() {
            let scripted_target = {
                let mut probe_ai = self.clone();
                probe_ai.war_decision_ranker = None;
                probe_ai.forced_war_decision = None;
                let mut probe_g = g.clone();
                let before = active_major_wars(&probe_g, pid);
                probe_ai.advanced_diplomacy(&mut probe_g, pid, plan);
                let after = active_major_wars(&probe_g, pid);
                after.difference(&before).copied().next()
            };

            let mut actions: Vec<WarDecisionOverride> = Vec::with_capacity(legal_targets.len() + 1);
            let mut feats: Vec<WarDecisionFeatures> = Vec::with_capacity(legal_targets.len() + 1);

            if let Some(scripted_tid) = scripted_target {
                if let Some(&(_, has_cb)) = legal_targets.iter().find(|&&(t, _)| t == scripted_tid)
                {
                    actions.push(WarDecisionOverride::Declare(scripted_tid));
                    feats.push(extract_war_target_features_with_visibility(
                        g,
                        pid,
                        scripted_tid,
                        true,
                        is_dom,
                        has_cb,
                        |p| vis.contains(&p),
                    ));
                    actions.push(WarDecisionOverride::StayAtPeace);
                    feats.push(extract_war_peace_features(false));
                } else {
                    actions.push(WarDecisionOverride::StayAtPeace);
                    feats.push(extract_war_peace_features(true));
                }
            } else {
                actions.push(WarDecisionOverride::StayAtPeace);
                feats.push(extract_war_peace_features(true));
            }

            for &(tid, has_cb) in &legal_targets {
                if Some(tid) == scripted_target {
                    continue;
                }
                actions.push(WarDecisionOverride::Declare(tid));
                feats.push(extract_war_target_features_with_visibility(
                    g,
                    pid,
                    tid,
                    false,
                    is_dom,
                    has_cb,
                    |p| vis.contains(&p),
                ));
            }

            if feats.len() >= 2 {
                let (decisions, overrides) = self.war_decision_ranker_stats.get();
                if let Some(decision) = ranker.rank_candidates(&feats, 0) {
                    if let Some(override_idx) = decision.override_index {
                        self.war_decision_ranker_stats
                            .set((decisions + 1, overrides + 1));
                        chosen_override = Some(actions[override_idx]);
                    } else {
                        self.war_decision_ranker_stats
                            .set((decisions + 1, overrides));
                    }
                }
            }
        }

        self.war_ranker_turn_decision
            .set(Some((g.turn, chosen_override)));
        match chosen_override {
            Some(choice) => self.apply_war_decision_override(g, pid, plan, &legal_targets, choice),
            None => self.advanced_diplomacy(g, pid, plan),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::decision_ranker::{
        WarDecisionRanker, WAR_DECISION_RANKER_SCHEMA, WAR_FEATURE_COUNT, WAR_FEATURE_NAMES,
    };
    use crate::ai::Ai;

    fn war_ranker(w0: f64, min_margin: f64) -> WarDecisionRanker {
        let mut weights = vec![0.0; WAR_FEATURE_COUNT];
        weights[0] = w0;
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
    fn abstaining_war_ranker_matches_stock_and_confident_ranker_overrides() {
        let mut base_game = Game::new(2, 32, 20, 101, 100, 2);
        for pid in [0usize, 1] {
            base_game.current = pid;
            let settler = base_game
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| base_game.units[uid].kind.as_str() == "settler")
                .expect("starting settler");
            base_game
                .apply(pid, &Action::FoundCity { unit: settler })
                .expect("found city");
        }
        base_game.turn = 40;
        base_game.current = 0;
        base_game.players[0].met.insert(1);
        base_game.players[1].met.insert(0);

        let mut abstain_game = base_game.clone();
        let mut aggressive_game = base_game.clone();

        let mut base_ai = AdvancedAi::new();
        base_ai.enable_live_bridge();
        let mut abstain_ai = base_ai.clone();
        abstain_ai.set_war_decision_ranker(Some(Arc::new(war_ranker(0.0, 0.90))));
        let mut aggressive_ai = base_ai.clone();
        aggressive_ai.set_war_decision_ranker(Some(Arc::new(war_ranker(4.0, 0.20))));

        base_ai.take_turn(&mut base_game, 0);
        abstain_ai.take_turn(&mut abstain_game, 0);
        aggressive_ai.take_turn(&mut aggressive_game, 0);

        assert_eq!(
            base_game.is_at_war(0, 1),
            abstain_game.is_at_war(0, 1),
            "abstaining war ranker must match stock diplomacy"
        );
        let (a_dec, a_ovr) = abstain_ai.war_decision_ranker_stats();
        assert_eq!((a_dec, a_ovr), (1, 0), "evaluated once without overriding");

        assert!(
            aggressive_game.is_at_war(0, 1),
            "high-confidence war ranker should override peace into war"
        );
        let (g_dec, g_ovr) = aggressive_ai.war_decision_ranker_stats();
        assert_eq!((g_dec, g_ovr), (1, 1));
    }

    #[test]
    fn peace_timing_ranker_hook_abstains_or_overrides_active_war_peace() {
        use crate::ai::decision_ranker::{
            PeaceTimingRanker, PEACE_TIMING_FEATURE_COUNT, PEACE_TIMING_FEATURE_NAMES,
            PEACE_TIMING_RANKER_SCHEMA,
        };

        let mut base_game = Game::new(2, 32, 20, 202, 120, 2);
        for pid in [0usize, 1] {
            base_game.current = pid;
            let settler = base_game
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| base_game.units[uid].kind.as_str() == "settler")
                .unwrap();
            base_game
                .apply(pid, &Action::FoundCity { unit: settler })
                .unwrap();
        }
        base_game.turn = 20;
        base_game.current = 0;
        base_game.players[0].met.insert(1);
        base_game.players[1].met.insert(0);
        base_game
            .apply(0, &Action::DeclareWar { player: 1 })
            .unwrap();
        base_game.turn = 45;
        assert!(base_game.peace_available_at(0, 1).is_none());

        let mk_peace_carrier = |w0: f64, min_margin: f64| {
            let mut weights = vec![0.0; PEACE_TIMING_FEATURE_COUNT];
            weights[0] = w0;
            let pr = PeaceTimingRanker {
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
                min_margin,
            };
            Arc::new(WarDecisionRanker::from_peace_timing(pr).unwrap())
        };

        let mut abstain_game = base_game.clone();
        let mut hawk_game = base_game.clone();

        let mut base_ai = AdvancedAi::targeting(VictoryTarget::Science);
        base_ai.enable_live_bridge();
        let mut abstain_ai = base_ai.clone();
        abstain_ai.set_war_decision_ranker(Some(mk_peace_carrier(0.0, 0.90)));
        // Strong negative weight on `is_peace_action` forces `ContinueWar(1)` when
        // scripted Science AI would otherwise offer peace, or strong positive forces `MakePeace(1)`.
        let scripted_offers = base_ai
            .probe_scripted_peace_partners(&base_game, 0)
            .contains(&1);
        let override_w0 = if scripted_offers { -4.0 } else { 4.0 };
        let mut override_ai = base_ai.clone();
        override_ai.set_war_decision_ranker(Some(mk_peace_carrier(override_w0, 0.15)));

        base_ai.take_turn(&mut base_game, 0);
        abstain_ai.take_turn(&mut abstain_game, 0);
        override_ai.take_turn(&mut hawk_game, 0);

        let base_offered = !base_game.is_at_war(0, 1)
            || base_game
                .pending_deals
                .iter()
                .any(|d| d.from == 0 && d.to == 1 && d.peace);
        let abstain_offered = !abstain_game.is_at_war(0, 1)
            || abstain_game
                .pending_deals
                .iter()
                .any(|d| d.from == 0 && d.to == 1 && d.peace);
        let override_offered = !hawk_game.is_at_war(0, 1)
            || hawk_game
                .pending_deals
                .iter()
                .any(|d| d.from == 0 && d.to == 1 && d.peace);

        assert_eq!(base_offered, abstain_offered);
        assert_eq!(abstain_ai.war_decision_ranker_stats(), (1, 0));
        assert_ne!(base_offered, override_offered);
        assert_eq!(override_ai.war_decision_ranker_stats(), (1, 1));
    }
}
