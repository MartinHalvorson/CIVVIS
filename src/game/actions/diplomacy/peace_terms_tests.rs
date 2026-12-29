use super::*;
use crate::game::district_mechanics::emergency_game_with_capitals;

#[cfg(any())]
fn signing_for_a_war_already_underway_closes_only_our_own_option() {
    let mut game = emergency_game_with_capitals(3, 88_108, 300);
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.record_contact(0, 1);
    game.record_contact(0, 2);
    game.record_contact(1, 2);
    game.turn = 55;
    game.current = 0;
    game.board_written();
    game.apply(0, &Action::DeclareWar { player: 2 }).unwrap();
    game.turn = game.peace_available_at(0, 2).unwrap();
    game.board_written();
    let peace = Action::offer_peace(2);
    let mut view = game.player_decision_view(0);
    // Exercise the commitment itself. Supply the declarer's contact in the
    // fixture, since a seat's observations omit contacts between rivals.
    view.record_contact(1, 2);
    for board in [&mut game, &mut view] {
        assert!(board.legal_actions(0).contains(&peace));
        board.agree_to_fight(0, 1, 2).unwrap();
        board.board_written();
        assert!(!board.legal_actions(0).contains(&peace));
        assert!(board.apply(0, &peace).is_err());
        let refreshed = board.player_decision_view(0);
        assert!(refreshed.view_blocks_peace(0, 2));
        assert!(!refreshed.view_blocks_peace(1, 2));
        assert!(refreshed.wars.is_empty());
    }
    assert!(view.wars.is_empty());
    assert_eq!(view.peace_available_at(0, 2), None);
    assert!(view.view_blocks_peace(0, 2));
    assert!(!view.view_blocks_peace(1, 2));
    assert_eq!(game.wars[&(0, 2)].started, 55);
    let until = game.turn + game.standard_duration(STANDARD_DEAL_TURNS);
    assert_eq!(game.peace_available_at(0, 2), Some(until));
    assert_eq!(game.peace_available_at(1, 2), Some(until));
}

/// Two civilizations whose war is old enough to settle, and a second city of player 1 that
/// player 0 has taken and keeps.
fn occupied() -> (Game, u32) {
    let mut game = emergency_game_with_capitals(2, 88_107, 300);
    let far = |position: &Pos| {
        let mut cities = game.cities.values();
        cities.all(|city| game.wdist(city.pos, *position) >= 4)
    };
    let site = game.map.tiles.keys().copied().find(far).unwrap();
    let city = game.found_city_for(1, site, Some("Given Back".to_string()));
    for player in game.players.iter_mut() {
        player.gold = 500.0;
        player.gold_per_turn = 10.0;
        player.diplomatic_favor = 100.0;
    }
    game.record_contact(0, 1);
    game.at_war.insert(pair(0, 1));
    game.capture_city(city, 0);
    game.do_keep_city(0, city).unwrap();
    game.turn += 10;
    game.board_written();
    (game, city)
}

fn terms(offer: DealItems, request: DealItems) -> Action {
    Action::PeaceTerms {
        player: 1,
        offer: Box::new(offer),
        request: Box::new(request),
    }
}

fn the_city(city: u32) -> DealItems {
    DealItems {
        cities: vec![city],
        ..DealItems::default()
    }
}

fn gold(gold: f64) -> DealItems {
    DealItems {
        gold,
        ..DealItems::default()
    }
}

/// Player 1 accepts the one offer on the table.
fn sign(game: &mut Game) -> Result<(), String> {
    let deal = game.pending_deals.last().unwrap().id;
    game.current = 1;
    let signed = game.apply(1, &Action::AcceptDeal { deal });
    game.current = 0;
    signed
}

#[cfg(any())]
fn a_peace_returns_a_city_and_takes_its_grievances_along() {
    let (mut game, city) = occupied();
    let charged = game.players[1].grievances[&0];
    assert!(charged > 0.0);
    let offer = terms(the_city(city), DealItems::default());
    assert!(game.legal_actions(0).contains(&offer));
    let words = game.words_of_the_goods(0, 1, &the_city(city));
    assert!(words[0].contains("returned Given Back to"), "{words:?}");
    game.cities.get_mut(&city).unwrap().hp = 60;
    game.apply(0, &offer).unwrap();
    assert!(game.is_at_war(0, 1), "they have not answered yet");
    sign(&mut game).unwrap();
    assert!(!game.is_at_war(0, 1));
    let back = &game.cities[&city];
    assert_eq!((back.owner, back.occupied_from), (1, None));
    assert!(game.players[1].grievances.get(&0).copied().unwrap_or(0.0) < charged);
}

#[cfg(any())]
fn the_loser_may_ask_for_the_city_and_pay_for_it() {
    let (mut game, city) = occupied();
    game.current = 1;
    let ask = Action::PeaceTerms {
        player: 0,
        offer: Box::default(),
        request: Box::new(the_city(city)),
    };
    assert!(game.legal_actions(1).contains(&ask));
    let pay = Action::PeaceTerms {
        player: 0,
        offer: Box::new(gold(200.0)),
        request: Box::new(the_city(city)),
    };
    game.apply(1, &pay).unwrap();
    let deal = game.pending_deals.last().unwrap().id;
    game.current = 0;
    game.apply(0, &Action::AcceptDeal { deal }).unwrap();
    assert_eq!(game.cities[&city].owner, 1);
    assert_eq!((game.players[0].gold, game.players[1].gold), (700.0, 300.0));
    assert!(!game.players[1].counters.contains_key("gifts_given"));
}

#[cfg(any())]
fn a_city_that_is_not_returned_is_ceded() {
    let (mut game, city) = occupied();
    let favor = DealItems {
        diplomatic_favor: 30.0,
        ..DealItems::default()
    };
    game.apply(0, &terms(DealItems::default(), favor)).unwrap();
    sign(&mut game).unwrap();
    let kept = &game.cities[&city];
    assert_eq!((kept.owner, kept.occupied_from), (0, None));
    assert_eq!(game.players[0].diplomatic_favor, 130.0);
    assert_eq!(game.players[1].diplomatic_favor, 70.0);
}

#[cfg(any())]
fn what_no_peace_holds() {
    let (mut game, city) = occupied();
    let nothing = DealItems::default;
    let borders = DealItems {
        open_borders: true,
        ..nothing()
    };
    let home = game.player_city_ids(0)[0];
    for (offer, request) in [
        (nothing(), nothing()),
        (borders, nothing()),
        (gold(501.0), nothing()),
        (the_city(home), nothing()),
        (nothing(), the_city(city)),
    ] {
        assert!(game.apply(0, &terms(offer, request)).is_err());
    }
    game.at_war.clear();
    assert!(game.apply(0, &terms(gold(5.0), nothing())).is_err());
}

#[cfg(any())]
fn an_occupied_capital_goes_back_and_a_ceded_one_stays() {
    let (mut game, city) = occupied();
    game.cities.get_mut(&city).unwrap().is_capital = true;
    game.board_written();
    let back = the_city(city);
    assert!(game.items_are_valid(0, &back));
    game.cities.get_mut(&city).unwrap().occupied_from = None;
    assert!(!game.items_are_valid(0, &back));
    game.players[1].is_minor = true;
    assert!(game.items_are_valid(0, &back), "a city-state's may be sold");
}

#[cfg(any())]
fn a_computer_player_weighs_what_comes_with_the_peace() {
    use crate::ai::BasicAi;
    let (game, city) = occupied();
    let answers = |action: &Action| {
        let mut game = game.clone();
        game.apply(0, action).unwrap();
        game.current = 1;
        BasicAi::new().diplomacy(&mut game, 1);
        !game.is_at_war(0, 1)
    };
    assert!(answers(&terms(the_city(city), DealItems::default())));
    let everything = DealItems {
        gold: 500.0,
        diplomatic_favor: 100.0,
        ..DealItems::default()
    };
    assert!(!answers(&terms(DealItems::default(), everything)));
}
