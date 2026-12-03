//! Keep a couple of sorties for the prepared front while the home army recovers.

use super::*;

const OPENING_BOMBER_CAP: usize = 2;
const HOME_APPROACH_RADIUS: i32 = 5;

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
        let Some(cid) = self.declared_air_opening_city(g, pid, plan) else {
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
                    steps as f64 <= AIR_ASSAULT_FOLLOWUP_TURNS * spec.moves.max(1.0)
                })
        });
        if !nearby_taker {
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
        wing.sort_by_key(|uid| (g.wdist(g.units[uid].pos, target), *uid));
        // Rank spent bombers too. A second frame must not claim the other
        // half just because the first half has already flown this turn.
        let cap = (wing.len() / 2).min(OPENING_BOMBER_CAP);
        let mut local_plan = plan.clone();
        local_plan.target_city = Some(cid);
        for uid in wing.into_iter().take(cap) {
            let unit = &g.units[&uid];
            if unit.moves_left <= 0.0
                || unit.attacks_left == 0
                || unit.acted
                || g.strike_blocked(uid, target)
                || self.opening_sortie_needed_elsewhere(g, pid, uid, plan, home, target)
            {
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
        if home.is_some_and(|at| g.wdist(at, target) <= HOME_APPROACH_RADIUS) {
            return true;
        }
        let mut after = g.speculative_clone();
        after.apply(pid, &action).is_ok()
            && defenders.iter().any(|unit| !after.units.contains_key(unit))
    }
}
