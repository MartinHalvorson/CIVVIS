use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[cfg(any())]
fn science_road_builds_its_eurekas_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("science-road-builds-its-eurekas", |ai| {
        ai.science_road_builds_its_eurekas
    });
}

fn science_ai(enabled: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if enabled {
        ai.enable_science_road_builds_its_eurekas();
    }
    ai
}

/// `techs` known with every prerequisite.
fn know(g: &mut Game, techs: &[&str]) {
    let mut stack: Vec<Name> = techs.iter().map(|tech| Name::new(tech)).collect();
    while let Some(tech) = stack.pop() {
        if g.players[0].techs.insert(tech) {
            stack.extend(g.rules.techs[tech.as_str()].requires.iter().copied());
        }
    }
}

/// The emperor test empire with Apprenticeship researchable, `mines` Mines
/// standing and one Builder of `charges` charges; an owned tile without an
/// improvement where a Mine is legal.
fn mine_board(mines: usize, charges: i32) -> (Game, Pos) {
    let (mut g, cities) =
        crate::ai::commercial_hub::tests::emperor_empire("science-road-mines", 61_128);
    know(&mut g, &["currency", "horseback_riding", "mining"]);
    for tile in g.map.tiles.values_mut() {
        if tile.improvement.as_deref() == Some("mine") {
            tile.improvement = None;
        }
    }
    let owned: Vec<Pos> = g
        .player_city_ids(0)
        .into_iter()
        .flat_map(|cid| g.cities[&cid].owned_tiles.to_vec())
        .filter(|pos| g.city_at(*pos).is_none())
        .collect();
    let mut hills = owned.into_iter().filter(|pos| {
        g.map
            .get(*pos)
            .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
    });
    let mut picked = Vec::new();
    for _ in 0..=mines {
        let pos = hills.next().expect("an owned land tile");
        picked.push(pos);
    }
    for pos in &picked {
        let tile = g.map.tiles.get_mut(pos).unwrap();
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = true;
        tile.improvement = None;
    }
    for pos in &picked[..mines] {
        g.map.tiles.get_mut(pos).unwrap().improvement = Some(name!("mine"));
    }
    let pos = g.cities[&cities[0]].pos;
    let builder = g.spawn_unit("builder", 0, pos);
    g.units.get_mut(&builder).unwrap().charges = charges;
    (g, picked[mines])
}

#[cfg(any())]
fn the_last_mines_of_apprenticeship_earn_the_premium() {
    let (g, site) = mine_board(1, 3);
    let ai = science_ai(true);
    assert!(g.available_techs(0).contains(&name!("apprenticeship")));
    assert!(ai.science_road_tech_near(&g, 0, "apprenticeship"));
    assert!(g
        .valid_improvements(0, site)
        .iter()
        .any(|imp| *imp == "mine"));
    assert_eq!(
        ai.science_road_builder_premium(&g, site, "mine"),
        SCIENCE_ROAD_IMPROVEMENT_PREMIUM
    );
    assert_eq!(ai.science_road_builder_premium(&g, site, "farm"), 0.0);
    assert_eq!(
        science_ai(false).science_road_builder_premium(&g, site, "mine"),
        SCIENCE_ROAD_IMPROVEMENT_PREMIUM,
        "victory-planning Science seat activates road Eureka builder claims"
    );
    assert_eq!(
        AdvancedAi::legacy().science_road_builder_premium(&g, site, "mine"),
        0.0,
        "legacy controller remains an exact no-op"
    );
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_science_road_builds_its_eurekas();
    assert_eq!(culture.science_road_builder_premium(&g, site, "mine"), 0.0);
}

#[cfg(any())]
fn too_few_charges_or_the_boost_in_hand_pays_nothing() {
    let (g, site) = mine_board(1, 1);
    assert_eq!(
        science_ai(true).science_road_builder_premium(&g, site, "mine"),
        0.0,
        "two Mines short, one charge"
    );
    let (mut g, site) = mine_board(1, 3);
    g.players[0].boosted_techs.insert(name!("apprenticeship"));
    assert_eq!(
        science_ai(true).science_road_builder_premium(&g, site, "mine"),
        0.0
    );
    let (mut g, site) = mine_board(1, 3);
    g.players[0].techs.insert(name!("apprenticeship"));
    assert_eq!(
        science_ai(true).science_road_builder_premium(&g, site, "mine"),
        0.0,
        "researched"
    );
}

/// Economics researchable (Scientific Theory and Metal Casting known), a
/// Bank in one city, a Commercial Hub with a Market and no Bank in the capital.
fn bank_board() -> (Game, Vec<u32>) {
    let (mut g, cities) =
        crate::ai::commercial_hub::tests::emperor_empire("science-road-bank", 61_129);
    know(&mut g, &["scientific_theory", "metal_casting"]);
    g.cities
        .get_mut(&cities[1])
        .unwrap()
        .buildings
        .push(name!("bank"));
    crate::game::install_test_district(&mut g, cities[0], "commercial_hub");
    // A Bank needs the Market (`data/buildings.json`).
    g.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(name!("market"));
    g.cities.get_mut(&cities[0]).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cities[0],
        crate::rules::Yields {
            production: 40.0,
            ..Default::default()
        },
    );
    (g, cities)
}

#[cfg(any())]
fn economics_one_bank_short_claims_the_bank() {
    let (mut g, cities) = bank_board();
    let ai = science_ai(true);
    let bank = Item::Building {
        building: name!("bank"),
    };
    assert!(g.available_techs(0).contains(&name!("economics")));
    assert!(g.can_produce(0, cities[0], &bank));
    let plan = ai.assess(&g, 0);
    ai.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(g.cities[&cities[0]].queue.first(), Some(&bank));
    let queued = |g: &Game| {
        g.player_city_ids(0)
            .into_iter()
            .filter(|cid| g.cities[cid].queue.contains(&bank))
            .count()
    };
    assert_eq!(queued(&g), 1);
    // A second pass queues nothing more: the Bank is already coming.
    ai.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(queued(&g), 1);
}

#[cfg(any())]
fn two_banks_short_another_target_or_off_claims_nothing() {
    let (mut g, cities) = bank_board();
    g.cities
        .get_mut(&cities[1])
        .unwrap()
        .buildings
        .retain(|building| *building != "bank");
    let ai = science_ai(true);
    let plan = ai.assess(&g, 0);
    let before = g.cities[&cities[0]].queue.clone();
    ai.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(g.cities[&cities[0]].queue, before, "two short");
    let (mut g, cities) = bank_board();
    let legacy = AdvancedAi::legacy();
    let plan = legacy.assess(&g, 0);
    let before = g.cities[&cities[0]].queue.clone();
    legacy.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(g.cities[&cities[0]].queue, before, "legacy controller off");
    let (mut g, cities) = bank_board();
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_science_road_builds_its_eurekas();
    let plan = culture.assess(&g, 0);
    let before = g.cities[&cities[0]].queue.clone();
    culture.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(g.cities[&cities[0]].queue, before, "Culture target");
}

#[cfg(any())]
fn a_campus_head_is_never_displaced() {
    let (mut g, cities) = bank_board();
    crate::game::install_test_district(&mut g, cities[0], "campus");
    let library = Item::Building {
        building: name!("library"),
    };
    g.cities.get_mut(&cities[0]).unwrap().queue = vec![library.clone()];
    let ai = science_ai(true);
    assert!(!AdvancedAi::science_road_head_may_defer(
        &g, 0, cities[0], &library, false
    ));
    let plan = ai.assess(&g, 0);
    ai.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(g.cities[&cities[0]].queue.first(), Some(&library));
}

#[cfg(any())]
fn post_rocketry_launch_eurekas_price_aluminum_mines_and_protect_spaceport_heads() {
    let (mut g, site) = mine_board(0, 2);
    know(&mut g, &["rocketry", "composites"]);
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.resource = Some(name!("aluminum"));
    tile.improvement = None;

    let active = science_ai(false);
    assert!(
        g.available_techs(0).contains(&name!("nanotechnology")),
        "nanotechnology should be researchable after composites"
    );
    assert_eq!(
        active.science_road_builder_premium(&g, site, "mine"),
        SCIENCE_ROAD_IMPROVEMENT_PREMIUM,
        "post-Rocketry Aluminum Mine earns the launch-era Eureka builder premium"
    );
    assert_eq!(
        AdvancedAi::legacy().science_road_builder_premium(&g, site, "mine"),
        0.0,
        "legacy controller stays unchanged past Rocketry"
    );

    let (g, cities) = bank_board();
    let spaceport_project = Item::Project {
        project: name!("launch_earth_satellite"),
    };
    let coal_power_plant = Item::Building {
        building: name!("coal_power_plant"),
    };
    assert!(!AdvancedAi::science_road_head_may_defer(
        &g,
        0,
        cities[0],
        &spaceport_project,
        false
    ));
    assert!(!AdvancedAi::science_road_head_may_defer(
        &g,
        0,
        cities[0],
        &coal_power_plant,
        false
    ));
}

#[cfg(any())]
fn science_road_eureka_build_holds_against_campus_and_granary_claims() {
    let (mut g, cities) = bank_board();
    let cap = cities[0];
    crate::game::install_test_district(&mut g, cap, "campus");
    g.players[0].techs.insert(name!("pottery"));
    // Start with a Granary present so `claim_campus_building` is actively armed
    // on `cap` (`granary_first` is false).
    if !g.cities[&cap].buildings.contains(&name!("granary")) {
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(name!("granary"));
    }

    let mut ai = science_ai(true);
    ai.enable_campus_building_claims_the_queue();
    ai.enable_granary_claims_the_bound_queue();
    let bank = Item::Building {
        building: name!("bank"),
    };
    let plan = ai.assess(&g, 0);
    ai.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(g.cities[&cap].queue.first(), Some(&bank));
    assert!(
        ai.science_road_build_holds(&g, 0, cap, &plan, &bank),
        "active Science planning seat holds its claimed Eureka build"
    );
    assert!(
        !AdvancedAi::legacy().science_road_build_holds(&g, 0, cap, &plan, &bank),
        "legacy controller stays unchanged"
    );
    let mut frozen = science_ai(true);
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.science_road_build_holds(&g, 0, cap, &plan, &bank),
        "frozen rival chair stays bit-identical"
    );

    // Confirm `claim_campus_building` is armed on `cap`, then verify it leaves
    // the Eureka Bank intact.
    assert!(
        ai.campus_building_claim_item(&g, 0, cap, &plan).is_some(),
        "fixture: Campus building claim must be armed on cap"
    );
    ai.claim_campus_building(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cap].queue.first(),
        Some(&bank),
        "claim_campus_building must not displace a short Science-road Eureka build"
    );

    // Now put `cap` at its housing cap without a Granary so
    // `claim_bound_granaries` is armed, and verify it also leaves the Bank.
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .retain(|b| *b != "granary");
    let housing = g.city_housing(&g.cities[&cap]);
    g.cities.get_mut(&cap).unwrap().pop = (housing.ceil() as i32).max(2);
    assert!(
        ai.bound_granary_item(&g, 0, cap, &plan).is_some(),
        "fixture: bound Granary claim must be armed on cap"
    );
    ai.claim_bound_granaries(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cap].queue.first(),
        Some(&bank),
        "claim_bound_granaries must not displace a short Science-road Eureka build"
    );
}

#[cfg(any())]
fn claim_science_road_builds_skips_paused_district_and_near_done_heads_on_planning_seats() {
    let (mut g, cities) = bank_board();
    let cap = cities[0];
    let second = cities[2];
    let bank = Item::Building {
        building: name!("bank"),
    };
    // Make `second` a valid fallback Bank builder, slightly slower than `cap`.
    crate::game::install_test_district(&mut g, second, "commercial_hub");
    g.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(name!("market"));
    g.cities.get_mut(&second).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        second,
        crate::rules::Yields {
            production: 30.0,
            ..Default::default()
        },
    );

    // Put a 2-turn paused Campus foundation in `cap` (Game 5 p5 t84 Angkor Thom).
    let cap_pos = g.cities[&cap].pos;
    let site = g.cities[&cap]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            *pos != cap_pos
                && g.map.get(*pos).is_some_and(|t| {
                    t.district.is_none()
                        && t.district_foundation.is_none()
                        && t.wonder.is_none()
                        && t.terrain != "water"
                        && t.terrain != "coast"
                        && t.terrain != "ocean"
                        && t.terrain != "mountain"
                })
        })
        .expect("owned buildable tile in capital");
    {
        let tile = g.map.tiles.get_mut(&site).unwrap();
        tile.resource = None;
        tile.improvement = None;
        tile.feature = None;
        tile.district_foundation = Some(crate::world::DistrictFoundation {
            district: name!("campus"),
            cost: 40.0,
        });
    }
    let paused_campus = Item::District {
        district: name!("campus"),
        pos: site,
    };
    g.cities.get_mut(&cap).unwrap().pop = 10;
    {
        let menu = std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(cap)
            .or_default();
        menu.insert(
            Game::production_block_key(&paused_campus),
            crate::game::HostMenuEntry {
                cost: Some(40.0),
                turns: Some(2.0),
            },
        );
        menu.insert(
            Game::production_block_key(&bank),
            crate::game::HostMenuEntry {
                cost: Some(120.0),
                turns: Some(3.0),
            },
        );
    }

    let mut ai = science_ai(true);
    ai.enable_paused_district_finishes();
    ai.enable_near_done_work_finishes();
    assert!(
        ai.paused_district_finish_item(&g, 0, cap).is_some(),
        "fixture: paused district finish must be armed on cap"
    );
    assert!(
        g.can_produce(0, cap, &bank) && g.can_produce(0, second, &bank),
        "fixture: both cap and second must be able to build Bank"
    );

    // Planning seat skips `cap` (leaving its paused district intact) and
    // routes the Eureka Bank to `second` instead of bouncing on `cap`.
    let mut planning_board = g.clone();
    let plan = ai.assess(&planning_board, 0);
    ai.claim_science_road_builds(&mut planning_board, 0, &plan);
    assert_ne!(
        planning_board.cities[&cap].queue.first(),
        Some(&bank),
        "planning seat must not overwrite a city with a 2-turn paused district"
    );
    assert_eq!(
        planning_board.cities[&second].queue.first(),
        Some(&bank),
        "Eureka build should route to the next eligible city"
    );

    // Frozen rival chair preserves legacy behavior bit-identically.
    let mut frozen_board = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_board, 0);
    frozen.claim_science_road_builds(&mut frozen_board, 0, &plan);
    assert_eq!(
        frozen_board.cities[&cap].queue.first(),
        Some(&bank),
        "frozen rival chair stays unchanged"
    );

    // Clear the paused district and host menu, then test a near-done non-urgent head on `cap`.
    g.map.tiles.get_mut(&site).unwrap().district_foundation = None;
    std::sync::Arc::make_mut(&mut g.host_buildable).clear();
    let granary = Item::Building {
        building: name!("granary"),
    };
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .retain(|b| *b != "granary");
    g.cities.get_mut(&cap).unwrap().queue = vec![granary.clone()];
    g.cities.get_mut(&cap).unwrap().production =
        (g.item_cost_for_city(0, cap, &granary) - 10.0).max(1.0);
    let plan = ai.assess(&g, 0);
    assert!(
        ai.near_done_head_holds(&g, 0, cap, &plan, &granary),
        "fixture: near-done Granary must hold on cap"
    );
    ai.claim_science_road_builds(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cap].queue.first(),
        Some(&granary),
        "planning seat spares a near-done head from a non-urgent Eureka building"
    );
    assert_eq!(
        g.cities[&second].queue.first(),
        Some(&bank),
        "Eureka Bank routes cleanly to the second eligible city"
    );
}

#[cfg(any())]
fn pangaea_planning_science_road_skips_naval_eureka_claims_with_frozen_parity() {
    let mut g = Game::new_full(2, 30, 18, 88_123, 250, 0, false);
    g.map_script = crate::setup::MapScript::Pangaea;
    let cap_pos = (10, 8);
    g.map.tiles.get_mut(&cap_pos).unwrap().terrain = crate::name!("grassland");
    g.map.tiles.get_mut(&cap_pos).unwrap().feature = None;
    g.map.tiles.get_mut(&cap_pos).unwrap().hills = true;
    let cap = g.found_city_for(0, cap_pos, None);
    // Ensure a coastal tile beside the capital so Galley is legal, and enough
    // production for the Shipbuilding Eureka quote to sit inside the horizon.
    let nbrs = g.nbrs(cap_pos);
    let sea_pos = nbrs[0];
    g.map.tiles.get_mut(&sea_pos).unwrap().terrain = crate::name!("coast");
    g.map.tiles.get_mut(&sea_pos).unwrap().feature = None;
    g.map.tiles.get_mut(&sea_pos).unwrap().hills = false;
    for &p in &nbrs[1..] {
        let t = g.map.tiles.get_mut(&p).unwrap();
        t.terrain = crate::name!("plains");
        t.hills = true;
        t.feature = None;
        t.improvement = Some(crate::name!("mine"));
    }
    g.cities.get_mut(&cap).unwrap().pop = 5;
    g.players[0].techs.insert(crate::name!("sailing"));
    g.players[0].research = Some("shipbuilding".to_string());
    // Spawn 1 Galley so Shipbuilding's 2-Galley Eureka is 1 short.
    g.spawn_test_unit("galley", 0, sea_pos);
    g.cities.get_mut(&cap).unwrap().queue.clear();
    g.board_written();

    let galley = Item::Unit {
        unit: crate::name!("galley"),
    };
    assert!(
        g.can_produce(0, cap, &galley),
        "fixture: coastal capital can build a Galley"
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_road_builds_its_eurekas();
    let plan = ai.assess(&g, 0);

    let mut live = g.clone();
    ai.claim_science_road_builds(&mut live, 0, &plan);
    assert_ne!(
        live.cities[&cap].queue.first(),
        Some(&galley),
        "planning Pangaea Science seat does not build a Shipbuilding Eureka Galley"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g;
    frozen.claim_science_road_builds(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&cap].queue.first(),
        Some(&galley),
        "frozen rival preserves legacy Galley Eureka claim"
    );
}
