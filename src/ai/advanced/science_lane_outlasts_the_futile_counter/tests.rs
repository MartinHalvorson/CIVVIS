use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[cfg(any())]
fn science_lane_outlasts_the_futile_counter_is_opt_in() {
    opt_in_off_in_both_controllers("science-lane-outlasts-the-futile-counter", |ai| {
        ai.science_lane_outlasts_the_futile_counter
    });
}

/// The 102327Z t163 shape: a Science seat at 1161 power asked to counter a
/// culture racer at 1556. Only that counter is passed over: at the 1.5x edge,
/// against a launcher, on another lane or for another counter it reads as
/// before.
#[cfg(any())]
fn a_science_lane_passes_over_a_conquest_counter_short_of_the_edge() {
    let mut game = Game::new_full(2, 40, 28, 7_931, 250, 0, false);
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(0, 1161.0);
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(1, 1556.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let science = Some(VictoryTarget::Science);
    let culture: BTreeMap<usize, i32> = [(1, 63)].into_iter().collect();
    let asks = |ai: &AdvancedAi, game: &Game, target, counter| {
        ai.science_lane_outlasts_the_futile_counter_for(game, 0, target, 1, counter, &culture)
    };
    assert!(
        !asks(&ai, &game, science, GrandStrategy::Conquest),
        "off, nothing moves"
    );
    ai.enable_science_lane_outlasts_the_futile_counter();
    assert!(asks(&ai, &game, science, GrandStrategy::Conquest));
    assert!(!asks(&ai, &game, science, GrandStrategy::Culture));
    assert!(!asks(
        &ai,
        &game,
        Some(VictoryTarget::Domination),
        GrandStrategy::Conquest
    ));
    assert!(!asks(&ai, &game, None, GrandStrategy::Conquest));

    // A rival that also launched but races Culture is still passed over.
    game.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert!(asks(&ai, &game, science, GrandStrategy::Conquest));
    // A rival whose leading race is Science is fought on the launcher war's
    // terms: its counter stands.
    game.players[1]
        .science_projects
        .insert("launch_mars_colony".to_string());
    let launch: BTreeMap<usize, i32> = [(1, 10)].into_iter().collect();
    assert!(!ai.science_lane_outlasts_the_futile_counter_for(
        &game,
        0,
        science,
        1,
        GrandStrategy::Conquest,
        &launch
    ));
    game.players[1].science_projects.clear();

    // At the declaration edge the war can open, and the counter stands.
    std::sync::Arc::make_mut(&mut game.observed_military_power)
        .insert(0, one_war::DECLARATION_EDGE_RATIO * 1556.0);
    assert!(!asks(&ai, &game, science, GrandStrategy::Conquest));
}
