//! An unwalled city can be lost between two individual orders. A Horseman
//! spends the turn chasing a civilian and the next one cannot take the city
//! alone. Give the nearby units a common damage budget before either moves.
//! Reassess from sight every turn. Only today's legal orders are issued.

use super::*;
use std::cmp::Reverse;

// Bound the search on large fronts. The first two limits count people
// and posts, so at most 25 movement previews are needed per city.
const ATTACKERS: usize = 5;
const POSTS: usize = 5;
const OBJECTIVES: usize = 4;
const FIRE_SUPPORT: usize = 3;
const CITY_HEAL: i32 = 20;

struct Approach {
    uid: u32,
    posts: Vec<(bool, Pos)>, // true if the move exhausts the unit
}

struct Assault {
    uid: u32,
    post: Pos,
    strikes: bool,
    damage: i32,
    reply: i32,
    remaining: i32,
    danger: i32,
}

impl Assault {
    /// Allow a second attack only when the unit can survive another exchange.
    /// Wounding reduces its strength. A fresh arrival gets the full estimate.
    fn next_turn(&self) -> i32 {
        if !self.strikes {
            self.damage
        } else if self.remaining - self.danger - self.reply >= 15 {
            self.damage * 4 / 5
        } else {
            0
        }
    }
}

impl AdvancedAi {
    pub(super) fn unwalled_assault(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !g.victory_conditions.domination
            || g.plays_to_the_last_civ()
            || g.turn > g.game_speed.scale_whole(250)
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || self.forced_target_player.is_some()
            || !g.at_war_with_a_major(pid)
            || Self::our_cities_falling(g, pid)
            || g.emergency_objective(pid).is_some()
        {
            return false;
        }

        let mut objectives: Vec<_> = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.players[city.owner].is_major()
                    && !g.shares_the_win(pid, city.owner)
                    && g.is_at_war(pid, city.owner)
                    && self.air_assault_target_visible(g, pid, city.pos)
                    && city.wall_hp == 0
                    && g.city_max_wall_hp(city) == 0
                    && !self.capture_stood_down_holds(g, city.id)
                    && !Self::should_defer_city_capture(g, pid, city.id)
            })
            .map(|c| (!c.is_capital, plan.target_city != Some(c.id), c.hp, c.id))
            .collect();
        if objectives.is_empty() {
            return false;
        }
        objectives.sort_unstable();
        let army: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|&uid| self.free_for_assault(g, pid, uid))
            .collect();

        for (_, _, _, cid) in objectives.into_iter().take(OBJECTIVES) {
            let wins = Self::capture_completes_domination(g, pid, cid);
            if !wins
                && plan.target_city.is_some_and(|other| {
                    other != cid
                        && g.cities.get(&other).is_some_and(|c| {
                            self.air_assault_target_visible(g, pid, c.pos)
                                && c.wall_hp == 0
                                && c.hp <= 70
                        })
                })
            {
                continue;
            }
            let Some(orders) = self.assault_orders(g, pid, cid, &army, wins) else {
                continue;
            };
            let owner = g.cities[&cid].owner;
            let contingent = self.batch_capture_is_contingent(g, cid, &orders);
            let mut moved = false;
            for action in orders {
                if g.cities.get(&cid).is_none_or(|c| c.owner != owner)
                    || !g.is_at_war(pid, owner)
                    || g.apply(pid, &action).is_err()
                {
                    break;
                }
                moved = true;
            }
            if g.cities.get(&cid).is_some_and(|c| c.owner == pid) {
                self.note_board_capture(g, pid, cid, contingent);
                self.resolve_city_dispositions(g, pid, plan.strategy);
            }
            if moved {
                return true;
            }
        }
        false
    }

    fn free_for_assault(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let u = &g.units[&uid];
        let spec = &g.rules.units[u.kind];
        spec.class == "military"
            && spec.domain.as_deref() != Some("air")
            && spec.promotion_class != "recon"
            && !u.acted
            && u.moves_left > 0.0
            && u.attacks_left > 0
            && u.hp >= 40
            && u.linked_to.is_none()
            && !g.is_embarked(u)
            && g.city_at(u.pos).is_none()
            && !self.defend_hold_member_v2(uid)
            && !self.guard_is_reserved_for_civilian(uid)
            && !self.guard_is_bound_to_any_settler(uid)
            && !self.builder_guard_reserved(uid)
            && self.occupation_garrison_target(g, pid, uid).is_none()
            && !g.unit_ids_at(u.pos).iter().any(|other| {
                let v = &g.units[other];
                v.owner == pid && g.rules.units[v.kind].class != "military"
            })
    }

    fn assault_orders(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        army: &[u32],
        wins: bool,
    ) -> Option<Vec<Action>> {
        let city = &g.cities[&cid];
        let target = city.pos;
        let hp = city.hp;
        let need_pair = !wins && hp > 130;
        let nearby: Vec<_> = army
            .iter()
            .copied()
            .filter(|uid| {
                let u = &g.units[uid];
                let dist = g.wdist(u.pos, target);
                dist <= 6
                    && dist <= u.moves_left.ceil() as i32 + 1
                    && g.rules.units[u.kind].is_melee_capable()
                    && !g.strike_blocked(*uid, target)
                    && g.unit_can_melee_target_domain(*uid, target)
            })
            .collect();
        if nearby.is_empty() || need_pair && nearby.len() < 2 {
            return None;
        }

        let mut approaches = Vec::new();
        for uid in nearby {
            if !wins && !self.capture_holdable(g, pid, cid, uid) {
                continue;
            }
            let u = &g.units[&uid];
            let Some((attack, defense)) = g.city_melee_exchange_strengths(uid, cid) else {
                continue;
            };
            if u.hp - Self::breach_rolls(g, defense, attack).1 < 15 {
                continue;
            }
            let mut posts = if g.wdist(u.pos, target) == 1 {
                vec![(false, u.pos)]
            } else {
                g.approach_arrivals(uid)
                    .into_iter()
                    .filter_map(|(to, left)| {
                        (g.wdist(to, target) == 1 && g.city_at(to).is_none())
                            .then_some((left <= 0.0, to))
                    })
                    .collect()
            };
            if posts.is_empty() {
                posts.extend(
                    g.reachable(uid)
                        .into_iter()
                        .filter(|&p| g.wdist(p, target) == 1 && g.city_at(p).is_none())
                        .map(|p| (true, p)),
                );
            }
            if !posts.is_empty() {
                posts.sort_unstable();
                posts.dedup();
                approaches.push(Approach { uid, posts });
            }
        }
        if approaches.is_empty() || approaches.len() == 1 && (need_pair || approaches[0].posts[0].0)
        {
            return None;
        }
        // Place units with the fewest options first. The movement previews
        // share their occupied tiles. Combat is priced from the forecast,
        // without ever playing through a damage roll to choose an order.
        approaches.sort_unstable_by_key_shared(|a| {
            let u = &g.units[&a.uid];
            (
                g.wdist(u.pos, target) != 1,
                a.posts[0].0,
                a.posts.len(),
                Reverse(g.rules.units[u.kind].strength as i32),
                a.uid,
            )
        });
        let mut danger = battle_planner::DangerField::with_reach(g, pid, true);
        let mut preview = g.speculative_clone();
        let mut placed = Vec::new();
        for approach in approaches.into_iter().take(ATTACKERS) {
            if let Some((attack, board)) = approach.choose(&preview, pid, cid, wins, &mut danger) {
                preview = board;
                placed.push(attack);
            }
        }
        if placed.is_empty() {
            return None;
        }
        let mut guns = Vec::new();
        for &uid in army {
            let u = &g.units[&uid];
            if !g.rules.units[u.kind].has_ranged_attack()
                || g.wdist(u.pos, target) > g.unit_attack_range(uid)
                || g.strike_blocked(uid, target)
                || placed.iter().any(|a| a.uid == uid)
                || !g.ranged_order_is_legal(
                    pid,
                    uid,
                    target,
                    g.player_vision_frame(pid).as_ref(),
                    &g.visibility_viewers(pid),
                )
            {
                continue;
            }
            if let Some((a, d)) = g.ranged_city_strengths(uid, cid) {
                let (lo, hi) = Self::breach_rolls(g, a, d);
                guns.push((Reverse(lo), uid, (lo + hi) / 2));
            }
        }
        guns.sort_unstable();
        guns.truncate(FIRE_SUPPORT);

        let volley = guns.iter().map(|g| g.2).sum::<i32>();
        let melee = placed
            .iter()
            .filter(|m| m.strikes)
            .map(|m| m.damage)
            .sum::<i32>();
        let next = placed.iter().map(Assault::next_turn).sum::<i32>();
        let fire = hp > 1 && (melee > 0 || hp < CITY_MAX_HP - CITY_HEAL || volley > CITY_HEAL);
        let today = melee + if fire { volley } else { 0 };
        let now = melee > 0 && today >= hp;
        // A gun cannot capture. A volley held until the soldiers arrive
        // cannot count twice, and a healing city cannot exceed full HP.
        let tomorrow = ((hp - today).max(1) + CITY_HEAL).min(CITY_MAX_HP);
        if !now && (placed.len() < 2 || next == 0 || next + volley < tomorrow) {
            return None;
        }
        let mut orders = Vec::new();
        if fire {
            orders.extend(
                guns.into_iter()
                    .map(|(_, unit, _)| Action::Ranged { unit, target }),
            );
        }
        for m in &placed {
            if g.units[&m.uid].pos != m.post && (m.strikes || !now) {
                orders.push(Action::MoveTo {
                    unit: m.uid,
                    to: m.post,
                });
            }
        }
        placed.sort_unstable_by_key_shared(|m| (m.reply - m.damage, Reverse(m.remaining), m.uid));
        for m in placed.iter().filter(|m| m.strikes) {
            orders.push(Action::Attack {
                unit: m.uid,
                target,
            });
        }
        Some(orders)
    }
}

impl Approach {
    fn choose(
        self,
        g: &Game,
        pid: usize,
        cid: u32,
        wins: bool,
        danger: &mut battle_planner::DangerField,
    ) -> Option<(Assault, Game)> {
        let target = g.cities[&cid].pos;
        let unit = self.uid;
        let mut best = None;
        for (_, post) in self.posts.into_iter().take(POSTS) {
            let mut board = g.speculative_clone();
            if g.units[&unit].pos != post
                && board
                    .apply(pid, &Action::MoveTo { unit, to: post })
                    .is_err()
            {
                continue;
            }
            let Some(u) = board.units.get(&unit) else {
                continue;
            };
            if u.pos != post || board.is_embarked(u) {
                continue;
            }
            let strikes = board.melee_order_is_legal(pid, unit, target);
            let Some((a, d)) = board.city_melee_exchange_strengths(unit, cid) else {
                continue;
            };
            let (lo, hi) = AdvancedAi::breach_rolls(&board, a, d);
            let reply = AdvancedAi::breach_rolls(&board, d, a).1;
            let remaining = u.hp - reply;
            if remaining < 15 {
                continue;
            }
            // The defender can focus fire on the one wounded unit needed
            // for entry. Count its whole exposure at the HP it will have.
            let risk = danger
                .contributions_at_hp(post, unit, if strikes { remaining } else { u.hp })
                .iter()
                .map(|(_, damage)| damage)
                .sum::<f64>()
                .ceil() as i32;
            if remaining - risk < 20 && !(strikes && wins && lo >= g.cities[&cid].hp) {
                continue;
            }
            let key = (!strikes, reply + risk - lo, Reverse(lo), post);
            if best.as_ref().is_none_or(|(k, _, _)| key < *k) {
                best = Some((
                    key,
                    Assault {
                        uid: unit,
                        post,
                        strikes,
                        damage: (lo + hi) / 2,
                        reply,
                        remaining,
                        danger: risk,
                    },
                    board,
                ));
            }
        }
        best.map(|(_, a, b)| (a, b))
    }
}

#[cfg(test)]
mod tests;
