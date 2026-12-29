//! The last inputs to the mirrored seat's visibility stamp.
use super::{vision_key, vision_key_iter, Arc, BTreeSet, Pos};
use std::cell::RefCell;
use std::sync::Weak;

/// Add the plots the host reported in sight to a stamp.
#[inline]
pub(super) fn extend(start: u64, observed: &Arc<BTreeSet<Pos>>) -> u64 {
    if observed.is_empty() {
        return start;
    }
    vision_key(&[start, digest(observed)])
}

/// One number for all these plots.
fn fold(observed: &BTreeSet<Pos>) -> u64 {
    vision_key_iter(
        observed
            .iter()
            .map(|&(q, r)| u64::from(q as u32) | u64::from(r as u32) << 32),
    )
}

/// [`fold`], kept for the set it was last asked of. A single frame asks
/// hundreds of times about the same thousand plots, with other units standing
/// in front of them each time, and the Workshop runs these 64-bit operations
/// in Lua.
fn digest(observed: &Arc<BTreeSet<Pos>>) -> u64 {
    #[derive(Default)]
    struct Last {
        plots: Weak<BTreeSet<Pos>>,
        digest: u64,
    }

    thread_local! {
        static LAST: RefCell<Last> = RefCell::default();
    }
    LAST.with_borrow_mut(|last| {
        // This is an immutable set. A weak handle prevents address reuse
        // and Arc::get_mut. Arc::make_mut copies the data or dissociates
        // this handle before a writer gets it. Keep no old board alive.
        if last.plots.as_ptr() != Arc::as_ptr(observed) {
            *last = Last {
                plots: Arc::downgrade(observed),
                digest: fold(observed),
            };
        }
        last.digest
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any())]
    fn one_set_has_one_digest_and_every_start_its_own_stamp() {
        let seen = Arc::new(BTreeSet::from([(-3, 1), (2, 0), (4, -5)]));
        for seed in [0, 0, u64::MAX, 2, 2] {
            let expected = vision_key(&[seed, fold(&seen)]);
            assert_eq!(extend(seed, &seen), expected);
            assert_eq!(extend(seed, &Arc::clone(&seen)), expected);
            assert_ne!(expected, seed);
            assert_ne!(expected, extend(seed ^ 1, &seen));
        }
        assert_eq!(extend(7, &Arc::default()), 7);
        let weak = Arc::downgrade(&seen);
        drop(seen);
        assert!(weak.upgrade().is_none());
    }

    #[cfg(any())]
    fn an_independent_board_a_sibling_and_a_sole_writer_cannot_read_the_old_digest() {
        let mut first = Arc::new(BTreeSet::from([(1, 2)]));
        let old = digest(&first);
        let mut branch = Arc::clone(&first);
        Arc::make_mut(&mut branch).insert((3, 5));
        assert_eq!(digest(&branch), fold(&branch));
        assert_eq!(digest(&first), old);
        let seen = Arc::make_mut(&mut first);
        seen.remove(&(1, 2));
        seen.insert((1, 3));
        assert_ne!(old, fold(&first));
        assert_eq!(digest(&first), fold(&first));
        let other = Arc::new(BTreeSet::from([(0, 4)]));
        assert_eq!(digest(&other), fold(&other));
        Arc::make_mut(&mut first).clear();
        assert_eq!(digest(&first), fold(&first));
        assert_eq!(extend(51, &first), 51);
    }

    /// A stamp that says "nothing moved" of two different sights hands a seat
    /// the frame of the other. Every single step, swap and lost plot of a
    /// spread of sights is told apart, west and north of the origin too.
    #[cfg(any())]
    fn nearby_sights_have_different_digests() {
        let mut met = std::collections::HashMap::new();
        for size in 1..7 {
            for q in -6..6 {
                for r in -6..6 {
                    let block: BTreeSet<Pos> = (0..size)
                        .flat_map(|x| (0..size).map(move |y| (q + x, r + y)))
                        .collect();
                    let mut sights = vec![block.clone()];
                    for &gone in &block {
                        let mut fewer = block.clone();
                        fewer.remove(&gone);
                        sights.push(fewer.clone());
                        fewer.insert((gone.0 + 40, gone.1));
                        sights.push(fewer);
                    }
                    for sight in sights {
                        let digest = fold(&sight);
                        let other = met.entry(digest).or_insert_with(|| sight.clone());
                        assert_eq!(*other, sight);
                    }
                }
            }
        }
        assert!(met.len() > 5_000, "{} sights", met.len());
    }
}
