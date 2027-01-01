//! Experiment, never merged: what each obstacle costs a Religion seat. Every
//! switch takes one of them away from the seat without bonuses, for nothing.

use std::sync::OnceLock;

/// The obstacles taken away in this process, one bit each, in the order of [`NAMES`].
static TAKEN: OnceLock<u32> = OnceLock::new();

const NAMES: [&str; 10] = [
    "condemn", "heresy", "theo", "spread", "moves", "faith", "home", "gold1", "gold2", "gold3",
];
pub(crate) const CONDEMN: u32 = 1;
pub(crate) const HERESY: u32 = 1 << 1;
pub(crate) const THEO: u32 = 1 << 2;
pub(crate) const SPREAD: u32 = 1 << 3;
pub(crate) const MOVES: u32 = 1 << 4;
pub(crate) const FAITH: u32 = 1 << 5;
pub(crate) const HOME: u32 = 1 << 6;
/// A Golden Age in the Classical era; the Medieval and Renaissance ones are the next two bits.
const GOLD_CLASSICAL: u32 = 1 << 7;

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

    /// Whether `pid` is given the Golden Age of world era `era` for nothing. With
    /// `CIVVIS_EXP_AGES` set, the played game also prints how near it came by itself.
    pub(crate) fn exp_golden_age(&self, pid: usize, era: usize, normal: i64, golden: i64) -> bool {
        static SHOWN: OnceLock<bool> = OnceLock::new();
        let player = &self.players[pid];
        if self.planning_role == super::PlanningRole::Off
            && self.is_handicap_exempt(pid)
            && *SHOWN.get_or_init(|| std::env::var_os("CIVVIS_EXP_AGES").is_some())
        {
            eprintln!(
                "AGE {} {} {era} {} {} {normal} {golden} {} {}",
                self.seed,
                self.turn,
                player.age,
                player.era_score,
                player.dedications.iter().map(|name| name.as_str()).collect::<Vec<_>>().join("+"),
                player.religion.is_some(),
            );
        }
        (1..=3).contains(&era) && self.exp_free(pid, GOLD_CLASSICAL << (era - 1))
    }
}
