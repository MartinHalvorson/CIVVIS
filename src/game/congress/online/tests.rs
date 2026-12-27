use super::*;

fn entry() -> Game {
    let mut g = Game::new_full(3, 26, 16, 4_152, 300, 0, false);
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
    }
    // A ballot names only civilizations the voter has met.
    for (one, other) in [(0, 1), (0, 2), (1, 2)] {
        g.record_contact(one, other);
    }
    g.game_speed = GameSpeed::Online;
    g.world_era = 1;
    g.turn = 40;
    g.process_congress();
    assert!(g.congress.is_none());
    g.turn = 51;
    g.world_era = 2;
    g.world_era_since = g.turn;
    g
}

fn vote(g: &mut Game) {
    let session = g.congress.clone().unwrap();
    assert_eq!(session.convened, g.turn);
    assert_eq!(session.closes, g.turn + 1);
    assert_eq!(session.resolutions.len(), 2);
    for proposal in session.resolutions {
        for pid in 0..3 {
            g.do_congress_vote(pid, &proposal.id, &proposal.choices[0], 1)
                .unwrap();
        }
    }
}

fn laws() -> Game {
    let mut g = entry();
    g.process_congress();
    vote(&mut g);
    g.turn = 52;
    g.process_congress();
    assert!(g.congress.is_none());
    assert_eq!(g.active_congress_effects.len(), 2);
    assert!(g.active_congress_effects.iter().all(|r| r.expires == 72));
    g
}

fn propose(g: &mut Game, city: u32) {
    g.pending_emergencies.push(EmergencyProposal {
        id: 700,
        kind: "military".to_string(),
        target: 1,
        city,
        original_owner: 0,
        eligible: BTreeSet::from([0, 2]),
        requested: 70,
        religion: None,
        called_by: Some(0),
        taken_from: None,
    });
}

#[cfg(any())]
fn a_calendar_multiple_does_not_open_an_online_session_early() {
    let mut g = laws();
    let effects = g.active_congress_effects.clone();
    for turn in 53..=70 {
        g.turn = turn;
        g.process_congress();
        assert!(g.congress.is_none());
        assert_eq!(g.active_congress_effects, effects);
    }
    propose(&mut g, u32::MAX);
    g.turn = 71;
    g.process_congress();
    assert!(g.pending_emergencies.is_empty());
    assert_eq!(g.active_congress_effects, effects);
    vote(&mut g);
    g.turn = 72;
    g.process_congress();
    assert_eq!(g.active_congress_effects.len(), 2);
    assert!(g.active_congress_effects.iter().all(|r| r.expires == 92));
    assert_eq!(g.next_regular_congress, Some(91));
}

#[cfg(any())]
fn a_special_session_defers_the_regular_opening_and_the_expiry_together() {
    let mut g = laws();
    let city = g.player_city_ids(1)[0];
    propose(&mut g, city);
    g.turn = 71;
    g.process_congress();
    assert_eq!(g.last_special_session, 71);
    assert_eq!(g.congress.as_ref().unwrap().closes, 72);
    assert_eq!(g.next_regular_congress, Some(72));
    g.do_congress_vote(0, "emergency:700", "B:oppose", 1)
        .unwrap();
    let mut g: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(g.next_regular_congress, Some(72));
    g.turn = 72;
    g.process_congress();
    assert!(g.pending_emergencies.is_empty());
    assert_eq!(g.active_congress_effects.len(), 2);
    assert!(g.active_congress_effects.iter().all(|r| r.expires == 73));
    vote(&mut g);
    g.turn = 73;
    g.process_congress();
    assert_eq!(g.active_congress_effects.len(), 2);
    assert!(g.active_congress_effects.iter().all(|r| r.expires == 93));
    assert_eq!(g.next_regular_congress, Some(92));
}

#[cfg(any())]
fn a_capture_mid_round_waits_for_a_complete_round_of_voting() {
    let mut g = laws();
    g.turn = 62;
    let target = (0..3).max_by_key(|&pid| g.score(pid)).unwrap();
    let city = g.player_city_ids(target)[0];
    let founder = (target + 1) % 3;
    g.cities.get_mut(&city).unwrap().original_owner = founder;
    for tile in g.map.tiles.values_mut() {
        tile.continent = Some(0);
    }
    g.request_city_capture_emergency(target, city, founder);
    assert_eq!(g.pending_emergencies.len(), 1);
    assert!(g.congress.is_none());
    g.call_every_request();
    g.turn = 63;
    g.process_congress();
    assert_eq!(g.congress.as_ref().unwrap().closes, 64);
    assert_eq!(g.next_regular_congress, Some(71));
    g.turn = 64;
    g.process_congress();
    assert!(g.congress.is_none());
    assert!(g.active_congress_effects.iter().all(|r| r.expires == 72));
}

#[cfg(any())]
fn a_save_without_a_date_preserves_a_session_or_a_known_expiry() {
    let mut g = entry();
    g.process_congress();
    vote(&mut g);
    g.next_regular_congress = None;
    let save = serde_json::to_string(&g).unwrap();
    assert!(!save.contains("next_regular_congress"));
    let mut g: Game = serde_json::from_str(&save).unwrap();
    g.turn = 52;
    g.process_congress();
    assert_eq!(g.next_regular_congress, Some(71));
    g.next_regular_congress = None;
    g.turn = 60;
    g.process_congress();
    assert_eq!(g.next_regular_congress, Some(71));
    assert!(g.congress.is_none());
    g.active_congress_effects.clear();
    g.next_regular_congress = None;
    g.turn = 61;
    g.process_congress();
    assert_eq!(g.next_regular_congress, Some(80));
}
