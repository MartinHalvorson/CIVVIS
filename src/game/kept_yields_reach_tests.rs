//! What one empire does to another's city, and what is kept about that city
//! afterwards. Each of these went stale in whole games of December 2026.

use super::*;

/// Grassland, a city of seat 0 and one of seat 1 twelve tiles apart, and the
/// yields of both empires kept.
fn neighbours() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for pos in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        // A road a Trader lays by our city would drop what is kept by itself.
        tile.road = 1;
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let ours = game.place_city(0, (8, 12), None);
    let theirs = game.place_city(1, (20, 12), None);
    for pid in 0..2 {
        game.players[pid].civ = "Rome".to_string();
        game.players[pid]
            .civics
            .insert(crate::name!("foreign_trade"));
    }
    game.record_contact(0, 1);
    game.current = 0;
    (game, ours, theirs)
}

/// Seat 0's Trader leaves `from` for `to`.
fn trade(game: &mut Game, from: u32, to: u32) {
    let at = game.cities[&from].pos;
    let trader = game.place_new_unit("trader", 0, at).unwrap();
    game.do_trade_route(0, trader, to).unwrap();
}

fn keep(game: &mut Game) {
    game.keep_rival_yields(true);
    game.keep_own_yields(true);
}

/// What the board gives `cid` when nothing kept may answer.
fn derived(game: &Game, cid: u32) -> Yields {
    let mut fresh = game.clone();
    fresh.keep_rival_yields(false);
    fresh.city_yields(cid)
}

/// `cid`'s yields are kept, then seat 0 does `action`, which changes them.
fn read_again_after(game: &mut Game, cid: u32, action: &Action) {
    let before = game.city_yields(cid);
    game.apply(0, action).unwrap();
    let after = derived(game, cid);
    assert_ne!(after, before, "{action:?} changes the city");
    assert_eq!(game.city_yields(cid), after, "{action:?}");
}

/// The audit names the action that left something stale, read or not.
#[test]
#[should_panic(expected = "Fortify")]
fn the_audit_names_the_action_that_left_a_kept_yield_stale() {
    let (mut game, _, theirs) = neighbours();
    let at = game.nbrs(game.cities[&theirs].pos)[0];
    let unit = game.spawn_unit("warrior", 0, at);
    keep(&mut game);
    game.audit_rival_yields(true);
    game.city_yields(theirs);
    game.cities.get_mut(&theirs).unwrap().pop += 5;
    let _ = game.apply(0, &Action::Fortify { unit });
}

/// Democracy: "Trade Routes to an Ally's or Suzerain city-state's cities
/// provide +4 Food and +4 Production for both cities."
#[test]
fn an_allys_new_government_pays_the_city_it_trades_with() {
    let (mut game, ours, theirs) = neighbours();
    let alliance = AllianceState {
        kind: "military".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 60,
    };
    game.players[0].alliances.insert(1, alliance.clone());
    game.players[1].alliances.insert(0, alliance);
    game.players[0].civics.insert(crate::name!("suffrage"));
    trade(&mut game, ours, theirs);
    keep(&mut game);
    let government = crate::name!("democracy");
    read_again_after(&mut game, theirs, &Action::Government { government });
}

/// The Grand Embassy pays Russia by the other side's lead, which grows as the
/// other side's turn begins.
#[test]
fn what_the_next_seat_learns_pays_the_route_that_reaches_it() {
    let (mut game, ours, theirs) = neighbours();
    game.players[0].civ = "Russia".to_string();
    trade(&mut game, ours, theirs);
    let known = game.players[0].techs.clone();
    game.players[1].techs = known;
    game.players[1].research = Some("pottery".to_string());
    game.players[1].research_progress = 10_000.0;
    keep(&mut game);
    read_again_after(&mut game, ours, &Action::EndTurn);
    assert!(game.players[1].techs.contains(&crate::name!("pottery")));
}

/// The Gold of a route abroad grows with the Railroads on its way, counted as
/// its owner's turn ends.
#[test]
fn railroads_counted_as_the_turn_ends_pay_the_route_over_them() {
    let (mut game, ours, theirs) = neighbours();
    trade(&mut game, ours, theirs);
    keep(&mut game);
    for col in 10..=19 {
        game.map.tiles.get_mut(&(col, 12)).unwrap().road = 5;
    }
    read_again_after(&mut game, ours, &Action::EndTurn);
}

/// An Ice Hockey Rink on `theirs` land with `ours`'s Entertainment Complex beside it, a
/// Stadium short.
fn a_rink_and_no_stadium(game: &mut Game, ours: u32, theirs: u32) -> Name {
    let center = game.cities[&theirs].pos;
    let plot = game.nbrs(center)[0];
    let site = (game.nbrs(plot).into_iter())
        .find(|at| game.wdist(*at, center) == 2)
        .unwrap();
    game.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("ice_hockey_rink"));
    let complex = crate::name!("entertainment_complex");
    let tile = game.map.tiles.get_mut(&site).unwrap();
    (tile.owner_city, tile.district) = (Some(ours), Some(complex));
    game.cities.get_mut(&theirs).unwrap().pop = 12;
    let city = game.cities.get_mut(&ours).unwrap();
    city.owned_tiles.push(site);
    city.districts.insert(complex, site);
    (city.buildings).extend([crate::name!("arena"), crate::name!("zoo")]);
    let owner = city.owner;
    let civic = crate::name!("professional_sports");
    game.players[owner].civics.insert(civic);
    crate::name!("stadium")
}

#[test]
fn a_stadium_bought_beside_a_rivals_rink_pays_the_rink() {
    let (mut game, ours, theirs) = neighbours();
    let building = a_rink_and_no_stadium(&mut game, ours, theirs);
    game.players[0].gold = 100_000.0;
    keep(&mut game);
    let buy = Action::BuyBuilding {
        city: ours,
        building,
        currency: "gold".to_string(),
    };
    read_again_after(&mut game, theirs, &buy);
}

/// Seat 1's turn begins as seat 0's ends, and its Stadium is finished then.
#[test]
fn a_stadium_finished_as_its_owners_turn_begins_pays_a_rivals_rink() {
    let (mut game, theirs, ours) = neighbours();
    let building = a_rink_and_no_stadium(&mut game, ours, theirs);
    let city = game.cities.get_mut(&ours).unwrap();
    city.queue = vec![Item::Building { building }];
    city.production = 10_000.0;
    keep(&mut game);
    read_again_after(&mut game, theirs, &Action::EndTurn);
    assert!(game.cities[&ours].buildings.contains(&building));
}

/// Seat 1's turn begins as seat 0's ends, and its Spy is done with a heist then. What was
/// kept of the robbed city paid for the work until somebody did something else.
#[test]
fn a_work_stolen_as_the_thiefs_turn_begins_pays_the_robbed_city_no_more() {
    let (mut game, ours, _) = neighbours();
    game.grant_great_work(0, "writing", 1, "Homer");
    let (spy, now) = (game.next_id, game.turn);
    game.next_id += 1;
    let mission = SpyMission {
        kind: "great_work_heist".to_string(),
        city: ours,
        target: game.cities[&ours].pos,
        started: now,
        ends: now,
    };
    let thief = Spy {
        id: spy,
        owner: 1,
        level: 3,
        promotions: BTreeSet::new(),
        city: Some(ours),
        ready_turn: now,
        mission: Some(mission),
        sources_city: None,
        sources_until: 0,
        captured_by: None,
    };
    game.spies.insert(spy, thief);
    // Dice settle whether it gets away with it.
    let mut heists = (0..100).map(|seed| {
        let mut played = game.clone();
        played.rng = crate::rng::Rng::new(seed);
        keep(&mut played);
        let before = played.city_yields(ours);
        played.apply(0, &Action::EndTurn).unwrap();
        (before, played)
    });
    let (before, robbed) = (heists.find(|(_, game)| game.players[0].great_work_pieces.is_empty()))
        .expect("one of a hundred heists succeeds");
    let after = derived(&robbed, ours);
    assert!(after.culture < before.culture);
    assert_eq!(robbed.city_yields(ours), after);
}

/// Byzantium's Taxis: a kill presses its Religion on the cities about it, and
/// an attack that touches no city drops nothing by itself.
#[test]
fn a_kill_that_spreads_a_religion_is_noticed_in_the_cities_about_it() {
    let (mut game, _, theirs) = neighbours();
    game.players[0].civ = "Byzantium".to_string();
    game.players[0].religion = Some("A".to_string());
    game.players[1].religion = Some("B".to_string());
    game.at_war.insert(pair(0, 1));
    let near = game.wring(game.cities[&theirs].pos, 3)[0];
    let beside = game.nbrs(near)[0];
    let attacker = game.spawn_unit("warrior", 0, beside);
    let defender = game.spawn_unit("warrior", 1, near);
    game.units.get_mut(&defender).unwrap().hp = 1;
    keep(&mut game);
    game.city_yields(theirs);
    let kept = |game: &Game| {
        game.query_memo
            .rival_yields
            .borrow()
            .yields
            .contains_key(&theirs)
    };
    assert!(kept(&game));
    let pressure = game.cities[&theirs].pressure.clone();
    let target = near;
    let unit = attacker;
    game.apply(0, &Action::Attack { unit, target }).unwrap();
    assert!(!game.units.contains_key(&defender));
    assert_ne!(game.cities[&theirs].pressure, pressure, "Taxis");
    assert!(!kept(&game));
}

/// Seat 0 is at war with seat 1, one Envoy short of Vilnius's Suzerainty, and Vilnius
/// asks it for `unit`. Seat 1's Envoy there pays its Capital 1 Culture.
fn one_envoy_short(unit: &str) -> (Game, u32, u32) {
    let (mut game, ours, theirs) = neighbours();
    let vilnius = game.players.len();
    game.players.push(Player::new(vilnius, "Vilnius", true));
    game.place_city(vilnius, (30, 5), None);
    for pid in 0..2 {
        game.record_contact(pid, vilnius);
    }
    game.players[0].envoys = vec![(vilnius, 2)];
    game.players[1].envoys = vec![(vilnius, 1)];
    let quest = quests::CityStateQuest {
        kind: "train_unit_type".into(),
        target: unit.into(),
        ..quests::CityStateQuest::default()
    };
    game.players[0].quests.insert(vilnius, quest);
    game.players[0].gold = 10_000.0;
    game.at_war.insert(pair(0, 1));
    assert_eq!(game.suzerain_of(vilnius), None);
    (game, ours, theirs)
}

/// The new Suzerain brings the city-state into its war, and the enemy's Envoys there stop
/// paying. What was kept of the enemy's Capital was a Culture too high.
#[test]
fn a_unit_a_city_state_asked_for_takes_its_envoys_pay_from_the_enemy() {
    let (mut game, city, theirs) = one_envoy_short("warrior");
    keep(&mut game);
    let buy = Action::Buy {
        city,
        unit: crate::name!("warrior"),
        formation: 0,
        currency: "gold".to_string(),
    };
    read_again_after(&mut game, theirs, &buy);

    let (mut game, city, theirs) = one_envoy_short("archer");
    game.players[0].techs.insert(crate::name!("archery"));
    let at = game.cities[&city].pos;
    let unit = game.spawn_unit("slinger", 0, at);
    keep(&mut game);
    let to = "archer".to_string();
    read_again_after(&mut game, theirs, &Action::Upgrade { unit, to });
}

/// Culture that waited for a civic makes tourists at home once one is chosen, and seat 1's
/// tourists from everywhere may not outnumber them any more.
#[test]
fn a_new_civic_ends_the_gold_a_culturally_dominant_rivals_route_was_paid() {
    let (mut game, ours, theirs) = neighbours();
    let at = game.cities[&theirs].pos;
    let trader = game.place_new_unit("trader", 1, at).unwrap();
    game.do_trade_route(1, trader, ours).unwrap();
    Arc::make_mut(&mut game.observed_visiting_tourists).insert((1, 0), 3);
    game.players[0].culture_lifetime = 590.0;
    game.players[0].civic_overflow = 12.0;
    assert!(game.culturally_dominates(1, 0));
    keep(&mut game);
    let civic = "code_of_laws".into();
    read_again_after(&mut game, theirs, &Action::Civic { civic });
    assert!(!game.culturally_dominates(1, 0));
}

/// Four civilizations that have met, a city each, twelve tiles apart, and a Trade Route
/// from seat 3 to seat 2. Seat 2's Culture has made `tourists`, and `pulls` is the
/// Tourism of seats 1 and 3 toward it, in visitors.
fn a_route_between_two_others(tourists: f64, pulls: [f64; 2]) -> (Game, u32) {
    let mut game = Game::new_full(4, 60, 24, 86_942, 200, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for pos in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        // As in `neighbours`: a road laid as the turn ends would drop everything.
        tile.road = 1;
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let cities: Vec<u32> = (0..4)
        .map(|pid| game.place_city(pid, (8 + 12 * pid as i32, 12), None))
        .collect();
    for pid in 0..4 {
        game.players[pid].civ = "Rome".to_string();
        (game.players[pid].civics).insert(crate::name!("foreign_trade"));
        for other in 0..pid {
            game.record_contact(other, pid);
        }
    }
    let trader = game.place_new_unit("trader", 3, (44, 12)).unwrap();
    game.do_trade_route(3, trader, cities[2]).unwrap();
    game.players[2].culture_lifetime = 100.0 * tourists;
    let visitor = game.tourism_per_visitor();
    for (pid, pull) in [1, 3].into_iter().zip(pulls) {
        (game.players[pid].tourism_pressure).insert(2, pull * visitor);
    }
    game.current = 0;
    (game, cities[3])
}

/// Of five tourists seat 2 keeps two at home, as many as visit seat 3. As seat 1's turn
/// begins its Wonder draws one more of them, which leaves seat 3 culturally dominant.
#[test]
fn a_third_seats_tourism_pays_the_route_of_the_one_it_makes_dominant() {
    let (mut game, sends) = a_route_between_two_others(5.0, [1.9999, 2.0]);
    let wonder = game.nbrs((20, 12))[0];
    let theirs = game.city_at((20, 12)).unwrap();
    (game.cities.get_mut(&theirs).unwrap().wonders).insert(crate::name!("oracle"), wonder);
    assert!(!game.culturally_dominates(3, 2));
    keep(&mut game);
    read_again_after(&mut game, sends, &Action::EndTurn);
    assert!(game.culturally_dominates(3, 2));
    assert_eq!(game.current, 1);
}

/// Seat 0's new civic makes it a second tourist. Seat 3 would draw two and had only one:
/// both visit it now, more than the one seat 2 keeps at home.
#[test]
fn a_new_civic_pays_the_route_its_tourists_make_dominant() {
    let (mut game, sends) = a_route_between_two_others(1.0, [0.0, 0.0]);
    let visitor = game.tourism_per_visitor();
    game.players[3].tourism_pressure.insert(0, 2.0 * visitor);
    game.players[0].culture_lifetime = 190.0;
    game.players[0].civic_overflow = 12.0;
    assert!(!game.culturally_dominates(3, 2));
    keep(&mut game);
    let civic = "code_of_laws".into();
    read_again_after(&mut game, sends, &Action::Civic { civic });
    assert!(game.culturally_dominates(3, 2));
}
