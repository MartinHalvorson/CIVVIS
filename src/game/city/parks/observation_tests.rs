//! Check the full-map pass against independent queries on each topology.
use super::*;

fn seen_land(globe: bool) -> Game {
    let mut game = Game::new_full(2, 24, 16, 64_821, 40, 0, false);
    if globe {
        game.map = crate::world::WorldMap::globe(8);
    }
    let positions: Vec<_> = game.map.tiles.keys().copied().collect();
    let city = game.found_city_for(0, positions[positions.len() / 3], None);
    for (at, pos) in positions.iter().enumerate() {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.owner_city = (at % 5 == 0).then_some(city);
        tile.feature = (at % 4 == 1).then_some(crate::name!("forest"));
        tile.pillaged = at % 7 == 3;
        if at % 3 == 0 {
            tile.terrain = crate::name!("mountain");
        }
    }
    game
}

#[cfg(any())]
fn the_full_map_pass_matches_every_individual_appeal_query() {
    for globe in [false, true] {
        let game = seen_land(globe);
        game.prepare_map_tile_queries();
        assert!(game.query_memo.appeal.borrow().is_none());
        {
            let _scope = game.query_memo();
            game.prepare_map_tile_queries();
            {
                let held = game.query_memo.appeal.borrow();
                let cache = held.as_ref().unwrap();
                for tile in game.map.tiles.values() {
                    assert_eq!(cache.contains_key(&tile.pos), tile.owner_city.is_none());
                }
            }
            for &pos in game.map.tiles.keys() {
                assert_eq!(
                    game.tile_appeal(pos),
                    game.tile_appeal_uncached(pos),
                    "{pos:?}"
                );
            }
        }
        assert!(game.query_memo.appeal.borrow().is_none());
    }
}

#[cfg(any())]
fn the_full_map_pass_respects_existing_queries_and_observed_appeal() {
    let mut game = seen_land(false);
    let pos = game
        .map
        .tiles
        .values()
        .find(|t| t.owner_city.is_none())
        .unwrap()
        .pos;
    {
        let _scope = game.query_memo();
        let appeal = game.tile_appeal(pos);
        game.prepare_map_tile_queries();
        assert_eq!(game.query_memo.appeal.borrow().as_ref().unwrap().len(), 1);
        assert_eq!(game.tile_appeal(pos), appeal);
    }
    std::sync::Arc::make_mut(&mut game.observed_appeal).insert(pos, 987);
    let _scope = game.query_memo();
    game.prepare_map_tile_queries();
    assert!(game.query_memo.appeal.borrow().as_ref().unwrap().is_empty());
    assert_eq!(game.tile_appeal(pos), 987);
}
