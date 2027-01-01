//! Experiment, never merged: what each obstacle costs a Religion seat. Every
//! switch takes one of them away from the seat without bonuses, for nothing.

use std::sync::OnceLock;

/// The obstacles taken away in this process, one bit each, in the order of [`NAMES`].
static TAKEN: OnceLock<u32> = OnceLock::new();

const NAMES: [&str; 7] = [
    "condemn", "heresy", "theo", "spread", "moves", "faith", "home",
];
pub(crate) const CONDEMN: u32 = 1;
pub(crate) const HERESY: u32 = 1 << 1;
pub(crate) const THEO: u32 = 1 << 2;
pub(crate) const SPREAD: u32 = 1 << 3;
pub(crate) const MOVES: u32 = 1 << 4;
pub(crate) const FAITH: u32 = 1 << 5;
pub(crate) const HOME: u32 = 1 << 6;

/// Take away every obstacle named in `list`, commas between them.
pub fn take_away(list: &str) -> Result<(), String> {
    let mut bits = 0;
    for name in list.split(',').filter(|name| !name.is_empty()) {
        let at = NAMES.iter().position(|known| *known == name);
        bits |= 1 << at.ok_or_else(|| format!("no obstacle is called {name:?}: {NAMES:?}"))?;
    }
    TAKEN.set(bits).map_err(|_| "set twice".to_string())
}

impl super::Game {
    /// Whether `obstacle` is gone for `pid`.
    #[inline]
    pub(crate) fn exp_free(&self, pid: usize, obstacle: u32) -> bool {
        TAKEN.get().is_some_and(|bits| bits & obstacle != 0) && self.is_handicap_exempt(pid)
    }
}
