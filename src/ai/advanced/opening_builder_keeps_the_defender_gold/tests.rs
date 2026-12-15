use super::*;

/// Two majors who have met: our founded capital (population 3), unwalled,
/// with every unit removed, the rival's city 9-12 tiles off at 2.5 times our
/// power and a Warrior of theirs seven tiles from the capital, everything
/// within nine tiles in sight, bare Grassland around the capital; no Builder
/// afield and work for one. Returns
/// the game and the capital. (The `watched-capital-keeps-its-defender-gold`
/// fixture.)
fn watched() -> Option<(Game, u32)> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (9..=12).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, *sites.first()?, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 3;
    city.queue.clear();
    game.turn = 20;
    game.players[0].gold_per_turn = 0.0;
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    // Bare Grassland around the capital: a Farm's work for a Builder.
    for pos in game.wdisk(home, 3) {
        if pos == home {
            continue;
        }
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
    }
    let power = Arc::make_mut(&mut game.observed_military_power);
    power.insert(0, 100.0);
    power.insert(1, 250.0);
    let mut ground: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| game.wdist(**pos, home) == 7 && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    ground.sort();
    game.spawn_unit("warrior", 1, *ground.first()?);
    Some((game, capital))
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_gold_buys_the_opening_builder();
    ai.enable_watched_capital_keeps_its_defender_gold();
    if gene {
        ai.enable_opening_builder_keeps_the_defender_gold();
    }
    ai
}

fn builders(game: &Game) -> usize {
    game.player_unit_ids(0)
        .into_iter()
        .filter(|uid| game.units[uid].kind == "builder")
        .count()
}

/// (Gold above the floor, the Builder's price, the defender reserve) for the
/// armed seat on `game`.
fn prices(ai: &mut AdvancedAi, game: &Game, capital: u32) -> (f64, f64, f64) {
    ai.remember_capital_watch_sightings(game, 0);
    let floor = ai.purchase_upkeep_floor(game, 0, 0.0);
    let builder = game
        .unit_purchase_cost(0, capital, "builder", "gold")
        .expect("fixture: the capital sells a Builder");
    (floor, builder, ai.watched_capital_defender_reserve(game, 0))
}

#[cfg(any())]
fn opening_builder_keeps_the_defender_gold_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "opening-builder-keeps-the-defender-gold",
        |ai| ai.opening_builder_keeps_the_defender_gold,
    );
}

/// The Niani case: the bank covers the Builder but not the Builder and the
/// defender reserve. Off, the Builder is bought; on, the Gold stays and the
/// hold is journalled.
#[cfg(any())]
fn the_watched_capital_keeps_its_defender_gold_from_the_builder() {
    let Some((mut game, capital)) = watched() else {
        panic!("fixture: a watched capital");
    };
    let mut probe = seat(true);
    let (floor, builder, reserve) = prices(&mut probe, &game, capital);
    assert!(
        reserve > 0.0,
        "fixture: the watch reads and a defender is missing"
    );
    game.players[0].gold = floor + builder + reserve - 1.0;

    let mut off = seat(false);
    off.remember_capital_watch_sightings(&game, 0);
    let mut bought = game.clone();
    let plan = off.assess(&bought, 0);
    assert!(off.opening_builder_purchase(&mut bought, 0, &plan));
    assert_eq!(builders(&bought), 1, "off: the Builder is bought");

    let mut on = seat(true);
    on.base.journal = crate::reasoning::Journal::recording();
    on.remember_capital_watch_sightings(&game, 0);
    let mut kept = game.clone();
    let plan = on.assess(&kept, 0);
    assert!(!on.opening_builder_purchase(&mut kept, 0, &plan));
    assert_eq!(builders(&kept), 0, "on: no Builder");
    assert_eq!(
        kept.players[0].gold, game.players[0].gold,
        "on: the Gold stays"
    );
    assert!(
        on.base
            .journal
            .since(0)
            .thoughts
            .iter()
            .any(|thought| thought.headline
                == "The opening Builder waits for the capital's defender Gold"),
        "the hold is journalled"
    );

    // A bank that covers both buys the Builder with the gene on.
    let mut rich = game.clone();
    rich.players[0].gold = floor + builder + reserve + 1.0;
    let plan = on.assess(&rich, 0);
    assert!(on.opening_builder_purchase(&mut rich, 0, &plan));
    assert_eq!(builders(&rich), 1);
}

/// With no watch (no rival soldier seen near the capital) there is no reserve
/// and the gene buys exactly as the stock purchase does.
#[cfg(any())]
fn without_the_watch_the_builder_is_bought_as_before() {
    let Some((mut game, capital)) = watched() else {
        panic!("fixture: a watched capital");
    };
    for uid in game.player_unit_ids(1) {
        game.remove_unit(uid);
    }
    let mut on = seat(true);
    let (floor, builder, reserve) = prices(&mut on, &game, capital);
    assert_eq!(reserve, 0.0, "no soldier seen: no reserve");
    game.players[0].gold = floor + builder + 1.0;
    let plan = on.assess(&game, 0);
    assert!(on.opening_builder_purchase(&mut game, 0, &plan));
    assert_eq!(builders(&game), 1);
}
