//! Reverse route fields may stop early, but only at a complete distance.
use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

fn level_map() -> Game {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, false);
    g.clear_mirror_cities();
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.hills = false;
        tile.road = 0;
        tile.cliff_edges = [false; 6];
    }
    g
}

fn labelled(g: &Game) -> usize {
    let routing = g.routing.borrow();
    assert_eq!(routing.reverse_fields.len(), 1);
    routing.reverse_fields[0]
        .distance
        .iter()
        .filter(|d| **d != i32::MAX)
        .count()
}

#[test]
fn a_near_move_then_a_far_move_then_a_march_extend_one_field() {
    let mut g = level_map();
    let near = g.spawn_test_unit("warrior", 0, (6, 6));
    let far = g.spawn_test_unit("warrior", 0, (14, 6));
    let goals = HashSet::from([(7, 6), (7, 7)]);
    assert_eq!(g.route_step_to_any(near, &goals), Some((7, 6)));
    assert_eq!(
        labelled(&g),
        goals.len(),
        "no expansion for an adjacent goal"
    );
    assert!(g.clone().routing.borrow().reverse_fields.is_empty());
    let expected = g.first_route_step(far, |pos| goals.contains(&pos));
    assert_eq!(g.route_step_to_any(far, &goals), expected);
    let for_step = labelled(&g);
    assert!(for_step > goals.len() && for_step < g.map.tiles.len());

    let nearest = |pos| goals.iter().map(|goal| g.wdist(pos, *goal)).min().unwrap();
    let start = g.units[&far].pos;
    let (distance, stops) = g.march_reach_toward_any(far, &goals).unwrap();
    assert_eq!(distance, nearest(start));
    let mut expected: Vec<_> = g
        .flow(far, start, g.units[&far].moves_left)
        .into_iter()
        .filter(|(pos, _)| *pos != start && g.can_stop(far, *pos))
        .map(|(pos, left)| (pos, nearest(pos), left))
        .collect();
    expected.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| b.2.chip_cmp(&a.2))
            .then_with(|| a.0.cmp(&b.0))
    });
    assert!(!expected.is_empty());
    assert_eq!(stops, expected);
    assert!(labelled(&g) > for_step);
    assert_eq!(g.route_step_to_any(near, &goals), Some((7, 6)));
}

#[test]
fn equal_routes_keep_forward_order_and_the_mover_still_has_to_fit() {
    let mut g = level_map();
    let uid = g.spawn_test_unit("warrior", 0, (7, 6));
    // The west goal seeds first, the east step comes first in neighbour order.
    let goals = HashSet::from([(4, 6), (10, 6)]);
    let expected = g.first_route_step(uid, |pos| goals.contains(&pos));
    assert_eq!(expected, Some((8, 6)));
    assert_eq!(g.route_step_to_any(uid, &goals), expected);
    let blocker = g.spawn_test_unit("warrior", 0, (8, 6));
    assert_eq!(g.route_step_to_any(uid, &goals), Some((6, 6)));
    g.remove_unit(blocker);
    assert_eq!(g.route_step_to_any(uid, &goals), expected);
    g.map.tiles.get_mut(&(8, 6)).unwrap().terrain = crate::name!("mountain");
    assert_eq!(g.route_step_to_any(uid, &goals), Some((6, 6)));
}

#[test]
fn a_goal_inside_a_closed_border_does_not_supply_a_shortcut() {
    let mut g = level_map();
    let uid = g.spawn_test_unit("warrior", 0, (7, 6));
    let enemy = (8, 6);
    g.found_city_for(1, enemy, None);
    let goals = HashSet::from([enemy, (4, 6)]);
    assert_eq!(g.route_step_to_any(uid, &goals), Some((6, 6)));
    let invalid = HashSet::from([enemy, (30, -15)]);
    assert_eq!(g.route_step_to_any(uid, &invalid), None);
    assert!(g
        .routing
        .borrow()
        .reverse_fields
        .last()
        .unwrap()
        .frontier
        .is_empty());
}
