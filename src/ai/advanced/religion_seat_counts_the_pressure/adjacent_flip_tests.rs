use super::*;
use crate::game::ObservedCityFaith;
use std::sync::Arc;

const FAITH: &str = "Confucianism";
const HOLDOUT: usize = 1;

fn city(game: &mut Game, owner: usize) -> u32 {
    let settler = game
        .player_unit_ids(owner)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let pos = game.units[&settler].pos;
    game.place_city(owner, pos, None)
}

fn pressure(game: &mut Game, cid: u32, other: f64) {
    Arc::make_mut(&mut game.observed_city_faiths).insert(
        cid,
        [(None, 50.0), (Some("Islam"), other), (Some(FAITH), 922.0)]
            .into_iter()
            .map(|(religion, pressure)| ObservedCityFaith {
                religion: religion.map(str::to_string),
                followers: 0,
                pressure,
                per_turn: 0.0,
            })
            .collect(),
    );
}

fn fixture() -> (Game, AdvancedAi, u32, u32) {
    let mut game = Game::new_full(
        3,
        44,
        28,
        crate::rng::fixture_seed("ADJACENTRELIGIOUSFLIP", 190),
        250,
        0,
        false,
    );
    let home = city(&mut game, 0);
    let target = city(&mut game, HOLDOUT);
    city(&mut game, 2);
    game.victory_conditions.religious = true;
    game.players[0].religion = Some(FAITH.into());
    game.players[0].religion_beliefs = vec![
        crate::name!("holy_order"),
        crate::name!("mosque"),
        crate::name!("pilgrimage"),
        crate::name!("work_ethic"),
    ];
    game.players[0].counters.insert("inquisition".into(), 1);
    let majorities = Arc::make_mut(&mut game.observed_majority_religion);
    majorities.insert(0, FAITH.into());
    majorities.insert(HOLDOUT, "Islam".into());
    majorities.insert(2, FAITH.into());
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(FAITH.into(), 500.0);
    let target_city = game.cities.get_mut(&target).unwrap();
    target_city.pop = 8;
    target_city.pressure.insert("Islam".into(), 1297.0);
    target_city.pressure.insert(FAITH.into(), 922.0);
    let pos = target_city.pos;
    Arc::make_mut(&mut game.host_observed).insert(pos);
    pressure(&mut game, target, 1297.0);
    let uid = game.spawn_test_unit("apostle", 0, pos);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.into());
    unit.charges = 3;
    unit.moves_left = 4.0;
    unit.hp = 100;
    unit.promotions.insert(crate::name!("debater"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    (game, ai, uid, target)
}

#[cfg(any())]
fn adjacent_one_charge_flip_is_taken_on_the_last_major() {
    let (mut g, ai, uid, cid) = fixture();
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
        Some(cid)
    );
    assert!(ai.advanced_religious_step(&mut g, 0, uid, true));
    assert_eq!(g.units[&uid].charges, 2);
    assert_eq!(g.city_religion(&g.cities[&cid]), Some(FAITH));
}

#[cfg(any())]
fn keep_the_reserve_and_require_a_clear_banner_through_next_turn() {
    let (mut g, ai, uid, cid) = fixture();
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, "Islam".into());
    assert!(!ai.convert_before_scouting(&mut g, 0, uid, FAITH));
    Arc::make_mut(&mut g.observed_city_religion_markers).insert(cid);
    let rows = Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&cid)
        .unwrap();
    // The spread puts us at 1,142 against 972.75. At +150 the rival
    // ties us four citizens apiece and loses on pressure. At +170 it wins.
    rows[1].per_turn = 150.0;
    assert!(ai.convert_before_scouting(&mut g.clone(), 0, uid, FAITH));
    Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&cid)
        .unwrap()[1]
        .per_turn = 170.0;
    assert!(!ai.convert_before_scouting(&mut g, 0, uid, FAITH));
    pressure(&mut g, cid, 1297.0);
    g.units.get_mut(&uid).unwrap().charges = 1;
    assert!(!ai.convert_before_scouting(&mut g, 0, uid, FAITH));
    g.units.get_mut(&uid).unwrap().charges = 3;
    assert!(ai.convert_before_scouting(&mut g, 0, uid, FAITH));
    assert_eq!(g.units[&uid].charges, 2);
}

#[cfg(any())]
fn an_adjacent_winnable_fight_still_uses_no_spread_charge() {
    let (mut g, ai, uid, _) = fixture();
    let pos = g
        .nbrs(g.units[&uid].pos)
        .into_iter()
        .find(|pos| g.theological_target_open(uid, *pos))
        .expect("a legal adjacent combat tile");
    let enemy = g.spawn_test_unit("missionary", HOLDOUT, pos);
    let foe = g.units.get_mut(&enemy).unwrap();
    foe.religion = Some("Islam".into());
    foe.hp = 1;
    assert!(g
        .legal_religious_unit_actions(0, uid)
        .contains(&Action::TheologicalAttack {
            unit: uid,
            target: pos
        }));
    assert!(ai.advanced_religious_step(&mut g, 0, uid, true));
    assert!(!g.units.contains_key(&enemy));
    assert_eq!(g.units[&uid].charges, 3);
}

#[cfg(any())]
fn no_shortcut_without_single_charge_pressure_or_an_offensive_campaign() {
    let (mut g, ai, uid, cid) = fixture();
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, false),
        None
    );
    pressure(&mut g, cid, 3_000.0);
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
        None
    );
    Arc::make_mut(&mut g.observed_city_faiths).clear();
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
        None
    );
}

#[cfg(any())]
fn unsettled_majority_or_no_native_board_keeps_the_ordinary_apostle_rules() {
    let (mut g, ai, uid, _) = fixture();
    Arc::make_mut(&mut g.observed_majority_religion).remove(&2);
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
        None
    );
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, FAITH.into());
    Arc::make_mut(&mut g.host_observed).clear();
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
        None
    );
}

#[cfg(any())]
fn a_kept_charge_can_finish_an_earlier_fully_counted_majority() {
    let (mut g, mut ai, uid, target) = fixture();
    // There are two rival holdouts, so the existing late-game escape does
    // not apply. Add two other revealed cities to this Apostle's rival.
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, "Islam".into());
    g.units.get_mut(&uid).unwrap().charges = 1;
    let remote: Vec<_> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| g.wdist(*pos, g.units[&uid].pos) > 3 && g.city_at(*pos).is_none())
        .take(2)
        .collect();
    let converted = g.place_city(HOLDOUT, remote[0], None);
    let unconverted = g.place_city(HOLDOUT, remote[1], None);
    for cid in [converted, unconverted] {
        pressure(&mut g, cid, if cid == converted { 100.0 } else { 3_000.0 });
        g.cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .insert(FAITH.into(), if cid == converted { 500.0 } else { 0.0 });
    }
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        HOLDOUT,
        crate::game::ObservedPublicEmpireStats {
            city_count: Some(3),
            ..Default::default()
        },
    );
    let flip = |ai: &AdvancedAi, g: &Game| ai.religion_seat_adjacent_holdout_flip(g, 0, uid, true);
    assert_eq!(flip(&ai, &g), None, "no escort to release");
    ai.enable_last_charge_joins_the_army();
    assert!(ai.keeps_its_last_charge(&g, 0, uid));
    assert_eq!(flip(&ai, &g), Some(target));
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&HOLDOUT)
        .unwrap()
        .city_count = Some(4);
    assert_eq!(flip(&ai, &g), None, "a reported city is unobserved");
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&HOLDOUT)
        .unwrap()
        .city_count = Some(3);
    Arc::make_mut(&mut g.observed_city_faiths).remove(&unconverted);
    assert_eq!(flip(&ai, &g), None, "a city lacks its host religion rows");
    pressure(&mut g, unconverted, 3_000.0);
    g.cities.get_mut(&converted).unwrap().pressure.clear();
    assert_eq!(
        flip(&ai, &g),
        None,
        "the spread no longer clinches the majority"
    );
    g.cities
        .get_mut(&converted)
        .unwrap()
        .pressure
        .insert(FAITH.into(), 500.0);
    assert!(ai.advanced_religious_step(&mut g, 0, uid, true));
    assert!(!g.units.contains_key(&uid));
    assert_eq!(g.city_religion(&g.cities[&target]), Some(FAITH));
}

fn sidon() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, apostle, target) = fixture();
    g.remove_unit(apostle);
    ai.enable_last_charge_joins_the_army();
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, "Islam".into());
    let city = g.cities.get_mut(&target).unwrap();
    city.pop = 7;
    city.pressure.clear();
    let center = city.pos;
    let pos = g.nbrs(center)[0];
    let uid = g.spawn_test_unit("missionary", 0, pos);
    let scout = g.units.get_mut(&uid).unwrap();
    scout.religion = Some(FAITH.into());
    scout.charges = 1;
    scout.moves_left = 4.0;
    scout.host_embarked = Some((pos, false));
    // Sidon had 212 pressure for our faith and 400 for no religion.
    // Its seven Citizens split 2/5 before the charge and 4/3 after it.
    let rows = Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&target)
        .unwrap();
    rows.retain(|row| row.religion.as_deref() != Some("Islam"));
    rows[0].pressure = 400.0;
    rows[0].followers = 5;
    rows[1].pressure = 212.0;
    rows[1].followers = 2;

    let remote: Vec<_> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|other| g.wdist(*other, pos) > 3 && g.city_at(*other).is_none())
        .take(4)
        .collect();
    for (i, other) in remote.into_iter().enumerate() {
        let cid = g.place_city(HOLDOUT, other, None);
        pressure(&mut g, cid, if i < 3 { 100.0 } else { 3_000.0 });
        if i < 3 {
            g.cities
                .get_mut(&cid)
                .unwrap()
                .pressure
                .insert(FAITH.into(), 500.0);
        }
    }
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        HOLDOUT,
        crate::game::ObservedPublicEmpireStats {
            city_count: Some(7),
            ..Default::default()
        },
    );
    (g, ai, uid, target)
}

#[cfg(any())]
fn a_scout_spends_the_deciding_charge_even_with_two_unknown_cities() {
    let (mut g, ai, uid, target) = sidon();
    assert!(ai.keeps_its_last_charge(&g, 0, uid));
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
        Some(target)
    );
    assert!(ai.advanced_missionary_step(&mut g, 0, uid, true));
    assert!(!g.units.contains_key(&uid));
}

#[cfg(any())]
fn a_scout_needs_a_consistent_public_total_and_a_deciding_charge() {
    let (mut g, ai, uid, _) = sidon();
    // Even the last rival does not justify spending a scout on a partial win.
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, FAITH.into());
    for count in [Some(8), Some(4), None] {
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .get_mut(&HOLDOUT)
            .unwrap()
            .city_count = count;
        assert_eq!(
            ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
            None,
            "public count {count:?}"
        );
    }
}

#[cfg(any())]
fn a_wounded_scout_must_still_win_the_observed_followers_from_land() {
    let (mut g, ai, uid, target) = sidon();
    let flip = |g: &Game| ai.religion_seat_adjacent_holdout_flip(g, 0, uid, true);
    let pos = g.units[&uid].pos;
    g.units.get_mut(&uid).unwrap().host_embarked = Some((pos, true));
    assert_eq!(flip(&g), None);
    let scout = g.units.get_mut(&uid).unwrap();
    scout.host_embarked = Some((pos, false));
    scout.hp = 80;
    assert_eq!(flip(&g), None, "392 pressure does not overtake 400");
    g.units.get_mut(&uid).unwrap().hp = 90;
    assert_eq!(
        flip(&g),
        Some(target),
        "212 + 190 wins four of seven citizens"
    );
    Arc::make_mut(&mut g.observed_city_faiths).remove(&target);
    assert_eq!(flip(&g), None);
}

#[cfg(any())]
fn a_nearby_home_emergency_still_releases_the_scout_for_defence() {
    let (mut g, ai, uid, _) = sidon();
    let pos = g.units[&uid].pos;
    let near = g
        .wdisk(pos, 5)
        .into_iter()
        .find(|&p| g.wdist(pos, p) == 5 && g.city_at(p).is_none())
        .unwrap();
    let home = g.place_city(0, near, None);
    g.cities.get_mut(&home).unwrap().pressure.clear();
    assert!(!ai.keeps_its_last_charge(&g, 0, uid));
    assert_eq!(
        ai.religion_seat_adjacent_holdout_flip(&g, 0, uid, true),
        None
    );
}

fn two_tiles_out() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, old, cid) = fixture();
    g.remove_unit(old);
    ai.enable_last_charge_joins_the_army();
    let center = g.cities[&cid].pos;
    let land = |p| {
        g.map
            .get(p)
            .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
    };
    let start = g
        .nbrs(center)
        .into_iter()
        .filter(|p| land(*p))
        .flat_map(|p| g.nbrs(p))
        .find(|p| g.wdist(*p, center) == 2 && land(*p))
        .unwrap();
    let uid = g.spawn_test_unit("apostle", 0, start);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.into());
    unit.hp = 100;
    unit.charges = 1;
    unit.moves_left = 4.0;
    for p in g.nbrs(start) {
        Arc::make_mut(&mut g.host_observed).insert(p);
    }
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        HOLDOUT,
        crate::game::ObservedPublicEmpireStats {
            city_count: Some(1),
            ..Default::default()
        },
    );
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        0,
        crate::game::ObservedPublicEmpireStats {
            religious_conversion: Some([2, 3]),
            ..Default::default()
        },
    );
    (g, ai, uid, cid)
}

#[cfg(any())]
fn a_kept_charge_one_step_from_the_last_conversion_finishes_it() {
    let (mut g, ai, uid, cid) = two_tiles_out();
    assert_eq!(g.wdist(g.units[&uid].pos, g.cities[&cid].pos), 2);
    assert!(ai.advanced_religious_step(&mut g, 0, uid, true));
    assert_eq!(g.city_religion(&g.cities[&cid]), Some(FAITH));
}

#[cfg(any())]
fn no_detour_without_a_reachable_deciding_charge() {
    let (mut g, mut ai, uid, cid) = two_tiles_out();
    let from = g.units[&uid].pos;
    let stays = |g: &mut Game, ai: &AdvancedAi| {
        assert!(!ai.take_adjacent_holdout_flip(g, 0, uid, true));
        assert_eq!(g.units[&uid].pos, from);
        assert_eq!(g.units[&uid].charges, 1);
    };
    assert!(!ai.take_adjacent_holdout_flip(&mut g, 0, uid, false));
    g.units.get_mut(&uid).unwrap().moves_left = 0.25;
    stays(&mut g, &ai);
    g.units.get_mut(&uid).unwrap().moves_left = 4.0;
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, "Islam".into());
    stays(&mut g, &ai);
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, FAITH.into());
    pressure(&mut g, cid, 3000.0);
    stays(&mut g, &ai);
    pressure(&mut g, cid, 1297.0);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&HOLDOUT)
        .unwrap()
        .city_count = Some(3);
    stays(&mut g, &ai);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&HOLDOUT)
        .unwrap()
        .city_count = Some(1);
    for tally in [None, Some([1, 3])] {
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .get_mut(&0)
            .unwrap()
            .religious_conversion = tally;
        stays(&mut g, &ai);
    }
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&0)
        .unwrap()
        .religious_conversion = Some([2, 3]);
    ai.disable_religion_seat_counts_the_pressure();
    stays(&mut g, &ai);
}
