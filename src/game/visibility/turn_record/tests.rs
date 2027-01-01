use super::*;

/// Flat ground without a unit on it, and a place to start from.
fn board() -> (Game, Pos) {
    let mut g = Game::new_full(2, 28, 18, 91_005, 40, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    g.set_fog_memory(true);
    g.current = 0;
    let home = (g.map.tiles.keys().copied())
        .find(|pos| g.wdisk(*pos, 4).len() == 61)
        .unwrap();
    (g, home)
}

fn east(g: &Game, from: Pos, steps: i32) -> Pos {
    crate::hex::canon((from.0 + steps, from.1), g.map.width)
}

/// A pass over all that the first seat sees, which leaves what a look at every unit says.
/// Whether it had to look at new ground alone.
fn pass(g: &mut Game) -> bool {
    let (_, visible) = g.vision_frame_cached_with_shared_key(0, None);
    let stood = (g.remembered_under.first())
        .is_some_and(|under| g.turn_record_stands(0, &under.turn_record));
    let anew = g.contacts_anew(0, &visible);
    g.record_turn_visibility(0, &visible, (0, visible.words().len()));
    assert!(g.players[0].turn_units == anew);
    stood
}

fn on_record(g: &Game, unit: u32) -> bool {
    g.players[0].turn_units.contains_key(&unit)
}

#[test]
fn a_walk_and_a_purchase_leave_the_record_standing() {
    let (mut g, home) = board();
    let walker = g.spawn_unit("warrior", 0, home);
    let guard = g.spawn_unit("warrior", 1, east(&g, home, -2));
    let far = g.spawn_unit("warrior", 1, east(&g, home, 7));
    pass(&mut g);
    assert!(on_record(&g, guard) && !on_record(&g, far));
    for step in 1..=5 {
        g.players[0].gold += 10.0;
        g.relocate(walker, east(&g, home, step));
        assert!(pass(&mut g), "step {step}");
    }
    assert!(on_record(&g, guard) && on_record(&g, far));

    // The guard leaves under fog, which only its old place in sight again can tell.
    g.relocate(guard, east(&g, home, 14));
    assert!(!pass(&mut g));
    for step in (0..5).rev() {
        assert!(on_record(&g, guard), "step {step}");
        g.relocate(walker, east(&g, home, step));
        assert!(pass(&mut g), "step {step}");
    }
    assert!(!on_record(&g, guard) && on_record(&g, far));

    // End Turn empties the record while nothing on the board has changed.
    g.relocate(walker, east(&g, home, 5));
    pass(&mut g);
    g.players[0].turn_visible.clear();
    g.players[0].turn_units.clear();
    pass(&mut g);
    assert!(on_record(&g, far));
}

#[test]
fn an_aircraft_on_patrol_is_written_down_where_it_flies() {
    let (mut g, home) = board();
    let walker = g.spawn_unit("warrior", 0, home);
    let base = east(&g, home, 12);
    g.spawn_unit("warrior", 0, east(&g, base, 1));
    let fighter = g.spawn_unit("biplane", 1, base);
    pass(&mut g);
    assert!(on_record(&g, fighter), "at its base");

    let over = east(&g, home, 4);
    let unit = g.units.get_mut(&fighter).unwrap();
    unit.air_patrol = true;
    unit.air_patrol_pos = Some(over);
    pass(&mut g);
    assert!(!on_record(&g, fighter), "neither at its base nor in sight");
    for (step, seen) in [(1, false), (2, true), (0, true), (1, true)] {
        g.relocate(walker, east(&g, home, step));
        assert!(pass(&mut g), "step {step}");
        assert_eq!(on_record(&g, fighter), seen, "step {step}");
    }
}

#[test]
fn a_submarine_is_on_record_while_it_is_made_out() {
    let (mut g, home) = board();
    let sea = east(&g, home, 3);
    g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("ocean");
    let walker = g.spawn_unit("warrior", 0, home);
    let raider = g.spawn_unit("submarine", 1, sea);
    pass(&mut g);
    for (step, made_out) in [(1, false), (2, true), (1, false), (2, true)] {
        g.relocate(walker, east(&g, home, step));
        pass(&mut g);
        assert_eq!(on_record(&g, raider), made_out, "step {step}");
    }
}
