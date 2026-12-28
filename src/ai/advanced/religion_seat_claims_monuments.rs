//! `religion-seat-claims-monuments`: extend the Monument queue claim in
//! `culture_monuments.rs` to the Religion lane once it has founded its
//! religion and holds at least three cities.
//!
//! Culture (`culture-seat-monuments`), Science (`science-seat-monuments`),
//! Adaptive and Diplomacy (`adaptive-and-diplomat-monuments`), and Domination
//! (`domination-seat-raises-its-culture`) all carry Monument or Culture claims
//! in live play, leaving Religion as the only victory lane without a Monument
//! claim. Without Monuments in its cities, a Religion seat lags 6-10 Civics
//! behind Emperor rivals, delaying Theology, Reformed Church (Theocracy's -15%
//! Faith purchase cost and +5 Religious Combat Strength), Feudalism, and
//! Tier-3 governments, while also losing +1 Loyalty/turn and early border
//! growth in new cities.
//!
//! Waiting until `g.players[pid].religion.is_some()` and at least three cities
//! guarantees the Great Prophet and opening Holy Site race are never delayed.
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::{AdvancedAi, VictoryTarget};
use crate::game::Game;

impl AdvancedAi {
    /// Whether `religion-seat-claims-monuments` activates the Monument claim
    /// for `pid` on this turn.
    pub(super) fn religion_seat_monument_active(&self, g: &Game, pid: usize) -> bool {
        self.religion_seat_claims_monuments
            && self.plays_planning_rules()
            && self.active_victory_target(g) == Some(VictoryTarget::Religion)
            && g.players
                .get(pid)
                .is_some_and(|player| player.religion.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::{GrandStrategy, StrategicPlan};
    use super::*;
    use crate::game::Game;

    fn religion_three_city_board() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 2931, 200, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let p0 = g.units[&s0].pos;
        let c0 = g.found_city_for(0, p0, None);
        let mut founded = vec![p0];
        for pos in g.wdisk(p0, 10) {
            if founded.len() >= 3 {
                break;
            }
            if !g.rules.is_water(&g.map.tiles[&pos])
                && founded.iter().all(|other| g.wdist(*other, pos) >= 4)
            {
                g.found_city_for(0, pos, None);
                founded.push(pos);
            }
        }
        g.board_written();
        (g, c0)
    }

    #[test]
    fn religion_seat_claims_monuments_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("religion-seat-claims-monuments", |ai| {
            ai.religion_seat_claims_monuments
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.religion_seat_claims_monuments);
    }

    #[test]
    fn claims_monument_only_after_religion_is_founded() {
        let (mut g, c0) = religion_three_city_board();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Religion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let mut on = AdvancedAi::targeting(VictoryTarget::Religion);
        on.enable_religion_seat_claims_monuments();

        // Never interferes before founding a religion.
        assert!(on.culture_monument_item(&g, 0, c0, &plan).is_none());

        // Once the faith is founded and >= 3 cities stand, Monument is claimed.
        g.players[0].religion = Some("TestFaith".to_string());
        g.board_written();
        let claimed = on.culture_monument_item(&g, 0, c0, &plan);
        assert!(
            claimed.is_some(),
            "Religion seat with founded faith and >= 3 cities should claim Monuments"
        );
    }
}
