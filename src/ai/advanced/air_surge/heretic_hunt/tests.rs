use super::super::super::*;
use super::*;

fn fixture() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 40, 24, 936302, 650, 0, false);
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
#[test]
fn a_spreader_near_home_is_hunted_and_condemned() {
    let (mut g, mut ai) = fixture();
    let apostle = spreader(&mut g, "apostle", (13, 12));
    let hunter = g.spawn_test_unit("cavalry", 0, (10, 13));
    let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert_eq!(hunters, BTreeSet::from([hunter]));
    assert!(!g.units.contains_key(&apostle), "the apostle is gone");
    assert_eq!(g.units[&hunter].pos, (13, 12));
}

#[test]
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

#[test]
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

/// Game `rhai5-ffa-20261226T121245Z` turn 133: a Bombard waded from
/// Apostle to Apostle and condemned none, because a land unit at sea cannot.
#[test]
fn a_soldier_steps_only_where_the_condemnation_follows() {
    for (sea, moves, condemned) in [(false, 2.0, true), (true, 5.0, false), (false, 1.0, false)] {
        let (mut g, mut ai) = fixture();
        g.players[0].techs.insert(crate::name!("shipbuilding"));
        let (start, at) = ((10, 13), (11, 13));
        if sea {
            g.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("coast");
        }
        let apostle = spreader(&mut g, "apostle", at);
        let gun = g.spawn_test_unit("bombard", 0, start);
        g.units.get_mut(&gun).unwrap().moves_left = moves;
        assert!(g.can_move(gun, at), "the step itself is open");
        assert_eq!(ai.condemn_step(&mut g, 0, gun), condemned);
        assert_eq!(g.units.contains_key(&apostle), !condemned);
        assert_eq!(g.units[&gun].pos, if condemned { at } else { start });
    }
}

/// Turns 125-140 of the same game: the chase after China's Apostles moved 32
/// of our soldiers while we were at war with Macedon.
#[test]
fn a_soldier_is_on_a_siege_when_its_group_is_sent_to_a_near_enemy_city() {
    let (mut g, mut ai) = fixture();
    let near = g.spawn_test_unit("musketman", 0, (20, 12));
    let far = g.spawn_test_unit("musketman", 0, (12, 12));
    let mut group = ForceGroup {
        id: near,
        domain: ForceDomain::Land,
        units: vec![near, far],
        anchor: (20, 12),
        objective: (26, 12),
        focus_target: None,
        posture: ForcePosture::Advance,
        readiness: 1.0,
        local_strength_ratio: 3.0,
    };
    ai.force_groups = vec![group.clone()];
    assert!(ai.is_on_a_siege(&g, 0, near));
    assert!(!ai.is_on_a_siege(&g, 0, far));
    group.objective = (22, 12);
    ai.force_groups = vec![group];
    assert!(!ai.is_on_a_siege(&g, 0, near), "no city stands there");
}
