//! `reserve-garrisons-the-short-cities`: while Retainers is slotted and no
//! city of ours is threatened, a soldier of the land reserve takes the
//! Retainers garrison walk before the reserve's hold order.
//!
//! ## Why (live Deity, 2026-12-05 to 12-12)
//!
//! Retainers gives +1 Amenity only to a city holding a soldier, and most of
//! our short cities stand exactly one Amenity short, so one soldier inside
//! turns a Displeased city Content. `retainers-garrison-the-short-cities`
//! (armed) walks an idle soldier into each such city. It runs from
//! `BasicAi::peacetime_step`, which a unit reaches only when it has no
//! task-force orders. The advanced controller puts the home army into a land
//! reserve force, and a member of a force takes `coordinated_tactical_step`
//! instead, so the walk never ran for it.
//!
//! Read off the event logs of 16 live Deity games (Science, Religious and
//! Domination targets):
//!
//! | game | turn | cities garrisoned | land soldiers | cities exactly 1 short (empty) | Retainers |
//! |---|---:|---:|---:|---:|---|
//! | 142846Z (win) | 125 | 1 of 13 | 17 | 7 (7) | slotted |
//! | 142846Z (win) | 150 | 1 of 14 | 16 | 10 (9) | |
//! | 203959Z (win) | 100 | 1 of 10 | 10 | 6 (6) | slotted |
//! | 203959Z (win) | 150 | 2 of 17 | 22 | 17 (15) | |
//! | 101801Z (loss) | 125 | 3 of 9 | 12 | 7 (5) | slotted |
//! | 070053Z (loss) | 100 | 2 of 9 | 12 | 8 (7) | slotted |
//!
//! At t125 the Amenity line cost 24 of 763 yields in 142846Z, 50 of 347 in
//! 101801Z and 61 of 410 in 002226Z (science, production, culture and gold).
//! Replayed with its forced genome (`civvis_orders --mirror --resumed
//! --explain`), 142846Z at t125 held five land soldiers in "Task force #6: a
//! land force of 5 will hold for the reserve" on one tile, and the journal
//! carried no Retainers garrison line.
//!
//! ## What the gene does
//!
//! For a unit of the land reserve force (`ObjectiveKey::Reserve`), while the
//! plan names no threatened city, `BasicAi::retainers_garrison_step` runs
//! before the group's coordinated step. The walk and its claims are
//! unchanged: Retainers slotted, the nearest Amenity-short city with no
//! soldier within six tiles, held while the city stands at or below zero.
//! `bleeding-city-garrisons-for-limitanei` shares the walk, so a city
//! bleeding Loyalty with Limitanei in reach draws the reserve too.
//!
//! It needs `retainers-garrison-the-short-cities` (or
//! `bleeding-city-garrisons-for-limitanei`) under it. A force with a row
//! (Defend, Siege, Escort and the rest) keeps its orders; a sea force, a
//! threatened city and immediate combat all come first. Off, nothing moves.
//!
//! ## Screen (unarmed)
//!
//! Live genome (deployment default plus the force list), seeds
//! 99351800..05, 15 seats on and 21 off: win +5.7 pp (SE 14.7), score share
//! -1.2 pp (z -0.70), blows struck +31 (z +3.2), but civilians lost +1.3
//! a seat (z +2.7) and units lost to majors +1.4 (z +2.0). The reserve this
//! draws home is the army that otherwise stands between rivals and our
//! civilians. Ships opt-in and unarmed for the fleet screens.

use super::objective_board::ObjectiveKey;
use super::*;

impl AdvancedAi {
    /// See the module. `Some(acted)` when the walk took this reserve
    /// soldier, `None` to leave it to the group's coordinated step.
    pub(super) fn reserve_garrison_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        group: Option<&ForceGroup>,
    ) -> Option<bool> {
        if !self.reserve_garrisons_the_short_cities || plan.threatened_city.is_some() {
            return None;
        }
        let group = group?;
        if group.domain != ForceDomain::Land || !self.is_reserve_force(group.id) {
            return None;
        }
        self.base.retainers_garrison_step(g, pid, uid)
    }

    /// Whether the task force `id` is the board's reserve: the units no row
    /// claimed.
    fn is_reserve_force(&self, id: u32) -> bool {
        self.objective_board_state
            .forces
            .iter()
            .any(|force| force.id == id && force.objective_key == ObjectiveKey::Reserve)
    }
}

#[cfg(test)]
mod tests;
