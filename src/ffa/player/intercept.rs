//! Stop a visible landing or a rider that can follow a bombardment into
//! the capital. The ordinary emergency pass handles adjacent land attacks,
//! towns already reduced to zero and the rest of the same four inputs.
use civvis::ai::ffa_tactics::{self, DefenseReport};
use civvis::game::{
    blow_scale, wounded_penalty, Action, ActionFamilies, City, DuelTrades, Game, Unit,
};
use civvis::shared_sort::SharedSort;
use civvis::Pos;
use std::cmp::Reverse;

fn threatened(c: &City) -> bool {
    c.is_capital && c.wall_hp == 0 && (1..=80).contains(&c.hp)
}

pub(super) fn defend(g: &mut Game, pid: usize, remaining: usize) -> DefenseReport {
    let limit = remaining.min(4);
    if limit == 0
        || g.current != pid
        || g.is_finished()
        || g.duel_trades != Some(DuelTrades::CplFfa)
        || g.rules.parameters.blow_faces() != 1
        || !g.at_war_with_a_major(pid)
        || !g
            .player_city_ids(pid)
            .iter()
            .any(|id| threatened(&g.cities[id]))
    {
        return ffa_tactics::defend(g, pid, remaining);
    }

    let mut spent = 0;
    let mut focus = None;
    for left in (1..=limit.min(2)).rev() {
        let Some((unit, target)) = shot(&g.player_decision_view(pid), pid, left, focus) else {
            break;
        };
        focus = Some(target);
        spent += 1;
        if g.apply(pid, &Action::Ranged { unit, target }).is_err() {
            // Never retry a refused opening on another view of the host.
            return DefenseReport {
                attempted: spent,
                applied: spent - 1,
                refused: 1,
            };
        }
        if g.is_finished() {
            break;
        }
    }
    let mut report = ffa_tactics::defend(g, pid, limit - spent);
    report.attempted += spent;
    report.applied += spent;
    report
}

// Reach alone admits blockers that might move away. Require a clear,
// observed final approach. Do not assume a bridge or a new river crossing.
fn approach(g: &Game, pid: usize, u: &Unit, city: &City) -> bool {
    let kind = &g.rules.units[u.kind];
    let distance = g.wdist(u.pos, city.pos);
    if distance > 2
        || !kind.is_land_soldier()
        || kind.has_ranged_attack()
        || g.city_at(u.pos).is_some()
        || g.defending_district_at(u.pos).is_some()
        || g.unit_ids_at(u.pos).len() != 1
        || !g.attack_reach(u.id).contains(&city.pos)
    {
        return false;
    }
    if g.is_embarked(u) {
        return distance == 1 && !g.rules.is_water(&g.map.tiles[&city.pos]);
    }
    if distance != 2 || !g.unit_ignores_zoc(u.id) {
        return false;
    }
    g.nbrs(city.pos).into_iter().any(|mid| {
        g.wdist(mid, u.pos) == 1
            && g.player_can_see(pid, mid)
            && g.unit_ids_at(mid).is_empty()
            && g.city_at(mid).is_none()
            && !g.rules.is_water(&g.map.tiles[&mid])
            && g.rules.is_passable(&g.map.tiles[&mid])
            && g.step_cost(mid, city.pos) <= 1.
            && g.step_cost(u.pos, mid) + g.step_cost(mid, city.pos) <= g.unit_max_moves(u.id)
            && g.can_move_observed_step(u.id, u.pos, mid) == Some(true)
    })
}

// The practice rules have a single damage roll. Never sample the die.
fn damage(g: &Game, (a, d): (f64, f64)) -> i32 {
    (g.rules.parameters.blow_low() * blow_scale(a, d))
        .round()
        .clamp(1., 200.) as i32
}

// One stationary, visible support shot at most. Never assume an unseen
// aircraft, an indirect shot over a ridge or support from a different army.
fn support(g: &Game, pid: usize, owner: usize, city: &City) -> i32 {
    g.units
        .values()
        .filter(|u| {
            let kind = &g.rules.units[u.kind];
            u.owner == owner
                && kind.has_ranged_attack()
                && kind.domain.as_deref() != Some("air")
                && g.wdist(u.pos, city.pos) <= g.unit_attack_range(u.id)
                && g.player_can_see(pid, u.pos)
                && !g.is_embarked(u)
                && g.line_of_sight_from(u.pos, city.pos)
        })
        .filter_map(|u| g.ranged_city_strengths(u.id, city.id))
        .map(|hit| damage(g, hit))
        .max()
        .unwrap_or_default()
}

fn can_take(g: &Game, pid: usize, u: &Unit, city: &City) -> bool {
    let shell = support(g, pid, u.owner, city);
    if shell >= city.hp {
        return true;
    }
    if g.is_embarked(u) && shell == 0 {
        return false;
    }
    let Some((attack, defense)) = g.city_melee_exchange_strengths(u.id, city.id) else {
        return false;
    };
    // Allow for upkeep before the attacker closes. This estimates danger,
    // never permission to fire or a guaranteed stop from a partial wound.
    let ready = (u.hp + g.unit_heal_rate(u.id).max(0)).min(100);
    let attack = attack + wounded_penalty(u.hp) - wounded_penalty(ready);
    shell + damage(g, (attack, defense)) >= city.hp && ready > damage(g, (defense, attack)).min(100)
}

fn shot(g: &Game, pid: usize, left: usize, focus: Option<Pos>) -> Option<(u32, Pos)> {
    let cities = g.player_city_ids(pid);
    if cities.iter().any(|id| g.cities[id].captured_from.is_some()) {
        return None;
    }
    let city = cities
        .iter()
        .map(|id| &g.cities[id])
        .find(|c| threatened(c))?;
    let hostile = |u: &&Unit| {
        g.players[u.owner].is_major()
            && g.is_at_war(pid, u.owner)
            && g.rules.units[u.kind].is_melee_capable()
            && g.player_can_see(pid, u.pos)
    };
    // Do not displace the response to an existing adjacent taker.
    if g.units.values().filter(hostile).any(|u| {
        cities.iter().any(|id| {
            g.wdist(u.pos, g.cities[id].pos) == 1 && (*id != city.id || !g.is_embarked(u))
        })
    }) {
        return None;
    }
    let mut best = None;
    let mut legal = None;
    for u in g
        .units
        .values()
        .filter(hostile)
        .filter(|u| focus.is_none_or(|p| u.pos == p) && approach(g, pid, u, city))
    {
        if focus.is_none() && !can_take(g, pid, u, city) {
            continue;
        }
        // Once committed, finish the same taker while a legal kill is
        // available. A forecast after the first wound can be off by a
        // few points once the rider changes terrain or receives upkeep.
        let choices =
            legal.get_or_insert_with(|| g.legal_actions_within(pid, ActionFamilies::UNITS));
        let mut shots = choices
            .iter()
            .filter_map(|a| {
                let Action::Ranged { unit, target } = a else {
                    return None;
                };
                if *target != u.pos {
                    return None;
                }
                let hit = g.ranged_strike_strengths(*unit, u.id, *target)?;
                Some((Reverse(damage(g, hit).min(100)), *unit))
            })
            .collect::<Vec<_>>();
        shots.sort_by_shared(|a, b| a.cmp(b));
        shots.dedup_by_key(|(_, unit)| *unit);
        let mut hp = u.hp;
        for (index, (Reverse(hit), _)) in shots.iter().take(left).enumerate() {
            hp -= hit;
            if hp <= 0 {
                let rank = (Reverse(index), -hp, Reverse(u.id));
                if best.as_ref().is_none_or(|(old, _)| rank > *old) {
                    best = Some((rank, (shots[0].1, u.pos)));
                }
                break;
            }
        }
    }
    best.map(|(_, a)| a)
}

#[cfg(test)]
mod tests;
