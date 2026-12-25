//! City rules whose shipped row says exactly which plot or city it is for.

use super::*;

/// Two players on bare Grassland, with no city yet.
fn board() -> Game {
    let mut game = Game::new_full(2, 44, 26, 7, 200, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "grassland".into();
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.river_edges = [false; 6];
    }
    game
}

fn found(game: &mut Game, pid: usize, col: i32, row: i32) -> u32 {
    game.found_city_for(pid, hex::offset_to_axial(col, row), None)
}

fn beside(game: &Game, city: u32) -> Pos {
    let center = game.cities[&city].pos;
    game.map.neighbors(center)[0]
}

/// `Districts.OnePerCity`, which the Spaceport's row leaves at its default.
#[cfg(any())]
fn a_city_has_one_spaceport() {
    let rules = Rules::embedded();
    assert_eq!(rules.districts["spaceport"].max_per_city, Some(1));
    assert_eq!(rules.districts["neighborhood"].max_per_city, None);
}

/// `Buildings.RequiresAdjacentRiver`: a lake is not enough.
#[cfg(any())]
fn a_palgum_needs_a_river() {
    let mut game = board();
    game.players[0].civ = "Babylon".to_string();
    let city = found(&mut game, 0, 10, 10);
    game.players[0].techs.insert(crate::name!("irrigation"));
    let water = beside(&game, city);
    game.map.tiles.get_mut(&water).unwrap().terrain = "lake".into();
    let palgum = Item::Building {
        building: crate::name!("palgum"),
    };
    assert!(!game.can_produce(0, city, &palgum));
    let center = game.cities[&city].pos;
    let bank = game.map.neighbors(center)[2];
    assert!(game.map.set_river_edge(center, bank, true));
    assert!(game.can_produce(0, city, &palgum));
}

/// `HALICARNASSUS_MAUSOLEUM_YIELD_MODIFIER`: `TERRAIN_COAST`, and no lake.
#[cfg(any())]
fn the_mausoleum_pays_on_the_coast_and_not_on_a_lake() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let water = beside(&game, city);
    let paid = |game: &mut Game, terrain: &str| {
        game.map.tiles.get_mut(&water).unwrap().terrain = terrain.into();
        let mut read = |wonder: bool| {
            let town = game.cities.get_mut(&city).unwrap();
            town.wonders.clear();
            if wonder {
                let site = town.pos;
                town.wonders
                    .insert(crate::name!("mausoleum_at_halicarnassus"), site);
            }
            let yields = game.player_tile_yields(0, water, &game.map.tiles[&water]);
            [yields.science, yields.culture, yields.faith]
        };
        let (without, with) = (read(false), read(true));
        [0, 1, 2].map(|index| with[index] - without[index])
    };
    assert_eq!(paid(&mut game, "coast"), [1.0; 3]);
    assert_eq!(paid(&mut game, "lake"), [0.0; 3]);
}

/// `AMUNDSEN_SNOW_*` ask each city for five Snow plots of its own.
#[cfg(any())]
fn the_research_station_doubles_only_in_a_snowy_city() {
    let mut game = board();
    let home = found(&mut game, 0, 10, 10);
    let snowy = found(&mut game, 0, 20, 10);
    let station = crate::name!("amundsen_scott_research_station");
    let site = beside(&game, home);
    let town = game.cities.get_mut(&home).unwrap();
    town.wonders.insert(station, site);
    let plots: Vec<Pos> = game.cities[&snowy].owned_tiles.clone();
    for pos in plots.iter().take(5) {
        game.map.tiles.get_mut(pos).unwrap().terrain = "snow".into();
    }
    let pct = |game: &Game, city: u32| {
        let mut pct = Yields::default();
        let city = &game.cities[&city];
        let player = &game.players[0];
        game.add_empire_wonder_city_pct(city, player, CityYieldNames::get(), &mut None, &mut pct);
        (pct.science, pct.production)
    };
    assert_eq!(pct(&game, home), (20.0, 10.0));
    assert_eq!(pct(&game, snowy), (40.0, 20.0));
    game.map.tiles.get_mut(&plots[0]).unwrap().terrain = "tundra".into();
    assert_eq!(pct(&game, snowy), (20.0, 10.0));
}

/// `COLOSSEUM_IDENTITY`: within six plots of the wonder, not of its city.
#[cfg(any())]
fn the_colosseum_steadies_cities_near_its_own_plot() {
    let mut game = board();
    let home = found(&mut game, 0, 10, 10);
    let town = found(&mut game, 0, 18, 10);
    let loyalty = |game: &mut Game, site: Option<Pos>| {
        let wonders = &mut game.cities.get_mut(&home).unwrap().wonders;
        wonders.clear();
        wonders.extend(site.map(|site| (crate::name!("colosseum"), site)));
        game.city_loyalty_per_turn(&game.cities[&town])
    };
    let near = hex::offset_to_axial(12, 10);
    let far = hex::offset_to_axial(9, 10);
    let without = loyalty(&mut game, None);
    // Its Amenities reach the town from the same plots.
    assert!(loyalty(&mut game, Some(near)) >= without + 2.0);
    assert_eq!(loyalty(&mut game, Some(far)), without);
}

/// The Capital's Citizens press for one more, and the Capital is where the
/// Palace is.
#[cfg(any())]
fn the_palace_takes_its_pressure_along_when_it_moves() {
    let mut game = board();
    let first = found(&mut game, 0, 10, 10);
    let second = found(&mut game, 0, 18, 10);
    let pressure = |game: &Game, city: u32| {
        game.citizen_pressure_source(0, &game.cities[&city], None)
            .unwrap()
            .0
    };
    assert_eq!(pressure(&game, first), pressure(&game, second) + 1.0);
    let before = pressure(&game, second);
    game.cities.get_mut(&first).unwrap().owner = 1;
    assert!(game.city_has_palace(&game.cities[&second]));
    assert_eq!(pressure(&game, second), before + 1.0);
}

/// `TRAIT_PLANT_MEDIEVAL_WOODS`.
#[cfg(any())]
fn vietnam_plants_woods_at_medieval_faires() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let plot = beside(&game, city);
    let plants = |game: &Game| {
        let operations = game.builder_operations(0, plot);
        operations
            .iter()
            .any(|operation| operation == "plant_woods")
    };
    game.players[0].civ = "Vietnam".to_string();
    assert!(!plants(&game));
    game.players[0]
        .civics
        .insert(crate::name!("medieval_faires"));
    assert!(plants(&game));
    game.players[0].civ = "Rome".to_string();
    assert!(!plants(&game));
}

/// `TRAIT_FAITH_ARCHAEOLOGIST` and `TRAIT_FAITH_MUSEUM_ARTIFACT`.
#[cfg(any())]
fn ethiopia_buys_archaeology_with_faith() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let square = beside(&game, city);
    game.map.tiles.get_mut(&square).unwrap().district = Some(crate::name!("theater_square"));
    let town = game.cities.get_mut(&city).unwrap();
    town.districts
        .insert(crate::name!("theater_square"), square);
    town.buildings.push(crate::name!("amphitheater"));
    let civics: Vec<Name> = game.rules.civics.keys().cloned().collect();
    game.players[0].civics.extend(civics);
    game.players[0].faith = 100_000.0;
    let museum = crate::name!("archaeological_museum");
    let offered = |game: &Game, wanted: &str| {
        game.legal_actions(0).iter().any(|action| match action {
            Action::Buy { unit, currency, .. } => unit == wanted && currency == "faith",
            Action::BuyBuilding {
                building, currency, ..
            } => building == wanted && currency == "faith",
            _ => false,
        })
    };
    for (civ, buys) in [("Rome", false), ("Ethiopia", true)] {
        game.players[0].civ = civ.to_string();
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .retain(|b| *b != museum);
        assert_eq!(offered(&game, "archaeological_museum"), buys, "{civ}");
        game.cities.get_mut(&city).unwrap().buildings.push(museum);
        assert_eq!(offered(&game, "archaeologist"), buys, "{civ}");
    }
}

/// Moksha's Divine Architect sells a district for 2 Faith a Production where
/// Reyna's Contractor asks 4 Gold. The menu, the quote and the bill agree, on a
/// multiple of 5.
#[cfg(any())]
fn a_district_costs_half_as_much_faith_as_gold() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    game.turn = 10;
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].governor_roster.insert(
        "moksha".to_string(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::from(["divine_architect".to_string()]),
        },
    );
    game.sync_governor_cities(0);
    let production = game.district_cost_for_placement(0, "campus", true);
    let faith = game.district_purchase_cost(0, city, "campus", "faith");
    assert_eq!(faith, (production * 2.0 / 5.0).floor() * 5.0);
    let gold = game.district_purchase_cost(0, city, "campus", "gold");
    assert_eq!(gold, (production * 4.0 / 5.0).floor() * 5.0);
    let offer = |game: &Game| {
        game.legal_actions(0).into_iter().find(
            |action| matches!(action, Action::BuyDistrict { district, .. } if district == "campus"),
        )
    };
    game.players[0].faith = faith - 1.0;
    assert_eq!(offer(&game), None);
    game.players[0].faith = faith;
    let bought = offer(&game).expect("he can just afford it");
    game.apply(0, &bought).unwrap();
    assert_eq!(game.players[0].faith, 0.0);
    assert!(game.cities[&city]
        .districts
        .contains_key(crate::name!("campus")));
}
