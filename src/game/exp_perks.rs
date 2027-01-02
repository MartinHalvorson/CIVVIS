//! Experiment, never merged: what each of Russia's gifts is worth to a Religion
//! seat of any leader. Every switch hands one of them to the seat without
//! bonuses, for nothing.

use std::sync::OnceLock;

/// The gifts handed out in this process, one bit each, in the order of [`NAMES`].
static GIVEN: OnceLock<u32> = OnceLock::new();

const NAMES: [&str; 4] = ["holy", "land", "prophet", "embassy"];
/// The Holy Site costs half, as the Lavra does.
pub(crate) const HOLY: u32 = 1;
/// A new city opens with five more tiles, as in Mother Russia.
pub(crate) const LAND: u32 = 1 << 1;
/// A Great Prophet comes on turn 22 to a seat without one: about Russia's date.
pub(crate) const PROPHET: u32 = 1 << 2;
/// Peter's Grand Embassy, for a seat whose leader has no trade route trait of its own.
pub(crate) const EMBASSY: u32 = 1 << 3;
const PROPHET_TURN: u32 = 22;

/// Hand out every gift named in `list`, commas between them.
pub fn hand_out(list: &str) -> Result<(), String> {
    let mut bits = 0;
    for name in list.split(',').filter(|name| !name.is_empty()) {
        let at = NAMES.iter().position(|known| *known == name);
        bits |= 1 << at.ok_or_else(|| format!("no gift is called {name:?}: {NAMES:?}"))?;
    }
    GIVEN.set(bits).map_err(|_| "set twice".to_string())
}

impl super::Game {
    /// Whether `pid` has `gift`.
    #[inline]
    pub(crate) fn exp_perk(&self, pid: usize, gift: u32) -> bool {
        GIVEN.get().is_some_and(|bits| bits & gift != 0) && self.is_handicap_exempt(pid)
    }

    /// The Prophet of `PROPHET`, in the played game alone.
    pub(super) fn exp_send_prophet(&mut self, pid: usize) {
        if self.planning_role == super::PlanningRole::Off
            && self.turn as u32 == PROPHET_TURN
            && self.exp_perk(pid, PROPHET)
            && self.players[pid].religion.is_none()
            && !self.players[pid].prophet_pending
            && !self.leader_never_attracts(pid, "prophet")
            && self.religions_founded() < self.max_religions()
        {
            self.grant_great_prophet(pid);
        }
    }
}
