//! The Golden and Heroic halves of four Dedications, one test per shipped
//! `COMMEMORATION_*_GA_*` row, and the ages that do not pay them.
use super::*;

fn board() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 912_447, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    (game, city)
}

/// The same board with `dedication` held in `age`.
fn dedicated(game: &Game, dedication: &str, age: &str) -> Game {
    let mut game = game.clone();
    game.players[0].age = age.to_string();
    game.players[0].dedications = BTreeSet::from([dedication.to_string()]);
    game
}

/// Everything `read` answers with the Dedication in each age, and with another
/// Dedication in a Golden Age.
fn paid_only_in(game: &Game, dedication: &str, read: impl Fn(&Game) -> f64, extra: f64) {
    let plain = read(game);
    for (age, expected) in [
        ("golden", plain + extra),
        ("heroic", plain + extra),
        ("normal", plain),
        ("dark", plain),
    ] {
        let value = read(&dedicated(game, dedication, age));
        assert!(
            (value - expected).abs() < 1e-9,
            "{dedication} in a {age} age: {value}, not {expected}"
        );
    }
    let other = dedicated(game, "bodyguard_of_lies", "golden");
    assert!((read(&other) - plain).abs() < 1e-9);
}

/// `COMMEMORATION_EXPLORATION_GA_SEA_MOVEMENT` 2 and
/// `COMMEMORATION_EXPLORATION_GA_EMBARKED_MOVEMENT` 2.
#[cfg(any())]
fn hic_sunt_dracones_moves_ships_and_embarked_units_two_farther() {
    let (mut game, city) = board();
    let home = game.cities[&city].pos;
    let water = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| *pos != home && game.unit_ids_at(*pos).is_empty())
        .unwrap();
    let tile = game.map.tiles.get_mut(&water).unwrap();
    tile.terrain = crate::name!("coast");
    tile.feature = None;
    tile.hills = false;
    tile.resource = None;
    let galley = game.spawn_test_unit("galley", 0, water);
    let warrior = game.spawn_test_unit("warrior", 0, home);
    let rival = game.spawn_test_unit("galley", 1, water);
    let moves = |uid: u32, pos: Pos| move |game: &Game| game.unit_base_max_moves_at(uid, pos);
    paid_only_in(&game, "hic_sunt_dracones", moves(galley, water), 2.0);
    // An embarked unit has the 2 once, not once per row.
    paid_only_in(&game, "hic_sunt_dracones", moves(warrior, water), 2.0);
    paid_only_in(&game, "hic_sunt_dracones", moves(warrior, home), 0.0);
    paid_only_in(&game, "hic_sunt_dracones", moves(rival, water), 0.0);
}

/// `COMMEMORATION_TOURISM_GA_WONDERS`: ScalingFactor 150 in a city that meets
/// `REQUIRES_CITY_HAS_GOVERNOR`.
#[cfg(any())]
fn wish_you_were_here_raises_wonders_only_beside_an_established_governor() {
    let (mut game, city) = board();
    let site = game.nbrs(game.cities[&city].pos)[0];
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("oracle"), site);
    let tourism = |game: &Game| game.tourism_per_turn_model(0);
    let plain = tourism(&game);
    assert!(plain > 0.0);
    paid_only_in(&game, "wish_you_were_here", tourism, 0.0);
    game.turn = 50;
    let governor = |assigned_turn| GovernorState {
        city: Some(city),
        assigned_turn,
        disabled_until: 0,
        promotions: BTreeSet::new(),
    };
    game.players[0]
        .governor_roster
        .insert("victor".into(), governor(50));
    game.sync_governor_cities(0);
    assert!(!game.governor_established(0, "victor"));
    paid_only_in(&game, "wish_you_were_here", tourism, 0.0);
    game.players[0]
        .governor_roster
        .insert("victor".into(), governor(0));
    game.sync_governor_cities(0);
    assert!(game.governor_established(0, "victor"));
    assert_eq!(tourism(&game), plain);
    paid_only_in(&game, "wish_you_were_here", tourism, plain * 0.5);
}

/// `COMMEMORATION_TOURISM_GA_NATIONAL_PARKS`, Amount 100, with no Governor.
#[cfg(any())]
fn wish_you_were_here_doubles_national_parks() {
    let (mut game, city) = board();
    let home = game.cities[&city].pos;
    let park = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != home)
        .unwrap();
    for pos in game.nbrs(park).into_iter().chain([park]) {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = (pos != park && pos != home).then(|| crate::name!("forest"));
        tile.resource = None;
        tile.hills = false;
    }
    let tourism = |game: &Game| game.tourism_per_turn_model(0);
    assert_eq!(tourism(&game), 0.0);
    game.map.tiles.get_mut(&park).unwrap().improvement = Some(crate::name!("national_park"));
    let plain = tourism(&game);
    assert!(plain > 0.0);
    paid_only_in(&game, "wish_you_were_here", tourism, plain);
}

fn source(game: &mut Game, city: u32, resource: &str) {
    let home = game.cities[&city].pos;
    for pos in game.cities[&city].owned_tiles.clone() {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.resource = None;
        tile.improvement = None;
    }
    let mine = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != home)
        .unwrap();
    let tile = game.map.tiles.get_mut(&mine).unwrap();
    tile.resource = Some(Name::new(resource));
    tile.improvement = Some(crate::name!("mine"));
    tile.pillaged = false;
}

/// The rate asked alone and asked in a batch, which are two pieces of code.
fn rate(game: &Game, resource: &str) -> f64 {
    let alone = game.strategic_resource_rate(0, resource);
    let asked = [Name::new(resource), crate::name!("horses")];
    let batch = game.modeled_strategic_resource_rates_batch(0, &asked);
    assert_eq!(batch[0].1, alone, "{resource} asked with another");
    alone
}

/// `COMMEMORATION_AERONAUTICAL_GA_ALUMINUM` 2 a mine,
/// `COMMEMORATION_AUTOMATON_GA_FREE_URANIUM` 3 a turn and
/// `COMMEMORATION_AUTOMATON_GA_URANIUM_MINES` 1 a mine.
#[cfg(any())]
fn late_golden_ages_accumulate_aluminum_and_uranium() {
    let (mut game, city) = board();
    game.players[0].techs = game.rules.techs.keys().copied().collect();
    source(&mut game, city, "aluminum");
    paid_only_in(&game, "sky_and_stars", |g| rate(g, "aluminum"), 2.0);
    paid_only_in(&game, "automaton_warfare", |g| rate(g, "aluminum"), 0.0);
    // No Uranium mine: the free 3 alone.
    paid_only_in(&game, "automaton_warfare", |g| rate(g, "uranium"), 3.0);
    source(&mut game, city, "uranium");
    paid_only_in(&game, "automaton_warfare", |g| rate(g, "uranium"), 4.0);
    paid_only_in(&game, "sky_and_stars", |g| rate(g, "uranium"), 0.0);
    // No Aluminum mine: Sky and Stars has nothing to add to.
    paid_only_in(&game, "sky_and_stars", |g| rate(g, "aluminum"), 0.0);
}

/// `COMMEMORATION_AERONAUTICAL_GA_AIR`, Amount 100, for air units.
#[cfg(any())]
fn sky_and_stars_doubles_the_experience_of_air_units() {
    let (mut game, city) = board();
    let home = game.cities[&city].pos;
    let fighter = game.spawn_test_unit("fighter", 0, home);
    let warrior = game.spawn_test_unit("warrior", 0, home);
    let xp = |uid: u32| move |game: &Game| game.modified_xp(uid, 10.0) as f64;
    assert_eq!(xp(fighter)(&game), 10.0);
    paid_only_in(&game, "sky_and_stars", xp(fighter), 10.0);
    paid_only_in(&game, "sky_and_stars", xp(warrior), 0.0);
}

/// `COMMEMORATION_AUTOMATON_GA_FREE_GDR`: one in the Capital when the age is
/// dedicated. No shipped row makes the robot cheaper to build.
#[cfg(any())]
fn automaton_warfare_gives_a_robot_in_the_capital_and_no_production() {
    let (mut game, city) = board();
    game.world_era = 7;
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let robots = |game: &Game| -> Vec<Pos> {
        game.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "giant_death_robot")
            .map(|unit| unit.pos)
            .collect()
    };
    let choose = |game: &mut Game, age: &str| {
        game.players[0].age = age.to_string();
        game.players[0].dedications.clear();
        game.players[0].dedication_choices = 1;
        game.do_choose_dedication(0, "automaton_warfare").unwrap();
    };
    let mut normal = game.clone();
    choose(&mut normal, "normal");
    assert!(robots(&normal).is_empty());
    let uranium = game.strategic_stockpile(0, crate::name!("uranium"));
    choose(&mut game, "golden");
    assert_eq!(robots(&game), [game.cities[&city].pos]);
    assert_eq!(
        game.strategic_stockpile(0, crate::name!("uranium")),
        uranium
    );
    // A second Golden Age that dedicates to it again gives a second one.
    choose(&mut game, "heroic");
    assert_eq!(robots(&game).len(), 2);

    let item = Item::Unit {
        unit: crate::name!("giant_death_robot"),
    };
    paid_only_in(
        &game,
        "automaton_warfare",
        |game| game.item_prod_mult(0, city, Some(&item)),
        0.0,
    );
}
