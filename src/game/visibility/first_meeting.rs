//! A first meeting between a person and a computer player shows a city.
//!
//! Civilization VI opens it with an offer that depends on where it happened
//! (`Base/Assets/Gameplay/Data/DiplomacyStatements_FirstMeet.xml`):
//! `FIRST_MEET_NEAR_RECIPIENT` leads to a visit to their nearby city
//! (`FIRST_MEET_VISIT_RECIPIENT`), `FIRST_MEET_NO_MANS` to an exchange of
//! capitals (`FIRST_MEET_NO_MANS_INFO_EXCHANGE`), and
//! `FIRST_MEET_NEAR_INITIATOR` offers them our city.
//!
//! The rest is in the compiled library (`GameCore_XP2.dll`, `9ea2d8`). It makes
//! the offer only when exactly one of the two is a person, so two computer
//! players who meet learn nothing of each other's cities, and neither do two
//! people. The distances are from the tile they meet on to the nearest city of
//! each, and `DIPLOMACY_FIRST_MEET_HOSPITALITY_DISTANCE` is 6:
//!
//! * the computer player's city is within 6, and the person's is not nearer:
//!   the person sees that city;
//! * the person's city is within 6 and nearer: the computer player sees it;
//! * neither: each sees the other's capital.
//!
//! The person takes the offer here. Only a meeting made by sight counts: a
//! contact the World Congress makes has no place. `docs/FIDELITY.md`, "What a
//! first meeting shows".
use super::*;

/// `DIPLOMACY_FIRST_MEET_HOSPITALITY_DISTANCE`.
const NEAR_A_CITY: i32 = 6;

impl Game {
    /// Record a contact `observer`'s sight has just made, and what the first
    /// meeting shows if one of the two is a person. `place` finds the tile they
    /// meet on.
    pub(in crate::game) fn record_contact_in_sight(
        &mut self,
        observer: usize,
        other: usize,
        place: impl FnOnce(&Game) -> Option<Pos>,
    ) {
        let major = |player: &Player| player.alive && player.is_major();
        let makes_an_offer = self.is_human_seat(observer) != self.is_human_seat(other)
            && !self.has_met(observer, other)
            && self.players.get(observer).is_some_and(major)
            && self.players.get(other).is_some_and(major);
        self.record_contact(observer, other);
        // A planning copy must not learn what its seat has not been shown,
        // and a mirrored host board already holds what the host showed.
        if !makes_an_offer
            || self.visibility_suppressed
            || self.planning_role != PlanningRole::Off
            || !self.host_observed.is_empty()
            || self.is_arena()
        {
            return;
        }
        let Some(place) = place(self) else {
            return;
        };
        let (person, computer) = if self.is_human_seat(observer) {
            (observer, other)
        } else {
            (other, observer)
        };
        for (viewer, city) in self.shown_at_a_first_meeting(person, computer, place) {
            self.show_city(viewer, city);
        }
    }

    /// Who is shown which city when `person` and `computer` meet at `place`.
    fn shown_at_a_first_meeting(
        &self,
        person: usize,
        computer: usize,
        place: Pos,
    ) -> Vec<(usize, u32)> {
        let nearest = |host: usize| {
            self.cities
                .values()
                .filter(|city| city.owner == host)
                .map(|city| (self.wdist(place, city.pos), city.id))
                .min()
                .filter(|(distance, _)| *distance <= NEAR_A_CITY)
        };
        match (nearest(person), nearest(computer)) {
            (ours, Some(theirs)) if ours.is_none_or(|ours| ours.0 >= theirs.0) => {
                vec![(person, theirs.1)]
            }
            (Some(ours), _) => vec![(computer, ours.1)],
            _ => [(person, computer), (computer, person)]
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
