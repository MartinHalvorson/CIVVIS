//! The computer seats of one table share the races out (2026-12-27).
//!
//! On a live Civilization VI board a seat knows nothing of what the others play
//! for. One without an assigned victory opens on the race that a single seat
//! wins most often among strangers ([`AdvancedAi::opening_among_strangers`]),
//! which is Religion, or Culture at Prince with Diplomacy open. Among the
//! Workshop's own rivals Religion is the wrong one to take. HolyRoller, who plays
//! for it, is in nearly every deal, and two crusades stand in each other's way:
//! each has to win over the other's cities as well.
//!
//! Whoever deals the table knows its seats, and now says so
//! ([`AdvancedAi::sit_at`]). Each seat works out the same deal from that list
//! and takes its own part. A seat with an assigned victory keeps it. The others
//! choose in the order of the seats: each opens as it would alone while that
//! race has a place left, else on the first of [`LANES`] that has one. If a
//! seat plays for Religion, the others found none (`one_faith_at_the_table.rs`).
//!
//! 1,600 simulated games of six chose it: the same maps and seats with
//! JackOfAllTrades on Religion, Science and Culture, and with one founder or
//! several. Deity's rivals won against a stand-in without bonuses at turn 113 on
//! average, and with this rule at turn 84 (`docs/CIV6_WORKSHOP.md`).
//!
//! The list comes from the save, so the deal is the same after a load. An
//! opening is otherwise chosen in the first tenth of a game only, and a seat
//! whose game was loaded later had no race at all. For that a table of one is
//! worth naming too: such a seat opens as it does among strangers.

use super::adaptive_early_victory::CRUSADE_MAJORS;
use super::*;

/// The victories an adaptive seat plays for, in the order in which it looks for
/// a place beside the others. Diplomacy comes last: Civilization VI casts its
/// computers' votes in the World Congress itself, so a seat has half a race there.
const LANES: [VictoryTarget; 4] = [
    VictoryTarget::Religion,
    VictoryTarget::Culture,
    VictoryTarget::Science,
    VictoryTarget::Diplomacy,
];

/// How many of a table may play for a victory before the next adaptive seat
/// looks elsewhere. Of two on Religion each won 1% of 1,200 simulated games. A
/// second one on Culture did better than one on Science; nobody tried a third.
fn places(lane: VictoryTarget) -> usize {
    match lane {
        VictoryTarget::Religion => 1,
        VictoryTarget::Culture => 2,
        _ => usize::MAX,
    }
}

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
            let mut lanes = [Self::best_alone(g)]
                .into_iter()
                .chain(LANES)
                .filter(|lane| {
                    open(lane) && (*lane != VictoryTarget::Religion || !seat.no_prophet)
                });
            let has_a_place = |lane: &VictoryTarget| {
                races.iter().filter(|held| **held == Some(*lane)).count() < places(*lane)
            };
            // Where every open race is full, one too many plays for the first.
            let dealt = lanes.clone().find(has_a_place).or_else(|| lanes.next());
            races[place] = dealt;
        }
        races
    }

    /// The race one adaptive seat among strangers opens on
    /// ([`Self::opening_among_strangers`]), told from the lobby alone, so that
    /// every seat of the table names the same one on any turn.
    fn best_alone(g: &Game) -> VictoryTarget {
        let majors = g.players.iter().filter(|p| p.is_major()).count();
        if majors > CRUSADE_MAJORS && Self::on_level_terms(g) && g.victory_conditions.diplomatic {
            VictoryTarget::Culture
        } else {
            VictoryTarget::Religion
        }
    }
}

#[cfg(test)]
mod tests;
