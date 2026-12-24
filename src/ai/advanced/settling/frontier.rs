//! Prefer an equally useful early city that leaves more room between empires.
//!
//! In the live games in `docs/DEFENSE_TACTICS.md`, the distance that predicted
//! war was the closest pair of cities across the two empires. A site beside
//! another of our border towns need not shorten that distance at all.

use super::{Game, Pos, SharedSort};

/// A tile inside the ten-tile frontier costs two points. Stop at five tiles,
/// where the static site value already prices proximity. Even on a crowded
/// map the largest single change costs at most eight points, less than the
/// margin for walking past a site we could settle this turn.
pub(super) fn price_new_border(g: &Game, pid: usize, candidates: &mut [(Pos, f64)]) {
    if candidates.len() < 2 || g.turn > g.standard_duration(200) {
        return;
    }
    let homes = g.player_city_ids(pid);
    if homes.is_empty() {
        return;
    }

    let mut nearest = vec![11; g.players.len()];
    let mut borders = Vec::new();
    for city in g.cities.values() {
        let other = city.owner;
        if other == pid
            || !g.players[pid].explored.contains(&city.pos)
            || !g.players[other].is_major()
            || !g.players[other].alive
            || !g.has_met(pid, other)
            || g.is_at_war(pid, other)
            || g.are_friends(pid, other)
            || g.are_allied(pid, other)
        {
            continue;
        }
        for home in &homes {
            nearest[other] = nearest[other].min(g.wdist(g.cities[home].pos, city.pos));
        }
        borders.push((other, city.pos));
    }
    if borders.is_empty() {
        return;
    }

    let mut changed = false;
    for (site, value) in candidates.iter_mut() {
        let mut closer = 0;
        for &(other, city) in &borders {
            closer = closer.max(nearest[other] - g.wdist(*site, city).max(5));
        }
        if closer > 0 {
            *value -= f64::from(closer.min(4)) * 2.0;
            changed = true;
        }
    }
    if changed {
        candidates.sort_by_shared(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));
    }
}

#[cfg(test)]
mod tests;
