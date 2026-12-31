//! What a building of the league would pay on the plots and Trade Routes of its city.
//!
//! The league's Water Mill gives 1 Production to every Farm of its city, its Shipyard
//! pays for bare Coast and Fisheries, and its Bank and Stock Exchange add Gold to every
//! route that starts in the city or comes to it. The building's own row says none of it.
//!
//! EXPERIMENT: by the coin `exp_mills`.
use super::*;

pub(super) fn league_building_yields(
    g: &Game,
    city: &crate::game::City,
    spec: &crate::rules::BuildingSpec,
) -> Yields {
    let mut yields = Yields::default();
    let coin = g.players[city.owner].counters.contains_key("exp_mills");
    if !coin || !g.base_ruleset.uses_bbg() {
        return yields;
    }
    let of = |effect: Name| spec.effects.get_name(effect).unwrap_or(0.0);
    let farm = of(crate::name!("farm_production"));
    let terrace = of(crate::name!("terrace_farm_production"));
    let fishery = of(crate::name!("fishery_production"));
    let coast = of(crate::name!("unimproved_coast_production"));
    if farm + terrace + fishery + coast > 0.0 {
        let worked = &g.city_citizen_plan(city.id).worked_tiles;
        let mut farms = 0.0;
        for pos in &city.owned_tiles {
            let Some(tile) = g.map.get(*pos) else {
                continue;
            };
            let improvement = tile.improvement.filter(|_| !tile.pillaged);
            let near = g.wdist(city.pos, *pos) <= 3;
            if improvement == Some(crate::name!("farm")) && near {
                // A citizen moves to a Farm that pays more.
                farms += farm;
            } else if improvement == Some(crate::name!("terrace_farm")) && near {
                farms += terrace;
            } else if !worked.contains(pos) {
                continue;
            } else if improvement == Some(crate::name!("fishery")) {
                yields.production += fishery;
            } else if tile.improvement.is_none()
                && [crate::name!("coast"), crate::name!("lake")].contains(&tile.terrain)
            {
                yields.production += coast;
            }
        }
        yields.production += farms.min(farm.max(terrace) * city.pop as f64);
    }
    let sent = of(crate::name!("origin_route_gold"));
    let received = of(crate::name!("destination_route_gold"));
    if sent + received > 0.0 {
        for route in g.routes.iter().filter(|route| route.owner == city.owner) {
            if route.origin == city.id {
                yields.gold += sent;
            }
            if route.dest == city.id {
                yields.gold += received;
            }
        }
    }
    yields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::BaseRuleset;

    #[test]
    fn mills_count_farms_and_banks_count_routes_by_the_coin() {
        let mut g = Game::new_full(2, 24, 16, 86_942, 200, 0, false);
        g.base_ruleset = BaseRuleset::Bbg;
        g.rules = crate::rules::Rules::base(BaseRuleset::Bbg);
        let everywhere: Vec<_> = g.map.tiles.keys().copied().collect();
        for pos in everywhere {
            let mut tile = crate::world::Tile::new(pos);
            tile.terrain = crate::name!("grassland");
            *g.map.tiles.get_mut(&pos).unwrap() = tile;
        }
        let home = g.place_city(0, (6, 8), None);
        let other = g.place_city(0, (12, 8), None);
        g.cities.get_mut(&home).unwrap().pop = 2;
        for pos in g.nbrs((6, 8)).into_iter().take(3) {
            g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
        }
        for (origin, dest) in [(home, other), (other, home), (home, other)] {
            g.routes.push(crate::game::TradeRoute {
                origin,
                dest,
                owner: 0,
                ends: 60,
            });
        }
        g.board_written();
        let paid = |g: &Game, building: &str| {
            league_building_yields(g, &g.cities[&home], &g.rules.buildings[building])
        };
        assert_eq!(paid(&g, "water_mill"), Yields::default());
        g.players[0].counters.insert("exp_mills".to_string(), 1);
        // Three Farms and two citizens.
        assert_eq!(paid(&g, "water_mill").production, 2.0);
        g.cities.get_mut(&home).unwrap().pop = 5;
        assert_eq!(paid(&g, "water_mill").production, 3.0);
        assert_eq!(paid(&g, "bank").gold, 5.0);
        assert_eq!(paid(&g, "stock_exchange").gold, 10.0);
        assert_eq!(paid(&g, "library"), Yields::default());
    }
}
