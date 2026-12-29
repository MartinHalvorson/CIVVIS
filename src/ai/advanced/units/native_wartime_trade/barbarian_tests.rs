//! Trader departures when visible barbarian troops can take the first step.

use super::*;
use std::sync::Arc;

const HOME: Pos = (12, 10);
const EXIT: Pos = (13, 10);
const OTHER_EXIT: Pos = (12, 11);

fn departure() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(1, 42, 26, 115433, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let origin = g.found_city_for(0, HOME, None);
    let front = g.found_city_for(0, (15, 11), None);
    let rear = g.found_city_for(0, (8, 10), None);
    g.current = 0;
    g.turn = 21;
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.host_observed = Arc::new(g.wdisk(HOME, 6).into_iter().collect());
    let rich = Yields {
        production: 4.0,
        ..Default::default()
    };
    let safe = Yields {
        production: 1.0,
        ..Default::default()
    };
    Arc::make_mut(&mut g.observed_route_options)
        .extend([((origin, front), rich), ((origin, rear), safe)]);
    let mut ai = AdvancedAi::new();
    ai.enable_trader_fills_the_idle_route();
    (g, ai, origin, front, rear)
}

#[cfg(any())]
fn an_occupied_exit_and_a_reachable_second_exit_wait_for_the_raider_to_clear() {
    let (mut g, ai, origin, front, rear) = departure();
    Arc::make_mut(&mut g.observed_route_options).remove(&(origin, rear));
    let raider = g.spawn_test_unit("warrior", g.barb_pid.unwrap(), EXIT);
    assert!(g.threat_reach(raider).contains(&OTHER_EXIT));
    let trader = g.spawn_test_unit("trader", 0, HOME);
    Arc::make_mut(&mut g.host_unit_facts).insert(
        trader,
        crate::game::HostUnitFacts {
            civ6_id: Some(65536),
            ..Default::default()
        },
    );
    assert!(!ai.advanced_trader_step(&mut g, 0, trader, GrandStrategy::Expansion));
    // The bridge revisits idle Traders without movement after the normal
    // unit loop. That second chance must respect the same hold.
    g.units.get_mut(&trader).unwrap().moves_left = 0.0;
    assert!(!ai.start_zero_movement_trader_route(&mut g, 0, trader, GrandStrategy::Expansion));
    assert!(g.routes.is_empty());
    assert_eq!(g.units[&trader].pos, HOME);
    g.remove_unit(raider);
    assert!(ai.start_zero_movement_trader_route(&mut g, 0, trader, GrandStrategy::Expansion));
    assert_eq!(g.routes[0].dest, front);
}

#[cfg(any())]
fn a_quoted_open_departure_beats_a_richer_intercepted_route() {
    let (mut g, ai, origin, front, rear) = departure();
    let raider = g.spawn_test_unit("warrior", g.barb_pid.unwrap(), (13, 11));
    let reach = g.threat_reach(raider);
    assert!(reach.contains(&EXIT) && reach.contains(&OTHER_EXIT));
    assert_eq!(
        ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
        TraderDeparture::To(rear)
    );
    // With no open quote and no actual obstruction a possible interception
    // alone must not idle the Trader.
    let blocked = (HOME, g.cities[&rear].pos);
    Arc::make_mut(&mut g.blocked_trade_routes).insert(blocked);
    assert_eq!(
        ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
        TraderDeparture::To(front)
    );
}

#[cfg(any())]
fn unseen_raiders_unobserved_departures_and_an_unarmed_rule_leave_the_route_alone() {
    for case in 0..4 {
        let (mut g, mut ai, origin, front, _) = departure();
        let raider = g.spawn_test_unit("warrior", g.barb_pid.unwrap(), EXIT);
        match case {
            0 => {
                Arc::make_mut(&mut g.host_observed).remove(&EXIT);
            }
            1 => {
                Arc::make_mut(&mut g.host_observed).remove(&OTHER_EXIT);
            }
            2 => ai.disable_trader_fills_the_idle_route(),
            3 => g.units.get_mut(&raider).unwrap().kind = crate::name!("scout"),
            _ => unreachable!(),
        };
        assert_eq!(
            ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
            TraderDeparture::To(front),
            "case {case}"
        );
    }
}

#[cfg(any())]
fn a_visible_raider_near_the_endpoint_prefers_an_equal_quote_without_idling() {
    let (mut g, mut ai, origin, front, rear) = departure();
    let barbarian = g.barb_pid.unwrap();
    g.spawn_test_unit("musketman", barbarian, (16, 11));
    let choose = |ai: &AdvancedAi, g: &Game| {
        ai.equal_rear_native_route(g, 0, origin, front, GrandStrategy::Expansion)
    };
    // No production sacrifice for danger at a distant endpoint.
    assert_eq!(choose(&ai, &g), None);
    let offer = g.observed_route_options[&(origin, front)];
    Arc::make_mut(&mut g.observed_route_options).insert((origin, rear), offer);
    assert_eq!(choose(&ai, &g), Some(rear));
    ai.disable_trader_fills_the_idle_route();
    assert_eq!(choose(&ai, &g), None);
    ai.enable_trader_fills_the_idle_route();
    g.spawn_test_unit("warrior", barbarian, (7, 10));
    assert_eq!(choose(&ai, &g), None);
    assert!(matches!(
        ai.trader_departure_destination(&g, 0, origin, GrandStrategy::Expansion),
        TraderDeparture::To(_)
    ));
}
