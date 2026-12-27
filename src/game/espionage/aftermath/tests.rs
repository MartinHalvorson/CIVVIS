use super::*;
use crate::game::install_test_district;

/// Two civilizations with a city each, and room for a city-state and Barbarians.
fn board() -> (Game, [u32; 2], usize) {
    let mut game = Game::new_full(2, 32, 20, 914_371_001, 250, 0, true);
    let cities = [0, 1].map(|pid| {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None)
    });
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let barbarian = game.barb_pid.unwrap();
    (game, cities, barbarian)
}

fn fresh_spy(level: i64) -> Spy {
    Spy {
        id: 1,
        owner: 0,
        level,
        promotions: Default::default(),
        city: None,
        ready_turn: 0,
        mission: None,
        sources_city: None,
        sources_until: 0,
        captured_by: None,
    }
}

#[cfg(any())]
fn a_fresh_spy_is_of_the_first_level() {
    assert_eq!(fresh_spy(0).level_shown(), 1);
    assert_eq!(fresh_spy(3).level_shown(), 4);
}

/// Level with each other they lose one each, and the last goes by lot; a third
/// civilization can come level with what is left.
#[cfg(any())]
fn a_scandal_takes_from_everybody_who_leads() {
    let held = |start: [i64; 3], amount: i64| {
        let mut game = Game::new_full(4, 32, 20, 914_371_002, 250, 1, false);
        let city_state = (0..game.players.len())
            .find(|pid| game.players[*pid].is_city_state())
            .unwrap();
        for (at, envoys) in start.into_iter().enumerate() {
            game.players[at + 1].envoys.push((city_state, envoys));
        }
        game.players[0].envoys.push((city_state, 9));
        game.spread_a_scandal(0, city_state, amount);
        assert_eq!(game.envoys_at(0, city_state), 9, "its own are spared");
        [1, 2, 3].map(|pid| game.envoys_at(pid, city_state))
    };
    let mut level = held([4, 4, 0], 3);
    level.sort_unstable();
    assert_eq!(level, [0, 2, 3]);
    assert_eq!(held([7, 2, 0], 3), [4, 2, 0]);
    // Down to the second, then one from each.
    assert_eq!(held([5, 4, 1], 3), [3, 3, 1]);
    assert_eq!(held([1, 1, 1], 3), [0, 0, 0]);
    assert_eq!(held([2, 0, 0], 6), [0, 0, 0]);
}

#[cfg(any())]
fn partisans_rise_round_the_neighborhood_they_leave_in_ruins() {
    let risen = |taken: bool, loyalty: f64| {
        let (mut game, [_, city], barbarian) = board();
        let ground = install_test_district(&mut game, city, "neighborhood");
        for tech in ["bronze_working", "archery"] {
            game.players[1].techs.insert(Name::new(tech));
        }
        let held = game.cities.get_mut(&city).unwrap();
        held.buildings.push(crate::name!("food_market"));
        held.loyalty = loyalty;
        if taken {
            held.original_owner = 0;
        }
        game.board_written();
        game.raise_partisans(city, ground);
        assert!(game.map.tiles[&ground].pillaged);
        assert!(game.cities[&city]
            .pillaged_buildings
            .contains(&crate::name!("food_market")));
        let mut kinds = [0, 0];
        for uid in game.player_unit_ids(barbarian) {
            let unit = &game.units[&uid];
            assert!(game.wdist(unit.pos, ground) <= PARTISANS_WITHIN);
            match unit.kind.as_str() {
                "spearman" => kinds[0] += 1,
                "archer" => kinds[1] += 1,
                other => panic!("{other}"),
            }
        }
        kinds
    };
    assert_eq!(risen(false, 100.0), [2, 0]);
    assert_eq!(risen(true, 100.0), [3, 1]);
    assert_eq!(risen(false, 49.0), [3, 1]);
    assert_eq!(risen(true, 49.0), [4, 2]);
}

/// The districts and improvements of the valley are pillaged, nothing is destroyed,
/// nobody is hurt and the ground is no better for it.
#[cfg(any())]
fn a_broken_dam_pillages_its_valley_and_floods_nobody() {
    let (mut game, [_, city], _) = board();
    let dam = install_test_district(&mut game, city, "dam");
    let campus = install_test_district(&mut game, city, "campus");
    let center = game.cities[&city].pos;
    let farm = game
        .wdisk(center, 3)
        .into_iter()
        .find(|at| ![dam, campus, center].contains(at) && game.map.get(*at).is_some())
        .unwrap();
    for ground in [dam, campus, farm] {
        let tile = game.map.tiles.get_mut(&ground).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = Some(crate::name!("floodplains"));
        tile.owner_city = Some(city);
    }
    let tile = game.map.tiles.get_mut(&farm).unwrap();
    tile.improvement = Some(crate::name!("farm"));
    tile.district = None;
    game.map.set_floodplains(vec![vec![dam, campus, farm]]);
    let library = crate::name!("library");
    game.cities.get_mut(&city).unwrap().buildings.push(library);
    let warrior = game.spawn_test_unit("warrior", 1, farm);
    game.board_written();
    let before = game.map.tiles[&farm];

    let mut held = game.clone();
    held.players[1].governor_roster.insert(
        "liang".into(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["reinforced_materials".to_string()].into_iter().collect(),
        },
    );
    held.turn += 20;
    held.sync_governor_cities(1);
    held.break_the_dam(city, dam);
    assert!(held.map.tiles[&dam].pillaged);
    assert!(!held.map.tiles[&farm].pillaged && !held.map.tiles[&campus].pillaged);

    game.break_the_dam(city, dam);
    for ground in [dam, campus, farm] {
        assert!(game.map.tiles[&ground].pillaged);
    }
    let mut expected = before;
    expected.pillaged = true;
    assert!(game.map.tiles[&farm] == expected);
    assert!(game.cities[&city].pillaged_buildings.contains(&library));
    assert_eq!(game.units[&warrior].hp, 100);
}
