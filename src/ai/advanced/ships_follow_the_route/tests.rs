use super::*;

/// Open water with a cape across it: a wall of mountains in one column with
/// arms reaching west, so the straight line east from inside ends in a bay.
/// Player 0 holds one Caravel (or Missionary, on grassland) inside the bay.
fn bay(ground: &str, kind: &str) -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 32, 20, 612_044, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let at = |col: i32, row: i32| (col - (row >> 1), row);
    let all: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in all {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = ground.into();
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let mut wall: Vec<Pos> = (5..=13).map(|row| at(16, row)).collect();
    wall.extend((11..16).flat_map(|col| [at(col, 5), at(col, 13)]));
    for pos in wall {
        game.map.tiles.get_mut(&pos).unwrap().terrain = "mountain".into();
    }
    game.current = 0;
    for tech in [
        "sailing",
        "shipbuilding",
        "celestial_navigation",
        "cartography",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let unit = game.spawn_unit(kind, 0, at(14, 9));
    game.players[0].religion = Some("hinduism".to_string());
    if kind == "missionary" {
        game.units.get_mut(&unit).unwrap().religion = Some("hinduism".to_string());
    }
    (game, unit, at(20, 9))
}

/// Turns the unit needs to come within one tile of `goal`, or `None` in 12.
fn turns_to_reach(ai: &BasicAi, game: &mut Game, unit: u32, goal: Pos) -> Option<u32> {
    for turn in 0..12 {
        game.turn += 1;
        let moves = game.unit_max_moves(unit);
        game.units.get_mut(&unit).unwrap().moves_left = moves;
        while game.units[&unit].moves_left > 0.0 && ai.step_toward_range(game, 0, unit, goal, 1) {}
        if game.wdist(game.units[&unit].pos, goal) <= 1 {
            return Some(turn + 1);
        }
    }
    None
}

#[test]
fn a_ship_sails_out_of_the_bay_its_goal_lies_behind() {
    let (mut game, ship, goal) = bay("coast", "caravel");
    assert_eq!(
        turns_to_reach(&BasicAi::new(), &mut game, ship, goal),
        None,
        "the nearer neighbour leads back into the bay"
    );
    let (mut game, ship, goal) = bay("coast", "caravel");
    let mut ai = BasicAi::new();
    ai.ships_follow_the_route = true;
    assert!(ai.follows_the_route(&game, ship));
    assert!(turns_to_reach(&ai, &mut game, ship, goal).is_some());
}

#[test]
fn a_missionary_keeps_the_old_order() {
    let (game, unit, _) = bay("grassland", "missionary");
    let mut ai = BasicAi::new();
    ai.ships_follow_the_route = true;
    assert!(!ai.follows_the_route(&game, unit));
}

#[test]
fn a_goal_no_route_reaches_is_set_aside() {
    let (mut game, ship, _) = bay("coast", "caravel");
    let mut ai = BasicAi::new();
    ai.ships_follow_the_route = true;
    // Shut the bay: nothing outside it can be sailed to.
    for row in 6..13 {
        let pos = (11 - (row >> 1), row);
        game.map.tiles.get_mut(&pos).unwrap().terrain = "mountain".into();
    }
    let outside = (20 - (9 >> 1), 9);
    assert_eq!(
        ai.routed_goal_distance(&game, ship, outside),
        Some(i32::MAX)
    );
    let kept = ai.goal_with_a_route(&game, 0, ship, false, Some(outside));
    assert_ne!(kept, Some(outside));
    assert_eq!(
        ai.explore_dead.borrow()[&ship][&outside],
        game.turn + NO_ROUTE_TURNS
    );
}

#[test]
fn the_gene_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "ships-follow-the-route",
        |ai| ai.base.ships_follow_the_route,
    );
}
