use super::*;

const HOME: Pos = (6, 6);

/// A `civ` with one city, in the middle of open grassland with nothing on it.
fn board(civ: &str) -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 591_107, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
    }
    game.players[0].civ = civ.into();
    let id = game.found_city_for(0, HOME, None);
    (game, id)
}

/// What the city has over the same city of Rome's: `(housing, amenities)`.
fn edge(game: &Game, id: u32) -> (f64, i64) {
    let measure = |game: &Game| {
        let city = &game.cities[&id];
        (
            game.city_housing_sources_uncached(city).total(),
            game.city_local_amenities_uncached(city),
        )
    };
    let mut rome = game.clone();
    rome.players[0].civ = "Rome".into();
    let (ours, theirs) = (measure(game), measure(&rome));
    (ours.0 - theirs.0, ours.1 - theirs.1)
}

fn beside(game: &Game, index: usize) -> Pos {
    game.nbrs(HOME)[index]
}

fn tile(game: &mut Game, at: Pos) -> &mut Tile {
    game.map.tiles.get_mut(&at).unwrap()
}

#[cfg(any())]
fn league_australian_city_centers_gain_amenities_at_two_and_four_appeal() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut game, id) = board("Australia");
        game.base_ruleset = base;
        game.rules = crate::rules::Rules::base(base);
        for appeal in 1..=5 {
            let at = beside(&game, appeal - 1);
            tile(&mut game, at).feature = Some(crate::name!("forest"));
            assert_eq!(game.tile_appeal(HOME), appeal as i32);
            assert_eq!(edge(&game, id), (0.0, 0));
            game.players[0].civics.insert(crate::name!("early_empire"));
            let expected = if base.uses_bbg() {
                (appeal / 2) as i64
            } else {
                0
            };
            assert_eq!(edge(&game, id), (0.0, expected));
            assert_eq!(
                game.leader_amenities_once_founded(0, (9, 5), false),
                (!base.uses_bbg()).then_some(0.0)
            );
            game.players[0].civics.remove(&crate::name!("early_empire"));
        }
    }
}

#[cfg(any())]
fn rome_has_nothing_of_its_own() {
    let (game, id) = board("Rome");
    assert_eq!(edge(&game, id), (0.0, 0));
}

#[cfg(any())]
fn the_maya_drink_no_water_and_live_on_their_farms() {
    let (mut game, id) = board("Maya");
    assert_eq!(edge(&game, id), (0.0, 0));
    let shore = beside(&game, 0);
    tile(&mut game, shore).terrain = crate::name!("coast");
    assert_eq!(edge(&game, id), (-1.0, 0));
    tile(&mut game, shore).terrain = crate::name!("lake");
    assert_eq!(edge(&game, id), (-3.0, 0));
    // Two Farms, and a pillaged one that counts for neither of them: 1 Housing
    // each that nobody else has. Cities with two read 3, and with one Plantation
    // more than one Farm 2 (`docs/FIDELITY.md`, "Every leader replayed").
    for (index, pillaged) in [(1, false), (2, false), (3, true)] {
        let at = beside(&game, index);
        let farm = tile(&mut game, at);
        farm.improvement = Some(crate::name!("farm"));
        farm.pillaged = pillaged;
    }
    assert_eq!(edge(&game, id), (-1.0, 0));
}

#[cfg(any())]
fn an_aqueduct_gives_the_maya_what_it_gives_a_dry_city() {
    let (mut game, id) = board("Maya");
    let shore = beside(&game, 0);
    tile(&mut game, shore).terrain = crate::name!("lake");
    install_test_district(&mut game, id, "aqueduct");
    let city = &game.cities[&id];
    assert_eq!(game.city_housing_sources_uncached(city).water, 6.0);
}

#[cfg(any())]
fn the_maya_enjoy_the_luxuries_beside_the_city_center() {
    let (mut game, id) = board("Maya");
    for (index, resource) in [(0, "silk"), (1, "silk"), (2, "wheat")] {
        let at = beside(&game, index);
        tile(&mut game, at).resource = Some(Name::new(resource));
    }
    assert_eq!(edge(&game, id), (0.0, 2));
}

#[cfg(any())]
fn kupe_brings_the_palace_with_him() {
    let (mut game, id) = board("Maori");
    assert_eq!(edge(&game, id), (3.0, 1));
    let second = game.found_city_for(0, (16, 8), None);
    assert_eq!(edge(&game, second), (0.0, 0));
}

#[cfg(any())]
fn the_khmer_live_by_their_rivers_and_aqueducts() {
    let (mut game, id) = board("Khmer");
    assert_eq!(edge(&game, id), (0.0, 0));
    let aqueduct = install_test_district(&mut game, id, "aqueduct");
    assert_eq!(edge(&game, id), (0.0, 1));
    tile(&mut game, aqueduct).pillaged = true;
    assert_eq!(edge(&game, id), (0.0, 0));
    let holy_site = install_test_district(&mut game, id, "holy_site");
    assert_eq!(edge(&game, id), (0.0, 0));
    let across = game.nbrs(holy_site)[0];
    assert!(game.map.set_river_edge(holy_site, across, true));
    assert_eq!(edge(&game, id).0, 2.0);
}

#[cfg(any())]
fn india_is_glad_of_every_religion_with_a_follower() {
    let (mut game, id) = board("India");
    let city = game.cities.get_mut(&id).unwrap();
    city.pop = 4;
    city.atheist_pressure = 100.0;
    city.pressure.clear();
    assert_eq!(edge(&game, id), (0.0, 0));
    let city = game.cities.get_mut(&id).unwrap();
    city.pressure.insert("hinduism".into(), 100.0);
    city.pressure.insert("islam".into(), 100.0);
    city.pressure.insert("taoism".into(), 1.0);
    assert_eq!(edge(&game, id), (0.0, 2));
}

#[cfg(any())]
fn the_ottomans_please_the_cities_they_took() {
    let (mut game, id) = board("Ottomans");
    assert_eq!(edge(&game, id), (0.0, 0));
    game.cities.get_mut(&id).unwrap().original_owner = 1;
    assert_eq!(edge(&game, id), (0.0, 1));
}

#[cfg(any())]
fn indonesia_plays_by_the_sea() {
    let (mut game, id) = board("Indonesia");
    let complex = install_test_district(&mut game, id, "entertainment_complex");
    assert_eq!(edge(&game, id), (0.0, 0));
    let shore = game
        .nbrs(complex)
        .into_iter()
        .find(|&at| at != HOME)
        .unwrap();
    tile(&mut game, shore).terrain = crate::name!("coast");
    assert_eq!(edge(&game, id), (0.0, 1));
    tile(&mut game, shore).terrain = crate::name!("lake");
    assert_eq!(edge(&game, id), (0.0, 1), "a lake is a coast here");
}

#[cfg(any())]
fn only_lincoln_pleases_the_factory_towns() {
    let (mut game, id) = board("America");
    install_test_district(&mut game, id, "industrial_zone");
    assert_eq!(edge(&game, id), (0.0, 2));
    for (leader, amenities) in [
        ("LEADER_ABRAHAM_LINCOLN", 2),
        ("LEADER_T_ROOSEVELT", 0),
        ("LEADER_T_ROOSEVELT_ROUGHRIDER", 0),
    ] {
        let leaders = Arc::make_mut(&mut game.observed_leader_types);
        leaders.insert(0, leader.into());
        assert_eq!(edge(&game, id), (0.0, amenities), "{leader}");
    }
}

#[cfg(any())]
fn a_city_state_never_has_a_leaders_comforts() {
    let (mut game, id) = board("Maori");
    game.players[0].is_minor = true;
    assert_eq!(game.leader_amenities(&game.cities[&id]), 0.0);
}

#[cfg(any())]
fn a_new_follower_moves_the_luxury_split() {
    let (mut game, id) = board("India");
    let mut cities = vec![id];
    for at in [(12, 6), (18, 6), (6, 12), (12, 12), (18, 12)] {
        cities.push(game.found_city_for(0, at, None));
    }
    for id in &cities {
        game.cities.get_mut(id).unwrap().pop = 4;
    }
    let at = beside(&game, 0);
    tile(&mut game, at).resource = Some(crate::name!("silk"));
    tile(&mut game, at).improvement = Some(crate::name!("plantation"));
    let share = |game: &Game| game.luxury_amenity_allocations_uncached(0)[&cities[1]];
    assert_eq!(share(&game), 1);
    // Content now, it leaves the silk to the four that are not.
    let city = game.cities.get_mut(&cities[1]).unwrap();
    city.pressure.insert("hinduism".into(), 1_000.0);
    assert_eq!(share(&game), 0);
}

#[cfg(any())]
fn league_housing_uses_the_civilizations_starting_water_rules() {
    let (mut game, id) = board("Maya");
    assert!(game.has_full_opening_water(0, HOME));
    let initial = game
        .city_housing_sources_uncached(&game.cities[&id])
        .total();
    assert_eq!(initial, 3.0);
    for rules in [
        crate::setup::BaseRuleset::Bbg,
        crate::setup::BaseRuleset::CplPractice,
    ] {
        game.base_ruleset = rules;
        assert_eq!(
            game.city_housing_sources_uncached(&game.cities[&id])
                .total(),
            4.0
        );
    }
    let other = game.found_city_for(0, (11, 6), None);
    assert_eq!(
        game.city_housing_sources_uncached(&game.cities[&other])
            .total(),
        2.0
    );
    let coast = beside(&game, 0);
    game.players[0].civ = "Australia".into();
    assert!(!game.has_full_opening_water(0, HOME));
    tile(&mut game, coast).terrain = crate::name!("coast");
    assert!(game.has_full_opening_water(0, HOME));
    assert_eq!(
        game.city_housing_sources_uncached(&game.cities[&id])
            .total(),
        7.0
    );
    game.players[0].civ = "Rome".into();
    assert!(!game.has_full_opening_water(0, HOME));
    tile(&mut game, coast).terrain = crate::name!("lake");
    assert!(game.has_full_opening_water(0, HOME));
    assert!(!game.has_full_opening_water(0, coast));
}
