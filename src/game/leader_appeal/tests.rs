use super::*;

const HOME: Pos = (6, 6);
/// Two tiles from the city, so that none of its neighbours is the centre.
const SITE: Pos = (8, 6);

/// A `civ` with one city in the middle of open grassland, and a plot of the
/// city's to judge.
fn board(civ: &str) -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 591_107, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
    }
    game.players[0].civ = civ.into();
    let id = game.found_city_for(0, HOME, None);
    give(&mut game, id, SITE);
    (game, id)
}

fn give(game: &mut Game, city: u32, at: Pos) {
    tile(game, at).owner_city = Some(city);
    let owned = &mut game.cities.get_mut(&city).unwrap().owned_tiles;
    if !owned.contains(&at) {
        owned.push(at);
    }
}

fn tile(game: &mut Game, at: Pos) -> &mut crate::world::Tile {
    game.map.tiles.get_mut(&at).unwrap()
}

/// Put `feature` on `count` of the plots around `SITE`.
fn surround(game: &mut Game, feature: &str, count: usize) {
    for at in game.nbrs(SITE).into_iter().take(count) {
        tile(game, at).feature = Some(Name::new(feature));
    }
}

/// What `district` on `SITE` pays `civ` over what it pays Rome, with `woods`
/// Woods beside it. Every reader of a standing district is asked.
fn over_rome(civ: &str, district: &str, woods: usize, policies: &[&str]) -> Yields {
    let paid = |civ: &str| {
        let (mut game, id) = board(civ);
        surround(&mut game, "forest", woods);
        tile(&mut game, SITE).district = Some(Name::new(district));
        game.cities
            .get_mut(&id)
            .unwrap()
            .districts
            .insert(Name::new(district), SITE);
        for policy in policies {
            game.players[0].policies.insert((*policy).into());
        }
        assert_eq!(game.tile_appeal(SITE), woods as i32);
        let name = Name::new(district);
        let yields = game.district_yields(name, SITE);
        let mut slow = game.rules.districts[name].yields;
        slow.add(game.district_adjacency(name, SITE, None));
        assert_eq!(yields, slow, "{civ} {district}");
        let mut ledger = Yields::default();
        for line in game.district_adjacency_sources(name, SITE) {
            ledger.add(line.yields);
        }
        assert_eq!(ledger, game.district_adjacency(name, SITE, None), "{civ}");
        yields
    };
    let mut ours = paid(civ);
    ours.add_scaled(paid("Rome"), -1.0);
    ours
}

#[cfg(any())]
fn australia_is_paid_for_the_appeal_under_four_districts() {
    for (woods, earned) in [(1, 0.0), (2, 1.0), (3, 1.0), (4, 3.0), (6, 3.0)] {
        let science = over_rome("Australia", "campus", woods, &[]);
        let gold = over_rome("Australia", "commercial_hub", woods, &[]);
        let faith = over_rome("Australia", "holy_site", woods, &[]);
        let culture = over_rome("Australia", "theater_square", woods, &[]);
        assert_eq!((science.science, science.total()), (earned, earned));
        assert_eq!((gold.gold, gold.total()), (earned, earned));
        assert_eq!((faith.faith, faith.total()), (earned, earned));
        assert_eq!((culture.culture, culture.total()), (earned, earned));
        for other in ["industrial_zone", "harbor", "encampment"] {
            let paid = over_rome("Australia", other, woods, &[]);
            assert_eq!(paid, Yields::default(), "{other}");
        }
        assert_eq!(over_rome("Brazil", "campus", woods, &[]), Yields::default());
    }
}

/// The game lists the line with the adjacency lines, so the card counts it.
#[cfg(any())]
fn natural_philosophy_doubles_the_appeal_line() {
    let paid = over_rome("Australia", "campus", 4, &["natural_philosophy"]);
    assert_eq!(paid.science, 6.0);
}

/// civvis-t12-20261222T201927Z, Pedro: every plot beside Rainforest read 2 more
/// for each of those tiles that was Brazil's, on his land and off it, and
/// nothing more for a Rainforest that was not.
#[cfg(any())]
fn a_rainforest_of_brazils_raises_the_appeal_around_it() {
    for (civ, each) in [("Brazil", 1), ("Rome", -1)] {
        for ours in [true, false] {
            let (mut game, id) = board(civ);
            surround(&mut game, "jungle", 2);
            for at in game.nbrs(SITE).into_iter().take(2) {
                give(&mut game, id, at);
            }
            if !ours {
                tile(&mut game, SITE).owner_city = None;
            }
            assert_eq!(game.tile_appeal(SITE), 2 * each, "{civ} {ours}");
            // The pass over every unowned plot has to agree.
            let _memo = game.query_memo();
            game.prepare_unowned_appeal();
            assert_eq!(game.tile_appeal(SITE), 2 * each, "{civ} {ours}");
        }
        let (mut game, _) = board(civ);
        surround(&mut game, "jungle", 2);
        for at in game.nbrs(SITE).into_iter().take(2) {
            tile(&mut game, at).owner_city = None;
        }
        assert_eq!(game.tile_appeal(SITE), -2, "{civ}");
    }
}

/// The same game: 24 of 30, 48 of 60 and 96 of 120 points were taken, and one
/// patronized at 260.3 of 330 left 66.3.
#[cfg(any())]
fn pedro_gets_a_fifth_of_the_price_back() {
    for (civ, share) in [("Brazil", 0.2), ("Rome", 0.0)] {
        let (mut game, id) = board(civ);
        tile(&mut game, SITE).district = Some(crate::name!("campus"));
        let city = game.cities.get_mut(&id).unwrap();
        city.districts.insert(crate::name!("campus"), SITE);
        let kind = "scientist";
        let cost = game.gp_cost(0, kind);
        game.players[0].gpp.insert(kind.into(), cost + 5.0);
        game.claim_great_person(0, kind, None).unwrap();
        assert!((game.players[0].gpp[kind] - (5.0 + share * cost)).abs() < 1e-9);

        let cost = game.gp_cost(0, kind);
        game.players[0].gpp.insert(kind.into(), cost - 9.5);
        game.players[0].gold = 1e6;
        game.claim_great_person(0, kind, Some("gold")).unwrap();
        assert!((game.players[0].gpp[kind] - (0.5 + share * cost)).abs() < 1e-9);
    }
}

#[cfg(any())]
fn an_australian_city_on_the_coast_houses_three_more() {
    let housing = |civ: &str, coast: bool| {
        let (mut game, id) = board(civ);
        if coast {
            let beside = game.nbrs(HOME)[0];
            tile(&mut game, beside).terrain = crate::name!("coast");
        }
        game.city_housing_sources_uncached(&game.cities[&id])
            .total()
    };
    assert_eq!(housing("Australia", true) - housing("Rome", true), 3.0);
    assert_eq!(housing("Australia", false), housing("Rome", false));
}

#[cfg(any())]
fn the_ptolemaic_cleopatra_likes_her_floodplains() {
    for feature in ["floodplains", "grassland_floodplains", "plains_floodplains"] {
        for (leader, owned, each) in [
            (Some("LEADER_CLEOPATRA_ALT"), true, 1),
            (Some("LEADER_CLEOPATRA_ALT"), false, -1),
            (Some("LEADER_CLEOPATRA"), true, -1),
            (None, true, -1),
        ] {
            let (mut game, id) = board("Egypt");
            if let Some(leader) = leader {
                Arc::make_mut(&mut game.observed_leader_types).insert(0, leader.to_string());
            }
            surround(&mut game, feature, 2);
            for at in game.nbrs(SITE).into_iter().take(2) {
                if owned {
                    give(&mut game, id, at);
                } else {
                    tile(&mut game, at).owner_city = None;
                }
            }
            assert_eq!(game.tile_appeal(SITE), 2 * each, "{leader:?} {feature}");
        }
    }
}
