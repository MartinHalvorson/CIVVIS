use super::*;

/// A city of player 0's and player 1's Capital six tiles from it, on open grass
/// with nobody else near. The two have not met.
fn neighbours() -> (Game, u32, u32) {
    let mut g = Game::new_full(3, 44, 24, 86_945, 200, 0, false);
    for pid in 0..3 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let ours = g.place_city(0, (14, 12), None);
    let theirs = g.place_city(1, (20, 12), None);
    g.cities.get_mut(&ours).unwrap().pop = 4;
    g.cities.get_mut(&theirs).unwrap().pop = 7;
    for pid in 0..3 {
        g.players[pid].met.clear();
    }
    (g, ours, theirs)
}

fn meet(g: &mut Game, one: usize, other: usize) {
    g.players[one].met.insert(other);
    g.players[other].met.insert(one);
}

fn tourists(g: &mut Game, pid: usize, foreign: usize, domestic: usize) {
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(pid)
        .or_default();
    stats.foreign_tourists = Some(foreign);
    stats.domestic_tourists = Some(domestic);
}

/// Bergen, `civvis-t12-20261214T180732Z`: +20 a turn beside Ulundi until the
/// turn the two civilizations met, then +1.9. So in 14 cities of 14.
#[cfg(any())]
fn citizens_of_a_civilization_not_met_press_on_nobody() {
    let (mut g, ours, _) = neighbours();
    let at = g.cities[&ours].pos;
    assert_eq!(g.citizen_pressures(0, at, Some(ours)).1, 0.0);
    meet(&mut g, 0, 2);
    assert_eq!(g.citizen_pressures(0, at, Some(ours)).1, 0.0);
    meet(&mut g, 0, 1);
    // Seven Citizens of a Capital, two each, at four tenths.
    assert_eq!(g.citizen_pressures(0, at, Some(ours)).1, 7.0 * 4.0 * 2.0);
}

/// On a live board we hear only whom we have met ourselves.
#[cfg(any())]
fn two_rivals_on_a_live_board_pass_for_acquainted() {
    let (mut g, ours, _) = neighbours();
    g.cities.get_mut(&ours).unwrap().owner = 2;
    let at = g.cities[&ours].pos;
    assert_eq!(g.citizen_pressures(2, at, Some(ours)).1, 0.0);
    Arc::make_mut(&mut g.observed_leader_types).insert(1, "LEADER_TRAJAN".to_string());
    assert!(g.citizen_pressures(2, at, Some(ours)).1 > 0.0);
    assert_eq!(g.who_presses(0, 1), None);
}

#[cfg(any())]
fn a_culturally_dominant_civilizations_citizens_weigh_a_quarter_more() {
    let (mut g, ours, _) = neighbours();
    meet(&mut g, 0, 1);
    let at = g.cities[&ours].pos;
    let plain = g.citizen_pressures(0, at, Some(ours));
    tourists(&mut g, 0, 0, 10);
    tourists(&mut g, 1, 10, 10);
    assert_eq!(g.citizen_pressures(0, at, Some(ours)), plain);
    tourists(&mut g, 1, 11, 10);
    let dominated = g.citizen_pressures(0, at, Some(ours));
    assert_eq!(dominated.0, plain.0);
    assert_eq!(dominated.1, plain.1 * 1.25);
}

/// Two Citizens against two at four tiles gave 6.72 a turn in the logged games,
/// where the host counts in 256ths; two against a Dark Age's five at six, 10.08.
#[cfg(any())]
fn the_balance_is_ten_for_each_time_over() {
    let two = citizen_pressure_at(2, 0, 1.0);
    for (foreign, logged) in [
        (citizen_pressure_at(2, 4, 1.0), 6.718_75),
        (citizen_pressure_at(5, 6, 0.5), 10.078_1),
    ] {
        assert!((pressure_balance(two, foreign) - logged).abs() < 0.1);
        assert_eq!(
            pressure_balance(two, foreign),
            -pressure_balance(foreign, two)
        );
    }
    assert_eq!(pressure_balance(5.0, 5.0), 0.0);
    assert_eq!(pressure_balance(0.0, 0.0), 0.0);
    assert_eq!(pressure_balance(1.0, 0.0), 20.0);
    assert_eq!(pressure_balance(0.0, 1.0), -20.0);
    assert_eq!(pressure_balance(90.0, 30.0), 20.0);
}

/// Free Cities stand by each other and press on nobody else: `FREE_CITY_INFLUENCE` is
/// a row of the Dramatic Ages mode alone. Neither hunger nor Amenities move them.
#[cfg(any())]
fn free_cities_stand_by_each_other() {
    let (mut g, ours, theirs) = neighbours();
    let free = g.ensure_free_city_player();
    meet(&mut g, 0, 1);
    for pid in 0..2 {
        meet(&mut g, pid, free);
    }
    let [at, there] = [ours, theirs].map(|city| g.cities[&city].pos);
    g.cities.get_mut(&theirs).unwrap().owner = free;
    assert_eq!(g.citizen_pressures(0, at, Some(ours)).1, 0.0);
    let alone = g.citizen_pressures(free, there, Some(theirs)).0;
    g.cities.get_mut(&ours).unwrap().owner = free;
    // Four Citizens at four tenths, by their neighbour's own seven.
    let both = g.citizen_pressures(free, there, Some(theirs));
    assert_eq!((both.0 - alone, both.1), (4.0 * 4.0, 0.0));

    let fed = g.loyalty_change_for_city(free, theirs).delta;
    g.cities.get_mut(&theirs).unwrap().pop = 30;
    let more = g.loyalty_change_for_city(free, theirs).delta;
    assert_eq!([fed, more], [30.0; 2]);
}
