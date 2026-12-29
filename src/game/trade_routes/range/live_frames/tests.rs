use super::*;

fn route() -> (Game, Pos, Pos, u32) {
    let mut game = Game::new_full(2, 64, 30, 742_201, 250, 0, false);
    game.units.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.district = None;
    }
    game.players[0].civ = "Zulu".into();
    let at = |x| crate::hex::offset_to_axial(x, 14);
    let home = game.place_city(0, at(5), None);
    game.cities.get_mut(&home).unwrap().queue = vec![Item::Building {
        building: crate::name!("granary"),
    }];
    let post = game.place_city(1, at(17), None);
    game.place_city(1, at(29), None);
    game.establish_trading_post(0, post);
    (game, at(5), at(29), post)
}

#[cfg(any())]
fn queue_previews_reuse_the_search_without_copying_their_changes_back() {
    let (mut game, from, to, _) = route();
    let expected = game.trade_route_way(0, from, to).unwrap();
    // As in the live frame, a few writes since the last lookup did not
    // change anything a Trader reads.
    game.map.tiles.get_mut(&from).unwrap().resource = None;
    assert!(game
        .clone()
        .query_memo
        .trade_reaches
        .borrow()
        .kept
        .is_empty());
    let home = game.city_at(from).unwrap();
    for unit in ["builder", "warrior"] {
        let mut preview = game.clone_for_live_orders();
        preview.cities.get_mut(&home).unwrap().queue = vec![Item::Unit {
            unit: Name::new(unit),
        }];
        let found = preview.trade_route_way(0, from, to).unwrap();
        assert!(Arc::ptr_eq(&expected.tiles, &found.tiles));
        assert_eq!(preview.clone().trade_route_way(0, from, to), Some(found));
    }
    assert!(matches!(game.cities[&home].queue[0], Item::Building { .. }));
    assert!(Arc::ptr_eq(
        &expected.tiles,
        &game.trade_route_way(0, from, to).unwrap().tiles
    ));
}

#[cfg(any())]
fn the_next_finishing_city_reuses_a_search_the_plan_never_made() {
    let (game, from, to, _) = route();
    let mut first = game.clone_for_live_orders();
    let home = first.city_at(from).unwrap();
    first.cities.get_mut(&home).unwrap().queue.clear();
    let made = first.trade_route_way(0, from, to).unwrap();
    game.keep_forecast_routes(&mut first);

    let mut next = game.clone_for_live_orders();
    assert!(matches!(next.cities[&home].queue[0], Item::Building { .. }));
    let again = next.trade_route_way(0, from, to).unwrap();
    assert!(Arc::ptr_eq(&made.tiles, &again.tiles));
    assert_eq!(next.clone().trade_route_way(0, from, to), Some(again));
    next.players[0].techs.insert(crate::name!("shipbuilding"));
    let revised = next.trade_route_way(0, from, to).unwrap();
    assert!(!Arc::ptr_eq(&made.tiles, &revised.tiles));
}

#[cfg(any())]
fn the_plan_never_imports_a_search_across_a_tile_write() {
    for before in [true, false] {
        let (game, from, to, _) = route();
        let mut copy = game.clone_for_live_orders();
        if before {
            copy.map.tiles.get_mut(&from).unwrap().road = 5;
        }
        assert!(copy.trade_route_way(0, from, to).is_some());
        if !before {
            copy.map.tiles.get_mut(&from).unwrap().road = 5;
        }
        game.keep_forecast_routes(&mut copy);
        assert!(game.query_memo.trade_reaches.borrow().kept.is_empty());
    }
}

#[cfg(any())]
fn a_preview_rechecks_research_and_the_post_that_extends_the_route() {
    let (game, from, to, post) = route();
    let before = game.trade_route_way(0, from, to).unwrap();
    let mut copy = game.clone_for_live_orders();
    assert_eq!(game.cities[&post].pos, copy.cities[&post].pos);
    copy.players[0].techs.insert(crate::name!("shipbuilding"));
    let new = copy.trade_route_way(0, from, to).unwrap();
    assert!(!Arc::ptr_eq(&before.tiles, &new.tiles));
    assert_eq!(copy.clone().trade_route_way(0, from, to), Some(new));
    copy.at_war.insert((0, 1));
    assert_eq!(copy.trade_route_way(0, from, to), None);
    assert_eq!(copy.clone().trade_route_way(0, from, to), None);
    assert_eq!(game.trade_route_way(0, from, to), Some(before));
}

#[cfg(any())]
fn changed_ground_before_or_after_the_copy_does_not_reuse_a_blocked_path() {
    for before in [true, false] {
        let (mut game, from, to, _) = route();
        let path = game.trade_route_way(0, from, to).unwrap();
        let block = |g: &mut Game| {
            for y in 0..g.map.height {
                let pos = crate::hex::offset_to_axial(12, y);
                g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
            }
        };
        if before {
            block(&mut game);
        }
        let mut copy = game.clone_for_live_orders();
        if !before {
            block(&mut copy);
        }
        assert_eq!(copy.trade_route_way(0, from, to), None);
        assert_eq!(copy.clone().trade_route_way(0, from, to), None);
        if !before {
            assert_eq!(game.trade_route_way(0, from, to), Some(path));
        }
    }
}

#[cfg(any())]
fn a_bulk_map_write_starts_the_next_preview_cold() {
    let (mut game, from, to, _) = route();
    assert!(game.trade_route_way(0, from, to).is_some());
    for tile in game.map.tiles.values_mut() {
        tile.road = 5;
    }
    let copy = game.clone_for_live_orders();
    assert!(copy.query_memo.trade_reaches.borrow().kept.is_empty());
    assert_eq!(
        copy.trade_route_way(0, from, to),
        game.clone().trade_route_way(0, from, to)
    );
}
