//! A Builder going fishing needs a way down to the water.

use super::*;

/// The road round a cliff first leads away from the job, and the ordinary
/// step prefers a tile that lies nearer to it, from where the road leads
/// right back. For a nearby job on the live board, once the Builder has
/// turned back, make the road's own next step the aim. The usual safety
/// checks still decide whether to take it.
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
    const LIMIT: usize = 2 * NEAR as usize;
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
    let road = g.route_preview(uid, job)?;
    let known = |&(at, _): &(Pos, u32)| g.host_observed.contains(&at);
    (road.len() <= LIMIT
        && road.iter().all(known)
        && g.wdist(first, job) >= g.wdist(start, job)
        && g.can_move(uid, first))
    .then_some(first)
}

#[cfg(test)]
mod tests;
