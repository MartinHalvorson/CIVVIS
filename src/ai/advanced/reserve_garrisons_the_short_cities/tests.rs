use super::super::objective_board::{ObjectiveKey, TaskForce};
use super::*;
use crate::game::Action;
use std::sync::Arc;

#[cfg(any())]
fn reserve_garrisons_the_short_cities_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "reserve-garrisons-the-short-cities",
        |ai| ai.reserve_garrisons_the_short_cities,
    );
}

/// One founded capital `surplus` Amenities from Content, a Warrior three
/// tiles out, no other unit, Retainers slotted.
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
    g.players[0].policies.insert(crate::name!("retainers"));
    assert!(g.policy_effect(0, "garrison_amenity") > 0.0);
    (g, cid, warrior)
}

/// The Retainers walk under it, and this gene when `gene`.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_retainers_garrison_the_short_cities();
    if gene {
        ai.enable_reserve_garrisons_the_short_cities();
    }
    ai
}

/// Put `uid` alone in force 7 of `domain`, keyed `key`, and return the
/// group the unit mover reads.
fn enlist(
    ai: &mut AdvancedAi,
    g: &Game,
    uid: u32,
    key: ObjectiveKey,
    domain: ForceDomain,
) -> ForceGroup {
    let pos = g.units[&uid].pos;
    ai.objective_board_state.forces.push(TaskForce {
        id: 7,
        objective_key: key,
        domain,
        units: vec![uid],
        rally: pos,
        doctrine_state: ForcePosture::Hold,
        aimed_at: pos,
        formed: g.turn,
    });
    ForceGroup {
        id: 7,
        domain,
        units: vec![uid],
        anchor: pos,
        objective: pos,
        focus_target: None,
        posture: ForcePosture::Hold,
        readiness: 0.0,
        local_strength_ratio: 3.0,
    }
}

/// A reserve soldier walks to the short city and claims it; off, it is left
/// to the group's hold.
#[cfg(any())]
fn a_reserve_soldier_walks_to_the_short_city() {
    let (g0, cid, warrior) = short_capital(-1);
    let start = g0.wdist(g0.units[&warrior].pos, g0.cities[&cid].pos);

    let mut g = g0.clone();
    let mut ai = seat(true);
    let group = enlist(
        &mut ai,
        &g,
        warrior,
        ObjectiveKey::Reserve,
        ForceDomain::Land,
    );
    let plan = ai.assess(&g, 0);
    assert_eq!(
        plan.threatened_city, None,
        "fixture: nothing threatens the capital"
    );
    assert_eq!(
        ai.reserve_garrison_step(&mut g, 0, warrior, &plan, Some(&group)),
        Some(true)
    );
    assert_eq!(ai.base.retainers_garrison_claims.get(&cid), Some(&warrior));
    assert!(g.wdist(g.units[&warrior].pos, g.cities[&cid].pos) < start);

    let mut g = g0.clone();
    let mut off = seat(false);
    let group = enlist(
        &mut off,
        &g,
        warrior,
        ObjectiveKey::Reserve,
        ForceDomain::Land,
    );
    let plan = off.assess(&g, 0);
    assert_eq!(
        off.reserve_garrison_step(&mut g, 0, warrior, &plan, Some(&group)),
        None
    );
    assert!(off.base.retainers_garrison_claims.is_empty());
    assert_eq!(g.units[&warrior].pos, g0.units[&warrior].pos);
}

/// Inside the city it made Content, the soldier stays: the claim holds at
/// zero, so the next turn's reserve hold does not walk it out.
#[cfg(any())]
fn the_garrison_stays_in_the_city_it_made_content() {
    let (mut g, cid, warrior) = short_capital(0);
    let home = g.cities[&cid].pos;
    g.units.get_mut(&warrior).unwrap().pos = home;
    let mut ai = seat(true);
    ai.base.retainers_garrison_claims.insert(cid, warrior);
    let group = enlist(
        &mut ai,
        &g,
        warrior,
        ObjectiveKey::Reserve,
        ForceDomain::Land,
    );
    let plan = ai.assess(&g, 0);
    assert!(ai
        .reserve_garrison_step(&mut g, 0, warrior, &plan, Some(&group))
        .is_some());
    assert_eq!(g.units[&warrior].pos, home);
    assert_eq!(ai.base.retainers_garrison_claims.get(&cid), Some(&warrior));
}

/// A force with a row keeps its orders, a unit with no force is the base
/// walk's already, and without the Retainers walk under it nothing moves.
#[cfg(any())]
fn only_the_land_reserve_is_drawn() {
    let (g0, cid, warrior) = short_capital(-1);

    let mut g = g0.clone();
    let mut ai = seat(true);
    let group = enlist(
        &mut ai,
        &g,
        warrior,
        ObjectiveKey::Defend(cid),
        ForceDomain::Land,
    );
    let plan = ai.assess(&g, 0);
    assert_eq!(
        ai.reserve_garrison_step(&mut g, 0, warrior, &plan, Some(&group)),
        None,
        "a Defend row keeps its soldier"
    );
    assert_eq!(
        ai.reserve_garrison_step(&mut g, 0, warrior, &plan, None),
        None,
        "no force: peacetime_step already walks it"
    );

    let mut g = g0.clone();
    let mut ai = seat(true);
    let group = enlist(
        &mut ai,
        &g,
        warrior,
        ObjectiveKey::Reserve,
        ForceDomain::Sea,
    );
    let plan = ai.assess(&g, 0);
    assert_eq!(
        ai.reserve_garrison_step(&mut g, 0, warrior, &plan, Some(&group)),
        None,
        "a sea reserve is not drawn"
    );

    let mut g = g0.clone();
    let mut bare = AdvancedAi::new();
    bare.enable_reserve_garrisons_the_short_cities();
    let group = enlist(
        &mut bare,
        &g,
        warrior,
        ObjectiveKey::Reserve,
        ForceDomain::Land,
    );
    let plan = bare.assess(&g, 0);
    assert_eq!(
        bare.reserve_garrison_step(&mut g, 0, warrior, &plan, Some(&group)),
        None,
        "the Retainers walk is off"
    );
}

/// A threatened city takes the reserve first.
#[cfg(any())]
fn a_threatened_city_keeps_the_reserve() {
    let (mut g, cid, warrior) = short_capital(-1);
    let mut ai = seat(true);
    let group = enlist(
        &mut ai,
        &g,
        warrior,
        ObjectiveKey::Reserve,
        ForceDomain::Land,
    );
    let mut plan = ai.assess(&g, 0);
    plan.threatened_city = Some(cid);
    assert_eq!(
        ai.reserve_garrison_step(&mut g, 0, warrior, &plan, Some(&group)),
        None
    );
}
