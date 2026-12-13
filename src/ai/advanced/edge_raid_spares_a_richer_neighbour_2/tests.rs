use super::AdvancedAi;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Game;
use std::sync::Arc;

const TAG: &str = "edge-raid-spares-a-richer-neighbour-2";

/// Two majors without cities, each making `ours` and `theirs` Production a
/// turn through the mirror's observed adjustment (the host's public figure
/// on the live board).
fn producing(ours: f64, theirs: f64) -> Game {
    let mut game = Game::new_full(2, 24, 16, 8_131, 250, 0, false);
    for (pid, production) in [(0, ours), (1, theirs)] {
        Arc::make_mut(&mut game.observed_yield_adjustments).insert(
            pid,
            crate::rules::Yields {
                production,
                ..Default::default()
            },
        );
    }
    game
}

fn spare() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_edge_raid_spares_a_richer_neighbour_2();
    ai
}

#[test]
fn edge_raid_spares_a_richer_neighbour_2_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.edge_raid_spares_a_richer_neighbour_2);
}

/// Live: the Ottoman duel was raided at 37 Production against 40 and the
/// Maya duel at 36 against 50; the duel raided at 139 against England's 43
/// went on to a Conquest victory.
#[test]
fn a_neighbour_that_out_produces_us_is_spared() {
    assert!(spare().edge_raid_spares_the_richer_producer(&producing(37.0, 40.0), 0, 1));
    assert!(spare().edge_raid_spares_the_richer_producer(&producing(36.0, 50.0), 0, 1));
    assert!(!spare().edge_raid_spares_the_richer_producer(&producing(139.0, 43.0), 0, 1));
    assert!(
        !spare().edge_raid_spares_the_richer_producer(&producing(40.0, 40.0), 0, 1),
        "an equal neighbour is not richer"
    );
    assert!(
        !AdvancedAi::new().edge_raid_spares_the_richer_producer(&producing(37.0, 40.0), 0, 1),
        "off, nothing is spared"
    );
}

/// A live board whose host reports no Production for the neighbour (the
/// mirror leaves the term at zero) has no reading, and spares nothing.
#[test]
fn without_a_reading_nothing_is_spared() {
    let game = producing(10.0, 0.0);
    assert_eq!(AdvancedAi::rival_production_reading(&game, 1), None);
    assert!(!spare().edge_raid_spares_the_richer_producer(&game, 0, 1));
}

/// The score reading is version 1's: a neighbour far ahead of us on score
/// but making less Production is not spared by this gene.
#[test]
fn score_alone_spares_nothing() {
    let mut game = producing(60.0, 50.0);
    Arc::make_mut(&mut game.observed_score).insert(0, 101);
    Arc::make_mut(&mut game.observed_score).insert(1, 400);
    assert!(!spare().edge_raid_spares_the_richer_producer(&game, 0, 1));
}
