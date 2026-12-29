//! What the diplomacy ribbon can tell a private free-for-all seat.

use super::*;
use crate::game::trade_deal_tests::trade_game;

fn market(gold: f64, income: f64) -> Game {
    let mut game = trade_game();
    game.turn = 12;
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.players[0].gold = 237.75;
    game.players[0].gold_per_turn = -7.25;
    game.players[1].gold = gold;
    game.players[1].gold_per_turn = income;
    game.board_written();
    game
}

fn views(game: &Game) -> [Game; 2] {
    let first = game.player_decision_view(0);
    let second = first.player_decision_view(0);
    [first, second]
}

#[cfg(any())]
fn hidden_balances_change_neither_the_view_nor_the_posted_exchange() {
    let game = market(257.125, 19.375);
    let mut other = game.clone();
    other.players[1].gold = 257.875;
    other.players[1].gold_per_turn = -33.375;
    other.board_written();
    assert_ne!(game.military_power(1), other.military_power(1));
    let quotes = game.quick_deals(0);
    assert_eq!(quotes.len(), 1);
    assert_eq!(other.quick_deals(0), quotes);
    let quote = &quotes[0];
    for item in [&quote.offer, &quote.request] {
        assert_eq!((item.gold, item.gold_per_turn), (0.0, 0.0));
    }
    for (first, second) in views(&game).into_iter().zip(views(&other)) {
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
        assert_eq!(first.legal_actions(0), second.legal_actions(0));
        for mut view in [first, second] {
            assert_eq!(view.players[0].gold, 237.75);
            assert_eq!(view.players[0].gold_per_turn, -7.25);
            assert_eq!(view.military_power(0), game.military_power(0));
            assert_eq!(view.players[1].gold, 257.0);
            assert_eq!(view.players[1].gold_per_turn, 0.0);
            assert_eq!(view.available_deal_gpt(1), 0.0);
            assert_eq!(view.military_power(1), 20.0);
            assert_eq!(view.observed_military_power[&1], 20.0);
            assert_eq!(view.quick_deals(0), quotes);
            assert!(view.war_eve_deals(0, 1).is_empty());
            let swap = |gold, gold_per_turn| Action::Trade {
                player: 1,
                offer: Box::new(quote.offer.clone()),
                request: Box::new(DealItems {
                    gold,
                    gold_per_turn,
                    ..quote.request.clone()
                }),
            };
            assert!(view.apply(0, &swap(1.0, 0.0)).is_err());
            assert!(view.apply(0, &swap(0.0, 1.0)).is_err());
            view.apply(0, &swap(0.0, 0.0)).unwrap();
        }
    }
}

#[cfg(any())]
fn changing_whole_gold_changes_only_the_ribbon_balance() {
    let mut game = market(257.125, 19.375);
    let warrior = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "warrior")
        .unwrap();
    let pos = game.cities[&game.player_city_ids(1)[0]].pos;
    game.units.get_mut(&warrior).unwrap().hp = 74;
    let archer = game.spawn_test_unit("archer", 1, pos);
    game.units.get_mut(&archer).unwrap().hp = 34;
    game.board_written();
    let original = game.quick_deals(0);
    for gold in [0.0_f64, 0.875, 257.125, 496.375] {
        game.players[1].gold = gold;
        game.board_written();
        for view in views(&game) {
            assert_eq!(view.players[1].gold, gold.floor());
            assert_eq!(view.quick_deals(0), original);
            // A Warrior at 74 HP and an Archer at 34 HP. Round 14.8 + 8.5 once.
            assert_eq!(view.observed_military_power[&1], 23.0);
            assert_eq!(view.military_power(1), 23.0);
        }
    }
}

#[cfg(any())]
fn cache_reuse_across_profiles_cannot_change_what_the_seat_sees() {
    let mut game = market(257.875, 19.375);
    let full = game.military_power(1);
    for profile in [None, Some(DuelTrades::Ppl), Some(DuelTrades::RoyalRumble)] {
        game.duel_trades = profile;
        let normal = game.player_decision_view(0);
        assert_eq!(normal.players[1].gold, 257.875);
        assert_eq!(normal.players[1].gold_per_turn, 19.375);
        assert_eq!(normal.military_power(1), full);
        game.duel_trades = Some(DuelTrades::CplFfa);
        let practice = game.player_decision_view(0);
        assert_eq!(practice.players[1].gold, 257.0);
        assert_eq!(practice.players[1].gold_per_turn, 0.0);
        assert_eq!(practice.military_power(1), 20.0);
        assert_eq!(game.military_power(1), full);
    }
    let seen = game.units[&game.player_unit_ids(0)[0]].pos;
    Arc::make_mut(&mut game.host_observed).insert(seen);
    Arc::make_mut(&mut game.observed_military_power).insert(1, 402.125);
    for mirror in views(&game) {
        assert_eq!(mirror.players[1].gold, 257.875);
        assert_eq!(mirror.players[1].gold_per_turn, 19.375);
        assert_eq!(mirror.military_power(1), 402.125);
        assert_eq!(mirror.observed_military_power[&1], 402.125);
    }
}

#[cfg(any())]
fn an_unmet_major_and_a_known_city_state_show_no_money() {
    let mut game = Game::new_full(2, 32, 20, 714_021, 250, 1, false);
    game.duel_trades = Some(DuelTrades::CplFfa);
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    game.record_contact(0, minor);
    assert!(!game.has_met(0, 1));
    for other in [1, minor] {
        game.players[other].gold = 496.375;
        game.players[other].gold_per_turn = 339.0;
    }
    game.board_written();
    for view in views(&game) {
        assert!(!view.observed_military_power.contains_key(&1));
        for other in [1, minor] {
            assert_eq!(view.players[other].gold, 0.0);
            assert_eq!(view.players[other].gold_per_turn, 0.0);
        }
    }
}

#[cfg(any())]
fn a_wartime_rival_shows_the_same_figures_before_and_after_peace_opens() {
    let mut game = market(257.875, 19.375);
    game.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let release = game.peace_available_at(0, 1).unwrap();
    for turn in [release - 1, release] {
        game.turn = turn;
        game.board_written();
        for view in views(&game) {
            assert!(view.wars.is_empty());
            assert_eq!(view.players[1].gold, 257.0);
            assert_eq!(view.players[1].gold_per_turn, 0.0);
            assert_eq!(view.military_power(1), 20.0);
            assert_eq!(
                view.legal_actions(0).contains(&Action::offer_peace(1)),
                turn == release
            );
        }
    }
}
