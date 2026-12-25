//! When a soldier must leave a crowded city, check whether the cover that
//! won the tile score is in range of lethal fire. Washington, turn 128 of
//! civvis-t12-20261220T231849Z: two Battleships hit the departing Musketman
//! for 46 and 54. The best cover was under both guns. The next exit was
//! still inside our borders and out of their reach.

use super::*;
use crate::ai::advanced::battle_planner::{DangerField, STRUCTURE_SOURCE};

/// Only reorder the existing choices. Both callers still apply the move
/// and try the next tile if the move fails.
pub(super) fn prefer_surviving_exit(
    g: &Game,
    pid: usize,
    uid: u32,
    centre: Pos,
    enemies: &[StepOutEnemy],
    tiles: &mut [(i64, Pos, bool)],
) {
    // Keep a firing position and a move onto one of our civilians.
    let [(_, first, false), _, ..] = tiles else {
        return;
    };
    let first = *first;
    if pid != crate::game::MIRRORED_SEAT
        || !g.host_observed.contains(&centre)
        || !g.host_observed.contains(&first)
        || !g.unit_ids_at(first).is_empty()
        || !g.can_pass(uid, centre, first)
        || !g.can_stop(uid, first)
        || AdvancedAi::step_out_ship(g, uid)
        || g.city_at(centre).is_none_or(|c| g.cities[&c].owner != pid)
    {
        return;
    }
    // Count only visible major units against the old choice. A speculative
    // city shot or a hazard alone cannot send the garrison another way.
    let hp = f64::from(g.units[&uid].hp);
    let mut field = DangerField::with_reach(g, pid, true);
    let incoming: f64 = field
        .contributions(first, uid)
        .iter()
        .filter_map(|&(source, damage)| {
            let id = source.filter(|id| id & STRUCTURE_SOURCE == 0)?;
            let enemy = g.units.get(&id)?;
            (g.players[enemy.owner].is_major()
                && g.host_observed.contains(&enemy.pos)
                && g.unit_visible_to(id, pid))
            .then_some(damage)
        })
        .sum();
    if incoming < hp {
        return;
    }
    let beside = |pos| {
        enemies
            .iter()
            .filter(|e| e.melee && g.wdist(pos, e.pos) == 1)
            .count()
    };
    let exposed = beside(first);
    // Keep the score order among the exits that pass. Charge the alternative
    // for every threat in the field, including structures and the high roll.
    let better = tiles.iter().enumerate().skip(1).find(|(_, (_, pos, _))| {
        g.host_observed.contains(pos)
            && g.unit_ids_at(*pos).is_empty()
            && g.map
                .get(*pos)
                .and_then(|t| t.owner_city)
                .and_then(|c| g.cities.get(&c))
                .is_some_and(|city| city.owner == pid)
            && beside(*pos) <= exposed
            && g.can_pass(uid, centre, *pos)
            && g.can_stop(uid, *pos)
            && field.upper_danger(*pos, uid) < hp
    });
    if let Some((index, _)) = better {
        tiles[..=index].rotate_right(1);
    }
}

#[cfg(test)]
mod tests;
