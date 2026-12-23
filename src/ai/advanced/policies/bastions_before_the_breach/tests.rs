use super::*;

/// A Classical Republic at war with a neighbour whose two Swordsmen stand
/// five tiles from our undamaged walled city. Retainers sits in the
/// wildcard.
fn approach() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new(2, 30, 20, 75, 250, 0);
    for pid in 0..2 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g.found_city_for(0, (10, 10), None);
    let cid = g.player_city_ids(0)[0];
    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings.push(crate::name!("walls"));
    city.wall_hp = 100;
    let ring: Vec<_> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| g.wdist(*pos, (10, 10)) == 5)
        .take(2)
        .collect();
    for pos in &ring {
        g.spawn_test_unit("swordsman", 1, *pos);
    }
    // A Scout beside them, so the column is in sight.
    let watch = g
        .nbrs(ring[0])
        .into_iter()
        .find(|pos| !ring.contains(pos))
        .unwrap();
    g.spawn_test_unit("scout", 0, watch);
    g.turn = 70;
    g.at_war.insert((0, 1));
    let p = &mut g.players[0];
    p.government = Some("classical_republic".into());
    p.gold = 60.0;
    p.gold_per_turn = 5.0;
    p.civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("craftsmanship"),
        crate::name!("political_philosophy"),
        crate::name!("state_workforce"),
        crate::name!("defensive_tactics"),
        crate::name!("civil_service"),
    ]);
    p.policies.extend([
        crate::name!("retainers"),
        crate::name!("charismatic_leader"),
        crate::name!("urban_planning"),
        crate::name!("god_king"),
    ]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.bastions_before_the_breach = true;
    (g, ai, cid)
}

#[test]
fn soldiers_on_the_way_bring_bastions_before_any_damage() {
    let (mut g, ai, cid) = approach();
    assert!(AdvancedAi::bastions_window(&g, 0).is_none());
    assert_eq!(ai.bastions_before_the_breach(&g, 0).unwrap().city, cid);
    let before = g.city_strength(cid);
    for _ in 0..2 {
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        let cards = &g.players[0].policies;
        assert!(cards.contains(&crate::name!("bastions")), "{cards:?}");
        assert!(cards.contains(&crate::name!("urban_planning")), "{cards:?}");
    }
    assert!(g.city_strength(cid) >= before + 6.0);
}

#[test]
fn peace_and_the_gene_off_leave_the_deck_alone() {
    let (mut g, mut ai, _) = approach();
    ai.bastions_before_the_breach = false;
    assert!(ai.bastions_before_the_breach(&g, 0).is_none());
    ai.bastions_before_the_breach = true;
    g.at_war.clear();
    assert!(ai.bastions_before_the_breach(&g, 0).is_none());
}

#[test]
fn a_lone_scout_party_of_a_weak_enemy_does_not_call_for_it() {
    let (mut g, ai, _) = approach();
    let first = g.player_unit_ids(1)[0];
    g.remove_unit(first);
    g.observed_military_power =
        std::sync::Arc::new(std::collections::BTreeMap::from([(0, 200.0), (1, 60.0)]));
    assert!(ai.bastions_before_the_breach(&g, 0).is_none());
    g.observed_military_power =
        std::sync::Arc::new(std::collections::BTreeMap::from([(0, 100.0), (1, 160.0)]));
    assert!(ai.bastions_before_the_breach(&g, 0).is_some());
}

#[test]
fn conscription_stays_while_the_army_needs_it() {
    let (mut g, _, _) = approach();
    let card = crate::name!("conscription");
    for x in 0..8 {
        g.spawn_test_unit("swordsman", 0, (2 + x, 3));
    }
    g.players[0].gold_per_turn = 2.0;
    assert!(!AdvancedAi::bastions_may_displace_early(&g, 0, &card));
    g.players[0].gold_per_turn = 40.0;
    assert!(AdvancedAi::bastions_may_displace_early(&g, 0, &card));
}
