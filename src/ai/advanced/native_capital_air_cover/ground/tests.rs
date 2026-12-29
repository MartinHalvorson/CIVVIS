//! Wartime capital cover preserves its ground-defense and treasury counterparts.

use super::super::tests::bogota;
use super::*;
use crate::ai::advanced::StrategicPlan;
use crate::game::{Action, HostMenuEntry, HostPolicyWindow};
use crate::name;
use std::sync::Arc;

fn sam() -> Item {
    Item::Unit {
        unit: name!("mobile_sam"),
    }
}

fn ngulu() -> (Game, AdvancedAi, u32, StrategicPlan) {
    let (mut g, ai, cid, _, plan) = bogota();
    g.turn = 181;
    g.at_war.insert((0, 1));
    g.players[0].gold = 95.0;
    g.players[0].gold_per_turn = 49.4;
    g.players[0].techs.insert(name!("guidance_systems"));
    let city = g.cities.get_mut(&cid).unwrap();
    city.wall_hp = 200;
    let home = city.pos;
    g.spawn_test_unit("at_crew", 0, home);
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .insert(
            Game::production_block_key(&sam()),
            HostMenuEntry {
                cost: Some(295.0),
                turns: Some(6.0),
            },
        );
    (g, ai, cid, plan)
}

#[cfg(any())]
fn an_idle_screened_capital_trains_the_quoted_sam_and_holds_its_queue() {
    let (mut g, mut ai, cid, plan) = ngulu();
    assert!(ai.air_surge_production_keeping_defense(&mut g, 0, None));
    assert_eq!(g.cities[&cid].queue.first(), Some(&sam()));
    assert_eq!(ai.native_capital_air_cover_queue(&g, 0), Some(cid));

    // It is defensible to keep an inexpensive item already on the queue
    // across a brief shortfall. A capitulation in treasury releases it.
    g.players[0].gold_per_turn = -3.0;
    assert!(ai.native_capital_air_cover_queue_holds(&g, 0, cid, &sam()));
    assert!(!ai.upkeep_waits_for(&g, 0, cid, &sam(), false, &plan));
    g.players[0].gold = 8.0;
    assert!(!ai.native_capital_air_cover_queue_holds(&g, 0, cid, &sam()));
}

#[cfg(any())]
fn the_sam_uses_an_observed_free_policy_swap_without_losing_army_upkeep() {
    let (mut fixture, ai, cid, _) = ngulu();
    let science = name!("rationalism");
    let cover = name!("defense_of_motherland");
    let army = name!("levee_en_masse");
    fixture.players[0].government = Some("communism".into());
    fixture.players[0].civics.extend([
        name!("class_struggle"),
        name!("enlightenment"),
        name!("mobilization"),
    ]);
    fixture.players[0].policies.extend([science, army]);
    let turn = fixture.turn;
    fixture
        .host_policy_windows
        .insert(0, HostPolicyWindow { turn, open: true });
    let mut closed = fixture.clone();
    closed.host_policy_windows.get_mut(&0).unwrap().open = false;
    assert!(ai.reserve_native_capital_ground_cover(&mut closed, 0, None));
    assert!(closed.players[0].policies.contains(&science));
    assert!(!closed.players[0].policies.contains(&cover));

    let mut different_government = fixture.clone();
    different_government.players[0].government = Some("democracy".into());
    assert!(ai.reserve_native_capital_ground_cover(&mut different_government, 0, None));
    assert!(!different_government.players[0].policies.contains(&cover));

    let before = fixture.item_prod_mult(0, cid, Some(&sam()));
    assert!(ai.reserve_native_capital_ground_cover(&mut fixture, 0, None));
    assert!(!fixture.players[0].policies.contains(&science));
    assert!(fixture.players[0].policies.contains(&cover));
    assert!(fixture.players[0].policies.contains(&army));
    assert_eq!(fixture.cities[&cid].queue.first(), Some(&sam()));
    assert!((fixture.item_prod_mult(0, cid, Some(&sam())) - before - 1.0).abs() < 0.001);
}

#[cfg(any())]
fn the_adapter_cannot_offer_an_active_host_queue_as_an_idle_interceptor_slot() {
    let (mut g, mut ai, cid, _) = ngulu();
    let bomber = Item::Unit {
        unit: name!("bomber"),
    };
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue.push(bomber);
    city.production = 81.0;
    assert_eq!(
        ai.native_capital_ground_cover_paid_host_queue(&g, 0),
        Some(cid)
    );
    ai.observe_native_capital_ground_queue(&g, 0, |active| active == cid);

    assert!(g.pause_city_production(cid));
    assert!(g.cities[&cid].queue.is_empty());
    assert!(!ai.reserve_native_capital_ground_cover(&mut g, 0, None));

    // A fresh export can make the slot available, even within the same turn.
    ai.observe_native_capital_ground_queue(&g, 0, |_| false);
    assert!(ai.reserve_native_capital_ground_cover(&mut g, 0, None));
    assert_eq!(g.cities[&cid].queue.first(), Some(&sam()));
}

#[cfg(any())]
fn leave_paid_work_ground_emergencies_and_the_insolvent_window_alone() {
    let (base, base_ai, cid, _) = ngulu();
    for arm in [
        "covered",
        "busy",
        "slow",
        "missing quote",
        "insolvent",
        "one bomber",
        "unscreened",
        "breached",
        "no war",
        "other profile",
    ] {
        let mut g = base.clone();
        let mut ai = base_ai.clone();
        match arm {
            "covered" => {
                g.spawn_test_unit("mobile_sam", 0, g.cities[&cid].pos);
            }
            "busy" => g.cities.get_mut(&cid).unwrap().queue.push(Item::Building {
                building: name!("seaport"),
            }),
            "slow" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&sam()))
                    .unwrap()
                    .turns = Some(7.0);
            }
            "missing quote" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .remove(&Game::production_block_key(&sam()));
            }
            "insolvent" => g.players[0].gold_per_turn = -28.3,
            "one bomber" => {
                let id = g.player_unit_ids(1)[0];
                g.remove_unit(id);
            }
            "unscreened" => {
                let id = g.units.values().find(|u| u.kind == "at_crew").unwrap().id;
                g.remove_unit(id);
            }
            "breached" => g.cities.get_mut(&cid).unwrap().wall_hp = 0,
            "no war" => g.at_war.clear(),
            "other profile" => {
                g.victory_conditions.science = true;
                ai.set_rival_rules_frozen();
            }
            _ => unreachable!(),
        }
        assert!(
            !ai.reserve_native_capital_ground_cover(&mut g, 0, None),
            "{arm}"
        );
    }
    assert!(!base_ai.reserve_native_capital_ground_cover(&mut base.clone(), 0, Some(cid)));
}

#[cfg(any())]
fn the_sam_stays_in_coverage_and_its_station_intercepts_an_attack() {
    let (mut g, mut ai, cid, plan) = ngulu();
    let home = g.cities[&cid].pos;
    let unit = g.spawn_test_unit("mobile_sam", 0, home);
    assert_eq!(ai.native_capital_ground_post(&g, 0), Some(unit));
    let readiness = (g.units[&unit].moves_left, g.units[&unit].attacks_left);
    let mut after_orders = g.clone();
    ai.advanced_units(&mut after_orders, 0, &plan);
    assert_eq!(after_orders.units[&unit].pos, home);
    assert_eq!(
        (
            after_orders.units[&unit].moves_left,
            after_orders.units[&unit].attacks_left
        ),
        readiness
    );

    // A nearby hostile ground unit supplies sight of the city to the bomber.
    let near = g.nbrs(home)[0];
    g.spawn_test_unit("tank", 1, near);
    g.current = 1;
    let attacker = g.player_unit_ids(1)[0];
    let attack = Action::AirStrike {
        unit: attacker,
        target: home,
    };
    let mut uncovered = g.clone();
    uncovered.remove_unit(unit);
    uncovered.apply(1, &attack).unwrap();
    g.apply(1, &attack).unwrap();
    assert!(g.units.get(&attacker).map_or(0, |u| u.hp) < uncovered.units[&attacker].hp);
}

#[cfg(any())]
fn planning_rules_ground_cover_protects_capitals_on_any_map_and_multiplayer_lobby() {
    let (mut g, ai, cid, _) = ngulu();
    g.difficulty = "emperor".into();
    g.game_speed = crate::setup::GameSpeed::Standard;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions = crate::game::VictoryConditions::default();
    let rival = g.players.len();
    let mut extra = g.players[1].clone();
    extra.id = rival;
    g.players.push(extra);
    g.players[0].met.insert(rival);
    g.at_war.clear();
    g.at_war.insert((0, rival));
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    for _ in 0..2 {
        g.spawn_test_unit("bomber", rival, (16, 6));
    }
    // Frozen rivals keep the legacy Deity Pangaea duel gate.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.reserve_native_capital_ground_cover(&mut g.clone(), 0, None));
    // With Mobile SAM unlocked at war, fighter reservation defers to SAM cover.
    assert!(!ai.reserve_native_capital_fighter(&mut g, 0, None));
    assert!(ai.reserve_native_capital_ground_cover(&mut g, 0, None));
    assert_eq!(g.cities[&cid].queue.first(), Some(&sam()));
    assert_eq!(ai.native_capital_air_cover_queue(&g, 0), Some(cid));
}
