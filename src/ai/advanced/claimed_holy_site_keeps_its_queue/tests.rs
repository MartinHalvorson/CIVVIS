use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::install_test_district;

fn plan(threatened_city: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city,
        desired_cities: 6,
        assessed_turn: 80,
    }
}

/// A founder with three cities, a Holy Site in the first, and an idle second
/// one that has just claimed its own.
fn claimed(keeps: bool) -> (Game, AdvancedAi, u32, Item) {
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
    for pos in [(6, 8), (14, 18), (24, 18)] {
        g.found_city_for(0, pos, None);
    }
    g.found_city_for(1, (40, 8), None);
    let cities = g.player_city_ids(0);
    install_test_district(&mut g, cities[0], "holy_site");
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].techs.insert(crate::name!("astrology"));
    for (index, cid) in cities.iter().enumerate() {
        let city = g.cities.get_mut(cid).unwrap();
        city.pressure.insert("Buddhism".into(), 500.0);
        city.pop = if index == 1 { 4 } else { 1 };
        city.queue.clear();
    }
    g.current = 0;
    g.turn = 80;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_builds_holy_sites();
    if keeps {
        ai.enable_claimed_holy_site_keeps_its_queue();
    }
    ai.religion_seat_claims_a_holy_site(&mut g, 0);
    let item = g.cities[&cities[1]]
        .queue
        .first()
        .cloned()
        .expect("the idle city claims a Holy Site");
    (g, ai, cities[1], item)
}

fn is_holy_site(g: &Game, city: u32) -> bool {
    matches!(g.cities[&city].queue.first(),
        Some(Item::District { district, .. }) if g.district_family(*district) == "holy_site")
}

/// Series 5 Game 7: the governor replaced seven claimed Holy Sites in the turn
/// they were claimed.
#[test]
fn the_governor_leaves_a_claimed_holy_site_in_the_queue() {
    let (mut g, mut ai, city, _) = claimed(false);
    ai.advanced_production(&mut g, 0, &plan(None));
    assert!(!is_holy_site(&g, city), "off: rescoring replaces the claim");

    let (mut g, mut ai, city, _) = claimed(true);
    ai.advanced_production(&mut g, 0, &plan(None));
    assert!(is_holy_site(&g, city), "on: the claim stands");
}

#[test]
fn a_city_in_danger_or_another_seat_is_rescored_as_before() {
    let (mut g, ai, city, item) = claimed(true);
    assert!(ai.claimed_holy_site_holds(&g, 0, city, &plan(None), &item));
    assert!(!ai.claimed_holy_site_holds(&g, 0, city, &plan(Some(city)), &item));
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    assert!(!ai.claimed_holy_site_holds(&g, 0, city, &plan(None), &monument));

    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_religion_seat_builds_holy_sites();
    culture.enable_claimed_holy_site_keeps_its_queue();
    assert!(!culture.claimed_holy_site_holds(&g, 0, city, &plan(None), &item));

    g.cities.get_mut(&city).unwrap().last_attacked = 78;
    assert!(!ai.claimed_holy_site_holds(&g, 0, city, &plan(None), &item));
}

#[test]
fn the_gene_is_an_opt_in() {
    opt_in_off_in_both_controllers("claimed-holy-site-keeps-its-queue", |ai| {
        ai.claimed_holy_site_keeps_its_queue
    });
}
