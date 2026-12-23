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
//!    seat whose charted walk touches no fog (a charted island), or only fog
//!    that is retired, held by another explorer or under threat, keeps the
//!    old candidates, so ships and embarked units are found a goal as before.
//! 2. **Nearer and outward first.** Among them the ranking the sweep already
//!    uses (tiles uncovered, the charted-terrain prior, a failed bearing)
//!    pays [`CHARTED_WALK_STEP_PRICE`] a step of that walk and earns
//!    [`CHARTED_OUTWARD_WEIGHT`] a tile from home: the next goal is the rich
//!    fog ahead, not an equal patch on the far side of the charted ground.
//!
//! 3. **The lead scout holds its lead.** The fog beside a met rival's ground
//!    with no known city (`AdvancedAi::rival_lead_goal`) was re-picked every
//!    turn as the candidate nearest the unit. In the same game resumed from
//!    turn 20 (`settle-check-v3g_20x`), Macedon's Scout was sent to (12, 13),
//!    (11, 14), (12, 13), (11, 14), (12, 13) on turns 26 to 31, stepped west
//!    and back east between civ6 (14, 6) and (15, 6) each turn, and was
//!    retired from that ground on turn 32 for "7 turns inside 3 tiles". The
//!    ground was the Netherlands', met on turn 26, whose cities within nine
//!    tiles took Methone's loyalty from +17 to -11 a turn that same turn; the
//!    city, founded on turn 22 before the seat knew of them, fell on turn 33.
//!    Now [`BasicAi::charted_lead_goal`] keeps the goal the unit holds while
//!    it is still a candidate, and picks a new one by the charted walk first
//!    and the distance second. And only fog that walk reaches is a lead: in
//!    `settle-check-foge_10x` the same seat's one Scout stood from turn 19 to
//!    turn 41 within three tiles of the Netherlands' shut border, sent to the
//!    fog behind it, while the seat saw 18 new tiles in 20 turns.
//!
//! 4. **A walk round the water is progress.** A goal is retired when the unit
//!    has not come closer to it for three turns, closer in a straight line.
//!    The first build of this rule, played from the same turn-10 save
//!    (`settle-check-fog_10-20261204T1128Z`), gave Egypt's Scout a goal a
//!    charted walk did reach, south-west round the bay, through hills under
//!    jungle at one tile a turn; three turns north and west of the capital
//!    brought it no closer in a straight line, the goal was retired on turn
//!    14 as before, and the Scout turned east into a peninsula it left on
//!    turn 31. Now [`BasicAi::charted_walk_measure`] counts the steps of the
//!    charted walk left, for a goal that has one.
//! 5. **Another seat's city is not ground to walk.** That peninsula ends at a
//!    city-state's city on its only land bridge (civ6 (49, 16)); the fog
//!    behind it was "beside ground a charted walk reaches" for ten turns. The
//!    walk does not cross another seat's city or a border it keeps shut.
//!
//! A goal held from before and the wonder ring are not touched. Off, nothing
//! here runs.
//!
//! ## A charting hull
//!
//! Rules 1, 2 and 4 also read a ship while a lane's charting gene keeps the
//! contact gap open ([`BasicAi::lane_charting_gap`]: `denial-charts-the-racer`,
//! `domination-charts-every-capital`, `congress-seat-charts-the-rivals`). Its
//! charted walk is over charted water it may enter, with the same shut borders
//! and other seats' cities left out.
//!
//! Those genes float a hull to find the cities of the rival about to win, and
//! the hull then aimed at fog across land, ice or a shut border. Live Immortal
//! civvis-t12-20261212T035320Z: from t138 to t153 a Caravel went back and
//! forth between civ6 (43, 29) and (43, 24), then (43, 27) and (44, 32), and
//! from t154 to t186 kept to about six tiles; Rome, met by t140, had 13 to 15
//! cities, we knew none of them until t190, and Rome won on Science. Over 48
//! live games of 2026-12-11/12 ships gave up on 714 goals, 705 of them with no
//! open charted water leading beside them, and in 481 of those the same ship
//! had other fog its charted water did reach. The other third keep the old
//! candidates.

use super::*;

/// What one step of the charted walk costs a fog goal, in the ranking's own
/// points (a tile the goal would uncover is 4).
///
/// The price comes from fog-honest engine screens (64 maps, 256 seat-openings
/// of 40 turns, each paired with the same opening played with the rule off;
/// 95% intervals over maps). Rules 1 and 2 alone: unpriced, 12.3 fewer tiles
/// seen by turn 20 (-16.1 to -9.1); at 2 a step, 6.3 fewer (-9.8 to -3.0). All
/// five rules: at 4 a step level with the rule off (-1.6 by turn 20, -4.9 to
/// +1.6); at 6 a step level by turn 20 and 7.2 more by turn 40 (-0.1 to
/// +14.1), and against 4 a step 0.14 more cities at turn 30 (+0.1 to +0.2)
/// and the third city 1.1 turns sooner (-2.0 to -0.2); at 8 a step the second
/// city 1.2 turns later (+0.5 to +1.8). The fog a turn away is worth more
/// than a richer patch four turns away, and the patch at the door is not
/// worth everything.
pub(super) const CHARTED_WALK_STEP_PRICE: i32 = 6;

/// What one tile of distance from home earns a fog goal, in the same points.
pub(super) const CHARTED_OUTWARD_WEIGHT: i32 = 2;

/// Taken from a charted walk's steps in [`BasicAi::charted_walk_measure`]:
/// more than any distance on a board.
pub(super) const CHARTED_WALK_MEASURE_BASE: i32 = 1_000_000;

impl BasicAi {
    /// The fog tiles beside charted land `uid` can walk to, each with the
    /// steps of the shortest such walk onto it.
    ///
    /// For a ship while a lane charts the rivals
    /// ([`BasicAi::lane_charting_gap`]), the same over charted water.
    ///
    /// `None` when the rule does not apply: the flag is off, a land unit
    /// stands on water, no lane charts for a ship, or the charted walk touches
    /// no fog the unit could enter.
    pub(super) fn charted_fog_frontier(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<HashMap<Pos, i32>> {
        let unit = g.units.get(&uid)?;
        let ship = g.rules.units[unit.kind].domain.as_deref() == Some("sea");
        if !(if ship {
            self.lane_charting_gap
        } else {
            self.charted_fog_goal
        }) {
            return None;
        }
        let class = g.unit_traversal(uid)?;
        let explored = &g.players[pid].explored;
        // Not another seat's city, nor ground behind a border it keeps shut.
        let open = |pos: Pos| {
            let owner = |cid: u32| g.cities.get(&cid).map(|city| city.owner);
            g.city_at(pos)
                .and_then(owner)
                .is_none_or(|held| held == pid)
                && !g.closed_borders.contains(&pos)
                && g.map
                    .get(pos)
                    .and_then(|tile| tile.owner_city)
                    .and_then(owner)
                    .is_none_or(|held| {
                        held == pid || g.is_at_war(pid, held) || g.has_open_borders(pid, held)
                    })
        };
        let charted_ground = |pos: Pos| {
            explored.contains(&pos)
                && g.map
                    .get(pos)
                    .is_some_and(|tile| !g.rules.is_unknown(tile) && g.rules.is_water(tile) == ship)
                && g.class_can_enter(class, pos)
                && open(pos)
        };
        let origin = unit.pos;
        // A ship may also start in port, on the land tile of a coastal city.
        if !ship
            && !g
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
                } else if !explored.contains(&next) && g.class_can_enter(class, next) && open(next)
                {
                    // Breadth first: the first walk to reach it is a shortest.
                    frontier.entry(next).or_insert(here + 1);
                }
            }
        }
        (!frontier.is_empty()).then_some(frontier)
    }

    /// How far `uid` still is from `target` for the explorer's no-progress
    /// count: the steps of its charted walk there, set below every
    /// straight-line distance so the first turn the walk is known counts as
    /// progress. `None` (the straight line, as before) for a goal no charted
    /// walk reaches.
    pub(super) fn charted_walk_measure(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> Option<i32> {
        self.charted_fog_frontier(g, pid, uid)?
            .get(&target)
            .map(|steps| steps - CHARTED_WALK_MEASURE_BASE)
    }

    /// The lead scout's goal among `candidates`, the fog beside a met rival's
    /// ground whose city is unseen: the one `uid` already holds while it is
    /// still a candidate, else the one the shortest charted walk reaches, else
    /// the nearest (the rule before).
    pub(super) fn charted_lead_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        candidates: &[Pos],
    ) -> Option<Pos> {
        let charted = self.charted_fog_frontier(g, pid, uid);
        // With a charted walk in hand only fog it reaches is a lead. Fog
        // behind a border kept shut is the nearest in a straight line and the
        // unit cannot go there: Macedon's one Scout stood from turn 19 to
        // turn 41 at the Netherlands' border for such a lead
        // (`settle-check-foge_10x-20261204T1430Z`). A unit whose charted walk
        // touches no fog at all keeps every candidate, as before.
        let reached = |pos: &Pos| {
            charted
                .as_ref()
                .is_none_or(|frontier| frontier.contains_key(pos))
        };
        let held = self.explore_goal.borrow().get(&uid).map(|(goal, _)| *goal);
        if let Some(held) = held.filter(|held| candidates.contains(held) && reached(held)) {
            return Some(held);
        }
        let origin = g.units.get(&uid)?.pos;
        candidates
            .iter()
            .copied()
            .filter(&reached)
            .min_by_key(|pos| {
                let walk = charted
                    .as_ref()
                    .and_then(|frontier| frontier.get(pos))
                    .copied()
                    .unwrap_or(i32::MAX);
                (walk, g.wdist(origin, *pos), *pos)
            })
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
