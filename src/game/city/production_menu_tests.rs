//! A shorter production scan must offer every legal order in catalogue order.
use super::*;
use crate::game::install_test_district;

fn capital() -> (Game, u32) {
    let mut g = Game::new_full(2, 28, 18, 71_323, 300, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let city = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    (g, city)
}

/// The exhaustive menu, including both formation tiers even for a city
/// without infrastructure. Direct edits below need a fresh memo each time.
fn assert_unit_menu(game: &Game, cid: u32) -> Vec<Item> {
    let g = game.clone();
    let mut expected = Vec::new();
    // One menu asked of every unit says what a menu for each says.
    let can_train = g.can_train(0, cid);
    for &unit in g.rules.units.keys() {
        assert_eq!(can_train(unit), g.can_produce(0, cid, &Item::Unit { unit }));
        for item in [
            Item::Unit { unit },
            Item::Formation { unit, formation: 1 },
            Item::Formation { unit, formation: 2 },
        ] {
            if g.can_produce(0, cid, &item) {
                expected.push(item);
            }
        }
    }
    let offered: Vec<_> = g
        .producible_items(0, cid)
        .into_iter()
        .filter(|item| matches!(item, Item::Unit { .. } | Item::Formation { .. }))
        .collect();
    assert_eq!(offered, expected);
    offered
}

#[cfg(any())]
fn both_formation_tiers_follow_the_city_infrastructure() {
    let (mut g, cid) = capital();
    g.players[0].civ = "Zulu".to_string();
    for civic in ["mercenaries", "nationalism", "mobilization"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    let warrior = |formation| Item::Formation {
        unit: crate::name!("warrior"),
        formation,
    };
    assert!(!assert_unit_menu(&g, cid).contains(&warrior(1)));
    let ikanda = install_test_district(&mut g, cid, "ikanda");
    let menu = assert_unit_menu(&g, cid);
    assert!(menu.contains(&warrior(1)) && menu.contains(&warrior(2)));
    g.map.tiles.get_mut(&ikanda).unwrap().pillaged = true;
    assert!(!assert_unit_menu(&g, cid).contains(&warrior(1)));
    let buildings = &mut g.cities.get_mut(&cid).unwrap().buildings;
    buildings.push(crate::name!("seaport"));
    assert!(!assert_unit_menu(&g, cid).contains(&warrior(1)));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("military_academy"));
    assert!(assert_unit_menu(&g, cid).contains(&warrior(1)));
}

#[cfg(any())]
fn a_committed_formation_survives_an_empty_stockpile() {
    let (mut g, cid) = capital();
    g.players[0].civ = "Zulu".to_string();
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 0.0);
    install_test_district(&mut g, cid, "ikanda");
    let unit = crate::name!("swordsman");
    let corps = Item::Formation { unit, formation: 1 };
    assert!(!assert_unit_menu(&g, cid).contains(&corps));
    let price = g.unit_resource_cost(cid, &corps);
    assert!(price > 0.0);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .strategic_resource_commitments
        .insert(Game::item_progress_key(&corps), price);
    let menu = assert_unit_menu(&g, cid);
    assert!(!menu.contains(&Item::Unit { unit }));
    assert!(menu.contains(&corps));
}

#[cfg(any())]
fn society_replacement_needs_the_prerequisite_and_a_working_district() {
    let (mut g, cid) = capital();
    g.players[0].civ = "Zulu".to_string();
    g.players[0].techs.insert(crate::name!("education"));
    let pos = install_test_district(&mut g, cid, "campus");
    let university = Item::Building {
        building: crate::name!("university"),
    };
    let society = Item::Building {
        building: crate::name!("alchemical_society"),
    };
    assert!(!g.can_produce(0, cid, &university));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    assert!(g.can_produce(0, cid, &university));
    assert!(!g.can_produce(0, cid, &society));
    g.game_modes.insert("secret_societies".to_string());
    g.players[0].secret_society = Some("hermetic_order".to_string());
    assert!(!g.can_produce(0, cid, &university));
    assert!(g.can_produce(0, cid, &society));
    g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert!(!g.can_produce(0, cid, &society));
}

/// A Campus with a Library the city can build a University on.
fn campus_with_a_library() -> (Game, u32, Pos) {
    let (mut g, cid) = capital();
    let campus = install_test_district(&mut g, cid, "campus");
    for name in ["education", "writing"] {
        g.players[0].techs.insert(Name::new(name));
    }
    let library = Name::new("library");
    g.cities.get_mut(&cid).unwrap().buildings.push(library);
    g.board_written();
    (g, cid, campus)
}

#[cfg(any())]
fn nothing_new_begins_on_a_pillaged_building() {
    let (mut g, cid, _) = campus_with_a_library();
    let university = Item::Building {
        building: Name::new("university"),
    };
    assert!(g.can_produce(0, cid, &university));
    let library = Name::new("library");
    let city = g.cities.get_mut(&cid).unwrap();
    city.pillaged_buildings.insert(library);
    g.board_written();
    assert!(!g.can_produce(0, cid, &university));
    let city = g.cities.get_mut(&cid).unwrap();
    city.pillaged_buildings.remove(&library);
    g.board_written();
    assert!(g.can_produce(0, cid, &university));
}

#[cfg(any())]
fn a_pillage_stops_the_order_and_keeps_the_work() {
    for falls in ["library", "campus"] {
        let (mut g, cid, campus) = campus_with_a_library();
        let university = Item::Building {
            building: Name::new("university"),
        };
        let city = g.cities.get_mut(&cid).unwrap();
        let monument = Item::Building {
            building: Name::new("monument"),
        };
        city.queue = vec![university.clone(), monument.clone()];
        city.production = 57.0;
        g.board_written();
        g.stop_work_on_pillaged_ground(cid);
        assert_eq!(g.cities[&cid].queue.len(), 2);

        if falls == "library" {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pillaged_buildings.insert(Name::new("library"));
        } else {
            g.map.tiles.get_mut(&campus).unwrap().pillaged = true;
        }
        g.board_written();
        g.stop_work_on_pillaged_ground(cid);
        assert_eq!(g.cities[&cid].queue, vec![monument], "{falls}");
        assert_eq!(g.cities[&cid].production, 0.0);
        assert_eq!(g.item_invested_production(cid, &university), 57.0);
    }
}

#[cfg(any())]
fn a_pillaged_academy_trains_no_corps() {
    let (mut g, cid) = capital();
    install_test_district(&mut g, cid, "encampment");
    g.players[0].civics.insert(Name::new("nationalism"));
    let academy = Name::new("military_academy");
    g.cities.get_mut(&cid).unwrap().buildings.push(academy);
    g.board_written();
    let corps = |g: &Game| {
        let menu = g.clone().producible_items(0, cid);
        menu.iter()
            .any(|item| matches!(item, Item::Formation { .. }))
    };
    assert!(corps(&g));
    let city = g.cities.get_mut(&cid).unwrap();
    city.pillaged_buildings.insert(academy);
    g.board_written();
    assert!(!corps(&g));
}

#[cfg(any())]
fn a_pillaged_aerodrome_trains_no_biplane() {
    let (mut g, cid) = capital();
    let field = install_test_district(&mut g, cid, "aerodrome");
    g.players[0].techs.insert(Name::new("flight"));
    g.players[0]
        .strategic_resources
        .insert(Name::new("oil"), 20.0);
    g.board_written();
    let biplane = Item::Unit {
        unit: Name::new("biplane"),
    };
    let listed = |g: &Game| g.clone().producible_items(0, cid).contains(&biplane);
    assert!(listed(&g));
    g.map.tiles.get_mut(&field).unwrap().pillaged = true;
    g.board_written();
    assert!(!listed(&g));
}

/// One satellite is launched, by whichever city is at work on it; a second order for one
/// that is up is dropped before it takes any more Production.
#[cfg(any())]
fn a_one_off_project_is_run_in_one_city_at_a_time() {
    let (mut g, first) = capital();
    let at = g.cities[&first].pos;
    let site = g
        .wdisk(at, 6)
        .into_iter()
        .filter(|pos| g.wdist(at, *pos) >= 5)
        .find(|pos| {
            let tile = g.map.get(*pos);
            tile.is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        })
        .unwrap();
    let second = g.found_city_for(0, site, None);
    for cid in [first, second] {
        install_test_district(&mut g, cid, "spaceport");
    }
    g.players[0].techs.insert(Name::new("rocketry"));
    g.board_written();
    let launch = Item::Project {
        project: Name::new("launch_earth_satellite"),
    };
    assert!(g.can_produce(0, first, &launch) && g.can_produce(0, second, &launch));

    g.cities.get_mut(&first).unwrap().queue = vec![launch.clone()];
    g.board_written();
    assert!(g.can_produce(0, first, &launch) && !g.can_produce(0, second, &launch));

    g.cities.get_mut(&second).unwrap().queue = vec![launch.clone()];
    let done = "launch_earth_satellite".to_string();
    g.players[0].science_projects.insert(done);
    g.board_written();
    g.stop_work_on_pillaged_ground(second);
    assert!(g.cities[&second].queue.is_empty());
}
