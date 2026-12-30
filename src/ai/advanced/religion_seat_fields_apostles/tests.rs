use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::install_test_district;

/// Our founder with one Holy Site city of its own faith, and one major rival
/// holding `rival_cities` cities on another faith.
fn founder(rival_cities: usize, target: VictoryTarget) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 60, 24, 936_312, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (6, 8), None);
    let home = g.player_city_ids(0)[0];
    install_test_district(&mut g, home, "holy_site");
    g.players[0].religion = Some("Buddhism".into());
    g.players[1].religion = Some("Hinduism".into());
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Buddhism".into(), 500.0);
    for index in 0..rival_cities {
        g.found_city_for(1, (14 + 6 * index as i32, 8), None);
    }
    for cid in g.player_city_ids(1) {
        g.cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .insert("Hinduism".into(), 500.0);
    }
    g.current = 0;
    g.turn = 80;
    (g, AdvancedAi::targeting(target), home)
}

fn build_temple(g: &mut Game, city: u32, building: &str) {
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name::Name::new(building));
}

fn corps_budget(delegated: bool, enabled: bool) -> (Game, AdvancedAi) {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    build_temple(&mut g, home, "shrine");
    build_temple(&mut g, home, "temple");
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].pantheon = Some("divine_spark".into());
    g.players[0].faith = 300.0;
    ai.enable_engine_faith_price();
    ai.enable_religion_lane_spreads_from_founding();
    if enabled {
        ai.enable_religion_seat_fields_apostles();
    }
    if delegated {
        ai.skip_opening_book();
        ai.enable_lane_delegates_production_2();
    }
    assert_eq!(
        g.unit_purchase_cost(0, home, "missionary", "faith"),
        Some(150.0)
    );
    assert_eq!(
        g.unit_purchase_cost(0, home, "apostle", "faith"),
        Some(400.0)
    );
    (g, ai)
}

fn bought_corps_unit(g: &Game, kind: &str) -> bool {
    g.log.since(0).any(|(pid, action)| {
        *pid == 0
            && matches!(action, Action::Buy { unit, currency, .. }
                if unit == kind && currency == "faith")
    })
}

/// Both routine city dispatches run after the Apostle buyer. On the recorded
/// t179 native board the latter saved, then the former bought a Missionary.
#[test]
fn the_complete_turn_keeps_the_apostle_bank_in_both_city_dispatches() {
    for delegated in [false, true] {
        let (mut off, mut control) = corps_budget(delegated, false);
        crate::ai::Ai::take_turn(&mut control, &mut off, 0);
        assert!(bought_corps_unit(&off, "missionary"));

        let (mut g, mut ai) = corps_budget(delegated, true);
        crate::ai::Ai::take_turn(&mut ai, &mut g, 0);
        assert_eq!(g.players[0].faith, 300.0, "delegated={delegated}");
        assert!(!bought_corps_unit(&g, "missionary"));
    }
}

/// Delegating the purchase to the corps must retain its immediate home defence.
#[test]
fn the_managed_corps_still_buys_for_a_converted_home_city() {
    let (mut g, mut ai) = corps_budget(true, true);
    let city = g.found_city_for(0, (6, 14), None);
    g.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Hinduism".into(), 500.0);
    crate::ai::Ai::take_turn(&mut ai, &mut g, 0);
    assert!(bought_corps_unit(&g, "missionary"));
    assert_eq!(g.players[0].faith, 150.0);
}

#[test]
fn the_managed_corps_spends_its_bank_when_the_apostle_is_funded() {
    let (mut g, mut ai) = corps_budget(true, true);
    g.players[0].faith = 500.0;
    crate::ai::Ai::take_turn(&mut ai, &mut g, 0);
    assert!(bought_corps_unit(&g, "apostle"));
    assert_eq!(g.players[0].faith, 100.0);
}

/// The cap reads the shipped value off, on another target and on the
/// defensive; with the gene it rises per six unconverted major cities and
/// stops at the ceiling.
#[test]
fn the_apostle_cap_grows_with_the_cities_left_to_convert() {
    let (g, ai, _) = founder(7, VictoryTarget::Religion);
    assert_eq!(ai.religion_seat_apostle_cap(&g, 0, true, 2), 2, "gene off");

    let (g, mut ai, _) = founder(7, VictoryTarget::Religion);
    ai.enable_religion_seat_fields_apostles();
    assert_eq!(
        ai.religion_seat_apostle_cap(&g, 0, true, 2),
        4,
        "seven unconverted cities: 2 + ceil(7/6)"
    );
    assert_eq!(
        ai.religion_seat_apostle_cap(&g, 0, false, 0),
        0,
        "on the defensive"
    );

    let (g, mut ai, _) = founder(7, VictoryTarget::Culture);
    ai.enable_religion_seat_fields_apostles();
    assert_eq!(ai.religion_seat_apostle_cap(&g, 0, true, 2), 2, "Culture");

    let (g, mut ai, _) = founder(7, VictoryTarget::Religion);
    ai.enable_religion_seat_fields_apostles();
    assert_eq!(
        ai.religion_seat_apostle_cap(&g, 0, true, 5),
        APOSTLE_CAP_CEILING,
        "stops at the ceiling"
    );
}

/// The first two Apostles come first; after that, one for one.
#[test]
fn apostles_lead_for_two_and_then_alternate() {
    let (g, mut ai, _) = founder(7, VictoryTarget::Religion);
    ai.enable_religion_seat_fields_apostles();
    let leads = |apostles, missionaries| {
        ai.religion_seat_leads_with_apostles(&g, 0, true, apostles, missionaries, 4)
    };
    assert!(leads(0, 3), "the first");
    assert!(leads(1, 0), "the second");
    assert!(leads(2, 2), "two and two: the Apostle");
    assert!(!leads(2, 1), "the Missionary's turn");
    assert!(!leads(4, 9), "at the cap");
    assert!(!ai.religion_seat_leads_with_apostles(&g, 0, false, 0, 0, 4));
}

/// The Faith waits only when a city of ours can field an Apostle and the bank
/// cannot pay for one; the Khmer Prasat counts as the Temple.
#[test]
fn the_bank_waits_only_for_an_apostle_a_city_can_field() {
    let (mut g, mut ai, home) = founder(7, VictoryTarget::Religion);
    ai.enable_religion_seat_fields_apostles();
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].faith = 10.0;
    assert!(
        !ai.religion_seat_saving_for_an_apostle(&g, 0, "Buddhism", 80.0),
        "no Temple yet: the early Missionaries are unchanged"
    );
    assert_eq!(ai.religion_seat_apostle_reserve(&g, 0), 0.0);

    build_temple(&mut g, home, "prasat");
    assert!(AdvancedAi::city_can_field_an_apostle(
        &g,
        &g.cities[&home],
        "Buddhism"
    ));
    assert!(
        ai.religion_seat_saving_for_an_apostle(&g, 0, "Buddhism", 80.0),
        "short of the price: save"
    );
    assert!(ai.religion_seat_apostle_reserve(&g, 0) > 0.0);

    g.players[0].faith = 5_000.0;
    assert!(
        !ai.religion_seat_saving_for_an_apostle(&g, 0, "Buddhism", 80.0),
        "the bank covers it"
    );
}

/// A Temple in a city our faith has lost fields nothing.
#[test]
fn a_city_on_another_faith_cannot_field_an_apostle() {
    let (mut g, _, home) = founder(1, VictoryTarget::Religion);
    build_temple(&mut g, home, "temple");
    assert!(AdvancedAi::city_can_field_an_apostle(
        &g,
        &g.cities[&home],
        "Buddhism"
    ));
    let city = g.cities.get_mut(&home).unwrap();
    city.pressure.clear();
    city.pressure.insert("Hinduism".into(), 500.0);
    assert!(!AdvancedAi::city_can_field_an_apostle(
        &g,
        &g.cities[&home],
        "Buddhism"
    ));
}

/// The belief gene reads the lane, and the founding takes Pilgrimage first
/// where the shipped order takes Tithe.
#[test]
fn a_religion_seat_founds_on_pilgrimage_first() {
    let (g, mut ai, _) = founder(1, VictoryTarget::Religion);
    assert!(!ai.founder_takes_the_faith_beliefs(&g), "gene off");
    ai.enable_religion_seat_takes_the_faith_beliefs();
    assert!(ai.founder_takes_the_faith_beliefs(&g));

    let (g, mut ai, _) = founder(1, VictoryTarget::Culture);
    ai.enable_religion_seat_takes_the_faith_beliefs();
    assert!(!ai.founder_takes_the_faith_beliefs(&g), "a Culture seat");

    let (g, mut ai, _) = founder(1, VictoryTarget::Religion);
    assert_eq!(ai.base.founder_belief_order(&g)[0], "tithe", "shipped");
    ai.base.founder_takes_the_faith_beliefs = true;
    let order = ai.base.founder_belief_order(&g);
    assert_eq!(&order[..2], ["pilgrimage", "lay_ministry"]);
    assert_eq!(
        order.len(),
        g.rules.beliefs.founder.len(),
        "every founder belief stays reachable"
    );
}

#[test]
fn large_no_barbarians_board_arms_faith_beliefs_for_religion_and_adaptive_with_parity() {
    let g = Game::new_full(6, 74, 46, 81_201, 250, 0, false);
    assert!(g.barb_pid.is_none());

    let religion = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!religion.religion_seat_takes_the_faith_beliefs);
    assert!(
        religion.founder_takes_the_faith_beliefs(&g),
        "Religion seat auto-arms faith beliefs on large No-Barbarians board"
    );

    let mut adaptive = AdvancedAi::new();
    adaptive.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    });
    assert!(
        adaptive.founder_takes_the_faith_beliefs(&g),
        "Adaptive seat pursuing Religion auto-arms faith beliefs on large No-Barbarians board"
    );

    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(
        !culture.founder_takes_the_faith_beliefs(&g),
        "Culture seat keeps ordinary founder belief order"
    );

    let mut frozen = religion.clone();
    frozen.rival_rules_frozen = true;
    assert!(
        !frozen.founder_takes_the_faith_beliefs(&g),
        "frozen rival keeps explicit opt-in parity"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        !religion.founder_takes_the_faith_beliefs(&with_barbs),
        "Barbarian-active board keeps explicit opt-in parity"
    );
}

/// A founder claims one Holy Site a turn in an idle city of two or more
/// citizens, and only once it holds three cities.
#[test]
fn an_idle_city_claims_a_holy_site() {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    g.players[0].techs.insert(crate::name!("astrology"));
    g.found_city_for(0, (14, 18), None);
    let second = *g
        .player_city_ids(0)
        .iter()
        .find(|cid| **cid != home)
        .unwrap();
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    let queued = |g: &Game| {
        g.player_city_ids(0)
            .iter()
            .filter(|cid| !g.cities[cid].queue.is_empty())
            .count()
    };

    ai.religion_seat_claims_a_holy_site(&mut g, 0);
    assert_eq!(queued(&g), 0, "gene off");

    ai.enable_religion_seat_builds_holy_sites();
    ai.religion_seat_claims_a_holy_site(&mut g, 0);
    assert_eq!(queued(&g), 0, "two cities: under the floor");

    g.found_city_for(0, (24, 18), None);
    let third = *g
        .player_city_ids(0)
        .iter()
        .find(|cid| **cid != home && **cid != second)
        .unwrap();
    {
        let city = g.cities.get_mut(&third).unwrap();
        city.pop = 1;
        city.queue.clear();
    }
    ai.religion_seat_claims_a_holy_site(&mut g, 0);
    assert_eq!(queued(&g), 1, "one claim a turn");
    assert!(
        matches!(g.cities[&second].queue.first(),
            Some(Item::District { district, .. }) if g.district_family(*district) == "holy_site"),
        "the town without one, not the one-citizen city"
    );
    assert!(g.cities[&home].queue.is_empty(), "already has a Holy Site");
}

/// A Holy Site city owes its Shrine and then its Temple; Faith buys them when
/// it covers the price, and otherwise the queue's head gives way.
#[test]
fn a_founder_takes_its_faith_buildings_first() {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    ai.base.book_pos = 4;
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].faith = 0.0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let head = |g: &Game| g.cities[&home].queue.first().cloned();

    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert!(head(&g).is_none(), "gene off");

    ai.enable_religion_seat_builds_holy_sites();
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert!(
        matches!(head(&g), Some(Item::Building { building }) if building == "shrine"),
        "the Shrine comes first: {:?}",
        head(&g)
    );

    build_temple(&mut g, home, "shrine");
    g.cities.get_mut(&home).unwrap().queue.clear();
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert!(
        matches!(head(&g), Some(Item::Building { building }) if building == "temple"),
        "then the Temple: {:?}",
        head(&g)
    );
}

/// Units and Walls keep their queues; Districts and ordinary buildings give
/// way.
#[test]
fn a_faith_building_displaces_only_ordinary_work() {
    let (g, _, _) = founder(1, VictoryTarget::Religion);
    let may = |item: Item| AdvancedAi::faith_building_may_displace(&g, Some(&item));
    assert!(AdvancedAi::faith_building_may_displace(&g, None), "idle");
    assert!(may(Item::Building {
        building: crate::name!("granary")
    }));
    assert!(!may(Item::Building {
        building: crate::name!("walls")
    }));
    assert!(!may(Item::Building {
        building: crate::name!("temple")
    }));
    assert!(!may(Item::Unit {
        unit: crate::name!("settler")
    }));
}

fn spawn_religious(
    g: &mut Game,
    kind: &str,
    owner: usize,
    pos: crate::Pos,
    faith: &str,
    hp: i32,
) -> u32 {
    let uid = g.spawn_unit(kind, owner, pos);
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(faith.into());
    unit.charges = 3;
    unit.hp = hp;
    unit.moves_left = moves;
    uid
}

/// Our Apostle takes the fight a wounded rival Missionary cannot win; with the
/// gene off, or on another lane, nothing is decided here.
#[test]
fn an_apostle_fights_a_winnable_rival_before_stepping_away() {
    let (mut g, ai, _) = founder(1, VictoryTarget::Religion);
    let apostle = spawn_religious(&mut g, "apostle", 0, (30, 12), "Buddhism", 100);
    let rival = spawn_religious(&mut g, "missionary", 1, (31, 12), "Hinduism", 20);
    assert_eq!(
        ai.religion_seat_apostle_fights_first(&mut g, 0, apostle),
        None,
        "gene off"
    );

    let (mut g, mut ai, _) = founder(1, VictoryTarget::Culture);
    ai.enable_religion_seat_presses_the_campaign();
    let apostle = spawn_religious(&mut g, "apostle", 0, (30, 12), "Buddhism", 100);
    spawn_religious(&mut g, "missionary", 1, (31, 12), "Hinduism", 20);
    assert_eq!(
        ai.religion_seat_apostle_fights_first(&mut g, 0, apostle),
        None,
        "a Culture seat"
    );

    let (mut g, mut ai, _) = founder(1, VictoryTarget::Religion);
    ai.enable_religion_seat_presses_the_campaign();
    let apostle = spawn_religious(&mut g, "apostle", 0, (30, 12), "Buddhism", 100);
    let target = spawn_religious(&mut g, "missionary", 1, (31, 12), "Hinduism", 20);
    assert_eq!(
        ai.religion_seat_apostle_fights_first(&mut g, 0, apostle),
        Some(true)
    );
    assert!(
        g.units.get(&target).is_none_or(|unit| unit.hp < 20),
        "the rival took the blow"
    );
    let _ = rival;
}

/// The corps yields only to a killing blow once the gene reads a founded
/// Religion seat.
#[test]
fn the_campaign_reads_only_lethal_threats() {
    let (g, ai, _) = founder(1, VictoryTarget::Religion);
    assert!(!ai.religion_seat_presses_on(&g, 0), "gene off");
    let (mut g, mut ai, _) = founder(1, VictoryTarget::Religion);
    ai.enable_religion_seat_presses_the_campaign();
    assert!(ai.religion_seat_presses_on(&g, 0));
    g.players[0].religion = None;
    assert!(!ai.religion_seat_presses_on(&g, 0), "not yet founded");
    let (g, mut ai, _) = founder(1, VictoryTarget::Culture);
    ai.enable_religion_seat_presses_the_campaign();
    assert!(!ai.religion_seat_presses_on(&g, 0), "a Culture seat");
}

/// Native Russia 140800Z t50 chose a Shrine in the turn pass, then its
/// production hint chose a Granary. The hint must run the same Faith claim.
#[test]
fn faith_economy_survives_the_full_turn_and_production_hint() {
    for (temple, hint_claims) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
        ai.skip_opening_book();
        ai.enable_religion_seat_builds_holy_sites();
        if hint_claims {
            ai.enable_hint_runs_the_claims();
        }
        g.players[0].techs.insert(crate::name!("astrology"));
        g.players[0].civics.insert(crate::name!("theology"));
        g.players[0].pantheon = Some("divine_spark".into());
        g.players[0].faith = 0.0;
        g.cities.get_mut(&home).unwrap().pop = 4;
        if temple {
            build_temple(&mut g, home, "shrine");
        }
        let expected = Item::Building {
            building: crate::name::Name::new(if temple { "temple" } else { "shrine" }),
        };
        let mut plan = ai.assess(&g, 0);
        plan.threatened_city = None;
        ai.plan = Some(plan);
        assert_eq!(
            ai.preview_live_production(&g, 0, home),
            Some(expected.clone()),
            "the production hint must keep the Faith building, temple={temple}"
        );
        ai.take_turn(&mut g, 0);
        assert_eq!(
            g.cities[&home].queue.first(),
            Some(&expected),
            "the complete turn must keep the Faith building, temple={temple}"
        );
    }
}

#[test]
fn faith_building_reservation_keeps_its_safety_and_scope_gates() {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    ai.skip_opening_book();
    ai.enable_religion_seat_builds_holy_sites();
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    let mut plan = ai.assess(&g, 0);
    plan.threatened_city = None;
    let shrine = Item::Building {
        building: crate::name!("shrine"),
    };
    let holds = |ai: &AdvancedAi, g: &Game, plan: &StrategicPlan, item: &Item| {
        ai.religion_seat_faith_building_reserved(g, 0, home, plan, item)
    };
    assert!(holds(&ai, &g, &plan, &shrine));
    let mut off = ai.clone();
    off.disable_religion_seat_builds_holy_sites();
    assert!(!holds(&off, &g, &plan, &shrine));
    let mut other_lane = AdvancedAi::targeting(VictoryTarget::Science);
    other_lane.skip_opening_book();
    other_lane.enable_religion_seat_builds_holy_sites();
    assert!(!holds(&other_lane, &g, &plan, &shrine));
    let mut threatened = plan.clone();
    threatened.threatened_city = Some(home);
    assert!(!holds(&ai, &g, &threatened, &shrine));
    let mut attacked = g.clone();
    attacked.cities.get_mut(&home).unwrap().last_attacked = g.turn;
    assert!(!holds(&ai, &attacked, &plan, &shrine));
    let mut unavailable = g.clone();
    unavailable.players[0]
        .techs
        .remove(&crate::name!("astrology"));
    assert!(!holds(&ai, &unavailable, &plan, &shrine));
    let mut no_site = g.clone();
    no_site.cities.get_mut(&home).unwrap().districts.clear();
    assert!(!holds(&ai, &no_site, &plan, &shrine));
    let mut not_founded = g.clone();
    not_founded.players[0].religion = None;
    assert!(!holds(&ai, &not_founded, &plan, &shrine));
    assert!(!holds(
        &ai,
        &g,
        &plan,
        &Item::Building {
            building: crate::name!("granary")
        }
    ));

    // The Prasat is a Temple family member, not a special-cased spelling.
    g.players[0].civ = "Khmer".into();
    build_temple(&mut g, home, "shrine");
    let prasat = Item::Building {
        building: crate::name!("prasat"),
    };
    assert!(g.can_produce(0, home, &prasat));
    assert!(holds(&ai, &g, &plan, &prasat));
}

#[test]
fn faith_hint_claims_only_the_requested_city() {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    let second = g.found_city_for(0, (6, 15), None);
    install_test_district(&mut g, second, "holy_site");
    g.cities
        .get_mut(&second)
        .unwrap()
        .pressure
        .insert("Buddhism".into(), 500.0);
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].faith = 0.0;
    ai.skip_opening_book();
    ai.enable_religion_seat_builds_holy_sites();
    let mut plan = ai.assess(&g, 0);
    plan.threatened_city = None;
    ai.claim_religion_seat_faith_hint(&mut g, 0, &plan, second);
    assert!(
        g.cities[&home].queue.is_empty(),
        "the earlier city's queue is untouched"
    );
    assert_eq!(
        g.cities[&second].queue.first(),
        Some(&Item::Building {
            building: crate::name!("shrine")
        })
    );
}

fn stranded_founder(cities: usize) -> (Game, AdvancedAi, u32) {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    let sites = g
        .cities
        .get_mut(&home)
        .unwrap()
        .districts
        .remove(crate::name!("holy_site"))
        .unwrap();
    for site in sites {
        g.map.tiles.get_mut(&site).unwrap().district = None;
    }
    g.players[0].civ = "Russia".into();
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].faith = 0.0;
    if cities == 2 {
        let second = g.found_city_for(0, (6, 15), None);
        g.cities
            .get_mut(&second)
            .unwrap()
            .pressure
            .insert("Buddhism".into(), 500.0);
    }
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue = vec![Item::Building {
            building: crate::name!("granary"),
        }];
    }
    ai.skip_opening_book();
    ai.enable_religion_seat_builds_holy_sites();
    (g, ai, home)
}

#[test]
fn a_founder_recovers_a_lavra_below_three_cities() {
    for cities in [2, 1] {
        let (mut g, ai, _) = stranded_founder(cities);
        let mut plan = ai.assess(&g, 0);
        plan.threatened_city = None;
        ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
        let sites: Vec<_> = g
            .player_city_ids(0)
            .into_iter()
            .filter(|cid| {
                matches!(g.cities[cid].queue.first(), Some(Item::District { district, .. })
                if *district == "lavra")
            })
            .collect();
        assert_eq!(
            sites.len(),
            1,
            "restore one Lavra with {cities} cities, ahead of ordinary buildings"
        );
    }
}

fn recovery_plan(ai: &AdvancedAi, g: &Game) -> StrategicPlan {
    let mut plan = ai.assess(g, 0);
    plan.threatened_city = None;
    plan
}

fn recovery_claims(g: &Game) -> usize {
    g.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(g.cities[cid].queue.first(), Some(Item::District { district, .. })
            if g.district_family(*district) == "holy_site")
        })
        .count()
}

#[test]
fn source_recovery_keeps_its_scope_and_safety_gates() {
    let (g, ai, home) = stranded_founder(1);
    for case in [
        "off",
        "opening",
        "other target",
        "not founded",
        "foreign faith",
        "threatened",
        "attacked",
        "no astrology",
    ] {
        let mut board = g.clone();
        let mut controller = ai.clone();
        let mut plan = recovery_plan(&controller, &board);
        match case {
            "off" => controller.disable_religion_seat_builds_holy_sites(),
            "opening" => controller.base.book_pos = 0,
            "other target" => {
                controller = AdvancedAi::targeting(VictoryTarget::Science);
                controller.skip_opening_book();
                controller.enable_religion_seat_builds_holy_sites();
            }
            "not founded" => board.players[0].religion = None,
            "foreign faith" => {
                let c = board.cities.get_mut(&home).unwrap();
                c.pressure.clear();
                c.pressure.insert("Hinduism".into(), 1000.0);
            }
            "threatened" => plan.threatened_city = Some(home),
            "attacked" => board.cities.get_mut(&home).unwrap().last_attacked = board.turn,
            "no astrology" => {
                board.players[0].techs.remove(&crate::name!("astrology"));
            }
            _ => unreachable!(),
        }
        controller.claim_religion_seat_faith_economy(&mut board, 0, &plan);
        assert_eq!(recovery_claims(&board), 0, "{case}");
    }
}

#[test]
fn source_recovery_does_not_replace_units_walls_or_repairs() {
    let (g, ai, home) = stranded_founder(1);
    let plan = recovery_plan(&ai, &g);
    for item in [
        Item::Unit {
            unit: crate::name!("warrior"),
        },
        Item::Building {
            building: crate::name!("walls"),
        },
        Item::Repair {
            repair: crate::name!("district"),
            pos: (6, 8),
        },
        Item::Project {
            project: crate::name!("repair_outer_defenses"),
        },
        Item::Project {
            project: crate::name!("repair_encampment"),
        },
    ] {
        let mut board = g.clone();
        board.cities.get_mut(&home).unwrap().queue = vec![item.clone()];
        ai.claim_religion_seat_faith_economy(&mut board, 0, &plan);
        assert_eq!(board.cities[&home].queue.first(), Some(&item));
    }
}

#[test]
fn source_recovery_leaves_a_completed_pillaged_site_for_repairs() {
    for pillaged in [false, true] {
        let (mut g, ai, home) = stranded_founder(2);
        install_test_district(&mut g, home, "lavra");
        for pos in g.cities[&home]
            .districts
            .positions(crate::name!("lavra"))
            .to_vec()
        {
            g.map.tiles.get_mut(&pos).unwrap().pillaged = pillaged;
        }
        let plan = recovery_plan(&ai, &g);
        ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
        assert_eq!(
            recovery_claims(&g),
            0,
            "pillaged={pillaged}: the remaining site is not lost"
        );
    }
}

#[test]
fn source_recovery_resumes_one_foundation_then_builds_its_shrine() {
    let (mut g, ai, _) = stranded_founder(2);
    let plan = recovery_plan(&ai, &g);
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    let city = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| matches!(g.cities[cid].queue.first(), Some(Item::District { .. })))
        .unwrap();
    let item = g.cities[&city].queue[0].clone();
    let Item::District { district, pos } = item.clone() else {
        unreachable!()
    };
    assert!(g.map.tiles[&pos].district_foundation.is_some());
    g.apply(
        0,
        &Action::Produce {
            city,
            item: Item::Building {
                building: crate::name!("granary"),
            },
        },
    )
    .unwrap();
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&item));
    assert_eq!(recovery_claims(&g), 1);
    assert!(ai.religion_seat_recovery_site_reserved(&g, 0, city, &plan, &item));
    // Observe the district's completion, as a new native export would.
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(district, pos);
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(district);
    tile.district_foundation = None;
    assert!(!ai.religion_seat_recovery_site_reserved(&g, 0, city, &plan, &item));
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&Item::Building {
            building: crate::name!("shrine")
        })
    );
}

#[test]
fn source_recovery_survives_complete_turns_and_requested_city_hints() {
    for delegated in [false, true] {
        for hints in [false, true] {
            let (mut g, mut ai, home) = stranded_founder(2);
            if delegated {
                ai.enable_lane_delegates_production_2();
            }
            if hints {
                ai.enable_hint_runs_the_claims();
            }
            ai.enable_granary_claims_the_bound_queue();
            let target = g
                .player_city_ids(0)
                .into_iter()
                .find(|cid| *cid != home)
                .unwrap();
            ai.plan = Some(recovery_plan(&ai, &g));
            assert!(matches!(ai.preview_live_production(&g, 0, target),
                Some(Item::District { district, .. }) if district == "lavra"));
            assert_eq!(
                recovery_claims(&g),
                0,
                "preview does not mutate the native board"
            );
            ai.take_turn(&mut g, 0);
            assert!(
                recovery_claims(&g) >= 1,
                "delegated={delegated}, hints={hints}"
            );
        }
    }
}

#[test]
fn source_recovery_uses_a_legal_one_citizen_slot() {
    let (mut g, ai, home) = stranded_founder(1);
    g.cities.get_mut(&home).unwrap().pop = 1;
    let plan = recovery_plan(&ai, &g);
    assert!(g.producible_items(0, home).iter().any(|item| matches!(item,
        Item::District { district, .. } if *district == "lavra")));
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert_eq!(recovery_claims(&g), 1);
}

#[test]
fn source_recovery_respects_a_host_refusal() {
    let (mut g, ai, home) = stranded_founder(1);
    let plan = recovery_plan(&ai, &g);
    let sites: Vec<_> = g
        .producible_items(0, home)
        .into_iter()
        .filter(|item| {
            matches!(item,
        Item::District { district, .. } if *district == "lavra")
        })
        .collect();
    assert!(!sites.is_empty());
    for site in sites {
        std::sync::Arc::make_mut(&mut g.blocked_production)
            .entry(home)
            .or_default()
            .insert(Game::production_block_key(&site));
    }
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert_eq!(recovery_claims(&g), 0);
}

#[test]
fn source_recovery_uses_the_host_quoted_fastest_city() {
    let (mut g, ai, home) = stranded_founder(2);
    let fast = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != home)
        .unwrap();
    for (cid, turns) in [(home, 9.0), (fast, 2.0)] {
        let item = g
            .producible_items(0, cid)
            .into_iter()
            .find(|item| {
                matches!(item,
            Item::District { district, .. } if *district == "lavra")
            })
            .unwrap();
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: Some(46.0),
                    turns: Some(turns),
                },
            );
    }
    let plan = recovery_plan(&ai, &g);
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert!(
        matches!(g.cities[&fast].queue.first(), Some(Item::District { district, .. }) if *district == "lavra")
    );
    assert_eq!(
        g.cities[&home].queue.first(),
        Some(&Item::Building {
            building: crate::name!("granary")
        })
    );
}

#[test]
fn source_recovery_can_defer_an_ordinary_project() {
    let (mut g, ai, home) = stranded_founder(1);
    install_test_district(&mut g, home, "campus");
    let project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    assert!(g.can_produce(0, home, &project));
    g.cities.get_mut(&home).unwrap().queue = vec![project];
    let plan = recovery_plan(&ai, &g);
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    assert_eq!(recovery_claims(&g), 1);
}

#[test]
fn source_recovery_does_not_freeze_behind_a_threatened_foundation() {
    let (mut g, ai, _) = stranded_founder(2);
    let plan = recovery_plan(&ai, &g);
    ai.claim_religion_seat_faith_economy(&mut g, 0, &plan);
    let held = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| matches!(g.cities[cid].queue.first(), Some(Item::District { .. })))
        .unwrap();
    let safe = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != held)
        .unwrap();
    let mut threatened = plan;
    threatened.threatened_city = Some(held);
    g.cities.get_mut(&held).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("warrior"),
    }];
    ai.claim_religion_seat_faith_economy(&mut g, 0, &threatened);
    assert_eq!(
        g.cities[&held].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("warrior")
        })
    );
    assert!(
        matches!(g.cities[&safe].queue.first(), Some(Item::District { district, .. }) if *district == "lavra")
    );
}

#[test]
fn apostles_lead_past_two_once_a_temple_stands_against_rival_religions() {
    let (mut g, mut ai, home) = founder(7, VictoryTarget::Religion);
    ai.enable_religion_seat_fields_apostles();
    build_temple(&mut g, home, "temple");

    assert!(
        ai.religion_seat_leads_with_apostles(&g, 0, true, 2, 0, 5),
        "with a Temple and a rival religion, keep building Apostles up to cap"
    );
    assert!(ai.religion_seat_leads_with_apostles(&g, 0, true, 4, 1, 5));
    assert!(
        !ai.religion_seat_leads_with_apostles(&g, 0, true, 5, 1, 5),
        "respect the Apostle cap"
    );

    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert!(
        !frozen.religion_seat_leads_with_apostles(&g, 0, true, 2, 1, 5),
        "frozen rivals keep alternating after two Apostles"
    );

    let mut uncontested = g.clone();
    uncontested.players[1].religion = None;
    assert!(
        !ai.religion_seat_leads_with_apostles(&uncontested, 0, true, 2, 1, 5),
        "without rival religions, Missionaries stay cheaper per charge after two Apostles"
    );
}

#[test]
fn recovery_war_yields_religion_faith_queue_claims_and_reservation() {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    let second = g.found_city_for(0, (6, 15), None);
    let third = g.found_city_for(0, (14, 18), None);
    for cid in [home, second, third] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].faith = 0.0;
    ai.skip_opening_book();
    ai.enable_religion_seat_builds_holy_sites();

    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let shrine = Item::Building {
        building: crate::name!("shrine"),
    };
    assert!(
        !ai.religion_seat_faith_building_reserved(&g, 0, home, &recovery, &shrine),
        "Recovery wars release Shrine/Temple production locks"
    );
    ai.claim_religion_seat_faith_economy(&mut g, 0, &recovery);
    assert!(
        g.cities[&home].queue.is_empty()
            && g.cities[&second].queue.is_empty()
            && g.cities[&third].queue.is_empty(),
        "Recovery wars do not displace production queues with Shrines, Temples, or new Holy Sites"
    );

    // Zero-production Faith buys still fire during Recovery when affordable.
    g.players[0].faith = 5_000.0;
    if g.building_faith_purchase_cost(0, home, "shrine").is_some() {
        ai.claim_religion_seat_faith_economy(&mut g, 0, &recovery);
        assert!(g.cities[&home].buildings.iter().any(|b| b == "shrine"));
    }

    // Frozen rivals keep pre-change behavior.
    let mut frozen_g = g.clone();
    frozen_g.players[0].faith = 0.0;
    frozen_g
        .cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .retain(|b| b != "shrine");
    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert!(frozen.religion_seat_faith_building_reserved(&frozen_g, 0, home, &recovery, &shrine));
}

#[test]
fn religion_strategy_prices_campus_and_iz_backbone_after_two_holy_sites() {
    let (mut g, mut ai, home) = founder(1, VictoryTarget::Religion);
    let second = g.found_city_for(0, (6, 15), None);
    let third = g.found_city_for(0, (14, 18), None);
    for cid in [home, second, third] {
        g.cities.get_mut(&cid).unwrap().pop = 7;
    }
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    ai.skip_opening_book();

    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let campus = g
        .producible_items(0, third)
        .into_iter()
        .find(|item| {
            matches!(item, Item::District { district, .. } if g.district_family(*district) == "campus")
        })
        .expect("campus producible");
    let iz = g
        .producible_items(0, third)
        .into_iter()
        .find(|item| {
            matches!(item, Item::District { district, .. } if g.district_family(*district) == "industrial_zone")
        })
        .expect("industrial zone producible");
    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;

    // With only one Holy Site standing, neither backbone bonus fires yet.
    let counts = ai.counts(&g, 0);
    assert!(
        (ai.production_value(&g, 0, third, &campus, &plan, &counts)
            - frozen.production_value(&g, 0, third, &campus, &plan, &counts))
        .abs()
            < 1e-6
    );
    assert!(
        (ai.production_value(&g, 0, third, &iz, &plan, &counts)
            - frozen.production_value(&g, 0, third, &iz, &plan, &counts))
        .abs()
            < 1e-6
    );

    // Once two Holy Sites stand, Campus (+140 raw) and uncapped IZ (+130 raw)
    // lift above frozen rivals after production-time division.
    install_test_district(&mut g, second, "holy_site");
    let counts = ai.counts(&g, 0);
    let campus_lift = ai.production_value(&g, 0, third, &campus, &plan, &counts)
        - frozen.production_value(&g, 0, third, &campus, &plan, &counts);
    let iz_lift = ai.production_value(&g, 0, third, &iz, &plan, &counts)
        - frozen.production_value(&g, 0, third, &iz, &plan, &counts);
    assert!(
        campus_lift > 1.0,
        "expected positive Campus lift after two Holy Sites, got {campus_lift}"
    );
    assert!(
        iz_lift > 1.0,
        "expected positive IZ lift after two Holy Sites, got {iz_lift}"
    );

    // Once half the empire holds Industrial Zones, the IZ backbone bonus stops asking.
    install_test_district(&mut g, home, "industrial_zone");
    install_test_district(&mut g, second, "industrial_zone");
    let counts = ai.counts(&g, 0);
    let capped_iz_lift = ai.production_value(&g, 0, third, &iz, &plan, &counts)
        - frozen.production_value(&g, 0, third, &iz, &plan, &counts);
    assert!(
        capped_iz_lift.abs() < 1e-6,
        "expected 0 IZ lift once core_capped, got {capped_iz_lift}"
    );
}

#[test]
fn every_gene_is_opt_in() {
    opt_in_off_in_both_controllers("religion-seat-builds-holy-sites", |ai| {
        ai.religion_seat_builds_holy_sites
    });
    opt_in_off_in_both_controllers("religion-seat-presses-the-campaign", |ai| {
        ai.religion_seat_presses_the_campaign
    });
    opt_in_off_in_both_controllers("religion-seat-fields-apostles", |ai| {
        ai.religion_seat_fields_apostles
    });
    opt_in_off_in_both_controllers("religion-seat-takes-the-faith-beliefs", |ai| {
        ai.religion_seat_takes_the_faith_beliefs
    });
}

#[test]
fn large_no_barbarians_board_arms_apostle_corps_and_campaign_with_parity() {
    let mut g = Game::new_full(8, 74, 46, 811_102, 250, 0, false);
    assert!(g.barb_pid.is_none());
    g.players[0].religion = Some("Buddhism".into());
    for pid in 1..8 {
        g.found_city_for(pid, (8 + ((pid - 1) as i32) * 8, 20), None);
    }

    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!ai.religion_seat_fields_apostles);
    assert!(!ai.religion_seat_presses_the_campaign);
    assert!(!ai.religion_seat_builds_holy_sites);
    assert!(
        ai.religion_seat_apostle_cap(&g, 0, true, 2) > 2,
        "large No-Barbarians Religion seat scales Apostle cap beyond 2"
    );
    assert!(
        ai.religion_seat_presses_on(&g, 0),
        "large No-Barbarians Religion seat auto-arms campaign pressing"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.religion_seat_apostle_cap(&g, 0, true, 2), 2);
    assert!(!frozen.religion_seat_presses_on(&g, 0));

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(8);
    assert_eq!(ai.religion_seat_apostle_cap(&with_barbs, 0, true, 2), 2);
    assert!(!ai.religion_seat_presses_on(&with_barbs, 0));
}
