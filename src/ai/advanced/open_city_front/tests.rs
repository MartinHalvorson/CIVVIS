use super::*;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};

/// Open grassland: our capital in the west; player 1, at war with us, holds a
/// walled city and, six tiles east of it, an open (unwalled) city. A scout
/// on each enemy tile keeps both in sight. Returns the board, the walled
/// city and the open city.
fn front() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 36, 22, 4_175, 300, 0, false);
    let ids: Vec<_> = g.units.keys().copied().collect();
    for id in ids {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, (2, 8), None);
    let walled = g.found_city_for(1, (12, 8), None);
    let open = g.found_city_for(1, (18, 8), None);
    {
        let city = g.cities.get_mut(&walled).unwrap();
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.current = 0;
    g.turn = 110;
    let walled_pos = g.cities[&walled].pos;
    let open_pos = g.cities[&open].pos;
    g.spawn_test_unit("scout", 0, walled_pos);
    g.spawn_test_unit("scout", 0, open_pos);
    (g, walled, open)
}

fn controller(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_siege_commitment();
    if on {}
    ai
}

#[test]
fn a_taker_past_the_march_does_not_count() {
    let (mut g, walled, _) = front();
    g.spawn_test_unit("heavy_chariot", 0, (8, 8));
    assert_eq!(
        controller(true).capture_opportunity_city(&g, 0, walled, GrandStrategy::Conquest),
        None,
        "ten tiles from the open city is past the march"
    );
}
