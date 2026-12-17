use super::*;

/// A founded Religion seat with a Missionary at home and one met rival city
/// on a road 10-16 tiles away, the rival's other four cities unseen (the
/// host's public count is five) and fog left beside the known one. The known
/// city is a target: nothing follows our faith there yet.
fn owed_city() -> (Game, u32, Pos) {
    let mut refusals = Vec::new();
    for seed in 0..80u64 {
        let mut game = Game::new_full(2, 40, 24, 912_700 + seed, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.current = 0;
        let mut land: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
            })
            .map(|(pos, _)| *pos)
            .collect();
        land.sort();
        let Some(home) = land.first().copied() else {
            continue;
        };
        let home_city = game.place_city(0, home, None);
        let missionary = spreader(&mut game, home, 3);
        let Some(site) = land.iter().copied().find(|pos| {
            (10..=16).contains(&game.wdist(*pos, home))
                && game.route_step(missionary, *pos, 1).is_some()
        }) else {
            refusals.push(format!("{seed}: no rival site on a road from home"));
            continue;
        };
        let rival_city = game.place_city(1, site, None);
        {
            let city = game.cities.get_mut(&home_city).unwrap();
            city.atheist_pressure = 0.0;
            city.pressure.clear();
            city.pressure.insert("Buddhism".to_string(), 100.0);
        }
        {
            let city = game.cities.get_mut(&rival_city).unwrap();
            city.pressure.clear();
            city.atheist_pressure = 150.0;
        }
        game.players[0].religion = Some("Buddhism".to_string());
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
            .entry(1)
            .or_default()
            .city_count = Some(5);
        let every: Vec<Pos> = game.map.tiles.keys().copied().collect();
        game.players[0].explored.extend(every);
        let fog: Vec<Pos> = game
            .wdisk(site, 3)
            .into_iter()
            .filter(|pos| *pos != site)
            .collect();
        let dry_fog = fog
            .iter()
            .filter(|pos| {
                game.map
                    .get(**pos)
                    .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
            })
            .count();
        if dry_fog < 3 {
            refusals.push(format!("{seed}: {dry_fog} dry tiles beside the rival city"));
            continue;
        }
        for pos in fog {
            game.players[0].explored.remove(&pos);
        }
        game.turn = 90;
        return (game, missionary, site);
    }
    panic!("fixture: no seed gave a founder a road to a rival city: {refusals:?}");
}

/// A healthy Missionary of our faith with `charges` charges.
fn spreader(game: &mut Game, pos: Pos, charges: i32) -> u32 {
    let uid = game.spawn_test_unit("missionary", 0, pos);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.religion = Some("Buddhism".to_string());
    unit.charges = charges;
    unit.hp = 100;
    uid
}

/// A Religion seat with `religion-seat-charts-the-rivals` on, and this gene
/// and `religion-seat-seeks-the-unseen-rival` as given.
fn seat(gene: bool, seekers: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_charts_the_rivals();
    if seekers {
        ai.enable_religion_seat_seeks_the_unseen_rival();
    }
    if gene {}
    ai
}
