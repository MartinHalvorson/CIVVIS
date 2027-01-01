use super::*;

/// An Archaeologist with four moves on open ground, who sees two tiles, and four tiles east
/// the end of a straight road. An enemy Warrior stands beside the road's third tile, out of
/// sight, where its zone of control takes in the second.
fn ambush() -> (Game, u32, u32, [Pos; 5]) {
    let mut g = Game::new_full(2, 30, 20, 71_341, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let land: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in land {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        (tile.feature, tile.resource, tile.improvement) = (None, None, None);
        tile.hills = false;
        g.players[0].explored.insert(pos);
    }
    g.map.clear_rivers();
    let road = [10, 11, 12, 13, 14].map(|column| crate::hex::offset_to_axial(column, 10));
    let walker = g.spawn_test_unit("archaeologist", 0, road[0]);
    assert_eq!(g.units[&walker].moves_left, 4.0);
    let post = (g.nbrs(road[2]).into_iter())
        .find(|pos| g.wdist(road[0], *pos) == 3 && *pos != road[3])
        .unwrap();
    let enemy = g.spawn_test_unit("warrior", 1, post);
    g.record_contact(0, 1);
    g.at_war.insert(pair(0, 1));
    g.board_written();
    assert!(!g.unit_currently_visible_to(enemy, 0));
    (g, walker, enemy, road)
}

#[test]
fn a_walk_is_offered_past_an_enemy_nobody_sees_and_stops_beside_it() {
    let (mut g, walker, enemy, road) = ambush();
    assert!(g.unseen_units_hem_in(walker));
    assert!(!g.reachable(walker).contains(&road[4]));
    let known = g.without_unseen_units(0);
    assert!(!known.units.contains_key(&enemy));
    assert!(known.reachable(walker).contains(&road[4]));
    assert_eq!(g.path_as_seen(walker, road[4]), Some(road[1..].to_vec()));

    let to = road[4];
    g.apply(0, &Action::MoveTo { unit: walker, to }).unwrap();
    assert_eq!(g.units[&walker].pos, road[2]);
    assert!(g.unit_currently_visible_to(enemy, 0));
}

#[test]
fn an_enemy_in_sight_still_shortens_the_walk() {
    let (mut g, walker, enemy, road) = ambush();
    // A comrade beside the road sees the enemy.
    let lookout = (g.nbrs(g.units[&enemy].pos).into_iter())
        .find(|pos| g.wdist(road[2], *pos) == 2 && g.wdist(road[4], *pos) > 1)
        .unwrap();
    g.spawn_test_unit("warrior", 0, lookout);
    g.board_written();
    assert!(g.unit_currently_visible_to(enemy, 0));
    assert!(!g.unseen_units_hem_in(walker));
    assert_eq!(g.path_as_seen(walker, road[4]), None);
    let to = road[4];
    assert!(g.apply(0, &Action::MoveTo { unit: walker, to }).is_err());
}

#[test]
fn a_walk_to_a_tile_held_out_of_sight_ends_before_it() {
    let (mut g, walker, enemy, road) = ambush();
    g.at_war.remove(&pair(0, 1));
    g.relocate(enemy, road[3]);
    g.board_written();
    assert_eq!(g.path_to(walker, road[3]), None);
    let to = road[3];
    g.apply(0, &Action::MoveTo { unit: walker, to }).unwrap();
    assert_eq!(g.units[&walker].pos, road[2]);
}

/// What the page offers is what the seat knows.
#[test]
fn the_page_offers_the_same_tiles_whether_or_not_the_enemy_is_there() {
    let (g, walker, enemy, road) = ambush();
    let offered = |g: &Game| {
        let seen = crate::obs::observation(g, 0);
        let units = seen["units"].as_array().unwrap();
        let unit = units.iter().find(|unit| unit["id"] == walker).unwrap();
        (unit["reachable"].clone(), unit["reach_steps"].clone())
    };
    let with = offered(&g);
    let mut without = g.clone();
    without.remove_unit(enemy);
    without.board_written();
    assert_eq!(with, offered(&without));
    let end = serde_json::json!([road[4].0, road[4].1]);
    assert!(with.0.as_array().unwrap().contains(&end));
}

/// The board without the unseen units is the one that removing them one at a time leaves,
/// carriers with their aircraft and linked pairs included.
#[test]
fn leaving_out_the_unseen_units_is_removing_each_of_them() {
    let (mut g, walker, enemy, road) = ambush();
    let sea = (g.map.tiles.keys().copied())
        .filter(|pos| g.wdist(road[0], *pos) > 6 && g.unit_ids_at(*pos).is_empty())
        .step_by(7)
        .take(3)
        .collect::<Vec<_>>();
    g.map.tiles.get_mut(&sea[0]).unwrap().terrain = crate::name!("ocean");
    let carrier = g.spawn_test_unit("aircraft_carrier", 1, sea[0]);
    let aboard = g.spawn_test_unit("fighter", 1, sea[0]);
    let settler = g.spawn_test_unit("settler", 1, sea[1]);
    let escort = g.spawn_test_unit("warrior", 1, sea[1]);
    g.units.get_mut(&settler).unwrap().linked_to = Some(escort);
    g.units.get_mut(&escort).unwrap().linked_to = Some(settler);
    // Its patrol is seen, and it goes down with its ship all the same.
    g.units.get_mut(&aboard).unwrap().air_patrol_pos = Some(road[1]);
    g.spawn_test_unit("submarine", 1, sea[2]);
    g.board_written();
    assert!(g.unit_currently_visible_to(aboard, 0));

    let mut one_by_one = g.clone();
    for unit in g.units.values() {
        if unit.owner != 0 && !g.unit_currently_visible_to(unit.id, 0) {
            one_by_one.remove_unit(unit.id);
        }
    }
    let at_once = g.without_unseen_units(0);
    for uid in [enemy, carrier, aboard, settler, escort] {
        assert!(!at_once.units.contains_key(&uid));
    }
    assert!(at_once.units.iter().eq(one_by_one.units.iter()));
    for pos in g.map.tiles.keys() {
        assert_eq!(at_once.unit_ids_at(*pos), one_by_one.unit_ids_at(*pos));
    }
    assert_eq!(at_once.reachable(walker), one_by_one.reachable(walker));
}

#[test]
fn reachable_as_seen_ignores_unseen_zoc_and_matches_reachable_when_spotted() {
    let (mut g, walker, enemy, road) = ambush();
    assert!(!g.reachable(walker).contains(&road[4]));
    assert!(g.reachable_as_seen(walker).contains(&road[4]));

    let lookout = (g.nbrs(g.units[&enemy].pos).into_iter())
        .find(|pos| g.wdist(road[2], *pos) == 2 && g.wdist(road[4], *pos) > 1)
        .unwrap();
    g.spawn_test_unit("warrior", 0, lookout);
    g.board_written();
    assert_eq!(g.reachable_as_seen(walker), g.reachable(walker));
    assert!(!g.reachable_as_seen(walker).contains(&road[4]));
}
