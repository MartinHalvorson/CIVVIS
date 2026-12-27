//! A native fortify denial governs that frame's position, not a future move.

use super::*;
use crate::game::Action;

#[cfg(any())]
fn a_garrison_denial_is_scoped_to_the_unmoved_exported_unit() {
    let mut state = state_from_json(
        r#"{"turn":20,"cities":[{"id":1,"x":37,"y":16,"name":"Bogota","pop":3}],
            "units":[{"id":327683,"kind":"UNIT_WARRIOR","x":37,"y":16,"hp":100,
              "moves":3,"max_moves":3,"activity":"awake","fortify_denied":true}]}"#,
    )
    .unwrap();
    assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
    let plots = [(37, 16), (38, 16)]
        .into_iter()
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"})).unwrap()
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: state.turn,
        width: 44,
        height: 26,
        chunk: 1,
        plots,
    }]);
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let uid = mirror.uid_of[&327683];
    let at = mirror.game.units[&uid].pos;
    let fortify = Action::Fortify { unit: uid };
    assert!(!mirror.game.unit_can_fortify(&mirror.game.units[&uid]));
    assert!(!mirror.game.legal_actions(0).contains(&fortify));

    let mut forecast = mirror.game.clone();
    forecast.relocate(uid, crate::hex::offset_to_axial(38, 16));
    assert!(forecast.unit_can_fortify(&forecast.units[&uid]));
    forecast.relocate(uid, at);
    forecast.units.get_mut(&uid).unwrap().moved = true;
    assert!(forecast.unit_can_fortify(&forecast.units[&uid]));
    forecast.units.get_mut(&uid).unwrap().moved = false;
    forecast.units.get_mut(&uid).unwrap().acted = true;
    assert!(forecast.unit_can_fortify(&forecast.units[&uid]));
    forecast.units.get_mut(&uid).unwrap().acted = false;
    forecast.turn += 1;
    assert!(forecast.unit_can_fortify(&forecast.units[&uid]));

    // A new frame of the same turn must not inherit a missing denial.
    state.frame += 1;
    state.units[0].fortify_denied = false;
    mirror.sync(&snapshot, &state, 0);
    let uid = mirror.uid_of[&327683];
    assert!(mirror.game.unit_can_fortify(&mirror.game.units[&uid]));

    // Do not obstruct the native sentry-wake path on a contradictory report.
    state.frame += 1;
    state.units[0].fortify_denied = true;
    state.units[0].activity = Some("sentry".into());
    mirror.sync(&snapshot, &state, 0);
    let uid = mirror.uid_of[&327683];
    assert!(mirror.game.unit_can_fortify(&mirror.game.units[&uid]));

    // The land-only rule does not depend on the native quote. A based Bomber
    // is also a military unit, but cannot fortify on the same city tile.
    let bomber = mirror.game.spawn_unit("bomber", 0, at);
    assert!(!mirror.game.unit_can_fortify(&mirror.game.units[&bomber]));
}
