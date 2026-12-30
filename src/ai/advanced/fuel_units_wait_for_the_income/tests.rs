use super::super::*;
use super::{FUEL_HEALING_FLOOR, FUEL_RUNWAY_TURNS};
use std::collections::BTreeMap;

/// One city of ours and a rival's, `stock` Oil banked and `income` a turn,
/// every technology to Replaceable Parts and Steel, the gene on, `target`'s
/// seat.
fn fixture(stock: f64, income: f64, target: VictoryTarget) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 40, 24, 380_201, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let city = g.found_city_for(0, (6, 12), None);
    let rival = g.found_city_for(1, (24, 12), None);
    for goal in ["steel", "replaceable_parts", "chemistry", "combustion"] {
        g.players[0].techs.extend(
            g.rules.tech_ancestors[goal]
                .iter()
                .map(|tech| Name::new(tech)),
        );
        g.players[0].techs.insert(Name::new(goal));
    }
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), stock);
    std::sync::Arc::make_mut(&mut g.observed_strategic_income_adjustments)
        .insert(0, BTreeMap::from([(crate::name!("oil"), income)]));
    assert_eq!(g.strategic_resource_rate(0, "oil"), income);
    g.current = 0;
    g.turn = 170;
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_fuel_units_wait_for_the_income();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(rival),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    });
    (g, ai, city)
}

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: Name::new(kind),
    }
}

fn off(ai: &AdvancedAi) -> AdvancedAi {
    let mut off = ai.clone();
    off.disable_fuel_units_wait_for_the_income();
    off
}

fn allows(ai: &AdvancedAi, g: &Game, city: u32, kind: &str) -> bool {
    let plan = ai.plan.clone().unwrap();
    ai.fuel_income_item(g, 0, city, &unit(kind), &plan)
}

#[test]
fn a_tank_waits_while_the_army_already_burns_the_oil_income() {
    // 065335Z: six Oil units on +3 a turn and an empty stockpile.
    let (mut g, ai, city) = fixture(0.0, 3.0, VictoryTarget::Science);
    let pos = g.cities[&city].pos;
    for _ in 0..6 {
        g.spawn_test_unit("infantry", 0, pos);
    }
    for kind in ["tank", "infantry"] {
        assert!(!allows(&ai, &g, city, kind), "{kind}");
        assert!(
            allows(&off(&ai), &g, city, kind),
            "{kind} with the gene off"
        );
    }
    // What burns nothing a turn still trains.
    for kind in ["machine_gun", "at_crew", "warrior"] {
        assert!(allows(&ai, &g, city, kind), "{kind}");
    }
    let plan = ai.plan.clone().unwrap();
    let counts = ai.counts(&g, 0);
    assert_eq!(
        ai.production_value(&g, 0, city, &unit("tank"), &plan, &counts),
        -10_000.0
    );
}

#[test]
fn the_margin_is_ten_turns_of_income_above_the_healing_floor() {
    // Two Infantry on +3: one more is carried with a stock to pay its cost
    // and keep the floor, 2 - 1 + 10 * (3 - 2 - 1) - 1 = 0.
    let (mut g, ai, city) = fixture(2.0, 3.0, VictoryTarget::Culture);
    let pos = g.cities[&city].pos;
    for _ in 0..2 {
        g.spawn_test_unit("infantry", 0, pos);
    }
    let (margin, [stock, income, power, committed]) =
        AdvancedAi::fuel_income_margin(&g, 0, crate::name!("oil"), 1.0, 1.0, Some(city));
    assert_eq!((stock, income, power, committed), (2.0, 3.0, 0.0, 2.0));
    assert_eq!(
        margin,
        2.0 - 1.0 + FUEL_RUNWAY_TURNS * 0.0 - FUEL_HEALING_FLOOR
    );
    assert!(allows(&ai, &g, city, "tank"));
    // One Oil less in the bank and the tank would leave the floor bare.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 1.0);
    assert!(!allows(&ai, &g, city, "tank"));
    // A deep bank carries a deficit through the runway: 25 - 1 + 10 * -1 - 1 = 13.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 25.0);
    g.spawn_test_unit("infantry", 0, pos);
    assert!(allows(&ai, &g, city, "tank"));
}

#[test]
fn the_power_plants_and_other_queues_count_against_the_income() {
    let (mut g, ai, city) = fixture(2.0, 3.0, VictoryTarget::Science);
    assert!(allows(&ai, &g, city, "tank"));
    // Last turn's plants burned all three.
    g.players[0]
        .power_fuel_consumed
        .insert("oil".to_string(), 3.0);
    let (margin, [_, _, power, _]) =
        AdvancedAi::fuel_income_margin(&g, 0, crate::name!("oil"), 1.0, 1.0, Some(city));
    assert_eq!(power, 3.0);
    assert!(margin < 0.0);
    assert!(!allows(&ai, &g, city, "tank"));
    g.players[0].power_fuel_consumed.clear();
    // Another city's queued Tank is committed upkeep too.
    let second = g.found_city_for(0, (10, 18), None);
    for _ in 0..3 {
        g.cities.get_mut(&second).unwrap().queue.push(unit("tank"));
    }
    assert_eq!(
        AdvancedAi::fuel_burn_committed(&g, 0, crate::name!("oil"), Some(city)),
        1.0,
        "only the queue head counts"
    );
    assert_eq!(
        AdvancedAi::fuel_burn_committed(&g, 0, crate::name!("oil"), Some(second)),
        0.0
    );
}

#[test]
fn a_threatened_city_still_trains_its_defender() {
    let (mut g, mut ai, city) = fixture(0.0, 0.0, VictoryTarget::Domination);
    let pos = g.cities[&city].pos;
    g.spawn_test_unit("infantry", 0, pos);
    assert!(!allows(&ai, &g, city, "infantry"));
    ai.plan.as_mut().unwrap().threatened_city = Some(city);
    assert!(allows(&ai, &g, city, "infantry"), "the defence comes first");
    assert!(
        !allows(&ai, &g, city, "battleship"),
        "a ship is no defender"
    );
}

#[test]
fn a_domination_seats_siege_gun_and_a_bomber_are_left_to_their_own_budgets() {
    let (mut g, ai, city) = fixture(0.0, 0.0, VictoryTarget::Domination);
    let pos = g.cities[&city].pos;
    g.spawn_test_unit("infantry", 0, pos);
    assert!(allows(&ai, &g, city, "artillery"));
    let (mut science, sai, scity) = fixture(0.0, 0.0, VictoryTarget::Science);
    let spos = science.cities[&scity].pos;
    science.spawn_test_unit("infantry", 0, spos);
    assert!(!allows(&sai, &science, scity, "artillery"));
    // Bombers burn Aluminum on the air wing's own budget.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 0.0);
    assert!(ai.fuel_income_allows(&g, 0, crate::name!("jet_bomber"), 1.0, 1.0, None));
    assert!(!ai.fuel_income_allows(&g, 0, crate::name!("fighter"), 1.0, 1.0, None));
}

#[test]
fn the_upgrade_into_a_burner_waits_with_the_training() {
    let (mut g, ai, city) = fixture(0.0, 3.0, VictoryTarget::Religion);
    let pos = g.cities[&city].pos;
    for _ in 0..3 {
        g.spawn_test_unit("infantry", 0, pos);
    }
    let line = g.spawn_test_unit("line_infantry", 0, pos);
    assert!(!ai.air_resource_upgrade_preserves_wing(&g, 0, line, crate::name!("infantry"), 1.0));
    assert!(off(&ai).air_resource_upgrade_preserves_wing(
        &g,
        0,
        line,
        crate::name!("infantry"),
        1.0
    ));
}

/// Series 3 Game 5 p5 Khmer t217 Cullen: `production-first` delegated idle
/// queues to `BasicAi::cities` without honoring `fuel-units-wait-for-the-income`,
/// queuing an Oil-burning unit despite a fuel deficit that `advanced_production`
/// immediately displaced at `-10000` on t218. Planning seats hold fuel-starved
/// units out of `delegated_cities` and restore `blocked_production` cleanly;
/// gene-off, frozen rival, and legacy controllers preserve pre-fix parity.
#[test]
fn delegated_cities_obey_fuel_units_wait_for_the_income() {
    let (mut g, mut ai, city) = fixture(20.0, 2.0, VictoryTarget::Science);
    let pos = g.cities[&city].pos;
    for _ in 0..4 {
        g.spawn_test_unit("infantry", 0, pos);
    }
    g.players[0].gold = 50.0;
    g.players[0].gold_per_turn = 100.0;
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("monument"), crate::name!("granary")]);
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    ai.plan = Some(plan.clone());
    let configure = |ctrl: &mut AdvancedAi| {
        ctrl.base.book_pos = 4;
        ctrl.base.w.mil_per_city = 10.0;
        ctrl.base.w.city_target = 1.0;
        ctrl.base.w.settler_stop_turn = 0.0;
        ctrl.base.w.builder_per_city = 0.0;
        ctrl.base.recon_replacement = false;
    };
    configure(&mut ai);

    let burns_fuel = |g: &Game, item: Option<&Item>| -> bool {
        let Some(Item::Unit { unit }) = item else {
            return false;
        };
        g.rules
            .units
            .get(*unit)
            .is_some_and(|spec| spec.requires_resource.is_some() && spec.resource_maintenance > 0.0)
    };

    let mut off_game = g.clone();
    let mut off_ai = off(&ai);
    off_ai.delegated_cities(&mut off_game, 0, &plan);
    let off_pick = off_game.cities[&city].queue.first().cloned();
    assert!(
        burns_fuel(&off_game, off_pick.as_ref()),
        "baseline gene-off delegated_cities picks a fuel burner: {off_pick:?}"
    );

    let mut live_game = g.clone();
    ai.delegated_cities(&mut live_game, 0, &plan);
    let live_pick = live_game.cities[&city].queue.first().cloned();
    assert!(
        !burns_fuel(&live_game, live_pick.as_ref()),
        "planning seat blocks fuel-starved burners in delegated_cities: {live_pick:?}"
    );
    assert!(
        live_game.blocked_production.is_empty(),
        "temporary delegated fuel blocks are restored after the call"
    );

    let mut frozen_game = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    frozen.delegated_cities(&mut frozen_game, 0, &plan);
    assert_eq!(
        frozen_game.cities[&city].queue.first().cloned(),
        off_pick,
        "frozen rival chair preserves pre-fix delegated_cities selection"
    );

    let mut legacy_game = g;
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_fuel_units_wait_for_the_income();
    configure(&mut legacy);
    legacy.delegated_cities(&mut legacy_game, 0, &plan);
    assert_eq!(
        legacy_game.cities[&city].queue.first().cloned(),
        off_pick,
        "legacy controller preserves pre-fix delegated_cities selection"
    );
}

#[test]
fn large_nobarb_blocks_launched_space_gdr_and_caps_multi_city_fuel_burners() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(8, 76, 48, 380_209, 250, 0);
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        let home = g.units[&settler].pos;
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let c1 = g.found_city_for(0, home, None);
        let mut sites: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                (5..=12).contains(&g.wdist(**pos, home)) && !g.rules.is_water(tile)
            })
            .map(|(pos, _)| *pos)
            .collect();
        sites.sort();
        let c2 = g.found_city_for(0, sites[0], None);
        for goal in ["robotics", "rocketry", "nanotechnology", "offworld_mission"] {
            if let Some(anc) = g.rules.tech_ancestors.get(goal) {
                g.players[0]
                    .techs
                    .extend(anc.iter().map(|tech| Name::new(tech)));
            }
            g.players[0].techs.insert(Name::new(goal));
        }
        for cid in [c1, c2] {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 10;
            city.buildings
                .extend([crate::name!("monument"), crate::name!("granary")]);
        }
        // Enough Uranium for exactly ONE GDR (+3/t, stock 5), NOT two (+6/t).
        g.players[0]
            .strategic_resources
            .insert(crate::name!("uranium"), 5.0);
        std::sync::Arc::make_mut(&mut g.observed_strategic_income_adjustments)
            .insert(0, BTreeMap::from([(crate::name!("uranium"), 3.0)]));
        g.current = 0;
        g.turn = 148;
        g.board_written();
        (g, c1, c2)
    };
    let (mut g, c1, c2) = make_board(false);
    let (mut with_barbs, bc1, bc2) = make_board(true);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_fuel_units_wait_for_the_income();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    ai.plan = Some(plan.clone());

    // Pre-launch: one idle city may keep GDR unblocked, the second is blocked
    // so both cities cannot commit 6 Uranium/t against +3/t income in one turn.
    let gdr_key = Game::production_block_key(&unit("giant_death_robot"));
    let mut pre_launch = g.clone();
    let held = ai.reserve_delegated_fuel_production(&mut pre_launch, 0, &plan);
    let blocked_count = [c1, c2]
        .iter()
        .filter(|cid| {
            pre_launch
                .blocked_production
                .get(cid)
                .is_some_and(|keys| keys.contains(&gdr_key))
        })
        .count();
    assert_eq!(
        blocked_count, 1,
        "multi-city fuel budget allows at most one simultaneous GDR on +3 Uranium/t"
    );
    AdvancedAi::restore_delegated_fuel_production(&mut pre_launch, held);

    // Post-Exoplanet launch: peacetime non-Domination cities block GDR entirely.
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let mut launched = g.clone();
    let held = ai.reserve_delegated_fuel_production(&mut launched, 0, &plan);
    let blocked_launched = [c1, c2]
        .iter()
        .filter(|cid| {
            launched
                .blocked_production
                .get(cid)
                .is_some_and(|keys| keys.contains(&gdr_key))
        })
        .count();
    assert_eq!(
        blocked_launched, 2,
        "launched Space Race blocks peacetime GDR in delegated_cities"
    );
    AdvancedAi::restore_delegated_fuel_production(&mut launched, held);

    // Barbarian parity: both cities remain unblocked when single-unit fuel fits.
    with_barbs.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let held = ai.reserve_delegated_fuel_production(&mut with_barbs, 0, &plan);
    let blocked_barbs = [bc1, bc2]
        .iter()
        .filter(|cid| {
            with_barbs
                .blocked_production
                .get(cid)
                .is_some_and(|keys| keys.contains(&gdr_key))
        })
        .count();
    assert_eq!(
        blocked_barbs, 0,
        "Barbarian board preserves pre-fix delegated fuel behavior"
    );
    AdvancedAi::restore_delegated_fuel_production(&mut with_barbs, held);
}
