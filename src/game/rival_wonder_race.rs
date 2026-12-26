//! A rival chair finishes a wonder on the harness's word.
//!
//! Some wonders the simulated rivals finish far later than live ones, and the
//! measured seat takes what they leave. The Mahabodhi Temple is two of the
//! twenty Diplomatic points: live RHAI v5 has finished it in half of Deity
//! games by turn 110, the chairs in one of ten by turn 130
//! (`rival_war_pace::rival_mahabodhi`). A chair seldom can build it: it wants
//! a religion of its own, a Temple, and Woods beside the Holy Site.
//!
//! So the harness names the turn and this stands the wonder: in a city of
//! the chair best placed for it, on a legal site when it has one, with
//! everything a completion gives (the points, the Apostles, the moment). A
//! city of anybody's that was building it gives it up as the engine always
//! does (`give_up_a_lost_wonder`).

use super::*;

impl Game {
    /// The rival chair that finishes `wonder` when the harness says a live
    /// rival would have, or `None` when it stands already or no chair may hold
    /// it. A chair must have a city, and a religion of its own where the wonder
    /// asks for one. Of those, first one with a legal site, then one that has
    /// the civic or technology, then the lowest seat.
    pub fn rival_to_finish_wonder(&self, wonder: &str) -> Option<usize> {
        let (&name, spec) = self.rules.wonders.get_key_value(wonder)?;
        if self.wonder_built_name(name) {
            return None;
        }
        (0..self.players.len())
            .filter(|&pid| self.calibrated_rival_seat(pid) && self.players[pid].alive)
            .filter(|&pid| !spec.founded_religion || self.players[pid].religion.is_some())
            .filter(|&pid| !self.player_city_ids(pid).is_empty())
            .min_by_key(|&pid| {
                let sited = self.rival_wonder_site(pid, name).is_some_and(|site| site.2);
                let unlocked = self.unlocked(pid, &spec.tech, &spec.civic);
                (!sited, !unlocked, pid)
            })
    }

    /// Where `wonder` would stand for `pid`: the city, the tile, and whether
    /// the site is one the rules offer it today. Else ground the wonder may
    /// stand on with its prerequisites waived, else a free tile of its first
    /// city.
    fn rival_wonder_site(&self, pid: usize, wonder: Name) -> Option<(u32, Pos, bool)> {
        let spec = &self.rules.wonders[wonder];
        let cities = self.player_city_ids(pid);
        let legal = cities.iter().find_map(|&cid| {
            let site = self.wonder_sites_for(cid, wonder, spec, false);
            site.first().map(|&pos| (cid, pos, true))
        });
        let waived = || {
            cities.iter().find_map(|&cid| {
                let site = self.wonder_sites_for(cid, wonder, spec, true);
                site.first().map(|&pos| (cid, pos, false))
            })
        };
        let free = || {
            cities.iter().find_map(|&cid| {
                let mut tiles: Vec<Pos> = self
                    .map
                    .tiles
                    .iter()
                    .filter(|(&pos, tile)| {
                        let terrain = &self.rules.terrains[tile.terrain];
                        let natural = tile
                            .feature
                            .is_some_and(|feature| self.rules.features[feature].natural_wonder);
                        tile.owner_city == Some(cid)
                            && pos != self.cities[&cid].pos
                            && !terrain.water
                            && terrain.passable
                            && !natural
                            && tile.district.is_none()
                            && tile.district_foundation.is_none()
                            && tile.wonder.is_none()
                            && tile.wonder_foundation.is_none()
                    })
                    .map(|(&pos, _)| pos)
                    .collect();
                tiles.sort_by_key(|&pos| (self.wdist(pos, self.cities[&cid].pos), pos));
                tiles.first().map(|&pos| (cid, pos, false))
            })
        };
        legal.or_else(waived).or_else(free)
    }

    /// Stand `wonder` in a city of `pid` as finished this turn. `None` when it
    /// stands already or `pid` has no ground for it; else the city. See the
    /// module.
    pub fn rival_finishes_wonder(&mut self, pid: usize, wonder: &str) -> Option<u32> {
        let (&name, spec) = self.rules.wonders.get_key_value(wonder)?;
        if self.wonder_built_name(name) {
            return None;
        }
        let stands_on_a_feature = !spec.feature.is_empty();
        let (cid, pos, _) = self.rival_wonder_site(pid, name)?;
        self.clear_for_building(pos, stands_on_a_feature);
        self.stand_wonder(pid, cid, name, pos);
        Some(cid)
    }
}

#[cfg(test)]
mod tests;
