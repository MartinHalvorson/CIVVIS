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
    assert_eq!(game.amenity_kinds(pid), expected);
    let mut luxuries = expected.clone();
    luxuries.retain(|name| !["wheat", "stone"].contains(&name.as_str()));
    assert_eq!(game.empire_luxury_names(pid), luxuries);
    assert_eq!(game.empire_luxuries(pid), luxuries.len());
    expected
}

/// A luxury's Civilopedia page has the number of cities it serves.
#[test]
fn a_luxurys_page_has_the_number_of_cities_it_serves() {
    let game = Game::new_full(1, 24, 16, 774_255, 120, 0, false);
    let luxuries = game.rules.resources.iter();
    let mut luxuries = luxuries.filter(|(_, spec)| spec.class == "luxury");
    let pages = crate::pedia::entries(&game.rules);
    assert!(luxuries.all(|(&id, _)| {
        let served = game.cities_served(AmenityNames::get(), id, false);
        let said = format!("+1 Amenity in {served} of your cities");
        let key = format!("resources/{id}");
        let page = pages.iter().find(|page| page.key == key).unwrap();
        page.facts.iter().any(|(_, words)| words.starts_with(&said))
    }));
}

#[test]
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

#[test]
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
/// the ones that serve six cities first.
#[test]
fn each_luxury_goes_down_the_queue_the_last_one_left() {
    for n in 1..=12 {
        let cities: Vec<_> = (1..=n)
            .rev()
            .map(|id| (id * 7, i64::from(id % 3) - 1))
            .collect();
        for reaches in [vec![], vec![4], vec![4, 6, 4, 6], vec![4; 12]] {
            let mut queue: Vec<(u32, i64)> = cities.clone();
            queue.sort_by_key(|&(id, _)| id);
            let mut expected: BTreeMap<_, _> = cities.iter().map(|&(id, _)| (id, 0)).collect();
            let mut widest_first = reaches.clone();
            widest_first.sort_by_key(|reach| std::cmp::Reverse(*reach));
            for reach in widest_first {
                queue.sort_by_key(|&(_, surplus)| surplus);
                for (id, surplus) in queue.iter_mut().take(reach) {
                    *surplus += 1;
                    *expected.get_mut(id).unwrap() += 1;
                }
            }
            let dealt = split_luxuries(cities.iter().copied(), &reaches);
            assert_eq!(dealt, expected, "{n} cities, {reaches:?}");
            for (&id, &share) in &expected {
                let alone = split_luxuries_for(cities.iter().copied(), &reaches, id);
                assert_eq!(alone, share, "city {id} of {n}, {reaches:?}");
            }
        }
    }
}

/// Splits the live game settled on: what each city had without luxuries, in the
/// order of the empire's list, and the luxuries it then held.
#[test]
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
        let dealt = split_luxuries(cities, reaches);
        let dealt: Vec<i64> = dealt.into_values().collect();
        assert_eq!(dealt, held, "{surpluses:?} with {reaches:?}");
    }
}

#[test]
fn a_great_persons_amenity_moves_the_luxuries_on() {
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

#[test]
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

#[test]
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

#[test]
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

/// ★ Two cities whose Power comes on together on one turn change the seat's
/// luxury key, whatever their ids. 0.0 and 2.0 differ only in bit 62 of the
/// `f64`; a fold that only multiplied carried each difference upward alone,
/// and two of them cancelled for about half of all id pairs. One did on a
/// 10-player board at turn 150, and the seat's kept luxury split answered
/// from before its plants came on.
#[test]
fn two_cities_powered_on_one_turn_change_the_luxury_key() {
    let mut game = Game::new_full(2, 28, 18, 91_033, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("seat 0 starts with a settler");
    let cid = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let tables = amenity_rule_tables(&game.rules);
    let key_with = |game: &Game, power: &[(u32, f64)]| {
        let mut game = game.clone();
        let player = &mut game.players[0];
        player.city_power.clear();
        for &(city, supply) in power {
            player.city_power.insert(city, supply);
        }
        let cities = [&game.cities[&cid]];
        let key = game
            .luxury_alloc_board_key(0, &cities, tables)
            .expect("the seat has a key");
        key.player_sig
    };
    for first in 1..=32_u32 {
        let second = first * 37 + 1_000;
        assert_ne!(
            key_with(&game, &[(first, 0.0), (second, 0.0)]),
            key_with(&game, &[(first, 2.0), (second, 2.0)]),
            "cities {first} and {second} powered on together"
        );
    }
}

/// Its city had one Amenity more than the Lakes beside it on 135 of 135
/// city-turns of five live games: "within one tile" has the Wonder's own Lake.
#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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
