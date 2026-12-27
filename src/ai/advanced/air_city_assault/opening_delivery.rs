//! Keep a couple of sorties for the prepared front while the home army recovers.

use super::*;

#[allow(non_snake_case)]
#[inline(always)]
fn OPENING_BOMBER_CAP() -> usize { crate::ai::knobs::z(1127, 2) }
#[allow(non_snake_case)]
#[inline(always)]
fn HOME_APPROACH_RADIUS() -> i32 { crate::ai::knobs::i(837, 5) }

impl AdvancedAi {
    /// The Ottomans declared on Whakarewarewa with four Bombers and an
    /// assembled land force. All four aircraft spent their sorties before
    /// sight updated, then Recovery pointed the army at the distant capital.
    /// We do not redirect any land unit, invent sight, or borrow a sortie
    /// already spent on a strong option. A limited local wing gets the first
    /// useful strike on the standing walls, or waits on an early native frame.
    pub(super) fn deliver_air_surge_opening(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> BTreeSet<u32> {
        let mut reserved = BTreeSet::new();
        let trace = self.air_surge_plan.as_ref().is_some_and(|surge| {
            surge
                .declared_turn
                .is_some_and(|turn| g.turn.saturating_sub(turn) < 3)
        });
        let Some(cid) = self.declared_air_opening_city(g, pid, plan) else {
            if trace {
                let surge = self.air_surge_plan.as_ref().unwrap();
                crate::think!(self.journal(), Military, Detail, "Declared wing cannot use its opening";
                    "phase {:?}, strategy {:?}, war {}, denial elsewhere {}; objective host owner {:?}",
                    surge.phase, plan.strategy, g.is_at_war(pid, surge.target_player),
                    self.air_surge_status.denial_elsewhere,
                    g.city_at(surge.objective_pos).map(|city| g.cities[&city].owner));
            }
            return reserved;
        };
        let city = &g.cities[&cid];
        let target = city.pos;
        if city.wall_hp <= 0 || Self::native_revolt_retaking_would_not_hold(g, pid, cid) {
            return reserved;
        }
        let visible = self.air_assault_target_visible(g, pid, target);
        if !visible
            && self
                .air_assault_observation
                .as_ref()
                .is_none_or(|(_, frames_left)| *frames_left == 0)
        {
            return reserved;
        }
        let own = g.player_unit_ids(pid);
        let home = plan
            .threatened_city
            .and_then(|city| g.cities.get(&city))
            .map(|c| c.pos);
        let nearby_taker = own.iter().any(|uid| {
            let unit = &g.units[uid];
            let spec = &g.rules.units[unit.kind];
            unit.hp >= 50
                && spec.class == "military"
                && spec.is_melee_capable()
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && !g.is_embarked(unit)
                && unit.linked_to.is_none()
                && g.wdist(unit.pos, target) <= 5
                && home.is_none_or(|home| g.wdist(unit.pos, home) > 3)
                && g.route_distance(*uid, target, 2).is_some_and(|steps| {
                    steps as f64 <= AIR_ASSAULT_FOLLOWUP_TURNS() * spec.moves.max(1.0)
                })
        });
        if !nearby_taker {
            crate::think!(self.journal(), Military, Detail,
                "The declared wing cannot yet hand off to the siege";
                "no healthy land finisher beyond home defense has a short route to the city ring";
                target);
            return reserved;
        }
        let mut wing: Vec<_> = own
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.domain.as_deref() == Some("air")
                    && spec.siege
                    && unit.hp >= 50
                    && g.wdist(unit.pos, target) <= g.unit_attack_range(*uid)
            })
            .collect();
        wing.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, target), *uid));
        // Rank spent bombers too. A second frame must not claim the other
        // half just because the first half has already flown this turn.
        let cap = (wing.len() / 2).min(OPENING_BOMBER_CAP());
        let mut local_plan = plan.clone();
        local_plan.target_city = Some(cid);
        let mut denied = Vec::new();
        for uid in wing.iter().copied().take(cap) {
            let unit = &g.units[&uid];
            let blocked = if unit.moves_left <= 0.0 || unit.attacks_left == 0 || unit.acted {
                Some("spent")
            // The native mirror files *every fogged air target* as blocked.
            // That is authoritative for firing now, not for retaining a
            // ready bomber until the next sight update. Recheck the exact
            // pair once it is visible; an actual refusal still bars the shot.
            } else if visible && g.strike_blocked(uid, target) {
                Some("blocked strike")
            } else if self.opening_sortie_needed_elsewhere(g, pid, uid, plan, home, target) {
                Some("home defense or public field kill")
            } else {
                None
            };
            if let Some(reason) = blocked {
                denied.push((uid, reason));
                continue;
            }
            if !visible {
                reserved.insert(uid);
                continue;
            }
            if g.cities[&cid].wall_hp > 0
                && self.air_strike_value(g, pid, uid, target, &local_plan) > 0.0
                && g.apply(pid, &Action::AirStrike { unit: uid, target })
                    .is_ok()
            {
                reserved.insert(uid);
            }
        }
        if !reserved.is_empty() {
            let city = &g.cities[&cid];
            crate::think!(self.journal(), Military, Decision,
                "The declared air wing {} {}", if visible { "strikes" } else { "waits for sight of" }, city.name;
                "{} local sorties, and the rest of the wing stays available for the field",
                reserved.len(); target);
        } else {
            crate::think!(self.journal(), Military, Detail,
                "No opening sortie assigned at {}", g.cities[&cid].name;
                "sight {visible}; {} bombers in reach, {cap} candidates; unavailable: {denied:?}", wing.len();
                target);
        }
        reserved
    }

    /// Keep an ordinary sortie that covers the threatened city's approach
    /// or actually finishes a field unit. Pillage is not a defensive kill.
    fn opening_sortie_needed_elsewhere(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        home: Option<Pos>,
        objective: Pos,
    ) -> bool {
        let Some(action) = self.advanced_air_action(g, pid, uid, plan) else {
            return false;
        };
        let target = match &action {
            Action::AirStrike { target, .. } | Action::PriorityTarget { target, .. } => *target,
            _ => return false,
        };
        if target == objective {
            return false;
        }
        let defenders: Vec<_> = g
            .unit_ids_at(target)
            .iter()
            .filter(|other| {
                let unit = &g.units[other];
                g.is_at_war(pid, unit.owner) && g.rules.units[unit.kind].class == "military"
            })
            .copied()
            .collect();
        if defenders.is_empty() {
            return false;
        }
        if home.is_some_and(|at| g.wdist(at, target) <= HOME_APPROACH_RADIUS()) {
            return true;
        }
        let mut after = g.speculative_clone();
        after.apply(pid, &action).is_ok()
            && defenders.iter().any(|unit| !after.units.contains_key(unit))
    }
}
