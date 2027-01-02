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
    let general = game
        .step_from(tables, position(from))
        .price_to(&terms, position(to));
    let mut source = game.step_from(tables, position(from));
    let single = source.price_uncached(unit, position(to));
    let flood = game.step_from(tables, position(from)).price_indexed(
        &terms,
        game.map.tiles.index_of(FROM).unwrap(),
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
fn mixed_routes_and_the_golden_gate_still_need_a_road_at_both_ends() {
    for bridge in [FROM, TO] {
        let mut game = plain();
        let uid = game.spawn_test_unit("warrior", 0, FROM);
        game.map.tiles.get_mut(&TO).unwrap().hills = true;
        game.map.tiles.get_mut(&bridge).unwrap().wonder = Some(crate::name!("golden_gate_bridge"));
        for (a, b, expected) in [
            (0, 5, 2.0),
            (2, 0, 2.0),
            (2, 5, 0.5),
            (4, 3, 0.5),
            (5, 5, 0.25),
        ] {
            game.map.tiles.get_mut(&FROM).unwrap().road = a;
            game.map.tiles.get_mut(&TO).unwrap().road = b;
            assert_eq!(price(&game, uid), expected);
            assert_eq!(game.battle_step_costs(uid)(FROM, TO), Some(expected));
            let walk = game.battle_walk(uid).unwrap();
            let index = |p| game.map.tiles.index_of(p).unwrap();
            let to = walk.onto(index(TO)).unwrap();
            assert_eq!(walk.price_in(4, index(FROM), &to), (expected * 4.0) as u32);
        }
        assert!(game.map.set_river_edge(FROM, TO, true));
        game.map.tiles.get_mut(&TO).unwrap().road = 1;
        assert_eq!(price(&game, uid), 4.0);
    }
}

#[test]
fn a_flood_can_reuse_the_origin_facility_but_each_landing_is_its_own() {
    let mut game = plain();
    let uid = game.spawn_test_unit("warrior", 0, FROM);
    let open = (7, 7);
    for pos in [TO, open] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    game.map.tiles.get_mut(&TO).unwrap().district = Some(crate::name!("harbor"));
    assert_eq!(price(&game, uid), 3.0);
    game.map.tiles.get_mut(&FROM).unwrap().district = Some(crate::name!("campus"));
    assert_eq!(price(&game, uid), 1.0);

    let unit = &game.units[&uid];
    let terms = game.step_terms(unit);
    let index = |p| game.map.tiles.index_of(p).unwrap();
    let position = game.step_on_tile(unit);
    let mut from = game.step_from(game.movement_tables(), position(&game.map.tiles[&FROM]));
    for (p, expected) in [(TO, 1.0), (open, 3.0), (TO, 1.0)] {
        let at = position(&game.map.tiles[&p]);
        let cost = from.price_indexed(
            &terms,
            index(FROM),
            at,
            index(p),
            game.city_by_pos.slots().as_slice(),
        );
        assert_eq!(cost, expected);
    }
}

#[test]
fn a_host_observation_overrides_the_shore_at_just_one_end() {
    let mut game = plain();
    let uid = game.spawn_test_unit("warrior", 0, FROM);
    game.map.tiles.get_mut(&TO).unwrap().terrain = crate::name!("coast");
    for (observed, expected) in [
        (None, 3.0),
        (Some((TO, false)), 1.0),
        (Some((FROM, true)), 1.0),
        (Some(((7, 7), true)), 3.0),
    ] {
        game.units.get_mut(&uid).unwrap().host_embarked = observed;
        assert_eq!(price(&game, uid), expected);
        assert_eq!(game.unit_step_cost(uid, FROM, TO), expected);
    }
}

#[test]
fn a_quote_by_position_and_a_flood_can_share_an_origin_in_either_order() {
    let mut game = plain();
    let city = game.place_city(0, (6, 7), None);
    let uid = game.spawn_test_unit("warrior", 0, FROM);
    for p in [FROM, TO] {
        game.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("coast");
    }
    // The host reports a unit on foot on owned water. The indexed check
    // uses embarkation to decide whether to look up the facility.
    game.map.tiles.get_mut(&FROM).unwrap().owner_city = Some(city);
    game.units.get_mut(&uid).unwrap().host_embarked = Some((FROM, false));

    let unit = &game.units[&uid];
    let terms = game.step_terms(unit);
    let position = game.step_on_tile(unit);
    let origin = || game.step_from(game.movement_tables(), position(&game.map.tiles[&FROM]));
    let dest = position(&game.map.tiles[&TO]);
    let index = |p| game.map.tiles.index_of(p).unwrap();
    let indexed = |at: &mut StepOrigin<'_>| {
        at.price_indexed(
            &terms,
            index(FROM),
            dest,
            index(TO),
            game.city_by_pos.slots().as_slice(),
        )
    };
    let mut a = origin();
    let mut b = origin();
    let direct = a.price_to(&terms, dest);
    let flood = indexed(&mut b);
    assert_eq!(direct, 1.0);
    assert_eq!(indexed(&mut a), flood);
    assert_eq!(b.price_to(&terms, dest), direct);
}
