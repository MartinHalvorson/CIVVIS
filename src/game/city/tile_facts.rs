//! Whether a city's tiles may read otherwise than they did.
//!
//! What a tile pays and how it looks to visitors come from the tile, those
//! around it, and what the city that has it and that city's owner bring to all
//! their tiles alike. [`Game::tile_facts`] is that last part: a tile that nobody
//! wrote on, beside none that anybody did, reads as before while the facts of
//! every city that has one of them are the same.
//!
//! Three things ask more of a city or of the map, and are left to the caller:
//! a district, an improvement only one civilization or city-state has, and a
//! drought.

use super::parks::CityAppeal;
use super::*;

/// What a city and its owner bring to the reading of its tiles.
pub(crate) struct TileFacts {
    owner: usize,
    name: String,
    /// The technologies and civics the owner has that tell of land.
    knowledge: u64,
    appeal: CityAppeal,
    bonuses: Arc<CityTileBonuses>,
}

impl TileFacts {
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        (self.owner, self.knowledge, self.appeal) == (other.owner, other.knowledge, other.appeal)
            && self.name == other.name
            && self.bonuses.pays_as(&other.bonuses)
    }
}

impl Game {
    pub(crate) fn tile_facts(&self, city: &City) -> TileFacts {
        TileFacts {
            owner: city.owner,
            name: city.name.clone(),
            knowledge: self.land_knowledge_key(city.owner),
            appeal: self.city_appeal(city),
            bonuses: self.kept_tile_bonuses(city),
        }
    }

    /// Whether `tile`, which a city has, asks more than [`TileFacts`] holds.
    pub(crate) fn asks_beyond_its_facts(&self, tile: &crate::world::Tile) -> bool {
        tile.drought
            || tile.district.is_some()
            || tile.improvement.is_some_and(|improvement| {
                (self.rules.improvements.get_interned(improvement))
                    .is_none_or(|spec| spec.unique_to.is_some())
            })
    }
}
