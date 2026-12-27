use super::*;

/// The decision over `ballots` of `(option, target, votes, Favor left)`, one for each
/// player in order.
fn decided(ballots: &[(&str, &str, u32, f64)]) -> String {
    let game = Game::new_full(ballots.len(), 26, 16, 5, 300, 0, false);
    let targets = (0..ballots.len()).map(|target| target.to_string());
    let mut resolution =
        Game::congress_resolution("trade_policy", "Trade Policy", targets).unwrap();
    let mut favor = BTreeMap::new();
    for (voter, (option, target, votes, left)) in ballots.iter().enumerate() {
        let choice = Game::congress_choice_key(option, target);
        resolution.ballots.insert(voter, (choice, *votes));
        favor.insert(voter, *left);
    }
    let (option, target) = game.congress_decision(&resolution, &favor).unwrap();
    Game::congress_choice_key(&option, &target)
}

#[cfg(any())]
fn the_most_votes_carry_whatever_was_paid() {
    let ballots = [("A", "0", 2, 0.0), ("A", "1", 3, 900.0), ("B", "0", 4, 0.0)];
    assert_eq!(decided(&ballots), "A:1");
}

/// Of five votes each: the share of what the voters had, then the sum itself.
#[cfg(any())]
fn a_level_target_goes_by_the_favor_it_took() {
    let ballots = [("A", "1", 5, 40.0), ("A", "0", 5, 60.0)];
    assert_eq!(decided(&ballots), "A:1");
    // One vote bought beats two that were free, rich as the buyer is.
    let ballots = [("A", "0", 1, 0.0), ("A", "0", 1, 0.0), ("A", "1", 2, 800.0)];
    assert_eq!(decided(&ballots), "A:1");
}

/// 25 ties of the logs were of free votes alone: our seat's target won all 12 it was
/// in with no Favor, and lost to others when it held 61, 32 and 196.
#[cfg(any())]
fn a_level_target_nobody_paid_for_goes_to_the_poorest() {
    let ballots = [
        ("A", "0", 1, 61.0),
        ("A", "1", 1, 80.0),
        ("A", "2", 1, 15.0),
    ];
    assert_eq!(decided(&ballots), "A:2");
    // Two poor voters may hold more than one.
    let ballots = [
        ("A", "0", 1, 20.0),
        ("A", "0", 1, 20.0),
        ("A", "1", 1, 30.0),
        ("A", "1", 1, 30.0),
    ];
    assert_eq!(decided(&ballots), "A:0");
    // All alike: the first on the list.
    let ballots = [("A", "2", 1, 7.0), ("A", "1", 1, 7.0), ("A", "0", 1, 7.0)];
    assert_eq!(decided(&ballots), "A:0");
}

/// The library asks option A's voters how level targets of option B stand. In
/// `civvis-t12-20261224T203545Z` at t132 players 1 and 2 paid the same for `3` and
/// `0`; our own free vote for A on `0` made `3` the one with less behind it.
#[cfg(any())]
fn level_targets_of_option_b_are_weighed_by_the_voters_of_option_a() {
    let ballots = [
        ("A", "0", 1, 41.0),
        ("B", "3", 3, 0.0),
        ("B", "0", 3, 90.0),
        ("A", "2", 2, 0.0),
    ];
    assert_eq!(decided(&ballots), "B:3");
    // Nobody for A there: the first on the list, whatever was paid.
    let ballots = [("B", "2", 3, 0.0), ("B", "1", 3, 900.0), ("A", "0", 1, 5.0)];
    assert_eq!(decided(&ballots), "B:1");
}

/// Level options go by their best targets, then by who comes first in the order of
/// play: in all 20 such votes of the logs that was the option of player 0, B in 16.
#[cfg(any())]
fn level_options_go_by_the_best_target_and_then_the_first_voter() {
    let ballots = [
        ("B", "0", 1, 0.0),
        ("B", "1", 1, 0.0),
        ("A", "2", 1, 0.0),
        ("A", "2", 1, 0.0),
    ];
    assert_eq!(decided(&ballots), "A:2");
    let ballots = [("B", "1", 1, 300.0), ("A", "1", 1, 0.0)];
    assert_eq!(decided(&ballots), "B:1");
    let ballots = [("A", "1", 1, 300.0), ("B", "1", 1, 0.0)];
    assert_eq!(decided(&ballots), "A:1");
}

/// Who says nothing has voted for A, on the first target it may name.
#[cfg(any())]
fn a_silent_civilization_votes_for_option_a() {
    let mut game = Game::new_full(4, 26, 16, 5, 300, 1, false);
    for (one, other) in [(0, 1), (2, 3), (3, 2)] {
        game.players[one].met.insert(other);
        game.players[other].met.insert(one);
    }
    game.players[3].alive = false;
    let mut resolution = Game::congress_resolution(
        "trade_policy",
        "Trade Policy",
        (0..4).map(|p| p.to_string()),
    )
    .unwrap();
    let choice = Game::congress_choice_key("B", "1");
    resolution.ballots.insert(1, (choice, 2));
    game.vote_for_the_silent(&mut resolution);
    let cast: Vec<_> = resolution
        .ballots
        .iter()
        .map(|(voter, (choice, votes))| (*voter, choice.as_str(), *votes))
        .collect();
    // Player 2 has met neither 0 nor 1.
    assert_eq!(cast, [(0, "A:0", 1), (1, "B:1", 2), (2, "A:2", 1)]);
}
