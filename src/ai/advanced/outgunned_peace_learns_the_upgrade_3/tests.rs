use super::*;

/// Two majors who have met, our city and theirs six tiles apart, two of our
/// Archers in our city (their upgrade is the Crossbowman, at Machinery),
/// inside the window, at equal military power, the rival's public count
/// `lead` technologies ahead of ours. Returns the game.
fn neighbours(lead: usize) -> Option<Game> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let ours = game.player_city_ids(0)[0];
    let home = game.cities[&ours].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| game.wdist(**pos, home) == 6 && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let site = *sites.first()?;
    game.place_city(1, site, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.spawn_test_unit("archer", 0, home);
    game.spawn_test_unit("archer", 0, home);
    game.turn = game.standard_duration(OUTGUNNED_UPGRADE_FROM) + 5;
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 100.0);
    techs(&mut game, 0, 20);
    techs(&mut game, 1, 20 + lead);
    Some(game)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn techs(game: &mut Game, pid: usize, count: usize) {
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(pid)
        .or_default()
        .techs = Some(count);
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}
