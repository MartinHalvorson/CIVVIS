//! `settlements-price-inner-ring-and-aqueduct-water`: value high-impact
//! founding fundamentals directly tied to early Production, Housing, and
//! empire-wide Amenities when scoring settlement sites.
//!
//! Why:
//! - Empirical 288-map single-yield benchmarks show `+20% Production` (+23
//!   wins) and `+2 Housing/city` (+16 wins) are the two largest economic
//!   levers in Civ VI, alongside Amenities (`+10%` to all yields per band).
//! - In `settlement_value.rs`, `settlement_static_value_sharing_with` treats
//!   all luxuries identically regardless of whether our empire already owns
//!   that luxury, treats a dry site next to a Mountain/River (Aqueduct-viable
//!   for 6 Housing) the same as a dead 2-Housing dry plain, and under-weights
//!   turn-1 City Center 2+ Production (Plains Hills) and immediately workable
//!   Ring-1 high-Production tiles.
//!
//! Uses only own cities, explored map tiles, and standard Civ VI founding/
//! Aqueduct/Luxury rules. Opt-in
//! (`settlements_price_inner_ring_and_aqueduct_water = false`) and gated on
//! `self.plays_planning_rules()`.

use super::*;
use crate::world::Tile;
use std::collections::BTreeSet;

const MAX_SETTLEMENT_FUNDAMENTALS_BONUS: f64 = 42.0;

impl AdvancedAi {
    /// Additional static settlement score inside
    /// `settlement_static_value_sharing_with` for:
    /// 1. 2+ Production City Center (Plains Hills / production resource),
    /// 2. Immediately workable Ring-1 high-Production tiles (zero Gold cost),
    /// 3. Distinct new Luxuries unowned by our empire in Ring 1-2,
    /// 4. Aqueduct-viable Ring-1 Mountain/River/Lake/Oasis water for non-fresh
    ///    sites (`2 -> 6` or `3 -> 6` Housing).
    ///
    /// Returns `0.0` when the gene is off or `!self.plays_planning_rules()`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn inner_ring_and_aqueduct_site_bonus(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        fresh: bool,
        coastal: bool,
        center_idx: Option<usize>,
        positions_indexed: &[(Pos, usize)],
        map_tiles: &[Tile],
    ) -> f64 {
        if !self.settlements_price_inner_ring_and_aqueduct_water || !self.plays_planning_rules() {
            return 0.0;
        }
        let center_tile = match center_idx {
            Some(idx) => &map_tiles[idx],
            None => match g.map.get(pos) {
                Some(t) => t,
                None => return 0.0,
            },
        };

        let mut bonus = 0.0_f64;

        // 1. 2+ Production City Center (e.g. Plains Hills -> permanent +100%
        // turn-1 Production).
        let center_yields = Self::founding_yields(g, *center_tile, |t| g.rules.tile_yields(t));
        if center_yields.production >= 2.0 {
            bonus += 7.0;
        }

        // Gather already-owned empire Luxuries and whether Amenities are tight.
        let mut owned_luxuries: BTreeSet<Name> = BTreeSet::new();
        let mut amenity_tight = false;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if g.city_amenity_surplus(city) <= 0 {
                amenity_tight = true;
            }
            if let Some(res) = g.map.get(city.pos).and_then(|t| t.resource) {
                if g.rules
                    .resources
                    .get(&res)
                    .is_some_and(|spec| spec.class == "luxury")
                {
                    owned_luxuries.insert(res);
                }
            }
            for &opos in &city.owned_tiles {
                if let Some(ot) = g.map.get(opos) {
                    if let Some(res) = ot.resource {
                        if g.rules
                            .resources
                            .get(&res)
                            .is_some_and(|spec| spec.class == "luxury")
                        {
                            owned_luxuries.insert(res);
                        }
                    }
                }
            }
        }

        // 2 & 3. Ring-1 high-Production tiles + distinct NEW Luxuries in Ring 1-2.
        let mut ring1_prod_tiles = 0usize;
        let mut new_luxuries: BTreeSet<Name> = BTreeSet::new();
        let mut luxury_bonus = 0.0_f64;
        let mut aqueduct_viable = false;

        // Also check the City Center itself for an unowned Luxury (auto-connected on settle!).
        if let Some(res) = center_tile.resource {
            if !owned_luxuries.contains(&res)
                && g.rules
                    .resources
                    .get(&res)
                    .is_some_and(|spec| spec.class == "luxury")
                && new_luxuries.insert(res)
            {
                luxury_bonus += 13.0;
            }
        }

        for &(p, idx) in positions_indexed {
            let tile = &map_tiles[idx];
            let dist = g.wdist(pos, p);
            let unowned_or_ours = tile
                .owner_city
                .is_none_or(|oc| g.cities.get(&oc).is_some_and(|c| c.owner == pid));
            if !unowned_or_ours {
                continue;
            }

            if dist == 1 && tile.terrain != "mountain" && !g.rules.is_water(tile) {
                let y = g.rules.tile_yields(tile);
                if y.production >= 2.0 && y.food >= 1.0 {
                    ring1_prod_tiles += 1;
                }
                // 4. Aqueduct-viable Ring-1 land tile for non-fresh-water sites:
                // because `!fresh`, `pos` itself has no river edge, so any river
                // edge on `tile` or adjacent Mountain/Lake/Oasis is a legal
                // Aqueduct source (`2 -> 6` or `3 -> 6` Housing).
                if !fresh && !aqueduct_viable && tile.wonder.is_none() {
                    let has_river = tile.river_edges.iter().any(|&r| r);
                    let has_adj_source = has_river
                        || g.nbrs(p).into_iter().any(|nn| {
                            nn != pos
                                && g.map.get(nn).is_some_and(|nnt| {
                                    nnt.terrain == "mountain"
                                        || nnt.terrain == "lake"
                                        || nnt.feature == Some(crate::name!("oasis"))
                                })
                        });
                    if has_adj_source {
                        aqueduct_viable = true;
                    }
                }
            }

            if tile.owner_city.is_none() && new_luxuries.len() < 2 {
                if let Some(res) = tile.resource {
                    if !owned_luxuries.contains(&res)
                        && g.rules
                            .resources
                            .get(&res)
                            .is_some_and(|spec| spec.class == "luxury")
                        && new_luxuries.insert(res)
                    {
                        luxury_bonus += if dist <= 1 { 11.0 } else { 7.5 };
                    }
                }
            }
        }

        bonus += ring1_prod_tiles.min(3) as f64 * 3.5;
        bonus += luxury_bonus * if amenity_tight { 1.35 } else { 1.0 };
        if !fresh && aqueduct_viable {
            bonus += if coastal { 5.5 } else { 9.0 };
        }

        bonus.min(MAX_SETTLEMENT_FUNDAMENTALS_BONUS)
    }
}

#[cfg(test)]
mod tests;
