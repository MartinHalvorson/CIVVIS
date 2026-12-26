//! What a pillaged district is worth to what stands beside it, and which
//! bonuses ask a city for a district or a building that works.
use super::*;

/// A city of `civ` on bare Grassland, a plot of its own, and a district beside
/// that plot.
fn beside_a(civ: &str, improvement: &str, district: &str) -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(2, 40, 24, 86_957, 100, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        let pos = tile.pos;
        *tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
    }
    game.players[0].civ = civ.to_string();
    let home = (8, 12);
    let city = game.found_city_for(0, home, None);
    game.found_city_for(1, (22, 12), None);
    let plot = game.nbrs(home)[0];
    let site = game
        .nbrs(plot)
        .into_iter()
        .find(|pos| *pos != home && game.wdist(*pos, home) == 1)
        .unwrap();
    game.map.tiles.get_mut(&plot).unwrap().improvement = Some(Name::new(improvement));
    game.map.tiles.get_mut(&site).unwrap().district = Some(Name::new(district));
    let held = game.cities.get_mut(&city).unwrap();
    held.districts.insert(Name::new(district), site);
    (game, city, plot, site)
}

#[test]
fn a_pillaged_district_pays_nothing_to_the_improvement_beside_it() {
    for (civ, improvement, district, paid) in [
        ("Spain", "mission", "campus", (0., 1., 0.)),
        ("India", "stepwell", "holy_site", (0., 0., 1.)),
        ("Nubia", "nubian_pyramid", "campus", (0., 1., 0.)),
        ("Khmer", "farm", "aqueduct", (2., 0., 0.)),
        ("Khmer", "farm", "holy_site", (0., 0., 1.)),
        ("Korea", "farm", "seowon", (1., 0., 0.)),
        ("Korea", "mine", "seowon", (0., 1., 0.)),
        ("Rome", "mahavihara", "campus", (0., 1., 0.)),
        ("Rome", "mahavihara", "holy_site", (0., 0., 1.)),
    ] {
        let (mut game, _, plot, site) = beside_a(civ, improvement, district);
        let whole = game.modeled_tile_yields(plot);
        game.map.tiles.get_mut(&site).unwrap().pillaged = true;
        let beside_ruin = game.modeled_tile_yields(plot);
        game.map.tiles.get_mut(&site).unwrap().district = None;
        let alone = game.modeled_tile_yields(plot);
        let lost =
            |a: &Yields, b: &Yields| (a.food - b.food, a.science - b.science, a.faith - b.faith);
        assert_eq!(
            lost(&whole, &beside_ruin),
            paid,
            "{civ} {improvement} {district}"
        );
        assert_eq!(beside_ruin, alone, "{civ} {improvement} {district}");
    }
}

#[test]
fn aerospace_contractors_pays_every_city_with_a_working_spaceport() {
    let (mut game, first, _, site) = beside_a("Rome", "farm", "spaceport");
    let second = game.found_city_for(0, (8, 17), None);
    let far = install_test_district(&mut game, second, "spaceport");
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    let player = &mut game.players[0];
    player.techs.extend(techs);
    player
        .policies
        .insert(crate::name!("future_victory_science"));
    let read = |game: &Game| {
        let one = game.strategic_resource_rate(0, "aluminum");
        let pair = [crate::name!("aluminum"), crate::name!("oil")];
        let both = game.modeled_strategic_resource_rates_batch(0, &pair);
        assert_eq!(both[0].1, one);
        one
    };
    assert_eq!(read(&game), 6.0);
    let powered = game.city_renewable_power(&game.cities[&first]);
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(read(&game), 3.0);
    let dark = game.city_renewable_power(&game.cities[&first]);
    assert_eq!(powered - dark, 3.0);
    game.map.tiles.get_mut(&far).unwrap().pillaged = true;
    assert_eq!(read(&game), 0.0);
}

/// Every first building of a district earns its Great Person a point under
/// Bologna, and none while it lies pillaged, whatever stands above it.
#[test]
fn bologna_pays_for_the_library_and_not_for_the_university() {
    let (mut game, city, _, _) = beside_a("Rome", "farm", "campus");
    let minor = 1;
    game.players[minor].is_minor = true;
    game.players[minor].civ = "Bologna".to_string();
    game.players[0].envoys.retain(|(id, _)| *id != minor);
    game.players[0].envoys.push((minor, 3));
    assert_eq!(game.suzerain_of(minor), Some(0));
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings
        .extend([crate::name!("library"), crate::name!("university")]);
    let earned = |game: &Game| {
        let mut game = game.clone();
        game.process_great_people(0);
        game.players[0].gpp["scientist"]
    };
    let paid_by = |game: &Game| {
        let mut without = game.clone();
        without.players[minor].civ = "Geneva".to_string();
        earned(game) - earned(&without)
    };
    assert_eq!(paid_by(&game), 1.0);
    let held = game.cities.get_mut(&city).unwrap();
    held.pillaged_buildings.insert(crate::name!("library"));
    assert_eq!(paid_by(&game), 0.0);
}

#[test]
fn macedon_learns_nothing_from_a_pillaged_campus() {
    for (pillaged, learned) in [(false, 1), (true, 0)] {
        let (mut game, city, _, site) = beside_a("Rome", "farm", "campus");
        game.players[1].civ = "Macedon".to_string();
        game.map.tiles.get_mut(&site).unwrap().pillaged = pillaged;
        let before = game.players[1].boosted_techs.len();
        game.learn_from_conquest(1, 0, city);
        assert_eq!(game.players[1].boosted_techs.len() - before, learned);
    }
}
