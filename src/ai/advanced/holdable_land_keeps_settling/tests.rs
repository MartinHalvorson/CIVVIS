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

#[test]
fn a_walking_settler_lets_the_first_trader_finish_as_another_city_expands() {
    use crate::game::HostMenuEntry;
    use std::sync::Arc;

    let (mut game, capital, second) = two_idle_cities();
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    let walker = game.spawn_unit("settler", 0, game.cities[&second].pos);
    let trader = Item::Unit {
        unit: crate::name!("trader"),
    };
    let settler = AdvancedAi::early_settler_item();
    let city = game.cities.get_mut(&capital).unwrap();
    city.queue = vec![trader.clone()];
    city.production = 14.0;
    // Canberra, T35. Two more turns finish the Trader. The capital
    // would otherwise be the fastest city for a fresh Settler.
    for (cid, item, cost, turns) in [
        (capital, &trader, 25.0, 2.0),
        (capital, &settler, 70.0, 7.0),
        (second, &settler, 70.0, 8.0),
    ] {
        Arc::make_mut(&mut game.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(item),
                HostMenuEntry {
                    cost: Some(cost),
                    turns: Some(turns),
                },
            );
    }
    let mut ai = armed();
    let mut plan = ai.assess(&game, 0);
    plan.desired_cities = 6;
    let mut off = game.clone();
    ai.claim_holdable_land_settler(&mut off, 0, &plan);
    assert_eq!(settlers_queued(&off), [capital]);

    ai.enable_trader_fills_the_idle_route();
    let mut alone = game.clone();
    alone.remove_unit(walker);
    ai.claim_holdable_land_settler(&mut alone, 0, &plan);
    assert_eq!(settlers_queued(&alone), [capital]);
    ai.claim_holdable_land_settler(&mut game, 0, &plan);
    assert_eq!(settlers_queued(&game), [second]);
    assert_eq!(game.cities[&capital].queue.first(), Some(&trader));
    assert_eq!(game.item_invested_production(capital, &trader), 14.0);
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
        !AdvancedAi::queue_head_may_give_way(&game, 0, capital),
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

#[test]
fn large_no_barbarians_midgame_queues_two_settlers_and_allows_distant_war_interior() {
    let mut g = Game::new_full(4, 64, 40, 936_233, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let c1 = g.found_city_for(0, (8, 8), None);
    let c2 = g.found_city_for(0, (14, 8), None);
    let c3 = g.found_city_for(0, (20, 8), None);
    let c4 = g.found_city_for(0, (26, 8), None);
    let _far_rival = g.found_city_for(1, (40, 32), None);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    for cid in [c1, c2, c3, c4] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
        let base = g.city_yields(cid).production;
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 15.0 - base,
                ..Default::default()
            },
        );
    }
    g.turn = g.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN);
    g.board_written();

    let ai = armed();
    let mut plan = ai.assess(&g, 0);
    plan.desired_cities = 10;
    plan.threatened_city = None;

    let mut peaceful = g.clone();
    for cid in [c1, c2, c3, c4] {
        peaceful.spawn_test_unit("knight", 0, peaceful.cities[&cid].pos);
    }
    ai.claim_holdable_land_settler(&mut peaceful, 0, &plan);
    assert_eq!(
        settlers_queued(&peaceful).len(),
        2,
        "defended peaceful 4-city Large No-Barbarians empire starts 2 mid-game Settlers in parallel"
    );

    // Recovery stops settling on Large No-Barbarians maps so defense is never starved.
    let mut recovery_war = peaceful.clone();
    recovery_war.at_war.insert((0, 1));
    recovery_war.at_war.insert((1, 0));
    let mut recovery_plan = plan.clone();
    recovery_plan.strategy = GrandStrategy::Recovery;
    ai.claim_holdable_land_settler(&mut recovery_war, 0, &recovery_plan);
    assert_eq!(
        settlers_queued(&recovery_war).len(),
        2,
        "fixture already queued 2 before recovery"
    );
    for cid in [c1, c2, c3, c4] {
        recovery_war.cities.get_mut(&cid).unwrap().queue.clear();
    }
    ai.claim_holdable_land_settler(&mut recovery_war, 0, &recovery_plan);
    assert!(
        settlers_queued(&recovery_war).is_empty(),
        "Recovery holds mid-game Settlers even with a defended empire"
    );

    // Non-Recovery distant war with >= 0.75x enemy power and >= 1 soldier/city
    // still keeps 1 safe interior Settler flowing.
    let mut distant_war = g.clone();
    distant_war.at_war.insert((0, 1));
    distant_war.at_war.insert((1, 0));
    for cid in [c1, c2, c3, c4] {
        distant_war.spawn_test_unit("knight", 0, distant_war.cities[&cid].pos);
    }
    let mut war_plan = plan.clone();
    war_plan.strategy = GrandStrategy::Science;
    ai.claim_holdable_land_settler(&mut distant_war, 0, &war_plan);
    assert_eq!(
        settlers_queued(&distant_war).len(),
        1,
        "non-Recovery distant war with a strong defended empire keeps 1 interior Settler flowing"
    );
}

#[test]
fn large_nobarb_crowded_midline_accepts_loyal_six_tile_seat_and_preserves_frozen_parity() {
    let mut g = Game::new_full(6, 74, 46, 904_211, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 65;
    g.players[0].civ = "Rome".into();
    g.players[1].civ = "Greece".into();
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
        g.players[0].explored.insert(pos);
    }
    let our_pos = (16, 16);
    let rival_pos = (29, 16);
    let loyal_midline = (22, 16); // 6 from us, 7 from rival (within <9, >=6)
    let too_close_rival = (24, 16); // 8 from us, 5 from rival (<6 and deep_inside)
    let our_cid = g.found_city_for(0, our_pos, None);
    let rival_cid = g.found_city_for(1, rival_pos, None);
    g.cities.get_mut(&our_cid).unwrap().pop = 10;
    g.cities.get_mut(&rival_cid).unwrap().pop = 4;

    let mut planning = AdvancedAi::new();
    planning.enable_holdable_land_keeps_settling();
    let mut frozen = AdvancedAi::legacy();
    frozen.enable_holdable_land_keeps_settling();

    let threats = HoldableLandThreats {
        rival_cities: vec![rival_pos],
        strong_soldiers: Vec::new(),
        raiders: Vec::new(),
    };

    assert_eq!(
        planning.holdable_land_rival_city_tiles(&g),
        HOLDABLE_LAND_CROWDED_RIVAL_CITY_TILES
    );
    assert_eq!(
        frozen.holdable_land_rival_city_tiles(&g),
        HOLDABLE_LAND_RIVAL_CITY_TILES
    );
    assert_eq!(
        planning.holdable_land_refusal_for(&g, 0, &threats, loyal_midline),
        None,
        "loyal 7-tile midline site should be holdable on crowded large No-Barbarians boards"
    );
    assert!(
        frozen
            .holdable_land_refusal_for(&g, 0, &threats, loyal_midline)
            .is_some(),
        "frozen rival keeps legacy 9-tile rival spacing"
    );
    assert!(
        planning
            .holdable_land_refusal_for(&g, 0, &threats, too_close_rival)
            .is_some(),
        "sites within 5 tiles of a rival city stay refused even on crowded boards"
    );

    // Putting our empire in a Dark Age beside two large Golden-Age rival cities
    // at 6-7 tiles flips the midline site disloyal -> strict midline loyalty
    // check refuses it even while distance >= 6.
    g.cities.get_mut(&our_cid).unwrap().pop = 1;
    g.cities.get_mut(&rival_cid).unwrap().pop = 25;
    let rival2_pos = (28, 14); // axial wdist from (22, 16) = max(6, 2, 4) = 6
    let rival2 = g.found_city_for(1, rival2_pos, None);
    g.cities.get_mut(&rival2).unwrap().pop = 25;
    g.players[0].age = "dark".into();
    g.players[1].age = "golden".into();
    let threats_heavy = HoldableLandThreats {
        rival_cities: vec![rival_pos, rival2_pos],
        strong_soldiers: Vec::new(),
        raiders: Vec::new(),
    };
    assert!(
        planning
            .holdable_land_refusal_for(&g, 0, &threats_heavy, loyal_midline)
            .is_some(),
        "disloyal midline site must still be refused by the strict Loyalty forecast"
    );

    // With Barbarians active (e.g. 6p Deity Stock GS), spacing stays at 9.
    let g_barb = Game::new(6, 74, 46, 904_211, 250, 0);
    assert_eq!(
        planning.holdable_land_rival_city_tiles(&g_barb),
        HOLDABLE_LAND_RIVAL_CITY_TILES
    );
}
