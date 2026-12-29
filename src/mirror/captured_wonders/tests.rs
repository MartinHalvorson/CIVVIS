use crate::mirror::{LiveMirror, Snapshot, StateSnapshot, StateWonder, TilesChunk};
use serde_json::json;

fn sample() -> (Snapshot, StateSnapshot, TilesChunk) {
    // The two buildings surfaced together in the new owner’s city.
    // The plots kept their district but lost the building name until next turn.
    let mut snapshot = Snapshot::from_chunks(&[serde_json::from_value(json!({
        "turn": 94, "width": 8, "height": 8, "plots": [
            {"x":4, "y":3, "o":2, "t":"TERRAIN_GRASS", "d":"DISTRICT_WONDER", "wo":"BUILDING_PYRAMIDS"},
            {"x":3, "y":4, "o":2, "t":"TERRAIN_GRASS", "wo":"BUILDING_ALHAMBRA"}
        ]
    })).unwrap()]);
    let transfer: TilesChunk = serde_json::from_value(json!({
        "turn": 95, "width": 8, "height": 8, "plots": [
            {"x":3, "y":3, "o":0, "oc":10, "t":"TERRAIN_GRASS","vis":true},
            {"x":3, "y":4, "o":0, "oc":10, "t":"TERRAIN_GRASS","d":"DISTRICT_WONDER","vis":true,"dc":true},
            {"x":4, "y":3, "o":0, "oc":10, "t":"TERRAIN_GRASS","d":"DISTRICT_WONDER","vis":true,"dc":true}
        ]
    })).unwrap();
    snapshot.merge_delta(&transfer);
    let state: StateSnapshot = serde_json::from_value(json!({
        "turn": 95, "frame":3, "cities": [
            {"id":10,"x":3,"y":3,"pop":6,"captured_from":2,
             "buildings":["BUILDING_PYRAMIDS","BUILDING_ALHAMBRA"],
             "districts":[{"type":"DISTRICT_WONDER","x":4,"y":3,"complete":true},
                          {"type":"DISTRICT_WONDER","x":3,"y":4,"complete":true}]}
        ]
    }))
    .unwrap();
    (snapshot, state, transfer)
}

#[cfg(any())]
fn transfer_places_each_finished_wonder_on_its_own_observed_ground() {
    let (mut snapshot, state, transfer) = sample();
    let mut live = LiveMirror::new(&snapshot, &state, 4, 1, 500, 0);
    let check = |live: &LiveMirror| {
        let city = &live.game.cities[&live.cid_of[&10]];
        assert_eq!(city.wonders.len(), 2);
        for (x, y, name) in [(4, 3, "pyramids"), (3, 4, "alhambra")] {
            let pos = crate::hex::offset_to_axial(x, y);
            assert_eq!(city.wonders.get(&crate::name::Name::new(name)), Some(&pos));
            assert_eq!(live.game.map.tiles[&pos].wonder.as_deref(), Some(name));
            assert!(live.game.valid_improvements(0, pos).is_empty());
        }
        assert!(!live
            .unmapped
            .iter()
            .any(|note| note.contains("wonder_missing_plot")));
    };
    check(&live);
    snapshot.merge_delta(&transfer);
    live.sync(&snapshot, &state, 0);
    check(&live);
    assert!(state.cities[0].wonders.is_empty());
    assert!(snapshot.plot((4, 3)).unwrap().wo.is_none());
}

#[cfg(any())]
fn a_foundation_owner_mismatch_or_stale_transfer_is_not_a_wonder() {
    let (mut snapshot, mut state, mut transfer) = sample();
    let city = &state.cities[0];
    for edit in 0..6 {
        let mut changed = city.clone();
        match edit {
            0 => changed.captured_from = None,
            1 => changed.captured_from = Some(3),
            2 => changed.id += 1,
            3 => changed.buildings.clear(),
            4 => changed.districts.clear(),
            _ => changed
                .districts
                .iter_mut()
                .for_each(|d| d.complete = false),
        }
        assert!(snapshot.captured_plots(&state, &changed).is_none());
    }
    let fresh = Snapshot::from_chunks(std::slice::from_ref(&transfer));
    assert!(fresh.captured_plots(&state, city).is_none());
    state.seat.local_player = 1;
    assert!(snapshot.captured_plots(&state, city).is_none());
    state.seat.local_player = 0;
    state.turn += 1;
    assert!(snapshot.captured_plots(&state, city).is_none());
    transfer.turn = state.turn;
    snapshot.merge_sweep(&transfer);
    assert!(snapshot.transfers.is_empty());
}

#[cfg(any())]
fn a_current_plot_or_city_record_outranks_transfer_history() {
    let (mut snapshot, state, mut transfer) = sample();
    let mut city = state.cities[0].clone();
    city.wonders.push(StateWonder {
        kind: "BUILDING_PYRAMIDS".into(),
        x: 3,
        y: 4,
    });
    assert!(snapshot.captured_plots(&state, &city).is_none());
    transfer.plots[1].wo = Some("BUILDING_APADANA".into());
    transfer.plots[2].dc = Some(false);
    snapshot.merge_delta(&transfer);
    assert!(snapshot.captured_plots(&state, &state.cities[0]).is_none());
}

#[cfg(any())]
fn a_kept_city_can_replan_before_the_host_repeats_its_wonder_names() {
    let (mut snapshot, mut state, _) = sample();
    let capture = format!(
        "{}\n",
        json!({
            "kind":"state", "turn":95, "frame":3,
            "cities":[{"id":10,"x":3,"y":3,"captured_from":2}]
        })
    );
    state.cities[0].captured_from = None;
    state.frame = 4;
    for (start, turn, frame) in [(0, 95, 4), (capture.len(), 95, 3), (capture.len(), 96, 4)] {
        snapshot.confirm_transfers(&capture, start, turn, frame);
        assert!(snapshot.captured_plots(&state, &state.cities[0]).is_none());
    }
    snapshot.confirm_transfers(&capture, capture.len(), 95, 4);
    let city = snapshot.captured_plots(&state, &state.cities[0]).unwrap();
    assert_eq!(city.wonders.len(), 2);
    assert_eq!(city.captured_from, None);
    state.cities[0].x += 1;
    assert!(snapshot.captured_plots(&state, &state.cities[0]).is_none());
    state.cities[0].x -= 1;
    state.cities[0].captured_from = Some(7);
    assert!(snapshot.captured_plots(&state, &state.cities[0]).is_none());
}
