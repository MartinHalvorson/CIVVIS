//! What a lake counts for. The shipped rows know two tests: a plot beside
//! coast water (`REQUIREMENT_PLOT_ADJACENT_TO_COAST`), which a lake tile is,
//! and coastal land, which asks for the sea.
use super::*;

/// A capital whose surroundings are dry grassland, and one tile beside it.
fn dry_capital() -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, 4_131, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
        tile.riverside = false;
    }
    let shore = game.nbrs(game.cities[&city].pos)[0];
    (game, city, shore)
}

fn flood(game: &mut Game, at: Pos, water: &str) {
    game.map.tiles.get_mut(&at).unwrap().terrain = Name::new(water);
}

#[test]
fn a_lighthouse_houses_three_by_the_sea_and_by_a_lake() {
    for (water, more) in [("grassland", 1.0), ("coast", 3.0), ("lake", 3.0)] {
        let (mut game, city, shore) = dry_capital();
        install_test_district(&mut game, city, "harbor");
        flood(&mut game, shore, water);
        let before = game.city_housing(&game.cities[&city]);
        let there = game.cities.get_mut(&city).unwrap();
        there.buildings.push(crate::name!("lighthouse"));
        let after = game.city_housing(&game.cities[&city]);
        assert_eq!(after - before, more, "{water}");
    }
}

#[test]
fn sailing_wants_a_city_on_the_sea() {
    let eureka = Rules::embedded().techs["sailing"].boost.clone().unwrap();
    for (water, met) in [("grassland", false), ("lake", false), ("coast", true)] {
        let (mut game, _, shore) = dry_capital();
        flood(&mut game, shore, water);
        assert_eq!(game.boost_met(0, &eureka), met, "{water}");
    }
}

#[test]
fn an_aquatics_center_counts_a_wonder_by_a_lake() {
    let made = |water: &str| {
        let (mut game, city, _) = dry_capital();
        install_test_district(&mut game, city, "water_park");
        let site = game.map.tiles.keys().copied().last().unwrap();
        let beside = game.nbrs(site)[0];
        flood(&mut game, beside, water);
        let there = game.cities.get_mut(&city).unwrap();
        there.wonders.insert(crate::name!("oracle"), site);
        there.buildings.push(crate::name!("aquatics_center"));
        game.tourism_per_turn(0)
    };
    assert_eq!(made("lake"), made("coast"));
    assert_eq!(made("lake") - made("grassland"), 2.0);
}
