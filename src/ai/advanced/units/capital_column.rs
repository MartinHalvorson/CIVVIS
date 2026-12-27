//! Bring the troops that can enter a capital up with the aircraft that can open it.
//!
//! A Bomber can leave the city at one hit point. Even a perfect volley is
//! temporary if every soldier is at another siege. Give the unit pass a common
//! objective while the existing assault still has time to assemble. Leave the
//! empire's research, production, diplomacy and victory plan alone.

use super::*;

#[allow(non_snake_case)]
#[inline(always)]
fn MAX_MARCH() -> u32 { crate::ai::knobs::u(983, 6) }
#[allow(non_snake_case)]
#[inline(always)]
fn ROUTE_TRIES() -> usize { crate::ai::knobs::z(1403, 8) }
#[allow(non_snake_case)]
#[inline(always)]
fn COLUMN_SIZE() -> usize { crate::ai::knobs::z(338, 3) }
#[allow(non_snake_case)]
#[inline(always)]
fn WING_SIZE() -> usize { crate::ai::knobs::z(1876, 4) }

pub(super) struct CapitalColumn {
    pub(super) orders: StrategicPlan,
    city: u32,
    takers: Vec<u32>,
    wing: Vec<u32>,
}

impl AdvancedAi {
    /// The field battle and the existing capture solver still have first
    /// call. This selects a destination, without reserving any unit.
    pub(super) fn capital_column(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<CapitalColumn> {
        if !self.air_surge_2
            || !g.victory_conditions.domination
            || g.plays_to_the_last_civ()
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || self.forced_target_player.is_some()
            || !g.at_war_with_a_major(pid)
        {
            return None;
        }
        let wing: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let u = &g.units[uid];
                u.hp >= 50 && Self::air_surge_is_bomber(g, u.kind)
            })
            .collect();
        if wing.len() < 2
            || g.emergency_objective(pid).is_some()
            || Self::our_cities_falling(g, pid)
        {
            return None;
        }
        let conquest = self.active_victory_target(g) == Some(VictoryTarget::Domination);
        let front = plan.target_city.and_then(|cid| g.cities.get(&cid));
        let army = self.campaign_field_army(g, pid);
        let mut best = None;
        for city in g.cities.values().filter(|c| {
            c.is_capital
                && c.owner == c.original_owner
                && c.owner != pid
                && g.players[c.owner].is_major()
                && !g.shares_the_win(pid, c.owner)
                && g.is_at_war(pid, c.owner)
                && g.players[pid].explored.contains(&c.pos)
        }) {
            if self.capture_stood_down_holds(g, city.id) {
                continue;
            }
            // After a change of victory plan the army may still have the
            // winning capital in reach. Only that capture can interrupt
            // another lane, urgent denial or a city about to fall.
            let wins = Self::capture_completes_domination(g, pid, city.id);
            if !wins
                && (!conquest
                    || Self::should_defer_city_capture(g, pid, city.id)
                    || front.is_some_and(|target| {
                        target.id != city.id
                            && (target.is_capital || (target.hp <= 80 && target.wall_hp <= 0))
                    })
                    || plan.target_player.is_some_and(|other| {
                        other != city.owner && self.urgent_victory_threat(g, other)
                    }))
            {
                continue;
            }
            let covered = wing
                .iter()
                .any(|&uid| g.wdist(g.units[&uid].pos, city.pos) <= g.unit_attack_range(uid));
            if !covered
                && (!Self::air_surge_in_range(g, pid, city.pos)
                    || !wing
                        .iter()
                        .any(|&uid| Self::column_base(g, pid, uid, city.pos).is_some()))
            {
                continue;
            }
            let Some((eta, takers)) = self.column_march(g, pid, &army, city.id) else {
                continue;
            };
            let key = (
                !wins,
                eta + u32::from(!covered),
                city.hp + city.wall_hp,
                city.id,
            );
            if best.as_ref().is_none_or(|(old, _)| key < *old) {
                best = Some((key, takers));
            }
        }
        let ((_, _, _, city), takers) = best?;
        let objective = &g.cities[&city];
        let orders = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(objective.owner),
            target_city: Some(city),
            ..plan.clone()
        };
        if plan.target_city != Some(city) || plan.strategy != GrandStrategy::Conquest {
            think!(self.journal(), Military, Strategy, "Bringing the column to {}", objective.name;
                   "A ground force can reach the capital and survive the counterattack. The wing has {} bombers", wing.len();
                   objective.pos);
        }
        Some(CapitalColumn {
            orders,
            city,
            takers,
            wing,
        })
    }

    /// Rank by a lower bound in full moves before paying for routes.
    /// A path around a mountain range can disqualify a nearby unit.
    fn column_march(
        &self,
        g: &Game,
        pid: usize,
        army: &[u32],
        cid: u32,
    ) -> Option<(u32, Vec<u32>)> {
        let target = g.cities[&cid].pos;
        let mut candidates = Vec::new();
        for &uid in army {
            let u = &g.units[&uid];
            let spec = &g.rules.units[u.kind];
            let gap = g.wdist(u.pos, target);
            let estimate = ((gap - 1).max(0) as f64 / spec.moves.max(1.0)).ceil() as u32;
            if gap > 18
                || estimate > MAX_MARCH()
                || u.hp < 60
                || !spec.is_melee_capable()
                || spec.promotion_class == "recon"
                || u.linked_to.is_some()
                || g.city_at(u.pos).is_some_and(|id| {
                    let c = &g.cities[&id];
                    c.owner == pid && (c.is_capital || c.occupied_from.is_some())
                })
                || self.defend_hold_member_v2(uid)
                || self.guard_is_reserved_for_civilian(uid)
                || self.guard_is_bound_to_any_settler(uid)
                || self.builder_guard_reserved(uid)
                || self.occupation_garrison_target(g, pid, uid).is_some()
            {
                continue;
            }
            // A Warrior can reach the last approach first and then sit
            // there unable to enter even at one city HP. Screen on the
            // high reply now. The capture solver prices the actual ring
            // tile and the live defenders again when the unit arrives.
            let Some((attack, defence)) = g.city_melee_exchange_strengths(uid, cid) else {
                continue;
            };
            if u.hp - Self::breach_rolls(g, defence, attack).1 < self.air_assault_retained_hp() {
                continue;
            }
            candidates.push((estimate, gap, -(spec.strength as i32), uid));
        }
        candidates.sort_unstable();
        let mut routed = Vec::new();
        for (_, gap, strength, uid) in candidates.into_iter().take(ROUTE_TRIES()) {
            let Some(steps) = g.route_distance(uid, target, 1) else {
                continue;
            };
            let moves = g.rules.units[g.units[&uid].kind].moves.max(1.0);
            let turns = (steps as f64 / moves).ceil() as u32;
            if turns <= MAX_MARCH() {
                routed.push((turns, gap, strength, uid));
            }
        }
        routed.sort_unstable();
        let eta = routed.first()?.0;
        Some((
            eta,
            routed
                .into_iter()
                .take(COLUMN_SIZE())
                .map(|(_, _, _, uid)| uid)
                .collect(),
        ))
    }

    /// Keep out of the city's own fire. Reprice after each arrival so two
    /// aircraft never both count the last free slot in a city center.
    fn column_base(g: &Game, pid: usize, uid: u32, target: Pos) -> Option<Pos> {
        let u = g.units.get(&uid)?;
        let range = g.unit_attack_range(uid);
        g.legal_doctrine_actions(pid, uid)
            .into_iter()
            .filter_map(|order| {
                let Action::AirRebase { to, .. } = order else {
                    return None;
                };
                let gap = g.wdist(to, target);
                ((3..=range).contains(&gap) && Self::base_survives_first_sortie(g, pid, to))
                    .then_some((gap, g.wdist(u.pos, to), to))
            })
            .min()
            .map(|(_, _, to)| to)
    }

    pub(super) fn advance_column(
        &self,
        g: &mut Game,
        pid: usize,
        column: &CapitalColumn,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut advanced = BTreeSet::new();
        let Some(city) = g.cities.get(&column.city) else {
            return advanced;
        };
        if Some(city.owner) != column.orders.target_player || !g.is_at_war(pid, city.owner) {
            return advanced;
        }
        let target = city.pos;
        for &uid in &column.takers {
            let Some(u) = g.units.get(&uid) else { continue };
            if claimed.contains(&uid)
                || u.moves_left <= 0.0
                || u.acted
                || u.hp < 60
                || g.wdist(u.pos, target) <= 2
                || self.defend_hold_member_v2(uid)
                || self.occupation_garrison_target(g, pid, uid).is_some()
            {
                continue;
            }
            // The assault's ordinary safety test prices the next enemy
            // turn. A move must pass on the current board as well.
            let mut preview = g.speculative_clone();
            if let Some(order) = self.air_assault_advance(&mut preview, pid, uid, target, false) {
                if g.apply(pid, &order).is_ok() {
                    advanced.insert(uid);
                }
            }
        }
        advanced
    }

    pub(super) fn rebase_column(
        &self,
        g: &mut Game,
        pid: usize,
        column: &CapitalColumn,
        claimed: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut moved = BTreeSet::new();
        let Some(city) = g.cities.get(&column.city) else {
            return moved;
        };
        if Some(city.owner) != column.orders.target_player || !g.is_at_war(pid, city.owner) {
            return moved;
        }
        let target = city.pos;
        let covers = |g: &Game, uid: u32| {
            g.units
                .get(&uid)
                .is_some_and(|u| g.wdist(u.pos, target) <= g.unit_attack_range(uid))
        };
        let mut ready = column.wing.iter().filter(|&&uid| covers(g, uid)).count();
        for &uid in &column.wing {
            if ready >= WING_SIZE() {
                break;
            }
            let Some(u) = g.units.get(&uid) else { continue };
            if claimed.contains(&uid) || u.moves_left <= 0.0 || u.acted || covers(g, uid) {
                continue;
            }
            let Some(to) = Self::column_base(g, pid, uid, target) else {
                continue;
            };
            if g.apply(pid, &Action::AirRebase { unit: uid, to }).is_ok() {
                ready += 1;
                moved.insert(uid);
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests;
