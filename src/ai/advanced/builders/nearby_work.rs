//! When the preferred job cannot be approached, check the six adjacent tiles.
//! A route can also fail across turns. In 162503Z a Builder walked between
//! two tiles through turn 68 without spending any of its three charges.
//! In 154906Z two Builders sat in Aachen while a Galley covered the Honey
//! and Whales. The city worked unimproved Wheat on the other side of town.

use super::*;

impl AdvancedAi {
    /// Treat a repeated step without progress like a blocked route. Use
    /// the decision's best distance, so walking back after a retreat does
    /// not reset the clock. A new job or actual approach always gets its
    /// chance before nearby work, as does the final step onto the job.
    pub(super) fn builder_job_has_stalled(&self, g: &Game, uid: u32, site: Pos) -> bool {
        use super::super::commitments::{Kind, Owner, Target, STALL_TURNS};
        if !self.builders_work_through_raiders {
            return false;
        }
        let Some(job) = self.commitments.open_for(Kind::Improve, Owner::Unit(uid)) else {
            return false;
        };
        if job.target != Target::Tile(site)
            || job.observed_turn.checked_add(1) != Some(g.turn)
            || g.turn.saturating_sub(job.best_turn) < STALL_TURNS
        {
            return false;
        }
        let distance = g.wdist(g.units[&uid].pos, site);
        distance > 1 && distance >= job.best
    }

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
            // Either movement policy can strand a Builder. The detour
            // checks remembered raiders and visible ships below even when
            // the regular march only checks the reach of wartime enemies.
            || !(self.builder_barbarian_safety || self.builder_reach_safety_on())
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
        let stalled = self.builder_job_has_stalled(g, uid, blocked);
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
                        // Leave a passable route only for work that can
                        // spend a charge today. A costly hill can wait.
                        || (stalled && g.step_cost_for(uid, from, pos) >= g.units[&uid].moves_left)
                        || BasicAi::movement_hazard_damage(g, pid, pos) > 0.0
                    {
                        return None;
                    }
                    let worked = self.city_works_the_tile(g, pid, city, pos);
                    // A stalled route can still open up. Spend the charge
                    // before trying it again only for an immediate yield.
                    if !worked && (stalled || tile.resource.is_none()) {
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
