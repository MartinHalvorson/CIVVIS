//! The board draws whether a calibrated rival answers an Aid Request; the
//! rival's own view has another seed and must not draw again.

use super::*;

fn asked_of_a_rival(seed: u64, ends: u32) -> Game {
    let mut game = Game::new_full(4, 24, 16, 41, 400, 0, false);
    game.ai_leaves_the_statue = true;
    game.native_competitions = true;
    // The seat under test; the others are the calibrated rivals.
    game.handicap_exempt.insert(0);
    game.seed = seed;
    game.turn = 90;
    game.aid_requests.push(Competition {
        kind: "EMERGENCY_SEND_AID".into(),
        ends,
        target: Some(3),
        scores: Default::default(),
        members: Default::default(),
    });
    game
}

fn on_offer(game: &Game, pid: usize) -> bool {
    game.host_competition(pid, "EMERGENCY_SEND_AID").is_some()
}

#[cfg(any())]
fn a_rivals_plan_and_the_board_agree_on_every_request() {
    let (mut answered, mut left) = (0, 0);
    for seed in 0..12 {
        for ends in 95..105 {
            let game = asked_of_a_rival(seed, ends);
            for pid in [1, 2] {
                let view = game.player_decision_view(pid);
                assert_eq!(
                    on_offer(&view, pid),
                    on_offer(&game, pid),
                    "seed {seed}, ends {ends}, player {pid}"
                );
            }
            if on_offer(&game, 1) {
                answered += 1;
            } else {
                left += 1;
            }
        }
    }
    assert!(answered > 5 && left > 5, "{answered} answered, {left} left");
}

#[cfg(any())]
fn the_answer_holds_on_the_plan_for_as_long_as_the_request_runs() {
    for seed in 0..12 {
        let mut game = asked_of_a_rival(seed, 115);
        let board = on_offer(&game, 1);
        for turn in 90..115 {
            game.turn = turn;
            let view = game.player_decision_view(1);
            assert_eq!(on_offer(&view, 1), board, "seed {seed}, turn {turn}");
        }
    }
}

/// The seat under test is told of every request, those the rivals leave too.
#[cfg(any())]
fn the_seat_under_test_sees_every_request() {
    for seed in 0..12 {
        let game = asked_of_a_rival(seed, 100);
        let view = game.player_decision_view(0);
        assert_eq!(view.aid_requests, game.aid_requests, "seed {seed}");
        assert!(on_offer(&view, 0));
    }
}
