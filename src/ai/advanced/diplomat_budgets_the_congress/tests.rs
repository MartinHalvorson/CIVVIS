use super::*;
use crate::game::{CongressResolution, CongressSession};
use crate::setup::GameSpeed;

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

#[test]
fn adaptive_seat_budgets_congress_even_outside_diplomacy_posture() {
    // An adaptive seat (victory_target == None) currently in Science, Culture,
    // Expansion, or Recovery posture previously left world_leader underfunded
    // (spending 0 Favor on non-Diplomacy postures and losing world_leader
    // 1-to-5). With the gene on, it budgets world_leader first and splits
    // remaining Favor across res_0 and res_1.
    for strategy in [
        GrandStrategy::Science,
        GrandStrategy::Culture,
        GrandStrategy::Expansion,
        GrandStrategy::Recovery,
    ] {
        let (mut g_off, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
        let off = AdvancedAi::new();
        off.vote_in_congress(&mut g_off, 0, strategy);
        let off_res = &g_off.congress.as_ref().unwrap().resolutions;
        assert!(
            off_res[2].ballots[&0].1 < 6,
            "off leaves world_leader underfunded in {strategy:?} ({})",
            off_res[2].ballots[&0].1
        );

        let (mut g_on, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
        let mut on = AdvancedAi::new();
        on.enable_diplomat_budgets_the_congress();
        on.vote_in_congress(&mut g_on, 0, strategy);
        let on_res = &g_on.congress.as_ref().unwrap().resolutions;
        assert_eq!(
            on_res[2].ballots[&0],
            ("A:0".to_string(), 6),
            "adaptive seat in {strategy:?} funds world_leader first"
        );
        assert!(
            on_res[0].ballots[&0].1 >= 4 && on_res[1].ballots[&0].1 >= 4,
            "adaptive seat in {strategy:?} splits remaining Favor across res0 and res1"
        );
    }
}

#[test]
fn adaptive_seat_uses_self_vote_gambit_and_respects_legacy_and_disabled_diplo() {
    // Adaptive leader at 16 DVP with 80 Favor in Science posture uses the
    // free B:0 self-vote gambit and sweeps res0/res1.
    let (mut g, _) = six_player_session(16, [10, 9, 8, 7, 6], 80.0);
    let mut ai = AdvancedAi::new();
    ai.enable_diplomat_budgets_the_congress();
    ai.vote_in_congress(&mut g, 0, GrandStrategy::Science);
    let res = &g.congress.as_ref().unwrap().resolutions;
    assert_eq!(res[2].ballots[&0], ("B:0".to_string(), 1));
    assert_eq!(res[0].ballots[&0].1, 5);
    assert_eq!(res[1].ballots[&0].1, 5);

    // Exact no-op when Diplomatic Victory is disabled.
    let (mut g_nodip_off, _) = six_player_session(8, [4, 4, 3, 2, 2], 140.0);
    g_nodip_off.victory_conditions.diplomatic = false;
    let mut g_nodip_on = g_nodip_off.clone();
    AdvancedAi::new().vote_in_congress(&mut g_nodip_off, 0, GrandStrategy::Science);
    ai.vote_in_congress(&mut g_nodip_on, 0, GrandStrategy::Science);
    assert_eq!(g_nodip_off.congress, g_nodip_on.congress);

    // AdvancedAi::legacy() stays bit-identical (gene defaults off).
    let legacy = AdvancedAi::legacy();
    assert!(!legacy.diplomat_budgets_the_congress);
}

#[test]
fn a_leader_near_the_finish_bids_what_it_has() {
    let ballot = |dvp: i64, favor: f64, against: u32| {
        let (mut g, _) = six_player_session(dvp, [4, 4, 3, 2, 2], favor);
        let world = &mut g.congress.as_mut().unwrap().resolutions[2];
        for rival in 1..5 {
            world.ballots.insert(
                rival,
                ("B:0".to_string(), if rival == 1 { against } else { 1 }),
            );
        }
        let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        ai.enable_diplomat_budgets_the_congress();
        ai.vote_in_congress(&mut g, 0, GrandStrategy::Diplomacy);
        let voted = &g.congress.as_ref().unwrap().resolutions;
        (voted[2].ballots[&0].clone(), voted[0].ballots[&0].1)
    };
    let own = |votes: u32| ("A:0".to_string(), votes);

    // 15 points, three for World Leader and one for each of the other two: 20.
    // All of 1,000 Favor but the 120 for six votes on each of those.
    assert_eq!(ballot(15, 1_000.0, 1), (own(21), 6));
    // 17 points finish on World Leader alone.
    assert_eq!(ballot(17, 1_000.0, 1), (own(22), 4));
    // At 14 the session cannot finish it: win the vote and keep the rest.
    assert_eq!(ballot(14, 1_000.0, 1), (own(8), 6));
    assert_eq!(ballot(14, 1_000.0, 9), (own(15), 6));
    // Outbid beyond its means, it still votes against itself for the point.
    assert_eq!(ballot(15, 1_000.0, 40).0, ("B:0".to_string(), 1));
}

#[test]
fn a_leader_that_can_finish_does_not_stop_a_rival_instead() {
    let (mut g, _) = six_player_session(17, [16, 4, 3, 2, 2], 1_000.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_budgets_the_congress();
    ai.vote_in_congress(&mut g, 0, GrandStrategy::Diplomacy);
    let world = &g.congress.as_ref().unwrap().resolutions[2];
    assert_eq!(world.ballots[&0], ("A:0".to_string(), 22));
}

/// Prices read from ballots of the real game at Online and Quick speed. The
/// budget here and the engine price a vote alike at every speed.
#[test]
fn votes_cost_what_the_real_game_charges_at_each_speed() {
    let (mut g, _) = six_player_session(4, [3, 2, 1, 0, 0], 90.0);
    for (speed, prices) in [
        (GameSpeed::Online, [0.0, 4.0, 12.0, 24.0, 40.0, 60.0]),
        (GameSpeed::Quick, [0.0, 6.0, 18.0, 36.0, 60.0, 90.0]),
        (GameSpeed::Standard, [0.0, 10.0, 30.0, 60.0, 100.0, 150.0]),
    ] {
        g.game_speed = speed;
        for (votes, price) in (1..).zip(prices) {
            assert_eq!(g.congress_vote_cost(votes), price, "{speed:?}");
            assert_eq!(favor_cost_of_votes(&g, votes), price, "{speed:?}");
            assert_eq!(votes_for_favor_budget(&g, price), votes, "{speed:?}");
        }
    }
    g.game_speed = GameSpeed::Quick;
    assert_eq!(g.congress_affordable_votes(0), 6);
    g.players[0].diplomatic_favor = 89.0;
    assert_eq!(g.congress_affordable_votes(0), 5);
}

#[test]
fn live_seat_closes_session_match_point_at_15_dvp_and_self_hedges_pre_finish_coalition() {
    // 1. Live board (`host_observed` non-empty) at 15 DVP with 1,000 Favor on a
    // 3-resolution session (15 + 3 + 2 = 20): closes out A:0 while reserving
    // 120 Favor for 6 votes each on res0 and res1, instead of self-voting B:0.
    let (mut live, _) = six_player_session(15, [10, 9, 8, 7, 6], 1_000.0);
    live.host_observed = std::sync::Arc::new(live.map.tiles.keys().copied().collect());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_budgets_the_congress();
    ai.vote_in_congress(&mut live, 0, GrandStrategy::Diplomacy);
    let voted = &live.congress.as_ref().unwrap().resolutions;
    assert_eq!(voted[2].ballots[&0].0, "A:0");
    assert!(voted[2].ballots[&0].1 >= 11);
    assert_eq!(voted[0].ballots[&0].1, 6);
    assert_eq!(voted[1].ballots[&0].1, 6);

    // 2. Non-finishing session at 15 DVP (only 1 other prediction resolution:
    // 15 + 3 + 1 = 19 < 20) with 5 unvoted rivals and modest 180 Favor:
    // coalition veto buffer switches cleanly to 1-vote B:0 self-hedge instead
    // of burning half our Favor into a doomed 6-vote A:0 bid.
    let (mut pre, _) = six_player_session(15, [10, 9, 8, 7, 6], 180.0);
    pre.congress.as_mut().unwrap().resolutions.remove(1);
    let mut planning = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    planning.enable_diplomat_budgets_the_congress();
    planning.vote_in_congress(&mut pre, 0, GrandStrategy::Diplomacy);
    let pre_res = &pre.congress.as_ref().unwrap().resolutions;
    assert_eq!(
        pre_res[1].ballots[&0],
        ("B:0".to_string(), 1),
        "self-hedges against 5-rival unvoted coalition when session cannot reach 20 DVP"
    );
    assert_eq!(pre_res[0].ballots[&0].1, 6, "keeps Favor to win res0");
}
