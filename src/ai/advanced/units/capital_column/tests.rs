//! A two-base air bridge and a field army outside the capital's assault ring.

use super::*;
use crate::hex::offset_to_axial as at;

fn march(players: usize) -> (Game, AdvancedAi, StrategicPlan, u32, u32, u32) {
    let mut g = Game::new_full(players, 44, 24, 525_014, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.resource = None;
        tile.feature = None;
    }
    g.current = 0;
    g.turn = 140;
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.found_city_for(0, at(4, 10), None);
    g.found_city_for(0, at(10, 10), None);
    let city = g.found_city_for(1, at(20, 10), None);
    let town = g.found_city_for(1, at(18, 16), None);
    if players > 2 {
        g.found_city_for(2, at(34, 10), None);
    }
    let taker = g.spawn_test_unit("tank", 0, at(12, 10));
    g.spawn_test_unit("bomber", 0, at(10, 10));
    let rear = g.spawn_test_unit("bomber", 0, at(4, 10));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(town),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, ai, plan, city, taker, rear)
}

#[cfg(any())]
fn an_existing_war_gets_a_common_objective_and_a_safe_step() {
    let (mut g, ai, plan, city, taker, _) = march(2);
    let target = g.cities[&city].pos;
    let old = g.wdist(g.units[&taker].pos, target);
    let col = ai.capital_column(&g, 0, &plan).unwrap();
    assert_eq!(col.orders.target_city, Some(city));
    assert_ne!(plan.target_city, Some(city));
    let already = BTreeSet::from([taker]);
    assert!(ai.advance_column(&mut g, 0, &col, &already).is_empty());
    assert_eq!(
        ai.advance_column(&mut g, 0, &col, &BTreeSet::new()),
        already
    );
    assert!(g.wdist(g.units[&taker].pos, target) < old);
    assert!(g
        .log
        .since(0)
        .any(|(seat, a)| *seat == 0 && matches!(a, Action::MoveTo{unit,..} if *unit==taker)));
}

#[cfg(any())]
fn no_crossing_of_fog_peace_home_orders_or_a_blocked_ring() {
    let (game, original, initial, city, taker, rear) = march(2);
    assert!(original.capital_column(&game, 0, &initial).is_some());
    for case in [
        "peace", "fog", "guard", "recovery", "threat", "forced", "no wing", "hurt", "no path",
        "disabled", "off",
    ] {
        let (mut g, mut ai, mut plan) = (game.clone(), original.clone(), initial.clone());
        match case {
            "peace" => {
                g.at_war.remove(&(0, 1));
            }
            "fog" => {
                g.players[0].explored.remove(&g.cities[&city].pos);
            }
            "guard" => {
                ai.settler_guards.insert(99, taker);
            }
            "recovery" => plan.strategy = GrandStrategy::Recovery,
            "threat" => plan.threatened_city = Some(g.player_city_ids(0)[0]),
            "forced" => ai.forced_target_player = Some(1),
            "no wing" => {
                g.remove_unit(rear);
            }
            "hurt" => g.units.get_mut(&taker).unwrap().hp = 45,
            "no path" => {
                for p in g.nbrs(g.cities[&city].pos) {
                    g.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("mountain");
                }
            }
            "disabled" => g.victory_conditions.domination = false,
            "off" => ai.disable_air_surge_2(),
            _ => unreachable!(),
        }
        assert!(ai.capital_column(&g, 0, &plan).is_none(), "{case}");
    }
}

#[cfg(any())]
fn another_lane_only_sends_the_column_for_the_winning_capital() {
    for players in [2, 3] {
        let (g, mut ai, plan, _, _, _) = march(players);
        ai.retarget(VictoryTarget::Science);
        assert_eq!(ai.capital_column(&g, 0, &plan).is_some(), players == 2);
    }
}

#[cfg(any())]
fn a_free_base_slot_is_used_once_and_existing_orders_stand() {
    let (mut g, ai, plan, city, _, rear) = march(2);
    let col = ai.capital_column(&g, 0, &plan).unwrap();
    let empty = BTreeSet::new();
    assert!(ai.rebase_column(&mut g, 0, &col, &empty).is_empty());
    let pad = at(13, 14);
    g.found_city_for(0, pad, None);
    assert!(ai
        .rebase_column(&mut g, 0, &col, &BTreeSet::from([rear]))
        .is_empty());
    let spare = at(4, 16);
    g.found_city_for(0, spare, None);
    let another = g.spawn_test_unit("bomber", 0, spare);
    let col = ai.capital_column(&g, 0, &plan).unwrap();
    let order = Action::AirRebase {
        unit: rear,
        to: pad,
    };
    assert!(g.legal_doctrine_actions(0, rear).contains(&order));
    assert!(g
        .legal_doctrine_actions(0, another)
        .contains(&Action::AirRebase {
            unit: another,
            to: pad
        }));
    assert_eq!(
        ai.rebase_column(&mut g, 0, &col, &empty),
        BTreeSet::from([rear])
    );
    assert_eq!(g.units[&rear].pos, pad);
    assert!(g.wdist(pad, g.cities[&city].pos) <= g.unit_attack_range(rear));
    assert_eq!(g.units[&another].pos, spare);
}

#[cfg(any())]
fn the_existing_assault_took_it_first() {
    let (mut g, ai, plan, city, _, _) = march(2);
    let col = ai.capital_column(&g, 0, &plan).unwrap();
    g.cities.get_mut(&city).unwrap().owner = 0;
    assert!(ai
        .advance_column(&mut g, 0, &col, &BTreeSet::new())
        .is_empty());
    assert!(ai
        .rebase_column(&mut g, 0, &col, &BTreeSet::new())
        .is_empty());
}

#[cfg(any())]
fn a_nearly_finished_town_keeps_the_army_until_the_breach_is_closed() {
    let (mut g, ai, plan, city, _, _) = march(3);
    assert_eq!(ai.capital_column(&g, 0, &plan).unwrap().city, city);
    g.cities.get_mut(&plan.target_city.unwrap()).unwrap().hp = 30;
    assert!(ai.capital_column(&g, 0, &plan).is_none());
}

#[cfg(any())]
fn the_closer_warrior_cannot_survive_the_last_attack() {
    let (mut g, ai, plan, city, taker, _) = march(2);
    let weak = g.spawn_test_unit("warrior", 0, at(17, 10));
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(city, 80.0);
    let (attack, defense) = g.city_melee_exchange_strengths(weak, city).unwrap();
    assert!(
        g.units[&weak].hp - AdvancedAi::breach_rolls(&g, defense, attack).1
            < ai.air_assault_retained_hp()
    );
    assert_eq!(ai.capital_column(&g, 0, &plan).unwrap().takers, vec![taker]);
    g.remove_unit(taker);
    assert!(ai.capital_column(&g, 0, &plan).is_none());
}

#[cfg(any())]
fn keep_the_centres_of_the_home_capital_and_an_occupied_town() {
    let (mut g, ai, plan, _, taker, _) = march(2);
    g.remove_unit(taker);
    g.spawn_test_unit("tank", 0, at(4, 10));
    let occupied = g.city_at(at(10, 10)).unwrap();
    g.cities.get_mut(&occupied).unwrap().occupied_from = Some(1);
    g.spawn_test_unit("tank", 0, at(10, 10));
    assert!(ai.capital_column(&g, 0, &plan).is_none());
    g.cities.get_mut(&occupied).unwrap().occupied_from = None;
    assert!(ai.capital_column(&g, 0, &plan).is_some());
}

#[cfg(any())]
fn the_match_winning_attack_respects_the_forward_bases_loyalty_even_after_a_lane_change() {
    let (mut g, mut ai, plan, _, _, rear) = march(2);
    ai.retarget(VictoryTarget::Science);
    let pad = at(13, 14);
    let base = g.found_city_for(0, pad, None);
    let col = ai.capital_column(&g, 0, &plan).unwrap();
    let order = Action::AirRebase {
        unit: rear,
        to: pad,
    };
    std::sync::Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(base, -17.0);
    g.cities.get_mut(&base).unwrap().loyalty = 34.0;
    assert!(g.legal_doctrine_actions(0, rear).contains(&order));
    assert!(ai
        .rebase_column(&mut g, 0, &col, &BTreeSet::new())
        .is_empty());
    g.cities.get_mut(&base).unwrap().loyalty = 35.0;
    assert_eq!(
        ai.rebase_column(&mut g, 0, &col, &BTreeSet::new()),
        BTreeSet::from([rear])
    );
}
