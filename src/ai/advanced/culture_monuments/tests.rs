use super::*;

/// One major: our capital and a second city, every unit removed, turn 30, and
/// 50 Production banked on each city's Monument so it finishes inside the cap.
/// Returns the game, the two cities and the Monument item.
fn two_cities() -> (Game, Vec<u32>, Item) {
    let mut game = Game::new_full(1, 32, 20, 936_431, 200, 0, false);
    // Rome's Trajan's Column founds every city with a Monument.
    game.players[0].civ = "Gran Colombia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=8).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(0, *sites.first().expect("fixture: a second site"), None);
    let cities = game.player_city_ids(0);
    assert_eq!(cities.len(), 2, "fixture: two cities");
    game.turn = 30;
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    for cid in &cities {
        let city = game.cities.get_mut(cid).unwrap();
        city.queue.clear();
        city.production_progress
            .insert(Game::item_progress_key(&monument), 50.0);
        assert!(
            game.can_produce(0, *cid, &monument),
            "fixture: every city can build its Monument"
        );
    }
    (game, cities, monument)
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_culture_seat_monuments();
    }
    ai
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: crate::name::Name::new(name),
    }
}

fn claim(ai: &AdvancedAi, game: &mut Game) {
    let plan = ai.assess(game, 0);
    ai.claim_culture_monuments(game, 0, &plan);
}

/// Every city of a Culture seat training a Scout puts its Monument first and
/// the claim holds; off, or for a Domination seat, nothing moves; a Settler
/// keeps its queue.
#[test]
fn a_culture_seat_claims_every_citys_monument() {
    let (game, cities, monument) = two_cities();
    let mut busy = game.clone();
    for cid in &cities {
        busy.cities.get_mut(cid).unwrap().queue = vec![unit("scout")];
    }

    for (ai, why) in [
        (seat(VictoryTarget::Culture, false), "off"),
        (seat(VictoryTarget::Domination, true), "a Domination seat"),
    ] {
        let mut kept = busy.clone();
        claim(&ai, &mut kept);
        for cid in &cities {
            assert_eq!(
                kept.cities[cid].queue.first(),
                Some(&unit("scout")),
                "{why}: no claim"
            );
        }
    }

    let ai = seat(VictoryTarget::Culture, true);
    let mut on = busy.clone();
    claim(&ai, &mut on);
    let plan = ai.assess(&on, 0);
    for cid in &cities {
        assert_eq!(
            on.cities[cid].queue.first(),
            Some(&monument),
            "the Monument goes first"
        );
        assert!(ai.culture_monument_holds(&on, 0, *cid, &plan, &monument));
    }

    let mut pump = busy.clone();
    pump.cities.get_mut(&cities[0]).unwrap().queue = vec![unit("settler")];
    claim(&ai, &mut pump);
    assert_eq!(
        pump.cities[&cities[0]].queue.first(),
        Some(&unit("settler")),
        "a Settler keeps its queue"
    );
}

/// A city with its Monument built claims nothing more.
#[test]
fn a_built_monument_is_not_claimed_again() {
    let (mut game, cities, monument) = two_cities();
    let Item::Building { building } = monument else {
        unreachable!()
    };
    game.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(building);
    let ai = seat(VictoryTarget::Culture, true);
    let plan = ai.assess(&game, 0);
    assert!(ai
        .culture_monument_item(&game, 0, cities[0], &plan)
        .is_none());
    assert!(ai
        .culture_monument_item(&game, 0, cities[1], &plan)
        .is_some());
}

#[test]
fn culture_seat_monuments_2_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers("culture-seat-monuments", |ai| {
        ai.culture_seat_monuments
    });
}

/// Two majors at war: our capital, a second city at least eight tiles away
/// with a Scout at the head of both queues and 50 Production banked on each
/// Monument, and the rival's Warrior beside the second city, out of the
/// capital's six tiles. Returns the game, `[capital, second]` and the
/// Monument item.
fn at_war_with_a_soldier_beside_one_city() -> (Game, Vec<u32>, Item) {
    let mut game = Game::new_full(2, 40, 24, 7_953, 300, 0, false);
    game.players[0].civ = "Gran Colombia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let land = |game: &Game, pos: &Pos| !game.rules.is_water(&game.map.tiles[pos]);
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .filter(|pos| (8..=10).contains(&game.wdist(**pos, home)) && land(&game, pos))
        .copied()
        .collect();
    sites.sort();
    let second = *sites.first().expect("fixture: a second site");
    game.place_city(0, second, None);
    let cities = game.player_city_ids(0);
    let second_city = *cities.iter().find(|cid| **cid != capital).unwrap();
    let mut posts: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .filter(|pos| {
            game.wdist(**pos, second) == 1
                && game.wdist(**pos, home) > MONUMENT_THREAT_RADIUS
                && land(&game, pos)
        })
        .copied()
        .collect();
    posts.sort();
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    game.spawn_unit("warrior", 1, *posts.first().expect("fixture: a post"));
    game.turn = 30;
    game.current = 0;
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    for cid in &cities {
        let city = game.cities.get_mut(cid).unwrap();
        city.queue = vec![unit("scout")];
        city.production_progress
            .insert(Game::item_progress_key(&monument), 50.0);
    }
    (game, vec![capital, second_city], monument)
}

// ---- `science-seat-monuments` ----------------------------------------------

fn science_seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if gene {
        ai.enable_science_seat_monuments();
    }
    ai
}

fn building(name: &str) -> Item {
    Item::Building {
        building: crate::name::Name::new(name),
    }
}

/// The claim's first item in every city of ours, in city order.
fn heads(game: &Game, cities: &[u32]) -> Vec<Option<Item>> {
    cities
        .iter()
        .map(|cid| game.cities[cid].queue.first().cloned())
        .collect()
}

/// A third land site of ours, at least five tiles from each city in
/// `cities`, within ten of the first and, given `clear_of`, more than
/// [`MONUMENT_THREAT_RADIUS`] tiles from it. The new city's Monument has 50
/// Production banked and the queue is `head`.
fn add_city(game: &mut Game, cities: &[u32], clear_of: Option<Pos>, head: Item) -> u32 {
    let taken: Vec<Pos> = cities.iter().map(|cid| game.cities[cid].pos).collect();
    let site = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            !game.rules.is_water(tile)
                && game.wdist(**pos, taken[0]) <= 10
                && taken.iter().all(|t| game.wdist(**pos, *t) >= 5)
                && clear_of.is_none_or(|post| game.wdist(**pos, post) > MONUMENT_THREAT_RADIUS)
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: a third site");
    game.place_city(0, site, None);
    let cid = *game
        .player_city_ids(0)
        .iter()
        .find(|cid| !cities.contains(cid))
        .expect("fixture: the third city");
    let monument = building("monument");
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue = vec![head];
    city.production_progress
        .insert(Game::item_progress_key(&monument), 50.0);
    cid
}

/// [`two_cities`] and a third city, every queue idle.
fn three_cities() -> (Game, Vec<u32>, Item) {
    let (mut game, mut cities, monument) = two_cities();
    let third = add_city(&mut game, &cities, None, unit("scout"));
    game.cities.get_mut(&third).unwrap().queue.clear();
    cities.push(third);
    for cid in &cities {
        assert!(
            game.can_produce(0, *cid, &monument),
            "fixture: every city can build its Monument"
        );
    }
    (game, cities, monument)
}

#[test]
fn science_seat_monuments_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers("science-seat-monuments", |ai| {
        ai.science_seat_monuments
    });
}

/// From the third city on, every city of a Science seat training a Scout
/// puts its Monument first and the claim holds. Two cities claim nothing;
/// off, with only the Culture gene, or for a Domination seat nothing moves.
#[test]
fn a_science_seat_claims_every_citys_monument_from_its_third_city() {
    let (game, cities, monument) = three_cities();
    let mut busy = game.clone();
    for cid in &cities {
        busy.cities.get_mut(cid).unwrap().queue = vec![unit("scout")];
    }
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    domination.enable_science_seat_monuments();
    for (ai, why) in [
        (science_seat(false), "off"),
        (seat(VictoryTarget::Science, true), "the Culture gene alone"),
        (domination, "a Domination seat"),
    ] {
        let mut kept = busy.clone();
        claim(&ai, &mut kept);
        assert_eq!(
            heads(&kept, &cities),
            vec![Some(unit("scout")); 3],
            "{why}: no claim"
        );
    }

    let ai = science_seat(true);
    let mut on = busy.clone();
    claim(&ai, &mut on);
    let plan = ai.assess(&on, 0);
    for cid in &cities {
        assert_eq!(
            on.cities[cid].queue.first(),
            Some(&monument),
            "the Monument goes first"
        );
        assert!(ai.culture_monument_holds(&on, 0, *cid, &plan, &monument));
    }

    let (mut two, pair, _) = two_cities();
    for cid in &pair {
        two.cities.get_mut(cid).unwrap().queue = vec![unit("scout")];
    }
    let plan = ai.assess(&two, 0);
    assert!(ai.culture_monument_item(&two, 0, pair[1], &plan).is_none());
    claim(&ai, &mut two);
    assert_eq!(
        heads(&two, &pair),
        vec![Some(unit("scout")); 2],
        "two cities wait for the third"
    );
}

/// Science (a Library, a Campus), a Settler and Walls keep their queue on a
/// Science seat; a Culture seat's claim passes the Library and the Campus.
#[test]
fn science_settlers_and_walls_keep_a_science_seats_queue() {
    let (game, cities, monument) = three_cities();
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: game.cities[&cities[2]].pos,
    };
    let mut busy = game.clone();
    for (cid, head) in cities
        .iter()
        .zip([building("library"), unit("settler"), campus.clone()])
    {
        busy.cities.get_mut(cid).unwrap().queue = vec![head];
    }

    let mut science = busy.clone();
    claim(&science_seat(true), &mut science);
    assert_eq!(
        heads(&science, &cities),
        vec![
            Some(building("library")),
            Some(unit("settler")),
            Some(campus.clone())
        ],
        "science and the Settler keep their queue"
    );

    let mut culture = busy.clone();
    claim(&seat(VictoryTarget::Culture, true), &mut culture);
    assert_eq!(
        heads(&culture, &cities),
        vec![
            Some(monument.clone()),
            Some(unit("settler")),
            Some(monument.clone())
        ],
        "the Culture seat passes science"
    );

    let mut walls = game.clone();
    walls.cities.get_mut(&cities[0]).unwrap().queue = vec![building("walls")];
    claim(&science_seat(true), &mut walls);
    assert_eq!(
        walls.cities[&cities[0]].queue.first(),
        Some(&building("walls"))
    );
}

/// A Culture seat plays as before with the Science gene on: the same heads
/// after the claim on an open board and at war, and no claim through the war
/// for version one.
#[test]
fn a_culture_seat_plays_as_before_with_the_science_gene_on() {
    let (game, cities, _) = three_cities();
    let mut busy = game.clone();
    for (cid, head) in cities
        .iter()
        .zip([unit("scout"), building("library"), unit("settler")])
    {
        busy.cities.get_mut(cid).unwrap().queue = vec![head];
    }
    let (war, war_cities, _) = at_war_with_a_soldier_beside_one_city();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 0,
    };
    for v2 in [false, true] {
        let mut culture = seat(VictoryTarget::Culture, true);
        if v2 {
            culture.enable_culture_seat_monuments();
        }
        let mut both = culture.clone();
        both.enable_science_seat_monuments();
        let (mut before, mut after) = (busy.clone(), busy.clone());
        claim(&culture, &mut before);
        claim(&both, &mut after);
        assert_eq!(heads(&before, &cities), heads(&after, &cities), "v2 {v2}");

        let (mut before, mut after) = (war.clone(), war.clone());
        culture.claim_culture_monuments(&mut before, 0, &plan);
        both.claim_culture_monuments(&mut after, 0, &plan);
        assert_eq!(
            heads(&before, &war_cities),
            heads(&after, &war_cities),
            "v2 {v2} at war"
        );
        if !v2 {
            assert_eq!(heads(&after, &war_cities), vec![Some(unit("scout")); 2]);
        }
    }

    let mut idle = seat(VictoryTarget::Culture, false);
    idle.enable_science_seat_monuments();
    let mut kept = busy.clone();
    claim(&idle, &mut kept);
    assert_eq!(heads(&kept, &cities), heads(&busy, &cities));
}

/// At war with a major, a Science seat claims the idle queues of its cities
/// out of the rival's reach and holds the one with the rival's soldier
/// beside it; a soldier at the head (a Scout) and the plan's threatened city
/// keep their queue.
#[test]
fn a_science_seat_claims_through_the_war_outside_the_soldiers_reach() {
    let (mut game, mut cities, monument) = at_war_with_a_soldier_beside_one_city();
    let post = game
        .player_unit_ids(1)
        .into_iter()
        .map(|uid| game.units[&uid].pos)
        .next()
        .expect("fixture: the rival's soldier");
    let third = add_city(&mut game, &cities, Some(post), unit("scout"));
    cities.push(third);
    for cid in &cities {
        game.cities.get_mut(cid).unwrap().queue.clear();
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 0,
    };

    let mut off = game.clone();
    science_seat(false).claim_culture_monuments(&mut off, 0, &plan);
    assert_eq!(heads(&off, &cities), vec![None; 3]);

    let ai = science_seat(true);
    let mut on = game.clone();
    ai.claim_culture_monuments(&mut on, 0, &plan);
    assert_eq!(
        heads(&on, &cities),
        vec![Some(monument.clone()), None, Some(monument.clone())],
        "the cities out of reach claim; the one beside the soldier holds"
    );
    assert!(ai.culture_monument_holds(&on, 0, cities[0], &plan, &monument));
    assert!(ai.culture_monument_item(&on, 0, cities[1], &plan).is_none());

    let mut soldier = game.clone();
    soldier.cities.get_mut(&cities[2]).unwrap().queue = vec![unit("scout")];
    ai.claim_culture_monuments(&mut soldier, 0, &plan);
    assert_eq!(
        soldier.cities[&cities[2]].queue.first(),
        Some(&unit("scout")),
        "a soldier keeps its queue at war"
    );

    let mut threatened = game.clone();
    let plan = StrategicPlan {
        threatened_city: Some(cities[2]),
        ..plan
    };
    ai.claim_culture_monuments(&mut threatened, 0, &plan);
    assert_eq!(
        threatened.cities[&cities[2]].queue.first(),
        None,
        "the plan's threatened city keeps its queue"
    );
}

#[test]
fn fogged_rival_soldier_does_not_mark_city_under_arms() {
    let mut g = Game::new_full(2, 32, 20, 7_959, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, (4, 8), None);
    g.found_city_for(1, (20, 8), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let fogged = (9, 8);
    assert!(g.wdist(home, fogged) <= MONUMENT_THREAT_RADIUS);
    g.spawn_test_unit("warrior", 1, fogged);
    assert!(
        !AdvancedAi::monument_city_under_arms(&g, 0, home),
        "an unseen rival soldier in fog must not trip monument_city_under_arms"
    );
    g.spawn_test_unit("scout", 0, (8, 8));
    assert!(
        AdvancedAi::monument_city_under_arms(&g, 0, home),
        "once spotted by a friendly unit, the rival soldier marks the city under arms"
    );
}

#[test]
fn culture_monument_spares_near_done_head_and_keeps_frozen_parity() {
    let (mut g, cities, monument) = two_cities();
    let city = cities[0];
    let granary = building("granary");
    g.players[0].techs.insert(crate::name!("pottery"));
    let cost = g.item_cost_for_city(0, city, &granary);
    let prod = g.city_yields(city).production.max(1.0);
    {
        let c = g.cities.get_mut(&city).unwrap();
        c.queue = vec![granary.clone()];
        // ~1.5 turns remaining: > 1 turn (so culture_theater_may_defer passes),
        // <= 2.0 turns (so near-done-work-finishes restores it).
        c.production = (cost - 1.5 * prod).max(1.0);
    }
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.enable_near_done_work_finishes();

    let mut live_g = g.clone();
    claim(&ai, &mut live_g);
    assert_eq!(
        live_g.cities[&city].queue.first(),
        Some(&granary),
        "near-done invested Granary should finish instead of ping-ponging with Monument"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    claim(&frozen, &mut g);
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&monument),
        "frozen rival chair preserves pre-fix behavior"
    );
}

#[test]
fn adaptive_monument_spares_producer_zone_claim_and_keeps_frozen_parity() {
    let (mut g, ranked) =
        crate::ai::industrial_zones::tests::producer_empire("MONUMENTIZ", 94_201, 1);
    g.players[0].civ = "Gran Colombia".into();
    let city = ranked[0];
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .retain(|b| *b != crate::name!("monument"));
    crate::game::install_test_district(&mut g, city, "industrial_zone");
    g.board_written();
    let workshop = building("workshop");
    let monument = building("monument");
    g.cities.get_mut(&city).unwrap().queue = vec![workshop.clone()];

    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_adaptive_and_diplomat_monuments();
    ai.enable_industrial_zone_claims_the_producer_queue();
    let plan = ai.assess(&g, 0);
    assert!(
        ai.producer_zone_claim_holds(&g, 0, city, &plan, &workshop),
        "fixture: Workshop holds as an Industrial Zone producer claim"
    );
    assert!(
        ai.culture_monument_item(&g, 0, city, &plan).is_some(),
        "fixture: city is eligible for adaptive-and-diplomat-monuments"
    );

    let mut live_g = g.clone();
    ai.claim_culture_monuments(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&city].queue.first(),
        Some(&workshop),
        "Monument claim leaves an Industrial Zone producer claim intact instead of wasting the 1/turn zone claim"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    frozen.claim_culture_monuments(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&monument),
        "frozen rival chair preserves pre-fix Monument override"
    );
}

#[test]
fn culture_monument_spares_invested_builder_with_frozen_parity() {
    let (mut g, cities, monument) = two_cities();
    let city = cities[0];
    let builder = unit("builder");
    {
        let c = g.cities.get_mut(&city).unwrap();
        c.queue = vec![builder.clone()];
        c.production = 5.0;
    }
    let ai = seat(VictoryTarget::Culture, true);
    let mut live_g = g.clone();
    claim(&ai, &mut live_g);
    assert_eq!(
        live_g.cities[&city].queue.first(),
        Some(&builder),
        "planning Monument claim spares an already-invested Builder instead of ping-ponging"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    claim(&frozen, &mut g);
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&monument),
        "frozen rival preserves legacy Monument displacement over Builder"
    );
}

#[test]
fn planning_science_uses_adaptive_monument_claim_from_three_cities() {
    let (g, cities, monument) = three_cities();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_adaptive_and_diplomat_monuments();
    assert!(!ai.science_seat_monuments);
    let plan = ai.assess(&g, 0);
    assert!(
        ai.culture_monument_item(&g, 0, cities[0], &plan)
            .is_some_and(|(item, _)| item == monument),
        "planning Science seat with adaptive-and-diplomat-monuments claims Monuments from 3 cities"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.culture_monument_item(&g, 0, cities[0], &plan),
        None,
        "frozen rival chair preserves off behavior without science-seat-monuments"
    );
}

#[test]
fn large_nobarb_auto_arms_monuments_across_every_lane_with_parity() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(8, 76, 48, 936_439, 200, 0);
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        g.players[0].civ = "Gran Colombia".to_string();
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        g.apply(0, &Action::FoundCity { unit: settler })
            .expect("fixture: capital founds");
        for uid in g.player_unit_ids(0) {
            g.remove_unit(uid);
        }
        let capital = g.player_city_ids(0)[0];
        let home = g.cities[&capital].pos;
        let mut sites: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                (5..=14).contains(&g.wdist(**pos, home)) && !g.rules.is_water(tile)
            })
            .map(|(pos, _)| *pos)
            .collect();
        sites.sort();
        let mut placed = vec![home];
        for pos in sites {
            if placed.iter().all(|other| g.wdist(*other, pos) >= 5) {
                g.place_city(0, pos, None);
                placed.push(pos);
                if placed.len() == 3 {
                    break;
                }
            }
        }
        let cities = g.player_city_ids(0);
        assert_eq!(cities.len(), 3, "fixture: three cities");
        g.turn = 30;
        let monument = building("monument");
        for cid in &cities {
            let city = g.cities.get_mut(cid).unwrap();
            city.queue = vec![unit("scout")];
            city.production_progress
                .insert(Game::item_progress_key(&monument), 50.0);
        }
        (g, cities, monument)
    };
    let (g, cities, monument) = make_board(false);
    let (with_barbs, barb_cities, _) = make_board(true);

    for target in [
        None,
        Some(VictoryTarget::Culture),
        Some(VictoryTarget::Science),
        Some(VictoryTarget::Religion),
        Some(VictoryTarget::Domination),
    ] {
        let ai = match target {
            Some(t) => AdvancedAi::targeting(t),
            None => AdvancedAi::new(),
        };
        assert!(!ai.culture_seat_monuments && !ai.science_seat_monuments);
        let plan = ai.assess(&g, 0);
        assert!(
            ai.culture_monument_item(&g, 0, cities[0], &plan)
                .is_some_and(|(item, _)| item == monument),
            "large No-Barbarians auto-arms Monuments for lane {target:?}"
        );

        let barb_plan = ai.assess(&with_barbs, 0);
        assert_eq!(
            ai.culture_monument_item(&with_barbs, 0, barb_cities[0], &barb_plan),
            None,
            "Barbarian board preserves Monument parity for lane {target:?}"
        );

        let mut frozen = ai;
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.culture_monument_item(&g, 0, cities[0], &plan),
            None,
            "frozen rival preserves Monument parity for lane {target:?}"
        );
    }
}
