//! The native holdable-land queue yields only to a funded, quick first University.

use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn university() -> Item {
    Item::Building {
        building: crate::name!("university"),
    }
}

fn quote(g: &mut Game, city: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

fn fixture() -> (AdvancedAi, Game, Vec<u32>, StrategicPlan) {
    let (mut g, cities) = producer_empire("SETTLERUNIVERSITYHANDOFF", 79_92, 1);
    g.players[0].techs.insert(crate::name!("education"));
    let city = cities[0];
    let head = university();
    let slot = g.cities.get_mut(&city).unwrap();
    slot.queue = vec![head.clone()];
    slot.production = 45.0;
    quote(&mut g, city, &head, 6.0);
    quote(&mut g, city, &AdvancedAi::early_settler_item(), 12.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_universities_pass_the_claims();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 11,
        assessed_turn: g.turn,
        rush: false,
    };
    (ai, g, cities, plan)
}

#[cfg(any())]
fn the_first_paid_six_turn_university_holds_only_on_the_science_treatment() {
    let (mut ai, g, cities, plan) = fixture();
    let city = cities[0];
    assert!(AdvancedAi::holdable_land_may_displace(&g, 0, city));
    assert!(ai.science_first_paid_university_holds_settler(&g, 0, city, &plan, &cities));
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_science_universities_pass_the_claims();
    assert!(!culture.science_first_paid_university_holds_settler(&g, 0, city, &plan, &cities));
    ai.disable_science_universities_pass_the_claims();
    assert!(!ai.science_first_paid_university_holds_settler(&g, 0, city, &plan, &cities));
}

#[cfg(any())]
fn finish_work_only_when_it_is_paid_quick_safe_and_faster_than_the_settler() {
    let (ai, original, cities, mut plan) = fixture();
    let city = cities[0];
    let head = university();
    let settler = AdvancedAi::early_settler_item();
    for (item, turns) in [(&head, 9.0), (&settler, 5.0), (&settler, 6.0)] {
        let mut g = original.clone();
        quote(&mut g, city, item, turns);
        assert!(!ai.science_first_paid_university_holds_settler(&g, 0, city, &plan, &cities));
    }
    let mut g = original.clone();
    Arc::make_mut(&mut g.host_buildable).clear();
    assert!(!ai.science_first_paid_university_holds_settler(&g, 0, city, &plan, &cities));
    let mut g = original.clone();
    g.cities.get_mut(&city).unwrap().production = 0.0;
    assert!(!ai.science_first_paid_university_holds_settler(&g, 0, city, &plan, &cities));
    plan.threatened_city = Some(city);
    assert!(!ai.science_first_paid_university_holds_settler(&original, 0, city, &plan, &cities));
}

#[cfg(any())]
fn a_finished_madrasa_releases_other_university_queues() {
    let (ai, mut g, cities, plan) = fixture();
    g.cities
        .get_mut(&cities[1])
        .unwrap()
        .buildings
        .push(crate::name!("madrasa"));
    assert!(!ai.science_first_paid_university_holds_settler(&g, 0, cities[0], &plan, &cities));
}
