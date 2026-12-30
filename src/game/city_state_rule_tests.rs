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

#[test]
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

#[test]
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

#[test]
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

/// Four majors and a city-state, who have learned nothing yet.
fn four_majors_and_a_city_state() -> (Game, usize) {
    let mut options = GameOptions::new(4, 40, 26, 551_040, 120, 1);
    options.barbarians = false;
    let mut game = Game::new_with(options);
    let minor = (game.players.iter())
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    for player in game.players.iter_mut() {
        player.techs.clear();
        player.civics.clear();
        player.research = None;
        player.civic = None;
    }
    (game, minor)
}

/// `pid` learns `node`, by study or in any other way.
fn learns(game: &mut Game, pid: usize, technology: bool, node: &str) {
    let player = &mut game.players[pid];
    let known = if technology {
        &mut player.techs
    } else {
        &mut player.civics
    };
    known.insert(Name::new(node));
    game.apply_tree_completion(pid, technology, node, true);
}

/// The second of four majors to learn something leaves a city-state one point short of it
/// at once, whatever it needs first, and however many there are in one turn.
#[test]
fn what_half_the_majors_know_is_one_point_from_done_for_a_city_state() {
    let (mut game, minor) = four_majors_and_a_city_state();
    let (mining, wheel) = (crate::name!("mining"), crate::name!("wheel"));
    let laws = crate::name!("code_of_laws");
    game.players[minor].research = Some("mining".into());

    // One major of four is a quarter, and a city-state's own discovery does not count.
    learns(&mut game, 0, true, "mining");
    learns(&mut game, 0, true, "wheel");
    learns(&mut game, 0, false, "code_of_laws");
    assert_eq!(game.players[minor].research_progress, 0.0);
    assert!(game.players[minor].banked_eurekas.is_empty());

    learns(&mut game, 1, true, "mining");
    learns(&mut game, 1, true, "wheel");
    learns(&mut game, 1, false, "code_of_laws");
    let short_of = |game: &Game, node: &str| game.tech_cost(node) - 1.0;
    let state = &game.players[minor];
    assert!(state.techs.is_empty() && state.civics.is_empty());
    assert_eq!(state.research_progress, short_of(&game, "mining"));
    assert_eq!(state.banked_eurekas[&wheel], short_of(&game, "wheel"));
    let inspired = state.banked_inspirations[&laws];
    assert_eq!(inspired, game.civic_cost("code_of_laws") - 1.0);

    // What it cannot study yet waits, and what it can comes before anything else.
    assert_eq!(game.nearest_study(minor, true), None);
    assert_eq!(game.nearest_study(minor, false), Some(laws));
    game.players[minor].research = Some("pottery".into());
    game.players[minor].research_progress = 0.0;
    game.players[minor].techs.insert(mining);
    assert_eq!(game.nearest_study(minor, true), Some(wheel));
}

/// The help comes with a discovery. A major that falls leaves the rest a larger share, and
/// nobody learns anything by it.
#[test]
fn the_fall_of_a_major_teaches_a_city_state_nothing() {
    let (mut game, minor) = four_majors_and_a_city_state();
    learns(&mut game, 0, true, "mining");
    game.players[2].alive = false;
    game.players[3].alive = false;
    game.check_city_state_quests(0);
    assert!(game.players[minor].banked_eurekas.is_empty());
    learns(&mut game, 1, true, "pottery");
    let state = &game.players[minor];
    assert!(
        state.banked_eurekas.contains_key(&crate::name!("pottery")),
        "one of two"
    );
    assert!(!state.banked_eurekas.contains_key(&crate::name!("mining")));
}

/// The Envoy that costs the Suzerain the city-state costs the army too.
#[test]
fn an_army_on_loan_goes_home_with_the_envoy_that_ends_the_levy() {
    let (mut game, minor) = four_majors_and_a_city_state();
    let home = game.cities[&game.player_city_ids(minor)[0]].pos;
    game.players[0].gold = 10_000.0;
    game.players[0].envoys.push((minor, 3));
    let spot = (game.wring(home, 2).into_iter())
        .find(|&pos| {
            let tile = game.map.get(pos).unwrap();
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.unit_ids_at(pos).is_empty()
        })
        .unwrap();
    let warrior = game.spawn_unit("warrior", minor, spot);
    game.do_levy_military(0, minor).unwrap();
    assert_eq!(game.units[&warrior].owner, 0);

    // As many Envoys as the Suzerain has leave the city-state without one.
    game.players[1].envoys.push((minor, 2));
    game.players[1].envoys_free = 1;
    game.record_contact(1, minor);
    game.current = 1;
    let envoy = Action::SendEnvoy { player: minor };
    game.apply(1, &envoy).unwrap();
    assert_eq!(game.suzerain_of(minor), None);
    assert_eq!(game.units[&warrior].owner, minor);
    assert_eq!(game.players[minor].levy_contract, None);
}

/// The treasury has to hold more than the price.
#[test]
fn a_levy_costs_less_than_the_whole_treasury() {
    let (mut game, minor) = four_majors_and_a_city_state();
    game.players[0].envoys.push((minor, 3));
    let price = game.levy_cost(0, minor).unwrap();
    assert!(price > 0.0);
    game.players[0].gold = price;
    assert!(game.do_levy_military(0, minor).is_err());
    game.players[0].gold = price + 1.0;
    game.do_levy_military(0, minor).unwrap();
}

/// A city-state that is gone asks for nothing, and asks for nothing old if it is freed.
#[test]
fn the_quest_of_a_fallen_city_state_ends_with_it() {
    let (mut game, minor) = four_majors_and_a_city_state();
    let quest = crate::game::quests::CityStateQuest {
        kind: "send_trade_route".into(),
        ..Default::default()
    };
    game.players[0].quests.insert(minor, quest);
    let city = game.player_city_ids(minor)[0];
    game.capture_city(city, 1);
    game.check_last_city(minor);
    assert!(!game.players[minor].alive);
    assert!(game.players[0].quests.is_empty());
}

/// `IgnoresUnitStrategicResourceRequirements`: a city-state raises and upgrades
/// to Swordsmen without Iron, and its Warriors leave the menu with them.
#[test]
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
#[test]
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
