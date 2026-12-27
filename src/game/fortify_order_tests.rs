//! Who digs in: a unit told to, and one on a tile that shelters it.

use super::combat_scenarios::controlled_game;
use super::*;

fn turns(game: &Game, unit: u32) -> i32 {
    game.units[&unit].fortify_turns
}

/// A turn passes for player 0.
fn wait(game: &mut Game) {
    game.begin_turn(0);
}

#[cfg(any())]
fn only_a_soldier_told_to_fortify_digs_in() {
    let (mut game, _, ring) = controlled_game(8_811);
    let idle = game.spawn_unit("warrior", 0, ring[0]);
    let told = game.spawn_unit("warrior", 0, ring[2]);
    game.apply(0, &Action::Fortify { unit: told }).unwrap();
    assert_eq!((turns(&game, idle), turns(&game, told)), (0, 1));
    for _ in 0..3 {
        wait(&mut game);
        assert_eq!((turns(&game, idle), turns(&game, told)), (0, 2));
    }
    // Moving gives it up.
    let to = game
        .nbrs(ring[2])
        .into_iter()
        .find(|&to| game.can_move(told, to))
        .unwrap();
    game.apply(0, &Action::Move { unit: told, to }).unwrap();
    wait(&mut game);
    assert_eq!(turns(&game, told), 0);
}

#[cfg(any())]
fn a_fort_shelters_who_enters_it_until_it_attacks() {
    let (mut game, _, ring) = controlled_game(8_812);
    game.at_war.insert(pair(0, 1));
    let fort = game.map.tiles.get_mut(&ring[0]).unwrap();
    fort.improvement = Some(crate::name!("fort"));
    let guard = game.spawn_unit("warrior", 0, ring[1]);
    assert_eq!(turns(&game, guard), 0);
    let walk = Action::Move {
        unit: guard,
        to: ring[0],
    };
    game.apply(0, &walk).unwrap();
    assert_eq!(turns(&game, guard), 2);
    wait(&mut game);
    assert_eq!(turns(&game, guard), 2);
    let to = game
        .nbrs(ring[0])
        .into_iter()
        .find(|&to| game.unit_ids_at(to).is_empty() && game.can_move(guard, to))
        .unwrap();
    let enemy = game.spawn_unit("warrior", 1, to);
    game.apply(
        0,
        &Action::Attack {
            unit: guard,
            target: to,
        },
    )
    .unwrap();
    if !game.units.contains_key(&guard) || !game.units.contains_key(&enemy) {
        panic!("both should live through one blow");
    }
    assert_eq!(turns(&game, guard), 0);
    wait(&mut game);
    assert_eq!(turns(&game, guard), 0, "the Fort does not give it again");
}

#[cfg(any())]
fn what_is_built_under_a_unit_shelters_it() {
    let (mut game, _, ring) = controlled_game(8_813);
    let guard = game.spawn_unit("warrior", 0, ring[0]);
    game.shelter_units_at(ring[0]);
    assert_eq!(turns(&game, guard), 0);
    let tile = game.map.tiles.get_mut(&ring[0]).unwrap();
    tile.improvement = Some(crate::name!("great_wall"));
    game.shelter_units_at(ring[0]);
    assert_eq!(turns(&game, guard), 2);
}

#[cfg(any())]
fn a_controller_tells_its_idle_soldiers_to_stay() {
    let (mut game, _, ring) = controlled_game(8_814);
    let idle = game.spawn_unit("warrior", 0, ring[0]);
    let mover = game.spawn_unit("warrior", 0, ring[2]);
    let builder = game.spawn_unit("builder", 0, ring[4]);
    let to = game
        .nbrs(ring[2])
        .into_iter()
        .find(|&to| game.can_move(mover, to))
        .unwrap();
    game.apply(0, &Action::Move { unit: mover, to }).unwrap();
    let mut planned = game.clone();
    planned.set_planning_role(PlanningRole::Seat);
    planned.fortify_idle_soldiers(0);
    assert!(!planned.units[&idle].fortified);

    game.fortify_idle_soldiers(0);
    assert!(game.units[&idle].fortified);
    assert!(!game.units[&mover].fortified);
    assert!(!game.units[&builder].fortified);
}
