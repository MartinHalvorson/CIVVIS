use super::*;

fn reference_count(game: &Game, ours: u32, position: Pos, threats: &[TheologicalThreat]) -> usize {
    threats
        .iter()
        .filter(|threat| {
            threat
                .strike_from
                .iter()
                .any(|from| *from != position && game.wdist(*from, position) <= 1)
                && game
                    .theological_exchange_preview_with_defender_at(threat.rival, ours, position)
                    .is_some_and(|(dealt, received, defender_hp)| {
                        dealt >= f64::from(defender_hp) || dealt > received
                    })
        })
        .count()
}

fn overlapping_threats() -> (Game, u32, Vec<TheologicalThreat>) {
    let (mut game, mine, rival, _) = chased().expect("fixture has an Apostle's threat boundary");
    let positions: Vec<Pos> = game
        .nbrs(game.units[&rival].pos)
        .into_iter()
        .filter(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.units_at(*position).is_empty()
        })
        .take(3)
        .collect();
    assert!(!positions.is_empty(), "fixture can place another rival");
    for position in positions {
        let additional = game.spawn_unit("apostle", 1, position);
        game.units.get_mut(&additional).unwrap().religion = Some("orthodoxy".into());
    }
    let threats = armed().theological_threats(&game, 0, mine);
    assert!(threats.len() >= 2, "fixture reads overlapping rival corps");
    (game, mine, threats)
}

#[cfg(any())]
fn safety_matches_the_original_count_on_every_tile_and_health_level() {
    let (mut game, mine, threats) = overlapping_threats();
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for health in [100, 50, 1] {
        game.units.get_mut(&mine).unwrap().hp = health;
        let mut safe = 0;
        let mut overlapping = 0;
        for position in positions.iter().copied() {
            let expected = reference_count(&game, mine, position, &threats);
            assert_eq!(
                AdvancedAi::theological_threats_reaching(&game, mine, position, &threats),
                expected,
                "full count at {position:?}, health {health}"
            );
            assert_eq!(
                AdvancedAi::theological_tile_is_safe(&game, mine, position, &threats),
                expected == 0,
                "safety at {position:?}, health {health}"
            );
            safe += usize::from(expected == 0);
            overlapping += usize::from(expected >= 2);
        }
        assert!(safe > 0, "fixture includes safe tiles");
        assert!(
            overlapping > 0,
            "fixture includes overlapping winning rivals"
        );
    }
}

#[cfg(any())]
fn an_empty_threat_list_is_safe_everywhere() {
    let (game, mine, _, _) = chased().expect("fixture has an Apostle's threat boundary");
    for position in game.map.tiles.keys().copied() {
        assert!(AdvancedAi::theological_tile_is_safe(
            &game,
            mine,
            position,
            &[]
        ));
        assert_eq!(reference_count(&game, mine, position, &[]), 0);
    }
}

#[cfg(any())]
fn a_city_blocks_only_the_other_players_theological_attacks() {
    let (mut game, mine, mut threats) = overlapping_threats();
    let here = game.units[&mine].pos;
    game.units.get_mut(&mine).unwrap().hp = 1;
    for threat in &mut threats {
        threat.every_blow = true;
    }
    assert!(AdvancedAi::every_blow_kills(&game, mine, here, &threats) > 0);
    assert!(!AdvancedAi::theological_tile_is_safe(
        &game, mine, here, &threats
    ));

    let mut rival_city = game.clone();
    rival_city.found_city_for(1, here, None);
    assert!(AdvancedAi::theological_threats_reaching(&rival_city, mine, here, &threats) > 0);

    game.found_city_for(0, here, None);
    assert_eq!(AdvancedAi::every_blow_kills(&game, mine, here, &threats), 0);
    assert_eq!(
        AdvancedAi::theological_threats_reaching(&game, mine, here, &threats),
        0
    );
    assert!(AdvancedAi::theological_tile_is_safe(
        &game, mine, here, &threats
    ));
    assert!(game
        .nbrs(here)
        .into_iter()
        .any(|at| { !AdvancedAi::theological_tile_is_safe(&game, mine, at, &threats) }));
}

#[cfg(any())]
fn an_inquisitor_can_cleanse_instead_of_fleeing_the_city() {
    let (mut game, mine, _, _) = chased().expect("fixture has a winning rival Apostle");
    let here = game.units[&mine].pos;
    game.remove_unit(mine);
    let source = game.found_city_for(0, here, None);
    let unit = game.spawn_unit("inquisitor", 0, here);
    let defender = game.units.get_mut(&unit).unwrap();
    defender.religion = Some("buddhism".into());
    defender.charges = 3;
    defender.hp = 1;
    let city = game.cities.get_mut(&source).unwrap();
    city.pressure.insert("orthodoxy".into(), 800.0);
    city.pressure.insert("buddhism".into(), 400.0);
    let mut ai = armed();
    ai.enable_religious_veto_defence_2();
    assert!(!ai.theological_threats(&game, 0, unit).is_empty());
    assert!(ai.advanced_religious_step(&mut game, 0, unit, false));
    assert_eq!(game.units[&unit].pos, here);
    assert_eq!(game.units[&unit].charges, 2);
    assert!(game.cities[&source].pressure["orthodoxy"] < 800.0);
}

#[cfg(any())]
fn a_sheltered_apostle_can_recover_the_last_home_majority() {
    let (mut game, mine, _, _) = chased().expect("fixture has a rival Apostle nearby");
    let here = game.units[&mine].pos;
    game.remove_unit(mine);
    let source = game.found_city_for(0, here, None);
    let unit = game.spawn_unit("apostle", 0, here);
    let defender = game.units.get_mut(&unit).unwrap();
    defender.religion = Some("buddhism".into());
    defender.charges = 3;
    let city = game.cities.get_mut(&source).unwrap();
    city.pressure.insert("orthodoxy".into(), 800.0);
    city.pressure.insert("buddhism".into(), 400.0);
    game.players[0].religion = Some("orthodoxy".into());
    let ai = armed();
    assert_eq!(ai.religious_unit_evades_apostles(&mut game, 0, unit), None);
    game.players[0].religion = Some("buddhism".into());
    assert_eq!(
        ai.religious_unit_evades_apostles(&mut game, 0, unit),
        Some(true)
    );
    assert_eq!(game.units[&unit].charges, 2);
    assert!(game.cities[&source].pressure["buddhism"] > 400.0);
    game.cities
        .get_mut(&source)
        .unwrap()
        .pressure
        .insert("buddhism".into(), 2500.0);
    game.units.get_mut(&unit).unwrap().moves_left = 2.0;
    assert_eq!(ai.religious_unit_evades_apostles(&mut game, 0, unit), None);
}
