//! Focused tests for `score-seat-takes-what-pays`
//! (`advanced/score_takes_what_pays.rs`).
//!
//! The board is the live shape: our capital in the west, a neighbour whose
//! capital stands far away and an open city of ten citizens six tiles from
//! ours, read at a centre of 25, with three of our Swordsmen in the field
//! between them. Nobody is at war; turn 60 of 170.

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::Game;
use crate::name;
use crate::Pos;
use std::sync::Arc;

const FORWARD: Pos = (12, 12);

/// Our capital at (6, 12); seat 1 holds (30, 12) and the open city at
/// [`FORWARD`] (ten citizens); seat 2, met and far away, holds (54, 4).
/// Returns the board and the forward city.
fn board() -> (Game, u32) {
    let mut game = Game::new_full(3, 60, 30, 90_909, 170, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    game.found_city_for(0, (6, 12), None);
    game.found_city_for(1, (30, 12), None);
    let forward = game.found_city_for(1, FORWARD, None);
    game.found_city_for(2, (54, 4), None);
    game.cities.get_mut(&forward).unwrap().pop = 10;
    game.at_war.clear();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 60;
    game.max_turns = 170;
    game.current = 0;
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        game.players[a].met.insert(b);
        game.players[b].met.insert(a);
    }
    Arc::make_mut(&mut game.observed_city_strength).insert(forward, 25.0);
    (game, forward)
}

/// Three Swordsmen of ours two to four tiles west of the forward city.
fn swordsmen(game: &mut Game) -> Vec<u32> {
    [(10, 12), (9, 12), (10, 11)]
        .into_iter()
        .map(|pos| game.spawn_test_unit("swordsman", 0, pos))
        .collect()
}

/// Every rival at a tenth of our power.
fn weak_rivals(game: &mut Game) {
    let ours = game.military_power(0).max(10.0);
    let power = Arc::make_mut(&mut game.observed_military_power);
    power.insert(1, 0.1 * ours);
    power.insert(2, 0.1 * ours);
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    if gene {
        ai.enable_score_seat_takes_what_pays();
    }
    ai
}

fn conquest_plan(city: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(city),
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: 60,
    }
}

#[cfg(any())]
fn ships_off() {
    opt_in_off_in_both_controllers("score-seat-takes-what-pays", |ai| {
        ai.score_seat_takes_what_pays
    });
}

#[cfg(any())]
fn a_city_is_worth_its_score_parts() {
    let (mut game, forward) = board();
    assert_eq!(
        AdvancedAi::score_city_points(&game, forward),
        15.0,
        "5 + 10 citizens"
    );
    let city = game.cities.get_mut(&forward).unwrap();
    city.buildings.push(name!("monument"));
    city.wonders.insert(name!("pyramids"), FORWARD);
    assert_eq!(
        AdvancedAi::score_city_points(&game, forward),
        32.0,
        "+1 building, +16 wonder"
    );
}

#[cfg(any())]
fn the_open_city_pays_and_is_picked_only_with_the_gene_on_a_score_seat() {
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    assert_eq!(
        seat(false).score_take_pick(&game, 0, false),
        None,
        "off: nothing"
    );
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    domination.enable_score_seat_takes_what_pays();
    assert_eq!(
        domination.score_take_pick(&game, 0, false),
        None,
        "a Domination seat: nothing"
    );
    let take = seat(true)
        .score_take_pick(&game, 0, false)
        .expect("the open city pays");
    assert_eq!((take.rival, take.city), (1, forward));
    assert_eq!(take.points, 15.0);
    assert!(take.turns <= SCORE_TAKE_TURNS, "{take:?}");
    assert!(
        take.standing >= 1 && take.bodies <= SCORE_TAKE_MAX_BODIES,
        "{take:?}"
    );
    assert!(seat(true).score_take_pays(&take));
}

#[cfg(any())]
fn no_paying_city_changes_nothing() {
    // Five points of city: under the bar.
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    game.cities.get_mut(&forward).unwrap().pop = 3;
    let ai = seat(true);
    assert_eq!(ai.score_take_pick(&game, 0, false), None);
    let off = seat(false).assess(&game, 0);
    let on = ai.assess(&game, 0);
    assert_eq!(on.strategy, off.strategy);
    assert_eq!(on.target_city, off.target_city);
    assert_eq!(on.target_player, off.target_player);
}

#[cfg(any())]
fn each_circumstance_holds_the_campaign() {
    let ai = seat(true);
    // The owner stronger than us.
    let (mut game, _) = board();
    swordsmen(&mut game);
    let ours = game.military_power(0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, 2.0 * ours.max(10.0));
    Arc::make_mut(&mut game.observed_military_power).insert(2, 0.0);
    assert_eq!(ai.score_take_pick(&game, 0, false), None, "power");
    // A threatened city of ours.
    let (mut game, _) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    assert_eq!(ai.score_take_pick(&game, 0, true), None, "threatened");
    // A war on another major.
    let (mut game, _) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    game.at_war.insert((0, 2));
    assert_eq!(ai.score_take_pick(&game, 0, false), None, "another war");
    // Walls standing.
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    game.cities.get_mut(&forward).unwrap().wall_hp = 100;
    assert_eq!(ai.score_take_pick(&game, 0, false), None, "walls");
    // A centre nothing we field takes in time.
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    Arc::make_mut(&mut game.observed_city_strength).insert(forward, 80.0);
    assert_eq!(ai.score_take_pick(&game, 0, false), None, "too strong");
    // The tally comes first.
    let (mut game, _) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    game.max_turns = game.turn + 3;
    assert_eq!(ai.score_take_pick(&game, 0, false), None, "the tally");
}

#[cfg(any())]
fn the_plan_turns_to_conquest_on_the_paying_city() {
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    let off = seat(false).assess(&game, 0);
    assert_ne!(
        off.strategy,
        GrandStrategy::Conquest,
        "off: the Score lane's plan, which never declares"
    );
    let on = seat(true).assess(&game, 0);
    assert_eq!(on.strategy, GrandStrategy::Conquest);
    assert_eq!(on.target_player, Some(1));
    assert_eq!(on.target_city, Some(forward));
}

#[cfg(any())]
fn the_named_city_opens_the_domination_gates() {
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    let mut ai = seat(true);
    assert!(!ai.conquest_gates_open(&game), "nothing named yet");
    ai.plan = Some(conquest_plan(forward));
    ai.score_take_observe(&game, 0);
    assert_eq!(ai.score_take_named_city(&game, 0), Some((1, forward)));
    assert_eq!(
        ai.score_take_state.named.as_ref().map(|(pos, _, _)| *pos),
        Some(FORWARD),
        "named by its tile"
    );
    assert!(ai.conquest_gates_open(&game));
    assert!(ai.score_take_lifts_the_cap());
    // Off, the gate is the Domination test alone.
    let mut off = seat(false);
    off.plan = Some(conquest_plan(forward));
    off.score_take_observe(&game, 0);
    assert!(!off.conquest_gates_open(&game));
    assert!(!off.score_take_lifts_the_cap());
}

#[cfg(any())]
fn the_takers_at_the_city_open_the_war_and_every_hold_keeps_it() {
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    let plan = conquest_plan(forward);
    let mut off = seat(false);
    off.plan = Some(plan.clone());
    off.score_take_observe(&game, 0);
    assert!(!off.score_take_opening(&mut game, 0, &plan), "off: nothing");

    // A peace treaty's term holds it.
    let mut ai = seat(true);
    ai.plan = Some(plan.clone());
    ai.score_take_observe(&game, 0);
    ai.peace_until = game.turn + 5;
    assert!(!ai.score_take_opening(&mut game, 0, &plan), "peace term");
    ai.peace_until = 0;
    // No takers within the stage reach.
    let (mut far, forward) = board();
    for pos in [(4, 12), (4, 13), (5, 11)] {
        far.spawn_test_unit("swordsman", 0, pos);
    }
    weak_rivals(&mut far);
    let mut held = seat(true);
    held.plan = Some(conquest_plan(forward));
    held.score_take_observe(&far, 0);
    assert!(
        !held.score_take_opening(&mut far, 0, &conquest_plan(forward)),
        "not staged"
    );

    // Staged: the war opens (a denouncement first).
    let opened = ai.score_take_opening(&mut game, 0, &plan);
    assert!(opened, "the takers stand at the open city");
    let denounced = game.players[0]
        .denounced_until
        .get(&1)
        .is_some_and(|until| *until > game.turn);
    assert!(denounced || game.is_at_war(0, 1));
}

// ---- The graded versions (`-2`, `-3`, `-4`).

/// The board with three Swordsmen, a treasury and weak rivals.
fn idle_board() -> (Game, u32) {
    let (mut game, forward) = board();
    swordsmen(&mut game);
    weak_rivals(&mut game);
    game.players[0].gold = 500.0;
    (game, forward)
}

fn idle_army(target: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_idle_army_takes_the_open_city();
    ai
}

#[cfg(any())]
fn the_idle_army_ships_off() {
    opt_in_off_in_both_controllers("idle-army-takes-the-open-city", |ai| {
        ai.idle_army_takes_the_open_city
    });
}

#[cfg(any())]
fn an_idle_army_takes_the_open_city_on_three_lanes() {
    let (game, forward) = idle_board();
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Diplomacy,
    ] {
        assert_eq!(
            AdvancedAi::targeting(target).score_take_pick(&game, 0, false),
            None,
            "off: nothing"
        );
        // The Score seat's version two is on in the live list: it stays the Score seat's.
        let mut ai = idle_army(target);
        ai.enable_score_seat_takes_what_pays_2();
        let take = ai
            .score_take_pick(&game, 0, false)
            .expect("the open city is taken");
        assert_eq!((take.rival, take.city), (1, forward));
        assert_eq!(take.production, 0.0, "nothing is built for it");
    }
    for (target, why) in [
        (VictoryTarget::Domination, "a conqueror plans its own wars"),
        (VictoryTarget::Religion, "left out until a fair test"),
    ] {
        assert_eq!(
            idle_army(target).score_take_pick(&game, 0, false),
            None,
            "{why}"
        );
    }
}

#[cfg(any())]
fn an_idle_army_builds_nothing_and_leaves_the_strong_alone() {
    let (mut game, _) = idle_board();
    let ai = idle_army(VictoryTarget::Science);
    assert!(ai.score_take_pick(&game, 0, false).is_some());
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    assert_eq!(
        ai.score_take_pick(&game, 0, false),
        None,
        "no soldier stands: none is raised for it"
    );
    let (mut game, _) = idle_board();
    let ours = game.military_power(0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, 1.1 * ours);
    assert_eq!(
        ai.score_take_pick(&game, 0, false),
        None,
        "its owner is stronger than us"
    );
}

#[cfg(any())]
fn an_idle_army_asks_a_real_city() {
    let (mut game, forward) = idle_board();
    let ai = idle_army(VictoryTarget::Culture);
    game.cities.get_mut(&forward).unwrap().pop = 2;
    assert_eq!(
        ai.score_take_pick(&game, 0, false),
        None,
        "two citizens are not worth a war"
    );
    game.cities.get_mut(&forward).unwrap().pop = 3;
    assert!(ai.score_take_pick(&game, 0, false).is_some());
}

#[cfg(any())]
fn an_idle_army_sees_the_war_it_began_through() {
    let (mut game, forward) = idle_board();
    let mut ai = idle_army(VictoryTarget::Culture);
    // Obsolete soldiers come into sight round the city, many of them.
    for x in 7..11 {
        for y in 13..15 {
            game.spawn_test_unit("warrior", 1, (x, y));
        }
    }
    // Our army is the larger one all told, but not beside the city.
    let ours = 2.0 * game.military_power(1);
    Arc::make_mut(&mut game.observed_military_power).insert(0, ours);
    let picks =
        |ai: &AdvancedAi, game: &Game| ai.score_take_pick(game, 0, false).map(|take| take.city);
    let board = ai.score_take_board(&game, 0);
    let refused = ai.score_take_circumstances(&game, 0, &board[0], false);
    assert!(
        refused.as_ref().is_err_and(|why| why.contains("outweigh")),
        "{refused:?}"
    );
    assert_eq!(picks(&ai, &game), None, "no war is begun against them");
    game.at_war.insert((0, 1));
    assert_eq!(picks(&ai, &game), None, "nor is a war they began ours");
    ai.score_take_state.war_base = Some((game.players[1].civ.clone(), (0, 0, 0, 0)));
    assert_eq!(
        picks(&ai, &game),
        Some(forward),
        "the war it declared goes on"
    );
    Arc::make_mut(&mut game.observed_military_power).insert(1, 1.3 * ours);
    assert_eq!(picks(&ai, &game), None, "until its owner outgrows us");
    game.at_war.clear();
    ai.score_take_observe(&game, 0);
    assert!(
        ai.score_take_state.war_base.is_none(),
        "peace ends the commitment"
    );
}

#[cfg(any())]
fn idle_army_stands_down_during_exoplanet_launch_and_keeps_frozen_parity() {
    let (mut game, forward) = idle_board();
    game.victory_conditions.science = true;
    let ai = idle_army(VictoryTarget::Science);
    assert_eq!(
        ai.score_take_pick(&game, 0, false).map(|take| take.city),
        Some(forward),
        "before Exoplanet launch, idle army still considers an open paying city"
    );

    // Queued Exoplanet Expedition keeps the Science seat at home defending its Spaceports.
    let mut queued = game.clone();
    let home = queued.player_city_ids(0)[0];
    queued.cities.get_mut(&home).unwrap().queue = vec![Item::Project {
        project: crate::name!("exoplanet_expedition"),
    }];
    assert_eq!(
        ai.score_take_pick(&queued, 0, false),
        None,
        "queued Exoplanet Expedition stands down idle-army Score campaigns"
    );

    // Launched Exoplanet Expedition also keeps the Science seat on home defense.
    let mut launched = game.clone();
    launched.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    assert_eq!(
        ai.score_take_pick(&launched, 0, false),
        None,
        "flying Exoplanet Expedition stands down idle-army Score campaigns"
    );

    // Frozen rival chair remains bit-identical.
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen
            .score_take_pick(&launched, 0, false)
            .map(|take| take.city),
        Some(forward),
        "frozen rival chair preserves pre-fix idle-army selection"
    );
}

#[cfg(any())]
fn idle_army_stands_down_during_culture_and_diplomacy_closing_windows() {
    let (mut game, forward) = idle_board();
    game.victory_conditions.culture = true;
    game.victory_conditions.diplomatic = true;

    // Culture: before Flight/Computers/Cold War, idle-army still takes an open city.
    let culture_ai = idle_army(VictoryTarget::Culture);
    assert_eq!(
        culture_ai
            .score_take_pick(&game, 0, false)
            .map(|take| take.city),
        Some(forward)
    );

    // Computers or Cold War stands down Culture regardless of empire size.
    let mut computers = game.clone();
    computers.players[0].techs.insert(name!("computers"));
    assert_eq!(
        culture_ai.score_take_pick(&computers, 0, false),
        None,
        "Computers stands down idle-army Conquest hijacks on Culture seats"
    );

    let mut cold_war = game.clone();
    cold_war.players[0].civics.insert(name!("cold_war"));
    assert_eq!(
        culture_ai.score_take_pick(&cold_war, 0, false),
        None,
        "Cold War stands down idle-army Conquest hijacks on Culture seats"
    );

    // Flight on a 5+ city empire stands down Culture (022207Z-p4 t166), while
    // a tiny 1-city Culture seat can still grab a free city at Flight.
    let mut flight_small = game.clone();
    flight_small.players[0].techs.insert(name!("flight"));
    assert_eq!(
        culture_ai
            .score_take_pick(&flight_small, 0, false)
            .map(|take| take.city),
        Some(forward)
    );
    let mut flight_wide = flight_small.clone();
    for pos in [(6, 2), (6, 22), (18, 2), (18, 22)] {
        flight_wide.found_city_for(0, pos, None);
    }
    assert_eq!(
        culture_ai.score_take_pick(&flight_wide, 0, false),
        None,
        "a 5+ city Culture seat with Flight finishes Tourism instead of flipping to Conquest"
    );

    // An already-declared idle-army war is still seen through.
    let mut running_war = culture_ai.clone();
    running_war.score_take_state.war_base = Some((computers.players[1].civ.clone(), (0, 0, 0, 0)));
    assert_eq!(
        running_war
            .score_take_pick(&computers, 0, false)
            .map(|take| take.city),
        Some(forward)
    );

    // Frozen rival chair stays bit-identical on Culture.
    let mut frozen_culture = culture_ai;
    frozen_culture.set_rival_rules_frozen();
    assert_eq!(
        frozen_culture
            .score_take_pick(&computers, 0, false)
            .map(|take| take.city),
        Some(forward)
    );

    // Diplomacy: below closing DVP, idle-army still acts.
    let diplo_ai = idle_army(VictoryTarget::Diplomacy);
    game.players[0].dvp = crate::game::DIPLOMATIC_VICTORY_POINTS - 8;
    assert_eq!(
        diplo_ai
            .score_take_pick(&game, 0, false)
            .map(|take| take.city),
        Some(forward)
    );

    // Within 6 DVP of Diplomatic Victory, stand down.
    let mut closing_dvp = game.clone();
    closing_dvp.players[0].dvp = crate::game::DIPLOMATIC_VICTORY_POINTS - 6;
    assert_eq!(
        diplo_ai.score_take_pick(&closing_dvp, 0, false),
        None,
        "within 6 DVP of victory, Diplomacy seats avoid elective war Grievances"
    );

    // Queued Statue of Liberty also stands down Diplomacy seats.
    let mut statue = game.clone();
    let home = statue.player_city_ids(0)[0];
    statue.cities.get_mut(&home).unwrap().queue = vec![Item::Wonder {
        wonder: name!("statue_of_liberty"),
        pos: (7, 12),
    }];
    assert_eq!(
        diplo_ai.score_take_pick(&statue, 0, false),
        None,
        "queued Statue of Liberty stands down idle-army elective wars"
    );

    // Frozen rival chair stays bit-identical on Diplomacy.
    let mut frozen_diplo = diplo_ai;
    frozen_diplo.set_rival_rules_frozen();
    assert_eq!(
        frozen_diplo
            .score_take_pick(&closing_dvp, 0, false)
            .map(|take| take.city),
        Some(forward)
    );
}
