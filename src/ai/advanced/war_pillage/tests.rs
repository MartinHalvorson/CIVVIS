//! Unit tests for general wartime tactical and economic pillaging (`war_pillage`).

use super::*;
use crate::game::{Action, Game};
use std::collections::BTreeSet;

fn war_board() -> (Game, Pos, Pos) {
    let mut g = Game::new_full(2, 24, 16, 42_101, 250, 0, false);
    g.turn = 60;
    g.world_era = 2;
    for pid in 0..2 {
        g.current = pid;
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
    }
    g.current = 0;
    let p0_city = g.cities[&g.player_city_ids(0)[0]].pos;
    let p1_city = g.cities[&g.player_city_ids(1)[0]].pos;
    // Clear starting combat units so each test controls exact threats.
    let to_remove: Vec<u32> = g.units.keys().copied().collect();
    for uid in to_remove {
        g.remove_unit(uid);
    }
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let c1_id = g.player_city_ids(1)[0];
    let ring: Vec<Pos> = g.nbrs(p1_city).to_vec();
    for pos in ring.iter().copied().chain(std::iter::once(p1_city)) {
        g.players[0].explored.insert(pos);
        g.players[0].turn_visible.insert(pos);
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            if pos != p1_city && !g.rules.is_water(tile) {
                tile.owner_city = Some(c1_id);
                tile.terrain = crate::name!("grassland");
                tile.feature = None;
                tile.hills = false;
                tile.improvement = None;
                tile.district = None;
                tile.pillaged = false;
            }
        }
    }
    (g, p0_city, p1_city)
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 60,
    }
}

#[test]
fn non_domination_unit_pillages_hostile_campus_for_science() {
    let (mut g, _, enemy_city) = war_board();
    let campus_pos = g
        .nbrs(enemy_city)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .unwrap();
    let enemy_cid = g.player_city_ids(1)[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&enemy_cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    let knight = g.spawn_unit("knight", 0, campus_pos);
    g.units.get_mut(&knight).unwrap().hp = 100;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let before_overflow = g.players[0].research_overflow;
    let _reserved = ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());

    assert!(
        g.map.get(campus_pos).unwrap().pillaged,
        "Science-lane Knight standing on a safe hostile Campus should pillage it"
    );
    assert!(
        g.players[0].research_overflow > before_overflow,
        "pillaging the hostile Campus should grant Science overflow"
    );
}

#[test]
fn full_hp_unit_saves_heal_only_farm_while_wounded_unit_pillages_to_heal() {
    let (mut g, _, enemy_city) = war_board();
    let farm_pos = g
        .nbrs(enemy_city)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .unwrap();
    g.map.tiles.get_mut(&farm_pos).unwrap().improvement = Some(crate::name!("farm"));
    let unit = g.spawn_unit("swordsman", 0, farm_pos);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    // Full HP: save the Farm for wounded allies.
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert!(
        !g.map.get(farm_pos).unwrap().pillaged,
        "full-HP soldier should not waste a heal-only Farm"
    );

    // Wounded: pillage the Farm to restore +50 HP.
    g.units.get_mut(&unit).unwrap().hp = 45;
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert!(
        g.map.get(farm_pos).unwrap().pillaged,
        "wounded soldier should pillage the hostile Farm for +50 HP"
    );
    assert_eq!(g.units[&unit].hp, 95);
}

#[test]
fn step_raid_walks_only_on_live_host_board_and_pillages_same_turn_in_sim() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let start = land[0];
    let campus_pos = land[1];
    let enemy_cid = g.player_city_ids(1)[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&enemy_cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);

    // Clone for host-board verification.
    let mut live_g = g.clone();
    std::sync::Arc::make_mut(&mut live_g.host_observed).insert(campus_pos);
    std::sync::Arc::make_mut(&mut live_g.host_observed).insert(start);

    // 4-move Knight can step 1 tile (1 move) and pillage (3 moves) on the same turn.
    let sim_knight = g.spawn_unit("knight", 0, start);
    let live_knight = live_g.spawn_unit("knight", 0, start);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert_eq!(g.units[&sim_knight].pos, campus_pos);
    assert!(
        g.map.get(campus_pos).unwrap().pillaged,
        "simulator Knight with 4 moves should step onto the Campus and pillage it same turn"
    );

    let mut live_ai = AdvancedAi::targeting(VictoryTarget::Science);
    let reserved = live_ai.plan_war_pillaging(&mut live_g, 0, &plan(), &BTreeSet::new());
    assert_eq!(live_g.units[&live_knight].pos, campus_pos);
    assert!(
        !live_g.map.get(campus_pos).unwrap().pillaged,
        "live host frame must walk onto the Campus first without queuing PILLAGE behind MOVE_TO"
    );
    assert!(reserved.contains(&live_knight));
}

#[test]
fn skips_pillage_when_destination_is_in_lethal_enemy_fire() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let start = land[0];
    let mine_pos = land[1];
    g.map.tiles.get_mut(&mine_pos).unwrap().improvement = Some(crate::name!("mine"));
    let guard_pos = g
        .nbrs(mine_pos)
        .into_iter()
        .find(|p| {
            *p != start && *p != enemy_city && g.map.get(*p).is_some_and(|t| !g.rules.is_water(t))
        })
        .unwrap();
    g.players[0].explored.insert(guard_pos);
    g.players[0].turn_visible.insert(guard_pos);
    g.spawn_unit("infantry", 1, guard_pos);
    let horse = g.spawn_unit("horseman", 0, start);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert_eq!(
        g.units[&horse].pos, start,
        "Horseman must not walk into lethal Infantry fire to pillage a Mine"
    );
    assert!(!g.map.get(mine_pos).unwrap().pillaged);
}

#[test]
fn does_not_divert_melee_adjacent_to_capturable_enemy_city() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let start = land[0];
    let enemy_cid = g.player_city_ids(1)[0];
    g.cities.get_mut(&enemy_cid).unwrap().hp = 20;
    g.cities.get_mut(&enemy_cid).unwrap().wall_hp = 0;
    g.map.tiles.get_mut(&start).unwrap().improvement = Some(crate::name!("mine"));
    let knight = g.spawn_unit("knight", 0, start);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let reserved = ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert!(
        !g.map.get(start).unwrap().pillaged && !reserved.contains(&knight),
        "melee unit adjacent to a breached 20-HP enemy city must stay free to capture it"
    );
}

#[test]
fn naval_raider_performs_coastal_raid_on_adjacent_hostile_mine() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let target = land[0];
    let sea_pos = land[1];
    g.map.tiles.get_mut(&target).unwrap().improvement = Some(crate::name!("mine"));
    g.map.tiles.get_mut(&sea_pos).unwrap().terrain = crate::name!("coast");
    g.map.tiles.get_mut(&sea_pos).unwrap().owner_city = None;
    let privateer = g.spawn_unit("privateer", 0, sea_pos);
    let before_gold = g.players[0].gold;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());

    assert!(
        g.map.get(target).unwrap().pillaged,
        "Privateer adjacent to a hostile coastal Mine should CoastalRaid it"
    );
    assert!(g.players[0].gold > before_gold);
    assert_eq!(g.units[&privateer].pos, sea_pos);
}

#[test]
fn never_pillages_barbarian_camp_or_peaceful_neighbor() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let camp_pos = land[0];
    g.map.tiles.get_mut(&camp_pos).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    g.map.tiles.get_mut(&camp_pos).unwrap().owner_city = None;
    let _unit = g.spawn_unit("knight", 0, camp_pos);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert!(
        !g.map.get(camp_pos).unwrap().pillaged,
        "barbarian camps belong to camp clearing, not war_pillage"
    );
    // Peace check: make peace and verify no hostile pillage runs.
    let mine_pos = land[1];
    g.map.tiles.get_mut(&mine_pos).unwrap().improvement = Some(crate::name!("mine"));
    let _unit2 = g.spawn_unit("knight", 0, mine_pos);
    g.turn = 75;
    g.apply(0, &Action::MakePeace { player: 1 }).unwrap();
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert!(!g.map.get(mine_pos).unwrap().pillaged);
}

#[test]
fn ranged_units_and_recovery_never_step_raid() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let start = land[0];
    let campus_pos = land[1];
    let enemy_cid = g.player_city_ids(1)[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&enemy_cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);

    // A fragile ranged Archer must never step-raid onto an enemy Campus.
    let archer = g.spawn_unit("archer", 0, start);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert_eq!(
        g.units[&archer].pos, start,
        "ranged unit must not leave formation for a step-raid"
    );
    assert!(!g.map.get(campus_pos).unwrap().pillaged);

    // Even a fast Knight must not step-raid while the empire is in Recovery.
    g.remove_unit(archer);
    let knight = g.spawn_unit("knight", 0, start);
    let mut recovery = plan();
    recovery.strategy = GrandStrategy::Recovery;
    ai.plan_war_pillaging(&mut g, 0, &recovery, &BTreeSet::new());
    assert_eq!(
        g.units[&knight].pos, start,
        "Recovery strategy must keep units for home defense rather than step-raiding"
    );
    assert!(!g.map.get(campus_pos).unwrap().pillaged);
}

#[test]
fn wait_turn_step_raid_skips_tile_near_enemy_city_center() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let start = land[0];
    let campus_pos = land[1];
    let enemy_cid = g.player_city_ids(1)[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&enemy_cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    // 2-MP Swordsman cannot step onto `campus_pos` (1 MP) and pillage (3 MP)
    // same turn; sitting exposed 1 tile from an enemy city must be refused.
    let swordsman = g.spawn_unit("swordsman", 0, start);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());
    assert_eq!(
        g.units[&swordsman].pos, start,
        "slow unit must not walk-and-wait on a tile adjacent to an enemy city"
    );
}

#[test]
fn battle_planner_positioned_unit_still_pillages_in_place_without_moving() {
    let (mut g, _, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let campus_pos = land[0];
    let other_pos = land[1];
    let enemy_cid = g.player_city_ids(1)[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&enemy_cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    g.map.tiles.get_mut(&other_pos).unwrap().improvement = Some(crate::name!("mine"));

    let on_campus = g.spawn_unit("knight", 0, campus_pos);
    let beside_mine = g.spawn_unit("knight", 0, land[2]);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.battle_planner_ordered.insert(on_campus);
    ai.battle_planner_ordered.insert(beside_mine);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());

    assert!(
        g.map.get(campus_pos).unwrap().pillaged,
        "battle-planner positioned unit standing on a safe Campus should pillage in place"
    );
    assert_eq!(
        g.units[&beside_mine].pos, land[2],
        "battle-planner positioned unit must NOT move off its chosen tile to step-raid"
    );
}

#[test]
fn depredation_cavalry_strips_developed_district_in_one_turn_in_sim() {
    let (mut g, _, enemy_city) = war_board();
    let campus_pos = g
        .nbrs(enemy_city)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .unwrap();
    let enemy_cid = g.player_city_ids(1)[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    {
        let city = g.cities.get_mut(&enemy_cid).unwrap();
        city.districts.insert(crate::name!("campus"), campus_pos);
        city.buildings.push(crate::name!("library"));
        city.buildings.push(crate::name!("university"));
    }
    let courser = g.spawn_unit("courser", 0, campus_pos);
    g.units
        .get_mut(&courser)
        .unwrap()
        .promotions
        .insert(crate::name!("depredation"));
    g.units.get_mut(&courser).unwrap().moves_left = 5.0;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.plan_war_pillaging(&mut g, 0, &plan(), &BTreeSet::new());

    let city = &g.cities[&enemy_cid];
    assert!(
        city.pillaged_buildings
            .contains(&crate::name!("university")),
        "Depredation cavalry should strip the University"
    );
    assert!(
        city.pillaged_buildings.contains(&crate::name!("library")),
        "Depredation cavalry should strip the Library in the same turn"
    );
    assert!(
        g.map.get(campus_pos).unwrap().pillaged,
        "Depredation cavalry should pillage the Campus district tile in the same turn"
    );
}

#[test]
fn distant_raider_still_pillages_when_far_home_city_is_threatened() {
    let (mut g, p0_city, enemy_city) = war_board();
    let land: Vec<Pos> = g
        .nbrs(enemy_city)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .collect();
    let start = land[0];
    let campus_pos = land[1];
    let enemy_cid = g.player_city_ids(1)[0];
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&enemy_cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    let knight = g.spawn_unit("knight", 0, start);

    // Only run the distance assertion when the spawned capitals are >8 tiles apart.
    if g.wdist(start, p0_city) > THREATENED_HOME_RAID_GUARD_RADIUS {
        let mut p = plan();
        p.threatened_city = Some(g.player_city_ids(0)[0]);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.plan_war_pillaging(&mut g, 0, &p, &BTreeSet::new());
        assert!(
            g.map.get(campus_pos).unwrap().pillaged,
            "expeditionary Knight far from a threatened home city should still raid the hostile Campus"
        );
        assert_eq!(g.units[&knight].pos, campus_pos);
    }
}
