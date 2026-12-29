//! Find work after the live host vetoes a walk into capture range.

use super::*;

impl AdvancedAi {
    /// Map the current export's native ids and offset plots onto this plan.
    /// A new frame with no holds releases the old ones.
    pub fn observe_held_builder_steps(
        &mut self,
        g: &Game,
        mapped: &BTreeMap<u32, i64>,
        held: &BTreeSet<(i64, Pos)>,
    ) {
        self.held_builder_steps.clear();
        if held.is_empty() {
            return;
        }
        for (&uid, &native) in mapped {
            let Some(u) = g
                .units
                .get(&uid)
                .filter(|u| u.owner == 0 && u.kind == "builder")
            else {
                continue;
            };
            for &(_, (x, y)) in held.iter().filter(|(id, _)| *id == native) {
                self.held_builder_steps
                    .entry(uid)
                    .or_insert_with(|| (u.pos, BTreeSet::new()))
                    .1
                    .insert(crate::hex::offset_to_axial(x, y));
            }
        }
    }

    /// The host can hold a walk that succeeded on the planning board. Its
    /// next frame can still spend the Builder's turn. Preserve the normal
    /// priorities for escape, planned projects and work on the current plot.
    pub(super) fn work_after_held_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        strategy: GrandStrategy,
        reserved: &FastSet<Pos>,
    ) -> bool {
        let Some((from, held)) = self.held_builder_steps.get(&uid) else {
            return false;
        };
        let unit = &g.units[&uid];
        let at_non_barb_war = g.players.iter().any(|p| {
            p.id != pid && p.alive && !p.is_barbarian && !p.is_free_city && g.is_at_war(pid, p.id)
        });
        if !self.builders_work_through_raiders
            || unit.pos != *from
            || unit.moves_left <= 0.0
            || unit.moves_left < g.unit_max_moves(uid)
            || unit.linked_to.is_some()
            || self.builder_support.contains_key(&uid)
            || (at_non_barb_war && !self.plays_planning_rules())
        {
            return false;
        }
        let planning_rules = self.plays_planning_rules();
        let choice = {
            let _memo = g.query_memo();
            let known = self.battlefront_visibility(g, pid);
            let reach = self.barbarian_reach(g, pid, *from, civilian_safety::REACH_SCAN_RADIUS);
            let war_reach = (planning_rules && at_non_barb_war)
                .then(|| self.builder_reach(g, pid, *from, civilian_safety::REACH_SCAN_RADIUS));
            let threats = self.visible_barbarian_capture_threats(g, pid, &known);
            // The control mod also uses BaseMoves when no native path is
            // available. Avoid spending the retry inside that same radius, and
            // during major/minor wars also guard against visible war soldiers.
            let nearby: Vec<_> = g
                .units
                .values()
                .filter_map(|u| {
                    let hostile = Some(u.owner) == g.barb_pid
                        || (planning_rules
                            && at_non_barb_war
                            && u.owner != pid
                            && g.is_at_war(pid, u.owner));
                    if !hostile || !g.sees(&known, u.pos) || !g.unit_visible_to(u.id, pid) {
                        return None;
                    }
                    let spec = &g.rules.units[u.kind];
                    let radius = if u.kind == "scout" {
                        2
                    } else {
                        (spec.moves as i32).max(2)
                    };
                    (spec.class == "military" && g.wdist(*from, u.pos) <= radius + 4)
                        .then_some((u.pos, radius))
                })
                .collect();
            let safe_steps = |pos| {
                let path = g.path_to(uid, pos)?;
                if path.iter().any(|step| {
                    let plot = &g.map.tiles[step];
                    held.contains(step)
                        || !g.host_observed.contains(step)
                        || plot.flooded
                        || plot.submerged
                        || g.rules.is_water(plot)
                        || plot
                            .owner_city
                            .and_then(|id| g.cities.get(&id))
                            .is_none_or(|c| c.owner != pid)
                        || BasicAi::movement_hazard_damage(g, pid, *step) > 0.0
                        || reach.covers(g, *step)
                        || war_reach.as_ref().is_some_and(|wr| wr.covers(g, *step))
                        || Self::barbarian_capture_reaches(g, *step, &threats)
                        || nearby
                            .iter()
                            .any(|&(enemy, radius)| g.wdist(enemy, *step) <= radius)
                }) {
                    return None;
                }
                Some(path.len())
            };
            let ranked = self.builder_jobs_ranked(g, pid, uid, strategy, reserved);
            let pick_job = |max_dist: i32, require_worked_or_resource: bool| {
                ranked.iter().copied().find_map(|pos| {
                    if pos == *from || held.contains(&pos) || g.wdist(*from, pos) > max_dist {
                        return None;
                    }
                    let tile = g.map.get(pos)?;
                    let city = tile.owner_city?;
                    if tile.improvement.is_some()
                        || (require_worked_or_resource
                            && tile.resource.is_none()
                            && !self.city_works_the_tile(g, pid, city, pos))
                    {
                        return None;
                    }
                    safe_steps(pos)?;
                    let improvement = self
                        .worthwhile_improvements(g, pid, pos, strategy)
                        .into_iter()
                        .next()?;
                    Some((
                        pos,
                        Action::Improve {
                            unit: uid,
                            improvement,
                        },
                    ))
                })
            };
            pick_job(4, true).or_else(|| {
                if !planning_rules {
                    return None;
                }
                pick_job(6, false).or_else(|| {
                    // A pillaged plot already has an improvement, so it cannot
                    // appear in the list of new builds. Try a nearby repair only
                    // once that list is exhausted. Check every step as above.
                    g.wdisk(*from, 2)
                        .into_iter()
                        .filter(|pos| {
                            pos != from
                                && !held.contains(pos)
                                && !reserved.contains(pos)
                                && g.host_observed.contains(pos)
                                && g.repairable_improvement_owner(*pos) == Some(pid)
                        })
                        .filter_map(|pos| {
                            let steps = safe_steps(pos)?;
                            (steps <= 2).then_some((steps, pos))
                        })
                        .min()
                        .map(|(_, pos)| (pos, Action::RepairImprovement { unit: uid }))
                })
            })
        };
        let Some((pos, job)) = choice else {
            return false;
        };
        if !self.base.path_walk_to(g, pid, uid, pos) {
            return false;
        }
        think!(self.journal(), Expansion, Decision, "Builder works outside the held route";
            "builders-work-through-raiders: the host held this Builder earlier this turn and {pos:?} has safe work within reach"; pos);
        self.builder_targets.insert(uid, pos);
        if g.units
            .get(&uid)
            .is_some_and(|u| u.pos == pos && u.moves_left > 0.0)
            && g.apply(pid, &job).is_ok()
        {
            self.builder_targets.remove(&uid);
            if let Action::Improve { improvement, .. } = job {
                self.note_first_luxury_opened(g, pid, pos, &improvement);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
