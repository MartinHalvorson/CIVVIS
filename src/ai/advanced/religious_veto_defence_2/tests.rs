use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::sync::Arc;

fn make_inquisitor_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(3, 36, 26, 374_800, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let cap = g.found_city_for(0, (8, 8), None);
    let second = g.found_city_for(0, (14, 8), None);
    g.found_city_for(1, (26, 8), None);
    g.found_city_for(2, (26, 18), None);
    g.victory_conditions.religious = true;
    g.players[0].religion = Some("Home Faith".into());
    g.players[0].holy_city = Some(cap);
    g.players[0].counters.insert("inquisition".into(), 1);
    g.players[1].religion = Some("Foreign Faith".into());
    for cid in [cap, second] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Home Faith".into(), 1000.0);
        // Give both cities Holy Sites + Shrines so neither is a sole purchase source.
        let hs = (city.pos.0 - 1, city.pos.1);
        city.districts.insert(crate::name!("holy_site"), hs);
        city.buildings.push(crate::name!("shrine"));
        let tile = g.map.tiles.get_mut(&hs).unwrap();
        tile.owner_city = Some(cid);
        tile.district = Some(crate::name!("holy_site"));
        tile.pillaged = false;
    }
    let inq = g.spawn_test_unit("inquisitor", 0, (8, 8));
    g.units.get_mut(&inq).unwrap().religion = Some("Home Faith".into());
    g.units.get_mut(&inq).unwrap().charges = 3;
    // Place the invader inside our home borders so the Inquisitor receives its
    // +35 Friendly Territory theological combat bonus (110 vs 100 CS).
    g.map.tiles.get_mut(&(10, 8)).unwrap().owner_city = Some(cap);
    let invader = g.spawn_test_unit("missionary", 1, (10, 8));
    g.units.get_mut(&invader).unwrap().religion = Some("Foreign Faith".into());
    g.units.get_mut(&invader).unwrap().charges = 3;
    g.current = 0;
    (g, inq, invader)
}

#[cfg(any())]
fn off_by_default_and_exact_noop() {
    opt_in_off_in_both_controllers("religious-veto-defence-2", |ai| ai.religious_veto_defence_2);
    let (mut g, inq, invader) = make_inquisitor_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_religious_veto_defence();
    // Under v1 alone, idle inquisitor freezes in place when no city has >= 0.3 heresy.
    assert!(!ai.inquisitor_home_intercept_step(&mut g, 0, inq));
    assert_eq!(g.units[&inq].pos, (8, 8));
    assert!(g.units.contains_key(&invader));
}

#[cfg(any())]
fn v2_idle_inquisitor_intercepts_and_strikes_home_invader() {
    let (mut g, inq, invader) = make_inquisitor_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_religious_veto_defence_2();
    let start_hp = g.units[&invader].hp;
    let acted = ai.advanced_religious_step(&mut g, 0, inq, false);
    assert!(acted, "v2 idle inquisitor must intercept nearby invader");
    assert_ne!(
        g.units[&inq].pos,
        (8, 8),
        "inquisitor must step out to intercept"
    );
    let damaged_or_killed = g.units.get(&invader).is_none_or(|unit| unit.hp < start_hp);
    assert!(
        damaged_or_killed,
        "inquisitor should strike the missionary on arrival"
    );
}

#[cfg(any())]
fn v2_opens_source_guard_and_counterweight_to_science_lane() {
    let (mut g, inq, _) = make_inquisitor_board();
    // Remove the second city's Holy Site so cap is the sole purchase source.
    let second = g.player_city_ids(0)[1];
    g.cities.get_mut(&second).unwrap().districts.clear();
    g.cities.get_mut(&second).unwrap().buildings.clear();
    let cap = g.player_city_ids(0)[0];
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_religious_veto_defence_2();
    assert_eq!(
        ai.inquisitor_purchase_source_guard(&g, 0, inq, "Home Faith"),
        Some(g.cities[&cap].pos),
        "v2 must guard sole purchase source on Science lane"
    );

    // Clear our own faith from all cities and give rival 1/1 other major (stake >= 0.5).
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Foreign Faith".into(), 500.0);
    }
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, "Foreign Faith".into());
    assert!(
        ai.counterweight_lane_for(&g, 0),
        "v2 opens counterweight_lane_for on Science when stake >= 0.5"
    );
    assert!(
        ai.counterweight_faithless(&g, 0),
        "v2 treats wiped-out founder on Science as counterweight_faithless"
    );
}
