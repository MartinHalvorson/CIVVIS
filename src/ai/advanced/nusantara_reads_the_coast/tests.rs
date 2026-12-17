use super::*;

/// A one-city Indonesia with its capital founded; the Campus candidate is
/// the first owned non-centre plot, its neighbours rewritten as told.
fn indonesia(coast_neighbours: usize) -> (Game, Pos) {
    let mut game = Game::new_full(1, 24, 16, 936_221, 200, 0, false);
    game.players[0].civ = "Indonesia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = game.player_city_ids(0)[0];
    let center = game.cities[&cid].pos;
    let site = game
        .nbrs(center)
        .into_iter()
        .find(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| tile.owner_city == Some(cid))
        })
        .expect("the capital owns a neighbour");
    let neighbours: Vec<Pos> = game
        .nbrs(site)
        .into_iter()
        .filter(|pos| *pos != center)
        .collect();
    for (index, pos) in neighbours.into_iter().enumerate() {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = if index < coast_neighbours {
            crate::name!("coast")
        } else {
            crate::name!("grassland")
        };
        tile.feature = None;
        tile.hills = false;
    }
    (game, site)
}
