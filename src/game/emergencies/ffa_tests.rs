//! A stale call and a stale support vote have to fail even when hand-written.
//! Other kinds keep their ordinary callers and both sides of the ballot.

use super::*;

fn request(kind: &str) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        ..GameOptions::new(4, 36, 24, 29_201, 250, 0)
    });
    for pid in 0..4 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
        for j in 0..pid {
            g.record_contact(pid, j);
        }
        g.players[pid].diplomatic_favor = 100.;
    }
    g.turn = 72;
    g.world_era = 2;
    g.current = 0;
    let city = g.player_city_ids(1)[0];
    g.cities.get_mut(&city).unwrap().original_owner = 2;
    g.call_emergency(kind, 1, city, None, BTreeSet::from([0, 2]));
    assert_eq!(g.pending_emergencies.len(), 1);
    let id = g.pending_emergencies[0].id;
    (g, id)
}

fn session(kind: &str) -> (Game, String) {
    let (mut g, id) = request(kind);
    let resolution = Game::emergency_resolution_id(id);
    g.pending_emergencies[0].called_by = Some(2);
    g.congress = Some(CongressSession {
        convened: g.turn,
        closes: g.turn + 2,
        resolutions: vec![CongressResolution {
            id: resolution.clone(),
            title: kind.into(),
            choices: vec!["A:support".into(), "B:oppose".into()],
            ballots: BTreeMap::new(),
        }],
    });
    (g, resolution)
}

fn options(g: &Game, pid: usize, id: &str) -> Vec<String> {
    g.legal_actions_within(pid, ActionFamilies::DEALS)
        .into_iter()
        .filter_map(|a| match a {
            Action::CongressVote {
                resolution, choice, ..
            } if resolution == id => Some(choice),
            _ => None,
        })
        .collect()
}

#[cfg(any())]
fn military_calls_drop_out_of_both_menus_and_direct_orders_keep_their_favor() {
    let (mut g, id) = request("military");
    let call = Action::CallSpecialSession { request: id };
    for mode in [None, Some(DuelTrades::Ppl), Some(DuelTrades::RoyalRumble)] {
        let mut control = g.clone();
        control.duel_trades = mode;
        assert!(control
            .legal_actions_within(0, ActionFamilies::DEALS)
            .contains(&call));
        control.apply(0, &call).unwrap();
        assert_eq!(control.pending_emergencies[0].called_by, Some(0));
    }
    g.duel_trades = Some(DuelTrades::CplFfa);
    for mut board in [g.clone(), g.player_decision_view(0)] {
        let before = board.players[0].diplomatic_favor;
        let log = board.log.len();
        assert!(!board
            .legal_actions_within(0, ActionFamilies::DEALS)
            .contains(&call));
        assert!(board.apply(0, &call).is_err());
        assert_eq!(board.players[0].diplomatic_favor, before);
        assert_eq!(board.pending_emergencies[0].called_by, None);
        assert_eq!(board.log.len(), log);
    }
}

#[cfg(any())]
fn even_after_a_reload_a_military_ballot_can_only_be_opposed_by_eligible_voters() {
    let (mut g, id) = session("military");
    let vote = |text: &str| Action::CongressVote {
        resolution: id.clone().into(),
        choice: text.into(),
        votes: 1,
    };
    assert_eq!(options(&g, 0, &id), ["A:support", "B:oppose"]);
    g.duel_trades = Some(DuelTrades::CplFfa);
    let reloaded: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    let view = reloaded.player_decision_view(0);
    for mut board in [reloaded, view] {
        let favor = board.players[0].diplomatic_favor;
        assert_eq!(options(&board, 0, &id), ["B:oppose"]);
        assert!(board.apply(0, &vote("A:support")).is_err());
        assert_eq!(board.players[0].diplomatic_favor, favor);
        board.apply(0, &vote("B:oppose")).unwrap();
        assert_eq!(
            board.congress.as_ref().unwrap().resolutions[0].ballots[&0],
            ("B:oppose".into(), 1)
        );
    }
    g.current = 3;
    assert!(options(&g, 3, &id).is_empty());
    assert!(g.apply(3, &vote("B:oppose")).is_err());
    g.current = 1;
    assert_eq!(options(&g, 1, &id), ["B:oppose"]);
    g.apply(1, &vote("B:oppose")).unwrap();
}

#[cfg(any())]
fn aid_and_other_emergencies_still_have_callers_and_votes() {
    for kind in [
        "send_aid",
        "send_military_aid",
        "betrayal",
        "religious",
        "nuclear",
        "city_state",
    ] {
        let (mut g, id) = request(kind);
        g.duel_trades = Some(DuelTrades::CplFfa);
        let pid = usize::from(emergency_is_aid(kind));
        g.current = pid;
        let call = Action::CallSpecialSession { request: id };
        assert!(
            g.legal_actions_within(pid, ActionFamilies::DEALS)
                .contains(&call),
            "{kind}"
        );
        g.apply(pid, &call).unwrap();
        let (mut voting, resolution) = session(kind);
        voting.duel_trades = g.duel_trades;
        assert_eq!(
            options(&voting, 0, &resolution),
            ["A:support", "B:oppose"],
            "{kind}"
        );
        voting
            .do_congress_vote(0, &resolution, "A:support", 1)
            .unwrap();
    }
}

#[cfg(any())]
fn both_controllers_actually_vote_against_an_existing_call() {
    use crate::ai::{AdvancedAi, Ai, BasicAi};
    for mut ai in [
        Box::new(BasicAi::new()) as Box<dyn Ai>,
        Box::new(AdvancedAi::new()),
    ] {
        let (mut g, id) = session("military");
        g.duel_trades = Some(DuelTrades::CplFfa);
        let mark = g.log.len();
        ai.take_turn(&mut g, 0);
        let votes = g
            .log
            .since(mark)
            .filter_map(|(seat, a)| match a {
                Action::CongressVote {
                    resolution, choice, ..
                } if *seat == 0 && *resolution == id => Some(choice.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(votes, ["B:oppose"]);
    }
}
