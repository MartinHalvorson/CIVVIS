//! `city-state-levies-reinforce-wars`: extend city-state military levies to
//! every victory lane during major wars and add peacetime border deterrence
//! levies when a stronger non-friend threatens the empire.
//!
//! In Gathering Storm, levying a Suzerained city-state transfers all of its
//! standing military units to our control for 30 standard turns (20 at Quick)
//! at 1x unit Production cost — 75% cheaper than buying units directly — and
//! Foreign Ministry (already seated across empires by
//! `every-plaza-seats-the-ministry`) halves that Gold price again while adding
//! +4 Combat Strength to every levied unit. Yet `AdvancedAi` previously called
//! `levy_city_state_military` only when `plan.strategy` was `Conquest` or
//! `Recovery`, leaving Science, Culture, Diplomacy, Religion, and Expansion
//! seats unable to levy Suzerained armies during major wars or to raise instant
//! deterrence against stronger hostile neighbors.
//!
//! With this opt-in gene on:
//! - During any major war on any lane, the seat evaluates Suzerained
//!   city-states with meaningful forces (`>= 2` military units or `>= 60`
//!   total combat strength), weighting `strength / cost` by proximity to war
//!   enemies or own cities, and may levy up to two per turn while respecting
//!   the upkeep floor and reserve share.
//! - At peace, if a met non-friend/non-allied major rival within 16 tiles
//!   outweighs our army by `>= 1.5x` (or has denounced us at `>= 1.15x`), the
//!   seat may levy one nearby Suzerained city-state (`>= 3` units and `>= 100`
//!   strength) out of surplus Gold above its safety reserve (a lower reserve
//!   when Foreign Ministry is active).
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::{AdvancedAi, GrandStrategy, StrategicPlan};
use crate::game::{Action, Game};

const WAR_LEVY_MIN_UNITS: usize = 2;
const WAR_LEVY_MIN_STRENGTH: f64 = 60.0;
const WAR_LEVY_MAX_PER_TURN: usize = 2;
const LEVY_NEAR_DISTANCE: i32 = 14;

const PEACE_LEVY_MIN_UNITS: usize = 3;
const PEACE_LEVY_MIN_STRENGTH: f64 = 100.0;
const PEACE_THREAT_DISTANCE: i32 = 16;
const PEACE_THREAT_RATIO: f64 = 1.5;
const PEACE_DENOUNCED_RATIO: f64 = 1.15;
const PEACE_RESERVE_BASE: f64 = 420.0;
const PEACE_RESERVE_FOREIGN_MINISTRY: f64 = 250.0;

struct LevyFilter<'a> {
    spendable: f64,
    min_units: usize,
    min_strength: f64,
    require_near: bool,
    anchors: &'a [crate::Pos],
    near_distance: i32,
}

impl AdvancedAi {
    fn minor_levy_profile(g: &Game, minor: usize) -> (usize, f64) {
        let mut count = 0usize;
        let mut strength = 0.0;
        for unit in g.units.values() {
            if unit.owner == minor
                && unit.levied_from.is_none()
                && g.rules.units[unit.kind].class == "military"
            {
                count += 1;
                strength += g.unit_strength(unit, true);
            }
        }
        (count, strength)
    }

    fn minor_near_any_city(g: &Game, minor: usize, anchors: &[crate::Pos], max_dist: i32) -> bool {
        if anchors.is_empty() {
            return false;
        }
        g.cities
            .values()
            .filter(|city| city.owner == minor)
            .any(|minor_city| {
                anchors
                    .iter()
                    .any(|pos| g.wdist(minor_city.pos, *pos) <= max_dist)
            })
    }

    fn best_levy_candidate(g: &Game, pid: usize, filter: &LevyFilter<'_>) -> Option<usize> {
        if filter.spendable <= 0.0 {
            return None;
        }
        g.players
            .iter()
            .filter(|minor| minor.is_minor && !minor.is_barbarian && minor.alive)
            .filter_map(|minor| {
                let cost = g.levy_cost(pid, minor.id)?;
                if cost > filter.spendable + f64::EPSILON {
                    return None;
                }
                let (count, strength) = Self::minor_levy_profile(g, minor.id);
                if filter.require_near {
                    if count < filter.min_units || strength < filter.min_strength {
                        return None;
                    }
                } else if count < filter.min_units && strength < filter.min_strength {
                    return None;
                }
                let near =
                    Self::minor_near_any_city(g, minor.id, filter.anchors, filter.near_distance);
                if filter.require_near && !near {
                    return None;
                }
                let proximity_mult = if near { 1.5 } else { 1.0 };
                let score = (strength / cost.max(1.0)) * proximity_mult;
                Some((score, strength, std::cmp::Reverse(minor.id), minor.id))
            })
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| left.1.total_cmp(&right.1))
                    .then(left.2.cmp(&right.2))
            })
            .map(|(_, _, _, minor)| minor)
    }

    /// Run enhanced wartime and peacetime-deterrence city-state levies when
    /// `city-state-levies-reinforce-wars` is enabled. Returns `false` when off
    /// so the shipped Conquest/Recovery-only path remains bit-identical.
    pub(super) fn city_state_levies_reinforce_wars_step(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.city_state_levies_reinforce_wars
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return false;
        }
        let own_positions: Vec<crate::Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| city.pos)
            .collect();
        if own_positions.is_empty() {
            return true;
        }
        let my_power = g.military_power(pid);
        let floor = self.purchase_upkeep_floor(g, pid, 0.0);
        let enemies = self.one_war_enemies(g, pid);

        if !enemies.is_empty() {
            let max_enemy_power = enemies
                .iter()
                .map(|enemy| g.military_power(*enemy))
                .fold(0.0_f64, f64::max);
            let urgent = matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            ) || my_power < max_enemy_power;
            let reserve_share = if urgent { 0.20 } else { 0.35 };
            let mut anchors = own_positions;
            for city in g.cities.values() {
                if enemies.contains(&city.owner) {
                    anchors.push(city.pos);
                }
            }
            for _ in 0..WAR_LEVY_MAX_PER_TURN {
                let gold = g.players[pid].gold;
                let spendable = (gold * (1.0 - reserve_share) - 20.0)
                    .min(gold - floor)
                    .max(0.0);
                let filter = LevyFilter {
                    spendable,
                    min_units: WAR_LEVY_MIN_UNITS,
                    min_strength: WAR_LEVY_MIN_STRENGTH,
                    require_near: false,
                    anchors: &anchors,
                    near_distance: LEVY_NEAR_DISTANCE,
                };
                let Some(player) = Self::best_levy_candidate(g, pid, &filter) else {
                    break;
                };
                if g.apply(pid, &Action::LevyMilitary { player }).is_err() {
                    break;
                }
            }
            return true;
        }

        // Peacetime deterrence: levy a nearby Suzerained army when a stronger
        // or denouncing non-friend major looms within border range.
        let mut threat_anchors: Vec<crate::Pos> = Vec::new();
        for rival in &g.players {
            if rival.id == pid
                || !rival.alive
                || !rival.is_major()
                || g.same_team(pid, rival.id)
                || !g.has_met(pid, rival.id)
                || g.are_friends(pid, rival.id)
                || g.are_allied(pid, rival.id)
            {
                continue;
            }
            let their_power = g.military_power(rival.id);
            let denounced = rival
                .denounced_until
                .get(&pid)
                .is_some_and(|until| *until > g.turn);
            let threatening = their_power >= my_power * PEACE_THREAT_RATIO + 30.0
                || (denounced && their_power >= my_power * PEACE_DENOUNCED_RATIO + 20.0);
            if !threatening {
                continue;
            }
            for city in g.cities.values().filter(|city| city.owner == rival.id) {
                if own_positions
                    .iter()
                    .any(|pos| g.wdist(*pos, city.pos) <= PEACE_THREAT_DISTANCE)
                {
                    threat_anchors.push(city.pos);
                }
            }
        }
        if threat_anchors.is_empty() {
            return true;
        }
        let has_foreign_ministry = g.cities.values().any(|city| {
            city.owner == pid
                && city.buildings.iter().any(|b| {
                    !city.pillaged_buildings.contains(b)
                        && g.building_is_family(*b, crate::name!("foreign_ministry"))
                })
        });
        let safety_floor = floor.max(if has_foreign_ministry {
            PEACE_RESERVE_FOREIGN_MINISTRY
        } else {
            PEACE_RESERVE_BASE
        });
        let gold = g.players[pid].gold;
        let spendable = (gold * 0.55).min(gold - safety_floor).max(0.0);
        let mut anchors = own_positions;
        anchors.extend(threat_anchors);
        let filter = LevyFilter {
            spendable,
            min_units: PEACE_LEVY_MIN_UNITS,
            min_strength: PEACE_LEVY_MIN_STRENGTH,
            require_near: true,
            anchors: &anchors,
            near_distance: PEACE_THREAT_DISTANCE,
        };
        if let Some(player) = Self::best_levy_candidate(g, pid, &filter) {
            let _ = g.apply(pid, &Action::LevyMilitary { player });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::VictoryTarget;
    use super::*;
    use crate::game::Game;
    use crate::Pos;

    fn levy_board() -> (Game, usize, Pos) {
        let mut g = Game::new_full(2, 24, 16, 2811, 200, 1, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let p0 = g.units[&s0].pos;
        g.found_city_for(0, p0, None);
        let s1 = g
            .player_unit_ids(1)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let p1 = g.units[&s1].pos;
        g.found_city_for(1, p1, None);
        let minor = g
            .players
            .iter()
            .find(|p| p.is_minor && !p.is_barbarian)
            .unwrap()
            .id;
        let minor_pos = g
            .cities
            .values()
            .find(|c| c.owner == minor)
            .map(|c| c.pos)
            .unwrap_or_else(|| {
                let pos = g
                    .nbrs(p0)
                    .into_iter()
                    .find(|n| !g.rules.is_water(&g.map.tiles[n]))
                    .unwrap_or(p0);
                g.found_city_for(minor, pos, None);
                pos
            });
        g.players[0].envoys.clear();
        g.players[0].envoys.push((minor, 6));
        g.players[0].gold = 1800.0;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.players[0].met.insert(minor);
        g.players[minor].met.insert(0);
        let ring: Vec<Pos> = g
            .nbrs(minor_pos)
            .into_iter()
            .filter(|n| !g.rules.is_water(&g.map.tiles[n]))
            .collect();
        for pos in ring.into_iter().take(3) {
            g.spawn_unit("musketman", minor, pos);
        }
        g.board_written();
        (g, minor, minor_pos)
    }

    #[test]
    fn city_state_levies_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("city-state-levies-reinforce-wars", |ai| {
            ai.city_state_levies_reinforce_wars
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.city_state_levies_reinforce_wars);
    }

    #[test]
    fn science_seat_levies_suzerained_army_during_major_war() {
        let (mut g, minor, _) = levy_board();
        g.at_war.insert((0, 1));
        g.board_written();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(!off.city_state_levies_reinforce_wars_step(&mut g, 0, &plan));
        assert!(g.units.values().all(|u| u.levied_from != Some(minor)));

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_city_state_levies_reinforce_wars();
        assert!(on.city_state_levies_reinforce_wars_step(&mut g, 0, &plan));
        assert!(
            g.units
                .values()
                .any(|u| u.owner == 0 && u.levied_from == Some(minor)),
            "Science seat at war with a major should levy its Suzerained city-state army"
        );
    }

    #[test]
    fn peacetime_deterrence_levies_against_stronger_nearby_rival() {
        let (mut g, minor, _) = levy_board();
        let c0 = g.cities.values().find(|c| c.owner == 0).unwrap().pos;
        let c1_id = g.cities.values().find(|c| c.owner == 1).unwrap().id;
        // Move rival city within deterrence range and give rival a superior army.
        let near = g
            .wdisk(c0, 8)
            .into_iter()
            .find(|p| *p != c0 && !g.rules.is_water(&g.map.tiles[p]) && g.city_at(*p).is_none())
            .unwrap();
        g.cities.get_mut(&c1_id).unwrap().pos = near;
        let rival_spawns: Vec<Pos> = g
            .nbrs(near)
            .into_iter()
            .filter(|n| !g.rules.is_water(&g.map.tiles[n]))
            .take(4)
            .collect();
        for pos in rival_spawns {
            g.spawn_unit("infantry", 1, pos);
        }
        // Move minor city within range of our capital as well.
        let minor_cid = g.cities.values().find(|c| c.owner == minor).unwrap().id;
        let near_minor = g
            .wdisk(c0, 6)
            .into_iter()
            .find(|p| {
                *p != c0
                    && *p != near
                    && !g.rules.is_water(&g.map.tiles[p])
                    && g.city_at(*p).is_none()
            })
            .unwrap();
        g.cities.get_mut(&minor_cid).unwrap().pos = near_minor;
        g.players[0].gold = 1200.0;
        g.board_written();

        let plan = StrategicPlan {
            strategy: GrandStrategy::Diplomacy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_city_state_levies_reinforce_wars();
        assert!(on.city_state_levies_reinforce_wars_step(&mut g, 0, &plan));
        assert!(
            g.units
                .values()
                .any(|u| u.owner == 0 && u.levied_from == Some(minor)),
            "peacetime deterrence should levy a nearby Suzerained army against a stronger rival"
        );
    }
}
