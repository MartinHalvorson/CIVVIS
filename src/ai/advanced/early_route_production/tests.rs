use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::GrandStrategy;

/// Two majors at peace: our capital, a second city of ours, and a rival
/// city, with the host quoting a 5-Gold foreign route and a 1-Food,
/// 3-Production domestic one (Surplus Logistics at the destination).
fn routes() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 936_511, 650, 0, false);
    let origin = g.found_city_for(0, (10, 12), None);
    let home = g.found_city_for(0, (16, 12), None);
    let foreign = g.found_city_for(1, (30, 12), None);
    g.record_contact(0, 1);
    g.current = 0;
    g.turn = 30;
    let options = std::sync::Arc::make_mut(&mut g.observed_route_options);
    options.insert(
        (origin, foreign),
        Yields {
            gold: 5.0,
            ..Default::default()
        },
    );
    options.insert(
        (origin, home),
        Yields {
            food: 1.0,
            production: 3.0,
            ..Default::default()
        },
    );
    let mut ai = AdvancedAi::new();
    ai.enable_commercial_hub_and_traders();
    (g, ai, origin, home, foreign)
}

fn value(ai: &AdvancedAi, g: &Game, origin: u32, city: u32) -> f64 {
    ai.trade_route_destination_value_from(
        g,
        0,
        Some(origin),
        &g.cities[&city],
        GrandStrategy::Expansion,
    )
}

#[test]
fn early_route_feeds_production_is_opt_in() {
    opt_in_off_in_both_controllers("early-route-feeds-production", |ai| {
        ai.early_route_feeds_production
    });
}

/// Off, the foreign Gold route outbids the domestic Production one; under
/// the gene, inside the window, the domestic route wins; past it, the
/// pricing is as before.
#[test]
fn the_first_route_goes_home_for_production() {
    let (mut g, mut ai, origin, home, foreign) = routes();
    assert!(
        value(&ai, &g, origin, foreign) > value(&ai, &g, origin, home),
        "off: Gold wins"
    );
    ai.enable_early_route_feeds_production();
    assert!(
        value(&ai, &g, origin, home) > value(&ai, &g, origin, foreign),
        "on: the domestic route's Production wins"
    );
    g.turn = g.standard_duration(EARLY_ROUTE_STANDARD_TURNS) + 1;
    let mut off = ai.clone();
    off.disable_early_route_feeds_production();
    assert_eq!(
        value(&ai, &g, origin, foreign),
        value(&off, &g, origin, foreign),
        "past the window: priced as before"
    );
}

#[test]
fn forge_routes_feed_production_is_opt_in_and_prioritizes_forge_and_frontier_origins() {
    opt_in_off_in_both_controllers("forge-routes-feed-production", |ai| {
        ai.forge_routes_feed_production
    });

    let (mut g, mut ai, origin, home, foreign) = routes();
    // Move past the opening window so `early-route-feeds-production` is inactive.
    g.turn = g.standard_duration(EARLY_ROUTE_STANDARD_TURNS) + 10;
    // Work productive hills so the origin is above the frontier threshold
    // without relying on buildings whose district or power may be missing.
    g.cities.get_mut(&origin).unwrap().pop = 8;
    for pos in &g.cities[&origin].owned_tiles {
        if *pos == g.cities[&origin].pos {
            continue;
        }
        let plot = g.map.tiles.get_mut(pos).unwrap();
        plot.terrain = crate::name!("plains");
        plot.hills = true;
        plot.feature = None;
        plot.resource = None;
        plot.improvement = Some(crate::name!("mine"));
    }
    g.board_written();
    assert!(
        g.city_yields(origin).production >= FORGE_ROUTE_LOW_PRODUCTION,
        "mature origin exceeds the low-production frontier floor"
    );

    ai.enable_early_route_feeds_production();
    let mut on = ai.clone();
    on.enable_forge_routes_feed_production();

    // Idle mature city: ON matches OFF and takes the foreign Gold route.
    assert_eq!(
        value(&on, &g, origin, home),
        value(&ai, &g, origin, home),
        "idle mature origin is unchanged past the early window"
    );
    assert!(value(&on, &g, origin, foreign) > value(&on, &g, origin, home));

    // Building a Factory or Wonder: ON shifts the route home for Production.
    g.cities.get_mut(&origin).unwrap().queue = vec![Item::Building {
        building: crate::name!("coal_power_plant"),
    }];
    assert!(
        value(&ai, &g, origin, foreign) > value(&ai, &g, origin, home),
        "off: foreign Gold still wins past the opening"
    );
    assert!(
        value(&on, &g, origin, home) > value(&on, &g, origin, foreign),
        "on: domestic Production wins for a Power Plant build"
    );

    g.cities.get_mut(&origin).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    assert!(
        value(&on, &g, origin, home) > value(&on, &g, origin, foreign),
        "on: domestic Production wins for a Space Race launch project"
    );

    // Young frontier city (pop 2, idle queue): ON feeds it home Production too.
    g.cities.get_mut(&origin).unwrap().queue.clear();
    g.cities.get_mut(&origin).unwrap().pop = 2;
    assert!(
        value(&on, &g, origin, home) > value(&on, &g, origin, foreign),
        "on: young frontier city keeps domestic Production priority"
    );

    assert!(!on.early_route_window_for(&g, 0, None));
    assert!(!on.early_route_window_for(&g, 0, Some(foreign)));
    on.rival_rules_frozen = true;
    assert!(!on.early_route_window_for(&g, 0, Some(origin)));
}
