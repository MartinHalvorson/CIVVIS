//! What one pillaging roll takes from a district.
use super::*;

/// A city of player 0 with a district and these buildings in it.
fn district(kind: &str, buildings: &[&str]) -> (Game, u32, Pos) {
    let seed = crate::rng::fixture_seed("PILLAGEROLLS", 4_248);
    let mut game = Game::new_full(2, 30, 18, seed, 500, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    let site = crate::game::install_test_district(&mut game, city, kind);
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings
        .extend(buildings.iter().map(|name| Name::new(name)));
    (game, city, site)
}

fn pillaged(game: &Game, city: u32) -> Vec<&str> {
    let held = &game.cities[&city].pillaged_buildings;
    held.iter().map(|name| name.as_str()).collect()
}

const ONE_BUILDING: DisasterDamage = DisasterDamage {
    building_pillaged: 1.0,
    ..NOTHING
};
const THE_DISTRICT: DisasterDamage = DisasterDamage {
    district_pillaged: 1.0,
    ..NOTHING
};
const NOTHING: DisasterDamage = DisasterDamage {
    improvement_destroyed: 0.0,
    improvement_pillaged: 0.0,
    district_pillaged: 0.0,
    building_pillaged: 0.0,
    coastal_lowland_pillaged: 0.0,
    civilian_killed: 0.0,
    citizen_killed: 0.0,
    city_garrison: [0.0; 3],
    city_walls: [0.0; 3],
    land_units: [0.0; 3],
    naval_units: [0.0; 3],
};

#[cfg(any())]
fn one_roll_takes_the_dearest_building_that_stands() {
    let (mut game, city, site) = district("campus", &["library", "university", "research_lab"]);
    let mut rng = Rng::new(5);
    game.strike_tile_by_rows(site, ONE_BUILDING, &mut rng);
    assert_eq!(pillaged(&game, city), ["research_lab"]);
    game.strike_tile_by_rows(site, ONE_BUILDING, &mut rng);
    assert_eq!(pillaged(&game, city), ["research_lab", "university"]);
    assert!(!game.map.tiles[&site].pillaged);
}

#[cfg(any())]
fn a_district_falls_with_every_building_in_it() {
    let (mut game, city, site) = district("campus", &["library", "university"]);
    game.strike_tile_by_rows(site, THE_DISTRICT, &mut Rng::new(5));
    assert!(game.map.tiles[&site].pillaged);
    assert_eq!(pillaged(&game, city), ["library", "university"]);
    // The district is mended first, and its buildings one by one after it.
    let repair = Item::Repair {
        repair: crate::name!("district"),
        pos: site,
    };
    assert!(game.complete_item(0, city, &repair));
    assert!(!game.map.tiles[&site].pillaged);
    assert_eq!(pillaged(&game, city), ["library", "university"]);
}

/// A district with hit points of its own loses no single building.
#[cfg(any())]
fn an_encampment_falls_whole_or_not_at_all() {
    let (mut game, city, site) = district("encampment", &["barracks", "armory"]);
    game.strike_tile_by_rows(site, ONE_BUILDING, &mut Rng::new(5));
    assert!(pillaged(&game, city).is_empty());
    game.strike_tile_by_rows(site, THE_DISTRICT, &mut Rng::new(5));
    assert_eq!(pillaged(&game, city), ["armory", "barracks"]);
    assert!(game.cities[&city].encampment_pillaged);
}

#[cfg(any())]
fn a_unit_that_storms_an_encampment_pillages_its_buildings() {
    let (mut game, city, site) = district("encampment", &["barracks", "armory"]);
    game.at_war.insert(pair(0, 1));
    let beside = game
        .nbrs(site)
        .into_iter()
        .find(|near| game.city_at(*near).is_none() && !game.rules.is_water(&game.map.tiles[near]));
    let attacker = game.spawn_test_unit("warrior", 1, beside.unwrap());
    game.pillage_encampment(attacker, city, site);
    assert!(game.map.tiles[&site].pillaged);
    assert_eq!(pillaged(&game, city), ["armory", "barracks"]);
}
