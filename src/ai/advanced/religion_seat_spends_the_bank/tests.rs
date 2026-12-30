use super::*;
use crate::game::install_test_district as install_ai_test_district;

/// A founder with a Temple city, one unconverted rival city and a corps
/// already at both caps (the shipped two Apostles and three Missionaries for
/// one target), holding `faith`.
fn capped_corps(faith: f64) -> Game {
    let mut game = Game::new_full(2, 30, 18, 7_105, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    let target = game.player_city_ids(1)[0];
    install_ai_test_district(&mut game, home, "holy_site");
    game.cities.get_mut(&home).unwrap().buildings =
        vec![crate::name!("shrine"), crate::name!("temple")];
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[0].faith = faith;
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Our Faith".to_string(), 1_000.0);
    game.cities
        .get_mut(&target)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);
    for kind in [
        "apostle",
        "apostle",
        "guru",
        "missionary",
        "missionary",
        "missionary",
    ] {
        let unit = game.spawn_test_unit(kind, 0, game.cities[&home].pos);
        game.units.get_mut(&unit).unwrap().religion = Some("Our Faith".to_string());
    }
    game
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_religion_seat_spends_the_bank();
    }
    ai
}

fn count(game: &Game, kind: &str) -> usize {
    game.player_unit_ids(0)
        .into_iter()
        .filter(|unit| game.units[unit].kind == kind)
        .count()
}

/// ★ The 012017Z shape: the corps is at its caps and the bank is many
/// Apostles deep. Off, the pass buys nothing; on, it buys an Apostle.
#[test]
fn a_deep_bank_buys_an_apostle_past_the_corps_caps() {
    let off = seat(VictoryTarget::Religion, false);
    let mut game = capped_corps(10_000.0);
    assert!(!off.religion_seat_bank_is_deep(&game, 0, true, "Our Faith"));
    let (units, faith) = (game.player_unit_ids(0).len(), game.players[0].faith);
    seat(VictoryTarget::Religion, false).religious_spending(&mut game, 0, true);
    assert_eq!(game.player_unit_ids(0).len(), units, "off: the caps hold");
    assert_eq!(game.players[0].faith, faith);

    let mut on = seat(VictoryTarget::Religion, true);
    let mut game = capped_corps(10_000.0);
    assert!(on.religion_seat_bank_is_deep(&game, 0, true, "Our Faith"));
    let apostles = count(&game, "apostle");
    on.religious_spending(&mut game, 0, true);
    assert_eq!(
        count(&game, "apostle"),
        apostles + 1,
        "on: one more Apostle"
    );
    assert!(game.players[0].faith < 10_000.0);
}

/// The caps hold below two Apostle prices, on the defensive, and for a seat
/// aiming elsewhere.
#[test]
fn the_caps_hold_without_a_deep_bank_or_a_religion_target() {
    let on = seat(VictoryTarget::Religion, true);
    let rich = capped_corps(10_000.0);
    let price = on
        .religion_seat_apostle_price(&rich, 0, "Our Faith")
        .expect("fixture: the Temple city can field an Apostle");
    assert!(price > 0.0);

    let mut thin = capped_corps(DEEP_BANK_APOSTLES * price - 1.0);
    assert!(!on.religion_seat_bank_is_deep(&thin, 0, true, "Our Faith"));
    let units = thin.player_unit_ids(0).len();
    seat(VictoryTarget::Religion, true).religious_spending(&mut thin, 0, true);
    assert_eq!(thin.player_unit_ids(0).len(), units);

    let exact = capped_corps(DEEP_BANK_APOSTLES * price);
    assert!(on.religion_seat_bank_is_deep(&exact, 0, true, "Our Faith"));

    assert!(!on.religion_seat_bank_is_deep(&rich, 0, false, "Our Faith"));
    assert!(!on.religion_seat_bank_is_deep(&rich, 0, true, "Rival Faith"));
    assert!(
        !seat(VictoryTarget::Culture, true).religion_seat_bank_is_deep(&rich, 0, true, "Our Faith")
    );
    let mut elsewhere = capped_corps(10_000.0);
    let units = elsewhere.player_unit_ids(0).len();
    seat(VictoryTarget::Culture, true).religious_spending(&mut elsewhere, 0, true);
    assert_eq!(elsewhere.player_unit_ids(0).len(), units);
}

#[test]
fn large_map_scales_caps_lowers_deep_bank_and_buys_two_spreaders() {
    let mut game = Game::new_full(8, 48, 30, 7_109, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let home1 = game.found_city_for(0, (4, 4), None);
    let home2 = game.found_city_for(0, (10, 4), None);
    for (idx, pid) in (1..8).enumerate() {
        let q = 4 + (idx as i32) * 5;
        let cid = game.found_city_for(pid, (q, 16), None);
        game.cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .insert("Rival Faith".to_string(), 1_000.0);
        std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
            .entry(pid)
            .or_default()
            .city_count = Some(6);
    }
    game.current = 0;
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some("Our Faith".to_string());
    for cid in [home1, home2] {
        install_ai_test_district(&mut game, cid, "holy_site");
        let city = game.cities.get_mut(&cid).unwrap();
        city.buildings = vec![crate::name!("shrine"), crate::name!("temple")];
        city.pressure.insert("Our Faith".to_string(), 1_000.0);
    }
    let mut ai = seat(VictoryTarget::Religion, true);
    ai.enable_religion_seat_fields_apostles();
    ai.enable_engine_faith_price();
    // 8 living majors with ~42 unconverted cities lifts Apostle cap past 6 to 9.
    assert_eq!(ai.religion_seat_apostle_cap(&game, 0, true, 2), 9);

    let price = ai
        .religion_seat_apostle_price(&game, 0, "Our Faith")
        .expect("apostle price");
    game.players[0].faith = LARGE_MAP_DEEP_BANK_APOSTLES * price + 1.0;
    assert!(
        ai.religion_seat_bank_is_deep(&game, 0, true, "Our Faith"),
        "8-major Large map lowers deep-bank threshold to 1.5x Apostle price"
    );

    // When Faith covers 1 Apostle + a Missionary (< 2 Apostles) and rival
    // religions exist, buy #1 buys an Apostle and buy #2 holds the leftover
    // Faith for the next Apostle instead of bleeding it into a Missionary.
    game.players[1].religion = Some("Rival Faith".to_string());
    let mut one_apostle_bank = game.clone();
    one_apostle_bank.players[0].faith = price * 1.65;
    let miss_before = count(&one_apostle_bank, "missionary");
    let apos_before = count(&one_apostle_bank, "apostle");
    ai.religious_spending(&mut one_apostle_bank, 0, true);
    assert_eq!(count(&one_apostle_bank, "apostle"), apos_before + 1);
    assert_eq!(
        count(&one_apostle_bank, "missionary"),
        miss_before,
        "2nd purchase in the same turn must not bleed leftover Apostle Faith into a Missionary"
    );

    // Give enough Faith for two Apostles across the two distinct Holy Site cities.
    game.players[0].faith = price * 3.0 + 200.0;
    let before = count(&game, "apostle");
    ai.religious_spending(&mut game, 0, true);
    assert_eq!(
        count(&game, "apostle"),
        before + 2,
        "Large-map deep bank buys two Apostles across two distinct Holy Site cities in one turn"
    );
}

#[test]
fn large_nobarb_lowers_deep_bank_to_single_apostle_and_spends_surplus_without_starving_apostles() {
    let mut game = Game::new_full(8, 84, 54, 7_115, 250, 0, false);
    game.barb_pid = None;
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let temple1 = game.found_city_for(0, (8, 22), None);
    let temple2 = game.found_city_for(0, (14, 22), None);
    let temple3 = game.found_city_for(0, (20, 22), None);
    let shrine_only = game.found_city_for(0, (26, 22), None);
    for pid in 1..8 {
        let cid = game.found_city_for(pid, (4 + (pid as i32) * 7, 30), None);
        game.cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .insert("Rival Faith".to_string(), 1_000.0);
    }
    game.current = 0;
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[1].religion = Some("Rival Faith".to_string());
    for (cid, has_temple) in [
        (temple1, true),
        (temple2, true),
        (temple3, true),
        (shrine_only, false),
    ] {
        install_ai_test_district(&mut game, cid, "holy_site");
        let city = game.cities.get_mut(&cid).unwrap();
        city.buildings = if has_temple {
            vec![crate::name!("shrine"), crate::name!("temple")]
        } else {
            vec![crate::name!("shrine")]
        };
        city.pressure.insert("Our Faith".to_string(), 1_000.0);
    }

    let mut ai = seat(VictoryTarget::Religion, false);
    ai.enable_religion_seat_fields_apostles();
    ai.enable_engine_faith_price();
    let price = ai
        .religion_seat_apostle_price(&game, 0, "Our Faith")
        .expect("apostle price");

    // 1.1x Apostle price activates deep bank on large No-Barbarians planning
    // boards even when the standalone opt-in is off, while Barbarian-on keeps
    // the opt-in off.
    game.players[0].faith = price * 1.10;
    assert!(ai.religion_seat_bank_is_deep(&game, 0, true, "Our Faith"));
    let mut barb_game = game.clone();
    barb_game.barb_pid = Some(8);
    assert!(!ai.religion_seat_bank_is_deep(&barb_game, 0, true, "Our Faith"));

    // With 3 Temple cities and 4x Apostle price, buys 3 Apostles in one turn.
    let mut three_temples = game.clone();
    three_temples.players[0].faith = price * 4.5 + 200.0;
    let apos_before = count(&three_temples, "apostle");
    ai.religious_spending(&mut three_temples, 0, true);
    assert_eq!(
        count(&three_temples, "apostle"),
        apos_before + 3,
        "large No-Barbarians deep bank deploys up to 3 Apostles across open Temple cities in one turn"
    );

    // With only 1 Temple city and 1 Shrine city, a huge bank buys an Apostle
    // in the Temple city AND a surplus Missionary in the Shrine city while
    // still keeping >= 1 full Apostle price banked for next turn.
    let mut one_temple = game.clone();
    for cid in [temple2, temple3] {
        one_temple
            .cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .retain(|b| b != "temple" && b != "shrine");
    }
    let miss_price = one_temple
        .unit_purchase_cost(0, shrine_only, "missionary", "faith")
        .expect("missionary price");
    one_temple.players[0].faith = price * 2.5 + miss_price + 200.0;
    let apos_before = count(&one_temple, "apostle");
    let miss_before = count(&one_temple, "missionary");
    ai.religious_spending(&mut one_temple, 0, true);
    assert_eq!(count(&one_temple, "apostle"), apos_before + 1);
    assert_eq!(
        count(&one_temple, "missionary"),
        miss_before + 1,
        "surplus Faith beyond an entire banked Apostle deploys a Missionary from an open Shrine city"
    );
    assert!(
        one_temple.players[0].faith >= price,
        "surplus Missionary buy must preserve at least a full Apostle price in bank"
    );
}
