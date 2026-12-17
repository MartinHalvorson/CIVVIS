use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Our founder and two rivals: rival 1 with three cities, one already ours,
/// rival 2 with three cities, none ours.
fn board(target: VictoryTarget) -> (Game, AdvancedAi, Vec<u32>, Vec<u32>) {
    let mut g = Game::new_full(3, 60, 24, 936_313, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (4, 12), None);
    for x in [12, 20, 28] {
        g.found_city_for(1, (x, 6), None);
    }
    for x in [12, 20, 28] {
        g.found_city_for(2, (x, 18), None);
    }
    g.players[0].religion = Some("Buddhism".into());
    let first = g.player_city_ids(1);
    let second = g.player_city_ids(2);
    for cid in first.iter().chain(second.iter()) {
        let city = g.cities.get_mut(cid).unwrap();
        city.pop = 5;
        city.pressure.insert("Hinduism".into(), 500.0);
    }
    let converted = g.cities.get_mut(&first[0]).unwrap();
    converted.pressure.clear();
    converted.pressure.insert("Buddhism".into(), 500.0);
    g.current = 0;
    g.turn = 90;
    (g, AdvancedAi::targeting(target), first, second)
}

fn adjustment(g: &Game, ai: &AdvancedAi, city: u32) -> i32 {
    ai.religion_seat_flip_adjustment(g, 0, &g.cities[&city], "Buddhism")
}
