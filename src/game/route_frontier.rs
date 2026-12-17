//! Heap ordering for unit routes. Lowest estimated total first, then
//! greatest distance already walked, then smallest tile index. TileGrid
//! stores positions in order, including on maps that wrap.
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const COMPACT_BUCKETS: usize = 32;

pub(super) struct CompactRouteFrontier {
    // A step toward the goal often has the same estimate as its
    // parent and a longer walk than every queued alternative. If it
    // ranks first, keep it ready for the next pop, saving two sifts.
    // When present, first must rank at least as high as every backed entry.
    first: Option<Reverse<u64>>,
    /// Minimum `estimate` mapped to `buckets[0]`, or `-1` before the first push.
    base_f: i32,
    /// Bit `b` is set iff `buckets[b]` is non-empty.
    bucket_mask: u32,
    /// Per-estimate 32-bit heaps packing `(!(traveled as u16) << 16) | index`.
    buckets: Box<[BinaryHeap<Reverse<u32>>; COMPACT_BUCKETS]>,
    /// Fallback heap for estimates outside `[base_f, base_f + COMPACT_BUCKETS)`.
    overflow: BinaryHeap<Reverse<u64>>,
}

impl Default for CompactRouteFrontier {
    fn default() -> Self {
        Self {
            first: None,
            base_f: -1,
            bucket_mask: 0,
            buckets: Box::new(std::array::from_fn(|_| BinaryHeap::new())),
            overflow: BinaryHeap::new(),
        }
    }
}

impl CompactRouteFrontier {
    #[inline]
    fn push_backed(&mut self, key: u64) {
        let est = (key >> 32) as i32;
        if let Some(diff) = est.checked_sub(self.base_f) {
            if (0..COMPACT_BUCKETS as i32).contains(&diff) {
                let b = diff as usize;
                self.buckets[b].push(Reverse(key as u32));
                self.bucket_mask |= 1u32 << b;
                return;
            }
        }
        self.overflow.push(Reverse(key));
    }

    #[inline]
    fn peek_backed(&self) -> Option<u64> {
        let bucket_key = if self.bucket_mask != 0 {
            let b = self.bucket_mask.trailing_zeros() as usize;
            let Reverse(sub) = *self.buckets[b].peek()?;
            Some((((self.base_f + b as i32) as u64) << 32) | u64::from(sub))
        } else {
            None
        };
        if self.overflow.is_empty() {
            return bucket_key;
        }
        let overflow_key = self.overflow.peek().map(|&Reverse(k)| k);
        match (bucket_key, overflow_key) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, b) => b,
        }
    }

    #[inline]
    pub(super) fn reset(&mut self) {
        self.first = None;
        self.base_f = -1;
        let mut mask = self.bucket_mask;
        self.bucket_mask = 0;
        while mask != 0 {
            let b = mask.trailing_zeros() as usize;
            self.buckets[b].clear();
            mask &= mask - 1;
        }
        if !self.overflow.is_empty() {
            self.overflow.clear();
        }
    }

    #[inline]
    pub(super) fn push(&mut self, estimate: i32, traveled: i32, index: usize) {
        debug_assert!(estimate >= 0 && traveled >= 0);
        debug_assert!(u16::try_from(index).is_ok() && u16::try_from(traveled).is_ok());
        if self.base_f < 0 {
            self.base_f = estimate;
        }
        let key = ((estimate as u64) << 32) | (u64::from(!(traveled as u16)) << 16) | index as u64;
        match self.first {
            Some(Reverse(ref mut top)) if key < *top => {
                let old = std::mem::replace(top, key);
                self.push_backed(old);
            }
            None if (self.bucket_mask == 0 && self.overflow.is_empty())
                || self.peek_backed().is_none_or(|best| key < best) =>
            {
                self.first = Some(Reverse(key));
            }
            _ => {
                self.push_backed(key);
            }
        }
    }

    /// Push a successor of a node just popped with `(popped_f, popped_g)` and
    /// `traveled == popped_g + 1`. Because every entry still in the backed
    /// heaps has `(f', !g') >= (popped_f, !popped_g)`, any successor with
    /// `estimate == popped_f` strictly beats every backed entry without
    /// peeking them.
    #[inline]
    pub(super) fn push_after_pop(
        &mut self,
        popped_f: i32,
        estimate: i32,
        traveled: i32,
        index: usize,
    ) {
        debug_assert!(estimate >= 0 && traveled >= 0);
        debug_assert!(u16::try_from(index).is_ok() && u16::try_from(traveled).is_ok());
        if self.base_f < 0 {
            self.base_f = estimate;
        }
        let key = ((estimate as u64) << 32) | (u64::from(!(traveled as u16)) << 16) | index as u64;
        match self.first {
            Some(Reverse(ref mut top)) if key < *top => {
                let old = std::mem::replace(top, key);
                self.push_backed(old);
            }
            None if estimate == popped_f => {
                debug_assert!(self.peek_backed().is_none_or(|best| key < best));
                self.first = Some(Reverse(key));
            }
            None if (self.bucket_mask == 0 && self.overflow.is_empty())
                || self.peek_backed().is_none_or(|best| key < best) =>
            {
                self.first = Some(Reverse(key));
            }
            _ => {
                self.push_backed(key);
            }
        }
    }

    #[inline]
    pub(super) fn pop(&mut self) -> Option<(i32, i32, usize)> {
        if let Some(Reverse(key)) = self.first.take() {
            return Some((
                (key >> 32) as i32,
                i32::from(!((key >> 16) as u16)),
                key as u16 as usize,
            ));
        }
        if self.overflow.is_empty() {
            if self.bucket_mask == 0 {
                return None;
            }
            let b = self.bucket_mask.trailing_zeros() as usize;
            let Reverse(sub) = self.buckets[b].pop()?;
            if self.buckets[b].is_empty() {
                self.bucket_mask &= !(1u32 << b);
            }
            return Some((
                self.base_f + b as i32,
                i32::from(!((sub >> 16) as u16)),
                sub as u16 as usize,
            ));
        }
        let use_bucket = if self.bucket_mask != 0 {
            let b = self.bucket_mask.trailing_zeros() as usize;
            let Reverse(sub) = *self.buckets[b].peek().unwrap();
            let b_key = (((self.base_f + b as i32) as u64) << 32) | u64::from(sub);
            self.overflow.peek().is_none_or(|&Reverse(ov)| b_key <= ov)
        } else {
            false
        };
        if use_bucket {
            let b = self.bucket_mask.trailing_zeros() as usize;
            let Reverse(sub) = self.buckets[b].pop()?;
            if self.buckets[b].is_empty() {
                self.bucket_mask &= !(1u32 << b);
            }
            Some((
                self.base_f + b as i32,
                i32::from(!((sub >> 16) as u16)),
                sub as u16 as usize,
            ))
        } else {
            let Reverse(key) = self.overflow.pop()?;
            Some((
                (key >> 32) as i32,
                i32::from(!((key >> 16) as u16)),
                key as u16 as usize,
            ))
        }
    }
}

pub(super) enum RouteFrontier {
    Compact(CompactRouteFrontier),
    Wide(BinaryHeap<Reverse<u128>>),
}

impl Default for RouteFrontier {
    fn default() -> Self {
        Self::Compact(CompactRouteFrontier::default())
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
            Self::Compact(c) if compact => c.reset(),
            Self::Wide(h) if !compact => h.clear(),
            _ if compact => *self = Self::default(),
            _ => *self = Self::Wide(BinaryHeap::new()),
        }
    }

    #[inline]
    pub(super) fn push(&mut self, estimate: i32, traveled: i32, index: usize) {
        debug_assert!(estimate >= 0 && traveled >= 0);
        match self {
            Self::Compact(c) => c.push(estimate, traveled, index),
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
            Self::Compact(c) => c.pop(),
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

    #[test]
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

    #[test]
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
