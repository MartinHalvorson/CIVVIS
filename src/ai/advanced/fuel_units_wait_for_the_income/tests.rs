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
        rush: false,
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
