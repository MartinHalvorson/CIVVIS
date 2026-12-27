use crate::game::Game;
use crate::rng::Rng;

/// Every tile's length from one walk is the length of its own search, on
/// boards with water, mountains, borders, wars and units in the way.
#[test]
fn one_walk_measures_what_a_search_for_each_tile_does() {
    let mut rng = Rng::new(20_261_226);
    let (mut asked, mut far, mut none, mut shut, mut longer) = (0, 0, 0, 0, 0);
    for seed in 0..12u64 {
        let mut game = Game::new_full(3, 36, 22, 9_100 + seed, 250, 2, false);
        let land: Vec<_> = game
            .map
            .tiles
            .values()
            .as_slice()
            .iter()
            .filter(|tile| !game.rules.terrains[&tile.terrain].water)
            .map(|tile| tile.pos)
            .collect();
        for owner in 0..3 {
            for _ in 0..2 {
                let pos = land[rng.randint(0, land.len() as i32 - 1) as usize];
                if game
                    .map
                    .get(pos)
                    .is_some_and(|tile| tile.owner_city.is_none())
                {
                    game.found_city_for(owner, pos, None);
                }
            }
        }
        if seed % 3 == 0 {
            game.at_war.insert((0, 1));
        }
        let mut walkers = Vec::new();
        for (kind, owner) in [
            ("rock_band", 0),
            ("warrior", 0),
            ("settler", 1),
            ("rock_band", 2),
        ] {
            let pos = land[rng.randint(0, land.len() as i32 - 1) as usize];
            walkers.push(game.spawn_test_unit(kind, owner, pos));
            // Somebody beside it, so that some first steps are taken.
            if let Some(&beside) = game.map.neighbors(pos).first() {
                game.spawn_test_unit("warrior", (owner + 1) % 3, beside);
            }
        }
        let tiles: Vec<_> = game.map.tiles.keys().copied().collect();
        for uid in walkers {
            let lengths = game.route_lengths(uid);
            for &to in &tiles {
                let searched = game.route_distance(uid, to, 0);
                let fewest = lengths.to(&game, to);
                assert!(
                    fewest.is_some() == searched.is_some() && fewest <= searched,
                    "board {seed}, unit {uid} from {:?} to {to:?}: {fewest:?} {searched:?}",
                    game.units[&uid].pos
                );
                longer += usize::from(fewest < searched);
                asked += 1;
                far += usize::from(searched.is_some_and(|steps| steps > 8));
                none += usize::from(searched.is_none());
                shut += usize::from(
                    searched.is_none()
                        && game
                            .map
                            .get(to)
                            .is_some_and(|tile| tile.owner_city.is_some()),
                );
            }
        }
    }
    // The boards have something to say.
    assert!(longer > 100, "the quickest road is not always the shortest");
    assert!(asked > 30_000 && far > 1_000 && none > 1_000 && shut > 20);
}
