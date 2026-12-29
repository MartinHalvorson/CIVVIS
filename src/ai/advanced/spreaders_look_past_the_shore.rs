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
//!
//! The standstill was the smaller part. In 63 of 80 games on Continents the seat
//! had converted everybody it knew by turn 53 and had Cartography by turn 60,
//! and first saw the last rival at turn 84: the corps combed the fog of its own
//! shore. So once the ocean is open and no city of a rival it still needs is
//! known, half of the spreaders that look for one look over the water first and
//! drop their goals ashore. With all of them at sea a rival that lives further
//! along the same land was found later.

use super::*;

/// How far around a goal the unseen tiles count for it.
const REVEAL_RADIUS: i32 = 5;

/// Two spreaders of the corps look at least this far apart.
const FAN_OUT: i32 = 7;

/// How many goals are tried for a route.
const ROUTE_TRIES: usize = 6;

/// Only the local fog score is common to the corps. Entry, danger, crowding,
/// distance and route order must still be decided afresh for each spreader.
#[inline]
fn unseen_around(g: &Game, goal: Pos) -> i32 {
    let count = || {
        g.map.disk_count(goal, REVEAL_RADIUS, |pos| {
            g.map.get(pos).is_some_and(|tile| g.rules.is_unknown(tile))
        }) as i32
    };

    // A Workshop endgame made 191 sea searches in 15 frames, counting
    // 21,429 disks for 1,678 distinct centres within those frames. Keep
    // only the last flat board. The grid's unique write ID distinguishes
    // branches edited at the same epoch. The weak reference keeps the
    // rules address unambiguous without retaining a game or its tiles.
    #[cfg(any(test, feature = "embedded-orders"))]
    {
        use crate::world::Topology;
        use std::sync::{Arc, Weak};

        #[derive(Default)]
        struct Shore {
            board: (u64, i32, i32, Topology),
            rules: Weak<crate::rules::Rules>,
            scores: Vec<Option<i32>>,
        }
        thread_local! {
            static LAST: RefCell<Shore> = RefCell::new(Shore::default());
        }
        let map = &g.map;
        if matches!(map.topology, Topology::Cylinder | Topology::Rectangle)
            && map.sphere().is_none()
            && map.portal_zones().is_none()
            && map.tiles.state_id() != 0
        {
            if let Some(index) = map.tiles.index_of(goal) {
                return LAST.with(|last| {
                    let mut shore = last.borrow_mut();
                    let board = (map.tiles.state_id(), map.width, map.height, map.topology);
                    if shore.board != board || shore.rules.as_ptr() != Arc::as_ptr(&g.rules) {
                        shore.board = board;
                        shore.rules = Arc::downgrade(&g.rules);
                        shore.scores.clear();
                        shore.scores.resize(map.tiles.len(), None);
                    }
                    *shore.scores[index].get_or_insert_with(count)
                });
            }
        }
    }
    count()
}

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
                let unseen = unseen_around(g, goal);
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

    /// Whether `uid` looks past the shore first: the ocean is open to the seat,
    /// and it is at sea already or no more than half of the others look there.
    pub(super) fn looks_past_the_shore(&self, g: &Game, pid: usize, uid: u32) -> bool {
        if !self.plays_planning_rules() || !BasicAi::naval_recon_can_cross_ocean(g, pid) {
            return false;
        }
        if g.is_embarked(&g.units[&uid]) {
            return true;
        }
        // Of the others that are still under way: a dead unit's goal and one that
        // has been seen stay listed for a while.
        let goals = self.charting_goals.borrow();
        let (mut sailing, mut all) = (0, 0);
        for (other, goal) in goals.iter() {
            let Some(tile) = g.map.get(*goal).filter(|tile| g.rules.is_unknown(tile)) else {
                continue;
            };
            if *other != uid && g.units.contains_key(other) {
                all += 1;
                sailing += usize::from(tile.assumed_navigable);
            }
        }
        2 * sailing <= all
    }

    /// [`Self::water_edge_goal`] for a unit that may cross the ocean, which looks
    /// there before it combs the last fog of its own shore.
    pub(super) fn far_shore_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        threats: &[BarbarianCaptureThreat],
    ) -> Option<Pos> {
        self.looks_past_the_shore(g, pid, uid)
            .then(|| self.water_edge_goal(g, pid, uid, threats))
            .flatten()
    }

    /// How close a charting spreader comes to `goal`: beside a tile that it
    /// cannot enter as far as it knows, onto any other.
    pub(super) fn charting_stop_range(&self, g: &Game, uid: u32, goal: Pos) -> i32 {
        i32::from(self.plays_planning_rules() && !g.unit_can_traverse(uid, goal))
    }
}

#[cfg(test)]
mod tests;
