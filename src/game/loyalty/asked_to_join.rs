//! A city that Loyalty brings to a civilization asks to join it.
//!
//! The game puts "Keep or Free City" to its new owner
//! (`ENDTURN_BLOCKING_CONSIDER_DISLOYAL_CITY`, `DisloyalCityChooser.lua`). The
//! city is theirs meanwhile, and only the end of the turn waits for the answer.
//! In 63 of 66 live turns that ended without one the city stayed, and the
//! moment for it came with the next turn.
//!
//! A refused city "will remain a Free City. This city will be immune to Loyalty
//! pressure from your cities and governors, and will not ask to join your
//! civilization again" (`LOC_DISLOYAL_CITY_CHOOSER_REFUSE_EXPLANATION`).

use super::*;

impl Game {
    /// The answers `pid` may still give this turn to the cities that asked.
    pub(in crate::game) fn asking_city_actions(&self, pid: usize) -> Vec<Action> {
        self.player_city_ids(pid)
            .into_iter()
            .filter(|city| self.cities[city].asks_to_join)
            .flat_map(|city| [Action::KeepCity { city }, Action::RefuseCity { city }])
            .collect()
    }

    /// Take in a city that asked, and mark the moment.
    pub(in crate::game) fn welcome_city(&mut self, pid: usize, cid: u32) {
        let city = self.cities.get_mut(&cid).unwrap();
        city.asks_to_join = false;
        if city.original_owner == pid {
            self.mark_homecoming(cid);
        }
        self.add_historic_moment(pid, "MOMENT_CITY_TRANSFERRED_DISLOYAL_FREE_CITY");
    }

    /// A turn that ends without an answer keeps the city.
    pub(in crate::game) fn welcome_the_cities_that_asked(&mut self, pid: usize) {
        for cid in self.player_city_ids(pid) {
            if self.cities[&cid].asks_to_join {
                self.welcome_city(pid, cid);
            }
        }
    }

    /// Send a city that asked back to the Free Cities, for good.
    pub(in crate::game) fn do_refuse_city(&mut self, pid: usize, cid: u32) -> Result<(), String> {
        let city = self.cities.get(&cid).ok_or("no such city")?;
        if city.owner != pid || !city.asks_to_join {
            return Err("that city is not asking to join you".into());
        }
        self.revolt_to_free_cities(cid, FREE_CITY_DEFENDERS);
        self.cities.get_mut(&cid).unwrap().refused_by.insert(pid);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
