use super::*;
use crate::game::Action;
use std::sync::Arc;

/// One founded capital, a Warrior three tiles out, no other unit; the
/// capital's Amenities pushed to `surplus`.
fn short_capital(surplus: i64) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_783, 250, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let cid = g.player_city_ids(0)[0];
    let home = g.cities[&cid].pos;
    let base = g.city_amenity_surplus(&g.cities[&cid]);
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, surplus - base);
    let post = g
        .map
        .tiles
        .values()
        .filter(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        .map(|tile| tile.pos)
        .filter(|pos| g.wdist(*pos, home) == 3)
        .min()
        .expect("fixture: land three tiles from the capital");
    let warrior = g.spawn_test_unit("warrior", 0, post);
    (g, cid, warrior)
}

fn armed() -> BasicAi {
    let mut ai = BasicAi::new();
    ai.enable_retainers_garrison_the_short_cities();
    ai
}

#[cfg(any())]
fn a_short_city_draws_an_idle_soldier_while_retainers_is_slotted() {
    let (mut g, cid, warrior) = short_capital(-1);
    g.players[0].policies.insert(crate::name!("retainers"));
    assert!(g.policy_effect(0, "garrison_amenity") > 0.0);
    let start = g.wdist(g.units[&warrior].pos, g.cities[&cid].pos);
    let mut ai = armed();
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), Some(true));
    assert_eq!(ai.retainers_garrison_claims.get(&cid), Some(&warrior));
    // The step routes toward the city; it never walks away from it.
    assert!(g.wdist(g.units[&warrior].pos, g.cities[&cid].pos) <= start);
}

#[cfg(any())]
fn no_retainers_or_no_shortfall_leaves_the_unit_alone() {
    // Without the card the step stands aside.
    let (mut g, _cid, warrior) = short_capital(-1);
    let mut ai = armed();
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), None);

    // A city at zero does not start a claim.
    let (mut g, _cid, warrior) = short_capital(0);
    g.players[0].policies.insert(crate::name!("retainers"));
    let mut ai = armed();
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), None);

    // Off, nothing moves.
    let (mut g, _cid, warrior) = short_capital(-1);
    g.players[0].policies.insert(crate::name!("retainers"));
    let mut ai = BasicAi::new();
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), None);
}

#[cfg(any())]
fn the_garrison_holds_the_city_it_made_content() {
    let (mut g, cid, warrior) = short_capital(-1);
    g.players[0].policies.insert(crate::name!("retainers"));
    let home = g.cities[&cid].pos;
    g.units.get_mut(&warrior).unwrap().pos = home;
    let mut ai = armed();
    ai.retainers_garrison_claims.insert(cid, warrior);
    // The garrison's own Amenity brings the city to zero: the claim holds.
    let base = g.city_amenity_surplus(&g.cities[&cid]);
    let adjust = g.observed_city_amenity_adjustments[&cid];
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, adjust - base);
    assert_eq!(g.city_amenity_surplus(&g.cities[&cid]), 0);
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), Some(false));
    assert_eq!(ai.retainers_garrison_claims.get(&cid), Some(&warrior));
}

/// `bleeding-city-garrisons-for-limitanei`: the capital of `short_capital`
/// at `loyalty`, losing `rate` a turn, with Early Empire (Limitanei) met.
fn bleeding_capital(loyalty: f64, rate: f64) -> (Game, u32, u32) {
    let (mut g, cid, warrior) = short_capital(0);
    g.players[0].civics.insert(crate::name!("early_empire"));
    g.cities.get_mut(&cid).unwrap().loyalty = loyalty;
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_city_loyalty_per_turn).insert(cid, rate);
    (g, cid, warrior)
}

fn loyalty_armed() -> BasicAi {
    let mut ai = BasicAi::new();
    ai.enable_bleeding_city_garrisons_for_limitanei();
    ai
}

/// Pest, civvis-t11-20261206T073307Z t59: 53 Loyalty at -2.8 a turn under
/// Magnus, no soldier inside, Limitanei available and never slotted; it
/// flipped at t73. The gene walks an idle soldier in; off, nothing moves.
#[cfg(any())]
fn a_bleeding_city_draws_an_idle_soldier() {
    let (mut g, cid, warrior) = bleeding_capital(53.0, -2.8);
    assert!(g.available_policies(0).contains(&crate::name!("limitanei")));
    let mut off = BasicAi::new();
    assert_eq!(
        off.retainers_garrison_step(&mut g.clone(), 0, warrior),
        None
    );
    assert!(off.bleeding_city_ids(&g, 0).is_empty());

    let start = g.wdist(g.units[&warrior].pos, g.cities[&cid].pos);
    let mut ai = loyalty_armed();
    assert_eq!(ai.bleeding_city_ids(&g, 0), vec![cid]);
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), Some(true));
    assert_eq!(ai.retainers_garrison_claims.get(&cid), Some(&warrior));
    assert!(g.wdist(g.units[&warrior].pos, g.cities[&cid].pos) <= start);
}

#[cfg(any())]
fn a_steady_or_distant_decline_draws_no_soldier() {
    // Rising: no claim.
    let (mut g, _, warrior) = bleeding_capital(53.0, 2.0);
    assert_eq!(
        loyalty_armed().retainers_garrison_step(&mut g, 0, warrior),
        None
    );
    // 90 Loyalty at -1 is 90 turns of runway, past the 25-turn horizon.
    let (mut g, _, warrior) = bleeding_capital(90.0, -1.0);
    assert_eq!(
        loyalty_armed().retainers_garrison_step(&mut g, 0, warrior),
        None
    );
    // No garrison card unlocked: the walk would pay nothing.
    let (mut g, _, warrior) = bleeding_capital(53.0, -2.8);
    g.players[0].civics.remove(&crate::name!("early_empire"));
    assert_eq!(
        loyalty_armed().retainers_garrison_step(&mut g, 0, warrior),
        None
    );
}

#[cfg(any())]
fn the_loyalty_garrison_stays_until_the_city_is_full_again() {
    let (mut g, cid, warrior) = bleeding_capital(53.0, -2.8);
    let home = g.cities[&cid].pos;
    g.units.get_mut(&warrior).unwrap().pos = home;
    let mut ai = loyalty_armed();
    ai.retainers_garrison_claims.insert(cid, warrior);
    // The garrison turned the rate; the city is still short of full.
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_city_loyalty_per_turn).insert(cid, 1.5);
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), Some(false));
    assert_eq!(ai.retainers_garrison_claims.get(&cid), Some(&warrior));
    // Full and steady: released.
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    assert_eq!(ai.retainers_garrison_step(&mut g, 0, warrior), None);
    assert!(ai.retainers_garrison_claims.is_empty());
}
