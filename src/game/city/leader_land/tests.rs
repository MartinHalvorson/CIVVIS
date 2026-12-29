use super::*;

/// A one-citizen city of `civ` on bare Grassland Hills, with one owned plot to
/// improve and a neighbour of that plot to put a district on.
fn land_of(civ: &str) -> (Game, Pos, Pos) {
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
    (g, plot, beside)
}

/// What `civ` is paid on the plot over what Rome is paid for the same land.
fn over_rome(
    civ: &str,
    improvement: &str,
    resource: Option<&str>,
    districts: &[&str],
    pillaged: bool,
) -> Yields {
    let paid = |civ: &str| {
        let (mut g, plot, beside) = land_of(civ);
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
        g.modeled_tile_yields(plot)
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
#[cfg(any())]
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
#[cfg(any())]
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
#[cfg(any())]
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

#[cfg(any())]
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
#[cfg(any())]
fn a_nubian_pyramid_takes_a_yield_from_each_district_beside_it() {
    let (mut g, plot, beside) = land_of("Nubia");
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

#[cfg(any())]
fn league_pastures_feed_australian_production_and_builder_estimates() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, plot, _) = land_of("Australia");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let pasture = crate::name!("pasture");
        assert_eq!(
            g.leader_land_job_yields(0, plot, pasture),
            Yields::default()
        );
        g.players[0]
            .civics
            .insert(crate::name!("political_philosophy"));
        let extra = if base.uses_bbg() { 1.0 } else { 0.0 };
        assert_eq!(
            g.leader_land_job_yields(0, plot, pasture),
            yields(0.0, extra, 0.0, 0.0, 0.0)
        );
        assert_eq!(
            g.leader_land_job_yields(0, plot, crate::name!("farm")),
            Yields::default()
        );
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.resource = Some(crate::name!("sheep"));
        tile.improvement = Some(pasture);
        for pillaged in [false, true] {
            g.map.tiles.get_mut(&plot).unwrap().pillaged = pillaged;
            g.players[0].civ = "Australia".into();
            let australia = g.modeled_tile_yields(plot);
            g.players[0].civ = "Rome".into();
            let rome = g.modeled_tile_yields(plot);
            assert_eq!(
                australia.production - rome.production,
                if pillaged { 0.0 } else { extra }
            );
        }
    }
}

#[cfg(any())]
fn league_pyramids_earn_from_military_and_government_districts() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, plot, beside) = land_of("Nubia");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let paid = |g: &Game| {
            let mut y = Yields::default();
            g.add_nubian_pyramid_districts(plot, &mut y);
            (y.food, y.production, y.gold, y.culture)
        };
        let league = if base.uses_bbg() { 1.0 } else { 0.0 };
        for name in ["encampment", "aerodrome"] {
            g.map.tiles.get_mut(&beside).unwrap().district = Some(Name::new(name));
            assert_eq!(paid(&g), (1.0, league, 0.0, 0.0));
        }
        for name in ["government_plaza", "diplomatic_quarter"] {
            g.map.tiles.get_mut(&beside).unwrap().district = Some(Name::new(name));
            assert_eq!(paid(&g), (1.0, 0.0, 2.0 * league, league));
        }
        g.map.tiles.get_mut(&beside).unwrap().pillaged = true;
        assert_eq!(paid(&g), (1.0, 0.0, 0.0, 0.0));
    }
}

#[cfg(any())]
fn league_mana_delays_woods_and_boats_and_does_not_claim_land() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, plot, _) = land_of("Maori");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        assert!(!g.leader_claims_land_around(0, "fishing_boats"));
        let mut tile = g.map.tiles[&plot];
        for (research, production, food) in [
            ("", 0., 0.),
            ("early_empire", 1., 0.),
            ("celestial_navigation", 1., 1.),
            ("mercantilism", 2., 1.),
            ("conservation", 4., 1.),
        ] {
            if research == "celestial_navigation" {
                g.players[0].techs.insert(Name::new(research));
            } else if !research.is_empty() {
                g.players[0].civics.insert(Name::new(research));
            }
            let land = g.leader_land(0).unwrap();
            for feature in ["forest", "jungle"] {
                tile.feature = Some(Name::new(feature));
                tile.improvement = None;
                assert_eq!(Game::standing_wood_production(land, &tile), production);
                tile.improvement = Some(crate::name!("lumber_mill"));
                assert_eq!(Game::standing_wood_production(land, &tile), 0.);
            }
            assert_eq!(
                g.leader_land_plot(land, plot, None, crate::name!("fishing_boats"))
                    .food,
                food
            );
        }
    }
}

/// civvis-t12-20261222T142711Z, Kupe: 107 of 107 tile-turns of an unimproved wood
/// paid 1 or 2 Production more, and none of the Lumber Mills did, standing or
/// pillaged.
#[cfg(any())]
fn a_maori_wood_pays_until_somebody_improves_it() {
    for pillaged in [false, true] {
        maori_wood_against_rome(pillaged);
    }
}

fn maori_wood_against_rome(pillaged: bool) {
    let paid = |civ: &str, feature: &str, improvement: Option<&str>, civics: &[&str]| {
        let (mut g, plot, _) = land_of(civ);
        for civic in civics {
            g.players[0].civics.insert(Name::new(civic));
        }
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.feature = Some(Name::new(feature));
        tile.improvement = improvement.map(Name::new);
        tile.pillaged = pillaged && improvement.is_some();
        g.modeled_tile_yields(plot)
    };
    let more = |feature: &str, improvement: Option<&str>, civics: &[&str]| {
        let mut ours = paid("Maori", feature, improvement, civics);
        ours.add_scaled(paid("Rome", feature, improvement, civics), -1.0);
        ours
    };
    for feature in ["forest", "jungle"] {
        for (civics, production) in [
            (&[][..], 1.0),
            (&["mercantilism"][..], 2.0),
            (&["mercantilism", "conservation"][..], 4.0),
        ] {
            assert_eq!(
                more(feature, None, civics),
                yields(0.0, production, 0.0, 0.0, 0.0),
                "{feature} {civics:?}"
            );
            assert_eq!(
                more(feature, Some("lumber_mill"), civics),
                Yields::default(),
                "{feature} {civics:?}"
            );
        }
    }
    assert_eq!(more("marsh", None, &["mercantilism"]), Yields::default());
}

/// A job on a standing wood costs the Maori what the wood stops paying.
#[cfg(any())]
fn a_maori_builder_counts_the_wood_it_would_lose() {
    let (mut g, plot, _) = land_of("Maori");
    let job =
        |g: &Game, improvement: &str| g.leader_land_job_yields(0, plot, Name::new(improvement));
    assert_eq!(job(&g, "mine"), Yields::default());
    g.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("forest"));
    assert_eq!(job(&g, "lumber_mill"), yields(0.0, -1.0, 0.0, 0.0, 0.0));
    g.players[0].civics.insert(crate::name!("mercantilism"));
    assert_eq!(job(&g, "lumber_mill"), yields(0.0, -2.0, 0.0, 0.0, 0.0));
    // One that is improved already, or lies pillaged, has nothing to lose.
    g.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("lumber_mill"));
    assert_eq!(job(&g, "lumber_mill"), Yields::default());
    g.map.tiles.get_mut(&plot).unwrap().pillaged = true;
    assert_eq!(job(&g, "lumber_mill"), Yields::default());
    g.map.tiles.get_mut(&plot).unwrap().improvement = None;
    g.map.tiles.get_mut(&plot).unwrap().pillaged = false;
    g.map.tiles.get_mut(&plot).unwrap().feature = None;
    assert_eq!(job(&g, "fishing_boats"), yields(1.0, 0.0, 0.0, 0.0, 0.0));
}

#[cfg(any())]
fn the_maori_harvest_no_resource() {
    let harvests = |civ: &str| {
        let (mut g, plot, _) = land_of(civ);
        g.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("stone"));
        for tech in ["mining", "masonry"] {
            g.players[0].techs.insert(Name::new(tech));
        }
        g.builder_operations(0, plot)
            .contains(&"harvest_resource".to_string())
    };
    assert!(harvests("Rome"));
    assert!(!harvests("Maori"));
}

#[cfg(any())]
fn the_ptolemaic_cleopatra_is_paid_for_resources_on_floodplains() {
    let paid = |leader: Option<&str>, feature: Option<&str>, resource: Option<&str>| {
        let (mut g, plot, _) = land_of("Egypt");
        if let Some(leader) = leader {
            Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.to_string());
        }
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.hills = false;
        tile.feature = feature.map(Name::new);
        tile.resource = resource.map(Name::new);
        let paid = g.modeled_tile_yields(plot);
        (paid.food, paid.culture)
    };
    let hers = Some("LEADER_CLEOPATRA_ALT");
    for feature in ["floodplains", "grassland_floodplains", "plains_floodplains"] {
        let feature = Some(feature);
        let (food, culture) = paid(None, feature, Some("wheat"));
        assert_eq!(
            paid(hers, feature, Some("wheat")),
            (food + 1.0, culture + 1.0)
        );
        assert_eq!(
            paid(Some("LEADER_RAMSES"), feature, Some("wheat")),
            (food, culture)
        );
        assert_eq!(paid(hers, feature, None), paid(None, feature, None));
        // Iron she cannot see yet pays nothing.
        assert_eq!(paid(hers, feature, Some("iron")), paid(None, feature, None));
    }
    assert_eq!(
        paid(hers, None, Some("wheat")),
        paid(None, None, Some("wheat"))
    );
}

/// Nine live games of this Catherine: 0 or 1 Culture on 58 readings of a luxury
/// apart from both, by the luxury, and 2 more on 41 of one beside either.
#[cfg(any())]
fn the_second_catherine_is_paid_for_luxuries_beside_a_theater_square_or_a_chateau() {
    let culture = |leader: Option<&str>, on: (&str, &str), beside: &[&str], pillaged: bool| {
        let (mut g, plot, _) = land_of("France");
        if let Some(leader) = leader {
            let host = Arc::make_mut(&mut g.host);
            Arc::make_mut(&mut host.observed_leader_types).insert(0, leader.into());
        }
        let near: Vec<Pos> = (g.nbrs(plot).into_iter())
            .filter(|pos| g.city_at(*pos).is_none())
            .collect();
        for (what, pos) in beside.iter().zip(near) {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            match *what {
                "chateau" => tile.improvement = Some(crate::name!("chateau")),
                district => tile.district = Some(Name::new(district)),
            }
            tile.pillaged = pillaged;
        }
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.resource = Some(Name::new(on.0));
        tile.improvement = Some(Name::new(on.1));
        g.modeled_tile_yields(plot).culture
    };
    let second = Some("LEADER_CATHERINE_DE_MEDICI_ALT");
    let wine = ("wine", "plantation");
    let plain = culture(second, wine, &[], false);
    for (beside, pays) in [
        (&["theater_square"][..], 2.0),
        (&["chateau"], 2.0),
        (&["chateau", "theater_square", "chateau"], 2.0),
        (&["holy_site"], 0.0),
    ] {
        assert_eq!(culture(second, wine, beside, false) - plain, pays);
        assert_eq!(culture(second, wine, beside, true) - plain, 0.0);
        for other in [None, Some("LEADER_CATHERINE_DE_MEDICI")] {
            assert_eq!(culture(other, wine, beside, false), plain);
        }
    }
    let beside = &["theater_square"][..];
    for apart in [("wine", "farm"), ("cattle", "pasture"), ("iron", "mine")] {
        let bare = culture(second, apart, &[], false);
        assert_eq!(culture(second, apart, beside, false), bare, "{apart:?}");
    }
}

/// Nine live games of Roosevelt (Bull Moose), bare and improved plots: 2 Science
/// or 2 Culture on every kind of Breathtaking plot with the neighbour, and none on
/// a plot without the Appeal or without the neighbour.
#[cfg(any())]
fn league_steam_needs_a_visible_improved_strategic_resource() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, plot, _) = land_of("England");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_VICTORIA_ALT".to_string());
        let mine = crate::name!("mine");
        let job = |g: &Game| g.leader_land_job_yields(0, plot, mine).production;
        let extra = if base.uses_bbg() { 1.0 } else { 0.0 };
        g.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("iron"));
        assert_eq!(job(&g), 0.0);
        g.players[0].techs.insert(crate::name!("bronze_working"));
        assert_eq!(job(&g), extra);
        g.map.tiles.get_mut(&plot).unwrap().improvement = Some(mine);
        let paid = |g: &Game| g.modeled_tile_yields(plot).production;
        let steam = paid(&g);
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_ELIZABETH".to_string());
        assert_eq!(job(&g), 0.0);
        assert_eq!(paid(&g) + extra, steam);
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_VICTORIA_ALT".to_string());
        g.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("diamonds"));
        assert_eq!(job(&g), 0.0);
    }
}

#[cfg(any())]
fn only_league_yongle_feeds_an_adjacent_pair_of_walls() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, plot, beside) = land_of("China");
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let wall = crate::name!("great_wall");
        g.map.tiles.get_mut(&plot).unwrap().improvement = Some(wall);
        let food = |g: &Game| g.modeled_tile_yields(plot).food;
        let baseline = food(&g);
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_YONGLE".to_string());
        assert_eq!(food(&g), baseline);
        let next = g
            .nbrs(plot)
            .into_iter()
            .find(|&at| g.wdist(at, beside) == 2 && g.city_at(at).is_none())
            .unwrap();
        for neighbor in [beside, next] {
            g.map.tiles.get_mut(&neighbor).unwrap().improvement = Some(wall);
            assert_eq!(food(&g), baseline + if base.uses_bbg() { 1.0 } else { 0.0 });
        }
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_QIN".into());
        assert_eq!(food(&g), baseline);
    }
}

#[cfg(any())]
fn the_bull_moose_is_paid_for_a_breathtaking_view() {
    let paid = |leader: &str, appeal: i32, beside: &[&str]| {
        let (mut g, plot, _) = land_of("America");
        Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.to_string());
        for (at, what) in g.nbrs(plot).into_iter().zip(beside) {
            let tile = g.map.tiles.get_mut(&at).unwrap();
            match *what {
                "forest" => tile.feature = Some(Name::new(what)),
                "mountain" => tile.terrain = Name::new(what),
                _ => tile.wonder = Some(Name::new(what)),
            }
        }
        Arc::make_mut(&mut g.observed_appeal).insert(plot, appeal);
        g.board_written();
        let paid = g.modeled_tile_yields(plot);
        (paid.science, paid.culture)
    };
    let his = "LEADER_T_ROOSEVELT";
    assert_eq!(paid(his, 4, &[]), (0.0, 0.0));
    assert_eq!(paid(his, 4, &["mountain", "mountain"]), (2.0, 0.0));
    assert_eq!(paid(his, 4, &["forest", "pyramids"]), (0.0, 2.0));
    assert_eq!(paid(his, 5, &["forest", "mountain"]), (2.0, 2.0));
    assert_eq!(paid(his, 3, &["forest", "mountain"]), (0.0, 0.0));
    let rider = "LEADER_T_ROOSEVELT_ROUGHRIDER";
    assert_eq!(paid(rider, 5, &["forest", "mountain"]), (0.0, 0.0));
}
