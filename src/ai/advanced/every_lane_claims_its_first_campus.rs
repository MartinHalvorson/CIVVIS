//! `every-lane-claims-its-first-campus`: a Religion, Culture, Diplomatic or
//! adaptive seat with two cities and no Campus claims its first one, on the
//! terms the Science and Domination seats already have.
//!
//! **Why (91 live T12 Civ VI games against Real Strategy's successor RHAI,
//! Online, 6 players, Prince to Deity, to 2026-12-22).** The first Campus
//! finished at a median t45 to t47 on Science and adaptive Emperor seats, but
//! at t86 on 44 Religion seats at Emperor and above, t77 on 11 at Prince and
//! King, and t71 on 5 Culture seats there. Writing was known at t31 or t32 on
//! all of them. A Campus once started took 7 or 8 turns and was put aside for
//! five turns or more in only a fifth of the cities, so the wait lies before
//! the start. At t60 those Prince and King seats made 12 or 13 Science
//! against 25 to 31 for the median rival, who has no bonus at Prince.
//!
//! The reason is which seats may claim. `campus-claims-the-free-slot` runs
//! for a Science seat, and for a Religion seat only in a city whose Holy Site
//! already has its Shrine. The release ahead of the early Settler floor
//! (`first-campus-before-the-settler`,
//! `science-seat-campus-before-the-settler`) covers Domination, Score and
//! Science. A Culture, Diplomatic or adaptive seat had no claim at all, and
//! its first Campus waited for the governor's own scoring.
//!
//! **The gene.** While the seat's victory is none of Domination, Score and
//! Science, two cities stand and the empire holds no Campus (standing, a
//! foundation, or queued), the free-slot claim is open to it, and
//! `first_campus_before_the_settler_safe` passes as it does for a Science
//! seat. Every other term is unchanged: no war with a major, no threat, raider
//! or fresh attack, the holds of the claims that run earlier, the Prophet
//! race's own city, a Culture seat's Theater Square, and for the release a
//! Campus within 7 Online turns on the empire's best site. A Religion seat
//! waits until it has its religion or the race is over, so the Holy Site and
//! the Prophet come first. The rule ends with the first Campus: how many
//! follow stays with the lane.
//!
//! Off, nothing changes. Grep the journal for
//! `every-lane-claims-its-first-campus:`.

use super::first_campus_before_the_settler::FIRST_CAMPUS_BEFORE_THE_SETTLER_MIN_CITIES;
use super::*;

impl AdvancedAi {
    /// Whether this gene gives the seat the first Campus's claim and its
    /// release ahead of the Settler, by its lane alone. Always false with the
    /// gene off.
    pub(super) fn every_lane_takes_the_first_campus(&self, g: &Game, pid: usize) -> bool {
        if !self.every_lane_claims_its_first_campus {
            return false;
        }
        match self.active_victory_target(g) {
            Some(VictoryTarget::Science | VictoryTarget::Domination | VictoryTarget::Score) => {
                false
            }
            Some(VictoryTarget::Religion) => {
                g.players[pid].religion.is_some() || !self.prophet_race_open_for(g, pid)
            }
            _ => true,
        }
    }

    /// Whether the free-slot claim is open to the seat for its first Campus:
    /// the lane's test above, two cities and no Campus anywhere.
    pub(super) fn every_lane_opens_its_first_campus(&self, g: &Game, pid: usize) -> bool {
        self.every_lane_takes_the_first_campus(g, pid)
            && g.player_city_ids(pid).len() >= FIRST_CAMPUS_BEFORE_THE_SETTLER_MIN_CITIES
            && !Self::empire_has_a_campus(g, pid)
    }

    /// The journal line for a first Campus this gene claimed.
    pub(super) fn explain_every_lane_first_campus(&self, g: &Game, cid: u32, turns: f64) {
        think!(self.journal(), Cities, Decision,
               "{} starts the empire's first Campus", g.cities[&cid].name;
               "every-lane-claims-its-first-campus: {turns:.1} turns with {} cities standing and \
                no Campus in the empire",
               g.player_city_ids(g.cities[&cid].owner).len());
    }
}

#[cfg(test)]
mod tests;
