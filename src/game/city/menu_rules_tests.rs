//! What the game's own Production panel leaves out: ground no district and no
//! Wonder goes on, Traders without a route, units a civic retires, repairs that
//! wait for another, and what a ruined City Center stops (`docs/FIDELITY.md`,
//! "Where a district and a Wonder may stand").
use super::*;

/// One capital with a flat, bare plain tile of its own beside it.
pub(super) fn capital() -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, 91_986, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    game.cities.get_mut(&city).unwrap().pop = 9;
    let pos = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|pos| **pos != center)
        .unwrap();
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    *tile = Tile::new(pos);
    tile.terrain = crate::name!("desert");
    tile.owner_city = Some(city);
    for tech in ["writing", "mathematics", "pottery", "irrigation"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.current = 0;
    (game, city, pos)
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// The single question and the whole menu, asked of a copy so that nothing kept
/// from before an edit answers. The two are different code and have to agree.
pub(super) fn on_offer(game: &Game, city: u32, item: &Item) -> bool {
    let game = game.clone();
    let alone = game.can_produce(0, city, item);
    let listed = game.producible_items(0, city).contains(item);
    assert_eq!(alone, listed, "{item:?}");
    alone
}

fn for_sale(game: &Game, city: u32, name: &str) -> bool {
    let game = game.clone();
    let listed = game.legal_actions(0).iter().any(|action| {
        matches!(action, Action::Buy { city: at, unit, .. } if *at == city && *unit == name)
    });
    let priced = game
        .unit_purchase_cost_for_formation(0, city, name, 0, "gold")
        .is_some();
    assert_eq!(listed, priced, "{name}");
    listed
}

/// Whether the plot takes a Campus, and whether it takes Petra.
fn takes(game: &Game, city: u32, pos: Pos) -> (bool, bool) {
    let game = game.clone();
    let campus = game
        .district_sites(city, crate::name!("campus"))
        .contains(&pos);
    (campus, game.wonder_sites(city, "petra").contains(&pos))
}

#[cfg(any())]
fn ground_that_nobody_clears_takes_no_district_and_no_wonder() {
    let (mut game, city, pos) = capital();
    assert_eq!(takes(&game, city, pos), (true, true), "bare ground");
    for (feature, free) in [
        ("floodplains", true),
        ("volcanic_soil", true),
        ("oasis", false),
        ("geothermal_fissure", false),
        ("burning_forest", false),
        ("burnt_forest", false),
        ("burning_jungle", false),
        ("burnt_jungle", false),
    ] {
        game.map.tiles.get_mut(&pos).unwrap().feature = Some(Name::new(feature));
        assert_eq!(takes(&game, city, pos), (free, free), "{feature}");
    }
}

#[cfg(any())]
fn an_antiquity_site_holds_its_tile_once_it_is_seen() {
    let (mut game, city, pos) = capital();
    game.map.tiles.get_mut(&pos).unwrap().resource = Some(crate::name!("antiquity_site"));
    assert_eq!(takes(&game, city, pos), (true, true), "nobody knows of it");
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    assert_eq!(takes(&game, city, pos), (false, false));
}

#[cfg(any())]
fn the_maori_build_over_no_resource_at_all() {
    let (mut game, city, pos) = capital();
    game.map.tiles.get_mut(&pos).unwrap().resource = Some(crate::name!("wheat"));
    game.players[0].civ = "Rome".to_string();
    assert_eq!(takes(&game, city, pos), (true, true), "Wheat is cleared");
    game.players[0].civ = "Maori".to_string();
    assert_eq!(takes(&game, city, pos), (false, false), "nor harvested");
}

#[cfg(any())]
fn a_canal_joins_two_separate_waters() {
    let (mut game, city, pos) = capital();
    game.players[0].techs.insert(crate::name!("steam_power"));
    let around = game.map.around(pos);
    let center = game.cities[&city].pos;
    let home = around.iter().position(|&side| side == center).unwrap();
    let mut on = |waters: &[usize]| {
        for (side, at) in around.iter().enumerate().filter(|(side, _)| *side != home) {
            let tile = game.map.tiles.get_mut(at).unwrap();
            let owner_city = tile.owner_city;
            *tile = Tile::new(*at);
            tile.owner_city = owner_city;
            let turn = (side + around.len() - home) % around.len();
            tile.terrain = if waters.contains(&turn) {
                crate::name!("coast")
            } else {
                crate::name!("plains")
            };
        }
        let sites = game.clone().district_sites(city, crate::name!("canal"));
        sites.contains(&pos)
    };
    // The City Center is one way out, at 0; sides are counted from there.
    assert!(!on(&[]), "one way out");
    assert!(on(&[3]), "straight through");
    assert!(on(&[2]), "with a bend");
    assert!(!on(&[1]), "the water touches the city");
    assert!(on(&[2, 3]), "a wide mouth is one way out");
    assert!(!on(&[2, 4]), "a junction of three");
}

#[cfg(any())]
fn two_canals_never_touch() {
    let (mut game, city, pos) = capital();
    game.players[0].techs.insert(crate::name!("steam_power"));
    let around = game.map.around(pos);
    let center = game.cities[&city].pos;
    let home = around.iter().position(|&side| side == center).unwrap();
    for (side, at) in around.iter().enumerate().filter(|(side, _)| *side != home) {
        let tile = game.map.tiles.get_mut(at).unwrap();
        let owner_city = tile.owner_city;
        *tile = Tile::new(*at);
        tile.owner_city = owner_city;
        tile.terrain = if (side + around.len() - home) % around.len() == 3 {
            crate::name!("coast")
        } else {
            crate::name!("plains")
        };
    }
    let canal = crate::name!("canal");
    let fits = |game: &Game| game.clone().district_sites(city, canal).contains(&pos);
    assert!(fits(&game));
    let beside = around[(home + 1) % around.len()];
    game.map.tiles.get_mut(&beside).unwrap().district = Some(canal);
    assert!(!fits(&game), "finished");
    let tile = game.map.tiles.get_mut(&beside).unwrap();
    tile.district = Some(crate::name!("campus"));
    assert!(fits(&game), "any other district");
}

/// The coast straight across from the city, with nothing but Masonry known.
#[cfg(any())]
fn qin_is_offered_a_canal_before_steam_power() {
    let offered = |civ: &str| {
        let (mut game, city, pos) = capital();
        game.players[0].civ = civ.to_string();
        game.players[0].techs.remove(&crate::name!("steam_power"));
        game.players[0].techs.insert(crate::name!("masonry"));
        let center = game.cities[&city].pos;
        let around = game.map.around(pos);
        let home = around.iter().position(|&side| side == center).unwrap();
        for (side, at) in around.iter().enumerate().filter(|(side, _)| *side != home) {
            let tile = game.map.tiles.get_mut(at).unwrap();
            let owner_city = tile.owner_city;
            *tile = Tile::new(*at);
            tile.owner_city = owner_city;
            let across = (side + around.len() - home) % around.len() == 3;
            tile.terrain = Name::new(if across { "coast" } else { "plains" });
        }
        let district = crate::name!("canal");
        on_offer(&game, city, &Item::District { district, pos })
    };
    assert!(offered("China"));
    assert!(!offered("Rome"));
}

/// The wonder beside its city: the tile across from the city carries the
/// passage on to the coast behind it, and gets the Canal when the wonder stands.
#[cfg(any())]
fn the_panama_canal_cuts_a_canal_on_its_own_line() {
    let (mut game, city, pos) = capital();
    let center = game.cities[&city].pos;
    game.players[0].techs.insert(crate::name!("steam_power"));
    for at in game.wdisk(pos, 3) {
        if at != center {
            let tile = game.map.tiles.get_mut(&at).unwrap();
            *tile = Tile::new(at);
            tile.terrain = crate::name!("plains");
        }
    }
    let across = |game: &Game, middle: Pos, from: Pos| {
        let around = game.map.around(middle);
        let side = around.iter().position(|&at| at == from).unwrap();
        around[(side + around.len() / 2) % around.len()]
    };
    let far = across(&game, pos, center);
    let coast = across(&game, far, pos);
    game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city);
    game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    let wonder = Item::Wonder {
        wonder: crate::name!("panama_canal"),
        pos,
    };
    assert!(
        !on_offer(&game, city, &wonder),
        "nobody's land takes no Canal"
    );

    let tile = game.map.tiles.get_mut(&far).unwrap();
    tile.owner_city = Some(city);
    tile.feature = Some(crate::name!("forest"));
    tile.improvement = Some(crate::name!("lumber_mill"));
    game.players[0].techs.insert(crate::name!("mining"));
    assert!(on_offer(&game, city, &wonder));
    let canal = crate::name!("canal");
    assert!(!game.district_sites(city, canal).contains(&far));

    // Laid out with the wonder, given back with it, and no work of the city's.
    let item = wonder.clone();
    game.apply(0, &Action::Produce { city, item }).unwrap();
    let mut beaten = game.clone();
    for (at, begun) in [(pos, crate::name!("panama_canal")), (far, canal)] {
        assert_eq!(game.map.tiles[&at].wonder_foundation, Some(begun));
    }
    assert!(!game.district_sites(city, canal).contains(&far));
    beaten.free_ground_of_the_beaten(crate::name!("panama_canal"));
    assert_eq!(beaten.map.tiles[&far].wonder_foundation, None);

    assert!(game.complete_item(0, city, &wonder));
    assert_eq!(game.map.tiles[&far].wonder_foundation, None);
    let canals: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| tile.district == Some(canal))
        .map(|(at, _)| *at)
        .collect();
    assert_eq!(canals, [far], "one Canal, across from the city");
    assert!(game.cities[&city]
        .districts
        .iter()
        .any(|(name, at)| *name == canal && *at == far));
    assert_eq!(game.map.tiles[&far].improvement, None);
    assert_eq!(
        game.map.tiles[&far].feature,
        Some(crate::name!("forest")),
        "these Canals clear no Woods"
    );
}

/// What stands on the plot when a district is laid out or a wonder goes up. The
/// Bonus resource goes with the improvement on it; Iron stays for its owner.
#[cfg(any())]
fn a_bonus_resource_goes_under_a_district_and_a_wonder() {
    let left = |resource: &str, build: &dyn Fn(&mut Game, u32, Pos)| {
        let (mut game, city, pos) = capital();
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.resource = Some(Name::new(resource));
        tile.improvement = Some(crate::name!("farm"));
        build(&mut game, city, pos);
        let tile = &game.map.tiles[&pos];
        assert_eq!(tile.improvement, None, "{resource}");
        tile.resource
    };
    let campus = |game: &mut Game, city: u32, pos: Pos| {
        let item = Item::District {
            district: crate::name!("campus"),
            pos,
        };
        game.apply(0, &Action::Produce { city, item }).unwrap();
        assert!(game.map.tiles[&pos].district_foundation.is_some());
    };
    let petra = |game: &mut Game, city: u32, pos: Pos| {
        let wonder = crate::name!("petra");
        assert!(game.complete_item(0, city, &Item::Wonder { wonder, pos }));
    };
    for resource in ["wheat", "maize"] {
        assert_eq!(left(resource, &campus), None, "{resource}");
        assert_eq!(left(resource, &petra), None, "{resource}");
    }
    let etemenanki = |game: &mut Game, city: u32, pos: Pos| {
        let marsh = Some(crate::name!("marsh"));
        game.map.tiles.get_mut(&pos).unwrap().feature = marsh;
        let wonder = crate::name!("etemenanki");
        assert!(game.complete_item(0, city, &Item::Wonder { wonder, pos }));
        assert_eq!(
            game.map.tiles[&pos].feature, marsh,
            "it stands in the Marsh"
        );
    };
    assert_eq!(left("rice", &etemenanki), None);
    // Nobody here knows of the Iron, so it cannot keep the plot free.
    let iron = Some(crate::name!("iron"));
    assert_eq!(left("iron", &campus), iron);
    assert_eq!(left("iron", &petra), iron);
}

#[cfg(any())]
fn civil_engineering_retires_the_ram_and_the_tower() {
    let (mut game, city, _) = capital();
    game.players[0].gold = 5_000.0;
    for (name, tech) in [("battering_ram", "masonry"), ("siege_tower", "machinery")] {
        game.players[0].techs.insert(Name::new(tech));
        assert!(on_offer(&game, city, &unit(name)), "{name}");
        assert!(for_sale(&game, city, name), "{name}");
        let mut later = game.clone();
        later.players[0]
            .civics
            .insert(crate::name!("civil_engineering"));
        assert!(!on_offer(&later, city, &unit(name)), "{name}");
        assert!(!for_sale(&later, city, name), "{name}");
    }
}

#[cfg(any())]
fn no_city_state_builds_a_giant_death_robot() {
    let (mut game, city, _) = capital();
    let player = &mut game.players[0];
    player.techs.insert(crate::name!("robotics"));
    let uranium = crate::name!("uranium");
    player.strategic_resources.insert(uranium, 50.0);
    let robot = unit("giant_death_robot");
    assert!(on_offer(&game, city, &robot));
    game.players[0].is_minor = true;
    assert!(!on_offer(&game, city, &robot));
}

#[cfg(any())]
fn a_trader_needs_a_free_trade_route() {
    let (mut game, city, pos) = capital();
    let trader = unit("trader");
    assert!(!on_offer(&game, city, &trader));
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.players[0].gold = 5_000.0;
    let center = game.cities[&city].pos;
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&at| game.rules.is_passable(&game.map.tiles[&at]))
        .filter(|&at| !game.rules.is_water(&game.map.tiles[&at]))
        .max_by_key(|&at| (game.map.distance(center, at), at))
        .unwrap();
    let second = game.found_city_for(0, far, None);
    assert_eq!(game.trade_capacity(0), 1);
    assert!(on_offer(&game, city, &trader));
    assert!(for_sale(&game, city, "trader"));

    // One in training elsewhere takes the route from the next, trained or bought:
    // 46,610 logged offers of 397 games, 15 of them otherwise. The city's own never
    // stands in its way.
    let mut training = game.clone();
    training
        .cities
        .get_mut(&second)
        .unwrap()
        .queue
        .push(trader.clone());
    assert!(!on_offer(&training, city, &trader));
    assert!(on_offer(&training, second, &trader));
    assert!(!for_sale(&training, city, "trader"));
    assert!(for_sale(&training, second, "trader"));

    // One that is waiting, and one that is on its way.
    let mut waiting = game.clone();
    waiting.spawn_unit("trader", 0, pos);
    let mut running = game.clone();
    running.routes.push(TradeRoute {
        origin: city,
        dest: second,
        owner: 0,
        ends: game.turn + 30,
    });
    for full in [waiting, running] {
        assert!(!on_offer(&full, city, &trader));
        assert!(!for_sale(&full, city, "trader"));
        let mut more = full.clone();
        std::sync::Arc::make_mut(&mut more.observed_trade_capacity).insert(0, 2);
        assert!(on_offer(&more, city, &trader));
        assert!(for_sale(&more, city, "trader"));
    }
}

#[cfg(any())]
fn the_kept_menu_learns_of_a_trader_started_elsewhere() {
    let (mut game, city, _) = capital();
    let trader = unit("trader");
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    let center = game.cities[&city].pos;
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&at| game.rules.is_passable(&game.map.tiles[&at]))
        .filter(|&at| !game.rules.is_water(&game.map.tiles[&at]))
        .max_by_key(|&at| (game.map.distance(center, at), at))
        .unwrap();
    let second = game.found_city_for(0, far, None);
    assert!(game.producible_items(0, city).contains(&trader));
    let start = |game: &mut Game, item: &Item| {
        let item = item.clone();
        game.apply(0, &Action::Produce { city: second, item })
            .unwrap();
    };
    start(&mut game, &trader);
    assert!(!game.producible_items(0, city).contains(&trader));
    start(&mut game, &unit("warrior"));
    assert!(game.producible_items(0, city).contains(&trader));
}

#[cfg(any())]
fn a_repair_waits_for_what_it_stands_on() {
    let (mut game, city, pos) = capital();
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].civics.insert(crate::name!("theology"));
    let holy_site = crate::name!("holy_site");
    game.map.tiles.get_mut(&pos).unwrap().district = Some(holy_site);
    let held = game.cities.get_mut(&city).unwrap();
    held.districts.insert(holy_site, pos);
    held.buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    held.pillaged_buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    let repair = |what: &str| Item::Repair {
        repair: Name::new(what),
        pos,
    };
    let offered = |game: &Game| {
        let open = |what: &str| on_offer(game, city, &repair(what));
        [open("district"), open("shrine"), open("temple")]
    };
    assert_eq!(offered(&game), [false, true, false], "the Shrine first");
    game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert_eq!(offered(&game), [true, false, false], "the district first");
    game.map.tiles.get_mut(&pos).unwrap().pillaged = false;
    let held = game.cities.get_mut(&city).unwrap();
    held.pillaged_buildings
        .retain(|&building| building != "shrine");
    assert_eq!(offered(&game), [false, false, true], "then the Temple");
}

#[cfg(any())]
fn the_great_bomb_projects_are_worked_on_in_the_city_center() {
    let (mut game, city, _) = capital();
    let project = |name: &str| Item::Project {
        project: Name::new(name),
    };
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    game.players[0]
        .techs
        .insert(crate::name!("nuclear_fission"));
    assert!(on_offer(&game, city, &project("manhattan_project")));
    assert!(!on_offer(&game, city, &project("operation_ivy")));
    assert!(on_offer(&game, city, &granary));
    let mut later = game.clone();
    later.players[0]
        .techs
        .insert(crate::name!("nuclear_fusion"));
    later.players[0]
        .science_projects
        .insert("manhattan_project".to_string());
    assert!(on_offer(&later, city, &project("operation_ivy")));

    // The devices too: 23 logged games list them in every city, and more than half of
    // those had no working Industrial Zone.
    let (device, bigger) = ("build_nuclear_device", "build_thermonuclear_device");
    later.players[0]
        .science_projects
        .insert("operation_ivy".to_string());
    let uranium = crate::name!("uranium");
    (later.players[0].strategic_resources).insert(uranium, 100.0);
    later.query_memo.producible.borrow_mut().clear();
    assert!(on_offer(&later, city, &project(device)));
    assert!(on_offer(&later, city, &project(bigger)));
    later.cities.get_mut(&city).unwrap().center_pillaged = true;
    later.query_memo.producible.borrow_mut().clear();
    assert!(!on_offer(&later, city, &project(device)));

    game.cities.get_mut(&city).unwrap().center_pillaged = true;
    assert!(!on_offer(&game, city, &project("manhattan_project")));
    assert!(!on_offer(&game, city, &granary), "nor a building there");
}

/// 621 logged menus of 21 cities founded on flooded ground: no building of the City
/// Center to build or to buy, and with Computers no Flood Barrier in 124 of them.
#[cfg(any())]
fn a_district_on_flooded_ground_takes_no_building() {
    let (mut game, city, _) = capital();
    let player = &mut game.players[0];
    player.gold = 5_000.0;
    for tech in ["pottery", "masonry", "computers"] {
        player.techs.insert(crate::name::Name::new(tech));
    }
    let center = game.cities[&city].pos;
    game.map.tiles.get_mut(&center).unwrap().coastal_lowland = 1;
    let building = |name: &str| Item::Building {
        building: crate::name::Name::new(name),
    };
    let of_the_center = ["granary", "walls", "flood_barrier"];
    for name in of_the_center {
        assert!(on_offer(&game, city, &building(name)), "{name}");
    }
    game.map.tiles.get_mut(&center).unwrap().flooded = true;
    game.query_memo.producible.borrow_mut().clear();
    for name in of_the_center {
        assert!(!on_offer(&game, city, &building(name)), "{name}");
    }
    let bought = |action: &Action| matches!(action, Action::BuyBuilding { building, .. } if of_the_center.contains(&building.as_str()));
    assert!(!game.legal_actions(0).iter().any(bought));
    assert!(on_offer(&game, city, &unit("builder")));

    // Nor does any other district there: 0 of 342 readings in 35 games, against 123,858
    // of 124,690 on dry ground.
    let (mut game, city, _) = capital();
    let campus = crate::game::install_test_district(&mut game, city, "campus");
    game.players[0].techs.insert(crate::name!("writing"));
    game.board_written();
    assert!(on_offer(&game, city, &building("library")));
    game.map.tiles.get_mut(&campus).unwrap().flooded = true;
    game.board_written();
    assert!(!on_offer(&game, city, &building("library")));
}

/// With the last of the lowland sunk, 281 logged menus kept a Flood Barrier that had been
/// begun and 2,442 had none.
#[cfg(any())]
fn a_flood_barrier_that_is_begun_outlives_the_lowland() {
    let (mut game, city, pos) = capital();
    let barrier = Item::Building {
        building: crate::name!("flood_barrier"),
    };
    (game.players[0].techs).insert(crate::name!("computers"));
    game.map.tiles.get_mut(&pos).unwrap().coastal_lowland = 1;
    assert!(on_offer(&game, city, &barrier));
    game.map.tiles.get_mut(&pos).unwrap().submerged = true;
    game.query_memo.producible.borrow_mut().clear();
    assert!(!on_offer(&game, city, &barrier));
    let home = game.cities.get_mut(&city).unwrap();
    home.queue = vec![barrier.clone()];
    home.production = 12.0;
    assert!(on_offer(&game, city, &barrier));
    assert!(game.pause_city_production(city));
    assert!(
        on_offer(&game, city, &barrier),
        "nor is it lost when set aside"
    );
}

/// A district begun on ground that is flooded was on none of 1,132 logged menus, and on
/// 173,627 of 175,128 where the ground was dry. No city had two unfinished Neighborhoods,
/// Dams or Canals in 10,369 readings. A city at work on one when the flood came went on
/// with it in 87 of 91 cases, and 57 were finished there.
#[cfg(any())]
fn a_district_on_flooded_ground_is_finished_but_not_taken_up_again() {
    for name in ["campus", "neighborhood"] {
        let kind = crate::name::Name::new(name);
        let (mut game, city, _) = capital();
        let techs: Vec<_> = game.rules.techs.keys().copied().collect();
        let civics: Vec<_> = game.rules.civics.keys().copied().collect();
        game.players[0].techs.extend(techs);
        game.players[0].civics.extend(civics);
        game.query_memo.producible.borrow_mut().clear();
        let offered = |game: &Game| -> Vec<Pos> {
            let items = game.producible_items(0, city).into_iter();
            items
                .filter_map(|item| match item {
                    Item::District { district, pos } if district == kind => Some(pos),
                    _ => None,
                })
                .collect()
        };
        let sites = offered(&game);
        assert!(sites.len() > 1, "{name}");
        let item = |pos| Item::District {
            district: kind,
            pos,
        };
        game.do_produce(0, city, &item(sites[0])).unwrap();
        game.query_memo.producible.borrow_mut().clear();
        assert_eq!(
            offered(&game),
            [sites[0]],
            "{name}: the begun one goes first"
        );
        assert!(!game.can_produce(0, city, &item(sites[1])), "{name}");

        game.cities.get_mut(&city).unwrap().production = 7.0;
        game.map.tiles.get_mut(&sites[0]).unwrap().flooded = true;
        game.query_memo.producible.borrow_mut().clear();
        assert!(offered(&game).is_empty(), "{name}");
        game.stop_work_on_pillaged_ground(city);
        assert_eq!(game.cities[&city].queue, [item(sites[0])], "{name}");
        let mut finished = game.clone();
        assert!(finished.complete_item(0, city, &item(sites[0])));
        let ground = &finished.map.tiles[&sites[0]];
        assert!(ground.flooded && ground.district.is_some(), "{name}");
        // Set aside, it waits for a Flood Barrier.
        assert!(game.pause_city_production(city));
        game.query_memo.producible.borrow_mut().clear();
        assert!(offered(&game).is_empty(), "{name}");
        // That drains the ground, and the work paid is still there.
        game.map.tiles.get_mut(&sites[0]).unwrap().flooded = false;
        game.query_memo.producible.borrow_mut().clear();
        assert_eq!(offered(&game), [sites[0]], "{name}");
        assert_eq!(game.item_invested_production(city, &item(sites[0])), 7.0);
    }
}

/// With the first of the city's Neighborhoods on flooded ground 182 of 183 logged menus
/// had no Food Market and no Shopping Mall, a sound second one or not. With only a later
/// one on such ground 217 of 217 had them.
#[cfg(any())]
fn the_first_neighborhood_decides_for_the_others() {
    let (mut game, city, _) = capital();
    let neighborhood = crate::name!("neighborhood");
    let first = crate::game::install_test_district(&mut game, city, "neighborhood");
    let second = *(game.cities[&city].owned_tiles.iter())
        .find(|at| **at != game.cities[&city].pos && game.map.tiles[at].district.is_none())
        .unwrap();
    game.map.tiles.get_mut(&second).unwrap().district = Some(neighborhood);
    let home = game.cities.get_mut(&city).unwrap();
    home.districts.insert(neighborhood, second);
    let techs: Vec<_> = game.rules.techs.keys().copied().collect();
    game.players[0].techs.extend(techs);
    let market = Item::Building {
        building: crate::name!("food_market"),
    };
    for (flooded, listed) in [(None, true), (Some(first), false), (Some(second), true)] {
        for at in [first, second] {
            game.map.tiles.get_mut(&at).unwrap().flooded = flooded == Some(at);
        }
        game.query_memo.producible.borrow_mut().clear();
        assert_eq!(on_offer(&game, city, &market), listed, "{flooded:?}");
    }
}

/// The row of Recommission Reactor names no district, so it is work of the City Center:
/// listed on 293 of 293 logged menus with the Industrial Zone pillaged, and on none of 133
/// with the City Center in ruins.
#[cfg(any())]
fn a_pillaged_zone_does_not_keep_the_reactor_from_its_repair() {
    let (mut game, city, _) = capital();
    let zone = crate::game::install_test_district(&mut game, city, "industrial_zone");
    let plant = crate::name!("nuclear_power_plant");
    let works = [crate::name!("workshop"), crate::name!("factory"), plant];
    game.cities.get_mut(&city).unwrap().buildings.extend(works);
    game.players[0]
        .techs
        .insert(crate::name!("nuclear_fission"));
    game.query_memo.producible.borrow_mut().clear();
    let recommission = Item::Project {
        project: crate::name!("recommission_reactor"),
    };
    assert!(on_offer(&game, city, &recommission));
    game.map.tiles.get_mut(&zone).unwrap().pillaged = true;
    game.pillage_buildings(city, works);
    game.query_memo.producible.borrow_mut().clear();
    assert!(on_offer(&game, city, &recommission));
    game.cities.get_mut(&city).unwrap().center_pillaged = true;
    game.query_memo.producible.borrow_mut().clear();
    assert!(!on_offer(&game, city, &recommission));
}
