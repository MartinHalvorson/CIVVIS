use super::*;
use crate::game::{HostUnitFacts, HostUnitUpgrade, HostUnitUpgradeResource};

fn fixture() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(2, 32, 20, 366_411, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (20, 13), None);
    g.current = 0;
    g.turn = 100;
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].gold = 2000.0;
    g.players[0].gold_per_turn = 18.0;
    let uid = g.spawn_test_unit("archer", 0, (11, 4));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(g.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        plan,
        uid,
    )
}

fn fresh_turn(g: &mut Game, uid: u32) {
    g.turn += 1;
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.acted = false;
    unit.moved = false;
    unit.attacks_left = 1;
}

#[test]
fn campaign_fallback_returns_then_funds_a_legal_upgrade() {
    let (mut g, mut ai, plan, uid) = fixture();
    let abroad = g.units[&uid].pos;
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(g.units[&uid].kind, "archer");
    assert!(ai.advanced_military_step(&mut g, 0, uid, &plan));
    assert_ne!(g.units[&uid].pos, abroad);
    assert!(g.wdist(g.units[&uid].pos, home) < g.wdist(abroad, home));
    assert_eq!(g.units[&uid].moves_left, 0.0);
    for _ in 0..8 {
        fresh_turn(&mut g, uid);
        ai.fund_domination_upgrades(&mut g, 0, &plan);
        if g.units[&uid].kind == "crossbowman" {
            assert!(g.players[0].gold >= 30.0);
            return;
        }
        assert_eq!(
            ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
            Some(true)
        );
    }
    panic!("the reachable upgrade did not complete within the bounded return");
}

#[test]
fn host_successor_and_resource_bill_survive_return_without_bypassing_refusal() {
    let (mut g, mut ai, plan, uid) = fixture();
    g.units.get_mut(&uid).unwrap().kind = crate::name!("warrior");
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 10.0);
    g.players[0].gold = 91.0;
    std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
        uid,
        HostUnitFacts {
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("man_at_arms")),
                cost: Some(60.0),
                resources: Some(HostUnitUpgradeResource {
                    resource: Some(crate::name!("iron")),
                    cost: 10.0,
                }),
                blocked: Some("Must be in friendly territory.".into()),
            }),
            ..Default::default()
        },
    );
    // The board names the host's successor too, past the Swordsman, and prices it
    // higher. The host's own bill is the one that counts.
    let (target, gold, iron) = g.unit_upgrade_price(0, "warrior").unwrap();
    assert_eq!(target, crate::name!("man_at_arms"));
    assert!(gold > 60.0 && iron > 10.0);
    for _ in 0..8 {
        assert_eq!(
            ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
            Some(true)
        );
        fresh_turn(&mut g, uid);
        let here = g.units[&uid].pos;
        if g.map.tiles[&here]
            .owner_city
            .is_some_and(|cid| g.cities[&cid].owner == 0)
        {
            assert_eq!(g.unit_gold_upgrade_detail(0, uid), Err("foreign territory"));
            assert_eq!(
                ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
                None
            );
            assert!(g.apply(0, &Action::UpgradeUnit { unit: uid }).is_err());
            std::sync::Arc::make_mut(&mut g.host_unit_facts)
                .get_mut(&uid)
                .unwrap()
                .upgrade
                .as_mut()
                .unwrap()
                .blocked = None;
            assert_eq!(
                g.unit_gold_upgrade_offer(0, uid).unwrap(),
                (crate::name!("man_at_arms"), 60.0, 10.0)
            );
            g.apply(0, &Action::UpgradeUnit { unit: uid }).unwrap();
            assert_eq!(g.units[&uid].kind, "man_at_arms");
            assert_eq!(g.players[0].gold, 31.0);
            assert_eq!(g.strategic_stockpile(0, crate::name!("iron")), 0.0);
            return;
        }
    }
    panic!("the unit never reached owned upgrade ground");
}

#[test]
fn return_preserves_roles_cash_permissions_and_nearby_combat() {
    for case in [
        "legacy_science",
        "legacy_no_target",
        "legacy_peaceful",
        "legacy_sea",
        "no_tech",
        "cash",
        "deficit",
        "recon",
        "sea_on_land",
        "spent",
        "linked",
        "reserved",
        "enemy_unit",
        "enemy_city",
        "home_threat",
        "encampment",
        "host_unknown",
        "host_gold",
        "host_material",
        "host_cash_quote",
    ] {
        let (mut g, mut ai, mut plan, uid) = fixture();
        match case {
            "legacy_science" => {
                ai.rival_rules_frozen = true;
                ai.victory_target = Some(VictoryTarget::Science);
            }
            "legacy_no_target" => {
                ai.rival_rules_frozen = true;
                plan.target_player = None;
            }
            "legacy_peaceful" => {
                ai.rival_rules_frozen = true;
                plan.strategy = GrandStrategy::Expansion;
            }
            "legacy_sea" => {
                ai.rival_rules_frozen = true;
                g.units.get_mut(&uid).unwrap().kind = crate::name!("galley");
                g.players[0].techs.insert(crate::name!("cartography"));
            }
            "no_tech" => {
                g.players[0].techs.clear();
            }
            "cash" => g.players[0].gold = 1.0,
            "deficit" => g.players[0].gold_per_turn = -2000.0,
            "recon" => {
                g.units.get_mut(&uid).unwrap().kind = crate::name!("scout");
                g.players[0].techs.insert(crate::name!("military_tactics"));
            }
            "sea_on_land" => {
                g.units.get_mut(&uid).unwrap().kind = crate::name!("galley");
                g.players[0].techs.insert(crate::name!("cartography"));
            }
            "spent" => g.units.get_mut(&uid).unwrap().moves_left = 0.0,
            "linked" => {
                let peer = g.spawn_test_unit("settler", 0, g.units[&uid].pos);
                g.units.get_mut(&uid).unwrap().linked_to = Some(peer);
            }
            "reserved" => {
                ai.reserved_units.insert(uid);
            }
            "enemy_unit" => {
                g.at_war.insert((0, 1));
                g.spawn_test_unit("warrior", 1, (13, 4));
            }
            "enemy_city" => {
                g.at_war.insert((0, 1));
                g.found_city_for(1, (13, 4), None);
                g.players[0].explored.insert((13, 4));
            }
            "home_threat" => plan.threatened_city = Some(g.player_city_ids(0)[0]),
            "encampment" => {
                g.at_war.insert((0, 1));
                let cid = g.player_city_ids(1)[0];
                let tile = g.map.tiles.get_mut(&(13, 4)).unwrap();
                tile.owner_city = Some(cid);
                tile.district = Some(crate::name!("encampment"));
                g.players[0].explored.insert((13, 4));
            }
            "host_unknown" | "host_gold" | "host_material" | "host_cash_quote" => {
                let blocked = match case {
                    "host_gold" => "Not enough Gold in treasury.",
                    "host_material" => "Insufficient Resources.",
                    "host_cash_quote" => "Must be in friendly territory.",
                    _ => "No command available.",
                };
                std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
                    uid,
                    HostUnitFacts {
                        upgrade: Some(HostUnitUpgrade {
                            to: Some(crate::name!("crossbowman")),
                            cost: Some(2001.0),
                            blocked: Some(blocked.into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                );
            }
            _ => unreachable!(),
        }
        let before = (
            g.units[&uid].pos,
            g.units[&uid].moves_left,
            g.players[0].gold,
            g.log.len(),
        );
        assert_eq!(
            ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
            None,
            "{case}"
        );
        assert_eq!(
            (
                g.units[&uid].pos,
                g.units[&uid].moves_left,
                g.players[0].gold,
                g.log.len()
            ),
            before,
            "{case}"
        );
    }
}

#[test]
fn territory_block_does_not_hide_missing_material() {
    let (mut g, mut ai, plan, uid) = fixture();
    g.units.get_mut(&uid).unwrap().kind = crate::name!("warrior");
    std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
        uid,
        HostUnitFacts {
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("man_at_arms")),
                cost: Some(60.0),
                resources: Some(HostUnitUpgradeResource {
                    resource: Some(crate::name!("iron")),
                    cost: 10.0,
                }),
                blocked: Some("Must be in friendly territory.".into()),
            }),
            ..Default::default()
        },
    );
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        None
    );
}

#[test]
fn blocked_routes_do_not_consume_movement_or_fall_back_to_a_long_detour() {
    let (mut g, mut ai, plan, uid) = fixture();
    for pos in g.nbrs(g.units[&uid].pos) {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
    }
    let before = g.units[&uid].pos;
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        None
    );
    assert_eq!(g.units[&uid].pos, before);
    assert!(!g.units[&uid].acted);
}

#[test]
fn already_owned_units_keep_the_ordinary_upgrade_pass() {
    let (mut g, mut ai, plan, uid) = fixture();
    g.relocate(uid, (4, 4));
    assert!(g.unit_gold_upgrade_offer(0, uid).is_some());
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        None
    );
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(g.units[&uid].kind, "crossbowman");
}

#[test]
fn stalled_stage_taker_returns_for_upgrade_while_ready_assault_keeps_it() {
    use crate::ai::advanced::siege_train::{Siege, SiegeStage};
    for case in [
        "stalled",
        "shooter",
        "fresh",
        "ready_rule",
        "invest",
        "reduce",
        "take",
        "stale",
    ] {
        let (mut g, mut ai, mut plan, uid) = fixture();
        g.units.get_mut(&uid).unwrap().kind = crate::name!("warrior");
        g.players[0].techs.insert(crate::name!("iron_working"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("iron"), 50.0);
        g.at_war.insert((0, 1));
        g.found_city_for(1, (16, 4), None);
        let cid = g.city_at((16, 4)).unwrap();
        g.cities.get_mut(&cid).unwrap().wall_hp = 200;
        plan.target_city = Some(cid);
        ai.enable_siege_train();
        ai.enable_siege_positive_damage_budget();
        ai.force_groups.push(ForceGroup {
            id: 1,
            domain: ForceDomain::Land,
            units: vec![uid],
            anchor: g.units[&uid].pos,
            objective: g.cities[&cid].pos,
            focus_target: None,
            posture: ForcePosture::Muster,
            readiness: 0.0,
            local_strength_ratio: 0.1,
        });
        assert!(!ai.conversion_siege_ready(&g, 0, cid, &[uid]));
        if case != "shooter" {
            ai.reserved_units.insert(uid);
        }
        ai.sieges.insert(
            cid,
            Siege {
                stage: match case {
                    "invest" => SiegeStage::Invest,
                    "reduce" => SiegeStage::Reduce,
                    "take" => SiegeStage::Take,
                    _ => SiegeStage::Stage,
                },
                taker: (case != "shooter").then_some(uid),
                entered: if case == "fresh" { g.turn } else { g.turn - 6 },
                assessed: if case == "stale" { g.turn - 4 } else { g.turn },
                posts: BTreeMap::new(),
                short_since: None,
            },
        );
        if case == "ready_rule" {
            ai.disable_siege_positive_damage_budget();
        }
        let before = g.units[&uid].pos;
        let result = ai.domination_upgrade_return_step(&mut g, 0, uid, &plan);
        if case == "stalled" {
            assert_eq!(result, Some(true));
            assert!(g.units[&uid].pos.0 < before.0);
        } else {
            assert_eq!(result, None, "{case}");
            assert_eq!(g.units[&uid].pos, before, "{case}");
        }
    }
}

#[test]
fn major_war_prepares_upgrades_even_when_the_current_objective_is_a_minor() {
    let (mut g, mut ai, mut plan, uid) = fixture();
    let mut minor = g.players[1].clone();
    minor.id = g.players.len();
    minor.is_minor = true;
    plan.target_player = Some(minor.id);
    plan.target_city = None;
    g.players.push(minor);
    // Position beyond the 6-tile peacetime radius (within 12-tile wartime
    // radius) so only an active major war expands the return reach.
    g.relocate(uid, (13, 4));
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        None
    );
    g.at_war.insert((0, 1));
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        Some(true)
    );
}

#[test]
fn fogged_enemy_unit_or_unexplored_city_does_not_block_upgrade_return() {
    let (mut g, mut ai, plan, uid) = fixture();
    g.at_war.insert((0, 1));
    // Spawn an enemy warrior 4 tiles east of our archer at (11, 4): inside the
    // 6-tile combat radius but outside the archer's 2-tile sight.
    g.spawn_test_unit("warrior", 1, (15, 4));
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        Some(true),
        "an unseen enemy soldier in fog must not block upgrade return"
    );

    let (mut g, mut ai, plan, uid) = fixture();
    g.at_war.insert((0, 1));
    g.spawn_test_unit("warrior", 1, (15, 4));
    g.spawn_test_unit("scout", 0, (14, 4));
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        None,
        "once spotted by a friendly scout, the enemy soldier blocks upgrade return"
    );

    let (mut g, mut ai, plan, uid) = fixture();
    g.at_war.insert((0, 1));
    g.found_city_for(1, (14, 4), None);
    g.players[0].explored.remove(&(14, 4));
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        Some(true),
        "an unexplored enemy city must not block upgrade return"
    );
}

#[test]
fn non_domination_peacetime_land_unit_returns_within_bounded_radius_and_floor() {
    let (mut g, mut ai, mut plan, uid) = fixture();
    ai.victory_target = Some(VictoryTarget::Culture);
    plan.strategy = GrandStrategy::Culture;
    plan.target_player = None;
    plan.target_city = None;
    // Swordsman -> Man-at-Arms is a +10 CS upgrade (previously missed by >=15).
    g.units.get_mut(&uid).unwrap().kind = crate::name!("swordsman");
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 20.0);
    // Owned ring is at (5, 4); (9, 4) is 4 tiles away (<= 6 peacetime cap).
    g.relocate(uid, (9, 4));
    let before = g.units[&uid].pos;
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        Some(true)
    );
    assert!(g.wdist(g.units[&uid].pos, (5, 4)) < g.wdist(before, (5, 4)));

    // Peacetime units keep the 120-Gold treasury floor unless lifting cities.
    let (mut g2, mut ai2, mut plan2, uid2) = fixture();
    ai2.victory_target = Some(VictoryTarget::Science);
    plan2.strategy = GrandStrategy::Science;
    plan2.target_player = None;
    plan2.target_city = None;
    g2.relocate(uid2, (9, 4));
    let cost = g2
        .unit_upgrade_price_in_formation(0, crate::name!("archer"), crate::name!("crossbowman"), 0)
        .unwrap()
        .0;
    g2.players[0].gold = cost + 50.0; // above wartime 30, below peacetime 120
    assert_eq!(
        ai2.domination_upgrade_return_step(&mut g2, 0, uid2, &plan2),
        None
    );

    // Enabling one-upgrade-lifts-every-city lets a city-lifting Archer return
    // even below the 120-Gold peacetime floor when income is non-negative.
    ai2.enable_one_upgrade_lifts_every_city();
    assert_eq!(
        ai2.domination_upgrade_return_step(&mut g2, 0, uid2, &plan2),
        Some(true)
    );
}

#[test]
fn naval_combat_ship_returns_to_owned_coastal_water_across_lanes() {
    let (mut g, mut ai, mut plan, uid) = fixture();
    ai.victory_target = Some(VictoryTarget::Science);
    plan.strategy = GrandStrategy::Science;
    plan.target_player = None;
    plan.target_city = None;
    // Carve an east-west coastal channel from our city ring (5, 4) out to (11, 4).
    for x in 5..=12 {
        let tile = g.map.tiles.get_mut(&(x, 4)).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
    }
    let cid = g.player_city_ids(0)[0];
    g.map.tiles.get_mut(&(5, 4)).unwrap().owner_city = Some(cid);
    g.players[0].techs.insert(crate::name!("cartography"));
    g.units.get_mut(&uid).unwrap().kind = crate::name!("galley");
    g.relocate(uid, (10, 4));
    let before = g.units[&uid].pos;
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        Some(true),
        "Galley should sail back into friendly coastal water to upgrade to Caravel"
    );
    assert!(g.units[&uid].pos.0 < before.0);
    // Once inside owned water, the ordinary upgrade pass upgrades it cleanly.
    fresh_turn(&mut g, uid);
    while g.units[&uid].pos != (5, 4) {
        let _ = ai.domination_upgrade_return_step(&mut g, 0, uid, &plan);
        fresh_turn(&mut g, uid);
    }
    ai.upgrade_units_preserving_air_wing(&mut g, 0);
    assert_eq!(g.units[&uid].kind, "caravel");
}

#[test]
fn forward_unit_can_return_to_suzerained_city_state_territory() {
    let (mut g, mut ai, mut plan, uid) = fixture();
    ai.victory_target = Some(VictoryTarget::Culture);
    plan.strategy = GrandStrategy::Culture;
    plan.target_player = None;
    plan.target_city = None;
    let mut minor = g.players[1].clone();
    minor.id = g.players.len();
    minor.is_minor = true;
    let minor_pid = minor.id;
    g.players.push(minor);
    g.players[0].envoys.push((minor_pid, 5));
    g.found_city_for(minor_pid, (18, 4), None);
    // Unit is far from own city (4, 4), but 3 tiles from our Suzerain's ring.
    g.relocate(uid, (14, 4));
    let before = g.units[&uid].pos;
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        Some(true)
    );
    assert!(
        g.units[&uid].pos.0 > before.0,
        "should step east into the nearer Suzerain territory rather than west home"
    );
}

#[test]
fn units_on_their_way_home_share_one_purse() {
    let (mut g, mut ai, plan, first) = fixture();
    let second = g.spawn_test_unit("archer", 0, (11, 6));
    let (cost, _) = g
        .unit_upgrade_price_in_formation(0, crate::name!("archer"), crate::name!("crossbowman"), 0)
        .unwrap();
    // One bill leaves more than the 30-Gold floor, two leave less.
    g.players[0].gold = 2.0 * cost + 20.0;
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, first, &plan),
        Some(true)
    );
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, second, &plan),
        None,
        "the Gold is promised to the Archer already walking"
    );

    // The walker keeps its place next turn, whoever is asked first.
    fresh_turn(&mut g, first);
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, second, &plan),
        None
    );
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, first, &plan),
        Some(true)
    );

    // It has paid once it is a Crossbowman: what is left is the second's.
    g.units.get_mut(&first).unwrap().kind = crate::name!("crossbowman");
    g.board_written();
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, second, &plan),
        Some(true)
    );
}

#[test]
fn a_war_only_planned_keeps_the_peacetime_floor_off_the_domination_lane() {
    let (mut g, mut ai, plan, uid) = fixture();
    g.relocate(uid, (9, 4));
    let (cost, _) = g
        .unit_upgrade_price_in_formation(0, crate::name!("archer"), crate::name!("crossbowman"), 0)
        .unwrap();
    // Above the wartime floor of 30 and below the 120 that the upgrade pass
    // at home will ask for at peace.
    g.players[0].gold = cost + 50.0;
    ai.victory_target = Some(VictoryTarget::Science);
    assert_eq!(plan.strategy, GrandStrategy::Conquest);
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        None
    );
    ai.victory_target = Some(VictoryTarget::Domination);
    assert_eq!(
        ai.domination_upgrade_return_step(&mut g, 0, uid, &plan),
        Some(true)
    );
}
