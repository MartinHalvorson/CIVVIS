use super::super::test_support::opt_in_off_in_both_controllers;
use super::super::{AdvancedAi, GrandStrategy, StrategicPlan};
use super::*;
use crate::game::{Action, Game};
use crate::name;
use crate::rules::BoostSpec;

/// One founded capital and nothing else on the board.
fn capital_board(seed: u64) -> Game {
    let mut game = Game::new_full(1, 20, 14, seed, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    game
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 0,
        rush: false,
    }
}

fn trigger(trigger: &str, count: i64) -> BoostSpec {
    BoostSpec {
        trigger: trigger.to_string(),
        count,
        percent: None,
    }
}

/// The first tile the capital owns that is not the city centre.
fn owned_tile(game: &Game) -> Pos {
    let cid = game.player_city_ids(0)[0];
    let city = &game.cities[&cid];
    *city
        .owned_tiles
        .iter()
        .find(|pos| **pos != city.pos)
        .expect("the capital owns more than its centre")
}

/// Put `improvement` on an owned tile and return it.
fn improve(game: &mut Game, improvement: &str) -> Pos {
    let pos = owned_tile(game);
    let tile = game.map.tiles.get_mut(&pos).expect("the tile exists");
    tile.improvement = Some(Name::new(improvement));
    tile.pillaged = false;
    pos
}

#[test]
fn pricing_an_existing_farm_advances_the_plan_without_a_replacement() {
    let mut game = capital_board(64_001);
    let pos = improve(&mut game, "farm");
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = name!("plains");
    tile.feature = None;
    tile.resource = None;
    assert!(game.valid_builder_improvements(0, pos).is_empty());
    let ai = armed();
    assert_eq!(ai.boost_planner_frame.borrow().stamp, None);
    assert!(ai
        .worthwhile_improvements(&game, 0, pos, GrandStrategy::Science)
        .is_empty());
    assert_eq!(ai.boost_planner_frame.borrow().stamp, Some((game.turn, 0)));
}

// ---- the horizon ----------------------------------------------------

#[test]
fn the_horizon_walks_the_beeline_pickers_own_comparator_forward() {
    let game = capital_board(71_001);
    let ai = armed();
    let horizon = ai.boost_horizon(&game, 0, true, BOOST_HORIZON);
    assert_eq!(horizon.len(), BOOST_HORIZON, "six technologies of beeline");

    let mut seen: BTreeSet<Name> = BTreeSet::new();
    let mut previous_start = game.turn;
    for step in &horizon {
        assert!(
            !game.players[0].techs.contains(&step.node),
            "{} is already held",
            step.node
        );
        assert!(seen.insert(step.node), "{} appears twice", step.node);
        // Every prerequisite is held or already taken earlier in the walk.
        for need in &game.rules.techs[step.node.as_str()].requires {
            assert!(
                game.players[0].techs.contains(need) || seen.contains(need),
                "{} needs {need}, which the horizon has not taken",
                step.node
            );
        }
        assert!(
            step.start_turn >= previous_start,
            "start turns never move backwards"
        );
        assert!(step.deadline >= step.start_turn);
        previous_start = step.start_turn;
    }

    // Nothing is held back with the gene off: the horizon is a read of the
    // board, and it is the premium that the flag gates.
    assert_eq!(
        AdvancedAi::new().boost_horizon(&game, 0, true, BOOST_HORIZON),
        horizon,
        "the projection itself does not depend on the flag"
    );
    // The first step is the cheapest legal one by the beeline's own cost.
    let cheapest = game
        .available_techs(0)
        .into_iter()
        .min_by(|a, b| {
            ai.beeline_step_cost(&game, a.as_str(), true)
                .total_cmp(&ai.beeline_step_cost(&game, b.as_str(), true))
                .then_with(|| a.cmp(b))
        })
        .expect("the opening offers techs");
    assert_eq!(horizon[0].node, cheapest);
}

#[test]
fn the_node_under_study_leads_the_horizon_and_keeps_its_window_to_completion() {
    let mut game = capital_board(71_002);
    game.turn = 30;
    game.players[0].research = Some("mining".to_string());
    game.players[0].research_progress = 0.0;
    let ai = armed();
    let horizon = ai.boost_horizon(&game, 0, true, BOOST_HORIZON);
    assert_eq!(horizon[0].node, name!("mining"));
    assert_eq!(horizon[0].start_turn, 30, "it has already started");
    assert!(
        horizon[0].deadline > 30,
        "an in-progress node's window runs to completion: the engine credits \
         a boost that lands mid-research"
    );
    // A future step's deadline is the turn it starts, not the turn it ends.
    assert_eq!(horizon[1].deadline, horizon[1].start_turn);
    assert!(horizon[1].start_turn >= horizon[0].deadline);
}

#[test]
fn the_civic_horizon_is_shorter_than_the_technology_horizon() {
    let game = capital_board(71_003);
    let ai = armed();
    assert_eq!(BOOST_CIVIC_HORIZON, 4);
    assert_eq!(BOOST_HORIZON, 6);
    assert_eq!(
        ai.boost_horizon(&game, 0, false, BOOST_CIVIC_HORIZON).len(),
        BOOST_CIVIC_HORIZON
    );
}

// ---- the trigger cost table ------------------------------------------

#[test]
fn a_satisfied_trigger_is_never_planned_for() {
    let game = capital_board(71_010);
    let ai = armed();
    // One city stands, so "found a city" is already met.
    assert_eq!(
        ai.boost_trigger_class(&game, 0, &trigger("cities", 1)),
        BoostTriggerClass::Satisfied
    );
}

#[test]
fn an_improvement_trigger_is_cheap_only_once_we_already_build_that_improvement() {
    let mut game = capital_board(71_011);
    game.players[0].techs.insert(name!("mining"));
    let spec = trigger("improvement_on_resource:mine", 1);

    // Unlocked, but the empire has never put a Mine on the ground.
    assert_eq!(
        ai_class(&game, &spec),
        BoostTriggerClass::Expensive,
        "a new Builder habit is not cheap"
    );

    improve(&mut game, "mine");
    assert_eq!(
        ai_class(&game, &spec),
        BoostTriggerClass::Cheap(BoostAction::Improvement {
            improvement: "mine".to_string(),
            on: TileRequirement::AnyResource,
        })
    );

    // The plain `improvement:` form carries no tile requirement …
    assert_eq!(
        ai_class(&game, &trigger("improvement:mine", 3)),
        BoostTriggerClass::Cheap(BoostAction::Improvement {
            improvement: "mine".to_string(),
            on: TileRequirement::Any,
        })
    );
    // … and `improve_resource:` names the resource the tile must carry.
    let resource = game
        .rules
        .resources
        .iter()
        .find(|(_, spec)| spec.improvement.as_str() == "mine")
        .map(|(name, _)| name.to_string())
        .expect("some resource is worked by a Mine");
    game.players[0]
        .techs
        .extend(game.rules.resources[resource.as_str()].tech);
    assert_eq!(
        ai_class(&game, &trigger(&format!("improve_resource:{resource}"), 1)),
        BoostTriggerClass::Cheap(BoostAction::Improvement {
            improvement: "mine".to_string(),
            on: TileRequirement::Named(resource),
        })
    );

    // Without the gating technology nothing can be planned at all.
    let mut locked = capital_board(71_012);
    locked.players[0].techs.remove(&name!("mining"));
    improve(&mut locked, "mine");
    assert_eq!(
        ai_class(&locked, &spec),
        BoostTriggerClass::ImpossibleNow,
        "a trigger whose own technology is unresearched cannot be planned"
    );
}

fn ai_class(game: &Game, spec: &BoostSpec) -> BoostTriggerClass {
    armed().boost_trigger_class(game, 0, spec)
}

/// Grant every node that gates whatever a trigger names, so a classification
/// test measures the classification and not the permission.
fn unlock(game: &mut Game, trigger: &str) {
    for (gate, techs) in AdvancedAi::trigger_gates(game, trigger) {
        if techs {
            game.players[0].techs.insert(gate);
        } else {
            game.players[0].civics.insert(gate);
        }
    }
}

#[test]
fn a_unit_trigger_is_cheap_only_when_we_own_one_and_need_exactly_one_more() {
    let mut game = capital_board(71_013);
    game.players[0].techs.insert(name!("archery"));
    let three = trigger("units_of:archer", 3);
    let capital = game.cities[&game.player_city_ids(0)[0]].pos;

    assert_eq!(
        ai_class(&game, &three),
        BoostTriggerClass::Expensive,
        "owning none of the kind is a new army, not a side objective"
    );
    game.spawn_unit("archer", 0, capital);
    assert_eq!(
        ai_class(&game, &three),
        BoostTriggerClass::Expensive,
        "two more Archers is a build order, not a tie-break"
    );
    game.spawn_unit("archer", 0, capital);
    assert_eq!(
        ai_class(&game, &three),
        BoostTriggerClass::Cheap(BoostAction::Unit("archer".to_string())),
        "one we already field, and one more, is cheap"
    );
    game.spawn_unit("archer", 0, capital);
    assert_eq!(
        ai_class(&game, &three),
        BoostTriggerClass::Satisfied,
        "the third Archer fires it"
    );
}

#[test]
fn a_district_trigger_is_cheap_only_for_a_family_we_already_build() {
    let mut game = capital_board(71_014);
    let cid = game.player_city_ids(0)[0];
    let spec = trigger("district:campus", 2);
    assert_eq!(
        ai_class(&game, &spec),
        BoostTriggerClass::ImpossibleNow,
        "a district the empire may not build yet cannot be planned for"
    );
    unlock(&mut game, "district:campus");
    assert_eq!(
        ai_class(&game, &spec),
        BoostTriggerClass::Expensive,
        "a family the empire has never built is not a plan it already has"
    );
    let pos = owned_tile(&game);
    game.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(name!("campus"), pos);
    assert_eq!(
        ai_class(&game, &spec),
        BoostTriggerClass::Cheap(BoostAction::District("campus".to_string()))
    );
}

#[test]
fn a_city_site_is_never_a_boost_decision() {
    let mut game = capital_board(71_015);
    let spec = trigger("coastal_city", 1);
    if ai_class(&game, &spec) == BoostTriggerClass::Satisfied {
        // This seed founded on the coast; the rule under test needs an
        // unsatisfied trigger, and the classification above is the point.
        return;
    }
    assert_eq!(
        ai_class(&game, &spec),
        BoostTriggerClass::Expensive,
        "where the next city stands is not a boost decision"
    );
    // Not even with a Settler already walking: the site seam was cut in
    // review, and the class must not come back with it.
    let capital = game.cities[&game.player_city_ids(0)[0]].pos;
    game.spawn_unit("settler", 0, capital);
    assert_eq!(ai_class(&game, &spec), BoostTriggerClass::Expensive);
}

#[test]
fn strategic_spending_and_the_untouchable_triggers_never_become_objectives() {
    let mut game = capital_board(71_016);
    for gated in [
        "building:library",
        "building_near_mountain:university",
        "kill_with:archer",
    ] {
        unlock(&mut game, gated);
    }
    for spending in [
        "wonders",
        "war",
        "kills",
        "barbs_killed",
        "camps",
        "religion",
        "pantheon",
        "great_people",
        "national_park",
        "themed_buildings",
        "kill_with:archer",
        "great_person_of:scientist",
        "building:library",
        "building_near_mountain:university",
        "unit_and_improve:builder:horses",
    ] {
        assert_eq!(
            ai_class(&game, &trigger(spending, 1)),
            BoostTriggerClass::Expensive,
            "{spending} is strategic spending"
        );
    }
    for unreachable in [
        "pop",
        "total_pop",
        "met_civ",
        "met_city_states",
        "discover_continent",
        "alliances",
        "government_slots",
        "trade_routes",
        "specialty_districts",
        "tech:mining",
        "civic:early_empire",
        "a_trigger_the_engine_does_not_know",
    ] {
        assert_eq!(
            ai_class(&game, &trigger(unreachable, 9)),
            BoostTriggerClass::ImpossibleNow,
            "{unreachable} is not a decision the planner can take"
        );
    }
    // Every classification is exhaustive over the shipped rows: nothing
    // panics and nothing falls through into `Cheap` by accident.
    for (node, spec) in game.rules.techs.iter().chain(game.rules.civics.iter()) {
        let Some(boost) = spec.boost.as_ref() else {
            continue;
        };
        let class = armed().boost_trigger_class(&game, 0, boost);
        if let BoostTriggerClass::Cheap(_) = class {
            panic!(
                "{node} ({}) is cheap on an empty opening board",
                boost.trigger
            );
        }
    }
}

// ---- side objectives, the cap and the deadline -----------------------

fn objective_named(node: &str, payout: f64, deadline: u32) -> BoostSideObjective {
    BoostSideObjective {
        node: Name::new(node),
        techs: true,
        trigger: "units_of:archer".to_string(),
        action: BoostAction::Unit("archer".to_string()),
        deadline,
        payout,
    }
}

// ---- the premium ------------------------------------------------------

// ---- off, nothing moves ------------------------------------------------

// ---------------------------------------------------------------------
// `boost-planner-builds`
// ---------------------------------------------------------------------

fn builds_armed() -> AdvancedAi {
    let mut ai = armed();
    ai
}

fn builds_class(game: &Game, spec: &BoostSpec) -> BoostTriggerClass {
    builds_armed().boost_trigger_class(game, 0, spec)
}

/// The premise: `building:` is the largest trigger family in the two trees,
/// and the shipped planner cannot make an objective of any of them.
#[test]
fn the_shipped_planner_reads_every_building_trigger_as_strategic_spending() {
    let mut game = capital_board(71_101);
    let spec = trigger("building:walls", 1);
    unlock(&mut game, "building:walls");
    assert_eq!(
        ai_class(&game, &spec),
        BoostTriggerClass::Expensive,
        "off, a building trigger is never planned"
    );
}

#[test]
fn a_building_a_city_can_start_now_becomes_an_objective() {
    let mut game = capital_board(71_102);
    let spec = trigger("building:walls", 1);
    unlock(&mut game, "building:walls");
    assert_eq!(
        builds_class(&game, &spec),
        BoostTriggerClass::Cheap(BoostAction::Building("walls".to_string())),
        "on, an ordinary building in a city that can start it is the objective"
    );
}

/// The same admission the `district:` class uses: an ordinary next step, not a
/// new investment. A building nothing we own can start is still Expensive.
#[test]
fn a_building_no_city_can_start_is_not_an_objective() {
    let mut game = capital_board(71_103);
    let spec = trigger("building:university", 2);
    unlock(&mut game, "building:university");
    assert_eq!(
        builds_class(&game, &spec),
        BoostTriggerClass::Expensive,
        "no Campus stands, so a University is an investment, not a next step"
    );
}

/// The `units_of:` one-more test applies here too: a trigger still two builds
/// away is not one ordinary decision.
#[test]
fn a_building_trigger_more_than_one_build_away_is_not_cheap() {
    let mut game = capital_board(71_104);
    let spec = trigger("building:walls", 2);
    unlock(&mut game, "building:walls");
    assert_eq!(
        builds_class(&game, &spec),
        BoostTriggerClass::Expensive,
        "two to go is not one ordinary build"
    );
}

/// These two carry the `building` word and are deliberately left alone.
#[test]
fn a_sited_or_themed_building_trigger_keeps_its_expensive_reading() {
    let mut game = capital_board(71_105);
    for name in ["building_near_mountain:university", "themed_buildings"] {
        let spec = trigger(name, 1);
        unlock(&mut game, name);
        assert_eq!(
            builds_class(&game, &spec),
            BoostTriggerClass::Expensive,
            "{name} needs a particular site or Great Works, not an ordinary build"
        );
    }
}

/// The objective has to reach the production ranking, or it buys nothing.
#[test]
fn the_objective_pays_a_premium_on_that_building_and_on_nothing_else() {
    let game = capital_board(71_106);
    let walls = BoostAction::Building("walls".to_string());
    assert!(AdvancedAi::boost_item_satisfies(
        &game,
        &walls,
        &Item::Building {
            building: name!("walls")
        }
    ));
    assert!(!AdvancedAi::boost_item_satisfies(
        &game,
        &walls,
        &Item::Building {
            building: name!("granary")
        }
    ));
    assert!(!AdvancedAi::boost_item_satisfies(
        &game,
        &walls,
        &Item::Unit {
            unit: name!("warrior")
        }
    ));
}
