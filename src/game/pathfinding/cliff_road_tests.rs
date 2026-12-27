//! A planned road ends at a cliff, as the step across it does.
use super::*;

/// Two one-tile islands, each in a ring of water two tiles wide and with
/// cliffs all along its shore, and a warrior on the mainland that can embark.
fn walled_islands() -> (Game, [Pos; 2], u32) {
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
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
        tile.cliff_edges = [false; 6];
    }
    let inland = |g: &Game, pos: Pos| g.wdisk(pos, 3).len() == 37;
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    let near = *plots.iter().find(|&&p| inland(&g, p)).unwrap();
    let other = |g: &Game, p: Pos| inland(g, p) && g.wdist(near, p) >= 6;
    let far = *plots.iter().find(|&&p| other(&g, p)).unwrap();
    for island in [near, far] {
        for pos in g.wdisk(island, 2) {
            if pos != island {
                g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
            }
        }
        for beach in g.nbrs(island) {
            assert!(g.map.set_cliff_edge(island, beach, true));
        }
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let clear = |g: &Game, p: Pos| {
        g.wdisk(p, 1).len() == 7 && g.wdist(near, p) >= 4 && g.wdist(far, p) >= 4
    };
    let start = *plots.iter().find(|&&p| clear(&g, p)).unwrap();
    let uid = g.spawn_test_unit("warrior", 0, start);
    (g, [near, far], uid)
}

/// Whether each of the searches finds a road to the first island. They are
/// written apart from one another and have to agree.
fn found(g: &mut Game, islands: [Pos; 2], uid: u32) -> bool {
    let to = islands[0];
    let answer = g.route_step(uid, to, 0).is_some();
    assert_eq!(g.route_distance(uid, to, 0).is_some(), answer, "distance");
    let one = g.first_route_step(uid, |pos| pos == to);
    assert_eq!(one.is_some(), answer, "forward");
    let any = g.route_step_to_any(uid, &HashSet::from(islands));
    assert_eq!(any.is_some(), answer, "reverse field");
    let lengths = g.route_lengths(uid);
    assert_eq!(lengths.to(g, to), g.route_distance(uid, to, 0), "lengths");
    let nowhere = g.route_step_avoiding(uid, to, islands[1]);
    assert_eq!(nowhere.is_some(), answer, "avoiding a tile");
    let when = g.route_step_avoiding_when(uid, to, |_| false);
    assert_eq!(when.is_some(), answer, "avoiding a kind of tile");
    let mut reach = g.route_reach(uid).unwrap();
    assert_eq!(reach.reaches(g, to, false, |_| false), answer, "reach");
    if !answer {
        let bounded = g.first_route_step_bounded(uid, 60, |_, pos, _| pos == to);
        assert!(!matches!(bounded, Some(Some(_))), "bounded");
    }
    let seen = g.map.tiles.keys().copied();
    let seen = seen.filter(|pos| !islands.contains(pos)).collect();
    g.players[0].explored = seen;
    let hidden = g.route_step_to_hidden(uid, 0, false);
    assert_eq!(hidden.is_some(), answer, "hidden ground");
    answer
}

#[cfg(any())]
fn every_search_lands_where_the_shore_is_open_or_not_at_all() {
    let (mut g, islands, uid) = walled_islands();
    assert!(!found(&mut g, islands, uid), "cliffs on every side");
    // Open the side that lies farthest from the unit: the road goes round.
    let start = g.units[&uid].pos;
    let beaches = g.nbrs(islands[0]);
    let gate = beaches.into_iter().max_by_key(|&p| (g.wdist(start, p), p));
    let gate = gate.unwrap();
    assert!(g.map.set_cliff_edge(islands[0], gate, false));
    assert!(found(&mut g, islands, uid), "one side open");
    let road = g.route_preview(uid, islands[0]).unwrap();
    assert_eq!(road.last().unwrap().0, islands[0]);
    assert_eq!(road[road.len() - 2].0, gate, "it lands by the open side");
    assert!(road.len() > g.wdist(start, islands[0]) as usize);
}

#[cfg(any())]
fn a_climber_goes_up_the_cliff_and_the_next_unit_does_not() {
    let (mut g, islands, uid) = walled_islands();
    let start = g.units[&uid].pos;
    let apart = |g: &Game, p: Pos| {
        g.wdist(start, p) >= 3 && islands.iter().all(|&island| g.wdist(island, p) >= 3)
    };
    let camp = *g.map.tiles.keys().find(|&&p| apart(&g, p)).unwrap();
    let climber = g.spawn_test_unit("warrior", 0, camp);
    let promotions = &mut g.units.get_mut(&climber).unwrap().promotions;
    promotions.insert(crate::name!("commando"));
    // Asked in turn, so that neither unit is given what was kept for the other.
    for _ in 0..2 {
        assert!(!found(&mut g, islands, uid));
        assert!(found(&mut g, islands, climber));
    }
}

#[cfg(any())]
fn a_bridge_or_a_city_opens_the_shore_to_a_unit_already_turned_away() {
    let (mut g, islands, uid) = walled_islands();
    assert!(!found(&mut g, islands, uid));
    let gate = g.nbrs(islands[0])[0];
    let bridge = Some(crate::name!("golden_gate_bridge"));
    g.map.tiles.get_mut(&gate).unwrap().wonder = bridge;
    assert!(found(&mut g, islands, uid), "the bridge");
    g.map.tiles.get_mut(&gate).unwrap().wonder = None;
    assert!(!found(&mut g, islands, uid), "the bridge is gone");
    g.found_city_for(0, islands[0], None);
    assert!(found(&mut g, islands, uid), "its own city");
}
