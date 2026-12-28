//! `naval-infrastructure-doubles-harbors`: promotes `naval_infrastructure`
//! (+100% Harbor adjacency) and its upgrade `economic_union` (+100% Commercial
//! Hub and Harbor adjacency) across all planning lanes when standing Harbors
//! and Shipyards turn Harbor adjacency into substantial empire Gold and
//! Production.
//!
//! **Why.** On coastal and Small Continents maps, a Shipyard converts a
//! Harbor's adjacency bonus directly into permanent city Production, so
//! `+100%` Harbor adjacency doubles **both** Gold and Production across every
//! Shipyard city. Stock `policies/deck.rs::plan_cards` omits
//! `naval_infrastructure` from every strategy and lists `economic_union` only
//! under `GrandStrategy::Expansion`.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). On planning seats:
//! - Sums raw unpillaged Harbor adjacency Gold (`src.source !=
//!   "adjacency_bonus"`) and counts standing Harbors and Shipyards across the
//!   empire.
//! - Promotes `economic_union` (when available) if combined Harbor +
//!   Commercial Hub adjacency is `>= 10.0`, OR if Harbor adjacency is `>= 6.0`
//!   with at least one Shipyard (or `>= 8.0` across `>= 2` Harbors).
//! - Otherwise promotes `naval_infrastructure` (when available) if Harbor
//!   adjacency is `>= 6.0` with at least one Shipyard, or `>= 8.0` across
//!   `>= 2` standing Harbors.

use super::*;

const HARBOR_SHIPYARD_ADJ_FLOOR: f64 = 6.0;
const HARBOR_GOLD_ONLY_ADJ_FLOOR: f64 = 8.0;
const ECONOMIC_UNION_COMBINED_ADJ_FLOOR: f64 = 10.0;

impl AdvancedAi {
    fn raw_gold_adjacency_for_family(g: &Game, cities: &[u32], family: &str) -> (usize, f64) {
        let mut count = 0usize;
        let mut total = 0.0;
        for &cid in cities {
            let city = &g.cities[&cid];
            if let Some((&d, &pos)) = city
                .districts
                .iter()
                .find(|(d, _)| g.district_family(**d) == family)
            {
                if g.map.get(pos).is_none_or(|t| !t.pillaged) {
                    count += 1;
                    total += g
                        .district_adjacency_sources(d, pos)
                        .into_iter()
                        .filter(|src| src.source != "adjacency_bonus")
                        .map(|src| src.yields.gold)
                        .sum::<f64>();
                }
            }
        }
        (count, total)
    }

    /// See the module: returns `"economic_union"` or `"naval_infrastructure"`
    /// when Harbor/Commercial Hub adjacency justifies the Economic slot. `None`
    /// while the gene is off.
    pub(super) fn naval_infrastructure_card_for_deck(
        &self,
        g: &Game,
        pid: usize,
        cities: &[u32],
    ) -> Option<&'static str> {
        if !self.naval_infrastructure_doubles_harbors
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return None;
        }
        let player = &g.players[pid];
        let usable = |card: &str| {
            let name = Name::new(card);
            player.policies.contains(&name) || g.policy_available(pid, name)
        };
        let (harbors, harbor_adj) = Self::raw_gold_adjacency_for_family(g, cities, "harbor");
        let shipyards = cities
            .iter()
            .filter(|cid| {
                g.cities[cid]
                    .buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, crate::name!("shipyard")))
            })
            .count();
        let harbor_pays = (shipyards >= 1 && harbor_adj >= HARBOR_SHIPYARD_ADJ_FLOOR)
            || (harbors >= 2 && harbor_adj >= HARBOR_GOLD_ONLY_ADJ_FLOOR);
        if usable("economic_union") {
            let (_, hub_adj) = Self::raw_gold_adjacency_for_family(g, cities, "commercial_hub");
            if harbor_pays || harbor_adj + hub_adj >= ECONOMIC_UNION_COMBINED_ADJ_FLOOR {
                return Some("economic_union");
            }
        }
        if harbor_pays && usable("naval_infrastructure") {
            return Some("naval_infrastructure");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    fn coastal_harbor_board() -> (Game, Vec<u32>) {
        let mut g = Game::new_full(2, 24, 16, 97_001, 300, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&s0].pos;
        let cid = g.found_city_for(0, center, None);
        // Make three adjacent tiles coast and place a Harbor adjacent to City Center (+2)
        // plus two coastal resources (+2) plus two adjacent districts (+2) -> >= 6 base Gold adj.
        let nbrs = g.nbrs(center);
        let harbor_pos = nbrs[0];
        let tile_h = g.map.tiles.get_mut(&harbor_pos).unwrap();
        tile_h.terrain = crate::name!("coast");
        tile_h.owner_city = Some(cid);
        tile_h.district = Some(crate::name!("harbor"));
        for &adj in g.nbrs(harbor_pos).iter().take(4) {
            if adj != center {
                let t = g.map.tiles.get_mut(&adj).unwrap();
                t.terrain = crate::name!("coast");
                t.resource = Some(crate::name!("fish"));
            }
        }
        let city = g.cities.get_mut(&cid).unwrap();
        if !city.owned_tiles.contains(&harbor_pos) {
            city.owned_tiles.push(harbor_pos);
        }
        city.districts.insert(crate::name!("harbor"), harbor_pos);
        city.buildings
            .extend([crate::name!("lighthouse"), crate::name!("shipyard")]);
        g.players[0].civics.insert(crate::name!("naval_tradition"));
        g.board_written();
        (g, vec![cid])
    }

    #[test]
    fn naval_infrastructure_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("naval-infrastructure-doubles-harbors", |ai| {
            ai.naval_infrastructure_doubles_harbors
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.naval_infrastructure_doubles_harbors);
    }

    #[test]
    fn promotes_naval_infrastructure_then_economic_union_on_shipyard_harbor() {
        let (mut g, cities) = coastal_harbor_board();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(off.naval_infrastructure_card_for_deck(&g, 0, &cities), None);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_naval_infrastructure_doubles_harbors();
        assert_eq!(
            on.naval_infrastructure_card_for_deck(&g, 0, &cities),
            Some("naval_infrastructure")
        );

        // Upgrades cleanly to Economic Union once Ideology unlocks.
        g.players[0].civics.insert(crate::name!("ideology"));
        assert_eq!(
            on.naval_infrastructure_card_for_deck(&g, 0, &cities),
            Some("economic_union")
        );
    }

    #[test]
    fn skips_when_harbor_is_pillaged_or_absent() {
        let (mut g, cities) = coastal_harbor_board();
        let hpos = *g.cities[&cities[0]]
            .districts
            .get(crate::name!("harbor"))
            .unwrap();
        g.map.tiles.get_mut(&hpos).unwrap().pillaged = true;
        g.board_written();

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_naval_infrastructure_doubles_harbors();
        assert_eq!(on.naval_infrastructure_card_for_deck(&g, 0, &cities), None);
    }
}
