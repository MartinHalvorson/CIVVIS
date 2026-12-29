//! Keep the order of luxury grants and the district thresholds exact.

use super::*;

// Use the single-resource reader for every entry in the catalogue. It
// walks the holdings independently, including trades and Amani's host.
fn check_luxuries(game: &Game, pid: usize) -> BTreeSet<Name> {
    let bonuses = game.grants_city_state_unique_bonus(pid, "Buenos Aires");
    let mut expected: BTreeSet<_> = game
        .rules
        .resources
        .iter()
        .filter(|(_, spec)| spec.class == "luxury" || (bonuses && spec.class == "bonus"))
        .filter(|(name, _)| game.resource_access_count(pid, name.as_str()) > 0)
        .map(|(&name, _)| name)
        .collect();
    if game.grants_city_state_unique_bonus(pid, "Zanzibar") {
        expected.extend([crate::name!("cinnamon"), crate::name!("cloves")]);
    }
    let _scope = game.query_memo();
    assert_eq!(*game.amenity_kinds(pid), expected);
    let mut luxuries = expected.clone();
    luxuries.retain(|name| !["wheat", "stone"].contains(&name.as_str()));
    assert_eq!(game.empire_luxury_names(pid), luxuries);
    assert_eq!(game.empire_luxuries(pid), luxuries.len());
    expected
}

/// A luxury's Civilopedia page has the number of cities it serves.
#[cfg(any())]
fn a_luxurys_page_has_the_number_of_cities_it_serves() {
    let game = Game::new_full(1, 24, 16, 774_255, 120, 0, false);
    let luxuries = game.rules.resources.iter();
    let mut luxuries = luxuries.filter(|(_, spec)| spec.class == "luxury");
    let pages = crate::pedia::entries(&game.rules);
    assert!(luxuries.all(|(&id, _)| {
        let served = game.cities_served(AmenityNames::get(), id);
        let said = format!("+1 Amenity in {served} of your cities");
        let key = format!("resources/{id}");
        let page = pages.iter().find(|page| page.key == key).unwrap();
        page.facts.iter().any(|(_, words)| words.starts_with(&said))
    }));
}

#[cfg(any())]
fn luxury_candidates_include_both_sides_of_current_deals() {
    let mut game = Game::new_full(2, 26, 16, 91_780, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let pos = game.units[&settler].pos;
    game.found_city_for(0, pos, None);
    game.map.tiles.get_mut(&pos).unwrap().resource = Some(crate::name!("silk"));
    game.edit_rules().resources.get_mut("wine").unwrap().tech = Some(crate::name!("rocketry"));
    assert!(!game.resource_visible_to(0, "wine"));
    let items = |names: &[&str]| DealItems {
        resources: names.iter().map(|&name| (name.to_owned(), 1)).collect(),
        ..DealItems::default()
    };
    game.active_trade_deals.push(ActiveTradeDeal {
        id: 1,
        from: 0,
        to: 1,
        offer: items(&["silk"]),
        request: items(&["wine", "wheat", "iron", "missing"]),
        started: game.turn,
        ends: game.turn + 2,
    });
    let mine = check_luxuries(&game, 0);
    assert!(mine.contains(&crate::name!("wine")));
    assert!(!mine.contains(&crate::name!("silk")));
    assert!(!mine.contains(&crate::name!("wheat")));
    assert!(check_luxuries(&game, 1).contains(&crate::name!("silk")));
    for name in ["Buenos Aires", "Zanzibar"] {
        let minor = game.players.len();
        game.players.push(Player::new(minor, name, true));
        game.players[0].envoys.push((minor, 3));
    }
    let mine = check_luxuries(&game, 0);
    for name in ["wheat", "cinnamon", "cloves"] {
        assert!(mine.contains(&Name::new(name)));
    }
    game.active_trade_deals.push(ActiveTradeDeal {
        id: 2,
        from: 1,
        to: 0,
        offer: items(&["silk"]),
        request: items(&["wine"]),
        started: game.turn,
        ends: game.turn + 1,
    });
    let mine = check_luxuries(&game, 0);
    assert!(mine.contains(&crate::name!("silk")));
    assert!(!mine.contains(&crate::name!("wine")));
    game.turn += 1;
    assert!(check_luxuries(&game, 0).contains(&crate::name!("wine")));
    game.turn += 1;
    let mine = check_luxuries(&game, 0);
    assert!(mine.contains(&crate::name!("silk")));
    assert!(!mine.contains(&crate::name!("wheat")));
    assert!(!mine.contains(&crate::name!("wine")));
}

#[cfg(any())]
fn the_same_connected_copy_can_come_from_amani_or_suzerainty() {
    let mut game = Game::new_full(2, 26, 16, 91_780, 200, 1, false);
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    let city = game.player_city_ids(minor)[0];
    let pos = game.cities[&city].pos;
    let resource = crate::name!("spices");
    game.map.tiles.get_mut(&pos).unwrap().resource = Some(resource);
    game.turn = 10;
    game.players[0].governor_roster.insert(
        "amani".to_string(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::from(["affluence".to_string()]),
        },
    );
    game.sync_governor_cities(0);
    assert_eq!(game.suzerain_of(minor), None);
    assert!(check_luxuries(&game, 0).contains(&resource));
    game.players[0].envoys.push((minor, 3));
    assert_eq!(game.suzerain_of(minor), Some(0));
    assert!(check_luxuries(&game, 0).contains(&resource));
    game.players[0].governor_roster.clear();
    game.sync_governor_cities(0);
    assert!(check_luxuries(&game, 0).contains(&resource));
    game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert!(!check_luxuries(&game, 0).contains(&resource));
}

/// A separate reference: one list, sorted again (and stably) for each luxury,
/// the ones with the most to give first.
#[cfg(any())]
fn each_luxury_goes_down_the_queue_the_last_one_left() {
    let once = |cities: &[usize]| cities.iter().copied().map(Helping::once).collect();
    let round = |cities| Helping {
        cities,
        again: true,
    };
    let hands: [Vec<Helping>; 7] = [
        vec![],
        once(&[4]),
        once(&[4, 6, 1, 4, 8, 6]),
        once(&[4; 12]),
        vec![Helping::once(4), round(8), Helping::once(6)],
        vec![round(20), Helping::once(4), Helping::once(4)],
        vec![round(12), Helping::once(1)],
    ];
    for n in 1..=12u32 {
        let cities: Vec<_> = (1..=n)
            .map(|id| ((n - id) * 7, i64::from(id % 3) - 1))
            .collect();
        for helpings in &hands {
            let mut queue = cities.clone();
            let mut expected: BTreeMap<_, _> = cities.iter().map(|&(id, _)| (id, 0)).collect();
            let mut widest_first = helpings.clone();
            widest_first.sort_by_key(|helping| std::cmp::Reverse(helping.cities));
            for helping in widest_first {
                queue.sort_by_key(|&(_, surplus)| surplus);
                for at in 0..helping.cities {
                    if at >= queue.len() && !helping.again {
                        break;
                    }
                    let at = at % queue.len();
                    queue[at].1 += 1;
                    *expected.get_mut(&queue[at].0).unwrap() += 1;
                }
            }
            let dealt = split_luxuries(cities.iter().copied(), helpings);
            assert_eq!(dealt, expected, "{n} cities, {helpings:?}");
            for (&id, &share) in &expected {
                let alone = split_luxuries_for(cities.iter().copied(), helpings, id);
                assert_eq!(alone, share, "city {id} of {n}, {helpings:?}");
            }
        }
    }
}

/// Boards of the logged games while the World Congress made every copy of one
/// luxury count: what each city had without luxuries, the copies of that one,
/// the other kinds, and what each city was given. The copies go round the
/// queue as one helping.
#[cfg(any())]
fn the_copies_the_congress_counts_go_round_as_one() {
    type Board = (&'static [i64], usize, usize, &'static [i64]);
    let recorded: [Board; 5] = [
        (&[0, -3, -2, -2, -1], 2, 2, &[1, 4, 4, 4, 3]),
        (&[0, -2, -2, -2, -2], 2, 1, &[1, 3, 3, 3, 2]),
        (
            &[-2, -3, -4, -3, -2, -2, -2, -1],
            2,
            3,
            &[2, 4, 4, 3, 2, 2, 2, 1],
        ),
        (
            &[-11, -8, -4, -7, -2, -7, -4, -6, -2],
            3,
            2,
            &[4, 4, 1, 3, 1, 3, 1, 2, 1],
        ),
        (
            &[-1, -4, -6, -5, -2, -2, -2, -2, -3, -1],
            5,
            2,
            &[2, 4, 4, 4, 2, 2, 2, 2, 4, 2],
        ),
    ];
    for (surpluses, copies, others, held) in recorded {
        let mut helpings = vec![Helping::once(4); others];
        helpings.push(Helping {
            cities: 4 * copies,
            again: true,
        });
        let cities = (0u32..).zip(surpluses.iter().copied());
        let dealt = split_luxuries(cities, &helpings);
        let dealt: Vec<i64> = dealt.into_values().collect();
        assert_eq!(dealt, held, "{surpluses:?} with {copies} copies");
    }
}

/// A city lost leaves its place in the list, and the next city takes the place
/// left last. Level cities are served in the order of that list.
#[cfg(any())]
fn a_new_city_takes_the_place_left_last() {
    let mut game = Game::new_full(2, 48, 32, 913_355, 300, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
    }
    let found = |game: &mut Game, pid: usize| {
        let site = (game.map.tiles.iter())
            .find(|(at, tile)| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
                    && game.cities.values().all(|c| game.wdist(c.pos, **at) >= 4)
            })
            .map(|(at, _)| *at)
            .unwrap();
        game.found_city_for(pid, site, None)
    };
    let mine: Vec<u32> = (0..5).map(|_| found(&mut game, 0)).collect();
    let theirs = found(&mut game, 1);
    let place = |game: &Game, cid: u32| game.cities[&cid].roster_place;
    let places: Vec<u16> = mine.iter().map(|&cid| place(&game, cid)).collect();
    assert_eq!(places, [0, 1, 2, 3, 4]);
    assert_eq!(place(&game, theirs), 0);

    game.transfer_city(mine[1], 1, false);
    game.transfer_city(mine[3], 1, false);
    assert_eq!([mine[1], mine[3]].map(|cid| place(&game, cid)), [1, 2]);
    game.transfer_city(theirs, 0, false);
    assert_eq!(place(&game, theirs), 3, "the place left last");
    let sixth = found(&mut game, 0);
    assert_eq!(place(&game, sixth), 1);
    let seventh = found(&mut game, 0);
    assert_eq!(place(&game, seventh), 5);
    let last = found(&mut game, 1);
    assert_eq!(place(&game, last), 0);

    // Level with each other but for the Palace, the cities at the head of the
    // list have the one luxury.
    let home = game.cities[&mine[0]].pos;
    game.map.tiles.get_mut(&home).unwrap().resource = Some(crate::name!("silk"));
    for city in game.cities.values_mut() {
        city.pop = 7;
        city.wonders.clear();
        city.buildings.clear();
    }
    game.players[0].governor_roster.clear();
    game.board_written();
    let local = |cid: &u32| game.city_local_amenities(&game.cities[cid]);
    let held = game.player_city_ids(0);
    let least = held.iter().map(local).min().unwrap();
    let mut level: Vec<u32> = held.into_iter().filter(|cid| local(cid) == least).collect();
    assert_eq!(level.len(), 5);
    level.sort_by_key(|cid| place(&game, *cid));
    let given = game.luxury_amenity_allocations_uncached(0);
    let given: Vec<i64> = level.iter().map(|cid| given[cid]).collect();
    assert_eq!(given, [1, 1, 1, 1, 0]);
}

/// Montezuma's luxuries serve two more cities and add to an attack where they
/// are his own: not one a city-state or a deal brings, nor one he trades away.
#[cfg(any())]
fn the_tlatoani_counts_the_luxuries_of_his_own() {
    let (mut game, cid) = test_city();
    game.players[0].civ = "Aztec".to_string();
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
    }
    let center = game.cities[&cid].pos;
    game.map.tiles.get_mut(&center).unwrap().resource = Some(crate::name!("silk"));
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Zanzibar", true));
    game.players[0].envoys.push((minor, 3));
    game.board_written();
    let own = |game: &Game| game.luxuries_of_their_own(0);
    assert_eq!(game.empire_luxuries(0), 3, "Cinnamon and Cloves besides");
    assert_eq!(own(&game), [crate::name!("silk")]);
    let helping = |game: &Game, luxury: Name, copies: usize| {
        let own = game.luxuries_for_the_tlatoani(0);
        let helping = game.helping(AmenityNames::get(), luxury, copies, own.as_deref());
        (helping.cities, helping.again)
    };
    assert_eq!(helping(&game, crate::name!("silk"), 1), (6, false));
    assert_eq!(helping(&game, crate::name!("silk"), 3), (14, true));
    assert_eq!(helping(&game, crate::name!("cinnamon"), 1), (6, false));

    // Toys from a Great Merchant are his own.
    game.keep_luxury_at_the_capital(0, crate::name!("toys"));
    assert_eq!(own(&game).len(), 2);
    assert_eq!(helping(&game, crate::name!("toys"), 1), (6, false));

    let unit = game.spawn_test_unit("warrior", 0, center);
    let strength = game.tlatoani_strength(&game.units[&unit]);
    assert_eq!(strength, 2.0);

    let deal = |from: usize, to: usize, luxury: &str| ActiveTradeDeal {
        id: 0,
        from,
        to,
        offer: DealItems {
            resources: BTreeMap::from([(luxury.to_string(), 1)]),
            ..DealItems::default()
        },
        request: DealItems::default(),
        started: game.turn,
        ends: game.turn + 30,
    };
    let (sold, bought) = (deal(0, minor, "silk"), deal(minor, 0, "wine"));
    game.active_trade_deals = vec![sold, bought];
    assert_eq!(own(&game), [crate::name!("toys")]);
    assert_eq!(helping(&game, crate::name!("wine"), 1), (4, false));

    game.players[0].civ = "Rome".to_string();
    assert_eq!(helping(&game, crate::name!("toys"), 1), (4, false));
}

/// Splits the live game settled on: what each city had without luxuries, in the
/// order of the empire's list, and the luxuries it then held.
#[cfg(any())]
fn luxuries_go_where_the_recorded_games_sent_them() {
    let recorded: [(&[i64], &[usize], &[i64]); 6] = [
        (
            &[-3, -3, -5, -4, -2, -3, -1],
            &[4, 4, 4, 4],
            &[2, 2, 4, 4, 1, 3, 0],
        ),
        (
            &[-1, -2, -3, -2, -2, -1, -1],
            &[4, 4, 4, 4],
            &[2, 2, 4, 2, 2, 2, 2],
        ),
        (
            &[-6, -2, -3, -3, -2, -2, -1, -2],
            &[4, 4, 4],
            &[3, 1, 3, 2, 1, 1, 0, 1],
        ),
        (
            &[-1, -4, -1, -2, -4, -1, -1],
            &[4, 4, 4, 4],
            &[1, 4, 1, 2, 4, 2, 2],
        ),
        (
            &[8, 2, -3, -2, 2, -1, 4, -6, 2, -3, 8, -5, 3, -4, 2, 0, -3],
            &[4, 4, 4, 4, 4, 4, 6],
            &[0, 0, 3, 2, 0, 1, 0, 7, 0, 4, 0, 5, 0, 5, 0, 0, 3],
        ),
        (
            &[
                1, 2, -3, -4, -6, -2, -6, 2, 1, -2, -5, 4, -1, 0, -4, -3, 0, -1, -2,
            ],
            &[4, 4, 4, 4, 4, 4, 6],
            &[0, 0, 3, 4, 5, 2, 5, 0, 0, 1, 4, 0, 0, 0, 3, 2, 0, 0, 1],
        ),
    ];
    for (surpluses, reaches, held) in recorded {
        let cities = (0u32..).zip(surpluses.iter().copied());
        let helpings: Vec<Helping> = reaches.iter().copied().map(Helping::once).collect();
        let dealt = split_luxuries(cities, &helpings);
        let dealt: Vec<i64> = dealt.into_values().collect();
        assert_eq!(dealt, held, "{surpluses:?} with {reaches:?}");
    }
}

/// Five cities of 9 citizens, and silk in the first one's center: one luxury,
/// which four of them have.
fn five_cities_and_one_silk() -> (Game, Vec<u32>) {
    let mut game = Game::new_full(1, 40, 24, 91_332_501, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let start = game.units[&settler].pos;
    let mut sites = vec![start];
    for at in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        if sites.iter().all(|site| game.wdist(*site, at) >= 4) {
            sites.push(at);
        }
    }
    let cities: Vec<u32> = sites[..5]
        .iter()
        .map(|&site| game.found_city_for(0, site, None))
        .collect();
    for &city in &cities {
        game.cities.get_mut(&city).unwrap().pop = 9;
    }
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
    }
    game.map.tiles.get_mut(&start).unwrap().resource = Some(crate::name!("silk"));
    game.board_written();
    (game, cities)
}

#[cfg(any())]
fn a_great_persons_amenity_moves_the_luxuries_on() {
    let (mut game, cities) = five_cities_and_one_silk();
    // One Luxury reaches four of the five cities. The Palace leaves the
    // capital the least in need, so the other four have it.
    let first = game.luxury_amenity_allocations_uncached(0);
    let served = cities[1];
    assert_eq!(first[&served], 1);
    assert_eq!(first[&cities[0]], 0);
    game.cities.get_mut(&served).unwrap().keepsakes.amenities += 5;
    game.board_written();
    let then = game.luxury_amenity_allocations_uncached(0);
    assert_eq!(then[&served], 0, "it needs the silk least now");
    assert_eq!(then[&cities[0]], 1);
}

/// The game deals the luxuries first and adds the Grand Bazaar's after.
#[cfg(any())]
fn a_grand_bazaars_amenities_leave_its_city_as_needy_as_before() {
    let (mut game, cities) = five_cities_and_one_silk();
    let city = cities[1];
    let first = game.luxury_amenity_allocations_uncached(0);
    assert_eq!((first[&city], first[&cities[0]]), (1, 0));
    install_test_district(&mut game, city, "commercial_hub");
    let center = game.cities[&city].pos;
    let land = game.nbrs(center).into_iter().find(|at| {
        let tile = &game.map.tiles[at];
        tile.owner_city == Some(city) && tile.district.is_none()
    });
    let buildings = [crate::name!("market"), crate::name!("grand_bazaar")];
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.extend(buildings);
    let tile = game.map.tiles.get_mut(&land.unwrap()).unwrap();
    tile.resource = Some(crate::name!("silk"));
    tile.improvement = Some(crate::name!("plantation"));
    game.board_written();
    let home = &game.cities[&city];
    assert_eq!(game.amenities_of_a_bazaar(home), 1);
    let before = game.city_local_amenities(home) + first[&city];
    let then = game.luxury_amenity_allocations_uncached(0);
    assert_eq!(then, first, "the silk still goes where it went");
    assert_eq!(game.city_amenities(home), before);

    // Pillaged, it pays nothing.
    let home = game.cities.get_mut(&city).unwrap();
    home.pillaged_buildings.insert(crate::name!("grand_bazaar"));
    game.board_written();
    assert_eq!(game.amenities_of_a_bazaar(&game.cities[&city]), 0);
}

#[cfg(any())]
fn a_pillaged_mound_drops_out_of_the_city_cap() {
    let mut game = Game::new_full(1, 24, 16, 91_332_501, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let cid = game.found_city_for(0, center, None);
    let sites = game.nbrs(center);
    let mounds = [sites[0], sites[3]];
    for pos in mounds {
        assert!(game.cities[&cid].owned_tiles.contains(&pos));
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let amenities = |g: &Game| g.city_local_amenities(&g.cities[&cid]);
    let before = amenities(&game);
    for pos in mounds {
        game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("mound"));
    }
    assert_eq!(amenities(&game), before + 1);
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    assert_eq!(amenities(&game), before + 2);
    for (remaining, pos) in [(1, mounds[0]), (0, mounds[1])] {
        game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
        assert_eq!(amenities(&game), before + remaining);
    }
}

fn test_city() -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 91_332_500, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let cid = game.found_city_for(0, center, None);
    (game, cid)
}

#[cfg(any())]
fn classical_republic_needs_a_working_specialty_district_for_its_amenity() {
    let (mut game, cid) = test_city();
    game.players[0].government = Some("classical_republic".into());
    let bonus = |g: &Game| {
        let mut baseline = g.clone();
        baseline.players[0].government = None;
        g.city_local_amenities(&g.cities[&cid])
            - baseline.city_local_amenities(&baseline.cities[&cid])
    };
    crate::game::install_test_district(&mut game, cid, "aqueduct");
    assert_eq!(bonus(&game), 0);
    let campus = crate::game::install_test_district(&mut game, cid, "campus");
    assert_eq!(bonus(&game), 1);
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert_eq!(bonus(&game), 0);
    game.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    assert_eq!(bonus(&game), 1);
}

#[cfg(any())]
fn liberalism_zen_meditation_and_new_deal_require_functioning_specialty_districts() {
    let (mut game, cid) = test_city();
    crate::game::install_test_district(&mut game, cid, "holy_site");
    let campus = crate::game::install_test_district(&mut game, cid, "campus");
    game.players[0].religion = Some("Test Faith".into());
    game.cities
        .get_mut(&cid)
        .unwrap()
        .pressure
        .insert("Test Faith".into(), 1_000.0);
    let amenities = |g: &Game| g.city_local_amenities(&g.cities[&cid]);
    let before = amenities(&game);
    game.players[0].policies.insert(crate::name!("liberalism"));
    assert_eq!(amenities(&game), before + 1);
    game.players[0]
        .religion_beliefs
        .push(crate::name!("zen_meditation"));
    assert_eq!(amenities(&game), before + 2);
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert_eq!(amenities(&game), before);
    assert_eq!(game.city_specialty_district_count(&game.cities[&cid]), 2);
    game.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    assert_eq!(amenities(&game), before + 2);

    game.players[0].policies.insert(crate::name!("new_deal"));
    assert_eq!(amenities(&game), before + 2);
    let third = crate::game::install_test_district(&mut game, cid, "industrial_zone");
    assert_eq!(amenities(&game), before + 4);
    game.map.tiles.get_mut(&third).unwrap().pillaged = true;
    assert_eq!(amenities(&game), before + 2);
    assert_eq!(game.city_specialty_district_count(&game.cities[&cid]), 3);
    game.map.tiles.get_mut(&third).unwrap().pillaged = false;
    assert_eq!(amenities(&game), before + 4);
}

/// 592 of 670 logged readings of a city with a Stadium under the card are one above the
/// empire's other cities, and 15,901 of 16,242 without the card are level with them.
#[cfg(any())]
fn sports_media_pays_the_city_of_a_stadium() {
    let (mut game, cid) = test_city();
    crate::game::install_test_district(&mut game, cid, "entertainment_complex");
    let stadium = crate::name!("stadium");
    let amenities = |g: &Game| g.city_local_amenities(&g.cities[&cid]);
    let card = |game: &mut Game| {
        let before = amenities(game);
        let sports_media = crate::name!("sports_media");
        game.players[0].policies.insert(sports_media);
        game.board_written();
        let after = amenities(game);
        game.players[0].policies.remove(&sports_media);
        game.board_written();
        after - before
    };
    assert_eq!(card(&mut game), 0, "no Stadium yet");
    let city = game.cities.get_mut(&cid).unwrap();
    city.buildings.push(stadium);
    game.board_written();
    assert_eq!(card(&mut game), 1);
    let city = game.cities.get_mut(&cid).unwrap();
    city.pillaged_buildings.insert(stadium);
    game.board_written();
    assert_eq!(card(&mut game), 0, "pillaged");
}

/// Its city had one Amenity more than the Lakes beside it on 135 of 135
/// city-turns of five live games: "within one tile" has the Wonder's own Lake.
#[cfg(any())]
fn huey_teocalli_counts_the_lake_it_stands_on() {
    let mut game = Game::new_full(1, 24, 16, 95_021, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    let at = game.nbrs(game.cities[&city].pos)[0];
    for near in game.wdisk(at, 1) {
        game.map.tiles.get_mut(&near).unwrap().terrain = crate::name!("grassland");
    }
    game.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("lake");
    let huey = crate::name!("huey_teocalli");
    let without = game.city_local_amenities(&game.cities[&city]);
    game.map.tiles.get_mut(&at).unwrap().wonder = Some(huey);
    game.cities.get_mut(&city).unwrap().wonders.insert(huey, at);
    let paid = |game: &Game| game.city_local_amenities(&game.cities[&city]) - without;
    assert_eq!(paid(&game), 1);
    for (beside, near) in game.nbrs(at).into_iter().skip(1).take(2).enumerate() {
        if near == game.cities[&city].pos {
            continue;
        }
        let before = paid(&game);
        game.map.tiles.get_mut(&near).unwrap().terrain = crate::name!("lake");
        assert_eq!(paid(&game), before + 1, "Lake {beside}");
    }
}

/// Bare grassland with one city of each player on it.
fn two_cities_on_grass(sites: [Pos; 2]) -> (Game, [u32; 2]) {
    let mut game = Game::new_full(2, 44, 26, 102_190, 250, 0, false);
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
    let cities = [0, 1].map(|pid| game.found_city_for(pid, sites[pid], None));
    (game, cities)
}

#[cfg(any())]
fn league_golf_courses_count_one_nearby_complex_and_gain_housing_earlier() {
    use crate::setup::BaseRuleset;
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, [id, _]) = two_cities_on_grass([(10, 10), (25, 10)]);
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        g.players[0].civ = "Scotland".into();
        let site = (11, 10);
        let course = crate::name!("golf_course");
        let housing = |g: &Game| g.city_housing_sources_uncached(&g.cities[&id]).improvements;
        let local = |g: &Game| g.city_local_amenities_uncached(&g.cities[&id]);
        let bare = local(&g);
        let league = rules.uses_bbg();
        let bonus = g.unique_improvement_clauses(0, site, course);
        assert_eq!(bonus.gold, if league { 1. } else { 0. });
        assert_eq!(bonus.culture, 1.);
        g.map.tiles.get_mut(&site).unwrap().improvement = Some(course);
        assert_eq!(local(&g) - bare, if league { 1 } else { 2 });
        g.players[0].civics.insert(crate::name!("guilds"));
        assert_eq!(local(&g) - bare, 2);
        for pos in [(12, 10), (11, 11)] {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.district = Some(crate::name!("entertainment_complex"));
            assert_eq!(local(&g) - bare, if league { 3 } else { 2 });
        }
        for pos in [(12, 10), (11, 11)] {
            g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
        }
        assert_eq!(local(&g) - bare, 2);
        assert_eq!(housing(&g), 0.);
        g.players[0].civics.insert(crate::name!("urbanization"));
        assert_eq!(housing(&g), if league { 1. } else { 0. });
        g.players[0].civics.insert(crate::name!("globalization"));
        assert_eq!(housing(&g), 1.);
        g.map.tiles.get_mut(&site).unwrap().pillaged = true;
        assert_eq!((local(&g), housing(&g)), (bare, 0.));
    }
}

#[cfg(any())]
fn the_temple_of_artemis_pays_the_city_that_owns_the_camp() {
    let (mut game, [host, rival]) = two_cities_on_grass([(10, 10), (15, 10)]);
    let temple = crate::name!("temple_artemis");
    let at = (11, 10);
    let own_camp = (9, 10);
    let (near_camp, far_camp) = ((14, 10), (16, 10));
    assert_eq!(game.wdist(near_camp, at), 3);
    assert_eq!(game.wdist(far_camp, at), 5);
    for (camp, kind) in [
        (own_camp, "camp"),
        (near_camp, "pasture"),
        (far_camp, "plantation"),
    ] {
        assert!(game.map.tiles[&camp].owner_city.is_some());
        game.map.tiles.get_mut(&camp).unwrap().improvement = Some(Name::new(kind));
    }
    let amenities = |game: &Game| {
        [host, rival].map(|city| game.city_local_amenities_uncached(&game.cities[&city]))
    };
    let [own, theirs] = amenities(&game);
    game.map.tiles.get_mut(&at).unwrap().wonder = Some(temple);
    game.cities
        .get_mut(&host)
        .unwrap()
        .wonders
        .insert(temple, at);
    assert_eq!(amenities(&game), [own + 1, theirs + 1]);

    // A second one in reach, then pillaged.
    let another = (15, 9);
    assert_eq!(game.wdist(another, at), 4);
    game.map.tiles.get_mut(&another).unwrap().improvement = Some(crate::name!("camp"));
    assert_eq!(amenities(&game), [own + 1, theirs + 2]);
    game.map.tiles.get_mut(&another).unwrap().pillaged = true;
    assert_eq!(amenities(&game), [own + 1, theirs + 1]);

    // The Temple's own city has nothing for a camp it does not own, and a
    // Temple in ruins pays nobody.
    game.map.tiles.get_mut(&own_camp).unwrap().improvement = None;
    assert_eq!(amenities(&game), [own, theirs + 1]);
    game.cities.get_mut(&host).unwrap().ruined.insert(temple);
    assert_eq!(amenities(&game), [own, theirs]);
}

#[cfg(any())]
fn pamukkale_pays_a_city_once_and_again_with_entertainment_beside_the_center() {
    let center = (10, 10);
    let (mut game, [city, _]) = two_cities_on_grass([center, (30, 10)]);
    let amenities = |game: &Game| game.city_local_amenities_uncached(&game.cities[&city]);
    let without = amenities(&game);
    let around = game.nbrs(center);
    let pools = [around[0], around[1]];
    game.map.tiles.get_mut(&pools[0]).unwrap().feature = Some(crate::name!("pamukkale"));
    assert_eq!(amenities(&game), without + 1);
    game.map.tiles.get_mut(&pools[1]).unwrap().feature = Some(crate::name!("pamukkale"));
    assert_eq!(amenities(&game), without + 1, "two tiles, one wonder");

    // Beside the wonder is not enough.
    let beyond = game
        .nbrs(pools[0])
        .into_iter()
        .find(|at| game.wdist(*at, center) == 2)
        .unwrap();
    game.map.tiles.get_mut(&beyond).unwrap().district = Some(crate::name!("entertainment_complex"));
    assert_eq!(amenities(&game), without + 1);
    game.map.tiles.get_mut(&beyond).unwrap().district = None;

    // Beside the City Center it pays, of either make, while it works.
    let beside = around[3];
    for kind in ["entertainment_complex", "street_carnival"] {
        game.map.tiles.get_mut(&beside).unwrap().district = Some(Name::new(kind));
        assert_eq!(amenities(&game), without + 2, "{kind}");
    }
    game.map.tiles.get_mut(&beside).unwrap().pillaged = true;
    assert_eq!(amenities(&game), without + 1);
}

#[cfg(any())]
fn a_mods_buildings_have_rows_for_what_they_pay() {
    let mut files = Rules::shipped_values();
    let buildings = files.get_mut("buildings").unwrap();
    buildings["market"]["effects"]["powered_amenity"] = serde_json::json!(1);
    buildings["library"]["effects"]["coastal_city_housing"] = serde_json::json!(1);
    buildings["bank"]["effects"]["governor_city_housing"] = serde_json::json!(2);
    buildings["stadium"]["regional_range"] = serde_json::json!(0);
    buildings["stadium"]["amenity"] = serde_json::json!(0);
    buildings["stadium"]["effects"] = serde_json::json!({});
    let modded = Rules::from_values(files).unwrap();
    let modded = amenity_rule_tables(&modded);
    assert_eq!(modded.buildings["market"].powered, 1.0);
    assert_eq!(modded.building_housing["library"].coastal, 1.0);
    assert_eq!(modded.building_housing["bank"].governor, 2.0);
    // A card pays more for a Stadium, so one that pays nothing itself has a row.
    assert!(modded.buildings["stadium"].stadium);
    assert!(!modded.regional_buildings.contains_key("stadium"));

    let shipped = Rules::shipped();
    let shipped = amenity_rule_tables(&shipped);
    for unpaid in ["market", "library", "bank"] {
        assert!(!shipped.buildings.contains_key(unpaid), "{unpaid}");
    }
    assert!(!shipped.building_housing.contains_key("bank"));
    assert!(shipped.regional_buildings.contains_key("stadium"));
}

#[cfg(any())]
fn local_supply_matches_the_regional_yield_ledger_before_and_after_pillage() {
    let (mut game, [source, _]) = two_cities_on_grass([(5, 6), (26, 6)]);
    let district = (6, 6);
    let target = game.found_city_for(0, (10, 6), None);
    let local = |g: &Game| g.city_local_amenities_uncached(&g.cities[&target]);
    let base = local(&game);
    let rows = &amenity_rule_tables(&game.rules).regional_buildings;
    let mut paid = false;
    let mut skipped = false;
    for &building in rows.keys() {
        let city = game.cities.get_mut(&source).unwrap();
        city.buildings = vec![building];
        city.districts.clear();
        if let Some(family) = game.rules.buildings[building].district {
            city.districts.insert(family, district);
        }
        for (power, pillaged, bonus) in [
            (0.0, false, 0),
            (1000.0, false, 0),
            (1000.0, true, 1),
            (1000.0, false, 1),
        ] {
            game.players[0].city_power.insert(source, power);
            game.map.tiles.get_mut(&district).unwrap().pillaged = pillaged;
            game.cities
                .get_mut(&source)
                .unwrap()
                .keepsakes
                .entertainment_amenities = bonus;
            let _scope = game.query_memo();
            let cold = local(&game);
            let extra = game.regional_building_effects(&game.cities[&target]).1;
            paid |= extra > 0.0;
            skipped |= extra == 0.0 && !pillaged;
            assert_eq!(
                cold,
                base + extra.round() as i64,
                "{building} power={power} pillaged={pillaged} bonus={bonus}"
            );
            assert_eq!(local(&game), cold, "{building} with the yield table warm");
        }
    }
    assert!(paid && skipped);
}

#[cfg(any())]
fn regional_buildings_of_one_group_share_its_place() {
    let rules = Rules::shipped();
    let rows = &amenity_rule_tables(&rules).regional_buildings;
    let group = |building: Name| rules.buildings[building].regional_group_of(building);
    for (&one, row) in rows {
        for (&other, beside) in rows {
            let wanted = group(one).cmp(group(other));
            assert_eq!(row.group.cmp(&beside.group), wanted, "{one} and {other}");
        }
    }
    assert!(rows.len() > 3);
}
