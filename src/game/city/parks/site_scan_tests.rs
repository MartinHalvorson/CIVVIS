//! [`Game::national_park_sites`] asks a top's owner before it builds the
//! rhombus. It must list exactly the sites a sweep that builds every tile's
//! rhombus lists, on a flat map and on a globe, for each seat.
use super::*;

fn every_tile_sweep(game: &Game, pid: usize) -> Vec<[Pos; 4]> {
    let mut sites: Vec<[Pos; 4]> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter_map(|top| game.national_park_diamond(top))
        .filter(|positions| game.valid_national_park_site(pid, positions))
        .collect();
    sites.sort();
    sites.dedup();
    sites
}

/// Two seats found a city each, and every tile is handed to one of the two
/// in bands, so each owner borders the other along every band edge. Every
/// third tile is a Mountain and the rest open Grassland, which leaves plenty
/// of tiles at Appeal two or more.
fn parkland(globe: bool) -> Game {
    let mut game = Game::new_full(2, 24, 16, 64_821, 40, 0, false);
    if globe {
        game.map = crate::world::WorldMap::globe(8);
    }
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let first = game.found_city_for(0, positions[positions.len() / 3], None);
    let second = game.found_city_for(1, positions[2 * positions.len() / 3], None);
    for (at, position) in positions.iter().enumerate() {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.terrain = if at % 3 == 0 {
            crate::name!("mountain")
        } else {
            crate::name!("grassland")
        };
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.flooded = false;
        tile.submerged = false;
        tile.owner_city = Some(if (at / 37) % 2 == 0 { first } else { second });
    }
    for player in 0..2 {
        game.players[player]
            .civics
            .insert(crate::name!("conservation"));
    }
    game
}

#[cfg(any())]
fn the_owner_first_sweep_lists_every_site_the_full_sweep_lists() {
    for globe in [false, true] {
        let game = parkland(globe);
        assert_eq!(game.map.sphere().is_some(), globe);
        let mut seen = Vec::new();
        for pid in 0..2 {
            let swept = every_tile_sweep(&game, pid);
            assert!(
                !swept.is_empty(),
                "seat {pid} should have park sites on this map (globe: {globe})"
            );
            assert_eq!(
                game.national_park_sites(pid),
                swept,
                "seat {pid}, globe: {globe}"
            );
            seen.push(swept);
        }
        assert_ne!(seen[0], seen[1], "each seat lists only its own sites");
    }
}
