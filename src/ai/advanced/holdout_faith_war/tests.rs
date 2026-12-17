use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::sync::Arc;

const FAITH: &str = "Orthodoxy";

/// Seat 1 founded Orthodoxy and it holds seats 2 and 3; of our three cities
/// one follows it, so our majority is still out: we are its last holdout.
/// We are at war with seat 1 and out-gunned (100 against 300), which is the
/// shipped "outmatched" peace offer.
fn holdout_at_war() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(4, 40, 24, 581144, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let following = g.found_city_for(0, (2, 8), None);
    g.found_city_for(0, (7, 8), None);
    g.found_city_for(0, (12, 8), None);
    g.found_city_for(1, (33, 8), None);
    g.found_city_for(2, (18, 8), None);
    g.found_city_for(3, (28, 8), None);
    g.players[1].religion = Some(FAITH.into());
    for pid in [1, 2, 3] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(pid, FAITH.into());
    }
    let city = g.cities.get_mut(&following).unwrap();
    city.atheist_pressure = 0.0;
    city.pressure.insert(FAITH.into(), 100.0);
    for rival in 1..4 {
        g.record_contact(0, rival);
    }
    g.at_war.clear();
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.current = 0;
    g.turn = 114;
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 100.0), (1, 300.0)]);
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    assert!(AdvancedAi::we_are_the_last_holdout(&g, 0, 1));
    assert!(!g.civ_follows_religion(0, FAITH));
    (g, ai, plan, following)
}

fn propose_peace_from_the_founder(g: &mut Game) {
    g.current = 1;
    g.apply(
        1,
        &Action::ProposeDeal {
            player: 0,
            give_gold: 0.0,
            request_gold: 0.0,
            open_borders: false,
            friendship: false,
            peace: true,
            alliance: None,
        },
    )
    .unwrap();
    g.current = 0;
    assert!(g
        .pending_deals
        .iter()
        .any(|deal| deal.peace && deal.to == 0));
}

/// Off, the out-gunned seat accepts the founder's peace.
#[test]
fn off_the_founders_peace_offer_is_accepted() {
    let (mut g, mut ai, plan, _) = holdout_at_war();
    propose_peace_from_the_founder(&mut g);
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(!g.is_at_war(0, 1), "off: the founder's peace is taken");
}

/// 034356Z's shape for version two: we are the last holdout at match point
/// (the founder holds three of four majors, 75%) and no city of ours follows
/// or is converting.
fn match_point_no_convert() -> (Game, AdvancedAi, StrategicPlan) {
    let (mut g, ai, plan, following) = holdout_at_war();
    let city = g.cities.get_mut(&following).unwrap();
    city.pressure.clear();
    city.atheist_pressure = 50.0;
    assert_eq!(AdvancedAi::our_cities_on_the_faith(&g, 0, FAITH), 0);
    (g, ai, plan)
}
