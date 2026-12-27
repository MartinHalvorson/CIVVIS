use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// A world of `majors` majors at peace on open grassland: our four cities
/// (the opening band) in the west, each rival's capital in the east with
/// `theirs` warriors, and `ours` of our own warriors at home.
fn board(majors: usize, ours: usize, theirs: usize) -> Game {
    let mut g = Game::new_full(majors, 48, 28, 109_120_501, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    for (col, row) in [(4, 6), (4, 13), (4, 20), (10, 10)] {
        g.found_city_for(0, at(col, row), None);
    }
    g.found_city_for(1, at(26, 12), None);
    if majors > 2 {
        g.found_city_for(2, at(42, 22), None);
        g.record_contact(0, 2);
        for i in 0..theirs {
            g.spawn_test_unit("warrior", 2, at(41 + (i % 3) as i32, 20 + (i / 3) as i32));
        }
    }
    g.record_contact(0, 1);
    g.current = 0;
    g.turn = 80;
    for i in 0..theirs {
        g.spawn_test_unit("warrior", 1, at(25 + (i % 3) as i32, 10 + (i / 3) as i32));
    }
    for i in 0..ours {
        g.spawn_test_unit("warrior", 0, at(6 + (i % 3) as i32, 8 + (i / 3) as i32));
    }
    g
}

/// The live seat's forced pair that grows the city target past four.
fn lane() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_rapid_city_expansion_2();
    ai.enable_expansion_scales_with_difficulty();
    ai.enable_domination_lane_hands_over();
    ai
}

fn ratio(g: &Game) -> f64 {
    g.military_power(0) / g.military_power(1)
}

#[cfg(any())]
fn duel_lead_hands_over_the_lane_is_a_native_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "duel-lead-hands-over-the-lane",
        |ai| ai.duel_lead_hands_over_the_lane,
    );
}

/// T11 052529Z: 1.63x the one rival at t75 with 7 cities, still Expansion.
/// With the gene the lane takes the plan.
#[cfg(any())]
fn a_duel_led_by_a_quarter_hands_over_the_lane_only_with_the_gene() {
    let g = board(2, 6, 4);
    let r = ratio(&g);
    let rival = g.military_power(1);
    assert!(
        r >= DUEL_LEAD_POWER_RATIO && g.military_power(0) <= rival * 1.80 + 20.0,
        "the fixture must sit between the duel bar and the six-player bar: {r}"
    );
    let mut ai = lane();
    let plan = ai.assess(&g, 0);
    assert!(
        plan.desired_cities > super::super::DOMINATION_HANDOVER_CITIES,
        "{plan:?}"
    );
    assert_eq!(
        plan.strategy,
        GrandStrategy::Expansion,
        "off: the six-player bar keeps the lead in Expansion: {plan:?}"
    );
    ai.enable_duel_lead_hands_over_the_lane();
    assert_eq!(
        ai.assess(&g, 0).strategy,
        GrandStrategy::Conquest,
        "on: a quarter's lead over the one rival follows the lane"
    );
}

#[cfg(any())]
fn a_third_major_keeps_the_six_player_bar() {
    let g = board(3, 6, 4);
    let mut ai = lane();
    ai.enable_duel_lead_hands_over_the_lane();
    assert_eq!(ai.assess(&g, 0).strategy, GrandStrategy::Expansion);
}

#[cfg(any())]
fn a_duel_short_of_the_lead_keeps_expanding() {
    let g = board(2, 4, 4);
    assert!(ratio(&g) < DUEL_LEAD_POWER_RATIO, "{}", ratio(&g));
    let mut ai = lane();
    ai.enable_duel_lead_hands_over_the_lane();
    assert_eq!(ai.assess(&g, 0).strategy, GrandStrategy::Expansion);
}

#[cfg(any())]
fn an_unmet_or_unreachable_rival_never_qualifies() {
    let g = board(2, 6, 4);
    let mut ai = lane();
    ai.enable_duel_lead_hands_over_the_lane();
    assert!(ai.duel_lead_hands_over_at(&g, 0, 100.0, 50.0));
    assert!(!ai.duel_lead_hands_over_at(&g, 0, 100.0, 0.0));
    assert!(!ai.duel_lead_hands_over_at(&g, 0, 100.0, f64::INFINITY));
    assert!(!ai.duel_lead_hands_over_at(&g, 0, 100.0, 90.0));
}
