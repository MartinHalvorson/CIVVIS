use super::*;

const HOME: Pos = (8, 8);

/// Open grassland with our city, contaminated one tile around it.
fn struck() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 30, 20, 71_204, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.river_edges = [false; 6];
    }
    g.found_city_for(0, HOME, None);
    g.turn = 180;
    g.current = 0;
    for pos in g.wdisk(HOME, 1) {
        g.map.tiles.get_mut(&pos).unwrap().fallout_until = 190;
    }
    (g, AdvancedAi::new())
}

fn next_turn(g: &mut Game, uid: u32) {
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = 2.0;
    unit.acted = false;
}

#[test]
fn a_builder_in_the_city_cleans_it_for_one_charge() {
    let (mut g, mut ai) = struck();
    let builder = g.spawn_test_unit("builder", 0, HOME);
    let charges = g.units[&builder].charges;
    assert_eq!(
        ai.clean_the_city_center_step(&mut g, 0, builder),
        Some(true)
    );
    assert!(!g.fallout_at(HOME));
    assert_eq!(g.units[&builder].charges, charges - 1);
    assert_eq!(g.units[&builder].moves_left, 0.0);
    // Its neighbours stay contaminated, and there is nothing left to do here.
    assert!(g.fallout_at((9, 8)));
    assert_eq!(ai.center_to_clean(&g, 0, builder), None);
}

#[test]
fn the_last_charge_spends_the_builder_and_a_warrior_cannot_clean() {
    let (mut g, _) = struck();
    let warrior = g.spawn_test_unit("warrior", 0, HOME);
    assert!(g
        .apply(0, &Action::ClearContamination { unit: warrior })
        .is_err());
    let builder = g.spawn_test_unit("builder", 0, HOME);
    g.units.get_mut(&builder).unwrap().charges = 1;
    g.apply(0, &Action::ClearContamination { unit: builder })
        .unwrap();
    assert!(!g.units.contains_key(&builder));
    assert!(!g.fallout_at(HOME));
}

#[test]
fn a_builder_nearby_walks_up_and_cleans_on_the_second_turn() {
    let (mut g, mut ai) = struck();
    let builder = g.spawn_test_unit("builder", 0, (11, 8));
    assert_eq!(
        ai.clean_the_city_center_step(&mut g, 0, builder),
        Some(true)
    );
    assert!(g.fallout_at(HOME));
    assert!(g.wdist(g.units[&builder].pos, HOME) < 3);
    next_turn(&mut g, builder);
    // Still on its way, so the step out of the fallout leaves it alone.
    ai.leave_the_fallout(&mut g, 0);
    assert_eq!(
        ai.clean_the_city_center_step(&mut g, 0, builder),
        Some(true)
    );
    assert!(!g.fallout_at(HOME));
}

#[test]
fn a_wounded_builder_enters_only_to_clean_at_once() {
    let (mut g, mut ai) = struck();
    let builder = g.spawn_test_unit("builder", 0, (11, 8));
    g.units.get_mut(&builder).unwrap().hp = 50;
    ai.clean_the_city_center_step(&mut g, 0, builder);
    assert!(!g.fallout_at(g.units[&builder].pos), "it would not survive");
    g.remove_unit(builder);
    let near = g.spawn_test_unit("builder", 0, (9, 8));
    g.units.get_mut(&near).unwrap().hp = 50;
    assert_eq!(ai.clean_the_city_center_step(&mut g, 0, near), Some(true));
    assert!(!g.fallout_at(HOME));
}

#[test]
fn a_ready_builder_cleans_its_own_center_before_travelling_to_the_capital() {
    let (mut g, _) = struck();
    let other = (12, 8);
    g.found_city_for(0, other, None);
    g.map.tiles.get_mut(&other).unwrap().fallout_until = g.turn + 10;
    let here = g.spawn_test_unit("builder", 0, other);
    let free = g.spawn_test_unit("military_engineer", 0, (13, 8));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(ai.center_to_clean(&g, 0, here), Some(HOME));
    std::sync::Arc::make_mut(&mut g.host_observed).extend([HOME, other]);
    ai.rival_rules_frozen = true;
    assert_eq!(ai.center_to_clean(&g, 0, here), Some(HOME));
    ai.rival_rules_frozen = false;
    assert_eq!(ai.center_to_clean(&g, 0, here), Some(other));
    assert_eq!(ai.center_to_clean(&g, 0, free), Some(HOME));
    let charges = g.units[&here].charges;
    assert_eq!(ai.clean_the_city_center_step(&mut g, 0, here), Some(true));
    assert_eq!(g.units[&here].charges, charges - 1);
    assert_eq!(g.units[&here].pos, other);
    assert!(!g.fallout_at(other));
    assert!(g.fallout_at(HOME));
}

#[test]
fn an_engineer_cannot_reserve_a_center_it_cannot_clear_now() {
    let (mut g, _) = struck();
    let other = (12, 8);
    g.found_city_for(0, other, None);
    g.map.tiles.get_mut(&other).unwrap().fallout_until = g.turn + 10;
    let engineer = g.spawn_test_unit("military_engineer", 0, other);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    std::sync::Arc::make_mut(&mut g.host_observed).extend([HOME, other]);
    assert_eq!(ai.center_to_clean(&g, 0, engineer), Some(other));
    g.units.get_mut(&engineer).unwrap().moves_left = 0.0;
    assert_ne!(ai.center_to_clean(&g, 0, engineer), Some(other));
    next_turn(&mut g, engineer);
    ai.set_refused_builder_operations(BTreeMap::from([(
        engineer,
        BTreeMap::from([(
            Some(other),
            BTreeSet::from([Name::new("clear_contamination")]),
        )]),
    )]));
    assert_eq!(ai.center_to_clean(&g, 0, engineer), None);
}

#[test]
fn only_the_nearest_goes_and_a_refused_one_does_not() {
    let (mut g, mut ai) = struck();
    let near = g.spawn_test_unit("builder", 0, (10, 8));
    let far = g.spawn_test_unit("military_engineer", 0, (13, 8));
    assert_eq!(ai.center_to_clean(&g, 0, near), Some(HOME));
    assert_eq!(ai.center_to_clean(&g, 0, far), None);
    ai.set_refused_builder_operations(BTreeMap::from([(
        near,
        BTreeMap::from([(
            Some(HOME),
            BTreeSet::from([Name::new("clear_contamination")]),
        )]),
    )]));
    assert_eq!(ai.center_to_clean(&g, 0, near), None);
    assert_eq!(ai.center_to_clean(&g, 0, far), Some(HOME));
}
