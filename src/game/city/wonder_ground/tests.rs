use super::super::menu_rules_tests::{capital, on_offer};
use super::*;

const PETRA: &str = "petra";

fn petra(pos: Pos) -> Item {
    Item::Wonder {
        wonder: Name::new(PETRA),
        pos,
    }
}

fn start(game: &mut Game, city: u32, item: Item) {
    game.apply(0, &Action::Produce { city, item }).unwrap();
}

/// A second city of player 0 or a first one of player 1, as far off as it goes.
fn far_city(game: &mut Game, owner: usize, center: Pos) -> u32 {
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|at| game.rules.is_passable(&game.map.tiles[at]))
        .filter(|at| !game.rules.is_water(&game.map.tiles[at]))
        .max_by_key(|&at| (game.map.distance(center, at), at))
        .unwrap();
    game.found_city_for(owner, far, None)
}

#[test]
fn a_wonder_takes_its_tile_the_day_it_is_begun() {
    let (mut game, city, pos) = capital();
    let center = game.cities[&city].pos;
    let other = far_city(&mut game, 0, center);
    let beside = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|at| **at != center && **at != pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&beside).unwrap();
    let owner_city = tile.owner_city;
    *tile = Tile::new(beside);
    tile.terrain = crate::name!("desert");
    tile.owner_city = owner_city;
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.improvement = Some(crate::name!("farm"));
    tile.resource = Some(crate::name!("wheat"));
    assert!(game.wonder_sites(city, PETRA).contains(&beside));

    start(&mut game, city, petra(pos));
    let tile = &game.map.tiles[&pos];
    assert_eq!(tile.wonder_foundation, Some(Name::new(PETRA)));
    assert_eq!((tile.improvement, tile.resource), (None, None));
    assert!(tile.wonder.is_none() && !game.wonder_built(PETRA));
    assert!(game.tile_pays_nothing(tile));
    assert!(game.valid_improvements(0, pos).is_empty());

    // Whether the city goes on with it or puts it aside, that is its one site.
    for aside in [false, true] {
        if aside {
            let unit = crate::name!("warrior");
            start(&mut game, city, Item::Unit { unit });
        }
        assert_eq!(game.wonder_sites(city, PETRA), [pos]);
        assert!(on_offer(&game, city, &petra(pos)));
        assert!(!on_offer(&game, city, &petra(beside)));
        assert!(game.wonder_sites(other, PETRA).is_empty());
        let campus = game.district_sites(city, crate::name!("campus"));
        assert!(!campus.contains(&pos) && campus.contains(&beside));
    }
    assert!(game.complete_item(0, city, &petra(pos)));
    let tile = &game.map.tiles[&pos];
    assert_eq!(tile.wonder, Some(Name::new(PETRA)));
    assert_eq!(tile.wonder_foundation, None);
}

#[test]
fn the_tile_comes_back_when_somebody_else_finishes_the_wonder() {
    let (mut game, city, pos) = capital();
    game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
    start(&mut game, city, petra(pos));
    let elsewhere = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| *at != pos && *at != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&elsewhere).unwrap().wonder = Some(Name::new(PETRA));
    game.free_ground_of_the_beaten(Name::new(PETRA));
    let tile = &game.map.tiles[&pos];
    assert_eq!((tile.wonder_foundation, tile.wonder), (None, None));
    assert_eq!(tile.improvement, None, "the Farm is gone for good");
    assert!(game
        .district_sites(city, crate::name!("campus"))
        .contains(&pos));
    assert!(game.wonder_sites(city, PETRA).is_empty());
}

/// `civvis-t12-20261206T100951Z`: Etemenanki went under the sea on turn 169. Its
/// plot was plain coast and no city was offered it on the 83 turns that followed.
#[test]
fn a_drowned_wonder_is_gone_for_good() {
    let (mut game, center, ring) = crate::game::combat_scenarios::controlled_game(727_833);
    let city = game.found_city_for(0, center, None);
    let pyramids = crate::name!("pyramids");
    let tile = game.map.tiles.get_mut(&ring[0]).unwrap();
    tile.coastal_lowland = 1;
    tile.wonder = Some(pyramids);
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(pyramids, ring[0]);
    game.apply_climate_phase(2);
    game.apply_climate_phase(4);

    assert!(game.map.tiles[&ring[0]].submerged);
    assert_eq!(game.map.tiles[&ring[0]].wonder, None);
    assert!(!game.cities[&city].wonders.contains_key(&pyramids));
    assert!(game.wonder_built("pyramids"));
    let kept: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!(kept.wonder_built("pyramids"), "a saved game remembers it");
}
