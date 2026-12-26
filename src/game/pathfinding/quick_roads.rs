//! Experiment only: the road that takes the fewest turns, not the fewest tiles.
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// 1: the measured seat plans by turns. 2: everybody does.
pub static QUICK_ROADS: std::sync::OnceLock<u8> = std::sync::OnceLock::new();

/// Best cost and the tile before, for one search.
#[derive(Default)]
struct Scratch {
    gen: u32,
    seen: Vec<u32>,
    best: Vec<u32>,
    before: Vec<u32>,
    heap: BinaryHeap<Reverse<(u32, u32, u32)>>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::new(Scratch::default());
}

/// Movement in hundredths.
fn hundredths(moves: f64) -> u32 {
    (moves * 100.0).round() as u32
}

impl Game {
    pub(crate) fn plans_by_turns(&self, owner: usize) -> bool {
        match QUICK_ROADS.get() {
            Some(1) => self.is_handicap_exempt(owner),
            Some(_) => true,
            None => false,
        }
    }

    /// The whole road, both ends included, that brings `unit` within `range` of `to`
    /// soonest, and of two as soon the one that leaves more movement. The first step
    /// reads who stands there now, later ones only terrain, borders, cities and cliffs.
    pub(super) fn quickest_road(
        &self,
        unit: &Unit,
        start_index: usize,
        to: Pos,
        range: i32,
        access: &[bool],
        zones: &[u32],
    ) -> Option<Vec<Pos>> {
        let uid = unit.id;
        let tiles = self.map.tiles.values().as_slice();
        let tables = movement::movement_tables(&self.rules);
        let terms = self.step_terms(unit);
        let position = self.step_on_tile(unit);
        let mut allowance = self.flood_allowance_for(unit);
        let mut whole_on = |at: movement::StepPosition<'_>| hundredths(allowance(at)).max(1);
        let here = &tiles[start_index];
        let wet = tables.is_water(here);
        let whole = [here]
            .into_iter()
            .chain(tiles.iter().find(|tile| tables.is_water(tile) != wet))
            .map(|tile| whole_on(position(tile)))
            .max()?;
        // A day is `day` long, and a tile's price is what is spent of it. What a day's
        // end leaves unspent is lost.
        // Some ground gives a unit more movement than the two tiles asked (a chariot's open
        // start), so a day is longer than the most of them, and no day's movement reaches it:
        // a step that cost nothing at all would send the search round for ever.
        let day = whole + 300;
        let per_tile = PER_TILE.load(std::sync::atomic::Ordering::Relaxed);
        let ahead = |pos: Pos| (self.wdist(pos, to) - range).max(0) as u32 * per_tile;
        let denied = access.iter().any(|&open| !open);
        let (fits, denied_cities, foreign_cities, _) =
            self.build_route_city_masks(unit.owner, access, denied);
        let city_slots = self.city_by_pos.slots().as_slice();
        let adjacent = self.map.cached_neighbor_indices();
        SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let Scratch { gen, seen, best, before, heap } = &mut *scratch;
            if seen.len() < tiles.len() {
                seen.resize(tiles.len(), 0);
                best.resize(tiles.len(), 0);
                before.resize(tiles.len(), 0);
            }
            *gen = gen.wrapping_add(1);
            if *gen == 0 {
                seen.fill(0);
                *gen = 1;
            }
            heap.clear();
            let spent = day - hundredths(unit.moves_left).min(day - 1);
            seen[start_index] = *gen;
            best[start_index] = spent;
            before[start_index] = u32::MAX;
            heap.push(Reverse((spent + ahead(unit.pos), spent, start_index as u32)));
            while let Some(Reverse((sum, spent, at))) = heap.pop() {
                let at = at as usize;
                if best[at] != spent {
                    continue;
                }
                let from = &tiles[at];
                if sum == spent {
                    let mut road = vec![from.pos];
                    let mut at = before[at];
                    while at != u32::MAX {
                        road.push(tiles[at as usize].pos);
                        at = before[at as usize];
                    }
                    road.reverse();
                    return Some(road);
                }
                let left = (day - spent % day) % day;
                let night = spent + left;
                let source = position(from);
                let whole = whole_on(position(from)).min(day - 1);
                let source_is_water = tables.is_water(from);
                let river = from.river_edges != [false; 6]
                    && !source_is_water
                    && terms.amphibious <= 0.0
                    && !terms.ignores_river_movement_cost;
                let bridge = from.wonder == Some(tables.golden_gate_bridge);
                let mut facility = None;
                let fallback;
                let nbrs = match adjacent {
                    Some(table) => table[at].as_slice(),
                    None => {
                        fallback = self.map.neighbor_indices(at);
                        fallback.as_slice()
                    }
                };
                for &next in nbrs {
                    let index = next as usize;
                    let known = seen[index] == *gen;
                    if zones[index] == 0 || known && spent >= best[index] {
                        continue;
                    }
                    let tile = &tiles[index];
                    let cost = hundredths(self.price_step_for_flood(
                        &terms, tables, source, at, from.road, river, bridge, &mut facility,
                        position(tile), index, city_slots,
                    ));
                    let after = if left == 0 || (left < cost && left < whole) {
                        // Tomorrow, with all of its movement.
                        night + day - whole.saturating_sub(cost)
                    } else {
                        night - left.saturating_sub(cost)
                    };
                    debug_assert!(after >= spent && (left > 0 || after > spent));
                    if known && after >= best[index] {
                        continue;
                    }
                    let open = if at == start_index {
                        self.can_enter_neighbor(uid, from.pos, tile.pos)
                    } else {
                        self.can_path_through_index_fast(
                            unit.owner, index, access, denied, fits, &denied_cities,
                            &foreign_cities, tiles, city_slots,
                        ) && !self.cliff_ends_road(uid, from, tile)
                    };
                    if !open {
                        continue;
                    }
                    seen[index] = *gen;
                    best[index] = after;
                    before[index] = at as u32;
                    heap.push(Reverse((after + ahead(tile.pos), after, next)));
                }
            }
            None
        })
    }
}

/// What the search takes a tile still to go to cost at least, in hundredths. Under the
/// true least it finds the quickest road of all; over it, a road nearly as quick sooner.
pub static PER_TILE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);
