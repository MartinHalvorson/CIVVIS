use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::sync::Arc;

fn campaign() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(4, 40, 24, 936_511, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    for (owner, pos) in [(0, (3, 8)), (1, (14, 8)), (2, (24, 8))] {
        g.found_city_for(owner, pos, None);
    }
    let home = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Taoism".into(), 500.0);
    g.players[0].religion = Some("Taoism".into());
    g.players[0].holy_city = Some(home);
    let nearby = g.player_city_ids(1)[0];
    g.cities.get_mut(&nearby).unwrap().pop = 12;
    let unit = g.spawn_test_unit("missionary", 0, (14, 9));
    g.units.get_mut(&unit).unwrap().religion = Some("Taoism".into());
    g.current = 0;
    g.turn = 60;
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    (g, ai, nearby, unit)
}

#[test]
fn majority_campaign_is_opt_in() {
    opt_in_off_in_both_controllers("religion-finishes-majorities", |ai| {
        ai.religion_finishes_majorities
    });
}

// Exercise the action consumer, not just the eligibility helper: the baseline
// spends a charge into the adjacent city, while the treatment keeps its charge
// and closes on the other major. The same controller drives Apostles' spreads.
#[test]
fn corps_passes_a_city_state_or_an_already_converted_major() {
    for minor in [true, false] {
        for kind in ["missionary", "apostle"] {
            let (mut g, mut ai, nearby, uid) = campaign();
            g.players[1].is_minor = minor;
            if !minor {
                Arc::make_mut(&mut g.observed_majority_religion).insert(1, "Taoism".into());
            }
            g.units.get_mut(&uid).unwrap().kind = Name::new(kind);
            let start = g.units[&uid].pos;
            let charges = g.units[&uid].charges;
            let mut off = g.clone();
            assert!(ai.advanced_missionary_step(&mut off, 0, uid, true));
            assert_eq!(
                off.units[&uid].charges,
                charges - 1,
                "baseline spreads into {nearby}"
            );

            ai.enable_religion_finishes_majorities();
            let holdout = g.cities[&g.player_city_ids(2)[0]].pos;
            assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
            assert_eq!(
                g.units[&uid].charges, charges,
                "keep the charge for the holdout"
            );
            assert!(g.wdist(g.units[&uid].pos, holdout) < g.wdist(start, holdout));
        }
    }
}

#[test]
fn native_majority_stops_at_two_of_three_and_reopens_after_a_flip() {
    let (mut g, mut ai, city, _) = campaign();
    for pos in [(14, 15), (22, 15)] {
        g.found_city_for(1, pos, None);
    }
    let others: Vec<u32> = g
        .player_city_ids(1)
        .into_iter()
        .filter(|cid| *cid != city)
        .collect();
    ai.enable_religion_finishes_majorities();
    for cid in &others {
        g.cities
            .get_mut(cid)
            .unwrap()
            .pressure
            .insert("Taoism".into(), 500.0);
    }
    assert!(!ai.religion_campaign_needs_city(&g, 0, &g.cities[&city], "Taoism"));
    g.cities.get_mut(&others[0]).unwrap().pressure.clear();
    assert!(ai.religion_campaign_needs_city(&g, 0, &g.cities[&city], "Taoism"));
}

#[test]
fn host_majority_overrules_visible_cities_but_missing_host_data_is_not_conversion() {
    let (mut g, mut ai, city, _) = campaign();
    ai.enable_religion_finishes_majorities();
    // Our one visible rival city is converted, but hidden cities may not be.
    g.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Taoism".into(), 500.0);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(8);
    assert!(ai.religion_campaign_needs_city(&g, 0, &g.cities[&city], "Taoism"));
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, "Catholicism".into());
    assert!(ai.religion_campaign_needs_city(&g, 0, &g.cities[&city], "Taoism"));
    // Conversely, the host can confirm a majority despite no converted city
    // being visible. Its empire-wide answer is authoritative.
    g.cities.get_mut(&city).unwrap().pressure.clear();
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, "Taoism".into());
    assert!(!ai.religion_campaign_needs_city(&g, 0, &g.cities[&city], "Taoism"));
}

#[test]
fn home_defense_and_other_lanes_keep_their_spreads() {
    let (mut g, mut ai, _, uid) = campaign();
    ai.enable_religion_finishes_majorities();
    g.players[1].is_minor = true;
    ai.retarget(VictoryTarget::Culture);
    let charges = g.units[&uid].charges;
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
    assert_eq!(g.units[&uid].charges, charges - 1);

    let (mut g, mut ai, city, uid) = campaign();
    ai.enable_religion_finishes_majorities();
    let home = g.player_city_ids(0)[0];
    let home_pos = g.cities[&home].pos;
    g.cities.get_mut(&home).unwrap().pressure.clear();
    g.units.get_mut(&uid).unwrap().pos = (home_pos.0, home_pos.1 + 1);
    let charges = g.units[&uid].charges;
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, false));
    assert_eq!(
        g.units[&uid].charges,
        charges - 1,
        "home defense remains active"
    );
    assert!(g.city_religion(&g.cities[&home]).is_some());
    assert!(ai.religion_campaign_needs_city(&g, 0, &g.cities[&home], "Taoism"));
    assert!(ai.religion_campaign_needs_city(&g, 0, &g.cities[&city], "Catholicism"));
}

fn fragile_majority() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, city, old) = campaign();
    ai.enable_religion_finishes_majorities();
    g.record_contact(0, 1);
    let second = g.found_city_for(1, (14, 15), None);
    let third = g.found_city_for(1, (21, 15), None);
    for (id, religion) in [(city, "Taoism"), (second, "Taoism"), (third, "Orthodoxy")] {
        let c = g.cities.get_mut(&id).unwrap();
        c.atheist_pressure = 0.0;
        c.pressure.clear();
        c.pressure.insert(religion.into(), 1000.0);
    }
    g.observed_majority_religion = Arc::new([(1, "Taoism".into())].into_iter().collect());
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(3);
    g.observed_city_religion_markers = Arc::new([city, second, third].into_iter().collect());
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let row = |religion: &str, pressure, per_turn| crate::game::ObservedCityFaith {
        religion: Some(religion.into()),
        followers: 1,
        pressure,
        per_turn,
    };
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        city,
        vec![row("Taoism", 284.0, 6.0), row("Orthodoxy", 204.0, 18.0)],
    );
    g.remove_unit(old);
    let uid = g.spawn_test_unit("missionary", 0, (12, 8));
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some("Taoism".into());
    unit.charges = 1;
    assert_eq!(g.majority_religion_of(0), Some("Taoism"));
    (g, ai, city, uid)
}

#[test]
fn one_legal_step_and_charge_can_protect_the_narrow_native_majority() {
    let (mut g, mut ai, city, uid) = fragile_majority();
    ai.enable_last_charge_joins_the_army();
    assert!(ai.keeps_its_last_charge(&g, 0, uid));
    assert!(!ai.religion_campaign_needs_city(&g, 0, &g.cities[&city], "Taoism"));
    let before = g.log.len();
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
    assert!(!g.units.contains_key(&uid));
    let plan: Vec<_> = g.log.since(before).collect();
    assert!(
        matches!(plan.as_slice(), [(0, Action::Move { unit, to }), (0, Action::Spread { unit: used })]
        if *unit == uid && *used == uid && spread_city_at(&g,*to)==Some(city))
    );
    let extra = g.spawn_test_unit("missionary", 0, (14, 9));
    g.units.get_mut(&extra).unwrap().religion = Some("Taoism".into());
    assert!(!ai.reinforce_fragile_foreign_majority(&mut g, 0, extra, "Taoism"));
}

#[test]
fn no_reinforcement_from_an_incomplete_roster_or_stable_pressure() {
    let (mut g, mut ai, city, uid) = fragile_majority();
    ai.enable_last_charge_joins_the_army();
    assert!(ai.keeps_its_last_charge(&g, 0, uid));
    let before = g.log.len();
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .city_count = Some(4);
    assert!(!ai.reinforce_fragile_foreign_majority(&mut g, 0, uid, "Taoism"));
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .city_count = Some(3);
    Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&city)
        .unwrap()[0]
        .per_turn = 20.0;
    assert!(!ai.reinforce_fragile_foreign_majority(&mut g, 0, uid, "Taoism"));
    assert_eq!(g.units[&uid].charges, 1);
    assert!(ai
        .reinforce_fragile_majority_before_scout(&mut g, 0, uid)
        .is_none());
    assert_eq!(g.log.len(), before, "normal scouting keeps its turn");
}

#[test]
fn war_holdout_spread_requires_corps_protection_and_peaceful_rivals_finished() {
    let (mut g, mut ai, nearby, uid) = campaign();
    let other_city = g.player_city_ids(2)[0];
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    // Default / single-gene off: never targets an at-war rival.
    assert!(!ai.religion_target_war_allowed(&g, 0, 1, "Taoism"));
    ai.enable_religion_finishes_majorities();
    assert!(
        !ai.religion_target_war_allowed(&g, 0, 1, "Taoism"),
        "needs corps-comes-home-alive so condemners are evaded"
    );
    ai.enable_corps_comes_home_alive();

    // Player 2 is still peaceful and unconverted: finish peaceful fronts first.
    assert!(
        !ai.religion_target_war_allowed(&g, 0, 1, "Taoism"),
        "peaceful unconverted major rival still exists"
    );

    // One look at the wars does for every owner, in whatever order they are asked about.
    let each = |ai: &AdvancedAi, g: &Game| {
        let targets = ai.religion_targets(g, 0, "Taoism");
        let one_by_one = |owner: &usize| ai.religion_target_war_allowed(g, 0, *owner, "Taoism");
        let owners: Vec<usize> = (0..g.players.len()).chain([1, 2]).collect();
        let allowed: Vec<bool> = owners.iter().map(|owner| targets(*owner)).collect();
        assert_eq!(allowed, owners.iter().map(one_by_one).collect::<Vec<_>>());
        (targets(1), targets(2))
    };
    assert_eq!(each(&ai, &g), (false, true));

    // Once every peaceful major rival follows our faith, the at-war holdout opens.
    g.cities
        .get_mut(&other_city)
        .unwrap()
        .pressure
        .insert("Taoism".into(), 1000.0);
    assert!(g.civ_follows_religion(2, "Taoism"));
    assert!(
        ai.religion_target_war_allowed(&g, 0, 1, "Taoism"),
        "only unconverted major rival is at war"
    );
    assert_eq!(each(&ai, &g), (true, true));

    // Adjacent spreader converts the unguarded at-war holdout instead of freezing.
    let charges = g.units[&uid].charges;
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
    assert_eq!(
        g.units[&uid].charges,
        charges - 1,
        "spreader converts unguarded at-war holdout"
    );
    let _ = nearby;
}

#[test]
fn war_holdout_spreader_still_evades_visible_condemner_and_prefers_unguarded_city() {
    let (mut g, mut ai, guarded_city, uid) = campaign();
    ai.enable_religion_finishes_majorities();
    ai.enable_corps_comes_home_alive();
    // Convert player 2 so at-war player 1 is the sole remaining holdout.
    let other_city = g.player_city_ids(2)[0];
    g.cities
        .get_mut(&other_city)
        .unwrap()
        .pressure
        .insert("Taoism".into(), 1000.0);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    // Place a visible enemy warrior in the guarded city beside the multi-charge spreader.
    let warrior = g.spawn_test_unit("warrior", 1, g.cities[&guarded_city].pos);
    assert!(ai.city_guarded_by_war_enemy(&g, 0, g.cities[&guarded_city].pos));

    // Multi-charge spreader flees the condemner rather than staying to die.
    let start = g.units[&uid].pos;
    let charges = g.units[&uid].charges;
    assert!(charges > 1);
    let mut multi = g.clone();
    assert!(ai.advanced_religious_step(&mut multi, 0, uid, true));
    assert_eq!(
        multi.units[&uid].charges, charges,
        "multi-charge flees condemner"
    );
    assert_ne!(multi.units[&uid].pos, start);

    // A 1-charge spreader spends its final charge cleanly instead of fleeing.
    let mut final_charge = g.clone();
    final_charge.units.get_mut(&uid).unwrap().charges = 1;
    assert!(ai.advanced_religious_step(&mut final_charge, 0, uid, true));
    assert!(
        !final_charge.units.contains_key(&uid),
        "final charge spent and unit consumed cleanly"
    );

    // Removing the soldier makes the city unguarded again.
    g.remove_unit(warrior);
    assert!(!ai.city_guarded_by_war_enemy(&g, 0, g.cities[&guarded_city].pos));
}

/// Our founder of six on a large board, at war with player 1 and at peace with player 2,
/// each with one city that follows nobody.
fn large_table(barbarians: bool) -> (Game, AdvancedAi) {
    let mut options = crate::game::GameOptions::new(6, 76, 48, 132_953, 250, 0);
    options.barbarians = barbarians;
    let mut g = Game::new_with(options);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for (owner, pos) in [(0, (10, 10)), (1, (24, 10)), (2, (38, 10))] {
        g.found_city_for(owner, pos, None);
    }
    g.players[0].religion = Some("Taoism".into());
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_finishes_majorities();
    ai.enable_corps_comes_home_alive();
    (g, ai)
}

#[test]
fn the_corps_goes_on_converting_an_enemy_at_a_large_table_only() {
    let (g, ai) = large_table(false);
    assert!(ai.religion_target_war_allowed(&g, 0, 1, "Taoism"));
    assert!(ai.religion_target_war_allowed(&g, 0, 2, "Taoism"));

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.religion_target_war_allowed(&g, 0, 1, "Taoism"),
        "a rival on frozen rules"
    );
    let mut unprotected = ai.clone();
    unprotected.disable_corps_comes_home_alive();
    assert!(
        !unprotected.religion_target_war_allowed(&g, 0, 1, "Taoism"),
        "a corps that does not keep out of the soldiers' reach"
    );
    assert!(
        !ai.religion_target_war_allowed(&g, 0, 1, "Hinduism"),
        "another faith"
    );
    let (barbarians, ai) = large_table(true);
    assert!(
        !ai.religion_target_war_allowed(&barbarians, 0, 1, "Taoism"),
        "the older rule waits for the peaceful rival"
    );
}
