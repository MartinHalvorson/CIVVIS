//! `duel-peace-takes-the-bargain-wonders`: in a two-player game at peace, a
//! Domination seat takes the bargain wonders `cheapest-wonder-first` opens:
//! a wonder its strongest cities finish within [`CHEAPEST_WONDER_TURNS`].
//!
//! The wonder arm refuses a Domination seat the score race outright ("a
//! Domination contract needs production for its campaign, not a new race for
//! fifteen score points"). In a duel that contract usually ends at the turn
//! limit instead: when neither side is conquered, the game goes to the side
//! with the higher score, and a wonder is fifteen points of it (a district is
//! two, a building one), plus the era score its completion moment earns.
//!
//! **Why (live T11, 2026-12-04/05).**
//! - Across 54 two-player games, at turn 150 the rival held a median 18
//!   wonders (270 points) and we held 0. At turn 251 it was 24 (360 points)
//!   to 0, out of a median Score gap of 853 to 2,086.
//! - We built a wonder in 5 of 44 Domination duels. The rival's median was
//!   21.
//! - In 43 of 45 Domination duels, on turns at peace, one of our cities with
//!   at least 0.8 of the empire's best Production could finish a wonder
//!   within twelve turns. In most games that held for 100 to 220 turns, with
//!   10 to 22 different wonders on offer (Apadana, Chichen Itza, Etemenanki,
//!   Great Bath, Great Library, Hanging Gardens, Petra and more).
//!   `civvis-t11-20261205T190633Z` could finish Stonehenge in two turns at
//!   turn 120 in Lisbon (54 Production); it built no wonder in 251 turns and
//!   lost the tally 852 to America's 2,684, of which 41 wonders were 615.
//!   `civvis-t11-20261205T172005Z`, which built two wonders, lost by 83.
//!
//! **What the gene does.** With the seat targeting Domination, exactly one
//! other living major, and no war with it, the bargain race that
//! `cheapest-wonder-first` opens for every other lane opens for this seat
//! too, under the same guards: `live-wonder-race` and `cheapest-wonder-first`
//! on, a city with at least [`CHEAPEST_WONDER_CITY_SHARE`] of the empire's
//! best Production and two buildings, a wonder no more than two eras behind
//! the world's, one lane per six cities, not a Recovery plan, no threatened
//! city, and done within twelve turns. The ordinary race (a dearer wonder, a
//! weaker city) stays closed, and a war closes the bargain too, so the
//! campaign keeps its production once the shooting starts.
//!
//! Off, nothing changes. A live wonder start under the gene reads as an
//! ordinary production choice of the wonder in the journal.

use super::*;

impl AdvancedAi {
    /// Whether the bargain wonder race opens for this Domination seat: the
    /// gene is on, the seat targets Domination, exactly one other major is
    /// alive, and we are at peace with it.
    pub(super) fn duel_peace_bargain_wonders(&self, g: &Game, pid: usize) -> bool {
        if !self.duel_peace_takes_the_bargain_wonders
            || self.victory_target != Some(VictoryTarget::Domination)
        {
            return false;
        }
        let mut rivals = g.players.iter().filter(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && !other.is_free_city
        });
        match (rivals.next(), rivals.next()) {
            (Some(rival), None) => !g.is_at_war(pid, rival.id),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
