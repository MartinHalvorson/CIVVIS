use super::*;
use crate::game::trade_deal_tests::trade_game;

/// Seat 0 holds two silks and seat 1 two wines, neither sees the other's
/// land, and it is seat 0's turn to trade.
fn market() -> Game {
    let mut game = trade_game();
    game.turn = 12;
    game.board_written();
    game
}

fn trade(deal: &QuickDeal) -> Action {
    Action::Trade {
        player: deal.partner,
        offer: Box::new(deal.offer.clone()),
        request: Box::new(deal.request.clone()),
    }
}

#[test]
fn a_seat_is_quoted_what_the_board_would_trade() {
    let game = market();
    let view = game.player_decision_view(0);
    let quotes = view.quick_deals(0);
    assert_eq!(quotes, game.quick_deals(0));
    for (direction, item) in [("buy", "wine"), ("sell", "silk")] {
        let deal = quotes
            .iter()
            .find(|deal| deal.direction == direction && deal.item == item)
            .unwrap();
        for board in [&game, &view] {
            let mut board = board.clone();
            board.apply(0, &trade(deal)).unwrap();
        }
    }
    assert_eq!(
        view.resource_access_count(1, "wine"),
        0,
        "the wine itself stays out of sight"
    );
}

#[test]
fn a_rival_that_has_silk_is_not_offered_a_first_copy() {
    let mut game = market();
    let sells_silk = |game: &Game| {
        let view = game.player_decision_view(0);
        view.quick_deals(0)
            .iter()
            .any(|deal| deal.direction == "sell" && deal.item == "silk")
    };
    assert!(sells_silk(&game), "a rival that has none");
    let city = game.player_city_ids(1)[0];
    let plot = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| game.city_at(*at).is_none() && game.map.tiles[at].resource.is_none())
        .unwrap();
    let tile = game.map.tiles.get_mut(&plot).unwrap();
    tile.resource = Some(crate::name!("silk"));
    tile.improvement = Some(crate::name!("plantation"));
    game.board_written();
    assert!(!sells_silk(&game), "a second copy is worth little to it");
}

#[test]
fn the_market_opens_on_the_turns_a_seat_trades() {
    let mut game = market();
    assert!(game.player_decision_view(1).deal_quotes.is_none());
    game.turn = 13;
    game.board_written();
    assert!(game.player_decision_view(0).deal_quotes.is_none());
    assert!(game.player_decision_view(1).deal_quotes.is_some());
    // Every second turn it sells what it has spare.
    game.turn = 14;
    game.board_written();
    assert!(game.player_decision_view(0).deal_quotes.is_some());
    // And at once when it is short of Gold or a city of Amenities.
    game.turn = 13;
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = -2.0;
    game.board_written();
    assert!(game.player_decision_view(0).deal_quotes.is_some());
    game.players[0].gold = 500.0;
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = 14;
    game.board_written();
    assert!(game.player_decision_view(0).deal_quotes.is_some());
}

#[test]
fn a_quote_follows_its_price() {
    let game = market();
    let view = game.player_decision_view(0);
    let mut deal = view
        .quick_deals(0)
        .into_iter()
        .find(|deal| deal.direction == "sell" && deal.item == "silk")
        .unwrap();
    deal.request.gold += 5.0;
    let worth = |game: &Game| game.trade_utilities(0, 1, &deal.offer, &deal.request);
    let (quoted, real) = (worth(&view), worth(&game));
    assert!((quoted.0 - real.0).abs() < 1e-9 && (quoted.1 - real.1).abs() < 1e-9);

    deal.request.gold = 499.0;
    assert!(
        view.clone().apply(0, &trade(&deal)).is_err(),
        "past what the buyer gains"
    );
}

#[test]
fn a_closed_deal_and_a_war_take_their_quotes_away() {
    let game = market();
    let mut view = game.player_decision_view(0);
    let deal = view
        .quick_deals(0)
        .into_iter()
        .find(|deal| deal.item == "wine")
        .unwrap();
    view.apply(0, &trade(&deal)).unwrap();
    assert!(view.quick_deals(0).is_empty(), "the only rival has traded");
    assert_eq!(view.resource_access_count(0, "wine"), 1);

    let mut view = game.player_decision_view(0);
    view.at_war.insert((0, 1));
    assert!(view.quick_deals(0).is_empty());
    assert!(view.apply(0, &trade(&deal)).is_err());
}
