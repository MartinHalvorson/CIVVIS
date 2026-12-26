//! SCRATCH, NOT FOR MERGE: a census of the orderings that see a value two
//! chips make differently — a not-a-number, or a zero of each sign.
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Mutex;

type Site = (&'static str, u32, &'static str);
pub static CENSUS: Mutex<BTreeMap<Site, u64>> = Mutex::new(BTreeMap::new());

fn note(at: &'static std::panic::Location<'static>, kind: &'static str) {
    *CENSUS
        .lock()
        .expect("census")
        .entry((at.file(), at.line(), kind))
        .or_insert(0) += 1;
}

pub fn report() -> String {
    CENSUS
        .lock()
        .expect("census")
        .iter()
        .map(|((file, line, kind), n)| format!("{n}\t{kind}\t{file}:{line}\n"))
        .collect()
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
                    let fresh = (a.is_nan() && a.is_sign_negative())
                        || (b.is_nan() && b.is_sign_negative());
                    note(
                        std::panic::Location::caller(),
                        if fresh { "nan, sign set" } else { "nan, sign clear" },
                    );
                } else if a == 0.0 && b == 0.0 && a.is_sign_negative() != b.is_sign_negative() {
                    note(std::panic::Location::caller(), "zeros of each sign");
                }
                a.total_cmp(&b)
            }
        }
    };
}
chip!(f64);
chip!(f32);
