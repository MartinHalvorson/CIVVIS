//! Heretic hunt: a faithless Domination seat runs down the enemy Apostles and
//! Missionaries converting its cities.
//!
//! ★★★ THE CONQUEROR LOST TO MISSIONARIES. Live King 20261001T022028Z held
//! thirteen cities, eleven of them Muslim and two Catholic at turn 130; by
//! turn 140 Brazil's spreaders had turned seven Catholic and Brazil won a
//! Religious victory at turn 147, against three times its military. The seat
//! issued ONE `CONDEMN_HERETIC` that game. 024402Z (Religious loss at 168)
//! issued ten in a hundred-turn war with a 31-city faith. `condemn_step` only
//! condemns a spreader already standing on or beside the unit that happens to
//! be acting; one that walks past three tiles from every garrison converts
//! unopposed. Condemning needs only a war with the spreader's owner, a land
//! military unit on its tile and a move left, and the seat is at war most of
//! the game.
//!
//! **Bounded on purpose.** Only spreaders inside our borders or within
//! [`HUNT_HOME_REACH`] tiles of one of our cities are hunted, only by bodies
//! already near home, only when the walk leaves a move to condemn with and the
//! hunter is not left exposed to half its health in blows, and a spreader of
//! a competing faith the empire is deliberately sheltering is spared
//! (`preserve_competing_faith`).

use super::*;
use std::collections::BTreeSet;

/// Spreaders this close to one of our cities are hunted.
const HUNT_HOME_REACH: i32 = 4;
/// Hunters start this close to one of our cities, so the hunt never pulls a
/// unit off a distant front.
const HUNTER_HOME_REACH: i32 = 6;
/// A hunter keeps at least this much health.
const HUNTER_MIN_HP: i32 = 30;
/// How much of its health a hunter may be left exposed to after condemning.
const HUNTER_DANGER_SHARE: f64 = 0.5;
/// A soldier this close to the enemy city its group is sent to is on that
/// siege, and is not sent after a spreader it cannot condemn this turn.
const SIEGE_REACH: i32 = 8;

impl AdvancedAi {
    /// Whether the heretic hunt runs for this seat: a Domination seat under
    /// `air-surge-2`, and every seat under either faith-war gene.
    pub(in crate::ai::advanced) fn heretic_hunt_runs(&self, g: &Game) -> bool {
        self.fights_the_converter()
            || self.world_religion_condemns_the_faith_2
            || (self.air_surge_2
                && self.active_victory_target(g) == Some(VictoryTarget::Domination))
    }

    /// Plan and apply this frame's condemnations. Returns the hunters, which
    /// the ordinary unit loop must leave alone.
    pub(crate) fn plan_heretic_hunt(
        &mut self,
        g: &mut Game,
        pid: usize,
        reserved: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut hunters = BTreeSet::new();
        // This dedicated hunt answers a religious win, not every possible
        // spread. In the Deity Duel 034551Z, with Religious Victory off,
        // it diverted a Bombard at t148 and an Artillery at t156 even though
        // the only rival capital was still standing. The ordinary local
        // condemnation pass is independent and still applies.
        if !g.victory_conditions.religious || !self.heretic_hunt_runs(g) {
            return hunters;
        }
        let v2 = self.fights_the_converter();
        let peace_hunt = self.world_religion_condemns_the_faith_2;
        let active_pursue = v2 || peace_hunt;
        let can_condemn_unit = |unit: &crate::game::Unit| {
            unit.owner != pid
                && g.rules.units[unit.kind].class == "religious"
                && (g.is_at_war(pid, unit.owner)
                    || (active_pursue && self.world_religion_condemns(g, unit)))
        };
        // Fast zero-allocation exit when no condemnable enemy religious unit
        // exists on the board.
        if !g.units.values().any(can_condemn_unit) {
            return hunters;
        }
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if homes.is_empty() {
            return hunters;
        }
        let home_reach = if active_pursue {
            HUNT_HOME_REACH + 1
        } else {
            HUNT_HOME_REACH
        };
        let hunter_reach = if active_pursue {
            HUNTER_HOME_REACH + 1
        } else {
            HUNTER_HOME_REACH
        };

        // Apostles first: they convert hardest and fight theologically.
        let mut spreaders: Vec<(u8, i32, u32, Pos, usize)> = g
            .units
            .values()
            .filter(|unit| {
                can_condemn_unit(unit)
                    && (in_our_land(g, pid, unit.pos) || near_home(g, &homes, unit.pos, home_reach))
                    && !self.preserve_competing_faith(g, pid, unit)
            })
            .map(|unit| {
                let rank = match unit.kind.as_str() {
                    "apostle" => 0,
                    "missionary" => 1,
                    _ => 2,
                };
                let distance = homes
                    .iter()
                    .map(|home| g.wdist(*home, unit.pos))
                    .min()
                    .unwrap_or(i32::MAX);
                (rank, distance, unit.id, unit.pos, unit.owner)
            })
            .collect();
        spreaders.sort();
        let mut uncondemned: Vec<(u32, Pos, usize)> = Vec::new();
        for (_, _, target, at, owner) in spreaders {
            if !g.units.contains_key(&target) {
                continue;
            }
            let mut candidates: Vec<(i32, u32)> = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| {
                    let unit = &g.units[uid];
                    let spec = &g.rules.units[unit.kind];
                    spec.class == "military"
                        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        && !reserved.contains(uid)
                        && !hunters.contains(uid)
                        && unit.hp >= HUNTER_MIN_HP
                        && unit.moves_left > 0.0
                        && !unit.acted
                        && unit.linked_to.is_none()
                        && !g.is_embarked(unit)
                        && near_home(g, &homes, unit.pos, hunter_reach)
                        && g.wdist(unit.pos, at) <= spec.moves.max(1.0) as i32
                })
                .map(|uid| (g.wdist(g.units[&uid].pos, at), uid))
                .collect();
            candidates.sort();
            let mut condemned = false;
            for (_, uid) in candidates {
                let Some(actions) = Self::hunt_actions(g, pid, uid, target, at) else {
                    continue;
                };
                if !actions.iter().all(|action| g.apply(pid, action).is_ok()) {
                    continue;
                }
                hunters.insert(uid);
                condemned = true;
                *g.players[pid]
                    .counters
                    .entry("heretic_hunt:condemned".to_string())
                    .or_insert(0) += 1;
                think!(self.journal(), Faith, Decision,
                       "{} condemns a heretic", plain(g.units[&uid].kind.as_str());
                       "an enemy spreader {} tiles from our cities, hunted before it converts one; {}"
                       , homes.iter().map(|home| g.wdist(*home, at)).min().unwrap_or(0)
                       , if self.active_victory_target(g) == Some(VictoryTarget::Domination) {
                           "a faithless Domination seat has no other counter"
                       } else {
                           "a war with its owner is the one thing that lets our soldiers remove it"
                       }; at);
                break;
            }
            if active_pursue && !condemned && g.units.contains_key(&target) {
                uncondemned.push((target, at, owner));
            }
        }
        // Pass 2 (`faith-war-at-match-point-2` / `world-religion-condemns-the-faith-2`):
        // pursue remaining threatening or World-Congress-condemned spreaders
        // near our cities with the nearest free home soldier so it intercepts
        // and condemns them on the next turn.
        if active_pursue && !uncondemned.is_empty() {
            for (target, at, owner) in uncondemned {
                let Some(spreader) = g.units.get(&target) else {
                    continue;
                };
                if !self.faith_war_v2_pursues(g, pid, owner)
                    && !self.world_religion_v2_pursues(g, pid, spreader)
                {
                    continue;
                }
                // A land unit that follows a spreader to sea condemns nobody.
                if g.map.get(at).is_none_or(|tile| g.rules.is_water(tile)) {
                    continue;
                }
                let match_point = self.faith_war_v2_reading(g, pid, owner).is_some();
                let mut pursuers: Vec<(i32, i32, u32)> = g
                    .player_unit_ids(pid)
                    .into_iter()
                    .filter(|uid| {
                        let unit = &g.units[uid];
                        let spec = &g.rules.units[unit.kind];
                        spec.class == "military"
                            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                            && !reserved.contains(uid)
                            && !hunters.contains(uid)
                            && unit.hp >= 40
                            && unit.moves_left > 0.0
                            && !unit.acted
                            && unit.linked_to.is_none()
                            && !g.is_embarked(unit)
                            && near_home(g, &homes, unit.pos, hunter_reach)
                            && g.wdist(unit.pos, at) <= hunter_reach
                            && !spec.siege
                            && (match_point || !self.is_on_a_siege(g, pid, *uid))
                    })
                    .map(|uid| {
                        let unit = &g.units[&uid];
                        let moves = g.rules.units[unit.kind].moves.round() as i32;
                        let dist = g.wdist(unit.pos, at);
                        // Fewest turns to intercept, preferring faster units, then
                        // closer distance, then lower unit id.
                        let eta = (dist + moves.max(1) - 1) / moves.max(1);
                        (eta, dist, uid)
                    })
                    .collect();
                pursuers.sort();
                for (_, _, uid) in pursuers {
                    let mut moved = false;
                    for _ in 0..4 {
                        let Some(cur) = g.units.get(&uid) else {
                            break;
                        };
                        if cur.moves_left <= 0.0 || cur.pos == at {
                            break;
                        }
                        let Some(step) = g
                            .route_step(uid, at, 0)
                            .or_else(|| g.route_step(uid, at, 1))
                        else {
                            break;
                        };
                        if step == cur.pos || g.wdist(step, at) > g.wdist(cur.pos, at) {
                            break;
                        }
                        let hp = f64::from(cur.hp);
                        if super::super::battle_planner::strike_danger(g, pid, step, uid)
                            >= hp * HUNTER_DANGER_SHARE
                        {
                            break;
                        }
                        if g.apply(
                            pid,
                            &Action::Move {
                                unit: uid,
                                to: step,
                            },
                        )
                        .is_err()
                        {
                            break;
                        }
                        moved = true;
                        if g.units
                            .get(&uid)
                            .is_some_and(|u| u.pos == at && u.moves_left > 0.0)
                            && g.units.contains_key(&target)
                            && g.apply(
                                pid,
                                &Action::CondemnHeretic {
                                    unit: uid,
                                    target_unit: target,
                                },
                            )
                            .is_ok()
                        {
                            *g.players[pid]
                                .counters
                                .entry("heretic_hunt:condemned".to_string())
                                .or_insert(0) += 1;
                            break;
                        }
                    }
                    if moved {
                        hunters.insert(uid);
                        break;
                    }
                }
            }
        }
        hunters
    }

    /// Whether this soldier's group is sent to an enemy city within
    /// [`SIEGE_REACH`] of it. In the replay of the filmed game
    /// `rhai5-ffa-20261226T121245Z`, turns 125-140, the chase after China's
    /// Apostles moved 32 of seat 2's soldiers, Bombards among them, while it
    /// was at war with Macedon.
    fn is_on_a_siege(&self, g: &Game, pid: usize, uid: u32) -> bool {
        self.force_groups.iter().any(|group| {
            group.units.contains(&uid)
                && g.wdist(g.units[&uid].pos, group.objective) <= SIEGE_REACH
                && g.city_at(group.objective).is_some_and(|city| {
                    let owner = g.cities[&city].owner;
                    owner != pid && g.is_at_war(pid, owner)
                })
        })
    }

    /// The walk onto the spreader's tile and the condemnation, simulated
    /// together: the walk must land with a move to spare, the condemnation
    /// must remove the spreader, and the hunter must not stand in reach of
    /// half its health.
    pub(crate) fn hunt_actions(
        g: &Game,
        pid: usize,
        uid: u32,
        target: u32,
        at: Pos,
    ) -> Option<Vec<Action>> {
        let mut board = g.speculative_clone();
        let mut actions = Vec::new();
        if board.units.get(&uid)?.pos != at {
            let step = Action::MoveTo { unit: uid, to: at };
            if board.apply(pid, &step).is_err()
                || board.units.get(&uid).is_none_or(|unit| unit.pos != at)
                || board.units[&uid].moves_left <= 0.0
            {
                return None;
            }
            actions.push(step);
        }
        let condemn = Action::CondemnHeretic {
            unit: uid,
            target_unit: target,
        };
        if board.apply(pid, &condemn).is_err() || board.units.contains_key(&target) {
            return None;
        }
        actions.push(condemn);
        let hp = f64::from(board.units.get(&uid)?.hp);
        (super::super::battle_planner::strike_danger(&board, pid, at, uid)
            < hp * HUNTER_DANGER_SHARE)
            .then_some(actions)
    }
}

fn near_home(g: &Game, homes: &[Pos], pos: Pos, reach: i32) -> bool {
    homes.iter().any(|home| g.wdist(*home, pos) <= reach)
}

fn in_our_land(g: &Game, pid: usize, pos: Pos) -> bool {
    g.map
        .get(pos)
        .and_then(|tile| tile.owner_city)
        .and_then(|cid| g.cities.get(&cid))
        .is_some_and(|city| city.owner == pid)
}

#[cfg(test)]
mod tests;
