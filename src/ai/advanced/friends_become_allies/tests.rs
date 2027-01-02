use super::*;
use std::sync::Arc;

#[test]
fn friends_become_allies_in_time_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "friends-become-allies-in-time",
        |ai| ai.friends_become_allies_in_time,
    );
}

/// The large table without barbarians: eight majors that all met us, each with a city,
/// and two friends of ours, seats 1 and 2, whose friendship ends on turn 95.
fn table() -> Game {
    let mut g = Game::new_full(8, 84, 54, 731_203, 250, 0, false);
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    for pid in 0..8 {
        if g.player_city_ids(pid).is_empty() {
            g.found_city_for(pid, (8 + pid as i32 * 8, 16), None);
        }
        if pid > 0 {
            g.record_contact(0, pid);
        }
        g.players[pid].civics.insert(crate::name!("civil_service"));
        g.players[pid].civics.insert(crate::name!("early_empire"));
    }
    g.turn = 90;
    g.world_era = 2;
    for friend in [1, 2] {
        friends_until(&mut g, friend, 95);
    }
    g
}

fn friends_until(g: &mut Game, friend: usize, turn: u32) {
    g.players[0].friends_until.insert(friend, turn);
    g.players[friend].friends_until.insert(0, turn);
}

fn one_friend(g: &mut Game) {
    g.players[0].friends_until.remove(&2);
    g.players[2].friends_until.remove(&0);
}

/// `rival` draws the tourists of the table, which bars it from an alliance.
fn leads_the_tourism_race(g: &mut Game, rival: usize) {
    g.world_era = 3;
    let majors = g.players.len();
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    for pid in 0..majors {
        let row = stats.entry(pid).or_default();
        row.foreign_tourists = Some(if pid == rival { 8 } else { 0 });
        row.domestic_tourists = Some(44);
    }
    Arc::make_mut(&mut g.observed_military_power).insert(rival, 900.0);
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.set_keeps_its_assignment();
    if gene {
        ai.enable_friends_become_allies_in_time();
    }
    ai
}

/// Whom seat 0 asks for an alliance this turn, leaving no deal pending.
fn asked(ai: &mut AdvancedAi, g: &mut Game) -> Option<usize> {
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };
    ai.propose_strategic_alliance(g, 0, &plan, None);
    let to = g
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0 && deal.alliance.is_some())
        .map(|deal| deal.to);
    g.pending_deals.clear();
    to
}

#[test]
fn the_ask_waits_for_the_last_turns_of_the_friendship() {
    let mut g = table();
    let end = g.turn + ASK_BEFORE_THE_END + 1;
    for friend in [1, 2] {
        friends_until(&mut g, friend, end);
    }
    let a_friend = |to: Option<usize>| matches!(to, Some(1 | 2));
    assert!(a_friend(asked(&mut seat(false), &mut g)), "off, at once");
    assert!(!a_friend(asked(&mut seat(true), &mut g)), "on, not yet");
    g.turn += 1;
    assert!(a_friend(asked(&mut seat(true), &mut g)), "on, in time");
}

#[test]
fn the_friendship_that_ends_first_comes_first() {
    for first in [1, 2] {
        let mut g = table();
        friends_until(&mut g, first, 93);
        // The other friend is the better partner by every other term.
        g.players[0].grievances.insert(first, 200.0);
        assert_eq!(asked(&mut seat(true), &mut g), Some(first));
        assert_ne!(asked(&mut seat(false), &mut g), Some(first));
    }
}

#[test]
fn a_refusal_is_forgotten_after_the_hosts_own_wait() {
    let mut g = table();
    one_friend(&mut g);
    let mut ai = seat(true);
    // On for every seat we film; without it the Research desk waits ten turns.
    ai.enable_alliance_remembers_the_refusal();
    let mut turns = Vec::new();
    for turn in 88..95 {
        g.turn = turn;
        let to = asked(&mut ai, &mut g);
        turns.extend((to == Some(1)).then_some(turn));
    }
    assert_eq!(turns, [88, 88 + ASK_AGAIN]);
}

#[test]
fn a_leader_of_the_tourism_race_still_gets_no_alliance() {
    let mut g = table();
    one_friend(&mut g);
    leads_the_tourism_race(&mut g, 1);
    let mut ai = seat(true);
    assert!(ai.an_alliance_carries_on(&g, 0, 1));
    assert!(ai.culture_leader_bars_pact(&g, 0, 1));
    assert_ne!(asked(&mut ai, &mut g), Some(1));
}

#[test]
fn a_person_and_a_small_table_are_asked_as_before() {
    let mut g = table();
    assert!(seat(true).an_alliance_carries_on(&g, 0, 1));
    assert!(!seat(false).an_alliance_carries_on(&g, 0, 1));
    g.handicap_exempt.insert(1);
    assert!(!seat(true).an_alliance_carries_on(&g, 0, 1));

    let mut small = Game::new_full(3, 40, 24, 7_923, 250, 0, false);
    small.record_contact(0, 1);
    let end = small.turn + 5;
    friends_until(&mut small, 1, end);
    assert!(!seat(true).an_alliance_carries_on(&small, 0, 1));
}
