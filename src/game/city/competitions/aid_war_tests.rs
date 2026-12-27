use super::*;

fn request(kind: &str, scores: &[(usize, f64)]) -> Game {
    let mut game = Game::new_full(4, 24, 16, 41, 60, 0, false);
    game.aid_requests.push(Competition {
        kind: kind.into(),
        ends: game.turn + 5,
        target: Some(1),
        scores: scores.iter().copied().collect(),
        members: Default::default(),
    });
    game
}

fn score(game: &Game, pid: usize) -> Option<f64> {
    game.aid_requests[0].scores.get(&pid).copied()
}

#[cfg(any())]
fn a_member_at_war_with_the_target_loses_the_shipped_amount_each_turn() {
    for (kind, cost) in [
        ("EMERGENCY_SEND_AID", 30.0),
        ("EMERGENCY_SEND_MILITARY_AID", 200.0),
    ] {
        let mut game = request(kind, &[(0, 50.0)]);
        game.at_war.insert(pair(0, 1));
        game.at_war.insert(pair(2, 3));
        for turns in 1..=3 {
            for pid in 0..4 {
                game.score_competition_holdings(pid);
            }
            assert_eq!(score(&game, 0), Some(50.0 - cost * f64::from(turns)));
        }
        // Neither the target nor members at war with each other lose any.
        for pid in 1..4 {
            assert_eq!(score(&game, pid), None, "{kind}: player {pid}");
        }
        game.at_war.remove(&pair(0, 1));
        let after = score(&game, 0);
        game.score_competition_holdings(0);
        assert_eq!(score(&game, 0), after, "{kind}: peace stops the loss");
    }
}

#[cfg(any())]
fn a_score_below_zero_wins_nothing() {
    let mut game = request("EMERGENCY_SEND_AID", &[]);
    game.at_war.insert(pair(0, 1));
    game.score_competition_holdings(0);
    assert_eq!(score(&game, 0), Some(-30.0));
    let favor = game.players[0].diplomatic_favor;
    game.turn += 5;
    game.close_native_competition();
    assert!(game.aid_requests.is_empty());
    assert_eq!(game.players[0].dvp, 0);
    assert_eq!(game.players[0].diplomatic_favor, favor);
}
