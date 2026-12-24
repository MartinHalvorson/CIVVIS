//! Babylon: a Eureka is the technology, cities make half the Science, and the
//! first district of each kind brings a gift.

use super::*;

fn babylon(civ: &str) -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 727_801, 250, 0, false);
    game.players[0].civ = civ.into();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    (game, city)
}

fn knows(game: &Game, tech: &str) -> bool {
    game.players[0].techs.contains(&Name::new(tech))
}

#[cfg(any())]
fn a_eureka_is_the_technology_even_without_its_prerequisites() {
    let machinery = crate::name!("machinery");
    for (civ, learned) in [("Babylon", true), ("Rome", false)] {
        let (mut game, city) = babylon(civ);
        let pos = game.cities[&city].pos;
        for _ in 0..3 {
            game.place_new_unit("archer", 0, pos).unwrap();
        }
        assert!(!knows(&game, "engineering"));
        game.check_boosts(0);
        assert_eq!(knows(&game, "machinery"), learned, "{civ}");
        // Learned, there is no boost left to spend; otherwise it waits.
        assert_eq!(game.players[0].boosted_techs.contains(&machinery), !learned);
        game.check_boosts(0);
        assert_eq!(knows(&game, "machinery"), learned, "{civ}");
    }
}

#[cfg(any())]
fn science_spent_on_a_technology_its_eureka_brings_carries_over() {
    let (mut game, _) = babylon("Babylon");
    let writing = crate::name!("writing");
    game.begin_research(0, "writing");
    game.players[0].research_progress = 11.0;
    game.grant_eureka(0, writing);
    assert!(knows(&game, "writing"));
    assert_eq!(game.players[0].research, None);
    assert_eq!(game.players[0].research_overflow, 11.0);
    // A second Eureka for it is nothing.
    game.grant_eureka(0, writing);
    assert_eq!(game.players[0].research_overflow, 11.0);
}

#[cfg(any())]
fn an_inspiration_is_an_ordinary_one() {
    let (babylon, _) = babylon("Babylon");
    let mut rome = babylon.clone();
    rome.players[0].civ = "Rome".into();
    let tech = crate::name!("education");
    let civic = crate::name!("recorded_history");
    assert_eq!(
        babylon.node_boost_credit(0, tech, true),
        babylon.tech_cost("education")
    );
    assert!(rome.node_boost_credit(0, tech, true) < rome.tech_cost("education"));
    assert_eq!(
        babylon.node_boost_credit(0, civic, false),
        rome.node_boost_credit(0, civic, false)
    );
}

#[cfg(any())]
fn cities_make_half_the_science_and_nothing_else_changes() {
    let (babylon, city) = babylon("Babylon");
    let mut rome = babylon.clone();
    rome.players[0].civ = "Rome".into();
    let (ours, theirs) = (babylon.city_yields(city), rome.city_yields(city));
    assert!(theirs.science > 0.0);
    assert_eq!(ours.science, theirs.science / 2.0);
    assert_eq!(ours.culture, theirs.culture);
}

fn finish(game: &mut Game, city: u32, district: &str) {
    let district = Name::new(district);
    let pos = *game.district_sites(city, district).first().expect("a site");
    assert!(game.complete_item(0, city, &Item::District { district, pos }));
}

#[cfg(any())]
fn the_first_district_of_each_kind_brings_a_building_or_an_envoy() {
    let (mut game, city) = babylon("Babylon");
    game.cities.get_mut(&city).unwrap().pop = 12;
    // Open ground to the third ring: an Encampment keeps off the first.
    let home = game.cities[&city].pos;
    let near: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| (1..=3).contains(&game.wdist(*pos, home)))
        .collect();
    for pos in near {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = "grassland".into();
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.wonder = None;
        tile.owner_city = Some(city);
        let owned = &mut game.cities.get_mut(&city).unwrap().owned_tiles;
        if !owned.contains(&pos) {
            owned.push(pos);
        }
    }
    for tech in ["writing", "astrology", "bronze_working"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));
    let has =
        |game: &Game, building: &str| game.cities[&city].buildings.contains(&Name::new(building));

    finish(&mut game, city, "campus");
    assert!(has(&game, "library"));
    let envoys = game.players[0].envoys_free;
    finish(&mut game, city, "government_plaza");
    assert_eq!(game.players[0].envoys_free, envoys + 1);
    // Bronze Working opens the Encampment and the Barracks both.
    finish(&mut game, city, "encampment");
    assert!(has(&game, "barracks"));
    assert_eq!(game.players[0].envoys_free, envoys + 1);
}

#[cfg(any())]
fn a_second_district_of_a_kind_brings_nothing_on_a_rebuilt_board_either() {
    let (mut game, city) = babylon("Babylon");
    game.cities.get_mut(&city).unwrap().pop = 12;
    game.players[0].techs.insert(crate::name!("writing"));
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, game.cities[&city].pos) > 6)
        .unwrap();
    let second = game.found_city_for(0, far, None);
    // The host's board: a Campus stands, and no counter says who built it.
    game.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), far);
    finish(&mut game, city, "campus");
    assert!(!game.cities[&city]
        .buildings
        .contains(&crate::name!("library")));
}
