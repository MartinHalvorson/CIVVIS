//! Tests for `siege-assault-turn-solver`.

use super::*;
use crate::ai::advanced::siege_train::ring_state;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::name;

fn flat_war_board() -> (Game, Pos, Pos) {
    let mut g = Game::new_full(2, 22, 16, 77_101, 80, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
    }
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.current = 0;

    let enemy_pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.wdisk(*p, 4).len() == 61)
        .expect("inland center");
    let home_pos = g
        .wdisk(enemy_pos, 6)
        .into_iter()
        .find(|p| g.wdist(*p, enemy_pos) == 6)
        .expect("home site 6 tiles away");

    g.found_city_for(0, home_pos, Some("Home".to_string()));
    g.found_city_for(1, enemy_pos, Some("Bastion".to_string()));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[1].explored.extend(g.map.tiles.keys().copied());
    (g, home_pos, enemy_pos)
}

fn conquest_plan(g: &Game, target_city: Pos) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: g.city_at(target_city),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    }
}

#[test]
fn gene_ships_off_and_is_registered_in_genes_table() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.siege_assault_turn_solver);
    assert!(!AdvancedAi::legacy().siege_assault_turn_solver);
    let gene = super::super::GENES
        .iter()
        .find(|gene| gene.tag == "siege-assault-turn-solver")
        .expect("siege-assault-turn-solver registered");
    (gene.enable)(&mut ai);
    assert!(ai.siege_assault_turn_solver);
    (gene.disable)(&mut ai);
    assert!(!ai.siege_assault_turn_solver);
}

#[test]
fn same_turn_city_capture_preempts_peripheral_field_distractions() {
    let (mut g, home_pos, enemy_pos) = flat_war_board();
    let cid = g.city_at(enemy_pos).expect("enemy city");
    g.cities.get_mut(&cid).unwrap().hp = 48;
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;

    let ring_tiles: Vec<Pos> = g
        .wdisk(enemy_pos, 1)
        .into_iter()
        .filter(|p| *p != enemy_pos)
        .collect();
    let two_tiles: Vec<Pos> = g
        .wdisk(enemy_pos, 2)
        .into_iter()
        .filter(|p| g.wdist(*p, enemy_pos) == 2 && g.wdist(*p, home_pos) <= 5)
        .collect();

    // Two Crossbowmen in range of both the city and a wounded enemy Scout distraction,
    // plus one Horseman two tiles off ready to finish the city once bombarded.
    let xbow1 = g.spawn_test_unit("crossbowman", 0, two_tiles[0]);
    let xbow2 = g.spawn_test_unit("crossbowman", 0, two_tiles[1]);
    let finisher = g.spawn_test_unit("horseman", 0, two_tiles[2]);
    let bait_pos = g
        .wdisk(two_tiles[0], 2)
        .into_iter()
        .find(|p| {
            g.wdist(*p, enemy_pos) == 3
                && g.wdist(*p, two_tiles[0]) <= 2
                && g.wdist(*p, two_tiles[1]) <= 2
        })
        .unwrap_or(ring_tiles[0]);
    let bait = g.spawn_test_unit("warrior", 1, bait_pos);
    g.units.get_mut(&bait).unwrap().hp = 25;
    let _ = (xbow1, xbow2, finisher);

    let plan = conquest_plan(&g, enemy_pos);

    let mut off_game = g.clone();
    let mut off_ai = AdvancedAi::new();
    off_ai.enable_battle_planner_3();
    off_ai.plan_battle(&mut off_game, 0, &plan);

    let mut on_game = g;
    let mut on_ai = AdvancedAi::new();
    on_ai.enable_battle_planner_3();
    on_ai.enable_siege_assault_turn_solver();
    on_ai.plan_battle(&mut on_game, 0, &plan);

    assert_eq!(
        on_game.cities[&cid].owner, 0,
        "joint assault solver captures the enemy city on the current turn"
    );
    assert_eq!(
        off_game.cities[&cid].owner, 1,
        "without the solver, plan_battle spends volleys on the field unit and leaves the city uncaptured"
    );
}

#[test]
fn zoc_ring_sealer_completes_full_siege_cover_to_deny_city_healing() {
    let (mut g, _home_pos, enemy_pos) = flat_war_board();
    let cid = g.city_at(enemy_pos).expect("enemy city");
    g.cities.get_mut(&cid).unwrap().hp = 180;

    // Place two Swordsmen 2 tiles out on opposite sides so stepping onto opposite ring hexes seals all 6 neighbours via ZoC.
    let two_ring: Vec<Pos> = g
        .wdisk(enemy_pos, 2)
        .into_iter()
        .filter(|p| g.wdist(*p, enemy_pos) == 2)
        .collect();
    let first_pos = two_ring[0];
    let opposite_pos = *two_ring
        .iter()
        .max_by_key(|p| g.wdist(**p, first_pos))
        .unwrap();
    g.spawn_test_unit("swordsman", 0, first_pos);
    g.spawn_test_unit("swordsman", 0, opposite_pos);

    assert!(ring_state(&g, cid).0 < ring_state(&g, cid).1);

    let plan = conquest_plan(&g, enemy_pos);
    let mut ai = AdvancedAi::new();
    ai.enable_battle_planner_3();
    ai.enable_siege_assault_turn_solver();
    ai.plan_battle(&mut g, 0, &plan);

    let (sealed, total) = ring_state(&g, cid);
    assert_eq!(
        sealed, total,
        "two ZoC blockers step onto opposite ring hexes to seal all {total} neighbours"
    );
}

#[test]
fn human_opponent_minimax_survival_vetoes_lethal_upper_roll_ring_stand() {
    let (mut g, _home_pos, enemy_pos) = flat_war_board();
    let cid = g.city_at(enemy_pos).expect("enemy city");
    g.cities.get_mut(&cid).unwrap().hp = 200;
    g.human_seats.insert(1);

    let two_ring: Vec<Pos> = g
        .wdisk(enemy_pos, 2)
        .into_iter()
        .filter(|p| g.wdist(*p, enemy_pos) == 2)
        .collect();
    let u1 = g.spawn_test_unit("swordsman", 0, two_ring[0]);
    let opposite = *two_ring
        .iter()
        .max_by_key(|p| g.wdist(**p, two_ring[0]))
        .unwrap();
    let u2 = g.spawn_test_unit("swordsman", 0, opposite);
    g.units.get_mut(&u1).unwrap().hp = 52;
    g.units.get_mut(&u2).unwrap().hp = 52;

    // Heavy human defenders within strike reach make every ring stand lethal on upper rolls.
    for &pos in two_ring.iter().skip(1).take(3) {
        if pos != opposite {
            g.spawn_test_unit("crossbowman", 1, pos);
        }
    }

    let _plan = conquest_plan(&g, enemy_pos);
    let mut field = DangerField::new(&g, 0);
    let mut ai = AdvancedAi::new();
    ai.enable_battle_planner_3();
    ai.enable_siege_assault_turn_solver();
    let sealed = ai.try_seal_city_siege_ring(&mut g, 0, cid, enemy_pos, 1, &mut field);
    assert!(
        !sealed,
        "human worst-case focus-fire bound refuses lethal ring stands"
    );
}
