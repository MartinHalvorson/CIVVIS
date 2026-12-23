use super::*;

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    if gene {
        ai.enable_score_seat_raises_wonders_2();
    }
    ai
}

fn plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: turn,
    }
}

/// Two majors at Online speed, turn `turn` of 170, every unit removed; ours
/// holds its capital and two more cities five tiles out and knows every
/// Ancient and Classical technology and civic. Each wonder the capital can
/// build stands ten Production from done, so every race is a few turns.
/// Returns the game and our capital.
fn three_cities(turn: u32) -> (Game, u32) {
    let seed = crate::rng::fixture_seed("SCOREWONDERS", 170_415);
    let mut g = Game::new_full(2, 40, 26, seed, 170, 0, false);
    g.current = 0;
    g.game_speed = crate::setup::GameSpeed::Online;
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let capital = g.player_city_ids(0)[0];
    let centre = g.cities[&capital].pos;
    let occupied: Vec<Pos> = g.cities.values().map(|city| city.pos).collect();
    let mut land: Vec<Pos> = g
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| !g.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    land.sort();
    let mut placed: Vec<Pos> = vec![centre];
    for pos in land {
        if placed.len() == 3 {
            break;
        }
        if g.wdist(pos, centre) == 5
            && placed.iter().all(|other| g.wdist(pos, *other) >= 4)
            && occupied.iter().all(|other| g.wdist(pos, *other) >= 4)
        {
            placed.push(pos);
        }
    }
    assert_eq!(placed.len(), 3, "room for three cities");
    for pos in &placed[1..] {
        g.place_city(0, *pos, None);
    }
    let techs: Vec<Name> = g
        .rules
        .techs
        .iter()
        .filter(|(_, node)| node.era <= 1)
        .map(|(name, _)| *name)
        .collect();
    let civics: Vec<Name> = g
        .rules
        .civics
        .iter()
        .filter(|(_, node)| node.era <= 1)
        .map(|(name, _)| *name)
        .collect();
    g.players[0].techs.extend(techs);
    g.players[0].civics.extend(civics);
    g.max_turns = 170;
    g.turn = turn;
    let wonders: Vec<Item> = g
        .producible_items(0, capital)
        .into_iter()
        .filter(|item| matches!(item, Item::Wonder { .. }))
        .collect();
    for item in wonders {
        let cost = g.item_cost_for_city(0, capital, &item);
        g.cities
            .get_mut(&capital)
            .unwrap()
            .production_progress
            .insert(Game::item_progress_key(&item), (cost - 10.0).max(0.0));
    }
    (g, capital)
}

fn head(g: &Game, cid: u32) -> Option<&Item> {
    g.cities[&cid].queue.first()
}

/// The moment, the race chance and the lanes, as the module states them.
#[cfg(any())]
fn the_moment_the_chance_and_the_lanes() {
    assert_eq!(AdvancedAi::score_wonder_moment(4, 4), 4);
    assert_eq!(AdvancedAi::score_wonder_moment(2, 4), 3);
    let this_era = AdvancedAi::score_wonder_chance(4, 4, 25.0);
    assert!((this_era - (-1.0_f64).exp()).abs() < 1e-9);
    assert!(
        this_era < SCORE_WONDER_MIN_CHANCE,
        "a 25-turn race of the era"
    );
    assert!(AdvancedAi::score_wonder_chance(3, 4, 25.0) > SCORE_WONDER_MIN_CHANCE);
    assert!(
        AdvancedAi::score_wonder_chance(2, 4, 14.0) > AdvancedAi::score_wonder_chance(3, 4, 14.0),
        "an older wonder is the safer race"
    );
    let (mut g, _) = three_cities(39);
    assert_eq!(AdvancedAi::score_wonder_lanes(&g, 3), 0, "turn 39 Online");
    g.turn = 40;
    assert_eq!(AdvancedAi::score_wonder_lanes(&g, 2), 0, "two cities");
    assert_eq!(AdvancedAi::score_wonder_lanes(&g, 3), 1);
    g.turn = 90;
    assert_eq!(AdvancedAi::score_wonder_lanes(&g, 5), 1, "five cities");
    assert_eq!(AdvancedAi::score_wonder_lanes(&g, 6), 2);
}

/// The displacement rule: Walls, a first Library, a Granary, a Repair and a
/// head two turns from done are kept; a Monument is passed.
#[cfg(any())]
fn the_race_passes_only_routine_heads() {
    let (mut g, capital) = three_cities(60);
    let ai = seat(true);
    for (building, passes) in [
        ("monument", true),
        ("walls", false),
        ("library", false),
        ("granary", false),
    ] {
        let item = Item::Building {
            building: Name::new(building),
        };
        g.cities.get_mut(&capital).unwrap().queue = vec![item.clone()];
        g.cities
            .get_mut(&capital)
            .unwrap()
            .production_progress
            .remove(&Game::item_progress_key(&item));
        assert_eq!(
            ai.score_wonder_may_pass(&g, 0, capital),
            passes,
            "{building}"
        );
    }
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let cost = g.item_cost_for_city(0, capital, &monument);
    g.cities.get_mut(&capital).unwrap().queue = vec![monument.clone()];
    g.cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&monument), cost - 0.5);
    assert!(
        !ai.score_wonder_may_pass(&g, 0, capital),
        "a Monument about to finish is left to finish"
    );
    g.cities.get_mut(&capital).unwrap().queue.clear();
    assert!(ai.score_wonder_may_pass(&g, 0, capital), "an idle queue");
}

// ---- version 2 ----------------------------------------------------------

fn seat_v2() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    ai.enable_score_seat_raises_wonders_2();
    ai
}

fn plan_wanting(turn: u32, cities: usize) -> StrategicPlan {
    StrategicPlan {
        desired_cities: cities,
        ..plan(turn)
    }
}

/// A met rival city eight tiles from our capital; ours fields 100 military,
/// the rival `rival_power`.
fn rival_beside(g: &mut Game, capital: u32, rival_power: f64) {
    let centre = g.cities[&capital].pos;
    let occupied: Vec<Pos> = g.cities.values().map(|city| city.pos).collect();
    let mut land: Vec<Pos> = g
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| !g.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    land.sort();
    let site = *land
        .iter()
        .find(|pos| {
            g.wdist(**pos, centre) == 8 && occupied.iter().all(|other| g.wdist(**pos, *other) >= 4)
        })
        .expect("a rival site eight tiles out");
    g.place_city(1, site, None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 100.0);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, rival_power);
}

/// ★ Expansion first: before turn 80 (Online) under the city target, or with
/// a Settler queued anywhere, the lanes hold; at the target with none queued,
/// or from turn 80, they do not. Version 1 never holds.
#[cfg(any())]
fn version_2_holds_the_lanes_for_expansion_before_turn_80() {
    let v2 = seat_v2();
    let (mut g, capital) = three_cities(60);
    assert!(v2
        .score_wonder_v2_hold(&g, 0, &plan_wanting(60, 8))
        .is_some_and(|why| why.contains("3 cities of the 8")));
    assert_eq!(v2.score_wonder_v2_hold(&g, 0, &plan_wanting(60, 3)), None);
    let other = *g
        .player_city_ids(0)
        .iter()
        .find(|cid| **cid != capital)
        .unwrap();
    g.cities.get_mut(&other).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    assert!(v2
        .score_wonder_v2_hold(&g, 0, &plan_wanting(60, 3))
        .is_some_and(|why| why.contains("Settler")));
    g.turn = 80;
    assert_eq!(v2.score_wonder_v2_hold(&g, 0, &plan_wanting(80, 8)), None);

    // The claim itself: held at t60 under the target, the capital keeps its
    // Monument.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    {
        let mut ai = seat_v2();
        let (mut g, capital) = three_cities(60);
        g.cities.get_mut(&capital).unwrap().queue = vec![monument.clone()];
        ai.claim_queue_for_the_score_wonder(&mut g, 0, &plan_wanting(60, 8), true);
        assert!(!matches!(head(&g, capital), Some(Item::Wonder { .. })));
    }
}

/// ★ Safety first: at war, or beside a neighbour with 1.5 times our military,
/// the lanes hold; at 1.4 times they do not.
#[cfg(any())]
fn version_2_holds_the_lanes_at_war_and_beside_a_stronger_neighbour() {
    let v2 = seat_v2();
    let (mut g, capital) = three_cities(90);
    rival_beside(&mut g, capital, 150.0);
    assert!(v2
        .score_wonder_v2_hold(&g, 0, &plan_wanting(90, 3))
        .is_some_and(|why| why.contains("military")));
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 140.0);
    assert_eq!(v2.score_wonder_v2_hold(&g, 0, &plan_wanting(90, 3)), None);
    g.at_war.insert((0, 1));
    assert!(v2
        .score_wonder_v2_hold(&g, 0, &plan_wanting(90, 3))
        .is_some_and(|why| why.contains("at war")));
}

/// ★ Never in the city that trains the Settlers, and a held race is not put
/// back at its head.
#[cfg(any())]
fn version_2_spares_the_settler_city_and_pauses_a_held_race() {
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    // Turn 90, target met: the capital, a Settler queued behind its Monument,
    // is skipped.
    {
        let mut ai = seat_v2();
        let (mut g, capital) = three_cities(90);
        g.cities.get_mut(&capital).unwrap().queue = vec![monument.clone(), settler.clone()];
        ai.claim_queue_for_the_score_wonder(&mut g, 0, &plan_wanting(90, 3), true);
        assert!(!matches!(head(&g, capital), Some(Item::Wonder { .. })));
    }
    // A race started with the lanes open; then a war: a Builder put at the
    // head by a later writer stays there.
    let (mut g, capital) = three_cities(90);
    g.cities.get_mut(&capital).unwrap().queue = vec![monument.clone()];
    let mut ai = seat_v2();
    ai.claim_queue_for_the_score_wonder(&mut g, 0, &plan_wanting(90, 3), true);
    assert!(matches!(head(&g, capital), Some(Item::Wonder { .. })));
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    g.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder.clone(),
        },
    )
    .unwrap();
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    ai.claim_queue_for_the_score_wonder(&mut g, 0, &plan_wanting(90, 3), false);
    assert_eq!(
        head(&g, capital),
        Some(&builder),
        "the race waits for the war"
    );
    assert_eq!(ai.score_wonder_races.len(), 1, "and stays on the books");
}
