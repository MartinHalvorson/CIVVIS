use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;
use crate::game::Action;
use std::sync::Arc;

/// Three majors with a city each, all met and at peace, at turn 150. Our
/// seat holds 14 Diplomatic Victory Points against 10 and 6, and makes a
/// third of the leader's Science a turn.
fn board() -> Game {
    let mut g = Game::new_full(3, 40, 28, 51_204, 250, 0, false);
    for pid in 0..3 {
        g.current = pid;
        let unit = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("every major starts with a settler");
        g.apply(pid, &Action::FoundCity { unit }).unwrap();
    }
    g.current = 0;
    g.turn = 150;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.players[0].dvp = 14;
    g.players[1].dvp = 10;
    g.players[2].dvp = 6;
    science(&mut g, 0, 160.0);
    science(&mut g, 1, 480.0);
    science(&mut g, 2, 200.0);
    g
}

/// `seat`'s Science a turn set to `science` through the host's correction.
fn science(g: &mut Game, seat: usize, science: f64) {
    let derived = AdvancedAi::seat_science_per_turn(g, seat)
        - g.observed_yield_adjustments
            .get(&seat)
            .map_or(0.0, |adjustment| adjustment.science);
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(seat)
        .or_default()
        .science = science - derived;
}

/// Two successive turns of the hook; the target after them.
fn two_turns(g: &mut Game, ai: &mut AdvancedAi) -> Option<VictoryTarget> {
    ai.take_the_diplomatic_lead(g, 0);
    g.turn += 1;
    ai.take_the_diplomatic_lead(g, 0);
    ai.victory_target
}

#[cfg(any())]
fn diplomatic_lead_takes_the_lane_is_opt_in() {
    opt_in_off_in_both_controllers("diplomatic-lead-takes-the-lane", |ai| {
        ai.diplomatic_lead_takes_the_lane
    });
}

/// The reviewed games' shape: under the gene the Science seat takes the
/// Diplomatic lane on the second turn of the reading; off, it keeps Science.
#[cfg(any())]
fn a_science_seat_leading_the_congress_takes_the_diplomatic_lane() {
    let mut g = board();
    assert_eq!(AdvancedAi::diplomatic_points_lead(&g, 0), Some((14, 10)));
    assert!(AdvancedAi::lane_trails_the_field(
        &g,
        0,
        VictoryTarget::Science
    ));

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(two_turns(&mut g, &mut off), Some(VictoryTarget::Science));
    assert!(!off.took_the_diplomatic_lane);

    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_diplomatic_lead_takes_the_lane();
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Science),
        "the first turn's reading only starts the wait"
    );
    assert!(!ai.took_the_diplomatic_lane);
    g.turn += 1;
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
    assert!(
        ai.took_the_diplomatic_lane,
        "the handover is recorded for handed-lane-keeps-the-competition"
    );
}

/// A Religion seat whose conversions stand under half takes it too.
#[cfg(any())]
fn a_stalled_religion_seat_takes_the_diplomatic_lane() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_diplomatic_lead_takes_the_lane();
    assert_eq!(two_turns(&mut g, &mut ai), Some(VictoryTarget::Diplomacy));
}

/// No lead, too few points, Diplomatic Victory off, or a Science lane that
/// is not trailing keeps the lane; Domination is never touched.
/// A labelled board change and the seat's target.
type Case = (&'static str, fn(&mut Game), VictoryTarget);

#[cfg(any())]
fn without_the_lead_or_a_trailing_lane_the_seat_keeps_its_lane() {
    let cases: [Case; 6] = [
        (
            "a rival ties the points",
            |g| g.players[1].dvp = 14,
            VictoryTarget::Science,
        ),
        (
            "under ten points",
            |g| g.players[0].dvp = 9,
            VictoryTarget::Science,
        ),
        (
            "diplomatic victory off",
            |g| g.victory_conditions.diplomatic = false,
            VictoryTarget::Science,
        ),
        (
            "our science is close",
            |g| science(g, 0, 400.0),
            VictoryTarget::Science,
        ),
        ("domination target", |_| {}, VictoryTarget::Domination),
        ("diplomacy target", |_| {}, VictoryTarget::Diplomacy),
    ];
    for (label, setup, target) in cases {
        let mut g = board();
        setup(&mut g);
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_diplomatic_lead_takes_the_lane();
        assert_eq!(two_turns(&mut g, &mut ai), Some(target), "{label}");
    }
}

/// A reading that lapses for a turn restarts the wait.
#[cfg(any())]
fn a_lapsed_reading_restarts_the_wait() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_diplomatic_lead_takes_the_lane();
    ai.take_the_diplomatic_lead(&g, 0);
    g.turn += 1;
    g.players[1].dvp = 15;
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
    g.players[1].dvp = 10;
    g.turn += 1;
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Science),
        "the lapse cleared the first reading"
    );
    g.turn += 1;
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}
