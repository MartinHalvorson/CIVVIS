//! `siege-goes-on-the-forecast` keeps the war as well as the siege: no peace is
//! offered to a rival, or taken from it, while the capture forecast takes one
//! of its cities.
//!
//! **Why.** `unchosen-war-takes-the-first-peace` ends a war a rival declared on
//! us, and on a Culture or Religion seat it does not ask whether a siege is
//! under way (`peaceful_lane`), because the war itself costs those lanes. In
//! the Hot Seat games against RHAI v5 of 2026-12-23 to 25, 23 of our sieges
//! were forecast to take the city and 6 did; 5 of the others ended with our own
//! offer in the same turns. Before that, Pella was let go at 1,005 power
//! against 136 and Paris at 1,385 against 169.
//!
//! **What it does.** The siege train notes each turn on which the forecast
//! alone sends it in (`GO_P` within `GO_HORIZON` turns). While the last such
//! note is at most a turn old, the peace desk keeps the war, unless our army is
//! smaller than theirs, a city of ours is falling, or the forecast has said the
//! same for [`LANDING_PATIENCE`] turns and the city still stands.
//!
//! **Evidence.** 120 Prince maps, three of our seats against three RHAI v5
//! stand-ins at `--rival-war-pace 560`, played with and without this in four
//! settings: with `lane-takes-the-weak-neighbour` off and on, against the
//! field as it stands and against chairs that also fight the wars they declare
//! and hold armies as uneven as on film. 467 of 480 games won against 468;
//! 0.31 cities taken a seat against 0.21, and 0.16 lost against 0.13.

use super::{AdvancedAi, Pos};
use crate::game::Game;
use crate::think;

/// Turns one promise of a capture may keep the war.
pub(super) const LANDING_PATIENCE: u32 = 12;
/// A forecast silent for more turns than this starts a new promise.
const LANDING_GAP: u32 = 3;

/// The turns the forecast has sent the train at one city.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LandingRun {
    first: u32,
    last: u32,
}

impl AdvancedAi {
    /// The forecast sends the train at the city on `pos` this turn.
    pub(super) fn note_landing_siege(&mut self, turn: u32, pos: Pos) {
        let run = self.siege_forecast_lands.entry(pos).or_insert(LandingRun {
            first: turn,
            last: turn,
        });
        if run.last + LANDING_GAP < turn {
            run.first = turn;
        }
        run.last = turn;
    }

    /// The city of `rival` whose expected capture keeps the war, and the turn
    /// the forecast first promised it. See the module.
    fn landing_siege(&self, g: &Game, pid: usize, rival: usize) -> Option<(u32, u32)> {
        if !self.siege_goes_on_the_forecast
            || Self::our_cities_falling(g, pid)
            || g.military_power(pid) < g.military_power(rival)
        {
            return None;
        }
        self.siege_forecast_lands.iter().find_map(|(pos, run)| {
            let city = g.city_at(*pos)?;
            (g.cities[&city].owner == rival
                && run.last + 1 >= g.turn
                && g.turn.saturating_sub(run.first) < LANDING_PATIENCE)
                .then_some((city, run.first))
        })
    }

    /// Whether the peace desk keeps the war with `rival` for a siege about to
    /// land. See the module.
    pub(super) fn landing_siege_keeps_the_war(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.landing_siege(g, pid, rival).is_some()
    }

    /// The journal line of a peace withheld or refused for such a siege.
    pub(super) fn journal_landing_siege(
        &self,
        g: &Game,
        pid: usize,
        rival: usize,
        their_offer: bool,
    ) {
        if !self.journal().wants(crate::reasoning::Level::Decision) {
            return;
        }
        let Some((city, since)) = self.landing_siege(g, pid, rival) else {
            return;
        };
        let what = if their_offer {
            "their peace offer is refused"
        } else {
            "no peace is offered"
        };
        think!(self.journal(), Diplomacy, Decision,
               "Keeping the war on {}", g.players[rival].civ;
               "siege-goes-on-the-forecast: the siege of {} has been forecast to take it since turn {since}; {:.0} power against their {:.0}, so {what}",
               g.cities[&city].name, g.military_power(pid), g.military_power(rival);
               g.cities[&city].pos);
    }
}

#[cfg(test)]
mod tests;
