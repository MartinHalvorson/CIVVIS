use super::*;

/// A one-citizen city of `civ` on bare Grassland Hills, with one owned plot to
/// improve and a neighbour of that plot to put a district on.
fn land_of(civ: &str) -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(1, 40, 24, 86_957, 100, 0, false);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    let home = (8, 12);
    let id = g.found_city_for(0, home, None);
    let plot = g.nbrs(home)[0];
    assert_eq!(g.map.tiles[&plot].owner_city, Some(id));
    let beside = g
        .nbrs(plot)
        .into_iter()
        .find(|pos| *pos != home && g.wdist(*pos, home) > 1)
        .unwrap();
    (g, id, plot, beside)
}

/// What `civ` is paid on the plot over what Rome is paid for the same land.
/// Both readers are asked: the plot alone, and the city's prepared context.
fn over_rome(
    civ: &str,
    improvement: &str,
    resource: Option<&str>,
    districts: &[&str],
    pillaged: bool,
) -> Yields {
    let paid = |civ: &str| {
        let (mut g, id, plot, beside) = land_of(civ);
        g.players[0].techs.insert(crate::name!("bronze_working"));
        let mut sites = vec![beside];
        sites.extend(
            g.nbrs(plot)
                .into_iter()
                .filter(|pos| *pos != beside && g.city_at(*pos).is_none()),
        );
        for (district, site) in districts.iter().zip(sites) {
            g.map.tiles.get_mut(&site).unwrap().district = Some(Name::new(district));
        }
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.improvement = Some(Name::new(improvement));
        tile.resource = resource.map(Name::new);
        tile.pillaged = pillaged;
        let alone = g.modeled_tile_yields(plot);
        let tables = worked_yield_tables(&g.rules);
        let city = &g.cities[&id];
        let tile = &g.map.tiles[&plot];
        let with_city =
            g.compute_workable_tile_yields(city, plot, None, tile, tables, &mut None, None);
        assert_eq!(alone, with_city, "{civ} {improvement}");
        alone
    };
    let mut ours = paid(civ);
    ours.add_scaled(paid("Rome"), -1.0);
    ours
}

fn yields(food: f64, production: f64, gold: f64, science: f64, faith: f64) -> Yields {
    Yields {
        food,
        production,
        gold,
        science,
        faith,
        ..Yields::default()
    }
}

/// civvis-t11-20261222T205532Z, Amanitore: 67 Copper Mine tile-turns paid 2
/// Gold more, and 124 on Iron, Coal or Niter at least 1 Production more.
#[test]
fn nubias_mines_pay_by_the_class_of_their_resource() {
    for (resource, more) in [
        (None, Yields::default()),
        (Some("copper"), yields(0.0, 0.0, 2.0, 0.0, 0.0)),
        (Some("diamonds"), yields(0.0, 0.0, 2.0, 0.0, 0.0)),
        (Some("iron"), yields(0.0, 1.0, 0.0, 0.0, 0.0)),
        // Niter's technology is not known here.
        (Some("niter"), Yields::default()),
    ] {
        let paid = over_rome("Nubia", "mine", resource, &[], false);
        assert_eq!(paid, more, "{resource:?}");
        let pillaged = over_rome("Nubia", "mine", resource, &[], true);
        assert_eq!(pillaged, Yields::default(), "{resource:?}");
    }
    assert_eq!(
        over_rome("Nubia", "quarry", Some("stone"), &[], false),
        Yields::default()
    );
}

/// civvis-t12-20261222T152134Z and 183345Z, Jayavarman: 120 tile-turns beside an
/// Aqueduct at 2 Food more and 170 beside a Holy Site at 1 Faith more.
#[test]
fn khmer_farms_are_fed_by_aqueducts_and_blessed_by_holy_sites() {
    for (districts, food, faith) in [
        (&[][..], 0.0, 0.0),
        (&["aqueduct"][..], 2.0, 0.0),
        (&["aqueduct", "aqueduct"][..], 2.0, 0.0),
        (&["holy_site", "aqueduct"][..], 2.0, 1.0),
        (&["lavra", "campus"][..], 0.0, 1.0),
    ] {
        let paid = over_rome("Khmer", "farm", None, districts, false);
        assert_eq!(paid, yields(food, 0.0, 0.0, 0.0, faith), "{districts:?}");
    }
    assert_eq!(
        over_rome("Khmer", "mine", None, &["aqueduct"], false),
        Yields::default()
    );
}

/// civvis-t12-20261222T132436Z, Lady Six Sky: every Farm paid 1 Gold more, and
/// the eight tile-turns beside an Observatory 1 Production more.
#[test]
fn maya_farms_pay_gold_and_production_beside_an_observatory() {
    for (districts, production) in [
        (&[][..], 0.0),
        (&["observatory"][..], 1.0),
        (&["observatory", "observatory"][..], 2.0),
        (&["holy_site"][..], 0.0),
    ] {
        let paid = over_rome("Maya", "farm", None, districts, false);
        assert_eq!(
            paid,
            yields(0.0, production, 1.0, 0.0, 0.0),
            "{districts:?}"
        );
    }
}

#[test]
fn korea_farms_and_mines_earn_from_each_seowon_beside_them() {
    for (districts, seowons) in [(&[][..], 0.0), (&["seowon"][..], 1.0)] {
        let farm = over_rome("Korea", "farm", None, districts, false);
        assert_eq!(farm, yields(seowons, 0.0, 0.0, 0.0, 0.0));
        let mine = over_rome("Korea", "mine", None, districts, false);
        assert_eq!(mine, yields(0.0, 0.0, 0.0, seowons, 0.0));
    }
}

/// civvis-t11-20261222T205532Z: a Pyramid took 1 of the matching yield from each
/// district beside it, and 1 Food from a City Center.
#[test]
fn a_nubian_pyramid_takes_a_yield_from_each_district_beside_it() {
    let (mut g, _, plot, beside) = land_of("Nubia");
    let pay = |g: &Game| {
        let mut yields = Yields::default();
        g.add_nubian_pyramid_districts(plot, &mut yields);
        yields
    };
    let center = yields(1.0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(pay(&g), center);
    for (district, more) in [
        ("campus", yields(0.0, 0.0, 0.0, 1.0, 0.0)),
        ("commercial_hub", yields(0.0, 0.0, 1.0, 0.0, 0.0)),
        ("harbor", yields(0.0, 0.0, 1.0, 0.0, 0.0)),
        ("holy_site", yields(0.0, 0.0, 0.0, 0.0, 1.0)),
        ("industrial_zone", yields(0.0, 1.0, 0.0, 0.0, 0.0)),
        ("aqueduct", Yields::default()),
    ] {
        g.map.tiles.get_mut(&beside).unwrap().district = Some(Name::new(district));
        let mut both = center;
        both.add(more);
        assert_eq!(pay(&g), both, "{district}");
    }
    g.map.tiles.get_mut(&beside).unwrap().district = Some(crate::name!("theater_square"));
    assert_eq!(pay(&g).culture, 1.0);
}
