use super::{AdvancedAi, EDGE_RAID_SCORE_SHARE};
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Game;
use std::sync::Arc;

const TAG: &str = "edge-raid-spares-a-richer-neighbour";

/// Two majors with the host's scores `ours` and `theirs`.
fn scored(ours: i64, theirs: i64) -> Game {
    let mut game = Game::new_full(2, 24, 16, 8_131, 250, 0, false);
    Arc::make_mut(&mut game.observed_score).insert(0, ours);
    Arc::make_mut(&mut game.observed_score).insert(1, theirs);
    game
}

fn spare() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_edge_raid_spares_a_richer_neighbour();
    ai
}

#[cfg(any())]
fn edge_raid_spares_a_richer_neighbour_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.edge_raid_spares_a_richer_neighbour);
}

/// The line the module text states.
#[cfg(any())]
fn the_score_share_is_three_quarters() {
    assert_eq!(EDGE_RAID_SCORE_SHARE, 0.75);
}

/// Live: the Maya duel was raided at 0.73 times their score, Australia at
/// 0.54; the King game won after a raid read 0.76.
#[cfg(any())]
fn a_neighbour_over_four_thirds_of_our_score_is_spared() {
    assert!(spare().edge_raid_spares_the_richer(&scored(101, 138), 0, 1));
    assert!(spare().edge_raid_spares_the_richer(&scored(421, 779), 0, 1));
    assert!(!spare().edge_raid_spares_the_richer(&scored(76, 100), 0, 1));
    assert!(!spare().edge_raid_spares_the_richer(&scored(75, 100), 0, 1));
    assert!(!spare().edge_raid_spares_the_richer(&scored(456, 273), 0, 1));
    assert!(
        !AdvancedAi::new().edge_raid_spares_the_richer(&scored(101, 138), 0, 1),
        "off, nothing is spared"
    );
}

/// A neighbour the host scores at zero (a game's first turns) is no reason
/// to spare it.
#[cfg(any())]
fn a_zero_score_spares_nothing() {
    assert!(!spare().edge_raid_spares_the_richer(&scored(0, 0), 0, 1));
}
