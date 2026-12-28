//! The beliefs of a city's religion wait after the city has changed hands.
//!
//! A follower belief is handed to each city that follows its religion. The game asks which
//! ones those are when it hears that a city's people changed: that most of them follow
//! another religion, or that a different number of them follow the same one (library
//! `0x32db3c`). A city that comes to a player brings its followers along, and nobody is
//! told. Until its people change, no belief works there (`docs/FIDELITY.md`, "A taken city
//! waits for its religion's beliefs").

use super::*;

#[cfg(test)]
mod tests;

impl Game {
    /// City `cid` has just come to a player: note what its people follow.
    pub(super) fn put_beliefs_to_sleep(&mut self, cid: u32) {
        let city = &self.cities[&cid];
        let followed = self.city_religion(city).map(|religion| {
            let followers = self.religious_followers_in_city(city, religion);
            (Name::new(religion), followers as i16)
        });
        let kept = &mut self.cities.get_mut(&cid).unwrap().keepsakes;
        kept.came_following = followed;
        kept.holy_site_came_later = 0;
    }

    /// Whether the beliefs of the religion most of `city` follows still do nothing there.
    #[inline]
    pub(super) fn beliefs_wait(&self, city: &City) -> bool {
        city.keepsakes
            .came_following
            .is_some_and(|came| self.nobody_turned_since(city, came))
    }

    #[cold]
    #[inline(never)]
    fn nobody_turned_since(&self, city: &City, (religion, followers): (Name, i16)) -> bool {
        self.city_religion(city) == Some(religion.as_str())
            && self.religious_followers_in_city(city, religion.as_str()) == f64::from(followers)
    }

    /// What a belief gives a Holy Site is asked when that is finished, too.
    pub(super) fn holy_site_beliefs_wait(&self, city: &City) -> bool {
        city.keepsakes.holy_site_came_later == 0 && self.beliefs_wait(city)
    }

    /// Beliefs that have begun to work in a city go on working there, whatever its people
    /// do next.
    pub(super) fn wake_beliefs(&mut self) {
        let turned: Vec<u32> = (self.cities.values())
            .filter(|city| city.keepsakes.came_following.is_some() && !self.beliefs_wait(city))
            .map(|city| city.id)
            .collect();
        for cid in turned {
            let kept = &mut self.cities.get_mut(&cid).unwrap().keepsakes;
            kept.came_following = None;
            kept.holy_site_came_later = 0;
        }
    }
}
