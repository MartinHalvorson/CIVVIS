//! `preserve-groves-and-sanctuaries-price-appeal`:
//!
//! 1. **Grove & Sanctuary (`Item::Building`):** Both buildings store all of
//!    their yields in `effects` (`charming_adjacent_*` /
//!    `breathtaking_adjacent_*`) rather than `spec.yields`, so stock
//!    `Item::Building` scores both at `0.0`. This rule sums their exact real
//!    yields across every owned, workable, unimproved tile adjacent to the
//!    city's active Preserve and prices them through `self.yield_value * 42.0`.
//! 2. **Preserve site placement (`district_production_value`):** Stock only
//!    gives Preserve a flat `Culture`-lane bonus and ignores the real adjacent
//!    unimproved Charming/Breathtaking cluster (after Preserve's `+1` Appeal
//!    aura) and free Culture Bomb territory across Science, Diplomacy,
//!    Religion, and Conquest lanes. Preserves use zero specialty district
//!    slots and deliver up to `+3` Housing plus massive tile yields once paired
//!    with Grove and Sanctuary.
//! 3. **Builder protection (`improvement_value_with_parts`):** Because Grove
//!    and Sanctuary only pay on *unimproved* adjacent tiles, improving an
//!    unimproved tile next to an active Preserve erases those yields. Subtract
//!    the lost Preserve yields from the improvement's marginal score so
//!    Builders do not pave over `+6..+12`-yield Breathtaking Preserve tiles for
//!    a `+1` Farm, while still allowing high-value Strategic or Luxury
//!    connections when they outvalue the lost yields.
//!
//! Opt-in; off by default.

use super::*;
use crate::game::City;
use crate::rules::BuildingSpec;
use crate::shared_sort::SharedSort;

/// Discount on future Grove yields when evaluating Preserve placement before
/// the 150-Production Grove itself is built.
const PRESERVE_SITE_GROVE_WEIGHT: f64 = 0.50;
/// Discount on future Sanctuary yields when Conservation is already researched.
const PRESERVE_SITE_SANCTUARY_UNLOCKED_WEIGHT: f64 = 0.30;
/// Modest foresight discount on Sanctuary yields in the mid/late game.
const PRESERVE_SITE_SANCTUARY_LATE_WEIGHT: f64 = 0.10;
/// Value per neutral workable tile claimed for free by Preserve's Culture Bomb.
const PRESERVE_CULTURE_BOMB_TILE_VALUE: f64 = 18.0;
/// Minimum eligible Charming/Breathtaking workable unimproved tiles before
/// Preserve placement gets a yield-cluster bonus (unless housing-capped with a
/// Breathtaking tile).
const MIN_CLUSTER_TILES: usize = 2;

impl AdvancedAi {
    /// Exact per-tile yields granted by a Preserve building (`grove` /
    /// `sanctuary` or modded equivalent) to an adjacent unimproved tile with
    /// the given `appeal`.
    fn preserve_building_tile_yields(spec: &BuildingSpec, appeal: i32) -> Yields {
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        if appeal >= 4 {
            Yields {
                food: eff("breathtaking_adjacent_food"),
                production: eff("breathtaking_adjacent_production"),
                gold: eff("breathtaking_adjacent_gold"),
                science: eff("breathtaking_adjacent_science"),
                culture: eff("breathtaking_adjacent_culture"),
                faith: eff("breathtaking_adjacent_faith"),
            }
        } else if appeal >= 2 {
            Yields {
                food: eff("charming_adjacent_food"),
                production: eff("charming_adjacent_production"),
                gold: eff("charming_adjacent_gold"),
                science: eff("charming_adjacent_science"),
                culture: eff("charming_adjacent_culture"),
                faith: eff("charming_adjacent_faith"),
            }
        } else {
            Yields::default()
        }
    }

    fn tile_is_workable_for_player(g: &Game, pid: usize, pos: Pos) -> bool {
        let Some(tile) = g.map.tiles.get(&pos) else {
            return false;
        };
        if !g.rules.is_passable(tile) {
            return false;
        }
        let Some(owner_cid) = tile.owner_city else {
            return false;
        };
        let Some(owner_city) = g.cities.get(&owner_cid) else {
            return false;
        };
        owner_city.owner == pid
            && g.wdist_capped(owner_city.pos, pos, crate::game::CITY_WORK_RANGE)
                <= crate::game::CITY_WORK_RANGE
    }

    /// Hook 1 (`Item::Building` in `src/ai/advanced.rs`): exact real yields of
    /// `grove`, `sanctuary`, or any other Preserve building with
    /// `charming_adjacent_*` / `breathtaking_adjacent_*` effects.
    pub(super) fn preserve_building_appeal_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        building: Name,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.preserve_groves_and_sanctuaries_price_appeal || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(spec) = g.rules.buildings.get(&building) else {
            return 0.0;
        };
        let preserve = crate::name!("preserve");
        if spec.effects.is_empty()
            || !spec
                .district
                .is_some_and(|district| g.district_family(district) == preserve)
        {
            return 0.0;
        }
        let Some(preserve_pos) = city
            .districts
            .iter()
            .find(|(district, pos)| {
                g.district_family(**district) == preserve
                    && g.map.tiles.get(*pos).is_some_and(|tile| !tile.pillaged)
            })
            .map(|(_, pos)| *pos)
        else {
            return 0.0;
        };
        let mut tile_scores: Vec<f64> = Vec::new();
        for nbr in g.nbrs(preserve_pos) {
            let Some(tile) = g.map.tiles.get(&nbr) else {
                continue;
            };
            if tile.improvement.is_some()
                || tile.district.is_some()
                || tile.wonder.is_some()
                || !Self::tile_is_workable_for_player(g, pid, nbr)
            {
                continue;
            }
            let yields = Self::preserve_building_tile_yields(spec, g.tile_appeal(nbr));
            let score = self.yield_value(yields, strategy);
            if score > 0.0 {
                tile_scores.push(score);
            }
        }
        if tile_scores.is_empty() {
            return 0.0;
        }
        tile_scores.sort_by_shared(|a, b| b.total_cmp(a));
        let full_slots = (city.pop.max(1) as usize + 1).max(2);
        let weighted: f64 = tile_scores
            .iter()
            .enumerate()
            .map(|(idx, &score)| if idx < full_slots { score } else { score * 0.5 })
            .sum();
        weighted * 42.0
    }

    /// Hook 2 (`district_production_value` in
    /// `src/ai/advanced/production_arms.rs`): price Preserve sites across all
    /// lanes by their post-Preserve (`+1` Appeal) workable unimproved tile
    /// cluster yields plus Culture Bomb territory.
    pub(super) fn preserve_site_appeal_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        family: &str,
        pos: Pos,
        pricing_lane: GrandStrategy,
    ) -> f64 {
        if !self.preserve_groves_and_sanctuaries_price_appeal
            || !self.plays_planning_rules()
            || family != "preserve"
        {
            return 0.0;
        }
        let Some(grove_spec) = g.rules.buildings.get("grove") else {
            return 0.0;
        };
        let sanctuary_spec = g.rules.buildings.get("sanctuary");
        let sanctuary_weight = if sanctuary_spec.is_some_and(|spec| {
            spec.civic
                .is_none_or(|civic| g.players[pid].civics.contains(&civic))
        }) {
            PRESERVE_SITE_SANCTUARY_UNLOCKED_WEIGHT
        } else if g.turn >= 100 {
            PRESERVE_SITE_SANCTUARY_LATE_WEIGHT
        } else {
            0.0
        };
        let preserve_appeal_aura = g
            .rules
            .districts
            .get("preserve")
            .map_or(1, |spec| spec.appeal.round() as i32);

        let mut tile_scores: Vec<f64> = Vec::new();
        let mut breathtaking_count = 0usize;
        let mut bombed_tiles = 0usize;

        for nbr in g.nbrs(pos) {
            let Some(tile) = g.map.tiles.get(&nbr) else {
                continue;
            };
            if !g.rules.is_passable(tile)
                || tile.improvement.is_some()
                || tile.district.is_some()
                || tile.wonder.is_some()
            {
                continue;
            }
            let owned_workable = Self::tile_is_workable_for_player(g, pid, nbr);
            let neutral_claimable = tile.owner_city.is_none()
                && g.wdist_capped(city.pos, nbr, crate::game::CITY_WORK_RANGE)
                    <= crate::game::CITY_WORK_RANGE;
            if !owned_workable && !neutral_claimable {
                continue;
            }
            if neutral_claimable {
                bombed_tiles += 1;
            }
            let post_appeal = g.tile_appeal(nbr) + preserve_appeal_aura;
            if post_appeal >= 4 {
                breathtaking_count += 1;
            }
            let grove_yields = Self::preserve_building_tile_yields(grove_spec, post_appeal);
            let mut score =
                self.yield_value(grove_yields, pricing_lane) * PRESERVE_SITE_GROVE_WEIGHT;
            if sanctuary_weight > 0.0 {
                if let Some(s_spec) = sanctuary_spec {
                    let sanct_yields = Self::preserve_building_tile_yields(s_spec, post_appeal);
                    score += self.yield_value(sanct_yields, pricing_lane) * sanctuary_weight;
                }
            }
            if score > 0.0 {
                tile_scores.push(score);
            }
        }

        let housing_tight = city.pop as f64 + 1.5 >= g.city_housing(city);
        if tile_scores.len() < MIN_CLUSTER_TILES && !(housing_tight && breathtaking_count >= 1) {
            return 0.0;
        }
        tile_scores.sort_by_shared(|a, b| b.total_cmp(a));
        let workable_slots = (city.pop.max(1) as usize + 2).min(6);
        let cluster_score: f64 = tile_scores.iter().take(workable_slots).copied().sum();
        cluster_score * 42.0 + bombed_tiles as f64 * PRESERVE_CULTURE_BOMB_TILE_VALUE
    }

    /// Hook 3 (`improvement_value_with_parts` in `src/ai/advanced/builders.rs`):
    /// opportunity cost of paving an unimproved tile adjacent to our own active
    /// Preserve. Returns a non-positive value (`<= 0.0`).
    pub(super) fn preserve_tile_improvement_opportunity_cost(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.preserve_groves_and_sanctuaries_price_appeal || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(tile) = g.map.tiles.get(&pos) else {
            return 0.0;
        };
        // Only an unimproved workable tile is currently earning (or awaiting)
        // Preserve adjacent yields.
        if tile.improvement.is_some() || !Self::tile_is_workable_for_player(g, pid, pos) {
            return 0.0;
        }
        let appeal = g.tile_appeal(pos);
        if appeal < 2 {
            return 0.0;
        }
        let preserve = crate::name!("preserve");
        let mut max_lost = 0.0_f64;
        for nbr in g.nbrs(pos) {
            let Some(ntile) = g.map.tiles.get(&nbr) else {
                continue;
            };
            if ntile.pillaged {
                continue;
            }
            let Some(district) = ntile.district else {
                continue;
            };
            if g.district_family(district) != preserve {
                continue;
            }
            let Some(preserve_cid) = ntile.owner_city else {
                continue;
            };
            let Some(preserve_city) = g.cities.get(&preserve_cid) else {
                continue;
            };
            if preserve_city.owner != pid {
                continue;
            }
            let mut active_yields = Yields::default();
            let mut any_preserve_building = false;
            for built in &preserve_city.buildings {
                if preserve_city.pillaged_buildings.contains(built) {
                    continue;
                }
                let Some(bspec) = g.rules.buildings.get(built) else {
                    continue;
                };
                if bspec
                    .district
                    .is_some_and(|d| g.district_family(d) == preserve)
                {
                    any_preserve_building = true;
                    active_yields.add(Self::preserve_building_tile_yields(bspec, appeal));
                }
            }
            let mut lost = self.yield_value(active_yields, strategy);
            // Even before Grove completes, do not destroy a Breathtaking tile
            // beside our own freshly built Preserve for a weak improvement.
            if !any_preserve_building && appeal >= 4 {
                if let Some(grove_spec) = g.rules.buildings.get("grove") {
                    let pending = Self::preserve_building_tile_yields(grove_spec, appeal);
                    lost = lost.max(self.yield_value(pending, strategy) * 0.5);
                }
            }
            max_lost = max_lost.max(lost);
        }
        -max_lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_preserve_test_game() -> (Game, u32, Pos, Vec<Pos>) {
        let mut g = Game::new_full(2, 24, 16, 42_981, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
            tile.pillaged = false;
        }
        let cap_pos = crate::hex::offset_to_axial(8, 8);
        let preserve_pos = crate::hex::offset_to_axial(10, 8);
        let cid = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);

        // Surround the ring around `preserve_pos` with Woods on ring-1 tiles
        // and Mountains on the outer rim so adjacent tiles reach Breathtaking
        // Appeal (`>= 4`).
        let ring1: Vec<Pos> = g.nbrs(preserve_pos).into_iter().collect();
        for &p in &ring1 {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.feature = Some(crate::name!("forest"));
            }
            for outer in g.nbrs(p) {
                if outer != preserve_pos && outer != cap_pos && !ring1.contains(&outer) {
                    if let Some(tile) = g.map.tiles.get_mut(&outer) {
                        tile.terrain = crate::name!("mountain");
                        tile.feature = None;
                    }
                }
            }
        }

        if let Some(city) = g.cities.get_mut(&cid) {
            city.pop = 5;
            if !city.owned_tiles.contains(&preserve_pos) {
                city.owned_tiles.push(preserve_pos);
            }
            for &p in &ring1 {
                if !city.owned_tiles.contains(&p) {
                    city.owned_tiles.push(p);
                }
            }
        }
        if let Some(tile) = g.map.tiles.get_mut(&preserve_pos) {
            tile.owner_city = Some(cid);
        }
        for &p in &ring1 {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cid);
            }
        }
        g.players[0].civics.insert(crate::name!("mysticism"));
        g.players[0].civics.insert(crate::name!("conservation"));
        g.board_written();
        (g, cid, preserve_pos, ring1)
    }

    #[test]
    fn off_returns_zero_on_all_three_hooks() {
        let (mut g, cid, preserve_pos, ring1) = make_preserve_test_game();
        let ai = AdvancedAi::new();
        assert!(!ai.preserve_groves_and_sanctuaries_price_appeal);
        assert!(!AdvancedAi::legacy().preserve_groves_and_sanctuaries_price_appeal);
        let city = g.cities[&cid].clone();
        assert_eq!(
            ai.preserve_site_appeal_bonus(
                &g,
                0,
                &city,
                "preserve",
                preserve_pos,
                GrandStrategy::Science
            ),
            0.0
        );
        g.map.tiles.get_mut(&preserve_pos).unwrap().district = Some(crate::name!("preserve"));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("preserve"), preserve_pos);
        g.board_written();
        let city_with_preserve = g.cities[&cid].clone();
        assert_eq!(
            ai.preserve_building_appeal_bonus(
                &g,
                0,
                &city_with_preserve,
                crate::name!("grove"),
                GrandStrategy::Science
            ),
            0.0
        );
        assert_eq!(
            ai.preserve_tile_improvement_opportunity_cost(&g, 0, ring1[0], GrandStrategy::Science),
            0.0
        );
    }

    #[test]
    fn prices_preserve_site_grove_and_sanctuary_on_science_lane() {
        let (mut g, cid, preserve_pos, ring1) = make_preserve_test_game();
        let mut ai = AdvancedAi::new();
        ai.enable_preserve_groves_and_sanctuaries_price_appeal();

        let city = g.cities[&cid].clone();
        let site_bonus = ai.preserve_site_appeal_bonus(
            &g,
            0,
            &city,
            "preserve",
            preserve_pos,
            GrandStrategy::Science,
        );
        assert!(
            site_bonus > 400.0,
            "high-appeal Preserve cluster should earn strong site bonus on Science lane, got {site_bonus}"
        );

        // Place Preserve and confirm Grove and Sanctuary both score strongly
        // (whereas stock Item::Building scores both at 0.0).
        g.map.tiles.get_mut(&preserve_pos).unwrap().district = Some(crate::name!("preserve"));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("preserve"), preserve_pos);
        g.board_written();
        let city_with_preserve = g.cities[&cid].clone();

        let grove_bonus = ai.preserve_building_appeal_bonus(
            &g,
            0,
            &city_with_preserve,
            crate::name!("grove"),
            GrandStrategy::Science,
        );
        let sanctuary_bonus = ai.preserve_building_appeal_bonus(
            &g,
            0,
            &city_with_preserve,
            crate::name!("sanctuary"),
            GrandStrategy::Science,
        );
        assert!(
            grove_bonus > 500.0,
            "Grove surrounded by Breathtaking unimproved tiles must score strongly, got {grove_bonus}"
        );
        assert!(
            sanctuary_bonus > 600.0,
            "Sanctuary surrounded by Breathtaking unimproved tiles must score strongly on Science lane, got {sanctuary_bonus}"
        );

        // Once Grove stands, improving a Breathtaking neighbor incurs a real
        // negative opportunity cost so Builders do not pave over Grove yields.
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("grove"));
        g.board_written();
        let sample_tile = ring1
            .iter()
            .copied()
            .find(|&p| g.tile_appeal(p) >= 4)
            .expect("fixture should have at least one Breathtaking neighbor");
        let cost = ai.preserve_tile_improvement_opportunity_cost(
            &g,
            0,
            sample_tile,
            GrandStrategy::Science,
        );
        assert!(
            cost < -5.0,
            "improving a Breathtaking Grove tile should carry negative opportunity cost, got {cost}"
        );
    }

    #[test]
    fn skips_low_appeal_preserve_sites() {
        let (mut g, cid, preserve_pos, _ring1) = make_preserve_test_game();
        // Flatten surrounding mountains to marsh so appeal drops negative.
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = Some(crate::name!("marsh"));
        }
        g.board_written();
        let mut ai = AdvancedAi::new();
        ai.enable_preserve_groves_and_sanctuaries_price_appeal();
        let city = g.cities[&cid].clone();
        assert_eq!(
            ai.preserve_site_appeal_bonus(
                &g,
                0,
                &city,
                "preserve",
                preserve_pos,
                GrandStrategy::Science
            ),
            0.0,
            "marshy negative-appeal site must receive zero Preserve cluster bonus"
        );
    }
}
