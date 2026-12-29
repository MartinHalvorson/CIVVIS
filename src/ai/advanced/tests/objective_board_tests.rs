//! Tests of `advanced/objective_board.rs`: each calls methods of that module and no
//! other domain module's.
//!
//! Moved verbatim out of `advanced/tests.rs` (2026-11-04); a `super::` path
//! there is `super::super::` here. Shared fixtures stay in `tests.rs` and
//! arrive through `use super::*`.

use super::*;

/// The defect this exists for: the army target was a headcount keyed to
/// our own city count, so an empire being outweighed two to one declared
/// its army finished and went back to building markets.
#[cfg(any())]
fn the_army_target_rises_when_the_enemy_outweighs_us() {
    let (mut game, _capital, home) = empire_with_a_capital(71_105);
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            game.wdist(**position, home) >= 15
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
        })
        .map(|(position, _)| *position)
        .collect();
    sites.sort_unstable();
    let muster = sites[0];

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_army_target_weighs_the_enemy();
    let shipped = AdvancedAi::targeting(VictoryTarget::Domination);

    // An army of ours that comfortably outweighs theirs. `empire_with_a_capital`
    // strips our starting units, so this is the whole of our power.
    for step in 0..6 {
        game.spawn_test_unit("warrior", 0, anchor_at(&game, home, 1 + step));
    }
    game.spawn_test_unit("warrior", 1, muster);
    assert_eq!(
        ai.enemy_weighted_army_target(&game, 0, 12),
        12,
        "while we are ahead the shipped target is exactly what it was"
    );

    // They pass us. The target rises with the gap and never falls below
    // the shipped floor.
    for _ in 0..12 {
        game.spawn_test_unit("warrior", 1, muster);
    }
    let raised = ai.enemy_weighted_army_target(&game, 0, 12);
    assert!(
        raised > 12,
        "an army twice ours must want more than the peacetime twelve: {raised}"
    );
    assert!(raised <= 24, "the 2x ceiling holds: {raised}");

    // However far ahead they run, the empire is not asked to become
    // nothing but soldiers.
    for _ in 0..60 {
        game.spawn_test_unit("warrior", 1, muster);
    }
    assert_eq!(
        ai.enemy_weighted_army_target(&game, 0, 12),
        24,
        "a runaway rival is still capped at WARTIME_ARMY_CEILING"
    );

    // Peace with the same strong rival: the wartime scaling must not apply.
    game.at_war.remove(&(0, 1));
    game.at_war.remove(&(1, 0));
    assert_eq!(
        ai.enemy_weighted_army_target(&game, 0, 12),
        12,
        "a rival we are not fighting does not size our army"
    );

    // And the shipped agent never moves at all, war or not.
    game.at_war.insert((0, 1));
    assert!(!shipped.army_target_weighs_the_enemy);
    assert_eq!(shipped.enemy_weighted_army_target(&game, 0, 12), 12);
}

/// A Bomber cannot take a city; it can only empty one. The capture body is a
/// cavalry line by preference, and the surge says so when the empire can
/// field none.
#[cfg(any())]
fn the_capture_body_is_cavalry_when_the_empire_can_field_one() {
    let (mut game, _, _) = air_surge_fixture(941_103);
    let (body, is_cavalry) =
        AdvancedAi::air_surge_body(&game, 0).expect("some land body is always buildable");
    assert!(is_cavalry, "{body} was chosen over the cavalry lines");
    assert!(matches!(
        game.rules.units[body].promotion_class.as_str(),
        "light_cavalry" | "heavy_cavalry"
    ));

    // Strip every cavalry technology and the surge falls back to melee rather
    // than refusing to attack at all.
    for tech in ["horseback_riding", "stirrups", "military_tactics"] {
        game.players[0].techs.remove(&Name::new(tech));
    }
    let (fallback, is_cavalry) =
        AdvancedAi::air_surge_body(&game, 0).expect("melee is always available");
    assert!(!is_cavalry, "{fallback} is still a cavalry line");
    assert!(game.rules.units[fallback].is_melee_capable());
}

/// See `BasicAi::lent_military_floor_base`: above the genome's own floor, a
/// lent war target is raised only by cities that finish the unit quickly.
#[cfg(any())]
fn a_slow_city_leaves_the_lent_army_margin_to_fast_cities() {
    let (mut game, capital, _) = empire_with_a_capital(79_137);
    clear_barbarian_fixture(&mut game);
    let home = game.cities[&capital].pos;
    game.spawn_test_unit("scout", 0, home);
    game.spawn_test_unit("warrior", 0, home);
    game.turn = 60;
    game.players[0].techs.insert(crate::name!("pottery"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.book_pos = 4;
    ai.base.w.mil_per_city = 3.0;
    ai.base.lent_military_floor_base = Some(1.0);
    ai.disable_recon_replacement();
    ai.disable_naval_recon();
    let set_production = |game: &mut Game, production: f64| {
        std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).remove(&capital);
        let current = game.city_yields(capital);
        std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            capital,
            crate::rules::Yields {
                production: production - current.production,
                ..crate::rules::Yields::default()
            },
        );
    };
    let military = |game: &Game, ai: &AdvancedAi, held: usize| {
        ai.base
            .pick_item(game, 0, capital, 1, 1, 9, 9, 9, held, held, 0)
            .is_some_and(|item| {
                matches!(item, Item::Unit { unit } if game.rules.units[&unit].class == "military")
            })
    };
    set_production(&mut game, 1.0);
    assert!(
        military(&game, &ai, 0),
        "below the genome's floor every city builds"
    );
    assert!(
        !military(&game, &ai, 2),
        "a 1-production city leaves the lent margin: {:?}",
        ai.base.pick_item(&game, 0, capital, 1, 1, 9, 9, 9, 2, 2, 0)
    );
    set_production(&mut game, 200.0);
    assert!(
        military(&game, &ai, 2),
        "a fast city raises the lent margin"
    );
    ai.base.lent_military_floor_base = None;
    set_production(&mut game, 1.0);
    assert!(
        military(&game, &ai, 2),
        "without a loan the floor is the genome's own"
    );
}

/// The counter. A Bomber is as useful against a civilization attacking us as
/// against one we chose, and the empire that most needs a wing is the one
/// already being invaded — so a surge appointed into a running war arms
/// without a declaration, and keeps its beeline while it does.
#[cfg(any())]
fn a_surge_appointed_into_a_running_war_arms_without_declaring() {
    let (mut game, _, objective) = air_surge_fixture(941_113);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    let mut ai = air_surge_ai();
    ai.maintain_air_surge(&game, 0);

    let plan = ai
        .air_surge_plan
        .clone()
        .expect("a running war is a counter, not a refusal");
    assert!(plan.opened_at_war);
    assert_eq!(
        plan.target_player, 1,
        "the counter arms against the invader"
    );
    assert_eq!(plan.objective_city, objective);
    assert_eq!(
        plan.phase,
        air_surge::AirSurgePhase::Exploit,
        "there is nothing left to declare"
    );

    // ⚠ The beeline is keyed off the technology, not the phase: a counter is
    // in `Exploit` from its first turn and is exactly the appointment that
    // most needs the three techs.
    assert_eq!(
        ai.air_surge_research_goal(&game, 0),
        Some(air_surge::AIR_SURGE_GOAL_TECH)
    );
    assert!(
        !ai.air_surge_opening(&mut game, 0, 1),
        "a counter never consumes the war-opening decision"
    );

    // Peace closes it, exactly as a declaration of our own would have been.
    game.at_war.remove(&(0, 1));
    game.at_war.remove(&(1, 0));
    ai.maintain_air_surge(&game, 0);
    assert!(!ai.air_surge_active());
    assert_eq!(
        ai.air_surge_census.aborts.get("peace closed the war"),
        Some(&1)
    );
}

/// The window has two edges. The horizon refuses a beeline so deep it is the
/// empire's whole research policy; the clock (its own test below) refuses one
/// that cannot finish. Inside both, the surge appoints — including with the
/// Bomber already in hand, where the buildout is all that is left.
#[cfg(any())]
fn the_surge_window_is_bounded_by_the_horizon_and_the_clock() {
    let (mut game, _, _) = air_surge_fixture(941_101);
    let ai = air_surge_ai();

    assert_eq!(AdvancedAi::air_surge_missing_techs(&game, 0), 3);
    assert!(ai.air_surge_open(&game, 0));

    // Past the horizon the window is shut however affordable the chain is.
    let mut distant = game.clone();
    for tech in air_surge_prerequisites(&distant)
        .into_iter()
        .take(air_surge::AIR_SURGE_TECH_HORIZON)
    {
        distant.players[0].techs.remove(&tech);
    }
    assert!(AdvancedAi::air_surge_missing_techs(&distant, 0) > air_surge::AIR_SURGE_TECH_HORIZON);
    assert!(!ai.air_surge_open(&distant, 0));

    // And with the Bomber already in hand there is nothing left to beeline,
    // but the surge still opens — the buildout is the rest of the plan.
    air_surge_arm(&mut game);
    assert_eq!(AdvancedAi::air_surge_missing_techs(&game, 0), 0);
    assert!(ai.air_surge_open(&game, 0));
}

#[cfg(any())]
fn cold_and_no_front_wars_do_not_bloat_non_domination_army_or_recovery() {
    let (mut game, _capital, home) = empire_with_a_capital(71_106);
    game.turn = 100;
    let mut far_sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            game.wdist(**position, home) >= 15
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
        })
        .map(|(position, _)| *position)
        .collect();
    far_sites.sort_unstable();
    let muster = far_sites[0];
    game.found_city_for(1, muster, None);
    for step in 0..4 {
        game.spawn_test_unit("warrior", 0, anchor_at(&game, home, 1 + step));
    }
    for _ in 0..40 {
        game.spawn_test_unit("warrior", 1, muster);
    }

    // A non-Domination planning seat in a cold war (no enemy military near
    // home, no threatened city) keeps the shipped target without wartime bloat
    // and stays out of empire-wide power-gap Recovery.
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.enable_army_target_weighs_the_enemy();
    religion.enable_recovery_reads_the_war();
    assert_eq!(
        religion.enemy_weighted_army_target(&game, 0, 10),
        10,
        "cold war on non-Domination planning seat holds shipped target without bloat"
    );
    assert_ne!(
        religion.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "cold war with no visible enemy near home keeps Religion out of Recovery"
    );

    // Marking the rival as a no-front war (e.g. Culture Embargo war) removes
    // its power entirely from enemy_weighted_army_target.
    religion.culture_leader_war = Some(1);
    assert_eq!(
        religion.enemy_weighted_army_target(&game, 0, 10),
        10,
        "no-front war rival does not scale army target"
    );
    religion.culture_leader_war = None;

    // Once an enemy military unit approaches within 10 tiles in vision, full
    // wartime scaling and Recovery defense engage immediately (while solvent).
    let near = anchor_at(&game, home, 5);
    game.players[0].explored.insert(near);
    game.spawn_test_unit("warrior", 1, near);
    // Spawn a friendly scout nearby so `near` is inside live player vision.
    game.spawn_test_unit("scout", 0, anchor_at(&game, home, 4));
    game.players[0].gold_per_turn = 10.0;
    assert_eq!(
        religion.enemy_weighted_army_target(&game, 0, 10),
        20,
        "visible enemy near home restores full 2x wartime army ceiling when solvent"
    );
    assert_eq!(
        religion.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "visible outmatching enemy near home triggers Recovery immediately"
    );

    // Running a Gold deficit prevents enemy-weighted scaling past shipped floor.
    game.players[0].gold_per_turn = -5.0;
    assert_eq!(
        religion.enemy_weighted_army_target(&game, 0, 10),
        10,
        "insolvent planning seat never inflates army target past shipped floor"
    );
}
