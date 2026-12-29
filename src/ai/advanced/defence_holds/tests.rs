use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

fn amphitheater() -> Item {
    Item::Building {
        building: crate::name!("amphitheater"),
    }
}

fn archer() -> Item {
    Item::Unit {
        unit: crate::name!("archer"),
    }
}

/// Our city at (10, 10) and a rival's city far off, no units on the board.
fn board() -> (Game, u32) {
    let mut g = Game::new_full(2, 40, 24, 936_811, 650, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let city = g.found_city_for(0, (10, 10), None);
    g.found_city_for(1, (32, 10), None);
    g.current = 0;
    g.turn = 60;
    (g, city)
}

#[cfg(any())]
fn defence_holds_under_fire_is_opt_in() {
    opt_in_off_in_both_controllers("defence-holds-under-fire", |ai| ai.defence_holds_under_fire);
}

/// An enemy soldier beside a city at war holds its walls against an
/// Amphitheater, not against an archer; at peace, with no soldier near, or
/// with the gene off, nothing holds.
#[cfg(any())]
fn walls_hold_against_a_civilian_build_under_fire() {
    let (mut g, city) = board();
    let mut ai = AdvancedAi::new();
    ai.enable_defence_holds_under_fire();
    assert!(
        !ai.defence_holds_under_fire(&g, 0, city, &walls(), &amphitheater()),
        "no soldier near"
    );
    g.spawn_test_unit("warrior", 1, (11, 10));
    assert!(
        !ai.city_under_fire_for_the_hold(&g, 0, city),
        "at peace, the soldier is no threat"
    );
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    assert!(
        ai.city_under_fire_for_the_hold(&g, 0, city),
        "fixture: at war, beside the city"
    );
    assert!(ai.defence_holds_under_fire(&g, 0, city, &walls(), &amphitheater()));
    assert!(
        !ai.defence_holds_under_fire(&g, 0, city, &walls(), &archer()),
        "a defender may replace the walls"
    );
    assert!(
        !ai.defence_holds_under_fire(&g, 0, city, &amphitheater(), &walls()),
        "only a defensive commitment holds"
    );
    assert!(
        !AdvancedAi::new().defence_holds_under_fire(&g, 0, city, &walls(), &amphitheater()),
        "gene off"
    );
}

/// A damaged city holds without a visible soldier.
#[cfg(any())]
fn a_damaged_city_holds() {
    let (mut g, city) = board();
    let mut ai = AdvancedAi::new();
    ai.enable_defence_holds_under_fire();
    g.cities.get_mut(&city).unwrap().hp = 150;
    assert!(ai.defence_holds_under_fire(&g, 0, city, &walls(), &amphitheater()));
}

/// On planning seats, an economic district repair (e.g. a pillaged Campus)
/// cannot displace a land defender on a damaged city (stopping same-frame
/// ping-pong with `redirect_unsafe_city_queue_for_defense`), while a ruined
/// City Center repair and an Encampment repair still can, and frozen rivals
/// stay bit-identical.
#[cfg(any())]
fn planning_defender_holds_against_economic_repair_but_yields_to_center_or_encampment_repair() {
    let (mut g, city) = board();
    g.cities.get_mut(&city).unwrap().hp = 176;
    let campus_pos = (11, 10);
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.map.tiles.get_mut(&campus_pos).unwrap().owner_city = Some(city);
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    let camp_pos = (9, 10);
    g.map.tiles.get_mut(&camp_pos).unwrap().district = Some(crate::name!("encampment"));
    g.map.tiles.get_mut(&camp_pos).unwrap().owner_city = Some(city);
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("encampment"), camp_pos);

    let econ_repair = Item::Repair {
        repair: crate::name!("district"),
        pos: campus_pos,
    };
    let camp_repair = Item::Repair {
        repair: crate::name!("district"),
        pos: camp_pos,
    };
    let center_repair = Item::Repair {
        repair: crate::name!("district"),
        pos: g.cities[&city].pos,
    };

    let mut live = AdvancedAi::targeting(VictoryTarget::Science);
    live.enable_defence_holds_under_fire();
    assert!(
        live.defence_holds_under_fire(&g, 0, city, &archer(), &econ_repair),
        "planning seat must hold a defender against an economic district repair under fire"
    );
    assert!(
        !live.defence_holds_under_fire(&g, 0, city, &archer(), &center_repair),
        "a ruined City Center repair may still displace a defender"
    );
    assert!(
        !live.defence_holds_under_fire(&g, 0, city, &archer(), &camp_repair),
        "a fortified Encampment repair may still displace a defender"
    );

    let mut frozen = live;
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.defence_holds_under_fire(&g, 0, city, &archer(), &econ_repair),
        "frozen rival chair preserves pre-fix repair displacement"
    );
}

#[cfg(any())]
fn active_frontier_and_border_wall_claims_hold_against_civilian_displacement() {
    let (mut g, capital) = board();
    let frontier = g.found_city_for(0, (16, 10), None);
    g.record_contact(0, 1);
    g.players[0].techs.insert(crate::name!("masonry"));
    for pos in [(17, 10), (18, 10), (17, 11), (18, 11)] {
        g.spawn_test_unit("swordsman", 1, pos);
    }
    g.board_written();

    let mut ai = AdvancedAi::new();
    ai.enable_defence_holds_under_fire();
    ai.enable_frontier_walls_before_the_surprise();
    ai.remember_frontier_watch_sightings(&g, 0);
    assert!(
        ai.frontier_walls_threat(&g, 0, frontier).is_some(),
        "fixture: stronger peaceful rival spotted near frontier city"
    );
    assert!(
        ai.defence_holds_under_fire(&g, 0, frontier, &walls(), &amphitheater()),
        "active frontier-walls claim holds Walls against civilian builds at peace"
    );
    assert!(
        !ai.defence_holds_under_fire(&g, 0, frontier, &walls(), &archer()),
        "defensive unit may still replace Walls if needed"
    );
    assert!(
        !ai.defence_holds_under_fire(&g, 0, capital, &walls(), &amphitheater()),
        "unthreatened capital without frontier claim is not held"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.defence_holds_under_fire(&g, 0, frontier, &walls(), &amphitheater()),
        "frozen rival chair preserves legacy displacement"
    );
}
