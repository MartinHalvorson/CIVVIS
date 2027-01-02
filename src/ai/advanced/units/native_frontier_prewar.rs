//! One mobile defender answers a visible mass at an unwalled native frontier.

use super::*;
use crate::game::{Unit, MIRRORED_SEAT};
use crate::setup::{GameSpeed, MapScript};
use std::cmp::Reverse;

const MIN_RIVAL_RATIO: f64 = 2.5;
const MAX_UNIT_RADIUS: i32 = 6;
const MAX_ARRIVAL_TURN: u32 = 2;
const MIN_DEFENDER_HP: i32 = 80;

impl AdvancedAi {
    /// In the latest three-seat host archive, Japan at Panamá t23, Germany
    /// at Maracaibo t27 and Georgia at Popayán t29 each put at least three
    /// capturers within three hexes, at least two within two. They declared
    /// one or two turns later. The capital-only reserve did not post a body
    /// at the first two cities, and a new unit could not train before impact.
    /// Only move a genuinely spare unit if there is a short observed road.
    pub(super) fn stage_native_frontier_prewar(
        &self,
        g: &mut Game,
        pid: usize,
        already_held: &[(u32, f64, i32)],
    ) -> Option<u32> {
        if let Some((cid, uid)) = self.frontier_guard_at_post(g, pid, already_held) {
            self.base.fortify_or_stop(g, pid, uid);
            think!(self.journal(), Military, Decision,
                "{} keeps its local guard", g.cities[&cid].name;
                "The visible approach still threatens this unwalled frontier before war");
            return Some(uid);
        }
        let (cid, uid, path) = self.native_frontier_prewar_route(g, pid, already_held)?;
        let mut moved = false;
        for to in path {
            if !g.can_move(uid, to) || !self.base.path_move(g, pid, uid, to) {
                break;
            }
            moved = true;
        }
        if moved {
            think!(
                self.journal(), Military, Detail,
                "One mobile defender stages at {}", g.cities[&cid].name;
                "A stronger rival has a visible column near an unwalled frontier city. The capital and existing guards stay in place";
                g.cities[&cid].pos
            );
        }
        moved.then_some(uid)
    }

    /// A soldier already inside the city makes the dispatch below
    /// unnecessary. Reserve it as well. Otherwise the next assignment
    /// can march it straight back to the capital (Nuri and Nicomedia).
    fn frontier_guard_at_post(
        &self,
        g: &Game,
        pid: usize,
        already_held: &[(u32, f64, i32)],
    ) -> Option<(u32, u32)> {
        if pid != MIRRORED_SEAT
            || !self.plays_planning_rules()
            || (!self.frontier_walls_before_the_surprise
                && !self.threatened_city_buys_its_defender_2)
            || g.host_observed.is_empty()
            || !Self::early_archers_window_open(g, pid)
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.original_owner != pid || !Self::frontier_watch_city(g, pid, cid) {
                continue;
            }
            let Some(&uid) = g.unit_ids_at(city.pos).iter().find(|&&id| {
                let u = &g.units[&id];
                u.owner == pid
                    && u.moves_left > 0.0
                    && !u.acted
                    && u.linked_to.is_none()
                    && frontier_soldier(g, u, false)
                    && !self.guard_is_bound_to_any_settler(id)
                    && !self.builder_guard_reserved(id)
                    && !self.active_siege_member(g, pid, id)
                    && self.owner_of(g, pid, id).is_none()
                    && !already_held.iter().any(|&(held, _, _)| held == id)
            }) else {
                continue;
            };
            // Coba had multiple Warriors at the gates. A recent purchase
            // also covers the longer approach that triggered the buy, but
            // never beyond the short reinforcement window.
            let close = self.frontier_walls_before_the_surprise
                && g.players
                    .iter()
                    .any(|p| self.opening_invasion_at(g, pid, cid, p.id));
            if close || (self.threatened_city_buys_its_defender_2
                && self.threatened_defender_bought.get(&cid).is_some_and(|&turn| {
                    g.turn.saturating_sub(turn) <= g.standard_duration(super::super::threatened_city_purchase::THREATENED_PURCHASE_COOLDOWN)
                })
                && Self::capital_watch_seen(g, pid, city.pos, MAX_UNIT_RADIUS).any(|unit| {
                    let rival = unit.owner;
                    frontier_soldier(g, unit, true)
                        && g.host_observed.contains(&unit.pos)
                        && Self::border_rival_hostile(g, pid, rival)
                        && !g.shares_the_win(pid, rival)
                        && !g.are_friends(pid, rival)
                        && !g.are_allied(pid, rival)
                        && g.peace_treaty_until(pid, rival).is_none()
                        && !self.four_faces_spares(g, pid, rival)
                })) {
                return Some((cid, uid));
            }
        }
        None
    }

    fn native_frontier_prewar_route(
        &self,
        g: &Game,
        pid: usize,
        already_held: &[(u32, f64, i32)],
    ) -> Option<(u32, u32, Vec<Pos>)> {
        let v = &g.victory_conditions;
        let general = self.plays_planning_rules();
        let seats = crate::mirror::modeled_major_player_count(g);
        let early_limit = if general {
            (g.game_speed.scale(88.0).round() as u32).max(44)
        } else {
            44
        };
        let duel = seats == 2;
        let early_three = if general {
            seats >= 3 && g.turn <= early_limit
        } else {
            seats == 3
                && g.turn <= 44
                && g.difficulty == "deity"
                && g.map_script == MapScript::Pangaea
        };
        if pid != MIRRORED_SEAT
            || g.turn < 16
            || g.host_observed.is_empty()
            || (!general
                && (!(duel || early_three)
                    || g.game_speed != GameSpeed::Online
                    || !v.domination
                    || !v.score
                    || v.science
                    || v.culture
                    || v.religious
                    || v.diplomatic
                    || !self.conquest_or_score_seat(g)))
        {
            return None;
        }
        let mixed_column_mode = duel || (general && !early_three);
        let capital = &g.cities[&Self::capital_watch_city(g, pid)?];
        if capital.hp < CITY_MAX_HP
            || Self::capital_watch_seen(g, pid, capital.pos, 2)
                .any(|u| frontier_soldier(g, u, true) && g.host_observed.contains(&u.pos))
            || g.players
                .iter()
                .enumerate()
                .any(|(rival, p)| p.is_major() && g.is_at_war(pid, rival))
        {
            return None;
        }
        let home_power = g.military_power(pid).max(1.0);
        let mut danger = None;
        let mut best = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.is_capital
                || city.original_owner != pid
                || city.hp < CITY_MAX_HP
                || g.city_max_wall_hp(city) > 0
                || g.unit_ids_at(city.pos).iter().any(|uid| {
                    g.units
                        .get(uid)
                        .is_some_and(|unit| unit.owner == pid && frontier_soldier(g, unit, false))
                })
            {
                continue;
            }
            // In a duel (or after the early opening on wider maps) a mixed
            // column already threatens a new settlement at three tiles. At
            // Nicaea a Courser, Spearman and Archer were visible there two
            // turns before war. Count only troops that can match the city's
            // defense and insist on two actual capturers.
            let defense = mixed_column_mode.then(|| g.city_strength(cid));
            let mut nearby = BTreeMap::<usize, (usize, usize)>::new();
            for unit in Self::capital_watch_seen(g, pid, city.pos, 3) {
                if !frontier_soldier(g, unit, !mixed_column_mode)
                    || !g.host_observed.contains(&unit.pos)
                {
                    continue;
                }
                let priority = if let Some(defense) = defense {
                    let spec = &g.rules.units[unit.kind];
                    if spec.strength.max(spec.ranged_strength) < defense {
                        continue;
                    }
                    spec.is_melee_capable()
                } else {
                    g.wdist(unit.pos, city.pos) <= 2
                };
                let local = nearby.entry(unit.owner).or_default();
                local.0 += 1;
                local.1 += usize::from(priority);
            }
            let pressure = nearby
                .into_iter()
                .filter_map(|(rival, (total, priority))| {
                    (total >= 3
                        && priority >= 2
                        && (!mixed_column_mode
                            || (!g.same_team(pid, rival)
                                && !self.four_faces_spares(g, pid, rival)
                                && matches!(
                                    g.players[rival]
                                        .observed_diplomatic_state
                                        .get(&pid)
                                        .map(String::as_str),
                                    Some("UNFRIENDLY" | "DENOUNCED")
                                )))
                        && !g.are_friends(pid, rival)
                        && !g.are_allied(pid, rival)
                        && g.peace_treaty_until(pid, rival).is_none()
                        && g.military_power(rival) >= MIN_RIVAL_RATIO * home_power)
                        .then_some((priority, total))
                })
                .max();
            let coast = pressure.is_none();
            let pressure = if let Some(pressure) = pressure {
                pressure
            } else if general && self.frontier_ship_in_reach(g, pid, cid, home_power) {
                // Existing land columns get first choice. A single visible
                // ship can only call a free local shooter to the coast.
                (1, 1)
            } else {
                continue;
            };
            for uid in g.player_unit_ids(pid) {
                let unit = &g.units[&uid];
                let near = g.wdist_capped(unit.pos, city.pos, MAX_UNIT_RADIUS);
                if near > MAX_UNIT_RADIUS
                    || (coast
                        && (near > 3
                            || !g.rules.units[unit.kind].has_ranged_attack()
                            || g.nbrs(unit.pos).into_iter().any(|p| {
                                g.city_at(p)
                                    .is_some_and(|c| c != cid && g.cities[&c].owner == pid)
                            })))
                    || unit.hp < MIN_DEFENDER_HP
                    || unit.moves_left <= 0.0
                    || unit.acted
                    || unit.linked_to.is_some()
                    || !frontier_soldier(g, unit, false)
                    || g.city_at(unit.pos).is_some()
                    || self.guard_is_bound_to_any_settler(uid)
                    || self.builder_guard_reserved(uid)
                    || self.active_siege_member(g, pid, uid)
                    || self.owner_of(g, pid, uid).is_some()
                    || already_held.iter().any(|&(held, _, _)| held == uid)
                    || g.unit_ids_at(unit.pos).iter().any(|other| {
                        g.units
                            .get(other)
                            .is_some_and(|u| u.owner == pid && u.kind == "settler")
                    })
                {
                    continue;
                }
                let Some(route) = g.route_preview(uid, city.pos) else {
                    continue;
                };
                let Some(&(_, arrival)) = route.last() else {
                    continue;
                };
                if arrival > MAX_ARRIVAL_TURN || (coast && arrival > 1) {
                    continue;
                }
                let path: Vec<_> = route
                    .iter()
                    .take_while(|&&(to, turn)| {
                        turn == 0
                            && g.host_observed.contains(&to)
                            && g.map.get(to).is_some_and(|tile| {
                                !g.rules.is_water(tile)
                                    && tile.owner_city.is_none_or(|id| {
                                        g.cities.get(&id).is_some_and(|c| c.owner == pid)
                                    })
                            })
                    })
                    .map(|&(to, _)| to)
                    .collect();
                let Some(&first) = path.first() else { continue };
                if !g.can_move(uid, first) {
                    continue;
                }
                let field = danger.get_or_insert_with(|| battle_planner::DangerField::new(g, pid));
                // Keep the longest safe forward prefix. A peace warning is no
                // reason to walk into existing fire from a raider.
                let safe = path
                    .into_iter()
                    .take_while(|&to| field.danger(to, uid) <= 1e-9)
                    .collect::<Vec<_>>();
                let Some(&end) = safe.last() else { continue };
                let remaining = g.wdist(end, city.pos);
                if remaining >= near {
                    continue;
                }
                let key = (Reverse(pressure), arrival, remaining, cid, uid);
                if best.as_ref().is_none_or(|(old, _)| key < *old) {
                    best = Some((key, safe));
                }
            }
        }
        best.map(|((_, _, _, cid, uid), path)| (cid, uid, path))
    }

    // A denounced major can take an unwalled coast in one crossing. At Setia
    // the Galley appeared two tiles out. A free Archer walked away just before
    // the declaration. Require an observed water approach to this exact city.
    fn frontier_ship_in_reach(&self, g: &Game, pid: usize, cid: u32, home_power: f64) -> bool {
        let pos = g.cities[&cid].pos;
        if !BasicAi::city_is_coastal(g, cid) {
            return false;
        }
        let ship = g.units.values().any(|u| {
            let rival = u.owner;
            let spec = &g.rules.units[u.kind];
            rival != pid
                && spec.promotion_class == "naval_melee"
                && spec.is_melee_capable()
                && u.hp >= MIN_DEFENDER_HP
                && g.wdist_capped(u.pos, pos, 2) <= 2
                && g.host_observed.contains(&u.pos)
                && Self::capital_watch_suspect(g, pid, rival)
                && matches!(
                    g.players[rival]
                        .observed_diplomatic_state
                        .get(&pid)
                        .map(String::as_str),
                    Some("DENOUNCED")
                )
                && !g.same_team(pid, rival)
                && !self.four_faces_spares(g, pid, rival)
                && !g.are_friends(pid, rival)
                && !g.are_allied(pid, rival)
                && g.peace_treaty_until(pid, rival).is_none()
                && g.military_power(rival) >= MIN_RIVAL_RATIO * home_power
                && g.sees(&g.player_vision_frame(pid), u.pos)
                && g.unit_visible_to(u.id, pid)
                && g.unit_strength(u, false) >= g.city_strength(cid)
                && g.nbrs(pos).into_iter().any(|p| {
                    g.host_observed.contains(&p)
                        && g.wdist(p, u.pos) <= 1
                        && g.map.get(p).is_some_and(|t| g.is_open_water(t))
                })
        });
        // Do not draw another unit away from home if a healthy land
        // defender already covers this coast. At Setia a Legion was close
        // while one Galley patrolled, then moved away before the invasion.
        ship && !g.units.values().any(|u| {
            u.owner == pid
                && u.hp >= MIN_DEFENDER_HP
                && g.wdist_capped(u.pos, pos, 3) <= 3
                && frontier_soldier(g, u, true)
                && g.city_at(u.pos).is_none()
        })
    }
}

fn frontier_soldier(g: &Game, u: &Unit, capturer: bool) -> bool {
    let spec = &g.rules.units[u.kind];
    u.hp > 0
        && spec.class == "military"
        && !spec.siege
        && spec.promotion_class != "recon"
        && spec.domain.as_deref().is_none_or(|domain| domain == "land")
        && !g.is_embarked(u)
        && (spec.is_melee_capable() || (!capturer && spec.has_ranged_attack()))
}

#[cfg(test)]
mod tests;
