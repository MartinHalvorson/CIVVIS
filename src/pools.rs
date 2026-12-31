//! The browser build's allocator: a small block comes off a free list kept
//! for its size, and goes back onto it.
//!
//! Every native binary allocates through mimalloc (`lib.rs`), which has no
//! wasm32 target, so the browser build was left on the allocator Rust gives
//! that target, `dlmalloc`. It is a careful general allocator and pays for
//! it on every call: a profile of 140 debugger turns on a published build
//! put 5.5% of all samples in its `malloc` and `free` alone. The engine
//! clones boards to think and builds a JSON document for every frame, so
//! nearly all of what it asks for is small and is given back soon.
//!
//! Here a block of up to [`LARGEST`] bytes is one pop from the list for its
//! size and freeing it is one push. Lists are fed from slabs taken from the
//! allocator underneath; a pooled block is never handed back to it, only
//! reused, for its own size or cut up for a smaller one. A block of up to
//! [`LARGEST_SHELVED`] bytes comes from the allocator underneath, but once
//! freed it waits on a shelf for the next one of about its size. Anything
//! larger, or aligned past [`STEP`], goes to the allocator underneath as before.
//!
//! One thread only. The browser build has one, and that is the only place
//! this is the global allocator (`lib.rs`); the type is not `Sync` anywhere
//! else.

use std::alloc::{GlobalAlloc, Layout};
use std::cell::UnsafeCell;
use std::ptr;

/// Sizes are rounded up to a multiple of this. It is also the alignment of
/// every pooled block.
const STEP: usize = 16;
/// The Workshop mod's planner. Lua takes four bytes for each byte this memory
/// ever grew to, and a rival keeps its own for the whole game, so there room
/// counts for more than a few calls. See `lib.rs` for the browser's side.
const IN_LUA: bool = cfg!(feature = "embedded-orders");
/// The largest block a pool serves. A pooled block is never joined to its
/// neighbours, so one of the wrong size stays idle: with 2,048 a recorded game
/// had 2.5 MB of its 5.75 MB of slabs idle, most of it left by the rules as
/// they were read. At 256 bytes the pools still answer twelve requests of thirteen.
const LARGEST: usize = if IN_LUA { 256 } else { 2048 };
const POOLS: usize = LARGEST / STEP;
/// What the allocator underneath is asked for when a list is empty and the
/// slab in hand cannot fit the block.
const SLAB: usize = if IN_LUA { 64 * 1024 } else { 256 * 1024 };

/// The largest block that waits on a shelf. The engine wipes and fills tables of
/// a few thousand bytes all through a turn, and what was left of `dlmalloc` was
/// still 1% of a late turn (a profile of 2026-12-31). None in the mod, where a
/// block that waits costs four times its size.
const LARGEST_SHELVED: usize = if IN_LUA { LARGEST } else { 64 * 1024 };
/// Four sizes for every doubling from [`LARGEST`]: a block is at most a quarter
/// larger than what was asked for.
const SHELVES: usize = 4 * (LARGEST_SHELVED / LARGEST).ilog2() as usize;
/// The alignment of every block on a shelf: what `dlmalloc` gives without extra work.
const SHELF_ALIGN: usize = 8;
/// What may wait on all shelves together. More goes back to the allocator
/// underneath, which can join it to its neighbours.
const SHELF_ROOM: usize = 4 * 1024 * 1024;

struct Lists {
    /// The first free block of each size; a free block's first word is the
    /// next one.
    free: [*mut u8; POOLS],
    /// The same for the blocks on each shelf.
    shelved: [*mut u8; SHELVES],
    /// The bytes of all blocks on the shelves.
    waiting: usize,
    /// The part of the newest slab nothing has been cut from yet.
    next: *mut u8,
    left: usize,
}

/// An allocator that pools small blocks over the allocator `under` it.
pub struct Pooled<A> {
    lists: UnsafeCell<Lists>,
    under: A,
}

// SAFETY: sound only where there is one thread, which is what this is gated
// to: wasm32 without the threads proposal. Everywhere else the raw pointers
// inside keep the type `!Sync`, and it cannot be a `static`.
#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
unsafe impl<A: Sync> Sync for Pooled<A> {}

impl<A: GlobalAlloc> Pooled<A> {
    pub const fn new(under: A) -> Pooled<A> {
        Pooled {
            lists: UnsafeCell::new(Lists {
                free: [ptr::null_mut(); POOLS],
                shelved: [ptr::null_mut(); SHELVES],
                waiting: 0,
                next: ptr::null_mut(),
                left: 0,
            }),
            under,
        }
    }

    /// Which list serves this layout, if one does.
    #[inline]
    fn pool(layout: Layout) -> Option<usize> {
        (layout.size() <= LARGEST && layout.align() <= STEP)
            .then(|| (layout.size().max(1) - 1) / STEP)
    }

    /// Which shelf serves this layout, which no pool does, if one does. In the
    /// mod none ever does.
    #[inline]
    #[allow(clippy::impossible_comparisons)]
    fn shelf(layout: Layout) -> Option<usize> {
        let size = layout.size();
        let fits = size > LARGEST && size <= LARGEST_SHELVED && layout.align() <= SHELF_ALIGN;
        fits.then(|| {
            let doubling = (size - 1).ilog2();
            let quarter = ((size - 1) >> (doubling - 2)) & 3;
            4 * (doubling - LARGEST.ilog2()) as usize + quarter
        })
    }

    /// What every block of this shelf was asked for with.
    #[inline]
    fn on_shelf(shelf: usize) -> Layout {
        let size = (5 + shelf % 4) << (LARGEST.ilog2() as usize - 2 + shelf / 4);
        // SAFETY: a power of two, and far from overflowing.
        unsafe { Layout::from_size_align_unchecked(size, SHELF_ALIGN) }
    }

    /// A block that waits on this shelf, or null.
    #[inline]
    unsafe fn off_shelf(&self, shelf: usize) -> *mut u8 {
        let lists = &mut *self.lists.get();
        let block = lists.shelved[shelf];
        if !block.is_null() {
            lists.shelved[shelf] = block.cast::<*mut u8>().read();
            lists.waiting -= Self::on_shelf(shelf).size();
        }
        block
    }

    /// A block no pool serves.
    #[inline(never)]
    unsafe fn alloc_large(&self, layout: Layout) -> *mut u8 {
        let Some(shelf) = Self::shelf(layout) else {
            return self.under.alloc(layout);
        };
        let block = self.off_shelf(shelf);
        if block.is_null() {
            return self.under.alloc(Self::on_shelf(shelf));
        }
        block
    }

    #[inline(never)]
    unsafe fn dealloc_large(&self, block: *mut u8, layout: Layout) {
        let Some(shelf) = Self::shelf(layout) else {
            return self.under.dealloc(block, layout);
        };
        let lists = &mut *self.lists.get();
        let kept = Self::on_shelf(shelf);
        if lists.waiting + kept.size() > SHELF_ROOM {
            return self.under.dealloc(block, kept);
        }
        block.cast::<*mut u8>().write(lists.shelved[shelf]);
        lists.shelved[shelf] = block;
        lists.waiting += kept.size();
    }

    /// A new block of `size` bytes, a multiple of [`STEP`]. It is cut from the
    /// slab in hand, or else from the smallest larger block that nobody uses,
    /// before a new slab is asked for: what a program once needed in one size
    /// it may never need again. A long game in the Workshop mod had 5.6 MB of
    /// its 12.8 MB of slabs on lists nobody asked. Whatever is left of a slab
    /// too short for a block is let go: at most one block's worth in each.
    #[cold]
    unsafe fn cut(&self, lists: &mut Lists, size: usize) -> *mut u8 {
        if lists.left < size {
            // The list of `size` itself is the one before these. The rest of a
            // block from the list at `spare` belongs on the list at `spare`.
            let larger = &mut lists.free[size / STEP..];
            if let Some(spare) = larger.iter().position(|block| !block.is_null()) {
                let block = larger[spare];
                larger[spare] = block.cast::<*mut u8>().read();
                let rest = block.add(size);
                rest.cast::<*mut u8>().write(lists.free[spare]);
                lists.free[spare] = rest;
                return block;
            }
            let slab = self
                .under
                .alloc(Layout::from_size_align_unchecked(SLAB, STEP));
            if slab.is_null() {
                return slab;
            }
            lists.next = slab;
            lists.left = SLAB;
        }
        let block = lists.next;
        lists.next = block.add(size);
        lists.left -= size;
        block
    }
}

// SAFETY: a pooled block is at least the size asked for, aligned to `STEP`
// (slabs are, and every block is cut at a multiple of it), and on no list
// while it is out. `dealloc` and `realloc` are told the layout the block was
// made with, which names the list it belongs to. A block for a shelf is asked
// of `under`, and given back to it, with that shelf's one layout, which is at
// least the size asked for. Everything else is passed to `under` unchanged.
unsafe impl<A: GlobalAlloc> GlobalAlloc for Pooled<A> {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some(pool) = Self::pool(layout) else {
            return self.alloc_large(layout);
        };
        let lists = &mut *self.lists.get();
        let block = lists.free[pool];
        if block.is_null() {
            return self.cut(lists, (pool + 1) * STEP);
        }
        lists.free[pool] = block.cast::<*mut u8>().read();
        block
    }

    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let Some(pool) = Self::pool(layout) else {
            return self.dealloc_large(block, layout);
        };
        let lists = &mut *self.lists.get();
        block.cast::<*mut u8>().write(lists.free[pool]);
        lists.free[pool] = block;
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let block = if Self::pool(layout).is_some() {
            self.alloc(layout)
        } else {
            // Memory `under` has never given out is zero already, and it knows.
            let Some(shelf) = Self::shelf(layout) else {
                return self.under.alloc_zeroed(layout);
            };
            let block = self.off_shelf(shelf);
            if block.is_null() {
                return self.under.alloc_zeroed(Self::on_shelf(shelf));
            }
            block
        };
        if !block.is_null() {
            // A block off a list holds whatever its last owner left.
            ptr::write_bytes(block, 0, layout.size());
        }
        block
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let wanted = Layout::from_size_align_unchecked(new_size, layout.align());
        let stays = match (Self::pool(layout), Self::pool(wanted)) {
            // The block already is the size its new length rounds up to.
            (Some(old), Some(new)) => old == new,
            (None, None) => match (Self::shelf(layout), Self::shelf(wanted)) {
                (Some(old), Some(new)) if old == new => true,
                // Large stays large: the allocator underneath may grow it in place.
                (old, new) => {
                    let layout = old.map_or(layout, Self::on_shelf);
                    let size = new.map_or(new_size, |new| Self::on_shelf(new).size());
                    return self.under.realloc(block, layout, size);
                }
            },
            _ => false,
        };
        if stays {
            return block;
        }
        let moved = self.alloc(wanted);
        if !moved.is_null() {
            ptr::copy_nonoverlapping(block, moved, layout.size().min(new_size));
            self.dealloc(block, layout);
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::System;

    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 8).unwrap()
    }

    /// A block's contents: one byte value all the way through.
    unsafe fn fill(block: *mut u8, size: usize, with: u8) {
        ptr::write_bytes(block, with, size);
    }

    unsafe fn holds(block: *mut u8, size: usize, with: u8) -> bool {
        std::slice::from_raw_parts(block, size)
            .iter()
            .all(|byte| *byte == with)
    }

    #[test]
    fn a_freed_block_is_the_next_one_of_its_size() {
        let pools = Pooled::new(System);
        unsafe {
            let first = pools.alloc(layout(40));
            let other = pools.alloc(layout(40));
            assert_ne!(first, other);
            pools.dealloc(first, layout(40));
            // 33 to 48 bytes are one size here.
            assert_eq!(pools.alloc(layout(33)), first);
            // And no other size is.
            let small = pools.alloc(layout(32));
            let large = pools.alloc(layout(49));
            assert!(small != first && large != first && small != other && large != other);
            pools.dealloc(other, layout(40));
            pools.dealloc(first, layout(33));
            // Last freed, first reused.
            assert_eq!(pools.alloc(layout(48)), first);
            assert_eq!(pools.alloc(layout(48)), other);
        }
    }

    #[test]
    fn blocks_out_at_once_never_share_a_byte() {
        let pools = Pooled::new(System);
        let sizes = [
            1, 7, 16, 17, 100, 640, 2047, 2048, 2049, 5000, 65_536, 65_537,
        ];
        unsafe {
            let mut out: Vec<(*mut u8, usize, u8)> = Vec::new();
            // Enough of them to run through several slabs.
            for round in 0..400usize {
                let size = sizes[round % sizes.len()];
                let with = (round % 251) as u8;
                let block = pools.alloc(layout(size));
                assert!(!block.is_null());
                assert_eq!(block as usize % 8, 0);
                if size <= LARGEST {
                    assert_eq!(block as usize % STEP, 0, "a pooled block of {size}");
                }
                fill(block, size, with);
                out.push((block, size, with));
                // Give every third one back as it goes, so lists are in use too.
                if round % 3 == 2 {
                    let (block, size, with) = out.swap_remove(round % out.len());
                    assert!(
                        holds(block, size, with),
                        "a block of {size} was written over"
                    );
                    pools.dealloc(block, layout(size));
                }
            }
            for (block, size, with) in out {
                assert!(
                    holds(block, size, with),
                    "a block of {size} was written over"
                );
                pools.dealloc(block, layout(size));
            }
        }
    }

    /// Counts the slabs it is asked for.
    #[derive(Default)]
    struct Counted(std::cell::Cell<usize>);

    unsafe impl GlobalAlloc for Counted {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            self.0.set(self.0.get() + 1);
            System.alloc(layout)
        }
        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            System.dealloc(block, layout);
        }
    }

    #[test]
    fn a_larger_block_nobody_uses_is_cut_up_before_a_new_slab_is_asked_for() {
        let pools = Pooled::new(Counted::default());
        let slabs = || pools.under.0.get();
        unsafe {
            // One slab to its last byte, and all of it given back.
            let large: Vec<_> = (0..SLAB / LARGEST)
                .map(|_| pools.alloc(layout(LARGEST)))
                .collect();
            for &block in &large {
                pools.dealloc(block, layout(LARGEST));
            }
            assert_eq!(slabs(), 1);
            // It holds as many bytes of other sizes, the last scrap included.
            let sizes = [48, 640, 16, 1344];
            assert_eq!(sizes.iter().sum::<usize>(), LARGEST);
            let mut out: Vec<(*mut u8, usize, u8)> = Vec::new();
            for round in 0..large.len() {
                for (index, size) in sizes.into_iter().enumerate() {
                    let block = pools.alloc(layout(size));
                    assert_eq!(block as usize % STEP, 0);
                    let with = (round * 5 + index) as u8;
                    fill(block, size, with);
                    out.push((block, size, with));
                }
            }
            assert_eq!(slabs(), 1);
            for &(block, size, with) in &out {
                assert!(holds(block, size, with), "a block of {size}");
            }
            // The next one needs a slab.
            pools.alloc(layout(16));
            assert_eq!(slabs(), 2);
            // A smaller block never serves a larger size.
            let (block, size, _) = out[0];
            pools.dealloc(block, layout(size));
            let left = SLAB - 16;
            for _ in 0..left / LARGEST {
                assert_ne!(pools.alloc(layout(LARGEST)), block);
            }
            assert_eq!(slabs(), 2);
            assert_ne!(pools.alloc(layout(LARGEST)), block);
            assert_eq!(slabs(), 3);
        }
    }

    #[test]
    fn a_zeroed_block_is_zero_whatever_was_there() {
        let pools = Pooled::new(System);
        unsafe {
            for size in [24, 2048, 4096, 70_000] {
                let block = pools.alloc(layout(size));
                fill(block, size, 0xAB);
                pools.dealloc(block, layout(size));
                let again = pools.alloc_zeroed(layout(size));
                assert!(holds(again, size, 0), "{size} bytes asked for zeroed");
                pools.dealloc(again, layout(size));
            }
        }
    }

    #[test]
    fn a_block_keeps_what_it_held_when_it_changes_size() {
        let pools = Pooled::new(System);
        unsafe {
            // Within one size the block stays where it is.
            let block = pools.alloc(layout(33));
            fill(block, 33, 7);
            let same = pools.realloc(block, layout(33), 48);
            assert_eq!(same, block);
            assert!(holds(same, 33, 7));
            // Up through the sizes, past the pools, and back down again.
            let mut at = same;
            let mut size = 48;
            fill(at, size, 9);
            for next in [
                49, 600, 2048, 2049, 2560, 5000, 70_000, 90_000, 3000, 2048, 500, 16, 1,
            ] {
                let moved = pools.realloc(at, layout(size), next);
                assert!(!moved.is_null());
                assert!(holds(moved, size.min(next), 9), "{size} to {next}");
                fill(moved, next, 9);
                at = moved;
                size = next;
            }
            pools.dealloc(at, layout(size));
        }
    }

    #[test]
    fn what_a_pool_cannot_align_is_left_to_the_allocator_underneath() {
        let pools = Pooled::new(System);
        let wide = Layout::from_size_align(64, 64).unwrap();
        assert_eq!(Pooled::<System>::pool(wide), None);
        assert_eq!(Pooled::<System>::pool(layout(LARGEST + 1)), None);
        assert_eq!(Pooled::<System>::pool(layout(LARGEST)), Some(POOLS - 1));
        assert_eq!(Pooled::<System>::pool(layout(1)), Some(0));
        assert_eq!(Pooled::<System>::pool(layout(STEP)), Some(0));
        assert_eq!(Pooled::<System>::pool(layout(STEP + 1)), Some(1));
        unsafe {
            let block = pools.alloc(wide);
            assert_eq!(block as usize % 64, 0);
            fill(block, 64, 3);
            let grown = pools.realloc(block, wide, 128);
            assert_eq!(grown as usize % 64, 0);
            assert!(holds(grown, 64, 3));
            pools.dealloc(grown, Layout::from_size_align(128, 64).unwrap());
        }
    }

    #[cfg(not(feature = "embedded-orders"))]
    #[test]
    fn a_shelf_holds_what_is_a_quarter_larger_at_most() {
        let shelf = |size| Pooled::<System>::shelf(layout(size));
        let room = |shelf| Pooled::<System>::on_shelf(shelf).size();
        assert_eq!((shelf(LARGEST), shelf(LARGEST_SHELVED + 1)), (None, None));
        assert_eq!(shelf(LARGEST + 1), Some(0));
        assert_eq!(shelf(LARGEST_SHELVED), Some(SHELVES - 1));
        assert_eq!(room(SHELVES - 1), LARGEST_SHELVED);
        for size in LARGEST + 1..=LARGEST_SHELVED {
            let at = shelf(size).unwrap();
            assert!(room(at) >= size && room(at) * 4 <= size * 5, "{size}");
            assert!(at == 0 || room(at - 1) < size, "{size}");
        }
        // Wider than a shelf is aligned: not for a shelf.
        let wide = Layout::from_size_align(4096, 16).unwrap();
        assert_eq!(Pooled::<System>::shelf(wide), None);
    }

    #[cfg(not(feature = "embedded-orders"))]
    #[test]
    fn a_large_block_waits_for_the_next_one_of_its_size_while_there_is_room() {
        let pools = Pooled::new(Counted::default());
        let asked = || pools.under.0.get();
        let waiting = || unsafe { (*pools.lists.get()).waiting };
        unsafe {
            let first = pools.alloc(layout(5000));
            assert_eq!((asked(), waiting()), (1, 0));
            pools.dealloc(first, layout(5000));
            assert_eq!(waiting(), 5120);
            // 4,097 to 5,120 bytes are one size here, and the next one is another.
            let next = pools.alloc(layout(5121));
            assert_ne!(next, first);
            assert_eq!(pools.alloc(layout(4097)), first);
            assert_eq!((asked(), waiting()), (2, 0));
            pools.dealloc(first, layout(4097));
            pools.dealloc(next, layout(5121));

            // Only so much waits; the rest is given back, and all of it is asked for again.
            let many = 2 * SHELF_ROOM / LARGEST_SHELVED;
            let round = || {
                let out: Vec<_> = (0..many)
                    .map(|_| pools.alloc(layout(LARGEST_SHELVED)))
                    .collect();
                for (at, &block) in out.iter().enumerate() {
                    fill(block, LARGEST_SHELVED, at as u8);
                }
                for (at, &block) in out.iter().enumerate() {
                    assert!(holds(block, LARGEST_SHELVED, at as u8));
                    pools.dealloc(block, layout(LARGEST_SHELVED));
                }
            };
            round();
            assert_eq!(asked(), 2 + many);
            assert!(waiting() <= SHELF_ROOM && waiting() + LARGEST_SHELVED > SHELF_ROOM);
            let kept = (waiting() - 5120 - 6144) / LARGEST_SHELVED;
            round();
            assert_eq!(asked(), 2 + many + (many - kept));
        }
    }
}
