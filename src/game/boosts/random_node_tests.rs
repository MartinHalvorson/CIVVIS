//! A random free technology or civic is one the player could research now.
use super::*;

fn board(seed: u64) -> Game {
    let mut game = Game::new_full(2, 24, 16, seed, 250, 0, false);
    game.players[0].civ = "Rome".into();
    game
}

#[cfg(any())]
fn a_random_free_node_has_its_prerequisites() {
    for seed in 0..12 {
        let mut game = board(730_200 + seed);
        for technologies in [true, false] {
            for _ in 0..10 {
                let open = if technologies {
                    game.available_techs(0)
                } else {
                    game.available_civics(0)
                };
                let known = |game: &Game| {
                    let player = &game.players[0];
                    if technologies {
                        player.techs.clone()
                    } else {
                        player.civics.clone()
                    }
                };
                let before = known(&game);
                game.complete_random_nodes(0, 1, technologies);
                let gained: Vec<Name> = known(&game).difference(&before).copied().collect();
                assert_eq!(gained.len(), 1, "seed {seed} gains one node");
                assert!(
                    open.contains(&gained[0]),
                    "seed {seed}: {} was not open to research",
                    gained[0]
                );
            }
        }
    }
}

/// Two at once, as the Oxford University gives, are two draws: the second may
/// be a node the first one opened.
#[cfg(any())]
fn the_second_free_node_may_follow_from_the_first() {
    let mut game = board(730_300);
    let last = crate::name!("engineering");
    let first = crate::name!("wheel");
    let others: Vec<Name> = game
        .rules
        .techs
        .keys()
        .copied()
        .filter(|node| *node != last && *node != first)
        .collect();
    game.players[0].techs.extend(others);
    game.complete_random_nodes(0, 2, true);
    assert!(game.players[0].techs.contains(&first));
    assert!(game.players[0].techs.contains(&last));
    // Nothing is left to learn, and asking again is harmless.
    let known = game.players[0].techs.len();
    game.complete_random_nodes(0, 1, true);
    assert_eq!(game.players[0].techs.len(), known);
}
