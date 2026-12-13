//! Restore a worked improvement a spare Builder can reach this turn.

use super::*;

impl AdvancedAi {
    /// A pillaged Farm is already a Farm to the improvement scorer. Its
    /// repair costs no charge. The normal on-site repair above needs the
    /// Builder to get there first. At peace, give an otherwise idle Builder
    /// a safe one-turn walk, including a few extra tiles along a road.
    pub(super) fn idle_builder_repair(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        reserved: &HashSet<Pos>,
    ) -> bool {
        if !self.builders_work_through_raiders || !self.builder_barbarian_safety {
            return false;
        }
        // After Professional Sports a Culture Builder with no on-tile job
        // can still build on an adjacent mountain. The native Ski Resort
        // pass runs after ordinary Builder orders and needs this unit free.
        if self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && g.players[pid]
                .civics
                .contains(&crate::name!("professional_sports"))
        {
            return false;
        }
        let unit = &g.units[&uid];
        if unit.moves_left <= 0.0
            || unit.moves_left < g.unit_max_moves(uid)
            || unit.linked_to.is_some()
            || self.builder_support.contains_key(&uid)
            || g.players.iter().any(|p| {
                p.id != pid
                    && p.alive
                    && !p.is_barbarian
                    && !p.is_free_city
                    && g.is_at_war(pid, p.id)
            })
        {
            return false;
        }
        let from = unit.pos;
        let choice = {
            let _memo = g.query_memo();
            let mut threats = None;
            let mut best = None;
            g.map.for_each_disk(from, 4, |pos| {
                if pos == from
                    || g.repairable_improvement_owner(pos) != Some(pid)
                    || reserved.contains(&pos)
                {
                    return;
                }
                let tile = &g.map.tiles[&pos];
                let Some(city) = tile.owner_city else { return };
                if !self.city_works_the_tile(g, pid, city, pos) {
                    return;
                }
                let Some(path) = g.path_to(uid, pos) else {
                    return;
                };
                let (danger, visible) = threats.get_or_insert_with(|| {
                    (
                        self.barbarian_reach(g, pid, from, civilian_safety::REACH_SCAN_RADIUS),
                        self.visible_barbarian_capture_threats(
                            g,
                            pid,
                            &self.battlefront_visibility(g, pid),
                        ),
                    )
                });
                if path.iter().any(|&step| {
                    let plot = &g.map.tiles[&step];
                    plot.flooded
                        || plot.submerged
                        || g.rules.is_water(plot)
                        || (!g.host_observed.is_empty() && !g.host_observed.contains(&step))
                        || plot
                            .owner_city
                            .and_then(|id| g.cities.get(&id))
                            .is_none_or(|c| c.owner != pid)
                        || BasicAi::movement_hazard_damage(g, pid, step) > 0.0
                        || danger.covers(g, step)
                        || Self::barbarian_capture_reaches(g, step, visible)
                }) {
                    return;
                }
                // Prefer a short walk, then a resource and a stable plot tie.
                let key = (path.len(), tile.resource.is_none(), pos);
                if best.is_none_or(|old| key < old) {
                    best = Some(key);
                }
            });
            best
        };
        let Some((steps, _, pos)) = choice else {
            return false;
        };
        let moved = if steps == 1 {
            self.base.path_move(g, pid, uid, pos)
        } else {
            self.base.path_walk_to(g, pid, uid, pos)
        };
        if !moved {
            return false;
        }
        think!(self.journal(), Expansion, Decision, "Builder goes to repair a worked improvement";
            "the regular jobs are blocked or finished and the repair is safely reachable this turn"; pos);
        self.builder_targets.insert(uid, pos);
        if g.units
            .get(&uid)
            .is_some_and(|u| u.pos == pos && u.moves_left > 0.0)
            && g.apply(pid, &Action::RepairImprovement { unit: uid })
                .is_ok()
        {
            self.builder_targets.remove(&uid);
        }
        true
    }
}

#[cfg(test)]
mod tests;
