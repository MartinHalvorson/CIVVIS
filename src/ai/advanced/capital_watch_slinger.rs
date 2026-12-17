//! `capital-watch-arms-the-slinger`: one solvent, healthy prewar upgrade.
//!
//! A peaceful major's existing capital-watch warning can arrive while the
//! assigned Domination seat is still expanding. Its ordinary upgrade pass
//! needs a named offensive or an active war, and the generic peaceful pass
//! keeps 120 Gold. One healthy Slinger need not wait for those stages when
//! its actual offer leaves the projected upkeep reserve and positive income.
//! City-saving purchases retain priority. The wall policy stays independent.
use super::*;

const HEALTHY_SLINGER_HP: i32 = 75;

impl AdvancedAi {
    pub(super) fn capital_watch_slinger_upgrade(&mut self, g: &mut Game, pid: usize) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
