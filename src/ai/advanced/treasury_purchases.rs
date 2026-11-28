//! Unified defense, siege-breaker, and peacetime treasury purchase arbitrator.
//!
//! `take_turn_inner` previously ran eighteen sequential purchase hooks inline
//! across four competing tiers: city-saving defense, surprise/fresh-war
//! defense, siege wall-breakers, and peaceful economy buys (builders, traders,
//! tiles, archaeologists). Pulling that cascade into one module gives the
//! treasury a single explicit owner, makes the tier priority readable in one
//! place, and shares the common unit-purchase ranking helper instead of
//! duplicating it across callers.

use super::*;

/// What the turn's unified purchase arbitrator spent or reserved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct TreasuryPurchaseOutcome {
    /// A city-saving emergency purchase ran and owns the purchase lane.
    pub(super) emergency_city_defense: bool,
    /// A surprise/prewar/fresh-war defense purchase ran and owns the lane.
    pub(super) surprise_defense_purchase: bool,
    /// An Acropolis site reserved by `culture_acropolis_site_purchase`, if any.
    pub(super) held_acropolis_site: Option<(u32, Pos)>,
}

impl TreasuryPurchaseOutcome {
    /// Whether any defensive tier consumed the turn's purchase lane.
    pub(super) const fn defense_claimed(self) -> bool {
        self.emergency_city_defense || self.surprise_defense_purchase
    }
}

impl AdvancedAi {
    /// Arbitrate every turn-start treasury purchase in strict priority order:
    ///
    /// 1. **Pre-spend upgrades**: watched-capital Slinger→Archer upgrade before
    ///    any purchase can spend its Gold.
    /// 2. **Tier 1 — City-saving emergency defense**: damaged/besieged city,
    ///    imminent major-war strike, Indonesian Faith coastal guard, or
    ///    threatened-city pre-damage defender.
    /// 3. **Tier 2 — Surprise & fresh-war defense**: surprise declaration,
    ///    capital-door garrison, capital archers, or fresh-war shooter.
    /// 4. **Tier 3 — Offensive siege breakers**: domination breaker,
    ///    city-state stepping-stone breaker/body, or held siege-train breaker.
    /// 5. **Tier 4 — Peacetime economy buys**: opening Builder, Acropolis
    ///    site, high-production border tile, idle Trader, Archaeologist, and
    ///    worked-tile backlog Builder (held back while `capital_archers`
    ///    reserves the chest).
    ///
    /// Preserves exact deterministic order and gene gates while centralising
    /// the entire purchase pipeline behind one entry point.
    pub(super) fn run_defense_and_treasury_purchases(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> TreasuryPurchaseOutcome {
        // Tier 0: watched-capital Slinger upgrade before any buy spends Gold.
        self.capital_archers_upgrade(g, pid);

        // Tier 1: city-saving emergency purchases (at most one action).
        let emergency_city_defense = self.emergency_city_defense_purchase(g, pid, plan)
            || self.imminent_major_war_defense_purchase(g, pid, plan.threatened_city)
            || self.exalted_goddess_coastal_guard(g, pid)
            || self.threatened_city_defender_purchase(g, pid, plan.threatened_city);

        // Tier 2: surprise-war, capital-watch, and fresh-war defense.
        let surprise_defense_purchase = !emergency_city_defense
            && (self.surprise_defense_purchase(g, pid)
                || self.capital_garrison_purchase(g, pid)
                || self.capital_archers_purchase(g, pid)
                || self.fresh_war_defender_purchase(g, pid));

        let mut outcome = TreasuryPurchaseOutcome {
            emergency_city_defense,
            surprise_defense_purchase,
            held_acropolis_site: None,
        };

        if outcome.defense_claimed() {
            return outcome;
        }

        // Tier 3: offensive wall-breakers for held sieges and stepping stones.
        if !self.buy_domination_breaker(g, pid, plan)
            && !self.city_state_stone_breaker_purchase(g, pid)
            && !self.city_state_stone_body_purchase(g, pid)
        {
            self.siege_breaker_purchase(g, pid);
        }

        // Tier 4: peacetime economy buys, unless the capital-watch chest hold
        // is reserving Gold for imminent archers.
        if !self.capital_archers_hold_the_chest(g, pid) {
            self.capital_watch_slinger_upgrade(g, pid);
            self.opening_builder_purchase(g, pid, plan);
            outcome.held_acropolis_site = self.culture_acropolis_site_purchase(g, pid, plan);
            self.note_watched_capital_defender_reserve(g, pid);
            self.production_tile_purchase(g, pid, plan);
            self.idle_trader_purchase(g, pid, plan);
            self.dig_archaeologist_purchase(g, pid, plan);
            self.backlog_builder_purchase(g, pid, plan);
        }

        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_defense_claimed_reflects_either_defensive_tier() {
        let none = TreasuryPurchaseOutcome::default();
        assert!(!none.defense_claimed());
        assert!(TreasuryPurchaseOutcome {
            emergency_city_defense: true,
            ..Default::default()
        }
        .defense_claimed());
        assert!(TreasuryPurchaseOutcome {
            surprise_defense_purchase: true,
            ..Default::default()
        }
        .defense_claimed());
    }
}
