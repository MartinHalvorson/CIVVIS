//! `future-diplomatic-cards-fuel-congress`: promotes Gathering Storm's two
//! Future-era Diplomatic policy cards — `future_victory_diplomatic` (+4
//! Diplomatic Favor/turn) and `future_counter_diplomatic` (+1 Diplomatic
//! Favor/turn and 50% Favor refund on World Leader -2 DVP ballots) — across
//! every planning lane when Diplomatic Victory is active and contested.
//!
//! **Why.** In `policies/deck.rs::plan_cards`:
//! - `future_victory_diplomatic` (+4 Favor/turn = +120 Favor per Congress
//!   cycle) is only listed for `GrandStrategy::Diplomacy`, never for Science,
//!   Culture, Religion, Expansion, or Conquest seats even when those seats sit
//!   at 12-19 DVP and are racing World Congress for the win.
//! - `future_counter_diplomatic` (+1 Favor/turn and 50% Favor refund on any
//!   World Leader vote that subtracts DVP, implemented in
//!   `src/game/congress.rs:642`) is absent from **every** strategy's deck —
//!   including `GrandStrategy::Diplomacy` itself.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). While Diplomatic
//! Victory is enabled on a planning seat:
//! - Promotes `future_victory_diplomatic` whenever the seat is aiming at
//!   Diplomacy or holds `>= 10` DVP.
//! - Promotes `future_counter_diplomatic` whenever the seat itself holds
//!   `>= 12` DVP (protecting our World Leader defense) or any living met major
//!   rival holds `>= 12` DVP (refunding half our Favor spent denying them).

use super::*;

const FUTURE_DIPLO_FAVOR_DVP_FLOOR: i64 = 10;
const FUTURE_COUNTER_DIPLO_DVP_FLOOR: i64 = 12;

impl AdvancedAi {
    /// See the module: returns unlocked Future-era Diplomatic policy cards to
    /// promote in `policies/deck.rs`. Empty while the gene is off.
    pub(super) fn future_diplomatic_cards_for_deck(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Vec<&'static str> {
        if !self.future_diplomatic_cards_fuel_congress
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !g.victory_conditions.diplomatic
        {
            return Vec::new();
        }
        let player = &g.players[pid];
        let usable = |card: &str| {
            let name = Name::new(card);
            player.policies.contains(&name) || g.policy_available(pid, name)
        };
        let diplo_focus = objective == GrandStrategy::Diplomacy
            || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy);
        let own_dvp = player.dvp;
        let rival_dvp_threat = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && g.has_met(pid, other.id)
                && other.dvp >= FUTURE_COUNTER_DIPLO_DVP_FLOOR
        });
        let mut cards = Vec::new();
        if (diplo_focus || own_dvp >= FUTURE_DIPLO_FAVOR_DVP_FLOOR)
            && usable("future_victory_diplomatic")
        {
            cards.push("future_victory_diplomatic");
        }
        if (own_dvp >= FUTURE_COUNTER_DIPLO_DVP_FLOOR || rival_dvp_threat)
            && usable("future_counter_diplomatic")
        {
            cards.push("future_counter_diplomatic");
        }
        cards
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    fn future_diplo_board() -> Game {
        let mut g = Game::new_full(2, 24, 16, 96_001, 300, 0, false);
        g.record_contact(0, 1);
        g.victory_conditions.diplomatic = true;
        g.players[0]
            .civics
            .insert(crate::name!("smart_power_doctrine"));
        g.players[0]
            .civics
            .insert(crate::name!("information_warfare"));
        g
    }

    #[test]
    fn future_diplomatic_cards_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("future-diplomatic-cards-fuel-congress", |ai| {
            ai.future_diplomatic_cards_fuel_congress
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.future_diplomatic_cards_fuel_congress);
    }

    #[test]
    fn promotes_both_future_diplomatic_cards_on_high_dvp_non_diplo_seat() {
        let mut g = future_diplo_board();
        g.players[0].dvp = 14;

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off
            .future_diplomatic_cards_for_deck(&g, 0, GrandStrategy::Science)
            .is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_future_diplomatic_cards_fuel_congress();
        assert_eq!(
            on.future_diplomatic_cards_for_deck(&g, 0, GrandStrategy::Science),
            vec!["future_victory_diplomatic", "future_counter_diplomatic"]
        );
    }

    #[test]
    fn promotes_counter_card_when_rival_nears_diplomatic_victory() {
        let mut g = future_diplo_board();
        g.players[0].dvp = 4;
        g.players[1].dvp = 14;

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_future_diplomatic_cards_fuel_congress();
        assert_eq!(
            on.future_diplomatic_cards_for_deck(&g, 0, GrandStrategy::Science),
            vec!["future_counter_diplomatic"]
        );

        g.victory_conditions.diplomatic = false;
        assert!(on
            .future_diplomatic_cards_for_deck(&g, 0, GrandStrategy::Science)
            .is_empty());
    }
}
