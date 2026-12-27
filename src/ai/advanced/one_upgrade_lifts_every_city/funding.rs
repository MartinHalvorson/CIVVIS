//! A refused upgrade can still tell the treasury how much to save.
//! The host keeps the quoted price when it reports a Gold shortfall.
//! Never pass the refused offer to the upgrade executor.

use super::*;

/// Protect a reachable bill for up to four turns of income. For a longer
/// shortfall, look for a way to increase income first.
#[allow(non_snake_case)]
#[inline(always)]
fn FUNDING_TURNS() -> f64 { crate::ai::knobs::f(750, 4.0) }

impl AdvancedAi {
    /// The first stronger shot from our walls, priced on a real Archer or
    /// other ranged unit. Only a Gold refusal counts. Do not hold cash for
    /// an unavailable command, missing strategic resource or obsolete tier.
    fn unfunded_city_strike(&self, g: &Game, pid: usize) -> Option<f64> {
        if !self.one_upgrade_lifts_every_city
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !g.at_war_with_a_major(pid)
            || !g
                .player_city_ids(pid)
                .iter()
                .any(|id| g.city_max_wall_hp(&g.cities[id]) > 0)
        {
            return None;
        }
        let mut best = None;
        let mut basis = None;
        for uid in g.player_unit_ids(pid) {
            let Some(quote) = g
                .host_unit_facts
                .get(&uid)
                .and_then(|facts| facts.upgrade.as_ref())
            else {
                continue;
            };
            let (Some(target), Some(price)) = (quote.to, quote.cost) else {
                continue;
            };
            if !(price > g.players[pid].gold && price <= MAX_HELD_UPGRADE_GOLD())
                || quote.blocked.is_none()
                || g.unit_upgrade_target(pid, g.units[&uid].kind) != Some(target)
                || g.rules.units[target].requires_resource.is_some()
                || quote.resources.as_ref().is_some_and(|r| r.cost != 0.0)
                || g.unit_gold_upgrade_detail(pid, uid) != Err("not enough gold")
            {
                continue;
            }
            let (melee, ranged) = *basis.get_or_insert_with(|| Self::city_lift_basis(g, pid));
            if CityLift::of(g, uid, target, melee, ranged).strike >= CITY_LIFT_MIN() {
                best = Some(best.map_or(price, |old: f64| old.min(price)));
            }
        }
        best
    }

    /// With a free policy change, the first city strike can be worth
    /// Conscription even before the army runs a deficit. Demand at least
    /// three paying units and a shortfall of more than two turns.
    pub(in crate::ai::advanced) fn city_strike_needs_income(&self, g: &Game, pid: usize) -> bool {
        if !self.war_economy || g.host_policy_change_window(pid) != Some(true) {
            return false;
        }
        let player = &g.players[pid];
        self.unfunded_city_strike(g, pid).is_some_and(|cost| {
            cost > player.gold + 2.0 * player.gold_per_turn.max(0.0)
                && Self::upkeep_card_value(g, pid, "conscription") >= 3.0
                // Another discount can already pay the entire army's bill.
                // Keep a card that is itself providing the relief.
                && (self.maintenance_relief_held(g, pid) || g.unit_gold_maintenance(pid) >= 3.0)
        })
    }

    pub(super) fn city_strike_savings(&self, g: &Game, pid: usize) -> Option<f64> {
        let player = &g.players[pid];
        self.unfunded_city_strike(g, pid)
            .filter(|&price| price <= player.gold + FUNDING_TURNS() * player.gold_per_turn)
    }

    /// Leave the city's defences, occupied production bonuses, amenity
    /// cards and upgrade discounts alone. Slot legality is checked by
    /// the ordinary deck transaction.
    pub(in crate::ai::advanced) fn may_fund_city_strike_with(
        g: &Game,
        pid: usize,
        card: &str,
    ) -> bool {
        match card {
            "discipline" | "survey" | "strategos" => true,
            "god_king" => g.players[pid].pantheon.is_some(),
            "agoge"
            | "feudal_contract"
            | "chivalry"
            | "maneuver"
            | "maritime_industries"
            | "ilkum"
            | "colonization" => {
                g.player_city_ids(pid)
                    .into_iter()
                    .all(|cid| match g.cities[&cid].queue.first() {
                        Some(Item::Unit { unit }) => match card {
                            "ilkum" => *unit != "builder",
                            "colonization" => *unit != "settler",
                            _ => g.rules.units[*unit].class != "military",
                        },
                        _ => true,
                    })
            }
            _ => false,
        }
    }
}
