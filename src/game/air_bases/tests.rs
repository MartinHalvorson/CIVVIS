use super::*;
use crate::game::install_test_district;

/// Three cities of one empire, the second farther from the first than the third is, each
/// with an Aerodrome, and another empire at war with it. Its last item lists the Aerodromes.
fn airfields() -> (Game, [u32; 3], [Pos; 3]) {
    let mut g = Game::new_full(2, 30, 20, 71_331, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let land: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in land {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        (tile.feature, tile.resource, tile.improvement) = (None, None, None);
        tile.hills = false;
    }
    let first = crate::hex::offset_to_axial(14, 10);
    let second = crate::hex::offset_to_axial(22, 10);
    let third = crate::hex::offset_to_axial(10, 10);
    let cities = [first, second, third].map(|pos| g.found_city_for(0, pos, None));
    let fields = cities.map(|city| install_test_district(&mut g, city, "aerodrome"));
    g.record_contact(0, 1);
    g.at_war.insert(pair(0, 1));
    g.board_written();
    (g, cities, fields)
}

/// 64 of 70 logged aircraft went to the first base with room and 19 to the nearest.
#[cfg(any())]
fn aircraft_leave_a_pillaged_base_for_the_first_with_room() {
    let (mut g, cities, fields) = airfields();
    let centers = cities.map(|city| g.cities[&city].pos);
    assert!(g.wdist(fields[0], centers[1]) > g.wdist(fields[0], centers[2]));
    let planes = [0; 2].map(|_| g.spawn_test_unit("biplane", 0, fields[0]));
    // The first city's own center has no room.
    g.spawn_test_unit("biplane", 0, centers[0]);
    g.map.tiles.get_mut(&fields[0]).unwrap().pillaged = true;
    g.scatter_aircraft_from(fields[0]);
    assert_eq!(
        planes.map(|plane| g.units[&plane].pos),
        [centers[1], centers[2]]
    );
    assert!(planes.iter().all(|plane| g.units[plane].moves_left == 0.0));

    // Then the Aerodromes, the first one being pillaged, in the order of their cities.
    g.map.tiles.get_mut(&fields[0]).unwrap().pillaged = false;
    let late = g.spawn_test_unit("biplane", 0, fields[0]);
    g.map.tiles.get_mut(&fields[0]).unwrap().pillaged = true;
    g.scatter_aircraft_from(fields[0]);
    assert_eq!(g.units[&late].pos, fields[1]);
}

#[cfg(any())]
fn aircraft_with_no_other_base_go_down_with_theirs() {
    let (mut g, cities, fields) = airfields();
    let plane = g.spawn_test_unit("biplane", 0, fields[0]);
    for city in cities {
        g.cities.get_mut(&city).unwrap().center_pillaged = true;
    }
    for field in fields {
        g.map.tiles.get_mut(&field).unwrap().pillaged = true;
    }
    g.scatter_aircraft_from(fields[0]);
    assert!(!g.units.contains_key(&plane));
}

/// 31 of 31 logged aircraft an enemy stood over were gone as their owner's turn began, with
/// free bases in reach.
#[cfg(any())]
fn aircraft_under_an_enemy_are_gone_as_the_turn_begins() {
    let (base, _, fields) = airfields();
    for (kind, owner, war, lives) in [
        ("infantry", 1, true, false),
        ("infantry", 1, false, true),
        ("builder", 1, true, true),
        ("infantry", 0, true, true),
    ] {
        let mut g = base.clone();
        if !war {
            g.at_war.remove(&pair(0, 1));
        }
        let plane = g.spawn_test_unit("biplane", 0, fields[0]);
        let other = g.spawn_test_unit("biplane", 0, fields[1]);
        g.spawn_test_unit(kind, owner, fields[0]);
        g.board_written();
        assert!(g.units.contains_key(&plane));
        g.lose_what_an_enemy_stands_on(1);
        assert!(
            g.units.contains_key(&plane),
            "only their owner's turn ends them"
        );
        g.lose_what_an_enemy_stands_on(0);
        assert_eq!(
            g.units.contains_key(&plane),
            lives,
            "{kind} of {owner}, war {war}"
        );
        assert!(g.units.contains_key(&other));
    }
}

#[cfg(any())]
fn a_ruined_center_and_a_base_an_enemy_holds_take_no_aircraft() {
    let (mut g, cities, fields) = airfields();
    let center = g.cities[&cities[1]].pos;
    let plane = g.spawn_test_unit("biplane", 0, fields[0]);
    let rebase = |g: &Game, to: Pos| g.can_air_base_at(0, to, Some(plane));
    assert!(rebase(&g, center) && rebase(&g, fields[1]));
    g.cities.get_mut(&cities[1]).unwrap().center_pillaged = true;
    assert!(!rebase(&g, center));
    g.spawn_test_unit("infantry", 1, fields[1]);
    g.board_written();
    assert!(!rebase(&g, fields[1]));
    g.at_war.remove(&pair(0, 1));
    g.board_written();
    assert!(rebase(&g, fields[1]));
}

#[cfg(any())]
fn an_enemy_takes_the_fort_outside_all_borders_they_stand_on() {
    let (base, _, _) = airfields();
    let outside = crate::hex::offset_to_axial(3, 3);
    assert!(base.map.tiles[&outside].owner_city.is_none());
    for (built, kind, taken) in [
        ("fort", "infantry", true),
        ("airstrip", "infantry", true),
        ("fort", "builder", false),
    ] {
        let mut g = base.clone();
        let tile = g.map.tiles.get_mut(&outside).unwrap();
        tile.improvement = Some(Name::new(built));
        tile.improvement_owner = Some(0);
        g.spawn_test_unit(kind, 1, outside);
        g.board_written();
        g.lose_what_an_enemy_stands_on(0);
        let holder = g.map.tiles[&outside].improvement_owner;
        assert_eq!(holder, Some(usize::from(taken)), "{built} under a {kind}");
    }
}
