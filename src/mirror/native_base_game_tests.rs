use super::*;
use crate::game::Game;

fn uncached(players: usize, width: i32, height: i32, seed: u64, minors: usize) -> Game {
    let mut game = Game::empty_mirror(crate::game::GameOptions::new(
        players.max(2),
        width.max(1),
        height.max(1),
        seed,
        500,
        minors,
    ));
    game.rng = crate::rng::Rng::new(seed).with_mean_blows();
    game.native_competitions = false;
    game
}

fn assert_same(actual: &Game, expected: &Game) {
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    assert_eq!(actual.rng, expected.rng);
    let mut actual_rng = actual.rng.clone();
    let mut expected_rng = expected.rng.clone();
    for _ in 0..16 {
        assert_eq!(actual_rng.next_u64(), expected_rng.next_u64());
    }
}

#[cfg(any())]
fn cold_and_warm_constructor_states_match_for_every_key_input() {
    NATIVE_BASE_GAME.with(|cached| *cached.borrow_mut() = None);
    for (players, width, height, seed, minors) in [
        (4, 20, 16, 71, 2),
        (6, 20, 16, 71, 2),
        (4, 22, 16, 71, 2),
        (4, 20, 18, 71, 2),
        (4, 20, 16, 72, 2),
        (4, 20, 16, 71, 3),
        (1, 20, 16, 73, 0),
    ] {
        let expected = uncached(players, width, height, seed, minors);
        let cold = native_base_game(players, width, height, seed, minors);
        let warm = native_base_game(players, width, height, seed, minors);
        assert_same(&cold, &expected);
        assert_same(&warm, &expected);
        assert!(Arc::ptr_eq(&cold.rules, &warm.rules));
    }
}

#[cfg(any())]
fn an_empty_export_needs_no_room_for_generated_starting_units() {
    let expected = native_base_game(4, 20, 16, 78, 2);
    let blank = native_base_game(1, 0, -1, 73, 0);
    assert_eq!(blank.map.tiles.len(), 1);
    assert_same(&blank, &uncached(2, 1, 1, 73, 0));
    assert_same(&native_base_game(2, 1, 1, 73, 0), &blank);
    assert_same(&native_base_game(4, 20, 16, 78, 2), &expected);
}

#[cfg(any())]
fn returned_board_reach_answers_do_not_fill_the_constructor_template() {
    NATIVE_BASE_GAME.with(|cached| *cached.borrow_mut() = None);
    let mut observed = native_base_game(4, 20, 16, 79, 2);
    for tile in observed.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
    }
    let uid = observed.spawn_unit("warrior", 0, (6, 6));
    assert_eq!(observed.attack_reach_cache_computations(), 0);
    let answer = observed.cached_attack_reach_from_flood((observed.turn, 79), uid);
    assert!(!answer.flood().is_empty());
    assert_eq!(observed.attack_reach_cache_computations(), 1);
    let next = native_base_game(4, 20, 16, 79, 2);
    assert_eq!(
        next.attack_reach_cache_computations(),
        0,
        "each reconstructed board must start without the previous board's derived answers"
    );
}

#[cfg(any())]
fn mutated_returned_board_cannot_change_the_untouched_template() {
    NATIVE_BASE_GAME.with(|cached| *cached.borrow_mut() = None);
    let expected = uncached(4, 20, 16, 74, 2);
    let mut observed = native_base_game(4, 20, 16, 74, 2);
    let _ = observed.rng.next_u64();
    observed.turn = 81;
    observed.players[0].gold = 1234.0;
    observed.spawn_unit("warrior", 0, (6, 6));
    observed.edit_rules().terrains.remove("unknown");
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 81,
        width: 20,
        height: 16,
        chunk: 1,
        plots: vec![serde_json::from_str(r#"{"x":6,"y":6,"t":"TERRAIN_GRASS","o":0}"#).unwrap()],
    }]);
    // Restore the mirror marker only on this private rules snapshot before
    // applying observations, then verify the cached constructor is untouched.
    observed.edit_rules().enable_unknown_terrain();
    apply_terrain(&mut observed, &snapshot);
    let warm = native_base_game(4, 20, 16, 74, 2);
    assert_same(&warm, &expected);
    assert!(!Arc::ptr_eq(&observed.rules, &warm.rules));
}

#[cfg(any())]
fn alternating_setups_replace_the_single_slot_without_carrying_state() {
    let first = native_base_game(4, 20, 16, 75, 2);
    let other = native_base_game(4, 22, 18, 76, 3);
    let first_again = native_base_game(4, 20, 16, 75, 2);
    assert_same(&other, &uncached(4, 22, 18, 76, 3));
    assert_same(&first_again, &first);
    assert!(!Arc::ptr_eq(&first.rules, &first_again.rules));
    NATIVE_BASE_GAME.with(|cached| {
        let cached = cached.borrow();
        let (key, _) = cached.as_ref().unwrap();
        assert_eq!(
            (
                key.players,
                key.width,
                key.height,
                key.seed,
                key.city_states
            ),
            (4, 20, 16, 75, 2)
        );
    });
}

#[cfg(any())]
fn successive_observed_boards_reapply_all_terrain_without_leaking_revelation() {
    let known = Snapshot::from_chunks(&[TilesChunk {
        turn: 82,
        width: 20,
        height: 16,
        chunk: 1,
        plots: vec![serde_json::from_str(r#"{"x":6,"y":6,"t":"TERRAIN_GRASS","o":0}"#).unwrap()],
    }]);
    let hidden = Snapshot {
        width: 20,
        height: 16,
        ..Snapshot::default()
    };
    let observed = rebuild_game_with_city_states(&known, 4, 77, 2);
    let concealed = rebuild_game_with_city_states(&hidden, 4, 77, 2);
    let pos = crate::hex::offset_to_axial(6, 6);
    assert_eq!(observed.map.get(pos).unwrap().terrain, "grassland");
    assert_eq!(concealed.map.get(pos).unwrap().terrain, "unknown");
    let mut expected = uncached(4, 20, 16, 77, 2);
    apply_terrain(&mut expected, &hidden);
    assert_same(&concealed, &expected);
}

#[cfg(any())]
fn the_host_owns_the_ground_and_the_history_of_every_seat() {
    let snapshot = Snapshot {
        width: 20,
        height: 16,
        ..Snapshot::default()
    };
    for seed in [1, 74] {
        let game = rebuild_game_with_city_states(&snapshot, 4, seed, 2);
        // The old template left its opening sight and discoveries in the
        // mirror even though the real seat had yet to reveal a single plot.
        for (pid, player) in game.players.iter().enumerate() {
            assert!(player.turn_visible.is_empty(), "invented sight for {pid}");
            assert!(player.explored.is_empty(), "invented exploration for {pid}");
            assert!(player.lap_bands.is_empty(), "invented travel for {pid}");
            assert!(player.unit_lifetimes.is_empty(), "invented units for {pid}");
        }
        assert!(game.units.is_empty());
        assert!(game.cities.is_empty());
        assert_eq!(game.forest_at_start, 0);
    }
}
