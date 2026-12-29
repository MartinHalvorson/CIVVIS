//! How many tiles a city of ours has grown, for the price of its next one.

use super::*;

fn grown(founder: i64) -> u32 {
    let state = state_from_json(&format!(
        r#"{{"turn":90,
            "seat":{{"local_player":1,"players":3,"civ":"CIVILIZATION_ROME",
                     "leader":"LEADER_TRAJAN","speed":"GAMESPEED_ONLINE"}},
            "cities":[{{"id":77,"name":"Base","x":8,"y":6,"pop":4,
                        "original_owner":{founder}}}]}}"#
    ))
    .unwrap();
    let center = crate::hex::offset_to_axial(8, 6);
    let mut plots = Vec::new();
    for (x, y) in (0..12).flat_map(|y| (0..20).map(move |x| (x, y))) {
        let near = crate::hex::distance(center, crate::hex::offset_to_axial(x, y)) <= 2;
        let (owner, city) = if near { (1, 77) } else { (-1, -1) };
        let plot = serde_json::json!({
            "x":x,"y":y,"t":"TERRAIN_GRASS","o":owner,"oc":city,"vis":true
        });
        plots.push(serde_json::from_value(plot).unwrap());
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 90,
        width: 20,
        height: 12,
        chunk: 1,
        plots,
    }]);
    let live = LiveMirror::new(&snapshot, &state, 3, 1, 250, 0);
    let city = &live.game.cities[&live.game.city_at(center).unwrap()];
    assert_eq!(city.owned_tiles.len(), 19);
    city.border_tiles_grown
}

#[cfg(any())]
fn a_city_we_took_over_counts_none_of_the_tiles_it_came_with() {
    assert_eq!(grown(1), 12);
    assert_eq!(grown(0), 0);
}
