use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Seat 0 with a capital at (3, 6), a Settler at (8, 6) and a barbarian
/// warrior beside it at (9, 6); open grassland everywhere.
fn board() -> (Game, AdvancedAi, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 7925, 250, 1, true);
    g.current = 0;
    g.clear_mirror_cities();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.river_edges = [true; 6];
    }
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let capital = g.spawn_test_unit("settler", 0, (3, 6));
    g.apply(0, &Action::FoundCity { unit: capital }).unwrap();
    let here = (8, 6);
    let uid = g.spawn_test_unit("settler", 0, here);
    g.spawn_test_unit("warrior", g.barb_pid.unwrap(), (9, 6));
    let mut ai = AdvancedAi::new();
    ai.settlement_safety = true;
    ai.settler_founds_when_stalled = true;
    ai.settler_founds_under_raiders = false;
    (g, ai, uid, here)
}

/// The only way out is a legal step beside the warrior. The guard
/// declines that step. The site itself is legal and can survive it.
fn held_on_the_march() -> (Game, AdvancedAi, u32, Pos) {
    let (mut g, mut ai, uid, here) = board();
    let raider = (9, 6);
    let gap = g
        .nbrs(here)
        .into_iter()
        .find(|&pos| g.wdist(pos, raider) == 1)
        .unwrap();
    for pos in g.nbrs(here) {
        if pos != gap && pos != raider {
            g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        }
    }
    let target = (14, 6);
    ai.settler_targets.insert(uid, target);
    ai.settler_blocked_turns.insert(uid, 1);
    ai.enable_settler_founds_under_raiders();
    assert!(g.can_found_city(uid));
    assert_eq!(g.route_step(uid, target, 0), Some(gap));
    assert!(g.can_move(uid, gap));
    assert!(!ai.settler_step_toward_safe(&mut g.clone(), 0, uid, target));
    (g, ai, uid, here)
}

#[cfg(any())]
fn the_second_hold_founds_with_or_without_detail_logging() {
    use crate::reasoning::{Journal, Level};

    let (g, ai, uid, here) = held_on_the_march();
    let mut quiet = g.clone();
    let start = quiet.log.len();
    assert!(ai.clone().advanced_settler_step(&mut quiet, 0, uid));
    assert!(quiet.city_at(here).is_some());
    assert!(quiet
        .log
        .since(start)
        .eq([(0, Action::FoundCity { unit: uid })].iter()));
    for level in [Level::Decision, Level::Detail] {
        let mut game = g.clone();
        let mut planner = ai.clone();
        let journal = Journal::recording();
        journal.set_ceiling(level);
        planner.attach_journal(journal.handle());
        assert!(planner.advanced_settler_step(&mut game, 0, uid));
        assert!(game.log.since(start).eq(quiet.log.since(start)));
        assert_eq!(
            journal
                .since(0)
                .thoughts
                .iter()
                .any(|thought| thought.headline.starts_with("Settler HELD")),
            level == Level::Detail
        );
    }
}

#[cfg(any())]
fn a_first_hold_or_a_disabled_fallback_leaves_the_settler_in_place() {
    let (g, ai, uid, here) = held_on_the_march();
    for enabled in [false, true] {
        let mut game = g.clone();
        let mut planner = ai.clone();
        planner.settler_founds_under_raiders = enabled;
        if enabled {
            planner.settler_blocked_turns.remove(&uid);
        }
        planner.advanced_settler_step(&mut game, 0, uid);
        assert_eq!(game.units[&uid].pos, here);
        assert!(game.city_at(here).is_none());
    }
}

#[cfg(any())]
fn settler_founds_under_raiders_is_opt_in() {
    opt_in_off_in_both_controllers("settler-founds-under-raiders", |ai| {
        ai.settler_founds_under_raiders
    });
}

/// The stall fallback refuses the raider's tile risk stock; under the gene a
/// city replaces the Settler, since a barbarian never takes a city.
#[cfg(any())]
fn a_stalled_settler_among_raiders_founds_in_place() {
    let (mut g, mut ai, uid, here) = board();
    assert!(g.can_found_city(uid));
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(
        ai.settlement_tile_risk(&g, 0, Some(uid), here, &visible) > SETTLER_STEP_RISK_LIMIT,
        "fixture: the raider makes the tile risky"
    );
    let mut stock = g.clone();
    assert!(!ai.founds_where_it_stands(&mut stock, 0, uid, here));
    assert!(stock.city_at(here).is_none(), "stock: the risk refuses");

    ai.enable_settler_founds_under_raiders();
    assert!(ai.settler_threat_is_raiders_only(&g, 0, here, &visible));
    assert!(ai.founds_where_it_stands(&mut g, 0, uid, here));
    assert!(
        g.city_at(here).is_some(),
        "the city replaces the exposed settler"
    );
}

/// A major we are at war with in reach keeps the refusal: its army does take
/// cities.
#[cfg(any())]
fn a_major_at_war_in_reach_keeps_the_refusal() {
    let (mut g, mut ai, uid, here) = board();
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.spawn_test_unit("warrior", 1, (8, 8));
    ai.enable_settler_founds_under_raiders();
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(!ai.settler_threat_is_raiders_only(&g, 0, here, &visible));
    assert!(!ai.founds_where_it_stands(&mut g, 0, uid, here));
    assert!(g.city_at(here).is_none());
}

/// No hostile in reach is no raider threat (the tile risk itself is then low).
#[cfg(any())]
fn no_hostile_is_no_raider_threat() {
    let (mut g, mut ai, _uid, here) = board();
    let raiders: Vec<u32> = g
        .units
        .values()
        .filter(|unit| Some(unit.owner) == g.barb_pid)
        .map(|unit| unit.id)
        .collect();
    for raider in raiders {
        g.remove_unit(raider);
    }
    ai.enable_settler_founds_under_raiders();
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(!ai.settler_threat_is_raiders_only(&g, 0, here, &visible));
}

/// The safe-step hold's answer founds among raiders, and only under the gene
/// and with barbarians the only threat.
#[cfg(any())]
fn a_held_settler_among_raiders_founds() {
    let (g0, mut ai, uid, here) = board();
    let mut g = g0.clone();
    assert!(!ai.settler_founds_among_raiders(&mut g, 0, uid), "gene off");
    assert!(g.city_at(here).is_none());
    ai.enable_settler_founds_under_raiders();
    assert!(ai.settler_founds_among_raiders(&mut g, 0, uid));
    assert!(g.city_at(here).is_some());

    let mut at_war = g0.clone();
    at_war.at_war.insert((0, 1));
    at_war.at_war.insert((1, 0));
    at_war.spawn_test_unit("warrior", 1, (8, 8));
    assert!(!ai.settler_founds_among_raiders(&mut at_war, 0, uid));
    assert!(at_war.city_at(here).is_none());
}

/// Raiders strong enough to break the new city keep the refusal: live
/// barbarians do take cities (civvis-20261031T002934Z lost two).
#[cfg(any())]
fn raiders_that_would_break_the_city_keep_the_refusal() {
    let (mut g, mut ai, uid, here) = board();
    for pos in [(9, 7), (8, 7), (7, 6), (7, 7)] {
        g.spawn_test_unit("modern_armor", g.barb_pid.unwrap(), pos);
    }
    ai.enable_settler_founds_under_raiders();
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(ai.settler_threat_is_raiders_only(&g, 0, here, &visible));
    assert!(!ai.raiders_spare_the_city(&g, 0, uid, here, &visible));
    assert!(!ai.founds_where_it_stands(&mut g, 0, uid, here));
    assert!(g.city_at(here).is_none());
}

/// The stall fallback runs after the turn's march step, and a step onto hills
/// or across a river spends the whole allowance; Civilization VI then refuses
/// the found (`found_refused`, `moves: 0`: open3-fortify p3 t16, queue1-floor
/// p1 t23, 2026-11-28). The Settler holds the ground instead and founds it on
/// arrival at the next turn's start.
#[cfg(any())]
fn a_stalled_settler_without_movement_founds_its_ground_next_turn() {
    let (mut g, mut ai, uid, here) = board();
    let raiders: Vec<u32> = g
        .units
        .values()
        .filter(|unit| Some(unit.owner) == g.barb_pid)
        .map(|unit| unit.id)
        .collect();
    for raider in raiders {
        g.remove_unit(raider);
    }
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    assert!(g.can_found_city(uid), "fixture: the ground is a legal site");
    assert!(ai.founds_where_it_stands(&mut g, 0, uid, here));
    assert!(g.city_at(here).is_none(), "no found without movement");
    assert!(g.units.contains_key(&uid));
    assert_eq!(ai.settler_targets.get(&uid), Some(&here));
    assert!(journal
        .since(0)
        .thoughts
        .iter()
        .any(|thought| thought.headline == format!("Settler founds at {here:?} next turn")));

    // The next turn: its movement back, the arrival branch founds the ground.
    g.turn += 1;
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = 2.0;
    unit.acted = false;
    assert!(ai.advanced_settler_step(&mut g, 0, uid));
    assert!(g.city_at(here).is_some(), "the held ground is founded");
}
