//! Preserve a threatened city's defensive assignment across ranged firing
//! positions and the later formation/movement passes. Native Indonesia
//! 214426Z lost its capital at31; at29 its defending archer walked from three
//! to four tiles away to shoot a scout five tiles from the city.
//!
//! Two captured-input attempts changing only later passes left all emitted
//! orders unchanged. The joint combat planner must enforce the assignment
//! before it moves the shooter; later passes must not restore that excursion.
//!
//! Independent opt-in, off by default. Healthy ranged members may fire within
//! the existing two-tile wall-defender radius, or no farther from the city
//! than their current stand while arriving. Current-stand shots remain legal.
//! Formation combat slots stay within two and use contacts threatening the
//! assigned city. Wounded recovery, melee blows, relief, offensive assignments
//! and arena play retain their ordinary behavior.
//!
//! The exact native duel robot screen uses this same anchor before damage,
//! even when the general opt-in is off. In Ambiorix–Menelik t176 the board
//! assigned 11 units to Aduatuca, but its formation aimed ten tiles away at
//! Bagacum. Merely ranking the capital first did not keep the force there.
use super::objective_board::ObjectiveKey;
use super::{AdvancedAi, ForceDomain, ForceGroup, ForcePosture};
use crate::game::Game;
use crate::Pos;

impl AdvancedAi {
    pub(super) fn defensive_formation_anchor(
        &self,
        g: &Game,
        pid: usize,
        group: &ForceGroup,
    ) -> Option<Pos> {
        let robot_screen = self.native_robot_screening_city(g, pid);
        if !(self.defenders_keep_the_city_in_reach || robot_screen.is_some())
            || !self.objective_board
            || g.is_arena()
            || group.domain != ForceDomain::Land
        {
            return None;
        }
        let task = self
            .objective_board_state
            .forces
            .iter()
            .find(|task| task.id == group.id)?;
        let ObjectiveKey::Defend(cid) = task.objective_key else {
            return None;
        };
        let city = g.cities.get(&cid)?;
        (city.owner == pid
            && (robot_screen == Some(cid)
                || (self.defenders_keep_the_city_in_reach
                    && self.city_under_fire_for_the_hold(g, pid, cid))))
        .then_some(city.pos)
    }

    /// The ordinary mover also needs the target when the formation found no
    /// usable slot. Give it the same verified capital assignment; leave the
    /// actual move, retreat and risk decision to its existing rules.
    pub(super) fn native_robot_screen_march_target(
        &self,
        g: &Game,
        pid: usize,
        group: &ForceGroup,
        uid: u32,
    ) -> Option<Pos> {
        let home = g
            .cities
            .get(&self.native_robot_screening_city(g, pid)?)?
            .pos;
        let unit = g.units.get(&uid)?;
        (matches!(group.posture, ForcePosture::Advance | ForcePosture::Engage)
            && unit.owner == pid
            && unit.hp >= super::battle_planner::HEAL_SLOT_HP
            && !g.is_embarked(unit)
            && !self.battle_planner_recovering.contains(&uid)
            && group.units.contains(&uid)
            && self.defensive_formation_anchor(g, pid, group) == Some(home))
        .then_some(home)
    }

    /// Bound optional ranged firing stands, without limiting wounded retreat
    /// or replacing an absent/non-defensive assignment.
    pub(super) fn defensive_firing_radius(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<(Pos, i32)> {
        if !self.defenders_keep_the_city_in_reach
            && self.native_robot_screening_city(g, pid).is_none()
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid
            || unit.hp < super::battle_planner::ROTATE_HP
            || !g.rules.units[unit.kind].has_ranged_attack()
        {
            return None;
        }
        let group = self
            .force_groups
            .iter()
            .find(|group| group.units.contains(&uid))?;
        let anchor = self.defensive_formation_anchor(g, pid, group)?;
        Some((
            anchor,
            g.wdist(unit.pos, anchor)
                .max(super::defenders_hold_the_walls::WALL_DEFENDER_REACH),
        ))
    }
}

#[cfg(test)]
mod tests;
