//! Balanced capital yields for BBG teams and free-for-alls.
//!
//! BBG 7.5.1, scripts/bbg_script.lua:856–986 (OnBCYCityBuiltStandard)
//! uses Hill_CutOffYieldValues on flats as well as hills. Those six values
//! are 2 Food, 2 Production, zero otherwise. Firaxis already guarantees
//! 2 Food and 1 Production. The only possible grant is one Production.
//! This is a city modifier. A civ bonus or a neighbouring wonder still
//! stacks, and neither counts as the ground on which the city was founded.

mod ffa;

use super::*;
use crate::world::Tile;

const TARGET: f64 = 2.0;

fn exceeds_cutoff(y: Yields) -> bool {
    y.food > CITY_CENTER_FOOD
        || y.production > TARGET
        || y.science > 0.0
        || y.gold > 0.0
        || y.culture > 0.0
        || y.faith > 0.0
}

impl Game {
    /// BBG's CityBuilt handler includes the first city of a city-state.
    /// Its Palace is real, but it has no domination capital or team slot.
    #[inline]
    pub(super) fn league_founding_capital(&self, city: &City) -> bool {
        if city.is_capital {
            return self.league_team_seat(city.owner);
        }
        self.base_ruleset.uses_bbg()
            && self.players[city.owner].is_city_state()
            && city.original_owner == city.owner
            && self.city_has_palace(city)
            && self.players.iter().any(|p| self.league_team_seat(p.id))
    }

    pub(super) fn league_capital_production(&self, owner: usize, tile: &Tile) -> f64 {
        if !matches!(
            tile.terrain.as_str(),
            "grassland" | "plains" | "desert" | "tundra" | "snow"
        ) {
            return 0.0;
        }
        // CalculateBaseYield reads terrain, hills, any surviving feature
        // and the deposit. It excludes player, disaster and district yields.
        let ground = self.rules.tile_yields(&Tile {
            improvement: None,
            resource: None,
            ..*tile
        });
        let gap = |production: f64| (TARGET - production.max(CITY_CENTER_PRODUCTION)).max(0.0);
        let Some(resource) = tile.resource else {
            // Without a resource BBG fills a shortfall independently.
            return gap(ground.production);
        };
        let spec = &self.rules.resources[resource];
        let mut full = ground;
        full.add(spec.yields);
        let hidden = spec.class == "strategic" && !self.resource_visible_to(owner, resource);
        if exceeds_cutoff(full) || (full.food == CITY_CENTER_FOOD && full.production == TARGET) {
            // An above-budget deposit, or one worth exactly 2/2, receives
            // only the temporary compensation before its reveal.
            return if hidden && !exceeds_cutoff(ground) {
                gap(ground.production)
            } else {
                0.0
            };
        }
        if hidden && full.production < TARGET {
            gap(ground.production)
        } else {
            gap(full.production)
        }
    }
}

#[cfg(test)]
mod tests;
