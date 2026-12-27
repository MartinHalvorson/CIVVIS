//! Each volcano erupts by its own rows, and only the worst eruptions reach out.
use super::*;

/// Bare flat Grassland with `feature` in the middle of it, and the tiles one and
/// two away.
fn volcano(feature: &str) -> (Game, Pos, Vec<Pos>, Vec<Pos>) {
    let seed = crate::rng::fixture_seed("ERUPTION", 4_249);
    let mut game = Game::new_full(2, 30, 18, seed, 500, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    let peak = (12, 9);
    game.map.tiles.get_mut(&peak).unwrap().feature = Some(Name::new(feature));
    let ring = |far: i32| {
        let mut ring = game.wdisk(peak, far);
        ring.retain(|pos| game.wdist(peak, *pos) == far);
        ring
    };
    let (near, far) = (ring(1), ring(2));
    (game, peak, near, far)
}

/// The share of the plots beside it that gained each yield, over 100 eruptions.
fn left_by(feature: &str, severity: u8) -> [f64; 4] {
    let (start, peak, near, _) = volcano(feature);
    let mut gained = [0.0; 4];
    for turn in 0..100 {
        let mut game = start.clone();
        game.turn = turn;
        game.resolve_eruption(peak, severity);
        for pos in &near {
            let tile = &game.map.tiles[pos];
            gained[0] += tile.disaster_food;
            gained[1] += tile.disaster_production;
            gained[2] += f64::from(tile.disaster_science);
            gained[3] += f64::from(tile.disaster_culture);
        }
    }
    gained.map(|sum| sum / (100.0 * near.len() as f64))
}

#[cfg(any())]
fn every_volcano_enriches_the_ground_by_its_own_rows() {
    for (feature, severity, rows) in [
        ("volcano", 1, [0.35, 0.15, 0.0, 0.0]),
        ("volcano", 3, [0.75, 0.35, 0.15, 0.0]),
        ("kilimanjaro", 1, [0.5, 0.25, 0.0, 0.0]),
        ("kilimanjaro", 2, [0.5, 0.35, 0.15, 0.0]),
        ("eyjafjallajokull", 3, [0.75, 0.35, 0.15, 0.0]),
        ("vesuvius", 3, [0.25, 0.25, 0.25, 0.5]),
    ] {
        let shares = left_by(feature, severity);
        for (share, row) in shares.into_iter().zip(rows) {
            let near = (share - row).abs() < 0.08 && (row > 0.0 || share == 0.0);
            assert!(near, "{feature} {severity}: {shares:?} for {rows:?}");
        }
    }
}

#[cfg(any())]
fn science_and_culture_in_the_soil_are_paid_to_whoever_works_it() {
    let (mut game, _, near, _) = volcano("vesuvius");
    let paid = |game: &Game| game.player_tile_yields(0, near[0], &game.map.tiles[&near[0]]);
    let before = paid(&game);
    let tile = game.map.tiles.get_mut(&near[0]).unwrap();
    (tile.disaster_science, tile.disaster_culture) = (2, 1);
    let after = paid(&game);
    assert_eq!(after.science - before.science, 2.0);
    assert_eq!(after.culture - before.culture, 1.0);
    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(paid(&saved), after);
}

/// `ExtraRangePercentage` in place of each kind of damage's own chance.
#[cfg(any())]
fn only_the_worst_eruptions_reach_a_second_ring_and_leave_no_soil_there() {
    for (feature, severity, chance) in [
        ("volcano", 2, 0.0),
        ("volcano", 3, 0.3),
        ("eyjafjallajokull", 3, 0.4),
        ("kilimanjaro", 2, 0.5),
        ("vesuvius", 3, 0.5),
    ] {
        let (mut start, peak, _, far) = volcano(feature);
        start.disaster_intensity = 4;
        for pos in &far {
            start.map.tiles.get_mut(pos).unwrap().improvement = Some(crate::name!("farm"));
        }
        let (mut gone, mut pillaged) = (0.0, 0.0);
        for turn in 0..60 {
            let mut game = start.clone();
            game.turn = turn;
            game.resolve_eruption(peak, severity);
            for pos in &far {
                let tile = &game.map.tiles[pos];
                gone += f64::from(u8::from(tile.improvement.is_none()));
                pillaged += f64::from(u8::from(tile.pillaged));
                assert!(tile.feature.is_none() && tile.disaster_food == 0.0);
            }
        }
        let plots = 60.0 * far.len() as f64;
        let expected = [chance, (1.0 - chance) * chance];
        for (seen, row) in [gone / plots, pillaged / plots].into_iter().zip(expected) {
            let near = (seen - row).abs() < 0.07 && (row > 0.0 || seen == 0.0);
            assert!(near, "{feature} {severity}: {seen} for {row}");
        }

        start.disaster_intensity = 2;
        start.resolve_eruption(peak, severity);
        let whole = |pos: &Pos| start.map.tiles[pos].improvement.is_some();
        assert!(far.iter().all(whole), "one ring at Moderate");
    }
}

#[cfg(any())]
fn vesuvius_kills_everyone_a_civilian_can_be() {
    let (mut game, peak, near, _) = volcano("vesuvius");
    // A player with neither city nor Settler is out, soldiers and all.
    game.spawn_unit("settler", 0, (3, 3));
    let builder = game.spawn_unit("builder", 0, near[0]);
    let warrior = game.spawn_unit("warrior", 0, near[1]);
    game.resolve_eruption(peak, 3);
    assert!(!game.units.contains_key(&builder));
    assert!((10..=30).contains(&game.units[&warrior].hp));
}

/// Every kind of ground beside a volcano that is sure to enrich what it reaches.
fn certain(game: &mut Game) {
    let spec = game
        .edit_rules()
        .disasters
        .get_mut("volcanic_eruption")
        .unwrap();
    spec.fertility_chance = vec![1.0; 3];
    for own in spec.wonder_rows.values_mut() {
        own.fertility_chance = vec![1.0; 3];
    }
}

#[cfg(any())]
fn an_eruption_reaches_bare_ground_what_can_be_cleared_and_old_soil() {
    let (mut start, peak, near, _) = volcano("volcano");
    certain(&mut start);
    for (feature, reached) in [
        (None, true),
        (Some("forest"), true),
        (Some("jungle"), true),
        (Some("marsh"), true),
        (Some("volcanic_soil"), true),
        (Some("floodplains"), false),
        (Some("grassland_floodplains"), false),
        (Some("plains_floodplains"), false),
        (Some("oasis"), false),
        (Some("geothermal_fissure"), false),
        (Some("burnt_forest"), false),
        (Some("chocolate_hills"), false),
    ] {
        let mut game = start.clone();
        let feature = feature.map(Name::new);
        for pos in &near {
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.feature = feature;
            tile.improvement = Some(crate::name!("farm"));
        }
        let builder = game.spawn_unit("warrior", 0, near[0]);
        game.resolve_eruption(peak, 2);
        for pos in &near {
            let tile = &game.map.tiles[pos];
            let soil = tile.feature == Some(crate::name!("volcanic_soil"));
            let hit = tile.pillaged || tile.improvement.is_none();
            let richer = tile.disaster_food > 0.0;
            assert_eq!(
                (soil, hit, richer),
                (reached, reached, reached),
                "{feature:?}"
            );
            assert!(reached || tile.feature == feature);
        }
        assert_eq!(game.units[&builder].hp < 100, reached, "{feature:?}");
    }
}

#[cfg(any())]
fn the_ash_takes_bonus_resources_and_no_other() {
    let (start, peak, near, _) = volcano("volcano");
    for (resource, feature, stays) in [
        ("wheat", None, false),
        ("cattle", None, false),
        ("deer", Some("forest"), false),
        ("wheat", Some("grassland_floodplains"), true),
        ("tea", None, true),
        ("horses", None, true),
        ("antiquity_site", None, true),
    ] {
        let mut game = start.clone();
        for pos in &near {
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.resource = Some(Name::new(resource));
            tile.feature = feature.map(Name::new);
        }
        game.resolve_eruption(peak, 1);
        for pos in &near {
            let kept = game.map.tiles[pos].resource == Some(Name::new(resource));
            assert_eq!(kept, stays, "{resource} on {feature:?}");
        }
    }
}

#[cfg(any())]
fn it_reaches_the_water_beside_it_and_leaves_no_soil_there() {
    let (mut game, peak, near, _) = volcano("volcano");
    certain(&mut game);
    for pos in &near {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.terrain = crate::name!("coast");
        tile.resource = Some(crate::name!("fish"));
        tile.improvement = Some(crate::name!("fishing_boats"));
    }
    game.resolve_eruption(peak, 2);
    for pos in &near {
        let tile = &game.map.tiles[pos];
        assert!(tile.pillaged || tile.improvement.is_none());
        assert_eq!((tile.resource, tile.feature), (None, None));
        assert_eq!(tile.disaster_food, 0.0);
    }
}

/// Bare Grassland around a city of seat 0 whose Liang keeps damage out.
fn sheltered() -> (Game, Pos, Vec<Pos>) {
    let (mut game, peak, near, _) = volcano("volcano");
    certain(&mut game);
    let home = game.place_city(0, (peak.0 + 2, peak.1), None);
    for pos in &near {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.owner_city = Some(home);
        tile.improvement = Some(crate::name!("farm"));
    }
    game.turn = 50;
    game.players[0].governor_roster.insert(
        "liang".into(),
        GovernorState {
            city: Some(home),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["reinforced_materials".into()].into_iter().collect(),
        },
    );
    game.sync_governor_cities(0);
    assert!(game.disaster_immune(near[0], None));
    (game, peak, near)
}

#[cfg(any())]
fn reinforced_materials_keep_the_damage_out_and_let_the_fertility_in() {
    let (mut game, peak, near) = sheltered();
    game.resolve_eruption(peak, 2);
    for pos in &near {
        let tile = &game.map.tiles[pos];
        assert!(!tile.pillaged && tile.improvement.is_some());
        assert_eq!(tile.feature, Some(crate::name!("volcanic_soil")));
        assert_eq!(tile.disaster_food, 1.0);
    }
}
