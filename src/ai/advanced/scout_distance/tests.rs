use super::*;

fn board() -> (Game, AdvancedAi, u32, Pos) {
    let mut g = Game::new_full(2, 28, 18, 717009, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = None;
        tile.owner_city = None;
        tile.district = None;
        tile.river_edges = [false; 6];
    }
    g.current = 0;
    let home = crate::hex::offset_to_axial(17, 9);
    g.found_city_for(0, home, None);
    let scout = g.spawn_test_unit("scout", 0, g.nbrs(home)[0]);
    g.players[0].explored = g.wdisk(home, 4).into_iter().collect();
    (g, AdvancedAi::new(), scout, home)
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
        rush: false,
    }
}

#[cfg(any())]
fn free_scout_leaves_home_and_continues_revealing_distant_ground() {
    let (mut g, mut ai, scout, home) = board();
    ai.chokepoint_garrison = true;
    let known = g.players[0].explored.len();
    for _ in 0..8 {
        g.turn += 1;
        let moves = g.unit_max_moves(scout);
        let unit = g.units.get_mut(&scout).unwrap();
        unit.moves_left = moves;
        unit.moved = false;
        unit.acted = false;
        unit.attacks_left = 1;
        assert!(ai.advanced_military_step_with_decline(&mut g, 0, scout, &plan(), true));
    }
    assert!(g.wdist(home, g.units[&scout].pos) >= 7);
    assert!(g.players[0].explored.len() > known + 15);
}

#[cfg(any())]
fn routine_gate_goes_to_a_combat_unit_instead_of_the_scout() {
    let (mut g, mut ai, scout, _) = board();
    for row in 0..18 {
        if row != 9 {
            let at = crate::hex::offset_to_axial(14, row);
            g.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("mountain");
        }
    }
    let gap = crate::hex::offset_to_axial(14, 9);
    g.units.get_mut(&scout).unwrap().pos = gap;
    let warrior = g.spawn_test_unit("warrior", 0, crate::hex::offset_to_axial(16, 9));
    g.found_city_for(1, crate::hex::offset_to_axial(8, 9), None);
    g.players[0].explored = g.map.tiles.keys().copied().collect();
    ai.chokepoint_garrison = true;
    ai.chokepoint_gate_plan(&g, 0);
    assert_eq!(ai.chokepoint_gates.post(scout), None);
    assert!(ai.chokepoint_gates.post(warrior).is_some());
}

#[cfg(any())]
fn bound_guard_and_frozen_controller_keep_their_existing_roles() {
    let (mut g, mut ai, scout, home) = board();
    let settler = g.spawn_test_unit("settler", 0, home);
    ai.settler_guards.insert(settler, scout);
    assert_eq!(ai.distance_scout_step(&mut g, 0, scout), None);
    ai.settler_guards.clear();
    assert!(ai.distance_scout_available(&g, 0, scout));
    ai.base.explore_commit = false;
    assert_eq!(ai.distance_scout_step(&mut g, 0, scout), None);
}

#[cfg(any())]
fn fully_charted_map_does_not_issue_exploration_orders() {
    let (mut g, mut ai, scout, _) = board();
    g.players[0].explored = g.map.tiles.keys().copied().collect();
    assert_eq!(ai.distance_scout_step(&mut g, 0, scout), None);
}

#[cfg(any())]
fn a_wounded_scout_recovers_before_returning_to_exploration() {
    let (mut g, mut ai, scout, home) = board();
    g.units.get_mut(&scout).unwrap().pos = home;
    g.units.get_mut(&scout).unwrap().hp = 20;
    let known = g.players[0].explored.len();
    ai.advanced_military_step_with_decline(&mut g, 0, scout, &plan(), true);
    assert_eq!(g.units[&scout].pos, home);
    assert_eq!(g.players[0].explored.len(), known);
}

/// See `rival_lead_goal`: met-major ground with no known city draws the lead
/// scout to the fog beside it.
#[cfg(any())]
fn the_lead_scout_looks_for_an_unseen_rival_city() {
    let (mut g, mut ai, scout, home) = board();
    // A strip of a rival's ground, seen once, seven tiles west of home.
    let border: Vec<Pos> = (7..=11)
        .map(|row| crate::hex::offset_to_axial(9, row))
        .collect();
    g.players[0].explored.extend(border.iter().copied());
    assert_eq!(ai.rival_lead_goal(&g, 0, scout), None, "no lead yet");
    g.unseen_major_borders.extend(border.iter().copied());
    let goal = ai.rival_lead_goal(&g, 0, scout).expect("a lead");
    assert!(!g.players[0].explored.contains(&goal));
    assert!(border.iter().any(|pos| g.wdist(*pos, goal) <= 3));
    let start = g.wdist(g.units[&scout].pos, goal);
    for _ in 0..3 {
        g.turn += 1;
        let moves = g.unit_max_moves(scout);
        let unit = g.units.get_mut(&scout).unwrap();
        unit.moves_left = moves;
        unit.moved = false;
        unit.acted = false;
        ai.distance_scout_step(&mut g, 0, scout);
    }
    assert!(
        g.wdist(g.units[&scout].pos, goal) < start,
        "the scout heads for the rival's ground"
    );
    // A second scout keeps the ordinary sweep.
    let second = g.spawn_test_unit("scout", 0, g.nbrs(home)[1]);
    assert_eq!(ai.rival_lead_goal(&g, 0, second), None);
}

/// Inside `settle-sooner` (`ai/charted_fog_goal.rs`): the lead is held while
/// it is still fog beside the rival's ground, not re-picked each turn as the
/// candidate nearest wherever the scout now stands.
#[cfg(any())]
fn the_lead_scout_holds_its_lead_inside_settle_sooner() {
    let (mut g, mut ai, scout, _home) = board();
    let border: Vec<Pos> = (5..=13)
        .map(|row| crate::hex::offset_to_axial(9, row))
        .collect();
    g.players[0].explored.extend(border.iter().copied());
    g.unseen_major_borders.extend(border.iter().copied());
    // The scout stands at one end of the rival's strip and takes a lead there.
    g.units.get_mut(&scout).unwrap().pos = border[0];
    ai.enable_settle_sooner();
    let lead = ai.rival_lead_goal(&g, 0, scout).expect("a lead");
    assert!(
        g.wdist(border[0], lead) <= 2,
        "the lead is beside the scout"
    );
    ai.base
        .explore_goal
        .borrow_mut()
        .insert(scout, (lead, g.turn));
    // At the strip's other end other fog is nearer. The old rule takes it;
    // the lead in hand stands.
    g.units.get_mut(&scout).unwrap().pos = border[8];
    assert!(g.wdist(border[8], lead) >= 6);
    ai.disable_settle_sooner();
    let nearest = ai.rival_lead_goal(&g, 0, scout).expect("a lead");
    assert_ne!(nearest, lead);
    assert!(g.wdist(border[8], nearest) < g.wdist(border[8], lead));
    ai.enable_settle_sooner();
    assert_eq!(ai.rival_lead_goal(&g, 0, scout), Some(lead));
    // Once seen, it is no longer a lead, and the next one is the fog the
    // charted walk reaches first.
    g.players[0].explored.insert(lead);
    let next = ai.rival_lead_goal(&g, 0, scout).expect("another lead");
    assert_ne!(next, lead);
    assert!(g.wdist(border[8], next) <= 2);
}
