use crate::ai::advanced::passage_waits_past_the_opening::PassageHold;
use crate::ai::advanced::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::ai::Ai;
use crate::game::Game;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// Two majors who have met, both holding Early Empire and Gold, on Online
/// speed, at `turn`; the seat fields `ours` military and the rival `theirs`.
/// The host counts `racer_cities` cities for the rival, none of them seen.
fn racer_board(turn: u32, ours: f64, theirs: f64, racer_cities: usize) -> Game {
    let mut game = Game::new_full(2, 18, 10, 79_004, 200, 0, false);
    game.game_speed = GameSpeed::Online;
    game.record_contact(0, 1);
    game.turn = turn;
    for pid in 0..2 {
        // A treasury counts toward military power
        // (`MILITARY_TREASURY_SHARE`): enough for the deal, under the
        // powers each test pins.
        game.players[pid].gold = 300.0;
        game.players[pid].gold_per_turn = 10.0;
        game.players[pid]
            .civics
            .insert(crate::name!("early_empire"));
    }
    let power = Arc::make_mut(&mut game.observed_military_power);
    power.insert(0, ours);
    power.insert(1, theirs);
    Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(racer_cities);
    game
}

/// A seat on `target` with the passage gate and the racer chart on, and this
/// gene on or off.
fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_passage_waits_past_the_opening();
    ai.enable_denial_charts_the_racer();
    if gene {
        ai.enable_racer_chart_buys_the_passage();
    }
    ai
}

fn stronger(theirs: f64, ours: f64) -> Option<PassageHold> {
    Some(PassageHold::Stronger { theirs, ours })
}

#[cfg(any())]
fn an_unseen_racer_waives_the_military_hold_but_not_the_opening() {
    let board = racer_board(120, 100.0, 300.0, 3);
    assert_eq!(
        seat(VictoryTarget::Culture, true).denial_racer(&board, 0),
        Some(1)
    );
    assert_eq!(
        seat(VictoryTarget::Culture, false).passage_hold(&board, 0, 1),
        stronger(300.0, 100.0),
        "off: a rival at 3x is held"
    );
    for target in [VictoryTarget::Culture, VictoryTarget::Domination] {
        let ai = seat(target, true);
        assert_eq!(ai.passage_hold(&board, 0, 1), None, "{target:?}");
        assert!(ai.passage_holds(&board, 0).is_empty(), "{target:?}");
    }
    // The opening clause stays: no passage before turn 80 Online.
    let opening = racer_board(79, 100.0, 300.0, 3);
    assert_eq!(
        seat(VictoryTarget::Culture, true).passage_hold(&opening, 0, 1),
        Some(PassageHold::Opening { until: 80 })
    );
}

#[cfg(any())]
fn the_hold_returns_once_the_chart_closes() {
    let ai = seat(VictoryTarget::Culture, true);
    // Every city of the racer is known (the host counts none we lack).
    assert_eq!(
        ai.passage_hold(&racer_board(120, 100.0, 300.0, 0), 0, 1),
        stronger(300.0, 100.0)
    );
    // Before turn 100 Online with no rival on the Science clock, the chart
    // has not opened.
    assert_eq!(
        ai.passage_hold(&racer_board(90, 100.0, 300.0, 3), 0, 1),
        stronger(300.0, 100.0)
    );
    // Science Victory off: there is no racer to chart.
    let mut no_science = racer_board(120, 100.0, 300.0, 3);
    no_science.victory_conditions.science = false;
    assert_eq!(ai.passage_hold(&no_science, 0, 1), stronger(300.0, 100.0));
    // A Religion seat does not chart the racer.
    assert_eq!(
        seat(VictoryTarget::Religion, true).passage_hold(&racer_board(120, 100.0, 300.0, 3), 0, 1),
        stronger(300.0, 100.0)
    );
    // Without `denial-charts-the-racer` the gene has nothing to read.
    let mut no_chart = seat(VictoryTarget::Culture, true);
    no_chart.disable_denial_charts_the_racer();
    assert_eq!(
        no_chart.passage_hold(&racer_board(120, 100.0, 300.0, 3), 0, 1),
        stronger(300.0, 100.0)
    );
    // Without the passage gate nothing is held either way.
    let mut no_gate = seat(VictoryTarget::Culture, true);
    no_gate.disable_passage_waits_past_the_opening();
    assert_eq!(
        no_gate.passage_hold(&racer_board(120, 100.0, 300.0, 3), 0, 1),
        None
    );
}

#[cfg(any())]
fn the_trade_slot_buys_the_passage_while_the_racer_is_unseen() {
    // Turn 102 is a six-turn trade slot of seat 0 past turn 100 Online.
    let mut off = racer_board(102, 100.0, 300.0, 3);
    seat(VictoryTarget::Culture, false).strategic_bilateral_trade(
        &mut off,
        0,
        None,
        GrandStrategy::Expansion,
    );
    assert!(
        !off.has_open_borders(0, 1),
        "off: a rival at 3x is not paid for passage"
    );

    let mut on = racer_board(102, 100.0, 300.0, 3);
    seat(VictoryTarget::Culture, true).strategic_bilateral_trade(
        &mut on,
        0,
        None,
        GrandStrategy::Expansion,
    );
    assert!(
        on.has_open_borders(0, 1),
        "on: the racer chart buys the passage"
    );

    // Every city known: the hold is back and the slot buys nothing.
    let mut seen = racer_board(102, 100.0, 300.0, 0);
    seat(VictoryTarget::Culture, true).strategic_bilateral_trade(
        &mut seen,
        0,
        None,
        GrandStrategy::Expansion,
    );
    assert!(!seen.has_open_borders(0, 1));
}

#[cfg(any())]
fn a_waived_turn_journals_the_racer_and_the_rivals() {
    let board = racer_board(120, 100.0, 300.0, 3);
    let mut ai = seat(VictoryTarget::Culture, true);
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    assert!(ai.passage_holds(&board, 0).is_empty());
    let civ = board.players[1].civ.to_string();
    let lines: Vec<(String, String)> = journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| thought.headline == "Passage stays open for the racer chart")
        .map(|thought| (thought.headline.clone(), thought.detail.clone()))
        .collect();
    assert_eq!(
        lines,
        vec![(
            "Passage stays open for the racer chart".to_string(),
            format!(
                "racer-chart-buys-the-passage: {civ}'s cities are not all known, so the \
                 passage gate's military hold is waived for {civ}"
            )
        )]
    );

    // A rival we do not outgun by the gate's ratio is not named, and nothing
    // is journaled.
    let quiet = crate::reasoning::Journal::recording();
    ai.attach_journal(quiet.handle());
    assert!(ai
        .passage_holds(&racer_board(120, 100.0, 120.0, 3), 0)
        .is_empty());
    assert!(quiet
        .since(0)
        .thoughts
        .iter()
        .all(|thought| thought.headline != "Passage stays open for the racer chart"));
}

#[cfg(any())]
fn ships_off() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Culture).racer_chart_buys_the_passage);
}
