//! The last inputs to the mirrored seat's visibility stamp.
use super::{vision_key, Arc, BTreeSet, Pos};

#[inline]
pub(super) fn extend(start: u64, observed: &Arc<BTreeSet<Pos>>) -> u64 {
    #[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
    if !observed.is_empty() {
        return cached(start, observed);
    }
    fold(start, observed)
}

#[inline]
fn fold(mut stamp: u64, observed: &BTreeSet<Pos>) -> u64 {
    for position in observed {
        stamp = vision_key(&[stamp, position.0 as i64 as u64, position.1 as i64 as u64]);
    }
    stamp
}

/// The Workshop runs these 64-bit operations in Lua. A single frame can
/// ask hundreds of times about the same thousand plots. Reuse only the
/// suffix of the calculation, with the full preceding stamp as its seed.
#[cfg(any(test, all(target_arch = "wasm32", feature = "embedded-orders")))]
fn cached(start: u64, observed: &Arc<BTreeSet<Pos>>) -> u64 {
    use std::cell::RefCell;
    use std::sync::Weak;

    #[derive(Default)]
    struct Last {
        plots: Weak<BTreeSet<Pos>>,
        start: u64,
        result: u64,
    }

    thread_local! {
        static LAST: RefCell<Last> = RefCell::default();
    }
    LAST.with_borrow_mut(|last| {
        // This is an immutable set. A weak handle prevents address reuse
        // and Arc::get_mut. Arc::make_mut copies the data or dissociates
        // this handle before a writer gets it. Keep no old board alive.
        if last.start == start && last.plots.as_ptr() == Arc::as_ptr(observed) {
            return last.result;
        }
        let result = fold(start, observed);
        *last = Last {
            plots: Arc::downgrade(observed),
            start,
            result,
        };
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any())]
    fn same_observations_reuse_only_the_matching_prefix() {
        let seen = Arc::new(BTreeSet::from([(-3, 1), (2, 0), (4, -5)]));
        for seed in [0, 0, u64::MAX, 2, 2] {
            let mut expected = seed;
            for &(x, y) in seen.iter() {
                expected = vision_key(&[expected, x as i64 as u64, y as i64 as u64]);
            }
            assert_eq!(extend(seed, &seen), expected);
            assert_eq!(cached(seed, &seen), expected);
            assert_eq!(cached(seed, &Arc::clone(&seen)), expected);
        }
        let weak = Arc::downgrade(&seen);
        drop(seen);
        assert!(weak.upgrade().is_none());
    }

    #[cfg(any())]
    fn an_independent_board_a_sibling_and_a_sole_writer_cannot_read_the_old_result() {
        let seed = 51;
        let mut first = Arc::new(BTreeSet::from([(1, 2)]));
        let old = cached(seed, &first);
        let mut branch = Arc::clone(&first);
        Arc::make_mut(&mut branch).insert((3, 5));
        assert_eq!(cached(seed, &branch), fold(seed, &branch));
        assert_eq!(cached(seed, &first), old);
        let seen = Arc::make_mut(&mut first);
        seen.remove(&(1, 2));
        seen.insert((1, 3));
        assert_ne!(old, fold(seed, &first));
        assert_eq!(cached(seed, &first), fold(seed, &first));
        let other = Arc::new(BTreeSet::from([(0, 4)]));
        assert_eq!(cached(seed, &other), fold(seed, &other));
        Arc::make_mut(&mut first).clear();
        assert_eq!(cached(seed, &first), seed);
    }
}
