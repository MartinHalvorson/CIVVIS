use super::*;

/// A lone city in the middle of flat, bare grassland.
fn homestead(civ: &str) -> (Game, u32) {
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
    g.players[0].civ = civ.to_string();
    let id = g.found_city_for(0, (8, 12), None);
    (g, id)
}

/// The query and the rule that pays the plot are one: for every unique
/// improvement in the ruleset, on every plot of a varied neighbourhood and at
/// both ends of the tree, printed yields and clauses make up the whole pay.
#[cfg(any())]
fn printed_yields_and_clauses_are_what_the_plot_will_pay() {
    let (mut g, id) = homestead("Rome");
    let home = g.cities[&id].pos;
    let dress = |g: &mut Game, i: usize, set: &dyn Fn(&mut crate::world::Tile)| {
        let pos = g.nbrs(home)[i];
        set(g.map.tiles.get_mut(&pos).unwrap());
    };
    dress(&mut g, 0, &|t| t.terrain = crate::name!("mountain"));
    dress(&mut g, 1, &|t| {
        t.improvement = Some(crate::name!("pasture"))
    });
    dress(&mut g, 2, &|t| t.feature = Some(crate::name!("forest")));
    dress(&mut g, 3, &|t| t.district = Some(crate::name!("holy_site")));
    dress(&mut g, 4, &|t| t.river_edges = [true; 6]);
    let uniques: Vec<Name> = g
        .rules
        .improvements
        .iter()
        .filter(|(name, spec)| {
            spec.unique_to.is_some() && **name != crate::name!("open_air_museum")
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(uniques.len() > 20, "{}", uniques.len());
    let mut with_clauses = BTreeSet::new();
    for modern in [false, true] {
        if modern {
            let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
            let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
            g.players[0].techs.extend(techs);
            g.players[0].civics.extend(civics);
        }
        for pos in g.cities[&id].owned_tiles.clone() {
            if pos == home || g.map.tiles[&pos].district.is_some() {
                continue;
            }
            for &improvement in &uniques {
                let spec = &g.rules.improvements[improvement];
                let mut site = g.map.tiles[&pos];
                if spec.removes_feature {
                    site.feature = None;
                }
                site.improvement = None;
                let bare = g.player_tile_yields(0, pos, &site);
                site.improvement = Some(improvement);
                let mut paid = g.player_tile_yields(0, pos, &site);
                paid.add_scaled(bare, -1.0);
                let clauses = g.unique_improvement_clauses(0, pos, improvement);
                let mut priced = spec.yields;
                priced.add(clauses);
                priced.add_scaled(paid, -1.0);
                assert!(
                    [
                        priced.food,
                        priced.production,
                        priced.gold,
                        priced.science,
                        priced.culture,
                        priced.faith
                    ]
                    .iter()
                    .all(|off| off.abs() < 1e-9),
                    "{improvement} at {pos:?}, modern {modern}: off by {priced:?}"
                );
                if clauses.total() > 0.0 {
                    with_clauses.insert(improvement);
                }
            }
        }
    }
    assert!(with_clauses.len() > 12, "{with_clauses:?}");
    let bare = g.nbrs(home)[5];
    for ordinary in ["farm", "mine", "seaside_resort", "open_air_museum"] {
        let clauses = g.unique_improvement_clauses(0, bare, Name::new(ordinary));
        assert_eq!(clauses.total(), 0.0, "{ordinary}");
    }
}

/// 1 Food as printed, 1 more for each Mountain, and 1 Production for the river.
#[cfg(any())]
fn a_terrace_farm_is_priced_with_its_mountains() {
    let (mut g, id) = homestead("Inca");
    let site = g.nbrs(g.cities[&id].pos)[0];
    let clauses = |g: &Game| {
        let pay = g.unique_improvement_clauses(0, site, crate::name!("terrace_farm"));
        (pay.food, pay.production)
    };
    assert_eq!(clauses(&g), (0.0, 0.0));
    let around: Vec<Pos> = g
        .nbrs(site)
        .into_iter()
        .filter(|&pos| pos != g.cities[&id].pos)
        .collect();
    for pos in &around[..3] {
        g.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("mountain");
    }
    assert_eq!(clauses(&g), (3.0, 0.0));
    g.map.tiles.get_mut(&site).unwrap().river_edges = [true; 6];
    assert_eq!(clauses(&g), (3.0, 1.0));
}
