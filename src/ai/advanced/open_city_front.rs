//! How far an open city is for the army: the land walk to it, and the bounds
//! past which it is not worth the march.
//!
//! `open-city-is-the-objective` (`open_city_objective.rs`) and
//! `score-seat-takes-what-pays` (`score_takes_what_pays.rs`) read both.

use super::AdvancedAi;
use crate::game::Game;
use crate::Pos;
use std::cell::RefCell;
use std::collections::VecDeque;

#[derive(Default)]
struct OpenCityBfsScratch {
    gen: u32,
    seen_gen: Vec<u32>,
    queue: VecDeque<(usize, i32)>,
}

thread_local! {
    static OPEN_CITY_BFS_SCRATCH: RefCell<OpenCityBfsScratch> =
        RefCell::new(OpenCityBfsScratch::default());
}

/// Tiles from the open city a field-army taker may stand.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn OPEN_CITY_MARCH() -> i32 { crate::ai::knobs::i(1136, 8) }
/// Land steps (units and borders ignored: the owner is at war with us) a
/// field-army taker may need to reach the open city.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn OPEN_CITY_ROAD_STEPS() -> i32 { crate::ai::knobs::i(1138, 10) }
/// How far an open city's defence may stand above our best field melee.
/// Calibrated on 206 live melee blows on cities (10-13/14): a defence margin
/// of 0-10 dealt a median 21-24 for 38 taken, 10-15 dealt 15 for 52, 15-20
/// dealt 11 for 56, 20-30 dealt 11-14 for 74-95.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn OPEN_CITY_TIER_MARGIN() -> f64 { crate::ai::knobs::f(1143, 15.0) }

impl AdvancedAi {
    /// Land steps from `from` to each tile index in `sorted_unique_targets`
    /// within `reach` steps, ignoring units and borders. Stops early once every
    /// requested target is reached and returns `i32::MAX` for unreachable ones.
    pub(super) fn open_city_land_steps_to_targets(
        g: &Game,
        from: Pos,
        reach: i32,
        sorted_unique_targets: &[usize],
    ) -> Vec<i32> {
        let mut out = vec![i32::MAX; sorted_unique_targets.len()];
        if sorted_unique_targets.is_empty() {
            return out;
        }
        let Some(start_idx) = g.map.tiles.index_of(from) else {
            return out;
        };
        let tiles = g.map.tiles.values().as_slice();
        let start_tile = &tiles[start_idx];
        if g.rules.is_water(start_tile) || !g.rules.is_passable(start_tile) {
            return out;
        }
        let adj = g.map.cached_neighbor_indices();
        let mut remaining = sorted_unique_targets.len();
        OPEN_CITY_BFS_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            scratch.gen = scratch.gen.wrapping_add(1);
            if scratch.gen == 0 {
                scratch.seen_gen.fill(0);
                scratch.gen = 1;
            }
            if scratch.seen_gen.len() < tiles.len() {
                scratch.seen_gen.resize(tiles.len(), 0);
            }
            let cur_gen = scratch.gen;
            scratch.queue.clear();
            scratch.seen_gen[start_idx] = cur_gen;
            if let Ok(pos) = sorted_unique_targets.binary_search(&start_idx) {
                out[pos] = 0;
                remaining -= 1;
                if remaining == 0 {
                    return;
                }
            }
            if reach <= 0 {
                return;
            }
            scratch.queue.push_back((start_idx, 0));
            while let Some((idx, here)) = scratch.queue.pop_front() {
                let next_step = here + 1;
                let fallback_nbrs;
                let nbrs = match adj {
                    Some(a) => a[idx].as_slice(),
                    None => {
                        fallback_nbrs = g.map.neighbor_indices(idx);
                        fallback_nbrs.as_slice()
                    }
                };
                for &n in nbrs {
                    let ni = n as usize;
                    if scratch.seen_gen[ni] == cur_gen {
                        continue;
                    }
                    let tile = &tiles[ni];
                    if g.rules.is_water(tile) || !g.rules.is_passable(tile) {
                        continue;
                    }
                    scratch.seen_gen[ni] = cur_gen;
                    if let Ok(pos) = sorted_unique_targets.binary_search(&ni) {
                        out[pos] = next_step;
                        remaining -= 1;
                        if remaining == 0 {
                            return;
                        }
                    }
                    if next_step < reach {
                        scratch.queue.push_back((ni, next_step));
                    }
                }
            }
        });
        out
    }
}
