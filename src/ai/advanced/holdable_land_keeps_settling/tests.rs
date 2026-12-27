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
fn holdable_land_routes_to_magnus_provision_hub_and_settles_through_distant_war() {
    let (mut game, capital, second) = two_idle_cities();
    // Give `capital` higher raw production so stock holdable-land picks it,
    // while `second` holds established Magnus with Provision (0 pop cost).
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 14.0,
            ..Default::default()
        },
    );
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        second,
        crate::rules::Yields {
            production: 12.0,
            ..Default::default()
        },
    );
    game.players[0].governor_roster.insert(
        "magnus".to_string(),
        crate::game::GovernorState {
            city: Some(second),
            assigned_turn: 0,
            promotions: std::collections::BTreeSet::from(["provision".to_string()]),
            disabled_until: 0,
        },
    );
    game.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };

    let mut off_g = game.clone();
    armed().claim_holdable_land_settler(&mut off_g, 0, &plan);
    assert_eq!(
        settlers_queued(&off_g),
        vec![capital],
        "gene off ignores Magnus Provision and picks the raw-fastest capital"
    );

    let mut on = AdvancedAi::new();
    on.enable_holdable_land_routes_to_settler_hub();
    let mut on_g = game.clone();
    on.claim_holdable_land_settler(&mut on_g, 0, &plan);
    assert_eq!(
        settlers_queued(&on_g),
        vec![second],
        "gene on routes the holdable-land Settler to the Magnus Provision hub"
    );

    // Add a distant at-war rival major with no soldiers within 10 tiles.
    let mut war_g = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    for uid in war_g.units.keys().copied().collect::<Vec<_>>() {
        war_g.remove_unit(uid);
    }
    for tile in war_g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = true;
        tile.resource = None;
        tile.river_edges = [false; 6];
    }
    let mut positions: Vec<Pos> = war_g.map.tiles.keys().copied().collect();
    positions.sort_unstable();
    let p0 = positions[0];
    let p1 = positions
        .iter()
        .copied()
        .find(|p| war_g.wdist(*p, p0) == 4)
        .expect("second city tile");
    let p_rival = positions
        .iter()
        .copied()
        .max_by_key(|p| war_g.wdist(*p, p0))
        .expect("distant rival tile");
    let c0 = war_g.found_city_for(0, p0, None);
    let c1 = war_g.found_city_for(0, p1, None);
    war_g.found_city_for(1, p_rival, None);
    for cid in [c0, c1] {
        war_g.cities.get_mut(&cid).unwrap().pop = 4;
        war_g.cities.get_mut(&cid).unwrap().queue.clear();
    }
    war_g.turn = war_g.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN);
    war_g.record_contact(0, 1);
    war_g.at_war.insert((0, 1));
    war_g.board_written();
    let war_plan = StrategicPlan {
        assessed_turn: war_g.turn,
        ..plan
    };

    let mut off_war = war_g.clone();
    armed().claim_holdable_land_settler(&mut off_war, 0, &war_plan);
    assert!(
        settlers_queued(&off_war).is_empty(),
        "gene off stops all midgame settling during a distant major war"
    );

    let mut on_war = war_g;
    on.claim_holdable_land_settler(&mut on_war, 0, &war_plan);
    assert_eq!(
        settlers_queued(&on_war).len(),
        1,
        "gene on keeps settling holdable home land when the war has no visible enemy within 10 tiles"
    );
}
