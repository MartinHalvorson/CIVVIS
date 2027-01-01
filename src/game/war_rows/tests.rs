use super::*;
use crate::game::{pair, PlayOnMode};

/// Every pair and every row, asked thrice: unkept, as it is being kept, and kept.
fn assert_as_unkept(game: &Game, after: &str) {
    let seats = game.players.len();
    for _ in 0..3 {
        for a in 0..=seats {
            for b in 0..=seats {
                let expected = a != b && game.is_at_war_uncached(a, b);
                assert_eq!(game.is_at_war(a, b), expected, "{a} and {b} after {after}");
            }
        }
    }
    let rows = game.war_rows().expect("the rows hold");
    assert_ne!(rows.known.get(), 0, "after {after}");
    for seat in 0..=seats {
        let expected = game.war_mask_for(seat);
        assert_eq!(game.war_mask_cached(seat), expected, "{seat} after {after}");
    }
    assert_eq!(rows.known.get(), (1 << seats) - 1, "after {after}");
}

/// Three civilizations, two city-states and the barbarians.
fn board() -> Game {
    Game::new_full(3, 30, 20, 7_100, 200, 2, true)
}

fn city_states(game: &Game) -> Vec<usize> {
    let states = game.players.iter().filter(|seat| seat.is_city_state());
    states.map(|seat| seat.id).collect()
}

#[test]
fn a_row_ends_with_whatever_decides_it() {
    let mut game = board();
    let [first, second] = city_states(&game)[..] else {
        panic!("two city-states");
    };
    assert_as_unkept(&game, "the start");

    game.at_war.insert(pair(0, 1));
    assert_as_unkept(&game, "a declaration of war");
    assert!(game.is_at_war(1, 0) && !game.is_at_war(0, first));

    game.players[1].envoys.push((first, 4));
    assert_as_unkept(&game, "a city-state taking a Suzerain");
    assert!(game.is_at_war(0, first) && !game.is_at_war(0, second));

    game.players[2].envoys.push((first, 6));
    assert_as_unkept(&game, "a city-state changing its Suzerain");
    assert!(!game.is_at_war(0, first));

    game.at_war.insert(pair(2, second));
    assert_as_unkept(&game, "a war with a city-state");
    assert!(game.is_at_war(first, second));

    let free = game.ensure_free_city_player();
    assert_as_unkept(&game, "a Free City");
    assert!(game.is_at_war(0, free));

    game.at_war.insert((2, 0));
    assert_as_unkept(&game, "a pair out of order");
    assert!(!game.is_at_war(0, 2));
    game.at_war.remove(&(2, 0));

    game.players[0].team = Some(1);
    game.players[1].team = Some(1);
    assert_as_unkept(&game, "a team");
    assert!(!game.is_at_war(0, 1));
    game.players[1].team = None;
    assert_as_unkept(&game, "a team broken up");
    assert!(game.is_at_war(0, 1));

    let barbarians = game.barb_pid.take().expect("barbarians");
    assert_as_unkept(&game, "barbarians gone");
    game.barb_pid = Some(barbarians);
    assert_as_unkept(&game, "barbarians back");
    assert!(game.is_at_war(0, barbarians));

    game.players[2].alive = false;
    assert_as_unkept(&game, "a civilization's end");
    game.turn += 1;
    assert_as_unkept(&game, "a turn");
    game.at_war.remove(&pair(0, 1));
    assert_as_unkept(&game, "peace");
    assert!(!game.is_at_war(0, 1));
}

/// Played on to the last civilization, all of them are at war at once.
#[test]
fn a_row_ends_when_the_world_is_played_to_the_last_civilization() {
    let mut game = board();
    for seat in 0..3 {
        let unit = game.player_unit_ids(seat)[0];
        let center = game.units[&unit].pos;
        game.found_city_for(seat, center, None);
    }
    assert_as_unkept(&game, "the start");
    assert!(game.set_winner(0, "science"));
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    assert!(game.plays_to_the_last_civ());
    assert_as_unkept(&game, "play to the last civilization");
    assert!(game.is_at_war(0, 2) && game.is_at_war(1, 2));
}

/// Two boards that part keep their own rows, whichever of them goes to war.
#[test]
fn a_copied_board_asks_for_itself() {
    let mut game = board();
    assert_as_unkept(&game, "the start");
    let mut copy = game.clone();
    assert!(copy.memo.war_rows.get().is_none());
    copy.at_war.insert(pair(0, 1));
    assert_as_unkept(&copy, "a war on the copy");
    assert!(copy.is_at_war(0, 1) && !game.is_at_war(0, 1));
    game.at_war.insert(pair(1, 2));
    assert_as_unkept(&game, "another war on the board");
    assert!(!copy.is_at_war(1, 2) && !game.is_at_war(0, 1));
}

/// Rows say nothing in a world with more seats than a row has bits.
#[test]
fn a_larger_world_asks_each_pair() {
    let mut game = board();
    while game.players.len() <= SEATS {
        let mut seat = game.players[0].clone();
        seat.id = game.players.len();
        game.players.push(seat);
    }
    game.at_war.insert((0, SEATS));
    for _ in 0..3 {
        assert!(game.is_at_war(0, SEATS) && game.is_at_war(SEATS, 0));
        assert!(!game.is_at_war(0, 1));
    }
    assert_eq!(game.war_mask_cached(0), None);
    assert!(game.war_rows().is_none());
}
