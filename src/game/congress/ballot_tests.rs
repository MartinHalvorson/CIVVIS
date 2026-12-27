//! What a ballot offers, against `DLC/Expansion2/Scripts/WorldCongress.lua` and
//! the 2,770 ballots of 256 live games.

use super::*;

fn world(players: usize, seed: u64) -> Game {
    let mut game = Game::new_full(players, 26, 16, seed, 300, 0, false);
    for pid in 0..players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    game
}

/// The targets of `id` in the world's present era.
fn targets(game: &Game, id: &str) -> Vec<String> {
    game.regular_congress_candidates()
        .into_iter()
        .find(|resolution| resolution.id == id)
        .map(|resolution| {
            resolution
                .choices
                .iter()
                .filter_map(|choice| choice.strip_prefix("A:"))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(any())]
fn each_resolution_offers_the_targets_the_game_offers() {
    let mut game = world(2, 5_001);
    game.world_era = 2;
    assert_eq!(
        targets(&game, "military_advisory"),
        [
            "recon",
            "melee",
            "ranged",
            "siege",
            "anti_cavalry",
            "light_cavalry",
            "heavy_cavalry"
        ]
    );
    let districts = targets(&game, "urban_development_treaty");
    assert_eq!(districts.len(), 12);
    for later in ["aerodrome", "water_park"] {
        assert!(!districts.contains(&later.to_string()), "{later}");
    }
    for never in ["aqueduct", "neighborhood", "spaceport", "canal", "dam"] {
        assert!(!districts.contains(&never.to_string()), "{never}");
    }
    game.world_era = 4;
    assert_eq!(targets(&game, "urban_development_treaty").len(), 13);

    game.world_era = 5;
    assert_eq!(targets(&game, "urban_development_treaty").len(), 14);
    let governments = targets(&game, "world_ideology");
    assert_eq!(governments.len(), 12, "in use or not");
    assert!(!governments.contains(&"chiefdom".to_string()));
    assert_eq!(targets(&game, "heritage_organization").len(), 8);

    game.world_era = 6;
    assert_eq!(targets(&game, "public_works_program").len(), 10);
    assert_eq!(
        targets(&game, "deforestation_treaty"),
        ["jungle", "forest", "marsh"]
    );
    for tile in game.map.tiles.values_mut() {
        tile.feature = None;
    }
    assert_eq!(targets(&game, "deforestation_treaty").len(), 3);
    for id in PUBLIC_WORKS_PROJECTS {
        assert!(game.rules.projects.contains_key(id), "{id}");
    }
}

#[cfg(any())]
fn patronage_leaves_out_a_class_with_nobody_left() {
    let mut game = world(2, 5_002);
    game.world_era = 2;
    assert_eq!(targets(&game, "patronage").len(), 9);
    while let Some(id) = game
        .current_great_person("prophet")
        .map(|(id, _)| id.to_string())
    {
        game.retire_great_person(id, "prophet");
    }
    let classes = targets(&game, "patronage");
    assert_eq!(classes.len(), 8);
    assert!(!classes.contains(&"prophet".to_string()));
}

#[cfg(any())]
fn a_ballot_names_the_voter_and_the_civilizations_it_has_met() {
    let mut game = world(3, 5_003);
    game.record_contact(0, 1);
    game.world_era = 2;
    let trade = game
        .regular_congress_candidates()
        .into_iter()
        .find(|resolution| resolution.id == "trade_policy")
        .unwrap();
    assert_eq!(trade.choices.len(), 6);
    game.congress = Some(CongressSession {
        convened: game.turn,
        closes: game.turn + 1,
        resolutions: vec![trade],
    });
    let seen = |game: &Game, pid: usize| {
        game.congress_session_for(pid).unwrap().resolutions[0]
            .choices
            .clone()
    };
    assert_eq!(seen(&game, 0), ["A:0", "A:1", "B:0", "B:1"]);
    assert_eq!(seen(&game, 2), ["A:2", "B:2"], "it has met nobody");
    assert_eq!(
        game.player_decision_view(0).congress.unwrap().resolutions[0].choices,
        seen(&game, 0)
    );
    game.current = 2;
    let offered: BTreeSet<Name> = game
        .legal_actions(2)
        .into_iter()
        .filter_map(|action| match action {
            Action::CongressVote { choice, .. } => Some(Name::new(&choice)),
            _ => None,
        })
        .collect();
    assert_eq!(offered.len(), 2);
    assert!(game.do_congress_vote(0, "trade_policy", "A:2", 1).is_err());
    game.do_congress_vote(0, "trade_policy", "A:1", 1).unwrap();
    game.do_congress_vote(2, "trade_policy", "A:2", 1).unwrap();
}

/// 7,481 pairs of live sessions, one after the other: 1,380 share a resolution
/// and none share both. A free draw would share in about a third.
#[cfg(any())]
fn a_session_never_repeats_both_resolutions_of_the_last() {
    let mut game = world(2, 5_004);
    game.world_era = 4;
    let pool = game.regular_congress_candidates().len() as f64;
    let mut last: BTreeSet<String> = BTreeSet::new();
    let (mut pairs, mut shared) = (0, 0);
    for _ in 0..600 {
        game.congress = None;
        game.convene_congress();
        let now: BTreeSet<String> = game
            .congress
            .take()
            .unwrap()
            .resolutions
            .into_iter()
            .map(|resolution| resolution.id)
            .collect();
        assert_eq!(now.len(), 2);
        if !last.is_empty() {
            let both = now.intersection(&last).count();
            assert!(both < 2);
            pairs += 1;
            shared += both;
        }
        game.active_congress_effects = now
            .iter()
            .map(|id| CongressEffect {
                resolution: id.clone(),
                outcome: "A".to_string(),
                target: "0".to_string(),
                expires: game.turn + 20,
            })
            .collect();
        last = now;
    }
    let rate = f64::from(shared as u32) / f64::from(pairs);
    assert!((rate - 2.0 / (pool - 1.0)).abs() < 0.06, "{rate}");
}

/// When an era has taken one of the last two out of the pool, the other comes
/// back one time in `pool`, and always in second place.
#[cfg(any())]
fn a_resolution_of_the_last_session_only_ever_sits_second() {
    let mut game = world(2, 5_014);
    game.world_era = 4;
    let pool: Vec<String> = game
        .regular_congress_candidates()
        .into_iter()
        .map(|candidate| candidate.id)
        .collect();
    game.active_congress_effects = vec![CongressEffect {
        resolution: pool[0].clone(),
        outcome: "A".to_string(),
        target: "0".to_string(),
        expires: game.turn + 20,
    }];
    let effects = game.active_congress_effects.clone();
    let sessions = 6_000;
    let mut back = 0;
    for _ in 0..sessions {
        game.congress = None;
        game.active_congress_effects = effects.clone();
        game.convene_congress();
        let sat = game.congress.take().unwrap().resolutions;
        assert_eq!(sat.len(), 2);
        assert_ne!(sat[0].id, pool[0]);
        back += u32::from(sat[1].id == pool[0]);
    }
    let rate = f64::from(back) / f64::from(sessions);
    assert!((rate - 1.0 / pool.len() as f64).abs() < 0.012, "{rate}");
}

/// `GoalTrigger` `EMERGENCY_TRIGGER_TAKE_CITY`: the city taken is enough.
#[cfg(any())]
fn a_member_wins_a_military_emergency_by_taking_the_city_and_keeping_it() {
    // So is a City-State Emergency, whose city no longer has to be freed.
    for kind in ["military", "city_state"] {
        let mut game = world(3, 5_005);
        for (one, other) in [(0, 1), (0, 2), (1, 2)] {
            game.record_contact(one, other);
        }
        let city = game.player_city_ids(1)[0];
        game.at_war.insert(pair(0, 1));
        game.active_emergencies.push(Emergency {
            id: 900,
            kind: kind.to_string(),
            target: 1,
            city,
            original_owner: 2,
            members: BTreeSet::from([0]),
            contributions: BTreeMap::from([(0, 5)]),
            started: game.turn,
            ends: game.turn + 30,
            religion: None,
            turns_held: 0,
        });
        let before = (
            game.players[0].diplomatic_favor,
            game.players[1].diplomatic_favor,
        );
        game.capture_city(city, 0);
        game.do_keep_city(0, city).unwrap();
        assert_eq!(game.active_emergencies.len(), 1, "{kind}");
        game.turn += 1;
        game.process_emergencies();
        assert!(game.active_emergencies.is_empty(), "{kind}");
        assert_eq!(game.players[0].diplomatic_favor, before.0 + 100.0, "{kind}");
        assert_eq!(game.players[1].diplomatic_favor, before.1, "{kind}");
    }
}

/// A resolution without words is a vote on "A" or "B".
#[cfg(any())]
fn every_resolution_says_what_each_side_does() {
    let mut game = world(2, 5_001);
    game.players[0].religion = Some("Catholicism".to_string());
    let mut offered = BTreeSet::from(["world_leader".to_string()]);
    for era in 1..=8 {
        game.world_era = era;
        offered.extend(
            game.regular_congress_candidates()
                .into_iter()
                .map(|resolution| resolution.id),
        );
    }
    let worded: BTreeSet<String> = congress_words(&game.rules)
        .into_iter()
        .map(|(id, [a, b])| {
            assert!(a.contains("{}") && b.contains("{}"), "{id} names no target");
            id.to_string()
        })
        .collect();
    assert_eq!(offered, worded);
}
