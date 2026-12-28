//! `strategic-fuel-cards-feed-endgame`: promotes the Military-slot strategic
//! accumulation cards `resource_management` (+1 Aluminum and +1 Oil per turn
//! per improved source) and `drill_manuals` (+1 Coal and +1 Niter per turn per
//! improved source) when the empire owns qualifying improved deposits and needs
//! fuel for Lagrange Laser Stations, air/armor modernization, or power plants.
//!
//! **Why.** In Gathering Storm, `lagrange_laser_station` costs 30 Aluminum per
//! +1 light-year/turn acceleration, Bombers and Tanks consume Aluminum and Oil
//! every turn, and Coal/Oil Power Plants consume Coal and Oil every turn — yet
//! both `resource_management` and `drill_manuals` are absent from
//! `policies/deck.rs::plan_cards` across every strategy while peacetime
//! Military slots sit on low-impact filler.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). On planning seats:
//! - Counts owned, unpillaged, connected sources of Aluminum, Oil, Coal, and
//!   Niter across the empire's cities.
//! - Promotes `resource_management` (when available) if the empire connects
//!   `>= 1` Aluminum or Oil source and either is in the Space Race (`rocketry`
//!   or Spaceport) or holds `< 40.0` stockpile of that connected resource.
//! - Promotes `drill_manuals` (when available) if the empire connects `>= 1`
//!   Coal or Niter source and holds `< 30.0` stockpile of that connected
//!   resource.

use super::*;

const MODERN_FUEL_STOCK_CEILING: f64 = 40.0;
const INDUSTRIAL_FUEL_STOCK_CEILING: f64 = 30.0;

impl AdvancedAi {
    fn connected_strategic_sources(g: &Game, pid: usize, resource: Name) -> usize {
        let req_imp = g
            .rules
            .resources
            .get(resource)
            .map(|spec| spec.improvement.as_str())
            .filter(|imp| !imp.is_empty());
        let mut count = 0usize;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.resource != Some(resource) || tile.pillaged {
                    continue;
                }
                let connected = pos == city.pos
                    || tile.district.is_some()
                    || tile.improvement.is_some_and(|imp| {
                        req_imp == Some(imp.as_str())
                            || g.rules
                                .improvements
                                .get(imp)
                                .is_some_and(|spec| spec.resources.contains(&resource))
                    });
                if connected {
                    count += 1;
                }
            }
        }
        count
    }

    /// See the module: returns Military-slot strategic accumulation cards
    /// (`resource_management`, `drill_manuals`) when improved deposits and
    /// endgame fuel demand justify slotting them. Empty while the gene is off.
    pub(super) fn strategic_fuel_cards_for_deck(&self, g: &Game, pid: usize) -> Vec<&'static str> {
        if !self.strategic_fuel_cards_feed_endgame
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return Vec::new();
        }
        let player = &g.players[pid];
        let usable = |card: &str| {
            let name = Name::new(card);
            player.policies.contains(&name) || g.policy_available(pid, name)
        };
        let stock = |res: Name| player.strategic_resources.get(&res).copied().unwrap_or(0.0);
        let mut cards = Vec::new();
        if usable("resource_management") {
            let alum = crate::name!("aluminum");
            let oil = crate::name!("oil");
            let alum_sources = Self::connected_strategic_sources(g, pid, alum);
            let oil_sources = Self::connected_strategic_sources(g, pid, oil);
            let space_active = player.techs.contains(&crate::name!("rocketry"))
                || g.player_city_ids(pid).iter().any(|cid| {
                    g.cities[cid]
                        .districts
                        .contains_key(crate::name!("spaceport"))
                });
            let needs_modern = (alum_sources > 0
                && (space_active || stock(alum) < MODERN_FUEL_STOCK_CEILING))
                || (oil_sources > 0 && stock(oil) < MODERN_FUEL_STOCK_CEILING);
            if needs_modern {
                cards.push("resource_management");
            }
        }
        if usable("drill_manuals") {
            let coal = crate::name!("coal");
            let niter = crate::name!("niter");
            let coal_sources = Self::connected_strategic_sources(g, pid, coal);
            let niter_sources = Self::connected_strategic_sources(g, pid, niter);
            let needs_industrial = (coal_sources > 0
                && stock(coal) < INDUSTRIAL_FUEL_STOCK_CEILING)
                || (niter_sources > 0 && stock(niter) < INDUSTRIAL_FUEL_STOCK_CEILING);
            if needs_industrial {
                cards.push("drill_manuals");
            }
        }
        cards
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    fn fuel_board() -> (Game, Pos) {
        let mut g = Game::new_full(2, 24, 16, 98_001, 300, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&s0].pos;
        let cid = g.found_city_for(0, center, None);
        let deposit = g.cities[&cid]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != center && !g.rules.is_water(&g.map.tiles[&p]))
            .unwrap();
        let tile = g.map.tiles.get_mut(&deposit).unwrap();
        tile.resource = Some(crate::name!("aluminum"));
        tile.improvement = Some(crate::name!("mine"));
        tile.pillaged = false;
        g.players[0].civics.insert(crate::name!("conservation"));
        g.players[0].techs.insert(crate::name!("radio"));
        g.players[0].techs.insert(crate::name!("rocketry"));
        g.board_written();
        (g, deposit)
    }

    #[test]
    fn strategic_fuel_cards_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("strategic-fuel-cards-feed-endgame", |ai| {
            ai.strategic_fuel_cards_feed_endgame
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.strategic_fuel_cards_feed_endgame);
    }

    #[test]
    fn promotes_resource_management_for_connected_aluminum_in_space_race() {
        let (mut g, deposit) = fuel_board();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off.strategic_fuel_cards_for_deck(&g, 0).is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_strategic_fuel_cards_feed_endgame();
        assert_eq!(
            on.strategic_fuel_cards_for_deck(&g, 0),
            vec!["resource_management"]
        );

        // Pillaged mine does not qualify.
        g.map.tiles.get_mut(&deposit).unwrap().pillaged = true;
        assert!(on.strategic_fuel_cards_for_deck(&g, 0).is_empty());
    }

    #[test]
    fn promotes_drill_manuals_when_coal_mine_is_low_and_skips_when_full() {
        let (mut g, deposit) = fuel_board();
        g.players[0].civics.insert(crate::name!("mercantilism"));
        let tile = g.map.tiles.get_mut(&deposit).unwrap();
        tile.resource = Some(crate::name!("coal"));
        tile.improvement = Some(crate::name!("mine"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 10.0);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_strategic_fuel_cards_feed_endgame();
        assert_eq!(
            on.strategic_fuel_cards_for_deck(&g, 0),
            vec!["drill_manuals"]
        );

        g.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 50.0);
        assert!(on.strategic_fuel_cards_for_deck(&g, 0).is_empty());
    }
}
