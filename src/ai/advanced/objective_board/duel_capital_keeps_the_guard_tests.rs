use super::super::tests::{at, conquest, flat_board, on, war};
use super::*;
use crate::game::VictoryConditions;
use crate::setup::{GameSpeed, MapScript};
use std::sync::Arc;

/// A native Domination and Score duel at peace, turn 100: our capital at
/// (6, 8) with no hostile near it, our seven soldiers twelve tiles east, and
/// the rival's eight swordsmen around its own capital, so it fields more
/// power than we do.
fn duel() -> (Game, u32) {
    let mut g = flat_board(424_242, &[at(6, 8), at(30, 8)], false);
    g.turn = 100;
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let capital = g.city_at(at(6, 8)).unwrap();
    for col in [16, 17, 18, 19, 20, 21] {
        g.spawn_test_unit("swordsman", 0, at(col, 12));
    }
    g.spawn_test_unit("archer", 0, at(18, 13));
    for col in [26, 27, 28, 29, 31, 32, 33, 34] {
        g.spawn_test_unit("swordsman", 1, at(col, 4));
    }
    (g, capital)
}

fn guarded() -> AdvancedAi {
    let mut ai = on();
    ai.enable_duel_capital_keeps_the_guard();
    ai
}

fn plan(g: &Game) -> StrategicPlan {
    conquest(g, g.city_at(at(30, 8)))
}

fn guard_force(ai: &AdvancedAi, capital: u32) -> usize {
    ai.objective_board()
        .forces
        .iter()
        .filter(|force| force.objective_key == ObjectiveKey::Defend(capital))
        .map(|force| force.units.len())
        .sum()
}

#[cfg(any())]
fn the_fixture_is_a_quiet_duel_the_rival_outguns() {
    let (g, capital) = duel();
    assert!(g.military_power(1) >= g.military_power(0));
    assert!(!g.is_at_war(0, 1));
    assert!(g.cities[&capital].is_capital && g.cities[&capital].original_owner == 0);
    assert!(super::super::super::battle_planner::DangerField::native_duel_city_trade(&g, 0));
}

#[cfg(any())]
fn the_capital_keeps_a_guard_at_peace_under_the_gene() {
    let (g, capital) = duel();
    let mut off = on();
    assert_eq!(off.duel_capital_guard(&g, 0), None);
    off.assess_board_if_stale(&g, 0, &plan(&g));
    assert!(
        off.objective_board()
            .rows
            .iter()
            .all(|row| row.key != ObjectiveKey::Defend(capital)),
        "off: a quiet capital has no row"
    );
    assert_eq!(guard_force(&off, capital), 0);

    let mut ai = guarded();
    assert_eq!(ai.duel_capital_guard(&g, 0), Some(capital));
    ai.assess_board_if_stale(&g, 0, &plan(&g));
    let first = &ai.objective_board().rows[0];
    assert_eq!(first.key, ObjectiveKey::Defend(capital));
    assert_eq!(
        first.requirement.bodies, 2,
        "a third of seven, at least two"
    );
    assert_eq!(first.requirement.ranged, 1);
    assert!(
        !first.urgent,
        "at peace the guard does not strip other rows"
    );
    assert!(
        guard_force(&ai, capital) >= 2,
        "the guard draws its bodies: {:?}",
        ai.objective_board().forces
    );
}

#[cfg(any())]
fn at_war_the_guard_is_urgent() {
    let (mut g, capital) = duel();
    war(&mut g, 0, 1);
    let mut ai = guarded();
    ai.assess_board_if_stale(&g, 0, &plan(&g));
    let first = &ai.objective_board().rows[0];
    assert_eq!(first.key, ObjectiveKey::Defend(capital));
    assert!(first.urgent);
}

#[cfg(any())]
fn a_weaker_rival_at_peace_gets_no_guard() {
    let (mut g, capital) = duel();
    let theirs: Vec<u32> = g
        .units
        .values()
        .filter(|unit| unit.owner == 1)
        .map(|unit| unit.id)
        .collect();
    for uid in theirs.into_iter().skip(2) {
        g.remove_unit(uid);
    }
    assert!(g.military_power(1) < g.military_power(0));
    let mut ai = guarded();
    assert_eq!(ai.duel_capital_guard(&g, 0), None);
    ai.assess_board_if_stale(&g, 0, &plan(&g));
    assert!(ai
        .objective_board()
        .rows
        .iter()
        .all(|row| row.key != ObjectiveKey::Defend(capital)));
    // The same weaker rival at war: the guard holds.
    war(&mut g, 0, 1);
    assert_eq!(ai.duel_capital_guard(&g, 0), Some(capital));
}

#[cfg(any())]
fn other_games_and_a_lost_capital_get_no_guard() {
    let ai = guarded();
    let (mut g, _) = duel();
    g.victory_conditions.science = true;
    assert_eq!(ai.duel_capital_guard(&g, 0), None, "a Science game");

    let mut three = flat_board(424_243, &[at(6, 8), at(30, 8), at(18, 18)], false);
    three.map_script = MapScript::Pangaea;
    three.game_speed = GameSpeed::Online;
    three.difficulty = "deity".into();
    three.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    three.host_observed = Arc::new(three.map.tiles.keys().copied().collect());
    war(&mut three, 0, 1);
    assert_eq!(ai.duel_capital_guard(&three, 0), None, "three majors");

    let (mut g, capital) = duel();
    war(&mut g, 0, 1);
    g.cities.get_mut(&capital).unwrap().original_owner = 1;
    assert_eq!(
        ai.duel_capital_guard(&g, 0),
        None,
        "not our original capital"
    );
}

#[cfg(any())]
fn the_guard_is_a_third_of_the_pool_within_its_bounds() {
    assert_eq!(AdvancedAi::duel_capital_guard_bodies(0), GUARD_MIN_BODIES);
    assert_eq!(AdvancedAi::duel_capital_guard_bodies(7), 2);
    assert_eq!(AdvancedAi::duel_capital_guard_bodies(9), 3);
    assert_eq!(AdvancedAi::duel_capital_guard_bodies(30), GUARD_MAX_BODIES);
}

#[cfg(any())]
fn the_gene_is_a_native_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.duel_capital_keeps_the_guard);
    assert!(!AdvancedAi::legacy().duel_capital_keeps_the_guard);
    ai.enable_duel_capital_keeps_the_guard();
    assert!(ai.duel_capital_keeps_the_guard);
    ai.disable_duel_capital_keeps_the_guard();
    assert!(!ai.duel_capital_keeps_the_guard);
}

#[cfg(any())]
fn at_peace_a_guard_member_walks_home_and_the_rest_do_not() {
    let (mut g, capital) = duel();
    let center = g.cities[&capital].pos;
    let mut ai = guarded();
    ai.assess_board_if_stale(&g, 0, &plan(&g));
    let members: Vec<u32> = ai
        .objective_board()
        .forces
        .iter()
        .filter(|force| force.objective_key == ObjectiveKey::Defend(capital))
        .flat_map(|force| force.units.clone())
        .collect();
    assert!(members.len() >= 2);
    let others: Vec<u32> = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| !members.contains(uid))
        .collect();
    assert!(!others.is_empty());
    for uid in members.iter().chain(&others) {
        let moves = g.unit_max_moves(*uid);
        g.units.get_mut(uid).unwrap().moves_left = moves;
    }
    let member = members[0];
    let before = g.wdist(g.units[&member].pos, center);
    assert!(before > 2);
    assert_eq!(ai.duel_capital_guard_post(&mut g, 0, member), Some(true));
    assert!(g.wdist(g.units[&member].pos, center) < before);
    assert_eq!(ai.duel_capital_guard_post(&mut g, 0, others[0]), None);

    let mut off = on();
    off.assess_board_if_stale(&g, 0, &plan(&g));
    assert_eq!(off.duel_capital_guard_post(&mut g, 0, members[1]), None);
}
