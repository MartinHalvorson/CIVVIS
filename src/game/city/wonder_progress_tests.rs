//! A city's wonder work belongs to the city and the wonder, not to the plot it
//! was placed on. The host's production menu reports one progress per wonder
//! type; the engine kept work under `wonder:<name>:<plot>`, so a wonder
//! re-placed on another plot started from nothing (`gene_screen` seed
//! 2026121596020: a Statue of Liberty with 421 of 620 in, whose plot lost its
//! land neighbour to the sea at t151, restarted beside it from zero and the
//! seat lost on 16 Diplomatic Victory points at t162).
use super::*;

/// Seat 0's capital with every tech and civic, and a wonder it can place on
/// two plots.
fn two_plot_wonder(seed: u64) -> Option<(Game, u32, Name, Pos, Pos)> {
    let mut game = Game::new_full(2, 24, 16, seed, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    let city = game.player_city_ids(0)[0];
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    game.players[0].techs.extend(techs);
    game.players[0].civics.extend(civics);
    let mut wonders: Vec<Name> = game.rules.wonders.keys().copied().collect();
    wonders.sort();
    for wonder in wonders {
        let mut sites = game.wonder_sites(city, wonder.as_str());
        sites.sort();
        let fits = |pos: Pos| game.can_produce(0, city, &Item::Wonder { wonder, pos });
        if sites.len() >= 2 && fits(sites[0]) && fits(sites[1]) {
            return Some((game, city, wonder, sites[0], sites[1]));
        }
    }
    None
}

fn saved_for(game: &Game, city: u32, wonder: Name) -> f64 {
    let prefix = format!("wonder:{wonder}:");
    game.cities[&city]
        .production_progress
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(_, work)| *work)
        .sum()
}

#[test]
fn a_wonder_placed_on_another_plot_keeps_its_work() {
    let (mut game, city, wonder, first, second) = (31_000..31_040)
        .find_map(two_plot_wonder)
        .expect("fixture: some seed offers a wonder on two plots");
    let on = |pos: Pos| Item::Wonder { wonder, pos };
    let produce = |game: &mut Game, item: Item| {
        game.apply(0, &Action::Produce { city, item })
            .expect("fixture: the item is legal");
    };

    produce(&mut game, on(first));
    game.cities.get_mut(&city).unwrap().production = 300.0;
    assert_eq!(game.item_invested_production(city, &on(second)), 300.0);

    // A live board may place the head on another plot than it first thought.
    // The work moves with it.
    game.free_wonder_ground(first);
    produce(&mut game, on(second));
    assert_eq!(game.cities[&city].production, 300.0);
    assert_eq!(
        saved_for(&game, city, wonder),
        0.0,
        "nothing is left behind"
    );

    // Paused for a building, it is saved once, and any plot resumes it.
    let building = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Building { .. }))
        .expect("fixture: a building is on offer");
    produce(&mut game, building.clone());
    assert_eq!(game.cities[&city].production, 0.0);
    assert_eq!(saved_for(&game, city, wonder), 300.0);
    assert_eq!(game.item_invested_production(city, &on(first)), 300.0);
    assert_eq!(game.item_invested_production(city, &on(second)), 300.0);
    assert_eq!(game.item_invested_production(city, &building), 0.0);
    game.free_wonder_ground(second);
    produce(&mut game, on(first));
    assert_eq!(game.cities[&city].production, 300.0);
    assert_eq!(saved_for(&game, city, wonder), 0.0);

    // A pause banks the head's work under its own plot, without doubling it.
    assert!(game.pause_city_production(city));
    assert_eq!(saved_for(&game, city, wonder), 300.0);
    assert_eq!(game.item_invested_production(city, &on(second)), 300.0);
}

/// Work saved for other items is still keyed exactly: a building's work does
/// not follow another building, and a wonder's does not follow another wonder.
#[test]
fn other_work_stays_with_its_own_item() {
    let (mut game, city, wonder, first, _) = (31_002..31_040)
        .find_map(two_plot_wonder)
        .expect("fixture: some seed offers a wonder on two plots");
    let other = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder: w, .. } if *w != wonder))
        .expect("fixture: a second wonder is on offer");
    game.apply(
        0,
        &Action::Produce {
            city,
            item: Item::Wonder { wonder, pos: first },
        },
    )
    .unwrap();
    game.cities.get_mut(&city).unwrap().production = 120.0;
    game.apply(
        0,
        &Action::Produce {
            city,
            item: other.clone(),
        },
    )
    .unwrap();
    assert_eq!(
        game.cities[&city].production, 0.0,
        "another wonder starts afresh"
    );
    assert_eq!(saved_for(&game, city, wonder), 120.0);
    assert_eq!(game.item_invested_production(city, &other), 0.0);
}

/// A name put together on the stack is the one the row was written under, however long.
#[test]
fn a_name_for_a_look_up_is_the_one_written_out() {
    let long = "x".repeat(100);
    for (head, tail) in [("unit:", "settler"), ("", ""), ("unit:", long.as_str())] {
        assert_eq!(
            with_joined([head, tail], str::to_string),
            format!("{head}{tail}")
        );
    }
    let name = Name::new("industrial_zone");
    let pos = (-3, 12);
    let items = [
        Item::Formation {
            unit: name,
            formation: 2,
        },
        Item::Unit { unit: name },
        Item::Building { building: name },
        Item::District {
            district: name,
            pos,
        },
        Item::Wonder { wonder: name, pos },
        Item::Repair { repair: name, pos },
        Item::Project { project: name },
        Item::Product { product: name },
    ];
    for item in items {
        let row = Game::item_progress_key(&item);
        assert_eq!(Game::with_item_progress_key(&item, str::to_string), row);
    }
}

/// Rows of other works, and of a Wonder whose name only begins alike, are nobody else's.
#[test]
fn saved_work_is_found_among_the_other_rows() {
    let mut game = Game::new_full(2, 24, 16, 5, 200, 0, false);
    let settler = game.player_unit_ids(0)[0];
    let site = game.units[&settler].pos;
    game.found_city_for(0, site, None);
    let cid = game.player_city_ids(0)[0];
    let on = |wonder: &str, pos: Pos| Item::Wonder {
        wonder: Name::new(wonder),
        pos,
    };
    let hut = Item::Unit {
        unit: Name::new("settler"),
    };
    let quarter = |x: i32| Item::District {
        district: Name::new("campus"),
        pos: (x, 4),
    };
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.production_progress.clear();
    for item in [on("oracle", (3, 4)), hut.clone(), quarter(3)] {
        assert_eq!(Game::saved_item_progress(city, &item), 0.0);
    }
    assert!(!Game::wonder_is_begun_at(city, Name::new("oracle"), (3, 4)));
    for (item, work) in [
        (on("oracle", (3, 4)), 10.0),
        (on("oracle", (5, 6)), 20.5),
        (on("oracle_of_old", (3, 4)), 400.0),
        (hut.clone(), 7.0),
        (quarter(3), 9.0),
    ] {
        let row = Game::item_progress_key(&item);
        city.production_progress.insert(row, work);
    }
    let saved = |item: &Item| Game::saved_item_progress(city, item);
    // Any plot's work is the Wonder's; a district's is that plot's alone.
    assert_eq!(saved(&on("oracle", (9, 9))), 30.5);
    assert_eq!(saved(&on("oracle_of_old", (9, 9))), 400.0);
    assert_eq!(saved(&on("petra", (3, 4))), 0.0);
    assert_eq!(saved(&hut), 7.0);
    assert_eq!((saved(&quarter(3)), saved(&quarter(4))), (9.0, 0.0));
    let begun = |wonder: &str, pos| Game::wonder_is_begun_at(city, Name::new(wonder), pos);
    assert!(begun("oracle", (3, 4)) && begun("oracle", (5, 6)));
    assert!(!begun("oracle", (3, 6)) && !begun("petra", (3, 4)));
}
