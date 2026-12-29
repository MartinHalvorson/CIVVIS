//! Simulated FFA seats can tell when they may settle their own wars.

use super::*;
use crate::game::trade_deal_tests::trade_game;
use crate::setup::{BaseRuleset, GameSpeed, TurnStructure};

fn table() -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        speed: GameSpeed::Online.id().to_owned(),
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        ..GameOptions::new(3, 40, 24, 714_021, 250, 1)
    });
    game.duel_trades = Some(DuelTrades::CplFfa);
    for first in 0..3 {
        for second in first + 1..3 {
            game.record_contact(first, second);
        }
    }
    game.board_written();
    game
}

fn joint_war() -> Game {
    let mut game = table();
    game.turn = 43;
    for pid in 0..2 {
        game.players[pid]
            .civics
            .insert(crate::name!("foreign_trade"));
    }
    game.apply(
        0,
        &Action::ProposeJointWar {
            player: 1,
            target: 2,
        },
    )
    .unwrap();
    let deal = game.pending_deals.last().unwrap().id;
    game.current = 1;
    game.apply(1, &Action::AcceptDeal { deal }).unwrap();
    game
}

fn check(game: &Game, action: &Action, open: bool) {
    let pid = game.current;
    let view = game.player_decision_view(pid);
    let nested = view.player_decision_view(pid);
    assert!(view.wars.is_empty() && nested.wars.is_empty());
    for mut board in [game.clone(), view, nested] {
        assert_eq!(
            board.legal_actions(pid).contains(action),
            open,
            "menu T{} for {action:?} on view {:?}",
            board.turn,
            board.observed_by
        );
        assert_eq!(
            board.apply(pid, action).is_ok(),
            open,
            "execution T{} for {action:?} on view {:?}",
            board.turn,
            board.observed_by
        );
    }
}

#[cfg(any())]
fn the_menu_reopens_on_the_first_legal_turn_for_both_sides() {
    // At Online speed the ordinary minimum lasts eight turns and a Joint War twenty.
    let mut surprise = table();
    surprise.turn = 55;
    surprise
        .apply(0, &Action::DeclareWar { player: 2 })
        .unwrap();
    for mut game in [surprise, joint_war()] {
        assert_eq!(game.peace_available_at(2, 0), Some(63));
        for turn in 56..=63 {
            game.turn = turn;
            for (seat, other) in [(0, 2), (2, 0)] {
                game.current = seat;
                game.board_written();
                check(&game, &Action::offer_peace(other), turn == 63);
            }
        }
    }
}

fn existing_war() -> Game {
    let mut game = table();
    for seat in 0..3 {
        let settler = game
            .player_unit_ids(seat)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        game.current = seat;
        game.apply(seat, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.turn = 55;
    game.current = 0;
    game.board_written();
    game.apply(0, &Action::DeclareWar { player: 2 }).unwrap();
    game
}

#[cfg(any())]
fn a_second_front_closes_only_its_own_peace_menu() {
    for turn in [62, 63] {
        let mut game = existing_war();
        game.turn = turn;
        game.current = 2;
        game.board_written();
        for mut board in [game.clone(), game.player_decision_view(2)] {
            let next = board.next_id;
            board.sync_war_log();
            assert_eq!(board.next_id, next);
            check(&board, &Action::offer_peace(0), turn == 63);
            board.apply(2, &Action::DeclareWar { player: 1 }).unwrap();
            assert!(board.is_at_war(2, 1));
            check(&board, &Action::offer_peace(0), turn == 63);
            check(&board, &Action::offer_peace(1), false);
            if board.observed_by.is_some() {
                assert!(board.wars.is_empty());
                assert_eq!(board.peace_available_at(2, 0), None);
                assert_eq!(board.peace_available_at(2, 1), None);
                assert!(board.view_blocks_peace(1, 2));
            } else {
                assert_eq!(board.wars[&(0, 2)].started, 55);
                assert_eq!(board.peace_available_at(2, 1), Some(turn + 8));
                board.turn += 8;
                board.board_written();
                check(&board, &Action::offer_peace(1), true);
            }
        }
    }
}

#[cfg(any())]
fn fighting_on_an_existing_front_preserves_an_incoming_peace_decision() {
    for (kill, open) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut game = existing_war();
        game.set_war_ledger(false);
        game.turn = 63;
        game.board_written();
        game.apply(0, &Action::offer_peace(2)).unwrap();
        let accept = Action::AcceptDeal {
            deal: game.pending_deals.last().unwrap().id,
        };
        if !open {
            game.wars.get_mut(&(0, 2)).unwrap().joint_war_until = Some(64);
        }
        game.current = 2;
        let (origin, target) = ((6, 12), (7, 12));
        for pos in [origin, target] {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        let unit = game.spawn_test_unit("archer", 2, origin);
        let enemy = game.spawn_test_unit("warrior", 0, target);
        if kill {
            game.units.get_mut(&enemy).unwrap().hp = 1;
        }
        game.board_written();
        let first = game.player_decision_view(2);
        let nested = first.player_decision_view(2);
        for mut board in [game.clone(), first, nested] {
            board.apply(2, &Action::Ranged { unit, target }).unwrap();
            assert_eq!(board.units.contains_key(&enemy), !kill);
            assert!(board.players[0].alive);
            check(&board, &accept, open);
            if board.observed_by.is_some() {
                assert!(board.wars.is_empty());
                assert_eq!(board.peace_available_at(2, 0), None);
            }
            let refreshed = board.player_decision_view(2);
            assert!(refreshed.chronicle.concluded_wars.is_empty());
            assert!(refreshed.players[0].combat_ledger.is_empty());
            assert!(refreshed.players[0].unit_lifetimes.is_empty());
        }
    }
}

#[cfg(any())]
fn hidden_war_details_and_other_seats_commitments_stay_private() {
    let mut game = joint_war();
    game.turn = 56;
    game.current = 0;
    game.board_written();
    let mut different = game.clone();
    // The same seat still cannot settle. Neither the reason nor the other
    // signatory's release from their commitment changes what it can see.
    let ours = different.wars.get_mut(&(0, 2)).unwrap();
    ours.started = 54;
    ours.casus_belli = None;
    ours.joint_war_until = None;
    different.wars.get_mut(&(1, 2)).unwrap().joint_war_until = None;
    different.board_written();
    assert_ne!(
        game.peace_available_at(0, 2),
        different.peace_available_at(0, 2)
    );
    assert_eq!(different.peace_available_at(1, 2), None);
    let mut first = game.player_decision_view(0);
    let mut second = different.player_decision_view(0);
    assert!(first.wars.is_empty() && second.wars.is_empty());
    assert_eq!(first.peace_available_at(0, 2), None);
    assert_eq!(first.legal_actions(0), second.legal_actions(0));
    assert_eq!(
        serde_json::to_string(&first).unwrap(),
        serde_json::to_string(&second).unwrap()
    );
    for view in [&mut first, &mut second] {
        assert!(view.view_blocks_peace(0, 2) && view.view_blocks_peace(2, 0));
        assert!(!view.view_blocks_peace(1, 2));
        assert!(view.terms_with(0, 1).is_none());
        assert!(!view.can_open_borders(0, 2));
        assert!(!view.can_ally(0, 2));
        assert!(view.apply(0, &Action::offer_peace(2)).is_err());
    }
}

#[cfg(any())]
fn pending_peace_with_or_without_goods_rechecks_the_war_on_receipt() {
    let terms = Action::PeaceTerms {
        player: 1,
        offer: Box::default(),
        request: Box::new(DealItems {
            resources: [("wine".to_owned(), 1)].into(),
            ..Default::default()
        }),
    };
    for action in [Action::offer_peace(1), terms] {
        let mut game = trade_game();
        game.duel_trades = Some(DuelTrades::CplFfa);
        game.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
        game.turn = game.peace_available_at(0, 1).unwrap();
        game.apply(0, &action).unwrap();
        let deal = game.pending_deals.last().unwrap().id;
        game.current = 1;
        // The war was extended while this offer was awaiting an answer.
        game.wars.get_mut(&(0, 1)).unwrap().joint_war_until = Some(game.turn + 1);
        game.board_written();
        check(&game, &Action::AcceptDeal { deal }, false);
        check(&game, &Action::RejectDeal { deal }, true);
        game.turn += 1;
        game.board_written();
        check(&game, &Action::AcceptDeal { deal }, true);
        if matches!(action, Action::PeaceTerms { .. }) {
            let mut view = game.player_decision_view(1);
            assert!(view.has_met(1, 0) && !view.has_met(0, 1));
            view.players[1].met.remove(&0);
            assert!(view.apply(1, &Action::AcceptDeal { deal }).is_err());

            // Contact alone cannot supply a copy the recipient has lost.
            for tile in game.map.tiles.values_mut() {
                if tile.resource == Some(crate::name!("wine")) {
                    tile.resource = None;
                }
            }
            game.board_written();
            check(&game, &Action::AcceptDeal { deal }, false);
        }
    }
}

#[cfg(any())]
fn a_second_view_keeps_only_the_seats_posted_swaps() {
    let mut game = trade_game();
    game.turn = 12;
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.board_written();
    let view = game.player_decision_view(0);
    let mut nested = view.player_decision_view(0);
    let quotes = view.quick_deals(0);
    assert_eq!(quotes.len(), 1);
    assert_eq!(quotes[0].direction, "swap");
    assert_eq!(nested.quick_deals(0), quotes);
    assert!(nested.quick_deals(1).is_empty());
    let trade = Action::Trade {
        player: quotes[0].partner,
        offer: Box::new(quotes[0].offer.clone()),
        request: Box::new(quotes[0].request.clone()),
    };
    nested.apply(0, &trade).unwrap();
    assert!(nested.player_decision_view(0).quick_deals(0).is_empty());
}

#[cfg(any())]
fn a_direct_city_state_war_observes_the_same_minimum() {
    let mut game = table();
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    game.record_contact(0, minor);
    game.apply(0, &Action::DeclareWar { player: minor })
        .unwrap();
    game.board_written();
    let sign = Action::MakePeace { player: minor };
    check(&game, &sign, false);
    game.turn = game.peace_available_at(0, minor).unwrap();
    game.board_written();
    check(&game, &sign, true);
}

#[cfg(any())]
fn ordinary_practice_duels_and_live_boards_get_no_extra_treaty_information() {
    let mut game = joint_war();
    for profile in [None, Some(DuelTrades::Ppl), Some(DuelTrades::RoyalRumble)] {
        game.duel_trades = profile;
        game.board_written();
        let mut view = game.player_decision_view(2);
        assert!(view.treaty_terms.is_none());
        view.sync_war_log();
        assert!(view.wars.contains_key(&(0, 2)));
    }
    game.duel_trades = Some(DuelTrades::CplFfa);
    let seen = game.units[&game.player_unit_ids(0)[0]].pos;
    Arc::make_mut(&mut game.host_observed).insert(seen);
    assert!(game.shown_treaty_terms(0).is_none());
    let mut mirror = game.player_decision_view(0);
    mirror.sync_war_log();
    assert!(mirror.wars.contains_key(&(0, 2)));
}
