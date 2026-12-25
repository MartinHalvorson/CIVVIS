//! `Improvement_Adjacencies`: what an improvement is paid for its neighbours.

use super::*;

/// A plot of flat, bare grassland beside a lone City Center, carrying
/// `improvement`, and its other five neighbours.
fn plot_with(improvement: &str) -> (Game, u32, Pos, Vec<Pos>) {
    let mut g = Game::new_full(1, 40, 24, 86_947, 200, 0, false);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let home = (8, 12);
    let id = g.found_city_for(0, home, None);
    let plot = g.nbrs(home)[0];
    improve(&mut g, plot, improvement);
    let around = g
        .nbrs(plot)
        .into_iter()
        .filter(|&pos| pos != home)
        .collect();
    (g, id, plot, around)
}

fn improve(g: &mut Game, pos: Pos, improvement: &str) {
    g.map.tiles.get_mut(&pos).unwrap().improvement = Some(Name::new(improvement));
}

/// The plot's pay, read alone and through its city's prepared context.
fn pay(g: &Game, id: u32, plot: Pos) -> Yields {
    let alone = g.modeled_tile_yields(plot);
    let tables = worked_yield_tables(&g.rules);
    let city = &g.cities[&id];
    let tile = &g.map.tiles[&plot];
    let with_city = g.compute_workable_tile_yields(city, plot, None, tile, tables, &mut None, None);
    assert_eq!(alone, with_city);
    alone
}

/// `Terrace_MedievalAdjacency` and `Terrace_MechanizedAdjacency` name the
/// Terrace Farm. In civvis-t12-20261222T134952Z one kept its 3 Food on turn 193
/// when a Farm was built beside it.
#[cfg(any())]
fn terrace_farms_feed_each_other_and_take_nothing_from_a_farm() {
    let (mut g, id, plot, around) = plot_with("terrace_farm");
    let bare = pay(&g, id, plot).food;
    let gain = |g: &Game| pay(g, id, plot).food - bare;
    for &pos in &around[..3] {
        improve(&mut g, pos, "terrace_farm");
    }
    assert_eq!(gain(&g), 0.0, "Feudalism is not known");
    g.players[0].civics.insert(crate::name!("feudalism"));
    assert_eq!(gain(&g), 1.0, "three hold one pair");
    g.map.tiles.get_mut(&around[0]).unwrap().pillaged = true;
    assert_eq!(gain(&g), 1.0);
    g.map.tiles.get_mut(&around[1]).unwrap().pillaged = true;
    assert_eq!(gain(&g), 0.0);
    g.players[0].techs.insert(crate::name!("replaceable_parts"));
    assert_eq!(gain(&g), 1.0, "one is whole");
    for &pos in &around[..3] {
        improve(&mut g, pos, "farm");
        g.map.tiles.get_mut(&pos).unwrap().pillaged = false;
    }
    assert_eq!(gain(&g), 0.0, "a Farm is no Terrace Farm");
}

/// `Terrace_AqueductAdjacency` pays 2 Production for each Aqueduct, and beside
/// one the river pays nothing more.
#[cfg(any())]
fn a_terrace_farm_is_paid_for_each_aqueduct() {
    let (mut g, id, plot, around) = plot_with("terrace_farm");
    let bare = pay(&g, id, plot).production;
    g.map.tiles.get_mut(&plot).unwrap().river_edges = [true; 6];
    assert_eq!(pay(&g, id, plot).production - bare, 1.0);
    for (built, production) in [(0, 2.0), (1, 4.0)] {
        g.map.tiles.get_mut(&around[built]).unwrap().district = Some(crate::name!("aqueduct"));
        assert_eq!(pay(&g, id, plot).production - bare, production);
    }
}

/// single-20261224T124449Z: with Steam Power, Australia's Pasture beside an
/// Outback Station went from 3 to 4 Production and its Pasture without one
/// stayed at 2. A rival's Pasture gained the same from Australia's station.
#[cfg(any())]
fn a_pasture_is_worked_harder_beside_an_outback_station() {
    let (mut g, id, plot, around) = plot_with("pasture");
    // Read first: the board keeps a note that it holds no Outback Station.
    let bare = pay(&g, id, plot).production;
    let gain = |g: &Game| pay(g, id, plot).production - bare;
    improve(&mut g, around[0], "outback_station");
    assert_eq!(gain(&g), 0.0, "Steam Power is not known");
    g.players[0].techs.insert(crate::name!("steam_power"));
    assert_eq!(gain(&g), 1.0);
    improve(&mut g, around[1], "outback_station");
    assert_eq!(gain(&g), 2.0);
    g.map.tiles.get_mut(&around[0]).unwrap().pillaged = true;
    assert_eq!(gain(&g), 1.0);
}

/// `OtherDistrictAdjacent` takes the City Center. In
/// civvis-t12-20261222T123730Z-cont1 a Mound beside one alone was paid 1 Food
/// after Replaceable Parts, 2 with a district more and 3 with two.
#[cfg(any())]
fn a_mound_counts_the_city_center_with_the_districts() {
    let (mut g, id, plot, around) = plot_with("mound");
    let bare = pay(&g, id, plot).food;
    let gain = |g: &Game| pay(g, id, plot).food - bare;
    g.players[0].civics.insert(crate::name!("feudalism"));
    assert_eq!(gain(&g), 0.0, "the City Center is half a pair");
    g.map.tiles.get_mut(&around[0]).unwrap().district = Some(crate::name!("campus"));
    assert_eq!(gain(&g), 1.0);
    g.players[0].techs.insert(crate::name!("replaceable_parts"));
    assert_eq!(gain(&g), 2.0);
    g.map.tiles.get_mut(&around[1]).unwrap().district = Some(crate::name!("harbor"));
    assert_eq!(gain(&g), 3.0);
}

/// `ColossalHead_FaithForestEarly` and `ColossalHead_FaithJungleEarly` are two
/// rows, so before Humanism one Woods and one Rainforest make no pair.
#[cfg(any())]
fn a_colossal_head_pairs_woods_and_rainforest_apart() {
    let (mut g, id, plot, around) = plot_with("colossal_head");
    let bare = pay(&g, id, plot).faith;
    let gain = |g: &Game| pay(g, id, plot).faith - bare;
    let grow = |g: &mut Game, at: usize, feature: &str| {
        g.map.tiles.get_mut(&around[at]).unwrap().feature = Some(Name::new(feature));
    };
    grow(&mut g, 0, "forest");
    grow(&mut g, 1, "jungle");
    assert_eq!(gain(&g), 0.0);
    grow(&mut g, 2, "forest");
    assert_eq!(gain(&g), 1.0);
    grow(&mut g, 3, "jungle");
    assert_eq!(gain(&g), 2.0);
    g.players[0].civics.insert(crate::name!("humanism"));
    assert_eq!(gain(&g), 4.0);
}
