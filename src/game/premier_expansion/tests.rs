//! Land routes, the turn limit and settlement separation.
use super::*;

fn line(end: i32) -> Game {
    let mut game = Game::new_full(2, 44, 18, 501, 250, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "ocean".into();
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    for x in 4..=end {
        let tile = game.map.tiles.get_mut(&(x, 6)).unwrap();
        tile.terrain = "grassland".into();
    }
    game
}

const START: Pos = (4, 6);

#[cfg(any())]
fn ordinary_settler_must_have_movement_left_on_turn_seven() {
    assert_eq!(arrival(11, 1.0, false), 12);
    assert_eq!(arrival(11, 1.0, true), 14);
    assert_eq!(arrival(10, 3.0, false), 12);
    assert_eq!(arrival(12, 1.0, false), LIMIT);
    let mut game = line(18);
    for x in 8..=16 {
        game.map.tiles.get_mut(&(x, 6)).unwrap().feature = Some("oasis".into());
    }
    // Oasis itself blocks founding. It is still traversable.
    assert_eq!(
        sites(&game, START, &[START], 1),
        Some(vec![Site {
            pos: (17, 6),
            turn: 7
        }])
    );
    game.map.tiles.get_mut(&(17, 6)).unwrap().hills = true;
    assert_eq!(sites(&game, START, &[START], 1), None);
    game.map.tiles.get_mut(&(17, 6)).unwrap().hills = false;
    game.map.set_river_edge((16, 6), (17, 6), true);
    assert_eq!(sites(&game, START, &[START], 1), None);
}

#[cfg(any())]
fn a_blocked_or_embarked_route_does_not_witness_expansion() {
    let mut game = line(16);
    assert_eq!(sites(&game, START, &[START], 3).unwrap().len(), 3);
    assert!(sites(&game, START, &[START, (11, 6)], 2).is_none());
    for terrain in ["mountain", "coast", "lake"] {
        game.map.tiles.get_mut(&(11, 6)).unwrap().terrain = terrain.into();
        assert!(sites(&game, START, &[START], 2).is_none());
    }
    game.map.tiles.get_mut(&(11, 6)).unwrap().terrain = "grassland".into();
    game.map.tiles.get_mut(&(11, 6)).unwrap().owner_city = Some(12);
    assert!(sites(&game, START, &[START], 2).is_none());
}

#[cfg(any())]
fn skip_the_nearest_site_if_it_would_block_both_alternatives() {
    let game = line(18);
    let site = |x| Site {
        pos: (x, 6),
        turn: 4,
    };
    let choices = [site(10), site(8), site(12)];
    let mut picked = Vec::new();
    assert!(choose(&game, &choices, 2, &mut picked));
    assert_eq!(picked, [site(8), site(12)]);
}
