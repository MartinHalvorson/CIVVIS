use super::*;

/// A board with an Aid Request for player 1 that opened at `opened`.
fn board(seed: u64, opened: u32) -> Game {
    let mut game = Game::new(3, 24, 16, seed, 250, 0);
    game.turn = opened;
    game.competition = Some(crate::game::Competition {
        kind: "EMERGENCY_SEND_AID".into(),
        target: Some(1),
        ends: opened + game.standard_duration(REQUEST_STANDARD_TURNS),
        scores: BTreeMap::new(),
    });
    game
}

fn chair() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.set_rival_answers_aid_as_live();
    ai
}

/// Only a calibrated chair is touched, and only by an Aid Request.
#[test]
fn every_other_seat_answers_as_before() {
    let chair = chair();
    let ours = AdvancedAi::new();
    assert!(chair.rival_sends_no_gift());
    assert!(!ours.rival_sends_no_gift());
    for seed in 0..50 {
        let mut game = board(seed, 60);
        assert!(!ours.rival_leaves_the_request(&game));
        game.competition.as_mut().unwrap().kind = "EMERGENCY_WORLD_GAMES".into();
        assert!(!chair.rival_leaves_the_request(&game));
        game.competition = None;
        assert!(!chair.rival_leaves_the_request(&game));
    }
}

/// The share of requests a field answers follows the live rates, and a
/// request's answer holds for as long as it runs.
#[test]
fn a_chair_answers_as_often_as_the_live_field() {
    let late_from = 172;
    let share = |opened: u32| {
        (0..4_000)
            .filter(|seed| AdvancedAi::live_field_answers(*seed, opened + 30, opened, late_from))
            .count() as f64
            / 40.0
    };
    assert!((share(100) - ANSWERED_EARLY_PCT as f64).abs() < 2.5);
    assert!((share(172) - ANSWERED_LATE_PCT as f64).abs() < 2.5);

    let chair = chair();
    let (mut left, mut answered) = (0, 0);
    for seed in 0..60 {
        let mut game = board(seed, 60);
        let first = chair.rival_leaves_the_request(&game);
        if first {
            left += 1;
        } else {
            answered += 1;
        }
        game.turn += 5;
        assert_eq!(chair.rival_leaves_the_request(&game), first, "seed {seed}");
    }
    assert!(
        left > answered && answered > 0,
        "{left} left, {answered} answered"
    );
}
