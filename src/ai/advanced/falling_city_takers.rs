//! `falling-city-calls-the-takers`: a hostile city with its walls down and at
//! most [`TAKER_CALL_CITY_HP`] health is taken this turn when a body can, and
//! otherwise calls the nearest healthy land melee bodies one safe step in.
//!
//! **Why (10-08/10-09 live Emperor census, host combat rows).** 27 siege
//! targets were driven to walls 0 and at most 25 health by our own strikes;
//! 17 fell within two turns, 4 took three to eight, and 6 never fell. In the
//! ten slow or lost cases healthy melee bodies stood 4 to 9 tiles off and
//! held there, or walked away, while the city sat at 1 to 25 health for 3 to
//! 7 turns and then healed: Amboise (civvis-20261009T212029Z, t149) "waits
//! for a body" with a Knight at 8 tiles and a Man-at-Arms at 9; Majapahit
//! (civvis-20261009T114819Z) at 1 health turns 163 to 169 with a full
//! Pike-and-Shot holding 7 tiles out; Shizuoka (civvis-20261009T065447Z) at 1
//! health four turns with a Knight at 5 and a Courser at 4 to 7. The breach
//! the air surge finishes covers only cities at one health, inside six tiles,
//! with the surge running, and moves only the single nearest body.
//!
//! A city behind fallen walls cannot strike, so the approach costs only the
//! danger of the units around it, which the step reads.
//!
//! ## `winning-capital-calls-every-taker`
//!
//! **Why (live Emperor duel `civvis-t1*-20261213T081847Z`, Aztec against
//! Mali, Conquest and Score on).** Our strikes broke Niani's walls by t225
//! and held the city at 20 to 60 health of 200 for the rest of the game, 26
//! turns. Niani was Mali's original capital, so its capture would have won by
//! Conquest at once. Our takers, two or three Modern AT and a Giant Death
//! Robot at full health, were never nearer than 14 tiles, beyond this rule's
//! [`TAKER_CALL_REACH`] of 8, and the city's health swung across its 50 line.
//! The campaign named Niani as its first objective while the army held at
//! home, and we lost on Score at t251, 1094 to 1959. The nine other original
//! capitals breached for three turns or more in 2026-12-11..13 each had a
//! taker within 1 to 6 tiles.
//!
//! **What the gene does.** A city whose capture completes Domination
//! ([`AdvancedAi::capture_completes_domination`]) calls takers once its walls
//! are down and its health is at most [`WINNING_CAPITAL_CALL_HP`], from any
//! distance whose road reaches it within [`WINNING_CAPITAL_CALL_TURNS`] of
//! the body's own movement, up to [`WINNING_CAPITAL_CALL_PER_CITY`] a turn.
//! It is served before any other falling city. Bodies the turn has already
//! claimed, such as garrisons and breach keepers, stay where they are, and
//! each step still passes the danger check. Off, nothing changes.

use super::{AdvancedAi, StrategicPlan};
use crate::game::Game;
use crate::shared_sort::SharedSort;
use std::collections::BTreeSet;

/// A falling city: walls down and at most this much health
/// (`falling-city-outranks-the-heal`'s line).
pub(super) const TAKER_CALL_CITY_HP: i32 = super::battle_planner::FALLING_CITY_HP;
/// How far a falling city calls a taker from.
pub(super) const TAKER_CALL_REACH: i32 = super::battle_planner::FALLING_CITY_REACH;
/// Turns of its own movement within which a called taker's road must reach
/// the city's ring.
pub(super) const TAKER_CALL_TURNS: f64 = 3.0;
/// Bodies called to one falling city on one turn.
pub(super) const TAKER_CALL_PER_CITY: usize = 2;
/// Falling cities served on one turn.
pub(super) const TAKER_CALL_CITIES: usize = 2;
/// The health a called body must have: fit to fight
/// (`battle_planner::ROTATE_HP`).
pub(super) const TAKER_CALL_MIN_HP: i32 = super::battle_planner::ROTATE_HP;
/// `winning-capital-calls-every-taker`: the city whose capture wins calls
/// takers at or under this health (half a city's 200).
pub(super) const WINNING_CAPITAL_CALL_HP: i32 = 100;
/// `winning-capital-calls-every-taker`: turns of its own movement within
/// which a called taker's road must reach the winning city.
pub(super) const WINNING_CAPITAL_CALL_TURNS: f64 = 8.0;
/// `winning-capital-calls-every-taker`: bodies called to the winning city on
/// one turn.
pub(super) const WINNING_CAPITAL_CALL_PER_CITY: usize = 3;

impl AdvancedAi {
    /// `winning-capital-calls-every-taker`: whether taking the city at `cid`
    /// wins the game by Domination. False with the gene off.
    pub(super) fn falling_city_wins_the_game(&self, g: &Game, pid: usize, cid: u32) -> bool {
        self.winning_capital_calls_every_taker && Self::capture_completes_domination(g, pid, cid)
    }

    /// The falling cities this turn: the city whose capture wins first, then
    /// the plan target and capitals, then the weakest. Empty with both genes
    /// off.
    pub(super) fn falling_cities_calling(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Vec<u32> {
        if !self.falling_city_calls_the_takers && !self.winning_capital_calls_every_taker {
            return Vec::new();
        }
        let mut falling: Vec<u32> = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.is_at_war(pid, city.owner)
                    && city.wall_hp <= 0
                    && ((self.falling_city_calls_the_takers && city.hp <= TAKER_CALL_CITY_HP)
                        || (city.hp <= WINNING_CAPITAL_CALL_HP
                            && self.falling_city_wins_the_game(g, pid, city.id)))
                    && self.air_assault_target_visible(g, pid, city.pos)
            })
            .map(|city| city.id)
            .collect();
        falling.sort_by_key_shared(|cid| {
            let city = &g.cities[cid];
            (
                !self.falling_city_wins_the_game(g, pid, *cid),
                Some(*cid) != plan.target_city,
                !city.is_capital,
                city.hp,
                *cid,
            )
        });
        falling.truncate(TAKER_CALL_CITIES);
        falling
    }

    /// Our land melee bodies with movement left that could take or close on
    /// the city at `cid`: unspent, unlinked, not already claimed this turn,
    /// within `reach` tiles.
    fn falling_city_bodies(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        claimed: &BTreeSet<u32>,
        min_hp: i32,
        reach: i32,
    ) -> Vec<u32> {
        let target = g.cities[&cid].pos;
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                !claimed.contains(uid)
                    && spec.class == "military"
                    && spec.is_melee_capable()
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && !g.is_embarked(unit)
                    && unit.hp >= min_hp
                    && unit.moves_left > 0.0
                    && !unit.acted
                    && unit.linked_to.is_none()
                    && g.wdist(unit.pos, target) <= reach
            })
            .collect()
    }

    /// Run after the air assault's breach pass, before the unit loop: take
    /// each falling city a body can take this turn, else call up to
    /// [`TAKER_CALL_PER_CITY`] bodies one safe step closer. Returns the
    /// bodies it moved, which the unit loop then leaves alone.
    pub(super) fn plan_falling_city_takers(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut reserved = BTreeSet::new();
        for cid in self.falling_cities_calling(g, pid, plan) {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if city.owner == pid
                || !g.is_at_war(pid, city.owner)
                || Self::should_defer_city_capture(g, pid, cid)
            {
                continue;
            }
            let (target, name, health) = (city.pos, city.name.clone(), city.hp);
            let mut taken: BTreeSet<u32> = claimed.union(&reserved).copied().collect();
            // Take it now if a body's ring step and blow do. Only bodies that
            // could reach the ring this turn are simulated.
            let mut ready: Vec<u32> = self
                .falling_city_bodies(
                    g,
                    pid,
                    cid,
                    &taken,
                    super::air_city_assault::AIR_ASSAULT_BREACH_TAKER_HP,
                    TAKER_CALL_REACH,
                )
                .into_iter()
                .filter(|uid| {
                    let unit = &g.units[uid];
                    f64::from(g.wdist(unit.pos, target)) <= unit.moves_left.ceil() + 1.0
                })
                .collect();
            ready.sort_by_shared(|left, right| {
                let blow = |uid: &u32| {
                    let unit = &g.units[uid];
                    g.unit_strength(unit, false) * f64::from(unit.hp.clamp(0, 100)) / 100.0
                };
                blow(right)
                    .total_cmp(&blow(left))
                    .then_with(|| left.cmp(right))
            });
            if let Some((taker, actions)) = self
                .air_assault_best_capture(g, pid, cid, &ready)
                .filter(|(taker, _)| self.capture_holdable(g, pid, cid, *taker))
            {
                let origin = g.units[&taker].pos;
                // `phantom-capture-keeps-the-siege`: see `capture_is_contingent`.
                let contingent = self.capture_is_contingent(g, cid);
                if actions.iter().all(|action| g.apply(pid, action).is_ok()) {
                    self.note_board_capture(g, pid, cid, contingent);
                    self.resolve_city_dispositions(g, pid, plan.strategy);
                    reserved.insert(taker);
                    crate::think!(self.journal(), Military, Decision,
                        "Taking the falling city of {}", name;
                        "{} {} walks in from {} tiles on {} health behind fallen walls; city captured {}",
                        crate::reasoning::plain(g.units.get(&taker).map_or("unit", |unit| unit.kind.as_str())),
                        taker, g.wdist(origin, target), health,
                        g.cities.get(&cid).is_some_and(|city| city.owner == pid);
                        target);
                    continue;
                }
            }
            // Nobody takes it this turn: call the nearest fit bodies in.
            // `winning-capital-calls-every-taker`: the city whose capture
            // wins calls from any distance its road covers in
            // `WINNING_CAPITAL_CALL_TURNS`. The old reach with the gene off.
            let wins = self.falling_city_wins_the_game(g, pid, cid);
            let (reach, call_turns, per_city) = if wins {
                (
                    i32::MAX,
                    WINNING_CAPITAL_CALL_TURNS,
                    WINNING_CAPITAL_CALL_PER_CITY,
                )
            } else if self.falling_city_calls_the_takers && health <= TAKER_CALL_CITY_HP {
                (TAKER_CALL_REACH, TAKER_CALL_TURNS, TAKER_CALL_PER_CITY)
            } else {
                continue;
            };
            taken = claimed.union(&reserved).copied().collect();
            let mut callers: Vec<(usize, u32)> = self
                .falling_city_bodies(g, pid, cid, &taken, TAKER_CALL_MIN_HP, reach)
                .into_iter()
                .filter(|uid| g.wdist(g.units[uid].pos, target) >= 2)
                .filter_map(|uid| {
                    let moves = g.rules.units[g.units[&uid].kind].moves.max(1.0);
                    g.route_distance(uid, target, 1)
                        .filter(|steps| *steps as f64 <= call_turns * moves)
                        .map(|steps| (steps, uid))
                })
                .collect();
            callers.sort();
            let mut called = 0;
            for (steps, uid) in callers {
                if called >= per_city {
                    break;
                }
                let from = g.wdist(g.units[&uid].pos, target);
                let mut board = g.speculative_clone();
                if self
                    .air_assault_advance(&mut board, pid, uid, target, true)
                    .filter(|action| g.apply(pid, action).is_ok())
                    .is_none()
                {
                    continue;
                }
                reserved.insert(uid);
                called += 1;
                crate::think!(self.journal(), Military, Decision,
                    "The {} closes on the falling city of {}", crate::reasoning::plain(g.units[&uid].kind.as_str()), name;
                    "{} health behind fallen walls; from {} tiles to {} ({} road steps out){}",
                    health, from, g.wdist(g.units[&uid].pos, target), steps,
                    if wins { "; winning-capital-calls-every-taker: its capture wins the game" } else { "" };
                    target);
            }
        }
        reserved
    }
}

#[cfg(test)]
mod tests;
