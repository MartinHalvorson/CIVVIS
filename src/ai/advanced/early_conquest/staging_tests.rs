use super::super::GrandStrategy;
use super::*;
use crate::name;

fn fixture() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(3, 40, 24, 91919, 1000, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = g.found_city_for(0, (6, 12), None);
    let target = g.found_city_for(1, (18, 12), None);
    let wrong = g.found_city_for(2, (6, 18), None);
    g.players[0].met.extend([1, 2]);
    g.players[1].met.insert(0);
    g.players[2].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.at_war.clear();
    g.turn = 20;
    g.current = 0;
    let uid = g.spawn_test_unit("warrior", 0, (10, 12));
    let mut ai = AdvancedAi::new();
    ai.conquest_opening = Some(ConquestOpening {
        target: 1,
        city: target,
        opened: 19,
        preparing_since: Some(19),
        grace_until: None,
        rally: (15, 12),
        force: [uid].into_iter().collect(),
        assembled: None,
        declared: None,
        kills_at_war: 0,
        losses: 0,
        taken: 0,
    });
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: Some(2),
        target_city: Some(wrong),
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 20,
        rush: false,
    };
    assert_ne!(home, target);
    (g, ai, plan, uid)
}

#[test]
fn an_opening_unit_on_its_legal_rally_ring_holds_position() {
    let (mut g, mut ai, plan, uid) = fixture();
    g.units.get_mut(&uid).unwrap().pos = (14, 12);
    assert_eq!(ai.campaign_staging_step(&mut g, 0, uid, &plan), Some(false));
    assert_eq!(g.units[&uid].pos, (14, 12));
    assert!(g.units[&uid].fortified);
    assert!(!g.is_at_war(0, 1));
}
