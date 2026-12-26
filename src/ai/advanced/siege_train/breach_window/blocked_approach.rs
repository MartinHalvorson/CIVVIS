//! Fire on the unit barring the crossing into a breached capital. At one
//! health plus a turn of healing, another volley into the city alone may
//! achieve nothing. A healthy melee unit needs the ground under its guard.

use super::*;

const MAX_BOMBERS: usize = 3;

impl AdvancedAi {
    /// The early pass already rejected a direct capture. Require a short
    /// route that no taker can use without dislodging a defender. Recheck
    /// after each shot, including a miss on the forecast.
    pub(super) fn clear_capital_approach(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
        bodies: &[u32],
    ) -> Option<u32> {
        let city = &g.cities[&cid];
        let at = city.pos;
        if !city.is_capital
            || !g.victory_conditions.domination
            || city.hp > 1 + ASSAULT_HEAL as i32
            || plan.threatened_city.is_some()
            || self.forced_target_player.is_some()
            || g.emergency_objective(pid).is_some()
            || self.capture_stood_down_holds(g, cid)
            || Self::our_cities_falling(g, pid)
        {
            return None;
        }
        // Both the turn's military assignment and the caller's garrison,
        // escort and civilian exclusions apply to every candidate here.
        let candidates: Vec<_> = bodies
            .iter()
            .copied()
            .filter(|&id| {
                let u = &g.units[&id];
                u.hp >= ASSAULT_MIN_HP
                    && !g.is_embarked(u)
                    && g.wdist(u.pos, at) == 2
                    && self.occupation_garrison_target(g, pid, id).is_none()
            })
            .take(BODIES)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let wings: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|id| {
                let plane = &g.units[id];
                plane.hp >= ASSAULT_MIN_HP
                    && !plane.acted
                    && !plane.air_patrol
                    && plane.moves_left > 0.0
                    && plane.attacks_left > 0
                    && Self::air_surge_is_bomber(g, plane.kind)
            })
            .collect();
        if wings.is_empty()
            || candidates.iter().any(|&id| {
                g.reachable(id).iter().any(|&to| {
                    g.wdist(to, at) == 1
                        && g.city_at(to).is_none()
                        && g.map.get(to).is_some_and(|t| !g.rules.is_water(t))
                })
            })
        {
            return None;
        }
        // The guard must be the sole visible military target. No priority
        // targeting of a support unit and no commitment into known flak.
        let mut guards: Vec<_> = g
            .units
            .values()
            .filter(|u| {
                u.owner == city.owner
                    && g.wdist(u.pos, at) == 1
                    && self.air_assault_target_visible(g, pid, u.pos)
                    && g.unit_visible_to(u.id, pid)
                    && g.rules.units[u.kind].class == "military"
                    && g.rules.units[u.kind].domain.as_deref() != Some("air")
                    && g.city_at(u.pos).is_none()
                    && g.defending_district_at(u.pos).is_none()
                    && g.map.get(u.pos).is_some_and(|t| !g.rules.is_water(t))
                    && !g.fallout_at(u.pos)
                    && g.unit_ids_at(u.pos).len() == 1
                    && candidates
                        .iter()
                        .any(|id| g.wdist(g.units[id].pos, u.pos) == 1)
            })
            .map(|u| (u.hp, u.id))
            .collect();
        guards.sort_unstable();
        for (_, guard) in guards.into_iter().take(LANDINGS) {
            let to = g.units[&guard].pos;
            if self.covered_by_air_defence(g, pid, to) {
                continue;
            }
            let Some((aircraft, support)) = Self::crossing_volley(g, cid, guard, &wings) else {
                continue;
            };
            let support = if self.covered_by_air_defence(g, pid, at) {
                0.0
            } else {
                support
            };
            // Remove just the guard on a scratch board for movement and
            // retaliation forecasts. Never play a combat roll to pick a path.
            let mut open = g.speculative_clone();
            open.remove_unit(guard);
            let mut danger = self.danger_field(&open, pid, true);
            let taker = candidates
                .iter()
                .copied()
                .filter(|id| g.wdist(g.units[id].pos, to) == 1)
                .filter_map(|id| {
                    let reply = danger.danger(to, id).ceil() as i32;
                    if g.units[&id].hp - reply < ASSAULT_SURVIVOR_HP {
                        return None;
                    }
                    let kept =
                        Self::finishes_after_landing(&open, pid, id, cid, to, reply, support)?;
                    Some((kept, Reverse(id)))
                })
                .max();
            let Some((_, Reverse(unit))) = taker else {
                continue;
            };
            for plane in aircraft {
                if !g.units.contains_key(&guard) {
                    break;
                }
                if g.apply(
                    pid,
                    &Action::AirStrike {
                        unit: plane,
                        target: to,
                    },
                )
                .is_err()
                {
                    return None;
                }
            }
            if g.units.contains_key(&guard) {
                return None;
            }
            // In a live game the host has yet to report that the guard is
            // gone. Save this soldier for the fresh frame and its legal moves.
            if !crate::ai::advanced::battle_planner::mirrored_board(g, pid) {
                g.apply(pid, &Action::Move { unit, to }).ok()?;
            }
            think!(self.journal(), Military, Decision,
                "Opening the road to {}", g.cities[&cid].name;
                "the bomber wing removed the defender between unit {unit} and the breached capital"; to);
            return Some(unit);
        }
        None
    }

    fn covered_by_air_defence(&self, g: &Game, pid: usize, to: Pos) -> bool {
        g.units.values().any(|u| {
            let origin = u.air_patrol_pos.unwrap_or(u.pos);
            if !g.is_at_war(pid, u.owner)
                || !self.air_assault_target_visible(g, pid, origin)
                || !g.unit_visible_to(u.id, pid)
            {
                return false;
            }
            let spec = &g.rules.units[u.kind];
            if spec.domain.as_deref() == Some("air") {
                u.air_patrol && u.air_patrol_pos.is_some_and(|p| g.wdist(p, to) <= 1)
            } else {
                spec.anti_air_strength > 0.0 && g.wdist(u.pos, to) <= spec.anti_air_range.max(1)
            }
        })
    }

    /// Use the low end of the current rules' combat range. Each surviving
    /// bomber can contribute again next turn if the capital is in range.
    fn crossing_volley(g: &Game, cid: u32, guard: u32, wings: &[u32]) -> Option<(Vec<u32>, f64)> {
        let u = &g.units[&guard];
        let mut shots: Vec<_> = wings
            .iter()
            .copied()
            .filter_map(|id| {
                if g.wdist(g.air_operation_origin(id), u.pos) > g.unit_attack_range(id)
                    || g.strike_blocked(id, u.pos)
                {
                    return None;
                }
                let (a, d) = g.ranged_strike_strengths(id, guard, u.pos)?;
                Some((Reverse(Self::breach_rolls(g, a, d).0), id))
            })
            .collect();
        shots.sort_unstable();
        let mut hp = u.hp;
        let mut aircraft = Vec::new();
        let mut support = 0.0;
        for (Reverse(hit), id) in shots.into_iter().take(MAX_BOMBERS) {
            aircraft.push(id);
            let target = g.cities[&cid].pos;
            if g.wdist(g.air_operation_origin(id), target) <= g.unit_attack_range(id)
                && !g.strike_blocked(id, target)
            {
                if let Some((a, d)) = g.ranged_city_strengths(id, cid) {
                    support += f64::from(Self::breach_rolls(g, a, d).0);
                }
            }
            hp -= hit;
            if hp <= 0 {
                return Some((aircraft, support));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
