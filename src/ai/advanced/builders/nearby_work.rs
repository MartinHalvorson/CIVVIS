//! When the preferred job cannot be approached, check the six adjacent tiles.
//! In 154906Z two Builders sat in Aachen while a Galley covered the Honey
//! and Whales. The city worked unimproved Wheat on the other side of town.

use super::*;

impl AdvancedAi {
    /// A last resort for `builders-work-through-raiders`. Never send a
    /// partially moved Builder off its route just because the next hill
    /// costs more movement than remains this turn.
    pub(super) fn builder_takes_nearby_work(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
        blocked: Pos,
        reserved: &HashSet<Pos>,
    ) -> bool {
        if !self.builders_work_through_raiders
            || !self.builder_barbarian_safety
            || g.units[&uid].moves_left <= 0.0
            || g.units[&uid].moves_left < g.unit_max_moves(uid)
            // The Free Cities player exists even when it has no units or
            // cities. Its permanent hostility is not a declared war.
            || g.players.iter().any(|p| {
                p.id != pid && p.alive && !p.is_barbarian && !p.is_free_city && g.is_at_war(pid, p.id)
            })
        {
            return false;
        }
        let from = g.units[&uid].pos;
        let choice = {
            let _memo = g.query_memo();
            let mut threats = None;
            g.nbrs(from)
                .into_iter()
                .filter(|&pos| pos != blocked && !reserved.contains(&pos))
                .filter_map(|pos| {
                    let tile = g.map.get(pos)?;
                    let city = tile.owner_city?;
                    if g.cities.get(&city)?.owner != pid
                        || g.rules.is_water(tile)
                        || tile.improvement.is_some()
                        || !g.can_move(uid, pos)
                        || BasicAi::movement_hazard_damage(g, pid, pos) > 0.0
                    {
                        return None;
                    }
                    let worked = self.city_works_the_tile(g, pid, city, pos);
                    if !worked && tile.resource.is_none() {
                        return None;
                    }
                    let improvement = self
                        .worthwhile_improvements(g, pid, pos, strategy)
                        .into_iter()
                        .next()?;
                    // Keep both the civilian reach (including remembered
                    // raiders) and the Builder's stationary ship check.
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
                    if danger.covers(g, pos) || Self::barbarian_capture_reaches(g, pos, visible) {
                        return None;
                    }
                    let value = self.production_foundation_improvement_value(
                        g,
                        pid,
                        pos,
                        &improvement,
                        strategy,
                        self.city_production_foundation_shortfall(g, pid, city),
                    );
                    Some((worked, value, pos, improvement))
                })
                .max_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.total_cmp(&b.1))
                        .then_with(|| b.2.cmp(&a.2))
                })
        };
        let Some((_, _, pos, improvement)) = choice else {
            return false;
        };
        if !self.base.path_move(g, pid, uid, pos) {
            return false;
        }
        self.builder_targets.insert(uid, pos);
        think!(self.journal(), Expansion, Decision, "Builder takes nearby work";
            "builders-work-through-raiders: the route to {blocked:?} is blocked and {pos:?} has safe work one step away"; pos);
        // A second search from the new tile can immediately walk past
        // this job. Use the remaining movement on the work we checked.
        // A costly step leaves the target in place for the next turn.
        if g.units
            .get(&uid)
            .is_some_and(|u| u.pos == pos && u.moves_left > 0.0)
            && g.apply(
                pid,
                &Action::Improve {
                    unit: uid,
                    improvement,
                },
            )
            .is_ok()
        {
            self.builder_targets.remove(&uid);
            self.note_first_luxury_opened(g, pid, pos, &improvement);
        }
        true
    }
}

#[cfg(test)]
mod tests;
