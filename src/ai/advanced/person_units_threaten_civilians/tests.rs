//! `person-units-threaten-civilians`: the host's `person` mark crosses into
//! the board, and a person's soldier at peace threatens our civilians in
//! every reader the gene names, only with the gene on and the mark present.
//!
//! The boards copy the live one of `hotseat-20261128T031456Z` p1 turns
//! 10-11: our Settler two tiles from the person's soldier, at peace.

use super::*;
use crate::game::Game;
use crate::mirror::{apply_person_rivals, state_from_json, StateRival, StateSnapshot};
use crate::Pos;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A flat grassland world of two empires at peace, every starting unit
/// cleared, turn 60.
fn world() -> Game {
    let mut g = Game::new_full(2, 36, 22, 7_411, 1_000, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.at_war.clear();
    g.turn = 60;
    g
}

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn spawn_ready(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, pid, pos);
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    uid
}

/// What the hotseat mod exports for seat 1: a person plays it.
fn mark_person(g: &mut Game, seat: usize) {
    Arc::make_mut(&mut g.observed_person_rivals).insert(seat);
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_person_units_threaten_civilians();
    }
    ai
}

fn risk(ai: &AdvancedAi, g: &Game, uid: Option<u32>, pos: Pos) -> f64 {
    let visible = ai.battlefront_visibility(g, 0);
    ai.settlement_tile_risk(g, 0, uid, pos, &visible)
}

#[cfg(any())]
fn person_units_threaten_civilians_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.person_units_threaten_civilians, "an opt-in ships off");
    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "person_units_threaten_civilians"));
    super::super::test_support::opt_in_off_in_both_controllers(
        "person-units-threaten-civilians",
        |ai| ai.person_units_threaten_civilians,
    );
}

/// `rivals[].person` crosses without a schema gap; a rival the export marks
/// is a person seat, our own seat and an unmapped player never are, and the
/// set is read afresh from every export.
#[cfg(any())]
fn the_person_mark_crosses_into_its_own_set() {
    for (raw, expected) in [
        (r#"{}"#, None),
        (r#"{"person":true}"#, Some(true)),
        (r#"{"person":false}"#, Some(false)),
    ] {
        let state = state_from_json(&format!(r#"{{"turn":12,"rivals":[{raw}]}}"#)).unwrap();
        assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
        assert_eq!(state.rivals[0].person, expected);
    }
    let mut game = Game::new_full(4, 24, 16, 7_923, 300, 0, false);
    // Host ids 10, 11, 12 are seats 1, 2, 3; our host id 9 is seat 0.
    let seat_of_host: BTreeMap<usize, usize> =
        [(9, 0), (10, 1), (11, 2), (12, 3)].into_iter().collect();
    let rival = |player: usize, person: Option<bool>| StateRival {
        player,
        person,
        ..StateRival::default()
    };
    let mut state = StateSnapshot {
        rivals: vec![
            rival(10, Some(true)),
            rival(11, None),
            rival(12, Some(false)),
            rival(40, Some(true)),
        ],
        ..StateSnapshot::default()
    };
    apply_person_rivals(&mut game, &state, &seat_of_host);
    assert_eq!(
        game.observed_person_rivals
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1]
    );
    state.rivals = vec![rival(9, Some(true)), rival(11, Some(true))];
    apply_person_rivals(&mut game, &state, &seat_of_host);
    assert_eq!(
        game.observed_person_rivals
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![2],
        "our own seat is never a person rival, and the set is rebuilt"
    );
    state.rivals.clear();
    apply_person_rivals(&mut game, &state, &seat_of_host);
    assert!(game.observed_person_rivals.is_empty());
}

/// Our Settler two tiles from a person's Warrior at peace: no risk without
/// the gene, none with it on a board that marks no person (a ladder board),
/// capture-tier risk with both, for the Settler's step and for the site.
#[cfg(any())]
fn a_persons_warrior_at_peace_puts_our_settler_at_risk() {
    let mut g = world();
    let settler = spawn_ready(&mut g, "settler", 0, at(10, 8));
    spawn_ready(&mut g, "warrior", 1, at(12, 8));
    assert!(!g.is_at_war(0, 1));
    let on = seat(true);
    assert_eq!(risk(&seat(false), &g, Some(settler), at(10, 8)), 0.0);
    assert_eq!(
        risk(&on, &g, Some(settler), at(10, 8)),
        0.0,
        "no rival carries the person mark: the gene is a no-op"
    );
    mark_person(&mut g, 1);
    assert_eq!(risk(&seat(false), &g, Some(settler), at(10, 8)), 0.0);
    assert!(risk(&on, &g, Some(settler), at(10, 8)) > 0.0, "the step");
    assert!(risk(&on, &g, None, at(10, 8)) > 0.0, "the site");
    assert!(on.civilian_threat_owner(&g, 0, 1));
    assert!(!seat(false).civilian_threat_owner(&g, 0, 1));
    assert!(!on.civilian_threat_owner(&g, 0, 0), "never ourselves");

    // Beyond capture reach and the approach tier: no risk.
    let mut far = world();
    let settler = spawn_ready(&mut far, "settler", 0, at(10, 8));
    spawn_ready(&mut far, "warrior", 0, at(13, 8));
    spawn_ready(&mut far, "warrior", 1, at(15, 8));
    mark_person(&mut far, 1);
    assert_eq!(risk(&on, &far, Some(settler), at(10, 8)), 0.0);
}

/// The unstacked Settler's next step toward its site lies inside the
/// person's Warrior's moves: capturable only with the gene on and the mark.
#[cfg(any())]
fn the_unstacked_settlers_step_is_capturable_by_a_person() {
    let mut g = world();
    let settler = spawn_ready(&mut g, "settler", 0, at(10, 8));
    spawn_ready(&mut g, "warrior", 1, at(13, 8));
    mark_person(&mut g, 1);
    let mut off = seat(false);
    let mut on = seat(true);
    off.settler_targets.insert(settler, at(16, 8));
    on.settler_targets.insert(settler, at(16, 8));
    assert!(!off.unstacked_settler_step_is_capturable(&g, 0, settler));
    assert!(on.unstacked_settler_step_is_capturable(&g, 0, settler));
    Arc::make_mut(&mut g.observed_person_rivals).clear();
    assert!(
        !on.unstacked_settler_step_is_capturable(&g, 0, settler),
        "a CIVVIS seat at peace is not a person"
    );
}

/// `settler-marches-alone-when-clear` reads a person's soldier beside the
/// road as a hostile, only with the gene on and the mark.
#[cfg(any())]
fn a_persons_soldier_by_the_road_is_not_a_clear_road() {
    let mut g = world();
    spawn_ready(&mut g, "settler", 0, at(10, 8));
    spawn_ready(&mut g, "warrior", 0, at(12, 8));
    spawn_ready(&mut g, "scout", 1, at(13, 8));
    mark_person(&mut g, 1);
    let clear = |ai: &AdvancedAi| {
        let visible = ai.battlefront_visibility(&g, 0);
        ai.road_is_clear(&g, 0, at(10, 8), at(16, 8), 2, &visible)
    };
    assert!(clear(&seat(false)), "off: a rival at peace is no hostile");
    assert!(!clear(&seat(true)), "on: the person's Scout holds the road");
}

/// River grassland at peace with a person in seat 1: our capital, an
/// expansion Settler five tiles off with its moves, no camp on the board,
/// and the live seat's Settler rules with the gene on. The board of
/// `settler_shelter/tests.rs`, whose ground passes the Settler gate's floor.
fn settling_board() -> (Game, AdvancedAi, u32, Pos) {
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
    g.barb_camps.clear();
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let capital = g.spawn_test_unit("settler", 0, (3, 6));
    g.apply(0, &Action::FoundCity { unit: capital }).unwrap();
    let here = (8, 6);
    let uid = spawn_ready(&mut g, "settler", 0, here);
    mark_person(&mut g, 1);
    assert!(!g.is_at_war(0, 1));
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    ai.enable_live_formationless_settler_shadow();
    ai.settlement_safety = true;
    ai.enable_person_units_threaten_civilians();
    (g, ai, uid, here)
}

/// The route probe's reading of the Settler's own tile: no escort discount,
/// as `settler_target_has_visible_route_threat` asks under routing recovery.
fn undiscounted(ai: &AdvancedAi, g: &Game, uid: u32, pos: Pos) -> f64 {
    let visible = ai.battlefront_visibility(g, 0);
    ai.settlement_tile_risk_with_support(g, 0, Some(uid), pos, &visible, false)
}

/// Owner's game `p5-pericles-20261204T0221Z` p2 turn 18: one Greek Warrior
/// at peace by the road of a Settler walking with its Slinger. The bound
/// guard on the tile takes that Warrior out of the risk; a soldier that is
/// not the guard, a guard too hurt to stand, and a second soldier in reach
/// each leave the rule reading as before.
#[cfg(any())]
fn a_bound_guard_on_the_tile_outlasts_one_warrior_at_peace_and_not_two_soldiers() {
    let (mut g, mut ai, uid, here) = settling_board();
    let guard = spawn_ready(&mut g, "slinger", 0, here);
    spawn_ready(&mut g, "warrior", 1, (10, 6));
    assert!(
        undiscounted(&ai, &g, uid, here) > SETTLER_STEP_RISK_LIMIT,
        "a soldier that is not its guard is no shield"
    );
    ai.settler_guards.insert(uid, guard);
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(ai.guard_outlasts_persons_at_peace(&g, 0, uid, here, &visible));
    assert_eq!(
        undiscounted(&ai, &g, uid, here),
        0.0,
        "one Warrior does not break a healthy Slinger in a turn"
    );
    assert_eq!(
        ai.settlement_retreat_risk(&g, 0, uid, here, &visible),
        0.0,
        "the retreat rule reads the same tile"
    );

    g.units.get_mut(&guard).unwrap().hp = STACKED_GUARD_MIN_HP - 1;
    assert!(
        undiscounted(&ai, &g, uid, here) > SETTLER_STEP_RISK_LIMIT,
        "a guard too hurt to stand is no guard"
    );
    g.units.get_mut(&guard).unwrap().hp = 100;

    spawn_ready(&mut g, "scout", 1, (6, 6));
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(!ai.guard_outlasts_persons_at_peace(&g, 0, uid, here, &visible));
    assert!(
        undiscounted(&ai, &g, uid, here) > SETTLER_STEP_RISK_LIMIT,
        "a Warrior and a Scout together break it"
    );

    // Gene off: a person at peace is nobody's threat and the helper is inert.
    ai.disable_person_units_threaten_civilians();
    assert!(!ai.guard_outlasts_persons_at_peace(&g, 0, uid, here, &visible));
    assert_eq!(undiscounted(&ai, &g, uid, here), 0.0);
}

/// Owner's game `p5-pericles-20261204T0221Z` p2 turn 22: the Settler stood on
/// its site with its moves and stepped away from the person's soldiers. It
/// founds there instead, and the founding is journaled.
#[cfg(any())]
fn a_settler_on_its_site_founds_past_a_persons_soldier_at_peace() {
    let (mut g, mut ai, uid, here) = settling_board();
    spawn_ready(&mut g, "warrior", 1, (10, 6));
    ai.settler_targets.insert(uid, here);
    let visible = ai.battlefront_visibility(&g, 0);
    assert!(
        ai.settlement_retreat_risk(&g, 0, uid, here, &visible) > SETTLER_STEP_RISK_LIMIT,
        "the retreat rule would move it"
    );
    assert_eq!(
        ai.settlement_retreat_risk_at_war(&g, 0, uid, here, &visible),
        0.0,
        "nothing we are at war with is in reach"
    );
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    assert!(ai.advanced_settler_step(&mut g, 0, uid));
    assert!(g.city_at(here).is_some(), "the city stands on the site");
    assert!(!g.units.contains_key(&uid));
    assert!(!ai.settler_targets.contains_key(&uid));
    assert!(journal.since(0).thoughts.iter().any(|thought| thought
        .headline
        .starts_with("Settler founds past a person's soldiers")));
}

/// Short of its site with no site named, ground at the Settler gate's floor
/// takes the city and wasteland does not.
#[cfg(any())]
fn short_of_its_site_it_founds_on_worthwhile_ground_only() {
    let (mut g, mut ai, uid, here) = settling_board();
    spawn_ready(&mut g, "warrior", 1, (10, 6));
    let mut waste = g.clone();
    for pos in waste.wdisk(here, 2) {
        if let Some(tile) = waste.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("snow");
            tile.river_edges = [false; 6];
        }
    }
    assert!(!ai.settler_founds_past_a_person(&mut waste, 0, uid));
    assert!(waste.units.contains_key(&uid));
    assert!(ai.settler_founds_past_a_person(&mut g, 0, uid));
    assert!(g.city_at(here).is_some());
}

/// The step is the gene's and the person's alone: a soldier we are at war
/// with leaves the Settler to the retreat rules, and so do a quiet tile, a
/// spent Settler, a retired site, a board with no person and the gene off.
#[cfg(any())]
fn founding_past_a_person_leaves_every_other_case_to_the_retreat_rules() {
    let (mut g, mut ai, uid, here) = settling_board();
    ai.settler_targets.insert(uid, here);
    assert!(
        !ai.settler_founds_past_a_person(&mut g, 0, uid),
        "nothing chases it: the ordinary founding owns a quiet site"
    );
    spawn_ready(&mut g, "warrior", 1, (10, 6));

    let mut war = g.clone();
    war.at_war.insert((0, 1));
    assert!(war.is_at_war(0, 1));
    assert!(!ai.settler_founds_past_a_person(&mut war, 0, uid));
    assert!(war.city_at(here).is_none());

    let mut spent = g.clone();
    spent.units.get_mut(&uid).unwrap().moves_left = 0.0;
    assert!(!ai.settler_founds_past_a_person(&mut spent, 0, uid));

    let mut ladder = g.clone();
    Arc::make_mut(&mut ladder.observed_person_rivals).clear();
    assert!(!ai.settler_founds_past_a_person(&mut ladder, 0, uid));

    ai.settler_dead_sites
        .entry(uid)
        .or_default()
        .insert(here, g.turn + 10);
    assert!(!ai.settler_founds_past_a_person(&mut g.clone(), 0, uid));
    ai.settler_dead_sites.clear();

    ai.disable_person_units_threaten_civilians();
    assert!(!ai.settler_founds_past_a_person(&mut g.clone(), 0, uid));
    ai.enable_person_units_threaten_civilians();
    assert!(ai.settler_founds_past_a_person(&mut g, 0, uid));
}
