//! Alliance offers are per partner and per host frame, including in Solo
//! where the acting computer can be a different seat from the human.

use super::*;
use crate::game::{Action, ActionFamilies, Game};

fn board() -> (Snapshot, StateSnapshot) {
    let mut state = state_from_json(
        r#"{"turn":72, "civics":["CIVIC_EARLY_EMPIRE","CIVIC_CIVIL_SERVICE"],
            "cities":[{"id":1,"name":"Roma","x":3,"y":3,"pop":5,"capital":true}],
            "rivals":[
             {"player":3,"civ":"CIVILIZATION_INCA","diplomatic_state":"DIPLO_STATE_DECLARED_FRIEND",
              "alliance_offers":["ALLIANCE_RESEARCH","ALLIANCE_ECONOMIC","ALLIANCE_UNKNOWN"]},
             {"player":0,"civ":"CIVILIZATION_JAPAN","diplomatic_state":"DIPLO_STATE_DECLARED_FRIEND",
              "alliance_offers":[]}]}"#,
    )
    .unwrap();
    assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
    state.seat.players = 4;
    state.seat.local_player = 1;
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: state.turn,
        width: 20,
        height: 20,
        chunk: 1,
        plots: vec![serde_json::from_str(r#"{"x":3,"y":3,"t":"TERRAIN_GRASS"}"#).unwrap()],
    }]);
    (snapshot, state)
}

fn proposal(player: usize, kind: Option<&str>) -> Action {
    Action::ProposeDeal {
        player,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: true,
        friendship: kind.is_some(),
        peace: false,
        alliance: kind.map(str::to_owned),
    }
}

fn offered(game: &Game, player: usize, kind: &str) -> bool {
    let action = proposal(player, Some(kind));
    let legal = game
        .legal_actions_within(0, ActionFamilies::DIPLOMACY)
        .contains(&action);
    assert_eq!(game.clone().apply(0, &action).is_ok(), legal);
    legal
}

#[test]
fn the_seats_offers_need_no_rival_civics_and_grant_no_passage() {
    let (snapshot, state) = board();
    let mut game = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0).game;
    assert!(game.players[3].civics.is_empty());
    assert!(offered(&game, 3, "research"));
    assert!(offered(&game, 3, "economic"));
    assert!(!offered(&game, 3, "military"));
    assert!(!offered(&game, 1, "research"));
    assert!(game.apply(0, &proposal(3, None)).is_err());
    game.apply(0, &proposal(3, Some("research"))).unwrap();
    let ask = game.pending_deals.last().unwrap();
    assert_eq!(ask.alliance.as_deref(), Some("research"));
    assert!(!ask.open_borders);
    assert!(!game.are_allied(0, 3));
}

#[test]
fn offers_are_replaced_on_replan_and_expire_even_without_a_new_menu() {
    let (snapshot, mut state) = board();
    let mut live = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    state.frame += 1;
    state.rivals[0].alliance_offers = vec!["ALLIANCE_MILITARY".into()];
    live.sync(&snapshot, &state, 0);
    assert!(offered(&live.game, 3, "military"));
    assert!(!offered(&live.game, 3, "research"));
    live.game.turn += 1;
    assert!(!offered(&live.game, 3, "military"));
    state.turn += 1;
    state.rivals[0].diplomatic_state = Some("DIPLO_STATE_FRIENDLY".into());
    live.sync(&snapshot, &state, 0);
    assert!(!offered(&live.game, 3, "military"));
    state.rivals[0].diplomatic_state = Some("DIPLO_STATE_DECLARED_FRIEND".into());
    state.rivals[0].alliance_offers.clear();
    live.sync(&snapshot, &state, 0);
    assert!(!offered(&live.game, 3, "military"));
    state.rivals[0].alliance_offers = vec!["ALLIANCE_CULTURAL".into(), "ALLIANCE_RELIGIOUS".into()];
    live.sync(&snapshot, &state, 0);
    assert!(offered(&live.game, 3, "cultural"));
    assert!(offered(&live.game, 3, "religious"));
    state.rivals.clear();
    live.sync(&snapshot, &state, 0);
    assert!(!offered(&live.game, 3, "religious"));
}

#[test]
fn the_hosts_offer_never_overrides_our_own_laws_or_a_war() {
    let (snapshot, mut state) = board();
    state.rivals[0].at_war = true;
    let game = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0).game;
    assert!(!offered(&game, 3, "research"));
    state.rivals[0].at_war = false;
    state.civics.clear();
    let game = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0).game;
    assert!(!offered(&game, 3, "research"));
}

#[test]
fn joint_war_uses_the_actors_current_menu_and_never_starts_a_war_by_itself() {
    let (snapshot, mut state) = board();
    state.civics.push("CIVIC_FOREIGN_TRADE".into());
    state.rivals[1].diplomatic_state = Some("DIPLO_STATE_NEUTRAL".into());
    // Host 1 is acting, 3 is the partner. Only host 0 is a met third party.
    state.rivals[0].joint_war_targets = vec![0, 1, 2, 3, 62];
    let mut live = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    assert!(live.game.players[3].civics.is_empty());
    for target in 0..4 {
        assert_eq!(live.game.host_joint_war(0, 3, target), Some(target == 1));
    }
    assert_eq!(live.game.host_joint_war(3, 0, 1), None);
    assert!(offered(&live.game, 3, "research"));
    let invite = Action::ProposeJointWar {
        player: 3,
        target: 1,
    };
    let mut copy = live.game.clone();
    copy.apply(0, &invite).unwrap();
    let ask = copy.pending_deals.last().unwrap();
    assert_eq!((ask.from, ask.to, ask.joint_war_target), (0, 3, Some(1)));
    assert!(!copy.is_at_war(0, 1) && !copy.is_at_war(3, 1));
    live.game.turn += 1;
    assert!(live.game.apply(0, &invite).is_err());
    state.frame += 1;
    state.rivals[0].joint_war_targets.clear();
    live.sync(&snapshot, &state, 0);
    assert!(live.game.apply(0, &invite).is_err());
    state.rivals[0].joint_war_targets.push(0);
    state.rivals[1].at_war = true;
    live.sync(&snapshot, &state, 0);
    assert!(live.game.apply(0, &invite).is_err());
    state.rivals[1].at_war = false;
    state.civics.clear();
    let mut live = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    assert!(live.game.apply(0, &invite).is_err());
}

/// Whom a rival is allied with crosses by host player ID, counts toward who would
/// answer a war on it, and is gone with the alliance. An older export says nothing.
#[test]
fn a_rivals_allies_answer_a_war_on_it() {
    let (snapshot, mut state) = board();
    state.rivals[0].diplomatic_state = Some("DIPLO_STATE_NEUTRAL".into());
    state.rivals[1].diplomatic_state = Some("DIPLO_STATE_NEUTRAL".into());
    let (inca, japan) = (3, 1);
    let mut live = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    assert!(live.game.allies_who_would_answer(0, inca).is_empty());

    // Host player 0 is Japan, 1 is our own seat and 9 is nobody it has met.
    state.rivals[0].allied_with = Some(vec![0, 1, 9]);
    state.turn += 1;
    live.sync(&snapshot, &state, 0);
    assert_eq!(live.game.players[inca].shown_allies, vec![japan]);
    assert_eq!(live.game.players[japan].shown_allies, vec![inca]);
    assert!(
        live.game.players[inca].alliances.is_empty(),
        "no rule reads it"
    );
    let answer = |game: &Game| game.allies_who_would_answer(0, inca);
    assert_eq!(answer(&live.game), [japan].into());
    assert_eq!(answer(&live.game.player_decision_view(0)), [japan].into());

    state.rivals[0].allied_with = Some(Vec::new());
    state.turn += 1;
    live.sync(&snapshot, &state, 0);
    assert!(answer(&live.game).is_empty());
    assert!(live.game.players[japan].shown_allies.is_empty());
}
