//! The World Congress's resolutions: when each can be proposed, and the amounts of
//! its two sides that a ruleset CIVVIS plays changes. The rest of what a side does
//! is in `src/game/congress.rs` and where each effect is felt.

use super::*;

/// One row of `Resolutions`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Resolution {
    /// `EarliestEra` and `LatestEra`, of the world.
    pub from_era: Option<usize>,
    pub to_era: Option<usize>,
    pub a: ResolutionSide,
    pub b: ResolutionSide,
}

/// What one side does to its target: rows of `ResolutionEffects`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct ResolutionSide {
    /// Military Advisory, for the units of the class.
    pub combat_strength: f64,
    /// Mercenary Companies, on what a soldier costs in the currency.
    pub soldier_cost_pct: f64,
    /// Heritage Organization, on the Great Works of the kind...
    pub work_tourism_pct: f64,
    /// ... which have no Tourism at all here.
    pub no_work_tourism: bool,
    /// Urban Development Treaty, toward the buildings of the district...
    pub district_building_production_pct: f64,
    /// ... which nobody may build here.
    pub bans_district_buildings: bool,
    /// Border Control Treaty: every new district of the player is a Culture Bomb.
    pub culture_bombs: bool,
    /// On the Gold the player pays for a tile.
    pub tile_price_pct: f64,
    /// Trade Policy, for each route another civilization sends the player: to the
    /// player's city, ...
    pub host_route_gold: f64,
    /// ... and to the city that sends it.
    pub guest_route_gold: f64,
    /// For each route the player sends abroad.
    pub own_route_gold: f64,
    /// Nobody trades with the player but city-states.
    pub embargo: bool,
}

impl Resolution {
    /// Whether it can be proposed in this era of the world.
    pub fn is_open_in(&self, era: usize) -> bool {
        self.from_era.is_none_or(|from| era >= from) && self.to_era.is_none_or(|to| era <= to)
    }

    pub fn side(&self, outcome: &str) -> &ResolutionSide {
        if outcome == "A" {
            &self.a
        } else {
            &self.b
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resolution_has_an_era_at_either_end_or_at_none() {
        let stock = &Rules::shipped().parameters.world_congress;
        let open =
            |id: &str| -> Vec<usize> { (2..=8).filter(|&era| stock[id].is_open_in(era)).collect() };
        assert_eq!(open("luxury_policy"), [2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(open("world_religion"), [2, 3, 4]);
        assert_eq!(open("espionage_pact"), [4, 5, 6]);
        assert_eq!(open("world_ideology"), [5, 6, 7, 8]);
        assert_eq!(stock.len(), 19);
    }

    #[test]
    fn the_league_drops_two_resolutions_and_moves_thirteen() {
        let league = &Rules::better_balanced_game().parameters.world_congress;
        let stock = &Rules::shipped().parameters.world_congress;
        let gone: Vec<&str> = stock
            .keys()
            .filter(|id| !league.contains_key(id.as_str()))
            .map(|id| id.as_str())
            .collect();
        assert_eq!(gone, ["public_relations", "world_religion"]);
        let moved = league
            .iter()
            .filter(|(id, now)| {
                let was = &stock[id.as_str()];
                (now.from_era, now.to_era) != (was.from_era, was.to_era)
            })
            .count();
        assert_eq!(moved, 13);
        assert!(league["world_ideology"].is_open_in(2));
        assert!(!league["migration_treaty"].is_open_in(4));
    }
}
