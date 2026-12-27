//! The computer seats of one table take a race each (2026-12-27).
//!
//! On a live Civilization VI board a seat knows nothing of what the others play
//! for. One without an assigned victory opens on the race that a single seat
//! wins most often among strangers ([`AdvancedAi::opening_among_strangers`]),
//! which above Prince is Religion. Among the Workshop's own rivals that is the
//! wrong table to sit down at. HolyRoller, who plays for Religion, is in nearly
//! every deal, so JackOfAllTrades ran the same crusade beside it; at Prince it
//! ran TouristTrap's. With five of them at the table all five ran one race.
//!
//! Whoever deals the table knows its seats, and now says so
//! ([`AdvancedAi::sit_at`]). Each seat works out the same deal from that list
//! and takes its own part. A seat with an assigned victory keeps it. The others
//! choose in the order of the seats: the race a single seat does best in while
//! nobody plays for it, else the one fewest play for.
//!
//! The list comes from the save, so the deal is the same after a load. An
//! opening is otherwise chosen in the first tenth of a game only, and a seat
//! whose game was loaded later had no race at all. For that a table of one is
//! worth naming too: such a seat opens as it does among strangers.

use super::adaptive_early_victory::CRUSADE_MAJORS;
use super::*;

/// The races left to an adaptive seat once another of ours plays for the one it
/// would open on: the one fewest play for, the first of these among equals.
/// A second seat hurts Science least: in 1,200 simulated games each of two won
/// 24%, and of two on Religion 1% (`docs/CIV6_WORKSHOP.md`).
const RACES: [VictoryTarget; 4] = [
    VictoryTarget::Science,
    VictoryTarget::Diplomacy,
    VictoryTarget::Culture,
    VictoryTarget::Religion,
];

/// A computer seat of a table of ours, as the others at it know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableSeat {
    /// The victory it was assigned. An adaptive seat has none.
    pub victory: Option<VictoryTarget>,
    /// Whether it opens on no race and names its victory late, as ProdMaxxer does.
    pub names_it_late: bool,
    /// Whether its civilization can recruit no Great Prophet.
    pub no_prophet: bool,
}

impl AdvancedAi {
    /// Tell the seat who else of ours is at the table, itself included at `place`.
    /// `strategies::sit_at` reads both from a line of names.
    pub fn sit_at(&mut self, table: Vec<TableSeat>, place: usize) {
        self.table_seats = table;
        self.place_at_the_table = place;
    }

    /// What every seat of the table plays for. `None` for one that names its
    /// victory late, and where the lobby leaves nothing to race for.
    pub(super) fn races_dealt(&self, g: &Game) -> Vec<Option<VictoryTarget>> {
        let open = |lane: &VictoryTarget| g.victory_conditions.is_enabled(lane.as_str());
        let mut races: Vec<Option<VictoryTarget>> = self
            .table_seats
            .iter()
            .map(|seat| seat.victory.filter(open))
            .collect();
        for (place, seat) in self.table_seats.iter().enumerate() {
            if races[place].is_some() || seat.names_it_late {
                continue;
            }
            let may = |lane: &VictoryTarget| {
                open(lane) && (*lane != VictoryTarget::Religion || !seat.no_prophet)
            };
            let players = |lane: VictoryTarget| {
                let held = races.iter().filter(|held| **held == Some(lane)).count();
                // Civilization VI casts its computers' votes in the World
                // Congress itself, so a seat on Diplomacy has half a race. It
                // counts as one that somebody plays for already.
                held + usize::from(lane == VictoryTarget::Diplomacy)
            };
            let dealt = Some(Self::best_alone(g))
                .filter(may)
                .filter(|&lane| players(lane) == 0)
                .or_else(|| {
                    RACES
                        .into_iter()
                        .filter(may)
                        .min_by_key(|&lane| players(lane))
                });
            races[place] = dealt;
        }
        races
    }

    /// The race one adaptive seat among strangers opens on
    /// ([`Self::opening_among_strangers`]), told from the lobby alone, so that
    /// every seat of the table names the same one on any turn.
    fn best_alone(g: &Game) -> VictoryTarget {
        let majors = g.players.iter().filter(|p| p.is_major()).count();
        if majors > CRUSADE_MAJORS && Self::on_level_terms(g) {
            VictoryTarget::Culture
        } else {
            VictoryTarget::Religion
        }
    }
}

#[cfg(test)]
mod tests;
