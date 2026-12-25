use super::super::*;

fn fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(3, 32, 24, 366_100, 300, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let mut home = Vec::new();
    for pos in [(4, 4), (10, 4), (4, 10), (10, 10)] {
        home.push(g.found_city_for(0, pos, None));
    }
    let enemy = g.found_city_for(1, (22, 4), None);
    let ally = g.found_city_for(2, (22, 12), None);
    g.players[1].religion = Some("Buddhism".into());
    g.players[2].religion = Some("Orthodoxy".into());
    for cid in home.iter().copied().chain([enemy, ally]) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.atheist_pressure = 0.0;
        city.pressure.clear();
        city.pressure.insert(
            if cid == ally { "Orthodoxy" } else { "Buddhism" }.into(),
            100.0,
        );
    }
    let source = home[0];
    let large = home[1];
    g.cities.get_mut(&large).unwrap().pop = 20;
    crate::game::install_test_district(&mut g, source, "holy_site");
    g.cities
        .get_mut(&source)
        .unwrap()
        .buildings
        .push(crate::name!("shrine"));
    g.current = 0;
    g.turn = 168;
    g.players[0].faith = 300.0;
    g.players[0].techs.insert(crate::name!("astrology"));
    let uid = g.spawn_unit("missionary", 0, (4, 5));
    g.units.get_mut(&uid).unwrap().religion = Some("Orthodoxy".into());
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        source,
        large,
        uid,
    )
}

#[cfg(any())]
fn recover_supplier_before_larger_city_and_reopen_recruitment() {
    let (mut g, mut ai, source, large, uid) = fixture();
    let mut ordinary = g.clone();
    assert!(
        AdvancedAi::targeting(VictoryTarget::Science).advanced_missionary_step(
            &mut ordinary,
            0,
            uid,
            false
        )
    );
    assert_eq!(
        ordinary.units[&uid].charges, 3,
        "ordinary population target sends it away"
    );
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, false));
    assert_eq!(g.units[&uid].charges, 2);
    assert_eq!(g.city_religion(&g.cities[&source]), Some("Orthodoxy"));
    assert_eq!(g.city_religion(&g.cities[&large]), Some("Buddhism"));
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
    ai.religious_defense(&mut g, 0, "Buddhism");
    assert!(g.units.values().any(|u| u.id != uid
        && u.owner == 0
        && u.kind == "missionary"
        && u.religion.as_deref() == Some("Orthodoxy")));
}

#[cfg(any())]
fn existing_counterfaith_supplier_releases_other_equipped_cities() {
    let (mut g, ai, source, other, _) = fixture();
    crate::game::install_test_district(&mut g, other, "holy_site");
    let c = g.cities.get_mut(&other).unwrap();
    c.buildings.push(crate::name!("shrine"));
    c.pressure.clear();
    c.pressure.insert("Orthodoxy".into(), 1000.0);
    assert_eq!(g.city_religion(&g.cities[&source]), Some("Buddhism"));
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
}

#[cfg(any())]
fn pillaged_or_incomplete_infrastructure_does_not_earn_priority() {
    let (mut g, ai, source, _, _) = fixture();
    assert_eq!(
        ai.counterfaith_recruitment_targets(&g, 0, "Orthodoxy"),
        vec![source]
    );
    g.cities
        .get_mut(&source)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("shrine"));
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
    g.cities
        .get_mut(&source)
        .unwrap()
        .pillaged_buildings
        .clear();
    let pos = *g.cities[&source]
        .districts
        .get(crate::name!("holy_site"))
        .unwrap();
    g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
    g.map.tiles.get_mut(&pos).unwrap().pillaged = false;
    g.cities.get_mut(&source).unwrap().buildings.clear();
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
}

#[cfg(any())]
fn foreign_faith_other_lane_disabled_victory_and_invading_faith_stand_aside() {
    let (mut g, ai, _, _, _) = fixture();
    assert!(AdvancedAi::targeting(VictoryTarget::Science)
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Buddhism")
        .is_empty());
    g.players[0].religion = Some("Confucianism".into());
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
    g.players[0].religion = None;
    g.victory_conditions.religious = false;
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
}

#[cfg(any())]
fn recovery_cannot_finish_another_founders_religious_victory() {
    let (mut g, ai, _, _, _) = fixture();
    for cid in g.player_city_ids(1) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Orthodoxy".into(), 1000.0);
    }
    assert!(!AdvancedAi::safe_adopted_counterfaith(&g, 0, "Orthodoxy"));
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
}

fn founded_fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let (mut g, ai, source, large, uid) = fixture();
    g.players[0].religion = Some("Confucianism".into());
    g.units.get_mut(&uid).unwrap().religion = Some("Confucianism".into());
    // Native observation may omit the holy-city ID. Recruitment depends on
    // the local majority and usable infrastructure, not that missing field.
    g.players[0].holy_city = None;
    (g, ai, source, large, uid)
}

#[cfg(any())]
fn founded_faith_recovers_last_supplier_before_population_target() {
    let (mut g, ai, source, large, uid) = founded_fixture();
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, false));
    assert_eq!(g.units[&uid].charges, 2);
    assert_eq!(g.city_religion(&g.cities[&source]), Some("Confucianism"));
    assert_eq!(g.city_religion(&g.cities[&large]), Some("Buddhism"));
}

#[cfg(any())]
fn founded_faith_existing_supplier_releases_recovery_priority() {
    let (mut g, ai, source, _, _) = founded_fixture();
    assert_eq!(
        ai.counterfaith_recruitment_targets(&g, 0, "Confucianism"),
        vec![source]
    );
    let city = g.cities.get_mut(&source).unwrap();
    city.pressure.clear();
    city.pressure.insert("Confucianism".into(), 1000.0);
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Confucianism")
        .is_empty());
}

#[cfg(any())]
fn founded_faith_recovery_keeps_lane_and_infrastructure_guards() {
    let (mut g, ai, source, _, _) = founded_fixture();
    assert!(AdvancedAi::targeting(VictoryTarget::Science)
        .counterfaith_recruitment_targets(&g, 0, "Confucianism")
        .is_empty());
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Orthodoxy")
        .is_empty());
    g.victory_conditions.religious = false;
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Confucianism")
        .is_empty());
    g.victory_conditions.religious = true;
    g.cities
        .get_mut(&source)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("shrine"));
    assert!(ai
        .counterfaith_recruitment_targets(&g, 0, "Confucianism")
        .is_empty());
}

fn holy_city_recovery_fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let (mut g, _, source, large, uid) = founded_fixture();
    g.players[0].holy_city = Some(source);
    g.players[0].faith = 28.0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_defends_its_faith();
    ai.enable_founder_holds_the_holy_city();
    (g, ai, source, large, uid)
}

#[cfg(any())]
fn an_immediate_restore_preserves_recruitment_before_the_larger_city() {
    let (mut g, ai, source, large, uid) = holy_city_recovery_fixture();
    let (mut off, mut ordinary, _, _, _) = holy_city_recovery_fixture();
    ordinary.disable_founder_holds_the_holy_city();
    assert!(ordinary.advanced_missionary_step(&mut off, 0, uid, false));
    assert_eq!(off.city_religion(&off.cities[&source]), Some("Buddhism"));
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, false));
    assert_eq!(g.units[&uid].charges, 2);
    assert_eq!(g.city_religion(&g.cities[&source]), Some("Confucianism"));
    assert_eq!(g.city_religion(&g.cities[&large]), Some("Buddhism"));
    assert_eq!(
        g.players[0].faith, 28.0,
        "not an accelerated or free purchase"
    );
    assert!(g
        .unit_purchase_cost(0, source, "missionary", "faith")
        .is_some());
}

#[cfg(any())]
fn one_charge_must_provably_restore_an_actual_purchase_quote() {
    let (mut g, ai, source, _, uid) = holy_city_recovery_fixture();
    g.cities
        .get_mut(&source)
        .unwrap()
        .pressure
        .insert("Buddhism".into(), 4_000.0);
    assert!(!ai.founder_reopens_lost_holy_city(&mut g, 0, uid, "Confucianism"));
    assert_eq!(g.units[&uid].charges, 3);
    let city = g.cities.get_mut(&source).unwrap();
    city.pressure.insert("Buddhism".into(), 100.0);
    city.pillaged_buildings.insert(crate::name!("shrine"));
    assert!(!ai.founder_reopens_lost_holy_city(&mut g, 0, uid, "Confucianism"));
    assert_eq!(g.units[&uid].charges, 3);
}

#[cfg(any())]
fn other_recruiting_cities_and_wrong_spread_centers_keep_the_ordinary_order() {
    let (mut g, ai, source, large, uid) = holy_city_recovery_fixture();
    crate::game::install_test_district(&mut g, large, "holy_site");
    let city = g.cities.get_mut(&large).unwrap();
    city.buildings.push(crate::name!("shrine"));
    city.pressure.insert("Confucianism".into(), 1000.0);
    assert!(!ai.founder_reopens_lost_holy_city(&mut g, 0, uid, "Confucianism"));
    g.cities.get_mut(&large).unwrap().buildings.clear();
    let (x, y) = g.cities[&source].pos;
    let other = g.found_city_for(0, (x, y + 1), None);
    assert_eq!(g.city_at(g.units[&uid].pos), Some(other));
    assert!(!ai.founder_reopens_lost_holy_city(&mut g, 0, uid, "Confucianism"));
    assert_eq!(g.units[&uid].charges, 3);
}

#[cfg(any())]
fn native_majority_markers_are_not_model_pressure() {
    let (mut g, ai, source, _, uid) = holy_city_recovery_fixture();
    g.host_observed = std::sync::Arc::new([g.cities[&source].pos].into_iter().collect());
    assert!(!ai.founder_reopens_lost_holy_city(&mut g, 0, uid, "Confucianism"));
    assert_eq!(g.units[&uid].charges, 3);
}

fn second_source_fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let (mut g, _, home, backup, old) = holy_city_recovery_fixture();
    g.remove_unit(old);
    let uid = g.spawn_unit("missionary", 0, (8, 4));
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some("Confucianism".into());
    unit.charges = 1;
    g.turn = 69;
    g.players[0].faith = 75.9;
    let primary = g.cities.get_mut(&home).unwrap();
    primary.pop = 7;
    primary.atheist_pressure = 0.0;
    primary.pressure.insert("Confucianism".into(), 1342.840081);
    primary.pressure.insert("Buddhism".into(), 915.9673);
    crate::game::install_test_district(&mut g, backup, "holy_site");
    let secondary = g.cities.get_mut(&backup).unwrap();
    secondary.pop = 6;
    secondary.buildings.push(crate::name!("shrine"));
    secondary.atheist_pressure = 460.0;
    secondary.pressure.insert("Confucianism".into(), 419.0);
    secondary.pressure.insert("Buddhism".into(), 3.8);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_founder_holds_the_holy_city();
    ai.enable_founder_keeps_two_sources();
    ai.enable_religion_seat_defends_its_faith();
    assert_eq!(g.city_religion(&g.cities[&home]), Some("Confucianism"));
    assert_ne!(g.city_religion(&g.cities[&backup]), Some("Confucianism"));
    assert_eq!(ai.holy_city_at_risk(&g, 0), Some(home));
    (g, ai, home, backup, uid)
}

#[cfg(any())]
fn a_spare_charge_crosses_to_the_second_working_shrine() {
    let (mut g, ai, home, backup, uid) = second_source_fixture();
    let before = g.log.len();
    let home_pressure = g.cities[&home].pressure.clone();
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
    assert!(!g.units.contains_key(&uid));
    assert_eq!(g.city_religion(&g.cities[&backup]), Some("Confucianism"));
    assert_eq!(g.cities[&home].pressure, home_pressure);
    assert!(g
        .unit_purchase_cost(0, backup, "missionary", "faith")
        .is_some());
    assert_eq!(g.players[0].faith, 75.9);
    assert!(g
        .log
        .since(before)
        .any(|(_, a)| matches!(a, Action::Move { unit, .. } if *unit == uid)));
}

#[cfg(any())]
fn a_wounded_rival_can_still_take_the_only_recruiting_city() {
    let (mut g, _, home, _, _) = second_source_fixture();
    let safe = |g: &Game| {
        AdvancedAi::model_source_can_spare_its_guard(g, 0, &g.cities[&home], "Confucianism")
    };
    assert!(safe(&g));
    let uid = g.spawn_unit("apostle", 1, (5, 4));
    let apostle = g.units.get_mut(&uid).unwrap();
    apostle.religion = Some("Buddhism".into());
    apostle.hp = 9;
    // The rival reaches 916 + 129 pressure against our remaining 1,007.
    assert!(!safe(&g));
}

#[cfg(any())]
fn a_threatened_sole_source_or_unusable_shrine_keeps_the_guard() {
    let (mut g, ai, home, backup, uid) = second_source_fixture();
    let original = g.cities[&home].pressure["Confucianism"];
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Confucianism".into(), 1100.0);
    assert!(!ai.founder_opens_second_recruitment_source(&mut g, 0, uid, "Confucianism"));
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Confucianism".into(), original);
    g.cities
        .get_mut(&backup)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("shrine"));
    assert!(!ai.founder_opens_second_recruitment_source(&mut g, 0, uid, "Confucianism"));
    g.cities
        .get_mut(&backup)
        .unwrap()
        .pillaged_buildings
        .clear();
    g.host_observed = std::sync::Arc::new([g.cities[&home].pos].into_iter().collect());
    assert!(!ai.founder_opens_second_recruitment_source(&mut g, 0, uid, "Confucianism"));
    assert_eq!(g.units[&uid].charges, 1);
}

#[cfg(any())]
fn certain_restore_is_the_first_real_action_on_the_authoritative_turn() {
    let (mut g, mut ai, source, _, uid) = holy_city_recovery_fixture();
    g.turn = 62;
    let start = g.log.len();
    ai.take_turn(&mut g, 0);
    assert!(matches!(
        g.log.since(start).find(|(pid, _)| *pid == 0),
        Some((0, Action::Spread { unit })) if *unit == uid
    ));
    assert_eq!(g.city_religion(&g.cities[&source]), Some("Confucianism"));
}

#[cfg(any())]
fn early_pass_never_moves_or_acts_for_a_native_or_other_lane_seat() {
    let (mut g, mut ai, source, _, uid) = holy_city_recovery_fixture();
    let start = g.log.len();
    g.host_observed = std::sync::Arc::new([g.cities[&source].pos].into_iter().collect());
    assert!(!ai.founder_reopens_before_planning(&mut g, 0));
    g.host_observed = std::sync::Arc::new(Default::default());
    ai.victory_target = Some(VictoryTarget::Science);
    assert!(!ai.founder_reopens_before_planning(&mut g, 0));
    ai.victory_target = Some(VictoryTarget::Religion);
    g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    assert!(!ai.founder_reopens_before_planning(&mut g, 0));
    assert_eq!(g.log.len(), start);
    assert_eq!(g.units[&uid].charges, 3);
}
