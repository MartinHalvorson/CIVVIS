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
    let military = || {
        g.matching_trainable_units(0, cid, |spec| spec.class == "military")
            .into_iter()
            .map(|(unit, _)| Item::Unit { unit })
            .collect::<Vec<_>>()
    };
    let alone: Vec<_> = expected
        .iter()
        .filter(
            |item| matches!(item, Item::Unit { unit } if g.rules.units[unit].class == "military"),
        )
        .cloned()
        .collect();
    assert_eq!(military(), alone);
    let offered: Vec<_> = g
        .producible_items(0, cid)
        .into_iter()
        .filter(|item| matches!(item, Item::Unit { .. } | Item::Formation { .. }))
        .collect();
    assert_eq!(offered, expected);
    assert_eq!(military(), alone);
    offered
}

#[test]
fn a_refusal_removes_a_unit_from_the_next_comparison() {
    let (mut g, cid) = capital();
    let warrior = crate::name!("warrior");
    let item = Item::Unit { unit: warrior };
    let includes_warrior = |game: &Game| {
        game.matching_trainable_units(0, cid, |unit| unit.class == "military")
            .iter()
            .any(|&(name, _)| name == warrior)
    };
    assert!(g.producible_items(0, cid).contains(&item));
    assert!(includes_warrior(&g));
    let blocked = BTreeSet::from([Game::production_block_key(&item)]);
    g.replace_blocked_production(BTreeMap::from([(cid, blocked)]));
    assert!(!includes_warrior(&g));
    assert!(!g.producible_items(0, cid).contains(&item));
    assert!(!includes_warrior(&g));
}

#[test]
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

#[test]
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
    // Only the paid formation is in the host's menu, not the unit alone.
    let offered = BTreeMap::from([(Game::production_block_key(&corps), HostMenuEntry::default())]);
    Arc::make_mut(&mut g.host_buildable).insert(cid, offered);
    assert!(assert_unit_menu(&g, cid).contains(&corps));
    // What is paid does not keep a unit that has gone out of date.
    g.players[0].techs.insert(crate::name!("replaceable_parts"));
    assert!(!assert_unit_menu(&g, cid).contains(&corps));
}

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

/// The Aerodrome holds two, and the City Center's own slot does not count.
#[test]
fn a_full_aerodrome_trains_and_sells_no_aircraft() {
    let (mut g, cid) = capital();
    let field = install_test_district(&mut g, cid, "aerodrome");
    g.players[0].techs.insert(Name::new("flight"));
    g.players[0].gold = 10_000.0;
    g.players[0]
        .strategic_resources
        .insert(Name::new("oil"), 20.0);
    g.current = 0;
    let biplane = Name::new("biplane");
    let listed = |g: &Game| {
        let mut g = g.clone();
        g.board_written();
        let made = g
            .producible_items(0, cid)
            .contains(&Item::Unit { unit: biplane });
        let sold = g.legal_actions(0).iter().any(
            |action| matches!(action, Action::Buy { city, unit, .. } if *city == cid && *unit == biplane),
        );
        assert_eq!(made, sold);
        made
    };
    g.spawn_test_unit("biplane", 0, field);
    assert!(listed(&g), "one slot is left");
    let second = g.spawn_test_unit("biplane", 0, field);
    assert!(!listed(&g));
    let center = g.cities[&cid].pos;
    assert!(g.can_air_base_at(0, center, None), "the Center has room");
    g.relocate(second, center);
    assert!(listed(&g), "and takes one of them");
    g.spawn_test_unit("biplane", 0, field);
    assert!(!listed(&g));
    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings.push(Name::new("hangar"));
    assert!(listed(&g), "a Hangar has two more");
}

/// One satellite is launched, by whichever city is at work on it; a second order for one
/// that is up is dropped before it takes any more Production.
#[test]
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

/// An order's place on the host's menu: its kind, then its name.
#[test]
fn an_order_is_filed_under_its_kind_and_name() {
    let (name, pos) = (crate::name!("library"), (3, 4));
    for (item, key) in [
        (Item::Unit { unit: name }, "unit:library"),
        (Item::Building { building: name }, "building:library"),
        (
            Item::District {
                district: name,
                pos,
            },
            "district:library",
        ),
        (Item::Wonder { wonder: name, pos }, "wonder:library"),
        (Item::Repair { repair: name, pos }, "repair:library"),
        (Item::Project { project: name }, "project:library"),
        (Item::Product { product: name }, "product:library"),
        (
            Item::Formation {
                unit: name,
                formation: 2,
            },
            "formation:library:2",
        ),
    ] {
        assert_eq!(Game::production_block_key(&item), key);
    }
}

/// On a live board the host's menu and its refusals close what the tree leaves open, to
/// the list and to the question about one item alike, and open nothing the tree closes.
/// A district leaves the list with its last site (`Game::district_sites`), not here.
fn city_with_every_kind_of_order() -> (Game, u32) {
    let (mut g, cid) = capital();
    let center = g.cities[&cid].pos;
    for pos in g.wdisk(center, 1) {
        if let Some(tile) = g.map.tiles.get_mut(&pos).filter(|_| pos != center) {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.hills = false;
        }
    }
    let sanitation = crate::name!("sanitation");
    let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
    for tech in techs.into_iter().filter(|&tech| tech != sanitation) {
        g.players[0].techs.insert(tech);
    }
    for civic in civics {
        g.players[0].civics.insert(civic);
    }
    for district in ["campus", "encampment"] {
        install_test_district(&mut g, cid, district);
    }
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 12;
    for name in ["library", "barracks", "armory", "military_academy"] {
        city.buildings.push(Name::new(name));
    }
    city.pillaged_buildings.insert(crate::name!("library"));
    g.board_written();
    (g, cid)
}

#[test]
fn a_short_host_menu_keeps_the_catalogue_order_and_unlisted_queue() {
    let (g, cid) = city_with_every_kind_of_order();
    let open = g.fresh_producible_items(0, cid);
    let mut queued = Vec::new();
    for kind in ["unit:", "building:", "wonder:", "project:"] {
        let item = open
            .iter()
            .find(|item| Game::production_block_key(item).starts_with(kind));
        queued.push(item.unwrap().clone());
    }
    // Leave out the queued items, include an unknown name before the
    // first building and mix refusals with valid and absent offers.
    for n in 0..=queued.len() {
        for shift in 0..8 {
            let mut city = g.clone();
            city.cities.get_mut(&cid).unwrap().queue = queued[..n].to_vec();
            let mut menu = BTreeMap::new();
            let mut blocked = BTreeSet::new();
            if shift != 0 {
                menu.insert("building:!unknown".to_owned(), HostMenuEntry::default());
                for (i, item) in open.iter().enumerate() {
                    let key = Game::production_block_key(item);
                    if queued.iter().any(|q| Game::production_block_key(q) == key) {
                        continue;
                    }
                    if (i + shift) % 3 != 0 {
                        menu.insert(key.clone(), HostMenuEntry::default());
                    }
                    if (i + shift) % 5 == 0 {
                        blocked.insert(key);
                    }
                }
            }
            Arc::make_mut(&mut city.host_buildable).insert(cid, menu);
            Arc::make_mut(&mut city.blocked_production).insert(cid, blocked);
            let expected = {
                // A policy trace always visits the complete catalogue.
                let _trace = city.trace_policy_reads(0);
                city.fresh_producible_items(0, cid)
            };
            let actual = city.fresh_producible_items(0, cid);
            assert_eq!(actual, expected, "queued {n}, shift {shift}");
            for item in &queued[..n] {
                assert!(actual.contains(item), "missing queued {item:?}");
            }
        }
    }
}

#[test]
fn what_the_host_closes_is_closed_to_the_list_and_to_the_question() {
    let (g, cid) = city_with_every_kind_of_order();
    let sanitation = crate::name!("sanitation");

    let open = g.clone().producible_items(0, cid);
    let keys: BTreeSet<String> = open.iter().map(Game::production_block_key).collect();
    for kind in [
        "unit:",
        "formation:",
        "building:",
        "district:",
        "wonder:",
        "repair:",
        "project:",
    ] {
        assert!(keys.iter().any(|key| key.starts_with(kind)), "{kind}");
    }
    let sewer = Item::Building {
        building: crate::name!("sewer"),
    };
    assert!(!keys.contains("building:sewer"));

    // Each key in turn is offered, offered but lately refused, and left out.
    for shift in 0..3 {
        let place = |item: &Item| {
            let key = Game::production_block_key(item);
            (keys.iter().position(|other| *other == key).unwrap() + shift) % 3
        };
        // The host files a repair under what is broken, so its own key only refuses it.
        let mut offered = BTreeMap::from(
            ["building:sewer", "building:library"]
                .map(|key| (key.to_string(), HostMenuEntry::default())),
        );
        let mut refused = BTreeSet::new();
        for item in &open {
            let key = Game::production_block_key(item);
            match place(item) {
                0 => drop(offered.insert(key, HostMenuEntry::default())),
                1 => {
                    offered.insert(key.clone(), HostMenuEntry::default());
                    refused.insert(key);
                }
                _ => {}
            }
        }
        let stands = |item: &Item| match place(item) {
            0 => true,
            1 => false,
            _ => matches!(item, Item::Repair { .. }),
        };
        // A pair or a three is trained where the unit alone is.
        let is_open = |item: &Item| match *item {
            Item::Formation { unit, .. } => stands(item) && stands(&Item::Unit { unit }),
            _ => stands(item),
        };
        let mut live = g.clone();
        Arc::make_mut(&mut live.host_buildable).insert(cid, offered);
        Arc::make_mut(&mut live.blocked_production).insert(cid, refused);
        assert_unit_menu(&live, cid);
        live.board_written();
        let mut expected = open.clone();
        expected.retain(|item| is_open(item) || matches!(item, Item::District { .. }));
        assert_eq!(live.producible_items(0, cid), expected, "{shift}");
        for item in &open {
            let asked = live.can_produce(0, cid, item);
            assert_eq!(asked, is_open(item), "{shift}: {item:?}");
        }
        assert!(!live.can_produce(0, cid, &sewer));
        live.players[0].techs.insert(sanitation);
        live.board_written();
        assert!(live.can_produce(0, cid, &sewer));
    }
}

/// `2c1588` in the installed library: the worst wall of any of the city's
/// districts stops the next tier, not the City Center's alone.
#[test]
fn a_broken_encampment_wall_holds_up_the_next_walls() {
    let (mut g, cid) = capital();
    g.players[0].techs.insert(crate::name!("castles"));
    install_test_district(&mut g, cid, "encampment");
    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings.push(crate::name!("walls"));
    (city.wall_hp, city.encampment_wall_hp) = (100, 100);
    let next = Item::Building {
        building: crate::name!("medieval_walls"),
    };
    let offered = |g: &Game| {
        g.query_memo.producible.borrow_mut().clear();
        (
            g.can_produce(0, cid, &next),
            g.producible_items(0, cid).contains(&next),
        )
    };
    assert_eq!(offered(&g), (true, true));
    g.cities.get_mut(&cid).unwrap().encampment_wall_hp = 99;
    assert_eq!(offered(&g), (false, false));
    let city = g.cities.get_mut(&cid).unwrap();
    (city.wall_hp, city.encampment_wall_hp) = (99, 100);
    assert_eq!(offered(&g), (false, false));
}

#[test]
fn district_offers_narrow_the_sites_before_ranking_them() {
    let (mut game, cid) = capital();
    let campus = crate::name!("campus");
    game.players[0].techs.insert(crate::name!("writing"));
    let centre = game.cities[&cid].pos;
    for pos in game.nbrs(centre) {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let sites = game.district_sites(cid, campus);
    assert!(sites.len() >= 4);
    let offered = |game: &Game| {
        let items = game.fresh_producible_items(0, cid);
        // The trace still enumerates each district's sites separately.
        let _trace = game.trace_policy_reads(0);
        assert_eq!(items, game.fresh_producible_items(0, cid));
        items
            .into_iter()
            .filter_map(|item| match item {
                Item::District { district, pos } if district == campus => Some(pos),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let best = offered(&game);
    assert_eq!(best.len(), 2);
    let rest: Vec<_> = sites
        .into_iter()
        .filter(|pos| !best.contains(pos))
        .collect();
    for n in 0..=rest.len() {
        let plots = rest[..n].iter().copied().chain([centre]).collect();
        game.replace_host_menus(
            BTreeMap::new(),
            BTreeMap::new(),
            [(cid, [(campus, plots)].into())].into(),
        );
        let choices = offered(&game);
        assert_eq!(game.district_sites(cid, campus), rest[..n]);
        assert_eq!(choices.len(), n.min(2));
        assert!(choices.iter().all(|pos| rest[..n].contains(pos)));
    }
    // A begun Campus outside the host's list cannot be replaced with a fresh one.
    game.map
        .tiles
        .get_mut(&best[0])
        .unwrap()
        .district_foundation = Some(crate::world::DistrictFoundation {
        district: campus,
        cost: 25.0,
    });
    assert!(offered(&game).is_empty());
    assert!(game.district_sites(cid, campus).is_empty());
    Arc::make_mut(&mut game.host_district_plots)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&campus)
        .unwrap()
        .insert(best[0]);
    assert_eq!(offered(&game), vec![best[0]]);
    assert_eq!(game.district_sites(cid, campus), vec![best[0]]);
}
