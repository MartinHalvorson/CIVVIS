//! `builders-plant-woods-for-lumber-mills`: after Conservation (or Vietnam's
//! Medieval Faires) and Machinery, plant Woods on barren unimproved flat
//! `grassland`, `plains`, and `tundra` tiles in core cities so the Builder's
//! next charge turns 0-Production flatland into `+3/+4/+5` Production Lumber
//! Mills (plus `+1` Appeal for all adjacent tiles!).
//!
//! **Why (general Civ VI tournament mastery + `builders.rs` audit).**
//! - Stock `victory_conversion.rs` only runs `plant_woods` inside
//!   `tourism_land_reservation` for Culture National Parks. Across Science,
//!   Conquest, Diplomacy, Religion, Expansion, and non-Park Culture cities,
//!   Builders NEVER plant Woods.
//! - In Civ VI tournament play, once Conservation (`plant_woods`) and
//!   Machinery/Steel (`lumber_mill`: `+2/+3/+4` Production on Woods, `+1` extra
//!   next to a River!) are unlocked, planting Woods on barren flat tiles turns
//!   zero-Production flatland around Spaceports, Industrial Zones, and core
//!   cities into high-Production Lumber Mills while simultaneously raising
//!   adjacent Appeal for Neighborhoods, Seaside Resorts, and National Parks.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Hooks via a zero-deletion fallback inside `advanced_builder`
//!   (`src/ai/advanced/builders.rs`) when a Builder has no higher-priority
//!   ordinary improvement job (or stands on a barren unimproved flat tile with
//!   `>= 2` charges in a Spaceport / high-Pop production city where the only
//!   alternative is a low-value Farm).
//! - Plants Woods (`Action::Improve { unit: uid, improvement: "plant_woods" }`)
//!   only on safe, unreserved, unimproved flat `grassland`/`plains`/`tundra`
//!   tiles inside owned rings 1–2 of developed core cities (`pop >= 6` or
//!   holding a Spaceport/Industrial Zone/Campus), preferring Spaceport hubs,
//!   river tiles (`+1` River Lumber Mill Production), `plains`/`tundra`, and
//!   tiles beside Neighborhoods/Preserves/coast.
//! - Once Woods stand, stock `worthwhile_improvements` immediately sees
//!   `"lumber_mill"` on the next charge!
//! - Exact `None` no-op when the gene is off or planning rules are inactive.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Maximum hex distance a Builder walks to plant Woods for a Lumber Mill.
const MAX_PLANT_WOODS_DISTANCE: i32 = 6;

impl AdvancedAi {
    /// Whether `pid` has unlocked both Woods planting (Conservation, or
    /// Vietnam's Medieval Faires) and Lumber Mills (Machinery).
    fn can_plant_lumber_woods(g: &Game, pid: usize) -> bool {
        let techs = &g.players[pid].techs;
        if !techs.contains(&crate::name!("machinery")) {
            return false;
        }
        let civics = &g.players[pid].civics;
        civics.contains(&crate::name!("conservation"))
            || (g.owns_civ_unique(pid, "Vietnam")
                && civics.contains(&crate::name!("medieval_faires")))
    }

    /// Score a barren flat tile `pos` for planting Woods -> Lumber Mill.
    /// Returns `None` if planting Woods is illegal, risky, or undesired here.
    fn plant_lumber_woods_site_score(&self, g: &Game, pid: usize, pos: Pos) -> Option<f64> {
        let tile = g.map.get(pos)?;
        if tile.hills
            || tile.feature.is_some()
            || tile.improvement.is_some()
            || tile.district.is_some()
            || tile.wonder.is_some()
            || tile.resource.is_some()
            || tile.flooded
            || tile.submerged
            || !matches!(tile.terrain.as_str(), "grassland" | "plains" | "tundra")
            || self.conversion.resorts.contains(&pos)
        {
            return None;
        }
        let cid = tile.owner_city?;
        let city = g.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        let dist_to_city = g.wdist(city.pos, pos);
        if dist_to_city > 3 {
            return None;
        }
        let has_spaceport = g.city_has_district_family(city, crate::name!("spaceport"));
        let has_core_district = has_spaceport
            || g.city_has_district_family(city, crate::name!("industrial_zone"))
            || g.city_has_district_family(city, crate::name!("campus"))
            || g.city_has_district_family(city, crate::name!("theater_square"));
        if city.pop < 6 && !has_core_district {
            return None;
        }
        let on_river = tile.river_edges != [false; 6];
        // On lush Grassland in smaller cities without a river, leave room for
        // Farms unless pop >= 8 or Spaceport needs raw Production.
        if tile.terrain == "grassland" && city.pop < 8 && !on_river && !has_spaceport {
            return None;
        }
        if !g
            .builder_operations(pid, pos)
            .iter()
            .any(|op| op == "plant_woods")
        {
            return None;
        }

        let mut score = 20.0;
        if has_spaceport {
            score += 42.0;
        } else if has_core_district {
            score += 16.0;
        }
        if on_river {
            // River Lumber Mills pay +1 extra Production every turn.
            score += 24.0;
        }
        if matches!(tile.terrain.as_str(), "plains" | "tundra") {
            score += 18.0;
        }
        if dist_to_city <= 2 {
            score += 16.0;
        }
        if g.players[pid].techs.contains(&crate::name!("steel")) {
            score += 14.0;
        }
        // Adjacent Neighborhoods, Preserves, or coastal Resort candidates gain
        // +1 Appeal from planted Woods.
        let appeal_neighbors = g
            .nbrs(pos)
            .into_iter()
            .filter(|&n| {
                g.map.get(n).is_some_and(|nt| {
                    nt.district.is_some_and(|d| {
                        matches!(
                            g.district_family(d).as_str(),
                            "neighborhood" | "preserve" | "theater_square"
                        )
                    }) || nt.improvement.is_some_and(|imp| imp == "seaside_resort")
                })
            })
            .count() as f64;
        score += appeal_neighbors * 12.0;
        Some(score)
    }

    /// Fallback Builder step inside `advanced_builder`: when a Builder has no
    /// higher-priority ordinary job, walk to the best barren flat tile within
    /// `MAX_PLANT_WOODS_DISTANCE` and plant Woods so the next charge builds a
    /// high-Production Lumber Mill. Exact `None` when off.
    pub(super) fn plant_woods_for_lumber_mills_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        reserved: &HashSet<Pos>,
    ) -> Option<bool> {
        if !self.builders_plant_woods_for_lumber_mills
            || !self.plays_planning_rules()
            || !Self::can_plant_lumber_woods(g, pid)
        {
            return None;
        }
        let builder = g.units.get(&uid)?;
        if builder.charges <= 0 || builder.moves_left <= 0.0 {
            return None;
        }
        let current = builder.pos;
        let reach = self
            .builder_reach_safety_on()
            .then(|| self.builder_reach(g, pid, current, civilian_safety::REACH_SCAN_RADIUS));

        let mut best: Option<(f64, Pos)> = None;
        let cids: Vec<u32> = g.player_city_ids(pid);
        for cid in cids {
            let owned = g.cities[&cid].owned_tiles.clone();
            for pos in owned {
                if reserved.contains(&pos) {
                    continue;
                }
                let dist = g.wdist(current, pos);
                if dist > MAX_PLANT_WOODS_DISTANCE {
                    continue;
                }
                if reach
                    .as_ref()
                    .is_some_and(|r| !self.builder_job_out_of_reach(g, pid, uid, pos, r))
                {
                    continue;
                }
                let Some(site_score) = self.plant_lumber_woods_site_score(g, pid, pos) else {
                    continue;
                };
                let score = site_score - dist as f64 * 7.5;
                if best.is_none_or(|(old, old_pos)| score > old || (score == old && pos < old_pos))
                {
                    best = Some((score, pos));
                }
            }
        }
        let (_, target) = best?;
        if target == current {
            let applied = g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: crate::name!("plant_woods"),
                    },
                )
                .is_ok();
            if applied {
                self.builder_targets.remove(&uid);
                return Some(true);
            }
            return None;
        }
        let stepped = if self.builder_reach_safety_on() {
            self.builder_step_out_of_reach(g, pid, uid, target)
        } else {
            self.builder_step_toward_barbarian_safe(g, pid, uid, target)
        };
        if !stepped {
            return None;
        }
        if g.units
            .get(&uid)
            .is_some_and(|u| u.pos == target && u.moves_left > 0.0)
            && g.apply(
                pid,
                &Action::Improve {
                    unit: uid,
                    improvement: crate::name!("plant_woods"),
                },
            )
            .is_ok()
        {
            self.builder_targets.remove(&uid);
            return Some(true);
        }
        self.builder_targets.insert(uid, target);
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn barren_spaceport_city_fixture() -> (Game, Pos, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_972, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 175;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);
        let ring1: Vec<Pos> = g.nbrs(cap_pos).into_iter().collect();
        let pad_pos = ring1[0];
        let target_pos = ring1[2];

        for &p in &[pad_pos, target_pos] {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cap);
            }
            if !g.cities[&cap].owned_tiles.contains(&p) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
            }
        }
        g.map.tiles.get_mut(&pad_pos).unwrap().district = Some(crate::name!("spaceport"));
        g.map.tiles.get_mut(&target_pos).unwrap().river_edges[0] = true;
        let city = g.cities.get_mut(&cap).unwrap();
        city.pop = 12;
        city.districts.insert(crate::name!("spaceport"), pad_pos);

        g.players[0].techs.insert(crate::name!("machinery"));
        g.players[0].techs.insert(crate::name!("steel"));
        g.players[0].civics.insert(crate::name!("conservation"));
        let builder = g.spawn_test_unit("builder", 0, target_pos);
        g.units.get_mut(&builder).unwrap().charges = 3;
        g.units.get_mut(&builder).unwrap().moves_left = 2.0;
        g.board_written();
        (g, target_pos, builder)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().builders_plant_woods_for_lumber_mills);
        assert!(!AdvancedAi::legacy().builders_plant_woods_for_lumber_mills);
        let mut ai = AdvancedAi::new();
        ai.enable_builders_plant_woods_for_lumber_mills();
        assert!(ai.builders_plant_woods_for_lumber_mills);
        ai.disable_builders_plant_woods_for_lumber_mills();
        assert!(!ai.builders_plant_woods_for_lumber_mills);
    }

    #[test]
    fn post_conservation_builder_plants_woods_on_barren_river_plains_for_lumber_mill() {
        let (mut g_off, target_pos, builder) = barren_spaceport_city_fixture();
        let mut g_on = g_off.clone();

        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off
            .plant_woods_for_lumber_mills_step(&mut g_off, 0, builder, &HashSet::new())
            .is_none());
        assert_eq!(g_off.map.tiles[&target_pos].feature, None);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_builders_plant_woods_for_lumber_mills();
        assert_eq!(
            on.plant_woods_for_lumber_mills_step(&mut g_on, 0, builder, &HashSet::new()),
            Some(true),
            "on: post-Conservation Builder plants Woods on barren river Plains beside Spaceport"
        );
        assert_eq!(
            g_on.map.tiles[&target_pos].feature,
            Some(crate::name!("forest")),
            "planted Woods now stands ready for a Lumber Mill"
        );
    }
}
