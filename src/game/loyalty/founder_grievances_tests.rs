use super::*;

/// Player 0's capital, and a city it holds that player 1 founded, too far off
/// for either's Citizens to matter to the difference.
fn a_city_player_one_founded() -> (Game, u32) {
    let mut g = Game::new_full(3, 44, 24, 86_943, 200, 0, false);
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
    g.place_city(0, (8, 12), None);
    let held = g.place_city(0, (14, 12), None);
    g.cities.get_mut(&held).unwrap().original_owner = 1;
    (g, held)
}

/// What the city loses a turn for `held` Grievances of player `by`'s.
fn charged(g: &mut Game, city: u32, by: usize, held: f64) -> f64 {
    g.players[by].grievances.insert(0, 0.0);
    let without = g.loyalty_change_for_city(0, city).delta;
    g.players[by].grievances.insert(0, held);
    let with = g.loyalty_change_for_city(0, city).delta;
    g.players[by].grievances.insert(0, 0.0);
    without - with
}

/// Ecatepec, `civvis-t12-20261216T012024Z`: 23 more Grievances of its founder's
/// took 0.5390625 a turn on turns 231, 234 and 235, and 2 fewer gave 0.046875.
#[cfg(any())]
fn a_grievance_of_the_founders_costs_six_256ths() {
    let (mut g, city) = a_city_player_one_founded();
    let four = charged(&mut g, city, 1, 4.0);
    let twenty_seven = charged(&mut g, city, 1, 27.0);
    assert!((twenty_seven - four - 0.539_062_5).abs() < 1e-9);
    assert!((charged(&mut g, city, 1, 2.0) - 0.046_875).abs() < 1e-9);
    assert!((charged(&mut g, city, 1, 100.0) - 2.343_75).abs() < 1e-9);
}

#[cfg(any())]
fn the_charge_stops_at_ten() {
    let (mut g, city) = a_city_player_one_founded();
    assert!(charged(&mut g, city, 1, 420.0) < 10.0);
    for held in [430.0, 900.0] {
        assert!((charged(&mut g, city, 1, held) - 10.0).abs() < 1e-9);
    }
}

/// Taken from player 2 in war or joined from the Free Cities in peace, the city
/// answers to player 1, who founded it.
#[cfg(any())]
fn whom_it_was_taken_from_charges_nothing() {
    let (mut g, city) = a_city_player_one_founded();
    for taken_from in [None, Some(1), Some(2)] {
        g.cities.get_mut(&city).unwrap().occupied_from = taken_from;
        assert!((charged(&mut g, city, 1, 100.0) - 2.343_75).abs() < 1e-9);
        assert_eq!(charged(&mut g, city, 2, 100.0), 0.0);
    }
}

#[cfg(any())]
fn a_city_its_holder_founded_and_a_fallen_founder_charge_nothing() {
    let (mut g, city) = a_city_player_one_founded();
    g.players[1].alive = false;
    assert_eq!(charged(&mut g, city, 1, 100.0), 0.0);
    g.players[1].alive = true;
    g.cities.get_mut(&city).unwrap().original_owner = 0;
    assert_eq!(charged(&mut g, city, 1, 100.0), 0.0);
}
