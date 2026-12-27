//! How a Barbarian Scout looks round.

use super::*;

fn at(column: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(column, row)
}

/// Grassland as far as the map goes, a Barbarian Scout on it that has seen the
/// tiles its side has seen from where it stands, and nobody else.
fn plain(scout_at: Pos) -> (Game, u32) {
    let seed = crate::rng::fixture_seed("SCOUTING", 88_171);
    let mut game = Game::new_full(2, 44, 30, seed, 100, 0, true).with_opening_camps();
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    // A settler apiece, so that neither seat has lost the game.
    for (seat, column) in [(0, 2), (1, 4)] {
        game.spawn_unit("settler", seat, at(column, 2));
    }
    let barbarian = game.barb_pid.unwrap();
    game.players[barbarian].explored.clear();
    let scout = game.spawn_unit("scout", barbarian, scout_at);
    game.refresh_all_visibility();
    let moves = game.unit_max_moves(scout);
    game.units.get_mut(&scout).unwrap().moves_left = moves;
    (game, scout)
}

fn know(game: &mut Game, known: impl Fn(i32) -> bool) {
    let barbarian = game.barb_pid.unwrap();
    for place in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        if known(crate::hex::axial_to_offset(place.0, place.1).0) {
            game.players[barbarian].explored.insert(place);
        }
    }
}

/// It knows no city: with everything west of it seen, it goes east, and the
/// city in the west draws it no more than open ground would.
#[cfg(any())]
fn a_scout_goes_where_the_unknown_is() {
    let (mut game, scout) = plain(at(20, 15));
    game.found_city_for(0, at(12, 15), None);
    know(&mut game, |column| column <= 22);
    let before = game.units[&scout].pos;
    game.barbarian_scout_explores(scout, &mut Vec::new());
    let after = game.units[&scout].pos;
    let column = |place: Pos| crate::hex::axial_to_offset(place.0, place.1).0;
    assert!(column(after) > column(before), "{before:?} to {after:?}");
}

/// Two Scouts do not set out for one tile.
#[cfg(any())]
fn a_tile_another_scout_took_is_left_to_it() {
    let (game, scout) = plain(at(20, 15));
    let first = game.tile_that_uncovers_most(scout, &[]).unwrap();
    let second = game.tile_that_uncovers_most(scout, &[first]).unwrap();
    assert_ne!(first, second);
}

/// Nobody's land only: whoever owns a tile is at war with the Barbarians.
#[cfg(any())]
fn a_scout_does_not_stop_on_owned_land() {
    let (mut game, scout) = plain(at(20, 15));
    let city = game.found_city_for(0, at(30, 15), None);
    let first = game.tile_that_uncovers_most(scout, &[]).unwrap();
    game.map.tiles.get_mut(&first).unwrap().owner_city = Some(city);
    assert_ne!(game.tile_that_uncovers_most(scout, &[]), Some(first));
}

/// Where a Warrior it can see could strike next turn, it does not stop.
#[cfg(any())]
fn a_scout_keeps_out_of_reach_of_soldiers_it_sees() {
    let (mut game, scout) = plain(at(20, 15));
    let barbarian = game.barb_pid.unwrap();
    game.spawn_unit("warrior", 0, at(22, 15));
    game.refresh_all_visibility();
    let threatened = game.threatened_tiles(barbarian, at(20, 15));
    let threatened = |place: Pos| threatened.contains(game.map.tiles.index_of(place).unwrap());
    assert!(threatened(at(20, 15)), "two tiles from a Warrior");
    let stop = game.tile_that_uncovers_most(scout, &[]).unwrap();
    assert!(!threatened(stop), "{stop:?}");
}

/// With all in reach seen it makes for the nearest tile nobody has seen.
#[cfg(any())]
fn a_scout_walks_to_the_edge_of_what_is_known() {
    let (mut game, scout) = plain(at(20, 15));
    know(&mut game, |column| column <= 32);
    assert_eq!(game.tile_that_uncovers_most(scout, &[]), None);
    let goal = game.nearest_unseen_tile(scout, &[]).unwrap();
    let before = game.wdist(game.units[&scout].pos, goal);
    game.barbarian_scout_explores(scout, &mut Vec::new());
    assert!(game.wdist(game.units[&scout].pos, goal) < before);
}

#[cfg(any())]
fn a_scout_more_than_half_gone_stays_where_it_is() {
    let (mut game, scout) = plain(at(20, 15));
    game.units.get_mut(&scout).unwrap().hp = 49;
    game.barbarian_scout_explores(scout, &mut Vec::new());
    assert_eq!(game.units[&scout].pos, at(20, 15));
}

/// Most stops are passed over without a line of sight drawn. Drawing them all
/// comes to the same tile.
#[cfg(any())]
fn no_stop_passed_over_would_have_won() {
    for seed in 0..12 {
        let (mut game, scout) = plain(at(20, 15));
        let mut rng = crate::rng::Rng::new(seed);
        let barbarian = game.barb_pid.unwrap();
        for tile in game.map.tiles.values_mut() {
            tile.hills = rng.below(4) == 0;
            tile.feature = (rng.below(4) == 0).then(|| crate::name!("forest"));
            if rng.below(12) == 0 {
                tile.road = 1;
            }
        }
        let known = game.map.tiles.keys().copied();
        let known: Vec<Pos> = known.filter(|_| rng.below(5) > 0).collect();
        game.players[barbarian].explored.extend(known);

        let known = &game.players[barbarian].explored;
        let sight = game.unit_sight(scout);
        let (mut best, mut most, mut by_a_road) = (None, 0, false);
        for stop in game.reachable(scout) {
            if !known.contains(&stop) || stop == game.units[&scout].pos {
                continue;
            }
            let height = game.see_from_level(stop);
            let seen = game.with_tls_height_field(None, |heights| {
                game.visible_tiles_from(heights, stop, sight, height, false, false)
            });
            let seen: Vec<&Tile> = game
                .map
                .tiles
                .positions(&seen)
                .map(|place| &game.map.tiles[&place])
                .collect();
            let new = seen.iter().filter(|tile| !known.contains(&tile.pos));
            let new = new.count();
            let mut roads = seen.iter().filter(|tile| tile.road > 0);
            let road = roads.any(|tile| known.contains(&tile.pos));
            if new > most || (new > 0 && road && !by_a_road) {
                (best, most) = (Some(stop), new);
                by_a_road |= road;
            }
        }
        assert!(best.is_some(), "seed {seed}");
        assert_eq!(
            game.tile_that_uncovers_most(scout, &[]),
            best,
            "seed {seed}"
        );
    }
}
