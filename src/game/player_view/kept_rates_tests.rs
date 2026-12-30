//! What a view reads of a city from before must follow everything the yields depend on.

use super::*;

/// Two majors with a city each, in contact, and a city-state with one.
fn board() -> (Game, u32, u32, usize) {
    let mut g = Game::new_full(2, 40, 26, 379_302, 500, 1, false);
    let minor = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
    let found = |g: &mut Game, pid: usize| {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .expect("fixture: a settler");
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None)
    };
    let (home, away) = (found(&mut g, 0), found(&mut g, 1));
    if g.player_city_ids(minor).is_empty() {
        found(&mut g, minor);
    }
    g.record_contact(0, 1);
    g.record_contact(0, minor);
    (g, home, away, minor)
}

/// What `cid` makes, derived with nothing kept.
fn fresh(g: &Game, cid: u32) -> Yields {
    let mut clean = g.clone();
    clean.board_written();
    clean.city_yields(cid)
}

#[test]
fn a_view_pays_the_routes_of_an_empire_that_has_become_culturally_dominant() {
    let (mut g, home, away, _) = board();
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    g.players[1].culture_lifetime = 10_000.0;
    assert!(!g.culturally_dominates(0, 1));
    let before = g.player_decision_view(0).city_yields(home);
    assert_eq!(before, fresh(&g, home));

    g.players[0].targeted_tourism.insert(1, 1_000_000.0);
    assert!(g.culturally_dominates(0, 1), "fixture: dominant");
    let now = fresh(&g, home);
    assert!(now.gold > before.gold, "{} {}", now.gold, before.gold);
    assert_eq!(g.player_decision_view(0).city_yields(home), now);
}

#[test]
fn a_view_pays_a_city_state_for_what_its_suzerain_learns_to_see() {
    let (mut g, _, _, minor) = board();
    let city = g.player_city_ids(minor)[0];
    let center = g.cities[&city].pos;
    let plots = g.cities[&city].owned_tiles.clone();
    for plot in plots.into_iter().filter(|&plot| plot != center) {
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = Some(crate::name!("aluminum"));
        tile.improvement = Some(crate::name!("mine"));
    }
    g.players[0].envoys = vec![(minor, 6)];
    assert_eq!(g.suzerain_of(minor), Some(0));
    let told = |g: &Game| {
        let view = g.player_decision_view(0);
        view.public_science_and_culture(minor).0 + view.observed_yield_adjustments[&minor].science
    };
    let before = g.public_science_and_culture(minor).0;
    assert!((told(&g) - before).abs() < 1e-9);

    g.players[0].techs.insert(crate::name!("radio"));
    let now = g.public_science_and_culture(minor).0;
    assert!(now > before, "Aluminum pays Science: {before} {now}");
    assert!((told(&g) - now).abs() < 1e-9, "{} {now}", told(&g));
}

/// Three league leaders are paid in one city by the districts of another: Stanislaw by an
/// Encampment's buildings, Trisong Detsen near his mountains, Maria Theresa by her Capital's.
#[test]
fn a_view_follows_the_districts_that_pay_a_league_leader_in_another_city() {
    for (civ, leader, kind, building) in [
        (
            "Poland",
            "LEADER_JFD_STANISLAW",
            "encampment",
            Some("barracks"),
        ),
        ("Tibet", "LEADER_SUK_TRISONG_DETSEN", "campus", None),
        ("Austria", "LEADER_MER_MARIA_THERESA", "campus", None),
    ] {
        let (mut g, home, _, _) = board();
        g.base_ruleset = BaseRuleset::CplPractice;
        g.players[0].civ = civ.to_string();
        Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.to_string());
        let key = |g: &Game| {
            g.player_decision_view(0);
            let rates = g.query_memo.public_city_rates.borrow();
            rates.entries[0]
                .as_ref()
                .unwrap()
                .stamps
                .shared_cities_stamp
        };
        let center = g.cities[&home].pos;
        let mut plots = g.cities[&home].owned_tiles.clone().into_iter();
        let plot = plots.find(|&plot| plot != center).unwrap();
        g.map.tiles.get_mut(&plot).unwrap().district = Some(Name::new(kind));
        let mut before = key(&g);
        let city = g.cities.get_mut(&home).unwrap();
        city.districts.insert(Name::new(kind), plot);
        if let Some(building) = building {
            let raised = key(&g);
            assert_ne!(raised, before, "{leader}: a district");
            before = raised;
            let city = g.cities.get_mut(&home).unwrap();
            city.buildings.push(Name::new(building));
        }
        let now = key(&g);
        assert_ne!(now, before, "{leader}");
        g.map.tiles.get_mut(&plot).unwrap().pillaged = true;
        assert_ne!(key(&g), now, "{leader}: a pillaged district pays nothing");
    }
}

#[test]
fn a_view_notices_a_soldier_leave_the_encampment() {
    let (mut g, home, _, _) = board();
    let center = g.cities[&home].pos;
    let mut plots = g.cities[&home].owned_tiles.clone().into_iter();
    let fort = plots.find(|&plot| plot != center).unwrap();
    g.map.tiles.get_mut(&fort).unwrap().district = Some(crate::name!("encampment"));
    let city = g.cities.get_mut(&home).unwrap();
    city.districts.insert(crate::name!("encampment"), fort);
    city.encampment_hp = 100;
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    let soldier = g.spawn_unit("warrior", 0, fort);
    g.players[0].policies.insert(crate::name!("retainers"));
    let paid = |g: &Game| g.city_local_amenities(&g.cities[&home]);
    let key = |g: &Game| {
        g.player_decision_view(0);
        let rates = g.query_memo.public_city_rates.borrow();
        rates.entries[0].as_ref().unwrap().stamps.stamp
    };

    let (guarded, before) = (paid(&g), key(&g));
    assert_eq!(key(&g), before, "nothing changed");
    g.remove_unit(soldier);
    assert_eq!(paid(&g), guarded - 1, "Retainers pays for the Encampment");
    assert_ne!(key(&g), before, "what was kept would answer for it");
}

#[test]
fn a_view_pays_peters_routes_for_a_technology_that_pays_nothing_itself() {
    let (mut g, home, away, _) = board();
    g.players[0].civ = "Russia".into();
    g.players[1].civ = "Rome".into();
    g.routes.push(TradeRoute {
        origin: home,
        dest: away,
        owner: 0,
        ends: g.turn + 30,
    });
    let before = g.player_decision_view(0).city_yields(home);
    assert_eq!(before, fresh(&g, home));

    let sailing = crate::name!("celestial_navigation");
    g.players[1].techs.insert(sailing);
    let ahead = fresh(&g, home);
    assert_eq!(ahead.science, before.science + 1.0);
    assert_eq!(g.player_decision_view(0).city_yields(home), ahead);

    g.players[0].techs.insert(sailing);
    assert_eq!(fresh(&g, home).science, before.science);
    let level = g.player_decision_view(0).city_yields(home);
    assert_eq!(level.science, before.science);
}

#[test]
fn a_city_whose_luxuries_were_not_known_is_not_one_without_any() {
    let (g, home, _, _) = board();
    g.player_decision_view(0);
    let kept = |g: &Game| {
        let rates = g.query_memo.public_city_rates.borrow();
        let entry = rates.entries[0].as_ref().unwrap();
        (entry.stamps, entry.per_city[0])
    };
    let (stamps, (city, signature, known, yields)) = kept(&g);
    assert_eq!((city, known), (home, Some(0)));

    g.store_own_city_cache(0, stamps, &[(home, signature)], None, &[home], &[yields]);
    assert_eq!(kept(&g).1 .2, None);
}

/// Map 20261230183 of the rule checker: a city-state had an Ice Hockey Rink, and Canada
/// finished a Stadium beside it.
#[test]
fn a_view_pays_a_rink_for_the_stadium_another_empire_finishes_beside_it() {
    let (mut g, home, away, _) = board();
    g.players[0].civ = "Canada".to_string();
    let (center, plots) = (g.cities[&away].pos, g.cities[&away].owned_tiles.clone());
    for plot in plots.iter().filter(|&&plot| plot != center) {
        let mut land = crate::world::Tile::new(*plot);
        land.terrain = crate::name!("grassland");
        land.owner_city = Some(away);
        *g.map.tiles.get_mut(plot).unwrap() = land;
    }
    let rink = *plots.iter().find(|&&plot| plot != center).unwrap();
    g.map.tiles.get_mut(&rink).unwrap().improvement = Some(crate::name!("ice_hockey_rink"));
    g.cities.get_mut(&away).unwrap().pop = plots.len() as i32;
    let complex = (g.nbrs(rink).into_iter()).find(|&at| at != center).unwrap();
    let tile = g.map.tiles.get_mut(&complex).unwrap();
    tile.owner_city = Some(home);
    tile.district = Some(crate::name!("entertainment_complex"));
    g.cities
        .get_mut(&away)
        .unwrap()
        .owned_tiles
        .retain(|&at| at != complex);
    let city = g.cities.get_mut(&home).unwrap();
    city.owned_tiles.push(complex);
    (city.districts).insert(crate::name!("entertainment_complex"), complex);
    city.buildings.push(crate::name!("arena"));
    city.buildings.push(crate::name!("zoo"));
    let kept = |g: &Game| {
        g.player_decision_view(0);
        let rates = g.query_memo.public_city_rates.borrow();
        rates.entries[1].as_ref().unwrap().per_city[0].3
    };
    let before = kept(&g);
    assert_eq!(before, fresh(&g, away));

    let stadium = crate::name!("stadium");
    g.cities.get_mut(&home).unwrap().buildings.push(stadium);
    let paid = kept(&g);
    assert!(paid.culture > before.culture, "{paid:?} {before:?}");
    assert_eq!(paid, fresh(&g, away));

    let city = g.cities.get_mut(&home).unwrap();
    city.pillaged_buildings.insert(stadium);
    assert_eq!(kept(&g), before, "a pillaged Stadium pays nothing");
}
