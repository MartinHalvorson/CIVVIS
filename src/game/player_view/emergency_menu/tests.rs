//! A capture, a refused proposal and a secret ballot on both planning views.

use super::*;
use crate::ai::Ai;
use crate::simultaneous::{step_observed_cycle, SimultaneousCensus};

const TARGET: Pos = (12, 6);

/// Player 1 takes a city from player 2. Player 3 also knows player 1 and
/// can join. The distant player 0 has never met the aggressor.
fn capture() -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().to_owned(),
        disaster_intensity: 0,
        barbarians: false,
        seat_cheat_levels: (0..4).map(|i| (i, 0)).collect(),
        ..GameOptions::new(4, 62, 38, 88105, 250, 0)
    });
    g.duel_trades = Some(DuelTrades::CplFfa);
    g.set_fog_memory(true);
    for t in g.map.tiles.values_mut() {
        *t = crate::world::Tile::new(t.pos);
        t.terrain = crate::name!("grassland");
        t.continent = Some(0);
    }
    for (p, pos) in [(0, (45, 24)), (1, (5, 6)), (2, (18, 6)), (3, (9, 14))] {
        g.place_city(p, pos, None);
    }
    let city = g.place_city(2, TARGET, None);
    let uid = g.spawn_unit("tank", 1, (11, 6));
    for p in 0..4 {
        g.players[p].met.clear();
        g.players[p].diplomatic_favor = 100.;
    }
    for p in [2, 3] {
        g.players[1].met.insert(p);
        g.players[p].met.insert(1);
    }
    g.current = 1;
    g.turn = 90;
    g.world_era = 2;
    g.cities.get_mut(&city).unwrap().hp = 1;
    g.board_written();
    g.apply(1, &Action::DeclareWar { player: 2 }).unwrap();
    g.apply(
        1,
        &Action::Attack {
            unit: uid,
            target: TARGET,
        },
    )
    .unwrap();
    g.apply(1, &Action::KeepCity { city }).unwrap();
    assert_eq!(g.pending_emergencies.len(), 1);
    assert_eq!(g.pending_emergencies[0].city, city);
    assert_eq!(g.pending_emergencies[0].eligible, BTreeSet::from([2, 3]));
    g
}

fn advance(g: &mut Game) {
    for p in g.current..4 {
        g.apply(p, &Action::EndTurn).unwrap();
    }
}

#[cfg(any())]
fn the_capture_reaches_a_guest_but_not_an_unmet_observer() {
    #[derive(Default)]
    struct Reader(Option<Game>);
    impl Ai for Reader {
        fn uses_player_observation(&self) -> bool {
            true
        }
        fn take_turn(&mut self, g: &mut Game, p: usize) {
            if p == 0 || p == 3 {
                self.0 = Some(g.clone());
            }
        }
    }
    let mut g = capture();
    let original = g.pending_emergencies[0].clone();
    advance(&mut g);
    let mut seats: Vec<_> = (0..g.players.len()).map(|_| Reader::default()).collect();
    let mut census = SimultaneousCensus::default();
    assert!(step_observed_cycle(&mut g, &mut seats, &mut census));
    assert!(!census.aborted);
    let unseen = seats[0].0.as_ref().unwrap();
    for view in [unseen, &unseen.player_decision_view(0)] {
        assert!(!view.has_met(0, 1));
        assert_eq!(view.map.get(TARGET).unwrap().terrain, "unknown");
        assert!(!view.cities.contains_key(&original.city));
        assert!(view.pending_emergencies.is_empty());
    }
    let guest = seats[3].0.as_ref().unwrap();
    for view in [guest, &guest.player_decision_view(3)] {
        assert!(view.requests_open_to(3).is_empty(), "CPL bars this call");
        let proposal = &view.pending_emergencies[0];
        assert_eq!((proposal.kind.as_str(), proposal.target), ("military", 1));
        assert_eq!(proposal.eligible, BTreeSet::from([3]));
        assert_eq!(proposal.city, 0);
        assert_eq!(proposal.original_owner, UNKNOWN_SEAT);
        assert_eq!(proposal.taken_from, None);
        assert_eq!(proposal.requested, 0);
    }
    assert_eq!(g.pending_emergencies, [original]);
}

fn menu(g: &Game, p: usize) -> Vec<Action> {
    g.legal_actions_within(p, ActionFamilies::DEALS)
        .into_iter()
        .filter(|a| {
            matches!(
                a,
                Action::CallSpecialSession { .. } | Action::CongressVote { .. }
            )
        })
        .collect()
}

#[cfg(any())]
fn the_view_retains_every_legal_call_and_vote_including_the_targets_reply() {
    let base = capture();
    for kind in [
        "military",
        "city_state",
        "religious",
        "betrayal",
        "nuclear",
        "send_aid",
        "send_military_aid",
    ] {
        let mut g = base.clone();
        let proposal = &mut g.pending_emergencies[0];
        proposal.kind = kind.into();
        let id = proposal.id;
        for voting in [false, true] {
            if voting {
                g.pending_emergencies[0].called_by = Some(2);
                g.congress = Some(CongressSession {
                    convened: g.turn,
                    closes: g.turn + 1,
                    resolutions: vec![CongressResolution {
                        id: Game::emergency_resolution_id(id),
                        title: kind.into(),
                        choices: vec!["A:support".into(), "B:oppose".into()],
                        ballots: BTreeMap::new(),
                    }],
                });
            }
            for p in 0..4 {
                g.current = p;
                let expected = menu(&g, p);
                let first = g.player_decision_view(p);
                for view in [&first, &first.player_decision_view(p)] {
                    assert_eq!(menu(view, p), expected, "{kind} player {p}");
                    for action in &expected {
                        view.clone().apply(p, action).unwrap();
                    }
                    if voting {
                        assert_eq!(
                            view.congress.as_ref().unwrap().resolutions.len(),
                            usize::from(p != 0)
                        );
                        if p == 0 {
                            for choice in ["A:support", "B:oppose"] {
                                assert!(view.clone().apply(0, &vote(id, choice, 1)).is_err());
                            }
                        }
                    } else if emergency_is_aid(kind) {
                        assert_eq!(view.pending_emergencies.len(), usize::from(p == 1));
                    }
                }
            }
        }
    }
}

fn vote(id: u32, choice: &str, votes: u32) -> Action {
    Action::CongressVote {
        resolution: Game::emergency_resolution_id(id).into(),
        choice: choice.into(),
        votes,
    }
}

#[cfg(any())]
fn blocked_calls_do_not_open_when_a_second_proposal_is_hidden() {
    let mut g = capture();
    g.current = 3;
    g.pending_emergencies[0].kind = "religious".into();
    g.pending_emergencies[0].religion = Some("unreported".into());
    let call = Action::CallSpecialSession {
        request: g.pending_emergencies[0].id,
    };
    g.players[3].diplomatic_favor = 0.;
    let mut poor = g.player_decision_view(3);
    assert_eq!(poor.pending_emergencies[0].religion, None);
    assert!(poor.apply(3, &call).is_err());
    poor.players[3].diplomatic_favor = 100.;
    poor.apply(3, &call).unwrap();
    assert!(poor.player_decision_view(3).requests_open_to(3).is_empty());

    g.players[3].diplomatic_favor = 100.;
    let mut aid = g.pending_emergencies[0].clone();
    aid.kind = "send_aid".into();
    aid.id = g.next_id;
    g.next_id += 1;
    aid.called_by = Some(1);
    g.pending_emergencies.push(aid);
    let first = g.player_decision_view(3);
    assert!(g.requests_open_to(3).is_empty());
    for board in [&first, &first.player_decision_view(3)] {
        assert_eq!(board.pending_emergencies.len(), 1);
        assert_eq!(board.pending_emergencies[0].called_by, Some(UNKNOWN_SEAT));
        assert!(board.clone().apply(3, &call).is_err());
    }
}

#[cfg(any())]
fn a_real_ballot_keeps_the_vote_private_and_leaves_no_hidden_expiry() {
    let mut g = capture();
    g.pending_emergencies[0].kind = "send_military_aid".into();
    let request = g.pending_emergencies[0].id;
    g.apply(1, &Action::CallSpecialSession { request }).unwrap();
    advance(&mut g);
    g.apply(0, &Action::EndTurn).unwrap();
    g.apply(1, &vote(request, "A:support", 1)).unwrap();
    g.apply(1, &Action::EndTurn).unwrap();
    g.apply(2, &vote(request, "B:oppose", 3)).unwrap();
    let first = g.player_decision_view(2);
    for v in [&first, &first.player_decision_view(2)] {
        let r = &v.congress.as_ref().unwrap().resolutions[0];
        assert_eq!(r.ballots, BTreeMap::from([(2, ("B:oppose".into(), 3))]));
        assert_eq!(v.pending_emergencies[0].called_by, Some(UNKNOWN_SEAT));
        assert_eq!(v.pending_emergencies[0].eligible, BTreeSet::from([2]));
    }
    advance(&mut g);
    assert!(g.pending_emergencies.is_empty());
    assert!(g
        .competition_lockout_until
        .contains_key("send_military_aid:1"));
    let hidden = g.player_decision_view(0);
    assert_eq!(hidden.competition_lockout_until.state_id(), 0);
    assert!(hidden.competition_lockout_until.is_empty());
    g.competition_lockout_until.insert("joined:1:3".into(), 120);
    g.competition_lockout_until
        .insert("EMERGENCY_WORLDS_FAIR".into(), 150);
    let first = g.player_decision_view(0);
    for v in [&first, &first.player_decision_view(0)] {
        assert_eq!(v.competition_lockout_until.len(), 1);
        assert_eq!(v.competition_lockout_until["EMERGENCY_WORLDS_FAIR"], 150);
    }
    assert_eq!(g.competition_lockout_until.len(), 3);
}

#[cfg(any())]
fn unrelated_markets_and_host_mirrors_keep_their_own_records() {
    let base = capture();
    for mode in [
        None,
        Some(DuelTrades::Ppl),
        Some(DuelTrades::RoyalRumble),
        Some(DuelTrades::CplFfa),
    ] {
        let mut game = base.clone();
        game.duel_trades = mode;
        if mode == Some(DuelTrades::CplFfa) {
            game.host_observed = Arc::new(BTreeSet::from([(0, 0)]));
        }
        game.competition_lockout_until
            .insert("joined:1:3".into(), 120);
        let v = game.player_decision_view(0);
        assert_eq!(v.pending_emergencies, game.pending_emergencies);
        assert_eq!(v.competition_lockout_until, game.competition_lockout_until);
    }
}

#[cfg(any())]
fn ordinary_ballots_survive_without_an_orphaned_emergency_vote() {
    let mut g = capture();
    g.current = 0;
    let unresolved = g.next_id;
    let ordinary = CongressResolution {
        id: "mercenary_companies".into(),
        title: "Mercenary Companies".into(),
        choices: vec!["A:production".into(), "B:production".into()],
        ballots: BTreeMap::new(),
    };
    let orphan = CongressResolution {
        id: Game::emergency_resolution_id(unresolved),
        title: "Lost proposal".into(),
        choices: vec!["A:support".into(), "B:oppose".into()],
        ballots: BTreeMap::new(),
    };
    g.congress = Some(CongressSession {
        convened: g.turn,
        closes: g.turn + 1,
        resolutions: vec![ordinary.clone(), orphan],
    });
    let restored: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    let first = restored.player_decision_view(0);
    for v in [&first, &first.player_decision_view(0)] {
        assert_eq!(
            v.congress.as_ref().unwrap().resolutions.as_slice(),
            std::slice::from_ref(&ordinary)
        );
        assert!(v
            .clone()
            .apply(0, &vote(unresolved, "A:support", 1))
            .is_err());
        assert_eq!(menu(v, 0).len(), 2);
    }
}

/// Use the same target and invited seats for each type. Run the actual call,
/// votes and resolution so each record has the host's normal consequences.
fn pass(mut g: Game, kind: &str) -> Game {
    g.pending_emergencies[0].kind = kind.into();
    let request = g.pending_emergencies[0].id;
    if !emergency_is_aid(kind) {
        g.apply(1, &Action::EndTurn).unwrap();
    }
    g.apply(g.current, &Action::CallSpecialSession { request })
        .unwrap();
    advance(&mut g);
    for p in [0, 1] {
        g.apply(p, &Action::EndTurn).unwrap();
    }
    g.apply(2, &vote(request, "A:support", 2)).unwrap();
    advance(&mut g);
    assert!(g.pending_emergencies.is_empty());
    assert!(g.congress.is_none());
    g
}

#[cfg(any())]
fn a_passed_emergency_does_not_disclose_a_hidden_capital_or_its_attackers() {
    let mut g = pass(capture(), "betrayal");
    assert!(g.emergency_war_pair(1, 2));
    let city = g.active_emergencies[0].city;
    assert_eq!(g.cities[&city].owner, 1);
    g.active_emergencies[0].contributions.insert(2, 12);
    assert!(!g.has_met(0, 1) && !g.has_met(3, 2));
    let reader = g.player_decision_view(0);
    for v in [&reader, &reader.player_decision_view(0)] {
        assert!(v.active_emergencies.is_empty());
    }
    let reader = g.player_decision_view(3);
    for v in [&reader, &reader.player_decision_view(3)] {
        let shown = &v.active_emergencies[0];
        assert_eq!(shown.target, 1);
        assert!(!v.cities.contains_key(&city));
        assert_eq!(shown.city, 0);
        assert_eq!(shown.original_owner, UNKNOWN_SEAT);
        assert!(shown.members.is_empty() && shown.contributions.is_empty());
    }
    // Once the objective is in sight the member can act on it.
    g.spawn_unit("scout", 2, (6, 6));
    g.board_written();
    let member = g.player_decision_view(2);
    for v in [&member, &member.player_decision_view(2)] {
        assert!(v.emergency_war_pair(1, 2));
        assert_eq!(v.emergency_objective(2).unwrap().city, city);
        assert_eq!(v.active_emergencies[0].contributions[&2], 12);
    }
    assert_eq!(g.active_emergencies[0].city, city);
}

#[cfg(any())]
fn a_masked_member_list_cannot_admit_an_outsider_to_a_scoring_project() {
    let mut g = pass(capture(), "send_military_aid");
    let aid = "EMERGENCY_SEND_MILITARY_AID";
    assert!(g.aid_requests[0].admits(2));
    g.aid_requests[0].scores.insert(2, 175.);
    let fair = "EMERGENCY_WORLDS_FAIR";
    g.competition = Some(Competition {
        kind: fair.into(),
        target: None,
        ends: g.turn + 5,
        members: BTreeSet::from([1, 2]),
        scores: BTreeMap::from([(1, 5.), (2, 9.)]),
    });
    assert!(!g.has_met(3, 2));
    for p in 0..4 {
        let reader = g.player_decision_view(p);
        for v in [&reader, &reader.player_decision_view(p)] {
            for kind in [aid, fair] {
                assert_eq!(v.host_competition(p, kind), g.host_competition(p, kind));
            }
            if p == 0 {
                assert!(v.aid_requests.is_empty() && v.competition.is_none());
            } else if p == 3 {
                assert!(v.aid_requests.is_empty());
                let visible = v.competition.as_ref().unwrap();
                assert!(!visible.admits(3));
                assert_eq!(visible.members, BTreeSet::from([1]));
                assert_eq!(visible.scores, BTreeMap::from([(1, 5.)]));
            }
        }
    }
    assert_eq!(g.aid_requests[0].members, BTreeSet::from([2]));
    assert_eq!(g.competition.as_ref().unwrap().members.len(), 2);
}
