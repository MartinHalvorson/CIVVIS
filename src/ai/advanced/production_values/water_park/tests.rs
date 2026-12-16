use super::*;
use crate::game::{install_test_district, HostMenuEntry};
use std::sync::Arc;

fn fixture() -> (Game, AdvancedAi, StrategicPlan, [u32; 4], Item) {
    let mut g = Game::new_full(2, 40, 24, 483_196, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    let ids = [(8, 12), (12, 12), (8, 16), (20, 12)].map(|pos| g.found_city_for(0, pos, None));
    g.current = 0;
    g.turn = 143;
    g.players[0].civics.insert(crate::name!("natural_history"));
    let [host, ..] = ids;
    g.cities.get_mut(&host).unwrap().pop = 10;
    install_test_district(&mut g, host, "campus");
    let pos = *g.cities[&host]
        .owned_tiles
        .iter()
        .find(|&&pos| pos != g.cities[&host].pos && g.map.tiles[&pos].district.is_none())
        .unwrap();
    let water = g.map.tiles.get_mut(&pos).unwrap();
    water.terrain = crate::name!("coast");
    water.feature = None;
    water.improvement = None;
    water.wonder = None;
    water.resource = None;
    let district = crate::name!("water_park");
    let park = Item::District { district, pos };
    Arc::make_mut(&mut g.host_district_sites)
        .entry(host)
        .or_default()
        .insert(district, [pos].into());
    for cid in ids {
        Arc::make_mut(&mut g.host_buildable).insert(cid, Default::default());
        let supply = g.city_amenity_surplus(&g.cities[&cid]);
        Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, -1 - supply);
    }
    offer(&mut g, host, &park, Some(4.0));
    Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .entry(host)
        .or_default()
        .production = 30.0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: g.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    ai.enable_amenity_project_preemption();
    ai.enable_amenity_district_path();
    assert!(g.can_produce(0, host, &park));
    (g, ai, plan, ids, park)
}

fn offer(g: &mut Game, id: u32, item: &Item, turns: Option<f64>) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(id)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry { turns, cost: None },
        );
}

#[test]
fn the_coastal_fallback_takes_only_the_offered_site() {
    let (mut g, mut ai, plan, [id, ..], park) = fixture();
    ai.disable_amenity_district_path();
    ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut g, 0, &plan);
    assert!(g.cities[&id].queue.is_empty());
    ai.enable_amenity_district_path();
    ai.reserve_idle_entertainment_path_for_widespread_crisis(&mut g, 0, &plan);
    assert_eq!(g.cities[&id].queue.first(), Some(&park));
}

#[test]
fn a_coastal_chain_needs_time_reach_and_a_free_city() {
    let (g, ai, plan, ids, park) = fixture();
    let [id, near, _, far] = ids;
    let needs = ids.map(|cid| (cid, 1));
    let choice = |game: &Game| ai.coastal_amenity_stage(game, 0, &plan, &needs);
    assert_eq!(choice(&g), Some((id, park.clone())));
    assert_eq!(
        ai.coastal_amenity_stage(&g, 0, &plan, &[(id, 1), (near, 1), (far, 1)]),
        None
    );
    for turns in [None, Some(0.0), Some(9.0)] {
        let mut slow = g.clone();
        offer(&mut slow, id, &park, turns);
        assert_eq!(choice(&slow), None);
    }
    let mut late = g.clone();
    late.max_turns = g.turn + 30;
    assert_eq!(choice(&late), None);
    let mut busy = g.clone();
    busy.cities.get_mut(&id).unwrap().queue.push(Item::Unit {
        unit: crate::name!("builder"),
    });
    assert_eq!(choice(&busy), None);
    let mut pad = g.clone();
    install_test_district(&mut pad, id, "spaceport");
    assert_eq!(choice(&pad), None);
    let mut attack = plan.clone();
    attack.threatened_city = Some(id);
    assert_eq!(ai.coastal_amenity_stage(&g, 0, &attack, &needs), None);
}

#[test]
fn the_first_park_can_finish_its_aquarium_for_other_cities() {
    let (mut g, ai, plan, ids, park) = fixture();
    let [id, ..] = ids;
    let Item::District { district, pos } = park else {
        unreachable!()
    };
    g.cities
        .get_mut(&id)
        .unwrap()
        .districts
        .insert(district, pos);
    g.map.tiles.get_mut(&pos).unwrap().district = Some(district);
    let mut needs = ids.map(|cid| (cid, 2));
    needs[0].1 = 0;
    for building in [crate::name!("ferris_wheel"), crate::name!("aquarium")] {
        let item = Item::Building { building };
        // Each completed stage arrives on a new host board. Direct fixture
        // edits bypass the normal action that clears the cached build menu.
        g = g.clone();
        Arc::make_mut(&mut g.host_buildable).insert(id, Default::default());
        offer(&mut g, id, &item, Some(5.0));
        assert_eq!(
            ai.coastal_amenity_stage(&g, 0, &plan, &needs),
            Some((id, item))
        );
        g.cities.get_mut(&id).unwrap().buildings.push(building);
    }
    assert_eq!(ai.coastal_amenity_stage(&g, 0, &plan, &needs), None);
}
