//! `builders-repair-before-spending-charges`: dispatch Builders to safely walk
//! to and repair nearby pillaged own improvements (`Action::RepairImprovement`,
//! which costs zero Builder charges) before burning Builder charges on new
//! improvements — especially when a Builder is on its final charge.
//!
//! Why: In Civilization VI, repairing a pillaged Luxury Plantation, Strategic
//! Mine, Lumber Mill, Quarry, Pasture, or Farm costs 0 Builder charges and
//! restores full yields / +4 Amenities / Strategic income in 1 turn. On `main`,
//! `builders.rs` only calls `Action::RepairImprovement` if a Builder happens to
//! already stand on a pillaged tile (or for narrow wartime strategic deposits),
//! and `for_each_worthwhile_improvement_with_ctx` skips already-improved tiles
//! even when pillaged. Consequently, pillaged Luxuries and productive Mines
//! from barbarian raids, wars, floods, or volcanoes stay broken while 1-charge
//! Builders burn their last charge on empty tiles and disappear.

use super::*;
use std::collections::HashSet;

const MULTI_CHARGE_REPAIR_RADIUS: i32 = 5;
const LAST_CHARGE_REPAIR_RADIUS: i32 = 8;

impl AdvancedAi {
    /// Walk to and repair the highest-value safe pillaged own improvement
    /// within travel range before consuming Builder charges on new work.
    /// Exact no-op (`None`) while `builders_repair_before_spending_charges`
    /// is off.
    pub(super) fn free_repair_builder_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
    ) -> Option<bool> {
        if !self.builders_repair_before_spending_charges || !self.plays_planning_rules() {
            return None;
        }
        let builder = g.units.get(&uid)?;
        if builder.owner != pid || builder.moves_left <= 0.0 {
            return None;
        }
        let current = builder.pos;
        let charges = builder.charges;
        if g.repairable_improvement_owner(current) == Some(pid) {
            self.builder_targets.remove(&uid);
            return Some(
                g.apply(pid, &Action::RepairImprovement { unit: uid })
                    .is_ok(),
            );
        }

        let max_dist = if charges <= 1 {
            LAST_CHARGE_REPAIR_RADIUS
        } else {
            MULTI_CHARGE_REPAIR_RADIUS
        };

        let mut reserved: HashSet<Pos> = self
            .builder_targets
            .iter()
            .filter(|(other, _)| **other != uid && g.units.contains_key(other))
            .map(|(_, pos)| *pos)
            .collect();
        if let Some((tile, until)) = self.builder_avoid.get(&uid) {
            if g.turn < *until {
                reserved.insert(*tile);
            }
        }

        let reach = self
            .builder_reach_safety_on()
            .then(|| self.builder_reach(g, pid, current, civilian_safety::REACH_SCAN_RADIUS));
        let job_out_of_reach = |pos: Pos| {
            reach
                .as_ref()
                .is_none_or(|reach| self.builder_job_out_of_reach(g, pid, uid, pos, reach))
        };

        let free_charge_bonus = if charges <= 1 { 32.0 } else { 18.0 };
        let mut best: Option<(f64, Pos)> = None;
        {
            let _memo = g.query_memo();
            for city in g.cities.values().filter(|c| c.owner == pid) {
                for &pos in &city.owned_tiles {
                    if pos == current || reserved.contains(&pos) {
                        continue;
                    }
                    if g.repairable_improvement_owner(pos) != Some(pid) {
                        continue;
                    }
                    let dist = g.wdist(current, pos);
                    if dist <= 0 || dist > max_dist {
                        continue;
                    }
                    if !job_out_of_reach(pos) || !g.unit_can_traverse(uid, pos) {
                        continue;
                    }
                    let blocked_by_civilian = g.units.values().any(|other| {
                        other.id != uid
                            && other.pos == pos
                            && g.rules.units[other.kind].class != "military"
                    });
                    if blocked_by_civilian {
                        continue;
                    }
                    let Some(tile) = g.map.get(pos) else {
                        continue;
                    };
                    let Some(imp) = tile.improvement else {
                        continue;
                    };
                    let base = self.improvement_value(g, pid, pos, imp.as_str(), strategy);
                    let resource_bonus = tile
                        .resource
                        .and_then(|res| g.rules.resources.get(res))
                        .map_or(0.0, |spec| match spec.class.as_str() {
                            "strategic" => 26.0,
                            "luxury" => 22.0,
                            _ => 4.0,
                        });
                    let score = base + free_charge_bonus + resource_bonus - f64::from(dist) * 3.5;
                    if score <= 0.0 {
                        continue;
                    }
                    if best.is_none_or(|(old_score, old_pos)| {
                        score > old_score || (score == old_score && pos < old_pos)
                    }) {
                        best = Some((score, pos));
                    }
                }
            }
        }

        let (_, target) = best?;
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
            && g.repairable_improvement_owner(target) == Some(pid)
            && g.apply(pid, &Action::RepairImprovement { unit: uid })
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

    fn pillaged_mine_fixture() -> (Game, Pos, Pos, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_939, 200, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 45;
        let cap_pos = crate::hex::offset_to_axial(8, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        g.players[0].techs.insert(crate::name!("mining"));

        let ring1: Vec<Pos> = g.nbrs(cap_pos).into_iter().collect();
        let builder_pos = ring1[0];
        let pillaged_pos = ring1
            .iter()
            .copied()
            .find(|&p| p != builder_pos && g.wdist(p, builder_pos) == 1)
            .expect("adjacent pillaged tile");

        // Flat unimproved grassland where the Builder stands (so without this
        // gene the Builder burns its last charge on a Farm right here!).
        if let Some(tile) = g.map.tiles.get_mut(&builder_pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.pillaged = false;
            tile.owner_city = Some(cap);
        }
        // Adjacent pillaged Mine on a hill — free 0-charge repair!
        if let Some(tile) = g.map.tiles.get_mut(&pillaged_pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = Some(crate::name!("mine"));
            tile.district = None;
            tile.pillaged = true;
            tile.flooded = false;
            tile.owner_city = Some(cap);
        }
        let city = g.cities.get_mut(&cap).unwrap();
        for p in [builder_pos, pillaged_pos] {
            if !city.owned_tiles.contains(&p) {
                city.owned_tiles.push(p);
            }
        }
        let stale: Vec<u32> = g
            .units
            .values()
            .filter(|u| u.pos == builder_pos || u.pos == pillaged_pos)
            .map(|u| u.id)
            .collect();
        for id in stale {
            g.remove_unit(id);
        }
        let builder = g.spawn_test_unit("builder", 0, builder_pos);
        g.units.get_mut(&builder).unwrap().charges = 1;
        g.units.get_mut(&builder).unwrap().moves_left = 2.0;
        g.board_written();
        (g, builder_pos, pillaged_pos, builder)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().builders_repair_before_spending_charges);
        assert!(!AdvancedAi::legacy().builders_repair_before_spending_charges);
        let mut ai = AdvancedAi::new();
        ai.enable_builders_repair_before_spending_charges();
        assert!(ai.builders_repair_before_spending_charges);
        ai.disable_builders_repair_before_spending_charges();
        assert!(!ai.builders_repair_before_spending_charges);
    }

    #[test]
    fn last_charge_builder_repairs_adjacent_pillaged_mine_without_spending_charge() {
        let (mut g_off, _builder_pos, pillaged_pos, builder) = pillaged_mine_fixture();
        let mut g_on = g_off.clone();

        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off
            .free_repair_builder_step(&mut g_off, 0, builder, GrandStrategy::Science)
            .is_none());
        assert!(g_off.map.tiles[&pillaged_pos].pillaged);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_builders_repair_before_spending_charges();
        assert_eq!(
            on.free_repair_builder_step(&mut g_on, 0, builder, GrandStrategy::Science),
            Some(true),
            "on: last-charge Builder walks to adjacent pillaged Mine and repairs it for free"
        );
        assert_eq!(
            g_on.units[&builder].pos, pillaged_pos,
            "Builder stepped onto the pillaged Mine"
        );
        assert_eq!(
            g_on.units[&builder].charges, 1,
            "RepairImprovement preserved the Builder's last charge"
        );
        assert!(
            !g_on.map.tiles[&pillaged_pos].pillaged,
            "pillaged Mine was repaired on arrival"
        );
    }
}
