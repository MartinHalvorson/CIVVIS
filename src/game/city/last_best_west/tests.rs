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

/// `Improvement_ValidTerrains` has the Outback Station on Desert Hills and on no other.
#[cfg(any())]
fn an_outback_station_stands_on_desert_hills_alone() {
    for (terrain, on_hills) in [("desert", true), ("grassland", false), ("plains", false)] {
        let (mut australia, plot) = on("Australia", terrain);
        australia.players[0].civics.insert(crate::name!("guilds"));
        let offered = |g: &Game| {
            g.valid_builder_improvements(0, plot)
                .contains(&crate::name!("outback_station"))
        };
        assert!(offered(&australia), "{terrain}");
        australia.map.tiles.get_mut(&plot).unwrap().hills = true;
        assert_eq!(offered(&australia), on_hills, "{terrain} Hills");
    }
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

#[cfg(any())]
fn canada_pays_half_for_tundra_and_snow() {
    let price = |civ: &str, terrain: &str, hills: bool| {
        let (mut g, _) = on(civ, terrain);
        g.game_speed = crate::game::GameSpeed::Online;
        g.turn = 1;
        g.players[0].techs.clear();
        let (city, home) = {
            let city = g.cities.values().next().unwrap();
            (city.id, city.pos)
        };
        let plot = g
            .wdisk(home, 2)
            .into_iter()
            .find(|pos| g.map.tiles[pos].owner_city.is_none())
            .unwrap();
        g.map.tiles.get_mut(&plot).unwrap().hills = hills;
        let seen = g.wdisk(home, 4);
        g.players[0].explored.extend(seen);
        g.players[0].gold = 12.0;
        let cost = g.plot_purchase_cost(0, city, plot).unwrap();
        // What the menu lists, and whether twelve Gold reach it.
        let listed = g.legal_plot_purchases(0).iter().any(|action| {
            matches!(action, Action::BuyPlot { pos, cost: asked, .. }
                if *pos == plot && *asked == cost)
        });
        assert_eq!(listed, cost <= 12.0, "{civ} {terrain}");
        cost
    };
    assert_eq!(price("Canada", "grassland", false), 25.0);
    assert_eq!(price("Canada", "tundra", false), 12.0);
    assert_eq!(price("Canada", "tundra", true), 12.0);
    assert_eq!(price("Canada", "snow", false), 12.0);
    assert_eq!(price("Rome", "tundra", false), 25.0);
}

#[cfg(any())]
fn canadas_cold_sources_pay_twice_what_the_source_pays() {
    let rate = |civ: &str, terrain: &str, resource: &str| {
        let (mut g, plot) = on(civ, terrain);
        for tech in ["bronze_working", "industrialization"] {
            g.players[0].techs.insert(Name::new(tech));
        }
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.resource = Some(Name::new(resource));
        tile.improvement = Some(crate::name!("mine"));
        let alone = g.modeled_strategic_resource_rate(0, resource);
        let batch = g.modeled_strategic_resource_rates_batch(0, &[Name::new(resource)]);
        assert_eq!(batch, vec![(Name::new(resource), alone)]);
        alone
    };
    assert_eq!(rate("Canada", "grassland", "iron"), 2.0);
    assert_eq!(rate("Canada", "tundra", "iron"), 4.0);
    assert_eq!(rate("Canada", "snow", "coal"), 6.0);
    assert_eq!(rate("Rome", "tundra", "iron"), 2.0);
}
