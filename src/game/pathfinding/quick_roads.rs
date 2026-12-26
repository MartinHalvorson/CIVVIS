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
    /// soonest, and of two as soon the one that leaves more movement. Whole turns count
    /// `span`, so a turn's end wastes what was left. The first step reads who stands
    /// there now, later ones only terrain, borders, cities and cliffs.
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
        let here = hundredths(self.unit_max_moves(uid));
        let on_water = tables.is_water(&tiles[start_index]);
        let mut full = [None; 2];
        full[usize::from(on_water)] = Some(here);
        let mut full_on = |index: usize| {
            let wet = usize::from(tables.is_water(&tiles[index]));
            *full[wet].get_or_insert_with(|| {
                hundredths(self.unit_base_max_moves_at(uid, tiles[index].pos)).max(1)
            })
        };
        let span = 1000u32.max(here) + 1;
        let least = tiles.iter().map(|tile| tile.road).max().map_or(100, |road| match road {
            5 => 25,
            4 => 50,
            3 => 75,
            _ => 100,
        });
        let ahead = |pos: Pos| (self.wdist(pos, to) - range).max(0) as u32 * least;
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
            // Spent so far: `span` for each whole turn, and of this turn `span` less what is left.
            let spent = span - hundredths(unit.moves_left).min(span - 1);
            seen[start_index] = *gen;
            best[start_index] = spent;
            before[start_index] = u32::MAX;
            heap.push(Reverse((spent + ahead(unit.pos), spent, start_index as u32)));
            while let Some(Reverse((_, spent, at))) = heap.pop() {
                let at = at as usize;
                if best[at] != spent {
                    continue;
                }
                let from = &tiles[at];
                if self.wdist(from.pos, to) <= range {
                    let mut road = vec![from.pos];
                    let mut at = before[at];
                    while at != u32::MAX {
                        road.push(tiles[at as usize].pos);
                        at = before[at as usize];
                    }
                    road.reverse();
                    return Some(road);
                }
                let left = (span - spent % span) % span;
                let day = spent - spent % span + if left == 0 { 0 } else { span };
                let nbrs = self.map.neighbor_indices(at);
                for &next in nbrs.as_slice() {
                    let index = next as usize;
                    if zones[index] == 0 {
                        continue;
                    }
                    let tile = &tiles[index];
                    let open = if at == start_index {
                        self.can_enter_neighbor(uid, from.pos, tile.pos)
                    } else {
                        self.can_path_through_neighbor(uid, tile.pos, access)
                            && !self.cliff_ends_road(uid, from, tile)
                    };
                    if !open {
                        continue;
                    }
                    let cost = hundredths(self.unit_step_cost(uid, from.pos, tile.pos));
                    let whole = full_on(at);
                    let (day, left) = if left == 0 || (left < cost && left < whole) {
                        // Tomorrow, with all of its movement.
                        (day + span, whole)
                    } else {
                        (day, left)
                    };
                    let spent = day - left.saturating_sub(cost).min(span - 1);
                    if seen[index] == *gen && spent >= best[index] {
                        continue;
                    }
                    seen[index] = *gen;
                    best[index] = spent;
                    before[index] = at as u32;
                    heap.push(Reverse((spent + ahead(tile.pos), spent, next)));
                }
            }
            None
        })
    }
}
