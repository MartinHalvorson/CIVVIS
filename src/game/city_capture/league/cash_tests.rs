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
fn league_quotes_prefer_cash_and_can_cover_the_remainder_from_income() {
    let mut g = market();
    g.set_planning_role(PlanningRole::Seat);
    for payer in 0..2 {
        let price = g.viewer_quoted_payment(0, payer, 21.4).unwrap();
        assert_eq!((price.gold, price.gold_per_turn), (22.0, 0.0));
        let split = g.viewer_quoted_payment(0, payer, 461.0).unwrap();
        assert_eq!((split.gold, split.gold_per_turn), (460.0, 0.1));
        assert!(g.viewer_quoted_payment(0, payer, 711.0).is_none());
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
fn a_league_planner_can_pay_over_time_and_rechecks_stored_prices() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut g = market();
        g.base_ruleset = rules;
        g.set_planning_role(PlanningRole::Seat);
        for pid in 0..2 {
            g.players[pid].gold = 0.0;
        }
        let mut fog = g.player_decision_view(0);
        fog.set_planning_role(PlanningRole::Seat);
        let quote = fog
            .quick_deals(0)
            .into_iter()
            .find(|q| q.offer.gold_per_turn > 0.0)
            .expect("a legal purchase paid from income");
        let order = Action::Trade {
            player: quote.partner,
            offer: Box::new(quote.offer.clone()),
            request: Box::new(quote.request.clone()),
        };
        for mut board in [fog, g] {
            let rate = quote.offer.gold_per_turn;
            board.players[0].gold_per_turn = rate - 0.01;
            assert!(board.apply(0, &order).is_err(), "payer in deficit");
            board.players[0].gold_per_turn = rate;
            board.players[1].gold_per_turn = -rate - 0.01;
            assert!(
                board.apply(0, &order).is_err(),
                "recipient still in deficit"
            );
            board.players[1].gold_per_turn = -rate;
            board.apply(0, &order).unwrap();
            assert_eq!(board.available_deal_gpt(0), 0.0);
            assert_eq!(board.available_deal_gpt(1), 0.0);
        }
    }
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
        for term in ["city", "spy", "relic"] {
            let (mut offer, mut request) = (q.offer.clone(), q.request.clone());
            let side = if give { &mut offer } else { &mut request };
            match term {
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
        let mut practice = board.clone();
        practice.base_ruleset = BaseRuleset::CplPractice;
        board.set_planning_role(PlanningRole::Seat);
        for game in [&mut board, &mut practice] {
            assert!(quote(game).is_none());
            assert_eq!(
                game.apply(0, &trade).unwrap_err(),
                "trade outside league team terms"
            );
            assert_eq!(game.spies[&spy].captured_by, Some(1));
        }
    }
}

#[test]
fn a_peace_offer_cannot_exchange_a_prisoner_in_either_direction() {
    let mut g = market();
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
    let restricted = |board: &Game| {
        let mut seat = board.clone();
        seat.set_planning_role(PlanningRole::Seat);
        let mut practice = board.clone();
        practice.base_ruleset = BaseRuleset::CplPractice;
        [seat, practice]
    };
    for mut board in restricted(&g) {
        assert_eq!(
            board.apply(0, &peace).unwrap_err(),
            "trade outside league team terms"
        );
        assert!(board.pending_deals.is_empty());
    }

    // An ordinary proposal may already be waiting when the recipient plans.
    g.apply(0, &peace).unwrap();
    g.current = 1;
    let deal = g.pending_deals.last().unwrap().id;
    let accept = Action::AcceptDeal { deal };
    g.clone().apply(1, &accept).unwrap();
    for mut board in restricted(&g) {
        assert_eq!(
            board.apply(1, &accept).unwrap_err(),
            "trade outside league team terms"
        );
        assert!(board.is_at_war(0, 1));
        assert_eq!(board.spies[&spy].captured_by, Some(1));
        board.apply(1, &Action::RejectDeal { deal }).unwrap();
        assert!(board.pending_deals.is_empty());
    }
}

#[test]
fn practice_bars_city_gifts_and_unlocks_relics_on_turn_twenty() {
    let mut g = market();
    g.turn_structure = TurnStructure::Sequential;
    g.turn = 19;
    let pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.cities.values().all(|c| g.wdist(*p, c.pos) >= 4))
        .unwrap();
    let city = g.found_city_for(0, pos, None);
    let gift = |offer| Action::Trade {
        player: 1,
        offer: Box::new(offer),
        request: Box::default(),
    };
    let city_gift = gift(DealItems {
        cities: vec![city],
        ..Default::default()
    });
    let mut item = DealItems::default();
    item.great_works.insert("relic".into(), 1);
    g.players[0].counters.insert("great_work:relic".into(), 1);
    let relic = gift(item);
    for gift in [&city_gift, &relic] {
        g.clone().apply(0, gift).unwrap();
    }
    g.base_ruleset = BaseRuleset::CplPractice;
    for gift in [&city_gift, &relic] {
        assert_eq!(
            g.apply(0, gift).unwrap_err(),
            "trade outside league team terms"
        );
    }
    assert_eq!(g.cities[&city].owner, 0);
    assert_eq!(g.great_work_inventory(0, "relic"), 1);
    assert!(g.available_deal_gpt(0) > 0.0);
    g.turn = 20;
    g.apply(0, &relic).unwrap();
    assert_eq!(g.great_work_inventory(1, "relic"), 1);
}

#[test]
fn simultaneous_commit_rechecks_a_prisoner_trade_even_if_the_plan_submits_it() {
    struct Pending(Option<Action>);
    impl crate::ai::Ai for Pending {
        fn take_turn(&mut self, g: &mut Game, pid: usize) {
            // Exercise commitment independently of the planner's own validation.
            if let Some(order) = self.0.take() {
                g.log.push(pid, order);
            }
        }
    }
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut g = Game::new_with(GameOptions {
            base_ruleset: rules,
            teams: vec![Some(0), Some(1)],
            turn_structure: TurnStructure::Simultaneous,
            barbarians: false,
            ..GameOptions::new(2, 36, 24, 591_106, 250, 0)
        });
        g.record_contact(0, 1);
        for p in 0..2 {
            let settler = g
                .player_unit_ids(p)
                .into_iter()
                .find(|unit| g.units[unit].kind == "settler")
                .unwrap();
            g.found_city_for(p, g.units[&settler].pos, None);
            g.remove_unit(settler);
            g.players[p].gold = 500.0;
        }
        g.turn = 60;
        let spy = prisoner(&mut g);
        let request = DealItems {
            captured_spies: vec![spy],
            ..Default::default()
        };
        let worth = g.receive_items_value(0, 1, &request);
        let cost = g.give_items_cost(1, 0, &request);
        let order = Action::Trade {
            player: 1,
            offer: Box::new(DealItems {
                gold: ((worth + cost) / 2.0).round(),
                ..Default::default()
            }),
            request: Box::new(request),
        };
        let mut board: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        let mut plans = [Pending(Some(order)), Pending(None)];
        let mut census = crate::simultaneous::SimultaneousCensus::default();
        assert!(crate::simultaneous::step_cycle(
            &mut board,
            &mut plans,
            1,
            &mut census
        ));
        assert_eq!(census.planned, 1);
        let forbidden = rules == BaseRuleset::CplPractice;
        assert_eq!(census.dropped, u64::from(forbidden));
        assert_eq!(board.spies[&spy].captured_by, forbidden.then_some(1));
    }
}

#[test]
fn a_league_seat_skips_prewar_sales_and_can_negotiate_recurring_reparations() {
    let mut g = market();
    assert!(!g.war_eve_deals(0, 1).is_empty());
    g.players[0].gold_per_turn = 5.0;
    g.players[1].gold_per_turn = 5.0;
    let mut seat = g.clone();
    seat.set_planning_role(PlanningRole::Seat);
    assert!(seat.war_eve_deals(0, 1).is_empty());
    for p in 0..2 {
        assert_eq!(seat.available_deal_gpt(p), 5.0);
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
    assert!(seat.apply(0, &offer(5.1, 0.0)).is_err());
    assert!(seat.apply(0, &offer(0.0, 5.1)).is_err());
    seat.clone().apply(0, &offer(5.0, 0.0)).unwrap();
    seat.clone().apply(0, &offer(0.0, 5.0)).unwrap();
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
