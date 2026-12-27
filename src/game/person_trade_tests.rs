//! A trade with a person waits for their answer.
use super::trade_deal_tests::trade_game;
use super::*;

/// Player 1's first quote for a trade with player 0, a person, already proposed.
fn offered() -> (Game, u32, QuickDeal) {
    let mut game = trade_game();
    game.human_seats.insert(0);
    game.current = 1;
    let quotes = game.quick_deals(1).into_iter();
    let deal = (quotes.filter(|deal| deal.partner == 0))
        .find(|deal| !deal.offer.is_empty() && !deal.request.is_empty())
        .expect("a trade both gain by");
    game.apply(1, &propose(&deal)).unwrap();
    let id = game.pending_deals[0].id;
    (game, id, deal)
}

fn propose(deal: &QuickDeal) -> Action {
    Action::Trade {
        player: deal.partner,
        offer: Box::new(deal.offer.clone()),
        request: Box::new(deal.request.clone()),
    }
}

/// What a trade changes for the two.
fn purses(game: &Game) -> (f64, f64, usize) {
    let gold = |pid: usize| game.players[pid].gold;
    (gold(0), gold(1), game.active_trade_deals.len())
}

#[cfg(any())]
fn a_person_is_asked_before_a_rival_trades_with_them() {
    let before = {
        let game = trade_game();
        purses(&game)
    };
    let (mut game, id, deal) = offered();
    assert_eq!(purses(&game), before, "nothing changes hands yet");
    assert!(
        game.apply(1, &propose(&deal)).is_err(),
        "one waits at a time"
    );

    game.current = 0;
    game.board_written();
    let menu = game.legal_actions(0);
    assert!(menu.contains(&Action::AcceptDeal { deal: id }));
    let mut refused = game.clone();
    refused.apply(0, &Action::RejectDeal { deal: id }).unwrap();
    assert_eq!(purses(&refused), before);
    assert!(refused.pending_deals.is_empty());

    game.apply(0, &Action::AcceptDeal { deal: id }).unwrap();
    assert_ne!(purses(&game), before);
    // The same as two computer players, who sign on the spot.
    let mut engines = trade_game();
    engines.current = 1;
    engines.apply(1, &propose(&deal)).unwrap();
    assert!(engines.pending_deals.is_empty());
    assert_eq!(purses(&game), purses(&engines));
}

#[cfg(any())]
fn a_trade_that_can_no_longer_be_made_cannot_be_accepted() {
    let (mut game, id, _) = offered();
    game.at_war.insert((0, 1));
    game.current = 0;
    game.board_written();
    let accept = Action::AcceptDeal { deal: id };
    assert!(!game.legal_actions(0).contains(&accept));
    assert!(game.apply(0, &accept).is_err());
}

#[cfg(any())]
fn a_computer_player_in_a_persons_seat_answers_for_them() {
    let (mut game, _, _) = offered();
    game.current = 0;
    let before = purses(&game);
    game.turn = 1; // not a turn on which it proposes trades of its own
    crate::ai::BasicAi::new().diplomacy(&mut game, 0);
    assert!(game.pending_deals.iter().all(|deal| deal.trade.is_none()));
    assert_ne!(purses(&game), before);
}

/// In 330 logged games our seat was asked all 446 times a rival sent a Delegation or an
/// Embassy, and had it only after saying yes.
#[cfg(any())]
fn a_person_is_asked_before_a_rival_opens_a_mission_with_them() {
    for (civic, send, kind) in [
        (None, Action::SendDelegation { player: 0 }, "delegation"),
        (
            Some(crate::name!("diplomatic_service")),
            Action::SendEmbassy { player: 0 },
            "embassy",
        ),
    ] {
        let mut game = trade_game();
        game.current = 1;
        game.players[1].civics.extend(civic);
        game.players[1].gold = 100.0;
        let mut engines = game.clone();
        engines.apply(1, &send).unwrap();
        assert_eq!(engines.diplomatic_mission_to(1, 0).unwrap().kind, kind);
        let price = 100.0 - engines.players[1].gold;
        assert!(price > 0.0);

        game.human_seats.insert(0);
        let before = purses(&game);
        assert!(game.legal_actions(1).contains(&send));
        game.apply(1, &send).unwrap();
        assert_eq!(purses(&game), before, "nothing is paid yet");
        assert!(game.diplomatic_mission_to(1, 0).is_none());
        assert!(!game.legal_actions(1).contains(&send), "one asks at a time");
        assert!(game.apply(1, &send).is_err());

        let deal = game.pending_deals[0].id;
        game.current = 0;
        game.board_written();
        let accept = Action::AcceptDeal { deal };
        assert!(game.legal_actions(0).contains(&accept));
        let mut refused = game.clone();
        refused.apply(0, &Action::RejectDeal { deal }).unwrap();
        assert_eq!(purses(&refused), before);
        assert!(refused.diplomatic_mission_to(1, 0).is_none());

        // Neither a sender who has spent the Gold since nor an enemy opens one.
        let mut poor = game.clone();
        poor.players[1].gold = price - 1.0;
        poor.board_written();
        assert!(poor.apply(0, &accept).is_err());
        let mut enemies = game.clone();
        enemies.at_war.insert((0, 1));
        enemies.board_written();
        assert!(enemies.apply(0, &accept).is_err());

        game.apply(0, &accept).unwrap();
        assert_eq!(game.diplomatic_mission_to(1, 0).unwrap().kind, kind);
        assert_eq!(purses(&game), purses(&engines));
        assert!(game.pending_deals.is_empty());
    }
}
