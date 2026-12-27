//! `surplus-trade-buys-ecstatic-luxuries-and-lasers`: upgrade bilateral market
//! trading in `diplomacy.rs` across three high-leverage thresholds:
//! 1. **Ecstatic luxury buying**: raise the luxury-purchase surplus threshold
//!    from `< 3` (Happy `+10%`) to `< 5` (Ecstatic `+20%` all yields) whenever
//!    treasury Gold is healthy (`>= 300` Gold and positive GPT).
//! 2. **Lagrange Laser Aluminum buying**: purchase `aluminum` via `quick_deals`
//!    once `exoplanet_expedition` is launched/queued (or late Science lane with
//!    `nanotechnology`/`offworld_mission`) and Aluminum stockpile `< 60` (2
//!    Lagrange Laser Stations).
//! 3. **Cross-lane Favor protection**: never dump Diplomatic Favor for Gold on
//!    any seat holding `>= 10` DVP or while any rival holds `>= 12` DVP in a
//!    Diplomatic Victory game.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

const ECSTATIC_LUXURY_THRESHOLD: i64 = 5;
const DEFAULT_LUXURY_THRESHOLD: i64 = 3;
const ECSTATIC_BUY_MIN_GOLD: f64 = 300.0;
const LASER_ALUMINUM_TARGET_STOCK: f64 = 60.0;
const LASER_ALUMINUM_MIN_GOLD: f64 = 200.0;

impl AdvancedAi {
    /// Amenity-surplus ceiling below which bilateral trade buys missing
    /// Luxuries (`3` default; `5` for Ecstatic `+20%` under the gene with
    /// healthy Gold).
    pub(super) fn surplus_trade_luxury_threshold(&self, g: &Game, pid: usize) -> i64 {
        if !self.surplus_trade_buys_ecstatic_luxuries_and_lasers || !self.plays_planning_rules() {
            return DEFAULT_LUXURY_THRESHOLD;
        }
        let player = &g.players[pid];
        if player.gold >= ECSTATIC_BUY_MIN_GOLD && player.gold_per_turn > 0.0 {
            ECSTATIC_LUXURY_THRESHOLD
        } else {
            DEFAULT_LUXURY_THRESHOLD
        }
    }

    /// Whether bilateral trade should protect Diplomatic Favor from being sold
    /// for Gold (`Diplomacy` seats always; under the gene, also any seat at
    /// `>= 10` DVP or when any major rival holds `>= 12` DVP).
    pub(super) fn surplus_trade_protects_favor(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> bool {
        let base = objective == GrandStrategy::Diplomacy
            || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy);
        if base {
            return true;
        }
        if !self.surplus_trade_buys_ecstatic_luxuries_and_lasers
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
        {
            return false;
        }
        if g.players[pid].dvp >= 10 {
            return true;
        }
        g.players.iter().any(|p| {
            p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id) && p.dvp >= 12
        })
    }

    /// Whether a `quick_deals` entry is an Aluminum purchase to fuel Lagrange
    /// Laser Stations during the Science endgame.
    pub(super) fn surplus_trade_buys_laser_aluminum(
        &self,
        g: &Game,
        pid: usize,
        deal: &crate::game::QuickDeal,
    ) -> bool {
        if !self.surplus_trade_buys_ecstatic_luxuries_and_lasers
            || !self.plays_planning_rules()
            || !g.victory_conditions.science
            || deal.direction != "buy"
            || deal.category != "strategic"
            || deal.item != "aluminum"
        {
            return false;
        }
        let player = &g.players[pid];
        if player.gold < LASER_ALUMINUM_MIN_GOLD
            || g.strategic_stockpile(pid, crate::name!("aluminum")) >= LASER_ALUMINUM_TARGET_STOCK
        {
            return false;
        }
        let exoplanet_active = player.science_projects.contains("exoplanet_expedition")
            || g.player_city_ids(pid).into_iter().any(|cid| {
                g.cities[&cid].queue.iter().any(|it| {
                    matches!(it, Item::Project { project } if *project == "exoplanet_expedition")
                })
            });
        let late_science = self.active_victory_target(g) == Some(VictoryTarget::Science)
            && (player.techs.contains(&crate::name!("nanotechnology"))
                || player.techs.contains(&crate::name!("offworld_mission")));
        exoplanet_active || late_science
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{DealItems, QuickDeal};

    fn trade_board() -> Game {
        let mut g = Game::new_full(2, 24, 16, 253_001, 200, 0, false);
        g.victory_conditions.diplomatic = true;
        g.victory_conditions.science = true;
        g.players[0].gold = 500.0;
        g.players[0].gold_per_turn = 40.0;
        g.players[0].dvp = 11;
        g.players[0]
            .science_projects
            .insert("exoplanet_expedition".to_string());
        g
    }

    fn aluminum_buy_deal() -> QuickDeal {
        QuickDeal {
            partner: 1,
            category: "strategic".to_string(),
            item: "aluminum".to_string(),
            direction: "buy".to_string(),
            offer: DealItems::default(),
            request: DealItems::default(),
            my_value: 20.0,
            partner_value: 20.0,
        }
    }

    #[test]
    fn surplus_trade_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().surplus_trade_buys_ecstatic_luxuries_and_lasers);
        assert!(!AdvancedAi::legacy().surplus_trade_buys_ecstatic_luxuries_and_lasers);

        let g = trade_board();
        let deal = aluminum_buy_deal();
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_surplus_trade_buys_ecstatic_luxuries_and_lasers();
        frozen.set_rival_rules_frozen();
        assert_eq!(frozen.surplus_trade_luxury_threshold(&g, 0), 3);
        assert!(!frozen.surplus_trade_protects_favor(&g, 0, GrandStrategy::Science));
        assert!(!frozen.surplus_trade_buys_laser_aluminum(&g, 0, &deal));
    }

    #[test]
    fn raises_luxury_ceiling_protects_favor_and_buys_laser_aluminum() {
        let g = trade_board();
        let deal = aluminum_buy_deal();
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_surplus_trade_buys_ecstatic_luxuries_and_lasers();

        assert_eq!(on.surplus_trade_luxury_threshold(&g, 0), 5);
        assert!(on.surplus_trade_protects_favor(&g, 0, GrandStrategy::Science));
        assert!(on.surplus_trade_buys_laser_aluminum(&g, 0, &deal));
    }
}
