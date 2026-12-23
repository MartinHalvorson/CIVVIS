//! `every-seat-takes-the-statue`: with the Diplomatic victory on, a
//! Domination, Score or unassigned seat takes the Statue of Liberty's road
//! too.
//!
//! **Why (47 finished live 6-player games against RHAI with the Diplomatic
//! victory on, 2026-12-14..22).** We won 19, every one by Diplomacy, whatever
//! the seat was assigned. The Statue is four of the twenty points, and its
//! road (`diplo-seat-statue-harbor-2`: the Harbor, Civil Engineering, the
//! claim) serves a Science, Culture, Religious or Diplomatic seat only.
//!
//! The Statue was on offer to 17 of the 47 seats. Five never started it, and
//! four of the five were Domination or unassigned seats:
//!
//! | game | level | seat | on offer from | end |
//! |---|---|---|---|---|
//! | `civvis-t12-20261214T052529Z` | Immortal | unassigned | t122 | won t177 |
//! | `civvis-t12-20261214T080931Z` | King | Domination | t149 | won t202 |
//! | `civvis-t12-20261215T044640Z` | Immortal | Domination | t134 | lost t173 on 14 points |
//! | `civvis-t12-20261222T070017Z` | Prince | unassigned | t115 | won t182 |
//!
//! **What it does.** From `EVERY_LANE_STATUE_FROM_STANDARD` (turn 90 on
//! Online), under `diplo-seat-statue-harbor-2`, such a seat is a Statue seat
//! like a Science one: the Harbor claim runs for it, Civil Engineering is its
//! civic goal once a tier-two government civic is in and the Harbor stands or
//! is queued, and `diplo-seat-wonder-claim` claims the Statue, and only the
//! Statue. Their own rules stand: never in a threatened or freshly struck
//! city, never over a defender or a wall breaker. Off, or with the Diplomatic
//! victory off, nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether this seat's assignment is one only this gene lets onto the
    /// Statue's road. False with the gene off.
    pub(super) fn unassigned_seat_takes_the_statue(&self, g: &Game) -> bool {
        self.every_seat_takes_the_statue
            && matches!(
                self.active_victory_target(g),
                None | Some(VictoryTarget::Domination | VictoryTarget::Score)
            )
    }
}

#[cfg(test)]
mod tests;
