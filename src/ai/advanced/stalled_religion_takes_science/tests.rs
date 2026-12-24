use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;
use std::sync::Arc;

/// Six majors with founded capitals, our seat on the Religion target with a
/// religion of its own that holds our majority, every rival on another
/// faith, the clock at the hand-over turn.
fn stalled() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(6, 60, 40, 936_511, 650, 0, false);
    for pid in 0..g.players.len() {
        if let Some(settler) = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
        {
            let _ = g.apply(pid, &Action::FoundCity { unit: settler });
        }
    }
    g.players[0].religion = Some("buddhism".to_string());
    let majors: Vec<usize> = (0..g.players.len())
        .filter(|pid| !g.players[*pid].is_minor && !g.players[*pid].is_barbarian)
        .collect();
    let majority = Arc::make_mut(&mut g.observed_majority_religion);
    for pid in majors {
        majority.insert(
            pid,
            if pid == 0 { "buddhism" } else { "orthodoxy" }.to_string(),
        );
    }
    g.turn = g.standard_duration(STALLED_RELIGION_STANDARD);
    (g, AdvancedAi::targeting(VictoryTarget::Religion))
}

#[test]
fn stalled_religion_takes_science_is_opt_in() {
    opt_in_off_in_both_controllers("stalled-religion-takes-science", |ai| {
        ai.stalled_religion_takes_science
    });
}

/// No rival follows our religion at the hand-over turn: under the gene the
/// seat retargets to Science and journals why; off, it keeps Religion.
#[test]
fn a_religion_no_rival_follows_plays_science() {
    let (g, mut ai) = stalled();
    assert_eq!(ai.rival_majorities_of_our_religion(&g, 0), Some(0));
    ai.hand_over_a_stalled_religion(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "off");
    ai.enable_stalled_religion_takes_science();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai.hand_over_a_stalled_religion(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
    assert!(
        ai.journal()
            .since(0)
            .thoughts
            .iter()
            .any(|thought| thought.detail.contains("stalled-religion-takes-science")),
        "the hand-over is journalled"
    );
}

/// Before the turn, with one rival converted, without a religion, or on
/// another target, the lane is kept.
#[test]
fn an_early_turn_a_converted_rival_or_another_lane_keeps_the_target() {
    let (mut g, mut ai) = stalled();
    ai.enable_stalled_religion_takes_science();
    g.turn -= 1;
    ai.hand_over_a_stalled_religion(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "early");

    let (mut g, mut ai) = stalled();
    ai.enable_stalled_religion_takes_science();
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, "buddhism".to_string());
    assert_eq!(ai.rival_majorities_of_our_religion(&g, 0), Some(1));
    ai.hand_over_a_stalled_religion(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Religion),
        "a rival follows"
    );

    let (mut g, mut ai) = stalled();
    ai.enable_stalled_religion_takes_science();
    g.players[0].religion = None;
    ai.hand_over_a_stalled_religion(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Religion),
        "no religion"
    );

    let (g, mut ai) = stalled();
    ai.enable_stalled_religion_takes_science();
    ai.retarget(VictoryTarget::Culture);
    ai.hand_over_a_stalled_religion(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "another lane"
    );
}
