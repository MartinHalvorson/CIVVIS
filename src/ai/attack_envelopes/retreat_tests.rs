use super::*;
use crate::hex::offset_to_axial;

fn tile(x: i32) -> Pos {
    offset_to_axial(x, 10)
}

fn board() -> Game {
    let mut g = Game::new_full(2, 44, 22, 731_401, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.cities.clear();
    for t in g.map.tiles.values_mut() {
        t.terrain = crate::name!("grassland");
        t.feature = None;
        t.hills = false;
        t.road = 0;
        t.owner_city = None;
    }
    g.at_war.extend([(0, 1), (1, 0)]);
    g
}

#[test]
fn a_quiet_tile_never_publishes_a_partial_table() {
    let mut g = board();
    g.spawn_test_unit("warrior", 0, tile(4));
    let distant = g.spawn_test_unit("warrior", 1, tile(23));
    let ai = BasicAi::new();
    let count = g.attack_reach_cache_computations();
    assert!(ai.envelopes_for_position(&g, 0, Some(tile(4))).is_none());
    assert_eq!(g.attack_reach_cache_computations(), count);
    let full = ai.enemy_attack_envelopes(&g, 0);
    assert_eq!(full.len(), 1);
    assert_eq!(full[0].0, distant);
    assert_eq!(g.attack_reach_cache_computations(), count + 1);
    assert!(std::sync::Arc::ptr_eq(
        &full,
        &ai.enemy_attack_envelopes(&g, 0)
    ));
}

#[test]
fn a_hit_across_the_seam_recovers_every_distant_row_in_order() {
    let mut g = board();
    g.spawn_test_unit("warrior", 0, tile(0));
    let far = g.spawn_test_unit("warrior", 1, tile(20));
    let near = g.spawn_test_unit("archer", 1, tile(42));
    let ai = BasicAi::new();
    let at_home = ai.envelopes_for_position(&g, 0, Some(tile(0))).unwrap();
    assert_eq!(at_home.iter().map(|p| p.0).collect::<Vec<_>>(), [far, near]);
    assert!(at_home[1].1.contains(&tile(0)));
    assert_eq!(at_home, BasicAi::new().enemy_attack_envelopes(&g, 0));
    g.units.get_mut(&far).unwrap().pos = tile(1);
    let next = ai.envelopes_for_position(&g, 0, Some(tile(0))).unwrap();
    assert!(next[0].1.contains(&tile(0)));
    assert_eq!(next, BasicAi::new().enemy_attack_envelopes(&g, 0));
}

#[test]
fn the_holding_tile_also_checks_city_fire_and_visible_hazards() {
    let mut g = board();
    g.spawn_test_unit("warrior", 0, tile(4));
    g.spawn_test_unit("warrior", 1, tile(23));
    let city = g.found_city_for(1, tile(6), None);
    g.cities.get_mut(&city).unwrap().wall_hp = 100;
    for phase in 0..2 {
        if phase == 1 {
            g.cities.get_mut(&city).unwrap().wall_hp = 0;
            g.map.tiles.get_mut(&tile(4)).unwrap().fallout_until = g.turn + 2;
            assert!(BasicAi::movement_hazard_damage(&g, 0, tile(4)) > 0.0);
        }
        let needed = BasicAi::new()
            .envelopes_for_position(&g, 0, Some(tile(4)))
            .unwrap();
        assert_eq!(needed, BasicAi::new().enemy_attack_envelopes(&g, 0));
    }
}

#[test]
fn every_tile_in_the_real_flood_survives_the_bound_on_and_off_rails() {
    for kind in ["warrior", "archer", "horseman", "catapult"] {
        let mut g = board();
        let uid = g.spawn_test_unit(kind, 1, tile(1));
        for off_route in [false, true] {
            for t in g.map.tiles.values_mut() {
                t.road = if off_route && t.pos == tile(1) { 0 } else { 5 };
            }
            let targets = g.attack_reach(uid);
            assert!(targets.len() > 6, "{kind}");
            for pos in targets {
                assert!(
                    !BasicAi::beyond_fresh_move(&g, &g.units[&uid], pos),
                    "{kind} {pos:?}"
                );
            }
        }
    }
}

#[test]
fn custom_prices_and_the_stale_evaluator_keep_the_unrestricted_path() {
    let mut g = board();
    g.spawn_test_unit("warrior", 1, tile(22));
    let mut ai = BasicAi::new();
    ai.envelope_cache_across_own_moves = true;
    assert!(ai.envelopes_for_position(&g, 0, Some(tile(2))).is_some());
    std::sync::Arc::make_mut(&mut g.rules)
        .terrains
        .get_mut("grassland")
        .unwrap()
        .move_cost = 0.5;
    assert!(!BasicAi::can_bound_movement(&g));
    assert!(BasicAi::new()
        .envelopes_for_position(&g, 0, Some(tile(2)))
        .is_some());
}
