use super::*;

/// Three seats on flat grass, a city each: 0 at (10, 12), 1 at (16, 12) and 2
/// far off at (40, 12). Everyone has met, nobody has a unit.
fn board(civ: &str, leader: Option<&str>) -> (Game, [u32; 3]) {
    let mut g = Game::new_full(3, 60, 24, 77_310, 200, 0, false);
    for pid in 0..3 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let cities = [(10, 12), (16, 12), (40, 12)];
    let mut ids = [0; 3];
    for (pid, pos) in cities.into_iter().enumerate() {
        ids[pid] = g.place_city(pid, pos, None);
    }
    for (pid, name) in [civ, "Egypt", "Sumeria"].into_iter().enumerate() {
        g.players[pid].civ = name.to_string();
    }
    if let Some(leader) = leader {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
    }
    (g, ids)
}

fn boosts(g: &Game) -> (usize, usize) {
    let player = &g.players[0];
    (player.boosted_techs.len(), player.boosted_civics.len())
}

#[cfg(any())]
fn a_mongolian_post_stands_as_the_route_starts_and_outlasts_it() {
    let (mut g, [_, egypt, _]) = board("Mongolia", None);
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    let before = g.diplomatic_visibility(0, 1);
    let trader = g.spawn_unit("trader", 0, (10, 12));
    g.do_trade_route(0, trader, egypt).unwrap();
    // A level for the route and one for the post, as the live game shows.
    assert_eq!(g.diplomatic_visibility(0, 1), before + 2.0);
    g.routes.clear();
    assert_eq!(g.diplomatic_visibility(0, 1), before + 1.0);
    assert_eq!(g.diplomatic_visibility(0, 2), before);
    // The route's end finds the post there already.
    g.establish_trading_post(0, egypt);
    assert_eq!(g.diplomatic_visibility(0, 1), before + 1.0);

    let (mut rome, [_, egypt, _]) = board("Rome", None);
    rome.plant_ortoo_post(0, egypt);
    assert!(!rome.players[0]
        .counters
        .contains_key(&format!("trading_post_city:{egypt}")));
    rome.establish_trading_post(0, egypt);
    assert_eq!(rome.diplomatic_visibility(0, 1), before);
}

#[cfg(any())]
fn a_live_board_leaves_the_post_to_the_host() {
    let (mut g, [_, egypt, _]) = board("Mongolia", Some("LEADER_KUBLAI_KHAN_MONGOLIA"));
    g.host_observed = Arc::new(BTreeSet::from([(10, 12)]));
    g.plant_ortoo_post(0, egypt);
    assert_eq!(boosts(&g), (0, 0));
    g.host_observed = Default::default();
    g.plant_ortoo_post(0, egypt);
    assert_eq!(boosts(&g), (1, 1));
}

#[cfg(any())]
fn kublai_is_boosted_once_for_each_civilization() {
    for (civ, leader) in [
        ("Mongolia", "LEADER_KUBLAI_KHAN_MONGOLIA"),
        ("China", "LEADER_KUBLAI_KHAN_CHINA"),
    ] {
        let (mut g, [_, egypt, sumeria]) = board(civ, Some(leader));
        g.establish_trading_post(0, egypt);
        assert_eq!(boosts(&g), (1, 1), "{leader}");
        g.establish_trading_post(0, egypt);
        assert_eq!(boosts(&g), (1, 1), "{leader}");
        g.establish_trading_post(0, sumeria);
        assert_eq!(boosts(&g), (2, 2), "{leader}");
    }
    let (mut genghis, [_, egypt, _]) = board("Mongolia", None);
    genghis.establish_trading_post(0, egypt);
    assert_eq!(boosts(&genghis), (0, 0));
}

/// Room for Writings in seat 0's city.
fn open_a_library(g: &mut Game, cid: u32) {
    g.cities
        .get_mut(&cid)
        .unwrap()
        .wonders
        .insert(crate::name!("great_library"), (9, 12));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("palace"));
}

fn hang_three_works(g: &mut Game) {
    for _ in 0..3 {
        g.grant_great_work(0, "writing", 1, "homer");
    }
}

#[cfg(any())]
fn each_great_work_of_eleanors_takes_a_loyalty_from_cities_near_by() {
    for leader in ["LEADER_ELEANOR_FRANCE", "LEADER_ELEANOR_ENGLAND"] {
        let (mut g, [paris, egypt, sumeria]) = board("France", Some(leader));
        open_a_library(&mut g, paris);
        for (one, other) in [(0, 1), (1, 0), (0, 2), (2, 0)] {
            g.players[one].met.insert(other);
        }
        let near = g.city_loyalty_per_turn(&g.cities[&egypt]);
        let far = g.city_loyalty_per_turn(&g.cities[&sumeria]);
        let own = g.city_loyalty_per_turn(&g.cities[&paris]);
        hang_three_works(&mut g);
        let housed: usize = g
            .housed_great_works(0)
            .values()
            .flat_map(|works| works.values())
            .sum();
        assert_eq!(housed, 3);
        assert_eq!(g.city_loyalty_per_turn(&g.cities[&egypt]), near - 3.0);
        assert_eq!(g.city_loyalty_per_turn(&g.cities[&sumeria]), far);
        assert_eq!(g.city_loyalty_per_turn(&g.cities[&paris]), own);
        // One context for the whole empire reads the same.
        let ctx = g.loyalty_empire_ctx(1);
        assert_eq!(
            g.city_loyalty_per_turn_with_ctx(&g.cities[&egypt], Some(&ctx)),
            near - 3.0
        );
    }
    let (mut catherine, [paris, egypt, _]) = board("France", None);
    open_a_library(&mut catherine, paris);
    let near = catherine.city_loyalty_per_turn(&catherine.cities[&egypt]);
    hang_three_works(&mut catherine);
    assert_eq!(
        catherine.city_loyalty_per_turn(&catherine.cities[&egypt]),
        near
    );
}

#[cfg(any())]
fn a_city_that_falls_to_eleanors_pressure_is_never_a_free_city() {
    let fall = |leader: Option<&str>| {
        let (mut g, [paris, egypt, _]) = board("France", leader);
        // Only a civilization that has met a city's owner presses on it.
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.cities.get_mut(&paris).unwrap().pop = 20;
        let city = g.cities.get_mut(&egypt).unwrap();
        city.pop = 1;
        city.loyalty = 0.5;
        city.is_capital = false;
        assert!(g.city_loyalty_per_turn(&g.cities[&egypt]) < -0.5);
        g.process_loyalty(1);
        let city = &g.cities[&egypt];
        (g.players[city.owner].is_free_city, city.owner, city.loyalty)
    };
    assert_eq!(fall(Some("LEADER_ELEANOR_FRANCE")), (false, 0, 100.0));
    assert!(fall(None).0);
}

#[cfg(any())]
fn eleanor_takes_only_what_she_presses_on_hardest() {
    let (g, _) = board("France", Some("LEADER_ELEANOR_FRANCE"));
    assert_eq!(
        g.court_claims(&BTreeMap::from([(0, 5.0), (2, 3.0)])),
        Some(0)
    );
    assert_eq!(g.court_claims(&BTreeMap::from([(0, 5.0), (2, 7.0)])), None);
    assert_eq!(g.court_claims(&BTreeMap::new()), None);
}

#[cfg(any())]
fn a_mapuche_kill_shakes_the_city_whose_land_it_was_on() {
    let after = |civ: &str, age: &str, war: bool, fallen: Pos| {
        let (mut g, [_, egypt, _]) = board(civ, None);
        if war {
            g.at_war.insert((0, 1));
        }
        g.players[1].age = age.to_string();
        g.shake_city_with_a_kill(0, fallen);
        g.cities[&egypt].loyalty
    };
    let beside = (17, 12);
    assert_eq!(after("Mapuche", "normal", true, beside), 80.0);
    assert_eq!(after("Mapuche", "golden", true, beside), 60.0);
    assert_eq!(after("Mapuche", "heroic", true, beside), 60.0);
    assert_eq!(after("Mapuche", "normal", false, beside), 100.0);
    assert_eq!(after("Mapuche", "normal", true, (25, 12)), 100.0);
    assert_eq!(after("Rome", "golden", true, beside), 100.0);
}

#[cfg(any())]
fn league_lautaro_takes_fifteen_loyalty_and_twice_that_in_a_golden_age() {
    use crate::setup::BaseRuleset;
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, [home, egypt, _]) = board("Mapuche", Some("LEADER_LAUTARO"));
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        let beside = (17, 12);
        g.shake_city_with_a_kill(0, beside);
        assert_eq!(g.cities[&egypt].loyalty, 100.0);
        g.at_war.insert((0, 1));
        for (age, left) in [
            ("normal", 85.),
            ("dark", 70.),
            ("golden", 40.),
            ("heroic", 10.),
            ("normal", 0.),
        ] {
            g.players[1].age = age.to_string();
            g.shake_city_with_a_kill(0, beside);
            assert_eq!(g.cities[&egypt].loyalty, left, "{age}");
        }
        g.shake_city_with_a_kill(0, (11, 12));
        assert_eq!(g.cities[&home].loyalty, 100.0);
    }
}

#[cfg(any())]
fn an_active_encampment_opens_a_chemamull_site_only_in_lautaros_league_city() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, [home, _, _]) = board("Mapuche", None);
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        g.players[0].civics.insert(crate::name!("craftsmanship"));
        let (site, fort) = ((11, 12), (9, 12));
        let allowed = |g: &Game| {
            g.valid_improvements(0, site)
                .contains(&crate::name!("chemamull"))
        };
        g.cities.get_mut(&home).unwrap().keepsakes.appeal = 3;
        assert_eq!(g.tile_appeal(site), 3);
        assert!(!allowed(&g));
        let encampment = crate::name!("encampment");
        g.cities
            .get_mut(&home)
            .unwrap()
            .districts
            .insert(encampment, fort);
        g.map.tiles.get_mut(&fort).unwrap().district = Some(encampment);
        let expected = if rules.uses_bbg() { 4 } else { 3 };
        assert_eq!(g.tile_appeal(site), expected);
        assert_eq!(allowed(&g), rules.uses_bbg());
        assert_eq!(g.tile_appeal((17, 12)), 0);
        g.cities.get_mut(&home).unwrap().encampment_pillaged = true;
        assert_eq!(g.tile_appeal(site), 3);
        assert!(!allowed(&g));
        g.cities.get_mut(&home).unwrap().encampment_pillaged = false;
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_LAUTARO".into());
        assert_eq!(g.tile_appeal(site), expected);
        g.players[0].civ = "Rome".into();
        assert_eq!(g.tile_appeal(site), 3);
        g.players[0].civ = "Mapuche".into();
        Arc::make_mut(&mut g.observed_appeal).insert(site, 2);
        assert_eq!(g.tile_appeal(site), 2);
    }
}

#[cfg(any())]
fn mvemba_is_sent_an_apostle_of_the_citys_religion() {
    let sent = |leader: Option<&str>, district: &str, faith: Option<&str>| {
        let (mut g, [mbanza, ..]) = board("Kongo", leader);
        if let Some(faith) = faith {
            g.cities
                .get_mut(&mbanza)
                .unwrap()
                .pressure
                .insert(faith.to_string(), 5000.0);
        }
        g.send_convert_apostle(0, mbanza, Name::new(district));
        g.player_unit_ids(0)
            .into_iter()
            .map(|uid| {
                (
                    g.units[&uid].kind.to_string(),
                    g.units[&uid].religion.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let faith = Some("Buddhism");
    let apostle = vec![("apostle".to_string(), Some("Buddhism".to_string()))];
    assert_eq!(sent(None, "mbanza", faith), apostle);
    assert_eq!(sent(None, "theater_square", faith), apostle);
    assert!(sent(None, "campus", faith).is_empty());
    assert!(sent(None, "mbanza", None).is_empty());
    assert!(sent(Some("LEADER_NZINGA_MBANDE"), "mbanza", faith).is_empty());

    // Another preacher holds the city, so this one stands beside it. The second city
    // follows nothing, and the empire has no religion of its own.
    let (mut g, [mbanza, ..]) = board("Kongo", None);
    let center = g.cities[&mbanza].pos;
    g.place_city(0, (28, 12), None);
    g.spawn_unit("missionary", 0, center);
    let pressure = &mut g.cities.get_mut(&mbanza).unwrap().pressure;
    pressure.insert("Buddhism".to_string(), 5000.0);
    g.send_convert_apostle(0, mbanza, Name::new("mbanza"));
    let units = g.player_unit_ids(0).into_iter().map(|uid| &g.units[&uid]);
    let sent: Vec<_> = units.filter(|unit| unit.kind == "apostle").collect();
    assert_eq!(sent.len(), 1);
    assert_ne!(sent[0].pos, center);
    assert_eq!(sent[0].religion.as_deref(), Some("Buddhism"));
}

#[cfg(any())]
fn mvemba_builds_no_holy_site_and_attracts_no_prophet() {
    let seat = |civ: &str, leader: Option<&str>| {
        let (mut g, [city, ..]) = board(civ, leader);
        g.players[0].techs.insert(crate::name!("astrology"));
        g.players[0].techs.insert(crate::name!("writing"));
        (g, city)
    };
    let sites = |civ: &str, leader: Option<&str>, district: &str| {
        let (g, city) = seat(civ, leader);
        g.district_sites(city, Name::new(district)).len()
    };
    assert_eq!(sites("Kongo", None, "holy_site"), 0);
    assert_eq!(sites("Kongo", Some("LEADER_MVEMBA"), "holy_site"), 0);
    assert!(sites("Kongo", None, "campus") > 0);
    assert!(sites("Kongo", Some("LEADER_NZINGA_MBANDE"), "holy_site") > 0);
    assert!(sites("Rome", None, "holy_site") > 0);

    // The build menu asks by a road of its own.
    let offered = |civ: &str, leader: Option<&str>| {
        let (g, city) = seat(civ, leader);
        let menu = g.producible_items(0, city);
        assert!(menu.iter().all(|item| g.can_produce(0, city, item)));
        menu.iter()
            .any(|item| matches!(item, Item::District { district, .. } if *district == "holy_site"))
    };
    assert!(!offered("Kongo", None));
    assert!(offered("Kongo", Some("LEADER_NZINGA_MBANDE")));
    assert!(offered("Rome", None));

    let earns = |civ: &str, leader: Option<&str>, kind: &str| {
        let (g, _) = seat(civ, leader);
        g.great_person_class_earnable(0, kind)
    };
    assert!(!earns("Kongo", None, "prophet"));
    assert!(earns("Kongo", None, "writer"));
    assert!(earns("Kongo", Some("LEADER_NZINGA_MBANDE"), "prophet"));
    assert!(!earns("Maori", None, "writer"));
    assert!(earns("Maori", None, "prophet"));
    assert!(earns("Maori", None, "artist"));
    assert!(earns("Rome", None, "writer"));
}

/// The recorded Maori's Theater Squares brought 3 to 11 Writer points a turn,
/// and "excess Great Person points" paid exactly those beside their Prophet's.
#[cfg(any())]
fn the_maoris_writer_points_come_back_as_faith() {
    let faith = |civ: &str| {
        let (mut g, [city, ..]) = board(civ, None);
        let plaza = g.cities[&city].owned_tiles[1];
        g.map.tiles.get_mut(&plaza).unwrap().district = Some(crate::name!("theater_square"));
        let home = g.cities.get_mut(&city).unwrap();
        home.districts.insert(crate::name!("theater_square"), plaza);
        home.buildings.push(crate::name!("amphitheater"));
        let points = g.great_person_points_per_turn(0)["writer"];
        assert!(points > 0.0);
        g.players[0].gpp.insert("writer".to_string(), 100_000.0);
        g.process_great_people(0);
        let hired = g.players[0].gp_claimed.contains_key("writer");
        (g.unused_great_person_faith(0) / points, hired)
    };
    assert_eq!(faith("Maori"), (1.0, false));
    assert_eq!(faith("Rome"), (0.0, true));
}

#[cfg(any())]
fn cyrus_holds_an_occupied_city_with_five_loyalty_more() {
    let held = |civ: &str, leader: Option<&str>| {
        let (mut g, [_, egypt, _]) = board(civ, leader);
        g.transfer_city(egypt, 0, true);
        g.cities.get_mut(&egypt).unwrap().occupied_from = Some(1);
        g.spawn_unit("warrior", 0, (16, 12));
        g.city_loyalty_per_turn(&g.cities[&egypt])
    };
    let rome = held("Rome", None);
    assert_eq!(held("Persia", None), rome + 5.0);
    assert_eq!(held("Persia", Some("LEADER_NADER_SHAH")), rome);
}

/// What a Warrior standing in a city taken in war adds to its Loyalty a turn,
/// for a person and for an AI seat, at each difficulty.
#[cfg(any())]
fn a_persons_garrison_is_worth_what_the_difficulty_says() {
    for (difficulty, person) in [
        ("settler", 15.0),
        ("chieftain", 15.0),
        ("warlord", 8.0),
        ("prince", 8.0),
        ("king", 8.0),
        ("emperor", 5.0),
        ("immortal", 5.0),
        ("deity", 5.0),
    ] {
        for (human, worth) in [(true, person), (false, 8.0)] {
            let (mut g, [_, taken, _]) = board("Rome", None);
            g.difficulty = difficulty.to_string();
            if human {
                g.human_seats.insert(0);
            }
            {
                let city = g.cities.get_mut(&taken).unwrap();
                city.owner = 0;
                city.occupied_from = Some(1);
            }
            let empty = g.city_loyalty_per_turn(&g.cities[&taken]);
            let guard = g.spawn_unit("warrior", 0, (16, 12));
            let held = g.city_loyalty_per_turn(&g.cities[&taken]);
            assert_eq!(held - empty, worth, "{difficulty}, human seat: {human}");
            // Once the city is ceded there is no occupation left to police.
            g.cities.get_mut(&taken).unwrap().occupied_from = None;
            let ceded = g.city_loyalty_per_turn(&g.cities[&taken]);
            g.remove_unit(guard);
            assert_eq!(ceded, g.city_loyalty_per_turn(&g.cities[&taken]));
        }
    }
}

#[cfg(any())]
fn a_kept_loyalty_rate_follows_the_works_in_an_eleanors_court() {
    let (mut g, [paris, egypt, _]) = board("France", Some("LEADER_ELEANOR_FRANCE"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    open_a_library(&mut g, paris);
    let rate = |g: &Game| {
        let view = g.player_decision_view(1);
        view.city_loyalty_per_turn(&view.cities[&egypt])
    };
    let before = rate(&g);
    hang_three_works(&mut g);
    assert_eq!(rate(&g), before - 3.0);
}

/// In fifteen logged games all 8 Envoys sent along a route of ours counted twice, and
/// so did 10 to city-states that had a Trader out.
#[cfg(any())]
fn the_rough_riders_envoy_counts_twice_along_a_trade_route() {
    let sent = |leader: &str, route: Option<bool>| {
        let (mut g, [home, _, _]) = board("America", Some(leader));
        let minor = city_state_unique_tests::add_city_state(&mut g, "Kabul");
        let theirs = g.place_city(minor, (24, 12), None);
        g.record_contact(0, minor);
        if let Some(ours) = route {
            let (origin, dest, owner) = match ours {
                true => (home, theirs, 0),
                false => (theirs, home, minor),
            };
            let ends = g.turn + 20;
            g.routes.push(TradeRoute {
                origin,
                dest,
                owner,
                ends,
            });
        }
        let before = g.raw_envoys_at(0, minor);
        g.players[0].envoys_free = 1;
        g.apply(0, &Action::SendEnvoy { player: minor }).unwrap();
        g.raw_envoys_at(0, minor) - before
    };
    let rider = "LEADER_T_ROOSEVELT_ROUGHRIDER";
    assert_eq!(sent(rider, None), 1);
    assert_eq!(sent(rider, Some(true)), 2);
    assert_eq!(sent(rider, Some(false)), 2);
    assert_eq!(sent("LEADER_T_ROOSEVELT", Some(true)), 1);
}
