use super::*;

/// Two cities of ours at (12, 10) and (6, 16). The rival's capital at
/// (30, 10) stands behind three wall tiers our Catapult cannot breach (city
/// strength 100); its `town` at (20, 10) has no walls. A Catapult and a
/// Swordsman stand at home, and we are at war.
fn duel() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 48, 24, 4062, 650, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.clear_mirror_cities();
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (12, 10), None);
    g.found_city_for(0, (6, 16), None);
    let capital = g.found_city_for(1, (30, 10), None);
    let town = g.found_city_for(1, (20, 10), None);
    wall_up(&mut g, capital, 100.0);
    g.current = 0;
    g.turn = 120;
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    for kind in ["catapult", "swordsman"] {
        g.spawn_test_unit(kind, 0, (12, 10));
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_breakers_match_the_walls();
    ai.enable_domination_finish_holds_the_front();
    (g, ai, capital, town)
}

/// Three wall tiers at full strength, and an observed city strength.
fn wall_up(g: &mut Game, city: u32, strength: f64) {
    let c = g.cities.get_mut(&city).unwrap();
    for walls in ["walls", "medieval_walls", "renaissance_walls"] {
        c.buildings.push(Name::new(walls));
    }
    let max = g.city_max_wall_hp(&g.cities[&city]);
    assert!(max > 0);
    g.cities.get_mut(&city).unwrap().wall_hp = max;
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(city, strength);
}

#[cfg(any())]
fn the_fixture_is_a_finishing_capital_our_guns_cannot_breach() {
    let (g, ai, capital, town) = duel();
    assert_eq!(ai.domination_finish_front(&g, 0), Some((1, capital)));
    assert!(matches!(
        ai.breakers_matched_to_walls(&g, 0, capital),
        Some(siege_production::BreakerMatch { ask: None, .. })
    ));
    assert!(g.cities[&town].wall_hp <= 0);
}

/// Off, the capital keeps the front; on, the unwalled town takes it.
#[cfg(any())]
fn an_unbreachable_capital_yields_to_the_town_our_guns_can_take() {
    let (g, mut ai, capital, town) = duel();
    let conquest = GrandStrategy::Conquest;
    assert_eq!(
        ai.unbreachable_capital_alternative(&g, 0, capital, None, conquest),
        None,
        "off"
    );
    ai.enable_unbreachable_capital_yields_the_front();
    let (city, reading) = ai
        .unbreachable_capital_alternative(&g, 0, capital, None, conquest)
        .expect("on");
    assert_eq!(city, town);
    assert_eq!(reading.ask, None);
}

/// A walled town our guns can breach is eligible too.
#[cfg(any())]
fn a_walled_town_our_guns_can_breach_takes_the_front() {
    let (mut g, mut ai, capital, town) = duel();
    ai.enable_unbreachable_capital_yields_the_front();
    let c = g.cities.get_mut(&town).unwrap();
    c.buildings.push(Name::new("walls"));
    let max = g.city_max_wall_hp(&g.cities[&town]);
    g.cities.get_mut(&town).unwrap().wall_hp = max;
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(town, 20.0);
    assert!(matches!(
        ai.breakers_matched_to_walls(&g, 0, town),
        Some(siege_production::BreakerMatch { ask: Some(_), .. })
    ));
    assert_eq!(
        ai.unbreachable_capital_alternative(&g, 0, capital, None, GrandStrategy::Conquest)
            .map(|(city, _)| city),
        Some(town)
    );
}

/// Each gate keeps the capital: a capital our guns can breach, a siege that
/// has damaged it or its walls, no breachable town, and peace.
#[cfg(any())]
fn the_capital_keeps_the_front_while_any_gate_fails() {
    for case in ["breachable", "damaged", "walls", "no_town", "peace"] {
        let (mut g, mut ai, capital, town) = duel();
        ai.enable_unbreachable_capital_yields_the_front();
        match case {
            "breachable" => {
                std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(capital, 20.0);
            }
            "damaged" => g.cities.get_mut(&capital).unwrap().hp -= 20,
            "walls" => g.cities.get_mut(&capital).unwrap().wall_hp -= 50,
            "no_town" => wall_up(&mut g, town, 100.0),
            "peace" => {
                g.at_war.clear();
            }
            _ => unreachable!(),
        }
        assert_eq!(
            ai.unbreachable_capital_alternative(&g, 0, capital, None, GrandStrategy::Conquest),
            None,
            "{case}"
        );
    }
}

/// A committed objective among the eligible towns keeps the campaign, so
/// the front does not hop between towns.
#[cfg(any())]
fn the_committed_town_keeps_the_campaign() {
    let (mut g, mut ai, capital, town) = duel();
    ai.enable_unbreachable_capital_yields_the_front();
    let second = g.found_city_for(1, (24, 16), None);
    let conquest = GrandStrategy::Conquest;
    let best = ai
        .unbreachable_capital_alternative(&g, 0, capital, None, conquest)
        .map(|(city, _)| city)
        .unwrap();
    let other = if best == town { second } else { town };
    assert_eq!(
        ai.unbreachable_capital_alternative(&g, 0, capital, Some(other), conquest)
            .map(|(city, _)| city),
        Some(other)
    );
    assert_eq!(
        ai.unbreachable_capital_alternative(&g, 0, capital, Some(capital), conquest)
            .map(|(city, _)| city),
        Some(best),
        "a committed capital is not an alternative"
    );
}

/// Through `assess`: a campaign committed to the capital keeps it with the
/// gene off and moves to the town with it on.
#[cfg(any())]
fn assess_moves_the_campaign_off_the_unbreachable_capital() {
    let aimed = |gene: bool| {
        let (g, mut ai, capital, town) = duel();
        ai.enable_siege_commitment();
        if gene {
            ai.enable_unbreachable_capital_yields_the_front();
        }
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(capital),
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn - 1,
            rush: false,
        });
        let plan = ai.assess(&g, 0);
        (plan.target_player, plan.target_city, capital, town)
    };
    let (player, city, capital, _) = aimed(false);
    assert_eq!((player, city), (Some(1), Some(capital)), "off");
    let (player, city, _, town) = aimed(true);
    assert_eq!((player, city), (Some(1), Some(town)), "on");
}
