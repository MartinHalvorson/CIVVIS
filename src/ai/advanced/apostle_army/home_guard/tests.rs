use super::*;

const RIVAL: Pos = (10, 8);

fn watch() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(2, 60, 24, 936_312, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (6, 8), None);
    g.players[0].religion = Some("Buddhism".into());
    let far = g.spawn_unit("apostle", 0, (17, 8));
    let first = g.spawn_unit("apostle", 0, (9, 8));
    let second = g.spawn_unit("apostle", 0, (11, 7));
    let third = g.spawn_unit("apostle", 0, (10, 9));
    let fourth = g.spawn_unit("apostle", 0, (12, 8));
    for uid in [first, second, third, fourth, far] {
        let unit = g.units.get_mut(&uid).unwrap();
        unit.religion = g.players[0].religion.clone();
        unit.charges = 3;
    }
    let rival = g.spawn_unit("missionary", 1, RIVAL);
    let unit = g.units.get_mut(&rival).unwrap();
    unit.religion = Some("Hinduism".into());
    unit.hp = 24;
    g.current = 0;
    g.turn = 80;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_last_charge_joins_the_army();
    assert_eq!(ai.army_prey(&g, 0, far, true), Some(RIVAL));
    (g, ai, far, first, second)
}

#[test]
fn a_fresh_intruder_still_calls_the_distant_spreader() {
    let (mut g, ai, far, _, _) = watch();
    let rival = g.units.values().find(|u| u.pos == RIVAL).unwrap().id;
    g.units.get_mut(&rival).unwrap().hp = 100;
    assert_eq!(ai.army_prey(&g, 0, far, true), Some(RIVAL));
    assert!(!ai.home_guard_covers(&g, 0, far, RIVAL));
    assert_eq!(ai.army_apostle_step(&mut g, 0, far), Some(true));
}

#[test]
fn four_on_watch_leave_the_distant_spreader_free() {
    let (mut g, ai, far, first, _) = watch();
    assert!(ai.home_guard_covers(&g, 0, far, RIVAL));
    assert_eq!(ai.army_apostle_step(&mut g, 0, far), None);
    assert_eq!(g.units[&far].pos, (17, 8));
    assert_eq!(ai.army_apostle_step(&mut g, 0, first), Some(true));
}

#[test]
fn a_war_keeps_the_extra_cover() {
    let (mut g, ai, far, _, _) = watch();
    g.at_war.insert((0, 1));
    assert!(!ai.home_guard_covers(&g, 0, far, RIVAL));
    g.at_war.clear();
    assert!(ai.home_guard_covers(&g, 0, far, RIVAL));
}

#[test]
fn three_guards_or_a_wounded_partner_still_get_help() {
    let (mut g, ai, far, _, second) = watch();
    g.units.get_mut(&second).unwrap().hp = RETREAT_FLOOR;
    assert!(!ai.home_guard_covers(&g, 0, far, RIVAL));
    g.units.get_mut(&second).unwrap().hp = 100;
    g.units.get_mut(&second).unwrap().religion = Some("Hinduism".into());
    assert!(!ai.home_guard_covers(&g, 0, far, RIVAL));
    g.remove_unit(second);
    assert_eq!(ai.army_apostle_step(&mut g, 0, far), Some(true));
    assert!(g.wdist(g.units[&far].pos, RIVAL) < 7);
}

#[test]
fn a_guard_that_spent_its_moves_cannot_finish_the_fight() {
    let (mut g, ai, far, first, _) = watch();
    for u in g.units.values_mut() {
        if u.owner == 0 && u.id != far {
            u.moves_left = 0.0;
        }
    }
    assert!(!ai.home_guard_covers(&g, 0, far, RIVAL));
    g.units.get_mut(&first).unwrap().moves_left = 4.0;
    assert!(ai.home_guard_covers(&g, 0, far, RIVAL));
}

#[test]
fn a_debater_and_a_kept_charge_still_join_the_hunt() {
    for debater in [true, false] {
        let (mut g, ai, far, _, _) = watch();
        if debater {
            g.units
                .get_mut(&far)
                .unwrap()
                .promotions
                .insert(crate::name!("debater"));
        } else {
            g.units.get_mut(&far).unwrap().charges = 1;
            assert!(ai.keeps_its_last_charge(&g, 0, far));
        }
        assert_eq!(ai.army_apostle_step(&mut g, 0, far), Some(true));
        assert!(g.wdist(g.units[&far].pos, RIVAL) < 7);
    }
}

#[test]
fn a_second_intruder_can_split_the_local_guards() {
    let (mut g, ai, far, first, second) = watch();
    g.spawn_unit("scout", 0, (8, 6));
    let other = (8, 5);
    let rival = g.spawn_unit("missionary", 1, other);
    let unit = g.units.get_mut(&rival).unwrap();
    unit.religion = Some("Hinduism".into());
    unit.hp = 1;
    assert_eq!(ai.army_prey(&g, 0, first, true), Some(other));
    assert_eq!(ai.army_prey(&g, 0, second, true), Some(RIVAL));
    assert!(!ai.home_guard_covers(&g, 0, far, RIVAL));
}
