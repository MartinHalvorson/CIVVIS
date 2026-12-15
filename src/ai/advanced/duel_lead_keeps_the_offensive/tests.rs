use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// A world of `majors` majors on open grassland: our capital at the west
/// edge, the rival's in the east, at war, with `raiders` of the rival's
/// robots beside our capital and `ours` of our own far from it.
fn duel(majors: usize, raiders: usize, ours: usize) -> Game {
    let mut g = Game::new_full(majors, 40, 24, 109_120_500, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    g.found_city_for(0, at(4, 8), None);
    g.found_city_for(1, at(30, 8), None);
    if majors > 2 {
        g.found_city_for(2, at(30, 20), None);
        g.record_contact(0, 2);
    }
    g.current = 0;
    g.turn = 120;
    g.at_war.insert((0, 1));
    g.record_contact(0, 1);
    for row in 0..raiders {
        g.spawn_test_unit("giant_death_robot", 1, at(5, 7 + row as i32));
    }
    for row in 0..ours {
        g.spawn_test_unit("giant_death_robot", 0, at(20, 14 + row as i32));
    }
    g
}

fn deficit_ai() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_recovery_needs_the_deficit();
    ai
}

/// T11 duel 230639Z: a threatened city at 1.4-2x the one rival's power put
/// the war into Recovery for 100 turns. With the gene it stays out.
#[cfg(any())]
fn a_duel_led_by_a_quarter_stays_out_of_recovery_under_the_gene() {
    let g = duel(2, 2, 3);
    let ratio = g.military_power(0) / g.military_power(1);
    assert!(
        (DUEL_LEAD_POWER_RATIO..RECOVERY_THREAT_POWER_RATIO).contains(&ratio),
        "{ratio}"
    );
    let mut ai = deficit_ai();
    assert_eq!(
        ai.assess(&g, 0).strategy,
        GrandStrategy::Recovery,
        "off: the threatened city"
    );
    ai.enable_duel_lead_keeps_the_offensive();
    let plan = ai.assess(&g, 0);
    assert_ne!(plan.strategy, GrandStrategy::Recovery);
    assert!(
        plan.threatened_city.is_some(),
        "the threat is still on the plan for the Defend rows"
    );
}

/// Below the ratio the shipped Recovery is untouched.
#[cfg(any())]
fn a_duel_without_the_lead_still_recovers() {
    let g = duel(2, 3, 3);
    assert!(g.military_power(0) < DUEL_LEAD_POWER_RATIO * g.military_power(1));
    let mut ai = deficit_ai();
    ai.enable_duel_lead_keeps_the_offensive();
    assert_eq!(ai.assess(&g, 0).strategy, GrandStrategy::Recovery);
}

/// A third major is an army that can join: the six-player bar stands.
#[cfg(any())]
fn a_third_major_keeps_the_shipped_bar() {
    let g = duel(3, 2, 3);
    assert!(!two_major_world(&g, 0));
    let mut ai = deficit_ai();
    ai.enable_duel_lead_keeps_the_offensive();
    assert_eq!(ai.assess(&g, 0).strategy, GrandStrategy::Recovery);
}

/// City-states, the Free Cities and the Barbarians are not majors.
#[cfg(any())]
fn only_majors_count_toward_a_two_civilization_world() {
    let g = Game::new_full(2, 40, 24, 109_120_501, 300, 3, false);
    assert!(g.players.iter().any(|p| p.is_minor || p.is_barbarian));
    assert!(two_major_world(&g, 0));
    assert!(two_major_world(&g, 1));
    let minor = g
        .players
        .iter()
        .position(|p| p.is_minor || p.is_barbarian)
        .unwrap();
    assert!(!two_major_world(&g, minor));
}

/// Off, the helper never lifts anything.
#[cfg(any())]
fn the_gene_off_lifts_nothing() {
    let g = duel(2, 1, 6);
    let ai = deficit_ai();
    assert!(!ai.duel_lead_keeps_the_offensive_at(&g, 0, 600.0, 100.0));
}

/// T11 duel 004609Z: Byzantium declared at t57, we offered white peace at
/// t76 on 339 power against 251, and it came back at t106 to take four
/// cities. With the gene a led duel is not offered the early peace.
#[cfg(any())]
fn a_led_duel_is_not_offered_the_early_peace() {
    let mut g = duel(2, 0, 0);
    g.at_war.remove(&(0, 1));
    g.turn = 40;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: g.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_unchosen_war_takes_the_first_peace();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    ai.observe_unchosen_wars(&g, 0);
    for _ in 0..30 {
        g.turn += 1;
        ai.observe_unchosen_wars(&g, 0);
    }
    // The lead is read from the live mirror's observed power: an army on
    // the board would make a siege feasible on paper, and the shipped gate
    // already keeps that war.
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 339.0), (1, 251.0)]);
    assert!(g.military_power(0) >= DUEL_LEAD_POWER_RATIO * g.military_power(1).max(1.0));
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "off: offered"
    );
    ai.enable_duel_lead_keeps_the_offensive();
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "the led duel keeps its war"
    );
    // Behind, the shipped offer stands.
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 469.0);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "behind: offered"
    );
}
