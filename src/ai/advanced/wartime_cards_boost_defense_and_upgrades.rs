//! `wartime-cards-boost-defense-and-upgrades`: slot four unreferenced,
//! engine-implemented combat and strategic-upgrade policy cards across all
//! victory lanes when the board warrants them.
//!
//! `finest_hour` (Suffrage under Democracy: +5 Combat Strength in or adjacent
//! to home territory), `national_identity` (Nationalism, Military slot: -50%
//! wounded combat penalty), `retinues` (Mercenaries, Military slot: -50%
//! strategic resource cost on unit upgrades), and `equestrian_orders`
//! (Military Training, Military slot: +1 Horses and Iron per improved source)
//! are all fully implemented in the rules engine yet were absent from every
//! strategy's policy deck.
//!
//! With this opt-in gene on:
//! - During major wars, promotes `finest_hour` (when available under Democracy)
//!   and `national_identity` (when fielding at least three military units).
//! - Whenever multiple standing military units (or at least one during major
//!   war) have a legal strategic-resource upgrade, promotes `retinues` in a
//!   Military slot so resource bottlenecks do not strand obsolete defenders.
//! - Through the Industrial era (`world_era <= 4`), promotes
//!   `equestrian_orders` when an owned improved Horse or Iron source feeds a
//!   stockpile below 35.
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::AdvancedAi;
use crate::game::Game;

const NATIONAL_IDENTITY_MIN_MILITARY: usize = 3;
const EQUESTRIAN_MAX_ERA: usize = 4;
const EQUESTRIAN_STOCK_CAP: f64 = 35.0;

impl AdvancedAi {
    /// Wartime defense and strategic-upgrade policy cards warranted by the
    /// current board. Returns empty when the opt-in gene is off.
    pub(super) fn wartime_combat_cards_for_deck(
        &self,
        g: &Game,
        pid: usize,
        at_major_war: bool,
    ) -> Vec<&'static str> {
        if !self.wartime_cards_boost_defense_and_upgrades
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return Vec::new();
        }
        let offered_or_held = |card: crate::name::Name| {
            g.players[pid].policies.contains(&card) || g.policy_available(pid, card)
        };

        let mut military_count = 0usize;
        let mut resource_upgrades = 0usize;
        for unit in g.units.values() {
            if unit.owner != pid || g.rules.units[unit.kind].class != "military" {
                continue;
            }
            military_count += 1;
            if g.unit_upgrade_price(pid, unit.kind.as_str())
                .is_some_and(|(_, _, resources)| resources > 0.0)
            {
                resource_upgrades += 1;
            }
        }

        let mut cards = Vec::new();
        if at_major_war && offered_or_held(crate::name!("finest_hour")) {
            cards.push("finest_hour");
        }
        if at_major_war
            && military_count >= NATIONAL_IDENTITY_MIN_MILITARY
            && offered_or_held(crate::name!("national_identity"))
        {
            cards.push("national_identity");
        }
        if (resource_upgrades >= 2 || (at_major_war && resource_upgrades >= 1))
            && offered_or_held(crate::name!("retinues"))
        {
            cards.push("retinues");
        }
        if g.world_era <= EQUESTRIAN_MAX_ERA
            && offered_or_held(crate::name!("equestrian_orders"))
            && Self::has_improved_low_early_strategic(g, pid)
        {
            cards.push("equestrian_orders");
        }
        cards
    }

    fn has_improved_low_early_strategic(g: &Game, pid: usize) -> bool {
        let low_horses = g.strategic_stockpile(pid, crate::name!("horses")) < EQUESTRIAN_STOCK_CAP;
        let low_iron = g.strategic_stockpile(pid, crate::name!("iron")) < EQUESTRIAN_STOCK_CAP;
        if !low_horses && !low_iron {
            return false;
        }
        for city in g.cities.values().filter(|city| city.owner == pid) {
            for pos in &city.owned_tiles {
                let tile = &g.map.tiles[pos];
                if tile.pillaged {
                    continue;
                }
                let Some(resource) = tile.resource else {
                    continue;
                };
                let wanted =
                    (resource == "horses" && low_horses) || (resource == "iron" && low_iron);
                if !wanted {
                    continue;
                }
                let Some(spec) = g.rules.resources.get(resource) else {
                    continue;
                };
                if tile
                    .improvement
                    .is_some_and(|imp| imp == spec.improvement.as_str())
                {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::VictoryTarget;
    use super::*;
    use crate::game::Game;

    fn war_board() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 2841, 200, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&s0].pos;
        let c0 = g.found_city_for(0, center, None);
        g.players[0].government = Some("democracy".to_string());
        g.players[0].civics.extend([
            crate::name!("suffrage"),
            crate::name!("nationalism"),
            crate::name!("mercenaries"),
            crate::name!("military_training"),
        ]);
        g.players[0].techs.insert(crate::name!("iron_working"));
        let land: Vec<_> = g
            .nbrs(center)
            .into_iter()
            .filter(|n| !g.rules.is_water(&g.map.tiles[n]))
            .collect();
        for pos in land.iter().copied().take(3) {
            g.spawn_unit("warrior", 0, pos);
        }
        let iron_pos = land[0];
        {
            let tile = g.map.tiles.get_mut(&iron_pos).unwrap();
            tile.resource = Some(crate::name!("iron"));
            tile.improvement = Some(crate::name!("mine"));
            tile.pillaged = false;
        }
        {
            let city = g.cities.get_mut(&c0).unwrap();
            if !city.owned_tiles.contains(&iron_pos) {
                city.owned_tiles.push(iron_pos);
            }
        }
        g.world_era = 3;
        g.players[0]
            .strategic_resources
            .insert(crate::name!("iron"), 10.0);
        g.board_written();
        (g, c0)
    }

    #[test]
    fn wartime_combat_cards_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("wartime-cards-boost-defense-and-upgrades", |ai| {
            ai.wartime_cards_boost_defense_and_upgrades
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.wartime_cards_boost_defense_and_upgrades);
    }

    #[test]
    fn promotes_defense_upgrade_and_early_strategic_cards_at_war() {
        let (g, _) = war_board();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off.wartime_combat_cards_for_deck(&g, 0, true).is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_wartime_cards_boost_defense_and_upgrades();
        assert_eq!(
            on.wartime_combat_cards_for_deck(&g, 0, true),
            vec![
                "finest_hour",
                "national_identity",
                "retinues",
                "equestrian_orders"
            ]
        );
    }

    #[test]
    fn peacetime_skips_combat_only_cards_but_keeps_upgrades_and_resources() {
        let (g, _) = war_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_wartime_cards_boost_defense_and_upgrades();
        assert_eq!(
            on.wartime_combat_cards_for_deck(&g, 0, false),
            vec!["retinues", "equestrian_orders"]
        );
    }
}
