use super::*;
use crate::game::{CongressResolution, CongressSession};

fn six_player_session(
    our_dvp: i64,
    rival_dvps: [i64; 5],
    our_favor: f64,
) -> (Game, CongressSession) {
    let mut g = Game::new_full(6, 38, 24, 912_345, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.victory_conditions.diplomatic = true;
    g.turn = 140;
    g.players[0].dvp = our_dvp;
    g.players[0].diplomatic_favor = our_favor;
    for (idx, dvp) in rival_dvps.into_iter().enumerate() {
        let pid = idx + 1;
        g.players[pid].dvp = dvp;
        g.record_contact(0, pid);
    }
    let res0 = CongressResolution {
        id: "migration_treaty".to_owned(),
        title: "Migration Treaty".to_owned(),
        choices: vec!["A:0".into(), "B:0".into(), "A:1".into(), "B:1".into()],
        ballots: Default::default(),
    };
    let res1 = CongressResolution {
        id: "trade_policy".to_owned(),
        title: "Trade Policy".to_owned(),
        choices: vec!["A:0".into(), "B:0".into(), "A:1".into(), "B:1".into()],
        ballots: Default::default(),
    };
    let world = CongressResolution {
        id: "world_leader".to_owned(),
        title: "Diplomatic Victory".to_owned(),
        choices: (0..6)
            .flat_map(|p| [format!("A:{p}"), format!("B:{p}")])
            .collect(),
        ballots: Default::default(),
    };
    let session = CongressSession {
        convened: 140,
        closes: 145,
        resolutions: vec![res0, res1, world],
    };
    g.congress = Some(session.clone());
    (g, session)
}

#[test]
fn gene_ships_off_registers_and_toggles() {
    let ai = AdvancedAi::new();
    assert!(!ai.diplomat_budgets_the_congress);
    assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
        && gene.tag == "diplomat-budgets-the-congress"
        && gene.field == "diplomat_budgets_the_congress"));
    let mut on = AdvancedAi::new();
    on.enable_diplomat_budgets_the_congress();
    assert!(on.diplomat_budgets_the_congress);
    on.disable_diplomat_budgets_the_congress();
    assert!(!on.diplomat_budgets_the_congress);
}

#[test]
fn off_dumps_favor_on_res0_while_on_funds_world_leader_and_splits_remaining_favor() {
    // 140 Favor on Online: enough for 6 votes on world_leader (60 Favor) +
    // 5 votes on res0 (40 Favor) + 5 votes on res1 (40 Favor) = 16 total votes!
    let (mut g_off, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
    let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    off.vote_in_congress(&mut g_off, 0, GrandStrategy::Diplomacy);
    let off_res = &g_off.congress.as_ref().unwrap().resolutions;
    assert_eq!(off_res[0].ballots[&0].1, 8, "off dumps 112 Favor into res0");
    assert_eq!(
        off_res[2].ballots[&0].1, 2,
        "off leaves only 2 votes for world_leader (loses 2-to-5)"
    );

    let (mut g_on, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
    let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    on.enable_diplomat_budgets_the_congress();
    on.vote_in_congress(&mut g_on, 0, GrandStrategy::Diplomacy);
    let on_res = &g_on.congress.as_ref().unwrap().resolutions;
    assert_eq!(
        on_res[2].ballots[&0],
        ("A:0".to_string(), 6),
        "on prioritizes world_leader with 6 votes to beat 5 rival B:0 votes"
    );
    assert!(
        on_res[0].ballots[&0].1 >= 4 && on_res[1].ballots[&0].1 >= 4,
        "on splits remaining 80 Favor evenly across res0 ({}) and res1 ({})",
        on_res[0].ballots[&0].1,
        on_res[1].ballots[&0].1
    );
}

#[test]
fn leader_uses_free_self_vote_gambit_when_outgunned_and_sweeps_other_resolutions() {
    // At 16 DVP with 80 Favor, rivals veto heavily (expected_b = 10 > affordable 6).
    // Self-vote gambit casts 1 free vote on B:0 (0 Favor spent) and sweeps res0+res1!
    let (mut g, _) = six_player_session(16, [10, 9, 8, 7, 6], 80.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_budgets_the_congress();
    ai.vote_in_congress(&mut g, 0, GrandStrategy::Diplomacy);
    let res = &g.congress.as_ref().unwrap().resolutions;
    assert_eq!(
        res[2].ballots[&0],
        ("B:0".to_string(), 1),
        "uses 1-vote B:self gambit to net -1 DVP at 0 Favor cost"
    );
    assert_eq!(res[0].ballots[&0].1, 5, "spends 40 Favor (5 votes) on res0");
    assert_eq!(res[1].ballots[&0].1, 5, "spends 40 Favor (5 votes) on res1");
}

#[test]
fn assigned_diplomat_vetoes_rival_match_point_first() {
    // Rival 2 sits at 17 DVP (match point: 17 + 5 >= 20). We veto B:2 first!
    let (mut g, _) = six_player_session(12, [8, 17, 7, 6, 5], 100.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_budgets_the_congress();
    ai.vote_in_congress(&mut g, 0, GrandStrategy::Diplomacy);
    let res = &g.congress.as_ref().unwrap().resolutions;
    assert_eq!(res[2].ballots[&0].0, "B:2");
    assert!(res[2].ballots[&0].1 >= 2);
}

#[test]
fn exact_noop_for_non_diplomatic_seats() {
    let (mut g_off, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
    let (mut g_on, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_diplomat_budgets_the_congress();
    off.vote_in_congress(&mut g_off, 0, GrandStrategy::Science);
    on.vote_in_congress(&mut g_on, 0, GrandStrategy::Science);
    assert_eq!(g_off.congress, g_on.congress);
}

fn world_leader_ballot(g: &Game) -> (String, u32) {
    g.congress.as_ref().unwrap().resolutions[2].ballots[&0].clone()
}

fn budgeting_seat(outvotes: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_budgets_the_congress();
    if outvotes {
        ai.enable_world_leader_outvotes_the_self_votes();
    }
    ai
}

/// `world-leader-outvotes-the-self-votes`: a rival leads below the match
/// point and we hold 82 Favor (six votes cost 60). Off, the reserve for the
/// other resolutions turns the push down and the seat rides `B:leader` with
/// one vote. On, it casts six on `A:0`, one more than the field's self-vote.
#[test]
fn a_rival_leading_below_the_line_meets_six_votes_for_us() {
    let (mut off_game, _) = six_player_session(10, [12, 8, 7, 6, 5], 82.0);
    budgeting_seat(false).vote_in_congress(&mut off_game, 0, GrandStrategy::Diplomacy);
    assert_eq!(
        world_leader_ballot(&off_game),
        ("B:1".to_string(), 1),
        "off"
    );

    let (mut on_game, _) = six_player_session(10, [12, 8, 7, 6, 5], 82.0);
    budgeting_seat(true).vote_in_congress(&mut on_game, 0, GrandStrategy::Diplomacy);
    assert_eq!(world_leader_ballot(&on_game), ("A:0".to_string(), 6), "on");
}

/// Ballots already cast set the bar: the largest `A` tally on another
/// target, plus one, less any `A:0` already cast. `A` votes for other
/// targets are opposition, not support.
#[test]
fn the_cast_self_votes_set_the_bar() {
    let cast = |ballots: &[(usize, &str, u32)]| {
        let (mut g, _) = six_player_session(8, [9, 7, 6, 5, 4], 200.0);
        let world = &mut g.congress.as_mut().unwrap().resolutions[2];
        for (voter, choice, votes) in ballots {
            world.ballots.insert(*voter, (choice.to_string(), *votes));
        }
        budgeting_seat(true).vote_in_congress(&mut g, 0, GrandStrategy::Diplomacy);
        world_leader_ballot(&g)
    };
    let all_five: Vec<(usize, &str, u32)> = vec![
        (1, "A:1", 5),
        (2, "A:2", 5),
        (3, "A:3", 5),
        (4, "A:4", 5),
        (5, "A:5", 5),
    ];
    assert_eq!(cast(&all_five), ("A:0".to_string(), 6), "five each");
    let mut one_seven = all_five.clone();
    one_seven[2] = (3, "A:3", 7);
    assert_eq!(
        cast(&one_seven),
        ("A:0".to_string(), 8),
        "one rival cast seven"
    );
    let mut a_friend = all_five.clone();
    a_friend[4] = (5, "A:0", 2);
    assert_eq!(
        cast(&a_friend),
        ("A:0".to_string(), 4),
        "two already for us"
    );
    // Two rivals still to vote: each is priced at the field's five.
    let some = vec![(1, "A:1", 3), (2, "A:2", 2), (3, "A:3", 4)];
    assert_eq!(
        cast(&some),
        ("A:0".to_string(), 6),
        "unvoted rivals at five"
    );
}

/// The gene leaves the rest of the ballot alone: a rival's match point is
/// still vetoed first, from sixteen points the field turns on us and the
/// gambit stands, and a push we cannot afford falls back to the module's
/// own rules.
#[test]
fn the_veto_the_line_and_the_purse_are_unchanged() {
    for (ours, rivals, favor) in [
        (12, [8, 17, 7, 6, 5], 100.0),
        (16, [10, 9, 8, 7, 6], 80.0),
        (10, [12, 8, 7, 6, 5], 40.0),
    ] {
        let (mut off_game, _) = six_player_session(ours, rivals, favor);
        budgeting_seat(false).vote_in_congress(&mut off_game, 0, GrandStrategy::Diplomacy);
        let (mut on_game, _) = six_player_session(ours, rivals, favor);
        budgeting_seat(true).vote_in_congress(&mut on_game, 0, GrandStrategy::Diplomacy);
        assert_eq!(
            off_game.congress, on_game.congress,
            "{ours} points, {favor} Favor"
        );
    }
}

/// Off by default, registered, and a no-op without the budgeting gene it
/// extends.
#[test]
fn world_leader_outvotes_the_self_votes_ships_off_and_needs_the_budget() {
    assert!(!AdvancedAi::new().world_leader_outvotes_the_self_votes);
    assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
        && gene.tag == "world-leader-outvotes-the-self-votes"
        && gene.field == "world_leader_outvotes_the_self_votes"));
    let (mut plain, _) = six_player_session(10, [12, 8, 7, 6, 5], 82.0);
    AdvancedAi::targeting(VictoryTarget::Diplomacy).vote_in_congress(
        &mut plain,
        0,
        GrandStrategy::Diplomacy,
    );
    let (mut alone, _) = six_player_session(10, [12, 8, 7, 6, 5], 82.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_world_leader_outvotes_the_self_votes();
    ai.vote_in_congress(&mut alone, 0, GrandStrategy::Diplomacy);
    assert_eq!(plain.congress, alone.congress);
}

#[test]
fn a_session_without_the_world_leader_keeps_its_push() {
    // 140 Favor on Online and no `world_leader` this session: the split may
    // only spend what sits above an 8-vote push (2 * 7 * 8 = 112 Favor), so
    // each of the two resolutions gets 14 Favor, 3 votes, not 6.
    let (mut g, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
    g.congress
        .as_mut()
        .unwrap()
        .resolutions
        .retain(|r| r.id != "world_leader");
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_budgets_the_congress();
    ai.vote_in_congress(&mut g, 0, GrandStrategy::Diplomacy);
    let res = &g.congress.as_ref().unwrap().resolutions;
    assert_eq!(res.len(), 2);
    for r in res {
        assert_eq!(r.ballots[&0].1, 3, "{} gets 3 votes, not 6", r.id);
    }
    assert!(
        g.players[0].diplomatic_favor >= 112.0,
        "the next world_leader push is still paid for: {} Favor left",
        g.players[0].diplomatic_favor
    );
}
