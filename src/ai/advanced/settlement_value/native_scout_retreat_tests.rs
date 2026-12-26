use super::*;

const SCOUT_AT: Pos = (10, 10);

fn board(kind: &str, distance: i32, blocked: bool) -> (Game, AdvancedAi, u32, u32, Pos) {
    let mut g = Game::new_full(2, 32, 20, 48_550, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.cliff_edges = [false; 6];
    }
    if blocked {
        for p in g.nbrs(SCOUT_AT) {
            g.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("mountain");
        }
    }
    let barb = g.barb_pid.unwrap();
    g.at_war.insert((0, barb));
    g.at_war.insert((barb, 0));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let pos = (SCOUT_AT.0 + distance, SCOUT_AT.1);
    let settler = g.spawn_test_unit("settler", 0, pos);
    let scout = g.spawn_test_unit(kind, barb, SCOUT_AT);
    let mut ai = AdvancedAi::new();
    ai.enable_live_formationless_settler_shadow();
    ai.enable_live_settler_capture_lessons();
    ai.enable_live_barbarian_scouts_capture();
    ai.disable_barbarian_scouts_are_scouts();
    (g, ai, settler, scout, pos)
}

#[cfg(any())]
fn blocked_native_scout_at_three_tiles_is_approach_risk_not_an_urgent_retreat() {
    let (g, ai, settler, scout, pos) = board("scout", 3, true);
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(g.sees(&visible, SCOUT_AT));
    assert!(!g.threat_reach(scout).contains(&pos));
    assert!(!ai.barbarian_reach(&g, 0, pos, 6).covers(&g, pos));
    assert!(ai.settlement_tile_risk(&g, 0, Some(settler), pos, &visible) > SETTLER_STEP_RISK_LIMIT);
    let risk = ai.settlement_retreat_risk(&g, 0, settler, pos, &visible);
    assert!(risk > 0.0 && risk <= SETTLER_STEP_RISK_LIMIT);
}

#[cfg(any())]
fn retains_host_scout_floor_and_exact_terrain_reach_outside_it() {
    for (distance, blocked) in [(2, true), (3, false)] {
        let (g, ai, settler, scout, pos) = board("scout", distance, blocked);
        let visible = ai.battlefront_visibility(&g, 0);
        assert_eq!(g.threat_reach(scout).contains(&pos), !blocked);
        assert!(ai.barbarian_reach(&g, 0, pos, 6).covers(&g, pos));
        assert!(
            ai.settlement_retreat_risk(&g, 0, settler, pos, &visible) > SETTLER_STEP_RISK_LIMIT
        );
    }
}

#[cfg(any())]
fn other_raiders_and_unqualified_boards_retain_the_previous_retreat_read() {
    let (mut g, ai, settler, _, pos) = board("scout", 3, true);
    let visible = ai.battlefront_visibility(&g, 0);
    Arc::make_mut(&mut g.host_observed).remove(&SCOUT_AT);
    let prior = ai.settlement_tile_risk(&g, 0, Some(settler), pos, &visible);
    assert!(prior > SETTLER_STEP_RISK_LIMIT);
    assert_eq!(
        ai.settlement_retreat_risk(&g, 0, settler, pos, &visible),
        prior
    );

    let (g, ai, settler, _, pos) = board("horseman", 3, true);
    let visible = ai.battlefront_visibility(&g, 0);
    let prior = ai.settlement_tile_risk(&g, 0, Some(settler), pos, &visible);
    assert!(prior > SETTLER_STEP_RISK_LIMIT);
    assert_eq!(
        ai.settlement_retreat_risk(&g, 0, settler, pos, &visible),
        prior
    );
}
