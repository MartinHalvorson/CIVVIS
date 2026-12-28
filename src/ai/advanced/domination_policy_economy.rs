//! Policy-card choices that protect a Domination economy: the income card
//! funding the army through a cash crisis, and productive fallbacks for a
//! multiplier with no current yield, plus the adjacency card paying for a
//! peaceful industrial buildup.

use super::*;
use crate::shared_sort::SharedSort;

impl AdvancedAi {
    /// The active Industrial Zone adjacency card for this ruleset (`master_artisans`
    /// once BBG Civil Engineering replaces `craftsmen`, otherwise `craftsmen`).
    pub(super) fn domination_iz_adjacency_card(&self, g: &Game, pid: usize) -> &'static str {
        let master = crate::name!("master_artisans");
        if g.players[pid].policies.contains(&master)
            || self.turn_start_policies.contains(&master)
            || g.policy_available(pid, master)
        {
            "master_artisans"
        } else {
            "craftsmen"
        }
    }

    /// When a Domination seat is still building its industry at peace,
    /// don't trade real production for routine Logistics. On the native
    /// Scythia t106 board the deck dropped Craftsmen for Logistics before
    /// the first Swedish invasion at t164. An upgrade or defense card
    /// remains free to take the seat when it has an immediate job.
    pub(super) fn domination_craftsmen_production(
        &self,
        g: &Game,
        pid: usize,
        city_ids: &[u32],
        at_major_war: bool,
    ) -> Option<f64> {
        let card = Name::new(self.domination_iz_adjacency_card(g, pid));
        let held = g.players[pid].policies.contains(&card);
        if at_major_war
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || self
                .plan
                .as_ref()
                .is_some_and(|plan| plan.threatened_city.is_some())
            || !(held || self.turn_start_policies.contains(&card))
            || (!held && !g.available_policies(pid).contains(&card))
        {
            return None;
        }
        let zone = crate::name!("industrial_zone");
        let producers: Vec<_> = city_ids
            .iter()
            .copied()
            .filter(|cid| g.city_has_district_family(&g.cities[cid], zone))
            .collect();
        if producers.is_empty() {
            return None;
        }
        // Compare the same completed zones with and without the card.
        // An empty, unbuilt, or pillaged zone cannot reserve a policy slot.
        let production = |board: &Game| {
            let _memo = board.query_memo();
            producers
                .iter()
                .map(|cid| board.city_yields_model(*cid).production)
                .sum::<f64>()
        };
        let baseline = production(g);
        let mut probe = g.clone();
        let marginal = if held {
            probe.players[pid].policies.remove(&card);
            baseline - production(&probe)
        } else {
            probe.players[pid].policies.insert(card);
            production(&probe) - baseline
        };
        (marginal >= 3.0).then_some(marginal)
    }

    /// Keep the income card that is funding a Domination army through a cash
    /// crisis.  The live t208 policy request replaced Economic Union while
    /// the treasury held 112 Gold at +28/turn; the next board read -32/turn,
    /// and the ensuing bankruptcy cost soldiers faster than production replaced
    /// them.  Price the card on this board before protecting it: an empty
    /// Commercial Hub/Harbor network must not lock up an economic slot.
    pub(super) fn domination_wartime_gold_card_pays(
        &self,
        g: &Game,
        pid: usize,
        at_major_war: bool,
        staged_conquest: bool,
        reserve: f64,
    ) -> Option<f64> {
        let cities = g.player_city_ids(pid);
        let player = &g.players[pid];
        if self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || !(at_major_war || staged_conquest)
            || player.gold >= reserve
            || player.gold_per_turn >= 5.0 * cities.len().max(1) as f64
        {
            return None;
        }
        let card = crate::name!("economic_union");
        let held = g.players[pid].policies.contains(&card);
        if !held && !g.available_policies(pid).contains(&card) {
            return None;
        }
        let total_gold = |board: &Game| {
            let _memo = board.query_memo();
            let mut gold = board.player_yield_extras(pid).gold;
            for city in &cities {
                gold += board.city_yields(*city).gold;
            }
            gold
        };
        let baseline = total_gold(g);
        let mut probe = g.clone();
        let marginal = if held {
            probe.players[pid].policies.remove(&card);
            baseline - total_gold(&probe)
        } else {
            probe.players[pid].policies.insert(card);
            total_gold(&probe) - baseline
        };
        (marginal >= 5.0).then_some(marginal)
    }

    pub(super) fn domination_multiplier_reclaims_fallback(
        &self,
        g: &Game,
        card: &str,
        current: &str,
        unproductive: &BTreeSet<String>,
    ) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && matches!(
                card,
                "rationalism"
                    | "grand_opera"
                    | "five_year_plan"
                    | "aesthetics"
                    | "empirical_method"
                    | "natural_philosophy"
            )
            && !unproductive.contains(card)
            && matches!(
                current,
                "urban_planning"
                    | "caravansaries"
                    | "town_charters"
                    | "scripture"
                    | "economic_union"
            )
            && g.rules.policies[card].slot == g.rules.policies[current].slot
    }

    /// Preserve the strategic deck's useful multipliers. A multiplier with no
    /// current yield must not occupy the slot of an available productive card.
    pub(super) fn domination_productive_policy_fallbacks(
        &self,
        g: &Game,
        pid: usize,
        desired: &mut Vec<&'static str>,
    ) -> BTreeSet<String> {
        if self.active_victory_target(g) != Some(VictoryTarget::Domination) {
            return BTreeSet::new();
        }
        const MULTIPLIERS: [&str; 6] = [
            "rationalism",
            "grand_opera",
            "five_year_plan",
            "aesthetics",
            "empirical_method",
            "natural_philosophy",
        ];
        let available: BTreeSet<Name> = g.available_policies(pid).into_iter().collect();
        let relevant: Vec<&str> = MULTIPLIERS
            .into_iter()
            .filter(|card| {
                desired.contains(card)
                    && (available.contains(&Name::new(card))
                        || g.players[pid].policies.contains(&Name::new(card)))
            })
            .collect();
        if relevant.is_empty() {
            return BTreeSet::new();
        }
        // Clone once. QueryCache::clone starts empty (including kept own yields),
        // so tracing policy reads records every effect read and toggled policies
        // cannot inherit cached city yields. No action or policy change reaches g.
        let mut probe = g.clone();
        let cities = probe.player_city_ids(pid);
        // One read-only sweep of the empire. The memo shares each city's
        // luxury and ownership derivations across the sweep and is dropped
        // before the next card is toggled.
        let total = |board: &Game| {
            let _memo = board.query_memo();
            let mut yields = board.player_yield_extras(pid);
            for city in &cities {
                yields.add(board.city_yields(*city));
            }
            yields
        };
        // Every card is priced against the slate as it stands: a held card
        // against the slate without it, any other card against the slate
        // with it. Trace policy reads on the fresh probe so cards whose effects
        // are never read skip toggling and re-sweeping the empire.
        let (current, reads) = {
            let trace = probe.trace_policy_reads(pid);
            let yields = total(&probe);
            (yields, trace.finish())
        };
        let mut value = |card: &str| {
            let name = Name::new(card);
            if reads.card_is_inert(&probe.rules, name) {
                return 0.0;
            }
            let (without, with) = if probe.players[pid].policies.remove(&name) {
                let without = total(&probe);
                probe.players[pid].policies.insert(name);
                (without, current)
            } else {
                probe.players[pid].policies.insert(name);
                let with = total(&probe);
                probe.players[pid].policies.remove(&name);
                (current, with)
            };
            self.yield_value(
                Yields {
                    food: with.food - without.food,
                    production: with.production - without.production,
                    gold: with.gold - without.gold,
                    science: with.science - without.science,
                    culture: with.culture - without.culture,
                    faith: with.faith - without.faith,
                },
                GrandStrategy::Conquest,
            )
        };
        let unproductive: BTreeSet<String> = relevant
            .into_iter()
            .filter(|card| value(card) <= f64::EPSILON)
            .map(str::to_owned)
            .collect();
        if unproductive.is_empty() {
            return unproductive;
        }
        desired.retain(|card| !unproductive.contains(*card));
        // Only ordinary yield cards: no construction-window, military,
        // diplomatic, loyalty, or tourism-defense priority is replaced here.
        let mut fallbacks: Vec<(&'static str, f64)> = [
            "urban_planning",
            "caravansaries",
            "town_charters",
            "scripture",
            "economic_union",
        ]
        .into_iter()
        .filter(|card| {
            available.contains(&Name::new(card))
                || g.players[pid].policies.contains(&Name::new(card))
        })
        .map(|card| (card, value(card)))
        .filter(|(_, value)| *value > f64::EPSILON)
        .collect();
        fallbacks.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        for (card, _) in fallbacks {
            if !desired.contains(&card) {
                desired.push(card);
            }
        }
        unproductive
    }
}

#[cfg(test)]
mod tests;
