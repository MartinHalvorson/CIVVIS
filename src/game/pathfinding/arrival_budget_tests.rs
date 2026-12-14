//! The strike-only traversal can drop spent steps. Ordinary floods still
//! serve those destinations and callers that keep a dependency footprint.
use super::*;

fn board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 32, 20, 73_625, 100, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    let start = crate::hex::offset_to_axial(16, 10);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.resource = None;
        tile.feature = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.road = 0;
    }
    let uid = g.spawn_test_unit("warrior", 0, start);
    (g, uid, start)
}

fn check_stands(g: &Game, uid: u32) -> Vec<(Pos, f64)> {
    let mut expected = g.approach_arrivals_on_a_fresh_turn_with_flood(uid).0;
    expected.retain(|(_, left)| *left > 0.0);
    expected.sort_unstable_by_key(|(pos, _)| *pos);
    let own = (g.units[&uid].pos, g.unit_max_moves(uid));
    let mut actual = vec![own];
    g.approach_arrivals_on_a_fresh_turn(uid, &mut actual);
    assert_eq!(actual.remove(0), own);
    actual.sort_unstable_by_key(|(pos, _)| *pos);
    assert_eq!(actual, expected);
    actual
}

#[test]
fn a_full_turn_can_still_cross_a_costly_step_but_cannot_strike_after_it() {
    let (mut g, uid, start) = board();
    let n = g.nbrs(start).into_iter().next().unwrap();
    let tile = g.map.tiles.get_mut(&n).unwrap();
    tile.hills = true;
    tile.feature = Some(crate::name!("forest"));
    let moves = g.unit_max_moves(uid);
    assert!(g.unit_step_cost(uid, start, n) > moves);
    let fresh = g.flow_past(uid, start, moves, false);
    assert!(fresh.contains(&(n, 0.0)));
    let (all, footprint) = g.approach_arrivals_on_a_fresh_turn_with_flood(uid);
    assert!(all.contains(&(n, 0.0)));
    assert!(footprint.contains(&n));
    assert!(!check_stands(&g, uid).iter().any(|(pos, _)| *pos == n));
    let spent = g.flow_past(uid, start, moves - 0.5, false);
    assert!(!spent.iter().any(|(pos, _)| *pos == n));
}

#[test]
fn a_fractional_host_budget_changes_the_first_step_but_never_buys_a_strike() {
    let (mut g, uid, start) = board();
    let hill = (start.0 + 1, start.1);
    let flat = (start.0 - 1, start.1);
    g.map.tiles.get_mut(&hill).unwrap().hills = true;
    assert_eq!(g.unit_step_cost(uid, start, hill), 2.0);
    for (reading, full) in [(Some(1.5), true), (Some(2.0), false), (None, false)] {
        std::sync::Arc::make_mut(&mut g.host_unit_facts)
            .entry(uid)
            .or_default()
            .max_moves = reading;
        let reached = g.flow_past(uid, start, 1.5, false);
        assert_eq!(reached.contains(&(hill, 0.0)), full);
        assert!(reached.contains(&(flat, 0.5)));
        let stands = check_stands(&g, uid);
        assert!(!stands.iter().any(|(pos, _)| *pos == hill));
        assert!(stands.contains(&(flat, g.unit_max_moves(uid) - 1.0)));
    }
}

#[test]
fn a_stopped_strike_and_a_faster_arrival_by_road_survive_pruning() {
    let (mut g, uid, start) = board();
    g.at_war.insert(pair(0, 1));
    let ring = (start.0 + 1, start.1);
    let foe = (start.0 + 2, start.1);
    g.spawn_test_unit("warrior", 1, foe);
    assert!(check_stands(&g, uid).contains(&(ring, 1.0)));
    assert!(g.flow_past(uid, start, 2.0, false).contains(&(ring, 0.0)));
    // Equal and unequal paths, a friendly stacking layer and a hostile
    // blocker. A later path can still improve an exhausted arrival.
    g.spawn_test_unit("warrior", 0, (start.0 - 1, start.1));
    for (i, tile) in g.map.tiles.values_mut().enumerate() {
        tile.hills = i % 5 == 0;
        tile.road = if i % 3 == 0 { 0 } else { 5 };
    }
    for kind in ["archer", "horseman", "catapult"] {
        let other = g.spawn_test_unit(kind, 0, start);
        let live = g.units.get_mut(&other).unwrap();
        live.moves_left = 0.0;
        live.zoc_stopped = true;
        check_stands(&g, other);
        g.remove_unit(other);
    }
}

#[test]
fn only_the_approach_needs_to_distinguish_a_spent_step_inside_enemy_control() {
    let (mut g, uid, start) = board();
    g.at_war.insert(pair(0, 1));
    let step = (start.0 + 1, start.1);
    g.spawn_test_unit("warrior", 1, (start.0 + 2, start.1));
    let index = g.map.tiles.index_of(step).unwrap();
    assert!(g.flow(uid, start, 1.0).contains(&(step, 0.0)));
    assert_eq!(g.route_scratch.borrow().movement_zoc[index], None);
    assert!(g
        .approach_flood(uid, start, 1.0)
        .contains(&(step, (0.0, true))));
    assert_eq!(g.route_scratch.borrow().movement_zoc[index], Some(true));
    assert_eq!(g.flow(uid, start, 0.0), vec![(start, 0.0)]);
    assert_eq!(g.route_scratch.borrow().movement_zoc[index], None);
}

#[test]
fn an_unpriced_stop_is_still_checked_when_a_later_road_saves_movement() {
    let (mut g, uid, start) = board();
    let hill = (start.0 + 1, start.1);
    let rail = (start.0 + 1, start.1 - 1);
    let tile = g.map.tiles.get_mut(&hill).unwrap();
    tile.hills = true;
    tile.road = 5;
    g.map.tiles.get_mut(&rail).unwrap().road = 5;
    let parent_and_score = |g: &Game| {
        let _memo = g.query_memo();
        let mut parent = None;
        let result = g.relax_movement::<f64, _, _>(
            uid,
            start,
            2.0,
            g.neighbor_passer(uid, false),
            |to, from| {
                if to == hill {
                    parent = Some(from);
                }
            },
        );
        (parent, result[&hill])
    };
    // The direct step costs two. Entering from the railroad costs 0.25.
    assert_eq!(parent_and_score(&g), (Some(rail), 0.75));
    g.at_war.insert(pair(0, 1));
    g.spawn_test_unit("warrior", 1, (start.0 + 2, start.1));
    // Both paths now tie for movement. Only the strike keeps the saving.
    assert_eq!(parent_and_score(&g), (Some(start), 0.0));
    assert!(g
        .approach_flood(uid, start, 2.0)
        .contains(&(hill, (0.75, true))));
}
