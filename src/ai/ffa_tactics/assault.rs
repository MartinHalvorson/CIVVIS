//! In an existing war, let the soldiers at one visible enemy city act
//! before the rest of the empire takes the remaining inputs.

use crate::game::{Action, ActionFamilies, DuelTrades, Game};
use crate::Pos;
use std::cmp::Reverse;
use std::collections::BTreeSet;

const MAX_ORDERS: usize = 8;
const APPROACH: i32 = 3;

/// Receipts on the planning copy. Another seat can still make any of
/// these orders stale at simultaneous commit. No order here ends the turn.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AssaultReport {
    pub attempted: usize,
    pub applied: usize,
    pub refused: usize,
    /// Applied moves, melee attacks and shots, respectively.
    pub approaches: usize,
    pub melee: usize,
    pub ranged: usize,
    /// Applied ground pillages on the acting unit’s current plot.
    pub pillages: usize,
}

/// After defense, spend at most eight remaining inputs on one local
/// assault. The caller decides whether to pursue an offensive objective.
/// Recheck the board after each order. Hand the turn back on a refusal,
/// loss of sight, capture, or when no further supported order is available.
pub fn assault(game: &mut Game, pid: usize, remaining: usize) -> AssaultReport {
    issue(game, pid, remaining, None)
}

/// Send the same bounded force to recover exactly one visible town
/// founded by us or currently occupied at our expense. The caller can
/// remember a recent loss, but the observation must still support it.
/// Never switch targets or spend an input on a pillage during recovery.
pub fn recover(game: &mut Game, pid: usize, city: u32, remaining: usize) -> AssaultReport {
    issue(game, pid, remaining, Some(city))
}

fn issue(game: &mut Game, pid: usize, remaining: usize, recovery: Option<u32>) -> AssaultReport {
    let mut report = AssaultReport::default();
    let mut target = None;
    for _ in 0..remaining.min(MAX_ORDERS) {
        if game.duel_trades != Some(DuelTrades::CplFfa)
            || game.current != pid
            || game
                .players
                .get(pid)
                .is_none_or(|p| !p.alive || !p.is_major())
            || game.is_finished()
            || !game.at_war_with_a_major(pid)
        {
            break;
        }
        let view = super::seat_view(game, pid);
        let Some(order) = choose(&view, pid, &mut target, recovery) else {
            break;
        };
        report.attempted += 1;
        if game.apply(pid, &order).is_err() {
            report.refused += 1;
            break;
        }
        report.applied += 1;
        match order {
            Action::Move { .. } => report.approaches += 1,
            Action::Attack { .. } => report.melee += 1,
            Action::Ranged { .. } => report.ranged += 1,
            Action::Pillage { .. } => report.pillages += 1,
            _ => unreachable!("only local movement, fire and pillage are considered"),
        }
    }
    report
}

/// Keep the garrison, nearby defenders of a threatened town and civilian
/// escorts in place. In particular a linked unit is never moved alone.
fn field_army(v: &Game, pid: usize) -> BTreeSet<u32> {
    let homes = v
        .player_city_ids(pid)
        .into_iter()
        .map(|cid| v.cities[&cid].pos)
        .filter(|&home| {
            v.units.values().any(|u| {
                v.is_at_war(pid, u.owner)
                    && v.rules.units[u.kind].class == "military"
                    && v.wdist(home, u.pos) <= 2
            })
        })
        .collect::<Vec<_>>();
    v.player_unit_ids(pid)
        .into_iter()
        .filter(|uid| {
            let u = &v.units[uid];
            v.rules.units[u.kind].is_land_soldier()
                && u.linked_to.is_none()
                && !v.is_embarked(u)
                && v.city_at(u.pos).is_none()
                && u.hp > 0
                && !homes.iter().any(|&home| v.wdist(home, u.pos) <= 1)
                && !v.unit_ids_at(u.pos).iter().any(|id| {
                    v.units[id].owner == pid
                        && matches!(v.units[id].kind.as_str(), "builder" | "settler")
                })
        })
        .collect()
}

/// An owned city projects citizen Loyalty pressure out to nine tiles.
/// Leave remote expeditions to the ordinary seat. Reclaiming a town
/// founded by us or occupied at our expense needs no staging town.
fn on_frontier(v: &Game, pid: usize, cid: u32) -> bool {
    let candidate = &v.cities[&cid];
    if candidate.original_owner == pid || candidate.occupied_from == Some(pid) {
        return true;
    }
    // Approximate the pressure from known towns, including the
    // residents likely to remain after capture. Age and governor
    // modifiers can still change the actual Loyalty balance.
    let (mut friendly, mut hostile) = (0, 0);
    for city in v.cities.values() {
        if city.id == cid {
            continue;
        }
        let distance = v.wdist(city.pos, candidate.pos);
        if distance > 9 {
            continue;
        }
        let weight = (10 - distance) * city.pop;
        if city.owner == pid {
            friendly += weight;
        }
        if city.owner == candidate.owner {
            hostile += weight;
        }
    }
    friendly > 0 && friendly + 10 * (candidate.pop - 1).max(1) >= hostile
}

fn select(
    v: &Game,
    pid: usize,
    army: &BTreeSet<u32>,
    visible: &BTreeSet<Pos>,
    recovery: Option<u32>,
) -> Option<u32> {
    v.cities
        .values()
        .filter_map(|c| {
            if !v.players[c.owner].is_major()
                || !v.is_at_war(pid, c.owner)
                || !visible.contains(&c.pos)
                || recovery.is_some_and(|id| {
                    id != c.id || (c.original_owner != pid && c.occupied_from != Some(pid))
                })
                || !on_frontier(v, pid, c.id)
            {
                return None;
            }
            let (mut pressure, mut takers, mut ready) = (0, 0, 0);
            for uid in army {
                let u = &v.units[uid];
                let d = v.wdist(u.pos, c.pos);
                if d > APPROACH {
                    continue;
                }
                pressure += APPROACH + 1 - d;
                takers += usize::from(v.rules.units[u.kind].is_melee_capable());
                ready += usize::from(v.attack_reach(*uid).binary_search(&c.pos).is_ok());
            }
            // The fresh-turn envelope ranks approaches only. Every order below
            // must still be legal with the actual movement and firing limits.
            (takers > 0).then_some((
                (
                    ready,
                    pressure,
                    takers,
                    c.original_owner == pid,
                    Reverse(c.hp + c.wall_hp),
                    c.is_capital,
                    Reverse(c.id),
                ),
                c.id,
            ))
        })
        .max()
        .map(|(_, cid)| cid)
}

/// Consider only an offered raid underfoot against the same opponent.
/// Reserve that soldier for its reward unless it can take the city now.
/// The forecast uses the player's observation and buys no extra movement.
fn raid_value(v: &Game, pid: usize, cid: u32, unit: u32) -> Option<(bool, i32, Reverse<u32>)> {
    let soldier = &v.units[&unit];
    let city = &v.cities[&cid];
    let owner = v.map.tiles[&soldier.pos].owner_city?;
    let land = v.cities.get(&owner)?;
    if land.owner != city.owner
        || land.original_owner == pid
        || land.occupied_from == Some(pid)
        || v.wdist(soldier.pos, city.pos) > APPROACH
    {
        return None;
    }
    let mut next = v.clone();
    next.apply(pid, &Action::Pillage { unit }).ok()?;
    let (before, after) = (&v.players[pid], &next.players[pid]);
    let reward = (after.gold - before.gold)
        + (after.civic_overflow - before.civic_overflow)
        + (after.research_overflow - before.research_overflow)
        + (after.faith - before.faith);
    let healing = next.units.get(&unit).map_or(0, |u| u.hp - soldier.hp);
    (reward > 0. || healing >= 25).then_some((
        healing >= 25,
        reward.round() as i32 + healing,
        Reverse(unit),
    ))
}

/// A visible weapon can cover a tile on a fresh turn even when the
/// opponent's remaining orders are unknown. Check stationary fire only.
/// Ignore a ship behind blocking terrain and an aircraft out of range.
fn unopposed(v: &Game, hostile: &[u32], orders: &[Action], soldier: u32, pos: Pos) -> bool {
    let pid = v.units[&soldier].owner;
    hostile.iter().any(|&id| {
        let enemy = &v.units[&id];
        let air = v.rules.units[enemy.kind].domain.as_deref() == Some("air");
        let origin = if air {
            v.air_operation_origin(id)
        } else {
            enemy.pos
        };
        if origin == pos || v.wdist(origin, pos) > v.unit_attack_range(id) {
            return false;
        }
        if air {
            // Air combat uses guns and active patrols on or next to the
            // target. The unit about to be struck cannot intercept for itself.
            return !v.units.values().any(|u| {
                if u.owner != pid || u.id == soldier || u.hp <= 0 {
                    return false;
                }
                let spec = &v.rules.units[u.kind];
                if spec.domain.as_deref() == Some("air") {
                    u.air_patrol
                        && spec.promotion_class == "air_fighter"
                        && u.air_patrol_pos.is_some_and(|p| v.wdist(p, pos) <= 1)
                } else {
                    spec.anti_air_strength > 0.0 && !v.is_embarked(u) && v.wdist(u.pos, pos) <= 1
                }
            });
        }
        if !v.unit_has_line_of_sight(id, pos) {
            return false;
        }
        // Only a legal answer from a different source counts. A shot at
        // the district or city sheltering a ship need not hit that ship.
        v.city_at(origin).is_some()
            || v.defending_district_at(origin).is_some()
            || !orders.iter().any(|a| match *a {
                Action::Attack { unit, target }
                | Action::Ranged { unit, target }
                | Action::AirStrike { unit, target } => target == origin && unit != soldier,
                Action::CityStrike { target, .. }
                | Action::EncampmentStrike { target, .. }
                | Action::DistrictStrike { target, .. } => target == origin,
                _ => false,
            })
    })
}

fn choose(v: &Game, pid: usize, focus: &mut Option<u32>, recovery: Option<u32>) -> Option<Action> {
    let visible = v.player_visibility(pid);
    let army = field_army(v, pid);
    if focus.is_none() {
        *focus = select(v, pid, &army, &visible, recovery);
    }
    let c = v.cities.get(&(*focus)?)?;
    if !visible.contains(&c.pos) || !v.is_at_war(pid, c.owner) {
        return None;
    }
    let supported = army
        .iter()
        .filter(|uid| v.wdist(v.units[uid].pos, c.pos) <= APPROACH)
        .take(2)
        .count()
        == 2;
    let mut blow = None;
    let mut step = None;
    // A returning army still has its chance to regain its own town.
    let mut hostile = Vec::new();
    let mut families = ActionFamilies::UNITS;
    if c.original_owner != pid && c.occupied_from != Some(pid) {
        for u in v.units.values() {
            let spec = &v.rules.units[u.kind];
            if !v.is_at_war(pid, u.owner)
                || !visible.contains(&u.pos)
                || u.hp <= 0
                || !spec.has_ranged_attack()
            {
                continue;
            }
            match spec.domain.as_deref() {
                Some("air") if visible.contains(&v.air_operation_origin(u.id)) => {
                    hostile.push(u.id)
                }
                Some("sea") => {
                    hostile.push(u.id);
                    families = families | ActionFamilies::STRIKES;
                }
                _ => {}
            }
        }
    }
    let orders = v.legal_actions_within(pid, families);
    let exposed = |id, pos| unopposed(v, &hostile, &orders, id, pos);
    let mut raiders = BTreeSet::new();
    let mut raid = None;
    if supported && recovery.is_none() {
        for order in &orders {
            let Action::Pillage { unit } = *order else {
                continue;
            };
            if !army.contains(&unit) || exposed(unit, v.units[&unit].pos) {
                continue;
            }
            let Some(value) = raid_value(v, pid, c.id, unit) else {
                continue;
            };
            raiders.insert(unit);
            if raid.as_ref().is_none_or(|(best, _)| value > *best) {
                raid = Some((value, unit));
            }
        }
    }
    for order in &orders {
        match *order {
            Action::Attack { unit, target } | Action::Ranged { unit, target }
                if target == c.pos && army.contains(&unit) =>
            {
                let ranged = matches!(order, Action::Ranged { .. });
                let Some(f) = v.combat_forecast(pid, unit, target, ranged) else {
                    continue;
                };
                if !f.defender_is_city || (ranged && c.hp == 0) {
                    continue;
                }
                let harm = f.health_lost(&v.rules.parameters)[1].min(c.hp);
                let walls = f.walls_lost(&v.rules.parameters)[1];
                let risk = if c.hp == 0 {
                    0
                } else {
                    f.damage_taken.round() as i32
                };
                let take = !ranged && harm == c.hp;
                if risk >= v.units[&unit].hp
                    || (!take
                        && (!supported
                            || harm + walls <= 0
                            || risk > harm + walls
                            || raiders.contains(&unit)
                            || exposed(unit, v.units[&unit].pos)))
                {
                    continue;
                }
                // Take the city when possible. Otherwise prefer protected
                // ranged damage before spending a melee unit's health.
                let value = (take, ranged, harm + walls, Reverse(risk), Reverse(unit));
                if blow.as_ref().is_none_or(|(old, _)| value > *old) {
                    blow = Some((value, order.clone()));
                }
            }
            Action::Move { unit, to }
                if supported && army.contains(&unit) && visible.contains(&to) =>
            {
                let u = &v.units[&unit];
                if raiders.contains(&unit)
                    || u.hp < 50
                    || u.attacks_left == 0
                    || v.wdist(u.pos, to) != 1
                    || v.city_at(to).is_some()
                    || v.rules.is_unknown(&v.map.tiles[&to])
                    || v.rules.is_water(&v.map.tiles[&to])
                {
                    continue;
                }
                let s = &v.rules.units[u.kind];
                let melee = s.is_melee_capable();
                let old = v.wdist(c.pos, u.pos);
                let d = v.wdist(c.pos, to);
                if old > APPROACH
                    || d >= old
                    || (!melee && old <= v.unit_attack_range(unit))
                    || exposed(unit, to)
                {
                    continue;
                }
                let ready = if melee {
                    d == 1
                } else {
                    d <= v.unit_attack_range(unit) && v.line_of_sight_from(to, c.pos)
                };
                let value = (ready, melee, s.siege, u.hp, Reverse(unit), Reverse(to));
                if step.as_ref().is_none_or(|(old, _)| value > *old) {
                    step = Some((value, order.clone()));
                }
            }
            _ => {}
        }
    }
    blow.map(|(_, a)| a)
        .or_else(|| raid.map(|(_, unit)| Action::Pillage { unit }))
        .or_else(|| step.map(|(_, a)| a))
}

#[cfg(test)]
mod tests;
