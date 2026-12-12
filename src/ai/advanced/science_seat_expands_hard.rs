//! `science-seat-expands-hard`: a Science seat at peace keeps its Settler
//! claim open past the opening, as `score-seat-expands-hard` does for a
//! Score seat, with the same machinery.
//!
//! ## Why (live Deity, Science seats, Diplomatic victory off, 2026-12-05 to 12-12)
//!
//! Of the Science seats no rival major invaded by turn 100, the 7 that won
//! and the 56 that lost founded alike by turn 60 (median 6 and 5). The gap
//! opens after it:
//!
//! | outcome | games | founded t61-t100 | cities t100 | science t100 | campuses t100 |
//! |---|---:|---:|---:|---:|---:|
//! | win | 7 | 4 (mean 3.7) | 10 | 139 | 7 |
//! | loss | 56 | 2 (mean 2.2) | 7 | 75 | 5 |
//!
//! The winners built more Campuses as well as more cities, so the wider
//! empire did not cost them science.
//!
//! Why the losses stop: replayed with each game's forced genome
//! (`civvis_orders --mirror --resumed --explain`), China
//! `civvis-t11-20261212T002226Z` held 4 cities of the 10 its plan wanted
//! from turn 41 to 61 while its capital stood at population 8 to 10, and it
//! ordered no Settler from turn 47 to 66. Every time the capital's queue
//! came free, an idle-queue claim took it first:
//! `the-worked-backlog-gets-its-builder-first` (two Builders),
//! `plaza-serves-the-scientist-2` (the Ancestral Hall),
//! `science-heads-keep-their-queue` (the Campus). `early-settler-floor`'s
//! claim was full at 4 cities and a walker, and past the band turn (60 on
//! Online) it queues a Settler only for a Score seat
//! (`score-seat-expands-hard`). `holdable-land-keeps-settling` passed every
//! city over: "its queue keeps its item".
//!
//! ## What the gene does
//!
//! Everything `score-seat-expands-hard` does, on a seat whose assigned
//! target is Science (see `advanced/score_expands_hard.rs`). It needs
//! `no-city-limit` under it, runs only inside the holdable-land window, and
//! stands down while a living major is at war with us:
//!
//! 1. The early floor's Settler claim stays open past the band turn, toward
//!    `no-city-limit`'s target (every free seat that pays).
//! 2. A district at most half paid (never the empire's first Campus) and a
//!    Builder at most half paid may give way to the Settler.
//! 3. The pipeline is one Settler wider than the empire, to six; two while
//!    the army is short of a body per city.
//! 4. The Plaza takes the Ancestral Hall first.
//!
//! A Score seat's behaviour is unchanged. Off, every path is byte-identical.

use super::{AdvancedAi, VictoryTarget};

impl AdvancedAi {
    /// Whether this seat's assigned target carries one of the expand-hard
    /// genes: `score-seat-expands-hard` on a Score seat or
    /// `science-seat-expands-hard` on a Science seat.
    pub(super) fn expands_hard_seat(&self) -> bool {
        match self.victory_target {
            Some(VictoryTarget::Score) => self.score_seat_expands_hard,
            Some(VictoryTarget::Science) => self.science_seat_expands_hard,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
