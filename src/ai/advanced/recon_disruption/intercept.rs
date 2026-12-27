//! Occupy the tiles a visible Settler can finish on next turn. A peaceful
//! soldier costs it a landing, but does not obstruct transit to the next one.

use super::{AdvancedAi, Game, Pos, ReconPlan, FRONTIER_SETTLER_RANGE, SETTLER_BLOCK_REACH};

impl AdvancedAi {
    pub(super) fn ready_to_intercept(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let unit = &g.units[&uid];
        self.disruption_unit(g, pid, uid).is_some()
            && unit.hp >= 75
            && unit.moves_left > 0.0
            && unit.linked_to.is_none()
            && !g.rules.units[unit.kind].siege
            && !self.builder_guard_reserved(uid)
            && !self.guard_is_reserved_for_civilian(uid)
            && !self.unit_is_reserved(uid)
            && !self.battle_planner_claims(uid)
            && !g.unit_ids_at(unit.pos).iter().any(|id| {
                let other = &g.units[id];
                other.owner == pid && g.rules.units[other.kind].class == "civilian"
            })
    }

    /// Assign at most three soldiers. Recompute after every enemy move instead
    /// of continuing a chase once the Settler has gone or passed the post.
    pub(super) fn intercept_settler(
        &self,
        g: &Game,
        pid: usize,
        plan: &mut ReconPlan,
        available: &[u32],
        settler: u32,
        home: Pos,
    ) {
        let from = g.units[&settler].pos;
        let distance = g.wdist(from, home);
        let free = |uid: u32| !plan.blocks.contains_key(&uid);
        if !available
            .iter()
            .any(|&uid| free(uid) && g.wdist(g.units[&uid].pos, from) <= 2 * SETTLER_BLOCK_REACH())
        {
            return;
        }
        let visible = self.battlefront_visibility(g, pid);
        let danger = self.danger_field(g, pid, true);
        // An enemy has often spent every movement point on our frame.
        // Project a full turn including roads, terrain, rivers and borders.
        // Read through our own soldiers so a successful block is renewed.
        let reach = g.threat_reach_arc(settler);
        let candidates = |at: Pos| {
            let mut choices = Vec::new();
            if !g.sees(&visible, at)
                || !Self::post_stands(g, pid, at)
                || g.fallout_at(at)
                || danger.reaches_tile(at)
                || plan.blocks.values().any(|&other| other == at)
            {
                return choices;
            }
            for &uid in available {
                let here = g.units[&uid].pos;
                let steps = g.wdist(here, at);
                if !free(uid) || steps > SETTLER_BLOCK_REACH() {
                    continue;
                }
                if here != at {
                    if plan.pickets.get(&uid) == Some(&here)
                        && plan.posts.values().any(|p| p.pass && p.at == here)
                    {
                        continue;
                    }
                    if g.path_to(uid, at).is_none() {
                        continue;
                    }
                }
                choices.push((steps, uid));
            }
            choices.sort_unstable();
            choices
        };

        // Our own Settler can share a disputed site with its guard.
        // The rival cannot. Reserve it only for a real race this turn.
        let site = self
            .settler_targets
            .values()
            .copied()
            .filter(|&at| {
                at != from && reach.contains(&at) && g.wdist(from, at) <= SETTLER_BLOCK_REACH()
            })
            .filter_map(|at| {
                let &(steps, uid) = candidates(at).first()?;
                Some((g.wdist(from, at), steps, uid, at))
            })
            .min();

        let at_pass = plan
            .posts
            .get(&g.units[&settler].owner)
            .is_some_and(|post| {
                post.pass && reach.contains(&post.at) && g.wdist(post.at, home) < distance
            });
        let founding = |at: Pos| {
            // Never infer the location of a city we have not discovered.
            !g.players[pid].explored.contains(&at)
                || (g
                    .map
                    .get(at)
                    .is_some_and(|t| t.owner_city.is_none() && g.terrain_allows_founding(t))
                    && !g.cities.values().any(|city| {
                        g.players[pid].explored.contains(&city.pos)
                            && g.founding_conflict(at, city.pos)
                    }))
        };
        // Founding a new city of our own can change which way is
        // forward. A guard next to the Settler still denies a city
        // site even if it is now level with the Settler. Count that
        // landing before deciding a single step would seal the pass.
        let held_beside = |at| {
            g.wdist(at, from) == 1
                && available
                    .iter()
                    .any(|&uid| free(uid) && g.units[&uid].pos == at)
                && founding(at)
        };
        let forward: Vec<_> = reach
            .iter()
            .copied()
            .filter(|&at| {
                (distance <= FRONTIER_SETTLER_RANGE() || at_pass)
                    && match g.wdist(at, home).cmp(&distance) {
                        std::cmp::Ordering::Less => true,
                        std::cmp::Ordering::Equal => held_beside(at),
                        std::cmp::Ordering::Greater => false,
                    }
                    && !plan.blocks.values().any(|&other| other == at)
                    && (!g.players[pid].explored.contains(&at)
                        || g.map.get(at).is_some_and(|t| !g.rules.is_water(t)))
            })
            .collect();
        // Cover a fork beyond a narrow pass only when it has a single
        // entrance. Do not send a squad to follow a Settler in the open.
        let fork =
            forward.len() == 3 && forward.iter().filter(|&&at| g.wdist(at, from) == 1).count() == 1;
        let cover = |landings: &[Pos]| {
            if landings.is_empty()
                || landings.len() > 3
                || landings.len() > available.len()
                || site.is_some_and(|(_, _, _, at)| !landings.contains(&at))
            {
                return None;
            }
            let choices: Vec<_> = landings.iter().copied().map(candidates).collect();
            cover_landings(&choices)
        };
        // On a wide frontier only the outer edge may be far enough
        // from existing cities to found another. Cover every such site
        // together, or leave the extra soldiers at their normal jobs.
        let sites: Vec<_> = forward.iter().copied().filter(|&at| founding(at)).collect();
        let narrow = forward.len() <= 2 || fork;
        let cover_all = narrow
            .then_some(&forward)
            .into_iter()
            .chain((sites.len() < forward.len()).then_some(&sites))
            .find_map(|tiles| cover(tiles).map(|units| (tiles, units)));
        if let Some((tiles, units)) = cover_all {
            for (&at, uid) in tiles.iter().zip(units) {
                plan.blocks.insert(uid, at);
                plan.urgent.insert(uid);
            }
            return;
        }
        // Do not vacate a legal city site next to the rival to cover a
        // farther one. Founding on the vacated tile also shuts us out
        // of every planned site inside its city exclusion radius.
        let held: Vec<_> = sites
            .iter()
            .copied()
            .filter(|&at| g.wdist(at, from) == 1)
            .filter_map(|at| {
                let &(0, uid) = candidates(at).first()? else {
                    return None;
                };
                Some((uid, at))
            })
            .take(3)
            .collect();
        if let Some((_, _, _, at)) = site {
            let protect = |tile| tile != at && g.founding_conflict(at, tile);
            let spare = candidates(at)
                .into_iter()
                .find(|&(_, uid)| !held.iter().any(|&(id, pos)| uid == id && protect(pos)));
            if let Some((_, uid)) = spare {
                plan.blocks.insert(uid, at);
                plan.urgent.insert(uid);
            }
            for (uid, tile) in held
                .into_iter()
                .filter(|&(_, tile)| protect(tile))
                .take(if spare.is_some() { 2 } else { 3 })
            {
                plan.blocks.insert(uid, tile);
                plan.urgent.insert(uid);
            }
            return;
        }
        if !held.is_empty() {
            plan.blocks.extend(held);
            return;
        }
        // An incomplete advance in open country merits at most one
        // step by a spare soldier and never displaces exploration.
        let single = forward
            .iter()
            .copied()
            .filter(|&at| g.wdist(at, from) == 1)
            .filter_map(|at| {
                let &(steps, uid) = candidates(at).first()?;
                if steps > 1 {
                    return None;
                }
                let width = Self::pass_width(g, pid, at);
                Some((width, steps, at, uid))
            })
            .min();
        if let Some((_, _, at, uid)) = single {
            plan.blocks.insert(uid, at);
        }
    }
}

/// Smallest total walk for distinct units on two or three landings. Each
/// list is ordered by distance. At most two closer soldiers can be in use
/// elsewhere, so the first three choices suffice even with a large army.
pub(super) fn cover_landings(choices: &[Vec<(i32, u32)>]) -> Option<Vec<u32>> {
    fn assign(
        choices: &[Vec<(i32, u32)>],
        used: &mut Vec<u32>,
        cost: i32,
        best: &mut Option<(i32, Vec<u32>)>,
    ) {
        let Some((first, rest)) = choices.split_first() else {
            if best.as_ref().is_none_or(|(held, _)| cost < *held) {
                *best = Some((cost, used.clone()));
            }
            return;
        };
        for &(steps, uid) in first.iter().take(3) {
            if !used.contains(&uid) {
                used.push(uid);
                assign(rest, used, cost + steps, best);
                used.pop();
            }
        }
    }
    let mut best = None;
    assign(choices, &mut Vec::new(), 0, &mut best);
    best.map(|(_, units)| units)
}
