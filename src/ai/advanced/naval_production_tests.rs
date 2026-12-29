use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn board() -> (Game, AdvancedAi, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 18, 39_980_001, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let city = g.found_city_for(0, (6, 6), None);
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.turn = 133;
    g.max_turns = 250;
    g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("lake");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        city,
        plan,
    )
}

#[cfg(any())]
fn lake_only_cities_refuse_single_hulls_and_formations_even_when_the_host_offers_them() {
    let (mut g, ai, city, plan) = board();
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 100.0);
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("seaport"));
    for item in [
        Item::Unit {
            unit: crate::name!("ironclad"),
        },
        Item::Formation {
            unit: crate::name!("ironclad"),
            formation: 1,
        },
        Item::Formation {
            unit: crate::name!("ironclad"),
            formation: 2,
        },
    ] {
        Arc::make_mut(&mut g.host_buildable)
            .entry(city)
            .or_default()
            .insert(
                Game::production_block_key(&item),
                HostMenuEntry {
                    cost: Some(190.0),
                    turns: Some(1.0),
                },
            );
        assert!(
            g.can_produce(0, city, &item),
            "the native menu permits stranded hulls: {item:?}"
        );
        for threatened in [None, Some(city)] {
            let mut current = plan.clone();
            current.threatened_city = threatened;
            assert_eq!(
                ai.production_value(&g, 0, city, &item, &current, &ai.counts(&g, 0)),
                -10_000.0
            );
        }
    }
    let defender = Item::Unit {
        unit: crate::name!("warrior"),
    };
    assert!(ai.production_value(&g, 0, city, &defender, &plan, &ai.counts(&g, 0)) > -10_000.0);
}

#[cfg(any())]
fn open_water_and_explicit_withholding_keep_naval_production_available() {
    let (mut g, mut ai, city, plan) = board();
    for item in [
        Item::Unit {
            unit: crate::name!("ironclad"),
        },
        Item::Formation {
            unit: crate::name!("ironclad"),
            formation: 1,
        },
    ] {
        ai.base.open_water_navy = false;
        assert!(ai.production_value(&g, 0, city, &item, &plan, &ai.counts(&g, 0)) > -10_000.0);
        ai.base.open_water_navy = true;
        g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("coast");
        assert!(ai.production_value(&g, 0, city, &item, &plan, &ai.counts(&g, 0)) > -10_000.0);
        g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("lake");
    }
}

#[cfg(any())]
fn lakes_do_not_raise_open_water_fleet_demand_or_create_a_coastal_war() {
    let (mut g, mut ai, _, _) = board();
    g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("coast");
    let lake_city = g.found_city_for(0, (12, 6), None);
    g.map.tiles.get_mut(&(13, 6)).unwrap().terrain = crate::name!("lake");
    let rival = g.found_city_for(1, (17, 6), None);
    g.map.tiles.get_mut(&(18, 6)).unwrap().terrain = crate::name!("lake");
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    assert_eq!(ai.base.desired_navy(&g, 0), 1);
    assert!(!ai.base.naval_city_can_launch(&g, lake_city));
    assert!(!ai.base.naval_city_can_launch(&g, rival));
    g.map.tiles.get_mut(&(18, 6)).unwrap().terrain = crate::name!("coast");
    assert_eq!(
        ai.base.desired_navy(&g, 0),
        2,
        "a real coastal war still funds its fleet"
    );
    ai.base.open_water_navy = false;
    assert_eq!(
        ai.base.desired_navy(&g, 0),
        3,
        "the withhold retains the old lake-inclusive budget"
    );
}

#[cfg(any())]
fn inland_cities_can_launch_through_a_completed_open_water_harbor() {
    let (mut g, ai, city, plan) = board();
    let port = (8, 6);
    g.map.tiles.get_mut(&port).unwrap().terrain = crate::name!("coast");
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("harbor"), port);
    assert!(ai.base.naval_city_can_launch(&g, city));
    assert!(ai.base.desired_navy(&g, 0) > 0);
    for item in [
        Item::Unit {
            unit: crate::name!("ironclad"),
        },
        Item::Formation {
            unit: crate::name!("ironclad"),
            formation: 1,
        },
    ] {
        assert!(ai.production_value(&g, 0, city, &item, &plan, &ai.counts(&g, 0)) > -10_000.0);
    }
    g.map.tiles.get_mut(&port).unwrap().terrain = crate::name!("lake");
    assert!(!ai.base.naval_city_can_launch(&g, city));
}

#[cfg(any())]
fn pangaea_planning_caps_land_war_fleet_and_restores_local_naval_defense() {
    let (mut g, mut ai, city, plan) = board();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("coast");
    let port2 = g.found_city_for(0, (10, 6), None);
    g.map.tiles.get_mut(&(11, 6)).unwrap().terrain = crate::name!("coast");
    let port3 = g.found_city_for(0, (10, 12), None);
    g.map.tiles.get_mut(&(11, 12)).unwrap().terrain = crate::name!("coast");
    let rival = g.found_city_for(1, (17, 6), None);
    g.map.tiles.get_mut(&(18, 6)).unwrap().terrain = crate::name!("coast");
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();

    // Base BasicAi still asks for coastal_cities + 1 (4 hulls) on a coastal war,
    // and frozen non-planning controllers keep that historical budget untouched.
    assert_eq!(ai.base.desired_navy(&g, 0), 4);
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Domination);
    frozen.victory_planning = false;
    assert_eq!(frozen.planning_desired_navy(&g, 0), 4);

    // Planning rules on Pangaea cap an uncontested coastal war at 1 hull so
    // ports do not churn out idle ships while fighting on land.
    assert_eq!(ai.planning_desired_navy(&g, 0), 1);
    assert!(ai.base.naval_city_can_launch(&g, port2));
    assert!(ai.base.naval_city_can_launch(&g, port3));
    assert!(ai.base.naval_city_can_launch(&g, rival));

    // Once 1 ship exists, Pangaea planning rules veto additional hulls in
    // peacetime/land wars without the +2 Continents ceiling buffer.
    g.players[0].techs.clear();
    for tech in ["sailing", "shipbuilding", "cartography", "square_rigging"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 40.0);
    let frigate = Item::Unit {
        unit: crate::name!("frigate"),
    };
    assert!(
        ai.production_value(&g, 0, city, &frigate, &plan, &ai.counts(&g, 0)) > -2_000.0,
        "first hull is allowed before the Pangaea 1-ship cap binds"
    );
    g.spawn_test_unit("frigate", 0, (7, 6));
    assert_eq!(
        ai.production_value(&g, 0, city, &frigate, &plan, &ai.counts(&g, 0)),
        -2_000.0
    );

    // A visible enemy warship threatening two ports raises local defense.
    g.spawn_test_unit("frigate", 1, (7, 7));
    g.map.tiles.get_mut(&(7, 7)).unwrap().terrain = crate::name!("coast");
    assert!(ai.planning_desired_navy(&g, 0) >= 2);
    assert!(ai.production_value(&g, 0, city, &frigate, &plan, &ai.counts(&g, 0)) > -2_000.0);

    // Continents keeps the full base fleet budget.
    ai.base.fog_honest_targets = false;
    g.map_script = crate::setup::MapScript::Continents;
    assert_eq!(ai.planning_desired_navy(&g, 0), 4);
}

#[cfg(any())]
fn aircraft_carriers_are_filtered_and_vetoed_on_pangaea_or_without_aircraft() {
    let (mut g, ai, city, plan) = board();
    g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("coast");
    let carrier = Item::Unit {
        unit: crate::name!("aircraft_carrier"),
    };
    let carrier_fleet = Item::Formation {
        unit: crate::name!("aircraft_carrier"),
        formation: 1,
    };

    // On Pangaea, carriers are vetoed even if the player owns aircraft.
    g.map_script = crate::setup::MapScript::Pangaea;
    g.spawn_test_unit("bomber", 0, (6, 6));
    assert_eq!(
        ai.production_value(&g, 0, city, &carrier, &plan, &ai.counts(&g, 0)),
        -2_000.0
    );
    assert_eq!(
        ai.production_value(&g, 0, city, &carrier_fleet, &plan, &ai.counts(&g, 0)),
        -2_000.0
    );
    assert_ne!(
        ai.base.best_naval_unit(&g, 0, city),
        Some(crate::name!("aircraft_carrier"))
    );

    // On Continents, carriers are still vetoed without aircraft, then allowed
    // once aircraft exist and no carrier is owned yet.
    g.map_script = crate::setup::MapScript::Continents;
    g.units.clear();
    assert_eq!(
        ai.production_value(&g, 0, city, &carrier, &plan, &ai.counts(&g, 0)),
        -2_000.0
    );
    g.spawn_test_unit("bomber", 0, (6, 6));
    assert!(ai.production_value(&g, 0, city, &carrier, &plan, &ai.counts(&g, 0)) > -2_000.0);
    g.spawn_test_unit("aircraft_carrier", 0, (7, 6));
    assert_eq!(
        ai.production_value(&g, 0, city, &carrier, &plan, &ai.counts(&g, 0)),
        -2_000.0
    );

    // Frozen non-planning parity: unchanged behavior when planning rules are off.
    g.map_script = crate::setup::MapScript::Pangaea;
    g.units.clear();
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Domination);
    frozen.victory_planning = false;
    assert!(
        frozen.production_value(&g, 0, city, &carrier, &plan, &frozen.counts(&g, 0)) > -2_000.0
    );
}

#[cfg(any())]
fn pangaea_best_naval_unit_spares_coal_when_power_grid_needs_it() {
    let (mut g, ai, city, _) = board();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.map.tiles.get_mut(&(7, 6)).unwrap().terrain = crate::name!("coast");
    g.players[0].techs.clear();
    for tech in [
        "sailing",
        "shipbuilding",
        "cartography",
        "square_rigging",
        "industrialization",
        "steam_power",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 40.0);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 40.0);
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    let pick = ai.base.best_naval_unit(&g, 0, city);
    assert_ne!(
        pick,
        Some(crate::name!("ironclad")),
        "Pangaea ports with a Factory should not pick Coal-upkeep Ironclads over non-Coal hulls"
    );
}
