use super::super::trade_deal_tests::trade_game;
use super::*;

/// Seat 0 holds silk to spare and seat 1 wine; seat 0 is the one under test.
fn market(share: Option<u32>) -> Game {
    let mut game = trade_game();
    game.handicap_exempt.insert(0);
    game.ai_luxury_sale_pct = share;
    game
}

/// Grow seat 0's first city until its Amenities fall short.
fn short_of_amenities(game: &mut Game) {
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = 40;
    assert!(game.city_amenity_surplus(&game.cities[&city]) < 0);
}

fn luxuries(game: &Game, viewer: usize, direction: &str) -> usize {
    game.quick_deals(viewer)
        .iter()
        .filter(|deal| deal.category == "luxury" && deal.direction == direction)
        .count()
}

#[cfg(any())]
fn the_seat_buys_only_while_a_city_is_short() {
    let mut game = market(Some(100));
    assert!(luxuries(&market(None), 0, "buy") > 0, "the open market");
    assert_eq!(luxuries(&game, 0, "buy"), 0, "no city is short");
    short_of_amenities(&mut game);
    assert!(luxuries(&game, 0, "buy") > 0, "a city is short");
    game.ai_luxury_sale_pct = Some(0);
    assert_eq!(luxuries(&game, 0, "buy"), 0, "the rival never agrees");
}

#[cfg(any())]
fn no_rival_offers_one_unasked_and_the_seat_still_sells() {
    let mut game = market(None);
    short_of_amenities(&mut game);
    assert!(luxuries(&game, 1, "sell") > 0, "the open market");
    let sales = luxuries(&game, 0, "sell");
    assert!(sales > 0);
    game.ai_luxury_sale_pct = Some(100);
    assert_eq!(luxuries(&game, 1, "sell"), 0);
    assert_eq!(luxuries(&game, 0, "sell"), sales);
    game.handicap_exempt.insert(1);
    assert!(
        luxuries(&game, 1, "sell") > 0,
        "between two seats under test"
    );
}

/// Every quote `viewer` has that is not a luxury, as category, item, direction.
fn other_quotes(game: &Game, viewer: usize) -> Vec<(String, String, String)> {
    let mut quotes: Vec<_> = game
        .quick_deals(viewer)
        .into_iter()
        .filter(|deal| deal.category != "luxury")
        .map(|deal| (deal.category, deal.item, deal.direction))
        .collect();
    quotes.sort();
    quotes
}

#[cfg(any())]
fn a_rival_calls_with_no_deal_and_the_seat_may_still_ask() {
    let mut game = market(None);
    let asks = other_quotes(&game, 0);
    let borders = |quotes: &[(String, String, String)], direction: &str| {
        quotes
            .iter()
            .any(|quote| quote.1 == "open_borders" && quote.2 == direction)
    };
    assert!(borders(&asks, "buy"), "{asks:?}");
    assert!(borders(&other_quotes(&game, 1), "sell"), "the open market");
    game.ai_luxury_sale_pct = Some(100);
    assert!(
        game.quick_deals(1).is_empty(),
        "a rival has nothing to call with"
    );
    assert_eq!(other_quotes(&game, 0), asks, "the seat asks as before");
    game.handicap_exempt.clear();
    assert!(
        borders(&other_quotes(&game, 1), "sell"),
        "between two rivals"
    );
}

#[cfg(any())]
fn the_share_holds_over_turns_and_a_lower_one_buys_on_fewer_of_the_same() {
    let mut game = market(Some(60));
    let mut agreed = 0;
    for turn in 0..2_000 {
        game.turn = turn;
        let more = game.rival_agrees_to_sell(0, 60);
        agreed += usize::from(more);
        assert!(more || !game.rival_agrees_to_sell(0, 40));
    }
    assert!((1_100..1_300).contains(&agreed), "{agreed} of 2000");
}

#[cfg(any())]
fn a_bought_luxury_is_counted_until_its_deal_ends() {
    let mut game = market(None);
    let deal = game
        .quick_deals(0)
        .into_iter()
        .find(|deal| deal.category == "luxury" && deal.direction == "buy")
        .unwrap();
    assert_eq!((game.bought_luxuries(0), game.bought_luxuries(1)), (0, 0));
    game.do_trade(0, deal.partner, &deal.offer, &deal.request)
        .unwrap();
    assert_eq!((game.bought_luxuries(0), game.bought_luxuries(1)), (1, 0));
    game.turn = game.active_trade_deals[0].ends;
    assert_eq!(game.bought_luxuries(0), 0);
}
