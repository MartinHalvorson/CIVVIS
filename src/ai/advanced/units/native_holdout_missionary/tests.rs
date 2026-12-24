use super::*;
use crate::game::ObservedCityFaith;
use std::sync::Arc;

const OURS: &str = "Buddhism";

fn fixture() -> (Game, AdvancedAi, u32, [u32; 2]) {
    let mut g = Game::new_full(6, 56, 36, 14_181, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let home = g.found_city_for(0, (10, 10), None);
    let pos = (24, 14);
    let city = g.found_city_for(1, pos, None);
    g.turn = 181;
    g.current = 0;
    g.victory_conditions.religious = true;
    g.players[0].religion = Some(OURS.into());
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(OURS.into(), 800.0);
    let target = g.cities.get_mut(&city).unwrap();
    target.pop = 3;
    target.pressure.insert("Islam".into(), 100.0);
    for player in 0..6 {
        Arc::make_mut(&mut g.observed_majority_religion)
            .insert(player, if player == 1 { "Islam" } else { OURS }.into());
    }
    Arc::make_mut(&mut g.host_observed).insert(pos);
    Arc::make_mut(&mut g.observed_city_religion_markers).insert(city);
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        city,
        [
            (None, 0, 150.0),
            (Some("Islam"), 2, 843.543),
            (Some("Judaism"), 0, 141.105),
            (Some(OURS), 1, 600.0),
        ]
        .into_iter()
        .map(|(religion, followers, pressure)| ObservedCityFaith {
            religion: religion.map(str::to_string),
            followers,
            pressure,
            per_turn: 0.0,
        })
        .collect(),
    );
    let neighbors = g.nbrs(pos);
    let scouts = [neighbors[0], neighbors[1]].map(|at| {
        let uid = g.spawn_test_unit("missionary", 0, at);
        let u = g.units.get_mut(&uid).unwrap();
        u.hp = 100;
        u.religion = Some(OURS.into());
        u.charges = 1;
        u.moves_left = 4.0;
        uid
    });
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_last_charge_joins_the_army();
    ai.enable_religion_finishes_majorities();
    ai.enable_religion_seat_counts_the_pressure();
    (g, ai, city, scouts)
}

#[cfg(any())]
fn last_holdout_missionary_cashout_spends_only_one_of_two_kept_charges() {
    let (mut g, ai, _, [first, second]) = fixture();
    assert!(ai.keeps_its_last_charge(&g, 0, first));
    assert!(ai.keeps_its_last_charge(&g, 0, second));
    let before = g.log.len();
    assert!(ai.spend_native_holdout_missionary_charge(&mut g, 0, true));
    assert_eq!(
        g.log.since(before).collect::<Vec<_>>(),
        vec![&(0, Action::Spread { unit: first })]
    );
    assert!(!g.units.contains_key(&first));
    assert_eq!(g.units[&second].charges, 1);
}

#[cfg(any())]
fn a_wounded_missionary_spends_only_if_the_charge_still_flips_the_holdout() {
    let (mut g, ai, _, [first, second]) = fixture();
    g.units.get_mut(&second).unwrap().moves_left = 0.0;
    // After eviction the leading rival has 759.19 pressure. We begin at 600.
    g.units.get_mut(&first).unwrap().hp = 59;
    assert!(!ai.spend_native_holdout_missionary_charge(&mut g, 0, true));
    g.units.get_mut(&first).unwrap().hp = 60;
    assert!(ai.spend_native_holdout_missionary_charge(&mut g, 0, true));
    assert!(!g.units.contains_key(&first));
    assert_eq!(g.units[&second].charges, 1);
}

#[cfg(any())]
fn last_holdout_missionary_cashout_requires_exact_pressure_and_living_majorities() {
    let (g, ai, city, [first, second]) = fixture();
    for case in 0..7 {
        let mut test = g.clone();
        let mut active = ai.clone();
        match case {
            0 => {
                Arc::make_mut(&mut test.observed_majority_religion).remove(&4);
            }
            1 => {
                Arc::make_mut(&mut test.observed_majority_religion).insert(4, "Islam".into());
            }
            2 => {
                Arc::make_mut(&mut test.observed_city_religion_markers).clear();
            }
            3 => {
                Arc::make_mut(&mut test.observed_city_faiths)
                    .get_mut(&city)
                    .unwrap()[1]
                    .pressure = 2400.0;
            }
            4 => {
                test.at_war.insert((0, 1));
            }
            5 => active.disable_last_charge_joins_the_army(),
            6 => {
                test.units.get_mut(&first).unwrap().moves_left = 0.0;
                test.units.get_mut(&second).unwrap().moves_left = 0.0;
            }
            _ => unreachable!(),
        }
        assert!(
            !active.spend_native_holdout_missionary_charge(&mut test, 0, true),
            "case {case}"
        );
        assert_eq!(test.units[&first].charges, 1);
        assert_eq!(test.units[&second].charges, 1);
    }
}
