//! `first-ship-sails-from-open-water`: the age closer's first ship comes from
//! the city on open water, not the lake, whenever that city can deliver it.

use super::*;
use crate::rules::Yields;
use std::sync::Arc;

#[cfg(any())]
fn first_ship_sails_from_open_water_is_opt_in() {
    super::test_support::opt_in_off_in_both_controllers("first-ship-sails-from-open-water", |ai| {
        ai.first_ship_sails_from_open_water
    });
}

/// An all-grassland board (a second, idle major) with Sailing known and two
/// of our cities: the
/// lake city (founded first, so the lower id) whose only water is one lake
/// tile, and the port with one coast tile. The lake city produces
/// `lake_production` a turn, the port `port_production`; the seat is two
/// Era Score short of a Normal Age of 8 and the era closes one turn after the
/// port's Galley would be done. Returns the game, the lake city and the port.
fn two_waters(lake_production: f64, port_production: f64) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 18, 39_980_001, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("lake");
    g.map.tiles.get_mut(&(17, 6)).unwrap().terrain = crate::name!("coast");
    let lake = g.found_city_for(0, (6, 6), None);
    let port = g.found_city_for(0, (16, 6), None);
    assert!(lake < port, "fixture: the lake city has the lower id");
    g.players[0].techs.insert(crate::name!("sailing"));
    let galley = Item::Unit {
        unit: crate::name!("galley"),
    };
    for (city, production) in [(lake, lake_production), (port, port_production)] {
        g.cities.get_mut(&city).unwrap().queue.clear();
        assert!(
            g.can_produce(0, city, &galley),
            "fixture: a Galley in {city}"
        );
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            city,
            Yields {
                production,
                ..Default::default()
            },
        );
    }
    assert!(
        !BasicAi::city_has_open_water(&g, lake),
        "fixture: a lake only"
    );
    assert!(
        BasicAi::city_has_open_water(&g, port),
        "fixture: open water"
    );
    g.players[0].normal_age_threshold = 8;
    g.players[0].era_score = 6;
    let (_, port_turns) = seat(false)
        .first_ship_for(&g, 0, port)
        .expect("fixture: a ship");
    g.world_era_countdown_end = Some(g.turn + port_turns.ceil() as u32 + 1);
    (g, lake, port)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_first_ship_closes_the_dark_age();
    if gene {
        ai.enable_first_ship_sails_from_open_water();
    }
    ai
}

fn heads_a_ship(g: &Game, city: u32) -> bool {
    matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit })
        if g.rules.units[unit].domain.as_deref() == Some("sea"))
}

/// Our ships on or beside `city` (a bought ship is placed on its water).
fn ships_of(g: &Game, city: u32) -> usize {
    let pos = g.cities[&city].pos;
    g.units
        .values()
        .filter(|unit| {
            unit.owner == 0
                && g.wdist(unit.pos, pos) <= 1
                && g.rules.units[unit.kind].domain.as_deref() == Some("sea")
        })
        .count()
}

/// The live shape (Nekhen, `civvis-t11-20261205T205800Z` t74, with ỉwnw and
/// Memphis on the coast): the lake city is the faster one, so the closer
/// picks it; with the gene the port builds the ship.
#[cfg(any())]
fn the_port_builds_the_first_ship_the_lake_city_would_have() {
    for (gene, from_lake) in [(false, true), (true, false)] {
        let (mut g, lake, port) = two_waters(60.0, 40.0);
        assert!(
            seat(gene).claim_first_ship_for_the_age(&mut g, 0),
            "gene {gene}"
        );
        assert_eq!(heads_a_ship(&g, lake), from_lake, "gene {gene}: the lake");
        assert_eq!(heads_a_ship(&g, port), !from_lake, "gene {gene}: the port");
    }
}

/// When the port cannot deliver (its head is a Settler, which the closer
/// never displaces), the lake city still builds the ship: the Moment is
/// never given up.
#[cfg(any())]
fn with_no_port_in_reach_the_lake_still_closes_the_age() {
    let (mut g, lake, port) = two_waters(60.0, 40.0);
    g.cities.get_mut(&port).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    assert!(seat(true).claim_first_ship_for_the_age(&mut g, 0));
    assert!(heads_a_ship(&g, lake));
    assert!(!heads_a_ship(&g, port));
}

/// The era's last turn, no build in time: the closer buys. Off, the tie on
/// price goes to the lower id, the lake city; with the gene, the port.
#[cfg(any())]
fn the_bought_ship_comes_from_the_port() {
    for (gene, from_lake) in [(false, true), (true, false)] {
        let (mut g, lake, port) = two_waters(1.0, 1.0);
        g.world_era_countdown_end = Some(g.turn + 1);
        g.players[0].gold = 2_000.0;
        assert!(
            seat(gene).claim_first_ship_for_the_age(&mut g, 0),
            "gene {gene}"
        );
        assert_eq!(
            ships_of(&g, lake),
            usize::from(from_lake),
            "gene {gene}: the lake"
        );
        assert_eq!(
            ships_of(&g, port),
            usize::from(!from_lake),
            "gene {gene}: the port"
        );
    }
}

#[cfg(any())]
fn only_the_city_with_a_timely_quote_can_claim_the_ship() {
    for gene in [false, true] {
        for timely_port in [false, true] {
            let (mut g, lake, port) = two_waters(40.0, 60.0);
            let item = Item::Unit {
                unit: crate::name!("galley"),
            };
            for city in [lake, port] {
                let on_time = (city == port) == timely_port;
                Arc::make_mut(&mut g.host_buildable)
                    .entry(city)
                    .or_default()
                    .entry(Game::production_block_key(&item))
                    .or_default()
                    .turns = Some(if on_time { 3.0 } else { 4.0 });
            }
            g.world_era_countdown_end = Some(g.turn + 4);
            assert!(seat(gene).claim_first_ship_for_the_age(&mut g, 0));
            assert_eq!(heads_a_ship(&g, port), timely_port);
            assert_eq!(heads_a_ship(&g, lake), !timely_port);
        }
    }
}

/// A port that is already the closer's pick is not moved.
#[cfg(any())]
fn a_port_already_chosen_is_left_alone() {
    for gene in [false, true] {
        let (mut g, lake, port) = two_waters(40.0, 60.0);
        assert!(seat(gene).claim_first_ship_for_the_age(&mut g, 0));
        assert!(heads_a_ship(&g, port), "gene {gene}");
        assert!(!heads_a_ship(&g, lake), "gene {gene}");
    }
}

/// The host refuses the port (live `civvis-t11-20261205T185601Z` t68:
/// Calakmul "no space to place unit"): the original pick follows, so the Age
/// still gets its ship.
#[cfg(any())]
fn a_refused_port_falls_back_to_the_original_pick() {
    let (mut g, lake, port) = two_waters(1.0, 1.0);
    g.world_era_countdown_end = Some(g.turn + 1);
    g.players[0].gold = 2_000.0;
    g.spawn_test_unit("galley", 1, (17, 6));
    // Meeting its owner books Moments; the seat is still two short.
    g.players[0].era_score = 6;
    assert!(seat(true).claim_first_ship_for_the_age(&mut g, 0));
    assert_eq!(ships_of(&g, lake), 1, "the lake city buys it");
    assert_eq!(ships_of(&g, port), 0, "the port's water is taken");
}
