use super::*;

/// The far side of row 3 of 16 is row 11: whole rings to 3 away are on the map.
const WONDER: Pos = (10, 3);

/// Open ocean with one tile of the Triangle. Player 0 can sail it.
fn board(terrain: &str) -> Game {
    let mut game = Game::new_full(2, 24, 16, 91_204, 200, 0, false);
    for pid in 0..2 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    game.map.clear_rivers();
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = Name::new(terrain);
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let wonder = game.map.tiles.get_mut(&WONDER).unwrap();
    wonder.terrain = crate::name!("ocean");
    wonder.feature = Some(crate::name!("bermuda_triangle"));
    for tech in ["sailing", "shipbuilding", "cartography"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.turn = 5;
    game
}

/// Half the map's width and half its height from the wonder.
fn far_side(game: &Game) -> Pos {
    let (column, row) = crate::hex::axial_to_offset(WONDER.0, WONDER.1);
    crate::hex::offset_to_axial((column + 12) % 24, (row + 8) % game.map.height)
}

fn beside(game: &mut Game, kind: &str) -> u32 {
    let at = game.nbrs(WONDER)[0];
    game.spawn_unit(kind, 0, at)
}

#[cfg(any())]
fn a_unit_that_enters_is_sent_to_the_far_side() {
    let mut game = board("ocean");
    let far = far_side(&game);
    let mut seen = BTreeSet::new();
    for _ in 0..40 {
        let ship = beside(&mut game, "caravel");
        let step = Action::Move {
            unit: ship,
            to: WONDER,
        };
        assert!(game.legal_actions(0).contains(&step));
        let moves = game.units[&ship].moves_left;
        game.apply(0, &step).unwrap();
        let unit = &game.units[&ship];
        // The rings to 3 away are 37 plots, so nobody goes farther.
        assert!(game.wdist(unit.pos, far) <= 3, "{:?}", unit.pos);
        assert_eq!(unit.moves_left, moves - 1.0);
        assert_eq!(game.unit_ids_at(unit.pos).len(), 1);
        seen.insert(unit.pos);
        game.remove_unit(ship);
    }
    assert!(seen.len() > 10, "{seen:?}");
}

#[cfg(any())]
fn a_ship_learns_the_currents_once_and_nobody_else_does() {
    let mut game = board("ocean");
    let ship = beside(&mut game, "caravel");
    let soldier = {
        let at = game.nbrs(WONDER)[3];
        game.spawn_unit("musketman", 0, at)
    };
    let before = [game.unit_max_moves(ship), game.unit_max_moves(soldier)];
    for _ in 0..2 {
        for unit in [ship, soldier] {
            let back = game.nbrs(WONDER)[if unit == ship { 0 } else { 3 }];
            game.relocate(unit, back);
            game.units.get_mut(&unit).unwrap().moves_left = 3.0;
            game.apply(0, &Action::Move { unit, to: WONDER }).unwrap();
            assert!(game.wdist(game.units[&unit].pos, WONDER) > 3);
        }
        let after = [game.unit_max_moves(ship), game.unit_max_moves(soldier)];
        assert_eq!(after, [before[0] + 1.0, before[1]]);
    }
}

#[cfg(any())]
fn no_route_leads_over_or_into_it() {
    let mut game = board("ocean");
    let around = game.nbrs(WONDER);
    let ship = game.spawn_unit("caravel", 0, around[0]);
    let across = around
        .iter()
        .copied()
        .find(|pos| game.wdist(*pos, around[0]) == 2 && game.wdist(*pos, WONDER) == 1)
        .unwrap();
    assert!(!game.reachable(ship).contains(&WONDER));
    let path = game.path_to(ship, across).unwrap();
    assert!(!path.contains(&WONDER), "{path:?}");
    // An order to go there from beside it is a step into it.
    game.apply(
        0,
        &Action::MoveTo {
            unit: ship,
            to: WONDER,
        },
    )
    .unwrap();
    assert!(game.wdist(game.units[&ship].pos, WONDER) > 3);
}

#[cfg(any())]
fn only_ocean_it_may_sail_will_do() {
    // Nothing but coast around: it stays where it went.
    let mut game = board("coast");
    let ship = beside(&mut game, "caravel");
    game.apply(
        0,
        &Action::Move {
            unit: ship,
            to: WONDER,
        },
    )
    .unwrap();
    assert_eq!(game.units[&ship].pos, WONDER);

    // Without Cartography there is no way in.
    let mut game = board("ocean");
    game.players[0].techs.remove(&crate::name!("cartography"));
    let at = game.nbrs(WONDER)[0];
    game.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("coast");
    let ship = game.spawn_unit("caravel", 0, at);
    assert!(!game.can_move(ship, WONDER));
}
