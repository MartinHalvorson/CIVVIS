//! Walks that take the fewest turns, for the seats that ask for them.
//!
//! The long-range router ([`Game::route_step`]) counts every tile as one step.
//! Its walk is the shortest in tiles, and it crosses a hill or a forest as
//! readily as open ground, where the same unit pays two or three times the
//! movement. On 2026-12-24, over 15,128 walks of 1 to 10 tiles by our land
//! units on 24 Deity boards, those walks took 5.35 turns where the quickest
//! legal ones took 4.71, and 45% of them lost a turn or more
//! (`routes-count-turns`).
//!
//! The router still finds its walk first, so whether a tile can be reached at
//! all is answered exactly as before. This search then looks only for a walk
//! that ends sooner, and gives up on every branch that cannot.

use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Movement is counted in whole thousandths of a point.
const POINT: f64 = 1000.0;

fn points(moves: f64) -> u32 {
    (moves.max(0.0) * POINT).round() as u32
}

/// The clock after a step of `cost`, for a unit that has `full` points a turn.
///
/// The clock counts movement spent since the start of this turn, waits
/// included, so a whole multiple of `full` is the start of a fresh turn. It
/// follows [`Game::can_pay_step`]: a step needs its whole cost in hand, and a
/// unit with its full allowance may always take one.
fn after_step(clock: u32, full: u32, cost: u32) -> u32 {
    let spent = clock % full;
    let opened = if spent > 0 && full - spent < cost {
        clock - spent + full
    } else {
        clock
    };
    opened + cost.min(full)
}

#[derive(Clone, Copy, Default)]
struct Node {
    search: u32,
    clock: u32,
    steps: u32,
    parent: u32,
}

#[derive(Default)]
struct Scratch {
    nodes: Vec<Node>,
    /// Earliest end first, then fewest tiles, then the lowest tile index.
    open: BinaryHeap<Reverse<(u32, u32, u32)>>,
    search: u32,
}

thread_local! {
    static SCRATCH: RefCell<Scratch> = RefCell::new(Scratch::default());
}

impl Game {
    /// Whether `pid`'s units take the walk of fewest turns from now on. An AI
    /// says so as it opens its turn; nothing of it is saved.
    pub(crate) fn set_quick_routes(&mut self, pid: usize, on: bool) {
        let seat = u32::try_from(pid)
            .ok()
            .and_then(|pid| 1u64.checked_shl(pid))
            .unwrap_or(0);
        let seats = if on {
            self.quick_route_seats | seat
        } else {
            self.quick_route_seats & !seat
        };
        if seats != self.quick_route_seats {
            self.quick_route_seats = seats;
            self.invalidate_routing_paths();
        }
    }

    pub(super) fn takes_quick_routes(&self, pid: usize) -> bool {
        self.quick_route_seats != 0
            && u32::try_from(pid)
                .ok()
                .and_then(|pid| self.quick_route_seats.checked_shr(pid))
                .is_some_and(|seats| seats & 1 == 1)
    }

    /// The least any step on this board can cost.
    fn least_step_cost(&self) -> u32 {
        let tables = movement::movement_tables(&self.rules);
        // Ancient and Medieval roads cost a full point (`price_step`).
        let fast_road = self.map.tiles.values().any(|tile| tile.road >= 3);
        points(if fast_road {
            tables.min_road_step_cost
        } else {
            tables.min_non_road_step_cost
        })
    }

    /// The clock at the end of `walk`, which starts under the unit.
    fn walk_clock(&self, uid: u32, walk: &[Pos], opening: u32, full: u32) -> u32 {
        walk.windows(2).fold(opening, |clock, step| {
            after_step(
                clock,
                full,
                points(self.unit_step_cost(uid, step[0], step[1])),
            )
        })
    }

    /// A walk to within `range` of `to` that ends sooner than `walk`, the
    /// router's own, or `None` when there is none.
    pub(super) fn quicker_walk(
        &self,
        uid: u32,
        to: Pos,
        range: i32,
        walk: &[Pos],
        territory_access: &[bool],
    ) -> Option<Vec<Pos>> {
        let unit = self.units.get(&uid)?;
        let full = points(self.unit_max_moves(uid));
        if walk.len() < 3 || full == 0 {
            return None;
        }
        let start = unit.pos;
        let opening = full - points(unit.moves_left).min(full);
        let limit = self.walk_clock(uid, walk, opening, full);
        let direct = (self.wdist(start, to) - range).max(0) as u32;
        let open_ground = points(movement::movement_tables(&self.rules).min_non_road_step_cost);
        if walk.len() as u32 - 1 == direct && opening + direct * open_ground >= limit {
            // Nothing but open ground, straight there.
            return None;
        }
        let least = self.least_step_cost();
        let tiles = self.map.tiles.values().as_slice();
        let start_index = self.map.tiles.index_of(start)?;
        SCRATCH.with(|cell| {
            let mut scratch = cell.try_borrow_mut().ok()?;
            let Scratch {
                nodes,
                open,
                search,
            } = &mut *scratch;
            if nodes.len() < tiles.len() {
                nodes.resize(tiles.len(), Node::default());
            }
            *search = search.wrapping_add(1);
            if *search == 0 {
                nodes.fill(Node::default());
                *search = 1;
            }
            let search = *search;
            open.clear();
            nodes[start_index] = Node {
                search,
                clock: opening,
                steps: 0,
                parent: u32::MAX,
            };
            open.push(Reverse((opening + direct * least, 0, start_index as u32)));
            while let Some(Reverse((_, steps, index))) = open.pop() {
                let here = nodes[index as usize];
                if here.steps != steps {
                    continue; // a sooner way here was found since
                }
                let at = tiles[index as usize].pos;
                if index as usize != start_index && self.wdist_capped(at, to, range) <= range {
                    let mut found = vec![at];
                    let mut cursor = here.parent;
                    while cursor != u32::MAX {
                        found.push(tiles[cursor as usize].pos);
                        cursor = nodes[cursor as usize].parent;
                    }
                    found.reverse();
                    return Some(found);
                }
                for next in self.nbrs(at) {
                    let Some(next_index) = self.map.tiles.index_of(next) else {
                        continue;
                    };
                    let legal = if index as usize == start_index {
                        self.can_enter_neighbor(uid, at, next)
                    } else {
                        self.can_path_through_neighbor(uid, next, territory_access)
                    };
                    if !legal {
                        continue;
                    }
                    let clock =
                        after_step(here.clock, full, points(self.unit_step_cost(uid, at, next)));
                    let ahead = (self.wdist(next, to) - range).max(0) as u32;
                    let end = clock + ahead * least;
                    let known = &mut nodes[next_index];
                    if end >= limit
                        || (known.search == search
                            && (known.clock, known.steps) <= (clock, steps + 1))
                    {
                        continue;
                    }
                    *known = Node {
                        search,
                        clock,
                        steps: steps + 1,
                        parent: index,
                    };
                    open.push(Reverse((end, steps + 1, next_index as u32)));
                }
            }
            None
        })
    }
}

#[cfg(test)]
#[path = "quick_routes_tests.rs"]
mod tests;
