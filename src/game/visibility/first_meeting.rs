//! A first meeting between two major civilizations shows a city.
//!
//! Civilization VI opens a first meeting with an offer that depends on where
//! it happened (`Base/Assets/Gameplay/Data/DiplomacyStatements_FirstMeet.xml`):
//! `FIRST_MEET_NEAR_RECIPIENT` leads to a visit to their nearby city
//! (`FIRST_MEET_VISIT_RECIPIENT`), `FIRST_MEET_NO_MANS` to an exchange of
//! capitals (`FIRST_MEET_NO_MANS_INFO_EXCHANGE`), and
//! `FIRST_MEET_NEAR_INITIATOR` offers them our city.
//!
//! **Measured** on the 28 live Deity games of 2026-12-23 and 24, 109 first
//! meetings with a logged offer:
//!
//! | where | meetings | a city of theirs known within 2 turns |
//! |---|---:|---:|
//! | our unit near a city of theirs | 59 | 90% |
//! | neutral ground | 11 | 91% (the capital every time, 10 of 10) |
//! | their unit near a city of ours | 39 | none (the median waits 25 turns) |
//!
//! The text of the game does not say how near is near: that is in its
//! compiled code. Over the 40 of those meetings where both distances are
//! known, "the nearer of our unit to their city and their unit to our city,
//! if it is within 8 tiles" names the logged offer 33 times, and no pair of
//! limits from 4 to 19 tiles does better.
//!
//! So the visitor sees the host's nearest city and the host sees nothing, and
//! on neutral ground each side sees the other's capital. Every major seat
//! takes the offer. Only a meeting made by sight counts: a contact the World
//! Congress makes has no place, and none was measured.
use super::*;

/// How near a city its owner's guest is taken to be at that city.
const NEAR_A_CITY: i32 = 8;

impl Game {
    /// Record a contact `observer`'s sight has just made, and what the first
    /// meeting shows if both are major civilizations.
    pub(super) fn record_contact_in_sight(&mut self, observer: usize, other: usize) {
        let major = |player: &Player| player.alive && player.is_major();
        let first_meeting = !self.has_met(observer, other)
            && self.players.get(observer).is_some_and(major)
            && self.players.get(other).is_some_and(major);
        self.record_contact(observer, other);
        // A planning copy must not learn what its seat has not been shown,
        // and a mirrored host board already holds what the host showed.
        if !first_meeting
            || self.visibility_suppressed
            || self.planning_role != PlanningRole::Off
            || !self.host_observed.is_empty()
            || self.is_arena()
        {
            return;
        }
        let secret = crate::game::SEAT_SECRET.load(std::sync::atomic::Ordering::Relaxed);
        let measured = |pid: usize| secret && self.is_handicap_exempt(pid);
        let shown = self.shown_at_a_first_meeting(observer, other);
        // Two rows are an exchange of capitals: declined, neither side sees one.
        let exchange = shown.len() > 1;
        let shown: Vec<(usize, u32)> = shown
            .into_iter()
            .filter(|(viewer, city)| {
                let host = self.cities[city].owner;
                !(measured(host) || exchange && measured(*viewer))
            })
            .collect();
        for (viewer, city) in shown {
            self.show_city(viewer, city);
        }
    }

    /// Who is shown which city when `observer` first sees `other`. A tie goes
    /// to the observer as the guest.
    fn shown_at_a_first_meeting(&self, observer: usize, other: usize) -> Vec<(usize, u32)> {
        let visit = |guest: usize, host: usize| {
            self.units
                .values()
                .filter(|unit| unit.owner == guest)
                .filter_map(|unit| {
                    self.cities
                        .values()
                        .filter(|city| city.owner == host)
                        .map(|city| (self.wdist(unit.pos, city.pos), city.id))
                        .min()
                })
                .min()
                .filter(|(distance, _)| *distance <= NEAR_A_CITY)
        };
        match (visit(observer, other), visit(other, observer)) {
            (Some(ours), theirs) if theirs.is_none_or(|theirs| ours.0 <= theirs.0) => {
                vec![(observer, ours.1)]
            }
            (_, Some(theirs)) => vec![(other, theirs.1)],
            _ => [(observer, other), (other, observer)]
                .into_iter()
                .filter_map(|(viewer, host)| {
                    self.cities
                        .values()
                        .find(|city| city.owner == host && self.city_has_palace(city))
                        .map(|city| (viewer, city.id))
                })
                .collect(),
        }
    }

    /// Let `viewer` see `city` and the ring around it once, as if a unit had
    /// passed: explored ground, and the city as it stands now.
    fn show_city(&mut self, viewer: usize, city: u32) {
        let centre = self.cities[&city].pos;
        let mut seen = TileBits::with_capacity(self.map.tiles.len());
        for pos in std::iter::once(centre).chain(self.nbrs(centre)) {
            if let Some(index) = self.map.tiles.index_of(pos) {
                seen.insert(index);
            }
        }
        let seen = SharedSight::new(Arc::new(seen));
        self.refresh_visibility_snapshot_span(viewer, seen.bits(), seen.word_span(), &mut None);
    }
}

#[cfg(test)]
mod tests;
