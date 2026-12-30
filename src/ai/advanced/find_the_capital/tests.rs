use super::super::{GrandStrategy, StrategicPlan};
use super::*;
use crate::game::Game;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// Two empires on a flat, fully explored board, met and at peace. The
/// rival's original capital at (28, 11) is then taken off the board and its
/// surroundings put back in fog — what the live mirror shows of a capital
/// the seat has never seen — leaving one known rival city at (24, 11).
fn board() -> (Game, Pos) {
    let mut g = Game::new_full(2, 40, 24, 5_112_202, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.found_city_for(0, at(6, 11), None);
    let capital_pos = at(28, 11);
    let capital = g.found_city_for(1, capital_pos, None);
    assert!(
        g.cities[&capital].is_capital,
        "fixture: the rival's first city is its capital"
    );
    g.found_city_for(1, at(24, 11), None);
    g.record_contact(0, 1);
    g.players[0].explored = g.map.tiles.keys().copied().collect();
    // Unseen: the capital is not on the board, its plots belong to no known
    // city, and the ground around it was never revealed.
    g.cities.remove(&capital);
    for tile in g.map.tiles.values_mut() {
        if tile.owner_city == Some(capital) {
            tile.owner_city = None;
        }
    }
    for pos in g.wdisk(capital_pos, 2) {
        g.players[0].explored.remove(&pos);
    }
    g.at_war.clear();
    g.turn = 120;
    g.current = 0;
    (g, capital_pos)
}

fn domination() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Domination)
}

fn on() -> AdvancedAi {
    let mut ai = domination();
    ai.enable_find_the_capital();
    ai
}

fn native_capital_out_of_sight() -> (Game, u32, u32, u32) {
    use std::sync::Arc;
    let (mut g, last_seen) = board();
    let capital = g.found_city_for(1, last_seen, None);
    g.cities.get_mut(&capital).unwrap().is_capital = true;
    g.players[0].explored = g.map.tiles.keys().copied().collect();
    g.host_observed = Arc::new(g.wdisk(at(20, 11), 3).into_iter().collect());
    g.at_war.insert((0, 1));
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.max_turns = 250;
    g.turn = 237;
    let spotter = g.spawn_test_unit("helicopter", 0, at(20, 11));
    let bomber = g.spawn_test_unit("jet_bomber", 0, at(17, 11));
    (g, capital, spotter, bomber)
}

#[test]
fn a_known_fogged_finishing_capital_draws_one_spotter_for_in_range_aircraft() {
    let (mut g, capital, spotter, _) = native_capital_out_of_sight();
    let target = g.cities[&capital].pos;
    let mut ai = on();
    ai.enable_objective_board();
    assert!(AdvancedAi::original_capital_known(&g, 0, 1));
    assert!(ai.unfound_capital_rivals(&g, 0).is_empty());
    let row = ai
        .find_capital_row(&g, 0)
        .expect("reacquire the known capital");
    assert_eq!(row.key, ObjectiveKey::SpotCapital(1, spotter));
    assert_eq!(row.requirement.bodies, 1);
    assert!(g.players[0].explored.contains(&row.at));
    assert_ne!(row.at, target);
    assert!(g.unit_would_see_from(spotter, row.at, target));

    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(capital),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    // Shaka t237: an old discovery force already held one body, but that
    // body could not scout the post the healthy helicopter had selected.
    use super::super::objective_board::TaskForce;
    use super::super::{ForceDomain, ForcePosture};
    let old = g.spawn_test_unit("scout", 0, at(19, 11));
    g.units.get_mut(&old).unwrap().hp = 20;
    ai.objective_board_state.forces.push(TaskForce {
        id: 230,
        objective_key: ObjectiveKey::FindCapital(1),
        domain: ForceDomain::Land,
        units: vec![old],
        rally: g.units[&old].pos,
        doctrine_state: ForcePosture::Recover,
        aimed_at: row.at,
        formed: g.turn - 1,
    });
    ai.board_rebuild_force_groups(&g, 0, &plan);
    let forces = &ai.objective_board().forces;
    assert!(!forces.iter().any(|force| force.id == 230));
    assert_eq!(
        forces
            .iter()
            .find(|force| force.objective_key == row.key)
            .map(|force| force.units.as_slice()),
        Some([spotter].as_slice()),
    );
    assert_eq!(ai.native_capital_observer_step(&mut g, 0, old), None);
    let before = g.units[&spotter].pos;
    assert_eq!(
        ai.native_capital_observer_step(&mut g, 0, spotter),
        Some(true)
    );
    assert_ne!(g.units[&spotter].pos, before);
    assert!(!g.host_observed.contains(&target));
}

#[test]
fn a_native_spotter_is_only_needed_with_a_fogged_capital_time_and_air_reach() {
    use std::sync::Arc;
    for control in [
        "visible",
        "no bomber",
        "wrong difficulty",
        "peace",
        "too late",
        "too early",
        "no spotter",
    ] {
        let (mut g, capital, spotter, bomber) = native_capital_out_of_sight();
        match control {
            "visible" => {
                let target = g.cities[&capital].pos;
                Arc::make_mut(&mut g.host_observed).insert(target);
            }
            "no bomber" => g.remove_unit(bomber),
            "wrong difficulty" => g.difficulty = "immortal".into(),
            "peace" => g.at_war.clear(),
            "too late" => g.turn = 248,
            "too early" => g.turn = 190,
            "no spotter" => g.remove_unit(spotter),
            _ => unreachable!(),
        }
        assert!(on().find_capital_row(&g, 0).is_none(), "{control}");
    }
    let (g, _, _, _) = native_capital_out_of_sight();
    assert!(domination().find_capital_row(&g, 0).is_none());
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    assert!(!AdvancedAi::new().find_the_capital);
    let gene = super::super::genes::GENES
        .iter()
        .find(|gene| gene.tag == "find-the-capital")
        .expect("registered");
    let mut ai = AdvancedAi::new();
    (gene.enable)(&mut ai);
    assert!(ai.find_the_capital);
    (gene.disable)(&mut ai);
    assert!(!ai.find_the_capital);
}

#[test]
fn off_nothing_changes() {
    let (mut g, _) = board();
    let ai = domination();
    assert!(ai.unfound_capital_rivals(&g, 0).is_empty());
    assert_eq!(ai.find_the_capital_passage_gold(&g, 0, 1), None);
    g.at_war.insert((0, 1));
    assert!(ai.find_capital_row(&g, 0).is_none());
}

#[test]
fn an_unseen_capital_prices_the_passage_at_peace() {
    let (g, _) = board();
    let ai = on();
    assert_eq!(ai.unfound_capital_rivals(&g, 0), vec![1]);
    assert_eq!(
        ai.find_the_capital_passage_gold(&g, 0, 1),
        Some(FIND_CAPITAL_PASSAGE_GOLD)
    );
    // The book alone sits under the border-buy lane's 30 Gold minimum.
    assert!(g.passage_gold_value(0) < 30.0);
    // Closed ground: no hunt row yet, the scout's lead and the purchase do
    // the work at peace.
    assert!(ai.find_capital_row(&g, 0).is_none());
}

#[test]
fn only_a_domination_plan_hunts() {
    let (g, _) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_find_the_capital();
    assert!(ai.unfound_capital_rivals(&g, 0).is_empty());
    assert_eq!(ai.find_the_capital_passage_gold(&g, 0, 1), None);
}

#[test]
fn a_seen_or_remembered_capital_is_not_hunted() {
    let (mut g, capital_pos) = board();
    let ai = on();
    // Remembered from an earlier sighting.
    let remembered = crate::game::RememberedCity {
        id: 999,
        name: "Mbanza Kongo".to_string(),
        owner: 1,
        pos: capital_pos,
        pop: 8,
        hp: 200,
        is_capital: true,
        palace: None,
        original_owner: 1,
        captured_from: None,
        occupied_from: None,
        wall_hp: 0,
        wall_max: 0,
        encampment_hp: 0,
        encampment_wall_hp: 0,
        encampment_pillaged: false,
        defending_districts: Vec::new(),
        religion: None,
        seen_turn: 100,
    };
    g.players[0].remembered_cities.insert(999, remembered);
    assert!(ai.unfound_capital_rivals(&g, 0).is_empty());
    assert_eq!(ai.find_the_capital_passage_gold(&g, 0, 1), None);
    g.players[0].remembered_cities.clear();
    // On the board.
    let capital = g.found_city_for(1, capital_pos, None);
    g.cities.get_mut(&capital).unwrap().is_capital = true;
    assert!(ai.unfound_capital_rivals(&g, 0).is_empty());
}

#[test]
fn war_opens_the_ground_and_the_row_aims_at_the_fog_in_the_middle() {
    let (mut g, capital_pos) = board();
    let ai = on();
    g.at_war.insert((0, 1));
    // At war the passage is not bought: the ground is already open.
    assert_eq!(ai.find_the_capital_passage_gold(&g, 0, 1), None);
    let row = ai.find_capital_row(&g, 0).expect("a hunt row at war");
    assert_eq!(row.key, ObjectiveKey::FindCapital(1));
    assert_eq!(row.kind, ObjectiveKind::Recon);
    assert!(row.value > 100.0, "worth more than a sector");
    assert!(!g.players[0].explored.contains(&row.at), "it aims into fog");
    assert!(
        g.wdist(row.at, capital_pos) <= 2,
        "the fog beside the known ground, where the capital stands"
    );
}

#[test]
fn granted_open_borders_open_the_ground_too() {
    let (mut g, _) = board();
    let ai = on();
    g.players[1].open_borders_until.insert(0, g.turn + 30);
    assert!(ai.find_capital_row(&g, 0).is_some());
    // An expired grant does not.
    g.players[1].open_borders_until.insert(0, g.turn);
    assert!(ai.find_capital_row(&g, 0).is_none());
}

#[test]
fn no_fog_left_means_no_row() {
    let (mut g, _) = board();
    let ai = on();
    g.at_war.insert((0, 1));
    g.players[0].explored = g.map.tiles.keys().copied().collect();
    // Still unseen — say the Free Cities hold it, which the export does not
    // carry as a city — but there is nowhere left to look.
    assert_eq!(ai.unfound_capital_rivals(&g, 0), vec![1]);
    assert!(ai.find_capital_row(&g, 0).is_none());
}

#[test]
fn the_board_sends_a_fast_body_when_no_scout_is_free() {
    let (mut g, _) = board();
    g.at_war.insert((0, 1));
    let horse = g.spawn_test_unit("horseman", 0, at(10, 11));
    assert_eq!(
        crate::ai::BasicAi::unit_doctrine(&g, horse),
        crate::ai::UnitDoctrine::Mobile
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    let assigned = |ai: &AdvancedAi| {
        ai.objective_board()
            .forces
            .iter()
            .find(|force| force.objective_key == ObjectiveKey::FindCapital(1))
            .is_some_and(|force| force.units.contains(&horse))
    };

    let mut off = domination();
    off.enable_objective_board();
    off.board_rebuild_force_groups(&g, 0, &plan);
    assert!(off
        .objective_board()
        .rows
        .iter()
        .all(|row| row.key != ObjectiveKey::FindCapital(1)));
    assert!(!assigned(&off));

    let mut ai = on();
    ai.enable_objective_board();
    ai.board_rebuild_force_groups(&g, 0, &plan);
    assert!(ai
        .objective_board()
        .rows
        .iter()
        .any(|row| row.key == ObjectiveKey::FindCapital(1)));
    assert!(assigned(&ai), "the horseman takes the hunt");
}

#[test]
fn the_unseen_capital_gene_ships_off_and_is_registered() {
    assert!(!AdvancedAi::new().unseen_capital_is_unseen());
    let gene = super::super::genes::GENES
        .iter()
        .find(|gene| gene.tag == "unseen-capital-is-unseen")
        .expect("registered");
    let mut ai = AdvancedAi::new();
    (gene.enable)(&mut ai);
    assert!(ai.unseen_capital_is_unseen());
    (gene.disable)(&mut ai);
    assert!(!ai.unseen_capital_is_unseen());
}

#[test]
fn under_the_unseen_capital_gene_a_slow_body_takes_the_hunt() {
    let (mut g, _) = board();
    g.at_war.insert((0, 1));
    let warrior = g.spawn_test_unit("warrior", 0, at(10, 11));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    let assigned = |ai: &AdvancedAi| {
        ai.objective_board()
            .forces
            .iter()
            .find(|force| force.objective_key == ObjectiveKey::FindCapital(1))
            .is_some_and(|force| force.units.contains(&warrior))
    };

    let mut v1 = on();
    v1.enable_objective_board();
    v1.board_rebuild_force_groups(&g, 0, &plan);
    assert!(
        !assigned(&v1),
        "find-the-capital alone takes only scouts and fast bodies"
    );

    let mut ai = on();
    ai.enable_unseen_capital_is_unseen();
    ai.enable_objective_board();
    ai.board_rebuild_force_groups(&g, 0, &plan);
    assert!(assigned(&ai), "the warrior takes the hunt");
}

fn competing_scout_goals() -> (Game, AdvancedAi, u32, StrategicPlan, Pos) {
    let (mut g, _) = board();
    g.set_disaster_frequency(0.0);
    g.storms.clear();
    g.at_war.insert((0, 1));
    let scout = g.spawn_test_unit("scout", 0, at(10, 11));
    let generic = at(4, 4);
    for pos in g.wdisk(generic, 2) {
        g.players[0].explored.remove(&pos);
    }
    let mut ai = on();
    ai.enable_objective_board();
    ai.base
        .explore_goal
        .borrow_mut()
        .insert(scout, (generic, g.turn));
    let goal = ai.find_capital_goal(&g, 0, 1).expect("capital-search fog");
    assert_ne!(goal, generic);
    assert!(ai.base.has_exploration_target(&g, 0, scout));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, ai, scout, plan, goal)
}

#[test]
fn a_free_scout_follows_its_capital_hunt_through_the_production_unit_pass() {
    let (mut g, mut ai, scout, plan, goal) = competing_scout_goals();
    let start = g.units[&scout].pos;
    let before = g.wdist(start, goal);
    ai.advanced_units(&mut g, 0, &plan);
    let after = g.units[&scout].pos;
    assert!(g.wdist(after, goal) < before,
        "the capital hunt must beat the held generic frontier: {start:?} -> {after:?}, goal {goal:?}");
    assert!(
        ai.objective_board().forces.iter().any(|force| {
            force.objective_key == ObjectiveKey::FindCapital(1) && force.units.contains(&scout)
        }),
        "an exploring Scout must be available for the named capital row"
    );
}

#[test]
fn the_capital_hunt_does_not_take_a_bound_civilian_guard() {
    let (mut g, mut ai, scout, plan, _) = competing_scout_goals();
    let settler = g.spawn_test_unit("settler", 0, at(6, 11));
    ai.settler_guards.insert(settler, scout);
    ai.board_rebuild_force_groups(&g, 0, &plan);
    assert!(!ai.objective_board().forces.iter().any(|force| {
        force.objective_key == ObjectiveKey::FindCapital(1) && force.units.contains(&scout)
    }));
    assert_eq!(ai.distance_scout_step(&mut g, 0, scout), None);
}

#[test]
fn the_disabled_capital_hunt_keeps_the_generic_exploration_commitment() {
    let (mut g, mut ai, scout, plan, _) = competing_scout_goals();
    ai.disable_find_the_capital();
    let generic = ai.base.explore_goal.borrow()[&scout].0;
    let before = g.wdist(g.units[&scout].pos, generic);
    ai.advanced_units(&mut g, 0, &plan);
    assert!(g.wdist(g.units[&scout].pos, generic) < before);
    assert!(ai
        .objective_board()
        .forces
        .iter()
        .all(|force| { !matches!(force.objective_key, ObjectiveKey::FindCapital(_)) }));
}

#[test]
fn a_capital_lead_retires_when_its_ground_closes() {
    let (mut g, mut ai, scout, plan, goal) = competing_scout_goals();
    ai.board_rebuild_force_groups(&g, 0, &plan);
    assert_eq!(ai.rival_lead_goal(&g, 0, scout), Some(goal));
    g.at_war.clear();
    assert_eq!(
        ai.rival_lead_goal(&g, 0, scout),
        None,
        "the retained assignment cannot overrule closed borders"
    );
}

#[test]
fn a_capital_lead_respects_the_explorers_retired_goals() {
    let (g, mut ai, scout, plan, goal) = competing_scout_goals();
    ai.board_rebuild_force_groups(&g, 0, &plan);
    assert_eq!(ai.rival_lead_goal(&g, 0, scout), Some(goal));
    ai.base
        .explore_dead
        .borrow_mut()
        .entry(scout)
        .or_default()
        .insert(goal, g.turn + 5);
    assert_eq!(ai.rival_lead_goal(&g, 0, scout), None);
}

#[test]
fn racer_chart_buys_transit_neighbor_passage_past_the_opening_without_the_passage_gate() {
    let mut g = Game::new_full(3, 20, 12, 79_008, 200, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.turn = 120;
    // Seat 2 is the leading Science racer with 3 unseen cities; seat 1 is a
    // third-party met major neighbour whose capital is irrelevant on Culture
    // (`unfound_capital_rivals` is empty), blocking transit to seat 2.
    g.players[2].techs.insert(crate::name!("writing"));
    g.players[2].techs.insert(crate::name!("education"));
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(2)
        .or_default()
        .city_count = Some(3);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_denial_charts_the_racer();
    // Notice `passage-waits-past-the-opening` is OFF (the live-seat default).
    assert!(!ai.passage_waits_past_the_opening_enabled());
    assert_eq!(ai.denial_racer(&g, 0), Some(2));
    // With `racer-chart-buys-the-passage` off, only the racer itself (seat 2)
    // gets `FIND_CAPITAL_PASSAGE_GOLD`; the blocking neighbour (seat 1) stays
    // at `None` (the 28 Gold book, dropped under `unseen-capital-is-unseen`).
    assert_eq!(
        ai.find_the_capital_passage_gold(&g, 0, 2),
        Some(FIND_CAPITAL_PASSAGE_GOLD)
    );
    assert_eq!(ai.find_the_capital_passage_gold(&g, 0, 1), None);

    // With `racer-chart-buys-the-passage` on, seat 1's transit border is also
    // priced at `FIND_CAPITAL_PASSAGE_GOLD` past Online turn 80.
    ai.enable_racer_chart_buys_the_passage();
    assert_eq!(
        ai.find_the_capital_passage_gold(&g, 0, 1),
        Some(FIND_CAPITAL_PASSAGE_GOLD)
    );
    // Inside the opening (< turn 80 Online, even if a rival were already on
    // the Science clock), the opening hold stays intact.
    g.turn = 79;
    g.players[2].techs.insert(crate::name!("rocketry"));
    assert_eq!(ai.find_the_capital_passage_gold(&g, 0, 1), None);

    // Once all of seat 2's cities are known, the chart closes and seat 1
    // returns to the ordinary book (`None`).
    g.turn = 120;
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(2)
        .or_default()
        .city_count = Some(0);
    assert_eq!(ai.find_the_capital_passage_gold(&g, 0, 1), None);
}
