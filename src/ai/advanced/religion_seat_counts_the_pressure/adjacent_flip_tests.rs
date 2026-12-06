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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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
