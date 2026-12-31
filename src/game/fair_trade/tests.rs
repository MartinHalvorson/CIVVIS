use super::*;
use crate::game::trade_deal_tests::trade_game;

fn gold(gold: f64) -> DealItems {
    DealItems {
        gold,
        ..DealItems::default()
    }
}

fn goods(resource: &str, amount: i32) -> DealItems {
    let mut goods = DealItems::default();
    goods.resources.insert(resource.to_string(), amount);
    goods
}

/// Seat 0's city with `pop` citizens to please.
fn with_citizens(pop: i32) -> Game {
    let mut game = trade_game();
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = pop;
    game.board_written();
    game
}

fn four_players() -> Game {
    let mut game = Game::new_full(4, 40, 26, 7711, 120, 0, false);
    for one in 0..4 {
        for other in 0..one {
            game.record_contact(other, one);
        }
        game.players[one].gold = 500.0;
        game.players[one].gold_per_turn = 10.0;
    }
    game.board_written();
    game
}

/// Seat 0's city with two citizens and six kinds of luxuries.
fn with_six_luxuries() -> Game {
    let mut game = with_citizens(2);
    let city = game.player_city_ids(0)[0];
    let plots: Vec<_> = (game.cities[&city].owned_tiles.iter().copied())
        .filter(|at| game.city_at(*at).is_none())
        .collect();
    let kinds = ["silk", "dyes", "spices", "tea", "tobacco", "cotton"];
    assert!(plots.len() >= kinds.len());
    for (at, kind) in plots.into_iter().zip(kinds) {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.resource = Some(Name::new(kind));
        tile.improvement = Some(crate::name!("plantation"));
    }
    game.board_written();
    game
}

#[test]
fn a_luxury_is_worth_what_its_amenities_do() {
    let worth = |game: &Game| game.resource_receive_value(0, "wine", 1);
    let mood = |game: &Game| {
        let city = game.player_city_ids(0)[0];
        game.city_amenity_surplus(&game.cities[&city])
    };
    let short = with_citizens(12);
    let fine = with_six_luxuries();
    assert!(mood(&short) < 0 && mood(&fine) > 6, "{}", mood(&fine));
    assert_eq!(worth(&fine), SPARE_LUXURY, "nobody would be happier for it");
    assert!(worth(&short) > 5.0 * SPARE_LUXURY, "{}", worth(&short));
    // One Amenity does not end the worst unrest, and is a step out all the same.
    let lost = with_citizens(40);
    assert!(mood(&lost) < -10);
    assert!(worth(&lost) > 5.0 * SPARE_LUXURY, "{}", worth(&lost));
}

#[test]
fn the_last_copy_costs_its_amenities_and_a_spare_one_next_to_nothing() {
    let game = with_citizens(12);
    let spare = game.resource_give_cost(0, "silk", 1);
    let both = game.resource_give_cost(0, "silk", 2);
    assert_eq!(spare, SPARE_LUXURY);
    assert!(
        both > 5.0 * spare,
        "{both} for the last copy, {spare} for a spare one"
    );
    assert_eq!(game.resource_give_cost(0, "silk", 3), f64::INFINITY);
}

#[test]
fn iron_is_worth_a_lot_to_who_needs_it_and_little_to_who_does_not() {
    let mut game = trade_game();
    let iron = crate::name!("iron");
    let ten = |game: &Game| {
        (
            game.resource_receive_value(0, "iron", 10),
            game.strategic_loss(0, iron, 10.0),
        )
    };
    assert_eq!(ten(&game).0, IDLE * 10.0, "no unit to spend it on");

    for tech in ["bronze_working", "iron_working"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.board_written();
    let short = game.strategic_shortage(0, iron);
    assert!(short >= 10.0, "a Swordsman's worth: {short}");
    assert_eq!(ten(&game).0, NEEDED * 10.0);

    game.players[0].strategic_resources.insert(iron, 45.0);
    game.board_written();
    let (gain, loss) = ten(&game);
    assert_eq!(gain, IDLE * 5.0, "the stockpile takes five more");
    assert_eq!(loss, IDLE * 10.0, "and has ten to spare");

    let at_peace = game.strategic_shortage(0, iron);
    game.at_war.insert((0, 1));
    game.board_written();
    assert!(
        game.strategic_shortage(0, iron) > at_peace,
        "a war wants more of it"
    );
}

#[test]
fn a_unit_that_burns_oil_wants_the_oil_it_will_burn() {
    let mut game = trade_game();
    let techs = game.rules.techs.keys().copied().collect();
    game.players[0].techs = techs;
    game.board_written();
    let short = game.strategic_shortage(0, crate::name!("oil"));
    assert!(short >= 10.0, "more than the one it costs: {short}");
}

#[test]
fn the_price_leans_toward_who_can_do_without_the_trade() {
    let mut game = four_players();
    let silk = goods("silk", 1);
    // Seat 0 sells to seat 1. Of the other two, how many hold silk, and wine.
    let market = |silk: [i32; 4], wine: [i32; 4]| Market {
        viewer: 0,
        held: vec![(crate::name!("silk"), silk), (crate::name!("wine"), wine)]
            .into_iter()
            .map(|(kind, held)| (kind, held.to_vec()))
            .collect(),
    };
    let share = |game: &Game, market: &Market| game.sellers_share(market, 0, 1, &silk);
    let even = market([2, 0, 1, 1], [0, 1, 0, 0]);
    assert_eq!(share(&game, &even), 0.5);
    let wanted = market([2, 0, 0, 0], [0, 1, 0, 0]);
    assert!(share(&game, &wanted) > 0.5, "two more would buy the silk");
    let plenty = market([2, 0, 1, 1], [0, 0, 2, 2]);
    assert!(share(&game, &plenty) < 0.5, "two more would sell a luxury");

    game.players[0].gold = 5.0;
    game.players[0].gold_per_turn = -3.0;
    assert!(share(&game, &even) < 0.5, "the seller is out of Gold soon");
    for market in [&even, &wanted, &plenty] {
        assert!((0.35..=0.65).contains(&share(&game, market)));
    }
}

#[test]
fn a_buyer_short_of_amenities_pays_more_of_the_gain() {
    let wine = goods("wine", 1);
    let share = |game: &Game| {
        let market = game.market(0, [crate::name!("wine")].into_iter());
        game.sellers_share(&market, 1, 0, &wine)
    };
    assert_eq!(share(&with_citizens(2)), 0.5, "its city is content");
    assert_eq!(share(&with_citizens(14)), 0.6, "its city is not");
}

#[test]
fn a_buyer_short_of_gold_pays_what_it_has_if_that_is_enough() {
    let mut game = with_citizens(12);
    let paid = |game: &Game| {
        let quotes = game.quick_deals(0);
        let wine = quotes.iter().find(|deal| deal.item == "wine");
        wine.map(|deal| deal.offer.gold + TURNLY * deal.offer.gold_per_turn)
    };
    let usual = paid(&game).unwrap();
    let wine = goods("wine", 1);
    let cost = game.give_items_cost(1, 0, &wine);
    let gain = game.receive_items_value(0, 1, &wine) - cost;
    game.players[0].gold_per_turn = 0.0;
    game.players[0].gold = ((cost + 0.4 * gain) / 0.7).ceil();
    let less = paid(&game).unwrap();
    assert!(less < usual, "{less} instead of {usual}");
    assert!(less >= cost + LEAST_SHARE * gain - 1.0);
    game.players[0].gold = 5.0;
    assert_eq!(paid(&game), None, "the seller would rather keep it");
}

#[test]
fn a_computer_player_turns_down_a_trade_that_leaves_it_next_to_nothing() {
    let mut game = with_citizens(12);
    let wine = goods("wine", 1);
    let cost = game.give_items_cost(1, 0, &wine);
    let worth = game.receive_items_value(0, 1, &wine);
    let gain = worth - cost;
    assert!(gain > 40.0, "a trade with something to share: {gain}");
    let at = |game: &Game, share: f64| {
        let price = gold((cost + gain * share).round());
        game.validate_trade(0, 1, &price, &wine)
    };
    assert!(at(&game, 0.05).is_err(), "the seller is fobbed off");
    assert!(at(&game, 0.95).is_err(), "the buyer is fleeced");
    for share in [0.3, 0.5, 0.7] {
        at(&game, share).unwrap();
    }
    // A person knows what they want, and haggles as they like.
    game.human_seats.insert(0);
    at(&game, 0.05).unwrap();
    at(&game, 0.95).unwrap();
}

#[test]
fn every_quote_leaves_both_sides_a_fair_part() {
    let mut game = with_citizens(12);
    let other = game.player_city_ids(1)[0];
    game.cities.get_mut(&other).unwrap().pop = 12;
    game.board_written();
    let quotes = game.quick_deals(0);
    assert!(quotes.iter().any(|deal| deal.item == "wine"));
    assert!(quotes.iter().any(|deal| deal.item == "silk"));
    for deal in &quotes {
        let least = deal.my_value.min(deal.partner_value);
        let part = (least + ROUNDING) / (deal.my_value + deal.partner_value);
        assert!(part >= 0.35, "{}: {part}", deal.item);
    }
    // The controller that used to press for the last coin takes the same price.
    let mut hard = crate::ai::BasicAi::new();
    hard.deals_at_the_ceiling = true;
    assert_eq!(hard.deal_at_the_ceiling(&game, 0, &quotes[0]), None);
}

#[test]
fn favor_goes_dear_to_a_rival_about_to_win_by_it() {
    let mut game = trade_game();
    let ten = DealItems {
        diplomatic_favor: 10.0,
        ..DealItems::default()
    };
    let asks = |game: &Game| game.give_items_cost(1, 0, &ten);
    let usual = asks(&game);
    assert!((40.0..70.0).contains(&usual), "ten points for {usual} Gold");
    game.players[0].dvp = 15;
    assert!(asks(&game) > 5.0 * usual);
    assert!(
        game.receive_items_value(0, 1, &ten) < asks(&game),
        "more than it is worth even to the one about to win"
    );
    // The first points decide a vote; a full bank has little use for more.
    let mut poor = trade_game();
    poor.players[0].diplomatic_favor = 0.0;
    poor.players[1].diplomatic_favor = 300.0;
    assert!(poor.favor_unit_value(0) > 1.5 * poor.favor_unit_value(1));
}

#[test]
fn a_round_of_quotes_asks_what_a_player_is_short_of_once() {
    let mut game = four_players();
    let iron = crate::name!("iron");
    for (pid, stock) in [12.0, 0.0, 30.0, 45.0].into_iter().enumerate() {
        for known in ["mining", "bronze_working", "iron_working"] {
            game.players[pid].techs.insert(Name::new(known));
        }
        game.players[pid].strategic_resources.insert(iron, stock);
    }
    game.board_written();
    let needs = |game: &Game, pid: usize| {
        (
            game.strategic_shortage(pid, iron),
            game.strategic_stockpile_capacity(pid),
        )
    };
    let fresh: Vec<_> = (0..4).map(|pid| needs(&game, pid)).collect();
    assert!(fresh[1].0 > 0.0 && fresh[3].0 < 0.0, "{fresh:?}");
    assert!(!game.memo.shortage.is_open(), "no guard is open yet");
    {
        let _memo = game.query_memo();
        game.gather_quick_deals(0, false);
        for (pid, needed) in fresh.iter().enumerate() {
            let kept = game.memo.shortage.get(&(pid, iron));
            assert_eq!(kept, Some(needed.0), "player {pid}");
            assert_eq!(game.memo.stockpile_capacity.get(&pid), Some(needed.1));
            assert_eq!(needs(&game, pid), *needed);
        }
    }
    // The next round looks again.
    game.players[1].strategic_resources.insert(iron, 20.0);
    assert_eq!(needs(&game, 1).0, fresh[1].0 - 20.0);
}
