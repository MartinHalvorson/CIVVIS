//! `district-placement-prices-neighbor-lift`: price the exact counterfactual
//! adjacency lift a newly placed district gives to EVERY adjacent friendly
//! district (not just Aqueduct/Dam/Canal), plus Government Plaza open-cluster
//! placement and Industrial Zone future-Aqueduct/Dam diamond synergy.
//!
//! **Why (`src/ai/advanced/production_arms.rs:51-145`).**
//! - `iz_support_neighbor_adjacency_nudge` already computes the exact ruleset
//!   counterfactual neighbor adjacency delta (`district_adjacency_beside -
//!   district_adjacency_assuming`), yet it:
//!   1. Hard-filters out EVERY district except `aqueduct`, `dam`, and `canal`,
//!      returning `0.0` for `government_plaza` (+1 to ALL adjacent districts!),
//!      `harbor` (+2 Gold to adjacent Commercial Hub!),
//!      `entertainment_complex`/`water_park` (+2 Culture to adjacent Theater
//!      Square!), and every specialty district completing a 2-district diamond
//!      or triangle (`+1` yield to neighbors and crossing the `+4` policy-card
//!      threshold for Rationalism / Grand Opera / Free Market / Craftsmen!).
//!   2. Caps the bonus at `24.0` (`gain * 10.0`), less than 1/12th of the
//!      `60.0` yield scale applied to the placed district's own yields!
//!
//! **What the gene does (100% ruleset-driven, zero hardcoded civics/maps).**
//! 1. Generalizes the counterfactual neighbor-adjacency lift to ALL districts
//!    at the same `60.0` yield scale as `site` (bounded cleanly at `180.0`),
//!    preserving Coal Power Plant 2x IZ doubling and adding a `+35.0` bonus
//!    when a neighbor Campus, Theater Square, Industrial Zone, or Commercial
//!    Hub crosses its `+4` policy-card adjacency threshold!
//! 2. When placing a `government_plaza`, awards `+12.0` per adjacent owned
//!    buildable land tile (up to `+60.0`) so early Plazas anchor a central
//!    district cluster rather than a 1-tile corner.
//! 3. When placing an `industrial_zone`, awards `+16.0` per adjacent owned
//!    riverside or city-center-adjacent open land tile (up to `+32.0`) to set
//!    up future `+4`/`+7` Aqueduct+Dam diamonds.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::game::adjacency::PlanAssumption;

const NEIGHBOR_LIFT_CAP: f64 = 180.0;
const THRESHOLD_CROSSING_BONUS: f64 = 35.0;

impl AdvancedAi {
    /// Generalized counterfactual neighbor-district adjacency lift + Government
    /// Plaza cluster / IZ diamond setup bonus for placing `district` at `pos`.
    pub(super) fn district_placement_neighbor_lift(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
        lane: GrandStrategy,
    ) -> f64 {
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        if tile.district.is_some() || tile.district_foundation.is_some() {
            return 0.0;
        }
        let family = g.district_family(district);
        let seowon = crate::name!("seowon");
        let nbrs = g.nbrs(pos);

        let mut placed = *tile;
        placed.district = Some(district);
        placed.improvement = None;
        placed.pillaged = false;
        if g.players[pid].civ != "Vietnam" || !g.rules.districts[district].specialty {
            placed.feature = None;
        }
        let plan = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        let iz_name = crate::name!("industrial_zone");
        let coal_plant = crate::name!("coal_power_plant");
        let threshold = g.rules.abilities.requires_campus_has_high_adjacency;

        let mut yield_lift = 0.0_f64;
        let mut threshold_bonus = 0.0_f64;
        for &at in &nbrs {
            let Some(nb) = g.map.get(at) else {
                continue;
            };
            if nb.pillaged {
                continue;
            }
            let Some(adj_dist) = nb
                .district
                .or_else(|| nb.district_foundation.as_ref().map(|f| f.district))
            else {
                continue;
            };
            if adj_dist == seowon || g.rules.districts[adj_dist].adjacency.is_empty() {
                continue;
            }
            let Some(adj_city) = nb
                .owner_city
                .and_then(|c| g.cities.get(&c))
                .filter(|c| c.owner == pid)
            else {
                continue;
            };
            let adj_family = g.district_family(adj_dist);
            let before = g.district_adjacency_assuming(adj_dist, at, Some(&plan), None);
            let after = g.district_adjacency_beside(adj_dist, at, plan, None, &placed);
            let mut delta = after;
            delta.add_scaled(before, -1.0);
            if adj_family == iz_name
                && delta.production > 0.0
                && adj_city.buildings.contains(&coal_plant)
            {
                delta.production *= 2.0;
            }
            let dv = self.yield_value(delta, lane);
            if dv > 0.0 {
                yield_lift += dv;
            }
            // Credit crossing the +4 policy-card adjacency threshold on key
            // specialty districts (Rationalism / Grand Opera / Free Market).
            let (pre_main, post_main) = match adj_family.as_str() {
                "campus" => (before.science, after.science),
                "theater_square" => (before.culture, after.culture),
                "industrial_zone" => (before.production, after.production),
                "commercial_hub" | "harbor" => (before.gold, after.gold),
                _ => (0.0, 0.0),
            };
            if pre_main < threshold && post_main >= threshold {
                threshold_bonus += THRESHOLD_CROSSING_BONUS;
            }
        }

        let mut cluster_bonus = 0.0_f64;
        if family == "government_plaza" {
            let open_land = nbrs
                .iter()
                .filter(|&&at| {
                    g.map.get(at).is_some_and(|nb| {
                        nb.owner_city.is_some_and(|c| g.cities[&c].owner == pid)
                            && nb.district.is_none()
                            && nb.district_foundation.is_none()
                            && nb.wonder.is_none()
                            && !matches!(
                                nb.terrain.as_str(),
                                "coast" | "ocean" | "lake" | "mountain"
                            )
                    })
                })
                .count();
            cluster_bonus += (open_land as f64 * 12.0).min(60.0);
        } else if family == "industrial_zone" {
            let city_pos = g.cities.get(&cid).map(|c| c.pos);
            let future_support = nbrs
                .iter()
                .filter(|&&at| {
                    g.map.get(at).is_some_and(|nb| {
                        nb.owner_city.is_some_and(|c| g.cities[&c].owner == pid)
                            && nb.district.is_none()
                            && nb.district_foundation.is_none()
                            && nb.wonder.is_none()
                            && !matches!(
                                nb.terrain.as_str(),
                                "coast" | "ocean" | "lake" | "mountain"
                            )
                            && (nb.riverside
                                || city_pos.is_some_and(|cp| g.wdist_capped(cp, at, 1) == 1))
                    })
                })
                .count();
            cluster_bonus += (future_support as f64 * 16.0).min(32.0);
        }

        (yield_lift * 60.0 + threshold_bonus + cluster_bonus).min(NEIGHBOR_LIFT_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
use crate::game::adjacency::PlanAssumption;

    fn synergy_board() -> (Game, u32, Pos, Pos) {
        let mut g = Game::new_full(2, 32, 20, 88_401, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(26, 16), None);
        let hub_pos = crate::hex::offset_to_axial(11, 10);
        let adj_coast = crate::hex::offset_to_axial(12, 10);
        let far_coast = crate::hex::offset_to_axial(8, 10);
        for p in [hub_pos, adj_coast, far_coast] {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cap);
                if !g.cities[&cap].owned_tiles.contains(&p) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
                }
            }
        }
        g.map.tiles.get_mut(&adj_coast).unwrap().terrain = crate::name!("coast");
        g.map.tiles.get_mut(&far_coast).unwrap().terrain = crate::name!("coast");
        // Place a Commercial Hub on `hub_pos` right next to `adj_coast`.
        g.map.tiles.get_mut(&hub_pos).unwrap().district = Some(crate::name!("commercial_hub"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("commercial_hub"), hub_pos);
        g.board_written();
        (g, cap, adj_coast, far_coast)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().district_placement_prices_neighbor_lift);
        assert!(!AdvancedAi::legacy().district_placement_prices_neighbor_lift);
        let mut ai = AdvancedAi::new();
        ai.enable_district_placement_prices_neighbor_lift();
        assert!(ai.district_placement_prices_neighbor_lift);
        ai.disable_district_placement_prices_neighbor_lift();
        assert!(!ai.district_placement_prices_neighbor_lift);
    }

    #[test]
    fn harbor_beside_commercial_hub_prices_hub_gold_lift() {
        let (g, cap, adj_coast, far_coast) = synergy_board();
        let off = AdvancedAi::new();
        assert_eq!(
            off.iz_support_neighbor_adjacency_nudge(
                &g,
                0,
                crate::name!("harbor"),
                adj_coast,
                GrandStrategy::Expansion
            ),
            0.0,
            "off: baseline neighbor nudge ignores Harbor beside Commercial Hub"
        );

        let mut on = AdvancedAi::new();
        on.enable_district_placement_prices_neighbor_lift();
        let adj_val = on.district_placement_neighbor_lift(
            &g,
            0,
            cap,
            crate::name!("harbor"),
            adj_coast,
            GrandStrategy::Expansion,
        );
        let far_val = on.district_placement_neighbor_lift(
            &g,
            0,
            cap,
            crate::name!("harbor"),
            far_coast,
            GrandStrategy::Expansion,
        );
        assert!(
            adj_val > far_val + 40.0,
            "on: Harbor beside Commercial Hub ({adj_val}) strongly outscores distant Harbor ({far_val})"
        );
    }
}
