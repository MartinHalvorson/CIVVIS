use super::*;

/// Our capital on flat grass with four barbarian soldiers two tiles out and
/// two Warriors of ours inside it; population 4, turn 20. The controller
/// reads raids as the live seat does (`garrison-under-fire`) and wants more
/// cities than it has.
fn raided_capital(rule: bool) -> (Game, BasicAi, u32) {
    let mut g = Game::new_full(2, 30, 20, 91_780, 250, 0, true);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    for player in 0..2 {
        let settler = g
            .player_unit_ids(player)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each player opens with a settler");
        g.current = player;
        g.apply(player, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.current = 0;
    g.turn = 20;
    let cid = g.player_city_ids(0)[0];
    let home = g.cities[&cid].pos;
    g.cities.get_mut(&cid).unwrap().pop = 4;
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let barb = g.barb_pid.expect("a barbarian seat");
    let on_map = |g: &Game, ring: Vec<Pos>| -> Vec<Pos> {
        ring.into_iter()
            .filter(|pos| g.map.get(*pos).is_some())
            .collect()
    };
    let ring = on_map(&g, g.wring(home, 2));
    assert!(
        ring.len() >= 4,
        "the capital stands clear of the map's edge"
    );
    for (index, pos) in ring.iter().take(4).enumerate() {
        g.spawn_test_unit(if index == 0 { "slinger" } else { "warrior" }, barb, *pos);
    }
    let beside = on_map(&g, g.wring(home, 1));
    assert!(beside.len() >= 2);
    g.spawn_test_unit("warrior", 0, beside[0]);
    g.spawn_test_unit("warrior", 0, beside[1]);
    let mut ai = BasicAi::new();
    ai.garrison_under_fire = true;
    ai.raid_yields_to_a_due_settler = rule;
    ai.w.city_target = 6.0;
    ai.w.settler_min_pop = 2.0;
    ai.w.settler_stop_turn = 200.0;
    (g, ai, cid)
}

fn settlers_in_hand(g: &Game) -> usize {
    g.player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.units[uid].kind == "settler")
        .count()
}

#[test]
fn off_the_raid_asks_for_its_four_bodies() {
    let (g, ai, cid) = raided_capital(false);
    assert!(ai.settler_due(&g, 0, cid, 1, 0) && ai.has_practical_settle_site(&g, 0));
    assert_eq!(ai.raid_body_ceiling(&g, 0, cid, 4), RAID_BODIES);
    assert_eq!(ai.barbarian_local_defenders_for_controller(&g, 0, cid), 2);
    assert_eq!(ai.barbarian_defense_gap(&g, 0, cid), 2);
}

#[test]
fn a_due_settler_lowers_the_raid_to_one_body() {
    let (g, ai, cid) = raided_capital(true);
    assert!(ai.settler_due(&g, 0, cid, 1, 0) && ai.has_practical_settle_site(&g, 0));
    assert_eq!(
        ai.raid_body_ceiling(&g, 0, cid, 4),
        RAID_BODIES_BESIDE_A_DUE_SETTLER
    );
    assert_eq!(
        ai.barbarian_defense_gap(&g, 0, cid),
        0,
        "the local bodies answer the raid while the Settler is due"
    );
    // One of the two soldiers falls: the one left still answers it.
    let mut thin = g.clone();
    let fallen = thin.player_unit_ids(0)[0];
    thin.remove_unit(fallen);
    assert_eq!(
        ai.barbarian_local_defenders_for_controller(&thin, 0, cid),
        1
    );
    assert_eq!(ai.barbarian_defense_gap(&thin, 0, cid), 0);
    // The first body is still asked for.
    let mut bare = g.clone();
    for uid in bare.player_unit_ids(0) {
        bare.remove_unit(uid);
    }
    assert_eq!(
        ai.barbarian_defense_gap(&bare, 0, cid),
        RAID_BODIES_BESIDE_A_DUE_SETTLER
    );
}

#[test]
fn a_city_below_the_settler_floor_keeps_the_four() {
    let (mut g, ai, cid) = raided_capital(true);
    g.cities.get_mut(&cid).unwrap().pop = 1;
    assert!(!ai.settler_due(&g, 0, cid, 1, 0));
    assert_eq!(ai.raid_body_ceiling(&g, 0, cid, 4), RAID_BODIES);
    assert_eq!(ai.barbarian_defense_gap(&g, 0, cid), 2);
}

#[test]
fn a_settler_at_the_head_of_the_queue_keeps_its_place() {
    let (mut g, ai, cid) = raided_capital(true);
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    // Counted in hand, the queued Settler fills the pipeline: the city is no
    // longer due one, and it is the queued Settler that holds the ceiling.
    assert_eq!(
        ai.raid_body_ceiling(&g, 0, cid, 4),
        RAID_BODIES_BESIDE_A_DUE_SETTLER
    );
    assert_eq!(ai.barbarian_defense_gap(&g, 0, cid), 0);
}

#[test]
fn a_settler_already_walking_gives_the_raid_its_four_again() {
    let (mut g, ai, cid) = raided_capital(true);
    let home = g.cities[&cid].pos;
    g.spawn_test_unit("settler", 0, home);
    assert_eq!(settlers_in_hand(&g), 1);
    if !ai.settler_due(&g, 0, cid, 1, 1) {
        assert_eq!(ai.raid_body_ceiling(&g, 0, cid, 4), RAID_BODIES);
        assert_eq!(ai.barbarian_defense_gap(&g, 0, cid), 2);
    }
}

#[test]
fn a_raid_no_larger_than_the_bound_reads_nothing() {
    let (g, ai, cid) = raided_capital(true);
    assert_eq!(
        ai.raid_body_ceiling(&g, 0, cid, RAID_BODIES_BESIDE_A_DUE_SETTLER),
        RAID_BODIES
    );
    assert_eq!(
        ai.raid_body_ceiling(&g, 0, cid, RAID_BODIES_BESIDE_A_DUE_SETTLER + 1),
        RAID_BODIES_BESIDE_A_DUE_SETTLER
    );
}
