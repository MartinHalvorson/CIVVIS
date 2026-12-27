use super::*;
use crate::game::{CongressResolution, CongressSession, EmergencyProposal};
use std::sync::Arc;

fn session() -> Game {
    let mut game = Game::new_full(2, 32, 20, 95_208, 250, 0, false);
    game.turn = 185;
    game.record_contact(0, 1);
    game.players[0].diplomatic_favor = 360.0;
    let ballot = |id: &str, choices: &[&str]| CongressResolution {
        id: id.into(),
        title: id.into(),
        choices: choices.iter().map(|s| s.to_string()).collect(),
        ballots: Default::default(),
    };
    game.congress = Some(CongressSession {
        convened: game.turn,
        closes: game.turn + 5,
        resolutions: vec![
            ballot("public_works_program", &["A:carbon_recapture"]),
            ballot("world_leader", &["A:0", "B:0", "A:1", "B:1"]),
        ],
    });
    game
}

#[cfg(any())]
fn every_assigned_non_diplomatic_strategy_casts_its_free_vote_once() {
    for target in VictoryTarget::ALL {
        if target == VictoryTarget::Diplomacy {
            continue;
        }
        for favor in [0.0, 360.0] {
            let mut game = session();
            game.players[0].diplomatic_favor = favor;
            let mut ai = AdvancedAi::targeting(target);
            ai.enable_tournament_ballots();
            // Even a temporary diplomatic posture may not spend this seat's
            // reserve on paid votes when the assigned goal is different.
            ai.vote_in_congress(&mut game, 0, GrandStrategy::Diplomacy);
            let voted = game.congress.clone();
            for resolution in &voted.as_ref().unwrap().resolutions {
                let (choice, votes) = &resolution.ballots[&0];
                assert_eq!(*votes, 1);
                assert!(resolution.choices.contains(choice));
            }
            ai.vote_in_congress(&mut game, 0, GrandStrategy::Recovery);
            assert_eq!(game.congress, voted);
            assert_eq!(game.players[0].diplomatic_favor, favor);
            assert_eq!(ai.victory_target(), Some(target));
        }
    }
}

#[cfg(any())]
fn a_regular_resolution_survives_a_disabled_victory_and_uses_only_visible_information() {
    let mut game = session();
    game.victory_conditions.diplomatic = false;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_tournament_ballots();
    let mut control = game.player_decision_view(0);
    let mut rival = game.congress.take().unwrap();
    rival.resolutions[1].ballots.insert(1, ("B:0".into(), 20));
    game.congress = Some(rival);
    let mut view = game.player_decision_view(0);
    assert_eq!(view.congress, control.congress);
    ai.vote_in_congress(&mut control, 0, GrandStrategy::Science);
    ai.vote_in_congress(&mut view, 0, GrandStrategy::Science);
    assert_eq!(view.congress, control.congress);
    assert!(view
        .congress
        .unwrap()
        .resolutions
        .iter()
        .all(|r| r.ballots[&0].1 == 1));
}

#[cfg(any())]
fn explicit_evaluations_host_sessions_and_emergency_eligibility_are_unchanged() {
    let mut game = session();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let original = game.congress.clone();
    ai.vote_in_congress(&mut game, 0, GrandStrategy::Culture);
    assert_eq!(game.congress, original);
    ai.enable_tournament_ballots();
    let mut host = game.clone();
    host.host_observed = Arc::new(BTreeSet::from([(0, 0)]));
    ai.vote_in_congress(&mut host, 0, GrandStrategy::Culture);
    assert_eq!(host.congress, original);

    game.pending_emergencies.push(EmergencyProposal {
        id: 42,
        kind: "city_state".into(),
        target: 1,
        city: 10,
        original_owner: 0,
        eligible: BTreeSet::new(),
        requested: game.turn,
        religion: None,
        called_by: None,
        taken_from: None,
    });
    game.congress.as_mut().unwrap().resolutions = vec![CongressResolution {
        id: "emergency:42".into(),
        title: "Emergency".into(),
        choices: vec!["A:support".into(), "B:oppose".into()],
        ballots: Default::default(),
    }];
    ai.vote_in_congress(&mut game, 0, GrandStrategy::Culture);
    assert!(game.congress.as_ref().unwrap().resolutions[0]
        .ballots
        .is_empty());
    game.pending_emergencies[0].eligible.insert(0);
    ai.vote_in_congress(&mut game, 0, GrandStrategy::Culture);
    assert_eq!(
        game.congress.as_ref().unwrap().resolutions[0].ballots[&0],
        ("A:support".to_string(), 1)
    );
}

#[cfg(any())]
fn the_adaptive_and_diplomatic_spending_policies_still_agree_with_the_original() {
    for mut ai in [
        AdvancedAi::new(),
        AdvancedAi::targeting(VictoryTarget::Diplomacy),
    ] {
        let mut original = session();
        let mut screen = original.clone();
        ai.vote_in_congress(&mut original, 0, GrandStrategy::Diplomacy);
        ai.enable_tournament_ballots();
        ai.vote_in_congress(&mut screen, 0, GrandStrategy::Diplomacy);
        assert_eq!(screen.congress, original.congress);
        assert_eq!(
            screen.players[0].diplomatic_favor,
            original.players[0].diplomatic_favor
        );
        assert!(screen.players[0].diplomatic_favor < 360.0);
    }
}

#[cfg(any())]
fn end_of_turn_fills_only_blank_regular_ballots_on_an_observed_board() {
    let mut game = session();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_tournament_ballots();
    let regular = &mut game.congress.as_mut().unwrap().resolutions;
    regular[0]
        .ballots
        .insert(0, ("A:carbon_recapture".into(), 4));
    regular.push(CongressResolution {
        id: "emergency:7".into(),
        title: "Special session".into(),
        choices: vec!["A:support".into(), "B:oppose".into()],
        ballots: Default::default(),
    });
    regular.push(CongressResolution {
        id: "empty".into(),
        title: "No eligible targets".into(),
        choices: vec![],
        ballots: Default::default(),
    });
    let mut expected = game.clone();
    ai.finish_tournament_ballots(&mut expected, 0);
    let chosen = &expected.congress.as_ref().unwrap().resolutions[1].ballots[&0];
    assert_eq!(chosen.1, 1);
    let other = game.congress.as_ref().unwrap().resolutions[1]
        .choices
        .iter()
        .find(|s| *s != &chosen.0)
        .unwrap()
        .clone();
    game.congress.as_mut().unwrap().resolutions[1]
        .ballots
        .insert(1, (other, 500));
    ai.finish_tournament_ballots(&mut game, 0);
    let result = game.congress.clone().unwrap();
    assert_eq!(result.resolutions[0].ballots[&0].1, 4);
    assert_eq!(&result.resolutions[1].ballots[&0], chosen);
    assert_eq!(result.resolutions[1].ballots[&1].1, 500);
    assert!(result.resolutions[2..].iter().all(|r| r.ballots.is_empty()));
    ai.finish_tournament_ballots(&mut game, 0);
    assert_eq!(game.congress, Some(result));
    assert_eq!(game.players[0].diplomatic_favor, 360.0);
}

#[cfg(any())]
fn the_last_free_vote_waits_for_a_city_decision_and_respects_session_bounds() {
    let mut game = session();
    let mut ai = AdvancedAi::new();
    let empty = game.congress.clone();
    ai.finish_tournament_ballots(&mut game, 0);
    assert_eq!(game.congress, empty);
    ai.enable_tournament_ballots();
    let mut live = game.clone();
    live.host_observed = Arc::new(BTreeSet::from([(0, 0)]));
    ai.finish_tournament_ballots(&mut live, 0);
    assert_eq!(live.congress, empty);
    let mut late = game.clone();
    late.turn = late.congress.as_ref().unwrap().closes;
    ai.finish_tournament_ballots(&mut late, 0);
    assert_eq!(late.congress, empty);
    let settler = |game: &Game, pid: usize| {
        game.player_unit_ids(pid)
            .into_iter()
            .find(|u| game.units[u].kind == "settler" && game.can_found_city(*u))
            .unwrap()
    };
    // The other side keeps a city, or taking this one would end it.
    let theirs = game.units[&settler(&game, 1)].pos;
    game.found_city_for(1, theirs, None);
    let unit = settler(&game, 0);
    game.apply(0, &Action::FoundCity { unit }).unwrap();
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().captured_from = Some(1);
    ai.finish_tournament_ballots(&mut game, 0);
    assert_eq!(game.congress, empty);
    game.apply(0, &Action::KeepCity { city }).unwrap();
    ai.finish_tournament_ballots(&mut game, 0);
    assert!(game
        .congress
        .as_ref()
        .unwrap()
        .resolutions
        .iter()
        .all(|r| r.ballots[&0].1 == 1));
}

#[cfg(any())]
fn heritage_organization_votes_outcome_b_against_culture_threat_on_non_culture_seat() {
    let mut game = session();
    game.world_era = 4;
    let res = CongressResolution {
        id: "heritage_organization".into(),
        title: "Heritage Organization".into(),
        choices: vec![
            "A:writing".into(),
            "B:writing".into(),
            "A:art".into(),
            "B:art".into(),
        ],
        ballots: Default::default(),
    };
    for (pid, domestic, foreign) in [(0, 100, 0), (1, 100, 48)] {
        let stats = Arc::make_mut(&mut game.observed_public_empire_stats)
            .entry(pid)
            .or_default();
        stats.domestic_tourists = Some(domestic);
        stats.foreign_tourists = Some(foreign);
    }
    for i in 0..3 {
        game.players[1]
            .great_work_pieces
            .push(crate::game::GreatWorkPiece {
                kind: "art".to_string(),
                era: 3,
                creator: format!("Artist {i}"),
                object: None,
                kept_in: None,
                doubles_tourism: false,
                made: 0,
            });
    }

    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    let cult = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        sci.congress_choice(&game, 0, &res, GrandStrategy::Science)
            .as_deref(),
        Some("B:art"),
        "Science seat bans the 42% Culture threat's top Great Work type"
    );
    assert_eq!(
        cult.congress_choice(&game, 0, &res, GrandStrategy::Culture)
            .as_deref(),
        Some("A:writing"),
        "Culture seat keeps voting Outcome A for Tourism"
    );
    assert_eq!(
        AdvancedAi::legacy()
            .congress_choice(&game, 0, &res, GrandStrategy::Science)
            .as_deref(),
        Some("A:writing"),
        "legacy() remains unchanged"
    );
}
