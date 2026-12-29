//! A permitted Premier correction must remove the recipient's deficit.

use super::*;
use crate::setup::BaseRuleset;

fn table() -> Game {
    let mut game = crate::game::trade_deal_tests::trade_game();
    game.base_ruleset = BaseRuleset::CplPractice;
    game.players[0].team = Some(0);
    game.players[1].team = Some(1);
    game.players[1].gold_per_turn = -4.0;
    game
}

fn payment(rate: f64) -> DealItems {
    DealItems {
        gold_per_turn: rate,
        ..DealItems::default()
    }
}

fn transfer(rate: f64) -> Action {
    Action::Trade {
        player: 1,
        offer: Box::new(payment(rate)),
        request: Box::default(),
    }
}

fn proposal(give: f64, request: f64) -> Action {
    Action::ProposeDeal {
        player: 1,
        give_gold: 0.0,
        give_gpt: give,
        request_gold: 0.0,
        request_gpt: request,
        open_borders: request > 0.0,
        friendship: false,
        peace: false,
        alliance: None,
    }
}

#[cfg(any())]
fn a_cash_reserve_does_not_cover_a_recurring_deficit() {
    for team in [0, 1] {
        let mut game = table();
        game.players[1].team = Some(team);
        assert_eq!(game.players[1].gold, 500.0);
        assert!(game.apply(0, &transfer(3.99)).is_err());
        assert!(game.active_trade_deals.is_empty());
        game.apply(0, &transfer(4.0)).unwrap();
        assert_eq!(game.available_deal_gpt(1), 0.0);
        // The initial correction counts when evaluating the next payment.
        game.apply(0, &transfer(1.5)).unwrap();
        assert_eq!(game.available_deal_gpt(1), 1.5);
        assert_eq!(game.available_deal_gpt(0), 4.5);
        assert!(game.apply(0, &transfer(4.51)).is_err());
        assert_eq!(game.active_trade_deals.len(), 2);
    }
}

#[cfg(any())]
fn the_recipient_must_still_qualify_on_acceptance() {
    let mut game = table();
    assert!(game.apply(0, &proposal(2.0, 0.0)).is_err());
    game.apply(0, &proposal(4.0, 0.0)).unwrap();
    let deal = game.pending_deals[0].id;
    game.current = 1;
    game.players[1].gold_per_turn = -5.0;
    assert!(game.apply(1, &Action::AcceptDeal { deal }).is_err());
    assert!(game.active_trade_deals.is_empty());
    assert_eq!(game.pending_deals.len(), 1);
    game.players[1].gold_per_turn = -4.0;
    game.apply(1, &Action::AcceptDeal { deal }).unwrap();
    assert_eq!(game.active_trade_deals.len(), 1);
}

#[cfg(any())]
fn the_requester_can_be_the_one_in_deficit_in_diplomacy_and_peace() {
    let mut game = table();
    game.players[0].gold_per_turn = -4.0;
    game.players[1].gold_per_turn = 10.0;
    assert!(game.apply(0, &proposal(0.0, 2.0)).is_err());
    game.apply(0, &proposal(0.0, 4.0)).unwrap();
    game.pending_deals.clear();
    game.at_war.insert(pair(0, 1));
    game.turn += 10;
    game.board_written();
    let peace = |rate| Action::PeaceTerms {
        player: 1,
        offer: Box::default(),
        request: Box::new(payment(rate)),
    };
    assert!(game.apply(0, &peace(2.0)).is_err());
    game.apply(0, &peace(4.0)).unwrap();
    let deal = game.pending_deals[0].id;
    game.current = 1;
    game.players[0].gold_per_turn = -5.0;
    assert!(game.apply(1, &Action::AcceptDeal { deal }).is_err());
    assert!(game.is_at_war(0, 1));
}

#[cfg(any())]
fn cash_and_ordinary_rules_stay_available() {
    let mut game = table();
    let cash = Action::Trade {
        player: 1,
        offer: Box::new(DealItems {
            gold: 3.0,
            ..DealItems::default()
        }),
        request: Box::default(),
    };
    game.apply(0, &cash).unwrap();
    assert_eq!(game.players[1].gold, 503.0);
    assert!(game.apply(0, &transfer(1.0)).is_err());
    game.base_ruleset = BaseRuleset::Bbg;
    game.apply(0, &transfer(1.0)).unwrap();
    let mut game = table();
    game.players[1].team = None;
    game.apply(0, &transfer(1.0)).unwrap();
}
