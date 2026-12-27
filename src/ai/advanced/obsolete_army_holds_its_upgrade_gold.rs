//! `obsolete-army-holds-its-upgrade-gold`: hold back discretionary Gold
//! purchases while an obsolete standing land combat unit has a legal,
//! resource-ready upgrade within four turns of income, and run the
//! city-lifting upgrade pass ahead of discretionary spending and movement.
//!
//! ## Why
//!
//! `modernize_before_the_purchase_pass` requires `gold - price >= floor`
//! (`PEACETIME_UPGRADE_FLOOR = 100`, `WARTIME_UPGRADE_FLOOR = 30`, lifted by
//! `upkeep-reserve`), while earlier turn spenders (`science_library_purchase`,
//! `production_tile_purchase`, `idle_trader_purchase`,
//! `backlog_builder_purchase`) and `advanced_gold_spending` read
//! `purchase_upkeep_floor`. Because `purchase_upkeep_floor` previously held
//! Gold only for edge-unit windows, capital Slingers, or a mirrored wartime
//! walled ranged city-lift, ordinary discretionary buys drained the treasury
//! before it reached `price + floor`, leaving standing Warriors, Heavy
//! Chariots, and Archers un-upgraded well into the mid-game.
//!
//! Furthermore, `upgrades_that_lift_every_city` only ran at the end of the
//! turn after units had already moved and after discretionary spending.
//!
//! ## Rule
//!
//! 1. In `purchase_upkeep_floor`, when an un-acted land combat unit (non-recon,
//!    non-sea, non-air) in friendly territory has a legal, resource-ready
//!    upgrade gaining at least [`MODERNIZATION_GAP`] combat strength whose
//!    required treasury (`price` for a qualifying `one-upgrade-lifts-every-city`
//!    step, otherwise `price + upgrade_treasury_floor`) is reachable within
//!    [`UPGRADE_SAVE_TURNS`] turns of income and priced within
//!    [`MAX_UPGRADE_PRICE_STANDARD`] (speed-scaled), hold that cheapest
//!    required treasury against discretionary purchases.
//! 2. At the top of `modernize_before_the_purchase_pass` (before discretionary
//!    spending and unit movement), run `upgrades_that_lift_every_city` so a
//!    city-lifting upgrade fires before movement consumes the unit's turn.
//!
//! Exact no-op while the opt-in gene is off.

use super::*;

/// Protect a reachable standing-army upgrade bill for up to four turns of
/// positive income so discretionary spending does not starve modernization.
#[allow(non_snake_case)]
#[inline(always)]
fn UPGRADE_SAVE_TURNS() -> f64 { crate::ai::knobs::f(1790, 4.0) }

/// Maximum Standard-speed single-unit upgrade price held back from
/// discretionary purchases (scaled by `Game::game_speed`).
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_UPGRADE_PRICE_STANDARD() -> f64 { crate::ai::knobs::f(1002, 500.0) }

impl AdvancedAi {
    /// Treasury target to hold back from discretionary purchases in
    /// `purchase_upkeep_floor` when an obsolete standing land combat unit has
    /// a legal, resource-ready upgrade within [`UPGRADE_SAVE_TURNS`] turns of
    /// income. Zero while the opt-in gene is off.
    pub(super) fn standing_army_upgrade_gold_held(&self, g: &Game, pid: usize) -> f64 {
        if !self.obsolete_army_holds_its_upgrade_gold
            || g.players[pid].is_barbarian
            || !g.players[pid].alive
        {
            return 0.0;
        }
        let gold = g.players[pid].gold;
        let income = g.players[pid].gold_per_turn;
        if !gold.is_finite() || !income.is_finite() {
            return 0.0;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        if income < 0.0 && !(at_major_war && income >= -5.0) {
            return 0.0;
        }
        let threatened = at_major_war
            || self.threatened_city(g, pid).is_some()
            || BasicAi::barbarian_military_gap(g, pid);
        let base_floor = if threatened {
            WARTIME_UPGRADE_FLOOR()
        } else {
            PEACETIME_UPGRADE_FLOOR()
        };
        let pass_floor = self.upgrade_treasury_floor(g, pid, base_floor);
        let crossbow_held = self.native_capital_crossbow_reserve(g, pid);
        let edge_held = self.edge_upgrade_gold_held(g, pid);
        let edge_for = self.edge_unit_held_for(g, pid);
        let city_lift_on = self.one_upgrade_lifts_every_city && !g.player_city_ids(pid).is_empty();
        let (melee_basis, ranged_basis) = if city_lift_on {
            Self::city_lift_basis(g, pid)
        } else {
            (0.0, 0.0)
        };
        let max_price = g.game_speed.scale(MAX_UPGRADE_PRICE_STANDARD());
        let horizon_bank = gold + UPGRADE_SAVE_TURNS() * income.max(0.0);

        let mut cheapest: Option<f64> = None;
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            if unit.acted || unit.moves_left <= 0.0 {
                continue;
            }
            let from = &g.rules.units[unit.kind];
            if from.class != "military"
                || from.promotion_class == "recon"
                || matches!(from.domain.as_deref(), Some("sea" | "air"))
            {
                continue;
            }
            let (target, price, resources) = match g.unit_gold_upgrade_detail(pid, uid) {
                Ok(offer) => offer,
                Err("not enough gold") => {
                    let host = g
                        .host_unit_facts
                        .get(&uid)
                        .and_then(|facts| facts.upgrade.as_ref());
                    let Some(target) = host
                        .and_then(|quote| quote.to)
                        .or_else(|| g.unit_upgrade_target(pid, unit.kind))
                    else {
                        continue;
                    };
                    let Some(price) = host
                        .and_then(|quote| quote.cost)
                        .or_else(|| g.unit_upgrade_bill(unit, target).map(|(cost, _)| cost))
                    else {
                        continue;
                    };
                    let Some(resources) = g.unit_upgrade_resource_price(pid, uid, target) else {
                        continue;
                    };
                    let Some(to_spec) = g.rules.units.get(target) else {
                        continue;
                    };
                    // `unit_gold_upgrade_detail` checks Gold before strategic
                    // material, so verify the stockpile explicitly here.
                    if let Some(resource) = to_spec.requires_resource {
                        if resources > 0.0
                            && g.strategic_stockpile(pid, resource) + f64::EPSILON < resources
                        {
                            continue;
                        }
                    }
                    (target, price, resources)
                }
                Err(_) => continue,
            };
            if !price.is_finite() || price <= 0.0 || price > max_price {
                continue;
            }
            let Some(to) = g.rules.units.get(target) else {
                continue;
            };
            if to.class != "military" {
                continue;
            }
            let gain = to.strength.max(to.ranged_attack_strength())
                - from.strength.max(from.ranged_attack_strength());
            if gain < MODERNIZATION_GAP() {
                continue;
            }
            if Self::native_quiet_lake_holds_upgrade(g, pid, uid, target)
                || !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, resources)
            {
                continue;
            }
            let lifts_cities = city_lift_on
                && one_upgrade_lifts_every_city::CityLift::of(
                    g,
                    uid,
                    target,
                    melee_basis,
                    ranged_basis,
                )
                .qualifies();
            let target_bank = if lifts_cities {
                if edge_held > 0.0 && Some(target) != edge_for {
                    price + edge_held
                } else {
                    price
                }
            } else {
                if crossbow_held > 0.0 && target != crate::name!("crossbowman") {
                    continue;
                }
                price + pass_floor
            };
            if target_bank <= horizon_bank + f64::EPSILON {
                cheapest = Some(cheapest.map_or(target_bank, |best| best.min(target_bank)));
            }
        }
        cheapest.unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests;
