//! Temporary experiment flags for Series 5 Wave 1 hosted screening.
//! Never merged into main.

use super::AdvancedAi;
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) const CDEF_ROUTE: u32 = 1 << 0;
pub(super) const CDEF_WAR: u32 = 1 << 1;
pub(super) const CDEF_BAR: u32 = 1 << 2;
pub(super) const REL_EVANG: u32 = 1 << 3;
pub(super) const REL_MOSQ: u32 = 1 << 4;
pub(super) const COFF_OB: u32 = 1 << 5;

static EXP_MASK: AtomicU32 = AtomicU32::new(0);

#[inline]
pub(super) fn exp_on(bit: u32) -> bool {
    (EXP_MASK.load(Ordering::Relaxed) & bit) != 0
}

impl AdvancedAi {
    /// Set Wave 1 experiment switches from comma-separated `--exp` tags.
    pub fn set_exp_wave1(tags: &str) {
        let mut mask = 0u32;
        for raw in tags.split(',') {
            match raw.trim() {
                "" | "base" => {}
                "cdef_route" => mask |= CDEF_ROUTE,
                "cdef_war" => mask |= CDEF_WAR,
                "cdef_bar" => mask |= CDEF_BAR,
                "rel_evang" => mask |= REL_EVANG,
                "rel_mosq" => mask |= REL_MOSQ,
                "coff_ob" => mask |= COFF_OB,
                other => panic!("unknown --exp tag `{other}`"),
            }
        }
        EXP_MASK.store(mask, Ordering::Relaxed);
    }
}
