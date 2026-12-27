use super::super::border_growth_tests::{claim, controlled_game, ring};
use super::*;

#[cfg(any())]
fn the_price_is_the_one_measured_in_live_games() {
    let (mut game, _, _) = controlled_game(942_001);
    game.game_speed = GameSpeed::Online;
    // Medians over tiles of cities that had bought none: 5 for the first,
    // then 10.3, 17.1, 25.7, 36.2, 46.2, 57.3 and 68.3.
    let online: Vec<f64> = (0..8).map(|grown| game.border_tile_price(grown)).collect();
    assert_eq!(online, [5.0, 10.0, 17.0, 26.0, 36.0, 46.0, 57.0, 69.0]);

    game.game_speed = GameSpeed::Standard;
    let standard: Vec<f64> = (0..4).map(|grown| game.border_tile_price(grown)).collect();
    assert_eq!(standard, [10.0, 20.0, 35.0, 52.0]);
}

#[cfg(any())]
fn only_a_tile_the_culture_took_raises_the_price_of_the_next() {
    let (mut game, city, center) = controlled_game(942_002);
    game.players[0].gold = 1_000.0;
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    let grown = |game: &Game| game.cities[&city].border_tiles_grown;

    let bought = ring(&game, center, 2)[0];
    game.apply(
        0,
        &Action::BuyPlot {
            city,
            pos: bought,
            cost: 50.0,
        },
    )
    .unwrap();
    assert_eq!(game.map.tiles[&bought].owner_city, Some(city));
    assert_eq!(grown(&game), 0, "Gold took that one");
    game.culture_bomb(city, bought, true);
    assert_eq!(grown(&game), 0, "and a culture bomb those");
    assert!(game.expand_borders(city));
    assert_eq!(grown(&game), 0, "a Wonder's or a Lavra's tile came free");

    game.cities.get_mut(&city).unwrap().border_culture = 10.0;
    let before = game.cities[&city].owned_tiles.len();
    game.process_city(0, city);
    assert_eq!(game.cities[&city].owned_tiles.len(), before + 1);
    assert_eq!(grown(&game), 1, "Culture took this one, at the first price");
}

#[cfg(any())]
fn a_city_with_nowhere_to_grow_counts_no_tile() {
    let (mut game, city, center) = controlled_game(942_003);
    for radius in 2..=5 {
        for position in ring(&game, center, radius) {
            claim(&mut game, city, position);
        }
    }
    assert!(!game.expand_borders(city));
    game.cities.get_mut(&city).unwrap().border_culture = 100.0;
    game.process_city(0, city);
    assert_eq!(game.cities[&city].border_tiles_grown, 0);
}

#[cfg(any())]
fn a_great_person_acts_where_a_lavra_still_has_land_to_take() {
    let (mut game, large, center) = controlled_game(942_004);
    let far = (game.map.tiles.keys().copied())
        .filter(|at| game.map.tiles[at].owner_city.is_none())
        .max_by_key(|&at| (game.wdist(center, at), at))
        .unwrap();
    let small = game.found_city_for(0, far, None);
    for (city, pop) in [(large, 12), (small, 3)] {
        install_test_district(&mut game, city, "lavra");
        game.cities.get_mut(&city).unwrap().pop = pop;
    }
    let held = |game: &Game| [large, small].map(|city| game.cities[&city].owned_tiles.len());

    let [a, b] = held(&game);
    game.apply_great_person_district_effects(0);
    assert_eq!(
        held(&game),
        [a + 1, b],
        "in the larger city while it has land"
    );

    for radius in 2..=5 {
        for position in ring(&game, center, radius) {
            if game.map.tiles[&position].owner_city.is_none() {
                claim(&mut game, large, position);
            }
        }
    }
    let [a, b] = held(&game);
    game.apply_great_person_district_effects(0);
    assert_eq!(held(&game), [a, b + 1], "then in the other");
}
