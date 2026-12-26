//! A Builder going fishing needs a way down to the water.

use super::*;

/// The long route checks its first edge, but a later edge can cross a
/// cliff. Replanning on the next hill can then send the Builder right
/// back. For a nearby job on the live board, check the crossing and look
/// for a visible walk to that same job. The usual safety checks still
/// decide whether to take the first step.
pub(super) fn detour(
    ai: &AdvancedAi,
    g: &Game,
    pid: usize,
    uid: u32,
    first: Pos,
    job: Pos,
) -> Option<Pos> {
    // A recent reversal can belong to a different trip. Stay within a
    // city's workable diameter of the job, even on the way to the beach.
    const NEAR: i32 = 2 * crate::game::CITY_WORK_RANGE;
    const LIMIT: i32 = 2 * NEAR;
    if pid != crate::game::MIRRORED_SEAT
        || g.host_observed.is_empty()
        || first == job
        || !g.host_observed.contains(&job)
        || !g
            .map
            .get(job)
            .is_some_and(|t| g.rules.is_water(t) && t.improvement.is_none())
    {
        return None;
    }
    // Leave an ordinary trip alone. The movement ledger drops this
    // history when a Builder spends a charge. Keep the reversal in view
    // for the next few steps, which may lead away from the job.
    let trail = &ai.base.unit_motion.get(&uid)?.tiles;
    if !(2..trail.len()).any(|i| trail[i] == trail[i - 2] && trail[i] != trail[i - 1]) {
        return None;
    }
    let start = g.units[&uid].pos;
    if g.wdist(start, job) > NEAR
        || g.map.get(start).is_some_and(|t| g.rules.is_water(t))
        || g.valid_improvements_among(pid, job, Some(&[crate::name!("fishing_boats")]))
            .is_empty()
    {
        return None;
    }
    // Once at the beach, the ordinary land preference would pick an
    // inland neighbour that also shortens the distance to the resource.
    // Keep the legal crossing as the immediate aim.
    if g.host_observed.contains(&first)
        && g.map.get(first).is_some_and(|t| g.rules.is_water(t))
        && g.can_move(uid, first)
    {
        return Some(first);
    }
    let route = g.route_preview(uid, job)?;
    if !route.windows(2).any(|edge| {
        let (a, b) = (edge[0].0, edge[1].0);
        g.map.has_cliff_edge(a, b) && !g.can_pass(uid, a, b)
    }) {
        return None;
    }
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([(start, start, 0)]);
    while let Some((at, step, walked)) = queue.pop_front() {
        for next in g.nbrs(at) {
            let left = g.wdist(next, job);
            if seen.contains(&next)
                || !g.host_observed.contains(&next)
                || left > NEAR
                || walked + 1 + left > LIMIT
                || !g.can_pass(uid, at, next)
                || !g.can_stop(uid, next)
                || (at == start && !g.can_move(uid, next))
            {
                continue;
            }
            let via = if at == start { next } else { step };
            if next == job {
                return Some(via);
            }
            seen.insert(next);
            queue.push_back((next, via, walked + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests;
