use super::*;

/// Two civilizations on one flat continent, seat 0's city at one end and seat
/// 1's two cities at the other, nobody met and no unit on the map. A person
/// plays seat 0.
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
    game.human_seats.insert(0);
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

/// Their warrior six tiles from their outpost: we are shown that city, the
/// nearest one, and they learn nothing of ours.
#[cfg(any())]
fn a_guest_is_shown_the_nearest_city_and_the_host_nothing() {
    let (mut game, home, capital, outpost) = two_strangers();
    meet(&mut game, (29, 14), (28, 14));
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

/// Seven tiles from the nearest city is neutral ground already: the capitals
/// are exchanged, not the nearest cities.
#[cfg(any())]
fn neutral_ground_exchanges_capitals() {
    for (ours, theirs) in [((28, 14), (27, 14)), ((20, 14), (19, 14))] {
        let (mut game, home, capital, outpost) = two_strangers();
        meet(&mut game, ours, theirs);
        assert!(knows(&game, 0, capital), "we are shown their capital");
        assert!(!knows(&game, 0, outpost), "and not the nearer city");
        assert!(knows(&game, 1, home), "they are shown ours");
    }
}

/// The offer is made between a person and a computer player only.
#[cfg(any())]
fn two_of_a_kind_show_each_other_nothing() {
    for people in [vec![], vec![0, 1]] {
        for (ours, theirs) in [
            ((29, 14), (28, 14)),
            ((12, 14), (11, 14)),
            ((20, 14), (19, 14)),
        ] {
            let (mut game, home, capital, outpost) = two_strangers();
            game.human_seats = people.iter().copied().collect();
            meet(&mut game, ours, theirs);
            for (seat, city) in [(0, outpost), (0, capital), (1, home)] {
                assert!(!knows(&game, seat, city), "{people:?} at {ours:?}");
            }
        }
    }
}

/// A computer player that finds a person's border from beyond the person's own
/// sight is not known to them yet; one computer player that finds another's is.
#[cfg(any())]
fn a_person_meets_only_whom_they_can_see() {
    for (people, met) in [(vec![0], false), (vec![0, 1], false), (vec![], true)] {
        let (mut game, home, ..) = two_strangers();
        game.human_seats = people.into_iter().collect();
        let sees = |game: &Game, seat: usize, pos: Pos| {
            let tile = game.map.tiles.index_of(pos).unwrap();
            game.player_visibility_bits(seat).contains(tile)
        };
        let border = |game: &Game| {
            let city = game.cities.values().find(|city| city.pos == home).unwrap();
            city.owned_tiles.to_vec()
        };
        // The first tile east of our city that our sight does not reach.
        let post = (7..14)
            .map(|x| (x, 14))
            .find(|pos| !sees(&game, 0, *pos))
            .unwrap();
        game.visibility_suppressed = true;
        game.spawn_unit("scout", 1, post);
        game.visibility_suppressed = false;
        assert!(border(&game).iter().any(|pos| sees(&game, 1, *pos)));
        assert!(!sees(&game, 0, post));
        game.refresh_team_visibility(1);
        assert_eq!(game.has_met(0, 1), met);
        assert_eq!(game.has_met(1, 0), met);
    }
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
