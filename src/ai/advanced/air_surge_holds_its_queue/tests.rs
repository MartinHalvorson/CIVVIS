use super::super::{GrandStrategy, StrategicPlan, VictoryTarget};
use super::*;
use crate::ai::advanced::air_surge::{AirSurgePhase, AIR_SURGE_GOAL_TECH};
use crate::name;

#[cfg(any())]
fn air_surge_holds_its_queue_is_a_native_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers("air-surge-holds-its-queue", |ai| {
        ai.air_surge_holds_its_queue
    });
}

/// Two of our cities and the rival's objective, Bombers researched, the
/// Domination lane, and a surge in the arm phase with nothing built. The
/// first city is the fastest and busy with a Builder.
fn fixture(gene: bool) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 936000, 1000, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let first = g.found_city_for(0, (6, 12), None);
    let second = g.found_city_for(0, (12, 12), None);
    let target = g.found_city_for(1, (20, 12), None);
    let first_pos = g.cities[&first].pos;
    for pos in g.wdisk(first_pos, 3) {
        if g.wdist(pos, first_pos) < 2 {
            continue;
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = name!("plains");
            tile.hills = true;
            tile.improvement = Some(name!("mine"));
        }
    }
    g.cities.get_mut(&first).unwrap().pop = 12;
    g.cities.get_mut(&second).unwrap().pop = 1;
    let ancestors = g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH].clone();
    for tech in ancestors {
        g.players[0].techs.insert(Name::new(&tech));
    }
    g.players[0].techs.insert(Name::new(AIR_SURGE_GOAL_TECH));
    g.players[0]
        .strategic_resources
        .insert(name!("aluminum"), 400.0);
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = 100.0;
    g.players[0].met.insert(1);
    g.at_war.clear();
    g.turn = 150;
    g.current = 0;
    g.cities.get_mut(&first).unwrap().queue = vec![builder()];
    g.cities.get_mut(&second).unwrap().queue = vec![builder()];
    let mut ai = AdvancedAi::new();
    ai.enable_air_surge_2();
    if gene {
        ai.enable_air_surge_holds_its_queue();
    }
    ai.victory_target = Some(VictoryTarget::Domination);
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: target,
        objective_pos: g.cities[&target].pos,
        body_unit: name!("musketman"),
        body_is_cavalry: false,
        opened_at_war: false,
        phase: AirSurgePhase::Arm,
        appointed_turn: 140,
        tech_turn: Some(150),
        declared_turn: None,
        last_reviewed_turn: 150,
        recovery_assessments: 0,
    });
    ai.air_surge_status = ai.air_surge_status(&g, 0, ai.air_surge_plan.as_ref().unwrap());
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: 150,
        rush: false,
    };
    (g, ai, plan, first, second)
}

fn builder() -> Item {
    Item::Unit {
        unit: name!("builder"),
    }
}

fn is_field(g: &Game, item: Option<&Item>) -> bool {
    matches!(item, Some(Item::District { district, .. }) if g.district_family(*district) == name!("aerodrome"))
}

/// The surge switches the fastest city to its airfield, then a later claim
/// in the same pass takes the head back for a Builder.
fn surge_then_claim(g: &mut Game, ai: &mut AdvancedAi, city: u32) {
    assert!(ai.air_surge_production(g, 0));
    assert!(
        is_field(g, g.cities[&city].queue.first()),
        "precondition: the surge switched the fastest city to its airfield"
    );
    g.apply(
        0,
        &Action::Produce {
            city,
            item: builder(),
        },
    )
    .expect("the claim takes the head");
}

#[cfg(any())]
fn a_claimed_airfield_goes_back_to_the_head() {
    // Off: the claim keeps the head and the field goes unpaid (the live thrash).
    let (mut g, mut ai, plan, first, _) = fixture(false);
    surge_then_claim(&mut g, &mut ai, first);
    ai.claim_air_surge_holds_its_queue(&mut g, 0, &plan);
    assert_eq!(g.cities[&first].queue.first(), Some(&builder()));

    // On: the field is back at the head after the claims.
    let (mut g, mut ai, plan, first, _) = fixture(true);
    surge_then_claim(&mut g, &mut ai, first);
    ai.claim_air_surge_holds_its_queue(&mut g, 0, &plan);
    assert!(is_field(&g, g.cities[&first].queue.first()));
    assert_eq!(ai.air_surge_status.aerodromes_committed, 1);

    // The next turn's claim is undone again: the hold is sticky.
    g.apply(
        0,
        &Action::Produce {
            city: first,
            item: builder(),
        },
    )
    .unwrap();
    ai.claim_air_surge_holds_its_queue(&mut g, 0, &plan);
    assert!(is_field(&g, g.cities[&first].queue.first()));
}

#[cfg(any())]
fn a_threatened_city_keeps_its_claim() {
    let (mut g, mut ai, mut plan, first, _) = fixture(true);
    surge_then_claim(&mut g, &mut ai, first);
    plan.threatened_city = Some(first);
    ai.claim_air_surge_holds_its_queue(&mut g, 0, &plan);
    assert_eq!(g.cities[&first].queue.first(), Some(&builder()));
}

#[cfg(any())]
fn a_field_committed_elsewhere_releases_the_hold() {
    let (mut g, mut ai, plan, first, second) = fixture(true);
    surge_then_claim(&mut g, &mut ai, first);
    let other = g
        .producible_items(0, second)
        .into_iter()
        .find(|item| is_field(&g, Some(item)))
        .expect("the second city can place a field");
    g.apply(
        0,
        &Action::Produce {
            city: second,
            item: other,
        },
    )
    .unwrap();
    ai.claim_air_surge_holds_its_queue(&mut g, 0, &plan);
    assert_eq!(g.cities[&first].queue.first(), Some(&builder()));
    assert!(ai.air_surge_held_head.is_none());
}

#[cfg(any())]
fn a_stood_down_surge_drops_the_record() {
    let (mut g, mut ai, plan, first, _) = fixture(true);
    surge_then_claim(&mut g, &mut ai, first);
    ai.air_surge_plan = None;
    ai.claim_air_surge_holds_its_queue(&mut g, 0, &plan);
    assert_eq!(g.cities[&first].queue.first(), Some(&builder()));
    assert!(ai.air_surge_held_head.is_none());
}
