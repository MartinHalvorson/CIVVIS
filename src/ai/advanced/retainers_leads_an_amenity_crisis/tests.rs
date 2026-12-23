use super::{AdvancedAi, RETAINERS_REPAIR_CITIES};
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Game;
use crate::name::Name;
use crate::Pos;
use std::sync::Arc;

const TAG: &str = "retainers-leads-an-amenity-crisis";

/// Four cities of seat 0 with Civil Service known, at least four tiles
/// apart, no unit on the map, and Retainers slotted when `slotted`.
fn empire(slotted: bool) -> (Game, Vec<u32>) {
    let mut g = Game::new_full(2, 32, 20, 91_783, 250, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .expect("seat 0 begins with a Settler");
    let capital_pos = g.units[&settler].pos;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let mut cities = vec![g.found_city_for(0, capital_pos, None)];
    let land: Vec<Pos> = g
        .map
        .tiles
        .values()
        .filter(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        .map(|tile| tile.pos)
        .collect();
    for pos in land {
        if cities.len() == 4 {
            break;
        }
        let clear = g
            .cities
            .values()
            .all(|city| g.wdist(city.pos, pos) >= 4 && g.wdist(city.pos, pos) <= 9);
        if clear && g.map.tiles[&pos].owner_city.is_none() {
            cities.push(g.found_city_for(0, pos, None));
        }
    }
    assert_eq!(cities.len(), 4, "fixture: four city sites");
    g.players[0].civics.extend(
        [
            "code_of_laws",
            "craftsmanship",
            "early_empire",
            "civil_service",
        ]
        .into_iter()
        .map(Name::new),
    );
    if slotted {
        g.players[0].policies.insert(Name::new("retainers"));
    }
    (g, cities)
}

/// Pushes `city` to an Amenity surplus of `surplus`, as the host reads it:
/// after its garrison, and with Retainers' +1 when the card is slotted.
fn set_surplus(g: &mut Game, city: u32, surplus: i64) {
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).remove(&city);
    let base = g.city_amenity_surplus(&g.cities[&city]);
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(city, surplus - base);
}

fn garrison(g: &mut Game, city: u32) {
    let pos = g.cities[&city].pos;
    g.spawn_test_unit("warrior", 0, pos);
}

/// A Warrior two tiles from `city`, on land no city stands on.
fn soldier_near(g: &mut Game, city: u32) {
    let home = g.cities[&city].pos;
    let post = g
        .map
        .tiles
        .values()
        .filter(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        .map(|tile| tile.pos)
        .filter(|pos| g.wdist(*pos, home) == 2 && g.cities.values().all(|c| c.pos != *pos))
        .min()
        .expect("fixture: land two tiles from the city");
    g.spawn_test_unit("warrior", 0, post);
}

fn ai(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if on {
        ai.enable_retainers_leads_an_amenity_crisis();
    }
    ai
}

fn portfolio() -> Vec<&'static str> {
    vec![
        "future_victory_domination",
        "lightning_warfare",
        "total_war",
    ]
}

#[cfg(any())]
fn the_gene_ships_off() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.retainers_leads_an_amenity_crisis);
}

#[cfg(any())]
fn the_repair_bar_is_three_cities() {
    assert_eq!(RETAINERS_REPAIR_CITIES, 3);
}

/// Three garrisoned cities short: Retainers leads the conquest list. Off,
/// the list is the plan's own.
#[cfg(any())]
fn three_garrisoned_short_cities_put_retainers_first() {
    let (mut g, cities) = empire(false);
    for city in &cities[..3] {
        garrison(&mut g, *city);
        set_surplus(&mut g, *city, -1);
    }
    set_surplus(&mut g, cities[3], 2);
    assert_eq!(ai(true).retainers_repairs(&g, 0, true), 3);
    let mut desired = portfolio();
    ai(true).retainers_lead_the_crisis(&g, 0, true, &mut desired);
    assert_eq!(desired[0], "retainers");
    assert_eq!(desired.len(), portfolio().len() + 1);
    let mut off = portfolio();
    ai(false).retainers_lead_the_crisis(&g, 0, true, &mut off);
    assert_eq!(off, portfolio());
    assert_eq!(ai(false).retainers_repairs(&g, 0, true), 0);
}

/// Two repairs are under the bar; a short city with no soldier is no repair
/// at war, where the garrison walk does not run.
#[cfg(any())]
fn two_repairs_leave_the_portfolio_alone() {
    let (mut g, cities) = empire(false);
    for city in &cities[..2] {
        garrison(&mut g, *city);
        set_surplus(&mut g, *city, -2);
    }
    set_surplus(&mut g, cities[2], -1);
    soldier_near(&mut g, cities[2]);
    garrison(&mut g, cities[3]);
    set_surplus(&mut g, cities[3], 1);
    assert_eq!(ai(true).retainers_repairs(&g, 0, true), 2);
    let mut desired = portfolio();
    ai(true).retainers_lead_the_crisis(&g, 0, true, &mut desired);
    assert_eq!(desired, portfolio());
    // At peace the soldier two tiles out would walk in: three repairs.
    assert_eq!(ai(true).retainers_repairs(&g, 0, false), 3);
    let mut peace = portfolio();
    ai(true).retainers_lead_the_crisis(&g, 0, false, &mut peace);
    assert_eq!(peace[0], "retainers");
}

/// With the card slotted, a garrisoned city at 0 would be short without it:
/// the card keeps its lead the turn after its repair.
#[cfg(any())]
fn a_slotted_card_counts_the_cities_it_holds_at_zero() {
    for slotted in [false, true] {
        let (mut g, cities) = empire(slotted);
        for city in &cities[..3] {
            garrison(&mut g, *city);
            set_surplus(&mut g, *city, 0);
        }
        set_surplus(&mut g, cities[3], 1);
        let expected = if slotted { 3 } else { 0 };
        assert_eq!(
            ai(true).retainers_repairs(&g, 0, true),
            expected,
            "slotted {slotted}"
        );
    }
}

/// The card goes behind the loyalty cards and the upkeep emergency's pair,
/// and a copy further down the list is moved, not doubled.
#[cfg(any())]
fn retainers_follows_the_loyalty_and_emergency_cards() {
    let (mut g, cities) = empire(false);
    for city in &cities[..3] {
        garrison(&mut g, *city);
        set_surplus(&mut g, *city, -3);
    }
    let mut emergency = vec![
        "levee_en_masse",
        "conscription",
        "limitanei",
        "total_war",
        "retainers",
    ];
    ai(true).retainers_lead_the_crisis(&g, 0, true, &mut emergency);
    assert_eq!(
        emergency,
        vec![
            "levee_en_masse",
            "conscription",
            "limitanei",
            "retainers",
            "total_war"
        ]
    );
    let mut loyalty = vec!["praetorium", "rationalism", "total_war"];
    ai(true).retainers_lead_the_crisis(&g, 0, true, &mut loyalty);
    assert_eq!(
        loyalty,
        vec!["praetorium", "retainers", "rationalism", "total_war"]
    );
}
