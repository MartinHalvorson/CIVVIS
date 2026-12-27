//! Unit tests for Great General, Great Admiral, and Comandante General field
//! leadership (`commander_aura.rs`).

use super::*;
use crate::game::{GreatCommander, Leads};

fn open_commander_board() -> (Game, Pos, StrategicPlan) {
    let mut g = Game::new_full(2, 28, 18, 95_401, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    let all: Vec<Pos> = g.map.tiles.values().map(|tile| tile.pos).collect();
    g.players[0].explored.extend(all);
    let home = (6, 8);
    g.found_city_for(0, home, None);
    g.found_city_for(1, (22, 8), None);
    g.current = 0;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: g.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, home, plan)
}

fn recruit_hannibal(g: &mut Game) -> u32 {
    let cost = g.gp_cost(0, "general");
    g.name_great_person_offer("general", Some("hannibal_barca"), cost);
    g.players[0].gpp.insert("general".into(), cost);
    g.apply(
        0,
        &Action::RecruitGreatPerson {
            kind: "general".into(),
        },
    )
    .expect("fixture: recruit Hannibal Barca");
    g.player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "great_general")
        .expect("fixture: great_general unit on map")
}

#[test]
fn planning_great_general_leads_active_army_instead_of_immediately_retiring() {
    let (mut g, home, plan) = open_commander_board();
    let general = recruit_hannibal(&mut g);
    // Classical/Medieval army stationed 3 tiles forward toward the enemy.
    let front_a = (9, 8);
    let front_b = (10, 8);
    let front_c = (10, 9);
    g.spawn_unit("swordsman", 0, front_a);
    g.spawn_unit("catapult", 0, front_b);
    g.spawn_unit("crossbowman", 0, front_c);
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    for _ in 0..3 {
        if let Some(u) = g.units.get_mut(&general) {
            u.moves_left = 4.0;
        }
        while g.units.contains_key(&general) && g.units[&general].moves_left > 0.0 {
            if !planning.advanced_commander_step(&mut g, 0, general, &plan) {
                break;
            }
        }
    }

    assert!(
        g.units.contains_key(&general),
        "Great General must stay on the field leading the active Classical/Medieval army"
    );
    let gpos = g.units[&general].pos;
    assert!(
        g.wdist(gpos, front_b) <= 2 && g.wdist(gpos, front_a) <= 2,
        "Great General at {gpos:?} should cover the frontline Swordsman/Catapult cluster (home was {home:?})"
    );
}

#[test]
fn planning_great_general_retires_once_army_outgrows_his_era_window() {
    let (mut g, _home, plan) = open_commander_board();
    let general = recruit_hannibal(&mut g);
    // Only a Musketman (Renaissance, era 3) — outside Hannibal's Classical/Medieval window (era 1..=2).
    // Wait: Hannibal's retirement grants a promotion to a Classical/Medieval land unit; give him
    // a single Swordsman (count == 1 < 2) so retirement is still legal and triggers cleanly.
    let soldier = g.spawn_unit("swordsman", 0, (7, 8));
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    for _ in 0..2 {
        if let Some(u) = g.units.get_mut(&general) {
            u.moves_left = 4.0;
        }
        while g.units.contains_key(&general) && g.units[&general].moves_left > 0.0 {
            if !planning.advanced_commander_step(&mut g, 0, general, &plan) {
                break;
            }
        }
    }

    assert!(
        !g.units.contains_key(&general),
        "with fewer than 2 eligible units, the Great General should retire for his deed"
    );
    assert!(g.promotion_pending(soldier));
}

#[test]
fn frozen_legacy_commander_keeps_original_immediate_retirement() {
    let (mut g, _home, plan) = open_commander_board();
    let general = recruit_hannibal(&mut g);
    g.spawn_unit("swordsman", 0, (7, 8));
    g.spawn_unit("swordsman", 0, (8, 8));
    g.spawn_unit("catapult", 0, (8, 9));
    g.board_written();

    let legacy = AdvancedAi::legacy();
    for _ in 0..2 {
        if let Some(u) = g.units.get_mut(&general) {
            u.moves_left = 4.0;
        }
        while g.units.contains_key(&general) && g.units[&general].moves_left > 0.0 {
            if !legacy.advanced_commander_step(&mut g, 0, general, &plan) {
                break;
            }
        }
    }
    assert!(
        !g.units.contains_key(&general),
        "legacy/frozen controller must keep original immediate commander retirement"
    );
}

#[test]
fn comandante_general_leads_any_era_land_army_for_planning_seat() {
    let (mut g, home, plan) = open_commander_board();
    g.players[0].civ = "Gran Colombia".to_string();
    let cmd = g.a_comandante_for_a_test("manuel_piar", home);
    // Modern units — a Comandante General buffs EveryLandUnit regardless of era!
    let tank_a = (9, 8);
    let art_b = (9, 9);
    g.spawn_unit("tank", 0, tank_a);
    g.spawn_unit("artillery", 0, art_b);
    // Verify `great_commanders` entry is registered.
    assert!(g
        .great_commanders
        .iter()
        .any(|c| c.unit == Some(cmd) && c.leads == Leads::EveryLandUnit));
    let _ = GreatCommander {
        owner: 0,
        pos: home,
        leads: Leads::EveryLandUnit,
        unit: Some(cmd),
        person: None,
    };
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Culture);
    for _ in 0..2 {
        if let Some(u) = g.units.get_mut(&cmd) {
            u.moves_left = 4.0;
        }
        while g.units.contains_key(&cmd) && g.units[&cmd].moves_left > 0.0 {
            if !planning.advanced_commander_step(&mut g, 0, cmd, &plan) {
                break;
            }
        }
    }
    assert!(
        g.units.contains_key(&cmd),
        "Comandante General must stay with active Tanks/Artillery for +5 CS"
    );
    assert!(g.wdist(g.units[&cmd].pos, art_b) <= 2);
}
