//! `wide-empire-scales-industrial-zones`: scale Industrial Zone & Workshop
//! placement with empire width, 6-tile Factory/Power Plant regional coverage,
//! and high-adjacency Industrial Zone sites (`+4+` Production beside Aqueduct,
//! Dam, Canal, Mines, and Strategic Resources).
//!
//! **Why (general Civ VI tournament mastery + `industrial_zones.rs` audit).**
//! - `src/ai/industrial_zones.rs` hard-caps `PRODUCER_ZONE_MAX = 3` forever,
//!   regardless of empire size. In a 9–18 city wide empire, outer city wings
//!   outside the 6-tile radius of the first three Industrial Zones never claim
//!   an Industrial Zone, Workshop, Factory (`+3` regional Production), or Power
//!   Plant (`+3` powered Factory Production + `+5` powered Research Lab Science
//!   + `+2` powered Stadium Amenities).
//! - Furthermore, `BasicAi::producer_zone_item` ranks cities solely by raw
//!   city Production, ignoring both (a) how many uncovered cities a new
//!   Industrial Zone's 6-tile Factory radius would newly reach, and (b) the
//!   site's Production adjacency (which doubles with a Coal Power Plant and
//!   quadruples with Craftsmen).
//!
//! **The rule (100% Civ VI tournament-legal, speed-invariant, all lanes).**
//! - Scales the empire's Industrial Zone & Workshop target with city count:
//!   `2` (<6 cities), `3` (6–8 cities), `4` (9–11 cities), `5` (12–14 cities),
//!   and `6` (15+ cities).
//! - Also allows an additional Industrial Zone (up to 8 total) in any
//!   unthreatened city whose best site either newly covers at least `2`
//!   uncovered cities within Factory regional range (`6` tiles) or offers a
//!   powerhouse `>= +4` Production adjacency site.
//! - Picks each city's Industrial Zone hex by combined Production adjacency
//!   and newly-covered Factory reach, and ranks candidate cities by
//!   `city_production + newly_covered_cities * 14.0 + best_adj * 5.0`.
//! - Scales Workshop construction to every unthreatened city holding an
//!   Industrial Zone (within `PRODUCER_ZONE_MAX_TURNS`) so
//!   `industrial-zone-claims-the-factory` immediately follows up with Factory
//!   and Power Plant coverage across the entire empire.
//! - Preserves all existing guardrails: unthreatened, not recently attacked,
//!   not due its Granary or first Campus, treasury-recovery check, Science
//!   Library/Lab priority, and `PRODUCER_ZONE_MAX_TURNS`.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::ai::industrial_zones::PRODUCER_ZONE_MAX_TURNS;

/// Hard upper cap on Industrial Zones claimed by this rule so late-game
/// sprawling empires still keep slots for victory districts.
const MAX_WIDE_PRODUCER_ZONES: usize = 8;

/// Minimum Production adjacency that justifies an extra powerhouse Industrial
/// Zone beyond the base city-count target (worth +16..+20 Prod/t with Coal
/// Power Plant + Craftsmen).
const POWERHOUSE_IZ_ADJACENCY: f64 = 4.0;

/// Minimum uncovered cities within Factory range (6 tiles) that justifies an
/// extra regional-hub Industrial Zone beyond the base city-count target.
const REGIONAL_WING_MIN_UNCOVERED: usize = 2;

/// Weight per newly covered own city within Factory regional range when
/// ranking candidate Industrial Zone cities.
const COVERAGE_CITY_WEIGHT: f64 = 14.0;

/// Weight per point of Industrial Zone Production adjacency when ranking
/// candidate Industrial Zone cities.
const ADJACENCY_CITY_WEIGHT: f64 = 5.0;

impl AdvancedAi {
    /// Base number of Industrial Zones wanted for an empire of `n_cities`.
    pub(super) fn wide_producer_zones_wanted(n_cities: usize) -> usize {
        match n_cities {
            0..=5 => 2,
            6..=8 => 3,
            9..=11 => 4,
            12..=14 => 5,
            _ => 6,
        }
    }

    /// Position of a standing, founded, or queued Industrial Zone in `cid`.
    fn iz_held_or_queued_pos(g: &Game, cid: u32) -> Option<Pos> {
        let zone = crate::name!("industrial_zone");
        let city = g.cities.get(&cid)?;
        if let Some(pos) = g.city_district_family_position(city, zone) {
            return Some(pos);
        }
        if let Some(Item::District { district, pos }) = city.queue.first() {
            if g.district_family(*district) == zone {
                return Some(*pos);
            }
        }
        city.owned_tiles.iter().copied().find(|pos| {
            g.map
                .tiles
                .get(pos)
                .and_then(|tile| tile.district_foundation.as_ref())
                .is_some_and(|foundation| g.district_family(foundation.district) == zone)
        })
    }

    /// Turns `cid` needs to finish `item`, preferring the host quote.
    fn wide_iz_build_turns(g: &Game, pid: usize, cid: u32, item: &Item) -> f64 {
        g.host_production_turns(cid, item).unwrap_or_else(|| {
            let remaining =
                g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item);
            remaining.max(0.0) / g.city_yields(cid).production.max(0.5)
        })
    }

    /// Whether `cid` is threatened or was attacked within the last 4 turns.
    fn wide_iz_city_threatened(g: &Game, cid: u32, threatened: Option<u32>) -> bool {
        let city = &g.cities[&cid];
        threatened == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
    }

    /// Own cities within Factory regional range of `origin` that no existing
    /// standing, founded, or queued Industrial Zone already reaches.
    fn iz_site_newly_covered_cities(
        g: &Game,
        pid: usize,
        origin: Pos,
        existing_iz_positions: &[Pos],
        factory_range: i32,
    ) -> usize {
        g.cities
            .values()
            .filter(|other| {
                other.owner == pid
                    && g.wdist(origin, other.pos) <= factory_range
                    && existing_iz_positions
                        .iter()
                        .all(|iz_pos| g.wdist(*iz_pos, other.pos) > factory_range)
            })
            .count()
    }

    /// Best Industrial Zone placement hex in `cid`, balancing Production
    /// adjacency and uncovered Factory regional coverage.
    fn wide_iz_best_site(
        g: &Game,
        pid: usize,
        cid: u32,
        zone: Name,
        existing_iz_positions: &[Pos],
        factory_range: i32,
    ) -> Option<(Pos, f64, usize)> {
        g.district_sites(cid, zone)
            .into_iter()
            .map(|pos| {
                let ys = g.district_yields(zone, pos);
                let covered = Self::iz_site_newly_covered_cities(
                    g,
                    pid,
                    pos,
                    existing_iz_positions,
                    factory_range,
                );
                let score = ys.production * 10.0 + covered as f64 * 8.0 + ys.total();
                (pos, ys.production, covered, score)
            })
            .max_by(|a, b| a.3.total_cmp(&b.3).then(b.0.cmp(&a.0)))
            .map(|(pos, adj, covered, _)| (pos, adj, covered))
    }

    /// Wide-empire Industrial Zone or Workshop choice for `cid`.
    /// Called from `producer_zone_claim_item` when
    /// `wide-empire-scales-industrial-zones` is enabled.
    pub(super) fn wide_producer_workshop_or_zone_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        paused_first: Option<Item>,
        n_cities: usize,
        threatened: Option<u32>,
    ) -> Option<Item> {
        if !self.wide_empire_scales_industrial_zones
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return None;
        }
        let _memo = g.query_memo();

        // 1. Any unthreatened city holding an Industrial Zone builds its
        //    Workshop within `PRODUCER_ZONE_MAX_TURNS` (no longer capped at 3).
        let zone_family = crate::name!("industrial_zone");
        if g.city_has_district_family(&g.cities[&cid], zone_family) {
            if let Some(workshop) = BasicAi::civ_building(g, pid, cid, "workshop") {
                if Self::wide_iz_build_turns(g, pid, cid, &workshop) <= PRODUCER_ZONE_MAX_TURNS {
                    return Some(workshop);
                }
            }
            return None;
        }

        // 2. Preserve existing paused-first-zone resume behavior when applicable.
        if let Some(paused) = paused_first {
            return Some(paused);
        }

        // 3. New Industrial Zone placement with wide-empire scaling, regional
        //    Factory coverage, and high-adjacency site valuation.
        let zone = BasicAi::civ_district(g, pid, "industrial_zone");
        let spec = g.rules.districts.get(zone)?;
        let unlocked = spec
            .tech
            .as_ref()
            .is_none_or(|tech| g.players[pid].techs.contains(tech))
            && spec
                .civic
                .as_ref()
                .is_none_or(|civic| g.players[pid].civics.contains(civic));
        if !unlocked || Self::iz_held_or_queued_pos(g, cid).is_some() {
            return None;
        }

        let own = g.player_city_ids(pid);
        let existing_iz_positions: Vec<Pos> = own
            .iter()
            .filter_map(|city| Self::iz_held_or_queued_pos(g, *city))
            .collect();
        let held = existing_iz_positions.len();
        if held >= MAX_WIDE_PRODUCER_ZONES {
            return None;
        }

        let factory_range = g
            .rules
            .buildings
            .get(crate::name!("factory"))
            .map_or(6, |b| b.regional_range);
        let base_open = Self::wide_producer_zones_wanted(n_cities).saturating_sub(held);

        let mut ranked: Vec<(f64, u32, Pos, f64, usize)> = own
            .iter()
            .copied()
            .filter(|city| {
                Self::iz_held_or_queued_pos(g, *city).is_none()
                    && !Self::wide_iz_city_threatened(g, *city, threatened)
                    && BasicAi::first_campus_item(g, pid, *city).is_none()
            })
            .filter_map(|city| {
                let (pos, adj, covered) = Self::wide_iz_best_site(
                    g,
                    pid,
                    city,
                    zone,
                    &existing_iz_positions,
                    factory_range,
                )?;
                let item = Item::District {
                    district: zone,
                    pos,
                };
                if !g.can_produce(pid, city, &item)
                    || Self::wide_iz_build_turns(g, pid, city, &item) > PRODUCER_ZONE_MAX_TURNS
                {
                    return None;
                }
                let prod = g.city_yields(city).production;
                let rank_score =
                    prod + covered as f64 * COVERAGE_CITY_WEIGHT + adj * ADJACENCY_CITY_WEIGHT;
                Some((rank_score, city, pos, adj, covered))
            })
            .collect();
        ranked.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));

        // Admit the top `base_open` cities plus any overflow city that covers
        // an uncovered regional wing (`>= 2` cities) or holds a `+4+`
        // powerhouse IZ site (up to the remaining cap).
        let remaining_cap = MAX_WIDE_PRODUCER_ZONES.saturating_sub(held);
        let mut admitted = 0usize;
        for (idx, &(_, city, pos, adj, covered)) in ranked.iter().enumerate() {
            if admitted >= remaining_cap {
                break;
            }
            let qualifies = idx < base_open
                || covered >= REGIONAL_WING_MIN_UNCOVERED
                || adj >= POWERHOUSE_IZ_ADJACENCY;
            if !qualifies {
                continue;
            }
            admitted += 1;
            if city == cid {
                return Some(Item::District {
                    district: zone,
                    pos,
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide_empire_fixture() -> (Game, Vec<u32>) {
        let mut g = Game::new_full(2, 48, 28, 96_101, 250, 0, false);
        g.units.clear();
        g.turn = 110;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = true;
            tile.resource = None;
            tile.improvement = None;
        }
        // Core cluster (3 cities within 5 hexes, all holding standing IZs) +
        // outer uncovered wing (3 cities 12+ hexes east, none covered by any IZ).
        let coords = [
            (6, 10),
            (10, 10),
            (8, 14),
            (22, 10),
            (26, 10),
            (24, 14),
            (14, 18),
            (18, 18),
            (22, 18),
        ];
        let mut cities = Vec::new();
        for &(x, y) in &coords {
            let pos = crate::hex::offset_to_axial(x, y);
            let cid = g.found_city_for(0, pos, None);
            g.cities.get_mut(&cid).unwrap().pop = 7;
            // Give each city ring-2 owned tiles too so `install_test_district`
            // and `district_sites` always have clean land tiles alongside Mines.
            for tpos in g.wdisk(pos, 2) {
                if tpos != pos {
                    if let Some(tile) = g.map.tiles.get_mut(&tpos) {
                        if tile.owner_city.is_none() {
                            tile.owner_city = Some(cid);
                            if !g.cities[&cid].owned_tiles.contains(&tpos) {
                                g.cities.get_mut(&cid).unwrap().owned_tiles.push(tpos);
                            }
                        }
                    }
                }
            }
            // Give each city a Campus so `first_campus_item` does not gate IZ.
            crate::game::install_test_district(&mut g, cid, "campus");
            cities.push(cid);
        }
        g.found_city_for(1, crate::hex::offset_to_axial(40, 14), None);
        g.players[0].techs.insert(crate::name!("apprenticeship"));
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].gold = 600.0;
        g.players[0].gold_per_turn = 80.0;
        // Core cluster (cities 0, 1, 2) already holds 3 Industrial Zones —
        // hitting stock's `PRODUCER_ZONE_MAX = 3` hard cap.
        for &cid in &cities[0..3] {
            crate::game::install_test_district(&mut g, cid, "industrial_zone");
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("workshop"));
        }
        // Improve 3 non-district tiles per city with Mines so every city has
        // healthy Production (~15-20 Prod/t) while keeping clean district hexes.
        for &cid in &cities {
            let pos = g.cities[&cid].pos;
            let mut mines = 0;
            for nbr in g.nbrs(pos) {
                if mines >= 3 {
                    break;
                }
                if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                    if tile.owner_city == Some(cid) && tile.district.is_none() {
                        tile.hills = true;
                        tile.improvement = Some(crate::name!("mine"));
                        mines += 1;
                    }
                }
            }
        }
        g.board_written();
        (g, cities)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().wide_empire_scales_industrial_zones);
        assert!(!AdvancedAi::legacy().wide_empire_scales_industrial_zones);
        let mut ai = AdvancedAi::new();
        ai.enable_wide_empire_scales_industrial_zones();
        assert!(ai.wide_empire_scales_industrial_zones);
        ai.disable_wide_empire_scales_industrial_zones();
        assert!(!ai.wide_empire_scales_industrial_zones);
    }

    #[test]
    fn wide_empire_claims_fourth_iz_in_uncovered_outer_wing() {
        let (g, cities) = wide_empire_fixture();
        let mut off = AdvancedAi::new();
        off.enable_industrial_zone_claims_the_producer_queue();
        let plan = off.assess(&g, 0);

        // Off: 3 standing IZs hit stock's hard cap of 3, so NONE of the 6
        // uncovered outer cities can claim an Industrial Zone.
        let off_claims: Vec<u32> = cities[3..]
            .iter()
            .copied()
            .filter(|&cid| off.producer_zone_claim_item(&g, 0, cid, &plan).is_some())
            .collect();
        assert!(
            off_claims.is_empty(),
            "off: stock hard-caps at 3 IZs across 9 cities, got {off_claims:?}"
        );

        // On: outer uncovered wing cities claim their Industrial Zone!
        let mut on = AdvancedAi::new();
        on.enable_industrial_zone_claims_the_producer_queue();
        on.enable_wide_empire_scales_industrial_zones();
        let on_claims: Vec<(u32, Item)> = cities[3..]
            .iter()
            .copied()
            .filter_map(|cid| {
                on.producer_zone_claim_item(&g, 0, cid, &plan)
                    .map(|(item, _)| (cid, item))
            })
            .collect();
        assert!(
            !on_claims.is_empty(),
            "on: wide 9-city empire claims Industrial Zone(s) in uncovered wing"
        );
        assert!(
            on_claims.iter().all(|(_, item)| matches!(
                item,
                Item::District { district, .. }
                    if g.district_family(*district) == "industrial_zone"
            )),
            "on: claimed items are Industrial Zones: {on_claims:?}"
        );
    }

    #[test]
    fn wide_empire_builds_fourth_workshop_above_stock_cap() {
        let (mut g, cities) = wide_empire_fixture();
        let fourth = cities[3];
        crate::game::install_test_district(&mut g, fourth, "industrial_zone");
        // Make cities 0..3 slightly more productive so `fourth` ranks 4th.
        for &cid in &cities[0..3] {
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("factory"));
        }
        g.board_written();

        let mut off = AdvancedAi::new();
        off.enable_industrial_zone_claims_the_producer_queue();
        let plan = off.assess(&g, 0);
        assert!(
            off.producer_zone_claim_item(&g, 0, fourth, &plan).is_none(),
            "off: stock skips Workshop in 4th IZ city"
        );

        let mut on = AdvancedAi::new();
        on.enable_industrial_zone_claims_the_producer_queue();
        on.enable_wide_empire_scales_industrial_zones();
        let claim = on.producer_zone_claim_item(&g, 0, fourth, &plan);
        assert!(
            matches!(claim, Some((Item::Building { building }, _)) if building == "workshop"),
            "on: 4th IZ city claims its Workshop: {claim:?}"
        );
    }
}
