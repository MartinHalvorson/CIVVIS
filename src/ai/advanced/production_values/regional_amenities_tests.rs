//! Reproduce Adana's content-city Zoo quote in a broadly unhappy empire.

use super::*;
use crate::game::install_test_district;

fn fixture() -> (Game, [u32; 4], StrategicPlan, Item) {
    let mut game = Game::new_full(2, 40, 24, 483_196, 250, 0, false);
    let cities = [(8, 12), (12, 12), (8, 16), (18, 12)]
        .map(|position| game.found_city_for(0, position, None));
    game.current = 0;
    game.turn = 161;
    game.players[0].civics.extend([
        crate::name!("games_recreation"),
        crate::name!("natural_history"),
    ]);
    // Woods and Bonus resources can be cleared for a district by this date.
    game.players[0].techs.extend([
        crate::name!("animal_husbandry"),
        crate::name!("bronze_working"),
        crate::name!("irrigation"),
        crate::name!("masonry"),
        crate::name!("mining"),
        crate::name!("pottery"),
    ]);
    let [host, ..] = cities;
    install_test_district(&mut game, host, "entertainment_complex");
    game.cities
        .get_mut(&host)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    let zoo = Item::Building {
        building: crate::name!("zoo"),
    };
    assert!(game.can_produce(0, host, &zoo));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
    };
    (game, cities, plan, zoo)
}

fn observe(game: &mut Game, cities: [u32; 4], surpluses: [i64; 4]) {
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments).clear();
    for (city, surplus) in cities.into_iter().zip(surpluses) {
        let modeled = game.city_amenity_surplus(&game.cities[&city]);
        std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
            .insert(city, surplus - modeled);
    }
}

#[test]
fn a_content_host_repairs_two_short_cities_without_replacing_other_work() {
    let (mut game, cities, plan, zoo) = fixture();
    let [host, in_range, other, far] = cities;
    observe(&mut game, cities, [0, -2, -2, -1]);
    assert!(AdvancedAi::widespread_amenity_crisis(&game, 0));
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.cities.get_mut(&in_range).unwrap().queue = vec![builder.clone()];

    let mut ai = AdvancedAi::new();
    ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert!(game.cities[&host].queue.is_empty());

    ai.enable_live_bridge_universe();
    ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert_eq!(game.cities[&host].queue.as_slice(), &[zoo]);
    assert_eq!(game.cities[&in_range].queue.as_slice(), &[builder]);
    assert!(game.cities[&other].queue.is_empty());
    assert!(game.cities[&far].queue.is_empty());
}

#[test]
fn a_regional_queue_still_needs_more_than_one_new_short_city_and_a_safe_host() {
    let (mut game, cities, mut plan, _) = fixture();
    let [host, in_range, other, far] = cities;
    observe(&mut game, cities, [0, -2, 0, -2]);
    assert!(AdvancedAi::widespread_amenity_crisis(&game, 0));
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge_universe();
    ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert!(
        game.cities[&host].queue.is_empty(),
        "the far city is outside the radius"
    );

    observe(&mut game, cities, [0, -2, -2, -2]);
    plan.threatened_city = Some(host);
    ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert!(game.cities[&host].queue.is_empty());

    plan.threatened_city = None;
    let position = install_test_district(&mut game, in_range, "entertainment_complex");
    let zoo = crate::name!("zoo");
    game.cities
        .get_mut(&in_range)
        .unwrap()
        .buildings
        .extend([crate::name!("arena"), zoo]);
    // The existing Zoo's district tile, not the city center, covers both.
    assert!(game.wdist(position, game.cities[&other].pos) <= 6);
    observe(&mut game, cities, [0, -2, -2, -2]);
    ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert!(
        game.cities[&host].queue.is_empty(),
        "a standing Zoo does not stack"
    );

    game.cities
        .get_mut(&in_range)
        .unwrap()
        .pillaged_buildings
        .insert(zoo);
    observe(&mut game, cities, [0, -2, -2, -2]);
    assert_eq!(
        game.short_cities_reached_by_regional_amenity(
            &game.cities[&host],
            zoo,
            &[(in_range, 2), (other, 2), (far, 2)],
        ),
        2,
        "a pillaged copy supplies no Amenities",
    );
}

fn foundation_quotes() -> (Game, [u32; 4], StrategicPlan, Item, Item, Item) {
    let (mut game, cities, plan, _) = fixture();
    let [_, slower, faster, _] = cities;
    let district = |cid| {
        game.producible_items(0, cid)
            .into_iter()
            .find(|item| matches!(item, Item::District { district, .. } if *district == "entertainment_complex"))
            .expect("test city has a legal Entertainment Complex site")
    };
    let selected = district(slower);
    let alternative = district(faster);
    let head = Item::Building {
        building: crate::name!("monument"),
    };
    let queue = game.cities.get_mut(&faster).unwrap();
    queue.queue = vec![head.clone()];
    queue.production = 50.0;
    let entry = |turns| crate::game::HostMenuEntry {
        cost: None,
        turns: Some(turns),
    };
    game.host_buildable = std::sync::Arc::new(std::collections::BTreeMap::from([
        (
            slower,
            std::collections::BTreeMap::from([(
                Game::production_block_key(&selected),
                entry(33.0),
            )]),
        ),
        (
            faster,
            std::collections::BTreeMap::from([
                (Game::production_block_key(&alternative), entry(10.0)),
                (Game::production_block_key(&head), entry(1.0)),
            ]),
        ),
    ]));
    (game, cities, plan, selected, alternative, head)
}

#[test]
fn a_paid_head_about_to_finish_can_open_a_much_faster_native_repair() {
    let (game, [_, slow, fast, _], plan, selected, _, head) = foundation_quotes();
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.quicker_native_entertainment_after_queue(
            &game,
            0,
            &plan,
            &[(slow, 1), (fast, 2)],
            (slow, 1, &selected)
        ),
        Some((fast, 11.0, 33.0))
    );
    assert_eq!(game.cities[&fast].queue.as_slice(), &[head]);
    assert!(game.cities[&slow].queue.is_empty());
}

#[test]
fn uncertain_slow_or_unsafe_replacements_do_not_delay_the_repair() {
    let (game, [_, slow, fast, _], plan, selected, alternative, head) = foundation_quotes();
    let ai = AdvancedAi::new();
    let read = |g: &Game, plan: &StrategicPlan| {
        ai.quicker_native_entertainment_after_queue(
            g,
            0,
            plan,
            &[(slow, 1), (fast, 2)],
            (slow, 1, &selected),
        )
    };
    let changed = |item: &Item, turns| {
        let mut game = game.clone();
        std::sync::Arc::make_mut(&mut game.host_buildable)
            .get_mut(&fast)
            .unwrap()
            .get_mut(&Game::production_block_key(item))
            .unwrap()
            .turns = turns;
        game
    };
    assert_eq!(read(&changed(&head, Some(2.0)), &plan), None);
    assert_eq!(read(&changed(&alternative, None), &plan), None);
    assert_eq!(read(&changed(&alternative, Some(17.0)), &plan), None);

    let mut threatened = plan.clone();
    threatened.threatened_city = Some(fast);
    assert_eq!(read(&game, &threatened), None);
    let mut second_head = game.clone();
    second_head
        .cities
        .get_mut(&fast)
        .unwrap()
        .queue
        .push(head.clone());
    assert_eq!(read(&second_head, &plan), None);
    let mut unpaid = game.clone();
    unpaid.cities.get_mut(&fast).unwrap().production = 0.0;
    assert_eq!(read(&unpaid, &plan), None);
    let mut headless = game;
    headless.host_buildable = Default::default();
    assert_eq!(read(&headless, &plan), None);
}

/// `amenity-stages-match-the-shortage`: T11 20261211T000413Z held 13 of 13
/// cities short while one city at a time built the empire's only stage. Four
/// short cities keep two stages underway, and the far city outside the host's
/// Zoo reach opens its own district; the two inside it are left to the Zoo.
#[test]
fn a_wide_shortage_keeps_a_stage_per_three_short_cities() {
    let (mut game, cities, plan, zoo) = fixture();
    let [host, in_range, other, far] = cities;
    observe(&mut game, cities, [-2, -2, -2, -2]);
    assert!(AdvancedAi::widespread_amenity_crisis(&game, 0));
    let host_complex = game.cities[&host]
        .districts
        .iter()
        .find(|(district, _)| game.district_family(**district) == "entertainment_complex")
        .map(|(_, pos)| *pos)
        .unwrap();
    assert!(game.wdist(host_complex, game.cities[&in_range].pos) <= 6);
    assert!(game.wdist(host_complex, game.cities[&other].pos) <= 6);
    assert!(game.wdist(host_complex, game.cities[&far].pos) > 6);
    let opens_complex = |game: &Game, city: u32| {
        matches!(game.cities[&city].queue.as_slice(), [Item::District { district, .. }]
            if game.district_family(*district) == "entertainment_complex")
    };

    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge_universe();
    let mut off = game.clone();
    for _ in 0..3 {
        ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut off, 0, &plan);
    }
    assert_eq!(
        off.cities[&host].queue.as_slice(),
        std::slice::from_ref(&zoo)
    );
    for city in [in_range, other, far] {
        assert!(
            off.cities[&city].queue.is_empty(),
            "off: one stage for the empire"
        );
    }

    ai.enable_amenity_stages_match_the_shortage();
    for _ in 0..3 {
        ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    }
    assert_eq!(game.cities[&host].queue.as_slice(), &[zoo]);
    assert!(opens_complex(&game, far), "{:?}", game.cities[&far].queue);
    assert!(game.cities[&in_range].queue.is_empty());
    assert!(game.cities[&other].queue.is_empty());
}

#[test]
fn pop10_science_empire_preempts_repeatable_crg_for_zoo_before_minus_three() {
    let (mut game, cities, _, zoo) = fixture();
    let [host, in_range, other, _far] = cities;
    for cid in cities {
        game.cities.get_mut(&cid).unwrap().pop = 12;
        game.cities.get_mut(&cid).unwrap().queue = vec![Item::Project {
            project: crate::name!("campus_research_grants"),
        }];
    }
    // Host is content (0), while two Pop-12 neighbors in 6-tile Zoo reach sit
    // at -1 (above the ordinary -3 emergency bar).
    observe(&mut game, cities, [0, -1, -1, 0]);
    let mut ai = AdvancedAi::targeting(super::super::VictoryTarget::Science);
    ai.enable_amenity_project_preemption();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };

    ai.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert_eq!(
        game.cities[&host].queue.first(),
        Some(&zoo),
        "Pop-10+ Science empire pauses repeatable CRG for regional Zoo covering short neighbors"
    );
    assert_eq!(
        game.cities[&in_range].queue.first(),
        Some(&Item::Project {
            project: crate::name!("campus_research_grants")
        }),
        "only one repair reservation is taken"
    );
    assert_eq!(
        game.cities[&other].queue.first(),
        Some(&Item::Project {
            project: crate::name!("campus_research_grants")
        })
    );
}

#[test]
fn pop10_science_empire_renews_missing_luxury_on_amenity_dip() {
    let (mut game, cities, _, _) = fixture();
    game.turn = 120; // 120 % 3 == 0 == pid % 3
    game.record_contact(0, 1);
    game.players[0].gold = 400.0;
    game.players[0].gold_per_turn = 40.0;
    game.players[1].gold = 300.0;
    game.players[1].gold_per_turn = 30.0;
    for cid in cities {
        game.cities.get_mut(&cid).unwrap().pop = 12;
    }
    observe(&mut game, cities, [-1, -1, 0, 0]);

    // Found a city for rival 1 and give it two improved copies of Silk so
    // Quick Deals quotes a luxury buy.
    let rival_city = game
        .player_city_ids(1)
        .into_iter()
        .next()
        .unwrap_or_else(|| {
            let pos = game
                .player_unit_ids(1)
                .into_iter()
                .find_map(|uid| {
                    (game.units[&uid].kind == "settler").then_some(game.units[&uid].pos)
                })
                .unwrap_or((30, 12));
            game.found_city_for(1, pos, None)
        });
    let mut granted = 0usize;
    for pos in game.cities[&rival_city].owned_tiles.clone() {
        if pos == game.cities[&rival_city].pos {
            continue;
        }
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        if !game.rules.is_water(tile) && tile.district.is_none() {
            tile.resource = Some(crate::name!("silk"));
            tile.improvement = Some(crate::name!("plantation"));
            tile.pillaged = false;
            granted += 1;
            if granted >= 2 {
                break;
            }
        }
    }
    game.players[0].techs.insert(crate::name!("irrigation"));
    game.players[1].techs.insert(crate::name!("irrigation"));
    assert_eq!(game.resource_access_count(0, "silk"), 0);
    assert!(game.resource_access_count(1, "silk") >= 2);

    let ai = AdvancedAi::targeting(super::super::VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };
    let cids = game.player_city_ids(0);
    // During an active major war, preserve the defense chest and stand down.
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    ai.renew_science_amenity_luxuries(&mut game, 0, &plan, &cids);
    assert_eq!(
        game.resource_access_count(0, "silk"),
        0,
        "must not drain war treasury for Luxuries during a major war"
    );
    game.at_war.clear();

    ai.renew_science_amenity_luxuries(&mut game, 0, &plan, &cids);
    assert!(
        game.resource_access_count(0, "silk") >= 1,
        "Pop-10+ Science empire should buy missing Luxury when Amenities dip below 0"
    );
    assert!(
        game.players[0].gold >= 180.0,
        "must preserve the per-city treasury reserve (120 + 15*cities)"
    );
}

#[test]
fn every_lane_repairs_midgame_amenities_is_opt_in_and_repairs_non_science_lanes() {
    let (mut game, cities, _, zoo) = fixture();
    let [host, ..] = cities;
    game.cities.get_mut(&host).unwrap().pop = 10;
    // Mild midgame dip (-1..-2, none at -3 severe) where only Pop-10+ midgame
    // repair fires on a content regional host.
    observe(&mut game, cities, [0, -2, -1, 0]);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Diplomacy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
    };

    // Off by default, legacy, and frozen rival chairs do not fire on Diplomacy.
    let mut off = AdvancedAi::targeting(super::super::VictoryTarget::Diplomacy);
    off.enable_amenity_project_preemption();
    off.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert!(
        game.cities[&host].queue.is_empty(),
        "off by default must leave non-Science -1..-2 queues untouched"
    );

    let mut legacy = AdvancedAi::legacy();
    legacy.enable_amenity_project_preemption();
    legacy.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert!(game.cities[&host].queue.is_empty());

    let mut frozen = AdvancedAi::targeting(super::super::VictoryTarget::Diplomacy);
    frozen.enable_amenity_project_preemption();
    frozen.enable_every_lane_repairs_midgame_amenities();
    frozen.set_rival_rules_frozen();
    frozen.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert!(game.cities[&host].queue.is_empty());

    // With the gene on, a peaceful Pop-10+ Diplomacy seat queues the regional
    // Zoo in its content host to repair the two short neighbors before -3.
    let mut on = AdvancedAi::targeting(super::super::VictoryTarget::Diplomacy);
    on.enable_amenity_project_preemption();
    on.enable_every_lane_repairs_midgame_amenities();
    on.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert_eq!(
        game.cities[&host].queue.as_slice(),
        &[zoo],
        "Pop-10+ non-Science planning seat should queue regional Zoo at -1..-2"
    );
}
