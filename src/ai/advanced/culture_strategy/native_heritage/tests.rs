use super::*;
use crate::ai::GrandStrategy;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::collections::BTreeMap;
use std::sync::Arc;

fn board() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(3, 30, 20, 79_212, 250, 0, false);
    let home = g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (14, 12), None);
    g.current = 0;
    g.game_speed = GameSpeed::Online;
    g.world_era = 6;
    g.turn = 153;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.victory_conditions.science = true;
    g.victory_conditions.culture = true;
    g.observed_great_work_housing = Some(Arc::new(BTreeMap::from([(
        home,
        BTreeMap::from([("art".into(), 3), ("artifact".into(), 3)]),
    )])));
    g.observed_yield_adjustments = Arc::new(BTreeMap::from([(
        0,
        Yields {
            culture: 199.0,
            ..Yields::default()
        },
    )]));
    g.players[0].government = Some("democracy".into());
    g.players[0].civics = g
        .rules
        .civics
        .keys()
        .copied()
        .filter(|civic| {
            !matches!(
                civic.as_str(),
                "cultural_heritage" | "professional_sports" | "space_race"
            )
        })
        .collect();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, AdvancedAi::targeting(VictoryTarget::Culture), plan)
}

fn goal(ai: &AdvancedAi, g: &Game, plan: &StrategicPlan) -> Option<&'static str> {
    ai.native_heritage_civic(g, 0, plan, &g.available_civics(0))
}

#[cfg(any())]
fn native_heritage_names_the_card_or_its_single_legal_prerequisite() {
    let (mut g, ai, plan) = board();
    assert_eq!(goal(&ai, &g, &plan), Some("cultural_heritage"));
    let mut pick = g.clone();
    ai.advanced_research(&mut pick, 0, &plan);
    assert_eq!(pick.players[0].civic.as_deref(), Some("cultural_heritage"));
    g.players[0].civics.remove(&crate::name!("conservation"));
    assert_eq!(goal(&ai, &g, &plan), Some("conservation"));
    g.players[0].civics.remove(&crate::name!("natural_history"));
    assert_eq!(goal(&ai, &g, &plan), None);
}

#[cfg(any())]
fn native_heritage_needs_confirmed_museum_inventory_slots_and_no_existing_civic() {
    let (g, ai, plan) = board();
    let mut no_observation = g.clone();
    no_observation.observed_great_work_housing = None;
    let mut writings = g.clone();
    let city = g.player_city_ids(0)[0];
    writings.observed_great_work_housing = Some(Arc::new(BTreeMap::from([(
        city,
        BTreeMap::from([("writing".into(), 6), ("art".into(), 2)]),
    )])));
    let mut thin_government = g.clone();
    thin_government.players[0].government = Some("monarchy".into());
    let mut cold_war_first = g.clone();
    cold_war_first.players[0]
        .civics
        .remove(&crate::name!("cold_war"));
    let mut underway = g.clone();
    underway.players[0].civic = Some("professional_sports".into());
    for hold in [
        no_observation,
        writings,
        thin_government,
        cold_war_first,
        underway,
    ] {
        assert_eq!(goal(&ai, &hold, &plan), None);
    }
    let other_target = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(goal(&other_target, &g, &plan), None);
}

#[cfg(any())]
fn native_heritage_keeps_defense_and_a_rival_match_point_ahead_of_tourism() {
    let (g, ai, mut plan) = board();
    plan.threatened_city = g.player_city_ids(0).first().copied();
    assert_eq!(goal(&ai, &g, &plan), None);
    plan.threatened_city = None;
    let mut war = g.clone();
    war.at_war.insert((0, 1));
    assert_eq!(goal(&ai, &war, &plan), None);
    let mut slow = g.clone();
    slow.observed_yield_adjustments = Arc::new(BTreeMap::new());
    assert_eq!(goal(&ai, &slow, &plan), None);
    let mut match_point = g;
    match_point.players[1]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let stats = Arc::make_mut(&mut match_point.observed_public_empire_stats)
        .entry(1)
        .or_default();
    stats.science_victory_points = Some(22.0);
    stats.science_victory_points_needed = Some(25.0);
    stats.science_victory_points_per_turn = Some(2.0);
    assert_eq!(goal(&ai, &match_point, &plan), None);
}
