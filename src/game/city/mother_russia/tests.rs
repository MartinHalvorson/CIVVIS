use super::*;

/// Player 0 plays `civ` on a map of one flat, dry `terrain`, with no units.
fn board(civ: &str, terrain: &str) -> Game {
    let mut g = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = Name::new(terrain);
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Rome".to_string();
    g
}

fn food_production_faith(yields: Yields) -> (f64, f64, f64) {
    (yields.food, yields.production, yields.faith)
}

/// Live 2026-12-23: bare Tundra 1/0/0 and ours 1/1/1, Tundra Hills 1/1/0 and
/// ours 1/2/1. Other ground, other civilizations and land nobody owns pay
/// what they always paid.
#[cfg(any())]
fn tundra_pays_russia_a_faith_and_a_production() {
    let center = (12, 12);
    let read = |civ: &str, terrain: &str, hills: bool| {
        let mut g = board(civ, terrain);
        g.place_city(0, center, None);
        let near = g.nbrs(center)[0];
        g.map.tiles.get_mut(&near).unwrap().hills = hills;
        food_production_faith(g.modeled_tile_yields(near))
    };
    assert_eq!(read("Russia", "tundra", false), (1.0, 1.0, 1.0));
    assert_eq!(read("Russia", "tundra", true), (1.0, 2.0, 1.0));
    assert_eq!(read("Rome", "tundra", false), (1.0, 0.0, 0.0));
    assert_eq!(
        read("Russia", "grassland", false),
        read("Rome", "grassland", false)
    );
    let mut g = board("Russia", "tundra");
    g.place_city(0, center, None);
    assert_eq!(
        food_production_faith(g.modeled_tile_yields((30, 12))),
        (1.0, 0.0, 0.0),
        "unowned"
    );
}

/// The City Center's bonus comes on top of its minimum: 2/2/1 on flat Tundra,
/// where Rome has 2/1/0. The city's own yields read the same plots: a point of
/// each from the center and one from the tile its citizen works.
#[cfg(any())]
fn the_center_is_paid_on_top_of_its_minimum() {
    let read = |civ: &str| {
        let mut g = board(civ, "tundra");
        let cid = g.place_city(0, (12, 12), None);
        assert_eq!(g.cities[&cid].pop, 1);
        (g.modeled_tile_yields((12, 12)), g.city_yields(cid))
    };
    let (center, russia) = read("Russia");
    assert_eq!(food_production_faith(center), (2.0, 2.0, 1.0));
    let (_, rome) = read("Rome");
    assert_eq!(russia.faith - rome.faith, 2.0);
    assert_eq!(russia.production - rome.production, 2.0);
    assert_eq!(russia.food, rome.food);
}

/// Eleven tiles beside the center: the first ring and the five cheapest of the
/// second, a resource first. A first-ring tile a neighbour holds is made up
/// from the second ring. Rome opens on its first ring alone.
#[cfg(any())]
fn a_new_russian_city_opens_with_eleven_tiles() {
    let center = (12, 12);
    let ring = |g: &Game, cid: u32, n: i32| {
        g.cities[&cid]
            .owned_tiles
            .iter()
            .filter(|&&pos| g.wdist(pos, center) == n)
            .count()
    };
    let mut g = board("Russia", "plains");
    let deer = *g
        .map
        .disk(center, 2)
        .iter()
        .filter(|&&pos| g.wdist(pos, center) == 2)
        .max()
        .unwrap();
    g.map.tiles.get_mut(&deer).unwrap().resource = Some(crate::name!("deer"));
    let taken = {
        let mut crowded = g.clone();
        let near = crowded.nbrs(center)[0];
        crowded.map.tiles.get_mut(&near).unwrap().owner_city = Some(9_999);
        let cid = crowded.place_city(0, center, None);
        (ring(&crowded, cid, 1), ring(&crowded, cid, 2))
    };
    assert_eq!(taken, (5, 6));
    let cid = g.place_city(0, center, None);
    assert_eq!((ring(&g, cid, 1), ring(&g, cid, 2)), (6, 5));
    assert!(g.cities[&cid].owned_tiles.contains(&deer), "resource first");
    for pos in &g.cities[&cid].owned_tiles {
        assert_eq!(g.map.tiles[pos].owner_city, Some(cid));
    }
    let mut rome = board("Rome", "plains");
    let cid = rome.place_city(0, center, None);
    assert_eq!((ring(&rome, cid, 1), ring(&rome, cid, 2)), (6, 0));
}
