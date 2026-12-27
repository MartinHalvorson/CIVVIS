//! A city that falls or is razed out of sight changes on every map that shows it.
//!
//! Civilization VI hangs a banner over every city on ground a player has
//! explored, seen now or not, and keeps it under the owner's number and the
//! city's (`Expansion2/UI/CityBanners/CityBannerManager.lua`). A city that
//! changes hands leaves the old owner's list and joins the new one's:
//! `OnCityRemovedFromMap` takes the old banner down, `OnCityAddedToMap` puts up
//! one in the new owner's colors with the population it has then, and
//! `SetFogState` hides it only on ground never explored. A razed city's banner
//! comes down. A founding on explored ground shows the same way
//! (`refresh_visibility_snapshot`).
//!
//! A seat used to keep the last owner it had seen there. It traded with an enemy
//! in a friend's old city, walked units at a border it was looking at and took
//! for open, and lost its own fallen cities from the map, for they were still its
//! own in its memory. What a player must be there to see stays as it was last
//! seen: hit points, walls and districts.

use super::*;

impl Game {
    /// `cid` has just come to its owner: every seat that knows the city learns whose it is.
    pub(super) fn show_the_new_owner(&mut self, cid: u32) {
        let city = &self.cities[&cid];
        let (owner, pop, palace) = (city.owner, city.pop, city.palace);
        let occupied_from = city.occupied_from;
        for pid in self.seats_that_remember(cid) {
            let seat = self.players.sight_mut(pid).memory();
            let memory = seat.remembered_cities.get_mut(&cid).unwrap();
            memory.owner = owner;
            memory.pop = pop;
            memory.palace = palace;
            memory.occupied_from = occupied_from;
            // Whether it is kept or razed is still between the captor and the game.
            memory.captured_from = None;
            self.forget_last_snapshot_of(pid);
        }
    }

    /// `cid` is no more: no seat's map shows it.
    pub(super) fn take_down_the_banner(&mut self, cid: u32) {
        for pid in self.seats_that_remember(cid) {
            let seat = self.players.sight_mut(pid).memory();
            seat.remembered_cities.remove(&cid);
            self.forget_last_snapshot_of(pid);
        }
    }

    fn seats_that_remember(&self, cid: u32) -> Vec<usize> {
        let knows = |seat: &&Player| seat.remembered_cities.contains_key(&cid);
        self.players.iter().filter(knows).map(|p| p.id).collect()
    }
}

#[cfg(test)]
mod tests;
