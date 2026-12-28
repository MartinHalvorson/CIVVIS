//! League team contracts and the ordinary human market on the same board.

use super::*;

fn market() -> Game {
    let mut game = crate::game::trade_deal_tests::trade_game();
    game.base_ruleset = BaseRuleset::Bbg;
    game.turn_structure = TurnStructure::Simultaneous;
    game.players[0].team = Some(0);
    game.players[1].team = Some(1);
    game.current = 0;
    game.turn = 18;
    game
}

#[test]
fn cash_quotes_on_both_sides_or_no_sale() {
    let mut g = market();
    g.set_planning_role(PlanningRole::Seat);
    for payer in 0..2 {
        let price = g.viewer_quoted_payment(0, payer, 21.4).unwrap();
        assert_eq!((price.gold, price.gold_per_turn), (22.0, 0.0));
        assert!(g.viewer_quoted_payment(0, payer, 461.0).is_none());
    }
    let deals = g.quick_deals(0);
    assert!(!deals.is_empty());
    assert!(deals
        .iter()
        .all(|q| q.offer.gold_per_turn == 0.0 && q.request.gold_per_turn == 0.0));
    let deal = &deals[0];
    let trade = Action::Trade {
        player: deal.partner,
        offer: Box::new(deal.offer.clone()),
        request: Box::new(deal.request.clone()),
    };
    let mut fog = g.player_decision_view(0);
    fog.set_planning_role(PlanningRole::Seat);
    assert!(fog.has_deal_quotes(0));
    fog.apply(0, &trade).unwrap();
    g.apply(0, &trade).unwrap();
}

#[test]
fn repricing_a_stored_quote_cannot_add_prohibited_terms() {
    let mut g = market();
    g.set_planning_role(PlanningRole::Seat);
    let mut fog = g.player_decision_view(0);
    fog.set_planning_role(PlanningRole::Seat);
    let deals = fog.quick_deals(0);
    let q = &deals[0];
    for give in [true, false] {
        for term in ["gpt", "city", "spy", "relic"] {
            let (mut offer, mut request) = (q.offer.clone(), q.request.clone());
            let side = if give { &mut offer } else { &mut request };
            match term {
                "gpt" => side.gold_per_turn = 0.1,
                "city" => side.cities.push(92),
                "spy" => side.captured_spies.push(99),
                _ => {
                    side.great_works.insert("relic".into(), 1);
                }
            }
            assert_eq!(
                fog.validate_trade(0, 1, &offer, &request).unwrap_err(),
                "trade outside league team terms"
            );
        }
    }
    let mut offer = q.offer.clone();
    offer.great_works.insert("relic".into(), 1);
    fog.turn = 20;
    assert_ne!(
        fog.validate_trade(0, 1, &offer, &q.request)
            .err()
            .as_deref(),
        Some("trade outside league team terms")
    );
}

fn prisoner(game: &mut Game) -> u32 {
    let prison = game.player_city_ids(1)[0];
    let spy = crate::game::espionage_runtime_tests::spy_with(game, 0, prison, "technologist");
    let agent = game.spies.get_mut(&spy).unwrap();
    agent.captured_by = Some(1);
    agent.ready_turn = u32::MAX;
    spy
}

#[test]
fn a_captured_spy_is_off_the_table_in_both_fresh_and_stored_quotes() {
    let mut g = market();
    g.turn = 60;
    let spy = prisoner(&mut g);
    let quote = |game: &Game| {
        game.quick_deals(0)
            .into_iter()
            .find(|deal| deal.request.captured_spies == [spy])
    };
    let deal = quote(&g).expect("ordinary players can recover this spy");
    let mut offer = deal.offer;
    offer.gold += (offer.gold_per_turn * 25.0).ceil();
    offer.gold_per_turn = 0.0;
    let trade = Action::Trade {
        player: 1,
        offer: Box::new(offer),
        request: Box::new(deal.request),
    };
    // Build this view while the original quote is still available.
    let fog = g.player_decision_view(0);
    assert!(fog.has_deal_quotes(0) && quote(&fog).is_some());
    for mut board in [g, fog] {
        board.clone().apply(0, &trade).unwrap();
        board.set_planning_role(PlanningRole::Seat);
        assert!(quote(&board).is_none());
        assert_eq!(
            board.apply(0, &trade).unwrap_err(),
            "trade outside league team terms"
        );
    }
}

#[test]
fn a_peace_offer_cannot_exchange_a_prisoner_in_either_direction() {
    let mut g = market();
    g.base_ruleset = BaseRuleset::CplPractice;
    g.at_war.insert(pair(0, 1));
    g.turn = 30;
    let spy = prisoner(&mut g);
    let peace = Action::PeaceTerms {
        player: 1,
        offer: Box::default(),
        request: Box::new(DealItems {
            captured_spies: vec![spy],
            ..Default::default()
        }),
    };
    let mut seat = g.clone();
    seat.set_planning_role(PlanningRole::Seat);
    assert_eq!(
        seat.apply(0, &peace).unwrap_err(),
        "trade outside league team terms"
    );
    assert!(seat.pending_deals.is_empty());

    // An ordinary proposal may already be waiting when the recipient plans.
    g.apply(0, &peace).unwrap();
    g.current = 1;
    let deal = g.pending_deals.last().unwrap().id;
    let accept = Action::AcceptDeal { deal };
    g.clone().apply(1, &accept).unwrap();
    g.set_planning_role(PlanningRole::Seat);
    assert_eq!(
        g.apply(1, &accept).unwrap_err(),
        "trade outside league team terms"
    );
    assert!(g.is_at_war(0, 1));
    assert_eq!(g.spies[&spy].captured_by, Some(1));
    g.apply(1, &Action::RejectDeal { deal }).unwrap();
    assert!(g.pending_deals.is_empty());
}

#[test]
fn a_league_seat_skips_prewar_sales_and_quotes_cash_reparations() {
    let mut g = market();
    assert!(!g.war_eve_deals(0, 1).is_empty());
    g.players[0].gold_per_turn = 5.0;
    g.players[1].gold_per_turn = 5.0;
    let mut seat = g.clone();
    seat.set_planning_role(PlanningRole::Seat);
    assert!(seat.war_eve_deals(0, 1).is_empty());
    for p in 0..2 {
        assert_eq!(seat.available_deal_gpt(p), 0.0);
        assert!(g.available_deal_gpt(p) > 0.0);
    }
    for board in [&mut g, &mut seat] {
        board.at_war.insert(pair(0, 1));
        board.turn = 30;
    }
    let offer = |give_gpt, request_gpt| Action::ProposeDeal {
        player: 1,
        give_gold: 5.0,
        give_gpt,
        request_gold: 0.0,
        request_gpt,
        open_borders: false,
        friendship: false,
        peace: true,
        alliance: None,
    };
    assert!(seat.apply(0, &offer(1.0, 0.0)).is_err());
    assert!(seat.apply(0, &offer(0.0, 1.0)).is_err());
    seat.apply(0, &offer(0.0, 0.0)).unwrap();
    g.apply(0, &offer(1.0, 0.0)).unwrap();
}

#[test]
fn ordinary_formats_keep_their_market() {
    let mut g = market();
    g.players[0].gold_per_turn = 5.0;
    for mode in ["human", "sequential", "ordinary", "no team"] {
        let mut game = g.clone();
        if mode != "human" {
            game.set_planning_role(PlanningRole::Seat);
        }
        match mode {
            "sequential" => game.turn_structure = TurnStructure::Sequential,
            "ordinary" => game.base_ruleset = BaseRuleset::Civ6,
            "no team" => game.players[0].team = None,
            _ => {}
        }
        assert!(game.available_deal_gpt(0) > 0.0, "{mode}");
        assert!(!game.war_eve_deals(0, 1).is_empty(), "{mode}");
    }
}
