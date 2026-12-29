//! `settler-card-needs-a-settler`: `colonization` and `expropriation` occupy
//! an economic policy slot only while at least one city is actively training a
//! Settler.
//!
//! **Why (live T12 ladder, 227 late games reaching t130+, 2026-12-08..14).**
//! - `policies.rs` computes `expansion_active = settler_queued || city_ids.len()
//!   + settlers < city_goal` and gates it with
//!   `urban_planning_outearns_colonization`. While `urban_planning` is on the
//!   menu, zero queued Settlers yield `planning_gain > 0 = settler_gain`, so
//!   `colonization` stays out. The moment `urban_planning` obsoletes (at The
//!   Enlightenment), `urban_planning_outearns_colonization` returns `false`
//!   unconditionally, and `timed.extend(["expropriation", "colonization"])`
//!   pushes the Settler card to index 0 of `desired` for any empire below
//!   `city_goal` — even when zero Settlers are queued. In addition,
//!   `GrandStrategy::Expansion` lists `"expropriation"` first even in late
//!   counter-leader turns with no Settlers queued.
//! - Across 227 local ladder games reaching t130+, 76 games (33.5%) slotted
//!   `POLICY_EXPROPRIATION` or late `POLICY_COLONIZATION` for 2,647 late-game
//!   turns. In Deity Georgia Science `civvis-t12-20261213T231830Z`,
//!   `POLICY_URBAN_PLANNING` ended at t118, `POLICY_COLONIZATION` immediately
//!   took the slot from t119 to t134, and `POLICY_EXPROPRIATION` then occupied
//!   economic slot #1 for the entire space race (t162–t191) with zero Settlers
//!   queued.
//!
//! **What the gene does.** When `settler-card-needs-a-settler` is on and no
//! city of `pid` currently has a Settler at the head of its queue:
//! 1. `expansion_active` in `policies.rs` does not promote `expropriation` or
//!    `colonization` into `timed`.
//! 2. `defer_idle_settler_cards` removes `expropriation` and `colonization`
//!    from `desired`, marks them in `unproductive_economic_cards` so any
//!    already-slotted Settler card is the first economic card evicted at the
//!    next policy swap, and (when an idle Settler card is currently slotted)
//!    appends one available productive Economic fallback card so the dead slot
//!    is reclaimed immediately even when the lane portfolio has fewer unlocked
//!    Economic cards than Economic slots.
//!
//! Exact no-op while the gene is off or whenever at least one city is actively
//! training a Settler.

use super::*;

/// Productive Economic cards eligible to evict a dead `expropriation` or
/// `colonization` slot when the lane portfolio alone has fewer available
/// Economic cards than the government's Economic slots (e.g., Merchant
/// Republic with `five_year_plan` before Capitalism / Globalization).
const IDLE_SETTLER_ECONOMIC_FALLBACKS: &[&str] = &[
    "five_year_plan",
    "market_economy",
    "ecommerce",
    "new_deal",
    "collectivization",
    "free_market",
    "craftsmen",
    "liberalism",
    "civil_prestige",
    "triangular_trade",
    "town_charters",
    "natural_philosophy",
    "caravansaries",
    "urban_planning",
];

impl AdvancedAi {
    /// Whether any city of `pid` currently has a Settler at the head of its
    /// production queue.
    pub(super) fn has_queued_settler(g: &Game, city_ids: &[u32]) -> bool {
        city_ids.iter().any(|city| {
            matches!(
                g.cities[city].queue.first(),
                Some(Item::Unit { unit }) if unit == "settler"
            )
        })
    }

    /// Whether an expanding planning empire (`< 7` cities, before Industrial
    /// era) has a paused Settler with banked production that will soon resume
    /// (for instance after a 3-turn Library or Wall interruption), so
    /// `Colonization` is not prematurely evicted for `Caravansaries`.
    pub(super) fn has_paused_early_settler(&self, g: &Game, pid: usize, city_ids: &[u32]) -> bool {
        if !self.plays_planning_rules() || city_ids.len() >= 7 || g.world_era >= 4 {
            return false;
        }
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        city_ids.iter().any(|&cid| {
            g.item_invested_production(cid, &settler) > 0.0 && g.can_produce(pid, cid, &settler)
        })
    }

    /// `settler-card-needs-a-settler`: when no city is training a Settler,
    /// remove `expropriation` and `colonization` from `desired` and mark them
    /// unproductive so real economic cards keep (or reclaim) the slot.
    pub(super) fn defer_idle_settler_cards(
        &self,
        g: &Game,
        pid: usize,
        city_ids: &[u32],
        desired: &mut Vec<&'static str>,
        unproductive_economic_cards: &mut BTreeSet<String>,
    ) {
        if !self.settler_card_needs_a_settler
            || Self::has_queued_settler(g, city_ids)
            || self.has_paused_early_settler(g, pid, city_ids)
        {
            return;
        }
        let had_desired = desired
            .iter()
            .any(|card| matches!(*card, "expropriation" | "colonization"));
        let had_slotted = g.players[pid]
            .policies
            .iter()
            .any(|card| matches!(card.as_str(), "expropriation" | "colonization"));
        desired.retain(|card| !matches!(*card, "expropriation" | "colonization"));
        if had_desired || had_slotted {
            unproductive_economic_cards.insert("expropriation".to_string());
            unproductive_economic_cards.insert("colonization".to_string());
            if had_slotted {
                if let Some(&fallback) = IDLE_SETTLER_ECONOMIC_FALLBACKS.iter().find(|&&card| {
                    let policy = Name::new(card);
                    !desired.contains(&card)
                        && !g.players[pid].policies.contains(&policy)
                        && g.policy_available(pid, policy)
                }) {
                    desired.push(fallback);
                }
            }
            think!(self.journal(), Policies, Detail,
                   "Settler cards wait";
                   "settler-card-needs-a-settler: no city is training a Settler, so Expropriation and Colonization yield the economic slot");
        }
    }
}

#[cfg(test)]
mod tests;
