//! `governors-seek-chops-adjacencies-and-builders`: match Magnus, Liang,
//! Reyna, and Moksha city placement to their real board payoffs.
//!
//! **Why this matters.**
//! Existing `governor_placement.rs` already optimizes Amani (City-State flips),
//! Curator Pingala (Great Works), and Vertical Integration Magnus (overlapping
//! Industrial Zones), while `policies.rs` leaves the remaining four governors
//! on coarse generic formulas:
//! - **Magnus** ignores unimproved choppable Woods/Rainforest/Marsh and
//!   harvestable Bonus resources (`groundbreaker`: +50% chop yields — directly
//!   feeding the high-leverage early Production curve!), ignores incoming
//!   domestic Trade Routes (`surplus_logistics`: +2 Food/route + +20% Growth),
//!   and ignores cities training strategic-resource military units
//!   (`black_marketeer`: -80% strategic cost).
//! - **Liang** ignores whether a city is actually training Builders or has a
//!   large unimproved tile backlog (`guildmaster`: +1 free Builder charge per
//!   Builder!), ignores active District queues (`zoning_commissioner`: +20%
//!   District Production), and ignores unimproved Coastal/Lake tiles for
//!   Fisheries (`aquaculture`).
//! - **Reyna** ignores real Harbor + Commercial Hub adjacency Gold
//!   (`harbormaster`: +100% adjacency Gold), ignores unimproved appeal/feature
//!   tiles (`forestry_management`: +2 Gold +1 Appeal/tile), ignores foreign
//!   Trade Routes (`tax_collector`), ignores Spaceport/district Gold-buy
//!   targets (`contractor`), and ignores renewable Power sources
//!   (`renewable_subsidizer`: +2 Power/+2 Gold each).
//! - **Moksha** ignores Holy Site + Temple Apostle-spawning hubs
//!   (`patron_saint`: extra promotion on Apostles/Monks), ignores Faith-buy
//!   Spaceport/core-district targets (`divine_architect`), and ignores
//!   specialty-district building counts (`citadel_of_god`).
//!
//! Opt-in (`governors_seek_chops_adjacencies_and_builders = false`) and gated
//! on `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;
use std::collections::BTreeSet;

impl AdvancedAi {
    /// Additional `choose_governor_city` score for Magnus, Liang, Reyna, and
    /// Moksha based on real tile/district/queue/route payoffs. Zero when the
    /// gene is off or `plays_planning_rules()` is false.
    pub(super) fn governor_board_placement_bonus(
        &self,
        g: &Game,
        pid: usize,
        city_id: u32,
        governor: &str,
        gov_promos: Option<&BTreeSet<String>>,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.governors_seek_chops_adjacencies_and_builders || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(city) = g.cities.get(&city_id).filter(|c| c.owner == pid) else {
            return 0.0;
        };
        let has_promo = |p: &str| gov_promos.is_some_and(|set| set.contains(p));

        match governor {
            "magnus" => {
                let mut chop_tiles = 0usize;
                for pos in &city.owned_tiles {
                    let tile = &g.map.tiles[pos];
                    if tile.district.is_some()
                        || tile.district_foundation.is_some()
                        || tile.improvement.is_some()
                    {
                        continue;
                    }
                    let choppable_feature = matches!(
                        tile.feature.as_deref(),
                        Some("woods" | "rainforest" | "marsh")
                    );
                    let bonus_res = tile.resource.is_some_and(|res| {
                        g.rules
                            .resources
                            .get(res)
                            .is_some_and(|spec| spec.class == "bonus")
                    });
                    if choppable_feature || bonus_res {
                        chop_tiles += 1;
                    }
                }
                let chop_weight = match city.queue.first() {
                    Some(Item::Wonder { .. }) => 38.0,
                    Some(Item::District { district, .. })
                        if g.district_family(*district) == "spaceport" =>
                    {
                        40.0
                    }
                    Some(Item::Unit { unit }) if unit == "settler" => 32.0,
                    _ => 22.0,
                };
                let chop_bonus = (chop_tiles.min(8) as f64) * chop_weight;

                let incoming_domestic = if has_promo("surplus_logistics") {
                    g.routes
                        .iter()
                        .filter(|r| {
                            r.owner == pid
                                && r.dest == city_id
                                && g.cities.get(&r.origin).is_some_and(|c| c.owner == pid)
                        })
                        .count() as f64
                        * 45.0
                } else {
                    0.0
                };

                let strategic_unit_bonus = if has_promo("black_marketeer") {
                    match city.queue.first() {
                        Some(Item::Unit { unit })
                            if g.rules
                                .units
                                .get(*unit)
                                .is_some_and(|u| u.requires_resource.is_some()) =>
                        {
                            180.0
                        }
                        _ => 0.0,
                    }
                } else {
                    0.0
                };

                chop_bonus + incoming_domestic + strategic_unit_bonus
            }

            "liang" => {
                let mut unimproved_land = 0usize;
                let mut unimproved_water = 0usize;
                for pos in &city.owned_tiles {
                    if *pos == city.pos {
                        continue;
                    }
                    let tile = &g.map.tiles[pos];
                    if tile.district.is_some()
                        || tile.district_foundation.is_some()
                        || tile.improvement.is_some()
                    {
                        continue;
                    }
                    if matches!(tile.terrain.as_str(), "coast" | "lake") {
                        unimproved_water += 1;
                    } else if !g.rules.is_water(tile) && tile.terrain != "mountain" {
                        unimproved_land += 1;
                    }
                }
                let training_builder = matches!(
                    city.queue.first(),
                    Some(Item::Unit { unit }) if unit == "builder"
                );
                let builder_bonus = if training_builder { 260.0 } else { 0.0 }
                    + (unimproved_land.min(8) as f64) * 18.0;

                let district_bonus = if has_promo("zoning_commissioner") {
                    match city.queue.first() {
                        Some(Item::District { .. }) => 190.0,
                        _ => 45.0,
                    }
                } else {
                    0.0
                };

                let fishery_bonus = if has_promo("aquaculture") {
                    (unimproved_water.min(6) as f64) * 28.0
                } else {
                    0.0
                };

                builder_bonus + district_bonus + fishery_bonus
            }

            "reyna" => {
                // Harbor + Commercial Hub adjacency Gold (doubled by Harbormaster).
                let mut trade_district_gold = 0.0;
                for (d, pos) in &city.districts {
                    let family = g.district_family(*d);
                    if !matches!(family.as_str(), "commercial_hub" | "harbor") {
                        continue;
                    }
                    let tile = &g.map.tiles[pos];
                    if tile.pillaged {
                        continue;
                    }
                    let placed = tile.district.unwrap_or(*d);
                    let base = g.rules.districts[placed].yields.gold;
                    let paid = g.district_yields(placed, *pos).gold;
                    trade_district_gold += (paid - base).max(0.0);
                }
                let harbor_mult = if has_promo("harbormaster") {
                    52.0
                } else {
                    24.0
                };
                let adj_bonus = trade_district_gold * harbor_mult;

                // Forestry Management: +2 Gold and +1 Appeal per unimproved feature.
                let mut unimproved_features = 0usize;
                let mut renewables = 0usize;
                for pos in &city.owned_tiles {
                    let tile = &g.map.tiles[pos];
                    if tile.pillaged {
                        continue;
                    }
                    if tile.improvement.is_none()
                        && tile.district.is_none()
                        && matches!(
                            tile.feature.as_deref(),
                            Some("woods" | "rainforest" | "marsh")
                        )
                    {
                        unimproved_features += 1;
                    }
                    if tile.improvement.as_deref().is_some_and(|imp| {
                        matches!(
                            imp,
                            "solar_farm" | "wind_farm" | "offshore_wind_farm" | "geothermal_plant"
                        )
                    }) {
                        renewables += 1;
                    }
                }
                if city
                    .buildings
                    .iter()
                    .any(|b| b.as_str() == "hydroelectric_dam")
                {
                    renewables += 1;
                }
                let forestry_bonus = if has_promo("forestry_management") {
                    let weight = if strategy == GrandStrategy::Culture {
                        44.0
                    } else {
                        26.0
                    };
                    (unimproved_features.min(10) as f64) * weight
                } else {
                    0.0
                };

                // Tax Collector: +3 Gold per foreign trade route through this city.
                let route_bonus = if has_promo("tax_collector") {
                    let foreign_routes = g
                        .routes
                        .iter()
                        .filter(|r| {
                            (r.origin == city_id
                                && g.cities.get(&r.dest).is_some_and(|c| c.owner != pid))
                                || (r.dest == city_id
                                    && g.cities.get(&r.origin).is_some_and(|c| c.owner != pid))
                        })
                        .count();
                    foreign_routes as f64 * 35.0
                } else {
                    0.0
                };

                // Contractor: Gold-buying a Spaceport or key district.
                let contractor_bonus = if has_promo("contractor") && g.players[pid].gold >= 900.0 {
                    let has_spaceport = g.city_has_district_family(city, crate::name!("spaceport"));
                    let wants_pad = (strategy == GrandStrategy::Science
                        || self.victory_target == Some(VictoryTarget::Science))
                        && g.players[pid].techs.contains(&crate::name!("rocketry"))
                        && !has_spaceport;
                    if wants_pad {
                        220.0 + g.city_yields(city_id).production * 8.0
                    } else if city.districts.len() < 2 {
                        90.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                let renewable_bonus = if has_promo("renewable_subsidizer") {
                    renewables as f64 * 55.0
                } else {
                    0.0
                };

                adj_bonus + forestry_bonus + route_bonus + contractor_bonus + renewable_bonus
            }

            "moksha" => {
                let has_holy = g.city_has_district_family(city, crate::name!("holy_site"));
                let has_temple = city
                    .buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, crate::name!("temple")));
                // Patron Saint grants an extra promotion to Apostles/Monks trained here.
                let patron_saint_bonus = if has_holy && has_temple {
                    if has_promo("patron_saint") {
                        300.0
                    } else if strategy == GrandStrategy::Religion {
                        120.0
                    } else {
                        40.0
                    }
                } else {
                    0.0
                };

                // Divine Architect: Faith-buy a Spaceport or key district.
                let architect_bonus = if has_promo("divine_architect")
                    && g.players[pid].faith >= 800.0
                {
                    let has_spaceport = g.city_has_district_family(city, crate::name!("spaceport"));
                    let wants_pad = (strategy == GrandStrategy::Science
                        || self.victory_target == Some(VictoryTarget::Science))
                        && g.players[pid].techs.contains(&crate::name!("rocketry"))
                        && !has_spaceport;
                    if wants_pad {
                        260.0 + g.city_yields(city_id).production * 8.0
                    } else if city.districts.len() < 2 {
                        110.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                // Citadel of God: scales with specialty district buildings.
                let citadel_bonus = if has_promo("citadel_of_god") {
                    city.districts.len() as f64 * 35.0
                } else {
                    0.0
                };

                patron_saint_bonus + architect_bonus + citadel_bonus
            }

            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
