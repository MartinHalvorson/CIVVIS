use super::*;
use crate::ai::Controller;

fn setup_modern_spaceport_game() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_with_seed(910_101, 2, 24, 16);
    g.world_era = 6;
    g.players[0].techs.insert(crate::name!("guidance_systems"));
    g.players[0].techs.insert(crate::name!("rocketry"));
    let cid = g.player_city_ids(0)[0];
    let pad_pos = g
        .nbrs(g.cities[&cid].pos)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !t.is_water() && !t.mountain))
        .unwrap();
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad_pos);
    g.cities.get_mut(&cid).unwrap().pop = 12;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cid, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, cid, plan) = setup_modern_spaceport_game();
    let off = AdvancedAi::new();
    off.claim_hub_anti_air(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());

    let mut frozen = AdvancedAi::legacy();
    frozen.enable_anti_air_shields_spaceports_and_hubs();
    frozen.claim_hub_anti_air(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());
}

#[test]
fn claims_mobile_sam_for_uncovered_spaceport_and_spares_launch() {
    let (mut g, cid, plan) = setup_modern_spaceport_game();
    let mut ai = AdvancedAi::new();
    ai.enable_anti_air_shields_spaceports_and_hubs();
    ai.claim_hub_anti_air(&mut g, 0, &plan);
    assert!(
        matches!(
            g.cities[&cid].queue.first(),
            Some(Item::Unit { unit }) if unit == "mobile_sam" || unit == "anti_air_gun"
        ),
        "expected ground AA claim, got {:?}",
        g.cities[&cid].queue.first()
    );
    let head = g.cities[&cid].queue.first().unwrap().clone();
    assert!(ai.hub_anti_air_holds(&g, 0, cid, &head));

    // Must never displace an active Space Race launch project.
    let (mut g2, cid2, plan2) = setup_modern_spaceport_game();
    g2.cities.get_mut(&cid2).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    ai.claim_hub_anti_air(&mut g2, 0, &plan2);
    assert_eq!(
        g2.cities[&cid2].queue.first(),
        Some(&Item::Project {
            project: crate::name!("launch_earth_satellite"),
        })
    );
}
