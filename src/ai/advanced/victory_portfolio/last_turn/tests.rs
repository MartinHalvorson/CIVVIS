use super::super::{empire_yields, learned_clock, YieldGrowth};
use super::*;
use crate::ai::AdvancedAi;
use crate::game::{Action, GameOptions};

/// Six majors at Online speed with a turn limit of the player's own, every
/// capital founded and every seat met by every other.
fn table(limit: u32) -> Game {
    let size = crate::setup::MapSize::for_players(6);
    let mut g = Game::new_with(GameOptions {
        speed: "online".into(),
        ..GameOptions::new(6, size.width, size.height, 914_356_900, limit, 0)
    });
    for pid in 0..6 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("a settler to found the capital with");
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
        for other in 0..6 {
            g.record_contact(pid, other);
        }
    }
    g.current = 0;
    g
}

/// A seat's clocks as every road reads them, before the last turn is held.
fn unheld(g: &Game, pid: usize) -> Vec<VictoryEstimate> {
    let mut clocks = AdvancedAi::forecast_portfolio(g, pid, YieldGrowth::EXPECTED);
    learned_clock::publish(g, pid, empire_yields(g, pid), &mut clocks);
    clocks
}

fn score_clock(g: &Game, pid: usize) -> Option<f64> {
    AdvancedAi::victory_clocks(g, pid)
        .into_iter()
        .find(|clock| clock.target == VictoryTarget::Score)
        .expect("Score is one of this game's victories")
        .finish_turn
}

/// Give a seat a capital big enough to top any table.
fn grow(g: &mut Game, pid: usize, pop: i32) {
    let capital = g.player_city_ids(pid)[0];
    g.cities.get_mut(&capital).unwrap().pop = pop;
}

/// A road read as finishing after the turn limit is held to the limit, and
/// one read inside it is left as it was read. Without a limit to end on,
/// every clock is as its road read it.
#[cfg(any())]
fn no_published_clock_runs_past_the_last_turn() {
    let mut g = table(200);
    g.turn = 40;
    let mut held_back = 0;
    let mut roads = 0;
    for pid in 0..6 {
        let shown = AdvancedAi::victory_clocks(&g, pid);
        let read = unheld(&g, pid);
        assert_eq!(shown.len(), read.len());
        for (shown, read) in shown.iter().zip(&read) {
            assert_eq!(shown.target, read.target);
            if shown.target == VictoryTarget::Score {
                continue;
            }
            roads += usize::from(read.finish_turn.is_some());
            held_back += usize::from(read.finish_turn.is_some_and(|turn| turn > 200.0));
            assert_eq!(
                shown.finish_turn,
                read.finish_turn.map(|turn| turn.min(200.0)),
                "seat {pid}, {:?}",
                shown.target
            );
            assert_eq!(
                shown.optimistic_finish_turn,
                read.optimistic_finish_turn.map(|turn| turn.min(200.0)),
                "seat {pid}, {:?}",
                shown.target
            );
            assert!(shown.finish_turn.is_none_or(|turn| turn <= 200.0));
        }
    }
    assert!(
        held_back > 0 && held_back < roads,
        "{held_back} of {roads} clocks were read past the limit: the board holds some and leaves some"
    );

    // No limit, nothing to hold to: the clocks are the roads' own.
    g.max_turns = 0;
    for pid in 0..6 {
        let shown = AdvancedAi::victory_clocks(&g, pid);
        for (shown, read) in shown.iter().zip(&unheld(&g, pid)) {
            assert_eq!(shown, read, "seat {pid}");
        }
    }
}

/// The Score clock reads the limit for the top score of the table and for
/// nobody else, whoever has met whom: the forecaster's own, which waits for
/// a seat to have met every rival, has none for a leader that has not.
#[cfg(any())]
fn the_score_clock_is_the_top_scores_met_or_not() {
    let mut g = table(250);
    g.turn = 60;
    grow(&mut g, 3, 40);
    let top = g.team_score_rank_key(3).0;
    assert!((0..6).all(|pid| pid == 3 || g.team_score_rank_key(pid).0 < top));
    for pid in 0..6 {
        assert_eq!(
            score_clock(&g, pid),
            (pid == 3).then_some(250.0),
            "seat {pid}"
        );
    }

    // The leader has not met seat 5, and seat 0 has not met the leader.
    g.players[3].met.remove(&5);
    g.players[5].met.remove(&3);
    g.players[0].met.remove(&3);
    g.players[3].met.remove(&0);
    let forecaster = |g: &Game, pid: usize| {
        AdvancedAi::forecast_portfolio(g, pid, YieldGrowth::EXPECTED)
            .into_iter()
            .find(|clock| clock.target == VictoryTarget::Score)
            .unwrap()
    };
    assert_eq!(forecaster(&g, 3).finish_turn, None);
    assert_eq!(forecaster(&g, 3).bottleneck, "unmet_rivals");
    for pid in 0..6 {
        assert_eq!(
            score_clock(&g, pid),
            (pid == 3).then_some(250.0),
            "seat {pid}"
        );
    }
    let shown = AdvancedAi::victory_clocks(&g, 3)
        .into_iter()
        .find(|clock| clock.target == VictoryTarget::Score)
        .unwrap();
    assert_eq!(shown.bottleneck, "score_standing");
    assert_eq!(shown.optimistic_finish_turn, Some(250.0));

    // Seats level at the top hold it together, and a seat that has fallen
    // is no longer counted against the living.
    grow(&mut g, 1, 40);
    let over = g.team_score_rank_key(1).0 - top;
    grow(&mut g, 1, 40 - i32::try_from(over).unwrap());
    assert_eq!(g.team_score_rank_key(1).0, top);
    for pid in 0..6 {
        assert_eq!(
            score_clock(&g, pid),
            (pid == 1 || pid == 3).then_some(250.0),
            "seat {pid}"
        );
    }
    grow(&mut g, 1, 60);
    assert_eq!(score_clock(&g, 3), None);
    assert_eq!(score_clock(&g, 1), Some(250.0));
    g.players[1].alive = false;
    assert_eq!(score_clock(&g, 3), Some(250.0));
}

/// The seat holding the Score clock on the last turn is the seat the limit
/// crowns, on the turn the clock names.
#[cfg(any())]
fn the_score_clock_on_the_last_turn_names_the_seat_the_limit_crowns() {
    let mut g = table(3);
    grow(&mut g, 4, 60);
    g.turn = 3;
    let holders: Vec<usize> = (0..6)
        .filter(|pid| score_clock(&g, *pid).is_some())
        .collect();
    assert_eq!(holders, vec![4]);
    assert_eq!(score_clock(&g, 4), Some(3.0));
    while !g.is_finished() {
        g.apply(g.current, &Action::EndTurn).unwrap();
    }
    assert_eq!(g.victory_type.as_deref(), Some("score"));
    assert_eq!(g.winning_players(), holders);
    assert_eq!(g.reported_turn(), 3);
    // Read on the wrap past the limit, the clock still names the last turn.
    assert_eq!(g.turn, 4);
    assert_eq!(score_clock(&g, 4), Some(3.0));
}
