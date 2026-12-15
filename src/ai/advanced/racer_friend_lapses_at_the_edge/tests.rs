use super::*;
use crate::ai::advanced::launcher_war_every_lane::LANE_LAUNCHER_EDGE;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::reasoning::Journal;

const GENE: &str = "racer-friend-lapses-at-the-edge";

/// Three majors in contact, each with a capital, at turn 30.
fn three_majors() -> Game {
    let mut game = Game::new_full(3, 24, 16, 7_923, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 0..3 {
        for other in pid + 1..3 {
            game.record_contact(pid, other);
        }
    }
    game.turn = 30;
    game
}

/// A Culture seat with the live friendship genes (`score-seat-keeps-friends`,
/// `friendship-ends-at-the-race`, `friendship-outlasts-the-gated-race`,
/// `denial-war-needs-the-lane-edge`), and this gene when `gene`.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_befriend_the_strongest();
    ai.enable_friendship_keeps_the_peace();
    ai.enable_friendship_ends_at_the_race();
    ai.enable_friendship_outlasts_the_gated_race();
    ai.enable_denial_war_needs_the_lane_edge();
    ai.enable_score_seat_keeps_friends();
    if gene {
        ai.enable_racer_friend_lapses_at_the_edge();
    }
    ai.base.journal = Journal::recording();
    ai
}

/// Seat 1 was our declared friend until turn 31; at turn 31 the friendship
/// has lapsed, seat 1 is racing when `racing`, and our power is `ours`
/// against its `theirs`. Returns the board after seat 0's turn-31
/// friendship step, and the agent.
fn lapsed_friend(gene: bool, racing: bool, ours: f64, theirs: f64) -> (Game, AdvancedAi) {
    let mut game = three_majors();
    let ai = seat(gene);
    game.players[0].friends_until.insert(1, 31);
    game.players[1].friends_until.insert(0, 31);
    ai.propose_protective_friendship(&mut game, 0);
    game.pending_deals.clear();
    game.turn = 31;
    game.players[0].friends_until.remove(&1);
    game.players[1].friends_until.remove(&0);
    if racing {
        game.players[1].dvp = 10;
    }
    std::sync::Arc::make_mut(&mut game.observed_military_power).extend([
        (0, ours),
        (1, theirs),
        (2, theirs),
    ]);
    assert_eq!(
        ai.friend_is_racing(&game, 1),
        racing,
        "fixture: seat 1 racing"
    );
    ai.propose_protective_friendship(&mut game, 0);
    (game, ai)
}

fn renewed(game: &Game) -> bool {
    game.pending_deals
        .iter()
        .any(|deal| deal.from == 0 && deal.to == 1 && deal.friendship)
}

fn detail_lines(ai: &AdvancedAi) -> Vec<String> {
    ai.journal()
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .filter(|detail| detail.contains(GENE))
        .collect()
}

#[cfg(any())]
fn the_gene_is_opt_in_and_ships_off_in_both_controllers() {
    opt_in_off_in_both_controllers(GENE, |ai| ai.racer_friend_lapses_at_the_edge);
}

/// T11 005236Z t174: Babylon (three space projects) lapsed at 1,082 power
/// against 808 and `score-seat-keeps-friends` renewed it. With the gene the
/// racer is left to the counter.
#[cfg(any())]
fn a_racing_friend_over_the_edge_lapses_under_the_gene() {
    let ours = 1.4 * 100.0;
    let (game, ai) = lapsed_friend(false, true, ours, 100.0);
    assert!(
        renewed(&game),
        "off: score-seat-keeps-friends renews the racer"
    );
    assert!(detail_lines(&ai).is_empty());
    let (game, ai) = lapsed_friend(true, true, ours, 100.0);
    assert!(!renewed(&game), "on: the racer is not renewed");
    assert!(!detail_lines(&ai).is_empty(), "the journal names the gene");
}

/// The edge is the lane's launcher edge, read from below by
/// `friendship-outlasts-the-gated-race`: just under it the friend is kept.
#[cfg(any())]
fn under_the_edge_the_friendship_is_kept() {
    let at = LANE_LAUNCHER_EDGE * 100.0;
    for (ours, kept) in [(at - 0.01, true), (at, false), (at + 0.01, false)] {
        let (game, _) = lapsed_friend(true, true, ours, 100.0);
        assert_eq!(renewed(&game), kept, "at {ours}");
    }
}

/// A rival that is not racing is renewed as before, however weak.
#[cfg(any())]
fn a_friend_not_racing_is_still_renewed() {
    let (game, ai) = lapsed_friend(true, false, 500.0, 100.0);
    assert!(renewed(&game));
    assert!(detail_lines(&ai).is_empty());
}

/// The dialogue lease refuses the racer's own offer while our army clears
/// the edge, and accepts it under the edge or with the gene off.
#[cfg(any())]
fn the_lease_refuses_a_racer_over_the_edge() {
    let mut game = three_majors();
    game.players[1].dvp = 10;
    std::sync::Arc::make_mut(&mut game.observed_military_power).extend([
        (0, 300.0),
        (1, 100.0),
        (2, 100.0),
    ]);
    let spared = |ai: &AdvancedAi, game: &Game| {
        ai.score_seat_keeps_friends_lease(game, 0)
            .expect("the lease runs on a Culture seat")
    };
    assert!(!spared(&seat(false), &game).contains(&1), "off");
    let on = seat(true);
    assert!(spared(&on, &game).contains(&1), "on: the racer is refused");
    assert!(
        !spared(&on, &game).contains(&2),
        "a rival not racing is accepted"
    );
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    assert!(!spared(&on, &game).contains(&1), "under the edge: accepted");
}

/// A Domination seat is untouched: `score-seat-keeps-friends` does not act
/// there, so neither does this gene.
#[cfg(any())]
fn a_domination_seat_is_unchanged() {
    let mut game = three_majors();
    game.players[1].dvp = 10;
    std::sync::Arc::make_mut(&mut game.observed_military_power).extend([
        (0, 300.0),
        (1, 100.0),
        (2, 100.0),
    ]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_friendship_ends_at_the_race();
    ai.enable_score_seat_keeps_friends();
    ai.enable_racer_friend_lapses_at_the_edge();
    assert!(!ai.racer_friend_lapses_at_the_edge_at(&game, 0, 1));
}
