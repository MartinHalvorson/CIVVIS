//! Fighter deployment from an observed operation menu or the simulated base.

use super::*;

impl Game {
    fn observed_patrol_plots(&self, unit: &Unit) -> Option<&[Pos]> {
        // The mirror always maps the observed seat to player zero.
        if unit.owner != 0 {
            return None;
        }
        let menu = self
            .host_unit_facts
            .get(&unit.id)?
            .fighter_deployment
            .as_deref()?;
        (menu.turn == self.turn && menu.origin == unit.pos && menu.kind == unit.kind)
            .then_some(&menu.plots)
    }

    /// The menu predates our own orders. Do not send a second fighter to a
    /// station already taken by the first during this planning pass.
    fn free_patrol_plot(&self, pid: usize, pos: Pos, claimed: &[(usize, Pos)]) -> bool {
        !claimed.contains(&(pid, pos)) && self.can_air_patrol_at(pid, pos)
    }

    pub(in crate::game) fn add_air_patrols(&self, unit: &Unit, actions: &mut Vec<Action>) {
        let mut add = |to| actions.push(Action::AirPatrol { unit: unit.id, to });
        if let Some(plots) = self.observed_patrol_plots(unit) {
            let claimed = self.air_patrols();
            for &to in plots {
                if self.free_patrol_plot(unit.owner, to, &claimed) {
                    add(to);
                }
            }
        } else {
            for to in self.wdisk(unit.pos, self.rules.units[unit.kind].moves.floor() as i32) {
                if self.can_air_patrol_at(unit.owner, to) {
                    add(to);
                }
            }
        }
    }

    pub(in crate::game) fn can_deploy_fighter(&self, unit: &Unit, to: Pos) -> bool {
        if let Some(plots) = self.observed_patrol_plots(unit) {
            plots.binary_search(&to).is_ok()
                && self.free_patrol_plot(unit.owner, to, &self.air_patrols())
        } else {
            self.wdist(unit.pos, to) <= self.rules.units[unit.kind].moves.floor() as i32
                && self.can_air_patrol_at(unit.owner, to)
        }
    }
}
