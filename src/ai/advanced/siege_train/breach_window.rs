//! A two-turn finish for the current campaign. Work back from a legal
//! attack on the next board to a surviving landing on this one. Issue only
//! today's orders. A new wall, relief army, lost sight or retarget cancels
//! the forecast automatically.

use super::*;
use crate::ai::advanced::GrandStrategy;

mod blocked_approach;

/// Limit the expensive movement forecasts to a small number of choices.
const BODIES: usize = 4;
const LANDINGS: usize = 5;

impl AdvancedAi {
    // The centre and the roll limits have to come from the same rules.
    fn breach_mean(g: &Game, attack: f64, defence: f64) -> f64 {
        (g.rules.parameters.blow_mean() * crate::game::blow_scale(attack, defence))
            .clamp(1.0, 100.0)
    }

    pub(in crate::ai::advanced) fn breach_rolls(g: &Game, attack: f64, defence: f64) -> (i32, i32) {
        crate::game::CombatForecast::roll_range(
            Self::breach_mean(g, attack, defence),
            &g.rules.parameters,
        )
    }

    fn breach_taker_available(&self, g: &Game, pid: usize, cid: u32, uid: u32) -> bool {
        let u = &g.units[&uid];
        let target = g.cities[&cid].pos;
        u.hp >= super::super::air_city_assault::AIR_ASSAULT_BREACH_TAKER_HP
            && u.moves_left > 0.0
            && u.attacks_left > 0
            && !u.acted
            && u.linked_to.is_none()
            && g.wdist(u.pos, target) <= STAGING_FAR + 2
            && arm_of(g, uid) == Arm::Melee
            && g.city_at(u.pos).is_none()
            && !self.defend_hold_member_v2(uid)
            && !self.guard_is_bound_to_any_settler(uid)
            && !self.builder_guard_reserved(uid)
            && !self.guard_is_reserved_for_civilian(uid)
            && !g.strike_blocked(uid, target)
            && !g.unit_ids_at(u.pos).iter().any(|id| {
                let other = &g.units[id];
                other.owner == pid && g.rules.units[other.kind].class != "military"
            })
            && self.capture_holdable(g, pid, cid, uid)
    }

    /// A rebuilt wall may cost a siege one more volley. Rehearse the
    /// existing air plan on a private board before the field battle can
    /// spend its taker. A forecast alone never commits a strike.
    pub(in crate::ai::advanced) fn volley_taker(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<u32> {
        if !self.air_surge_enabled() || plan.strategy != GrandStrategy::Conquest {
            return None;
        }
        let cid = plan.target_city?;
        let city = g.cities.get(&cid)?;
        let target = city.pos;
        if city.owner == pid
            || !g.is_at_war(pid, city.owner)
            || !self.air_assault_target_visible(g, pid, target)
            || Self::native_revolt_retaking_would_not_hold(g, pid, cid)
            || Self::should_defer_city_capture(g, pid, cid)
        {
            return None;
        }
        let our_units = g.player_unit_ids(pid);
        if !our_units.iter().any(|&id| {
            let u = &g.units[&id];
            let spec = &g.rules.units[u.kind];
            spec.siege
                && spec.domain.as_deref() == Some("air")
                && u.hp >= 50
                && u.moves_left > 0.0
                && !u.acted
                && !g.strike_blocked(id, target)
                && g.wdist(u.pos, target) <= g.unit_attack_range(id)
        }) || !our_units.iter().any(|&id| {
            let u = &g.units[&id];
            g.wdist(u.pos, target) <= 6 && self.breach_taker_available(g, pid, cid, id)
        }) {
            return None;
        }
        let mut probe = self.clone();
        let mut board = g.speculative_clone();
        let flown = probe.plan_air_city_assault(&mut board, pid, plan);
        if board.cities.get(&cid)?.owner != pid {
            return None;
        }
        board.unit_ids_at(target).iter().copied().find(|&id| {
            flown.contains(&id)
                && g.units.contains_key(&id)
                && self.breach_taker_available(g, pid, cid, id)
        })
    }

    /// Take the objective before a field engagement can spend a unit that
    /// can already finish it. After the battle and air plans have played,
    /// try the weakened city again or stage one free soldier for next turn.
    /// Only that second pass has the current battle planner's claims.
    pub(in crate::ai::advanced) fn close_breach_window(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        claimed: Option<&BTreeSet<u32>>,
    ) -> Option<u32> {
        if plan.strategy != GrandStrategy::Conquest {
            return None;
        }
        let cid = plan.target_city?;
        let city = g.cities.get(&cid)?;
        let target = city.pos;
        if city.owner == pid
            || !g.is_at_war(pid, city.owner)
            || Self::native_revolt_retaking_would_not_hold(g, pid, cid)
            || city.wall_hp > 0
            || city.hp > 100
            || !self.air_assault_target_visible(g, pid, target)
            || Self::should_defer_city_capture(g, pid, cid)
        {
            return None;
        }
        let mut bodies: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|&uid| {
                self.breach_taker_available(g, pid, cid, uid)
                    && claimed.is_none_or(|taken| {
                        !taken.contains(&uid) && !self.battle_planner_claims(uid)
                    })
            })
            .collect();
        if bodies.is_empty() {
            return None;
        }
        bodies.sort_by_key_shared(|&uid| {
            let u = &g.units[&uid];
            let reach = g.wdist(u.pos, target);
            (
                (reach - u.moves_left.ceil() as i32).max(0),
                Reverse((unit_power(g, uid) * 100.0) as i32),
                reach,
                uid,
            )
        });
        // A legal capture on this frame outranks every future option. The
        // attack must both transfer the city and leave the taker alive.
        let ready: Vec<_> = bodies
            .iter()
            .copied()
            .filter(|&uid| {
                let u = &g.units[&uid];
                g.wdist(u.pos, target) == 1
                    || g.approach_arrivals(uid)
                        .iter()
                        .any(|&(p, left)| left > 0.0 && g.wdist(p, target) == 1)
            })
            .take(BODIES)
            .collect();
        if let Some((uid, actions)) = self.ground_breach(g, pid, cid, &ready, claimed) {
            let contingent = self.batch_capture_is_contingent(g, cid, &actions);
            let mut moved = false;
            for action in &actions {
                if g.apply(pid, action).is_err() {
                    return moved.then_some(uid);
                }
                moved = true;
            }
            if g.cities.get(&cid).is_some_and(|c| c.owner == pid) {
                self.note_board_capture(g, pid, cid, contingent);
                self.resolve_city_dispositions(g, pid, plan.strategy);
                think!(self.journal(), Military, Decision,
                    "Unit {uid} attacks the campaign objective";
                    "the approach and low roll suffice to take the city on this board";
                    target);
            }
            return Some(uid);
        }
        if claimed.is_none() && ready.is_empty() && self.air_surge_2 {
            // No open approach can finish now. A defender, not the walls,
            // may be the one thing keeping the next turn out of reach.
            return self.clear_capital_approach(g, pid, plan, cid, &bodies);
        }
        claimed?;
        // The assault can use a wounded taker only for a verified capture.
        // Marching into a reply still requires a fit unit.
        bodies.retain(|uid| g.units[uid].hp >= ASSAULT_MIN_HP);
        if bodies.is_empty() {
            return None;
        }
        let support = self
            .breach_support_fire(g, pid, cid)
            .min(f64::from(city.hp) + ASSAULT_HEAL - 1.0);
        // A taker already beside the city can finish after the guns. Leave
        // it to the ordinary siege and spend no extra body.
        if bodies.iter().any(|&uid| {
            g.wdist(g.units[&uid].pos, target) == 1
                && taker_blow(g, pid, uid, cid) + support >= f64::from(city.hp) + ASSAULT_HEAL
        }) {
            return None;
        }
        let mut replies = self.danger_field(g, pid, true);
        let mut best = None;
        for uid in bodies
            .into_iter()
            .filter(|uid| g.wdist(g.units[uid].pos, target) > 1)
            .take(BODIES)
        {
            let u = &g.units[&uid];
            if taker_blow(g, pid, uid, cid) + support < f64::from(city.hp) {
                continue;
            }
            let mut posts: Vec<_> = g
                .reachable(uid)
                .into_iter()
                .filter_map(|to| {
                    let d = g.wdist(to, target);
                    if d == 0
                        || d >= g.wdist(u.pos, target)
                        || g.city_at(to).is_some()
                        || g.fallout_at(to)
                        || !g.players[pid].explored.contains(&to)
                        || g.map.get(to).is_none_or(|t| g.rules.is_water(t))
                    {
                        return None;
                    }
                    let reply = replies.danger(to, uid).ceil() as i32;
                    (u.hp - reply >= ASSAULT_MIN_HP).then_some((reply, d, to))
                })
                .collect();
            posts.sort_unstable();
            for (reply, d, to) in posts.into_iter().take(LANDINGS) {
                let Some(survives) =
                    Self::finishes_after_landing(g, pid, uid, cid, to, reply, support)
                else {
                    continue;
                };
                let key = (
                    reply,
                    !g.unit_would_see_from(uid, to, target),
                    Reverse(survives),
                    d,
                    uid,
                    to,
                );
                if best.is_none_or(|held| key < held) {
                    best = Some(key);
                }
                break;
            }
        }
        let (reply, _, _, _, uid, to) = best?;
        g.apply(pid, &Action::MoveTo { unit: uid, to }).ok()?;
        think!(self.journal(), Military, Decision,
            "Unit {uid} stages at {to:?} to take the city next turn";
            "the approach leaves a legal blow after {reply} projected damage and {support:.0} supporting fire";
            target);
        Some(uid)
    }

    /// The field battle can spend a unit or close an approach. Give it
    /// up only for a finish that survives the full damage range. The
    /// actual combat draw can differ from the observed player's rehearsal.
    fn ground_breach(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        ready: &[u32],
        claimed: Option<&BTreeSet<u32>>,
    ) -> Option<(u32, Vec<Action>)> {
        if ready.is_empty() {
            return None;
        }
        let finish = |board: &Game, hp: i32| {
            ready.iter().find_map(|&uid| {
                self.capture_from_ring(board, pid, uid, cid, Some(hp))
                    .map(|actions| (uid, actions))
            })
        };
        let target = g.cities[&cid].pos;
        let mut hp = g.cities[&cid].hp.max(1);
        if let Some(win) = finish(g, hp) {
            return Some(win);
        }
        let frame = g.player_vision_frame(pid);
        let viewers = g.visibility_viewers(pid);
        let mut guns: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let u = &g.units[&uid];
                let spec = &g.rules.units[u.kind];
                if !spec.has_ranged_attack()
                    || spec.domain.as_deref() == Some("air")
                    || u.acted
                    || u.hp < ASSAULT_MIN_HP
                    || u.linked_to.is_some()
                    || g.is_embarked(u)
                    || g.city_at(u.pos).is_some()
                    || self.defend_hold_member_v2(uid)
                    || self.guard_is_reserved_for_civilian(uid)
                    || self.builder_guard_reserved(uid)
                    || self.guard_is_bound_to_any_settler(uid)
                    || claimed
                        .is_some_and(|used| used.contains(&uid) || self.battle_planner_claims(uid))
                    || g.strike_blocked(uid, target)
                    || !g.ranged_order_is_legal(pid, uid, target, frame.as_ref(), &viewers)
                {
                    return None;
                }
                let (att, def) = g.ranged_city_strengths(uid, cid)?;
                let low = Self::breach_rolls(g, att, def).0;
                Some((Reverse(low), uid))
            })
            .collect();
        if guns.is_empty() {
            return None;
        }
        guns.sort_unstable();
        let mut after = g.speculative_clone();
        let mut actions = Vec::new();
        for (Reverse(low), uid) in guns.into_iter().take(3) {
            let shot = Action::Ranged { unit: uid, target };
            if after.apply(pid, &shot).is_err() {
                continue;
            }
            actions.push(shot);
            hp = (hp - low).max(1);
            if let Some((taker, blows)) = finish(&after, hp) {
                actions.extend(blows);
                return Some((taker, actions));
            }
            if hp == 1 {
                break;
            }
        }
        None
    }

    /// Only count guns already in position and a wing assigned to this
    /// siege. A gun in transit cannot promise fire through a mountain.
    fn breach_support_fire(&self, g: &Game, pid: usize, cid: u32) -> f64 {
        let at = g.cities[&cid].pos;
        let guns: f64 = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                if !spec.has_ranged_attack()
                    || spec.domain.as_deref() == Some("air")
                    || unit.hp < ASSAULT_MIN_HP
                    || g.is_embarked(unit)
                    || g.wdist(unit.pos, at) > g.unit_attack_range(uid)
                    || g.strike_blocked(uid, at)
                    || !g.unit_has_line_of_sight_from(uid, unit.pos, at)
                {
                    return None;
                }
                let (shot, defence) = g.ranged_city_strengths(uid, cid)?;
                Some(Self::breach_mean(g, shot, defence))
            })
            .sum();
        guns + self.air_breach_walls(g, pid, cid)
    }

    /// Apply both legs to a private board. Reset only the mover for the
    /// second leg. Recompute its strength on the actual attacking tile,
    /// including a river crossing, wounded health and the city's recovery.
    fn finishes_after_landing(
        g: &Game,
        pid: usize,
        uid: u32,
        cid: u32,
        to: Pos,
        reply: i32,
        support: f64,
    ) -> Option<i32> {
        let target = g.cities[&cid].pos;
        let mut after = g.speculative_clone();
        after.apply(pid, &Action::MoveTo { unit: uid, to }).ok()?;
        let fresh = after.unit_max_moves(uid);
        let unit = after.units.get_mut(&uid)?;
        if unit.pos != to {
            return None;
        }
        unit.hp -= reply;
        unit.moved = false;
        unit.acted = false;
        unit.zoc_stopped = false;
        unit.started_turn_in_zoc = false;
        unit.attacks_left = 1;
        unit.moves_left = fresh;
        let (sealed, total) = ring_state(&after, cid);
        let heal = if sealed == total || after.cities[&cid].center_pillaged {
            0.0
        } else {
            ASSAULT_HEAL
        };
        let health = (f64::from(after.cities[&cid].hp) + heal - support).max(1.0);
        if after.wdist(to, target) > 1 {
            let (stand, _) = after
                .approach_arrivals(uid)
                .into_iter()
                .filter(|&(p, left)| {
                    left > 0.0
                        && after.wdist(p, target) == 1
                        && after.map.get(p).is_some_and(|t| !after.rules.is_water(t))
                })
                .max_by(|(a, left), (b, right)| left.total_cmp(right).then_with(|| b.cmp(a)))?;
            after
                .apply(
                    pid,
                    &Action::MoveTo {
                        unit: uid,
                        to: stand,
                    },
                )
                .ok()?;
        }
        if !after.melee_order_is_legal(pid, uid, target) {
            return None;
        }
        let (attack, defence) = after.city_melee_exchange_strengths(uid, cid)?;
        let parameters = &after.rules.parameters;
        let high = parameters.blow_high() / parameters.blow_mean();
        let remaining = after.units[&uid].hp
            - (Self::breach_mean(&after, defence, attack) * high).ceil() as i32;
        (remaining >= ASSAULT_SURVIVOR_HP && Self::breach_mean(&after, attack, defence) >= health)
            .then_some(remaining)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::name;

    const TARGET: Pos = (20, 10);

    pub(super) fn setup(distance: i32) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
        let mut g = Game::new_full(2, 40, 24, 377305, 500, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.road = 0;
        }
        g.found_city_for(0, (10, 10), None);
        let cid = g.found_city_for(1, TARGET, None);
        g.cities.get_mut(&cid).unwrap().hp = 1;
        g.current = 0;
        g.turn = 40;
        g.at_war.insert((0, 1));
        g.players[0].explored.extend(g.map.tiles.keys().copied());
        let uid = g.spawn_test_unit("infantry", 0, (TARGET.0 - distance, TARGET.1));
        fresh(&mut g, uid);
        let plan = super::super::tests::plan_against(&g, cid);
        let mut ai = AdvancedAi::new();
        ai.breach_assault = true;
        ai.breach_assault_closes_in = true;
        ai.observe_air_assault_frame(BTreeSet::from([TARGET]), 4);
        (g, ai, plan, uid, cid)
    }

    pub(super) fn fresh(g: &mut Game, uid: u32) {
        let moves = g.unit_max_moves(uid);
        let u = g.units.get_mut(&uid).unwrap();
        u.moves_left = moves;
        u.attacks_left = 1;
        u.moved = false;
        u.acted = false;
        u.zoc_stopped = false;
        u.started_turn_in_zoc = false;
    }

    #[test]
    fn the_walk_and_finish_cross_two_real_turns_and_a_city_heal() {
        let (mut g, mut ai, plan, uid, cid) = setup(4);
        let free = BTreeSet::new();
        assert!(ai.air_assault_best_capture(&g, 0, cid, &[uid]).is_none());
        assert_eq!(
            ai.close_breach_window(&mut g, 0, &plan, Some(&free)),
            Some(uid)
        );
        assert_eq!(g.cities[&cid].owner, 1);
        assert_eq!(g.cities[&cid].hp, 1);
        assert_eq!(g.wdist(g.units[&uid].pos, TARGET), 2);
        assert_eq!(g.units[&uid].moves_left, 0.0);
        g.turn += 1;
        fresh(&mut g, uid);
        g.cities.get_mut(&cid).unwrap().hp += ASSAULT_HEAL as i32;
        assert_eq!(
            ai.close_breach_window(&mut g, 0, &plan, Some(&free)),
            Some(uid)
        );
        assert_eq!(g.cities[&cid].owner, 0);
        assert!(g.units.contains_key(&uid));
    }

    #[test]
    fn a_fresh_board_must_still_support_the_attack() {
        let (mut g, mut ai, plan, uid, cid) = setup(3);
        let free = BTreeSet::new();
        let start = g.units[&uid].pos;
        assert_eq!(
            ai.close_breach_window(&mut g, 0, &plan, Some(&BTreeSet::from([uid]))),
            None
        );
        ai.settler_guards.insert(99, uid);
        assert_eq!(ai.close_breach_window(&mut g, 0, &plan, Some(&free)), None);
        ai.settler_guards.clear();
        assert_eq!(g.units[&uid].pos, start);
        assert_eq!(
            ai.close_breach_window(&mut g, 0, &plan, Some(&free)),
            Some(uid)
        );
        g.turn += 1;
        fresh(&mut g, uid);
        let post = g.units[&uid].pos;
        ai.observe_air_assault_frame(BTreeSet::new(), 4);
        assert_eq!(ai.close_breach_window(&mut g, 0, &plan, Some(&free)), None);
        ai.observe_air_assault_frame(BTreeSet::from([TARGET]), 4);
        g.cities.get_mut(&cid).unwrap().wall_hp = 100;
        assert_eq!(ai.close_breach_window(&mut g, 0, &plan, Some(&free)), None);
        g.cities.get_mut(&cid).unwrap().wall_hp = 0;
        g.at_war.clear();
        assert_eq!(ai.close_breach_window(&mut g, 0, &plan, Some(&free)), None);
        assert_eq!(g.units[&uid].pos, post);
        assert_eq!(g.cities[&cid].owner, 1);
    }

    #[test]
    fn a_ring_step_that_spends_the_next_turn_cannot_finish() {
        let (mut g, mut ai, plan, uid, _) = setup(4);
        let start = g.units[&uid].pos;
        for p in g.nbrs(TARGET) {
            g.map.tiles.get_mut(&p).unwrap().hills = true;
        }
        assert_eq!(
            ai.close_breach_window(&mut g, 0, &plan, Some(&BTreeSet::new())),
            None
        );
        assert_eq!(g.units[&uid].pos, start);
    }

    #[test]
    fn a_visible_relief_force_can_cancel_the_landing() {
        let (mut g, mut ai, plan, uid, _) = setup(4);
        let start = g.units[&uid].pos;
        g.spawn_test_unit("modern_armor", 1, (18, 9));
        g.spawn_test_unit("modern_armor", 1, (18, 11));
        assert_eq!(
            ai.close_breach_window(&mut g, 0, &plan, Some(&BTreeSet::new())),
            None
        );
        assert_eq!(g.units[&uid].pos, start);
    }

    #[test]
    fn the_first_pass_takes_a_reachable_breach_before_the_battle_plan() {
        let (mut g, mut ai, plan, uid, cid) = setup(2);
        // A claim recorded last turn expires when the field planner starts.
        ai.battle_planner_ordered.insert(uid);
        assert_eq!(ai.close_breach_window(&mut g, 0, &plan, None), Some(uid));
        assert_eq!(g.cities[&cid].owner, 0);
    }

    #[test]
    fn the_first_pass_never_borrows_a_body_just_to_approach() {
        let (mut g, mut ai, plan, uid, cid) = setup(4);
        let start = g.units[&uid].pos;
        assert_eq!(ai.close_breach_window(&mut g, 0, &plan, None), None);
        assert_eq!(g.units[&uid].pos, start);
        assert_eq!(g.cities[&cid].owner, 1);
        ai.battle_planner_ordered.insert(uid);
        assert_eq!(
            ai.close_breach_window(&mut g, 0, &plan, Some(&BTreeSet::new())),
            None
        );
        assert_eq!(g.units[&uid].pos, start);
    }

    #[test]
    fn an_affordable_volley_reserves_only_its_actual_taker() {
        let (mut g, mut ai, plan, uid, cid) = setup(1);
        ai.air_surge_2 = true;
        g.players[0]
            .strategic_resources
            .insert(name!("aluminum"), 40.0);
        let city = g.cities.get_mut(&cid).unwrap();
        city.wall_hp = 35;
        city.hp = 85;
        let wing: Vec<_> = (0..3)
            .map(|_| g.spawn_test_unit("bomber", 0, (10, 10)))
            .collect();
        for &id in &wing {
            fresh(&mut g, id);
        }
        assert_eq!(ai.volley_taker(&g, 0, &plan), Some(uid));
        assert_eq!(g.cities[&cid].owner, 1);
        assert_eq!(g.cities[&cid].wall_hp, 35);
        assert!(wing.iter().all(|id| !g.units[id].acted));
        assert!(ai.planned_air_city_assault().is_none());
        ai.settler_guards.insert(900, uid);
        assert_eq!(ai.volley_taker(&g, 0, &plan), None);
        ai.settler_guards.clear();
        ai.observe_air_assault_frame(BTreeSet::from([TARGET]), 0);
        assert_eq!(ai.volley_taker(&g, 0, &plan), None);
        ai.observe_air_assault_frame(BTreeSet::from([TARGET]), 4);
        let used = ai.plan_air_city_assault(&mut g, 0, &plan);
        assert!(used.contains(&uid));
        assert_eq!(g.cities[&cid].owner, 0);
    }

    #[test]
    fn the_finish_uses_this_games_combat_die() {
        let (mut g, ..) = setup(1);
        let parameters = &mut std::sync::Arc::make_mut(&mut g.rules).parameters;
        parameters.combat_base_damage = 18;
        parameters.combat_max_extra_damage = 5;
        assert_eq!(AdvancedAi::breach_mean(&g, 40.0, 40.0), 20.0);
        assert_eq!(AdvancedAi::breach_rolls(&g, 40.0, 40.0), (18, 22));
    }

    #[test]
    fn the_gun_fires_only_for_a_finish_that_does_not_need_a_lucky_roll() {
        let (mut g, mut ai, plan, uid, cid) = setup(1);
        let gun = g.spawn_test_unit("artillery", 0, (18, 10));
        fresh(&mut g, gun);
        std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(cid, 70.0);
        let (a, b) = g.city_melee_exchange_strengths(uid, cid).unwrap();
        let low = AdvancedAi::breach_rolls(&g, a, b).0;
        assert!(low < 100);
        g.cities.get_mut(&cid).unwrap().hp = low + 1;
        let used = BTreeSet::from([gun]);
        assert!(ai.ground_breach(&g, 0, cid, &[uid], Some(&used)).is_none());
        let (taker, actions) = ai
            .ground_breach(&g, 0, cid, &[uid], None)
            .expect("gun followed by a taker");
        assert_eq!(taker, uid);
        assert!(
            matches!(actions.as_slice(),[Action::Ranged{unit,..},Action::Attack{..}] if *unit==gun)
        );
        assert_eq!(ai.close_breach_window(&mut g, 0, &plan, None), Some(uid));
        assert_eq!(g.cities[&cid].owner, 0);
        assert!(g.units[&gun].acted);
    }
}
