//! Native settlement pricing for the Mayan capital ring.

use super::*;

fn board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 32, 20, 48_551, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.players[0].civ = "Maya".to_owned();
    let place = |g: &mut Game, pos: Pos| {
        let unit = g.spawn_test_unit("settler", 0, pos);
        g.apply(0, &Action::FoundCity { unit }).unwrap();
        g.city_at(pos).unwrap()
    };
    let capital = place(&mut g, (10, 10));
    let next = place(&mut g, (14, 10));
    (g, capital, next)
}

#[cfg(any())]
fn maya_ring_prices_exactly_six_without_banning_the_outside() {
    let (mut g, capital, _) = board();
    let ai = AdvancedAi::new();
    let centre = g.cities[&capital].pos;
    let inside = (4, 10);
    let outside = (3, 10);
    assert_eq!((g.wdist(centre, inside), g.wdist(centre, outside)), (6, 7));
    let before_inside = ai.settle_value(&g, 0, inside);
    let before_outside = ai.settle_value(&g, 0, outside);
    assert_eq!(AdvancedAi::native_maya_capital(&g, 0), None);
    Arc::make_mut(&mut g.observed_city_palaces).insert(capital, true);
    assert_eq!(ai.settle_value(&g, 0, inside), before_inside);
    assert_eq!(
        AdvancedAi::native_maya_ring_credit(&g, centre, inside),
        MAYA_CAPITAL_RING_CREDIT
    );
    assert_eq!(ai.settle_value(&g, 0, outside), before_outside);
    assert_eq!(AdvancedAi::native_maya_ring_credit(&g, centre, centre), 0.0);
    g.players[0].civ = "Rome".to_owned();
    assert_eq!(AdvancedAi::native_maya_capital(&g, 0), None);
}

#[cfg(any())]
fn maya_ring_follows_the_current_native_palace() {
    let (mut g, original, next) = board();
    let mut city_flags = BTreeMap::new();
    city_flags.insert(original, false);
    city_flags.insert(next, true);
    g.observed_city_palaces = Arc::new(city_flags);
    let current = AdvancedAi::native_maya_capital(&g, 0).unwrap();
    assert_eq!(current, g.cities[&next].pos);
    assert_eq!(g.wdist(current, (20, 10)), 6);
    assert_eq!(
        AdvancedAi::native_maya_ring_credit(&g, current, (20, 10)),
        MAYA_CAPITAL_RING_CREDIT
    );
    assert_eq!(
        AdvancedAi::native_maya_ring_credit(&g, current, (21, 10)),
        0.0
    );
}
