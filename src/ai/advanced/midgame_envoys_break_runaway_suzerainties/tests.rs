use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

#[test]
fn break_runaway_suzerainties_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("midgame-envoys-break-runaway-suzerainties", |ai| {
        ai.midgame_envoys_break_runaway_suzerainties
    });
}

#[test]
fn runaway_suzerain_flip_scores_high_while_off_and_frozen_stay_zero() {
    let mut g = Game::new_full(4, 24, 16, 82_303, 250, 2, false);
    let minor = g
        .players
        .iter()
        .find(|p| p.is_city_state() && p.alive)
        .map(|p| p.id)
        .expect("city-state");
    g.record_contact(0, 1);
    g.record_contact(0, minor);
    g.record_contact(1, minor);
    g.players[1].dvp = 14;
    g.players[0].envoys_free = 2;
    g.players[1].envoys.push((minor, 3));
    g.players[0].envoys.push((minor, 2));
    g.board_written();

    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_midgame_envoys_break_runaway_suzerainties();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    assert_eq!(stock.runaway_suzerain_flip_bonus(&g, 0, minor, 2), 0);
    assert_eq!(frozen.runaway_suzerain_flip_bonus(&g, 0, minor, 2), 0);
    assert!(
        ai.runaway_suzerain_flip_bonus(&g, 0, minor, 2) >= 120,
        "breaking a 14-DVP runaway Suzerain within 2 envoys should earn a strong swing bonus"
    );
}
