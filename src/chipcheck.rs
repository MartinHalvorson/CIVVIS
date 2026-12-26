//! SCRATCH, NOT FOR MERGE: two run-time switches that tell apart the two
//! things a build for another chip changes, and a census of the orderings
//! that see a value the chips make differently.
//!
//! `gene_screen --chip-libm`: the platform's math calls go through the `libm` crate,
//! which computes the same bits on every target.
//! `gene_screen --chip-canon`: `total_cmp` sees one not-a-number and one zero.
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// Set by `gene_screen --chip-libm` and `--chip-canon`.
pub static LIBM: AtomicBool = AtomicBool::new(false);
pub static CANON: AtomicBool = AtomicBool::new(false);
#[inline]
pub fn libm_on() -> bool {
    LIBM.load(AtomicOrdering::Relaxed)
}
#[inline]
pub fn canon_on() -> bool {
    CANON.load(AtomicOrdering::Relaxed)
}

type Site = (&'static str, u32, &'static str);
thread_local! {
    static CENSUS: RefCell<BTreeMap<Site, u64>> = const { RefCell::new(BTreeMap::new()) };
}
pub fn reset() {
    CENSUS.with(|census| census.borrow_mut().clear());
}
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
                let (mut a, mut b) = (*self, *other);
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
                if canon_on() {
                    a = if a.is_nan() { <$float>::NAN } else { a + 0.0 };
                    b = if b.is_nan() { <$float>::NAN } else { b + 0.0 };
                }
                a.total_cmp(&b)
            }
        }
    };
}
chip!(f64);
chip!(f32);

pub trait PlatMath: Sized {
    fn pm_exp(self) -> Self;
    fn pm_ln(self) -> Self;
    fn pm_log10(self) -> Self;
    fn pm_powf(self, e: Self) -> Self;
    fn pm_sin(self) -> Self;
    fn pm_cos(self) -> Self;
    fn pm_acos(self) -> Self;
}
macro_rules! plat {
    ($float:ty, $exp:ident, $ln:ident, $log10:ident, $pow:ident, $sin:ident, $cos:ident, $acos:ident) => {
        impl PlatMath for $float {
            #[inline]
            fn pm_exp(self) -> $float {
                if libm_on() {
                    libm::$exp(self)
                } else {
                    self.exp()
                }
            }
            #[inline]
            fn pm_ln(self) -> $float {
                if libm_on() {
                    libm::$ln(self)
                } else {
                    self.ln()
                }
            }
            #[inline]
            fn pm_log10(self) -> $float {
                if libm_on() {
                    libm::$log10(self)
                } else {
                    self.log10()
                }
            }
            #[inline]
            fn pm_powf(self, e: $float) -> $float {
                if libm_on() {
                    libm::$pow(self, e)
                } else {
                    self.powf(e)
                }
            }
            #[inline]
            fn pm_sin(self) -> $float {
                if libm_on() {
                    libm::$sin(self)
                } else {
                    self.sin()
                }
            }
            #[inline]
            fn pm_cos(self) -> $float {
                if libm_on() {
                    libm::$cos(self)
                } else {
                    self.cos()
                }
            }
            #[inline]
            fn pm_acos(self) -> $float {
                if libm_on() {
                    libm::$acos(self)
                } else {
                    self.acos()
                }
            }
        }
    };
}
plat!(f64, exp, log, log10, pow, sin, cos, acos);
plat!(f32, expf, logf, log10f, powf, sinf, cosf, acosf);
