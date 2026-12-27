//! `settlers-keep-escort-near-hostiles-and-camps` (opt-in): prevents
//! `escort-cap-holds` from releasing an unstacked Settler to march ahead alone
//! when its assigned guard is actively closing (2–3 tiles behind) AND an
//! explored Barbarian Camp or unfriendly/at-war major's border or unit lies
//! within 5 hexes.
//!
//! 300-map autopsy found 222 Settlers captured (0.74/game: 122 barbarian + 100
//! rival). Bounded to at most 2 turns of waiting so a Settler never stalls
//! indefinitely while still letting its nearby guard stack before crossing
//! dangerous ground.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `settlers-keep-escort-near-hostiles-and-camps:`.

use super::*;

/// Maximum distance from a Settler to its catching-up guard to hold for stacking.
const ESCORT_CATCHUP_MAX_DIST: i32 = 3;
/// Maximum turns this rule will hold a Settler before letting normal logic proceed.
const ESCORT_HOLD_MAX_TURNS: u32 = 2;
/// Threat radius (hexes) for explored Barbarian Camps or hostile/unfriendly rivals.
const ESCORT_DANGER_RADIUS: i32 = 5;

impl AdvancedAi {
    /// Whether an unstacked Settler at `current` should hold for its nearby
    /// guard at `guard_pos` rather than letting `escort-cap-holds` release it
    /// into nearby camp or hostile-rival territory. Always `false` when off or
    /// frozen.
    pub(super) fn settler_holds_for_nearby_guard(
        &self,
        g: &Game,
        pid: usize,
        current: Pos,
        guard_pos: Pos,
        waited: u32,
    ) -> bool {
        if !self.settlers_keep_escort_near_hostiles_and_camps
            || !self.plays_planning_rules()
            || waited >= ESCORT_HOLD_MAX_TURNS
        {
            return false;
        }
        let guard_dist = g.wdist(current, guard_pos);
        if !(2..=ESCORT_CATCHUP_MAX_DIST).contains(&guard_dist) {
            return false;
        }
        let near_camp = g.barb_camps.keys().any(|camp| {
            g.players[pid].explored.contains(camp)
                && g.wdist(current, *camp) <= ESCORT_DANGER_RADIUS
        });
        if near_camp {
            return true;
        }
        let near_unfriendly_city = g.cities.values().any(|city| {
            city.owner != pid
                && g.players.get(city.owner).is_some_and(|p| p.is_major())
                && g.has_met(pid, city.owner)
                && (g.is_at_war(pid, city.owner)
                    || !self.deterrence_spares_a_friend(g, pid, city.owner))
                && g.players[pid].explored.contains(&city.pos)
                && g.wdist(current, city.pos) <= ESCORT_DANGER_RADIUS
        });
        if near_unfriendly_city {
            return true;
        }
        let visible = self.battlefront_visibility(g, pid);
        g.units.values().any(|u| {
            u.owner != pid
                && g.sees(&visible, u.pos)
                && g.rules
                    .units
                    .get(u.kind)
                    .is_some_and(|spec| spec.class == "military")
                && (g.players.get(u.owner).is_some_and(|p| p.is_barbarian)
                    || g.is_at_war(pid, u.owner)
                    || (g.players.get(u.owner).is_some_and(|p| p.is_major())
                        && g.has_met(pid, u.owner)
                        && !self.deterrence_spares_a_friend(g, pid, u.owner)))
                && g.wdist(current, u.pos) <= ESCORT_DANGER_RADIUS
        })
    }
}

#[cfg(test)]
mod tests;
