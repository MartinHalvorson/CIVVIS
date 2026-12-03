//! The coastal clock observes turns, and never counts a replan as a voyage.

use super::*;

#[test]
fn returning_to_the_same_coastal_pocket_is_not_a_progressing_crossing() {
    let g = Game::new_full(2, 40, 30, 211, 250, 0, false);
    let mut circling = NativeShoreWatch::default();
    let mut crossing = NativeShoreWatch::default();
    for i in 0..SHORE_WINDOW {
        let turn = 65 + i as u32;
        crossing.see_water(turn, (10 + i as i32, 12));
        circling.see_water(turn, ([10, 11, 11, 10][i % 4], 12));
        circling.see_water(turn, (35, 25));
    }
    assert!(circling.loops(&g));
    assert!(!crossing.loops(&g));
    circling.see_water(80, (11, 12));
    assert!(!circling.loops(&g));
}

fn coast_board() -> (Game, AdvancedAi, u32, Pos, Pos) {
    use std::sync::Arc;
    let mut g = Game::new_full(2, 40, 30, 389, 250, 0, false);
    for uid in g.player_unit_ids(0).into_iter().chain(g.player_unit_ids(1)) {
        g.remove_unit(uid);
    }
    let home = (8, 10);
    let sea = (13, 10);
    let landing = (13, 11);
    let district = g.wdisk(sea, 8);
    for &pos in &district {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = if pos == sea {
            crate::name!("coast")
        } else {
            crate::name!("grassland")
        };
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.river_edges = [false; 6];
        tile.cliff_edges = [false; 6];
        tile.riverside = pos == landing;
        g.players[0].explored.insert(pos);
    }
    Arc::make_mut(&mut g.host_observed).extend(district);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.found_city_for(0, home, None);
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let uid = g.spawn_test_unit("settler", 0, sea);
    g.turn = 70;
    let other_sites: Vec<_> = g
        .wdisk(sea, SHORE_SITE_RADIUS)
        .into_iter()
        .filter(|p| *p != landing)
        .collect();
    Arc::make_mut(&mut g.blocked_city_sites).extend(other_sites);

    let mut ai = AdvancedAi::new();
    ai.settler_walk_deadline = true;
    ai.settlement_safety = true;
    ai.enable_live_formationless_settler_shadow();
    ai.settler_walk_clock.insert(uid, (30, 70, 22));
    let watch = ai.native_settler_shore.entry(uid).or_default();
    for i in 0..SHORE_WINDOW {
        watch.see_water(63 + i as u32, if i % 3 == 0 { (12, 10) } else { sea });
    }
    (g, ai, uid, sea, landing)
}

#[test]
fn coastal_loop_only_lands_at_a_seen_legal_city_site_then_founds() {
    use std::sync::Arc;
    let (mut g, mut ai, uid, sea, landing) = coast_board();
    assert!(g.is_embarked(&g.units[&uid]));
    assert!(g.can_move(uid, landing));
    Arc::make_mut(&mut g.host_observed).remove(&landing);
    assert!(!ai.native_settler_lands_after_coastal_loop(&mut g, 0, uid));
    assert_eq!(g.units[&uid].pos, sea);
    Arc::make_mut(&mut g.host_observed).insert(landing);
    Arc::make_mut(&mut g.blocked_city_sites).insert(landing);
    assert!(!ai.native_settler_lands_after_coastal_loop(&mut g, 0, uid));
    Arc::make_mut(&mut g.blocked_city_sites).remove(&landing);
    assert!(ai.native_settler_lands_after_coastal_loop(&mut g, 0, uid));
    assert_eq!(g.units[&uid].pos, landing);
    assert_eq!(
        ai.native_settler_shore[&uid].landing.map(|plan| plan.site),
        Some(landing)
    );
    g.turn += 1;
    g.units.get_mut(&uid).unwrap().moves_left = 2.0;
    ai.note_native_settler_shore(&g, 0, uid);
    assert!(ai.native_settler_lands_after_coastal_loop(&mut g, 0, uid));
    assert_eq!(g.cities[&g.city_at(landing).unwrap()].owner, 0);
}

#[test]
fn progressing_native_voyages_and_modeled_seats_do_not_use_the_shore_fallback() {
    use std::sync::Arc;
    let (mut g, mut ai, uid, sea, _) = coast_board();
    let mut watch = NativeShoreWatch::default();
    for i in 0..SHORE_WINDOW {
        watch.see_water(63 + i as u32, (6 + i as i32, 10));
    }
    let old = ai.native_settler_shore.insert(uid, watch).unwrap();
    assert!(!ai.native_settler_lands_after_coastal_loop(&mut g, 0, uid));
    assert_eq!(g.units[&uid].pos, sea);
    ai.native_settler_shore.insert(uid, old);
    Arc::make_mut(&mut g.host_observed).clear();
    assert!(!ai.native_settler_lands_after_coastal_loop(&mut g, 0, uid));
    assert_eq!(g.units[&uid].pos, sea);
}
