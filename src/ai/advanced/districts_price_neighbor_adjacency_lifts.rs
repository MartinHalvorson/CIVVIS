//! `districts-price-neighbor-adjacency-lifts`: price exact Civ VI engine
//! neighbor-district adjacency lifts, `+4` policy threshold crossings, and
//! Government Plaza open-ring hub placements across all non-IZ-support
//! districts.
//!
//! Why:
//! - `production_arms.rs::iz_support_neighbor_adjacency_nudge` only evaluates
//!   `aqueduct | dam | canal`, returning `0.0` for every other district.
//! - `seowon_protection.rs` only subtracts negative Seowon adjacency loss,
//!   never crediting positive neighbor lifts.
//! - `Game::producible_items` only exposes the top 2 sites ranked by the
//!   district's OWN adjacency yield — leaving zero-yield districts like
//!   Government Plaza and Entertainment Complex blind to adjacent specialty
//!   districts and Theater Squares.
//!
//! What this gene does (opt-in, `self.plays_planning_rules()` gated):
//! 1. Uses `Game::district_adjacency_assuming` + `Game::district_adjacency_beside`
//!    (zero-clone, rules-exact) to value positive adjacency lifted on adjacent
//!    own districts and foundations (Government Plaza `+1` to all neighbors,
//!    Entertainment Complex / Water Park `+2` to Theater Square, Harbor <->
//!    Commercial Hub `+2` Gold + Shipyard Production, Commercial Hub -> Hansa
//!    `+2` Production, minor `+0.5/+1` district-pair / Meiji triangles).
//! 2. Credits crossing the `+4` raw-adjacency policy threshold (`Rationalism`,
//!    `Grand Opera`, `Free Market`, `Simultaneum`) on adjacent Campuses,
//!    Theater Squares, Commercial Hubs, and Holy Sites.
//! 3. Credits Government Plaza sites touching open own buildable tiles so the
//!    Plaza anchors a multi-district hub rather than a dead edge.
//! 4. Admits the best neighbor-synergy site per offered district into
//!    `advanced_production`'s candidate menu alongside `seowon_protection_expand_menu`.

use super::*;
use crate::game::adjacency::PlanAssumption;
use std::collections::BTreeSet;

const MAX_NEIGHBOR_LIFT_BONUS: f64 = 220.0;

impl AdvancedAi {
    /// Positive neighbor-district adjacency lift, `+4` policy threshold
    /// crossing, and Government Plaza open-ring hub bonus for placing
    /// `district` at `pos`. Returns `0.0` when the gene is off, when
    /// `!self.plays_planning_rules()`, or for `aqueduct | dam | canal` (which
    /// `iz_support_neighbor_adjacency_nudge` already handles).
    pub(super) fn neighbor_adjacency_lift_bonus(
        &self,
        g: &Game,
        pid: usize,
        district: Name,
        pos: Pos,
        lane: GrandStrategy,
    ) -> f64 {
        if !self.districts_price_neighbor_adjacency_lifts || !self.plays_planning_rules() {
            return 0.0;
        }
        let family = g.district_family(district);
        if matches!(family.as_str(), "aqueduct" | "dam" | "canal") {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        // An existing foundation has already committed its plot.
        if tile.district.is_some() || tile.district_foundation.is_some() {
            return 0.0;
        }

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
        let seowon = crate::name!("seowon");
        let iz_name = crate::name!("industrial_zone");
        let harbor_name = crate::name!("harbor");
        let coal_plant = crate::name!("coal_power_plant");
        let shipyard = crate::name!("shipyard");

        let mut bonus = 0.0_f64;

        for at in nbrs {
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
                .and_then(|cid| g.cities.get(&cid))
                .filter(|c| c.owner == pid)
            else {
                continue;
            };
            let adj_family = g.district_family(adj_dist);
            let check_threshold = matches!(
                adj_family.as_str(),
                "campus" | "theater_square" | "commercial_hub" | "holy_site"
            );
            let mut before_sources = Vec::new();
            let mut after_sources = Vec::new();
            let before = g.district_adjacency_assuming(
                adj_dist,
                at,
                Some(&plan),
                check_threshold.then_some(&mut before_sources),
            );
            let after = g.district_adjacency_beside(
                adj_dist,
                at,
                plan,
                check_threshold.then_some(&mut after_sources),
                &placed,
            );
            let mut delta = Yields {
                food: (after.food - before.food).max(0.0),
                production: (after.production - before.production).max(0.0),
                gold: (after.gold - before.gold).max(0.0),
                science: (after.science - before.science).max(0.0),
                culture: (after.culture - before.culture).max(0.0),
                faith: (after.faith - before.faith).max(0.0),
            };
            if adj_family == iz_name && delta.production > 0.0 {
                let plant_mult = if adj_city.buildings.contains(&coal_plant) {
                    1.75
                } else {
                    1.35
                };
                delta.production *= plant_mult;
            }
            if adj_family == harbor_name && delta.gold > 0.0 {
                let ship_factor = if adj_city.buildings.contains(&shipyard) {
                    1.0
                } else {
                    0.5
                };
                delta.production += delta.gold * ship_factor;
            }
            let neighbor_lane = self.campus_pricing_lane(adj_family.as_str(), lane);
            let lift_value = self.yield_value(delta, neighbor_lane);
            if lift_value > 0.0 {
                bonus += lift_value * 52.0;
            }
            if check_threshold {
                let raw = |sources: &[crate::game::AdjacencySource]| -> f64 {
                    sources
                        .iter()
                        .filter(|s| s.source != "adjacency_bonus")
                        .map(|s| match adj_family.as_str() {
                            "campus" => s.yields.science,
                            "theater_square" => s.yields.culture,
                            "commercial_hub" => s.yields.gold,
                            "holy_site" => s.yields.faith,
                            _ => 0.0,
                        })
                        .sum()
                };
                let raw_before = raw(&before_sources);
                let raw_after = raw(&after_sources);
                if raw_before < 4.0 && raw_after >= 4.0 {
                    let has_building = adj_city.buildings.iter().any(|b| {
                        g.rules.buildings.get(b).is_some_and(|spec| {
                            spec.district
                                .is_some_and(|d| g.district_family(d) == adj_family)
                        })
                    });
                    bonus += if has_building { 68.0 } else { 42.0 };
                }
            }
        }

        // Government Plaza radiates +1 to every adjacent specialty district;
        // prefer central sites bordered by open buildable own tiles rather than
        // dead map edges.
        if family == "government_plaza" {
            let open_hub_tiles = nbrs
                .into_iter()
                .filter(|&at| {
                    g.map.get(at).is_some_and(|nt| {
                        nt.district.is_none()
                            && nt.district_foundation.is_none()
                            && nt.wonder.is_none()
                            && nt.terrain != "mountain"
                            && (!g.rules.is_water(nt) || nt.terrain == "coast")
                            && nt
                                .owner_city
                                .and_then(|oc| g.cities.get(&oc))
                                .is_some_and(|c| c.owner == pid)
                    })
                })
                .count()
                .min(4);
            bonus += open_hub_tiles as f64 * 14.0;
        }

        bonus.min(MAX_NEIGHBOR_LIFT_BONUS)
    }

    /// Admit the best neighbor-adjacency-lift site for each district kind
    /// already offered in `items`, so zero-yield districts (Government Plaza,
    /// Entertainment Complex, Water Park) and synergy partners (Harbor,
    /// Commercial Hub, specialty pairs) always see their strongest cluster plot.
    pub(super) fn neighbor_adjacency_expand_menu(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        items: &mut Vec<Item>,
        lane: GrandStrategy,
    ) {
        if !self.districts_price_neighbor_adjacency_lifts || !self.plays_planning_rules() {
            return;
        }
        let districts: BTreeSet<Name> = items
            .iter()
            .filter_map(|item| match item {
                Item::District { district, .. } => {
                    let family = g.district_family(*district);
                    (!matches!(family.as_str(), "aqueduct" | "dam" | "canal")).then_some(*district)
                }
                _ => None,
            })
            .collect();
        for district in districts {
            let mut best: Option<(f64, Pos)> = None;
            for pos in g.district_sites(cid, district) {
                let lift = self.neighbor_adjacency_lift_bonus(g, pid, district, pos, lane);
                if lift <= 0.0 {
                    continue;
                }
                let replace = best
                    .map(|(old_lift, old_pos)| {
                        lift > old_lift + 1e-9 || ((lift - old_lift).abs() < 1e-9 && pos < old_pos)
                    })
                    .unwrap_or(true);
                if replace {
                    best = Some((lift, pos));
                }
            }
            if let Some((_, pos)) = best {
                let candidate = Item::District { district, pos };
                if !items.contains(&candidate) && g.can_produce(pid, cid, &candidate) {
                    items.push(candidate);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
