//! Tribal Villages and Barbarian Outposts that borders reach.
//!
//! A tile that joins a city keeps neither. Over 600 live games none of 1,816
//! Outposts and 2 of 2,561 villages stood on owned land, and both went in the
//! moment a city was founded on or beside them, or the tile was bought.
//!
//! The new owner is paid. A village gives its usual reward, except those the
//! shipped table marks `RequiresUnit`. An Outpost gives its Gold, but it does
//! not count as cleared: none of 10 inspired Military Tradition, where 218 of
//! 248 that a unit walked into did.

use super::*;

impl Game {
    /// `gained` has just joined the city `cid`: take what stood there.
    pub(super) fn take_sites_inside(&mut self, cid: u32, gained: &[Pos]) {
        let owner = self.cities[&cid].owner;
        // What a city-state gets has never been seen, so it gets nothing.
        let paid = !self.players[owner].is_minor && !self.players[owner].is_barbarian;
        for &pos in gained {
            let site = self.map.get(pos).and_then(|tile| tile.improvement);
            match site.as_deref() {
                Some("goody_hut") => {
                    self.map.tiles.get_mut(&pos).unwrap().improvement = None;
                    if paid {
                        self.roll_goody_reward(owner, None, pos);
                    }
                }
                Some("barbarian_camp") => {
                    self.remove_barbarian_camp(pos);
                    if paid {
                        // In full at every speed, unlike the Outpost a unit
                        // clears: Online paid 50 at Prince, 45 at King and 30
                        // at Deity, twice what the same games paid a unit.
                        self.players[owner].gold += 50.0 + self.human_camp_gold(owner);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
