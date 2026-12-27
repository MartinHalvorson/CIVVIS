use super::*;
use crate::game::Game;

fn board_building_game() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 4242, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with a settler");
    let cid = g.found_city_for(0, settler, None);
    (g, cid)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, cid) = board_building_game();
    let city_pos = g.cities[&cid].pos;
    for pos in g.nbrs(city_pos) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("coast");
            tile.feature = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
        }
        let city = g.cities.get_mut(&cid).unwrap();
        if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
        }
    }

    let city = &g.cities[&cid];
    let spec = &g.rules.buildings["shipyard"];
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!off.buildings_price_board_and_housing_multipliers);
    assert_eq!(
        off.building_board_and_housing_bonus(
            &g,
            0,
            city,
            crate::name!("shipyard"),
            spec,
            GrandStrategy::Science,
            1.0,
        ),
        0.0
    );

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_buildings_price_board_and_housing_multipliers();
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.building_board_and_housing_bonus(
            &g,
            0,
            city,
            crate::name!("shipyard"),
            spec,
            GrandStrategy::Science,
            1.0,
        ),
        0.0
    );
}

#[test]
fn shipyard_and_lighthouse_price_coastal_board_and_housing() {
    let (mut g, cid) = board_building_game();
    let city_pos = g.cities[&cid].pos;
    for pos in g.nbrs(city_pos) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("coast");
            tile.feature = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
        }
        let city = g.cities.get_mut(&cid).unwrap();
        if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
        }
    }
    g.cities.get_mut(&cid).unwrap().pop = 5;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_buildings_price_board_and_housing_multipliers();

    let city = &g.cities[&cid];
    let shipyard = ai.building_board_and_housing_bonus(
        &g,
        0,
        city,
        crate::name!("shipyard"),
        &g.rules.buildings["shipyard"],
        GrandStrategy::Science,
        1.0,
    );
    let lighthouse = ai.building_board_and_housing_bonus(
        &g,
        0,
        city,
        crate::name!("lighthouse"),
        &g.rules.buildings["lighthouse"],
        GrandStrategy::Science,
        2.0,
    );
    assert!(
        shipyard > 150.0,
        "shipyard must price unimproved coast production, got {shipyard}"
    );
    assert!(
        lighthouse > 250.0,
        "lighthouse must price coast food + coastal housing + cap relief, got {lighthouse}"
    );
}

#[test]
fn water_mill_and_zoo_price_cereal_and_jungle_tiles() {
    let (mut g, cid) = board_building_game();
    let city_pos = g.cities[&cid].pos;
    let nbrs: Vec<_> = g.nbrs(city_pos).into_iter().collect();
    for (idx, &pos) in nbrs.iter().enumerate() {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("plains");
            tile.improvement = None;
            if idx < 2 {
                tile.resource = Some(crate::name!("wheat"));
                tile.feature = None;
            } else {
                tile.resource = None;
                tile.feature = Some(crate::name!("rainforest"));
            }
        }
        let city = g.cities.get_mut(&cid).unwrap();
        if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
        }
    }
    g.cities.get_mut(&cid).unwrap().pop = 6;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_buildings_price_board_and_housing_multipliers();
    let city = &g.cities[&cid];

    let wm = ai.building_board_and_housing_bonus(
        &g,
        0,
        city,
        crate::name!("water_mill"),
        &g.rules.buildings["water_mill"],
        GrandStrategy::Science,
        0.0,
    );
    let zoo = ai.building_board_and_housing_bonus(
        &g,
        0,
        city,
        crate::name!("zoo"),
        &g.rules.buildings["zoo"],
        GrandStrategy::Science,
        0.0,
    );
    assert!(wm > 40.0, "water_mill must price cereal food, got {wm}");
    assert!(
        zoo > 80.0,
        "zoo must price rainforest/marsh science, got {zoo}"
    );
}
