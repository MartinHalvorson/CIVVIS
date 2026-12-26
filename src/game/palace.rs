//! Where a civilization's Palace is, which is what the game calls its Capital.
//!
//! It starts in the first city. When that one falls it moves, and it does not come
//! back by itself (docs/FIDELITY.md, "Where the Palace goes when a Capital falls").
//! The original capital, which is what a Domination Victory counts, is
//! [`City::is_capital`] and never moves.

use std::sync::Arc;

use super::{City, Game, Item};
use crate::Pos;

impl City {
    /// [`City::palace`] as a number for a key.
    #[inline]
    pub(crate) fn palace_key(&self) -> u64 {
        self.palace.map_or(0, |here| 1 + u64::from(here))
    }
}

impl Game {
    /// Whether `city` has its owner's Palace. City-states have one too, though
    /// their city is not an original capital.
    pub(crate) fn city_has_palace(&self, city: &City) -> bool {
        if !self.observed_city_palaces.is_empty() {
            if let Some(&has_palace) = self.observed_city_palaces.get(&city.id) {
                return has_palace;
            }
        }
        if city.is_capital
            && city.palace.is_none()
            && city.original_owner == city.owner
            && self.cities.get(&city.id).is_some_and(|candidate| {
                candidate.owner == city.owner
                    && candidate.original_owner == city.owner
                    && candidate.is_capital
                    && candidate.palace.is_none()
            })
        {
            return true;
        }
        self.cities.palace_city_id(city.owner) == Some(city.id)
    }

    /// Whether the Citizens of `city` press for one more each, as a Capital's do.
    /// A city-state's have never been read as such.
    #[inline]
    pub(super) fn presses_as_a_capital(&self, city: &City) -> bool {
        !self.players[city.owner].is_minor && self.city_has_palace(city)
    }

    /// Whether `pid` has cities and no Palace, which founding another does not
    /// bring back.
    pub(super) fn palace_passes_by_a_new_city(&self, pid: usize) -> bool {
        self.home_capital(pid).is_none()
            && self
                .cities
                .with_ids_for_owner(pid, |cities| !cities.is_empty())
    }

    /// Whether `city` has the Palace and a nuclear strike has not ruined it.
    #[inline]
    pub(super) fn palace_works(&self, city: &City) -> bool {
        self.city_has_palace(city) && !city.ruined.contains(&crate::name!("palace"))
    }

    /// The city of `pid`'s the host says has the Palace.
    fn observed_capital(&self, pid: usize) -> Option<&City> {
        self.observed_city_palaces
            .iter()
            .filter(|(_, here)| **here)
            .filter_map(|(id, _)| self.cities.get(id))
            .find(|city| city.owner == pid)
    }

    /// The city that holds `pid`'s Palace.
    pub(super) fn home_capital(&self, pid: usize) -> Option<&City> {
        self.observed_capital(pid).or_else(|| {
            let id = self.cities.palace_city_id(pid)?;
            (!self.observed_city_palaces.contains_key(&id)).then(|| &self.cities[&id])
        })
    }

    /// The continent of `pid`'s first city (`m_eHomeContinent`), which stays its
    /// home whoever holds that city and wherever the Palace goes. Only
    /// Phoenicia's Move Capital changes it.
    pub(crate) fn home_continent(&self, pid: usize) -> Option<usize> {
        self.players[pid].new_home_continent.or_else(|| {
            self.cities
                .values()
                .find(|city| city.is_capital && city.original_owner == pid)
                .or_else(|| self.observed_capital(pid))
                .and_then(|city| self.map.get(city.pos))
                .and_then(|tile| tile.continent)
        })
    }

    /// Phoenicia's Move Capital (`PROJECT_COTHON_CAPITAL_MOVE`): a city of
    /// Dido's with a Cothon and without the Palace, one city at a time.
    pub(super) fn may_move_the_palace_to(&self, pid: usize, city: &City) -> bool {
        let moves = Item::Project {
            project: crate::name!("cothon_capital_move"),
        };
        self.led_by_default(pid, "Phoenicia", "LEADER_DIDO")
            && city.owner == pid
            && !self.city_has_palace(city)
            && self.home_capital(pid).is_some()
            && self.cities.with_ids_for_owner(pid, |cities| {
                let mut others = cities.iter().filter(|id| **id != city.id);
                !others.any(|id| self.cities[id].queue.contains(&moves))
            })
    }

    /// Phoenicia has finished Move Capital in `city`: the Palace is there now,
    /// and so is home.
    pub(super) fn move_the_palace_to(&mut self, city: u32) {
        let (pid, at) = (self.cities[&city].owner, self.cities[&city].pos);
        for id in self.cities.ids_for_owner(pid) {
            self.seat_palace(id, id == city);
        }
        self.players[pid].new_home_continent = self.map.get(at).and_then(|tile| tile.continent);
    }

    /// A Palace that comes to a city stands whole.
    fn seat_palace(&mut self, city: u32, here: bool) {
        let city = self.cities.get_mut(&city).unwrap();
        city.palace = Some(here);
        city.ruined.remove(&crate::name!("palace"));
    }

    /// Whether `position` is on `pid`'s home continent.
    pub(super) fn on_home_continent(&self, pid: usize, position: Pos) -> bool {
        self.home_continent(pid).is_some_and(|home| {
            self.map.get(position).and_then(|tile| tile.continent) == Some(home)
        })
    }

    /// `city` is about to pass to `new`. Whether it has its owner's Palace. The
    /// host's word on where the Palaces of the two are ends here, so it is
    /// written down on the cities first.
    pub(super) fn palace_before_handover(&mut self, city: u32, new: usize) -> bool {
        let old = self.cities[&city].owner;
        let here = self.city_has_palace(&self.cities[&city]);
        if self.observed_city_palaces.is_empty() {
            return here;
        }
        for pid in [old, new] {
            if let Some(capital) = self.observed_capital(pid).map(|city| city.id) {
                self.cities.get_mut(&capital).unwrap().palace = Some(true);
            }
        }
        Arc::make_mut(&mut Arc::make_mut(&mut self.host).observed_city_palaces).retain(|id, _| {
            self.cities
                .get(id)
                .is_some_and(|city| city.owner != old && city.owner != new)
        });
        here
    }

    /// `city` has just passed from `old` to its new owner, and `had_palace` is
    /// what [`Self::palace_before_handover`] said.
    ///
    /// It has its new owner's Palace only if that owner had no other city, and
    /// the Free Cities have none at all. An original capital that is taken back
    /// is no different. The Palace of `old` goes to its most populous city, and
    /// of two as large to the older; one that is occupied is passed over, and if
    /// every one is, there is no Palace.
    pub(super) fn palace_after_handover(&mut self, city: u32, old: usize, had_palace: bool) {
        let new = self.cities[&city].owner;
        let only = self.cities.with_ids_for_owner(new, <[u32]>::len) == 1;
        let here = only && !self.players[new].is_free_city;
        self.seat_palace(city, here);
        if !had_palace {
            return;
        }
        let left = self.cities.ids_for_owner(old);
        let next = left
            .iter()
            .copied()
            .filter(|id| self.cities[id].occupied_from.is_none())
            .max_by_key(|id| (self.cities[id].pop, std::cmp::Reverse(*id)));
        for id in left {
            self.seat_palace(id, Some(id) == next);
        }
    }
}

#[cfg(test)]
mod tests;
