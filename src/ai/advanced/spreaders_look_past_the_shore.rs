//! A charting spreader at sea looks past the water it knows (2026-12-29).
//!
//! On a player's board an unseen tile is `unknown`, and the planner guesses
//! where it may be entered (`Game::grow_player_frontier`): beyond known land by
//! everyone, beyond known water by ships alone. That keeps an army out of the
//! sea, and it left a spreader blind. Once its continent was charted, no unseen
//! tile was open to it, so `religion-seat-charts-the-rivals` found no goal,
//! with Cartography known and the corps already afloat.
//!
//! In a simulated game of six on Continents (Prince, seed 2026122905068)
//! LeapOfFaith held its own continent at turn 60. From turn 82 to 94 every one
//! of its two dozen spreaders stood still, 2,248 of 3,404 tiles unseen, until
//! another player's discovery showed it the far shore. It lost to a Culture
//! victory at turn 107 with 179 charges unspent.
//!
//! Such a spreader now makes for the edge of the water it knows: an unseen tile
//! beside a known one that it can sail to. It stops next to it
//! ([`AdvancedAi::charting_stop_range`]) and by then has seen past it. The corps
//! fans out, [`FAN_OUT`] tiles or more between two goals while there is room.

use super::*;

/// How far around a goal the unseen tiles count for it.
const REVEAL_RADIUS: i32 = 5;

/// Two spreaders of the corps look at least this far apart.
const FAN_OUT: i32 = 7;

/// How many goals are tried for a route.
const ROUTE_TRIES: usize = 6;

impl AdvancedAi {
    /// The unseen tile at the edge of the known water that `uid` sails for, or
    /// `None` for a unit that cannot embark or has no such edge within reach.
    pub(super) fn water_edge_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        threats: &[BarbarianCaptureThreat],
    ) -> Option<Pos> {
        if !self.plays_planning_rules() {
            return None;
        }
        let origin = g.units[&uid].pos;
        let class = g.unit_traversal(uid)?;
        let taken: Vec<Pos> = {
            let goals = self.charting_goals.borrow();
            let others = goals.iter().filter(|(other, _)| **other != uid);
            others.map(|(_, goal)| *goal).collect()
        };
        let mut edge: Vec<(bool, i32, Pos)> = g
            .map
            .tiles
            .values()
            .filter(|tile| tile.assumed_navigable && g.rules.is_unknown(tile))
            .map(|tile| tile.pos)
            .filter(|goal| {
                g.nbrs(*goal).into_iter().any(|shore| {
                    g.map.get(shore).is_some_and(|tile| {
                        g.rules.is_water(tile) && g.class_can_enter(class, shore)
                    })
                })
            })
            .filter(|goal| !Self::religious_tile_in_reach(g, pid, *goal, threats))
            .map(|goal| {
                let unseen = g.map.disk_count(goal, REVEAL_RADIUS, |pos| {
                    g.map.get(pos).is_some_and(|tile| g.rules.is_unknown(tile))
                }) as i32;
                let crowded = taken.iter().any(|other| g.wdist(*other, goal) < FAN_OUT);
                (crowded, g.wdist(origin, goal) - unseen, goal)
            })
            .collect();
        edge.sort();
        edge.into_iter()
            .map(|(_, _, goal)| goal)
            .take(ROUTE_TRIES)
            .find(|goal| g.route_step(uid, *goal, 1).is_some())
    }

    /// How close a charting spreader comes to `goal`: beside a tile that it
    /// cannot enter as far as it knows, onto any other.
    pub(super) fn charting_stop_range(&self, g: &Game, uid: u32, goal: Pos) -> i32 {
        i32::from(self.plays_planning_rules() && !g.unit_can_traverse(uid, goal))
    }
}

#[cfg(test)]
mod tests;
