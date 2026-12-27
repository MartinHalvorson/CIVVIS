//! `builders-price-amenity-improvements`: price ruleset Amenity improvements
//! (`ski_resort`, `golf_course`, `ice_hockey_rink`, waterfront `city_park`,
//! first-per-city `mound`) in `improvement_value_with_appeal` across every
//! victory lane and allow non-Culture live seats to dispatch spare Builders to
//! Mountain Ski Resorts for cities below Ecstatic.
//!
//! Why: `builders.rs::improvement_value_with_appeal` reads `spec.yields` and
//! `appeal_tourism` (for Culture only), never `spec.effects["amenity"]` or
//! `adjacent_water_amenity`. Consequently, non-Culture empires value a Ski
//! Resort on an unworkable Mountain at `0.0`, and `native_culture_ski_resort_jobs`
//! hard-gates live Mountain Ski Resort jobs to `VictoryTarget::Culture`. Under
//! Gathering Storm, crossing from Content (`0..=2`) to Happy (`+3..+4`, `+10%`
//! all yields) or Ecstatic (`>=+5`, `+20%` all yields) — or climbing out of
//! negative-Amenity yield penalties (`-10%` to `-20%`) — compounds Production,
//! Science, Culture, Gold, and Faith empire-wide at zero maintenance cost.

use super::*;
use std::collections::{BTreeSet, VecDeque};

const MAX_STAGING_STEPS: usize = 6;
const ECSTATIC_SURPLUS: i64 = 5;

fn gathering_storm_yield_pct(surplus: i64) -> f64 {
    if surplus >= 5 {
        0.20
    } else if surplus >= 3 {
        0.10
    } else if surplus >= 0 {
        0.0
    } else if surplus >= -2 {
        -0.10
    } else if surplus >= -4 {
        -0.15
    } else {
        -0.20
    }
}

fn improvement_amenity_grant(g: &Game, pid: usize, cid: u32, pos: Pos, improvement: &str) -> f64 {
    let Some(spec) = g.rules.improvements.get(improvement) else {
        return 0.0;
    };
    let mut gain = spec.effects.get("amenity").copied().unwrap_or(0.0);
    if improvement == "city_park" {
        let water_bonus = spec
            .effects
            .get("adjacent_water_amenity")
            .copied()
            .unwrap_or(0.0);
        if water_bonus > 0.0
            && g.nbrs(pos)
                .into_iter()
                .any(|n| g.map.get(n).is_some_and(|t| g.rules.is_water(t)))
        {
            gain += water_bonus;
        }
    }
    if improvement == "mound" {
        let cap = if g.players[pid]
            .civics
            .contains(&crate::name!("natural_history"))
        {
            2
        } else {
            1
        };
        let existing_other_mounds = g
            .map
            .tiles
            .iter()
            .filter(|(&other_pos, tile)| {
                other_pos != pos
                    && tile.owner_city == Some(cid)
                    && tile.improvement.as_deref() == Some("mound")
            })
            .count();
        if existing_other_mounds < cap {
            gain += 1.0;
        }
    }
    gain
}

fn amenity_need_score(base_surplus: i64, gain: f64, city_pop: i32, unworkable: bool) -> f64 {
    if gain <= 0.0 || base_surplus >= ECSTATIC_SURPLUS {
        return 0.0;
    }
    let delta = gain.round().max(1.0) as i64;
    let after_surplus = base_surplus + delta;
    let pct_step = (gathering_storm_yield_pct(after_surplus)
        - gathering_storm_yield_pct(base_surplus))
    .max(0.0);
    let per_amenity = if base_surplus < 0 {
        9.5
    } else if base_surplus < 3 {
        6.5
    } else {
        5.5
    };
    let effective_gain = (ECSTATIC_SURPLUS - base_surplus).min(delta) as f64;
    let size_scale = 1.0 + f64::from(city_pop.clamp(1, 16)) * 0.05;
    let tier_bonus = pct_step * 90.0 * size_scale;
    let free_tile_bonus = if unworkable { 2.5 } else { 0.0 };
    (effective_gain * per_amenity * size_scale) + tier_bonus + free_tile_bonus
}

impl AdvancedAi {
    /// Additive value for improvements that grant local City Amenities
    /// (`ski_resort`, `golf_course`, `ice_hockey_rink`, waterfront `city_park`,
    /// first-per-city `mound`). Zero when `builders_price_amenity_improvements`
    /// is off or when the owning city is already Ecstatic (`>= +5`).
    /// Never reads `tile_appeal`, keeping non-Culture appeal lookups lazy.
    pub(super) fn amenity_improvement_bonus(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
        _strategy: GrandStrategy,
    ) -> f64 {
        if !self.builders_price_amenity_improvements {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        let Some(cid) = tile.owner_city else {
            return 0.0;
        };
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.owner != pid {
            return 0.0;
        }
        let gain = improvement_amenity_grant(g, pid, cid, pos, improvement);
        if gain <= 0.0 {
            return 0.0;
        }
        let current_surplus = g.city_amenity_surplus(city);
        let existing_gain = tile
            .improvement
            .as_deref()
            .map(|imp| improvement_amenity_grant(g, pid, cid, pos, imp))
            .unwrap_or(0.0);
        let base_surplus = current_surplus - existing_gain.round() as i64;
        let unworkable = g
            .rules
            .improvements
            .get(improvement)
            .and_then(|spec| spec.effects.get("unworkable"))
            .copied()
            .unwrap_or(0.0)
            > 0.0;
        amenity_need_score(base_surplus, gain, city.pop, unworkable)
    }

    /// Spare live Builder Ski Resort jobs for non-Culture victory lanes when
    /// owned Mountains belong to cities below Ecstatic (`surplus < 5`).
    pub(super) fn native_all_lane_ski_resort_jobs(
        &self,
        g: &Game,
        pid: usize,
        busy: &BTreeSet<u32>,
        blocked: &BTreeSet<Pos>,
    ) -> Vec<(u32, Pos, Option<Pos>)> {
        if !self.builders_price_amenity_improvements
            || !g.players[pid]
                .civics
                .contains(&crate::name!("professional_sports"))
        {
            return Vec::new();
        }
        let ski = crate::name!("ski_resort");
        let sites: Vec<(Pos, f64)> = g
            .map
            .tiles
            .iter()
            .filter_map(|(&pos, tile)| {
                if tile.terrain != "mountain" || tile.improvement.is_some() {
                    return None;
                }
                let cid = tile.owner_city?;
                let city = g.cities.get(&cid)?;
                if city.owner != pid {
                    return None;
                }
                let surplus = g.city_amenity_surplus(city);
                if surplus >= ECSTATIC_SURPLUS || !g.valid_improvements(pid, pos).contains(&ski) {
                    return None;
                }
                let score = amenity_need_score(surplus, 1.0, city.pop, true);
                (score > 0.0).then_some((pos, score))
            })
            .collect();
        if sites.is_empty() {
            return Vec::new();
        }
        let visible = self.battlefront_visibility(g, pid);
        let hostiles: Vec<_> = g
            .units
            .values()
            .filter(|u| {
                u.owner != pid
                    && g.is_at_war(pid, u.owner)
                    && g.rules.units[u.kind].class == "military"
                    && g.sees(&visible, u.pos)
                    && g.unit_visible_to(u.id, pid)
            })
            .map(|u| (u.pos, g.unit_max_moves(u.id).ceil() as i32 + 2))
            .collect();
        let mut reserved_sites = BTreeSet::new();
        let mut reserved_steps = BTreeSet::new();
        let mut jobs = Vec::new();
        for unit in g.units.values().filter(|u| {
            u.owner == pid
                && u.kind == "builder"
                && u.charges > 0
                && u.moves_left > 0.0
                && !busy.contains(&u.id)
                && g.map
                    .get(u.pos)
                    .is_some_and(|t| !g.rules.is_water(t) && t.terrain != "mountain")
        }) {
            let reach = self.barbarian_reach(g, pid, unit.pos, MAX_STAGING_STEPS as i32 + 8);
            let safe = |pos| {
                self.civilian_safe_at(g, pid, unit.id, pos, &reach)
                    && !hostiles
                        .iter()
                        .any(|&(at, radius)| g.wdist(pos, at) <= radius)
            };
            if !safe(unit.pos) {
                continue;
            }
            let walkable = |pos| {
                !blocked.contains(&pos)
                    && !reserved_steps.contains(&pos)
                    && g.map.get(pos).is_some_and(|t| {
                        t.terrain != "mountain"
                            && !g.rules.is_water(t)
                            && t.owner_city
                                .and_then(|cid| g.cities.get(&cid))
                                .is_some_and(|c| c.owner == pid)
                    })
                    && g.unit_can_traverse(unit.id, pos)
                    && safe(pos)
                    && !g.units.values().any(|other| {
                        other.id != unit.id
                            && other.pos == pos
                            && g.rules.units[other.kind].class != "military"
                    })
            };
            let mut queue = VecDeque::from([(unit.pos, 0usize, None)]);
            let mut seen = BTreeSet::from([unit.pos]);
            let mut best: Option<(f64, Pos, Option<Pos>)> = None;
            while let Some((staging, steps, first)) = queue.pop_front() {
                for &(site, site_score) in &sites {
                    if g.wdist(staging, site) != 1
                        || reserved_sites
                            .iter()
                            .any(|&other| g.wdist(site, other) <= 1)
                    {
                        continue;
                    }
                    let value = site_score / (steps + 1) as f64;
                    if best.as_ref().is_none_or(|&(old, old_site, old_first)| {
                        value > old || (value == old && (site, first) < (old_site, old_first))
                    }) {
                        best = Some((value, site, first));
                    }
                }
                if steps == MAX_STAGING_STEPS {
                    continue;
                }
                for next in g.nbrs(staging) {
                    if seen.contains(&next)
                        || !walkable(next)
                        || (steps == 0 && !g.can_move(unit.id, next))
                    {
                        continue;
                    }
                    seen.insert(next);
                    queue.push_back((next, steps + 1, first.or(Some(next))));
                }
            }
            if let Some((_, site, first)) = best {
                reserved_sites.insert(site);
                reserved_steps.insert(first.unwrap_or(unit.pos));
                jobs.push((unit.id, site, first));
            }
        }
        jobs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mountain_city_fixture(pop: i32) -> (Game, u32, Pos, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_932, 200, 0, false);
        g.units.clear();
        g.turn = 140;
        let cap_pos = crate::hex::offset_to_axial(8, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        g.cities.get_mut(&cap).unwrap().pop = pop;
        g.players[0]
            .civics
            .insert(crate::name!("professional_sports"));
        let ring1: Vec<Pos> = g.nbrs(cap_pos).into_iter().collect();
        let mountain = ring1[0];
        let staging = ring1
            .iter()
            .copied()
            .find(|&p| p != mountain && g.wdist(p, mountain) == 1)
            .expect("adjacent ring-1 staging hex");
        for &p in &[staging, mountain] {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cap);
                tile.feature = None;
                tile.resource = None;
                tile.improvement = None;
                tile.district = None;
            }
            if !g.cities[&cap].owned_tiles.contains(&p) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
            }
        }
        if let Some(tile) = g.map.tiles.get_mut(&staging) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
        }
        if let Some(tile) = g.map.tiles.get_mut(&mountain) {
            tile.terrain = crate::name!("mountain");
            tile.hills = false;
        }
        let builder = g.spawn_test_unit("builder", 0, staging);
        g.units.get_mut(&builder).unwrap().charges = 3;
        g.board_written();
        (g, cap, mountain, builder)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().builders_price_amenity_improvements);
        assert!(!AdvancedAi::legacy().builders_price_amenity_improvements);
        let mut ai = AdvancedAi::new();
        ai.enable_builders_price_amenity_improvements();
        assert!(ai.builders_price_amenity_improvements);
        ai.disable_builders_price_amenity_improvements();
        assert!(!ai.builders_price_amenity_improvements);
    }

    #[test]
    fn science_lane_prices_ski_resort_amenity_when_below_ecstatic_and_skips_at_ecstatic() {
        let (mut g, cap, mountain, _) = mountain_city_fixture(10);
        assert!(
            g.city_amenity_surplus(&g.cities[&cap]) < ECSTATIC_SURPLUS,
            "pop-10 capital without extra amenities starts below Ecstatic"
        );

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_builders_price_amenity_improvements();

        let off_val = off.improvement_value(&g, 0, mountain, "ski_resort", GrandStrategy::Science);
        let on_val = on.improvement_value(&g, 0, mountain, "ski_resort", GrandStrategy::Science);
        assert_eq!(off_val, 0.0, "off: non-Culture prices ski_resort at 0.0");
        assert!(
            on_val >= 10.0,
            "on: non-Culture prices ski_resort amenity value on pop-10 city, got {on_val:.1}"
        );

        // Once city is already Ecstatic (+5 or more), do not spend extra charges.
        // Each unique Luxury grants +1 Amenity to up to 4 cities, so 5 unique
        // improved Luxuries plus the Palace (+1) at pop 1 (0 required) reach +6.
        g.cities.get_mut(&cap).unwrap().pop = 1;
        let ring2: Vec<Pos> = g
            .wdisk(g.cities[&cap].pos, 2)
            .into_iter()
            .filter(|&p| {
                p != g.cities[&cap].pos && p != mountain && g.wdist(g.cities[&cap].pos, p) == 2
            })
            .collect();
        for (&pos, &lux) in ring2.iter().zip(
            [
                crate::name!("wine"),
                crate::name!("silk"),
                crate::name!("dyes"),
                crate::name!("coffee"),
                crate::name!("tea"),
            ]
            .iter(),
        ) {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("grassland");
                tile.hills = false;
                tile.feature = None;
                tile.district = None;
                tile.owner_city = Some(cap);
                tile.resource = Some(lux);
                tile.improvement = Some(crate::name!("plantation"));
            }
            if !g.cities[&cap].owned_tiles.contains(&pos) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(pos);
            }
        }
        g.board_written();
        assert!(
            g.city_amenity_surplus(&g.cities[&cap]) >= ECSTATIC_SURPLUS,
            "expected Ecstatic (>= {ECSTATIC_SURPLUS}), got {}",
            g.city_amenity_surplus(&g.cities[&cap])
        );
        let ecstatic_val =
            on.improvement_value(&g, 0, mountain, "ski_resort", GrandStrategy::Science);
        assert_eq!(
            ecstatic_val, 0.0,
            "on: Ecstatic city does not price redundant ski_resort"
        );
    }

    #[test]
    fn non_culture_live_builder_builds_ski_resort_from_adjacent_tile() {
        let (g, _cap, mountain, builder) = mountain_city_fixture(10);
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_builders_price_amenity_improvements();

        assert!(
            off.native_culture_ski_resort_jobs(&g, 0, &BTreeSet::new(), &BTreeSet::new())
                .is_empty(),
            "off: non-Culture lane never dispatches live ski resort jobs"
        );
        assert_eq!(
            on.native_culture_ski_resort_jobs(&g, 0, &BTreeSet::new(), &BTreeSet::new()),
            vec![(builder, mountain, None)],
            "on: Science lane dispatches spare adjacent Builder to build mountain Ski Resort"
        );
    }
}
