//! The fallback builds a Flood Barrier only for a District or a Wonder, and
//! ranks it by its real price.
use super::*;

/// One city that knows Computers, with no lowland on the board.
fn city() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_781, 250, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.players[0].techs.insert(crate::name!("computers"));
    for tile in g.map.tiles.values_mut() {
        tile.coastal_lowland = 0;
    }
    (g, cid)
}

/// The price the fallback ranks a Flood Barrier by, if it would build one.
fn barrier(g: &Game, cid: u32) -> Option<i64> {
    let ai = BasicAi::new();
    let buildings = ai.fallback_buildings(g, 0, cid);
    assert!(buildings.iter().any(|(_, name)| name == "monument"));
    buildings
        .into_iter()
        .find(|(_, name)| name == "flood_barrier")
        .map(|(cost, _)| cost)
}

#[test]
fn a_barrier_is_built_for_a_district_and_not_for_the_city_center() {
    let (mut g, cid) = city();
    let center = g.cities[&cid].pos;
    let ground = *g.cities[&cid]
        .owned_tiles
        .iter()
        .find(|pos| **pos != center)
        .unwrap();
    let item = Item::Building {
        building: crate::name!("flood_barrier"),
    };

    g.map.tiles.get_mut(&center).unwrap().coastal_lowland = 1;
    assert!(g.can_produce(0, cid, &item));
    assert_eq!(barrier(&g, cid), None, "the sea spares the City Center");

    let tile = g.map.tiles.get_mut(&ground).unwrap();
    tile.coastal_lowland = 1;
    tile.improvement = None;
    tile.district = None;
    assert_eq!(barrier(&g, cid), None, "bare land");

    g.map.tiles.get_mut(&ground).unwrap().district = Some(crate::name!("campus"));
    assert_eq!(barrier(&g, cid), Some(160), "two tiles at the first level");
    g.climate_phase = 6;
    assert_eq!(barrier(&g, cid), Some(1_120), "the same two at the seventh");

    g.map.tiles.get_mut(&ground).unwrap().submerged = true;
    assert_eq!(barrier(&g, cid), None, "a sunk tile cannot be saved");
}
