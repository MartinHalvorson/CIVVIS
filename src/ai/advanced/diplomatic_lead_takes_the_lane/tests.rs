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

/// No lead, too few points, Diplomatic Victory off, or a Science lane that
/// is not trailing keeps the lane; Domination is never touched.
/// A labelled board change and the seat's target.
type Case = (&'static str, fn(&mut Game), VictoryTarget);
