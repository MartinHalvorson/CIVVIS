use super::*;

/// A founded capital and a second city four to six tiles away, both idle at
/// population 4, every unit removed, so no Settler walks and none is queued.
/// The turn is the first one past the opening floor's window.
fn two_idle_cities() -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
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
    game.turn = game.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN);
    (game, capital, second)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_holdable_land_keeps_settling();
    ai
}

/// Keep the neighbours and their yields. The centre, the only plot the
/// host has not blocked, can look valuable before a scout reveals it.
#[test]
fn a_city_trains_for_the_surveyed_site_only_after_it_is_revealed() {
    let (mut game, capital, _) = two_idle_cities();
    let from = game.cities[&capital].pos;
    let clear = HoldableLandThreats::default();
    let mut ai = armed();
    let (site, _) = ai.holdable_land_seat(&game, 0, from, 0, &clear).unwrap();
    // Grow the rest of the empire away from this frontier.
    while game.player_city_ids(0).len() < BasicAi::SETTLER_BACKLOG_V2_MIN_CITIES {
        let pos = game
            .map
            .tiles
            .iter()
            .find(|(p, tile)| {
                !game.rules.is_water(tile)
                    && game.rules.is_passable(tile)
                    && game.wdist(**p, site) > 6
                    && game.cities.values().all(|c| game.wdist(**p, c.pos) >= 4)
            })
            .map(|(&p, _)| p)
            .unwrap();
        game.found_city_for(0, pos, None);
    }
    let known = game.map.tiles[&site].clone();
    let others: Vec<_> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| *p != site)
        .collect();
    std::sync::Arc::make_mut(&mut game.blocked_city_sites).extend(others);
    std::sync::Arc::make_mut(&mut game.rules).enable_unknown_terrain();
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("unknown");
    tile.feature = None;
    tile.resource = None;
    tile.assumed_traversable = true;
    assert_eq!(ai.settler_site_gate_inputs(&game, 0, from).0[0].0, site);
    assert_eq!(ai.no_city_limit_free_seats(&game, 0, &[from], 0.0, 0).0, 1);

    ai.enable_settler_keeps_its_named_site();
    assert!(ai.settler_site_gate_inputs(&game, 0, from).0.is_empty());
    assert!(ai.holdable_land_seat(&game, 0, from, 0, &clear).is_err());
    assert!(ai
        .holdable_seats_worth(&game, 0, &[from], &[], 0.0)
        .is_empty());
    assert_eq!(
        ai.no_city_limit_free_seats(&game, 0, &[from], 0.0, 0),
        (0, None)
    );
    let mut plan = ai.assess(&game, 0);
    plan.desired_cities = game.player_city_ids(0).len() + 1;
    ai.claim_holdable_land_settler(&mut game, 0, &plan);
    assert!(settlers_queued(&game).is_empty());

    *game.map.tiles.get_mut(&site).unwrap() = known;
    assert_eq!(ai.settler_site_gate(&game, 0, from, 0).unwrap().0, site);
    assert_eq!(
        ai.holdable_land_seat(&game, 0, from, 0, &clear).unwrap().0,
        site
    );
    assert_eq!(
        ai.holdable_seats_worth(&game, 0, &[from], &[], 0.0)[0].0,
        site
    );
    assert_eq!(ai.no_city_limit_free_seats(&game, 0, &[from], 0.0, 0).0, 1);
    ai.claim_holdable_land_settler(&mut game, 0, &plan);
    assert_eq!(settlers_queued(&game).len(), 1);
}

#[test]
fn a_walker_exploring_an_unknown_tile_still_needs_a_site() {
    let (mut game, capital, _) = two_idle_cities();
    let from = game.cities[&capital].pos;
    let mut ai = armed();
    let site = ai.settler_site_gate(&game, 0, from, 0).unwrap().0;
    let uid = game.spawn_unit("settler", 0, from);
    ai.settler_targets.insert(uid, site);
    std::sync::Arc::make_mut(&mut game.rules).enable_unknown_terrain();
    let terrain = game.map.tiles[&site].terrain;
    game.map.tiles.get_mut(&site).unwrap().terrain = crate::name!("unknown");
    let mature = BasicAi::SETTLER_BACKLOG_V2_MIN_CITIES;
    let targets = |ai: &AdvancedAi, game: &Game, cities| {
        ai.settler_production_targets(game, 0, ai.settler_production_sites(game, 0, cities))
    };
    assert_eq!(targets(&ai, &game, mature), vec![site]);
    ai.enable_settler_keeps_its_named_site();
    assert_eq!(targets(&ai, &game, mature - 1), vec![site], "opening wave");
    assert!(targets(&ai, &game, mature).is_empty());
    assert_eq!(ai.settler_targets[&uid], site, "keep exploring");
    game.map.tiles.get_mut(&site).unwrap().terrain = terrain;
    assert_eq!(targets(&ai, &game, mature), vec![site]);
    game.remove_unit(uid);
    assert!(targets(&ai, &game, mature).is_empty());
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

/// The blocked case: past the opening floor, two idle cities short of the
/// plan's target queue exactly one Settler, and the claims' shared hold keeps
/// it; off, nothing moves.
#[test]
fn past_the_opening_a_short_empire_queues_one_holdable_settler() {
    let (game, _capital, _second) = two_idle_cities();
    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_holdable_land_settler(&mut off, 0, &plan);
    assert!(settlers_queued(&off).is_empty(), "off: no claim");

    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    assert!(
        ai.settlement_target(&plan) > 2,
        "fixture: the plan wants more cities than the two it holds"
    );
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    let queued = settlers_queued(&on);
    assert_eq!(queued.len(), 1, "one Settler at a time");
    assert!(
        ai.early_settler_floor_holds(&on, 0, queued[0], &plan),
        "the routine claims' hold keeps the floor's Settler"
    );
    assert!(
        !stock.early_settler_floor_holds(&on, 0, queued[0], &plan),
        "off, the hold reads exactly the opening floor"
    );
    ai.claim_holdable_land_settler(&mut on, 0, &plan);
    assert_eq!(
        settlers_queued(&on).len(),
        1,
        "no second Settler while one is in production"
    );
}

/// The bounds: the opening floor's window, the payback horizon, two walkers,
/// a city at population two, a threatened city, Recovery and a war with a
/// major each leave every queue alone.
#[test]
fn the_floor_waits_for_its_window_its_walkers_and_quiet() {
    let ai = armed();
    let (game, capital, second) = two_idle_cities();

    let mut early = game.clone();
    early.turn = 20;
    let plan = ai.assess(&early, 0);
    ai.claim_holdable_land_settler(&mut early, 0, &plan);
    assert!(
        settlers_queued(&early).is_empty(),
        "the opening floor's window"
    );

    let mut late = game.clone();
    late.turn = late.max_turns - late.standard_duration(HOLDABLE_LAND_PAYBACK_STANDARD_TURNS);
    let plan = ai.assess(&late, 0);
    ai.claim_holdable_land_settler(&mut late, 0, &plan);
    assert!(settlers_queued(&late).is_empty(), "too late to repay");

    let mut walking = game.clone();
    let home = walking.cities[&capital].pos;
    walking.spawn_unit("settler", 0, home);
    walking.spawn_unit("settler", 0, home);
    let plan = ai.assess(&walking, 0);
    ai.claim_holdable_land_settler(&mut walking, 0, &plan);
    assert!(
        settlers_queued(&walking).is_empty(),
        "two walkers already out"
    );

    let mut small = game.clone();
    for cid in [capital, second] {
        small.cities.get_mut(&cid).unwrap().pop = HOLDABLE_LAND_MIN_POP - 1;
    }
    let plan = ai.assess(&small, 0);
    ai.claim_holdable_land_settler(&mut small, 0, &plan);
    assert!(settlers_queued(&small).is_empty(), "cities too small");

    let mut threatened = game.clone();
    let mut plan = ai.assess(&threatened, 0);
    plan.threatened_city = Some(second);
    ai.claim_holdable_land_settler(&mut threatened, 0, &plan);
    assert!(
        settlers_queued(&threatened).is_empty(),
        "a threatened city answers first"
    );

    let mut recovering = game.clone();
    let mut plan = ai.assess(&recovering, 0);
    plan.strategy = GrandStrategy::Recovery;
    ai.claim_holdable_land_settler(&mut recovering, 0, &plan);
    assert!(
        settlers_queued(&recovering).is_empty(),
        "Recovery keeps its queues"
    );

    let mut attacked = game.clone();
    for cid in [capital, second] {
        attacked.cities.get_mut(&cid).unwrap().last_attacked = attacked.turn;
    }
    let plan = ai.assess(&attacked, 0);
    ai.claim_holdable_land_settler(&mut attacked, 0, &plan);
    assert!(
        settlers_queued(&attacked).is_empty(),
        "attacked cities keep their queues"
    );
}

/// A tile exactly `distance` from `from`, if the board has one.
fn tile_at(game: &Game, from: Pos, distance: i32) -> Pos {
    game.map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, from) == distance)
        .expect("a tile at that distance")
}

/// The holdability filters, each at its edge: a charted rival city inside
/// nine tiles, a stronger major's soldier within six, a raider within three.
#[test]
fn rival_cities_strong_soldiers_and_raiders_make_a_seat_unholdable() {
    let (game, capital, _second) = two_idle_cities();
    let site = game.cities[&capital].pos;
    let clear = HoldableLandThreats::default();
    assert_eq!(AdvancedAi::holdable_land_refusal(&game, &clear, site), None);

    let at = |d| vec![tile_at(&game, site, d)];
    let rival = |d| HoldableLandThreats {
        rival_cities: at(d),
        ..HoldableLandThreats::default()
    };
    assert!(
        AdvancedAi::holdable_land_refusal(&game, &rival(HOLDABLE_LAND_RIVAL_CITY_TILES - 1), site)
            .is_some(),
        "a rival city eight tiles out"
    );
    assert_eq!(
        AdvancedAi::holdable_land_refusal(&game, &rival(HOLDABLE_LAND_RIVAL_CITY_TILES), site),
        None,
        "a rival city nine tiles out"
    );

    let strong = |d| HoldableLandThreats {
        strong_soldiers: at(d),
        ..HoldableLandThreats::default()
    };
    assert!(AdvancedAi::holdable_land_refusal(
        &game,
        &strong(HOLDABLE_LAND_STRONG_SOLDIER_TILES),
        site
    )
    .is_some());
    assert_eq!(
        AdvancedAi::holdable_land_refusal(
            &game,
            &strong(HOLDABLE_LAND_STRONG_SOLDIER_TILES + 1),
            site
        ),
        None
    );

    let raider = |d| HoldableLandThreats {
        raiders: at(d),
        ..HoldableLandThreats::default()
    };
    assert!(
        AdvancedAi::holdable_land_refusal(&game, &raider(HOLDABLE_LAND_RAIDER_TILES), site)
            .is_some()
    );
    assert_eq!(
        AdvancedAi::holdable_land_refusal(&game, &raider(HOLDABLE_LAND_RAIDER_TILES + 1), site),
        None
    );
}

/// The seat search reads the filters: with every tile marked as a rival city
/// no seat is holdable; with none, the site gate's own seat comes back.
#[test]
fn the_seat_search_reads_the_holdability_filters() {
    let ai = armed();
    let (game, capital, _second) = two_idle_cities();
    let from = game.cities[&capital].pos;
    let clear = HoldableLandThreats::default();
    assert!(
        ai.holdable_land_seat(&game, 0, from, 0, &clear).is_ok(),
        "fixture: an acceptable seat in reach"
    );
    let everywhere = HoldableLandThreats {
        rival_cities: game.map.tiles.keys().copied().collect(),
        ..HoldableLandThreats::default()
    };
    assert!(ai
        .holdable_land_seat(&game, 0, from, 0, &everywhere)
        .is_err());
}

/// A district at most half built gives way to the floor's Settler, where the
/// early floor would keep it; one past half built keeps its queue; and the
/// empire's first Campus keeps its queue while no Campus stands.
#[test]
fn a_district_under_half_built_gives_way_and_one_past_half_keeps_its_queue() {
    let (mut game, capital, _second) = two_idle_cities();
    let home = game.cities[&capital].pos;
    let pos = tile_at(&game, home, 1);
    let hub = Item::District {
        district: crate::name!("commercial_hub"),
        pos,
    };
    let cost = game.item_cost_for_city(0, capital, &hub);
    assert!(cost > 0.0, "fixture: a priced district");
    {
        let city = game.cities.get_mut(&capital).unwrap();
        city.queue = vec![hub.clone()];
        city.production = 0.25 * cost;
    }
    assert!(
        AdvancedAi::holdable_land_may_displace(&game, 0, capital),
        "a quarter built gives way"
    );
    assert!(
        !AdvancedAi::early_settler_may_displace(&game, 0, capital),
        "the early floor keeps any invested district"
    );
    game.cities.get_mut(&capital).unwrap().production = 0.75 * cost;
    assert!(
        !AdvancedAi::holdable_land_may_displace(&game, 0, capital),
        "three quarters built keeps its queue"
    );

    let campus = Item::District {
        district: crate::name!("campus"),
        pos,
    };
    let campus_cost = game.item_cost_for_city(0, capital, &campus);
    {
        let city = game.cities.get_mut(&capital).unwrap();
        city.queue = vec![campus];
        city.production = 0.25 * campus_cost;
    }
    assert!(
        !AdvancedAi::holdable_land_may_displace(&game, 0, capital),
        "the empire's first Campus keeps its queue"
    );
}
