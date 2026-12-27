//! A map that ends in the east and in the west, as Inland Sea and Tilted Axis do.

use super::*;
use crate::world::Topology;

const WIDTH: i32 = 24;

fn at(x: i32, y: i32) -> crate::Pos {
    crate::hex::offset_to_axial(x, y)
}

/// The board of a seat that has seen the six westernmost columns.
fn board(seat: &serde_json::Value) -> crate::game::Game {
    let plots = (0..6)
        .flat_map(|x| (4..14).map(move |y| (x, y)))
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({
                "x": x, "y": y, "t": "TERRAIN_GRASS", "o": -1, "vis": true
            }))
            .expect("a plot")
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 9,
        width: WIDTH,
        height: 18,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        seat: serde_json::from_value(seat.clone()).expect("a seat"),
        turn: 9,
        ..StateSnapshot::default()
    };
    rebuild_from_state(&snapshot, &state, 2, 7, 250, 3).game
}

#[cfg(any())]
fn nothing_lies_beyond_the_edge_of_a_walled_map() {
    let (west, east) = (at(0, 8), at(WIDTH - 1, 8));
    // Every board begins as a copy of one template, which must fit the map.
    for (seat, joined) in [
        (serde_json::json!({}), true),
        (serde_json::json!({"walled": true}), false),
        (serde_json::json!({"walled": false}), true),
    ] {
        let game = board(&seat);
        let shape = if joined {
            Topology::Cylinder
        } else {
            Topology::Rectangle
        };
        assert_eq!(game.map.topology, shape, "{seat}");
        let way = if joined { 1 } else { WIDTH - 1 };
        assert_eq!(game.wdist(west, east), way, "{seat}");
        let next = game.nbrs(west).into_iter().any(|pos| pos == east);
        assert_eq!(next, joined, "{seat}");
        // An explorer makes for unseen ground beside what it has seen.
        let seen = &game.map.tiles;
        assert_eq!(seen[&east].assumed_traversable, joined, "{seat}");
        assert!(seen[&at(6, 8)].assumed_traversable, "{seat}");
    }
}

#[cfg(any())]
fn the_way_east_never_comes_round_again_on_a_walled_map() {
    let walled: Seat = serde_json::from_value(serde_json::json!({"walled": true})).unwrap();
    let way = |seat: &Seat| crate::hex::wdistance(at(1, 8), at(WIDTH - 2, 8), seat.lap(WIDTH));
    assert_eq!(way(&Seat::default()), 3);
    assert_eq!(way(&walled), WIDTH - 3);
}
