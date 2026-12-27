use super::*;
use civvis::mirror::{Seat, Snapshot, StateCity, StateRival, StateUnit, TilesChunk};

fn fixture() -> (Snapshot, StateSnapshot) {
    let plots = (0..26)
        .flat_map(|x| {
            (0..18).map(move |y| {
                serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS","o":-1}))
                    .unwrap()
            })
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 133,
        width: 26,
        height: 18,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 133,
        seat: Seat {
            players: 4,
            local_player: 0,
            civ: "CIVILIZATION_GRAN_COLOMBIA".into(),
            ..Default::default()
        },
        rivals: vec![StateRival {
            player: 2,
            civ: "CIVILIZATION_NUBIA".into(),
            cities: vec![StateCity {
                id: 720906,
                name: "Panamá".into(),
                x: 22,
                y: 4,
                pop: 2,
                defense: 68.0,
                max_damage: 200.0,
                max_wall_damage: 400.0,
                ..Default::default()
            }],
            units: vec![StateUnit {
                id: 1001,
                kind: "UNIT_FIELD_CANNON".into(),
                x: 20,
                y: 4,
                hp: 100.0,
                ranged: 60.0,
                moves: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    (snapshot, state)
}

fn board(snapshot: &Snapshot, state: &StateSnapshot) -> LiveMirror {
    LiveMirror::new(snapshot, state, 4, 3922, 650, 0)
}

fn fire(board: &LiveMirror) -> f64 {
    let city = board
        .game
        .cities
        .values()
        .find(|c| c.name == "Panamá")
        .unwrap();
    board.game.city_ranged_strength(city.id)
}

#[test]
fn native_field_cannon_sighting_survives_fresh_board_fog_without_exact_reading() {
    let (snapshot, mut state) = fixture();
    let mut history = History::default();
    let mut seen = board(&snapshot, &state);
    history.observe_and_apply(&mut seen, &state);
    assert_eq!(fire(&seen), 60.0);
    state.turn = 137;
    state.rivals[0].units.clear();
    let mut fogged = board(&snapshot, &state);
    assert_eq!(
        fire(&fogged),
        3.0,
        "regression: a fresh board loses history"
    );
    history.observe_and_apply(&mut fogged, &state);
    assert_eq!(fire(&fogged), 60.0);
    assert!(fogged.game.observed_city_ranged_strength.is_empty());
    assert!(fogged.foreign_uid_of.is_empty(), "no phantom hidden cannon");
    let old_damage = civvis::game::expected_damage(3.0, 30.0);
    let remembered_damage = civvis::game::expected_damage(fire(&fogged), 30.0);
    assert!(old_damage < 12.0);
    assert!(
        remembered_damage > 95.0,
        "price the observed weapon against a Crossbow"
    );
}

#[test]
fn a_shared_native_id_does_not_hide_another_rivals_weapon() {
    // Single Player, 2026-12-25 01:27 UTC, seat 2, turn 40. Vietnam's
    // only Archer and a neighbour's Settler both carried id 1310726.
    // Also give the neighbour a stronger weapon. Neither empire inherits
    // the other's fire when both shooters disappear into fog.
    for (other, strength) in [("UNIT_SETTLER", 0), ("UNIT_FIELD_CANNON", 60)] {
        let (snapshot, mut state) = fixture();
        let archer = &mut state.rivals[0].units[0];
        archer.id = 1_310_726;
        archer.kind = "UNIT_ARCHER".into();
        archer.ranged = 25.0;
        let neighbor = StateUnit {
            x: 12,
            y: 3,
            kind: other.into(),
            ranged: strength as f64,
            ..archer.clone()
        };
        state.rivals.push(StateRival {
            player: 3,
            civ: "CIVILIZATION_PERSIA".into(),
            units: vec![neighbor],
            ..Default::default()
        });
        for _ in 0..2 {
            let mut history = History::default();
            let mut seen = board(&snapshot, &state);
            assert_eq!(seen.game.host_unit_facts.len(), 2);
            history.observe_and_apply(&mut seen, &state);
            let mut later = state.clone();
            later.turn += 1;
            for rival in &mut later.rivals {
                rival.units.clear();
            }
            let mut fogged = board(&snapshot, &later);
            history.observe_and_apply(&mut fogged, &later);
            assert_eq!(fire(&fogged), 25.0, "Archer and {other}");
            assert_eq!(
                fogged.game.players[3]
                    .counters
                    .get("strongest_ranged_built")
                    .copied()
                    .unwrap_or(0),
                strength
            );
            state.rivals.reverse();
        }
    }
}

#[test]
fn current_exact_city_values_including_zero_override_history() {
    let (snapshot, mut state) = fixture();
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.rivals[0].units.clear();
    for strength in [70.0, 0.0, 20.0] {
        state.rivals[0].cities[0].ranged_strength = Some(strength);
        let mut current = board(&snapshot, &state);
        history.observe_and_apply(&mut current, &state);
        assert_eq!(fire(&current), strength);
    }
    state.rivals[0].cities[0].ranged_strength = None;
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(
        fire(&current),
        60.0,
        "exact city values never enter history"
    );
}

#[test]
fn history_uses_nominal_type_not_formation_or_simulated_counter() {
    let (snapshot, mut state) = fixture();
    state.rivals[0].units[0].formation = Some(2);
    state.rivals[0].units[0].ranged = 102.0;
    let mut history = History::default();
    let mut seen = board(&snapshot, &state);
    seen.game.players[2]
        .counters
        .insert("strongest_ranged_built".into(), 150);
    history.observe_and_apply(&mut seen, &state);
    state.rivals[0].units.clear();
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 60.0);
}

#[test]
fn native_identity_survives_met_roster_reordering_and_nonzero_local_seat() {
    let (snapshot, mut state) = fixture();
    state.seat.local_player = 3;
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.rivals[0].units.clear();
    state.rivals.insert(
        0,
        StateRival {
            player: 0,
            civ: "CIVILIZATION_PERSIA".into(),
            ..Default::default()
        },
    );
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 60.0);
    // Persia, now in that seat, has only what every player starts with.
    let persia = &current.game.players[1].counters;
    let known = persia.get("strongest_ranged_built").copied();
    assert!(known.unwrap_or(0) < 60, "{known:?}");
}

#[test]
fn owner_identity_changes_and_turn_rewind_do_not_inherit_history() {
    let (snapshot, mut state) = fixture();
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.rivals[0].units.clear();
    state.rivals[0].civ = "CIVILIZATION_PERSIA".into();
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 3.0);
    state.rivals[0].civ = "CIVILIZATION_NUBIA".into();
    state.turn = 1;
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 3.0);
}

#[test]
fn unseen_unlocks_and_exact_city_only_sightings_do_not_create_unit_history() {
    let (snapshot, mut state) = fixture();
    state.rivals[0].units.clear();
    state.rivals[0].tech_names = Some(vec!["TECH_ADVANCED_BALLISTICS".into()]);
    state.rivals[0].cities[0].ranged_strength = Some(102.0);
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.rivals[0].cities[0].ranged_strength = None;
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 3.0);
}

#[test]
fn weaker_later_sightings_do_not_erase_history_and_current_policy_is_not_cached() {
    let (snapshot, mut state) = fixture();
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.rivals[0].units[0].kind = "UNIT_ARCHER".into();
    state.rivals[0].units[0].ranged = 25.0;
    let mut current = board(&snapshot, &state);
    current.game.players[2]
        .policies
        .insert(civvis::name!("bastions"));
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 70.0);
    state.rivals[0].units.clear();
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 60.0);
}

#[test]
fn own_units_are_remembered_but_unmapped_foreign_units_are_not() {
    let (snapshot, mut state) = fixture();
    state.units = state.rivals[0].units.clone();
    // Nor has it a strength to stand on the board by.
    state.rivals[0].units[0].kind = "UNIT_DOES_NOT_EXIST".into();
    state.rivals[0].units[0].ranged = 0.0;
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.units.clear();
    state.rivals[0].units.clear();
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(
        current.game.players[0]
            .counters
            .get("strongest_ranged_built"),
        Some(&60)
    );
    assert_eq!(fire(&current), 3.0);
}

/// The board stands in for it by its strength, and it did arm its owner's cities.
#[test]
fn a_shooter_without_a_name_is_remembered_by_its_strength() {
    let (snapshot, mut state) = fixture();
    state.rivals[0].units[0].kind = "UNIT_DOES_NOT_EXIST".into();
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.rivals[0].units.clear();
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 60.0);
}

#[test]
fn captured_city_uses_its_new_owners_history_not_the_old_owners() {
    let (snapshot, mut state) = fixture();
    let mut history = History::default();
    history.observe_and_apply(&mut board(&snapshot, &state), &state);
    state.rivals[0].units.clear();
    let cities = std::mem::take(&mut state.rivals[0].cities);
    state.rivals.push(StateRival {
        player: 3,
        civ: "CIVILIZATION_PERSIA".into(),
        cities,
        ..Default::default()
    });
    let mut current = board(&snapshot, &state);
    history.observe_and_apply(&mut current, &state);
    assert_eq!(fire(&current), 3.0);
    assert_eq!(
        current.game.players[2]
            .counters
            .get("strongest_ranged_built"),
        Some(&60)
    );
}
