use super::*;
use crate::game::{install_test_district, HostMenuEntry, TradeRoute};
use std::sync::Arc;

const PID: usize = crate::game::MIRRORED_SEAT;

fn market() -> Item {
    Item::Building {
        building: crate::name!("market"),
    }
}

fn theater(pos: Pos) -> Item {
    Item::District {
        district: crate::name!("theater_square"),
        pos,
    }
}

fn quote(g: &mut Game, cid: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(60.0),
                turns: Some(turns),
            },
        );
}

fn fixture() -> (Game, AdvancedAi, [(u32, Pos); 2]) {
    assert_eq!(PID, 0);
    let mut g = Game::new_full(2, 44, 24, 96_301, 250, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let cities =
        [(5, 5), (10, 5), (15, 5), (20, 5), (25, 5)].map(|pos| g.found_city_for(PID, pos, None));
    g.found_city_for(1, (31, 12), None);
    g.record_contact(PID, 1);
    g.at_war.insert((PID, 1));
    g.current = PID;
    g.turn = 103;
    g.players[PID].techs.insert(crate::name!("currency"));
    Arc::make_mut(&mut g.observed_trade_capacity).insert(PID, 1);
    g.routes.push(TradeRoute {
        origin: cities[0],
        dest: cities[1],
        owner: PID,
        ends: 110,
    });
    let proposals = [cities[0], cities[1]].map(|cid| {
        install_test_district(&mut g, cid, "commercial_hub");
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 5;
        city.buildings.push(crate::name!("granary"));
        let pos = city.pos;
        quote(&mut g, cid, &market(), 2.0);
        quote(&mut g, cid, &theater(pos), 3.0);
        (cid, pos)
    });
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_trade_district_follows_the_campus();
    ai.enable_rear_cities_grow_through_the_war_hold();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 103,
        rush: false,
    });
    (g, ai, proposals)
}

fn pick(g: &Game, ai: &AdvancedAi, proposals: [(u32, Pos); 2]) -> Option<u32> {
    ai.native_wartime_second_trade_slot(g, PID, false, proposals)
        .map(|(cid, _)| cid)
}

#[cfg(any())]
fn one_screened_city_opens_the_second_wartime_slot_at_the_best_host_quote() {
    let (mut g, ai, [(first, a), (second, b)]) = fixture();
    assert_eq!(pick(&g, &ai, [(second, b), (first, a)]), Some(first));
    quote(&mut g, second, &market(), 1.0);
    assert_eq!(pick(&g, &ai, [(first, a), (second, b)]), Some(second));
    g.routes.clear();
    assert_eq!(pick(&g, &ai, [(first, a), (second, b)]), None);
    assert_eq!(
        ai.native_wartime_second_trade_slot(&g, PID, true, [(second, b)]),
        Some((second, crate::name!("market")))
    );
}

#[cfg(any())]
fn the_front_paid_work_and_a_trade_building_in_flight_keep_their_queues() {
    let (mut g, mut ai, [(first, a), (second, b)]) = fixture();
    ai.plan.as_mut().unwrap().threatened_city = Some(first);
    assert_eq!(pick(&g, &ai, [(first, a), (second, b)]), Some(second));
    g.cities
        .get_mut(&second)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&theater(b)), 20.0);
    assert_eq!(pick(&g, &ai, [(first, a), (second, b)]), None);
    ai.plan.as_mut().unwrap().threatened_city = None;
    g.cities.get_mut(&second).unwrap().queue.push(market());
    assert_eq!(pick(&g, &ai, [(first, a), (second, b)]), None);
}

#[cfg(any())]
fn no_extra_claim_without_the_war_capacity_and_an_observed_short_build() {
    let (mut g, ai, proposals) = fixture();
    let [(first, a), (second, b)] = proposals;
    quote(&mut g, first, &market(), 4.0);
    quote(&mut g, second, &theater(b), 1.0);
    assert_eq!(pick(&g, &ai, proposals), None);
    quote(&mut g, first, &theater(a), 2.0);
    quote(&mut g, first, &market(), 2.0);
    assert_eq!(pick(&g, &ai, proposals), Some(first));
    Arc::make_mut(&mut g.observed_trade_capacity).insert(PID, 2);
    assert_eq!(pick(&g, &ai, proposals), None);
    Arc::make_mut(&mut g.observed_trade_capacity).insert(PID, 1);
    g.at_war.clear();
    assert_eq!(pick(&g, &ai, proposals), None);
}
