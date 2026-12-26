//! EXPERIMENT, NOT FOR MERGE: a census, a game, of the orderings that see a
//! value two chips make differently: a not-a-number, or a zero of each sign.
//!
//! A not-a-number made at run time has its sign bit set on an Intel chip and
//! clear on an Apple one, and `total_cmp` puts the first below every number
//! and the second above. `min` of the two zeros is the negative one on an
//! Apple chip and may be the positive one on an Intel chip, and `total_cmp`
//! puts negative zero below positive.
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;

type Site = (&'static str, u32, &'static str);

thread_local! {
    static CENSUS: RefCell<BTreeMap<Site, u64>> = const { RefCell::new(BTreeMap::new()) };
}

/// Start a game's census on this thread.
pub fn reset() {
    CENSUS.with(|census| census.borrow_mut().clear());
}

/// `file:line kind count`, a line a site and kind seen since [`reset`].
pub fn report() -> Vec<String> {
    CENSUS.with(|census| {
        census
            .borrow()
            .iter()
            .map(|((file, line, kind), n)| format!("{file}:{line} {kind} {n}"))
            .collect()
    })
}

fn note(at: &'static std::panic::Location<'static>, kind: &'static str) {
    CENSUS.with(|census| {
        *census
            .borrow_mut()
            .entry((at.file(), at.line(), kind))
            .or_insert(0) += 1;
    });
}

pub trait ChipCmp {
    fn chip_cmp(&self, other: &Self) -> Ordering;
}

macro_rules! chip {
    ($float:ty) => {
        impl ChipCmp for $float {
            #[track_caller]
            #[inline]
            fn chip_cmp(&self, other: &$float) -> Ordering {
                let (a, b) = (*self, *other);
                if a.is_nan() || b.is_nan() {
                    let set = (a.is_nan() && a.is_sign_negative())
                        || (b.is_nan() && b.is_sign_negative());
                    let at = std::panic::Location::caller();
                    note(
                        at,
                        if set {
                            "nan-sign-set"
                        } else {
                            "nan-sign-clear"
                        },
                    );
                } else if a == 0.0 && b == 0.0 && a.is_sign_negative() != b.is_sign_negative() {
                    note(std::panic::Location::caller(), "zeros-of-each-sign");
                }
                a.total_cmp(&b)
            }
        }
    };
}
chip!(f64);
chip!(f32);
