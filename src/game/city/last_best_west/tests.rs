use super::*;

/// A city of `civ` in the middle of flat, bare `terrain`, with everything a
/// Farm, a Mine, a Camp or a Lumber Mill needs but Civil Engineering.
fn on(civ: &str, terrain: &str) -> (Game, Pos) {
    let mut g = Game::new_full(1, 40, 24, 86_941, 100, 0, false);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = Name::new(terrain);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    let home = (8, 12);
    let id = g.found_city_for(0, home, None);
    for tech in ["pottery", "mining", "animal_husbandry", "machinery"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let plot = g.nbrs(home)[0];
    assert_eq!(g.map.tiles[&plot].owner_city, Some(id));
    (g, plot)
}

fn may_farm(g: &Game, pos: Pos) -> bool {
    let farm = crate::name!("farm");
    let offered = g.valid_builder_improvements(0, pos).contains(&farm);
    assert_eq!(offered, g.valid_improvements(0, pos).contains(&farm));
    offered
}

/// What `improvement` adds to the plot, asked with the city's own context and
/// without it.
fn paid(g: &Game, pos: Pos, improvement: &str) -> Yields {
    let mut built = g.clone();
    let of = |g: &Game| g.player_tile_yields(0, pos, &g.map.tiles[&pos]);
    let bare = of(g);
    built.map.tiles.get_mut(&pos).unwrap().improvement = Some(Name::new(improvement));
    let mut yields = of(&built);
    yields.food -= bare.food;
    yields.production -= bare.production;
    yields
}

#[cfg(any())]
fn canada_farms_flat_tundra_and_its_hills_with_civil_engineering() {
    let (mut canada, plot) = on("Canada", "tundra");
    assert!(may_farm(&canada, plot));
    canada.map.tiles.get_mut(&plot).unwrap().hills = true;
    assert!(!may_farm(&canada, plot));
    canada.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert!(may_farm(&canada, plot));

    // Woods stay a Lumber Mill's, and nobody farms Snow.
    let tile = canada.map.tiles.get_mut(&plot).unwrap();
    tile.hills = false;
    tile.feature = Some(crate::name!("forest"));
    assert!(!may_farm(&canada, plot));
    let (snow, plot) = on("Canada", "snow");
    assert!(!may_farm(&snow, plot));
    let (rome, plot) = on("Rome", "tundra");
    assert!(!may_farm(&rome, plot));
}

/// civvis-t12-20261222T111250Z, Canada: a Mine on Snow Hills with no upgrade
/// yet paid 4 Production, 1 for the hill, 1 for the Mine and 2 for the trait.
#[cfg(any())]
fn tundra_and_snow_improvements_pay_canada_two_more() {
    for terrain in ["tundra", "snow", "grassland"] {
        let more = if terrain == "grassland" { 0.0 } else { 2.0 };
        let (canada, plot) = on("Canada", terrain);
        let (rome, _) = on("Rome", terrain);
        for (improvement, food, production) in [
            ("farm", more, 0.0),
            ("camp", more, 0.0),
            ("mine", 0.0, more),
            ("lumber_mill", 0.0, more),
            ("pasture", 0.0, 0.0),
        ] {
            let ours = paid(&canada, plot, improvement);
            let theirs = paid(&rome, plot, improvement);
            assert_eq!(ours.food - theirs.food, food, "{improvement} on {terrain}");
            assert_eq!(
                ours.production - theirs.production,
                production,
                "{improvement} on {terrain}"
            );
        }
    }
    let (mut canada, plot) = on("Canada", "snow");
    let tile = canada.map.tiles.get_mut(&plot).unwrap();
    tile.hills = true;
    tile.improvement = Some(crate::name!("mine"));
    assert_eq!(canada.modeled_tile_yields(plot).production, 4.0);
    canada.map.tiles.get_mut(&plot).unwrap().pillaged = true;
    assert_eq!(canada.modeled_tile_yields(plot).production, 1.0);
}

/// The citizens' plan reads tiles through the city's prepared context, a
/// second path to the same rule.
#[cfg(any())]
fn a_canadian_city_feeds_itself_from_tundra_farms() {
    let (mut g, plot) = on("Canada", "tundra");
    let id = g.map.tiles[&plot].owner_city.unwrap();
    let before = g.city_yields(id).food;
    let farms = g.nbrs(g.cities[&id].pos);
    for pos in farms {
        g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
    }
    // One citizen, and one Farm of 1 for the Tundra, 1 for the Farm and 2.
    assert_eq!(g.cities[&id].pop, 1);
    assert_eq!(g.city_yields(id).food, before + 3.0);
}
