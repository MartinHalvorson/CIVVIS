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
