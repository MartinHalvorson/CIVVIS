//! A city repairs its own center: the City Center a nuclear strike ruins, and
//! the center buildings a conquest breaks (`docs/FIDELITY.md`, "A ruined City
//! Center").
use super::*;

/// Two capitals founded where their settlers stand.
fn two_capitals(seed: u64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 28, 18, seed, 300, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.turn = 60;
    let (ours, theirs) = (game.player_city_ids(0)[0], game.player_city_ids(1)[0]);
    (game, ours, theirs)
}

fn give(game: &mut Game, cid: u32, building: &str) {
    let city = game.cities.get_mut(&cid).unwrap();
    if !city.buildings.contains(&Name::new(building)) {
        city.buildings.push(Name::new(building));
    }
}

fn repair(what: &str, pos: Pos) -> Item {
    Item::Repair {
        repair: Name::new(what),
        pos,
    }
}

/// The queries below edit the board directly, past the actions that clear the
/// kept production menu.
fn repairs(game: &Game, pid: usize, cid: u32) -> Vec<Item> {
    game.clone().producible_repairs(pid, cid)
}

#[cfg(any())]
fn a_conquered_city_can_repair_its_center_buildings() {
    let (mut game, _, taken) = two_capitals(81_001);
    game.players[0].techs.insert(crate::name!("pottery"));
    give(&mut game, taken, "monument");
    give(&mut game, taken, "granary");
    let center = game.cities[&taken].pos;
    assert!(repairs(&game, 1, taken).is_empty(), "nothing is broken yet");

    game.capture_city(taken, 0);
    let offered = repairs(&game, 0, taken);
    let wanted = [repair("granary", center), repair("monument", center)];
    assert!(
        wanted.iter().all(|item| offered.contains(item)),
        "conquest breaks both: {offered:?}"
    );
    assert_eq!(offered.len(), 2, "and nothing else: {offered:?}");

    // A quarter of the building, in whole numbers and rounded up.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let whole = game.item_cost_for_city(0, taken, &monument);
    let asked = game.item_cost_for_city(0, taken, &wanted[1]);
    assert_eq!(asked, (whole / 4.0).ceil());
    game.game_speed = GameSpeed::Online;
    assert_eq!(game.item_cost_for_city(0, taken, &monument), 30.0);
    assert_eq!(game.item_cost_for_city(0, taken, &wanted[1]), 8.0);

    assert!(game.complete_item(0, taken, &wanted[1]));
    assert_eq!(repairs(&game, 0, taken), [repair("granary", center)]);
}

#[cfg(any())]
fn a_ruined_center_is_repaired_before_its_buildings() {
    let (mut game, ours, _) = two_capitals(81_002);
    give(&mut game, ours, "monument");
    let center = game.cities[&ours].pos;
    {
        let city = game.cities.get_mut(&ours).unwrap();
        city.center_pillaged = true;
        city.pillaged_buildings.insert(crate::name!("monument"));
    }
    let ruin = repair("district", center);
    assert_eq!(repairs(&game, 0, ours), [ruin.clone()]);
    assert_eq!(
        game.item_cost_for_city(0, ours, &ruin),
        game.game_speed.scale(54.0).floor(),
        "nothing was ever paid towards a City Center"
    );

    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!(saved.cities[&ours].center_pillaged, "a save keeps the ruin");

    assert!(game.complete_item(0, ours, &ruin));
    assert!(!game.cities[&ours].center_pillaged);
    assert_eq!(repairs(&game, 0, ours), [repair("monument", center)]);
}

#[cfg(any())]
fn a_ruined_city_heals_only_once_its_center_stands() {
    let (mut game, ours, _) = two_capitals(81_003);
    let city = game.cities.get_mut(&ours).unwrap();
    city.hp = 40;
    city.center_pillaged = true;
    game.process_city(0, ours);
    assert_eq!(game.cities[&ours].hp, 40, "a ruin does not heal");

    game.cities.get_mut(&ours).unwrap().center_pillaged = false;
    game.process_city(0, ours);
    assert_eq!(game.cities[&ours].hp, 60);
}

#[cfg(any())]
fn the_hosts_menu_decides_when_a_ruin_can_be_repaired() {
    let (mut game, ours, _) = two_capitals(81_004);
    let center = game.cities[&ours].pos;
    game.cities.get_mut(&ours).unwrap().center_pillaged = true;
    let ruin = repair("district", center);
    let entry = |cost: f64| crate::game::HostMenuEntry {
        cost: Some(cost),
        turns: Some(3.0),
    };
    let warrior = Game::production_block_key(&Item::Unit {
        unit: crate::name!("warrior"),
    });
    let rebuilt = Game::production_block_key(&Item::District {
        district: crate::name!("city_center"),
        pos: center,
    });

    // Fallout still lies on the city, so the host leaves the repair out.
    let mut menu = BTreeMap::from([(warrior, entry(20.0))]);
    game.replace_host_menus(
        BTreeMap::from([(ours, menu.clone())]),
        Default::default(),
        Default::default(),
    );
    assert!(!game.can_produce(0, ours, &ruin));

    menu.insert(rebuilt, entry(27.0));
    game.replace_host_menus(
        BTreeMap::from([(ours, menu)]),
        Default::default(),
        Default::default(),
    );
    assert!(game.can_produce(0, ours, &ruin));
    assert_eq!(game.producible_repairs(0, ours), [ruin]);
}

#[cfg(any())]
fn a_ruined_palace_does_not_go_with_the_city() {
    let (mut game, ours, theirs) = two_capitals(81_005);
    let palace = crate::name!("palace");
    game.cities.get_mut(&theirs).unwrap().ruined.insert(palace);
    game.transfer_city(theirs, 0, true);
    assert_eq!(game.cities[&theirs].owner, 0);
    assert!(game.cities[&theirs].ruined.is_empty());
    assert!(game.city_has_palace(&game.cities[&ours]));
}

/// The menu has a pillaged district at the price it was placed at, whatever a new one
/// costs by now.
#[cfg(any())]
fn a_district_is_repaired_at_a_quarter_of_the_price_it_was_placed_at() {
    let (mut game, ours, _) = two_capitals(81_011);
    game.game_speed = GameSpeed::Online;
    let campus = crate::name!("campus");
    let center = game.cities[&ours].pos;
    let pos = game.map.neighbors(center)[0];
    let foundation = crate::world::DistrictFoundation {
        district: campus,
        cost: 41.0,
    };
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.owner_city = Some(ours);
    tile.district_foundation = Some(foundation);
    let placed = Item::District {
        district: campus,
        pos,
    };
    assert!(game.complete_item(0, ours, &placed));
    assert_eq!(game.cities[&ours].district_prices, [(campus, 41.0)]);

    game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    let mend = repair("district", pos);
    // Forty-one, of which thirty are done.
    assert_eq!(game.item_cost_for_city(0, ours, &mend), 11.0);
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    game.players[0].techs.extend(techs);
    assert_eq!(game.item_cost_for_city(0, ours, &mend), 11.0);

    // A save from before the prices were kept has the bare price: 27 on Online.
    game.cities.get_mut(&ours).unwrap().district_prices.clear();
    assert_eq!(game.item_cost_for_city(0, ours, &mend), 7.0);
}

/// 836 logged offers of two games, and thousands more: a city with a Neighborhood asks
/// for its next one what the first was placed at, until the sea has taken them all.
#[cfg(any())]
fn the_next_neighborhood_costs_what_the_first_did() {
    let (mut game, ours, _) = two_capitals(81_012);
    game.game_speed = GameSpeed::Online;
    let neighborhood = crate::name!("neighborhood");
    let around = game.map.neighbors(game.cities[&ours].pos);
    let [first, second] = [around[0], around[1]];
    let at = |pos: Pos| Item::District {
        district: neighborhood,
        pos,
    };
    let early = game.item_cost_for_city(0, ours, &at(first));
    for pos in [first, second] {
        game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(ours);
    }
    let foundation = crate::world::DistrictFoundation {
        district: neighborhood,
        cost: early,
    };
    game.map.tiles.get_mut(&first).unwrap().district_foundation = Some(foundation);
    assert!(game.complete_item(0, ours, &at(first)));

    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    game.players[0].techs.extend(techs);
    assert_eq!(game.item_cost_for_city(0, ours, &at(second)), early);
    // The second one, and its repair, are at that price too.
    let city = game.cities.get_mut(&ours).unwrap();
    city.districts.insert(neighborhood, second);
    let tile = game.map.tiles.get_mut(&second).unwrap();
    tile.district = Some(neighborhood);
    tile.pillaged = true;
    let mend = game.item_cost_for_city(0, ours, &repair("district", second));
    assert_eq!(mend, early - (early * 0.75).floor());

    // With both gone the city pays today's price again.
    let city = game.cities.get_mut(&ours).unwrap();
    city.districts.remove(neighborhood);
    let today = game.item_cost_for_city(0, ours, &at(second));
    assert!(today > early, "{today} {early}");
}

/// A city taken with its Neighborhood keeps the former owner's price for the next one.
#[cfg(any())]
fn a_taken_mbanza_leaves_its_price_to_the_neighborhood() {
    let (mut game, _, theirs) = two_capitals(81_013);
    game.game_speed = GameSpeed::Online;
    game.players[1].civ = "Kongo".into();
    let [mbanza, neighborhood] = [crate::name!("mbanza"), crate::name!("neighborhood")];
    let around = game.map.neighbors(game.cities[&theirs].pos);
    let city = game.cities.get_mut(&theirs).unwrap();
    city.districts.insert(mbanza, around[0]);
    city.district_prices = vec![(mbanza, 77.0)];
    game.map.tiles.get_mut(&around[0]).unwrap().district = Some(mbanza);
    game.transfer_city(theirs, 0, true);
    let city = &game.cities[&theirs];
    assert_eq!(city.districts.positions(neighborhood), [around[0]]);
    assert_eq!(city.district_prices, [(neighborhood, 77.0)]);
    let next = Item::District {
        district: neighborhood,
        pos: around[1],
    };
    assert_eq!(game.item_cost_for_city(0, theirs, &next), 77.0);
}
