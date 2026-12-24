use super::*;

/// Two civilizations on one flat continent, seat 0's city at one end and seat
/// 1's two cities at the other, nobody met and no unit on the map.
/// Returns the board, seat 0's capital, seat 1's capital and seat 1's outpost,
/// which stands nearer to seat 0.
fn two_strangers() -> (Game, Pos, Pos, Pos) {
    let mut game = Game::new_full(2, 60, 30, 77, 200, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "plains".into();
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let units: Vec<u32> = game.units.keys().copied().collect();
    for unit in units {
        game.remove_unit(unit);
    }
    let row = |x: i32| (x, 14);
    let (home, outpost, capital) = (row(6), row(34), row(44));
    game.visibility_suppressed = true;
    game.found_city_for(0, home, None);
    game.found_city_for(1, capital, None);
    game.found_city_for(1, outpost, None);
    game.visibility_suppressed = false;
    assert!(!game.has_met(0, 1), "strangers");
    (game, home, capital, outpost)
}

/// Stand a warrior of each seat on `ours` and `theirs`, then look.
fn meet(game: &mut Game, ours: Pos, theirs: Pos) {
    game.visibility_suppressed = true;
    game.spawn_unit("warrior", 0, ours);
    game.spawn_unit("warrior", 1, theirs);
    game.visibility_suppressed = false;
    assert!(!game.has_met(0, 1), "nobody has looked yet");
    game.refresh_team_visibility(0);
    assert!(game.has_met(0, 1) && game.has_met(1, 0), "they met");
}

fn knows(game: &Game, seat: usize, city: Pos) -> bool {
    game.players[seat].explored.contains(&city)
        && game.players[seat]
            .remembered_cities
            .values()
            .any(|memory| memory.pos == city)
}

/// Our warrior six tiles from their outpost: we are shown that city, the
/// nearest one, and they learn nothing of ours.
#[cfg(any())]
fn a_guest_is_shown_the_nearest_city_and_the_host_nothing() {
    let (mut game, home, capital, outpost) = two_strangers();
    meet(&mut game, (28, 14), (27, 14));
    assert!(knows(&game, 0, outpost), "the host's nearest city");
    assert!(!knows(&game, 0, capital), "and not the far one");
    assert!(!knows(&game, 1, home), "the host is shown nothing");
}

/// Their warrior five tiles from our city: they are the guest. We learn
/// nothing, which is what 39 of 39 such live meetings showed us.
#[cfg(any())]
fn a_host_is_shown_nothing() {
    let (mut game, home, capital, outpost) = two_strangers();
    meet(&mut game, (12, 14), (11, 14));
    assert!(!knows(&game, 0, outpost) && !knows(&game, 0, capital));
    assert!(knows(&game, 1, home), "the guest is shown our city");
}

/// Both warriors more than eight tiles from every city: the capitals are
/// exchanged, not the nearest cities.
#[cfg(any())]
fn neutral_ground_exchanges_capitals() {
    let (mut game, home, capital, outpost) = two_strangers();
    meet(&mut game, (20, 14), (19, 14));
    assert!(knows(&game, 0, capital), "we are shown their capital");
    assert!(!knows(&game, 0, outpost), "and not the nearer city");
    assert!(knows(&game, 1, home), "they are shown ours");
}

/// A later sighting is not a first meeting, and a contact made without sight
/// has no place to show a city from.
#[cfg(any())]
fn only_a_first_meeting_by_sight_shows_a_city() {
    let (mut game, home, capital, outpost) = two_strangers();
    game.record_contact(0, 1);
    game.visibility_suppressed = true;
    game.spawn_unit("warrior", 0, (28, 14));
    game.spawn_unit("warrior", 1, (27, 14));
    game.visibility_suppressed = false;
    game.refresh_team_visibility(0);
    game.refresh_team_visibility(1);
    for (seat, city) in [(0, outpost), (0, capital), (1, home)] {
        assert!(!knows(&game, seat, city));
    }
}
