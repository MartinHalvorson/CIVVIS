//! `aqueduct-site-prices-industry-and-amenity`: score Aqueduct (and Bath)
//! placement sites by Industrial Zone `+2` adjacency synergy, future IZ
//! triangle setup, Geothermal Fissure `+1` Amenity, neighbor specialty
//! district `+0.5` adjacency, and displaced-tile opportunity cost instead of
//! picking the arbitrary `.min()` hex coordinate.
//!
//! **Why (general Civ VI tournament mastery + `aqueduct_claims_the_capped_queue.rs` audit).**
//! - `capped_aqueduct_item` (`src/ai/advanced/aqueduct_claims_the_capped_queue.rs:100`)
//!   selects an Aqueduct's hex with `.min()` over `g.district_sites(cid, aqueduct)`,
//!   ignoring the map entirely.
//! - In Civilization VI Gathering Storm, Aqueduct placement is one of the
//!   highest-leverage spatial decisions in the game:
//!   - **+2 Production adjacency** to every adjacent Industrial Zone (own city
//!     or neighboring own city!) — which scales to **+4** with Coal Power Plant
//!     or Craftsmen and **+8 Production/turn** with both.
//!   - **+1 permanent Amenity** when adjacent to a Geothermal Fissure (helping
//!     lift the city to Happy `+10%` or Ecstatic `+20%` non-food yields).
//!   - **+0.5 minor adjacency** to every adjacent specialty district.
//!   - Avoiding crushing high-yield worked tiles or already-improved Mines /
//!     Farms / Lumber Mills when a flat unimproved hex is available.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Hooks via a zero-deletion early return in `capped_aqueduct_item`.
//! - Evaluates every legal Aqueduct site in `g.district_sites(cid, aqueduct)`
//!   and selects the highest-scoring hex (with deterministic coordinate
//!   tie-breaking).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Value of granting +2 Production adjacency to an existing standing, founded,
/// or queued own Industrial Zone (scales to +4..+8 Prod/t with Coal Plant and
/// Craftsmen).
const EXISTING_IZ_ADJACENCY_BONUS: f64 = 42.0;

/// Value of unlocking an adjacent Geothermal Fissure (+1 permanent Amenity).
const GEOTHERMAL_AMENITY_BONUS: f64 = 26.0;

/// Value of setting up a clean adjacent hex for a future Industrial Zone when
/// the city does not yet hold one.
const FUTURE_IZ_SETUP_BONUS: f64 = 18.0;

/// Extra synergy when that future Industrial Zone hex already touches a Hill,
/// Mine, Quarry, Strategic Resource, Dam, Aqueduct, or Canal.
const FUTURE_IZ_SYNERGY_PER_NEIGHBOR: f64 = 4.0;

/// Value of +0.5 minor adjacency to any other standing, founded, or queued
/// specialty district.
const SPECIALTY_DISTRICT_ADJACENCY_BONUS: f64 = 6.0;

/// Opportunity-cost penalty for overwriting an already-improved tile.
const IMPROVED_TILE_PENALTY: f64 = 8.0;

impl AdvancedAi {
    /// Whether `pos` holds a standing, founded, or queued Industrial Zone
    /// belonging to `pid` (across any of `pid`'s cities).
    fn pos_has_own_industrial_zone(g: &Game, pid: usize, pos: Pos) -> bool {
        let zone = crate::name!("industrial_zone");
        if let Some(tile) = g.map.tiles.get(&pos) {
            let owned_by_pid = tile
                .owner_city
                .and_then(|owner| g.cities.get(&owner))
                .is_some_and(|city| city.owner == pid);
            if owned_by_pid {
                if tile.district.is_some_and(|d| g.district_family(d) == zone) {
                    return true;
                }
                if tile
                    .district_foundation
                    .as_ref()
                    .is_some_and(|f| g.district_family(f.district) == zone)
                {
                    return true;
                }
            }
        }
        g.cities.values().any(|city| {
            city.owner == pid
                && matches!(
                    city.queue.first(),
                    Some(Item::District { district, pos: qpos })
                        if *qpos == pos && g.district_family(*district) == zone
                )
        })
    }

    /// Whether `pos` holds a standing or founded specialty district belonging
    /// to `pid` (excluding Industrial Zones, which are priced separately).
    fn pos_has_own_other_specialty_district(g: &Game, pid: usize, pos: Pos) -> bool {
        let Some(tile) = g.map.tiles.get(&pos) else {
            return false;
        };
        let owned_by_pid = tile
            .owner_city
            .and_then(|owner| g.cities.get(&owner))
            .is_some_and(|city| city.owner == pid);
        if !owned_by_pid {
            return false;
        }
        let dist = tile
            .district
            .or_else(|| tile.district_foundation.as_ref().map(|f| f.district));
        dist.is_some_and(|d| {
            g.district_family(d) != crate::name!("industrial_zone")
                && g.rules.districts.get(d).is_some_and(|spec| spec.specialty)
        })
    }

    /// Whether `pos` is a plausible future Industrial Zone hex for `cid`:
    /// passable non-water, non-mountain land tile within city ring 3 without a
    /// standing district or wonder.
    fn plausible_future_iz_hex(g: &Game, pid: usize, cid: u32, pos: Pos) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if pos == city.pos || g.wdist(city.pos, pos) > 3 {
            return false;
        }
        let Some(tile) = g.map.tiles.get(&pos) else {
            return false;
        };
        if tile.terrain == crate::name!("mountain")
            || tile.district.is_some()
            || tile.district_foundation.is_some()
            || tile.wonder.is_some()
            || g.rules.terrains[tile.terrain].water
        {
            return false;
        }
        tile.owner_city
            .is_none_or(|owner| g.cities.get(&owner).is_some_and(|other| other.owner == pid))
    }

    /// Score a candidate Aqueduct placement hex `pos` in `cid`.
    pub(super) fn score_aqueduct_site(&self, g: &Game, pid: usize, cid: u32, pos: Pos) -> f64 {
        let mut score = 0.0;
        let city = &g.cities[&cid];
        let city_has_iz = g.city_has_district_family(city, crate::name!("industrial_zone"));
        let mut touches_geothermal = false;
        let mut best_future_iz = 0.0_f64;

        for nbr in g.nbrs(pos) {
            if Self::pos_has_own_industrial_zone(g, pid, nbr) {
                score += EXISTING_IZ_ADJACENCY_BONUS;
            } else if Self::pos_has_own_other_specialty_district(g, pid, nbr) {
                score += SPECIALTY_DISTRICT_ADJACENCY_BONUS;
            }
            if let Some(tile) = g.map.tiles.get(&nbr) {
                if tile.feature == Some(crate::name!("geothermal_fissure")) {
                    touches_geothermal = true;
                }
            }
            if !city_has_iz && Self::plausible_future_iz_hex(g, pid, cid, nbr) {
                let mut synergy = 0.0;
                for iz_nbr in g.nbrs(nbr) {
                    if iz_nbr == pos {
                        continue;
                    }
                    if let Some(t) = g.map.tiles.get(&iz_nbr) {
                        if t.hills
                            || t.improvement
                                .is_some_and(|imp| matches!(imp.as_str(), "mine" | "quarry"))
                            || t.district.is_some_and(|d| {
                                matches!(
                                    g.district_family(d).as_str(),
                                    "aqueduct" | "dam" | "canal"
                                )
                            })
                        {
                            synergy += FUTURE_IZ_SYNERGY_PER_NEIGHBOR;
                        }
                    }
                }
                best_future_iz = best_future_iz.max(FUTURE_IZ_SETUP_BONUS + synergy.min(16.0));
            }
        }

        if touches_geothermal {
            score += GEOTHERMAL_AMENITY_BONUS;
        }
        if !city_has_iz {
            score += best_future_iz;
        }

        // Subtract displaced tile yield opportunity cost so we avoid crushing
        // productive worked mines/farms when a flat unimproved hex is available.
        let displaced = g.workable_tile_yields(pos);
        score -= displaced.food * 2.0
            + displaced.production * 3.5
            + displaced.gold * 0.8
            + displaced.science * 2.5
            + displaced.culture * 2.5
            + displaced.faith * 1.5;
        if g.map
            .tiles
            .get(&pos)
            .is_some_and(|tile| tile.improvement.is_some())
        {
            score -= IMPROVED_TILE_PENALTY;
        }

        score
    }

    /// Best legal Aqueduct placement hex for `cid` when
    /// `aqueduct-site-prices-industry-and-amenity` is enabled; `None` when off.
    pub(super) fn priced_aqueduct_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        aqueduct: Name,
    ) -> Option<Pos> {
        if !self.aqueduct_site_prices_industry_and_amenity
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return None;
        }
        g.district_sites(cid, aqueduct)
            .into_iter()
            .filter(|pos| {
                g.can_produce(
                    pid,
                    cid,
                    &Item::District {
                        district: aqueduct,
                        pos: *pos,
                    },
                )
            })
            .max_by(|a, b| {
                self.score_aqueduct_site(g, pid, cid, *a)
                    .total_cmp(&self.score_aqueduct_site(g, pid, cid, *b))
                    .then_with(|| b.cmp(a))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a housing-capped river city with multiple legal Aqueduct sites on
    /// ring 1, one adjacent to a standing Industrial Zone (not the `.min()`
    /// hex) and another adjacent to a Geothermal Fissure.
    fn aqueduct_sites_fixture() -> (Game, u32, Pos, Pos, Pos) {
        let mut g = Game::new_full(2, 32, 22, 96_201, 250, 0, false);
        g.units.clear();
        g.turn = 85;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        g.players[0].techs.insert(crate::name!("engineering"));
        g.players[0].techs.insert(crate::name!("apprenticeship"));
        g.players[0].gold = 500.0;
        g.players[0].gold_per_turn = 40.0;

        // Place Mountains ONLY on the straight outer spoke (`center + 2*d`) of
        // each ring-1 hex so EVERY ring-1 hex is a legal Mountain-fed Aqueduct
        // site while all 6 diagonal ring-2 hexes remain open flat Grassland!
        let ring1: Vec<Pos> = g.nbrs(center).into_iter().collect();
        for &r1 in &ring1 {
            if let Some(tile) = g.map.tiles.get_mut(&r1) {
                tile.owner_city = Some(cap);
                if !g.cities[&cap].owned_tiles.contains(&r1) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(r1);
                }
            }
            let spoke = (r1.0 + (r1.0 - center.0), r1.1 + (r1.1 - center.1));
            if let Some(tile) = g.map.tiles.get_mut(&spoke) {
                tile.terrain = crate::name!("mountain");
            }
        }
        let city = g.cities.get_mut(&cap).unwrap();
        city.pop = 8;
        city.buildings.push(crate::name!("granary"));
        g.board_written();

        let aqueduct = BasicAi::civ_district(&g, 0, "aqueduct");
        let mut sites = g.district_sites(cap, aqueduct);
        sites.sort();
        assert!(
            sites.len() >= 4,
            "fixture needs at least 4 legal Aqueduct sites, got {sites:?}"
        );
        let min_site = sites[0];
        // Pick `iz_adjacent_site` opposite `min_site` so their ring-2 neighbors
        // are completely disjoint, and pick a distinct `geo_adjacent_site`.
        let iz_adjacent_site = *sites
            .iter()
            .find(|&&s| s != min_site && g.wdist(s, min_site) == 2)
            .unwrap_or(sites.last().unwrap());
        let geo_adjacent_site = *sites
            .iter()
            .find(|&&s| {
                s != min_site
                    && s != iz_adjacent_site
                    && g.wdist(s, min_site) == 2
                    && g.wdist(s, iz_adjacent_site) == 2
            })
            .unwrap_or(&sites[sites.len() / 2]);

        // Put a standing Industrial Zone on a ring-2 non-mountain tile touching
        // `iz_adjacent_site` (and NOT `min_site` or `geo_adjacent_site`).
        let iz_pos = g
            .nbrs(iz_adjacent_site)
            .into_iter()
            .find(|&p| {
                p != center
                    && !ring1.contains(&p)
                    && !g.nbrs(min_site).into_iter().any(|x| x == p)
                    && !g.nbrs(geo_adjacent_site).into_iter().any(|x| x == p)
                    && g.map.tiles[&p].terrain != crate::name!("mountain")
            })
            .expect("ring-2 hex adjacent only to iz_adjacent_site");
        {
            let tile = g.map.tiles.get_mut(&iz_pos).unwrap();
            tile.owner_city = Some(cap);
            tile.district = Some(crate::name!("industrial_zone"));
            let c = g.cities.get_mut(&cap).unwrap();
            c.owned_tiles.push(iz_pos);
            c.districts.insert(crate::name!("industrial_zone"), iz_pos);
        }

        // Put a Geothermal Fissure adjacent to `geo_adjacent_site` (and NOT
        // `min_site` or `iz_adjacent_site`).
        let geo_pos = g
            .nbrs(geo_adjacent_site)
            .into_iter()
            .find(|&p| {
                p != center
                    && p != iz_pos
                    && !ring1.contains(&p)
                    && !g.nbrs(min_site).into_iter().any(|x| x == p)
                    && !g.nbrs(iz_adjacent_site).into_iter().any(|x| x == p)
                    && g.map.tiles[&p].terrain != crate::name!("mountain")
            })
            .expect("ring-2 hex adjacent only to geo_adjacent_site");
        g.map.tiles.get_mut(&geo_pos).unwrap().feature = Some(crate::name!("geothermal_fissure"));

        // Put a productive Hill Mine on `min_site` to ensure `on` avoids crushing it.
        {
            let tile = g.map.tiles.get_mut(&min_site).unwrap();
            tile.terrain = crate::name!("plains");
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
        }
        g.board_written();

        (g, cap, min_site, iz_adjacent_site, geo_adjacent_site)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().aqueduct_site_prices_industry_and_amenity);
        assert!(!AdvancedAi::legacy().aqueduct_site_prices_industry_and_amenity);
        let mut ai = AdvancedAi::new();
        ai.enable_aqueduct_site_prices_industry_and_amenity();
        assert!(ai.aqueduct_site_prices_industry_and_amenity);
        ai.disable_aqueduct_site_prices_industry_and_amenity();
        assert!(!ai.aqueduct_site_prices_industry_and_amenity);
    }

    #[test]
    fn on_places_aqueduct_beside_industrial_zone_instead_of_min_mine() {
        let (g, cap, min_site, iz_adjacent_site, _) = aqueduct_sites_fixture();
        let mut off = AdvancedAi::new();
        off.enable_aqueduct_claims_the_capped_queue();
        let plan = off.assess(&g, 0);
        let off_item = off
            .capped_aqueduct_item(&g, 0, cap, &plan)
            .expect("off produces aqueduct");
        assert!(
            matches!(off_item.0, Item::District { pos, .. } if pos == min_site),
            "off picks arbitrary .min() site {min_site:?}, got {:?}",
            off_item.0
        );

        let mut on = AdvancedAi::new();
        on.enable_aqueduct_claims_the_capped_queue();
        on.enable_aqueduct_site_prices_industry_and_amenity();
        let on_item = on
            .capped_aqueduct_item(&g, 0, cap, &plan)
            .expect("on produces aqueduct");
        assert!(
            matches!(on_item.0, Item::District { pos, .. } if pos == iz_adjacent_site),
            "on picks Industrial Zone adjacent site {iz_adjacent_site:?} over .min() mine {min_site:?}, got {:?}",
            on_item.0
        );
    }

    #[test]
    fn score_rewards_geothermal_fissure_amenity_over_plain_site() {
        let (mut g, cap, min_site, iz_adjacent_site, geo_adjacent_site) = aqueduct_sites_fixture();
        // Remove the IZ so we isolate Geothermal Fissure Amenity valuation.
        if let Some(iz_positions) = g
            .cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .remove(crate::name!("industrial_zone"))
        {
            for iz_pos in iz_positions {
                g.map.tiles.get_mut(&iz_pos).unwrap().district = None;
            }
        }
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_aqueduct_site_prices_industry_and_amenity();
        let geo_score = ai.score_aqueduct_site(&g, 0, cap, geo_adjacent_site);
        let min_score = ai.score_aqueduct_site(&g, 0, cap, min_site);
        let plain_score = ai.score_aqueduct_site(&g, 0, cap, iz_adjacent_site);
        assert!(
            geo_score > plain_score + 15.0 && geo_score > min_score + 25.0,
            "geothermal site ({geo_score:.1}) should clearly beat plain ({plain_score:.1}) and hill mine ({min_score:.1})"
        );
    }
}
