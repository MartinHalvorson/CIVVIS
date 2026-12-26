use super::*;

// One open pass, then open ground. The Warrior can move one hex and hit
// the mouth of the pass next turn, but cannot hit the waiting Scout.
fn pass() -> (Game, u32, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 24, 18, 9185, 100, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    let start = *g
        .map
        .tiles
        .keys()
        .filter(|p| g.wdisk(**p, 5).len() == 91)
        .min_by_key(|p| g.wdist(**p, (8, 8)))
        .unwrap();
    let step = (start.0 + 1, start.1);
    let enemy = (start.0 + 3, start.1);
    let fog = (start.0 + 5, start.1);
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    for pos in g.nbrs(start) {
        if pos != step {
            g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        }
    }
    g.current = 0;
    g.at_war.insert((0, 1));
    let scout = g.spawn_test_unit("scout", 0, start);
    let warrior = g.spawn_test_unit("warrior", 1, enemy);
    // A second unit spots the Warrior beyond the Scout's own sight.
    g.spawn_test_unit("slinger", 0, (enemy.0, enemy.1 - 1));
    g.units.get_mut(&scout).unwrap().hp = 18;
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].explored.remove(&fog);
    assert!(g.player_can_see(0, enemy));
    assert!(g.can_move(scout, step));
    assert_eq!(g.route_step_to_hidden(scout, 0, true), Some(step));
    (g, scout, warrior, step, fog)
}

#[test]
fn a_route_to_fog_cannot_undo_a_scouts_survival_decision() {
    let (mut g, scout, warrior, step, fog) = pass();
    let start = g.units[&scout].pos;
    let ai = BasicAi::new();
    assert_eq!(ai.exploration_goal(&g, 0, scout, true), Some(fog));
    assert_eq!(
        ai.risk_aware_route_step(&mut g, 0, scout, fog, 0),
        Some(false)
    );
    assert!(!ai.explore_step(&mut g, 0, scout));
    assert_eq!(g.units[&scout].pos, start);
    // The guard is gone. The same pass is useful immediately.
    g.remove_unit(warrior);
    assert!(ai.explore_step(&mut g, 0, scout));
    assert_eq!(g.units[&scout].pos, step);
}

#[test]
fn a_healthy_scout_still_takes_the_pass_in_reach_of_one_warrior() {
    let (mut g, scout, _, step, _) = pass();
    g.units.get_mut(&scout).unwrap().hp = 100;
    let ai = BasicAi::new();
    assert!(ai.explore_step(&mut g, 0, scout));
    assert_eq!(g.units[&scout].pos, step);
}

#[test]
fn the_frozen_controller_keeps_its_route_through_the_pass() {
    let (mut g, scout, _, step, _) = pass();
    let mut ai = BasicAi::new();
    ai.legacy_movement = true;
    assert!(ai.explore_step(&mut g, 0, scout));
    assert_eq!(g.units[&scout].pos, step);
}
