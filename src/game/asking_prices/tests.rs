use super::*;
use crate::game::trade_deal_tests::trade_game;

/// Player 0, a person, across from player 1.
fn person_game() -> Game {
    let mut game = trade_game();
    game.human_seats.insert(0);
    game
}

fn asked(game: &Game, item: &str) -> AskingPrice {
    let rows = game.asking_prices(0, |_, _| true);
    let found = rows.iter().find(|row| row.item == item);
    found
        .unwrap_or_else(|| panic!("no {item} among {rows:?}"))
        .clone()
}

fn buy(row: &AskingPrice, offer: DealItems) -> Action {
    Action::Trade {
        player: row.partner,
        offer: Box::new(offer),
        request: Box::new(row.request.clone()),
    }
}

fn gold(amount: f64) -> DealItems {
    DealItems {
        gold: amount,
        ..DealItems::default()
    }
}

/// Leave one copy of `resource` on the land of `pid`, or put one there.
fn one_copy(game: &mut Game, pid: usize, resource: &str) {
    let lands: Vec<Pos> = (game.player_city_ids(pid).into_iter())
        .flat_map(|city| game.cities[&city].owned_tiles.clone())
        .filter(|at| game.city_at(*at).is_none())
        .collect();
    for at in &lands {
        let tile = game.map.tiles.get_mut(at).unwrap();
        if tile.resource == Some(Name::new(resource)) {
            tile.resource = None;
            tile.improvement = None;
        }
    }
    let free = |at: &&Pos| game.map.tiles[*at].resource.is_none();
    let at = *lands.iter().find(free).unwrap();
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.resource = Some(Name::new(resource));
    tile.improvement = Some(crate::name!("plantation"));
    game.board_written();
}

/// A second city for player 1, as far from the first as the map lets it be.
fn second_city(game: &mut Game) -> u32 {
    let home = game.cities[&game.player_city_ids(1)[0]].pos;
    let site = (game.map.tiles.iter())
        .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .filter(|(_, tile)| tile.owner_city.is_none())
        .map(|(at, _)| *at)
        .find(|at| (4..9).contains(&game.wdist(*at, home)))
        .unwrap();
    game.found_city_for(1, site, None);
    game.board_written();
    *game.player_city_ids(1).last().unwrap()
}

#[test]
fn the_last_copy_and_one_the_buyer_has_are_for_sale() {
    let mut game = person_game();
    one_copy(&mut game, 1, "wine");
    one_copy(&mut game, 0, "wine");
    assert_eq!(game.resource_access_count(1, "wine"), 1);
    assert!(game.resource_access_count(0, "wine") > 0);
    let quoted = |deal: &QuickDeal| deal.direction == "buy" && deal.item == "wine";
    assert!(!game.quick_deals(0).iter().any(quoted));

    let row = asked(&game, "wine");
    assert_eq!(row.asking, Asking::Open);
    let price = row.price.unwrap();
    assert!(price > row.worth, "dearer than it is worth to the buyer");
    let less = buy(&row, gold(price - 1.0));
    assert!(game.clone().apply(0, &less).is_err(), "the least they take");
    game.apply(0, &buy(&row, row.offer.clone())).unwrap();
    assert_eq!(game.players[0].gold, 500.0 - price);
    assert_eq!(game.resource_access_count(1, "wine"), 0);
}

#[test]
fn a_computer_player_still_overpays_for_nothing() {
    let mut game = person_game();
    one_copy(&mut game, 1, "wine");
    one_copy(&mut game, 0, "wine");
    let row = asked(&game, "wine");
    game.human_seats.clear();
    assert!(game.apply(0, &buy(&row, row.offer.clone())).is_err());
}

#[test]
fn a_price_out_of_reach_is_still_a_price() {
    let mut game = person_game();
    let city = second_city(&mut game);
    game.players[0].gold = 90.0;
    game.players[0].gold_per_turn = 0.0;
    let row = asked(&game, &city.to_string());
    assert_eq!(row.asking, Asking::Short);
    let price = row.price.unwrap();
    assert_eq!(row.short, price - 90.0);
    assert!(game
        .clone()
        .apply(0, &buy(&row, row.offer.clone()))
        .is_err());

    // Income pays what the treasury cannot.
    game.players[0].gold_per_turn = 500.0;
    let row = asked(&game, &city.to_string());
    assert_eq!((row.asking, row.offer.gold), (Asking::Open, 90.0));
    let mut tenth_less = row.offer.clone();
    tenth_less.gold_per_turn -= 0.1;
    assert!(game.clone().apply(0, &buy(&row, tenth_less)).is_err());
    game.apply(0, &buy(&row, row.offer.clone())).unwrap();
    assert_eq!(game.cities[&city].owner, 0);
}

#[test]
fn what_has_no_price_is_sold_for_no_sum() {
    let mut game = person_game();
    let capital = game.player_city_ids(1)[0];
    let alone = asked(&game, &capital.to_string());
    assert_eq!((alone.asking, alone.price), (Asking::Never, None));
    let city = second_city(&mut game);
    game.players[0].gold = 1e9;
    let row = asked(&game, &capital.to_string());
    assert_eq!(row.why, Some("A capital changes hands in no trade"));
    assert!(game.apply(0, &buy(&row, gold(1e8))).is_err());

    // Damage only puts a sale off, and the price stands meanwhile.
    game.cities.get_mut(&city).unwrap().hp = 120;
    game.board_written();
    let row = asked(&game, &city.to_string());
    assert_eq!(row.asking, Asking::Waits);
    assert!(row.price.is_some());
    assert!(game.apply(0, &buy(&row, row.offer.clone())).is_err());
}

#[test]
fn a_price_tells_of_no_hidden_city_and_of_nobody_at_war() {
    let mut game = person_game();
    let cities = |rows: Vec<AskingPrice>| rows.iter().filter(|row| row.category == "city").count();
    assert_eq!(cities(game.asking_prices(0, |_, _| false)), 0);
    assert_eq!(cities(game.asking_prices(0, |_, _| true)), 1);
    game.at_war.insert((0, 1));
    assert!(game.asking_prices(0, |_, _| true).is_empty());
}

/// In worlds the computer players have built up: whatever is open closes at its
/// price and at no less, whatever is not open does not close, and nothing the
/// rivals hold is missing.
#[test]
fn every_good_in_a_played_world_has_its_least_price_or_a_reason() {
    let mut kinds = BTreeSet::new();
    for seed in [31, 32] {
        let mut game = Game::new_full(4, 40, 24, seed, 200, 2, false);
        let mut seats: Vec<_> = (0..game.players.len())
            .map(|_| crate::ai::BasicAi::new())
            .collect();
        crate::ai::run_game_until(&mut game, &mut seats, Some(90), |_| {});
        game.human_seats.insert(0);
        game.current = 0;
        for other in 1..4 {
            game.record_contact(0, other);
        }
        game.at_war.clear();
        game.players[0].gold = 1e7;
        // Ninety turns with these players bring nobody any Favor.
        game.players[1].diplomatic_favor = 30.0;
        game.players[2].diplomatic_favor = 4.0;
        game.board_written();
        let rows = game.asking_prices(0, |_, _| true);
        for row in &rows {
            kinds.insert(row.category);
            let mut world = game.clone();
            match row.asking {
                Asking::Open => {
                    let price = row.price.unwrap();
                    let less = buy(row, gold(price - 1.0));
                    assert!(world.apply(0, &less).is_err(), "sold for less: {row:?}");
                    let paid = world.apply(0, &buy(row, row.offer.clone()));
                    assert!(paid.is_ok(), "{paid:?} for {row:?}");
                }
                Asking::Waits | Asking::Never => {
                    assert!(row.why.is_some(), "no reason: {row:?}");
                    let offer = gold(1e6);
                    assert!(world.apply(0, &buy(row, offer)).is_err(), "sold: {row:?}");
                }
                Asking::Short => panic!("ten million Gold is short: {row:?}"),
            }
        }
        // What the market of the computer players has is here too, and no dearer.
        for deal in game.quick_deals(0) {
            if deal.direction != "buy" {
                continue;
            }
            let same = |row: &&AskingPrice| row.partner == deal.partner && row.item == deal.item;
            let row = rows.iter().find(same).expect("a quoted good is listed");
            let quoted = deal.offer.gold + 25.0 * deal.offer.gold_per_turn;
            assert!(
                row.price.unwrap() <= quoted.ceil() + 1.0,
                "{row:?} {deal:?}"
            );
        }
        for partner in 1..4 {
            let listed = |category: &str| {
                let theirs =
                    |row: &&AskingPrice| row.partner == partner && row.category == category;
                rows.iter().filter(theirs).count()
            };
            assert_eq!(listed("city"), game.player_city_ids(partner).len());
            let luxuries = game.holdings(partner).luxuries();
            let known = luxuries.iter().filter(|kind| {
                game.resource_visible_to(0, **kind) && game.resource_visible_to(partner, **kind)
            });
            assert_eq!(listed("luxury"), known.count());
            let favor = game.players[partner].diplomatic_favor >= 1.0;
            assert_eq!(listed("favor"), usize::from(favor));
        }
    }
    for kind in ["luxury", "strategic", "favor", "city"] {
        assert!(kinds.contains(kind), "no {kind} in {kinds:?}");
    }
}
