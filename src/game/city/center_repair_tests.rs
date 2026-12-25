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

    // A quarter of the building, as the host quotes it.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let share = game.item_cost_for_city(0, taken, &wanted[1])
        / game.item_cost_for_city(0, taken, &monument);
    assert!((share - 0.25).abs() < 1e-9, "{share}");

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
