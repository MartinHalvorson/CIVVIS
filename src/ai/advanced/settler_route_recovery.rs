//! A refused approach is evidence about a route, not every city beyond it.
use super::{civilian_safety::BarbarianReach, AdvancedAi, Game, Pos, SETTLER_STEP_RISK_LIMIT};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum RaiderLeg {
    Ordinary,
    Around { step: Pos, safe_here: bool },
    Stop,
}

impl AdvancedAi {
    /// Keep the ranked city and route around the refused tile. The returned
    /// waypoint still goes through the ordinary civilian and escort safety
    /// checks before movement. A missing route can defer this site only until
    /// the host-refusal cooldown ends.
    pub(super) fn settler_refusal_waypoint(&self, g: &Game, uid: u32, target: Pos) -> Option<Pos> {
        if !self.live_move_refusal_break || !self.base.move_refusal_blocked(g, uid) {
            return Some(target);
        }
        if g.units.get(&uid).is_some_and(|unit| unit.pos == target) {
            return Some(target);
        }
        let (blocked, _) = self.base.move_refusal_blocks[&uid];
        g.route_step_avoiding(uid, target, blocked)
    }

    /// The host can refuse a combat raider's BaseMoves radius even if a
    /// guard follows. A guard is still useful for survival. Apply the veto
    /// only to the route, leaving retreats and escort strength alone.
    /// See CivvisBoard.holdVisibleBarbarianCombatCaptureLegs.
    pub(super) fn settler_raider_detour(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        next: Pos,
        target: Pos,
        reach: &BarbarianReach,
    ) -> RaiderLeg {
        if g.host_observed.is_empty()
            || !self.settler_routing_recovery_on()
            || next == target
            || self.settler_targets.get(&uid) != Some(&target)
            || Self::at_war_with_a_major(g, pid)
        {
            return RaiderLeg::Ordinary;
        }
        let settler = &g.units[&uid];
        let here = settler.pos;
        let dry = |pos| {
            g.map
                .get(pos)
                .is_some_and(|tile| !g.rules.is_water(tile) && !g.rules.is_unknown(tile))
        };
        let sheltered = |pos| {
            g.city_at(pos)
                .is_some_and(|cid| g.cities[&cid].owner == pid)
        };
        if settler.kind != "settler"
            || settler.linked_to.is_some()
            || !dry(here)
            || !dry(next)
            || !dry(target)
            || sheltered(next)
        {
            return RaiderLeg::Ordinary;
        }
        let visible = self.battlefront_visibility(g, pid);
        // The bridge exempts UNIT_SCOUT by name. A Skirmisher or Ranger
        // still gets its three-tile combat radius. Only use seen units.
        let raiders: Vec<_> = g
            .units
            .values()
            .filter_map(|unit| {
                if !g.players[unit.owner].is_barbarian
                    || unit.kind == "scout"
                    || !g.sees(&visible, unit.pos)
                    || !g.unit_visible_to(unit.id, pid)
                {
                    return None;
                }
                let spec = &g.rules.units[unit.kind];
                (spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air")))
                    .then_some((unit.pos, spec.moves.ceil() as i32))
            })
            .collect();
        let held = |pos| {
            raiders
                .iter()
                .any(|&(enemy, moves)| g.wdist(enemy, pos) <= moves)
        };
        if !held(next) {
            return RaiderLeg::Ordinary;
        }
        let stacked = self
            .settler_guard_ids(uid)
            .into_iter()
            .flatten()
            .any(|guard| g.units.get(&guard).is_some_and(|unit| unit.pos == here));
        let exposed = (held(here) || reach.covers(g, here)) && !sheltered(here);
        if exposed && !stacked {
            // Do not take over an unguarded civilian's emergency retreat.
            return RaiderLeg::Ordinary;
        }
        // On a second frame a refused detour can point back into the
        // same danger. Respect both constraints for the whole route.
        let refused = self
            .base
            .move_refusal_blocked(g, uid)
            .then(|| self.base.move_refusal_blocks[&uid].0);
        // A sidestep into a cul-de-sac just sends the pair back next turn.
        let step = g.route_step_avoiding_when(uid, target, |pos| {
            Some(pos) == refused
                || !dry(pos)
                || held(pos)
                || reach.covers(g, pos)
                || self.scarred_ground(g, pid, pos)
                || g.barb_camps.contains_key(&pos)
        });
        if let Some(step) = step {
            if g.wdist(step, target) <= g.wdist(here, target)
                && g.can_move(uid, step)
                && crate::ai::BasicAi::movement_hazard_damage(g, pid, step) == 0.0
                && (!stacked || self.guard_can_follow(g, pid, uid, here, step))
                && self.settlement_tile_risk_with_support(g, pid, Some(uid), step, &visible, false)
                    <= SETTLER_STEP_RISK_LIMIT
            {
                return RaiderLeg::Around {
                    step,
                    safe_here: !exposed,
                };
            }
        }
        // Consecutive steps can become one MOVE_TO. Keep a safe step
        // already taken. If the host refused the way around, do not send
        // the pair straight back into the same veto on the next frame.
        if !exposed && (settler.moved || (stacked && refused.is_some())) {
            RaiderLeg::Stop
        } else {
            RaiderLeg::Ordinary
        }
    }
}

#[cfg(test)]
mod raider_detour_tests;
#[cfg(test)]
mod tests;
