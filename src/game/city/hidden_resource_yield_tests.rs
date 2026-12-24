//! Citizens must choose and work the same ground their owner can see.
use super::*;

fn plains_city() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 24, 16, 91_986, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    game.remove_unit(settler);
    let field = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|&&p| p != center)
        .unwrap();
    for &pos in &game.cities[&city].owned_tiles {
        let mut tile = crate::world::Tile::new(pos);
        tile.owner_city = Some(city);
        tile.terrain = if pos == center {
            crate::name!("grassland")
        } else if pos == field {
            crate::name!("plains")
        } else {
            crate::name!("desert")
        };
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    game.players[0]
        .techs
        .remove(&crate::name!("animal_husbandry"));
    (game, city, field)
}

#[cfg(any())]
fn a_worked_horse_tile_starts_paying_on_the_owners_discovery() {
    let (mut game, city, field) = plains_city();
    let husbandry = crate::name!("animal_husbandry");
    game.players[1].techs.insert(husbandry);
    let bare = game.city_yields(city);
    game.map.tiles.get_mut(&field).unwrap().resource = Some(crate::name!("horses"));
    let read = |game: &Game| {
        let ledger = game.city_yield_ledger(city);
        assert_eq!(ledger.tiles.len(), 1);
        let (pos, paid) = ledger.tiles[0];
        assert_eq!(pos, field);
        (paid.food, paid.production)
    };
    assert_eq!(read(&game), (1.0, 1.0));
    assert_eq!(game.city_yields(city), bare);
    assert_eq!(
        game.workable_tile_yields(field),
        game.player_decision_view(0).workable_tile_yields(field)
    );
    game.players[0].techs.insert(husbandry);
    assert_eq!(read(&game), (2.0, 2.0));
    assert_eq!(
        game.map.tiles[&field].resource,
        Some(crate::name!("horses"))
    );
}

#[cfg(any())]
fn a_citizen_has_no_preference_for_a_hidden_deposit() {
    let (mut game, city, field) = plains_city();
    let other = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|&&pos| pos != field && pos != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&other).unwrap().terrain = crate::name!("plains");
    let ordinary = game.city_citizen_plan(city);
    let unworked = if ordinary.worked_tiles.contains(&field) {
        other
    } else {
        field
    };
    assert!(!ordinary.worked_tiles.contains(&unworked));
    game.map.tiles.get_mut(&unworked).unwrap().resource = Some(crate::name!("horses"));
    assert_eq!(game.city_citizen_plan(city), ordinary);
    game.players[0]
        .techs
        .insert(crate::name!("animal_husbandry"));
    assert_eq!(game.city_citizen_plan(city).worked_tiles, vec![unworked]);
}

#[cfg(any())]
fn hidden_deposits_keep_the_improvement_and_the_center_minimum() {
    let (mut game, city, field) = plains_city();
    let center = game.cities[&city].pos;
    let tile = game.map.tiles.get_mut(&center).unwrap();
    tile.terrain = crate::name!("plains");
    tile.resource = Some(crate::name!("horses"));
    let tile = game.map.tiles.get_mut(&field).unwrap();
    tile.hills = true;
    tile.improvement = Some(crate::name!("mine"));
    game.players[0]
        .techs
        .remove(&crate::name!("industrialization"));
    let mine = game.workable_tile_yields(field);
    game.map.tiles.get_mut(&field).unwrap().resource = Some(crate::name!("coal"));
    let paid = game.city_yield_ledger(city);
    assert_eq!((paid.center.food, paid.center.production), (2.0, 1.0));
    assert_eq!(game.workable_tile_yields(field), mine);
    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    game.players[0]
        .techs
        .insert(crate::name!("animal_husbandry"));
    let paid = game.city_yield_ledger(city);
    assert_eq!((paid.center.food, paid.center.production), (2.0, 2.0));
    let coal = game.workable_tile_yields(field);
    game.map.tiles.get_mut(&field).unwrap().resource = None;
    assert_eq!(
        coal.production,
        game.workable_tile_yields(field).production + 2.0
    );
}
