//! Forcing replies: pricing the enemy's strongest answer to an attack.
//!
//! Before a unit attacks, the tactical search asks what the enemy can do to it
//! afterwards. `forcing_attacks_to` builds the small set of attacks on one
//! victim, `forcing_reply_line` searches them to `FORCING_REPLY_DEPTH`, keeping
//! the `FORCING_REPLY_WIDTH` strongest, and `forcing_reply_penalty` and its
//! `_applied` and `_from_position` forms price the result on the board at hand.
//! `enemy_can_force_a_reply_against_any` answers whether a search is needed at
//! all, and `note_illegal_attack` records a candidate the engine refused.
//!
//! Only nodes with another ply to search need to keep the resulting boards.

use super::*;
use crate::shared_sort::SharedSort;

impl AdvancedAi {
    /// Candidate attacks on one tactical victim. `Game::legal_actions` also
    /// enumerates production, diplomacy, spies, purchases, every movement,
    /// and every other unit target; calling it at each reply-search node made
    /// late-game turns spend most of their time proving irrelevant actions
    /// irrelevant. Build the small target-specific superset here and let
    /// `Game::apply` remain the authoritative legality check.
    pub(super) fn forcing_attacks_to(
        position: &Game,
        enemy: usize,
        victim_pos: Pos,
        only_unit: Option<u32>,
    ) -> Vec<Action> {
        let mut replies = Vec::new();
        let mut add_unit = |unit: &crate::game::Unit| {
            if unit.owner != enemy || unit.moves_left <= 0.0 || unit.attacks_left <= 0 {
                return;
            }
            let spec = &position.rules.units[unit.kind];
            let distance = position.wdist(unit.pos, victim_pos);
            if spec.domain.as_deref() == Some("air") {
                if distance <= position.unit_attack_range(unit.id) {
                    replies.push(Action::AirStrike {
                        unit: unit.id,
                        target: victim_pos,
                    });
                }
                return;
            }
            if spec.class != "military" || position.is_embarked(unit) {
                return;
            }
            if spec.has_ranged_attack() && distance <= position.unit_attack_range(unit.id) {
                replies.push(Action::Ranged {
                    unit: unit.id,
                    target: victim_pos,
                });
            }
            if spec.is_melee_capable() && distance == 1 {
                replies.push(Action::Attack {
                    unit: unit.id,
                    target: victim_pos,
                });
            }
        };
        if let Some(id) = only_unit {
            // After a step, only the mover can finish this reply.
            if let Some(unit) = position.units.get(&id) {
                add_unit(unit);
            }
        } else {
            position.units.with_owner_ids(enemy, |ids| {
                for id in ids {
                    if let Some(unit) = position.units.get(id) {
                        add_unit(unit);
                    }
                }
            });
            position.cities.with_ids_for_owner(enemy, |cids| {
                for cid in cids {
                    let Some(city) = position.cities.get(cid) else {
                        continue;
                    };
                    // ★★★★ THE CALLER PROVES THESE ILLEGAL BY CLONING THE WHOLE
                    // GAME. Every reply this function returns is tried as
                    // `let mut branch = position.clone(); if branch.apply(..).is_err()
                    // { continue; }` — so a city with no walls left, a spent
                    // strike, no Encampment, or a victim three tiles away cost a
                    // full game copy to establish something the city already
                    // knew. Both strikes were pushed unconditionally for every
                    // enemy city at every forcing node. These are the engine's own
                    // preconditions from `do_city_strike` and
                    // `do_encampment_strike`, asked before the copy rather than
                    // after it; the branch was discarded either way, so no search
                    // value moves. Range only — line of sight and the
                    // occupied-tile rules stay where they are, because those the
                    // clone must still answer.
                    if position.city_can_strike(city) && position.wdist(city.pos, victim_pos) <= 2 {
                        replies.push(Action::CityStrike {
                            city: city.id,
                            target: victim_pos,
                        });
                    }
                    for district in position.defending_districts(city) {
                        if position.defending_district_can_strike(city, &district)
                            && position.wdist(district.pos, victim_pos) <= 2
                        {
                            replies.push(
                                position.defending_district_strike_action(
                                    city.id, &district, victim_pos,
                                ),
                            );
                        }
                    }
                }
            });
        }
        replies
    }

    /// One-ply-then-extend search depth used to price a forcing reply: the
    /// direct reply ply, plus one further extension ply chosen by
    /// [`Self::forcing_reply_line`]'s own recursion. Named so the value only
    /// has to be justified once, at its declaration, instead of read back
    /// out of a bare `2` at the call site in
    /// [`Self::forcing_reply_penalty_from_position`].
    const FORCING_REPLY_DEPTH: usize = 2;

    /// Chess-style move-ordering width: after every forcing reply at a node
    /// is generated and scored, only this many of the strongest
    /// captures/checks are extended into another ply. Named so the value is
    /// documented once instead of read back out of a bare `.take(4)`.
    const FORCING_REPLY_WIDTH: usize = 4;

    /// Debug text for one forcing-reply candidate, used only as a sort
    /// tie-break key when two candidates already share the same primary
    /// score (see the `sort_by` in [`Self::forcing_reply_line`]). Takes the
    /// raw `Action`(s) rather than a precomputed `String` so the
    /// (allocating) `Debug` formatting happens lazily, inside the
    /// comparator's `then_with`, and only for the rare pair that actually
    /// ties — every other candidate never pays for a label at all.
    pub(super) fn forcing_reply_label(reply: &Action, followup: &Option<Action>) -> String {
        match followup {
            Some(followup) => format!("{reply:?} -> {followup:?}"),
            None => format!("{reply:?}"),
        }
    }

    /// Preserve the attacker's turn order and the board's neighbor order.
    /// Moving cannot replenish a spent attack. For ordinary units it also
    /// leaves the type and range promotions unchanged, so even before
    /// copying the board we know which destinations are too far away.
    /// Siege range can grow beside a Balloon or Drone. Keep every approach
    /// for those units and measure again on the moved board.
    fn forcing_approaches(
        position: &Game,
        enemy: usize,
        victim_pos: Pos,
        direct_attackers: &[u32],
    ) -> std::vec::IntoIter<(u32, Pos)> {
        let mut approaches = Vec::new();
        position.units.with_owner_ids(enemy, |ids| {
            for id in ids {
                let Some(unit) = position.units.get(id) else {
                    continue;
                };
                if unit.attacks_left <= 0 || direct_attackers.contains(&unit.id) {
                    continue;
                }
                let spec = &position.rules.units[unit.kind];
                if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                    continue;
                }
                let reach = position.unit_attack_range(unit.id);
                if position.wdist(unit.pos, victim_pos) > reach + 2 {
                    continue;
                }
                let bound = (spec.promotion_class != "siege").then_some(reach.max(1));
                for to in position.nbrs(unit.pos) {
                    if let Some(range) = bound {
                        if position.wdist_capped(to, victim_pos, range) > range {
                            continue;
                        }
                    }
                    if position.can_move(unit.id, to) {
                        approaches.push((unit.id, to));
                    }
                }
            }
        });
        approaches.into_iter()
    }

    /// Fast read-only proof that `position.apply(enemy, reply)` will return
    /// `Err(...)`, sparing a full `Game::speculative_clone()` on doomed
    /// direct replies (LOS-blocked ranged or city shots, setup siege that
    /// already moved, stacked city shooters, and domain- or cost-illegal
    /// melee blows). Deliberately omits vision-frame allocation so legal
    /// shots never pay for visibility twice.
    fn forcing_reply_cannot_apply(position: &Game, enemy: usize, reply: &Action) -> bool {
        match reply {
            Action::Attack { unit, target } => {
                let Some(u) = position.units.get(unit) else {
                    return true;
                };
                position.strike_blocked(*unit, *target)
                    || !position.unit_can_melee_target_domain(*unit, *target)
                    || !position.melee_target_territory_open(u, *target)
                    || !position.can_pay_melee_entry(*unit, *target)
                    || (position.is_embarked(u)
                        && position
                            .map
                            .get(*target)
                            .map(|t| position.rules.is_water(t))
                            .unwrap_or(true))
            }
            Action::Ranged { unit, target } => {
                let Some(u) = position.units.get(unit) else {
                    return true;
                };
                let spec = &position.rules.units[u.kind];
                position.strike_blocked(*unit, *target)
                    || (spec.sets_up() && u.moved && !position.siege_may_attack_after_moving(u))
                    || position.shooter_stacked_in_city(*unit)
                    || !position.unit_has_line_of_sight(*unit, *target)
            }
            Action::CityStrike { city, target } => {
                let Some(c) = position.cities.get(city) else {
                    return true;
                };
                position.city_at(*target).is_some()
                    || position.defending_district_at(*target).is_some()
                    || !position.line_of_sight_from(c.pos, *target)
                    || position.peaceful_foreign_unit_at(enemy, *target)
            }
            Action::AirStrike { unit, target } => {
                position.strike_blocked(*unit, *target)
                    || position.wdist(position.air_operation_origin(*unit), *target)
                        > position.unit_attack_range(*unit)
            }
            _ => false,
        }
    }

    /// Fast read-only proof that stepping `attacker` to `to` cannot yield any
    /// legal follow-up strike on `victim_pos` (for example, a setup-required
    /// siege engine without Expert Crew, an LOS-blocked ranged step, or a
    /// wrong-domain melee step), avoiding `position.speculative_clone()` +
    /// `Action::Move` before `forcing_attacks_to`. Does not test target
    /// visibility because stepping closer can reveal `victim_pos`.
    fn forcing_approach_cannot_followup(
        position: &Game,
        attacker: u32,
        to: Pos,
        victim_pos: Pos,
    ) -> bool {
        let Some(unit) = position.units.get(&attacker) else {
            return true;
        };
        let spec = &position.rules.units[unit.kind];
        let may_ranged = spec.has_ranged_attack()
            && (!spec.sets_up() || position.siege_may_attack_after_moving(unit))
            && !position.strike_blocked(attacker, victim_pos)
            && position.unit_has_line_of_sight_from(attacker, to, victim_pos);
        let may_melee = spec.is_melee_capable()
            && position.wdist(to, victim_pos) == 1
            && !position.strike_blocked(attacker, victim_pos)
            && position.unit_can_melee_target_domain(attacker, victim_pos)
            && position.melee_target_territory_open(unit, victim_pos);
        !may_ranged && !may_melee
    }

    pub(super) fn forcing_reply_line(
        work_pool: Option<&Arc<WorkPool>>,
        position: &Game,
        enemy: usize,
        victim: u32,
        depth: usize,
    ) -> f64 {
        if depth == 0 {
            return 0.0;
        }
        let Some(target) = position.units.get(&victim) else {
            return 0.0;
        };
        let (victim_hp, victim_pos) = (target.hp, target.pos);
        let replies = Self::forcing_attacks_to(position, enemy, victim_pos, None);

        let mut ordered = Vec::new();
        let mut best = 0.0_f64;
        let mut score = |reply, followup, branch: Game, attacker: Option<(u32, i32)>| {
            let loss = branch
                .units
                .get(&victim)
                .map(|unit| (victim_hp - unit.hp).max(0) as f64)
                .unwrap_or(victim_hp as f64 + 35.0);
            let counter_loss = match attacker {
                Some((unit, hp)) => branch
                    .units
                    .get(&unit)
                    .map(|unit| (hp - unit.hp).max(0) as f64)
                    .unwrap_or(hp as f64 + 20.0),
                None => 0.0,
            };
            let immediate = (loss - 0.35 * counter_loss).max(0.0);
            if depth == 1 {
                // The continuation is zero for every candidate. The strongest
                // score always survives the width cut and no action escapes
                // this node, so ties and the order of the rest are immaterial.
                best = best.max(immediate);
            } else {
                ordered.push((immediate, reply, followup, branch));
            }
        };
        let mut direct_attackers = crate::small_list::SmallList::<u32, 16>::new(0);
        for reply in replies {
            let reply_unit = match &reply {
                Action::Attack { unit, .. }
                | Action::Ranged { unit, .. }
                | Action::AirStrike { unit, .. } => Some(*unit),
                _ => None,
            };
            if let Some(uid) = reply_unit {
                if !direct_attackers.contains(&uid) {
                    direct_attackers.push(uid);
                }
            }
            if Self::forcing_reply_cannot_apply(position, enemy, &reply) {
                continue;
            }
            let attacker = reply_unit.map(|id| (id, position.units[&id].hp));
            let mut branch = position.speculative_clone();
            if branch.apply(enemy, &reply).is_err() {
                continue;
            }
            score(reply, None, branch, attacker);
        }

        // A Civ unit can normally move and attack in the same turn. Search
        // only one-step forcing approaches whose resulting position already
        // has a legal attack on the victim. This is the tactical analogue of
        // a check extension: it closes the horizon gap around an exposed
        // capture without admitting every quiet movement into quiescence.
        for (attacker, to) in
            Self::forcing_approaches(position, enemy, victim_pos, &direct_attackers)
        {
            if Self::forcing_approach_cannot_followup(position, attacker, to, victim_pos) {
                continue;
            }
            let unit = Some((attacker, position.units[&attacker].hp));
            let movement = Action::Move { unit: attacker, to };
            let mut moved = position.speculative_clone();
            if moved.apply(enemy, &movement).is_err() {
                continue;
            }
            let mut followups = Self::forcing_attacks_to(&moved, enemy, victim_pos, Some(attacker));
            followups.retain(|followup| !Self::forcing_reply_cannot_apply(&moved, enemy, followup));
            // A hybrid can have more than one followup. Preserve their
            // order, copying the moved board only while another reply needs
            // it. The usual single followup owns this board outright.
            let Some(last) = followups.pop() else {
                continue;
            };
            for followup in followups {
                let mut branch = moved.speculative_clone();
                if branch.apply(enemy, &followup).is_ok() {
                    score(movement.clone(), Some(followup), branch, unit);
                }
            }
            if moved.apply(enemy, &last).is_ok() {
                score(movement, Some(last), moved, unit);
            }
        }

        if depth == 1 {
            return best;
        }

        // Chess-style move ordering keeps the extension bounded: examine all
        // forcing replies at the frontier, but only extend the
        // FORCING_REPLY_WIDTH strongest captures/checks into another
        // focus-fire action. The tie-break Debug text is built lazily,
        // inside `then_with`, so it is only paid for the rare pair of
        // candidates that actually share the same primary score.
        ordered.sort_by_shared(|left, right| {
            right.0.total_cmp(&left.0).then_with(|| {
                Self::forcing_reply_label(&left.1, &left.2)
                    .cmp(&Self::forcing_reply_label(&right.1, &right.2))
            })
        });
        let continuations = ordered
            .into_iter()
            .take(Self::FORCING_REPLY_WIDTH)
            .collect::<Vec<_>>();
        let values = match work_pool {
            Some(pool) if continuations.len() > 1 => {
                let nested_pool = Arc::clone(pool);
                pool.map_owned(continuations, move |(immediate, _, _, branch)| {
                    immediate
                        + Self::forcing_reply_line(
                            Some(&nested_pool),
                            &branch,
                            enemy,
                            victim,
                            depth - 1,
                        )
                })
            }
            _ => continuations
                .into_iter()
                .map(|(immediate, _, _, branch)| {
                    immediate
                        + Self::forcing_reply_line(work_pool, &branch, enemy, victim, depth - 1)
                })
                .collect(),
        };
        values.into_iter().fold(0.0_f64, f64::max)
    }

    pub(super) fn note_illegal_attack(why: &str) {
        if let Ok(mut tally) = Self::illegal_attack_tally().lock() {
            *tally.entry(why.to_string()).or_insert(0) += 1;
        }
    }

    /// Price the enemy's forcing reply on a board an exact attack has already
    /// produced, instead of on a second clone of the same world.
    ///
    /// ⚠ EXACT BY CONSTRUCTION, AND THE ARGUMENT IS SHORT: `Game::apply` is
    /// the ONLY mutation `tactical_attack_result_in` makes — everything else
    /// it touches is a read — so the board it hands back is bit-for-bit the
    /// board `forcing_reply_penalty_owned` used to build by cloning again and
    /// applying the same action. The three arms below reproduce that function's
    /// behaviour case for case, including the refusal reason it reports and the
    /// 135.0 it charges an attacker that did not survive its own attack.
    pub(super) fn forcing_reply_penalty_applied(
        work_pool: Option<Arc<WorkPool>>,
        after: &mut Game,
        applied: AppliedAttack,
        pid: usize,
        uid: u32,
        action: &Action,
    ) -> f64 {
        match applied {
            AppliedAttack::Refused(why) => {
                Self::note_illegal_attack(&why);
                return 1_000.0;
            }
            AppliedAttack::NotScored => {
                // Nothing was applied, because there was no attack to score.
                // This is the one arm that still pays an apply, and it is the
                // arm that used to pay a clone as well.
                if let Err(why) = after.apply(pid, action) {
                    Self::note_illegal_attack(&why);
                    return 1_000.0;
                }
            }
            AppliedAttack::Applied => {}
        }
        if !after.units.contains_key(&uid) {
            return 135.0;
        }
        Self::forcing_reply_penalty_from_position(work_pool.as_ref(), after, pid, &[uid])
    }

    /// Price the strongest forcing reply from an already-resolved friendly
    /// position.  Most callers have one exposed attacker; a coordinated
    /// volley passes both surviving bodies so the opponent is allowed to pick
    /// whichever member of the pair is actually vulnerable.
    pub(super) fn forcing_reply_penalty_from_position(
        work_pool: Option<&Arc<WorkPool>>,
        after: &Game,
        pid: usize,
        victims: &[u32],
    ) -> f64 {
        let mut live_victims = crate::small_list::SmallList::<u32, 4>::new(0);
        let mut victim_positions = crate::small_list::SmallList::<Pos, 4>::new((0, 0));
        for &uid in victims {
            if let Some(unit) = after.units.get(&uid) {
                live_victims.push(uid);
                victim_positions.push(unit.pos);
            }
        }
        if live_victims.is_empty() {
            return 0.0;
        }
        let war_mask = after.war_mask_cached(pid);
        if war_mask == Some(0) {
            return 0.0;
        }
        let mut enemies = crate::small_list::SmallList::<usize, 16>::new(0);
        for player in &after.players {
            if player.id != pid && player.alive {
                let at_war = match war_mask {
                    Some(mask) if player.id < 64 => (mask & (1u64 << player.id)) != 0,
                    _ => after.is_at_war(pid, player.id),
                };
                if at_war {
                    enemies.push(player.id);
                }
            }
        }
        let mut worst_reply = 0.0_f64;

        for &enemy in &enemies {
            let mut near_enemy_units = crate::small_list::SmallList::<u32, 16>::new(0);
            after.units.with_owner_ids(enemy, |ids| {
                for &uid in ids {
                    let Some(unit) = after.units.get(&uid) else {
                        continue;
                    };
                    let spec = &after.rules.units[unit.kind];
                    let reach = after.unit_attack_range(unit.id);
                    let near = if spec.domain.as_deref() == Some("air") {
                        victim_positions
                            .iter()
                            .any(|&vpos| after.wdist(unit.pos, vpos) <= reach)
                    } else {
                        spec.class == "military"
                            && victim_positions
                                .iter()
                                .any(|&vpos| after.wdist(unit.pos, vpos) <= reach + 2)
                    };
                    if near {
                        near_enemy_units.push(uid);
                    }
                }
            });
            let mut near_enemy_cities = crate::small_list::SmallList::<u32, 8>::new(0);
            let any_city_in_range: bool = after.cities.with_ids_for_owner(enemy, |cids| {
                let mut any = false;
                for &cid in cids {
                    let Some(city) = after.cities.get(&cid) else {
                        continue;
                    };
                    let in_range = victim_positions.iter().any(|&vpos| {
                        after.wdist(city.pos, vpos) <= 2
                            || after
                                .defending_districts(city)
                                .any(|district| after.wdist(district.pos, vpos) <= 2)
                    });
                    if !in_range {
                        continue;
                    }
                    any = true;
                    let rested = !city.struck
                        && !city.encampment_struck
                        && city.encampment_extra_strikes_used == 0
                        && city
                            .defending_districts
                            .iter()
                            .all(|district| !district.struck && district.extra_strikes_used == 0);
                    if !rested {
                        near_enemy_cities.push(cid);
                    }
                }
                any
            });
            if near_enemy_units.is_empty() && !any_city_in_range {
                continue;
            }
            let mut reply_position = after.speculative_clone();
            reply_position.current = enemy;
            for &uid in &near_enemy_units {
                reply_position.units.update_in_place(&uid, |unit| {
                    // Only attacks are searched, so a generous movement budget
                    // merely restores next-turn attack availability; it cannot
                    // manufacture a move-and-attack line in this one-ply search.
                    unit.moves_left = 100.0;
                    unit.attacks_left = 1;
                    unit.acted = false;
                    unit.zoc_stopped = false;
                });
            }
            for &cid in &near_enemy_cities {
                let Some(city) = reply_position.cities.get_mut(&cid) else {
                    continue;
                };
                city.struck = false;
                city.encampment_struck = false;
                city.encampment_extra_strikes_used = 0;
                for district in &mut city.defending_districts {
                    district.struck = false;
                    district.extra_strikes_used = 0;
                }
            }
            for &victim in &live_victims {
                worst_reply = worst_reply.max(Self::forcing_reply_line(
                    work_pool,
                    &reply_position,
                    enemy,
                    victim,
                    Self::FORCING_REPLY_DEPTH,
                ));
            }
        }
        worst_reply
    }

    /// Whether an enemy can *possibly* make one of the forcing replies this
    /// search admits on its next turn.  A negative answer is enough to avoid
    /// cloning the whole board for that enemy; a positive answer deliberately
    /// remains only a broad prefilter and the cloned `Game::apply` below is
    /// still the authority on terrain, line of sight, occupancy, and costs.
    ///
    /// The reply position resets the enemy's moves, attacks, and city strikes
    /// before searching it.  This predicate must therefore not use their
    /// current availability.  It mirrors the geometry of `forcing_attacks_to`:
    /// direct air strikes, direct or one-step land attacks, and city or
    /// encampment strikes.  City checks are intentionally looser than the
    /// engine (range only), which preserves every uncertain branch rather than
    /// proving a legal counterattack away from the search.
    #[cfg(test)]
    pub(super) fn enemy_can_force_a_reply_against_any(
        position: &Game,
        enemy: usize,
        victims: &[u32],
    ) -> bool {
        let unit_can_reach_a_victim = position.units.with_owner_ids(enemy, |ids| {
            ids.iter().any(|id| {
                let Some(unit) = position.units.get(id) else {
                    return false;
                };
                let spec = &position.rules.units[unit.kind];
                let reach = position.unit_attack_range(unit.id);
                if spec.domain.as_deref() == Some("air") {
                    return victims.iter().any(|victim| {
                        position
                            .units
                            .get(victim)
                            .is_some_and(|victim| position.wdist(unit.pos, victim.pos) <= reach)
                    });
                }
                spec.class == "military"
                    && victims.iter().any(|victim| {
                        position
                            .units
                            .get(victim)
                            .is_some_and(|victim| position.wdist(unit.pos, victim.pos) <= reach + 2)
                    })
                    && !position.is_embarked(unit)
            })
        });
        if unit_can_reach_a_victim {
            return true;
        }

        position.cities.with_ids_for_owner(enemy, |cids| {
            cids.iter().any(|cid| {
                let Some(city) = position.cities.get(cid) else {
                    return false;
                };
                victims.iter().any(|victim| {
                    let Some(victim) = position.units.get(victim) else {
                        return false;
                    };
                    position.wdist(city.pos, victim.pos) <= 2
                        || position
                            .defending_districts(city)
                            .any(|district| position.wdist(district.pos, victim.pos) <= 2)
                })
            })
        })
    }

    /// Price a forcing reply against an untouched board, cloning and applying
    /// the action here.
    ///
    /// The tactical picker no longer takes this route — it hands over the board
    /// its own attack evaluation already applied — so this is the entry point
    /// for a caller holding nothing but `&Game`. `AppliedAttack::NotScored` is
    /// exactly that statement: nothing has been applied to this board yet.
    ///
    /// Production uses the applied form, while the focused regression tests
    /// retain this `&Game` door to assert the same reply cost directly. Keep
    /// that test contract out of release builds.
    #[cfg(test)]
    pub(super) fn forcing_reply_penalty(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        action: &Action,
    ) -> f64 {
        let mut after = g.speculative_clone();
        Self::forcing_reply_penalty_applied(
            self.work_pool.clone(),
            &mut after,
            AppliedAttack::NotScored,
            pid,
            uid,
            action,
        )
    }
}

#[cfg(test)]
mod tests;
