use super::*;

fn city_state_start(difficulty: &str, seed: u64) -> Game {
    let mut options = GameOptions::new(1, 32, 20, seed, 120, 1);
    options.barbarians = false;
    options.difficulty = difficulty.to_string();
    Game::new_with(options)
}

fn settled_two_player_game(seed: u64) -> Game {
    let mut game = Game::new_full(2, 24, 16, seed, 120, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    game
}

#[cfg(any())]
fn city_state_starting_defenses_follow_difficulty() {
    for (difficulty, warriors, walls) in [
        ("prince", 2_usize, false),
        ("emperor", 3_usize, false),
        ("immortal", 4_usize, true),
        ("deity", 5_usize, true),
    ] {
        let game = city_state_start(difficulty, 551_000 + warriors as u64);
        let minor = game
            .players
            .iter()
            .find(|player| player.is_city_state())
            .unwrap()
            .id;
        let city = game.player_city_ids(minor)[0];
        let army = game
            .units
            .values()
            .filter(|unit| unit.owner == minor)
            .collect::<Vec<_>>();

        assert_eq!(army.len(), warriors, "{difficulty} city-state army");
        assert!(army.iter().all(|unit| unit.kind == "warrior"));
        assert_eq!(
            game.cities[&city]
                .buildings
                .contains(&crate::name!("walls")),
            walls,
            "{difficulty} starting Walls"
        );
        assert_eq!(game.cities[&city].wall_hp, if walls { 100 } else { 0 });
    }
}

#[cfg(any())]
fn city_states_cannot_settle_seek_wonders_run_projects_or_declare_war() {
    let mut game = settled_two_player_game(551_010);
    let city = game.player_city_ids(0)[0];
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.players[0].is_minor = true;

    assert!(!game.can_produce(
        0,
        city,
        &Item::Unit {
            unit: crate::name!("settler")
        }
    ));
    assert!(!game.can_found_city(settler));
    assert_eq!(
        game.do_found_city(0, settler).unwrap_err(),
        "city-states do not found cities"
    );
    assert!(!game.can_produce(
        0,
        city,
        &Item::Wonder {
            wonder: crate::name!("pyramids"),
            pos: game.cities[&city].pos,
        }
    ));
    assert!(!game.can_produce(
        0,
        city,
        &Item::Project {
            project: crate::name!("campus_research_grants")
        }
    ));
    assert!(!game
        .legal_actions(0)
        .iter()
        .any(|action| matches!(action, Action::DeclareWar { .. } | Action::FoundCity { .. })));
    assert_eq!(
        game.apply(0, &Action::DeclareWar { player: 1 })
            .unwrap_err(),
        "city-states do not declare war independently"
    );

    game.turn = 4;
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    game.cities.get_mut(&city).unwrap().wall_hp = 50;
    assert!(game.can_produce(
        0,
        city,
        &Item::Project {
            project: crate::name!("repair_outer_defenses")
        }
    ));
}

#[cfg(any())]
fn city_states_must_raze_captures_unless_the_city_is_unrazable() {
    let mut raze = settled_two_player_game(551_020);
    raze.players[0].is_minor = true;
    let captured = raze.player_city_ids(1)[0];
    {
        let city = raze.cities.get_mut(&captured).unwrap();
        city.owner = 0;
        city.captured_from = Some(1);
        city.is_capital = false;
    }
    assert_eq!(
        raze.legal_city_disposition_actions(0),
        vec![Action::RazeCity { city: captured }]
    );
    assert_eq!(
        raze.do_keep_city(0, captured).unwrap_err(),
        "city-states must raze captured cities when possible"
    );
    raze.apply(0, &Action::RazeCity { city: captured }).unwrap();
    assert!(!raze.cities.contains_key(&captured));

    let mut keep = settled_two_player_game(551_021);
    keep.players[0].is_minor = true;
    let capital = keep.player_city_ids(1)[0];
    {
        let city = keep.cities.get_mut(&capital).unwrap();
        city.owner = 0;
        city.captured_from = Some(1);
    }
    assert_eq!(
        keep.legal_city_disposition_actions(0),
        vec![Action::KeepCity { city: capital }]
    );
    keep.apply(0, &Action::KeepCity { city: capital }).unwrap();
    assert_eq!(keep.cities[&capital].captured_from, None);
}

/// Half of the living majors, one technology and one civic a turn, the
/// cheapest first (`Game::city_state_learns`).
#[cfg(any())]
fn city_states_learn_what_half_the_majors_know() {
    let mut options = GameOptions::new(4, 40, 26, 551_040, 120, 1);
    options.barbarians = false;
    let mut game = Game::new_with(options);
    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    let (mining, pottery) = (crate::name!("mining"), crate::name!("pottery"));
    let laws = crate::name!("code_of_laws");
    game.players[minor].techs.clear();
    game.players[minor].civics.clear();

    // One major of four is a quarter, however far ahead it is.
    let every_tech: Vec<Name> = game.rules.techs.iter().map(|(name, _)| *name).collect();
    game.players[0].techs.extend(every_tech);
    game.players[0].civics.insert(laws);
    game.city_state_learns(minor, false, false);
    assert!(game.players[minor].techs.is_empty());
    assert!(game.players[minor].civics.is_empty());

    // The second makes it half: one of the two technologies a turn.
    game.players[1].techs.extend([mining, pottery]);
    game.players[1].civics.insert(laws);
    game.players[minor].research = Some("mining".into());
    game.city_state_learns(minor, false, false);
    assert_eq!(game.players[minor].techs.len(), 1);
    assert!(game.players[minor].civics.contains(&laws));

    // Nothing on a turn its own research finished one.
    game.city_state_learns(minor, true, false);
    assert_eq!(game.players[minor].techs.len(), 1);
    game.city_state_learns(minor, false, false);
    assert!(game.players[minor].techs.contains(&mining));
    assert!(game.players[minor].techs.contains(&pottery));
    assert_eq!(game.players[minor].research, None);

    // A fallen major is not counted: one of the two left is half.
    game.players[2].alive = false;
    game.players[3].alive = false;
    game.players[1].techs.clear();
    game.city_state_learns(minor, false, false);
    assert_eq!(game.players[minor].techs.len(), 3);
}

/// `IgnoresUnitStrategicResourceRequirements`: a city-state raises and upgrades
/// to Swordsmen without Iron, and its Warriors leave the menu with them.
#[cfg(any())]
fn city_states_need_no_strategic_resource_for_their_units() {
    let mut game = settled_two_player_game(551_050);
    let city = game.player_city_ids(0)[0];
    let (warrior, swordsman) = (crate::name!("warrior"), crate::name!("swordsman"));
    game.players[0]
        .techs
        .extend([crate::name!("mining"), crate::name!("bronze_working")]);
    game.players[0].techs.insert(crate::name!("iron_working"));
    game.players[0].strategic_resources.clear();
    let trains = |game: &Game, unit| game.can_produce(0, city, &Item::Unit { unit });

    assert!(!trains(&game, swordsman), "a major pays Iron");
    assert!(trains(&game, warrior));
    assert!(game.unit_upgrade_price(0, "warrior").unwrap().2 > 0.0);

    game.players[0].is_minor = true;
    assert!(trains(&game, swordsman));
    assert!(!trains(&game, warrior), "its successor can be trained");
    let (into, _, iron) = game.unit_upgrade_price(0, "warrior").unwrap();
    assert_eq!((into, iron), (swordsman, 0.0));
}

/// `CanRaze` (`af0d1c`): a city-state's only city may be razed, and a city that `pid` or
/// an ally founded or held before the war may not.
#[cfg(any())]
fn whose_city_it_was_decides_whether_it_can_be_razed() {
    let mut game = Game::new_full(4, 32, 20, 551_022, 120, 0, false);
    for pid in 0..4 {
        let settler = game.player_unit_ids(pid)[0];
        let spot = game.units[&settler].pos;
        game.found_city_for(pid, spot, None);
    }
    let city = game.player_city_ids(1)[0];
    // Seat 1's original Capital, and the same as a city-state's.
    assert!(!game.city_could_be_razed_by(0, &game.cities[&city]));
    game.players[1].is_minor = true;
    assert!(game.city_could_be_razed_by(0, &game.cities[&city]));
    game.players[1].is_minor = false;
    // Another city of seat 1's, taken by seat 2, and then by its old owner, who still
    // could not raze it had somebody else founded it.
    let open = |game: &Game, spot: Pos| {
        let free = |other: &City| game.wdist(other.pos, spot) > 3;
        !game.rules.is_water(&game.map.tiles[&spot]) && game.cities.values().all(free)
    };
    let mut spots = game.map.tiles.keys().copied().collect::<Vec<_>>();
    spots.sort_unstable();
    let spot = spots.into_iter().find(|spot| open(&game, *spot)).unwrap();
    let city = game.found_city_for(1, spot, None);
    game.capture_city(city, 2);
    assert!(game.city_can_be_razed_by(2, &game.cities[&city]));
    game.do_keep_city(2, city).unwrap();
    assert!(!game.city_could_be_razed_by(1, &game.cities[&city]));
    game.cities.get_mut(&city).unwrap().original_owner = 3;
    assert!(!game.city_could_be_razed_by(1, &game.cities[&city]));
    game.capture_city(city, 1);
    assert_eq!(game.cities[&city].held_before, Some(1));
    assert!(!game.city_can_be_razed_by(1, &game.cities[&city]));
    assert!(game.do_raze_city(1, city).is_err());
}
