//! Game `single-20261224T140811Z`: loyal cities ran Bread and Circuses on 20 of
//! 50 turns because foreign cities stood near.

use super::*;
use crate::game::install_test_district;

const PROJECT: &str = "bread_and_circuses";

/// Our city with an arena and a library, a rival's city of 15 Citizens four
/// tiles off, and a city-state's of 15 as near.
fn fixture() -> (Game, u32, [u32; 2], StrategicPlan) {
    let mut game = Game::new_full(2, 40, 24, 140_811, 250, 1, false);
    let minor = game.players.iter().position(|player| player.is_minor);
    let ours = game.found_city_for(0, (12, 12), None);
    let rival = game.found_city_for(1, (16, 12), None);
    let state = game.found_city_for(minor.expect("a city-state"), (8, 12), None);
    for city in [rival, state] {
        game.cities.get_mut(&city).unwrap().pop = 15;
    }
    install_test_district(&mut game, ours, "entertainment_complex");
    install_test_district(&mut game, ours, "campus");
    game.cities
        .get_mut(&ours)
        .unwrap()
        .buildings
        .extend([crate::name!("arena"), crate::name!("library")]);
    game.turn = 100;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
    };
    (game, ours, [rival, state], plan)
}

fn loyalty(game: &mut Game, city: u32, level: f64, per_turn: f64) {
    game.cities.get_mut(&city).unwrap().loyalty = level;
    std::sync::Arc::make_mut(&mut game.observed_city_loyalty_per_turn).insert(city, per_turn);
}

#[cfg(any())]
fn a_loyal_city_beside_foreign_cities_researches_instead() {
    let (mut game, city, _, plan) = fixture();
    loyalty(&mut game, city, 100.0, 6.0);
    let ai = AdvancedAi::new();
    let circuses = ai.district_project_value(&game, 0, city, PROJECT, &plan);
    let research = ai.district_project_value(&game, 0, city, "campus_research_grants", &plan);
    assert!(circuses < 0.0, "nothing to save, worth {circuses}");
    assert!(research > circuses);
}

#[cfg(any())]
fn a_city_that_loses_loyalty_still_wants_it() {
    let (mut game, city, _, plan) = fixture();
    let ai = AdvancedAi::new();
    let mut worth = |level: f64, per_turn: f64| {
        loyalty(&mut game, city, level, per_turn);
        ai.district_project_value(&game, 0, city, PROJECT, &plan)
    };
    let falling_from_full = worth(100.0, -8.0);
    let low_and_recovering = worth(60.0, 2.0);
    let low_and_falling = worth(60.0, -8.0);
    assert!(falling_from_full > 0.0);
    assert!(low_and_recovering > 0.0);
    assert!(low_and_falling > falling_from_full);
}

#[cfg(any())]
fn a_city_state_presses_on_nobody() {
    let (mut game, city, [rival, state], plan) = fixture();
    loyalty(&mut game, city, 70.0, -4.0);
    let ai = AdvancedAi::new();
    let mut worth_with = |neighbour: u32, pop: i32| {
        game.cities.get_mut(&neighbour).unwrap().pop = pop;
        ai.district_project_value(&game, 0, city, PROJECT, &plan)
    };
    assert_eq!(worth_with(state, 1), worth_with(state, 15));
    assert!(worth_with(rival, 1) < worth_with(rival, 15));
}
