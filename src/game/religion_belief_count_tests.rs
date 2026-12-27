//! Native pantheons must not consume one of a religion's four belief slots.

use super::*;

fn founder() -> (Game, Pos) {
    let mut game = Game::new(2, 24, 16, 76_332, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let pos = game.units[&settler].pos;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    game.players[0].religion = Some("Buddhism".to_string());
    game.players[0].pantheon = Some("divine_spark".to_string());
    game.players[0].religion_beliefs = vec![
        "divine_spark".into(),
        "work_ethic".into(),
        "pilgrimage".into(),
    ];
    (game, pos)
}

fn apostle(game: &mut Game, pos: Pos) -> u32 {
    let unit = game.spawn_test_unit("apostle", 0, pos);
    game.units.get_mut(&unit).unwrap().religion = Some("Buddhism".to_string());
    unit
}

#[cfg(any())]
fn pantheon_leaves_the_fourth_belief_legal_and_executable() {
    let (mut game, pos) = founder();
    game.players[0].religion_beliefs.push("holy_order".into());
    let unit = apostle(&mut game, pos);
    let fourth = Action::EvangelizeBelief {
        unit,
        belief: crate::name!("mosque"),
    };
    assert!(game.legal_actions(0).contains(&fourth));
    game.apply(0, &fourth).unwrap();
    assert!(!game.units.contains_key(&unit));
    assert_eq!(game.religion_belief_count(0), 4);
    assert!(game.players[0]
        .religion_beliefs
        .contains(&"divine_spark".into()));

    let extra = apostle(&mut game, pos);
    assert!(!game.legal_actions(0).iter().any(|action| {
        matches!(action, Action::EvangelizeBelief { unit, .. } if *unit == extra)
    }));
    assert!(game
        .apply(
            0,
            &Action::EvangelizeBelief {
                unit: extra,
                belief: crate::name!("wat"),
            }
        )
        .is_err());
    assert!(game.units.contains_key(&extra));
}

#[cfg(any())]
fn pantheon_does_not_award_full_development_at_three_religion_beliefs() {
    let (mut game, pos) = founder();
    let unit = apostle(&mut game, pos);
    game.apply(
        0,
        &Action::EvangelizeBelief {
            unit,
            belief: crate::name!("holy_order"),
        },
    )
    .unwrap();
    let moment = "historic_moment:religion_fully_developed";
    assert!(!game.players[0].counters.contains_key(moment));
    let unit = apostle(&mut game, pos);
    game.apply(
        0,
        &Action::EvangelizeBelief {
            unit,
            belief: crate::name!("mosque"),
        },
    )
    .unwrap();
    assert_eq!(game.players[0].counters.get(moment), Some(&1));
}

#[cfg(any())]
fn pantheon_does_not_relax_taken_belief_or_category_guards() {
    let (mut game, pos) = founder();
    game.players[0].religion_beliefs.push("holy_order".into());
    game.players[1].religion_beliefs.push("mosque".into());
    let unit = apostle(&mut game, pos);
    for belief in ["mosque", "scripture"] {
        let action = Action::EvangelizeBelief {
            unit,
            belief: Name::new(belief),
        };
        assert!(!game.legal_actions(0).contains(&action));
        assert!(game.apply(0, &action).is_err());
        assert!(game.units.contains_key(&unit));
    }
}

/// ReligionScreen.lua:466 offers every class but Pantheon beside the Follower
/// belief on founding day.
#[cfg(any())]
fn a_religion_may_be_founded_with_an_enhancer_and_an_apostle_adds_the_founder_belief() {
    let (mut game, pos) = founder();
    let city = game.player_city_ids(0)[0];
    let site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|tile| *tile != pos)
        .unwrap();
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("holy_site"), site);
    let player = &mut game.players[0];
    player.religion = None;
    player.religion_beliefs.clear();
    player.prophet_pending = true;
    let found = |founder: Name| Action::FoundReligion {
        follower: crate::name!("work_ethic"),
        founder,
        city: None,
    };
    let legal = game.legal_actions(0);
    for second in ["pilgrimage", "defender_of_the_faith", "mosque"] {
        assert!(legal.contains(&found(Name::new(second))), "{second}");
    }
    for refused in ["choral_music", "divine_spark"] {
        assert!(!legal.contains(&found(Name::new(refused))), "{refused}");
        assert!(game.apply(0, &found(Name::new(refused))).is_err());
    }
    game.apply(0, &found(crate::name!("defender_of_the_faith")))
        .unwrap();

    let religion = game.players[0].religion.clone();
    let unit = apostle(&mut game, pos);
    game.units.get_mut(&unit).unwrap().religion = religion;
    let add = |belief: Name| Action::EvangelizeBelief { unit, belief };
    let legal = game.legal_actions(0);
    assert!(legal.contains(&add(crate::name!("mosque"))));
    assert!(legal.contains(&add(crate::name!("pilgrimage"))));
    assert!(!legal.contains(&add(crate::name!("holy_order"))));
    assert!(game.apply(0, &add(crate::name!("holy_order"))).is_err());
    game.apply(0, &add(crate::name!("pilgrimage"))).unwrap();
    assert_eq!(game.religion_belief_count(0), 3);
}
