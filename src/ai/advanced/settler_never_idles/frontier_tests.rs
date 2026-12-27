//! A naval raider cuts off the nearest frontier. The only walk away from
//! its shore crosses a coastal tile before reaching inland safety.
use super::*;
use std::sync::Arc;

const START: Pos = (6, 6);
const GOAL: Pos = (7, 6);
const SHORE: Pos = (6, 5);
const INLAND: Pos = (6, 4);
const RAIDER: Pos = (7, 5);

fn peninsula() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 6_293, 250, 0, true);
    g.current = 0;
    g.clear_mirror_cities();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = match tile.pos {
            START | GOAL | SHORE | INLAND => crate::name!("grassland"),
            RAIDER | (8, 5) => crate::name!("coast"),
            _ => crate::name!("mountain"),
        };
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.cliff_edges = [false; 6];
        tile.river_edges = [false; 6];
    }
    let uid = g.spawn_test_unit("settler", 0, START);
    let guard = g.spawn_test_unit("swordsman", 0, START);
    g.spawn_test_unit("privateer", g.barb_pid.unwrap(), RAIDER);
    g.host_observed = Arc::new([RAIDER].into_iter().collect());
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].explored.remove(&GOAL);
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    ai.disable_civilians_ignore_raiders();
    ai.disable_settlers_walk_through_raiders();
    ai.settlement_safety = true;
    ai.settler_guards.insert(uid, guard);
    (g, ai, uid, guard)
}

#[test]
fn reaches_inland_with_its_guard_without_adopting_a_site() {
    let (mut g, ai, uid, guard) = peninsula();
    let reach = ai.barbarian_reach(&g, 0, START, REACH_SCAN_RADIUS);
    for pos in [GOAL, START, SHORE] {
        assert!(reach.covers(&g, pos), "{pos:?}");
    }
    assert!(!reach.covers(&g, INLAND));
    assert_eq!(g.path_to(uid, INLAND), Some(vec![SHORE, INLAND]));
    assert!(ai.settler_frontier_step(&mut g, 0, uid));
    assert_eq!(g.units[&uid].pos, INLAND);
    assert_eq!(g.units[&guard].pos, INLAND);
    assert!(!ai.settler_targets.contains_key(&uid));
}

#[test]
fn a_partial_retreat_or_a_risk_on_the_way_is_not_an_exit() {
    for case in [
        "short", "guard", "scar", "land", "hazard", "native", "target", "off",
    ] {
        let (mut g, mut ai, uid, guard) = peninsula();
        match case {
            "short" => g.units.get_mut(&uid).unwrap().moves_left = 1.0,
            "guard" => g.units.get_mut(&guard).unwrap().moves_left = 1.0,
            "scar" => {
                ai.settler_capture_scars.insert(SHORE, g.turn + 10);
            }
            "land" => {
                let pos = (5, 4);
                g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
                g.spawn_test_unit("warrior", g.barb_pid.unwrap(), pos);
                Arc::make_mut(&mut g.host_observed).insert(pos);
            }
            "hazard" => g.map.tiles.get_mut(&SHORE).unwrap().fallout_until = g.turn + 3,
            "native" => g.host_observed = Arc::default(),
            "target" => {
                ai.settler_targets.insert(uid, GOAL);
            }
            _ => ai.settlement_safety = false,
        }
        assert!(!ai.settler_frontier_step(&mut g, 0, uid), "{case}");
        assert_eq!(g.units[&uid].pos, START);
        assert_eq!(g.units[&guard].pos, START);
    }
}
