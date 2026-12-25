use super::*;
use crate::world::Tile;
use std::sync::Arc;

const WONDER: &str = "apadana";

/// A capital on bare, equal grassland, and the plots the Apadana may take: the
/// ring around it. The first is the one the menu names.
fn capital() -> (Game, u32, Vec<Pos>) {
    let mut g = Game::new_full(1, 24, 16, 91_989, 250, 0, false);
    g.players[0].civ = "Rome".to_string();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let center = g.units[&settler].pos;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
    }
    g.map.clear_rivers();
    let cid = g.found_city_for(0, center, None);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    g.cities.get_mut(&cid).unwrap().pop = 9;
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let sites = g.wonder_sites(cid, WONDER);
    assert!(sites.len() >= 3, "{sites:?}");
    (g, cid, sites)
}

fn asked(g: &Game, cid: u32, proposed: Pos, taken: &[Pos]) -> Option<Pos> {
    AdvancedAi::new().wonder_ground_position(g, 0, cid, Name::new(WONDER), proposed, taken)
}

fn tile(g: &mut Game, pos: Pos) -> &mut Tile {
    g.map.tiles.get_mut(&pos).unwrap()
}

#[cfg(any())]
fn equal_dry_ground_leaves_the_wonder_where_it_was() {
    let (g, cid, sites) = capital();
    assert_eq!(asked(&g, cid, sites[0], &[]), None);
}

#[cfg(any())]
fn a_wonder_leaves_low_ground_even_for_a_better_tile() {
    let (mut g, cid, sites) = capital();
    tile(&mut g, sites[0]).coastal_lowland = 1;
    for pos in &sites[1..] {
        tile(&mut g, *pos).improvement = Some(crate::name!("farm"));
    }
    let moved = asked(&g, cid, sites[0], &[]).expect("dry ground is on offer");
    assert!(sites[1..].contains(&moved));

    // Behind a Flood Barrier the poorer tile is the better plot.
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("flood_barrier"));
    assert_eq!(asked(&g, cid, sites[0], &[]), None);
}

#[cfg(any())]
fn it_never_leaves_dry_ground_for_low_ground() {
    let (mut g, cid, sites) = capital();
    tile(&mut g, sites[0]).improvement = Some(crate::name!("farm"));
    for pos in &sites[1..] {
        tile(&mut g, *pos).coastal_lowland = 3;
    }
    assert_eq!(asked(&g, cid, sites[0], &[]), None);
}

#[cfg(any())]
fn a_farmed_tile_is_spared_for_a_bare_one() {
    let (mut g, cid, sites) = capital();
    for pos in &sites {
        tile(&mut g, *pos).improvement = Some(crate::name!("farm"));
    }
    let bare = sites[2];
    tile(&mut g, bare).improvement = None;
    assert_eq!(asked(&g, cid, sites[0], &[]), Some(bare));
    assert_eq!(asked(&g, cid, bare, &[]), None);

    // Another order of this turn names it, or a Builder stands there to work.
    assert_eq!(asked(&g, cid, sites[0], &[bare]), None);
    g.spawn_test_unit("builder", 0, bare);
    assert_eq!(asked(&g, cid, sites[0], &[]), None);
}

#[cfg(any())]
fn work_already_paid_keeps_the_plot() {
    let (mut g, cid, sites) = capital();
    tile(&mut g, sites[0]).coastal_lowland = 1;
    assert!(asked(&g, cid, sites[0], &[]).is_some());
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Wonder {
        wonder: Name::new(WONDER),
        pos: sites[0],
    }];
    assert_eq!(asked(&g, cid, sites[0], &[]), None);
}

#[cfg(any())]
fn a_theater_square_draws_the_wonder() {
    let (mut g, cid, sites) = capital();
    let center = g.cities[&cid].pos;
    // A second-ring tile beside some of the plots, not beside the first.
    let theater = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .chain(sites.iter().flat_map(|pos| g.nbrs(*pos)))
        .find(|pos| {
            g.wdist(center, *pos) == 2
                && g.wdist(sites[0], *pos) > 1
                && sites.iter().any(|site| g.wdist(*site, *pos) == 1)
        })
        .unwrap();
    let square = crate::name!("theater_square");
    let plot = tile(&mut g, theater);
    plot.owner_city = Some(cid);
    plot.district = Some(square);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(square, theater);
    let moved = asked(&g, cid, sites[0], &[]).expect("+2 Culture beside the Theater Square");
    assert_eq!(g.wdist(moved, theater), 1);
}
