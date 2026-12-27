//! `free-shot-is-taken`: a shooter the ladder would walk or hold past a
//! legal shot takes the shot first.
//!
//! **The defect, read off the live ledger.** In 24 Deity duels
//! (2026-12-03/04, `civ6_tactics_ledger` frame-0 states) our healthy ranged
//! units began 1,738 unit-turns with an at-war combat unit inside their own
//! range. They fired on 1,119 and did not on 493 healthy ones: 322 of those
//! were sent a MOVE_TO instead (an escort, a march, a garrison walk), 53 got
//! no order and 38 a FORTIFY. A ranged blow costs the shooter nothing, so
//! each of those is damage the seat chose not to deal.
//!
//! **Why the ladder passes them by.** `advanced_military_step_with_decline`
//! is some forty-five branches, most of which end by walking the unit or by
//! `fortify_or_stop`, and a Fortify spends the unit's movement, so nothing
//! after the branch can still fire. Only the tactical branches look for a
//! target. A unit claimed by any earlier branch never reaches them.
//!
//! **The gene.** Before a shooter's ladder pass (`credited_military_step`,
//! so the serial loop and the planned intents both read it), when the unit
//! holds a legal ranged strike on a tile with an at-war unit:
//!
//! 1. The unit's whole turn is rehearsed on a cloned board with the gene
//!    off. If the rehearsal strikes with it, the ladder is left alone: it
//!    has a blow of its own, chosen with more context than this has.
//! 2. Otherwise the best shot on offer is priced on a clone: a kill first,
//!    then the most damage. A shot that deals nothing is not taken.
//! 3. It is fired when one of these holds:
//!    - it kills, and the shooter survives the worst reply on its tile;
//!    - the rehearsal ended on the tile the unit stands on (it would have
//!      held here anyway), unless the unit is under `FREE_SHOT_RESTING_HP`
//!      and has not moved or struck this turn (it is resting, and a blow
//!      costs it the heal);
//!    - the rehearsal walked, and all of these hold: the walk is not one a
//!      shot may replace (a bound civilian guard's, a siege engine's, a
//!      civilian's capture, or the withdrawal of a unit the baseline holds
//!      in recovery, `BasicAi::recovering_units`: 45 HP in, 80 out); the
//!      unit stands at `FREE_SHOT_RESTING_HP` or more; the shot deals
//!      `FREE_SHOT_WALK_DAMAGE` or more; and the unit survives the worst
//!      reply on its tile after the shot. A strike spends the unit's
//!      movement (`Game::consume_unit_attack`), so this shot costs it the
//!      turn's walk: a march arrives a turn later with the blow dealt.
//!
//! The ladder's pass still follows, for the unit a promotion lets move after
//! its attack.
//!
//! Off by default; with it off nothing here is read.

use super::last_orders::OrderStep;
use super::*;

/// A shooter under this that has neither moved nor struck is resting, and a
/// shooter under this does not give up its walk for a shot that does not
/// kill.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn FREE_SHOT_RESTING_HP() -> i32 { crate::ai::knobs::i(723, 50) }

/// A shot under this is not worth a turn's walk: a third of an even blow.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn FREE_SHOT_WALK_DAMAGE() -> i32 { crate::ai::knobs::i(724, 10) }

/// One priced shot.
struct PricedShot {
    action: Action,
    target: Pos,
    kills: usize,
    wall_siege: bool,
    damage: i32,
    /// The board after the shot, for the reply on the shooter's tile.
    after: Game,
}

/// What the verdict reads about one shooter and its best shot.
#[derive(Clone, Copy, Debug)]
pub(super) struct Standing {
    /// The shot removes an at-war unit.
    pub(super) kills: bool,
    /// The shooter outlives the worst reply on its tile after the shot.
    pub(super) survives: bool,
    /// The rehearsed pass ended on the tile the unit stands on.
    pub(super) holds: bool,
    pub(super) hp: i32,
    /// The unit has neither moved nor struck this turn.
    pub(super) rested: bool,
    /// The walk is one a shot does not replace: a Builder's or Settler's
    /// bound guard, a siege engine on its march, a civilian's capture, the
    /// withdrawal of a unit in the baseline's recovery.
    pub(super) bound: bool,
    /// What the shot takes off the units on its tile.
    pub(super) damage: i32,
}

/// Whether the shot is fired. The module comment's three cases.
pub(super) fn free_shot_verdict(standing: Standing) -> bool {
    let healthy = standing.hp >= FREE_SHOT_RESTING_HP();
    if standing.kills && standing.survives {
        return true;
    }
    if standing.holds {
        return standing.kills || healthy || !standing.rested;
    }
    !standing.bound && healthy && standing.survives && standing.damage >= FREE_SHOT_WALK_DAMAGE()
}

impl AdvancedAi {
    /// The legal ranged strikes of `uid` on tiles holding an at-war unit.
    fn free_shots_on_offer(g: &Game, pid: usize, uid: u32) -> Vec<Action> {
        g.legal_unit_combat_actions(pid, uid)
            .into_iter()
            .filter(|action| match action {
                Action::Ranged { target, .. } => {
                    Self::at_war_units_at(g, pid, *target).next().is_some()
                }
                _ => false,
            })
            .collect()
    }

    fn at_war_units_at(g: &Game, pid: usize, pos: Pos) -> impl Iterator<Item = u32> + '_ {
        g.unit_ids_at(pos).iter().copied().filter(move |other| {
            let other = &g.units[other];
            other.owner != pid && g.is_at_war(pid, other.owner)
        })
    }

    /// The best shot on offer: most kills, then siege engines pressing our
    /// walled cities, then most damage, then the lowest tile so the choice
    /// does not turn on enumeration order.
    fn best_free_shot(g: &Game, pid: usize, shots: Vec<Action>) -> Option<PricedShot> {
        let mut best: Option<PricedShot> = None;
        let walled_cities: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                (city.wall_hp > 0).then_some(city.pos)
            })
            .collect();
        for action in shots {
            let Action::Ranged { target, .. } = action else {
                continue;
            };
            let mut before_stack = [(0u32, 0i32); 8];
            let mut before_len = 0usize;
            let mut before_overflow: Vec<(u32, i32)> = Vec::new();
            let mut wall_siege = false;
            for other in Self::at_war_units_at(g, pid, target) {
                let unit = &g.units[&other];
                if g.rules.units[unit.kind].siege
                    && walled_cities.iter().any(|&pos| g.wdist(pos, unit.pos) <= 3)
                {
                    wall_siege = true;
                }
                let entry = (other, unit.hp);
                if before_overflow.is_empty() && before_len < before_stack.len() {
                    before_stack[before_len] = entry;
                    before_len += 1;
                } else {
                    if before_overflow.is_empty() {
                        before_overflow.extend_from_slice(&before_stack[..before_len]);
                    }
                    before_overflow.push(entry);
                }
            }
            let mut after = g.speculative_clone();
            if after.apply(pid, &action).is_err() {
                continue;
            }
            let mut kills = 0;
            let mut damage = 0;
            let before_slice: &[(u32, i32)] = if !before_overflow.is_empty() {
                before_overflow.as_slice()
            } else {
                &before_stack[..before_len]
            };
            for &(other, hp) in before_slice {
                match after.units.get(&other) {
                    Some(unit) => damage += (hp - unit.hp).max(0),
                    None => {
                        kills += 1;
                        damage += hp;
                    }
                }
            }
            if damage <= 0 {
                continue;
            }
            let candidate = PricedShot {
                action,
                target,
                kills,
                wall_siege,
                damage,
                after,
            };
            let better = best.as_ref().is_none_or(|cur| {
                candidate
                    .kills
                    .cmp(&cur.kills)
                    .then_with(|| candidate.wall_siege.cmp(&cur.wall_siege))
                    .then_with(|| candidate.damage.cmp(&cur.damage))
                    .then_with(|| cur.target.cmp(&candidate.target))
                    .is_gt()
            });
            if better {
                best = Some(candidate);
            }
        }
        best
    }

    /// Break ties among mandatory withdrawals only. Never trade a better
    /// heal, a shorter walk or a turn of rest for an extra shot.
    pub(super) fn retreat_with_line_of_fire(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        safe: &[(i32, i32, crate::Pos)],
    ) -> Option<crate::Pos> {
        let (rate, distance, first) = *safe.first()?;
        let u = g.units.get(&uid)?;
        let spec = &g.rules.units[u.kind];
        if first == u.pos
            || u.attacks_left <= 0
            || u.linked_to.is_some()
            || g.is_embarked(u)
            || (spec.sets_up() && !g.siege_may_attack_after_moving(u))
            || safe
                .get(1)
                .is_none_or(|&(r, d, _)| (r, d) != (rate, distance))
        {
            return None;
        }
        let range = g.unit_attack_range(uid);
        let arrivals = g.approach_arrivals(uid);
        let visible = self.battlefront_visibility(g, pid);
        safe.iter()
            .take_while(|&&(r, d, _)| (r, d) == (rate, distance))
            .map(|&(_, _, tile)| tile)
            .find(|&tile| {
                arrivals.iter().any(|&(at, left)| at == tile && left > 0.0)
                    && g.map.get(tile).is_some_and(|t| !g.rules.is_water(t))
                    && g.wdisk(tile, range).into_iter().any(|at| {
                        g.sees(&visible, at)
                            && g.city_at(at).is_none()
                            && !g.strike_blocked(uid, at)
                            && Self::at_war_units_at(g, pid, at).any(|id| {
                                let enemy = &g.units[&id];
                                let kind = &g.rules.units[enemy.kind];
                                kind.class == "military"
                                    && kind.domain.as_deref() != Some("air")
                                    && self.battlefront_unit_visible(g, pid, id)
                            })
                            && g.unit_has_line_of_sight_from(uid, tile, at)
                    })
            })
    }

    /// A shooter that has already walked to safety cannot rest this turn.
    /// Spend its remaining shot before the rotation claims its orders.
    pub(super) fn fire_after_rotation(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        under_fire: bool,
    ) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let spec = &g.rules.units[unit.kind];
        if !self.free_shot_is_taken
            || !unit.moved
            || !unit.acted
            || unit.attacks_left <= 0
            || unit.moves_left <= 0.0
            || !spec.has_ranged_attack()
            || spec.domain.as_deref() == Some("air")
            || g.is_embarked(unit)
            || unit.linked_to.is_some()
        {
            return false;
        }
        let shots = Self::free_shots_on_offer(g, pid, uid);
        if shots.is_empty() {
            return false;
        }
        let Some(shot) = Self::best_free_shot(g, pid, shots) else {
            return false;
        };
        if (under_fire && shot.kills == 0)
            || !self.finisher_survives_reach(&shot.after, pid, uid)
            || g.apply(pid, &shot.action).is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "Unit {uid} fires from cover after withdrawing";
            "it already moved to recover and still has a legal shot worth {} damage", shot.damage;
            shot.target);
        true
    }

    /// `free-shot-is-taken`, before one ladder pass of `uid`. `None` with the
    /// gene off, for a unit with no shot on offer, and whenever the ladder is
    /// to play the pass itself.
    pub(super) fn free_shot_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        decline_settlers: bool,
    ) -> Option<bool> {
        if !self.free_shot_is_taken {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if !spec.has_ranged_attack()
            || spec.domain.as_deref() == Some("air")
            || unit.attacks_left <= 0
            || unit.moves_left <= 0.0
            || g.war_mask_cached(pid) == Some(0)
        {
            return None;
        }
        let (stood, hp, rested) = (unit.pos, unit.hp, !unit.moved && !unit.acted);
        let (kind, siege) = (unit.kind, spec.siege);
        let shots = Self::free_shots_on_offer(g, pid, uid);
        if shots.is_empty() {
            return None;
        }
        // A wounded, rested shooter (`hp < FREE_SHOT_RESTING_HP && rested`)
        // only passes `free_shot_verdict` when its best shot kills; checking
        // the shot first avoids cloning `self` and rehearsing the full ladder
        // when no shot can kill.
        let mut precomputed_shot: Option<PricedShot> = None;
        if hp < FREE_SHOT_RESTING_HP() && rested {
            let shot = Self::best_free_shot(g, pid, shots)?;
            if shot.kills == 0 {
                return None;
            }
            precomputed_shot = Some(shot);
            // Re-collect is unnecessary because we hold `precomputed_shot`.
            // A ranged unit's tactical rehearsal never settles, so omit the
            // settlement atlases from the clone.
            let saved_settlement_atlas = std::mem::take(&mut self.settlement_atlas);
            let saved_settlement_prefilter = std::mem::take(&mut self.settlement_prefilter);
            let saved_narrows_atlas = std::mem::take(&mut self.narrows_atlas);
            let mut rehearsal = self.clone();
            self.settlement_atlas = saved_settlement_atlas;
            self.settlement_prefilter = saved_settlement_prefilter;
            self.narrows_atlas = saved_narrows_atlas;
            rehearsal.free_shot_is_taken = false;
            let mut board = g.speculative_clone();
            let intent =
                rehearsal.plan_general_unit_turn(&mut board, pid, uid, plan, decline_settlers);
            let strikes = intent.actions.iter().any(|action| {
                matches!(
                    action,
                    Action::Attack { unit, .. }
                        | Action::Ranged { unit, .. }
                        | Action::PriorityTarget { unit, .. }
                        if *unit == uid
                )
            });
            if strikes {
                return None;
            }
            let holds = board.units.get(&uid).is_some_and(|unit| unit.pos == stood);
            let shot = precomputed_shot.take()?;
            let survives = self.finisher_survives_reach(&shot.after, pid, uid);
            let bound = siege
                || intent.step == OrderStep::CivilianCapture
                || self.base.recovering_units.contains(&uid)
                || self.builder_guard_reserved(uid)
                || self.guard_is_bound_to_any_settler(uid);
            if !free_shot_verdict(Standing {
                kills: shot.kills > 0,
                survives,
                holds,
                hp,
                rested,
                bound,
                damage: shot.damage,
            }) {
                return None;
            }
            g.apply(pid, &shot.action).ok()?;
            self.force_groups_dirty = true;
            self.ordering(OrderStep::TacticalAttack);
            think!(self.journal(), Military, Detail,
                   "Free shot: {kind} {uid} at {:?} fires on {:?} for {} ({})",
                   stood, shot.target, shot.damage,
                   if shot.kills > 0 { "a kill" } else if holds { "it would have held here" } else { "before its walk" };
                   "free-shot-is-taken: the ladder would have left this shot unfired");
            return Some(true);
        }
        // The ladder's own turn for this unit, with the gene off so the
        // rehearsal does not ask this question again. A clone's journal is
        // silent (`reasoning::Journal::clone`).
        let saved_settlement_atlas = std::mem::take(&mut self.settlement_atlas);
        let saved_settlement_prefilter = std::mem::take(&mut self.settlement_prefilter);
        let saved_narrows_atlas = std::mem::take(&mut self.narrows_atlas);
        let mut rehearsal = self.clone();
        self.settlement_atlas = saved_settlement_atlas;
        self.settlement_prefilter = saved_settlement_prefilter;
        self.narrows_atlas = saved_narrows_atlas;
        rehearsal.free_shot_is_taken = false;
        let mut board = g.speculative_clone();
        let intent = rehearsal.plan_general_unit_turn(&mut board, pid, uid, plan, decline_settlers);
        let strikes = intent.actions.iter().any(|action| {
            matches!(
                action,
                Action::Attack { unit, .. }
                    | Action::Ranged { unit, .. }
                    | Action::PriorityTarget { unit, .. }
                    if *unit == uid
            )
        });
        if strikes {
            return None;
        }
        let holds = board.units.get(&uid).is_some_and(|unit| unit.pos == stood);
        let shot = precomputed_shot.or_else(|| Self::best_free_shot(g, pid, shots))?;
        let survives = self.finisher_survives_reach(&shot.after, pid, uid);
        let bound = siege
            || intent.step == OrderStep::CivilianCapture
            || self.base.recovering_units.contains(&uid)
            || self.builder_guard_reserved(uid)
            || self.guard_is_bound_to_any_settler(uid);
        if !free_shot_verdict(Standing {
            kills: shot.kills > 0,
            survives,
            holds,
            hp,
            rested,
            bound,
            damage: shot.damage,
        }) {
            return None;
        }
        g.apply(pid, &shot.action).ok()?;
        self.force_groups_dirty = true;
        self.ordering(OrderStep::TacticalAttack);
        think!(self.journal(), Military, Detail,
               "Free shot: {kind} {uid} at {:?} fires on {:?} for {} ({})",
               stood, shot.target, shot.damage,
               if shot.kills > 0 { "a kill" } else if holds { "it would have held here" } else { "before its walk" };
               "free-shot-is-taken: the ladder would have left this shot unfired");
        Some(true)
    }
}

#[cfg(test)]
mod tests;
