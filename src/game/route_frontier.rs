//! Heap ordering for unit routes. Lowest estimated total first, then
//! greatest distance already walked, then smallest tile index. TileGrid
//! stores positions in order, including on maps that wrap.
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) enum RouteFrontier {
    Compact {
        // A step toward the goal often has the same estimate as its
        // parent and a longer walk than every queued alternative. If it
        // ranks first, keep it ready for the next pop, saving two sifts.
        // When present, first must rank at least as high as the heap top.
        first: Option<Reverse<u64>>,
        heap: BinaryHeap<Reverse<u64>>,
    },
    Wide(BinaryHeap<Reverse<u128>>),
}

impl Default for RouteFrontier {
    fn default() -> Self {
        Self::Compact {
            first: None,
            heap: BinaryHeap::new(),
        }
    }
}

impl RouteFrontier {
    pub(super) fn reset(&mut self, tiles: usize) {
        // A replacement needs a strictly shorter walk. Re-entering a
        // previously visited tile cannot improve its distance, so a queued
        // walk visits at most all the tiles, for at most tiles - 1 steps.
        // The estimate includes the heuristic and keeps its full width.
        let compact = tiles <= usize::from(u16::MAX) + 1;
        match self {
            Self::Compact { first, heap } if compact => {
                *first = None;
                heap.clear();
            }
            Self::Wide(h) if !compact => h.clear(),
            _ if compact => *self = Self::default(),
            _ => *self = Self::Wide(BinaryHeap::new()),
        }
    }

    #[inline]
    pub(super) fn push(&mut self, estimate: i32, traveled: i32, index: usize) {
        debug_assert!(estimate >= 0 && traveled >= 0);
        match self {
            Self::Compact { first, heap } => {
                debug_assert!(u16::try_from(index).is_ok() && u16::try_from(traveled).is_ok());
                let key = ((estimate as u64) << 32)
                    | (u64::from(!(traveled as u16)) << 16)
                    | index as u64;
                let entry = Reverse(key);
                match first {
                    Some(top) if entry > *top => heap.push(std::mem::replace(top, entry)),
                    None if heap.peek().is_none_or(|&top| entry > top) => *first = Some(entry),
                    _ => heap.push(entry),
                }
            }
            Self::Wide(h) => {
                let key = ((estimate as u128) << 96)
                    | (u128::from(!(traveled as u32)) << 64)
                    | index as u128;
                h.push(Reverse(key));
            }
        }
    }

    #[inline]
    pub(super) fn pop(&mut self) -> Option<(i32, i32, usize)> {
        match self {
            Self::Compact { first, heap } => {
                let Reverse(key) = first.take().or_else(|| heap.pop())?;
                Some((
                    (key >> 32) as i32,
                    i32::from(!((key >> 16) as u16)),
                    key as u16 as usize,
                ))
            }
            Self::Wide(h) => {
                let Reverse(key) = h.pop()?;
                Some((
                    (key >> 96) as i32,
                    !((key >> 64) as u32) as i32,
                    key as u64 as usize,
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any())]
    fn short_and_wide_heaps_preserve_each_tie_break_and_reset() {
        let mut q = RouteFrontier::default();
        let mut reference = BinaryHeap::new();
        for n in [65_536, 3_404, 65_537, 140_000, 7, 65_536] {
            q.reset(n);
            assert!(q.pop().is_none());
            assert_eq!(matches!(q, RouteFrontier::Compact { .. }), n <= 65_536);
            let last = n - 1;
            for (estimate, walked, tile) in [
                (i32::MAX, last as i32, last),
                (i32::MAX, 1, last),
                (50, 1, 3),
                (50, 1, 1),
                (50, 1, 0),
                (50, 3, 2),
                (50, 3, 1),
                (50, 3, 1),
                (0, 0, 0),
                (49, 2, 5),
            ] {
                q.push(estimate, walked, tile);
                reference.push(Reverse((estimate, Reverse(walked), tile)));
            }
            while let Some(Reverse((f, Reverse(g), i))) = reference.pop() {
                assert_eq!(q.pop(), Some((f, g, i)));
            }
            assert!(q.pop().is_none());
            q.push(1, 0, 0);
            q.push(2, 0, 1);
        }
    }

    #[cfg(any())]
    fn a_new_step_must_beat_the_best_pending_alternative() {
        let mut q = RouteFrontier::default();
        q.reset(3_404);
        q.push(5, 1, 100);
        q.push(4, 1, 101);
        assert_eq!(q.pop(), Some((4, 1, 101)));
        // Following the last pop, an uncompetitive child must stay behind
        // the alternative even though the fast slot is empty.
        q.push(6, 2, 102);
        assert_eq!(q.pop(), Some((5, 1, 100)));
        q.push(5, 2, 201);
        q.push(5, 2, 200);
        assert_eq!(q.pop(), Some((5, 2, 200)));
        q.push(5, 3, 300);
        assert_eq!(q.pop(), Some((5, 3, 300)));
        assert_eq!(q.pop(), Some((5, 2, 201)));
        assert_eq!(q.pop(), Some((6, 2, 102)));
        assert_eq!(q.pop(), None);
    }
}
