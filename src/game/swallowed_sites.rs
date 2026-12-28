//! What goes from a tile when it changes hands, or when the ground under it
//! changes.
//!
//! **Borders** take Tribal Villages and Barbarian Outposts. A tile that joins a
//! city keeps neither. Over 600 live games none of 1,816
//! Outposts and 2 of 2,561 villages stood on owned land, and both went in the
//! moment a city was founded on or beside them, or the tile was bought.
//!
//! The new owner is paid. A village gives its usual reward, except those the
//! shipped table marks `RequiresUnit`. An Outpost gives its Gold, but it does
//! not count as cleared: none of 10 inspired Military Tradition, where 218 of
//! 248 that a unit walked into did.
//!
//! **Fire and Volcanic Soil** take what stood there for the feature they
//! replace. In the same games every one of 583 Lumber Mills, 8 villages and 7
//! Outposts went when their woods caught fire, and all 429 Mines, Plantations
//! and Camps on a resource stayed. Volcanic Soil took 42 of 42 Lumber Mills.

use super::*;

impl Game {
    /// `gained` has just joined the city `cid`: take what stood there.
    pub(super) fn take_sites_inside(&mut self, cid: u32, gained: &[Pos]) {
        let owner = self.cities[&cid].owner;
        // What a city-state gets has never been seen, so it gets nothing.
        let paid = self.players[owner].is_major();
        for &pos in gained {
            let site = self.map.get(pos).and_then(|tile| tile.improvement);
            match site.as_deref() {
                Some("mahavihara") if self.base_ruleset.uses_bbg() => {
                    self.first_mahavihara_technology(owner, pos);
                }
                Some("goody_hut") => {
                    self.map.tiles.get_mut(&pos).unwrap().improvement = None;
                    if paid {
                        self.roll_goody_reward(owner, None, pos);
                        // As one a unit enters does (`60be24`): 13 of 13 logged ones.
                        self.add_historic_moment(owner, "MOMENT_GOODY_HUT_TRIGGERED");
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

    /// The feature at `pos` was `was` and has just been replaced. Drops an
    /// improvement that stood on it and has no place on what is there now, and
    /// says whether it did.
    pub(super) fn drop_improvement_off_its_ground(&mut self, pos: Pos, was: Name) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let Some(improvement) = tile.improvement else {
            return false;
        };
        let Some(spec) = self.rules.improvements.get_interned(improvement) else {
            return false;
        };
        let listed = |feature: Name| {
            spec.feature.contains(&feature)
                || spec.feature_after_civic.contains_key(feature.as_str())
        };
        let works_the_resource = tile.resource.is_some_and(|resource| {
            spec.resources.contains(&resource)
                || self
                    .rules
                    .resources
                    .get(resource.as_str())
                    .is_some_and(|resource| resource.improvement == improvement.as_str())
        });
        if !listed(was) || tile.feature.is_some_and(listed) || works_the_resource {
            return false;
        }
        if improvement == crate::name!("barbarian_camp") {
            self.remove_barbarian_camp(pos);
        }
        let tile = self.map.tiles.get_mut(&pos).unwrap();
        tile.improvement = None;
        tile.pillaged = false;
        true
    }
}

#[cfg(test)]
mod tests;
