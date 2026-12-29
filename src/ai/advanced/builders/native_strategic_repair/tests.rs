use super::*;
use crate::game::{HostUnitFacts, HostUnitUpgrade, HostUnitUpgradeResource, VictoryConditions};
use crate::setup::{GameSpeed, MapScript};
use std::sync::Arc;

fn iron() -> Name {
    crate::name!("iron")
}

fn fixture() -> (Game, AdvancedAi, u32, u32, Pos) {
    // No generated camps or their armed escorts on this otherwise safe board.
    let mut g = Game::new_full(2, 25, 20, 220716, 250, 0, false);
    for owner in [0, 1] {
        for uid in g.player_unit_ids(owner) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
        tile.flooded = false;
        tile.submerged = false;
        tile.river_edges = [false; 6];
        tile.cliff_edges = [false; 6];
    }
    let home = (8, 8);
    g.found_city_for(0, home, None);
    g.found_city_for(1, (18, 12), None);
    let cid = g.player_city_ids(0)[0];
    let mine = (10, 8);
    {
        let t = g.map.tiles.get_mut(&mine).unwrap();
        t.resource = Some(iron());
        t.improvement = Some(crate::name!("mine"));
        t.pillaged = true;
        t.owner_city = Some(cid);
    }
    let owned = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
    if !owned.contains(&mine) {
        owned.push(mine);
    }
    g.game_speed = GameSpeed::Online;
    g.map_script = MapScript::Pangaea;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.at_war.insert((0, 1));
    g.host_observed = Arc::new(g.wdisk(home, 9).into_iter().collect());
    g.players[0].techs.extend([
        crate::name!("bronze_working"),
        crate::name!("iron_working"),
        crate::name!("apprenticeship"),
    ]);
    g.players[0].strategic_resources.insert(iron(), 10.0);
    Arc::make_mut(&mut g.observed_strategic_income_adjustments)
        .insert(0, BTreeMap::from([(iron(), 0.0)]));
    g.replace_host_unit_resource_prices(BTreeMap::from([(
        cid,
        BTreeMap::from([(
            Game::production_block_key(&Item::Unit {
                unit: crate::name!("man_at_arms"),
            }),
            10.0,
        )]),
    )]));
    let army = g.spawn_test_unit("man_at_arms", 0, (9, 7));
    let worker = g.spawn_test_unit("builder", 0, home);
    g.units.get_mut(&worker).unwrap().charges = 1;
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        worker,
        army,
        mine,
    )
}

#[cfg(any())]
fn a_builder_short_of_movement_stays_next_to_the_mine_then_repairs_it() {
    for step in [
        AdvancedAi::planning_strategic_repair_step,
        AdvancedAi::native_war_strategic_repair_step,
    ] {
        let (mut g, mut ai, worker, _, mine) = fixture();
        g.map.tiles.get_mut(&mine).unwrap().hills = true;
        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        let foot = g.units[&worker].pos;
        assert_eq!(g.wdist(foot, mine), 1);
        g.units.get_mut(&worker).unwrap().moves_left = 1.0;
        assert!(g.step_movement_shortfall(worker, mine).is_some());

        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        assert!(ai.base.is_waiting(&g, worker));
        assert_eq!(ai.builder_targets.get(&worker), Some(&mine));
        assert_eq!(g.units[&worker].pos, foot);
        assert!(g.map.tiles[&mine].pillaged);

        g.turn += 1;
        g.units.get_mut(&worker).unwrap().moves_left = 2.0;
        assert!(!ai.base.is_waiting(&g, worker));
        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        assert_eq!(g.units[&worker].pos, mine);
        assert!(g.map.tiles[&mine].pillaged);
        g.turn += 1;
        g.units.get_mut(&worker).unwrap().moves_left = 2.0;
        assert_eq!(step(&mut ai, &mut g, 0, worker), Some(true));
        assert!(!g.map.tiles[&mine].pillaged);
        assert_eq!(g.units[&worker].charges, 1);
        assert!(!ai.builder_targets.contains_key(&worker));
    }
}

#[cfg(any())]
fn waiting_for_a_repair_does_not_override_a_new_threat() {
    let (mut g, mut ai, worker, _, mine) = fixture();
    g.map.tiles.get_mut(&mine).unwrap().hills = true;
    assert_eq!(
        ai.planning_strategic_repair_step(&mut g, 0, worker),
        Some(true)
    );
    g.units.get_mut(&worker).unwrap().moves_left = 1.0;
    assert_eq!(
        ai.planning_strategic_repair_step(&mut g, 0, worker),
        Some(true)
    );
    assert!(ai.base.is_waiting(&g, worker));
    let foot = g.units[&worker].pos;

    g.turn += 1;
    g.units.get_mut(&worker).unwrap().moves_left = 2.0;
    g.spawn_test_unit("warrior", 1, (10, 7));
    assert_eq!(ai.planning_strategic_repair_step(&mut g, 0, worker), None);
    assert!(!ai.base.is_waiting(&g, worker));
    assert_eq!(g.units[&worker].pos, foot);
    assert!(g.map.tiles[&mine].pillaged);
}

#[cfg(any())]
fn one_nearby_builder_repairs_the_mine_without_spending_its_last_charge() {
    let (mut g, mut ai, worker, _, mine) = fixture();
    let distant = g.spawn_test_unit("builder", 0, (7, 8));
    assert!(g.is_at_war(0, 1));
    assert_eq!(crate::mirror::modeled_major_player_count(&g), 2);
    assert_eq!(g.strategic_resource_rate(0, iron().as_str()), 0.0);
    assert_eq!(g.repairable_improvement_owner(mine), Some(0));
    assert!(AdvancedAi::native_war_has_low_army_supply(&g, 0, iron()));
    assert_eq!(
        g.units.len(),
        3,
        "no generated threats or civilian blockers"
    );
    assert!(g.host_observed.contains(&g.units[&worker].pos));
    assert!(g.host_observed.contains(&mine));
    assert_eq!(g.route_preview(worker, mine).unwrap().len(), 2);
    assert_eq!(
        ai.native_war_repair_delegate(&g, 0, mine)
            .map(|(_, _, id)| id),
        Some(worker)
    );
    assert_eq!(
        ai.native_war_strategic_repair_step(&mut g, 0, distant),
        None
    );
    assert_eq!(
        ai.native_war_strategic_repair_step(&mut g, 0, worker),
        Some(true)
    );
    assert_eq!(ai.builder_targets.get(&worker), Some(&mine));
    assert_eq!(g.wdist(g.units[&worker].pos, mine), 1);
    g.units.get_mut(&worker).unwrap().moves_left = 2.0;
    assert_eq!(
        ai.native_war_strategic_repair_step(&mut g, 0, worker),
        Some(true)
    );
    assert_eq!(g.units[&worker].pos, mine);
    g.units.get_mut(&worker).unwrap().moves_left = 2.0;
    assert_eq!(
        ai.native_war_strategic_repair_step(&mut g, 0, worker),
        Some(true)
    );
    assert_eq!(g.units[&worker].charges, 1);
    assert!(!g.map.tiles[&mine].pillaged);
    assert_eq!(g.strategic_resource_rate(0, iron().as_str()), 2.0);
    assert!(!ai.builder_targets.contains_key(&worker));
    assert_eq!(
        ai.native_war_strategic_repair_step(&mut g, 0, distant),
        None
    );
}

#[cfg(any())]
fn nearby_hostiles_and_unknown_or_adequate_supply_do_not_redirect_the_builder() {
    for case in [
        "peace",
        "ample stock",
        "income already restored",
        "no native income",
        "no native stockpile",
        "no native bill",
        "no fielded demand",
        "hidden mine",
        "flooded mine",
        "enemy near mine",
        "foreign mine",
        "worker reserved",
        "other profile",
    ] {
        let (mut g, mut ai, worker, army, mine) = fixture();
        match case {
            "peace" => g.at_war.clear(),
            "ample stock" => {
                g.players[0].strategic_resources.insert(iron(), 11.0);
            }
            "income already restored" => {
                Arc::make_mut(&mut g.observed_strategic_income_adjustments)
                    .insert(0, BTreeMap::from([(iron(), 2.0)]));
            }
            "no native income" => {
                Arc::make_mut(&mut g.observed_strategic_income_adjustments).clear()
            }
            "no native stockpile" => g.players[0].strategic_resources.clear(),
            "no native bill" => Arc::make_mut(&mut g.host_unit_resource_prices).clear(),
            "no fielded demand" => g.remove_unit(army),
            "hidden mine" => {
                Arc::make_mut(&mut g.host_observed).remove(&mine);
            }
            "flooded mine" => g.map.tiles.get_mut(&mine).unwrap().flooded = true,
            "enemy near mine" => {
                g.spawn_test_unit("warrior", 1, (10, 7));
            }
            "foreign mine" => {
                let rival = g.player_city_ids(1)[0];
                g.map.tiles.get_mut(&mine).unwrap().owner_city = Some(rival);
            }
            "worker reserved" => {
                let other = g.spawn_test_unit("builder", 0, (6, 8));
                ai.builder_targets.insert(other, mine);
            }
            "other profile" => g.victory_conditions.religious = true,
            _ => unreachable!(),
        }
        assert!(g.map.tiles[&mine].pillaged);
        assert_eq!(
            ai.native_war_strategic_repair_step(&mut g, 0, worker),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn a_funded_native_upgrade_is_also_current_military_demand() {
    let (mut g, mut ai, worker, army, _) = fixture();
    g.remove_unit(army);
    let old = g.spawn_test_unit("warrior", 0, (8, 8));
    g.players[0].gold = 150.0;
    Arc::make_mut(&mut g.host_unit_facts).insert(
        old,
        HostUnitFacts {
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("man_at_arms")),
                cost: Some(100.0),
                resources: Some(HostUnitUpgradeResource {
                    resource: Some(iron()),
                    cost: 10.0,
                }),
                blocked: None,
            }),
            ..Default::default()
        },
    );
    assert!(AdvancedAi::native_war_has_low_army_supply(&g, 0, iron()));
    assert_eq!(
        ai.native_war_strategic_repair_step(&mut g, 0, worker),
        Some(true)
    );
}
