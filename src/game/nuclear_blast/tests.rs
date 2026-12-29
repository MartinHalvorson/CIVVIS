//! Who a detonation kills and what contaminated ground stops
//! (`docs/FIDELITY.md`, "Who a nuclear strike kills, and what fallout stops").

use super::*;

/// A city of eight on open grassland, with a Campus beside its center.
fn town(seed: u64) -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, seed, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let center = game.cities[&city].pos;
    for pos in game.wdisk(center, 3) {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        if tile.owner_city.replace(city) != Some(city) {
            game.cities.get_mut(&city).unwrap().owned_tiles.push(pos);
        }
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    let campus = game.wdisk(center, 1).into_iter().find(|p| *p != center);
    let campus = campus.unwrap();
    game.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    let held = game.cities.get_mut(&city).unwrap();
    held.districts.insert(crate::name!("campus"), campus);
    // Rome is founded with one.
    held.buildings.retain(|building| *building != "monument");
    held.pop = 8;
    game.turn = 100;
    (game, city, campus)
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

#[cfg(any())]
fn a_blast_kills_the_citizens_at_work_in_it_and_no_others() {
    let (start, city, _) = town(774_601);
    let worked = start.city_citizen_plan(city).worked_tiles;
    assert!(worked.len() >= 6, "{worked:?}");

    // Two of their tiles, away from the City Center.
    let mut game = start.clone();
    game.detonate(&worked[..2], 110, None);
    assert_eq!(game.cities[&city].pop, 6);
    assert!(!game.cities[&city].center_pillaged);

    // The City Center alone: it is ruined, and nobody works it.
    let mut game = start.clone();
    game.detonate(&[start.cities[&city].pos], 110, None);
    assert_eq!(game.cities[&city].pop, 8);
    assert!(game.cities[&city].center_pillaged);

    // Everything they work: the game takes no loss that would leave nobody.
    let mut game = start.clone();
    let everywhere = start.wdisk(start.cities[&city].pos, 3);
    game.detonate(&everywhere, 110, None);
    assert_eq!(game.cities[&city].pop, 8);
}

#[cfg(any())]
fn a_contaminated_center_trains_builders_alone() {
    let (mut game, city, _) = town(774_602);
    let center = game.cities[&city].pos;
    game.players[0].techs.insert(crate::name!("writing"));
    let menu = |game: &Game| game.clone().producible_items(0, city);
    for item in [unit("warrior"), unit("builder"), building("monument")] {
        assert!(menu(&game).contains(&item), "{item:?}");
    }
    let warrior = Action::Produce {
        city,
        item: unit("warrior"),
    };
    game.apply(0, &warrior).unwrap();
    let held = game.cities.get_mut(&city).unwrap();
    held.production = 12.0;
    held.leftover_production = 0.0;

    game.detonate(&[center], 110, None);
    assert!(game.cities[&city].queue.is_empty(), "the Warrior waits");
    let kept = &game.cities[&city].production_progress;
    assert_eq!(kept.get("unit:warrior"), Some(&12.0));
    let items = menu(&game);
    let units = |items: &[Item]| -> Vec<Item> {
        let trained = |item: &&Item| matches!(item, Item::Unit { .. } | Item::Formation { .. });
        items.iter().filter(trained).cloned().collect()
    };
    assert_eq!(units(&items), [unit("builder")]);
    assert!(!items.contains(&building("monument")));
    assert!(items.contains(&building("library")), "the Campus is clean");
    assert!(game.apply(0, &warrior).is_err());
    game.players[0].gold = 5_000.0;
    let bought = |game: &Game| -> Vec<Name> {
        let mut units: Vec<Name> = game
            .legal_actions(0)
            .into_iter()
            .filter_map(|action| match action {
                Action::Buy { unit, .. } => Some(unit),
                _ => None,
            })
            .collect();
        units.dedup();
        units
    };
    assert_eq!(bought(&game), ["builder"]);

    game.turn = 110;
    assert_eq!(units(&menu(&game)), [], "the ruin has to be repaired first");
    game.cities.get_mut(&city).unwrap().center_pillaged = false;
    assert!(units(&menu(&game)).contains(&unit("warrior")), "it is over");
}

#[cfg(any())]
fn a_contaminated_district_takes_no_buildings_and_no_new_ones_beside_it() {
    let (mut game, city, campus) = town(774_603);
    for tech in ["writing", "bronze_working", "astrology"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let hot = game.wdisk(campus, 1);
    let center = game.cities[&city].pos;
    let hot: Vec<Pos> = hot.into_iter().filter(|pos| *pos != center).collect();
    let sites = |game: &Game| game.district_sites(city, crate::name!("holy_site"));
    assert!(sites(&game).iter().any(|pos| hot.contains(pos)));
    game.detonate(&hot, 110, None);
    assert!(!sites(&game).is_empty());
    assert!(!sites(&game).iter().any(|pos| hot.contains(pos)));
    let items = game.clone().producible_items(0, city);
    assert!(!items.contains(&building("library")), "{items:?}");
    assert!(items.contains(&building("monument")), "{items:?}");
    assert!(items.contains(&unit("warrior")), "{items:?}");
}

fn stand(game: &mut Game, city: u32, wonder: &str, pos: Pos) {
    let wonder = Name::new(wonder);
    game.map.tiles.get_mut(&pos).unwrap().wonder = Some(wonder);
    let held = game.cities.get_mut(&city).unwrap();
    held.wonders.insert(wonder, pos);
}

fn repair(name: &str, pos: Pos) -> Item {
    Item::Repair {
        repair: Name::new(name),
        pos,
    }
}

/// One circle parts what is ruined from what is whole: exact for the districts
/// and Wonders of 280 of 285 logged strikes.
#[cfg(any())]
fn a_blast_ruins_the_wonders_and_the_palace_inside_it() {
    let (mut game, city, campus) = town(774_611);
    let center = game.cities[&city].pos;
    let ring = |radius: i32| -> Vec<Pos> {
        let ground = game.wdisk(center, radius).into_iter();
        ground
            .filter(|pos| game.wdist(*pos, center) == radius && *pos != campus)
            .collect()
    };
    let (near, far) = (ring(1)[0], ring(3)[0]);
    stand(&mut game, city, "great_bath", near);
    stand(&mut game, city, "petra", far);

    let mut beside = game.clone();
    beside.detonate(&[near], 110, None);
    assert_eq!(
        Vec::from_iter(&beside.cities[&city].ruined),
        [&crate::name!("great_bath")],
        "the center was not hit"
    );
    let blast = game.wdisk(center, 1);
    game.detonate(&blast, 110, None);
    let ruined: Vec<&str> = game.cities[&city]
        .ruined
        .iter()
        .map(|name| name.as_str())
        .collect();
    assert!(ruined.contains(&"palace") && ruined.contains(&"great_bath"));
    assert_eq!(ruined.len(), 2, "{ruined:?}");

    // Pella repaired its City Center in a live game and its Palace stayed as it
    // was, on no menu.
    assert!(game.complete_item(0, city, &repair("district", center)));
    assert_eq!(game.cities[&city].ruined.len(), 2);
    game.turn = 120;
    let palace = repair("palace", center);
    assert!(!game.can_produce(0, city, &palace));
    assert!(!game.producible_items(0, city).contains(&palace));
}

/// A strike left Ghana with seven cards in six slots for the rest of the turn.
#[cfg(any())]
fn a_ruined_wonder_takes_the_card_in_its_slot_along() {
    let (mut game, city, campus) = town(774_613);
    let near = game.nbrs(game.cities[&city].pos);
    let near = near.into_iter().find(|pos| *pos != campus).unwrap();
    stand(&mut game, city, "alhambra", near);
    let deck = ["discipline", "survey", "urban_planning"].map(Name::new);
    game.players[0].government = Some("chiefdom".to_string());
    game.players[0].policies = deck.into_iter().collect();
    let room = |game: &Game| (game.gov_slots(0).military, game.players[0].policies.len());
    assert_eq!(room(&game), (2, 3));

    game.detonate(&[near], 110, None);
    assert_eq!(room(&game), (1, 2));
    let economic = crate::name!("urban_planning");
    assert!(game.players[0].policies.contains(&economic));
}

#[cfg(any())]
fn a_ruined_wonder_is_paid_for_again_and_waits_for_the_district_beside_it() {
    let (mut game, city, campus) = town(774_612);
    game.players[0].techs.insert(crate::name!("pottery"));
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0]
        .civics
        .insert(crate::name!("recorded_history"));
    let center = game.cities[&city].pos;
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings.push(crate::name!("library"));
    let free: Vec<Pos> = game
        .nbrs(campus)
        .into_iter()
        .filter(|pos| *pos != center && game.wdist(*pos, center) == 2)
        .collect();
    stand(&mut game, city, "great_library", free[0]);
    stand(&mut game, city, "great_bath", free[1]);
    let library = repair("great_library", free[0]);
    let bath = repair("great_bath", free[1]);
    assert!(!game.can_produce(0, city, &bath), "it stands");

    game.detonate(&[campus, free[0], free[1]], 110, None);
    let open = |game: &Game| game.producible_wonder_repairs(0, city);
    // The Baths ask for no neighbour, and contamination does not stop them.
    assert_eq!(open(&game), [bath.clone()]);
    assert!(game.producible_items(0, city).contains(&bath));
    assert!(!game.producible_repairs(0, city).contains(&bath));
    let price = game.rules.wonders["great_bath"].cost;
    assert_eq!(
        game.item_cost_for_city(0, city, &bath),
        game.game_speed.scale(price).floor()
    );

    // The Library of Alexandria wants its Campus, and then the city's Library.
    game.turn = 120;
    assert!(game.complete_item(0, city, &repair("district", campus)));
    assert!(!open(&game).contains(&library));
    assert!(game.complete_item(0, city, &repair("library", campus)));
    assert!(open(&game).contains(&library));

    assert!(game.complete_item(0, city, &library));
    assert!(game.complete_item(0, city, &bath));
    assert!(game.cities[&city].ruined.is_empty());
    assert_eq!(game.cities[&city].wonders.len(), 2);
    assert!(open(&game).is_empty());
}

#[cfg(any())]
fn the_eiffel_tower_waits_for_the_city_center() {
    let (mut game, city, campus) = town(774_613);
    game.players[0].techs.insert(crate::name!("steel"));
    let center = game.cities[&city].pos;
    let site = game.nbrs(center).into_iter().find(|pos| *pos != campus);
    let site = site.unwrap();
    stand(&mut game, city, "eiffel_tower", site);
    game.detonate(&[center, site], 110, None);
    let tower = repair("eiffel_tower", site);
    assert!(!game.can_produce(0, city, &tower));
    assert!(game.complete_item(0, city, &repair("district", center)));
    assert!(game.can_produce(0, city, &tower));
}

#[cfg(any())]
fn a_blast_pillages_every_road_in_it_and_only_an_engineer_lays_a_new_one() {
    let (mut game, city, _) = town(774_606);
    let center = game.cities[&city].pos;
    let beside = game.nbrs(center)[0];
    let blast = game.wdisk(center, 1);
    let outside = game.wdisk(center, 2);
    let outside = *outside.iter().find(|pos| !blast.contains(pos)).unwrap();
    for (level, pos) in [(4, center), (5, beside), (4, outside)] {
        game.map.tiles.get_mut(&pos).unwrap().road = level;
    }
    let walker = game.spawn_unit("warrior", 0, beside);
    assert_eq!(game.unit_step_cost(walker, beside, center), 0.5);

    game.detonate(&blast, 110, None);
    let roads = |game: &Game, pos: Pos| {
        let tile = &game.map.tiles[&pos];
        (tile.road, tile.pillaged_road)
    };
    assert_eq!(roads(&game, center), (0, 4));
    assert_eq!(roads(&game, beside), (0, 5));
    assert_eq!(roads(&game, outside), (4, 0));
    let bare = game.wdisk(center, 1).into_iter();
    let bare = bare.filter(|pos| roads(&game, *pos) == (0, 0)).count();
    assert_eq!(bare, blast.len() - 2, "no road where there was none");
    // The tile costs what its ground does.
    let walker = game.spawn_unit("warrior", 0, outside);
    let near = game.nbrs(outside);
    let hit = *near.iter().find(|pos| blast.contains(pos)).unwrap();
    assert_eq!(game.unit_step_cost(walker, outside, hit), 1.0);

    // A second blast takes nothing more from it, and a new Railroad is whole.
    game.detonate(&blast, 110, None);
    assert_eq!(roads(&game, center), (0, 4));
    game.players[0].techs.insert(crate::name!("steam_power"));
    for metal in ["iron", "coal"] {
        game.players[0]
            .strategic_resources
            .insert(Name::new(metal), 5.0);
    }
    let engineer = game.spawn_unit("military_engineer", 0, center);
    game.current = 0;
    game.do_build_railroad(0, engineer).unwrap();
    assert_eq!(roads(&game, center), (5, 0));
}

/// 1,296 City Center buildings of 1,301 were pillaged in 314 logged strikes, the
/// one Flood Barrier among them; the room for Outer Defenses never shrank.
#[cfg(any())]
fn a_strike_pillages_every_building_of_the_city_center() {
    let (mut game, city, _) = town(774_603);
    let names = ["monument", "granary", "walls", "flood_barrier"].map(Name::new);
    let library = crate::name!("library");
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings.extend(names);
    if !held.buildings.contains(&library) {
        held.buildings.push(library);
    }
    let walls = game.city_max_wall_hp(&game.cities[&city]);
    assert_eq!(walls, 100);

    let center = game.cities[&city].pos;
    game.detonate(&[center], 110, None);
    let struck = &game.cities[&city];
    for name in names {
        assert!(struck.pillaged_buildings.contains(&name), "{name}");
    }
    assert!(
        !struck.pillaged_buildings.contains(&library),
        "the Campus stands"
    );
    assert_eq!((struck.wall_hp, game.city_max_wall_hp(struck)), (0, walls));
}

/// A strike cancels the city's work on each building it breaks, and three quarters of a
/// repair is such work. A building out of its reach keeps them.
#[cfg(any())]
fn what_a_strike_breaks_is_paid_for_in_full() {
    let (mut game, city, campus) = town(774_605);
    game.game_speed = GameSpeed::Online;
    let center = game.cities[&city].pos;
    let [library, monument] = ["library", "monument"].map(Name::new);
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings
        .retain(|have| ![library, monument].contains(have));
    held.buildings.extend([library, monument]);
    held.queue = vec![building("granary"), unit("warrior")];
    game.pillage_buildings(city, [library, monument]);
    let price =
        |game: &Game, name: &str, pos: Pos| game.item_cost_for_city(0, city, &repair(name, pos));
    assert_eq!(price(&game, "library", campus), 12.0);
    assert_eq!(price(&game, "monument", center), 8.0);

    game.detonate(&[center], 110, None);
    assert_eq!(price(&game, "library", campus), 12.0, "out of reach");
    assert_eq!(price(&game, "monument", center), 30.0);
    assert!(game.cities[&city].queue.is_empty(), "the list is dropped");
    game.detonate(&[campus], 110, None);
    assert_eq!(price(&game, "library", campus), 45.0);

    // Repaired and broken once more by anybody else, it is a quarter again.
    assert!(game.complete_item(0, city, &repair("library", campus)));
    game.pillage_buildings(city, [library]);
    assert_eq!(price(&game, "library", campus), 12.0);
}

/// Only a storm or a flood passes over what `Buildings_XP2.Pillage` keeps.
#[cfg(any())]
fn a_strike_pillages_what_no_disaster_may() {
    let (start, city, campus) = town(774_604);
    let ground = |game: &mut Game| {
        let tile = game.map.tiles.get_mut(&campus).unwrap();
        tile.district = Some(crate::name!("holy_site"));
        let held = game.cities.get_mut(&city).unwrap();
        held.districts.clear();
        held.districts.insert(crate::name!("holy_site"), campus);
        held.buildings
            .extend(["shrine", "dar_e_mehr"].map(Name::new));
    };
    let broken = |game: &Game| {
        ["shrine", "dar_e_mehr"].map(|name| {
            game.cities[&city]
                .pillaged_buildings
                .contains(&Name::new(name))
        })
    };
    let mut disaster = start.clone();
    ground(&mut disaster);
    disaster.damage_disaster_tile(campus, 0);
    assert_eq!(broken(&disaster), [true, false]);
    let mut strike = start.clone();
    ground(&mut strike);
    strike.detonate(&[campus], 110, None);
    assert_eq!(broken(&strike), [true, true]);
}
