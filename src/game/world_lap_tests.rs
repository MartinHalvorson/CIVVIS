use super::*;

fn band_of(longitude: f64) -> usize {
    let turns = (longitude / std::f64::consts::TAU).rem_euclid(1.0);
    ((turns * GLOBE_LAP_BANDS as f64) as usize).min(GLOBE_LAP_BANDS - 1)
}

/// A people learn that their world comes back on itself by going round it,
/// and not one step before. Every longitude but one still leaves a gap,
/// and a gap is a direction the world might simply keep going in.
#[cfg(any())]
fn a_world_is_known_to_come_back_on_itself_only_once_every_longitude_is_seen() {
    let mut game = Game::new(2, 24, 16, 4_242, 25, 0);
    let width = game.map.width;
    game.players[0].explored.clear();
    game.players[0].went_around = false;
    // Setup vision already primed the accumulation; the fixture rebuilds
    // its own explored set from nothing, so the accumulation starts over.
    game.players[0].lap_bands.clear();

    for column in 0..width - 1 {
        game.players[0]
            .explored
            .insert(crate::hex::offset_to_axial(column, 8));
    }
    // An empty accumulation is rebuilt from the whole explored set, which
    // is also how a save from before the cache existed comes up to date.
    game.update_world_lap(0, &[]);
    assert!(
        !game.players[0].went_around,
        "one unseen longitude is a way the world might still continue",
    );

    let last = crate::hex::offset_to_axial(width - 1, 8);
    game.players[0].explored.insert(last);
    // A primed accumulation looks only at the ground that just arrived.
    game.update_world_lap(0, &[last]);
    assert!(game.players[0].went_around, "that was a lap");
    assert!(
        game.chronicle
            .events
            .iter()
            .any(|event| event.player == 0 && event.text.contains("whole way around the world")),
        "closing the ring is the sort of thing a chronicle records",
    );

    // Knowing the shape of your world is not something you can un-know:
    // ground can be lost, and this cannot.
    game.players[0].explored.clear();
    game.update_world_lap(0, &[]);
    assert!(game.players[0].went_around);
}

/// A board built anew counts all its ground at once, by the columns of the
/// explored set. The walk over the ground says the same of any ground,
/// off the map's edges and off the set's own grid included.
#[cfg(any())]
fn the_columns_of_the_known_ground_are_the_bands_a_walk_over_it_finds() {
    let mut game = Game::new(2, 24, 16, 4_242, 25, 0);
    let bands = game.lap_band_count();
    let mut draw = 7u32;
    let mut next = |below: i32| {
        draw = draw.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (draw >> 16) as i32 % below
    };
    let (mut off_grid, mut whole_laps) = (0, 0);
    for round in 0..120 {
        let ground: BTreeSet<Pos> = (0..2 * round)
            .map(|_| match round % 3 {
                0 => crate::hex::offset_to_axial(next(24), next(16)),
                1 => crate::hex::offset_to_axial(next(200) - 60, next(16)),
                _ => (next(400) - 200, next(600) - 300),
            })
            .collect();
        let player = &mut game.players[0];
        player.explored = ground.iter().copied().collect::<BTreeSet<_>>().into();
        off_grid += player.explored.columns().1.count();
        player.lap_bands.clear();
        let everything: Vec<Pos> = ground.into_iter().collect();
        game.note_lap_bands(0, bands, &everything);
        let walked = std::mem::take(&mut game.players[0].lap_bands);
        game.note_explored_columns(0);
        assert_eq!(*game.players[0].lap_bands, *walked, "round {round}");
        whole_laps += usize::from(walked.len() == bands);
    }
    assert!(off_grid > 100 && (5..115).contains(&whole_laps));
}

/// Near a pole every longitude is a few steps from every other, so a
/// circuit of the ice crosses all of them without going anywhere. It is
/// not a lap of the world and must not read as one.
#[cfg(any())]
fn a_circuit_of_the_ice_is_not_a_lap_of_a_globe() {
    let mut game = Game::new(2, 24, 16, 90_210, 25, 0);
    game.map = crate::world::WorldMap::globe(16);
    let cells: Vec<(Pos, f64, f64)> = {
        let sphere = game.map.sphere().expect("a globe is laid out on a sphere");
        sphere
            .positions()
            .map(|pos| (pos, sphere.latitude(pos), sphere.longitude(pos)))
            .collect()
    };
    let polar: Vec<(Pos, f64)> = cells
        .iter()
        .filter(|(_, latitude, _)| latitude.abs() > 70f64.to_radians())
        .map(|(pos, _, longitude)| (*pos, *longitude))
        .collect();
    assert_eq!(
        polar
            .iter()
            .map(|(_, longitude)| band_of(*longitude))
            .collect::<BTreeSet<_>>()
            .len(),
        GLOBE_LAP_BANDS,
        "the fixture only tests anything if the ice does cross every longitude",
    );

    game.players[0].explored.clear();
    game.players[0].went_around = false;
    game.players[0].lap_bands.clear();
    let polar_positions: Vec<Pos> = polar.iter().map(|(pos, _)| *pos).collect();
    for pos in &polar_positions {
        game.players[0].explored.insert(*pos);
    }
    game.update_world_lap(0, &polar_positions);
    assert!(
        !game.players[0].went_around,
        "walking round the ice is not sailing round the world",
    );

    let equator: Vec<Pos> = cells
        .iter()
        .filter(|(_, latitude, _)| latitude.abs() < 20f64.to_radians())
        .map(|(pos, _, _)| *pos)
        .collect();
    for pos in &equator {
        game.players[0].explored.insert(*pos);
    }
    game.update_world_lap(0, &equator);
    assert!(
        game.players[0].went_around,
        "a way round at the equator is the real thing",
    );
}
