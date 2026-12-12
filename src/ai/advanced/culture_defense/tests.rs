use super::*;
use crate::ai::advanced::GrandStrategy;
use crate::game::Item;

fn board() -> (Game, u32, StrategicPlan) {
    board_with_majors(2)
}

fn board_with_majors(majors: usize) -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(
        majors,
        24,
        16,
        crate::rng::fixture_seed("CULTURERESERVE", 91_821),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    for unit in g.player_unit_ids(1) {
        g.remove_unit(unit);
    }
    for position in g.nbrs(g.cities[&cid].pos) {
        let tile = g.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
    }
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 5.0;
    let site = g.nbrs(g.cities[&cid].pos)[0];
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 7;
    city.queue.clear();
    city.districts.insert(crate::name!("campus"), site);
    std::sync::Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        crate::rules::Yields {
            culture: 100.0,
            ..Default::default()
        },
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, cid, plan)
}

fn queued_theater(g: &Game, cid: u32) -> bool {
    matches!(g.cities[&cid].queue.first(), Some(Item::District { district, .. })
        if g.district_family(*district) == "theater_square")
}

fn two_sides_ahead() -> (Game, u32, StrategicPlan) {
    let (mut g, cid, plan) = board_with_majors(3);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    for (pid, count) in [29, 40, 70].into_iter().enumerate() {
        std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(pid)
            .or_default()
            .domestic_tourists = Some(count);
    }
    (g, cid, plan)
}

#[test]
fn only_two_known_living_opposing_sides_beyond_the_margin_release_the_queue() {
    let (g, _, _) = two_sides_ahead();
    assert!(!AdvancedAi::can_raise_culture_target(&g, 0));
    let mut near = g.clone();
    std::sync::Arc::make_mut(&mut near.observed_public_empire_stats)
        .get_mut(&0)
        .unwrap()
        .domestic_tourists = Some(30);
    assert!(AdvancedAi::can_raise_culture_target(&near, 0));
    let mut unknown = g.clone();
    unknown.players[0].met.remove(&2);
    assert!(AdvancedAi::can_raise_culture_target(&unknown, 0));
    let mut dead = g.clone();
    dead.players[2].alive = false;
    assert!(AdvancedAi::can_raise_culture_target(&dead, 0));
    let mut minor = g.clone();
    minor.players[2].is_minor = true;
    assert!(AdvancedAi::can_raise_culture_target(&minor, 0));
    let mut team = g.clone();
    team.players[1].team = Some(1);
    team.players[2].team = Some(1);
    assert!(AdvancedAi::can_raise_culture_target(&team, 0));
    team.players[1].team = None;
    team.players[0].team = Some(1);
    assert!(AdvancedAi::can_raise_culture_target(&team, 0));
    team.victory_conditions.culture = false;
    assert!(!AdvancedAi::can_raise_culture_target(&team, 0));
}

#[test]
fn version_two_releases_only_a_new_defensive_theater() {
    let (g, cid, mut plan) = two_sides_ahead();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.base.w.city_target = 1.0;
    ai.enable_culture_defense_theater();
    let mut first = g.clone();
    ai.reserve_culture_defense_theater(&mut first, 0, &plan);
    assert!(queued_theater(&first, cid), "version one keeps the claim");

    // Live play can force both, while a tournament deals only one.
    ai.enable_culture_defense_theater_2();
    let mut both = g.clone();
    ai.reserve_culture_defense_theater(&mut both, 0, &plan);
    assert!(both.cities[&cid].queue.is_empty());
    ai.disable_culture_defense_theater();
    let mut second = g.clone();
    ai.reserve_culture_defense_theater(&mut second, 0, &plan);
    assert!(second.cities[&cid].queue.is_empty());

    let item = first.cities[&cid].queue[0].clone();
    assert!(first.pause_city_production(cid));
    ai.reserve_culture_defense_theater(&mut first, 0, &plan);
    assert!(queued_theater(&first, cid), "the slot is already spent");
    let mut paid = g.clone();
    paid.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&item), 8.0);
    ai.reserve_culture_defense_theater(&mut paid, 0, &plan);
    assert!(queued_theater(&paid, cid), "resume recorded work");

    let mut lab = g.clone();
    lab.players[0].techs.insert(crate::name!("writing"));
    ai.enable_campus_buildings_first();
    ai.reserve_culture_defense_theater(&mut lab, 0, &plan);
    assert!(matches!(
        lab.cities[&cid].queue.first(),
        Some(Item::Building { building }) if building == "library"
    ));
    ai.disable_campus_buildings_first();
    let mut culture = g.clone();
    ai.victory_target = Some(VictoryTarget::Culture);
    ai.reserve_culture_defense_theater(&mut culture, 0, &plan);
    assert!(queued_theater(&culture, cid), "the assigned Culture lane");
    ai.victory_target = None;
    plan.strategy = GrandStrategy::Culture;
    let mut adaptive = g;
    ai.reserve_culture_defense_theater(&mut adaptive, 0, &plan);
    assert!(queued_theater(&adaptive, cid), "the adaptive Culture plan");
}

#[test]
fn a_pillaged_campus_does_not_qualify_for_the_extra_theater() {
    let (mut g, cid, plan) = board();
    let campus = *g.cities[&cid]
        .districts
        .get(crate::name!("campus"))
        .unwrap();
    let mut ai = AdvancedAi::new();
    ai.base.w.city_target = 1.0;
    ai.enable_culture_defense_theater_2();

    g.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert!(BasicAi::culture_defense_theater_item(&g, 0, cid, 1).is_none());
    ai.reserve_culture_defense_theater(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());

    g.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    assert!(BasicAi::culture_defense_theater_item(&g, 0, cid, 1).is_some());
    ai.reserve_culture_defense_theater(&mut g, 0, &plan);
    assert!(
        queued_theater(&g, cid),
        "the culture defense returns after repair"
    );
}

/// The reservation claims the idle Campus city while Culture trails, and
/// leaves it alone while the gene is off, the empire is in economic recovery,
/// the city has no Campus yet, or the city is due a Settler.
#[test]
fn a_trailing_empire_reserves_a_theater_ahead_of_the_delegated_governor() {
    let (mut g, cid, plan) = board();
    let mut ai = AdvancedAi::new();
    let mut off = g.clone();
    ai.reserve_culture_defense_theater(&mut off, 0, &plan);
    assert!(off.cities[&cid].queue.is_empty(), "off by default");

    ai.enable_culture_defense_theater();
    let mut broke = g.clone();
    broke.players[0].gold = 10.0;
    broke.players[0].gold_per_turn = -6.0;
    ai.reserve_culture_defense_theater(&mut broke, 0, &plan);
    assert!(
        broke.cities[&cid].queue.is_empty(),
        "economic recovery holds it"
    );

    let mut due = g.clone();
    ai.reserve_culture_defense_theater(&mut due, 0, &plan);
    assert!(
        due.cities[&cid].queue.is_empty(),
        "a city due a Settler keeps it"
    );
    // At its city target the empire sends no Settler.
    ai.base.w.city_target = 1.0;

    let mut no_campus = g.clone();
    no_campus
        .cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .remove(crate::name!("campus"));
    ai.reserve_culture_defense_theater(&mut no_campus, 0, &plan);
    assert!(
        no_campus.cities[&cid].queue.is_empty(),
        "never the first district"
    );

    ai.reserve_culture_defense_theater(&mut g, 0, &plan);
    assert!(queued_theater(&g, cid), "queue: {:?}", g.cities[&cid].queue);
}

/// Version 2: a city at its housing whose next housing is a Granary is left
/// to the governor's housing reserve; with the Granary standing, or under
/// version 1, the reservation claims it.
#[test]
fn version_two_leaves_a_housing_bound_city_its_granary() {
    let (mut g, cid, plan) = board();
    g.players[0].techs.insert(crate::name!("pottery"));
    // The board's pop 7 already stands at or above its housing.
    assert!(g.cities[&cid].pop as f64 + 1.0 >= g.city_housing(&g.cities[&cid]));
    assert!(matches!(
        crate::ai::BasicAi::housing_reserve_item(&g, 0, cid),
        Some(Item::Building { building }) if building == "granary"
    ));
    let mut ai = AdvancedAi::new();
    ai.base.w.city_target = 1.0;

    ai.enable_culture_defense_theater();
    let mut v1 = g.clone();
    ai.reserve_culture_defense_theater(&mut v1, 0, &plan);
    assert!(
        queued_theater(&v1, cid),
        "version 1 claims it: {:?}",
        v1.cities[&cid].queue
    );

    ai.disable_culture_defense_theater();
    ai.enable_culture_defense_theater_2();
    assert!(
        ai.base.culture_defense_theater,
        "version 2 keeps the governor's step"
    );
    let mut v2 = g.clone();
    ai.reserve_culture_defense_theater(&mut v2, 0, &plan);
    assert!(
        v2.cities[&cid].queue.is_empty(),
        "the Granary first: {:?}",
        v2.cities[&cid].queue
    );

    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    ai.reserve_culture_defense_theater(&mut g, 0, &plan);
    assert!(
        queued_theater(&g, cid),
        "with its Granary it is claimed: {:?}",
        g.cities[&cid].queue
    );

    ai.disable_culture_defense_theater_2();
    assert!(!ai.base.culture_defense_theater);
}

#[test]
fn campus_buildings_first_is_a_native_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "campus-buildings-first",
        |ai| ai.campus_buildings_first,
    );
    let mut ai = AdvancedAi::new();
    assert!(!ai.base.campus_buildings_first);
    ai.enable_campus_buildings_first();
    assert!(
        ai.base.campus_buildings_first,
        "the delegated governor's step reads it"
    );
    ai.disable_campus_buildings_first();
    assert!(!ai.base.campus_buildings_first);
}

/// `campus-buildings-first`: the claimed city builds its Library in the
/// Theater's slot; with the Library standing and no University to build,
/// the Theater as before. Without the gene, the Theater.
#[test]
fn the_reserved_city_builds_its_campus_building_before_the_theater() {
    let (mut g, cid, plan) = board();
    g.players[0].techs.insert(crate::name!("writing"));
    let mut ai = AdvancedAi::new();
    ai.base.w.city_target = 1.0;
    ai.enable_culture_defense_theater_2();

    let mut off = g.clone();
    ai.reserve_culture_defense_theater(&mut off, 0, &plan);
    assert!(
        queued_theater(&off, cid),
        "without the gene: {:?}",
        off.cities[&cid].queue
    );

    ai.enable_campus_buildings_first();
    let mut on = g.clone();
    ai.reserve_culture_defense_theater(&mut on, 0, &plan);
    assert_eq!(
        on.cities[&cid].queue.first(),
        Some(&Item::Building {
            building: crate::name!("library")
        }),
        "the Library takes the Theater's slot"
    );

    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    assert_eq!(crate::ai::BasicAi::campus_building_item(&g, 0, cid), None);
    ai.reserve_culture_defense_theater(&mut g, 0, &plan);
    assert!(
        queued_theater(&g, cid),
        "nothing left to build first: {:?}",
        g.cities[&cid].queue
    );
}
