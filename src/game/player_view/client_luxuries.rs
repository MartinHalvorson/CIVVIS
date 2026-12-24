//! The Luxuries a seat's client city-states give it.
//!
//! A Suzerain enjoys every Luxury its city-state has connected, and
//! Civilization VI counts them in the seat's own Amenity report. A decision
//! view keeps a foreign city's center tile alone, so the improved tiles they
//! come from were gone from it, and a seat that led a city-state planned on
//! too few Amenities in its cities.

use super::*;

impl Game {
    /// The Luxuries `pid` enjoys on this board that `view`'s tiles cannot
    /// account for, or `None` when there are none.
    pub(super) fn client_luxuries_for(
        &self,
        pid: usize,
        view: &Game,
    ) -> Option<(usize, Arc<BTreeSet<Name>>)> {
        let player = &self.players[pid];
        if player.is_minor
            || player.is_barbarian
            || (player.envoys.is_empty() && player.governor_roster.is_empty())
        {
            return None;
        }
        let enjoyed = self.empire_luxury_names(pid);
        if enjoyed.is_empty() {
            return None;
        }
        let on_board = view.empire_luxury_names_on_board(pid);
        let missing: BTreeSet<Name> = enjoyed.difference(&on_board).copied().collect();
        (!missing.is_empty()).then(|| (pid, Arc::new(missing)))
    }
}

#[cfg(test)]
mod tests;
