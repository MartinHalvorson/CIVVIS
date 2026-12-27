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

use super::*;
use crate::fast_map::FastMap;

struct FogBfsScratch {
    gen: u32,
    seen_gen: Vec<u32>,
    steps: Vec<i32>,
    queue: VecDeque<usize>,
}

thread_local! {
    static FOG_BFS_SCRATCH: std::cell::RefCell<FogBfsScratch> = const {
        std::cell::RefCell::new(FogBfsScratch {
            gen: 0,
            seen_gen: Vec::new(),
            steps: Vec::new(),
            queue: VecDeque::new(),
        })
    };
}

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
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn CHARTED_WALK_STEP_PRICE() -> i32 { crate::ai::knobs::i(283, 6) }

/// What one tile of distance from home earns a fog goal, in the same points.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn CHARTED_OUTWARD_WEIGHT() -> i32 { crate::ai::knobs::i(280, 2) }

/// Taken from a charted walk's steps in [`BasicAi::charted_walk_measure`]:
/// more than any distance on a board.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn CHARTED_WALK_MEASURE_BASE() -> i32 { crate::ai::knobs::i(282, 1_000_000) }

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
    ) -> Option<FastMap<Pos, i32>> {
        if !self.charted_fog_goal {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if g.rules.units[unit.kind].domain.as_deref() == Some("sea") {
            return None;
        }
        let class = g.unit_traversal(uid)?;
        let explored = &g.players[pid].explored;
        let origin = unit.pos;
        let tables = g.movement_tables();
        if let Some(origin_idx) = g.map.tiles.index_of(origin) {
            let tiles = g.map.tiles.values().as_slice();
            let origin_tile = &tiles[origin_idx];
            if tables.is_unknown(origin_tile) || tables.is_water(origin_tile) {
                return None;
            }
            let player_count = g.players.len();
            let mut open_owner = [false; 64];
            let mut open_owner_overflow = Vec::new();
            let use_inline = player_count <= 64;
            if use_inline {
                for (held, slot) in open_owner.iter_mut().take(player_count).enumerate() {
                    *slot = held == pid || g.is_at_war(pid, held) || g.has_open_borders(pid, held);
                }
            } else {
                open_owner_overflow = (0..player_count)
                    .map(|held| {
                        held == pid || g.is_at_war(pid, held) || g.has_open_borders(pid, held)
                    })
                    .collect();
            }
            let owner_open = |held: usize| {
                if use_inline {
                    open_owner.get(held).copied().unwrap_or(false)
                } else {
                    open_owner_overflow.get(held).copied().unwrap_or(false)
                }
            };
            let mut denied_city_bits = [0u64; 8];
            let mut foreign_city_bits = [0u64; 8];
            let mut city_bits_fit = true;
            for city in g.cities.values() {
                let cid = city.id as usize;
                if cid >= 512 {
                    city_bits_fit = false;
                    break;
                }
                if !owner_open(city.owner) {
                    denied_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                }
                if city.owner != pid {
                    foreign_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                }
            }
            let has_closed_borders = !g.closed_borders.is_empty();
            let open_index = |index: usize, tile: &crate::world::Tile| -> bool {
                if let Some(cid) = g.city_id_at_index(index) {
                    let is_foreign = if city_bits_fit {
                        let c = cid as usize;
                        c < 512 && (foreign_city_bits[c >> 6] & (1u64 << (c & 63))) != 0
                    } else {
                        g.cities.get(&cid).is_some_and(|city| city.owner != pid)
                    };
                    if is_foreign {
                        return false;
                    }
                }
                if has_closed_borders && g.closed_borders.contains(&tile.pos) {
                    return false;
                }
                if let Some(cid) = tile.owner_city {
                    let is_denied = if city_bits_fit {
                        let c = cid as usize;
                        c < 512 && (denied_city_bits[c >> 6] & (1u64 << (c & 63))) != 0
                    } else {
                        g.cities
                            .get(&cid)
                            .is_some_and(|city| !owner_open(city.owner))
                    };
                    if is_denied {
                        return false;
                    }
                }
                true
            };

            let mut frontier: FastMap<Pos, i32> = FastMap::default();
            FOG_BFS_SCRATCH.with(|cell| {
                let mut scratch = cell.borrow_mut();
                let tile_count = tiles.len();
                if scratch.seen_gen.len() < tile_count {
                    scratch.seen_gen.resize(tile_count, 0);
                    scratch.steps.resize(tile_count, 0);
                }
                scratch.gen = scratch.gen.wrapping_add(1);
                if scratch.gen == 0 {
                    scratch.seen_gen.fill(0);
                    scratch.gen = 1;
                }
                let gen = scratch.gen;
                scratch.queue.clear();
                scratch.seen_gen[origin_idx] = gen;
                scratch.steps[origin_idx] = 0;
                scratch.queue.push_back(origin_idx);
                let cached_adj = g.map.cached_neighbor_indices();
                while let Some(cur_idx) = scratch.queue.pop_front() {
                    let here = scratch.steps[cur_idx];
                    let fallback_nbrs;
                    let nbr_slice: &[u32] = match cached_adj {
                        Some(adj) => adj[cur_idx].as_slice(),
                        None => {
                            fallback_nbrs = g.map.neighbor_indices(cur_idx);
                            fallback_nbrs.as_slice()
                        }
                    };
                    for &next_idx_u32 in nbr_slice {
                        let next_idx = next_idx_u32 as usize;
                        if scratch.seen_gen[next_idx] == gen {
                            continue;
                        }
                        // Every check below depends only on `next_idx`, and BFS
                        // expands `here` in non-decreasing order, so the first
                        // visit to any neighbor (charted, fog, or blocked) settles
                        // it once and avoids re-testing it from up to 5 other edges.
                        scratch.seen_gen[next_idx] = gen;
                        let next_tile = &tiles[next_idx];
                        let next = next_tile.pos;
                        if explored.contains(&next) {
                            if !tables.is_unknown(next_tile)
                                && !tables.is_water(next_tile)
                                && g.class_can_enter_index(tables, class, next_idx, next_tile)
                                && open_index(next_idx, next_tile)
                            {
                                scratch.steps[next_idx] = here + 1;
                                scratch.queue.push_back(next_idx);
                            }
                        } else if g.class_can_enter_index(tables, class, next_idx, next_tile)
                            && open_index(next_idx, next_tile)
                        {
                            // Breadth first: the first walk to reach it is a shortest.
                            frontier.insert(next, here + 1);
                        }
                    }
                }
            });
            return (!frontier.is_empty()).then_some(frontier);
        }
        // Fallback for off-grid synthetic origins.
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
                    .is_some_and(|tile| !g.rules.is_unknown(tile) && !g.rules.is_water(tile))
                && g.class_can_enter(class, pos)
                && open(pos)
        };
        if !g
            .map
            .get(origin)
            .is_some_and(|tile| !g.rules.is_unknown(tile) && !g.rules.is_water(tile))
        {
            return None;
        }
        let mut steps: FastMap<Pos, i32> = FastMap::default();
        steps.insert(origin, 0);
        let mut frontier: FastMap<Pos, i32> = FastMap::default();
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
        if !self.charted_fog_goal {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if g.rules.units[unit.kind].domain.as_deref() == Some("sea") {
            return None;
        }
        let class = g.unit_traversal(uid)?;
        let explored = &g.players[pid].explored;
        if explored.contains(&target) {
            return None;
        }
        let origin = unit.pos;
        let tables = g.movement_tables();
        if let (Some(origin_idx), Some(target_idx)) =
            (g.map.tiles.index_of(origin), g.map.tiles.index_of(target))
        {
            let tiles = g.map.tiles.values().as_slice();
            let origin_tile = &tiles[origin_idx];
            if tables.is_unknown(origin_tile) || tables.is_water(origin_tile) {
                return None;
            }
            let target_tile = &tiles[target_idx];
            if !g.class_can_enter_index(tables, class, target_idx, target_tile) {
                return None;
            }
            let player_count = g.players.len();
            let mut open_owner = [false; 64];
            let mut open_owner_overflow = Vec::new();
            let use_inline = player_count <= 64;
            if use_inline {
                for (held, slot) in open_owner.iter_mut().take(player_count).enumerate() {
                    *slot = held == pid || g.is_at_war(pid, held) || g.has_open_borders(pid, held);
                }
            } else {
                open_owner_overflow = (0..player_count)
                    .map(|held| {
                        held == pid || g.is_at_war(pid, held) || g.has_open_borders(pid, held)
                    })
                    .collect();
            }
            let owner_open = |held: usize| {
                if use_inline {
                    open_owner.get(held).copied().unwrap_or(false)
                } else {
                    open_owner_overflow.get(held).copied().unwrap_or(false)
                }
            };
            let mut denied_city_bits = [0u64; 8];
            let mut foreign_city_bits = [0u64; 8];
            let mut city_bits_fit = true;
            for city in g.cities.values() {
                let cid = city.id as usize;
                if cid >= 512 {
                    city_bits_fit = false;
                    break;
                }
                if !owner_open(city.owner) {
                    denied_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                }
                if city.owner != pid {
                    foreign_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                }
            }
            let has_closed_borders = !g.closed_borders.is_empty();
            let open_index = |index: usize, tile: &crate::world::Tile| -> bool {
                if let Some(cid) = g.city_id_at_index(index) {
                    let is_foreign = if city_bits_fit {
                        let c = cid as usize;
                        c < 512 && (foreign_city_bits[c >> 6] & (1u64 << (c & 63))) != 0
                    } else {
                        g.cities.get(&cid).is_some_and(|city| city.owner != pid)
                    };
                    if is_foreign {
                        return false;
                    }
                }
                if has_closed_borders && g.closed_borders.contains(&tile.pos) {
                    return false;
                }
                if let Some(cid) = tile.owner_city {
                    let is_denied = if city_bits_fit {
                        let c = cid as usize;
                        c < 512 && (denied_city_bits[c >> 6] & (1u64 << (c & 63))) != 0
                    } else {
                        g.cities
                            .get(&cid)
                            .is_some_and(|city| !owner_open(city.owner))
                    };
                    if is_denied {
                        return false;
                    }
                }
                true
            };
            if !open_index(target_idx, target_tile) {
                return None;
            }
            return FOG_BFS_SCRATCH.with(|cell| {
                let mut scratch = cell.borrow_mut();
                let tile_count = tiles.len();
                if scratch.seen_gen.len() < tile_count {
                    scratch.seen_gen.resize(tile_count, 0);
                    scratch.steps.resize(tile_count, 0);
                }
                scratch.gen = scratch.gen.wrapping_add(1);
                if scratch.gen == 0 {
                    scratch.seen_gen.fill(0);
                    scratch.gen = 1;
                }
                let gen = scratch.gen;
                scratch.queue.clear();
                scratch.seen_gen[origin_idx] = gen;
                scratch.steps[origin_idx] = 0;
                scratch.queue.push_back(origin_idx);
                let cached_adj = g.map.cached_neighbor_indices();
                while let Some(cur_idx) = scratch.queue.pop_front() {
                    let here = scratch.steps[cur_idx];
                    let fallback_nbrs;
                    let nbr_slice: &[u32] = match cached_adj {
                        Some(adj) => adj[cur_idx].as_slice(),
                        None => {
                            fallback_nbrs = g.map.neighbor_indices(cur_idx);
                            fallback_nbrs.as_slice()
                        }
                    };
                    for &next_idx_u32 in nbr_slice {
                        let next_idx = next_idx_u32 as usize;
                        if next_idx == target_idx {
                            return Some((here + 1) - CHARTED_WALK_MEASURE_BASE());
                        }
                        if scratch.seen_gen[next_idx] == gen {
                            continue;
                        }
                        scratch.seen_gen[next_idx] = gen;
                        let next_tile = &tiles[next_idx];
                        if explored.contains(&next_tile.pos)
                            && !tables.is_unknown(next_tile)
                            && !tables.is_water(next_tile)
                            && g.class_can_enter_index(tables, class, next_idx, next_tile)
                            && open_index(next_idx, next_tile)
                        {
                            scratch.steps[next_idx] = here + 1;
                            scratch.queue.push_back(next_idx);
                        }
                    }
                }
                None
            });
        }
        self.charted_fog_frontier(g, pid, uid)?
            .get(&target)
            .map(|steps| steps - CHARTED_WALK_MEASURE_BASE())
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
        frontier: Option<&FastMap<Pos, i32>>,
        home: Option<Pos>,
        target: Pos,
    ) -> i32 {
        frontier
            .and_then(|frontier| frontier.get(&target))
            .map_or(0, |steps| {
                home.map_or(0, |home| g.wdist(home, target)) * CHARTED_OUTWARD_WEIGHT()
                    - steps * CHARTED_WALK_STEP_PRICE()
            })
    }
}

#[cfg(test)]
mod tests;
