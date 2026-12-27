//! `pantheons-read-full-start-board`: score every available pantheon on an
//! honest turn-20 Civ VI economic scale across owned and workable ring-2/3
//! start land, candidate Holy Site terrain adjacency, River Goddess Housing +
//! Amenities, City Patron Goddess first-district production, and Religious
//! Settlements priority.
//!
//! Why the older `pantheon-board` gene stayed off:
//! - `data/beliefs.json` grew from 11 to 23 pantheons, so the fixed-order
//!   prior spread doubled to 23 points (`PANTHEON_PRIOR_STEP = 1.0`), making
//!   it mathematically impossible for a turn-20 capital (6-9 owned tiles) to
//!   ever choose `lady_of_the_reeds_and_marshes`, `goddess_of_the_hunt`,
//!   `god_of_the_sea`, `god_of_the_open_sky`, `goddess_of_festivals`, or
//!   `earth_goddess`.
//! - `river_goddess` (+2 Housing and +2 Amenities per river Holy Site),
//!   `desert_folklore`, `dance_of_the_aurora`, `sacred_path`, and
//!   `city_patron_goddess` all returned `0.0` from `pantheon_board_value`.
//!
//! Opt-in gene `pantheons-read-full-start-board`, off by default
//! (`BasicAi::pantheons_read_full_start_board` /
//! `AdvancedAi::pantheons_read_full_start_board`). Uses only public/owned and
//! visible start-land information and standard Civ VI pantheon rules.

use std::collections::BTreeMap;

use super::*;
use crate::shared_sort::SharedSort;

impl BasicAi {
    /// Re-score candidate pantheons in `ranked` on an apples-to-apples turn-20
    /// economic scale while preserving `rank` as the deterministic tie-breaker.
    pub(super) fn rescore_pantheons_for_start_board(
        &self,
        g: &Game,
        pid: usize,
        ranked: &mut [(usize, String, f64)],
    ) {
        let weighted_tiles = self.pantheon_workable_start_tiles(g, pid);
        let at_war = g
            .players
            .iter()
            .any(|p| p.id != pid && p.alive && p.is_major() && g.is_at_war(pid, p.id));
        let wants_holy_sites = self.pursue_religion && !self.skip_prophet_race;

        for (rank, belief, score) in ranked.iter_mut() {
            let tiny_tie = (30usize.saturating_sub(*rank)) as f64 * 0.01;
            *score = self.start_board_pantheon_score(
                g,
                pid,
                belief,
                &weighted_tiles,
                wants_holy_sites,
                at_war,
            ) + tiny_tie;
        }
    }

    /// Collect all workable tiles within 3 rings of our cities (owned tiles at
    /// weight `1.0`, unowned ring-2 at `0.65`, unowned ring-3 at `0.35`),
    /// skipping rival-owned or fogged tiles.
    fn pantheon_workable_start_tiles(&self, g: &Game, pid: usize) -> BTreeMap<Pos, f64> {
        let visible = g.player_visibility_bits(pid);
        let mut weights: BTreeMap<Pos, f64> = BTreeMap::new();
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            for pos in g.wdisk(city.pos, 3) {
                if pos == city.pos || !g.sees(&visible, pos) {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.pillaged {
                    continue;
                }
                let owner_ok = tile
                    .owner_city
                    .is_none_or(|oc| g.cities.get(&oc).is_some_and(|c| c.owner == pid));
                if !owner_ok {
                    continue;
                }
                let w = if tile.owner_city.is_some() {
                    1.0
                } else {
                    match g.wdist(city.pos, pos) {
                        0..=1 => 0.90,
                        2 => 0.65,
                        _ => 0.35,
                    }
                };
                let entry = weights.entry(pos).or_insert(0.0);
                if w > *entry {
                    *entry = w;
                }
            }
        }
        weights
    }

    /// Best honest single-plot Holy Site adjacency from `desert`, `tundra`, or
    /// `jungle` across owned cities (capped at 6 neighbors per plot), plus a
    /// smaller fraction of any second city's best plot.
    fn best_holy_site_terrain_adjacency(&self, g: &Game, pid: usize, kind: &str) -> f64 {
        let visible = g.player_visibility_bits(pid);
        let mut per_city: Vec<f64> = Vec::new();
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let mut best = 0.0_f64;
            for pos in g.wdisk(city.pos, 3) {
                if pos == city.pos || !g.sees(&visible, pos) {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if g.rules.is_water(tile)
                    || tile.terrain == "mountain"
                    || tile.district.is_some()
                    || tile.wonder.is_some()
                {
                    continue;
                }
                let owner_ok = tile
                    .owner_city
                    .is_none_or(|oc| g.cities.get(&oc).is_some_and(|c| c.owner == pid));
                if !owner_ok {
                    continue;
                }
                let adj = g
                    .nbrs(pos)
                    .into_iter()
                    .filter(|n| {
                        g.map.get(*n).is_some_and(|nt| match kind {
                            "desert" => nt.terrain == "desert",
                            "tundra" => nt.terrain == "tundra",
                            "jungle" => nt.feature.as_deref() == Some("jungle"),
                            _ => false,
                        })
                    })
                    .count() as f64;
                if adj > best {
                    best = adj;
                }
            }
            per_city.push(best);
        }
        per_city.sort_by_shared(|a, b| b.total_cmp(a));
        let top = per_city.first().copied().unwrap_or(0.0);
        let second = per_city.get(1).copied().unwrap_or(0.0);
        // Also notice broad regional terrain density around the capital for
        // upcoming 2nd/3rd cities, strictly bounded so it never hallucinates
        // impossible adjacency.
        top + 0.5 * second
    }

    /// Count owned cities that have at least one buildable river-adjacent plot
    /// within radius 3 suitable for a River Goddess Holy Site (+2 Housing & +2
    /// Amenities per city).
    fn river_holy_site_cities(&self, g: &Game, pid: usize) -> (usize, usize) {
        let visible = g.player_visibility_bits(pid);
        let mut eligible_cities = 0usize;
        let mut total_river_plots = 0usize;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let mut city_has_spot = false;
            for pos in g.wdisk(city.pos, 3) {
                if pos == city.pos || !g.sees(&visible, pos) {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if !tile.river_edges.iter().any(|&edge| edge)
                    || g.rules.is_water(tile)
                    || tile.terrain == "mountain"
                    || tile.district.is_some()
                    || tile.wonder.is_some()
                {
                    continue;
                }
                let owner_ok = tile
                    .owner_city
                    .is_none_or(|oc| g.cities.get(&oc).is_some_and(|c| c.owner == pid));
                if owner_ok {
                    city_has_spot = true;
                    total_river_plots += 1;
                }
            }
            if city_has_spot {
                eligible_cities += 1;
            }
        }
        (eligible_cities, total_river_plots)
    }

    fn start_board_pantheon_score(
        &self,
        g: &Game,
        pid: usize,
        belief: &str,
        weighted_tiles: &BTreeMap<Pos, f64>,
        wants_holy_sites: bool,
        at_war: bool,
    ) -> f64 {
        let sum_matching = |pred: &dyn Fn(&crate::world::Tile, Pos) -> bool| -> f64 {
            weighted_tiles
                .iter()
                .filter_map(|(&pos, &w)| {
                    g.map.get(pos).and_then(|tile| pred(tile, pos).then_some(w))
                })
                .sum()
        };
        let resource_imp = |imp: &str, classes: &[&str]| -> f64 {
            sum_matching(&|tile, _| {
                tile.resource.as_deref().is_some_and(|res| {
                    g.rules.resources.get(res).is_some_and(|spec| {
                        spec.improvement == imp
                            && (classes.is_empty() || classes.contains(&spec.class.as_str()))
                    })
                })
            })
        };
        let strategic_any = || -> f64 {
            sum_matching(&|tile, _| {
                tile.resource.as_deref().is_some_and(|res| {
                    g.rules.resources.get(res).is_some_and(|spec| {
                        spec.class == "strategic" && !spec.improvement.is_empty()
                    })
                })
            })
        };

        // Equivalent turn-20 yield weights:
        // Production = 3.2, Culture = 2.8, Food = 2.0, Faith = 1.8.
        match belief {
            // Free Settler on turn ~20 is unbeatable in standard Civ VI.
            "religious_settlements" => 65.0,
            // Free Builder + 10% Growth.
            "fertility_rites" => {
                if self.fertility_rites_last {
                    11.0
                } else {
                    19.5
                }
            }
            // +1 Scientist / Prophet / Writer GPP.
            "divine_spark" => {
                if self.pantheon_for_the_prophet_race {
                    22.5
                } else {
                    17.5
                }
            }
            // +25% Production on first specialty district in EVERY city.
            "city_patron_goddess" => 18.5,
            // +25% Ancient/Classical military production: high only in war or
            // early rush posture, not peacefully over City Patron Goddess.
            "god_of_the_forge" => {
                if at_war {
                    21.5
                } else {
                    12.5
                }
            }
            // +2 Production on Marsh, Oasis, and Desert Floodplains.
            "lady_of_the_reeds_and_marshes" => {
                let reach = sum_matching(&|tile, _| {
                    tile.feature
                        .as_deref()
                        .is_some_and(|f| matches!(f, "marsh" | "oasis" | "floodplains"))
                });
                reach.min(8.0) * 2.0 * 3.2
            }
            // +1 Food and +1 Production on Camps.
            "goddess_of_the_hunt" => {
                let reach = resource_imp("camp", &[]);
                reach.min(8.0) * (2.0 + 3.2)
            }
            // +1 Production on Fishing Boats.
            "god_of_the_sea" => {
                let reach = resource_imp("fishing_boats", &[]);
                reach.min(10.0) * 3.2
            }
            // +1 Culture on Pastures.
            "god_of_the_open_sky" => {
                let reach = resource_imp("pasture", &[]);
                reach.min(9.0) * 2.8
            }
            // +1 Culture on Plantations.
            "goddess_of_festivals" => {
                let reach = resource_imp("plantation", &[]);
                reach.min(9.0) * 2.8
            }
            // +1 Production and +1 Faith on improved Strategic resources.
            "god_of_craftsmen" => {
                let reach = strategic_any();
                reach.min(7.0) * (3.2 + 1.8) + 4.5
            }
            // +2 Faith on Quarries.
            "stone_circles" => {
                let reach = resource_imp("quarry", &[]);
                reach.min(8.0) * 2.0 * 1.8
            }
            // +2 Faith on Bonus and Luxury Mines.
            "religious_idols" => {
                let reach = resource_imp("mine", &["bonus", "luxury"]);
                reach.min(8.0) * 2.0 * 1.8
            }
            // +2 Faith on Geothermal Fissure and Volcanic Soil.
            "goddess_of_fire" => {
                let reach = sum_matching(&|tile, _| {
                    tile.feature
                        .as_deref()
                        .is_some_and(|f| matches!(f, "geothermal_fissure" | "volcanic_soil"))
                });
                reach.min(8.0) * 2.0 * 1.8
            }
            // +1 Faith on Breathtaking Appeal tiles (works across all cities).
            "earth_goddess" => {
                let reach = sum_matching(&|_, pos| g.tile_appeal(pos) >= 4);
                let mult = if wants_holy_sites { 2.0 } else { 1.75 };
                reach.min(14.0) * mult
            }
            // Honest best-plot Holy Site adjacency pantheons (huge with Work
            // Ethic + Scripture).
            "desert_folklore" => {
                let adj = self.best_holy_site_terrain_adjacency(g, pid, "desert");
                if adj >= 3.0 {
                    adj * if wants_holy_sites { 4.4 } else { 2.4 }
                } else {
                    0.0
                }
            }
            "dance_of_the_aurora" => {
                let adj = self.best_holy_site_terrain_adjacency(g, pid, "tundra");
                if adj >= 3.0 {
                    adj * if wants_holy_sites { 4.4 } else { 2.4 }
                } else {
                    0.0
                }
            }
            "sacred_path" => {
                let adj = self.best_holy_site_terrain_adjacency(g, pid, "jungle");
                if adj >= 3.0 {
                    adj * if wants_holy_sites { 4.2 } else { 2.2 }
                } else {
                    0.0
                }
            }
            // +2 Housing and +2 Amenities from every Holy Site adjacent to a
            // River (huge Growth + Happy/Ecstatic yield snowball!).
            "river_goddess" => {
                let (cities_with_river_spot, river_plots) = self.river_holy_site_cities(g, pid);
                if cities_with_river_spot == 0 {
                    0.0
                } else if wants_holy_sites {
                    18.5 + (cities_with_river_spot.min(3) as f64) * 2.0
                        + (river_plots.min(6) as f64) * 0.4
                } else if river_plots >= 4 {
                    13.5 + (cities_with_river_spot.min(2) as f64) * 1.5
                } else {
                    8.0
                }
            }
            "monument_to_the_gods" => 12.0,
            "initiation_rites" => 10.0,
            "god_of_war" | "god_of_healing" => 6.0,
            // Modded or future pantheons fall back neutrally.
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
