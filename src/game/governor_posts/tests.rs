use super::*;

/// Suleiman (0), Rome (1) and a city-state (2) on open grass, all met and seen:
/// two cities of Suleiman's, Rome's Capital and second city, the city-state.
struct Table {
    game: Game,
    home: u32,
    second: u32,
    capital: u32,
    province: u32,
    minor: u32,
}

fn table() -> Table {
    let mut game = Game::new_full(2, 60, 30, 86_941, 200, 1, false);
    let units: Vec<u32> = game.units.keys().copied().collect();
    for unit in units {
        game.remove_unit(unit);
    }
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    game.cities.clear();
    for &pos in &everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let state = (game.players.iter())
        .position(|player| player.is_city_state())
        .unwrap();
    let mut place = |owner: usize, col: i32, row: i32| {
        game.place_city(owner, hex::offset_to_axial(col, row), None)
    };
    let (home, second) = (place(0, 10, 12), place(0, 16, 12));
    let (capital, province) = (place(1, 22, 12), place(1, 28, 12));
    let minor = place(state, 16, 22);
    for (pid, civ) in [(0, "Ottomans"), (1, "Rome")] {
        game.players[pid].civ = civ.into();
        game.players[pid].alive = true;
    }
    game.players[state].alive = true;
    game.players[0].explored.extend(everywhere);
    game.players[0].met.extend([1, state]);
    game.players[0]
        .counters
        .insert("district_governor_titles".into(), 13);
    game.turn = 50;
    game.current = 0;
    Table {
        game,
        home,
        second,
        capital,
        province,
        minor,
    }
}

/// Ibrahim in `city`, established, with `promotions`.
fn seat(game: &mut Game, city: u32, promotions: &[&str]) {
    game.players[0].governor_roster.insert(
        "ibrahim".to_string(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: promotions.iter().map(|name| name.to_string()).collect(),
        },
    );
    game.sync_governor_cities(0);
    assert!(game.governor_established(0, "ibrahim"));
}

fn posts(game: &Game, governor: &str) -> BTreeSet<u32> {
    game.legal_actions(0)
        .into_iter()
        .filter_map(|action| match action {
            Action::AppointGovernor {
                governor: name,
                city,
            } if name == governor => Some(city),
            _ => None,
        })
        .collect()
}

#[cfg(any())]
fn ibrahim_serves_suleiman_alone() {
    for (civ, leader, his) in [
        ("Ottomans", None, true),
        ("Ottomans", Some("LEADER_SULEIMAN"), true),
        ("Ottomans", Some("LEADER_SULEIMAN_ALT"), false),
        ("Rome", None, false),
    ] {
        let Table { mut game, home, .. } = table();
        game.players[0].civ = civ.into();
        if let Some(leader) = leader {
            Arc::make_mut(&mut Arc::make_mut(&mut game.host).observed_leader_types)
                .insert(0, leader.to_string());
        }
        assert_eq!(!posts(&game, "ibrahim").is_empty(), his, "{civ} {leader:?}");
        assert_eq!(game.do_appoint_governor(0, "ibrahim", home).is_ok(), his);
        assert!(!posts(&game, "victor").is_empty());
    }
}

/// `AssignCityState` and `AssignToMajor`.
#[cfg(any())]
fn only_amani_and_ibrahim_are_sent_abroad() {
    let t = table();
    let ours = [t.home, t.second];
    assert_eq!(posts(&t.game, "victor"), ours.into());
    assert_eq!(
        posts(&t.game, "amani"),
        [t.home, t.second, t.minor].into(),
        "a city-state"
    );
    assert_eq!(
        posts(&t.game, "ibrahim"),
        [t.home, t.second, t.minor, t.capital].into(),
        "and the Capital of a major, not its other cities"
    );
    for (governor, city, sent) in [
        ("victor", t.minor, false),
        ("amani", t.minor, true),
        ("amani", t.capital, false),
        ("ibrahim", t.minor, true),
        ("ibrahim", t.capital, true),
        ("ibrahim", t.province, false),
    ] {
        let mut game = t.game.clone();
        let done = game.do_appoint_governor(0, governor, city);
        assert_eq!(done.is_ok(), sent, "{governor} to {city}: {done:?}");
        if sent {
            game.turn += 10;
            assert_eq!(game.established_governor_city(0, governor), Some(city));
        }
    }
}

#[cfg(any())]
fn a_governor_goes_only_where_the_player_has_met_and_seen_and_is_at_peace() {
    let t = table();
    let state = t.game.cities[&t.minor].owner;
    for (governor, city, host) in [("amani", t.minor, state), ("ibrahim", t.capital, 1)] {
        let name = Name::new(governor);
        assert!(t.game.may_post_governor(0, name, city));
        let mut unmet = t.game.clone();
        unmet.players[0].met.remove(&host);
        let mut unseen = t.game.clone();
        let center = unseen.cities[&city].pos;
        unseen.players[0].explored.remove(&center);
        let mut foe = t.game.clone();
        foe.at_war.insert((0, host));
        for (mut game, why) in [(unmet, "unmet"), (unseen, "unseen"), (foe, "at war")] {
            assert!(!game.may_post_governor(0, name, city), "{governor} {why}");
            assert!(!posts(&game, governor).contains(&city), "{governor} {why}");
            assert!(game.do_appoint_governor(0, governor, city).is_err());
        }
    }
}

/// Amani in the city-state's city, established and with her last promotion.
fn amani_among_them(t: &Table) -> (Game, usize) {
    let mut game = t.game.clone();
    let amani = GovernorState {
        city: Some(t.minor),
        assigned_turn: 0,
        disabled_until: 0,
        promotions: BTreeSet::from(["puppeteer".to_string()]),
    };
    (game.players[0].governor_roster).insert("amani".to_string(), amani);
    let state = game.cities[&t.minor].owner;
    assert_eq!(
        game.established_governor_city(0, crate::name!("amani")),
        Some(t.minor)
    );
    assert_eq!(game.suzerain_of(state), Some(0), "four Envoys by herself");
    (game, state)
}

#[cfg(any())]
fn war_with_a_city_state_sends_amani_home_and_leaves_her_free_to_go_elsewhere() {
    let t = table();
    let post = |game: &Game| game.players[0].governor_roster["amani"].city;

    // Their own war: nobody leads a city-state they are fighting.
    let (mut game, state) = amani_among_them(&t);
    game.do_declare_war(0, state).unwrap();
    assert!(game.is_at_war(0, state));
    assert_eq!((post(&game), game.suzerain_of(state)), (None, None));
    assert!(game.do_reassign_governor(0, "amani", t.minor).is_err());
    game.do_reassign_governor(0, "amani", t.home).unwrap();
    assert_eq!(post(&game), Some(t.home));

    // The Suzerain's war, and a war with somebody else.
    for (envoys, stays) in [(9, false), (0, true)] {
        let (mut game, state) = amani_among_them(&t);
        game.set_envoys(1, state, envoys);
        game.do_declare_war(0, 1).unwrap();
        assert_eq!(game.is_at_war(0, state), !stays);
        assert_eq!(post(&game), stays.then_some(t.minor), "{envoys} Envoys");
    }

    // The city-state takes an enemy for its Suzerain while the war goes on.
    let (mut game, state) = amani_among_them(&t);
    game.do_declare_war(0, 1).unwrap();
    game.recall_governors_from_enemies();
    assert_eq!(post(&game), Some(t.minor));
    game.set_envoys(1, state, 9);
    game.recall_governors_from_enemies();
    assert_eq!(post(&game), None);
}

/// No recorded game shows a war with Ibrahim's host.
#[cfg(any())]
fn ibrahim_keeps_his_post_in_a_capital_through_a_war() {
    let t = table();
    let mut game = t.game.clone();
    seat(&mut game, t.capital, &[]);
    game.do_declare_war(0, 1).unwrap();
    assert_eq!(
        game.players[0].governor_roster["ibrahim"].city,
        Some(t.capital)
    );
}

/// `PASHA_BONUS_UNIT_PRODUCTION`.
#[cfg(any())]
fn pasha_hurries_the_military_units_of_his_city() {
    let Table {
        mut game,
        home,
        second,
        ..
    } = table();
    let rate = |game: &Game, city: u32, unit: &str| {
        let unit = Name::new(unit);
        game.item_prod_mult(0, city, Some(&Item::Unit { unit }))
    };
    let before = [
        rate(&game, home, "warrior"),
        rate(&game, home, "builder"),
        rate(&game, second, "warrior"),
    ];
    seat(&mut game, home, &[]);
    assert!((rate(&game, home, "warrior") - before[0] - 0.2).abs() < 1e-9);
    assert_eq!(rate(&game, home, "builder"), before[1]);
    assert_eq!(rate(&game, second, "warrior"), before[2]);
}

#[cfg(any())]
fn head_falconer_and_serasker_strengthen_his_players_units() {
    let Table {
        mut game,
        home,
        second,
        capital,
        ..
    } = table();
    let spot = |game: &Game, city: u32| game.map.neighbors(game.cities[&city].pos)[0];
    seat(&mut game, home, &["head_falconer"]);
    assert_eq!(game.governor_unit_bonus(0, spot(&game, home)), 5.0);
    assert_eq!(game.governor_unit_bonus(0, spot(&game, second)), 0.0);

    // Ten tiles from his city, and eleven.
    let near = hex::offset_to_axial(20, 12);
    let far = hex::offset_to_axial(21, 12);
    let center = game.cities[&home].pos;
    assert_eq!([near, far].map(|pos| game.wdist(center, pos)), [10, 11]);
    for (kind, theirs) in [("swordsman", 0), ("catapult", 0), ("swordsman", 1)] {
        for (pos, worth) in [(near, 10.0), (far, 0.0)] {
            let unit = game.spawn_unit(kind, theirs, pos);
            let against = |game: &Game| {
                let bases = game.city_pair_bases(unit, capital).unwrap();
                [bases.0, bases.1]
            };
            seat(&mut game, home, &["head_falconer"]);
            let without = against(&game);
            seat(&mut game, home, &["serasker"]);
            let with = against(&game);
            let worth = if theirs == 0 { worth } else { 0.0 };
            for side in 0..2 {
                assert_eq!(with[side] - without[side], worth, "{kind} of {theirs}");
            }
            game.remove_unit(unit);
        }
    }
}

/// `KHASS_ODA_BASHI_ADJUST_ALLIANCE_POINTS`, 2 of the quarters a point has.
#[cfg(any())]
fn khass_oda_bashi_adds_half_an_alliance_point_in_an_allied_capital() {
    let t = table();
    let gained = |city: u32, promotions: &[&str]| {
        let mut game = t.game.clone();
        let alliance = AllianceState {
            kind: "military".into(),
            points: 0.0,
            level: 1,
            ends: game.turn + 30,
        };
        game.players[0].alliances.insert(1, alliance.clone());
        game.players[1].alliances.insert(0, alliance);
        seat(&mut game, city, promotions);
        game.process_diplomacy(0);
        assert_eq!(
            game.players[0].alliances[&1].points,
            game.players[1].alliances[&0].points
        );
        game.players[0].alliances[&1].points
    };
    let plain = gained(t.capital, &["head_falconer"]);
    let all = ["head_falconer", "khass_oda_bashi"];
    assert_eq!(gained(t.capital, &all), plain + 0.5);
    assert_eq!(gained(t.home, &all), plain);
    assert_eq!(gained(t.minor, &all), plain);
}

/// `CAPOU_AGHA_ADJUST_GRIEVANCES`.
#[cfg(any())]
fn capou_agha_takes_one_more_grievance_a_turn_off_his_host() {
    let t = table();
    let left = |city: u32, promotions: &[&str]| {
        let mut game = t.game.clone();
        game.players[1].grievances.insert(0, 100.0);
        game.players[0].grievances.insert(1, 100.0);
        seat(&mut game, city, promotions);
        game.process_diplomacy(1);
        game.process_diplomacy(0);
        (
            game.players[1].grievances[&0],
            game.players[0].grievances[&1],
        )
    };
    let plain = left(t.capital, &["serasker"]);
    let all = ["serasker", "capou_agha"];
    assert_eq!(left(t.capital, &all), (plain.0 - 1.0, plain.1));
    assert_eq!(left(t.home, &all), plain);
}

/// `GRAND_VIZIER_ADJUST_IGNORE_CULTURAL_IDENTITY`.
#[cfg(any())]
fn the_grand_vizier_silences_every_city_of_his_host() {
    let mut t = table();
    // Only a civilization that has met a city's owner presses on it.
    t.game.players[0].met.insert(1);
    t.game.players[1].met.insert(0);
    let pressed = |game: &Game, pid: usize, source: u32| {
        game.citizen_pressure_source(pid, &game.cities[&source], None)
            .is_some()
    };
    let all = ["serasker", "capou_agha", "grand_vizier"];
    for (city, promotions, silent) in [
        (t.capital, &all[..], true),
        (t.capital, &all[..2], false),
        (t.home, &all[..], false),
    ] {
        let mut game = t.game.clone();
        seat(&mut game, city, promotions);
        for source in [t.capital, t.province] {
            assert_eq!(pressed(&game, 0, source), !silent);
        }
        assert!(pressed(&game, 0, t.home), "our own cities still count");
        assert!(pressed(&game, 1, t.home), "and still press on his host's");
        let loyalty = |game: &Game| game.city_loyalty_per_turn(&game.cities[&t.second]);
        assert_eq!(loyalty(&game) > loyalty(&t.game), silent, "{promotions:?}");
    }
}

#[cfg(any())]
fn the_host_losing_its_capital_sends_ibrahim_home() {
    let Table {
        mut game, capital, ..
    } = table();
    seat(&mut game, capital, &["serasker"]);
    let state = game.players.len() - 1;
    game.cities.get_mut(&capital).unwrap().owner = state;
    game.players[state].is_barbarian = true;
    game.players[state].is_minor = true;
    assert_eq!(game.established_governor_city(0, "ibrahim"), None);
    assert_eq!(
        game.vizier_effect_on(0, 1, crate::name!("host_grievance_fade")),
        0.0
    );
}

/// "You have appointed all available Governors": the seven of everybody, for Suleiman too.
#[cfg(any())]
fn the_moments_of_governors_leave_ibrahim_out() {
    for civ in ["Rome", "Ottomans"] {
        let Table { mut game, home, .. } = table();
        game.players[0].civ = civ.into();
        let earned = |game: &Game, moment: &str| {
            let key = format!("historic_moment_awards:{moment}");
            game.players[0].counters.get(&key).copied().unwrap_or(0)
        };
        let all = "MOMENT_GOVERNOR_ALL_APPOINTED_FIRST";
        let full = "MOMENT_GOVERNOR_FULLY_PROMOTED_FIRST";
        if civ == "Ottomans" {
            game.do_appoint_governor(0, "ibrahim", home).unwrap();
            let promotions = game.rules.governors["ibrahim"].promotions.clone();
            for _ in 0..promotions.len() {
                for promotion in promotions.keys() {
                    let _ = game.do_promote_governor(0, "ibrahim", promotion.as_str());
                }
            }
            let held = game.players[0].governor_roster["ibrahim"].promotions.len();
            assert_eq!(held, promotions.len());
        }
        let everyone: Vec<Name> = (game.rules.governors.iter())
            .filter(|(_, spec)| spec.unique_to.is_none())
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(everyone.len(), 7);
        for governor in everyone {
            assert_eq!(earned(&game, all), 0, "{civ}");
            game.do_appoint_governor(0, governor.as_str(), home)
                .unwrap();
        }
        assert_eq!((earned(&game, all), earned(&game, full)), (1, 0), "{civ}");
    }
}

/// The turns until `governor`, sent to `city` on `turn`, is established there.
fn settles_in(game: &mut Game, governor: &str, city: u32, turn: u32) -> u32 {
    game.turn = turn;
    game.do_reassign_governor(0, governor, city).unwrap();
    while game.established_governor_city(0, governor) != Some(city) {
        game.turn += 1;
    }
    let took = game.turn - turn;
    game.turn = turn;
    took
}

/// `709f94`: a turn away takes back one turn of those served, and of 427 returns
/// in the logs 424 went so.
#[cfg(any())]
fn a_governor_who_comes_back_soon_is_established_sooner() {
    let Table {
        mut game,
        home,
        second,
        ..
    } = table();
    game.do_appoint_governor(0, "pingala", home).unwrap();
    // Ten turns at home count for the five it takes. Away for two of them.
    assert_eq!(settles_in(&mut game, "pingala", second, 60), 5);
    assert_eq!(settles_in(&mut game, "pingala", home, 62), 2);
    // Two turns in the second city, one away: one is left.
    assert_eq!(settles_in(&mut game, "pingala", second, 63), 4);
    // Four at home by then, and all forgotten after as many turns.
    assert_eq!(settles_in(&mut game, "pingala", home, 67), 5);
    // Whoever is turned out by another keeps the same memory.
    game.turn = 75;
    game.do_appoint_governor(0, "magnus", home).unwrap();
    assert_eq!(game.players[0].governor_roster["pingala"].city, None);
    assert_eq!(settles_in(&mut game, "pingala", home, 76), 1);
    // A city that has been another's is a new one.
    game.turn = 80;
    game.do_reassign_governor(0, "pingala", second).unwrap();
    game.transfer_city(home, 1, true);
    game.transfer_city(home, 0, true);
    assert_eq!(settles_in(&mut game, "pingala", home, 81), 5);
}
