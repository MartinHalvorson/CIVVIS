use super::*;
use crate::setup::GameSpeed;

/// Seat 0's city at (6, 14) on one flat continent, Writing under study one
/// Science short of its price, and a Warrior of seat 1's one tile out of sight of
/// a Scout of ours.
fn one_science_short() -> (Game, u32) {
    let mut game = Game::new_full(2, 60, 30, 77, 200, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "plains".into();
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.players[0].civ = "Rome".into();
    game.game_speed = GameSpeed::Online;
    game.found_city_for(0, (6, 14), None);
    game.found_city_for(1, (44, 14), None);
    game.players[0].techs.insert(crate::name!("pottery"));
    game.do_research(0, "writing").unwrap();
    game.players[0].research_progress = game.tech_cost("writing") - 1.0;
    let scout = game.spawn_test_unit("scout", 0, (20, 14));
    game.spawn_test_unit("warrior", 1, (23, 14));
    game.players[0].met.clear();
    game.players[1].met.clear();
    game.current = 0;
    (game, scout)
}

fn step(game: &mut Game, unit: u32, to: Pos) {
    game.apply(0, &Action::Move { unit, to }).unwrap();
}

/// Meeting the first rival brings Writing's Eureka and with it Writing, and a
/// Campus can be ordered in the same turn.
#[cfg(any())]
fn meeting_a_rival_can_finish_writing_on_the_spot() {
    let (mut game, scout) = one_science_short();
    let writing = crate::name!("writing");
    let campus_is_open = |game: &Game| {
        let city = game.player_city_ids(0)[0];
        (game.producible_items(0, city).iter())
            .any(|item| matches!(item, Item::District { district, .. } if *district == "campus"))
    };
    assert!(!campus_is_open(&game));
    assert!(!game.players[0].techs.contains(&writing));
    step(&mut game, scout, (21, 14));
    assert!(game.has_met(0, 1), "two tiles away");
    assert!(game.players[0].techs.contains(&writing));
    assert_eq!(game.players[0].research, None);
    assert_eq!(game.players[0].research_overflow, 0.0);
    assert!(campus_is_open(&game), "and so is its district");
}

/// A boost that does not pay for the rest is there at once, and no more.
#[cfg(any())]
fn a_boost_that_falls_short_only_adds_its_share() {
    let (mut game, scout) = one_science_short();
    let writing = crate::name!("writing");
    game.players[0].research_progress = 2.0;
    step(&mut game, scout, (21, 14));
    let credit = game.node_boost_credit(0, writing, true);
    assert!(game.players[0].boosted_techs.contains(&writing));
    assert!(!game.players[0].techs.contains(&writing));
    assert_eq!(game.players[0].research_progress, 2.0 + credit);
}

/// What was paid in full before the action, by Science left over, still waits
/// for the turn to end: only a boost finishes a study at once.
#[cfg(any())]
fn only_a_boost_finishes_a_study_between_turns() {
    let (mut game, scout) = one_science_short();
    let writing = crate::name!("writing");
    game.players[0].boosted_techs.insert(writing);
    game.players[0].research_progress = game.tech_cost("writing");
    step(&mut game, scout, (21, 14));
    assert!(game.has_met(0, 1));
    assert!(!game.players[0].techs.contains(&writing));
}

/// A plan and a live board leave the boosts to the game itself.
#[cfg(any())]
fn a_plan_and_a_live_board_earn_nothing() {
    let (game, scout) = one_science_short();
    let step = Action::Move {
        unit: scout,
        to: (21, 14),
    };
    let nothing = |game: &Game| matches!(game.may_earn_a_boost(0, &step), MayEarn::Nothing);
    assert!(!nothing(&game));
    let mut plan = game.clone();
    plan.planning_role = PlanningRole::Seat;
    assert!(nothing(&plan));
    assert!(matches!(
        game.may_earn_a_boost(0, &Action::EndTurn),
        MayEarn::Nothing
    ));
}

/// A city-state met and conquered since still counts for Political Philosophy.
#[cfg(any())]
fn a_fallen_city_state_was_met_all_the_same() {
    let mut game = Game::new_full(2, 40, 26, 78, 200, 3, false);
    let states: Vec<usize> = (game.players.iter())
        .filter(|player| player.is_city_state() && !player.is_free_city)
        .map(|player| player.id)
        .collect();
    assert_eq!(states.len(), 3);
    let boosted = |game: &Game| {
        (game.players[0].boosted_civics).contains(&crate::name!("political_philosophy"))
    };
    for state in &states[..2] {
        game.record_contact(0, *state);
    }
    game.players[states[0]].alive = false;
    game.earn_boosts_now(0);
    assert!(!boosted(&game), "two met");
    game.record_contact(0, states[2]);
    game.earn_boosts_now(0);
    assert!(boosted(&game), "three met, two left");
}

/// Tiles seen for the first time can only show a second continent. Once that has been
/// answered for, a step over new ground is no reason to look for boosts.
#[cfg(any())]
fn new_ground_counts_until_a_second_continent_is_found() {
    let (mut game, scout) = one_science_short();
    let looks = |game: &mut Game, to: Pos| {
        let before = game.found_on_the_way(0);
        let seen = game.players[0].explored.len();
        step(game, scout, to);
        assert!(
            game.players[0].explored.len() > seen,
            "new ground at {to:?}"
        );
        assert!(!game.has_met(0, 1), "and nobody on it");
        before != game.found_on_the_way(0)
    };
    assert!(looks(&mut game, (20, 13)));
    let civic = crate::name!("foreign_trade");
    game.players[0].boosted_civics.insert(civic);
    assert!(!looks(&mut game, (20, 12)));
}
