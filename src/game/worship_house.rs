//! Which worship building a city may take, and that it holds one at most.
//!
//! A Cathedral, Dar-e Mehr, Gurdwara, Meeting House, Mosque, Pagoda, Stupa,
//! Synagogue or Wat is unlocked by a Worship belief of the religion the city
//! follows, built with Production or bought with Faith, never with Gold: the
//! nine are the only buildings the game's own data prices in Faith
//! (`PurchaseYield="YIELD_FAITH"`, `EnabledByReligion="true"`).
//!
//! No data file says a city holds one at most. The game's own menus do, in
//! 6,797 readings (every fourth turn of the recorded Hot Seat games) of a
//! city with a Temple:
//!
//! - none stands and the religion has a Worship belief: that religion's own
//!   was offered in 700 of 766, and never another. In 25 of the rest the
//!   Holy Site or the Temple was pillaged;
//! - none stands and the religion has no such belief: nothing, 1,193 of 1,193;
//! - another religion's stands, in 36 converted cities: the new religion's
//!   was never offered, 140 of 140;
//! - a standing one is offered again only as the repair of a pillaged one, 72
//!   of 72.
//!
//! No recorded city, ours or a rival's, ended a game with two: 413 of 1,131
//! held one.

use super::*;

impl Game {
    /// Whether `building` is a worship building.
    pub(super) fn is_worship_house(&self, building: Name) -> bool {
        self.rules
            .buildings
            .get(building)
            .is_some_and(|spec| spec.worship_belief.is_some())
    }

    /// Whether the city's religion unlocks worship building `building` and no
    /// other one stands there. A live board's own menu, when it carries the
    /// city, has already answered.
    pub(super) fn worship_house_is_open(&self, cid: u32, city: &City, building: Name) -> bool {
        if self.host_buildable.contains_key(&cid) {
            return true;
        }
        let Some(belief) = self
            .rules
            .buildings
            .get(building)
            .and_then(|spec| spec.worship_belief)
        else {
            return false;
        };
        self.city_religion(city)
            .and_then(|religion| self.religion_founder(religion))
            .is_some_and(|founder| self.players[founder].religion_beliefs.contains(&belief))
            && !city
                .buildings
                .iter()
                .any(|standing| self.is_worship_house(*standing))
    }
}

#[cfg(test)]
#[path = "worship_house_tests.rs"]
mod tests;
