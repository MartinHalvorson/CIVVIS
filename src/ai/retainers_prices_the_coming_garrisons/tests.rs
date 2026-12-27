use super::*;
use crate::ai::{revise_policy_deck, revise_policy_deck_with_bonus, PolicyDeck};
use crate::game::Action;
use std::sync::Arc;

/// One founded capital under Chiefdom with Civil Service known, its Amenities
/// pushed to `surplus`, and a Warrior three tiles out, no other unit.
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
    g.players[0].government = Some("chiefdom".to_string());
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

fn armed(on: bool) -> BasicAi {
    let mut ai = BasicAi::new();
    ai.enable_retainers_garrison_the_short_cities();
    if on {
        ai.enable_retainers_prices_the_coming_garrisons();
    }
    ai
}

fn live_weights() -> Weights {
    Weights {
        policy_deck: PolicyDeck::Live,
        ..Weights::default()
    }
}

fn bonus(ai: &BasicAi, g: &Game) -> Option<(Name, f64)> {
    ai.retainers_coming_garrison_bonus(g, 0, &live_weights(), false, false)
}

#[cfg(any())]
fn the_gene_is_opt_in() {
    assert!(!BasicAi::new().retainers_prices_the_coming_garrisons);
    let (g, _, _) = short_capital(-1);
    assert_eq!(bonus(&armed(false), &g), None);
    // Without the garrison walk there is no coming garrison to price.
    let mut walkless = BasicAi::new();
    walkless.enable_retainers_prices_the_coming_garrisons();
    assert_eq!(bonus(&walkless, &g), None);
}

#[cfg(any())]
fn a_short_city_draws_the_soldier_in_range() {
    let (g, cid, warrior) = short_capital(-1);
    assert_eq!(
        BasicAi::coming_retainers_garrisons(&g, 0),
        vec![(warrior, cid)]
    );
    // A city that is not short draws nobody.
    let (content, _, _) = short_capital(0);
    assert!(BasicAi::coming_retainers_garrisons(&content, 0).is_empty());
}

#[cfg(any())]
fn the_coming_garrison_raises_retainers_score() {
    let (g, _, _) = short_capital(-1);
    assert!(g.available_policies(0).contains(&Name::new(RETAINERS)));
    let (card, gain) = bonus(&armed(true), &g).expect("the short capital is priced");
    assert_eq!(card, Name::new(RETAINERS));
    assert!(gain > 0.0, "gain {gain}");
}

#[cfg(any())]
fn a_soldier_out_of_reach_or_already_home_prices_nothing() {
    let (mut g, cid, warrior) = short_capital(-1);
    let home = g.cities[&cid].pos;
    let far = g
        .map
        .tiles
        .values()
        .filter(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        .map(|tile| tile.pos)
        .find(|pos| g.wdist(*pos, home) > RETAINERS_GARRISON_RANGE)
        .expect("fixture: land beyond the walk");
    g.relocate(warrior, far);
    assert_eq!(bonus(&armed(true), &g), None);
    // A soldier already in the city is the real board's own garrison.
    g.relocate(warrior, home);
    assert_eq!(bonus(&armed(true), &g), None);
}

#[cfg(any())]
fn war_with_a_major_prices_nothing() {
    let (mut g, _, _) = short_capital(-1);
    assert!(bonus(&armed(true), &g).is_some());
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    assert!(
        bonus(&armed(true), &g).is_some(),
        "meeting alone keeps the peace"
    );
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    assert_eq!(bonus(&armed(true), &g), None);
}

#[cfg(any())]
fn the_review_slots_retainers_for_the_coming_garrison() {
    let (g, _, _) = short_capital(-1);
    let ai = armed(true);
    let weights = live_weights();
    let retainers = Name::new(RETAINERS);

    let mut stock = g.clone();
    revise_policy_deck(&mut stock, 0, &weights, None, false, false, true);
    let mut priced = g.clone();
    revise_policy_deck_with_bonus(
        &mut priced,
        0,
        &weights,
        None,
        false,
        false,
        true,
        &|board| ai.retainers_coming_garrison_bonus(board, 0, &weights, false, false),
    );
    assert!(
        !stock.players[0].policies.contains(&retainers),
        "fixture: the plain review passes Retainers over: {:?}",
        stock.players[0].policies
    );
    assert!(
        priced.players[0].policies.contains(&retainers),
        "the review prices the garrison it will draw: {:?}",
        priced.players[0].policies
    );
}
