//! Culture and religion rules that follow one shipped row or text each
//! (docs/FIDELITY.md, "Culture and religion rules taken from their own rows").

use super::*;

/// Two seats with a city each, nothing else on the map.
fn two_cities(seed: u64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 32, 20, seed, 250, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let (home, away) = (game.player_city_ids(0)[0], game.player_city_ids(1)[0]);
    (game, home, away)
}

fn found_faith(game: &mut Game, city: u32, beliefs: &[&str]) {
    let player = &mut game.players[0];
    player.pantheon = Some("divine_spark".to_string());
    player.religion = Some("Taoism".to_string());
    player.religion_beliefs = beliefs.iter().map(|belief| Name::new(belief)).collect();
    player.holy_city = Some(city);
    let pressure = &mut game.cities.get_mut(&city).unwrap().pressure;
    pressure.insert("Taoism".to_string(), 10_000.0);
}

fn faithful(game: &mut Game, kind: &str, owner: usize, pos: Pos) -> u32 {
    let uid = game.spawn_test_unit(kind, owner, pos);
    game.units.get_mut(&uid).unwrap().religion = Some("Taoism".to_string());
    uid
}

#[cfg(any())]
fn contact_is_what_writing_and_political_philosophy_wait_for() {
    let (mut game, _, away) = two_cities(88_101);
    let writing = crate::name!("writing");
    game.players[0].met.clear();
    let seen = game.cities[&away].pos;
    game.players[0].explored.insert(seen);
    game.check_boosts(0);
    assert!(!game.players[0].boosted_techs.contains(&writing));
    game.players[0].met.insert(1);
    game.check_boosts(0);
    assert!(game.players[0].boosted_techs.contains(&writing));

    for _ in 0..3 {
        let minor = game.players.len();
        game.players.push(Player::new(minor, "City-State", true));
        assert!(!game.has_met_city_state(0, minor));
        game.players[0].met.insert(minor);
        assert!(game.has_met_city_state(0, minor));
    }
    game.check_boosts(0);
    assert!(game.players[0]
        .boosted_civics
        .contains(&crate::name!("political_philosophy")));
}

#[cfg(any())]
fn cross_cultural_dialogue_counts_followers_at_home() {
    let (mut game, home, _) = two_cities(88_102);
    found_faith(&mut game, home, &["cross_cultural_dialogue"]);
    game.cities.get_mut(&home).unwrap().pop = 8;
    let followers = game.religious_followers_in_city(&game.cities[&home], "Taoism");
    assert!(followers >= 4.0);
    assert_eq!(game.founder_belief_yields(0).science, followers / 4.0);
    // A fifth follower is a quarter of a Science, as a logged World Church went
    // 1, 1.25, 1.5, 1.75.
    game.cities.get_mut(&home).unwrap().pop = 5;
    let five = game.religious_followers_in_city(&game.cities[&home], "Taoism");
    assert_eq!((five, game.founder_belief_yields(0).science), (5.0, 1.25));
}

#[cfg(any())]
fn a_religion_needs_a_pantheon_first() {
    let (mut game, home, _) = two_cities(88_103);
    install_test_district(&mut game, home, "holy_site");
    game.players[0].prophet_pending = true;
    let found = Action::FoundReligion {
        follower: crate::name!("work_ethic"),
        founder: crate::name!("tithe"),
        third: None,
        city: None,
    };
    assert!(!game.legal_actions(0).contains(&found));
    assert!(game.apply(0, &found).is_err());
    game.players[0].pantheon = Some("divine_spark".to_string());
    assert!(game.legal_actions(0).contains(&found));
    game.apply(0, &found).unwrap();
}

#[cfg(any())]
fn a_spent_apostle_neither_evangelizes_nor_launches_the_inquisition() {
    let (mut game, home, _) = two_cities(88_104);
    found_faith(&mut game, home, &["work_ethic", "tithe"]);
    let pos = game.cities[&home].pos;
    let apostle = faithful(&mut game, "apostle", 0, pos);
    let launch = Action::LaunchInquisition { unit: apostle };
    let evangelize = Action::EvangelizeBelief {
        unit: apostle,
        belief: crate::name!("mosque"),
    };
    game.units.get_mut(&apostle).unwrap().charges = 2;
    let legal = game.legal_actions(0);
    assert!(!legal.contains(&launch) && !legal.contains(&evangelize));
    assert!(game.apply(0, &launch).is_err());
    assert!(game.apply(0, &evangelize).is_err());

    game.units.get_mut(&apostle).unwrap().charges = 3;
    let legal = game.legal_actions(0);
    assert!(legal.contains(&launch) && legal.contains(&evangelize));
    game.apply(0, &launch).unwrap();
    assert!(!game.units.contains_key(&apostle));
}

#[cfg(any())]
fn the_inquisition_card_launches_for_one_charge_and_keeps_the_apostle() {
    let (mut game, home, _) = two_cities(88_105);
    found_faith(&mut game, home, &["work_ethic", "tithe"]);
    game.players[0].policies.insert(crate::name!("inquisition"));
    let pos = game.cities[&home].pos;
    let apostle = faithful(&mut game, "apostle", 0, pos);
    game.units.get_mut(&apostle).unwrap().charges = 2;
    let launch = Action::LaunchInquisition { unit: apostle };
    assert!(game.legal_actions(0).contains(&launch));
    game.apply(0, &launch).unwrap();
    assert_eq!(game.players[0].counters["inquisition"], 1);
    assert_eq!(game.units[&apostle].charges, 1);
    assert_eq!(game.units[&apostle].moves_left, 0.0);
}

#[cfg(any())]
fn nobody_condemns_the_faith_they_founded() {
    let (mut game, home, _) = two_cities(88_106);
    found_faith(&mut game, home, &["work_ethic", "tithe"]);
    game.at_war.insert(pair(0, 1));
    let pos = game.cities[&home].pos;
    let soldier = game.spawn_test_unit("warrior", 0, pos);
    let target = faithful(&mut game, "missionary", 1, pos);
    let condemn = |game: &Game| {
        game.legal_actions(0)
            .iter()
            .any(|action| matches!(action, Action::CondemnHeretic { .. }))
    };
    assert!(!condemn(&game));
    assert!(game.do_condemn_heretic(0, soldier, target).is_err());
    game.units.get_mut(&target).unwrap().religion = Some("Islam".to_string());
    assert!(condemn(&game));
    game.do_condemn_heretic(0, soldier, target).unwrap();
}

#[cfg(any())]
fn holy_order_and_missionary_zeal_serve_the_founder_alone() {
    let (mut game, home, away) = two_cities(88_107);
    found_faith(&mut game, home, &["holy_order", "missionary_zeal"]);
    let discount = crate::name!("religious_unit_faith_discount_pct");
    let zeal = crate::name!("religious_flat_movement");
    let pressure = &mut game.cities.get_mut(&away).unwrap().pressure;
    pressure.insert("Taoism".to_string(), 10_000.0);
    assert_eq!(game.own_religion_effect(0, discount), 30.0);
    assert_eq!(game.own_religion_effect(0, zeal), 1.0);
    assert_eq!(game.own_religion_effect(1, discount), 0.0);
    assert_eq!(game.own_religion_effect(1, zeal), 0.0);
}

#[cfg(any())]
fn each_belief_scores_five_and_future_nodes_score_again() {
    let (mut game, home, _) = two_cities(88_108);
    found_faith(&mut game, home, &["work_ethic", "tithe"]);
    let religion = |game: &Game| game.score_parts(0)[5];
    assert_eq!(religion(&game), 10);
    game.players[0].religion_beliefs.push("mosque".into());
    game.players[0].religion_beliefs.push("holy_order".into());
    assert_eq!(religion(&game), 20);

    let before = game.score_parts(0);
    let counters = &mut game.players[0].counters;
    counters.insert("tree_completions:future_tech".into(), 3);
    counters.insert("tree_completions:future_civic".into(), 2);
    let after = game.score_parts(0);
    assert_eq!(after[6] - before[6], 4, "two repeats at 2 each");
    assert_eq!(after[0] - before[0], 3, "one repeat at 3");
}

/// `ScoringLineItems.TieBreakerPriority`: buildings come first, civics fourth.
#[cfg(any())]
fn a_tied_score_goes_to_the_side_with_more_buildings() {
    let (mut game, home, away) = two_cities(88_108);
    for city in [home, away] {
        let city = game.cities.get_mut(&city).unwrap();
        (city.pop, city.buildings) = (1, vec![crate::name!("palace")]);
    }
    for player in game.players.iter_mut() {
        player.civics.clear();
        player.era_score = 0;
    }
    assert_eq!(game.score_rank_key(0), game.score_rank_key(1));
    game.players[0].civics.insert(crate::name!("early_empire"));
    for building in ["monument", "granary", "water_mill"] {
        let city = game.cities.get_mut(&away).unwrap();
        city.buildings.push(Name::new(building));
    }
    assert_eq!(game.score(0), game.score(1));
    assert!(game.score_rank_key(1) > game.score_rank_key(0));
    assert!(game.team_score_rank_key(1) > game.team_score_rank_key(0));
    assert_eq!(game.score_parts(0).iter().sum::<i64>(), game.score(0));
}

#[cfg(any())]
fn pilgrim_pays_beside_its_first_natural_wonder() {
    let (mut game, home, _) = two_cities(88_109);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.cliff_edges = [false; 6];
    }
    game.map.clear_rivers();
    let start = game.cities[&home].pos;
    let step = game.nbrs(start).into_iter().next().unwrap();
    let wonder = game
        .nbrs(step)
        .into_iter()
        .find(|pos| game.wdist(*pos, start) == 2)
        .unwrap();
    let apostle = faithful(&mut game, "apostle", 0, start);
    let unit = game.units.get_mut(&apostle).unwrap();
    unit.promotions.insert(crate::name!("pilgrim"));
    unit.moves_left = 4.0;
    let charges = unit.charges;
    let walk = |game: &mut Game, to: Pos| {
        game.apply(0, &Action::Move { unit: apostle, to }).unwrap();
    };
    walk(&mut game, step);
    assert_eq!(game.units[&apostle].charges, charges);
    walk(&mut game, start);
    game.map.tiles.get_mut(&wonder).unwrap().feature = Some(crate::name!("uluru"));
    walk(&mut game, step);
    assert_eq!(game.units[&apostle].charges, charges + 3);
    walk(&mut game, start);
    game.units.get_mut(&apostle).unwrap().moves_left = 4.0;
    walk(&mut game, step);
    assert_eq!(game.units[&apostle].charges, charges + 3, "only once");
}

#[cfg(any())]
fn a_cathedral_takes_religious_art_alone() {
    let (mut game, home, _) = two_cities(88_110);
    install_test_district(&mut game, home, "holy_site");
    // The Palace's own slot takes anything; fill it.
    game.grant_great_work(0, "writing", 0, "test");
    let city = game.cities.get_mut(&home).unwrap();
    city.buildings.push(crate::name!("shrine"));
    city.buildings.push(crate::name!("temple"));
    city.buildings.push(crate::name!("cathedral"));
    // The Temple's slot is for a Relic.
    assert!(!game.can_house_additional_great_work(0, "art"));
    assert!(game.can_house_additional_great_work(0, "religious_art"));
    game.grant_great_work(0, "religious_art", 0, "test");
    assert_eq!(game.housed_great_works(0)[&home]["religious_art"], 1);
    assert!(!game.can_house_additional_great_work(0, "religious_art"));
}

#[cfg(any())]
fn an_aerodrome_building_earns_the_sky_and_stars_point() {
    let (mut game, _, _) = two_cities(88_111);
    let rules = crate::rules::Rules::embedded();
    let dedication = rules
        .dedications
        .iter()
        .find(|(_, spec)| spec.triggers.contains_key("aerodrome_building"))
        .map(|(name, _)| name.to_string())
        .unwrap();
    game.players[0].dedications.insert(dedication);
    let before = game.players[0].era_score;
    let monument = rules.buildings["monument"].clone();
    game.note_dedicated_building(0, "monument", &monument);
    assert_eq!(game.players[0].era_score, before);
    let hangar = rules.buildings["hangar"].clone();
    game.note_dedicated_building(0, "hangar", &hangar);
    assert_eq!(game.players[0].era_score, before + 1);
}

/// Four live games had two cities a religion could be founded in, and both took
/// it, at `RELIGION_SPREAD_HOLY_CITY_PRESSURE_PER_POP` 200. In all 100 logged
/// foundings the pressure of no faith stayed, and that of the others went.
#[cfg(any())]
fn a_religion_is_founded_where_the_prophet_stands() {
    let (mut game, home, _) = two_cities(88_120);
    let [second, third] = [0; 2].map(|_| {
        let far = |pos: &Pos| {
            let mut cities = game.cities.values();
            !game.rules.is_water(&game.map.tiles[pos])
                && cities.all(|city| game.wdist(city.pos, *pos) > 4)
        };
        let site = game.map.tiles.keys().copied().find(far).unwrap();
        game.place_city(0, site, None)
    });
    for (city, pop) in [(home, 6), (second, 3), (third, 4)] {
        let city = game.cities.get_mut(&city).unwrap();
        city.pop = pop;
        city.atheist_pressure = 250.0;
        city.pressure.insert("Taoism".to_string(), 400.0);
    }
    game.players[0].prophet_pending = true;
    game.players[0].pantheon = Some("divine_spark".to_string());
    let found = |city: Option<u32>| Action::FoundReligion {
        follower: crate::name!("work_ethic"),
        founder: crate::name!("tithe"),
        third: None,
        city,
    };
    let offered = |game: &Game| -> Vec<Action> {
        let ours = [None, Some(home), Some(second), Some(third)].map(found);
        let legal = game.legal_actions(0);
        ours.into_iter().filter(|a| legal.contains(a)).collect()
    };
    assert_eq!(offered(&game), [], "no Holy Site and no Stonehenge");
    assert!(game.apply(0, &found(None)).is_err());
    install_test_district(&mut game, home, "holy_site");
    assert_eq!(offered(&game), [found(None)], "nothing to choose");
    install_test_district(&mut game, second, "holy_site");
    assert_eq!(offered(&game), [found(Some(home)), found(Some(second))]);
    assert!(game.apply(0, &found(Some(third))).is_err());

    game.apply(0, &found(Some(second))).unwrap();
    assert_eq!(game.players[0].holy_city, Some(second));
    let faith = game.players[0].religion.clone().unwrap();
    for (city, pressure) in [(home, 1_200.0), (second, 600.0)] {
        let city = &game.cities[&city];
        let only: Vec<(&str, f64)> = city
            .pressure
            .iter()
            .map(|(f, p)| (f.as_str(), *p))
            .collect();
        assert_eq!(only, [(faith.as_str(), pressure)]);
        assert_eq!(city.atheist_pressure, 250.0);
    }
    assert_eq!(game.cities[&third].pressure["Taoism"], 400.0);
    assert!(!game.cities[&third].pressure.contains_key(&faith));
}

/// An Apostle of December 16, 2026 launched it two tiles from the centre of its
/// Holy City. The game asks for no more than its owner's land.
#[cfg(any())]
fn an_inquisition_starts_and_a_belief_is_evangelized_anywhere_on_own_land() {
    let (mut game, home, _) = two_cities(88_121);
    found_faith(&mut game, home, &["work_ethic", "tithe"]);
    let centre = game.cities[&home].pos;
    let ring = |game: &Game, away: i32| {
        let mut tiles = game.wdisk(centre, away);
        tiles.retain(|pos| game.wdist(centre, *pos) == away);
        tiles
    };
    let (beside, out) = (ring(&game, 1)[0], ring(&game, 2));
    for pos in [out[0], out[1]] {
        if let Some(cid) = game.map.tiles[&pos].owner_city {
            let city = game.cities.get_mut(&cid).unwrap();
            city.owned_tiles.retain(|tile| *tile != pos);
        }
        game.map.tiles.get_mut(&pos).unwrap().owner_city = None;
    }
    game.map.tiles.get_mut(&out[0]).unwrap().owner_city = Some(home);
    let city = game.cities.get_mut(&home).unwrap();
    city.owned_tiles.push(out[0]);
    for (pos, allowed) in [
        (centre, true),
        (beside, true),
        (out[0], true),
        (out[1], false),
    ] {
        let mut game = game.clone();
        let apostle = faithful(&mut game, "apostle", 0, pos);
        game.units.get_mut(&apostle).unwrap().charges = 3;
        let launch = Action::LaunchInquisition { unit: apostle };
        let evangelize = Action::EvangelizeBelief {
            unit: apostle,
            belief: crate::name!("mosque"),
        };
        for order in [launch, evangelize] {
            let mut game = game.clone();
            let legal = game.legal_actions(0).contains(&order);
            assert_eq!(legal, allowed, "{order:?} at {pos:?}");
            assert_eq!(game.apply(0, &order).is_ok(), allowed, "{pos:?}");
        }
    }
}

/// `0x32db3c` tells the world of a city's new faith whatever turned it, and `0x5baf0c`
/// pays the founder for the first time. An Apostle's own reward asks the same flag.
#[cfg(any())]
fn a_missionarys_conversion_pays_its_founder_the_first_time_a_city_follows() {
    let (mut game, home, target) = two_cities(41_020);
    // The one rival city converted would end the game.
    game.victory_conditions.religious = false;
    found_faith(&mut game, home, &[]);
    game.players[0].age = "normal".to_string();
    let exodus = "exodus_of_the_evangelists".to_string();
    game.players[0].dedications.insert(exodus);
    let at = game.cities[&target].pos;
    let beside = game.nbrs(at)[0];
    let convert = |game: &mut Game| {
        let apostle = faithful(game, "apostle", 0, beside);
        let vendor = game.units.get_mut(&apostle).unwrap();
        vendor.promotions.insert(crate::name!("indulgence_vendor"));
        let city = game.cities.get_mut(&target).unwrap();
        city.atheist_pressure = 0.0;
        city.pressure = [("Elsewhere".to_string(), 1.0)].into_iter().collect();
        let (score, gold) = (game.players[0].era_score, game.players[0].gold);
        game.apply(0, &Action::Spread { unit: apostle }).unwrap();
        let faith = game.players[0].religion.clone();
        assert_eq!(game.city_religion(&game.cities[&target]), faith.as_deref());
        let player = &game.players[0];
        (player.era_score - score, player.gold - gold)
    };
    assert_eq!(convert(&mut game), (2, 100.0));
    assert_eq!(convert(&mut game), (0, 0.0), "it followed the faith before");
}
