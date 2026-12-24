//! `ships-follow-the-route`: a ship takes the route's next step before the
//! neighbour that merely looks nearer its goal.
//!
//! **Why.** `BasicAi::step_toward_range` tries the neighbours that are
//! nearer the target in a straight line first and asks the pathfinder only
//! when none is. In a bay or behind a cape the pathfinder answers "back out",
//! and the next step walks straight in again. Traced King games
//! (2026-12-23, six majors, Continents): ocean ships paced over four or five
//! tiles for 10 to 30 turns with a goal 12 to 17 tiles away, until the goal
//! was written off for want of progress and the next one repeated it.
//! Handing the ship every hidden rival city as its goal located no more of
//! them, so the goal was never the fault. In 182 real games our ships walked
//! 30 tiles in ten turns and ended 9 to 10 from where they began, and with
//! the ocean open 33% to 46% of their turns between t90 and t130 crossed
//! water one of them had crossed before.
//!
//! **What an overseas rival is worth.** Shown the rivals' overseas cities
//! from t70, a Religion seat without the Diplomatic victory won 103 of 115
//! King maps instead of 89 and 14 of 63 Deity maps instead of 6; the same
//! gift on its own landmass did nothing.
//!
//! **What the gene does.**
//! - **Step.** The route's step is taken first, past the loop memory: a
//!   route to a fixed goal gets shorter every step, so it cannot loop. The
//!   same-turn reversal bar stays. The old order follows when there is no
//!   route or its step is refused.
//! - **Goal.** An exploration goal no route reaches is set aside at
//!   once for [`NO_ROUTE_TURNS`] turns, and progress toward a goal is the
//!   length of the route left, not the straight line, so sailing round a
//!   continent is not read as standing still.
//!
//! Missionaries and Apostles walk with the same mover, and the same change
//! won them nothing (187 paired maps, King 73 to 70, Deity 5 to 6), so they
//! keep the old order.
//!
//! Off, nothing changes.

use super::*;

/// How long a ship leaves a goal no route reaches. Short: the next stretch of
/// charted water can open one.
const NO_ROUTE_TURNS: u32 = 10;
/// The ground set aside with it: an unreachable tile is rarely alone.
const NO_ROUTE_RING: i32 = 2;
/// Goals a ship may set aside in one step before it sails for what it has.
const NO_ROUTE_TRIES: usize = 6;

impl BasicAi {
    /// Whether `uid` takes the route's step first. See the module.
    pub(crate) fn follows_the_route(&self, g: &Game, uid: u32) -> bool {
        self.ships_follow_the_route
            && g.units
                .get(&uid)
                .is_some_and(|unit| g.rules.units[unit.kind].domain.as_deref() == Some("sea"))
    }

    /// The route's length to an exploration goal, `i32::MAX` when there is
    /// none, for a ship that follows the route; `None` for every other unit.
    pub(crate) fn routed_goal_distance(&self, g: &Game, uid: u32, goal: Pos) -> Option<i32> {
        self.follows_the_route(g, uid).then(|| {
            g.route_step_and_len(uid, goal, 0)
                .map_or(i32::MAX, |(_, len)| i32::try_from(len).unwrap_or(i32::MAX))
        })
    }

    /// `goal`, or the first later pick a route reaches. Each goal passed over
    /// is set aside with its ring.
    pub(crate) fn goal_with_a_route(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
        mut goal: Option<Pos>,
    ) -> Option<Pos> {
        if !self.follows_the_route(g, uid) {
            return goal;
        }
        for _ in 0..NO_ROUTE_TRIES {
            let target = goal?;
            if g.route_step_and_len(uid, target, 0).is_some() {
                break;
            }
            let expiry = g.turn + NO_ROUTE_TURNS;
            {
                let mut dead = self.explore_dead.borrow_mut();
                let unit_dead = dead.entry(uid).or_default();
                for pos in g.wdisk(target, NO_ROUTE_RING) {
                    unit_dead.insert(pos, expiry);
                }
            }
            self.explore_goal.borrow_mut().remove(&uid);
            goal = self.exploration_goal(g, pid, uid, dry_only);
        }
        goal
    }
}

#[cfg(test)]
mod tests;
