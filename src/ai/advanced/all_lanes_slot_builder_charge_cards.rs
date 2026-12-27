//! `all-lanes-slot-builder-charge-cards`: automatically slot `Public Works`
//! (+30% Builder Production and +2 Builder charges) or `Serfdom` (+2 Builder
//! charges on completion) across ALL victory lanes and ALL victory-condition
//! setups whenever a Builder is in production.
//!
//! **Why (`competitive_economy.rs` + `competitive_economy/builder_timing.rs`).**
//! - `Serfdom` and `Public Works` raise every trained Builder from 3 to 5
//!   charges (+67% free tile improvements, resource connections, and chops!).
//! - In the live genome, `builder-charge-window` is OFF, `culture_times_serfdom`
//!   is locked to `VictoryTarget::Culture` AND `!diplomatic && !religious`
//!   (never firing in standard all-victories games) AND stops at
//!   `civil_engineering`.
//! - Worse, `builder_charge_window_card` only ever returns `Some("serfdom")`
//!   and NEVER returns `Some("public_works")`, so once `Civil Engineering`
//!   obsoletes `Serfdom`, late-game Builders revert to 3 charges even with
//!   `builder-charge-window` enabled!
//!
//! **What the gene does.**
//! - Hooks directly into `builder_charge_window_card` and
//!   `builder_window_can_replace` in `competitive_economy.rs` (already wired
//!   into `policies/deck.rs` and `policies/seats.rs`).
//! - Works for every lane (Science, Culture, Domination, Diplomacy, Religion,
//!   Adaptive) and every victory-condition setup.
//! - Prefers `public_works` whenever available/slotted and any city has a
//!   Builder queued (since it boosts both speed and charges), and otherwise
//!   slots `serfdom` whenever any city has a Builder finishing within
//!   `g.game_speed.scale(3.0)` turns (using `culture_builder_due` /
//!   `host_production_turns` on live hosts).
//! - Protects active Settler cards (`colonization`/`expropriation`), amenity
//!   cards (`liberalism`/`civil_prestige`/`new_deal`), and non-economic slots.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Builder charge policy card (`"public_works"` or `"serfdom"`) for any
    /// lane when `all-lanes-slot-builder-charge-cards` is enabled.
    pub(super) fn all_lanes_builder_charge_card(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.all_lanes_slot_builder_charge_cards
            || self.base.minor
            || self.base.barb
            || g.host_policy_change_blocked(pid)
        {
            return None;
        }
        let available = g.available_policies(pid);
        let has_or_avail =
            |card: &str| g.has_policy(pid, card) || available.contains(&Name::new(card));

        // 1. Public Works (+30% Builder Production AND +2 charges): valuable
        //    on any turn a city has a Builder queued.
        if has_or_avail("public_works") {
            let any_builder_queued = g.player_city_ids(pid).into_iter().any(|cid| {
                matches!(
                    g.cities[&cid].queue.first(),
                    Some(Item::Unit { unit }) if unit == "builder"
                )
            });
            if any_builder_queued {
                return Some("public_works");
            }
        }

        // 2. Serfdom (+2 Builder charges on completion): slot when any city's
        //    queued Builder finishes within the completion window.
        if has_or_avail("serfdom") {
            let horizon = g.game_speed.scale(3.0).max(1.0);
            let builder_due = g.player_city_ids(pid).into_iter().any(|cid| {
                let Some(item @ Item::Unit { unit }) = g.cities[&cid].queue.first() else {
                    return false;
                };
                if unit != "builder" {
                    return false;
                }
                if g.host_buildable.contains_key(&cid) || g.host_policy_change_window(pid).is_some()
                {
                    let host_horizon = g.game_speed.scale(4.0).max(1.0);
                    return g.host_policy_change_window(pid) == Some(true)
                        && g.host_production_turns(cid, item)
                            .is_some_and(|turns| turns >= 1.0 && turns <= host_horizon);
                }
                let rate = g.city_yields(cid).production * g.item_prod_mult(pid, cid, Some(item));
                rate > 0.0 && g.item_remaining_cost_for_city(pid, cid, item) / rate <= horizon
            });
            if builder_due {
                return Some("serfdom");
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builder_board(civic: &str, remaining_turns_target: f64) -> (Game, u32) {
        let mut g = Game::new_full(6, 40, 24, 83_109, 330, 0, false);
        g.units.clear();
        g.game_speed = crate::setup::GameSpeed::Quick;
        let cap = g.found_city_for(0, crate::hex::offset_to_axial(10, 10), None);
        g.found_city_for(1, crate::hex::offset_to_axial(32, 18), None);
        g.cities.get_mut(&cap).unwrap().pop = 6;
        g.players[0].civics.insert(Name::new(civic));
        let item = Item::Unit {
            unit: crate::name!("builder"),
        };
        g.cities.get_mut(&cap).unwrap().queue.push(item.clone());
        let rate = g.city_yields(cap).production.max(1.0);
        let cost = g.item_cost_for_city(0, cap, &item);
        let invested = (cost - rate * remaining_turns_target).max(0.0);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .production_progress
            .insert(Game::item_progress_key(&item), invested);
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().all_lanes_slot_builder_charge_cards);
        assert!(!AdvancedAi::legacy().all_lanes_slot_builder_charge_cards);
        let mut ai = AdvancedAi::new();
        ai.enable_all_lanes_slot_builder_charge_cards();
        assert!(ai.all_lanes_slot_builder_charge_cards);
        ai.disable_all_lanes_slot_builder_charge_cards();
        assert!(!ai.all_lanes_slot_builder_charge_cards);
    }

    #[test]
    fn slots_serfdom_for_all_lanes_and_upgrades_to_public_works() {
        // Science seat in standard all-victories game with Feudalism and a
        // Builder finishing in 1 turn: off returns None, on returns Serfdom.
        let (g_serf, _) = builder_board("feudalism", 1.0);
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(off.builder_charge_window_card(&g_serf, 0), None);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_all_lanes_slot_builder_charge_cards();
        assert_eq!(on.builder_charge_window_card(&g_serf, 0), Some("serfdom"));

        // With Civil Engineering unlocked and a fresh Builder queued (even >3
        // turns remaining), Public Works is chosen for +30% Prod + +2 charges.
        let (g_pw, _) = builder_board("civil_engineering", 6.0);
        assert_eq!(
            on.builder_charge_window_card(&g_pw, 0),
            Some("public_works"),
            "on: prefers Public Works once Civil Engineering is known"
        );
    }
}
