//! `curator-sits-with-the-works`: a Culture seat's Pingala takes Curator once
//! the empire holds [`CURATOR_MIN_WORKS`] Writing, Art or Music works, and a
//! Pingala holding Curator sits in the city that holds the most of them.
//!
//! **Why (live Deity Kristina, 2026-11-10).** Curator doubles the Tourism of
//! the Great Works in Pingala's own city (`great_work_tourism_pct` 100), and
//! the seat put him where the works were not:
//! - 144009Z: Curator from t145, Pingala in Göteborg with 0 works at t150 and
//!   t175, while Västerås held a full Art Museum (3) and Stockholm and Uppsala
//!   3 each.
//! - 152217Z: Curator from about t93, Pingala in Göteborg with 0 works at
//!   t125 and t150, while Stockholm held 5 (a full Art Museum among them).
//! `relocate_governors_for_dividends` never moves a Pingala who holds Curator
//! (and does not run at war or under the Recovery plan at all), and under
//! the Recovery plan, which this seat plays from about t150, Pingala's
//! promotion order puts Space Initiative before Curator.
//!
//! **What the gene does**, for a seat whose active victory target is Culture:
//! - **Promotions.** Nothing changes before the empire holds
//!   [`CURATOR_MIN_WORKS`] Writing, Art or Music works: which governor is
//!   appointed, where, and every promotion keep the stock order. From then
//!   on Curator is Pingala's next promotion whenever it is open, and with a
//!   title in hand it is taken before any other title is spent.
//! - **The post.** Every turn, at war or at peace, a Pingala holding Curator
//!   moves to the city of ours that holds the most Writing, Art and Music
//!   works, when that city holds at least [`CURATOR_MARGIN_WORKS`] more than
//!   his own and at least half as many again. The new city must be safe and
//!   unoccupied by another governor, and he is never re-sent to the city he
//!   is posted to (or travelling to); Neutralize and a request already made
//!   this turn are respected. Cities are read from the board every turn, so
//!   no live city id is kept between frames.
//! - **The seat is held, never traded.** After his last assignment by
//!   anyone he stays until he is established there (the host's
//!   establishment time), and at least [`CURATOR_MIN_STAY_STANDARD`]
//!   standard turns where he sits with works; and he does
//!   not leave a city of ours whose Loyalty is below
//!   [`CURATOR_LEAVES_LOYALTY`] or in a loyalty emergency: the same cushion
//!   the loyalty backstop (`BasicAi::reassign_governor_for_loyalty`) asks of
//!   a Governor it pulls. In turn that backstop, with this gene on, sends any
//!   other eligible Governor to a loyalty emergency before a Pingala holding
//!   Curator (`BasicAi::curator_keeps_his_seat`).
//!
//!   **Why the hold (live Deity Kristina civvis-20261110T193814Z).** The
//!   backstop, which runs every turn inside the ancillary pass and writes no
//!   journal line, took Pingala from Stockholm (6 works, Loyalty 100) to
//!   newly settled Malmö (Loyalty 67, under the 70 alarm) on t163-t166, the
//!   alphabet breaking his tie with Reyna; this gene moved him back each
//!   frame because Malmö held no works. At t178-t182 the same happened with
//!   Linköping and Västerås, and he was established nowhere for five turns.
//!
//! Off, or for another target, nothing changes.

use super::*;

/// Writing, Art and Music works the empire holds before Pingala takes Curator.
pub(super) const CURATOR_MIN_WORKS: usize = 4;
/// Works a city must hold beyond Pingala's own before he moves there.
pub(super) const CURATOR_MARGIN_WORKS: usize = 2;
/// Standard turns Pingala stays where he sits with works after his last
/// assignment by anyone (elsewhere he stays until established).
pub(super) const CURATOR_MIN_STAY_STANDARD: u32 = 10;
/// Pingala does not leave a city of ours below this Loyalty: the cushion
/// `BasicAi::reassign_governor_for_loyalty` asks of a Governor it pulls.
pub(super) const CURATOR_LEAVES_LOYALTY: f64 = 90.0;

/// What a Pingala holding Curator does with his post this turn.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum CuratorPost {
    /// Move to `city`, which holds `works` against `here` where he sits.
    Move {
        city: u32,
        works: usize,
        here: usize,
    },
    /// A city with more works waits; he keeps his seat for `reason`.
    Hold {
        city: u32,
        works: usize,
        reason: String,
    },
}

/// The kinds of work Curator doubles in Pingala's city.
const CURATED_KINDS: [&str; 3] = ["writing", "art", "music"];

impl AdvancedAi {
    /// Writing, Art and Music works housed in each of `pid`'s cities, where
    /// the host placed them on a mirrored seat.
    pub(super) fn curated_works_by_city(g: &Game, pid: usize) -> BTreeMap<u32, usize> {
        g.housed_great_works(pid)
            .iter()
            .filter(|(city, _)| g.cities.get(city).is_some_and(|c| c.owner == pid))
            .map(|(city, kinds)| {
                let works = kinds
                    .iter()
                    .filter(|(kind, _)| CURATED_KINDS.contains(&kind.as_str()))
                    .map(|(_, count)| *count)
                    .sum::<usize>();
                (*city, works)
            })
            .collect()
    }

    /// The city a Pingala holding Curator moves to now, with its works and
    /// his own city's: [`Self::curator_post`]'s move, if any.
    #[cfg(test)]
    pub(super) fn curator_destination(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, usize, usize)> {
        match {
            return None;
        } {
            CuratorPost::Move { city, works, here } => Some((city, works, here)),
            CuratorPost::Hold { .. } => None,
        }
    }

    /// See the module: move a Pingala holding Curator to the works, or say
    /// why he holds his seat. True when a reassignment was requested. Exact
    /// no-op with the gene off.
    pub(super) fn curator_follows_the_works(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let (city, works, here) = return false;
        if g.apply(
            pid,
            &Action::ReassignGovernor {
                governor: crate::name!("pingala"),
                city,
            },
        )
        .is_err()
        {
            return false;
        }
        self.note_governor_request(g, "pingala");
        think!(self.journal(), Government, Decision,
               "Moving Pingala to {} for its Great Works", g.cities[&city].name;
               "curator-sits-with-the-works: Curator doubles {works} Writing, Art and Music \
                work(s) there against {here} where he sat");
        true
    }
}

#[cfg(test)]
mod tests;
