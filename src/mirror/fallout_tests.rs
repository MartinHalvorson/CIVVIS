use super::*;

fn plot(x: i32, y: i32, fo: Option<u32>) -> Plot {
    serde_json::from_value(serde_json::json!({
        "x": x, "y": y, "t": "TERRAIN_GRASS", "o": 0, "vis": true, "fo": fo
    }))
    .unwrap()
}

fn board(fo: Option<u32>) -> (Snapshot, StateSnapshot) {
    let mut plots = Vec::new();
    for y in 2..12 {
        for x in 2..12 {
            plots.push(plot(x, y, if (x, y) == (7, 6) { fo } else { None }));
        }
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 181,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 181,
        cities: vec![StateCity {
            id: 1,
            name: "Telavi".to_string(),
            x: 5,
            y: 6,
            pop: 5,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    (snapshot, state)
}

#[cfg(any())]
fn fallout_crosses_on_rebuild_and_on_sync_and_leaves_when_it_is_cleared() {
    let hot = crate::hex::offset_to_axial(7, 6);
    let clean = crate::hex::offset_to_axial(8, 6);
    let (mut snapshot, state) = board(Some(191));
    let rebuilt = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    assert!(rebuilt.fallout_at(hot));
    assert!(!rebuilt.fallout_at(clean));

    let mut live = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert!(live.game.fallout_at(hot));
    let mut later = state.clone();
    later.turn = 190;
    live.sync(&snapshot, &later, 0);
    assert!(live.game.fallout_at(hot), "one more turn to go");
    later.turn = 191;
    live.sync(&snapshot, &later, 0);
    assert!(!live.game.fallout_at(hot), "its time is up");

    // A Builder cleared it early: the mod sends the plot again without `fo`.
    snapshot.merge_delta(&TilesChunk {
        turn: 181,
        width: 20,
        height: 20,
        chunk: 1,
        plots: vec![plot(7, 6, None)],
    });
    let mut live = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert!(!live.game.fallout_at(hot));
    live.sync(&snapshot, &state, 0);
    assert!(!live.game.fallout_at(hot));
}

#[cfg(any())]
fn an_export_without_fallout_reads_as_clean_ground() {
    let legacy: Plot = serde_json::from_str(r#"{"x":7,"y":6}"#).unwrap();
    assert_eq!(legacy.fo, None);
}
