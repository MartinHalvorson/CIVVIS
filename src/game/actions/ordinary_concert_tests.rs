//! Concerts supplied by buildings independently of a band's specialty.

use super::*;

fn foreign_stage(district: &str) -> (Game, u32, u32, Pos) {
    let mut game = Game::new_full(2, 40, 24, 105_513, 250, 0, false);
    let capital = (15, 14);
    let pos = (15, 15);
    for at in [capital, pos] {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.wonder = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let city = game.place_city(1, capital, None);
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.owner_city = Some(city);
    tile.district = Some(Name::new(district));
    if matches!(district, "harbor" | "cothon") {
        tile.terrain = crate::name!("coast");
        game.players[0].techs.insert(crate::name!("shipbuilding"));
    }
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(Name::new(district), pos);
    let band = game.spawn_test_unit("rock_band", 0, pos);
    game.units
        .get_mut(&band)
        .unwrap()
        .promotions
        .insert(crate::name!("reggae_rock"));
    (game, city, band, pos)
}

#[cfg(any())]
fn universities_and_shipyards_supply_a_show_without_a_matching_promotion() {
    for (district, building) in [
        ("campus", "university"),
        ("campus", "madrasa"),
        ("campus", "navigation_school"),
        ("seowon", "university"),
        ("harbor", "shipyard"),
        ("cothon", "shipyard"),
    ] {
        let (mut game, city, band, pos) = foreign_stage(district);
        assert_eq!(game.rock_concert_tourism(0, band), None);
        let building = Name::new(building);
        let venue = game.cities.get_mut(&city).unwrap();
        venue.buildings.push(building);
        venue.pillaged_buildings.insert(building);
        assert_eq!(game.rock_concert_ai_value(0, band, pos), None);
        game.cities
            .get_mut(&city)
            .unwrap()
            .pillaged_buildings
            .clear();
        assert_eq!(game.rock_concert_tourism(0, band), Some(500.0));
        assert_eq!(
            game.rock_concert_performance_level(0, band, pos),
            Some(game.units[&band].level)
        );
        assert!(game.rock_concert_ai_value(0, band, pos).unwrap() > 0.0);
        game.apply(0, &Action::PerformConcert { unit: band })
            .unwrap();
        assert!(game.players[0].targeted_tourism[&1] > 0.0);
    }
}

#[cfg(any())]
fn a_native_quote_can_supply_a_hidden_building_but_only_on_the_named_tile() {
    // T11 20261207T003440Z t183. Band 10551331 with only Reggae Rock
    // played the highlighted Campus for 1,000 Tourism at +100%.
    for district in ["campus", "harbor", "cothon"] {
        let (mut game, city, band, pos) = foreign_stage(district);
        for plots in [BTreeSet::new(), BTreeSet::from([(pos.0 + 1, pos.1)])] {
            Arc::make_mut(&mut game.host_unit_facts)
                .entry(band)
                .or_default()
                .concert_plots = Some(plots);
            assert_eq!(game.rock_concert_tourism(0, band), None);
        }
        Arc::make_mut(&mut game.host_unit_facts)
            .get_mut(&band)
            .unwrap()
            .concert_plots = Some(BTreeSet::from([pos]));
        assert_eq!(game.rock_concert_tourism(0, band), Some(500.0));
        game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
        assert_eq!(game.rock_concert_ai_value(0, band, pos), None);
        game.map.tiles.get_mut(&pos).unwrap().pillaged = false;
        game.apply(0, &Action::PerformConcert { unit: band })
            .unwrap();
        assert!(game.cities[&city].buildings.is_empty());
    }
}

#[cfg(any())]
fn the_specialist_district_bonus_still_stacks_with_the_building() {
    for (district, building, promotion) in [
        ("campus", "university", "space_rock"),
        ("harbor", "shipyard", "surf_band"),
    ] {
        let (mut game, city, band, pos) = foreign_stage(district);
        let unit = game.units.get_mut(&band).unwrap();
        unit.promotions.insert(Name::new(promotion));
        let level = unit.level;
        assert_eq!(game.rock_concert_tourism(0, band), Some(500.0));
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(Name::new(building));
        assert_eq!(game.rock_concert_tourism(0, band), Some(1_000.0));
        assert_eq!(
            game.rock_concert_performance_level(0, band, pos),
            Some(level + 1)
        );
    }
}

/// `af22c0` in the shipped library sums the tile, and `af1bac` opens it for one
/// building that is not pillaged.
#[cfg(any())]
fn every_concert_building_on_the_tile_adds_up() {
    let (mut game, city, band, _) = foreign_stage("theater_square");
    game.cities.get_mut(&city).unwrap().buildings.extend([
        crate::name!("amphitheater"),
        crate::name!("art_museum"),
        crate::name!("broadcast_center"),
    ]);
    assert_eq!(game.rock_concert_tourism(0, band), Some(1_000.0));
    let pillage = |game: &mut Game, building: Name| {
        let city = game.cities.get_mut(&city).unwrap();
        city.pillaged_buildings.insert(building);
    };
    pillage(&mut game, crate::name!("broadcast_center"));
    assert_eq!(game.rock_concert_tourism(0, band), Some(1_000.0));
    pillage(&mut game, crate::name!("amphitheater"));
    assert_eq!(game.rock_concert_tourism(0, band), None);
}

/// Flower Power pays the host half as much again while it is at war with nobody
/// else, and no other civilization anything (`91de90`).
#[cfg(any())]
fn flower_power_pays_a_host_at_peace_half_as_much_again() {
    let paid = |card: bool, at_war: bool, city_state: bool| {
        let (mut game, city, band, _) = foreign_stage("theater_square");
        let third = game.players.len();
        for name in ["Third", "Fourth"] {
            let id = game.players.len();
            game.players.push(Player::new(id, name, city_state));
        }
        if card {
            game.players[0]
                .policies
                .insert(crate::name!("flower_power"));
        }
        if at_war {
            game.at_war.insert((1, third));
        }
        let buildings = &mut game.cities.get_mut(&city).unwrap().buildings;
        buildings.push(crate::name!("amphitheater"));
        assert_eq!(game.at_war_with_a_major(1), at_war && !city_state);
        game.apply(0, &Action::PerformConcert { unit: band })
            .unwrap();
        let sent = &game.players[0].targeted_tourism;
        assert_eq!(sent.keys().copied().collect::<Vec<_>>(), vec![1]);
        sent[&1]
    };
    let plain = paid(false, false, false);
    assert!(plain >= 187.0);
    assert_eq!(paid(false, true, false), plain);
    assert_eq!(paid(true, true, false), plain, "its host has a war");
    assert_eq!(paid(true, true, true), plain, "and with a city-state too");
    assert_eq!(paid(true, false, false), (1.5 * plain).floor());
}

/// 253 stretches of logged concerts in the land of a civilization with a Trade Route of ours
/// and Open Borders brought 724 visitors, one for each 204 Tourism a player. The Tourism of a
/// turn would have counted half as much again.
#[cfg(any())]
fn open_borders_and_routes_leave_a_concert_as_it_is() {
    let visitors_worth = |open: bool| {
        let (mut game, city, band, _) = foreign_stage("theater_square");
        let buildings = &mut game.cities.get_mut(&city).unwrap().buildings;
        buildings.push(crate::name!("amphitheater"));
        if open {
            game.players[1].open_borders_until.insert(0, 999);
            game.players[0].open_borders_until.insert(1, 999);
            assert!(game.international_tourism_multiplier(0, 1, false) > 1.0);
        }
        game.apply(0, &Action::PerformConcert { unit: band })
            .unwrap();
        let paid = game.players[0].targeted_tourism[&1];
        assert_eq!(game.tourism_pressure_against(0, 1), paid);
        paid
    };
    assert_eq!(visitors_worth(true), visitors_worth(false));
}
