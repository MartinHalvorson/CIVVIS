use super::*;
use crate::ai::industrial_zones::tests::producer_empire;

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_industrial_zone_claims_the_producer_queue();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn is_zone(game: &Game, item: &Option<Item>) -> bool {
    matches!(item, Some(Item::District { district, .. })
        if game.district_family(*district) == "industrial_zone")
}

/// Every city's queue set to `item`.
fn all_queue(game: &mut Game, cities: &[u32], item: &Item) {
    for cid in cities {
        game.cities.get_mut(cid).unwrap().queue = vec![item.clone()];
    }
}

/// The blocked case on the six-city Emperor shape (production 40 down to
/// 10, Apprenticeship, a Campus and Library each): every city training a
/// routine Knight, the most productive one puts its Industrial Zone first,
/// one claim a turn, and the claim holds against the rescoring; off, nothing
/// moves and nothing holds.
#[test]
fn the_most_productive_city_claims_its_industrial_zone_over_a_routine_unit() {
    let (game, ranked) = producer_empire("ZONECLAIM", 93_101, 1);
    let mut busy = game.clone();
    // A Knight: a routine unit at peace that no city finishes this turn (a
    // Warrior finishes in the 50-Production city and is never deferred).
    all_queue(&mut busy, &ranked, &unit("knight"));

    let stock = AdvancedAi::new();
    let mut off = busy.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_producer_zone(&mut off, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&off, *cid) == Some(unit("knight"))),
        "off: no claim"
    );

    let ai = armed();
    let mut on = busy.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_producer_zone(&mut on, 0, &plan);
    let claimed: Vec<u32> = ranked
        .iter()
        .copied()
        .filter(|cid| is_zone(&on, &head(&on, *cid)))
        .collect();
    assert_eq!(
        claimed,
        vec![ranked[0]],
        "the most productive city, one claim a turn"
    );
    let zone = head(&on, ranked[0]).unwrap();
    assert!(
        ai.producer_zone_claim_holds(&on, 0, ranked[0], &plan, &zone),
        "the claimed zone holds"
    );
    assert!(
        !stock.producer_zone_claim_holds(&on, 0, ranked[0], &plan, &zone),
        "off: no hold"
    );
}

/// A Settler at the head keeps its queue: it is never deferred.
#[test]
fn a_settler_keeps_its_queue() {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_102, 1);
    all_queue(&mut game, &ranked, &unit("settler"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_producer_zone(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(unit("settler"))),
        "a Settler is never displaced"
    );
}

/// The science items -b6's lane owns keep their queue: a University is never
/// deferred for the zone.
#[test]
fn a_university_keeps_its_queue() {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_103, 1);
    all_queue(&mut game, &ranked, &building("university"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_producer_zone(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(building("university"))),
        "the University keeps its queue"
    );
}

/// Without Apprenticeship the producer step names no zone, so nothing moves.
#[test]
fn no_claim_before_apprenticeship() {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_104, 1);
    game.players[0].techs.remove(&Name::new("apprenticeship"));
    all_queue(&mut game, &ranked, &unit("warrior"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_producer_zone(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(unit("warrior"))),
        "no zone before the technology"
    );
}

/// A wall breaker the siege reservation queued keeps its queue: a reserved
/// Trebuchet at the head is never deferred for the zone, though a routine
/// Knight in the same city is (see the first test).
#[test]
fn a_reserved_trebuchet_keeps_its_queue() {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_105, 1);
    all_queue(&mut game, &ranked, &unit("trebuchet"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_producer_zone(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(unit("trebuchet"))),
        "the reserved Trebuchet is never displaced"
    );
}

#[test]
fn depleted_deficit_queues_wait_for_recovery_before_claiming_industry() {
    let mut unexpected_claims = Vec::new();
    for (workshop, gold, income) in [
        (false, 81.0, -7.84375),
        (true, 21.0, -10.8438),
        (true, 0.0, -11.1914),
    ] {
        let (mut game, ranked) = producer_empire("ZONECLAIM", 93_101, 1);
        if workshop {
            crate::game::install_test_district(&mut game, ranked[0], "industrial_zone");
        }
        let ai = armed();
        let funded_plan = ai.assess(&game, 0);
        let (item, _) = ai
            .producer_zone_claim_item(&game, 0, ranked[0], &funded_plan)
            .expect("the same funded city has an industrial investment");
        assert_eq!(
            matches!(&item, Item::Building { building } if building == "workshop"),
            workshop
        );
        game.players[0].gold = gold;
        game.players[0].gold_per_turn = income;
        assert!(game.can_produce(0, ranked[0], &item));
        assert!(ranked.iter().all(|cid| head(&game, *cid).is_none()));
        let plan = ai.assess(&game, 0);
        ai.claim_producer_zone(&mut game, 0, &plan);
        let claimed: Vec<_> = ranked
            .iter()
            .filter_map(|cid| head(&game, *cid).map(|item| (*cid, item)))
            .collect();
        if !claimed.is_empty() {
            unexpected_claims.push((workshop, gold, income, claimed));
        }
    }
    assert!(
        unexpected_claims.is_empty(),
        "recovery keeps every depleted queue: {unexpected_claims:?}"
    );
}

#[test]
fn an_industrial_claim_releases_its_hold_when_treasury_recovery_is_due() {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_101, 1);
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_producer_zone(&mut game, 0, &plan);
    let item = head(&game, ranked[0]).expect("a funded city claims its zone");
    assert!(ai.producer_zone_claim_holds(&game, 0, ranked[0], &plan, &item));
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = -11.1914;
    let recovery_plan = ai.assess(&game, 0);
    assert!(game.can_produce(0, ranked[0], &item));
    assert!(
        !ai.producer_zone_claim_holds(&game, 0, ranked[0], &recovery_plan, &item),
        "an insolvent industrial queue must lose the claim's protection"
    );
}

#[test]
fn funded_deficits_and_the_break_even_boundary_keep_the_industrial_claim() {
    let (original, ranked) = producer_empire("ZONECLAIM", 93_101, 1);
    let reserve = 100.0 + 25.0 * ranked.len() as f64;
    for (gold, income) in [(reserve, -11.0), (0.0, -0.5), (0.0, 0.0)] {
        let mut game = original.clone();
        game.players[0].gold = gold;
        game.players[0].gold_per_turn = income;
        let ai = armed();
        let plan = ai.assess(&game, 0);
        ai.claim_producer_zone(&mut game, 0, &plan);
        let item = head(&game, ranked[0]).expect("the existing recovery boundary still invests");
        assert!(is_zone(&game, &Some(item.clone())));
        assert!(ai.producer_zone_claim_holds(&game, 0, ranked[0], &plan, &item));
    }
}

fn interrupted_zone() -> (Game, AdvancedAi, Vec<u32>, Item) {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_101, 1);
    let ai = armed();
    let cid = ranked[0];
    game.victory_conditions.diplomatic = false;
    game.victory_conditions.religious = false;
    all_queue(&mut game, &ranked, &unit("knight"));
    let plan = ai.assess(&game, 0);
    ai.claim_producer_zone(&mut game, 0, &plan);
    let zone = head(&game, cid).unwrap();
    assert!(is_zone(&game, &Some(zone.clone())));
    game.cities.get_mut(&cid).unwrap().production = 32.0;
    assert!(game.pause_city_production(cid));
    all_queue(&mut game, &ranked, &unit("knight"));
    std::sync::Arc::make_mut(&mut game.host_buildable).insert(
        cid,
        [(
            Game::production_block_key(&zone),
            crate::game::HostMenuEntry {
                cost: Some(92.0),
                turns: Some(6.0),
            },
        )]
        .into(),
    );
    (game, ai, ranked, zone)
}

#[test]
fn the_first_producer_resumes_its_exact_funded_zone() {
    let (mut game, ai, ranked, zone) = interrupted_zone();
    let cid = ranked[0];
    let plan = ai.assess(&game, 0);
    for protected in [unit("settler"), building("university")] {
        let mut busy = game.clone();
        all_queue(&mut busy, &ranked, &protected);
        ai.claim_producer_zone(&mut busy, 0, &plan);
        assert_eq!(head(&busy, cid), Some(protected));
    }
    ai.claim_producer_zone(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(zone));
    assert_eq!(game.cities[&cid].production, 32.0);
}

#[test]
fn only_a_short_paid_first_zone_gets_the_extra_claim() {
    let (game, _, ranked, zone) = interrupted_zone();
    let cid = ranked[0];
    let eligible = |g: &Game| AdvancedAi::paused_first_producer_zone(g, 0, cid).is_some();
    assert!(eligible(&game));
    for turns in [None, Some(0.0), Some(8.0)] {
        let mut long = game.clone();
        std::sync::Arc::make_mut(&mut long.host_buildable)
            .get_mut(&cid)
            .unwrap()
            .get_mut(&Game::production_block_key(&zone))
            .unwrap()
            .turns = turns;
        assert!(!eligible(&long));
    }
    let mut unpaid = game.clone();
    unpaid
        .cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .clear();
    assert!(!eligible(&unpaid));
    let mut other = game.clone();
    other.victory_conditions.religious = true;
    assert!(!eligible(&other));
    let mut second = game.clone();
    crate::game::install_test_district(&mut second, ranked[1], "industrial_zone");
    assert!(!eligible(&second));
}

#[test]
fn an_immediate_campus_claim_leaves_the_zone_turn_to_another_city() {
    let (mut game, mut ai, ranked, _) = interrupted_zone();
    let cid = ranked[0];
    game.players[0].techs.insert(crate::name!("education"));
    std::sync::Arc::make_mut(&mut game.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .insert(
            Game::production_block_key(&building("university")),
            crate::game::HostMenuEntry {
                cost: Some(125.0),
                turns: Some(11.0),
            },
        );
    ai.enable_campus_building_claims_the_queue();
    let plan = ai.assess(&game, 0);
    assert!(ai
        .campus_building_claim_item(&game, 0, cid, &plan)
        .is_some());
    assert_eq!(ai.producer_zone_claim_item(&game, 0, cid, &plan), None);
}

#[test]
fn science_seat_yields_extra_zone_claim_to_research_lab_but_not_first_zone() {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_109, 1);
    let cid = ranked[0];
    game.players[0].techs.insert(crate::name!("education"));
    game.players[0].techs.insert(crate::name!("chemistry"));
    game.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("university"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_industrial_zone_claims_the_producer_queue();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.producer_zone_claim_item(&game, 0, cid, &plan).is_some(),
        "the empire's first Industrial Zone is never deferred"
    );
    crate::game::install_test_district(&mut game, ranked[1], "industrial_zone");
    assert_eq!(
        ai.producer_zone_claim_item(&game, 0, cid, &plan),
        None,
        "once an Industrial Zone exists, a buildable Research Lab goes ahead of another zone"
    );
}

#[test]
fn culture_theater_building_keeps_queue_and_passes_zone_claim_to_next_producer() {
    let (mut game, ranked) = producer_empire("ZONECLAIM", 93_110, 1);
    let top = ranked[0];
    let second = ranked[1];
    game.players[0]
        .civics
        .extend(["drama_poetry", "humanism", "natural_history"].map(Name::new));
    for cid in &ranked {
        let city = game.cities.get_mut(cid).unwrap();
        city.pop = 10;
        city.queue = vec![unit("knight")];
    }
    crate::game::install_test_district(&mut game, top, "theater_square");
    crate::game::install_test_district(&mut game, top, "industrial_zone");
    game.cities
        .get_mut(&top)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_industrial_zone_claims_the_producer_queue();
    ai.enable_culture_theater_buildings_pass_the_claims();
    let museum = ai
        .culture_theater_building_next(&game, 0, top)
        .expect("top producer has a Museum to build");
    game.cities.get_mut(&top).unwrap().queue = vec![museum.clone()];
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };

    ai.claim_producer_zone(&mut game, 0, &plan);
    assert_eq!(
        head(&game, top),
        Some(museum.clone()),
        "top producer's held Museum is not overwritten by a Workshop that would ping-pong back"
    );
    assert!(
        is_zone(&game, &head(&game, second)),
        "the empire's one-per-turn Industrial Zone claim passes to the next producer city, got {:?}",
        head(&game, second)
    );
    ai.claim_culture_theater_buildings(&mut game, 0, &plan);
    assert_eq!(
        head(&game, top),
        Some(museum),
        "Museum remains undisturbed after the Theater building pass"
    );
}

#[test]
fn idle_trade_claim_city_passes_zone_claim_to_next_producer() {
    let (mut game, ranked) = producer_empire("ZNTDC", 93_112, 1);
    let top = ranked[0];
    let second = ranked[1];
    game.players[0]
        .techs
        .extend(["writing", "currency"].map(Name::new));
    for cid in &ranked {
        let city = game.cities.get_mut(cid).unwrap();
        city.pop = 10;
        city.queue = vec![unit("knight")];
    }
    // Top producer is idle with a standing Industrial Zone (wants Workshop) AND
    // a standing Commercial Hub (wants Market via trade-district-follows-the-campus).
    crate::game::install_test_district(&mut game, top, "industrial_zone");
    crate::game::install_test_district(&mut game, top, "commercial_hub");
    game.cities.get_mut(&top).unwrap().queue.clear();

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };

    // Frozen parity: legacy/frozen controllers keep prior behavior.
    let mut frozen_game = game.clone();
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_industrial_zone_claims_the_producer_queue();
    frozen.enable_trade_district_follows_the_campus();
    frozen.rival_rules_frozen = true;
    frozen.claim_producer_zone(&mut frozen_game, 0, &plan);
    assert_eq!(
        head(&frozen_game, top),
        Some(building("workshop")),
        "frozen controller preserves prior behavior on top producer"
    );

    // Live planning controller: skips top producer (which trade claim will take
    // for its Market) and routes the 1/turn Industrial Zone claim to `second`.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_industrial_zone_claims_the_producer_queue();
    ai.enable_trade_district_follows_the_campus();
    ai.claim_producer_zone(&mut game, 0, &plan);
    assert_eq!(
        head(&game, top),
        None,
        "top producer stays clean for trade_district_follows_the_campus instead of flipping Workshop -> Market"
    );
    assert!(
        is_zone(&game, &head(&game, second)),
        "empire's one-per-turn Industrial Zone claim passes to next producer, got {:?}",
        head(&game, second)
    );
    ai.claim_trade_district(&mut game, 0, &plan);
    assert_eq!(
        head(&game, top),
        Some(Item::Building {
            building: crate::name!("market")
        }),
        "top producer cleanly claims its Market on the first write"
    );
}

#[test]
fn industrial_zone_scales_with_empire_opens_fourth_zone_for_uncovered_city() {
    let mut g = Game::new_full(2, 48, 28, 811_001, 200, 0, false);
    for pid in 0..2 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
    }
    g.players[0].civ = "Rome".to_string();
    for goal in ["writing", "apprenticeship"] {
        g.players[0].techs.extend(
            g.rules.tech_ancestors[goal]
                .iter()
                .map(|tech| Name::new(tech)),
        );
        g.players[0].techs.insert(Name::new(goal));
    }
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 40.0;
    let coords = [
        (4, 6),
        (10, 6),
        (16, 6),
        (4, 16),
        (10, 16),
        (16, 16),
        (26, 16),
        (36, 16),
    ];
    let mut cities = Vec::new();
    for pos in coords {
        let cid = g.found_city_for(0, pos, None);
        g.cities.get_mut(&cid).unwrap().pop = 10;
        crate::game::install_test_district(&mut g, cid, "campus");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("library"));
        cities.push(cid);
    }
    for &cid in &cities[..3] {
        crate::game::install_test_district(&mut g, cid, "industrial_zone");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
    }
    {
        let adj = std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments);
        for &cid in &cities {
            adj.insert(
                cid,
                crate::rules::Yields {
                    production: 30.0,
                    ..Default::default()
                },
            );
        }
    }
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };

    let mut off_g = g.clone();
    let mut off_ai = AdvancedAi::targeting(VictoryTarget::Science);
    off_ai.enable_industrial_zone_claims_the_producer_queue();
    off_ai.claim_producer_zone(&mut off_g, 0, &plan);
    assert!(
        cities[3..].iter().all(|cid| head(&off_g, *cid).is_none()),
        "off: 3-zone cap stops claiming a 4th Industrial Zone"
    );

    let mut on_ai = off_ai;
    on_ai.enable_industrial_zone_scales_with_empire();
    on_ai.claim_producer_zone(&mut g, 0, &plan);
    assert!(
        cities[3..].iter().any(|cid| is_zone(&g, &head(&g, *cid))),
        "on: 8-city empire opens a 4th Industrial Zone in an uncovered fast producer"
    );
}
