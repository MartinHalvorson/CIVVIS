use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[test]
fn liberation_prices_favor_suzerainty_and_grievances_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("liberation-prices-favor-suzerainty-and-grievances", |ai| {
        ai.liberation_prices_favor_suzerainty_and_grievances
    });
}

#[test]
fn liberating_high_tier_city_state_and_doomed_city_pays_favor_and_suzerain_bonus() {
    let mut g = Game::new_full(2, 24, 16, 7301, 200, 0, false);
    g.victory_conditions.diplomatic = true;

    let cs_id = g.players.len();
    let mut cs = g.players[1].clone();
    cs.id = cs_id;
    cs.is_minor = true;
    cs.is_barbarian = false;
    cs.alive = false;
    cs.civ = "Geneva".to_string();
    g.players.push(cs);

    let pos = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("settler");
    let cid = g.found_city_for(0, pos, None);
    g.cities.get_mut(&cid).unwrap().original_owner = cs_id;
    g.cities.get_mut(&cid).unwrap().is_capital = false;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.liberation_capture_bonus(&g, 0, cid, GrandStrategy::Science, 12, -12.0, 4.0),
        0.0
    );

    ai.enable_liberation_prices_favor_suzerainty_and_grievances();
    let bonus = ai.liberation_capture_bonus(&g, 0, cid, GrandStrategy::Science, 12, -12.0, 4.0);
    assert!(
        bonus > 300.0,
        "liberating Geneva under heavy loyalty pressure must score Favor + Suzerainty + loyalty relief, got {bonus}"
    );

    // Original major capital on Domination must stay 0.0 so Domination keeps it.
    g.cities.get_mut(&cid).unwrap().original_owner = 1;
    g.cities.get_mut(&cid).unwrap().is_capital = true;
    assert_eq!(
        ai.liberation_capture_bonus(&g, 0, cid, GrandStrategy::Conquest, 12, -12.0, 4.0),
        0.0
    );

    // Frozen/legacy parity: must read 0.0.
    g.cities.get_mut(&cid).unwrap().original_owner = cs_id;
    g.cities.get_mut(&cid).unwrap().is_capital = false;
    ai.rival_rules_frozen = true;
    assert_eq!(
        ai.liberation_capture_bonus(&g, 0, cid, GrandStrategy::Science, 12, -12.0, 4.0),
        0.0
    );
}
