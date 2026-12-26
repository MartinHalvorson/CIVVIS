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
    pub(super) fn client_luxuries_for(&self, pid: usize,
        view: &Game,) -> Option<(usize, Arc<BTreeSet<Name>>)> {
        let out = crate::logged(|| self.client_luxuries_for_inner(pid, view));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} client_luxuries_for {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid), crate::Show::show(&view)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub(super) fn client_luxuries_for_inner(
        &self,
        pid: usize,
        view: &Game,
    ) -> Option<(usize, Arc<BTreeSet<Name>>)> {
        let player = &self.players[pid];
        if !player.is_major() || (player.envoys.is_empty() && player.governor_roster.is_empty()) {
            return None;
        }
        let enjoyed = self.amenity_kinds(pid);
        if enjoyed.is_empty() {
            return None;
        }
        let on_board = view.empire_luxury_names_uncached(pid);
        let missing: BTreeSet<Name> = enjoyed.difference(&on_board).copied().collect();
        (!missing.is_empty()).then(|| (pid, Arc::new(missing)))
    }
}

#[cfg(test)]
mod tests;
