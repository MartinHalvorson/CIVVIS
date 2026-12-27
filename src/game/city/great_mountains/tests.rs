use super::*;

/// A one-citizen city of `civ` on bare Desert, where the only plot worth
/// a citizen is the Mountain beside the centre.
fn beside_a_mountain(civ: &str) -> (Game, u32, Pos) {
    let mut g = Game::new_full(1, 40, 24, 86_941, 100, 0, false);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("desert");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    let home = (8, 12);
    let mountain = g.nbrs(home)[0];
    g.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    let id = g.found_city_for(0, home, None);
    assert_eq!(g.map.tiles[&mountain].owner_city, Some(id));
    (g, id, mountain)
}

/// Pachacuti's games of 2026-12-22: 2 Production in the Renaissance, 3 from the
/// Industrial era on.
#[cfg(any())]
fn a_mountain_pays_the_inca_two_production_and_three_from_the_industrial_era() {
    for (civ, early, late) in [("Inca", 2.0, 3.0), ("Rome", 0.0, 0.0)] {
        let (mut g, id, mountain) = beside_a_mountain(civ);
        // What the city makes besides the Mountain: its centre and its Palace.
        let mut bare = g.clone();
        bare.players[0].civ = "Rome".to_string();
        let rest = bare.city_yields(id).production;
        for (era, pays) in [(0, early), (3, early), (4, late), (8, late)] {
            g.world_era = era;
            assert_eq!(
                g.modeled_tile_yields(mountain).production,
                pays,
                "{civ} {era}"
            );
            // The citizens' plan reads tiles through the city's prepared
            // context, a second path to the same rule.
            assert_eq!(g.city_yields(id).production, rest + pays, "{civ} {era}");
        }
        assert_eq!(g.modeled_tile_yields(g.nbrs(mountain)[0]).production, 0.0);
    }
}

#[cfg(any())]
fn each_terrace_farm_beside_it_feeds_the_mountain() {
    let (mut g, id, mountain) = beside_a_mountain("Inca");
    let before = g.city_yields(id).food;
    let beside: Vec<Pos> = g
        .nbrs(mountain)
        .iter()
        .copied()
        .filter(|pos| *pos != g.cities[&id].pos)
        .take(2)
        .collect();
    for (built, pos) in beside.iter().enumerate() {
        let tile = g.map.tiles.get_mut(pos).unwrap();
        tile.hills = true;
        tile.improvement = Some(crate::name!("terrace_farm"));
        assert_eq!(g.modeled_tile_yields(mountain).food, built as f64 + 1.0);
    }
    assert!(g.city_yields(id).food > before);
    g.map.tiles.get_mut(&beside[0]).unwrap().pillaged = true;
    assert_eq!(g.modeled_tile_yields(mountain).food, 1.0);
}
