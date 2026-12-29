use super::*;
use crate::game::install_test_district;

/// A capital of seven with a Campus, and Writing and Education known.
fn campus() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 28, 18, 71_323, 300, 0, false);
    let settler = (g.player_unit_ids(0).into_iter())
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let city = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    let campus = install_test_district(&mut g, city, "campus");
    for name in ["education", "writing", "pottery"] {
        g.players[0].techs.insert(Name::new(name));
    }
    g.players[0].gold = 5_000.0;
    g.cities.get_mut(&city).unwrap().pop = 7;
    g.at_war.insert(pair(0, 1));
    g.board_written();
    (g, city, campus)
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

/// Buildings were left out on 2,883 of 2,883 logged readings, and not for sale on 289 of 289.
#[cfg(any())]
fn an_enemy_on_the_campus_stops_what_is_built_there() {
    let (base, city, campus) = campus();
    let library = building("library");
    let offers = |g: &Game, item: &Item| {
        let listed = g.producible_items(0, city).contains(item);
        assert_eq!(listed, g.can_produce(0, city, item));
        assert_eq!(listed, !g.purchase_is_blocked(city, item));
        listed
    };
    assert!(offers(&base, &library) && offers(&base, &building("granary")));
    for (kind, owner, war, open) in [
        ("warrior", 1, true, false),
        ("archer", 1, true, false),
        ("warrior", 1, false, true),
        ("builder", 1, true, true),
        ("warrior", 0, true, true),
    ] {
        let mut g = base.clone();
        if !war {
            g.at_war.remove(&pair(0, 1));
        }
        g.spawn_test_unit(kind, owner, campus);
        g.board_written();
        assert_eq!(offers(&g, &library), open, "{kind} of {owner}, war {war}");
        assert!(offers(&g, &building("granary")));
    }
    // The game asks it of civilizations alone.
    let mut g = base.clone();
    g.players[0].is_minor = true;
    g.spawn_test_unit("warrior", 1, campus);
    assert!(!g.enemy_holds(0, campus));
}

/// Projects of the district stayed on the menu on 5,504 of 5,510 readings.
#[cfg(any())]
fn projects_go_on_under_an_enemy() {
    let (mut g, city, campus) = campus();
    let grants = Item::Project {
        project: Name::new("campus_research_grants"),
    };
    assert!(g.can_produce(0, city, &grants));
    g.spawn_test_unit("warrior", 1, campus);
    g.board_written();
    assert!(g.can_produce(0, city, &grants));
}

#[cfg(any())]
fn a_repair_waits_for_the_enemy_to_leave() {
    let (mut g, city, campus) = campus();
    g.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    g.board_written();
    let repairs = |g: &Game| {
        let menu = g.clone().producible_items(0, city);
        menu.iter()
            .any(|item| matches!(item, Item::Repair { pos, .. } if *pos == campus))
    };
    assert!(repairs(&g));
    let raider = g.spawn_test_unit("warrior", 1, campus);
    g.board_written();
    assert!(!repairs(&g));
    g.remove_unit(raider);
    g.board_written();
    assert!(repairs(&g));
}

/// A district whose technology the owner lacks was never offered for repair (0 of 26
/// readings), nor a building whose own technology is lacking (0 of 46).
#[cfg(any())]
fn a_repair_needs_the_technology_of_what_was_broken() {
    let (mut g, city, campus) = campus();
    let library = Name::new("library");
    g.cities.get_mut(&city).unwrap().buildings.push(library);
    let mends = |g: &mut Game, repair: Name| {
        g.board_written();
        g.can_produce(
            0,
            city,
            &Item::Repair {
                repair,
                pos: campus,
            },
        )
    };
    let district = Name::new("district");
    g.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert!(mends(&mut g, district));
    g.players[0].techs.remove(&Name::new("writing"));
    assert!(!mends(&mut g, district));
    g.players[0].techs.insert(Name::new("writing"));

    g.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    let ruins = &mut g.cities.get_mut(&city).unwrap().pillaged_buildings;
    ruins.insert(library);
    assert!(mends(&mut g, library));
    g.players[0].techs.remove(&Name::new("writing"));
    assert!(!mends(&mut g, library));
}

/// Baghdad's Commercial Hub went from 16 to 25 on the turn an Archer took its ground, and
/// Yangsan's Library stood at 29 before and after. Both orders were gone.
#[cfg(any())]
fn an_order_under_an_enemy_leaves_with_its_work() {
    let (mut g, city, campus) = campus();
    let library = building("library");
    g.cities.get_mut(&city).unwrap().queue = vec![library.clone()];
    g.cities.get_mut(&city).unwrap().production = 9.0;
    g.spawn_test_unit("warrior", 1, campus);
    g.board_written();
    g.begin_turn(0);
    assert!(g.cities[&city].queue.is_empty());
    assert_eq!(g.item_invested_production(city, &library), 9.0);

    let (mut g, city, _) = self::campus();
    g.players[0].techs.insert(Name::new("astrology"));
    let district = Name::new("holy_site");
    let pos = g.district_sites(city, district)[0];
    let holy_site = Item::District { district, pos };
    // The ground may be chosen under the enemy, but no more work goes in once it is laid.
    let raider = g.spawn_test_unit("warrior", 1, pos);
    g.board_written();
    assert!(g.can_produce(0, city, &holy_site));
    g.remove_unit(raider);
    g.board_written();
    g.do_produce(0, city, &holy_site).unwrap();
    g.cities.get_mut(&city).unwrap().production = 16.0;
    g.spawn_test_unit("warrior", 1, pos);
    g.board_written();
    g.begin_turn(0);
    assert!(g.cities[&city].queue.is_empty());
    assert!(g.item_invested_production(city, &holy_site) > 16.0);
    assert!(!g.can_produce(0, city, &holy_site));
}

/// A Wonder already begun was left out on 23 of 23 readings with an enemy on its ground.
#[cfg(any())]
fn a_wonder_begun_waits_and_a_new_one_does_not() {
    let (mut g, city, _) = campus();
    g.players[0].techs.insert(Name::new("astrology"));
    let wonder = Name::new("stonehenge");
    let site =
        g.cities[&city].owned_tiles.iter().copied().find(|pos| {
            g.map.tiles[pos].district.is_none() && !g.rules.is_water(&g.map.tiles[pos])
        });
    let item = Item::Wonder {
        wonder,
        pos: site.unwrap(),
    };
    g.spawn_test_unit("warrior", 1, site.unwrap());
    assert!(!g.enemy_stops(&g.cities[&city], &item));
    let key = Game::item_progress_key(&item);
    let home = g.cities.get_mut(&city).unwrap();
    home.production_progress.insert(key, 40.0);
    assert!(g.enemy_stops(&g.cities[&city], &item));
}
