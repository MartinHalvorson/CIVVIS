//! `units-airlift-and-paradrop-to-fronts`:
//!
//! Uses two late-game Civ VI strategic mobility actions that `src/ai/` has
//! never called (`0` hits across `src/ai/`), cutting 3-10 turns of marching
//! during cross-continent wars and frontier emergencies:
//!
//! 1. **Airport / Airstrip Airlift** (`Action::Move` to a distant friendly
//!    Airport Aerodrome or Airstrip via `Game::airlift_destinations`): when a
//!    land military unit has a distant war or defense objective (`wdist >= 7`),
//!    stands on/beside a friendly airlift field, and another friendly airlift
//!    field (or its ring-1 landing tile) lies at least `5` tiles closer to the
//!    objective, airlifts straight into theater.
//! 2. **Spec Ops Paradrop** (`Action::Paradrop`): when a full-move Spec Ops
//!    unit has a distant war objective (`wdist >= 6`), drops onto a visible
//!    land tile at least `4` tiles closer to the objective (preferring tiles
//!    beside pillageable enemy districts and avoiding landing surrounded by
//!    hostile melee/ranged defenders).
//!
//! All legality checks (airfield ownership, Airport building, ZoC, visibility,
//! territory access, stacking) are enforced authoritatively by `g.apply(...)`.
//!
//! Opt-in; off by default.

use super::*;
use crate::shared_sort::SharedSort;

const MIN_OBJ_DIST_FOR_AIRLIFT: i32 = 7;
const MIN_AIRLIFT_SAVINGS: i32 = 5;
const MIN_OBJ_DIST_FOR_PARADROP: i32 = 6;
const MIN_PARADROP_SAVINGS: i32 = 4;
const PARADROP_MAX_SEARCH_RANGE: i32 = 12;

impl AdvancedAi {
    fn tile_is_friendly_airlift_field(g: &Game, pid: usize, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if tile.pillaged {
            return false;
        }
        if tile.improvement == Some(crate::name!("airstrip")) {
            let owner = match tile.owner_city {
                Some(cid) => g.cities.get(&cid).map(|c| c.owner),
                None => tile.improvement_owner,
            };
            if owner == Some(pid) {
                return true;
            }
        }
        tile.district.is_some_and(|district| {
            g.district_family(district) == crate::name!("aerodrome")
                && tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| {
                        city.owner == pid
                            && city.buildings.iter().any(|b| {
                                !city.pillaged_buildings.contains(b)
                                    && g.rules.buildings[b]
                                        .effects
                                        .get("airlift")
                                        .copied()
                                        .unwrap_or(0.0)
                                        > 0.0
                            })
                    })
        })
    }

    fn friendly_airlift_fields(g: &Game, pid: usize) -> Vec<Pos> {
        let mut fields = Vec::new();
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            for (&district, &pos) in &city.districts {
                if g.district_family(district) == crate::name!("aerodrome")
                    && Self::tile_is_friendly_airlift_field(g, pid, pos)
                {
                    fields.push(pos);
                }
            }
            for &pos in &city.owned_tiles {
                if !fields.contains(&pos) && Self::tile_is_friendly_airlift_field(g, pid, pos) {
                    fields.push(pos);
                }
            }
        }
        fields
    }

    fn front_objective_pos(g: &Game, pid: usize, plan: &StrategicPlan) -> Option<Pos> {
        if let Some(cid) = plan.threatened_city {
            if let Some(city) = g.cities.get(&cid) {
                if city.owner == pid {
                    return Some(city.pos);
                }
            }
        }
        if let Some(cid) = plan.target_city {
            if let Some(city) = g.cities.get(&cid) {
                if city.owner != pid && g.is_at_war(pid, city.owner) {
                    return Some(city.pos);
                }
            }
        }
        None
    }

    fn try_airlift_unit(g: &mut Game, pid: usize, uid: u32, target_pos: Pos) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let origin = unit.pos;
        let cur_dist = g.wdist(origin, target_pos);
        if cur_dist < MIN_OBJ_DIST_FOR_AIRLIFT || unit.moves_left <= 0.0 || g.is_embarked(unit) {
            return false;
        }
        let spec = &g.rules.units[unit.kind];
        if matches!(spec.domain.as_deref(), Some("air" | "sea")) {
            return false;
        }
        let fields = Self::friendly_airlift_fields(g, pid);
        if fields.len() < 2 {
            return false;
        }
        // Unit must stand on or beside a departure airlift field.
        if !fields.iter().any(|&f| g.wdist(origin, f) <= 1) {
            return false;
        }
        let mut landing_spots: Vec<(i32, Pos)> = Vec::new();
        for &field in &fields {
            if g.wdist(origin, field) <= 1 {
                continue;
            }
            for spot in g.wdisk(field, 1) {
                let d = g.wdist(spot, target_pos);
                if cur_dist - d >= MIN_AIRLIFT_SAVINGS {
                    landing_spots.push((d, spot));
                }
            }
        }
        landing_spots.sort_by_shared(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        landing_spots.dedup_by_key(|entry| entry.1);
        for (_, to) in landing_spots {
            if g.apply(pid, &Action::Move { unit: uid, to }).is_ok() {
                return true;
            }
        }
        false
    }

    fn try_paradrop_spec_ops(g: &mut Game, pid: usize, uid: u32, target_pos: Pos) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.kind != crate::name!("spec_ops")
            || unit.hp < 50
            || g.is_embarked(unit)
            || unit.moves_left < g.unit_max_moves(uid)
        {
            return false;
        }
        let origin = unit.pos;
        let cur_dist = g.wdist(origin, target_pos);
        if cur_dist < MIN_OBJ_DIST_FOR_PARADROP {
            return false;
        }
        let visible = g.player_visibility_bits(pid);
        let mut candidates: Vec<(i32, i32, Pos)> = Vec::new();
        for spot in g.wdisk(origin, PARADROP_MAX_SEARCH_RANGE) {
            if spot == origin || !g.sees(&visible, spot) {
                continue;
            }
            let Some(tile) = g.map.get(spot) else {
                continue;
            };
            if g.rules.is_water(tile) {
                continue;
            }
            let dist = g.wdist(spot, target_pos);
            let savings = cur_dist - dist;
            if savings < MIN_PARADROP_SAVINGS {
                continue;
            }
            // Prefer flanking/pillage positions (dist 2-3 from target city) and
            // avoid landing right beside multiple visible enemy military units.
            let adjacent_hostiles = g
                .units
                .values()
                .filter(|other| {
                    other.owner != pid
                        && other.hp > 0
                        && g.is_at_war(pid, other.owner)
                        && g.rules.units[other.kind].class == "military"
                        && g.unit_visible_to(other.id, pid)
                        && g.wdist(spot, other.pos) <= 1
                })
                .count() as i32;
            if adjacent_hostiles >= 2 {
                continue;
            }
            let pillage_bonus = if !tile.pillaged
                && (tile.district.is_some() || tile.improvement.is_some())
                && tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|c| c.owner != pid && g.is_at_war(pid, c.owner))
            {
                25
            } else {
                0
            };
            let score = savings * 10 + pillage_bonus
                - adjacent_hostiles * 18
                - if dist <= 1 { 12 } else { 0 };
            candidates.push((score, -dist, spot));
        }
        candidates.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        for (_, _, to) in candidates.into_iter().take(12) {
            if g.apply(pid, &Action::Paradrop { unit: uid, to }).is_ok() {
                return true;
            }
        }
        false
    }

    /// Hook in `src/ai/advanced/units/military_turn.rs` (just before
    /// `marches_to_war`): airlift or paradrop eligible units straight into a
    /// distant theater instead of walking across the map.
    pub(super) fn try_airlift_or_paradrop_to_front(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.units_airlift_and_paradrop_to_fronts || !self.plays_planning_rules() {
            return false;
        }
        let Some(target_pos) = Self::front_objective_pos(g, pid, plan) else {
            return false;
        };
        let techs = &g.players[pid].techs;
        if (techs.contains(&crate::name!("advanced_flight"))
            || techs.contains(&crate::name!("flight")))
            && Self::try_airlift_unit(g, pid, uid, target_pos)
        {
            return true;
        }
        Self::try_paradrop_spec_ops(g, pid, uid, target_pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn airborne_fixture() -> (Game, u32, u32, u32) {
        let mut g = Game::new_full(2, 26, 16, 43_012, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let rear = g.found_city_for(0, crate::hex::offset_to_axial(3, 8), None);
        let front = g.found_city_for(0, crate::hex::offset_to_axial(16, 8), None);
        let enemy = g.found_city_for(1, crate::hex::offset_to_axial(21, 8), None);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
        g.players[0].techs.insert(crate::name!("flight"));
        g.players[0].techs.insert(crate::name!("advanced_flight"));
        g.players[0].techs.insert(crate::name!("plastics"));
        g.players[0].civics.insert(crate::name!("rapid_deployment"));
        // Place Airport Aerodromes in rear and front cities.
        for cid in [rear, front] {
            let aero_pos = g.nbrs(g.cities[&cid].pos).into_iter().next().unwrap();
            if let Some(t) = g.map.tiles.get_mut(&aero_pos) {
                t.owner_city = Some(cid);
                t.district = Some(crate::name!("aerodrome"));
            }
            let city = g.cities.get_mut(&cid).unwrap();
            if !city.owned_tiles.contains(&aero_pos) {
                city.owned_tiles.push(aero_pos);
            }
            city.districts.insert(crate::name!("aerodrome"), aero_pos);
            city.buildings.push(crate::name!("hangar"));
            city.buildings.push(crate::name!("airport"));
        }
        g.board_written();
        (g, rear, front, enemy)
    }

    fn war_plan(target_city: u32) -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(target_city),
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: 0,
        }
    }

    #[test]
    fn off_is_silent() {
        let (mut g, rear, _, enemy) = airborne_fixture();
        let aero = g.cities[&rear]
            .districts
            .get(crate::name!("aerodrome"))
            .copied()
            .unwrap();
        let soldier = g.spawn_unit("infantry", 0, aero);
        let plan = war_plan(enemy);

        let ai = AdvancedAi::new();
        assert!(!ai.units_airlift_and_paradrop_to_fronts);
        assert!(!AdvancedAi::legacy().units_airlift_and_paradrop_to_fronts);
        assert!(!ai.try_airlift_or_paradrop_to_front(&mut g, 0, soldier, &plan));
        assert_eq!(g.units[&soldier].pos, aero);
    }

    #[test]
    fn airlifts_rear_infantry_to_frontline_airport() {
        let (mut g, rear, front, enemy) = airborne_fixture();
        let rear_aero = g.cities[&rear]
            .districts
            .get(crate::name!("aerodrome"))
            .copied()
            .unwrap();
        let front_aero = g.cities[&front]
            .districts
            .get(crate::name!("aerodrome"))
            .copied()
            .unwrap();
        let soldier = g.spawn_unit("infantry", 0, rear_aero);
        let plan = war_plan(enemy);

        let mut ai = AdvancedAi::new();
        ai.enable_units_airlift_and_paradrop_to_fronts();
        assert!(
            ai.try_airlift_or_paradrop_to_front(&mut g, 0, soldier, &plan),
            "Rear infantry on Airport should airlift to frontline Airport"
        );
        assert!(
            g.wdist(g.units[&soldier].pos, front_aero) <= 1,
            "Airlifted unit should land on or beside frontline Airport"
        );
    }

    #[test]
    fn paradrops_spec_ops_toward_visible_enemy_city() {
        let (mut g, _, front, enemy) = airborne_fixture();
        // Remove rear airport so only paradrop is available.
        g.cities.get_mut(&front).unwrap().buildings.clear();
        let start = g.cities[&front].pos;
        let spec_ops = g.spawn_unit("spec_ops", 0, start);
        // Reveal the enemy city area so paradrop destination is legally visible.
        let enemy_pos = g.cities[&enemy].pos;
        g.spawn_unit("scout", 0, crate::hex::offset_to_axial(19, 8));
        g.board_written();
        let mut plan = war_plan(enemy);

        let mut ai = AdvancedAi::new();
        ai.enable_units_airlift_and_paradrop_to_fronts();
        let before = g.wdist(start, enemy_pos);
        // If enemy is at least 6 tiles away, paradrop closes the gap.
        let far_enemy = g.found_city_for(1, crate::hex::offset_to_axial(23, 8), None);
        g.spawn_unit("scout", 0, crate::hex::offset_to_axial(21, 8));
        g.board_written();
        plan.target_city = Some(far_enemy);
        let far_pos = g.cities[&far_enemy].pos;
        let far_before = g.wdist(start, far_pos);
        assert!(far_before >= MIN_OBJ_DIST_FOR_PARADROP && before > 0);
        assert!(
            ai.try_airlift_or_paradrop_to_front(&mut g, 0, spec_ops, &plan),
            "Spec Ops beside airfield should paradrop toward visible distant enemy city"
        );
        assert!(
            g.wdist(g.units[&spec_ops].pos, far_pos) <= far_before - MIN_PARADROP_SAVINGS,
            "Paradrop should cut at least {MIN_PARADROP_SAVINGS} tiles off distance"
        );
    }
}
