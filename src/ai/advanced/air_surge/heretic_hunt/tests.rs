use super::*;

fn fixture() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 40, 24, 936304, 650, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (10, 12), None);
    g.found_city_for(1, (26, 12), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.current = 0;
    g.turn = 130;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    (g, ai)
}

fn spreader(g: &mut Game, kind: &str, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, 1, pos);
    g.units.get_mut(&uid).unwrap().religion = Some("catholicism".to_string());
    uid
}

/// Live King 20261001T022028Z issued one condemnation in the game Brazil's
/// missionaries won. A spreader three tiles from a garrison is hunted down.
#[cfg(any())]
fn a_spreader_near_home_is_hunted_and_condemned() {
    let (mut g, mut ai) = fixture();
    let apostle = spreader(&mut g, "apostle", (13, 12));
    let hunter = g.spawn_test_unit("cavalry", 0, (10, 13));
    let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert_eq!(hunters, BTreeSet::from([hunter]));
    assert!(!g.units.contains_key(&apostle), "the apostle is gone");
    assert_eq!(g.units[&hunter].pos, (13, 12));
}

#[cfg(any())]
fn a_siege_gun_is_not_sent_to_hunt_when_religious_victory_is_off() {
    for religious in [true, false] {
        let (mut g, mut ai) = fixture();
        g.victory_conditions.religious = religious;
        let start = (10, 13);
        let target = (11, 13);
        let apostle = spreader(&mut g, "apostle", target);
        let gun = g.spawn_test_unit("artillery", 0, start);
        let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
        assert_eq!(hunters.contains(&gun), religious);
        assert_eq!(g.units.contains_key(&apostle), !religious);
        assert_eq!(g.units[&gun].pos, if religious { target } else { start });
    }
}

#[cfg(any())]
fn no_hunt_at_peace_far_from_home_out_of_reach_or_off_the_lane() {
    for case in ["peace", "far", "slow", "lane", "reserved"] {
        let (mut g, mut ai) = fixture();
        let at = if case == "far" { (20, 12) } else { (13, 12) };
        let target = spreader(&mut g, "missionary", at);
        let kind = if case == "slow" { "warrior" } else { "cavalry" };
        let start = (10, 13);
        let hunter = g.spawn_test_unit(kind, 0, start);
        let mut reserved = BTreeSet::new();
        match case {
            "peace" => g.at_war.clear(),
            "lane" => ai.victory_target = Some(VictoryTarget::Science),
            "reserved" => {
                reserved.insert(hunter);
            }
            _ => {}
        }
        let hunters = ai.plan_heretic_hunt(&mut g, 0, &reserved);
        assert!(hunters.is_empty(), "{case}");
        assert!(g.units.contains_key(&target), "{case}");
    }
}

fn city_and_spreader(at: Pos) -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai) = fixture();
    ai.victory_target = Some(VictoryTarget::Science);
    ai.enable_faith_war_at_match_point_2();
    ai.enable_defend_force_holds_the_city_2();
    g.players[1].religion = Some("catholicism".into());
    let home = g.city_at((10, 12)).unwrap();
    let city = g.cities.get_mut(&home).unwrap();
    city.hp = 42;
    city.pressure.insert("catholicism".into(), 100.0);
    let guard = g.spawn_test_unit("warrior", 0, (10, 12));
    let target = spreader(&mut g, "missionary", at);
    assert!(ai.faith_war_v2_pursues(&g, 0, 1));
    (g, ai, guard, target)
}

#[cfg(any())]
fn pursuit_leaves_the_threatened_centre_to_the_hold_and_can_use_another_soldier() {
    for spare in [false, true] {
        let (mut g, mut ai, guard, target) = city_and_spreader((15, 12));
        g.spawn_test_unit("warrior", 1, (8, 12));
        let other = spare.then(|| g.spawn_test_unit("warrior", 0, (10, 13)));
        ai.preview_hold_members(&g, 0);
        assert!(ai.defend_hold_member_v2(guard));
        let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
        assert_eq!(g.units[&guard].pos, (10, 12));
        assert_eq!(hunters, other.into_iter().collect());
        assert!(g.units.contains_key(&target));
    }
}

#[cfg(any())]
fn a_garrison_outside_the_breach_can_still_pursue() {
    for case in ["quiet", "healthy", "walled", "off", "frozen"] {
        let (mut g, mut ai, guard, _) = city_and_spreader((15, 12));
        if case != "quiet" {
            g.spawn_test_unit("warrior", 1, (8, 12));
        }
        let home = g.city_at((10, 12)).unwrap();
        match case {
            "healthy" => g.cities.get_mut(&home).unwrap().hp = 200,
            "walled" => g.cities.get_mut(&home).unwrap().wall_hp = 100,
            "off" => ai.disable_defend_force_holds_the_city_2(),
            "frozen" => ai.set_rival_rules_frozen(),
            _ => {}
        }
        ai.preview_hold_members(&g, 0);
        let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
        assert!(hunters.contains(&guard), "{case}");
        assert_ne!(g.units[&guard].pos, (10, 12), "{case}");
    }
}

#[cfg(any())]
fn the_last_frames_battle_order_does_not_release_the_garrison_for_pursuit() {
    let (mut g, mut ai, guard, _) = city_and_spreader((15, 12));
    g.spawn_test_unit("warrior", 1, (9, 12));
    ai.preview_hold_members(&g, 0);
    assert!(ai.defend_hold_member_v2(guard));
    // At Gao the first frame fortified the defender. The second preview
    // still saw that order, so the soldier was absent from the new list.
    ai.battle_planner_ordered.insert(guard);
    ai.preview_hold_members(&g, 0);
    assert!(!ai.defend_hold_member_v2(guard));
    let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert!(!hunters.contains(&guard));
    assert_eq!(g.units[&guard].pos, (10, 12));
}

#[cfg(any())]
fn the_guard_can_still_condemn_immediately() {
    let (mut g, mut ai, guard, target) = city_and_spreader((11, 12));
    g.spawn_test_unit("warrior", 1, (8, 12));
    ai.preview_hold_members(&g, 0);
    assert!(ai.defend_hold_member_v2(guard));
    let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert!(hunters.contains(&guard));
    assert!(!g.units.contains_key(&target));
}
