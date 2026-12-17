use super::*;

/// A coastal seat with one city, its starting units gone, at the gene's
/// first turn.
fn coast() -> Game {
    let mut refusals = Vec::new();
    for seed in 0..60u64 {
        let mut game = Game::new_full(2, 40, 24, 913_500 + seed, 250, 0, false);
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
        let Some(home) = land.iter().copied().find(|pos| {
            game.nbrs(*pos).into_iter().any(|next| {
                game.map
                    .get(next)
                    .is_some_and(|tile| game.rules.is_water(tile))
            })
        }) else {
            refusals.push(format!("{seed}: no coastal site"));
            continue;
        };
        game.place_city(0, home, None);
        game.turn = game.standard_duration(STATUE_ROAD_FROM_STANDARD);
        if !BasicAi::empire_is_coastal(&game, 0) {
            refusals.push(format!("{seed}: home is not coastal"));
            continue;
        }
        return game;
    }
    panic!("fixture: no seed gave a coastal seat: {refusals:?}");
}

/// A seat aiming at `target` with the Statue genes the live genome carries,
/// and this gene when `gene`.
fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_diplo_seat_statue_harbor_2();
    ai.enable_science_seat_builds_the_statue();
    ai.enable_culture_and_religion_build_the_statue();
    if gene {
        ai.enable_statue_road_takes_celestial_navigation();
    }
    ai
}
