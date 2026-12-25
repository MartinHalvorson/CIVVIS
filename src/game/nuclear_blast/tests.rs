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

#[test]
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

    // Everything they work: the last one lives.
    let mut game = start.clone();
    let everywhere = start.wdisk(start.cities[&city].pos, 3);
    game.detonate(&everywhere, 110, None);
    assert_eq!(game.cities[&city].pop, 1);
}

#[test]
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
    assert!(units(&menu(&game)).contains(&unit("warrior")), "it is over");
}

#[test]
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
