use super::super::{ForceDomain, GrandStrategy};
use super::*;
use crate::doctrine::{build, position};

fn assault() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = build(position("the_storming").unwrap(), 3).unwrap();
    for uid in (0..2)
        .flat_map(|pid| g.player_unit_ids(pid))
        .collect::<Vec<_>>()
    {
        g.remove_unit(uid);
    }
    let cid = *g.cities.keys().next().unwrap();
    let target = g.cities[&cid].pos;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = "grassland".into();
        tile.feature = None;
        tile.hills = false;
    }
    let start = g
        .wring(target, 5)
        .into_iter()
        .find(|pos| g.map.get(*pos).is_some())
        .unwrap();
    let gun = g.spawn_unit("bombard", 0, start);
    for pos in g
        .wring(target, 1)
        .into_iter()
        .filter(|pos| g.map.get(*pos).is_some())
        .take(3)
        .collect::<Vec<_>>()
    {
        g.spawn_unit("musketman", 0, pos);
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(cid),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    let mut ai = AdvancedAi::new();
    ai.enable_battle_planner_3();
    ai.enable_siege_train();
    ai.force_groups = vec![ForceGroup {
        id: 1,
        domain: ForceDomain::Land,
        units: g.player_unit_ids(0),
        anchor: target,
        objective: target,
        focus_target: None,
        posture: ForcePosture::Advance,
        readiness: 1.0,
        local_strength_ratio: 3.0,
    }];
    (g, ai, plan, gun, cid)
}

#[cfg(any())]
fn siege_gun_keeps_its_approach_turn_and_fires() {
    let (mut g, mut ai, plan, gun, cid) = assault();
    ai.plan_battle(&mut g, 0, &plan);
    assert!(
        !ai.battle_planner_claims(gun),
        "formation positioning consumed the siege gun's approach turn"
    );
    let walls = g.cities[&cid].wall_hp;
    for _ in 0..10 {
        for _ in 0..4 {
            if g.units[&gun].moves_left <= 0.0 {
                break;
            }
            ai.siege_doctrine_step(&mut g, 0, gun, &plan);
        }
        if g.cities[&cid].wall_hp < walls {
            return;
        }
        g.apply(0, &Action::EndTurn).unwrap();
        g.apply(1, &Action::EndTurn).unwrap();
        ai.plan_battle(&mut g, 0, &plan);
    }
    panic!("the siege gun never fired on the city");
}

#[cfg(any())]
fn siege_positive_damage_budget_keeps_its_approach_turn_and_fires() {
    let (mut g, mut ai, plan, gun, cid) = assault();
    ai.disable_siege_train();
    ai.enable_siege_positive_damage_budget();
    ai.plan_battle(&mut g, 0, &plan);
    assert!(
        !ai.battle_planner_claims(gun),
        "positions plan must yield to an active siege-positive-damage-budget train"
    );
    let walls = g.cities[&cid].wall_hp;
    for _ in 0..10 {
        for _ in 0..4 {
            if g.units[&gun].moves_left <= 0.0 {
                break;
            }
            ai.siege_doctrine_step(&mut g, 0, gun, &plan);
        }
        if g.cities[&cid].wall_hp < walls {
            return;
        }
        g.apply(0, &Action::EndTurn).unwrap();
        g.apply(1, &Action::EndTurn).unwrap();
        ai.plan_battle(&mut g, 0, &plan);
    }
    panic!("the siege gun under siege-positive-damage-budget never fired on the city");
}

#[cfg(any())]
fn contested_siege_hands_positions_and_stale_taker_back_to_battle_planner() {
    let (mut g, mut ai, plan, gun, cid) = assault();
    let target = g.cities[&cid].pos;
    // Place four visible enemy defenders near the city so relief_army_contests fires.
    let mut placed = 0;
    for pos in g.wring(target, 2).into_iter().chain(g.wring(target, 3)) {
        if placed == 4 {
            break;
        }
        if g.map.get(pos).is_some() && g.city_at(pos).is_none() && g.unit_ids_at(pos).is_empty() {
            g.spawn_unit("musketman", 1, pos);
            placed += 1;
        }
    }
    assert_eq!(placed, 4);
    let taker = ai.force_groups[0]
        .units
        .iter()
        .copied()
        .find(|&uid| uid != gun)
        .unwrap();
    ai.sieges.insert(
        cid,
        crate::ai::advanced::siege_train::Siege {
            stage: crate::ai::advanced::siege_train::SiegeStage::Invest,
            taker: Some(taker),
            entered: g.turn,
            assessed: g.turn,
            posts: Default::default(),
            short_since: None,
        },
    );
    ai.reserved_units.insert(taker);
    assert!(ai.city_contested_by_relief(&g, 0, cid));
    ai.plan_battle(&mut g, 0, &plan);
    assert!(
        !ai.unit_is_reserved(taker),
        "stale taker must be released before plan_battle when a relief army contests the city"
    );
    assert!(
        ai.battle_planner_claims(gun),
        "positions plan should handle a siege force while a relief army contests the city"
    );
}

#[cfg(any())]
fn active_siege_member_rotates_out_of_lethal_shared_fire_under_damage_budget() {
    let (mut g, mut ai, _plan, gun, cid) = assault();
    g.map_script = crate::setup::MapScript::LandOnly;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    ai.disable_siege_train();
    ai.enable_siege_positive_damage_budget();
    ai.victory_target = Some(crate::ai::VictoryTarget::Domination);
    g.units.get_mut(&gun).unwrap().hp = ROTATE_HP;
    let here = g.units[&gun].pos;
    let city = g.cities[&cid].pos;
    let mut ring: Vec<Pos> = g
        .wring(here, 3)
        .into_iter()
        .filter(|pos| {
            g.city_at(*pos).is_none()
                && g.unit_ids_at(*pos).is_empty()
                && g.map.get(*pos).is_some()
                && g.wdist(*pos, city) > 1
        })
        .collect();
    ring.sort_by_key(|pos| (g.wdist(*pos, city), *pos));
    for pos in ring.iter().take(3) {
        g.spawn_unit("crossbowman", 1, *pos);
    }
    ai.sieges.insert(
        cid,
        crate::ai::advanced::siege_train::Siege {
            stage: crate::ai::advanced::siege_train::SiegeStage::Reduce,
            taker: None,
            entered: g.turn,
            assessed: g.turn,
            posts: Default::default(),
            short_since: None,
        },
    );
    assert!(ai.active_siege_member(&g, 0, gun));
    // Without shared_danger (unshared summed envelope), the active siege gun stays with the train.
    let mut field = DangerField::with_reach(&g, 0, true);
    assert!(field.rotation_danger(here, gun) > f64::from(ROTATE_HP - ROTATE_DANGER_MARGIN));
    let _ = ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert!(
        !ai.battle_planner_ordered.contains(&gun) && g.units[&gun].pos == here,
        "a healthy active siege gun under siege-positive-damage-budget stays with the train"
    );
    // With shared_danger on, upper-roll lethal shared fire next turn MUST still rotate it to safety.
    ai.enable_shared_danger();
    // Place heavy attackers on the city side of `here` so shared danger at
    // `here` is upper-roll lethal while tiles away from the city stay open
    // for rotation.
    let mut lethal_added = 0;
    for pos in g.wring(here, 2) {
        if lethal_added == 2 {
            break;
        }
        if g.city_at(pos).is_none()
            && g.unit_ids_at(pos).is_empty()
            && g.map.get(pos).is_some()
            && g.wdist(pos, city) < g.wdist(here, city)
        {
            g.spawn_unit("field_cannon", 1, pos);
            lethal_added += 1;
        }
    }
    assert_eq!(lethal_added, 2);
    let mut shared_field = DangerField::with_reach(&g, 0, true);
    shared_field.share(&g);
    assert!(
        upper_roll_damage(&g, shared_field.rotation_danger(here, gun)) >= f64::from(ROTATE_HP),
        "shared danger must read lethal on this stand"
    );
    let _ = ai.rotate_wounded(
        &mut g,
        0,
        &mut shared_field,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(
        ai.battle_planner_ordered.contains(&gun) || g.units[&gun].pos != here,
        "a siege unit facing lethal shared fire next turn must rotate out rather than die"
    );
}

#[cfg(any())]
fn walled_siege_taker_joins_kill_plan_while_breached_taker_stays_reserved() {
    let (mut g, mut ai, _plan, gun, cid) = assault();
    let taker = ai.force_groups[0]
        .units
        .iter()
        .copied()
        .find(|&uid| uid != gun)
        .unwrap();
    let taker_pos = g.units[&taker].pos;
    let victim_pos = g
        .nbrs(taker_pos)
        .into_iter()
        .find(|pos| {
            g.map.get(*pos).is_some() && g.city_at(*pos).is_none() && g.unit_ids_at(*pos).is_empty()
        })
        .unwrap();
    let victim = g.spawn_unit("musketman", 1, victim_pos);
    g.units.get_mut(&victim).unwrap().hp = 10;
    ai.sieges.insert(
        cid,
        crate::ai::advanced::siege_train::Siege {
            stage: crate::ai::advanced::siege_train::SiegeStage::Invest,
            taker: Some(taker),
            entered: g.turn,
            assessed: g.turn,
            posts: Default::default(),
            short_since: None,
        },
    );
    ai.reserved_units.insert(taker);
    // Walls still stand: the taker cannot capture this turn, so battle-planner-3
    // lets it finish off the adjacent enemy defender.
    assert!(g.cities[&cid].wall_hp > 0);
    assert!(!ai.taker_held_for_capture(&g, 0, taker));
    assert!(
        ai.kill_sequence(&g, 0)
            .iter()
            .any(|blow| blow.unit == taker),
        "while city walls still stand, a reserved taker must join focus kills"
    );
    // Once the walls are breached, battle-planner-3 withholds the taker for capture.
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    assert!(ai.taker_held_for_capture(&g, 0, taker));
    assert!(
        !ai.kill_sequence(&g, 0)
            .iter()
            .any(|blow| blow.unit == taker),
        "once walls are down, battle-planner-3 withholds the taker for capture"
    );
}

#[cfg(any())]
fn ordinary_formations_still_position_without_siege_doctrine() {
    let (mut g, mut ai, plan, gun, _) = assault();
    ai.disable_siege_train();
    ai.plan_battle(&mut g, 0, &plan);
    assert!(ai.battle_planner_claims(gun));
}

#[cfg(any())]
fn nearby_city_campaign_fallback_also_owns_its_positions() {
    let (mut g, mut ai, plan, gun, _) = assault();
    ai.force_groups[0].objective = g.units[&gun].pos;
    ai.plan_battle(&mut g, 0, &plan);
    assert!(!ai.battle_planner_claims(gun));
}

/// Live King civvis-20261004T033533Z (game 46), turn 140: the battle planner
/// rotated four 100-hp catapults before Babylon "out to heal" at danger
/// 96-100 while their siege stood in Stage, and Stage never invested. A
/// healthy member of a Stage siege is the train's to move, as an active
/// member already is; the same gun outside any siege still rotates. (A
/// frame-0 replay of that turn now rotates one catapult, outside the siege
/// force, instead of four.)
#[cfg(any())]
fn a_healthy_stage_siege_gun_is_not_rotated_out() {
    let rotated = |staged: bool| {
        let (mut g, mut ai, _plan, gun, cid) = assault();
        // A campaign board: an arena rotates nobody out to heal.
        g.map_script = crate::setup::MapScript::LandOnly;
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        ai.victory_target = Some(crate::ai::VictoryTarget::Domination);
        // At the rotation line but not wounded (ROTATE_HP).
        g.units.get_mut(&gun).unwrap().hp = ROTATE_HP;
        let here = g.units[&gun].pos;
        let city = g.cities[&cid].pos;
        let mut ring: Vec<Pos> = g
            .wring(here, 3)
            .into_iter()
            .filter(|pos| {
                g.city_at(*pos).is_none()
                    && g.unit_ids_at(*pos).is_empty()
                    && g.map.get(*pos).is_some()
                    && g.wdist(*pos, city) > 1
            })
            .collect();
        ring.sort_by_key(|pos| (g.wdist(*pos, city), *pos));
        for pos in ring.iter().take(3) {
            g.spawn_unit("crossbowman", 1, *pos);
        }
        if staged {
            ai.sieges.insert(
                cid,
                crate::ai::advanced::siege_train::Siege {
                    stage: crate::ai::advanced::siege_train::SiegeStage::Stage,
                    taker: None,
                    entered: g.turn,
                    assessed: g.turn,
                    posts: Default::default(),
                    short_since: None,
                },
            );
        }
        assert_eq!(ai.staging_siege_member(&g, 0, gun), staged);
        assert!(!ai.active_siege_member(&g, 0, gun));
        let mut field = DangerField::with_reach(&g, 0, true);
        assert!(
            field.rotation_danger(here, gun) > f64::from(ROTATE_HP - ROTATE_DANGER_MARGIN),
            "the gun reads exposed"
        );
        let _ = ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
        ai.battle_planner_ordered.contains(&gun) || g.units[&gun].pos != here
    };
    assert!(
        rotated(false),
        "the control: an exposed gun outside any siege rotates out"
    );
    assert!(
        !rotated(true),
        "a healthy gun of a Stage siege is left to the train"
    );
}
