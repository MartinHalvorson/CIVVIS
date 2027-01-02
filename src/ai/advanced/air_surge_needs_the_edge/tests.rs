use super::super::air_surge::{AirSurge, AirSurgePhase};
use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::game::ObservedWarTypes;
use std::collections::BTreeMap;
use std::sync::Arc;

const TARGET: Pos = (18, 8);

/// `air_surge::declaration_capture`'s Strike-phase board: `majors` of them on
/// open grassland, a third one unmet and without a city, our base city at (10, 8) with four Jet Bombers, six Modern
/// Armor beside the walled target city at (18, 8), Advanced Flight, Aluminum
/// and Gold in hand, both war types open. With `strong`, the target also
/// fields forty Modern Armor at the far edge of the map, out of the
/// objective's fight but in its power.
fn strike_board(majors: usize, strong: bool) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(majors, 36, 22, 4176, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let base = (10, 8);
    g.found_city_for(0, base, None);
    let cid = g.found_city_for(1, TARGET, None);
    g.cities.get_mut(&cid).unwrap().wall_hp = 400;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 400);
    Arc::make_mut(&mut g.observed_city_strength).insert(cid, 100.0);
    g.record_contact(0, 1);
    g.current = 0;
    g.turn = 170;
    g.players[0].gold = 1000.0;
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 100.0);
    g.players[0].techs.insert(crate::name!("advanced_flight"));
    let turn = g.turn;
    Arc::make_mut(&mut g.host_war_type_permissions).insert(
        (0, 1),
        ObservedWarTypes {
            turn,
            permissions: BTreeMap::from([
                ("DECLARE_FORMAL_WAR".to_string(), true),
                ("DECLARE_SURPRISE_WAR".to_string(), true),
            ]),
        },
    );
    for _ in 0..4 {
        g.spawn_test_unit("jet_bomber", 0, base);
    }
    for pos in [(16, 8), (16, 9), (16, 10), (17, 6), (17, 7), (18, 6)] {
        g.spawn_test_unit("modern_armor", 0, pos);
    }
    if strong {
        for i in 0..40 {
            g.spawn_test_unit("modern_armor", 1, (34 - i % 4, 21 - i / 4));
        }
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    ai.enable_declaration_needs_a_capture();
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: cid,
        objective_pos: TARGET,
        body_unit: crate::name!("modern_armor"),
        body_is_cavalry: true,
        opened_at_war: false,
        phase: AirSurgePhase::Strike,
        appointed_turn: 140,
        tech_turn: Some(150),
        declared_turn: None,
        last_reviewed_turn: 170,
        recovery_assessments: 0,
    });
    (g, ai)
}

#[test]
fn air_surge_needs_the_edge_is_opt_in() {
    opt_in_off_in_both_controllers("air-surge-needs-the-edge", |ai| ai.air_surge_needs_the_edge);
}

/// A wing whose target has nothing in the field passes the edge: with the
/// gene the surge declares exactly as without it.
#[test]
fn a_surge_with_the_edge_still_declares() {
    let (mut g, mut ai) = strike_board(3, false);
    ai.enable_air_surge_needs_the_edge();
    assert!(
        ai.declaration_edge_2(&g, 0, 1).passes(),
        "fixture: the target fields nothing"
    );
    assert!(!ai.air_surge_lacks_the_edge(&g, 0, 1, 4));
    assert!(ai.air_surge_opening(&mut g, 0, 1));
    assert!(g.is_at_war(0, 1), "the surge declares");
}

/// Forty Modern Armor at the far edge put the target's power past twice ours:
/// without the gene the surge declares on its capture alone; with it the
/// surge holds, spends the turn's decision, and stays at peace.
#[test]
fn a_surge_short_of_the_edge_holds_its_declaration() {
    let (g, ai) = strike_board(3, true);
    let reading = ai.declaration_edge_2(&g, 0, 1);
    assert!(
        !reading.passes(),
        "fixture: short of the edge ({:.2} of the peak)",
        reading.peak_ratio()
    );

    let mut off = g.clone();
    let mut stock = ai.clone();
    assert!(!stock.air_surge_lacks_the_edge(&off, 0, 1, 4), "off: never");
    stock.air_surge_opening(&mut off, 0, 1);
    let declared_off = off.is_at_war(0, 1);

    let mut on = g.clone();
    let mut armed = ai.clone();
    armed.enable_air_surge_needs_the_edge();
    assert!(armed.air_surge_lacks_the_edge(&on, 0, 1, 4));
    assert!(
        armed.air_surge_opening(&mut on, 0, 1),
        "the hold spends the turn's war-opening decision"
    );
    assert!(!on.is_at_war(0, 1), "short of the edge: no war");
    assert!(
        declared_off,
        "fixture: without the gene the surge declares on its capture alone"
    );
}

/// The same strong target in a duel: the wing that proves its capture goes to
/// war with the gene as without it.
#[test]
fn a_duel_does_not_wait_for_the_edge() {
    let (mut g, mut ai) = strike_board(2, true);
    ai.enable_air_surge_needs_the_edge();
    assert!(
        !ai.declaration_edge_2(&g, 0, 1).passes(),
        "fixture: short of the edge"
    );
    assert!(!ai.air_surge_lacks_the_edge(&g, 0, 1, 4));
    assert!(ai.air_surge_opening(&mut g, 0, 1));
    assert!(g.is_at_war(0, 1), "the surge declares");
}

/// The target fields nothing, and an ally of its fields forty Modern Armor that
/// would answer. SiegeTheDay's wing holds too (`allies_outweigh_the_war`).
#[test]
fn siege_the_day_counts_the_targets_ally_before_the_wing_strikes() {
    let (mut g, ai) = strike_board(3, false);
    g.record_contact(0, 2);
    for i in 0..40 {
        g.spawn_test_unit("modern_armor", 2, (34 - i % 4, 21 - i / 4));
    }
    let ends = g.agreement_end();
    for (one, other) in [(1, 2), (2, 1)] {
        let alliance = crate::game::AllianceState {
            kind: "military".to_string(),
            ends,
            points: 0.0,
            level: 1,
        };
        g.players[one].alliances.insert(other, alliance);
    }
    for conqueror in [false, true] {
        let (mut g, mut ai) = (g.clone(), ai.clone());
        if conqueror {
            ai.conquer_to_the_end();
        }
        assert_eq!(ai.allies_outweigh_the_war(&g, 0, 1), conqueror);
        assert!(ai.air_surge_opening(&mut g, 0, 1), "the turn is spent");
        assert_eq!(g.is_at_war(0, 1), !conqueror);
    }
}
