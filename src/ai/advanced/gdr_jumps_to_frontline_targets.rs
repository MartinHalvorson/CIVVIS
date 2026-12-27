//! `gdr-jumps-to-frontline-targets`: use `Action::Jump` for Enhanced Mobility
//! Giant Death Robots in all wars, not only the final-war sealed-city case.
//!
//! Currently `Action::Jump` (`MOVE_JUMP` on the live host) is only emitted by
//! `last_civ_standing::final_war_jump_in` for completely sealed cities during
//! the final war. In ordinary late-game wars (Domination pushes, counter-wars,
//! or home defense), an Enhanced Mobility GDR walks around mountains, rivers,
//! coastal straits, and blocking lines even when a 3-tile jump closes directly
//! onto the target city or leaps a terrain barrier.
//!
//! Opt-in gene `gdr-jumps-to-frontline-targets`, off by default
//! (`AdvancedAi::gdr_jumps_to_frontline_targets`). Uses only public/visible
//! map tiles (`g.jump_destinations` already enforces visibility and legal
//! landing) and standard Civ VI GDR mechanics.

use std::collections::BTreeSet;

use super::*;

const MIN_JUMP_HP: i32 = 50;

impl AdvancedAi {
    /// Execute tactical 3-tile GDR jumps toward active war objectives or
    /// threatened home cities. Returns the set of unit ids that jumped so the
    /// normal unit pass does not re-command them. No-op when the gene is off.
    pub(super) fn jump_frontline_gdrs(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        already_ordered: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut jumped = BTreeSet::new();
        if !self.gdr_jumps_to_frontline_targets || !self.plays_planning_rules() {
            return jumped;
        }
        let objectives = self.gdr_jump_objectives(g, pid, plan);
        if objectives.is_empty() {
            return jumped;
        }

        let candidates: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| !already_ordered.contains(uid))
            .filter(|uid| {
                g.units.get(uid).is_some_and(|u| {
                    u.kind == crate::name!("giant_death_robot")
                        && u.hp >= MIN_JUMP_HP
                        && g.jump_reach(u).is_some()
                })
            })
            .collect();

        for uid in candidates {
            let Some(unit) = g.units.get(&uid) else {
                continue;
            };
            let here = unit.pos;
            // Do not waste a full-turn jump if we are already adjacent to an
            // enemy city we can strike or capture right now.
            let adjacent_enemy_city = g.nbrs(here).into_iter().any(|n| {
                g.city_at(n)
                    .is_some_and(|cid| g.is_at_war(pid, g.cities[&cid].owner))
            });
            if adjacent_enemy_city {
                continue;
            }
            let destinations = g.jump_destinations(pid, uid);
            if destinations.is_empty() {
                continue;
            }
            let Some(&goal) = objectives
                .iter()
                .min_by_key(|&&pos| (g.wdist(here, pos), pos))
            else {
                continue;
            };
            let cur_dist = g.wdist(here, goal);
            if cur_dist <= 1 {
                continue;
            }
            // Prefer landing adjacent to the objective or cutting >= 2 hexes
            // off the distance (especially across mountains, water, or walls
            // of blockers where walking is slow or impossible).
            let walk_blocked = g.route_step(uid, goal, 1).is_none();
            let best_landing = destinations
                .into_iter()
                .filter(|&to| {
                    let next_dist = g.wdist(to, goal);
                    let gain = cur_dist - next_dist;
                    gain >= 2 || (walk_blocked && gain >= 1)
                })
                .min_by_key(|&to| {
                    let next_dist = g.wdist(to, goal);
                    let land_penalty =
                        i32::from(g.map.get(to).is_some_and(|tile| g.rules.is_water(tile)));
                    (next_dist, land_penalty, to)
                });
            if let Some(to) = best_landing {
                if g.apply(pid, &Action::Jump { unit: uid, to }).is_ok() {
                    jumped.insert(uid);
                    self.force_groups_dirty = true;
                }
            }
        }
        jumped
    }

    fn gdr_jump_objectives(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> Vec<Pos> {
        let mut out = Vec::new();
        if let Some(cid) = plan.threatened_city {
            if let Some(city) = g.cities.get(&cid) {
                if city.owner == pid {
                    out.push(city.pos);
                }
            }
        }
        if let Some(cid) = plan.target_city {
            if let Some(city) = g.cities.get(&cid) {
                if g.is_at_war(pid, city.owner) {
                    out.push(city.pos);
                }
            }
        }
        let visible = g.player_visibility_bits(pid);
        for city in g.cities.values() {
            if city.owner != pid
                && g.is_at_war(pid, city.owner)
                && g.sees(&visible, city.pos)
                && !out.contains(&city.pos)
            {
                out.push(city.pos);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
