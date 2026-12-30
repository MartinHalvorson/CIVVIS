//! Tests for `timing-push-upgrade-wave`.

use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::name;

fn neighbour_board() -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 22, 16, 88_201, 80, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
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
    }
    let home_pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.wdisk(*p, 4).len() == 61)
        .expect("inland home");
    let rival_pos = g
        .wdisk(home_pos, 8)
        .into_iter()
        .find(|p| g.wdist(*p, home_pos) == 8)
        .expect("rival 8 tiles away");

    g.found_city_for(0, home_pos, Some("Capital".to_string()));
    let home2 = g
        .wdisk(home_pos, 4)
        .into_iter()
        .find(|p| g.wdist(*p, home_pos) == 4 && g.wdist(*p, rival_pos) >= 8)
        .expect("second own city");
    g.found_city_for(0, home2, Some("Forge".to_string()));
    g.found_city_for(1, rival_pos, Some("Target".to_string()));

    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[1].explored.extend(g.map.tiles.keys().copied());
    g.turn = 45;
    let cid = g.city_at(home_pos).expect("capital id");
    (g, cid, home_pos, rival_pos)
}

fn peaceful_plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: turn,
    }
}

#[test]
fn gene_ships_off_and_is_registered_in_genes_table() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.timing_push_upgrade_wave);
    assert!(!AdvancedAi::legacy().timing_push_upgrade_wave);
    let gene = super::super::GENES
        .iter()
        .find(|g| g.tag == "timing-push-upgrade-wave")
        .expect("timing-push-upgrade-wave registered");
    (gene.enable)(&mut ai);
    assert!(ai.timing_push_upgrade_wave);
    (gene.disable)(&mut ai);
    assert!(!ai.timing_push_upgrade_wave);
}

#[test]
fn prebuild_and_gold_reserve_activate_before_machinery_completes() {
    let (mut g, cid, home_pos, _rival_pos) = neighbour_board();
    g.players[0].techs.insert(name!("archery"));
    g.players[0].civics.insert(name!("political_philosophy"));
    g.players[0].research = Some("machinery".to_string());
    let mach_cost = g.tech_cost("machinery");
    g.players[0].research_progress = (mach_cost - 9.0).max(0.0);
    g.players[0].gold = 760.0;
    g.players[0].gold_per_turn = 22.0;

    // Two standing Archers in friendly territory waiting for Machinery.
    let ring: Vec<Pos> = g
        .wdisk(home_pos, 1)
        .into_iter()
        .filter(|p| *p != home_pos)
        .collect();
    g.spawn_test_unit("archer", 0, home_pos);
    g.spawn_test_unit("archer", 0, ring[0]);

    let plan = peaceful_plan(g.turn);
    let archer_name = name!("archer");
    let archer_spec = g.rules.units[archer_name].clone();

    let off = AdvancedAi::new();
    assert_eq!(
        off.timing_push_prebuild_value(
            &g,
            0,
            PrebuildOffer {
                cid,
                unit: archer_name,
                spec: &archer_spec,
                build_turns: 2.0,
                plan: &plan,
            },
        ),
        0.0
    );
    assert_eq!(off.timing_push_upgrade_gold_held(&g, 0), 0.0);
    assert_eq!(off.timing_push_civic_goal(&g, 0), None);

    let mut on = AdvancedAi::new();
    on.enable_timing_push_upgrade_wave();
    let bonus = on.timing_push_prebuild_value(
        &g,
        0,
        PrebuildOffer {
            cid,
            unit: archer_name,
            spec: &archer_spec,
            build_turns: 2.0,
            plan: &plan,
        },
    );
    assert!(
        bonus > 400.0,
        "pre-Machinery Archer pre-build earns timing-push arbitrage value, got {bonus}"
    );
    let held = on.timing_push_upgrade_gold_held(&g, 0);
    assert!(
        held > 100.0,
        "pre-Machinery treasury holds back Crossbowman upgrade Gold, got {held}"
    );
    assert_eq!(
        on.timing_push_civic_goal(&g, 0),
        Some("mercenaries"),
        "steers civic study to Mercenaries (Professional Army) ahead of the upgrade wave"
    );
}

#[test]
fn ready_upgrade_projection_unlocks_campaign_appraisal_and_funds_wave() {
    let (mut g, _cid, home_pos, _rival_pos) = neighbour_board();
    g.players[0].techs.insert(name!("archery"));
    g.players[0].techs.insert(name!("machinery"));
    g.players[0].gold = 600.0;
    g.players[0].gold_per_turn = 25.0;

    let ring: Vec<Pos> = g
        .wdisk(home_pos, 1)
        .into_iter()
        .filter(|p| *p != home_pos)
        .collect();
    // Rival has a Crossbowman + Swordsman (power ~75); we have 3 un-upgraded Archers + 1 Warrior (power 95 -> 95/75 = 1.26, or against 2 Crossbowmen = 80 -> 95/80 = 1.1875 < 1.25!).
    let rival_cid = g.player_city_ids(1)[0];
    let rival_pos = g.cities[&rival_cid].pos;
    let rival_ring: Vec<Pos> = g
        .wdisk(rival_pos, 1)
        .into_iter()
        .filter(|p| *p != rival_pos)
        .collect();
    g.spawn_test_unit("crossbowman", 1, rival_pos);
    g.spawn_test_unit("crossbowman", 1, rival_ring[0]);

    let a1 = g.spawn_test_unit("archer", 0, home_pos);
    let a2 = g.spawn_test_unit("archer", 0, ring[0]);
    let a3 = g.spawn_test_unit("archer", 0, ring[1]);
    g.spawn_test_unit("swordsman", 0, ring[2]);

    let off = AdvancedAi::new();
    let off_appraisal = off.appraise_neighbour(&g, 0, 1).expect("off appraisal");

    let mut on = AdvancedAi::new();
    on.enable_timing_push_upgrade_wave();
    let on_appraisal = on.appraise_neighbour(&g, 0, 1).expect("on appraisal");
    assert!(
        on_appraisal.power_ratio > off_appraisal.power_ratio + 0.3,
        "ready Crossbowman upgrades lift neighbour power ratio ({:.2} vs {:.2})",
        on_appraisal.power_ratio,
        off_appraisal.power_ratio
    );

    let plan = peaceful_plan(g.turn);
    on.fund_timing_push_upgrades(&mut g, 0, &plan);
    let upgraded_count = [a1, a2, a3]
        .into_iter()
        .filter(|uid| g.units[uid].kind == name!("crossbowman"))
        .count();
    assert!(
        upgraded_count >= 2,
        "wave modernization upgrades standing Archers to Crossbowmen before discretionary buys"
    );
}

#[test]
fn peaceful_committed_science_seat_stays_on_lane_until_war_or_campaign() {
    let (mut g, cid, home_pos, _rival_pos) = neighbour_board();
    g.players[0].techs.insert(name!("archery"));
    g.players[0].civics.insert(name!("political_philosophy"));
    g.players[0].research = Some("machinery".to_string());
    let mach_cost = g.tech_cost("machinery");
    g.players[0].research_progress = (mach_cost - 9.0).max(0.0);
    g.players[0].gold = 760.0;
    g.players[0].gold_per_turn = 22.0;

    let ring: Vec<Pos> = g
        .wdisk(home_pos, 1)
        .into_iter()
        .filter(|p| *p != home_pos)
        .collect();
    g.spawn_test_unit("archer", 0, home_pos);
    g.spawn_test_unit("archer", 0, ring[0]);

    let sci_plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let archer_name = name!("archer");
    let archer_spec = g.rules.units[archer_name].clone();

    let mut sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
    sci_ai.enable_timing_push_upgrade_wave();
    assert_eq!(
        sci_ai.timing_push_prebuild_value(
            &g,
            0,
            PrebuildOffer {
                cid,
                unit: archer_name,
                spec: &archer_spec,
                build_turns: 2.0,
                plan: &sci_plan,
            },
        ),
        0.0,
        "peaceful Science seat does not divert queues into peacetime invasion pre-builds"
    );
    assert_eq!(sci_ai.timing_push_upgrade_gold_held(&g, 0), 0.0);
    assert_eq!(sci_ai.timing_push_civic_goal(&g, 0), None);

    // Once war breaks out against the major rival, the Science seat holds upgrade Gold for defense.
    g.at_war.insert((0, 1));
    assert!(sci_ai.timing_push_upgrade_gold_held(&g, 0) > 100.0);
}
