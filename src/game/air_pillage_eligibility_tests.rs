use super::*;

fn fixture(district: bool) -> (Game, u32, Pos) {
    let mut game = Game::new_full(3, 40, 24, 936187, 1000, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = None;
        tile.district = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
        player.government = None;
        player.policies.clear();
        player.explored.extend(game.map.tiles.keys().copied());
    }
    let base = (6, 12);
    let target = (11, 12);
    game.found_city_for(0, base, None);
    let enemy_city = game.found_city_for(1, (12, 12), None);
    let tile = game.map.tiles.get_mut(&target).unwrap();
    tile.owner_city = Some(enemy_city);
    tile.pillaged = false;
    if district {
        tile.district = Some(crate::name!("campus"));
        game.cities
            .get_mut(&enemy_city)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), target);
        game.cities
            .get_mut(&enemy_city)
            .unwrap()
            .buildings
            .push(crate::name!("library"));
    } else {
        tile.improvement = Some(crate::name!("mine"));
    }
    game.at_war.insert((0, 1));
    game.current = 0;
    let bomber = game.spawn_test_unit("bomber", 0, base);
    game.spawn_test_unit("scout", 0, (10, 12));
    (game, bomber, target)
}

fn assert_occupied_target_rejected(kind: &str, owner: usize, district: bool) {
    let (mut game, bomber, target) = fixture(district);
    let occupant = game.spawn_test_unit(kind, owner, target);
    let action = Action::AirPillage {
        unit: bomber,
        target,
    };
    assert!(
        !game.air_pillageable_at(0, target),
        "{kind}/{owner}/{district}"
    );
    assert!(!game.legal_doctrine_actions(0, bomber).contains(&action));
    assert!(!game.legal_actions(0).contains(&action));
    let before = game.clone();
    assert!(game.apply(0, &action).is_err());
    assert_eq!(
        game.map.tiles[&target].pillaged,
        before.map.tiles[&target].pillaged
    );
    let city = game.map.tiles[&target].owner_city.unwrap();
    assert_eq!(
        game.cities[&city].pillaged_buildings,
        before.cities[&city].pillaged_buildings
    );
    assert_eq!(
        game.units[&bomber].attacks_left,
        before.units[&bomber].attacks_left
    );
    assert_eq!(
        game.units[&bomber].moves_left,
        before.units[&bomber].moves_left
    );
    assert_eq!(game.units[&occupant].hp, before.units[&occupant].hp);
}

#[cfg(any())]
fn air_pillage_rejects_civilian_occupied_districts() {
    for kind in [
        "builder",
        "settler",
        "trader",
        "apostle",
        "rock_band",
        "missionary",
    ] {
        assert_occupied_target_rejected(kind, 1, true);
    }
}

#[cfg(any())]
fn air_pillage_rejects_land_occupants_on_improvements_too() {
    for kind in ["builder", "warrior", "battering_ram", "anti_air_gun"] {
        assert_occupied_target_rejected(kind, 1, false);
    }
}

#[cfg(any())]
fn air_pillage_rejects_friendly_and_neutral_land_occupants() {
    for owner in [0, 2] {
        for district in [false, true] {
            assert_occupied_target_rejected("builder", owner, district);
        }
    }
}

#[cfg(any())]
fn removing_the_land_occupant_restores_air_pillage() {
    for district in [false, true] {
        let (mut game, bomber, target) = fixture(district);
        let builder = game.spawn_test_unit("builder", 1, target);
        assert!(!game.air_pillageable_at(0, target));
        game.remove_unit(builder);
        let action = Action::AirPillage {
            unit: bomber,
            target,
        };
        assert!(game.legal_doctrine_actions(0, bomber).contains(&action));
        assert!(game.legal_actions(0).contains(&action));
        game.apply(0, &action).unwrap();
        if district {
            let city = game.map.tiles[&target].owner_city.unwrap();
            assert!(game.cities[&city]
                .pillaged_buildings
                .contains(&crate::name!("library")));
        } else {
            assert!(game.map.tiles[&target].pillaged);
        }
    }
}

#[cfg(any())]
fn air_pillage_land_occupant_rule_does_not_change_ground_pillage() {
    let (mut game, _, target) = fixture(false);
    let raider = game.spawn_test_unit("warrior", 0, target);
    game.units.get_mut(&raider).unwrap().moves_left = 3.0;
    let action = Action::Pillage { unit: raider };
    assert!(game.legal_actions(0).contains(&action));
    game.apply(0, &action).unwrap();
    assert!(game.map.tiles[&target].pillaged);
}

#[cfg(any())]
fn ground_pillage_requires_its_full_movement_cost_before_doing_damage() {
    for (kind, depredation, cost, observed) in [
        ("horseman", false, 3.0, false),
        ("horseman", true, 1.0, false),
        ("horseman", false, 3.0, true),
        ("horseman", true, 1.0, true),
        // `MALON_RAIDER_LESS_MOVEMENT_PILLAGE`.
        ("malon_raider", false, 1.0, false),
        ("malon_raider", false, 1.0, true),
    ] {
        let (mut game, _, target) = fixture(false);
        let raider = game.spawn_test_unit(kind, 0, target);
        if depredation {
            game.units
                .get_mut(&raider)
                .unwrap()
                .promotions
                .insert(crate::name!("depredation"));
        }
        let action = Action::Pillage { unit: raider };
        let short = cost - 0.5;
        game.units.get_mut(&raider).unwrap().moves_left = short;
        if observed {
            game.host_observed = std::sync::Arc::new(std::collections::BTreeSet::from([target]));
        }
        let gold = game.players[0].gold;
        assert!(!game.legal_actions(0).contains(&action));
        assert!(!game.legal_doctrine_actions(0, raider).contains(&action));
        assert!(game.apply(0, &action).is_err());
        assert_eq!(game.units[&raider].moves_left, short);
        assert_eq!(game.players[0].gold, gold);
        assert!(!game.map.tiles[&target].pillaged);
        assert!(!game.players[0].counters.contains_key("pillages"));

        game.units.get_mut(&raider).unwrap().moves_left = cost;
        assert!(game.legal_actions(0).contains(&action));
        assert!(game.legal_doctrine_actions(0, raider).contains(&action));
        game.apply(0, &action).unwrap();
        assert!(game.map.tiles[&target].pillaged);
        assert_eq!(game.units[&raider].moves_left, 0.0);
    }
}

/// "3 Movement Points, or all your movement (if you have Movement Points of
/// less than 3)": a Warrior, Archer or Musketman pillages from a full turn's
/// movement, and from nothing less.
#[cfg(any())]
fn a_foot_soldier_pillages_with_its_full_movement() {
    for (kind, observed) in [
        ("warrior", false),
        ("archer", false),
        ("musketman", false),
        ("warrior", true),
    ] {
        let (mut game, _, target) = fixture(false);
        let raider = game.spawn_test_unit(kind, 0, target);
        let action = Action::Pillage { unit: raider };
        if observed {
            game.host_observed = std::sync::Arc::new(std::collections::BTreeSet::from([target]));
        }
        let full = game.unit_max_moves(raider);
        assert!(full < 3.0, "{kind} must be slower than the pillage cost");

        game.units.get_mut(&raider).unwrap().moves_left = full - 1.0;
        assert!(!game.legal_actions(0).contains(&action), "{kind}");
        assert!(game.apply(0, &action).is_err(), "{kind}");
        assert!(!game.map.tiles[&target].pillaged, "{kind}");

        game.units.get_mut(&raider).unwrap().moves_left = full;
        assert!(game.legal_actions(0).contains(&action), "{kind}");
        assert!(
            game.legal_doctrine_actions(0, raider).contains(&action),
            "{kind}"
        );
        game.apply(0, &action).unwrap();
        assert!(game.map.tiles[&target].pillaged, "{kind}");
        assert_eq!(game.units[&raider].moves_left, 0.0, "{kind}");
    }
}

#[cfg(any())]
fn land_garrison_can_still_be_attacked_instead_of_air_pillaged() {
    let (mut game, bomber, target) = fixture(true);
    let defender = game.spawn_test_unit("warrior", 1, target);
    let action = Action::AirStrike {
        unit: bomber,
        target,
    };
    assert!(game.legal_actions(0).contains(&action));
    game.apply(0, &action).unwrap();
    assert!(game.units.get(&defender).is_none_or(|unit| unit.hp < 100));
}

#[cfg(any())]
fn air_and_sea_domains_do_not_trigger_the_land_occupant_gate() {
    for kind in ["bomber", "fighter", "galley"] {
        let (mut game, _, target) = fixture(false);
        game.spawn_test_unit(kind, 1, target);
        assert!(game.air_pillageable_at(0, target), "{kind}");
    }
}
