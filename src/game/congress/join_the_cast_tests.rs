//! `Game::join_the_cast`: the live host's World Congress join, for the seats
//! the self-play harness names.

use super::*;

/// A ballot names only civilizations the voter has met.
fn introduce(g: &mut Game) {
    for (one, other) in [(0, 1), (0, 2), (1, 2)] {
        g.record_contact(one, other);
    }
}

/// Three founded majors with a regular Online session open at turn 51.
fn session() -> Game {
    let mut g = Game::new_full(3, 26, 16, 4_151, 300, 0, false);
    for pid in 0..3 {
        let pos = g
            .player_unit_ids(pid)
            .into_iter()
            .find_map(|uid| {
                let unit = &g.units[&uid];
                (unit.kind == "settler").then_some(unit.pos)
            })
            .unwrap();
        g.found_city_for(pid, pos, None);
        g.players[pid].diplomatic_favor = 500.0;
    }
    introduce(&mut g);
    g.game_speed = GameSpeed::Online;
    g.world_era = 2;
    g.turn = 51;
    g.world_era_since = g.turn;
    g.process_congress();
    assert!(g.congress.is_some());
    g
}

fn resolve(g: &mut Game) {
    g.turn = 52;
    g.process_congress();
    assert!(g.congress.is_none());
}

/// The first resolution's choices, split into (option, target).
fn choices(g: &Game) -> (String, Vec<(String, String)>) {
    let resolution = &g.congress.as_ref().unwrap().resolutions[0];
    let split = resolution
        .choices
        .iter()
        .map(|c| {
            let (o, t) = Game::congress_choice_parts(c);
            (o.to_string(), t.to_string())
        })
        .collect();
    (resolution.id.clone(), split)
}

#[cfg(any())]
fn a_joining_seat_moves_onto_the_side_the_cast_carries() {
    let mut points = Vec::new();
    for joins in [false, true] {
        let mut g = session();
        if joins {
            g.congress_host_joiners.insert(0);
        }
        let (id, split) = choices(&g);
        let (o, t) = &split[0];
        let other = split.iter().find(|(o2, _)| o2 != o).unwrap();
        let carried = format!("{o}:{t}");
        g.do_congress_vote(1, &id, &carried, 1).unwrap();
        g.do_congress_vote(2, &id, &carried, 1).unwrap();
        g.do_congress_vote(0, &id, &format!("{}:{}", other.0, other.1), 1)
            .unwrap();
        resolve(&mut g);
        points.push((
            g.players[0].dvp,
            g.players[1].dvp,
            g.players[2].dvp,
            g.players[0].counters.get("congress:host_joined").copied(),
        ));
    }
    let (off, on) = (points[0], points[1]);
    assert_eq!(
        on.0,
        off.0 + 1,
        "the joined vote matches the result: {points:?}"
    );
    assert_eq!(
        (on.1, on.2),
        (off.1, off.2),
        "the result is unchanged: {points:?}"
    );
    assert_eq!(on.3, Some(1));
    assert_eq!(off.3, None);
}

#[cfg(any())]
fn a_joining_seat_keeps_the_fewest_votes_and_gets_the_rest_back() {
    let mut g = session();
    g.congress_host_joiners.insert(0);
    let (id, split) = choices(&g);
    let (o, t) = &split[0];
    let other = split.iter().find(|(o2, _)| o2 != o).unwrap();
    g.do_congress_vote(1, &id, &format!("{o}:{t}"), 3).unwrap();
    g.do_congress_vote(2, &id, &format!("{o}:{t}"), 2).unwrap();
    let before = g.players[0].diplomatic_favor;
    g.do_congress_vote(0, &id, &format!("{}:{}", other.0, other.1), 3)
        .unwrap();
    let paid = before - g.players[0].diplomatic_favor;
    assert!(paid > 0.0);
    let mut session = g.congress.take().unwrap();
    g.join_the_cast(&mut session);
    let (choice, votes) = session.resolutions[0].ballots[&0].clone();
    assert_eq!(choice, format!("{o}:{t}"));
    assert_eq!(votes, 1, "one free vote still carries it");
    assert!(
        (g.players[0].diplomatic_favor - before).abs() < 1e-9,
        "the bought votes come back"
    );
}

#[cfg(any())]
fn a_joining_seat_stands_alone() {
    // Nobody else voted: there is no cast to join.
    let mut g = session();
    g.congress_host_joiners.insert(0);
    let (id, split) = choices(&g);
    let (o, t) = &split[0];
    let ours = format!("{o}:{t}");
    g.do_congress_vote(0, &id, &ours, 1).unwrap();
    let mut session = g.congress.take().unwrap();
    g.join_the_cast(&mut session);
    assert_eq!(session.resolutions[0].ballots[&0], (ours, 1));
    assert!(g.players[0]
        .counters
        .keys()
        .all(|k| !k.starts_with("congress:host_")));
}

#[cfg(any())]
fn nothing_moves_without_a_joiner() {
    let mut g = session();
    let (id, split) = choices(&g);
    let (o, t) = &split[0];
    let other = split.iter().find(|(o2, _)| o2 != o).unwrap();
    g.do_congress_vote(1, &id, &format!("{o}:{t}"), 1).unwrap();
    g.do_congress_vote(2, &id, &format!("{o}:{t}"), 1).unwrap();
    let ours = format!("{}:{}", other.0, other.1);
    g.do_congress_vote(0, &id, &ours, 1).unwrap();
    let mut session = g.congress.take().unwrap();
    g.join_the_cast(&mut session);
    assert_eq!(session.resolutions[0].ballots[&0], (ours, 1));
}

/// A hand-made session: one resolution `id` over `targets`, with the
/// ballots given, on an Online game whose three majors hold 500 Favor.
fn hand_session(
    id: &str,
    targets: &[&str],
    ballots: &[(usize, &str, u32)],
) -> (Game, CongressSession) {
    let mut g = Game::new_full(3, 26, 16, 4_151, 300, 0, false);
    introduce(&mut g);
    g.game_speed = GameSpeed::Online;
    for pid in 0..3 {
        g.players[pid].diplomatic_favor = 500.0;
    }
    let mut resolution =
        Game::congress_resolution(id, id, targets.iter().map(|t| t.to_string())).unwrap();
    for &(pid, choice, votes) in ballots {
        g.players[pid].diplomatic_favor -= g.congress_vote_cost(votes);
        resolution.ballots.insert(pid, (choice.to_string(), votes));
    }
    g.congress_host_joiners.insert(0);
    let session = CongressSession {
        convened: g.turn,
        closes: g.turn + 1,
        resolutions: vec![resolution],
    };
    (g, session)
}

fn ballot(session: &CongressSession, pid: usize) -> (String, u32) {
    session.resolutions[0].ballots[&pid].clone()
}

#[cfg(any())]
fn the_seat_claims_the_world_leader_with_the_fewest_votes_the_bank_pays() {
    // The rivals put A on player 1 with two votes; three of ours on A:0 top it.
    let (mut g, mut session) = hand_session(
        "world_leader",
        &["0", "1", "2"],
        &[(1, "A:1", 1), (2, "A:1", 1), (0, "B:1", 1)],
    );
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("A:0".to_string(), 3));
    let paid = g.congress_vote_cost(3);
    assert!((g.players[0].diplomatic_favor - (500.0 - paid)).abs() < 1e-9);
    assert_eq!(g.players[0].counters.get("congress:host_claimed"), Some(&1));
}

#[cfg(any())]
fn the_seat_does_not_claim_against_a_penalty_on_a_rival() {
    // Option B is passing on player 2, who is close to winning: a claim would
    // lift its -2, so the ballot joins it instead.
    let (mut g, mut session) = hand_session(
        "world_leader",
        &["0", "1", "2"],
        &[(1, "B:2", 1), (2, "B:2", 1), (0, "A:0", 1)],
    );
    g.players[2].dvp = 15;
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("B:2".to_string(), 1));
    assert_eq!(g.players[0].counters.get("congress:host_claimed"), None);
}

#[cfg(any())]
fn the_seat_claims_over_a_penalty_that_a_whole_session_outruns() {
    for (ours, theirs, claims) in [
        // t131 of civvis-t12-20261228T022501Z: 20 points a session sooner.
        (10, 12, true),
        // The rival would be there too: 14 + 3 + 3.
        (10, 14, false),
        (10, 13, true),
        // Two points that spare no session: 9 + 5 and 9 + 3 both leave two.
        (9, 4, false),
        // The claim wins at once, and the rival does not.
        (15, 16, true),
        (15, 17, false),
        // Twenty is reached without the claim.
        (17, 4, false),
    ] {
        let (mut g, mut session) = hand_session(
            "world_leader",
            &["0", "1", "2"],
            &[(1, "B:2", 9), (2, "B:2", 7), (0, "B:2", 1)],
        );
        g.players[0].dvp = ours;
        g.players[2].dvp = theirs;
        g.players[0].diplomatic_favor = 663.0;
        g.join_the_cast(&mut session);
        let expected = if claims { ("A:0", 17) } else { ("B:2", 1) };
        let (choice, votes) = ballot(&session, 0);
        assert_eq!(
            (choice.as_str(), votes),
            expected,
            "{ours} against {theirs}"
        );
    }
}

#[cfg(any())]
fn the_seat_does_not_claim_what_its_bank_cannot_pay() {
    let (mut g, mut session) = hand_session(
        "world_leader",
        &["0", "1", "2"],
        &[(1, "A:1", 5), (2, "A:1", 5), (0, "B:1", 1)],
    );
    g.players[0].diplomatic_favor = 10.0;
    g.join_the_cast(&mut session);
    // No claim: the ballot joins A on player 1 with its one free vote.
    assert_eq!(ballot(&session, 0), ("A:1".to_string(), 1));
    assert!((g.players[0].diplomatic_favor - 10.0).abs() < 1e-9);
}

#[cfg(any())]
fn the_seat_carries_a_target_tie_its_vote_is_in() {
    // A carries 2-1 and its targets tie, ours one of them: one more vote.
    let (mut g, mut session) = hand_session(
        "trade_policy",
        &["0", "1", "2"],
        &[(1, "A:1", 1), (2, "B:2", 1), (0, "A:0", 1)],
    );
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("A:0".to_string(), 2));
    let paid = g.congress_vote_cost(2);
    assert!((g.players[0].diplomatic_favor - (500.0 - paid)).abs() < 1e-9);
    assert_eq!(g.players[0].counters.get("congress:host_carried"), Some(&1));
}

#[cfg(any())]
fn the_seat_settles_a_target_tie_it_is_not_in_on_the_first_tied_target() {
    // A carries 2-1, its targets tie between players 1 and 2, ours is on B:
    // the vote joins the first tied target the ballot offers, free.
    let (mut g, mut session) = hand_session(
        "trade_policy",
        &["0", "1", "2"],
        &[(1, "A:2", 1), (2, "A:1", 1), (0, "B:0", 1)],
    );
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("A:1".to_string(), 1));
    assert!((g.players[0].diplomatic_favor - 500.0).abs() < 1e-9);
    assert_eq!(g.players[0].counters.get("congress:host_settled"), Some(&1));
}

#[cfg(any())]
fn a_seat_outbid_by_a_later_claim_joins_it_with_its_favor_back() {
    // Two seats of ours claim in turn; the later one outbids the earlier,
    // whose second pass joins the winner with one vote and its Favor back.
    let (mut g, mut session) = hand_session(
        "world_leader",
        &["0", "1", "2"],
        &[(1, "A:2", 1), (2, "A:2", 1), (0, "A:2", 1)],
    );
    g.congress_host_joiners.insert(1);
    g.turn = 0; // seat 0 takes the first turn
    g.join_the_cast(&mut session);
    let (zero, one) = (ballot(&session, 0), ballot(&session, 1));
    assert!(g.players[0].counters.contains_key("congress:host_claimed"));
    assert!(g.players[1].counters.contains_key("congress:host_claimed"));
    let winner = if one.0 == "A:1" { 1 } else { 0 };
    let loser = 1 - winner;
    assert_eq!(ballot(&session, winner).0, format!("A:{winner}"));
    assert_eq!(
        ballot(&session, loser),
        (format!("A:{winner}"), 1),
        "{zero:?} {one:?}"
    );
    assert!((g.players[loser].diplomatic_favor - 500.0).abs() < 1e-9);
}

#[cfg(any())]
fn a_vote_the_result_does_not_need_comes_back() {
    // Player 1 and player 2 carry the ban already; four of ours sit with them.
    let (mut g, mut session) = hand_session(
        "luxury_policy",
        &["citrus", "amber"],
        &[(1, "B:amber", 1), (2, "B:amber", 1), (0, "B:amber", 4)],
    );
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("B:amber".to_string(), 1));
    assert!((g.players[0].diplomatic_favor - 500.0).abs() < 1e-9);
    assert_eq!(g.players[0].counters.get("congress:host_trimmed"), Some(&1));

    // Three of them are what carries it here, so three stay.
    let (mut g, mut session) = hand_session(
        "luxury_policy",
        &["citrus", "amber"],
        &[(1, "A:citrus", 1), (2, "A:citrus", 1), (0, "B:amber", 5)],
    );
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("B:amber".to_string(), 3));
}

#[cfg(any())]
fn the_claim_comes_before_the_other_resolutions_are_paid() {
    // 60 Favor buys the claim's six votes only while the luxury vote's 24
    // are back in the bank.
    let (mut g, mut session) = hand_session(
        "world_leader",
        &["0", "1", "2"],
        &[(1, "A:1", 3), (2, "A:1", 2), (0, "B:1", 1)],
    );
    let mut luxury = Game::congress_resolution(
        "luxury_policy",
        "luxury_policy",
        ["citrus", "amber"].iter().map(|t| t.to_string()),
    )
    .unwrap();
    for (pid, choice, votes) in [(1, "A:citrus", 1), (2, "A:citrus", 1), (0, "B:amber", 4)] {
        luxury.ballots.insert(pid, (choice.to_string(), votes));
    }
    session.resolutions.insert(0, luxury);
    g.players[0].diplomatic_favor = 60.0 - g.congress_vote_cost(4);
    g.join_the_cast(&mut session);
    assert_eq!(
        session.resolutions[1].ballots[&0],
        ("A:0".to_string(), 6),
        "the claim has the whole bank"
    );
    assert_eq!(
        session.resolutions[0].ballots[&0],
        ("A:citrus".to_string(), 1),
        "with nothing left the other vote joins what carries"
    );
    assert!(g.players[0].diplomatic_favor.abs() < 1e-9);
}

#[cfg(any())]
fn votes_the_claim_leaves_the_bank_for_are_bought_again() {
    let (mut g, mut session) = hand_session(
        "world_leader",
        &["0", "1", "2"],
        &[(1, "A:1", 1), (2, "A:1", 1), (0, "A:0", 1)],
    );
    let mut luxury = Game::congress_resolution(
        "luxury_policy",
        "luxury_policy",
        ["citrus", "amber"].iter().map(|t| t.to_string()),
    )
    .unwrap();
    for (pid, choice, votes) in [(1, "A:citrus", 1), (2, "A:citrus", 1), (0, "B:amber", 3)] {
        luxury.ballots.insert(pid, (choice.to_string(), votes));
    }
    session.resolutions.insert(0, luxury);
    g.players[0].diplomatic_favor = 500.0 - g.congress_vote_cost(3);
    g.join_the_cast(&mut session);
    assert_eq!(session.resolutions[1].ballots[&0], ("A:0".to_string(), 3));
    assert_eq!(
        session.resolutions[0].ballots[&0],
        ("B:amber".to_string(), 3)
    );
    let paid = 2.0 * g.congress_vote_cost(3);
    assert!((g.players[0].diplomatic_favor - (500.0 - paid)).abs() < 1e-9);
}

/// Live `civvis-t12-20261222T105623Z`, t152: a rival on 15 points, A 14
/// against B 11, 172 Favor in the bank. Four votes on B deny it.
#[cfg(any())]
fn a_claim_out_of_reach_becomes_a_denial_of_the_rival_it_would_feed() {
    for (points, favor, expected) in [
        (15, 172.0, ("B:1", 4)),
        // Below eight points the seat joins for its own point.
        (7, 172.0, ("A:1", 1)),
        // From eight to eleven it pays no more than 40 Favor.
        (8, 172.0, ("B:1", 4)),
        // Not enough in the bank for four votes.
        (15, 20.0, ("A:1", 1)),
    ] {
        let (mut g, mut session) = hand_session(
            "world_leader",
            &["0", "1", "2"],
            &[(1, "A:1", 14), (2, "B:1", 11), (0, "A:0", 1)],
        );
        g.players[1].dvp = points;
        g.players[0].diplomatic_favor = favor;
        g.join_the_cast(&mut session);
        let (choice, votes) = ballot(&session, 0);
        assert_eq!(
            (choice.as_str(), votes),
            expected,
            "{points} points, {favor} Favor"
        );
    }
}

#[cfg(any())]
fn a_tie_between_the_options_is_bought_with_the_fewest_votes() {
    // One vote each way and ours on a third target: A and B tie at two.
    let ballots = [(1, "A:citrus", 2), (2, "B:amber", 1), (0, "B:citrus", 1)];
    let targets = ["citrus", "amber"];
    let (mut g, mut session) = hand_session("luxury_policy", &targets, &ballots);
    g.join_the_cast(&mut session);
    assert_eq!(
        ballot(&session, 0),
        ("A:citrus".to_string(), 1),
        "the free vote carries the side with more"
    );
    assert_eq!(g.players[0].counters.get("congress:host_offered"), Some(&1));

    // A rival of eighteen points voted for it: its point is not bought. Two
    // votes carry either ban, and citrus is first on the ballot.
    let (mut g, mut session) = hand_session("luxury_policy", &targets, &ballots);
    g.players[1].dvp = 18;
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("B:citrus".to_string(), 2));
}

#[cfg(any())]
fn without_a_diplomatic_victory_the_vote_stays_and_its_spare_favor_returns() {
    let (mut g, mut session) = hand_session(
        "luxury_policy",
        &["citrus", "amber"],
        &[(1, "A:citrus", 6), (2, "A:citrus", 1), (0, "B:amber", 3)],
    );
    g.victory_conditions.diplomatic = false;
    g.join_the_cast(&mut session);
    assert_eq!(ballot(&session, 0), ("B:amber".to_string(), 1));
    assert!((g.players[0].diplomatic_favor - 500.0).abs() < 1e-9);
}
