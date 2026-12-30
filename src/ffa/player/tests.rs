//! Synthetic starting positions for the practice controllers. Every order
//! below is issued through the normal game interface on the acting turn.
use super::races::Finish;
use super::*;
use civvis::game::{ActionGate, DealItems, GameOptions};
use civvis::setup::{BaseRuleset, TurnStructure};
use std::collections::BTreeMap;

pub(super) fn situation() -> Game {
    with_minors(0)
}

fn with_minors(minors: usize) -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        seat_cheat_levels: (0..3).map(|pid| (pid, 0)).collect(),
        ..GameOptions::new(3, 42, 28, 33021, 250, minors)
    });
    g.duel_trades = Some(civvis::game::DuelTrades::CplFfa);
    for tile in g.map.tiles.values_mut() {
        *tile = civvis::world::Tile::new(tile.pos);
        tile.terrain = civvis::name!("grassland");
    }
    for (id, pos) in [
        (0, (2, 10)),
        (0, (2, 16)),
        (0, (7, 13)),
        (1, (14, 11)),
        (2, (32, 18)),
    ] {
        g.place_city(id, pos, None);
    }
    g.players[0].met.extend([1, 2]);
    g.players[1].met.insert(0);
    g.players[2].met.insert(0);
    g.turn = 42;
    g.current = 0;
    g
}

#[test]
fn review_remembers_each_new_builders_charges_and_work_after_a_policy_change() {
    use civvis::name;
    for name in [None, Some("serfdom"), Some("public_works")] {
        let mut start = situation();
        start.spawn_unit("builder", 0, (3, 10));
        start.players[0].gold = 2_000.;
        if let Some(key) = name {
            start.players[0]
                .policies
                .insert(civvis::name::Name::new(key));
        }
        let mut game = start.clone();
        let city = game.city_at((2, 10)).unwrap();
        game.apply(
            0,
            &Action::Buy {
                city,
                unit: name!("builder"),
                formation: 0,
                currency: "gold".to_owned(),
            },
        )
        .unwrap();
        if let Some(key) = name {
            game.apply(
                0,
                &Action::UnslotPolicy {
                    policy: civvis::name::Name::new(key),
                },
            )
            .unwrap();
        }
        let unit = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| *id >= start.next_id && game.units[id].kind == "builder")
            .unwrap();
        for pid in 0..game.players.len() {
            if !game.players[pid].alive {
                continue;
            }
            game.apply(pid, &Action::EndTurn).unwrap();
        }
        game.apply(0, &Action::Move { unit, to: (2, 11) }).unwrap();
        game.apply(
            0,
            &Action::Improve {
                unit,
                improvement: name!("farm"),
            },
        )
        .unwrap();
        let rows = super::super::review::builders(start.clone(), &game, 0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["before"].as_str(), name);
        assert_eq!(rows[0]["after"].as_str(), name);
        assert_eq!(
            rows[0]["charges"],
            start.rules.units["builder"].charges + if name.is_some() { 2 } else { 0 }
        );
        assert_eq!(rows[0]["action"], "buy");
        assert_eq!(
            rows[0]["jobs"],
            serde_json::json!([{"turn":game.turn,"job":"farm"}])
        );
        assert!(super::super::review::builders(start.clone(), &game, 1)
            .unwrap()
            .is_empty());
        game.players[0].gold += 1.;
        assert!(super::super::review::builders(start, &game, 0).is_err());
    }
}

#[test]
fn every_practice_profile_is_a_player_view_even_if_full_access_was_requested() {
    for &name in names() {
        let mut player = build(name, None, Inputs::Fixed(None)).unwrap();
        player.set_fog_honest(false);
        assert!(player.uses_player_observation(), "{name}");
    }
}

#[test]
fn protect_theaters_on_a_weak_culture_start_and_do_not_discard_progress() {
    let mut g = situation();
    let skip = [
        "feudalism",
        "drama_poetry",
        "games_recreation",
        "defensive_tactics",
    ];
    let open = g
        .rules
        .civics
        .iter()
        .filter_map(|(&name, c)| (c.era <= 1 && !skip.contains(&name.as_str())).then_some(name))
        .collect::<Vec<_>>();
    g.players[0].civics.extend(open);
    g.players[0].civic = None;
    let first = opening::civic(&g.player_decision_view(0), 0);
    assert_eq!(
        first.as_ref().map(|o| o.reason),
        Some("theater_before_builders")
    );
    g.apply(0, &first.unwrap().action).unwrap();
    assert_eq!(g.players[0].civic.as_deref(), Some("drama_poetry"));
    assert!(opening::civic(&g.player_decision_view(0), 0).is_none());
}

#[test]
fn imminent_winner_has_no_access_flank_can_trade_or_offer_peace() {
    let mut g = situation().player_decision_view(0);
    let clocks = BTreeMap::from([
        (0, Finish::default()),
        (
            1,
            Finish {
                tourism: true,
                closing: true,
                soon: true,
                ..Default::default()
            },
        ),
        (2, Finish::default()),
    ]);
    let (mut terms, _) = table::Borders::default().review(&g, 0, &clocks, false, usize::MAX);
    let borders = |player| Action::Trade {
        player,
        offer: Box::new(DealItems {
            open_borders: true,
            ..Default::default()
        }),
        request: Box::default(),
    };
    let pact = |player| Action::ProposeDeal {
        player,
        give_gold: 0.,
        give_gpt: 0.,
        request_gold: 0.,
        request_gpt: 0.,
        open_borders: false,
        friendship: true,
        peace: false,
        alliance: None,
    };
    for ask in [borders(1), pact(1), Action::DeclareWar { player: 2 }] {
        assert!(terms.refuses(&mut g, 0, &ask).is_some());
    }
    for ask in [borders(2), pact(2), Action::offer_peace(1)] {
        assert!(terms.refuses(&mut g, 0, &ask).is_none());
    }
    g.host_gate = Some(Box::new(super::super::refusals::Refusal::Pacts));
    terms.apply(&mut g);
    assert!(g.check_host_gate(0, &pact(2)).is_some());
    table::Terms::restore(&mut g);
    assert!(g.check_host_gate(0, &pact(2)).is_some());
    assert!(g.check_host_gate(0, &borders(1)).is_none());
}

#[test]
fn an_unmet_rivals_private_ledger_and_rng_never_change_our_turn() {
    let mut a = situation();
    a.players[0].met.remove(&2);
    a.players[2].met.remove(&0);
    let mut b = a.clone();
    b.seed = 601331;
    b.rng = civvis::rng::Rng::new(1960288);
    b.players[2].gold += 7024.;
    b.players[2].faith += 1024.;
    b.players[2].civic_progress += 88.;
    b.players[2].research_progress += 99.;
    let play = |g: &mut Game| {
        let mut ai = build("ffa", None, Inputs::Fixed(None)).unwrap();
        let start = g.log.len();
        ai.take_turn(g, 0);
        let log = g
            .log
            .since(start)
            .filter(|(seat, _)| *seat == 0)
            .map(|(_, a)| a.clone())
            .collect::<Vec<_>>();
        assert!(!log.is_empty());
        log
    };
    assert_eq!(play(&mut a), play(&mut b));
}

#[test]
fn attack_is_price_sensitive_when_a_city_is_in_sight() {
    let mut g = situation();
    g.turn = 86;
    for pos in [(13, 11), (14, 10), (13, 12), (12, 11)] {
        g.spawn_unit("infantry", 0, pos);
    }
    let cid = g.city_at((14, 11)).unwrap();
    g.cities.get_mut(&cid).unwrap().hp = 55;
    let mut view = g.player_decision_view(0);
    let clocks = (0..3)
        .map(|i| (i, Finish::default()))
        .collect::<BTreeMap<_, _>>();
    let mut borders = table::Borders::default();
    let (mut policy, _) = borders.review(&view, 0, &clocks, false, usize::MAX);
    assert!(policy
        .refuses(&mut view, 0, &Action::DeclareWar { player: 1 })
        .is_none());
    assert!(policy
        .refuses(&mut view, 0, &Action::DeclareWar { player: 2 })
        .is_some());
}

#[test]
fn treasury_does_not_go_to_a_distant_patronage_goal() {
    let mut g = situation();
    g.world_era_countdown_end = Some(44);
    g.players[0].age = "dark".into();
    g.players[0].era_score = 12;
    g.players[0].normal_age_threshold = 15;
    g.players[0].golden_age_threshold = 20;
    g.players[0].gold = 2500.;
    assert!(ages::window(&g, 0).is_empty());
}

#[test]
fn immediate_trade_has_the_same_rules_for_each_receiver() {
    for pid in 0..2 {
        let mut g = situation().player_decision_view(pid);
        let other = 1 - pid;
        let leaders = BTreeMap::from([
            (pid, Finish::default()),
            (
                other,
                Finish {
                    tourism: true,
                    closing: true,
                    ..Default::default()
                },
            ),
        ]);
        let (policy, _) = table::Borders::default().review(&g, pid, &leaders, false, usize::MAX);
        let request = Box::new(DealItems {
            open_borders: true,
            ..Default::default()
        });
        let their_trade = Action::Trade {
            player: pid,
            request: request.clone(),
            offer: Box::default(),
        };
        let ours = Action::Trade {
            player: other,
            request: Box::default(),
            offer: request,
        };
        assert!(g.check_host_gate(other, &their_trade).is_none());
        policy.apply(&mut g);
        assert!(g.check_host_gate(pid, &ours).is_some());
        table::Terms::restore(&mut g);
        assert!(g.host_gate.is_none());
        assert!(g.check_host_gate(other, &their_trade).is_none());
    }
}

#[test]
fn a_worker_can_reach_a_missing_luxury_two_tiles_away_in_one_order() {
    let mut g = situation();
    let id = g.city_at((2, 10)).unwrap();
    let home = (2, 10);
    let silk = (4, 10);
    let t = g.map.tiles.get_mut(&silk).unwrap();
    t.owner_city = Some(id);
    t.resource = Some(civvis::name!("silk"));
    g.players[0].techs.insert(civvis::name!("irrigation"));
    let uid = g.spawn_unit("builder", 0, home);
    assert_eq!(g.map.distance(home, silk), 2);
    let v = g.player_decision_view(0);
    let request = super::growth::connect(&v, 0, &[uid]).expect("a reachable first copy");
    g.apply(0, &request.action).unwrap();
    assert_eq!(g.units[&uid].pos, silk);
}

#[test]
fn met_enemies_in_fog_cannot_reveal_an_army_city_or_private_bargain() {
    let mut a = with_minors(1);
    let home = (2, 10);
    let target = a.city_at(home).unwrap();
    a.cities.get_mut(&target).unwrap().hp = 25;
    a.at_war.insert((0, 1));
    a.spawn_unit("crossbowman", 0, home);
    let here = (3, 10);
    let visible = a.spawn_unit("warrior", 1, here);
    a.units.get_mut(&visible).unwrap().hp = 25;
    let plot = (2, 11);
    a.spawn_unit("builder", 0, plot);
    a.map.tiles.get_mut(&plot).unwrap().owner_city = Some(target);
    let minor = a.players.iter().find(|p| p.is_city_state()).unwrap().id;
    a.players[0].met.remove(&minor);
    a.players[minor].met.remove(&0);
    assert!(a.has_met(0, 1) && a.unit_visible_to(visible, 0));
    assert!(!a.resource_visible_to(0, "oil"));
    let mut b = a.clone();
    for (game, city, army) in [(&mut a, (23, 10), (21, 10)), (&mut b, (25, 10), (27, 10))] {
        assert!(!game.player_can_see(0, city));
        assert!(!game.player_can_see(0, army));
        game.place_city(1, city, None);
        game.spawn_unit("infantry", 1, army);
    }
    b.seed = 85332;
    b.rng = civvis::rng::Rng::new(81238);
    b.map.tiles.get_mut(&plot).unwrap().resource = Some(civvis::name!("oil"));
    b.players[1].envoys.push((minor, 1));
    b.players[minor]
        .strategic_resources
        .insert(civvis::name!("iron"), 60.);
    let v = a.player_decision_view(0);
    let w = b.player_decision_view(0);
    assert!(v.units.contains_key(&visible) && w.units.contains_key(&visible));
    assert_eq!(v.player_city_ids(1), w.player_city_ids(1));
    assert!(v.city_at((23, 10)).is_none() && w.city_at((25, 10)).is_none());
    assert!(v.units_at((21, 10)).is_empty() && w.units_at((27, 10)).is_empty());
    assert_eq!(
        v.map.get(plot).unwrap().resource,
        w.map.get(plot).unwrap().resource
    );
    assert_eq!(v.envoys_at(1, minor), w.envoys_at(1, minor));
    assert_eq!(v.military_power(1), w.military_power(1));
    assert_eq!(v.score(1), w.score(1));
    assert_eq!(v.player_visibility(0), w.player_visibility(0));
    let plan = |mut g: Game, style| {
        let (notes, review) = super::super::review::channel();
        let mut ai = build(style, Some(notes.clone()), Inputs::Fixed(None)).unwrap();
        ai.set_fog_honest(true);
        let mark = g.log.len();
        ai.take_turn(&mut g, 0);
        let log = g
            .log
            .since(mark)
            .filter(|(p, _)| *p == 0)
            .map(|(_, a)| a.clone())
            .collect::<Vec<_>>();
        assert!(!log.is_empty());
        let receipts = log
            .iter()
            .enumerate()
            .map(|(index, a)| civvis::simultaneous::OrderReceipt {
                seat: 0,
                turn: v.turn,
                index,
                planned: a.clone(),
                bound: Some(a.clone()),
                outcome: civvis::simultaneous::OrderOutcome::Committed,
            })
            .collect::<Vec<_>>();
        (log, review.cycle(&receipts, 0, None).unwrap())
    };
    for &style in names() {
        assert_eq!(plan(a.clone(), style), plan(b.clone(), style), "{style}");
    }
}

#[test]
fn a_plot_has_to_change_the_worked_tiles_and_repay_its_price() {
    let mut g = situation();
    let city = g.city_at((2, 10)).unwrap();
    let valuable = (4, 10);
    let poor = (2, 12);
    g.players[0].gold = 500.;
    g.players[0].gold_per_turn = 12.;
    g.map.tiles.get_mut(&poor).unwrap().terrain = civvis::name!("desert");
    let tile = g.map.tiles.get_mut(&valuable).unwrap();
    tile.hills = true;
    tile.feature = Some(civvis::name!("forest"));
    tile.resource = Some(civvis::name!("deer"));
    let v = g.player_decision_view(0);
    let bid = |pos| {
        let cost = v.plot_purchase_cost(0, city, pos).unwrap();
        let order = Order::new(Action::BuyPlot { city, pos, cost }, "exercise");
        sites::assess(&v, 0, &v.cities[&city], &order, cost)
    };
    assert!(bid(valuable).is_some());
    assert!(bid(poor).is_none());
    let funds = g.players[0].gold;
    let land = sites::invest(&v, 0).unwrap();
    assert!(
        matches!(land.action,Action::BuyPlot{pos,..} if pos==valuable),
        "{:?}",
        land.action
    );
    assert!(g.map.get(valuable).unwrap().owner_city.is_none());
    assert_eq!(g.players[0].gold, funds);
    g.apply(0, &land.action).unwrap();
    assert!(g.city_citizen_plan(city).worked_tiles.contains(&valuable));
    assert!(g.players[0].gold < funds);
    g.players[0].gold = 80.;
    assert!(sites::invest(&g.player_decision_view(0), 0).is_none());
}

#[test]
fn repeated_approaches_wait_but_the_other_side_can_still_end_the_war() {
    let mut g = situation();
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let table = (0..3)
        .map(|j| (j, Finish::default()))
        .collect::<BTreeMap<_, _>>();
    let mut desk = table::Borders::default();
    let mut see = |turn: u32, desk: &mut table::Borders| {
        g.turn = turn;
        desk.review(&g.player_decision_view(0), 0, &table, false, usize::MAX)
    };
    let (mut terms, early) = see(42, &mut desk);
    assert!(early.iter().all(|m| m.reason != "offer_exit"));
    let mut dummy = situation();
    assert!(terms
        .refuses(&mut dummy, 0, &Action::offer_peace(1))
        .is_some());
    let (_, later) = see(53, &mut desk);
    let peace = later
        .iter()
        .find(|o| o.reason == "offer_exit")
        .expect("stalled, behind, no objective");
    desk.attempted(53, &peace.action);
    let (mut terms, repeat) = see(54, &mut desk);
    assert!(repeat.iter().all(|o| o.reason != "offer_exit"));
    assert!(terms.refuses(&mut dummy, 0, &peace.action).is_some());
    assert!(terms
        .refuses(&mut dummy, 0, &Action::AcceptDeal { deal: 38 })
        .is_none());
    assert!(see(58, &mut desk)
        .1
        .iter()
        .any(|o| o.reason == "offer_exit"));
}

#[test]
fn watch_the_expiring_pact_without_vacating_another_city() {
    let mut g = situation();
    let home = (2, 10);
    let unit = g.spawn_unit("swordsman", 0, (2, 11));
    g.spawn_unit("infantry", 0, (2, 16));
    g.spawn_unit("horseman", 1, (3, 10));
    g.spawn_unit("warrior", 1, (3, 11));
    g.players[0].friends_until.insert(1, 45);
    g.players[1].friends_until.insert(0, 45);
    let clocks = (0..3)
        .map(|j| (j, Finish::default()))
        .collect::<BTreeMap<_, _>>();
    let mut desk = table::Borders::default();
    assert!(desk
        .review(&g.player_decision_view(0), 0, &clocks, false, usize::MAX)
        .1
        .iter()
        .all(|o| o.reason != "pact_expiring"));
    g.turn = 43;
    let orders = desk
        .review(&g.player_decision_view(0), 0, &clocks, false, usize::MAX)
        .1;
    let cover = orders
        .iter()
        .find(|o| o.reason == "pact_expiring")
        .expect("army at the gates");
    assert!(matches!(cover.action,Action::MoveTo{unit:u,to} if u==unit && to==home));
    g.apply(0, &cover.action).unwrap();
    assert_eq!(g.units[&unit].pos, home);
    assert!(g.are_friends(0, 1));
    assert!(desk
        .review(&g.player_decision_view(0), 0, &clocks, false, usize::MAX)
        .1
        .iter()
        .all(|o| o.reason != "pact_expiring"));
}

#[test]
fn a_peace_that_expires_between_openings_covers_the_exposed_town_once() {
    let mut g = situation();
    g.players[0].civics.insert(civvis::name!("early_empire"));
    let home = (2, 10);
    let reserve = (2, 11);
    let unit = g.spawn_unit("swordsman", 0, reserve);
    let rider = g.spawn_unit("horseman", 1, (4, 10));
    let archer = g.spawn_unit("archer", 1, (4, 9));
    let id = g.city_at(home).unwrap();
    g.cities.get_mut(&id).unwrap().hp = 140;
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    g.turn = g.peace_available_at(0, 1).unwrap();
    let war = g.player_decision_view(0);
    g.apply(0, &Action::offer_peace(1)).unwrap();
    let deal = g.pending_deals.last().unwrap().id;
    g.current = 1;
    g.apply(1, &Action::AcceptDeal { deal }).unwrap();
    assert_eq!(g.peace_treaty_until(0, 1), Some(g.turn + 1));
    g.current = 0;
    g.turn += 1;
    let mut view = g.player_decision_view(0);
    assert!(!view.is_at_war(0, 1) && view.peace_treaty_until(0, 1).is_none());
    assert!(!view.has_open_borders(1, 0));
    assert!(!view.attack_reach(rider).contains(&home));
    let clocks = BTreeMap::from([(0, Finish::default()), (1, Finish::default())]);
    let after_war = || {
        let mut desk = table::Borders::default();
        desk.review(&war, 0, &clocks, false, 8);
        desk
    };
    let neutral = |d: &mut table::Borders, v: &Game| {
        d.review(v, 0, &clocks, false, 8)
            .1
            .iter()
            .all(|o| o.reason != "postwar_guard")
    };
    assert!(neutral(&mut table::Borders::default(), &view));
    let mut alone = g.clone();
    alone.units.get_mut(&archer).unwrap().hp = 20;
    assert!(neutral(&mut after_war(), &alone.player_decision_view(0)));
    let mut escort = g.clone();
    escort.spawn_unit("settler", 0, reserve);
    assert!(neutral(&mut after_war(), &escort.player_decision_view(0)));
    let (mut full, _) = after_war().review(&view, 0, &clocks, false, 0);
    let elsewhere = Action::Move { unit, to: (2, 12) };
    assert!(full.refuses(&mut view, 0, &elsewhere).is_none());

    let mut desk = after_war();
    let (terms, orders) = desk.review(&view, 0, &clocks, false, 8);
    assert!(!orders
        .iter()
        .any(|o| matches!(o.action, Action::DeclareWar { .. })));
    let guard = orders.iter().find(|o| o.reason == "postwar_guard").unwrap();
    assert_eq!(guard.action, Action::MoveTo { unit, to: home });
    terms.apply(&mut view);
    view.apply(0, &guard.action).unwrap();
    assert_eq!(view.units[&unit].pos, home);
    assert!(!view.is_at_war(0, 1));
    assert!(view.apply(0, &Action::Move { unit, to: reserve }).is_err());
    table::Terms::restore(&mut view);
    view.apply(0, &Action::Move { unit, to: reserve }).unwrap();
    g.turn += 1;
    assert!(neutral(&mut desk, &g.player_decision_view(0)));
}

fn district(g: &mut Game, id: u32, pos: civvis::Pos, key: &str) {
    let name = civvis::name::Name::new(key);
    let t = g.map.tiles.get_mut(&pos).unwrap();
    assert_eq!(t.owner_city, Some(id));
    t.district = Some(name);
    t.pillaged = false;
    g.cities.get_mut(&id).unwrap().districts.insert(name, pos);
}

#[test]
fn heroic_patronage_crosses_the_line_and_protects_a_defense_reserve() {
    let mut g = situation();
    let id = g.city_at((2, 10)).unwrap();
    district(&mut g, id, (2, 11), "campus");
    g.world_era = 1;
    g.world_era_countdown_end = Some(44);
    let cost = g.gp_cost(0, "scientist");
    g.players[0].age = "dark".into();
    g.players[0].era_score = 19;
    g.players[0].normal_age_threshold = 15;
    g.players[0].golden_age_threshold = 20;
    g.players[0].gold = 500.;
    g.players[0].faith = 0.;
    g.players[0].gpp.insert("scientist".into(), cost - 5.);
    let quote = g
        .great_person_patronage_price(0, "scientist", "gold")
        .unwrap();
    let mut tight = g.clone();
    tight.players[0].gold = quote + 70.;
    assert!(ages::window(&tight.player_decision_view(0), 0).is_empty());
    let order = ages::window(&g.player_decision_view(0), 0)
        .into_iter()
        .next()
        .expect("within reach of a Heroic Age");
    assert_eq!(order.reason, "reach_heroic");
    g.apply(0, &order.action).unwrap();
    assert!(g.players[0].era_score >= 20);
    assert_eq!(g.players[0].gold, 500. - quote);
    assert!(ages::window(&g.player_decision_view(0), 0)
        .into_iter()
        .next()
        .is_none());
}

#[test]
fn dedication_is_a_choice_on_the_real_menu_and_spent_once() {
    let mut g = situation();
    g.world_era = 1;
    g.players[0].age = "golden".into();
    g.players[0].dedication_choices = 1;
    g.players[0].faith = 320.;
    let order = ages::window(&g.player_decision_view(0), 0)
        .into_iter()
        .next()
        .unwrap();
    assert!(
        matches!(&order.action,Action::ChooseDedication{dedication} if dedication=="monumentality")
    );
    g.apply(0, &order.action).unwrap();
    assert_eq!(g.players[0].dedication_choices, 0);
    assert!(ages::window(&g.player_decision_view(0), 0)
        .into_iter()
        .next()
        .is_none());
}

#[test]
fn keep_science_only_at_the_fork_with_time_and_no_cultural_base() {
    let mut g = situation();
    let research = g.city_at((7, 13)).unwrap();
    district(&mut g, research, (7, 14), "campus");
    g.cities
        .get_mut(&research)
        .unwrap()
        .buildings
        .extend([civvis::name!("library"), civvis::name!("university")]);
    let mut table = BTreeMap::from([(0, Finish::default()), (1, Finish::default())]);
    let keep =
        |g: &Game, table: &_| races::stay_with_industry(&g.player_decision_view(0), 0, table);
    assert!(!keep(&g, &table));
    g.turn = 75;
    let us = g.player_decision_view(0).empire_reading(0);
    assert!(
        us.culture < 1.2 * us.science,
        "{} / {}",
        us.culture,
        us.science
    );
    assert!(keep(&g, &table));
    table.get_mut(&1).unwrap().soon = true;
    assert!(!keep(&g, &table));
    table.get_mut(&1).unwrap().soon = false;
    table.get_mut(&0).unwrap().closing = true;
    assert!(!keep(&g, &table));
    table.get_mut(&0).unwrap().closing = false;
    let mut threatened = g.clone();
    threatened.at_war.insert((0, 1));
    assert!(!keep(&threatened, &table));
    let mut late = g.clone();
    late.turn += 1;
    assert!(!keep(&late, &table));
    for (home, pos) in [((2, 10), (2, 11)), ((2, 16), (2, 17))] {
        let city = g.city_at(home).unwrap();
        district(&mut g, city, pos, "theater_square");
    }
    assert!(!keep(&g, &table));
}

#[test]
fn protect_domestic_tourists_in_a_race_but_keep_cash_for_an_attack() {
    let mut g = situation();
    let mut table = BTreeMap::from([(0, Finish::default()), (1, Finish::default())]);
    g.players[0].civ = "Greece".into();
    for id in g.player_city_ids(0) {
        g.cities.get_mut(&id).unwrap().buildings.clear();
    }
    g.players[0].gold = 600.;
    g.players[0].gold_per_turn = 10.;
    assert!(races::respond(&g.player_decision_view(0), 0, &table).is_none());
    table.get_mut(&1).unwrap().tourism = true;
    let view = g.player_decision_view(0);
    let reach = view.domestic_tourists(0) + (view.empire_reading(0).culture / 10.).ceil() as i64;
    table.get_mut(&1).unwrap().domestic_bar = reach + 1;
    assert!(races::respond(&view, 0, &table).is_none());
    table.get_mut(&1).unwrap().domestic_bar = reach;
    let buy = races::respond(&g.player_decision_view(0), 0, &table).expect("defensive monument");
    assert_eq!(buy.reason, "defend_tourism");
    let mut fighting = g.clone();
    fighting.at_war.insert((0, 1));
    assert!(races::respond(&fighting.player_decision_view(0), 0, &table).is_none());
    let old = g.empire_reading(0).culture;
    g.apply(0, &buy.action).unwrap();
    assert!(g.empire_reading(0).culture > old);
}

#[test]
fn space_plan_uses_a_real_port_and_will_not_duplicate_a_project() {
    let mut g = situation();
    let table = BTreeMap::from([(
        0,
        Finish {
            space: true,
            closing: true,
            ..Default::default()
        },
    )]);
    let city = g.city_at((2, 10)).unwrap();
    assert!(races::respond(&g.player_decision_view(0), 0, &table).is_none());
    district(&mut g, city, (3, 10), "spaceport");
    g.players[0].techs.insert(civvis::name!("rocketry"));
    let order =
        races::respond(&g.player_decision_view(0), 0, &table).expect("a free launch window");
    assert_eq!(order.reason, "finish_space");
    g.apply(0, &order.action).unwrap();
    assert!(
        matches!(g.cities[&city].queue.first(), Some(civvis::game::Item::Project{project}) if project=="launch_earth_satellite")
    );
    assert!(races::respond(&g.player_decision_view(0), 0, &table).is_none());
}

#[test]
fn an_idle_port_leaves_laser_power_and_materials_to_the_parallel_planner() {
    let mut g = situation();
    let city = g.city_at((2, 10)).unwrap();
    district(&mut g, city, (3, 10), "spaceport");
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    for key in g.rules.space_race() {
        g.players[0].science_projects.insert(key.to_string());
    }
    let view = g.player_decision_view(0);
    let table = races::Trends::default().read(&view, 0);
    assert!(table[&0].space);
    assert!(view.can_produce(
        0,
        city,
        &civvis::game::Item::Project {
            project: civvis::name!("terrestrial_laser_station")
        }
    ));
    assert!(races::respond(&view, 0, &table).is_none());
}

#[test]
fn the_training_raid_needs_a_known_target_and_an_open_border_for_war() {
    let mut g = situation();
    let review = |g: &Game, raid: bool| {
        let view = g.player_decision_view(0);
        let table = races::Trends::default().read(&view, 0);
        table::Borders::default()
            .review(&view, 0, &table, raid, 16)
            .1
            .into_iter()
            .find(|o| o.reason == "raid_drill")
            .map(|o| o.action)
    };
    g.turn = 36;
    assert!(review(&g, true).is_none());
    g.spawn_unit("warrior", 0, (12, 11));
    assert!(review(&g, true).is_none());
    g.spawn_unit("archer", 0, (11, 12));
    g.spawn_unit("warrior", 0, (12, 10));
    g.spawn_unit("archer", 0, (12, 12));
    for turn in [35, 36, 65, 66] {
        g.turn = turn;
        assert!(review(&g, false).is_none());
        assert_eq!(
            review(&g, true),
            (36..=65)
                .contains(&turn)
                .then_some(Action::DeclareWar { player: 1 })
        );
    }
    g.turn = 36;
    g.players[0].friends_until.insert(1, 54);
    g.players[1].friends_until.insert(0, 54);
    assert!(review(&g, true).is_none());
}

#[test]
fn an_adjacent_capture_requires_support_a_free_border_and_time_to_spare() {
    let mut g = situation();
    g.turn = 84;
    let site = (14, 11);
    let id = g.city_at(site).unwrap();
    g.cities.get_mut(&id).unwrap().hp = 9;
    let mut table = (0..3)
        .map(|i| (i, Finish::default()))
        .collect::<BTreeMap<_, _>>();
    let order = |g: &Game, clocks: &BTreeMap<usize, Finish>| {
        table::Borders::default()
            .review(&g.player_decision_view(0), 0, clocks, false, usize::MAX)
            .1
    };
    let strike = |g: &Game, clocks: &BTreeMap<usize, Finish>| {
        order(g, clocks)
            .iter()
            .any(|ask| ask.reason == "war_for_city")
    };
    g.spawn_unit("infantry", 0, (13, 11));
    assert!(!strike(&g, &table));
    g.spawn_unit("infantry", 0, (14, 10));
    let mut blocked = g.clone();
    blocked.players[0].friends_until.insert(1, 100);
    blocked.players[1].friends_until.insert(0, 100);
    assert!(!strike(&blocked, &table));
    table.get_mut(&2).unwrap().closing = true;
    assert!(!strike(&g, &table));
    table.get_mut(&2).unwrap().closing = false;
    let (mut terms, refused) =
        table::Borders::default().review(&g.player_decision_view(0), 0, &table, false, 1);
    assert!(!refused.iter().any(|a| a.reason == "war_for_city"));
    assert!(terms
        .refuses(&mut g, 0, &Action::DeclareWar { player: 1 })
        .is_some());
    for limit in [2, 3] {
        use civvis::ai::BasicAi;
        use civvis::simultaneous::{
            step_observed_cycle_with_receipts, OrderOutcome, SimultaneousCensus,
        };
        let mut host = g.clone();
        host.set_fog_memory(true);
        let mut seats = vec![build(
            "ffa",
            None,
            Inputs::Fixed(std::num::NonZeroUsize::new(limit)),
        )
        .unwrap()];
        seats.resize_with(host.players.len(), || Box::new(BasicAi::new()));
        let mut counts = SimultaneousCensus::default();
        let mut receipts = vec![];
        assert!(step_observed_cycle_with_receipts(
            &mut host,
            &mut seats,
            &mut counts,
            std::num::NonZeroUsize::new(limit),
            &mut receipts,
        ));
        let ours = receipts.iter().filter(|r| r.seat == 0).collect::<Vec<_>>();
        assert!(!counts.aborted);
        assert_eq!(counts.forced, 0, "{ours:?}");
        assert!(ours.len() <= limit);
        if limit == 2 {
            assert!(!host.is_at_war(0, 1));
            assert_eq!(host.cities[&id].owner, 1);
            assert!(!ours
                .iter()
                .any(|r| matches!(r.planned, Action::DeclareWar { .. })));
        } else {
            assert_eq!(ours.len(), 3, "{ours:?}");
            assert!(
                ours.iter().all(|r| r.outcome == OrderOutcome::Committed),
                "{ours:?}"
            );
            assert_eq!(ours[0].planned, Action::DeclareWar { player: 1 });
            assert!(matches!(ours[1].planned, Action::Attack { target, .. } if target == site));
            assert_eq!(ours[2].planned, Action::KeepCity { city: id });
            assert_eq!(host.cities[&id].owner, 0);
            assert_eq!(host.cities[&id].captured_from, None);
        }
    }
    let plan = order(&g, &table);
    assert_eq!(
        plan.iter().map(|o| o.reason).collect::<Vec<_>>(),
        vec!["war_for_city", "take_city"]
    );
    for o in plan {
        g.apply(0, &o.action).unwrap();
    }
    assert_eq!(g.cities[&id].owner, 0);
}

#[test]
fn an_observed_missionary_keeps_the_defensive_option_open_but_cannot_force_a_war() {
    let mut g = situation();
    g.players[1].religion = Some("buddhism".to_owned());
    let u = g.spawn_unit("missionary", 1, (3, 10));
    let clocks = (0..3)
        .map(|i| (i, Finish::default()))
        .collect::<BTreeMap<_, _>>();
    let barred = |g: &Game| {
        let mut view = g.player_decision_view(0);
        let (mut terms, orders) = table::Borders::default().review(&view, 0, &clocks, false, 16);
        assert!(!orders
            .iter()
            .any(|o| matches!(o.action, Action::DeclareWar { .. })));
        let pact = Action::ProposeDeal {
            player: 1,
            give_gold: 0.,
            give_gpt: 0.,
            request_gold: 0.,
            request_gpt: 0.,
            open_borders: false,
            friendship: true,
            peace: false,
            alliance: None,
        };
        (
            terms.refuses(&mut view, 0, &pact).is_some(),
            terms
                .refuses(&mut view, 0, &Action::DeclareWar { player: 1 })
                .is_some(),
        )
    };
    g.units.get_mut(&u).unwrap().religion = Some("buddhism".to_owned());
    g.units.get_mut(&u).unwrap().charges = 2;
    assert_eq!(barred(&g), (true, false));
    g.units.get_mut(&u).unwrap().charges = 0;
    assert_eq!(barred(&g), (false, true));
}

#[test]
fn pause_a_refused_swap_with_one_partner_without_denying_peace_or_other_trades() {
    let mut g = situation();
    let mut desk = table::Borders::default();
    let offer = Box::new(DealItems {
        resources: [("silk".to_owned(), 1)].into(),
        ..Default::default()
    });
    let request = Box::new(DealItems {
        resources: [("diamonds".to_owned(), 1)].into(),
        ..Default::default()
    });
    let trade = |player| Action::Trade {
        player,
        offer: offer.clone(),
        request: request.clone(),
    };
    let table = (0..3).map(|i| (i, Finish::default())).collect();
    desk.refused(42, &trade(1));
    g.turn = 48;
    let mut policy = desk
        .review(&g.player_decision_view(0), 0, &table, false, 16)
        .0;
    assert!(policy.refuses(&mut g, 0, &trade(1)).is_some());
    assert!(policy.refuses(&mut g, 0, &trade(2)).is_none());
    assert!(policy.refuses(&mut g, 0, &Action::offer_peace(1)).is_none());
    g.turn = 57;
    let mut policy = desk
        .review(&g.player_decision_view(0), 0, &table, false, 16)
        .0;
    assert!(policy.refuses(&mut g, 0, &trade(1)).is_none());
}

#[test]
fn a_recent_visible_home_loss_precedes_an_ordinary_frontier_attack() {
    let mut g = situation();
    g.at_war.insert((0, 1));
    let pos = (7, 13);
    let id = g.city_at(pos).unwrap();
    let clocks = (0..3).map(|n| (n, Finish::default())).collect();
    let mut desk = table::Borders::default();
    let target = |d: &mut table::Borders, g: &Game| {
        d.review(&g.player_decision_view(0), 0, &clocks, false, 8)
            .0
            .recover_city
    };
    assert_eq!(target(&mut desk, &g), None);
    g.current = 1;
    g.cities.get_mut(&id).unwrap().hp = 0;
    let unit = g.spawn_unit("warrior", 1, (8, 13));
    g.apply(1, &Action::Attack { unit, target: pos }).unwrap();
    g.apply(1, &Action::KeepCity { city: id }).unwrap();
    assert_eq!(g.cities[&id].owner, 1);
    g.current = 0;
    g.turn += 1;
    assert_eq!(target(&mut desk, &g), None);
    g.spawn_unit("knight", 0, (6, 13));
    g.spawn_unit("crossbowman", 0, (5, 13));
    assert_eq!(target(&mut table::Borders::default(), &g), None);
    assert_eq!(target(&mut desk, &g), Some(id));
    let mut peace = g.clone();
    peace.at_war.clear();
    assert_eq!(target(&mut desk, &peace), None);
    g.turn += 7;
    assert_eq!(target(&mut desk, &g), None);
}

#[test]
fn a_first_observation_can_be_late_in_an_existing_war() {
    let mut g = situation();
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    g.turn = g.peace_available_at(0, 1).unwrap();
    let v = g.player_decision_view(0);
    assert!(v.wars.is_empty());
    assert!(v
        .legal_actions_within(0, civvis::game::ActionFamilies::DIPLOMACY)
        .contains(&Action::offer_peace(1)));
    let clocks = BTreeMap::from([
        (0, Finish::default()),
        (1, Finish::default()),
        (
            2,
            Finish {
                closing: true,
                ..Default::default()
            },
        ),
    ]);
    let (_terms, orders) = table::Borders::default().review(&v, 0, &clocks, false, usize::MAX);
    assert!(orders.iter().any(|o| o.reason == "offer_exit"));
}

#[test]
fn a_won_heroic_age_spends_each_choice_on_a_distinct_available_dedication() {
    let mut g = situation();
    g.world_era = 2;
    g.players[0].age = "heroic".into();
    g.players[0].dedication_choices = 3;
    let choices = ages::window(&g.player_decision_view(0), 0);
    assert_eq!(choices.len(), 3);
    for order in choices {
        g.apply(0, &order.action).unwrap();
    }
    assert_eq!(g.players[0].dedication_choices, 0);
    assert_eq!(g.players[0].dedications.len(), 3);
    assert!(g.players[0].dedications.contains("monumentality"));
    assert!(ages::window(&g.player_decision_view(0), 0).is_empty());
}

#[test]
fn a_free_envoy_is_enough_when_one_point_would_complete_a_heroic_recovery() {
    let mut g = with_minors(1);
    let minor = 3;
    g.players[0].met.insert(minor);
    g.players[minor].met.insert(0);
    g.players[0].envoys_free = 1;
    g.players[0].envoys = vec![(minor, 2)];
    g.world_era = 1;
    g.players[0].age = "dark".into();
    g.players[0].era_score = 19;
    g.players[0].golden_age_threshold = 20;
    g.players[0].normal_age_threshold = 12;
    g.world_era_countdown_end = Some(44);
    let gold = g.players[0].gold;
    g.board_written();
    assert_eq!(g.envoys_at(0, minor), 2);
    let mut short = g.clone();
    short.players[0].envoys = vec![(minor, 1)];
    short.board_written();
    assert!(ages::window(&short.player_decision_view(0), 0).is_empty());
    let plan = ages::window(&g.player_decision_view(0), 0);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].reason, "era_envoy");
    g.apply(0, &plan[0].action).unwrap();
    assert_eq!(g.players[0].gold, gold);
    assert!(g.players[0].era_score >= 20);
    assert_eq!(g.suzerain_of(minor), Some(0));
}

// A route slot has value only when the existing capacity is spoken for.
// Protect a settled queue and a city under pressure, even with an open Hub.
#[test]
fn finish_a_market_without_interrupting_the_city_or_duplicating_a_slot() {
    use civvis::game::Item;
    use civvis::name;
    use std::sync::Arc;
    let mut g = situation();
    let city = g.player_city_ids(0)[0];
    district(&mut g, city, (2, 11), "commercial_hub");
    g.players[0].techs.insert(name!("currency"));
    g.players[0].civics.insert(name!("foreign_trade"));
    Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 1);
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        civvis::rules::Yields {
            production: 35.,
            ..Default::default()
        },
    );
    let build = commerce::prepare(&g, 0).expect("high production Market");
    assert_eq!(build.reason, "open_route");
    assert_eq!(
        build.action,
        Action::Produce {
            city,
            item: Item::Building {
                building: name!("market")
            }
        }
    );
    let mut spare = g.clone();
    Arc::make_mut(&mut spare.observed_trade_capacity).insert(0, 3);
    assert!(commerce::prepare(&spare, 0).is_none());
    let mut siege = g.clone();
    siege.cities.get_mut(&city).unwrap().hp = 100;
    assert!(commerce::prepare(&siege, 0).is_none());
    g.apply(0, &build.action).unwrap();
    assert!(commerce::prepare(&g, 0).is_none());
}

#[test]
fn a_public_satellite_cannot_locate_the_hidden_spaceport() {
    use civvis::game::Spy;
    let mut g = situation();
    g.turn = 124;
    let target = g.player_city_ids(1)[0];
    let spy = g.next_id;
    g.next_id += 1;
    let home = g.player_city_ids(0)[0];
    g.spies.insert(
        spy,
        Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: Default::default(),
            city: Some(home),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let pad = (14, 12);
    district(&mut g, target, pad, "spaceport");
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let decide = |g: &Game| {
        let view = g.player_decision_view(0);
        let clocks = races::Trends::default().read(&view, 0);
        races::respond(&view, 0, &clocks)
    };
    assert!(!g.player_can_see(0, pad));
    assert!(decide(&g).is_none());
    g.spawn_unit("scout", 0, (13, 12));
    g.players[0].explored.extend([pad, g.cities[&target].pos]);
    assert!(g.player_can_see(0, pad));
    let order = decide(&g).expect("the scout sees a launch site");
    assert_eq!(order.action, Action::AssignSpy { spy, city: target });
    g.apply(0, &order.action).unwrap();
    assert!(decide(&g).is_none());
    g.turn = g.spies[&spy].ready_turn;
    let mission = decide(&g).expect("already in a known launch city");
    assert!(
        matches!(&mission.action,Action::SpyMission{target,mission,..}
        if target==&pad && mission=="disrupt_rocketry")
    );
    g.apply(0, &mission.action).unwrap();
    assert!(decide(&g).is_none());
}

#[test]
fn a_lost_city_or_emergency_cannot_force_a_civic_detour() {
    use civvis::name;
    let mut g = situation();
    let open = g
        .rules
        .civics
        .iter()
        .filter_map(|(&key, rule)| {
            (rule.era <= 1
                && !matches!(
                    key.as_str(),
                    "feudalism" | "drama_poetry" | "games_recreation" | "defensive_tactics"
                ))
            .then_some(key)
        })
        .collect::<Vec<_>>();
    g.players[0].civics.extend(open);
    g.players[0].civic = None;
    let id = g.player_city_ids(0)[0];
    g.cities.get_mut(&id).unwrap().hp = 60;
    assert!(opening::civic(&g.player_decision_view(0), 0).is_none());
    g.players[0].boosted_civics.insert(name!("feudalism"));
    let order =
        opening::civic(&g.player_decision_view(0), 0).expect("an earned boost is worth using");
    assert_eq!(order.reason, "builder_civic");
    g.apply(0, &order.action).unwrap();
    assert_ne!(g.players[0].civic.as_deref(), Some("drama_poetry"));
}

// Exercise persistent players, including their memories of refused orders.
// Advance only the original history. On each turn the counterfactual host
// starts with the same player observations and different private state.
#[test]
fn decisions_over_multiple_turns_do_not_depend_on_hidden_ledgers_or_host_randomness() {
    use civvis::ai::BasicAi;
    use civvis::rng::Rng;
    use civvis::simultaneous::{
        remember_refused_settlements, step_observed_cycle_with_receipts, SimultaneousCensus,
    };
    use std::num::NonZeroUsize;
    let cap = NonZeroUsize::new(6);
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        seat_cheat_levels: (0..3).map(|pid| (pid, 0)).collect(),
        barbarians: false,
        ..GameOptions::new(3, 42, 28, 713037, 250, 0)
    });
    g.duel_trades = Some(civvis::game::DuelTrades::CplFfa);
    g.set_fog_memory(true);
    let controllers = || {
        let ours = build("ffa", None, Inputs::Fixed(cap)).unwrap();
        let mut seats = vec![remember_refused_settlements(ours, cap)];
        seats.resize_with(g.players.len(), || Box::new(BasicAi::new()));
        seats
    };
    let mut real = controllers();
    let mut other = controllers();
    let play = |game: &mut Game, players: &mut Vec<Box<dyn Ai + Send>>| {
        let mut receipts = vec![];
        let mut counts = SimultaneousCensus::default();
        assert!(step_observed_cycle_with_receipts(
            game,
            players,
            &mut counts,
            cap,
            &mut receipts
        ));
        assert!(!counts.aborted);
        receipts
            .into_iter()
            .filter(|r| r.seat == 0)
            .map(|r| r.planned)
            .collect::<Vec<_>>()
    };
    let mut changed = 0;
    let mut submitted = 0;
    for _ in 0..12 {
        // Seat zero has finished upkeep. Later seats may have events
        // depending on host randomness before they ever get to decide.
        assert_eq!(g.current, 0);
        let mut twin = g.clone();
        twin.seed += 192;
        twin.rng = Rng::new(94 + u64::from(g.turn));
        for pid in [1, 2] {
            twin.players[pid].faith += 812.;
            twin.players[pid].research_progress += 13.;
            twin.players[pid].civic_progress += 12.;
            for unit in g.player_unit_ids(pid) {
                if !g.player_can_see(0, g.units[&unit].pos) {
                    let u = twin.units.get_mut(&unit).unwrap();
                    u.xp += 23;
                    u.moves_left = 0.;
                    changed += 1;
                }
            }
        }
        twin.board_written();
        let plan = play(&mut g, &mut real);
        assert_eq!(plan, play(&mut twin, &mut other));
        submitted += plan.len();
    }
    assert!(changed >= 12 && submitted >= 12);
}

// Recheck an outgoing proposal after playing it on our own planning
// board, before handing the same turn back to the ordinary planner.
#[test]
fn a_second_peace_request_waits_for_the_first_answer() {
    let mut g = situation();
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    g.turn = g.peace_available_at(0, 1).unwrap();
    let mut v = g.player_decision_view(0);
    let clocks = BTreeMap::from([
        (0, Finish::default()),
        (1, Finish::default()),
        (
            2,
            Finish {
                closing: true,
                ..Default::default()
            },
        ),
    ]);
    let (terms, plan) = table::Borders::default().review(&v, 0, &clocks, false, 12);
    let peace = &plan
        .iter()
        .find(|o| o.reason == "offer_exit")
        .unwrap()
        .action;
    terms.apply(&mut v);
    v.apply(0, peace).unwrap();
    assert!(v.peace_offer_waits(0, 1));
    assert!(!Order::new(peace.clone(), "offer_exit").terms_available(&v, 0));
    assert!(v.apply(0, peace).is_err());
    assert_eq!(
        v.pending_deals
            .iter()
            .filter(|d| d.peace && d.from == 0 && d.to == 1)
            .count(),
        1
    );
    table::Terms::restore(&mut v);
    // Even a fresh player who has no contact history must notice the
    // existing offer. The other side can accept without a cooldown.
    let (_, later) = table::Borders::default().review(&v, 0, &clocks, false, 12);
    assert!(later.iter().all(|o| o.reason != "offer_exit"));
}

// A waiting period for our own approaches must never keep an opponent's
// legal reply off the table, even when fighting a second opponent.
#[test]
fn take_an_incoming_plain_peace_during_our_own_cooldown() {
    let mut g = situation();
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let first = g.peace_available_at(0, 1).unwrap();
    g.turn = first;
    g.apply(0, &Action::DeclareWar { player: 2 }).unwrap();
    g.current = 1;
    g.apply(1, &Action::offer_peace(0)).unwrap();
    g.current = 0;
    let mut desk = table::Borders::default();
    desk.attempted(g.turn - 1, &Action::offer_peace(1));
    let clocks = BTreeMap::from([
        (0, Finish::default()),
        (1, Finish::default()),
        (
            2,
            Finish {
                closing: true,
                ..Default::default()
            },
        ),
    ]);
    let v = g.player_decision_view(0);
    let (terms, plan) = desk.review(&v, 0, &clocks, false, 12);
    assert!(plan.iter().all(|o| o.reason != "offer_exit"));
    let peace = &plan
        .iter()
        .find(|o| o.reason == "accept_exit")
        .unwrap()
        .action;
    let mut board = v.clone();
    terms.apply(&mut board);
    board.apply(0, peace).unwrap();
    assert!(!board.is_at_war(0, 1) && board.is_at_war(0, 2));
    assert!(g.is_at_war(0, 1) && g.is_at_war(0, 2));
    g.apply(0, peace).unwrap();
    assert!(!g.is_at_war(0, 1) && g.is_at_war(0, 2));
}

#[test]
fn a_city_disposition_closes_the_peace_menu_until_resolved() {
    let mut g = situation();
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    g.turn = g.peace_available_at(0, 1).unwrap();
    let ask = Order::new(Action::offer_peace(1), "offer_exit");
    assert!(ask.terms_available(&g, 0));
    let city = g.player_city_ids(0)[2];
    g.cities.get_mut(&city).unwrap().captured_from = Some(2);
    assert!(!ask.terms_available(&g, 0));
    g.apply(0, &Action::KeepCity { city }).unwrap();
    assert!(ask.terms_available(&g, 0));
}

fn train_view(g: &Game, budget: usize) -> Vec<Order> {
    let v = g.player_decision_view(0);
    let clocks = races::Trends::default().read(&v, 0);
    let mut b = table::Borders::default();
    b.review(&v, 0, &clocks, true, budget).1
}
fn declares(g: &Game, budget: usize) -> bool {
    train_view(g, budget)
        .iter()
        .any(|o| o.action == Action::DeclareWar { player: 1 })
}
fn ready_army() -> Game {
    let mut g = situation();
    g.turn = 36;
    for (kind, pos) in [
        ("archer", (12, 11)),
        ("archer", (11, 12)),
        ("warrior", (12, 10)),
        ("warrior", (12, 12)),
    ] {
        g.spawn_unit(kind, 0, pos);
    }
    g
}
#[test]
fn march_needs_real_takers_and_a_current_view() {
    let mut g = ready_army();
    assert!(declares(&g, 16));
    assert!(!declares(&g, 4));
    g.turn = 35;
    assert!(!declares(&g, 16));
    g.turn = 42;
    let id = g.unit_ids_at((12, 12))[0];
    g.units.get_mut(&id).unwrap().hp = 55;
    assert!(!declares(&g, 16));
    let id = g.unit_ids_at((12, 10))[0];
    g.units.get_mut(&id).unwrap().kind = civvis::name!("scout");
    assert!(!declares(&g, 16));
}
#[test]
fn march_respects_a_treaty_or_heavy_walls() {
    let mut g = ready_army();
    let city = g.city_at((14, 11)).unwrap();
    g.cities.get_mut(&city).unwrap().wall_hp = 100;
    assert!(!declares(&g, 16));
    g.cities.get_mut(&city).unwrap().wall_hp = 0;
    assert!(declares(&g, 16));
    g.players[0].friends_until.insert(1, 54);
    g.players[1].friends_until.insert(0, 54);
    assert!(!declares(&g, 16));
}
#[test]
fn march_uses_observed_territory_and_never_crosses_a_rival_border() {
    let mut g = situation();
    g.turn = 35;
    g.spawn_unit("warrior", 0, (12, 11));
    g.spawn_unit("archer", 0, (8, 12));
    let target = g.city_at((14, 11)).unwrap();
    g.map.tiles.get_mut(&(9, 12)).unwrap().owner_city = Some(target);
    g.board_written();
    let pos = (24, 13);
    let mut unseen = g.clone();
    let uid = unseen.spawn_unit("warrior", 1, pos);
    unseen.map.tiles.get_mut(&pos).unwrap().terrain = civvis::name!("desert");
    unseen.board_written();
    assert!(
        !unseen.player_can_see(0, pos) && !unseen.player_decision_view(0).units.contains_key(&uid)
    );
    let read = |g: &Game| {
        train_view(g, 16)
            .into_iter()
            .map(|x| x.action)
            .collect::<Vec<_>>()
    };
    let orders = read(&g);
    assert_eq!(orders, read(&unseen));
    let mut v = g.player_decision_view(0);
    let mut observed = false;
    for a in orders {
        if let Action::MoveTo { unit, to } = a {
            let route = v.route_preview(unit, to).unwrap();
            assert!(!route.is_empty());
            for (p, t) in route {
                assert_eq!(t, 0);
                assert!(v.player_can_see(0, p));
                assert_ne!(v.map.get(p).unwrap().owner_city, Some(target));
            }
            observed = true;
        }
        v.apply(0, &a).unwrap();
    }
    assert!(observed);
}
#[test]
fn march_requires_a_legal_treasury_and_queues_real_training() {
    let mut g = situation();
    g.turn = 30;
    for id in g.player_city_ids(0) {
        g.cities.get_mut(&id).unwrap().pop = 5;
    }
    g.spawn_unit("warrior", 0, (12, 11));
    g.players[0].gold = 1.;
    g.players[0].gold_per_turn = 0.;
    g.players[0].techs.insert(civvis::name!("archery"));
    // Bare Grassland produces too little for a timely army.
    assert!(train_view(&g, 16)
        .iter()
        .all(|o| !matches!(o.action, Action::Produce { .. })));
    for t in g.map.tiles.values_mut() {
        t.terrain = civvis::name!("plains");
        t.hills = true;
    }
    g.board_written();
    assert!(g
        .player_city_ids(0)
        .into_iter()
        .any(|c| g.city_yields(c).production >= 4.));
    let mut v = g.player_decision_view(0);
    let orders = train_view(&g, 16);
    let mut homes = std::collections::BTreeSet::new();
    for a in orders {
        if let Action::Produce { city, ref item } = a.action {
            assert!(v.can_produce(0, city, item));
            assert!(homes.insert(city));
        }
        v.apply(0, &a.action).unwrap();
    }
    assert!(!homes.is_empty() && homes.len() <= 2);
    assert_eq!(v.players[0].gold, 1.);
    g.players[0].gold_per_turn = -2.;
    assert!(train_view(&g, 16)
        .iter()
        .all(|o| !matches!(o.action, Action::Produce { .. })));
}
#[test]
fn march_continues_only_when_supported_and_alone() {
    let mut g = ready_army();
    let mut desk = table::Borders::default();
    let view = g.player_decision_view(0);
    let clocks = races::Trends::default().read(&view, 0);
    let launch = desk.review(&view, 0, &clocks, true, 16).1;
    assert!(launch.iter().any(|x| x.reason == "raid_drill"));
    g.at_war.insert((0, 1));
    g.turn += 1;
    let view = g.player_decision_view(0);
    let clocks = races::Trends::default().read(&view, 0);
    let current = desk.review(&view, 0, &clocks, true, 16).0;
    assert!(current.assault);
    let mut ordinary = table::Borders::default();
    assert!(!ordinary.review(&view, 0, &clocks, true, 16).0.assault);
    g.at_war.insert((0, 2));
    g.turn += 1;
    let view = g.player_decision_view(0);
    let clocks = races::Trends::default().read(&view, 0);
    assert!(!desk.review(&view, 0, &clocks, true, 16).0.assault);
}

#[test]
fn a_march_arrives_and_keeps_its_position_for_the_rest_of_the_turn() {
    let mut g = situation();
    g.turn = 35;
    g.spawn_unit("warrior", 0, (12, 11));
    let archer = g.spawn_unit("archer", 0, (10, 12));
    let mut v = g.player_decision_view(0);
    let clocks = races::Trends::default().read(&v, 0);
    let mut b = table::Borders::default();
    let (terms, orders) = b.review(&v, 0, &clocks, true, 16);
    let mut found = false;
    terms.apply(&mut v);
    for order in orders {
        v.apply(0, &order.action).unwrap();
        if let Action::MoveTo { unit, to } = order.action {
            if unit == archer {
                found = true;
                assert_eq!(v.units[&unit].pos, to);
                let back = Action::MoveTo { unit, to: (10, 12) };
                let blocked = v.host_gate.take().unwrap().refuses(&mut v, 0, &back);
                assert_eq!(blocked, Some("wait for support"));
            }
        }
    }
    assert!(found);
}
