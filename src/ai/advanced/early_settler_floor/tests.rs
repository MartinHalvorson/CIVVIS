use super::*;

#[path = "first_trader_tests.rs"]
mod first_trader_tests;

/// A founded capital and a second city four or more tiles away, both idle at
/// population 4, every unit removed, so no Settler walks and none is queued.
fn two_idle_cities() -> (Game, u32, u32) {
    idle_cities_with_players(1)
}

fn idle_cities_with_players(players: usize) -> (Game, u32, u32) {
    let mut game = Game::new_full(players, 32, 20, 936_224, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, home) > 6 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("a legal second site");
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    game.turn = 20;
    (game, capital, second)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_early_settler_floor();
    ai
}

fn settlers_queued(game: &Game) -> Vec<u32> {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            )
        })
        .collect()
}

/// The blocked case: two idle cities short of the floor before the band
/// turn queue exactly one Settler, in the city that trains it soonest; off,
/// nothing moves.
#[test]
fn a_short_empire_queues_one_settler_before_the_band_turn() {
    let (game, _capital, _second) = two_idle_cities();
    assert!(
        game.turn < game.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN),
        "fixture inside the window"
    );
    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_early_settler_floor(&mut off, 0, &plan);
    assert!(settlers_queued(&off).is_empty(), "off: no claim");

    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    assert!(
        ai.base.has_practical_settle_site(&on, 0),
        "fixture has a site"
    );
    ai.claim_early_settler_floor(&mut on, 0, &plan);
    let queued = settlers_queued(&on);
    assert_eq!(queued.len(), 1, "one Settler at a time");
    assert!(
        ai.early_settler_floor_holds(&on, 0, queued[0], &plan),
        "the floor keeps the Settler it queued"
    );
    // A second pass with the Settler already queued adds nothing.
    ai.claim_early_settler_floor(&mut on, 0, &plan);
    assert_eq!(
        settlers_queued(&on).len(),
        1,
        "no second Settler while one is in production"
    );
}

#[test]
fn the_floor_waits_for_a_stranded_settlers_next_search() {
    use super::super::settler_brake_counts_the_wanderer_2::STRANDED_BRAKE_TURNS;

    let (mut game, capital, second) = two_idle_cities();
    let home = game.cities[&capital].pos;
    let walker = game.spawn_unit("settler", 0, home);
    let mut ai = armed();
    ai.enable_settler_brake_counts_the_wanderer_2();
    ai.settler_stranded_at.insert(walker, (home, game.turn));
    let starts = |ai: &AdvancedAi, g: &Game| {
        let mut copy = g.clone();
        let mut plan = ai.assess(g, 0);
        plan.desired_cities = 6;
        ai.claim_early_settler_floor(&mut copy, 0, &plan);
        settlers_queued(&copy).len()
    };
    assert_eq!(starts(&ai, &game), 1, "two cities still need their opening");
    let third = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            !game.rules.is_water(tile)
                && game.wdist(home, **pos) >= 5
                && game.wdist(game.cities[&second].pos, **pos) >= 5
        })
        .map(|(pos, _)| *pos)
        .min()
        .unwrap();
    game.found_city_for(0, third, None);
    assert_eq!(starts(&armed(), &game), 1, "the ordinary floor is open");
    assert_eq!(starts(&ai, &game), 0, "the walker found no reachable site");
    game.turn += STRANDED_BRAKE_TURNS - 1;
    assert_eq!(starts(&ai, &game), 0);
    game.turn += 1;
    assert_eq!(
        starts(&ai, &game),
        1,
        "a stale report cannot stop expansion"
    );
    ai.settler_stranded_at.insert(walker, (home, game.turn));
    ai.set_rival_rules_frozen();
    assert_eq!(
        starts(&ai, &game),
        1,
        "the calibrated field stays unchanged"
    );
}

/// The bounds: past the band turn, with two walkers already out, or with
/// every city recently attacked or building its Walls, nothing is claimed.
#[test]
fn the_floor_yields_to_the_band_turn_walkers_and_local_defence() {
    let ai = armed();
    let (game, capital, second) = two_idle_cities();

    let mut late = game.clone();
    late.turn = late.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN);
    let plan = ai.assess(&late, 0);
    ai.claim_early_settler_floor(&mut late, 0, &plan);
    assert!(settlers_queued(&late).is_empty(), "past the window");

    let mut walking = game.clone();
    let home = walking.cities[&capital].pos;
    walking.spawn_unit("settler", 0, home);
    walking.spawn_unit("settler", 0, home);
    let plan = ai.assess(&walking, 0);
    ai.claim_early_settler_floor(&mut walking, 0, &plan);
    assert!(
        settlers_queued(&walking).is_empty(),
        "two walkers already out"
    );

    let mut attacked = game.clone();
    for cid in [capital, second] {
        attacked.cities.get_mut(&cid).unwrap().last_attacked = attacked.turn;
    }
    let plan = ai.assess(&attacked, 0);
    ai.claim_early_settler_floor(&mut attacked, 0, &plan);
    assert!(
        settlers_queued(&attacked).is_empty(),
        "attacked cities keep their queues"
    );

    let mut walled = game.clone();
    for cid in [capital, second] {
        walled.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
            building: crate::name!("walls"),
        }];
    }
    let plan = ai.assess(&walled, 0);
    ai.claim_early_settler_floor(&mut walled, 0, &plan);
    assert!(
        settlers_queued(&walled).is_empty(),
        "Walls keep their queue"
    );
}

/// The positive control for displacement: a routine building at the head of
/// both queues gives way to the Settler and keeps its progress behind it.
#[test]
fn a_routine_building_gives_way_and_keeps_its_progress() {
    let ai = armed();
    let (mut game, capital, second) = two_idle_cities();
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.queue = vec![granary.clone()];
        city.production = 7.0;
    }
    let plan = ai.assess(&game, 0);
    ai.claim_early_settler_floor(&mut game, 0, &plan);
    let queued = settlers_queued(&game);
    assert_eq!(queued.len(), 1, "one routine queue gives way");
    assert!(
        game.item_invested_production(queued[0], &granary) >= 7.0 - 1e-9,
        "the displaced Granary keeps its progress"
    );
}

fn watched_wall_wing() -> (Game, AdvancedAi, u32, u32, u32, u32, Item) {
    let (mut g, capital, wing) = idle_cities_with_players(3);
    // Give the second city a genuine nearby enemy as well as a host quote.
    for pid in [1, 2] {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Pangaea;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.turn = 24;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0]
        .techs
        .extend([crate::name!("archery"), crate::name!("masonry")]);
    let home = g.cities[&capital].pos;
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 52.0), (1, 158.0)]);
    let near = g
        .nbrs(home)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|tile| !g.rules.is_water(tile)))
        .unwrap();
    let rival = g.spawn_unit("warrior", 1, near);
    let walker = g.spawn_unit("settler", 0, g.cities[&wing].pos);
    let wall = Item::Building {
        building: crate::name!("walls"),
    };
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    g.cities.get_mut(&capital).unwrap().queue = vec![wall.clone()];
    std::sync::Arc::make_mut(&mut g.host_buildable).insert(
        wing,
        [
            (
                Game::production_block_key(&archer),
                crate::game::HostMenuEntry {
                    cost: Some(30.0),
                    turns: Some(4.0),
                },
            ),
            (
                Game::production_block_key(&AdvancedAi::early_settler_item()),
                crate::game::HostMenuEntry {
                    cost: Some(70.0),
                    turns: Some(11.0),
                },
            ),
        ]
        .into_iter()
        .collect(),
    );
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_early_settler_floor();
    ai.enable_near_rival_deterrence();
    ai.enable_near_rival_deterrence_opens_early();
    ai.remember_capital_watch_sightings(&g, 0);
    (g, ai, capital, wing, rival, walker, wall)
}

#[test]
fn a_quick_wing_archer_supports_the_capital_without_touching_its_walls_or_existing_settler() {
    let (mut g, ai, capital, wing, rival, walker, wall) = watched_wall_wing();
    let mut plan = ai.assess(&g, 0);
    plan.strategy = GrandStrategy::Expansion;
    plan.threatened_city = None;
    plan.desired_cities = 6;
    assert!(ai.base.has_practical_settle_site(&g, 0));
    assert!(g.can_produce(0, wing, &AdvancedAi::early_settler_item()));
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    assert_eq!(
        ai.repeat_settler_yields_to_capital_shooter(&g, 0, wing, &plan, 11.0),
        Some((archer.clone(), 4.0))
    );

    let mut quiet = g.clone();
    quiet.remove_unit(rival);
    ai.claim_early_settler_floor(&mut quiet, 0, &plan);
    assert_eq!(settlers_queued(&quiet), vec![wing]);

    let mut first = g.clone();
    first.remove_unit(walker);
    ai.claim_early_settler_floor(&mut first, 0, &plan);
    assert_eq!(settlers_queued(&first), vec![wing]);

    let mut garrisoned = g.clone();
    garrisoned.spawn_unit("archer", 0, g.cities[&capital].pos);
    ai.claim_early_settler_floor(&mut garrisoned, 0, &plan);
    assert_eq!(settlers_queued(&garrisoned), vec![wing]);

    let mut slow = g.clone();
    std::sync::Arc::make_mut(&mut slow.host_buildable)
        .get_mut(&wing)
        .unwrap()
        .get_mut(&Game::production_block_key(&archer))
        .unwrap()
        .turns = Some(6.0);
    ai.claim_early_settler_floor(&mut slow, 0, &plan);
    assert_eq!(settlers_queued(&slow), vec![wing]);

    let mut paid = g.clone();
    paid.cities
        .get_mut(&wing)
        .unwrap()
        .production_progress
        .insert(
            Game::production_block_key(&AdvancedAi::early_settler_item()),
            1.0,
        );
    ai.claim_early_settler_floor(&mut paid, 0, &plan);
    assert_eq!(settlers_queued(&paid), vec![wing]);

    ai.claim_early_settler_floor(&mut g, 0, &plan);
    assert!(g.cities[&wing].queue.is_empty());
    ai.claim_deterrence_unit(&mut g, 0, &plan);
    assert_eq!(g.cities[&wing].queue.first(), Some(&archer));
    assert_eq!(g.cities[&capital].queue.first(), Some(&wall));
    assert!(g
        .units
        .get(&walker)
        .is_some_and(|unit| unit.kind == "settler"));
    // A fresh pass never puts the displaced repeat Settler over that Archer.
    ai.claim_early_settler_floor(&mut g, 0, &plan);
    assert_eq!(g.cities[&wing].queue.first(), Some(&archer));
}
