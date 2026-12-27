use super::*;

/// Four majors on a fresh board at turn 20, no religion founded, our capital
/// standing, at Deity.
fn deity_board() -> Game {
    let mut game = Game::new_full(4, 44, 26, 936_431, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    game.turn = 20;
    game.difficulty = "deity".to_string();
    game
}

/// The deployment's race genes on a seat aiming at `target`, as a faithful
/// chair or not.
fn chair(target: VictoryTarget, faithful: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_immortal_skips_the_prophet_race();
    ai.enable_enter_the_prophet_race_2();
    if faithful {
        ai.rival_races_for_the_prophet = true;
    }
    ai
}

/// The race still closes for a faithful chair once it has a religion, and
/// still opens for a Prophet it holds.
#[cfg(any())]
fn a_faithful_chair_keeps_the_races_own_limits() {
    let mut founded = deity_board();
    founded.players[0].religion = Some("Ours".to_string());
    assert!(!chair(VictoryTarget::Science, true).prophet_race_open_for(&founded, 0));
    let mut pending = deity_board();
    pending.players[0].prophet_pending = true;
    assert!(chair(VictoryTarget::Culture, false).prophet_race_open_for(&pending, 0));
}

/// No measured seat carries the flag: a fresh agent does not race on the
/// Science lane.
#[cfg(any())]
fn a_measured_seat_is_not_a_faithful_chair() {
    let ai = AdvancedAi::new();
    assert!(!ai.rival_races_for_the_prophet);
}

/// Each chair enters at its own turn: the first of the live spread from the
/// start, the last not before the live field's own last Prophets.
#[cfg(any())]
fn chairs_enter_the_race_at_their_own_turns() {
    let mut board = deity_board();
    let mut late = chair(VictoryTarget::Science, true);
    late.rival_race_draw = 0.6;
    assert!(chair(VictoryTarget::Science, true).prophet_race_open_for(&board, 0));
    assert!(!late.prophet_race_open_for(&board, 0));
    board.turn = 45;
    assert!(late.prophet_race_open_for(&board, 0));
}

/// The spread passes through the live medians and never runs backwards, and
/// the chairs of many games fall evenly across it.
#[cfg(any())]
fn the_draw_follows_the_live_spread() {
    assert_eq!(prophet_turn("deity", 0.5), 42.0);
    assert_eq!(prophet_turn("king", 0.5), 56.0);
    assert_eq!(prophet_turn("deity", 1.0), 110.0);
    for step in 1..=100 {
        let (before, after) = (f64::from(step - 1) / 100.0, f64::from(step) / 100.0);
        assert!(prophet_turn("king", before) <= prophet_turn("king", after));
    }
    let draws: Vec<f64> = (0..200)
        .flat_map(|seed| (0..5).map(move |chair| race_draw(seed, chair)))
        .collect();
    let mean = draws.iter().sum::<f64>() / draws.len() as f64;
    assert!(draws.iter().all(|draw| (0.0..1.0).contains(draw)));
    assert!((mean - 0.5).abs() < 0.03, "{mean}");
}
