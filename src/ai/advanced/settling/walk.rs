//! Integer Settler movement. Each step costs at most 15, so Dial's
//! algorithm needs just 16 buckets and a bit per nonempty bucket.

use crate::world::WorldMap;
use std::cell::RefCell;
use std::sync::Arc;

#[cfg(test)]
mod tests;

pub(super) const CLOSED: u8 = u8::MAX;
const BUCKETS: usize = u16::BITS as usize;
const LIMIT: u16 = u16::MAX - BUCKETS as u16;

struct Scratch {
    dist: Vec<u16>,
    open: Vec<u8>,
    buckets: [Vec<u32>; BUCKETS],
}

thread_local! {
    static SCRATCH: RefCell<Scratch> = const {
        RefCell::new(Scratch {
            dist: Vec::new(),
            open: Vec::new(),
            buckets: [const { Vec::new() }; BUCKETS],
        })
    };
}

/// Return the least movement to every tile, or ask the caller to use the
/// floating-point search when a distance approaches the integer limit.
pub(super) fn costs(
    map: &WorldMap,
    start: usize,
    steps: &[u8],
    rivers: &[u8],
    in_range: impl Fn(usize) -> bool,
) -> Option<Arc<[u16]>> {
    let adjacent = map.cached_neighbor_indices();
    SCRATCH.with_borrow_mut(|scratch| {
        scratch.dist.resize(steps.len(), u16::MAX);
        scratch.dist.fill(u16::MAX);
        // Each search can close tiles without changing the cached step table.
        scratch.open.clear();
        scratch.open.extend_from_slice(steps);
        for bucket in &mut scratch.buckets {
            bucket.clear();
        }
        scratch.dist[start] = 0;
        scratch.open[start] = CLOSED;
        scratch.buckets[0].push(start as u32);
        let mut pending = 1u16;
        let mut distance = 0u16;
        while pending != 0 {
            distance += pending.rotate_right(u32::from(distance)).trailing_zeros() as u16;
            let slot = usize::from(distance) % BUCKETS;
            pending &= !(1 << slot);
            while let Some(at) = scratch.buckets[slot].pop() {
                let at = at as usize;
                if scratch.dist[at] < distance {
                    continue;
                }
                let crossings = rivers[at];
                let uncached;
                let neighbors = match adjacent {
                    Some(table) => table[at].as_slice(),
                    None => {
                        uncached = map.neighbor_indices(at);
                        uncached.as_slice()
                    }
                };
                for (direction, &next) in neighbors.iter().enumerate() {
                    let index = next as usize;
                    let base = scratch.open[index];
                    if base == CLOSED {
                        continue;
                    }
                    let known = scratch.dist[index];
                    if known == u16::MAX && !in_range(index) {
                        scratch.open[index] = CLOSED;
                        continue;
                    }
                    let river = u16::from((crossings >> direction) & 1);
                    let total = distance + u16::from(base) + 2 * river;
                    if total >= LIMIT && known > distance {
                        return None;
                    }
                    // Departures are processed in increasing distance. Once
                    // an approach pays just the tile price, no later approach
                    // can improve it. A river crossing can still be beaten.
                    // Stay open within one maximum step of the limit so the
                    // same attempted steps trigger the floating-point fallback.
                    if river == 0 && total < LIMIT - BUCKETS as u16 {
                        scratch.open[index] = CLOSED;
                    }
                    if total < known {
                        scratch.dist[index] = total;
                        let bucket = usize::from(total) % BUCKETS;
                        scratch.buckets[bucket].push(next);
                        pending |= 1 << bucket;
                    }
                }
            }
        }
        Some(Arc::from(scratch.dist.as_slice()))
    })
}
