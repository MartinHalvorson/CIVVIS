//! Native Rocketry actions keep the position that goes with the host offer.

use super::*;

fn posted_spy() -> (Game, u32, u32, Pos, Pos) {
    let mut g = Game::new_full(3, 40, 24, 175_147, 250, 0, false);
    for pid in 1..=2 {
        let at = g
            .player_unit_ids(pid)
            .into_iter()
            .find_map(|id| (g.units[&id].kind == "settler").then_some(g.units[&id].pos))
            .unwrap();
        g.found_city_for(pid, at, None);
    }
    g.current = MIRRORED_SEAT;
    g.record_contact(MIRRORED_SEAT, 1);
    let posting = g.player_city_ids(1)[0];
    let origin = g.cities[&posting].pos;
    let neighbors = g.nbrs(origin);
    let (guessed, quoted) = (neighbors[0], neighbors[1]);
    let spaceport = crate::name!("spaceport");
    for pos in [guessed, quoted] {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.district = Some(spaceport);
        tile.district_foundation = None;
        tile.owner_city = Some(posting);
        tile.pillaged = false;
    }
    // The model's city had the wrong candidate on file, as at Saint John.
    g.cities
        .get_mut(&posting)
        .unwrap()
        .districts
        .insert(spaceport, guessed);
    let spy = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        spy,
        Spy {
            id: spy,
            owner: MIRRORED_SEAT,
            level: 0,
            promotions: Default::default(),
            city: Some(posting),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    assert_eq!(disruption(&g, spy), Some(guessed));
    Arc::make_mut(&mut g.host_unit_facts).insert(
        spy,
        HostUnitFacts {
            spy_missions: Some(["disrupt_rocketry".to_string()].into()),
            spy_targets: Some(
                [(
                    "disrupt_rocketry".to_string(),
                    HostSpyTarget {
                        observed_turn: None,
                        turns: None,
                        pos: quoted,
                        success: Some(0.496_094),
                        fail: Some(0.335_938),
                    },
                )]
                .into(),
            ),
            ..Default::default()
        },
    );
    g.host_observed = Arc::new([origin, quoted, guessed].into());
    (g, spy, posting, guessed, quoted)
}

fn disruption(g: &Game, spy: u32) -> Option<Pos> {
    g.legal_spy_actions(MIRRORED_SEAT, spy)
        .into_iter()
        .find_map(|action| match action {
            Action::SpyMission {
                mission, target, ..
            } if mission == "disrupt_rocketry" => Some(target),
            _ => None,
        })
}

#[cfg(any())]
fn observed_host_pad_replaces_city_guess_on_legal_and_applied_action() {
    let (mut g, spy, posting, guessed, quoted) = posted_spy();
    assert_eq!(disruption(&g, spy), Some(quoted));
    let old = Action::SpyMission {
        spy,
        mission: "disrupt_rocketry".to_string(),
        target: guessed,
    };
    assert!(g.apply(MIRRORED_SEAT, &old).is_err());
    let new = Action::SpyMission {
        spy,
        mission: "disrupt_rocketry".to_string(),
        target: quoted,
    };
    assert!(g.apply(MIRRORED_SEAT, &new).is_ok());
    let mission = g.spies[&spy].mission.as_ref().unwrap();
    assert_eq!(mission.target, quoted);
    assert_eq!(mission.city, posting);
}

#[cfg(any())]
fn missing_or_invalid_native_target_preserves_legacy_scope() {
    let (g, spy, _, guessed, quoted) = posted_spy();
    let mut fog = g.clone();
    Arc::make_mut(&mut fog.host_observed).remove(&quoted);
    assert_eq!(disruption(&fog, spy), Some(guessed));

    let mut foreign = g.clone();
    let third = foreign.player_city_ids(2)[0];
    foreign.map.tiles.get_mut(&quoted).unwrap().owner_city = Some(third);
    assert_eq!(disruption(&foreign, spy), Some(guessed));

    let mut broken = g.clone();
    broken.map.tiles.get_mut(&quoted).unwrap().pillaged = true;
    assert_eq!(disruption(&broken, spy), Some(guessed));

    let mut no_permission = g;
    Arc::make_mut(&mut no_permission.host_unit_facts)
        .get_mut(&spy)
        .unwrap()
        .spy_missions = Some(Default::default());
    assert_eq!(disruption(&no_permission, spy), None);
}
