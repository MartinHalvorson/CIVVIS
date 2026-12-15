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
        rush: false,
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
#[cfg(any())]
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
