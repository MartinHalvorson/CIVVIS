use super::super::air_surge::AirSurge;
use super::*;

/// Our city and the surge's objective fourteen tiles apart, an even army of
/// one Warrior a side, a Domination seat whose surge is arming.
fn arming(gene: bool) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 40, 24, 936011, 500, 0, false);
    let home = g.found_city_for(0, (6, 12), None);
    let target = g.found_city_for(1, (20, 12), None);
    g.players[0].met.insert(1);
    g.at_war.clear();
    g.turn = 120;
    let mut ai = AdvancedAi::new();
    ai.enable_air_surge_2();
    if gene {
        ai.enable_surge_arm_yields_to_the_capture();
    }
    ai.victory_target = Some(VictoryTarget::Domination);
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: target,
        objective_pos: g.cities[&target].pos,
        body_unit: Name::new("musketman"),
        body_is_cavalry: false,
        opened_at_war: false,
        phase: AirSurgePhase::Arm,
        appointed_turn: 110,
        tech_turn: None,
        declared_turn: None,
        last_reviewed_turn: 120,
        recovery_assessments: 0,
    });
    for unit in g.player_unit_ids(0).into_iter().chain(g.player_unit_ids(1)) {
        g.remove_unit(unit);
    }
    let at = g.cities[&home].pos;
    g.spawn_test_unit("warrior", 1, g.cities[&target].pos);
    g.spawn_test_unit("warrior", 0, at);
    (g, ai)
}

#[test]
fn the_gene_ships_off() {
    assert!(!AdvancedAi::new().surge_arm_yields_to_the_capture);
}

#[test]
fn an_arming_domination_surge_yields_to_a_go_capture() {
    let (g, ai) = arming(true);
    assert!(ai.surge_arm_yield_reads(&g, 0, AirSurgePhase::Arm, || true));
    assert!(!ai.surge_arm_yield_reads(&g, 0, AirSurgePhase::Arm, || false));
}

#[test]
fn only_the_arm_phase_yields() {
    let (g, ai) = arming(true);
    for phase in [
        AirSurgePhase::Beeline,
        AirSurgePhase::Strike,
        AirSurgePhase::Exploit,
    ] {
        assert!(
            !ai.surge_arm_yield_reads(&g, 0, phase, || true),
            "{phase:?}"
        );
    }
}

#[test]
fn off_the_gene_and_off_the_domination_lane_nothing_yields() {
    let (g, ai) = arming(false);
    assert!(!ai.surge_arm_yield_reads(&g, 0, AirSurgePhase::Arm, || true));
    let (g, mut ai) = arming(true);
    ai.victory_target = Some(VictoryTarget::Science);
    assert!(!ai.surge_arm_yield_reads(&g, 0, AirSurgePhase::Arm, || true));
}

#[test]
fn the_capture_is_read_last() {
    let (g, ai) = arming(true);
    let read = std::cell::Cell::new(false);
    ai.surge_arm_yield_reads(&g, 0, AirSurgePhase::Beeline, || {
        read.set(true);
        true
    });
    assert!(
        !read.get(),
        "a phase that cannot yield never prices the capture"
    );
}

/// Without a capture forecast (here, `declaration-needs-a-capture` off) the
/// arming surge keeps its hold on an even army, as before.
#[test]
fn without_a_capture_reading_the_arming_surge_keeps_its_hold() {
    let (mut g, mut ai) = arming(true);
    assert!(!ai.declaration_needs_a_capture);
    assert!(!ai.surge_arm_yields_to_the_capture(&g, 0, 1, AirSurgePhase::Arm));
    assert!(
        ai.air_surge_opening(&mut g, 0, 1),
        "an arming wing keeps the hold without a capture"
    );
    assert!(!g.is_at_war(0, 1));
}

#[test]
fn large_no_barbarians_board_arms_surge_arm_yields_to_capture_with_parity() {
    let g = Game::new_full(6, 74, 46, 936_012, 250, 0, false);
    assert!(g.barb_pid.is_none());

    let dom = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!dom.surge_arm_yields_to_the_capture);
    assert!(
        dom.surge_arm_yield_reads(&g, 0, AirSurgePhase::Arm, || true),
        "Domination seat auto-arms surge-arm-yields-to-the-capture on large No-Barbarians board"
    );

    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!science.surge_arm_yield_reads(&g, 0, AirSurgePhase::Arm, || true));

    let mut frozen = dom.clone();
    frozen.rival_rules_frozen = true;
    assert!(
        !frozen.surge_arm_yield_reads(&g, 0, AirSurgePhase::Arm, || true),
        "frozen rival keeps explicit opt-in parity"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        !dom.surge_arm_yield_reads(&with_barbs, 0, AirSurgePhase::Arm, || true),
        "Barbarian-active board keeps explicit opt-in parity"
    );
}
