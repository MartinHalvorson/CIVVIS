use super::*;
use crate::game::{trade_deal_tests::trade_game, Action};

const CASHLESS: [DuelTrades; 2] = [DuelTrades::RoyalRumble, DuelTrades::CplFfa];

fn gold() -> DealItems {
    DealItems {
        gold: 27.0,
        ..Default::default()
    }
}

fn offer() -> Action {
    Action::ProposeDeal {
        player: 1,
        give_gold: 27.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: false,
        peace: false,
        alliance: None,
    }
}

#[test]
fn trade_items_match_each_preset_for_both_parties() {
    let mut game = trade_game();
    let strategic = DealItems {
        resources: [("iron".into(), 2)].into(),
        ..Default::default()
    };
    let allowed = DealItems {
        resources: [("silk".into(), 1)].into(),
        great_works: [("writing".into(), 1)].into(),
        open_borders: true,
        ..Default::default()
    };
    for (item, ppl, rumble, ffa) in [
        (
            DealItems {
                cities: vec![1],
                ..Default::default()
            },
            false,
            false,
            false,
        ),
        (
            DealItems {
                captured_spies: vec![2],
                ..Default::default()
            },
            false,
            true,
            false,
        ),
        (gold(), true, false, false),
        (
            DealItems {
                gold_per_turn: 3.0,
                ..Default::default()
            },
            true,
            false,
            false,
        ),
        (
            DealItems {
                diplomatic_favor: 3.0,
                ..Default::default()
            },
            true,
            true,
            false,
        ),
        (strategic, true, false, false),
        (allowed, true, true, true),
    ] {
        let empty = DealItems::default();
        for (rules, allowed) in [
            (None, true),
            (Some(DuelTrades::Ppl), ppl),
            (Some(DuelTrades::RoyalRumble), rumble),
            (Some(DuelTrades::CplFfa), ffa),
        ] {
            game.duel_trades = rules;
            for (a, b) in [(&item, &empty), (&empty, &item)] {
                assert_eq!(
                    game.check_league_terms(0, a, b).is_ok(),
                    allowed,
                    "{rules:?} {item:?}"
                );
            }
        }
    }
}

#[test]
fn duel_trades_reject_gold_gifts_and_proposals_before_transfer() {
    for action in [
        offer(),
        Action::Trade {
            player: 1,
            offer: Box::new(gold()),
            request: Box::default(),
        },
    ] {
        let mut game = trade_game();
        let balances = [game.players[0].gold, game.players[1].gold];
        for profile in CASHLESS {
            game.duel_trades = Some(profile);
            assert!(game.apply(0, &action).is_err());
            assert!(game.pending_deals.is_empty());
            assert_eq!(balances, [game.players[0].gold, game.players[1].gold]);
        }
        game.duel_trades = Some(DuelTrades::Ppl);
        game.apply(0, &action).unwrap();
    }
}

#[test]
fn duel_trades_recheck_an_old_offer_and_allow_its_rejection() {
    let mut game = trade_game();
    game.apply(0, &offer()).unwrap();
    let deal = game.pending_deals.last().unwrap().id;
    game.current = 1;
    for profile in CASHLESS {
        game.duel_trades = Some(profile);
        assert!(game.apply(1, &Action::AcceptDeal { deal }).is_err());
        assert_eq!(game.players[0].gold, 500.0);
    }
    game.apply(1, &Action::RejectDeal { deal }).unwrap();
}

#[test]
fn duel_trades_reject_paid_peace_in_either_direction() {
    let mut game = trade_game();
    game.at_war.insert((0, 1));
    game.turn += 10;
    game.board_written();
    for (give, take) in [
        (gold(), DealItems::default()),
        (DealItems::default(), gold()),
    ] {
        let action = Action::PeaceTerms {
            player: 1,
            offer: Box::new(give),
            request: Box::new(take),
        };
        let mut allowed = game.clone();
        allowed.duel_trades = Some(DuelTrades::Ppl);
        allowed.apply(0, &action).unwrap();
        for profile in CASHLESS {
            game.duel_trades = Some(profile);
            assert!(game.apply(0, &action).is_err());
            assert!(game.pending_deals.is_empty());
        }
    }
}

#[test]
fn duel_trades_hide_cash_quotes_and_demands_for_both_seats() {
    let mut game = trade_game();
    for seat in 0..2 {
        // Its own market turn, on which its view has the board's quotes.
        game.turn = 12 + seat as u32;
        game.board_written();
        game.duel_trades = Some(DuelTrades::Ppl);
        let quotes = game.quick_deals(seat);
        assert!(!quotes.is_empty());
        let mut view = game.player_decision_view(seat);
        assert!(!view.quick_deals(seat).is_empty());
        game.duel_trades = Some(DuelTrades::RoyalRumble);
        view.duel_trades = game.duel_trades;
        assert!(game.quick_deals(seat).is_empty());
        assert!(view.quick_deals(seat).is_empty());
        assert!(game.player_decision_view(seat).quick_deals(seat).is_empty());
    }
    game.apply(0, &Action::Denounce { player: 1 }).unwrap();
    let demand = Action::DemandGold {
        player: 1,
        gold: 20.0,
    };
    assert!(!game.demand_available(0, 1));
    assert!(game.apply(0, &demand).is_err());
    assert!(game.pending_deals.is_empty());
    game.duel_trades = Some(DuelTrades::Ppl);
    assert!(game.demand_available(0, 1));
    game.apply(0, &demand).unwrap();
}

#[test]
fn duel_trades_bar_gold_in_each_payment_field_but_leave_free_pacts_alone() {
    for slot in 0..4 {
        let mut amounts = [0.0; 4];
        amounts[slot] = 1.0;
        let mut game = trade_game();
        let mut proposal = Action::ProposeDeal {
            player: 1,
            give_gold: amounts[0],
            give_gpt: amounts[1],
            request_gold: amounts[2],
            request_gpt: amounts[3],
            open_borders: false,
            friendship: true,
            peace: false,
            alliance: None,
        };
        for profile in CASHLESS {
            game.duel_trades = Some(profile);
            assert!(game.apply(0, &proposal).is_err());
            assert!(game.pending_deals.is_empty());
        }
        if let Action::ProposeDeal {
            give_gold,
            give_gpt,
            request_gold,
            request_gpt,
            ..
        } = &mut proposal
        {
            *give_gold = 0.0;
            *give_gpt = 0.0;
            *request_gold = 0.0;
            *request_gpt = 0.0;
        }
        for profile in CASHLESS {
            let mut free = game.clone();
            free.duel_trades = Some(profile);
            free.apply(0, &proposal).unwrap();
        }
    }
}
