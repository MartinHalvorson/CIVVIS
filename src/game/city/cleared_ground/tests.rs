use super::*;

/// A city on open Plains with one plot next to it to build on. Rome knows
/// Writing (Campus), Celestial Navigation (Harbor), Mathematics (Petra) and
/// Shipbuilding, and none of the clearing technologies.
fn city_and_plot() -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, 91_986, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    game.remove_unit(settler);
    game.players[0].civ = "Rome".to_string();
    game.players[0].techs.clear();
    game.players[0].civics.clear();
    game.players[0].techs.extend([
        crate::name!("writing"),
        crate::name!("mathematics"),
        crate::name!("celestial_navigation"),
        crate::name!("steam_power"),
    ]);
    for pos in game.wdisk(center, 3) {
        if pos != center {
            let owner = game.map.tiles[&pos].owner_city;
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            *tile = Tile::new(pos);
            tile.terrain = crate::name!("plains");
            tile.owner_city = owner;
        }
    }
    game.cities.get_mut(&city).unwrap().pop = 10;
    game.current = 0;
    let plot = game.nbrs(center)[0];
    (game, city, plot)
}

/// Whether the plot takes this district, asked of both copies of the rules:
/// the full list, and the menu, which ranks the plots it finds. Every other
/// plot is out of reach, so the menu names the plot whenever it may.
fn takes(game: &Game, city: u32, plot: Pos, district: &str) -> bool {
    let mut alone = game.clone();
    for pos in game.cities[&city].owned_tiles.clone() {
        if pos != plot && pos != game.cities[&city].pos {
            let tile = alone.map.tiles.get_mut(&pos).unwrap();
            tile.improvement = Some(crate::name!("national_park"));
        }
    }
    let district = Name::new(district);
    let item = Item::District {
        district,
        pos: plot,
    };
    let listed = alone.district_sites(city, district).contains(&plot);
    let on_the_menu = alone.producible_items(0, city).contains(&item);
    assert_eq!(listed, on_the_menu, "{district} on the list and the menu");
    listed
}

/// The same for a wonder.
fn takes_wonder(game: &Game, city: u32, plot: Pos, wonder: &str) -> bool {
    let mut alone = game.clone();
    for pos in game.cities[&city].owned_tiles.clone() {
        if pos != plot && pos != game.cities[&city].pos {
            let tile = alone.map.tiles.get_mut(&pos).unwrap();
            tile.improvement = Some(crate::name!("national_park"));
        }
    }
    let item = Item::Wonder {
        wonder: Name::new(wonder),
        pos: plot,
    };
    let listed = alone.wonder_sites(city, wonder).contains(&plot);
    let on_the_menu = alone.producible_items(0, city).contains(&item);
    assert_eq!(listed, on_the_menu, "{wonder} on the list and the menu");
    listed
}

/// Petra wants flat Desert and nothing else.
fn on_desert(game: &mut Game, plot: Pos) {
    game.map.tiles.get_mut(&plot).unwrap().terrain = crate::name!("desert");
}

fn treaty(game: &Game, outcome: &str, target: &str) -> CongressEffect {
    CongressEffect {
        resolution: "deforestation_treaty".to_string(),
        outcome: outcome.to_string(),
        target: target.to_string(),
        expires: game.turn + 10,
    }
}

#[test]
fn a_feature_that_never_comes_off_takes_no_district_and_no_wonder() {
    let (mut game, city, plot) = city_and_plot();
    game.players[0].techs.extend([
        crate::name!("mining"),
        crate::name!("bronze_working"),
        crate::name!("irrigation"),
    ]);
    on_desert(&mut game, plot);
    assert!(takes(&game, city, plot, "campus"));
    assert!(takes_wonder(&game, city, plot, "petra"));
    for feature in [
        "oasis",
        "geothermal_fissure",
        "burning_forest",
        "burnt_forest",
        "burning_jungle",
        "burnt_jungle",
    ] {
        game.map.tiles.get_mut(&plot).unwrap().feature = Some(Name::new(feature));
        assert!(!takes(&game, city, plot, "campus"), "{feature}");
        assert!(!takes_wonder(&game, city, plot, "petra"), "{feature}");
    }
    for feature in ["floodplains", "volcanic_soil", "forest", "jungle", "marsh"] {
        game.map.tiles.get_mut(&plot).unwrap().feature = Some(Name::new(feature));
        assert!(takes(&game, city, plot, "campus"), "{feature}");
        assert!(takes_wonder(&game, city, plot, "petra"), "{feature}");
    }
}

#[test]
fn an_antiquity_site_bars_its_plot_once_it_is_in_sight() {
    let (mut game, city, plot) = city_and_plot();
    on_desert(&mut game, plot);
    game.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("antiquity_site"));
    assert!(takes(&game, city, plot, "campus"));
    assert!(takes_wonder(&game, city, plot, "petra"));
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    assert!(!takes(&game, city, plot, "campus"));
    assert!(!takes_wonder(&game, city, plot, "petra"));
}

#[test]
fn a_shipwreck_bars_a_harbor_once_it_is_in_sight() {
    let (mut game, city, plot) = city_and_plot();
    let tile = game.map.tiles.get_mut(&plot).unwrap();
    tile.terrain = crate::name!("coast");
    tile.resource = Some(crate::name!("shipwreck"));
    assert!(takes(&game, city, plot, "harbor"));
    game.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    assert!(!takes(&game, city, plot, "harbor"));
}

/// Stone is quarried from Mining on and harvested from Masonry on.
#[test]
fn a_bonus_resource_waits_for_its_harvest_technology() {
    let (mut game, city, plot) = city_and_plot();
    on_desert(&mut game, plot);
    game.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("stone"));
    game.players[0].techs.insert(crate::name!("mining"));
    assert!(!takes(&game, city, plot, "campus"));
    assert!(!takes_wonder(&game, city, plot, "petra"));
    game.players[0].techs.insert(crate::name!("masonry"));
    assert!(takes(&game, city, plot, "campus"));
    assert!(takes_wonder(&game, city, plot, "petra"));
}

#[test]
fn the_maori_build_over_no_resource() {
    let (mut game, city, plot) = city_and_plot();
    on_desert(&mut game, plot);
    game.players[0].civ = "Maori".to_string();
    game.players[0].techs.insert(crate::name!("pottery"));
    assert!(takes(&game, city, plot, "campus"));
    game.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("wheat"));
    assert!(!takes(&game, city, plot, "campus"));
    assert!(!takes_wonder(&game, city, plot, "petra"));
    game.players[0].civ = "Rome".to_string();
    assert!(takes(&game, city, plot, "campus"));
}

#[test]
fn the_deforestation_treaty_keeps_builders_and_buildings_off_its_feature() {
    let (mut game, city, plot) = city_and_plot();
    on_desert(&mut game, plot);
    game.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("forest"));
    assert!(!takes(&game, city, plot, "campus"));
    assert!(!takes_wonder(&game, city, plot, "petra"));
    game.players[0].techs.insert(crate::name!("mining"));
    assert!(takes(&game, city, plot, "campus"));
    assert!(takes_wonder(&game, city, plot, "petra"));
    for (outcome, target, stands) in [
        ("A", "forest", false),
        ("A", "jungle", true),
        ("B", "forest", true),
    ] {
        game.active_congress_effects = vec![treaty(&game, outcome, target)];
        assert_eq!(takes(&game, city, plot, "campus"), stands);
        assert_eq!(takes_wonder(&game, city, plot, "petra"), stands);
    }
}

/// Chichen Itza stands on Rainforest and Etemenanki on Marsh: there is nothing
/// to clear.
#[test]
fn a_wonder_needs_no_clearing_on_the_feature_it_names() {
    let (mut game, city, plot) = city_and_plot();
    game.players[0].civics.insert(crate::name!("guilds"));
    game.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("jungle"));
    assert!(!takes(&game, city, plot, "campus"));
    assert!(takes_wonder(&game, city, plot, "chichen_itza"));
    game.active_congress_effects = vec![treaty(&game, "A", "jungle")];
    assert!(takes_wonder(&game, city, plot, "chichen_itza"));
    game.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("marsh"));
    assert!(takes_wonder(&game, city, plot, "etemenanki"));
}

#[test]
fn a_wonder_begun_keeps_its_plot_through_fire_and_treaty() {
    let (mut game, city, plot) = city_and_plot();
    on_desert(&mut game, plot);
    game.players[0].techs.insert(crate::name!("mining"));
    game.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("forest"));
    let petra = Item::Wonder {
        wonder: crate::name!("petra"),
        pos: plot,
    };
    game.apply(
        0,
        &Action::Produce {
            city,
            item: petra.clone(),
        },
    )
    .unwrap();
    game.active_congress_effects = vec![treaty(&game, "A", "forest")];
    assert!(takes_wonder(&game, city, plot, "petra"));
    game.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("burnt_forest"));
    assert!(takes_wonder(&game, city, plot, "petra"));
    assert!(game.can_produce(0, city, &petra));
}

/// Each case is the plot's ring from the city center on, `W` for water. The
/// counts are the game's own answers, offered and refused (docs/FIDELITY.md).
#[test]
fn a_canal_joins_two_stretches_of_water() {
    for (ring, joins) in [
        ("C.....", false), // 0 and 1,650
        ("CW....", false), // 0 and 288
        ("CWW...", false), // 0 and 212
        ("CWWWW.", false), // 0 and 54
        ("C.W...", true),  // 147 and 1
        ("C..W..", true),  // 52 and 1
        ("C.WW..", true),  // 102 and 1
        ("C.WWW.", true),  // 34 and 0
        ("CW.W..", true),  // 13 and 0
        ("C.W.W.", false), // 0 and 3
    ] {
        let (mut game, city, plot) = city_and_plot();
        let center = game.cities[&city].pos;
        let around: Vec<Pos> = game.nbrs(plot).iter().copied().collect();
        let start = around.iter().position(|pos| *pos == center).unwrap();
        for (step, ground) in ring.chars().enumerate() {
            if ground == 'W' {
                let pos = around[(start + step) % around.len()];
                game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
            }
        }
        assert_eq!(takes(&game, city, plot, "canal"), joins, "{ring}");
    }
}
