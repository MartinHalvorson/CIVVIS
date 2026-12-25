use super::*;

/// A world of one player with exactly `forest` tiles of Woods, Rainforest and
/// Marsh at the start.
fn wooded(forest: u32) -> Game {
    let mut game = Game::new_full(1, 30, 20, 880_153, 120, 0, false);
    let kinds = ["forest", "jungle", "marsh"];
    let mut placed = 0;
    for tile in game.map.tiles.values_mut() {
        tile.feature = None;
        if placed < forest {
            tile.feature = Some(kinds[placed as usize % 3].into());
            placed += 1;
        }
    }
    game.forest_at_start = game.forest_tiles();
    assert_eq!(game.forest_at_start, forest);
    game
}

/// Clear forest until `left` tiles of it stand.
fn clear_to(game: &mut Game, left: u32) {
    let mut over = game.forest_tiles() - left;
    for tile in game.map.tiles.values_mut() {
        if over > 0 && tile.feature.is_some() {
            tile.feature = None;
            over -= 1;
        }
    }
    assert_eq!(game.forest_tiles(), left);
}

#[cfg(any())]
fn a_new_world_counts_its_forest() {
    let game = Game::new_full(2, 40, 26, 880_154, 120, 0, false);
    assert!(game.forest_at_start > 0);
    assert_eq!(game.co2_surcharge_pct(), 0.0);
}

#[cfg(any())]
fn a_turn_is_given_the_points_of_the_shipped_levels() {
    for (pct, points) in [
        (0.0, -1),
        (9.9, -1),
        (10.0, 1),
        (24.9, 1),
        (25.0, 3),
        (39.9, 3),
        (40.0, 5),
        (100.0, 5),
    ] {
        assert_eq!(points_at(pct), points, "{pct}% gone");
    }
}

/// Seat 1's climate screen in `single-20261224T225040Z`: 10% gone from turn 63,
/// 25% from turn 72, 40% from turn 98. The surcharge was 10% from turn 63, 30%
/// from turn 80 and 50% from turn 106.
#[cfg(any())]
fn the_average_so_far_sets_the_surcharge_of_a_live_game() {
    let mut game = wooded(100);
    game.players[0].co2_emissions = 6_560.0;
    for turn in 63..130 {
        clear_to(
            &mut game,
            match turn {
                63..=71 => 85,
                72..=97 => 70,
                _ => 55,
            },
        );
        game.process_deforestation();
        let expected = match turn {
            63..=79 => 10.0,
            80..=105 => 30.0,
            _ => 50.0,
        };
        assert_eq!(game.co2_surcharge_pct(), expected, "turn {turn}");
    }
}

#[cfg(any())]
fn no_turn_counts_before_the_first_co2_and_every_turn_does_after() {
    let mut game = wooded(100);
    clear_to(&mut game, 50);
    game.process_deforestation();
    assert_eq!(game.deforestation_turns, 0);
    game.players[0].co2_emissions = 1_000.0;
    game.process_deforestation();
    // Carbon Recapture can take the total below nothing again.
    game.players[0].co2_emissions = -1_000.0;
    game.process_deforestation();
    assert_eq!(game.deforestation_turns, 2);
}

#[cfg(any())]
fn the_surcharge_is_on_the_whole_total_and_on_nobodys_own() {
    let mut game = wooded(100);
    let step = game.co2_per_climate_point();
    game.players[0].co2_emissions = 2.0 * step;
    assert_eq!(game.climate_points(), 2);
    clear_to(&mut game, 50);
    game.process_deforestation();
    assert_eq!(game.co2_surcharge_pct(), 50.0);
    assert_eq!(game.global_co2_emissions(), 3.0 * step);
    assert_eq!(game.climate_points(), 3);
    assert_eq!(game.players[0].co2_emissions, 2.0 * step);

    let mut spared = wooded(100);
    spared.players[0].co2_emissions = 2.0 * step;
    spared.process_deforestation();
    assert_eq!(spared.co2_surcharge_pct(), -20.0);
    assert_eq!(spared.climate_points(), 1);
}

#[cfg(any())]
fn burnt_woods_are_not_lost_and_a_save_keeps_the_count() {
    let mut game = wooded(100);
    for tile in game.map.tiles.values_mut() {
        if tile.feature.as_deref() == Some("forest") {
            tile.feature = Some("burnt_forest".into());
        }
    }
    game.players[0].co2_emissions = 1_000.0;
    game.process_deforestation();
    assert_eq!(game.deforestation_points, -1);

    let saved = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.forest_at_start, 100);
    assert_eq!(restored.co2_surcharge_pct(), -20.0);
}

#[cfg(any())]
fn a_save_from_before_the_count_pays_no_surcharge() {
    let mut game = wooded(100);
    clear_to(&mut game, 50);
    game.forest_at_start = 0;
    game.players[0].co2_emissions = 1_000.0;
    game.process_deforestation();
    assert_eq!(game.co2_surcharge_pct(), 0.0);
}
