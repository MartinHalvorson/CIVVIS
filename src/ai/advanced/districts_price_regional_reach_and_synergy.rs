//! `districts-price-regional-reach-and-synergy`: price regional 6/9-tile city
//! coverage and future district-cluster synergies when placing Industrial
//! Zones, Entertainment Complexes, Water Parks, Commercial Hubs, and Harbors.
//!
//! Why:
//! - In `src/ai/advanced/production_arms.rs`, `district_production_value`
//!   scores candidate plots only by their immediate `g.district_yields` plus a
//!   small neighbor nudge for existing support districts. It assigns `0.0` to:
//!   1. **Regional Factory / Power Plant / Zoo / Stadium / Aquarium coverage**:
//!      placing an Industrial Zone (6-tile range), Entertainment Complex
//!      (6-tile range), or Water Park (9-tile range) on the inner edge of a
//!      city reaches 3-5 own cities instead of 1, multiplying regional
//!      Production and Amenities empire-wide.
//!   2. **Future Aqueduct / Dam / Hansa / Mine / Quarry Industrial Zone
//!      pockets**: an Industrial Zone placed beside legal Aqueduct/Dam/Hill
//!      ground compounds into +4..+7 adjacency (+8..+14 with Coal Power Plant).
//!   3. **Commercial Hub + Harbor + River triangles**: pairing a Commercial
//!      Hub beside a Harbor (or legal coastal Harbor plot) and River yields
//!      +4..+5 base adjacency (doubled under Town Charters / Free Inquiry).
//!
//! Uses only own cities, own tiles, and standard Civ VI placement/regional
//! rules. Opt-in gene `districts-price-regional-reach-and-synergy`, off by
//! default, `self.plays_planning_rules()` gated.

use super::*;

impl AdvancedAi {
    /// Count other own cities within `range` of `pos` that are not already
    /// covered within `range` by another standing or queued district of
    /// `family`, returning `(uncovered_cities, uncovered_short_cities, already_covered)`.
    fn regional_district_coverage(
        g: &Game,
        pid: usize,
        cid: u32,
        family: &str,
        pos: Pos,
        range: i32,
    ) -> (usize, usize, usize) {
        let mut existing_centers: Vec<Pos> = Vec::new();
        for other_cid in g.player_city_ids(pid) {
            if other_cid == cid {
                continue;
            }
            let other = &g.cities[&other_cid];
            for (&d, &dpos) in &other.districts {
                if g.district_family(d) == family {
                    existing_centers.push(dpos);
                }
            }
            if let Some(Item::District {
                district,
                pos: qpos,
            }) = other.queue.first()
            {
                if g.district_family(*district) == family {
                    existing_centers.push(*qpos);
                }
            }
        }

        let mut uncovered = 0usize;
        let mut uncovered_short = 0usize;
        let mut already_covered = 0usize;
        for other_cid in g.player_city_ids(pid) {
            if other_cid == cid {
                continue;
            }
            let other = &g.cities[&other_cid];
            if g.wdist(pos, other.pos) > range {
                continue;
            }
            let covered = existing_centers
                .iter()
                .any(|&center| g.wdist(center, other.pos) <= range);
            if covered {
                already_covered += 1;
            } else {
                uncovered += 1;
                if g.city_amenity_surplus(other) <= 0 {
                    uncovered_short += 1;
                }
            }
        }
        (uncovered, uncovered_short, already_covered)
    }

    /// Additive site score inside `production_arms.rs::district_production_value`
    /// for regional city reach and future district-cluster synergy. Returns
    /// `0.0` when the gene is off or for non-regional/non-synergy families.
    pub(super) fn district_regional_reach_and_synergy_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        family: &str,
        pos: Pos,
    ) -> f64 {
        if !self.districts_price_regional_reach_and_synergy || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let mut bonus = 0.0_f64;

        match family {
            "industrial_zone" => {
                // 6-tile regional Factory + Power Plant reach.
                let (uncovered, _, covered) =
                    Self::regional_district_coverage(g, pid, cid, "industrial_zone", pos, 6);
                bonus += (uncovered as f64) * 38.0 + (covered as f64) * 8.0;

                // Future Aqueduct, Dam, Hansa Commercial Hub, and Mine/Quarry pockets.
                let mut aqueduct_or_dam_pockets = 0u32;
                let mut hill_or_quarry_neighbors = 0u32;
                let mut hansa_hub_pockets = 0u32;
                let is_hansa = district == "hansa";
                for npos in g.nbrs(pos) {
                    let Some(nt) = g.map.get(npos) else {
                        continue;
                    };
                    if g.rules.is_water(nt) || nt.terrain == "mountain" || nt.wonder.is_some() {
                        continue;
                    }
                    let own_tile = nt
                        .owner_city
                        .is_some_and(|oc| g.cities.get(&oc).is_some_and(|c| c.owner == pid));
                    if nt.district.is_none() && nt.district_foundation.is_none() && own_tile {
                        // Legal Dam floodplain pocket.
                        let is_floodplain = nt
                            .feature
                            .is_some_and(|f| f.as_str().contains("floodplains"));
                        // Legal Aqueduct pocket adjacent to city center with fresh water or mountain.
                        let beside_city = g.wdist(npos, city.pos) == 1;
                        let aqueduct_source = beside_city
                            && (nt.river_edges.iter().any(|&r| r)
                                || g.nbrs(npos).into_iter().any(|nn| {
                                    g.map.get(nn).is_some_and(|nnt| {
                                        nnt.terrain == "mountain" || nnt.terrain == "lake"
                                    })
                                }));
                        if is_floodplain || aqueduct_source {
                            aqueduct_or_dam_pockets += 1;
                        }
                        if is_hansa && nt.owner_city == Some(cid) {
                            hansa_hub_pockets += 1;
                        }
                    }
                    if nt.hills
                        || nt
                            .resource
                            .is_some_and(|r| matches!(r.as_str(), "stone" | "marble" | "gypsum"))
                    {
                        hill_or_quarry_neighbors += 1;
                    }
                }
                bonus += (aqueduct_or_dam_pockets.min(2) as f64) * 26.0;
                bonus += (hill_or_quarry_neighbors.min(4) as f64) * 7.5;
                if is_hansa {
                    bonus += (hansa_hub_pockets.min(2) as f64) * 24.0;
                }
            }
            "entertainment_complex" | "water_park" => {
                let range = if family == "water_park" { 9 } else { 6 };
                let (uncovered, uncovered_short, covered) =
                    Self::regional_district_coverage(g, pid, cid, family, pos, range);
                bonus += (uncovered as f64) * 40.0
                    + (uncovered_short as f64) * 18.0
                    + (covered as f64) * 6.0;
            }
            "commercial_hub" => {
                let has_harbor_neighbor = g.nbrs(pos).into_iter().any(|npos| {
                    g.map.get(npos).is_some_and(|nt| {
                        nt.district
                            .is_some_and(|d| g.district_family(d) == "harbor")
                            || (nt.terrain == "coast"
                                && nt.owner_city == Some(cid)
                                && g.wdist(npos, city.pos) <= 3)
                    })
                });
                if has_harbor_neighbor {
                    let on_river = g
                        .map
                        .get(pos)
                        .is_some_and(|t| t.river_edges.iter().any(|&r| r));
                    bonus += if on_river { 36.0 } else { 22.0 };
                }
            }
            "harbor" => {
                let has_hub_neighbor = g.nbrs(pos).into_iter().any(|npos| {
                    g.map.get(npos).is_some_and(|nt| {
                        nt.district
                            .is_some_and(|d| g.district_family(d) == "commercial_hub")
                            || (!g.rules.is_water(nt)
                                && nt.terrain != "mountain"
                                && nt.district.is_none()
                                && nt.owner_city == Some(cid)
                                && nt.river_edges.iter().any(|&r| r))
                    })
                });
                if has_hub_neighbor {
                    bonus += 20.0;
                }
            }
            _ => {}
        }

        bonus
    }
}

#[cfg(test)]
mod tests;
