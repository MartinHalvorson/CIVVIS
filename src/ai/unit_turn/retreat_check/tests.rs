use super::*;
use std::sync::Arc;

fn board() -> (Game, Pos, Pos) {
    let mut g = Game::new_full(2, 36, 20, 73_871, 100, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.owner_city = None;
        tile.road = 0;
    }
    g.at_war.insert((0, 1));
    let home = crate::hex::offset_to_axial(18, 10);
    let seam = crate::hex::offset_to_axial(0, 10);
    (g, home, seam)
}

#[test]
fn a_distant_retreat_skips_the_flood_but_checks_fallout_and_patrols() {
    let (mut g, home, seam) = board();
    let ours = g.spawn_test_unit("warrior", 0, home);
    g.spawn_test_unit("warrior", 1, seam);
    let ai = BasicAi::new();
    let before = g.attack_reach_cache_computations();
    assert_eq!(ai.retreat_step(&mut g, 0, ours), None);
    if !BasicAi::envelope_audit_enabled() {
        assert!(ai.out_of_reach(&g, 0, home));
        assert_eq!(g.attack_reach_cache_computations(), before);
    }
    g.map.tiles.get_mut(&home).unwrap().fallout_until = g.turn + 3;
    assert!(BasicAi::anything_can_reach(&g, 0, home, &[]));
    assert!(!ai.out_of_reach(&g, 0, home));
    g.map.tiles.get_mut(&home).unwrap().fallout_until = 0;
    let fighter = g.spawn_test_unit("fighter", 1, (seam.0 + 1, seam.1));
    g.units.get_mut(&fighter).unwrap().air_patrol_pos = Some((home.0 + 1, home.1));
    assert!(g.attack_reach(fighter).contains(&home));
    assert!(!ai.out_of_reach(&g, 0, home));
}

#[test]
fn every_reachable_target_survives_the_check_even_across_the_seam() {
    let (mut g, _, start) = board();
    for kind in ["warrior", "archer", "bombard", "horseman"] {
        let attacker = g.spawn_test_unit(kind, 1, start);
        for road in [0, 3, 5] {
            for tile in g.map.tiles.values_mut() {
                tile.road = road;
            }
            for origin in [0, road] {
                g.map.tiles.get_mut(&start).unwrap().road = origin;
                for allowance in [0.5, 1.0, 1.25, 2.0, 2.125, 3.75] {
                    Arc::make_mut(&mut g.host_unit_facts)
                        .entry(attacker)
                        .or_default()
                        .max_moves = Some(allowance);
                    let ai = BasicAi::new();
                    for pos in g.attack_reach(attacker) {
                        assert!(
                            !ai.out_of_reach(&g, 0, pos),
                            "{kind} {road} {origin} {allowance} at {pos:?}"
                        );
                    }
                }
            }
        }
        g.remove_unit(attacker);
    }
}

#[test]
fn evaluator_reuse_and_custom_terrain_keep_the_full_reading() {
    let (mut g, home, seam) = board();
    g.spawn_test_unit("warrior", 1, seam);
    let mut ai = BasicAi::new();
    ai.enable_envelope_cache_across_own_moves();
    assert!(!ai.out_of_reach(&g, 0, home));
    Arc::make_mut(&mut g.rules)
        .terrains
        .get_mut("grassland")
        .unwrap()
        .move_cost = 0.0;
    assert!(!BasicAi::new().out_of_reach(&g, 0, home));
}
