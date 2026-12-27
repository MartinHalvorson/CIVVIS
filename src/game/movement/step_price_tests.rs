//! What one step costs, against the costs the live games charged. The counts
//! are in `docs/FIDELITY.md`, "What a step costs".

use super::flood_tests::plain;
use super::*;

const FROM: Pos = (8, 7);
const TO: Pos = (9, 7);

/// The step from `FROM` to `TO` priced by all three routes: the general one,
/// the flood's and the single step's. They must agree.
fn price(game: &Game, uid: u32) -> f64 {
    let unit = &game.units[&uid];
    let tables = movement_tables(&game.rules);
    let terms = game.step_terms(unit);
    let position = game.step_on_tile(unit);
    let (from, to) = (&game.map.tiles[&FROM], &game.map.tiles[&TO]);
    let general = game.price_step(unit, &terms, position(from), position(to));
    let single = game.price_single_step_lazy(unit, tables, from, to);
    let flood = game.price_step_for_flood(
        &terms,
        tables,
        position(from),
        game.map.tiles.index_of(FROM).unwrap(),
        from.road,
        from.river_edges != [false; 6],
        false,
        &mut None,
        position(to),
        game.map.tiles.index_of(TO).unwrap(),
        game.city_by_pos.slots().as_slice(),
    );
    assert_eq!(general, single, "general against single step");
    assert_eq!(general, flood, "general against flood");
    general
}

fn with_promotion(game: &mut Game, uid: u32, promotion: &str) {
    let promotions = &mut game.units.get_mut(&uid).unwrap().promotions;
    promotions.insert(Name::new(promotion));
}

fn set_road(game: &mut Game, level: u8) {
    for pos in [FROM, TO] {
        game.map.tiles.get_mut(&pos).unwrap().road = level;
    }
}

#[cfg(any())]
fn a_road_replaces_the_ground_but_an_ancient_one_is_none_over_a_river() {
    let mut game = plain();
    assert!(game.map.set_river_edge(FROM, TO, true));
    game.map.tiles.get_mut(&TO).unwrap().hills = true;
    let uid = game.spawn_test_unit("warrior", 0, FROM);
    for (level, expected) in [(0, 4.0), (1, 4.0), (2, 1.0), (3, 0.75), (4, 0.5), (5, 0.25)] {
        set_road(&mut game, level);
        assert_eq!(price(&game, uid), expected, "road level {level}");
    }
    // Who pays no river still finds no road there.
    with_promotion(&mut game, uid, "amphibious");
    for (level, expected) in [(0, 2.0), (1, 2.0), (2, 1.0)] {
        set_road(&mut game, level);
        assert_eq!(
            price(&game, uid),
            expected,
            "amphibious, road level {level}"
        );
    }
    // Along the bank it is a road like any other.
    assert!(game.map.set_river_edge(FROM, TO, false));
    set_road(&mut game, 1);
    assert_eq!(price(&game, uid), 1.0);
}

#[cfg(any())]
fn a_city_center_costs_one_and_no_river_at_its_gate() {
    for city_at in [FROM, TO] {
        let mut game = plain();
        assert!(game.map.set_river_edge(FROM, TO, true));
        let uid = game.spawn_test_unit("warrior", 0, FROM);
        assert_eq!(price(&game, uid), 3.0, "open country pays the river");
        game.found_city_for(0, city_at, None);
        assert_eq!(price(&game, uid), 1.0, "city at {city_at:?}");
        // The hill under a City Center is free, the hill beside one is not.
        game.map.tiles.get_mut(&TO).unwrap().hills = true;
        let expected = if city_at == TO { 1.0 } else { 2.0 };
        assert_eq!(price(&game, uid), expected, "hills, city at {city_at:?}");
    }
}

#[cfg(any())]
fn each_promotion_lifts_its_own_penalty_only() {
    // (promotion, feature, hills, cost)
    for (promotion, feature, hills, expected) in [
        ("alpine", None, true, 1.0),
        ("alpine", Some("forest"), false, 2.0),
        ("alpine", Some("jungle"), true, 2.0),
        ("alpine", Some("marsh"), false, 2.0),
        ("ranger", None, true, 2.0),
        ("ranger", Some("forest"), false, 1.0),
        ("ranger", Some("jungle"), true, 2.0),
        ("ranger", Some("marsh"), false, 2.0),
    ] {
        let mut game = plain();
        let tile = game.map.tiles.get_mut(&TO).unwrap();
        tile.feature = feature.map(Name::new);
        tile.hills = hills;
        let uid = game.spawn_test_unit("scout", 0, FROM);
        with_promotion(&mut game, uid, promotion);
        let ground = format!("{promotion} on {feature:?}, hills {hills}");
        assert_eq!(price(&game, uid), expected, "{ground}");
        // The river is not terrain.
        assert!(game.map.set_river_edge(FROM, TO, true));
        assert_eq!(price(&game, uid), expected + 2.0, "{ground}, river");
        // A promoted unit gets the whole benefit of a good road.
        set_road(&mut game, 4);
        assert_eq!(price(&game, uid), 0.5, "{ground}, road");
    }
}

#[cfg(any())]
fn missionary_zeal_lifts_the_ground_and_not_the_river() {
    let mut game = plain();
    let tile = game.map.tiles.get_mut(&TO).unwrap();
    tile.feature = Some(crate::name!("forest"));
    tile.hills = true;
    let uid = game.spawn_test_unit("missionary", 0, FROM);
    assert_eq!(price(&game, uid), 3.0);
    game.players[0].religion = Some("Zeal".into());
    game.players[0].religion_beliefs = vec![crate::name!("missionary_zeal")];
    game.units.get_mut(&uid).unwrap().religion = Some("Zeal".into());
    assert_eq!(price(&game, uid), 1.0);
    assert!(game.map.set_river_edge(FROM, TO, true));
    assert_eq!(price(&game, uid), 3.0);
}
