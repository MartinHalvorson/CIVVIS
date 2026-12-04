//! Inside `settle-sooner`: a land explorer's fog goal must border ground a
//! charted walk reaches.
//!
//! ## Why
//!
//! The owner's five-player hot seat game `p5-pericles-20261204T0221Z` (Online
//! speed, 60x38), Egypt's Scout, born on turn 5 at a capital with a bay to
//! its south:
//!
//! - turn 9: "gives up on (23, 21) | ordered there 3 turns running ...
//!   without coming closer", a goal 11 tiles away;
//! - turn 15: the same line for a goal across the bay, after six turns along
//!   its north shore;
//! - turn 18: the same line again, for another goal across the bay.
//!
//! At turn 23 the Scout stood 7 tiles from the capital, the seat had seen 116
//! tiles of 2,280 and met no one; at turn 30 it held 4 era score of the 8 a
//! Normal Age asks and entered a Dark Age. In 65 recorded hot seat openings
//! with a journal, a Scout gave up on such a goal a mean 1.0 times in the
//! first 30 turns (38 of 65 seats at least once, one seat five times), and 58
//! of 63 seats had met at most one major by turn 30.
//!
//! The goal is chosen among every fog tile the unit "can traverse" within
//! twenty rings, the one that would uncover most. On a seat's view of the
//! board (the live mirror, or a fog-honest native seat) fog is `unknown`
//! ground carrying a bounded prior (`Game::grow_player_frontier`): any fog
//! within six rings of charted land counts as walkable, whatever lies
//! between. Fog on the far side of charted water is such a tile, uncovers a
//! full disk and so ranks first; the route to it runs through more fog, and
//! each step along the shore charts more water.
//!
//! ## What it changes
//!
//! With the flag on, for a land unit standing on land:
//!
//! 1. **The goal borders a charted walk.** [`BasicAi::charted_fog_frontier`]
//!    floods the charted land the unit can stand on from where it stands and
//!    keeps the fog tiles beside that ground. Only those are candidates. A
//!    seat whose charted walk touches no fog (a charted island) keeps the old
//!    candidates, so ships and embarked units are found a goal as before.
//! 2. **Nearer and outward first.** Among them the ranking the sweep already
//!    uses (tiles uncovered, the charted-terrain prior, a failed bearing)
//!    pays [`CHARTED_WALK_STEP_PRICE`] a step of that walk and earns
//!    [`CHARTED_OUTWARD_WEIGHT`] a tile from home: the next goal is the rich
//!    fog ahead, not an equal patch on the far side of the charted ground.
//!
//! A goal held from before, a lead toward an unseen rival's ground and the
//! wonder ring are not touched; neither is the retirement of a goal the host
//! will not walk the unit to. Off, nothing here runs.

use super::*;

/// What one step of the charted walk costs a fog goal, in the ranking's own
/// points (a tile the goal would uncover is 4).
pub(super) const CHARTED_WALK_STEP_PRICE: i32 = 2;

/// What one tile of distance from home earns a fog goal, in the same points.
pub(super) const CHARTED_OUTWARD_WEIGHT: i32 = 2;

impl BasicAi {
    /// The fog tiles beside charted land `uid` can walk to, each with the
    /// steps of the shortest such walk onto it.
    ///
    /// `None` when the rule does not apply: the flag is off, the unit is a
    /// ship or stands on water, or its charted walk touches no fog the unit
    /// could enter.
    pub(super) fn charted_fog_frontier(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<HashMap<Pos, i32>> {
        if !self.charted_fog_goal {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if g.rules.units[unit.kind].domain.as_deref() == Some("sea") {
            return None;
        }
        let class = g.unit_traversal(uid)?;
        let explored = &g.players[pid].explored;
        let charted_ground = |pos: Pos| {
            explored.contains(&pos)
                && g.map
                    .get(pos)
                    .is_some_and(|tile| !g.rules.is_unknown(tile) && !g.rules.is_water(tile))
                && g.class_can_enter(class, pos)
        };
        let origin = unit.pos;
        if !g
            .map
            .get(origin)
            .is_some_and(|tile| !g.rules.is_unknown(tile) && !g.rules.is_water(tile))
        {
            return None;
        }
        let mut steps: HashMap<Pos, i32> = HashMap::new();
        steps.insert(origin, 0);
        let mut frontier: HashMap<Pos, i32> = HashMap::new();
        let mut queue: VecDeque<Pos> = VecDeque::new();
        queue.push_back(origin);
        while let Some(pos) = queue.pop_front() {
            let here = steps[&pos];
            for next in g.nbrs(pos) {
                if steps.contains_key(&next) {
                    continue;
                }
                if charted_ground(next) {
                    steps.insert(next, here + 1);
                    queue.push_back(next);
                } else if !explored.contains(&next) && g.class_can_enter(class, next) {
                    // Breadth first: the first walk to reach it is a shortest.
                    frontier.entry(next).or_insert(here + 1);
                }
            }
        }
        (!frontier.is_empty()).then_some(frontier)
    }

    /// What `target` earns in the goal ranking for the charted walk onto it:
    /// outward of `home`, less the walk. Zero for a goal the frontier does
    /// not hold (the rule is not in play).
    pub(super) fn charted_fog_bonus(
        g: &Game,
        frontier: Option<&HashMap<Pos, i32>>,
        home: Option<Pos>,
        target: Pos,
    ) -> i32 {
        frontier
            .and_then(|frontier| frontier.get(&target))
            .map_or(0, |steps| {
                home.map_or(0, |home| g.wdist(home, target)) * CHARTED_OUTWARD_WEIGHT
                    - steps * CHARTED_WALK_STEP_PRICE
            })
    }
}

#[cfg(test)]
mod tests;
