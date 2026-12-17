//! `camps-close-the-age`: ClearCamp rows close a first-era Age gap.

use super::tests::{at, flat_board};
use super::*;

fn row(ai: &AdvancedAi, key: ObjectiveKey) -> Option<&Objective> {
    ai.objective_board().rows.iter().find(|row| row.key == key)
}

#[test]
fn camps_close_the_age_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.camps_close_the_age, "an opt-in ships off");
    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "camps_close_the_age"));
    super::super::test_support::opt_in_off_in_both_controllers("camps-close-the-age", |ai| {
        ai.camps_close_the_age
    });
}

/// Past the Medieval era a destroyed camp scores no Moment, so the gene
/// stands down even two short.
#[test]
fn past_the_medieval_era_a_camp_closes_no_age() {
    let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
    g.players[0].normal_age_threshold = 11;
    g.players[0].era_score = 9;
    let mut ai = AdvancedAi::new();
    ai.enable_camps_close_the_age();
    assert_eq!(ai.camp_age_short(&g, 0), Some(2));
    g.world_era = 4;
    assert_eq!(
        ai.camp_age_short(&g, 0),
        None,
        "the Moment does not score in the Renaissance"
    );
}
