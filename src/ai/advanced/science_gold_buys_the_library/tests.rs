use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::industrial_zones::tests::producer_empire;
use std::sync::Arc;

fn calm_plan(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: g.turn,
    }
}

fn has(g: &Game, cid: u32, building: &str) -> bool {
    g.cities[&cid]
        .buildings
        .iter()
        .any(|owned| *owned == building)
}

/// `producer_empire`'s six Online cities (Production 40, 34, 28, 22, 16 and
/// 10, ranked), each with a standing Campus and no Library, on a Science
/// seat with the gene on. Gold is set by each test.
fn board() -> (Game, Vec<u32>, AdvancedAi, StrategicPlan) {
    let (mut g, ranked) = producer_empire("SCIENCEGOLDLIBRARY", 61_130, 2);
    for cid in &ranked {
        g.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .retain(|building| *building != "library");
    }
    assert!(g.victory_conditions.science, "fixture: Science victory on");
    // The second major stands as a rival to be at war with.
    g.players[1].alive = true;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_gold_buys_the_library();
    assert_eq!(ai.active_victory_target(&g), Some(VictoryTarget::Science));
    let plan = calm_plan(&g);
    (g, ranked, ai, plan)
}

fn library_price(g: &Game, cid: u32) -> f64 {
    g.building_gold_purchase_cost(0, cid, "library")
        .expect("fixture: a Library is for sale")
}

#[test]
fn ships_off() {
    opt_in_off_in_both_controllers("science-gold-buys-the-library", |ai| {
        ai.science_gold_buys_the_library
    });
}

#[test]
fn the_slowest_citys_library_is_bought_above_the_floor_only_with_the_gene() {
    let (mut g, ranked, ai, plan) = board();
    let slowest = *ranked.last().unwrap();
    let price = library_price(&g, slowest);
    let floor = ai.science_library_gold_floor(&g, 0, &plan);
    assert!(floor >= 0.0);
    g.players[0].gold = floor + price + 10.0;

    let mut off = ai.clone();
    off.disable_science_gold_buys_the_library();
    let mut control = g.clone();
    assert!(!off.science_library_purchase(&mut control, 0, &plan));
    assert!(ranked.iter().all(|cid| !has(&control, *cid, "library")));

    let journal = crate::reasoning::Journal::recording();
    journal.begin_turn(g.turn, 0);
    let mut ai = ai;
    ai.attach_journal(journal.handle());
    assert!(ai.science_library_purchase(&mut g, 0, &plan));
    assert!(has(&g, slowest, "library"), "the city that takes longest");
    assert_eq!(
        ranked
            .iter()
            .filter(|cid| has(&g, **cid, "library"))
            .count(),
        1,
        "one purchase a turn"
    );
    assert!((g.players[0].gold - (floor + 10.0)).abs() < 1e-6);
    let details: Vec<String> = journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .collect();
    assert!(
        details
            .iter()
            .any(|detail| detail.starts_with("science-gold-buys-the-library:")),
        "{details:?}"
    );
}

#[test]
fn the_floor_a_threat_and_another_target_keep_the_gold() {
    let (base, ranked, armed, base_plan) = board();
    let slowest = *ranked.last().unwrap();
    let price = library_price(&base, slowest);
    let floor = armed.science_library_gold_floor(&base, 0, &base_plan);
    // At war with a major the floor keeps one emergency defender too.
    let mut war = base.clone();
    war.at_war.insert((0, 1));
    let defender = armed.science_library_gold_floor(&war, 0, &base_plan) - floor;
    // More than the 10 Gold of slack the cases below leave: at Online the
    // dearest land shooter a fresh empire can buy (a Slinger) is about 70.
    assert!(defender > 10.0, "an emergency defender at war: {defender}");
    for case in [
        "under the floor",
        "threatened city",
        "culture target",
        "attacked",
        "at war",
    ] {
        let mut g = base.clone();
        let mut ai = armed.clone();
        let mut plan = base_plan.clone();
        g.players[0].gold = floor + price + 10.0;
        match case {
            "under the floor" => g.players[0].gold = floor + price - 1.0,
            "threatened city" => plan.threatened_city = Some(ranked[0]),
            "culture target" => ai.victory_target = Some(VictoryTarget::Culture),
            "attacked" => {
                for cid in &ranked {
                    g.cities.get_mut(cid).unwrap().last_attacked = g.turn - 1;
                }
            }
            "at war" => {
                g.at_war.insert((0, 1));
            }
            _ => unreachable!(),
        }
        let gold = g.players[0].gold;
        assert!(!ai.science_library_purchase(&mut g, 0, &plan), "{case}");
        assert!(ranked.iter().all(|cid| !has(&g, *cid, "library")), "{case}");
        assert_eq!(g.players[0].gold, gold, "{case}");
    }
}

#[test]
fn a_library_its_city_finishes_in_two_turns_is_left_to_the_city() {
    let (mut g, ranked, ai, plan) = board();
    g.players[0].gold = 100_000.0;
    // Every city but the fastest has its Library all but paid.
    for cid in &ranked[1..] {
        let item = Item::Building {
            building: crate::name!("library"),
        };
        let cost = g.item_cost_for_city(0, *cid, &item);
        let city = g.cities.get_mut(cid).unwrap();
        city.queue = vec![item];
        city.production = cost - 1.0;
    }
    // The fastest city (40 Production) builds its own within two turns.
    let fastest = ranked[0];
    let item = Item::Building {
        building: crate::name!("library"),
    };
    assert!(
        g.item_cost_for_city(0, fastest, &item) / g.city_yields(fastest).production
            <= SCIENCE_LIBRARY_MIN_TURNS
    );
    assert!(!ai.science_library_purchase(&mut g, 0, &plan));
}

fn quote_library(g: &mut Game, cid: u32, turns: f64) {
    let library = Item::Building {
        building: crate::name!("library"),
    };
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&library),
            crate::game::HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

#[test]
fn a_two_turn_host_quote_keeps_the_gold_even_in_a_slow_city() {
    let (mut g, ranked, ai, plan) = board();
    g.players[0].gold = 1_000.0;
    assert!(ai.science_library_purchase_pick(&g, 0, &plan).is_some());
    for &cid in &ranked {
        quote_library(&mut g, cid, 2.0);
    }
    assert!(!ai.science_library_purchase(&mut g, 0, &plan));
    assert_eq!(g.players[0].gold, 1_000.0);

    // The most productive city now has the longest wait on the live menu.
    quote_library(&mut g, ranked[0], 5.0);
    quote_library(&mut g, ranked[1], 3.0);
    assert!(ai.science_library_purchase(&mut g, 0, &plan));
    assert!(has(&g, ranked[0], "library"));
}

#[test]
fn an_unusable_quote_keeps_the_local_build_estimate() {
    let (mut g, ranked, ai, plan) = board();
    g.players[0].gold = 1_000.0;
    let pick = ai.science_library_purchase_pick(&g, 0, &plan).unwrap();
    assert_eq!(pick.0, *ranked.last().unwrap());
    for turns in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        quote_library(&mut g, pick.0, turns);
        assert_eq!(ai.science_library_purchase_pick(&g, 0, &plan), Some(pick));
    }
}

#[test]
fn the_library_comes_before_the_university() {
    let (mut g, ranked, ai, plan) = board();
    g.players[0].techs.insert(crate::name!("education"));
    // Every city but the fastest already has its Library, so its University
    // is for sale there; the fastest city lacks its Library.
    for cid in &ranked[1..] {
        g.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("library"));
    }
    let fastest = ranked[0];
    // Slow the fastest city so its Library is worth buying.
    let adjustment = Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .get_mut(&fastest)
        .unwrap();
    adjustment.production -= 32.0;
    let university = g
        .building_gold_purchase_cost(0, ranked[1], "university")
        .expect("fixture: a University is for sale");
    g.players[0].gold = ai.science_library_gold_floor(&g, 0, &plan) + university + 10.0;
    assert!(ai.science_library_purchase(&mut g, 0, &plan));
    assert!(has(&g, fastest, "library"), "the Library first");
    assert!(ranked.iter().all(|cid| !has(&g, *cid, "university")));
}

#[test]
fn large_no_barbarians_board_arms_library_gold_purchase_for_science_and_adaptive_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 61_131, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    let cid = g.found_city_for(0, (10, 10), None);
    g.players[0].techs.insert(crate::name!("writing"));
    let campus_pos = g.nbrs((10, 10))[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    let price = library_price(&g, cid);
    let plan = calm_plan(&g);

    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!science.science_gold_buys_the_library);
    let floor = science.science_library_gold_floor(&g, 0, &plan);
    g.players[0].gold = floor + price + 20.0;

    let adaptive = AdvancedAi::new();
    let mut science_plan = plan.clone();
    science_plan.strategy = GrandStrategy::Science;
    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut frozen = science.clone();
    frozen.rival_rules_frozen = true;

    assert!(
        science
            .science_library_purchase_pick(&g, 0, &plan)
            .is_some(),
        "Science seat auto-arms Library gold purchase on large No-Barbarians board"
    );
    assert!(
        adaptive
            .science_library_purchase_pick(&g, 0, &science_plan)
            .is_some(),
        "Adaptive seat pursuing Science auto-arms Library gold purchase on large No-Barbarians board"
    );
    assert!(
        culture
            .science_library_purchase_pick(&g, 0, &plan)
            .is_none(),
        "Culture seat does not buy Campus buildings via science-gold-buys-the-library"
    );
    assert!(
        frozen.science_library_purchase_pick(&g, 0, &plan).is_none(),
        "frozen rival preserves explicit opt-in parity"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        science
            .science_library_purchase_pick(&with_barbs, 0, &plan)
            .is_none(),
        "Barbarian-active board preserves explicit opt-in parity"
    );
}
